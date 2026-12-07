//! The Mac viewer's connection runs in Rust (`uulan_core::net`, the same code as the Windows
//! viewer): TCP control, UDP reassembly with NACK, clock sync, telemetry, input. Swift keeps the
//! window, decoding, display and sound output and calls these C functions
//! (host/Sources/CUulan/include/uulan.h; the wrapper is ViewerSession in ViewerNet.swift).
//!
//! A handle lives from `uulan_net_connect` to `uulan_net_free`. `uulan_net_close` ends the
//! session; the handle stays valid (input is then dropped) until Swift frees it. Callbacks come
//! from two threads of ours: frames from `udp-rx` (the receive thread itself, so the frame
//! callback must not block), events from `viewer-events`. `release` is called once both are
//! done, after which none follow.

use serde_json::{json, Value};
use std::ffi::{c_char, c_void, CStr, CString};
use std::net::ToSocketAddrs;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use uulan_core::files::{self, ClipFiles, ClipShelf, Dir, EventFn, FileEvent, FileLink};
use uulan_core::net::{self, AudioQueue, Closer, Event, Frame, FrameSinkSlot, InputSender, Params, SessionInfo, Stats};

pub struct NetSession {
    info: SessionInfo,
    tcp_fd: i32,
    input: Arc<InputSender>,
    stats: Arc<Stats>,
    audio: Arc<AudioQueue>,
    closer: Mutex<Option<Closer>>,
    /// Until `uulan_net_start`. Frames go to the sink; the channel is not used.
    rx: Mutex<Option<(FrameSinkSlot, Receiver<Event>)>>,
    totals: Mutex<Totals>,
}

/// Stats counts per interval (`take`); the overlay wants totals, host.log a line every 10 s.
#[derive(Default)]
struct Totals {
    frames: u64,
    bytes: u64,
    win: Window,
}

#[derive(Default)]
struct Window {
    since_us: u64,
    frames: u64,
    bytes: u64,
    nacks: u64,
    dropped: u64,
    keyframe_requests: u64,
    /// e2e (capture on the host -> handed to the decoder here), weighted by frames.
    lat_sum: f64,
    lat_n: u64,
    lat_max: f64,
}

/// A line in host.log, timestamped like the Swift side's `log`.
fn log(msg: &str) {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    eprintln!("[{:.3}] {msg}", t % 100_000.0);
}

/// Event kinds for the event callback (uulan.h).
const EV_CURSOR_SHAPE: u32 = 1;
const EV_CURSOR_SET: u32 = 2;
const EV_CLIPBOARD: u32 = 3;
const EV_PRIVACY: u32 = 4;
const EV_STREAM_SIZE: u32 = 5;
const EV_CLOSED: u32 = 6;
const EV_CLIPBOARD_FILES: u32 = 7;
const EV_NOTICE: u32 = 8;

type FrameCb = extern "C" fn(ctx: *mut c_void, data: *const u8, len: usize, id: u32, key: bool);
type EventCb =
    extern "C" fn(ctx: *mut c_void, kind: u32, a: u32, b: u32, c: u32, d: u32, e: u32, data: *const u8, len: usize);
type ReleaseCb = extern "C" fn(ctx: *mut c_void);

/// Swift's context for the callbacks; `release` runs when the last thread holding it ends.
struct Ctx {
    ptr: *mut c_void,
    release: ReleaseCb,
}
unsafe impl Send for Ctx {}
unsafe impl Sync for Ctx {}
impl Drop for Ctx {
    fn drop(&mut self) {
        (self.release)(self.ptr);
    }
}

