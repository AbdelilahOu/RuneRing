use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rune::{
    col, el, row, text, Color, Cursor, Cx, DragItem, DragOutcome, El, OverlayHandle, Pixels,
    SurfaceFit, Tx,
};
use runering_core::LookConfig;
use runering_workers::tools::images::decode_image_preview_rgba;
use runering_workers::{JobOutcome, WorkerPool};

use crate::ring::accent_to_color;
use crate::ui::theme::{badge, body_semibold, caption, RADIUS_PILL};

/// Frameless fanned floating stack size when collapsed at the screen edge.
pub const PIN_BOX_COLLAPSED_SIZE: (f32, f32) = (156.0, 140.0);
/// Compact Luma Ring-style 2-column frosted card width when expanded.
pub const PIN_BOX_EXPANDED_WIDTH: f32 = 264.0;
/// Hover-leave grace period before collapsing the expanded shelf back into the fanned stack.
pub const PIN_BOX_COLLAPSE_DELAY_SECS: f64 = 0.35;
/// Maximum thumbnail decode dimension (square pixels, Lanczos3 downscaled off UI thread).
pub const PIN_THUMB_MAX_PX: u32 = 200;
/// Maximum items shown per page in the 2-column expanded grid (3 rows x 2 columns).
pub const PIN_ITEMS_PER_PAGE: usize = 6;

// Luma Ring-inspired crisp frosted-pearl surface tokens for the floating Float / Pin stack.
const PEARL_SHEET_BG: Color = Color {
    r: 0.92,
    g: 0.935,
    b: 0.96,
    a: 0.95,
};
const PEARL_SHEET_BORDER: Color = Color {
    r: 0.06,
    g: 0.08,
    b: 0.12,
    a: 0.10,
};
const PEARL_CONTROL_BG: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 0.88,
};
const PEARL_CONTROL_BORDER: Color = Color {
    r: 0.06,
    g: 0.08,
    b: 0.12,
    a: 0.12,
};
const PEARL_INK_PRIMARY: Color = Color {
    r: 0.015,
    g: 0.017,
    b: 0.022,
    a: 0.94,
};
const PEARL_INK_SECONDARY: Color = Color {
    r: 0.04,
    g: 0.045,
    b: 0.055,
    a: 0.62,
};
const PEARL_TILE_SURFACE: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 0.78,
};
const LUMA_SHADOW_SOFT: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.22,
};
const LUMA_SHADOW_FRONT: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.30,
};
const LUMA_ACCENT_BLUE: Color = Color {
    r: 0.012,
    g: 0.24,
    b: 0.96,
    a: 1.0,
};

/// Shared inbox delivering decoded RGBA image thumbnails from `WorkerPool` back to UI state.
pub type ThumbnailInbox = Arc<Mutex<Vec<(PathBuf, u32, u32, Vec<u8>)>>>;

/// State for both the persistent Floating Pin Stack (`Float`) overlay and the File Shelf view:
/// - Frameless fanned card stack with overlapping bottom-center count circle at rest
/// - Subtle fan-out + top-left `×` button on hover, expanding smoothly to a clean 2-column grid
/// - Live decoded image thumbnails + video play badges + crisp file-type cards
/// - Multi-file selection (`Select All` or per-tile corner check) + drag all/selected OR individual
/// - Drop additional files directly onto the stack or expanded grid
#[derive(Clone, Debug, Default)]
pub struct FileShelfState {
    pub pinned_files: Vec<PathBuf>,
    pub selected: HashSet<PathBuf>,
    pub thumbnails: HashMap<PathBuf, Pixels>,
    pub hovered: bool,
    pub expanded: bool,
    pub collapsed_by_click: bool,
    pub drop_hover: bool,
    pub collapse_at: Option<f64>,
    pub page: usize,
    pub dragging_idx: Option<usize>,
    pub dragging_batch: bool,
    pub dragging_paths: Vec<PathBuf>,
    pub last_drag_outcome: Option<DragOutcome>,
}

