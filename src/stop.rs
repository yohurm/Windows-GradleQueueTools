use crate::lock;
use crate::process;
use crate::queue;

pub fn stop_pid(pid: u32) -> anyhow::Result<bool> {
    if pid == 0 {
        anyhow::bail!("pid is 0");
    }
    if pid == std::process::id() {
        anyhow::bail!("refusing to stop the current process");
    }
    let _ = queue::request_cancel_pid(pid);
    let killed = process::kill_tree(pid);
    if !killed && process::is_alive(pid) {
        anyhow::bail!("TerminateProcess failed for pid {pid}");
    }
    Ok(true)
}

pub enum SlotStop {
    Stopped { pid: u32 },
    Free { index: u32 },
    NotFound { index: u32 },
}

pub fn stop_slot(index: u32, max_parallel: u32) -> anyhow::Result<SlotStop> {
    let rows = lock::snapshot(max_parallel)?;
    let Some(row) = rows.iter().find(|r| r.index == index) else {
        return Ok(SlotStop::NotFound { index });
    };
    if !row.busy {
        return Ok(SlotStop::Free { index });
    }
    let pid = row.pid.unwrap_or(0);
    stop_pid(pid)?;
    Ok(SlotStop::Stopped { pid })
}

pub fn stop_all_busy(max_parallel: u32) -> anyhow::Result<Vec<u32>> {
    let rows = lock::snapshot(max_parallel)?;
    let mut pids: Vec<u32> = rows
        .iter()
        .filter(|r| r.busy)
        .filter_map(|r| r.pid)
        .filter(|pid| *pid != 0)
        .collect();
    pids.sort_unstable();
    pids.dedup();
    for pid in &pids {
        stop_pid(*pid)?;
    }
    Ok(pids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x08000000;

    #[test]
    fn stop_pid_zero_fails() {
        assert!(stop_pid(0).is_err());
    }

    #[test]
    fn stop_pid_self_fails() {
        assert!(stop_pid(std::process::id()).is_err());
    }

    #[test]
    fn stop_pid_kills_sleeper() {
        let mut child = Command::new("ping")
            .args(["-n", "20", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        let pid = child.id();
        stop_pid(pid).unwrap();
        let _ = child.wait();
        assert!(!process::is_alive(pid));
    }
}
