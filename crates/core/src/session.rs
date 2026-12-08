//! What the launcher (or the command line) hands to a viewer session, and what it gets back.

use crate::config::Settings;
use crate::net::Params;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct SessionRequest {
    pub addr: String,
    pub port: u16,
    pub password: String,
    /// 0 = the host's main display.
    pub display_id: u32,
    /// Native pixel size of the chosen display if known (discovery), for the bitrate estimate.
    pub native: Option<(u32, u32)>,
    pub settings: Settings,
    pub hevc_available: bool,
    /// Command-line overrides; cleared as soon as the user picks a preset in the session menu.
    pub size_override: Option<(u16, u16)>,
    pub bitrate_override: Option<u32>,
    /// The screen the session window opens on (net::Params::screen), filled in by the platform.
    pub screen: Option<(u16, u16, u16)>,
}

/// T_SECURE_DESKTOP: what the viewer shows while the host can't capture its lock screen.
pub const SECURE_DESKTOP_NOTICE: &str =
    "对方电脑锁屏了或弹出了 UAC 授权窗口，要在对方电脑上安装 uulan 系统服务才能看到和操作";

/// T_INPUT_BLOCKED: what the viewer shows while the host's input can't reach `app`.
pub fn input_blocked_notice(app: &str) -> String {
    format!(
        "对方电脑前台是以管理员身份运行的「{app}」，Windows 拦下了远程的鼠标键盘；\
         要在对方电脑上安装 uulan 系统服务（或以管理员身份运行 uulan）才能操作它"
    )
}

/// HelloAck status 3 from a host too old to say why (newer hosts send the reason after the status).
pub const OLD_HOST_START_FAILED: &str = "被控端没能开始抓屏和编码。它的 uulan 版本较旧，没有说明原因；\
     常见原因：Mac 没给 uulan「屏幕录制」权限，或显示器在睡眠；Windows 电脑没有可用的显卡硬件编码器（没装显卡驱动、虚拟机）。\
     把被控端更新到最新版，就能在这里看到具体原因";

/// A refused HelloAck in words: the host's own reason when it sent one (after the status byte),
/// else what the status means.
pub fn hello_refused(status: u8, reason: &[u8]) -> String {
    let reason = String::from_utf8_lossy(reason).trim().to_string();
    if !reason.is_empty() {
        return reason;
    }
    match status {
        1 => "密码不对：请输入对方 uulan「本机」页（或菜单栏 / 托盘图标）里显示的密码".into(),
        2 => "两边的 uulan 版本不一致，连不上：请把两台设备上的 uulan 都更新到最新版".into(),
        4 => SECURE_DESKTOP_NOTICE.into(),
        _ => OLD_HOST_START_FAILED.into(),
    }
}

/// The TCP connect to `addr` failed.
pub fn connect_failed(addr: std::net::SocketAddr, e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    // macOS / iOS: without the 本地网络 (Local Network) permission, connecting to a LAN address
    // fails as if the host were unreachable.
    let local_network = if cfg!(any(target_os = "macos", target_os = "ios")) {
        "；这台设备是苹果系统的话，还要在 系统设置 › 隐私与安全性 › 本地网络 里允许 uulan"
    } else {
        ""
    };
    match e.kind() {
        TimedOut => format!(
            "连接 {addr} 超时：对方电脑没开机、不在同一个局域网，或被防火墙挡住了\
             （Windows 第一次打开 uulan 时，防火墙弹窗要允许它访问「专用网络」）"
        ),
        ConnectionRefused => format!(
            "{addr} 拒绝了连接：那台电脑开着，但没有运行 uulan 或没打开「允许被控」，或者端口不是 {}",
            addr.port()
        ),
        HostUnreachable | NetworkUnreachable => {
            format!("连不上 {addr}：网络不通。确认两台设备在同一个局域网、地址没写错{local_network}")
        }
        PermissionDenied => format!("连不上 {addr}：系统不允许 uulan 访问这个网络{local_network}"),
        AddrNotAvailable => format!("{addr} 不是能连接的地址，请检查 IP"),
        _ => format!("无法连接 {addr}：{e}"),
    }
}

/// The host's name or address didn't resolve to an IPv4 address.
pub fn host_not_found(host: &str) -> String {
    format!("找不到「{host}」：地址写错了，或这个名字在局域网里解析不出来，试试直接填对方的 IPv4 地址")
}

/// The control connection broke mid-session (without a T_BYE / T_HOST_ERROR first).
pub fn connection_broke(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        UnexpectedEof => "被控端关闭了连接（对方退出了 uulan、关掉了「允许被控」，或那台电脑睡眠 / 关机了）".into(),
        ConnectionReset | ConnectionAborted => "连接被重置：对方的 uulan 退出了，或网络中断了".into(),
        TimedOut | HostUnreachable | NetworkUnreachable => "和被控端失去联系：网络断了，或对方电脑睡眠 / 断网了".into(),
        _ => format!("和被控端的连接断了：{e}"),
    }
}

/// Why the host closed the session (T_BYE).
pub fn bye_message(code: u8) -> &'static str {
    match code {
        crate::proto::BYE_REPLACED => "另一台设备连接了被控端，本会话已被顶替",
        crate::proto::BYE_CLOSED_ON_HOST => "被控端那边断开了连接",
        _ => "被控端结束了会话",
    }
}

