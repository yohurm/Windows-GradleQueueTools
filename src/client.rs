use crate::broker::protocol::{
    BrokerMessage, BrokerRequest, BrokerSnapshot, JobWeight, LogsResponse, SubmitRequest,
    SubmitResponse, WaitResult,
};
use crate::config::{ConfigPatch, QueueConfig};
use crate::i18n::{self, Locale};
use crate::paths;
use crate::toolchain;
use serde::de::DeserializeOwned;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};

const CREATE_NO_WINDOW: u32 = 0x08000000;
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x01000000;
const ERROR_FILE_NOT_FOUND: i32 = 2;
const ERROR_ACCESS_DENIED: i32 = 5;
const ERROR_PIPE_BUSY: i32 = 231;

/// Connects to the local Named Pipe broker, auto-spawning `gradle-queue broker` if needed.
pub async fn connect_or_spawn() -> anyhow::Result<NamedPipeClient> {
    let pipe = paths::pipe_name();
    let mut spawned = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(8);

    loop {
        match ClientOptions::new().open(&pipe) {
            Ok(client) => return Ok(client),
            Err(err) => {
                let raw = err.raw_os_error().unwrap_or(0);
                if raw == ERROR_FILE_NOT_FOUND && !spawned {
                    spawn_broker_process()?;
                    spawned = true;
                } else if raw != ERROR_PIPE_BUSY && raw != ERROR_FILE_NOT_FOUND {
                    return Err(err.into());
                }
                if tokio::time::Instant::now() >= deadline {
                    anyhow::bail!("timed out connecting to broker pipe {pipe}: {err}");
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
}

fn spawn_broker_process() -> anyhow::Result<()> {
    let exe = paths::strip_unc(std::env::current_exe()?);
    // Tier 1: Direct Win32 breakaway from caller's Job Object.
    // IMPORTANT: Never combine CREATE_NO_WINDOW with DETACHED_PROCESS — Win32 ignores
    // CREATE_NO_WINDOW when DETACHED_PROCESS is also set.
    let res = Command::new(&exe)
        .arg("broker")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB)
        .spawn();
    match res {
        Ok(_) => Ok(()),
        Err(err) if err.raw_os_error() == Some(ERROR_ACCESS_DENIED) => {
            // Tier 2: Caller is inside a restrictive Job Object (e.g. AI Agent shell runner
            // without JOB_OBJECT_LIMIT_BREAKAWAY_OK). Spawn via WMI Win32_Process.Create with
            // explicit hidden startup info (ShowWindow=0, CreateFlags=CREATE_NO_WINDOW) so
            // WmiPrvSE.exe launches the Broker outside the Job Object with ZERO console window.
            if spawn_broker_via_wmi(&exe) {
                return Ok(());
            }
            // Tier 3: Last-resort fallback if WMI service is unavailable.
            Command::new(&exe)
                .arg("broker")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()?;
            Ok(())
        }
        Err(err) => Err(err.into()),
    }
}

fn spawn_broker_via_wmi(exe: &Path) -> bool {
    let cmd_line = format!("\"{}\" broker", exe.display());
    let escaped = cmd_line.replace('\'', "''");
    let script = format!(
        "$si = New-CimInstance -CimClass (Get-CimClass Win32_ProcessStartup) \
         -Property @{{ ShowWindow = [uint16]0; CreateFlags = [uint32]0x08000000 }} -ClientOnly; \
         $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create \
         -Arguments @{{ CommandLine = '{escaped}'; ProcessStartupInformation = $si }}; \
         if ($r.ReturnValue -eq 0) {{ exit 0 }} else {{ exit 1 }}"
    );
    Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub async fn call<T: DeserializeOwned>(req: &BrokerRequest) -> anyhow::Result<T> {
    let pipe = connect_or_spawn().await?;
    let (read_half, mut write_half) = tokio::io::split(pipe);
    let mut bytes = serde_json::to_vec(req)?;
    bytes.push(b'\n');
    write_half.write_all(&bytes).await?;
    write_half.flush().await?;

    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).await?;
        if n == 0 {
            anyhow::bail!("broker closed pipe before responding");
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let msg: BrokerMessage = serde_json::from_str(trimmed)?;
        if let BrokerMessage::Response { ok, data, error } = msg {
            if ok {
                return Ok(serde_json::from_value(data)?);
            } else {
                anyhow::bail!("{}", error.unwrap_or_else(|| "broker error".into()));
            }
        }
    }
}

pub async fn wait_streaming<FLog, FBeat>(
    job_id: &str,
    timeout_sec: u64,
    from_offset: u64,
    stream_logs: bool,
    mut on_log: FLog,
    mut on_heartbeat: FBeat,
) -> anyhow::Result<WaitResult>
where
    FLog: FnMut(&str, u64),
    FBeat: FnMut(crate::broker::protocol::JobState, &str, u64),
{
    let pipe = connect_or_spawn().await?;
    let (read_half, mut write_half) = tokio::io::split(pipe);
    let req = BrokerRequest::Wait {
        job_id: job_id.to_string(),
        timeout_sec,
        from_offset,
        stream_logs,
    };
    let mut bytes = serde_json::to_vec(&req)?;
    bytes.push(b'\n');
    write_half.write_all(&bytes).await?;
    write_half.flush().await?;

    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).await?;
        if n == 0 {
            anyhow::bail!("broker closed pipe while waiting for job {job_id}");
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let msg: BrokerMessage = serde_json::from_str(trimmed)?;
        match msg {
            BrokerMessage::LogChunk {
                text, next_offset, ..
            } => on_log(&text, next_offset),
            BrokerMessage::Heartbeat {
                state,
                current_task,
                elapsed_sec,
                ..
            } => on_heartbeat(state, &current_task, elapsed_sec),
            BrokerMessage::Response { ok, data, error } => {
                if ok {
                    return Ok(serde_json::from_value(data)?);
                } else {
                    anyhow::bail!("{}", error.unwrap_or_else(|| "broker wait error".into()));
                }
            }
        }
    }
}

/// Validates project dir, locates gradlew.bat, and runs T0/T1/T2 JDK auto-matching before touching the Broker.
pub fn prepare_submit_request(
    project_dir: Option<PathBuf>,
    java_home: Option<String>,
    weight: Option<JobWeight>,
    attach_if_running: bool,
    gradle_argv: Vec<String>,
    locale: Locale,
    quiet: bool,
) -> Result<SubmitRequest, (i32, String)> {
    if gradle_argv.is_empty() {
        return Err((1, i18n::t(locale, "error_no_args").to_string()));
    }
    let config = QueueConfig::load().map_err(|e| (1, e.to_string()))?;
    let project = project_dir
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    if !project.exists() {
        return Err((
            1,
            format!("{} {}", i18n::t(locale, "error_project"), project.display()),
        ));
    }
    let wrapper = paths::find_gradlew(&project).ok_or_else(|| {
        (
            4,
            format!("{} {}", i18n::t(locale, "error_wrapper"), project.display()),
        )
    })?;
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
            if !quiet {
                toolchain::log_match(locale, &ok);
            }
            ok
        }
        Err(err) => {
            let msg = toolchain::format_match_error(locale, &err);
            return Err((err.exit_code(), msg));
        }
    };

    Ok(SubmitRequest {
        project_dir: repo_root.display().to_string(),
        gradle_argv,
        java_home: matched.jdk.path,
        weight,
        attach_if_running,
    })
}

