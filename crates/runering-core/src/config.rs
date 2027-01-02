use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{LookConfig, RingCategory};

/// Behavior when dropping or sending files to a folder target slice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FolderMode {
    #[default]
    Move,
    Copy,
}

/// Built-in RuneRing tool identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToolId {
    // Images Ring
    ImageConvert,
    ImageCompress,
    ImageResize,
    ImageCrop,
    ImageQrDecode,
    ImageRedact,
    ImageAddBackground,
    ImageCollage,
    ImageRemoveBackground,
    ImageShareSafely,
    // PDF Ring
    PdfMerge,
    PdfSplit,
    PdfCompress,
    PdfPagesToImages,
    PdfExtractText,
    PdfProtect,
    PdfOcr,
    PdfRedact,
    // Video Ring
    VideoCompress,
    VideoTrim,
    VideoToGif,
    VideoExtractAudio,
    VideoChangeSpeed,
    VideoRemoveAudio,
    VideoSaveFrames,
    VideoJoinClips,
    // Audio Ring
    AudioConvert,
    AudioTrim,
    AudioChangeSpeed,
    AudioTranscribe,
    // Files Ring
    FileMove,
    FileCopy,
    FileZip,
    FileCopyPath,
    FileRename,
    FilePinToShelf,
    FileInfo,
    FileOrganizeFolder,
    // Starter Ring
    StarterClipboard,
    StarterScreenshot,
    StarterColorPicker,
    StarterDictate,
    StarterSettings,
}

/// Action executed when a radial slice is triggered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SliceKind {
    BuiltIn(ToolId),
    ShellCommand { cmd: String, args: Vec<String> },
    AppLaunch { program: String, args: Vec<String> },
    Url { url: String },
    FolderTarget { path: PathBuf, mode: FolderMode },
}

/// Single slice entry inside a contextual ring.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SliceAction {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub kind: SliceKind,
    #[serde(default)]
    pub hotkey_digit: Option<u8>,
}

/// A contextual ring definition (e.g., Images, Files, Starter).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RingDefinition {
    pub category: RingCategory,
    pub name: String,
    pub slices: Vec<SliceAction>,
}

fn default_rings() -> Vec<RingDefinition> {
    RingsConfig::builtin_rings()
}

fn default_auto_check_updates() -> bool {
    true
}

fn default_summon_shortcut() -> String {
    "alt+space".to_owned()
}

/// Screen anchor position for the RuneRing overlay, settings sheets, and floating toast pill.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ScreenPosition {
    #[default]
    Center,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl ScreenPosition {
    pub const ALL: [Self; 5] = [
        Self::Center,
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Center => "Center",
            Self::TopLeft => "Top Left",
            Self::TopRight => "Top Right",
            Self::BottomLeft => "Bottom Left",
            Self::BottomRight => "Bottom Right",
        }
    }
}

/// Top-level `rings.toml` configuration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RingsConfig {
    pub look: LookConfig,
    #[serde(default)]
    pub position: ScreenPosition,
    #[serde(default = "default_rings")]
    pub rings: Vec<RingDefinition>,
    #[serde(default = "default_auto_check_updates")]
    pub auto_check_updates: bool,
    #[serde(default = "default_summon_shortcut")]
    pub summon_shortcut: String,
}

impl Default for RingsConfig {
    fn default() -> Self {
        Self::builtin_defaults()
    }
}

impl RingsConfig {
    pub fn builtin_defaults() -> Self {
        Self {
            look: LookConfig::default(),
            position: ScreenPosition::default(),
            rings: Self::builtin_rings(),
            auto_check_updates: default_auto_check_updates(),
            summon_shortcut: default_summon_shortcut(),
        }
    }

