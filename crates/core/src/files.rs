//! File transfer over a second TCP connection to the host's control port (PROTOCOL.md, "File
//! connection"). Symmetric: each side sends batches (what was dropped on / picked in the viewer,
//! what the host has copied) and receives the other side's, at the same time if need be.
//!
//! Received items land in a destination folder (Downloads), each top-level item under a name
//! that is free there ("a.txt" -> "a (1).txt"); files are written as "<name>.uulanpart" and
//! renamed when complete. Paths from the peer are sanitized: never outside the destination.

use crate::net::{read_msg, write_msg};
use crate::proto::*;
use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PROGRESS_EVERY: Duration = Duration::from_millis(250);
const PART: &str = ".uulanpart";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Send,
    Recv,
}

#[derive(Clone, Debug)]
pub enum FileEvent {
    /// A batch started (done = 0) or moved on; at most every 250 ms.
    Progress { dir: Dir, label: String, done: u64, total: u64, bytes_per_s: f64 },
    /// `items`: the top-level files / folders as saved (receiving side only).
    Done { dir: Dir, label: String, total: u64, items: Vec<PathBuf> },
    Failed { dir: Dir, label: String, why: String },
    /// Text from the other side (e.g. "nothing copied there").
    Notice(String),
    /// The connection is gone (session ended, network); no more events after this.
    Closed(String),
}

impl FileEvent {
    /// What to show the person (a toast); None for events that need nothing shown.
    pub fn message(&self) -> Option<String> {
        Some(match self {
            FileEvent::Progress { dir, label, done, total, bytes_per_s } => {
                let pct = if *total > 0 { (*done as f64 / *total as f64 * 100.0).min(100.0) } else { 0.0 };
                let verb = if *dir == Dir::Send { "正在发送" } else { "正在接收" };
                if *done == 0 {
                    format!("{verb} {label}（{}）…", size(*total))
                } else {
                    format!("{verb} {label}：{pct:.0}%  {}/s", size(*bytes_per_s as u64))
                }
            }
            FileEvent::Done { dir: Dir::Send, label, total, .. } => format!("已发送 {label}（{}）", size(*total)),
            FileEvent::Done { dir: Dir::Recv, label, items, total } => {
                let folder = items
                    .first()
                    .and_then(|p| p.parent())
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                format!("已接收 {label}（{}），在「{folder}」文件夹", size(*total))
            }
            FileEvent::Failed { dir, label, why } => {
                format!("{} {label} 失败：{why}", if *dir == Dir::Send { "发送" } else { "接收" })
            }
            FileEvent::Notice(t) => t.clone(),
            FileEvent::Closed(_) => return None,
        })
    }
}

/// "12.3 MB"
pub fn size(b: u64) -> String {
    let b = b as f64;
    if b < 1024.0 {
        format!("{b:.0} B")
    } else if b < 1024.0 * 1024.0 {
        format!("{:.1} KB", b / 1024.0)
    } else if b < 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} MB", b / 1024.0 / 1024.0)
    } else {
        format!("{:.2} GB", b / 1024.0 / 1024.0 / 1024.0)
    }
}

pub type EventFn = Arc<dyn Fn(FileEvent) + Send + Sync>;
/// Where a batch being received goes; asked at the start of each batch.
pub type DestFn = Arc<dyn Fn() -> PathBuf + Send + Sync>;

/// The user's Downloads folder ($HOME/Downloads, %USERPROFILE%\Downloads). The Windows app uses
/// the known-folder API instead (Downloads can be moved).
pub fn default_downloads() -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    home.unwrap_or_else(std::env::temp_dir).join("Downloads")
}

struct Inner {
    w: Mutex<TcpStream>,
    queue: Mutex<Option<Sender<Vec<PathBuf>>>>,
    closed: AtomicBool,
    /// Batch id the receiver asked us to stop sending.
    cancel_out: AtomicU32,
}

impl Inner {
    fn send(&self, ty: u8, payload: &[u8]) -> bool {
        let mut s = self.w.lock().unwrap();
        write_msg(&mut s, ty, payload).is_ok()
    }
}

#[derive(Clone)]
pub struct FileLink(Arc<Inner>);

