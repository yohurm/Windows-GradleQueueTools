use crate::broker;
use crate::broker::protocol::{JobState, JobWeight};
use crate::client;
use crate::config::{ConfigPatch, DaemonIsolation, GuardMode, QueueConfig};
use crate::console::ensure_utf8_console;
use crate::i18n::{self, Locale};
use crate::paths;
use crate::setup;
use clap::{Parser, Subcommand};
use std::io::Write;
use std::path::PathBuf;

pub const EXIT_STILL_RUNNING: i32 = 124;

#[derive(Parser)]
#[command(name = "gradle-queue")]
#[command(about = "Windows Gradle 调度队列 / Machine-local Gradle Broker & Queue")]
struct Cli {
    /// zh | en
    #[arg(long, global = true)]
    locale: Option<String>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run the single-instance local Named Pipe broker (auto-spawned on demand)
    Broker,
    /// Submit a Gradle build asynchronously and return jobId immediately
    Submit {
        #[arg(short = 'p', long = "project-dir")]
        project_dir: Option<PathBuf>,
        #[arg(long = "java-home", help = "Pin a JDK for this build only (must be compatible)")]
        java_home: Option<String>,
        #[arg(long, help = "light | normal | heavy")]
        weight: Option<String>,
        #[arg(long, help = "Attach if an identical build is already running on this project")]
        attach: bool,
        #[arg(long, help = "Output machine-readable JSON")]
        json: bool,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        gradle_args: Vec<String>,
    },
    /// Wait for a submitted job (streams logs; exits 124 on timeout without cancelling the build)
    Wait {
        job_id: String,
        #[arg(long, default_value_t = 300, help = "Max seconds to wait (0 = unlimited)")]
        timeout: u64,
        #[arg(long, default_value_t = 0, help = "Log byte offset to resume streaming from")]
        offset: u64,
        #[arg(long = "no-logs", help = "Do not stream build stdout/stderr")]
        no_logs: bool,
        #[arg(long, help = "Output final WaitResult as JSON")]
        json: bool,
    },
    /// Submit and wait synchronously (disconnecting does NOT kill the build in the broker)
    Run {
        #[arg(short = 'p', long = "project-dir")]
        project_dir: Option<PathBuf>,
        #[arg(long = "java-home", help = "Pin a JDK for this run only (must be compatible)")]
        java_home: Option<String>,
        #[arg(long, help = "light | normal | heavy")]
        weight: Option<String>,
        #[arg(long, default_value_t = 0, help = "Max seconds to wait (0 = wait until finished)")]
        timeout: u64,
        #[arg(long, help = "Attach if an identical build is already running on this project")]
        attach: bool,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        gradle_args: Vec<String>,
    },
    /// Show broker lanes, memory admission status, and queued/recent jobs
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Print recent log lines for a job
    Logs {
        job_id: String,
        #[arg(long, default_value_t = 100)]
        tail: usize,
    },
    /// Cancel a queued or running job (running jobs drain & stop their lane's Gradle daemon)
    Cancel {
        job_id: Option<String>,
        #[arg(long)]
        all: bool,
    },
    /// Stop Gradle daemon(s) for a specific lane or all lanes
    #[command(name = "stop-daemons")]
    StopDaemons {
        #[arg(long)]
        lane: Option<u32>,
    },
    /// One-click local integration: sync Skills to all installed Agents, install Fail-Fast guard, clean legacy files
    Setup {
        #[arg(long = "guard-mode", help = "agentOnly (default) | strict | off")]
        guard_mode: Option<String>,
    },
    /// Remove Fail-Fast guard and all synced Agent Skills
    Teardown,
    /// View or update configuration (hot-reloads into running broker)
    Config {
        #[arg(long = "max-lanes", help = "0 = auto (1 on <=20GB RAM, 2 on >20GB), or 1..8")]
        max_lanes: Option<u32>,
        #[arg(long = "weight-budget")]
        weight_budget: Option<u32>,
        #[arg(long = "min-free-ram-mb")]
        min_free_ram_mb: Option<u64>,
        #[arg(long = "idle-timeout-sec")]
        idle_timeout_sec: Option<u64>,
        #[arg(long = "max-build-minutes")]
        max_build_minutes: Option<u32>,
        #[arg(long = "daemon-isolation", help = "auto | shared | perLane")]
        daemon_isolation: Option<String>,
        #[arg(long = "guard-mode", help = "agentOnly | strict | off")]
        guard_mode: Option<String>,
        #[arg(long = "isolate-gradle-user-home")]
        isolate_gradle_user_home: Option<String>,
        #[arg(long = "java-home")]
        java_home: Option<String>,
        #[arg(long = "jdk-root")]
        jdk_root: Option<String>,
        #[arg(long = "scan-well-known")]
        scan_well_known: Option<String>,
        #[arg(long = "set-locale")]
        set_locale: Option<String>,
    },
}

