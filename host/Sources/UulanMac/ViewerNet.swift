import CUulan
import Foundation

// Viewer side of the protocol: this Mac controls another uulan host (Mac or Windows).
// The connection itself (TCP control, UDP reassembly with NACK, clock sync, telemetry, input,
// the sound jitter queue) is the Rust code the Windows viewer uses too (uulan_core::net),
// through client/src/mac/net_ffi.rs; this file only wraps it for ViewerWindow.

/// A display the remote host offers (HelloAck).
struct RemoteDisplay {
    let id: UInt32
    let width: Int
    let height: Int
    let main: Bool
    let name: String
}

struct ViewerParams {
    var host: String
    var port: UInt16 = 47800
    var password: String
    /// 0 = the display's native size (the window's viewport limits it afterwards).
    var width = 0
    var height = 0
    var fps = 60
    var kbps = 50_000
    var hevc = false
    var audio = true
    var clipboard = true
    var chroma444 = false
    /// 0 = the host's main display.
    var displayId: UInt32 = 0
    /// Ask the host to draw its pointer into the video (no local cursor).
    var cursorInVideo = false
    /// The window's video area in physical pixels on an in-place reconnect: sent after the
    /// password, so the host starts the stream at that size (hosts that don't know it ignore it).
    var viewport: (width: Int, height: Int)? = nil
}

struct ViewerInfo {
    var token: UInt32 = 0
    var udpPort: UInt16 = 0
    var width = 0
    var height = 0
    var fps = 0
    var kbps = 0
    var hevc = false
    var chroma444 = false
    var audio = false
    var clipboard = false
    /// Files copied on either side paste on the other (P.flagFileClip).
    var fileClip = false
    /// Bidirectional virtual file clipboard (P.flagFileClipBidir).
    var fileClipBidir = false
    /// The host's files can be browsed and downloaded (从对方下载…).
    var fileBrowse = false
    /// The host takes loss / RTT reports (U_TELEMETRY) and adapts the bitrate to them.
    var telemetry = false
    var displayId: UInt32 = 0
    var displays: [RemoteDisplay] = []
    var hostName = ""
    var hostOS: UInt8 = P.osMac
    /// The host's IPv4 address as connected to (the file connection goes there too).
    var peerIP = ""

    var osName: String { hostOS == P.osWindows ? "Windows" : "Mac" }
}

struct VideoFrame {
    let id: UInt32
    let key: Bool
    let data: [UInt8]
}

enum ViewerEvent {
    case cursorShape(id: UInt32, hotX: Int, hotY: Int, w: Int, h: Int, bgra: [UInt8])
    case cursorSet(UInt32)
    case clipboard(String)
    /// Files were copied on the host: JSON {id, label, files, total, tops} (uulan.h).
    case clipboardFiles(String)
    /// The host's privacy screen state (P.privacyOff / On / Unsupported).
    case privacy(UInt8)
    /// Something the user should read (the host is on its lock screen…): shown as a toast.
    case notice(String)
    /// The stream changed size; frames from `first` on are encoded at w×h (sent right before it).
    case streamSize(w: Int, h: Int, first: UInt32)
    /// The session is over (host closed it, network error). Sent once, not after close().
    case closed(String)
}

struct ViewerError: Error, CustomStringConvertible {
    let description: String
    init(_ s: String) { description = s }
}

/// Counters for the stats overlay since the connection started. Read with `ViewerSession.stats()`.
struct ViewerStats {
    var frames = 0
    var bytes = 0
    var rttUs: UInt64 = 0
}

private func takeString(_ p: UnsafeMutablePointer<CChar>?) -> String? {
    guard let p else { return nil }
    defer { uulan_free_string(p) }
    return String(cString: p)
}

final class ViewerSession {
    let params: ViewerParams
    let info: ViewerInfo

    /// Video access units in decode order, starting at a keyframe. Called on the connection's
    /// receive thread: queue the frame and return, never wait (NACK timing runs on that thread).
    var onFrame: ((VideoFrame) -> Void)?
    /// Control events (event thread).
    var onEvent: ((ViewerEvent) -> Void)?

    private let h: OpaquePointer
    private let tcpFd: Int32
    private let lock = NSLock()
    private var started = false
    private var stopped = false
    private var awdl: AwdlGuard.Hold?   // set in start(), released when the session ends

    private init(params: ViewerParams, info: ViewerInfo, handle: OpaquePointer, tcpFd: Int32) {
        self.params = params
        self.info = info
        self.h = handle
        self.tcpFd = tcpFd
    }

