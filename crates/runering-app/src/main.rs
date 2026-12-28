#![forbid(unsafe_code)]

mod dispatch;
mod panels;
mod radial;
mod shelf;

use std::f32::consts::{FRAC_PI_2, FRAC_PI_8};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use panels::{
    ActivePanel, ClipboardPanelAction, SettingsPanelAction, render_clipboard_panel,
    render_settings_panel,
};
use shelf::{FileShelfState, ShelfPanelAction, render_file_shelf_panel};
use radial::look_renderer::RadialFxState;
use radial::{
    CANVAS_SIZE, RadialCompositor, RadialRenderParams, ToastAction, ToastViewData,
    render_ring_style,
};
use rune::machine::{Attempt, Effects, Seq};
use rune::{
    App, AppSpec, Color, Cx, DisplayTarget, DoublePress, El, Key, KeyEvent, KeyPolicy,
    OverlayHandle, OverlayInput, OverlayLevel, OverlayOptions, OverlaySpec, ShortcutModifier,
    Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, Tx, el,
};
use rune_motion::{Animated, Spring};
use runering_bridge::{
    CursorPos, HyprlandCursorProvider, ShellBridge, SummonIpc, SummonRequest, WaylandBridge,
};
use runering_core::{
    AccentColor, ClipboardHistory, ClipboardKind, LookConfig, OverlayEvent, OverlayPhase,
    RadialGeometry, RingCategory, RingMaterial, RingStyle, RingsConfig, SliceAction, SliceKind,
    ToolId, load_rings_config, route_files, step_overlay_phase,
};
use runering_workers::{JobId, JobStatus, UndoStore, WorkerPool};

#[derive(Default)]
struct OverlayHandles {
    ring: Option<OverlayHandle<AppState>>,
}

/// Side effects emitted by the `rune::machine` overlay transition step.
#[derive(Clone, Copy, Debug, PartialEq)]
enum MachineEffect {
    ShowOverlay,
    HideOverlay,
    AnimateBloom { from: f32, to: f32 },
    AnimateBulge { to: f32, angle: Option<f32> },
    ArmToastDismiss { attempt: Attempt, due: f64 },
}

struct AppState {
    phase: OverlayPhase,
    seq: Seq,
    toast_attempt: Option<(Attempt, f64)>,
    config: RingsConfig,
    config_warning: Option<String>,
    look: LookConfig,
    category: RingCategory,
    active_panel: ActivePanel,
    clipboard: ClipboardHistory,
    shelf: FileShelfState,
    files: Vec<PathBuf>,
    last_cursor: Option<CursorPos>,
    hovered_slice: Option<usize>,
    last_output: Option<PathBuf>,
    toast_message: String,
    now: f64,
    bloom: Animated<f32>,
    bulge: Animated<f32>,
    bulge_angle: Option<f32>,
    handles: Arc<Mutex<OverlayHandles>>,
    workers: Arc<WorkerPool>,
    undo_store: Arc<UndoStore>,
    job_inbox: Arc<Mutex<Vec<(JobId, JobStatus)>>>,
}

fn default_undo_db_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("runering").join("undo.sqlite");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("runering")
                .join("undo.sqlite");
        }
    }
    std::env::temp_dir().join("runering-undo.sqlite")
}

fn open_default_undo_store() -> Arc<UndoStore> {
    if is_headless_invocation(&std::env::args().collect::<Vec<_>>()) {
        return Arc::new(UndoStore::open_in_memory().expect("in-memory undo store"));
    }
    let path = default_undo_db_path();
    let store = UndoStore::open(&path)
        .unwrap_or_else(|_| UndoStore::open_in_memory().expect("fallback undo store"));
    Arc::new(store)
}

impl Default for AppState {
    fn default() -> Self {
        let (config, config_warning) = load_default_rings_config();
        let look = LookConfig {
            accent: AccentColor::Amber,
            ..config.look
        };
        let slices_len = config.slices_for(RingCategory::Images).len();
        Self {
            phase: OverlayPhase::HoveringSlice(1),
            seq: Seq::new(),
            toast_attempt: None,
            config,
            config_warning,
            look,
            category: RingCategory::Images,
            active_panel: ActivePanel::None,
            clipboard: sample_clipboard_history(),
            shelf: FileShelfState::default(),
            files: Vec::new(),
            last_cursor: None,
            hovered_slice: Some(1),
            last_output: None,
            toast_message: "Saved photo_compressed.jpg".to_owned(),
            now: 0.0,
            bloom: Animated::new(1.0),
            bulge: Animated::new(1.0),
            bulge_angle: RadialGeometry::sector_mid_angle(1, slices_len),
            handles: Arc::default(),
            workers: Arc::new(WorkerPool::default_pool()),
            undo_store: open_default_undo_store(),
            job_inbox: Arc::default(),
        }
    }
}

