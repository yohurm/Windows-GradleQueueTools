use crate::config::{ConfigPatch, QueueConfig};
use crate::sys::SystemResources;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobWeight {
    Light,
    Normal,
    Heavy,
}

impl JobWeight {
    pub fn units(self) -> u32 {
        match self {
            JobWeight::Light => 1,
            JobWeight::Normal => 2,
            JobWeight::Heavy => 4,
        }
    }

    pub fn base_priority(self) -> i64 {
        match self {
            JobWeight::Light => 300,
            JobWeight::Normal => 150,
            JobWeight::Heavy => 0,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            JobWeight::Light => "light",
            JobWeight::Normal => "normal",
            JobWeight::Heavy => "heavy",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "light" | "l" | "1" => Some(JobWeight::Light),
            "normal" | "n" | "2" => Some(JobWeight::Normal),
            "heavy" | "h" | "4" => Some(JobWeight::Heavy),
            _ => None,
        }
    }
}

/// Infers resource weight from Gradle task arguments.
pub fn classify_weight(args: &[String]) -> JobWeight {
    let tasks: Vec<String> = args
        .iter()
        .filter(|a| !a.starts_with('-'))
        .map(|a| a.rsplit(':').next().unwrap_or(a).to_ascii_lowercase())
        .collect();
    if tasks.is_empty() {
        return JobWeight::Normal;
    }
    if tasks.iter().any(|t| {
        t == "clean"
            || t.contains("release")
            || t.starts_with("bundle")
            || t.starts_with("publish")
            || t == "build"
    }) {
        return JobWeight::Heavy;
    }
    let all_light = tasks.iter().all(|t| {
        t.starts_with("test")
            || t.ends_with("unittest")
            || t.starts_with("compile")
            || t.starts_with("lint")
            || t.starts_with("ktlint")
            || t.starts_with("detekt")
            || t == "tasks"
            || t == "dependencies"
            || t == "projects"
    });
    if all_light {
        JobWeight::Light
    } else {
        JobWeight::Normal
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JobState {
    Queued,
    Running,
    Draining,
    Succeeded,
    Failed,
    Cancelled,
    Stalled,
    TimedOut,
}

impl JobState {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            JobState::Succeeded
                | JobState::Failed
                | JobState::Cancelled
                | JobState::Stalled
                | JobState::TimedOut
        )
    }

    pub fn is_active(self) -> bool {
        matches!(self, JobState::Running | JobState::Draining)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            JobState::Queued => "queued",
            JobState::Running => "running",
            JobState::Draining => "draining",
            JobState::Succeeded => "succeeded",
            JobState::Failed => "failed",
            JobState::Cancelled => "cancelled",
            JobState::Stalled => "stalled",
            JobState::TimedOut => "timedOut",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobView {
    pub id: String,
    pub project_dir: String,
    pub project_key: String,
    pub gradle_args: String,
    pub gradle_argv: Vec<String>,
    pub java_home: String,
    pub weight: JobWeight,
    pub state: JobState,
    pub lane_id: Option<u32>,
    pub pid: Option<u32>,
    pub current_task: String,
    pub created_utc: String,
    pub started_utc: Option<String>,
    pub finished_utc: Option<String>,
    pub exit_code: Option<i32>,
    pub log_path: String,
    pub coalesced_count: u32,
    pub workspace_mutated: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaneView {
    pub id: u32,
    pub busy: bool,
    pub draining: bool,
    pub job_id: Option<String>,
    pub pid: Option<u32>,
    pub project_dir: String,
    pub current_task: String,
    pub weight: Option<JobWeight>,
    pub started_utc: String,
    pub daemon_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrokerSnapshot {
    pub broker_pid: u32,
    pub started_utc: String,
    pub config: QueueConfig,
    pub resources: SystemResources,
    pub used_weight: u32,
    pub effective_max_lanes: u32,
    pub lanes: Vec<LaneView>,
    pub jobs: Vec<JobView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitRequest {
    pub project_dir: String,
    pub gradle_argv: Vec<String>,
    pub java_home: String,
    #[serde(default)]
    pub weight: Option<JobWeight>,
    #[serde(default)]
    pub attach_if_running: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitResponse {
    pub job: JobView,
    pub coalesced: bool,
    pub attached_running: bool,
    pub queue_position: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitResult {
    pub job: JobView,
    pub finished: bool,
    pub next_offset: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogsResponse {
    pub job_id: String,
    pub log_path: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "camelCase")]
pub enum BrokerRequest {
    Ping,
    Snapshot,
    Submit(SubmitRequest),
    Wait {
        job_id: String,
        timeout_sec: u64,
        #[serde(default)]
        from_offset: u64,
        #[serde(default)]
        stream_logs: bool,
    },
    Cancel {
        job_id: String,
    },
    CancelAll,
    Move {
        job_id: String,
        delta: i32,
    },
    SetArgs {
        job_id: String,
        gradle_args: String,
    },
    StopLaneDaemons {
        lane_id: Option<u32>,
    },
    Logs {
        job_id: String,
        tail_lines: usize,
    },
    ConfigSet {
        patch: ConfigPatch,
    },
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BrokerMessage {
    LogChunk {
        job_id: String,
        text: String,
        next_offset: u64,
    },
    Heartbeat {
        job_id: String,
        state: JobState,
        current_task: String,
        elapsed_sec: u64,
    },
    Response {
        ok: bool,
        #[serde(default)]
        data: serde_json::Value,
        #[serde(default)]
        error: Option<String>,
    },
}

impl BrokerMessage {
    pub fn ok<T: Serialize>(data: &T) -> Self {
        Self::Response {
            ok: true,
            data: serde_json::to_value(data).unwrap_or(serde_json::Value::Null),
            error: None,
        }
    }

    pub fn err(msg: impl Into<String>) -> Self {
        Self::Response {
            ok: false,
            data: serde_json::Value::Null,
            error: Some(msg.into()),
        }
    }
}
