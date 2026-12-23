//! Windows XP 可用的旧式文件对话框。
//!
//! Windows Vista 起 rfd 使用通用项对话框（`IFileOpenDialog` / `IFileDialog`），但 `CLSID_FileOpenDialog`
//! 在 Windows XP 上不存在，`CoCreateInstance` 会以 `REGDB_E_CLASSNOTREG` 失败。此时退回到 XP 自带的
//! 对话框：
//! - 打开 / 另存为：`comdlg32.dll` 的 `GetOpenFileNameW` / `GetSaveFileNameW`；
//! - 选择文件夹：`shell32.dll` 的 `SHBrowseForFolderW`。

use std::path::PathBuf;

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::{
        Controls::Dialogs::{
            CDN_INITDONE, GetOpenFileNameW, GetSaveFileNameW, OFN_ALLOWMULTISELECT,
            OFN_ENABLEHOOK, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT,
            OFN_PATHMUSTEXIST, OFNOTIFYW, OPENFILENAMEW,
        },
        Controls::NMHDR,
        Shell::{
            BFFM_INITIALIZED, BFFM_SETSELECTIONW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS,
            BROWSEINFOW, ILFree, SHBrowseForFolderW, SHGetPathFromIDListW,
        },
        WindowsAndMessaging::{
            BringWindowToTop, GA_ROOT, GetAncestor, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SendMessageW, SetForegroundWindow, SetWindowPos,
            WM_NOTIFY,
        },
    },
};

use raw_window_handle::RawWindowHandle;

use super::utils::init_com;
use crate::file_dialog::{FileDialog, Filter};

/// 以 NUL 结尾的 UTF-16 字符串。
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 对话框的拥有者窗口句柄；没有或不是 Win32 窗口时为 `None`。
fn parent_hwnd(opt: &FileDialog) -> Option<HWND> {
    match opt.parent? {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
        _ => None,
    }
}

