use std::path::{Path, PathBuf};

use rune::{Cursor, DragItem, DragOutcome, El, col, el, row, text};
use runering_core::LookConfig;

use crate::apple_theme::{
    CARD_BG, CONTROL_BG, HAIRLINE, LABEL_PRIMARY, LABEL_SECONDARY, LABEL_TERTIARY, RADIUS_CARD,
    RADIUS_CONTROL, RADIUS_PILL, RADIUS_SHEET, SHEET_BG, SPECULAR_RIM, SYSTEM_BLUE, badge,
    body_semibold, caption, subtitle, title,
};

/// State for the Floating File Shelf supporting outgoing `El::drag_out`.
#[derive(Clone, Debug, Default)]
pub struct FileShelfState {
    pub pinned_files: Vec<PathBuf>,
    pub dragging_idx: Option<usize>,
    pub last_drag_outcome: Option<DragOutcome>,
}

impl FileShelfState {
    /// Pins files onto the shelf, deduplicating while preserving insertion order.
    pub fn pin_files(&mut self, paths: &[PathBuf]) {
        for path in paths {
            if !self.pinned_files.iter().any(|existing| existing == path) {
                self.pinned_files.push(path.clone());
            }
        }
    }

    /// Removes the pinned file at `idx` if present, updating `dragging_idx` safely.
    pub fn remove(&mut self, idx: usize) {
        if idx >= self.pinned_files.len() {
            return;
        }
        self.pinned_files.remove(idx);
        self.dragging_idx = match self.dragging_idx {
            Some(d) if d == idx => None,
            Some(d) if d > idx => Some(d - 1),
            other => other,
        };
    }

    /// Clears all pinned files from the shelf.
    pub fn clear(&mut self) {
        self.pinned_files.clear();
        self.dragging_idx = None;
    }
}

/// Interactive actions emitted by the Floating File Shelf panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfPanelAction {
    Remove(usize),
    ClearAll,
    Close,
}

fn file_display_name(path: &Path) -> String {
    let raw = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    if raw.chars().count() <= 24 {
        raw
    } else {
        let mut out: String = raw.chars().take(23).collect();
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
    if raw.chars().count() <= 24 {
        raw
    } else {
        let mut out: String = raw.chars().take(23).collect();
        out.push('…');
        out
    }
}

fn file_ext_badge(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty())
        .map(|e| {
            let upper = e.to_ascii_uppercase();
            upper.chars().take(4).collect()
        })
        .unwrap_or_else(|| "FILE".to_owned())
}

