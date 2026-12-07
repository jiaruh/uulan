import AppKit
import Foundation
import UulanAppleCore

/// Privacy screen on the Mac host: a black window over every screen, so people at this Mac see
/// nothing of the remote session, left out of the capture (SCContentFilter excludingWindows) so
/// the viewer still sees the desktop. Above everything (shielding level), never key, mouse goes
/// through it (injected clicks reach the windows below). Main thread only.
final class PrivacyScreen {
    static let shared = PrivacyScreen()

    private var windows: [NSWindow] = []
    private var screenObserver: NSObjectProtocol?

    var isShown: Bool { !windows.isEmpty }

    /// Window numbers to leave out of the capture.
    var windowIDs: [CGWindowID] { windows.map { CGWindowID($0.windowNumber) } }

    /// Puts the windows up, fully transparent until `reveal()` (so no black frame is captured
    /// before the capture filter leaves them out). Returns their window IDs.
    func prepare() -> [CGWindowID] {
        if windows.isEmpty { build() }
        observeScreens()
        return windowIDs
    }

    func reveal() {
        for w in windows { w.alphaValue = 1 }
    }

    func hide() {
        if let o = screenObserver { NotificationCenter.default.removeObserver(o) }
        screenObserver = nil
        for w in windows { w.orderOut(nil) }
        windows.removeAll()
    }

    private func build() {
        for screen in NSScreen.screens {
            let w = NSWindow(contentRect: screen.frame, styleMask: [.borderless], backing: .buffered, defer: false)
            w.isReleasedWhenClosed = false
            w.backgroundColor = .black
            w.isOpaque = true
            w.hasShadow = false
            w.ignoresMouseEvents = true
            w.level = NSWindow.Level(rawValue: Int(CGShieldingWindowLevel()))
            w.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
            w.sharingType = .none
            w.alphaValue = 0
            let label = NSTextField(labelWithString: "此 Mac 正在被远程操作（uulan 隐私屏）")
            label.font = .systemFont(ofSize: 22)
            label.textColor = NSColor(white: 0.32, alpha: 1)
            label.sizeToFit()
            let content = NSView(frame: NSRect(origin: .zero, size: screen.frame.size))
            label.frame.origin = NSPoint(x: (content.bounds.width - label.frame.width) / 2,
                                         y: (content.bounds.height - label.frame.height) / 2)
            label.autoresizingMask = [.minXMargin, .maxXMargin, .minYMargin, .maxYMargin]
            content.addSubview(label)
            w.contentView = content
            w.setFrame(screen.frame, display: false)
            w.orderFrontRegardless()
            windows.append(w)
        }
    }

    /// A screen added or rearranged while it is up: new windows for the new layout, transparent
    /// until the session has left them out of the capture and calls `reveal()`.
    private func observeScreens() {
        guard screenObserver == nil else { return }
        screenObserver = NotificationCenter.default.addObserver(
            forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main
        ) { [weak self] _ in
            guard let self, self.isShown else { return }
            for w in self.windows { w.orderOut(nil) }
            self.windows.removeAll()
            self.build()
            self.onLayoutChange?(self.windowIDs)
        }
    }

    /// New window IDs after the screens changed (they are transparent until `reveal()`).
    var onLayoutChange: (([CGWindowID]) -> Void)?
}
