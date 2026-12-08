@echo off
setlocal EnableExtensions
chcp 65001 >nul

title Equinox 0.1.0 Review Build and Launch
set "DOWNLOADS=%USERPROFILE%\Downloads"
set "SCRIPT_DIR=%~dp0"
set "LOG=%DOWNLOADS%\equinox-build.log"
set "PROJECT="
set "VSROOT="
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
set "VSDEVCMD="
set "VSROOT_FILE=%TEMP%\equinox-vsroot-%RANDOM%.txt"

if not exist "%DOWNLOADS%" set "LOG=%TEMP%\equinox-build.log"
>"%LOG%" echo Equinox build log - %DATE% %TIME%

cls
echo ============================================================
echo                 EQUINOX 0.1.0 REVIEW BUILD AND LAUNCH
echo ============================================================
echo.
echo This window will remain open. Log: %LOG%
echo.

rem Locate the project folder.
if exist "%SCRIPT_DIR%Cargo.toml" set "PROJECT=%SCRIPT_DIR%"
if not defined PROJECT if exist "%SCRIPT_DIR%Equinox\Cargo.toml" set "PROJECT=%SCRIPT_DIR%Equinox"
if not defined PROJECT if exist "%DOWNLOADS%\Equinox\Cargo.toml" set "PROJECT=%DOWNLOADS%\Equinox"
if not defined PROJECT if exist "%DOWNLOADS%\equinox\Cargo.toml" set "PROJECT=%DOWNLOADS%\equinox"

if not defined PROJECT goto :ask_project

goto :project_found

:ask_project
echo [ERROR] Could not find the Equinox project automatically.
echo Please paste the folder that contains Cargo.toml.
set /p "PROJECT=Project folder: "
if not defined PROJECT goto :error
if not exist "%PROJECT%\Cargo.toml" goto :bad_project

:project_found
for %%I in ("%PROJECT%") do set "PROJECT=%%~fI"
echo [INFO] Project: %PROJECT%
echo [INFO] Project: %PROJECT%>>"%LOG%"
if not exist "%PROJECT%\src\main.rs" goto :bad_source

rem Ensure rustup shims are available.
if exist "%USERPROFILE%\.cargo\bin\rustc.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

echo.
echo [1/4] Checking Rust and Cargo...
where rustc
if errorlevel 1 goto :rust_missing
where cargo
if errorlevel 1 goto :cargo_missing
rustc --version
cargo --version
rustup show active-toolchain 2>nul
rustc --version>>"%LOG%" 2>&1
cargo --version>>"%LOG%" 2>&1

echo.
echo [2/4] Locating Visual Studio C++ Build Tools...
if not exist "%VSWHERE%" goto :vswhere_missing

rem IMPORTANT: do not use FOR /F with vswhere in backticks. The vswhere path
rem includes "Program Files (x86)", whose parentheses can confuse CMD parsing.
rem Redirect vswhere output to a temp file and read it with SET /P instead.
"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath > "%VSROOT_FILE%" 2>>"%LOG%"
if errorlevel 1 goto :msvc_not_found
set /p "VSROOT="<"%VSROOT_FILE%"
if exist "%VSROOT_FILE%" del "%VSROOT_FILE%" >nul 2>&1
if not defined VSROOT goto :msvc_not_found
set "VSDEVCMD=%VSROOT%\Common7\Tools\VsDevCmd.bat"
if not exist "%VSDEVCMD%" goto :vsdevcmd_missing

echo [INFO] Visual Studio: %VSROOT%
echo [INFO] Visual Studio: %VSROOT%>>"%LOG%"
call "%VSDEVCMD%" -arch=x64 -host_arch=x64
if errorlevel 1 goto :vsdevcmd_failed

where cl.exe
if errorlevel 1 goto :cl_missing
where link.exe
if errorlevel 1 goto :link_missing

cd /d "%PROJECT%"
if errorlevel 1 goto :cd_failed

echo.
echo [3/4] Running cargo check... (full output goes to log)
echo.>>"%LOG%"
echo ===== cargo check =====>>"%LOG%"
cargo check --all-targets >>"%LOG%" 2>&1
set "RESULT=%ERRORLEVEL%"
if not "%RESULT%"=="0" goto :check_failed
echo [OK] cargo check passed.

echo.
echo [4/4] Building release executable... (full output goes to log)
echo.>>"%LOG%"
echo ===== cargo build --release =====>>"%LOG%"
cargo build --release --bins >>"%LOG%" 2>&1
set "RESULT=%ERRORLEVEL%"
if not "%RESULT%"=="0" goto :build_failed

if not exist "%PROJECT%\target\release\equinox.exe" goto :exe_missing
if not exist "%PROJECT%\target\release\equinox-mcp.exe" goto :mcp_missing

echo.
echo ============================================================
echo [SUCCESS] Equinox 0.1.0 built successfully!
echo Executable: %PROJECT%\target\release\equinox.exe
echo MCP server: %PROJECT%\target\release\equinox-mcp.exe
echo Log: %LOG%
echo ============================================================
start "Equinox" "%PROJECT%\target\release\equinox.exe"
goto :finish

:bad_project
echo [ERROR] That folder does not contain Cargo.toml: %PROJECT%
goto :error
:bad_source
echo [ERROR] src\main.rs was not found in: %PROJECT%
goto :error
:rust_missing
echo [ERROR] rustc not found. Install Rust or reopen the terminal.
goto :error
:cargo_missing
echo [ERROR] cargo not found. Install Rust or reopen the terminal.
goto :error
:vswhere_missing
echo [ERROR] vswhere.exe not found: %VSWHERE%
echo Install/modify Visual Studio Build Tools and select Desktop development with C++.
goto :error
:msvc_not_found
echo [ERROR] vswhere could not find the MSVC x64/x86 C++ tools.
echo In Visual Studio Installer, select Desktop development with C++ and MSVC x64/x86 Build Tools.
goto :error
:vsdevcmd_missing
echo [ERROR] VsDevCmd.bat not found: %VSDEVCMD%
goto :error
:vsdevcmd_failed
echo [ERROR] Could not initialize the MSVC environment.
goto :error
:cl_missing
echo [ERROR] cl.exe not found after initializing MSVC.
goto :error
:link_missing
echo [ERROR] link.exe not found after initializing MSVC.
goto :error
:cd_failed
echo [ERROR] Could not enter project folder: %PROJECT%
goto :error
:check_failed
echo [ERROR] cargo check failed with exit code %RESULT%.
goto :show_log
:build_failed
echo [ERROR] cargo build --release failed with exit code %RESULT%.
goto :show_log
:exe_missing
echo [ERROR] Build finished but target\release\equinox.exe was not found.
goto :show_log
:mcp_missing
echo [ERROR] Build finished but target\release\equinox-mcp.exe was not found.
goto :show_log

:show_log
echo.
echo -------------------- BUILD LOG --------------------
type "%LOG%"
echo ------------------ END BUILD LOG ------------------
echo Full log saved to: %LOG%
goto :finish

:error
echo.
echo [BUILD SCRIPT ERROR] See the message above.
echo Log file: %LOG%
>>"%LOG%" echo [BUILD SCRIPT ERROR]

:finish
echo.
echo ============================================================
echo Equinox build script finished. This window will stay open.
echo Press any key to close it.
echo ============================================================
pause >nul
endlocal
