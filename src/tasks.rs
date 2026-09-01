use crate::config::QueueConfig;
use crate::jdk_inventory;
use crate::run::find_gradlew;
use crate::toolchain;
use serde::Serialize;
use std::collections::BTreeSet;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskScan {
    pub project_dir: String,
    pub has_wrapper: bool,
    pub tasks: Vec<String>,
    pub pending: bool,
    pub error: Option<String>,
}

pub fn preview_tasks(project_dir: &Path) -> TaskScan {
    let project = project_dir.display().to_string();
    if find_gradlew(project_dir).is_none() {
        return TaskScan {
            project_dir: project,
            has_wrapper: false,
            tasks: Vec::new(),
            pending: false,
            error: Some("gradlew".into()),
        };
    }
    TaskScan {
        project_dir: project,
        has_wrapper: true,
        tasks: heuristic_gradle_tasks(project_dir),
        pending: true,
        error: None,
    }
}

pub fn scan_tasks(project_dir: &Path) -> TaskScan {
    let mut scan = preview_tasks(project_dir);
    if !scan.has_wrapper {
        return scan;
    }
    let cfg = match QueueConfig::load() {
        Ok(c) => c,
        Err(err) => {
            scan.pending = false;
            scan.error = Some(err.to_string());
            return scan;
        }
    };
    let wrapper = match find_gradlew(project_dir) {
        Some(p) => p,
        None => return scan,
    };
    let repo = wrapper.parent().unwrap_or(project_dir);
    let java_home = match toolchain::resolve_toolchain(
        repo,
        &cfg.jdk_roots,
        cfg.scan_well_known_jdks,
        Some(cfg.java_home.as_str()),
        None,
    ) {
        Ok(ok) => ok.jdk.path,
        Err(err) => {
            scan.pending = false;
            scan.error = Some(toolchain::format_match_error(cfg.locale, &err));
            return scan;
        }
    };
    match list_gradle_tasks(project_dir, &java_home) {
        Ok(tasks) if !tasks.is_empty() => {
            scan.tasks = tasks;
            scan.pending = false;
            scan.error = None;
        }
        Ok(_) => {
            scan.pending = false;
            if scan.tasks.is_empty() {
                scan.error = Some("empty".into());
            }
        }
        Err(err) => {
            scan.pending = false;
            if scan.tasks.is_empty() {
                scan.error = Some(err.to_string());
            }
        }
    }
    scan
}

pub fn heuristic_gradle_tasks(project_dir: &Path) -> Vec<String> {
    let repo = find_gradlew(project_dir)
        .and_then(|wrapper| wrapper.parent().map(|parent| parent.to_path_buf()))
        .unwrap_or_else(|| project_dir.to_path_buf());
    sort_tasks(android_heuristic_tasks(&repo))
}

pub fn list_gradle_tasks(project_dir: &Path, java_home: &str) -> anyhow::Result<Vec<String>> {
    let wrapper =
        find_gradlew(project_dir).ok_or_else(|| anyhow::anyhow!("gradlew.bat not found"))?;
    let repo = wrapper.parent().unwrap_or(project_dir);
    let mut names = android_heuristic_tasks(repo);
    if let Ok(from_gradle) = query_gradle_tasks(&wrapper, repo, java_home) {
        names.extend(from_gradle);
    } else if names.is_empty() {
        names.extend(query_gradle_tasks(&wrapper, repo, java_home)?);
    }
    Ok(sort_tasks(names))
}

fn query_gradle_tasks(wrapper: &Path, repo: &Path, java_home: &str) -> anyhow::Result<Vec<String>> {
    let java_home = jdk_inventory::resolve_java_home(java_home)?;
    let path = format!(
        "{java_home}\\bin;{}",
        std::env::var("PATH").unwrap_or_default()
    );
    let output = Command::new(wrapper)
        .args(["tasks", "--console=plain"])
        .current_dir(repo)
        .env("JAVA_HOME", java_home)
        .env("PATH", path)
        .env("WINDOWS_GRADLE_QUEUE_SKIP", "1")
        .stdin(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() && parse_task_lines(&stdout).is_empty() {
        anyhow::bail!(
            "{}",
            stderr.lines().last().unwrap_or("gradlew tasks failed")
        );
    }
    Ok(parse_task_lines(&stdout))
}

fn parse_task_lines(stdout: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in stdout.lines() {
        let line = line.trim();
        let Some((name, rest)) = line.split_once(" - ") else {
            continue;
        };
        if rest.is_empty() || !is_task_name(name) || !keep_task(name) {
            continue;
        }
        names.push(name.to_string());
    }
    names
}

fn is_task_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == ':' || c == '_' || c == '-')
}

