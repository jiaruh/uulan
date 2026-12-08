import CoreGraphics
import CVirtualDisplay
import Foundation
import UulanAppleCore

/// A display of the host's own making for a Mac that has none: its monitor went into deep
/// standby and dropped off the bus (waking can't bring it back), or it's unplugged. macOS then
/// shows a 1920x1080 60 Hz placeholder, which sessions would otherwise stream. This one takes
/// the viewer's screen size and scale (Hello's screen trailer) and goes away 15 s after the last
/// session using it ends (a reconnect in between keeps it, and the windows on it).
final class VirtualScreen {
    struct Spec: Equatable, CustomStringConvertible {
        var pixelWidth: Int
        var pixelHeight: Int
        var hiDPI: Bool
        var hz: Int

        var logicalWidth: Int { hiDPI ? pixelWidth / 2 : pixelWidth }
        var logicalHeight: Int { hiDPI ? pixelHeight / 2 : pixelHeight }
        /// macOS remembers a display's resolution and arrangement by vendor and serial: one per
        /// spec, so another spec's never comes back.
        var serial: UInt32 {
            (hiDPI ? 1 << 31 : 0) | (hz > 60 ? 1 << 30 : 0) | UInt32(pixelWidth & 0x3FFF) << 15 | UInt32(pixelHeight & 0x7FFF)
        }

        var description: String {
            "\(pixelWidth)x\(pixelHeight)" + (hiDPI ? " (HiDPI, looks like \(logicalWidth)x\(logicalHeight))" : "") + " \(hz)Hz"
        }
    }

    /// EDID vendor of ours: not a valid PNP ID, so no real monitor has it.
    static let vendor: UInt32 = 0x7575
    // macOS's placeholder for no display: vendor 'unkn', model 'virt'.
    private static let placeholderVendor: UInt32 = 0x756E_6B6E
    private static let placeholderModel: UInt32 = 0x7669_7274

    private static let lock = NSLock()
    private static var current: VirtualScreen?
    private static var users = 0
    private static var removal: DispatchWorkItem?
    private static let queue = DispatchQueue(label: "uulan.virtual-screen")

    private let handle: UnsafeMutableRawPointer
    let id: CGDirectDisplayID
    let spec: Spec

    /// UULAN_VIRTUAL_DISPLAY=always: sessions stream the virtual display even with real ones
    /// around (it extends the desktop). For testing it, and the multi-display work it's meant for.
    static let forced = ProcessInfo.processInfo.environment["UULAN_VIRTUAL_DISPLAY"] == "always"

    /// The displays the Mac really has: active, neither macOS's placeholder nor ours.
    static func realDisplays() -> [CGDirectDisplayID] {
        lock.lock()
        let ours = current?.id
        lock.unlock()
        return activeDisplays().filter { $0 != ours && !isPlaceholder($0) && CGDisplayVendorNumber($0) != vendor }
    }

    static func isPlaceholder(_ id: CGDirectDisplayID) -> Bool {
        CGDisplayVendorNumber(id) == placeholderVendor && CGDisplayModelNumber(id) == placeholderModel
    }

    private static func activeDisplays() -> [CGDirectDisplayID] {
        var n: UInt32 = 0
        CGGetActiveDisplayList(0, nil, &n)
        var ids = [CGDirectDisplayID](repeating: 0, count: Int(n))
        CGGetActiveDisplayList(n, &ids, &n)
        return Array(ids.prefix(Int(n)))
    }

    /// The display for a viewer showing the session on `screen` (pixels, scale in percent);
    /// without one (older viewers), the requested stream size, else 1920x1080.
    static func spec(screen: (Int, Int, Int)?, reqW: Int, reqH: Int, fps: Int) -> Spec {
        var (w, h, scale) = screen ?? (reqW >= 640 && reqH >= 480 ? (reqW, reqH, 100) : (1920, 1080, 100))
        // At most 8K; even sizes, so a HiDPI mode is exactly half.
        let fit = min(1, 7680 / Double(w), 4320 / Double(h))
        w = max(640, Int(Double(w) * fit)) & ~1
        h = max(480, Int(Double(h) * fit)) & ~1
        // Scaled like the viewer's screen (a 4K monitor at 150% or more, a phone or iPad), when
        // half its size is still a usable desktop; and past 3440x1800, which macOS won't show at 1x
        // on a virtual display (3840x2160 at 1x comes out as 1920x1080).
        let hiDPI = (scale >= 150 && w / 2 >= 960 && h / 2 >= 540) || w > 3440 || h > 1800
        return Spec(pixelWidth: w, pixelHeight: h, hiDPI: hiDPI, hz: fps > 60 ? 120 : 60)
    }