impl FileShelfState {
    /// Returns `true` if `path` has a recognized image extension eligible for thumbnail decoding.
    pub fn is_image_path(path: &Path) -> bool {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            return false;
        };
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "png"
                | "jpg"
                | "jpeg"
                | "webp"
                | "gif"
                | "bmp"
                | "tif"
                | "tiff"
                | "ico"
                | "avif"
                | "heic"
                | "heif"
        )
    }

    /// Returns `true` if `path` has a video file extension (displays a play pill badge).
    pub fn is_video_path(path: &Path) -> bool {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            return false;
        };
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v"
        )
    }

    /// Pins files onto the stack, deduplicating while preserving insertion order.
    /// Returns newly added paths (for off-UI-thread thumbnail decoding).
    pub fn pin_files(&mut self, paths: &[PathBuf]) -> Vec<PathBuf> {
        let mut added = Vec::new();
        for path in paths {
            if !self.pinned_files.iter().any(|existing| existing == path) {
                self.pinned_files.push(path.clone());
                added.push(path.clone());
            }
        }
        self.clamp_page();
        added
    }

    /// Removes the pinned file at `idx` if present, keeping selection and drag indices consistent.
    pub fn remove(&mut self, idx: usize) {
        if idx >= self.pinned_files.len() {
            return;
        }
        let removed = self.pinned_files.remove(idx);
        self.selected.remove(&removed);
        self.thumbnails.remove(&removed);
        self.dragging_idx = match self.dragging_idx {
            Some(d) if d == idx => None,
            Some(d) if d > idx => Some(d - 1),
            other => other,
        };
        self.clamp_page();
        if self.pinned_files.is_empty() {
            self.expanded = false;
            self.collapsed_by_click = false;
            self.collapse_at = None;
        }
    }

    /// Clears all pinned files, selections, and cached thumbnails.
    pub fn clear(&mut self) {
        self.pinned_files.clear();
        self.selected.clear();
        self.thumbnails.clear();
        self.dragging_idx = None;
        self.dragging_batch = false;
        self.dragging_paths.clear();
        self.expanded = false;
        self.hovered = false;
        self.collapsed_by_click = false;
        self.drop_hover = false;
        self.collapse_at = None;
        self.page = 0;
    }

    /// Stores a decoded thumbnail `Pixels` for `path` if `path` is still pinned.
    pub fn set_thumbnail(&mut self, path: PathBuf, pixels: Pixels) {
        if self.pinned_files.iter().any(|p| p == &path) {
            self.thumbnails.insert(path, pixels);
        }
    }

    /// Toggles multi-file selection on the item at `idx`.
    pub fn toggle_select(&mut self, idx: usize) {
        let Some(path) = self.pinned_files.get(idx).cloned() else {
            return;
        };
        if !self.selected.remove(&path) {
            self.selected.insert(path);
        }
    }

    /// Selects every currently pinned file for batch drag-out.
    pub fn select_all(&mut self) {
        self.selected = self.pinned_files.iter().cloned().collect();
    }

    /// Clears the active multi-file selection.
    pub fn clear_selection(&mut self) {
        self.selected.clear();
    }

    /// Returns `true` if `path` is currently selected.
    pub fn is_selected(&self, path: &Path) -> bool {
        self.selected.contains(path)
    }

    /// Number of pinned files currently selected.
    pub fn selected_count(&self) -> usize {
        self.pinned_files
            .iter()
            .filter(|p| self.selected.contains(*p))
            .count()
    }

    /// Returns `true` if every pinned file is currently selected (and at least one is pinned).
    pub fn all_selected(&self) -> bool {
        !self.pinned_files.is_empty() && self.selected_count() == self.pinned_files.len()
    }

    /// Returns the paths to include in a batch drag-out:
    /// - If one or more files are explicitly selected, returns those selected files (in pin order).
    /// - Otherwise returns all pinned files so a user can immediately drag everything at once.
    pub fn batch_drag_paths(&self) -> Vec<PathBuf> {
        if self.selected_count() > 0 {
            self.pinned_files
                .iter()
                .filter(|p| self.selected.contains(*p))
                .cloned()
                .collect()
        } else {
            self.pinned_files.clone()
        }
    }

    /// Builds a native multi-file [`DragItem`] containing every path in [`Self::batch_drag_paths`].
    pub fn build_batch_drag_item(&self) -> Option<DragItem> {
        let paths = self.batch_drag_paths();
        if paths.is_empty() {
            return None;
        }
        let mut item = DragItem::new();
        for path in &paths {
            item = item.file(path);
        }
        Some(item.allow_move())
    }

    /// Builds a native single-file [`DragItem`] for the file at `idx`.
    pub fn build_single_drag_item(&self, idx: usize) -> Option<DragItem> {
        let path = self.pinned_files.get(idx)?;
        Some(DragItem::new().file(path).allow_move())
    }

    /// Marks the start of a single-file outgoing drag at `idx`.
    pub fn start_single_drag(&mut self, idx: usize) {
        self.dragging_idx = Some(idx);
        self.dragging_batch = false;
        self.collapse_at = None;
        self.dragging_paths = self.pinned_files.get(idx).cloned().into_iter().collect();
    }

    /// Marks the start of a multi-file (selected or all) outgoing drag.
    pub fn start_batch_drag(&mut self) {
        self.dragging_idx = None;
        self.dragging_batch = true;
        self.collapse_at = None;
        self.dragging_paths = self.batch_drag_paths();
    }

    /// Completes an outgoing drag operation. Files that were moved to a destination are
    /// automatically unpinned; copied or cancelled drags remain pinned for reuse.
    pub fn finish_drag(&mut self, outcome: DragOutcome) {
        self.dragging_idx = None;
        self.dragging_batch = false;
        self.last_drag_outcome = Some(outcome);
        let dragged = std::mem::take(&mut self.dragging_paths);
        if outcome == DragOutcome::Moved && !dragged.is_empty() {
            let moved: HashSet<PathBuf> = dragged.into_iter().collect();
            self.pinned_files.retain(|p| !moved.contains(p));
            self.selected.retain(|p| !moved.contains(p));
            self.thumbnails.retain(|p, _| !moved.contains(p));
            self.clamp_page();
            if self.pinned_files.is_empty() {
                self.expanded = false;
                self.collapsed_by_click = false;
                self.collapse_at = None;
            }
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging_batch || self.dragging_idx.is_some()
    }

    /// Manually expands the stack into the 2-column grid (e.g. clicking the collapsed stack).
    pub fn expand_now(&mut self) {
        if !self.pinned_files.is_empty() {
            self.expanded = true;
            self.collapsed_by_click = false;
            self.collapse_at = None;
        }
    }

    /// Manually collapses the 2-column grid back to the fanned stack (clicking the `^` button).
    pub fn collapse_now(&mut self) {
        self.expanded = false;
        self.collapsed_by_click = true;
        self.collapse_at = None;
    }

    /// Updates hover state for the floating Pin Stack. Entering expands immediately (unless
    /// the user explicitly clicked `^` to collapse while still hovering); leaving arms a short
    /// collapse delay so pointer movement never flickers.
    pub fn set_hovered(&mut self, over: bool, now: f64) -> Option<f64> {
        self.hovered = over;
        if over {
            if !self.pinned_files.is_empty() && !self.collapsed_by_click {
                self.expanded = true;
            }
            self.collapse_at = None;
            None
        } else {
            self.collapsed_by_click = false;
            if self.expanded && !self.is_dragging() && !self.drop_hover {
                let due = now + PIN_BOX_COLLAPSE_DELAY_SECS;
                self.collapse_at = Some(due);
                Some(due)
            } else {
                None
            }
        }
    }

    /// Advances the hover-leave collapse timer. Returns `true` if the box collapsed on this tick.
    pub fn poll_collapse(&mut self, now: f64) -> bool {
        if self.hovered || self.is_dragging() || self.drop_hover {
            self.collapse_at = None;
            return false;
        }
        if let Some(due) = self.collapse_at {
            if now >= due {
                self.collapse_at = None;
                if self.expanded {
                    self.expanded = false;
                    return true;
                }
            }
        }
        false
    }

    pub fn page_count(&self) -> usize {
        self.pinned_files.len().div_ceil(PIN_ITEMS_PER_PAGE).max(1)
    }

    pub fn prev_page(&mut self) {
        self.page = self.page.saturating_sub(1);
    }

    pub fn next_page(&mut self) {
        let max_page = self.page_count().saturating_sub(1);
        if self.page < max_page {
            self.page += 1;
        }
    }

    fn clamp_page(&mut self) {
        let max_page = self.page_count().saturating_sub(1);
        if self.page > max_page {
            self.page = max_page;
        }
    }

    fn expanded_grid_height(&self) -> f32 {
        if self.pinned_files.is_empty() {
            return 220.0;
        }
        let start = self.page * PIN_ITEMS_PER_PAGE;
        let visible = self
            .pinned_files
            .len()
            .saturating_sub(start)
            .min(PIN_ITEMS_PER_PAGE);
        let grid_rows = visible.div_ceil(2).max(1) as f32;
        let batch_bar_extra = if self.pinned_files.len() >= 2 {
            42.0
        } else {
            0.0
        };
        let pager_extra = if self.pinned_files.len() > PIN_ITEMS_PER_PAGE {
            30.0
        } else {
            0.0
        };
        (82.0 + grid_rows * 130.0 + batch_bar_extra + pager_extra).clamp(220.0, 560.0)
    }

    /// Computes the exact floating Pin Stack overlay size for its collapsed or expanded state.
    pub fn desired_dock_size(&self) -> (f32, f32) {
        if !self.expanded || self.pinned_files.is_empty() {
            return PIN_BOX_COLLAPSED_SIZE;
        }
        (PIN_BOX_EXPANDED_WIDTH, self.expanded_grid_height())
    }

    /// Computes the modal File Shelf panel size (used inside the Ring overlay / headless scenes).
    pub fn desired_panel_size(&self) -> (f32, f32) {
        (PIN_BOX_EXPANDED_WIDTH, self.expanded_grid_height())
    }
}

