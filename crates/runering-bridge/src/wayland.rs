use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::Command;
use std::thread::{self, JoinHandle};

use serde::Deserialize;

use crate::drag_peek::{DragPeekMonitor, DragPeekSample, DragPeekSupport};
pub use crate::ipc::SummonIpc;
use crate::{BridgeError, CursorPos, PlatformCapabilities, ShellBridge};

/// Default single-instance Unix domain socket path: `$XDG_RUNTIME_DIR/runering.sock`,
/// falling back to the system temp directory if `XDG_RUNTIME_DIR` is unset.
pub fn default_runtime_socket_path() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir).join("runering.sock");
    }
    std::env::temp_dir().join("runering.sock")
}

#[cfg(all(unix, not(target_os = "macos")))]
#[derive(Deserialize)]
struct HyprctlMonitorJson {
    height: f64,
    #[serde(default)]
    scale: f64,
    #[serde(default)]
    focused: bool,
    #[serde(default)]
    reserved: [f64; 4],
}

/// Queries Hyprland's exact fractional-DPI usable monitor height (`height / scale - reserved_y`).
///
/// Wayland's `wl_output` often reports integer scale (`1` or `2`) instead of fractional scales
/// such as `1.6`, causing `d.size.1 / d.scale` to overestimate logical height and push centered
/// overlays toward the bottom of the display.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn hyprland_logical_monitor_height() -> Option<f32> {
    std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    let out = Command::new("hyprctl")
        .args(["monitors", "-j"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let list: Vec<HyprctlMonitorJson> = serde_json::from_slice(&out.stdout).ok()?;
    let mon = list.iter().find(|m| m.focused).or_else(|| list.first())?;
    let scale = if mon.scale.is_finite() && mon.scale > 0.0 {
        mon.scale
    } else {
        1.0
    };
    let logical_h = ((mon.height / scale) - mon.reserved[1] - mon.reserved[3]) as f32;
    if logical_h.is_finite() && logical_h > 100.0 {
        Some(logical_h)
    } else {
        None
    }
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
pub fn hyprland_logical_monitor_height() -> Option<f32> {
    None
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

/// Wayland drag+modifier peek monitor.
///
/// Wayland intentionally isolates clients from global modifier and drag-source probing, so this
/// monitor honestly reports [`DragPeekSupport::UnsupportedOnWayland`].
#[derive(Clone, Debug, Default)]
pub struct WaylandDragPeekMonitor;

impl WaylandDragPeekMonitor {
    pub fn new() -> Self {
        Self
    }
}

impl DragPeekMonitor for WaylandDragPeekMonitor {
    fn support(&self) -> DragPeekSupport {
        DragPeekSupport::UnsupportedOnWayland
    }

    fn poll_sample(&mut self, _now_ms: u64) -> Option<DragPeekSample> {
        None
    }
}
