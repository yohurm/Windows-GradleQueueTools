@echo off
setlocal
set "EXE=%~dp0gradle-queue.exe"
if not exist "%EXE%" set "EXE=%~dp0target\release\gradle-queue.exe"
if not exist "%EXE%" set "EXE=%~dp0target\debug\gradle-queue.exe"
if not exist "%EXE%" (
  echo gradle-queue.exe not found. Run: cargo build --release
  exit /b 1
)
start "" "%EXE%"
