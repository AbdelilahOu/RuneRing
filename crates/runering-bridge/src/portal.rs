//! XDG Desktop Portal (`org.freedesktop.portal.Screenshot`) client for Linux and
//! cross-platform color/URI parsing helpers for OS screen-capture tools.
//!
//! On Linux (Ubuntu GNOME Wayland/X11, KDE Plasma, Fedora, Hyprland, Sway, etc.),
//! `org.freedesktop.portal.Screenshot` provides native `Screenshot` and `PickColor`
//! dialogs out of the box with zero extra CLI dependencies.

use std::path::PathBuf;

/// Result of an interactive XDG Desktop Portal request (`Screenshot` or `PickColor`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortalOutcome<T> {
    /// Portal completed successfully with the returned payload.
    Success(T),
    /// User cancelled the portal prompt or RuneRing aborted the in-flight request.
    Cancelled,
    /// Portal D-Bus service / session bus is unavailable; caller should try CLI fallbacks.
    Unavailable(String),
    /// Portal returned an unexpected failure.
    Error(String),
}

/// Converts normalized `(r, g, b)` floats in `0.0..=1.0` (as returned by XDG Desktop Portal
/// `PickColor`) into an uppercase `#RRGGBB` hex string.
pub fn format_rgb_f64_hex(r: f64, g: f64, b: f64) -> String {
    let to_u8 = |v: f64| -> u8 {
        if !v.is_finite() {
            return 0;
        }
        (v.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    format!("#{:02X}{:02X}{:02X}", to_u8(r), to_u8(g), to_u8(b))
}

/// Decodes a `file://` URI (such as `file:///home/user/Pictures/Shot%201.png`) into a local
/// [`PathBuf`], returning `None` for non-`file://` schemes or malformed paths.
pub fn parse_file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let trimmed = uri.trim();
    let rest = trimmed.strip_prefix("file://")?;
    let raw_path = if let Some(after_host) = rest.strip_prefix("localhost/") {
        format!("/{after_host}")
    } else if rest.starts_with('/') {
        rest.to_owned()
    } else {
        return None;
    };

    let bytes = raw_path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                decoded.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }

    let path_str = String::from_utf8(decoded).ok()?;
    if path_str.is_empty() || path_str.contains('\0') {
        return None;
    }
    Some(PathBuf::from(path_str))
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parses and normalizes color picker output from any supported OS tool into `#RRGGBB` uppercase:
/// - Hex strings (`#38bdf8`, `38BDF8`, `#38bdf8ff`, or lines containing a `#RRGGBB` token)
/// - macOS AppleScript `choose color` 16-bit RGB tuples (`{65535, 32768, 0}` or `65535, 32768, 0`)
/// - CSS `rgb(R, G, B)` / `rgba(R, G, B, A)` strings (e.g. `zenity --color-selection`)
pub fn parse_color_output(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    // 1. Check each non-empty line (reverse order prefers final stdout result over warnings).
    for line in trimmed.lines().rev() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(hex) = parse_hex_token(line) {
            return Some(hex);
        }
        if let Some(hex) = parse_css_rgb(line) {
            return Some(hex);
        }
        if let Some(hex) = parse_applescript_rgb16(line) {
            return Some(hex);
        }
        // Scan whitespace-separated tokens for an embedded `#RRGGBB` (e.g. grabc/gpick output).
        for token in line.split_whitespace() {
            let cleaned = token.trim_matches(|c: char| matches!(c, ',' | ';' | '(' | ')' | '"'));
            if cleaned.starts_with('#') {
                if let Some(hex) = parse_hex_token(cleaned) {
                    return Some(hex);
                }
            }
        }
    }
    None
}

fn parse_hex_token(token: &str) -> Option<String> {
    let stripped = token.strip_prefix('#').unwrap_or(token);
    if !stripped.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match stripped.len() {
        6 => Some(format!("#{}", stripped.to_ascii_uppercase())),
        8 => Some(format!("#{}", stripped[..6].to_ascii_uppercase())),
        3 => {
            let b = stripped.as_bytes();
            let expand = |c: u8| {
                let ch = (c as char).to_ascii_uppercase();
                format!("{ch}{ch}")
            };
            Some(format!("#{}{}{}", expand(b[0]), expand(b[1]), expand(b[2])))
        }
        _ => None,
    }
}

