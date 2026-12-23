mod com;
pub mod dialog_ffi;
mod dialog_future;

use dialog_ffi::{IDialog, Result};
use dialog_future::{multiple_return_future, single_return_future};

use crate::backend::DialogFutureType;
use crate::FileDialog;
use crate::FileHandle;

use std::path::PathBuf;
use std::sync::OnceLock;

use super::legacy;
use super::utils::init_com;

/// 当前系统是否提供通用项对话框（`CLSID_FileOpenDialog`，Windows Vista 起）。
///
/// Windows XP 没有这个 COM 类，`CoCreateInstance` 返回 `REGDB_E_CLASSNOTREG`；此时退回到
/// [`legacy`] 中的旧式对话框（`GetOpenFileNameW` / `GetSaveFileNameW` / `SHBrowseForFolderW`）。
fn common_item_dialog_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| init_com(probe_common_item_dialog).unwrap_or(false))
}

/// 尝试创建一次打开对话框并立即释放，确认通用项对话框可用。
fn probe_common_item_dialog() -> bool {
    const IID_IUNKNOWN: windows_sys::core::GUID =
        windows_sys::core::GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
    unsafe {
        let mut dialog: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr = windows_sys::Win32::System::Com::CoCreateInstance(
            &windows_sys::Win32::UI::Shell::FileOpenDialog,
            std::ptr::null_mut(),
            windows_sys::Win32::System::Com::CLSCTX_INPROC_SERVER,
            &IID_IUNKNOWN,
            &mut dialog,
        );
        if hr < 0 || dialog.is_null() {
            return false;
        }
        // SAFETY: `dialog` 是 COM 对象指针，vtable 第 3 项是 `IUnknown::Release`。
        let vtable = *(dialog as *const *const *const std::ffi::c_void);
        let release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32 =
            std::mem::transmute(*vtable.add(2));
        release(dialog);
        true
    }
}

//
// File Picker
//

use crate::backend::FilePickerDialogImpl;
impl FilePickerDialogImpl for FileDialog {
    fn pick_file(self) -> Option<PathBuf> {
        if !common_item_dialog_available() {
            return legacy::pick_file(&self);
        }
        fn run(opt: FileDialog) -> Result<PathBuf> {
            init_com(|| {
                let dialog = IDialog::build_pick_file(&opt)?;
                dialog.show()?;
                dialog.get_result()
            })?
        }
        run(self).ok()
    }

    fn pick_files(self) -> Option<Vec<PathBuf>> {
        if !common_item_dialog_available() {
            return legacy::pick_files(&self);
        }
        fn run(opt: FileDialog) -> Result<Vec<PathBuf>> {
            init_com(|| {
                let dialog = IDialog::build_pick_files(&opt)?;
                dialog.show()?;
                dialog.get_results()
            })?
        }
        run(self).ok()
    }
}

use crate::backend::AsyncFilePickerDialogImpl;
impl AsyncFilePickerDialogImpl for FileDialog {
    fn pick_file_async(self) -> DialogFutureType<Option<FileHandle>> {
        let ret = single_return_future(move || IDialog::build_pick_file(&self));
        Box::pin(ret)
    }

    fn pick_files_async(self) -> DialogFutureType<Option<Vec<FileHandle>>> {
        let ret = multiple_return_future(move || IDialog::build_pick_files(&self));
        Box::pin(ret)
    }
}

//
// Folder Picker
//

use crate::backend::FolderPickerDialogImpl;
impl FolderPickerDialogImpl for FileDialog {
    fn pick_folder(self) -> Option<PathBuf> {
        if !common_item_dialog_available() {
            return legacy::pick_folder(&self);
        }
        fn run(opt: FileDialog) -> Result<PathBuf> {
            init_com(|| {
                let dialog = IDialog::build_pick_folder(&opt)?;
                dialog.show()?;
                dialog.get_result()
            })?
        }

        run(self).ok()
    }

    fn pick_folders(self) -> Option<Vec<PathBuf>> {
        if !common_item_dialog_available() {
            return legacy::pick_folder(&self).map(|path| vec![path]);
        }
        fn run(opt: FileDialog) -> Result<Vec<PathBuf>> {
            init_com(|| {
                let dialog = IDialog::build_pick_folders(&opt)?;
                dialog.show()?;
                dialog.get_results()
            })?
        }
        run(self).ok()
    }
}

use crate::backend::AsyncFolderPickerDialogImpl;
impl AsyncFolderPickerDialogImpl for FileDialog {
    fn pick_folder_async(self) -> DialogFutureType<Option<FileHandle>> {
        let ret = single_return_future(move || IDialog::build_pick_folder(&self));
        Box::pin(ret)
    }

    fn pick_folders_async(self) -> DialogFutureType<Option<Vec<FileHandle>>> {
        let ret = multiple_return_future(move || IDialog::build_pick_folders(&self));
        Box::pin(ret)
    }
}

//
// File Save
//

use crate::backend::FileSaveDialogImpl;
impl FileSaveDialogImpl for FileDialog {
    fn save_file(self) -> Option<PathBuf> {
        if !common_item_dialog_available() {
            return legacy::save_file(&self);
        }
        fn run(opt: FileDialog) -> Result<PathBuf> {
            init_com(|| {
                let dialog = IDialog::build_save_file(&opt)?;
                dialog.show()?;
                dialog.get_result()
            })?
        }

        run(self).ok()
    }
}

use crate::backend::AsyncFileSaveDialogImpl;
impl AsyncFileSaveDialogImpl for FileDialog {
    fn save_file_async(self) -> DialogFutureType<Option<FileHandle>> {
        let ret = single_return_future(move || IDialog::build_save_file(&self));
        Box::pin(ret)
    }
}
