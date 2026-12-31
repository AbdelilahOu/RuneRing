#![forbid(unsafe_code)]

mod apple_theme;
mod dispatch;
mod icons;
mod panels;
mod radial;
mod shelf;
mod studio;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use dispatch::ToolParams;
use panels::{
    render_ai_packs_panel, render_clipboard_panel, render_dictation_pill, render_settings_panel,
    render_slice_editor_panel, render_tool_params_panel, ActivePanel, AiPackUiStatus,
    AiPacksPanelAction, ClipboardPanelAction, DictationPillAction, SettingsPanelAction,
    SettingsTab, ShortcutCaptureState, SliceEditorAction, SliceEditorState, ToolParamsAction,
    ToolParamsState, UpdateUiState, SLICE_ICON_PRESETS,
};
use radial::look_renderer::RadialFxState;
use radial::{
    render_ring_style, render_standalone_toast, RadialCompositor, RadialRenderParams, ToastAction,
    ToastViewData, CANVAS_SIZE, STANDALONE_TOAST_HEIGHT, STANDALONE_TOAST_WIDTH,
    TOAST_EXTRA_HEIGHT,
};
use rune::machine::{Attempt, Effects, Seq};
use rune::{
    el, Align, App, AppSpec, ClipboardContent, Color, Cx, Display, DisplayEvent, DisplayTarget,
    DoublePress, Drag, El, FileDialogOptions, Key, KeyEvent, KeyPolicy, OverlayHandle,
    OverlayInput, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, Pixels, ScreenEdge,
    ShortcutModifier, TextEdit, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, Tx, WindowBackdrop,
};
use rune_motion::{Animated, Spring};
use runering_bridge::{
    apply_system_shortcut, default_bridge, CursorPos, HyprlandCursorProvider, ShortcutApplyResult,
    ShortcutError, SummonIpc, SummonRequest,
};
use runering_core::{
    load_rings_config, normalize_shortcut, route_files, save_rings_config, step_overlay_phase,
    AccentColor, ClipboardHistory, ClipboardKind, LookConfig, OverlayEvent, OverlayPhase,
    RadialGeometry, RingCategory, RingMaterial, RingStyle, RingsConfig, ScreenPosition,
    SliceAction, SliceKind, ToolId,
};
use runering_workers::{
    check_for_update, download_and_apply_update_with_progress, transcribe_pcm_with_registry,
    AiPackId, AiPackRegistry, AiPackStatus, ApplyOutcome, DictationRecorder, JobId, JobOutcome,
    JobStatus, ReleaseInfo, TranscribeOutputMode, UndoStore, UpdateCheckResult, WorkerPool,
    DEFAULT_GITHUB_REPO,
};
use shelf::{render_file_shelf_panel, FileShelfState, ShelfPanelAction};
use studio::{
    render_studio_panel, AudioTrimState, ImageCropState, StudioAction, StudioEvent, StudioState,
    TimelineRange, VideoTrimState,
};

type EstimateInbox = Arc<Mutex<Vec<(u64, u8, Result<u64, String>)>>>;
type ShortcutInbox = Arc<Mutex<Vec<(String, Result<ShortcutApplyResult, ShortcutError>)>>>;
type StudioInbox = Arc<Mutex<Vec<StudioEvent>>>;

/// A single radial option inside a nested tool sub-ring (click to execute immediately).
#[derive(Clone, Debug)]
struct SubRingOption {
    params: ToolParams,
    preview: String,
}

/// Active nested radial sub-ring replacing modal dialogs for parameterized ring actions.
#[derive(Clone, Debug)]
struct ActiveSubRing {
    parent_slice_idx: usize,
    tool: ToolId,
    title: String,
    slices: Vec<SliceAction>,
    options: Vec<SubRingOption>,
    estimate_cache: HashMap<u8, Result<u64, String>>,
    original_bytes: Option<u64>,
    estimate_seq: u64,
    in_flight_quality: Option<u8>,
}

fn format_compact_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn sub_ring_option(
    id: &str,
    label: &str,
    icon: &str,
    tool: ToolId,
    digit: u8,
    params: ToolParams,
    preview: impl Into<String>,
) -> (SliceAction, SubRingOption) {
    (
        SliceAction {
            id: id.to_owned(),
            label: label.to_owned(),
            icon: icon.to_owned(),
            kind: SliceKind::BuiltIn(tool),
            hotkey_digit: Some(digit),
        },
        SubRingOption {
            params,
            preview: preview.into(),
        },
    )
}

fn sub_ring_for_tool(
    parent_slice_idx: usize,
    tool: ToolId,
    label: &str,
    inputs: &[PathBuf],
) -> Option<ActiveSubRing> {
    use runering_workers::tools::images::ImageFormatTarget;
    use runering_workers::tools::media::AudioFormat;

    let pairs: Vec<(SliceAction, SubRingOption)> = match tool {
        ToolId::ImageCompress => vec![
            sub_ring_option(
                "sub-q60",
                "60%",
                "compress",
                tool,
                1,
                ToolParams::ImageCompress { quality: 60 },
                "60% quality · Smallest file",
            ),
            sub_ring_option(
                "sub-q75",
                "75%",
                "compress",
                tool,
                2,
                ToolParams::ImageCompress { quality: 75 },
                "75% quality · Balanced",
            ),
            sub_ring_option(
                "sub-q85",
                "85%",
                "compress",
                tool,
                3,
                ToolParams::ImageCompress { quality: 85 },
                "85% quality · High quality",
            ),
            sub_ring_option(
                "sub-q95",
                "95%",
                "compress",
                tool,
                4,
                ToolParams::ImageCompress { quality: 95 },
                "95% quality · Near lossless",
            ),
        ],
        ToolId::ImageConvert => vec![
            sub_ring_option(
                "sub-fmt-png",
                "PNG",
                "convert",
                tool,
                1,
                ToolParams::ImageConvert {
                    target: ImageFormatTarget::Png,
                },
                "Convert image to lossless PNG",
            ),
            sub_ring_option(
                "sub-fmt-jpg",
                "JPG",
                "convert",
                tool,
                2,
                ToolParams::ImageConvert {
                    target: ImageFormatTarget::Jpg,
                },
                "Convert image to compact JPG",
            ),
            sub_ring_option(
                "sub-fmt-webp",
                "WebP",
                "convert",
                tool,
                3,
                ToolParams::ImageConvert {
                    target: ImageFormatTarget::Webp,
                },
                "Convert image to modern WebP",
            ),
        ],
        ToolId::ImageResize => vec![
            sub_ring_option(
                "sub-res-640",
                "640px",
                "resize",
                tool,
                1,
                ToolParams::ImageResize {
                    width: 640,
                    height: 360,
                },
                "Resize to 640 × 360 · Compact",
            ),
            sub_ring_option(
                "sub-res-1280",
                "1280px",
                "resize",
                tool,
                2,
                ToolParams::ImageResize {
                    width: 1280,
                    height: 720,
                },
                "Resize to 1280 × 720 · HD",
            ),
            sub_ring_option(
                "sub-res-1920",
                "1920px",
                "resize",
                tool,
                3,
                ToolParams::ImageResize {
                    width: 1920,
                    height: 1080,
                },
                "Resize to 1920 × 1080 · Full HD",
            ),
            sub_ring_option(
                "sub-res-2560",
                "2560px",
                "resize",
                tool,
                4,
                ToolParams::ImageResize {
                    width: 2560,
                    height: 1440,
                },
                "Resize to 2560 × 1440 · QHD",
            ),
        ],
        ToolId::VideoCompress => vec![
            sub_ring_option(
                "sub-crf-32",
                "Small",
                "compress",
                tool,
                1,
                ToolParams::VideoCompress { crf: 32 },
                "CRF 32 · Smallest file size",
            ),
            sub_ring_option(
                "sub-crf-28",
                "Balanced",
                "compress",
                tool,
                2,
                ToolParams::VideoCompress { crf: 28 },
                "CRF 28 · Balanced quality & size",
            ),
            sub_ring_option(
                "sub-crf-22",
                "High",
                "compress",
                tool,
                3,
                ToolParams::VideoCompress { crf: 22 },
                "CRF 22 · High visual quality",
            ),
            sub_ring_option(
                "sub-crf-18",
                "Best",
                "compress",
                tool,
                4,
                ToolParams::VideoCompress { crf: 18 },
                "CRF 18 · Visually lossless",
            ),
        ],
        ToolId::VideoChangeSpeed | ToolId::AudioChangeSpeed => vec![
            sub_ring_option(
                "sub-spd-05",
                "0.5×",
                "speed",
                tool,
                1,
                ToolParams::MediaSpeed { factor: 0.5 },
                "0.5× · Half speed (slow-mo)",
            ),
            sub_ring_option(
                "sub-spd-075",
                "0.75×",
                "speed",
                tool,
                2,
                ToolParams::MediaSpeed { factor: 0.75 },
                "0.75× · Slightly slower",
            ),
            sub_ring_option(
                "sub-spd-125",
                "1.25×",
                "speed",
                tool,
                3,
                ToolParams::MediaSpeed { factor: 1.25 },
                "1.25× · Slightly faster",
            ),
            sub_ring_option(
                "sub-spd-15",
                "1.5×",
                "speed",
                tool,
                4,
                ToolParams::MediaSpeed { factor: 1.5 },
                "1.5× · Fast playback",
            ),
            sub_ring_option(
                "sub-spd-20",
                "2.0×",
                "speed",
                tool,
                5,
                ToolParams::MediaSpeed { factor: 2.0 },
                "2.0× · Double speed",
            ),
        ],
        ToolId::VideoExtractAudio | ToolId::AudioConvert => vec![
            sub_ring_option(
                "sub-aud-mp3",
                "MP3",
                "audio",
                tool,
                1,
                ToolParams::AudioFormat {
                    format: AudioFormat::Mp3,
                },
                "Export audio as MP3",
            ),
            sub_ring_option(
                "sub-aud-m4a",
                "M4A",
                "audio",
                tool,
                2,
                ToolParams::AudioFormat {
                    format: AudioFormat::M4a,
                },
                "Export audio as AAC M4A",
            ),
            sub_ring_option(
                "sub-aud-wav",
                "WAV",
                "audio",
                tool,
                3,
                ToolParams::AudioFormat {
                    format: AudioFormat::Wav,
                },
                "Export uncompressed WAV",
            ),
            sub_ring_option(
                "sub-aud-flac",
                "FLAC",
                "audio",
                tool,
                4,
                ToolParams::AudioFormat {
                    format: AudioFormat::Flac,
                },
                "Export lossless FLAC",
            ),
        ],
        ToolId::AudioTranscribe => vec![
            sub_ring_option(
                "sub-transcribe-copy",
                "Copy",
                "copy-path",
                tool,
                1,
                ToolParams::Transcribe {
                    mode: TranscribeOutputMode::CopyText,
                },
                "Transcribe & copy clean text",
            ),
            sub_ring_option(
                "sub-transcribe-txt",
                ".txt",
                "pdf-text",
                tool,
                2,
                ToolParams::Transcribe {
                    mode: TranscribeOutputMode::TxtFile,
                },
                "Save <name>_transcript.txt",
            ),
            sub_ring_option(
                "sub-transcribe-srt",
                ".srt",
                "captions",
                tool,
                3,
                ToolParams::Transcribe {
                    mode: TranscribeOutputMode::SrtFile,
                },
                "Save <name>.srt subtitles",
            ),
        ],
        _ => return None,
    };

    let (slices, options): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
    let original_bytes = inputs
        .first()
        .and_then(|p| std::fs::metadata(p).ok())
        .map(|m| m.len());

    Some(ActiveSubRing {
        parent_slice_idx,
        tool,
        title: label.to_owned(),
        slices,
        options,
        estimate_cache: HashMap::new(),
        original_bytes,
        estimate_seq: 0,
        in_flight_quality: None,
    })
}

