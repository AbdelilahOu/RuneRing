//! Windows platform adapter for [`ShellBridge`].
//!
//! # V1 Native Integration Boundary
//!
//! Rune's Win32 backend handles native pointer-relative placement (`AtPointer`) and incoming
//! drag-and-drop directly, so [`WindowsBridge::query_cursor`] intentionally returns `Ok(None)`
//! and reports `cursor_ipc: false`.
//!
//! Native Windows global trigger hooks are isolated behind this adapter boundary for the V1
//! Win32 / COM shim:
//! - **`WH_KEYBOARD_LL`**: low-level keyboard hook via `SetWindowsHookExW` to detect global
//!   modifier double-press (e.g. double-Alt / double-Ctrl) and drag+modifier chords across
//!   elevated and standard desktop windows.
//! - **OLE drag probe**: inspects active shell drag sessions (`IDataObject` / `CF_HDROP` via
//!   an invisible hit-test target or `IDropTargetHelper`) when a drag+modifier chord fires so
//!   RuneRing can classify dragged file paths and summon the matching ring under the pointer.
//!
//! This module intentionally avoids `#[cfg(target_os = "windows")]`-gated public symbols so
//! the adapter compiles and passes unit tests on Linux and macOS CI hosts without dead-code
//! warnings.

use std::ffi::OsStr;
use std::path::PathBuf;

use crate::{BridgeError, CursorPos, PlatformCapabilities, ShellBridge};

/// Windows [`ShellBridge`] implementation.
#[derive(Clone, Debug, Default)]
pub struct WindowsBridge;

impl WindowsBridge {
    pub fn new() -> Self {
        Self
    }

    /// Resolves the Windows single-instance socket path from an optional `LOCALAPPDATA` value
    /// (`%LOCALAPPDATA%\RuneRing\runering.sock`), falling back to
    /// `std::env::temp_dir().join("runering.sock")`.
    pub fn socket_path_from_local_app_data(local_app_data: Option<&OsStr>) -> PathBuf {
        if let Some(dir) = local_app_data.filter(|v| !v.is_empty()) {
            return PathBuf::from(dir).join("RuneRing").join("runering.sock");
        }
        std::env::temp_dir().join("runering.sock")
    }
}

impl ShellBridge for WindowsBridge {
    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities {
            global_shortcuts: true,
            modifier_double_press: true,
            // Rune's `AtPointer` uses native Win32 cursor placement directly.
            cursor_ipc: false,
            layer_shell: false,
            incoming_file_drop: true,
        }
    }

    fn query_cursor(&self) -> Result<Option<CursorPos>, BridgeError> {
        Ok(None)
    }

    fn default_socket_path(&self) -> PathBuf {
        let local_app_data = std::env::var_os("LOCALAPPDATA");
        Self::socket_path_from_local_app_data(local_app_data.as_deref())
    }
}
