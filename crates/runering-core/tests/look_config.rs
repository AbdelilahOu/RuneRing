use runering_core::{
    AccentColor, LookConfig, LookError, MaterialTokens, RingMaterial, RingStyle, parse_hex_rgba,
};

#[test]
fn parse_hex_rgba_supports_rgb_and_rgba() {
    assert_eq!(parse_hex_rgba("#F8FAFC"), Ok([0xF8, 0xFA, 0xFC, 0xFF]));
    assert_eq!(parse_hex_rgba("#38bdf880"), Ok([0x38, 0xBD, 0xF8, 0x80]));
    assert_eq!(parse_hex_rgba("#00000000"), Ok([0x00, 0x00, 0x00, 0x00]));
}

#[test]
fn parse_hex_rgba_rejects_invalid_inputs() {
    assert!(matches!(parse_hex_rgba("F8FAFC"), Err(LookError::MissingHash)));
    assert!(matches!(parse_hex_rgba("#FFF"), Err(LookError::InvalidLength(3))));
    assert!(matches!(parse_hex_rgba("#GGGGGG"), Err(LookError::InvalidHexDigit)));
}

#[test]
fn material_tokens_differ_across_clear_frosted_solid() {
    let clear = MaterialTokens::for_material(RingMaterial::Clear);
    let frosted = MaterialTokens::for_material(RingMaterial::Frosted);
    let solid = MaterialTokens::for_material(RingMaterial::Solid);

    assert!(clear.surface_alpha < frosted.surface_alpha);
    assert!(frosted.surface_alpha < solid.surface_alpha);
    assert!(frosted.blur_radius > clear.blur_radius);
    assert_eq!(solid.blur_radius, 0.0);
    assert!(clear.rim_alpha > solid.rim_alpha);
}

#[test]
fn look_config_toml_roundtrip_and_defaults() {
    let def = LookConfig::default();
    assert_eq!(def.style, RingStyle::Ring);
    assert_eq!(def.material, RingMaterial::Frosted);
    assert_eq!(def.accent, AccentColor::White);
    assert!((def.radius - 148.0).abs() < f32::EPSILON);
    assert!(def.follow_cursor);

    let custom = LookConfig {
        style: RingStyle::Liquid,
        material: RingMaterial::Clear,
        accent: AccentColor::Custom([0x12, 0x34, 0x56, 0xCC]),
        radius: 164.0,
        follow_cursor: false,
    };
    let serialized = toml::to_string(&custom).expect("serialize LookConfig");
    let decoded: LookConfig = toml::from_str(&serialized).expect("deserialize LookConfig");
    assert_eq!(decoded, custom);
}
