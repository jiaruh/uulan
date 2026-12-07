import AppKit
import CoreGraphics
import CoreMedia
import CUulan
import Darwin
import Foundation
import VideoToolbox

// `uulan --selftest [SECONDS]` (tools/selftest-mac.sh): this Mac's host and viewer against each
// other over 127.0.0.1, in one process, with no window. A temporary host on port 47910 with a
// random password captures and encodes the main display like a real session; the viewer side is
// ViewerSession (the Rust connection) with a VideoToolbox decoder instead of the window. No
// keyboard / mouse input, clipboard or privacy screen: those would act on this Mac for real.
// The report goes to stdout, everything else to ~/Library/Logs/uulan/selftest.log.

@_cdecl("ls_selftest")
public func ls_selftest(_ seconds: Int32) -> Int32 {
    if getenv("UULAN_SELFTEST_CHILD") == nil, let code = respawnResponsibleForSelf() {
        return code
    }
    return SelfTest(seconds: max(2, Int(seconds))).runOnMainThread()
}

@_silgen_name("responsibility_spawnattrs_setdisclaim")
private func responsibility_spawnattrs_setdisclaim(_ attr: UnsafeMutablePointer<posix_spawnattr_t?>, _ disclaim: Int32) -> Int32

/// Screen Recording is checked against the process "responsible" for us: started from a terminal
/// (or an editor, an agent), that's the terminal, which usually doesn't have it. Run again as our
/// own responsible process (what Chromium does for its helpers), so uulan.app's permission counts.
/// nil: couldn't, go on in this process.
private func respawnResponsibleForSelf() -> Int32? {
    guard let exe = Bundle.main.executablePath else { return nil }
    var attr: posix_spawnattr_t?
    guard posix_spawnattr_init(&attr) == 0 else { return nil }
    defer { posix_spawnattr_destroy(&attr) }
    guard responsibility_spawnattrs_setdisclaim(&attr, 1) == 0 else { return nil }
    setenv("UULAN_SELFTEST_CHILD", "1", 1)
    let argv: [UnsafeMutablePointer<CChar>?] = CommandLine.arguments.map { strdup($0) } + [nil]
    defer { argv.forEach { free($0) } }
    var pid: pid_t = 0
    guard posix_spawn(&pid, exe, nil, &attr, argv, environ) == 0 else { return nil }
    var status: Int32 = 0
    while waitpid(pid, &status, 0) < 0 && errno == EINTR {}
    // WIFEXITED / WEXITSTATUS
    return status & 0x7f == 0 ? (status >> 8) & 0xff : 2
}

private final class SelfTest {
    let seconds: Int
    let port: UInt16 = 47910
    let password = String(format: "%08x%08x", arc4random(), arc4random())
    private var logDir = ""
    private var logPath = ""
    private var reportFd = STDOUT_FILENO
    private var passed = 0
    private var failed = 0
    private let lock = NSLock()
    private var hostSession: Bool?

    init(seconds: Int) { self.seconds = seconds }