/// Interactive actions emitted by both the Floating Pin Stack and the File Shelf view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfPanelAction {
    Expand,
    Collapse,
    ToggleSelect(usize),
    SelectAll,
    ClearSelection,
    PrevPage,
    NextPage,
    Remove(usize),
    ClearAll,
    Close,
}

/// State owned by the persistent always-on-top Floating Pin Stack overlay (`"runering-pins"`).
///
/// Replicates Luma Ring's **Float** experience: stays floating above every app and Space
/// without stealing keyboard focus, fans out on hover, expands into a clean 2-column thumbnail
/// grid, and lets users drag all/selected files together or individual items separately.
pub struct PinDockState {
    pub shelf: FileShelfState,
    pub look: LookConfig,
    pub now: f64,
    pub visible: bool,
    pub dock_handle: Option<OverlayHandle<PinDockState>>,
    pub workers: Arc<WorkerPool>,
    pub thumb_inbox: ThumbnailInbox,
}

impl PinDockState {
    pub fn new(look: LookConfig, workers: Arc<WorkerPool>) -> Self {
        Self {
            shelf: FileShelfState::default(),
            look,
            now: 0.0,
            visible: false,
            dock_handle: None,
            workers,
            thumb_inbox: Arc::default(),
        }
    }

    /// Pins `paths`, kicks off background thumbnail decoding for images, and reveals the stack.
    pub fn pin_and_show(&mut self, paths: &[PathBuf]) {
        let added = self.shelf.pin_files(paths);
        self.spawn_thumbnail_jobs(&added);
        self.visible = true;
        self.sync_overlay();
    }

    /// Opens the floating Pin Stack as an interactive drop target (even when empty).
    pub fn show_drop_box(&mut self) {
        self.visible = true;
        self.sync_overlay();
    }

