@echo off
rem ===========================================================================
rem  build_xp.bat - Winc Windows XP x86 build (thunk + VC-LTL5 + YY-Thunks)
rem ---------------------------------------------------------------------------
rem  Output: dist\winc-xp.exe
rem          (32-bit, PE subsystem 5.1, Windows GUI subsystem)
rem
rem  How it works:
rem    1) Winc builds for i686-pc-windows-msvc (see rust-toolchain.toml, 1.99.1).
rem    2) thunk turns on VC-LTL5 (XP-compatible CRT) + YY-Thunks (XP
rem       implementations of Vista+ / Win7+ APIs) and rewrites the PE
rem       subsystem version to 5.01 (XP refuses to load anything above 5.1).
rem    3) Winc source and vendored patches avoid DLLs/exports that Windows XP
rem       does not have:
rem         - vendor\windows-core: CoTaskMemAlloc/CoTaskMemFree,
rem           CoCreateFreeThreadedMarshaler and CoIncrementMTAUsage are
rem           resolved at run time (combase.dll is Windows 8+).
rem         - vendor\rfd: its CoTaskMemFree call is resolved from ole32.dll at
rem           run time instead of importing combase.dll. On Windows XP, where
rem           CLSID_FileOpenDialog does not exist, file dialogs fall back to
rem           comdlg32 GetOpenFileNameW/GetSaveFileNameW and shell32
rem           SHBrowseForFolderW (vendor\rfd\src\backend\win_cid\legacy.rs).
rem         - crates\winc-app: SHGetKnownFolderPath -> SHGetFolderPathW,
rem           SHCreateShellItemArrayFromIDLists / SetCurrentProcessExplicit
rem           AppUserModelID / GetNamedPipe*ProcessId resolved at run time,
rem           SHCreateShellItemArrayFromDataObject replaced by CF_HDROP parsing,
rem           PropVariantToBSTR replaced by manual PROPVARIANT parsing,
rem           PIPE_REJECT_REMOTE_CLIENTS no longer hard-required.
rem         - crates\winc-backend: desktop folder via SHGetFolderPathW.
rem         - vendor\winit: MapVirtualKeyExW(MAPVK_VK_TO_VSC_EX) returns 0
rem           on XP (Vista+), which left winit's keyboard layout table empty
rem           and turned Ctrl+S and other Ctrl/Alt shortcuts into Unidentified;
rem           the patch falls back to MAPVK_VK_TO_VSC.
rem       The resulting import table only references DLLs/exports present on
rem       Windows XP SP3 (run tools\pe_inspect.py to inspect it).
rem
rem  Prerequisites:
rem    * thunk.exe on PATH (or in %USERPROFILE%\.cargo\bin); cargo install thunk-cli
rem    * env VC_LTL    pointing at the VC-LTL5 directory
rem    * env YY_THUNKS pointing at the YY-Thunks directory
rem    * Rust 1.99.1 with the i686-pc-windows-msvc target:
rem        rustup toolchain install 1.99.1
rem        rustup target add i686-pc-windows-msvc --toolchain 1.99.1
rem    * an x86 MSVC toolchain (Visual Studio 2022/2026 with C++ x86 tools)
rem
rem  Usage: build_xp.bat          build + collect -> dist\winc-xp.exe
rem         build_xp.bat check    only verify prerequisites
rem ===========================================================================
setlocal
cd /d "%~dp0"

set "MODE=%~1"
if "%MODE%"=="" set "MODE=build"

rem thunk.exe is usually installed into cargo's bin directory.
where thunk.exe >nul 2>&1
if errorlevel 1 if exist "%USERPROFILE%\.cargo\bin\thunk.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

rem ---- prerequisite checks --------------------------------------------------
set "PREFAIL=0"
where thunk.exe >nul 2>&1
if errorlevel 1 (
    echo [ERROR] thunk.exe not found. Install it with: cargo install thunk-cli
    set "PREFAIL=1"
)
if not defined VC_LTL (
    echo [ERROR] env var VC_LTL is not set - point it at the VC-LTL5 directory.
    set "PREFAIL=1"
)
if not defined YY_THUNKS (
    echo [ERROR] env var YY_THUNKS is not set - point it at the YY-Thunks directory.
    set "PREFAIL=1"
)

echo.
echo ========================= Winc - XP x86 ==============================
echo   thunk     :
where thunk.exe 2>nul
echo   VC_LTL    : %VC_LTL%
echo   YY_THUNKS : %YY_THUNKS%
echo ======================================================================

if "%PREFAIL%"=="1" (
    echo [ERROR] prerequisites missing - nothing was built.
    exit /b 1
)
if /i "%MODE%"=="check" goto :done

rem ---- build ----------------------------------------------------------------
echo.
echo === thunk: Winc, XP x86, subsystem windows ===
thunk --os xp --arch x86 --subsystem windows -- --release
if errorlevel 1 (
    echo [ERROR] thunk/cargo failed.
    exit /b 1
)

rem ---- collect artifact ------------------------------------------------------
set "SRC=target\winxp_build\i686-pc-windows-msvc\release\winc.exe"
if not exist "%SRC%" (
    echo [ERROR] built, but "%SRC%" was not found.
    exit /b 1
)
if not exist dist mkdir dist
set "DST=dist\winc-xp.exe"
copy /y "%SRC%" "%DST%" >nul
for %%A in ("%DST%") do (set "DSTABS=%%~fA" & set "DSTSZ=%%~zA")
echo   [OK] %DSTABS%  size=%DSTSZ% bytes

rem ---- optional import self-check --------------------------------------------
set "PY="
py -3 --version >nul 2>&1
if not errorlevel 1 set "PY=py -3"
if not defined PY (
    python --version >nul 2>&1
    if not errorlevel 1 set "PY=python"
)
if not defined PY goto :pe_skip
if not exist "tools\pe_inspect.py" goto :pe_skip

%PY% tools\pe_inspect.py "%DST%" > "dist\winc-xp.imports.txt"
findstr /i /c:"combase.dll" "dist\winc-xp.imports.txt" >nul
if not errorlevel 1 (
    echo [WARN] combase.dll is still imported - check the vendor patches.
)
findstr /i /c:"propsys.dll" "dist\winc-xp.imports.txt" >nul
if not errorlevel 1 (
    echo [WARN] propsys.dll is still imported - check the vendor patches.
)
findstr /i /c:"SHGetKnownFolderPath" /c:"SHCreateShellItemArray" /c:"SetCurrentProcessExplicitAppUserModelID" /c:"GetNamedPipeServerProcessId" /c:"GetNamedPipeClientProcessId" /c:"SHCreateItemFromParsingName" /c:"CoTaskMemAlloc" /c:"CoTaskMemFree" "dist\winc-xp.imports.txt" >nul
if not errorlevel 1 (
    echo [WARN] Vista+/Win7+/Win8+ imports are still present.
)
echo   [i] import report written to dist\winc-xp.imports.txt
goto :done

:pe_skip
echo   [i] import self-check skipped (python or tools\pe_inspect.py not found).

:done
echo.
echo ---------------------------------------------------------------------
echo  XP x86 artifact: dist\winc-xp.exe
echo  Verify on a real Windows XP SP3 machine before shipping.
echo ---------------------------------------------------------------------
exit /b 0
