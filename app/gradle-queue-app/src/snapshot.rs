//! 窗口快照：把 L0/L1 读模型拼成 IPC 传输结构。commands 只转发本模块。

use gradle_queue::{
    collect_inventory, hook_installed, hook_path, inspect_jdk, merge_configured_home, slot_root,
    snapshot, snapshot_queue, JdkInfo, QueueConfig, QueueItem, SlotView, DISPLAY_NAME,
};
use serde::Serialize;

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
    let mut jdks = collect_inventory(&config.jdk_roots, config.scan_well_known_jdks);
    merge_configured_home(&mut jdks, &config.java_home);
    let java_home = if config.java_home.trim().is_empty() {
        None
    } else {
        inspect_jdk(std::path::Path::new(&config.java_home), "config:JAVA_HOME").map(|jdk| jdk.path)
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
