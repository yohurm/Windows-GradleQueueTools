//! 窗口快照：把 L0/L1 读模型拼成 IPC 传输结构。commands 只转发本模块。

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use gradle_queue::{
    collect_inventory, hook_installed, hook_path, inspect_jdk, merge_configured_home, slot_root,
    snapshot, snapshot_queue, JdkInfo, QueueConfig, QueueItem, SlotView, DISPLAY_NAME,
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
    pub config: QueueConfig,
    pub slots: Vec<SlotView>,
    pub jobs: Vec<QueueItem>,
    pub hook_installed: bool,
    pub hook_path: String,
    /// 设置里的 JAVA_HOME（合法 JDK 时才有值）。编译仍自动匹配。
    pub java_home: Option<String>,
    /// 本机扫描到的全部 JDK（设置页清单）。
    pub jdks: Vec<JdkInfo>,
    pub slot_root: String,
    pub identity: Identity,
}

pub fn identity() -> Identity {
    Identity {
        display_name: DISPLAY_NAME.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

pub fn load() -> Result<AppSnapshot, String> {
    let config = QueueConfig::load().map_err(|err| err.to_string())?;
    let slots = snapshot(config.max_parallel.max(1)).map_err(|err| err.to_string())?;
    let jobs = snapshot_queue().map_err(|err| err.to_string())?;
    let cache_key = (
        config.jdk_roots.clone(),
        config.scan_well_known_jdks,
        config.java_home.clone(),
    );
    let (jdks, java_home) = {
        let cached = jdk_cache()
            .lock()
            .ok()
            .and_then(|guard| {
                guard.as_ref().and_then(|entry| {
                    if entry.key == cache_key && entry.loaded_at.elapsed() < JDK_CACHE_TTL {
                        Some((entry.jdks.clone(), entry.java_home.clone()))
                    } else {
                        None
                    }
                })
            });
        if let Some(hit) = cached {
            hit
        } else {
            let mut jdks = collect_inventory(&config.jdk_roots, config.scan_well_known_jdks);
            merge_configured_home(&mut jdks, &config.java_home);
            let java_home = if config.java_home.trim().is_empty() {
                None
            } else {
                inspect_jdk(std::path::Path::new(&config.java_home), "config:JAVA_HOME")
                    .map(|jdk| jdk.path)
            };
            if let Ok(mut guard) = jdk_cache().lock() {
                *guard = Some(CachedJdks {
                    key: cache_key,
                    loaded_at: Instant::now(),
                    jdks: jdks.clone(),
                    java_home: java_home.clone(),
                });
            }
            (jdks, java_home)
        }
    };
    Ok(AppSnapshot {
        config,
        slots,
        jobs,
        hook_installed: hook_installed(),
        hook_path: hook_path().display().to_string(),
        java_home,
        jdks,
        slot_root: slot_root().display().to_string(),
        identity: identity(),
    })
}
