//! 桌面端检查更新：启动半分钟后在后台查一次，之后每 6 小时一次，不打扰人；有新版本就在主窗口顶部、
//! 侧栏「关于」和托盘菜单里提示，「前往下载」打开 GitHub 上的发布页。判断在 uulan_core::update。
//!
//! 发布列表用系统自带的 curl 取：macOS 一直有 /usr/bin/curl，Windows 10 1803 起有 System32\curl.exe
//! （uulan 本来就要 1803 以上），不为一个请求多带一套 HTTP 和 TLS 库。

use crate::state::Msg;
use futures::channel::mpsc::UnboundedSender;
use std::process::Command;
use std::time::Duration;
use uulan_core::update::{self, Channel, Update, RELEASES_URL};

/// 后台检查的间隔（uulan 常驻托盘，一开就是好几天）。
pub const INTERVAL: Duration = Duration::from_secs(6 * 3600);
/// 启动后先等一会儿：开机自启时网络常常还没连上，也不跟启动抢时间。
const FIRST_DELAY: Duration = Duration::from_secs(30);

fn curl() -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let system = std::env::var_os("SystemRoot")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| "C:\\Windows".into())
            .join("System32\\curl.exe");
        let mut c = Command::new(if system.exists() { system.into_os_string() } else { "curl.exe".into() });
        // CREATE_NO_WINDOW: no console window flashing up.
        c.creation_flags(0x0800_0000);
        // Schannel's certificate revocation check fails behind many proxies and firewalls.
        c.arg("--ssl-no-revoke");
        c
    }
    #[cfg(not(windows))]
    Command::new("/usr/bin/curl")
}

/// 取一次发布列表，判断有没有比 `current`（view::app_version）新的桌面版。
pub fn check_now(current: &str) -> Result<Option<Update>, String> {
    let out = curl()
        .args([
            "--silent",
            "--show-error",
            "--location",
            "--max-time",
            "20",
            "--header",
            "Accept: application/vnd.github+json",
            "--user-agent",
            "uulan-update-check",
            RELEASES_URL,
        ])
        .output()
        .map_err(|e| format!("运行 curl 失败：{e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("连不上 GitHub（{}）", err.trim()));
    }
    // No --fail: a refusal (rate limit) comes back as JSON whose message check() shows.
    update::check(&String::from_utf8_lossy(&out.stdout), Channel::Desktop, current)
}

/// The background checks, for as long as the app runs.
pub fn spawn(current: String, tx: UnboundedSender<Msg>) {
    let _ = std::thread::Builder::new().name("update-check".into()).spawn(move || {
        std::thread::sleep(FIRST_DELAY);
        loop {
            let r = check_now(&current);
            if let Err(e) = &r {
                eprintln!("update check: {e}");
            }
            if tx.unbounded_send(Msg::UpdateChecked(r)).is_err() {
                return;
            }
            std::thread::sleep(INTERVAL);
        }
    });
}

/// The file to download from the release page for this computer.
pub fn asset(u: &Update) -> &'static str {
    match (cfg!(target_os = "macos"), u.nightly) {
        (true, false) => "uulan-macos-arm64.pkg",
        (true, true) => "uulan-macos-arm64-nightly.pkg",
        (false, false) => "uulan-windows-x64-setup.exe",
        (false, true) => "uulan-windows-x64-nightly-setup.exe",
    }
}

#[cfg(test)]
mod tests {
    /// Against the real GitHub (network): `cargo test -p uulan-ui live_update_check -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_update_check() {
        for v in ["0.3.0", "0.4.0", "0.4.0-nightly (c103bfa)"] {
            println!("{v}: {:?}", super::check_now(v));
        }
    }
}
