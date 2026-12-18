//! The few operating-system calls PromitRGB makes directly, kept apart so the rest of
//! the workspace can forbid unsafe code.

use std::process::Child;

/// Ties a child process's life to ours: when PromitRGB exits for any reason, crashes
/// included, the child is ended too. Used for an OpenRGB server PromitRGB starts.
///
/// On Windows this is a job object with "kill on close"; the system closes our handle
/// when our process ends. Elsewhere it does nothing yet.
#[derive(Debug)]
pub struct ChildGuard {
    #[cfg(windows)]
    _job: windows::Job,
}

impl ChildGuard {
    pub fn new(child: &Child) -> std::io::Result<Self> {
        #[cfg(windows)]
        {
            Ok(Self {
                _job: windows::Job::kill_on_close_for(child)?,
            })
        }
        #[cfg(not(windows))]
        {
            let _ = child;
            Ok(Self {})
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

    #[derive(Debug)]
    pub struct Job(HANDLE);

    // The handle is only closed, once, in Drop.
    unsafe impl Send for Job {}

    impl Job {
        pub fn kill_on_close_for(child: &Child) -> std::io::Result<Self> {
            // SAFETY: plain Win32 calls with valid arguments; every handle is checked, and
            // the job handle is owned by `Job` from here on so it's closed exactly once.
            unsafe {
                let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if h.is_null() {
                    return Err(std::io::Error::last_os_error());
                }
                let job = Job(h);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                ) == 0
                {
                    return Err(std::io::Error::last_os_error());
                }
                if AssignProcessToJobObject(h, child.as_raw_handle() as HANDLE) == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(job)
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: we own the handle and close it once.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

// The guard only does anything on Windows, so only there is there anything to test.
#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Dropping the guard ends the child (as our own exit would).
    #[test]
    fn dropping_the_guard_ends_the_child() {
        let mut child = std::process::Command::new("cmd")
            .args(["/C", "ping -n 30 127.0.0.1 >NUL"])
            .spawn()
            .unwrap();
        let guard = ChildGuard::new(&child).unwrap();
        assert!(child.try_wait().unwrap().is_none(), "still running");
        drop(guard);
        let start = std::time::Instant::now();
        while child.try_wait().unwrap().is_none() {
            assert!(start.elapsed().as_secs() < 5, "child outlived the guard");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}
