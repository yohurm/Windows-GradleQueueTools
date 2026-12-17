use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;

static TMP_NONCE: AtomicU64 = AtomicU64::new(1);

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

pub fn data_root() -> PathBuf {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| {
        let profile = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
        format!("{profile}\\AppData\\Local")
    });
    PathBuf::from(local).join("WindowsGradleQueueTools")
}

pub fn broker_lock_path() -> PathBuf {
    data_root().join("broker.lock")
}

pub fn broker_meta_path() -> PathBuf {
    data_root().join("broker.json")
}

pub fn lanes_root() -> PathBuf {
    data_root().join("lanes")
}

pub fn lane_daemon_dir(lane_id: u32) -> PathBuf {
    lanes_root().join(format!("lane-{lane_id}")).join("daemon")
}

pub fn lane_gradle_home_dir(lane_id: u32) -> PathBuf {
    lanes_root()
        .join(format!("lane-{lane_id}"))
        .join("gradle-home")
}

pub fn projects_lock_root() -> PathBuf {
    data_root().join("projects")
}

pub fn project_lock_path(project_key: &str) -> PathBuf {
    let digest = sha256_short(project_key);
    projects_lock_root().join(format!("{digest}.lock"))
}

pub fn jobs_root() -> PathBuf {
    data_root().join("jobs")
}

pub fn job_log_path(job_id: &str) -> PathBuf {
    jobs_root().join(format!("{job_id}.log"))
}

pub fn pipe_name() -> String {
    if let Ok(override_name) = std::env::var("WINDOWS_GRADLE_QUEUE_PIPE") {
        let trimmed = override_name.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| "default".into());
    let tag = sha256_short(&user.to_ascii_lowercase());
    format!(r"\\.\pipe\WindowsGradleQueue.{tag}")
}

pub fn sha256_short(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let full = hex::encode(hasher.finalize());
    full[..16].to_string()
}

pub fn strip_unc(path: PathBuf) -> PathBuf {
    let s = path.to_string_lossy();
    PathBuf::from(s.trim_start_matches(r"\\?\"))
}

pub fn canonical_path(path: &Path) -> PathBuf {
    match std::fs::canonicalize(path) {
        Ok(c) => strip_unc(c),
        Err(_) => path.to_path_buf(),
    }
}

/// Returns `(canonical_repo_root, normalized_case_insensitive_key)`.
pub fn normalize_project_key(path: &Path) -> (PathBuf, String) {
    let canon = canonical_path(path);
    let key = canon
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    (canon, key)
}

pub fn find_gradlew(start: &Path) -> Option<PathBuf> {
    let mut dir = canonical_path(start);
    for _ in 0..8 {
        let candidate = dir.join("gradlew.bat");
        if candidate.is_file() {
            return Some(candidate);
        }
        if !dir.pop() {
            break;
        }
    }
    None
}

fn is_transient_win_io_error(err: &std::io::Error) -> bool {
    if err.kind() == std::io::ErrorKind::PermissionDenied {
        return true;
    }
    matches!(err.raw_os_error(), Some(5 | 32 | 33))
}

pub fn read_to_string_retry(path: &Path) -> std::io::Result<String> {
    let mut last_err = None;
    for attempt in 0..6 {
        match std::fs::read_to_string(path) {
            Ok(text) => return Ok(text),
            Err(err) if is_transient_win_io_error(&err) && attempt < 5 => {
                last_err = Some(err);
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(err) => return Err(err),
        }
    }
    Err(last_err.unwrap_or_else(|| std::io::Error::other("read retry exhausted")))
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("tmp");
    let pid = std::process::id();
    let nonce = TMP_NONCE.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(".{name}.tmp.{pid}.{nonce}"));
    std::fs::write(&tmp, bytes)?;

    let mut last_err = None;
    for attempt in 0..6 {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(err) if is_transient_win_io_error(&err) && attempt < 5 => {
                last_err = Some(err);
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(err) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(err);
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err(last_err.unwrap_or_else(|| std::io::Error::other("atomic_write rename failed")))
}

pub fn gradle_user_home() -> PathBuf {
    if let Some(home) = env_from_registry("GRADLE_USER_HOME") {
        return PathBuf::from(home);
    }
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into())).join(".gradle")
}

pub fn guard_init_script_path() -> PathBuf {
    gradle_user_home()
        .join("init.d")
        .join("windows-gradle-queue-guard.gradle")
}

pub fn legacy_hook_path() -> PathBuf {
    gradle_user_home()
        .join("init.d")
        .join("windows-gradle-queue.gradle")
}

fn env_from_registry(name: &str) -> Option<String> {
    if let Ok(v) = std::env::var(name) {
        let t = v.trim();
        if !t.is_empty() {
            return Some(expand_env(t));
        }
    }
    read_registry_env(HKEY_CURRENT_USER, "Environment", name)
        .or_else(|| {
            read_registry_env(
                HKEY_LOCAL_MACHINE,
                r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
                name,
            )
        })
        .map(|v| expand_env(v.trim()))
        .filter(|v| !v.is_empty())
}

fn read_registry_env(hive: winreg::HKEY, path: &str, name: &str) -> Option<String> {
    let key = RegKey::predef(hive)
        .open_subkey_with_flags(path, KEY_READ)
        .ok()?;
    key.get_value(name).ok()
}

/// 用户 + 机器注册表 Environment 里的全部值（展开 REG_EXPAND_SZ）。
/// JDK 清单把 JAVA_HOME / JAVA_HOME_* 当发现源，不把它们当成选中结果。
pub(crate) fn iter_registry_env_values() -> Vec<(String, String)> {
    let mut out = Vec::new();
    push_registry_env(&mut out, HKEY_CURRENT_USER, "Environment");
    push_registry_env(
        &mut out,
        HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
    );
    out
}

fn push_registry_env(out: &mut Vec<(String, String)>, hive: winreg::HKEY, path: &str) {
    let Ok(key) = RegKey::predef(hive).open_subkey_with_flags(path, KEY_READ) else {
        return;
    };
    for (name, _) in key.enum_values().filter_map(Result::ok) {
        let Ok(raw) = key.get_value::<String, _>(&name) else {
            continue;
        };
        let expanded = expand_env(raw.trim());
        if !name.is_empty() && !expanded.is_empty() {
            out.push((name, expanded));
        }
    }
}

fn expand_env(raw: &str) -> String {
    let wide: Vec<u16> = raw.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = vec![0u16; 32 * 1024];
    let n = unsafe {
        windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW(
            wide.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    };
    if n == 0 || (n as usize) > buf.len() {
        return raw.to_string();
    }
    String::from_utf16_lossy(&buf[..n as usize - 1])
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
    format!(
        "{prefix}{}\\...\\{}",
        normals[0],
        normals[normals.len() - 1]
    )
}

pub fn split_quoted_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut in_token = false;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == '\\' && q == '"' {
                    if let Some(&next) = chars.peek() {
                        if next == '"' || next == '\\' {
                            current.push(next);
                            chars.next();
                            continue;
                        }
                    }
                }
                if c == q {
                    quote = None;
                } else {
                    current.push(c);
                }
            }
            None => {
                if c == '"' || c == '\'' {
                    quote = Some(c);
                    in_token = true;
                } else if c.is_whitespace() {
                    if in_token {
                        args.push(std::mem::take(&mut current));
                        in_token = false;
                    }
                } else {
                    current.push(c);
                    in_token = true;
                }
            }
        }
    }
    if in_token {
        args.push(current);
    }
    args
}
