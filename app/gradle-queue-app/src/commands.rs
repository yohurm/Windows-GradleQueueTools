//! 薄命令层：反序列化 → 转发本地 Broker Named Pipe 客户端 → 返回最新快照。

use std::path::{Path, PathBuf};
use std::process::Command;

use gradle_queue::{
    apply_setup, client, preview_tasks, scan_tasks, t, teardown_setup, ConfigPatch, GuardMode,
    LogsResponse, QueueConfig, TaskScan,
};
use serde::Deserialize;

use crate::snapshot::{self, AppSnapshot};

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
    snapshot::load().await
}

#[tauri::command(rename = "queue.enqueue")]
pub async fn queue_enqueue(req: EnqueueRequest) -> Result<AppSnapshot, String> {
    let submit_req = run_blocking(move || {
        let cfg = QueueConfig::load().map_err(err)?;
        client::prepare_submit_for_ui(
            req.project_dir.trim(),
            req.task.trim(),
            req.extra_args.trim(),
            cfg.locale,
        )
    })
    .await?;
    client::submit(submit_req).await.map_err(err)?;
    snapshot::load().await
}

#[tauri::command(rename = "queue.cancel")]
pub async fn queue_cancel(id: String) -> Result<AppSnapshot, String> {
    client::cancel(&id).await.map_err(err)?;
    snapshot::load().await
}

#[tauri::command(rename = "queue.move")]
pub async fn queue_move(id: String, delta: i32) -> Result<AppSnapshot, String> {
    client::move_job(&id, delta).await.map_err(err)?;
    snapshot::load().await
}

#[tauri::command(rename = "queue.setArgs")]
pub async fn queue_set_args(id: String, gradle_args: String) -> Result<AppSnapshot, String> {
    client::set_args(&id, &gradle_args).await.map_err(err)?;
    snapshot::load().await
}

#[tauri::command(rename = "queue.logs")]
pub async fn queue_logs(id: String, tail_lines: Option<usize>) -> Result<LogsResponse, String> {
    client::logs(&id, tail_lines.unwrap_or(200))
        .await
        .map_err(err)
}

#[tauri::command(rename = "queue.previewTasks")]
pub async fn queue_preview_tasks(project_dir: String) -> Result<TaskScan, String> {
    run_blocking(move || Ok(preview_tasks(Path::new(project_dir.trim())))).await
}

#[tauri::command(rename = "queue.scanTasks")]
pub async fn queue_scan_tasks(project_dir: String) -> Result<TaskScan, String> {
    run_blocking(move || Ok(scan_tasks(Path::new(project_dir.trim())))).await
}

#[tauri::command(rename = "lanes.cancelAll")]
pub async fn lanes_cancel_all() -> Result<AppSnapshot, String> {
    client::cancel_all().await.map_err(err)?;
    snapshot::load().await
}

#[tauri::command(rename = "lanes.stopDaemons")]
pub async fn lanes_stop_daemons(lane_id: Option<u32>) -> Result<AppSnapshot, String> {
    client::stop_lane_daemons(lane_id).await.map_err(err)?;
    snapshot::load().await
}

#[tauri::command(rename = "config.set")]
pub async fn config_set(patch: ConfigPatch) -> Result<AppSnapshot, String> {
    client::config_set(patch).await.map_err(err)?;
    snapshot::invalidate_jdk_cache();
    snapshot::load().await
}

#[tauri::command(rename = "setup.apply")]
pub async fn setup_apply() -> Result<AppSnapshot, String> {
    run_blocking(|| {
        let cfg = QueueConfig::load().map_err(err)?;
        apply_setup(cfg.guard_mode).map_err(err)?;
        Ok(())
    })
    .await?;
    snapshot::load().await
}

#[tauri::command(rename = "setup.teardown")]
pub async fn setup_teardown() -> Result<AppSnapshot, String> {
    client::config_set(ConfigPatch {
        guard_mode: Some(GuardMode::Off),
        ..Default::default()
    })
    .await
    .map_err(err)?;
    run_blocking(|| {
        teardown_setup().map_err(err)?;
        Ok(())
    })
    .await?;
    snapshot::load().await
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
