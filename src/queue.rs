use crate::config::QueueMode;
use crate::paths;
use crate::process;
use crate::stamp;
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows_sys::Win32::Foundation::{GetLastError, HANDLE};
use windows_sys::Win32::Storage::FileSystem::{LockFileEx, UnlockFileEx, LOCKFILE_EXCLUSIVE_LOCK};
use windows_sys::Win32::System::IO::OVERLAPPED;

const LOCK_LOW: u32 = 0xFFFFFFFF;
const LOCK_HIGH: u32 = 0x7FFFFFFF;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub id: String,
    pub pid: u32,
    pub project_dir: String,
    #[serde(default)]
    pub gradle_args: String,
    pub mode: String,
    pub state: String,
    #[serde(default)]
    pub current_task: String,
    pub created_utc: String,
    #[serde(default)]
    pub cancel_requested: bool,
}

impl QueueItem {
    pub fn is_running(&self) -> bool {
        self.state.eq_ignore_ascii_case("running")
    }

    pub fn is_waiting(&self) -> bool {
        self.state.eq_ignore_ascii_case("waiting")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct JobQueue {
    #[serde(default)]
    pub items: Vec<QueueItem>,
}

pub enum QueuePoll {
    Gone,
    Cancelled,
    Active {
        may_acquire: bool,
        gradle_args: String,
    },
}

pub struct QueueGuard {
    id: String,
}

impl QueueGuard {
    pub fn id(&self) -> &str {
        &self.id
    }
}

impl Drop for QueueGuard {
    fn drop(&mut self) {
        let _ = unregister(&self.id);
    }
}

fn open_lock() -> io::Result<File> {
    let root = paths::data_root();
    std::fs::create_dir_all(&root)?;
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(paths::job_queue_lock_path())
}

fn lock_exclusive(file: &File) -> io::Result<()> {
    unsafe {
        let mut overlapped = std::mem::zeroed::<OVERLAPPED>();
        let ok = LockFileEx(
            file.as_raw_handle() as HANDLE,
            LOCKFILE_EXCLUSIVE_LOCK,
            0,
            LOCK_LOW,
            LOCK_HIGH,
            &mut overlapped,
        );
        if ok == 0 {
            Err(io::Error::from_raw_os_error(GetLastError() as i32))
        } else {
            Ok(())
        }
    }
}

fn unlock(file: &File) {
    unsafe {
        let mut overlapped = std::mem::zeroed::<OVERLAPPED>();
        let _ = UnlockFileEx(
            file.as_raw_handle() as HANDLE,
            0,
            LOCK_LOW,
            LOCK_HIGH,
            &mut overlapped,
        );
    }
}

fn load_unlocked() -> JobQueue {
    let path = paths::job_queue_path();
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_unlocked(queue: &JobQueue) -> io::Result<()> {
    let path = paths::job_queue_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_vec_pretty(queue).unwrap_or_default())
}

fn prune(queue: &mut JobQueue) {
    queue.items.retain(|item| process::is_alive(item.pid));
}

fn with_queue<T>(f: impl FnOnce(&mut JobQueue) -> T) -> anyhow::Result<T> {
    let file = open_lock()?;
    lock_exclusive(&file)?;
    let mut queue = load_unlocked();
    prune(&mut queue);
    let result = f(&mut queue);
    save_unlocked(&queue)?;
    unlock(&file);
    Ok(result)
}

pub fn snapshot_queue() -> anyhow::Result<Vec<QueueItem>> {
    with_queue(|q| q.items.clone())
}

pub fn register(
    project_dir: &Path,
    gradle_args: &str,
    mode: QueueMode,
) -> anyhow::Result<QueueGuard> {
    let pid = std::process::id();
    let id = format!("{}-{}", pid, stamp::unix_millis());
    let item = QueueItem {
        id: id.clone(),
        pid,
        project_dir: project_dir.to_string_lossy().into_owned(),
        gradle_args: gradle_args.trim().to_string(),
        mode: mode.as_str().to_string(),
        state: "waiting".into(),
        current_task: String::new(),
        created_utc: stamp::utc_now(),
        cancel_requested: false,
    };
    with_queue(|q| {
        q.items.retain(|existing| existing.pid != pid);
        q.items.push(item);
    })?;
    Ok(QueueGuard { id })
}

pub fn poll(id: &str, mode: QueueMode) -> anyhow::Result<QueuePoll> {
    with_queue(|q| {
        let Some(item) = q.items.iter().find(|i| i.id == id) else {
            return QueuePoll::Gone;
        };
        if item.cancel_requested {
            return QueuePoll::Cancelled;
        }
        let gradle_args = item.gradle_args.clone();
        let may_acquire = match mode {
            QueueMode::Serial => q
                .items
                .iter()
                .find(|i| i.is_waiting() && !i.cancel_requested)
                .map(|head| head.id == id)
                .unwrap_or(false),
            QueueMode::Parallel => true,
        };
        QueuePoll::Active {
            may_acquire,
            gradle_args,
        }
    })
}

pub fn mark_running(id: &str) -> anyhow::Result<()> {
    with_queue(|q| {
        if let Some(item) = q.items.iter_mut().find(|i| i.id == id) {
            item.state = "running".into();
        }
    })
}

pub fn set_current_task(id: &str, task: &str) -> anyhow::Result<()> {
    with_queue(|q| {
        if let Some(item) = q.items.iter_mut().find(|i| i.id == id) {
            item.current_task = task.to_string();
        }
    })
}

fn unregister(id: &str) -> anyhow::Result<()> {
    with_queue(|q| {
        q.items.retain(|i| i.id != id);
    })
}

pub fn cancel_item(id: &str) -> anyhow::Result<Option<QueueItem>> {
    with_queue(|q| {
        let found = q.items.iter_mut().find(|i| i.id == id)?;
        found.cancel_requested = true;
        let copy = found.clone();
        if copy.is_running() {
            let _ = process::kill_tree(copy.pid);
        }
        Some(copy)
    })
}

pub fn move_item(id: &str, delta: i32) -> anyhow::Result<bool> {
    with_queue(|q| {
        let idx = match q.items.iter().position(|i| i.id == id) {
            Some(i) => i,
            None => return false,
        };
        if q.items[idx].is_running() {
            return false;
        }
        let target = idx as i32 + delta;
        if target < 0 || target >= q.items.len() as i32 {
            return false;
        }
        let target = target as usize;
        if q.items[target].is_running() {
            return false;
        }
        q.items.swap(idx, target);
        true
    })
}

pub fn request_cancel_pid(pid: u32) -> anyhow::Result<bool> {
    with_queue(|q| {
        let mut found = false;
        for item in &mut q.items {
            if item.pid == pid {
                item.cancel_requested = true;
                found = true;
            }
        }
        found
    })
}

pub fn set_gradle_args(id: &str, args: &str) -> anyhow::Result<bool> {
    with_queue(|q| {
        if let Some(item) = q.items.iter_mut().find(|i| i.id == id) {
            if item.is_waiting() && !item.cancel_requested {
                item.gradle_args = args.trim().to_string();
                return true;
            }
        }
        false
    })
}
