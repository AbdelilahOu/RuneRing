use std::collections::HashMap;

use rune::{col, el, row, text, Color, El};
use runering_core::LookConfig;
use runering_workers::{AiPackId, AiPackRegistry};

use crate::ring::accent_to_color;
use crate::ui::components::{
    format_byte_size, format_download_progress, render_progress_bar, truncate_preview,
};
use crate::ui::icons::slice_icon_el;
use crate::ui::theme::{
    badge, body_semibold, caption, on_accent_label, sheet_bg, subtitle, title,
    with_sheet_material, CARD_BG, CONTROL_BG, HAIRLINE, LABEL_PRIMARY, LABEL_SECONDARY,
    LABEL_TERTIARY, RADIUS_CARD, RADIUS_CONTROL, RADIUS_PILL, RADIUS_SHEET, SPECULAR_RIM,
    SYSTEM_GREEN, SYSTEM_RED,
};

/// UI status for an individual local AI model pack.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum AiPackUiStatus {
    #[default]
    Idle,
    Downloading {
        downloaded: u64,
        total: Option<u64>,
    },
    Installed(u64),
    Error(String),
}

/// Interactive actions emitted by the Local AI Packs Manager panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiPacksPanelAction {
    Download(AiPackId),
    Remove(AiPackId),
    BackToSettings,
    Close,
}

fn ai_pack_icon(id: AiPackId) -> &'static str {
    match id {
        AiPackId::BackgroundRemoval => "cutout",
        AiPackId::PdfOcr => "ocr",
        AiPackId::ShareSafelyPii => "shield",
        AiPackId::TinyAsrSpeech => "mic",
    }
}

fn ai_pack_slug(id: AiPackId) -> &'static str {
    match id {
        AiPackId::BackgroundRemoval => "rmbg",
        AiPackId::PdfOcr => "ocr",
        AiPackId::ShareSafelyPii => "pii",
        AiPackId::TinyAsrSpeech => "tinyasr",
    }
}

fn ai_pack_description(id: AiPackId) -> &'static str {
    match id {
        AiPackId::BackgroundRemoval => "Cutout subjects to transparent PNG",
        AiPackId::PdfOcr => "Extract text from PDFs & images",
        AiPackId::ShareSafelyPii => "Auto-blur faces, emails & secrets",
        AiPackId::TinyAsrSpeech => "Offline transcription & live dictation",
    }
}

/// Shared list of Local AI Pack cards (used inside `SettingsTab::AiPacks` and
/// the standalone `ActivePanel::AiPacks` sheet).
pub fn render_ai_packs_list<S: 'static>(
    statuses: &HashMap<AiPackId, AiPackUiStatus>,
    accent: Color,
    on_action: impl Fn(&mut S, AiPacksPanelAction) + Copy + 'static,
) -> El {
    let mut list = col().key("ai-packs-list").w_full().gap(6.0);

    for spec in AiPackRegistry::catalog() {
        let id = spec.id;
        let slug = ai_pack_slug(id);
        let status = statuses.get(&id).cloned().unwrap_or_default();
        let is_installed = matches!(status, AiPackUiStatus::Installed(_));
        let is_downloading = matches!(status, AiPackUiStatus::Downloading { .. });

        let (status_label, status_color, status_fill, status_border, progress_frac) = match &status
        {
            AiPackUiStatus::Idle => (
                if id == AiPackId::TinyAsrSpeech {
                    "Required for Transcribe & Dictate".to_owned()
                } else {
                    "Built-in Offline + Pack".to_owned()
                },
                LABEL_SECONDARY,
                CONTROL_BG,
                HAIRLINE,
                None,
            ),
            AiPackUiStatus::Downloading { downloaded, total } => {
                let (label, frac) = format_download_progress(*downloaded, *total);
                (
                    label,
                    accent,
                    accent.alpha(0.14),
                    accent.alpha(0.45),
                    Some(frac),
                )
            }
            AiPackUiStatus::Installed(bytes) => (
                format!("Installed · {}", format_byte_size(*bytes)),
                SYSTEM_GREEN,
                SYSTEM_GREEN.alpha(0.14),
                SYSTEM_GREEN.alpha(0.40),
                None,
            ),
            AiPackUiStatus::Error(msg) => (
                truncate_preview(msg, 28),
                SYSTEM_RED,
                SYSTEM_RED.alpha(0.14),
                SYSTEM_RED.alpha(0.40),
                None,
            ),
        };

        let action_btn = if is_installed {
            row()
                .key(format!("ai-pack-remove-{slug}"))
                .role("button")
                .label("Remove")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_CONTROL)
                .fill(SYSTEM_RED.alpha(0.14))
                .border(1.0, SYSTEM_RED.alpha(0.38))
                .on_press(move |s: &mut S| on_action(s, AiPacksPanelAction::Remove(id)))
                .child(text("Remove").font(badge()).color(SYSTEM_RED))
        } else if is_downloading {
            row()
                .key(format!("ai-pack-downloading-{slug}"))
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_CONTROL)
                .fill(accent.alpha(0.14))
                .border(1.0, accent.alpha(0.36))
                .child(text("Downloading…").font(badge()).color(accent))
        } else {
            row()
                .key(format!("ai-pack-download-{slug}"))
                .role("button")
                .label("Download")
                .h(26.0)
                .px(11.0)
                .center()
                .radius(RADIUS_CONTROL)
                .fill(accent)
                .on_press(move |s: &mut S| on_action(s, AiPacksPanelAction::Download(id)))
                .child(
                    text("Download")
                        .font(badge())
                        .color(on_accent_label(accent)),
                )
        };

        let icon_color = if is_installed { SYSTEM_GREEN } else { accent };

        let mut card = col()
            .key(format!("ai-pack-card-{slug}"))
            .w_full()
            .px(11.0)
            .py(7.0)
            .gap(4.0)
            .radius(RADIUS_CARD)
            .fill(if is_installed {
                SYSTEM_GREEN.alpha(0.055)
            } else {
                CARD_BG
            })
            .border(
                1.0,
                if is_installed {
                    SYSTEM_GREEN.alpha(0.26)
                } else {
                    HAIRLINE
                },
            )
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(10.0)
                    .child(
                        el().size(30.0, 30.0)
                            .center()
                            .radius(RADIUS_CONTROL)
                            .fill(icon_color.alpha(0.14))
                            .border(1.0, icon_color.alpha(0.30))
                            .child(slice_icon_el(ai_pack_icon(id), 15.0, icon_color)),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .gap(1.5)
                            .child(
                                row()
                                    .w_full()
                                    .center_y()
                                    .gap(6.0)
                                    .child(
                                        text(spec.name).font(body_semibold()).color(LABEL_PRIMARY),
                                    )
                                    .child(
                                        row()
                                            .h(18.0)
                                            .px(6.0)
                                            .center()
                                            .radius(6.0)
                                            .fill(CONTROL_BG)
                                            .child(
                                                text(format!("~{} MB", spec.approx_mb))
                                                    .font(badge())
                                                    .color(LABEL_SECONDARY),
                                            ),
                                    ),
                            )
                            .child(
                                text(ai_pack_description(id))
                                    .font(caption())
                                    .color(LABEL_SECONDARY),
                            ),
                    )
                    .child(action_btn),
            )
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(
                        row()
                            .key(format!("ai-pack-status-{slug}"))
                            .h(19.0)
                            .px(7.0)
                            .center()
                            .radius(RADIUS_PILL)
                            .fill(status_fill)
                            .border(1.0, status_border)
                            .child(text(status_label).font(badge()).color(status_color)),
                    )
                    .child(
                        text(spec.model_filename)
                            .font(caption())
                            .color(LABEL_TERTIARY),
                    ),
            );

        if let Some(frac) = progress_frac {
            card = card.child(render_progress_bar(
                &format!("ai-pack-progress-{slug}"),
                frac,
                accent,
            ));
        }

        list = list.child(card);
    }

    list
}

