//! System-level global shortcut conflict detection and live compositor re-binding.
//!
//! On Hyprland / Omarchy (`HYPRLAND_INSTANCE_SIGNATURE` set):
//! - Queries live compositor keybindings via `hyprctl binds -j` to detect conflicts before
//!   modifying anything, returning the conflicting action's description (e.g. `"Toggle dictation"`).
//! - Updates `~/.config/hypr/bindings.lua` (Omarchy) cleanly and runs `hyprctl reload`, or
//!   falls back to `hyprctl keyword bindd` on plain Hyprland so the new shortcut takes effect
//!   immediately without restarting RuneRing.

use std::fmt;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use std::fs;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use std::path::PathBuf;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use std::process::Command;

use serde::Deserialize;

/// Outcome of applying a normalized shortcut to the host desktop environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShortcutApplyResult {
    /// Shortcut was bound live in the active compositor / OS and works immediately.
    AppliedLive,
    /// Shortcut was saved to `rings.toml`; this desktop session applies it on next launch.
    SavedRestartRequired,
}

/// Reason a requested shortcut could not be applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShortcutError {
    /// Another system or compositor action already holds this key combination.
    Conflict { owner: String },
    /// Shortcut string could not be parsed into a valid modifier + key chord.
    Invalid(String),
    /// Updating the desktop shortcut configuration failed.
    ApplyFailed(String),
}

impl fmt::Display for ShortcutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict { owner } => write!(f, "Already used by \"{owner}\""),
            Self::Invalid(msg) => write!(f, "Invalid shortcut: {msg}"),
            Self::ApplyFailed(msg) => write!(f, "Could not bind shortcut: {msg}"),
        }
    }
}

impl std::error::Error for ShortcutError {}

#[derive(Deserialize)]
struct HyprBind {
    #[serde(default)]
    modmask: u32,
    #[serde(default)]
    key: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    dispatcher: String,
    #[serde(default)]
    arg: String,
    #[serde(default)]
    submap: String,
}

/// Converts a normalized shortcut (e.g. `"super+r"`, `"ctrl+shift+space"`) into
/// Hyprland's `(modmask, key)` pair.
///
/// Hyprland modmask bits: `Shift = 1`, `Ctrl = 4`, `Alt = 8`, `Super = 64`.
pub fn shortcut_to_hyprland_modmask_key(normalized: &str) -> Result<(u32, String), ShortcutError> {
    let parts: Vec<&str> = normalized
        .split('+')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() < 2 {
        return Err(ShortcutError::Invalid(
            "Include a modifier and a key".to_owned(),
        ));
    }

    let mut modmask = 0u32;
    for &m in &parts[..parts.len() - 1] {
        match m.to_ascii_lowercase().as_str() {
            "shift" => modmask |= 1,
            "ctrl" | "control" => modmask |= 4,
            "alt" | "option" | "opt" => modmask |= 8,
            "super" | "cmd" | "command" | "meta" | "win" => modmask |= 64,
            other => {
                return Err(ShortcutError::Invalid(format!(
                    "Unknown modifier `{other}`"
                )));
            }
        }
    }
    if modmask == 0 {
        return Err(ShortcutError::Invalid(
            "Include at least one modifier".to_owned(),
        ));
    }

    let key = parts.last().unwrap().to_ascii_lowercase();
    Ok((modmask, key))
}

/// Formats a normalized shortcut for Omarchy's `o.bind("SUPER + R", ...)` Lua API.
pub fn format_omarchy_lua_shortcut(normalized: &str) -> Result<String, ShortcutError> {
    let parts: Vec<&str> = normalized
        .split('+')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() < 2 {
        return Err(ShortcutError::Invalid(
            "Include a modifier and a key".to_owned(),
        ));
    }

    let mut out = Vec::with_capacity(parts.len());
    for &m in &parts[..parts.len() - 1] {
        let token = match m.to_ascii_lowercase().as_str() {
            "shift" => "SHIFT",
            "ctrl" | "control" => "CTRL",
            "alt" | "option" | "opt" => "ALT",
            "super" | "cmd" | "command" | "meta" | "win" => "SUPER",
            other => {
                return Err(ShortcutError::Invalid(format!(
                    "Unknown modifier `{other}`"
                )));
            }
        };
        out.push(token.to_owned());
    }
    let key = match parts.last().unwrap().to_ascii_lowercase().as_str() {
        "enter" | "return" => "RETURN".to_owned(),
        other => other.to_ascii_uppercase(),
    };
    out.push(key);
    Ok(out.join(" + "))
}

