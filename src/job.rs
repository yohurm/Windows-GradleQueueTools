use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_BREAKAWAY_OK,
};

pub struct JobGuard {
    handle: HANDLE,
}

// Win32 Job Object handles are process-global kernel handles and can be moved between threads safely.
unsafe impl Send for JobGuard {}
unsafe impl Sync for JobGuard {}

impl JobGuard {
    pub fn new() -> anyhow::Result<Self> {
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                anyhow::bail!(
                    "CreateJobObjectW failed: {}",
                    std::io::Error::last_os_error()
                );
            }
            let mut info = std::mem::zeroed::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>();
            // 严禁设置 JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE：
            // JVM ProcessBuilder 在 Windows 上不会传 CREATE_BREAKAWAY_FROM_JOB，
            // 若设 KILL_ON_JOB_CLOSE，正常编译结束 drop(JobGuard) 会当场杀死刚预热好的 Gradle Daemon。
            // 仅在异常取消 / 看门狗超时时显式调用 terminate()。
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_BREAKAWAY_OK;
            let ok = SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                std::ptr::addr_of_mut!(info).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                CloseHandle(handle);
                anyhow::bail!(
                    "SetInformationJobObject failed: {}",
                    std::io::Error::last_os_error()
                );
            }
            Ok(Self { handle })
        }
    }

    pub fn assign_raw(&self, process_handle: HANDLE) -> anyhow::Result<()> {
        if process_handle.is_null() {
            anyhow::bail!("AssignProcessToJobObject: null process handle");
        }
        unsafe {
            let ok = AssignProcessToJobObject(self.handle, process_handle);
            if ok == 0 {
                anyhow::bail!(
                    "AssignProcessToJobObject failed: {}",
                    std::io::Error::last_os_error()
                );
            }
        }
        Ok(())
    }

    /// Explicitly terminates all processes inside this Job Object (used ONLY on cancel / stall / timeout).
    pub fn terminate(&self) {
        if !self.handle.is_null() {
            unsafe {
                let _ = TerminateJobObject(self.handle, 1);
            }
        }
    }
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
            self.handle = std::ptr::null_mut();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::io::AsRawHandle;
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
    fn dropping_job_guard_without_terminate_preserves_running_child() {
        let mut child = spawn_sleeper();
        let pid = child.id();
        {
            let guard = JobGuard::new().unwrap();
            guard.assign_raw(child.as_raw_handle() as HANDLE).unwrap();
            // Drop guard normally without calling terminate() -> simulates normal build finish.
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        let still_alive = crate::process::is_alive(pid);
        let _ = child.kill();
        let _ = child.wait();
        assert!(
            still_alive,
            "normal drop(JobGuard) must NOT kill warm child/daemon processes"
        );
    }

    #[test]
    fn terminate_kills_assigned_child() {
        let mut child = spawn_sleeper();
        let pid = child.id();
        let guard = JobGuard::new().unwrap();
        guard.assign_raw(child.as_raw_handle() as HANDLE).unwrap();
        guard.terminate();
        let _ = child.wait();
        assert!(
            !crate::process::is_alive(pid),
            "explicit terminate() must kill all processes in Job Object"
        );
    }
}
