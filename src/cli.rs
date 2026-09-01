use crate::{
    console::ensure_utf8_console, hook_installed, install_hook, invoke, queue::snapshot_queue,
    snapshot, stop_all_busy, stop_pid, stop_slot, t, uninstall_hook, Locale, QueueConfig,
    QueueMode, SlotStop,
};
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "gradle-queue")]
#[command(about = "Windows Gradle 队列 / Machine-local Gradle queue")]
struct Cli {
    /// zh | en
    #[arg(long, global = true)]
    locale: Option<String>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Queue then run this repo's gradlew.bat
    Run {
        #[arg(long)]
        mode: Option<String>,
        #[arg(short = 'p', long = "project-dir")]
        project_dir: Option<PathBuf>,
        #[arg(long = "java-home", help = "Pin a JDK for this run only (must be compatible)")]
        java_home: Option<String>,
        #[arg(long = "wait-minutes")]
        wait_minutes: Option<u32>,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        gradle_args: Vec<String>,
    },
    /// Stop the process tree occupying a slot
    Stop {
        #[arg(long)]
        slot: Option<u32>,
        #[arg(long)]
        pid: Option<u32>,
        #[arg(long)]
        all: bool,
    },
    Status,
    Config {
        #[arg(long = "max-parallel")]
        max_parallel: Option<u32>,
        #[arg(long = "wait-minutes")]
        wait_minutes: Option<u32>,
        #[arg(
            long = "java-home",
            help = "Save JAVA_HOME in config (not used as compile default)"
        )]
        java_home: Option<String>,
        #[arg(long = "jdk-root")]
        jdk_root: Option<String>,
        #[arg(long = "scan-well-known")]
        scan_well_known: Option<String>,
        #[arg(long)]
        mode: Option<String>,
        #[arg(long = "set-locale")]
        set_locale: Option<String>,
    },
    #[command(name = "install-hook")]
    InstallHook,
    #[command(name = "uninstall-hook")]
    UninstallHook,
}

fn resolve_locale(cli: Option<&str>) -> Locale {
    if let Some(raw) = cli {
        return Locale::parse(raw);
    }
    QueueConfig::load().map(|c| c.locale).unwrap_or_default()
}

pub fn main_cli() -> i32 {
    ensure_utf8_console();
    let cli = Cli::parse();
    let locale = resolve_locale(cli.locale.as_deref());
    match run(cli, locale) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("[GradleQueue] {err}");
            1
        }
    }
}