impl FileLink {
    /// Viewer side: opens the file connection for the session with `token`.
    pub fn connect(addr: SocketAddr, token: u32, dest: DestFn, ev: EventFn) -> Result<FileLink> {
        let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).context("无法连接被控端")?;
        let _ = s.set_nodelay(true);
        write_msg(&mut s, FILE_HELLO, &token.to_le_bytes())?;
        s.set_read_timeout(Some(Duration::from_secs(5)))?;
        match read_msg(&mut s) {
            Ok((FILE_HELLO, b)) if b.first() == Some(&0) => {}
            Ok((FILE_HELLO, b)) if b.first() == Some(&2) => bail!("这个被控端（命令行版）不支持文件传输"),
            Ok((FILE_HELLO, _)) => bail!("被控端拒绝了文件连接（会话已结束？）"),
            _ => bail!("被控端版本较旧，不支持文件传输，请更新它"),
        }
        s.set_read_timeout(None)?;
        Ok(Self::start(s, dest, ev))
    }

    /// Host side: reads the FILE_HELLO body (the first message, already read by the caller's
    /// accept loop), returns the token it carries.
    pub fn hello_token(body: &[u8]) -> Option<u32> {
        Reader::new(body).u32()
    }

    /// Host side, once the token checked out: replies to FILE_HELLO and starts the link.
    pub fn accept(mut s: TcpStream, dest: DestFn, ev: EventFn) -> Result<FileLink> {
        let _ = s.set_nodelay(true);
        write_msg(&mut s, FILE_HELLO, &[0])?;
        Ok(Self::start(s, dest, ev))
    }

    /// Host side: the token did not match the current session.
    pub fn reject(mut s: TcpStream) {
        let _ = write_msg(&mut s, FILE_HELLO, &[1]);
        let _ = s.shutdown(Shutdown::Both);
    }

    fn start(s: TcpStream, dest: DestFn, ev: EventFn) -> FileLink {
        let rd = s.try_clone();
        let (tx, rx) = channel();
        let inner = Arc::new(Inner {
            w: Mutex::new(s),
            queue: Mutex::new(Some(tx)),
            closed: AtomicBool::new(false),
            cancel_out: AtomicU32::new(0),
        });
        match rd {
            Ok(rd) => {
                let (i, e) = (inner.clone(), ev.clone());
                let _ = std::thread::Builder::new().name("files-rx".into()).spawn(move || recv_loop(&i, rd, dest, e));
                let i = inner.clone();
                let _ = std::thread::Builder::new().name("files-tx".into()).spawn(move || send_loop(&i, rx, ev));
            }
            Err(e) => {
                inner.closed.store(true, Relaxed);
                ev(FileEvent::Closed(e.to_string()));
            }
        }
        FileLink(inner)
    }

    /// Queues files / folders to send (one batch).
    pub fn send(&self, paths: Vec<PathBuf>) -> bool {
        !self.is_closed() && self.0.queue.lock().unwrap().as_ref().is_some_and(|q| q.send(paths).is_ok())
    }

    /// Text for the other side to show.
    pub fn notice(&self, text: &str) {
        self.0.send(FILE_NOTICE, text.as_bytes());
    }

    pub fn is_closed(&self) -> bool {
        self.0.closed.load(Relaxed)
    }

    pub fn close(&self) {
        self.0.closed.store(true, Relaxed);
        self.0.queue.lock().unwrap().take();
        let _ = self.0.w.lock().unwrap().shutdown(Shutdown::Both);
    }
}

// ---- sending ----------------------------------------------------------------------

struct Entry {
    rel: String,
    abs: PathBuf,
    size: u64,
    dir: bool,
}

/// Files and folders under `paths`, folders before their contents. Symlinks inside folders are
/// skipped (they could point anywhere, or loop).
fn collect(paths: &[PathBuf]) -> Vec<Entry> {
    fn walk(abs: &Path, rel: &str, out: &mut Vec<Entry>, depth: u32) {
        let Ok(rd) = fs::read_dir(abs) else { return };
        let mut kids: Vec<_> = rd.flatten().collect();
        kids.sort_by_key(|k| k.file_name());
        for k in kids {
            let Ok(md) = k.metadata() else { continue }; // DirEntry::metadata does not follow links
            if md.file_type().is_symlink() {
                continue;
            }
            let name = k.file_name().to_string_lossy().into_owned();
            let rel = format!("{rel}/{name}");
            if md.is_dir() {
                out.push(Entry { rel: rel.clone(), abs: k.path(), size: 0, dir: true });
                if depth < 64 {
                    walk(&k.path(), &rel, out, depth + 1);
                }
            } else if md.is_file() {
                out.push(Entry { rel, abs: k.path(), size: md.len(), dir: false });
            }
        }
    }
    let mut out = Vec::new();
    for p in paths {
        let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        let Ok(md) = fs::metadata(p) else { continue };
        if md.is_dir() {
            out.push(Entry { rel: name.clone(), abs: p.clone(), size: 0, dir: true });
            walk(p, &name, &mut out, 1);
        } else if md.is_file() {
            out.push(Entry { rel: name, abs: p.clone(), size: md.len(), dir: false });
        }
    }
    out
}

