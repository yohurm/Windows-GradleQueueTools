use crate::broker::protocol::JobState;
use crate::broker::scheduler::DispatchAssignment;
use crate::broker::BrokerState;
use crate::config::DaemonIsolation;
use crate::job::JobGuard;
use crate::paths;
use crate::stamp;
use crate::sys::{self, KernelLock};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::{broadcast, watch};
use windows_sys::Win32::Foundation::HANDLE;

const CREATE_NO_WINDOW: u32 = 0x08000000;
const STOP_DAEMON_TIMEOUT_SEC: u64 = 15;

pub async fn run_job(
    state: Arc<BrokerState>,
    assignment: DispatchAssignment,
    mut cancel_rx: watch::Receiver<bool>,
    log_tx: broadcast::Sender<(String, u64)>,
) {
    let job_id = assignment.job_id.clone();
    let lane_id = assignment.lane_id;
    let repo_root = Path::new(&assignment.project_dir).to_path_buf();

    let (cfg, resources, eff_lanes) = {
        let sched = state.sched.lock().unwrap();
        let res = sys::query_system_resources();
        let eff = sched.effective_max_lanes(res);
        (sched.config.clone(), res, eff)
    };
    let use_lane_daemon_dir = match cfg.daemon_isolation {
        DaemonIsolation::PerLane => true,
        DaemonIsolation::Shared => false,
        DaemonIsolation::Auto => eff_lanes > 1,
    };

    // OS-level project lock safety belt (in addition to in-memory project mutex).
    let _project_lock = match KernelLock::try_acquire(&paths::project_lock_path(&assignment.project_key)) {
        Ok(Some(lock)) => Some(lock),
        Ok(None) => {
            state.finish_job(
                &job_id,
                JobState::Failed,
                Some(1),
                false,
                Some("project kernel lock is already held by another process".into()),
            );
            return;
        }
        Err(err) => {
            state.finish_job(
                &job_id,
                JobState::Failed,
                Some(1),
                false,
                Some(format!("failed to acquire project lock: {err}")),
            );
            return;
        }
    };

    let wrapper = match paths::find_gradlew(&repo_root) {
        Some(w) => w,
        None => {
            state.finish_job(
                &job_id,
                JobState::Failed,
                Some(4),
                false,
                Some(format!("gradlew.bat not found in {}", repo_root.display())),
            );
            return;
        }
    };

    let daemon_dir = paths::lane_daemon_dir(lane_id);
    if let Err(err) = std::fs::create_dir_all(&daemon_dir) {
        state.finish_job(
            &job_id,
            JobState::Failed,
            Some(1),
            false,
            Some(format!("failed to create lane daemon dir: {err}")),
        );
        return;
    }

    let log_path = Path::new(&assignment.log_path);
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let log_file = match OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(log_path)
    {
        Ok(f) => Arc::new(Mutex::new(f)),
        Err(err) => {
            state.finish_job(
                &job_id,
                JobState::Failed,
                Some(1),
                false,
                Some(format!("failed to open job log file: {err}")),
            );
            return;
        }
    };

    // Capture workspace fingerprint before build (non-blocking via spawn_blocking).
    let fp_repo = repo_root.clone();
    let before_fp = tokio::task::spawn_blocking(move || sys::workspace_fingerprint(&fp_repo))
        .await
        .ok()
        .flatten();

    // Check if cancelled while waiting for fingerprint.
    if *cancel_rx.borrow() {
        state.finish_job(
            &job_id,
            JobState::Cancelled,
            Some(1),
            false,
            Some("cancelled before spawn".into()),
        );
        return;
    }

    // Build Gradle command: always inject broker token for Fail-Fast bypass guard.
    let mut cmd = Command::new(&wrapper);
    cmd.arg("-Dwindows.gradle.queue.broker=1");
    if use_lane_daemon_dir {
        cmd.arg(format!(
            "-Dorg.gradle.daemon.registry.base={}",
            daemon_dir.display()
        ));
    }

    let has_max_workers = assignment
        .gradle_argv
        .iter()
        .any(|a| a == "--max-workers" || a.starts_with("--max-workers="));
    if eff_lanes > 1 && !has_max_workers {
        let workers = (resources.cpu_cores / eff_lanes.max(1)).clamp(2, 8);
        cmd.arg(format!("--max-workers={workers}"));
    }

    cmd.args(&assignment.gradle_argv);
    cmd.current_dir(&repo_root);
    let path_env = format!(
        "{}\\bin;{}",
        assignment.java_home,
        std::env::var("PATH").unwrap_or_default()
    );
    cmd.env("JAVA_HOME", &assignment.java_home);
    cmd.env("PATH", path_env);
    if cfg.isolate_gradle_user_home {
        let lane_home = paths::lane_gradle_home_dir(lane_id);
        let _ = std::fs::create_dir_all(&lane_home);
        cmd.env("GRADLE_USER_HOME", &lane_home);
    }

    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    cmd.creation_flags(CREATE_NO_WINDOW);

    let job_guard = match JobGuard::new() {
        Ok(g) => g,
        Err(err) => {
            state.finish_job(
                &job_id,
                JobState::Failed,
                Some(1),
                false,
                Some(format!("JobGuard::new failed: {err}")),
            );
            return;
        }
    };

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            state.finish_job(
                &job_id,
                JobState::Failed,
                Some(1),
                false,
                Some(format!("failed to spawn gradlew.bat: {err}")),
            );
            return;
        }
    };

    if let Some(pid) = child.id() {
        state.set_job_pid(&job_id, pid);
    }
    if let Some(raw_handle) = child.raw_handle() {
        if let Err(err) = job_guard.assign_raw(raw_handle as HANDLE) {
            let _ = child.kill().await;
            let _ = child.wait().await;
            state.finish_job(
                &job_id,
                JobState::Failed,
                Some(1),
                false,
                Some(format!("failed to assign JobObject: {err}")),
            );
            return;
        }
    }

    let last_output_ms = Arc::new(AtomicU64::new(stamp::unix_millis() as u64));
    let log_offset = Arc::new(AtomicU64::new(0));

    let stdout_task = child.stdout.take().map(|out| {
        spawn_pipe_drainer(
            out,
            state.clone(),
            job_id.clone(),
            log_file.clone(),
            log_offset.clone(),
            last_output_ms.clone(),
            log_tx.clone(),
        )
    });
    let stderr_task = child.stderr.take().map(|err_stream| {
        spawn_pipe_drainer(
            err_stream,
            state.clone(),
            job_id.clone(),
            log_file.clone(),
            log_offset.clone(),
            last_output_ms.clone(),
            log_tx.clone(),
        )
    });

    let idle_limit_ms = cfg.idle_timeout_sec.saturating_mul(1000);
    let max_build_deadline =
        tokio::time::Instant::now() + Duration::from_secs(u64::from(cfg.max_build_minutes) * 60);
    let mut watchdog_tick = tokio::time::interval(Duration::from_secs(1));
    watchdog_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    enum Outcome {
        Exited(std::io::Result<std::process::ExitStatus>),
        Cancelled,
        Stalled,
        TimedOut,
    }

    let outcome = loop {
        if *cancel_rx.borrow() {
            break Outcome::Cancelled;
        }
        tokio::select! {
            res = child.wait() => {
                break Outcome::Exited(res);
            }
            changed = cancel_rx.changed() => {
                if changed.is_ok() && *cancel_rx.borrow() {
                    break Outcome::Cancelled;
                }
            }
            _ = watchdog_tick.tick() => {
                let now_ms = stamp::unix_millis() as u64;
                let last_ms = last_output_ms.load(Ordering::Relaxed);
                if now_ms.saturating_sub(last_ms) >= idle_limit_ms {
                    break Outcome::Stalled;
                }
                if tokio::time::Instant::now() >= max_build_deadline {
                    break Outcome::TimedOut;
                }
            }
        }
    };

    match outcome {
        Outcome::Exited(Ok(status)) => {
            if let Some(t) = stdout_task {
                let _ = t.await;
            }
            if let Some(t) = stderr_task {
                let _ = t.await;
            }
            drop(job_guard);

            let code = status.code().unwrap_or(1);
            let mut workspace_mutated = false;
            if code != 0 && before_fp.is_some() {
                let fp_repo2 = repo_root.clone();
                let after_fp =
                    tokio::task::spawn_blocking(move || sys::workspace_fingerprint(&fp_repo2))
                        .await
                        .ok()
                        .flatten();
                if before_fp != after_fp {
                    workspace_mutated = true;
                }
            }
            let final_state = if code == 0 {
                JobState::Succeeded
            } else {
                JobState::Failed
            };
            state.finish_job(&job_id, final_state, Some(code), workspace_mutated, None);
        }
        Outcome::Exited(Err(err)) => {
            job_guard.terminate();
            drop(job_guard);
            state.finish_job(
                &job_id,
                JobState::Failed,
                Some(1),
                false,
                Some(format!("child wait failed: {err}")),
            );
        }
        Outcome::Cancelled | Outcome::Stalled | Outcome::TimedOut => {
            let (final_state, reason) = match outcome {
                Outcome::Cancelled => (JobState::Cancelled, "cancelled by user".to_string()),
                Outcome::Stalled => (
                    JobState::Stalled,
                    format!("no output for {}s (watchdog)", cfg.idle_timeout_sec),
                ),
                Outcome::TimedOut => (
                    JobState::TimedOut,
                    format!("exceeded max build duration ({}m)", cfg.max_build_minutes),
                ),
                _ => unreachable!(),
            };

            // Transition to Draining: keeps project_key & lane locked until orphan daemon is stopped!
            state.mark_draining(&job_id);
            append_log_line(
                &log_file,
                &log_offset,
                &log_tx,
                &format!("\n[GradleQueue] Draining lane {lane_id}: {reason}\n"),
            );

            // 1. Explicitly terminate the Job Object (wrapper + active build tree) on abnormal abort.
            job_guard.terminate();
            drop(job_guard);
            let _ = child.wait().await;
            if let Some(t) = stdout_task {
                t.abort();
            }
            if let Some(t) = stderr_task {
                t.abort();
            }

            // 2. Cleanly stop this lane's Gradle daemon (when isolated) or project daemon.
            stop_lane_daemons(
                lane_id,
                use_lane_daemon_dir,
                Some(&wrapper),
                Some(&repo_root),
                Some(&assignment.java_home),
                cfg.isolate_gradle_user_home,
            )
            .await;

            state.finish_job(&job_id, final_state, Some(1), false, Some(reason));
        }
    }
}