/// Maps the active `RingMaterial` to the native cross-platform OS compositor backdrop.
///
/// - `Solid`: disables behind-window blur on every OS (`WindowBackdrop::None`).
/// - `Clear | Frosted`:
///   - Windows: Desktop Acrylic (`WindowBackdrop::Acrylic`).
///   - macOS: `WindowBackdrop::None` so per-element `El::system_material(SystemMaterial::Glass)`
///     renders rounded/circular `NSGlassEffectView` without squaring off the transparent window.
///   - Linux / Wayland: `WindowBackdrop::Blur` (`ext_background_effect_v1` / KWin / Hyprland blur).
fn desired_window_backdrop(material: RingMaterial) -> WindowBackdrop {
    match material {
        RingMaterial::Solid => WindowBackdrop::None,
        RingMaterial::Clear | RingMaterial::Frosted => {
            #[cfg(target_os = "windows")]
            {
                WindowBackdrop::Acrylic
            }
            #[cfg(target_os = "macos")]
            {
                WindowBackdrop::None
            }
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            {
                WindowBackdrop::Blur
            }
        }
    }
}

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

/// Tracks an in-flight background or interactive job without locking UI hover state.
#[derive(Clone, Debug)]
struct ActiveJob {
    id: JobId,
    label: String,
    started_at: f64,
    interactive: bool,
    is_undo: bool,
}

/// Decoupled toast state so toasts remain visible while the user freely hovers slices.
#[derive(Clone, Debug)]
struct ActiveToast {
    undo_id: u64,
    message: String,
    has_output: bool,
}

/// Active live microphone dictation session (`Starter Ring -> Dictate`).
struct ActiveDictation {
    started_at: f64,
    transcribing: bool,
    recorder: Arc<DictationRecorder>,
}

struct AppState {
    phase: OverlayPhase,
    seq: Seq,
    toast_attempt: Option<(Attempt, f64)>,
    active_jobs: Vec<ActiveJob>,
    active_toast: Option<ActiveToast>,
    toast_only_mode: bool,
    dictation: Option<ActiveDictation>,
    interactive_slot: dispatch::InteractiveProcessSlot,
    config: RingsConfig,
    config_warning: Option<String>,
    look: LookConfig,
    hovered_position: Option<ScreenPosition>,
    display_logical_height: Option<f32>,
    category: RingCategory,
    active_panel: ActivePanel,
    settings_tab: SettingsTab,
    pending_reshow_at: Option<f64>,
    active_sub_ring: Option<ActiveSubRing>,
    shortcut_capture: ShortcutCaptureState,
    shortcut_inbox: ShortcutInbox,
    slice_editor: SliceEditorState,
    tool_params: Option<ToolParamsState>,
    studio: Option<StudioState>,
    studio_seq: u64,
    studio_inbox: StudioInbox,
    clipboard: ClipboardHistory,
    clipboard_watch_enabled: bool,
    next_clipboard_poll: f64,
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
    clipboard_copy_inbox: Arc<Mutex<Vec<String>>>,
    estimate_inbox: EstimateInbox,
    update_state: UpdateUiState,
    update_inbox: Arc<Mutex<Vec<UpdateUiState>>>,
    ai_pack_registry: AiPackRegistry,
    ai_pack_statuses: HashMap<AiPackId, AiPackUiStatus>,
    ai_pack_inbox: Arc<Mutex<Vec<(AiPackId, AiPackUiStatus)>>>,
    cursor_ipc_enabled: bool,
    persist_enabled: bool,
    headless: bool,
}