    /// The host delivers status on the main queue and its capture may need the main run loop:
    /// the test runs on its own thread while this one spins the run loop.
    func runOnMainThread() -> Int32 {
        openLog()
        var code: Int32 = 2
        let done = DispatchSemaphore(value: 0)
        let t = Thread { [self] in
            code = run()
            done.signal()
        }
        t.name = "uulan.selftest"
        t.start()
        let deadline = Date().addingTimeInterval(Double(seconds) + 90)
        while done.wait(timeout: .now()) == .timedOut {
            if Date() > deadline {
                say("✗ 超时：自测没有按时结束（详见 \(logPath)）")
                return 2
            }
            RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.05))
        }
        return code
    }

    // MARK: report

    private func openLog() {
        logDir = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Logs/uulan").path
        try? FileManager.default.createDirectory(atPath: logDir, withIntermediateDirectories: true)
        logPath = logDir + "/selftest.log"
        let fd = open(logPath, O_WRONLY | O_CREAT | O_TRUNC, 0o644)
        guard fd >= 0 else { return }
        fflush(stdout)
        reportFd = dup(STDOUT_FILENO)
        dup2(fd, STDOUT_FILENO)
        dup2(fd, STDERR_FILENO)
        if fd > STDERR_FILENO { close(fd) }
    }

    private func say(_ s: String) {
        print("selftest: \(s)")
        let line = s + "\n"
        line.withCString { _ = write(reportFd, $0, strlen($0)) }
    }

    private func check(_ ok: Bool, _ what: String, _ detail: String = "") {
        if ok { passed += 1 } else { failed += 1 }
        say("\(ok ? "✓" : "✗") \(what)\(detail.isEmpty ? "" : "：\(detail)")")
    }

    private func note(_ s: String) { say("  \(s)") }

    private func finish() -> Int32 {
        if failed == 0 {
            say("通过（\(passed) 项）")
        } else {
            say("失败 \(failed) 项（共 \(passed + failed) 项），详细日志 \(logPath)")
        }
        return failed == 0 ? 0 : 1
    }

    /// Polls `cond` every 10 ms for up to `timeout` s.
    @discardableResult
    private func wait(_ timeout: Double, _ cond: () -> Bool) -> Bool {
        let end = Clock.nowUs() + UInt64(timeout * 1e6)
        while !cond() {
            if Clock.nowUs() >= end { return cond() }
            usleep(10_000)
        }
        return true
    }

    private func ms(since t: UInt64) -> Int { Int((Clock.nowUs() &- t) / 1000) }

    private var hostHasSession: Bool? {
        lock.lock(); defer { lock.unlock() }
        return hostSession
    }

    private func params(password pw: String? = nil, port p: UInt16? = nil, hevc: Bool,
                        clipboard: Bool = false, chroma444: Bool = false) -> ViewerParams {
        var v = ViewerParams(host: "127.0.0.1", password: pw ?? password)
        v.port = p ?? port
        v.fps = 60
        v.kbps = 20_000
        v.hevc = hevc
        v.audio = true
        v.clipboard = clipboard
        v.chroma444 = chroma444
        return v
    }

    // MARK: the test

    private func run() -> Int32 {
        let hevc = VTIsHardwareDecodeSupported(kCMVideoCodecType_HEVC)
        say("uulan 本机自测：被控端和控制端都在这台 Mac 上，经 127.0.0.1:\(port) 连接（\(hevc ? "HEVC" : "H.264")）")
        guard CGPreflightScreenCaptureAccess() else {
            check(false, "屏幕录制权限", "uulan.app 没有（系统设置 › 隐私与安全性 › 屏幕录制）")
            return finish()
        }
        var opts = HostOptions()
        opts.port = port
        opts.telemetryLogPath = logDir + "/selftest-telemetry.jsonl"
        unlink(opts.telemetryLogPath)
        let host: MacHost
        do {
            host = try MacHost.start(opts: opts, password: password)
        } catch {
            check(false, "启动被控端", "\(error)")
            return finish()
        }
        host.server.onStatus = { [weak self] s in
            guard let self else { return }
            lock.lock(); hostSession = s != nil; lock.unlock()
        }
        defer { host.server.shutdown() }

        // Connection errors the user sees.
        do {
            _ = try ViewerSession.connect(params(password: "wrong-\(password)", hevc: hevc))
            check(false, "密码错误时报错", "居然连上了")
        } catch {
            check("\(error)".contains("密码错误"), "密码错误时报错", "「\(error)」")
        }
        do {
            _ = try ViewerSession.connect(params(port: port + 9, hevc: hevc))
            check(false, "端口没人监听时报错", "居然连上了")
        } catch {
            check("\(error)".contains("对方没有运行被控端"), "端口没人监听时报错", "「\(error)」")
        }

        // Session A: the stream.
        var t0 = Clock.nowUs()
        var a: ViewerSession?
        do {
            a = try ViewerSession.connect(params(hevc: hevc))
        } catch {
            check(false, "连接", "\(error)")
            return finish()
        }
        // A scope of its own: `sa` must not outlive it (the release check below).
        var b: ViewerSession?
        do {
            let sa = a!
            let i = sa.info
            check(i.width > 0 && i.height > 0 && !i.displays.isEmpty && i.peerIP == "127.0.0.1" && i.hostOS == P.osMac,
                  "连接", "\(ms(since: t0)) ms，\(i.width)×\(i.height) @\(i.fps) \(i.hevc ? "HEVC" : "H.264") " +
                  "\(i.kbps / 1000) Mbit/s，显示器 \(i.displays.count) 个，被控端「\(i.hostName)」")
            let pa = Probe(hevc: i.hevc)
            pa.attach(sa)
            t0 = Clock.nowUs()
            sa.start()
            let first = wait(5) { pa.read { $0.firstFrameUs != 0 } }
            check(first && pa.read { $0.firstKey }, "第一帧",
                  first ? "\((pa.read { $0.firstFrameUs } &- t0) / 1000) ms，\(pa.read { $0.firstKey } ? "关键帧" : "不是关键帧")"
                        : "5 s 内没收到")
            let decoded = wait(3) { pa.decoder.snapshot().decoded > 0 }
            let d0 = pa.decoder.snapshot()
            check(decoded && d0.w == i.width && d0.h == i.height, "解码", "\(d0.w)×\(d0.h)，失败 \(d0.errors) 次")
            let cursor = wait(3) { pa.read { $0.cursorShapes } > 0 }
            check(cursor, "光标形状", "收到 \(pa.read { $0.cursorShapes }) 个")

            // The host forces at most one keyframe per 400 ms, and the stream started with one.
            Thread.sleep(forTimeInterval: 0.5)
            let k0 = pa.read { $0.keyframes }
            t0 = Clock.nowUs()
            sa.requestKeyframe()
            let key = wait(2) { pa.read { $0.keyframes } > k0 }
            check(key, "请求关键帧", key ? "\((pa.read { $0.lastKeyUs } &- t0) / 1000) ms 后收到" : "2 s 内没收到")

            let (f0, b0) = pa.read { ($0.frames, $0.bytes) }
            t0 = Clock.nowUs()
            streamMs.from = Int64(Date().timeIntervalSince1970 * 1000)
            Thread.sleep(forTimeInterval: Double(seconds))
            streamMs.to = Int64(Date().timeIntervalSince1970 * 1000)
            let dt = Double(Clock.nowUs() &- t0) / 1e6
            let (f1, b1) = pa.read { ($0.frames, $0.bytes) }
            let st = sa.stats()
            note(String(format: "画面：%d s 内 %d 帧（桌面静止时帧少），%.1f Mbit/s，RTT %.2f ms",
                        seconds, f1 - f0, Double(b1 - b0) * 8 / dt / 1e6, Double(st.rttUs) / 1000))
            check(st.frames > 0 && st.bytes > 0 && st.rttUs > 0, "统计",
                  "累计 \(st.frames) 帧、\(st.bytes / 1024) KB，RTT \(st.rttUs) µs")

            // The window gets smaller: the host re-sizes the stream.
            let n0 = pa.read { $0.sizes.count }
            sa.viewport(1280, 720)
            let resized = wait(5) {
                if pa.read({ $0.sizes.count }) > n0 { return true }
                sa.requestKeyframeThrottled()   // a still desktop sends no frames by itself
                return false
            }
            if resized, let (w, h, firstId) = pa.read({ $0.sizes.last }) {
                let ok = w <= 1280 && h <= 720 && wait(3) {
                    let d = pa.decoder.snapshot()
                    return d.w == w && d.h == h
                }
                let d = pa.decoder.snapshot()
                check(ok, "窗口变小后改尺寸", "\(w)×\(h)，从第 \(firstId) 帧起；解码 \(d.w)×\(d.h)")
            } else {
                check(false, "窗口变小后改尺寸", "5 s 内没收到新尺寸")
            }

            // Minimized and back.
            sa.visibility(false)
            Thread.sleep(forTimeInterval: 0.6)
            sa.visibility(true)
            let k1 = pa.read { $0.keyframes }
            sa.requestKeyframe()
            check(wait(2) { pa.read { $0.keyframes } > k1 }, "最小化后恢复", "恢复后请求的关键帧收到了")

            if i.audio {
                if wait(1, { sa.audioFormat() != nil }), let (rate, ch) = sa.audioFormat() {
                    var buf = [Int16](repeating: 0, count: 480 * max(ch, 1))
                    let n = buf.withUnsafeMutableBufferPointer { sa.audioPop($0.baseAddress!, $0.count, prebufferMs: 0) }
                    check(rate == 48_000 && ch > 0, "声音", "\(rate) Hz × \(ch)，取到 \(n) 个采样")
                } else {
                    note("声音：没收到声音包（这台 Mac 没在放声音时可能就没有），不算失败")
                }
            } else {
                note("声音：被控端没同意传声音")
            }
            check(pa.decoder.snapshot().errors == 0, "解码没有出错", "共解码 \(pa.decoder.snapshot().decoded) 帧")

            // Session B replaces A.
            do {
                b = try ViewerSession.connect(params(hevc: hevc))
            } catch {
                check(false, "第二个控制端连接", "\(error)")
            }
            let pb = Probe(hevc: hevc)
            if let sb = b {
                pb.attach(sb)
                sb.start()
                let replaced = wait(3) { !pa.read { $0.closed }.isEmpty }
                let why = pa.read { $0.closed.first } ?? ""
                check(replaced && why.contains("顶替"), "被新连接顶替", replaced ? "旧会话收到「\(why)」" : "3 s 内旧会话没收到断开")
                check(wait(5) { pb.read { $0.firstFrameUs != 0 } }, "新会话出画面")
                // The host ends B.
                host.server.disconnectCurrent()
                let ended = wait(3) { !pb.read { $0.closed }.isEmpty }
                let why2 = pb.read { $0.closed.first } ?? ""
                check(ended && why2.contains("被控端那边断开"), "被控端断开", ended ? "收到「\(why2)」" : "3 s 内没收到断开")
            }
            sa.close()
            b?.close()
        }

        // Session C: the viewer hangs up.
        var c: ViewerSession?
        do {
            c = try ViewerSession.connect(params(hevc: hevc))
        } catch {
            check(false, "第三个控制端连接", "\(error)")
        }
        if let sc = c {
            let pc = Probe(hevc: hevc)
            pc.attach(sc)
            sc.start()
            wait(5) { pc.read { $0.firstFrameUs != 0 } && self.hostHasSession == true }
            t0 = Clock.nowUs()
            sc.close()
            let hostEnded = wait(3) { self.hostHasSession == false }
            check(hostEnded, "控制端断开", hostEnded ? "被控端 \(ms(since: t0)) ms 后结束会话" : "被控端 3 s 内没结束会话")
            Thread.sleep(forTimeInterval: 0.5)
            check(pc.read { $0.closed.isEmpty }, "主动断开后不再报断开")
        }

        // Every ViewerSession is freed once its connection threads have ended.
        let alive = { [weak a, weak b, weak c] in [a, b, c].compactMap { $0 }.count }
        a = nil
        b = nil
        c = nil
        let freed = wait(3) { alive() == 0 }
        check(freed, "会话对象释放", freed ? "3 个都释放了" : "还剩 \(alive()) 个")

        // Session D: bidirectional virtual file clipboard loopback (C->H and H->C).
        runBidirFileClipTest(host: host, hevc: hevc)

        // Session E: HEVC 4:4:4 end-to-end hardware encode & decode loopback.
        runHevc444Test(host: host, hevc: hevc)

        host.server.shutdown()   // flushes the telemetry log
        latency(opts.telemetryLogPath)
        return finish()
    }

    /// Wall-clock ms of session A's streaming phase.
    private var streamMs: (from: Int64, to: Int64) = (0, 0)

    /// Medians over the host's 500 ms telemetry intervals while A was streaming: what the viewer
    /// reported (capture -> received, capture -> handed to the decoder) and the host's own times.
    private func latency(_ path: String) {
        guard let text = try? String(contentsOfFile: path, encoding: .utf8) else {
            check(false, "延迟", "没有遥测记录 \(path)")
            return
        }
        var e2e: [Double] = [], e2e95: [Double] = [], rx: [Double] = [], enc: [Double] = [], tx: [Double] = []
        for line in text.split(separator: "\n") {
            guard let o = (try? JSONSerialization.jsonObject(with: Data(line.utf8))) as? [String: Any],
                  o["event"] as? String == "interval", let ts = (o["ts_ms"] as? NSNumber)?.int64Value,
                  ts >= streamMs.from, ts <= streamMs.to,
                  let c = o["client"] as? [String: Any], let h = o["host"] as? [String: Any] else { continue }
            func ms(_ d: [String: Any], _ k: String) -> Double? { (d[k] as? NSNumber).map { $0.doubleValue / 1000 } }
            if let v = ms(c, "e2e_avg_us"), v > 0 { e2e.append(v) }
            if let v = ms(c, "e2e_p95_us"), v > 0 { e2e95.append(v) }
            if let v = ms(c, "cap_to_rx_avg_us"), v > 0 { rx.append(v) }
            if let v = ms(h, "encode_avg_us"), v > 0 { enc.append(v) }
            if let v = ms(h, "cap_to_tx_avg_us"), v > 0 { tx.append(v) }
        }
        func median(_ a: [Double]) -> Double {
            let s = a.sorted()
            return s.isEmpty ? 0 : s[s.count / 2]
        }
        let m = median(e2e)
        // Loopback: capture + 4K encode + reassembly. Far more means frames wait somewhere.
        check(!e2e.isEmpty && m < 50, "延迟", String(
            format: "%d 个 500 ms 区间的中位数：采集→交给解码 %.1f ms（p95 %.1f），采集→收到 %.1f，采集→发出 %.1f，编码 %.1f",
            e2e.count, m, median(e2e95), median(rx), median(tx), median(enc)))
    }
}