/// Renders the Local AI Packs Manager macOS sheet (`ActivePanel::AiPacks`).
pub fn render_ai_packs_panel<S: 'static>(
    statuses: &HashMap<AiPackId, AiPackUiStatus>,
    look: LookConfig,
    on_action: impl Fn(&mut S, AiPacksPanelAction) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
    let installed_count = AiPackRegistry::catalog()
        .iter()
        .filter(|s| matches!(statuses.get(&s.id), Some(AiPackUiStatus::Installed(_))))
        .count();

    let header = row()
        .key("ai-packs-header")
        .w_full()
        .center_y()
        .gap(6.0)
        .child(
            col()
                .grow(1.0)
                .gap(1.5)
                .child(
                    text("Local AI Packs")
                        .key("ai-packs-title")
                        .font(title())
                        .color(LABEL_PRIMARY),
                )
                .child(
                    text(format!(
                        "{installed_count}/{} packs installed · 100% offline",
                        AiPackRegistry::catalog().len()
                    ))
                    .key("ai-packs-subtitle")
                    .font(subtitle())
                    .color(LABEL_SECONDARY),
                ),
        )
        .child(
            row()
                .key("ai-packs-back-btn")
                .role("button")
                .label("Settings")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(CONTROL_BG)
                .border(1.0, HAIRLINE)
                .on_press(move |s: &mut S| on_action(s, AiPacksPanelAction::BackToSettings))
                .child(text("Settings").font(caption()).color(LABEL_SECONDARY)),
        )
        .child(
            row()
                .key("ai-packs-close-btn")
                .role("button")
                .label("Close")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(CONTROL_BG)
                .border(1.0, SPECULAR_RIM)
                .on_press(move |s: &mut S| on_action(s, AiPacksPanelAction::Close))
                .child(text("Close").font(caption()).color(LABEL_PRIMARY)),
        );

    let list = render_ai_packs_list(statuses, accent, on_action);

    let footer =
        text("Built-in offline pipelines run immediately · Optional packs enhance accuracy")
            .key("ai-packs-footer")
            .font(caption())
            .color(LABEL_TERTIARY);

    col()
        .key("ai-packs-panel-frame")
        .w_full()
        .h_full()
        .px(8.0)
        .py(8.0)
        .child(with_sheet_material(
            col()
                .key("ai-packs-panel")
                .w_full()
                .px(18.0)
                .py(16.0)
                .gap(11.0)
                .radius(RADIUS_SHEET)
                .fill(sheet_bg(look.material))
                .border(1.0, SPECULAR_RIM)
                .child(header)
                .child(list)
                .child(footer),
            look.material,
        ))
}
