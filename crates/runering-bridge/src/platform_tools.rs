//! Cross-platform application directory resolution and OS utility command discovery
//! (screenshots and screen color pickers) for Linux, macOS, and Windows.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Describes an external OS command and its argument list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
}

impl CommandSpec {
    pub fn new(
        program: impl Into<String>,
        args: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
        }
    }
}

fn non_empty_env(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|v| !v.is_empty())
}

/// Resolves the platform-appropriate RuneRing configuration directory:
/// - **Linux / other Unix**: `$XDG_CONFIG_HOME/runering`, or `$HOME/.config/runering`
/// - **macOS**: `$HOME/Library/Application Support/RuneRing`
/// - **Windows**: `%APPDATA%\RuneRing`
///
/// Falls back to `<temp_dir>/runering/config` if the expected environment variables are unset.
pub fn config_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = non_empty_env("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("RuneRing");
        }
        std::env::temp_dir().join("runering").join("config")
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = non_empty_env("APPDATA") {
            return PathBuf::from(appdata).join("RuneRing");
        }
        std::env::temp_dir().join("runering").join("config")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if let Some(xdg) = non_empty_env("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join("runering");
        }
        if let Some(home) = non_empty_env("HOME") {
            return PathBuf::from(home).join(".config").join("runering");
        }
        std::env::temp_dir().join("runering").join("config")
    }
}

/// Resolves the platform-appropriate RuneRing persistent data directory:
/// - **Linux / other Unix**: `$XDG_DATA_HOME/runering`, or `$HOME/.local/share/runering`
/// - **macOS**: `$HOME/Library/Application Support/RuneRing`
/// - **Windows**: `%LOCALAPPDATA%\RuneRing`
///
/// Falls back to `<temp_dir>/runering/data` if the expected environment variables are unset.
pub fn data_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = non_empty_env("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("RuneRing");
        }
        std::env::temp_dir().join("runering").join("data")
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(local_appdata) = non_empty_env("LOCALAPPDATA") {
            return PathBuf::from(local_appdata).join("RuneRing");
        }
        std::env::temp_dir().join("runering").join("data")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if let Some(xdg) = non_empty_env("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join("runering");
        }
        if let Some(home) = non_empty_env("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("runering");
        }
        std::env::temp_dir().join("runering").join("data")
    }
}

/// Resolves the platform-appropriate screenshots directory:
/// - **Windows**: `%USERPROFILE%\Pictures\Screenshots` (if present), else `%USERPROFILE%\Pictures`
/// - **macOS**: `$HOME/Pictures` (or `$HOME/Desktop` if `Pictures` is absent)
/// - **Linux / Unix**: `$XDG_PICTURES_DIR`, else `$HOME/Pictures`
///
/// Falls back to `std::env::temp_dir()` if no user home directory is set.
pub fn pictures_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(profile) = non_empty_env("USERPROFILE") {
            let pics = PathBuf::from(profile).join("Pictures");
            let screenshots = pics.join("Screenshots");
            if screenshots.is_dir() {
                return screenshots;
            }
            if pics.is_dir() || std::fs::create_dir_all(&pics).is_ok() {
                return pics;
            }
        }
        std::env::temp_dir()
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = non_empty_env("HOME") {
            let pics = PathBuf::from(&home).join("Pictures");
            if pics.is_dir() || std::fs::create_dir_all(&pics).is_ok() {
                return pics;
            }
            let desktop = PathBuf::from(home).join("Desktop");
            if desktop.is_dir() {
                return desktop;
            }
        }
        std::env::temp_dir()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if let Some(xdg_pics) = non_empty_env("XDG_PICTURES_DIR") {
            let p = PathBuf::from(xdg_pics);
            if p.is_dir() || std::fs::create_dir_all(&p).is_ok() {
                return p;
            }
        }
        if let Some(home) = non_empty_env("HOME") {
            let pics = PathBuf::from(home).join("Pictures");
            if pics.is_dir() || std::fs::create_dir_all(&pics).is_ok() {
                return pics;
            }
        }
        std::env::temp_dir()
    }
}

