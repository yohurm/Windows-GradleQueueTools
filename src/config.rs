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
    #[serde(default = "default_java_home_var")]
    pub java_home_var: String,
    #[serde(default = "default_wait_minutes")]
    pub wait_minutes: u32,
    #[serde(default = "default_mode")]
    pub default_mode: QueueMode,
    #[serde(default)]
    pub locale: Locale,
}

fn default_max_parallel() -> u32 {
    2
}
fn default_java_home_var() -> String {
    "JAVA_HOME_21".into()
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
            java_home_var: default_java_home_var(),
            wait_minutes: default_wait_minutes(),
            default_mode: default_mode(),
            locale: Locale::Zh,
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
                fs::write(&path, serde_json::to_string_pretty(&QueueConfig::default())?)?;
            }
        }
        let raw = fs::read_to_string(&path)?;
        let mut cfg: QueueConfig = serde_json::from_str(&raw)?;
        if cfg.max_parallel < 1 {
            cfg.max_parallel = 1;
        }
        if cfg.wait_minutes < 1 {
            cfg.wait_minutes = 1;
        }
        if cfg.java_home_var.trim().is_empty() {
            cfg.java_home_var = default_java_home_var();
        }
        Ok(cfg)
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = paths::config_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut normalized = self.clone();
        if normalized.max_parallel < 1 {
            normalized.max_parallel = 1;
        }
        if normalized.wait_minutes < 1 {
            normalized.wait_minutes = 1;
        }
        fs::write(path, serde_json::to_string_pretty(&normalized)?)?;
        Ok(())
    }
}