/// 把拥有者窗口设为置顶。拥有者是 winc 创建的不可见隐藏窗口（见 `DialogOwner`），
/// 置顶后它拥有的对话框会始终显示在其他窗口之上。
///
/// Windows XP 上 `GetOpenFileName` / `GetSaveFileName` / `SHBrowseForFolder` 的对话框在
/// 拥有者不是前台窗口时，第二次弹出可能被已有的窗口盖住；置顶拥有者可以避免。
fn pin_owner(owner: Option<HWND>) {
    let Some(owner) = owner else {
        return;
    };
    // SAFETY: `owner` 是本进程当前线程创建的隐藏窗口；`SWP_NOACTIVATE` 不改动焦点。
    unsafe {
        SetWindowPos(
            owner,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// 把文件对话框提到所有窗口之上并设为前台。
///
/// `hdlg` 是 Explorer 风格钩子收到的子对话框句柄，其根窗口是 `#32770` 对话框本身。
fn bring_dialog_front(hdlg: HWND) {
    // SAFETY: `hdlg` 是钩子回调传入的有效窗口句柄；`GetAncestor` 在失败时返回空指针，
    // 此时退回 `hdlg` 本身。置顶后立刻取消置顶，使窗口回到置顶层顶端的普通层。
    unsafe {
        let mut top = GetAncestor(hdlg, GA_ROOT);
        if top.is_null() {
            top = hdlg;
        }
        SetWindowPos(
            top,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        SetWindowPos(
            top,
            HWND_NOTOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        BringWindowToTop(top);
        SetForegroundWindow(top);
    }
}

/// Explorer 风格打开/另存为对话框的钩子：初始化完成后把对话框提到最前并激活。
///
/// 钩子只处理 `CDN_INITDONE`，其余消息一律返回 0 交给系统默认处理。
unsafe extern "system" fn dialog_hook(
    hdlg: HWND,
    message: u32,
    _wparam: WPARAM,
    lparam: LPARAM,
) -> usize {
    if message == WM_NOTIFY && lparam != 0 {
        // SAFETY: `WM_NOTIFY` 的 `lParam` 指向 `OFNOTIFY`（即 `OFNOTIFYW`），只在钩子调用期间有效；
        // 取头部指针再读 `code`，避免对 packed 结构体字段取引用。
        unsafe {
            let notify = lparam as *const OFNOTIFYW;
            let header = std::ptr::addr_of!((*notify).hdr).cast::<NMHDR>();
            if (*header).code == CDN_INITDONE {
                bring_dialog_front(hdlg);
            }
        }
    }
    0
}

/// 构造 `GetOpenFileNameW` 的筛选器字符串：每项 `显示名\0*.ext1;*.ext2\0`，全部以额外的 `\0` 结束。
fn filter_string(filters: &[Filter]) -> Vec<u16> {
    if filters.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for filter in filters {
        out.extend(filter.name.encode_utf16());
        out.push(0);
        let mut first = true;
        for ext in &filter.extensions {
            let ext = ext.trim_start_matches('.');
            if ext.is_empty() {
                continue;
            }
            if !first {
                out.push(b';' as u16);
            }
            first = false;
            out.extend(['*' as u16, '.' as u16]);
            out.extend(ext.encode_utf16());
        }
        out.push(0);
    }
    out.push(0);
    out
}

/// 解析 `GetOpenFileNameW` 写入的路径缓冲区。
///
/// 单选时是一个完整路径；多选时是 `目录\0文件名1\0文件名2\0…\0\0`。
fn parse_paths(buffer: &[u16]) -> Vec<PathBuf> {
    let mut parts: Vec<String> = Vec::new();
    let mut start = 0;
    for (index, &unit) in buffer.iter().enumerate() {
        if unit != 0 {
            continue;
        }
        if index == start {
            break;
        }
        parts.push(String::from_utf16_lossy(&buffer[start..index]));
        start = index + 1;
    }
    match parts.len() {
        0 => Vec::new(),
        1 => vec![PathBuf::from(&parts[0])],
        _ => {
            let dir = PathBuf::from(&parts[0]);
            parts[1..].iter().map(|name| dir.join(name)).collect()
        }
    }
}

/// 打开文件对话框（`multiple` 时允许多选）。
fn show_open(opt: &FileDialog, multiple: bool) -> Option<Vec<PathBuf>> {
    let filter = filter_string(&opt.filters);
    let title = opt.title.as_deref().map(wide);
    let dir = opt
        .starting_directory
        .as_ref()
        .and_then(|path| path.to_str())
        .map(wide);
    let mut buffer = vec![0u16; 32768];
    if let Some(name) = &opt.file_name {
        let units: Vec<u16> = name.encode_utf16().collect();
        if units.len() < buffer.len() {
            buffer[..units.len()].copy_from_slice(&units);
        }
    }
    let mut flags =
        OFN_EXPLORER | OFN_ENABLEHOOK | OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR;
    if multiple {
        flags |= OFN_ALLOWMULTISELECT;
    }
    let hwnd = parent_hwnd(opt);
    pin_owner(hwnd);
    let selected = init_com(|| unsafe {
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = hwnd.unwrap_or(std::ptr::null_mut());
        ofn.lpfnHook = Some(dialog_hook);
        ofn.lpstrFilter = if filter.is_empty() {
            std::ptr::null()
        } else {
            filter.as_ptr()
        };
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = buffer.as_mut_ptr();
        ofn.nMaxFile = buffer.len() as u32;
        ofn.lpstrInitialDir = dir.as_ref().map_or(std::ptr::null(), |value| value.as_ptr());
        ofn.lpstrTitle = title
            .as_ref()
            .map_or(std::ptr::null(), |value| value.as_ptr());
        ofn.Flags = flags;
        GetOpenFileNameW(&mut ofn) != 0
    })
    .unwrap_or(false);
    selected.then(|| parse_paths(&buffer))
}

pub(crate) fn pick_file(opt: &FileDialog) -> Option<PathBuf> {
    show_open(opt, false).and_then(|paths| paths.into_iter().next())
}

pub(crate) fn pick_files(opt: &FileDialog) -> Option<Vec<PathBuf>> {
    show_open(opt, true).filter(|paths| !paths.is_empty())
}

pub(crate) fn save_file(opt: &FileDialog) -> Option<PathBuf> {
    let filter = filter_string(&opt.filters);
    let title = opt.title.as_deref().map(wide);
    let dir = opt
        .starting_directory
        .as_ref()
        .and_then(|path| path.to_str())
        .map(wide);
    // 未输入扩展名时补上第一个筛选器的首个扩展名。
    let default_ext = opt
        .filters
        .first()
        .and_then(|filter| filter.extensions.first())
        .map(|ext| ext.trim_start_matches('.'))
        .filter(|ext| !ext.is_empty())
        .map(wide);
    let mut buffer = vec![0u16; 32768];
    if let Some(name) = &opt.file_name {
        let units: Vec<u16> = name.encode_utf16().collect();
        if units.len() < buffer.len() {
            buffer[..units.len()].copy_from_slice(&units);
        }
    }
    let flags = OFN_EXPLORER | OFN_ENABLEHOOK | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    let hwnd = parent_hwnd(opt);
    pin_owner(hwnd);
    let saved = init_com(|| unsafe {
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = hwnd.unwrap_or(std::ptr::null_mut());
        ofn.lpfnHook = Some(dialog_hook);
        ofn.lpstrFilter = if filter.is_empty() {
            std::ptr::null()
        } else {
            filter.as_ptr()
        };
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = buffer.as_mut_ptr();
        ofn.nMaxFile = buffer.len() as u32;
        ofn.lpstrInitialDir = dir.as_ref().map_or(std::ptr::null(), |value| value.as_ptr());
        ofn.lpstrTitle = title
            .as_ref()
            .map_or(std::ptr::null(), |value| value.as_ptr());
        ofn.lpstrDefExt = default_ext
            .as_ref()
            .map_or(std::ptr::null(), |value| value.as_ptr());
        ofn.Flags = flags;
        GetSaveFileNameW(&mut ofn) != 0
    })
    .unwrap_or(false);
    saved
        .then(|| parse_paths(&buffer).into_iter().next())
        .flatten()
}

/// `SHBrowseForFolderW` 的回调：对话框创建完毕时选中起始目录（`lpData` 为宽字符串指针）。
unsafe extern "system" fn select_initial_folder(
    hwnd: HWND,
    message: u32,
    _lparam: LPARAM,
    data: LPARAM,
) -> i32 {
    if message == BFFM_INITIALIZED && data != 0 {
        // SAFETY: `hwnd` 是系统传入的浏览对话框窗口；`data` 在 `SHBrowseForFolderW` 返回前一直有效。
        unsafe {
            SendMessageW(hwnd, BFFM_SETSELECTIONW, 1, data);
        }
    }
    0
}

pub(crate) fn pick_folder(opt: &FileDialog) -> Option<PathBuf> {
    let title = opt
        .title
        .as_deref()
        .map(wide)
        .unwrap_or_else(|| wide("Select Folder"));
    let initial = opt
        .starting_directory
        .as_ref()
        .and_then(|path| path.to_str())
        .map(wide);
    let hwnd = parent_hwnd(opt);
    pin_owner(hwnd);
    let mut display = [0u16; 260];
    let selected = init_com(|| unsafe {
        let info = BROWSEINFOW {
            hwndOwner: hwnd.unwrap_or(std::ptr::null_mut()),
            pidlRoot: std::ptr::null_mut(),
            pszDisplayName: display.as_mut_ptr(),
            lpszTitle: title.as_ptr(),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
            lpfn: Some(select_initial_folder),
            lParam: initial
                .as_ref()
                .map_or(0, |value| value.as_ptr() as isize as LPARAM),
            iImage: 0,
        };
        let pidl = SHBrowseForFolderW(&info);
        if pidl.is_null() {
            return None;
        }
        let mut path = [0u16; 260];
        let ok = SHGetPathFromIDListW(pidl, path.as_mut_ptr()) != 0;
        ILFree(pidl);
        if !ok {
            return None;
        }
        let len = path.iter().position(|&unit| unit == 0).unwrap_or(path.len());
        if len == 0 {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(&path[..len])))
    });
    selected.ok().flatten()
}
