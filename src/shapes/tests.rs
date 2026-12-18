//! Unit tests for NTDS symbol shape generation.
//!
//! Covers all public API functions: `describe_symbol`, `describe_bda_decoration`,
//! `describe_heading_vector`, `describe_group_symbol`, `base_shape_center_y`, and
//! `perceived_center_y`.

use std::f32::consts::{FRAC_PI_2, PI};

use super::{
    BdaDecoration, CROSS_INSET, GROUP_OUTER_RADIUS_RATIO, GroupNtdsShapeClass,
    HEADING_VECTOR_LENGTH_RATIO, INSTALLATION_MARK_OFFSET_RATIO, NtdsShapeClass, ShapeAffiliation,
    ShapeCmd, base_shape_center_y, describe_bda_decoration, describe_group_symbol,
    describe_heading_vector, describe_installation_mark, describe_smiley_overlay, describe_symbol,
    perceived_center_y,
};

#[test]
fn all_combinations_produce_shapes() {
    for class in NtdsShapeClass::ALL {
        for aff in ShapeAffiliation::ALL {
            let cmds = describe_symbol(class, aff, 0.0, 0.0, 100.0);
            assert!(!cmds.is_empty(), "no shapes for {class:?} / {aff:?}");
        }
    }
}

#[test]
fn friendly_surface_has_circle_and_dot() {
    let cmds = describe_symbol(NtdsShapeClass::Surface, ShapeAffiliation::Friend, 0.0, 0.0, 100.0);
    assert!(cmds.iter().any(|c| matches!(c, ShapeCmd::Circle { .. })), "expected a Circle command");
    assert!(
        cmds.iter().any(|c| matches!(c, ShapeCmd::FilledCircle { .. })),
        "expected a FilledCircle (dot) command"
    );
}

#[test]
fn enemy_air_has_half_diamond() {
    let cmds = describe_symbol(NtdsShapeClass::Air, ShapeAffiliation::Enemy, 0.0, 0.0, 100.0);
    // Half-diamond is a 3-point LineStrip
    let has_half_diamond =
        cmds.iter().any(|c| matches!(c, ShapeCmd::LineStrip(pts) if pts.len() == 3));
    assert!(has_half_diamond, "expected a 3-point LineStrip (half-diamond)");
}

#[test]
fn friendly_air_has_arc() {
    let cmds = describe_symbol(NtdsShapeClass::Air, ShapeAffiliation::Friend, 0.0, 0.0, 100.0);
    let has_arc = cmds.iter().any(|c| {
        matches!(c, ShapeCmd::Arc { direction_angle, arc_angle, .. }
            if (*direction_angle - (-FRAC_PI_2)).abs() < f32::EPSILON
            && (*arc_angle - PI).abs() < f32::EPSILON)
    });
    assert!(has_arc, "expected an upper semicircle Arc");
}

#[test]
fn missile_has_no_dot_but_has_lines() {
    let cmds = describe_symbol(NtdsShapeClass::Missile, ShapeAffiliation::Friend, 0.0, 0.0, 100.0);
    assert!(
        !cmds.iter().any(|c| matches!(c, ShapeCmd::FilledCircle { .. })),
        "missiles should not have a center dot"
    );
    // Letter M is a 5-point LineStrip
    let has_letter_m = cmds.iter().any(|c| matches!(c, ShapeCmd::LineStrip(pts) if pts.len() == 5));
    assert!(has_letter_m, "expected a 5-point LineStrip (letter M)");
}

#[test]
fn command_ship_has_carrier_lines() {
    for aff in ShapeAffiliation::ALL {
        let cmds = describe_symbol(NtdsShapeClass::CommandShip, aff, 0.0, 0.0, 100.0);
        let line_count = cmds.iter().filter(|c| matches!(c, ShapeCmd::Line { .. })).count();
        assert!(
            line_count >= 2,
            "expected at least 2 Line commands (carrier lines) for CommandShip/{aff:?}, got \
             {line_count}"
        );
    }
}

