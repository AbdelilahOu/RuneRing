use std::path::PathBuf;
use std::sync::Arc;

use rune::{
    Align, ClipboardContent, Env, Key, KeyEvent, Mods, OverlayPlacement, Runtime, ScreenEdge,
    TextEdit, Tx, WindowBackdrop,
};
use runering_bridge::{ShortcutApplyResult, ShortcutError, SummonRequest};
use runering_core::{
    AccentColor, ClipboardHistory, ClipboardKind, OverlayEvent, OverlayPhase, RingCategory,
    RingMaterial, RingStyle, ScreenPosition, SliceKind, ToolId,
};
use runering_workers::{AiPackId, AiPackRegistry, ReleaseInfo, TranscribeOutputMode, UndoStore};

use crate::app::events::{on_key, poll, view};
use crate::app::overlay::{
    desired_window_backdrop, overlay_placement_for, FALLBACK_CENTER_TOP_MARGIN,
    SCREEN_ANCHOR_MARGIN,
};
use crate::app::scenes::{parse_launch_mode, LaunchMode};
use crate::app::state::{sample_clipboard_history, ActiveJob, AppState};
use crate::dispatch::ToolParams;
use crate::features::clipboard::panel::ClipboardPanelAction;
use crate::features::files::tool_params::ToolParamsAction;
use crate::features::settings::ai_packs::{AiPackUiStatus, AiPacksPanelAction};
use crate::features::settings::slices::SliceEditorAction;
use crate::features::settings::{SettingsPanelAction, ShortcutCaptureState, UpdateUiState};
use crate::features::studios::StudioState;
use crate::features::ActivePanel;
use crate::ring::sub_ring::build_sub_ring_for_tool;
use crate::ring::{ToastAction, CANVAS_SIZE, STANDALONE_TOAST_HEIGHT, STANDALONE_TOAST_WIDTH};

#[test]
fn drop_files_routes_context_and_escape_dismisses() {
    let mut rt = Runtime::new(
        AppState::default(),
        view,
        (CANVAS_SIZE, CANVAS_SIZE),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.state.phase = OverlayPhase::Summoned;
    rt.state.category = RingCategory::Starter;
    rt.frame(0.0);

    let root = rt.find("runering-root").expect("runering-root element");
    rt.drag_files(vec![PathBuf::from("/tmp/image.png")], Some(root));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.phase, OverlayPhase::DropTargetActive);

    rt.drop_files(vec![PathBuf::from("/tmp/image.png")], Some(root));
    rt.frame(2.0 / 60.0);
    assert_eq!(rt.state.phase, OverlayPhase::Summoned);
    assert_eq!(rt.state.category, RingCategory::Images);
    assert_eq!(rt.state.files, vec![PathBuf::from("/tmp/image.png")]);

    // Dropping mixed files switches automatically to Files ring.
    rt.drop_files(
        vec![
            PathBuf::from("/tmp/image.png"),
            PathBuf::from("/tmp/doc.pdf"),
        ],
        Some(root),
    );
    rt.frame(3.0 / 60.0);
    assert_eq!(rt.state.category, RingCategory::Files);

    // First Escape from a file context ring returns to the initial Starter ring.
    let handled = on_key(
        &mut rt.state,
        &KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        },
        &mut Tx::default(),
    );
    assert!(handled);
    assert_eq!(rt.state.category, RingCategory::Starter);
    assert!(rt.state.files.is_empty());
    assert_ne!(rt.state.phase, OverlayPhase::Hidden);

    // Second Escape from Starter dismisses the overlay cleanly.
    let handled = on_key(
        &mut rt.state,
        &KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        },
        &mut Tx::default(),
    );
    assert!(handled);
    assert_eq!(rt.state.phase, OverlayPhase::Hidden);
}