    /// The virtual display for a session starting while the Mac has no display of its own: made,
    /// or the one still there from the last session (remade if it's idle and `spec` differs).
    /// Held until `release()`. Nil if it can't be made.
    static func acquire(_ spec: Spec) -> CGDirectDisplayID? {
        lock.lock()
        defer { lock.unlock() }
        removal?.cancel()
        removal = nil
        // (Gone if macOS dropped it.)
        if let cur = current, cur.spec == spec || users > 0, activeDisplays().contains(cur.id) {
            users += 1
            return cur.id
        }
        if let old = current {
            current = nil
            log("virtual display \(old.id) removed (remade as \(spec))")
        }
        guard let made = VirtualScreen(spec) else { return nil }
        current = made
        users += 1
        return made.id
    }

    /// A session that `acquire`d ended: the display goes 15 s after the last one.
    static func release() {
        lock.lock()
        defer { lock.unlock() }
        users = max(0, users - 1)
        guard users == 0, current != nil else { return }
        let work = DispatchWorkItem {
            lock.lock()
            defer { lock.unlock() }
            guard users == 0, let cur = current else { return }
            current = nil
            log("virtual display \(cur.id) removed (no session)")
        }
        removal = work
        queue.asyncAfter(deadline: .now() + 15, execute: work)
    }

    private init?(_ spec: Spec) {
        var displayId: CGDirectDisplayID = 0
        guard let handle = uulan_vd_create(
            "uulan 虚拟屏幕", UInt32(spec.pixelWidth), UInt32(spec.pixelHeight), spec.hiDPI, UInt32(spec.hz),
            Self.vendor, spec.serial, &displayId
        ) else {
            log("virtual display: could not be made (\(spec))")
            return nil
        }
        self.handle = handle
        self.id = displayId
        self.spec = spec
        // It comes online asynchronously.
        let deadline = Date().addingTimeInterval(3)
        while !Self.activeDisplays().contains(id) && Date() < deadline {
            Thread.sleep(forTimeInterval: 0.05)
        }
        guard Self.activeDisplays().contains(id) else {
            log("virtual display \(id) did not come online within 3 s")
            return nil
        }
        let mode = Self.configure(id, spec)
        log("virtual display \(id) made: \(spec), mode \(mode)")
    }

    deinit {
        uulan_vd_destroy(handle)
    }

    /// Makes the display the main one if macOS's placeholder is still around (not when there are
    /// real displays: forced). Its mode needs nothing: it has only the one asked for. Returns what
    /// it shows, for the log (this process may never see the modes of a display it made after
    /// using CoreGraphics: then the spec is all there is).
    private static func configure(_ id: CGDirectDisplayID, _ spec: Spec) -> String {
        if CGDisplayIsMain(id) == 0 && activeDisplays().allSatisfy({ $0 == id || isPlaceholder($0) }) {
            var cfg: CGDisplayConfigRef?
            if CGBeginDisplayConfiguration(&cfg) == .success {
                // The main display is the one at the origin.
                CGConfigureDisplayOrigin(cfg, id, 0, 0)
                for other in activeDisplays() where other != id {
                    CGConfigureDisplayOrigin(cfg, other, Int32(spec.logicalWidth), 0)
                }
                CGCompleteDisplayConfiguration(cfg, .forSession)
            }
        }
        let main = CGDisplayIsMain(id) != 0 ? ", main" : ""
        guard let now = CGDisplayCopyDisplayMode(id) else { return "not listed in this process\(main)" }
        return "\(now.pixelWidth)x\(now.pixelHeight) as \(now.width)x\(now.height) \(Int(now.refreshRate))Hz\(main)"
    }

    /// The spec of the display this process made, if `id` is it (for when CoreGraphics doesn't
    /// list its mode here).
    static func spec(of id: CGDirectDisplayID) -> Spec? {
        lock.lock()
        defer { lock.unlock() }
        return current.flatMap { $0.id == id ? $0.spec : nil }
    }
}