/// Each helicopter ear is a single connected polyline (perimeter → corner →
/// rotor tip), so the bend at the corner strokes as one mitered join instead of
/// two abutting segments that leave a crack. The rotor tip overshoots the
/// bounding box (|x| > r), which uniquely identifies the two ear strips among
/// the base-shape outlines. For every affiliation except Unknown (whose square
/// already reaches the corner) the corner is the strip's interior vertex; the
/// ear's diagonal back to the outline must be non-degenerate.
#[test]
fn helicopter_ears_are_connected_polylines() {
    let r = 100.0;
    for aff in ShapeAffiliation::ALL {
        let cmds = describe_symbol(NtdsShapeClass::Helicopter, aff, 0.0, 0.0, r);
        let ears: Vec<Vec<[f32; 2]>> = cmds
            .iter()
            .filter_map(|c| match c {
                ShapeCmd::LineStrip(pts) if pts.iter().any(|p| p[0].abs() > r + 0.5) => {
                    Some(pts.clone())
                }
                _ => None,
            })
            .collect();
        assert_eq!(ears.len(), 2, "expected two ear polylines for Helicopter/{aff:?}");
        for pts in ears {
            // No zero-length segment anywhere in the strip.
            for w in pts.windows(2) {
                let d = ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt();
                assert!(d > 0.5, "degenerate segment in ear polyline for Helicopter/{aff:?}");
            }
            if aff == ShapeAffiliation::Unknown {
                // Square reaches the corner: rotor only, no knee.
                assert_eq!(
                    pts.len(),
                    2,
                    "Unknown ear should be a 2-point rotor, got {}",
                    pts.len()
                );
            } else {
                // perimeter → corner → rotor tip: the corner is the interior vertex.
                assert_eq!(pts.len(), 3, "ear should be a 3-point polyline for {aff:?}");
                let corner = pts[1];
                assert!(
                    (corner[1] - r).abs() < 0.5 && (corner[0].abs() - r).abs() < 0.5,
                    "ear's interior vertex should be the bounding-box corner for {aff:?}, got \
                     {corner:?}"
                );
            }
        }
    }
}

/// The torpedo 'T' should be vertically centered on cy and the same height as
/// the missile 'M' — not hanging entirely below the centerline. (Friend bases
/// are an Arc, so the T's only `Line`s are its bar + stem, and the M is the
/// 5-point LineStrip.)
#[test]
fn torpedo_t_is_centered_like_missile_m() {
    let r = 100.0;

    let m = describe_symbol(NtdsShapeClass::Missile, ShapeAffiliation::Friend, 0.0, 0.0, r);
    let m_pts = m
        .iter()
        .find_map(|c| match c {
            ShapeCmd::LineStrip(pts) if pts.len() == 5 => Some(pts.clone()),
            _ => None,
        })
        .expect("expected a 5-point LineStrip (letter M)");
    let m_min = m_pts.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
    let m_max = m_pts.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);

    let t = describe_symbol(NtdsShapeClass::Torpedo, ShapeAffiliation::Friend, 0.0, 0.0, r);
    let t_ys: Vec<f32> = t
        .iter()
        .flat_map(|c| match c {
            ShapeCmd::Line { y1, y2, .. } => vec![*y1, *y2],
            _ => vec![],
        })
        .collect();
    let t_min = t_ys.iter().copied().fold(f32::INFINITY, f32::min);
    let t_max = t_ys.iter().copied().fold(f32::NEG_INFINITY, f32::max);

    // Both letters straddle cy = 0 (mid-extent ≈ 0).
    assert!((m_min + m_max).abs() < 1.0, "M not centered on cy: [{m_min}, {m_max}]");
    assert!((t_min + t_max).abs() < 1.0, "T not centered on cy: [{t_min}, {t_max}]");
    // And span comparable heights.
    assert!(
        ((t_max - t_min) - (m_max - m_min)).abs() < 1.0,
        "T height ({}) should match M height ({})",
        t_max - t_min,
        m_max - m_min
    );
}

