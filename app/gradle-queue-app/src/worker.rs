//! 窗口入队：拉起同一份 exe 的 `run`，锁由 worker 进程持有。

use std::os::windows::process::CommandExt;
use std::process::Command;

use gradle_queue::{t, QueueConfig};

const CREATE_NEW_CONSOLE: u32 = 0x00000010;

pub fn spawn_run(project_dir: &str, task: &str, extra_args: &str) -> Result<(), String> {
    let cfg = QueueConfig::load().map_err(|err| err.to_string())?;
    let locale = cfg.locale;
    if project_dir.is_empty() {
        return Err(t(locale, "error_project").to_string());
    }
    if task.is_empty() {
        return Err(t(locale, "error_no_task").to_string());
    }
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.arg("run")
        .arg("--mode")
        .arg(cfg.default_mode.as_str())
        .arg("-p")
        .arg(project_dir)
        .arg("--java-home-var")
        .arg(&cfg.java_home_var)
        .arg("--")
        .arg(task);
    for token in extra_args.split_whitespace().filter(|token| !token.is_empty()) {
        cmd.arg(token);
    }
    cmd.creation_flags(CREATE_NEW_CONSOLE);
    cmd.spawn().map_err(|err| err.to_string())?;
    Ok(())
}