    pub fn builtin_rings() -> Vec<RingDefinition> {
        vec![
            RingDefinition {
                category: RingCategory::Images,
                name: "Images".to_owned(),
                slices: vec![
                    builtin_slice("img-convert", "Convert", "convert", ToolId::ImageConvert, 1),
                    builtin_slice(
                        "img-compress",
                        "Compress",
                        "compress",
                        ToolId::ImageCompress,
                        2,
                    ),
                    builtin_slice("img-resize", "Resize", "resize", ToolId::ImageResize, 3),
                    builtin_slice("img-crop", "Crop", "crop", ToolId::ImageCrop, 4),
                    builtin_slice("img-qr", "QR Decode", "qr", ToolId::ImageQrDecode, 5),
                    builtin_slice(
                        "img-copy-path",
                        "Copy Path",
                        "copy-path",
                        ToolId::FileCopyPath,
                        6,
                    ),
                    builtin_slice(
                        "img-remove-bg",
                        "Remove BG",
                        "cutout",
                        ToolId::ImageRemoveBackground,
                        7,
                    ),
                    builtin_slice(
                        "img-share-safely",
                        "Share Safely",
                        "shield",
                        ToolId::ImageShareSafely,
                        8,
                    ),
                    builtin_slice("img-pin", "Pin", "pin", ToolId::FilePinToShelf, 9),
                ],
            },
            RingDefinition {
                category: RingCategory::Video,
                name: "Video".to_owned(),
                slices: vec![
                    builtin_slice(
                        "vid-compress",
                        "Compress",
                        "compress",
                        ToolId::VideoCompress,
                        1,
                    ),
                    builtin_slice("vid-trim", "Trim", "trim", ToolId::VideoTrim, 2),
                    builtin_slice("vid-gif", "To GIF", "gif", ToolId::VideoToGif, 3),
                    builtin_slice("vid-audio", "Audio", "audio", ToolId::VideoExtractAudio, 4),
                    builtin_slice("vid-speed", "Speed", "speed", ToolId::VideoChangeSpeed, 5),
                    builtin_slice("vid-mute", "Mute", "mute", ToolId::VideoRemoveAudio, 6),
                    builtin_slice(
                        "vid-transcribe",
                        "Transcribe",
                        "captions",
                        ToolId::AudioTranscribe,
                        7,
                    ),
                    builtin_slice("vid-pin", "Pin", "pin", ToolId::FilePinToShelf, 8),
                ],
            },
            RingDefinition {
                category: RingCategory::Audio,
                name: "Audio".to_owned(),
                slices: vec![
                    builtin_slice("aud-convert", "Convert", "convert", ToolId::AudioConvert, 1),
                    builtin_slice("aud-trim", "Trim", "trim", ToolId::AudioTrim, 2),
                    builtin_slice("aud-speed", "Speed", "speed", ToolId::AudioChangeSpeed, 3),
                    builtin_slice(
                        "aud-copy-path",
                        "Copy Path",
                        "copy-path",
                        ToolId::FileCopyPath,
                        4,
                    ),
                    builtin_slice(
                        "aud-transcribe",
                        "Transcribe",
                        "captions",
                        ToolId::AudioTranscribe,
                        5,
                    ),
                    builtin_slice("aud-pin", "Pin", "pin", ToolId::FilePinToShelf, 6),
                ],
            },
            RingDefinition {
                category: RingCategory::Pdf,
                name: "PDF".to_owned(),
                slices: vec![
                    builtin_slice("pdf-merge", "Merge", "pdf-merge", ToolId::PdfMerge, 1),
                    builtin_slice("pdf-split", "Split", "pdf-split", ToolId::PdfSplit, 2),
                    builtin_slice(
                        "pdf-compress",
                        "Compress",
                        "compress",
                        ToolId::PdfCompress,
                        3,
                    ),
                    builtin_slice(
                        "pdf-images",
                        "To Images",
                        "pdf-images",
                        ToolId::PdfPagesToImages,
                        4,
                    ),
                    builtin_slice("pdf-ocr", "OCR", "ocr", ToolId::PdfOcr, 5),
                    builtin_slice("pdf-redact", "Redact", "shield", ToolId::PdfRedact, 6),
                    builtin_slice("pdf-pin", "Pin", "pin", ToolId::FilePinToShelf, 7),
                ],
            },
            RingDefinition {
                category: RingCategory::Files,
                name: "Files".to_owned(),
                slices: vec![
                    builtin_slice("file-move", "Move", "move", ToolId::FileMove, 1),
                    builtin_slice("file-copy", "Copy", "copy", ToolId::FileCopy, 2),
                    builtin_slice("file-zip", "Zip", "zip", ToolId::FileZip, 3),
                    builtin_slice(
                        "file-copy-path",
                        "Copy Path",
                        "copy-path",
                        ToolId::FileCopyPath,
                        4,
                    ),
                    builtin_slice("file-rename", "Rename", "rename", ToolId::FileRename, 5),
                    builtin_slice(
                        "file-pin-shelf",
                        "Pin to Shelf",
                        "pin",
                        ToolId::FilePinToShelf,
                        6,
                    ),
                    builtin_slice("file-info", "Info", "info", ToolId::FileInfo, 7),
                    builtin_slice(
                        "file-organize",
                        "Organize",
                        "folder",
                        ToolId::FileOrganizeFolder,
                        8,
                    ),
                ],
            },
            RingDefinition {
                category: RingCategory::Starter,
                name: "Starter".to_owned(),
                slices: vec![
                    builtin_slice(
                        "starter-clipboard",
                        "Clipboard",
                        "clipboard",
                        ToolId::StarterClipboard,
                        1,
                    ),
                    builtin_slice(
                        "starter-screenshot",
                        "Screenshot",
                        "crop",
                        ToolId::StarterScreenshot,
                        2,
                    ),
                    builtin_slice(
                        "starter-color",
                        "Color",
                        "color",
                        ToolId::StarterColorPicker,
                        3,
                    ),
                    builtin_slice(
                        "starter-dictate",
                        "Dictate",
                        "mic",
                        ToolId::StarterDictate,
                        4,
                    ),
                    builtin_slice(
                        "starter-settings",
                        "Settings",
                        "settings",
                        ToolId::StarterSettings,
                        5,
                    ),
                ],
            },
        ]
    }

