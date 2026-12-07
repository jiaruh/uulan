package com.uulan.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalViewConfiguration
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.uulan.app.core.UulanNative
import top.yukonga.miuix.kmp.basic.Icon
import top.yukonga.miuix.kmp.basic.Text
import top.yukonga.miuix.kmp.icon.MiuixIcons
import top.yukonga.miuix.kmp.icon.symbol.Mouse
import top.yukonga.miuix.kmp.symbol.rememberSymbolPainter
import kotlin.math.hypot
import kotlin.math.roundToInt

private val PadBackground = Color(0xD9161922)
private val PadSurface = Color(0x26FFFFFF)
private val PadBorder = Color(0x55FFFFFF)
private const val PAD_TAP_MS = 250L

@Composable
fun BoxScope.VirtualMouseOverlay(
    onMoveDelta: (dxPx: Float, dyPx: Float, dtMs: Long) -> Unit,
    onButton: (button: Int, down: Boolean) -> Unit,
    onWheel: (dy: Int) -> Unit,
) {
    var place by remember { mutableStateOf(Offset.Zero) }
    var open by remember { mutableStateOf(true) }
    val slop = LocalViewConfiguration.current.touchSlop
    val density = LocalDensity.current.density

    Box(
        Modifier
            .align(Alignment.BottomStart)
            .windowInsetsPadding(WindowInsets.navigationBars.union(WindowInsets.displayCutout))
            .padding(start = 12.dp, bottom = 72.dp)
            .offset { IntOffset(place.x.roundToInt(), place.y.roundToInt()) },
    ) {
        if (!open) {
            Box(
                Modifier
                    .size(48.dp)
                    .clip(CircleShape)
                    .background(PadBackground)
                    .border(1.dp, PadBorder, CircleShape)
                    .pointerInput(Unit) {
                        detectDragGestures { change, amount ->
                            change.consume()
                            place += amount
                        }
                    }
                    .clickable { open = true },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    painter = rememberSymbolPainter(MiuixIcons.Symbol.Mouse),
                    contentDescription = "展开虚拟鼠标",
                    tint = Color.White,
                    modifier = Modifier.size(22.dp),
                )
            }
            return@Box
        }

        Column(
            Modifier
                .width(220.dp)
                .clip(RoundedCornerShape(16.dp))
                .background(PadBackground)
                .border(1.dp, PadBorder, RoundedCornerShape(16.dp))
                .padding(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .height(24.dp)
                    .pointerInput(Unit) {
                        detectDragGestures { change, amount ->
                            change.consume()
                            place += amount
                        }
                    },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "虚拟鼠标 · 拖动",
                    color = Color.White.copy(alpha = 0.78f),
                    fontSize = 11.sp,
                    modifier = Modifier.weight(1f).padding(start = 4.dp),
                )
                Box(
                    Modifier
                        .size(28.dp, 22.dp)
                        .clip(RoundedCornerShape(6.dp))
                        .clickable { open = false },
                    contentAlignment = Alignment.Center,
                ) {
                    Text("–", color = Color.White, fontSize = 15.sp, fontWeight = FontWeight.Bold)
                }
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Box(
                    Modifier
                        .weight(1f)
                        .height(112.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(PadSurface)
                        .border(1.dp, PadBorder, RoundedCornerShape(12.dp))
                        .pointerInput(Unit) {
                            awaitEachGesture {
                                val down = awaitFirstDown(requireUnconsumed = false)
                                down.consume()
                                var last = down.position
                                var lastAt = down.uptimeMillis
                                var moved = 0f
                                while (true) {
                                    val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                                    if (!change.pressed) {
                                        val quick = change.uptimeMillis - down.uptimeMillis < PAD_TAP_MS
                                        if (quick && moved < slop) {
                                            onButton(UulanNative.BUTTON_LEFT, true)
                                            onButton(UulanNative.BUTTON_LEFT, false)
                                        }
                                        break
                                    }
                                    val d = change.position - last
                                    moved += hypot(d.x, d.y)
                                    if (d.x != 0f || d.y != 0f) {
                                        onMoveDelta(d.x, d.y, change.uptimeMillis - lastAt)
                                    }
                                    last = change.position
                                    lastAt = change.uptimeMillis
                                    change.consume()
                                }
                            }
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    Text("触控板", color = Color.White.copy(alpha = 0.45f), fontSize = 11.sp)
                }

                WheelStrip(height = 112.dp, density = density, onWheel = onWheel)
            }

            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                MouseButtonPad("左键", Modifier.weight(1f)) { down ->
                    onButton(UulanNative.BUTTON_LEFT, down)
                }
                Box(Modifier.width(6.dp))
                MouseButtonPad("中键", Modifier.weight(0.8f)) { down ->
                    onButton(UulanNative.BUTTON_MIDDLE, down)
                }
                Box(Modifier.width(6.dp))
                MouseButtonPad("右键", Modifier.weight(1f)) { down ->
                    onButton(UulanNative.BUTTON_RIGHT, down)
                }
            }
        }
    }
}

@Composable
private fun WheelStrip(height: Dp, density: Float, onWheel: (Int) -> Unit) {
    var rest by remember { mutableStateOf(0f) }
    Box(
        Modifier
            .width(34.dp)
            .height(height)
            .clip(RoundedCornerShape(10.dp))
            .background(PadSurface)
            .border(1.dp, PadBorder, RoundedCornerShape(10.dp))
            .pointerInput(Unit) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    down.consume()
                    var lastY = down.position.y
                    while (true) {
                        val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        if (!change.pressed) break
                        val dy = change.position.y - lastY
                        lastY = change.position.y
                        rest += dy / (28f * density) * 120f
                        val notches = rest.toInt()
                        if (notches != 0) {
                            rest -= notches
                            onWheel(notches)
                        }
                        change.consume()
                    }
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        Text("⇅", color = Color.White.copy(alpha = 0.75f), fontSize = 14.sp)
    }
}

@Composable
private fun MouseButtonPad(label: String, modifier: Modifier, onPress: (Boolean) -> Unit) {
    var pressed by remember { mutableStateOf(false) }
    Box(
        modifier
            .height(36.dp)
            .clip(RoundedCornerShape(10.dp))
            .background(if (pressed) Color(0x664D88FF) else PadSurface)
            .border(1.dp, PadBorder, RoundedCornerShape(10.dp))
            .pointerInput(Unit) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    down.consume()
                    pressed = true
                    onPress(true)
                    while (true) {
                        val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        if (!change.pressed) break
                        change.consume()
                    }
                    pressed = false
                    onPress(false)
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        Text(label, color = Color.White, fontSize = 12.sp, fontWeight = FontWeight.Medium)
    }
}
