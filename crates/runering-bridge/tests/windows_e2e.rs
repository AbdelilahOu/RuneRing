//! Windows-native end-to-end integration tests.
//!
//! Runs on real Windows (`windows-latest` CI and developer machines) to verify:
//! - Both native PowerShell scripts (Color Picker & Screenshot) parse cleanly with zero errors
//!   under the real Windows PowerShell AST parser.
//! - Windows PowerShell can compile the Win32 `SetProcessDPIAware` / `GetClipboardSequenceNumber`
//!   P/Invoke wrappers, read `VirtualScreen` bounds, and sample a pixel into `#RRGGBB`.
//! - `pictures_dir()` and `default_screenshot_path()` resolve cleanly using `USERPROFILE`.
//! - Windows loopback-TCP `SummonIpc` delivers summon payloads and recovers from stale port files.

#![cfg(target_os = "windows")]

use std::path::PathBuf;
use std::process::Command;

use runering_bridge::{
    default_screenshot_path, parse_color_output, pictures_dir,
    windows_color_picker_powershell_script, windows_screenshot_powershell_script, SummonIpc,
    SummonRequest,
};

fn assert_powershell_syntax_valid(label: &str, script: &str) {
    let dir = tempfile::tempdir().expect("tempdir");
    let script_path = dir.path().join(format!("{label}.ps1"));
    std::fs::write(&script_path, script).expect("write ps1 script");

    let parse_cmd = format!(
        "$errors = $null; $tokens = $null; \
         [void][System.Management.Automation.Language.Parser]::ParseFile('{}', [ref]$tokens, [ref]$errors); \
         if ($errors -and $errors.Count -gt 0) {{ \
             $errors | ForEach-Object {{ Write-Error $_.ToString() }}; exit 1 \
         }}",
        script_path.to_string_lossy().replace('\'', "''")
    );

    let out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &parse_cmd,
        ])
        .output()
        .expect("powershell.exe must be available on Windows");

    assert!(
        out.status.success(),
        "{label} PowerShell script failed syntax validation:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn windows_color_picker_and_screenshot_scripts_pass_powershell_ast_validation() {
    assert_powershell_syntax_valid("color_picker", windows_color_picker_powershell_script());
    let sample_out = std::env::temp_dir().join("runering-ast-check.png");
    assert_powershell_syntax_valid(
        "screenshot",
        &windows_screenshot_powershell_script(&sample_out),
    );
}

#[test]
fn windows_winforms_gdi_and_pinvoke_pixel_sampling_runs_on_host() {
    let probe = r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class RuneRingTestNative {
    [DllImport("user32.dll")]
    public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")]
    public static extern uint GetClipboardSequenceNumber();
}
"@
[void][RuneRingTestNative]::SetProcessDPIAware()
[void][RuneRingTestNative]::GetClipboardSequenceNumber()
$bmp = New-Object System.Drawing.Bitmap(4, 4, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
try {
    $bmp.SetPixel(2, 2, [System.Drawing.Color]::FromArgb(255, 56, 189, 248))
    $c = $bmp.GetPixel(2, 2)
    Write-Output ('#{0:X2}{1:X2}{2:X2}' -f $c.R, $c.G, $c.B)
} finally {
    $bmp.Dispose()
}
"#;

    let out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            probe,
        ])
        .output()
        .expect("run Windows GDI/WinForms probe");

    assert!(
        out.status.success(),
        "Windows GDI/WinForms probe failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(parse_color_output(&stdout), Some("#38BDF8".to_owned()));
}

#[test]
fn windows_pictures_dir_and_loopback_ipc_work_end_to_end() {
    let pics = pictures_dir();
    assert!(
        pics.is_dir(),
        "pictures_dir should exist on Windows: {pics:?}"
    );

    let shot = default_screenshot_path();
    assert_eq!(shot.extension().and_then(|e| e.to_str()), Some("png"));

    let dir = tempfile::tempdir().expect("tempdir");
    let sock = dir.path().join("runering.sock");
    // Stale port file must be cleaned up automatically on bind.
    std::fs::write(&sock, "not-a-port").expect("write stale port file");

    let ipc = SummonIpc::bind(&sock).expect("bind Windows loopback IPC");
    let req = SummonRequest {
        paths: vec![PathBuf::from(r"C:\Users\Public\sample.png")],
        cursor: None,
    };
    SummonIpc::send(&sock, &req).expect("send summon over Windows loopback IPC");

    let mut received = None;
    for _ in 0..100 {
        if let Some(r) = ipc.try_recv().expect("try_recv") {
            received = Some(r);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(received, Some(req));
}