/// Stops ONLY the Gradle Daemon(s) belonging to `lane_id` (isolated via `org.gradle.daemon.registry.base`).
/// Never touches other lanes or Android Studio daemons.
pub async fn stop_lane_daemons(
    lane_id: u32,
    use_lane_daemon_dir: bool,
    wrapper: Option<&Path>,
    repo_root: Option<&Path>,
    java_home: Option<&str>,
    isolate_gradle_user_home: bool,
) {
    let daemon_dir = paths::lane_daemon_dir(lane_id);
    let daemon_dir_str = daemon_dir.display().to_string();

    let mut clean_stop_ok = false;
    if let (Some(w), Some(repo), Some(jh)) = (wrapper, repo_root, java_home) {
        let mut stop_cmd = Command::new(w);
        stop_cmd.arg("-Dwindows.gradle.queue.broker=1");
        if use_lane_daemon_dir {
            stop_cmd.arg(format!("-Dorg.gradle.daemon.registry.base={daemon_dir_str}"));
        }
        stop_cmd
            .arg("--stop")
            .current_dir(repo)
            .env("JAVA_HOME", jh)
            .env(
                "PATH",
                format!("{jh}\\bin;{}", std::env::var("PATH").unwrap_or_default()),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        if isolate_gradle_user_home {
            stop_cmd.env("GRADLE_USER_HOME", paths::lane_gradle_home_dir(lane_id));
        }
        if let Ok(mut child) = stop_cmd.spawn() {
            match tokio::time::timeout(Duration::from_secs(STOP_DAEMON_TIMEOUT_SEC), child.wait())
                .await
            {
                Ok(Ok(status)) if status.success() => {
                    clean_stop_ok = true;
                }
                _ => {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                }
            }
        }
    }

    if !clean_stop_ok && use_lane_daemon_dir {
        let needle = daemon_dir_str.clone();
        let _ = tokio::task::spawn_blocking(move || sys::kill_java_matching_cmdline(&needle)).await;
    }
}

fn spawn_pipe_drainer<R: tokio::io::AsyncRead + Unpin + Send + 'static>(
    mut reader: R,
    state: Arc<BrokerState>,
    job_id: String,
    log_file: Arc<Mutex<std::fs::File>>,
    log_offset: Arc<AtomicU64>,
    last_output_ms: Arc<AtomicU64>,
    log_tx: broadcast::Sender<(String, u64)>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut buf = [0u8; 4096];
        let mut pending_line = String::new();
        loop {
            match reader.read(&mut buf).await {
                Ok(0) => break,
                Ok(n) => {
                    last_output_ms.store(stamp::unix_millis() as u64, Ordering::Relaxed);
                    let chunk = String::from_utf8_lossy(&buf[..n]).into_owned();
                    append_log_line(&log_file, &log_offset, &log_tx, &chunk);

                    // Parse Gradle "> Task :module:taskName" lines for real-time task progress.
                    pending_line.push_str(&chunk);
                    while let Some(pos) = pending_line.find('\n') {
                        let line = pending_line[..pos].trim().to_string();
                        pending_line.drain(..=pos);
                        if let Some(task) = parse_gradle_task_line(&line) {
                            state.set_current_task(&job_id, task);
                        }
                    }
                }
                Err(_) => break,
            }
        }
    })
}

fn append_log_line(
    log_file: &Arc<Mutex<std::fs::File>>,
    log_offset: &Arc<AtomicU64>,
    log_tx: &broadcast::Sender<(String, u64)>,
    chunk: &str,
) {
    let bytes = chunk.as_bytes();
    let next_offset = {
        let mut guard = log_file.lock().unwrap();
        let _ = guard.write_all(bytes);
        let _ = guard.flush();
        log_offset.fetch_add(bytes.len() as u64, Ordering::Relaxed) + bytes.len() as u64
    };
    let _ = log_tx.send((chunk.to_string(), next_offset));
}

fn parse_gradle_task_line(line: &str) -> Option<String> {
    let rest = line.strip_prefix("> Task ")?;
    let task = rest.split_whitespace().next()?;
    if task.starts_with(':') {
        Some(task.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gradle_task_progress_lines() {
        assert_eq!(
            parse_gradle_task_line("> Task :app:compileDebugKotlin UP-TO-DATE"),
            Some(":app:compileDebugKotlin".into())
        );
        assert_eq!(parse_gradle_task_line("BUILD SUCCESSFUL in 5s"), None);
    }
}
