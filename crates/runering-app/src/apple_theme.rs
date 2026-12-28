//! Centralized Apple macOS Dark Vibrancy & Liquid Glass design tokens.
//!
//! Neutral graphite surfaces (`#1C1C1E` / `#2C2C2E`), exact Apple dark-mode label opacities,
//! semantic system colors, concentric corner radii, and macOS HIG typography helpers.
//!
//! `rune::Color` stores linear-light RGB floats; all constants below are exact IEC 61966-2-1
//! linear conversions of the Apple macOS sRGB hex values so rendered pixels match Apple HIG.

use rune::{Color, El, TextStyle};
use runering_core::RingMaterial;

// ---------------------------------------------------------------------------
// Neutral Apple Graphite Surfaces (no blue-tinted slate)
// ---------------------------------------------------------------------------

/// Primary sheet surface: Apple macOS `systemGray6` dark (`#1C1C1E` @ `0.95`).
#[allow(dead_code)]
pub const SHEET_BG: Color = Color {
    r: 0.011_612_2,
    g: 0.011_612_2,
    b: 0.012_983_0,
    a: 0.95,
};

/// Material-aware translucent sheet surface (`#1C1C1E`) so floating panels scale with
/// `Clear` / `Frosted` / `Solid` over the live compositor-blurred desktop.
pub const fn sheet_bg(material: RingMaterial) -> Color {
    let a = match material {
        RingMaterial::Clear => 0.62,
        RingMaterial::Frosted => 0.75,
        RingMaterial::Solid => 0.95,
    };
    Color {
        r: OBSIDIAN_MID.r,
        g: OBSIDIAN_MID.g,
        b: OBSIDIAN_MID.b,
        a,
    }
}

/// Attaches native macOS `NSGlassEffectView` (`SystemMaterial::Glass`) to sheet card
/// containers when a translucent material (`Clear` or `Frosted`) is active.
pub fn with_sheet_material(card: El, material: RingMaterial) -> El {
    #[cfg(target_os = "macos")]
    {
        if material != RingMaterial::Solid {
            return card.system_material(rune::SystemMaterial::Glass);
        }
    }
    let _ = material;
    card
}

/// Neutral graphite obsidian tones for radial wheel gradients & center hubs.
/// `#121214`
pub const OBSIDIAN_DEEP: Color = Color {
    r: 0.006_048_8,
    g: 0.006_048_8,
    b: 0.006_995_4,
    a: 1.0,
};

/// `#1C1C1E`
pub const OBSIDIAN_MID: Color = Color {
    r: 0.011_612_2,
    g: 0.011_612_2,
    b: 0.012_983_0,
    a: 1.0,
};

/// `#2C2C2E`
pub const OBSIDIAN_ELEVATED: Color = Color {
    r: 0.025_186_9,
    g: 0.025_186_9,
    b: 0.027_320_9,
    a: 1.0,
};

/// Translucent white-over-graphite vibrancy layer for grouped cards (`rgba(255, 255, 255, 0.055)`).
pub const CARD_BG: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 0.055,
};

/// Resting control fill (`rgba(255, 255, 255, 0.075)`).
pub const CONTROL_BG: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 0.075,
};

/// Recessed macOS segmented control & input track (`rgba(0, 0, 0, 0.36)`).
pub const SEGMENT_TRACK_BG: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.36,
};

/// Elevated frosted active segment thumb (`rgba(255, 255, 255, 0.16)`).
pub const SEGMENT_THUMB_BG: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 0.16,
};

/// Crisp 1px outer sheet specular rim (`rgba(255, 255, 255, 0.22)`).
pub const SPECULAR_RIM: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 0.22,
};

/// Subtle 1px inner hairline divider (`rgba(255, 255, 255, 0.11)`).
pub const HAIRLINE: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 0.11,
};

// ---------------------------------------------------------------------------
// Apple macOS Dark Label Tokens
// ---------------------------------------------------------------------------

/// Primary label (`#F5F5F7` — softer, cleaner Apple off-white than harsh `#FFFFFF`).
pub const LABEL_PRIMARY: Color = Color {
    r: 0.913_098_7,
    g: 0.913_098_7,
    b: 0.930_110_9,
    a: 1.0,
};

