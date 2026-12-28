use std::path::{Path, PathBuf};

use rune::{Color, Cursor, DragItem, DragOutcome, El, TextStyle, col, el, row, text};
use runering_core::LookConfig;

use crate::radial::look_renderer::accent_to_color;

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

/// Renders the sleek dark Floating File Shelf card with `El::drag_out` file chips.
pub fn render_file_shelf_panel<S: 'static>(
    shelf: &FileShelfState,
    look: LookConfig,
    get_shelf: fn(&S) -> &FileShelfState,
    get_shelf_mut: fn(&mut S) -> &mut FileShelfState,
    on_action: impl Fn(&mut S, ShelfPanelAction) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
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
                        .font(TextStyle::new(13.5, 680.0))
                        .color(Color::WHITE),
                )
                .child(
                    text("Drag any file chip out to another app")
                        .key("shelf-subtitle")
                        .font(TextStyle::new(9.8, 500.0))
                        .color(Color::WHITE.alpha(0.60)),
                ),
        )
        .child(
            row()
                .key("shelf-clear-btn")
                .role("button")
                .label("Clear All")
                .h(26.0)
                .px(9.0)
                .center()
                .radius(13.0)
                .fill(Color::WHITE.alpha(0.08))
                .border(1.0, Color::WHITE.alpha(0.16))
                .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::ClearAll))
                .child(
                    text("Clear All")
                        .font(TextStyle::new(10.0, 600.0))
                        .color(Color::WHITE.alpha(0.86)),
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
                .radius(13.0)
                .fill(Color::WHITE.alpha(0.12))
                .border(1.0, Color::WHITE.alpha(0.20))
                .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::Close))
                .child(
                    text("Close")
                        .font(TextStyle::new(10.0, 620.0))
                        .color(Color::WHITE),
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
                .radius(12.0)
                .fill(Color::WHITE.alpha(0.04))
                .border(1.0, Color::WHITE.alpha(0.08))
                .child(
                    text("No files pinned yet")
                        .font(TextStyle::new(11.5, 580.0))
                        .color(Color::WHITE.alpha(0.68)),
                )
                .child(
                    text("Use Files → Pin to Shelf to stage files here")
                        .font(TextStyle::new(9.8, 480.0))
                        .color(Color::WHITE.alpha(0.45)),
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
                .gap(6.0)
                .center_y()
                .child(
                    row()
                        .key(format!("shelf-chip-{idx}"))
                        .role("button")
                        .label(name.clone())
                        .grow(1.0)
                        .h(48.0)
                        .px(10.0)
                        .gap(9.0)
                        .center_y()
                        .radius(12.0)
                        .fill(if is_dragging {
                            accent.alpha(0.18)
                        } else {
                            Color::WHITE.alpha(0.06)
                        })
                        .border(
                            1.0,
                            if is_dragging {
                                accent.alpha(0.75)
                            } else {
                                Color::WHITE.alpha(0.13)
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
                                .w(38.0)
                                .h(24.0)
                                .center()
                                .radius(7.0)
                                .fill(accent.alpha(0.20))
                                .border(1.0, accent.alpha(0.42))
                                .child(
                                    text(ext)
                                        .font(TextStyle::new(8.8, 700.0))
                                        .color(accent),
                                ),
                        )
                        .child(
                            col()
                                .grow(1.0)
                                .gap(1.5)
                                .child(
                                    text(name)
                                        .font(TextStyle::new(11.0, 600.0))
                                        .color(Color::WHITE.alpha(0.95)),
                                )
                                .child(
                                    text(format!("{parent} · Drag out"))
                                        .font(TextStyle::new(9.2, 480.0))
                                        .color(Color::WHITE.alpha(0.52)),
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
                        .radius(14.0)
                        .fill(Color::WHITE.alpha(0.07))
                        .border(1.0, Color::WHITE.alpha(0.14))
                        .on_press(move |s: &mut S| on_action(s, ShelfPanelAction::Remove(idx)))
                        .child(
                            text("×")
                                .font(TextStyle::new(13.0, 650.0))
                                .color(Color::WHITE.alpha(0.82)),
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
                .radius(3.0)
                .fill(accent.alpha(0.85)),
        )
        .child(
            text(footer_text)
                .font(TextStyle::new(9.2, 480.0))
                .color(Color::WHITE.alpha(0.52)),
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
                .radius(20.0)
                .fill(Color::srgb(0x0D111A).alpha(0.96))
                .border(1.0, Color::WHITE.alpha(0.16))
                .child(header)
                .child(list)
                .child(footer),
        )
}
