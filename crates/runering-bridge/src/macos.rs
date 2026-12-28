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

use crate::drag_peek::{DragPeekMonitor, DragPeekSample, DragPeekSupport};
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

#[cfg(target_os = "macos")]
mod native {
    const K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION_STATE: i32 = 0;
    const K_CG_EVENT_FLAG_MASK_ALTERNATE: u64 = 0x0008_0000;
    const K_CG_MOUSE_BUTTON_LEFT: u32 = 0;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventSourceFlagsState(state_id: i32) -> u64;
        fn CGEventSourceButtonState(state_id: i32, button: u32) -> bool;
    }

    pub fn is_option_held() -> bool {
        // SAFETY: CGEventSourceFlagsState is a thread-safe CoreGraphics C query taking a
        // scalar state ID and returning a bitmask with no pointer dereferences.
        let flags =
            unsafe { CGEventSourceFlagsState(K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION_STATE) };
        (flags & K_CG_EVENT_FLAG_MASK_ALTERNATE) != 0
    }

    pub fn is_left_button_held() -> bool {
        // SAFETY: CGEventSourceButtonState is a thread-safe CoreGraphics C query taking
        // scalar identifiers and returning a bool.
        unsafe {
            CGEventSourceButtonState(
                K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION_STATE,
                K_CG_MOUSE_BUTTON_LEFT,
            )
        }
    }
}

/// macOS drag+modifier peek monitor backed by CoreGraphics `CGEventSourceFlagsState`.
#[derive(Clone, Debug, Default)]
pub struct MacOsDragPeekMonitor {
    staged_paths: Vec<PathBuf>,
}

impl MacOsDragPeekMonitor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Updates the file paths observed from the active drag pasteboard.
    pub fn set_staged_paths(&mut self, paths: Vec<PathBuf>) {
        self.staged_paths = paths;
    }

    /// Returns the currently staged drag file paths.
    pub fn staged_paths(&self) -> &[PathBuf] {
        &self.staged_paths
    }

    /// Queries whether the macOS Option (`⌥`) modifier key is currently held.
    /// Returns `false` on non-macOS hosts.
    pub fn is_option_held(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            native::is_option_held()
        }
        #[cfg(not(target_os = "macos"))]
        {
            false
        }
    }
}

impl DragPeekMonitor for MacOsDragPeekMonitor {
    fn support(&self) -> DragPeekSupport {
        DragPeekSupport::Supported
    }

    fn poll_sample(&mut self, now_ms: u64) -> Option<DragPeekSample> {
        #[cfg(target_os = "macos")]
        {
            Some(DragPeekSample {
                now_ms,
                modifier_held: native::is_option_held(),
                drag_active: native::is_left_button_held(),
                paths: self.staged_paths.clone(),
                cursor: None,
            })
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = now_ms;
            None
        }
    }
}
