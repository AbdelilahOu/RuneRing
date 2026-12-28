use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Content classification for a clipboard history entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ClipboardKind {
    Text,
    Link,
    ImagePath,
    FilePath,
}

impl ClipboardKind {
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Text => "TXT",
            Self::Link => "URL",
            Self::ImagePath => "IMG",
            Self::FilePath => "FILE",
        }
    }

    const fn as_json_str(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Link => "Link",
            Self::ImagePath => "ImagePath",
            Self::FilePath => "FilePath",
        }
    }

    fn from_json_str(s: &str) -> Result<Self, String> {
        match s {
            "Text" => Ok(Self::Text),
            "Link" => Ok(Self::Link),
            "ImagePath" => Ok(Self::ImagePath),
            "FilePath" => Ok(Self::FilePath),
            other => Err(format!("unknown ClipboardKind '{other}'")),
        }
    }
}

/// A single recorded clipboard item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardEntry {
    pub id: u64,
    pub kind: ClipboardKind,
    pub content: String,
    pub pinned: bool,
    pub timestamp_secs: u64,
}

/// Bounded, deduplicating clipboard history with pin preservation and JSON persistence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardHistory {
    entries: Vec<ClipboardEntry>,
    max_entries: usize,
    next_id: u64,
}

impl ClipboardHistory {
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: Vec::new(),
            max_entries,
            next_id: 1,
        }
    }

    pub fn max_entries(&self) -> usize {
        self.max_entries
    }

    /// Inserts an item at the front of the history.
    ///
    /// - If an entry with identical `content` already exists, it is moved to the front
    ///   (preserving its `id` and `pinned` flag while updating `kind` and `timestamp_secs`).
    /// - Evicts the oldest unpinned entries whenever length exceeds `max_entries`,
    ///   while always preserving pinned entries.
    pub fn push(&mut self, kind: ClipboardKind, content: String, timestamp_secs: u64) -> u64 {
        if let Some(pos) = self.entries.iter().position(|e| e.content == content) {
            let mut existing = self.entries.remove(pos);
            existing.kind = kind;
            existing.timestamp_secs = timestamp_secs;
            let id = existing.id;
            self.entries.insert(0, existing);
            return id;
        }

        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.entries.insert(
            0,
            ClipboardEntry {
                id,
                kind,
                content,
                pinned: false,
                timestamp_secs,
            },
        );
        self.evict_excess();
        id
    }

    /// Toggles the pinned flag on the entry matching `id`.
    /// Returns the new pinned state, or `false` if `id` was not found.
    pub fn toggle_pin(&mut self, id: u64) -> bool {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.pinned = !entry.pinned;
            entry.pinned
        } else {
            false
        }
    }

    /// Case-insensitive substring search returning pinned entries first, then recency order.
    pub fn search(&self, query: &str) -> Vec<&ClipboardEntry> {
        let needle = query.trim().to_lowercase();
        let mut pinned = Vec::new();
        let mut unpinned = Vec::new();

        for entry in &self.entries {
            let matches = needle.is_empty() || entry.content.to_lowercase().contains(&needle);
            if !matches {
                continue;
            }
            if entry.pinned {
                pinned.push(entry);
            } else {
                unpinned.push(entry);
            }
        }

        pinned.extend(unpinned);
        pinned
    }

    /// Returns all entries in recency order (newest first).
    pub fn entries(&self) -> &[ClipboardEntry] {
        &self.entries
    }

    /// Persists the history as standard JSON at `path`.
    pub fn save_json(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let json = serialize_entries_json(&self.entries);
        std::fs::write(path, json)
    }

    /// Loads clipboard history from JSON at `path`, falling back to an empty history
    /// with a human-readable warning if the file is missing, unreadable, or corrupt.
    pub fn load_json(path: &Path, max_entries: usize) -> (Self, Option<String>) {
        let raw = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) => {
                return (
                    Self::new(max_entries),
                    Some(format!(
                        "Could not read clipboard history {}: {err}",
                        path.display()
                    )),
                );
            }
        };

        match parse_entries_json(&raw) {
            Ok(entries) => {
                let next_id = entries
                    .iter()
                    .map(|e| e.id)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1)
                    .max(1);
                let mut history = Self {
                    entries,
                    max_entries,
                    next_id,
                };
                history.evict_excess();
                (history, None)
            }
            Err(err) => (
                Self::new(max_entries),
                Some(format!(
                    "Invalid clipboard history {}; starting empty ({err})",
                    path.display()
                )),
            ),
        }
    }

    fn evict_excess(&mut self) {
        while self.entries.len() > self.max_entries {
            if let Some(pos) = self.entries.iter().rposition(|e| !e.pinned) {
                self.entries.remove(pos);
            } else {
                break;
            }
        }
    }
}

