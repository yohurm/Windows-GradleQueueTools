use crate::config::QueueMode;
use crate::i18n::{self, Locale};
use crate::paths;
use crate::process;
use crate::stamp;
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{GetLastError, HANDLE};
use windows_sys::Win32::Storage::FileSystem::{
    LockFileEx, UnlockFileEx, LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY,
};
use windows_sys::Win32::System::IO::OVERLAPPED;

/// Must match Java `FileChannel.lock(0, Long.MAX_VALUE)`.
const LOCK_LOW: u32 = 0xFFFFFFFF;
const LOCK_HIGH: u32 = 0x7FFFFFFF;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotMeta {
    pub pid: u32,
    pub started_utc: String,
    pub project_dir: String,
    pub mode: String,
    #[serde(default)]
    pub current_task: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotView {
    pub index: u32,
    pub busy: bool,
    pub pid: Option<u32>,
    pub mode: String,
    pub project_dir: String,
    pub current_task: String,
    pub started_utc: String,
    pub exe_name: String,
    pub descendant_count: usize,
}

struct LockedSlot {
    _index: u32,
    file: File,
    meta_path: PathBuf,
    released: bool,
}

impl LockedSlot {
    fn unlock(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        // 必须先删除元数据再释放 OS 文件锁，防止新抢到锁的进程刚写入的 slot-i.json 被旧持有者误删。
        let _ = std::fs::remove_file(&self.meta_path);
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

impl Drop for LockedSlot {
    fn drop(&mut self) {
        self.unlock();
    }
}

pub struct SlotGuard {
    slots: Vec<LockedSlot>,
    locale: Locale,
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        let had_slots = !self.slots.is_empty();
        for slot in &mut self.slots {
            slot.unlock();
        }
        self.slots.clear();
        if had_slots {
            i18n::log(self.locale, "released", "");
        }
    }
}

fn lock_path(root: &Path, index: u32) -> PathBuf {
    root.join(format!("slot-{index}.lock"))
}

fn meta_path(root: &Path, index: u32) -> PathBuf {
    root.join(format!("slot-{index}.json"))
}

fn open_lock_file(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

fn try_lock(file: &File) -> io::Result<bool> {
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
            Ok(true)
        } else {
            let err = GetLastError();
            // ERROR_LOCK_VIOLATION 33, ERROR_IO_PENDING 997
            if err == 33 || err == 997 {
                Ok(false)
            } else {
                Err(io::Error::from_raw_os_error(err as i32))
            }
        }
    }
}

fn try_lock_with_brief_retry(file: &File) -> io::Result<bool> {
    if try_lock(file)? {
        return Ok(true);
    }
    // 若刚好撞上 snapshot() 微秒级探锁，短暂重试一次即可避免整秒等待。
    std::thread::sleep(std::time::Duration::from_millis(25));
    try_lock(file)
}

fn write_meta(
    path: &Path,
    pid: u32,
    project_dir: &Path,
    mode: QueueMode,
    current_task: &str,
) -> io::Result<()> {
    let meta = SlotMeta {
        pid,
        started_utc: stamp::utc_now(),
        project_dir: project_dir.to_string_lossy().into_owned(),
        mode: mode.as_str().to_string(),
        current_task: current_task.to_string(),
    };
    let bytes = serde_json::to_vec(&meta).unwrap_or_default();
    paths::atomic_write(path, &bytes)
}

fn try_lock_slots_in(
    root: &Path,
    mode: QueueMode,
    max_parallel: u32,
    owner_pid: u32,
    project_dir: &Path,
    current_task: &str,
) -> anyhow::Result<Option<Vec<LockedSlot>>> {
    std::fs::create_dir_all(root)?;
    match mode {
        QueueMode::Serial => {
            let mut taken: Vec<LockedSlot> = Vec::new();
            for i in 0..max_parallel {
                let file = open_lock_file(&lock_path(root, i))?;
                if !try_lock_with_brief_retry(&file)? {
                    for slot in &mut taken {
                        slot.unlock();
                    }
                    return Ok(None);
                }
                let meta = meta_path(root, i);
                write_meta(&meta, owner_pid, project_dir, mode, current_task)?;
                taken.push(LockedSlot {
                    _index: i,
                    file,
                    meta_path: meta,
                    released: false,
                });
            }
            Ok(Some(taken))
        }
        QueueMode::Parallel => {
            for i in 0..max_parallel {
                let file = open_lock_file(&lock_path(root, i))?;
                if try_lock_with_brief_retry(&file)? {
                    let meta = meta_path(root, i);
                    write_meta(&meta, owner_pid, project_dir, mode, current_task)?;
                    return Ok(Some(vec![LockedSlot {
                        _index: i,
                        file,
                        meta_path: meta,
                        released: false,
                    }]));
                }
            }
            Ok(None)
        }
    }
}

pub fn try_acquire(
    mode: QueueMode,
    max_parallel: u32,
    owner_pid: u32,
    project_dir: &Path,
    locale: Locale,
    current_task: &str,
) -> anyhow::Result<Option<SlotGuard>> {
    let root = paths::slot_root();
    Ok(
        try_lock_slots_in(&root, mode, max_parallel, owner_pid, project_dir, current_task)?
            .map(|slots| SlotGuard { slots, locale }),
    )
}

pub fn snapshot(max_parallel: u32) -> anyhow::Result<Vec<SlotView>> {
    snapshot_in(&paths::slot_root(), max_parallel)
}

fn snapshot_in(root: &Path, max_parallel: u32) -> anyhow::Result<Vec<SlotView>> {
    std::fs::create_dir_all(root)?;
    let procs = process::snapshot_processes();
    let names: std::collections::HashMap<u32, String> = procs
        .iter()
        .map(|row| (row.pid, row.name.clone()))
        .collect();
    let mut rows = Vec::new();
    for i in 0..max_parallel {
        // OS 文件锁是槽位占用的唯一事实源（Gradle Daemon 退出编译后仍可存活数小时，
        // 绝不能仅凭 slot-i.json 里 PID 存活就跳过文件锁探测）。
        let file = open_lock_file(&lock_path(root, i))?;
        if try_lock(&file)? {
            let mut overlapped = unsafe { std::mem::zeroed::<OVERLAPPED>() };
            unsafe {
                let _ = UnlockFileEx(
                    file.as_raw_handle() as HANDLE,
                    0,
                    LOCK_LOW,
                    LOCK_HIGH,
                    &mut overlapped,
                );
            }
            let _ = std::fs::remove_file(meta_path(root, i));
            rows.push(SlotView {
                index: i,
                busy: false,
                pid: None,
                mode: String::new(),
                project_dir: String::new(),
                current_task: String::new(),
                started_utc: String::new(),
                exe_name: String::new(),
                descendant_count: 0,
            });
            continue;
        }

        let meta = match paths::read_to_string_retry(&meta_path(root, i)) {
            Ok(text) => serde_json::from_str::<SlotMeta>(&text).ok(),
            Err(_) => None,
        };
        let pid = meta.as_ref().map(|m| m.pid);
        let exe_name = pid
            .and_then(|pid| names.get(&pid).cloned())
            .unwrap_or_default();
        let descendant_count = pid
            .map(|pid| process::descendants_from(pid, &procs).len())
            .unwrap_or(0);
        rows.push(SlotView {
            index: i,
            busy: true,
            pid,
            mode: meta.as_ref().map(|m| m.mode.clone()).unwrap_or_default(),
            project_dir: meta
                .as_ref()
                .map(|m| m.project_dir.clone())
                .unwrap_or_default(),
            current_task: meta
                .as_ref()
                .map(|m| m.current_task.clone())
                .unwrap_or_default(),
            started_utc: meta
                .as_ref()
                .map(|m| m.started_utc.clone())
                .unwrap_or_default(),
            exe_name,
            descendant_count,
        });
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_slot_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "gq-lock-{}-{}-{tag}",
            std::process::id(),
            nanos
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn snapshot_cleans_stale_meta_even_when_pid_is_alive() {
        let root = temp_slot_root("stale-alive");
        let meta = meta_path(&root, 0);
        write_meta(
            &meta,
            std::process::id(),
            Path::new(r"D:\Repo"),
            QueueMode::Serial,
            "assembleDebug",
        )
        .unwrap();
        assert!(meta.is_file());

        let rows = snapshot_in(&root, 2).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(!rows[0].busy);
        assert!(!rows[1].busy);
        assert!(!meta.exists(), "stale slot-0.json should be cleaned up");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn serial_lock_reports_busy_until_dropped() {
        let root = temp_slot_root("serial");
        let pid = std::process::id();
        let taken = try_lock_slots_in(
            &root,
            QueueMode::Serial,
            2,
            pid,
            Path::new(r"D:\Repo"),
            "assembleDebug",
        )
        .unwrap()
        .expect("should acquire serial slots");

        let busy_rows = snapshot_in(&root, 2).unwrap();
        assert!(busy_rows.iter().all(|r| r.busy && r.pid == Some(pid)));

        drop(taken);
        let free_rows = snapshot_in(&root, 2).unwrap();
        assert!(free_rows.iter().all(|r| !r.busy));
        assert!(!meta_path(&root, 0).exists());
        assert!(!meta_path(&root, 1).exists());

        let _ = fs::remove_dir_all(&root);
    }
}