#[test]
fn probably_destroyed_produces_two_lines() {
    let cmds = describe_bda_decoration(BdaDecoration::ProbablyDestroyed, 0.0, 0.0, 100.0);
    let line_count = cmds.iter().filter(|c| matches!(c, ShapeCmd::Line { .. })).count();
    assert_eq!(line_count, 2, "ProbablyDestroyed should produce exactly 2 lines (X)");
}

#[test]
fn uncertain_produces_one_line() {
    let cmds = describe_bda_decoration(BdaDecoration::Uncertain, 0.0, 0.0, 100.0);
    let line_count = cmds.iter().filter(|c| matches!(c, ShapeCmd::Line { .. })).count();
    assert_eq!(line_count, 1, "Uncertain should produce exactly 1 line (slash)");
}

#[test]
fn half_square_centers_are_symmetric() {
    let cy = 0.0;
    let r = 100.0;
    let upper = base_shape_center_y(NtdsShapeClass::Air, ShapeAffiliation::Unknown, cy, r);
    let lower = base_shape_center_y(NtdsShapeClass::Subsurface, ShapeAffiliation::Unknown, cy, r);
    // Both should be equidistant from cy, on opposite sides
    assert!(
        (upper + lower).abs() < f32::EPSILON,
        "half-square centers not symmetric: {upper} vs {lower}"
    );
    // And offset from cy by half_extent / 2
    let expected_offset = r / 2.0;
    assert!((upper - expected_offset).abs() < f32::EPSILON);
}

#[test]
fn base_shape_center_y_all_combinations() {
    for class in NtdsShapeClass::ALL {
        for aff in ShapeAffiliation::ALL {
            // Should not panic for any combination
            let _ = base_shape_center_y(class, aff, 512.0, 400.0);
        }
    }
}

#[test]
fn full_shape_centers_at_cy() {
    let cy = 512.0;
    let r = 400.0;
    for class in [NtdsShapeClass::Surface, NtdsShapeClass::Land, NtdsShapeClass::CommandShip] {
        for aff in ShapeAffiliation::ALL {
            let center = base_shape_center_y(class, aff, cy, r);
            assert!(
                (center - cy).abs() < f32::EPSILON,
                "full shape center {center} != cy {cy} for {class:?}/{aff:?}"
            );
        }
    }
}

#[test]
fn unknown_air_and_sub_share_center_offset() {
    let cy = 512.0;
    let r = 400.0;
    let air = base_shape_center_y(NtdsShapeClass::Air, ShapeAffiliation::Unknown, cy, r);
    let sub = base_shape_center_y(NtdsShapeClass::Subsurface, ShapeAffiliation::Unknown, cy, r);
    let surface = base_shape_center_y(NtdsShapeClass::Surface, ShapeAffiliation::Unknown, cy, r);
    // Air and sub centers equidistant from surface center.
    // Use a relative tolerance — f32 cancellation at magnitude 512 loses ~1 ULP.
    let air_offset = air - surface;
    let sub_offset = surface - sub;
    let tol = r * f32::EPSILON * 4.0;
    assert!(
        (air_offset - sub_offset).abs() < tol,
        "air offset {air_offset} != sub offset {sub_offset} (tol {tol})"
    );
}

#[test]
fn friendly_semicircle_center_offset() {
    let cy = 0.0;
    let r = 100.0;
    let upper = base_shape_center_y(NtdsShapeClass::Air, ShapeAffiliation::Friend, cy, r);
    assert!((upper - r / 2.0).abs() < f32::EPSILON);
}

#[test]
fn heading_vector_returns_single_line() {
    let cmds = describe_heading_vector(0.0, 0.0, 100.0, 0.0);
    assert_eq!(cmds.len(), 1, "expected exactly 1 ShapeCmd");
    assert!(matches!(cmds[0], ShapeCmd::Line { .. }), "expected a Line command");
}

