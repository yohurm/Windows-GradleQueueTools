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
    #[serde(default)]
    pub gradle_argv: Vec<String>,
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
        gradle_argv: Vec<String>,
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
        .truncate(false)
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

struct QueueLockGuard {
    file: File,
}

impl Drop for QueueLockGuard {
    fn drop(&mut self) {
        unlock(&self.file);
    }
}

fn acquire_queue_lock() -> io::Result<QueueLockGuard> {
    let file = open_lock()?;
    lock_exclusive(&file)?;
    Ok(QueueLockGuard { file })
}

pub fn split_quoted_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut in_token = false;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == '\\' && q == '"' {
                    if let Some(&next) = chars.peek() {
                        if next == '"' || next == '\\' {
                            current.push(next);
                            chars.next();
                            continue;
                        }
                    }
                }
                if c == q {
                    quote = None;
                } else {
                    current.push(c);
                }
            }
            None => {
                if c == '"' || c == '\'' {
                    quote = Some(c);
                    in_token = true;
                } else if c.is_whitespace() {
                    if in_token {
                        args.push(std::mem::take(&mut current));
                        in_token = false;
                    }
                } else {
                    current.push(c);
                    in_token = true;
                }
            }
        }
    }
    if in_token {
        args.push(current);
    }
    args
}

fn load_unlocked() -> io::Result<(JobQueue, bool)> {
    let path = paths::job_queue_path();
    let text = match paths::read_to_string_retry(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok((JobQueue::default(), true));
        }
        Err(err) => return Err(err),
    };
    if text.trim().is_empty() {
        return Ok((JobQueue::default(), true));
    }
    match serde_json::from_str::<JobQueue>(&text) {
        Ok(queue) => Ok((queue, true)),
        Err(_) => Ok((JobQueue::default(), false)),
    }
}

fn save_unlocked(queue: &JobQueue) -> io::Result<()> {
    let path = paths::job_queue_path();
    let bytes = serde_json::to_vec_pretty(queue).unwrap_or_default();
    paths::atomic_write(&path, &bytes)
}

fn prune(queue: &mut JobQueue) {
    queue.items.retain(|item| process::is_alive(item.pid));
}

fn with_queue<T>(f: impl FnOnce(&mut JobQueue) -> T) -> anyhow::Result<T> {
    let _guard = acquire_queue_lock()?;
    let (mut queue, parse_ok) = load_unlocked()?;
    if parse_ok {
        prune(&mut queue);
    }
    let result = f(&mut queue);
    if parse_ok {
        save_unlocked(&queue)?;
    }
    Ok(result)
}

pub fn snapshot_queue() -> anyhow::Result<Vec<QueueItem>> {
    with_queue(|q| q.items.clone())
}

pub fn register(
    project_dir: &Path,
    gradle_args: &[String],
    mode: QueueMode,
) -> anyhow::Result<QueueGuard> {
    let pid = std::process::id();
    let id = format!("{}-{}", pid, stamp::unix_millis());
    let joined = gradle_args.join(" ");
    let item = QueueItem {
        id: id.clone(),
        pid,
        project_dir: project_dir.to_string_lossy().into_owned(),
        gradle_args: joined.trim().to_string(),
        gradle_argv: gradle_args.to_vec(),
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

fn may_acquire_for_items(items: &[QueueItem], id: &str, mode: QueueMode) -> bool {
    match mode {
        QueueMode::Serial => items
            .iter()
            .find(|i| i.is_waiting() && !i.cancel_requested)
            .map(|head| head.id == id)
            .unwrap_or(false),
        QueueMode::Parallel => {
            for item in items {
                if !item.is_waiting() || item.cancel_requested {
                    continue;
                }
                if item.id == id {
                    return true;
                }
                // 队列前方存在等待中的 Serial 作业时，Parallel 作业不得插队导致 Serial 饥饿。
                if QueueMode::parse(&item.mode) == QueueMode::Serial {
                    return false;
                }
            }
            false
        }
    }
}

pub fn poll(id: &str, mode: QueueMode) -> anyhow::Result<QueuePoll> {
    with_queue(|q| {
        let Some(item) = q.items.iter().find(|i| i.id == id) else {
            return QueuePoll::Gone;
        };
        if item.cancel_requested {
            return QueuePoll::Cancelled;
        }
        let gradle_argv = if !item.gradle_argv.is_empty() {
            item.gradle_argv.clone()
        } else {
            split_quoted_args(&item.gradle_args)
        };
        let may_acquire = may_acquire_for_items(&q.items, id, mode);
        QueuePoll::Active {
            may_acquire,
            gradle_argv,
        }
    })
}

pub fn mark_running(id: &str, current_task: &str) -> anyhow::Result<()> {
    with_queue(|q| {
        if let Some(item) = q.items.iter_mut().find(|i| i.id == id) {
            item.state = "running".into();
            item.current_task = current_task.to_string();
        }
    })
}

fn unregister(id: &str) -> anyhow::Result<()> {
    with_queue(|q| {
        q.items.retain(|i| i.id != id);
    })
}

pub fn cancel_item(id: &str) -> anyhow::Result<Option<QueueItem>> {
    let cancelled = with_queue(|q| {
        let found = q.items.iter_mut().find(|i| i.id == id)?;
        found.cancel_requested = true;
        Some(found.clone())
    })?;
    if let Some(ref copy) = cancelled {
        if copy.is_running() {
            let _ = process::kill_tree(copy.pid);
        }
    }
    Ok(cancelled)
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
                let trimmed = args.trim().to_string();
                item.gradle_argv = split_quoted_args(&trimmed);
                item.gradle_args = trimmed;
                return true;
            }
        }
        false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_item(id: &str, mode: QueueMode, state: &str, cancel_requested: bool) -> QueueItem {
        QueueItem {
            id: id.into(),
            pid: 1,
            project_dir: r"D:\Repo".into(),
            gradle_args: "assembleDebug".into(),
            gradle_argv: vec!["assembleDebug".into()],
            mode: mode.as_str().into(),
            state: state.into(),
            current_task: String::new(),
            created_utc: String::new(),
            cancel_requested,
        }
    }

    #[test]
    fn split_quoted_args_preserves_quoted_spaces() {
        let parsed = split_quoted_args(r#"assembleDebug -Pmsg="hello world" -Palt='foo bar'"#);
        assert_eq!(
            parsed,
            vec!["assembleDebug", "-Pmsg=hello world", "-Palt=foo bar"]
        );
    }

    #[test]
    fn parallel_cannot_starve_waiting_serial_ahead_in_queue() {
        let items = vec![
            fake_item("run-0", QueueMode::Parallel, "running", false),
            fake_item("ser-1", QueueMode::Serial, "waiting", false),
            fake_item("par-2", QueueMode::Parallel, "waiting", false),
        ];
        assert!(may_acquire_for_items(&items, "ser-1", QueueMode::Serial));
        assert!(!may_acquire_for_items(&items, "par-2", QueueMode::Parallel));
    }

    #[test]
    fn parallel_items_ahead_of_serial_may_acquire_concurrently() {
        let items = vec![
            fake_item("par-1", QueueMode::Parallel, "waiting", false),
            fake_item("par-2", QueueMode::Parallel, "waiting", false),
            fake_item("ser-3", QueueMode::Serial, "waiting", false),
        ];
        assert!(may_acquire_for_items(&items, "par-1", QueueMode::Parallel));
        assert!(may_acquire_for_items(&items, "par-2", QueueMode::Parallel));
        assert!(!may_acquire_for_items(&items, "ser-3", QueueMode::Serial));
    }
}