    pub fn spawn_thumbnail_jobs(&self, paths: &[PathBuf]) {
        for path in paths {
            if !FileShelfState::is_image_path(path) || !path.is_file() {
                continue;
            }
            let p = path.clone();
            let inbox = self.thumb_inbox.clone();
            let handle = self.dock_handle.clone();
            self.workers.submit(
                move || {
                    if let Ok((_, _, w, h, rgba)) =
                        decode_image_preview_rgba(&p, PIN_THUMB_MAX_PX, PIN_THUMB_MAX_PX)
                    {
                        if let Ok(mut guard) = inbox.lock() {
                            guard.push((p, w, h, rgba));
                        }
                        if let Some(h) = handle {
                            h.update(|state, _| {
                                state.drain_thumbnails();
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
    }

    pub fn drain_thumbnails(&mut self) -> bool {
        let items: Vec<_> = match self.thumb_inbox.lock() {
            Ok(mut guard) => guard.drain(..).collect(),
            Err(_) => return false,
        };
        if items.is_empty() {
            return false;
        }
        for (path, w, h, rgba) in items {
            self.shelf
                .set_thumbnail(path, Pixels::from_rgba(w, h, rgba));
        }
        true
    }

    pub fn handle_action(&mut self, action: ShelfPanelAction) {
        match action {
            ShelfPanelAction::Expand => {
                self.shelf.expand_now();
                self.sync_overlay();
            }
            ShelfPanelAction::Collapse => {
                self.shelf.collapse_now();
                self.sync_overlay();
            }
            ShelfPanelAction::ToggleSelect(idx) => self.shelf.toggle_select(idx),
            ShelfPanelAction::SelectAll => self.shelf.select_all(),
            ShelfPanelAction::ClearSelection => self.shelf.clear_selection(),
            ShelfPanelAction::PrevPage => {
                self.shelf.prev_page();
                self.sync_overlay();
            }
            ShelfPanelAction::NextPage => {
                self.shelf.next_page();
                self.sync_overlay();
            }
            ShelfPanelAction::Remove(idx) => {
                self.shelf.remove(idx);
                if self.shelf.pinned_files.is_empty() {
                    self.visible = false;
                }
                self.sync_overlay();
            }
            ShelfPanelAction::ClearAll | ShelfPanelAction::Close => {
                self.shelf.clear();
                self.visible = false;
                self.sync_overlay();
            }
        }
    }

    pub fn set_hovered(&mut self, over: bool, tx: Option<&mut Tx>) {
        let prev_expanded = self.shelf.expanded;
        if let Some(due) = self.shelf.set_hovered(over, self.now) {
            if let Some(tx_ref) = tx {
                tx_ref.wake_at(due);
            }
        }
        if self.shelf.expanded != prev_expanded {
            self.sync_overlay();
        }
    }

    pub fn handle_drag_end(&mut self, outcome: DragOutcome, tx: Option<&mut Tx>) {
        self.shelf.finish_drag(outcome);
        if self.shelf.pinned_files.is_empty() {
            self.visible = false;
        } else if !self.shelf.hovered {
            let due = self.now + PIN_BOX_COLLAPSE_DELAY_SECS;
            self.shelf.collapse_at = Some(due);
            if let Some(tx_ref) = tx {
                tx_ref.wake_at(due);
            }
        }
        self.sync_overlay();
    }

    pub fn sync_overlay(&self) {
        let Some(handle) = &self.dock_handle else {
            return;
        };
        if !self.visible {
            handle.hide();
            return;
        }
        handle.resize(self.shelf.desired_dock_size());
        handle.show();
    }
}

/// View function for the persistent Floating Pin Stack overlay.
pub fn pin_dock_view(s: &PinDockState, _cx: &mut Cx<PinDockState>) -> El {
    render_pin_dock_overlay(
        &s.shelf,
        s.look,
        |state: &PinDockState| &state.shelf,
        |state: &mut PinDockState| &mut state.shelf,
        |state: &mut PinDockState, action| state.handle_action(action),
        |state: &mut PinDockState, over, tx| state.set_hovered(over, Some(tx)),
        |state: &mut PinDockState, files, _tx| state.pin_and_show(files),
        |state: &mut PinDockState, outcome, tx| state.handle_drag_end(outcome, Some(tx)),
    )
}

/// Poll hook for the persistent Floating Pin Stack overlay (drains thumbnails & hover-collapse).
pub fn pin_dock_poll(s: &mut PinDockState, now: f64, _tx: &mut Tx) -> bool {
    s.now = now;
    let mut changed = s.drain_thumbnails();
    if s.shelf.poll_collapse(now) {
        s.sync_overlay();
        changed = true;
    }
    changed
}

/// Spawns async thumbnail decode jobs for `paths`, delivering decoded RGBA frames to `inbox`.
pub fn spawn_shelf_thumbnail_jobs(
    workers: &WorkerPool,
    paths: &[PathBuf],
    inbox: ThumbnailInbox,
    on_ready: impl Fn() + Send + Sync + 'static,
) {
    let notify = Arc::new(on_ready);
    for path in paths {
        if !FileShelfState::is_image_path(path) || !path.is_file() {
            continue;
        }
        let p = path.clone();
        let inbox_clone = inbox.clone();
        let notify_clone = notify.clone();
        workers.submit(
            move || {
                if let Ok((_, _, w, h, rgba)) =
                    decode_image_preview_rgba(&p, PIN_THUMB_MAX_PX, PIN_THUMB_MAX_PX)
                {
                    if let Ok(mut guard) = inbox_clone.lock() {
                        guard.push((p, w, h, rgba));
                    }
                    notify_clone();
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
}

fn file_display_name(path: &Path, max_chars: usize) -> String {
    let raw = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    if raw.chars().count() <= max_chars {
        raw
    } else {
        let mut out: String = raw.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn file_ext_badge(path: &Path) -> String {
    if path.is_dir() {
        return "DIR".to_owned();
    }
    path.extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty())
        .map(|e| e.to_ascii_uppercase().chars().take(4).collect())
        .unwrap_or_else(|| "FILE".to_owned())
}

fn file_type_tint(path: &Path) -> Color {
    if path.is_dir() {
        return Color::srgb(0x4F46E5);
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" => Color::srgb(0xE11D48),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "ico" | "avif"
        | "heic" | "heif" | "svg" => Color::srgb(0x0284C7),
        "mp4" | "mov" | "mkv" | "webm" | "avi" => Color::srgb(0x7C3AED),
        "mp3" | "wav" | "m4a" | "flac" | "ogg" | "aac" => Color::srgb(0x0891B2),
        "zip" | "tar" | "gz" | "7z" | "rar" => Color::srgb(0xD97706),
        "txt" | "md" | "rs" | "ts" | "tsx" | "js" | "json" | "toml" | "py" | "csv" => {
            Color::srgb(0x059669)
        }
        _ => Color::srgb(0x475569),
    }
}

fn luma_accent(look: LookConfig) -> Color {
    let raw = accent_to_color(look.accent);
    let luma = 0.299 * raw.r + 0.587 * raw.g + 0.114 * raw.b;
    // White accent on light pearl surface would be low-contrast; fall back to crisp Apple blue.
    if luma > 0.72 {
        LUMA_ACCENT_BLUE
    } else {
        raw
    }
}

/// Renders a rounded-square visual card for a pinned file (real photo thumbnail when available,
/// or a crisp macOS-style tinted document/media card with optional video play pill).
fn render_luma_card_surface(
    path: &Path,
    thumb: Option<&Pixels>,
    size: f32,
    radius: f32,
    key: String,
    show_video_pill: bool,
) -> El {
    let tint = file_type_tint(path);
    let is_video = FileShelfState::is_video_path(path);

    let mut card = if let Some(px) = thumb {
        el().key(key)
            .size(size, size)
            .radius(radius)
            .pixels_fit(px, SurfaceFit::Fill)
            .border(1.0, Color::srgb(0xFFFFFF).alpha(0.45))
    } else {
        let ext = file_ext_badge(path);
        col()
            .key(key)
            .size(size, size)
            .center()
            .gap(4.0)
            .radius(radius)
            .fill(PEARL_TILE_SURFACE)
            .border(1.0, tint.alpha(0.24))
            .child(
                row()
                    .h(26.0)
                    .px(10.0)
                    .center()
                    .radius(8.0)
                    .fill(tint.alpha(0.14))
                    .border(1.0, tint.alpha(0.32))
                    .child(text(ext).font(badge()).color(tint)),
            )
    };

    if show_video_pill && is_video {
        card = card.child(
            row()
                .absolute(6.0, size - 24.0)
                .h(18.0)
                .px(6.0)
                .center()
                .radius(9.0)
                .fill(Color::srgb(0x0B0D12).alpha(0.68))
                .child(text("▶ VID").font(badge()).color(Color::srgb(0xFFFFFF))),
        );
    }

    card
}

/// Renders Luma Ring's iconic frameless fanned floating stack:
/// - Up to 3 layered, slightly rotated rounded-square cards floating directly over the desktop
/// - Cards fan wider on hover (or drop-hover) and reveal a subtle top-left `×` button
/// - Frosted circular count pill (`3`) centered & overlapping the bottom edge of the front card
fn render_collapsed_pin_stack<S: 'static>(
    shelf: &FileShelfState,
    look: LookConfig,
    get_shelf: fn(&S) -> &FileShelfState,
    get_shelf_mut: fn(&mut S) -> &mut FileShelfState,
    on_action: impl Fn(&mut S, ShelfPanelAction) + Copy + 'static,
    on_drag_end: impl Fn(&mut S, DragOutcome, &mut Tx) + Copy + 'static,
) -> El {
    let accent = luma_accent(look);
    let count = shelf.pinned_files.len();
    let fanned = shelf.hovered || shelf.drop_hover;

    if count == 0 {
        return col()
            .key("pin-dock-box")
            .role("button")
            .label("Drop files to float")
            .size(92.0, 92.0)
            .center()
            .gap(4.0)
            .radius(20.0)
            .fill(PEARL_SHEET_BG)
            .border(
                1.5,
                if shelf.drop_hover {
                    accent
                } else {
                    PEARL_SHEET_BORDER
                },
            )
            .shadow(10.0, 26.0, LUMA_SHADOW_SOFT)
            .child(text("+").font(body_semibold()).color(accent))
            .child(
                text(if shelf.drop_hover { "Drop" } else { "Float" })
                    .font(caption())
                    .color(PEARL_INK_SECONDARY),
            );
    }

    const STAGE_W: f32 = 140.0;
    const STAGE_H: f32 = 124.0;
    const CARD_SIZE: f32 = 84.0;
    const CARD_RADIUS: f32 = 16.0;
    let center_x = (STAGE_W - CARD_SIZE) * 0.5;
    let center_y = 14.0;

    let spread_x = if fanned { 15.0 } else { 7.5 };
    let spread_y = if fanned { 2.0 } else { 1.0 };
    let angle = if fanned { 0.21_f32 } else { 0.11_f32 };

    let mut stage = el()
        .key("pin-dock-box")
        .role("button")
        .label(format!("{count} floating items"))
        .size(STAGE_W, STAGE_H)
        .fill(Color::TRANSPARENT)
        .opacity(if shelf.dragging_batch { 0.45 } else { 1.0 })
        .cursor(Cursor::Grab)
        .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::Expand))
        .drag_out(move |s: &S| get_shelf(s).build_batch_drag_item())
        .on_drag_start(move |s: &mut S, _| {
            get_shelf_mut(s).start_batch_drag();
        })
        .on_drag_end(move |s: &mut S, outcome, tx| {
            on_drag_end(s, outcome, tx);
        });

    // Back-right fanned card (3rd pinned item, peeking right & rotated clockwise).
    if count >= 3 {
        let p2 = &shelf.pinned_files[2];
        let back_right = render_luma_card_surface(
            p2,
            shelf.thumbnails.get(p2),
            CARD_SIZE - 4.0,
            CARD_RADIUS - 1.0,
            "pin-dock-stack-2".to_owned(),
            false,
        )
        .absolute(center_x + spread_x + 2.0, center_y + spread_y + 2.0)
        .rotate(angle)
        .shadow(6.0, 18.0, LUMA_SHADOW_SOFT);
        stage = stage.child(back_right);
    }

    // Back-left fanned card (2nd pinned item, peeking left & rotated counter-clockwise).
    if count >= 2 {
        let p1 = &shelf.pinned_files[1];
        let back_left = render_luma_card_surface(
            p1,
            shelf.thumbnails.get(p1),
            CARD_SIZE - 2.0,
            CARD_RADIUS,
            "pin-dock-stack-1".to_owned(),
            false,
        )
        .absolute(center_x - spread_x, center_y + spread_y)
        .rotate(-angle)
        .shadow(8.0, 20.0, LUMA_SHADOW_SOFT);
        stage = stage.child(back_left);
    }

    // Front card (1st pinned item, upright and crisp on top).
    let p0 = &shelf.pinned_files[0];
    let mut front = render_luma_card_surface(
        p0,
        shelf.thumbnails.get(p0),
        CARD_SIZE,
        CARD_RADIUS,
        "pin-dock-stack-0".to_owned(),
        true,
    )
    .absolute(center_x, center_y)
    .shadow(10.0, 26.0, LUMA_SHADOW_FRONT);
    if shelf.drop_hover {
        front = front.border(2.0, accent);
    }
    stage = stage.child(front);

    // Luma Ring's iconic frosted circular count pill overlapping the bottom-center edge.
    let badge_size = 26.0;
    let count_pill = row()
        .key("pin-dock-count-badge")
        .absolute(
            (STAGE_W - badge_size) * 0.5,
            center_y + CARD_SIZE - badge_size * 0.5,
        )
        .size(badge_size, badge_size)
        .center()
        .radius(badge_size * 0.5)
        .fill(PEARL_CONTROL_BG)
        .border(1.0, PEARL_CONTROL_BORDER)
        .shadow(3.0, 10.0, LUMA_SHADOW_SOFT)
        .child(
            text(format!("{count}"))
                .font(badge())
                .color(PEARL_INK_PRIMARY),
        );
    stage = stage.child(count_pill);

    // On hover, reveal Luma Ring's tiny circular top-left `×` dismiss pill on the front card.
    if fanned {
        let close_btn = row()
            .key("pin-dock-hover-close")
            .role("button")
            .label("Clear stack")
            .absolute(center_x - 8.0, center_y - 8.0)
            .size(22.0, 22.0)
            .center()
            .radius(11.0)
            .fill(PEARL_CONTROL_BG)
            .border(1.0, PEARL_CONTROL_BORDER)
            .shadow(2.0, 8.0, LUMA_SHADOW_SOFT)
            .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::ClearAll))
            .child(text("×").font(caption()).color(PEARL_INK_PRIMARY));
        stage = stage.child(close_btn);
    }

    stage
}

/// Renders Luma Ring's clean frosted-pearl 2-column expanded Float shelf:
/// - Minimal 3-part header (`×` left, `N items` centered, `^` collapse right)
/// - Airy 2-column square rounded-thumbnail grid with centered filename underneath each tile
/// - Per-tile corner selection toggle (`✓`) & unpin (`×`), plus single-file drag-out on every tile
/// - Clean compact bottom multi-drag pill (`Select All` + `Drag all (N)` / `Drag K selected`)
#[allow(clippy::too_many_arguments)]
fn render_expanded_pin_grid<S: 'static>(
    shelf: &FileShelfState,
    look: LookConfig,
    prefix: &'static str,
    is_modal_shelf: bool,
    get_shelf: fn(&S) -> &FileShelfState,
    get_shelf_mut: fn(&mut S) -> &mut FileShelfState,
    on_action: impl Fn(&mut S, ShelfPanelAction) + Copy + 'static,
    on_drag_end: impl Fn(&mut S, DragOutcome, &mut Tx) + Copy + 'static,
) -> El {
    let accent = luma_accent(look);
    let count = shelf.pinned_files.len();
    let sel_count = shelf.selected_count();
    let all_sel = shelf.all_selected();

    let header_title = if shelf.drop_hover {
        "Drop to add".to_owned()
    } else if sel_count > 0 {
        format!("{sel_count} selected")
    } else if count == 1 {
        "1 item".to_owned()
    } else {
        format!("{count} items")
    };

    let collapse_act = if is_modal_shelf {
        ShelfPanelAction::Close
    } else {
        ShelfPanelAction::Collapse
    };

    let header = row()
        .key(format!("{prefix}-header"))
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            row()
                .key(format!("{prefix}-clear-btn"))
                .role("button")
                .label("Clear all")
                .size(24.0, 24.0)
                .center()
                .radius(12.0)
                .fill(PEARL_CONTROL_BG)
                .border(1.0, PEARL_CONTROL_BORDER)
                .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::ClearAll))
                .child(text("×").font(caption()).color(PEARL_INK_SECONDARY)),
        )
        .child(
            row().grow(1.0).center().child(
                text(header_title)
                    .key(format!("{prefix}-title"))
                    .font(body_semibold())
                    .color(if shelf.drop_hover {
                        accent
                    } else {
                        PEARL_INK_PRIMARY
                    }),
            ),
        )
        .child(
            row()
                .key(if is_modal_shelf {
                    format!("{prefix}-close-btn")
                } else {
                    format!("{prefix}-collapse-btn")
                })
                .role("button")
                .label(if is_modal_shelf { "Close" } else { "Collapse" })
                .size(24.0, 24.0)
                .center()
                .radius(12.0)
                .fill(PEARL_CONTROL_BG)
                .border(1.0, PEARL_CONTROL_BORDER)
                .on_press(move |s: &mut S| on_action(s, collapse_act))
                .child(text("⌃").font(caption()).color(PEARL_INK_SECONDARY)),
        );

    let mut body = col().key(format!("{prefix}-list")).w_full().gap(10.0);

    if shelf.pinned_files.is_empty() {
        body = body.child(
            col()
                .key(format!("{prefix}-empty"))
                .w_full()
                .h(120.0)
                .center()
                .gap(4.0)
                .radius(14.0)
                .fill(PEARL_TILE_SURFACE)
                .border(
                    1.0,
                    if shelf.drop_hover {
                        accent
                    } else {
                        PEARL_SHEET_BORDER
                    },
                )
                .child(
                    text("Drop files here")
                        .font(body_semibold())
                        .color(PEARL_INK_PRIMARY),
                )
                .child(
                    text("Images, PDFs, videos, or folders")
                        .font(caption())
                        .color(PEARL_INK_SECONDARY),
                ),
        );
    } else {
        let start = shelf.page * PIN_ITEMS_PER_PAGE;
        let end = (start + PIN_ITEMS_PER_PAGE).min(count);
        let slice = &shelf.pinned_files[start..end];

        for pair_idx in (0..slice.len()).step_by(2) {
            let mut grid_row = row().w_full().gap(12.0);
            for offset in 0..2 {
                let Some(path) = slice.get(pair_idx + offset) else {
                    grid_row = grid_row.child(el().size(102.0, 122.0));
                    continue;
                };
                let abs_idx = start + pair_idx + offset;
                let is_sel = shelf.is_selected(path);
                let is_dragging = shelf.dragging_idx == Some(abs_idx)
                    || (shelf.dragging_batch && shelf.dragging_paths.iter().any(|p| p == path));
                let name = file_display_name(path, 14);

                let mut thumb_card = render_luma_card_surface(
                    path,
                    shelf.thumbnails.get(path),
                    100.0,
                    14.0,
                    format!("{prefix}-thumb-{abs_idx}"),
                    true,
                )
                .shadow(4.0, 12.0, LUMA_SHADOW_SOFT);

                if is_sel {
                    thumb_card = thumb_card.border(2.0, accent);
                }

                // Corner selection toggle (`✓`) at top-right of thumbnail.
                let select_badge = row()
                    .key(format!("{prefix}-select-{abs_idx}"))
                    .role("checkbox")
                    .label(format!("Select {name}"))
                    .absolute(76.0, 5.0)
                    .size(19.0, 19.0)
                    .center()
                    .radius(9.5)
                    .fill(if is_sel {
                        accent
                    } else {
                        Color::srgb(0xFFFFFF).alpha(0.76)
                    })
                    .border(
                        1.0,
                        if is_sel {
                            accent
                        } else {
                            Color::srgb(0x000000).alpha(0.18)
                        },
                    )
                    .on_press(move |s: &mut S| {
                        on_action(s, ShelfPanelAction::ToggleSelect(abs_idx));
                    })
                    .child(
                        text(if is_sel { "✓" } else { "" })
                            .font(badge())
                            .color(Color::srgb(0xFFFFFF)),
                    );

                // Subtle single-item remove (`×`) pill at top-left of thumbnail.
                let remove_badge = row()
                    .key(format!("{prefix}-remove-{abs_idx}"))
                    .role("button")
                    .label(format!("Remove {name}"))
                    .absolute(5.0, 5.0)
                    .size(19.0, 19.0)
                    .center()
                    .radius(9.5)
                    .fill(Color::srgb(0xFFFFFF).alpha(0.76))
                    .border(1.0, Color::srgb(0x000000).alpha(0.14))
                    .on_press(move |s: &mut S| {
                        on_action(s, ShelfPanelAction::Remove(abs_idx));
                    })
                    .child(text("×").font(badge()).color(PEARL_INK_SECONDARY));

                let tile = col()
                    .key(format!("{prefix}-chip-{abs_idx}"))
                    .role("button")
                    .label(name.clone())
                    .w(102.0)
                    .gap(5.0)
                    .center()
                    .cursor(Cursor::Grab)
                    .opacity(if is_dragging { 0.35 } else { 1.0 })
                    .drag_out(move |s: &S| get_shelf(s).build_single_drag_item(abs_idx))
                    .on_drag_start(move |s: &mut S, _| {
                        get_shelf_mut(s).start_single_drag(abs_idx);
                    })
                    .on_drag_end(move |s: &mut S, outcome, tx| {
                        on_drag_end(s, outcome, tx);
                    })
                    .child(
                        el().size(100.0, 100.0)
                            .child(thumb_card)
                            .child(remove_badge)
                            .child(select_badge),
                    )
                    .child(text(name).font(caption()).color(PEARL_INK_PRIMARY));

                grid_row = grid_row.child(tile);
            }
            body = body.child(grid_row);
        }

        // Compact multi-file drop strip whenever 2+ items are floating (Select All + Drag All/Selected).
        if count >= 2 {
            let sel_label = if all_sel { "None" } else { "All" };
            let sel_act = if all_sel {
                ShelfPanelAction::ClearSelection
            } else {
                ShelfPanelAction::SelectAll
            };
            let drag_label = if sel_count > 0 {
                format!("Drag {sel_count} selected")
            } else {
                format!("Drag all ({count})")
            };

            let batch_strip = row()
                .key(format!("{prefix}-batch-strip"))
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    row()
                        .key(format!("{prefix}-select-all"))
                        .role("button")
                        .label(if all_sel { "Deselect" } else { "Select All" })
                        .h(28.0)
                        .px(10.0)
                        .center()
                        .radius(RADIUS_PILL)
                        .fill(if all_sel {
                            accent.alpha(0.14)
                        } else {
                            PEARL_CONTROL_BG
                        })
                        .border(
                            1.0,
                            if all_sel {
                                accent.alpha(0.45)
                            } else {
                                PEARL_CONTROL_BORDER
                            },
                        )
                        .on_press(move |s: &mut S| on_action(s, sel_act))
                        .child(text(sel_label).font(caption()).color(if all_sel {
                            accent
                        } else {
                            PEARL_INK_PRIMARY
                        })),
                )
                .child(
                    row()
                        .key(format!("{prefix}-drag-batch"))
                        .role("button")
                        .label(drag_label.clone())
                        .grow(1.0)
                        .h(28.0)
                        .px(10.0)
                        .gap(6.0)
                        .center()
                        .radius(RADIUS_PILL)
                        .fill(if shelf.dragging_batch {
                            accent.alpha(0.24)
                        } else {
                            accent.alpha(0.13)
                        })
                        .border(1.0, accent.alpha(0.38))
                        .opacity(if shelf.dragging_batch { 0.45 } else { 1.0 })
                        .cursor(Cursor::Grab)
                        .drag_out(move |s: &S| get_shelf(s).build_batch_drag_item())
                        .on_drag_start(move |s: &mut S, _| {
                            get_shelf_mut(s).start_batch_drag();
                        })
                        .on_drag_end(move |s: &mut S, outcome, tx| {
                            on_drag_end(s, outcome, tx);
                        })
                        .child(text("⠿").font(caption()).color(accent))
                        .child(text(drag_label).font(caption()).color(accent)),
                );

            body = body.child(batch_strip);
        }

        if count > PIN_ITEMS_PER_PAGE {
            let pages = shelf.page_count();
            let cur = shelf.page + 1;
            body = body.child(
                row()
                    .key(format!("{prefix}-pager"))
                    .w_full()
                    .center_y()
                    .gap(6.0)
                    .child(
                        row()
                            .key(format!("{prefix}-prev-page"))
                            .role("button")
                            .label("Previous page")
                            .h(22.0)
                            .px(8.0)
                            .center()
                            .radius(RADIUS_PILL)
                            .fill(PEARL_CONTROL_BG)
                            .border(1.0, PEARL_CONTROL_BORDER)
                            .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::PrevPage))
                            .child(text("‹").font(caption()).color(PEARL_INK_PRIMARY)),
                    )
                    .child(
                        row().grow(1.0).center().child(
                            text(format!("{cur} / {pages}"))
                                .font(caption())
                                .color(PEARL_INK_SECONDARY),
                        ),
                    )
                    .child(
                        row()
                            .key(format!("{prefix}-next-page"))
                            .role("button")
                            .label("Next page")
                            .h(22.0)
                            .px(8.0)
                            .center()
                            .radius(RADIUS_PILL)
                            .fill(PEARL_CONTROL_BG)
                            .border(1.0, PEARL_CONTROL_BORDER)
                            .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::NextPage))
                            .child(text("›").font(caption()).color(PEARL_INK_PRIMARY)),
                    ),
            );
        }
    }

    col()
        .key(format!("{prefix}-panel"))
        .w(244.0)
        .px(14.0)
        .py(12.0)
        .gap(12.0)
        .radius(22.0)
        .fill(PEARL_SHEET_BG)
        .border(
            1.0,
            if shelf.drop_hover {
                accent.alpha(0.75)
            } else {
                PEARL_SHEET_BORDER
            },
        )
        .shadow(14.0, 34.0, LUMA_SHADOW_SOFT)
        .child(header)
        .child(body)
}

