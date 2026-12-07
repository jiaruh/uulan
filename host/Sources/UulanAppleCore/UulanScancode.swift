import Foundation

/// PC Set-1 scancodes (`0xE0xx` = extended) shared across macOS and iOS/iPadOS viewers.
public enum UulanScancode {
    public static let esc: UInt16 = 0x01
    public static let key1: UInt16 = 0x02
    public static let key2: UInt16 = 0x03
    public static let key3: UInt16 = 0x04
    public static let key4: UInt16 = 0x05
    public static let key5: UInt16 = 0x06
    public static let key6: UInt16 = 0x07
    public static let key7: UInt16 = 0x08
    public static let key8: UInt16 = 0x09
    public static let key9: UInt16 = 0x0A
    public static let key0: UInt16 = 0x0B
    public static let minus: UInt16 = 0x0C
    public static let equals: UInt16 = 0x0D
    public static let backspace: UInt16 = 0x0E
    public static let tab: UInt16 = 0x0F

    public static let q: UInt16 = 0x10
    public static let w: UInt16 = 0x11
    public static let e: UInt16 = 0x12
    public static let r: UInt16 = 0x13
    public static let t: UInt16 = 0x14
    public static let y: UInt16 = 0x15
    public static let u: UInt16 = 0x16
    public static let i: UInt16 = 0x17
    public static let o: UInt16 = 0x18
    public static let p: UInt16 = 0x19
    public static let leftBracket: UInt16 = 0x1A
    public static let rightBracket: UInt16 = 0x1B
    public static let enter: UInt16 = 0x1C
    public static let lCtrl: UInt16 = 0x1D
    public static let a: UInt16 = 0x1E
    public static let s: UInt16 = 0x1F
    public static let d: UInt16 = 0x20
    public static let f: UInt16 = 0x21
    public static let g: UInt16 = 0x22
    public static let h: UInt16 = 0x23
    public static let j: UInt16 = 0x24
    public static let k: UInt16 = 0x25
    public static let l: UInt16 = 0x26
    public static let semicolon: UInt16 = 0x27
    public static let apostrophe: UInt16 = 0x28
    public static let grave: UInt16 = 0x29
    public static let lShift: UInt16 = 0x2A
    public static let backslash: UInt16 = 0x2B
    public static let z: UInt16 = 0x2C
    public static let x: UInt16 = 0x2D
    public static let c: UInt16 = 0x2E
    public static let v: UInt16 = 0x2F
    public static let b: UInt16 = 0x30
    public static let n: UInt16 = 0x31
    public static let m: UInt16 = 0x32
    public static let comma: UInt16 = 0x33
    public static let period: UInt16 = 0x34
    public static let slash: UInt16 = 0x35
    public static let rShift: UInt16 = 0x36
    public static let kpMultiply: UInt16 = 0x37
    public static let lAlt: UInt16 = 0x38
    public static let space: UInt16 = 0x39
    public static let capsLock: UInt16 = 0x3A

    public static let f1: UInt16 = 0x3B
    public static let f2: UInt16 = 0x3C
    public static let f3: UInt16 = 0x3D
    public static let f4: UInt16 = 0x3E
    public static let f5: UInt16 = 0x3F
    public static let f6: UInt16 = 0x40
    public static let f7: UInt16 = 0x41
    public static let f8: UInt16 = 0x42
    public static let f9: UInt16 = 0x43
    public static let f10: UInt16 = 0x44
    public static let numLock: UInt16 = 0x45
    public static let scrollLock: UInt16 = 0x46
    public static let f11: UInt16 = 0x57
    public static let f12: UInt16 = 0x58

    public static let rCtrl: UInt16 = 0xE01D
    public static let printScreen: UInt16 = 0xE037
    public static let rAlt: UInt16 = 0xE038
    public static let home: UInt16 = 0xE047
    public static let up: UInt16 = 0xE048
    public static let pageUp: UInt16 = 0xE049
    public static let left: UInt16 = 0xE04B
    public static let right: UInt16 = 0xE04D
    public static let end: UInt16 = 0xE04F
    public static let down: UInt16 = 0xE050
    public static let pageDown: UInt16 = 0xE051
    public static let insert: UInt16 = 0xE052
    public static let delete: UInt16 = 0xE053
    public static let lWin: UInt16 = 0xE05B
    public static let rWin: UInt16 = 0xE05C
    public static let menu: UInt16 = 0xE05D
    public static let pause: UInt16 = 0xE11D

    /// Command <-> Control, so Cmd+C on an Apple client is Ctrl+C on a Windows host.
    public static func swapCmdCtrl(_ sc: UInt16) -> UInt16 {
        switch sc {
        case lCtrl: return lWin
        case lWin: return lCtrl
        case rCtrl: return rWin
        case rWin: return rCtrl
        default: return sc
        }
    }

    public static func isModifier(_ sc: UInt16) -> Bool {
        switch sc {
        case lCtrl, rCtrl, lShift, rShift, lAlt, rAlt, lWin, rWin:
            return true
        default:
            return false
        }
    }

