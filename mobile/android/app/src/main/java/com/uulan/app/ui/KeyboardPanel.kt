package com.uulan.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.uulan.app.core.UulanNative
import com.uulan.app.input.Keys
import com.uulan.app.model.RemoteCombo
import top.yukonga.miuix.kmp.basic.BasicComponent
import top.yukonga.miuix.kmp.basic.Card
import top.yukonga.miuix.kmp.basic.Icon
import top.yukonga.miuix.kmp.basic.IconButton
import top.yukonga.miuix.kmp.basic.SmallTitle
import top.yukonga.miuix.kmp.basic.Text
import top.yukonga.miuix.kmp.icon.MiuixIcons
import top.yukonga.miuix.kmp.icon.symbol.Close1
import top.yukonga.miuix.kmp.symbol.rememberSymbolPainter
import top.yukonga.miuix.kmp.theme.LocalDismissState
import top.yukonga.miuix.kmp.theme.MiuixTheme
import top.yukonga.miuix.kmp.window.WindowBottomSheet

private val BarBg = Color(0xE6141720)
private val KeyBg = Color(0x24FFFFFF)
private val KeyActiveBg = Color(0xFF2664EC)
private val KeyBorder = Color(0x40FFFFFF)

data class KeyStripItem(
    val label: String,
    val scancode: Int,
    val isModifier: Boolean = false,
)

