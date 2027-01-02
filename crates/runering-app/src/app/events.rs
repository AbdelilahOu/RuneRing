use std::path::PathBuf;

use rune::{el, ClipboardContent, Color, Cx, El, Key, KeyEvent, TextEdit, Tx};
use runering_bridge::{HyprlandCursorProvider, SummonRequest};
use runering_core::{normalize_shortcut, OverlayEvent, OverlayPhase, RingCategory, ToolId};

use crate::app::state::AppState;
use crate::features::clipboard::panel::render_clipboard_panel;
use crate::features::dictation::pill::{render_dictation_pill, DictationPillAction};
use crate::features::files::shelf::{render_file_shelf_panel, render_pin_dock_overlay};
use crate::features::files::tool_params::{render_tool_params_panel, ToolParamsAction};
use crate::features::settings::ai_packs::render_ai_packs_panel;
use crate::features::settings::slices::render_slice_editor_panel;
use crate::features::settings::{render_settings_panel, ShortcutCaptureState};
use crate::features::studios::{render_studio_panel, StudioAction, StudioState};
use crate::features::ActivePanel;
use crate::ring::{render_ring_style, render_standalone_toast, RadialRenderParams, ToastViewData};

pub(crate) fn held_mod_keycaps(mods: rune::Mods) -> Vec<String> {
    let mut caps = Vec::new();
    if mods.ctrl {
        caps.push(if cfg!(target_os = "macos") {
            "⌃".to_owned()
        } else {
            "Ctrl".to_owned()
        });
    }
    if mods.alt {
        caps.push(if cfg!(target_os = "macos") {
            "⌥".to_owned()
        } else {
            "Alt".to_owned()
        });
    }
    if mods.shift {
        caps.push(if cfg!(target_os = "macos") {
            "⇧".to_owned()
        } else {
            "Shift".to_owned()
        });
    }
    let has_super = if cfg!(target_os = "macos") {
        mods.logo || mods.cmd
    } else {
        mods.logo
    };
    if has_super {
        caps.push(if cfg!(target_os = "macos") {
            "⌘".to_owned()
        } else {
            "Super".to_owned()
        });
    }
    caps
}

pub(crate) fn recorded_shortcut_from_key_event(
    ev: &KeyEvent,
) -> Option<Result<String, &'static str>> {
    if matches!(ev.key, Key::Modifier { .. }) {
        return None;
    }

    let mut parts: Vec<String> = Vec::new();
    if ev.mods.ctrl {
        parts.push("ctrl".to_owned());
    }
    if ev.mods.alt {
        parts.push("alt".to_owned());
    }
    if ev.mods.shift {
        parts.push("shift".to_owned());
    }
    let has_super = if cfg!(target_os = "macos") {
        ev.mods.logo || ev.mods.cmd
    } else {
        ev.mods.logo
    };
    if has_super {
        parts.push("super".to_owned());
    }

    if parts.is_empty() {
        return Some(Err("Include a modifier (Super, Ctrl, Alt, or Shift)"));
    }

    let key_token = match &ev.key {
        Key::Text(s) => {
            if s == " " {
                Some("space".to_owned())
            } else {
                let mut chars = s.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if !c.is_control() => Some(c.to_ascii_lowercase().to_string()),
                    _ => None,
                }
            }
        }
        Key::Command(c) => {
            if *c == ' ' {
                Some("space".to_owned())
            } else if !c.is_control() {
                Some(c.to_ascii_lowercase().to_string())
            } else {
                None
            }
        }
        Key::Enter => Some("return".to_owned()),
        Key::Tab => Some("tab".to_owned()),
        Key::Backspace => Some("backspace".to_owned()),
        Key::Delete => Some("delete".to_owned()),
        Key::PrintScreen => Some("print".to_owned()),
        Key::Up => Some("up".to_owned()),
        Key::Down => Some("down".to_owned()),
        Key::Left => Some("left".to_owned()),
        Key::Right => Some("right".to_owned()),
        Key::Function(n) => Some(format!("f{n}")),
        _ => None,
    };

    let Some(key_token) = key_token else {
        return Some(Err("Unsupported key for shortcut"));
    };
    parts.push(key_token);
    let raw = parts.join("+");
    match normalize_shortcut(&raw) {
        Some(norm) => Some(Ok(norm)),
        None => Some(Err("Unsupported shortcut combination")),
    }
}

