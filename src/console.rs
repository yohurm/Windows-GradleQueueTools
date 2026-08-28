use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::GetFileType;
use windows_sys::Win32::System::Console::{
    AttachConsole, FreeConsole, GetConsoleProcessList, GetStdHandle, SetConsoleCP,
    SetConsoleOutputCP, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE, STD_INPUT_HANDLE,
    STD_OUTPUT_HANDLE,
};

const FILE_TYPE_UNKNOWN: u32 = 0x0000;
const FILE_TYPE_CHAR: u32 = 0x0002;
const CP_UTF8: u32 = 65001;

/// 交互终端下把控制台代码页切到 UTF-8（等价 `chcp 65001`），让
/// `[GradleQueue]` 中文日志在 zh 系统（默认 cp936）不变成乱码。
/// 仅当 stdout 直连控制台（FILE_TYPE_CHAR）时生效；
/// 重定向到管道/文件时不动调用方终端。
pub fn ensure_utf8_console() {
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        if GetFileType(out) == FILE_TYPE_CHAR {
            let _ = SetConsoleOutputCP(CP_UTF8);
            let _ = SetConsoleCP(CP_UTF8);
        }
    }
}

/// Explorer 双击会分到一个只属于本进程的控制台。此时关掉黑框，避免窗口模式闪一下。
/// 从已有终端启动时控制台上还有父进程，不要 FreeConsole，否则会把调用方终端拆掉。
pub fn detach_if_orphan_console() {
    unsafe {
        let mut pids = [0u32; 8];
        let n = GetConsoleProcessList(pids.as_mut_ptr(), pids.len() as u32);
        if n == 1 {
            let _ = FreeConsole();
        }
    }
}

pub fn attach_parent() {
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        if handle_usable(out) {
            bind_existing_handles();
            return;
        }
        if AttachConsole(ATTACH_PARENT_PROCESS) != 0 {
            bind_conout();
        }
    }
}

fn handle_usable(handle: HANDLE) -> bool {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return false;
    }
    unsafe { GetFileType(handle) != FILE_TYPE_UNKNOWN }
}

fn bind_existing_handles() {
    #[cfg(target_env = "msvc")]
    unsafe {
        bind_fd(GetStdHandle(STD_OUTPUT_HANDLE), 1, 0x4001);
        bind_fd(GetStdHandle(STD_ERROR_HANDLE), 2, 0x4001);
        bind_fd(GetStdHandle(STD_INPUT_HANDLE), 0, 0x4000);
    }
}

fn bind_conout() {
    #[cfg(target_env = "msvc")]
    unsafe {
        let conout = b"CONOUT$\0";
        let conin = b"CONIN$\0";
        let write = b"w\0";
        let read = b"r\0";
        let _ = freopen(conout.as_ptr().cast(), write.as_ptr().cast(), iob(1));
        let _ = freopen(conout.as_ptr().cast(), write.as_ptr().cast(), iob(2));
        let _ = freopen(conin.as_ptr().cast(), read.as_ptr().cast(), iob(0));
    }
}

#[cfg(target_env = "msvc")]
fn bind_fd(handle: HANDLE, fd: i32, flags: i32) {
    if !handle_usable(handle) {
        return;
    }
    unsafe {
        let opened = open_osfhandle(handle as isize, flags);
        if opened < 0 {
            return;
        }
        let _ = dup2(opened, fd);
        if opened != fd {
            let _ = close_fd(opened);
        }
    }
}

#[cfg(target_env = "msvc")]
extern "C" {
    fn __acrt_iob_func(index: u32) -> *mut std::ffi::c_void;
    fn freopen(
        filename: *const i8,
        mode: *const i8,
        stream: *mut std::ffi::c_void,
    ) -> *mut std::ffi::c_void;
    #[link_name = "_open_osfhandle"]
    fn open_osfhandle(osfhandle: isize, flags: i32) -> i32;
    #[link_name = "_dup2"]
    fn dup2(fd1: i32, fd2: i32) -> i32;
    #[link_name = "_close"]
    fn close_fd(fd: i32) -> i32;
}

#[cfg(target_env = "msvc")]
fn iob(index: u32) -> *mut std::ffi::c_void {
    unsafe { __acrt_iob_func(index) }
}
