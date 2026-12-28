use std::f32::consts::TAU;

use runering_core::{HitResult, RadialGeometry};

#[test]
fn center_hub_and_exact_inner_boundary() {
    let geom = RadialGeometry::default();
    assert_eq!(geom.hit_test(0.0, 0.0, 6), HitResult::CenterHub);
    assert_eq!(
        geom.hit_test(0.0, -(geom.inner_radius - 0.01), 6),
        HitResult::CenterHub
    );
    // Exact R_inner is on the slice ring, not the hub.
    assert_eq!(
        geom.hit_test(0.0, -geom.inner_radius, 6),
        HitResult::Slice(0)
    );
}

#[test]
fn outer_boundary_and_hover_margin() {
    let geom = RadialGeometry::default();
    // Exact R_outer is inside the ring.
    assert_eq!(
        geom.hit_test(0.0, -geom.outer_radius, 6),
        HitResult::Slice(0)
    );
    // Exact R_outer + hover_margin is still inside the hover margin.
    let max_r = geom.outer_radius + geom.hover_margin;
    assert_eq!(geom.hit_test(0.0, -max_r, 6), HitResult::Slice(0));
    // Beyond R_outer + hover_margin is outside.
    assert_eq!(geom.hit_test(0.0, -(max_r + 0.01), 6), HitResult::Outside);
}

#[test]
fn zero_slices_never_panics() {
    let geom = RadialGeometry::default();
    assert_eq!(geom.hit_test(0.0, 0.0, 0), HitResult::CenterHub);
    assert_eq!(geom.hit_test(0.0, -100.0, 0), HitResult::Outside);
    assert_eq!(geom.hit_test(200.0, 0.0, 0), HitResult::Outside);
}

#[test]
fn clockwise_cardinal_slices_from_twelve_oclock() {
    let geom = RadialGeometry::default();
    let r = 100.0;
    // 4 slices: [0..90°)=0, [90°..180°)=1, [180°..270°)=2, [270°..360°)=3
    // 12 o'clock (0°) -> 0
    assert_eq!(geom.hit_test(0.0, -r, 4), HitResult::Slice(0));
    // 1:30 (45°) -> 0
    assert_eq!(
        geom.hit_test(
            r * std::f32::consts::FRAC_1_SQRT_2,
            -r * std::f32::consts::FRAC_1_SQRT_2,
            4
        ),
        HitResult::Slice(0)
    );
    // 3 o'clock (90°) -> 1
    assert_eq!(geom.hit_test(r, 0.0, 4), HitResult::Slice(1));
    // 6 o'clock (180°) -> 2
    assert_eq!(geom.hit_test(0.0, r, 4), HitResult::Slice(2));
    // 9 o'clock (270°) -> 3
    assert_eq!(geom.hit_test(-r, 0.0, 4), HitResult::Slice(3));
}

#[test]
fn boundary_angles_zero_360_and_tiny_negative_wrap_cleanly() {
    let geom = RadialGeometry::default();
    let r = 100.0;
    // Just counter-clockwise of 12 o'clock (359.999°) must be the last slice, never out of bounds.
    assert_eq!(geom.hit_test(-1e-4, -r, 6), HitResult::Slice(5));
    // Extremely tiny negative dx where rem_euclid(TAU) can round to TAU in f32:
    let res = geom.hit_test(-1e-12, -r, 6);
    assert!(
        matches!(res, HitResult::Slice(idx) if idx < 6),
        "got {res:?}"
    );

    // Sweep 360 angles around the circle for various slice counts.
    for slice_count in [1usize, 3, 5, 6, 8, 9] {
        for deg in 0..360 {
            let rad = (deg as f32).to_radians();
            // 0° at 12 o'clock, clockwise: dx = r * sin(rad), dy = -r * cos(rad)
            let dx = r * rad.sin();
            let dy = -r * rad.cos();
            match geom.hit_test(dx, dy, slice_count) {
                HitResult::Slice(idx) => {
                    assert!(idx < slice_count, "idx {idx} >= {slice_count} at {deg}°")
                }
                other => panic!("expected Slice at {deg}° (r={r}), got {other:?}"),
            }
        }
    }

    // Exact TAU wrap
    let dx = r * TAU.sin();
    let dy = -r * TAU.cos();
    assert!(matches!(geom.hit_test(dx, dy, 8), HitResult::Slice(idx) if idx < 8));
}

#[test]
fn non_finite_coordinates_return_outside() {
    let geom = RadialGeometry::default();
    assert_eq!(geom.hit_test(f32::NAN, 0.0, 6), HitResult::Outside);
    assert_eq!(geom.hit_test(0.0, f32::INFINITY, 6), HitResult::Outside);
    assert_eq!(geom.hit_test(f32::NEG_INFINITY, 0.0, 6), HitResult::Outside);
}