fn resolve_locale(cli: Option<&str>) -> Locale {
    if let Some(raw) = cli {
        return Locale::parse(raw);
    }
    QueueConfig::load().map(|c| c.locale).unwrap_or_default()
}

fn parse_bool_flag(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

pub fn main_cli() -> i32 {
    ensure_utf8_console();
    let cli = Cli::parse();
    let locale = resolve_locale(cli.locale.as_deref());
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            eprintln!("[GradleQueue] failed to start async runtime: {err}");
            return 1;
        }
    };
    match rt.block_on(dispatch(cli, locale)) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("[GradleQueue] {err}");
            1
        }
    }
}

async fn dispatch(cli: Cli, locale: Locale) -> anyhow::Result<i32> {
    match cli.command {
        Commands::Broker => {
            broker::run_broker().await?;
            Ok(0)
        }
        Commands::Submit {
            project_dir,
            java_home,
            weight,
            attach,
            json,
            gradle_args,
        } => {
            let parsed_weight = weight.as_deref().and_then(JobWeight::parse);
            let req = match client::prepare_submit_request(
                project_dir,
                java_home,
                parsed_weight,
                attach,
                gradle_args,
                locale,
                json,
            ) {
                Ok(r) => r,
                Err((code, msg)) => {
                    eprintln!("[GradleQueue] {msg}");
                    return Ok(code);
                }
            };
            let resp = client::submit(req).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&resp)?);
            } else {
                let key = if resp.coalesced {
                    "job_coalesced"
                } else {
                    "job_submitted"
                };
                i18n::log(
                    locale,
                    key,
                    &format!(
                        "jobId={} state={} weight={} pos={} log={}",
                        resp.job.id,
                        resp.job.state.as_str(),
                        resp.job.weight.as_str(),
                        resp.queue_position,
                        resp.job.log_path
                    ),
                );
            }
            Ok(0)
        }
        Commands::Wait {
            job_id,
            timeout,
            offset,
            no_logs,
            json,
        } => {
            let result = client::wait_streaming(
                &job_id,
                timeout,
                offset,
                !no_logs && !json,
                |chunk, _| {
                    let _ = std::io::stdout().write_all(chunk.as_bytes());
                    let _ = std::io::stdout().flush();
                },
                |state, task, elapsed| {
                    if !json {
                        let task_str = if task.is_empty() { "—" } else { task };
                        eprintln!(
                            "[GradleQueue] heartbeat jobId={job_id} state={} task={task_str} elapsed={elapsed}s",
                            state.as_str()
                        );
                    }
                },
            )
            .await?;

            if json {
                println!("{}", serde_json::to_string_pretty(&result)?);
            }
            Ok(finish_wait_exit_code(&result, locale, json))
        }
        Commands::Run {
            project_dir,
            java_home,
            weight,
            timeout,
            attach,
            gradle_args,
        } => {
            let parsed_weight = weight.as_deref().and_then(JobWeight::parse);
            let req = match client::prepare_submit_request(
                project_dir,
                java_home,
                parsed_weight,
                attach,
                gradle_args,
                locale,
                false,
            ) {
                Ok(r) => r,
                Err((code, msg)) => {
                    eprintln!("[GradleQueue] {msg}");
                    return Ok(code);
                }
            };
            let resp = client::submit(req).await?;
            let key = if resp.coalesced {
                "job_coalesced"
            } else {
                "job_submitted"
            };
            i18n::log(
                locale,
                key,
                &format!(
                    "jobId={} state={} weight={} project={}",
                    resp.job.id,
                    resp.job.state.as_str(),
                    resp.job.weight.as_str(),
                    resp.job.project_dir
                ),
            );
            let result = client::wait_streaming(
                &resp.job.id,
                timeout,
                0,
                true,
                |chunk, _| {
                    let _ = std::io::stdout().write_all(chunk.as_bytes());
                    let _ = std::io::stdout().flush();
                },
                |state, task, elapsed| {
                    let task_str = if task.is_empty() { "—" } else { task };
                    eprintln!(
                        "[GradleQueue] heartbeat jobId={} state={} task={task_str} elapsed={elapsed}s",
                        resp.job.id,
                        state.as_str()
                    );
                },
            )
            .await?;

            Ok(finish_wait_exit_code(&result, locale, false))
        }
        Commands::Status { json } => {
            let snap = client::snapshot().await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&snap)?);
                return Ok(0);
            }
            let busy = snap.lanes.iter().filter(|l| l.busy).count();
            println!(
                "[GradleQueue] brokerPid={} {} {busy}/{} (effective={}, weight={}/{}, freeRAM={}MB/{}MB, cpu={})",
                snap.broker_pid,
                i18n::t(locale, "status_lanes_busy"),
                snap.lanes.len(),
                snap.effective_max_lanes,
                snap.used_weight,
                snap.config.weight_budget,
                snap.resources.avail_ram_mb,
                snap.resources.total_ram_mb,
                snap.resources.cpu_cores
            );
            for lane in &snap.lanes {
                if lane.busy {
                    let state_tag = if lane.draining { "DRAINING" } else { "RUNNING" };
                    println!(
                        "  {} {}  [{state_tag}]  job={}  pid={}  {}  task={}",
                        i18n::t(locale, "status_lane"),
                        lane.id,
                        lane.job_id.as_deref().unwrap_or("—"),
                        lane.pid.unwrap_or(0),
                        paths::shorten_project_path(&lane.project_dir),
                        if lane.current_task.is_empty() {
                            "—"
                        } else {
                            lane.current_task.as_str()
                        }
                    );
                } else {
                    println!(
                        "  {} {}  {}",
                        i18n::t(locale, "status_lane"),
                        lane.id,
                        i18n::t(locale, "status_free")
                    );
                }
            }
            let queued: Vec<_> = snap
                .jobs
                .iter()
                .filter(|j| j.state == JobState::Queued)
                .collect();
            if queued.is_empty() {
                println!("[GradleQueue] {}", i18n::t(locale, "status_queue_empty"));
            } else {
                println!(
                    "[GradleQueue] {} {}",
                    i18n::t(locale, "status_queue_header"),
                    queued.len()
                );
                for job in queued {
                    println!(
                        "  {}  weight={}  coalesced={}  {}  {}",
                        job.id,
                        job.weight.as_str(),
                        job.coalesced_count,
                        paths::shorten_project_path(&job.project_dir),
                        job.gradle_args
                    );
                }
            }
            Ok(0)
        }
        Commands::Logs { job_id, tail } => {
            let resp = client::logs(&job_id, tail).await?;
            println!("{}", resp.content);
            Ok(0)
        }
        Commands::Cancel { job_id, all } => {
            if all {
                let _ = client::cancel_all().await?;
                i18n::log(locale, "job_cancelled", "all");
            } else if let Some(id) = job_id {
                let _ = client::cancel(&id).await?;
                i18n::log(locale, "job_cancelled", &id);
            } else {
                anyhow::bail!("specify <job_id> or --all");
            }
            Ok(0)
        }
        Commands::StopDaemons { lane } => {
            let _ = client::stop_lane_daemons(lane).await?;
            i18n::log(
                locale,
                "daemons_stopped",
                &lane
                    .map(|l| format!("lane={l}"))
                    .unwrap_or_else(|| "all".into()),
            );
            Ok(0)
        }
        Commands::Setup { guard_mode } => {
            let mut cfg = QueueConfig::load()?;
            let mode = guard_mode
                .as_deref()
                .and_then(GuardMode::parse)
                .unwrap_or(cfg.guard_mode);
            if mode != cfg.guard_mode {
                cfg.guard_mode = mode;
                cfg.save()?;
            }
            let report = setup::apply_setup(mode)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            Ok(0)
        }
        Commands::Teardown => {
            let mut cfg = QueueConfig::load()?;
            cfg.guard_mode = GuardMode::Off;
            cfg.save()?;
            let status = setup::teardown_setup()?;
            println!("{}", serde_json::to_string_pretty(&status)?);
            Ok(0)
        }
        Commands::Config {
            max_lanes,
            weight_budget,
            min_free_ram_mb,
            idle_timeout_sec,
            max_build_minutes,
            daemon_isolation,
            guard_mode,
            isolate_gradle_user_home,
            java_home,
            jdk_root,
            scan_well_known,
            set_locale,
        } => {
            let parsed_guard = guard_mode.as_deref().and_then(GuardMode::parse);
            let patch = ConfigPatch {
                max_lanes,
                weight_budget,
                min_free_ram_mb,
                idle_timeout_sec,
                max_build_minutes,
                broker_idle_exit_sec: None,
                daemon_isolation: daemon_isolation.as_deref().and_then(DaemonIsolation::parse),
                guard_mode: parsed_guard,
                isolate_gradle_user_home: isolate_gradle_user_home
                    .as_deref()
                    .map(parse_bool_flag),
                java_home: java_home.map(|s| s.trim().to_string()),
                jdk_roots: jdk_root
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .map(|s| vec![s]),
                scan_well_known_jdks: scan_well_known.as_deref().map(parse_bool_flag),
                locale: set_locale.as_deref().map(Locale::parse),
                theme: None,
                density: None,
            };
            let changing = patch.max_lanes.is_some()
                || patch.weight_budget.is_some()
                || patch.min_free_ram_mb.is_some()
                || patch.idle_timeout_sec.is_some()
                || patch.max_build_minutes.is_some()
                || patch.daemon_isolation.is_some()
                || patch.guard_mode.is_some()
                || patch.isolate_gradle_user_home.is_some()
                || patch.java_home.is_some()
                || patch.jdk_roots.is_some()
                || patch.scan_well_known_jdks.is_some()
                || patch.locale.is_some();

            let cfg = if changing {
                if client::ping_existing().await {
                    let snap = client::config_set(patch).await?;
                    i18n::log(snap.config.locale, "config_saved", "");
                    snap.config
                } else {
                    let current = QueueConfig::load()?;
                    let updated = current.apply_patch(patch);
                    updated.save()?;
                    if let Some(m) = parsed_guard {
                        let _ = setup::sync_guard_script(m);
                    }
                    i18n::log(updated.locale, "config_saved", "");
                    updated
                }
            } else {
                QueueConfig::load()?
            };
            println!("{}", serde_json::to_string_pretty(&cfg)?);
            Ok(0)
        }
    }
}

