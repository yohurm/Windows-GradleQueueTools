pub mod protocol;
pub mod runner;
pub mod scheduler;

use crate::broker::protocol::{
    BrokerMessage, BrokerRequest, BrokerSnapshot, JobState, LogsResponse, WaitResult,
};
use crate::broker::scheduler::Scheduler;
use crate::config::QueueConfig;
use crate::paths;
use crate::stamp;
use crate::sys::{self, KernelLock};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use tokio::sync::{broadcast, watch};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrokerMeta {
    pub pid: u32,
    pub pipe_name: String,
    pub started_utc: String,
    pub protocol_version: u32,
}

pub struct BrokerState {
    pub sched: Mutex<Scheduler>,
    cancel_senders: Mutex<HashMap<String, watch::Sender<bool>>>,
    log_channels: Mutex<HashMap<String, broadcast::Sender<(String, u64)>>>,
    state_notify: broadcast::Sender<()>,
    active_clients: AtomicUsize,
    last_activity_ms: AtomicU64,
    shutdown_tx: watch::Sender<bool>,
}

impl BrokerState {
    fn new(config: QueueConfig, total_ram_mb: u64, shutdown_tx: watch::Sender<bool>) -> Self {
        let (state_notify, _) = broadcast::channel(256);
        Self {
            sched: Mutex::new(Scheduler::new(config, total_ram_mb)),
            cancel_senders: Mutex::new(HashMap::new()),
            log_channels: Mutex::new(HashMap::new()),
            state_notify,
            active_clients: AtomicUsize::new(0),
            last_activity_ms: AtomicU64::new(stamp::unix_millis() as u64),
            shutdown_tx,
        }
    }

    pub fn touch(&self) {
        self.last_activity_ms
            .store(stamp::unix_millis() as u64, Ordering::Relaxed);
    }

    pub fn set_job_pid(&self, job_id: &str, pid: u32) {
        self.sched.lock().unwrap().set_job_pid(job_id, pid);
        let _ = self.state_notify.send(());
    }

    pub fn set_current_task(&self, job_id: &str, task: String) {
        self.sched.lock().unwrap().set_current_task(job_id, task);
        let _ = self.state_notify.send(());
    }

    pub fn mark_draining(&self, job_id: &str) {
        self.sched.lock().unwrap().mark_draining(job_id);
        let _ = self.state_notify.send(());
    }

    pub fn finish_job(
        self: &Arc<Self>,
        job_id: &str,
        final_state: JobState,
        exit_code: Option<i32>,
        workspace_mutated: bool,
        error: Option<String>,
    ) {
        self.touch();
        {
            let mut sched = self.sched.lock().unwrap();
            sched.complete_job(job_id, final_state, exit_code, workspace_mutated, error);
        }
        self.cancel_senders.lock().unwrap().remove(job_id);
        self.log_channels.lock().unwrap().remove(job_id);
        let _ = self.state_notify.send(());
        self.dispatch_ready();
    }

    pub fn dispatch_ready(self: &Arc<Self>) {
        let resources = sys::query_system_resources();
        let assignments = self.sched.lock().unwrap().dispatch_ready(resources);
        if assignments.is_empty() {
            return;
        }
        let _ = self.state_notify.send(());
        for assignment in assignments {
            let (cancel_tx, cancel_rx) = watch::channel(false);
            let (log_tx, _) = broadcast::channel(512);
            self.cancel_senders
                .lock()
                .unwrap()
                .insert(assignment.job_id.clone(), cancel_tx);
            self.log_channels
                .lock()
                .unwrap()
                .insert(assignment.job_id.clone(), log_tx.clone());
            let state = self.clone();
            tokio::spawn(async move {
                runner::run_job(state, assignment, cancel_rx, log_tx).await;
            });
        }
    }

    pub fn snapshot(&self) -> BrokerSnapshot {
        let resources = sys::query_system_resources();
        self.sched.lock().unwrap().snapshot(resources)
    }
}