/// Renders the persistent Floating Pin Stack overlay (frameless fanned stack when collapsed,
/// expanding smoothly on hover into Luma Ring's clean frosted 2-column thumbnail grid).
#[allow(clippy::too_many_arguments)]
pub fn render_pin_dock_overlay<S: 'static>(
    shelf: &FileShelfState,
    look: LookConfig,
    get_shelf: fn(&S) -> &FileShelfState,
    get_shelf_mut: fn(&mut S) -> &mut FileShelfState,
    on_action: impl Fn(&mut S, ShelfPanelAction) + Copy + 'static,
    on_hover: impl Fn(&mut S, bool, &mut Tx) + Copy + 'static,
    on_drop: impl Fn(&mut S, &[PathBuf], &mut Tx) + Copy + 'static,
    on_drag_end: impl Fn(&mut S, DragOutcome, &mut Tx) + Copy + 'static,
) -> El {
    let content = if shelf.expanded && !shelf.pinned_files.is_empty() {
        render_expanded_pin_grid(
            shelf,
            look,
            "pin-dock",
            false,
            get_shelf,
            get_shelf_mut,
            on_action,
            on_drag_end,
        )
    } else {
        render_collapsed_pin_stack(
            shelf,
            look,
            get_shelf,
            get_shelf_mut,
            on_action,
            on_drag_end,
        )
    };

    col()
        .key("pin-dock-root")
        .w_full()
        .h_full()
        .px(6.0)
        .py(6.0)
        .center()
        .hit()
        .fill(Color::TRANSPARENT)
        .on_hover_change(move |s: &mut S, over, tx| {
            on_hover(s, over, tx);
        })
        .on_drop_hover(move |s: &mut S, over, _tx| {
            let sh = get_shelf_mut(s);
            sh.drop_hover = over;
            if over {
                sh.collapse_at = None;
            }
        })
        .on_drop_files(move |s: &mut S, files, tx| {
            get_shelf_mut(s).drop_hover = false;
            on_drop(s, files, tx);
        })
        .child(content)
}

