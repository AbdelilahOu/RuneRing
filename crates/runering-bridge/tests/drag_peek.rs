use std::path::PathBuf;

use runering_bridge::{
    default_drag_peek_monitor, CursorPos, DragPeekAction, DragPeekMonitor, DragPeekSample,
    DragPeekStateMachine, DragPeekSupport, MacOsDragPeekMonitor, WaylandDragPeekMonitor,
    WindowsDragPeekMonitor, DEFAULT_HOLD_MS,
};

fn sample_paths() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/tmp/photo.png"),
        PathBuf::from("/tmp/doc.pdf"),
    ]
}

#[test]
fn modifier_alone_without_drag_never_summons() {
    let mut sm = DragPeekStateMachine::new();
    assert_eq!(sm.hold_ms(), DEFAULT_HOLD_MS);

    for t in [0, 50, 120, 250, 1_000] {
        let action = sm.update(DragPeekSample {
            now_ms: t,
            modifier_held: true,
            drag_active: false,
            paths: sample_paths(),
            cursor: Some(CursorPos { x: 200.0, y: 150.0 }),
        });
        assert_eq!(action, DragPeekAction::None);
        assert!(!sm.is_summoned());
    }
}

#[test]
fn drag_with_brief_modifier_tap_under_hold_ms_never_summons() {
    let mut sm = DragPeekStateMachine::with_hold_ms(120);

    // Arm at t = 100
    assert_eq!(
        sm.update(DragPeekSample {
            now_ms: 100,
            modifier_held: true,
            drag_active: true,
            paths: sample_paths(),
            cursor: None,
        }),
        DragPeekAction::None
    );

    // Still under 120 ms at t = 219
    assert_eq!(
        sm.update(DragPeekSample {
            now_ms: 219,
            modifier_held: true,
            drag_active: true,
            paths: sample_paths(),
            cursor: None,
        }),
        DragPeekAction::None
    );

    // Modifier released before threshold -> disarms silently
    assert_eq!(
        sm.update(DragPeekSample {
            now_ms: 220,
            modifier_held: false,
            drag_active: true,
            paths: sample_paths(),
            cursor: None,
        }),
        DragPeekAction::None
    );
    assert!(!sm.is_summoned());

    // Subsequent hold starts a fresh debounce window from t = 300
    assert_eq!(
        sm.update(DragPeekSample {
            now_ms: 300,
            modifier_held: true,
            drag_active: true,
            paths: sample_paths(),
            cursor: None,
        }),
        DragPeekAction::None
    );
    assert_eq!(
        sm.update(DragPeekSample {
            now_ms: 419,
            modifier_held: true,
            drag_active: true,
            paths: sample_paths(),
            cursor: None,
        }),
        DragPeekAction::None
    );
}

#[test]
fn drag_with_sustained_modifier_hold_summons_once_and_release_dismisses() {
    let mut sm = DragPeekStateMachine::with_hold_ms(120);
    let paths = sample_paths();
    let cursor = Some(CursorPos { x: 640.0, y: 360.0 });

    // Arm at t = 1_000
    assert_eq!(
        sm.update(DragPeekSample {
            now_ms: 1_000,
            modifier_held: true,
            drag_active: true,
            paths: paths.clone(),
            cursor,
        }),
        DragPeekAction::None
    );

    // Reach threshold at t = 1_120 -> emits Summon
    assert_eq!(
        sm.update(DragPeekSample {
            now_ms: 1_120,
            modifier_held: true,
            drag_active: true,
            paths: paths.clone(),
            cursor,
        }),
        DragPeekAction::Summon {
            paths: paths.clone(),
            cursor,
        }
    );
    assert!(sm.is_summoned());

    // Holding longer does NOT emit Summon again
    assert_eq!(
        sm.update(DragPeekSample {
            now_ms: 1_500,
            modifier_held: true,
            drag_active: true,
            paths: paths.clone(),
            cursor,
        }),
        DragPeekAction::None
    );
    assert!(sm.is_summoned());

    // Releasing modifier emits Dismiss once
    assert_eq!(
        sm.update(DragPeekSample {
            now_ms: 1_600,
            modifier_held: false,
            drag_active: true,
            paths: paths.clone(),
            cursor,
        }),
        DragPeekAction::Dismiss
    );
    assert!(!sm.is_summoned());

    // Subsequent idle ticks emit None
    assert_eq!(
        sm.update(DragPeekSample {
            now_ms: 1_700,
            modifier_held: false,
            drag_active: false,
            paths,
            cursor,
        }),
        DragPeekAction::None
    );
}

#[test]
fn empty_paths_never_summon() {
    let mut sm = DragPeekStateMachine::with_hold_ms(120);

    for t in [0, 60, 120, 500] {
        let action = sm.update(DragPeekSample {
            now_ms: t,
            modifier_held: true,
            drag_active: true,
            paths: Vec::new(),
            cursor: Some(CursorPos { x: 10.0, y: 20.0 }),
        });
        assert_eq!(action, DragPeekAction::None);
        assert!(!sm.is_summoned());
    }
}

#[test]
fn drag_ending_while_armed_disarms_without_summoning() {
    let mut sm = DragPeekStateMachine::with_hold_ms(120);

    assert_eq!(
        sm.update(DragPeekSample {
            now_ms: 10,
            modifier_held: true,
            drag_active: true,
            paths: sample_paths(),
            cursor: None,
        }),
        DragPeekAction::None
    );

    // Drag stops before hold_ms elapses
    assert_eq!(
        sm.update(DragPeekSample {
            now_ms: 80,
            modifier_held: true,
            drag_active: false,
            paths: sample_paths(),
            cursor: None,
        }),
        DragPeekAction::None
    );

    // Even if drag resumes later, timer must have reset
    assert_eq!(
        sm.update(DragPeekSample {
            now_ms: 130,
            modifier_held: true,
            drag_active: true,
            paths: sample_paths(),
            cursor: None,
        }),
        DragPeekAction::None
    );
    assert!(!sm.is_summoned());
}

#[test]
fn platform_monitors_report_expected_support() {
    let mut wayland = WaylandDragPeekMonitor::new();
    assert_eq!(wayland.support(), DragPeekSupport::UnsupportedOnWayland);
    assert_eq!(wayland.poll_sample(100), None);

    let mut macos = MacOsDragPeekMonitor::new();
    assert_eq!(macos.support(), DragPeekSupport::Supported);
    macos.set_staged_paths(sample_paths());
    assert_eq!(macos.staged_paths(), sample_paths().as_slice());
    #[cfg(not(target_os = "macos"))]
    {
        assert!(!macos.is_option_held());
        assert_eq!(macos.poll_sample(100), None);
    }

    let mut windows = WindowsDragPeekMonitor::new();
    assert_eq!(windows.support(), DragPeekSupport::Supported);
    windows.set_staged_paths(sample_paths());
    assert_eq!(windows.staged_paths(), sample_paths().as_slice());
    #[cfg(not(target_os = "windows"))]
    {
        assert!(!windows.is_alt_held());
        assert_eq!(windows.poll_sample(100), None);
    }

    let default_monitor = default_drag_peek_monitor();
    #[cfg(target_os = "macos")]
    assert_eq!(default_monitor.support(), DragPeekSupport::Supported);
    #[cfg(target_os = "windows")]
    assert_eq!(default_monitor.support(), DragPeekSupport::Supported);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    assert_eq!(
        default_monitor.support(),
        DragPeekSupport::UnsupportedOnWayland
    );
}
