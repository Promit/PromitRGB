//! Noticing when chosen programs start and end, without polling or special rights.
//! Only on Windows so far; `docs/linux-notes.md` has the plan for Linux.

use std::path::PathBuf;

/// A running program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub pid: u32,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramEvent {
    /// Every watched program running when the watch began. Sent once, first.
    Scanned(Vec<Program>),
    /// A watched program's window came to the front for the first time.
    Started(Program),
    /// The process with this id ended.
    Ended(u32),
}

/// A program with a window open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenProgram {
    pub title: String,
    pub path: PathBuf,
}

/// Watches for programs by file name, on a thread of its own that sleeps until the
/// system has something to tell it; stops when dropped.
///
/// A program counts as started when a window of its first comes to the front: Windows
/// reports that to anyone, but process starts only to administrators.
#[derive(Debug)]
pub struct ProgramWatch {
    #[cfg(windows)]
    _inner: windows::Watch,
}

impl ProgramWatch {
    /// Whether this system can be watched.
    pub const SUPPORTED: bool = cfg!(windows);

    /// Watches for programs with these file names (ignoring case).
    pub fn new(
        names: Vec<String>,
        on_event: impl Fn(ProgramEvent) + Send + 'static,
    ) -> Option<Self> {
        #[cfg(windows)]
        {
            windows::Watch::new(names, Box::new(on_event))
                .inspect_err(|e| log::warn!("can't watch for programs: {e}"))
                .ok()
                .map(|inner| Self { _inner: inner })
        }
        #[cfg(not(windows))]
        {
            let _ = (names, on_event);
            None
        }
    }
}

