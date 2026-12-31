/// Formats a normalized shortcut (e.g. `"super+r"`, `"ctrl+shift+space"`) into
/// display keycap labels (`["Super", "R"]`, `["Ctrl", "Shift", "Space"]`).
pub fn shortcut_keycaps(normalized: &str) -> Vec<String> {
    normalized
        .split('+')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "super" | "cmd" | "command" | "meta" | "win" => {
                if cfg!(target_os = "macos") {
                    "⌘".to_owned()
                } else {
                    "Super".to_owned()
                }
            }
            "ctrl" | "control" => {
                if cfg!(target_os = "macos") {
                    "⌃".to_owned()
                } else {
                    "Ctrl".to_owned()
                }
            }
            "alt" | "option" | "opt" => {
                if cfg!(target_os = "macos") {
                    "⌥".to_owned()
                } else {
                    "Alt".to_owned()
                }
            }
            "shift" => {
                if cfg!(target_os = "macos") {
                    "⇧".to_owned()
                } else {
                    "Shift".to_owned()
                }
            }
            "space" => "Space".to_owned(),
            "enter" | "return" => "Return".to_owned(),
            "tab" => "Tab".to_owned(),
            "backspace" => "Backspace".to_owned(),
            "delete" => "Delete".to_owned(),
            "print" | "printscreen" => "Print".to_owned(),
            other => other.to_ascii_uppercase(),
        })
        .collect()
}
