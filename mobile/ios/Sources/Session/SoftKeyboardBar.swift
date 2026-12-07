import SwiftUI
import UulanAppleCore

struct SoftKeyboardBar: View {
    @ObservedObject var viewModel: SessionViewModel

    private struct KeyChip: Identifiable {
        let id: String
        let label: String
        let scancode: UInt16
        let isModifier: Bool
    }

    private var isWindowsHost: Bool {
        viewModel.info.hostOS == P.osWindows
    }

    private var modifierChips: [KeyChip] {
        if isWindowsHost {
            return [
                KeyChip(id: "ctrl", label: "Ctrl", scancode: UulanScancode.lCtrl, isModifier: true),
                KeyChip(id: "alt", label: "Alt", scancode: UulanScancode.lAlt, isModifier: true),
                KeyChip(id: "shift", label: "Shift", scancode: UulanScancode.lShift, isModifier: true),
                KeyChip(id: "win", label: "Win", scancode: UulanScancode.lWin, isModifier: true),
            ]
        }
        return [
            KeyChip(id: "cmd", label: "⌘ Cmd", scancode: UulanScancode.lWin, isModifier: true),
            KeyChip(id: "opt", label: "⌥ Opt", scancode: UulanScancode.lAlt, isModifier: true),
            KeyChip(id: "ctrl", label: "⌃ Ctrl", scancode: UulanScancode.lCtrl, isModifier: true),
            KeyChip(id: "shift", label: "⇧ Shift", scancode: UulanScancode.lShift, isModifier: true),
        ]
    }

    private var actionChips: [KeyChip] {
        [
            KeyChip(id: "esc", label: "Esc", scancode: UulanScancode.esc, isModifier: false),
            KeyChip(id: "tab", label: "Tab", scancode: UulanScancode.tab, isModifier: false),
            KeyChip(id: "up", label: "↑", scancode: UulanScancode.up, isModifier: false),
            KeyChip(id: "down", label: "↓", scancode: UulanScancode.down, isModifier: false),
            KeyChip(id: "left", label: "←", scancode: UulanScancode.left, isModifier: false),
            KeyChip(id: "right", label: "→", scancode: UulanScancode.right, isModifier: false),
            KeyChip(id: "del", label: "Del", scancode: UulanScancode.delete, isModifier: false),
            KeyChip(id: "home", label: "Home", scancode: UulanScancode.home, isModifier: false),
            KeyChip(id: "end", label: "End", scancode: UulanScancode.end, isModifier: false),
            KeyChip(id: "pgup", label: "PgUp", scancode: UulanScancode.pageUp, isModifier: false),
            KeyChip(id: "pgdn", label: "PgDn", scancode: UulanScancode.pageDown, isModifier: false),
            KeyChip(id: "f1", label: "F1", scancode: UulanScancode.f1, isModifier: false),
            KeyChip(id: "f2", label: "F2", scancode: UulanScancode.f2, isModifier: false),
            KeyChip(id: "f3", label: "F3", scancode: UulanScancode.f3, isModifier: false),
            KeyChip(id: "f4", label: "F4", scancode: UulanScancode.f4, isModifier: false),
            KeyChip(id: "f5", label: "F5", scancode: UulanScancode.f5, isModifier: false),
            KeyChip(id: "f6", label: "F6", scancode: UulanScancode.f6, isModifier: false),
            KeyChip(id: "f7", label: "F7", scancode: UulanScancode.f7, isModifier: false),
            KeyChip(id: "f8", label: "F8", scancode: UulanScancode.f8, isModifier: false),
            KeyChip(id: "f9", label: "F9", scancode: UulanScancode.f9, isModifier: false),
            KeyChip(id: "f10", label: "F10", scancode: UulanScancode.f10, isModifier: false),
            KeyChip(id: "f11", label: "F11", scancode: UulanScancode.f11, isModifier: false),
            KeyChip(id: "f12", label: "F12", scancode: UulanScancode.f12, isModifier: false),
        ]
    }

    var body: some View {
        HStack(spacing: 8) {
            Button {
                viewModel.showKeyboard.toggle()
            } label: {
                Image(systemName: viewModel.showKeyboard ? "keyboard.chevron.compact.down" : "keyboard")
                    .font(.system(size: 14, weight: .medium))
                    .foregroundStyle(.white)
                    .frame(width: 34, height: 32)
                    .background(viewModel.showKeyboard ? Color.accentColor.opacity(0.85) : Color.white.opacity(0.14), in: RoundedRectangle(cornerRadius: 8))
            }

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(modifierChips) { chip in
                        let active = viewModel.stickyModifiers.contains(chip.scancode)
                        Button {
                            viewModel.toggleStickyModifier(chip.scancode)
                        } label: {
                            Text(chip.label)
                                .font(.system(size: 12.5, weight: active ? .semibold : .medium))
                                .foregroundStyle(.white)
                                .padding(.horizontal, 10)
                                .frame(height: 32)
                                .background(
                                    active ? Color.accentColor : Color.white.opacity(0.14),
                                    in: RoundedRectangle(cornerRadius: 8)
                                )
                        }
                    }

                    Divider()
                        .frame(height: 20)
                        .overlay(Color.white.opacity(0.25))

                    ForEach(actionChips) { chip in
                        Button {
                            viewModel.sendSpecialKey(chip.scancode)
                        } label: {
                            Text(chip.label)
                                .font(.system(size: 12.5, weight: .medium))
                                .foregroundStyle(.white)
                                .padding(.horizontal, 10)
                                .frame(height: 32)
                                .background(Color.white.opacity(0.12), in: RoundedRectangle(cornerRadius: 8))
                        }
                    }
                }
                .padding(.vertical, 2)
            }

            Button {
                viewModel.releaseStickyModifiers()
                viewModel.showKeyboard = false
                viewModel.showModifierBar = false
            } label: {
                Image(systemName: "xmark")
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(.white.opacity(0.85))
                    .frame(width: 30, height: 32)
                    .background(Color.white.opacity(0.1), in: RoundedRectangle(cornerRadius: 8))
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
        .background(.ultraThinMaterial.opacity(0.95), in: RoundedRectangle(cornerRadius: 12))
        .background(Color.black.opacity(0.65), in: RoundedRectangle(cornerRadius: 12))
        .overlay(
            RoundedRectangle(cornerRadius: 12)
                .stroke(Color.white.opacity(0.16), lineWidth: 0.5)
        )
        .environment(\.colorScheme, .dark)
    }
}
