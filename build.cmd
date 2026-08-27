@echo off
setlocal EnableExtensions
set "ROOT=%~dp0"
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
set "VCVARS="
for /f "usebackq delims=" %%i in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find **\vcvars64.bat`) do set "VCVARS=%%i"
if not defined VCVARS (
  echo MSVC vcvars64.bat not found. Install Visual Studio C++ build tools.
  exit /b 1
)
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