fn str_arg(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

fn c_string(s: &str) -> *mut c_char {
    CString::new(s.replace('\0', " ")).map_or(std::ptr::null_mut(), CString::into_raw)
}

/// Frees a string returned by these functions.
#[no_mangle]
pub unsafe extern "C" fn uulan_free_string(p: *mut c_char) {
    if !p.is_null() {
        drop(CString::from_raw(p));
    }
}

/// Connects (blocking: up to ~20 s). `params`: JSON with host, port, password, width, height,
/// fps, kbps, hevc, audio, clipboard, display_id, cursor_in_video, viewport_w, viewport_h.
/// Null on failure, with the reason in `*err` (free with uulan_free_string).
#[no_mangle]
pub unsafe extern "C" fn uulan_net_connect(params: *const c_char, err: *mut *mut c_char) -> *mut NetSession {
    let fail = |msg: String| {
        if !err.is_null() {
            *err = c_string(&msg);
        }
        std::ptr::null_mut()
    };
    let v: Value = match serde_json::from_str(&str_arg(params)) {
        Ok(v) => v,
        Err(e) => return fail(format!("bad parameters: {e}")),
    };
    let int = |k: &str, d: u64| v[k].as_u64().unwrap_or(d);
    let flag = |k: &str| v[k].as_bool().unwrap_or(false);
    let host = v["host"].as_str().unwrap_or_default().to_string();
    let port = int("port", 47800) as u16;
    let (vw, vh) = (int("viewport_w", 0) as u16, int("viewport_h", 0) as u16);
    let hevc = flag("hevc");
    let p = Params {
        width: int("width", 0) as u16,
        height: int("height", 0) as u16,
        fps: int("fps", 60) as u16,
        bitrate_kbps: int("kbps", 50_000) as u32,
        hevc,
        cursor_in_video: flag("cursor_in_video"),
        audio: flag("audio"),
        clipboard: flag("clipboard"),
        chroma_444: hevc && flag("chroma_444") && crate::mac::hevc_444_available(),
        display_id: int("display_id", 0) as u32,
        password: v["password"].as_str().unwrap_or_default().to_string(),
        // The Mac viewer maps ⌘ / Control itself (ViewerWindow.swift).
        swap_ctrl_cmd: false,
        viewport: (vw > 0 && vh > 0).then_some((vw, vh)),
    };
    match net::connect(&host, port, &p) {
        Ok(c) => {
            let tcp_fd = c.tcp_fd();
            Box::into_raw(Box::new(NetSession {
                info: c.info,
                tcp_fd,
                input: c.input,
                stats: c.stats,
                audio: c.audio,
                closer: Mutex::new(Some(c.closer)),
                rx: Mutex::new(Some((c.frame_sink, c.events))),
                totals: Mutex::new(Totals::default()),
            }))
        }
        Err(e) => fail(format!("{e:#}")),
    }
}

/// HelloAck as JSON (free with uulan_free_string): token, udp_port, width, height, fps, kbps,
/// hevc, audio, clipboard, file_clip, telemetry, display_id, displays [{id, width, height, main, name}],
/// host_name, host_os, peer_ip, tcp_fd.
#[no_mangle]
pub unsafe extern "C" fn uulan_net_info(h: *const NetSession) -> *mut c_char {
    let s = &*h;
    let i = &s.info;
    let displays: Vec<Value> = i
        .displays
        .iter()
        .map(|d| json!({ "id": d.id, "width": d.width, "height": d.height, "main": d.main, "name": d.name }))
        .collect();
    let v = json!({
        "token": i.token, "udp_port": i.udp_port, "width": i.width, "height": i.height, "fps": i.fps,
        "kbps": i.bitrate_kbps, "hevc": i.hevc, "chroma_444": i.chroma_444,
        "audio": i.audio, "clipboard": i.clipboard, "file_clip": i.file_clip,
        "file_clip_bidir": i.file_clip_bidir, "file_browse": i.file_browse,
        "telemetry": i.telemetry, "display_id": i.display_id, "displays": displays,
        "host_name": i.host_name, "host_os": i.host_os, "peer_ip": i.addr.ip().to_string(),
        "tcp_fd": s.tcp_fd,
    });
    c_string(&v.to_string())
}

/// Starts video and the callbacks (once). Frames: access units in decode order, from a
/// keyframe on; `data` is valid during the call only. The frame callback runs on the receive
/// thread: copy the data and queue it, nothing that waits.
#[no_mangle]
pub unsafe extern "C" fn uulan_net_start(
    h: *const NetSession,
    ctx: *mut c_void,
    on_frame: FrameCb,
    on_event: EventCb,
    release: ReleaseCb,
) {
    let s = &*h;
    let ctx = Arc::new(Ctx { ptr: ctx, release });
    let Some((frame_sink, events)) = s.rx.lock().unwrap().take() else {
        return; // started before (or closed): `release` runs as `ctx` drops here
    };
    {
        // On `udp-rx`, which holds `ctx` from here until it ends (the session closed).
        let ctx = ctx.clone();
        let stats = s.stats.clone();
        frame_sink.set(Box::new(move |f: Frame| {
            // The host re-sized the stream: from frame `first` on it has the new size.
            let ps = stats.pending_size.load(Relaxed);
            if ps != 0 && (f.id.wrapping_sub(ps as u32) as i32) >= 0 {
                let (w, hh) = ((ps >> 48) as u32, ((ps >> 32) & 0xFFFF) as u32);
                on_event(ctx.ptr, EV_STREAM_SIZE, w, hh, ps as u32, 0, 0, std::ptr::null(), 0);
                let _ = stats.pending_size.compare_exchange(ps, 0, Relaxed, Relaxed);
            }
            on_frame(ctx.ptr, f.data.as_ptr(), f.data.len(), f.id, f.key);
            // Handed to the display layer (it decodes and shows asynchronously).
            stats.record_rendered();
            if let Some(c) = f.capture_us {
                stats.record_end_to_end(net::now_us().saturating_sub(c));
            }
        }));
    }
    {
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new().name("viewer-events".into()).spawn(move || {
            let mut bye = None;
            for ev in events.iter() {
                let send = |kind, a, b, c, d, e, data: &[u8]| on_event(ctx.ptr, kind, a, b, c, d, e, data.as_ptr(), data.len());
                match ev {
                    Event::CursorShape { id, hot_x, hot_y, w, h, bgra } => {
                        send(EV_CURSOR_SHAPE, id, hot_x as u32, hot_y as u32, w as u32, h as u32, &bgra)
                    }
                    Event::CursorSet(id) => send(EV_CURSOR_SET, id, 0, 0, 0, 0, &[]),
                    Event::Clipboard(text) => send(EV_CLIPBOARD, 0, 0, 0, 0, 0, text.as_bytes()),
                    Event::ClipboardFiles(c) => send(EV_CLIPBOARD_FILES, c.id, 0, 0, 0, 0, clip_json(&c).to_string().as_bytes()),
                    Event::Privacy(state) => send(EV_PRIVACY, state as u32, 0, 0, 0, 0, &[]),
                    Event::Bye(code) => bye = Some(code),
                    Event::Disconnected(reason) => {
                        log(&format!("viewer: disconnected: {reason}"));
                        let msg = bye.map_or("连接已断开", uulan_core::session::bye_message);
                        send(EV_CLOSED, 0, 0, 0, 0, 0, msg.as_bytes());
                        break;
                    }
                    Event::SecureDesktop(true) => {
                        send(EV_NOTICE, 0, 0, 0, 0, 0, uulan_core::session::SECURE_DESKTOP_NOTICE.as_bytes())
                    }
                    Event::SecureDesktop(false) | Event::StreamTargets { .. } => {}
                }
            }
        });
        if let Err(e) = spawned {
            log(&format!("viewer: no event thread: {e}"));
        }
    }
    // Now that the consumer is ready, the host may send video.
    s.stats.video_ready.store(true, Relaxed);
}

/// Ends the session: the host sees the connection close at once. No closed event follows.
#[no_mangle]
pub unsafe extern "C" fn uulan_net_close(h: *const NetSession) {
    let s = &*h;
    drop(s.closer.lock().unwrap().take());
    // Never started: drop the receivers too, so nothing waits on them.
    drop(s.rx.lock().unwrap().take());
}

#[no_mangle]
pub unsafe extern "C" fn uulan_net_free(h: *mut NetSession) {
    if !h.is_null() {
        drop(Box::from_raw(h));
    }
}

// ---- input (any thread) ----

/// `sc`: PC Set-1 scancode, 0xE0xx = extended.
#[no_mangle]
pub unsafe extern "C" fn uulan_net_key(h: *const NetSession, sc: u16, down: bool) {
    (*h).input.key(sc, down);
}

/// Whether pressing `sc` now (as it would go to uulan_net_key) is the host's paste shortcut.
#[no_mangle]
pub unsafe extern "C" fn uulan_net_is_paste(h: *const NetSession, sc: u16) -> bool {
    (*h).input.is_paste(sc, (*h).info.host_os)
}

/// 0..65535 over the stream.
#[no_mangle]
pub unsafe extern "C" fn uulan_net_mouse_move(h: *const NetSession, x: u16, y: u16) {
    (*h).input.mouse_move(x, y);
}

/// Game mode: a relative movement.
#[no_mangle]
pub unsafe extern "C" fn uulan_net_mouse_relative(h: *const NetSession, dx: i32, dy: i32) {
    (*h).input.mouse_relative(dx, dy);
}

/// 0 left, 1 right, 2 middle, 3 back, 4 forward. `here`: at the remote pointer (game mode).
#[no_mangle]
pub unsafe extern "C" fn uulan_net_mouse_button(h: *const NetSession, button: u8, down: bool, x: u16, y: u16, here: bool) {
    let i = &(*h).input;
    if here {
        i.mouse_button_here(button, down);
    } else {
        i.mouse_button(button, down, x, y);
    }
}

/// 1/120 notch units; dy > 0 scrolls up, dx > 0 right.
#[no_mangle]
pub unsafe extern "C" fn uulan_net_scroll(h: *const NetSession, dx: i16, dy: i16) {
    (*h).input.scroll(dx, dy);
}

#[no_mangle]
pub unsafe extern "C" fn uulan_net_release_all(h: *const NetSession) {
    (*h).input.release_all();
}

#[no_mangle]
pub unsafe extern "C" fn uulan_net_clipboard(h: *const NetSession, text: *const c_char) {
    (*h).input.clipboard(&str_arg(text));
}

/// Announces copied files on the viewer's clipboard to the host (JSON as from clip_json).
#[no_mangle]
pub unsafe extern "C" fn uulan_net_clipboard_files(h: *const NetSession, clip_json: *const c_char) {
    if h.is_null() {
        return;
    }
    let text = str_arg(clip_json);
    let clip = if text.trim().is_empty() {
        ClipFiles::empty()
    } else {
        serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| clip_from_json(&v))
            .unwrap_or_else(ClipFiles::empty)
    };
    (*h).input.clipboard_files(&clip);
}

