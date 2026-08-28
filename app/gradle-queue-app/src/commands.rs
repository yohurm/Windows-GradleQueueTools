//! 薄命令层：反序列化 → domain / worker / snapshot → 序列化。

use std::path::{Path, PathBuf};
use std::process::Command;

use gradle_queue::{
    cancel_item, move_item, preview_tasks, scan_tasks, set_gradle_args, stop_all_busy, stop_pid,
    t, ConfigPatch, QueueConfig,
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

#[tauri::command(rename = "queue.snapshot")]
pub fn queue_snapshot() -> Result<AppSnapshot, String> {
    snapshot::load()
}

#[tauri::command(rename = "queue.enqueue")]
pub fn queue_enqueue(req: EnqueueRequest) -> Result<AppSnapshot, String> {
    worker::spawn_run(req.project_dir.trim(), req.task.trim(), req.extra_args.trim())?;
    snapshot::load()
}

#[tauri::command(rename = "queue.cancel")]
pub fn queue_cancel(id: String) -> Result<AppSnapshot, String> {
    cancel_item(&id).map_err(err)?;
    snapshot::load()
}

#[tauri::command(rename = "queue.move")]
pub fn queue_move(id: String, delta: i32) -> Result<AppSnapshot, String> {
    move_item(&id, delta).map_err(err)?;
    snapshot::load()
}

#[tauri::command(rename = "queue.setArgs")]
pub fn queue_set_args(id: String, gradle_args: String) -> Result<AppSnapshot, String> {
    set_gradle_args(&id, &gradle_args).map_err(err)?;
    snapshot::load()
}

#[tauri::command(rename = "queue.previewTasks")]
pub fn queue_preview_tasks(project_dir: String) -> Result<gradle_queue::TaskScan, String> {
    Ok(preview_tasks(Path::new(project_dir.trim())))
}

#[tauri::command(rename = "queue.scanTasks")]
pub fn queue_scan_tasks(project_dir: String) -> Result<gradle_queue::TaskScan, String> {
    let cfg = QueueConfig::load().map_err(err)?;
    Ok(scan_tasks(Path::new(project_dir.trim()), &cfg.java_home))
}

#[tauri::command(rename = "slots.stopPid")]
pub fn slots_stop_pid(pid: u32) -> Result<AppSnapshot, String> {
    stop_pid(pid).map_err(err)?;
    snapshot::load()
}

#[tauri::command(rename = "slots.stopAll")]
pub fn slots_stop_all() -> Result<AppSnapshot, String> {
    let cfg = QueueConfig::load().map_err(err)?;
    stop_all_busy(cfg.max_parallel.max(1)).map_err(err)?;
    snapshot::load()
}

#[tauri::command(rename = "hook.install")]
pub fn hook_install() -> Result<AppSnapshot, String> {
    let cfg = QueueConfig::load().map_err(err)?;
    gradle_queue::install_hook(cfg.locale).map_err(err)?;
    snapshot::load()
}

#[tauri::command(rename = "hook.uninstall")]
pub fn hook_uninstall() -> Result<AppSnapshot, String> {
    let cfg = QueueConfig::load().map_err(err)?;
    gradle_queue::uninstall_hook(cfg.locale).map_err(err)?;
    snapshot::load()
}

#[tauri::command(rename = "config.set")]
pub fn config_set(patch: ConfigPatch) -> Result<AppSnapshot, String> {
    let mut config = QueueConfig::load().map_err(err)?;
    config = config.apply_patch(patch);
    config.save().map_err(err)?;
    snapshot::load()
}

#[tauri::command(rename = "system.openPath")]
pub fn system_open_path(path: String) -> Result<(), String> {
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
    Command::new("explorer.exe").arg(open).spawn().map_err(err)?;
    Ok(())
}
