use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use windows_sys::Win32::Foundation::{GetLastError, HANDLE};
use windows_sys::Win32::Storage::FileSystem::{
    LockFileEx, UnlockFileEx, LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY,
};
use windows_sys::Win32::System::IO::OVERLAPPED;
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

const LOCK_LOW: u32 = 0xFFFFFFFF;
const LOCK_HIGH: u32 = 0x7FFFFFFF;
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SystemResources {
    pub total_ram_mb: u64,
    pub avail_ram_mb: u64,
    pub cpu_cores: u32,
}

pub fn query_system_resources() -> SystemResources {
    let cpu_cores = std::thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(4);
    unsafe {
        let mut status = std::mem::zeroed::<MEMORYSTATUSEX>();
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut status) != 0 {
            return SystemResources {
                total_ram_mb: status.ullTotalPhys / (1024 * 1024),
                avail_ram_mb: status.ullAvailPhys / (1024 * 1024),
                cpu_cores,
            };
        }
    }
    SystemResources {
        total_ram_mb: 0,
        avail_ram_mb: 0,
        cpu_cores,
    }
}

/// Non-blocking exclusive kernel file lock. Automatically released by the OS if the process dies.
pub struct KernelLock {
    file: File,
    released: bool,
}

impl KernelLock {
    pub fn try_acquire(path: &Path) -> io::Result<Option<Self>> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        unsafe {
            let mut overlapped = std::mem::zeroed::<OVERLAPPED>();
            let ok = LockFileEx(
                file.as_raw_handle() as HANDLE,
                LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
                0,
                LOCK_LOW,
                LOCK_HIGH,
                &mut overlapped,
            );
            if ok != 0 {
                Ok(Some(Self {
                    file,
                    released: false,
                }))
            } else {
                let err = GetLastError();
                if err == 33 || err == 997 {
                    Ok(None)
                } else {
                    Err(io::Error::from_raw_os_error(err as i32))
                }
            }
        }
    }
}

impl Drop for KernelLock {
    fn drop(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        unsafe {
            let mut overlapped = std::mem::zeroed::<OVERLAPPED>();
            let _ = UnlockFileEx(
                self.file.as_raw_handle() as HANDLE,
                0,
                LOCK_LOW,
                LOCK_HIGH,
                &mut overlapped,
            );
        }
    }
}

/// Lightweight workspace fingerprint for detecting concurrent edits during a build.
/// Uses `git status --porcelain` when the repo is a git working tree; returns None otherwise.
pub fn workspace_fingerprint(repo_root: &Path) -> Option<String> {
    if !repo_root.join(".git").exists() {
        return None;
    }
    let output = Command::new("git")
        .args(["status", "--porcelain=v1", "-uall"])
        .current_dir(repo_root)
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    // Also incorporate mtime of modified files so edits to an already-dirty file change the fingerprint.
    let mut mtimes = String::new();
    for line in text.lines().take(200) {
        if line.len() > 3 {
            let rel = line[3..].trim().trim_matches('"');
            let p = repo_root.join(rel);
            if let Ok(meta) = std::fs::metadata(&p) {
                if let Ok(modified) = meta.modified() {
                    if let Ok(dur) = modified.duration_since(std::time::UNIX_EPOCH) {
                        mtimes.push_str(&format!("{}:{};", rel, dur.as_millis()));
                    }
                }
            }
        }
    }
    text.push_str(&mtimes);
    Some(crate::paths::sha256_short(&text))
}

/// Targeted fallback killer: terminates ONLY `java.exe` processes whose command line contains `needle`
/// (e.g. a specific Lane's `daemon` registry path). Never touches unrelated Daemons or Android Studio.
pub fn kill_java_matching_cmdline(needle: &str) -> Vec<u32> {
    if needle.trim().is_empty() {
        return Vec::new();
    }
    let escaped = needle.replace('\'', "''");
    let script = format!(
        "$n = '{escaped}'; \
         Get-CimInstance Win32_Process -Filter \"Name = 'java.exe'\" | \
         Where-Object {{ $_.CommandLine -and $_.CommandLine.IndexOf($n, [System.StringComparison]::OrdinalIgnoreCase) -ge 0 }} | \
         ForEach-Object {{ $_.ProcessId }}"
    );
    let output = match Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) => o,
        Err(_) => return Vec::new(),
    };
    let mut killed = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        if let Ok(pid) = line.trim().parse::<u32>() {
            if pid != 0 && crate::process::kill_tree(pid) {
                killed.push(pid);
            }
        }
    }
    killed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_status_reports_positive_values() {
        let res = query_system_resources();
        assert!(res.cpu_cores >= 1);
        assert!(res.total_ram_mb > 0);
    }

    #[test]
    fn kernel_lock_is_exclusive_until_dropped() {
        let dir = std::env::temp_dir().join(format!(
            "gq-klock-{}-{}",
            std::process::id(),
            crate::stamp::unix_millis()
        ));
        let path = dir.join("test.lock");
        let guard = KernelLock::try_acquire(&path)
            .unwrap()
            .expect("first lock should succeed");
        let second = KernelLock::try_acquire(&path).unwrap();
        assert!(second.is_none(), "second lock must fail while held");
        drop(guard);
        let third = KernelLock::try_acquire(&path).unwrap();
        assert!(third.is_some(), "lock should succeed after drop");
        drop(third);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
