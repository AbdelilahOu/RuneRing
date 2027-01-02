//! macOS-native end-to-end integration tests.
//!
//! Runs on real macOS (`macos-latest` CI and developer machines) to verify:
//! - Built-in `screencapture` and `osascript` tools are available on the host.
//! - Real `osascript` 16-bit RGB tuple output converts accurately via `parse_color_output`.
//! - `pictures_dir()` and `default_screenshot_path()` resolve cleanly on macOS.

#![cfg(target_os = "macos")]

use std::process::Command;

use runering_bridge::{default_screenshot_path, parse_color_output, pictures_dir};

#[test]
fn macos_osascript_rgb16_output_parses_to_hex_and_screencapture_exists() {
    let out = Command::new("osascript")
        .args(["-e", "return {65535, 32768, 0}"])
        .output()
        .expect("osascript must exist on macOS");
    assert!(out.status.success(), "osascript failed");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(parse_color_output(&stdout), Some("#FF8000".to_owned()));

    let sc = Command::new("screencapture")
        .arg("-h")
        .output()
        .expect("screencapture must exist on macOS");
    assert!(
        !sc.stderr.is_empty() || !sc.stdout.is_empty(),
        "screencapture binary should be invocable"
    );

    let pics = pictures_dir();
    assert!(
        pics.is_dir(),
        "pictures_dir should exist on macOS: {pics:?}"
    );
    let shot = default_screenshot_path();
    assert_eq!(shot.extension().and_then(|e| e.to_str()), Some("png"));
}
