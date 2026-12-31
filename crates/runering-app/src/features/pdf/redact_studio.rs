use std::path::PathBuf;

use rune::shape::{LineCap, Shape};
use rune::{canvas, col, el, row, text, Color, Drag, El, Phase, Pixels, Tx};
use runering_core::{LookConfig, SliceAction};
use runering_workers::tools::pdf::{PageRedaction, PdfPagePreview, RedactionStyle};

use crate::features::studios::chrome::{
    filename_label, fit_rect_centered, studio_footer, studio_header,
};
use crate::features::studios::StudioAction;
use crate::ring::accent_to_color;
use crate::ui::theme::{
    active_segment_fill, badge, body_semibold, sheet_bg, subtitle, with_sheet_material, CONTROL_BG,
    HAIRLINE, LABEL_PRIMARY, LABEL_SECONDARY, LABEL_TERTIARY, RADIUS_CONTROL, RADIUS_SHEET,
    SEGMENT_TRACK_BG, SPECULAR_RIM, SYSTEM_BLUE, SYSTEM_RED,
};

pub const PDF_STUDIO_SIZE: (f32, f32) = (740.0, 600.0);
const PDF_CHROME_H: f32 = 116.0;
const CLICK_THRESHOLD_PX: f32 = 5.0;
const MIN_BOX_PX: f32 = 4.0;
const BOX_HIT_PAD_PX: f32 = 4.0;

/// Computes responsive `(width, height)` for the PDF Redaction Studio so it maximizes
/// PDF page readability while preserving equal top & bottom screen padding.
pub fn pdf_studio_size_for_display(display_logical_height: Option<f32>) -> (f32, f32) {
    let h = match display_logical_height {
        Some(dh) if dh.is_finite() && dh > 0.0 => (dh - 48.0).clamp(480.0, 800.0).round(),
        _ => PDF_STUDIO_SIZE.1,
    };
    (PDF_STUDIO_SIZE.0, h)
}

/// A single normalized `[0.0..=1.0]` redaction box on a PDF page.
#[derive(Clone, Debug, PartialEq)]
pub struct RedactionBox {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub is_ai: bool,
    pub active: bool,
    pub label: String,
}

/// Decoded preview raster and associated redaction boxes for one PDF page.
#[derive(Clone, Debug)]
pub struct PdfPageVisual {
    pub pixels: Pixels,
    pub width: u32,
    pub height: u32,
    pub boxes: Vec<RedactionBox>,
}

/// Reversible edit recorded in the PDF Redaction Studio undo stack.
#[derive(Clone, Debug)]
pub enum PdfRedactEdit {
    AddBox {
        page: usize,
        box_id: u64,
    },
    ToggleBox {
        page: usize,
        box_id: u64,
        prev_active: bool,
    },
    ClearPage {
        page: usize,
        prev_boxes: Vec<RedactionBox>,
    },
}

/// State for the interactive PDF Redaction Mini Studio.
#[derive(Clone, Debug)]
pub struct PdfRedactState {
    pub seq: u64,
    pub input: PathBuf,
    pub slice_idx: usize,
    pub slice: SliceAction,
    pub loading: bool,
    pub error: Option<String>,
    pub pages: Vec<PdfPageVisual>,
    pub current_page: usize,
    pub style: RedactionStyle,
    pub history: Vec<PdfRedactEdit>,
    pub next_box_id: u64,
    pub drag_start: Option<[f32; 2]>,
    pub drag_current: Option<[f32; 2]>,
}

impl PdfRedactState {
    pub fn new(seq: u64, input: PathBuf, slice_idx: usize, slice: SliceAction) -> Self {
        Self {
            seq,
            input,
            slice_idx,
            slice,
            loading: true,
            error: None,
            pages: Vec::new(),
            current_page: 0,
            style: RedactionStyle::SolidBlack,
            history: Vec::new(),
            next_box_id: 1,
            drag_start: None,
            drag_current: None,
        }
    }

