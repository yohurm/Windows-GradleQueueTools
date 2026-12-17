pub mod broker;
mod cli;
pub mod client;
mod config;
pub mod console;
mod i18n;
mod jdk_inventory;
mod job;
mod paths;
mod process;
pub mod setup;
mod stamp;
pub mod sys;
mod tasks;
mod toolchain;

pub use broker::protocol::{
    classify_weight, BrokerSnapshot, JobState, JobView, JobWeight, LaneView, LogsResponse,
    SubmitRequest, SubmitResponse, WaitResult,
};
pub use cli::{main_cli, EXIT_STILL_RUNNING};
pub use config::{ConfigPatch, DaemonIsolation, GuardMode, QueueConfig, UiDensity, UiTheme};
pub use setup::{apply_setup, inspect_setup, sync_guard_script, teardown_setup, SetupReport, SetupStatus};
pub use i18n::{t, Locale};
pub use jdk_inventory::{
    collect_inventory, inspect_jdk, merge_configured_home, resolve_java_home, scan_jdks, JdkInfo,
};
pub use paths::{
    data_root, find_gradlew, jobs_root, lanes_root, pipe_name, queue_home, shorten_project_path,
    split_quoted_args,
};
pub use sys::SystemResources;
pub use tasks::{heuristic_gradle_tasks, list_gradle_tasks, preview_tasks, scan_tasks, TaskScan};
pub use toolchain::{format_match_error, resolve_toolchain, MatchError, MatchOk};

pub const PRODUCT_NAME: &str = "GradleQueue";
pub const IDENTIFIER: &str = "com.yohu.gradlequeue";
pub const DISPLAY_NAME: &str = "Gradle 队列";
