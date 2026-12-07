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
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use uulan_core::net::{self, AudioQueue, Closer, Event, Frame, InputSender, Params, SessionInfo, Stats};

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
    let p = Params {
        width: int("width", 0) as u16,
        height: int("height", 0) as u16,
        fps: int("fps", 60) as u16,
        bitrate_kbps: int("kbps", 50_000) as u32,
        hevc: flag("hevc"),
        cursor_in_video: flag("cursor_in_video"),
        audio: flag("audio"),
        clipboard: flag("clipboard"),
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
/// hevc, audio, clipboard, telemetry, display_id, displays [{id, width, height, main, name}],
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
        "kbps": i.bitrate_kbps, "hevc": i.hevc, "audio": i.audio, "clipboard": i.clipboard,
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
                    Event::Privacy(state) => send(EV_PRIVACY, state as u32, 0, 0, 0, 0, &[]),
                    Event::Bye(code) => bye = Some(code),
                    Event::Disconnected(reason) => {
                        log(&format!("viewer: disconnected: {reason}"));
                        let msg = bye.map_or("连接已断开", uulan_core::session::bye_message);
                        send(EV_CLOSED, 0, 0, 0, 0, 0, msg.as_bytes());
                        break;
                    }
                    Event::StreamTargets { .. } => {}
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