fn default_config_dir() -> PathBuf {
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

fn default_data_dir() -> PathBuf {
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

fn default_undo_db_path() -> PathBuf {
    default_data_dir().join("undo.sqlite")
}

fn default_clipboard_path() -> PathBuf {
    default_data_dir().join("clipboard.json")
}

fn unix_now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn is_persistence_allowed() -> bool {
    !cfg!(test) && !is_headless_invocation(&std::env::args().collect::<Vec<_>>())
}

fn open_default_undo_store() -> Arc<UndoStore> {
    if !is_persistence_allowed() {
        return Arc::new(UndoStore::open_in_memory().expect("in-memory undo store"));
    }
    let path = default_undo_db_path();
    let store = UndoStore::open(&path)
        .unwrap_or_else(|_| UndoStore::open_in_memory().expect("fallback undo store"));
    Arc::new(store)
}

fn load_initial_clipboard_history(persist_enabled: bool) -> ClipboardHistory {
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
        Self {
            phase: OverlayPhase::HoveringSlice(1),
            seq: Seq::new(),
            toast_attempt: None,
            active_jobs: Vec::new(),
            active_toast: None,
            toast_only_mode: false,
            dictation: None,
            interactive_slot: dispatch::InteractiveProcessSlot::default(),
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

fn default_rings_config_path() -> PathBuf {
    default_config_dir().join("rings.toml")
}

fn initial_ai_pack_statuses(registry: &AiPackRegistry) -> HashMap<AiPackId, AiPackUiStatus> {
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

    fn has_visible_toast(&self) -> bool {
        self.active_toast.is_some() || matches!(self.phase, OverlayPhase::ToastFeedback(_))
    }

    fn busy_summary(&self) -> Option<String> {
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
    fn loading_angle(&self) -> Option<f32> {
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

    fn cancel_interactive_tool(&mut self) {
        if self.interactive_slot.cancel_active() {
            self.active_jobs.retain(|j| !j.interactive);
        }
    }

    /// Computes the exact responsive overlay dimensions for the active view/panel.
    pub fn desired_overlay_size(&self) -> (f32, f32) {
        match self.active_panel {
            ActivePanel::None => {
                if self.dictation.is_some() {
                    (324.0, 56.0)
                } else if self.toast_only_mode && self.has_visible_toast() {
                    (STANDALONE_TOAST_WIDTH, STANDALONE_TOAST_HEIGHT)
                } else if self.has_visible_toast() || self.active_sub_ring.is_some() {
                    (CANVAS_SIZE, CANVAS_SIZE + TOAST_EXTRA_HEIGHT)
                } else {
                    (CANVAS_SIZE, CANVAS_SIZE)
                }
            }
            ActivePanel::Settings => (640.0, 448.0),
            ActivePanel::Clipboard => {
                let h = (180.0 + self.clipboard.entries().len().min(6) as f32 * 52.0)
                    .clamp(260.0, 480.0);
                (456.0, h)
            }
            ActivePanel::Shelf => {
                let h = (175.0 + self.shelf.pinned_files.len().min(6) as f32 * 56.0)
                    .clamp(240.0, 460.0);
                (456.0, h)
            }
            ActivePanel::ToolParams => (436.0, 410.0),
            ActivePanel::AiPacks => (472.0, 440.0),
            ActivePanel::Studio => self
                .studio
                .as_ref()
                .map_or(studio::IMAGE_STUDIO_SIZE, StudioState::panel_size),
            ActivePanel::SliceEditor => {
                let h = (345.0
                    + self
                        .config
                        .slices_for(self.slice_editor.category)
                        .len()
                        .min(8) as f32
                        * 38.0)
                    .clamp(440.0, 620.0);
                (492.0, h)
            }
        }
    }

    pub fn desired_overlay_placement(&self) -> OverlayPlacement {
        // Settings and other modal sheets ALWAYS open dead-center on screen across all
        // platforms, independent of the radial ring's configured corner anchor.
        let effective_position = if self.active_panel != ActivePanel::None {
            ScreenPosition::Center
        } else {
            self.config.position
        };
        overlay_placement_for(
            effective_position,
            self.desired_overlay_size(),
            self.display_logical_height,
        )
    }

    fn sync_overlay_size(&self) {
        if let Ok(guard) = self.handles.lock() {
            if let Some(ring) = &guard.ring {
                ring.resize(self.desired_overlay_size());
                ring.set_placement(Some(self.desired_overlay_placement()));
            }
        }
    }

    fn sync_overlay_backdrop(&self) {
        if let Ok(guard) = self.handles.lock() {
            if let Some(ring) = &guard.ring {
                ring.set_window_backdrop(desired_window_backdrop(self.look.material));
            }
        }
    }

    fn geometry(&self) -> RadialGeometry {
        self.look.geometry()
    }

    fn active_slices(&self) -> &[SliceAction] {
        if let Some(sub) = &self.active_sub_ring {
            &sub.slices
        } else {
            self.config.slices_for(self.category)
        }
    }

    fn exit_sub_ring(&mut self) {
        if self.active_sub_ring.take().is_some() {
            self.hovered_slice = None;
            if matches!(self.phase, OverlayPhase::HoveringSlice(_)) {
                self.phase = OverlayPhase::Summoned;
            }
            self.sync_overlay_size();
        }
    }

    fn set_active_panel(&mut self, next: ActivePanel, tx: Option<&mut Tx>) {
        let prev = self.active_panel;
        if prev == next {
            return;
        }
        self.active_panel = next;
        let crossing_surface = (prev == ActivePanel::None) != (next == ActivePanel::None);
        if crossing_surface && !self.headless {
            if let Ok(guard) = self.handles.lock() {
                if let Some(ring) = &guard.ring {
                    // Hide before resizing/repositioning so the compositor never flashes
                    // the previous surface buffer cropped or displaced at the new anchor.
                    ring.hide();
                    ring.resize(self.desired_overlay_size());
                    ring.set_placement(Some(self.desired_overlay_placement()));
                }
            }
            if next == ActivePanel::None {
                // Smooth, subtle spring settle-in when returning to the ring.
                self.bloom.set(0.84);
                self.bloom
                    .animate_to(1.0, Spring::new(0.20, 0.08), self.now);
            }
            let show_at = self.now + 0.028;
            self.pending_reshow_at = Some(show_at);
            if let Some(tx_ref) = tx {
                tx_ref.wake_at(show_at);
            } else if let Ok(guard) = self.handles.lock() {
                if let Some(ring) = &guard.ring {
                    ring.update(move |_, tx| tx.wake_at(show_at));
                }
            }
        } else {
            self.sync_overlay_size();
        }
    }

    /// Stepped back navigation shared by Escape and clicking the center hub:
    /// Toast-only -> Dismiss | Panel -> Parent ring -> File context ring -> Starter ring -> Dismiss overlay.
    fn navigate_back_or_dismiss(&mut self, tx: Option<&mut Tx>) {
        if self.active_panel != ActivePanel::None {
            self.shortcut_capture = ShortcutCaptureState::Idle;
            self.hovered_position = None;
            self.tool_params = None;
            self.studio = None;
            self.set_active_panel(ActivePanel::None, tx);
        } else if self.active_sub_ring.is_some() {
            self.exit_sub_ring();
        } else if self.toast_only_mode {
            self.dismiss(tx);
        } else if self.category != RingCategory::Starter {
            self.files.clear();
            self.category = RingCategory::Starter;
            self.hovered_slice = None;
            if matches!(self.phase, OverlayPhase::HoveringSlice(_)) {
                self.phase = OverlayPhase::Summoned;
            }
            self.sync_overlay_size();
        } else {
            self.dismiss(tx);
        }
    }

    fn sub_ring_preview_caption(&self) -> Option<String> {
        let sub = self.active_sub_ring.as_ref()?;
        let Some(idx) = self.hovered_slice else {
            return Some(format!("{} · Click center or Esc to go back", sub.title));
        };
        let opt = sub.options.get(idx)?;
        if let ToolParams::ImageCompress { quality } = opt.params {
            return match sub.estimate_cache.get(&quality) {
                Some(Ok(est)) => {
                    let est_str = format_compact_bytes(*est);
                    if let Some(orig) = sub.original_bytes.filter(|&o| o > 0) {
                        let diff = (orig as i64 - *est as i64) * 100 / orig as i64;
                        if diff >= 0 {
                            Some(format!("{quality}% · ~{est_str} (-{diff}%)"))
                        } else {
                            Some(format!("{quality}% · ~{est_str} (+{}%)", -diff))
                        }
                    } else {
                        Some(format!("{quality}% · ~{est_str}"))
                    }
                }
                Some(Err(_)) => Some(opt.preview.clone()),
                None => {
                    if sub.in_flight_quality == Some(quality) {
                        Some(format!("{quality}% · Estimating size…"))
                    } else {
                        Some(opt.preview.clone())
                    }
                }
            };
        }
        Some(opt.preview.clone())
    }

    fn maybe_request_sub_ring_hover_estimate(&mut self, idx: usize) {
        let quality = match self
            .active_sub_ring
            .as_ref()
            .and_then(|sub| sub.options.get(idx))
        {
            Some(SubRingOption {
                params: ToolParams::ImageCompress { quality },
                ..
            }) => *quality,
            _ => return,
        };
        let already_known = self.active_sub_ring.as_ref().is_some_and(|sub| {
            sub.estimate_cache.contains_key(&quality) || sub.in_flight_quality == Some(quality)
        });
        if !already_known {
            self.request_sub_ring_compress_estimate(quality);
        }
    }

    fn request_sub_ring_compress_estimate(&mut self, quality: u8) {
        let Some(input) = self.files.first().cloned() else {
            return;
        };
        let Some(sub) = &mut self.active_sub_ring else {
            return;
        };
        sub.estimate_seq = sub.estimate_seq.saturating_add(1);
        let seq = sub.estimate_seq;
        sub.in_flight_quality = Some(quality);

        let inbox = self.estimate_inbox.clone();
        let handles = self.handles.clone();
        self.workers.submit(
            move || {
                let res =
                    runering_workers::tools::images::estimate_compressed_size(&input, quality)
                        .map_err(|e| e.to_string());
                if let Ok(mut guard) = inbox.lock() {
                    guard.push((seq, quality, res));
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_estimate_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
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
                self.active_toast = None;
                self.cancel_interactive_tool();
                effects.push(MachineEffect::AnimateBloom {
                    from: self.current_bloom(),
                    to: 0.0,
                });
                effects.push(MachineEffect::HideOverlay);
            }
            (_, OverlayPhase::Summoned, OverlayEvent::Summon) => {
                self.hovered_slice = None;
                self.toast_attempt = None;
                self.active_toast = None;
                self.cancel_interactive_tool();
                effects.push(MachineEffect::ShowOverlay);
                if prev == OverlayPhase::Hidden {
                    effects.push(MachineEffect::AnimateBloom {
                        from: 0.16,
                        to: 1.0,
                    });
                }
                effects.push(MachineEffect::AnimateBulge {
                    to: 0.0,
                    angle: None,
                });
            }
            (_, OverlayPhase::HoveringSlice(idx), _) => {
                if self.hovered_slice != Some(idx) {
                    self.hovered_slice = Some(idx);
                    let angle = RadialGeometry::sector_mid_angle(idx, self.active_slices().len());
                    effects.push(MachineEffect::AnimateBulge { to: 1.0, angle });
                    self.maybe_request_sub_ring_hover_estimate(idx);
                }
            }
            (_, OverlayPhase::Summoned, OverlayEvent::PointerHit(_))
            | (OverlayPhase::HoveringSlice(_), OverlayPhase::Summoned, _) => {
                if self.hovered_slice.is_some() {
                    self.hovered_slice = None;
                    effects.push(MachineEffect::AnimateBulge {
                        to: 0.0,
                        angle: None,
                    });
                }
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
        if prev != next {
            self.sync_overlay_size();
        }
    }

    fn apply_effects(&mut self, effects: Effects<MachineEffect>, mut tx: Option<&mut Tx>) {
        for eff in effects {
            match eff {
                MachineEffect::ShowOverlay => {
                    if let Ok(guard) = self.handles.lock() {
                        if let Some(ring) = &guard.ring {
                            ring.resize(self.desired_overlay_size());
                            ring.set_placement(Some(self.desired_overlay_placement()));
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
                        Spring::new(0.32, 0.14)
                    } else {
                        Spring::new(0.18, 0.0)
                    };
                    self.bloom.animate_to(to, spring, self.now);
                }
                MachineEffect::AnimateBulge { to, angle } => {
                    if let Some(a) = angle {
                        self.bulge_angle = Some(a);
                    }
                    let spring = if to > 0.5 {
                        Spring::new(0.24, 0.16)
                    } else {
                        Spring::new(0.24, 0.0)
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
        self.cancel_dictation_silent();
        self.files = req.paths;
        self.last_cursor = req.cursor;
        self.toast_only_mode = false;
        self.hovered_position = None;
        self.active_panel = ActivePanel::None;
        self.active_sub_ring = None;
        self.tool_params = None;
        self.category = route_files(&self.files);
        self.sync_overlay_size();
        self.transition(OverlayEvent::Summon, tx);
    }

    fn handle_dropped_files(&mut self, files: &[PathBuf], tx: Option<&mut Tx>) {
        self.files = files.to_vec();
        self.toast_only_mode = false;
        self.hovered_position = None;
        self.active_panel = ActivePanel::None;
        self.active_sub_ring = None;
        self.tool_params = None;
        self.category = route_files(&self.files);
        self.sync_overlay_size();
        self.transition(OverlayEvent::DropCommitted, tx);
    }

    fn dismiss(&mut self, tx: Option<&mut Tx>) {
        self.cancel_dictation_silent();
        self.toast_only_mode = false;
        self.hovered_position = None;
        self.pending_reshow_at = None;
        self.active_panel = ActivePanel::None;
        self.active_sub_ring = None;
        self.tool_params = None;
        self.sync_overlay_size();
        self.transition(OverlayEvent::Dismiss, tx);
    }

    fn persist_rings_config_async(&mut self) {
        self.config.look = self.look;
        if !self.persist_enabled {
            return;
        }
        let cfg = self.config.clone();
        let path = default_rings_config_path();
        self.workers.submit(
            move || {
                let _ = save_rings_config(&path, &cfg);
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    fn persist_clipboard_async(&self) {
        if !self.persist_enabled {
            return;
        }
        let history = self.clipboard.clone();
        let path = default_clipboard_path();
        self.workers.submit(
            move || {
                let _ = history.save_json(&path);
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    fn request_os_clipboard_capture(tx: Option<&mut Tx>) {
        if let Some(tx_ref) = tx {
            tx_ref.read_clipboard(|state: &mut AppState, content: &ClipboardContent, _tx| {
                state.ingest_os_clipboard(content);
            });
        }
    }

    fn ingest_os_clipboard(&mut self, content: &ClipboardContent) {
        self.ingest_os_clipboard_inner(content, true);
    }

    fn ingest_os_clipboard_background(&mut self, content: &ClipboardContent) {
        self.ingest_os_clipboard_inner(content, false);
    }

    fn ingest_os_clipboard_inner(&mut self, content: &ClipboardContent, announce: bool) {
        let entry = if let Some(first_file) = content.files().first() {
            let kind = if route_files(std::slice::from_ref(first_file)) == RingCategory::Images {
                ClipboardKind::ImagePath
            } else {
                ClipboardKind::FilePath
            };
            Some((kind, first_file.display().to_string()))
        } else if let Some(url) = content.url().filter(|u| !u.trim().is_empty()) {
            Some((ClipboardKind::Link, url.to_owned()))
        } else {
            let raw = content.text();
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                let kind = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                    ClipboardKind::Link
                } else {
                    ClipboardKind::Text
                };
                Some((kind, raw.to_owned()))
            }
        };

        if let Some((kind, text)) = entry {
            let already_latest = self
                .clipboard
                .entries()
                .first()
                .is_some_and(|e| e.content == text && e.kind == kind);
            if !already_latest {
                self.clipboard.push(kind, text.clone(), unix_now_secs());
                self.persist_clipboard_async();
                if self.active_panel == ActivePanel::Clipboard {
                    self.sync_overlay_size();
                }
            }
            if announce {
                self.toast_message = format!("Captured: {text}");
            }
        }
    }

    fn request_compress_estimate(&mut self, quality: u8) {
        let Some(input) = self.files.first().cloned() else {
            if let Some(tp) = &mut self.tool_params {
                tp.estimating = false;
                tp.estimated_bytes = None;
            }
            return;
        };
        let Some(tp) = &mut self.tool_params else {
            return;
        };
        tp.estimate_seq = tp.estimate_seq.saturating_add(1);
        let seq = tp.estimate_seq;
        tp.estimating = true;

        let inbox = self.estimate_inbox.clone();
        let handles = self.handles.clone();
        self.workers.submit(
            move || {
                let res =
                    runering_workers::tools::images::estimate_compressed_size(&input, quality)
                        .map_err(|e| e.to_string());
                if let Ok(mut guard) = inbox.lock() {
                    guard.push((seq, quality, res));
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_estimate_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    fn drain_estimate_results(&mut self) -> bool {
        let results: Vec<(u64, u8, Result<u64, String>)> = match self.estimate_inbox.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => return false,
        };
        if results.is_empty() {
            return false;
        }
        let mut changed = false;
        for (seq, quality, res) in results {
            if let Some(sub) = &mut self.active_sub_ring {
                if sub.in_flight_quality == Some(quality) && seq == sub.estimate_seq {
                    sub.in_flight_quality = None;
                }
                sub.estimate_cache.insert(quality, res.clone());
                changed = true;
            }
            if let Some(tp) = &mut self.tool_params {
                if seq == tp.estimate_seq {
                    tp.estimating = false;
                    tp.estimated_bytes = res.ok();
                    changed = true;
                }
            }
        }
        changed
    }

    fn arm_toast(
        &mut self,
        summary: String,
        primary_output: Option<PathBuf>,
        undo_id: u64,
        tx: Option<&mut Tx>,
    ) {
        self.toast_message = summary.clone();
        self.last_output = primary_output;
        self.active_toast = Some(ActiveToast {
            undo_id,
            message: summary,
            has_output: self.last_output.is_some(),
        });
        let attempt = self.seq.next();
        let due = self.now + 4.5;
        self.toast_attempt = Some((attempt, due));
        if let Some(tx_ref) = tx {
            tx_ref.wake_at(due);
        }
        if !matches!(self.phase, OverlayPhase::HoveringSlice(_)) {
            step_overlay_phase(&mut self.phase, OverlayEvent::FinishExecution { undo_id });
        }
        self.sync_overlay_size();
    }

    fn open_image_crop_studio(&mut self, idx: usize, slice: SliceAction, tx: Option<&mut Tx>) {
        let Some(input) = self.files.first().cloned() else {
            self.toast_message = "Drop an image to crop".to_owned();
            return;
        };
        self.studio_seq = self.studio_seq.saturating_add(1);
        let seq = self.studio_seq;
        self.studio = Some(StudioState::ImageCrop(ImageCropState::new(
            seq,
            input.clone(),
            idx,
            slice,
        )));
        self.set_active_panel(ActivePanel::Studio, tx);

        let inbox = self.studio_inbox.clone();
        let handles = self.handles.clone();
        self.workers.submit(
            move || {
                let result =
                    runering_workers::tools::images::decode_image_preview_rgba(&input, 580, 300)
                        .map_err(|e| e.to_string());
                if let Ok(mut guard) = inbox.lock() {
                    guard.push(StudioEvent::ImagePreview { seq, result });
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_studio_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    fn open_video_trim_studio(&mut self, idx: usize, slice: SliceAction, tx: Option<&mut Tx>) {
        let Some(input) = self.files.first().cloned() else {
            self.toast_message = "Drop a video to trim".to_owned();
            return;
        };
        self.studio_seq = self.studio_seq.saturating_add(1);
        let seq = self.studio_seq;
        self.studio = Some(StudioState::VideoTrim(VideoTrimState::new(
            seq,
            input.clone(),
            idx,
            slice,
        )));
        self.set_active_panel(ActivePanel::Studio, tx);

        let inbox = self.studio_inbox.clone();
        let handles = self.handles.clone();
        self.workers.submit(
            move || {
                let duration = runering_workers::tools::media::probe_media_duration(&input)
                    .map_err(|e| e.to_string());
                let (first_frame, filmstrip) = match &duration {
                    Ok(dur) => {
                        let first = runering_workers::tools::media::extract_video_frame_rgba(
                            &input, 0.0, 580, 240,
                        )
                        .ok();
                        let strip = runering_workers::tools::media::extract_video_filmstrip(
                            &input, *dur, 8,
                        )
                        .unwrap_or_default();
                        (first, strip)
                    }
                    Err(_) => (None, Vec::new()),
                };
                if let Ok(mut guard) = inbox.lock() {
                    guard.push(StudioEvent::VideoInit {
                        seq,
                        duration,
                        first_frame,
                        filmstrip,
                    });
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_studio_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    fn open_audio_trim_studio(&mut self, idx: usize, slice: SliceAction, tx: Option<&mut Tx>) {
        let Some(input) = self.files.first().cloned() else {
            self.toast_message = "Drop an audio file to trim".to_owned();
            return;
        };
        self.studio_seq = self.studio_seq.saturating_add(1);
        let seq = self.studio_seq;
        self.studio = Some(StudioState::AudioTrim(AudioTrimState::new(
            seq,
            input.clone(),
            idx,
            slice,
        )));
        self.set_active_panel(ActivePanel::Studio, tx);

        let inbox = self.studio_inbox.clone();
        let handles = self.handles.clone();
        self.workers.submit(
            move || {
                let result = runering_workers::tools::media::extract_audio_waveform(&input, 72)
                    .map_err(|e| e.to_string());
                if let Ok(mut guard) = inbox.lock() {
                    guard.push(StudioEvent::AudioWaveform { seq, result });
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_studio_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    fn request_video_frame(&mut self, ts: f64, force: bool) {
        let now = self.now;
        let Some(StudioState::VideoTrim(vt)) = &mut self.studio else {
            return;
        };
        if vt.loading || vt.error.is_some() {
            return;
        }
        if vt.frame_in_flight || (!force && (now - vt.last_frame_req_at) < 0.06) {
            vt.pending_frame_ts = Some(ts);
            return;
        }
        vt.pending_frame_ts = None;
        vt.frame_in_flight = true;
        vt.last_frame_req_at = now;
        vt.frame_req_seq = vt.frame_req_seq.saturating_add(1);
        let seq = vt.seq;
        let frame_seq = vt.frame_req_seq;
        let input = vt.input.clone();

        let inbox = self.studio_inbox.clone();
        let handles = self.handles.clone();
        self.workers.submit(
            move || {
                let result =
                    runering_workers::tools::media::extract_video_frame_rgba(&input, ts, 580, 240)
                        .map_err(|e| e.to_string());
                if let Ok(mut guard) = inbox.lock() {
                    guard.push(StudioEvent::VideoFrame {
                        seq,
                        frame_seq,
                        result,
                    });
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_studio_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    fn handle_studio_crop_drag(&mut self, drag: &Drag) {
        if let Some(StudioState::ImageCrop(crop)) = &mut self.studio {
            crop.handle_drag(drag);
        }
    }

    fn handle_studio_timeline_drag(&mut self, drag: &Drag) {
        let mut requested_video_ts = None;
        match &mut self.studio {
            Some(StudioState::VideoTrim(vt)) => {
                if let Some(ts) = vt.timeline.handle_drag(drag) {
                    requested_video_ts = Some((ts, drag.phase == rune::Phase::Up));
                }
            }
            Some(StudioState::AudioTrim(at)) => {
                let _ = at.timeline.handle_drag(drag);
            }
            _ => {}
        }
        if let Some((ts, is_release)) = requested_video_ts {
            self.request_video_frame(ts, is_release);
        }
    }

    fn handle_studio_action(&mut self, action: StudioAction, tx: Option<&mut Tx>) {
        match action {
            StudioAction::SetAspect(aspect) => {
                if let Some(StudioState::ImageCrop(crop)) = &mut self.studio {
                    crop.set_aspect(aspect);
                }
            }
            StudioAction::Cancel => {
                self.studio = None;
                self.set_active_panel(ActivePanel::None, tx);
            }
            StudioAction::Save => {
                let Some(studio) = self.studio.take() else {
                    return;
                };
                self.set_active_panel(ActivePanel::None, tx);
                match studio {
                    StudioState::ImageCrop(crop) => {
                        let (x, y, width, height) =
                            crop.crop.to_original_pixels(crop.orig_w, crop.orig_h);
                        self.submit_slice_job(
                            crop.slice_idx,
                            crop.slice,
                            ToolParams::ImageCrop {
                                x,
                                y,
                                width,
                                height,
                            },
                            None,
                        );
                    }
                    StudioState::VideoTrim(vt) => {
                        let start_secs = vt.timeline.in_secs.max(0.0) as f32;
                        let duration_secs = vt.timeline.selected_duration().max(0.1) as f32;
                        self.submit_slice_job(
                            vt.slice_idx,
                            vt.slice,
                            ToolParams::MediaTrim {
                                start_secs,
                                duration_secs,
                            },
                            None,
                        );
                    }
                    StudioState::AudioTrim(at) => {
                        let start_secs = at.timeline.in_secs.max(0.0) as f32;
                        let duration_secs = at.timeline.selected_duration().max(0.1) as f32;
                        self.submit_slice_job(
                            at.slice_idx,
                            at.slice,
                            ToolParams::MediaTrim {
                                start_secs,
                                duration_secs,
                            },
                            None,
                        );
                    }
                }
            }
        }
    }

    fn drain_studio_results(&mut self) -> bool {
        let events: Vec<StudioEvent> = match self.studio_inbox.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => return false,
        };
        if events.is_empty() {
            return false;
        }
        let mut changed = false;
        let mut next_frame_ts = None;

        for ev in events {
            match ev {
                StudioEvent::ImagePreview { seq, result } => {
                    if let Some(StudioState::ImageCrop(crop)) = &mut self.studio {
                        if crop.seq == seq {
                            crop.loading = false;
                            match result {
                                Ok((orig_w, orig_h, preview_w, preview_h, rgba)) => {
                                    crop.orig_w = orig_w;
                                    crop.orig_h = orig_h;
                                    crop.preview_w = preview_w;
                                    crop.preview_h = preview_h;
                                    crop.preview_pixels =
                                        Some(Pixels::from_rgba(preview_w, preview_h, rgba));
                                    crop.error = None;
                                }
                                Err(err) => {
                                    crop.error = Some(err);
                                }
                            }
                            changed = true;
                        }
                    }
                }
                StudioEvent::VideoInit {
                    seq,
                    duration,
                    first_frame,
                    filmstrip,
                } => {
                    if let Some(StudioState::VideoTrim(vt)) = &mut self.studio {
                        if vt.seq == seq {
                            vt.loading = false;
                            match duration {
                                Ok(dur) => {
                                    vt.timeline = TimelineRange::new(dur);
                                    vt.error = None;
                                    if let Some((fw, fh, rgba)) = first_frame {
                                        vt.preview_w = fw;
                                        vt.preview_h = fh;
                                        vt.preview_pixels = Some(Pixels::from_rgba(fw, fh, rgba));
                                    }
                                    vt.filmstrip = filmstrip
                                        .into_iter()
                                        .map(|(tw, th, rgba)| Pixels::from_rgba(tw, th, rgba))
                                        .collect();
                                }
                                Err(err) => {
                                    vt.error = Some(err);
                                }
                            }
                            changed = true;
                        }
                    }
                }
                StudioEvent::VideoFrame {
                    seq,
                    frame_seq,
                    result,
                } => {
                    if let Some(StudioState::VideoTrim(vt)) = &mut self.studio {
                        if vt.seq == seq {
                            if frame_seq >= vt.frame_req_seq {
                                vt.frame_in_flight = false;
                            }
                            if let Ok((fw, fh, rgba)) = result {
                                vt.preview_w = fw;
                                vt.preview_h = fh;
                                if let Some(px) = &vt.preview_pixels {
                                    px.set(fw, fh, rgba);
                                } else {
                                    vt.preview_pixels = Some(Pixels::from_rgba(fw, fh, rgba));
                                }
                                changed = true;
                            }
                            if !vt.frame_in_flight {
                                if let Some(ts) = vt.pending_frame_ts.take() {
                                    next_frame_ts = Some(ts);
                                }
                            }
                        }
                    }
                }
                StudioEvent::AudioWaveform { seq, result } => {
                    if let Some(StudioState::AudioTrim(at)) = &mut self.studio {
                        if at.seq == seq {
                            at.loading = false;
                            match result {
                                Ok((dur, peaks)) => {
                                    at.timeline = TimelineRange::new(dur);
                                    at.waveform = peaks;
                                    at.error = None;
                                }
                                Err(err) => {
                                    at.error = Some(err);
                                }
                            }
                            changed = true;
                        }
                    }
                }
            }
        }

        if let Some(ts) = next_frame_ts {
            self.request_video_frame(ts, true);
        }
        changed
    }

    fn cancel_dictation_silent(&mut self) {
        if let Some(d) = self.dictation.take() {
            let recorder = d.recorder;
            self.workers.submit(
                move || {
                    recorder.cancel();
                    Ok(JobOutcome {
                        summary: String::new(),
                        primary_output: None,
                        undo_id: None,
                    })
                },
                |_, _| {},
            );
        }
    }

    fn start_dictation(&mut self, tx: Option<&mut Tx>) {
        if let Err(err) = self
            .ai_pack_registry
            .require_installed(AiPackId::TinyAsrSpeech)
        {
            self.toast_only_mode = true;
            self.active_sub_ring = None;
            self.hovered_slice = None;
            self.bloom.set(0.0);
            self.bulge.set(0.0);
            self.arm_toast(format!("Error: {err}"), None, 0, tx);
            return;
        }

        match DictationRecorder::start() {
            Ok(recorder) => {
                self.active_sub_ring = None;
                self.active_toast = None;
                self.toast_attempt = None;
                self.toast_only_mode = false;
                self.hovered_slice = None;
                self.dictation = Some(ActiveDictation {
                    started_at: self.now,
                    transcribing: false,
                    recorder: Arc::new(recorder),
                });
                self.sync_overlay_size();
                if let Some(tx_ref) = tx {
                    tx_ref.wake_at(self.now + 0.25);
                }
            }
            Err(err) => {
                self.toast_only_mode = true;
                self.arm_toast(format!("Error: {err}"), None, 0, tx);
            }
        }
    }

    fn finish_dictation(&mut self, tx: Option<&mut Tx>) {
        let Some(d) = &mut self.dictation else {
            return;
        };
        if d.transcribing {
            return;
        }
        d.transcribing = true;
        let recorder = Arc::clone(&d.recorder);
        let registry = self.ai_pack_registry.clone();
        let inbox = self.job_inbox.clone();
        let copy_inbox = self.clipboard_copy_inbox.clone();
        let handles = self.handles.clone();

        let job_id = self.workers.submit(
            move || {
                let samples = recorder.stop_and_take_pcm();
                let transcript = transcribe_pcm_with_registry(&samples, &registry)?;
                if transcript.trim().is_empty() {
                    return Ok(JobOutcome {
                        summary: "No speech detected".to_owned(),
                        primary_output: None,
                        undo_id: None,
                    });
                }
                let word_count = transcript.split_whitespace().count();
                if let Ok(mut guard) = copy_inbox.lock() {
                    guard.push(transcript);
                }
                Ok(JobOutcome {
                    summary: format!("Copied dictation ({word_count} words)"),
                    primary_output: None,
                    undo_id: None,
                })
            },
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

        self.active_jobs.push(ActiveJob {
            id: job_id,
            label: "Dictate".to_owned(),
            started_at: self.now,
            interactive: false,
            is_undo: false,
        });
        if let Some(tx_ref) = tx {
            tx_ref.wake_at(self.now + 0.1);
        }
    }

    fn cancel_dictation(&mut self, tx: Option<&mut Tx>) {
        self.cancel_dictation_silent();
        self.toast_only_mode = false;
        self.category = RingCategory::Starter;
        self.hovered_slice = None;
        self.phase = OverlayPhase::Summoned;
        self.bloom.set(1.0);
        self.bulge.set(0.0);
        self.sync_overlay_size();
        if let Some(tx_ref) = tx {
            tx_ref.wake_at(self.now);
        }
    }

    fn submit_slice_job(
        &mut self,
        _idx: usize,
        slice: SliceAction,
        params: ToolParams,
        tx: Option<&mut Tx>,
    ) {
        // Switching to any tool automatically cancels any active interactive screen-grab tool.
        self.cancel_interactive_tool();

        let interactive = dispatch::is_interactive_screen_tool(&slice.kind);
        self.toast_message = format!("Running {}…", slice.label);

        let inputs = self.files.clone();
        let kind = slice.kind.clone();
        let label = slice.label.clone();
        let undo = self.undo_store.clone();
        let inbox = self.job_inbox.clone();
        let copy_inbox = self.clipboard_copy_inbox.clone();
        let handles = self.handles.clone();
        let interactive_slot = self.interactive_slot.clone();
        let ai_packs = self.ai_pack_registry.clone();

        let job_id = self.workers.submit(
            move || {
                let (outcome, explicit_clipboard) = dispatch::execute_slice_with_clipboard(
                    &kind,
                    &inputs,
                    &params,
                    &undo,
                    &interactive_slot,
                    &ai_packs,
                )?;
                if let Some(copy_text) = explicit_clipboard
                    .or_else(|| dispatch::clipboard_text_for_outcome(&kind, &inputs, &outcome))
                {
                    if let Ok(mut guard) = copy_inbox.lock() {
                        guard.push(copy_text);
                    }
                }
                Ok(outcome)
            },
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

        self.active_jobs.push(ActiveJob {
            id: job_id,
            label,
            started_at: self.now,
            interactive,
            is_undo: false,
        });

        if interactive {
            // Hide the radial overlay cleanly so Wayland screen-grab tools (hyprpicker / hyprshot /
            // slurp) never fight the overlay for pointer focus or obscure what the user is picking.
            self.hovered_slice = None;
            self.active_toast = None;
            self.toast_attempt = None;
            self.phase = OverlayPhase::Hidden;
            self.bloom.set(0.0);
            self.bulge.set(0.0);
            if let Ok(guard) = self.handles.lock() {
                if let Some(ring) = &guard.ring {
                    ring.hide();
                }
            }
        } else {
            self.transition(OverlayEvent::StartExecution(job_id), tx);
        }
    }

    fn trigger_slice(&mut self, idx: usize, tx: Option<&mut Tx>) {
        // Any slice trigger cancels a lingering interactive picker/screenshot tool first.
        self.cancel_interactive_tool();

        // Inside a nested tool sub-ring: clicking an option executes immediately.
        if let Some(sub) = self.active_sub_ring.take() {
            if let (Some(opt_slice), Some(opt)) = (sub.slices.get(idx), sub.options.get(idx)) {
                self.hovered_slice = None;
                self.sync_overlay_size();
                let exec_slice = SliceAction {
                    id: opt_slice.id.clone(),
                    label: format!("{} ({})", sub.title, opt_slice.label),
                    icon: opt_slice.icon.clone(),
                    kind: SliceKind::BuiltIn(sub.tool),
                    hotkey_digit: None,
                };
                self.submit_slice_job(sub.parent_slice_idx, exec_slice, opt.params.clone(), tx);
                return;
            }
            // Invalid index: restore sub-ring cleanly.
            self.active_sub_ring = Some(sub);
            return;
        }

        let Some(slice) = self.active_slices().get(idx).cloned() else {
            return;
        };
        match slice.kind {
            SliceKind::BuiltIn(ToolId::StarterClipboard) => {
                let mut tx = tx;
                let opening = self.active_panel != ActivePanel::Clipboard;
                let next = if opening {
                    ActivePanel::Clipboard
                } else {
                    ActivePanel::None
                };
                self.set_active_panel(next, tx.as_deref_mut());
                if opening {
                    Self::request_os_clipboard_capture(tx);
                }
                return;
            }
            SliceKind::BuiltIn(ToolId::StarterSettings) => {
                let next = if self.active_panel == ActivePanel::Settings {
                    ActivePanel::None
                } else {
                    ActivePanel::Settings
                };
                self.set_active_panel(next, tx);
                return;
            }
            SliceKind::BuiltIn(ToolId::StarterDictate) => {
                self.start_dictation(tx);
                return;
            }
            SliceKind::BuiltIn(ToolId::FilePinToShelf) => {
                self.shelf.pin_files(&self.files);
                self.set_active_panel(ActivePanel::Shelf, tx);
                return;
            }
            SliceKind::BuiltIn(tool @ (ToolId::FileMove | ToolId::FileCopy)) => {
                if let Some(tx_ref) = tx {
                    let title = if tool == ToolId::FileMove {
                        "Move files to folder"
                    } else {
                        "Copy files to folder"
                    };
                    let mut opts = FileDialogOptions::new();
                    opts.title = title.to_owned();
                    opts.directory = self
                        .files
                        .first()
                        .and_then(|p| p.parent())
                        .map(PathBuf::from);
                    let slice_clone = slice.clone();
                    tx_ref.open_folder(
                        opts,
                        move |state: &mut AppState, result, tx| match result {
                            Ok(Some(folder)) => {
                                state.submit_slice_job(
                                    idx,
                                    slice_clone,
                                    ToolParams::FileDest { dest_dir: folder },
                                    Some(tx),
                                );
                            }
                            Ok(None) => {
                                state.toast_message = "Folder selection cancelled".to_owned();
                            }
                            Err(err) => {
                                state.toast_message = format!("Folder dialog failed: {err}");
                            }
                        },
                    );
                    return;
                }
            }
            SliceKind::BuiltIn(ToolId::ImageCrop) => {
                self.open_image_crop_studio(idx, slice, tx);
                return;
            }
            SliceKind::BuiltIn(ToolId::VideoTrim) => {
                self.open_video_trim_studio(idx, slice, tx);
                return;
            }
            SliceKind::BuiltIn(ToolId::AudioTrim) => {
                self.open_audio_trim_studio(idx, slice, tx);
                return;
            }
            SliceKind::BuiltIn(tool) => {
                // Parameterized ring actions open as nested radial sub-rings (no modal dialog!).
                if let Some(sub) = sub_ring_for_tool(idx, tool, &slice.label, &self.files) {
                    self.active_sub_ring = Some(sub);
                    self.hovered_slice = None;
                    if matches!(self.phase, OverlayPhase::HoveringSlice(_)) {
                        self.phase = OverlayPhase::Summoned;
                    }
                    self.sync_overlay_size();
                    return;
                }
                // Only freeform text input (FileRename) opens an inline sheet.
                if let Some(default_params) = dispatch::default_params_for_tool(tool, &self.files) {
                    let tp = ToolParamsState::new(idx, tool, slice.label.clone(), default_params);
                    self.tool_params = Some(tp);
                    self.set_active_panel(ActivePanel::ToolParams, tx);
                    return;
                }
            }
            _ => {}
        }

        self.submit_slice_job(idx, slice, ToolParams::Default, tx);
    }

    fn drain_job_completions(&mut self, mut tx: Option<&mut Tx>) -> bool {
        let mut changed = false;
        let pending_copies: Vec<String> = match self.clipboard_copy_inbox.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => Vec::new(),
        };
        for text in pending_copies {
            if let Some(tx_ref) = tx.as_deref_mut() {
                tx_ref.copy(text);
            }
            changed = true;
        }

        let completed: Vec<(JobId, JobStatus)> = match self.job_inbox.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => return changed,
        };
        if completed.is_empty() {
            return changed;
        }
        for (job_id, status) in completed {
            let (was_interactive, was_undo) = self
                .active_jobs
                .iter()
                .find(|j| j.id == job_id)
                .map(|j| (j.interactive, j.is_undo))
                .unwrap_or((false, false));
            self.active_jobs.retain(|j| j.id != job_id);

            match status {
                JobStatus::Running { .. } => {}
                JobStatus::Completed {
                    summary,
                    primary_output,
                    undo_id,
                } => {
                    self.dictation = None;
                    let should_show_toast = was_interactive && self.phase == OverlayPhase::Hidden;
                    if was_undo {
                        // Undo returns cleanly to the ring with a confirmation toast.
                        self.toast_only_mode = false;
                        self.bloom.set(1.0);
                        self.bulge.set(0.0);
                    } else {
                        // Quick-action "Act & Disappear": hide the ring and show only the compact toast pill.
                        self.toast_only_mode = true;
                        self.active_sub_ring = None;
                        self.hovered_slice = None;
                        self.bloom.set(0.0);
                        self.bulge.set(0.0);
                        if should_show_toast {
                            self.phase = OverlayPhase::ToastFeedback(undo_id.unwrap_or(0));
                        }
                    }
                    self.arm_toast(
                        summary,
                        primary_output,
                        undo_id.unwrap_or(0),
                        tx.as_deref_mut(),
                    );
                    if !was_undo && should_show_toast {
                        if let Ok(guard) = self.handles.lock() {
                            if let Some(ring) = &guard.ring {
                                ring.show();
                                ring.request_keys();
                            }
                        }
                    }
                }
                JobStatus::Failed(err) => {
                    self.dictation = None;
                    if dispatch::is_cancelled_error(&err) {
                        if was_interactive && self.phase == OverlayPhase::Hidden {
                            // User cancelled an interactive tool (Screenshot / Color Picker) -> return to ring.
                            self.toast_only_mode = false;
                            self.phase = OverlayPhase::Summoned;
                            self.hovered_slice = None;
                            self.bloom.set(1.0);
                            self.bulge.set(0.0);
                            self.sync_overlay_size();
                            if let Ok(guard) = self.handles.lock() {
                                if let Some(ring) = &guard.ring {
                                    ring.show();
                                    ring.request_keys();
                                }
                            }
                        }
                        continue;
                    }
                    self.toast_only_mode = !was_undo;
                    if was_interactive && self.phase == OverlayPhase::Hidden {
                        self.phase = OverlayPhase::ToastFeedback(0);
                        self.hovered_slice = None;
                        self.bloom.set(0.0);
                        self.bulge.set(0.0);
                        if let Ok(guard) = self.handles.lock() {
                            if let Some(ring) = &guard.ring {
                                ring.show();
                                ring.request_keys();
                            }
                        }
                    }
                    self.arm_toast(format!("Error: {err}"), None, 0, tx.as_deref_mut());
                }
            }
        }
        true
    }

    fn handle_toast_action(&mut self, action: ToastAction, mut tx: Option<&mut Tx>) {
        match action {
            ToastAction::Reveal(_) => {
                if let Some(path) = self.last_output.clone() {
                    if let Some(tx_ref) = tx.as_deref_mut() {
                        let _ = tx_ref.reveal_path(&path);
                    }
                    self.toast_message = format!(
                        "Revealed {}",
                        path.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("output")
                    );
                    // Reveal dismisses the overlay immediately without returning to the ring.
                    self.dismiss(tx);
                    return;
                } else {
                    self.toast_message = "No output file to reveal".to_owned();
                }
                if let Some(toast) = &mut self.active_toast {
                    toast.message = self.toast_message.clone();
                }
            }
            ToastAction::Undo(id) => {
                // Clicking Undo returns cleanly to the ring.
                self.toast_only_mode = false;
                self.bloom.set(1.0);
                self.bulge.set(0.0);
                if id == 0 {
                    self.toast_message = "Nothing to undo".to_owned();
                    self.toast_attempt = None;
                    self.active_toast = None;
                    self.sync_overlay_size();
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
                            format!("Undid ({} already missing)", report.already_missing.len())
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
                self.active_toast = None;
                self.active_jobs.push(ActiveJob {
                    id: job_id,
                    label: "Undo".to_owned(),
                    started_at: self.now,
                    interactive: false,
                    is_undo: true,
                });
                self.sync_overlay_size();
                self.transition(OverlayEvent::StartExecution(job_id), tx);
            }
        }
    }

    fn handle_clipboard_action(&mut self, action: ClipboardPanelAction, tx: Option<&mut Tx>) {
        match action {
            ClipboardPanelAction::TogglePin(id) => {
                self.clipboard.toggle_pin(id);
                self.persist_clipboard_async();
            }
            ClipboardPanelAction::Copy(id) => {
                if let Some(entry) = self
                    .clipboard
                    .entries()
                    .iter()
                    .find(|e| e.id == id)
                    .cloned()
                {
                    if let Some(tx_ref) = tx {
                        tx_ref.copy(entry.content.clone());
                    }
                    self.clipboard
                        .push(entry.kind, entry.content.clone(), unix_now_secs());
                    self.persist_clipboard_async();
                    self.toast_message = format!("Copied: {}", entry.content);
                }
            }
            ClipboardPanelAction::ToggleWatch => {
                self.clipboard_watch_enabled = !self.clipboard_watch_enabled;
                if self.clipboard_watch_enabled {
                    self.next_clipboard_poll = 0.0;
                    if let Some(tx_ref) = tx {
                        tx_ref.wake_at(self.now);
                    }
                }
            }
            ClipboardPanelAction::Capture => {
                Self::request_os_clipboard_capture(tx);
            }
            ClipboardPanelAction::Close => {
                self.set_active_panel(ActivePanel::None, tx);
            }
        }
    }

    fn handle_settings_action(&mut self, action: SettingsPanelAction, tx: Option<&mut Tx>) {
        match action {
            SettingsPanelAction::SelectTab(tab) => {
                self.shortcut_capture = ShortcutCaptureState::Idle;
                self.hovered_position = None;
                self.settings_tab = tab;
                if tab == SettingsTab::AiPacks {
                    self.refresh_ai_pack_statuses();
                }
            }
            SettingsPanelAction::SetStyle(style) => {
                self.look.style = style;
                self.persist_rings_config_async();
            }
            SettingsPanelAction::SetMaterial(material) => {
                self.look.material = material;
                self.sync_overlay_backdrop();
                self.persist_rings_config_async();
            }
            SettingsPanelAction::SetAccent(accent) => {
                self.look.accent = accent;
                self.persist_rings_config_async();
            }
            SettingsPanelAction::SetPosition(position) => {
                self.config.position = position;
                self.sync_overlay_size();
                self.persist_rings_config_async();
            }
            SettingsPanelAction::HoverPosition(position) => {
                self.hovered_position = position;
            }
            SettingsPanelAction::ToggleRecordShortcut => {
                if matches!(
                    self.shortcut_capture,
                    ShortcutCaptureState::Listening { .. }
                ) {
                    self.shortcut_capture = ShortcutCaptureState::Idle;
                } else {
                    self.shortcut_capture = ShortcutCaptureState::Listening {
                        held_mods: Vec::new(),
                        hint: None,
                    };
                    if let Ok(guard) = self.handles.lock() {
                        if let Some(ring) = &guard.ring {
                            ring.request_keys();
                        }
                    }
                }
            }
            SettingsPanelAction::OpenSliceEditor => {
                self.active_panel = ActivePanel::SliceEditor;
                self.sync_overlay_size();
            }
            SettingsPanelAction::OpenAiPacks => {
                self.refresh_ai_pack_statuses();
                self.active_panel = ActivePanel::AiPacks;
                self.sync_overlay_size();
            }
            SettingsPanelAction::ToggleAutoCheckUpdates => {
                self.config.auto_check_updates = !self.config.auto_check_updates;
                self.persist_rings_config_async();
            }
            SettingsPanelAction::CheckForUpdates => {
                self.start_update_check();
            }
            SettingsPanelAction::InstallUpdate => {
                self.start_update_install();
            }
            SettingsPanelAction::OpenReleaseUrl => {
                if let UpdateUiState::PackageManaged { url, .. } = &self.update_state {
                    self.open_url_async(url.clone());
                } else if let UpdateUiState::Available(rel) = &self.update_state {
                    self.open_url_async(rel.html_url.clone());
                }
            }
            SettingsPanelAction::Close => {
                self.shortcut_capture = ShortcutCaptureState::Idle;
                self.hovered_position = None;
                self.set_active_panel(ActivePanel::None, tx);
            }
        }
    }

    fn start_apply_recorded_shortcut(&mut self, normalized: String) {
        self.shortcut_capture = ShortcutCaptureState::Applying;
        let inbox = self.shortcut_inbox.clone();
        let handles = self.handles.clone();

        self.workers.submit(
            move || {
                let res = apply_system_shortcut(&normalized, None);
                if let Ok(mut guard) = inbox.lock() {
                    guard.push((normalized, res));
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_shortcut_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    fn drain_shortcut_results(&mut self) -> bool {
        let results: Vec<(String, Result<ShortcutApplyResult, ShortcutError>)> =
            match self.shortcut_inbox.lock() {
                Ok(mut guard) => std::mem::take(&mut *guard),
                Err(_) => return false,
            };
        if results.is_empty() {
            return false;
        }
        for (normalized, res) in results {
            match res {
                Ok(ShortcutApplyResult::AppliedLive) => {
                    self.config.summon_shortcut = normalized;
                    self.persist_rings_config_async();
                    self.shortcut_capture = ShortcutCaptureState::Saved {
                        note: "Applied live".to_owned(),
                    };
                }
                Ok(ShortcutApplyResult::SavedRestartRequired) => {
                    self.config.summon_shortcut = normalized;
                    self.persist_rings_config_async();
                    self.shortcut_capture = ShortcutCaptureState::Saved {
                        note: "Saved · restart to apply".to_owned(),
                    };
                }
                Err(err) => {
                    self.shortcut_capture = ShortcutCaptureState::Conflict(err.to_string());
                }
            }
        }
        true
    }

    fn update_auth_token() -> Option<String> {
        std::env::var("RUNERING_UPDATE_TOKEN")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| {
                std::env::var("GH_TOKEN")
                    .ok()
                    .filter(|v| !v.trim().is_empty())
            })
    }

    fn start_update_check(&mut self) {
        if matches!(
            self.update_state,
            UpdateUiState::Checking | UpdateUiState::Installing { .. }
        ) {
            return;
        }
        self.update_state = UpdateUiState::Checking;
        let inbox = self.update_inbox.clone();
        let handles = self.handles.clone();
        let token = Self::update_auth_token();
        let current = env!("CARGO_PKG_VERSION").to_owned();

        self.workers.submit(
            move || {
                let next = match check_for_update(DEFAULT_GITHUB_REPO, &current, token.as_deref()) {
                    Ok(UpdateCheckResult::UpToDate { .. }) => UpdateUiState::UpToDate,
                    Ok(UpdateCheckResult::UpdateAvailable(rel)) => UpdateUiState::Available(rel),
                    Err(err) => UpdateUiState::Error(err.to_string()),
                };
                if let Ok(mut guard) = inbox.lock() {
                    guard.push(next);
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_update_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    fn start_update_install(&mut self) {
        let UpdateUiState::Available(release) = self.update_state.clone() else {
            return;
        };
        self.update_state = UpdateUiState::Installing {
            downloaded: 0,
            total: None,
        };
        let inbox = self.update_inbox.clone();
        let handles = self.handles.clone();
        let token = Self::update_auth_token();

        self.workers.submit(
            move || {
                let progress_inbox = inbox.clone();
                let progress_handles = handles.clone();
                let next = match std::env::current_exe() {
                    Ok(current_exe) => match download_and_apply_update_with_progress(
                        &release,
                        &current_exe,
                        token.as_deref(),
                        move |downloaded, total| {
                            if let Ok(mut guard) = progress_inbox.lock() {
                                guard.push(UpdateUiState::Installing { downloaded, total });
                            }
                            if let Ok(guard) = progress_handles.lock() {
                                if let Some(ring) = &guard.ring {
                                    ring.update(|state, _tx| {
                                        state.drain_update_results();
                                    });
                                }
                            }
                        },
                    ) {
                        Ok(ApplyOutcome::Applied { version, .. }) => {
                            UpdateUiState::Installed { version }
                        }
                        Ok(ApplyOutcome::PackageManaged {
                            version, html_url, ..
                        }) => UpdateUiState::PackageManaged {
                            version,
                            url: html_url,
                        },
                        Err(err) => UpdateUiState::Error(err.to_string()),
                    },
                    Err(err) => UpdateUiState::Error(format!("Cannot locate executable: {err}")),
                };
                if let Ok(mut guard) = inbox.lock() {
                    guard.push(next);
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_update_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    fn drain_update_results(&mut self) -> bool {
        let results: Vec<UpdateUiState> = match self.update_inbox.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => return false,
        };
        if results.is_empty() {
            return false;
        }
        for state in results {
            self.update_state = state;
        }
        true
    }

    fn refresh_ai_pack_statuses(&mut self) {
        for spec in AiPackRegistry::catalog() {
            if matches!(
                self.ai_pack_statuses.get(&spec.id),
                Some(AiPackUiStatus::Downloading { .. })
            ) {
                continue;
            }
            let status = match self.ai_pack_registry.status(spec.id) {
                AiPackStatus::NotInstalled => AiPackUiStatus::Idle,
                AiPackStatus::Installed { bytes } => AiPackUiStatus::Installed(bytes),
            };
            self.ai_pack_statuses.insert(spec.id, status);
        }
    }

    fn drain_ai_pack_results(&mut self) -> bool {
        let results: Vec<(AiPackId, AiPackUiStatus)> = match self.ai_pack_inbox.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => return false,
        };
        if results.is_empty() {
            return false;
        }
        for (id, status) in results {
            self.ai_pack_statuses.insert(id, status);
        }
        true
    }

    fn handle_ai_packs_action(&mut self, action: AiPacksPanelAction) {
        match action {
            AiPacksPanelAction::Download(id) => {
                if matches!(
                    self.ai_pack_statuses.get(&id),
                    Some(AiPackUiStatus::Downloading { .. })
                ) {
                    return;
                }
                self.ai_pack_statuses.insert(
                    id,
                    AiPackUiStatus::Downloading {
                        downloaded: 0,
                        total: None,
                    },
                );
                let registry = self.ai_pack_registry.clone();
                let inbox = self.ai_pack_inbox.clone();
                let handles = self.handles.clone();
                self.workers.submit(
                    move || {
                        let progress_inbox = inbox.clone();
                        let progress_handles = handles.clone();
                        let next = match registry.download_pack_with_progress(
                            id,
                            move |downloaded, total| {
                                if let Ok(mut guard) = progress_inbox.lock() {
                                    guard.push((
                                        id,
                                        AiPackUiStatus::Downloading { downloaded, total },
                                    ));
                                }
                                if let Ok(guard) = progress_handles.lock() {
                                    if let Some(ring) = &guard.ring {
                                        ring.update(|state, _tx| {
                                            state.drain_ai_pack_results();
                                        });
                                    }
                                }
                            },
                        ) {
                            Ok(path) => {
                                let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                                AiPackUiStatus::Installed(bytes)
                            }
                            Err(err) => AiPackUiStatus::Error(err.to_string()),
                        };
                        if let Ok(mut guard) = inbox.lock() {
                            guard.push((id, next));
                        }
                        if let Ok(guard) = handles.lock() {
                            if let Some(ring) = &guard.ring {
                                ring.update(|state, _tx| {
                                    state.drain_ai_pack_results();
                                });
                            }
                        }
                        Ok(JobOutcome {
                            summary: String::new(),
                            primary_output: None,
                            undo_id: None,
                        })
                    },
                    |_, _| {},
                );
            }
            AiPacksPanelAction::Remove(id) => {
                let registry = self.ai_pack_registry.clone();
                let inbox = self.ai_pack_inbox.clone();
                let handles = self.handles.clone();
                self.workers.submit(
                    move || {
                        let next = match registry.remove_pack(id) {
                            Ok(_) => AiPackUiStatus::Idle,
                            Err(err) => AiPackUiStatus::Error(err.to_string()),
                        };
                        if let Ok(mut guard) = inbox.lock() {
                            guard.push((id, next));
                        }
                        if let Ok(guard) = handles.lock() {
                            if let Some(ring) = &guard.ring {
                                ring.update(|state, _tx| {
                                    state.drain_ai_pack_results();
                                });
                            }
                        }
                        Ok(JobOutcome {
                            summary: String::new(),
                            primary_output: None,
                            undo_id: None,
                        })
                    },
                    |_, _| {},
                );
            }
            AiPacksPanelAction::BackToSettings => {
                self.active_panel = ActivePanel::Settings;
                self.sync_overlay_size();
            }
            AiPacksPanelAction::Close => {
                self.set_active_panel(ActivePanel::None, None);
            }
        }
    }

    fn open_url_async(&self, url: String) {
        self.workers.submit(
            move || {
                let opener = if cfg!(target_os = "macos") {
                    "open"
                } else if cfg!(target_os = "windows") {
                    "cmd"
                } else {
                    "xdg-open"
                };
                let mut cmd = std::process::Command::new(opener);
                if cfg!(target_os = "windows") {
                    cmd.args(["/C", "start", "", &url]);
                } else {
                    cmd.arg(&url);
                }
                let _ = cmd.spawn();
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    fn handle_slice_editor_action(&mut self, action: SliceEditorAction) {
        let cat = self.slice_editor.category;
        match action {
            SliceEditorAction::SelectCategory(next_cat) => {
                self.slice_editor.category = next_cat;
                self.sync_overlay_size();
            }
            SliceEditorAction::MoveUp(idx) => {
                if idx > 0 && self.config.move_slice(cat, idx, idx - 1) {
                    self.persist_rings_config_async();
                }
            }
            SliceEditorAction::MoveDown(idx) => {
                let len = self.config.slices_for(cat).len();
                if idx + 1 < len && self.config.move_slice(cat, idx, idx + 1) {
                    self.persist_rings_config_async();
                }
            }
            SliceEditorAction::Remove(idx) => {
                if self.config.remove_slice(cat, idx) {
                    self.persist_rings_config_async();
                    self.sync_overlay_size();
                }
            }
            SliceEditorAction::SelectIcon(icon_idx) => {
                if icon_idx < SLICE_ICON_PRESETS.len() {
                    self.slice_editor.selected_icon = icon_idx;
                }
            }
            SliceEditorAction::AddAndSave => {
                let label = self.slice_editor.label_edit.text.trim().to_owned();
                let raw_cmd = self.slice_editor.cmd_edit.text.trim().to_owned();
                if label.is_empty() || raw_cmd.is_empty() {
                    self.toast_message = "Enter both label and command".to_owned();
                    return;
                }
                let mut parts = raw_cmd.split_whitespace();
                let Some(cmd) = parts.next().map(str::to_owned) else {
                    return;
                };
                let args: Vec<String> = parts.map(str::to_owned).collect();
                let icon = SLICE_ICON_PRESETS
                    .get(self.slice_editor.selected_icon)
                    .copied()
                    .unwrap_or("terminal")
                    .to_owned();
                let slug: String = label
                    .to_ascii_lowercase()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect();
                let id = format!("custom-{slug}-{}", self.config.slices_for(cat).len() + 1);
                let slice = SliceAction {
                    id,
                    label: label.clone(),
                    icon,
                    kind: SliceKind::ShellCommand { cmd, args },
                    hotkey_digit: None,
                };
                self.config.add_slice(cat, slice);
                self.slice_editor.label_edit = TextEdit::new("");
                self.slice_editor.cmd_edit = TextEdit::new("");
                self.persist_rings_config_async();
                self.sync_overlay_size();
                self.toast_message = format!("Added slice '{label}'");
            }
            SliceEditorAction::BackToSettings => {
                self.active_panel = ActivePanel::Settings;
                self.sync_overlay_size();
            }
            SliceEditorAction::Close => {
                self.set_active_panel(ActivePanel::None, None);
            }
        }
    }

    fn handle_tool_params_action(&mut self, action: ToolParamsAction, tx: Option<&mut Tx>) {
        match action {
            ToolParamsAction::SetQuality(quality) => {
                if let Some(tp) = &mut self.tool_params {
                    tp.params = ToolParams::ImageCompress { quality };
                }
                self.request_compress_estimate(quality);
            }
            ToolParamsAction::SetResize(width, height) => {
                if let Some(tp) = &mut self.tool_params {
                    tp.params = ToolParams::ImageResize { width, height };
                }
            }
            ToolParamsAction::SetImageFormat(target) => {
                if let Some(tp) = &mut self.tool_params {
                    tp.params = ToolParams::ImageConvert { target };
                }
            }
            ToolParamsAction::SetVideoCrf(crf) => {
                if let Some(tp) = &mut self.tool_params {
                    tp.params = ToolParams::VideoCompress { crf };
                }
            }
            ToolParamsAction::SetTrimDuration(duration_secs) => {
                if let Some(tp) = &mut self.tool_params {
                    tp.params = ToolParams::MediaTrim {
                        start_secs: 0.0,
                        duration_secs,
                    };
                }
            }
            ToolParamsAction::SetSpeed(factor) => {
                if let Some(tp) = &mut self.tool_params {
                    tp.params = ToolParams::MediaSpeed { factor };
                }
            }
            ToolParamsAction::SetAudioFormat(format) => {
                if let Some(tp) = &mut self.tool_params {
                    tp.params = ToolParams::AudioFormat { format };
                }
            }
            ToolParamsAction::Cancel => {
                self.tool_params = None;
                self.set_active_panel(ActivePanel::None, tx);
            }
            ToolParamsAction::Run => {
                let mut tx = tx;
                let Some(tp) = self.tool_params.take() else {
                    self.set_active_panel(ActivePanel::None, tx);
                    return;
                };
                self.set_active_panel(ActivePanel::None, tx.as_deref_mut());
                let params = if tp.tool == ToolId::FileRename {
                    ToolParams::FileRename {
                        new_name: tp.rename_edit.text.clone(),
                    }
                } else {
                    tp.params
                };
                let slice = self
                    .active_slices()
                    .get(tp.slice_idx)
                    .cloned()
                    .unwrap_or_else(|| SliceAction {
                        id: "tool-params-exec".to_owned(),
                        label: tp.label,
                        icon: String::new(),
                        kind: SliceKind::BuiltIn(tp.tool),
                        hotkey_digit: None,
                    });
                self.submit_slice_job(tp.slice_idx, slice, params, tx);
            }
        }
    }

    fn handle_shelf_action(&mut self, action: ShelfPanelAction) {
        match action {
            ShelfPanelAction::Remove(idx) => {
                self.shelf.remove(idx);
                self.sync_overlay_size();
            }
            ShelfPanelAction::ClearAll => {
                self.shelf.clear();
                self.sync_overlay_size();
            }
            ShelfPanelAction::Close => {
                self.set_active_panel(ActivePanel::None, None);
            }
        }
    }

    fn cycle_style(&mut self) {
        self.look.style = self.look.style.next();
        self.persist_rings_config_async();
    }

    fn cycle_material(&mut self) {
        self.look.material = self.look.material.next();
        self.sync_overlay_backdrop();
        self.persist_rings_config_async();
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

fn held_mod_keycaps(mods: rune::Mods) -> Vec<String> {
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

fn recorded_shortcut_from_key_event(ev: &KeyEvent) -> Option<Result<String, &'static str>> {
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

fn on_key(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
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

fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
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

const SCREEN_ANCHOR_MARGIN: f32 = 24.0;
const FALLBACK_CENTER_TOP_MARGIN: f32 = 140.0;

/// Compute the native overlay placement for the selected screen anchor.
fn overlay_placement_for(
    position: ScreenPosition,
    overlay_size: (f32, f32),
    display_logical_height: Option<f32>,
) -> OverlayPlacement {
    match position {
        ScreenPosition::TopLeft => OverlayPlacement::Edge {
            edge: ScreenEdge::Top,
            margin: SCREEN_ANCHOR_MARGIN,
            align: Align::Start,
            inset: SCREEN_ANCHOR_MARGIN,
        },
        ScreenPosition::TopRight => OverlayPlacement::Edge {
            edge: ScreenEdge::Top,
            margin: SCREEN_ANCHOR_MARGIN,
            align: Align::End,
            inset: SCREEN_ANCHOR_MARGIN,
        },
        ScreenPosition::BottomLeft => OverlayPlacement::Edge {
            edge: ScreenEdge::Bottom,
            margin: SCREEN_ANCHOR_MARGIN,
            align: Align::Start,
            inset: SCREEN_ANCHOR_MARGIN,
        },
        ScreenPosition::BottomRight => OverlayPlacement::Edge {
            edge: ScreenEdge::Bottom,
            margin: SCREEN_ANCHOR_MARGIN,
            align: Align::End,
            inset: SCREEN_ANCHOR_MARGIN,
        },
        ScreenPosition::Center => {
            let margin = match display_logical_height {
                Some(dh) if dh > overlay_size.1 => {
                    ((dh - overlay_size.1) * 0.5).max(SCREEN_ANCHOR_MARGIN)
                }
                _ => FALLBACK_CENTER_TOP_MARGIN,
            };
            OverlayPlacement::Edge {
                edge: ScreenEdge::Top,
                margin,
                align: Align::Center,
                inset: 0.0,
            }
        }
    }
}

fn on_displays(s: &mut AppState, _ev: &DisplayEvent, displays: &[Display], _tx: &mut Tx) {
    let target = displays
        .iter()
        .find(|d| d.primary)
        .or_else(|| displays.first());
    if let Some(d) = target {
        let scale = (d.scale as f32).max(1.0);
        let (_, (_, work_h_px)) = d.work_area();
        let raw_h = if work_h_px > 0 { work_h_px } else { d.size.1 };
        let logical_h = raw_h as f32 / scale;
        if logical_h.is_finite() && logical_h > 0.0 {
            s.display_logical_height = Some(logical_h);
            s.sync_overlay_size();
        }
    }
}

fn on_global_summon(s: &mut AppState, tx: &mut Tx) {
    if s.cursor_ipc_enabled {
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
    }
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

fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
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
                    AccentColor::White,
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
                    AccentColor::White,
                    RingCategory::Images,
                    Some(2),
                );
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
                    AccentColor::White,
                    RingCategory::Images,
                    Some(1),
                );
            }),
            ("solid", |s| {
                configure_scene(
                    s,
                    RingStyle::Ring,
                    RingMaterial::Solid,
                    AccentColor::White,
                    RingCategory::Files,
                    Some(0),
                );
            }),
            ("toast", |s| {
                configure_scene(
                    s,
                    RingStyle::Ring,
                    RingMaterial::Frosted,
                    AccentColor::White,
                    RingCategory::Images,
                    Some(1),
                );
                s.phase = OverlayPhase::ToastFeedback(1);
                s.last_output = Some(PathBuf::from(
                    "/home/abdelilah/Pictures/runering-1735412345678.png",
                ));
                s.toast_message =
                    "Saved screenshot /home/abdelilah/Pictures/runering-1735412345678.png"
                        .to_owned();
            }),
            ("toast-only", |s| {
                configure_scene(
                    s,
                    RingStyle::Ring,
                    RingMaterial::Frosted,
                    AccentColor::White,
                    RingCategory::Images,
                    None,
                );
                s.toast_only_mode = true;
                s.phase = OverlayPhase::ToastFeedback(1);
                s.last_output = Some(PathBuf::from(
                    "/home/abdelilah/Pictures/runering-1735412345678.png",
                ));
                s.toast_message = "Compressed · -58%".to_owned();
                s.active_toast = Some(ActiveToast {
                    undo_id: 1,
                    message: s.toast_message.clone(),
                    has_output: true,
                });
            }),
            ("bloom", |s| {
                configure_scene(
                    s,
                    RingStyle::Glass,
                    RingMaterial::Frosted,
                    AccentColor::White,
                    RingCategory::Images,
                    Some(1),
                );
                s.bloom.set(0.16);
                s.bloom.animate_to(1.0, Spring::new(0.32, 0.14), 0.0);
                s.bulge.set(0.0);
                s.bulge.animate_to(1.0, Spring::new(0.24, 0.16), 0.0);
            }),
            ("drop-target", |s| {
                configure_scene(
                    s,
                    RingStyle::Glass,
                    RingMaterial::Frosted,
                    AccentColor::White,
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
                    AccentColor::White,
                    RingCategory::Pdf,
                    Some(0),
                );
            }),
            ("video", |s| {
                configure_scene(
                    s,
                    RingStyle::Glass,
                    RingMaterial::Frosted,
                    AccentColor::White,
                    RingCategory::Video,
                    Some(1),
                );
            }),
            ("audio", |s| {
                configure_scene(
                    s,
                    RingStyle::Mono,
                    RingMaterial::Solid,
                    AccentColor::White,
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
                    AccentColor::White,
                    RingCategory::Starter,
                    None,
                );
                s.clipboard = sample_clipboard_history();
                s.clipboard_watch_enabled = true;
                s.active_panel = ActivePanel::Clipboard;
            }),
            ("settings", |s| {
                configure_scene(
                    s,
                    RingStyle::Glass,
                    RingMaterial::Frosted,
                    AccentColor::White,
                    RingCategory::Starter,
                    None,
                );
                s.active_panel = ActivePanel::Settings;
            }),
            ("settings-update", |s| {
                configure_scene(
                    s,
                    RingStyle::Glass,
                    RingMaterial::Frosted,
                    AccentColor::White,
                    RingCategory::Starter,
                    None,
                );
                s.config.auto_check_updates = true;
                s.update_state = UpdateUiState::Available(ReleaseInfo {
                    version: "0.2.0".to_owned(),
                    tag: "v0.2.0".to_owned(),
                    html_url: "https://github.com/AbdelilahOu/RuneRing/releases/tag/v0.2.0"
                        .to_owned(),
                    asset_name: "runering-linux-x86_64.tar.gz".to_owned(),
                    asset_url: "https://github.com/AbdelilahOu/RuneRing/releases/download/v0.2.0/runering-linux-x86_64.tar.gz"
                        .to_owned(),
                    checksums_url: Some(
                        "https://github.com/AbdelilahOu/RuneRing/releases/download/v0.2.0/SHA256SUMS.txt"
                            .to_owned(),
                    ),
                    release_notes: "Cross-platform verified auto-updater.".to_owned(),
                });
                s.active_panel = ActivePanel::Settings;
            }),
            ("slice-editor", |s| {
                configure_scene(
                    s,
                    RingStyle::Glass,
                    RingMaterial::Frosted,
                    AccentColor::White,
                    RingCategory::Files,
                    None,
                );
                s.slice_editor = SliceEditorState {
                    category: RingCategory::Files,
                    label_edit: TextEdit::new("Open in Code"),
                    cmd_edit: TextEdit::new("code {path}"),
                    selected_icon: 0,
                };
                s.active_panel = ActivePanel::SliceEditor;
            }),
            ("shelf", |s| {
                configure_scene(
                    s,
                    RingStyle::Ring,
                    RingMaterial::Frosted,
                    AccentColor::White,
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
            ("tool-params", |s| {
                configure_scene(
                    s,
                    RingStyle::Glass,
                    RingMaterial::Frosted,
                    AccentColor::White,
                    RingCategory::Images,
                    None,
                );
                s.files = vec![PathBuf::from(
                    "/home/abdelilah/Pictures/vacation_sunset.png",
                )];
                let mut tp = ToolParamsState::new(
                    1,
                    ToolId::ImageCompress,
                    "Compress".to_owned(),
                    ToolParams::ImageCompress { quality: 85 },
                );
                tp.original_bytes = Some(346_112);
                tp.estimated_bytes = Some(145_408);
                tp.estimating = false;
                s.tool_params = Some(tp);
                s.active_panel = ActivePanel::ToolParams;
            }),
            ("ai-packs", |s| {
                configure_scene(
                    s,
                    RingStyle::Glass,
                    RingMaterial::Frosted,
                    AccentColor::White,
                    RingCategory::Images,
                    None,
                );
                s.ai_pack_statuses.insert(
                    AiPackId::BackgroundRemoval,
                    AiPackUiStatus::Installed(184_549_376),
                );
                s.ai_pack_statuses
                    .insert(AiPackId::PdfOcr, AiPackUiStatus::Idle);
                s.ai_pack_statuses
                    .insert(AiPackId::ShareSafelyPii, AiPackUiStatus::Idle);
                s.ai_pack_statuses
                    .insert(AiPackId::TinyAsrSpeech, AiPackUiStatus::Idle);
                s.active_panel = ActivePanel::AiPacks;
            }),
        ],
        on_key: Some(on_key),
        poll: Some(poll),
        families: native_font_families(),
        ..AppSpec::new(
            "RuneRing",
            (CANVAS_SIZE, CANVAS_SIZE),
            AppState::default,
            view,
        )
    }
}

const fn native_font_families() -> (&'static str, &'static str) {
    #[cfg(target_os = "macos")]
    {
        ("SF Pro Text", "SF Mono")
    }
    #[cfg(target_os = "windows")]
    {
        ("Segoe UI", "Cascadia Mono")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        ("Adwaita Sans", "Adwaita Mono")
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

#[derive(Clone, Debug, PartialEq, Eq)]
enum LaunchMode {
    Headless,
    Daemon,
    Interactive { paths: Vec<PathBuf> },
}

fn parse_launch_mode(args: &[String]) -> LaunchMode {
    if is_headless_invocation(args) {
        return LaunchMode::Headless;
    }
    if args
        .iter()
        .skip(1)
        .any(|a| matches!(a.as_str(), "--daemon" | "--background"))
    {
        return LaunchMode::Daemon;
    }
    if let Some(paths) = parse_summon_args(args) {
        return LaunchMode::Interactive { paths };
    }
    let paths = args
        .iter()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .map(PathBuf::from)
        .collect();
    LaunchMode::Interactive { paths }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bridge = default_bridge();

    let initial_summon = match parse_launch_mode(&args) {
        // Headless mode (--snap / --tree / --strip / ...): no daemon socket, no tray, no compositor required.
        LaunchMode::Headless => {
            App::new(app_spec())
                .compositor(RadialCompositor::default())
                .run();
            return;
        }
        // Background daemon mode (`--daemon` / `--background`): start hidden in the tray.
        LaunchMode::Daemon => None,
        // Interactive launch or `--summon`: forward to an existing daemon if one is running;
        // otherwise start the daemon and immediately open the ring.
        LaunchMode::Interactive { paths } => {
            let cursor = bridge.query_cursor().ok().flatten();
            let req = SummonRequest { paths, cursor };
            let socket = bridge.default_socket_path();
            if SummonIpc::send(&socket, &req).is_ok() {
                println!("Sent summon request to {}", socket.display());
                return;
            }
            Some(req)
        }
    };

    // Live desktop mode: windowless tray daemon + transparent radial overlay + global shortcuts + Unix IPC.
    let handles = Arc::new(Mutex::new(OverlayHandles::default()));
    let mut overlay_state = AppState::default();
    if let Some(warn) = &overlay_state.config_warning {
        eprintln!("runering-app: {warn}");
    }
    let shortcut = normalize_shortcut(&overlay_state.config.summon_shortcut)
        .unwrap_or_else(|| "alt+space".to_owned());
    overlay_state.handles = handles.clone();
    overlay_state.phase = OverlayPhase::Hidden;
    overlay_state.hovered_slice = None;
    overlay_state.bloom.set(0.0);

    let mut app = App::new(app_spec())
        .app_id("dev.runering.app")
        .keep_running()
        .windowless()
        .global_shortcut_named(
            &shortcut,
            "runering-summon",
            "Summon RuneRing radial menu",
            on_global_summon,
        )
        .global_double_press(DoublePress::new(ShortcutModifier::Alt), on_global_summon);

    let initial_backdrop = desired_window_backdrop(overlay_state.look.material);
    let initial_placement = overlay_state.desired_overlay_placement();
    let overlay = app.overlay(
        OverlaySpec::new("runering", (CANVAS_SIZE, CANVAS_SIZE), view)
            .options(OverlayOptions {
                display: DisplayTarget::UnderPointer,
                placement: Some(initial_placement),
                follow_pointer: false,
                input: OverlayInput::All,
                level: OverlayLevel::AboveOverlays,
                keys: KeyPolicy::OnDemand,
                prewarm: true,
                ..Default::default()
            })
            .window_backdrop(initial_backdrop)
            .modifier_keys()
            .on_displays(on_displays)
            .on_key(on_key)
            .poll(poll)
            .compositor(RadialCompositor::default()),
        overlay_state,
    );

    handles.lock().unwrap().ring = Some(overlay.clone());

    // Trigger one background update check on live startup if enabled in rings.toml.
    overlay.update(|state, _tx| {
        if !state.headless && state.config.auto_check_updates {
            state.start_update_check();
        }
    });

    // Interactive launches (app launcher click or `--summon` cold start) open the ring immediately.
    if let Some(req) = initial_summon {
        overlay.update(move |state, tx| {
            state.summon_with(req, Some(tx));
        });
    }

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
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99,
            0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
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

        // ActivePanel::Shelf -> scales with pinned file count and clamps to [240, 460].
        state.active_panel = ActivePanel::Shelf;
        state.shelf.clear();
        assert_eq!(state.desired_overlay_size(), (456.0, 240.0));
        state.shelf.pin_files(&[
            PathBuf::from("/tmp/a.png"),
            PathBuf::from("/tmp/b.pdf"),
            PathBuf::from("/tmp/c.txt"),
        ]);
        assert_eq!(state.desired_overlay_size(), (456.0, 343.0));
        state.shelf.pin_files(&[
            PathBuf::from("/tmp/d.txt"),
            PathBuf::from("/tmp/e.txt"),
            PathBuf::from("/tmp/f.txt"),
            PathBuf::from("/tmp/g.txt"),
        ]);
        assert_eq!(state.desired_overlay_size(), (456.0, 460.0));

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
        let sub = sub_ring_for_tool(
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
    }
}
