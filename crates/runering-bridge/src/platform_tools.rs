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

/// Returns ordered interactive region screenshot command candidates for `target_os`
/// (e.g. `std::env::consts::OS`: `"linux"`, `"macos"`, `"windows"`).
///
/// - `"linux"`: `hyprshot -m region -o <dir> -f <name>`, `grim <path>` (can be paired with
///   `slurp` for interactive selection), `gnome-screenshot -a -f <path>`,
///   `spectacle -r -b -o <path>`.
/// - `"macos"`: `screencapture -i <path>`.
/// - `"windows"`: `explorer ms-screenclip:` (launches Windows Snipping Tool overlay).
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
            CommandSpec::new("grim", [full_path.as_str()]),
            CommandSpec::new("gnome-screenshot", ["-a", "-f", full_path.as_str()]),
            CommandSpec::new("spectacle", ["-r", "-b", "-o", full_path.as_str()]),
        ],
        "macos" => vec![CommandSpec::new(
            "screencapture",
            ["-i", full_path.as_str()],
        )],
        "windows" => vec![CommandSpec::new("explorer", ["ms-screenclip:"])],
        _ => Vec::new(),
    }
}

/// Returns ordered screen color-picker command candidates for `target_os`
/// (e.g. `std::env::consts::OS`: `"linux"`, `"macos"`, `"windows"`).
///
/// - `"linux"`: `hyprpicker -a`, `kcolorchooser --print`.
/// - `"macos"`: `osascript -e 'choose color'`.
/// - `"windows"`: `PowerToys.ColorPickerUI.exe` (Microsoft PowerToys Color Picker; optional,
///   callers should fall back cleanly if PowerToys is not installed).
pub fn color_picker_command_candidates(target_os: &str) -> Vec<CommandSpec> {
    match target_os.to_ascii_lowercase().as_str() {
        "linux" => vec![
            CommandSpec::new("hyprpicker", ["-a"]),
            CommandSpec::new("kcolorchooser", ["--print"]),
        ],
        "macos" => vec![CommandSpec::new("osascript", ["-e", "choose color"])],
        "windows" => vec![CommandSpec::new(
            "PowerToys.ColorPickerUI.exe",
            Vec::<String>::new(),
        )],
        _ => Vec::new(),
    }
}
