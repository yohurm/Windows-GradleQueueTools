use crate::i18n::Locale;
use crate::paths;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiTheme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiDensity {
    #[default]
    Comfortable,
    Compact,
}

/// Daemon 池隔离策略：
/// - Auto（默认）：有效车道=1 时共享单一热 Daemon 池（省内存、复用 Studio 热缓存）；有效车道>1 时按车道隔离 registry。
/// - Shared：始终共享默认 Daemon 池。
/// - PerLane：始终按车道隔离 `-Dorg.gradle.daemon.registry.base`。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DaemonIsolation {
    #[default]
    Auto,
    Shared,
    PerLane,
}

impl DaemonIsolation {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "shared" => Some(Self::Shared),
            "perlane" | "per-lane" | "per_lane" => Some(Self::PerLane),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Shared => "shared",
            Self::PerLane => "perLane",
        }
    }
}

/// Fail-Fast 防绕过守卫策略（写入 %GRADLE_USER_HOME%\init.d，零锁、不排队）：
/// - AgentOnly（默认）：仅拦截带 AI Agent 环境变量且未经过 Broker 的裸 gradlew，IDE 与人工终端完全放行。
/// - Strict：拦截所有未经过 Broker 的非 IDE gradlew（包括普通终端）。
/// - Off：关闭并移除守卫脚本。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GuardMode {
    #[default]
    AgentOnly,
    Strict,
    Off,
}