    pub fn load_pages(&mut self, previews: Vec<PdfPagePreview>) {
        self.loading = false;
        self.error = None;
        self.pages.clear();
        self.current_page = 0;
        self.history.clear();
        self.drag_start = None;
        self.drag_current = None;

        for preview in previews {
            let mut boxes = Vec::with_capacity(preview.ai_boxes.len());
            for ai_box in preview.ai_boxes {
                let id = self.next_box_id;
                self.next_box_id = self.next_box_id.saturating_add(1);
                boxes.push(RedactionBox {
                    id,
                    x: ai_box.x.clamp(0.0, 1.0),
                    y: ai_box.y.clamp(0.0, 1.0),
                    w: ai_box.w.clamp(0.0, 1.0),
                    h: ai_box.h.clamp(0.0, 1.0),
                    is_ai: true,
                    active: true,
                    label: ai_box.label,
                });
            }
            self.pages.push(PdfPageVisual {
                pixels: Pixels::from_rgba(preview.width, preview.height, preview.rgba),
                width: preview.width,
                height: preview.height,
                boxes,
            });
        }

        if self.pages.is_empty() {
            self.error = Some("PDF contains no renderable pages".to_owned());
        }
    }

    pub fn prev_page(&mut self) {
        if self.current_page > 0 {
            self.current_page -= 1;
            self.drag_start = None;
            self.drag_current = None;
        }
    }

    pub fn next_page(&mut self) {
        if self.current_page + 1 < self.pages.len() {
            self.current_page += 1;
            self.drag_start = None;
            self.drag_current = None;
        }
    }

    pub fn set_style(&mut self, style: RedactionStyle) {
        self.style = style;
    }

    pub fn clear_current_page(&mut self) {
        let Some(page) = self.pages.get_mut(self.current_page) else {
            return;
        };
        if page.boxes.is_empty() {
            return;
        }
        let prev_boxes = std::mem::take(&mut page.boxes);
        self.history.push(PdfRedactEdit::ClearPage {
            page: self.current_page,
            prev_boxes,
        });
    }

    pub fn undo(&mut self) -> bool {
        let Some(edit) = self.history.pop() else {
            return false;
        };
        match edit {
            PdfRedactEdit::AddBox { page, box_id } => {
                if let Some(p) = self.pages.get_mut(page) {
                    p.boxes.retain(|b| b.id != box_id);
                    self.current_page = page;
                }
            }
            PdfRedactEdit::ToggleBox {
                page,
                box_id,
                prev_active,
            } => {
                if let Some(p) = self.pages.get_mut(page) {
                    if let Some(b) = p.boxes.iter_mut().find(|b| b.id == box_id) {
                        b.active = prev_active;
                    }
                    self.current_page = page;
                }
            }
            PdfRedactEdit::ClearPage { page, prev_boxes } => {
                if let Some(p) = self.pages.get_mut(page) {
                    p.boxes = prev_boxes;
                    self.current_page = page;
                }
            }
        }
        true
    }

    pub fn active_redaction_count(&self) -> usize {
        self.pages
            .iter()
            .flat_map(|p| p.boxes.iter())
            .filter(|b| b.active)
            .count()
    }

    pub fn collect_active_redactions(&self) -> Vec<PageRedaction> {
        let mut out = Vec::new();
        for (page_index, page) in self.pages.iter().enumerate() {
            for b in &page.boxes {
                if b.active {
                    out.push(PageRedaction {
                        page_index,
                        x: b.x,
                        y: b.y,
                        w: b.w,
                        h: b.h,
                    });
                }
            }
        }
        out
    }

    pub fn fitted_page_rect_in(&self, stage_w: f32, stage_h: f32) -> (f32, f32, f32, f32) {
        let (pw, ph) = self
            .pages
            .get(self.current_page)
            .map(|p| (p.width.max(1) as f32, p.height.max(1) as f32))
            .unwrap_or((stage_w, stage_h));
        fit_rect_centered(pw, ph, stage_w, stage_h)
    }

