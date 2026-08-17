use std::path::{Path, PathBuf};

pub fn queue_home() -> PathBuf {
    if let Ok(p) = std::env::var("WINDOWS_GRADLE_QUEUE_HOME") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(mut dir) = exe.parent().map(Path::to_path_buf) {
            for _ in 0..8 {
                if dir.join("config").join("config.example.json").is_file()
                    || dir.join("config").join("config.json").is_file()
                {
                    return dir;
                }
                if !dir.pop() {
                    break;
                }
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn config_path() -> PathBuf {
    queue_home().join("config").join("config.json")
}

pub fn config_example_path() -> PathBuf {
    queue_home().join("config").join("config.example.json")
}

pub fn hook_template_path() -> PathBuf {
    queue_home()
        .join("init.d")
        .join("windows-gradle-queue.gradle.template")
}

pub fn slot_root() -> PathBuf {
    data_root().join("slots")
}

pub fn data_root() -> PathBuf {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| {
        let profile = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
        format!("{profile}\\AppData\\Local")
    });
    PathBuf::from(local).join("WindowsGradleQueueTools")
}

pub fn job_queue_path() -> PathBuf {
    data_root().join("queue.json")
}

pub fn job_queue_lock_path() -> PathBuf {
    data_root().join("queue.lock")
}

pub fn gradle_user_home() -> PathBuf {
    for scope in [
        std::env::var("GRADLE_USER_HOME").ok(),
        env_from_registry("GRADLE_USER_HOME"),
    ]
    .into_iter()
    .flatten()
    {
        let trimmed = scope.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into())).join(".gradle")
}

pub fn hook_path() -> PathBuf {
    gradle_user_home()
        .join("init.d")
        .join("windows-gradle-queue.gradle")
}

fn env_from_registry(name: &str) -> Option<String> {
    crate::envjava::read_user_or_machine(name)
}

/// `D:\A_yoprogram\Github_Gallery\Foo` -> `D:\A_yoprogram\...\Foo`
pub fn shorten_project_path(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let path = Path::new(raw);
    let normals: Vec<String> = path
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if normals.len() <= 2 {
        return raw.replace('/', "\\");
    }
    let mut prefix = String::new();
    for c in path.components() {
        match c {
            std::path::Component::Prefix(p) => {
                prefix.push_str(&p.as_os_str().to_string_lossy());
            }
            std::path::Component::RootDir => {
                if !prefix.ends_with('\\') {
                    prefix.push('\\');
                }
            }
            std::path::Component::Normal(_) => break,
            _ => {}
        }
    }
    format!("{prefix}{}\\...\\{}", normals[0], normals[normals.len() - 1])
}

