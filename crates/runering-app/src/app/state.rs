use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use rune::machine::{Attempt, Seq};
use rune::OverlayHandle;
use rune_motion::Animated;
use runering_bridge::{default_bridge, CursorPos, ShortcutApplyResult, ShortcutError};
use runering_core::{
    load_rings_config, ClipboardHistory, ClipboardKind, LookConfig, OverlayPhase, RadialGeometry,
    RingCategory, RingsConfig, ScreenPosition, SliceAction,
};
use runering_workers::{
    AiPackId, AiPackRegistry, AiPackStatus, DictationRecorder, JobId, JobStatus, UndoStore,
    WorkerPool,
};

use crate::app::scenes::is_headless_invocation;
use crate::dispatch;
use crate::features::files::shelf::{FileShelfState, PinDockState, ThumbnailInbox};
use crate::features::files::tool_params::ToolParamsState;
use crate::features::settings::ai_packs::AiPackUiStatus;
use crate::features::settings::slices::SliceEditorState;
use crate::features::settings::{SettingsTab, ShortcutCaptureState, UpdateUiState};
use crate::features::studios::{StudioEvent, StudioState};
use crate::features::ActivePanel;
use crate::ring::sub_ring::ActiveSubRing;
use crate::ring::{RadialFxState, CANVAS_SIZE};

pub(crate) type EstimateInbox = Arc<Mutex<Vec<(u64, u8, Result<u64, String>)>>>;
pub(crate) type ShortcutInbox =
    Arc<Mutex<Vec<(String, Result<ShortcutApplyResult, ShortcutError>)>>>;
pub(crate) type StudioInbox = Arc<Mutex<Vec<StudioEvent>>>;

#[derive(Default)]
pub(crate) struct OverlayHandles {
    pub(crate) ring: Option<OverlayHandle<AppState>>,
    pub(crate) pin_dock: Option<OverlayHandle<PinDockState>>,
}

static LIVE_OVERLAY_HANDLE: Mutex<Option<OverlayHandle<AppState>>> = Mutex::new(None);

pub(crate) fn set_live_overlay_handle(handle: OverlayHandle<AppState>) {
    if let Ok(mut slot) = LIVE_OVERLAY_HANDLE.lock() {
        *slot = Some(handle);
    }
}

pub(crate) fn live_overlay_handle() -> Option<OverlayHandle<AppState>> {
    LIVE_OVERLAY_HANDLE
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
}

/// Side effects emitted by the `rune::machine` overlay transition step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MachineEffect {
    ShowOverlay,
    HideOverlay,
    AnimateBloom { from: f32, to: f32 },
    AnimateBulge { to: f32, angle: Option<f32> },
    ArmToastDismiss { attempt: Attempt, due: f64 },
}

/// Tracks an in-flight background or interactive job without locking UI hover state.
#[derive(Clone, Debug)]
pub(crate) struct ActiveJob {
    pub(crate) id: JobId,
    pub(crate) label: String,
    pub(crate) started_at: f64,
    pub(crate) interactive: bool,
    pub(crate) is_undo: bool,
}

/// Decoupled toast state so toasts remain visible while the user freely hovers slices.
#[derive(Clone, Debug)]
pub(crate) struct ActiveToast {
    pub(crate) undo_id: u64,
    pub(crate) message: String,
    pub(crate) has_output: bool,
}

/// Active live microphone dictation session (`Starter Ring -> Dictate`).
pub(crate) struct ActiveDictation {
    pub(crate) started_at: f64,
    pub(crate) transcribing: bool,
    pub(crate) recorder: Arc<DictationRecorder>,
}

/// Cancels any active or pending interactive screen-grab operation when `AppState` drops,
/// strictly before `workers: Arc<WorkerPool>` joins background worker threads.
pub(crate) struct InteractiveDropGuard(dispatch::InteractiveProcessSlot);

impl Drop for InteractiveDropGuard {
    fn drop(&mut self) {
        self.0.cancel_active();
    }
}