    pub fn handle_drag(&mut self, d: &Drag) {
        self.handle_drag_event(d.phase, d.x, d.y, d.w, d.h, d.cancelled());
    }

    pub fn handle_drag_event(
        &mut self,
        phase: Phase,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        cancelled: bool,
    ) {
        if self.loading || self.pages.is_empty() || w <= 0.0 || h <= 0.0 {
            return;
        }
        let cx = x.clamp(0.0, w);
        let cy = y.clamp(0.0, h);

        match phase {
            Phase::Down => {
                self.drag_start = Some([cx, cy]);
                self.drag_current = Some([cx, cy]);
            }
            Phase::Move => {
                if self.drag_start.is_some() {
                    self.drag_current = Some([cx, cy]);
                }
            }
            Phase::Up => {
                let start = self.drag_start.take();
                self.drag_current = None;
                if cancelled {
                    return;
                }
                let Some([sx, sy]) = start else {
                    return;
                };
                let dx = cx - sx;
                let dy = cy - sy;
                let dist = (dx * dx + dy * dy).sqrt();

                if dist < CLICK_THRESHOLD_PX {
                    let nx = cx / w;
                    let ny = cy / h;
                    let pad_x = BOX_HIT_PAD_PX / w;
                    let pad_y = BOX_HIT_PAD_PX / h;
                    let page_idx = self.current_page;
                    if let Some(page) = self.pages.get_mut(page_idx) {
                        if let Some(hit) = page.boxes.iter_mut().rev().find(|b| {
                            nx >= b.x - pad_x
                                && nx <= b.x + b.w + pad_x
                                && ny >= b.y - pad_y
                                && ny <= b.y + b.h + pad_y
                        }) {
                            let prev_active = hit.active;
                            let box_id = hit.id;
                            hit.active = !hit.active;
                            self.history.push(PdfRedactEdit::ToggleBox {
                                page: page_idx,
                                box_id,
                                prev_active,
                            });
                        }
                    }
                } else {
                    let left = sx.min(cx);
                    let top = sy.min(cy);
                    let bw_px = (cx - sx).abs();
                    let bh_px = (cy - sy).abs();
                    if bw_px >= MIN_BOX_PX && bh_px >= MIN_BOX_PX {
                        let page_idx = self.current_page;
                        if let Some(page) = self.pages.get_mut(page_idx) {
                            let box_id = self.next_box_id;
                            self.next_box_id = self.next_box_id.saturating_add(1);
                            page.boxes.push(RedactionBox {
                                id: box_id,
                                x: (left / w).clamp(0.0, 1.0),
                                y: (top / h).clamp(0.0, 1.0),
                                w: (bw_px / w).clamp(0.0, 1.0),
                                h: (bh_px / h).clamp(0.0, 1.0),
                                is_ai: false,
                                active: true,
                                label: "Manual".to_owned(),
                            });
                            self.history.push(PdfRedactEdit::AddBox {
                                page: page_idx,
                                box_id,
                            });
                        }
                    }
                }
            }
        }
    }
}

fn push_dashed_segment(
    mut shape: Shape,
    p0: [f32; 2],
    p1: [f32; 2],
    dash: f32,
    gap: f32,
    width: f32,
    color: Color,
) -> Shape {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let len = (dx * dx + dy * dy).sqrt();
    if len <= 0.5 {
        return shape;
    }
    let ux = dx / len;
    let uy = dy / len;
    let step = (dash + gap).max(1.0);
    let mut dist = 0.0_f32;
    while dist < len {
        let seg_end = (dist + dash).min(len);
        let a = [p0[0] + ux * dist, p0[1] + uy * dist];
        let b = [p0[0] + ux * seg_end, p0[1] + uy * seg_end];
        shape = shape.stroke_with(vec![a, b], false, width, LineCap::Butt, color);
        dist += step;
    }
    shape
}