/// Renders the macOS Dark Vibrancy Floating File Shelf sheet with `El::drag_out` file chips.
pub fn render_file_shelf_panel<S: 'static>(
    shelf: &FileShelfState,
    _look: LookConfig,
    get_shelf: fn(&S) -> &FileShelfState,
    get_shelf_mut: fn(&mut S) -> &mut FileShelfState,
    on_action: impl Fn(&mut S, ShelfPanelAction) + Copy + 'static,
) -> El {
    let accent = SYSTEM_BLUE;
    let count = shelf.pinned_files.len();

    let header = row()
        .key("shelf-header")
        .w_full()
        .center_y()
        .gap(6.0)
        .child(
            col()
                .grow(1.0)
                .gap(2.0)
                .child(
                    text(format!("File Shelf · {count} pinned"))
                        .key("shelf-title")
                        .font(title())
                        .color(LABEL_PRIMARY),
                )
                .child(
                    text("Drag any file chip out to another app")
                        .key("shelf-subtitle")
                        .font(subtitle())
                        .color(LABEL_SECONDARY),
                ),
        )
        .child(
            row()
                .key("shelf-clear-btn")
                .role("button")
                .label("Clear All")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(CONTROL_BG)
                .border(1.0, HAIRLINE)
                .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::ClearAll))
                .child(
                    text("Clear All")
                        .font(caption())
                        .color(LABEL_SECONDARY),
                ),
        )
        .child(
            row()
                .key("shelf-close-btn")
                .role("button")
                .label("Close")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(CONTROL_BG)
                .border(1.0, SPECULAR_RIM)
                .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::Close))
                .child(
                    text("Close")
                        .font(caption())
                        .color(LABEL_PRIMARY),
                ),
        );

    let mut list = col().key("shelf-list").w_full().grow(1.0).gap(8.0);

    if shelf.pinned_files.is_empty() {
        list = list.child(
            col()
                .key("shelf-empty")
                .w_full()
                .grow(1.0)
                .center()
                .gap(4.0)
                .radius(RADIUS_CARD)
                .fill(CARD_BG)
                .border(1.0, HAIRLINE)
                .child(
                    text("No files pinned yet")
                        .font(body_semibold())
                        .color(LABEL_SECONDARY),
                )
                .child(
                    text("Use Files → Pin to Shelf to stage files here")
                        .font(caption())
                        .color(LABEL_TERTIARY),
                ),
        );
    } else {
        for (idx, path) in shelf.pinned_files.iter().take(6).enumerate() {
            let is_dragging = shelf.dragging_idx == Some(idx);
            let ext = file_ext_badge(path);
            let name = file_display_name(path);
            let parent = file_parent_hint(path);

            let chip_row = row()
                .key(format!("shelf-row-{idx}"))
                .w_full()
                .h(48.0)
                .gap(8.0)
                .center_y()
                .child(
                    row()
                        .key(format!("shelf-chip-{idx}"))
                        .role("button")
                        .label(name.clone())
                        .grow(1.0)
                        .h(48.0)
                        .px(10.0)
                        .gap(10.0)
                        .center_y()
                        .radius(RADIUS_CARD)
                        .fill(if is_dragging {
                            accent.alpha(0.16)
                        } else {
                            CARD_BG
                        })
                        .border(
                            1.0,
                            if is_dragging {
                                accent.alpha(0.68)
                            } else {
                                HAIRLINE
                            },
                        )
                        .cursor(Cursor::Grab)
                        .opacity(if is_dragging { 0.34 } else { 1.0 })
                        .drag_out(move |s: &S| {
                            let p = get_shelf(s).pinned_files.get(idx)?;
                            Some(DragItem::new().file(p).allow_move())
                        })
                        .on_drag_start(move |s: &mut S, _| {
                            get_shelf_mut(s).dragging_idx = Some(idx);
                        })
                        .on_drag_end(move |s: &mut S, outcome, _| {
                            let sh = get_shelf_mut(s);
                            sh.dragging_idx = None;
                            sh.last_drag_outcome = Some(outcome);
                        })
                        .child(
                            row()
                                .key(format!("shelf-badge-{idx}"))
                                .w(40.0)
                                .h(24.0)
                                .center()
                                .radius(RADIUS_CONTROL)
                                .fill(accent.alpha(0.18))
                                .border(1.0, accent.alpha(0.36))
                                .child(
                                    text(ext)
                                        .font(badge())
                                        .color(accent),
                                ),
                        )
                        .child(
                            col()
                                .grow(1.0)
                                .gap(1.5)
                                .child(
                                    text(name)
                                        .font(body_semibold())
                                        .color(LABEL_PRIMARY),
                                )
                                .child(
                                    text(format!("{parent} · Drag out"))
                                        .font(caption())
                                        .color(LABEL_SECONDARY),
                                ),
                        ),
                )
                .child(
                    row()
                        .key(format!("shelf-remove-{idx}"))
                        .role("button")
                        .label("Remove")
                        .size(28.0, 28.0)
                        .center()
                        .radius(RADIUS_PILL)
                        .fill(CONTROL_BG)
                        .border(1.0, HAIRLINE)
                        .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::Remove(idx)))
                        .child(
                            text("×")
                                .font(body_semibold())
                                .color(LABEL_SECONDARY),
                        ),
                );

            list = list.child(chip_row);
        }
    }

    let footer_text = match shelf.last_drag_outcome {
        Some(outcome) => format!("Last drag: {outcome:?} · Drag chips out or press Esc to close"),
        None => "Drag chips into any app or file manager · Esc to close".to_owned(),
    };

    let footer = row()
        .key("shelf-footer")
        .w_full()
        .center_y()
        .gap(6.0)
        .child(
            el().size(6.0, 6.0)
                .radius(RADIUS_PILL)
                .fill(accent.alpha(0.85)),
        )
        .child(
            text(footer_text)
                .font(caption())
                .color(LABEL_TERTIARY),
        );

    el().key("shelf-panel-frame")
        .w_full()
        .h_full()
        .px(8.0)
        .py(8.0)
        .child(
            col()
                .key("shelf-panel")
                .w_full()
                .h_full()
                .px(18.0)
                .py(16.0)
                .gap(12.0)
                .radius(RADIUS_SHEET)
                .fill(SHEET_BG)
                .border(1.0, SPECULAR_RIM)
                .child(header)
                .child(list)
                .child(footer),
        )
}
