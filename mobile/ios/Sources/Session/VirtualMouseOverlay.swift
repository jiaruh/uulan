import SwiftUI
import UulanAppleCore

struct VirtualMouseOverlay: View {
    let onMoveDelta: (CGPoint, CFTimeInterval) -> Void
    let onButton: (UInt8, Bool) -> Void
    let onWheel: (Int16) -> Void

    @State private var isExpanded = true
    @State private var baseOffset: CGSize = .zero
    @State private var dragDelta: CGSize = .zero
    @State private var lastPadPoint: CGPoint?
    @State private var lastPadTime: CFTimeInterval = 0
    @State private var padDownPoint: CGPoint?
    @State private var padDownTime: CFTimeInterval = 0
    @State private var padMoved: CGFloat = 0
    @State private var lastWheelY: CGFloat?
    @State private var wheelAccumulator: CGFloat = 0

    var body: some View {
        Group {
            if isExpanded {
                expandedPad
            } else {
                collapsedButton
            }
        }
        .offset(x: baseOffset.width + dragDelta.width, y: baseOffset.height + dragDelta.height)
    }

    private var collapsedButton: some View {
        ZStack {
            Circle()
                .fill(Color(red: 0.09, green: 0.10, blue: 0.14).opacity(0.86))
                .overlay(Circle().stroke(Color.white.opacity(0.32), lineWidth: 1))
            Image(systemName: "computermouse")
                .font(.system(size: 19, weight: .medium))
                .foregroundStyle(.white)
        }
        .frame(width: 48, height: 48)
        .contentShape(Circle())
        .onTapGesture {
            isExpanded = true
        }
        .gesture(
            DragGesture(minimumDistance: 6)
                .onChanged { value in
                    dragDelta = value.translation
                }
                .onEnded { value in
                    baseOffset.width += value.translation.width
                    baseOffset.height += value.translation.height
                    dragDelta = .zero
                }
        )
    }

    private var expandedPad: some View {
        VStack(spacing: 8) {
            HStack {
                Text("虚拟鼠标 · 拖动")
                    .font(.system(size: 11))
                    .foregroundStyle(Color.white.opacity(0.78))
                Spacer()
                Button {
                    isExpanded = false
                } label: {
                    Text("–")
                        .font(.system(size: 16, weight: .bold))
                        .foregroundStyle(.white)
                        .frame(width: 28, height: 22)
                        .background(Color.white.opacity(0.1), in: RoundedRectangle(cornerRadius: 6))
                }
                .buttonStyle(.plain)
            }
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 3)
                    .onChanged { value in
                        dragDelta = value.translation
                    }
                    .onEnded { value in
                        baseOffset.width += value.translation.width
                        baseOffset.height += value.translation.height
                        dragDelta = .zero
                    }
            )

            HStack(spacing: 8) {
                ZStack {
                    RoundedRectangle(cornerRadius: 12)
                        .fill(Color.white.opacity(0.15))
                        .overlay(
                            RoundedRectangle(cornerRadius: 12)
                                .stroke(Color.white.opacity(0.32), lineWidth: 1)
                        )
                    Text("触控板")
                        .font(.system(size: 11))
                        .foregroundStyle(Color.white.opacity(0.45))
                }
                .frame(height: 112)
                .gesture(
                    DragGesture(minimumDistance: 0)
                        .onChanged { value in
                            let now = CACurrentMediaTime()
                            let pt = value.location
                            if lastPadPoint == nil {
                                lastPadPoint = pt
                                lastPadTime = now
                                padDownPoint = pt
                                padDownTime = now
                                padMoved = 0
                                return
                            }
                            if let prev = lastPadPoint {
                                let dx = pt.x - prev.x
                                let dy = pt.y - prev.y
                                padMoved += hypot(dx, dy)
                                if dx != 0 || dy != 0 {
                                    onMoveDelta(CGPoint(x: dx, y: dy), max(0.001, now - lastPadTime))
                                }
                            }
                            lastPadPoint = pt
                            lastPadTime = now
                        }
                        .onEnded { _ in
                            let dt = CACurrentMediaTime() - padDownTime
                            if padMoved < 10 && dt < 0.25 {
                                onButton(0, true)
                                onButton(0, false)
                            }
                            lastPadPoint = nil
                            padDownPoint = nil
                            padMoved = 0
                        }
                )

                ZStack {
                    RoundedRectangle(cornerRadius: 10)
                        .fill(Color.white.opacity(0.15))
                        .overlay(
                            RoundedRectangle(cornerRadius: 10)
                                .stroke(Color.white.opacity(0.32), lineWidth: 1)
                        )
                    Text("⇅")
                        .font(.system(size: 14))
                        .foregroundStyle(Color.white.opacity(0.75))
                }
                .frame(width: 34, height: 112)
                .gesture(
                    DragGesture(minimumDistance: 0)
                        .onChanged { value in
                            let y = value.location.y
                            guard let prev = lastWheelY else {
                                lastWheelY = y
                                return
                            }
                            let dy = y - prev
                            lastWheelY = y
                            wheelAccumulator += dy / 28.0 * 120.0
                            let notches = Int16(clamping: Int(wheelAccumulator))
                            if notches != 0 {
                                wheelAccumulator -= CGFloat(notches)
                                onWheel(notches)
                            }
                        }
                        .onEnded { _ in
                            lastWheelY = nil
                            wheelAccumulator = 0
                        }
                )
            }

            HStack(spacing: 6) {
                HoldMouseButton(label: "左键", button: 0, onButton: onButton)
                HoldMouseButton(label: "中键", button: 2, onButton: onButton)
                    .frame(width: 56)
                HoldMouseButton(label: "右键", button: 1, onButton: onButton)
            }
        }
        .padding(8)
        .frame(width: 220)
        .background(Color(red: 0.09, green: 0.10, blue: 0.14).opacity(0.86), in: RoundedRectangle(cornerRadius: 16))
        .overlay(RoundedRectangle(cornerRadius: 16).stroke(Color.white.opacity(0.32), lineWidth: 1))
        .environment(\.colorScheme, .dark)
    }
}

private struct HoldMouseButton: View {
    let label: String
    let button: UInt8
    let onButton: (UInt8, Bool) -> Void

    @State private var pressed = false

    var body: some View {
        Text(label)
            .font(.system(size: 12, weight: .medium))
            .foregroundStyle(.white)
            .frame(maxWidth: .infinity)
            .frame(height: 36)
            .background(
                pressed ? Color.accentColor.opacity(0.45) : Color.white.opacity(0.15),
                in: RoundedRectangle(cornerRadius: 10)
            )
            .overlay(RoundedRectangle(cornerRadius: 10).stroke(Color.white.opacity(0.32), lineWidth: 1))
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 0)
                    .onChanged { _ in
                        if !pressed {
                            pressed = true
                            onButton(button, true)
                        }
                    }
                    .onEnded { _ in
                        if pressed {
                            pressed = false
                            onButton(button, false)
                        }
                    }
            )
    }
}
