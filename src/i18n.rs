use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    #[default]
    Zh,
    En,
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
        (Locale::Zh, "broker_started") => "本地调度器已启动",
        (Locale::En, "broker_started") => "Local broker started",
        (Locale::Zh, "job_submitted") => "作业已提交",
        (Locale::En, "job_submitted") => "Job submitted",
        (Locale::Zh, "job_coalesced") => "已合并到同项目等待作业",
        (Locale::En, "job_coalesced") => "Coalesced into existing queued job",
        (Locale::Zh, "job_still_running") => "作业仍在执行或排队，请继续 wait",
        (Locale::En, "job_still_running") => "Job is still running or queued; call wait again",
        (Locale::Zh, "job_finished") => "编译结束",
        (Locale::En, "job_finished") => "Build finished",
        (Locale::Zh, "job_cancelled") => "作业已取消",
        (Locale::En, "job_cancelled") => "Job cancelled",
        (Locale::Zh, "job_stalled") => "构建无输出超时（已触发看门狗中止）",
        (Locale::En, "job_stalled") => "Build stalled without output (aborted by watchdog)",
        (Locale::Zh, "job_timed_out") => "构建超过最大时长限制（已中止）",
        (Locale::En, "job_timed_out") => "Build exceeded max duration limit (aborted)",
        (Locale::Zh, "workspace_mutated") => "警告：构建期间工作区文件被并发修改，建议重试",
        (Locale::En, "workspace_mutated") => "Warning: workspace mutated during build; retry recommended",
        (Locale::Zh, "daemons_stopped") => "已清理车道 Gradle Daemon",
        (Locale::En, "daemons_stopped") => "Stopped lane Gradle daemon(s)",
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
        (Locale::Zh, "config_saved") => "配置已保存",
        (Locale::En, "config_saved") => "Config saved",
        (Locale::Zh, "status_lanes_busy") => "活跃车道",
        (Locale::En, "status_lanes_busy") => "Active lanes",
        (Locale::Zh, "status_lane") => "车道",
        (Locale::En, "status_lane") => "Lane",
        (Locale::Zh, "status_free") => "空闲",
        (Locale::En, "status_free") => "Free",
        (Locale::Zh, "status_queue_header") => "排队作业",
        (Locale::En, "status_queue_header") => "Queued jobs",
        (Locale::Zh, "status_queue_empty") => "队列无作业",
        (Locale::En, "status_queue_empty") => "Queue is empty",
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
