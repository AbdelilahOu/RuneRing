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
use crate::ui::theme::{
    badge, body_semibold, caption, sheet_bg, subtitle, title, with_sheet_material, CARD_BG,
    CONTROL_BG, HAIRLINE, LABEL_PRIMARY, LABEL_SECONDARY, LABEL_TERTIARY, RADIUS_CARD,
    RADIUS_CONTROL, RADIUS_PILL, RADIUS_SHEET, SPECULAR_RIM,
};

/// Compact floating Pin Box size when collapsed at the screen edge.
pub const PIN_BOX_COLLAPSED_SIZE: (f32, f32) = (118.0, 130.0);
/// Expanded floating Pin Box width when hovered to inspect/select/drag files.
pub const PIN_BOX_EXPANDED_WIDTH: f32 = 392.0;
/// Hover-leave grace period before collapsing the expanded Pin Box back into its compact box.
pub const PIN_BOX_COLLAPSE_DELAY_SECS: f64 = 0.35;
/// Maximum thumbnail decode dimension (square pixels, Lanczos3 downscaled off UI thread).
pub const PIN_THUMB_MAX_PX: u32 = 96;
/// Maximum rows shown per page in the expanded list before paging controls appear.
pub const PIN_ROWS_PER_PAGE: usize = 6;

/// Shared inbox delivering decoded RGBA image thumbnails from `WorkerPool` back to UI state.
pub type ThumbnailInbox = Arc<Mutex<Vec<(PathBuf, u32, u32, Vec<u8>)>>>;

/// State for both the Floating Pin Box overlay and the File Shelf panel, supporting:
/// - Pinning any file type (images, PDFs, videos, audio, archives, documents, folders)
/// - Live image thumbnail previews in both the collapsed box and expanded list
/// - Hover-to-expand with debounced collapse
/// - Multi-file selection (`Select All`, individual toggles)
/// - Dragging ALL / selected files together in one OS drag OR dragging any individual file
/// - Dropping additional files directly onto the Pin Box
#[derive(Clone, Debug, Default)]
pub struct FileShelfState {
    pub pinned_files: Vec<PathBuf>,
    pub selected: HashSet<PathBuf>,
    pub thumbnails: HashMap<PathBuf, Pixels>,
    pub hovered: bool,
    pub expanded: bool,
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

    /// Pins files onto the shelf, deduplicating while preserving insertion order.
    /// Returns the list of newly inserted paths (for async thumbnail loading).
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
                self.collapse_at = None;
            }
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging_batch || self.dragging_idx.is_some()
    }

    /// Updates hover state for the floating Pin Box. Entering expands immediately;
    /// leaving arms a short collapse delay so pointer transitions never flicker.
    pub fn set_hovered(&mut self, over: bool, now: f64) -> Option<f64> {
        self.hovered = over;
        if over {
            if !self.pinned_files.is_empty() {
                self.expanded = true;
            }
            self.collapse_at = None;
            None
        } else if self.expanded && !self.is_dragging() && !self.drop_hover {
            let due = now + PIN_BOX_COLLAPSE_DELAY_SECS;
            self.collapse_at = Some(due);
            Some(due)
        } else {
            None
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
        self.pinned_files.len().div_ceil(PIN_ROWS_PER_PAGE).max(1)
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

    /// Computes the exact floating Pin Box overlay size for its collapsed or expanded state.
    pub fn desired_dock_size(&self) -> (f32, f32) {
        if !self.expanded || self.pinned_files.is_empty() {
            return PIN_BOX_COLLAPSED_SIZE;
        }
        let visible_rows = self.pinned_files.len().min(PIN_ROWS_PER_PAGE) as f32;
        let pager_extra = if self.pinned_files.len() > PIN_ROWS_PER_PAGE {
            34.0
        } else {
            0.0
        };
        let h = (212.0 + visible_rows * 56.0 + pager_extra).clamp(260.0, 560.0);
        (PIN_BOX_EXPANDED_WIDTH, h)
    }

    /// Computes the modal File Shelf panel height (used inside the Ring window).
    pub fn desired_panel_size(&self) -> (f32, f32) {
        if self.pinned_files.is_empty() {
            return (456.0, 240.0);
        }
        let visible_rows = self.pinned_files.len().min(PIN_ROWS_PER_PAGE) as f32;
        let pager_extra = if self.pinned_files.len() > PIN_ROWS_PER_PAGE {
            34.0
        } else {
            0.0
        };
        let h = (216.0 + visible_rows * 56.0 + pager_extra).clamp(260.0, 560.0);
        (456.0, h)
    }
}

/// Interactive actions emitted by both the Floating Pin Box and the File Shelf panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfPanelAction {
    ToggleSelect(usize),
    SelectAll,
    ClearSelection,
    PrevPage,
    NextPage,
    Remove(usize),
    ClearAll,
    Close,
}

