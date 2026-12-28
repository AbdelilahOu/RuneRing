//! Cross-platform single-instance IPC for `runering-app --summon <paths...>`.
//!
//! - On Unix (Linux, macOS): uses a Unix domain socket at `socket_path` with stale-socket
//!   detection via `UnixStream::connect` (`ConnectionRefused`) and unlink on [`Drop`].
//! - On Windows: binds a loopback TCP listener (`127.0.0.1:0`) and writes the assigned port
//!   to `socket_path`, probing existing port files via `TcpStream::connect` to distinguish
//!   live instances from stale port files, and removing the port file on [`Drop`].

use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};

#[cfg(windows)]
use std::net::{SocketAddr, TcpListener, TcpStream};

use crate::{BridgeError, SummonRequest};

/// Single-instance summon IPC endpoint for `runering --summon <paths...>`.
#[derive(Debug)]
pub struct SummonIpc {
    #[cfg(unix)]
    listener: UnixListener,
    #[cfg(windows)]
    listener: TcpListener,
    path: PathBuf,
}

#[cfg(unix)]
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
                // On macOS/BSD, setting socket options after the client already wrote and closed
                // its half of the Unix socket can return EINVAL even though buffered bytes are
                // still readable; best-effort configure blocking + read timeout.
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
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
}

#[cfg(windows)]
impl SummonIpc {
    /// Binds a loopback TCP listener (`127.0.0.1:0`) and records the bound port in `socket_path`.
    ///
    /// If a port file already exists, probes the recorded port with `TcpStream::connect_timeout`:
    /// - If a live daemon answers, returns [`BridgeError::SocketInUse`].
    /// - If the port file is corrupt or unreachable (stale after an unclean crash), removes it
    ///   and binds cleanly.
    pub fn bind(socket_path: &Path) -> Result<Self, BridgeError> {
        if socket_path.exists() {
            if let Ok(port) = read_port_file(socket_path) {
                let addr = SocketAddr::from(([127, 0, 0, 1], port));
                if TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok() {
                    return Err(BridgeError::SocketInUse(socket_path.to_path_buf()));
                }
            }
            let _ = std::fs::remove_file(socket_path);
        }

        if let Some(parent) = socket_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }

        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        std::fs::write(socket_path, port.to_string())?;
        Ok(Self {
            listener,
            path: socket_path.to_path_buf(),
        })
    }

    /// Reads the loopback port from `socket_path`, connects, and sends a newline-delimited
    /// JSON [`SummonRequest`].
    pub fn send(socket_path: &Path, req: &SummonRequest) -> Result<(), BridgeError> {
        let port = read_port_file(socket_path)?;
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let mut stream = TcpStream::connect(addr)?;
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
                // On macOS/BSD, setting socket options after the client already wrote and closed
                // its half of the Unix socket can return EINVAL even though buffered bytes are
                // still readable; best-effort configure blocking + read timeout.
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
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
}

#[cfg(windows)]
fn read_port_file(path: &Path) -> Result<u16, BridgeError> {
    let contents = std::fs::read_to_string(path)?;
    contents.trim().parse::<u16>().map_err(|err| {
        BridgeError::Io(std::io::Error::new(
            ErrorKind::InvalidData,
            format!("invalid IPC port file {}: {err}", path.display()),
        ))
    })
}

impl SummonIpc {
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
