//! Shell bits for file transfer: the Downloads folder, files copied in Explorer (CF_HDROP),
//! files dropped on a window, the file picker and "show in Explorer".

use std::path::PathBuf;
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard};
use windows::Win32::UI::Shell::{
    DragFinish, DragQueryFileW, FileOpenDialog, FOLDERID_Downloads, FOLDERID_LocalAppData, IFileOpenDialog, SHGetKnownFolderPath,
    FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, HDROP, KF_FLAG_DEFAULT, SIGDN_FILESYSPATH,
};

const CF_HDROP: u32 = 15;

/// The Downloads folder of the user `token` belongs to (None: this process's user).
pub fn downloads(token: Option<HANDLE>) -> PathBuf {
    unsafe {
        match SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, token.unwrap_or_default()) {
            Ok(p) => {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                if !s.is_empty() {
                    return PathBuf::from(s);
                }
                uulan_core::files::default_downloads()
            }
            Err(_) => uulan_core::files::default_downloads(),
        }
    }
}

unsafe fn hdrop_paths(h: HDROP) -> Vec<PathBuf> {
    let n = DragQueryFileW(h, u32::MAX, None);
    let mut out = Vec::with_capacity(n as usize);
    for i in 0..n {
        let len = DragQueryFileW(h, i, None) as usize;
        let mut buf = vec![0u16; len + 1];
        let got = DragQueryFileW(h, i, Some(&mut buf)) as usize;
        if got > 0 {
            out.push(PathBuf::from(String::from_utf16_lossy(&buf[..got])));
        }
    }
    out
}

/// Files and folders copied in Explorer (Ctrl+C), if any.
pub fn clipboard_files() -> Vec<PathBuf> {
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP).is_err() {
            return Vec::new();
        }
        let mut opened = false;
        for _ in 0..10 {
            if OpenClipboard(None).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        if !opened {
            return Vec::new();
        }
        let out = match GetClipboardData(CF_HDROP) {
            Ok(h) => hdrop_paths(HDROP(h.0)),
            Err(_) => Vec::new(),
        };
        let _ = CloseClipboard();
        out
    }
}

/// WM_DROPFILES: the dropped paths (and frees the drop handle).
pub fn dropped(wparam: usize) -> Vec<PathBuf> {
    unsafe {
        let h = HDROP(wparam as *mut _);
        let out = hdrop_paths(h);
        DragFinish(h);
        out
    }
}

/// Accept files dropped from Explorer, also when this process runs elevated and Explorer does
/// not (UIPI would drop the messages otherwise).
pub fn accept_drops(hwnd: HWND) {
    use windows::Win32::UI::Shell::DragAcceptFiles;
    use windows::Win32::UI::WindowsAndMessaging::{ChangeWindowMessageFilterEx, MSGFLT_ALLOW, WM_COPYDATA, WM_DROPFILES};
    unsafe {
        DragAcceptFiles(hwnd, true);
        for m in [WM_DROPFILES, WM_COPYDATA, 0x0049 /* WM_COPYGLOBALDATA */] {
            let _ = ChangeWindowMessageFilterEx(hwnd, m, MSGFLT_ALLOW, None);
        }
    }
}

/// The file picker (several files at once). Empty when cancelled.
pub fn pick_files(owner: HWND, title: &str) -> Vec<PathBuf> {
    pick(owner, title, false)
}

/// The folder picker (several at once); empty when cancelled.
pub fn pick_folders(owner: HWND, title: &str) -> Vec<PathBuf> {
    pick(owner, title, true)
}

fn pick(owner: HWND, title: &str, folders: bool) -> Vec<PathBuf> {
    unsafe {
        let _com = super::ComGuard::init_sta();
        let Ok(dlg) = CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) else {
            return Vec::new();
        };
        if let Ok(o) = dlg.GetOptions() {
            let kind = if folders { FOS_PICKFOLDERS } else { FOS_FILEMUSTEXIST };
            let _ = dlg.SetOptions(o | FOS_ALLOWMULTISELECT | kind | FOS_FORCEFILESYSTEM);
        }
        let _ = dlg.SetTitle(&HSTRING::from(title));
        if dlg.Show(owner).is_err() {
            return Vec::new();
        }
        let Ok(items) = dlg.GetResults() else { return Vec::new() };
        let n = items.GetCount().unwrap_or(0);
        let mut out = Vec::new();
        for i in 0..n {
            if let Ok(item) = items.GetItemAt(i) {
                if let Ok(p) = item.GetDisplayName(SIGDN_FILESYSPATH) {
                    out.push(PathBuf::from(pwstr(p)));
                }
            }
        }
        out
    }
}

unsafe fn pwstr(p: PWSTR) -> String {
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

/// Explorer with `path` selected (command line for CreateProcess; the path is quoted).
pub fn reveal_command(path: &std::path::Path) -> String {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    format!("\"{windir}\\explorer.exe\" /select,\"{}\"", path.display())
}

/// Opens Explorer with `path` selected.
pub fn reveal(path: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let _ = std::process::Command::new(format!("{windir}\\explorer.exe"))
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn();
}