impl GuardMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "agentonly" | "agent-only" | "agent_only" | "agent" => Some(Self::AgentOnly),
            "strict" | "all" => Some(Self::Strict),
            "off" | "none" | "disabled" => Some(Self::Off),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::AgentOnly => "agentOnly",
            Self::Strict => "strict",
            Self::Off => "off",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct QueueConfig {
    /// 最大并行车道数：0 = Auto（默认统一策略：<=20GB RAM 自动 1 车道保热复用，>20GB 自动 2 车道）；1..8 手动指定。
    #[serde(default = "default_max_lanes")]
    pub max_lanes: u32,
    /// 全机资源权重预算（Light=1, Normal=2, Heavy=4；默认 4）。
    #[serde(default = "default_weight_budget")]
    pub weight_budget: u32,
    /// 内存水位准入阈值（MB）：可用物理内存低于此值时动态降级为单车道，防 Kotlin/Gradle Daemon OOM。
    #[serde(default = "default_min_free_ram_mb")]
    pub min_free_ram_mb: u64,
    /// 构建期无输出看门狗超时（秒）：连续无 stdout/stderr 输出超过此时间自动中止并进入 Draining。
    #[serde(default = "default_idle_timeout_sec")]
    pub idle_timeout_sec: u64,
    /// 单次构建硬超时（分钟）。
    #[serde(default = "default_max_build_minutes")]
    pub max_build_minutes: u32,
    /// Broker 空闲自动退出时间（秒）。
    #[serde(default = "default_broker_idle_exit_sec")]
    pub broker_idle_exit_sec: u64,
    /// Daemon 池隔离策略（默认 auto）。
    #[serde(default)]
    pub daemon_isolation: DaemonIsolation,
    /// Fail-Fast 防绕过守卫策略（默认 agentOnly）。
    #[serde(default)]
    pub guard_mode: GuardMode,
    /// 可选：为每个 Lane 分配独立 GRADLE_USER_HOME（默认关闭）。
    #[serde(default)]
    pub isolate_gradle_user_home: bool,
    /// 本机 JAVA_HOME（设置页可改）。只写入配置，不作为编译默认。
    #[serde(default)]
    pub java_home: String,
    /// JDK 扫描根（每个根只扫自身 + 一层子目录）。
    #[serde(default = "default_jdk_roots")]
    pub jdk_roots: Vec<String>,
    /// 是否并入常见安装位置 / JAVA_HOME* / JavaSoft 注册表（默认开）。
    #[serde(default = "default_scan_well_known")]
    pub scan_well_known_jdks: bool,
    #[serde(default)]
    pub locale: Locale,
    #[serde(default)]
    pub theme: UiTheme,
    #[serde(default)]
    pub density: UiDensity,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConfigPatch {
    pub max_lanes: Option<u32>,
    pub weight_budget: Option<u32>,
    pub min_free_ram_mb: Option<u64>,
    pub idle_timeout_sec: Option<u64>,
    pub max_build_minutes: Option<u32>,
    pub broker_idle_exit_sec: Option<u64>,
    pub daemon_isolation: Option<DaemonIsolation>,
    pub guard_mode: Option<GuardMode>,
    pub isolate_gradle_user_home: Option<bool>,
    pub java_home: Option<String>,
    pub jdk_roots: Option<Vec<String>>,
    pub scan_well_known_jdks: Option<bool>,
    pub locale: Option<Locale>,
    pub theme: Option<UiTheme>,
    pub density: Option<UiDensity>,
}

const MAX_LANES_CAP: u32 = 8;
const MAX_WEIGHT_BUDGET: u32 = 16;
const MAX_BUILD_MINUTES_CAP: u32 = 180;
/// 物理内存 <= 20 GB 时，Auto 策略默认单车道保热复用，避免多 JVM 互杀。
const AUTO_PARALLEL_MIN_TOTAL_RAM_MB: u64 = 20 * 1024;

fn default_max_lanes() -> u32 {
    0
}
fn default_weight_budget() -> u32 {
    4
}
fn default_min_free_ram_mb() -> u64 {
    4096
}
fn default_idle_timeout_sec() -> u64 {
    360
}
fn default_max_build_minutes() -> u32 {
    30
}
fn default_broker_idle_exit_sec() -> u64 {
    1800
}
fn default_jdk_roots() -> Vec<String> {
    vec!["D:\\Dev\\Env\\Java".into()]
}
fn default_scan_well_known() -> bool {
    true
}

impl Default for QueueConfig {
    fn default() -> Self {
        Self {
            max_lanes: default_max_lanes(),
            weight_budget: default_weight_budget(),
            min_free_ram_mb: default_min_free_ram_mb(),
            idle_timeout_sec: default_idle_timeout_sec(),
            max_build_minutes: default_max_build_minutes(),
            broker_idle_exit_sec: default_broker_idle_exit_sec(),
            daemon_isolation: DaemonIsolation::Auto,
            guard_mode: GuardMode::AgentOnly,
            isolate_gradle_user_home: false,
            java_home: String::new(),
            jdk_roots: default_jdk_roots(),
            scan_well_known_jdks: default_scan_well_known(),
            locale: Locale::Zh,
            theme: UiTheme::default(),
            density: UiDensity::default(),
        }
    }
}

impl QueueConfig {
    pub fn path() -> PathBuf {
        paths::config_path()
    }

    /// Resolves configured max_lanes (0 = hardware-adaptive Auto policy).
    pub fn resolved_max_lanes(&self, total_ram_mb: u64) -> u32 {
        if self.max_lanes > 0 {
            return self.max_lanes.clamp(1, MAX_LANES_CAP);
        }
        if total_ram_mb > AUTO_PARALLEL_MIN_TOTAL_RAM_MB {
            2
        } else {
            1
        }
    }

    pub fn load() -> anyhow::Result<Self> {
        let path = paths::config_path();
        if !path.is_file() {
            let example = paths::config_example_path();
            let initial = if example.is_file() {
                fs::read(&example)?
            } else {
                serde_json::to_vec_pretty(&QueueConfig::default())?
            };
            paths::atomic_write(&path, &initial)?;
        }
        let raw = paths::read_to_string_retry(&path)?;
        let mut cfg: QueueConfig = serde_json::from_str(&raw).unwrap_or_default();
        cfg.normalize();
        Ok(cfg)
    }

    pub fn apply_patch(&self, patch: ConfigPatch) -> Self {
        let mut next = self.clone();
        if let Some(v) = patch.max_lanes {
            next.max_lanes = v;
        }
        if let Some(v) = patch.weight_budget {
            next.weight_budget = v;
        }
        if let Some(v) = patch.min_free_ram_mb {
            next.min_free_ram_mb = v;
        }
        if let Some(v) = patch.idle_timeout_sec {
            next.idle_timeout_sec = v;
        }
        if let Some(v) = patch.max_build_minutes {
            next.max_build_minutes = v;
        }
        if let Some(v) = patch.broker_idle_exit_sec {
            next.broker_idle_exit_sec = v;
        }
        if let Some(v) = patch.daemon_isolation {
            next.daemon_isolation = v;
        }
        if let Some(v) = patch.guard_mode {
            next.guard_mode = v;
        }
        if let Some(v) = patch.isolate_gradle_user_home {
            next.isolate_gradle_user_home = v;
        }
        if let Some(v) = patch.java_home {
            next.java_home = v;
        }
        if let Some(v) = patch.jdk_roots {
            next.jdk_roots = v;
        }
        if let Some(v) = patch.scan_well_known_jdks {
            next.scan_well_known_jdks = v;
        }
        if let Some(v) = patch.locale {
            next.locale = v;
        }
        if let Some(v) = patch.theme {
            next.theme = v;
        }
        if let Some(v) = patch.density {
            next.density = v;
        }
        next.normalize();
        next
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = paths::config_path();
        let mut normalized = self.clone();
        normalized.normalize();
        let json = serde_json::to_string_pretty(&normalized)?;
        paths::atomic_write(&path, json.as_bytes())?;
        Ok(())
    }

    fn normalize(&mut self) {
        self.max_lanes = self.max_lanes.min(MAX_LANES_CAP);
        self.weight_budget = self.weight_budget.clamp(1, MAX_WEIGHT_BUDGET);
        self.min_free_ram_mb = self.min_free_ram_mb.min(65536);
        self.idle_timeout_sec = self.idle_timeout_sec.clamp(30, 3600);
        self.max_build_minutes = self.max_build_minutes.clamp(1, MAX_BUILD_MINUTES_CAP);
        self.broker_idle_exit_sec = self.broker_idle_exit_sec.clamp(30, 86400);
        self.java_home = self.java_home.trim().to_string();
        let mut seen = Vec::new();
        for root in self
            .jdk_roots
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            if !seen.iter().any(|s: &String| s.eq_ignore_ascii_case(&root)) {
                seen.push(root);
            }
        }
        if seen.is_empty() {
            seen = default_jdk_roots();
        }
        self.jdk_roots = seen;
    }
}
