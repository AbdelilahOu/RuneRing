pub mod drag_peek;
pub mod ipc;
pub mod macos;
pub mod platform_tools;
pub mod portal;
pub mod shortcuts;
pub mod wayland;
pub mod windows;

use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub use drag_peek::{
    default_drag_peek_monitor, DragPeekAction, DragPeekMonitor, DragPeekSample,
    DragPeekStateMachine, DragPeekSupport, DEFAULT_HOLD_MS,
};
pub use ipc::SummonIpc;
pub use macos::{MacOsBridge, MacOsDragPeekMonitor};
pub use platform_tools::{
    color_picker_command_candidates, config_dir, data_dir, default_screenshot_path, pictures_dir,
    screenshot_command_candidates, windows_color_picker_powershell_script,
    windows_screenshot_powershell_script, CommandSpec,
};
pub use portal::{
    format_rgb_f64_hex, parse_color_output, parse_file_uri_to_path, pick_color_portal,
    screenshot_portal, PortalOutcome,
};
#[cfg(all(unix, not(target_os = "macos")))]
pub use portal::{pick_color_portal_on_address, screenshot_portal_on_address};
pub use shortcuts::{
    apply_system_shortcut, format_omarchy_lua_shortcut, parse_hyprland_binds_conflict,
    shortcut_to_hyprland_modmask_key, update_omarchy_bindings_lua, ShortcutApplyResult,
    ShortcutError,
};
pub use wayland::{
    default_runtime_socket_path, hyprland_logical_monitor_height, parse_hyprctl_cursorpos,
    HyprlandCursorProvider, WaylandBridge, WaylandDragPeekMonitor,
};
pub use windows::{WindowsBridge, WindowsDragPeekMonitor};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CursorPos {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SummonRequest {
    pub paths: Vec<PathBuf>,
    pub cursor: Option<CursorPos>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlatformCapabilities {
    pub global_shortcuts: bool,
    pub modifier_double_press: bool,
    pub cursor_ipc: bool,
    pub layer_shell: bool,
    pub incoming_file_drop: bool,
}

#[derive(Debug)]
pub enum BridgeError {
    Io(std::io::Error),
    Json(serde_json::Error),
    CommandFailed {
        command: String,
        code: Option<i32>,
        stderr: String,
    },
    InvalidCursor(String),
    SocketInUse(PathBuf),
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "bridge I/O error: {err}"),
            Self::Json(err) => write!(f, "bridge JSON error: {err}"),
            Self::CommandFailed {
                command,
                code,
                stderr,
            } => write!(f, "command `{command}` failed (code {code:?}): {stderr}"),
            Self::InvalidCursor(msg) => write!(f, "invalid cursor position: {msg}"),
            Self::SocketInUse(path) => {
                write!(f, "summon socket already in use: {}", path.display())
            }
        }
    }
}

impl std::error::Error for BridgeError {}

impl From<std::io::Error> for BridgeError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<serde_json::Error> for BridgeError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

pub trait ShellBridge: Send + Sync {
    fn capabilities(&self) -> PlatformCapabilities;
    fn query_cursor(&self) -> Result<Option<CursorPos>, BridgeError>;
    fn default_socket_path(&self) -> PathBuf;
}

/// Returns the default [`ShellBridge`] implementation for the current target OS:
/// - [`WaylandBridge`] on Linux and other Unix targets
/// - [`MacOsBridge`] on macOS
/// - [`WindowsBridge`] on Windows
pub fn default_bridge() -> Box<dyn ShellBridge> {
    #[cfg(target_os = "macos")]
    {
        Box::new(MacOsBridge::new())
    }
    #[cfg(target_os = "windows")]
    {
        Box::new(WindowsBridge::new())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Box::new(WaylandBridge::new())
    }
}
