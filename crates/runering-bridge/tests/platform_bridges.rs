use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use runering_bridge::{
    color_picker_command_candidates, config_dir, data_dir, default_bridge,
    screenshot_command_candidates, CommandSpec, MacOsBridge, PlatformCapabilities, ShellBridge,
    WaylandBridge, WindowsBridge,
};

#[test]
fn wayland_bridge_reports_expected_capabilities_and_socket_path() {
    let bridge = WaylandBridge::new();

    assert_eq!(
        bridge.capabilities(),
        PlatformCapabilities {
            global_shortcuts: true,
            modifier_double_press: false,
            cursor_ipc: true,
            layer_shell: true,
            incoming_file_drop: true,
        }
    );

    // Must never panic even when hyprctl is unavailable.
    assert!(bridge.query_cursor().is_ok());

    let sock = bridge.default_socket_path();
    assert_eq!(sock.file_name(), Some(OsStr::new("runering.sock")));
}

#[test]
fn macos_bridge_reports_expected_capabilities_cursor_and_socket_path() {
    let bridge = MacOsBridge::new();

    assert_eq!(
        bridge.capabilities(),
        PlatformCapabilities {
            global_shortcuts: true,
            modifier_double_press: true,
            cursor_ipc: false,
            layer_shell: false,
            incoming_file_drop: true,
        }
    );

    assert_eq!(bridge.query_cursor().expect("macos query_cursor"), None);

    let sock = bridge.default_socket_path();
    assert_eq!(sock.file_name(), Some(OsStr::new("runering.sock")));

    let from_tmpdir = MacOsBridge::socket_path_from_tmpdir(Some(OsStr::new("/var/folders/tmp")));
    assert_eq!(from_tmpdir, PathBuf::from("/var/folders/tmp/runering.sock"));

    let fallback = MacOsBridge::socket_path_from_tmpdir(Some(OsStr::new("")));
    assert_eq!(fallback, std::env::temp_dir().join("runering.sock"));
    assert_eq!(
        MacOsBridge::socket_path_from_tmpdir(None),
        std::env::temp_dir().join("runering.sock")
    );
}

#[test]
fn windows_bridge_reports_expected_capabilities_cursor_and_socket_path() {
    let bridge = WindowsBridge::new();

    assert_eq!(
        bridge.capabilities(),
        PlatformCapabilities {
            global_shortcuts: true,
            modifier_double_press: true,
            cursor_ipc: false,
            layer_shell: false,
            incoming_file_drop: true,
        }
    );

    assert_eq!(bridge.query_cursor().expect("windows query_cursor"), None);

    let sock = bridge.default_socket_path();
    assert_eq!(sock.file_name(), Some(OsStr::new("runering.sock")));

    let local_app_data = OsString::from("/Users/alice/AppData/Local");
    let from_env = WindowsBridge::socket_path_from_local_app_data(Some(local_app_data.as_os_str()));
    assert_eq!(
        from_env,
        PathBuf::from("/Users/alice/AppData/Local")
            .join("RuneRing")
            .join("runering.sock")
    );

    let fallback = WindowsBridge::socket_path_from_local_app_data(Some(OsStr::new("")));
    assert_eq!(fallback, std::env::temp_dir().join("runering.sock"));
    assert_eq!(
        WindowsBridge::socket_path_from_local_app_data(None),
        std::env::temp_dir().join("runering.sock")
    );
}

#[test]
fn default_bridge_selects_active_platform_adapter() {
    let bridge = default_bridge();

    #[cfg(target_os = "macos")]
    assert_eq!(bridge.capabilities(), MacOsBridge::new().capabilities());

    #[cfg(target_os = "windows")]
    assert_eq!(bridge.capabilities(), WindowsBridge::new().capabilities());

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    assert_eq!(bridge.capabilities(), WaylandBridge::new().capabilities());

    assert!(bridge.query_cursor().is_ok());
    assert_eq!(
        bridge.default_socket_path().file_name(),
        Some(OsStr::new("runering.sock"))
    );
}

#[test]
fn config_dir_and_data_dir_resolve_non_empty_runering_paths() {
    let cfg = config_dir();
    let data = data_dir();

    assert!(!cfg.as_os_str().is_empty());
    assert!(!data.as_os_str().is_empty());

    let cfg_str = cfg.to_string_lossy().to_ascii_lowercase();
    let data_str = data.to_string_lossy().to_ascii_lowercase();
    assert!(
        cfg_str.contains("runering"),
        "expected config_dir to reference runering, got {cfg:?}"
    );
    assert!(
        data_str.contains("runering"),
        "expected data_dir to reference runering, got {data:?}"
    );
}

#[test]
fn screenshot_command_candidates_cover_linux_macos_and_windows() {
    let out = Path::new("/tmp/captures/shot.png");

    let linux = screenshot_command_candidates("linux", out);
    assert_eq!(
        linux,
        vec![
            CommandSpec::new(
                "hyprshot",
                ["-m", "region", "-o", "/tmp/captures", "-f", "shot.png"]
            ),
            CommandSpec::new("grim", ["/tmp/captures/shot.png"]),
            CommandSpec::new("gnome-screenshot", ["-a", "-f", "/tmp/captures/shot.png"]),
            CommandSpec::new("spectacle", ["-r", "-b", "-o", "/tmp/captures/shot.png"]),
        ]
    );

    let macos = screenshot_command_candidates("macos", out);
    assert_eq!(
        macos,
        vec![CommandSpec::new(
            "screencapture",
            ["-i", "/tmp/captures/shot.png"]
        )]
    );

    let windows = screenshot_command_candidates("windows", out);
    assert_eq!(
        windows,
        vec![CommandSpec::new("explorer", ["ms-screenclip:"])]
    );

    assert!(screenshot_command_candidates("unknown-os", out).is_empty());
}

#[test]
fn color_picker_command_candidates_cover_linux_macos_and_windows() {
    let linux = color_picker_command_candidates("linux");
    assert_eq!(
        linux,
        vec![
            CommandSpec::new("hyprpicker", ["-a"]),
            CommandSpec::new("kcolorchooser", ["--print"]),
        ]
    );

    let macos = color_picker_command_candidates("macos");
    assert_eq!(
        macos,
        vec![CommandSpec::new("osascript", ["-e", "choose color"])]
    );

    let windows = color_picker_command_candidates("windows");
    assert_eq!(
        windows,
        vec![CommandSpec::new(
            "PowerToys.ColorPickerUI.exe",
            Vec::<String>::new()
        )]
    );

    assert!(color_picker_command_candidates("unknown-os").is_empty());
}
