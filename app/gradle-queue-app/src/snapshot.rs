//! 窗口快照：把 L0/L1 读模型拼成 IPC 传输结构。commands 只转发本模块。

use gradle_queue::{
    hook_installed, hook_path, resolve_java_home, scan_jdks, snapshot, snapshot_queue, slot_root,
    DISPLAY_NAME, JdkInfo, QueueConfig, QueueItem, SlotView,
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
    pub java_home: Option<String>,
    /// jdk_root 下扫描到的全部 JDK（设置页下拉实时列表）。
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
    let java_home = resolve_java_home(&config.java_home).ok();
    let jdks = scan_jdks(&config.jdk_root);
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