/// "a.txt", "照片（37 个文件）", "a.txt 等 3 项"
fn label(paths: &[PathBuf], entries: &[Entry]) -> String {
    let tops: Vec<&Entry> = entries.iter().filter(|e| !e.rel.contains('/')).collect();
    let files = entries.iter().filter(|e| !e.dir).count();
    let first = tops.first().map(|e| e.rel.clone()).unwrap_or_else(|| {
        paths.first().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    });
    let first = format!("「{first}」");
    match tops.len() {
        0 | 1 if tops.first().is_some_and(|e| e.dir) => format!("{first}（{files} 个文件）"),
        0 | 1 => first,
        n => format!("{first} 等 {n} 项"),
    }
}

fn send_loop(link: &Inner, rx: Receiver<Vec<PathBuf>>, ev: EventFn) {
    let mut next_id = 0u32;
    while let Ok(paths) = rx.recv() {
        next_id += 1;
        let id = next_id;
        let entries = collect(&paths);
        let label = label(&paths, &entries);
        if entries.is_empty() {
            ev(FileEvent::Failed { dir: Dir::Send, label, why: "没有可发送的文件".into() });
            continue;
        }
        let total: u64 = entries.iter().map(|e| e.size).sum();
        let files = entries.iter().filter(|e| !e.dir).count() as u32;
        let mut w = Writer::with_capacity(64);
        w.u32(id).u32(files).u64(total).str8(&label);
        if !link.send(FILE_BATCH, &w.0) {
            return ev(FileEvent::Failed { dir: Dir::Send, label, why: "连接已断开".into() });
        }
        ev(FileEvent::Progress { dir: Dir::Send, label: label.clone(), done: 0, total, bytes_per_s: 0.0 });
        let (start, mut last) = (Instant::now(), Instant::now());
        let mut done = 0u64;
        let mut skipped = 0u32;
        let mut buf = vec![0u8; FILE_CHUNK];
        let mut fail: Option<String> = None;
        'batch: for e in &entries {
            if link.cancel_out.load(Relaxed) == id {
                fail = Some("对方取消了接收".into());
                break;
            }
            let mut b = Writer::with_capacity(e.rel.len() + 16);
            let rel = e.rel.as_bytes();
            let rel = &rel[..rel.len().min(u16::MAX as usize)];
            if e.dir {
                b.u8(1).u64(0).u16(rel.len() as u16).bytes(rel);
                if !link.send(FILE_BEGIN, &b.0) {
                    fail = Some("连接已断开".into());
                    break;
                }
                continue;
            }
            let Ok(mut f) = File::open(&e.abs) else {
                skipped += 1;
                continue;
            };
            b.u8(0).u64(e.size).u16(rel.len() as u16).bytes(rel);
            if !link.send(FILE_BEGIN, &b.0) {
                fail = Some("连接已断开".into());
                break;
            }
            loop {
                if link.cancel_out.load(Relaxed) == id {
                    fail = Some("对方取消了接收".into());
                    break 'batch;
                }
                let n = match f.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(err) => {
                        fail = Some(format!("读取 {} 出错：{err}", e.rel));
                        break 'batch;
                    }
                };
                if !link.send(FILE_DATA, &buf[..n]) {
                    fail = Some("连接已断开".into());
                    break 'batch;
                }
                done += n as u64;
                if last.elapsed() >= PROGRESS_EVERY {
                    last = Instant::now();
                    let rate = done as f64 / start.elapsed().as_secs_f64().max(0.001);
                    ev(FileEvent::Progress { dir: Dir::Send, label: label.clone(), done, total, bytes_per_s: rate });
                }
            }
            if !link.send(FILE_END, &[]) {
                fail = Some("连接已断开".into());
                break;
            }
        }
        let mut end = Writer::with_capacity(5);
        end.u32(id).u8(fail.is_some() as u8);
        link.send(FILE_BATCH_END, &end.0);
        if skipped > 0 && fail.is_none() {
            fail = Some(format!("{skipped} 个文件无法读取，已跳过"));
        }
        match fail {
            None => ev(FileEvent::Done { dir: Dir::Send, label, total: done, items: Vec::new() }),
            Some(why) => ev(FileEvent::Failed { dir: Dir::Send, label, why }),
        }
    }
}