/// Withdraws any files previously announced by the viewer to the host.
#[no_mangle]
pub unsafe extern "C" fn uulan_net_withdraw_clipboard_files(h: *const NetSession) {
    if h.is_null() {
        return;
    }
    (*h).input.clipboard_files(&ClipFiles::empty());
}

/// The window's video area in physical pixels.
#[no_mangle]
pub unsafe extern "C" fn uulan_net_viewport(h: *const NetSession, w: u32, hh: u32) {
    (*h).input.viewport(w, hh);
}

#[no_mangle]
pub unsafe extern "C" fn uulan_net_visible(h: *const NetSession, visible: bool) {
    (*h).input.set_visible(visible);
}

#[no_mangle]
pub unsafe extern "C" fn uulan_net_privacy(h: *const NetSession, on: bool) {
    (*h).input.privacy(on);
}

#[no_mangle]
pub unsafe extern "C" fn uulan_net_file_pull(h: *const NetSession) {
    (*h).input.file_pull();
}

/// `throttled`: at most one request per 200 ms (shared with reassembly).
#[no_mangle]
pub unsafe extern "C" fn uulan_net_request_keyframe(h: *const NetSession, throttled: bool) {
    let i = &(*h).input;
    if throttled {
        i.request_keyframe_throttled();
    } else {
        i.request_keyframe();
    }
}

