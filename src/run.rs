use crate::config::{QueueConfig, QueueMode};
use crate::i18n::{self, Locale};
use crate::job;
use crate::lock;
use crate::queue::{self, QueuePoll};
use crate::toolchain;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x08000000;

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
    java_home: Option<String>,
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
    let wrapper = match find_gradlew(&project) {
        Some(p) => p,
        None => {
            i18n::log(locale, "error_wrapper", &project.display().to_string());
            return Ok(4);
        }
    };
    let repo_root = wrapper.parent().unwrap_or(&project).to_path_buf();
    let pin = java_home
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let matched = match toolchain::resolve_toolchain(
        &repo_root,
        &config.jdk_roots,
        config.scan_well_known_jdks,
        Some(config.java_home.as_str()),
        pin,
    ) {
        Ok(ok) => {
            toolchain::log_match(locale, &ok);
            ok
        }
        Err(err) => {
            toolchain::log_match_error(locale, &err);
            return Ok(err.exit_code());
        }
    };
    let java_home = matched.jdk.path.clone();

    let ticket = queue::register(&repo_root, &gradle_args, mode)?;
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
                gradle_argv,
            } => {
                if !gradle_argv.is_empty() {
                    live_args = gradle_argv;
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
                        queue::mark_running(ticket.id(), &live_args.join(" "))?;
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

    i18n::log(
        locale,
        "start_gradlew",
        &format!(
            "mode={} java={java_home} repo={} args={}",
            mode.as_str(),
            repo_root.display(),
            live_args.join(" ")
        ),
    );

    let status = spawn_gradlew(&wrapper, &repo_root, &java_home, mode, &live_args)?;
    let code = status.code().unwrap_or(1);
    i18n::log(locale, "gradlew_exit", &format!("exit={code}"));
    Ok(code)
}

fn spawn_gradlew(
    wrapper: &Path,
    repo_root: &Path,
    java_home: &str,
    mode: QueueMode,
    gradle_args: &[String],
) -> anyhow::Result<ExitStatus> {
    let path = format!(
        "{java_home}\\bin;{}",
        std::env::var("PATH").unwrap_or_default()
    );
    let mut command = Command::new(wrapper);
    // 通过本次构建专属的 -D startParameter 传递 held/mode，
    // 既能穿透已存活的 Gradle Daemon（System.getenv 看不到新环境变量），
    // 又不会污染新启动 Daemon 的常驻进程环境。
    command
        .arg("-Dwindows.gradle.queue.held=1")
        .arg(format!("-Dwindows.gradle.queue.mode={}", mode.as_str()))
        .args(gradle_args)
        .current_dir(repo_root)
        .env("JAVA_HOME", java_home)
        .env("PATH", path)
        .env_remove("WINDOWS_GRADLE_QUEUE_HELD")
        .env_remove("WINDOWS_GRADLE_QUEUE_SKIP");
    spawn_and_wait(command)
}

fn spawn_and_wait(mut command: Command) -> anyhow::Result<ExitStatus> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .creation_flags(CREATE_NO_WINDOW);
    let job = job::JobGuard::new()?;
    let mut child = command.spawn()?;
    if let Err(err) = job.assign(&child) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(err);
    }
    let status = child.wait()?;
    drop(job);
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Instant;

    #[test]
    fn spawn_waits_for_wrapper_and_keeps_args() {
        let dir = std::env::temp_dir().join(format!(
            "gq-spawn-{}-{}",
            std::process::id(),
            stamp_millis()
        ));
        fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("marker.txt");
        let bat = dir.join("gradlew.bat");
        fs::write(
            &bat,
            format!(
                "@echo off\r\n> \"{}\" echo %*\r\nping -n 4 127.0.0.1 >nul\r\nexit /b 42\r\n",
                marker.display()
            ),
        )
        .unwrap();
        let t0 = Instant::now();
        let status = spawn_gradlew(
            &bat,
            &dir,
            r"C:\Windows",
            QueueMode::Serial,
            &[":app:installDebug".into(), "--console=plain".into()],
        )
        .unwrap();
        let elapsed = t0.elapsed();
        let body = fs::read_to_string(&marker).unwrap_or_default();
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(status.code(), Some(42));
        assert!(
            elapsed.as_millis() >= 2000,
            "wrapper returned too fast: {elapsed:?}"
        );
        assert!(
            body.contains("-Dwindows.gradle.queue.held=1")
                && body.contains(":app:installDebug")
                && body.contains("--console=plain"),
            "wrapper lost args: {body:?}"
        );
    }

    fn stamp_millis() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    }
}
