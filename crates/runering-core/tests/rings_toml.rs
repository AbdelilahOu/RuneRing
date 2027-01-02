use std::path::{Path, PathBuf};

use runering_core::{
    expand_shell_template, hyprland_bind_line, load_rings_config, load_rings_config_str,
    normalize_shortcut, save_rings_config, AccentColor, FolderMode, LookConfig, RingCategory,
    RingMaterial, RingStyle, RingsConfig, SliceAction, SliceKind, ToolId,
};

#[test]
fn builtin_defaults_populate_all_six_rings() {
    let cfg = RingsConfig::builtin_defaults();
    assert_eq!(cfg.rings.len(), 6);

    let images = cfg
        .ring_for(RingCategory::Images)
        .expect("Images ring in defaults");
    let video = cfg
        .ring_for(RingCategory::Video)
        .expect("Video ring in defaults");
    let audio = cfg
        .ring_for(RingCategory::Audio)
        .expect("Audio ring in defaults");
    let pdf = cfg
        .ring_for(RingCategory::Pdf)
        .expect("PDF ring in defaults");
    let files = cfg
        .ring_for(RingCategory::Files)
        .expect("Files ring in defaults");
    let starter = cfg
        .ring_for(RingCategory::Starter)
        .expect("Starter ring in defaults");

    assert!(images
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::ImageConvert)));
    assert!(images
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::ImageCompress)));
    assert!(images
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::ImageResize)));
    assert!(images
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::ImageCrop)));
    assert!(images
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::ImageQrDecode)));
    assert!(images
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::ImageRemoveBackground)));
    assert!(images
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::ImageShareSafely)));

    assert!(video
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::VideoCompress)));
    assert!(video
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::VideoTrim)));
    assert!(video
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::VideoToGif)));
    assert!(video
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::VideoExtractAudio)));
    assert!(video
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::VideoChangeSpeed)));
    assert!(video
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::VideoRemoveAudio)));
    assert!(video
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::AudioTranscribe)));

    assert!(audio
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::AudioConvert)));
    assert!(audio
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::AudioTrim)));
    assert!(audio
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::AudioChangeSpeed)));
    assert!(audio
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::AudioTranscribe)));

    assert!(pdf
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::PdfMerge)));
    assert!(pdf
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::PdfSplit)));
    assert!(pdf
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::PdfCompress)));
    assert!(pdf
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::PdfPagesToImages)));
    assert!(pdf
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::PdfOcr)));
    assert!(pdf
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::PdfRedact)));

    assert!(files
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::FileMove)));
    assert!(files
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::FileCopy)));
    assert!(files
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::FileZip)));
    assert!(files
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::FileCopyPath)));
    assert!(files
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::FileRename)));
    assert!(files
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::FileInfo)));
    assert!(files
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::FileOrganizeFolder)));
    for ring in [images, video, audio, pdf, files] {
        assert!(
            ring.slices
                .iter()
                .any(|s| s.kind == SliceKind::BuiltIn(ToolId::FilePinToShelf)),
            "{} ring should include Pin (FilePinToShelf)",
            ring.name
        );
    }

    assert!(starter
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::StarterClipboard)));
    assert!(starter
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::StarterScreenshot)));
    assert!(starter
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::StarterColorPicker)));
    assert!(starter
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::StarterDictate)));
    assert!(starter
        .slices
        .iter()
        .any(|s| s.kind == SliceKind::BuiltIn(ToolId::StarterSettings)));
}

#[test]
fn load_valid_rings_toml_with_custom_actions() {
    let raw = r#"
[look]
style = "Glass"
material = "Clear"
accent = "Ice"
radius = 156.0
follow_cursor = false

[[rings]]
category = "Files"
name = "Custom Files"

[[rings.slices]]
id = "shell-opt"
label = "Optimize"
icon = "compress"
hotkey_digit = 1
[rings.slices.kind]
ShellCommand = { cmd = "optipng", args = ["{path}"] }

[[rings.slices]]
id = "drop-inbox"
label = "Inbox"
icon = "move"
hotkey_digit = 2
[rings.slices.kind]
FolderTarget = { path = "/tmp/inbox", mode = "Move" }

[[rings.slices]]
id = "open-docs"
label = "Docs"
icon = "url"
hotkey_digit = 3
[rings.slices.kind]
Url = { url = "https://example.com" }

[[rings.slices]]
id = "launch-editor"
label = "Editor"
icon = "app"
hotkey_digit = 4
[rings.slices.kind]
AppLaunch = { program = "zed", args = ["{path}"] }
"#;

    let (cfg, warning) = load_rings_config_str(raw);
    assert!(warning.is_none(), "unexpected warning: {warning:?}");
    assert_eq!(cfg.look.style, RingStyle::Glass);
    assert!((cfg.look.radius - 156.0).abs() < f32::EPSILON);

    let files = cfg.ring_for(RingCategory::Files).expect("Files ring");
    assert_eq!(files.name, "Custom Files");
    assert_eq!(files.slices.len(), 4);
    assert_eq!(
        files.slices[0].kind,
        SliceKind::ShellCommand {
            cmd: "optipng".to_owned(),
            args: vec!["{path}".to_owned()],
        }
    );
    assert_eq!(
        files.slices[1].kind,
        SliceKind::FolderTarget {
            path: PathBuf::from("/tmp/inbox"),
            mode: FolderMode::Move,
        }
    );
}

