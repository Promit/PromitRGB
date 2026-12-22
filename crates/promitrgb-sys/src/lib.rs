//! The few operating-system calls PromitRGB makes directly, kept apart so the rest of
//! the workspace can forbid unsafe code.

mod programs;

pub use programs::{OpenProgram, Program, ProgramEvent, ProgramWatch, open_programs};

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

/// Calls a function each time the computer wakes from sleep or hibernation, on a
/// thread of the system's; stops when dropped. On a computer that uses Modern Standby
/// (which sends no resume notice) the display coming back on counts as waking. Only on
/// Windows so far: elsewhere [`ResumeWatch::new`] gives `None`.
#[derive(Debug)]
pub struct ResumeWatch {
    #[cfg(windows)]
    _inner: windows::Resume,
}

impl ResumeWatch {
    pub fn new(on_resume: impl Fn() + Send + Sync + 'static) -> Option<Self> {
        #[cfg(windows)]
        {
            windows::Resume::watch(Box::new(on_resume))
                .inspect_err(|e| log::warn!("can't watch for wake from sleep: {e}"))
                .ok()
                .map(|inner| Self { _inner: inner })
        }
        #[cfg(not(windows))]
        {
            let _ = on_resume;
            None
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

    use std::sync::atomic::{AtomicU32, Ordering};

    use windows_sys::Win32::System::Power::{
        DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, GetPwrCapabilities, POWERBROADCAST_SETTING,
        PowerRegisterSuspendResumeNotification, PowerSettingRegisterNotification,
        PowerSettingUnregisterNotification, PowerUnregisterSuspendResumeNotification,
        SYSTEM_POWER_CAPABILITIES,
    };
    use windows_sys::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC, PBT_POWERSETTINGCHANGE,
    };

    type OnResume = Box<dyn Fn() + Send + Sync>;

    /// What the system's callback is given.
    struct Context {
        on_resume: OnResume,
        /// The display's last reported state (0 off, 1 on, 2 dimmed); `NONE` until the
        /// first report, which the system sends on registering.
        display: AtomicU32,
    }

    const NONE: u32 = u32::MAX;

    fn is_display_state(g: &windows_sys::core::GUID) -> bool {
        let d = GUID_CONSOLE_DISPLAY_STATE;
        (g.data1, g.data2, g.data3, g.data4) == (d.data1, d.data2, d.data3, d.data4)
    }

    /// True on a computer that uses Modern Standby (S0 low power idle) instead of sleep.
    fn modern_standby() -> bool {
        let mut caps = SYSTEM_POWER_CAPABILITIES::default();
        // SAFETY: `caps` is a valid, writable struct of the expected type.
        unsafe { GetPwrCapabilities(&mut caps) && caps.AoAc }
    }

    /// A suspend/resume registration, and on Modern Standby a display-state one. The
    /// callback and its parameters live as long as it.
    pub struct Resume {
        handle: *mut core::ffi::c_void,
        display_handle: *mut core::ffi::c_void,
        /// Kept alive for the system, which was given pointers to them.
        _params: Box<DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS>,
        context: *mut Context,
    }

    impl std::fmt::Debug for Resume {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("Resume").finish_non_exhaustive()
        }
    }

    impl Resume {
        pub fn watch(on_resume: OnResume) -> std::io::Result<Self> {
            let context = Box::into_raw(Box::new(Context {
                on_resume,
                display: AtomicU32::new(NONE),
            }));
            let mut params = Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
                Callback: Some(callback),
                Context: context.cast(),
            });
            let mut handle = std::ptr::null_mut();
            // SAFETY: `params` and the context it points to stay allocated until Drop
            // unregisters; the callback only reads the context.
            let err = unsafe {
                PowerRegisterSuspendResumeNotification(
                    DEVICE_NOTIFY_CALLBACK,
                    (&raw mut *params).cast(),
                    &mut handle,
                )
            };
            if err != 0 {
                // SAFETY: not registered, so nothing else holds the context.
                drop(unsafe { Box::from_raw(context) });
                return Err(std::io::Error::from_raw_os_error(err as i32));
            }
            let mut display_handle = std::ptr::null_mut();
            if modern_standby() {
                // SAFETY: as above; the same parameters serve both registrations.
                let err = unsafe {
                    PowerSettingRegisterNotification(
                        &GUID_CONSOLE_DISPLAY_STATE,
                        DEVICE_NOTIFY_CALLBACK,
                        (&raw mut *params).cast(),
                        &mut display_handle,
                    )
                };
                if err != 0 {
                    log::warn!("can't watch the display state (Modern Standby): error {err}");
                    display_handle = std::ptr::null_mut();
                }
            }
            Ok(Self {
                handle,
                display_handle,
                _params: params,
                context,
            })
        }
    }

    /// The system calls this on each power event; only waking is passed on: a resume,
    /// or (Modern Standby) the display going from off to on.
    unsafe extern "system" fn callback(
        context: *const core::ffi::c_void,
        kind: u32,
        setting: *const core::ffi::c_void,
    ) -> u32 {
        if context.is_null() {
            return 0;
        }
        // SAFETY: the context is the `Context` box `watch` registered, alive until Drop
        // (and then leaked, never freed while a call could be running).
        let context = unsafe { &*context.cast::<Context>() };
        if kind == PBT_APMRESUMEAUTOMATIC {
            (context.on_resume)();
        } else if kind == PBT_POWERSETTINGCHANGE && !setting.is_null() {
            // SAFETY: for this event the system passes a POWERBROADCAST_SETTING followed
            // by `DataLength` bytes of data.
            let setting = unsafe { &*setting.cast::<POWERBROADCAST_SETTING>() };
            if is_display_state(&setting.PowerSetting) && setting.DataLength >= 4 {
                // SAFETY: at least four bytes of data follow, as just checked.
                let state =
                    unsafe { std::ptr::read_unaligned(setting.Data.as_ptr().cast::<u32>()) };
                if context.display.swap(state, Ordering::AcqRel) == 0 && state == 1 {
                    (context.on_resume)();
                }
            }
        }
        0
    }

    impl Drop for Resume {
        fn drop(&mut self) {
            // SAFETY: the handle came from a successful registration and is unregistered
            // once. The context is left allocated: a call already under way may still
            // read it, and one small allocation is cheaper than that risk.
            unsafe {
                PowerUnregisterSuspendResumeNotification(self.handle as _);
                if !self.display_handle.is_null() {
                    PowerSettingUnregisterNotification(self.display_handle as _);
                }
            }
            let _ = self.context;
        }
    }
}

// The guard only does anything on Windows, so only there is there anything to test.
#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Registering for wake notices works, and dropping the watch unregisters.
    #[test]
    fn a_resume_watch_registers_and_unregisters() {
        let watch = ResumeWatch::new(|| {});
        assert!(watch.is_some());
        drop(watch);
    }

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