/// The programs with a window open now, other than this one, by window title.
pub fn open_programs() -> Vec<OpenProgram> {
    #[cfg(windows)]
    {
        windows::open_programs()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use std::cell::RefCell;
    use std::os::windows::ffi::OsStringExt as _;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::path::PathBuf;
    use std::sync::Arc;

    use windows_sys::Win32::Foundation::{
        HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, STILL_ACTIVE, WAIT_FAILED, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, GetExitCodeProcess, INFINITE, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, SetEvent,
    };
    use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, EVENT_SYSTEM_FOREGROUND, EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow,
        GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, MSG,
        MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
        WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WS_EX_TOOLWINDOW,
    };

    use super::{OpenProgram, Program, ProgramEvent};

    /// The most processes waited on at once: the system's limit of 63 with a message
    /// queue, less the stop event.
    const MAX_WAITS: usize = 62;

    type OnEvent = Box<dyn Fn(ProgramEvent) + Send>;

    #[derive(Debug)]
    pub struct Watch {
        stop: Arc<OwnedHandle>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl Watch {
        pub fn new(names: Vec<String>, on_event: OnEvent) -> std::io::Result<Self> {
            // SAFETY: an unnamed event with default security; the result is checked.
            let stop = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
            let stop = Arc::new(owned(stop).ok_or_else(std::io::Error::last_os_error)?);
            let stopped = stop.clone();
            let names = names.iter().map(|n| n.to_lowercase()).collect();
            let thread = std::thread::Builder::new()
                .name("program-watch".into())
                .spawn(move || run(names, on_event, &stopped))?;
            Ok(Self {
                stop,
                thread: Some(thread),
            })
        }
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            // SAFETY: the event is open for as long as `self.stop` is.
            unsafe { SetEvent(self.stop.as_raw_handle()) };
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    /// Takes ownership of a handle a system call just returned, unless it failed.
    fn owned(h: HANDLE) -> Option<OwnedHandle> {
        if h.is_null() || h == INVALID_HANDLE_VALUE {
            return None;
        }
        // SAFETY: a valid handle nothing else owns; `OwnedHandle` closes it once.
        Some(unsafe { OwnedHandle::from_raw_handle(h) })
    }

    /// A watched program that's running.
    struct Tracked {
        pid: u32,
        /// Open for as long as it's tracked, so its id isn't reused meanwhile.
        process: OwnedHandle,
        /// The system lets us wait for its end. If not (some games run with more rights
        /// than us), it's checked whenever another window comes to the front.
        waitable: bool,
    }

    impl Tracked {
        fn open(pid: u32) -> Option<Self> {
            let open = |access| {
                // SAFETY: plain call; the result is checked.
                owned(unsafe { OpenProcess(access, 0, pid) })
            };
            let (process, waitable) =
                match open(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE) {
                    Some(h) => (h, true),
                    None => (open(PROCESS_QUERY_LIMITED_INFORMATION)?, false),
                };
            Some(Self {
                pid,
                process,
                waitable,
            })
        }

        fn path(&self) -> Option<PathBuf> {
            let mut buf = vec![0u16; 32768];
            let mut len = buf.len() as u32;
            // SAFETY: `buf` has room for `len` characters; the handle is open.
            let ok = unsafe {
                QueryFullProcessImageNameW(
                    self.process.as_raw_handle(),
                    0,
                    buf.as_mut_ptr(),
                    &mut len,
                )
            };
            (ok != 0).then(|| std::ffi::OsString::from_wide(&buf[..len as usize]).into())
        }

        fn has_ended(&self) -> bool {
            let mut code = 0;
            // SAFETY: the handle is open and `code` writable.
            let ok = unsafe { GetExitCodeProcess(self.process.as_raw_handle(), &mut code) };
            ok != 0 && code != STILL_ACTIVE as u32
        }
    }

    thread_local! {
        /// Processes whose windows came to the front, from the hook to the loop below,
        /// which run on the same thread.
        static IN_FRONT: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    }

    unsafe extern "system" fn on_foreground(
        _: HWINEVENTHOOK,
        _: u32,
        window: HWND,
        _: i32,
        _: i32,
        _: u32,
        _: u32,
    ) {
        let pid = window_pid(window);
        if pid != 0 {
            IN_FRONT.with_borrow_mut(|v| v.push(pid));
        }
    }

    fn window_pid(window: HWND) -> u32 {
        let mut pid = 0;
        // SAFETY: a stale window handle only makes this fail, leaving 0.
        unsafe { GetWindowThreadProcessId(window, &mut pid) };
        pid
    }

    fn run(names: Vec<String>, on_event: OnEvent, stop: &OwnedHandle) {
        let watched = |file: &str| names.contains(&file.to_lowercase());
        // Hook before looking at what's running, so nothing slips in between.
        // SAFETY: an out-of-context hook: the system calls `on_foreground` on this
        // thread, from its message loop. Nothing is loaded into other programs.
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                std::ptr::null_mut(),
                Some(on_foreground),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        if hook.is_null() {
            log::warn!("can't watch for windows coming to the front");
        }
        let mut tracked = Vec::new();
        let mut found = Vec::new();
        for (pid, file) in processes() {
            if watched(&file)
                && let Some(t) = Tracked::open(pid)
                && let Some(path) = t.path()
            {
                found.push(Program { pid, path });
                tracked.push(t);
            }
        }
        on_event(ProgramEvent::Scanned(found));
        loop {
            let waited: Vec<u32> = tracked
                .iter()
                .filter(|t| t.waitable)
                .take(MAX_WAITS)
                .map(|t| t.pid)
                .collect();
            let mut handles = vec![stop.as_raw_handle()];
            handles.extend(
                tracked
                    .iter()
                    .filter(|t| t.waitable)
                    .take(MAX_WAITS)
                    .map(|t| t.process.as_raw_handle()),
            );
            // SAFETY: every handle is owned by `stop` or `tracked`, unchanged while this
            // waits.
            let woke = unsafe {
                MsgWaitForMultipleObjectsEx(
                    handles.len() as u32,
                    handles.as_ptr(),
                    INFINITE,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                )
            };
            if woke == WAIT_FAILED {
                log::warn!(
                    "stopped watching for programs: {}",
                    std::io::Error::last_os_error()
                );
                break;
            }
            let which = (woke - WAIT_OBJECT_0) as usize;
            if which == 0 {
                break;
            }
            if let Some(&pid) = waited.get(which - 1) {
                tracked.retain(|t| t.pid != pid);
                on_event(ProgramEvent::Ended(pid));
                continue;
            }
            // Otherwise there are messages: handing them out runs `on_foreground`.
            // SAFETY: `msg` is writable, and only what PeekMessage filled is dispatched.
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
            }
            let in_front = IN_FRONT.take();
            if in_front.is_empty() {
                continue;
            }
            tracked.retain(|t| {
                let ended = !t.waitable && t.has_ended();
                if ended {
                    on_event(ProgramEvent::Ended(t.pid));
                }
                !ended
            });
            for pid in in_front {
                if tracked.iter().any(|t| t.pid == pid) {
                    continue;
                }
                let Some(t) = Tracked::open(pid) else {
                    continue;
                };
                let Some(path) = t.path() else { continue };
                if path
                    .file_name()
                    .is_some_and(|n| watched(&n.to_string_lossy()))
                {
                    tracked.push(t);
                    on_event(ProgramEvent::Started(Program { pid, path }));
                }
            }
        }
        if !hook.is_null() {
            // SAFETY: our hook, removed once, on the thread that set it.
            unsafe { UnhookWinEvent(hook) };
        }
    }

    fn from_wide(s: &[u16]) -> String {
        let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
        String::from_utf16_lossy(&s[..end])
    }

    /// Every process's id and file name.
    fn processes() -> Vec<(u32, String)> {
        let mut out = Vec::new();
        // SAFETY: plain call; the result is checked.
        let Some(snapshot) = owned(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) })
        else {
            return out;
        };
        // SAFETY: a plain struct for which zeroes are valid; its size is set as the call
        // requires, and the snapshot is open throughout.
        unsafe {
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snapshot.as_raw_handle(), &mut e);
            while more != 0 {
                out.push((e.th32ProcessID, from_wide(&e.szExeFile)));
                more = Process32NextW(snapshot.as_raw_handle(), &mut e);
            }
        }
        out
    }

    pub fn open_programs() -> Vec<OpenProgram> {
        unsafe extern "system" fn each(window: HWND, windows: LPARAM) -> i32 {
            // SAFETY: `windows` is the vector passed below, alive during EnumWindows.
            unsafe { (*(windows as *mut Vec<HWND>)).push(window) };
            1
        }
        let mut windows: Vec<HWND> = Vec::new();
        // SAFETY: `each` runs only during this call.
        unsafe { EnumWindows(Some(each), &raw mut windows as LPARAM) };
        let mut out: Vec<OpenProgram> = Vec::new();
        for w in windows {
            let mut buf = [0u16; 256];
            // SAFETY: a window that has gone only makes these fail; `buf` is writable.
            let (shows, len) = unsafe {
                (
                    IsWindowVisible(w) != 0
                        && GetWindow(w, GW_OWNER).is_null()
                        && GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0,
                    GetWindowTextW(w, buf.as_mut_ptr(), buf.len() as i32),
                )
            };
            let pid = window_pid(w);
            if !shows || len <= 0 || pid == 0 || pid == std::process::id() {
                continue;
            }
            let Some(path) = Tracked::open(pid).and_then(|t| t.path()) else {
                continue;
            };
            let explorer = path
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe"));
            if !explorer && !out.iter().any(|p| p.path == path) {
                out.push(OpenProgram {
                    title: from_wide(&buf),
                    path,
                });
            }
        }
        out.sort_by_key(|p| p.title.to_lowercase());
        out
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::{ProgramEvent, ProgramWatch};
    use std::time::Duration;

    /// A program already running is found, its end is noticed, and the watch stops.
    /// (Starting needs a window in front, so it's tried by hand.)
    #[test]
    fn finds_a_running_program_and_its_end() {
        let dir = std::env::temp_dir().join(format!("promitrgb-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("Promitrgb-Watch-Test.exe");
        let ping = std::path::Path::new(&std::env::var_os("SystemRoot").unwrap())
            .join("System32")
            .join("ping.exe");
        std::fs::copy(ping, &exe).unwrap();
        let mut child = std::process::Command::new(&exe)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let watch = ProgramWatch::new(vec!["promitrgb-watch-test.EXE".into()], move |e| {
            let _ = tx.send(e);
        })
        .unwrap();
        let next = || rx.recv_timeout(Duration::from_secs(10)).unwrap();
        let ProgramEvent::Scanned(found) = next() else {
            panic!("the scan comes first");
        };
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].pid, child.id());
        assert_eq!(found[0].path.file_name(), exe.file_name());
        child.kill().unwrap();
        assert_eq!(next(), ProgramEvent::Ended(child.id()));
        child.wait().unwrap();
        drop(watch);
        assert!(rx.recv().is_err(), "the thread is gone");
        let _ = std::fs::remove_dir_all(dir);
    }
}
