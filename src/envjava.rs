/// 校验并规范化 JDK 目录路径（必须含 bin\java.exe）。
pub fn resolve_java_home(path: &str) -> anyhow::Result<String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        anyhow::bail!("JDK path is empty");
    }
    let java = java_exe(trimmed);
    if !java.is_file() {
        anyhow::bail!("java.exe not found under {}", trimmed);
    }
    Ok(canonical(trimmed))
}

fn java_exe(home: &str) -> std::path::PathBuf {
    std::path::Path::new(home).join("bin").join("java.exe")
}

fn canonical(path: &str) -> String {
    std::fs::canonicalize(path)
        .unwrap_or_else(|_| std::path::PathBuf::from(path))
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_string()
}

/// 扫描根目录下所有 JDK（含 bin\java.exe），版本号从 release 文件读取（不启动 java）。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JdkInfo {
    pub path: String,
    pub version: String,
}

pub fn scan_jdks(root: &str) -> Vec<JdkInfo> {
    let mut out: Vec<JdkInfo> = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() || !path.join("bin").join("java.exe").is_file() {
            continue;
        }
        out.push(JdkInfo {
            path: canonical(&path.to_string_lossy()),
            version: read_release_version(&path),
        });
    }
    out.sort_by(|a, b| version_cmp(&b.version, &a.version));
    out
}

fn read_release_version(dir: &std::path::Path) -> String {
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
