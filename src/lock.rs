use crate::config::{QueueConfig, QueueMode};
use crate::i18n::{self, Locale};
use crate::paths;
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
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

#[derive(Debug, Clone)]
pub struct SlotView {
    pub index: u32,
    pub busy: bool,
    pub pid: Option<u32>,
    pub mode: String,
    pub project_dir: String,
    pub current_task: String,
    pub started_utc: String,
}

struct LockedSlot {
    _index: u32,
    file: File,
    meta_path: PathBuf,
}

impl LockedSlot {
    fn unlock(&self) {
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
        let _ = std::fs::remove_file(&self.meta_path);
    }
}

pub struct SlotGuard {
    slots: Vec<LockedSlot>,
    locale: Locale,
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        for slot in &self.slots {
            slot.unlock();
        }
        if !self.slots.is_empty() {
            i18n::log(self.locale, "released", "");
        }
        self.slots.clear();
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

fn write_meta(path: &Path, pid: u32, project_dir: &Path, mode: QueueMode) -> io::Result<()> {
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = started.as_secs();
    let meta = SlotMeta {
        pid,
        started_utc: format!("{secs}"),
        project_dir: project_dir.to_string_lossy().into_owned(),
        mode: mode.as_str().to_string(),
        current_task: String::new(),
    };
    std::fs::write(path, serde_json::to_vec(&meta).unwrap_or_default())
}

fn try_acquire(
    mode: QueueMode,
    max_parallel: u32,
    owner_pid: u32,
    project_dir: &Path,
) -> anyhow::Result<Option<Vec<LockedSlot>>> {
    let root = paths::slot_root();
    std::fs::create_dir_all(&root)?;
    match mode {
        QueueMode::Serial => {
            let mut taken: Vec<LockedSlot> = Vec::new();
            for i in 0..max_parallel {
                let file = open_lock_file(&lock_path(&root, i))?;
                if !try_lock(&file)? {
                    for slot in &taken {
                        slot.unlock();
                    }
                    return Ok(None);
                }
                let meta = meta_path(&root, i);
                write_meta(&meta, owner_pid, project_dir, mode)?;
                taken.push(LockedSlot {
                    _index: i,
                    file,
                    meta_path: meta,
                });
            }
            Ok(Some(taken))
        }
        QueueMode::Parallel => {
            for i in 0..max_parallel {
                let file = open_lock_file(&lock_path(&root, i))?;
                if try_lock(&file)? {
                    let meta = meta_path(&root, i);
                    write_meta(&meta, owner_pid, project_dir, mode)?;
                    return Ok(Some(vec![LockedSlot {
                        _index: i,
                        file,
                        meta_path: meta,
                    }]));
                }
            }
            Ok(None)
        }
    }
}

pub fn acquire(
    mode: QueueMode,
    config: &QueueConfig,
    owner_pid: u32,
    project_dir: &Path,
    locale: Locale,
) -> anyhow::Result<SlotGuard> {
    let deadline = Instant::now() + Duration::from_secs(u64::from(config.wait_minutes) * 60);
    let mut logged = false;
    loop {
        if let Some(slots) = try_acquire(mode, config.max_parallel, owner_pid, project_dir)? {
            i18n::log(
                locale,
                "acquired",
                &format!(
                    "mode={} ownerPid={owner_pid} project={}",
                    mode.as_str(),
                    project_dir.display()
                ),
            );
            return Ok(SlotGuard { slots, locale });
        }
        if Instant::now() >= deadline {
            anyhow::bail!("{}", i18n::t(locale, "error_timeout"));
        }
        if !logged {
            i18n::log(
                locale,
                "wait_slots",
                &format!(
                    "mode={} maxParallel={} timeout={}m",
                    mode.as_str(),
                    config.max_parallel,
                    config.wait_minutes
                ),
            );
            logged = true;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

pub fn snapshot(max_parallel: u32) -> anyhow::Result<Vec<SlotView>> {
    let root = paths::slot_root();
    std::fs::create_dir_all(&root)?;
    let mut rows = Vec::new();
    for i in 0..max_parallel {
        let file = open_lock_file(&lock_path(&root, i))?;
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
            let _ = std::fs::remove_file(meta_path(&root, i));
            rows.push(SlotView {
                index: i,
                busy: false,
                pid: None,
                mode: String::new(),
                project_dir: String::new(),
                current_task: String::new(),
                started_utc: String::new(),
            });
            continue;
        }
        let meta = match std::fs::read_to_string(meta_path(&root, i)) {
            Ok(text) => serde_json::from_str::<SlotMeta>(&text).ok(),
            Err(_) => None,
        };
        rows.push(SlotView {
            index: i,
            busy: true,
            pid: meta.as_ref().map(|m| m.pid),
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
        });
    }
    Ok(rows)
}