    /// USB HID Keyboard/Keypad Usage Page (0x07) -> PC Set-1 scancode.
    /// Matches `UIKeyboardHIDUsage` values on iOS/iPadOS (`UIKey.keyCode.rawValue`).
    public static let hidUsageToScancode: [UInt16: UInt16] = [
        // Letters A-Z (0x04..0x1D)
        0x04: a, 0x05: b, 0x06: c, 0x07: d, 0x08: e, 0x09: f, 0x0A: g, 0x0B: h, 0x0C: i,
        0x0D: j, 0x0E: k, 0x0F: l, 0x10: m, 0x11: n, 0x12: o, 0x13: p, 0x14: q, 0x15: r,
        0x16: s, 0x17: t, 0x18: u, 0x19: v, 0x1A: w, 0x1B: x, 0x1C: y, 0x1D: z,
        // Digits 1-0 (0x1E..0x27)
        0x1E: key1, 0x1F: key2, 0x20: key3, 0x21: key4, 0x22: key5,
        0x23: key6, 0x24: key7, 0x25: key8, 0x26: key9, 0x27: key0,
        // Control & punctuation (0x28..0x38)
        0x28: enter, 0x29: esc, 0x2A: backspace, 0x2B: tab, 0x2C: space,
        0x2D: minus, 0x2E: equals, 0x2F: leftBracket, 0x30: rightBracket, 0x31: backslash,
        0x32: backslash, // Non-US # and ~
        0x33: semicolon, 0x34: apostrophe, 0x35: grave, 0x36: comma, 0x37: period, 0x38: slash,
        0x39: capsLock,
        // F1-F12 (0x3A..0x45)
        0x3A: f1, 0x3B: f2, 0x3C: f3, 0x3D: f4, 0x3E: f5, 0x3F: f6,
        0x40: f7, 0x41: f8, 0x42: f9, 0x43: f10, 0x44: f11, 0x45: f12,
        // Navigation (0x46..0x52)
        0x46: printScreen, 0x47: scrollLock, 0x48: pause,
        0x49: insert, 0x4A: home, 0x4B: pageUp, 0x4C: delete, 0x4D: end, 0x4E: pageDown,
        0x4F: right, 0x50: left, 0x51: down, 0x52: up,
        // Keypad (0x53..0x63)
        0x53: numLock, 0x54: 0xE035, 0x55: kpMultiply, 0x56: 0x4A, 0x57: 0x4E, 0x58: 0xE01C,
        0x59: 0x4F, 0x5A: 0x50, 0x5B: 0x51, 0x5C: 0x4B, 0x5D: 0x4C, 0x5E: 0x4D,
        0x5F: 0x47, 0x60: 0x48, 0x61: 0x49, 0x62: 0x52, 0x63: 0x53,
        // Extra keys (0x64..0x73)
        0x64: 0x56, // Non-US backslash
        0x65: menu, // Application / Context Menu
        0x68: 0x64, 0x69: 0x65, 0x6A: 0x66, 0x6B: 0x67, // F13-F16
        0x6C: 0x68, 0x6D: 0x69, 0x6E: 0x6A, 0x6F: 0x6B, // F17-F20
        // Modifiers (0xE0..0xE7)
        0xE0: lCtrl, 0xE1: lShift, 0xE2: lAlt, 0xE3: lWin,
        0xE4: rCtrl, 0xE5: rShift, 0xE6: rAlt, 0xE7: rWin,
    ]

    public static func fromHIDUsage(_ usage: UInt16) -> UInt16? {
        hidUsageToScancode[usage]
    }

    /// Maps an ASCII character (for soft-keyboard input) to (scancode, needsShift).
    public static func fromCharacter(_ ch: Character) -> (scancode: UInt16, shift: Bool)? {
        guard let ascii = ch.asciiValue else { return nil }
        switch ascii {
        case 0x61...0x7A: // a-z
            let map: [UInt16] = [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r, s, t, u, v, w, x, y, z]
            return (map[Int(ascii - 0x61)], false)
        case 0x41...0x5A: // A-Z
            let map: [UInt16] = [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r, s, t, u, v, w, x, y, z]
            return (map[Int(ascii - 0x41)], true)
        case 0x31...0x39: // 1-9
            return (UInt16(0x02 + (ascii - 0x31)), false)
        case 0x30: return (key0, false)
        case 0x20: return (space, false)
        case 0x0A, 0x0D: return (enter, false)
        case 0x09: return (tab, false)
        case 0x2D: return (minus, false)        // -
        case 0x5F: return (minus, true)         // _
        case 0x3D: return (equals, false)       // =
        case 0x2B: return (equals, true)        // +
        case 0x5B: return (leftBracket, false)  // [
        case 0x7B: return (leftBracket, true)   // {
        case 0x5D: return (rightBracket, false) // ]
        case 0x7D: return (rightBracket, true)  // }
        case 0x5C: return (backslash, false)    // \
        case 0x7C: return (backslash, true)     // |
        case 0x3B: return (semicolon, false)    // ;
        case 0x3A: return (semicolon, true)     // :
        case 0x27: return (apostrophe, false)   // '
        case 0x22: return (apostrophe, true)    // "
        case 0x60: return (grave, false)        // `
        case 0x7E: return (grave, true)         // ~
        case 0x2C: return (comma, false)        // ,
        case 0x3C: return (comma, true)         // <
        case 0x2E: return (period, false)       // .
        case 0x3E: return (period, true)        // >
        case 0x2F: return (slash, false)        // /
        case 0x3F: return (slash, true)         // ?
        case 0x21: return (key1, true)          // !
        case 0x40: return (key2, true)          // @
        case 0x23: return (key3, true)          // #
        case 0x24: return (key4, true)          // $
        case 0x25: return (key5, true)          // %
        case 0x5E: return (key6, true)          // ^
        case 0x26: return (key7, true)          // &
        case 0x2A: return (key8, true)          // *
        case 0x28: return (key9, true)          // (
        case 0x29: return (key0, true)          // )
        default: return nil
        }
    }
}

