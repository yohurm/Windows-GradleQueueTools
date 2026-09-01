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
        (Locale::Zh, "error_no_args") => "缺少 Gradle 参数，例如 assembleDebug",
        (Locale::En, "error_no_args") => "Missing Gradle arguments, e.g. assembleDebug",
        (Locale::Zh, "error_no_task") => "缺少 Gradle 任务",
        (Locale::En, "error_no_task") => "Missing Gradle task",
        (Locale::Zh, "error_project") => "工程目录不存在",
        (Locale::En, "error_project") => "ProjectDir not found",
        (Locale::Zh, "error_empty_path") => "路径为空",
        (Locale::En, "error_empty_path") => "Path is empty",
        (Locale::Zh, "error_wrapper") => "未找到 gradlew.bat",
        (Locale::En, "error_wrapper") => "gradlew.bat not found",
        (Locale::Zh, "error_timeout") => "等待槽位超时",
        (Locale::En, "error_timeout") => "Timed out waiting for Gradle queue slots",
        (Locale::Zh, "error_cancelled") => "已从编译队列移除",
        (Locale::En, "error_cancelled") => "Removed from the Gradle queue",
        (Locale::Zh, "error_java") => "无法解析 JDK",
        (Locale::En, "error_java") => "Cannot resolve JDK",
        (Locale::Zh, "error_jdk_none") => "未发现任何 JDK",
        (Locale::En, "error_jdk_none") => "No JDK found",
        (Locale::Zh, "error_jdk_incompatible") => "没有可用的 JDK",
        (Locale::En, "error_jdk_incompatible") => "No compatible JDK",
        (Locale::Zh, "error_jdk_pin_invalid") => "指定的 JDK 无效",
        (Locale::En, "error_jdk_pin_invalid") => "Pinned JDK is not valid",
        (Locale::Zh, "error_jdk_pin_range") => "指定的 JDK 与工程不兼容",
        (Locale::En, "error_jdk_pin_range") => "Pinned JDK is outside the project range",
        (Locale::Zh, "error_gradle_version") => "无法解析 Gradle 版本",
        (Locale::En, "error_gradle_version") => "Cannot parse Gradle version",
        (Locale::Zh, "error_project_conflict") => "工程自身约束冲突",
        (Locale::En, "error_project_conflict") => "Project toolchain constraints conflict",
        (Locale::Zh, "jdk_matched") => "已匹配 JDK",
        (Locale::En, "jdk_matched") => "Matched JDK",
        (Locale::Zh, "jdk_scan_roots") => "扫描根",
        (Locale::En, "jdk_scan_roots") => "Scan roots",
        (Locale::Zh, "jdk_scan_hint") => "到设置添加扫描目录后重新扫描",
        (Locale::En, "jdk_scan_hint") => "Add a scan folder in Settings, then rescan",
        (Locale::Zh, "jdk_found") => "已发现",
        (Locale::En, "jdk_found") => "Found",
        (Locale::Zh, "jdk_need_major") => "需要",
        (Locale::En, "jdk_need_major") => "Needs",
        (Locale::Zh, "error_stop_usage") => "请指定 --slot <序号>、--pid <PID> 或 --all",
        (Locale::En, "error_stop_usage") => "Specify --slot <index>, --pid <PID>, or --all",
        (Locale::Zh, "hook_installed") => "已安装拦截钩子",
        (Locale::En, "hook_installed") => "Installed init hook",
        (Locale::Zh, "hook_removed") => "已卸载拦截钩子",
        (Locale::En, "hook_removed") => "Removed init hook",
        (Locale::Zh, "hook_missing") => "钩子模板不存在",
        (Locale::En, "hook_missing") => "Hook template missing",
        (Locale::Zh, "config_saved") => "配置已保存",
        (Locale::En, "config_saved") => "Config saved",
        (Locale::Zh, "status_slots_busy") => "占用槽位",
        (Locale::En, "status_slots_busy") => "Busy slots",
        (Locale::Zh, "status_slot") => "槽",
        (Locale::En, "status_slot") => "Slot",
        (Locale::Zh, "status_mode") => "模式",
        (Locale::En, "status_mode") => "Mode",
        (Locale::Zh, "status_task") => "步骤",
        (Locale::En, "status_task") => "Step",
        (Locale::Zh, "status_children") => "子进程",
        (Locale::En, "status_children") => "children",
        (Locale::Zh, "status_free") => "空闲",
        (Locale::En, "status_free") => "Free",
        (Locale::Zh, "status_hook_on") => "gradlew 拦截：开（直接编译也会排队）",
        (Locale::En, "status_hook_on") => "gradlew hook: ON (wrapper is queued)",
        (Locale::Zh, "status_hook_off") => "gradlew 拦截：关（仅本工具排队；默认）",
        (Locale::En, "status_hook_off") => "gradlew hook: OFF (only this tool is queued; default)",
        (Locale::Zh, "status_cleaned") => "已终止槽位进程",
        (Locale::En, "status_cleaned") => "Stopped slot process",
        (Locale::Zh, "status_slot_free") => "空闲",
        (Locale::En, "status_slot_free") => "is free",
        (Locale::Zh, "status_slot_not_found") => "不存在",
        (Locale::En, "status_slot_not_found") => "not found",
        (Locale::Zh, "status_queue_header") => "队列作业",
        (Locale::En, "status_queue_header") => "Queued jobs",
        (Locale::Zh, "status_queue_empty") => "队列无作业",
        (Locale::En, "status_queue_empty") => "Queue is empty",
        (Locale::Zh, "status_job_waiting") => "等待",
        (Locale::En, "status_job_waiting") => "Waiting",
        (Locale::Zh, "status_job_running") => "运行中",
        (Locale::En, "status_job_running") => "Running",
        _ => "?",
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