#[test]
fn corrupt_or_missing_toml_falls_back_to_defaults_with_warning() {
    let (cfg, warning) = load_rings_config_str("not valid [[[ toml");
    assert!(warning.is_some());
    assert_eq!(cfg, RingsConfig::builtin_defaults());

    let (cfg2, warning2) = load_rings_config(Path::new("/tmp/does-not-exist-runering-99999.toml"));
    assert!(warning2.is_some());
    assert_eq!(cfg2, RingsConfig::builtin_defaults());
}

#[test]
fn expand_shell_template_substitutes_all_placeholders() {
    let p = Path::new("/home/user/pictures/sunset.png");
    assert_eq!(
        expand_shell_template("convert {path} {dir}/{stem}_small.{ext}", p),
        "convert /home/user/pictures/sunset.png /home/user/pictures/sunset_small.png"
    );

    let no_ext = Path::new("/tmp/Makefile");
    assert_eq!(
        expand_shell_template("{dir}|{stem}|{ext}|{path}", no_ext),
        "/tmp|Makefile||/tmp/Makefile"
    );
}

#[test]
fn save_and_load_rings_config_round_trips_look_and_all_six_rings() {
    let base = std::env::temp_dir().join(format!(
        "runering-save-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let nested_path = base.join("nested").join("config").join("rings.toml");

    for (style, material, accent) in [
        (RingStyle::Ring, RingMaterial::Frosted, AccentColor::White),
        (RingStyle::Mono, RingMaterial::Solid, AccentColor::Ice),
        (RingStyle::Glass, RingMaterial::Clear, AccentColor::White),
    ] {
        let mut cfg = RingsConfig::builtin_defaults();
        cfg.look = LookConfig {
            style,
            material,
            accent,
            radius: 152.0,
            follow_cursor: false,
        };

        save_rings_config(&nested_path, &cfg).expect("save_rings_config should succeed");
        let (loaded, warning) = load_rings_config(&nested_path);
        assert!(warning.is_none(), "unexpected warning: {warning:?}");
        assert_eq!(loaded.look, cfg.look);
        assert_eq!(loaded.rings.len(), 6);
        assert_eq!(loaded, cfg);
    }

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn add_remove_and_move_slice_mutations_round_trip_through_rings_toml() {
    let mut cfg = RingsConfig::builtin_defaults();
    let initial_len = cfg.slices_for(RingCategory::Files).len();

    let custom = SliceAction {
        id: "custom-code".to_owned(),
        label: "Open in Code".to_owned(),
        icon: "terminal".to_owned(),
        kind: SliceKind::ShellCommand {
            cmd: "code".to_owned(),
            args: vec!["{path}".to_owned()],
        },
        hotkey_digit: None,
    };

    cfg.add_slice(RingCategory::Files, custom.clone());
    assert_eq!(cfg.slices_for(RingCategory::Files).len(), initial_len + 1);
    assert_eq!(cfg.slices_for(RingCategory::Files).last(), Some(&custom));

    // Move custom slice to the front (index 0).
    assert!(cfg.move_slice(RingCategory::Files, initial_len, 0));
    assert_eq!(cfg.slices_for(RingCategory::Files)[0], custom);

    // Out-of-bounds move/remove return false safely.
    assert!(!cfg.move_slice(RingCategory::Files, 99, 0));
    assert!(!cfg.move_slice(RingCategory::Files, 0, 99));
    assert!(!cfg.remove_slice(RingCategory::Files, 99));

    // Persist and reload from disk to verify full TOML round-trip.
    let base = std::env::temp_dir().join(format!(
        "runering-slice-mutate-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let path = base.join("rings.toml");
    save_rings_config(&path, &cfg).expect("save_rings_config should succeed");

    let (loaded, warn) = load_rings_config(&path);
    assert!(warn.is_none(), "unexpected warning: {warn:?}");
    assert_eq!(loaded.slices_for(RingCategory::Files)[0], custom);

    // Remove the custom slice and verify length returns to initial_len.
    assert!(cfg.remove_slice(RingCategory::Files, 0));
    assert_eq!(cfg.slices_for(RingCategory::Files).len(), initial_len);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn auto_check_updates_defaults_to_true_and_round_trips_false() {
    // Existing rings.toml files omitting `auto_check_updates` must deserialize cleanly with `true`.
    let legacy_toml = r#"
[look]
style = "Ring"
material = "Frosted"
accent = "Ice"
radius = 148.0
follow_cursor = true
"#;
    let (cfg, warning) = load_rings_config_str(legacy_toml);
    assert!(warning.is_none(), "unexpected warning: {warning:?}");
    assert!(cfg.auto_check_updates);

    // Persisting `false` round-trips cleanly via save_rings_config / load_rings_config.
    let base = std::env::temp_dir().join(format!(
        "runering-auto-update-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let path = base.join("rings.toml");

    let mut disabled_cfg = RingsConfig::builtin_defaults();
    assert!(disabled_cfg.auto_check_updates);
    disabled_cfg.auto_check_updates = false;

    save_rings_config(&path, &disabled_cfg).expect("save_rings_config should succeed");
    let (loaded, warn) = load_rings_config(&path);
    assert!(warn.is_none(), "unexpected warning: {warn:?}");
    assert!(!loaded.auto_check_updates);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn summon_shortcut_defaults_normalizes_formats_hyprland_and_round_trips() {
    // Legacy TOML omitting `summon_shortcut` defaults to "alt+space".
    let legacy_toml = r#"
[look]
style = "Ring"
material = "Frosted"
accent = "Ice"
radius = 148.0
follow_cursor = true
"#;
    let (cfg, warning) = load_rings_config_str(legacy_toml);
    assert!(warning.is_none(), "unexpected warning: {warning:?}");
    assert_eq!(cfg.summon_shortcut, "alt+space");

    // normalize_shortcut validates and canonicalizes shortcuts.
    assert_eq!(
        normalize_shortcut("  Alt+Space "),
        Some("alt+space".to_owned())
    );
    assert_eq!(normalize_shortcut("Super+R"), Some("super+r".to_owned()));
    assert_eq!(
        normalize_shortcut("Control+Shift+Space"),
        Some("ctrl+shift+space".to_owned())
    );
    assert_eq!(normalize_shortcut("meta+k"), Some("super+k".to_owned()));
    assert_eq!(normalize_shortcut(""), None);
    assert_eq!(normalize_shortcut("space"), None);
    assert_eq!(normalize_shortcut("alt+"), None);
    assert_eq!(normalize_shortcut("+space"), None);
    assert_eq!(normalize_shortcut("bogus+space"), None);

    // hyprland_bind_line produces exact Hyprland bind syntax.
    assert_eq!(
        hyprland_bind_line("alt+space", "runering-app"),
        "bind = ALT, SPACE, exec, runering-app --summon"
    );
    assert_eq!(
        hyprland_bind_line("super+r", "runering-app"),
        "bind = SUPER, R, exec, runering-app --summon"
    );
    assert_eq!(
        hyprland_bind_line("ctrl+shift+space", "runering-app"),
        "bind = CTRL SHIFT, SPACE, exec, runering-app --summon"
    );

    // Round-trip persistence of custom summon_shortcut through rings.toml.
    let base = std::env::temp_dir().join(format!(
        "runering-shortcut-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let path = base.join("rings.toml");

    let mut custom_cfg = RingsConfig::builtin_defaults();
    custom_cfg.summon_shortcut = "super+r".to_owned();
    save_rings_config(&path, &custom_cfg).expect("save_rings_config should succeed");

    let (loaded, warn) = load_rings_config(&path);
    assert!(warn.is_none(), "unexpected warning: {warn:?}");
    assert_eq!(loaded.summon_shortcut, "super+r");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn screen_position_defaults_to_center_and_round_trips() {
    use runering_core::ScreenPosition;

    let legacy_toml = r#"
[look]
style = "Ring"
material = "Frosted"
accent = "White"
radius = 108.0
follow_cursor = true
"#;
    let (cfg, warning) = load_rings_config_str(legacy_toml);
    assert!(warning.is_none(), "unexpected warning: {warning:?}");
    assert_eq!(cfg.position, ScreenPosition::Center);

    let base = std::env::temp_dir().join(format!(
        "runering-position-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let path = base.join("rings.toml");

    for pos in ScreenPosition::ALL {
        let mut custom_cfg = RingsConfig::builtin_defaults();
        custom_cfg.position = pos;
        save_rings_config(&path, &custom_cfg).expect("save_rings_config should succeed");

        let (loaded, warn) = load_rings_config(&path);
        assert!(warn.is_none(), "unexpected warning: {warn:?}");
        assert_eq!(loaded.position, pos);
    }

    let _ = std::fs::remove_dir_all(&base);
}