/// What one session delivered.
private final class Probe {
    private let lock = NSLock()
    var frames = 0
    var keyframes = 0
    var bytes = 0
    var firstFrameUs: UInt64 = 0
    var firstKey = false
    var lastKeyUs: UInt64 = 0
    var cursorShapes = 0
    var sizes: [(Int, Int, UInt32)] = []
    var clipFiles: [String] = []
    var closed: [String] = []
    let decoder: SelfTestDecoder

    init(hevc: Bool) { decoder = SelfTestDecoder(hevc: hevc) }

    func read<T>(_ f: (Probe) -> T) -> T {
        lock.lock(); defer { lock.unlock() }
        return f(self)
    }

    func attach(_ s: ViewerSession) {
        s.onFrame = { [self] f in
            let now = Clock.nowUs()
            lock.lock()
            frames += 1
            bytes += f.data.count
            if firstFrameUs == 0 {
                firstFrameUs = now
                firstKey = f.key
            }
            if f.key {
                keyframes += 1
                lastKeyUs = now
            }
            lock.unlock()
            decoder.decode(f)
        }
        s.onEvent = { [self] ev in
            lock.lock(); defer { lock.unlock() }
            switch ev {
            case .cursorShape: cursorShapes += 1
            case let .clipboardFiles(json): clipFiles.append(json)
            case let .streamSize(w, h, first): sizes.append((w, h, first))
            case let .closed(why): closed.append(why)
            default: break
            }
        }
    }
}