fn keep_task(name: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "assemble",
        "bundle",
        "install",
        "uninstall",
        "lint",
        "test",
        "connected",
        "package",
        "compile",
    ];
    const EXACT: &[&str] = &["clean", "check", "build", "assemble", "buildNeeded"];
    let short = name.rsplit(':').next().unwrap_or(name);
    EXACT.contains(&short) || PREFIXES.iter().any(|p| short.starts_with(p))
}

fn android_heuristic_tasks(repo: &Path) -> Vec<String> {
    let mut names = BTreeSet::new();
    names.insert("clean".into());
    names.insert("assemble".into());
    let app_files = [
        repo.join("app").join("build.gradle"),
        repo.join("app").join("build.gradle.kts"),
        repo.join("build.gradle"),
        repo.join("build.gradle.kts"),
    ];
    let mut text = String::new();
    for path in app_files {
        if let Ok(raw) = std::fs::read_to_string(path) {
            text.push_str(&raw);
            text.push('\n');
        }
    }
    if text.is_empty() {
        return names.into_iter().collect();
    }
    let types = capture_block_ids(&text, "buildTypes");
    let flavors = capture_block_ids(&text, "productFlavors");
    let mut build_types = if types.is_empty() {
        vec!["debug".into(), "release".into()]
    } else {
        types
    };
    if !build_types.iter().any(|ty| ty == "debug") {
        build_types.insert(0, "debug".into());
    }
    if !build_types.iter().any(|ty| ty == "release") {
        build_types.push("release".into());
    }
    if flavors.is_empty() {
        for ty in &build_types {
            names.insert(format!("assemble{}", cap(ty)));
        }
    } else {
        for flavor in &flavors {
            for ty in &build_types {
                names.insert(format!("assemble{}{}", cap(flavor), cap(ty)));
            }
        }
    }
    names.into_iter().collect()
}

fn capture_block_ids(text: &str, header: &str) -> Vec<String> {
    let Some(start) = text.find(header) else {
        return Vec::new();
    };
    let slice = &text[start..];
    let Some(brace) = slice.find('{') else {
        return Vec::new();
    };
    let mut depth = 0;
    let mut end = brace;
    for (i, c) in slice[brace..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = brace + i;
                    break;
                }
            }
            _ => {}
        }
    }
    let body = &slice[brace + 1..end];
    let skip = [
        "debug",
        "release",
        "initWith",
        "matchingFallbacks",
        "dimension",
        "applicationIdSuffix",
        "versionNameSuffix",
        "signingConfig",
        "minifyEnabled",
        "proguardFiles",
        "ndk",
        "jniDebuggable",
        "isMinifyEnabled",
        "isDebuggable",
        "create",
        "getByName",
        "maybeCreate",
        "named",
    ];
    let mut ids = Vec::new();
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('/') || trimmed.starts_with('*') || trimmed.starts_with("if ") {
            continue;
        }
        let token = trimmed
            .split(|c: char| c == '{' || c == '(' || c.is_whitespace())
            .next()
            .unwrap_or("");
        if token.len() < 2 || !token.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        if skip.contains(&token) {
            if token == "debug" || token == "release" {
                if !ids.contains(&token.to_string()) {
                    ids.push(token.to_string());
                }
            }
            continue;
        }
        if !ids.contains(&token.to_string()) {
            ids.push(token.to_string());
        }
    }
    ids
}

fn cap(raw: &str) -> String {
    let mut chars = raw.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn sort_tasks(names: Vec<String>) -> Vec<String> {
    let mut set: BTreeSet<String> = names.into_iter().collect();
    let mut ordered = Vec::new();
    for prefer in [
        "assembleDebug",
        "assembleRelease",
        "assemble",
        "clean",
        "build",
    ] {
        if set.remove(prefer) {
            ordered.push(prefer.to_string());
        }
    }
    ordered.extend(set);
    ordered
}