@Composable
fun KeyboardPanelBar(
    hostOs: Int,
    softKeyboardOpen: Boolean,
    combos: List<RemoteCombo>,
    coveredRightDp: Dp = 0.dp,
    onToggleSoftKeyboard: () -> Unit,
    onSendKey: (scancode: Int, down: Boolean) -> Unit,
    onSendCombo: (List<Int>) -> Unit,
    onClose: () -> Unit,
    onCoveredHeightChanged: (Int) -> Unit,
) {
    var latchedModifiers by remember { mutableStateOf(emptySet<Int>()) }
    var showCombosSheet by remember { mutableStateOf(false) }

    val metaLabel = if (hostOs == UulanNative.OS_MAC) "⌘" else "Win"
    val altLabel = if (hostOs == UulanNative.OS_MAC) "⌥" else "Alt"
    val ctrlLabel = if (hostOs == UulanNative.OS_MAC) "⌃" else "Ctrl"

    val stripKeys = remember(hostOs) {
        buildList {
            add(KeyStripItem(ctrlLabel, Keys.CTRL, isModifier = true))
            add(KeyStripItem("Shift", Keys.SHIFT, isModifier = true))
            add(KeyStripItem(altLabel, Keys.ALT, isModifier = true))
            add(KeyStripItem(metaLabel, Keys.WIN, isModifier = true))
            add(KeyStripItem("Esc", Keys.ESC))
            add(KeyStripItem("Tab", Keys.TAB))
            add(KeyStripItem("←", Keys.LEFT))
            add(KeyStripItem("↑", Keys.UP))
            add(KeyStripItem("↓", Keys.DOWN))
            add(KeyStripItem("→", Keys.RIGHT))
            add(KeyStripItem("Del", Keys.DELETE))
            add(KeyStripItem("Home", Keys.HOME))
            add(KeyStripItem("End", Keys.END))
            add(KeyStripItem("PgUp", Keys.PAGE_UP))
            add(KeyStripItem("PgDn", Keys.PAGE_DOWN))
            Keys.F.forEachIndexed { idx, code ->
                add(KeyStripItem("F${idx + 1}", code))
            }
        }
    }

    DisposableEffect(Unit) {
        onDispose {
            latchedModifiers.forEach { onSendKey(it, false) }
            onCoveredHeightChanged(0)
        }
    }

    fun pressKeyWithModifiers(code: Int) {
        onSendKey(code, true)
        onSendKey(code, false)
        if (latchedModifiers.isNotEmpty()) {
            latchedModifiers.reversed().forEach { onSendKey(it, false) }
            latchedModifiers = emptySet()
        }
    }

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .onGloballyPositioned { coords ->
                onCoveredHeightChanged(coords.size.height)
            }
            .windowInsetsPadding(
                WindowInsets.ime
                    .union(WindowInsets.navigationBars)
                    .union(WindowInsets.displayCutout),
            )
            .padding(start = 8.dp, end = 8.dp + coveredRightDp, top = 6.dp, bottom = 6.dp),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(14.dp))
                .background(BarBg)
                .border(1.dp, KeyBorder, RoundedCornerShape(14.dp))
                .padding(horizontal = 8.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            StripActionChip(
                label = if (softKeyboardOpen) "收起键盘" else "系统键盘",
                active = softKeyboardOpen,
                onClick = onToggleSoftKeyboard,
            )

            StripActionChip(
                label = "组合键",
                active = showCombosSheet,
                onClick = { showCombosSheet = true },
            )

            Row(
                modifier = Modifier
                    .weight(1f)
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                stripKeys.forEach { item ->
                    val active = item.isModifier && item.scancode in latchedModifiers
                    StripActionChip(
                        label = item.label,
                        active = active,
                        onClick = {
                            if (item.isModifier) {
                                if (item.scancode in latchedModifiers) {
                                    latchedModifiers = latchedModifiers - item.scancode
                                    onSendKey(item.scancode, false)
                                } else {
                                    latchedModifiers = latchedModifiers + item.scancode
                                    onSendKey(item.scancode, true)
                                }
                            } else {
                                pressKeyWithModifiers(item.scancode)
                            }
                        },
                    )
                }
            }

            StripActionChip(
                label = "关闭",
                active = false,
                onClick = {
                    latchedModifiers.forEach { onSendKey(it, false) }
                    latchedModifiers = emptySet()
                    onClose()
                },
            )
        }
    }

    if (showCombosSheet) {
        CombosSheet(
            hostOs = hostOs,
            combos = combos,
            onSendCombo = { codes ->
                onSendCombo(codes)
                showCombosSheet = false
            },
            onDismiss = { showCombosSheet = false },
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun CombosSheet(
    hostOs: Int,
    combos: List<RemoteCombo>,
    onSendCombo: (List<Int>) -> Unit,
    onDismiss: () -> Unit,
) {
    val effectiveCombos = combos.ifEmpty { RemoteCombo.fallbackForHostOs(hostOs) }
    val osTitle = if (hostOs == UulanNative.OS_WINDOWS) "Windows 组合键" else "macOS 组合键"

    WindowBottomSheet(
        show = true,
        title = osTitle,
        startAction = {
            val dismiss = LocalDismissState.current
            IconButton(onClick = { dismiss?.invoke() }) {
                Icon(
                    painter = rememberSymbolPainter(MiuixIcons.Symbol.Close1),
                    contentDescription = "关闭",
                    tint = MiuixTheme.colorScheme.onBackground,
                )
            }
        },
        onDismissRequest = onDismiss,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(bottom = 16.dp),
        ) {
            SmallTitle(text = "系统拦截快捷键（原样发送至被控端）")
            Card(
                modifier = Modifier.fillMaxWidth(),
                insideMargin = PaddingValues(12.dp),
            ) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    effectiveCombos.forEach { combo ->
                        Box(
                            modifier = Modifier
                                .clip(RoundedCornerShape(10.dp))
                                .background(MiuixTheme.colorScheme.secondaryContainer)
                                .clickable { onSendCombo(combo.scancodes) }
                                .padding(horizontal = 12.dp, vertical = 9.dp),
                        ) {
                            Column {
                                Text(
                                    text = combo.label,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.Medium,
                                    color = MiuixTheme.colorScheme.onSecondaryContainer,
                                )
                                Text(
                                    text = combo.keys,
                                    fontSize = 11.sp,
                                    color = MiuixTheme.colorScheme.onSurfaceVariantSummary,
                                )
                            }
                        }
                    }
                }
            }
            Spacer(Modifier.height(10.dp))
            Card(modifier = Modifier.fillMaxWidth()) {
                BasicComponent(
                    title = "释放所有按键",
                    summary = "当组合键卡住或远程失焦时立即松开全部按键",
                    onClick = {
                        onSendCombo(emptyList())
                    },
                )
            }
        }
    }
}

@Composable
private fun StripActionChip(
    label: String,
    active: Boolean,
    onClick: () -> Unit,
) {
    Box(
        modifier = Modifier
            .height(32.dp)
            .clip(RoundedCornerShape(8.dp))
            .background(if (active) KeyActiveBg else KeyBg)
            .border(1.dp, if (active) KeyActiveBg else KeyBorder, RoundedCornerShape(8.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = Color.White,
            fontSize = 12.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
        )
    }
}