// ---- stats, sound ----

/// Frames and bytes received since the connection started, and the latest RTT. Called once a
/// second by the window (it also writes the 10 s line to host.log).
#[no_mangle]
pub unsafe extern "C" fn uulan_net_stats(h: *const NetSession, frames: *mut u64, bytes: *mut u64, rtt_us: *mut u64) {
    let s = &*h;
    let snap = s.stats.take();
    let mut t = s.totals.lock().unwrap();
    t.frames += snap.frames;
    t.bytes += snap.bytes;
    *frames = t.frames;
    *bytes = t.bytes;
    *rtt_us = s.stats.rtt_us.load(Relaxed);

    let now = net::now_us();
    let w = &mut t.win;
    if w.since_us == 0 {
        w.since_us = now;
    }
    w.frames += snap.frames;
    w.bytes += snap.bytes;
    w.nacks += snap.nacks;
    w.dropped += snap.dropped;
    w.keyframe_requests += snap.keyframe_requests;
    if snap.latency_avg_ms > 0.0 {
        w.lat_sum += snap.latency_avg_ms * snap.rendered as f64;
        w.lat_n += snap.rendered;
    }
    w.lat_max = w.lat_max.max(snap.latency_max_ms);
    let dt = now.saturating_sub(w.since_us);
    if dt >= 10_000_000 {
        if w.frames > 0 {
            let secs = dt as f64 / 1e6;
            let e2e = if w.lat_n > 0 { w.lat_sum / w.lat_n as f64 } else { 0.0 };
            log(&format!(
                "viewer: {:.0} fps {:.1} Mbit/s, e2e avg {e2e:.1} max {:.1} ms, rtt {:.1} ms, nacks {}, dropped {}, keyframe requests {}",
                w.frames as f64 / secs,
                w.bytes as f64 * 8.0 / secs / 1e6,
                w.lat_max,
                snap.rtt_ms,
                w.nacks,
                w.dropped,
                w.keyframe_requests,
            ));
        }
        *w = Window { since_us: now, ..Window::default() };
    }
}

/// The host's sound format, once the first packet arrived.
#[no_mangle]
pub unsafe extern "C" fn uulan_net_audio_format(h: *const NetSession, rate: *mut u32, channels: *mut u16) -> bool {
    match (*h).audio.format() {
        Some((r, c)) => {
            *rate = r;
            *channels = c;
            true
        }
        None => false,
    }
}

