@echo off
setlocal EnableExtensions
set "ROOT=%~dp0"
rem vswhere may live on a non-default drive; probe standard paths then PATH.
set "PF86=%ProgramFiles(x86)%"
set "VSWHERE="
if defined PF86 if exist "%PF86%\Microsoft Visual Studio\Installer\vswhere.exe" set "VSWHERE=%PF86%\Microsoft Visual Studio\Installer\vswhere.exe"
if not defined VSWHERE if exist "%ProgramFiles%\Microsoft Visual Studio\Installer\vswhere.exe" set "VSWHERE=%ProgramFiles%\Microsoft Visual Studio\Installer\vswhere.exe"
if not defined VSWHERE for /f "delims=" %%i in ('where vswhere 2^>nul') do if not defined VSWHERE set "VSWHERE=%%i"
set "VCVARS="
if defined VSWHERE for /f "usebackq delims=" %%i in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find **\vcvars64.bat`) do set "VCVARS=%%i"
if not defined VCVARS (
  echo MSVC vcvars64.bat not found. Install Visual Studio C++ build tools.
  exit /b 1
)
rem vcvars64.bat itself invokes vswhere.exe unqualified; put its dir on PATH
rem so a non-default VS drive does not produce a spurious error line.
if defined VSWHERE for %%P in ("%VSWHERE%") do set "VSWHERE_DIR=%%~dpP"
if defined VSWHERE_DIR set "PATH=%VSWHERE_DIR%;%PATH%"
call "%VCVARS%" >nul

where pnpm >nul 2>nul
if errorlevel 1 (
  echo pnpm not found. Install pnpm then run: pnpm --dir ui install
  exit /b 1
)

rem Bare cargo build --release sets cfg^(dev^) and loads localhost:1420.
rem Always build through tauri CLI --no-bundle.
set "TAURI_BIN=%ROOT%ui\node_modules\.bin\tauri.CMD"
if not exist "%TAURI_BIN%" (
  call pnpm --dir "%ROOT%ui" install
  if errorlevel 1 exit /b 1
)
if not exist "%TAURI_BIN%" (
  echo tauri CLI missing under ui\node_modules\.bin
  exit /b 1
)

pushd "%ROOT%app\gradle-queue-app"
call "%TAURI_BIN%" build --no-bundle %*
set "ERR=%ERRORLEVEL%"
popd
exit /b %ERR%
