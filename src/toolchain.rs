//! T1 只读工程需求 + T2 与本机 JDK 清单匹配。不写业务仓库。

use crate::i18n::{self, Locale};
use crate::jdk_inventory::{
    collect_inventory, inspect_jdk, merge_configured_home, JdkInfo,
};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct GradleVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl GradleVer {
    pub fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    pub fn display(self) -> String {
        if self.patch == 0 {
            format!("{}.{}", self.major, self.minor)
        } else {
            format!("{}.{}.{}", self.major, self.minor, self.patch)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolchainNeed {
    pub gradle: GradleVer,
    pub gradle_label: String,
    pub java_min: u32,
    pub java_max: u32,
    pub notes: Vec<String>,
}

impl ToolchainNeed {
    pub fn contains(&self, major: u32) -> bool {
        major >= self.java_min && major <= self.java_max
    }

    pub fn range_label(&self) -> String {
        if self.java_min == self.java_max {
            format!("Java {}", self.java_min)
        } else {
            format!("Java {}–{}", self.java_min, self.java_max)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchReason {
    Pin,
    Auto,
}

#[derive(Debug, Clone)]
pub struct MatchOk {
    pub jdk: JdkInfo,
    pub reason: MatchReason,
    pub need: ToolchainNeed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchError {
    GradleUnreadable {
        detail: String,
    },
    ProjectConflict {
        need: String,
        detail: String,
    },
    NoJdks {
        roots: Vec<String>,
    },
    NoCompatible {
        need: ToolchainNeed,
        found: Vec<JdkInfo>,
    },
    PinInvalid {
        path: String,
        reason: String,
    },
    PinOutOfRange {
        path: String,
        major: u32,
        need: ToolchainNeed,
    },
}

impl MatchError {
    pub fn exit_code(&self) -> i32 {
        match self {
            MatchError::GradleUnreadable { .. } => 4,
            _ => 3,
        }
    }
}

const LTS: &[u32] = &[21, 17, 11, 8];

/// Official compatibility inverted: which Java majors can run this Gradle.
/// Java 8–16 stop at Gradle 8.14.x; 17+ have no upper bound in the current table.
fn java_range_for_gradle(g: GradleVer) -> Option<(u32, u32)> {
    let rows: &[(u32, GradleVer, Option<GradleVer>)] = &[
        (
            8,
            GradleVer::new(2, 0, 0),
            Some(GradleVer::new(8, 14, u32::MAX)),
        ),
        (
            9,
            GradleVer::new(4, 3, 0),
            Some(GradleVer::new(8, 14, u32::MAX)),
        ),
        (
            10,
            GradleVer::new(4, 7, 0),
            Some(GradleVer::new(8, 14, u32::MAX)),
        ),
        (
            11,
            GradleVer::new(5, 0, 0),
            Some(GradleVer::new(8, 14, u32::MAX)),
        ),
        (
            12,
            GradleVer::new(5, 4, 0),
            Some(GradleVer::new(8, 14, u32::MAX)),
        ),
        (
            13,
            GradleVer::new(6, 0, 0),
            Some(GradleVer::new(8, 14, u32::MAX)),
        ),
        (
            14,
            GradleVer::new(6, 3, 0),
            Some(GradleVer::new(8, 14, u32::MAX)),
        ),
        (
            15,
            GradleVer::new(6, 7, 0),
            Some(GradleVer::new(8, 14, u32::MAX)),
        ),
        (
            16,
            GradleVer::new(7, 0, 0),
            Some(GradleVer::new(8, 14, u32::MAX)),
        ),
        (17, GradleVer::new(7, 3, 0), None),
        (18, GradleVer::new(7, 5, 0), None),
        (19, GradleVer::new(7, 6, 0), None),
        (20, GradleVer::new(8, 3, 0), None),
        (21, GradleVer::new(8, 5, 0), None),
        (22, GradleVer::new(8, 8, 0), None),
        (23, GradleVer::new(8, 10, 0), None),
        (24, GradleVer::new(8, 14, 0), None),
        (25, GradleVer::new(9, 1, 0), None),
        (26, GradleVer::new(9, 4, 0), None),
    ];
    let mut min = u32::MAX;
    let mut max = 0u32;
    for &(java, gmin, gmax) in rows {
        if g < gmin {
            continue;
        }
        if let Some(upper) = gmax {
            if g > upper {
                continue;
            }
        }
        min = min.min(java);
        max = max.max(java);
    }
    if min == u32::MAX {
        None
    } else {
        Some((min, max))
    }
}

pub fn parse_gradle_version(raw: &str) -> Option<GradleVer> {
    let idx = raw.find("gradle-")?;
    let rest = &raw[idx + 7..];
    parse_dotted_version(rest)
}

fn parse_dotted_version(s: &str) -> Option<GradleVer> {
    let mut nums = [0u32; 3];
    let mut n = 0usize;
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            cur.push(c);
            continue;
        }
        if c == '.' && n < 3 && !cur.is_empty() {
            nums[n] = cur.parse().ok()?;
            n += 1;
            cur.clear();
            if n == 3 {
                break;
            }
            continue;
        }
        if !cur.is_empty() && n < 3 {
            nums[n] = cur.parse().ok()?;
            n += 1;
            cur.clear();
        }
        break;
    }
    if n < 3 && !cur.is_empty() {
        nums[n] = cur.parse().ok()?;
        n += 1;
    }
    if n == 0 || nums[0] == 0 {
        None
    } else {
        Some(GradleVer::new(nums[0], nums[1], nums[2]))
    }
}

pub fn probe_requirement(repo_root: &Path) -> Result<ToolchainNeed, MatchError> {
    let props = repo_root
        .join("gradle")
        .join("wrapper")
        .join("gradle-wrapper.properties");
    let raw = std::fs::read_to_string(&props).map_err(|_| MatchError::GradleUnreadable {
        detail: props.display().to_string(),
    })?;
    let url = distribution_url(&raw).ok_or_else(|| MatchError::GradleUnreadable {
        detail: "distributionUrl missing".into(),
    })?;
    let gradle = parse_gradle_version(&url).ok_or_else(|| MatchError::GradleUnreadable {
        detail: url.clone(),
    })?;
    let (mut java_min, java_max) =
        java_range_for_gradle(gradle).ok_or_else(|| MatchError::GradleUnreadable {
            detail: format!("no Java range for Gradle {}", gradle.display()),
        })?;
    let mut notes = vec![format!(
        "Gradle {} → {}",
        gradle.display(),
        if java_min == java_max {
            format!("Java {java_min}")
        } else {
            format!("Java {java_min}–{java_max}")
        }
    )];
    let hint_text = read_hint_files(repo_root);
    if let Some(agp) = parse_max_agp(&hint_text) {
        let floor = agp_min_java(agp);
        notes.push(format!("AGP {} → min Java {floor}", agp.display()));
        java_min = java_min.max(floor);
    }
    if let Some(src) = parse_source_java(&hint_text) {
        notes.push(format!("source/toolchain Java {src}"));
        java_min = java_min.max(src);
    }
    if java_min > java_max {
        return Err(MatchError::ProjectConflict {
            need: format!(
                "Gradle {} runs Java up to {java_max}, hints require {java_min}",
                gradle.display()
            ),
            detail: notes.join("; "),
        });
    }
    Ok(ToolchainNeed {
        gradle,
        gradle_label: gradle.display(),
        java_min,
        java_max,
        notes,
    })
}

pub fn match_jdk(
    need: ToolchainNeed,
    inventory: &[JdkInfo],
    pin: Option<&str>,
) -> Result<MatchOk, MatchError> {
    let list = inventory.to_vec();
    if let Some(raw) = pin.map(str::trim).filter(|s| !s.is_empty()) {
        let jdk = inspect_jdk(Path::new(raw), "pin").ok_or_else(|| MatchError::PinInvalid {
            path: raw.to_string(),
            reason: "java.exe/javac.exe/release missing".into(),
        })?;
        if !need.contains(jdk.major) {
            return Err(MatchError::PinOutOfRange {
                path: jdk.path,
                major: jdk.major,
                need,
            });
        }
        return Ok(MatchOk {
            jdk,
            reason: MatchReason::Pin,
            need,
        });
    }
    if list.is_empty() {
        return Err(MatchError::NoJdks { roots: Vec::new() });
    }
    let compatible: Vec<JdkInfo> = list
        .iter()
        .filter(|j| need.contains(j.major))
        .cloned()
        .collect();
    if compatible.is_empty() {
        return Err(MatchError::NoCompatible { need, found: list });
    }
    Ok(MatchOk {
        jdk: pick_auto(&compatible),
        reason: MatchReason::Auto,
        need,
    })
}

pub fn resolve_toolchain(
    repo_root: &Path,
    jdk_roots: &[String],
    scan_well_known: bool,
    extra_home: Option<&str>,
    pin: Option<&str>,
) -> Result<MatchOk, MatchError> {
    let need = probe_requirement(repo_root)?;
    let mut inventory = collect_inventory(jdk_roots, scan_well_known);
    if let Some(raw) = extra_home {
        merge_configured_home(&mut inventory, raw);
    }
    match_jdk(need, &inventory, pin).map_err(|err| match err {
        MatchError::NoJdks { .. } => MatchError::NoJdks {
            roots: jdk_roots.to_vec(),
        },
        other => other,
    })
}

pub fn log_match(locale: Locale, ok: &MatchOk) {
    let why = match ok.reason {
        MatchReason::Pin => "pin",
        MatchReason::Auto => "auto",
    };
    i18n::log(
        locale,
        "jdk_matched",
        &format!(
            "gradle={} {} java={} ({}) path={}",
            ok.need.gradle_label,
            ok.need.range_label(),
            ok.jdk.major,
            why,
            ok.jdk.path
        ),
    );
}

pub fn log_match_error(locale: Locale, err: &MatchError) {
    match err {
        MatchError::GradleUnreadable { detail } => {
            i18n::log(locale, "error_gradle_version", detail);
        }
        MatchError::ProjectConflict { need, detail } => {
            i18n::log(
                locale,
                "error_project_conflict",
                &format!("{need}; {detail}"),
            );
        }
        MatchError::NoJdks { roots } => {
            i18n::log(locale, "error_jdk_none", "");
            if !roots.is_empty() {
                i18n::log(locale, "jdk_scan_roots", &roots.join("; "));
            }
            i18n::log(locale, "jdk_scan_hint", "");
        }
        MatchError::NoCompatible { need, found } => {
            i18n::log(
                locale,
                "error_jdk_incompatible",
                &format!("Gradle {} needs {}", need.gradle_label, need.range_label()),
            );
            i18n::log(locale, "jdk_found", &format_found(found));
            i18n::log(
                locale,
                "jdk_need_major",
                &format!("{}–{}", need.java_min, need.java_max),
            );
            i18n::log(locale, "jdk_scan_hint", "");
        }
        MatchError::PinInvalid { path, reason } => {
            i18n::log(
                locale,
                "error_jdk_pin_invalid",
                &format!("{path} ({reason})"),
            );
        }
        MatchError::PinOutOfRange { path, major, need } => {
            i18n::log(
                locale,
                "error_jdk_pin_range",
                &format!(
                    "{path} is Java {major}; Gradle {} needs {}",
                    need.gradle_label,
                    need.range_label()
                ),
            );
        }
    }
}

pub fn format_match_error(locale: Locale, err: &MatchError) -> String {
    match err {
        MatchError::GradleUnreadable { detail } => {
            format!("{} {detail}", i18n::t(locale, "error_gradle_version"))
        }
        MatchError::ProjectConflict { need, detail } => {
            format!(
                "{} {need}; {detail}",
                i18n::t(locale, "error_project_conflict")
            )
        }
        MatchError::NoJdks { roots } => {
            format!(
                "{} {} {}",
                i18n::t(locale, "error_jdk_none"),
                roots.join("; "),
                i18n::t(locale, "jdk_scan_hint")
            )
        }
        MatchError::NoCompatible { need, found } => {
            format!(
                "{} Gradle {} {} ; {} {}",
                i18n::t(locale, "error_jdk_incompatible"),
                need.gradle_label,
                need.range_label(),
                i18n::t(locale, "jdk_found"),
                format_found(found)
            )
        }
        MatchError::PinInvalid { path, reason } => {
            format!(
                "{} {path} ({reason})",
                i18n::t(locale, "error_jdk_pin_invalid")
            )
        }
        MatchError::PinOutOfRange { path, major, need } => {
            format!(
                "{} {path} Java {major}; Gradle {} {}",
                i18n::t(locale, "error_jdk_pin_range"),
                need.gradle_label,
                need.range_label()
            )
        }
    }
}

fn format_found(found: &[JdkInfo]) -> String {
    if found.is_empty() {
        return "—".into();
    }
    found
        .iter()
        .map(|j| format!("{} ({})", j.major, j.path))
        .collect::<Vec<_>>()
        .join("; ")
}

fn pick_auto(compatible: &[JdkInfo]) -> JdkInfo {
    let lts: Vec<&JdkInfo> = compatible
        .iter()
        .filter(|j| LTS.contains(&j.major))
        .collect();
    let pool: Vec<&JdkInfo> = if lts.is_empty() {
        compatible.iter().collect()
    } else {
        lts
    };
    pool.iter()
        .copied()
        .max_by(|a, b| {
            a.major
                .cmp(&b.major)
                .then_with(|| version_rank(&a.version).cmp(&version_rank(&b.version)))
                .then_with(|| prefer_configured(&a.source).cmp(&prefer_configured(&b.source)))
        })
        .unwrap()
        .clone()
}

fn prefer_configured(source: &str) -> bool {
    !source.starts_with("well-known")
        && !source.starts_with("env:")
        && !source.starts_with("registry:")
        && source != "pin"
}

fn version_rank(s: &str) -> Vec<u64> {
    s.split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse().ok())
        .collect()
}

fn distribution_url(raw: &str) -> Option<String> {
    for line in raw.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("distributionUrl=") {
            return Some(rest.replace('\\', ""));
        }
    }
    None
}

fn read_hint_files(repo: &Path) -> String {
    let files = [
        repo.join("gradle").join("libs.versions.toml"),
        repo.join("settings.gradle"),
        repo.join("settings.gradle.kts"),
        repo.join("build.gradle"),
        repo.join("build.gradle.kts"),
        repo.join("app").join("build.gradle"),
        repo.join("app").join("build.gradle.kts"),
    ];
    let mut text = String::new();
    for path in files {
        if let Ok(raw) = std::fs::read_to_string(path) {
            text.push_str(&raw);
            text.push('\n');
        }
    }
    text
}

fn parse_max_agp(text: &str) -> Option<GradleVer> {
    let mut best: Option<GradleVer> = None;
    for needle in [
        "com.android.tools.build:gradle:",
        "id(\"com.android.application\") version ",
        "id('com.android.application') version ",
        "id \"com.android.application\" version ",
        "id 'com.android.application' version ",
        "agp = ",
        "agp=",
        "androidGradlePlugin = ",
    ] {
        let mut rest = text;
        while let Some(idx) = rest.find(needle) {
            let after = rest[idx + needle.len()..]
                .trim_start()
                .trim_start_matches(|c| c == '"' || c == '\'');
            if let Some(v) = parse_dotted_version(after) {
                if needle.starts_with("agp") && v.major > 20 {
                    rest = &rest[idx + needle.len()..];
                    continue;
                }
                best = Some(best.map(|b| b.max(v)).unwrap_or(v));
            }
            rest = &rest[idx + needle.len()..];
        }
    }
    best
}

fn agp_min_java(agp: GradleVer) -> u32 {
    if agp.major >= 8 {
        17
    } else if agp.major >= 7 {
        11
    } else {
        8
    }
}

fn parse_source_java(text: &str) -> Option<u32> {
    let mut best = 0u32;
    let mut rest = text;
    while let Some(idx) = rest.find("JavaVersion.VERSION_") {
        let after = &rest[idx + "JavaVersion.VERSION_".len()..];
        let token: String = after
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if let Some(n) = java_version_token(&token) {
            best = best.max(n);
        }
        rest = &rest[idx + 1..];
    }
    rest = text;
    while let Some(idx) = rest.find("JavaLanguageVersion.of(") {
        let after = &rest[idx + "JavaLanguageVersion.of(".len()..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<u32>() {
            best = best.max(n);
        }
        rest = &rest[idx + 1..];
    }
    rest = text;
    for needle in ["jvmTarget = ", "jvmTarget=", "jvmTarget.set("] {
        let mut slice = rest;
        while let Some(idx) = slice.find(needle) {
            let after = slice[idx + needle.len()..]
                .trim_start()
                .trim_start_matches(|c| c == '"' || c == '\'');
            let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u32>() {
                if (8..=26).contains(&n) {
                    best = best.max(n);
                }
            }
            slice = &slice[idx + 1..];
        }
    }
    if best == 0 {
        None
    } else {
        Some(best)
    }
}

fn java_version_token(token: &str) -> Option<u32> {
    if let Some(rest) = token.strip_prefix("1_") {
        return rest.parse().ok();
    }
    token.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parse_wrapper_urls() {
        assert_eq!(
            parse_gradle_version("https://services.gradle.org/distributions/gradle-7.5.1-bin.zip"),
            Some(GradleVer::new(7, 5, 1))
        );
        assert_eq!(
            parse_gradle_version(r"https\://services.gradle.org/distributions/gradle-8.7-all.zip"),
            Some(GradleVer::new(8, 7, 0))
        );
        assert_eq!(parse_gradle_version("gradle-wrapper.jar"), None);
    }

    #[test]
    fn gradle_75_cannot_run_21() {
        let (min, max) = java_range_for_gradle(GradleVer::new(7, 5, 0)).unwrap();
        assert_eq!(min, 8);
        assert_eq!(max, 18);
        assert!(!(21 >= min && 21 <= max));
    }

    #[test]
    fn gradle_87_can_run_21() {
        let (min, max) = java_range_for_gradle(GradleVer::new(8, 7, 0)).unwrap();
        assert!(min <= 17);
        assert!(max >= 21);
        assert!(max < 22);
    }

    #[test]
    fn gradle_9_min_17() {
        let (min, max) = java_range_for_gradle(GradleVer::new(9, 0, 0)).unwrap();
        assert_eq!(min, 17);
        assert!(max >= 24);
    }

    #[test]
    fn probe_reads_wrapper_and_agp_floor() {
        let dir = temp_repo();
        write_wrapper(&dir, "7.5.1");
        fs::write(
            dir.join("build.gradle"),
            "compileOptions { sourceCompatibility JavaVersion.VERSION_21 }\n",
        )
        .unwrap();
        let err = probe_requirement(&dir).unwrap_err();
        let _ = fs::remove_dir_all(&dir);
        match err {
            MatchError::ProjectConflict { .. } => {}
            other => panic!("expected conflict, got {other:?}"),
        }
    }

    #[test]
    fn match_picks_highest_lts() {
        let need = ToolchainNeed {
            gradle: GradleVer::new(8, 7, 0),
            gradle_label: "8.7".into(),
            java_min: 17,
            java_max: 21,
            notes: Vec::new(),
        };
        let found = vec![
            JdkInfo {
                path: r"D:\Dev\Env\Java\jdk-17".into(),
                version: "17.0.2".into(),
                major: 17,
                source: r"D:\Dev\Env\Java".into(),
            },
            JdkInfo {
                path: r"D:\Dev\Env\Java\jdk-21".into(),
                version: "21.0.12".into(),
                major: 21,
                source: r"D:\Dev\Env\Java".into(),
            },
        ];
        let auto = match_jdk(need.clone(), &found, None).unwrap();
        assert_eq!(auto.jdk.major, 21);
        assert_eq!(auto.reason, MatchReason::Auto);
        let fail = match_jdk(
            ToolchainNeed {
                java_min: 8,
                java_max: 18,
                ..need
            },
            &[JdkInfo {
                path: r"D:\Dev\Env\Java\jdk-21".into(),
                version: "21.0.12".into(),
                major: 21,
                source: r"D:\Dev\Env\Java".into(),
            }],
            None,
        )
        .unwrap_err();
        assert!(matches!(fail, MatchError::NoCompatible { .. }));
    }

    #[test]
    fn pin_out_of_range_fails() {
        let dir = temp_repo();
        write_fake_jdk(&dir.join("jdk-21"), "21.0.12");
        let need = ToolchainNeed {
            gradle: GradleVer::new(7, 5, 0),
            gradle_label: "7.5".into(),
            java_min: 8,
            java_max: 18,
            notes: Vec::new(),
        };
        let err =
            match_jdk(need, &[], Some(&dir.join("jdk-21").to_string_lossy())).unwrap_err();
        let _ = fs::remove_dir_all(&dir);
        assert!(matches!(err, MatchError::PinOutOfRange { major: 21, .. }));
    }

    #[test]
    fn empty_inventory_is_no_jdks() {
        let need = ToolchainNeed {
            gradle: GradleVer::new(8, 7, 0),
            gradle_label: "8.7".into(),
            java_min: 17,
            java_max: 21,
            notes: Vec::new(),
        };
        let err = match_jdk(need, &[], None).unwrap_err();
        assert!(matches!(err, MatchError::NoJdks { .. }));
    }

    fn write_wrapper(dir: &Path, ver: &str) {
        let wrap = dir.join("gradle").join("wrapper");
        fs::create_dir_all(&wrap).unwrap();
        fs::write(
            wrap.join("gradle-wrapper.properties"),
            format!("distributionUrl=https\\://services.gradle.org/distributions/gradle-{ver}-bin.zip\n"),
        )
        .unwrap();
    }

    fn write_fake_jdk(dir: &Path, version: &str) {
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::write(dir.join("bin").join("java.exe"), b"").unwrap();
        fs::write(dir.join("bin").join("javac.exe"), b"").unwrap();
        fs::write(dir.join("release"), format!("JAVA_VERSION=\"{version}\"\n")).unwrap();
    }

    fn temp_repo() -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("gq-tc-{}-{}", std::process::id(), nanos));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }
}