/// Fills `out` with `n` interleaved samples (silence where there is no sound yet); waits for
/// `prebuffer_ms` after an underrun. Returns how many were real. The audio render thread.
#[no_mangle]
pub unsafe extern "C" fn uulan_net_audio_pop(h: *const NetSession, out: *mut i16, n: usize, prebuffer_ms: u32) -> usize {
    if out.is_null() || n == 0 {
        return 0;
    }
    (*h).audio.pop(std::slice::from_raw_parts_mut(out, n), prebuffer_ms)
}

// ---- copy-paste of files ----

/// Files copied on the host, for Swift and back: {id, label, files, total (null: unknown),
/// tops: [[name, is_folder]]}.
pub(super) fn clip_json(c: &ClipFiles) -> Value {
    let tops: Vec<Value> = c.tops.iter().map(|(n, d)| json!([n, d])).collect();
    json!({ "id": c.id, "label": c.label(), "files": c.files, "total": c.total, "tops": tops })
}

pub(super) fn clip_from_json(v: &Value) -> Option<ClipFiles> {
    let tops = v["tops"].as_array()?.iter().filter_map(|t| Some((t[0].as_str()?.to_string(), t[1].as_bool()?))).collect();
    Some(ClipFiles {
        id: v["id"].as_u64()? as u32,
        tops,
        files: v["files"].as_u64().map(|n| n as u32),
        total: v["total"].as_u64(),
    })
}

/// The viewer windows' file connections (ls_viewer id -> link) and ClipShelves, for the
/// pasteboard and remote host to list/fetch with.
static VIEWER_LINKS: Mutex<Vec<(u64, FileLink)>> = Mutex::new(Vec::new());
static VIEWER_SHELVES: Mutex<Vec<(u64, Arc<ClipShelf>)>> = Mutex::new(Vec::new());

pub(super) fn viewer_shelf(viewer: u64) -> Arc<ClipShelf> {
    let mut s = VIEWER_SHELVES.lock().unwrap();
    if let Some((_, shelf)) = s.iter().find(|(id, _)| *id == viewer) {
        return shelf.clone();
    }
    let shelf = Arc::new(ClipShelf::default());
    s.push((viewer, shelf.clone()));
    shelf
}

pub(super) fn clear_viewer_shelf(viewer: u64) {
    let shelf = VIEWER_SHELVES.lock().unwrap().iter().find(|(id, _)| *id == viewer).map(|(_, s)| s.clone());
    if let Some(s) = shelf {
        s.clear();
    }
}

pub(super) fn set_viewer_link(viewer: u64, link: Option<FileLink>) {
    let shelf = viewer_shelf(viewer);
    if let Some(ref l) = link {
        l.set_shelf(shelf);
    } else {
        shelf.clear();
    }
    let mut v = VIEWER_LINKS.lock().unwrap();
    v.retain(|(id, _)| *id != viewer);
    if let Some(l) = link {
        v.push((viewer, l));
    }
}

fn viewer_link(viewer: u64) -> Option<FileLink> {
    VIEWER_LINKS.lock().unwrap().iter().find(|(id, l)| *id == viewer && !l.is_closed()).map(|(_, l)| l.clone())
}

/// Decodes a T_CLIPBOARD format-1 payload (bytes after format byte 1) into clip JSON.
#[no_mangle]
pub unsafe extern "C" fn uulan_clip_decode(data: *const u8, len: usize) -> *mut c_char {
    if data.is_null() {
        return std::ptr::null_mut();
    }
    let slice = std::slice::from_raw_parts(data, len);
    match ClipFiles::decode(slice) {
        Some(c) => c_string(&clip_json(&c).to_string()),
        None => std::ptr::null_mut(),
    }
}

/// Registers copied local files on viewer `viewer`'s ClipShelf and returns clip JSON.
#[no_mangle]
pub unsafe extern "C" fn uulan_viewer_offer_files(viewer: u64, paths_json: *const c_char) -> *mut c_char {
    if paths_json.is_null() {
        return std::ptr::null_mut();
    }
    let v: Value = serde_json::from_slice(CStr::from_ptr(paths_json).to_bytes()).unwrap_or(Value::Null);
    let paths: Vec<PathBuf> = v
        .as_array()
        .map(|a| a.iter().filter_map(|p| p.as_str()).map(PathBuf::from).collect())
        .unwrap_or_default();
    if paths.is_empty() {
        return std::ptr::null_mut();
    }
    let shelf = viewer_shelf(viewer);
    if let Some(link) = viewer_link(viewer) {
        link.set_shelf(shelf.clone());
    }
    let clip = shelf.offer(paths);
    log(&format!(
        "viewer {viewer}: copied here: {} ({:?} files, {:?} bytes), clip {}",
        clip.label(),
        clip.files,
        clip.total,
        clip.id
    ));
    c_string(&clip_json(&clip).to_string())
}

