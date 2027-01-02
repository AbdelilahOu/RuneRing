use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use image::{DynamicImage, ImageFormat, RgbaImage};

use crate::error::WorkerError;
use crate::runner::JobOutcome;
use crate::save::unique_sibling_path;
use crate::undo::{UndoEntry, UndoStore};

/// Categories of personally identifiable information or secrets detected offline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PiiKind {
    Email,
    Phone,
    CreditCard,
    Ipv4,
    SecretToken,
}

/// A single PII or secret match discovered in text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PiiMatch {
    pub kind: PiiKind,
    pub value: String,
}

/// A normalized `[0.0..=1.0]` bounding box detected by offline AI PII / face scanning.
#[derive(Clone, Debug, PartialEq)]
pub struct NormalizedRedactionBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub label: String,
}

/// Pure-Rust, 100% offline subject cutout that works out-of-the-box without external models.
///
/// Samples image border pixels to estimate the background color (per-channel median), runs
/// an edge-seeded BFS flood-fill marking connected background pixels within Euclidean RGB
/// distance `38.0`, applies a soft 2-pixel feathered alpha ramp along foreground boundaries,
/// writes a non-destructive `_nobg.png` sibling, and records an undo entry.
pub fn remove_background(input: &Path, undo: &UndoStore) -> Result<JobOutcome, WorkerError> {
    let img = crate::tools::images::open_image(input)?;
    let mut rgba = img.to_rgba8();
    let (w, h) = (rgba.width(), rgba.height());
    if w == 0 || h == 0 {
        return Err(WorkerError::InvalidInput(
            "cannot remove background from empty image".into(),
        ));
    }

    let bg = estimate_border_rgb(&rgba);
    const BG_THRESHOLD: f32 = 38.0;

    let total = (w as usize) * (h as usize);
    let mut visited = vec![false; total];
    let mut is_bg = vec![false; total];
    let mut queue = VecDeque::new();

    let try_seed =
        |x: u32, y: u32, visited: &mut [bool], is_bg: &mut [bool], q: &mut VecDeque<(u32, u32)>| {
            let idx = (y as usize) * (w as usize) + (x as usize);
            if visited[idx] {
                return;
            }
            let px = rgba.get_pixel(x, y).0;
            if px[3] == 0 || rgb_distance([px[0], px[1], px[2]], bg) <= BG_THRESHOLD {
                visited[idx] = true;
                is_bg[idx] = true;
                q.push_back((x, y));
            }
        };

    for x in 0..w {
        try_seed(x, 0, &mut visited, &mut is_bg, &mut queue);
        if h > 1 {
            try_seed(x, h - 1, &mut visited, &mut is_bg, &mut queue);
        }
    }
    for y in 1..h.saturating_sub(1) {
        try_seed(0, y, &mut visited, &mut is_bg, &mut queue);
        if w > 1 {
            try_seed(w - 1, y, &mut visited, &mut is_bg, &mut queue);
        }
    }

    while let Some((cx, cy)) = queue.pop_front() {
        let neighbors = [
            (cx.wrapping_sub(1), cy, cx > 0),
            (cx + 1, cy, cx + 1 < w),
            (cx, cy.wrapping_sub(1), cy > 0),
            (cx, cy + 1, cy + 1 < h),
        ];
        for (nx, ny, valid) in neighbors {
            if !valid {
                continue;
            }
            let nidx = (ny as usize) * (w as usize) + (nx as usize);
            if visited[nidx] {
                continue;
            }
            let px = rgba.get_pixel(nx, ny).0;
            if px[3] == 0 || rgb_distance([px[0], px[1], px[2]], bg) <= BG_THRESHOLD {
                visited[nidx] = true;
                is_bg[nidx] = true;
                queue.push_back((nx, ny));
            }
        }
    }

    // Apply transparent background + 2-pixel feathered alpha ramp along foreground boundaries.
    let mut bg_count = 0usize;
    for y in 0..h {
        for x in 0..w {
            let idx = (y as usize) * (w as usize) + (x as usize);
            let px = rgba.get_pixel_mut(x, y);
            if is_bg[idx] {
                px.0[3] = 0;
                bg_count += 1;
            } else {
                let mut min_dist_sq = 9i32;
                let y0 = y.saturating_sub(2);
                let y1 = (y + 2).min(h - 1);
                let x0 = x.saturating_sub(2);
                let x1 = (x + 2).min(w - 1);
                for ny in y0..=y1 {
                    let dy = ny as i32 - y as i32;
                    for nx in x0..=x1 {
                        let nidx = (ny as usize) * (w as usize) + (nx as usize);
                        if is_bg[nidx] {
                            let dx = nx as i32 - x as i32;
                            let d2 = dx * dx + dy * dy;
                            if d2 < min_dist_sq {
                                min_dist_sq = d2;
                            }
                        }
                    }
                }
                if min_dist_sq <= 1 {
                    // Direct 1px boundary: smooth feathered alpha
                    px.0[3] = ((f32::from(px.0[3]) * 0.55).round() as u8).min(px.0[3]);
                } else if min_dist_sq <= 4 {
                    // 2px boundary ramp
                    px.0[3] = ((f32::from(px.0[3]) * 0.85).round() as u8).min(px.0[3]);
                }
            }
        }
    }

    let mut png_bytes = Vec::new();
    DynamicImage::ImageRgba8(rgba).write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)?;

    let out_path = unique_sibling_path(input, "_nobg", "png");
    fs::write(&out_path, &png_bytes)?;

    let undo_id = undo.record(&UndoEntry {
        action: "Remove background".to_owned(),
        created_outputs: vec![out_path.clone()],
        moved_pairs: vec![],
    })?;

    let pct = ((bg_count as f64 / total as f64) * 100.0).round() as u32;
    Ok(JobOutcome {
        summary: format!("Removed background ({pct}% transparent)"),
        primary_output: Some(out_path),
        undo_id: Some(undo_id),
    })
}