/// Runs the single-instance Local Broker over Windows Named Pipe until idle timeout or Shutdown.
pub async fn run_broker() -> anyhow::Result<()> {
    let lock_path = paths::broker_lock_path();
    let Some(_broker_lock) = KernelLock::try_acquire(&lock_path)? else {
        // Another broker instance is already running.
        return Ok(());
    };

    let config = QueueConfig::load()?;
    let pipe_name = paths::pipe_name();

    // Prune old job logs beyond the latest 60 files (healthy Gradle Daemons stay warm across broker restarts).
    cleanup_old_job_logs(60);

    let meta = BrokerMeta {
        pid: std::process::id(),
        pipe_name: pipe_name.clone(),
        started_utc: stamp::utc_now(),
        protocol_version: 2,
    };
    let _ = paths::atomic_write(
        &paths::broker_meta_path(),
        &serde_json::to_vec_pretty(&meta).unwrap_or_default(),
    );

    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
    let total_ram_mb = sys::query_system_resources().total_ram_mb;
    let state = Arc::new(BrokerState::new(config, total_ram_mb, shutdown_tx));

    // Periodic idle auto-exit + dispatch tick (in case RAM frees up while jobs are queued).
    let idle_state = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(5));
        loop {
            tick.tick().await;
            let (has_work, idle_limit_sec) = {
                let sched = idle_state.sched.lock().unwrap();
                (sched.has_pending_or_active(), sched.config.broker_idle_exit_sec)
            };
            if has_work {
                // Re-try dispatch in case RAM became available.
                idle_state.dispatch_ready();
                idle_state.touch();
                continue;
            }
            if idle_state.active_clients.load(Ordering::Relaxed) > 0 {
                idle_state.touch();
                continue;
            }
            let now_ms = stamp::unix_millis() as u64;
            let last_ms = idle_state.last_activity_ms.load(Ordering::Relaxed);
            if now_ms.saturating_sub(last_ms) >= idle_limit_sec.saturating_mul(1000) {
                let _ = idle_state.shutdown_tx.send(true);
                break;
            }
        }
    });

    let mut server = ServerOptions::new()
        .first_pipe_instance(true)
        .create(&pipe_name)?;

    loop {
        tokio::select! {
            res = server.connect() => {
                res?;
                let connected = server;
                // Immediately create the next pipe instance before spawning the handler so no client gets missed.
                server = ServerOptions::new().create(&pipe_name)?;
                let client_state = state.clone();
                tokio::spawn(async move {
                    client_state.active_clients.fetch_add(1, Ordering::Relaxed);
                    client_state.touch();
                    let _ = handle_client(client_state.clone(), connected).await;
                    client_state.active_clients.fetch_sub(1, Ordering::Relaxed);
                    client_state.touch();
                });
            }
            changed = shutdown_rx.changed() => {
                if changed.is_ok() && *shutdown_rx.borrow() {
                    break;
                }
            }
        }
    }

    let _ = std::fs::remove_file(paths::broker_meta_path());
    Ok(())
}