/// Parses `hyprctl binds -j` JSON output and returns `Some(owner)` if another non-RuneRing
/// binding already holds `normalized_shortcut` in the default submap.
pub fn parse_hyprland_binds_conflict(
    binds_json: &str,
    normalized_shortcut: &str,
) -> Result<Option<String>, ShortcutError> {
    let (target_modmask, target_key) = shortcut_to_hyprland_modmask_key(normalized_shortcut)?;
    let binds: Vec<HyprBind> = serde_json::from_str(binds_json)
        .map_err(|err| ShortcutError::ApplyFailed(format!("Invalid hyprctl binds JSON: {err}")))?;

    for bind in binds {
        if !bind.submap.is_empty() {
            continue;
        }
        let key_matches = bind.key.eq_ignore_ascii_case(&target_key)
            || (target_key == "enter" && bind.key.eq_ignore_ascii_case("return"))
            || (target_key == "return" && bind.key.eq_ignore_ascii_case("enter"));
        if bind.modmask != target_modmask || !key_matches {
            continue;
        }

        // Ignore RuneRing's own existing binding so re-selecting it never self-conflicts.
        let is_runering = bind.description.eq_ignore_ascii_case("runering")
            || bind.arg.to_ascii_lowercase().contains("runering-app");
        if is_runering {
            continue;
        }

        let owner = if !bind.description.trim().is_empty() {
            bind.description.trim().to_owned()
        } else if !bind.arg.trim().is_empty() {
            bind.arg.trim().to_owned()
        } else if !bind.dispatcher.trim().is_empty() {
            bind.dispatcher.trim().to_owned()
        } else {
            "another shortcut".to_owned()
        };
        return Ok(Some(owner));
    }

    Ok(None)
}

