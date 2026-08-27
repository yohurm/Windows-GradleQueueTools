//! gradle-queue-app — Tauri 桌面壳。
//!
//! 本 crate 是唯一引用 Tauri 的地方。命令层只转发；拼快照与拉起 run 在 snapshot / worker。

mod commands;
mod snapshot;
mod worker;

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
            commands::queue_preview_tasks,
            commands::queue_scan_tasks,
            commands::slots_stop_pid,
            commands::slots_stop_all,
            commands::hook_install,
            commands::hook_uninstall,
            commands::config_set,
            commands::system_open_path,
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}