fn estimate_border_rgb(rgba: &RgbaImage) -> [u8; 3] {
    let (w, h) = (rgba.width(), rgba.height());
    let mut rs = Vec::new();
    let mut gs = Vec::new();
    let mut bs = Vec::new();

    for x in 0..w {
        let top = rgba.get_pixel(x, 0).0;
        rs.push(top[0]);
        gs.push(top[1]);
        bs.push(top[2]);
        if h > 1 {
            let bot = rgba.get_pixel(x, h - 1).0;
            rs.push(bot[0]);
            gs.push(bot[1]);
            bs.push(bot[2]);
        }
    }
    for y in 1..h.saturating_sub(1) {
        let left = rgba.get_pixel(0, y).0;
        rs.push(left[0]);
        gs.push(left[1]);
        bs.push(left[2]);
        if w > 1 {
            let right = rgba.get_pixel(w - 1, y).0;
            rs.push(right[0]);
            gs.push(right[1]);
            bs.push(right[2]);
        }
    }

    rs.sort_unstable();
    gs.sort_unstable();
    bs.sort_unstable();
    let mid = rs.len() / 2;
    [
        rs.get(mid).copied().unwrap_or(0),
        gs.get(mid).copied().unwrap_or(0),
        bs.get(mid).copied().unwrap_or(0),
    ]
}

fn rgb_distance(a: [u8; 3], b: [u8; 3]) -> f32 {
    let dr = f32::from(a[0]) - f32::from(b[0]);
    let dg = f32::from(a[1]) - f32::from(b[1]);
    let db = f32::from(a[2]) - f32::from(b[2]);
    (dr * dr + dg * dg + db * db).sqrt()
}