    /// Returns the configured ring matching `category`, if present.
    pub fn ring_for(&self, category: RingCategory) -> Option<&RingDefinition> {
        self.rings.iter().find(|r| r.category == category)
    }

    /// Returns the slices for `category`, falling back to `Files`, then `Starter`, then the first ring.
    pub fn slices_for(&self, category: RingCategory) -> &[SliceAction] {
        self.ring_for(category)
            .or_else(|| self.ring_for(RingCategory::Files))
            .or_else(|| self.ring_for(RingCategory::Starter))
            .or_else(|| self.rings.first())
            .map(|r| r.slices.as_slice())
            .unwrap_or(&[])
    }

    /// Appends `slice` to the ring matching `category` (creating the ring definition if absent).
    pub fn add_slice(&mut self, category: RingCategory, slice: SliceAction) {
        if let Some(ring) = self.rings.iter_mut().find(|r| r.category == category) {
            ring.slices.push(slice);
        } else {
            self.rings.push(RingDefinition {
                category,
                name: category.name().to_owned(),
                slices: vec![slice],
            });
        }
    }

    /// Removes the slice at `idx` from the ring matching `category`.
    /// Returns `true` if a slice was removed.
    pub fn remove_slice(&mut self, category: RingCategory, idx: usize) -> bool {
        if let Some(ring) = self.rings.iter_mut().find(|r| r.category == category) {
            if idx < ring.slices.len() {
                ring.slices.remove(idx);
                return true;
            }
        }
        false
    }

    /// Reorders the slice at `from` to index `to` within the ring matching `category`.
    /// Returns `true` if both indices were valid.
    pub fn move_slice(&mut self, category: RingCategory, from: usize, to: usize) -> bool {
        if let Some(ring) = self.rings.iter_mut().find(|r| r.category == category) {
            let len = ring.slices.len();
            if from < len && to < len {
                if from != to {
                    let item = ring.slices.remove(from);
                    ring.slices.insert(to, item);
                }
                return true;
            }
        }
        false
    }
}

fn builtin_slice(id: &str, label: &str, icon: &str, tool: ToolId, digit: u8) -> SliceAction {
    SliceAction {
        id: id.to_owned(),
        label: label.to_owned(),
        icon: icon.to_owned(),
        kind: SliceKind::BuiltIn(tool),
        hotkey_digit: Some(digit),
    }
}

/// Parses a `rings.toml` string, falling back to [`RingsConfig::builtin_defaults`]
/// with a human-readable warning string on any parse error.
pub fn load_rings_config_str(toml_str: &str) -> (RingsConfig, Option<String>) {
    match toml::from_str::<RingsConfig>(toml_str) {
        Ok(cfg) => (cfg, None),
        Err(err) => (
            RingsConfig::builtin_defaults(),
            Some(format!(
                "Invalid rings.toml; using built-in defaults ({err})"
            )),
        ),
    }
}

