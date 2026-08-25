use std::collections::{HashMap, HashSet};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_TERMINATE,
};

const STILL_ACTIVE: u32 = 259;

#[derive(Debug, Clone)]
pub struct ProcessRow {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
}

pub fn is_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut code);
        CloseHandle(handle);
        ok != 0 && code == STILL_ACTIVE
    }
}

pub fn kill(pid: u32) -> bool {
    if pid == 0 || pid == 4 {
        return false;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if handle.is_null() {
            return false;
        }
        let ok = TerminateProcess(handle, 1);
        CloseHandle(handle);
        ok != 0
    }
}

pub fn snapshot_processes() -> Vec<ProcessRow> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let mut entry = std::mem::zeroed::<PROCESSENTRY32W>();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut rows = Vec::new();
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                rows.push(ProcessRow {
                    pid: entry.th32ProcessID,
                    parent: entry.th32ParentProcessID,
                    name: wchar_to_string(&entry.szExeFile),
                });
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        rows
    }
}

pub fn descendants(root: u32) -> Vec<u32> {
    descendants_from(root, &snapshot_processes())
}

pub fn descendants_from(root: u32, rows: &[ProcessRow]) -> Vec<u32> {
    if root == 0 {
        return Vec::new();
    }
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for row in rows {
        if row.pid == 0 || row.pid == row.parent {
            continue;
        }
        children.entry(row.parent).or_default().push(row.pid);
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    seen.insert(root);
    let mut stack = children.get(&root).cloned().unwrap_or_default();
    while let Some(pid) = stack.pop() {
        if !seen.insert(pid) {
            continue;
        }
        out.push(pid);
        if let Some(kids) = children.get(&pid) {
            stack.extend(kids.iter().copied());
        }
    }
    out
}

/// Kill descendants first, then `pid`. Returns true if at least one TerminateProcess succeeded.
pub fn kill_tree(pid: u32) -> bool {
    if pid == 0 || pid == 4 {
        return false;
    }
    let mut any = false;
    for child in descendants(pid) {
        if kill(child) {
            any = true;
        }
    }
    if kill(pid) {
        any = true;
    }
    any
}

fn wchar_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x08000000;

    fn spawn_sleeper() -> std::process::Child {
        Command::new("ping")
            .args(["-n", "20", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .expect("spawn ping")
    }

    #[test]
    fn pid_zero_is_not_alive() {
        assert!(!is_alive(0));
    }

    #[test]
    fn current_process_is_alive() {
        assert!(is_alive(std::process::id()));
    }

    #[test]
    fn kill_zero_is_false() {
        assert!(!kill(0));
        assert!(!kill_tree(0));
    }

    #[test]
    fn descendants_include_spawned_child() {
        let mut child = spawn_sleeper();
        let pid = child.id();
        let kids = descendants(std::process::id());
        let _ = child.kill();
        let _ = child.wait();
        assert!(
            kids.contains(&pid),
            "spawned pid {pid} missing from {kids:?}"
        );
    }

    #[test]
    fn kill_tree_stops_spawned_process() {
        let mut child = spawn_sleeper();
        let pid = child.id();
        assert!(is_alive(pid));
        assert!(kill_tree(pid));
        let _ = child.wait();
        assert!(!is_alive(pid));
    }
}