/// Pure-Rust deterministic detector catching emails, phone numbers, Luhn-validated
/// credit card numbers (13–19 digits), IPv4 addresses, and common API secret tokens.
pub fn detect_pii_patterns(text: &str) -> Vec<PiiMatch> {
    let mut matches = Vec::new();
    let mut seen: HashSet<(PiiKind, String)> = HashSet::new();

    let mut push_match = |kind: PiiKind, value: String| {
        if seen.insert((kind, value.clone())) {
            matches.push(PiiMatch { kind, value });
        }
    };

    // 1. Token-based checks: SecretToken (including "Bearer <token>"), Email, IPv4.
    let raw_tokens: Vec<&str> = text.split_whitespace().collect();
    let mut i = 0;
    while i < raw_tokens.len() {
        let tok = trim_token_punct(raw_tokens[i]);
        if tok.eq_ignore_ascii_case("bearer") && i + 1 < raw_tokens.len() {
            let next_tok = trim_token_punct(raw_tokens[i + 1]);
            if next_tok.len() >= 12 && next_tok.chars().all(is_token_char) {
                push_match(PiiKind::SecretToken, format!("Bearer {next_tok}"));
                i += 2;
                continue;
            }
        }

        if is_secret_token(tok) {
            push_match(PiiKind::SecretToken, tok.to_owned());
        } else if is_valid_email(tok) {
            push_match(PiiKind::Email, tok.to_owned());
        } else if is_valid_ipv4(tok) {
            push_match(PiiKind::Ipv4, tok.to_owned());
        }
        i += 1;
    }

    // 2. Span-based check for Luhn-validated 13..=19 digit credit card numbers.
    let mut card_spans: Vec<(usize, usize)> = Vec::new();
    for (start, end, span) in
        scan_numeric_spans(text, |b| b.is_ascii_digit() || b == b' ' || b == b'-')
    {
        let digits: String = span.chars().filter(char::is_ascii_digit).collect();
        if (13..=19).contains(&digits.len()) && luhn_valid(&digits) {
            card_spans.push((start, end));
            push_match(PiiKind::CreditCard, span.to_owned());
        }
    }

    // 3. Span-based check for phone numbers (excluding spans overlapping credit cards or IPv4s).
    for (start, end, span) in scan_phone_spans(text) {
        if card_spans.iter().any(|&(cs, ce)| start < ce && end > cs) {
            continue;
        }
        if is_valid_ipv4(span) {
            continue;
        }
        let digit_count = span.bytes().filter(u8::is_ascii_digit).count();
        let has_sep = span.starts_with('+')
            || span
                .bytes()
                .any(|b| matches!(b, b'-' | b'.' | b'(' | b')' | b' '));
        if (10..=15).contains(&digit_count) && has_sep && looks_like_phone(span) {
            push_match(PiiKind::Phone, span.to_owned());
        }
    }

    matches
}

fn trim_token_punct(s: &str) -> &str {
    s.trim_matches(|c: char| {
        matches!(
            c,
            '<' | '>' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | '"' | '\'' | ':'
        )
    })
    .trim_end_matches('.')
}

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '~' | '+' | '/' | '=')
}

fn is_secret_token(tok: &str) -> bool {
    if !tok.chars().all(is_token_char) {
        return false;
    }
    if (tok.starts_with("sk-") && tok.len() >= 12)
        || ((tok.starts_with("ghp_")
            || tok.starts_with("gho_")
            || tok.starts_with("ghu_")
            || tok.starts_with("ghs_")
            || tok.starts_with("xoxb-")
            || tok.starts_with("xoxp-"))
            && tok.len() >= 16)
    {
        return true;
    }
    if tok.starts_with("AKIA")
        && tok.len() == 20
        && tok
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        return true;
    }
    false
}

fn is_valid_email(tok: &str) -> bool {
    let mut parts = tok.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    if local.is_empty() || domain.is_empty() {
        return false;
    }
    if !local
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'%' | b'+' | b'-'))
    {
        return false;
    }
    let labels: Vec<&str> = domain.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    for label in &labels {
        if label.is_empty()
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return false;
        }
    }
    let tld = labels.last().copied().unwrap_or("");
    tld.len() >= 2 && tld.bytes().all(|b| b.is_ascii_alphabetic())
}

