use std::path::PathBuf;

use rune::{AppSpec, TextEdit, TrayIcon, TrayItem};
use rune_motion::Spring;
use runering_core::{
    AccentColor, OverlayPhase, RadialGeometry, RingCategory, RingMaterial, RingStyle, ToolId,
};
use runering_workers::{AiPackId, ReleaseInfo};

use crate::app::events::{on_key, poll, view};
use crate::app::state::{sample_clipboard_history, ActiveToast, AppState};
use crate::dispatch::ToolParams;
use crate::features::files::tool_params::ToolParamsState;
use crate::features::settings::ai_packs::AiPackUiStatus;
use crate::features::settings::slices::SliceEditorState;
use crate::features::settings::UpdateUiState;
use crate::features::ActivePanel;
use crate::ring::CANVAS_SIZE;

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

pub(crate) fn app_spec() -> AppSpec<AppState> {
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
pub(crate) fn tray_icon() -> TrayIcon {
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

pub(crate) fn tray_menu() -> Vec<TrayItem> {
    vec![
        TrayItem::action("show", "Show Ring"),
        TrayItem::action("cycle-style", "Cycle Style"),
        TrayItem::Separator,
        TrayItem::action("quit", "Quit"),
    ]
}

pub(crate) fn is_headless_invocation(args: &[String]) -> bool {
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

pub(crate) fn parse_summon_args(args: &[String]) -> Option<Vec<PathBuf>> {
    let pos = args.iter().position(|a| a == "--summon")?;
    let paths = args[pos + 1..]
        .iter()
        .take_while(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .collect();
    Some(paths)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LaunchMode {
    PrintVersion,
    PrintHelp,
    Headless,
    Daemon,
    Interactive { paths: Vec<PathBuf> },
}

pub(crate) fn parse_launch_mode(args: &[String]) -> LaunchMode {
    if args
        .iter()
        .skip(1)
        .any(|a| matches!(a.as_str(), "--version" | "-V"))
    {
        return LaunchMode::PrintVersion;
    }
    if args
        .iter()
        .skip(1)
        .any(|a| matches!(a.as_str(), "--help" | "-h"))
    {
        return LaunchMode::PrintHelp;
    }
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
