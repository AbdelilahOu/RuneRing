use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use radial_overlay::geometry::{
    CANVAS_SIZE, DEFAULT_INNER_RADIUS, DEFAULT_OUTER_RADIUS, HitResult, RadialGeometry,
};

#[test]
fn defaults_match_design_spec() {
    let geo = RadialGeometry::default();
    assert_eq!(geo.center, [CANVAS_SIZE * 0.5, CANVAS_SIZE * 0.5]);
    assert_eq!(geo.inner_radius, DEFAULT_INNER_RADIUS);
    assert_eq!(geo.outer_radius, DEFAULT_OUTER_RADIUS);
}

#[test]
fn center_hub_and_exact_inner_boundary() {
    let geo = RadialGeometry::default();
    assert_eq!(geo.hit_test(0.0, 0.0, 8), HitResult::CenterHub);
    assert_eq!(geo.hit_test(0.0, -53.9, 8), HitResult::CenterHub);
    // Exact R_inner belongs to the ring (first slice at 12 o'clock)
    assert_eq!(geo.hit_test(0.0, -54.0, 8), HitResult::Slice(0));
}

#[test]
fn outer_boundary_and_hover_margin() {
    let geo = RadialGeometry::default();
    // On R_outer and within hover_margin still hits
    assert_eq!(geo.hit_test(0.0, -148.0, 8), HitResult::Slice(0));
    assert_eq!(
        geo.hit_test(0.0, -(148.0 + geo.hover_margin), 8),
        HitResult::Slice(0)
    );
    // Past R_outer + hover_margin is Outside
    assert_eq!(
        geo.hit_test(0.0, -(148.0 + geo.hover_margin + 0.1), 8),
        HitResult::Outside
    );
}

#[test]
fn clockwise_cardinal_directions_for_8_slices() {
    let geo = RadialGeometry::default();
    let r = 100.0;
    // 12 o'clock (0 deg) -> slice 0
    assert_eq!(geo.hit_test(0.0, -r, 8), HitResult::Slice(0));
    // Just clockwise of 12 o'clock -> slice 0
    assert_eq!(geo.hit_test(1.0, -r, 8), HitResult::Slice(0));
    // 3 o'clock (90 deg) -> slice 2
    assert_eq!(geo.hit_test(r, 0.0, 8), HitResult::Slice(2));
    // 6 o'clock (180 deg) -> slice 4
    assert_eq!(geo.hit_test(0.0, r, 8), HitResult::Slice(4));
    // 9 o'clock (270 deg) -> slice 6
    assert_eq!(geo.hit_test(-r, 0.0, 8), HitResult::Slice(6));
    // Just counter-clockwise of 12 o'clock (~359.4 deg) -> slice 7
    assert_eq!(geo.hit_test(-1.0, -r, 8), HitResult::Slice(7));
}

#[test]
fn handles_zero_slices_and_non_finite_coords_safely() {
    let geo = RadialGeometry::default();
    assert_eq!(geo.hit_test(0.0, -100.0, 0), HitResult::Outside);
    assert_eq!(geo.hit_test(0.0, 0.0, 0), HitResult::CenterHub);
    assert_eq!(geo.hit_test(f32::NAN, -100.0, 8), HitResult::Outside);
    assert_eq!(geo.hit_test(f32::INFINITY, 0.0, 8), HitResult::Outside);
    assert_eq!(geo.hit_test(0.0, f32::NEG_INFINITY, 8), HitResult::Outside);
}

#[test]
fn hit_test_never_out_of_bounds_across_full_circle() {
    let geo = RadialGeometry::default();
    for n in 1..=12 {
        for step in 0..720 {
            let angle = (step as f32 / 720.0) * TAU - PI;
            let dx = 100.0 * angle.cos();
            let dy = 100.0 * angle.sin();
            match geo.hit_test(dx, dy, n) {
                HitResult::Slice(idx) => assert!(idx < n, "idx={idx} out of bounds for n={n}"),
                other => panic!("expected Slice at r=100, got {other:?}"),
            }
        }
    }
}

#[test]
fn hit_test_point_uses_canvas_center() {
    let geo = RadialGeometry::default();
    assert_eq!(geo.hit_test_point(180.0, 180.0, 8), HitResult::CenterHub);
    assert_eq!(geo.hit_test_point(180.0, 80.0, 8), HitResult::Slice(0));
    assert_eq!(geo.hit_test_point(280.0, 180.0, 8), HitResult::Slice(2));
}

#[test]
fn sector_angles_and_anchors_match_screen_coordinates() {
    let geo = RadialGeometry::default();
    assert_eq!(RadialGeometry::sector_angles(0, 0), None);
    assert_eq!(RadialGeometry::sector_angles(8, 8), None);

    let (start0, end0) = RadialGeometry::sector_angles(0, 8).unwrap();
    assert!((start0 - (-FRAC_PI_2)).abs() < 1e-5);
    assert!((end0 - (-FRAC_PI_4)).abs() < 1e-5);

    let mid0 = RadialGeometry::sector_mid_angle(0, 8).unwrap();
    assert!((mid0 - (-FRAC_PI_2 + FRAC_PI_4 * 0.5)).abs() < 1e-5);

    // For 4 slices, slice 0 spans [-pi/2, 0] -> mid = -pi/4 (upper-right quadrant: x > cx, y < cy)
    let anchor = geo.sector_anchor(0, 4, 0.5).unwrap();
    let expected_r = (geo.inner_radius + geo.outer_radius) * 0.5;
    assert!((anchor[0] - (180.0 + expected_r * (-FRAC_PI_4).cos())).abs() < 1e-3);
    assert!((anchor[1] - (180.0 + expected_r * (-FRAC_PI_4).sin())).abs() < 1e-3);
}