fn default_rings_config_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("runering").join("rings.toml");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home)
                .join(".config")
                .join("runering")
                .join("rings.toml");
        }
    }
    PathBuf::from("rings.toml")
}

fn load_default_rings_config() -> (RingsConfig, Option<String>) {
    let path = default_rings_config_path();
    if path.exists() {
        load_rings_config(&path)
    } else {
        (RingsConfig::builtin_defaults(), None)
    }
}

fn sample_clipboard_history() -> ClipboardHistory {
    let mut history = ClipboardHistory::new(50);
    let pinned_id = history.push(
        ClipboardKind::Link,
        "https://docs.runering.dev/phase-2".to_owned(),
        1_735_390_000,
    );
    history.toggle_pin(pinned_id);
    history.push(
        ClipboardKind::Text,
        "cargo test --offline --workspace".to_owned(),
        1_735_390_120,
    );
    history.push(
        ClipboardKind::ImagePath,
        "/home/abdelilah/Pictures/shot_01.png".to_owned(),
        1_735_390_240,
    );
    history.push(
        ClipboardKind::FilePath,
        "/home/abdelilah/Documents/design.pdf".to_owned(),
        1_735_390_360,
    );
    history
}

impl AppState {
    fn center(&self) -> [f32; 2] {
        [CANVAS_SIZE * 0.5, CANVAS_SIZE * 0.5]
    }

    fn geometry(&self) -> RadialGeometry {
        self.look.geometry()
    }

    fn active_slices(&self) -> &[SliceAction] {
        self.config.slices_for(self.category)
    }

    /// Drives the explicit `rune::machine` transition + side effects.
    fn transition(&mut self, event: OverlayEvent, tx: Option<&mut Tx>) {
        let prev = self.phase;
        step_overlay_phase(&mut self.phase, event);
        let next = self.phase;

        let mut effects = Effects::none();
        match (prev, next, event) {
            (_, OverlayPhase::Hidden, OverlayEvent::Dismiss) => {
                self.hovered_slice = None;
                self.toast_attempt = None;
                effects.push(MachineEffect::AnimateBloom { from: self.current_bloom(), to: 0.0 });
                effects.push(MachineEffect::HideOverlay);
            }
            (_, OverlayPhase::Summoned, OverlayEvent::Summon) => {
                self.hovered_slice = None;
                self.toast_attempt = None;
                effects.push(MachineEffect::ShowOverlay);
                effects.push(MachineEffect::AnimateBloom { from: 0.16, to: 1.0 });
                effects.push(MachineEffect::AnimateBulge { to: 0.0, angle: None });
            }
            (_, OverlayPhase::HoveringSlice(idx), _) => {
                self.hovered_slice = Some(idx);
                let angle = RadialGeometry::sector_mid_angle(idx, self.active_slices().len());
                effects.push(MachineEffect::AnimateBulge { to: 1.0, angle });
            }
            (OverlayPhase::HoveringSlice(_), OverlayPhase::Summoned, _) => {
                self.hovered_slice = None;
                effects.push(MachineEffect::AnimateBulge { to: 0.0, angle: None });
            }
            (_, OverlayPhase::ToastFeedback(_), OverlayEvent::FinishExecution { .. }) => {
                let attempt = self.seq.next();
                let due = self.now + 4.5;
                self.toast_attempt = Some((attempt, due));
                effects.push(MachineEffect::ArmToastDismiss { attempt, due });
            }
            _ => {}
        }

        self.apply_effects(effects, tx);
    }