fn parse_css_rgb(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let inner = lower
        .strip_prefix("rgb(")
        .or_else(|| lower.strip_prefix("rgba("))?
        .strip_suffix(')')?;
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if parts.len() < 3 {
        return None;
    }
    let r = parse_u8_channel(parts[0])?;
    let g = parse_u8_channel(parts[1])?;
    let b = parse_u8_channel(parts[2])?;
    Some(format!("#{r:02X}{g:02X}{b:02X}"))
}

fn parse_u8_channel(s: &str) -> Option<u8> {
    if let Some(pct) = s.strip_suffix('%') {
        let v = pct.trim().parse::<f64>().ok()?;
        if !v.is_finite() {
            return None;
        }
        return Some(((v.clamp(0.0, 100.0) / 100.0) * 255.0).round() as u8);
    }
    let v = s.parse::<f64>().ok()?;
    if !v.is_finite() || !(0.0..=255.0).contains(&v) {
        return None;
    }
    Some(v.round() as u8)
}

fn parse_applescript_rgb16(line: &str) -> Option<String> {
    let inner = line
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(line);
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if parts.len() != 3 {
        return None;
    }
    let r16 = parts[0].parse::<u32>().ok()?;
    let g16 = parts[1].parse::<u32>().ok()?;
    let b16 = parts[2].parse::<u32>().ok()?;
    if r16 > 65535 || g16 > 65535 || b16 > 65535 {
        return None;
    }
    let to_u8 = |v: u32| ((v * 255 + 32767) / 65535) as u8;
    Some(format!(
        "#{:02X}{:02X}{:02X}",
        to_u8(r16),
        to_u8(g16),
        to_u8(b16)
    ))
}

#[cfg(all(unix, not(target_os = "macos")))]
mod linux_dbus {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    use rune_dbus::{
        is_unavailable_error_name, poll_until, Connection, Error, MatchRule, ObjectPath,
        PollSource, Value, VarDict,
    };

    use super::{format_rgb_f64_hex, parse_file_uri_to_path, PortalOutcome};

    pub const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
    pub const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
    pub const SCREENSHOT_IFACE: &str = "org.freedesktop.portal.Screenshot";
    pub const REQUEST_IFACE: &str = "org.freedesktop.portal.Request";

    const RPC_TIMEOUT: Duration = Duration::from_secs(5);
    const POLL_SLICE: Duration = Duration::from_millis(25);
    const RESPONSE_TIMEOUT: Duration = Duration::from_secs(180);

    static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn next_handle_token(prefix: &str) -> String {
        let n = TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        format!("runering_{prefix}_{pid}_{n}")
    }