    deinit {
        uulan_net_close(h)
        uulan_net_free(h)
    }

    /// Blocking: TCP connect + Hello/HelloAck + UDP socket. Call `start()` after setting the callbacks.
    static func connect(_ p: ViewerParams) throws -> ViewerSession {
        var req: [String: Any] = [
            "host": p.host, "port": Int(p.port), "password": p.password,
            "width": p.width, "height": p.height, "fps": p.fps, "kbps": p.kbps, "hevc": p.hevc,
            "audio": p.audio, "clipboard": p.clipboard, "chroma_444": p.hevc && p.chroma444 && hevc444Supported(),
            "display_id": Int(p.displayId), "cursor_in_video": p.cursorInVideo,
        ]
        if let v = p.viewport, v.width > 0, v.height > 0 {
            req["viewport_w"] = v.width
            req["viewport_h"] = v.height
        }
        guard let data = try? JSONSerialization.data(withJSONObject: req),
              let json = String(data: data, encoding: .utf8) else { throw ViewerError("参数无效") }
        var err: UnsafeMutablePointer<CChar>?
        guard let handle = uulan_net_connect(json, &err) else {
            throw ViewerError(takeString(err) ?? "连接失败")
        }
        guard let text = takeString(uulan_net_info(handle)),
              let o = (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? [String: Any] else {
            uulan_net_close(handle)
            uulan_net_free(handle)
            throw ViewerError("被控端回应异常")
        }
        func int(_ k: String) -> Int { (o[k] as? NSNumber)?.intValue ?? 0 }
        func bool(_ k: String) -> Bool { (o[k] as? NSNumber)?.boolValue ?? false }
        var info = ViewerInfo()
        info.token = UInt32(truncatingIfNeeded: int("token"))
        info.udpPort = UInt16(truncatingIfNeeded: int("udp_port"))
        info.width = int("width")
        info.height = int("height")
        info.fps = int("fps")
        info.kbps = int("kbps")
        info.hevc = bool("hevc")
        info.chroma444 = bool("chroma_444")
        info.audio = bool("audio")
        info.clipboard = bool("clipboard")
        info.fileClip = bool("file_clip")
        info.fileClipBidir = bool("file_clip_bidir")
        info.fileBrowse = bool("file_browse")
        info.telemetry = bool("telemetry")
        info.displayId = UInt32(truncatingIfNeeded: int("display_id"))
        info.displays = (o["displays"] as? [[String: Any]] ?? []).map { d in
            RemoteDisplay(id: (d["id"] as? NSNumber)?.uint32Value ?? 0,
                          width: (d["width"] as? NSNumber)?.intValue ?? 0,
                          height: (d["height"] as? NSNumber)?.intValue ?? 0,
                          main: (d["main"] as? NSNumber)?.boolValue ?? false,
                          name: d["name"] as? String ?? "")
        }
        info.hostName = o["host_name"] as? String ?? ""
        info.hostOS = UInt8(truncatingIfNeeded: int("host_os"))
        info.peerIP = o["peer_ip"] as? String ?? ""
        return ViewerSession(params: p, info: info, handle: handle, tcpFd: Int32(truncatingIfNeeded: int("tcp_fd")))
    }

    func start() {
        lock.lock()
        if stopped || started {
            lock.unlock()
            return
        }
        started = true
        lock.unlock()
        awdl = AwdlGuard.shared.hold(fd: tcpFd, label: "connection to \(params.host)")
        // The two callback threads keep this object alive until both have ended.
        let ctx = Unmanaged.passRetained(self).toOpaque()
        uulan_net_start(h, ctx, viewerFrameCallback, viewerEventCallback, viewerReleaseCallback)
    }

    /// Ends the session: the host sees the TCP connection close at once. No `.closed` event follows.
    func close() {
        lock.lock()
        let was = stopped
        stopped = true
        let hold = awdl
        awdl = nil
        lock.unlock()
        guard !was else { return }
        hold?.release()
        uulan_net_close(h)
    }

    fileprivate func deliver(_ ev: ViewerEvent) {
        if case .closed = ev {
            lock.lock()
            let was = stopped
            stopped = true
            let hold = awdl
            awdl = nil
            lock.unlock()
            hold?.release()
            if was { return }
        }
        onEvent?(ev)
    }

    func stats() -> ViewerStats {
        var frames: UInt64 = 0, bytes: UInt64 = 0, rtt: UInt64 = 0
        uulan_net_stats(h, &frames, &bytes, &rtt)
        return ViewerStats(frames: Int(frames), bytes: Int(bytes), rttUs: rtt)
    }

    // MARK: input (any thread)

    /// `sc`: PC Set-1 scancode (0xE0xx = extended). Repeats are recognised on the Rust side.
    func key(_ sc: UInt16, down: Bool, isRepeat: Bool = false) { uulan_net_key(h, sc, down) }

    /// Would this key down (as sent, after any Ctrl/Cmd swap) paste on the host, given the keys held?
    func isPaste(_ sc: UInt16) -> Bool { uulan_net_is_paste(h, sc) }

    /// 0..65535 over the stream.
    func mouseMove(_ x: UInt16, _ y: UInt16) { uulan_net_mouse_move(h, x, y) }

    /// Game mode: relative mouse delta.
    func mouseRelative(dx: Int16, dy: Int16) { uulan_net_mouse_relative(h, Int32(dx), Int32(dy)) }

    /// 0 left, 1 right, 2 middle, 3 back, 4 forward. `atCurrent`: game mode (click at current pointer).
    func mouseButton(_ b: UInt8, down: Bool, _ x: UInt16, _ y: UInt16, atCurrent: Bool = false) {
        uulan_net_mouse_button(h, b, down, x, y, atCurrent)
    }

    /// 1/120 notch units; dy > 0 scrolls up, dx > 0 scrolls right.
    func scroll(dx: Int16, dy: Int16) { uulan_net_scroll(h, dx, dy) }

    func releaseAll() { uulan_net_release_all(h) }

    func clipboard(_ text: String) { uulan_net_clipboard(h, text) }

    func clipboardFiles(_ clipJson: String) { uulan_net_clipboard_files(h, clipJson) }

    func withdrawClipboardFiles() { uulan_net_withdraw_clipboard_files(h) }

    // MARK: bidirectional file clipboard FFI helpers

    static func decodeClip(_ bytes: [UInt8]) -> [String: Any]? {
        let jsonStr: String? = bytes.withUnsafeBufferPointer { buf in
            takeString(uulan_clip_decode(buf.baseAddress, buf.count))
        }
        guard let jsonStr,
              let obj = (try? JSONSerialization.jsonObject(with: Data(jsonStr.utf8))) as? [String: Any]
        else { return nil }
        return obj
    }

    static func offerViewerFiles(viewerId: UInt64, paths: [String]) -> String? {
        guard !paths.isEmpty,
              let data = try? JSONSerialization.data(withJSONObject: paths),
              let json = String(data: data, encoding: .utf8)
        else { return nil }
        return takeString(uulan_viewer_offer_files(viewerId, json))
    }

    static func clearViewerFiles(viewerId: UInt64) {
        uulan_viewer_clear_files(viewerId)
    }

    static func connectViewerFileLink(viewerId: UInt64, host: String, port: UInt16, token: UInt32) throws {
        var err: UnsafeMutablePointer<CChar>?
        guard uulan_viewer_file_connect(viewerId, host, port, token, &err) else {
            throw ViewerError(takeString(err) ?? "无法建立文件连接")
        }
    }

    static func closeViewerFileLink(viewerId: UInt64) {
        uulan_viewer_file_close(viewerId)
    }

    static func fetchViewerClip(viewerId: UInt64, clip: UInt32) -> Result<[String], ViewerError> {
        parseClipFetchResult(uulan_files_fetch(viewerId, clip))
    }

    static func listViewerClip(viewerId: UInt64, clip: UInt32) -> Result<[[String: Any]], ViewerError> {
        parseClipListResult(uulan_files_list_clip(viewerId, clip))
    }

    static func fetchHostClip(token: UInt32, clip: UInt32) -> Result<[String], ViewerError> {
        parseClipFetchResult(uulan_host_files_fetch(token, clip))
    }

    static func listHostClip(token: UInt32, clip: UInt32) -> Result<[[String: Any]], ViewerError> {
        parseClipListResult(uulan_host_files_list(token, clip))
    }

    private static func parseClipFetchResult(_ ptr: UnsafeMutablePointer<CChar>?) -> Result<[String], ViewerError> {
        let text = takeString(ptr) ?? ""
        let o = (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? [String: Any]
        if let paths = o?["paths"] as? [String], !paths.isEmpty {
            return .success(paths)
        }
        return .failure(ViewerError(o?["error"] as? String ?? "对方电脑没有回应"))
    }

    private static func parseClipListResult(_ ptr: UnsafeMutablePointer<CChar>?) -> Result<[[String: Any]], ViewerError> {
        let text = takeString(ptr) ?? ""
        let o = (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? [String: Any]
        if let entries = o?["entries"] as? [[String: Any]] {
            return .success(entries)
        }
        return .failure(ViewerError(o?["error"] as? String ?? "对方电脑没有回应"))
    }

    /// The window's video area in physical pixels.
    func viewport(_ width: Int, _ height: Int) {
        uulan_net_viewport(h, UInt32(clamping: max(width, 0)), UInt32(clamping: max(height, 0)))
    }

    func visibility(_ visible: Bool) { uulan_net_visible(h, visible) }

    func privacy(_ on: Bool) { uulan_net_privacy(h, on) }

    func filePull() { uulan_net_file_pull(h) }

    func requestKeyframe() { uulan_net_request_keyframe(h, false) }

    /// At most one request per 200 ms, shared by reassembly and the decoder.
    func requestKeyframeThrottled() { uulan_net_request_keyframe(h, true) }

    // MARK: sound (audio render thread)

    /// The host's sound format, once the first packet arrived.
    func audioFormat() -> (rate: Int, channels: Int)? {
        var rate: UInt32 = 0, ch: UInt16 = 0
        return uulan_net_audio_format(h, &rate, &ch) ? (Int(rate), Int(ch)) : nil
    }

    /// Fills `n` interleaved samples (silence where there is nothing); waits for `prebufferMs`
    /// after an underrun. Returns how many were real.
    func audioPop(_ out: UnsafeMutablePointer<Int16>, _ n: Int, prebufferMs: UInt32) -> Int {
        uulan_net_audio_pop(h, out, n, prebufferMs)
    }
}

// C callbacks from the Rust session's threads; `ctx` is the retained ViewerSession.

private func viewerFrameCallback(_ ctx: UnsafeMutableRawPointer?, _ data: UnsafePointer<UInt8>?, _ len: Int,
                                 _ id: UInt32, _ key: Bool) {
    guard let ctx, let data else { return }
    let s = Unmanaged<ViewerSession>.fromOpaque(ctx).takeUnretainedValue()
    guard let cb = s.onFrame else { return }
    cb(VideoFrame(id: id, key: key, data: Array(UnsafeBufferPointer(start: data, count: len))))
}

private func viewerEventCallback(_ ctx: UnsafeMutableRawPointer?, _ kind: UInt32, _ a: UInt32, _ b: UInt32,
                                 _ c: UInt32, _ d: UInt32, _ e: UInt32, _ data: UnsafePointer<UInt8>?, _ len: Int) {
    guard let ctx else { return }
    let s = Unmanaged<ViewerSession>.fromOpaque(ctx).takeUnretainedValue()
    let bytes = data.map { Array(UnsafeBufferPointer(start: $0, count: len)) } ?? []
    switch Int(kind) {
    case Int(UULAN_EV_CURSOR_SHAPE):
        s.deliver(.cursorShape(id: a, hotX: Int(b), hotY: Int(c), w: Int(d), h: Int(e), bgra: bytes))
    case Int(UULAN_EV_CURSOR_SET):
        s.deliver(.cursorSet(a))
    case Int(UULAN_EV_CLIPBOARD):
        s.deliver(.clipboard(String(decoding: bytes, as: UTF8.self)))
    case Int(UULAN_EV_CLIPBOARD_FILES):
        s.deliver(.clipboardFiles(String(decoding: bytes, as: UTF8.self)))
    case Int(UULAN_EV_PRIVACY):
        s.deliver(.privacy(UInt8(truncatingIfNeeded: a)))
    case Int(UULAN_EV_NOTICE):
        s.deliver(.notice(String(decoding: bytes, as: UTF8.self)))
    case Int(UULAN_EV_STREAM_SIZE):
        s.deliver(.streamSize(w: Int(a), h: Int(b), first: c))
    case Int(UULAN_EV_CLOSED):
        s.deliver(.closed(String(decoding: bytes, as: UTF8.self)))
    default:
        break
    }
}

private func viewerReleaseCallback(_ ctx: UnsafeMutableRawPointer?) {
    guard let ctx else { return }
    Unmanaged<ViewerSession>.fromOpaque(ctx).release()
}