#[test]
fn heading_vector_endpoint_distance() {
    let cx = 50.0;
    let cy = 50.0;
    let r = 100.0;
    for angle in [0.0_f32, FRAC_PI_2, PI, -FRAC_PI_2, PI / 4.0] {
        let cmds = describe_heading_vector(cx, cy, r, angle);
        let ShapeCmd::Line { x1, y1, x2, y2 } = cmds[0] else {
            panic!("expected Line");
        };
        assert!(
            (x1 - cx).abs() < f32::EPSILON && (y1 - cy).abs() < f32::EPSILON,
            "line start should be at center ({cx}, {cy}), got ({x1}, {y1})"
        );
        let dx = x2 - cx;
        let dy = y2 - cy;
        let dist = (dx * dx + dy * dy).sqrt();
        let expected = HEADING_VECTOR_LENGTH_RATIO * r;
        assert!(
            (dist - expected).abs() < 0.01,
            "endpoint distance {dist} != expected {expected} for angle {angle}"
        );
    }
}

#[test]
fn heading_vector_angle_zero_points_right() {
    let cmds = describe_heading_vector(0.0, 0.0, 100.0, 0.0);
    let ShapeCmd::Line { x2, y2, .. } = cmds[0] else {
        panic!("expected Line");
    };
    // angle=0 → +X direction → x2 > 0, y2 ≈ 0
    assert!(x2 > 0.0, "expected positive x2 for angle=0");
    assert!(y2.abs() < 0.01, "expected y2 ≈ 0 for angle=0");
}

#[test]
fn perceived_center_full_shapes_at_cy() {
    let cy = 512.0;
    let r = 400.0;
    for class in [NtdsShapeClass::Surface, NtdsShapeClass::Land, NtdsShapeClass::CommandShip] {
        for aff in ShapeAffiliation::ALL {
            let center = perceived_center_y(class, aff, cy, r);
            assert!(
                (center - cy).abs() < f32::EPSILON,
                "full shape perceived center {center} != cy {cy} for {class:?}/{aff:?}"
            );
        }
    }
}

#[test]
fn perceived_center_upper_lower_symmetric() {
    let cy = 512.0;
    let r = 400.0;
    for aff in ShapeAffiliation::ALL {
        let air = perceived_center_y(NtdsShapeClass::Air, aff, cy, r);
        let sub = perceived_center_y(NtdsShapeClass::Subsurface, aff, cy, r);
        let air_offset = air - cy;
        let sub_offset = cy - sub;
        let tol = r * f32::EPSILON * 4.0;
        assert!(
            (air_offset - sub_offset).abs() < tol,
            "air offset {air_offset} != sub offset {sub_offset} for {aff:?}"
        );
    }
}

#[test]
fn perceived_center_smaller_than_bounding_box_center() {
    let cy = 0.0;
    let r = 400.0;
    for aff in ShapeAffiliation::ALL {
        let perceived = perceived_center_y(NtdsShapeClass::Air, aff, cy, r);
        let bbox = base_shape_center_y(NtdsShapeClass::Air, aff, cy, r);
        assert!(
            perceived < bbox,
            "perceived {perceived} should be less than bbox {bbox} for Air/{aff:?}"
        );
        assert!(perceived > cy, "perceived {perceived} should be above cy {cy} for Air/{aff:?}");
    }
}

#[test]
fn group_all_combinations_produce_shapes() {
    for class in GroupNtdsShapeClass::ALL {
        for aff in ShapeAffiliation::ALL {
            let cmds = describe_group_symbol(class, aff, 0.0, 0.0, 100.0);
            assert!(!cmds.is_empty(), "no shapes for group {class:?} / {aff:?}");
        }
    }
}

