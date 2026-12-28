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

use crate::drag_peek::{DragPeekMonitor, DragPeekSample, DragPeekSupport};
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

#[cfg(target_os = "windows")]
mod native {
    use crate::CursorPos;

    const VK_LBUTTON: i32 = 0x01;
    const VK_MENU: i32 = 0x12;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(vkey: i32) -> i16;
        fn GetCursorPos(lp_point: *mut Point) -> i32;
    }

    pub fn is_alt_held() -> bool {
        // SAFETY: GetAsyncKeyState takes a virtual-key code scalar and has no pointer arguments.
        let state = unsafe { GetAsyncKeyState(VK_MENU) };
        (state as u16 & 0x8000) != 0
    }

    pub fn is_left_button_held() -> bool {
        // SAFETY: GetAsyncKeyState takes a virtual-key code scalar and has no pointer arguments.
        let state = unsafe { GetAsyncKeyState(VK_LBUTTON) };
        (state as u16 & 0x8000) != 0
    }

    pub fn cursor_pos() -> Option<CursorPos> {
        let mut pt = Point { x: 0, y: 0 };
        // SAFETY: `pt` is a valid, properly aligned `Point` passed as an out-pointer to GetCursorPos.
        let ok = unsafe { GetCursorPos(&mut pt) };
        if ok != 0 {
            Some(CursorPos {
                x: pt.x as f32,
                y: pt.y as f32,
            })
        } else {
            None
        }
    }
}

/// Windows drag+modifier peek monitor backed by Win32 `user32` `GetAsyncKeyState` and `GetCursorPos`.
#[derive(Clone, Debug, Default)]
pub struct WindowsDragPeekMonitor {
    staged_paths: Vec<PathBuf>,
}

impl WindowsDragPeekMonitor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Updates the file paths observed from the active OLE drag session.
    pub fn set_staged_paths(&mut self, paths: Vec<PathBuf>) {
        self.staged_paths = paths;
    }

    /// Returns the currently staged drag file paths.
    pub fn staged_paths(&self) -> &[PathBuf] {
        &self.staged_paths
    }

    /// Queries whether the Windows Alt (`VK_MENU`) modifier key is currently held.
    /// Returns `false` on non-Windows hosts.
    pub fn is_alt_held(&self) -> bool {
        #[cfg(target_os = "windows")]
        {
            native::is_alt_held()
        }
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    }
}

impl DragPeekMonitor for WindowsDragPeekMonitor {
    fn support(&self) -> DragPeekSupport {
        DragPeekSupport::Supported
    }

    fn poll_sample(&mut self, now_ms: u64) -> Option<DragPeekSample> {
        #[cfg(target_os = "windows")]
        {
            Some(DragPeekSample {
                now_ms,
                modifier_held: native::is_alt_held(),
                drag_active: native::is_left_button_held(),
                paths: self.staged_paths.clone(),
                cursor: native::cursor_pos(),
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = now_ms;
            None
        }
    }
}
