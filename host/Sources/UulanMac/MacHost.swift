import AppKit
import ApplicationServices
import CoreGraphics
import Darwin
import Foundation
import UulanAppleCore

/// Addresses for the log and the app's 本机 page ("192.168.1.20 (en0)").
func localIPv4s() -> [String] {
    var result: [String] = []
    var ifap: UnsafeMutablePointer<ifaddrs>?
    guard getifaddrs(&ifap) == 0, let first = ifap else { return result }
    defer { freeifaddrs(ifap) }
    var p: UnsafeMutablePointer<ifaddrs>? = first
    while let cur = p {
        let ifa = cur.pointee
        if let sa = ifa.ifa_addr, sa.pointee.sa_family == UInt8(AF_INET),
           (Int32(ifa.ifa_flags) & IFF_LOOPBACK) == 0, (Int32(ifa.ifa_flags) & IFF_UP) != 0 {
            let name = String(cString: ifa.ifa_name)
            let addr = sa.withMemoryRebound(to: sockaddr_in.self, capacity: 1) { $0.pointee.sin_addr.s_addr }
            let ip = ipString(addr)
            if !ip.hasPrefix("198.18.") && !ip.hasPrefix("169.254.") {   // skip proxy TUN / link-local
                result.append("\(ip) (\(name))")
            }
        }
        p = ifa.ifa_next
    }
    return result
}

/// Screen Recording + Accessibility, which the host needs to capture and to inject input.
enum HostPermissions {
    static var screenRecording: Bool { CGPreflightScreenCaptureAccess() }
    static var accessibility: Bool { AXIsProcessTrusted() }

    /// Asks once per missing permission (the system shows its own prompt).
    static func request() {
        if !CGPreflightScreenCaptureAccess() {
            log("Screen Recording permission missing — requesting (System Settings > Privacy & Security > Screen Recording)")
            CGRequestScreenCaptureAccess()
        }
        let axOptions = [kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary
        if !AXIsProcessTrustedWithOptions(axOptions) {
            log("Accessibility permission missing — keyboard/mouse control won't work until it is granted " +
                "(System Settings > Privacy & Security > Accessibility)")
        }
    }

    static func openSettings(_ kind: Int32) {
        let pane = kind == 0 ? "Privacy_ScreenCapture" : "Privacy_Accessibility"
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?\(pane)") {
            NSWorkspace.shared.open(url)
        }
    }
}

/// The running host: TCP control + UDP media + LAN discovery. Started once; "允许被控" off
/// only stops answering (sockets stay bound so turning it back on can't fail on a busy port).
final class MacHost {
    let udp: UdpServer
    let server: ControlServer
    let discovery: DiscoveryResponder?

    private init(udp: UdpServer, server: ControlServer, discovery: DiscoveryResponder?) {
        self.udp = udp
        self.server = server
        self.discovery = discovery
    }

    static func start(opts: HostOptions, password: String) throws -> MacHost {
        let udp = try UdpServer(port: opts.port + 1)
        udp.start()
        let server = ControlServer(opts: opts, udp: udp, password: password)
        try server.start()
        var discovery: DiscoveryResponder?
        do {
            let d = try DiscoveryResponder(port: opts.port + 2, tcpPort: opts.port)
            d.start()
            discovery = d
        } catch {
            log("LAN discovery disabled: \(error)")
        }
        log("host (protocol v\(P.version)) listening on TCP \(opts.port) / UDP \(opts.port + 1), discovery UDP \(opts.port + 2)")
        log("name: \(computerName())")
        log("addresses: \(localIPv4s().joined(separator: ", "))")
        log("telemetry log: \(opts.telemetryLogPath.isEmpty ? "disabled" : opts.telemetryLogPath)")
        for d in DisplayInfo.all() {
            log("display \(d.id): \(d.name) \(d.pixelWidth)x\(d.pixelHeight)\(d.isMain ? " (main)" : "")")
        }
        return MacHost(udp: udp, server: server, discovery: discovery)
    }

    var enabled: Bool {
        get { server.enabled }
        set {
            server.enabled = newValue
            discovery?.enabled = newValue
            log(newValue ? "host: accepting connections" : "host: not accepting connections")
        }
    }
}
