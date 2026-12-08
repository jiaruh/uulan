package com.uulan.app.ui

import android.os.SystemClock
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.uulan.app.core.ActiveSessionState
import com.uulan.app.core.SessionEngine
import com.uulan.app.core.UulanNative
import com.uulan.app.input.DisplaySwitcher
import com.uulan.app.model.MobileControlPrefs
import com.uulan.app.model.TouchMode
import kotlinx.coroutines.delay
import kotlin.math.max
import kotlin.math.min

@Composable
fun SessionScreen(
    session: ActiveSessionState,
    mobilePrefs: MobileControlPrefs,
    engine: SessionEngine,
) {
    val cursor by engine.cursor.collectAsState()

    var showControlSidebar by remember { mutableStateOf(false) }
    var showFilesSheet by remember { mutableStateOf(false) }
    var browsePath by remember(session.host, session.port) { mutableStateOf("") }
    var showCombosSheet by remember { mutableStateOf(false) }
    var showKeyboardBar by remember { mutableStateOf(false) }
    var softKeyboardOpen by remember { mutableStateOf(false) }
    var showVirtualMouse by remember { mutableStateOf(false) }
    var ballSnapRight by rememberSaveable { mutableStateOf(true) }
    var coveredBottomPx by remember { mutableIntStateOf(0) }
    var sidebarWidthPx by remember { mutableIntStateOf(0) }
    var railWidthPx by remember { mutableIntStateOf(0) }
    var elapsedSeconds by remember { mutableLongStateOf(0L) }
    var surfaceRef by remember { mutableStateOf<SessionSurfaceView?>(null) }
    // When back last opened the controls: another back within BACK_AGAIN_MS disconnects.
    var backOpenedAt by remember { mutableLongStateOf(0L) }
    val density = LocalDensity.current
    val haptic = LocalHapticFeedback.current

    LaunchedEffect(session.host, session.port) {
        elapsedSeconds = 0L
        while (true) {
            delay(1000L)
            elapsedSeconds++
        }
    }

    LaunchedEffect(showControlSidebar) {
        if (!showControlSidebar) sidebarWidthPx = 0
    }

    BackHandler {
        val now = SystemClock.uptimeMillis()
        when {
            showControlSidebar && backOpenedAt != 0L && now - backOpenedAt < BACK_AGAIN_MS -> {
                backOpenedAt = 0L
                showControlSidebar = false
                engine.disconnect()
            }
            showControlSidebar -> showControlSidebar = false
            showFilesSheet -> showFilesSheet = false
            showCombosSheet -> showCombosSheet = false
            softKeyboardOpen -> {
                softKeyboardOpen = false
                surfaceRef?.showSoftKeyboard(false)
            }
            showKeyboardBar -> showKeyboardBar = false
            else -> {
                showControlSidebar = true
                backOpenedAt = now
                engine.showNotice("再返回一次断开连接")
            }
        }
    }

    DisposableEffect(Unit) {
        onDispose {
            surfaceRef?.showSoftKeyboard(false)
        }
    }

    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            .background(Color.Black),
    ) {
        val isLandscape = maxWidth > maxHeight
        val railCollapsed = mobilePrefs.quickRailCollapsed
        val setRailCollapsed: (Boolean) -> Unit = { collapsed ->
            if (mobilePrefs.hapticFeedback) haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
            engine.updateMobilePrefs { it.copy(quickRailCollapsed = collapsed) }
        }
        // The picture moves aside for the open rail where there is room; the folded handle
        // floats over it.
        val effectiveCoveredRightPx = when {
            showControlSidebar -> sidebarWidthPx
            isLandscape && !railCollapsed -> railWidthPx
            else -> 0
        }
        val viewWidthPx = with(density) { maxWidth.toPx() }
        val viewHeightPx = with(density) { maxHeight.toPx() }
        val leftMarginDp = remember(
            viewWidthPx,
            viewHeightPx,
            session.streamWidth,
            session.streamHeight,
            effectiveCoveredRightPx,
        ) {
            if (viewWidthPx <= 0f || viewHeightPx <= 0f) {
                0.dp
            } else {
                val pw = if (session.streamWidth > 0) session.streamWidth.toFloat() else 16f
                val ph = if (session.streamHeight > 0) session.streamHeight.toFloat() else 9f
                val scale = min(viewWidthPx / pw, viewHeightPx / ph)
                val w = pw * scale
                val centeredX = (viewWidthPx - w) / 2f
                val leftPx = if (effectiveCoveredRightPx > 0) {
                    min(centeredX, max(0f, viewWidthPx - effectiveCoveredRightPx - w))
                } else {
                    centeredX
                }
                with(density) { leftPx.toDp() }
            }
        }

        val toggleKeyboard: () -> Unit = {
            val next = !showKeyboardBar
            showKeyboardBar = next
            if (!next) {
                softKeyboardOpen = false
                surfaceRef?.showSoftKeyboard(false)
            }
        }

        val switchDisplayBySwipe: (Float) -> Unit = { swipeDeltaY ->
            val latestSession = engine.state.value.session
            val displays = latestSession?.info?.displays.orEmpty()
            val curIdx = if (latestSession != null) {
                displays.indexOfFirst { it.id == latestSession.info.displayId }.coerceAtLeast(0)
            } else {
                0
            }
            val thresholdPx = with(density) { 48.dp.toPx() }
            val nextIdx = DisplaySwitcher.nextDisplayIndex(curIdx, displays.size, swipeDeltaY, thresholdPx)
            if (nextIdx != null && latestSession != null && !latestSession.reconnecting) {
                val target = displays[nextIdx]
                if (mobilePrefs.hapticFeedback) {
                    haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                }
                val label = target.displayLabel(nextIdx)
                engine.reconnectWith(
                    newDisplayId = target.id,
                    pendingNotice = "正在切换到 $label…",
                    doneNotice = "已切换到 $label",
                )
            }
        }

        AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = { ctx ->
                SessionSurfaceView(ctx, engine).apply {
                    onKeyboardHiddenByHardware = { softKeyboardOpen = false }
                    surfaceRef = this
                }
            },
            update = { view ->
                surfaceRef = view
                view.attachDecoder(engine.videoDecoder)
                view.updateRemoteCursor(cursor)
                view.updateSessionProps(
                    pictureWidth = session.streamWidth,
                    pictureHeight = session.streamHeight,
                    fps = session.info.fps,
                    touchMode = mobilePrefs.touchMode,
                    sensitivity = mobilePrefs.sensitivity,
                    naturalScroll = mobilePrefs.naturalScroll,
                    haptic = mobilePrefs.hapticFeedback,
                    gameMode = session.gameMode,
                    virtualMouseOpen = showVirtualMouse,
                    // Only what the host granted: hosts that can't draw it keep sending pointer shapes.
                    cursorInVideo = session.info.cursorInVideo,
                    hostIsMac = session.info.hostOs == UulanNative.OS_MAC,
                    swapCtrlCmd = session.settings.swapCtrlCmd,
                    coveredBottomPx = coveredBottomPx,
                    coveredRightPx = effectiveCoveredRightPx,
                )
            },
        )

        if (showVirtualMouse && mobilePrefs.touchMode == TouchMode.Direct && !session.gameMode) {
            VirtualMouseOverlay(
                onMoveDelta = { dx, dy, dt -> surfaceRef?.nudgeFromVirtualMouse(dx, dy, dt) },
                onButton = { btn, down -> surfaceRef?.buttonFromVirtualMouse(btn, down) },
                onWheel = { dy -> surfaceRef?.wheelFromVirtualMouse(dy) },
            )
        }

        SessionStatsAndNotices(
            session = session,
            coveredRightPx = effectiveCoveredRightPx,
            leftMarginDp = leftMarginDp,
            elapsedSeconds = elapsedSeconds,
        )

        val coveredRightDp = with(density) { effectiveCoveredRightPx.toDp() }
        val coveredBottomDp = with(density) { coveredBottomPx.toDp() }

        if (session.transfers.isNotEmpty()) {
            TransferBarOverlay(
                transfers = session.transfers,
                coveredRightDp = coveredRightDp,
                bottomPaddingDp = if (showKeyboardBar) coveredBottomDp else 0.dp,
                onCancel = { dir -> engine.cancelTransfer(dir) },
            )
        }

        if (showKeyboardBar) {
            Box(modifier = Modifier.fillMaxSize(), contentAlignment = androidx.compose.ui.Alignment.BottomCenter) {
                KeyboardPanelBar(
                    hostOs = session.info.hostOs,
                    softKeyboardOpen = softKeyboardOpen,
                    combos = session.combos,
                    coveredRightDp = coveredRightDp,
                    onToggleSoftKeyboard = {
                        val next = !softKeyboardOpen
                        softKeyboardOpen = next
                        surfaceRef?.showSoftKeyboard(next)
                    },
                    onSendKey = { code, down -> engine.sendKey(code, down) },
                    onSendCombo = { codes ->
                        if (codes.isEmpty()) engine.releaseAllInput() else engine.sendCombo(codes)
                    },
                    onClose = {
                        softKeyboardOpen = false
                        surfaceRef?.showSoftKeyboard(false)
                        showKeyboardBar = false
                    },
                    onCoveredHeightChanged = { coveredBottomPx = it },
                )
            }
        }

        if (!showControlSidebar) {
            if (isLandscape && railCollapsed) {
                QuickRailHandle(onExpand = { setRailCollapsed(false) })
            } else if (isLandscape) {
                RightQuickRail(
                    session = session,
                    keyboardBarOpen = showKeyboardBar,
                    hapticEnabled = mobilePrefs.hapticFeedback,
                    onOpenSidebar = { showControlSidebar = true },
                    onToggleKeyboardBar = toggleKeyboard,
                    onShowDesktop = {
                        engine.sendCombo(DisplaySwitcher.showDesktopCombo(session.info.hostOs))
                    },
                    onShowAllWindows = {
                        engine.sendCombo(DisplaySwitcher.allWindowsCombo(session.info.hostOs))
                    },
                    onSwitchDisplay = switchDisplayBySwipe,
                    onCollapse = { setRailCollapsed(true) },
                    onWidthChanged = { railWidthPx = it },
                )
            } else {
                FloatingControlBall(
                    edgePos = session.settings.edgePos,
                    snapRight = ballSnapRight,
                    onSnapSideChanged = { ballSnapRight = it },
                    onEdgePosCommit = { engine.updateEdgePos(it) },
                    onClick = { showControlSidebar = true },
                )
            }
        }

        SessionControlSidebar(
            visible = showControlSidebar,
            session = session,
            mobilePrefs = mobilePrefs,
            engine = engine,
            keyboardBarOpen = showKeyboardBar,
            virtualMouseOpen = showVirtualMouse,
            onToggleKeyboardBar = toggleKeyboard,
            onToggleVirtualMouse = { showVirtualMouse = !showVirtualMouse },
            onOpenFiles = { showFilesSheet = true },
            onOpenCombos = { showCombosSheet = true },
            onResetZoom = { surfaceRef?.resetZoom() },
            onCoveredWidthChanged = { sidebarWidthPx = it },
            onDismiss = { showControlSidebar = false },
        )
    }

    if (showFilesSheet) {
        RemoteFilesSheet(
            session = session,
            engine = engine,
            initialPath = browsePath,
            onPathChanged = { browsePath = it },
            onDismiss = { showFilesSheet = false },
        )
    }

    if (showCombosSheet) {
        CombosSheet(
            hostOs = session.info.hostOs,
            combos = session.combos,
            onSendCombo = { codes ->
                if (codes.isEmpty()) engine.releaseAllInput() else engine.sendCombo(codes)
                showCombosSheet = false
            },
            onDismiss = { showCombosSheet = false },
        )
    }
}

/** How soon a second back gesture must follow the one that opened the controls to disconnect. */
private const val BACK_AGAIN_MS = 2000L