pub(crate) fn on_key(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // Live Dictation intercepts Escape (cancel) and Enter/Space (finish & transcribe).
    if s.dictation.is_some() {
        match &ev.key {
            Key::Escape => {
                s.cancel_dictation(Some(tx));
                return true;
            }
            Key::Enter => {
                s.finish_dictation(Some(tx));
                return true;
            }
            Key::Text(ch) if ch == " " => {
                s.finish_dictation(Some(tx));
                return true;
            }
            _ => return true,
        }
    }

    // Hex-style live shortcut recording intercepts every key while listening in Settings.
    if s.active_panel == ActivePanel::Settings
        && matches!(s.shortcut_capture, ShortcutCaptureState::Listening { .. })
    {
        if ev.key == Key::Escape {
            s.shortcut_capture = ShortcutCaptureState::Idle;
            return true;
        }
        if let Key::Modifier { pressed, .. } = ev.key {
            let held_mods = held_mod_keycaps(ev.mods);
            let hint = if !pressed && held_mods.is_empty() {
                Some("Include a key with modifiers".to_owned())
            } else {
                None
            };
            s.shortcut_capture = ShortcutCaptureState::Listening { held_mods, hint };
            return true;
        }
        if let Some(res) = recorded_shortcut_from_key_event(ev) {
            match res {
                Ok(normalized) => s.start_apply_recorded_shortcut(normalized),
                Err(msg) => {
                    s.shortcut_capture = ShortcutCaptureState::Listening {
                        held_mods: held_mod_keycaps(ev.mods),
                        hint: Some(msg.to_owned()),
                    };
                }
            }
        }
        return true;
    }

    match &ev.key {
        Key::Escape => {
            s.navigate_back_or_dismiss(Some(tx));
            true
        }
        Key::Backspace
            if s.active_panel == ActivePanel::None
                && (s.active_sub_ring.is_some() || s.category != RingCategory::Starter) =>
        {
            s.navigate_back_or_dismiss(Some(tx));
            true
        }
        Key::Enter if s.active_panel == ActivePanel::Studio => {
            if s.studio.as_ref().is_some_and(StudioState::can_save) {
                s.handle_studio_action(StudioAction::Save, Some(tx));
                return true;
            }
            false
        }
        Key::Left
            if s.active_panel == ActivePanel::Studio
                && matches!(s.studio, Some(StudioState::PdfRedact(_))) =>
        {
            s.handle_studio_action(StudioAction::PdfPrevPage, Some(tx));
            true
        }
        Key::Right
            if s.active_panel == ActivePanel::Studio
                && matches!(s.studio, Some(StudioState::PdfRedact(_))) =>
        {
            s.handle_studio_action(StudioAction::PdfNextPage, Some(tx));
            true
        }
        Key::Command('z' | 'Z')
            if s.active_panel == ActivePanel::Studio
                && matches!(s.studio, Some(StudioState::PdfRedact(_))) =>
        {
            s.handle_studio_action(StudioAction::PdfUndo, Some(tx));
            true
        }
        Key::Text(ch)
            if ev.mods.ctrl
                && ch.eq_ignore_ascii_case("z")
                && s.active_panel == ActivePanel::Studio
                && matches!(s.studio, Some(StudioState::PdfRedact(_))) =>
        {
            s.handle_studio_action(StudioAction::PdfUndo, Some(tx));
            true
        }
        Key::Enter if s.active_panel == ActivePanel::ToolParams => {
            let is_rename = s
                .tool_params
                .as_ref()
                .is_some_and(|tp| tp.tool == ToolId::FileRename);
            if !is_rename {
                s.handle_tool_params_action(ToolParamsAction::Run, Some(tx));
                return true;
            }
            false
        }
        Key::Text(ch) => {
            let typing_text_input = matches!(
                s.active_panel,
                ActivePanel::SliceEditor | ActivePanel::Settings | ActivePanel::Studio
            ) || (s.active_panel == ActivePanel::ToolParams
                && s.tool_params
                    .as_ref()
                    .is_some_and(|tp| tp.tool == ToolId::FileRename));
            if typing_text_input {
                return false;
            }
            match ch.as_str() {
                "s" | "S" => {
                    s.cycle_style();
                    true
                }
                "m" | "M" => {
                    s.cycle_material();
                    true
                }
                " " => {
                    s.transition(OverlayEvent::Summon, Some(tx));
                    true
                }
                d if d.len() == 1 => {
                    if let Some(digit) = d.chars().next().and_then(|c| c.to_digit(10)) {
                        let idx = digit.saturating_sub(1) as usize;
                        if digit >= 1 && idx < s.active_slices().len() {
                            s.trigger_slice(idx, Some(tx));
                            return true;
                        }
                    }
                    false
                }
                _ => false,
            }
        }
        _ => false,
    }
}