fn push_json_escaped(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn serialize_entries_json(entries: &[ClipboardEntry]) -> String {
    let mut out = String::from("[\n");
    for (idx, e) in entries.iter().enumerate() {
        if idx > 0 {
            out.push_str(",\n");
        }
        let _ = write!(
            out,
            "  {{\"id\":{},\"kind\":\"{}\",\"content\":",
            e.id,
            e.kind.as_json_str()
        );
        push_json_escaped(&mut out, &e.content);
        let _ = write!(
            out,
            ",\"pinned\":{},\"timestamp_secs\":{}}}",
            e.pinned, e.timestamp_secs
        );
    }
    out.push_str("\n]\n");
    out
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn expect(&mut self, expected: u8) -> Result<(), String> {
        self.skip_ws();
        match self.bytes.get(self.pos) {
            Some(&b) if b == expected => {
                self.pos += 1;
                Ok(())
            }
            Some(&b) => Err(format!(
                "expected '{}' at byte {}, found '{}'",
                expected as char, self.pos, b as char
            )),
            None => Err(format!(
                "unexpected EOF waiting for '{}'",
                expected as char
            )),
        }
    }

    fn parse_u64(&mut self) -> Result<u64, String> {
        self.skip_ws();
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        if self.pos == start {
            return Err(format!("expected unsigned integer at byte {}", self.pos));
        }
        let slice = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "invalid utf-8 in integer".to_owned())?;
        slice
            .parse::<u64>()
            .map_err(|e| format!("invalid u64 '{slice}': {e}"))
    }

    fn parse_bool(&mut self) -> Result<bool, String> {
        self.skip_ws();
        if self.bytes[self.pos..].starts_with(b"true") {
            self.pos += 4;
            Ok(true)
        } else if self.bytes[self.pos..].starts_with(b"false") {
            self.pos += 5;
            Ok(false)
        } else {
            Err(format!("expected boolean at byte {}", self.pos))
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err("truncated \\uXXXX escape".to_owned());
        }
        let s = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
            .map_err(|_| "invalid utf-8 in \\u escape".to_owned())?;
        self.pos += 4;
        u16::from_str_radix(s, 16).map_err(|_| format!("invalid hex escape '\\u{s}'"))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self
                    .bytes
                    .get(self.pos)
                    .ok_or_else(|| "unterminated escape sequence".to_owned())?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\x08'),
                    b'f' => out.push('\x0c'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&code) {
                            if self.pos + 2 > self.bytes.len()
                                || &self.bytes[self.pos..self.pos + 2] != b"\\u"
                            {
                                return Err("unpaired high surrogate".to_owned());
                            }
                            self.pos += 2;
                            let low = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err("invalid low surrogate".to_owned());
                            }
                            let combined = 0x10000
                                + (((u32::from(code) - 0xD800) << 10)
                                    | (u32::from(low) - 0xDC00));
                            let ch = char::from_u32(combined)
                                .ok_or_else(|| "invalid unicode scalar".to_owned())?;
                            out.push(ch);
                        } else {
                            let ch = char::from_u32(u32::from(code))
                                .ok_or_else(|| "invalid unicode scalar".to_owned())?;
                            out.push(ch);
                        }
                    }
                    other => return Err(format!("invalid escape '\\{}'", other as char)),
                }
            } else {
                // Copy valid UTF-8 slice up to next control/quote/backslash.
                let start = self.pos;
                while self.pos < self.bytes.len() {
                    let c = self.bytes[self.pos];
                    if c == b'"' || c == b'\\' {
                        break;
                    }
                    if c < 0x20 {
                        return Err("unescaped control character in JSON string".to_owned());
                    }
                    self.pos += 1;
                }
                let chunk = std::str::from_utf8(&self.bytes[start..self.pos])
                    .map_err(|_| "invalid utf-8 in JSON string".to_owned())?;
                out.push_str(chunk);
            }
        }
        Err("unterminated JSON string".to_owned())
    }

    fn parse_entry(&mut self) -> Result<ClipboardEntry, String> {
        self.expect(b'{')?;
        let mut id: Option<u64> = None;
        let mut kind: Option<ClipboardKind> = None;
        let mut content: Option<String> = None;
        let mut pinned: Option<bool> = None;
        let mut timestamp_secs: Option<u64> = None;

        if self.peek() == Some(b'}') {
            return Err("empty ClipboardEntry object".to_owned());
        }

        loop {
            let key = self.parse_string()?;
            self.expect(b':')?;
            match key.as_str() {
                "id" => id = Some(self.parse_u64()?),
                "kind" => {
                    let s = self.parse_string()?;
                    kind = Some(ClipboardKind::from_json_str(&s)?);
                }
                "content" => content = Some(self.parse_string()?),
                "pinned" => pinned = Some(self.parse_bool()?),
                "timestamp_secs" => timestamp_secs = Some(self.parse_u64()?),
                other => return Err(format!("unexpected field '{other}'")),
            }

            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(format!("expected ',' or '}}' at byte {}", self.pos)),
            }
        }

        Ok(ClipboardEntry {
            id: id.ok_or_else(|| "missing field 'id'".to_owned())?,
            kind: kind.ok_or_else(|| "missing field 'kind'".to_owned())?,
            content: content.ok_or_else(|| "missing field 'content'".to_owned())?,
            pinned: pinned.ok_or_else(|| "missing field 'pinned'".to_owned())?,
            timestamp_secs: timestamp_secs
                .ok_or_else(|| "missing field 'timestamp_secs'".to_owned())?,
        })
    }

    fn parse_entries(&mut self) -> Result<Vec<ClipboardEntry>, String> {
        self.expect(b'[')?;
        let mut entries = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
        } else {
            loop {
                entries.push(self.parse_entry()?);
                match self.peek() {
                    Some(b',') => {
                        self.pos += 1;
                    }
                    Some(b']') => {
                        self.pos += 1;
                        break;
                    }
                    _ => return Err(format!("expected ',' or ']' at byte {}", self.pos)),
                }
            }
        }
        self.skip_ws();
        if self.pos != self.bytes.len() {
            return Err(format!("trailing characters at byte {}", self.pos));
        }
        Ok(entries)
    }
}

fn parse_entries_json(raw: &str) -> Result<Vec<ClipboardEntry>, String> {
    JsonParser::new(raw).parse_entries()
}
