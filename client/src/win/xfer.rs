//! The transfer bar (UI_SPEC.md, 文件互传): the file batches under way (`files::Transfers`) in
//! an owned, non-activating popup at the bottom of the video. One row per direction: title and a
//! 取消 button, a progress bar (moving while the files are listed), the size / speed / time left.
//! It takes the mouse (unlike the toast) but only over itself.

use super::*;
use crate::files::{Row, Transfers};
use chrome::{fill, inside, paint_buffered, rgb, round_fill, round_frame, text};

const XFER_CLASS: windows::core::PCWSTR = w!("uulan.xfer");
/// Logical px.
const W_MAX: f32 = 460.0;
const W_MIN: f32 = 240.0;
const PAD_X: f32 = 14.0;
const PAD_Y: f32 = 10.0;
/// Title 24, gap 6, bar 4, gap 2, detail 18.
const ROW_H: f32 = 54.0;
const ROW_GAP: f32 = 8.0;
/// Above the video's bottom edge.
const BOTTOM: f32 = 18.0;
const RADIUS: f32 = 12.0;
const TIMER_ANIM: usize = 1;

const BG: COLORREF = rgb(30, 30, 30);
const BORDER: COLORREF = rgb(78, 78, 78);
const TEXT: COLORREF = rgb(235, 235, 235);
const DIM: COLORREF = rgb(160, 160, 160);
const TRACK: COLORREF = rgb(68, 68, 68);
const ACCENT: COLORREF = rgb(96, 205, 255);
const BTN: COLORREF = rgb(58, 58, 58);
const BTN_HOVER: COLORREF = rgb(76, 76, 76);
const BTN_PRESS: COLORREF = rgb(92, 92, 92);
const BTN_OFF: COLORREF = rgb(44, 44, 44);

#[derive(Default)]
pub(super) struct Xfer {
    /// Created on first use.
    wnd: Cell<HWND>,
    model: RefCell<Transfers>,
    /// What is drawn (from `model`, at the last update).
    rows: RefCell<Vec<Row>>,
    hover: Cell<Option<Dir>>,
    press: Cell<Option<Dir>>,
    size: Cell<(i32, i32)>,
    anim: Cell<bool>,
    tracking: Cell<bool>,
}

struct RowRects {
    title: RECT,
    cancel: RECT,
    bar: RECT,
    detail: RECT,
}

impl Ui {
    /// An event from the file connection: the bar follows the batches under way.
    pub(super) fn xfer_event(&self, e: &FileEvent) {
        if self.xfer.model.borrow_mut().apply(e) {
            self.update_xfer();
        }
    }

    /// Files are being sent or received (for 取消所有传输).
    pub(super) fn transfers_active(&self) -> bool {
        self.xfer.model.borrow().is_active() || self.file_jobs.borrow().iter().any(|j| matches!(j, FileJob::Send(_) | FileJob::Paste(..)))
    }

    /// 取消 on a row (`Some(dir)`), or 取消所有传输 (None).
    pub(super) fn cancel_files(&self, dir: Option<Dir>) {
        let mut any = false;
        if dir != Some(Dir::Recv) {
            // Still waiting for the file connection to open.
            let mut jobs = self.file_jobs.borrow_mut();
            let n = jobs.len();
            jobs.retain(|j| !matches!(j, FileJob::Send(_) | FileJob::Paste(..)));
            any |= jobs.len() != n;
        }
        let dirs = match dir {
            Some(d) => vec![d],
            None => vec![Dir::Send, Dir::Recv],
        };
        let link = self.files.borrow().as_ref().map(|(_, l)| l.clone());
        if let Some(link) = link.filter(|l| !l.is_closed()) {
            for d in dirs {
                if link.cancel(d) {
                    any = true;
                    self.xfer.model.borrow_mut().set_cancelling(d);
                }
            }
        }
        if !any {
            self.set_notice("没有正在进行的文件传输");
        }
        self.update_xfer();
    }

