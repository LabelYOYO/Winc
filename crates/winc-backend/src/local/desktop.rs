//! Windows 桌面显示的目录：当前用户的桌面和公共桌面。
//!
//! 桌面上图标的位置按目录项记录。改名替换会删除原有的目录项，新文件的图标被放到第一个空位，
//! 因此 [`fs::save`](crate::fs::save) 保存这两个目录中的已有文件时改为原地写入。

use std::path::Path;

/// 是否为桌面显示的目录（当前用户的桌面或公共桌面）；其他平台上总是 `false`。
///
/// 每次调用时向系统查询目录的位置，桌面被移动或重定向后无需重启；查询不检查目录是否存在。
pub(crate) fn is_desktop(dir: &Path) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::{
            CSIDL_COMMON_DESKTOPDIRECTORY, CSIDL_DESKTOPDIRECTORY,
        };
        [CSIDL_DESKTOPDIRECTORY, CSIDL_COMMON_DESKTOPDIRECTORY]
            .iter()
            .filter_map(|&csidl| known_folder(csidl))
            .any(|desktop| same_dir(&desktop, dir))
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        false
    }
}

/// 返回系统已知目录 `csidl`（`CSIDL_*`）的路径；查询失败时返回 `None`。
///
/// XP patch：`SHGetKnownFolderPath` 需要 Windows Vista 及以上（XP 上的替身会间接引用
/// combase.dll），改用 Windows XP 起就有的 `SHGetFolderPathW`。
#[cfg(windows)]
// 本函数调用 `SHGetFolderPathW` 并读取它写入的 UTF-16 缓冲区，因此只在此处放开 `unsafe_code`。
#[allow(unsafe_code)]
fn known_folder(csidl: u32) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Shell::{CSIDL_FLAG_DONT_VERIFY, SHGetFolderPathW};

    let mut buffer = [0u16; 260];
    // SAFETY: `buffer` 是可写的 260 个 UTF-16 码元（`MAX_PATH`）；令牌为空表示当前用户。
    let result = unsafe {
        SHGetFolderPathW(
            std::ptr::null_mut(),
            csidl as i32,
            std::ptr::null_mut(),
            CSIDL_FLAG_DONT_VERIFY,
            buffer.as_mut_ptr(),
        )
    };
    (result >= 0).then(|| {
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        std::path::PathBuf::from(std::ffi::OsString::from_wide(&buffer[..len]))
    })
}

/// 两个目录路径是否相同：逐段比较，不区分大小写，忽略末尾的分隔符和 `.`。
///
/// 只比较字面、不访问磁盘：经链接或短文件名指向桌面的路径不视为相同。
#[cfg(windows)]
fn same_dir(a: &Path, b: &Path) -> bool {
    use std::path::Component;
    let parts = |path: &Path| {
        (path.components())
            .filter(|c| !matches!(c, Component::CurDir))
            .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
            .collect::<Vec<_>>()
    };
    parts(a) == parts(b)
}
