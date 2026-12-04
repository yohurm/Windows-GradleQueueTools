mod cli;
mod config;
pub mod console;
mod hook;
mod i18n;
mod jdk_inventory;
mod job;
mod lock;
mod paths;
mod process;
mod queue;
mod run;
mod stamp;
mod stop;
mod tasks;
mod toolchain;

pub use cli::main_cli;
pub use config::{ConfigPatch, QueueConfig, QueueMode, UiDensity, UiTheme};
pub use hook::{
    install as install_hook, is_installed as hook_installed, uninstall as uninstall_hook,
};
pub use i18n::{t, Locale};
pub use jdk_inventory::{
    collect_inventory, inspect_jdk, merge_configured_home, resolve_java_home, scan_jdks, JdkInfo,
};
pub use lock::{snapshot, SlotView};
pub use paths::{hook_path, queue_home, shorten_project_path, slot_root};
pub use queue::{
    cancel_item, move_item, set_gradle_args, snapshot_queue, split_quoted_args, QueueItem,
};
pub use run::{find_gradlew, invoke};
pub use stop::{stop_all_busy, stop_pid, stop_slot, SlotStop};
pub use tasks::{heuristic_gradle_tasks, list_gradle_tasks, preview_tasks, scan_tasks, TaskScan};
pub use toolchain::{format_match_error, resolve_toolchain, MatchError, MatchOk};

pub const PRODUCT_NAME: &str = "GradleQueue";
pub const IDENTIFIER: &str = "com.yohu.gradlequeue";
pub const DISPLAY_NAME: &str = "Gradle 队列";
