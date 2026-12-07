package com.uulan.app.ui

import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.uulan.app.core.MainUiState
import com.uulan.app.core.SessionEngine
import top.yukonga.miuix.kmp.basic.Icon
import top.yukonga.miuix.kmp.basic.IconButton
import top.yukonga.miuix.kmp.basic.MiuixScrollBehavior
import top.yukonga.miuix.kmp.basic.NavigationBar
import top.yukonga.miuix.kmp.basic.NavigationBarItem
import top.yukonga.miuix.kmp.basic.Scaffold
import top.yukonga.miuix.kmp.basic.TopAppBar
import top.yukonga.miuix.kmp.icon.MiuixIcons
import top.yukonga.miuix.kmp.icon.symbol.Add
import top.yukonga.miuix.kmp.icon.symbol.Device
import top.yukonga.miuix.kmp.icon.symbol.Info
import top.yukonga.miuix.kmp.icon.symbol.Refresh
import top.yukonga.miuix.kmp.icon.symbol.Settings
import top.yukonga.miuix.kmp.symbol.rememberSymbolPainter
import top.yukonga.miuix.kmp.symbol.toImageVector

@Composable
fun MainScreen(
    uiState: MainUiState,
    engine: SessionEngine,
) {
    var selectedTab by rememberSaveable { mutableIntStateOf(0) }
    var showManualDialog by rememberSaveable { mutableStateOf(false) }

    val titles = listOf("设备", "设置", "关于")
    val scrollBehavior = MiuixScrollBehavior()

    val navIcons = listOf(
        MiuixIcons.Symbol.Device.toImageVector(),
        MiuixIcons.Symbol.Settings.toImageVector(),
        MiuixIcons.Symbol.Info.toImageVector(),
    )

    Scaffold(
        topBar = {
            TopAppBar(
                title = "uulan",
                largeTitle = titles[selectedTab],
                scrollBehavior = scrollBehavior,
                actions = {
                    if (selectedTab == 0) {
                        IconButton(onClick = { engine.refreshDiscovery() }) {
                            Icon(
                                painter = rememberSymbolPainter(MiuixIcons.Symbol.Refresh),
                                contentDescription = "刷新局域网设备",
                                modifier = Modifier.size(22.dp),
                            )
                        }
                        IconButton(onClick = { showManualDialog = true }) {
                            Icon(
                                painter = rememberSymbolPainter(MiuixIcons.Symbol.Add),
                                contentDescription = "手动输入 IP",
                                modifier = Modifier.size(22.dp),
                            )
                        }
                    }
                },
            )
        },
        bottomBar = {
            NavigationBar {
                titles.forEachIndexed { index, label ->
                    NavigationBarItem(
                        selected = selectedTab == index,
                        onClick = { selectedTab = index },
                        icon = navIcons[index],
                        label = label,
                    )
                }
            }
        },
    ) { paddingValues ->
        when (selectedTab) {
            0 -> DevicesTab(
                uiState = uiState,
                engine = engine,
                paddingValues = paddingValues,
                scrollBehavior = scrollBehavior,
                showManualDialog = showManualDialog,
                onDismissManualDialog = { showManualDialog = false },
                onOpenManualDialog = { showManualDialog = true },
            )
            1 -> SettingsTab(
                uiState = uiState,
                engine = engine,
                paddingValues = paddingValues,
                scrollBehavior = scrollBehavior,
            )
            2 -> AboutTab(
                uiState = uiState,
                engine = engine,
                paddingValues = paddingValues,
                scrollBehavior = scrollBehavior,
            )
        }
    }
}
