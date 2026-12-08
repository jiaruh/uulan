package com.uulan.app.ui

import android.os.Build
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.uulan.app.BuildConfig
import com.uulan.app.core.MainUiState
import com.uulan.app.core.SessionEngine
import com.uulan.app.core.UpdateUiState
import top.yukonga.miuix.kmp.basic.BasicComponent
import top.yukonga.miuix.kmp.basic.Card
import top.yukonga.miuix.kmp.basic.ScrollBehavior
import top.yukonga.miuix.kmp.basic.SmallTitle
import top.yukonga.miuix.kmp.basic.Text
import top.yukonga.miuix.kmp.theme.MiuixTheme
import top.yukonga.miuix.kmp.utils.overScrollVertical

@Composable
fun AboutTab(
    uiState: MainUiState,
    engine: SessionEngine,
    paddingValues: PaddingValues,
    scrollBehavior: ScrollBehavior,
) {
    val layoutDirection = LocalLayoutDirection.current
    val uriHandler = LocalUriHandler.current
    val codecs = uiState.codecSummary

    val startInset = paddingValues.calculateStartPadding(layoutDirection)
    val endInset = paddingValues.calculateEndPadding(layoutDirection)
    val topInset = paddingValues.calculateTopPadding()
    val bottomInset = paddingValues.calculateBottomPadding()

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .nestedScroll(scrollBehavior.nestedScrollConnection)
            .overScrollVertical(),
        overscrollEffect = null,
        contentPadding = PaddingValues(
            top = topInset + 8.dp,
            bottom = bottomInset + 20.dp,
            start = startInset + 12.dp,
            end = endInset + 12.dp,
        ),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        item(key = "app_info") {
            AboutCenteredGroup {
                SmallTitle(text = "uulan 远程桌面")
                Card(modifier = Modifier.fillMaxWidth()) {
                    BasicComponent(
                        title = "应用版本",
                        summary = "v${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE}) · 协议 v2",
                    )
                    BasicComponent(
                        title = "定位与特性",
                        summary = "纯局域网直连、无中转服务器、硬件低延迟编解码与本地零延迟光标叠加",
                    )
                    BasicComponent(
                        title = "文件保存位置",
                        summary = engine.downloadDirPath(),
                    )
                }
                Spacer(Modifier.height(8.dp))
            }
        }

        item(key = "update") {
            val update = uiState.update
            AboutCenteredGroup {
                SmallTitle(text = "更新")
                Card(modifier = Modifier.fillMaxWidth()) {
                    BasicComponent(
                        title = if (update.checking) "正在检查更新…" else "检查更新",
                        summary = updateStatus(update),
                        onClick = { engine.checkUpdates(force = true) },
                    )
                    update.found?.let { found ->
                        BasicComponent(
                            title = "前往下载 ${found.label}",
                            summary = (found.notes.map { "· $it" } +
                                "在 GitHub 发布页下载 ${found.asset}，直接安装覆盖现在这个，设置和连过的电脑都会保留。")
                                .joinToString("\n"),
                            onClick = { runCatching { uriHandler.openUri(found.url) } },
                        )
                    }
                }
                Text(
                    text = "打开 app 时在后台查一次 GitHub 上的发布（最多 12 小时一次），只读版本号，不发送本机的任何信息。",
                    fontSize = 12.sp,
                    color = MiuixTheme.colorScheme.onSurfaceVariantSummary,
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                )
            }
        }

        item(key = "ports_info") {
            AboutCenteredGroup {
                SmallTitle(text = "网络与端口")
                Card(modifier = Modifier.fillMaxWidth()) {
                    BasicComponent(
                        title = "控制与文件传输（TCP）",
                        summary = "默认端口 47800（握手、键鼠可靠指令、剪贴板与文件传输）",
                    )
                    BasicComponent(
                        title = "音视频流与光标移动（UDP）",
                        summary = "默认端口 47801（PORT+1，DSCP EF + NACK 重传，无抖动缓冲）",
                    )
                    BasicComponent(
                        title = "局域网设备发现（UDP）",
                        summary = "默认端口 47802（PORT+2，局域网广播自动发现主机）",
                    )
                }
                Spacer(Modifier.height(8.dp))
            }
        }

        item(key = "codec_caps") {
            AboutCenteredGroup {
                SmallTitle(text = "本机 MediaCodec 硬件解码能力")
                Card(modifier = Modifier.fillMaxWidth()) {
                    BasicComponent(
                        title = "设备型号与系统",
                        summary = "${Build.MANUFACTURER} ${Build.MODEL} · Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})",
                    )
                    BasicComponent(
                        title = "H.264 (AVC) 解码器",
                        summary = buildString {
                            append(codecs?.h264Decoder ?: "未检测到")
                            if (codecs?.h264LowLatency == true) append(" · 支持 FEATURE_LowLatency")
                            append("\n实时上限：${codecs?.h264MaxRealTime ?: "未知"}")
                        },
                    )
                    BasicComponent(
                        title = "HEVC (H.265) 解码器",
                        summary = buildString {
                            append(codecs?.hevcDecoder ?: "未检测到硬件 HEVC")
                            if (codecs?.hevcLowLatency == true) append(" · 支持 FEATURE_LowLatency")
                            append("\n实时上限：${codecs?.hevcMaxRealTime ?: "不可用"}")
                            append(" · 4:4:4 硬解：${if (codecs?.hevc444Available == true) "支持" else "不支持"}")
                        },
                    )
                }
                Spacer(Modifier.height(8.dp))
            }
        }

        item(key = "gestures_guide") {
            AboutCenteredGroup {
                SmallTitle(text = "触控与外接键鼠手势")
                Card(modifier = Modifier.fillMaxWidth()) {
                    BasicComponent(
                        title = "触控板模式（默认）",
                        summary = "• 单指拖动：移动远程鼠标指针\n• 单指轻点：左键点击\n• 长按半秒后拖动（或双击并按住拖动）：左键拖拽\n• 双指轻点：右键点击\n• 双指滑动：滚轮（放大时双指平移）\n• 三指轻点：中键点击\n• 双指捏合：1x–4x 缩放画面",
                    )
                    BasicComponent(
                        title = "直触模式与虚拟鼠标",
                        summary = "• 单指轻点：直接点击点击位置；单指拖动：拖拽\n• 长按：右键点击（放大时单指平移，长按后拖动左键）\n• 可在控制面板开启「虚拟鼠标浮窗」辅助精准点击与滚轮",
                    )
                    BasicComponent(
                        title = "外接键盘与鼠标",
                        summary = "• 支持蓝牙/USB 鼠标悬停、左右中键及侧键、滚轮与游戏模式指针捕获\n• 支持外接键盘完整扫描码，控制 macOS 时可互换 Ctrl 与 Command",
                    )
                }
            }
        }
    }
}

private fun updateStatus(u: UpdateUiState): String {
    val found = u.found
    return when {
        u.checking -> "正在连接 GitHub…"
        found != null -> buildString {
            append("有新版本 ${found.label}")
            if (found.date.isNotEmpty()) append("（${found.date} 发布）")
            if (found.version == u.skipped) append("，已跳过")
        }
        u.error != null -> "检查失败：${u.error}"
        u.checkedAt != 0L -> "已是最新版本（" +
            SimpleDateFormat("M 月 d 日 HH:mm", Locale.CHINA).format(Date(u.checkedAt)) + " 检查）"
        else -> "还没检查过，轻触检查"
    }
}

@Composable
private fun AboutCenteredGroup(content: @Composable () -> Unit) {
    Box(
        modifier = Modifier.fillMaxWidth(),
        contentAlignment = Alignment.TopCenter,
    ) {
        Column(
            modifier = Modifier
                .widthIn(max = 720.dp)
                .fillMaxWidth(),
        ) {
            content()
        }
    }
}