/// Renders the modal File Shelf panel inside the Ring overlay using the same Luma Ring 2-column
/// frosted visual grid, multi-select, batch drag-out, individual drag-out, and drop-in pinning.
pub fn render_file_shelf_panel<S: 'static>(
    shelf: &FileShelfState,
    look: LookConfig,
    get_shelf: fn(&S) -> &FileShelfState,
    get_shelf_mut: fn(&mut S) -> &mut FileShelfState,
    on_action: impl Fn(&mut S, ShelfPanelAction) + Copy + 'static,
    on_drop: impl Fn(&mut S, &[PathBuf], &mut Tx) + Copy + 'static,
) -> El {
    let panel = render_expanded_pin_grid(
        shelf,
        look,
        "shelf",
        true,
        get_shelf,
        get_shelf_mut,
        on_action,
        move |s: &mut S, outcome, _tx| {
            get_shelf_mut(s).finish_drag(outcome);
        },
    );

    col()
        .key("shelf-panel-frame")
        .w_full()
        .h_full()
        .px(8.0)
        .py(8.0)
        .center()
        .on_drop_hover(move |s: &mut S, over, _tx| {
            get_shelf_mut(s).drop_hover = over;
        })
        .on_drop_files(move |s: &mut S, files, tx| {
            get_shelf_mut(s).drop_hover = false;
            on_drop(s, files, tx);
        })
        .child(panel)
}
