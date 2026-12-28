//! Native drag+modifier peek state machine and platform monitor trait.
//!
//! When a user drags one or more files and holds a platform modifier key (Option on macOS,
//! Alt on Windows) for at least `hold_ms` (default 120 ms), [`DragPeekStateMachine`] emits
//! [`DragPeekAction::Summon`] once. Releasing the modifier emits [`DragPeekAction::Dismiss`].
//!
//! Debouncing ensures accidental Alt-Tab / Option presses or brief taps never false-trigger
//! the radial ring.

use std::path::PathBuf;

use crate::CursorPos;

/// Default sustained modifier hold duration (in milliseconds) before summoning the ring.
pub const DEFAULT_HOLD_MS: u64 = 120;

/// Describes whether native global drag+modifier peeking is available on the current platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragPeekSupport {
    /// Supported natively via OS event/input queries.
    Supported,
    /// Supported on this OS, but requires an explicit user permission grant first.
    PermissionRequired(&'static str),
    /// Unavailable on Wayland because compositors do not expose global pointer/modifier drag probes.
    UnsupportedOnWayland,
    /// Unsupported on this platform.
    Unsupported,
}

/// Output action produced by [`DragPeekStateMachine::update`].
#[derive(Clone, Debug, PartialEq)]
pub enum DragPeekAction {
    /// No state transition requiring UI action.
    None,
    /// Summon the ring with the dragged file paths and optional pointer coordinates.
    Summon {
        paths: Vec<PathBuf>,
        cursor: Option<CursorPos>,
    },
    /// Dismiss the previously summoned peek ring.
    Dismiss,
}

/// Point-in-time snapshot sampled from a [`DragPeekMonitor`].
#[derive(Clone, Debug, PartialEq)]
pub struct DragPeekSample {
    pub now_ms: u64,
    pub modifier_held: bool,
    pub drag_active: bool,
    pub paths: Vec<PathBuf>,
    pub cursor: Option<CursorPos>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PeekState {
    Idle,
    Armed { since_ms: u64 },
    Summoned,
}

/// Debounced state machine turning raw [`DragPeekSample`]s into [`DragPeekAction`]s.
#[derive(Clone, Debug)]
pub struct DragPeekStateMachine {
    hold_ms: u64,
    state: PeekState,
}

impl Default for DragPeekStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl DragPeekStateMachine {
    /// Creates a state machine with the default [`DEFAULT_HOLD_MS`] (120 ms) debounce.
    pub fn new() -> Self {
        Self::with_hold_ms(DEFAULT_HOLD_MS)
    }

    /// Creates a state machine with a custom modifier hold debounce duration in milliseconds.
    pub fn with_hold_ms(hold_ms: u64) -> Self {
        Self {
            hold_ms,
            state: PeekState::Idle,
        }
    }

    /// Returns the configured hold debounce duration in milliseconds.
    pub fn hold_ms(&self) -> u64 {
        self.hold_ms
    }

    /// Returns `true` when the peek ring is currently summoned.
    pub fn is_summoned(&self) -> bool {
        self.state == PeekState::Summoned
    }

    /// Resets the state machine back to idle.
    pub fn reset(&mut self) {
        self.state = PeekState::Idle;
    }

    /// Advances the state machine with a new input sample.
    pub fn update(&mut self, sample: DragPeekSample) -> DragPeekAction {
        let ready = sample.drag_active && sample.modifier_held && !sample.paths.is_empty();

        match self.state {
            PeekState::Idle => {
                if ready {
                    if self.hold_ms == 0 {
                        self.state = PeekState::Summoned;
                        DragPeekAction::Summon {
                            paths: sample.paths,
                            cursor: sample.cursor,
                        }
                    } else {
                        self.state = PeekState::Armed {
                            since_ms: sample.now_ms,
                        };
                        DragPeekAction::None
                    }
                } else {
                    DragPeekAction::None
                }
            }
            PeekState::Armed { since_ms } => {
                if !ready {
                    self.state = PeekState::Idle;
                    DragPeekAction::None
                } else if sample.now_ms.saturating_sub(since_ms) >= self.hold_ms {
                    self.state = PeekState::Summoned;
                    DragPeekAction::Summon {
                        paths: sample.paths,
                        cursor: sample.cursor,
                    }
                } else {
                    DragPeekAction::None
                }
            }
            PeekState::Summoned => {
                if !sample.modifier_held {
                    self.state = PeekState::Idle;
                    DragPeekAction::Dismiss
                } else {
                    DragPeekAction::None
                }
            }
        }
    }
}

/// Platform monitor interface that polls live OS drag+modifier state.
pub trait DragPeekMonitor: Send {
    /// Reports whether drag+modifier peeking is supported on this platform.
    fn support(&self) -> DragPeekSupport;

    /// Polls a live [`DragPeekSample`] at timestamp `now_ms`, or returns `None` when
    /// unavailable on the current platform.
    fn poll_sample(&mut self, now_ms: u64) -> Option<DragPeekSample>;
}

/// Returns the default [`DragPeekMonitor`] for the current target OS.
pub fn default_drag_peek_monitor() -> Box<dyn DragPeekMonitor> {
    #[cfg(target_os = "macos")]
    {
        Box::new(crate::macos::MacOsDragPeekMonitor::new())
    }
    #[cfg(target_os = "windows")]
    {
        Box::new(crate::windows::WindowsDragPeekMonitor::new())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Box::new(crate::wayland::WaylandDragPeekMonitor::new())
    }
}