/// VideoToolbox decode without a display (the window's AVSampleBufferDisplayLayer needs one).
private final class SelfTestDecoder {
    private let queue = DispatchQueue(label: "uulan.selftest.decode", qos: .userInteractive)
    private let builder: SampleBuilder
    private var session: VTDecompressionSession?
    private var format: CMVideoFormatDescription?
    private let lock = NSLock()
    private var decoded = 0
    private var errors = 0
    private var size = (0, 0)

    init(hevc: Bool) { builder = SampleBuilder(hevc: hevc) }

    func snapshot() -> (decoded: Int, errors: Int, w: Int, h: Int) {
        lock.lock(); defer { lock.unlock() }
        return (decoded, errors, size.0, size.1)
    }

    private func failed() {
        lock.lock(); errors += 1; lock.unlock()
    }

    /// Any thread. Decodes on a queue of its own, as the window's VideoRenderer does: the
    /// connection's receive thread must not wait for the decoder.
    func decode(_ f: VideoFrame) {
        queue.async { [self] in decodeNow(f) }
    }

    private func decodeNow(_ f: VideoFrame) {
        guard let sb = builder.build(f), let fmt = builder.format else { return }
        if session == nil || format.map({ !CMFormatDescriptionEqual($0, otherFormatDescription: fmt) }) ?? true {
            if let s = session { VTDecompressionSessionInvalidate(s) }
            session = nil
            var s: VTDecompressionSession?
            let attrs = [kCVPixelBufferPixelFormatTypeKey: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange] as CFDictionary
            guard VTDecompressionSessionCreate(allocator: nil, formatDescription: fmt, decoderSpecification: nil,
                                               imageBufferAttributes: attrs, outputCallback: nil,
                                               decompressionSessionOut: &s) == noErr, let s else {
                failed()
                return
            }
            session = s
            format = fmt
        }
        guard let s = session else { return }
        let st = VTDecompressionSessionDecodeFrame(s, sampleBuffer: sb, flags: [], infoFlagsOut: nil) { [self] status, _, image, _, _ in
            lock.lock(); defer { lock.unlock() }
            if status == noErr, let image {
                decoded += 1
                size = (CVPixelBufferGetWidth(image), CVPixelBufferGetHeight(image))
            } else {
                errors += 1
            }
        }
        if st != noErr { failed() }
    }

    deinit {
        if let s = session { VTDecompressionSessionInvalidate(s) }
    }
}