/// State owned by the persistent always-on-top Floating Pin Box overlay (`"runering-pins"`).
///
/// Stays floating at the screen edge while the user navigates folders and other apps,
/// expands automatically on hover to expose all pinned files, and never steals keyboard focus.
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

    /// Pins `paths`, kicks off background thumbnail decoding for images, and reveals the dock.
    pub fn pin_and_show(&mut self, paths: &[PathBuf]) {
        let added = self.shelf.pin_files(paths);
        self.spawn_thumbnail_jobs(&added);
        self.visible = true;
        self.sync_overlay();
    }

    /// Opens the floating Pin Box as an interactive drop target (even when empty).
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
            ShelfPanelAction::ToggleSelect(idx) => self.shelf.toggle_select(idx),
            ShelfPanelAction::SelectAll => self.shelf.select_all(),
            ShelfPanelAction::ClearSelection => self.shelf.clear_selection(),
            ShelfPanelAction::PrevPage => self.shelf.prev_page(),
            ShelfPanelAction::NextPage => self.shelf.next_page(),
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

/// View function for the persistent Floating Pin Box overlay.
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

/// Poll hook for the persistent Floating Pin Box overlay (drains thumbnails & hover-collapse timer).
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

fn file_parent_hint(path: &Path) -> String {
    let raw = path
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Pinned file".to_owned());
    if raw.chars().count() <= 20 {
        raw
    } else {
        let mut out: String = raw.chars().take(19).collect();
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

fn file_type_tint(path: &Path, accent: Color) -> Color {
    if path.is_dir() {
        return Color::srgb(0x6366F1);
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" => Color::srgb(0xF43F5E),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "ico" | "avif"
        | "heic" | "heif" | "svg" => Color::srgb(0x38BDF8),
        "mp4" | "mov" | "mkv" | "webm" | "avi" => Color::srgb(0xA855F7),
        "mp3" | "wav" | "m4a" | "flac" | "ogg" | "aac" => Color::srgb(0x06B6D4),
        "zip" | "tar" | "gz" | "7z" | "rar" => Color::srgb(0xF59E0B),
        "txt" | "md" | "rs" | "ts" | "tsx" | "js" | "json" | "toml" | "py" | "csv" => {
            Color::srgb(0x10B981)
        }
        _ => accent,
    }
}

fn accent_on_fill_color(accent: Color) -> Color {
    let luma = 0.299 * accent.r + 0.587 * accent.g + 0.114 * accent.b;
    if luma > 0.62 {
        Color::srgb(0x0B0D12)
    } else {
        Color::srgb(0xFFFFFF)
    }
}

fn render_file_thumb(
    path: &Path,
    thumb: Option<&Pixels>,
    accent: Color,
    w: f32,
    h: f32,
    radius: f32,
    key: String,
) -> El {
    let tint = file_type_tint(path, accent);
    if let Some(px) = thumb {
        return el()
            .key(key)
            .size(w, h)
            .radius(radius)
            .pixels_fit(px, SurfaceFit::Fill)
            .border(1.0, SPECULAR_RIM);
    }
    let ext = file_ext_badge(path);
    row()
        .key(key)
        .size(w, h)
        .center()
        .radius(radius)
        .fill(tint.alpha(0.18))
        .border(1.0, tint.alpha(0.42))
        .child(text(ext).font(badge()).color(tint))
}

fn render_collapsed_pin_box<S: 'static>(
    shelf: &FileShelfState,
    look: LookConfig,
    get_shelf: fn(&S) -> &FileShelfState,
    get_shelf_mut: fn(&mut S) -> &mut FileShelfState,
    on_drag_end: impl Fn(&mut S, DragOutcome, &mut Tx) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
    let count = shelf.pinned_files.len();

    let preview_area = if count == 0 {
        col()
            .key("pin-dock-empty-box")
            .size(84.0, 74.0)
            .center()
            .gap(3.0)
            .radius(RADIUS_CARD)
            .fill(CARD_BG)
            .border(
                1.0,
                if shelf.drop_hover {
                    accent.alpha(0.9)
                } else {
                    HAIRLINE
                },
            )
            .child(text("+").font(title()).color(accent))
            .child(text("Drop files").font(caption()).color(LABEL_SECONDARY))
    } else if count == 1 {
        let p = &shelf.pinned_files[0];
        render_file_thumb(
            p,
            shelf.thumbnails.get(p),
            accent,
            84.0,
            74.0,
            RADIUS_CARD,
            "pin-dock-collage-0".to_owned(),
        )
    } else if count == 2 {
        let p0 = &shelf.pinned_files[0];
        let p1 = &shelf.pinned_files[1];
        row()
            .key("pin-dock-collage-2")
            .size(84.0, 74.0)
            .gap(4.0)
            .child(render_file_thumb(
                p0,
                shelf.thumbnails.get(p0),
                accent,
                40.0,
                74.0,
                8.0,
                "pin-dock-collage-0".to_owned(),
            ))
            .child(render_file_thumb(
                p1,
                shelf.thumbnails.get(p1),
                accent,
                40.0,
                74.0,
                8.0,
                "pin-dock-collage-1".to_owned(),
            ))
    } else {
        let tile = |i: usize| {
            if i == 3 && count > 4 {
                let extra = count - 3;
                return row()
                    .key("pin-dock-collage-more")
                    .size(40.0, 35.0)
                    .center()
                    .radius(7.0)
                    .fill(accent.alpha(0.22))
                    .border(1.0, accent.alpha(0.5))
                    .child(text(format!("+{extra}")).font(badge()).color(LABEL_PRIMARY));
            }
            let p = &shelf.pinned_files[i];
            render_file_thumb(
                p,
                shelf.thumbnails.get(p),
                accent,
                40.0,
                35.0,
                7.0,
                format!("pin-dock-collage-{i}"),
            )
        };
        let mut grid = col().key("pin-dock-collage-grid").size(84.0, 74.0).gap(4.0);
        grid = grid.child(row().gap(4.0).child(tile(0)).child(tile(1)));
        let bottom = if count >= 4 {
            row().gap(4.0).child(tile(2)).child(tile(3))
        } else {
            let p2 = &shelf.pinned_files[2];
            row().child(render_file_thumb(
                p2,
                shelf.thumbnails.get(p2),
                accent,
                84.0,
                35.0,
                7.0,
                "pin-dock-collage-2".to_owned(),
            ))
        };
        grid.child(bottom)
    };

    let footer_label = if shelf.drop_hover {
        "+ Drop to pin".to_owned()
    } else if count == 0 {
        "Pin Box".to_owned()
    } else if count == 1 {
        "1 pinned".to_owned()
    } else {
        format!("{count} pinned")
    };

    let mut box_card = col()
        .key("pin-dock-box")
        .role("button")
        .label(footer_label.clone())
        .size(102.0, 114.0)
        .px(8.0)
        .py(8.0)
        .gap(6.0)
        .center()
        .radius(RADIUS_SHEET)
        .fill(sheet_bg(look.material))
        .border(
            1.5,
            if shelf.drop_hover || shelf.dragging_batch {
                accent.alpha(0.88)
            } else {
                SPECULAR_RIM
            },
        )
        .opacity(if shelf.dragging_batch { 0.45 } else { 1.0 })
        .cursor(if count > 0 {
            Cursor::Grab
        } else {
            Cursor::Default
        })
        .drag_out(move |s: &S| get_shelf(s).build_batch_drag_item())
        .on_drag_start(move |s: &mut S, _| {
            get_shelf_mut(s).start_batch_drag();
        })
        .on_drag_end(move |s: &mut S, outcome, tx| {
            on_drag_end(s, outcome, tx);
        })
        .child(preview_area)
        .child(
            row()
                .w_full()
                .center()
                .gap(4.0)
                .child(el().size(6.0, 6.0).radius(RADIUS_PILL).fill(
                    if count > 0 || shelf.drop_hover {
                        accent
                    } else {
                        LABEL_TERTIARY
                    },
                ))
                .child(
                    text(footer_label)
                        .key("pin-dock-label")
                        .font(caption())
                        .color(if shelf.drop_hover {
                            accent
                        } else {
                            LABEL_PRIMARY
                        }),
                ),
        );

    if count > 0 {
        box_card = box_card.child(
            row()
                .key("pin-dock-count-badge")
                .absolute(72.0, 4.0)
                .h(18.0)
                .px(6.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(accent)
                .child(
                    text(format!("{count}"))
                        .font(badge())
                        .color(accent_on_fill_color(accent)),
                ),
        );
    }

    with_sheet_material(box_card, look.material)
}

#[allow(clippy::too_many_arguments)]
fn render_expanded_pin_panel<S: 'static>(
    shelf: &FileShelfState,
    look: LookConfig,
    prefix: &'static str,
    show_close: bool,
    get_shelf: fn(&S) -> &FileShelfState,
    get_shelf_mut: fn(&mut S) -> &mut FileShelfState,
    on_action: impl Fn(&mut S, ShelfPanelAction) + Copy + 'static,
    on_drag_end: impl Fn(&mut S, DragOutcome, &mut Tx) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
    let count = shelf.pinned_files.len();
    let sel_count = shelf.selected_count();
    let all_sel = shelf.all_selected();
    let batch_count = if sel_count > 0 { sel_count } else { count };

    let mut header = row()
        .key(format!("{prefix}-header"))
        .w_full()
        .center_y()
        .gap(6.0)
        .child(
            col()
                .grow(1.0)
                .gap(2.0)
                .child(
                    text(format!("Pinned · {count}"))
                        .key(format!("{prefix}-title"))
                        .font(title())
                        .color(LABEL_PRIMARY),
                )
                .child(
                    text(if shelf.drop_hover {
                        "Release to pin more files"
                    } else {
                        "Drag one file or grab all together"
                    })
                    .key(format!("{prefix}-subtitle"))
                    .font(subtitle())
                    .color(if shelf.drop_hover {
                        accent
                    } else {
                        LABEL_SECONDARY
                    }),
                ),
        );

    if count > 0 {
        let sel_label = if all_sel { "Deselect" } else { "Select All" };
        let sel_act = if all_sel {
            ShelfPanelAction::ClearSelection
        } else {
            ShelfPanelAction::SelectAll
        };
        header = header.child(
            row()
                .key(format!("{prefix}-select-all"))
                .role("button")
                .label(sel_label)
                .h(26.0)
                .px(9.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(if all_sel {
                    accent.alpha(0.22)
                } else {
                    CONTROL_BG
                })
                .border(1.0, if all_sel { accent.alpha(0.6) } else { HAIRLINE })
                .on_press(move |s: &mut S| on_action(s, sel_act))
                .child(text(sel_label).font(caption()).color(if all_sel {
                    accent
                } else {
                    LABEL_PRIMARY
                })),
        );
    }

    header = header.child(
        row()
            .key(format!("{prefix}-clear-btn"))
            .role("button")
            .label("Clear")
            .h(26.0)
            .px(9.0)
            .center()
            .radius(RADIUS_PILL)
            .fill(CONTROL_BG)
            .border(1.0, HAIRLINE)
            .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::ClearAll))
            .child(text("Clear").font(caption()).color(LABEL_SECONDARY)),
    );

    if show_close {
        header = header.child(
            row()
                .key(format!("{prefix}-close-btn"))
                .role("button")
                .label("Close")
                .h(26.0)
                .px(9.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(CONTROL_BG)
                .border(1.0, SPECULAR_RIM)
                .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::Close))
                .child(text("Close").font(caption()).color(LABEL_PRIMARY)),
        );
    }

    let mut list = col().key(format!("{prefix}-list")).w_full().gap(7.0);

    if shelf.pinned_files.is_empty() {
        list = list.child(
            col()
                .key(format!("{prefix}-empty"))
                .w_full()
                .h(96.0)
                .center()
                .gap(4.0)
                .radius(RADIUS_CARD)
                .fill(CARD_BG)
                .border(1.0, if shelf.drop_hover { accent } else { HAIRLINE })
                .child(
                    text("Drop images, PDFs, or files here")
                        .font(body_semibold())
                        .color(LABEL_SECONDARY),
                )
                .child(
                    text("Or drag onto the Ring and choose Pin")
                        .font(caption())
                        .color(LABEL_TERTIARY),
                ),
        );
    } else {
        // Multi-file drag bar: drag all pinned files (or checked subset) out in one gesture.
        let batch_title = if sel_count > 0 {
            format!("Drag Selected ({sel_count})")
        } else if count == 1 {
            "Drag File Out".to_owned()
        } else {
            format!("Drag All ({count})")
        };
        let batch_bar = row()
            .key(format!("{prefix}-drag-batch"))
            .role("button")
            .label(batch_title.clone())
            .w_full()
            .h(38.0)
            .px(12.0)
            .gap(8.0)
            .center_y()
            .radius(RADIUS_CARD)
            .fill(if shelf.dragging_batch {
                accent.alpha(0.32)
            } else {
                accent.alpha(0.18)
            })
            .border(1.0, accent.alpha(0.55))
            .opacity(if shelf.dragging_batch { 0.42 } else { 1.0 })
            .cursor(Cursor::Grab)
            .drag_out(move |s: &S| get_shelf(s).build_batch_drag_item())
            .on_drag_start(move |s: &mut S, _| {
                get_shelf_mut(s).start_batch_drag();
            })
            .on_drag_end(move |s: &mut S, outcome, tx| {
                on_drag_end(s, outcome, tx);
            })
            .child(text("⠿").font(body_semibold()).color(accent))
            .child(
                text(batch_title)
                    .grow(1.0)
                    .font(body_semibold())
                    .color(LABEL_PRIMARY),
            )
            .child(
                row()
                    .h(20.0)
                    .px(7.0)
                    .center()
                    .radius(RADIUS_PILL)
                    .fill(accent.alpha(0.24))
                    .child(
                        text(format!("{batch_count} → drop"))
                            .font(badge())
                            .color(accent),
                    ),
            );
        list = list.child(batch_bar);

        let start = shelf.page * PIN_ROWS_PER_PAGE;
        let end = (start + PIN_ROWS_PER_PAGE).min(count);

        for (idx, path) in shelf.pinned_files[start..end].iter().enumerate() {
            let abs_idx = start + idx;
            let is_dragging = shelf.dragging_idx == Some(abs_idx)
                || (shelf.dragging_batch && shelf.dragging_paths.iter().any(|p| p == path));
            let is_sel = shelf.is_selected(path);
            let name = file_display_name(path, 22);
            let parent = file_parent_hint(path);

            let checkbox = row()
                .key(format!("{prefix}-select-{abs_idx}"))
                .role("checkbox")
                .label(format!("Select {name}"))
                .size(22.0, 22.0)
                .center()
                .radius(6.0)
                .fill(if is_sel { accent } else { CONTROL_BG })
                .border(1.0, if is_sel { accent } else { HAIRLINE })
                .on_press(move |s: &mut S| {
                    on_action(s, ShelfPanelAction::ToggleSelect(abs_idx));
                })
                .child(
                    text(if is_sel { "✓" } else { "" })
                        .font(badge())
                        .color(accent_on_fill_color(accent)),
                );

            let chip = row()
                .key(format!("{prefix}-chip-{abs_idx}"))
                .role("button")
                .label(name.clone())
                .grow(1.0)
                .h(48.0)
                .px(8.0)
                .gap(9.0)
                .center_y()
                .radius(RADIUS_CARD)
                .fill(if is_dragging {
                    accent.alpha(0.18)
                } else if is_sel {
                    accent.alpha(0.10)
                } else {
                    CARD_BG
                })
                .border(
                    1.0,
                    if is_dragging {
                        accent.alpha(0.72)
                    } else if is_sel {
                        accent.alpha(0.45)
                    } else {
                        HAIRLINE
                    },
                )
                .cursor(Cursor::Grab)
                .opacity(if is_dragging { 0.34 } else { 1.0 })
                .drag_out(move |s: &S| get_shelf(s).build_single_drag_item(abs_idx))
                .on_drag_start(move |s: &mut S, _| {
                    get_shelf_mut(s).start_single_drag(abs_idx);
                })
                .on_drag_end(move |s: &mut S, outcome, tx| {
                    on_drag_end(s, outcome, tx);
                })
                .child(render_file_thumb(
                    path,
                    shelf.thumbnails.get(path),
                    accent,
                    36.0,
                    36.0,
                    RADIUS_CONTROL,
                    format!("{prefix}-thumb-{abs_idx}"),
                ))
                .child(
                    col()
                        .grow(1.0)
                        .gap(1.5)
                        .child(text(name).font(body_semibold()).color(LABEL_PRIMARY))
                        .child(
                            text(format!("{parent} · Drag out"))
                                .font(caption())
                                .color(LABEL_SECONDARY),
                        ),
                );

            let remove_btn = row()
                .key(format!("{prefix}-remove-{abs_idx}"))
                .role("button")
                .label("Remove")
                .size(26.0, 26.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(CONTROL_BG)
                .border(1.0, HAIRLINE)
                .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::Remove(abs_idx)))
                .child(text("×").font(body_semibold()).color(LABEL_SECONDARY));

            let chip_row = row()
                .key(format!("{prefix}-row-{abs_idx}"))
                .w_full()
                .h(48.0)
                .gap(7.0)
                .center_y()
                .child(checkbox)
                .child(chip)
                .child(remove_btn);

            list = list.child(chip_row);
        }

        if count > PIN_ROWS_PER_PAGE {
            let pages = shelf.page_count();
            let cur = shelf.page + 1;
            list = list.child(
                row()
                    .key(format!("{prefix}-pager"))
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(
                        row()
                            .key(format!("{prefix}-prev-page"))
                            .role("button")
                            .label("Previous page")
                            .h(24.0)
                            .px(10.0)
                            .center()
                            .radius(RADIUS_PILL)
                            .fill(CONTROL_BG)
                            .border(1.0, HAIRLINE)
                            .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::PrevPage))
                            .child(text("‹ Prev").font(caption()).color(LABEL_PRIMARY)),
                    )
                    .child(
                        text(format!("Page {cur} / {pages}"))
                            .grow(1.0)
                            .font(caption())
                            .color(LABEL_SECONDARY),
                    )
                    .child(
                        row()
                            .key(format!("{prefix}-next-page"))
                            .role("button")
                            .label("Next page")
                            .h(24.0)
                            .px(10.0)
                            .center()
                            .radius(RADIUS_PILL)
                            .fill(CONTROL_BG)
                            .border(1.0, HAIRLINE)
                            .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::NextPage))
                            .child(text("Next ›").font(caption()).color(LABEL_PRIMARY)),
                    ),
            );
        }
    }

    let footer_text = match shelf.last_drag_outcome {
        Some(outcome) => format!("Last drag: {outcome:?} · Drop more files here anytime"),
        None => "Drop more files here · Drag one or all into any app".to_owned(),
    };

    let footer = row()
        .key(format!("{prefix}-footer"))
        .w_full()
        .center_y()
        .gap(6.0)
        .child(
            el().size(6.0, 6.0)
                .radius(RADIUS_PILL)
                .fill(accent.alpha(0.85)),
        )
        .child(text(footer_text).font(caption()).color(LABEL_TERTIARY));

    with_sheet_material(
        col()
            .key(format!("{prefix}-panel"))
            .w_full()
            .px(16.0)
            .py(14.0)
            .gap(10.0)
            .radius(RADIUS_SHEET)
            .fill(sheet_bg(look.material))
            .border(
                1.0,
                if shelf.drop_hover {
                    accent.alpha(0.85)
                } else {
                    SPECULAR_RIM
                },
            )
            .child(header)
            .child(list)
            .child(footer),
        look.material,
    )
}

