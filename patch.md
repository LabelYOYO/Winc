# Winc Windows XP 兼容补丁说明

本文记录让 Winc（基线提交 `b80a1c599`，`dev` 分支，2026-12-23）在 Windows XP SP3（x86）上正常启动与使用所需的全部修改。补丁最初按 `3d56b3a7` 实测通过，随后变基到 `b80a1c599`，并复核编译与导入表。
最终产物：`dist\winc-xp.exe`（32 位、PE `os version 5.1`、`windows-gui` 子系统 5.1、large address aware、无 dynamicbase；24,327,168 字节，357 个导入函数）。

已在 XP 实机验证：程序启动、新建/编辑/保存文件、打开文件/文件夹/保存项目对话框、设置窗口及导入 VSCode 配置对话框（含取消后再次弹出）、Ctrl+S 保存快捷键、exe 图标。
其余功能（拖拽、托盘/任务栏跳转列表、终端、LSP/Git 等）仅做了导入表层面的静态检查，未逐一在 XP 实机验证。

---

## 1. 修改文件总览

| 路径 | 类型 | 作用 |
|---|---|---|
| `build_xp.bat` | 新增 | XP x86 构建脚本：thunk + VC-LTL5 + YY-Thunks，生成 `dist\winc-xp.exe` 并做导入表自检 |
| `tools\pe_inspect.py` | 新增 | 解析 PE 头与导入表的脚本（供构建脚本自检、人工核对） |
| `Cargo.toml` | 修改 | `[patch.crates-io]` 指向 `vendor\windows-core`、`vendor\rfd`、`vendor\winit` |
| `Cargo.lock` | 修改 | 上述 path 补丁对应的锁文件变更 |
| `crates\winc-app\Cargo.toml` | 修改 | windows crate 增加 `Win32_Graphics_Gdi`（`ReleaseStgMedium`/`STGMEDIUM` 需要） |
| `crates\winc-app\assets\winc.ico` | 修改 | 16/32/48 帧由 PNG 改为 32bpp BMP/DIB，256 帧保留 PNG |
| `crates\winc-app\src\app\lifecycle\window_icon.rs` | 修改 | 仅更新图标格式注释 |
| `crates\winc-app\src\windows\dynapi.rs` | 新增 | 运行时解析较新 Windows 才有的 DLL 导出 |
| `crates\winc-app\src\windows.rs` | 修改 | 引用 `dynapi`；`SetCurrentProcessExplicitAppUserModelID` 改运行时解析 |
| `crates\winc-app\src\windows\drag.rs` | 修改 | `SHCreateShellItemArrayFromIDLists` 改运行时解析；`CoTaskMemFree` 改运行时解析 |
| `crates\winc-app\src\windows\file_drop.rs` | 修改 | 文件拖放的路径读取由 `SHCreateShellItemArrayFromDataObject` 改为解析 `CF_HDROP` |
| `crates\winc-app\src\windows\shortcut_icon.rs` | 修改 | `SHGetKnownFolderPath`→`SHGetFolderPathW`；手动解析 `PROPVARIANT` 代替 `PropVariantToBSTR` |
| `crates\winc-app\src\instance.rs` | 修改 | `GetNamedPipe*ProcessId` 改运行时解析；`PROCESS_QUERY_LIMITED_INFORMATION` 失败回退；`PIPE_REJECT_REMOTE_CLIENTS` 失败重试 |
| `crates\winc-backend\src\local\desktop.rs` | 修改 | 桌面目录判断改用 `SHGetFolderPathW`（CSIDL） |
| `vendor\windows-core\` | 新增（0.62.2 副本） | 运行时解析 `CoTaskMemAlloc/Free`、`CoCreateFreeThreadedMarshaler`、`CoIncrementMTAUsage`，不导入 `combase.dll` |
| `vendor\rfd\` | 新增（0.15.4 副本） | `CoTaskMemFree` 运行时解析；XP 上回退到旧式文件对话框；对话框置顶/激活修复 |
| `vendor\winit\` | 新增（0.30.13 副本） | `MapVirtualKeyExW` 扩展映射失败时回退 `MAPVK_VK_TO_VSC`，修复 XP 上 Ctrl/Alt 字符快捷键 |

---

## 2. 构建方式

### 2.1 依赖

- Rust `1.99.1`（`rust-toolchain.toml` 已指定）+ `i686-pc-windows-msvc` target：
  ```bat
  rustup toolchain install 1.99.1
  rustup target add i686-pc-windows-msvc --toolchain 1.99.1
  ```
- x86 MSVC 工具链（VS 2022/2026 的 C++ x86 工具）
- `thunk-cli`（`thunk.exe`，默认在 `%USERPROFILE%\.cargo\bin`）
- VC-LTL5：环境变量 `VC_LTL` 指向其目录（如 `C:\Workbench\sdk\xp_tools\VC-LTL`）
- YY-Thunks：环境变量 `YY_THUNKS` 指向其目录（如 `C:\Workbench\sdk\xp_tools\YY-Thunks`）
- Python 3（可选，生成 `dist\winc-xp.imports.txt` 导入表自检报告）

### 2.2 命令

```bat
set VC_LTL=C:\Workbench\sdk\xp_tools\VC-LTL
set YY_THUNKS=C:\Workbench\sdk\xp_tools\YY-Thunks
build_xp.bat           rem 构建并输出 dist\winc-xp.exe
build_xp.bat check     rem 只检查前置条件
```

脚本内部执行：

```bat
thunk --os xp --arch x86 --subsystem windows -- --release
```

thunk 会注入 VC-LTL5 的库目录、`/SUBSYSTEM:WINDOWS,5.01`、`/ENTRY:mainCRTStartup` 和 `YY_Thunks_for_WinXP.obj`，并用 `--target-dir target\winxp_build` 隔离普通构建。

> 注意：Windows 上 `git bash` 里调用 `cargo/rustc` 可能异常，建议在 `cmd` 或 PowerShell 中执行；bash 中调用 `cmd.exe /c build_xp.bat` 时环境变量路径写法需保持 `C:/...` 与 PowerShell 一致，否则会因 `RUSTFLAGS` 字符串不同触发全量重编。

---

## 3. `vendor\windows-core`（0.62.2）

原版 `windows-core` 直接链接 `combase.dll` 的以下导出，而 `combase.dll` 从 Windows 8 才存在，XP 加载 exe 时会失败。补丁改为运行时从 `ole32.dll` 解析，并保留旧行为：

| 文件 | 修改 |
|---|---|
| `src\imp\bindings.rs` | `CoTaskMemAlloc`、`CoTaskMemFree` 改为运行时解析 `ole32.dll` 的导出；`CoIncrementMTAUsage` 改为运行时尝试加载 `combase.dll`，找不到或解析失败时直接返回 `S_OK`（0）；不再声明 combase 的 `link!` 导入 |
| `src\imp\marshaler.rs` | `CoCreateFreeThreadedMarshaler` 改为运行时解析 `ole32.dll`，失败返回 `E_FAIL` |

---

## 4. `vendor\rfd`（0.15.4）

### 4.1 `CoTaskMemFree` 链接名冲突

`src\backend\win_cid\file_dialog\com.rs`：`windows-sys` 0.59 的 raw-dylib `CoTaskMemFree` 声明与 `windows` 0.62 的 `combase.dll` 声明重名，被链接到 `combase.dll!CoTaskMemFree`。改为运行时从 `ole32.dll` 解析后调用。

### 4.2 XP 文件对话框回退

Windows XP 没有 `CLSID_FileOpenDialog`（通用项对话框是 Vista+），原实现会直接返回取消/失败。

- `src\backend\win_cid\file_dialog.rs`
  - 新增 `common_item_dialog_available()`：用 `CoCreateInstance(CLSID_FileOpenDialog, IID_IUnknown)` 探测一次并用 `OnceLock` 缓存；探测成功后立即 `Release`。
  - `pick_file`/`pick_files`/`pick_folder`/`pick_folders`/`save_file` 在不可用时改走 `legacy` 模块；可用时保持原实现不变。
- `src\backend\win_cid\legacy.rs`（新增）
  - 打开文件/多选：`comdlg32!GetOpenFileNameW`（支持标题、初始目录、预填文件名、筛选器、`OFN_ALLOWMULTISELECT` 多选路径解析、`OFN_NOCHANGEDIR`）。
  - 另存为：`comdlg32!GetSaveFileNameW`（`OFN_OVERWRITEPROMPT`、`OFN_PATHMUSTEXIST`、默认扩展名取首个筛选器扩展名）。
  - 选择文件夹：`shell32!SHBrowseForFolderW`（`BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE`，`BFFM_INITIALIZED` 时用 `BFFM_SETSELECTIONW` 定位到初始目录，返回路径后 `ILFree` 释放 PIDL）。
  - `pin_owner()`：在弹出旧式对话框前，把 Winc 传入的隐藏拥有者窗口（`DialogOwner`）设为 `HWND_TOPMOST`，避免对话框被其他窗口盖住。
  - `dialog_hook()` + `OFN_ENABLEHOOK`：在 `WM_NOTIFY / CDN_INITDONE` 时对对话框根窗口（`GetAncestor(GA_ROOT)`）执行 `HWND_TOPMOST → HWND_NOTOPMOST`、`BringWindowToTop`、`SetForegroundWindow`，修复 XP 上第二次弹框（例如设置窗口里取消一次后再次导入配置）被藏在窗口后面的问题。
- `Cargo.toml`：`windows-sys` 0.59 features 增加 `Win32_UI_Controls_Dialogs`。

---

## 5. `vendor\winit`（0.30.13）

**问题**：XP 上所有 Ctrl/Alt 组合的字母快捷键（Ctrl+S、Ctrl+C/V/X/Z/F 等）失效。

**原因**：winit 在 `keyboard_layout.rs` 的 `prepare_layout()` 中用 `MapVirtualKeyExW(vk, MAPVK_VK_TO_VSC_EX)` 生成扫描码来构建键盘布局表；`MAPVK_VK_TO_VSC_EX` 是 Vista 起才支持的标志，XP 上返回 0，导致布局表为空。平时打字靠 `WM_CHAR` 文本不受影响，但按住 Ctrl/Alt 时 `logical_key` 只能查布局表，得到 `Unidentified(Windows(vk))`，Winc 无法匹配任何快捷键。

**修改**：
- `src\platform_impl\windows\keyboard_layout.rs`：新增 `vk_to_scancode(vk, hkl)`，先试 `MAPVK_VK_TO_VSC_EX`，返回 0 时回退 `MAPVK_VK_TO_VSC`；替换 `prepare_layout` 中的 3 处调用。
- `src\platform_impl\windows\keyboard.rs`：新增同名辅助函数，替换合成按键和 `from_message` 中的 2 处调用。

---

## 6. `crates\winc-app` 源码

### 6.1 运行时解析动态 API（`windows\dynapi.rs`）

`proc(module, name)`：先 `GetModuleHandleA`，未加载则 `LoadLibraryExA`，再 `GetProcAddress`；另提供 `co_task_mem_free(ptr)`（固定解析 `ole32.dll!CoTaskMemFree`）。
用途：避免把 Vista+/Win7+/Win8+ 导出写进导入表，让 XP 在加载阶段不因找不到入口点而失败；新系统上功能不变。

### 6.2 各文件

| 文件 | 修改 |
|---|---|
| `windows.rs` | 声明 `dynapi` 模块；`set_app_user_model_id()` 改为运行时查找 `shell32!SetCurrentProcessExplicitAppUserModelID`，查不到直接返回 |
| `windows\drag.rs` | `SHCreateShellItemArrayFromIDLists` 改为运行时解析，失败返回 `E_NOTIMPL`；释放 PIDL 改用 `dynapi::co_task_mem_free`；`CoTaskMemFree` 不再直接引用 |
| `windows\file_drop.rs` | `files_of()` 改为读取 `CF_HDROP`（`IDataObject::GetData`＋`DragQueryFileW`＋`ReleaseStgMedium`），去掉 `SHCreateShellItemArrayFromDataObject` 和 `CoTaskMemFree` |
| `windows\shortcut_icon.rs` | 已知文件夹从 `SHGetKnownFolderPath` 改为 `SHGetFolderPathW`（`CSIDL_PROGRAMS`/`CSIDL_DESKTOPDIRECTORY`/`CSIDL_APPDATA`）；新增 `propvariant_text()` 手动读取 `VT_BSTR`/`VT_LPWSTR` 代替 `PropVariantToBSTR`（XP 无 `propsys.dll!PropVariantToBSTR`） |
| `instance.rs` | `same_user()` 中 `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` 失败时回退 `PROCESS_QUERY_INFORMATION`；`peer()` 改用运行时解析 `kernel32!GetNamedPipeServerProcessId`/`GetNamedPipeClientProcessId`；`CreateNamedPipeW` 先带 `PIPE_REJECT_REMOTE_CLIENTS`，失败则去掉该标志重试 |
| `assets\winc.ico` | 16/32/48 帧从 PNG 重编码为 32bpp DIB（`BITMAPINFOHEADER` + BGRA 像素 + AND 掩码），256 帧保留 PNG；XP 图标加载器不识别 PNG 压缩帧，否则会显示默认 exe 图标 |
| `app\lifecycle\window_icon.rs` | 注释更新为“16/32/48 为 BMP 帧，256 为 PNG” |
| `Cargo.toml` | windows features 增加 `Win32_Graphics_Gdi`（`ReleaseStgMedium`、`STGMEDIUM.u.hGlobal` 需要） |

---

## 7. `crates\winc-backend`

`src\local\desktop.rs`：`is_desktop()` 判断桌面目录改用 `SHGetFolderPathW` 的 `CSIDL_DESKTOPDIRECTORY` / `CSIDL_COMMON_DESKTOPDIRECTORY`，去掉 `SHGetKnownFolderPath` 和 `CoTaskMemFree`（`SHGetKnownFolderPath` 的 YY-Thunks 替身在 XP 上会间接引入 `combase.dll` 引用）。

---

## 8. 最终导入表（`dist\winc-xp.imports.txt`）

- 机器类型 `0x014c (x86)`，`os version 5.1`，`subsystem 2 (windows-gui) version 5.1`，`large_address_aware`，无 `dynamicbase`，NX。
- DLL：`kernel32/user32/gdi32/ole32/oleaut32/ntdll/userenv/shell32/shlwapi/comctl32/advapi32/ws2_32/imm32/comdlg32/uxtheme/msvcrt`（均为 XP SP3 自带）。
- XP 没有的模块/导出已全部清除：`combase.dll`、`propsys.dll`、`CoTaskMemAlloc/Free`、`SHGetKnownFolderPath`、`SHCreateShellItemArray*`、`SHCreateItemFromParsingName`、`SetCurrentProcessExplicitAppUserModelID`、`GetNamedPipeServer/ClientProcessId` 等。
- 剩余需留意的导入 `kernel32!GetVolumePathNamesForVolumeNameW`、`shell32!SHDoDragDrop` 经查为 XP 已有导出（微软文档标注最低支持 Windows XP）。
- 新增的旧式对话框导入：`comdlg32.dll`（`GetOpenFileNameW`、`GetSaveFileNameW`）、`shell32.dll`（`SHBrowseForFolderW`、`SHGetPathFromIDListW`），XP 均自带。
- `Dwm` 相关接口未直接导入；Vista+ 系统调用由 YY-Thunks/运行时解析/降级路径处理。

---

## 9. 已知边界与说明

- **文件对话框外观**：XP 上是经典风格的打开/另存为/浏览文件夹对话框（非 Vista 的通用项对话框），布局与 Win11 不同属正常。
- **图标**：`winc.ico` 256 帧仍为 PNG，供 Win11 使用；XP 使用 16/32/48 的 DIB 帧。若 XP 资源管理器缓存了旧图标，把 exe 复制到新目录/改名后查看。
- **键盘**：XP 上 `keyboard_layout` 依赖 `MAPVK_VK_TO_VSC` 的扫描码（不含扩展标志），单个字符键/组合键正常；极端键盘布局下可能与新系统有细微差异。
- **未实机覆盖**：拖拽文件进出、命名管道单实例转交（多进程）、托盘/跳转列表、终端子进程、LSP/Git、远程/WSL、PDF/LaTeX 预览等依赖外部程序或较新系统 API 的功能未在 XP 上逐一验证。
- 诊断阶段曾临时加入的 `%TEMP%\winc-dialog.log` 日志代码已全部移除，最终 `dist\winc-xp.exe` 为干净构建。
- `vendor\` 下的三个 crate 副本只保留构建所需内容（`Cargo.toml`、`build.rs`、`src\`、`LICENSE`/`README` 等），已删除 registry 包附带的 `examples\`、`tests\`、`docs\`、`.github\`、`Cargo.lock`、`Cargo.toml.orig`、`CHANGELOG.md` 等文件以控制仓库体积；`.gitignore` 已忽略 `/dist/` 与 `/target/`。