async fn handle_client(state: Arc<BrokerState>, pipe: NamedPipeServer) -> anyhow::Result<()> {
    let (read_half, mut write_half) = tokio::io::split(pipe);
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();

    loop {
        line.clear();
        let n = reader.read_line(&mut line).await?;
        if n == 0 {
            break;
        }
        state.touch();
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: BrokerRequest = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(err) => {
                send_msg(&mut write_half, &BrokerMessage::err(format!("invalid request: {err}"))).await?;
                continue;
            }
        };

        match req {
            BrokerRequest::Ping => {
                send_msg(&mut write_half, &BrokerMessage::ok(&serde_json::json!({ "pong": true, "pid": std::process::id() }))).await?;
            }
            BrokerRequest::Snapshot => {
                let snap = state.snapshot();
                send_msg(&mut write_half, &BrokerMessage::ok(&snap)).await?;
            }
            BrokerRequest::Submit(submit_req) => {
                let resp = state.sched.lock().unwrap().submit(submit_req);
                let _ = state.state_notify.send(());
                state.dispatch_ready();
                send_msg(&mut write_half, &BrokerMessage::ok(&resp)).await?;
            }
            BrokerRequest::Wait {
                job_id,
                timeout_sec,
                from_offset,
                stream_logs,
            } => {
                handle_wait(
                    &state,
                    &mut write_half,
                    &job_id,
                    timeout_sec,
                    from_offset,
                    stream_logs,
                )
                .await?;
            }
            BrokerRequest::Cancel { job_id } => {
                let res = state.sched.lock().unwrap().cancel_job(&job_id);
                match res {
                    Ok(Some(active_id)) => {
                        if let Some(tx) = state.cancel_senders.lock().unwrap().get(&active_id) {
                            let _ = tx.send(true);
                        }
                        let _ = state.state_notify.send(());
                        let snap = state.snapshot();
                        send_msg(&mut write_half, &BrokerMessage::ok(&snap)).await?;
                    }
                    Ok(None) => {
                        let _ = state.state_notify.send(());
                        let snap = state.snapshot();
                        send_msg(&mut write_half, &BrokerMessage::ok(&snap)).await?;
                    }
                    Err(msg) => {
                        send_msg(&mut write_half, &BrokerMessage::err(msg)).await?;
                    }
                }
            }
            BrokerRequest::CancelAll => {
                let active_ids = state.sched.lock().unwrap().cancel_all();
                {
                    let senders = state.cancel_senders.lock().unwrap();
                    for id in active_ids {
                        if let Some(tx) = senders.get(&id) {
                            let _ = tx.send(true);
                        }
                    }
                }
                let _ = state.state_notify.send(());
                let snap = state.snapshot();
                send_msg(&mut write_half, &BrokerMessage::ok(&snap)).await?;
            }
            BrokerRequest::Move { job_id, delta } => {
                let _ = state.sched.lock().unwrap().move_queued(&job_id, delta);
                let _ = state.state_notify.send(());
                let snap = state.snapshot();
                send_msg(&mut write_half, &BrokerMessage::ok(&snap)).await?;
            }
            BrokerRequest::SetArgs {
                job_id,
                gradle_args,
            } => {
                let _ = state
                    .sched
                    .lock()
                    .unwrap()
                    .set_queued_args(&job_id, &gradle_args);
                let _ = state.state_notify.send(());
                let snap = state.snapshot();
                send_msg(&mut write_half, &BrokerMessage::ok(&snap)).await?;
            }
            BrokerRequest::StopLaneDaemons { lane_id } => {
                let res = sys::query_system_resources();
                let (resolved_lanes, isolate) = {
                    let s = state.sched.lock().unwrap();
                    (
                        s.config.resolved_max_lanes(res.total_ram_mb),
                        s.config.isolate_gradle_user_home,
                    )
                };
                let targets: Vec<u32> = match lane_id {
                    Some(id) => vec![id],
                    None => (0..resolved_lanes).collect(),
                };
                for lid in targets {
                    runner::stop_lane_daemons(lid, true, None, None, None, isolate).await;
                }
                let snap = state.snapshot();
                send_msg(&mut write_half, &BrokerMessage::ok(&snap)).await?;
            }
            BrokerRequest::Logs { job_id, tail_lines } => {
                let log_path = state
                    .sched
                    .lock()
                    .unwrap()
                    .get_job(&job_id)
                    .map(|j| j.log_path)
                    .unwrap_or_else(|| paths::job_log_path(&job_id).display().to_string());
                let content = read_tail_lines(Path::new(&log_path), tail_lines);
                let resp = LogsResponse {
                    job_id,
                    log_path,
                    content,
                };
                send_msg(&mut write_half, &BrokerMessage::ok(&resp)).await?;
            }
            BrokerRequest::ConfigSet { patch } => {
                let guard_changed = patch.guard_mode;
                let total_ram_mb = sys::query_system_resources().total_ram_mb;
                let updated = {
                    let current = state.sched.lock().unwrap().config.clone();
                    let updated = current.apply_patch(patch);
                    if let Err(err) = updated.save() {
                        send_msg(&mut write_half, &BrokerMessage::err(err.to_string())).await?;
                        continue;
                    }
                    state
                        .sched
                        .lock()
                        .unwrap()
                        .update_config(updated.clone(), total_ram_mb);
                    updated
                };
                if let Some(mode) = guard_changed {
                    let _ = crate::setup::sync_guard_script(mode);
                }
                let _ = updated;
                state.dispatch_ready();
                let _ = state.state_notify.send(());
                let snap = state.snapshot();
                send_msg(&mut write_half, &BrokerMessage::ok(&snap)).await?;
            }
            BrokerRequest::Shutdown => {
                let _ = state.shutdown_tx.send(true);
                send_msg(&mut write_half, &BrokerMessage::ok(&serde_json::json!({ "shuttingDown": true }))).await?;
                break;
            }
        }
    }
    Ok(())
}