/// Builds a timestamped screenshot destination path inside [`pictures_dir`].
pub fn default_screenshot_path() -> PathBuf {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    pictures_dir().join(format!("runering-{ts}.png"))
}

fn escape_powershell_single_quoted(s: &str) -> String {
    s.replace('\'', "''")
}

/// Returns a self-contained PowerShell script that provides a zero-dependency, DPI-aware
/// interactive screen color picker on Windows 10/11 using built-in .NET WinForms + GDI.
///
/// - Left-click prints `#RRGGBB` to stdout and exits 0.
/// - Right-click or Escape exits 1 with empty stderr (clean user cancellation).
pub fn windows_color_picker_powershell_script() -> &'static str {
    r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class RuneRingDpi {
    [DllImport("user32.dll")]
    public static extern bool SetProcessDPIAware();
}
"@
[void][RuneRingDpi]::SetProcessDPIAware()

$bounds = [System.Windows.Forms.SystemInformation]::VirtualScreen
$bmp = New-Object System.Drawing.Bitmap($bounds.Width, $bounds.Height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$gfx = [System.Drawing.Graphics]::FromImage($bmp)
try {
    $gfx.CopyFromScreen($bounds.Left, $bounds.Top, 0, 0, $bounds.Size, [System.Drawing.CopyPixelOperation]::SourceCopy)
} finally {
    $gfx.Dispose()
}

$script:picked = $null
$script:mousePt = New-Object System.Drawing.Point(([int]($bounds.Width / 2)), ([int]($bounds.Height / 2)))

$form = New-Object System.Windows.Forms.Form
$form.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::None
$form.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
$form.Location = New-Object System.Drawing.Point($bounds.Left, $bounds.Top)
$form.Size = $bounds.Size
$form.TopMost = $true
$form.ShowInTaskbar = $false
$form.Cursor = [System.Windows.Forms.Cursors]::Cross
$form.KeyPreview = $true
$form.BackgroundImage = $bmp
$form.BackgroundImageLayout = [System.Windows.Forms.ImageLayout]::None
$prop = $form.GetType().GetProperty('DoubleBuffered', [System.Reflection.BindingFlags]'Instance,NonPublic')
if ($null -ne $prop) { $prop.SetValue($form, $true, $null) }

$hudFont = New-Object System.Drawing.Font('Segoe UI', 10, [System.Drawing.FontStyle]::Bold)

$form.Add_MouseMove({
    param($sender, $e)
    $script:mousePt = $e.Location
    $sender.Invalidate()
})

$form.Add_Paint({
    param($sender, $e)
    $px = [Math]::Max(0, [Math]::Min($bmp.Width - 1, $script:mousePt.X))
    $py = [Math]::Max(0, [Math]::Min($bmp.Height - 1, $script:mousePt.Y))
    $c = $bmp.GetPixel($px, $py)
    $hex = '#{0:X2}{1:X2}{2:X2}' -f $c.R, $c.G, $c.B
    $boxW = 114
    $boxH = 34
    $bx = $px + 18
    $by = $py + 18
    if ($bx + $boxW -gt $bmp.Width - 8) { $bx = $px - $boxW - 18 }
    if ($by + $boxH -gt $bmp.Height - 8) { $by = $py - $boxH - 18 }
    $bgBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(228, 22, 24, 30))
    $borderPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(140, 255, 255, 255), 1)
    $swatchBrush = New-Object System.Drawing.SolidBrush($c)
    $textBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::White)
    try {
        $e.Graphics.FillRectangle($bgBrush, $bx, $by, $boxW, $boxH)
        $e.Graphics.DrawRectangle($borderPen, $bx, $by, $boxW, $boxH)
        $e.Graphics.FillRectangle($swatchBrush, $bx + 8, $by + 7, 20, 20)
        $e.Graphics.DrawRectangle($borderPen, $bx + 8, $by + 7, 20, 20)
        $e.Graphics.DrawString($hex, $hudFont, $textBrush, ($bx + 35), ($by + 8))
    } finally {
        $bgBrush.Dispose()
        $borderPen.Dispose()
        $swatchBrush.Dispose()
        $textBrush.Dispose()
    }
})