    fn expected_request_path(unique_name: &str, token: &str) -> Option<String> {
        let sender = unique_name.trim_start_matches(':').replace('.', "_");
        if sender.is_empty()
            || !sender
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return None;
        }
        Some(format!("{PORTAL_PATH}/request/{sender}/{token}"))
    }

    fn is_unavailable_dbus_error(err: &Error) -> bool {
        err.is_service_unavailable()
            || err.is_disconnect()
            || err.error_name().is_some_and(|name| {
                is_unavailable_error_name(name)
                    || name.starts_with("org.freedesktop.DBus.Error.Spawn.")
            })
    }

    fn run_portal_request(
        address: Option<&str>,
        method: &str,
        mut options: HashMap<String, Value>,
        cancel_flag: &AtomicBool,
    ) -> PortalOutcome<VarDict> {
        if cancel_flag.load(Ordering::Acquire) {
            return PortalOutcome::Cancelled;
        }

        let conn = match address {
            Some(addr) => Connection::connect_address(addr, RPC_TIMEOUT),
            None => Connection::session_timeout(RPC_TIMEOUT),
        };
        let conn = match conn {
            Ok(c) => c,
            Err(err) => {
                return PortalOutcome::Unavailable(format!("D-Bus session unavailable: {err}"))
            }
        };

        let Some(unique) = conn.unique_name().map(str::to_owned) else {
            return PortalOutcome::Unavailable("D-Bus connection has no unique name".to_owned());
        };
        let token = next_handle_token(method);
        let Some(predicted_path) = expected_request_path(&unique, &token) else {
            return PortalOutcome::Unavailable("Could not derive portal request path".to_owned());
        };
        options.insert("handle_token".to_owned(), Value::Str(token));

        // Subscribe BEFORE issuing the RPC to eliminate any Response signal race.
        let rule = MatchRule::signal()
            .path(predicted_path.as_str())
            .interface(REQUEST_IFACE)
            .member("Response");
        let mut sub_id = match conn.subscribe(rule, RPC_TIMEOUT) {
            Ok(id) => id,
            Err(err) => {
                return PortalOutcome::Unavailable(format!(
                    "Could not subscribe to portal response: {err}"
                ));
            }
        };

        let actual_path: ObjectPath = match conn.call(
            Some(PORTAL_DEST),
            PORTAL_PATH,
            Some(SCREENSHOT_IFACE),
            method,
            &("", options),
            RPC_TIMEOUT,
        ) {
            Ok(path) => path,
            Err(err) => {
                conn.unsubscribe(sub_id);
                if is_unavailable_dbus_error(&err) {
                    return PortalOutcome::Unavailable(format!(
                        "XDG Screenshot portal unavailable: {err}"
                    ));
                }
                return PortalOutcome::Error(format!("Portal {method} failed: {err}"));
            }
        };

        // Older portal implementations may ignore handle_token and return a different path.
        if actual_path.as_str() != predicted_path {
            conn.unsubscribe(sub_id);
            let actual_rule = MatchRule::signal()
                .path(actual_path.as_str())
                .interface(REQUEST_IFACE)
                .member("Response");
            match conn.subscribe(actual_rule, RPC_TIMEOUT) {
                Ok(id) => sub_id = id,
                Err(err) => {
                    return PortalOutcome::Error(format!(
                        "Could not subscribe to returned portal handle: {err}"
                    ));
                }
            }
        }

        let deadline = Instant::now() + RESPONSE_TIMEOUT;
        let outcome = loop {
            if cancel_flag.load(Ordering::Acquire) {
                let _ = conn.call::<_, ()>(
                    Some(PORTAL_DEST),
                    actual_path.as_str(),
                    Some(REQUEST_IFACE),
                    "Close",
                    &(),
                    Duration::from_secs(1),
                );
                break PortalOutcome::Cancelled;
            }

            if let Some(msg) = conn.try_next_signal(sub_id) {
                match msg.decode_body::<(u32, VarDict)>() {
                    Ok((0, results)) => break PortalOutcome::Success(results),
                    Ok((1, _)) => break PortalOutcome::Cancelled,
                    Ok((code, _)) => {
                        break PortalOutcome::Error(format!(
                            "Portal {method} returned error code {code}"
                        ));
                    }
                    Err(err) => {
                        break PortalOutcome::Error(format!(
                            "Invalid portal {method} response payload: {err}"
                        ));
                    }
                }
            }

            if let Err(err) = conn.pump_incoming() {
                break PortalOutcome::Error(format!("Portal D-Bus connection lost: {err}"));
            }

            if let Some(msg) = conn.try_next_signal(sub_id) {
                match msg.decode_body::<(u32, VarDict)>() {
                    Ok((0, results)) => break PortalOutcome::Success(results),
                    Ok((1, _)) => break PortalOutcome::Cancelled,
                    Ok((code, _)) => {
                        break PortalOutcome::Error(format!(
                            "Portal {method} returned error code {code}"
                        ));
                    }
                    Err(err) => {
                        break PortalOutcome::Error(format!(
                            "Invalid portal {method} response payload: {err}"
                        ));
                    }
                }
            }

            let now = Instant::now();
            if now >= deadline {
                let _ = conn.call::<_, ()>(
                    Some(PORTAL_DEST),
                    actual_path.as_str(),
                    Some(REQUEST_IFACE),
                    "Close",
                    &(),
                    Duration::from_secs(1),
                );
                break PortalOutcome::Cancelled;
            }

            let slice_deadline = Some(now + POLL_SLICE.min(deadline - now));
            let mut sources = [PollSource::read(conn.as_fd())];
            if let Err(err) = poll_until(&mut sources, slice_deadline) {
                break PortalOutcome::Error(format!("Portal poll error: {err}"));
            }
        };

        conn.unsubscribe(sub_id);
        outcome
    }

    pub fn pick_color_on_address(
        address: Option<&str>,
        cancel_flag: &AtomicBool,
    ) -> PortalOutcome<String> {
        match run_portal_request(address, "PickColor", HashMap::new(), cancel_flag) {
            PortalOutcome::Success(results) => {
                let Some(color_val) = results.get("color").map(Value::unwrap_variants) else {
                    return PortalOutcome::Error(
                        "Portal PickColor response missing `color` entry".to_owned(),
                    );
                };
                match color_val {
                    Value::Struct(fields) if fields.len() == 3 => {
                        let rgb: Option<(f64, f64, f64)> = match (
                            fields[0].unwrap_variants(),
                            fields[1].unwrap_variants(),
                            fields[2].unwrap_variants(),
                        ) {
                            (Value::F64(r), Value::F64(g), Value::F64(b)) => Some((*r, *g, *b)),
                            _ => None,
                        };
                        match rgb {
                            Some((r, g, b)) => PortalOutcome::Success(format_rgb_f64_hex(r, g, b)),
                            None => PortalOutcome::Error(
                                "Portal PickColor returned non-float RGB channels".to_owned(),
                            ),
                        }
                    }
                    _ => PortalOutcome::Error(
                        "Portal PickColor returned unexpected `color` type".to_owned(),
                    ),
                }
            }
            PortalOutcome::Cancelled => PortalOutcome::Cancelled,
            PortalOutcome::Unavailable(msg) => PortalOutcome::Unavailable(msg),
            PortalOutcome::Error(msg) => PortalOutcome::Error(msg),
        }
    }

    pub fn screenshot_on_address(
        address: Option<&str>,
        cancel_flag: &AtomicBool,
    ) -> PortalOutcome<PathBuf> {
        let mut options = HashMap::new();
        options.insert("modal".to_owned(), Value::Bool(false));
        options.insert("interactive".to_owned(), Value::Bool(true));

        match run_portal_request(address, "Screenshot", options, cancel_flag) {
            PortalOutcome::Success(results) => {
                let Some(uri_val) = results.get("uri").map(Value::unwrap_variants) else {
                    return PortalOutcome::Error(
                        "Portal Screenshot response missing `uri` entry".to_owned(),
                    );
                };
                let Value::Str(uri) = uri_val else {
                    return PortalOutcome::Error(
                        "Portal Screenshot returned non-string `uri`".to_owned(),
                    );
                };
                match parse_file_uri_to_path(uri) {
                    Some(path) => PortalOutcome::Success(path),
                    None => PortalOutcome::Error(format!(
                        "Portal Screenshot returned unsupported URI `{uri}`"
                    )),
                }
            }
            PortalOutcome::Cancelled => PortalOutcome::Cancelled,
            PortalOutcome::Unavailable(msg) => PortalOutcome::Unavailable(msg),
            PortalOutcome::Error(msg) => PortalOutcome::Error(msg),
        }
    }
}