fn is_valid_ipv4(tok: &str) -> bool {
    let parts: Vec<&str> = tok.split('.').collect();
    if parts.len() != 4 {
        return false;
    }
    for part in parts {
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        if part.len() > 1 && part.starts_with('0') {
            return false;
        }
        if part.parse::<u8>().is_err() {
            return false;
        }
    }
    true
}

fn luhn_valid(digits: &str) -> bool {
    if digits.len() < 13 || digits.len() > 19 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if digits.bytes().all(|b| b == digits.as_bytes()[0]) {
        return false;
    }
    let mut sum = 0u32;
    for (idx, b) in digits.bytes().rev().enumerate() {
        let mut d = u32::from(b - b'0');
        if idx % 2 == 1 {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
    }
    sum.is_multiple_of(10)
}

fn scan_numeric_spans(text: &str, allowed: impl Fn(u8) -> bool) -> Vec<(usize, usize, &str)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            let mut end = i + 1;
            let mut j = i + 1;
            while j < bytes.len() && allowed(bytes[j]) {
                if bytes[j].is_ascii_digit() {
                    end = j + 1;
                }
                j += 1;
            }
            out.push((start, end, &text[start..end]));
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

fn scan_phone_spans(text: &str) -> Vec<(usize, usize, &str)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let starts_phone = bytes[i].is_ascii_digit()
            || (bytes[i] == b'+' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit())
            || (bytes[i] == b'(' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit());
        if starts_phone {
            let start = i;
            let mut end = i + 1;
            let mut j = i + 1;
            while j < bytes.len()
                && (bytes[j].is_ascii_digit()
                    || matches!(bytes[j], b'-' | b'.' | b' ' | b'(' | b')'))
            {
                if bytes[j].is_ascii_digit() {
                    end = j + 1;
                }
                j += 1;
            }
            let slice = text[start..end].trim();
            if !slice.is_empty() {
                out.push((start, end, slice));
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

fn looks_like_phone(span: &str) -> bool {
    // Reject unbalanced parentheses or trailing/leading junk.
    let open = span.bytes().filter(|&b| b == b'(').count();
    let close = span.bytes().filter(|&b| b == b')').count();
    if open != close || open > 1 {
        return false;
    }
    // Reject spans with more than 3 dot-separated groups (e.g. version strings/IPs).
    let dot_groups = span.split('.').count();
    !(dot_groups > 3 && span.contains('.'))
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

/// Runs offline PII detection (`tesseract` TSV OCR + deterministic PII pattern matching)
/// and YCbCr skin-tone/face detection on `image_path`, returning normalized `[0.0..=1.0]`
/// redaction bounding boxes.
pub fn detect_normalized_pii_boxes(image_path: &Path) -> Vec<NormalizedRedactionBox> {
    let Ok(img) = crate::tools::images::open_image(image_path) else {
        return Vec::new();
    };
    let rgba = img.to_rgba8();
    let (img_w, img_h) = (rgba.width(), rgba.height());
    if img_w == 0 || img_h == 0 {
        return Vec::new();
    }

    let fw = img_w as f32;
    let fh = img_h as f32;
    let to_norm = |rect: Rect, label: &str| -> NormalizedRedactionBox {
        let x = (rect.x as f32 / fw).clamp(0.0, 1.0);
        let y = (rect.y as f32 / fh).clamp(0.0, 1.0);
        let w = (rect.w as f32 / fw).clamp(0.0, 1.0 - x);
        let h = (rect.h as f32 / fh).clamp(0.0, 1.0 - y);
        NormalizedRedactionBox {
            x,
            y,
            w,
            h,
            label: label.to_owned(),
        }
    };

    let mut out = Vec::new();
    for rect in detect_pii_boxes_with_tesseract(image_path, img_w, img_h) {
        out.push(to_norm(rect, "PII"));
    }
    for rect in detect_skin_tone_regions(&rgba) {
        out.push(to_norm(rect, "Face"));
    }
    out
}

/// Offline privacy-protection pipeline:
/// - If `tesseract` is available on `PATH`, detects PII word/line bounding boxes via TSV OCR
///   and blurs every matched region.
/// - Runs a conservative pure-Rust YCbCr skin-tone cluster detector (with aspect-ratio,
///   fill-density, and minimum-area filtering) and blurs detected face/skin regions.
/// - Saves a non-destructive sibling `_safe.png` and records an undo entry.
pub fn share_safely(input: &Path, undo: &UndoStore) -> Result<JobOutcome, WorkerError> {
    let img = crate::tools::images::open_image(input)?;
    let mut rgba = img.to_rgba8();
    let (img_w, img_h) = (rgba.width(), rgba.height());
    if img_w == 0 || img_h == 0 {
        return Err(WorkerError::InvalidInput(
            "cannot protect empty image".into(),
        ));
    }

    let mut regions = Vec::new();
    regions.extend(detect_pii_boxes_with_tesseract(input, img_w, img_h));
    regions.extend(detect_skin_tone_regions(&rgba));

    for rect in &regions {
        let rx = rect.x.min(img_w.saturating_sub(1));
        let ry = rect.y.min(img_h.saturating_sub(1));
        let rw = rect.w.min(img_w.saturating_sub(rx)).max(1);
        let rh = rect.h.min(img_h.saturating_sub(ry)).max(1);

        let sub = image::imageops::crop_imm(&rgba, rx, ry, rw, rh).to_image();
        let sigma = ((rw.min(rh) as f32) * 0.14).clamp(8.0, 22.0);
        let blurred = image::imageops::blur(&sub, sigma);
        image::imageops::replace(&mut rgba, &blurred, i64::from(rx), i64::from(ry));
    }

    let mut png_bytes = Vec::new();
    DynamicImage::ImageRgba8(rgba).write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)?;

    let out_path = unique_sibling_path(input, "_safe", "png");
    fs::write(&out_path, &png_bytes)?;

    let undo_id = undo.record(&UndoEntry {
        action: format!("Share safely ({} region(s) blurred)", regions.len()),
        created_outputs: vec![out_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!("Share Safely: blurred {} region(s)", regions.len()),
        primary_output: Some(out_path),
        undo_id: Some(undo_id),
    })
}

fn detect_pii_boxes_with_tesseract(input: &Path, img_w: u32, img_h: u32) -> Vec<Rect> {
    let Ok(output) = Command::new("tesseract")
        .arg(input)
        .args(["stdout", "tsv"])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let tsv = String::from_utf8_lossy(&output.stdout);

    struct WordBox {
        rect: Rect,
        text: String,
    }

    let mut lines: BTreeMap<(i32, i32, i32, i32), Vec<WordBox>> = BTreeMap::new();
    for line in tsv.lines().skip(1) {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 12 {
            continue;
        }
        let text = cols[11].trim();
        if text.is_empty() {
            continue;
        }
        let (Ok(page), Ok(block), Ok(par), Ok(lnum)) = (
            cols[1].parse::<i32>(),
            cols[2].parse::<i32>(),
            cols[3].parse::<i32>(),
            cols[4].parse::<i32>(),
        ) else {
            continue;
        };
        let (Ok(left), Ok(top), Ok(width), Ok(height)) = (
            cols[6].parse::<u32>(),
            cols[7].parse::<u32>(),
            cols[8].parse::<u32>(),
            cols[9].parse::<u32>(),
        ) else {
            continue;
        };
        if width == 0 || height == 0 {
            continue;
        }
        lines
            .entry((page, block, par, lnum))
            .or_default()
            .push(WordBox {
                rect: Rect {
                    x: left,
                    y: top,
                    w: width,
                    h: height,
                },
                text: text.to_owned(),
            });
    }

    let mut boxes = Vec::new();
    for words in lines.values() {
        let joined = words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let line_matches = detect_pii_patterns(&joined);
        if line_matches.is_empty() {
            continue;
        }
        for word in words {
            let word_direct = !detect_pii_patterns(&word.text).is_empty();
            let in_line_match = line_matches.iter().any(|m| {
                m.value.contains(word.text.as_str()) || word.text.contains(m.value.as_str())
            });
            if word_direct || in_line_match {
                let pad = 4u32;
                let x = word.rect.x.saturating_sub(pad);
                let y = word.rect.y.saturating_sub(pad);
                let w = (word.rect.w + pad * 2).min(img_w.saturating_sub(x));
                let h = (word.rect.h + pad * 2).min(img_h.saturating_sub(y));
                if w > 0 && h > 0 {
                    boxes.push(Rect { x, y, w, h });
                }
            }
        }
    }
    boxes
}

fn is_skin_tone_ycbcr(px: [u8; 4]) -> bool {
    if px[3] < 128 {
        return false;
    }
    let r = f32::from(px[0]);
    let g = f32::from(px[1]);
    let b = f32::from(px[2]);
    let y = 0.299 * r + 0.587 * g + 0.114 * b;
    let cb = 128.0 - 0.168_736 * r - 0.331_264 * g + 0.5 * b;
    let cr = 128.0 + 0.5 * r - 0.418_688 * g - 0.081_312 * b;
    y > 60.0 && (77.0..=127.0).contains(&cb) && (133.0..=173.0).contains(&cr)
}

fn detect_skin_tone_regions(rgba: &RgbaImage) -> Vec<Rect> {
    let (img_w, img_h) = (rgba.width(), rgba.height());
    // Downsample step for very large images so BFS stays sub-millisecond.
    let step = ((img_w.max(img_h)) / 384).max(1);
    let gw = img_w.div_ceil(step);
    let gh = img_h.div_ceil(step);
    let total = (gw as usize) * (gh as usize);

    let mut mask = vec![false; total];
    for gy in 0..gh {
        let sy = (gy * step).min(img_h - 1);
        for gx in 0..gw {
            let sx = (gx * step).min(img_w - 1);
            if is_skin_tone_ycbcr(rgba.get_pixel(sx, sy).0) {
                mask[(gy as usize) * (gw as usize) + (gx as usize)] = true;
            }
        }
    }

    let mut visited = vec![false; total];
    let mut regions = Vec::new();
    let min_cells = (total / 400).max(25);

    for gy in 0..gh {
        for gx in 0..gw {
            let start_idx = (gy as usize) * (gw as usize) + (gx as usize);
            if !mask[start_idx] || visited[start_idx] {
                continue;
            }
            let mut q = VecDeque::new();
            visited[start_idx] = true;
            q.push_back((gx, gy));

            let mut min_x = gx;
            let mut max_x = gx;
            let mut min_y = gy;
            let mut max_y = gy;
            let mut count = 0usize;

            while let Some((cx, cy)) = q.pop_front() {
                count += 1;
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);

                let neighbors = [
                    (cx.wrapping_sub(1), cy, cx > 0),
                    (cx + 1, cy, cx + 1 < gw),
                    (cx, cy.wrapping_sub(1), cy > 0),
                    (cx, cy + 1, cy + 1 < gh),
                ];
                for (nx, ny, valid) in neighbors {
                    if !valid {
                        continue;
                    }
                    let nidx = (ny as usize) * (gw as usize) + (nx as usize);
                    if mask[nidx] && !visited[nidx] {
                        visited[nidx] = true;
                        q.push_back((nx, ny));
                    }
                }
            }

            if count < min_cells {
                continue;
            }
            let bw_cells = max_x - min_x + 1;
            let bh_cells = max_y - min_y + 1;
            let aspect = bw_cells as f32 / bh_cells as f32;
            let density = count as f32 / (bw_cells as f32 * bh_cells as f32);
            if !(0.45..=2.2).contains(&aspect) || density < 0.30 {
                continue;
            }

            let x = (min_x * step).min(img_w - 1);
            let y = (min_y * step).min(img_h - 1);
            let w = (bw_cells * step).min(img_w - x);
            let h = (bh_cells * step).min(img_h - y);
            if w >= 12 && h >= 12 {
                regions.push(Rect { x, y, w, h });
            }
        }
    }

    regions
}

/// Runs local offline OCR on an image or scanned PDF using `tesseract` (and `pdftoppm` for PDFs),
/// saving extracted text to a non-destructive `_ocr.txt` sibling and recording an undo entry.
pub fn ocr_document(input: &Path, undo: &UndoStore) -> Result<JobOutcome, WorkerError> {
    ocr_document_with_binary("tesseract", input, undo)
}

/// Runs local offline OCR using a custom `tesseract_bin` executable name/path.
pub fn ocr_document_with_binary(
    tesseract_bin: &str,
    input: &Path,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    if !input.is_file() {
        return Err(WorkerError::InvalidInput(format!(
            "OCR input file not found: {}",
            input.display()
        )));
    }

    let is_pdf = input
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.eq_ignore_ascii_case("pdf"))
        .unwrap_or(false);

    let extracted = if is_pdf {
        ocr_pdf_pages(tesseract_bin, input)?
    } else {
        run_tesseract_on_image(tesseract_bin, input)?
    };

    let out_path = unique_sibling_path(input, "_ocr", "txt");
    fs::write(&out_path, extracted.as_bytes())?;

    let undo_id = undo.record(&UndoEntry {
        action: "OCR document".to_owned(),
        created_outputs: vec![out_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!("OCR extracted {} chars", extracted.chars().count()),
        primary_output: Some(out_path),
        undo_id: Some(undo_id),
    })
}

fn run_tesseract_on_image(tesseract_bin: &str, image_path: &Path) -> Result<String, WorkerError> {
    let out = Command::new(tesseract_bin)
        .arg(image_path)
        .arg("stdout")
        .output()
        .map_err(|err| WorkerError::CommandFailed {
            cmd: tesseract_bin.to_owned(),
            status: None,
            stderr: format!(
                "Tesseract OCR binary `{tesseract_bin}` not found ({err}). Install tesseract-ocr to enable local offline OCR."
            ),
        })?;

    if !out.status.success() {
        return Err(WorkerError::CommandFailed {
            cmd: tesseract_bin.to_owned(),
            status: out.status.code(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        });
    }

    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn ocr_pdf_pages(tesseract_bin: &str, pdf_path: &Path) -> Result<String, WorkerError> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_dir = std::env::temp_dir().join(format!("runering-ocr-{}-{nonce}", std::process::id()));
    fs::create_dir_all(&tmp_dir)?;

    let prefix = tmp_dir.join("page");
    let render_res = Command::new("pdftoppm")
        .args(["-png", "-r", "200"])
        .arg(pdf_path)
        .arg(&prefix)
        .output();

    let out = match render_res {
        Ok(o) if o.status.success() => o,
        Ok(o) => {
            let _ = fs::remove_dir_all(&tmp_dir);
            return Err(WorkerError::CommandFailed {
                cmd: "pdftoppm".to_owned(),
                status: o.status.code(),
                stderr: String::from_utf8_lossy(&o.stderr).trim().to_owned(),
            });
        }
        Err(err) => {
            let _ = fs::remove_dir_all(&tmp_dir);
            return Err(WorkerError::CommandFailed {
                cmd: "pdftoppm".to_owned(),
                status: None,
                stderr: format!(
                    "pdftoppm not found ({err}). Install poppler-utils to render PDF pages for OCR."
                ),
            });
        }
    };
    let _ = out;

    let mut pages: Vec<PathBuf> = fs::read_dir(&tmp_dir)?
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .map(|s| s.eq_ignore_ascii_case("png"))
                .unwrap_or(false)
        })
        .collect();
    pages.sort();

    let mut texts = Vec::with_capacity(pages.len());
    for page in &pages {
        match run_tesseract_on_image(tesseract_bin, page) {
            Ok(t) => texts.push(t.trim().to_owned()),
            Err(err) => {
                let _ = fs::remove_dir_all(&tmp_dir);
                return Err(err);
            }
        }
    }

    let _ = fs::remove_dir_all(&tmp_dir);
    Ok(texts.join("\n\n"))
}