$form.Add_MouseDown({
    param($sender, $e)
    if ($e.Button -eq [System.Windows.Forms.MouseButtons]::Left) {
        $px = [Math]::Max(0, [Math]::Min($bmp.Width - 1, $e.X))
        $py = [Math]::Max(0, [Math]::Min($bmp.Height - 1, $e.Y))
        $c = $bmp.GetPixel($px, $py)
        $script:picked = '#{0:X2}{1:X2}{2:X2}' -f $c.R, $c.G, $c.B
    }
    $sender.Close()
})

$form.Add_KeyDown({
    param($sender, $e)
    if ($e.KeyCode -eq [System.Windows.Forms.Keys]::Escape) {
        $script:picked = $null
        $sender.Close()
    }
})

try {
    [void]$form.ShowDialog()
} finally {
    $hudFont.Dispose()
    $form.Dispose()
    $bmp.Dispose()
}

if ($null -ne $script:picked) {
    Write-Output $script:picked
    exit 0
}
exit 1
"#
}

/// Returns a self-contained PowerShell script that performs an interactive region screenshot on
/// Windows 10/11 and writes the captured PNG to `output_path`.
///
/// 1. Launches the native Windows Snipping Tool (`ms-screenclip:`) and watches the Windows
///    clipboard sequence number so the snipped image is also saved directly to `output_path`.
/// 2. If `ms-screenclip:` is unavailable (e.g. stripped LTSC/Server installs), automatically falls
///    back to a built-in DPI-aware WinForms drag-rectangle region capture overlay.
///
/// Prints `SAVED:<path>` and exits 0 on capture; exits 1 with empty stderr on cancel.
pub fn windows_screenshot_powershell_script(output_path: &Path) -> String {
    let escaped = escape_powershell_single_quoted(&output_path.to_string_lossy());
    format!(
        r#"
$ErrorActionPreference = 'Stop'
$outPath = '{escaped}'
$parentDir = Split-Path -Parent $outPath
if ($parentDir -and -not (Test-Path -LiteralPath $parentDir)) {{
    New-Item -ItemType Directory -Force -Path $parentDir | Out-Null
}}

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class RuneRingShotNative {{
    [DllImport("user32.dll")]
    public static extern uint GetClipboardSequenceNumber();
    [DllImport("user32.dll")]
    public static extern bool SetProcessDPIAware();
}}
"@
[void][RuneRingShotNative]::SetProcessDPIAware()

function Save-ClipboardImageIfUpdated([uint32]$initialSeq, [string]$dest) {{
    if ([RuneRingShotNative]::GetClipboardSequenceNumber() -eq $initialSeq) {{
        return $false
    }}
    if ([System.Windows.Forms.Clipboard]::ContainsImage()) {{
        $img = [System.Windows.Forms.Clipboard]::GetImage()
        if ($null -ne $img) {{
            try {{
                $img.Save($dest, [System.Drawing.Imaging.ImageFormat]::Png)
                return $true
            }} finally {{
                $img.Dispose()
            }}
        }}
    }}
    return $false
}}

$initialSeq = [RuneRingShotNative]::GetClipboardSequenceNumber()
$launchedSnip = $false
try {{
    Start-Process 'ms-screenclip:'
    $launchedSnip = $true
}} catch {{
    $launchedSnip = $false
}}

if ($launchedSnip) {{
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $sawHost = $false
    while ($sw.Elapsed.TotalSeconds -lt 120) {{
        if (Save-ClipboardImageIfUpdated $initialSeq $outPath) {{
            Write-Output "SAVED:$outPath"
            exit 0
        }}
        $hostRunning = $null -ne (Get-Process -Name 'ScreenClippingHost','SnippingTool' -ErrorAction SilentlyContinue)
        if ($hostRunning) {{
            $sawHost = $true
        }} elseif (($sawHost -and $sw.Elapsed.TotalMilliseconds -gt 600) -or ($sw.Elapsed.TotalMilliseconds -gt 3500)) {{
            Start-Sleep -Milliseconds 250
            if (Save-ClipboardImageIfUpdated $initialSeq $outPath) {{
                Write-Output "SAVED:$outPath"
                exit 0
            }}
            exit 1
        }}
        Start-Sleep -Milliseconds 100
    }}
    exit 1
}}

# Fallback: built-in DPI-aware drag-rectangle screenshot capture overlay
$bounds = [System.Windows.Forms.SystemInformation]::VirtualScreen
$bmp = New-Object System.Drawing.Bitmap($bounds.Width, $bounds.Height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$gfx = [System.Drawing.Graphics]::FromImage($bmp)
try {{
    $gfx.CopyFromScreen($bounds.Left, $bounds.Top, 0, 0, $bounds.Size, [System.Drawing.CopyPixelOperation]::SourceCopy)
}} finally {{
    $gfx.Dispose()
}}

$script:dragging = $false
$script:startPt = [System.Drawing.Point]::Empty
$script:curPt = [System.Drawing.Point]::Empty
$script:captured = $false

$form = New-Object System.Windows.Forms.Form
$form.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::None
$form.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
$form.Location = New-Object System.Drawing.Point($bounds.Left, $bounds.Top)
$form.Size = $bounds.Size
$form.TopMost = $true
$form.ShowInTaskbar = $false
$form.Cursor = [System.Windows.Forms.Cursors]::Cross
$form.KeyPreview = $true
$form.BackgroundImage = $bmp
$form.BackgroundImageLayout = [System.Windows.Forms.ImageLayout]::None
$prop = $form.GetType().GetProperty('DoubleBuffered', [System.Reflection.BindingFlags]'Instance,NonPublic')
if ($null -ne $prop) {{ $prop.SetValue($form, $true, $null) }}

$form.Add_MouseDown({{
    param($sender, $e)
    if ($e.Button -eq [System.Windows.Forms.MouseButtons]::Left) {{
        $script:dragging = $true
        $script:startPt = $e.Location
        $script:curPt = $e.Location
        $sender.Invalidate()
    }} else {{
        $sender.Close()
    }}
}})

$form.Add_MouseMove({{
    param($sender, $e)
    if ($script:dragging) {{
        $script:curPt = $e.Location
        $sender.Invalidate()
    }}
}})

$form.Add_MouseUp({{
    param($sender, $e)
    if ($script:dragging -and $e.Button -eq [System.Windows.Forms.MouseButtons]::Left) {{
        $script:dragging = $false
        $x = [Math]::Min($script:startPt.X, $e.X)
        $y = [Math]::Min($script:startPt.Y, $e.Y)
        $w = [Math]::Abs($e.X - $script:startPt.X)
        $h = [Math]::Abs($e.Y - $script:startPt.Y)
        if ($w -ge 4 -and $h -ge 4) {{
            $rect = New-Object System.Drawing.Rectangle($x, $y, $w, $h)
            $crop = $bmp.Clone($rect, $bmp.PixelFormat)
            try {{
                $crop.Save($outPath, [System.Drawing.Imaging.ImageFormat]::Png)
                [System.Windows.Forms.Clipboard]::SetImage($crop)
                $script:captured = $true
            }} finally {{
                $crop.Dispose()
            }}
        }}
        $sender.Close()
    }}
}})

$form.Add_Paint({{
    param($sender, $e)
    if ($script:dragging) {{
        $x = [Math]::Min($script:startPt.X, $script:curPt.X)
        $y = [Math]::Min($script:startPt.Y, $script:curPt.Y)
        $w = [Math]::Abs($script:curPt.X - $script:startPt.X)
        $h = [Math]::Abs($script:curPt.Y - $script:startPt.Y)
        $pen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 56, 189, 248), 2)
        $fill = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(45, 56, 189, 248))
        try {{
            $e.Graphics.FillRectangle($fill, $x, $y, $w, $h)
            $e.Graphics.DrawRectangle($pen, $x, $y, $w, $h)
        }} finally {{
            $pen.Dispose()
            $fill.Dispose()
        }}
    }}
}})