/// Builds the GPU vector overlay showing active redaction boxes, un-redacted AI outlines,
/// and the live rubber-band selection rectangle.
pub fn build_pdf_redact_overlay_shape(
    boxes: &[RedactionBox],
    style: RedactionStyle,
    drag_start: Option<[f32; 2]>,
    drag_current: Option<[f32; 2]>,
    w: f32,
    h: f32,
) -> Shape {
    let mut shape = Shape::new();

    for b in boxes {
        let l = (b.x * w).clamp(0.0, w);
        let t = (b.y * h).clamp(0.0, h);
        let bw = (b.w * w).clamp(1.0, (w - l).max(1.0));
        let bh = (b.h * h).clamp(1.0, (h - t).max(1.0));
        let r = l + bw;
        let bot = t + bh;

        if b.active {
            match style {
                RedactionStyle::SolidBlack => {
                    shape = shape.rounded_rect([l, t, bw, bh], 2.0, Color::BLACK.alpha(0.96));
                }
                RedactionStyle::Blur => {
                    shape =
                        shape.rounded_rect([l, t, bw, bh], 3.0, Color::srgb(0x1E222B).alpha(0.84));
                    // Subtle frosted sheen bands inside blur preview boxes.
                    let sheen = Color::WHITE.alpha(0.10);
                    let mid_y = t + bh * 0.5;
                    shape = shape.stroke_with(
                        vec![[l + 2.0, mid_y], [(r - 2.0).max(l + 2.0), mid_y]],
                        false,
                        (bh * 0.28).clamp(1.5, 6.0),
                        LineCap::Butt,
                        sheen,
                    );
                }
            }
            let border_col = if b.is_ai {
                SYSTEM_BLUE
            } else {
                Color::WHITE.alpha(0.88)
            };
            shape = shape.stroke_with(
                vec![[l, t], [r, t], [r, bot], [l, bot]],
                true,
                1.5,
                LineCap::Round,
                border_col,
            );
        } else {
            // Un-redacted box: subtle tint + dashed outline so it can be clicked to re-redact.
            let tint = if b.is_ai {
                SYSTEM_BLUE.alpha(0.08)
            } else {
                Color::WHITE.alpha(0.06)
            };
            let dash_col = if b.is_ai {
                SYSTEM_BLUE.alpha(0.42)
            } else {
                Color::WHITE.alpha(0.32)
            };
            shape = shape.rounded_rect([l, t, bw, bh], 2.0, tint);
            shape = push_dashed_segment(shape, [l, t], [r, t], 4.5, 3.5, 1.25, dash_col);
            shape = push_dashed_segment(shape, [r, t], [r, bot], 4.5, 3.5, 1.25, dash_col);
            shape = push_dashed_segment(shape, [r, bot], [l, bot], 4.5, 3.5, 1.25, dash_col);
            shape = push_dashed_segment(shape, [l, bot], [l, t], 4.5, 3.5, 1.25, dash_col);
        }
    }

    if let (Some([sx, sy]), Some([cx, cy])) = (drag_start, drag_current) {
        let dx = cx - sx;
        let dy = cy - sy;
        if (dx * dx + dy * dy).sqrt() >= CLICK_THRESHOLD_PX {
            let l = sx.min(cx).clamp(0.0, w);
            let t = sy.min(cy).clamp(0.0, h);
            let bw = (cx - sx).abs().clamp(1.0, (w - l).max(1.0));
            let bh = (cy - sy).abs().clamp(1.0, (h - t).max(1.0));
            let r = l + bw;
            let bot = t + bh;

            shape = shape
                .rounded_rect([l, t, bw, bh], 2.0, SYSTEM_BLUE.alpha(0.18))
                .stroke_with(
                    vec![[l, t], [r, t], [r, bot], [l, bot]],
                    true,
                    1.6,
                    LineCap::Round,
                    SYSTEM_BLUE,
                );
        }
    }

    shape
}