#[no_mangle]
pub unsafe extern "C" fn uulan_viewer_clear_files(viewer: u64) {
    clear_viewer_shelf(viewer);
}

#[no_mangle]
pub unsafe extern "C" fn uulan_viewer_file_connect(
    viewer: u64,
    host: *const c_char,
    port: u16,
    token: u32,
    err: *mut *mut c_char,
) -> bool {
    let host = str_arg(host);
    let fail = |msg: String| {
        if !err.is_null() {
            *err = c_string(&msg);
        }
        false
    };
    let Some(addr) = (host.as_str(), port).to_socket_addrs().ok().and_then(|mut a| a.find(|a| a.is_ipv4())) else {
        return fail(format!("找不到 {host}"));
    };
    let ev: EventFn = Arc::new(|e: FileEvent| {
        if let Some(line) = e.log_line() {
            log(&line);
        }
    });
    match FileLink::connect(addr, token, Arc::new(files::default_dest), ev) {
        Ok(link) => {
            set_viewer_link(viewer, Some(link));
            true
        }
        Err(e) => fail(format!("{e:#}")),
    }
}

#[no_mangle]
pub unsafe extern "C" fn uulan_viewer_file_close(viewer: u64) {
    let old = {
        let mut v = VIEWER_LINKS.lock().unwrap();
        let pos = v.iter().position(|(id, _)| *id == viewer);
        pos.map(|idx| v.remove(idx).1)
    };
    if let Some(l) = old {
        l.close();
    }
    clear_viewer_shelf(viewer);
    VIEWER_SHELVES.lock().unwrap().retain(|(id, _)| *id != viewer);
}

pub(super) fn list_clip_json(link: Option<FileLink>, clip: u32) -> *mut c_char {
    let r = match link {
        Some(l) => l.list_clip(clip, Duration::from_secs(20)),
        None => Err("文件传输连接已断开".into()),
    };
    let v = match r {
        Ok(entries) => {
            let arr: Vec<Value> = entries
                .into_iter()
                .map(|e| json!({ "rel": e.rel, "dir": e.dir, "size": e.size, "modified_ms": e.modified_ms }))
                .collect();
            json!({ "entries": arr })
        }
        Err(e) => json!({ "error": e }),
    };
    c_string(&v.to_string())
}

pub(super) fn fetch_clip_json(link: Option<FileLink>, clip: u32, who: &str) -> *mut c_char {
    let r = match link {
        Some(l) => {
            log(&format!("files: pasting clip {clip} from {who}"));
            l.fetch_clip(clip).recv_timeout(Duration::from_secs(3600)).unwrap_or_else(|_| Err("对方电脑没有回应".into()))
        }
        None => Err("文件传输连接已断开".into()),
    };
    let v = match r {
        Ok(paths) => json!({ "paths": paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>() }),
        Err(e) => json!({ "error": e }),
    };
    c_string(&v.to_string())
}

/// Blocking (call it off the main thread): what is in the host's folder `path` ("" the top
/// level). JSON {"dir", "parent" (null at the top level), "entries": [{name, path, kind ("file",
/// "folder", "drive", "place"), size, modified_ms}]} or {"error": "..."}; free with
/// uulan_free_string.
#[no_mangle]
pub unsafe extern "C" fn uulan_files_list_dir(viewer: u64, path: *const c_char, hidden: bool) -> *mut c_char {
    use uulan_core::files::EntryKind;
    let path = CStr::from_ptr(path).to_string_lossy().into_owned();
    let r = match viewer_link(viewer) {
        Some(l) => l.list_dir(&path, hidden, std::time::Duration::from_secs(20)),
        None => Err("文件传输连接已断开".into()),
    };
    let v = match r {
        Ok(list) => {
            let entries: Vec<Value> = list
                .entries
                .iter()
                .map(|e| {
                    let kind = match e.kind {
                        EntryKind::File => "file",
                        EntryKind::Folder => "folder",
                        EntryKind::Drive => "drive",
                        EntryKind::Place => "place",
                    };
                    json!({ "name": e.name, "path": e.path, "kind": kind, "size": e.size, "modified_ms": e.modified_ms })
                })
                .collect();
            json!({ "dir": list.dir, "parent": list.parent, "entries": entries })
        }
        Err(e) => json!({ "error": e }),
    };
    c_string(&v.to_string())
}