    fn apply_effects(&mut self, effects: Effects<MachineEffect>, mut tx: Option<&mut Tx>) {
        for eff in effects {
            match eff {
                MachineEffect::ShowOverlay => {
                    if let Ok(guard) = self.handles.lock() {
                        if let Some(ring) = &guard.ring {
                            ring.show();
                            ring.request_keys();
                        }
                    }
                }
                MachineEffect::HideOverlay => {
                    if let Ok(guard) = self.handles.lock() {
                        if let Some(ring) = &guard.ring {
                            ring.hide();
                        }
                    }
                }
                MachineEffect::AnimateBloom { from, to } => {
                    self.bloom.set(from);
                    let spring = if to > from {
                        Spring::new(0.42, 0.24)
                    } else {
                        Spring::new(0.22, 0.0)
                    };
                    self.bloom.animate_to(to, spring, self.now);
                }
                MachineEffect::AnimateBulge { to, angle } => {
                    if let Some(a) = angle {
                        self.bulge_angle = Some(a);
                    }
                    let spring = if to > 0.5 {
                        Spring::new(0.28, 0.22)
                    } else {
                        Spring::new(0.32, 0.0)
                    };
                    self.bulge.animate_to(to, spring, self.now);
                }
                MachineEffect::ArmToastDismiss { due, .. } => {
                    if let Some(tx_ref) = tx.as_deref_mut() {
                        tx_ref.wake_at(due);
                    }
                }
            }
        }
    }

    fn summon_with(&mut self, req: SummonRequest, tx: Option<&mut Tx>) {
        self.files = req.paths;
        self.last_cursor = req.cursor;
        self.active_panel = ActivePanel::None;
        self.category = route_files(&self.files);
        self.transition(OverlayEvent::Summon, tx);
    }

    fn handle_dropped_files(&mut self, files: &[PathBuf], tx: Option<&mut Tx>) {
        self.files = files.to_vec();
        self.active_panel = ActivePanel::None;
        self.category = route_files(&self.files);
        self.transition(OverlayEvent::DropCommitted, tx);
    }

    fn dismiss(&mut self, tx: Option<&mut Tx>) {
        self.active_panel = ActivePanel::None;
        self.transition(OverlayEvent::Dismiss, tx);
    }

