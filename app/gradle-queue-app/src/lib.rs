//! gradle-queue-app — Tauri 桌面壳。
//!
//! 本 crate 是唯一引用 Tauri 的地方。命令层只转发到本地 Broker。

mod commands;
mod snapshot;

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none() {
        std::env::set_var(
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "--force-renderer-accessibility",
        );
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::queue_snapshot,
            commands::queue_enqueue,
            commands::queue_cancel,
            commands::queue_move,
            commands::queue_set_args,
            commands::queue_logs,
            commands::queue_preview_tasks,
            commands::queue_scan_tasks,
            commands::lanes_cancel_all,
            commands::lanes_stop_daemons,
            commands::config_set,
            commands::setup_apply,
            commands::setup_teardown,
            commands::system_open_path,
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}