#[test]
fn group_symbol_has_doubled_outline() {
    // A friendly surface group should have two Circle commands (inner + outer)
    let cmds = describe_group_symbol(
        GroupNtdsShapeClass::Surface,
        ShapeAffiliation::Friend,
        0.0,
        0.0,
        100.0,
    );
    let circle_count = cmds.iter().filter(|c| matches!(c, ShapeCmd::Circle { .. })).count();
    assert_eq!(
        circle_count, 2,
        "expected 2 circles (inner + outer) for friendly surface group, got {circle_count}"
    );
}

#[test]
fn group_symbol_outer_radius_is_larger() {
    let cmds = describe_group_symbol(
        GroupNtdsShapeClass::Surface,
        ShapeAffiliation::Friend,
        0.0,
        0.0,
        100.0,
    );
    let radii: Vec<f32> = cmds
        .iter()
        .filter_map(|c| match c {
            ShapeCmd::Circle { r, .. } => Some(*r),
            ShapeCmd::Arc { .. }
            | ShapeCmd::Line { .. }
            | ShapeCmd::ClosedLineStrip(_)
            | ShapeCmd::LineStrip(_)
            | ShapeCmd::FilledCircle { .. } => None,
        })
        .collect();
    assert_eq!(radii.len(), 2);
    assert!(radii[1] > radii[0], "outer radius {} should be > inner radius {}", radii[1], radii[0]);
    let expected_outer = 100.0 * GROUP_OUTER_RADIUS_RATIO;
    assert!(
        (radii[1] - expected_outer).abs() < 0.01,
        "outer radius {} != expected {expected_outer}",
        radii[1]
    );
}

#[test]
fn group_symbol_has_dot() {
    for class in GroupNtdsShapeClass::ALL {
        for aff in ShapeAffiliation::ALL {
            let cmds = describe_group_symbol(class, aff, 0.0, 0.0, 100.0);
            assert!(
                cmds.iter().any(|c| matches!(c, ShapeCmd::FilledCircle { .. })),
                "expected a center dot for group {class:?} / {aff:?}"
            );
        }
    }
}

#[test]
fn group_to_shape_class_mapping() {
    assert_eq!(GroupNtdsShapeClass::Air.to_shape_class(), NtdsShapeClass::Air);
    assert_eq!(GroupNtdsShapeClass::Surface.to_shape_class(), NtdsShapeClass::Surface);
    assert_eq!(GroupNtdsShapeClass::Submarine.to_shape_class(), NtdsShapeClass::Subsurface);
}

#[test]
fn neutral_surface_has_cross_and_dot() {
    let cmds = describe_symbol(NtdsShapeClass::Surface, ShapeAffiliation::Neutral, 0.0, 0.0, 100.0);
    let has_cross =
        cmds.iter().any(|c| matches!(c, ShapeCmd::ClosedLineStrip(pts) if pts.len() == 13));
    assert!(has_cross, "expected a 13-point ClosedLineStrip (cross)");
    assert!(
        cmds.iter().any(|c| matches!(c, ShapeCmd::FilledCircle { .. })),
        "expected a FilledCircle (dot) command"
    );
}

#[test]
fn neutral_air_has_half_cross() {
    let cmds = describe_symbol(NtdsShapeClass::Air, ShapeAffiliation::Neutral, 0.0, 0.0, 100.0);
    let has_half_cross =
        cmds.iter().any(|c| matches!(c, ShapeCmd::LineStrip(pts) if pts.len() == 8));
    assert!(has_half_cross, "expected an 8-point LineStrip (half-cross)");
}

