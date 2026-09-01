//! T0：本机 JDK 清单。只浅扫设置里的根和可选常见位置，不启动 java.exe，不爬整盘。

use crate::paths;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JdkInfo {
    pub path: String,
    pub version: String,
    pub major: u32,
    pub source: String,
}

/// 校验 JDK 目录（必须含 java.exe 与 javac.exe）。
pub fn resolve_java_home(path: &str) -> anyhow::Result<String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        anyhow::bail!("JDK path is empty");
    }
    inspect_jdk(Path::new(trimmed), "pin")
        .map(|j| j.path)
        .ok_or_else(|| anyhow::anyhow!("java.exe/javac.exe not found under {}", trimmed))
}

/// 兼容旧调用：扫一个根的自身及其一层子目录。
pub fn scan_jdks(root: &str) -> Vec<JdkInfo> {
    scan_root_shallow(Path::new(root), root)
}

pub fn collect_inventory(jdk_roots: &[String], scan_well_known: bool) -> Vec<JdkInfo> {
    let mut by_path: BTreeMap<String, JdkInfo> = BTreeMap::new();
    for root in jdk_roots {
        let trimmed = root.trim();
        if trimmed.is_empty() {
            continue;
        }
        merge_all(&mut by_path, scan_root_shallow(Path::new(trimmed), trimmed));
    }
    if scan_well_known {
        for (path, source) in well_known_roots() {
            merge_all(&mut by_path, scan_root_shallow(&path, &source));
        }
        merge_all(&mut by_path, env_java_homes());
        merge_all(&mut by_path, registry_javasoft_homes());
    }
    let mut out: Vec<JdkInfo> = by_path.into_values().collect();
    out.sort_by(|a, b| {
        b.major
            .cmp(&a.major)
            .then_with(|| version_cmp(&b.version, &a.version))
            .then_with(|| a.path.cmp(&b.path))
    });
    out
}

/// 把设置里的 JAVA_HOME 并入清单（发现源，不是编译首选）。
pub fn merge_configured_home(list: &mut Vec<JdkInfo>, path: &str) {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return;
    }
    let Some(jdk) = inspect_jdk(Path::new(trimmed), "config:JAVA_HOME") else {
        return;
    };
    if list
        .iter()
        .any(|j| j.path.eq_ignore_ascii_case(&jdk.path))
    {
        return;
    }
    list.push(jdk);
}

pub fn inspect_jdk(dir: &Path, source: &str) -> Option<JdkInfo> {
    if !is_jdk_home(dir) {
        return None;
    }
    let version = read_release_version(dir);
    let major = parse_java_major(&version)?;
    Some(JdkInfo {
        path: canonical(&dir.to_string_lossy()),
        version,
        major,
        source: source.to_string(),
    })
}

pub fn parse_java_major(version: &str) -> Option<u32> {
    let parts: Vec<u32> = version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect();
    let first = *parts.first()?;
    if first == 1 {
        parts.get(1).copied()
    } else {
        Some(first)
    }
}

pub fn canonical(path: &str) -> String {
    std::fs::canonicalize(path)
        .unwrap_or_else(|_| PathBuf::from(path))
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_string()
}

fn is_jdk_home(dir: &Path) -> bool {
    dir.join("bin").join("java.exe").is_file() && dir.join("bin").join("javac.exe").is_file()
}

fn scan_root_shallow(root: &Path, source: &str) -> Vec<JdkInfo> {
    let mut out = Vec::new();
    if let Some(jdk) = inspect_jdk(root, source) {
        out.push(jdk);
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if let Some(jdk) = inspect_jdk(&path, source) {
            out.push(jdk);
        }
        if let Some(jdk) = inspect_jdk(&path.join("jbr"), source) {
            out.push(jdk);
        }
    }
    out
}

fn well_known_roots() -> Vec<(PathBuf, String)> {
    let mut roots = Vec::new();
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    let pf86 =
        std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into());
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let named = [
        (format!(r"{pf}\Java"), "well-known:ProgramFiles\\Java"),
        (
            format!(r"{pf}\Eclipse Adoptium"),
            "well-known:Eclipse Adoptium",
        ),
        (format!(r"{pf}\Microsoft"), "well-known:Microsoft"),
        (
            format!(r"{pf}\Amazon Corretto"),
            "well-known:Amazon Corretto",
        ),
        (format!(r"{pf}\Zulu"), "well-known:Zulu"),
        (format!(r"{pf}\BellSoft"), "well-known:BellSoft"),
        (
            format!(r"{pf}\Android\Android Studio\jbr"),
            "well-known:Android Studio jbr",
        ),
        (format!(r"{pf}\JetBrains"), "well-known:JetBrains"),
        (
            format!(r"{pf86}\Java"),
            "well-known:ProgramFiles(x86)\\Java",
        ),
    ];
    for (path, source) in named {
        roots.push((PathBuf::from(path), source.to_string()));
    }
    if !local.is_empty() {
        roots.push((
            PathBuf::from(format!(r"{local}\Programs\Android Studio\jbr")),
            "well-known:Local Android Studio jbr".into(),
        ));
        roots.push((
            PathBuf::from(format!(r"{local}\Programs")),
            "well-known:LocalAppData\\Programs".into(),
        ));
    }
    roots
}