fn finish_wait_exit_code(
    result: &crate::broker::protocol::WaitResult,
    locale: Locale,
    json: bool,
) -> i32 {
    if !result.finished {
        if !json {
            i18n::log(
                locale,
                "job_still_running",
                &format!(
                    "jobId={} state={} nextOffset={}",
                    result.job.id,
                    result.job.state.as_str(),
                    result.next_offset
                ),
            );
        }
        return EXIT_STILL_RUNNING;
    }
    if !json {
        if result.job.workspace_mutated {
            i18n::log(locale, "workspace_mutated", &result.job.project_dir);
        }
        match result.job.state {
            JobState::Succeeded | JobState::Failed => {
                i18n::log(
                    locale,
                    "job_finished",
                    &format!(
                        "jobId={} state={} exit={}",
                        result.job.id,
                        result.job.state.as_str(),
                        result.job.exit_code.unwrap_or(1)
                    ),
                );
            }
            JobState::Cancelled => i18n::log(locale, "job_cancelled", &result.job.id),
            JobState::Stalled => i18n::log(locale, "job_stalled", &result.job.id),
            JobState::TimedOut => i18n::log(locale, "job_timed_out", &result.job.id),
            _ => {}
        }
    }
    match result.job.state {
        JobState::Succeeded => 0,
        JobState::Failed => result.job.exit_code.unwrap_or(1),
        _ => 1,
    }
}