/// Secondary label (`#EBEBF5` @ `0.60` — exact Apple `secondaryLabel`).
pub const LABEL_SECONDARY: Color = Color {
    r: 0.830_769_9,
    g: 0.830_769_9,
    b: 0.913_098_7,
    a: 0.60,
};

/// Tertiary label (`#EBEBF5` @ `0.40` — exact Apple `tertiaryLabel`).
pub const LABEL_TERTIARY: Color = Color {
    r: 0.830_769_9,
    g: 0.830_769_9,
    b: 0.913_098_7,
    a: 0.40,
};

// ---------------------------------------------------------------------------
// Apple System Semantic Colors (Dark Mode)
// ---------------------------------------------------------------------------

/// Apple dark `systemGreen` (`#30D158`).
pub const SYSTEM_GREEN: Color = Color {
    r: 0.029_556_8,
    g: 0.637_596_9,
    b: 0.097_587_3,
    a: 1.0,
};

/// Apple dark `systemRed` (`#FF453A`).
pub const SYSTEM_RED: Color = Color {
    r: 1.0,
    g: 0.059_511_2,
    b: 0.042_311_4,
    a: 1.0,
};

/// Apple dark `systemOrange` (`#FF9F0A`).
pub const SYSTEM_ORANGE: Color = Color {
    r: 1.0,
    g: 0.346_704_1,
    b: 0.003_035_3,
    a: 1.0,
};

/// Apple dark `systemBlue` (`#0A84FF`).
#[allow(dead_code)]
pub const SYSTEM_BLUE: Color = Color {
    r: 0.003_035_3,
    g: 0.230_74,
    b: 1.0,
    a: 1.0,
};

// ---------------------------------------------------------------------------
// Concentric Corner Radii (R_inner = R_outer - padding)
// ---------------------------------------------------------------------------

pub const RADIUS_SHEET: f32 = 26.0;
pub const RADIUS_CARD: f32 = 16.0;
pub const RADIUS_TRACK: f32 = 999.0;
pub const RADIUS_CONTROL: f32 = 999.0;
pub const RADIUS_SEGMENT_THUMB: f32 = 999.0;
pub const RADIUS_PILL: f32 = 999.0;

// ---------------------------------------------------------------------------
// Apple HIG Typography Helpers
// ---------------------------------------------------------------------------

pub const fn title() -> TextStyle {
    TextStyle::new(17.0, 600.0)
}

pub const fn subtitle() -> TextStyle {
    TextStyle::new(12.0, 400.0)
}

pub const fn section_label() -> TextStyle {
    TextStyle::new(11.0, 600.0)
}

pub const fn body() -> TextStyle {
    TextStyle::new(13.0, 500.0)
}

pub const fn body_semibold() -> TextStyle {
    TextStyle::new(13.0, 600.0)
}

pub const fn caption() -> TextStyle {
    TextStyle::new(11.0, 500.0)
}

pub const fn badge() -> TextStyle {
    TextStyle::new(10.5, 600.0)
}

/// Returns high-contrast label color (`#141416` or `#F5F5F7`) for solid accent buttons.
pub fn on_accent_label(accent: Color) -> Color {
    let luminance = 0.2126 * accent.r + 0.7152 * accent.g + 0.0722 * accent.b;
    if luminance > 0.42 {
        Color::srgb(0x141416)
    } else {
        LABEL_PRIMARY
    }
}

/// Blends an elevated frosted segment thumb with a subtle accent tint.
pub fn active_segment_fill(accent: Color) -> Color {
    Color {
        r: (SEGMENT_THUMB_BG.r * 0.78 + accent.r * 0.22).clamp(0.0, 1.0),
        g: (SEGMENT_THUMB_BG.g * 0.78 + accent.g * 0.22).clamp(0.0, 1.0),
        b: (SEGMENT_THUMB_BG.b * 0.78 + accent.b * 0.22).clamp(0.0, 1.0),
        a: 0.20,
    }
}
