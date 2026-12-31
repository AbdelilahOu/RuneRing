use rune::shape::Path;
use rune::{el, row, Color, El};

use crate::ui::theme::SEGMENT_TRACK_BG;

pub fn format_download_progress(downloaded: u64, total: Option<u64>) -> (String, f32) {
    match total {
        Some(t) if t > 0 => {
            let frac = (downloaded as f64 / t as f64).clamp(0.0, 1.0) as f32;
            let pct = (frac * 100.0).round() as u32;
            (
                format!(
                    "{pct}% · {} / {}",
                    format_byte_size(downloaded),
                    format_byte_size(t)
                ),
                frac,
            )
        }
        _ if downloaded > 0 => (
            format!("{} downloaded…", format_byte_size(downloaded)),
            0.35,
        ),
        _ => ("Connecting…".to_owned(), 0.08),
    }
}

pub fn render_progress_bar(key: &str, fraction: f32, accent: Color) -> El {
    let pct = (fraction.clamp(0.02, 1.0) * 100.0).round() as u32;
    let fill_grow = (pct as f32).max(1.0);
    let rem_grow = (100.0 - fill_grow).max(0.0);
    let mut track = row()
        .key(key.to_owned())
        .w_full()
        .h(5.0)
        .radius(3.0)
        .fill(SEGMENT_TRACK_BG)
        .child(el().h_full().grow(fill_grow).radius(3.0).fill(accent));
    if rem_grow > 0.0 {
        track = track.child(el().h_full().grow(rem_grow));
    }
    track
}

pub fn format_byte_size(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{} KB", (bytes + 512) / 1024)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_estimate_readout(
    original: Option<u64>,
    estimated: Option<u64>,
    estimating: bool,
) -> String {
    if estimating {
        return "Estimating compressed size…".to_owned();
    }
    match (original, estimated) {
        (Some(orig), Some(est)) if orig > 0 => {
            let pct = ((est as f64 - orig as f64) / orig as f64 * 100.0).round() as i64;
            let sign = if pct > 0 { "+" } else { "" };
            format!("Est. ~{} ({}{}%)", format_byte_size(est), sign, pct)
        }
        (_, Some(est)) => format!("Est. ~{}", format_byte_size(est)),
        _ => "Select an image to estimate".to_owned(),
    }
}

pub fn truncate_preview(raw: &str, max_chars: usize) -> String {
    let single_line: String = raw
        .chars()
        .map(|c| match c {
            '\n' | '\r' | '\t' => ' ',
            other => other,
        })
        .collect();
    let trimmed = single_line.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_owned()
    } else {
        let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

pub fn push_arc(pts: &mut Vec<[f32; 2]>, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, segs: usize) {
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let a = a0 + (a1 - a0) * t;
        let (s, c) = a.sin_cos();
        pts.push([cx + r * c, cy + r * s]);
    }
}

pub fn push_closed_poly(mut path: Path, pts: &[[f32; 2]]) -> Path {
    if let Some((&first, rest)) = pts.split_first() {
        path = path.move_to(first);
        for &p in rest {
            path = path.line_to(p);
        }
        path = path.close();
    }
    path
}