    fn trigger_slice(&mut self, idx: usize, tx: Option<&mut Tx>) {
        let Some(slice) = self.active_slices().get(idx).cloned() else {
            return;
        };
        match slice.kind {
            SliceKind::BuiltIn(ToolId::StarterClipboard) => {
                self.active_panel = if self.active_panel == ActivePanel::Clipboard {
                    ActivePanel::None
                } else {
                    ActivePanel::Clipboard
                };
                return;
            }
            SliceKind::BuiltIn(ToolId::StarterSettings) => {
                self.active_panel = if self.active_panel == ActivePanel::Settings {
                    ActivePanel::None
                } else {
                    ActivePanel::Settings
                };
                return;
            }
            SliceKind::BuiltIn(ToolId::FilePinToShelf) => {
                self.shelf.pin_files(&self.files);
                self.active_panel = ActivePanel::Shelf;
                return;
            }
            _ => {}
        }

        self.hovered_slice = Some(idx);
        self.bulge_angle = RadialGeometry::sector_mid_angle(idx, self.active_slices().len());
        self.toast_message = format!("Running {}…", slice.label);

        let inputs = self.files.clone();
        let kind = slice.kind.clone();
        let undo = self.undo_store.clone();
        let inbox = self.job_inbox.clone();
        let handles = self.handles.clone();

        let job_id = self.workers.submit(
            move || dispatch::execute_slice(&kind, &inputs, &undo),
            move |id, status| {
                if let Ok(mut guard) = inbox.lock() {
                    guard.push((id, status));
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, tx| {
                            state.drain_job_completions(Some(tx));
                        });
                    }
                }
            },
        );
        self.transition(OverlayEvent::StartExecution(job_id), tx);
    }

    fn drain_job_completions(&mut self, mut tx: Option<&mut Tx>) -> bool {
        let completed: Vec<(JobId, JobStatus)> = match self.job_inbox.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => return false,
        };
        if completed.is_empty() {
            return false;
        }
        for (_job_id, status) in completed {
            match status {
                JobStatus::Running { .. } => {}
                JobStatus::Completed {
                    summary,
                    primary_output,
                    undo_id,
                } => {
                    self.toast_message = summary;
                    self.last_output = primary_output;
                    self.transition(
                        OverlayEvent::FinishExecution {
                            undo_id: undo_id.unwrap_or(0),
                        },
                        tx.as_deref_mut(),
                    );
                }
                JobStatus::Failed(err) => {
                    self.toast_message = format!("Error: {err}");
                    self.transition(
                        OverlayEvent::FinishExecution { undo_id: 0 },
                        tx.as_deref_mut(),
                    );
                }
            }
        }
        true
    }

    fn handle_toast_action(&mut self, action: ToastAction, tx: Option<&mut Tx>) {
        match action {
            ToastAction::Reveal(_) => {
                if let Some(path) = self.last_output.clone() {
                    if let Some(tx_ref) = tx {
                        match tx_ref.reveal_path(&path) {
                            Ok(()) => {
                                self.toast_message = format!(
                                    "Revealed {}",
                                    path.file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("output")
                                );
                            }
                            Err(err) => {
                                self.toast_message = format!("Reveal failed: {err}");
                            }
                        }
                    } else {
                        self.toast_message = format!("Revealed {}", path.display());
                    }
                } else {
                    self.toast_message = "No output file to reveal".to_owned();
                }
            }
            ToastAction::Undo(id) => {
                if id == 0 {
                    self.toast_message = "Nothing to undo".to_owned();
                    self.toast_attempt = None;
                    self.transition(OverlayEvent::Summon, tx);
                    return;
                }
                let undo = self.undo_store.clone();
                let inbox = self.job_inbox.clone();
                let handles = self.handles.clone();
                let job_id = self.workers.submit(
                    move || {
                        let report = undo.revert(id)?;
                        let summary = if report.already_missing.is_empty() {
                            format!(
                                "Undid ({} removed, {} restored)",
                                report.deleted_outputs.len(),
                                report.restored_moves.len()
                            )
                        } else {
                            format!(
                                "Undid ({} already missing)",
                                report.already_missing.len()
                            )
                        };
                        Ok(runering_workers::JobOutcome {
                            summary,
                            primary_output: None,
                            undo_id: None,
                        })
                    },
                    move |jid, status| {
                        if let Ok(mut guard) = inbox.lock() {
                            guard.push((jid, status));
                        }
                        if let Ok(guard) = handles.lock() {
                            if let Some(ring) = &guard.ring {
                                ring.update(|state, tx| {
                            state.drain_job_completions(Some(tx));
                        });
                            }
                        }
                    },
                );
                self.toast_attempt = None;
                self.transition(OverlayEvent::StartExecution(job_id), tx);
            }
        }
    }

    fn handle_clipboard_action(&mut self, action: ClipboardPanelAction) {
        match action {
            ClipboardPanelAction::TogglePin(id) => {
                self.clipboard.toggle_pin(id);
            }
            ClipboardPanelAction::Copy(id) => {
                if let Some(entry) = self.clipboard.entries().iter().find(|e| e.id == id).cloned() {
                    self.clipboard.push(entry.kind, entry.content.clone(), self.now as u64);
                    self.toast_message = format!("Copied: {}", entry.content);
                }
            }
            ClipboardPanelAction::Close => {
                self.active_panel = ActivePanel::None;
            }
        }
    }

    fn handle_settings_action(&mut self, action: SettingsPanelAction) {
        match action {
            SettingsPanelAction::SetStyle(style) => {
                self.look.style = style;
            }
            SettingsPanelAction::SetMaterial(material) => {
                self.look.material = material;
            }
            SettingsPanelAction::SetAccent(accent) => {
                self.look.accent = accent;
            }
            SettingsPanelAction::Close => {
                self.active_panel = ActivePanel::None;
            }
        }
    }

    fn handle_shelf_action(&mut self, action: ShelfPanelAction) {
        match action {
            ShelfPanelAction::Remove(idx) => {
                self.shelf.remove(idx);
            }
            ShelfPanelAction::ClearAll => {
                self.shelf.clear();
            }
            ShelfPanelAction::Close => {
                self.active_panel = ActivePanel::None;
            }
        }
    }

    fn cycle_style(&mut self) {
        self.look.style = self.look.style.next();
    }

    fn cycle_material(&mut self) {
        self.look.material = self.look.material.next();
    }

    fn cycle_accent(&mut self) {
        self.look.accent = self.look.accent.next();
    }

    fn current_bloom(&self) -> f32 {
        self.bloom.sample(self.now).clamp(0.0, 1.25)
    }

    fn current_bulge(&self) -> f32 {
        self.bulge.sample(self.now).clamp(0.0, 1.35)
    }
}