pub fn render_pdf_redact_studio<S: 'static>(
    s: &PdfRedactState,
    studio_size: (f32, f32),
    look: LookConfig,
    on_action: impl Fn(&mut S, StudioAction, &mut Tx) + Copy + 'static,
    on_pdf_drag: impl Fn(&mut S, &Drag, &mut Tx) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
    let fname = filename_label(&s.input);
    let total_pages = s.pages.len();
    let can_save = !s.loading && s.error.is_none() && total_pages > 0;
    let (studio_w, studio_h) = studio_size;
    let stage_w = (studio_w - 32.0).max(320.0);
    let stage_h = (studio_h - PDF_CHROME_H).max(300.0);

    let count_badge = if can_save {
        Some(format!("{} redacted", s.active_redaction_count()))
    } else {
        None
    };

    // Stage container sized strictly to fit inside `studio_h` with zero bottom overflow.
    let mut stage = el()
        .key("pdf-redact-stage")
        .size(stage_w, stage_h)
        .radius(12.0)
        .fill(Color::srgb(0x0D0D10).alpha(0.96))
        .border(1.0, HAIRLINE)
        .clip_x();

    if s.loading {
        stage = stage.center().child(
            text("Rendering pages & scanning for PII…")
                .font(subtitle())
                .color(LABEL_SECONDARY),
        );
    } else if let Some(err) = &s.error {
        stage = stage.center().px(20.0).child(
            text(format!("Could not open PDF: {err}"))
                .font(subtitle())
                .color(SYSTEM_RED),
        );
    } else if let Some(page) = s.pages.get(s.current_page) {
        let (px_x, px_y, px_w, px_h) = s.fitted_page_rect_in(stage_w, stage_h);
        let overlay = build_pdf_redact_overlay_shape(
            &page.boxes,
            s.style,
            s.drag_start,
            s.drag_current,
            px_w,
            px_h,
        );

        stage = stage
            .child(
                el().key(format!("pdf-page-img-{}", s.current_page))
                    .absolute(px_x, px_y)
                    .size(px_w, px_h)
                    .pixels(&page.pixels),
            )
            .child(
                canvas(overlay)
                    .key("pdf-redact-overlay-canvas")
                    .absolute(px_x, px_y)
                    .size(px_w, px_h)
                    .hit()
                    .on_drag(move |state: &mut S, d: &mut Drag, tx: &mut Tx| {
                        on_pdf_drag(state, d, tx);
                    }),
            );
    }

    // Left footer controls: Page navigation + Solid/Blur toggle + Undo button.
    let can_prev = s.current_page > 0;
    let can_next = s.current_page + 1 < total_pages;

    let mut prev_btn = el().key("pdf-prev-page").px(8.0).py(4.0).radius(5.0).child(
        text("‹").font(body_semibold()).color(if can_prev {
            LABEL_PRIMARY
        } else {
            LABEL_TERTIARY
        }),
    );
    if can_prev {
        prev_btn = prev_btn.hit().on_press(move |state: &mut S, tx: &mut Tx| {
            on_action(state, StudioAction::PdfPrevPage, tx);
        });
    }

    let mut next_btn = el().key("pdf-next-page").px(8.0).py(4.0).radius(5.0).child(
        text("›").font(body_semibold()).color(if can_next {
            LABEL_PRIMARY
        } else {
            LABEL_TERTIARY
        }),
    );
    if can_next {
        next_btn = next_btn.hit().on_press(move |state: &mut S, tx: &mut Tx| {
            on_action(state, StudioAction::PdfNextPage, tx);
        });
    }

    let page_label = if total_pages > 0 {
        format!("{} / {}", s.current_page + 1, total_pages)
    } else {
        "0 / 0".to_owned()
    };

    let page_nav = row()
        .items_center()
        .gap(2.0)
        .px(3.0)
        .py(2.0)
        .radius(RADIUS_CONTROL)
        .fill(SEGMENT_TRACK_BG)
        .border(1.0, HAIRLINE)
        .child(prev_btn)
        .child(
            el().px(6.0)
                .child(text(page_label).font(badge()).color(LABEL_PRIMARY)),
        )
        .child(next_btn);

    let style_toggle = row()
        .items_center()
        .gap(3.0)
        .px(3.0)
        .py(3.0)
        .radius(RADIUS_CONTROL)
        .fill(SEGMENT_TRACK_BG)
        .border(1.0, HAIRLINE)
        .child(style_pill(
            "Solid",
            RedactionStyle::SolidBlack,
            s.style == RedactionStyle::SolidBlack,
            accent,
            on_action,
        ))
        .child(style_pill(
            "Blur",
            RedactionStyle::Blur,
            s.style == RedactionStyle::Blur,
            accent,
            on_action,
        ));

    let can_undo = !s.history.is_empty();
    let mut undo_btn = el()
        .key("pdf-redact-undo")
        .px(10.0)
        .py(6.0)
        .radius(RADIUS_CONTROL)
        .fill(CONTROL_BG)
        .border(1.0, HAIRLINE)
        .child(text("Undo").font(badge()).color(if can_undo {
            LABEL_PRIMARY
        } else {
            LABEL_TERTIARY
        }));
    if can_undo {
        undo_btn = undo_btn.hit().on_press(move |state: &mut S, tx: &mut Tx| {
            on_action(state, StudioAction::PdfUndo, tx);
        });
    }

    let can_clear = s
        .pages
        .get(s.current_page)
        .is_some_and(|p| !p.boxes.is_empty());
    let mut clear_btn = el()
        .key("pdf-redact-clear")
        .px(10.0)
        .py(6.0)
        .radius(RADIUS_CONTROL)
        .fill(CONTROL_BG)
        .border(1.0, HAIRLINE)
        .child(text("Clear").font(badge()).color(if can_clear {
            LABEL_PRIMARY
        } else {
            LABEL_TERTIARY
        }));
    if can_clear {
        clear_btn = clear_btn.hit().on_press(move |state: &mut S, tx: &mut Tx| {
            on_action(state, StudioAction::PdfClearPage, tx);
        });
    }

    let left_controls = row()
        .items_center()
        .gap(8.0)
        .child(page_nav)
        .child(style_toggle)
        .child(undo_btn)
        .child(clear_btn);

    let card = col()
        .key("pdf-redact-studio")
        .size(studio_w, studio_h)
        .px(16.0)
        .py(14.0)
        .gap(10.0)
        .radius(RADIUS_SHEET)
        .fill(sheet_bg(look.material))
        .border(1.0, SPECULAR_RIM)
        .child(studio_header(
            "shield",
            "Redact PDF",
            &fname,
            count_badge,
            accent,
            on_action,
        ))
        .child(stage)
        .child(studio_footer(
            left_controls,
            "Save PDF",
            can_save,
            SYSTEM_BLUE,
            on_action,
        ));

    with_sheet_material(card, look.material)
}

