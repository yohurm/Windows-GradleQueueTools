use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;

pub fn read_user_or_machine(name: &str) -> Option<String> {
    if let Ok(v) = std::env::var(name) {
        let t = v.trim();
        if !t.is_empty() {
            return Some(expand(t));
        }
    }
    if let Some(v) = read_key(HKEY_CURRENT_USER, "Environment", name) {
        return Some(v);
    }
    read_key(
        HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
        name,
    )
}

fn read_key(hive: winreg::HKEY, path: &str, name: &str) -> Option<String> {
    let root = RegKey::predef(hive);
    let key = root.open_subkey_with_flags(path, KEY_READ).ok()?;
    let value: String = key.get_value(name).ok()?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(expand(trimmed))
    }
}

fn expand(raw: &str) -> String {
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

pub fn resolve_java_home(java_home_var: &str) -> anyhow::Result<String> {
    let path = read_user_or_machine(java_home_var).ok_or_else(|| {
        anyhow::anyhow!("Environment variable {java_home_var} is not set (User or Machine).")
    })?;
    let java = std::path::Path::new(&path).join("bin").join("java.exe");
    if !java.is_file() {
        anyhow::bail!("java.exe not found for {java_home_var}: {}", java.display());
    }
    Ok(std::fs::canonicalize(&path)
        .unwrap_or_else(|_| std::path::PathBuf::from(&path))
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_string())
}
