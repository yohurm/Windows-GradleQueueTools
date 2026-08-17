use crate::config::{QueueConfig, QueueMode};
use crate::envjava;
use crate::hook;
use crate::i18n::{self, Locale};
use crate::lock;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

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

    let hook_on = hook::is_installed();
    let _guard = if hook_on {
        i18n::log(locale, "hook_skip", "");
        std::env::set_var("WINDOWS_GRADLE_QUEUE_MODE", mode.as_str());
        None
    } else {
        Some(lock::acquire(
            mode,
            &config,
            std::process::id(),
            &repo_root,
            locale,
        )?)
    };

    i18n::log(
        locale,
        "start_gradlew",
        &format!(
            "mode={} java={java_home} repo={}",
            mode.as_str(),
            repo_root.display()
        ),
    );

    let mut gradle_args = gradle_args;
    if mode == QueueMode::Parallel
        && !gradle_args.iter().any(|a| a == "--no-daemon" || a == "--daemon")
    {
        gradle_args.push("--no-daemon".into());
    }

    let status = spawn_gradlew(&wrapper, &repo_root, &java_home, &gradle_args)?;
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
    let status = Command::new("cmd.exe")
        .arg("/c")
        .arg(wrapper)
        .args(gradle_args)
        .current_dir(repo_root)
        .env("JAVA_HOME", java_home)
        .env("PATH", path)
        .status()?;
    Ok(status)
}