$form.Add_KeyDown({{
    param($sender, $e)
    if ($e.KeyCode -eq [System.Windows.Forms.Keys]::Escape) {{
        $sender.Close()
    }}
}})

try {{
    [void]$form.ShowDialog()
}} finally {{
    $form.Dispose()
    $bmp.Dispose()
}}

if ($script:captured) {{
    Write-Output "SAVED:$outPath"
    exit 0
}}
exit 1
"#
    )
}

/// Returns ordered interactive region screenshot command candidates for `target_os`
/// (e.g. `std::env::consts::OS`: `"linux"`, `"macos"`, `"windows"`).
///
/// - `"linux"`: CLI fallbacks complementing Linux's native XDG Desktop Portal
///   (`org.freedesktop.portal.Screenshot.Screenshot`): `hyprshot`, `gnome-screenshot`,
///   `spectacle`, `flameshot`, `xfce4-screenshooter`, `scrot`, `grim`.
/// - `"macos"`: `screencapture -i <path>`.
/// - `"windows"`: built-in PowerShell Snipping Tool (`ms-screenclip:`) + WinForms fallback.
pub fn screenshot_command_candidates(target_os: &str, output_path: &Path) -> Vec<CommandSpec> {
    let full_path = output_path.to_string_lossy().into_owned();
    let dir = output_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| ".".to_owned());
    let file_name = output_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "screenshot.png".to_owned());

    match target_os.to_ascii_lowercase().as_str() {
        "linux" => vec![
            CommandSpec::new(
                "hyprshot",
                ["-m", "region", "-o", dir.as_str(), "-f", file_name.as_str()],
            ),
            CommandSpec::new("gnome-screenshot", ["-a", "-f", full_path.as_str()]),
            CommandSpec::new("spectacle", ["-r", "-b", "-n", "-o", full_path.as_str()]),
            CommandSpec::new("flameshot", ["gui", "--raw"]),
            CommandSpec::new("xfce4-screenshooter", ["-r", "-s", full_path.as_str()]),
            CommandSpec::new("scrot", ["-s", full_path.as_str()]),
            CommandSpec::new("grim", [full_path.as_str()]),
        ],
        "macos" => vec![CommandSpec::new(
            "screencapture",
            ["-i", full_path.as_str()],
        )],
        "windows" => vec![CommandSpec::new(
            "powershell.exe",
            [
                "-NoProfile",
                "-NonInteractive",
                "-STA",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &windows_screenshot_powershell_script(output_path),
            ],
        )],
        _ => Vec::new(),
    }
}

