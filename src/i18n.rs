use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    Zh,
    En,
}

impl Default for Locale {
    fn default() -> Self {
        Locale::Zh
    }
}

impl Locale {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "en" | "en-us" | "english" => Locale::En,
            _ => Locale::Zh,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Locale::Zh => "zh",
            Locale::En => "en",
        }
    }
}

pub fn t(locale: Locale, key: &str) -> &'static str {
    match (locale, key) {
        (Locale::Zh, "wait_slots") => "等待槽位",
        (Locale::En, "wait_slots") => "Waiting for slot(s)",
        (Locale::Zh, "acquired") => "已获得槽位",
        (Locale::En, "acquired") => "Acquired slots",
        (Locale::Zh, "released") => "已释放槽位",
        (Locale::En, "released") => "Released slots",
        (Locale::Zh, "start_gradlew") => "开始编译",
        (Locale::En, "start_gradlew") => "Starting gradlew",
        (Locale::Zh, "gradlew_exit") => "编译结束",
        (Locale::En, "gradlew_exit") => "gradlew finished",
        (Locale::Zh, "hook_skip") => "已安装 init 钩子，槽位由 Gradle 进程内占用",
        (Locale::En, "hook_skip") => "Init hook installed; slot will be taken inside Gradle",
        (Locale::Zh, "error_no_args") => "缺少 Gradle 参数，例如 assembleDebug",
        (Locale::En, "error_no_args") => "Missing Gradle arguments, e.g. assembleDebug",
        (Locale::Zh, "error_project") => "工程目录不存在",
        (Locale::En, "error_project") => "ProjectDir not found",
        (Locale::Zh, "error_wrapper") => "未找到 gradlew.bat",
        (Locale::En, "error_wrapper") => "gradlew.bat not found",
        (Locale::Zh, "error_timeout") => "等待槽位超时",
        (Locale::En, "error_timeout") => "Timed out waiting for Gradle queue slots",
        (Locale::Zh, "error_cancelled") => "已从编译队列移除",
        (Locale::En, "error_cancelled") => "Removed from the Gradle queue",
        (Locale::Zh, "error_java") => "无法解析 JDK",
        (Locale::En, "error_java") => "Cannot resolve JDK",
        (Locale::Zh, "hook_installed") => "已安装拦截钩子",
        (Locale::En, "hook_installed") => "Installed init hook",
        (Locale::Zh, "hook_removed") => "已卸载拦截钩子",
        (Locale::En, "hook_removed") => "Removed init hook",
        (Locale::Zh, "hook_missing") => "钩子模板不存在",
        (Locale::En, "hook_missing") => "Hook template missing",
        (Locale::Zh, "config_saved") => "配置已保存",
        (Locale::En, "config_saved") => "Config saved",
        (Locale::Zh, "ui_title") => "Gradle 队列",
        (Locale::En, "ui_title") => "Gradle Queue",
        (Locale::Zh, "ui_slot") => "槽",
        (Locale::En, "ui_slot") => "Slot",
        (Locale::Zh, "ui_state") => "状态",
        (Locale::En, "ui_state") => "State",
        (Locale::Zh, "ui_pid") => "PID",
        (Locale::En, "ui_pid") => "PID",
        (Locale::Zh, "ui_mode") => "模式",
        (Locale::En, "ui_mode") => "Mode",
        (Locale::Zh, "ui_project") => "工程",
        (Locale::En, "ui_project") => "Project",
        (Locale::Zh, "ui_busy") => "占用",
        (Locale::En, "ui_busy") => "Busy",
        (Locale::Zh, "ui_free") => "空闲",
        (Locale::En, "ui_free") => "Free",
        (Locale::Zh, "ui_save") => "保存",
        (Locale::En, "ui_save") => "Save",
        (Locale::Zh, "ui_install_hook") => "安装拦截",
        (Locale::En, "ui_install_hook") => "Install hook",
        (Locale::Zh, "ui_remove_hook") => "卸载拦截",
        (Locale::En, "ui_remove_hook") => "Remove hook",
        (Locale::Zh, "ui_slots_folder") => "槽位目录",
        (Locale::En, "ui_slots_folder") => "Slots folder",
        (Locale::Zh, "ui_refresh") => "刷新",
        (Locale::En, "ui_refresh") => "Refresh",
        (Locale::Zh, "ui_language") => "语言",
        (Locale::En, "ui_language") => "Language",
        (Locale::Zh, "ui_hook_on") => "gradlew 拦截：开（直接编译也会排队）",
        (Locale::En, "ui_hook_on") => "gradlew hook: ON (wrapper is queued)",
        (Locale::Zh, "ui_hook_off") => "gradlew 拦截：关（仅本工具排队）",
        (Locale::En, "ui_hook_off") => "gradlew hook: OFF (only this tool is queued)",
        (Locale::Zh, "ui_slots_busy") => "占用槽位",
        (Locale::En, "ui_slots_busy") => "Busy slots",
        (Locale::Zh, "ui_jdk") => "JDK",
        (Locale::En, "ui_jdk") => "JDK",
        (Locale::Zh, "ui_jdk_missing") => "JDK 未找到",
        (Locale::En, "ui_jdk_missing") => "JDK missing",
        (Locale::Zh, "ui_mode_label") => "模式",
        (Locale::En, "ui_mode_label") => "Mode",
        (Locale::Zh, "ui_max_parallel") => "最大并行",
        (Locale::En, "ui_max_parallel") => "Max parallel",
        (Locale::Zh, "ui_wait_minutes") => "等待（分钟）",
        (Locale::En, "ui_wait_minutes") => "Wait (min)",
        (Locale::Zh, "ui_java_home_var") => "JAVA_HOME 变量",
        (Locale::En, "ui_java_home_var") => "JAVA_HOME var",
        (Locale::Zh, "ui_serial") => "串行",
        (Locale::En, "ui_serial") => "Serial",
        (Locale::Zh, "ui_parallel") => "并行",
        (Locale::En, "ui_parallel") => "Parallel",
        (Locale::Zh, "ui_zh") => "中文",
        (Locale::En, "ui_zh") => "Chinese",
        (Locale::Zh, "ui_en") => "English",
        (Locale::En, "ui_en") => "English",
        (Locale::Zh, "ui_section_slots") => "槽位",
        (Locale::En, "ui_section_slots") => "Slots",
        (Locale::Zh, "ui_section_config") => "配置",
        (Locale::En, "ui_section_config") => "Settings",
        (Locale::Zh, "ui_section_hook") => "拦截",
        (Locale::En, "ui_section_hook") => "Hook",
        (Locale::Zh, "ui_section_actions") => "操作",
        (Locale::En, "ui_section_actions") => "Actions",
        (Locale::Zh, "ui_hook_path") => "钩子路径",
        (Locale::En, "ui_hook_path") => "Hook path",
        (Locale::Zh, "ui_task") => "步骤",
        (Locale::En, "ui_task") => "Step",
        (Locale::Zh, "ui_parallel_hint") => "并行：每个工程占 1 个槽。run 会自动加 --no-daemon；直接 gradlew 请自行加上，否则同一 daemon 仍会串行。",
        (Locale::En, "ui_parallel_hint") => "Parallel: one slot per build. run adds --no-daemon; pass it yourself on raw gradlew or the same daemon stays serial.",
        (Locale::Zh, "ui_section_queue") => "编译队列（串行）",
        (Locale::En, "ui_section_queue") => "Build queue (serial)",
        (Locale::Zh, "ui_queue_hint") => "串行时一次只编一套。下面是排队顺序，可添加、调整、取消。",
        (Locale::En, "ui_queue_hint") => "Serial runs one build at a time. Order below can be added, reordered, or cancelled.",
        (Locale::Zh, "ui_pos") => "序号",
        (Locale::En, "ui_pos") => "#",
        (Locale::Zh, "ui_waiting") => "等待",
        (Locale::En, "ui_waiting") => "Waiting",
        (Locale::Zh, "ui_running") => "编译中",
        (Locale::En, "ui_running") => "Running",
        (Locale::Zh, "ui_add") => "加入队列",
        (Locale::En, "ui_add") => "Enqueue",
        (Locale::Zh, "ui_remove") => "移除",
        (Locale::En, "ui_remove") => "Remove",
        (Locale::Zh, "ui_move_up") => "上移",
        (Locale::En, "ui_move_up") => "Move up",
        (Locale::Zh, "ui_move_down") => "下移",
        (Locale::En, "ui_move_down") => "Move down",
        (Locale::Zh, "ui_edit_args") => "保存任务",
        (Locale::En, "ui_edit_args") => "Save task",
        (Locale::Zh, "ui_project_path") => "工程目录",
        (Locale::En, "ui_project_path") => "Project dir",
        (Locale::Zh, "ui_browse") => "浏览…",
        (Locale::En, "ui_browse") => "Browse…",
        (Locale::Zh, "ui_gradle_args") => "Gradle 任务",
        (Locale::En, "ui_gradle_args") => "Gradle tasks",
        (Locale::Zh, "ui_queue_empty") => "队列为空",
        (Locale::En, "ui_queue_empty") => "Queue is empty",
        (Locale::Zh, "ui_added") => "已加入队列",
        (Locale::En, "ui_added") => "Enqueued",
        (Locale::Zh, "ui_removed") => "已从队列移除",
        (Locale::En, "ui_removed") => "Removed from queue",
        (Locale::Zh, "ui_args") => "任务",
        (Locale::En, "ui_args") => "Tasks",
        (Locale::Zh, "ui_scanning") => "正在扫描 Gradle 任务…",
        (Locale::En, "ui_scanning") => "Scanning Gradle tasks…",
        (Locale::Zh, "ui_scan_failed") => "扫描失败",
        (Locale::En, "ui_scan_failed") => "Scan failed",
        (Locale::Zh, "ui_no_tasks") => "未发现可用任务",
        (Locale::En, "ui_no_tasks") => "No tasks found",
        (Locale::Zh, "ui_pick_task") => "选择任务",
        (Locale::En, "ui_pick_task") => "Select task",
        (Locale::Zh, "ui_no_gradlew") => "未找到 gradlew.bat",
        (Locale::En, "ui_no_gradlew") => "gradlew.bat not found",
        _ => "?"
    }
}

pub fn log(locale: Locale, key: &str, detail: &str) {
    if detail.is_empty() {
        println!("[GradleQueue] {}", t(locale, key));
    } else {
        println!("[GradleQueue] {} {}", t(locale, key), detail);
    }
    let _ = std::io::Write::flush(&mut std::io::stdout());
}
