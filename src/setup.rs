//! 高内聚的本机一键集成模块：
//! - 统一同步内嵌的 Agent Skill 到本机已安装的 AI 宿主（Cursor / Antigravity / Claude）
//! - 统一管理零锁 Fail-Fast init.d 守卫（只防 Agent 绕过并堆积 BUSY Daemon，绝不持锁排队）
//! - 统一清理旧版 v1 遗留文件

use crate::config::GuardMode;
use crate::paths;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSkillTarget {
    pub host: String,
    pub path: String,
    pub host_exists: bool,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupStatus {
    pub exe_path: String,
    pub guard_path: String,
    pub guard_installed: bool,
    pub guard_mode: GuardMode,
    pub skills: Vec<AgentSkillTarget>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupReport {
    pub status: SetupStatus,
    pub synced_skills: Vec<String>,
    pub cleaned_legacy: Vec<String>,
}

fn current_exe_display() -> String {
    std::env::current_exe()
        .map(|p| paths::strip_unc(p).display().to_string())
        .unwrap_or_else(|_| "gradle-queue.exe".into())
}

fn agent_hosts() -> Vec<(&'static str, PathBuf)> {
    let profile = PathBuf::from(std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into()));
    vec![
        ("Cursor", profile.join(".cursor")),
        ("Antigravity", profile.join(".agents")),
        ("Claude", profile.join(".claude")),
    ]
}

fn skill_path_for(host_root: &Path) -> PathBuf {
    host_root
        .join("skills")
        .join("windows-gradle-queue")
        .join("SKILL.md")
}

pub fn inspect_setup(configured_guard_mode: GuardMode) -> SetupStatus {
    let guard_path = paths::guard_init_script_path();
    let guard_installed = guard_path.is_file();
    let skills = agent_hosts()
        .into_iter()
        .map(|(host, root)| {
            let p = skill_path_for(&root);
            AgentSkillTarget {
                host: host.to_string(),
                path: p.display().to_string(),
                host_exists: root.is_dir(),
                installed: p.is_file(),
            }
        })
        .collect();
    SetupStatus {
        exe_path: current_exe_display(),
        guard_path: guard_path.display().to_string(),
        guard_installed,
        guard_mode: configured_guard_mode,
        skills,
    }
}

/// Syncs only the Fail-Fast guard script according to `mode`.
pub fn sync_guard_script(mode: GuardMode) -> anyhow::Result<()> {
    let guard_path = paths::guard_init_script_path();
    if mode == GuardMode::Off {
        if guard_path.is_file() {
            let _ = std::fs::remove_file(&guard_path);
        }
        return Ok(());
    }
    let exe = current_exe_display();
    let content = render_guard_script(&exe, mode);
    paths::atomic_write(&guard_path, content.as_bytes())?;
    Ok(())
}

/// One-click self-contained setup:
/// 1. Syncs embedded Skill to all detected local Agent hosts (Cursor / Antigravity / Claude)
/// 2. Installs/updates the zero-lock Fail-Fast init.d guard according to `guard_mode`
/// 3. Cleans legacy v1 files (`windows-gradle-queue.gradle`, `queue.json`, `queue.lock`, `slots/`)
pub fn apply_setup(guard_mode: GuardMode) -> anyhow::Result<SetupReport> {
    let exe = current_exe_display();
    let skill_md = render_skill_md(&exe);
    let mut synced_skills = Vec::new();

    for (host, root) in agent_hosts() {
        if !root.is_dir() {
            continue;
        }
        let target = skill_path_for(&root);
        paths::atomic_write(&target, skill_md.as_bytes())?;
        synced_skills.push(format!("{host}: {}", target.display()));
    }

    sync_guard_script(guard_mode)?;

    let mut cleaned_legacy = Vec::new();
    let legacy_hook = paths::legacy_hook_path();
    if legacy_hook.is_file() && std::fs::remove_file(&legacy_hook).is_ok() {
        cleaned_legacy.push(legacy_hook.display().to_string());
    }
    let data = paths::data_root();
    for name in ["queue.json", "queue.lock"] {
        let p = data.join(name);
        if p.is_file() && std::fs::remove_file(&p).is_ok() {
            cleaned_legacy.push(p.display().to_string());
        }
    }
    let legacy_slots = data.join("slots");
    if legacy_slots.is_dir() && std::fs::remove_dir_all(&legacy_slots).is_ok() {
        cleaned_legacy.push(legacy_slots.display().to_string());
    }

    Ok(SetupReport {
        status: inspect_setup(guard_mode),
        synced_skills,
        cleaned_legacy,
    })
}

/// Removes all external integrations (Fail-Fast guard + synced Agent Skills).
pub fn teardown_setup() -> anyhow::Result<SetupStatus> {
    let guard_path = paths::guard_init_script_path();
    if guard_path.is_file() {
        let _ = std::fs::remove_file(&guard_path);
    }
    for (_, root) in agent_hosts() {
        let dir = root.join("skills").join("windows-gradle-queue");
        if dir.is_dir() {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
    Ok(inspect_setup(GuardMode::Off))
}

fn render_guard_script(exe_path: &str, mode: GuardMode) -> String {
    let escaped_exe = exe_path.replace('\\', "\\\\").replace('\'', "\\'");
    let strict_flag = if mode == GuardMode::Strict {
        "true"
    } else {
        "false"
    };
    format!(
        r#"// Managed by Windows-GradleQueueTools (zero-lock Fail-Fast bypass guard).
// Does NOT hold any file lock or block inside Gradle; 100% Configuration Cache safe.
if (gradle.parent != null) {{
    return
}}

def startSys = gradle.startParameter?.systemPropertiesArgs ?: [:]
if ('1'.equals(String.valueOf(startSys['windows.gradle.queue.broker']))) {{
    return
}}
if ('true'.equalsIgnoreCase(System.getProperty('idea.active')) || 'true'.equalsIgnoreCase(String.valueOf(startSys['idea.active']))) {{
    return
}}
def taskNames = gradle.startParameter?.taskNames ?: []
if (taskNames.isEmpty()) {{
    return
}}

boolean strictMode = {strict_flag}
boolean isAgent = (
    System.getenv('ANTIGRAVITY_AGENT') != null ||
    System.getenv('ANTIGRAVITY_CONVERSATION_ID') != null ||
    System.getenv('CURSOR_AGENT') != null ||
    System.getenv('CLAUDECODE') != null ||
    System.getenv('CODEX_CI') != null ||
    System.getenv('WINDSURF_AGENT') != null
)

if (!strictMode && !isAgent) {{
    return
}}

def repoDir = gradle.startParameter?.currentDir?.absolutePath ?: gradle.startParameter?.projectDir?.absolutePath ?: System.getProperty('user.dir')
def tasksArg = taskNames.join(' ')
def exePath = '{escaped_exe}'

throw new org.gradle.api.GradleException(
    "[GradleQueue] Direct gradlew invocation by an AI Agent is blocked to prevent multiple BUSY Gradle Daemons and OOM.\n" +
    "Use Windows-GradleQueueTools Local Broker instead:\n" +
    "  " + exePath + " run -p \"" + repoDir + "\" " + tasksArg + "\n" +
    "Or async (recommended for long builds):\n" +
    "  " + exePath + " submit -p \"" + repoDir + "\" --json " + tasksArg + "\n" +
    "  " + exePath + " wait <jobId> --timeout 300"
)
"#
    )
}

pub fn render_skill_md(exe_path: &str) -> String {
    format!(
        r#"---
name: windows-gradle-queue
description: >-
  Run Android/Gradle builds on this Windows machine through
  Windows-GradleQueueTools Local Broker so multiple Agents never deadlock on the
  same project or spawn multiple BUSY Gradle Daemons. Use whenever compiling,
  running unit tests, assembling APKs, or invoking gradlew/gradlew.bat.
---

# Windows Gradle Queue (Local Broker)

Do NOT invoke `gradlew` / `gradlew.bat` directly (direct Agent calls are rejected by the Fail-Fast guard). Always use:

`{exe_path}`

## Standard Usage (Single Command)

```powershell
"{exe_path}" run -p "<repo-absolute-path>" assembleDebug
```

## Long Builds (Async Submit + Wait, Immune to 10-Min Shell Timeout)

```powershell
# 1. Submit immediately (returns JSON with jobId)
"{exe_path}" submit -p "<repo-absolute-path>" --json assembleDebug

# 2. Wait in chunks (exit 0 = success, 124 = still running -> call wait again, other = Gradle exit code)
"{exe_path}" wait <jobId> --timeout 300
```

Pass Gradle flags starting with `-` after `--`. Check status with `status`, logs with `logs <jobId> --tail 100`, cancel with `cancel <jobId>`.
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_script_embeds_exe_and_mode() {
        let s = render_guard_script(r"D:\Tools\gradle-queue.exe", GuardMode::AgentOnly);
        assert!(s.contains("boolean strictMode = false"));
        assert!(s.contains("windows.gradle.queue.broker"));
        assert!(s.contains("ANTIGRAVITY_AGENT"));
        assert!(s.contains(r"D:\\Tools\\gradle-queue.exe"));
    }
}