#[test]
fn smiley_overlay_is_two_eyes_and_a_smile_inside_the_diamond_incircle() {
    let r = 100.0;
    let cmds = describe_smiley_overlay(0.0, 0.0, r);
    assert_eq!(cmds.len(), 3);

    let eyes: Vec<_> = cmds
        .iter()
        .filter_map(|c| match c {
            ShapeCmd::FilledCircle { cx, cy, r } => Some((*cx, *cy, *r)),
            _ => None,
        })
        .collect();
    assert_eq!(eyes.len(), 2, "expected two filled-circle eyes");
    // Eyes sit above centre, mirrored about the vertical axis.
    assert!(eyes[0].1 > 0.0 && eyes[1].1 > 0.0);
    assert!((eyes[0].0 + eyes[1].0).abs() < 1e-3);

    let mouth = cmds.iter().find_map(|c| match c {
        ShapeCmd::Arc { r, direction_angle, arc_angle, .. } => {
            Some((*r, *direction_angle, *arc_angle))
        }
        _ => None,
    });
    let (mouth_r, dir, arc) = mouth.expect("expected a smile arc");
    // Sweep is centred on straight-down (3π/2 in the draw convention:
    // span start = dir + π/2, so midpoint = dir + π/2 + arc/2 = 3π/2).
    assert!((dir + FRAC_PI_2 + arc / 2.0 - 3.0 * FRAC_PI_2).abs() < 1e-4);

    // Everything (eye extents, mouth radius) stays inside the enemy diamond's
    // incircle r/√2 — the tightest affiliation outline.
    let incircle = r * std::f32::consts::FRAC_1_SQRT_2;
    for (ex, ey, er) in &eyes {
        assert!(ex.hypot(*ey) + er < incircle);
    }
    assert!(mouth_r < incircle);
}

fn only_line(cmds: &[ShapeCmd]) -> (f32, f32, f32, f32) {
    match cmds {
        [ShapeCmd::Line { x1, y1, x2, y2 }] => (*x1, *y1, *x2, *y2),
        other => panic!("expected exactly one Line, got {other:?}"),
    }
}

#[test]
fn installation_mark_is_one_horizontal_line_above_the_frame() {
    let (_, y1, _, y2) = only_line(&describe_installation_mark(10.0, 20.0, 8.0, 1.2));
    let expected_y = 20.0 + INSTALLATION_MARK_OFFSET_RATIO * 8.0;
    assert!((y1 - expected_y).abs() < 1e-5, "y1 {y1} != {expected_y}");
    assert!((y2 - expected_y).abs() < 1e-5, "y2 {y2} != {expected_y}");
}

#[test]
fn installation_mark_spans_the_neutral_cross_top_arm_outer_edges() {
    let (cx, cy, r, sw) = (10.0, 20.0, 8.0, 1.2);
    let (x1, _, x2, _) = only_line(&describe_installation_mark(cx, cy, r, sw));
    assert!((CROSS_INSET - 0.60).abs() < f32::EPSILON, "arm inset is the 0.60 cross geometry");

    // The cross's top arm: the vertices at the frame's top edge (y == cy + r).
    let cross = describe_symbol(NtdsShapeClass::Surface, ShapeAffiliation::Neutral, cx, cy, r);
    let arm_xs: Vec<f32> = cross
        .iter()
        .find_map(|c| match c {
            ShapeCmd::ClosedLineStrip(pts) => Some(pts.clone()),
            _ => None,
        })
        .expect("neutral cross outline")
        .iter()
        .filter(|[_, y]| (y - (cy + r)).abs() < 1e-5)
        .map(|[x, _]| *x)
        .collect();
    let arm_left = arm_xs.iter().copied().fold(f32::INFINITY, f32::min);
    let arm_right = arm_xs.iter().copied().fold(f32::NEG_INFINITY, f32::max);

    // Butt-capped bar ends sit on the arm strokes' OUTER edges: half a stroke
    // beyond the stroke centrelines.
    assert!(
        (x1 - (arm_left - sw / 2.0)).abs() < 1e-5,
        "x1 {x1} vs arm outer {}",
        arm_left - sw / 2.0
    );
    assert!(
        (x2 - (arm_right + sw / 2.0)).abs() < 1e-5,
        "x2 {x2} vs arm outer {}",
        arm_right + sw / 2.0
    );
    assert!((x1 - (cx - (0.60 * r + sw / 2.0))).abs() < 1e-5);
}