/// Has the host send `paths_json` (a JSON array of paths from uulan_files_list_dir) into this
/// Mac's Downloads, over viewer `viewer`'s file connection; false if that is gone. Any thread.
#[no_mangle]
pub unsafe extern "C" fn uulan_files_download(viewer: u64, paths_json: *const c_char) -> bool {
    let v: Value = serde_json::from_slice(CStr::from_ptr(paths_json).to_bytes()).unwrap_or(Value::Null);
    let paths: Vec<String> = v.as_array().map(|a| a.iter().filter_map(|p| p.as_str().map(str::to_string)).collect()).unwrap_or_default();
    match viewer_link(viewer) {
        Some(l) => {
            log(&format!("files: downloading {} item(s) from the host", paths.len()));
            l.download(paths)
        }
        None => false,
    }
}

/// Blocking (call it off the main thread): has the host send what it copied (`clip`) into a
/// staged folder here. JSON {"paths": [...]} (the copied items, in order) or {"error": "..."};
/// free with uulan_free_string.
#[no_mangle]
pub unsafe extern "C" fn uulan_files_fetch(viewer: u64, clip: u32) -> *mut c_char {
    fetch_clip_json(viewer_link(viewer), clip, "the host")
}

/// Blocking (call it off the main thread): lists the files in `clip` from the host.
#[no_mangle]
pub unsafe extern "C" fn uulan_files_list_clip(viewer: u64, clip: u32) -> *mut c_char {
    list_clip_json(viewer_link(viewer), clip)
}