fn run(cli: Cli, locale: Locale) -> anyhow::Result<i32> {
    match cli.command {
        Commands::Run {
            mode,
            project_dir,
            java_home,
            wait_minutes,
            gradle_args,
        } => invoke(
            mode.map(|m| QueueMode::parse(&m)),
            project_dir,
            java_home,
            wait_minutes,
            gradle_args,
            Some(locale),
        ),
        Commands::Status => {
            let cfg = QueueConfig::load()?;
            let rows = snapshot(cfg.max_parallel)?;
            let busy = rows.iter().filter(|r| r.busy).count();
            println!(
                "[GradleQueue] {} {busy} / {}",
                t(locale, "status_slots_busy"),
                cfg.max_parallel
            );
            for row in rows {
                if row.busy {
                    println!(
                        "  {} {}  pid={}  {}={}  {}  {}  {}{}",
                        t(locale, "status_slot"),
                        row.index,
                        row.pid.unwrap_or(0),
                        t(locale, "status_mode"),
                        row.mode,
                        crate::shorten_project_path(&row.project_dir),
                        t(locale, "status_task"),
                        if row.current_task.is_empty() {
                            "—"
                        } else {
                            row.current_task.as_str()
                        },
                        if row.exe_name.is_empty() {
                            String::new()
                        } else if row.descendant_count > 0 {
                            format!(
                                "  {}  {} {}",
                                row.exe_name,
                                row.descendant_count,
                                t(locale, "status_children")
                            )
                        } else {
                            format!("  {}", row.exe_name)
                        }
                    );
                } else {
                    println!(
                        "  {} {}  {}",
                        t(locale, "status_slot"),
                        row.index,
                        t(locale, "status_free")
                    );
                }
            }
            let jobs = snapshot_queue()?;
            if jobs.is_empty() {
                println!("[GradleQueue] {}", t(locale, "status_queue_empty"));
            } else {
                println!(
                    "[GradleQueue] {} {}",
                    t(locale, "status_queue_header"),
                    jobs.len()
                );
                for job in &jobs {
                    let state = if job.is_running() {
                        t(locale, "status_job_running")
                    } else {
                        t(locale, "status_job_waiting")
                    };
                    println!(
                        "  {}  pid={}  {}  {}",
                        state,
                        job.pid,
                        crate::shorten_project_path(&job.project_dir),
                        if job.gradle_args.is_empty() {
                            "—"
                        } else {
                            job.gradle_args.as_str()
                        }
                    );
                }
            }
            println!(
                "[GradleQueue] {}",
                if hook_installed() {
                    t(locale, "status_hook_on")
                } else {
                    t(locale, "status_hook_off")
                }
            );
            Ok(0)
        }
        Commands::Stop { slot, pid, all } => {
            let cfg = QueueConfig::load()?;
            if all {
                let pids = stop_all_busy(cfg.max_parallel)?;
                if pids.is_empty() {
                    println!("[GradleQueue] {}", t(locale, "status_free"));
                } else {
                    println!(
                        "[GradleQueue] {}  pid={}",
                        t(locale, "status_cleaned"),
                        pids.iter()
                            .map(|p| p.to_string())
                            .collect::<Vec<_>>()
                            .join(",")
                    );
                }
            } else if let Some(index) = slot {
                match stop_slot(index, cfg.max_parallel)? {
                    SlotStop::Stopped { pid } => {
                        println!("[GradleQueue] {}  pid={pid}", t(locale, "status_cleaned"));
                        return Ok(0);
                    }
                    SlotStop::Free { index } => {
                        println!(
                            "[GradleQueue] {} {}  {}",
                            t(locale, "status_slot"),
                            index,
                            t(locale, "status_slot_free")
                        );
                        return Ok(1);
                    }
                    SlotStop::NotFound { index } => {
                        println!(
                            "[GradleQueue] {} {}  {}",
                            t(locale, "status_slot"),
                            index,
                            t(locale, "status_slot_not_found")
                        );
                        return Ok(1);
                    }
                }
            } else if let Some(pid) = pid {
                stop_pid(pid)?;
                println!("[GradleQueue] {}  pid={pid}", t(locale, "status_cleaned"));
            } else {
                anyhow::bail!("{}", t(locale, "error_stop_usage"));
            }
            Ok(0)
        }
        Commands::Config {
            max_parallel,
            wait_minutes,
            java_home,
            jdk_root,
            scan_well_known,
            mode,
            set_locale,
        } => {
            let mut cfg = QueueConfig::load()?;
            cfg.locale = locale;
            if let Some(v) = max_parallel {
                cfg.max_parallel = v.max(1);
            }
            if let Some(v) = wait_minutes {
                cfg.wait_minutes = v.max(1);
            }
            if let Some(ref v) = java_home {
                cfg.java_home = v.trim().to_string();
            }
            if let Some(ref v) = jdk_root {
                if !v.trim().is_empty() {
                    cfg.jdk_roots = vec![v.trim().to_string()];
                }
            }
            if let Some(ref v) = scan_well_known {
                cfg.scan_well_known_jdks = matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "1" | "true" | "yes" | "on"
                );
            }
            if let Some(ref v) = mode {
                cfg.default_mode = QueueMode::parse(v);
            }
            if let Some(ref v) = set_locale {
                cfg.locale = Locale::parse(v);
            }
            let changing = max_parallel.is_some()
                || wait_minutes.is_some()
                || java_home.is_some()
                || jdk_root.is_some()
                || scan_well_known.is_some()
                || mode.is_some()
                || set_locale.is_some();
            if changing {
                cfg.save()?;
                println!("[GradleQueue] {}", t(cfg.locale, "config_saved"));
            }
            println!("{}", serde_json::to_string_pretty(&cfg)?);
            Ok(0)
        }
        Commands::InstallHook => {
            install_hook(locale)?;
            Ok(0)
        }
        Commands::UninstallHook => {
            uninstall_hook(locale)?;
            Ok(0)
        }
    }
}