impl RadialFxState for AppState {
    fn radial_fx_snapshot(
        &self,
        now: f64,
    ) -> (RadialGeometry, [f32; 2], LookConfig, f32, f32, Option<f32>, bool) {
        let bloom = self.bloom.sample(now).clamp(0.0, 1.25);
        let bulge = self.bulge.sample(now).clamp(0.0, 1.35);
        let animating = !self.bloom.is_settled(now) || !self.bulge.is_settled(now);
        (
            self.geometry(),
            self.center(),
            self.look,
            bloom,
            bulge,
            self.bulge_angle,
            animating,
        )
    }
}

fn on_key(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match &ev.key {
        Key::Escape => {
            if s.active_panel != ActivePanel::None {
                s.active_panel = ActivePanel::None;
            } else {
                s.dismiss(Some(tx));
            }
            true
        }
        Key::Text(ch) => match ch.as_str() {
            "s" | "S" => {
                s.cycle_style();
                true
            }
            "m" | "M" => {
                s.cycle_material();
                true
            }
            "a" | "A" => {
                s.cycle_accent();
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
        },
        _ => false,
    }
}

fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    s.now = now;
    let mut changed = !s.bloom.is_settled(now) || !s.bulge.is_settled(now);
    if s.drain_job_completions(Some(tx)) {
        changed = true;
    }
    if matches!(s.phase, OverlayPhase::Executing(_)) {
        changed = true;
    }
    if let Some((attempt, due)) = s.toast_attempt {
        if now >= due && s.seq.current() == attempt && matches!(s.phase, OverlayPhase::ToastFeedback(_)) {
            s.toast_attempt = None;
            s.transition(OverlayEvent::Summon, Some(tx));
            changed = true;
        }
    }
    changed
}

fn on_global_summon(s: &mut AppState, tx: &mut Tx) {
    let handles = s.handles.clone();
    let files = s.files.clone();
    HyprlandCursorProvider::new().query_cursor_async(move |cursor| {
        if let Ok(guard) = handles.lock() {
            if let Some(ring) = &guard.ring {
                ring.update(move |state, tx| {
                    state.summon_with(
                        SummonRequest {
                            paths: files,
                            cursor,
                        },
                        Some(tx),
                    );
                });
            }
        }
    });
    s.summon_with(
        SummonRequest {
            paths: s.files.clone(),
            cursor: s.last_cursor,
        },
        Some(tx),
    );
}

fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    match s.active_panel {
        ActivePanel::Clipboard => {
            let panel = render_clipboard_panel(&s.clipboard, s.look, |state: &mut AppState, act| {
                state.handle_clipboard_action(act);
            });
            return el()
                .key("runering-root")
                .w_full()
                .h_full()
                .center()
                .fill(Color::TRANSPARENT)
                .child(panel);
        }
        ActivePanel::Settings => {
            let panel = render_settings_panel(s.look, |state: &mut AppState, act| {
                state.handle_settings_action(act);
            });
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
            );
            return el()
                .key("runering-root")
                .w_full()
                .h_full()
                .center()
                .fill(Color::TRANSPARENT)
                .child(panel);
        }
        ActivePanel::None => {}
    }

    let bloom = s.current_bloom();
    let bulge = s.current_bulge();
    let toast = match s.phase {
        OverlayPhase::ToastFeedback(undo_id) => Some(ToastViewData {
            undo_id,
            message: s.toast_message.as_str(),
        }),
        _ => None,
    };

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
        },
        |state: &mut AppState, action| state.handle_toast_action(action, None),
    );

    el().key("runering-root")
        .w_full()
        .h_full()
        .center()
        .hit()
        .fill(Color::TRANSPARENT)
        .on_pointer_move_local(|state: &mut AppState, p, tx| {
            let hit = state
                .geometry()
                .hit_test_point(state.center(), p.window_x, p.window_y, state.active_slices().len());
            state.transition(OverlayEvent::PointerHit(hit), Some(tx));
        })
        .on_press(|state: &mut AppState, tx: &mut Tx| {
            if let Some(idx) = state.hovered_slice {
                state.trigger_slice(idx, Some(tx));
            } else {
                state.dismiss(Some(tx));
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

fn configure_scene(
    s: &mut AppState,
    style: RingStyle,
    material: RingMaterial,
    accent: AccentColor,
    category: RingCategory,
    hovered: Option<usize>,
) {
    s.active_panel = ActivePanel::None;
    s.look.style = style;
    s.look.material = material;
    s.look.accent = accent;
    s.category = category;
    s.hovered_slice = hovered;
    s.phase = match hovered {
        Some(i) => OverlayPhase::HoveringSlice(i),
        None => OverlayPhase::Summoned,
    };
    let n = s.active_slices().len();
    s.bulge_angle = hovered.and_then(|i| RadialGeometry::sector_mid_angle(i, n));
    s.bloom.set(1.0);
    s.bulge.set(if hovered.is_some() { 1.0 } else { 0.0 });
}

fn app_spec() -> AppSpec<AppState> {
    AppSpec {
        scenes: &[
            ("ring", |s| {
                configure_scene(
                    s,
                    RingStyle::Ring,
                    RingMaterial::Frosted,
                    AccentColor::Amber,
                    RingCategory::Images,
                    Some(1),
                );
            }),
            ("solar", |s| {
                configure_scene(
                    s,
                    RingStyle::Solar,
                    RingMaterial::Frosted,
                    AccentColor::Amber,
                    RingCategory::Images,
                    Some(1),
                );
            }),
            ("mono", |s| {
                configure_scene(
                    s,
                    RingStyle::Mono,
                    RingMaterial::Solid,
                    AccentColor::White,
                    RingCategory::Images,
                    Some(2),
                );
            }),
            ("glass", |s| {
                configure_scene(
                    s,
                    RingStyle::Glass,
                    RingMaterial::Frosted,
                    AccentColor::Ice,
                    RingCategory::Images,
                    Some(2),
                );
            }),
            ("liquid", |s| {
                configure_scene(
                    s,
                    RingStyle::Liquid,
                    RingMaterial::Solid,
                    AccentColor::Champagne,
                    RingCategory::Images,
                    Some(0),
                );
                s.bulge_angle = Some(-FRAC_PI_2 + FRAC_PI_8);
            }),
            ("frosted", |s| {
                configure_scene(
                    s,
                    RingStyle::Glass,
                    RingMaterial::Frosted,
                    AccentColor::White,
                    RingCategory::Files,
                    Some(2),
                );
            }),
            ("clear", |s| {
                configure_scene(
                    s,
                    RingStyle::Glass,
                    RingMaterial::Clear,
                    AccentColor::Ice,
                    RingCategory::Images,
                    Some(1),
                );
            }),
            ("solid", |s| {
                configure_scene(
                    s,
                    RingStyle::Ring,
                    RingMaterial::Solid,
                    AccentColor::Amber,
                    RingCategory::Files,
                    Some(0),
                );
            }),
            ("toast", |s| {
                configure_scene(
                    s,
                    RingStyle::Ring,
                    RingMaterial::Frosted,
                    AccentColor::Ice,
                    RingCategory::Images,
                    Some(1),
                );
                s.phase = OverlayPhase::ToastFeedback(1);
                s.toast_message = "Compressed · -42%".to_owned();
            }),
            ("bloom", |s| {
                configure_scene(
                    s,
                    RingStyle::Liquid,
                    RingMaterial::Frosted,
                    AccentColor::Amber,
                    RingCategory::Images,
                    Some(1),
                );
                s.bloom.set(0.16);
                s.bloom.animate_to(1.0, Spring::new(0.42, 0.24), 0.0);
                s.bulge.set(0.0);
                s.bulge.animate_to(1.0, Spring::new(0.45, 0.20), 0.0);
            }),
            ("drop-target", |s| {
                configure_scene(
                    s,
                    RingStyle::Glass,
                    RingMaterial::Frosted,
                    AccentColor::Ice,
                    RingCategory::Files,
                    None,
                );
                s.phase = OverlayPhase::DropTargetActive;
            }),
            ("pdf", |s| {
                configure_scene(
                    s,
                    RingStyle::Ring,
                    RingMaterial::Frosted,
                    AccentColor::Amber,
                    RingCategory::Pdf,
                    Some(0),
                );
            }),
            ("video", |s| {
                configure_scene(
                    s,
                    RingStyle::Glass,
                    RingMaterial::Frosted,
                    AccentColor::Ice,
                    RingCategory::Video,
                    Some(1),
                );
            }),
            ("audio", |s| {
                configure_scene(
                    s,
                    RingStyle::Liquid,
                    RingMaterial::Solid,
                    AccentColor::Champagne,
                    RingCategory::Audio,
                    Some(0),
                );
            }),
            ("starter", |s| {
                configure_scene(
                    s,
                    RingStyle::Ring,
                    RingMaterial::Frosted,
                    AccentColor::White,
                    RingCategory::Starter,
                    Some(0),
                );
            }),
            ("clipboard", |s| {
                configure_scene(
                    s,
                    RingStyle::Glass,
                    RingMaterial::Frosted,
                    AccentColor::Ice,
                    RingCategory::Starter,
                    None,
                );
                s.clipboard = sample_clipboard_history();
                s.active_panel = ActivePanel::Clipboard;
            }),
            ("settings", |s| {
                configure_scene(
                    s,
                    RingStyle::Glass,
                    RingMaterial::Frosted,
                    AccentColor::Amber,
                    RingCategory::Starter,
                    None,
                );
                s.active_panel = ActivePanel::Settings;
            }),
            ("shelf", |s| {
                configure_scene(
                    s,
                    RingStyle::Solar,
                    RingMaterial::Frosted,
                    AccentColor::Ice,
                    RingCategory::Files,
                    None,
                );
                s.shelf.clear();
                s.shelf.pin_files(&[
                    PathBuf::from("/home/abdelilah/Pictures/hero_banner.png"),
                    PathBuf::from("/home/abdelilah/Documents/quarterly_report.pdf"),
                    PathBuf::from("/home/abdelilah/Downloads/release_notes.md"),
                ]);
                s.active_panel = ActivePanel::Shelf;
            }),
        ],
        on_key: Some(on_key),
        poll: Some(poll),
        ..AppSpec::new("RuneRing", (CANVAS_SIZE, CANVAS_SIZE), AppState::default, view)
    }
}

/// 44x44 ring-and-dot tray glyph for the system tray / menu bar.
fn tray_icon() -> TrayIcon {
    const SIZE: u32 = 44;
    let center = (SIZE as f32 - 1.0) * 0.5;
    let rgb = [244u8, 246u8, 250u8];
    let mut pixels = vec![0u8; (SIZE * SIZE * 4) as usize];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let dist = dx.hypot(dy);
            let ring = (2.0 - (dist - 13.0).abs()).clamp(0.0, 1.0);
            let dot = (4.5 - dist).clamp(0.0, 1.0);
            let alpha = (ring.max(dot) * 255.0).round() as u8;
            let idx = ((y * SIZE + x) * 4) as usize;
            pixels[idx..idx + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], alpha]);
        }
    }
    TrayIcon::rgba(SIZE, SIZE, pixels).template(true)
}

