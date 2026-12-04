//! 薄命令层：反序列化 → spawn_blocking(domain / worker / snapshot) → 序列化。
//! 所有涉及磁盘/进程快照/子进程执行的命令均异步卸载至阻塞线程池，避免阻塞 WebView 主线程。

use std::path::{Path, PathBuf};
use std::process::Command;

use gradle_queue::{
    cancel_item, move_item, preview_tasks, scan_tasks, set_gradle_args, stop_all_busy, stop_pid, t,
    ConfigPatch, QueueConfig,
};
use serde::Deserialize;

use crate::snapshot::{self, AppSnapshot};
use crate::worker;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueRequest {
    pub project_dir: String,
    pub task: String,
    #[serde(default)]
    pub extra_args: String,
}

fn err(error: impl ToString) -> String {
    error.to_string()
}

async fn run_blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(err)?
}

#[tauri::command(rename = "queue.snapshot")]
pub async fn queue_snapshot() -> Result<AppSnapshot, String> {
    run_blocking(snapshot::load).await
}

#[tauri::command(rename = "queue.enqueue")]
pub async fn queue_enqueue(req: EnqueueRequest) -> Result<AppSnapshot, String> {
    run_blocking(move || {
        worker::spawn_run(
            req.project_dir.trim(),
            req.task.trim(),
            req.extra_args.trim(),
        )?;
        snapshot::load()
    })
    .await
}

#[tauri::command(rename = "queue.cancel")]
pub async fn queue_cancel(id: String) -> Result<AppSnapshot, String> {
    run_blocking(move || {
        cancel_item(&id).map_err(err)?;
        snapshot::load()
    })
    .await
}

#[tauri::command(rename = "queue.move")]
pub async fn queue_move(id: String, delta: i32) -> Result<AppSnapshot, String> {
    run_blocking(move || {
        move_item(&id, delta).map_err(err)?;
        snapshot::load()
    })
    .await
}

#[tauri::command(rename = "queue.setArgs")]
pub async fn queue_set_args(id: String, gradle_args: String) -> Result<AppSnapshot, String> {
    run_blocking(move || {
        set_gradle_args(&id, &gradle_args).map_err(err)?;
        snapshot::load()
    })
    .await
}

#[tauri::command(rename = "queue.previewTasks")]
pub async fn queue_preview_tasks(project_dir: String) -> Result<gradle_queue::TaskScan, String> {
    run_blocking(move || Ok(preview_tasks(Path::new(project_dir.trim())))).await
}

#[tauri::command(rename = "queue.scanTasks")]
pub async fn queue_scan_tasks(project_dir: String) -> Result<gradle_queue::TaskScan, String> {
    run_blocking(move || Ok(scan_tasks(Path::new(project_dir.trim())))).await
}

#[tauri::command(rename = "slots.stopPid")]
pub async fn slots_stop_pid(pid: u32) -> Result<AppSnapshot, String> {
    run_blocking(move || {
        stop_pid(pid).map_err(err)?;
        snapshot::load()
    })
    .await
}

#[tauri::command(rename = "slots.stopAll")]
pub async fn slots_stop_all() -> Result<AppSnapshot, String> {
    run_blocking(|| {
        let cfg = QueueConfig::load().map_err(err)?;
        stop_all_busy(cfg.max_parallel.max(1)).map_err(err)?;
        snapshot::load()
    })
    .await
}

#[tauri::command(rename = "hook.install")]
pub async fn hook_install() -> Result<AppSnapshot, String> {
    run_blocking(|| {
        let cfg = QueueConfig::load().map_err(err)?;
        gradle_queue::install_hook(cfg.locale).map_err(err)?;
        snapshot::load()
    })
    .await
}

#[tauri::command(rename = "hook.uninstall")]
pub async fn hook_uninstall() -> Result<AppSnapshot, String> {
    run_blocking(|| {
        let cfg = QueueConfig::load().map_err(err)?;
        gradle_queue::uninstall_hook(cfg.locale).map_err(err)?;
        snapshot::load()
    })
    .await
}

#[tauri::command(rename = "config.set")]
pub async fn config_set(patch: ConfigPatch) -> Result<AppSnapshot, String> {
    run_blocking(move || {
        let mut config = QueueConfig::load().map_err(err)?;
        config = config.apply_patch(patch);
        config.save().map_err(err)?;
        snapshot::invalidate_jdk_cache();
        snapshot::load()
    })
    .await
}

#[tauri::command(rename = "system.openPath")]
pub async fn system_open_path(path: String) -> Result<(), String> {
    run_blocking(move || {
        let cfg = QueueConfig::load().map_err(err)?;
        let target = PathBuf::from(path.trim());
        if target.as_os_str().is_empty() {
            return Err(t(cfg.locale, "error_empty_path").to_string());
        }
        let open = if target.is_file() {
            target.parent().unwrap_or(&target)
        } else {
            let _ = std::fs::create_dir_all(&target);
            target.as_path()
        };
        Command::new("explorer.exe")
            .arg(open)
            .spawn()
            .map_err(err)?;
        Ok(())
    })
    .await
}