pub(crate) struct AppState {
    pub(crate) phase: OverlayPhase,
    pub(crate) seq: Seq,
    pub(crate) toast_attempt: Option<(Attempt, f64)>,
    pub(crate) active_jobs: Vec<ActiveJob>,
    pub(crate) active_toast: Option<ActiveToast>,
    pub(crate) toast_only_mode: bool,
    pub(crate) dictation: Option<ActiveDictation>,
    pub(crate) interactive_slot: dispatch::InteractiveProcessSlot,
    pub(crate) config: RingsConfig,
    pub(crate) config_warning: Option<String>,
    pub(crate) look: LookConfig,
    pub(crate) hovered_position: Option<ScreenPosition>,
    pub(crate) display_logical_height: Option<f32>,
    pub(crate) category: RingCategory,
    pub(crate) active_panel: ActivePanel,
    pub(crate) settings_tab: SettingsTab,
    pub(crate) pending_reshow_at: Option<f64>,
    pub(crate) active_sub_ring: Option<ActiveSubRing>,
    pub(crate) shortcut_capture: ShortcutCaptureState,
    pub(crate) shortcut_inbox: ShortcutInbox,
    pub(crate) slice_editor: SliceEditorState,
    pub(crate) tool_params: Option<ToolParamsState>,
    pub(crate) studio: Option<StudioState>,
    pub(crate) studio_seq: u64,
    pub(crate) studio_inbox: StudioInbox,
    pub(crate) clipboard: ClipboardHistory,
    pub(crate) clipboard_watch_enabled: bool,
    pub(crate) next_clipboard_poll: f64,
    pub(crate) shelf: FileShelfState,
    pub(crate) shelf_thumb_inbox: ThumbnailInbox,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) last_cursor: Option<CursorPos>,
    pub(crate) hovered_slice: Option<usize>,
    pub(crate) last_output: Option<PathBuf>,
    pub(crate) toast_message: String,
    pub(crate) now: f64,
    pub(crate) bloom: Animated<f32>,
    pub(crate) bulge: Animated<f32>,
    pub(crate) bulge_angle: Option<f32>,
    pub(crate) handles: Arc<Mutex<OverlayHandles>>,
    pub(crate) _interactive_drop_guard: InteractiveDropGuard,
    pub(crate) workers: Arc<WorkerPool>,
    pub(crate) undo_store: Arc<UndoStore>,
    pub(crate) job_inbox: Arc<Mutex<Vec<(JobId, JobStatus)>>>,
    pub(crate) clipboard_copy_inbox: Arc<Mutex<Vec<String>>>,
    pub(crate) estimate_inbox: EstimateInbox,
    pub(crate) update_state: UpdateUiState,
    pub(crate) update_inbox: Arc<Mutex<Vec<UpdateUiState>>>,
    pub(crate) ai_pack_registry: AiPackRegistry,
    pub(crate) ai_pack_statuses: HashMap<AiPackId, AiPackUiStatus>,
    pub(crate) ai_pack_inbox: Arc<Mutex<Vec<(AiPackId, AiPackUiStatus)>>>,
    pub(crate) cursor_ipc_enabled: bool,
    pub(crate) persist_enabled: bool,
    pub(crate) headless: bool,
}

pub(crate) fn default_config_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            if !home.is_empty() {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("RuneRing");
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.is_empty() {
                return PathBuf::from(appdata).join("RuneRing");
            }
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("runering");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.is_empty() {
                return PathBuf::from(home).join(".config").join("runering");
            }
        }
    }
    std::env::temp_dir().join("runering-config")
}

pub(crate) fn default_data_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            if !home.is_empty() {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("RuneRing");
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.is_empty() {
                return PathBuf::from(appdata).join("RuneRing");
            }
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("runering");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.is_empty() {
                return PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("runering");
            }
        }
    }
    std::env::temp_dir().join("runering-data")
}

pub(crate) fn default_undo_db_path() -> PathBuf {
    default_data_dir().join("undo.sqlite")
}

pub(crate) fn default_clipboard_path() -> PathBuf {
    default_data_dir().join("clipboard.json")
}

pub(crate) fn unix_now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(crate) fn is_persistence_allowed() -> bool {
    !cfg!(test) && !is_headless_invocation(&std::env::args().collect::<Vec<_>>())
}

pub(crate) fn open_default_undo_store() -> Arc<UndoStore> {
    if !is_persistence_allowed() {
        return Arc::new(UndoStore::open_in_memory().expect("in-memory undo store"));
    }
    let path = default_undo_db_path();
    let store = UndoStore::open(&path)
        .unwrap_or_else(|_| UndoStore::open_in_memory().expect("fallback undo store"));
    Arc::new(store)
}

pub(crate) fn load_initial_clipboard_history(persist_enabled: bool) -> ClipboardHistory {
    if !persist_enabled {
        return sample_clipboard_history();
    }
    let path = default_clipboard_path();
    if path.exists() {
        let (history, _warn) = ClipboardHistory::load_json(&path, 50);
        history
    } else {
        ClipboardHistory::new(50)
    }
}