/// Calls Linux's native XDG Desktop Portal `org.freedesktop.portal.Screenshot.PickColor`
/// on the active user session bus.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn pick_color_portal(cancel_flag: &std::sync::atomic::AtomicBool) -> PortalOutcome<String> {
    linux_dbus::pick_color_on_address(None, cancel_flag)
}

/// Calls `org.freedesktop.portal.Screenshot.PickColor` against an explicit D-Bus address
/// (used by end-to-end integration tests running an isolated `dbus-daemon`).
#[cfg(all(unix, not(target_os = "macos")))]
pub fn pick_color_portal_on_address(
    address: &str,
    cancel_flag: &std::sync::atomic::AtomicBool,
) -> PortalOutcome<String> {
    linux_dbus::pick_color_on_address(Some(address), cancel_flag)
}

/// Calls Linux's native XDG Desktop Portal `org.freedesktop.portal.Screenshot.Screenshot`
/// (interactive region/window/screen capture) on the active user session bus.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn screenshot_portal(cancel_flag: &std::sync::atomic::AtomicBool) -> PortalOutcome<PathBuf> {
    linux_dbus::screenshot_on_address(None, cancel_flag)
}

/// Calls `org.freedesktop.portal.Screenshot.Screenshot` against an explicit D-Bus address
/// (used by end-to-end integration tests running an isolated `dbus-daemon`).
#[cfg(all(unix, not(target_os = "macos")))]
pub fn screenshot_portal_on_address(
    address: &str,
    cancel_flag: &std::sync::atomic::AtomicBool,
) -> PortalOutcome<PathBuf> {
    linux_dbus::screenshot_on_address(Some(address), cancel_flag)
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
pub fn pick_color_portal(_cancel_flag: &std::sync::atomic::AtomicBool) -> PortalOutcome<String> {
    PortalOutcome::Unavailable("XDG Desktop Portal is Linux-only".to_owned())
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
pub fn screenshot_portal(_cancel_flag: &std::sync::atomic::AtomicBool) -> PortalOutcome<PathBuf> {
    PortalOutcome::Unavailable("XDG Desktop Portal is Linux-only".to_owned())
}
