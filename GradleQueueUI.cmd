@echo off
setlocal
set "EXE=%~dp0gradle-queue-ui.exe"
if not exist "%EXE%" set "EXE=%~dp0target\release\gradle-queue-ui.exe"
if not exist "%EXE%" set "EXE=%~dp0target\debug\gradle-queue-ui.exe"
if not exist "%EXE%" (
  echo gradle-queue-ui.exe not found. Run: cargo build --release
  exit /b 1
)
start "" "%EXE%"
