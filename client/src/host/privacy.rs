//! Privacy screen on the Windows host: black windows over every monitor, so people at this PC
//! see nothing of the remote session. They are excluded from capture (WDA_EXCLUDEFROMCAPTURE,
//! Windows 10 2004 or newer), so Desktop Duplication still gets the desktop underneath and the
//! viewer sees it as usual. Click-through (WS_EX_TRANSPARENT), so injected mouse input reaches
//! the windows below; never activated, so focus stays where it was.
//!
//! The windows live on their own thread with its own message loop; dropping `Overlay` closes
//! them. Re-asserted on top every 500 ms (other topmost windows may come up over them) and
//! rebuilt when the monitor layout changes.

use super::log;
use anyhow::{anyhow, Result};
use std::sync::mpsc::sync_channel;
use std::thread::JoinHandle;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, DeleteObject, DrawTextW, EndPaint, EnumDisplayMonitors, FillRect, GetStockObject,
    SelectObject, SetBkMode, SetTextColor, BLACK_BRUSH, CLEARTYPE_QUALITY, DEFAULT_CHARSET, DT_CENTER,
    DT_SINGLELINE, DT_VCENTER, FW_NORMAL, HBRUSH, HDC, HMONITOR, OUT_DEFAULT_PRECIS, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("uulan.privacy");
const TIMER_TOPMOST: usize = 1;
/// SetWindowDisplayAffinity: hidden from capture (the area shows what is underneath).
const WDA_EXCLUDEFROMCAPTURE: WINDOW_DISPLAY_AFFINITY = WINDOW_DISPLAY_AFFINITY(0x11);

pub struct Overlay {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Overlay {
    /// Covers every monitor. Fails when this Windows can't keep the windows out of capture
    /// (the viewer would see black too).
    pub fn start() -> Result<Overlay> {
        let (tx, rx) = sync_channel(1);
        let thread = std::thread::Builder::new().name("host-privacy".into()).spawn(move || unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let mut wins = Vec::new();
            if let Err(e) = cover(&mut wins) {
                close(&mut wins);
                let _ = tx.send(Err(e));
                return;
            }
            let _ = tx.send(Ok(GetCurrentThreadId()));
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_TIMER && msg.wParam.0 == TIMER_TOPMOST {
                    for &h in &wins {
                        let _ = SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    }
                    continue;
                }
                if msg.message == WM_APP_REBUILD {
                    close(&mut wins);
                    if let Err(e) = cover(&mut wins) {
                        log(format!("privacy screen: rebuild failed: {e:#}"));
                    }
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            close(&mut wins);
        })?;
        match rx.recv() {
            Ok(Ok(thread_id)) => Ok(Overlay { thread_id, thread: Some(thread) }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err(anyhow!("privacy thread died")),
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

const WM_APP_REBUILD: u32 = WM_APP + 1;

fn register() -> bool {
    static DONE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DONE.get_or_init(|| unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: hinst.into(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc) != 0
    })
}

unsafe fn monitors() -> Vec<RECT> {
    unsafe extern "system" fn each(_: HMONITOR, _: HDC, r: *mut RECT, data: LPARAM) -> BOOL {
        (*(data.0 as *mut Vec<RECT>)).push(*r);
        true.into()
    }
    let mut out: Vec<RECT> = Vec::new();
    let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut _ as isize));
    out
}

unsafe fn cover(wins: &mut Vec<HWND>) -> Result<()> {
    if !register() {
        return Err(anyhow!("RegisterClassExW failed"));
    }
    let hinst = GetModuleHandleW(None)?;
    let rects = monitors();
    if rects.is_empty() {
        return Err(anyhow!("no monitors"));
    }
    for r in rects {
        let h = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED,
            CLASS,
            w!("uulan"),
            WS_POPUP,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            None,
            None,
            hinst,
            None,
        )?;
        wins.push(h);
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
        // Must succeed, or the viewer would see the black screen as well.
        SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE)
            .map_err(|e| anyhow!("SetWindowDisplayAffinity: {e} (needs Windows 10 2004 or newer)"))?;
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    SetTimer(wins[0], TIMER_TOPMOST, 500, None);
    Ok(())
}

unsafe fn close(wins: &mut Vec<HWND>) {
    for h in wins.drain(..) {
        let _ = DestroyWindow(h);
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_DISPLAYCHANGE => {
            let _ = PostThreadMessageW(GetCurrentThreadId(), WM_APP_REBUILD, WPARAM(0), LPARAM(0));
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            FillRect(dc, &rc, HBRUSH(GetStockObject(BLACK_BRUSH).0));
            let font = CreateFontW(
                -28,
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                OUT_DEFAULT_PRECIS.0 as u32,
                0,
                CLEARTYPE_QUALITY.0 as u32,
                0,
                w!("Microsoft YaHei UI"),
            );
            let old = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0x00505050));
            let mut text: Vec<u16> = "此电脑正在被远程操作（uulan 隐私屏）".encode_utf16().collect();
            DrawTextW(dc, &mut text, &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(dc, old);
            let _ = DeleteObject(font);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