impl SessionRequest {
    /// Asks the host for its display sizes if the launcher didn't know them, so that
    /// "native"/4K picks the right codec and bitrate.
    pub fn resolve_native(&mut self) {
        if self.native.is_some() {
            return;
        }
        if let Some(f) = crate::discovery::probe(&self.addr, self.port, std::time::Duration::from_millis(500)) {
            let d = f.displays.iter().find(|d| d.id == self.display_id).or_else(|| f.displays.iter().find(|d| d.main));
            self.native = d.map(|d| (d.width as u32, d.height as u32));
        }
    }

    pub fn params(&self, game_mode: bool) -> Params {
        let mut p = self.settings.to_params(&self.password, self.display_id, self.native, self.hevc_available);
        if let Some((w, h)) = self.size_override {
            p.width = w;
            p.height = h;
            if self.settings.codec == crate::config::CodecPref::Auto {
                p.hevc = self.hevc_available && (self.settings.chroma_444 || w as u64 * h as u64 > 2560 * 1600);
            }
            p.chroma_444 = self.settings.chroma_444 && p.hevc;
        }
        if let Some(b) = self.bitrate_override {
            p.bitrate_kbps = b;
        }
        p.screen = self.screen;
        // Game mode moves the Mac pointer relatively; without a local cursor the user
        // would not see it, so draw it into the video.
        p.cursor_in_video |= game_mode;
        p
    }
}

pub struct SessionEnd {
    /// Settings as changed from the in-session menu (to be saved).
    pub settings: Settings,
    pub display_id: u32,
    /// Host name reported by the host, if we got that far.
    pub host_name: Option<String>,
    /// Display list reported by the host.
    pub displays: Vec<crate::proto::DisplayInfo>,
    /// OS_MAC / OS_WINDOWS reported by the host.
    pub host_os: Option<u8>,
    pub error: Option<String>,
}

/// Shared between a running session and the launcher.
#[derive(Clone, Default)]
pub struct SessionCtl {
    /// Set by the launcher to end the session.
    pub stop: Arc<AtomicBool>,
    /// Set by the session once the first connection succeeded.
    pub connected: Arc<AtomicBool>,
    /// One-line live status for the launcher (non-Windows viewer).
    pub status: Arc<Mutex<String>>,
    /// Wakes the launcher's UI.
    pub notify: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl SessionCtl {
    pub fn notify(&self) {
        if let Some(n) = &self.notify {
            n();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Error, ErrorKind};

    #[test]
    fn refused_hello_uses_the_hosts_reason() {
        assert_eq!(hello_refused(3, "对方电脑没有可用的硬件视频编码器".as_bytes()), "对方电脑没有可用的硬件视频编码器");
        // Older hosts send the status alone.
        assert!(hello_refused(1, b"").starts_with("密码不对"));
        assert!(hello_refused(2, b"  ").contains("版本不一致"));
        assert_eq!(hello_refused(4, b""), SECURE_DESKTOP_NOTICE);
        assert_eq!(hello_refused(3, b""), OLD_HOST_START_FAILED);
        assert_eq!(hello_refused(9, b""), OLD_HOST_START_FAILED);
    }

    #[test]
    fn network_errors_in_words() {
        let addr: std::net::SocketAddr = "192.168.0.202:47800".parse().unwrap();
        let t = connect_failed(addr, &Error::from(ErrorKind::ConnectionRefused));
        assert!(t.contains("192.168.0.202:47800") && t.contains("允许被控"), "{t}");
        let t = connect_failed(addr, &Error::from(ErrorKind::TimedOut));
        assert!(t.contains("超时") && t.contains("防火墙"), "{t}");
        let t = connect_failed(addr, &Error::from(ErrorKind::HostUnreachable));
        assert!(t.contains("网络不通"), "{t}");
        assert!(connection_broke(&Error::from(ErrorKind::UnexpectedEof)).contains("关闭了连接"));
        assert!(connection_broke(&Error::from(ErrorKind::ConnectionReset)).contains("重置"));
        assert!(host_not_found("studio-mac.local").contains("「studio-mac.local」"));
    }

    /// A host on 127.0.0.1 that answers Hello with `ack`; what does connect() say?
    fn refused_by(ack: Vec<u8>) -> String {
        use crate::net::{connect, read_msg, write_msg, Params};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let host = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let (ty, _) = read_msg(&mut s).unwrap();
            assert_eq!(ty, crate::proto::T_HELLO);
            write_msg(&mut s, crate::proto::T_HELLO_ACK, &ack).unwrap();
        });
        let p = Params {
            width: 1920,
            height: 1080,
            fps: 60,
            bitrate_kbps: 20_000,
            hevc: false,
            chroma_444: false,
            cursor_in_video: false,
            audio: false,
            clipboard: false,
            display_id: 0,
            password: "123456".into(),
            swap_ctrl_cmd: false,
            viewport: None,
            screen: None,
        };
        let e = connect("127.0.0.1", port, &p).err().expect("connect should fail");
        host.join().unwrap();
        format!("{e:#}")
    }

    #[test]
    fn viewer_shows_the_hosts_reason() {
        let mut ack = vec![3u8];
        ack.extend_from_slice("对方电脑没有可用的硬件视频编码器".as_bytes());
        assert_eq!(refused_by(ack), "对方电脑没有可用的硬件视频编码器");
        // An older host: the status alone.
        assert_eq!(refused_by(vec![3]), OLD_HOST_START_FAILED);
        assert!(refused_by(vec![1]).starts_with("密码不对"));
    }
}
