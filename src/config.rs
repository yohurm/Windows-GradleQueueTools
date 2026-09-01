use crate::i18n::Locale;
use crate::paths;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QueueMode {
    Serial,
    Parallel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiTheme {
    System,
    Light,
    Dark,
}

impl Default for UiTheme {
    fn default() -> Self {
        UiTheme::System
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiDensity {
    Comfortable,
    Compact,
}

impl Default for UiDensity {
    fn default() -> Self {
        UiDensity::Comfortable
    }
}

impl QueueMode {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "parallel" => QueueMode::Parallel,
            _ => QueueMode::Serial,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            QueueMode::Serial => "Serial",
            QueueMode::Parallel => "Parallel",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct QueueConfig {
    #[serde(default = "default_max_parallel")]
    pub max_parallel: u32,
    /// 本机 JAVA_HOME（设置页可改）。只写入配置，不作为编译默认。
    #[serde(default)]
    pub java_home: String,
    /// 兼容旧配置：写入时与 jdkRoots[0] 同步。
    #[serde(default = "default_jdk_root")]
    pub jdk_root: String,
    /// JDK 扫描根（每个根只扫自身 + 一层子目录）。
    #[serde(default)]
    pub jdk_roots: Vec<String>,
    /// 是否并入常见安装位置 / JAVA_HOME* / JavaSoft 注册表（默认开）。
    #[serde(default = "default_scan_well_known")]
    pub scan_well_known_jdks: bool,
    #[serde(default = "default_wait_minutes")]
    pub wait_minutes: u32,
    #[serde(default = "default_mode")]
    pub default_mode: QueueMode,
    #[serde(default)]
    pub locale: Locale,
    #[serde(default)]
    pub theme: UiTheme,
    #[serde(default)]
    pub density: UiDensity,
}

/// 配置的部分字段补丁：窗口每次只写用户改动的字段，
/// 其余字段以磁盘当前值为准，避免用过期快照覆盖并发的 CLI 修改。
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConfigPatch {
    pub max_parallel: Option<u32>,
    pub java_home: Option<String>,
    pub jdk_root: Option<String>,
    pub jdk_roots: Option<Vec<String>>,
    pub scan_well_known_jdks: Option<bool>,
    pub wait_minutes: Option<u32>,
    pub default_mode: Option<QueueMode>,
    pub locale: Option<Locale>,
    pub theme: Option<UiTheme>,
    pub density: Option<UiDensity>,
}

const MAX_PARALLEL_CAP: u32 = 8;
const WAIT_MINUTES_CAP: u32 = 120;

fn default_max_parallel() -> u32 {
    2
}
fn default_jdk_root() -> String {
    "D:\\Dev\\Env\\Java".into()
}
fn default_scan_well_known() -> bool {
    true
}
fn default_wait_minutes() -> u32 {
    25
}
fn default_mode() -> QueueMode {
    QueueMode::Serial
}

impl Default for QueueConfig {
    fn default() -> Self {
        Self {
            max_parallel: default_max_parallel(),
            java_home: String::new(),
            jdk_root: default_jdk_root(),
            jdk_roots: vec![default_jdk_root()],
            scan_well_known_jdks: default_scan_well_known(),
            wait_minutes: default_wait_minutes(),
            default_mode: default_mode(),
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

    pub fn load() -> anyhow::Result<Self> {
        let path = paths::config_path();
        if !path.is_file() {
            let example = paths::config_example_path();
            if example.is_file() {
                if let Some(dir) = path.parent() {
                    fs::create_dir_all(dir)?;
                }
                fs::copy(&example, &path)?;
            } else {
                if let Some(dir) = path.parent() {
                    fs::create_dir_all(dir)?;
                }
                fs::write(
                    &path,
                    serde_json::to_string_pretty(&QueueConfig::default())?,
                )?;
            }
        }
        let raw = fs::read_to_string(&path)?;
        let mut cfg: QueueConfig = serde_json::from_str(&raw)?;
        cfg.normalize();
        Ok(cfg)
    }

    pub fn apply_patch(&self, patch: ConfigPatch) -> Self {
        let mut next = self.clone();
        if let Some(v) = patch.max_parallel {
            next.max_parallel = v;
        }
        if let Some(v) = patch.java_home {
            next.java_home = v;
        }
        if let Some(v) = patch.jdk_roots {
            next.jdk_roots = v;
        } else if let Some(v) = patch.jdk_root {
            next.jdk_roots = vec![v];
        }
        if let Some(v) = patch.scan_well_known_jdks {
            next.scan_well_known_jdks = v;
        }
        if let Some(v) = patch.wait_minutes {
            next.wait_minutes = v;
        }
        if let Some(v) = patch.default_mode {
            next.default_mode = v;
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
        next
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = paths::config_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut normalized = self.clone();
        normalized.normalize();
        fs::write(path, serde_json::to_string_pretty(&normalized)?)?;
        Ok(())
    }

    fn normalize(&mut self) {
        self.max_parallel = self.max_parallel.clamp(1, MAX_PARALLEL_CAP);
        self.wait_minutes = self.wait_minutes.clamp(1, WAIT_MINUTES_CAP);
        self.java_home = self.java_home.trim().to_string();
        let mut roots: Vec<String> = self
            .jdk_roots
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if roots.is_empty() && !self.jdk_root.trim().is_empty() {
            roots.push(self.jdk_root.trim().to_string());
        }
        if roots.is_empty() {
            roots.push(default_jdk_root());
        }
        let mut seen = Vec::new();
        for root in roots {
            if !seen.iter().any(|s: &String| s.eq_ignore_ascii_case(&root)) {
                seen.push(root);
            }
        }
        self.jdk_roots = seen;
        self.jdk_root = self.jdk_roots[0].clone();
    }
}