pub(crate) fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    s.now = now;
    let mut changed = !s.bloom.is_settled(now) || !s.bulge.is_settled(now);
    if let Some(show_at) = s.pending_reshow_at {
        if now >= show_at {
            s.pending_reshow_at = None;
            if s.phase != OverlayPhase::Hidden {
                if let Ok(guard) = s.handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.show();
                        ring.request_keys();
                    }
                }
            }
            changed = true;
        } else {
            tx.wake_at(show_at);
        }
    }
    if s.drain_job_completions(Some(tx)) {
        changed = true;
    }
    if s.drain_estimate_results() {
        changed = true;
    }
    if s.drain_update_results() {
        changed = true;
    }
    if s.drain_ai_pack_results() {
        changed = true;
    }
    if s.drain_shortcut_results() {
        changed = true;
    }
    if s.drain_studio_results() {
        changed = true;
    }
    if s.drain_shelf_thumbnails() {
        changed = true;
    }
    if s.shelf.poll_collapse(now) {
        s.sync_overlay_size();
        changed = true;
    }
    if let Some((transcribing, finished)) = s
        .dictation
        .as_ref()
        .map(|d| (d.transcribing, d.recorder.is_finished()))
    {
        if !transcribing && finished {
            s.finish_dictation(Some(tx));
            changed = true;
        } else {
            // Smooth 60 fps ticks for silky sub-pixel waveform gliding & calm recording pulse.
            tx.wake_at(now + 0.016);
            changed = true;
        }
    }
    if s.clipboard_watch_enabled && !s.headless && now >= s.next_clipboard_poll {
        s.next_clipboard_poll = now + 2.0;
        tx.wake_at(s.next_clipboard_poll);
        tx.read_clipboard(|state: &mut AppState, content: &ClipboardContent, _tx| {
            state.ingest_os_clipboard_background(content);
        });
    }
    if matches!(s.phase, OverlayPhase::Executing(_)) || s.active_jobs.iter().any(|j| !j.interactive)
    {
        changed = true;
    }
    if let Some((attempt, due)) = s.toast_attempt {
        if now >= due && s.seq.current() == attempt && s.has_visible_toast() {
            s.toast_attempt = None;
            s.active_toast = None;
            if s.toast_only_mode {
                // Letting the completion toast expire dismisses the overlay completely.
                s.dismiss(Some(tx));
            } else if matches!(s.phase, OverlayPhase::ToastFeedback(_)) {
                s.transition(OverlayEvent::Summon, Some(tx));
            } else {
                s.sync_overlay_size();
            }
            changed = true;
        }
    }
    changed
}

pub(crate) fn on_global_summon(s: &mut AppState, tx: &mut Tx) {
    let ring = s
        .handles
        .lock()
        .ok()
        .and_then(|g| g.ring.clone())
        .or_else(crate::app::state::live_overlay_handle);

    if let Some(ring) = ring {
        if s.cursor_ipc_enabled {
            let ring_for_cursor = ring.clone();
            HyprlandCursorProvider::new().query_cursor_async(move |cursor| {
                ring_for_cursor.update(move |state, tx| {
                    state.summon_with(
                        SummonRequest {
                            paths: Vec::new(),
                            cursor,
                        },
                        Some(tx),
                    );
                });
            });
        }
        ring.update(|state, tx| {
            let cursor = state.last_cursor;
            state.summon_with(
                SummonRequest {
                    paths: Vec::new(),
                    cursor,
                },
                Some(tx),
            );
        });
        ring.show();
        ring.request_keys();
        return;
    }

    // Fallback for direct unit-test invocation without a live OverlayHandle.
    s.summon_with(
        SummonRequest {
            paths: s.files.clone(),
            cursor: s.last_cursor,
        },
        Some(tx),
    );
}

fn tool_params_input_hint(files: &[PathBuf]) -> String {
    match files.len() {
        0 => "No file selected".to_owned(),
        1 => files[0]
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| files[0].display().to_string()),
        n => format!("{n} files selected"),
    }
}

fn get_rename_edit_mut(state: &mut AppState) -> &mut TextEdit {
    state
        .tool_params
        .as_mut()
        .map(|tp| &mut tp.rename_edit)
        .expect("rename_edit requested while ToolParams inactive")
}

fn get_slice_label_edit_mut(state: &mut AppState) -> &mut TextEdit {
    &mut state.slice_editor.label_edit
}

