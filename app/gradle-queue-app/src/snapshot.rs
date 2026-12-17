//! 窗口快照：向本地 Broker 拉取实时调度快照，并合并 JDK 清单缓存。

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use gradle_queue::{
    client, collect_inventory, data_root, inspect_jdk, inspect_setup, merge_configured_home,
    JdkInfo, JobView, LaneView, QueueConfig, SetupStatus, SystemResources, DISPLAY_NAME,
};
use serde::Serialize;

const JDK_CACHE_TTL: Duration = Duration::from_secs(60);

struct CachedJdks {
    key: (Vec<String>, bool, String),
    loaded_at: Instant,
    jdks: Vec<JdkInfo>,
    java_home: Option<String>,
}

static JDK_CACHE: OnceLock<Mutex<Option<CachedJdks>>> = OnceLock::new();

fn jdk_cache() -> &'static Mutex<Option<CachedJdks>> {
    JDK_CACHE.get_or_init(|| Mutex::new(None))
}

pub fn invalidate_jdk_cache() {
    if let Ok(mut guard) = jdk_cache().lock() {
        *guard = None;
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub display_name: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    pub broker_pid: u32,
    pub config: QueueConfig,
    pub resources: SystemResources,
    pub used_weight: u32,
    pub effective_max_lanes: u32,
    pub lanes: Vec<LaneView>,
    pub jobs: Vec<JobView>,
    /// 设置里的 JAVA_HOME（合法 JDK 时才有值）。编译仍自动匹配。
    pub java_home: Option<String>,
    /// 本机扫描到的全部 JDK（设置页清单）。
    pub jdks: Vec<JdkInfo>,
    pub setup: SetupStatus,
    pub data_root: String,
    pub identity: Identity,
}

pub fn identity() -> Identity {
    Identity {
        display_name: DISPLAY_NAME.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

pub async fn load() -> Result<AppSnapshot, String> {
    let broker_snap = client::snapshot().await.map_err(|err| err.to_string())?;
    let config = broker_snap.config.clone();
    let cache_key = (
        config.jdk_roots.clone(),
        config.scan_well_known_jdks,
        config.java_home.clone(),
    );

    let cached = jdk_cache().lock().ok().and_then(|guard| {
        guard.as_ref().and_then(|entry| {
            if entry.key == cache_key && entry.loaded_at.elapsed() < JDK_CACHE_TTL {
                Some((entry.jdks.clone(), entry.java_home.clone()))
            } else {
                None
            }
        })
    });

    let (jdks, java_home) = if let Some(hit) = cached {
        hit
    } else {
        let roots = config.jdk_roots.clone();
        let well_known = config.scan_well_known_jdks;
        let cfg_java_home = config.java_home.clone();
        let (jdks, java_home) = tauri::async_runtime::spawn_blocking(move || {
            let mut jdks = collect_inventory(&roots, well_known);
            merge_configured_home(&mut jdks, &cfg_java_home);
            let java_home = if cfg_java_home.trim().is_empty() {
                None
            } else {
                inspect_jdk(std::path::Path::new(&cfg_java_home), "config:JAVA_HOME")
                    .map(|jdk| jdk.path)
            };
            (jdks, java_home)
        })
        .await
        .map_err(|err| err.to_string())?;

        if let Ok(mut guard) = jdk_cache().lock() {
            *guard = Some(CachedJdks {
                key: cache_key,
                loaded_at: Instant::now(),
                jdks: jdks.clone(),
                java_home: java_home.clone(),
            });
        }
        (jdks, java_home)
    };

    let setup = inspect_setup(config.guard_mode);

    Ok(AppSnapshot {
        broker_pid: broker_snap.broker_pid,
        config,
        resources: broker_snap.resources,
        used_weight: broker_snap.used_weight,
        effective_max_lanes: broker_snap.effective_max_lanes,
        lanes: broker_snap.lanes,
        jobs: broker_snap.jobs,
        java_home,
        jdks,
        setup,
        data_root: data_root().display().to_string(),
        identity: identity(),
    })
}