fn tray_menu() -> Vec<TrayItem> {
    vec![
        TrayItem::action("show", "Show Ring"),
        TrayItem::action("cycle-style", "Cycle Style"),
        TrayItem::Separator,
        TrayItem::action("quit", "Quit"),
    ]
}

fn is_headless_invocation(args: &[String]) -> bool {
    rune::is_headless()
        || args.iter().any(|a| {
            matches!(
                a.as_str(),
                "--snap"
                    | "--tree"
                    | "--script"
                    | "--list-scenes"
                    | "--list-windows"
                    | "--trace"
                    | "--strip"
                    | "--video"
                    | "--html"
                    | "--desktop"
            )
        })
}

fn parse_summon_args(args: &[String]) -> Option<Vec<PathBuf>> {
    let pos = args.iter().position(|a| a == "--summon")?;
    let paths = args[pos + 1..]
        .iter()
        .take_while(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .collect();
    Some(paths)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bridge = WaylandBridge::new();

    // Single-instance CLI summon client mode: `runering-app --summon <paths...>`
    if let Some(paths) = parse_summon_args(&args) {
        let cursor = bridge.query_cursor().ok().flatten();
        let req = SummonRequest { paths, cursor };
        let socket = bridge.default_socket_path();
        match SummonIpc::send(&socket, &req) {
            Ok(()) => {
                println!("Sent summon request to {}", socket.display());
                return;
            }
            Err(err) => {
                eprintln!(
                    "No running RuneRing daemon at {} ({err})",
                    socket.display()
                );
                std::process::exit(1);
            }
        }
    }

    // Headless mode (--snap / --tree / --strip / ...): no daemon socket, no tray, no compositor required.
    if is_headless_invocation(&args) {
        App::new(app_spec())
            .compositor(RadialCompositor::default())
            .run();
        return;
    }

    // Live desktop mode: windowless tray daemon + transparent radial overlay + global shortcuts + Unix IPC.
    let handles = Arc::new(Mutex::new(OverlayHandles::default()));
    let mut app = App::new(app_spec())
        .app_id("dev.runering.app")
        .keep_running()
        .windowless()
        .global_shortcut_named(
            "alt+space",
            "runering-summon",
            "Summon RuneRing radial menu",
            on_global_summon,
        )
        .global_double_press(DoublePress::new(ShortcutModifier::Alt), on_global_summon);

    let mut overlay_state = AppState::default();
    if let Some(warn) = &overlay_state.config_warning {
        eprintln!("runering-app: {warn}");
    }
    overlay_state.handles = handles.clone();
    overlay_state.phase = OverlayPhase::Hidden;
    overlay_state.hovered_slice = None;
    overlay_state.bloom.set(0.0);

    let overlay = app.overlay(
        OverlaySpec::new("RuneRing Overlay", (CANVAS_SIZE, CANVAS_SIZE), view)
            .options(OverlayOptions {
                display: DisplayTarget::UnderPointer,
                follow_pointer: false,
                input: OverlayInput::All,
                level: OverlayLevel::AboveOverlays,
                keys: KeyPolicy::OnDemand,
                prewarm: true,
                ..Default::default()
            })
            .on_key(on_key)
            .poll(poll)
            .compositor(RadialCompositor::default()),
        overlay_state,
    );

    handles.lock().unwrap().ring = Some(overlay.clone());

    // System tray icon & menu (live mode only).
    let app_handle = app.handle();
    let overlay_for_tray = overlay.clone();
    let tray = match Tray::new(
        TraySpec::new("dev.runering.app", "RuneRing", tray_icon())
            .tooltip("RuneRing — Radial File & Action Menu")
            .menu(tray_menu()),
        move |event| match event {
            TrayEvent::Activate { .. } => {
                overlay_for_tray.update(|state, tx| {
                    state.summon_with(
                        SummonRequest {
                            paths: Vec::new(),
                            cursor: None,
                        },
                        Some(tx),
                    );
                });
            }
            TrayEvent::Menu(id) => match id.as_str() {
                "show" => {
                    overlay_for_tray.update(|state, tx| {
                        state.summon_with(
                            SummonRequest {
                                paths: Vec::new(),
                                cursor: None,
                            },
                            Some(tx),
                        );
                    });
                }
                "cycle-style" => {
                    overlay_for_tray.update(|state, _| state.cycle_style());
                }
                "quit" => app_handle.quit(),
                _ => {}
            },
            _ => {}
        },
    ) {
        Ok(tray) => Some(tray),
        Err(err) => {
            eprintln!("runering-app: system tray unavailable ({err})");
            None
        }
    };

    let socket_path = bridge.default_socket_path();
    let ipc_stop = match SummonIpc::bind(&socket_path) {
        Ok(ipc) => {
            let overlay_for_ipc = overlay.clone();
            let (stop, _join) = ipc.spawn_listener(move |req| {
                overlay_for_ipc.update(move |state, tx| state.summon_with(req, Some(tx)));
            });
            Some(stop)
        }
        Err(err) => {
            eprintln!("runering-app: summon IPC disabled ({err})");
            None
        }
    };

    app.run();

    drop(tray);
    if let Some(stop) = ipc_stop {
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Mods, Runtime};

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
            vec![PathBuf::from("/tmp/image.png"), PathBuf::from("/tmp/doc.pdf")],
            Some(root),
        );
        rt.frame(3.0 / 60.0);
        assert_eq!(rt.state.category, RingCategory::Files);

        // Escape dismisses overlay cleanly.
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
            .position(|s| matches!(s.kind, runering_core::SliceKind::BuiltIn(runering_core::ToolId::FileZip)))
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

        state.handle_settings_action(SettingsPanelAction::SetStyle(RingStyle::Liquid));
        state.handle_settings_action(SettingsPanelAction::SetMaterial(RingMaterial::Clear));
        state.handle_settings_action(SettingsPanelAction::SetAccent(AccentColor::Ice));
        assert_eq!(state.look.style, RingStyle::Liquid);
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
}