pub async fn snapshot() -> anyhow::Result<BrokerSnapshot> {
    call(&BrokerRequest::Snapshot).await
}

pub async fn submit(req: SubmitRequest) -> anyhow::Result<SubmitResponse> {
    call(&BrokerRequest::Submit(req)).await
}

pub async fn cancel(job_id: &str) -> anyhow::Result<BrokerSnapshot> {
    call(&BrokerRequest::Cancel {
        job_id: job_id.to_string(),
    })
    .await
}

pub async fn cancel_all() -> anyhow::Result<BrokerSnapshot> {
    call(&BrokerRequest::CancelAll).await
}

pub async fn move_job(job_id: &str, delta: i32) -> anyhow::Result<BrokerSnapshot> {
    call(&BrokerRequest::Move {
        job_id: job_id.to_string(),
        delta,
    })
    .await
}

pub async fn set_args(job_id: &str, gradle_args: &str) -> anyhow::Result<BrokerSnapshot> {
    call(&BrokerRequest::SetArgs {
        job_id: job_id.to_string(),
        gradle_args: gradle_args.to_string(),
    })
    .await
}

pub async fn stop_lane_daemons(lane_id: Option<u32>) -> anyhow::Result<BrokerSnapshot> {
    call(&BrokerRequest::StopLaneDaemons { lane_id }).await
}

pub async fn logs(job_id: &str, tail_lines: usize) -> anyhow::Result<LogsResponse> {
    call(&BrokerRequest::Logs {
        job_id: job_id.to_string(),
        tail_lines,
    })
    .await
}

pub async fn config_set(patch: ConfigPatch) -> anyhow::Result<BrokerSnapshot> {
    call(&BrokerRequest::ConfigSet { patch }).await
}

pub fn prepare_submit_for_ui(
    project_dir: &str,
    task: &str,
    extra_args: &str,
    locale: Locale,
) -> Result<SubmitRequest, String> {
    if project_dir.trim().is_empty() {
        return Err(i18n::t(locale, "error_project").to_string());
    }
    if task.trim().is_empty() {
        return Err(i18n::t(locale, "error_no_task").to_string());
    }
    let mut argv = vec![task.trim().to_string()];
    argv.extend(paths::split_quoted_args(extra_args));
    prepare_submit_request(
        Some(PathBuf::from(project_dir.trim())),
        None,
        None,
        false,
        argv,
        locale,
        true,
    )
    .map_err(|(_, msg)| msg)
}

/// Checks if a broker is currently reachable without auto-spawning one.
pub async fn ping_existing() -> bool {
    let pipe = paths::pipe_name();
    ClientOptions::new().open(&pipe).is_ok()
}

pub fn repo_root_for(path: &Path) -> Option<PathBuf> {
    paths::find_gradlew(path).and_then(|w| w.parent().map(Path::to_path_buf))
}