/// Returns ordered screen color-picker command candidates for `target_os`
/// (e.g. `std::env::consts::OS`: `"linux"`, `"macos"`, `"windows"`).
///
/// - `"linux"`: CLI fallbacks complementing Linux's native XDG Desktop Portal
///   (`org.freedesktop.portal.Screenshot.PickColor`): `hyprpicker`, `kcolorchooser --print`,
///   `xcolor`, `grabc`, `gpick -o -s`, `zenity --color-selection`.
/// - `"macos"`: `osascript -e 'choose color'`.
/// - `"windows"`: built-in PowerShell DPI-aware WinForms screen eyedropper.
pub fn color_picker_command_candidates(target_os: &str) -> Vec<CommandSpec> {
    match target_os.to_ascii_lowercase().as_str() {
        "linux" => vec![
            CommandSpec::new("hyprpicker", Vec::<String>::new()),
            CommandSpec::new("kcolorchooser", ["--print"]),
            CommandSpec::new("xcolor", Vec::<String>::new()),
            CommandSpec::new("grabc", Vec::<String>::new()),
            CommandSpec::new("gpick", ["-o", "-s"]),
            CommandSpec::new("zenity", ["--color-selection"]),
        ],
        "macos" => vec![CommandSpec::new("osascript", ["-e", "choose color"])],
        "windows" => vec![CommandSpec::new(
            "powershell.exe",
            [
                "-NoProfile",
                "-NonInteractive",
                "-STA",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                windows_color_picker_powershell_script(),
            ],
        )],
        _ => Vec::new(),
    }
}
