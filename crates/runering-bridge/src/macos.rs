//! macOS platform adapter for [`ShellBridge`].
//!
//! # V1 Native Integration Boundary
//!
//! Rune's AppKit backend handles native cursor-relative placement (`AtPointer`) and incoming
//! file drops directly, so [`MacOsBridge::query_cursor`] intentionally returns `Ok(None)` and
//! reports `cursor_ipc: false`.
//!
//! Native macOS global trigger hooks are isolated behind this adapter boundary for the V1
//! Objective-C / CoreGraphics shim:
//! - **`CGEventTap`**: monitors `kCGEventFlagsChanged` and `kCGEventLeftMouseDragged` at the
//!   session tap level to detect modifier double-press (e.g. double-Option / double-Command)
//!   and drag+modifier peek gestures without stealing focus from Finder or the active app.
//! - **`NSPasteboard.Name.drag`**: peeks at active drag pasteboard items (`NSFilenamesPboardType`
//!   / `public.file-url`) when a drag+modifier chord fires so RuneRing can pre-classify files
//!   and open the matching ring before the user releases the mouse button.
//!
//! This module intentionally avoids `#[cfg(target_os = "macos")]`-gated public symbols so the
//! adapter compiles and passes unit tests on Linux and Windows CI hosts without dead-code
//! warnings.

use std::ffi::OsStr;
use std::path::PathBuf;

use crate::{BridgeError, CursorPos, PlatformCapabilities, ShellBridge};

/// macOS [`ShellBridge`] implementation.
#[derive(Clone, Debug, Default)]
pub struct MacOsBridge;

impl MacOsBridge {
    pub fn new() -> Self {
        Self
    }

    /// Resolves the macOS single-instance socket path from an optional `TMPDIR` value,
    /// falling back to `std::env::temp_dir().join("runering.sock")`.
    pub fn socket_path_from_tmpdir(tmpdir: Option<&OsStr>) -> PathBuf {
        if let Some(dir) = tmpdir.filter(|v| !v.is_empty()) {
            return PathBuf::from(dir).join("runering.sock");
        }
        std::env::temp_dir().join("runering.sock")
    }
}

impl ShellBridge for MacOsBridge {
    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities {
            global_shortcuts: true,
            modifier_double_press: true,
            // Rune's `AtPointer` uses native AppKit pointer placement directly.
            cursor_ipc: false,
            layer_shell: false,
            incoming_file_drop: true,
        }
    }

    fn query_cursor(&self) -> Result<Option<CursorPos>, BridgeError> {
        Ok(None)
    }

    fn default_socket_path(&self) -> PathBuf {
        let tmpdir = std::env::var_os("TMPDIR");
        Self::socket_path_from_tmpdir(tmpdir.as_deref())
    }
}