// ---- receiving --------------------------------------------------------------------

struct Incoming {
    id: u32,
    label: String,
    total: u64,
    done: u64,
    dest: PathBuf,
    /// Top-level name from the peer -> path it is saved under.
    tops: HashMap<String, PathBuf>,
    items: Vec<PathBuf>,
    /// The file being written: (handle, temp path, final path).
    cur: Option<(File, PathBuf, PathBuf)>,
    fail: Option<String>,
    start: Instant,
    last: Instant,
}

impl Incoming {
    fn drop_partial(&mut self) {
        if let Some((f, tmp, _)) = self.cur.take() {
            drop(f);
            let _ = fs::remove_file(tmp);
        }
    }

    fn begin(&mut self, kind: u8, path: &str) -> Result<()> {
        let comps = sanitize(path);
        let Some(top) = comps.first() else { bail!("无效的文件名") };
        let base = match self.tops.get(top) {
            Some(p) => p.clone(),
            None => {
                fs::create_dir_all(&self.dest).with_context(|| format!("无法创建 {}", self.dest.display()))?;
                let p = unique(&self.dest, top);
                self.tops.insert(top.clone(), p.clone());
                self.items.push(p.clone());
                p
            }
        };
        let full = comps[1..].iter().fold(base, |p, c| p.join(c));
        if kind == 1 {
            fs::create_dir_all(&full).with_context(|| format!("无法创建文件夹 {}", full.display()))?;
            return Ok(());
        }
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).with_context(|| format!("无法创建文件夹 {}", parent.display()))?;
        }
        let mut tmp = full.clone().into_os_string();
        tmp.push(PART);
        let tmp = PathBuf::from(tmp);
        let f = File::create(&tmp).with_context(|| format!("无法写入 {}", full.display()))?;
        self.cur = Some((f, tmp, full));
        Ok(())
    }

    fn end_file(&mut self) -> Result<()> {
        if let Some((f, tmp, full)) = self.cur.take() {
            drop(f);
            let target = if full.exists() { unique(full.parent().unwrap_or(&self.dest), &file_name(&full)) } else { full };
            fs::rename(&tmp, &target).with_context(|| format!("无法保存 {}", target.display()))?;
        }
        Ok(())
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn recv_loop(link: &Inner, mut rd: TcpStream, dest: DestFn, ev: EventFn) {
    let mut inc: Option<Incoming> = None;
    let why = loop {
        let (ty, body) = match read_msg(&mut rd) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break "closed by the other side".into(),
            Err(e) => break e.to_string(),
        };
        let mut r = Reader::new(&body);
        match ty {
            FILE_BATCH => {
                if let Some(mut old) = inc.take() {
                    old.drop_partial();
                }
                let (Some(id), Some(_count), Some(total), Some(label)) = (r.u32(), r.u32(), r.u64(), r.str8()) else {
                    continue;
                };
                ev(FileEvent::Progress { dir: Dir::Recv, label: label.clone(), done: 0, total, bytes_per_s: 0.0 });
                inc = Some(Incoming {
                    id,
                    label,
                    total,
                    done: 0,
                    dest: dest(),
                    tops: HashMap::new(),
                    items: Vec::new(),
                    cur: None,
                    fail: None,
                    start: Instant::now(),
                    last: Instant::now(),
                });
            }
            FILE_BEGIN | FILE_DATA | FILE_END => {
                let Some(b) = inc.as_mut() else { continue };
                if b.fail.is_some() {
                    continue; // waiting for the sender to see our cancel
                }
                let res = match ty {
                    FILE_BEGIN => {
                        b.drop_partial();
                        match (r.u8(), r.u64(), r.u16()) {
                            (Some(kind), Some(_size), Some(n)) => match r.bytes(n as usize) {
                                Some(p) => b.begin(kind, &String::from_utf8_lossy(p)),
                                None => Ok(()),
                            },
                            _ => Ok(()),
                        }
                    }
                    FILE_DATA => {
                        b.done += body.len() as u64;
                        match b.cur.as_mut() {
                            Some((f, _, full)) => {
                                f.write_all(&body).with_context(|| format!("写入 {} 出错", full.display()))
                            }
                            None => Ok(()),
                        }
                    }
                    _ => b.end_file(),
                };
                if let Err(e) = res {
                    b.drop_partial();
                    b.fail = Some(format!("{e:#}"));
                    let mut c = Writer::with_capacity(4);
                    c.u32(b.id);
                    link.send(FILE_CANCEL, &c.0);
                } else if b.last.elapsed() >= PROGRESS_EVERY {
                    b.last = Instant::now();
                    let rate = b.done as f64 / b.start.elapsed().as_secs_f64().max(0.001);
                    ev(FileEvent::Progress {
                        dir: Dir::Recv,
                        label: b.label.clone(),
                        done: b.done,
                        total: b.total,
                        bytes_per_s: rate,
                    });
                }
            }
            FILE_BATCH_END => {
                let (Some(id), Some(status)) = (r.u32(), r.u8()) else { continue };
                let Some(mut b) = inc.take_if(|b| b.id == id) else { continue };
                b.drop_partial();
                let label = b.label.clone();
                match (b.fail.take(), status) {
                    (None, 0) => ev(FileEvent::Done { dir: Dir::Recv, label, total: b.done, items: b.items }),
                    (Some(why), _) => ev(FileEvent::Failed { dir: Dir::Recv, label, why }),
                    (None, _) => ev(FileEvent::Failed { dir: Dir::Recv, label, why: "对方中止了发送".into() }),
                }
            }
            FILE_CANCEL => {
                if let Some(id) = r.u32() {
                    link.cancel_out.store(id, Relaxed);
                }
            }
            FILE_NOTICE => ev(FileEvent::Notice(String::from_utf8_lossy(&body).into_owned())),
            _ => {}
        }
    };
    if let Some(mut b) = inc.take() {
        b.drop_partial();
        ev(FileEvent::Failed { dir: Dir::Recv, label: b.label.clone(), why: "连接已断开".into() });
    }
    link.closed.store(true, Relaxed);
    link.queue.lock().unwrap().take();
    let _ = rd.shutdown(Shutdown::Both);
    ev(FileEvent::Closed(why));
}

