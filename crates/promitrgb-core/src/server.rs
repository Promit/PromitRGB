//! Finding an OpenRGB server, or starting one.
//!
//! PromitRGB brings its own server only when none is running: it looks at the configured
//! address first, and launches OpenRGB with `--server` only if nothing answers there and
//! launching is allowed. A server PromitRGB started is stopped when PromitRGB exits (the
//! [`LaunchedServer`] guard kills exactly that process); a server that was already
//! running is never touched.

use std::net::{SocketAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::settings::Settings;

/// How long to wait for a launched server to start listening. Detection of many devices
/// can take a while before the server accepts connections.
pub const LAUNCH_TIMEOUT: Duration = Duration::from_secs(45);

/// A running OpenRGB that PromitRGB started. Dropping it stops that process.
#[derive(Debug)]
pub struct LaunchedServer {
    child: Child,
    pub exe: PathBuf,
    /// Ends the server if PromitRGB exits without stopping it (a crash, say).
    _guard: Option<promitrgb_sys::ChildGuard>,
}

impl LaunchedServer {
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// `Some(exit description)` if the process has ended.
    pub fn exited(&mut self) -> Option<String> {
        match self.child.try_wait() {
            Ok(Some(status)) => Some(status.to_string()),
            Ok(None) => None,
            Err(e) => Some(e.to_string()),
        }
    }
}

impl Drop for LaunchedServer {
    fn drop(&mut self) {
        if self.exited().is_none() {
            log::info!(
                "stopping the OpenRGB server PromitRGB started (pid {})",
                self.pid()
            );
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// Resolves the configured address (first IPv4 result preferred).
pub fn resolve(addr: &str) -> Option<SocketAddr> {
    let addrs: Vec<SocketAddr> = addr.to_socket_addrs().ok()?.collect();
    addrs
        .iter()
        .find(|a| a.is_ipv4())
        .or(addrs.first())
        .copied()
}

/// Is something accepting connections at `addr`?
pub fn is_listening(addr: SocketAddr) -> bool {
    orgb_client::probe(addr, Duration::from_millis(300))
}

/// Our fork's build of OpenRGB without its user interface.
const SERVER_EXE: &str = if cfg!(windows) {
    "openrgb-server.exe"
} else {
    "openrgb-server"
};

/// Where OpenRGB is usually installed, most likely first. The copy bundled with
/// PromitRGB (an `openrgb` folder next to its executable, as the build script and the
/// release zip lay it out) comes before any installed one, and in each place
/// `openrgb-server` (our fork, without a user interface) before a full OpenRGB.
pub fn candidate_paths() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let exe_name = if cfg!(windows) {
        "OpenRGB.exe"
    } else {
        "openrgb"
    };
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(PathBuf::from))
    {
        out.push(dir.join("openrgb").join(SERVER_EXE));
        out.push(dir.join("openrgb").join(exe_name));
    }
    if cfg!(windows) {
        for base in [env("ProgramFiles"), env("ProgramFiles(x86)")]
            .into_iter()
            .flatten()
        {
            out.push(base.join("OpenRGB").join("OpenRGB.exe"));
        }
        if let Some(l) = env("LOCALAPPDATA") {
            out.push(l.join("Programs").join("OpenRGB").join("OpenRGB.exe"));
        }
    } else if cfg!(target_os = "macos") {
        out.push(PathBuf::from(
            "/Applications/OpenRGB.app/Contents/MacOS/OpenRGB",
        ));
        if let Some(h) = env("HOME") {
            out.push(h.join("Applications/OpenRGB.app/Contents/MacOS/OpenRGB"));
        }
    } else {
        out.push(PathBuf::from("/usr/bin/openrgb"));
        out.push(PathBuf::from("/usr/local/bin/openrgb"));
    }
    // Then anything of either name on PATH.
    if let Some(path) = std::env::var_os("PATH") {
        let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
        out.extend(dirs.iter().map(|d| d.join(SERVER_EXE)));
        out.extend(dirs.iter().map(|d| d.join(exe_name)));
    }
    out
}

/// The OpenRGB executable to launch: the configured one, else the first that exists.
pub fn find_openrgb(settings: &Settings) -> Option<PathBuf> {
    if let Some(p) = &settings.openrgb_path {
        return p.is_file().then(|| p.clone());
    }
    candidate_paths().into_iter().find(|p| p.is_file())
}

/// The command line for a headless OpenRGB server on `addr`.
pub fn server_args(addr: SocketAddr, extra: &[String]) -> Vec<String> {
    let mut args = vec![
        "--server".to_string(),
        "--server-host".to_string(),
        addr.ip().to_string(),
        "--server-port".to_string(),
        addr.port().to_string(),
    ];
    args.extend(extra.iter().cloned());
    args
}

/// Starts OpenRGB as a server (no window). Doesn't wait for it to listen.
pub fn launch(exe: &Path, addr: SocketAddr, extra: &[String]) -> std::io::Result<LaunchedServer> {
    let mut cmd = Command::new(exe);
    cmd.args(server_args(addr, extra))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let child = cmd.spawn()?;
    log::info!("launched {} (pid {})", exe.display(), child.id());
    let guard = promitrgb_sys::ChildGuard::new(&child)
        .inspect_err(|e| log::warn!("couldn't tie the server's life to PromitRGB's: {e}"))
        .ok();
    Ok(LaunchedServer {
        child,
        exe: exe.to_path_buf(),
        _guard: guard,
    })
}

/// Why waiting for a launched server ended without it listening.
#[derive(Debug, PartialEq, Eq)]
pub enum WaitError {
    Exited(String),
    TimedOut,
    Cancelled,
}

/// Waits until `addr` accepts connections, the process exits, `cancel()` returns true, or
/// `timeout` passes.
pub fn wait_until_listening(
    server: &mut LaunchedServer,
    addr: SocketAddr,
    timeout: Duration,
    mut cancel: impl FnMut() -> bool,
) -> Result<(), WaitError> {
    let deadline = Instant::now() + timeout;
    loop {
        if is_listening(addr) {
            return Ok(());
        }
        if let Some(e) = server.exited() {
            return Err(WaitError::Exited(e));
        }
        if cancel() {
            return Err(WaitError::Cancelled);
        }
        if Instant::now() >= deadline {
            return Err(WaitError::TimedOut);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}