/// Loads `rings.toml` from `path`, falling back to [`RingsConfig::builtin_defaults`]
/// with a clear warning string if the file is missing, unreadable, or invalid TOML.
pub fn load_rings_config(path: &Path) -> (RingsConfig, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(contents) => load_rings_config_str(&contents),
        Err(err) => (
            RingsConfig::builtin_defaults(),
            Some(format!(
                "Could not read {}; using built-in defaults ({err})",
                path.display()
            )),
        ),
    }
}

/// Serializes `config` as pretty TOML and writes it cleanly to `path`,
/// creating parent directories as needed.
pub fn save_rings_config(path: &Path, config: &RingsConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|err| {
                format!(
                    "Failed to create config directory {}: {err}",
                    parent.display()
                )
            })?;
        }
    }

    let toml_str = toml::to_string_pretty(config)
        .map_err(|err| format!("Failed to serialize rings.toml: {err}"))?;

    let tmp_name = format!(
        ".{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("rings.toml")
    );
    let tmp_path = path.with_file_name(tmp_name);

    if std::fs::write(&tmp_path, &toml_str).is_ok() {
        if std::fs::rename(&tmp_path, path).is_ok() {
            return Ok(());
        }
        let _ = std::fs::remove_file(&tmp_path);
    }

    std::fs::write(path, toml_str)
        .map_err(|err| format!("Failed to write {}: {err}", path.display()))
}

/// Expands `{path}`, `{dir}`, `{stem}`, and `{ext}` placeholders for custom shell commands.
pub fn expand_shell_template(template: &str, path: &Path) -> String {
    let full = path.to_string_lossy();
    let dir = path
        .parent()
        .map(|p| p.to_string_lossy())
        .unwrap_or_default();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy())
        .unwrap_or_default();

    template
        .replace("{path}", &full)
        .replace("{dir}", &dir)
        .replace("{stem}", &stem)
        .replace("{ext}", &ext)
}

/// Normalizes and validates a global shortcut string (e.g. `"Alt+Space"` -> `Some("alt+space")`).
///
/// Requires at least one recognized modifier (`alt`, `ctrl`, `shift`, `super`) plus a non-empty key.
pub fn normalize_shortcut(raw: &str) -> Option<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || !trimmed.contains('+') {
        return None;
    }

    let parts: Vec<&str> = trimmed.split('+').map(str::trim).collect();
    if parts.len() < 2 || parts.iter().any(|p| p.is_empty()) {
        return None;
    }

    let (mod_parts, key_part) = parts.split_at(parts.len() - 1);
    let key = key_part[0];
    if !key
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }

    let mut normalized_mods = Vec::with_capacity(mod_parts.len());
    for &m in mod_parts {
        let canonical = match m {
            "alt" => "alt",
            "ctrl" | "control" => "ctrl",
            "shift" => "shift",
            "super" | "meta" | "cmd" | "command" | "win" => "super",
            _ => return None,
        };
        if !normalized_mods.contains(&canonical) {
            normalized_mods.push(canonical);
        }
    }

    if normalized_mods.is_empty() {
        return None;
    }

    normalized_mods.push(key);
    Some(normalized_mods.join("+"))
}

/// Converts a shortcut string (e.g. `"alt+space"`) into a Hyprland `bind` config line.
pub fn hyprland_bind_line(shortcut: &str, binary: &str) -> String {
    let normalized = normalize_shortcut(shortcut).unwrap_or_else(default_summon_shortcut);
    let parts: Vec<&str> = normalized.split('+').collect();
    let (mod_parts, key_part) = parts.split_at(parts.len() - 1);

    let mods = mod_parts
        .iter()
        .map(|m| match *m {
            "alt" => "ALT",
            "ctrl" => "CTRL",
            "shift" => "SHIFT",
            "super" => "SUPER",
            other => other,
        })
        .collect::<Vec<_>>()
        .join(" ");

    let key = match key_part[0] {
        "space" => "SPACE".to_owned(),
        "enter" | "return" => "RETURN".to_owned(),
        "esc" | "escape" => "ESCAPE".to_owned(),
        "tab" => "TAB".to_owned(),
        other => other.to_ascii_uppercase(),
    };

    format!("bind = {mods}, {key}, exec, {binary} --summon")
}
