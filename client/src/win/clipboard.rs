//! Windows clipboard access: plain text (CF_UNICODETEXT) and, for copy-paste of files, a file
//! list (CF_HDROP).

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::CF_UNICODETEXT;

/// The clipboard may be held by another app for a moment: retry briefly.
unsafe fn open(hwnd: HWND) -> bool {
    for _ in 0..10 {
        if OpenClipboard(hwnd).is_ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    false
}

pub fn get_text(hwnd: HWND) -> Option<String> {
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_err() || !open(hwnd) {
            return None;
        }
        let mut out = None;
        if let Ok(h) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
            let g = HGLOBAL(h.0);
            let max_units = (GlobalSize(g) / 2).min(4 << 20);
            let p = GlobalLock(g) as *const u16;
            if !p.is_null() {
                let mut n = 0usize;
                while n < max_units && *p.add(n) != 0 {
                    n += 1;
                }
                out = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)));
                let _ = GlobalUnlock(g);
            }
        }
        let _ = CloseClipboard();
        // Windows line endings -> Mac.
        out.map(|s| s.replace("\r\n", "\n"))
    }
}

/// Returns the clipboard sequence number after our write (to ignore our own update).
pub fn set_text(hwnd: HWND, text: &str) -> Option<u32> {
    let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if !open(hwnd) {
            return None;
        }
        let _ = EmptyClipboard();
        let mut ok = false;
        if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
            let p = GlobalLock(g) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                let _ = GlobalUnlock(g);
                // On success the clipboard owns the memory.
                ok = SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(g.0)).is_ok();
            }
            if !ok {
                let _ = GlobalFree(g);
            }
        }
        let _ = CloseClipboard();
        ok.then(|| GetClipboardSequenceNumber())
    }
}

/// Puts `paths` on the clipboard as copied files (CF_HDROP, "Preferred DropEffect" = copy), as
/// Explorer's Ctrl+C does. Returns the sequence number after our write.
pub fn set_files(hwnd: HWND, paths: &[std::path::PathBuf]) -> Option<u32> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::w;
    // DROPFILES { pFiles, pt, fNC, fWide } then the paths, each 0-terminated, and one more 0.
    let mut list: Vec<u16> = Vec::new();
    for p in paths {
        list.extend(p.as_os_str().encode_wide());
        list.push(0);
    }
    list.push(0);
    const HEAD: usize = 20;
    let bytes = HEAD + list.len() * 2;
    unsafe {
        if !open(hwnd) {
            return None;
        }
        let _ = EmptyClipboard();
        let mut ok = false;
        if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
            let p = GlobalLock(g) as *mut u8;
            if !p.is_null() {
                std::ptr::write_bytes(p, 0, HEAD);
                std::ptr::copy_nonoverlapping((HEAD as u32).to_le_bytes().as_ptr(), p, 4);
                std::ptr::copy_nonoverlapping(1u32.to_le_bytes().as_ptr(), p.add(16), 4); // fWide
                std::ptr::copy_nonoverlapping(list.as_ptr() as *const u8, p.add(HEAD), list.len() * 2);
                let _ = GlobalUnlock(g);
                ok = SetClipboardData(15 /* CF_HDROP */, HANDLE(g.0)).is_ok();
            }
            if !ok {
                let _ = GlobalFree(g);
            }
        }
        if ok {
            let effect = RegisterClipboardFormatW(w!("Preferred DropEffect"));
            if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, 4) {
                let p = GlobalLock(g) as *mut u32;
                let mut effect_ok = false;
                if !p.is_null() {
                    *p = 1; // DROPEFFECT_COPY
                    let _ = GlobalUnlock(g);
                    effect_ok = SetClipboardData(effect, HANDLE(g.0)).is_ok();
                }
                if !effect_ok {
                    let _ = GlobalFree(g);
                }
            }
        }
        let _ = CloseClipboard();
        ok.then(|| GetClipboardSequenceNumber())
    }
}

/// Empties the clipboard (what we put there is no longer valid).
pub fn clear(hwnd: HWND) {
    unsafe {
        if open(hwnd) {
            let _ = EmptyClipboard();
            let _ = CloseClipboard();
        }
    }
}

/// Files copied (CF_HDROP) are on the clipboard; cheap (does not open it).
pub fn has_files() -> bool {
    unsafe { IsClipboardFormatAvailable(15).is_ok() }
}

pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

pub fn listen(hwnd: HWND, on: bool) {
    unsafe {
        let _ = if on { AddClipboardFormatListener(hwnd) } else { RemoveClipboardFormatListener(hwnd) };
    }
}
