//! Why this PC can't stream, in words for the person at the viewer: sent after a refused
//! HelloAck's status and in T_HOST_ERROR. They sit at the other computer, so this one is "对方电脑".

use windows::core::HRESULT;

/// An error whose text is already written for the viewer (see [`for_viewer`]).
#[derive(Debug)]
pub struct ForViewer(pub String);

impl std::fmt::Display for ForViewer {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ForViewer {}

pub fn err(text: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(ForViewer(text.into()))
}

/// The viewer's text for `e`: its [`ForViewer`] if it has one, else what its HRESULT means,
/// else the technical text in a sentence (`when`: "开始推流时", "推流中途").
pub fn for_viewer(e: &anyhow::Error, when: &str) -> String {
    // downcast_ref also sees contexts; chain() also sees std `source()`s.
    let viewer = e.downcast_ref::<ForViewer>().or_else(|| e.chain().find_map(|c| c.downcast_ref::<ForViewer>()));
    if let Some(f) = viewer {
        return f.0.clone();
    }
    let win = e.downcast_ref::<windows::core::Error>().or_else(|| e.chain().find_map(|c| c.downcast_ref::<windows::core::Error>()));
    if let Some(t) = win.and_then(|w| hresult(w.code())) {
        return t.to_string();
    }
    format!("对方电脑{when}出错了（{e:#}）。再连一次试试；一直这样的话，在对方电脑上「关于 › 导出日志」，把日志发给开发者")
}

/// HRESULTs that mean the same thing wherever they come from.
fn hresult(code: HRESULT) -> Option<&'static str> {
    use windows::Win32::Graphics::Dxgi::*;
    Some(match code {
        DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_RESET | DXGI_ERROR_DEVICE_HUNG => {
            "对方电脑的显卡驱动刚刚重置或更新了，再连一次就好"
        }
        DXGI_ERROR_SESSION_DISCONNECTED => {
            "对方电脑的桌面现在不在屏幕上（远程桌面 RDP 断开了，或切换到了别的用户），没有可以抓的画面"
        }
        DXGI_ERROR_NOT_CURRENTLY_AVAILABLE => {
            "对方电脑上同时抓屏的程序太多了（Windows 最多允许 4 个）：关掉其他录屏、直播或远程软件再试"
        }
        _ => return None,
    })
}

/// Desktop Duplication refused the monitor (E_ACCESSDENIED, the lock screen, is handled apart).
pub fn duplication(e: windows::core::Error) -> anyhow::Error {
    use windows::Win32::Graphics::Dxgi::DXGI_ERROR_UNSUPPORTED;
    match hresult(e.code()) {
        Some(t) => err(t),
        None if e.code() == DXGI_ERROR_UNSUPPORTED => err(format!(
            "对方电脑的这块屏幕不支持 Windows 的桌面抓屏（{}）：显示器接在另一块显卡上、在远程桌面 RDP 会话里，\
             或显卡驱动太旧；把显示器接到正在用的那块显卡上，或更新显卡驱动",
            hex(e.code())
        )),
        None => err(format!("对方电脑抓屏失败（Desktop Duplication {}：{}）", hex(e.code()), e.message().trim())),
    }
}

/// No D3D11 device with video support on the monitor's adapter.
pub fn no_gpu(adapter: &str, e: &anyhow::Error) -> anyhow::Error {
    err(format!(
        "对方电脑的显卡（{adapter}）用不了 Direct3D 11 视频处理（{e:#}）：uulan 被控端要用显卡来抓屏和编码，\
         显卡驱动没装好、没有显卡的电脑或虚拟机都不行；装好显卡驱动再试"
    ))
}

pub const NO_ENCODER: &str = "对方电脑没有可用的硬件视频编码器：uulan 被控端目前要用显卡（NVIDIA、AMD 或 Intel 核显）来编码，\
     没有显卡的电脑、虚拟机，或显卡驱动没装好时用不了";

pub fn encoders_failed(details: &str) -> anyhow::Error {
    err(format!(
        "对方电脑的硬件视频编码器打不开（{details}）：可能被其他录屏、直播或远程软件占满了，或显卡驱动有问题；\
         关掉那些软件或更新显卡驱动再试"
    ))
}

pub const NO_DISPLAY: &str = "对方电脑没有能抓的显示器：显示器关了或没接好；没有显卡的电脑和虚拟机上，\
     Windows 只有软件渲染的显示适配器，uulan 抓不了它的画面";

pub const NO_MEDIA_FEATURES: &str =
    "对方电脑的 Windows 缺少媒体功能（N / KN 版系统）：在那台电脑上装「媒体功能包」（Media Feature Pack）后才能被控";

pub const REPLACED_WHILE_STARTING: &str = "另一台设备同时连接了对方电脑，这次连接被顶替了";

pub const VIDEO_THREAD_DIED: &str =
    "对方电脑的 uulan 视频线程意外退出了：再连一次试试；一直这样的话，在对方电脑上「关于 › 导出日志」，把日志发给开发者";

pub const BAD_HELLO: &str = "对方电脑没看懂这边发的连接请求：两边的 uulan 版本可能不一致，请都更新到最新版";

pub const HOST_OFF: &str = "对方电脑上的 uulan 关掉了「允许被控」：在那台电脑的「本机」页打开它";

pub fn version_mismatch(viewer: u16) -> String {
    format!(
        "两边的 uulan 版本不一致，连不上（对方电脑是协议 v{}，这边是 v{viewer}）：请把两台设备上的 uulan 都更新到最新版",
        crate::proto::VERSION
    )
}

fn hex(code: HRESULT) -> String {
    format!("0x{:08X}", code.0 as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_viewer_text_under_context() {
        let e = err(NO_ENCODER).context("encoder").context("setup");
        assert_eq!(for_viewer(&e, "开始推流时"), NO_ENCODER);
        let e = anyhow::Error::new(windows::core::Error::from(windows::Win32::Graphics::Dxgi::DXGI_ERROR_DEVICE_REMOVED))
            .context("Desktop Duplication");
        assert!(for_viewer(&e, "推流中途").contains("显卡驱动"));
        let t = for_viewer(&anyhow::anyhow!("SetInputType (NV12)"), "开始推流时");
        assert!(t.starts_with("对方电脑开始推流时出错了") && t.contains("SetInputType"), "{t}");
    }
}
