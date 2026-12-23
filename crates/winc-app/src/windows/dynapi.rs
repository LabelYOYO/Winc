//! 运行时解析较新 Windows 才有的 DLL 导出。
//!
//! XP patch：这些导出若直接写进导入表，Windows XP 的加载器在启动时就会因找不到 DLL
//! 或入口点而拒绝运行。改成运行时用 `GetProcAddress` 查询：新系统上行为不变，
//! 老系统上查不到时由调用方走降级路径。

// 直接调用 Win32；每个 `unsafe` 块都有 `// SAFETY:` 说明。
#![allow(unsafe_code)]

/// 在 `module` 中查找导出函数 `name`；两者都是以 NUL 结尾的 ANSI 字节串。
///
/// 模块尚未加载时先加载；找不到模块或导出时返回 `None`。不卸载模块：系统 DLL 会一直
/// 映射到进程结束。
pub(crate) unsafe fn proc(
    module: &[u8],
    name: &[u8],
) -> Option<unsafe extern "system" fn() -> isize> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress, LoadLibraryExA};

    // SAFETY: `module` 与 `name` 都以 NUL 结尾且在调用期间有效；`LoadLibraryExA` 只读入模块。
    unsafe {
        let mut hmodule = GetModuleHandleA(module.as_ptr());
        if hmodule.is_null() {
            hmodule = LoadLibraryExA(module.as_ptr(), std::ptr::null_mut(), 0);
        }
        if hmodule.is_null() {
            return None;
        }
        GetProcAddress(hmodule, name.as_ptr())
    }
}

/// 释放系统分配的 COM 任务内存。
///
/// XP patch：`CoTaskMemFree` 在 Windows 8 起也可从 `combase.dll` 获得，直接引用会被链接到
/// combase.dll；这里固定运行时解析 `ole32.dll` 的导出（Windows XP 起就有）。
pub(crate) unsafe fn co_task_mem_free(ptr: *const core::ffi::c_void) {
    // SAFETY: `ptr` 必须是 `CoTaskMemAlloc` / 系统分配且尚未释放的内存或空指针，只释放一次。
    unsafe {
        let Some(proc) = proc(b"ole32.dll\0", b"CoTaskMemFree\0") else {
            return;
        };
        let f: unsafe extern "system" fn(*const core::ffi::c_void) = core::mem::transmute(proc);
        f(ptr);
    }
}