    /// Shows, places and redraws the bar; hides it when nothing is under way.
    pub(super) fn update_xfer(&self) {
        let rows = self.xfer.model.borrow().rows();
        let n = rows.len() as i32;
        *self.xfer.rows.borrow_mut() = rows;
        unsafe {
            let show = n > 0 && IsWindowVisible(self.hwnd).as_bool() && !IsIconic(self.hwnd).as_bool();
            if !show {
                let w = self.xfer.wnd.get();
                if !w.is_invalid() {
                    let _ = ShowWindow(w, SW_HIDE);
                    self.set_xfer_anim(w, false);
                }
                self.xfer.hover.set(None);
                self.xfer.press.set(None);
                return;
            }
            let wnd = self.xfer_wnd();
            if wnd.is_invalid() {
                return;
            }
            let s = self.scale();
            let px = |v: f32| (v * s).round() as i32;
            let mut vr = RECT::default();
            let _ = GetWindowRect(self.video_wnd, &mut vr);
            let vw = vr.right - vr.left;
            let bw = px(W_MAX).min(vw - px(32.0)).max(px(W_MIN));
            let bh = 2 * px(PAD_Y) + n * px(ROW_H) + (n - 1) * px(ROW_GAP);
            let x = vr.left + (vw - bw) / 2;
            let y = vr.bottom - bh - px(BOTTOM);
            // Coming up: on top of the session window (its owner), which may have been raised.
            let z = if IsWindowVisible(wnd).as_bool() { SWP_NOZORDER } else { SET_WINDOW_POS_FLAGS(0) };
            let _ = SetWindowPos(wnd, HWND_TOP, x, y, bw, bh, SWP_NOACTIVATE | SWP_SHOWWINDOW | z);
            if self.xfer.size.get() != (bw, bh) {
                self.xfer.size.set((bw, bh));
                let r = px(RADIUS);
                let rgn = CreateRoundRectRgn(0, 0, bw + 1, bh + 1, r, r);
                SetWindowRgn(wnd, rgn, true);
            }
            let indeterminate = self.xfer.rows.borrow().iter().any(|r| r.fraction.is_none());
            self.set_xfer_anim(wnd, indeterminate);
            let _ = InvalidateRect(wnd, None, false);
        }
    }

    /// Redraws ~25 times a second while a bar is indeterminate (files being listed).
    fn set_xfer_anim(&self, wnd: HWND, on: bool) {
        if self.xfer.anim.replace(on) == on {
            return;
        }
        unsafe {
            if on {
                SetTimer(wnd, TIMER_ANIM, 40, None);
            } else {
                let _ = KillTimer(wnd, TIMER_ANIM);
            }
        }
    }