#[no_mangle]
pub unsafe extern "C" fn uulan_files_cancel_recv(viewer: u64) -> bool {
    viewer_link(viewer).is_some_and(|l| l.cancel(Dir::Recv))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::os::fd::IntoRawFd;
    use uulan_core::net::read_msg;
    use uulan_core::proto::{CLIP_FILES, FILE_HELLO};

    fn take_c_str(p: *mut c_char) -> String {
        assert!(!p.is_null());
        let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        unsafe { uulan_free_string(p) };
        s
    }

    #[test]
    fn bidir_mac_ffi_clip_round_trip() {
        let base = std::env::temp_dir().join(format!("uulan-mac-ffi-test-{}", std::process::id()));
        let src = base.join("src");
        let sub = src.join("中文目录/空目录");
        std::fs::create_dir_all(&sub).unwrap();
        let file_a = src.join("测试.txt");
        let file_b = src.join("中文目录/data.bin");
        let file_empty = src.join("zero.bin");
        let bytes_a = b"hello bidirectional mac ffi".to_vec();
        let bytes_b: Vec<u8> = (0..65536).map(|i| (i & 0xff) as u8).collect();
        std::fs::write(&file_a, &bytes_a).unwrap();
        std::fs::write(&file_b, &bytes_b).unwrap();
        std::fs::write(&file_empty, b"").unwrap();

        let token: u32 = 0x55AA_1234;
        let viewer_id: u64 = 77_001;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();

        let accept_t = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let (ty, body) = read_msg(&mut s).unwrap();
            assert_eq!(ty, FILE_HELLO);
            assert_eq!(FileLink::hello_token(&body), Some(token));
            let ok = unsafe { crate::mac::uulan_host_file_accept(s.into_raw_fd(), token) };
            assert!(ok);
        });

        let host_c = CString::new("127.0.0.1").unwrap();
        let mut err_ptr: *mut c_char = std::ptr::null_mut();
        let connected = unsafe { uulan_viewer_file_connect(viewer_id, host_c.as_ptr(), port, token, &mut err_ptr) };
        assert!(connected, "connect failed: {}", if err_ptr.is_null() { String::new() } else { take_c_str(err_ptr) });
        accept_t.join().unwrap();

        let paths_json = serde_json::json!([
            file_a.to_string_lossy(),
            file_empty.to_string_lossy(),
            src.join("中文目录").to_string_lossy()
        ])
        .to_string();
        let paths_c = CString::new(paths_json).unwrap();

        // 1. C -> H: Viewer offers -> Host decodes, lists, fetches.
        let v_clip_str = take_c_str(unsafe { uulan_viewer_offer_files(viewer_id, paths_c.as_ptr()) });
        let v_clip_val: Value = serde_json::from_str(&v_clip_str).unwrap();
        let v_clip_id = v_clip_val["id"].as_u64().unwrap() as u32;
        assert_eq!(v_clip_val["tops"].as_array().unwrap().len(), 3);

        // Verify ClipFiles wire encode + uulan_clip_decode round-trip.
        let wire = clip_from_json(&v_clip_val).unwrap().encode();
        assert_eq!(wire[0], CLIP_FILES);
        let decoded_str = take_c_str(unsafe { uulan_clip_decode(wire[1..].as_ptr(), wire.len() - 1) });
        let decoded_val: Value = serde_json::from_str(&decoded_str).unwrap();
        assert_eq!(decoded_val["id"].as_u64().unwrap() as u32, v_clip_id);

        let h_list_str = take_c_str(unsafe { crate::mac::uulan_host_files_list(token, v_clip_id) });
        let h_list: Value = serde_json::from_str(&h_list_str).unwrap();
        let h_rels: Vec<&str> = h_list["entries"].as_array().unwrap().iter().filter_map(|e| e["rel"].as_str()).collect();
        assert!(h_rels.contains(&"测试.txt"));
        assert!(h_rels.contains(&"zero.bin"));
        assert!(h_rels.contains(&"中文目录/data.bin"));
        assert!(h_rels.contains(&"中文目录/空目录"));

        let h_fetch_str = take_c_str(unsafe { crate::mac::uulan_host_files_fetch(token, v_clip_id) });
        let h_fetch: Value = serde_json::from_str(&h_fetch_str).unwrap();
        let fetched_paths: Vec<&str> = h_fetch["paths"].as_array().unwrap().iter().filter_map(|p| p.as_str()).collect();
        assert_eq!(fetched_paths.len(), 3);
        assert_eq!(std::fs::read(fetched_paths[0]).unwrap(), bytes_a);
        assert_eq!(std::fs::read(fetched_paths[1]).unwrap(), Vec::<u8>::new());
        assert_eq!(std::fs::read(PathBuf::from(fetched_paths[2]).join("data.bin")).unwrap(), bytes_b);
        assert!(PathBuf::from(fetched_paths[2]).join("空目录").is_dir());

        // 2. H -> C: Host offers -> uulan_clip_decode -> Viewer lists, fetches.
        let mut h_len: usize = 0;
        let h_wire_ptr = unsafe { crate::mac::uulan_host_offer_files(paths_c.as_ptr(), &mut h_len) };
        assert!(!h_wire_ptr.is_null() && h_len > 1);
        let h_wire = unsafe { std::slice::from_raw_parts(h_wire_ptr, h_len) }.to_vec();
        unsafe { crate::mac::uulan_free_bytes(h_wire_ptr, h_len) };
        assert_eq!(h_wire[0], CLIP_FILES);
        let h_decoded_str = take_c_str(unsafe { uulan_clip_decode(h_wire[1..].as_ptr(), h_wire.len() - 1) });
        let h_decoded: Value = serde_json::from_str(&h_decoded_str).unwrap();
        let h_clip_id = h_decoded["id"].as_u64().unwrap() as u32;

        let v_list_str = take_c_str(unsafe { uulan_files_list_clip(viewer_id, h_clip_id) });
        let v_list: Value = serde_json::from_str(&v_list_str).unwrap();
        assert_eq!(v_list["entries"].as_array().unwrap().len(), 5);

        let v_fetch_str = take_c_str(unsafe { uulan_files_fetch(viewer_id, h_clip_id) });
        let v_fetch: Value = serde_json::from_str(&v_fetch_str).unwrap();
        let v_paths: Vec<&str> = v_fetch["paths"].as_array().unwrap().iter().filter_map(|p| p.as_str()).collect();
        assert_eq!(v_paths.len(), 3);
        assert_eq!(std::fs::read(v_paths[0]).unwrap(), bytes_a);
        assert_eq!(std::fs::read(v_paths[1]).unwrap(), Vec::<u8>::new());
        assert_eq!(std::fs::read(PathBuf::from(v_paths[2]).join("data.bin")).unwrap(), bytes_b);

        // 3. Clear & session end withdrawal.
        unsafe {
            uulan_viewer_clear_files(viewer_id);
            crate::mac::uulan_host_clear_files();
        }
        let after_clear_h = take_c_str(unsafe { crate::mac::uulan_host_files_list(token, v_clip_id) });
        assert!(serde_json::from_str::<Value>(&after_clear_h).unwrap()["error"].is_string());
        let after_clear_v = take_c_str(unsafe { uulan_files_list_clip(viewer_id, h_clip_id) });
        assert!(serde_json::from_str::<Value>(&after_clear_v).unwrap()["error"].is_string());

        unsafe {
            uulan_viewer_file_close(viewer_id);
            crate::mac::uulan_host_session_end(token);
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}