async fn handle_wait<W: tokio::io::AsyncWrite + Unpin>(
    state: &Arc<BrokerState>,
    write_half: &mut W,
    job_id: &str,
    timeout_sec: u64,
    mut offset: u64,
    stream_logs: bool,
) -> anyhow::Result<()> {
    let Some(initial_job) = state.sched.lock().unwrap().get_job(job_id) else {
        send_msg(write_half, &BrokerMessage::err(format!("job not found: {job_id}"))).await?;
        return Ok(());
    };
    let log_path = initial_job.log_path.clone();

    let mut state_rx = state.state_notify.subscribe();
    let mut log_rx = state
        .log_channels
        .lock()
        .unwrap()
        .get(job_id)
        .map(|tx| tx.subscribe());

    // Catch up any log bytes already written to disk.
    if stream_logs {
        if let Some((chunk, next)) = read_file_from_offset(Path::new(&log_path), offset) {
            offset = next;
            if !chunk.is_empty() {
                send_msg(
                    write_half,
                    &BrokerMessage::LogChunk {
                        job_id: job_id.to_string(),
                        text: chunk,
                        next_offset: offset,
                    },
                )
                .await?;
            }
        }
    }

    if initial_job.state.is_terminal() {
        let res = WaitResult {
            job: initial_job,
            finished: true,
            next_offset: offset,
        };
        send_msg(write_half, &BrokerMessage::ok(&res)).await?;
        return Ok(());
    }

    let deadline = if timeout_sec == 0 {
        None
    } else {
        Some(tokio::time::Instant::now() + Duration::from_secs(timeout_sec))
    };
    let mut heartbeat = tokio::time::interval(Duration::from_secs(15));
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    heartbeat.tick().await; // consume immediate first tick

    loop {
        if log_rx.is_none() {
            log_rx = state
                .log_channels
                .lock()
                .unwrap()
                .get(job_id)
                .map(|tx| tx.subscribe());
        }

        let sleep_fut = async {
            if let Some(dl) = deadline {
                tokio::time::sleep_until(dl).await;
            } else {
                std::future::pending::<()>().await;
            }
        };

        tokio::select! {
            _ = sleep_fut => {
                if stream_logs {
                    if let Some((chunk, next)) = read_file_from_offset(Path::new(&log_path), offset) {
                        offset = next;
                        if !chunk.is_empty() {
                            send_msg(write_half, &BrokerMessage::LogChunk {
                                job_id: job_id.to_string(),
                                text: chunk,
                                next_offset: offset,
                            }).await?;
                        }
                    }
                }
                let job = state.sched.lock().unwrap().get_job(job_id).unwrap_or(initial_job);
                let finished = job.state.is_terminal();
                let res = WaitResult { job, finished, next_offset: offset };
                send_msg(write_half, &BrokerMessage::ok(&res)).await?;
                return Ok(());
            }
            _ = heartbeat.tick() => {
                let (job_opt, elapsed_sec) = {
                    let s = state.sched.lock().unwrap();
                    (s.get_job(job_id), s.job_elapsed_sec(job_id))
                };
                if let Some(job) = job_opt {
                    if job.state.is_terminal() {
                        if stream_logs {
                            if let Some((chunk, next)) = read_file_from_offset(Path::new(&log_path), offset) {
                                offset = next;
                                if !chunk.is_empty() {
                                    send_msg(write_half, &BrokerMessage::LogChunk {
                                        job_id: job_id.to_string(),
                                        text: chunk,
                                        next_offset: offset,
                                    }).await?;
                                }
                            }
                        }
                        let res = WaitResult { job, finished: true, next_offset: offset };
                        send_msg(write_half, &BrokerMessage::ok(&res)).await?;
                        return Ok(());
                    }
                    send_msg(write_half, &BrokerMessage::Heartbeat {
                        job_id: job_id.to_string(),
                        state: job.state,
                        current_task: job.current_task,
                        elapsed_sec,
                    }).await?;
                }
            }
            _ = state_rx.recv() => {
                let job_opt = state.sched.lock().unwrap().get_job(job_id);
                if let Some(job) = job_opt {
                    if job.state.is_terminal() {
                        if stream_logs {
                            if let Some((chunk, next)) = read_file_from_offset(Path::new(&log_path), offset) {
                                offset = next;
                                if !chunk.is_empty() {
                                    send_msg(write_half, &BrokerMessage::LogChunk {
                                        job_id: job_id.to_string(),
                                        text: chunk,
                                        next_offset: offset,
                                    }).await?;
                                }
                            }
                        }
                        let res = WaitResult { job, finished: true, next_offset: offset };
                        send_msg(write_half, &BrokerMessage::ok(&res)).await?;
                        return Ok(());
                    }
                }
            }
            msg = async {
                match log_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            } => {
                match msg {
                    Ok((text, next_off)) => {
                        if next_off > offset {
                            offset = next_off;
                            if stream_logs {
                                send_msg(write_half, &BrokerMessage::LogChunk {
                                    job_id: job_id.to_string(),
                                    text,
                                    next_offset: offset,
                                }).await?;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        if stream_logs {
                            if let Some((chunk, next)) = read_file_from_offset(Path::new(&log_path), offset) {
                                offset = next;
                                if !chunk.is_empty() {
                                    send_msg(write_half, &BrokerMessage::LogChunk {
                                        job_id: job_id.to_string(),
                                        text: chunk,
                                        next_offset: offset,
                                    }).await?;
                                }
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => {
                        log_rx = None;
                    }
                }
            }
        }
    }
}

async fn send_msg<W: tokio::io::AsyncWrite + Unpin>(
    write_half: &mut W,
    msg: &BrokerMessage,
) -> anyhow::Result<()> {
    let mut bytes = serde_json::to_vec(msg)?;
    bytes.push(b'\n');
    write_half.write_all(&bytes).await?;
    write_half.flush().await?;
    Ok(())
}

fn read_file_from_offset(path: &Path, offset: u64) -> Option<(String, u64)> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len <= offset {
        return Some((String::new(), offset));
    }
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut buf = Vec::with_capacity((len - offset).min(1024 * 1024) as usize);
    file.read_to_end(&mut buf).ok()?;
    let next = offset + buf.len() as u64;
    Some((String::from_utf8_lossy(&buf).into_owned(), next))
}

fn read_tail_lines(path: &Path, tail_lines: usize) -> String {
    let Ok(text) = std::fs::read_to_string(path) else {
        return String::new();
    };
    if tail_lines == 0 {
        return text;
    }
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(tail_lines);
    lines[start..].join("\n")
}

fn cleanup_old_job_logs(keep: usize) {
    let dir = paths::jobs_root();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, std::path::PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let p = e.path();
            let modified = e.metadata().ok()?.modified().ok()?;
            Some((modified, p))
        })
        .collect();
    if files.len() <= keep {
        return;
    }
    files.sort_by_key(|(t, _)| *t);
    let drop_count = files.len() - keep;
    for (_, path) in files.into_iter().take(drop_count) {
        let _ = std::fs::remove_file(path);
    }
}