/// Remote key combinations strictly aligned with `UI_SPEC.md` and `crates/core/src/session_ui.rs`.
public struct UulanRemoteCombo: Identifiable, Equatable {
    public let id: Int
    public let label: String
    public let keys: String
    public let scancodes: [UInt16]

    public init(id: Int, label: String, keys: String, scancodes: [UInt16]) {
        self.id = id
        self.label = label
        self.keys = keys
        self.scancodes = scancodes
    }
}

public enum UulanRemoteCombos {
    public static let macCombos: [UulanRemoteCombo] = [
        UulanRemoteCombo(id: 0, label: "强制退出应用", keys: "⌘⌥Esc", scancodes: [UulanScancode.lWin, UulanScancode.lAlt, UulanScancode.esc]),
        UulanRemoteCombo(id: 1, label: "Spotlight 搜索", keys: "⌘Space", scancodes: [UulanScancode.lWin, UulanScancode.space]),
        UulanRemoteCombo(id: 2, label: "切换应用", keys: "⌘Tab", scancodes: [UulanScancode.lWin, UulanScancode.tab]),
        UulanRemoteCombo(id: 3, label: "调度中心", keys: "⌃↑", scancodes: [UulanScancode.lCtrl, UulanScancode.up]),
        UulanRemoteCombo(id: 4, label: "截屏 / 录屏", keys: "⌘⇧5", scancodes: [UulanScancode.lWin, UulanScancode.lShift, UulanScancode.key5]),
        UulanRemoteCombo(id: 5, label: "切换输入法", keys: "⌃Space", scancodes: [UulanScancode.lCtrl, UulanScancode.space]),
        UulanRemoteCombo(id: 6, label: "关闭窗口", keys: "⌘W", scancodes: [UulanScancode.lWin, UulanScancode.w]),
        UulanRemoteCombo(id: 7, label: "退出应用", keys: "⌘Q", scancodes: [UulanScancode.lWin, UulanScancode.q]),
        UulanRemoteCombo(id: 8, label: "锁定屏幕", keys: "⌃⌘Q", scancodes: [UulanScancode.lCtrl, UulanScancode.lWin, UulanScancode.q]),
    ]

    public static let windowsCombos: [UulanRemoteCombo] = [
        UulanRemoteCombo(id: 0, label: "开始菜单", keys: "Win", scancodes: [UulanScancode.lWin]),
        UulanRemoteCombo(id: 1, label: "切换窗口", keys: "Alt+Tab", scancodes: [UulanScancode.lAlt, UulanScancode.tab]),
        UulanRemoteCombo(id: 2, label: "任务视图", keys: "Win+Tab", scancodes: [UulanScancode.lWin, UulanScancode.tab]),
        UulanRemoteCombo(id: 3, label: "显示桌面", keys: "Win+D", scancodes: [UulanScancode.lWin, UulanScancode.d]),
        UulanRemoteCombo(id: 4, label: "任务管理器", keys: "Ctrl+Shift+Esc", scancodes: [UulanScancode.lCtrl, UulanScancode.lShift, UulanScancode.esc]),
        UulanRemoteCombo(id: 5, label: "文件资源管理器", keys: "Win+E", scancodes: [UulanScancode.lWin, UulanScancode.e]),
        UulanRemoteCombo(id: 6, label: "运行", keys: "Win+R", scancodes: [UulanScancode.lWin, UulanScancode.r]),
        UulanRemoteCombo(id: 7, label: "截图", keys: "Win+Shift+S", scancodes: [UulanScancode.lWin, UulanScancode.lShift, UulanScancode.s]),
        UulanRemoteCombo(id: 8, label: "关闭窗口", keys: "Alt+F4", scancodes: [UulanScancode.lAlt, UulanScancode.f4]),
        UulanRemoteCombo(id: 9, label: "切换输入法", keys: "Win+Space", scancodes: [UulanScancode.lWin, UulanScancode.space]),
    ]

    public static func combos(forHostOS hostOS: UInt8) -> [UulanRemoteCombo] {
        hostOS == P.osWindows ? windowsCombos : macCombos
    }
}