impl Default for AppState {
    fn default() -> Self {
        let persist_enabled = is_persistence_allowed();
        let headless = !persist_enabled;
        let (config, config_warning) = load_default_rings_config();
        let look = config.look;
        let slices_len = config.slices_for(RingCategory::Images).len();
        let cursor_ipc_enabled = default_bridge().capabilities().cursor_ipc;
        let ai_pack_registry = AiPackRegistry::default();
        let ai_pack_statuses = initial_ai_pack_statuses(&ai_pack_registry);
        let interactive_slot = dispatch::InteractiveProcessSlot::default();
        let interactive_drop_guard = InteractiveDropGuard(interactive_slot.clone());
        Self {
            phase: OverlayPhase::HoveringSlice(1),
            seq: Seq::new(),
            toast_attempt: None,
            active_jobs: Vec::new(),
            active_toast: None,
            toast_only_mode: false,
            dictation: None,
            interactive_slot,
            config,
            config_warning,
            look,
            hovered_position: None,
            display_logical_height: None,
            category: RingCategory::Images,
            active_panel: ActivePanel::None,
            settings_tab: SettingsTab::General,
            pending_reshow_at: None,
            active_sub_ring: None,
            shortcut_capture: ShortcutCaptureState::Idle,
            shortcut_inbox: Arc::new(Mutex::new(Vec::new())),
            slice_editor: SliceEditorState::default(),
            tool_params: None,
            studio: None,
            studio_seq: 0,
            studio_inbox: Arc::default(),
            clipboard: load_initial_clipboard_history(persist_enabled),
            clipboard_watch_enabled: !headless,
            next_clipboard_poll: 0.0,
            shelf: FileShelfState::default(),
            shelf_thumb_inbox: Arc::default(),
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
            _interactive_drop_guard: interactive_drop_guard,
            workers: Arc::new(WorkerPool::default_pool()),
            undo_store: open_default_undo_store(),
            job_inbox: Arc::default(),
            clipboard_copy_inbox: Arc::default(),
            estimate_inbox: Arc::default(),
            update_state: UpdateUiState::Idle,
            update_inbox: Arc::default(),
            ai_pack_registry,
            ai_pack_statuses,
            ai_pack_inbox: Arc::default(),
            cursor_ipc_enabled,
            persist_enabled,
            headless,
        }
    }
}

pub(crate) fn default_rings_config_path() -> PathBuf {
    default_config_dir().join("rings.toml")
}

pub(crate) fn initial_ai_pack_statuses(
    registry: &AiPackRegistry,
) -> HashMap<AiPackId, AiPackUiStatus> {
    let mut map = HashMap::new();
    for spec in AiPackRegistry::catalog() {
        let status = match registry.status(spec.id) {
            AiPackStatus::NotInstalled => AiPackUiStatus::Idle,
            AiPackStatus::Installed { bytes } => AiPackUiStatus::Installed(bytes),
        };
        map.insert(spec.id, status);
    }
    map
}

pub(crate) fn load_default_rings_config() -> (RingsConfig, Option<String>) {
    let path = default_rings_config_path();
    if path.exists() {
        load_rings_config(&path)
    } else {
        (RingsConfig::builtin_defaults(), None)
    }
}

pub(crate) fn sample_clipboard_history() -> ClipboardHistory {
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
    pub(crate) fn center(&self) -> [f32; 2] {
        [CANVAS_SIZE * 0.5, CANVAS_SIZE * 0.5]
    }

    pub(crate) fn has_visible_toast(&self) -> bool {
        self.active_toast.is_some() || matches!(self.phase, OverlayPhase::ToastFeedback(_))
    }

    pub(crate) fn busy_summary(&self) -> Option<String> {
        let non_interactive: Vec<&ActiveJob> =
            self.active_jobs.iter().filter(|j| !j.interactive).collect();
        match non_interactive.len() {
            0 => None,
            1 => Some(non_interactive[0].label.clone()),
            n => Some(format!("{n} running")),
        }
    }

    /// Returns the rotating inner-ring spinner angle (in radians) once any background job
    /// has been running for at least 200ms, avoiding flicker on near-instant actions.
    pub(crate) fn loading_angle(&self) -> Option<f32> {
        const SPINNER_DELAY_SECS: f64 = 0.20;
        let show = self
            .active_jobs
            .iter()
            .any(|j| !j.interactive && (self.now - j.started_at) >= SPINNER_DELAY_SECS);
        if show {
            Some(((self.now * 4.2) as f32).rem_euclid(std::f32::consts::TAU))
        } else {
            None
        }
    }

    pub(crate) fn geometry(&self) -> RadialGeometry {
        self.look.geometry()
    }

    pub(crate) fn active_slices(&self) -> &[SliceAction] {
        if let Some(sub) = &self.active_sub_ring {
            &sub.slices
        } else {
            self.config.slices_for(self.category)
        }
    }

    pub(crate) fn current_bloom(&self) -> f32 {
        self.bloom.sample(self.now).clamp(0.0, 1.25)
    }

    pub(crate) fn current_bulge(&self) -> f32 {
        self.bulge.sample(self.now).clamp(0.0, 1.35)
    }
}

impl RadialFxState for AppState {
    fn radial_fx_snapshot(
        &self,
        now: f64,
    ) -> (
        RadialGeometry,
        [f32; 2],
        LookConfig,
        f32,
        f32,
        Option<f32>,
        bool,
    ) {
        let bloom = self.bloom.sample(now).clamp(0.0, 1.25);
        let bulge = self.bulge.sample(now).clamp(0.0, 1.35);
        let has_bg_jobs = self.active_jobs.iter().any(|j| !j.interactive);
        let animating = !self.bloom.is_settled(now) || !self.bulge.is_settled(now) || has_bg_jobs;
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
