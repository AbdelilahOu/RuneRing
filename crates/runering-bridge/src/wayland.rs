use std::ffi::OsString;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::Deserialize;

use crate::{BridgeError, CursorPos, PlatformCapabilities, ShellBridge, SummonRequest};

/// Default single-instance Unix domain socket path: `$XDG_RUNTIME_DIR/runering.sock`,
/// falling back to the system temp directory if `XDG_RUNTIME_DIR` is unset.
pub fn default_runtime_socket_path() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir).join("runering.sock");
    }
    std::env::temp_dir().join("runering.sock")
}

#[derive(Deserialize)]
struct HyprctlCursorJson {
    x: f32,
    y: f32,
}

/// Parses the JSON output of `hyprctl -j cursorpos` (`{"x": 123, "y": 456}`).
pub fn parse_hyprctl_cursorpos(json: &str) -> Result<CursorPos, BridgeError> {
    let parsed: HyprctlCursorJson = serde_json::from_str(json)?;
    if !parsed.x.is_finite() || !parsed.y.is_finite() {
        return Err(BridgeError::InvalidCursor(
            "cursor coordinates must be finite".to_owned(),
        ));
    }
    Ok(CursorPos {
        x: parsed.x,
        y: parsed.y,
    })
}

/// Queries the global pointer coordinates on Hyprland via `hyprctl -j cursorpos`.
///
/// Always run this off the UI thread (e.g. via [`Self::query_cursor_async`] or a worker thread).
#[derive(Clone, Debug)]
pub struct HyprlandCursorProvider {
    binary: OsString,
}

impl Default for HyprlandCursorProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl HyprlandCursorProvider {
    pub fn new() -> Self {
        Self {
            binary: OsString::from("hyprctl"),
        }
    }

    pub fn with_binary(binary: impl Into<OsString>) -> Self {
        Self {
            binary: binary.into(),
        }
    }

    /// Executes `hyprctl -j cursorpos` and parses the pointer position.
    ///
    /// Missing binary, non-zero exit status, or malformed output degrade gracefully to `Ok(None)`
    /// so callers can fall back to centered overlay placement without panicking.
    pub fn query_cursor(&self) -> Result<Option<CursorPos>, BridgeError> {
        let output = match Command::new(&self.binary)
            .args(["-j", "cursorpos"])
            .output()
        {
            Ok(out) => out,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            Err(_) => return Ok(None),
        };

        if !output.status.success() {
            return Ok(None);
        }

        let Ok(stdout) = std::str::from_utf8(&output.stdout) else {
            return Ok(None);
        };

        Ok(parse_hyprctl_cursorpos(stdout).ok())
    }

    /// Queries the cursor position on a background thread so the UI thread is never blocked.
    pub fn query_cursor_async(
        &self,
        on_result: impl FnOnce(Option<CursorPos>) + Send + 'static,
    ) -> JoinHandle<()> {
        let provider = self.clone();
        thread::spawn(move || {
            let pos = provider.query_cursor().ok().flatten();
            on_result(pos);
        })
    }
}

/// Single-instance Unix domain socket IPC for `runering --summon <paths...>`.
#[derive(Debug)]
pub struct SummonIpc {
    listener: UnixListener,
    path: PathBuf,
}

impl SummonIpc {
    /// Binds a Unix domain socket at `socket_path`.
    ///
    /// If a socket file already exists, probes it with `UnixStream::connect`:
    /// - If a live daemon answers, returns [`BridgeError::SocketInUse`].
    /// - If the connection is refused (stale socket after an unclean crash), removes the stale
    ///   file and binds cleanly.
    pub fn bind(socket_path: &Path) -> Result<Self, BridgeError> {
        if socket_path.exists() {
            match UnixStream::connect(socket_path) {
                Ok(_) => return Err(BridgeError::SocketInUse(socket_path.to_path_buf())),
                Err(err)
                    if matches!(
                        err.kind(),
                        ErrorKind::ConnectionRefused | ErrorKind::NotFound
                    ) =>
                {
                    let _ = std::fs::remove_file(socket_path);
                }
                Err(err) => return Err(BridgeError::Io(err)),
            }
        }

        if let Some(parent) = socket_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }

        let listener = UnixListener::bind(socket_path)?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            path: socket_path.to_path_buf(),
        })
    }

    /// Connects to a running daemon socket and sends a newline-delimited JSON [`SummonRequest`].
    pub fn send(socket_path: &Path, req: &SummonRequest) -> Result<(), BridgeError> {
        let mut stream = UnixStream::connect(socket_path)?;
        let mut payload = serde_json::to_vec(req)?;
        payload.push(b'\n');
        stream.write_all(&payload)?;
        stream.flush()?;
        Ok(())
    }

    /// Non-blocking accept & read of a single [`SummonRequest`].
    pub fn try_recv(&self) -> Result<Option<SummonRequest>, BridgeError> {
        match self.listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false)?;
                stream.set_read_timeout(Some(Duration::from_millis(500)))?;
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                let bytes = reader.read_line(&mut line)?;
                if bytes == 0 {
                    return Ok(None);
                }
                let req: SummonRequest = serde_json::from_str(line.trim())?;
                Ok(Some(req))
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => Ok(None),
            Err(err) => Err(BridgeError::Io(err)),
        }
    }

    pub fn socket_path(&self) -> &Path {
        &self.path
    }

    /// Spawns a background listener thread that forwards incoming [`SummonRequest`]s to
    /// `on_request` until the returned stop flag is set to `true`.
    pub fn spawn_listener(
        self,
        on_request: impl Fn(SummonRequest) + Send + 'static,
    ) -> (Arc<AtomicBool>, JoinHandle<()>) {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();
        let handle = thread::spawn(move || {
            while !stop_flag.load(Ordering::Relaxed) {
                match self.try_recv() {
                    Ok(Some(req)) => on_request(req),
                    Ok(None) => thread::sleep(Duration::from_millis(15)),
                    Err(err) => {
                        eprintln!("runering-bridge: summon IPC receive error: {err}");
                        thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        });
        (stop, handle)
    }
}

impl Drop for SummonIpc {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[derive(Clone, Debug, Default)]
pub struct WaylandBridge {
    cursor_provider: HyprlandCursorProvider,
}

impl WaylandBridge {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cursor_provider(&self) -> &HyprlandCursorProvider {
        &self.cursor_provider
    }
}

impl ShellBridge for WaylandBridge {
    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities {
            global_shortcuts: true,
            // Wayland xdg-desktop-portal GlobalShortcuts does not expose modifier-only double-press.
            modifier_double_press: false,
            cursor_ipc: true,
            layer_shell: true,
            incoming_file_drop: true,
        }
    }

    fn query_cursor(&self) -> Result<Option<CursorPos>, BridgeError> {
        self.cursor_provider.query_cursor()
    }

    fn default_socket_path(&self) -> PathBuf {
        default_runtime_socket_path()
    }
}
