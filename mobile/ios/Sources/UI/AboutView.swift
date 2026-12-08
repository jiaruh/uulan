import SwiftUI
import UulanAppleCore

struct AboutView: View {
    @ObservedObject var updates: UpdateChecker
    @Environment(\.openURL) private var openURL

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

                LabeledContent("版本", value: AppVersion.display)
                LabeledContent("协议版本", value: "v\(P.version)")
                LabeledContent("文件保存位置", value: "「文件」App › 我的设备 › uulan › Downloads")
            }

            Section {
                Button {
                    updates.check(force: true)
                } label: {
                    HStack {
                        VStack(alignment: .leading, spacing: 3) {
                            Text(updates.checking ? "正在检查更新…" : "检查更新")
                                .foregroundStyle(.primary)
                            Text(updateStatus)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                        if updates.checking {
                            ProgressView()
                        }
                    }
                }
                .disabled(updates.checking)

                if let found = updates.found, let url = URL(string: found.url) {
                    Button {
                        openURL(url)
                    } label: {
                        VStack(alignment: .leading, spacing: 3) {
                            Label("前往下载 \(found.label)", systemImage: "arrow.down.circle")
                            Text((found.notes.map { "· \($0)" } + [UpdateText.howTo(found)]).joined(separator: "\n"))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                    }
                }
            } header: {
                Text("更新")
            } footer: {
                Text("打开 app 时在后台查一次 GitHub 上的发布（最多 12 小时一次），只读版本号，不发送本机的任何信息。")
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
                    Text("直触模式与虚拟鼠标")
                        .font(.subheadline.weight(.medium))
                    Text("• 单指轻点：直接点击目标位置；单指拖动：拖拽\n• 长按：右键点击（放大时单指平移，长按后拖动左键）\n• 可在控制面板开启「虚拟鼠标浮窗」辅助精准点击与滚轮")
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

    private var updateStatus: String {
        if updates.checking { return "正在连接 GitHub…" }
        if let found = updates.found {
            var s = "有新版本 \(found.label)"
            if !found.date.isEmpty { s += "（\(found.date) 发布）" }
            if found.version == updates.skipped { s += "，已跳过" }
            return s
        }
        if let error = updates.error { return "检查失败：\(error)" }
        if let at = updates.checkedAt {
            return "已是最新版本（\(at.formatted(.dateTime.month().day().hour().minute())) 检查）"
        }
        return "还没检查过，轻触检查"
    }
}

/// 更新提示里「怎么装」那句：IPA 没签名，要用装这一版时的工具重新签名安装。
enum UpdateText {
    static func howTo(_ u: AppUpdate) -> String {
        "到 GitHub 发布页下载 \(u.asset)，用装这一版时的工具（AltStore、SideStore、Sideloadly 或 TrollStore）安装，"
            + "签名用同一个 Apple ID 就会直接覆盖升级，设置和连过的电脑都会保留。"
    }
}