/// Updates or appends RuneRing's `o.bind(...)` entry in Omarchy's `~/.config/hypr/bindings.lua`.
pub fn update_omarchy_bindings_lua(
    content: &str,
    normalized_shortcut: &str,
    exe_path: &str,
) -> Result<String, ShortcutError> {
    let lua_chord = format_omarchy_lua_shortcut(normalized_shortcut)?;
    let escaped_exe = exe_path.replace('\\', "\\\\").replace('"', "\\\"");
    let new_line = format!(r#"o.bind("{lua_chord}", "RuneRing", "{escaped_exe} --summon")"#);

    let mut replaced = false;
    let mut lines: Vec<String> = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        let is_runering_bind = !trimmed.starts_with("--")
            && (trimmed.contains(r#""RuneRing""#) || trimmed.contains("runering-app --summon"));
        if is_runering_bind {
            if !replaced {
                lines.push(new_line.clone());
                replaced = true;
            }
            // Drop any duplicate RuneRing bind lines.
        } else {
            lines.push(line.to_owned());
        }
    }

    if !replaced {
        if !lines.is_empty() && !lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push("-- RuneRing radial launcher".to_owned());
        lines.push(new_line);
    }

    let mut out = lines.join("\n");
    out.push('\n');
    Ok(out)
}

/// Checks for desktop conflicts and applies `normalized_shortcut` live when supported by the OS.
///
/// Intended to be called off the UI thread.
pub fn apply_system_shortcut(
    normalized_shortcut: &str,
    exe_path: Option<&str>,
) -> Result<ShortcutApplyResult, ShortcutError> {
    // Validate syntax on every OS first.
    let _ = shortcut_to_hyprland_modmask_key(normalized_shortcut)?;

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            return apply_hyprland_shortcut(normalized_shortcut, exe_path);
        }
    }

    let _ = exe_path;
    Ok(ShortcutApplyResult::SavedRestartRequired)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn apply_hyprland_shortcut(
    normalized_shortcut: &str,
    exe_path: Option<&str>,
) -> Result<ShortcutApplyResult, ShortcutError> {
    // 1. Check live Hyprland binds for conflicts before modifying anything.
    let binds_out = Command::new("hyprctl")
        .args(["binds", "-j"])
        .output()
        .map_err(|err| ShortcutError::ApplyFailed(format!("hyprctl binds failed: {err}")))?;
    if binds_out.status.success() {
        let json = String::from_utf8_lossy(&binds_out.stdout);
        if let Some(owner) = parse_hyprland_binds_conflict(&json, normalized_shortcut)? {
            return Err(ShortcutError::Conflict { owner });
        }
    }

    let exe = exe_path
        .map(str::to_owned)
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.to_str().map(str::to_owned))
        })
        .unwrap_or_else(|| "runering-app".to_owned());

    // 2. On Omarchy, update `~/.config/hypr/bindings.lua` and run `hyprctl reload`.
    if let Some(home) = std::env::var_os("HOME") {
        let bindings_lua = PathBuf::from(home)
            .join(".config")
            .join("hypr")
            .join("bindings.lua");
        if bindings_lua.is_file() {
            let current = fs::read_to_string(&bindings_lua).map_err(|err| {
                ShortcutError::ApplyFailed(format!("Could not read bindings.lua: {err}"))
            })?;
            let updated = update_omarchy_bindings_lua(&current, normalized_shortcut, &exe)?;
            let tmp = bindings_lua.with_extension("lua.runering.tmp");
            fs::write(&tmp, &updated).map_err(|err| {
                ShortcutError::ApplyFailed(format!("Could not write bindings.lua: {err}"))
            })?;
            fs::rename(&tmp, &bindings_lua).map_err(|err| {
                let _ = fs::remove_file(&tmp);
                ShortcutError::ApplyFailed(format!("Could not replace bindings.lua: {err}"))
            })?;

            let reload = Command::new("hyprctl")
                .arg("reload")
                .output()
                .map_err(|err| {
                    ShortcutError::ApplyFailed(format!("hyprctl reload failed: {err}"))
                })?;
            if !reload.status.success() {
                let stderr = String::from_utf8_lossy(&reload.stderr);
                return Err(ShortcutError::ApplyFailed(format!(
                    "hyprctl reload returned error: {}",
                    stderr.trim()
                )));
            }
            return Ok(ShortcutApplyResult::AppliedLive);
        }
    }

    // 3. Plain Hyprland fallback: bind live via `hyprctl keyword bindd`.
    let parts: Vec<&str> = normalized_shortcut.split('+').collect();
    let mods = parts[..parts.len() - 1]
        .iter()
        .map(|m| m.to_ascii_uppercase())
        .collect::<Vec<_>>()
        .join(" ");
    let key = parts.last().unwrap().to_ascii_uppercase();
    let spec = format!("{mods}, {key}, RuneRing, exec, {exe} --summon");
    let out = Command::new("hyprctl")
        .args(["keyword", "bindd", &spec])
        .output()
        .map_err(|err| ShortcutError::ApplyFailed(format!("hyprctl keyword failed: {err}")))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(ShortcutError::ApplyFailed(format!(
            "hyprctl keyword failed: {}",
            stderr.trim()
        )));
    }
    Ok(ShortcutApplyResult::AppliedLive)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_BINDS: &str = r#"[
      {
        "modmask": 8,
        "submap": "",
        "key": "SPACE",
        "description": "Toggle dictation",
        "dispatcher": "HL.Dispatcher(global)",
        "arg": "315"
      },
      {
        "modmask": 64,
        "submap": "",
        "key": "SPACE",
        "description": "Omarchy menu",
        "dispatcher": "HL.Dispatcher(global)",
        "arg": "367"
      },
      {
        "modmask": 64,
        "submap": "",
        "key": "R",
        "description": "RuneRing",
        "dispatcher": "exec",
        "arg": "/home/abdelilah/.local/bin/runering-app --summon"
      }
    ]"#;

    #[test]
    fn detects_conflicts_and_ignores_runering_self_bind() {
        assert_eq!(
            parse_hyprland_binds_conflict(SAMPLE_BINDS, "alt+space").unwrap(),
            Some("Toggle dictation".to_owned())
        );
        assert_eq!(
            parse_hyprland_binds_conflict(SAMPLE_BINDS, "super+space").unwrap(),
            Some("Omarchy menu".to_owned())
        );
        // RuneRing's own existing bind is never flagged as a conflict.
        assert_eq!(
            parse_hyprland_binds_conflict(SAMPLE_BINDS, "super+r").unwrap(),
            None
        );
        // Unbound chord is free.
        assert_eq!(
            parse_hyprland_binds_conflict(SAMPLE_BINDS, "ctrl+shift+space").unwrap(),
            None
        );
    }

    #[test]
    fn updates_or_appends_omarchy_bindings_lua_cleanly() {
        let existing = "\
-- User bindings
o.bind(\"SUPER + SHIFT + O\", \"Obsidian\", { launch = \"obsidian\" })

-- RuneRing radial launcher
o.bind(\"SUPER + R\", \"RuneRing\", \"/home/user/.local/bin/runering-app --summon\")
";
        let updated = update_omarchy_bindings_lua(
            existing,
            "ctrl+shift+space",
            "/home/user/.local/bin/runering-app",
        )
        .unwrap();
        assert!(updated.contains(
            r#"o.bind("CTRL + SHIFT + SPACE", "RuneRing", "/home/user/.local/bin/runering-app --summon")"#
        ));
        assert!(!updated.contains(r#"o.bind("SUPER + R""#));

        let fresh = "-- Empty bindings\n";
        let appended = update_omarchy_bindings_lua(fresh, "super+k", "/usr/bin/runering-app")
            .unwrap();
        assert!(appended.contains("-- RuneRing radial launcher\n"));
        assert!(appended.contains(
            r#"o.bind("SUPER + K", "RuneRing", "/usr/bin/runering-app --summon")"#
        ));
    }
}