/// Path components that are safe to create under the destination: no "..", no roots or drive
/// letters, no characters Windows can't store, no reserved device names.
pub fn sanitize(path: &str) -> Vec<String> {
    let mut out = Vec::new();
    for c in path.split(['/', '\\']) {
        if c.is_empty() || c == "." {
            continue;
        }
        if c == ".." {
            return Vec::new();
        }
        let mut s: String = c
            .chars()
            .map(|ch| match ch {
                '\0'..='\x1f' | '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
                _ => ch,
            })
            .collect();
        while s.ends_with('.') || s.ends_with(' ') {
            s.pop();
        }
        if s.is_empty() {
            s.push('_');
        }
        let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
        let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (stem.len() == 4
                && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.as_bytes()[3].is_ascii_digit());
        if reserved {
            s.insert(0, '_');
        }
        if s.len() > 240 {
            let mut n = 240;
            while !s.is_char_boundary(n) {
                n -= 1;
            }
            s.truncate(n);
        }
        out.push(s);
    }
    out
}

/// `dir/name`, or `dir/stem (n).ext` with the first n that is free.
pub fn unique(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !exists(&p) {
        return p;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for n in 1..10_000 {
        let p = dir.join(format!("{stem} ({n}){ext}"));
        if !exists(&p) {
            return p;
        }
    }
    dir.join(format!("{stem} ({}){ext}", crate::net::now_us()))
}

fn exists(p: &Path) -> bool {
    let mut part = p.as_os_str().to_owned();
    part.push(PART);
    fs::symlink_metadata(p).is_ok() || fs::symlink_metadata(PathBuf::from(part)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::mpsc::sync_channel;

    #[test]
    fn sanitizes_paths() {
        assert_eq!(sanitize("a/b/c.txt"), ["a", "b", "c.txt"]);
        assert_eq!(sanitize("../etc/passwd"), Vec::<String>::new());
        assert_eq!(sanitize("a/../../b"), Vec::<String>::new());
        assert_eq!(sanitize("/abs//x"), ["abs", "x"]);
        assert_eq!(sanitize("C:\\Windows\\x"), ["C_", "Windows", "x"]);
        assert_eq!(sanitize("what?.txt "), ["what_.txt"]);
        assert_eq!(sanitize("con.txt"), ["_con.txt"]);
        assert_eq!(sanitize("COM1"), ["_COM1"]);
        assert_eq!(sanitize("COMPUTER"), ["COMPUTER"]);
        assert_eq!(sanitize("..."), ["_"]);
    }

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("uulan-files-{tag}-{}", crate::net::now_us()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn unique_names() {
        let d = tmpdir("unique");
        assert_eq!(unique(&d, "a.txt"), d.join("a.txt"));
        fs::write(d.join("a.txt"), b"x").unwrap();
        assert_eq!(unique(&d, "a.txt"), d.join("a (1).txt"));
        fs::write(d.join("a (1).txt.uulanpart"), b"x").unwrap();
        assert_eq!(unique(&d, "a.txt"), d.join("a (2).txt"));
        fs::create_dir(d.join("dir")).unwrap();
        assert_eq!(unique(&d, "dir"), d.join("dir (1)"));
        assert_eq!(unique(&d, ".hidden"), d.join(".hidden"));
        let _ = fs::remove_dir_all(d);
    }

    /// A viewer and a host link over loopback: a folder tree goes one way, a file the other.
    #[test]
    fn round_trip() {
        let src = tmpdir("src");
        fs::create_dir_all(src.join("tree/sub/empty")).unwrap();
        fs::write(src.join("tree/a.bin"), vec![7u8; FILE_CHUNK * 2 + 123]).unwrap();
        fs::write(src.join("tree/sub/b.txt"), b"hello").unwrap();
        fs::write(src.join("single.txt"), b"one").unwrap();
        let (to_host, to_viewer) = (tmpdir("host"), tmpdir("viewer"));
        fs::write(to_host.join("single.txt"), b"already here").unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (htx, hrx) = sync_channel(16);
        let host_dest = to_host.clone();
        let host = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let (ty, body) = read_msg(&mut s).unwrap();
            assert_eq!(ty, FILE_HELLO);
            assert_eq!(FileLink::hello_token(&body), Some(42));
            let ev: EventFn = Arc::new(move |e| {
                let _ = htx.send(e);
            });
            FileLink::accept(s, Arc::new(move || host_dest.clone()), ev).unwrap()
        });
        let (vtx, vrx) = sync_channel(16);
        let viewer_dest = to_viewer.clone();
        let viewer = FileLink::connect(
            addr,
            42,
            Arc::new(move || viewer_dest.clone()),
            Arc::new(move |e| {
                let _ = vtx.send(e);
            }),
        )
        .unwrap();
        let host = host.join().unwrap();

        assert!(viewer.send(vec![src.join("tree"), src.join("single.txt")]));
        assert!(host.send(vec![src.join("single.txt")]));
        // Both of a side's batches finish in either order: collect until each is in.
        let wait = |rx: &Receiver<FileEvent>| {
            let (mut sent, mut got) = (false, None);
            while !sent || got.is_none() {
                match rx.recv_timeout(Duration::from_secs(10)).expect("event") {
                    FileEvent::Done { dir: Dir::Send, .. } => sent = true,
                    FileEvent::Done { dir: Dir::Recv, items, .. } => got = Some(items),
                    FileEvent::Failed { why, .. } => panic!("{why}"),
                    _ => {}
                }
            }
            got.unwrap()
        };
        let got = wait(&hrx);
        assert_eq!(got, vec![to_host.join("tree"), to_host.join("single (1).txt")]);
        assert_eq!(fs::read(to_host.join("tree/a.bin")).unwrap().len(), FILE_CHUNK * 2 + 123);
        assert_eq!(fs::read(to_host.join("tree/sub/b.txt")).unwrap(), b"hello");
        assert!(to_host.join("tree/sub/empty").is_dir());
        assert_eq!(fs::read(to_host.join("single (1).txt")).unwrap(), b"one");
        assert_eq!(fs::read(to_host.join("single.txt")).unwrap(), b"already here");
        assert_eq!(wait(&vrx), vec![to_viewer.join("single.txt")]);

        viewer.close();
        loop {
            if let FileEvent::Closed(_) = hrx.recv_timeout(Duration::from_secs(5)).unwrap() {
                break;
            }
        }
        assert!(host.is_closed());
        for d in [src, to_host, to_viewer] {
            let _ = fs::remove_dir_all(d);
        }
    }
}
