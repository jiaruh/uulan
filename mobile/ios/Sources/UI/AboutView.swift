import SwiftUI
import UulanAppleCore

struct AboutView: View {
    private var appVersion: String {
        let ver = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "0.4.0"
        let build = Bundle.main.infoDictionary?["CFBundleVersion"] as? String ?? "1"
        if let sha = Bundle.main.infoDictionary?["UulanNightlySHA"] as? String, !sha.isEmpty {
            return "\(ver)-nightly (\(sha))"
        }
        return "\(ver) (\(build))"
    }

    var body: some View {
        List {
            Section {
                VStack(alignment: .leading, spacing: 6) {
                    Text("uulan 移动端控制端")
                        .font(.title3.weight(.semibold))
                    Text("极低延迟局域网直连远程桌面，使用 VideoToolbox 硬件解码与 AVSampleBufferDisplayLayer 直出显示，无服务器中转。")
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
                .padding(.vertical, 4)

                LabeledContent("版本", value: appVersion)
                LabeledContent("协议版本", value: "v\(P.version)")
            }

            Section("网络端口说明") {
                LabeledContent("TCP 47800", value: "控制信令、键鼠按键、剪贴板与文件互传")
                LabeledContent("UDP 47801", value: "低延迟音视频流、鼠标移动与 NACK 重传")
                LabeledContent("UDP 47802", value: "局域网广播自动发现")
            }

            Section("本机硬件解码能力") {
                LabeledContent("H.264 硬件解码", value: "支持")
                LabeledContent("HEVC (H.265) 硬件解码", value: hevcDecodeSupported() ? "支持" : "不支持")
                LabeledContent("HEVC 4:4:4 硬件解码", value: hevc444Supported() ? "支持" : "不支持")
            }

            Section("触控与外接键鼠手势") {
                VStack(alignment: .leading, spacing: 6) {
                    Text("触控板模式（默认）")
                        .font(.subheadline.weight(.medium))
                    Text("• 单指拖动：移动远程鼠标指针\n• 单指轻点：左键点击\n• 长按半秒后拖动（或双击并按住拖动）：左键按住拖拽\n• 双指轻点：右键点击\n• 双指滑动：滚轮（放大时平移画面）\n• 三指轻点：中键点击\n• 双指捏合：1x–4x 缩放画面")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                .padding(.vertical, 2)

                VStack(alignment: .leading, spacing: 6) {
                    Text("iPad 妙控键盘与蓝牙鼠标")
                        .font(.subheadline.weight(.medium))
                    Text("• 支持硬件鼠标悬停、左右键点击拖拽与滚轮\n• 自动隐藏系统圆点光标，零延迟绘制远端真实光标\n• 完整 USB HID 键码映射，支持控制 Windows 时 ⌘ ↔ Ctrl 互换")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                .padding(.vertical, 2)
            }
        }
        .navigationTitle("关于")
    }
}