/// Renders the persistent Floating Pin Box overlay (collapsed compact thumbnail box when idle,
/// smoothly expanded into the full multi-select & drag-out drawer on hover).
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
        render_expanded_pin_panel(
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
        render_collapsed_pin_box(shelf, look, get_shelf, get_shelf_mut, on_drag_end)
    };

    col()
        .key("pin-dock-root")
        .w_full()
        .h_full()
        .px(8.0)
        .py(8.0)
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

/// Renders the macOS Dark Vibrancy File Shelf sheet inside the Ring overlay, upgraded with
/// live image thumbnails, multi-file selection, batch drag-out, individual drag-out, and drop-in.
pub fn render_file_shelf_panel<S: 'static>(
    shelf: &FileShelfState,
    look: LookConfig,
    get_shelf: fn(&S) -> &FileShelfState,
    get_shelf_mut: fn(&mut S) -> &mut FileShelfState,
    on_action: impl Fn(&mut S, ShelfPanelAction) + Copy + 'static,
    on_drop: impl Fn(&mut S, &[PathBuf], &mut Tx) + Copy + 'static,
) -> El {
    let panel = render_expanded_pin_panel(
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
        .on_drop_hover(move |s: &mut S, over, _tx| {
            get_shelf_mut(s).drop_hover = over;
        })
        .on_drop_files(move |s: &mut S, files, tx| {
            get_shelf_mut(s).drop_hover = false;
            on_drop(s, files, tx);
        })
        .child(panel)
}
