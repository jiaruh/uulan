import SwiftUI

private enum MainTab: String, CaseIterable, Identifiable {
    case devices
    case settings
    case about

    var id: String { rawValue }

    var title: String {
        switch self {
        case .devices: return "设备"
        case .settings: return "设置"
        case .about: return "关于"
        }
    }

    var systemImage: String {
        switch self {
        case .devices: return "desktopcomputer"
        case .settings: return "slider.horizontal.3"
        case .about: return "info.circle"
        }
    }
}

struct MainView: View {
    @ObservedObject var appState: AppState
    @Environment(\.horizontalSizeClass) private var horizontalSizeClass
    @State private var selectedTab: MainTab? = .devices

    var body: some View {
        Group {
            if horizontalSizeClass == .regular {
                NavigationSplitView {
                    List(MainTab.allCases, selection: $selectedTab) { tab in
                        Label(tab.title, systemImage: tab.systemImage)
                            .tag(tab)
                    }
                    .navigationTitle("uulan")
                } detail: {
                    NavigationStack {
                        detailView(for: selectedTab ?? .devices)
                    }
                }
            } else {
                TabView(selection: Binding(
                    get: { selectedTab ?? .devices },
                    set: { selectedTab = $0 }
                )) {
                    NavigationStack {
                        DevicesView(appState: appState)
                    }
                    .tabItem {
                        Label(MainTab.devices.title, systemImage: MainTab.devices.systemImage)
                    }
                    .tag(MainTab.devices)

                    NavigationStack {
                        SettingsView(appState: appState)
                    }
                    .tabItem {
                        Label(MainTab.settings.title, systemImage: MainTab.settings.systemImage)
                    }
                    .tag(MainTab.settings)

                    NavigationStack {
                        AboutView(updates: appState.updates)
                    }
                    .tabItem {
                        Label(MainTab.about.title, systemImage: MainTab.about.systemImage)
                    }
                    .tag(MainTab.about)
                }
            }
        }
        .overlay {
            if appState.isConnecting {
                connectingOverlay
            }
        }
        .alert("连接提示", isPresented: Binding(
            get: { appState.connectError != nil },
            set: { if !$0 { appState.connectError = nil } }
        )) {
            Button("确定", role: .cancel) {
                appState.connectError = nil
            }
        } message: {
            Text(appState.connectError ?? "")
        }
    }

    @ViewBuilder
    private func detailView(for tab: MainTab) -> some View {
        switch tab {
        case .devices:
            DevicesView(appState: appState)
        case .settings:
            SettingsView(appState: appState)
        case .about:
            AboutView(updates: appState.updates)
        }
    }

    private var connectingOverlay: some View {
        ZStack {
            Color.black.opacity(0.35).ignoresSafeArea()
            VStack(spacing: 14) {
                ProgressView()
                    .controlSize(.large)
                Text("正在连接…")
                    .font(.headline)
                Button("取消") {
                    appState.cancelConnecting()
                }
                .buttonStyle(.bordered)
            }
            .padding(24)
            .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 16))
        }
    }
}