fn get_slice_cmd_edit_mut(state: &mut AppState) -> &mut TextEdit {
    &mut state.slice_editor.cmd_edit
}

pub(crate) fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    match s.active_panel {
        ActivePanel::Clipboard => {
            let panel = render_clipboard_panel(
                &s.clipboard,
                s.clipboard_watch_enabled,
                s.look,
                |state: &mut AppState, act, tx| {
                    state.handle_clipboard_action(act, Some(tx));
                },
            );
            return el()
                .key("runering-root")
                .w_full()
                .h_full()
                .center()
                .fill(Color::TRANSPARENT)
                .child(panel);
        }
        ActivePanel::Settings => {
            let panel = render_settings_panel(
                s.settings_tab,
                s.look,
                s.config.position,
                s.hovered_position,
                env!("CARGO_PKG_VERSION"),
                &s.config.summon_shortcut,
                &s.shortcut_capture,
                s.config.auto_check_updates,
                &s.update_state,
                &s.config,
                &s.slice_editor,
                &s.ai_pack_statuses,
                get_slice_label_edit_mut,
                get_slice_cmd_edit_mut,
                |state: &mut AppState, act, tx| {
                    state.handle_settings_action(act, Some(tx));
                },
                |state: &mut AppState, act| {
                    state.handle_slice_editor_action(act);
                },
                |state: &mut AppState, act| {
                    state.handle_ai_packs_action(act);
                },
            );
            return el()
                .key("runering-root")
                .w_full()
                .h_full()
                .center()
                .fill(Color::TRANSPARENT)
                .child(panel);
        }
        ActivePanel::SliceEditor => {
            let panel = render_slice_editor_panel(
                &s.config,
                &s.slice_editor,
                s.look,
                get_slice_label_edit_mut,
                get_slice_cmd_edit_mut,
                |state: &mut AppState, act| {
                    state.handle_slice_editor_action(act);
                },
            );
            return el()
                .key("runering-root")
                .w_full()
                .h_full()
                .center()
                .fill(Color::TRANSPARENT)
                .child(panel);
        }
        ActivePanel::Shelf => {
            let panel = render_file_shelf_panel(
                &s.shelf,
                s.look,
                |state: &AppState| &state.shelf,
                |state: &mut AppState| &mut state.shelf,
                |state: &mut AppState, act| {
                    state.handle_shelf_action(act);
                },
                |state: &mut AppState, files, tx| {
                    state.pin_files_to_shelf(files, Some(tx));
                },
            );
            return el()
                .key("runering-root")
                .w_full()
                .h_full()
                .center()
                .fill(Color::TRANSPARENT)
                .child(panel);
        }
        ActivePanel::PinBox => {
            let panel = render_pin_dock_overlay(
                &s.shelf,
                s.look,
                |state: &AppState| &state.shelf,
                |state: &mut AppState| &mut state.shelf,
                |state: &mut AppState, act| {
                    state.handle_shelf_action(act);
                },
                |state: &mut AppState, over, tx| {
                    let prev_expanded = state.shelf.expanded;
                    if let Some(due) = state.shelf.set_hovered(over, state.now) {
                        tx.wake_at(due);
                    }
                    if state.shelf.expanded != prev_expanded {
                        state.sync_overlay_size();
                    }
                },
                |state: &mut AppState, files, tx| {
                    state.pin_files_to_shelf(files, Some(tx));
                },
                |state: &mut AppState, outcome, _tx| {
                    state.shelf.finish_drag(outcome);
                    state.sync_overlay_size();
                },
            );
            return el()
                .key("runering-root")
                .w_full()
                .h_full()
                .center()
                .fill(Color::TRANSPARENT)
                .child(panel);
        }
        ActivePanel::ToolParams => {
            if let Some(tp) = &s.tool_params {
                let hint = tool_params_input_hint(&s.files);
                let panel = render_tool_params_panel(
                    tp,
                    &hint,
                    s.look,
                    get_rename_edit_mut,
                    |state: &mut AppState, act, tx| {
                        state.handle_tool_params_action(act, Some(tx));
                    },
                );
                return el()
                    .key("runering-root")
                    .w_full()
                    .h_full()
                    .center()
                    .fill(Color::TRANSPARENT)
                    .child(panel);
            }
        }
        ActivePanel::AiPacks => {
            let panel =
                render_ai_packs_panel(&s.ai_pack_statuses, s.look, |state: &mut AppState, act| {
                    state.handle_ai_packs_action(act);
                });
            return el()
                .key("runering-root")
                .w_full()
                .h_full()
                .center()
                .fill(Color::TRANSPARENT)
                .child(panel);
        }
        ActivePanel::Studio => {
            if let Some(st) = &s.studio {
                let panel = render_studio_panel(
                    st,
                    s.display_logical_height,
                    s.look,
                    |state: &mut AppState, act, tx| {
                        state.handle_studio_action(act, Some(tx));
                    },
                    |state: &mut AppState, drag, _tx| {
                        state.handle_studio_crop_drag(drag);
                    },
                    |state: &mut AppState, drag, _tx| {
                        state.handle_studio_timeline_drag(drag);
                    },
                    |state: &mut AppState, drag, _tx| {
                        state.handle_studio_pdf_drag(drag);
                    },
                );
                return el()
                    .key("runering-root")
                    .w_full()
                    .h_full()
                    .center()
                    .fill(Color::TRANSPARENT)
                    .child(panel);
            }
        }
        ActivePanel::None => {}
    }

    if let Some(d) = &s.dictation {
        let elapsed = (s.now - d.started_at).max(0.0) as u64;
        let (levels, scroll_phase) = d.recorder.recent_levels_with_phase(32);
        let pill = render_dictation_pill(
            elapsed,
            s.now,
            &levels,
            scroll_phase,
            d.transcribing,
            s.look,
            |state: &mut AppState, action, tx| match action {
                DictationPillAction::Finish => state.finish_dictation(Some(tx)),
                DictationPillAction::Cancel => state.cancel_dictation(Some(tx)),
            },
        );
        return el()
            .key("runering-root")
            .w_full()
            .h_full()
            .center()
            .fill(Color::TRANSPARENT)
            .child(pill);
    }

    let bloom = s.current_bloom();
    let bulge = s.current_bulge();
    let toast = if let Some(t) = &s.active_toast {
        Some(ToastViewData {
            undo_id: t.undo_id,
            message: t.message.as_str(),
            has_output: t.has_output,
        })
    } else if let OverlayPhase::ToastFeedback(undo_id) = s.phase {
        Some(ToastViewData {
            undo_id,
            message: s.toast_message.as_str(),
            has_output: s.last_output.is_some(),
        })
    } else {
        None
    };
    if s.toast_only_mode {
        if let Some(t) = toast {
            let pill = render_standalone_toast(&t, s.look, |state: &mut AppState, action, tx| {
                state.handle_toast_action(action, Some(tx));
            });
            return el()
                .key("runering-root")
                .w_full()
                .h_full()
                .center()
                .fill(Color::TRANSPARENT)
                .child(pill);
        }
    }

    let busy_summary = s.busy_summary();
    let loading_angle = s.loading_angle();
    let sub_ring_title = s.active_sub_ring.as_ref().map(|sub| sub.title.as_str());
    let preview_caption = s.sub_ring_preview_caption();

    let wheel = render_ring_style(
        &RadialRenderParams {
            look: s.look,
            geometry: s.geometry(),
            center: s.center(),
            category: s.category,
            phase: s.phase,
            slices: s.active_slices(),
            hovered: s.hovered_slice,
            bloom,
            bulge,
            bulge_angle: s.bulge_angle,
            toast,
            busy_label: busy_summary.as_deref(),
            loading_angle,
            sub_ring_title,
            preview_caption: preview_caption.as_deref(),
        },
        |state: &mut AppState, action, tx| state.handle_toast_action(action, Some(tx)),
    );

    el().key("runering-root")
        .w_full()
        .h_full()
        .center()
        .hit()
        .fill(Color::TRANSPARENT)
        .on_pointer_move_local(|state: &mut AppState, p, tx| {
            let hit = state.geometry().hit_test_point(
                state.center(),
                p.window_x,
                p.window_y,
                state.active_slices().len(),
            );
            state.transition(OverlayEvent::PointerHit(hit), Some(tx));
        })
        .on_press(|state: &mut AppState, tx: &mut Tx| {
            if let Some(idx) = state.hovered_slice {
                state.trigger_slice(idx, Some(tx));
            } else {
                state.navigate_back_or_dismiss(Some(tx));
            }
        })
        .on_drop_hover(|state: &mut AppState, over, tx| {
            state.transition(OverlayEvent::DropHover(over), Some(tx));
        })
        .on_drop_files(|state: &mut AppState, files, tx| {
            state.handle_dropped_files(files, Some(tx));
        })
        .child(wheel)
}