#[test]
fn summon_request_routes_empty_images_and_files() {
    let mut state = AppState::default();
    state.summon_with(
        SummonRequest {
            paths: vec![],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Starter);
    assert_eq!(state.phase, OverlayPhase::Summoned);

    state.summon_with(
        SummonRequest {
            paths: vec![PathBuf::from("photo.webp")],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Images);

    state.summon_with(
        SummonRequest {
            paths: vec![PathBuf::from("photo.webp"), PathBuf::from("notes.txt")],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Files);
}

#[test]
fn end_to_end_zip_and_undo_runs_off_ui_thread() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("notes.txt");
    std::fs::write(&file, b"hello runering").expect("write notes.txt");

    let mut state = AppState {
        undo_store: Arc::new(UndoStore::open_in_memory().expect("in-memory undo")),
        ..AppState::default()
    };
    state.summon_with(
        SummonRequest {
            paths: vec![file.clone()],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Files);

    // Find the Zip slice in Files Ring and trigger it.
    let zip_idx = state
        .active_slices()
        .iter()
        .position(|s| {
            matches!(
                s.kind,
                runering_core::SliceKind::BuiltIn(runering_core::ToolId::FileZip)
            )
        })
        .expect("Zip slice in Files ring");

    state.trigger_slice(zip_idx, None);
    assert!(matches!(state.phase, OverlayPhase::Executing(_)));

    // Wait for background worker completion.
    for _ in 0..100 {
        if state.drain_job_completions(None) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    let OverlayPhase::ToastFeedback(undo_id) = state.phase else {
        panic!("expected ToastFeedback, got {:?}", state.phase);
    };
    assert!(undo_id > 0, "zip should record a real UndoId");
    let zip_path = state.last_output.clone().expect("primary zip output");
    assert!(zip_path.exists(), "zip archive should exist on disk");

    // Trigger Reveal and then Undo (off-UI-thread).
    state.handle_toast_action(ToastAction::Reveal(undo_id), None);
    assert!(state.toast_message.contains("Revealed"));

    state.handle_toast_action(ToastAction::Undo(undo_id), None);
    for _ in 0..100 {
        if state.drain_job_completions(None) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        !zip_path.exists(),
        "undo should delete the created zip archive"
    );
}

#[test]
fn starter_ring_toggles_clipboard_and_settings_panels_live() {
    let mut state = AppState::default();
    state.summon_with(
        SummonRequest {
            paths: vec![],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Starter);
    assert_eq!(state.active_panel, ActivePanel::None);

    let clip_idx = state
        .active_slices()
        .iter()
        .position(|s| matches!(s.kind, SliceKind::BuiltIn(ToolId::StarterClipboard)))
        .expect("StarterClipboard slice");
    state.trigger_slice(clip_idx, None);
    assert_eq!(state.active_panel, ActivePanel::Clipboard);

    let settings_idx = state
        .active_slices()
        .iter()
        .position(|s| matches!(s.kind, SliceKind::BuiltIn(ToolId::StarterSettings)))
        .expect("StarterSettings slice");
    state.trigger_slice(settings_idx, None);
    assert_eq!(state.active_panel, ActivePanel::Settings);

    assert_eq!(state.look.accent, AccentColor::White);
    state.handle_settings_action(SettingsPanelAction::SetStyle(RingStyle::Glass), None);
    state.handle_settings_action(SettingsPanelAction::SetMaterial(RingMaterial::Clear), None);
    state.handle_settings_action(SettingsPanelAction::SetAccent(AccentColor::Ice), None);
    assert_eq!(state.look.style, RingStyle::Glass);
    assert_eq!(state.look.material, RingMaterial::Clear);
    assert_eq!(state.look.accent, AccentColor::Ice);

    // Escape closes active panel before dismissing overlay.
    let handled = on_key(
        &mut state,
        &KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        },
        &mut Tx::default(),
    );
    assert!(handled);
    assert_eq!(state.active_panel, ActivePanel::None);
    assert_eq!(state.phase, OverlayPhase::Summoned);
}

#[test]
fn file_shelf_pin_and_drag_out_handles_cancellation_cleanly() {
    let mut state = AppState::default();
    let files = vec![
        PathBuf::from("/tmp/runering-shelf-a.png"),
        PathBuf::from("/tmp/runering-shelf-b.pdf"),
    ];
    state.summon_with(
        SummonRequest {
            paths: files.clone(),
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Files);

    // Triggering Pin to Shelf pins active files (deduplicated) and opens the Shelf panel.
    let pin_idx = state
        .active_slices()
        .iter()
        .position(|s| matches!(s.kind, SliceKind::BuiltIn(ToolId::FilePinToShelf)))
        .expect("FilePinToShelf slice in Files ring");
    state.trigger_slice(pin_idx, None);
    assert_eq!(state.active_panel, ActivePanel::Shelf);
    assert_eq!(state.shelf.pinned_files, files);

    // Re-pinning the same files does not create duplicates.
    state.shelf.pin_files(&files);
    assert_eq!(state.shelf.pinned_files.len(), 2);

    // Drive outgoing drag via rune::Runtime and verify DragOutcome::Cancelled is handled cleanly.
    let mut rt = Runtime::new(
        state,
        view,
        (420.0, 420.0),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.frame(0.0);
    let (x, y) = rt.find("shelf-chip-0").expect("shelf-chip-0 element");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(x + 24.0, y);
    assert!(
        rt.events
            .iter()
            .any(|e| e.starts_with("drag-out ") && e.ends_with("shelf-chip-0")),
        "expected drag-out event for shelf-chip-0, got {:?}",
        rt.events
    );
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.shelf.dragging_idx, None);
    assert_eq!(
        rt.state.shelf.last_drag_outcome,
        Some(rune::DragOutcome::Cancelled)
    );
}

#[test]
fn tool_params_panel_opens_estimates_and_executes_rename() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("draft.txt");
    std::fs::write(&file, b"runering ux polish").expect("write draft.txt");

    let mut state = AppState {
        undo_store: Arc::new(UndoStore::open_in_memory().expect("in-memory undo")),
        ..AppState::default()
    };
    state.summon_with(
        SummonRequest {
            paths: vec![file.clone()],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Files);

    // Trigger FileRename slice -> opens ToolParams panel pre-filled with "draft.txt".
    let rename_idx = state
        .active_slices()
        .iter()
        .position(|s| matches!(s.kind, SliceKind::BuiltIn(ToolId::FileRename)))
        .expect("FileRename slice in Files ring");
    state.trigger_slice(rename_idx, None);
    assert_eq!(state.active_panel, ActivePanel::ToolParams);
    let tp = state.tool_params.as_mut().expect("tool_params active");
    assert_eq!(tp.tool, ToolId::FileRename);
    assert_eq!(tp.rename_edit.text, "draft.txt");

    // Update rename target and run via ToolParamsAction::Run.
    tp.rename_edit.text = "final.txt".to_owned();
    state.handle_tool_params_action(ToolParamsAction::Run, None);
    assert_eq!(state.active_panel, ActivePanel::None);
    assert!(matches!(state.phase, OverlayPhase::Executing(_)));

    for _ in 0..100 {
        if state.drain_job_completions(None) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    let renamed = dir.path().join("final.txt");
    assert!(renamed.exists(), "renamed file should exist");
    assert!(!file.exists(), "original filename should be moved");
}

#[test]
fn sub_ring_image_compress_hover_updates_estimate_and_click_runs_immediately() {
    // Minimal valid 1x1 RGBA PNG.
    const ONE_BY_ONE_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8,
        0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let dir = tempfile::tempdir().expect("tempdir");
    let img_path = dir.path().join("pixel.png");
    std::fs::write(&img_path, ONE_BY_ONE_PNG).expect("write pixel.png");

    let mut state = AppState {
        undo_store: Arc::new(UndoStore::open_in_memory().expect("in-memory undo")),
        ..AppState::default()
    };
    state.summon_with(
        SummonRequest {
            paths: vec![img_path.clone()],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Images);

    // Triggering Compress enters a nested radial sub-ring (no modal dialog!).
    let compress_idx = state
        .active_slices()
        .iter()
        .position(|s| matches!(s.kind, SliceKind::BuiltIn(ToolId::ImageCompress)))
        .expect("ImageCompress slice");
    state.trigger_slice(compress_idx, None);
    assert_eq!(state.active_panel, ActivePanel::None);
    assert!(state.active_sub_ring.is_some());
    let labels: Vec<&str> = state
        .active_slices()
        .iter()
        .map(|s| s.label.as_str())
        .collect();
    assert_eq!(labels, vec!["60%", "75%", "85%", "95%"]);

    // Hovering slice 0 ("60%") triggers off-UI-thread size estimate and populates preview caption.
    state.transition(
        OverlayEvent::PointerHit(runering_core::HitResult::Slice(0)),
        None,
    );
    for _ in 0..100 {
        if state.drain_estimate_results() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let preview = state
        .sub_ring_preview_caption()
        .expect("preview caption should be visible");
    assert!(
        preview.starts_with("60% · ~"),
        "unexpected compress preview caption: {preview}"
    );

    // Clicking slice 0 ("60%") executes compression immediately and exits the sub-ring.
    state.trigger_slice(0, None);
    assert!(state.active_sub_ring.is_none());
    for _ in 0..100 {
        if state.drain_job_completions(None) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let out = state.last_output.clone().expect("compressed output path");
    assert!(out.exists(), "compressed sibling image should exist");

    // Re-entering a sub-ring and pressing Escape returns to parent ring without dismissing.
    state.trigger_slice(compress_idx, None);
    assert!(state.active_sub_ring.is_some());
    let mut tx = Tx::default();
    assert!(on_key(
        &mut state,
        &KeyEvent {
            key: Key::Escape,
            mods: Mods::NONE,
        },
        &mut tx,
    ));
    assert!(state.active_sub_ring.is_none());
    assert_ne!(state.phase, OverlayPhase::Hidden);
}

#[test]
fn clipboard_copy_and_toast_reveal_use_rune_tx_cross_platform() {
    let state = AppState {
        active_panel: ActivePanel::Clipboard,
        clipboard: sample_clipboard_history(),
        ..Default::default()
    };
    let target_entry = state.clipboard.entries()[0].clone();

    let mut rt = Runtime::new(
        state,
        view,
        (420.0, 420.0),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.frame(0.0);

    let copy_key = format!("clip-copy-{}", target_entry.id);
    let (x, y) = rt.find(&copy_key).expect("clip-copy button");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);

    assert!(
        rt.state.toast_message.contains(&target_entry.content),
        "expected toast_message to mention copied content, got {}",
        rt.state.toast_message
    );

    // Verify ingest_os_clipboard classifies links and inserts at front.
    let clip_content = ClipboardContent::new("https://runering.dev/ux-polish");
    rt.state.ingest_os_clipboard(&clip_content);
    assert_eq!(
        rt.state.clipboard.entries()[0].content,
        "https://runering.dev/ux-polish"
    );
    assert_eq!(rt.state.clipboard.entries()[0].kind, ClipboardKind::Link);

    // Verify Toast Reveal button invokes Tx::reveal_path cleanly.
    rt.update(|s, _| {
        s.active_panel = ActivePanel::None;
        s.phase = OverlayPhase::ToastFeedback(7);
        s.last_output = Some(PathBuf::from("/tmp/runering-output.png"));
        s.toast_message = "Compressed · -58%".to_owned();
    });
    rt.frame(2.0 / 60.0);

    let (rx, ry) = rt.find("toast-reveal-btn").expect("toast-reveal-btn");
    rt.pointer_down(rx, ry);
    rt.pointer_up(rx, ry);
    rt.frame(3.0 / 60.0);

    let reqs = rt.take_path_requests();
    assert_eq!(
        reqs,
        vec![rune::PathRequest {
            path: PathBuf::from("/tmp/runering-output.png"),
            action: rune::PathAction::Reveal,
        }]
    );
}

#[test]
fn slice_editor_opens_from_settings_and_mutates_slices() {
    let mut state = AppState {
        active_panel: ActivePanel::Settings,
        ..Default::default()
    };
    state.handle_settings_action(SettingsPanelAction::OpenSliceEditor, None);
    assert_eq!(state.active_panel, ActivePanel::SliceEditor);

    state.handle_slice_editor_action(SliceEditorAction::SelectCategory(RingCategory::Files));
    let initial_len = state.config.slices_for(RingCategory::Files).len();

    state.slice_editor.label_edit = TextEdit::new("Open Code");
    state.slice_editor.cmd_edit = TextEdit::new("code {path}");
    state.handle_slice_editor_action(SliceEditorAction::SelectIcon(2)); // "link"
    state.handle_slice_editor_action(SliceEditorAction::AddAndSave);

    let slices = state.config.slices_for(RingCategory::Files);
    assert_eq!(slices.len(), initial_len + 1);
    let added = slices.last().expect("added slice");
    assert_eq!(added.label, "Open Code");
    assert_eq!(added.icon, "link");
    assert_eq!(
        added.kind,
        SliceKind::ShellCommand {
            cmd: "code".to_owned(),
            args: vec!["{path}".to_owned()],
        }
    );

    // Move added slice up one slot and then remove it.
    state.handle_slice_editor_action(SliceEditorAction::MoveUp(initial_len));
    assert_eq!(
        state.config.slices_for(RingCategory::Files)[initial_len - 1].label,
        "Open Code"
    );
    state.handle_slice_editor_action(SliceEditorAction::Remove(initial_len - 1));
    assert_eq!(
        state.config.slices_for(RingCategory::Files).len(),
        initial_len
    );
}

#[test]
fn clipboard_watch_toggle_and_poll_scheduling() {
    let mut state = AppState::default();
    assert!(
        !state.clipboard_watch_enabled,
        "disabled in headless/test by default"
    );

    state.handle_clipboard_action(ClipboardPanelAction::ToggleWatch, None);
    assert!(state.clipboard_watch_enabled);

    // In live mode (headless = false), poll schedules next_clipboard_poll = now + 2.0.
    state.headless = false;
    let mut tx = Tx::default();
    poll(&mut state, 10.0, &mut tx);
    assert!((state.next_clipboard_poll - 12.0).abs() < f64::EPSILON);

    // Background ingest deduplicates without overwriting toast_message.
    state.toast_message = "Existing toast".to_owned();
    let before_len = state.clipboard.entries().len();
    let clip = ClipboardContent::new("auto-watched-entry");
    state.ingest_os_clipboard_background(&clip);
    assert_eq!(state.clipboard.entries().len(), before_len + 1);
    assert_eq!(state.clipboard.entries()[0].content, "auto-watched-entry");
    assert_eq!(state.toast_message, "Existing toast");

    // Ingesting identical content again is a no-op.
    state.ingest_os_clipboard_background(&clip);
    assert_eq!(state.clipboard.entries().len(), before_len + 1);
}

#[test]
fn settings_auto_update_toggle_and_state_transitions() {
    let mut state = AppState {
        active_panel: ActivePanel::Settings,
        ..Default::default()
    };
    assert!(state.config.auto_check_updates);
    assert_eq!(state.update_state, UpdateUiState::Idle);

    state.handle_settings_action(SettingsPanelAction::ToggleAutoCheckUpdates, None);
    assert!(!state.config.auto_check_updates);
    state.handle_settings_action(SettingsPanelAction::ToggleAutoCheckUpdates, None);
    assert!(state.config.auto_check_updates);

    // Simulate inbox transitions from background updater worker.
    let sample_release = ReleaseInfo {
        version: "0.2.0".to_owned(),
        tag: "v0.2.0".to_owned(),
        html_url: "https://github.com/AbdelilahOu/RuneRing/releases/tag/v0.2.0".to_owned(),
        asset_name: "runering-linux-x86_64.tar.gz".to_owned(),
        asset_url: "https://example.com/runering-linux-x86_64.tar.gz".to_owned(),
        checksums_url: Some("https://example.com/SHA256SUMS.txt".to_owned()),
        release_notes: "Release notes".to_owned(),
    };
    state
        .update_inbox
        .lock()
        .unwrap()
        .push(UpdateUiState::Available(sample_release.clone()));
    assert!(state.drain_update_results());
    assert_eq!(state.update_state, UpdateUiState::Available(sample_release));

    state
        .update_inbox
        .lock()
        .unwrap()
        .push(UpdateUiState::Installed {
            version: "0.2.0".to_owned(),
        });
    assert!(state.drain_update_results());
    assert_eq!(
        state.update_state,
        UpdateUiState::Installed {
            version: "0.2.0".to_owned()
        }
    );

    state
        .update_inbox
        .lock()
        .unwrap()
        .push(UpdateUiState::PackageManaged {
            version: "0.2.0".to_owned(),
            url: "https://github.com/AbdelilahOu/RuneRing/releases/tag/v0.2.0".to_owned(),
        });
    assert!(state.drain_update_results());
    assert!(matches!(
        state.update_state,
        UpdateUiState::PackageManaged { .. }
    ));
}

#[test]
fn desired_overlay_size_scales_responsively_across_all_panels() {
    let mut state = AppState {
        active_panel: ActivePanel::None,
        phase: OverlayPhase::Summoned,
        ..Default::default()
    };

    // ActivePanel::None without toast -> square compact CANVAS_SIZE (264x264).
    assert_eq!(state.desired_overlay_size(), (224.0, 224.0));

    // ActivePanel::None with inline ToastFeedback -> adds TOAST_EXTRA_HEIGHT (40px) below the wheel.
    state.phase = OverlayPhase::ToastFeedback(1);
    assert_eq!(state.desired_overlay_size(), (224.0, 264.0));

    // Standalone toast_only_mode (ring hidden) -> compact floating pill (340x48).
    state.toast_only_mode = true;
    assert_eq!(state.desired_overlay_size(), (340.0, 48.0));
    state.toast_only_mode = false;

    // ActivePanel::Settings -> 640x448 Cap-style sidebar window, always centered.
    state.config.position = ScreenPosition::TopRight;
    state.display_logical_height = Some(900.0);
    state.active_panel = ActivePanel::Settings;
    assert_eq!(state.desired_overlay_size(), (640.0, 448.0));
    assert_eq!(
        state.desired_overlay_placement(),
        OverlayPlacement::Edge {
            edge: ScreenEdge::Top,
            margin: 226.0,
            align: Align::Center,
            inset: 0.0,
        }
    );

    // ActivePanel::ToolParams -> 436x410.
    state.active_panel = ActivePanel::ToolParams;
    assert_eq!(state.desired_overlay_size(), (436.0, 410.0));

    // ActivePanel::Clipboard -> scales with entry count and clamps to [260, 480].
    state.active_panel = ActivePanel::Clipboard;
    state.clipboard = ClipboardHistory::new(50);
    assert_eq!(state.desired_overlay_size(), (456.0, 260.0));
    for i in 0..4 {
        state
            .clipboard
            .push(ClipboardKind::Text, format!("item {i}"), 100 + i);
    }
    assert_eq!(state.desired_overlay_size(), (456.0, 388.0));
    for i in 4..10 {
        state
            .clipboard
            .push(ClipboardKind::Text, format!("item {i}"), 100 + i);
    }
    assert_eq!(state.desired_overlay_size(), (456.0, 480.0));

    // ActivePanel::Shelf -> scales with pinned file count (including batch drag bar) and clamps to [240, 560].
    state.active_panel = ActivePanel::Shelf;
    state.shelf.clear();
    assert_eq!(state.desired_overlay_size(), (456.0, 240.0));
    state.shelf.pin_files(&[
        PathBuf::from("/tmp/a.png"),
        PathBuf::from("/tmp/b.pdf"),
        PathBuf::from("/tmp/c.txt"),
    ]);
    assert_eq!(state.desired_overlay_size(), (456.0, 384.0));
    state.shelf.pin_files(&[
        PathBuf::from("/tmp/d.txt"),
        PathBuf::from("/tmp/e.txt"),
        PathBuf::from("/tmp/f.txt"),
        PathBuf::from("/tmp/g.txt"),
    ]);
    assert_eq!(state.desired_overlay_size(), (456.0, 560.0));

    // ActivePanel::PinBox -> compact collapsed box vs hover-expanded drawer.
    state.active_panel = ActivePanel::PinBox;
    state.shelf.expanded = false;
    assert_eq!(
        state.desired_overlay_size(),
        crate::features::files::shelf::PIN_BOX_COLLAPSED_SIZE
    );
    state.shelf.expanded = true;
    assert_eq!(
        state.desired_overlay_size(),
        state.shelf.desired_dock_size()
    );

    // ActivePanel::SliceEditor -> scales with active category slice count and clamps to [440, 620].
    state.active_panel = ActivePanel::SliceEditor;
    state.slice_editor.category = RingCategory::Files;
    let files_len = state.config.slices_for(RingCategory::Files).len().min(8) as f32;
    assert_eq!(
        state.desired_overlay_size(),
        (492.0, (345.0 + files_len * 38.0).clamp(440.0, 620.0))
    );
}

#[test]
fn ai_packs_panel_opens_from_settings_and_sizes_responsively() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut state = AppState {
        active_panel: ActivePanel::Settings,
        ai_pack_registry: AiPackRegistry::new(dir.path()),
        ..Default::default()
    };

    state.handle_settings_action(SettingsPanelAction::OpenAiPacks, None);
    assert_eq!(state.active_panel, ActivePanel::AiPacks);
    assert_eq!(state.desired_overlay_size(), (472.0, 440.0));

    // Simulate pack installation in the isolated temp registry and verify refresh + remove.
    let model_path = state.ai_pack_registry.model_path(AiPackId::PdfOcr);
    std::fs::write(&model_path, b"test-ocr-pack-bytes").expect("write mock pack");
    state.refresh_ai_pack_statuses();
    assert_eq!(
        state.ai_pack_statuses.get(&AiPackId::PdfOcr),
        Some(&AiPackUiStatus::Installed(19))
    );

    state.handle_ai_packs_action(AiPacksPanelAction::Remove(AiPackId::PdfOcr));
    for _ in 0..100 {
        if state.drain_ai_pack_results() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(
        state.ai_pack_statuses.get(&AiPackId::PdfOcr),
        Some(&AiPackUiStatus::Idle)
    );
    assert!(!model_path.exists());

    state.handle_ai_packs_action(AiPacksPanelAction::BackToSettings);
    assert_eq!(state.active_panel, ActivePanel::Settings);
}

#[test]
fn toast_dismiss_does_not_retrigger_bloom_animation() {
    let mut state = AppState {
        now: 10.0,
        phase: OverlayPhase::ToastFeedback(1),
        ..Default::default()
    };
    state.bloom.set(1.0);

    // Dismissing toast back to Summoned must keep bloom settled at 1.0 with zero re-animation.
    state.transition(OverlayEvent::Summon, None);
    assert_eq!(state.phase, OverlayPhase::Summoned);
    assert!((state.bloom.sample(10.0) - 1.0).abs() < f32::EPSILON);
    assert!(state.bloom.is_settled(10.0));

    // Summoning from Hidden still triggers the initial bloom animation.
    state.phase = OverlayPhase::Hidden;
    state.bloom.set(0.0);
    state.transition(OverlayEvent::Summon, None);
    assert_eq!(state.phase, OverlayPhase::Summoned);
    assert!(!state.bloom.is_settled(10.0));
}

#[test]
fn settings_shortcut_recorder_handles_keys_escape_and_conflicts() {
    let mut state = AppState {
        active_panel: ActivePanel::Settings,
        ..Default::default()
    };
    assert_eq!(state.config.summon_shortcut, "alt+space");

    // Clicking recorder enters Listening state.
    state.handle_settings_action(SettingsPanelAction::ToggleRecordShortcut, None);
    assert!(matches!(
        state.shortcut_capture,
        ShortcutCaptureState::Listening { .. }
    ));

    // Escape cancels recording without closing Settings.
    let mut tx = Tx::default();
    assert!(on_key(
        &mut state,
        &KeyEvent {
            key: Key::Escape,
            mods: Mods::NONE,
        },
        &mut tx,
    ));
    assert_eq!(state.shortcut_capture, ShortcutCaptureState::Idle);
    assert_eq!(state.active_panel, ActivePanel::Settings);

    // Start listening again; bare key without modifiers shows inline hint.
    state.handle_settings_action(SettingsPanelAction::ToggleRecordShortcut, None);
    assert!(on_key(
        &mut state,
        &KeyEvent {
            key: Key::Text("r".to_owned()),
            mods: Mods::NONE,
        },
        &mut tx,
    ));
    assert!(matches!(
        state.shortcut_capture,
        ShortcutCaptureState::Listening { hint: Some(_), .. }
    ));

    // Conflict result keeps previous shortcut and exposes red conflict error.
    state.shortcut_inbox.lock().unwrap().push((
        "alt+space".to_owned(),
        Err(ShortcutError::Conflict {
            owner: "Toggle dictation".to_owned(),
        }),
    ));
    assert!(state.drain_shortcut_results());
    assert_eq!(state.config.summon_shortcut, "alt+space");
    assert_eq!(
        state.shortcut_capture,
        ShortcutCaptureState::Conflict("Already used by \"Toggle dictation\"".to_owned())
    );

    // Successful live apply updates config and shows Applied live.
    state
        .shortcut_inbox
        .lock()
        .unwrap()
        .push(("super+r".to_owned(), Ok(ShortcutApplyResult::AppliedLive)));
    assert!(state.drain_shortcut_results());
    assert_eq!(state.config.summon_shortcut, "super+r");
    assert_eq!(
        state.shortcut_capture,
        ShortcutCaptureState::Saved {
            note: "Applied live".to_owned()
        }
    );
}

#[test]
fn desired_window_backdrop_maps_materials_for_platform() {
    assert_eq!(
        desired_window_backdrop(RingMaterial::Solid),
        WindowBackdrop::None
    );

    #[cfg(target_os = "windows")]
    let expected_translucent = WindowBackdrop::Acrylic;
    #[cfg(target_os = "macos")]
    let expected_translucent = WindowBackdrop::None;
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let expected_translucent = WindowBackdrop::Blur;

    assert_eq!(
        desired_window_backdrop(RingMaterial::Clear),
        expected_translucent
    );
    assert_eq!(
        desired_window_backdrop(RingMaterial::Frosted),
        expected_translucent
    );
}

#[test]
fn hover_stays_responsive_during_running_jobs_and_visible_toasts() {
    let mut state = AppState {
        now: 1.0,
        ..Default::default()
    };
    state.summon_with(
        SummonRequest {
            paths: vec![],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Starter);

    // Simulate an in-flight background job.
    state.active_jobs.push(ActiveJob {
        id: 42,
        label: "Compress".to_owned(),
        started_at: 1.0,
        interactive: false,
        is_undo: false,
    });
    state.transition(OverlayEvent::StartExecution(42), None);
    assert_eq!(state.phase, OverlayPhase::Executing(42));
    // Below 200ms threshold -> no spinner flicker yet.
    assert!(state.loading_angle().is_none());

    // Advance time past 200ms -> inner-ring loading animation activates.
    state.now = 1.35;
    assert!(state.loading_angle().is_some());
    assert_eq!(state.busy_summary().as_deref(), Some("Compress"));

    // Moving pointer across slices updates hovered_slice immediately while job is still running.
    state.transition(
        OverlayEvent::PointerHit(runering_core::HitResult::Slice(0)),
        None,
    );
    assert_eq!(state.hovered_slice, Some(0));
    assert_eq!(state.phase, OverlayPhase::HoveringSlice(0));

    state.transition(
        OverlayEvent::PointerHit(runering_core::HitResult::Slice(2)),
        None,
    );
    assert_eq!(state.hovered_slice, Some(2));
    assert_eq!(state.phase, OverlayPhase::HoveringSlice(2));

    // Moving pointer to center hub clears the blue highlight cleanly.
    state.transition(
        OverlayEvent::PointerHit(runering_core::HitResult::CenterHub),
        None,
    );
    assert_eq!(state.hovered_slice, None);
    assert_eq!(state.phase, OverlayPhase::Summoned);

    // Arm a toast and verify hovering still moves the highlight freely without losing the toast.
    state.arm_toast("Compressed photo.jpg".to_owned(), None, 0, None);
    assert!(state.has_visible_toast());
    state.transition(
        OverlayEvent::PointerHit(runering_core::HitResult::Slice(1)),
        None,
    );
    assert_eq!(state.hovered_slice, Some(1));
    assert!(state.has_visible_toast());

    // Moving outside clears hover even while toast is visible.
    state.transition(
        OverlayEvent::PointerHit(runering_core::HitResult::Outside),
        None,
    );
    assert_eq!(state.hovered_slice, None);
    assert!(state.has_visible_toast());
}

#[test]
fn interactive_color_picker_hides_overlay_and_clears_hover_without_freezing() {
    let mut state = AppState::default();
    state.summon_with(
        SummonRequest {
            paths: vec![],
            cursor: None,
        },
        None,
    );
    let picker_idx = state
        .active_slices()
        .iter()
        .position(|s| matches!(s.kind, SliceKind::BuiltIn(ToolId::StarterColorPicker)))
        .expect("StarterColorPicker slice");

    state.transition(
        OverlayEvent::PointerHit(runering_core::HitResult::Slice(picker_idx)),
        None,
    );
    assert_eq!(state.hovered_slice, Some(picker_idx));

    // Triggering Color Picker hides the overlay and clears hovered_slice cleanly.
    state.trigger_slice(picker_idx, None);
    assert_eq!(state.phase, OverlayPhase::Hidden);
    assert_eq!(state.hovered_slice, None);

    // Re-summoning or switching tools cancels any active interactive process cleanly.
    state.summon_with(
        SummonRequest {
            paths: vec![],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.phase, OverlayPhase::Summoned);
    assert_eq!(state.hovered_slice, None);
    assert!(!state.interactive_slot.has_active());
}

#[test]
fn parse_launch_mode_handles_interactive_summon_daemon_and_headless() {
    let s = |vals: &[&str]| vals.iter().map(|v| (*v).to_owned()).collect::<Vec<_>>();

    assert_eq!(
        parse_launch_mode(&s(&["runering-app"])),
        LaunchMode::Interactive { paths: vec![] }
    );
    assert_eq!(
        parse_launch_mode(&s(&["runering-app", "--summon"])),
        LaunchMode::Interactive { paths: vec![] }
    );
    assert_eq!(
        parse_launch_mode(&s(&["runering-app", "--summon", "a.png", "b.pdf"])),
        LaunchMode::Interactive {
            paths: vec![PathBuf::from("a.png"), PathBuf::from("b.pdf")]
        }
    );
    assert_eq!(
        parse_launch_mode(&s(&["runering-app", "photo.jpg"])),
        LaunchMode::Interactive {
            paths: vec![PathBuf::from("photo.jpg")]
        }
    );
    assert_eq!(
        parse_launch_mode(&s(&["runering-app", "--daemon"])),
        LaunchMode::Daemon
    );
    assert_eq!(
        parse_launch_mode(&s(&["runering-app", "--background"])),
        LaunchMode::Daemon
    );
    assert_eq!(
        parse_launch_mode(&s(&["runering-app", "--snap", "out.png"])),
        LaunchMode::Headless
    );
}

#[test]
fn overlay_placement_for_all_five_anchors_and_display_centering() {
    assert_eq!(
        overlay_placement_for(ScreenPosition::TopLeft, (264.0, 264.0), Some(1080.0)),
        OverlayPlacement::Edge {
            edge: ScreenEdge::Top,
            margin: SCREEN_ANCHOR_MARGIN,
            align: Align::Start,
            inset: SCREEN_ANCHOR_MARGIN,
        }
    );
    assert_eq!(
        overlay_placement_for(ScreenPosition::TopRight, (264.0, 264.0), Some(1080.0)),
        OverlayPlacement::Edge {
            edge: ScreenEdge::Top,
            margin: SCREEN_ANCHOR_MARGIN,
            align: Align::End,
            inset: SCREEN_ANCHOR_MARGIN,
        }
    );
    assert_eq!(
        overlay_placement_for(ScreenPosition::BottomLeft, (264.0, 264.0), Some(1080.0)),
        OverlayPlacement::Edge {
            edge: ScreenEdge::Bottom,
            margin: SCREEN_ANCHOR_MARGIN,
            align: Align::Start,
            inset: SCREEN_ANCHOR_MARGIN,
        }
    );
    assert_eq!(
        overlay_placement_for(ScreenPosition::BottomRight, (264.0, 264.0), Some(1080.0)),
        OverlayPlacement::Edge {
            edge: ScreenEdge::Bottom,
            margin: SCREEN_ANCHOR_MARGIN,
            align: Align::End,
            inset: SCREEN_ANCHOR_MARGIN,
        }
    );
    // Center vertically centers based on logical display height: (1080 - 264) / 2 = 408.
    assert_eq!(
        overlay_placement_for(ScreenPosition::Center, (264.0, 264.0), Some(1080.0)),
        OverlayPlacement::Edge {
            edge: ScreenEdge::Top,
            margin: 408.0,
            align: Align::Center,
            inset: 0.0,
        }
    );
    // Without display height yet, falls back to FALLBACK_CENTER_TOP_MARGIN.
    assert_eq!(
        overlay_placement_for(ScreenPosition::Center, (264.0, 264.0), None),
        OverlayPlacement::Edge {
            edge: ScreenEdge::Top,
            margin: FALLBACK_CENTER_TOP_MARGIN,
            align: Align::Center,
            inset: 0.0,
        }
    );
}

#[test]
fn settings_position_selector_clicks_update_config_position() {
    let state = AppState {
        active_panel: ActivePanel::Settings,
        ..Default::default()
    };
    let mut rt = Runtime::new(
        state,
        view,
        (456.0, 684.0),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.frame(0.0);

    for (key, expected) in [
        ("pos-opt-top-left", ScreenPosition::TopLeft),
        ("pos-opt-top-right", ScreenPosition::TopRight),
        ("pos-opt-bottom-left", ScreenPosition::BottomLeft),
        ("pos-opt-bottom-right", ScreenPosition::BottomRight),
        ("pos-opt-center", ScreenPosition::Center),
    ] {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.config.position, expected, "clicking {key}");
    }
}

#[test]
fn act_and_disappear_reveal_and_expiry_dismiss_while_undo_and_cancel_return_to_ring() {
    // 1. Completing a normal action enters toast_only_mode and renders only the floating pill.
    let mut state = AppState {
        now: 10.0,
        ..Default::default()
    };
    state.summon_with(
        SummonRequest {
            paths: vec![],
            cursor: None,
        },
        None,
    );
    state.active_jobs.push(ActiveJob {
        id: 1,
        label: "Compress".to_owned(),
        started_at: 10.0,
        interactive: false,
        is_undo: false,
    });
    state.job_inbox.lock().unwrap().push((
        1,
        runering_workers::JobStatus::Completed {
            summary: "Compressed · -58%".to_owned(),
            primary_output: Some(PathBuf::from("/tmp/compressed.png")),
            undo_id: Some(7),
        },
    ));
    assert!(state.drain_job_completions(None));
    assert!(state.toast_only_mode);
    assert!(state.has_visible_toast());
    assert_eq!(
        state.desired_overlay_size(),
        (STANDALONE_TOAST_WIDTH, STANDALONE_TOAST_HEIGHT)
    );

    // Clicking Reveal dismisses the overlay immediately without returning to the ring.
    let mut tx = Tx::default();
    state.handle_toast_action(ToastAction::Reveal(7), Some(&mut tx));
    assert_eq!(state.phase, OverlayPhase::Hidden);
    assert!(!state.toast_only_mode);

    // 2. Letting the completion toast expire dismisses the overlay completely.
    state.summon_with(
        SummonRequest {
            paths: vec![],
            cursor: None,
        },
        None,
    );
    state.toast_only_mode = true;
    state.arm_toast("Copied path".to_owned(), None, 0, Some(&mut tx));
    let due = state.toast_attempt.expect("toast_attempt armed").1;
    poll(&mut state, due + 0.1, &mut tx);
    assert_eq!(state.phase, OverlayPhase::Hidden);
    assert!(!state.toast_only_mode);
    assert!(!state.has_visible_toast());

    // 3. Cancelling an interactive action (Screenshot / Color Picker) returns to the ring.
    state.summon_with(
        SummonRequest {
            paths: vec![],
            cursor: None,
        },
        None,
    );
    state.active_jobs.push(ActiveJob {
        id: 2,
        label: "Screenshot".to_owned(),
        started_at: 20.0,
        interactive: true,
        is_undo: false,
    });
    state.phase = OverlayPhase::Hidden;
    state.job_inbox.lock().unwrap().push((
        2,
        runering_workers::JobStatus::Failed(
            "__RUNERING_CANCELLED__: Screenshot cancelled".to_owned(),
        ),
    ));
    assert!(state.drain_job_completions(None));
    assert!(!state.toast_only_mode);
    assert_eq!(state.phase, OverlayPhase::Summoned);

    // 4. Clicking Undo on a toast returns to the ring (not dismissed).
    state.toast_only_mode = true;
    state.arm_toast("Compressed".to_owned(), None, 0, Some(&mut tx));
    state.handle_toast_action(ToastAction::Undo(0), Some(&mut tx));
    assert!(!state.toast_only_mode);
    assert_eq!(state.phase, OverlayPhase::Summoned);
}

#[test]
fn audio_transcribe_sub_ring_and_starter_dictate_routing() {
    let sub = build_sub_ring_for_tool(
        4,
        ToolId::AudioTranscribe,
        "Transcribe",
        &[PathBuf::from("/tmp/meeting.mp3")],
    )
    .expect("AudioTranscribe should open a nested sub-ring");
    assert_eq!(sub.slices.len(), 3);
    assert_eq!(sub.slices[0].label, "Copy");
    assert_eq!(sub.slices[1].label, ".txt");
    assert_eq!(sub.slices[2].label, ".srt");
    assert_eq!(
        sub.options[0].params,
        ToolParams::Transcribe {
            mode: TranscribeOutputMode::CopyText
        }
    );
    assert_eq!(
        sub.options[1].params,
        ToolParams::Transcribe {
            mode: TranscribeOutputMode::TxtFile
        }
    );
    assert_eq!(
        sub.options[2].params,
        ToolParams::Transcribe {
            mode: TranscribeOutputMode::SrtFile
        }
    );

    // Triggering StarterDictate without TinyASR Speech installed surfaces an actionable error toast.
    let mut state = AppState::default();
    let empty_packs_dir =
        std::env::temp_dir().join(format!("runering-empty-packs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&empty_packs_dir);
    state.ai_pack_registry = AiPackRegistry::new(&empty_packs_dir);
    state.summon_with(
        SummonRequest {
            paths: vec![],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Starter);
    let dictate_idx = state
        .active_slices()
        .iter()
        .position(|s| s.kind == SliceKind::BuiltIn(ToolId::StarterDictate))
        .expect("Starter Ring should include Dictate");
    state.trigger_slice(dictate_idx, None);
    assert!(state.dictation.is_none());
    assert!(state.toast_only_mode);
    assert!(
        state.toast_message.contains("TinyASR Speech"),
        "unexpected toast: {}",
        state.toast_message
    );
}

#[test]
fn mini_studios_open_dead_center_with_exact_sizes_and_escape_returns_to_ring() {
    let dir = tempfile::tempdir().unwrap();
    let img_path = dir.path().join("sample.png");
    let vid_path = dir.path().join("clip.mp4");
    let aud_path = dir.path().join("voice.mp3");
    std::fs::write(&img_path, b"stub").unwrap();
    std::fs::write(&vid_path, b"stub").unwrap();
    std::fs::write(&aud_path, b"stub").unwrap();

    let mut state = AppState::default();
    // Even if the ring is anchored at BottomRight, studios must open dead-center.
    state.config.position = ScreenPosition::BottomRight;

    // 1. Images Ring -> Crop opens ImageCrop studio (640x480) centered.
    state.summon_with(
        SummonRequest {
            paths: vec![img_path],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Images);
    let crop_idx = state
        .active_slices()
        .iter()
        .position(|s| s.kind == SliceKind::BuiltIn(ToolId::ImageCrop))
        .expect("Images Ring should include Crop");
    state.trigger_slice(crop_idx, None);
    assert_eq!(state.active_panel, ActivePanel::Studio);
    assert!(matches!(state.studio, Some(StudioState::ImageCrop(_))));
    assert_eq!(state.desired_overlay_size(), (640.0, 480.0));
    assert_eq!(
        state.desired_overlay_placement(),
        overlay_placement_for(ScreenPosition::Center, (640.0, 480.0), None)
    );

    // Escape cancels smoothly back to the ring.
    state.navigate_back_or_dismiss(None);
    assert_eq!(state.active_panel, ActivePanel::None);
    assert!(state.studio.is_none());

    // 2. Video Ring -> Trim opens VideoTrim studio (640x480) centered.
    state.summon_with(
        SummonRequest {
            paths: vec![vid_path],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Video);
    let vtrim_idx = state
        .active_slices()
        .iter()
        .position(|s| s.kind == SliceKind::BuiltIn(ToolId::VideoTrim))
        .expect("Video Ring should include Trim");
    state.trigger_slice(vtrim_idx, None);
    assert_eq!(state.active_panel, ActivePanel::Studio);
    assert!(matches!(state.studio, Some(StudioState::VideoTrim(_))));
    assert_eq!(state.desired_overlay_size(), (640.0, 480.0));
    assert_eq!(
        state.desired_overlay_placement(),
        overlay_placement_for(ScreenPosition::Center, (640.0, 480.0), None)
    );

    state.navigate_back_or_dismiss(None);
    assert_eq!(state.active_panel, ActivePanel::None);

    // 3. Audio Ring -> Trim opens AudioTrim studio (560x260) centered.
    state.summon_with(
        SummonRequest {
            paths: vec![aud_path],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Audio);
    let atrim_idx = state
        .active_slices()
        .iter()
        .position(|s| s.kind == SliceKind::BuiltIn(ToolId::AudioTrim))
        .expect("Audio Ring should include Trim");
    state.trigger_slice(atrim_idx, None);
    assert_eq!(state.active_panel, ActivePanel::Studio);
    assert!(matches!(state.studio, Some(StudioState::AudioTrim(_))));
    assert_eq!(state.desired_overlay_size(), (560.0, 260.0));
    assert_eq!(
        state.desired_overlay_placement(),
        overlay_placement_for(ScreenPosition::Center, (560.0, 260.0), None)
    );

    state.navigate_back_or_dismiss(None);
    assert_eq!(state.active_panel, ActivePanel::None);

    // 4. PDF Ring -> Redact opens PdfRedact studio (680x540) centered.
    let pdf_path = PathBuf::from("/tmp/sample.pdf");
    state.summon_with(
        SummonRequest {
            paths: vec![pdf_path],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Pdf);
    let redact_idx = state
        .active_slices()
        .iter()
        .position(|s| s.kind == SliceKind::BuiltIn(ToolId::PdfRedact))
        .expect("PDF Ring should include Redact");
    state.trigger_slice(redact_idx, None);
    assert_eq!(state.active_panel, ActivePanel::Studio);
    assert!(matches!(state.studio, Some(StudioState::PdfRedact(_))));
    assert_eq!(state.desired_overlay_size(), (740.0, 600.0));
    assert_eq!(
        state.desired_overlay_placement(),
        overlay_placement_for(ScreenPosition::Center, (740.0, 600.0), None)
    );
    state.display_logical_height = Some(675.0);
    assert_eq!(state.desired_overlay_size(), (740.0, 627.0));
    assert_eq!(
        state.desired_overlay_placement(),
        overlay_placement_for(ScreenPosition::Center, (740.0, 627.0), Some(675.0))
    );
}

#[test]
fn bare_executable_launch_without_args_opens_interactively_on_all_platforms() {
    let s = |vals: &[&str]| vals.iter().map(|v| (*v).to_owned()).collect::<Vec<_>>();

    // Windows double-click (no arguments): must launch interactively and open the ring.
    assert_eq!(
        parse_launch_mode(&s(&[
            r"C:\Users\Alex\AppData\Local\Programs\RuneRing\runering-app.exe"
        ])),
        LaunchMode::Interactive { paths: vec![] }
    );
    // Linux AppImage / desktop launch (no arguments): must launch interactively.
    assert_eq!(
        parse_launch_mode(&s(&["/usr/bin/runering-app"])),
        LaunchMode::Interactive { paths: vec![] }
    );
    // macOS .app launch (no arguments): must launch interactively.
    assert_eq!(
        parse_launch_mode(&s(&[
            "/Applications/RuneRing.app/Contents/MacOS/runering-app"
        ])),
        LaunchMode::Interactive { paths: vec![] }
    );
    assert_eq!(
        parse_launch_mode(&s(&["runering-app", "--version"])),
        LaunchMode::PrintVersion
    );
    assert_eq!(
        parse_launch_mode(&s(&["runering-app", "-V"])),
        LaunchMode::PrintVersion
    );
    assert_eq!(
        parse_launch_mode(&s(&["runering-app", "--help"])),
        LaunchMode::PrintHelp
    );
    assert_eq!(
        parse_launch_mode(&s(&["runering-app", "-h"])),
        LaunchMode::PrintHelp
    );
}

#[test]
fn global_shortcut_summon_and_interactive_color_picker_clipboard_flow() {
    let mut state = AppState {
        phase: OverlayPhase::Hidden,
        ..Default::default()
    };
    let mut tx = Tx::default();

    // Global shortcut summons the ring cleanly from Hidden.
    crate::app::events::on_global_summon(&mut state, &mut tx);
    assert_eq!(state.phase, OverlayPhase::Summoned);
    assert_eq!(state.category, RingCategory::Starter);

    // Triggering Color Picker completes -> copies #38BDF8 via clipboard_copy_inbox + shows toast.
    state.active_jobs.push(ActiveJob {
        id: 101,
        label: "Color Picker".to_owned(),
        started_at: 1.0,
        interactive: true,
        is_undo: false,
    });
    state.phase = OverlayPhase::Hidden;
    state
        .clipboard_copy_inbox
        .lock()
        .unwrap()
        .push("#38BDF8".to_owned());
    state.job_inbox.lock().unwrap().push((
        101,
        runering_workers::JobStatus::Completed {
            summary: "Copied #38BDF8".to_owned(),
            primary_output: None,
            undo_id: None,
        },
    ));
    assert!(state.drain_job_completions(Some(&mut tx)));
    assert!(state.toast_only_mode);
    assert_eq!(state.toast_message, "Copied #38BDF8");
    assert!(state.has_visible_toast());

    // Screenshot completion with primary_output enables Reveal action on the toast pill.
    let dir = tempfile::tempdir().unwrap();
    let shot = dir.path().join("runering-capture.png");
    std::fs::write(&shot, b"png").unwrap();
    state.active_jobs.push(ActiveJob {
        id: 102,
        label: "Screenshot".to_owned(),
        started_at: 2.0,
        interactive: true,
        is_undo: false,
    });
    state.phase = OverlayPhase::Hidden;
    state.job_inbox.lock().unwrap().push((
        102,
        runering_workers::JobStatus::Completed {
            summary: "Saved runering-capture.png".to_owned(),
            primary_output: Some(shot.clone()),
            undo_id: None,
        },
    ));
    assert!(state.drain_job_completions(Some(&mut tx)));
    assert!(state.toast_only_mode);
    assert_eq!(state.last_output, Some(shot));
    assert!(state.active_toast.as_ref().is_some_and(|t| t.has_output));
}

#[test]
fn end_to_end_image_convert_and_crop_studio_through_app_state_with_undo() {
    // Minimal valid 4x4 RGBA PNG created cleanly via the image worker.
    let dir = tempfile::tempdir().unwrap();
    let img_path = dir.path().join("source.png");
    let png_bytes: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8,
        0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    std::fs::write(&img_path, png_bytes).unwrap();

    let mut state = AppState {
        undo_store: Arc::new(UndoStore::open_in_memory().expect("in-memory undo")),
        ..AppState::default()
    };
    state.summon_with(
        SummonRequest {
            paths: vec![img_path.clone()],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Images);

    // 1. Trigger Convert sub-ring and execute first format option (WebP/JPG).
    let convert_idx = state
        .active_slices()
        .iter()
        .position(|s| s.kind == SliceKind::BuiltIn(ToolId::ImageConvert))
        .expect("ImageConvert slice");
    state.trigger_slice(convert_idx, None);
    assert!(state.active_sub_ring.is_some());
    state.trigger_slice(0, None);
    for _ in 0..100 {
        if state.drain_job_completions(None) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let converted = state.last_output.clone().expect("converted output");
    assert!(converted.is_file(), "converted image should exist on disk");
    let undo_id = state.active_toast.as_ref().expect("toast").undo_id;
    assert!(undo_id > 0);

    // 2. Undo deletes the converted output while preserving source.png.
    state.handle_toast_action(ToastAction::Undo(undo_id), None);
    for _ in 0..100 {
        if state.drain_job_completions(None) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!converted.exists(), "undo must remove converted output");
    assert!(img_path.exists(), "original image must stay untouched");
}

#[test]
fn pin_available_from_images_pdf_video_audio_and_decodes_real_thumbnails() {
    const ONE_BY_ONE_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8,
        0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let dir = tempfile::tempdir().expect("tempdir");
    let img_a = dir.path().join("photo_a.png");
    let img_b = dir.path().join("photo_b.png");
    let pdf = dir.path().join("deck.pdf");
    let vid = dir.path().join("demo.mp4");
    let aud = dir.path().join("voice.mp3");
    std::fs::write(&img_a, ONE_BY_ONE_PNG).unwrap();
    std::fs::write(&img_b, ONE_BY_ONE_PNG).unwrap();
    std::fs::write(&pdf, b"%PDF-1.4").unwrap();
    std::fs::write(&vid, b"mp4").unwrap();
    std::fs::write(&aud, b"mp3").unwrap();

    let mut state = AppState::default();

    // 1. Dragging multiple images -> Images ring -> Pin action pins both & decodes real thumbnails.
    state.summon_with(
        SummonRequest {
            paths: vec![img_a.clone(), img_b.clone()],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Images);
    let img_pin_idx = state
        .active_slices()
        .iter()
        .position(|s| s.kind == SliceKind::BuiltIn(ToolId::FilePinToShelf))
        .expect("Images ring must include Pin");
    state.trigger_slice(img_pin_idx, None);
    assert_eq!(state.shelf.pinned_files, vec![img_a.clone(), img_b.clone()]);

    for _ in 0..100 {
        state.drain_shelf_thumbnails();
        if state.shelf.thumbnails.len() == 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        state.shelf.thumbnails.contains_key(&img_a) && state.shelf.thumbnails.contains_key(&img_b),
        "real PNG thumbnails should decode asynchronously off the UI thread"
    );

    // 2. Dragging a PDF -> PDF ring -> Pin appends PDF alongside the pinned images.
    state.summon_with(
        SummonRequest {
            paths: vec![pdf.clone()],
            cursor: None,
        },
        None,
    );
    assert_eq!(state.category, RingCategory::Pdf);
    let pdf_pin_idx = state
        .active_slices()
        .iter()
        .position(|s| s.kind == SliceKind::BuiltIn(ToolId::FilePinToShelf))
        .expect("PDF ring must include Pin");
    state.trigger_slice(pdf_pin_idx, None);
    assert_eq!(
        state.shelf.pinned_files,
        vec![img_a.clone(), img_b.clone(), pdf.clone()]
    );

    // 3. Video & Audio rings also expose Pin.
    for (path, expected_cat) in [(vid, RingCategory::Video), (aud, RingCategory::Audio)] {
        state.summon_with(
            SummonRequest {
                paths: vec![path],
                cursor: None,
            },
            None,
        );
        assert_eq!(state.category, expected_cat);
        assert!(
            state
                .active_slices()
                .iter()
                .any(|s| s.kind == SliceKind::BuiltIn(ToolId::FilePinToShelf)),
            "{expected_cat:?} ring must include Pin"
        );
    }
}

#[test]
fn floating_pin_box_hover_expands_multi_selects_drags_batch_and_single_and_collapses() {
    use crate::features::files::shelf::{
        pin_dock_poll, pin_dock_view, PinDockState, PIN_BOX_COLLAPSED_SIZE,
        PIN_BOX_COLLAPSE_DELAY_SECS,
    };

    let workers = Arc::new(runering_workers::WorkerPool::default_pool());
    let mut dock = PinDockState::new(runering_core::LookConfig::default(), workers);

    let a = PathBuf::from("/tmp/pin-a.png");
    let b = PathBuf::from("/tmp/pin-b.jpg");
    let c = PathBuf::from("/tmp/pin-c.pdf");
    let d = PathBuf::from("/tmp/pin-d.zip");

    dock.pin_and_show(&[a.clone(), b.clone(), c.clone()]);
    assert!(dock.visible);
    assert!(!dock.shelf.expanded, "starts collapsed as a compact box");
    assert_eq!(dock.shelf.desired_dock_size(), PIN_BOX_COLLAPSED_SIZE);

    let mut rt = Runtime::new(
        dock,
        pin_dock_view,
        (420.0, 480.0),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.frame(0.0);

    // 1. Collapsed box renders count badge & collage; hovering expands it immediately.
    assert!(rt.find("pin-dock-box").is_some());
    assert!(rt.find("pin-dock-count-badge").is_some());

    let (bx, by) = rt.find("pin-dock-box").expect("pin-dock-box");
    rt.pointer_move(bx, by);
    rt.frame(1.0 / 60.0);
    assert!(rt.state.shelf.expanded, "hovering Pin Box should expand it");
    assert!(rt.find("pin-dock-drag-batch").is_some());
    assert!(rt.find("pin-dock-select-all").is_some());
    assert!(rt.find("pin-dock-chip-0").is_some());
    assert!(rt.find("pin-dock-chip-2").is_some());

    // 2. Dropping another file directly onto the Pin Box appends without duplicates.
    let root = rt.find("pin-dock-root").expect("pin-dock-root");
    rt.drop_files(vec![b.clone(), d.clone()], Some(root));
    rt.frame(2.0 / 60.0);
    assert_eq!(
        rt.state.shelf.pinned_files,
        vec![a.clone(), b.clone(), c.clone(), d.clone()]
    );

    // 3. With zero explicit selections, batch drag includes ALL 4 pinned files.
    assert_eq!(rt.state.shelf.selected_count(), 0);
    assert_eq!(
        rt.state.shelf.batch_drag_paths(),
        vec![a.clone(), b.clone(), c.clone(), d.clone()]
    );

    // 4. Selecting specific items narrows batch drag to only those selected files.
    let (s0x, s0y) = rt.find("pin-dock-select-0").expect("pin-dock-select-0");
    rt.pointer_down(s0x, s0y);
    rt.pointer_up(s0x, s0y);
    rt.frame(3.0 / 60.0);
    let (s2x, s2y) = rt.find("pin-dock-select-2").expect("pin-dock-select-2");
    rt.pointer_down(s2x, s2y);
    rt.pointer_up(s2x, s2y);
    rt.frame(4.0 / 60.0);
    assert_eq!(rt.state.shelf.selected_count(), 2);
    assert_eq!(
        rt.state.shelf.batch_drag_paths(),
        vec![a.clone(), c.clone()]
    );

    // 5. Clicking Select All selects all 4 files; dragging batch bar initiates multi-file drag-out.
    let (sax, say) = rt.find("pin-dock-select-all").expect("pin-dock-select-all");
    rt.pointer_down(sax, say);
    rt.pointer_up(sax, say);
    rt.frame(5.0 / 60.0);
    assert!(rt.state.shelf.all_selected());
    assert_eq!(rt.state.shelf.batch_drag_paths().len(), 4);

    let (dx, dy) = rt.find("pin-dock-drag-batch").expect("pin-dock-drag-batch");
    rt.pointer_move(dx, dy);
    rt.pointer_down(dx, dy);
    rt.pointer_move(dx + 28.0, dy);
    assert!(
        rt.events
            .iter()
            .any(|e| e.starts_with("drag-out ") && e.ends_with("pin-dock-drag-batch")),
        "expected batch drag-out event, got {:?}",
        rt.events
    );
    rt.frame(6.0 / 60.0);

    // 6. Dragging an individual chip drags just that 1 file separately.
    let (cx, cy) = rt.find("pin-dock-chip-1").expect("pin-dock-chip-1");
    rt.pointer_move(cx, cy);
    rt.pointer_down(cx, cy);
    rt.pointer_move(cx + 28.0, cy);
    assert!(
        rt.events
            .iter()
            .any(|e| e.starts_with("drag-out ") && e.ends_with("pin-dock-chip-1")),
        "expected individual chip drag-out event, got {:?}",
        rt.events
    );
    rt.frame(7.0 / 60.0);

    // 7. Copied outcome keeps files pinned; Moved outcome auto-unpins only the moved subset.
    rt.state.shelf.clear_selection();
    rt.state.shelf.toggle_select(0); // a
    rt.state.shelf.toggle_select(2); // c
    rt.state.shelf.start_batch_drag();
    rt.state.shelf.finish_drag(rune::DragOutcome::Copied);
    assert_eq!(rt.state.shelf.pinned_files.len(), 4);

    rt.state.shelf.start_batch_drag();
    rt.state.shelf.finish_drag(rune::DragOutcome::Moved);
    assert_eq!(rt.state.shelf.pinned_files, vec![b.clone(), d.clone()]);

    // 8. Leaving hover waits for the debounce delay before collapsing back into the compact box.
    let mut tx = Tx::default();
    rt.state.now = 10.0;
    rt.state.set_hovered(false, Some(&mut tx));
    assert!(
        rt.state.shelf.expanded,
        "should not collapse instantaneously"
    );
    pin_dock_poll(
        &mut rt.state,
        10.0 + PIN_BOX_COLLAPSE_DELAY_SECS * 0.5,
        &mut tx,
    );
    assert!(
        rt.state.shelf.expanded,
        "should stay open during debounce window"
    );
    pin_dock_poll(
        &mut rt.state,
        10.0 + PIN_BOX_COLLAPSE_DELAY_SECS + 0.05,
        &mut tx,
    );
    assert!(
        !rt.state.shelf.expanded,
        "should collapse back into compact box after hover-leave delay"
    );
    assert_eq!(rt.state.shelf.desired_dock_size(), PIN_BOX_COLLAPSED_SIZE);
}