fn env_java_homes() -> Vec<JdkInfo> {
    let mut out = Vec::new();
    for (name, value) in java_env_candidates() {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(jdk) = inspect_jdk(Path::new(trimmed), &format!("env:{name}")) {
            out.push(jdk);
        }
    }
    out
}

fn java_env_candidates() -> Vec<(String, String)> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    for (k, v) in std::env::vars() {
        if is_java_env_name(&k) {
            out.entry(k).or_insert(v);
        }
    }
    for (k, v) in paths::iter_registry_env_values() {
        if is_java_env_name(&k) {
            out.entry(k).or_insert(v);
        }
    }
    out.into_iter().collect()
}

fn is_java_env_name(name: &str) -> bool {
    let u = name.to_ascii_uppercase();
    u == "JAVA_HOME" || u == "JDK_HOME" || u.starts_with("JAVA_HOME_")
}

fn registry_javasoft_homes() -> Vec<JdkInfo> {
    let mut out = Vec::new();
    const KEYS: &[&str] = &[
        r"SOFTWARE\JavaSoft\JDK",
        r"SOFTWARE\WOW6432Node\JavaSoft\JDK",
        r"SOFTWARE\JavaSoft\Java Development Kit",
        r"SOFTWARE\WOW6432Node\JavaSoft\Java Development Kit",
    ];
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    for key_path in KEYS {
        let Ok(key) = hklm.open_subkey_with_flags(key_path, KEY_READ) else {
            continue;
        };
        if let Ok(home) = key.get_value::<String, _>("JavaHome") {
            if let Some(jdk) = inspect_jdk(Path::new(home.trim()), "registry:JavaSoft") {
                out.push(jdk);
            }
        }
        for sub in key.enum_keys().filter_map(Result::ok) {
            let Ok(child) = key.open_subkey_with_flags(&sub, KEY_READ) else {
                continue;
            };
            let Ok(home) = child.get_value::<String, _>("JavaHome") else {
                continue;
            };
            if let Some(jdk) = inspect_jdk(Path::new(home.trim()), "registry:JavaSoft") {
                out.push(jdk);
            }
        }
    }
    out
}

fn merge_all(into: &mut BTreeMap<String, JdkInfo>, items: Vec<JdkInfo>) {
    for item in items {
        let key = item.path.to_ascii_lowercase();
        into.entry(key).or_insert(item);
    }
}

fn read_release_version(dir: &Path) -> String {
    let Ok(raw) = std::fs::read_to_string(dir.join("release")) else {
        return String::new();
    };
    for line in raw.lines() {
        if let Some(rest) = line.trim().strip_prefix("JAVA_VERSION=") {
            return rest.trim_matches('"').to_string();
        }
    }
    String::new()
}

fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |s: &str| -> Vec<u64> {
        s.split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse().ok())
            .collect()
    };
    parse(a).cmp(&parse(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parse_major_handles_legacy_and_modern() {
        assert_eq!(parse_java_major("1.8.0_202"), Some(8));
        assert_eq!(parse_java_major("11.0.2"), Some(11));
        assert_eq!(parse_java_major("21.0.12"), Some(21));
        assert_eq!(parse_java_major(""), None);
        assert_eq!(parse_java_major("bogus"), None);
    }

    #[test]
    fn jre_without_javac_is_skipped() {
        let dir = temp_dir("jre");
        write_fake_java(&dir, "11.0.2", false);
        assert!(inspect_jdk(&dir, "test").is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn jdk_with_release_is_listed_and_deduped() {
        let root = temp_dir("root");
        let jdk = root.join("jdk-17");
        write_fake_java(&jdk, "17.0.2", true);
        let a = scan_jdks(&root.to_string_lossy());
        let b = collect_inventory(&[root.to_string_lossy().into()], false);
        let _ = fs::remove_dir_all(&root);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].major, 17);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].path, a[0].path);
    }

    #[test]
    fn configured_home_is_merged_not_duplicated() {
        let root = temp_dir("extra");
        let jdk = root.join("jdk-17");
        write_fake_java(&jdk, "17.0.2", true);
        let mut list = collect_inventory(&[root.to_string_lossy().into()], false);
        merge_configured_home(&mut list, &jdk.to_string_lossy());
        assert_eq!(list.len(), 1);
        let other = root.join("jdk-11");
        write_fake_java(&other, "11.0.2", true);
        merge_configured_home(&mut list, &other.to_string_lossy());
        let _ = fs::remove_dir_all(&root);
        assert_eq!(list.len(), 2);
        assert!(list.iter().any(|j| j.source == "config:JAVA_HOME"));
    }

    #[test]
    fn missing_release_is_not_in_pool() {
        let dir = temp_dir("norelease");
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::write(dir.join("bin").join("java.exe"), b"").unwrap();
        fs::write(dir.join("bin").join("javac.exe"), b"").unwrap();
        assert!(inspect_jdk(&dir, "test").is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    fn write_fake_java(dir: &Path, version: &str, with_javac: bool) {
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::write(dir.join("bin").join("java.exe"), b"").unwrap();
        if with_javac {
            fs::write(dir.join("bin").join("javac.exe"), b"").unwrap();
        }
        fs::write(dir.join("release"), format!("JAVA_VERSION=\"{version}\"\n")).unwrap();
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("gq-jdk-{}-{}-{tag}", std::process::id(), nanos));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }
}
