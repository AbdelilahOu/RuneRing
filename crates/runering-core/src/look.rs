use std::fmt;

use serde::{Deserialize, Serialize};

use crate::RadialGeometry;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RingStyle {
    #[default]
    Ring,
    Solar,
    Glass,
    Liquid,
    Mono,
}

impl RingStyle {
    pub const ALL: [Self; 5] = [
        Self::Ring,
        Self::Solar,
        Self::Glass,
        Self::Liquid,
        Self::Mono,
    ];

    pub const fn next(self) -> Self {
        match self {
            Self::Ring => Self::Solar,
            Self::Solar => Self::Glass,
            Self::Glass => Self::Liquid,
            Self::Liquid => Self::Mono,
            Self::Mono => Self::Ring,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Ring => "Ring",
            Self::Solar => "Solar",
            Self::Glass => "Glass",
            Self::Liquid => "Liquid",
            Self::Mono => "Mono",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RingMaterial {
    Clear,
    #[default]
    Frosted,
    Solid,
}

impl RingMaterial {
    pub const ALL: [Self; 3] = [Self::Clear, Self::Frosted, Self::Solid];

    pub const fn next(self) -> Self {
        match self {
            Self::Clear => Self::Frosted,
            Self::Frosted => Self::Solid,
            Self::Solid => Self::Clear,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Frosted => "Frosted",
            Self::Solid => "Solid",
        }
    }

    pub const fn tokens(self) -> MaterialTokens {
        MaterialTokens::for_material(self)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AccentColor {
    #[default]
    White,
    Champagne,
    Amber,
    Ice,
    Custom([u8; 4]),
}

impl AccentColor {
    pub const PRESETS: [Self; 4] = [Self::White, Self::Champagne, Self::Amber, Self::Ice];

    pub const fn next(self) -> Self {
        match self {
            Self::Amber => Self::Ice,
            Self::Ice => Self::Champagne,
            Self::Champagne => Self::White,
            Self::White | Self::Custom(_) => Self::Amber,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::White => "White",
            Self::Champagne => "Champagne",
            Self::Amber => "Amber",
            Self::Ice => "Ice",
            Self::Custom(_) => "Custom",
        }
    }

    pub const fn to_rgba_u8(self) -> [u8; 4] {
        match self {
            Self::White => [0xF5, 0xF5, 0xF7, 0xFF],
            Self::Champagne => [0xE5, 0xC9, 0x9B, 0xFF],
            Self::Amber => [0xFF, 0x9F, 0x0A, 0xFF],
            Self::Ice => [0x0A, 0x84, 0xFF, 0xFF],
            Self::Custom(rgba) => rgba,
        }
    }

    pub fn to_rgba_f32(self) -> [f32; 4] {
        let [r, g, b, a] = self.to_rgba_u8();
        [
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
            f32::from(a) / 255.0,
        ]
    }
}

/// Errors produced when parsing look configuration values such as hex colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookError {
    MissingHash,
    InvalidLength(usize),
    InvalidHexDigit,
}

impl fmt::Display for LookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingHash => write!(f, "hex color must start with '#'"),
            Self::InvalidLength(len) => {
                write!(
                    f,
                    "hex color must be 6 or 8 hex digits after '#', got {len}"
                )
            }
            Self::InvalidHexDigit => write!(f, "hex color contains a non-hexadecimal character"),
        }
    }
}

impl std::error::Error for LookError {}

/// Parses `#RRGGBB` or `#RRGGBBAA` into `[r, g, b, a]`.
pub fn parse_hex_rgba(hex: &str) -> Result<[u8; 4], LookError> {
    let trimmed = hex.trim();
    let Some(digits) = trimmed.strip_prefix('#') else {
        return Err(LookError::MissingHash);
    };

    if digits.len() != 6 && digits.len() != 8 {
        return Err(LookError::InvalidLength(digits.len()));
    }

    let parse_byte = |range: std::ops::Range<usize>| -> Result<u8, LookError> {
        u8::from_str_radix(&digits[range], 16).map_err(|_| LookError::InvalidHexDigit)
    };

    let r = parse_byte(0..2)?;
    let g = parse_byte(2..4)?;
    let b = parse_byte(4..6)?;
    let a = if digits.len() == 8 {
        parse_byte(6..8)?
    } else {
        0xFF
    };

    Ok([r, g, b, a])
}

/// Rendering tokens derived from [`RingMaterial`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialTokens {
    pub backdrop_alpha: f32,
    pub surface_alpha: f32,
    pub rim_alpha: f32,
    pub blur_radius: f32,
}

impl MaterialTokens {
    pub const fn for_material(material: RingMaterial) -> Self {
        match material {
            RingMaterial::Clear => Self {
                backdrop_alpha: 0.14,
                surface_alpha: 0.26,
                rim_alpha: 0.44,
                blur_radius: 10.0,
            },
            RingMaterial::Frosted => Self {
                backdrop_alpha: 0.42,
                surface_alpha: 0.74,
                rim_alpha: 0.28,
                blur_radius: 28.0,
            },
            RingMaterial::Solid => Self {
                backdrop_alpha: 0.92,
                surface_alpha: 0.95,
                rim_alpha: 0.16,
                blur_radius: 0.0,
            },
        }
    }
}

fn default_radius() -> f32 {
    148.0
}

fn default_follow_cursor() -> bool {
    true
}

/// Visual configuration for the RuneRing radial wheel.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LookConfig {
    pub style: RingStyle,
    pub material: RingMaterial,
    pub accent: AccentColor,
    #[serde(default = "default_radius")]
    pub radius: f32,
    #[serde(default = "default_follow_cursor")]
    pub follow_cursor: bool,
}

impl Default for LookConfig {
    fn default() -> Self {
        Self {
            style: RingStyle::default(),
            material: RingMaterial::default(),
            accent: AccentColor::default(),
            radius: default_radius(),
            follow_cursor: default_follow_cursor(),
        }
    }
}

impl LookConfig {
    pub fn material_tokens(&self) -> MaterialTokens {
        MaterialTokens::for_material(self.material)
    }

    pub fn geometry(&self) -> RadialGeometry {
        let outer = if self.radius.is_finite() {
            self.radius.clamp(96.0, 220.0)
        } else {
            148.0
        };
        let inner = (outer * (54.0 / 148.0)).clamp(36.0, outer * 0.5);
        RadialGeometry {
            inner_radius: inner,
            outer_radius: outer,
            hover_margin: 16.0,
        }
    }
}
