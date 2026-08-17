@echo off
setlocal
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
for /f "usebackq tokens=*" %%i in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find **\vcvars64.bat`) do set "VCVARS=%%i"
if not defined VCVARS (
  echo MSVC vcvars64.bat not found. Install Visual Studio C++ build tools.
  exit /b 1
)
call "%VCVARS%" >nul
cargo build --release %*