    fn xfer_wnd(&self) -> HWND {
        let w = self.xfer.wnd.get();
        if !w.is_invalid() {
            return w;
        }
        static CLASS: OnceLock<bool> = OnceLock::new();
        unsafe {
            let Ok(hinst) = GetModuleHandleW(None).map(HINSTANCE::from) else { return HWND::default() };
            let registered = *CLASS.get_or_init(|| {
                let c = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(xfer_proc),
                    hInstance: hinst,
                    hCursor: self.arrow,
                    lpszClassName: XFER_CLASS,
                    ..Default::default()
                };
                RegisterClassExW(&c) != 0
            });
            if !registered {
                return HWND::default();
            }
            let w = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
                XFER_CLASS,
                w!(""),
                WS_POPUP,
                0,
                0,
                10,
                10,
                self.hwnd,
                None,
                hinst,
                None,
            )
            .unwrap_or_default();
            if !w.is_invalid() {
                let _ = SetLayeredWindowAttributes(w, COLORREF(0), 242, LWA_ALPHA);
            }
            self.xfer.wnd.set(w);
            w
        }
    }

    fn xfer_layout(&self, width: i32, k: usize) -> RowRects {
        let s = self.scale();
        let px = |v: f32| (v * s).round() as i32;
        let top = px(PAD_Y) + k as i32 * (px(ROW_H) + px(ROW_GAP));
        let (l, r) = (px(PAD_X), width - px(PAD_X));
        let bw = self.text_width("取消") + px(22.0);
        let cancel = RECT { left: r - bw, top, right: r, bottom: top + px(24.0) };
        let title = RECT { left: l, top, right: cancel.left - px(10.0), bottom: top + px(24.0) };
        let bar = RECT { left: l, top: top + px(30.0), right: r, bottom: top + px(34.0) };
        let detail = RECT { left: l, top: top + px(36.0), right: r, bottom: top + px(ROW_H) };
        RowRects { title, cancel, bar, detail }
    }

    fn paint_xfer(&self, hwnd: HWND) {
        unsafe {
            paint_buffered(hwnd, None, |hdc, rc| {
                let s = self.scale();
                fill(hdc, &rc, BG);
                round_frame(hdc, &rc, (RADIUS * s).round() as i32, BG, BORDER);
                let old = SelectObject(hdc, self.font.get());
                let (hover, press) = (self.xfer.hover.get(), self.xfer.press.get());
                for (k, row) in self.xfer.rows.borrow().iter().enumerate() {
                    let l = self.xfer_layout(rc.right, k);
                    text(hdc, &row.title, &l.title, TEXT, DT_LEFT | DT_END_ELLIPSIS);
                    let bg = if row.cancelling {
                        BTN_OFF
                    } else if press == Some(row.dir) {
                        BTN_PRESS
                    } else if hover == Some(row.dir) {
                        BTN_HOVER
                    } else {
                        BTN
                    };
                    round_fill(hdc, &l.cancel, (6.0 * s) as i32, bg);
                    text(hdc, "取消", &l.cancel, if row.cancelling { DIM } else { TEXT }, DT_CENTER);
                    let h = l.bar.bottom - l.bar.top;
                    round_fill(hdc, &l.bar, h, TRACK);
                    let w = l.bar.right - l.bar.left;
                    let lit = match row.fraction {
                        Some(f) => RECT { right: l.bar.left + (w as f32 * f.clamp(0.0, 1.0)) as i32, ..l.bar },
                        None => {
                            // A quarter-width piece sweeping across, once every 1.4 s.
                            let seg = w / 4;
                            let t = (crate::net::now_us() / 1000 % 1400) as f32 / 1400.0;
                            let x = l.bar.left - seg + ((w + seg) as f32 * t) as i32;
                            RECT { left: x.max(l.bar.left), right: (x + seg).min(l.bar.right), ..l.bar }
                        }
                    };
                    if lit.right > lit.left {
                        round_fill(hdc, &lit, h, if row.cancelling { DIM } else { ACCENT });
                    }
                    text(hdc, &row.detail, &l.detail, DIM, DT_LEFT | DT_END_ELLIPSIS);
                }
                SelectObject(hdc, old);
            });
        }
    }

    fn xfer_mouse(&self, hwnd: HWND, msg: u32, x: i32, y: i32) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let hit = self
            .xfer
            .rows
            .borrow()
            .iter()
            .enumerate()
            .find(|(k, r)| !r.cancelling && inside(&self.xfer_layout(rc.right, *k).cancel, x, y))
            .map(|(_, r)| r.dir);
        let redraw = || unsafe {
            let _ = InvalidateRect(hwnd, None, false);
        };
        unsafe {
            match msg {
                WM_MOUSEMOVE => {
                    if !self.xfer.tracking.replace(true) {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    if self.xfer.hover.replace(hit) != hit {
                        redraw();
                    }
                }
                WM_MOUSELEAVE => {
                    self.xfer.tracking.set(false);
                    if self.xfer.hover.replace(None).is_some() && self.xfer.press.get().is_none() {
                        redraw();
                    }
                }
                WM_LBUTTONDOWN => {
                    self.xfer.press.set(hit);
                    if hit.is_some() {
                        SetCapture(hwnd);
                    }
                    redraw();
                }
                WM_LBUTTONUP => {
                    let pressed = self.xfer.press.take();
                    let _ = ReleaseCapture();
                    redraw();
                    if pressed.is_some() && pressed == hit {
                        self.cancel_files(pressed);
                    }
                }
                _ => {}
            }
        }
    }
}

unsafe extern "system" fn xfer_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let _cb = CbGuard::enter(6, hwnd, msg, wparam.0, lparam.0 as usize);
    let Some(ui) = ui().filter(|u| u.xfer.wnd.get() == hwnd) else {
        if msg == WM_PAINT {
            let mut ps = PAINTSTRUCT::default();
            BeginPaint(hwnd, &mut ps);
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            ui.paint_xfer(hwnd);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            SetCursor(ui.arrow);
            LRESULT(1)
        }
        WM_TIMER => {
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSELEAVE => {
            ui.xfer_mouse(hwnd, msg, lo(lparam), hi(lparam));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
