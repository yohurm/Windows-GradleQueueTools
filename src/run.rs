use crate::config::{QueueConfig, QueueMode};
use crate::envjava;
use crate::i18n::{self, Locale};
use crate::job;
use crate::lock;
use crate::queue::{self, QueuePoll};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};

pub fn find_gradlew(start: &Path) -> Option<PathBuf> {
    let mut dir = start.to_path_buf();
    if let Ok(canon) = std::fs::canonicalize(&dir) {
        dir = strip_unc(canon);
    }
    for _ in 0..8 {
        let candidate = dir.join("gradlew.bat");
        if candidate.is_file() {
            return Some(candidate);
        }
        if !dir.pop() {
            break;
        }
    }
    None
}

fn strip_unc(path: PathBuf) -> PathBuf {
    let s = path.to_string_lossy();
    PathBuf::from(s.trim_start_matches(r"\\?\"))
}

fn split_args(raw: &str) -> Vec<String> {
    raw.split_whitespace()
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect()
}

pub fn invoke(
    mode: Option<QueueMode>,
    project_dir: Option<PathBuf>,
    java_home_var: Option<String>,
    wait_minutes: Option<u32>,
    gradle_args: Vec<String>,
    locale_override: Option<Locale>,
) -> anyhow::Result<i32> {
    let mut config = QueueConfig::load()?;
    if let Some(locale) = locale_override {
        config.locale = locale;
    }
    let locale = config.locale;
    if gradle_args.is_empty() {
        i18n::log(locale, "error_no_args", "");
        return Ok(1);
    }
    let mode = mode.unwrap_or(config.default_mode);
    let mut project = project_dir.unwrap_or(std::env::current_dir()?);
    if !project.exists() {
        i18n::log(locale, "error_project", &project.display().to_string());
        return Ok(1);
    }
    if let Ok(canon) = std::fs::canonicalize(&project) {
        project = strip_unc(canon);
    }
    if let Some(w) = wait_minutes {
        if w > 0 {
            config.wait_minutes = w;
        }
    }
    let java_var = java_home_var.unwrap_or_else(|| config.java_home_var.clone());
    let wrapper = match find_gradlew(&project) {
        Some(p) => p,
        None => {
            i18n::log(locale, "error_wrapper", &project.display().to_string());
            return Ok(4);
        }
    };
    let repo_root = wrapper.parent().unwrap_or(&project).to_path_buf();
    let java_home = match envjava::resolve_java_home(&java_var) {
        Ok(v) => v,
        Err(e) => {
            i18n::log(locale, "error_java", &e.to_string());
            return Ok(3);
        }
    };

    let args_text = gradle_args.join(" ");
    let ticket = queue::register(&repo_root, &args_text, mode)?;
    let deadline = Instant::now() + Duration::from_secs(u64::from(config.wait_minutes) * 60);
    let mut logged = false;
    let mut live_args = gradle_args.clone();
    let owner_pid = std::process::id();

    let _slots = loop {
        match queue::poll(ticket.id(), mode)? {
            QueuePoll::Gone | QueuePoll::Cancelled => {
                i18n::log(locale, "error_cancelled", "");
                return Ok(1);
            }
            QueuePoll::Active {
                may_acquire,
                gradle_args: updated,
            } => {
                let parsed = split_args(&updated);
                if !parsed.is_empty() {
                    live_args = parsed;
                }
                if may_acquire {
                    if let Some(guard) = lock::try_acquire(
                        mode,
                        config.max_parallel,
                        owner_pid,
                        &repo_root,
                        locale,
                        &live_args.join(" "),
                    )? {
                        queue::mark_running(ticket.id())?;
                        let _ = queue::set_current_task(ticket.id(), &live_args.join(" "));
                        i18n::log(
                            locale,
                            "acquired",
                            &format!(
                                "mode={} ownerPid={owner_pid} project={}",
                                mode.as_str(),
                                repo_root.display()
                            ),
                        );
                        break guard;
                    }
                }
            }
        }
        if Instant::now() >= deadline {
            i18n::log(locale, "error_timeout", "");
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
    };

    if mode == QueueMode::Parallel
        && !live_args
            .iter()
            .any(|a| a == "--no-daemon" || a == "--daemon")
    {
        live_args.push("--no-daemon".into());
    }

    std::env::set_var("WINDOWS_GRADLE_QUEUE_HELD", "1");
    std::env::set_var("WINDOWS_GRADLE_QUEUE_MODE", mode.as_str());

    i18n::log(
        locale,
        "start_gradlew",
        &format!(
            "mode={} java={java_home} repo={}",
            mode.as_str(),
            repo_root.display()
        ),
    );

    let status = spawn_gradlew(&wrapper, &repo_root, &java_home, &live_args)?;
    let code = status.code().unwrap_or(1);
    i18n::log(locale, "gradlew_exit", &format!("exit={code}"));
    Ok(code)
}

fn spawn_gradlew(
    wrapper: &Path,
    repo_root: &Path,
    java_home: &str,
    gradle_args: &[String],
) -> anyhow::Result<ExitStatus> {
    let path = format!(
        "{java_home}\\bin;{}",
        std::env::var("PATH").unwrap_or_default()
    );
    let job = job::JobGuard::new()?;
    let mut child = Command::new("cmd.exe")
        .arg("/c")
        .arg(wrapper)
        .args(gradle_args)
        .current_dir(repo_root)
        .env("JAVA_HOME", java_home)
        .env("PATH", path)
        .env("WINDOWS_GRADLE_QUEUE_HELD", "1")
        .spawn()?;
    if let Err(err) = job.assign(&child) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(err);
    }
    let status = child.wait()?;
    drop(job);
    Ok(status)
}