fn style_pill<S: 'static>(
    label: &str,
    style: RedactionStyle,
    active: bool,
    accent: Color,
    on_action: impl Fn(&mut S, StudioAction, &mut Tx) + Copy + 'static,
) -> El {
    el().key(format!("pdf-style-{label}"))
        .px(9.0)
        .py(4.0)
        .radius(5.0)
        .fill(if active {
            active_segment_fill(accent)
        } else {
            Color::TRANSPARENT
        })
        .border(
            1.0,
            if active {
                SPECULAR_RIM
            } else {
                Color::TRANSPARENT
            },
        )
        .hit()
        .on_press(move |state: &mut S, tx: &mut Tx| {
            on_action(state, StudioAction::PdfSetStyle(style), tx);
        })
        .child(text(label).font(badge()).color(if active {
            LABEL_PRIMARY
        } else {
            LABEL_SECONDARY
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use runering_core::{SliceKind, ToolId};
    use runering_workers::tools::ai::NormalizedRedactionBox;

    fn sample_state_with_ai_box() -> PdfRedactState {
        let slice = SliceAction {
            id: "pdf-redact".to_owned(),
            label: "Redact".to_owned(),
            icon: "shield".to_owned(),
            kind: SliceKind::BuiltIn(ToolId::PdfRedact),
            hotkey_digit: Some(6),
        };
        let mut state = PdfRedactState::new(1, PathBuf::from("/tmp/contract.pdf"), 5, slice);
        state.load_pages(vec![PdfPagePreview {
            page_index: 0,
            width: 400,
            height: 500,
            rgba: vec![255; 400 * 500 * 4],
            ai_boxes: vec![NormalizedRedactionBox {
                x: 0.1,
                y: 0.2,
                w: 0.3,
                h: 0.1,
                label: "PII".to_owned(),
            }],
        }]);
        state
    }

    #[test]
    fn drag_draws_manual_box_and_undo_removes_it() {
        let mut state = sample_state_with_ai_box();
        assert_eq!(state.active_redaction_count(), 1);

        // Drag from (200, 300) to (320, 380) on a 400x500 canvas.
        state.handle_drag_event(Phase::Down, 200.0, 300.0, 400.0, 500.0, false);
        state.handle_drag_event(Phase::Move, 320.0, 380.0, 400.0, 500.0, false);
        state.handle_drag_event(Phase::Up, 320.0, 380.0, 400.0, 500.0, false);

        assert_eq!(state.pages[0].boxes.len(), 2);
        let manual = &state.pages[0].boxes[1];
        assert!(!manual.is_ai);
        assert!(manual.active);
        assert!((manual.x - 0.5).abs() < 1e-4);
        assert!((manual.y - 0.6).abs() < 1e-4);
        assert!((manual.w - 0.3).abs() < 1e-4);
        assert!((manual.h - 0.16).abs() < 1e-4);
        assert_eq!(state.active_redaction_count(), 2);

        // Undo removes the manual box.
        assert!(state.undo());
        assert_eq!(state.pages[0].boxes.len(), 1);
        assert_eq!(state.active_redaction_count(), 1);
        assert!(!state.undo());
    }

    #[test]
    fn click_toggles_ai_box_off_and_on_and_undo_restores_state() {
        let mut state = sample_state_with_ai_box();
        assert!(state.pages[0].boxes[0].active);

        // Click inside the AI box (x: 0.1..0.4 -> 40..160, y: 0.2..0.3 -> 100..150).
        state.handle_drag_event(Phase::Down, 80.0, 125.0, 400.0, 500.0, false);
        state.handle_drag_event(Phase::Up, 81.0, 126.0, 400.0, 500.0, false);

        assert!(!state.pages[0].boxes[0].active);
        assert_eq!(state.active_redaction_count(), 0);
        assert!(state.collect_active_redactions().is_empty());

        // Click the disabled AI box again to re-redact it.
        state.handle_drag_event(Phase::Down, 80.0, 125.0, 400.0, 500.0, false);
        state.handle_drag_event(Phase::Up, 80.0, 125.0, 400.0, 500.0, false);

        assert!(state.pages[0].boxes[0].active);
        assert_eq!(state.active_redaction_count(), 1);

        // Undo reverses the re-redact -> back to inactive.
        assert!(state.undo());
        assert!(!state.pages[0].boxes[0].active);

        // Undo reverses the initial un-redact -> back to active.
        assert!(state.undo());
        assert!(state.pages[0].boxes[0].active);
        assert!(!state.undo());
    }

    #[test]
    fn clear_page_and_undo_restores_all_boxes() {
        let mut state = sample_state_with_ai_box();
        state.clear_current_page();
        assert!(state.pages[0].boxes.is_empty());
        assert_eq!(state.active_redaction_count(), 0);

        assert!(state.undo());
        assert_eq!(state.pages[0].boxes.len(), 1);
        assert!(state.pages[0].boxes[0].active);
    }
}
