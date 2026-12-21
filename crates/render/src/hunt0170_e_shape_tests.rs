//! Bug hunt area E: thought balloon shape geometry (#60) and hostile frame sizes.

use crate::shape_geometry::{
    shape_contours, shape_contours_adjusted, shape_contours_with_detail, shape_text_rect,
};
use coursecraft_course::{Course, SHAPE_CATALOG, ShapeKind};

fn hunt0180_point_in_contours(contours: &[Vec<(f32, f32)>], px: f32, py: f32) -> bool {
    let mut inside = false;
    for contour in contours {
        let n = contour.len();
        if n < 3 {
            continue;
        }
        let mut j = n - 1;
        for i in 0..n {
            let (xi, yi) = contour[i];
            let (xj, yj) = contour[j];
            if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
                inside = !inside;
            }
            j = i;
        }
    }
    inside
}

fn hunt0180_segments_cross(a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) -> bool {
    let orient = |p: (f32, f32), q: (f32, f32), r: (f32, f32)| {
        (f64::from(q.0) - f64::from(p.0)) * (f64::from(r.1) - f64::from(p.1))
            - (f64::from(q.1) - f64::from(p.1)) * (f64::from(r.0) - f64::from(p.0))
    };
    let o1 = orient(a, b, c);
    let o2 = orient(a, b, d);
    let o3 = orient(c, d, a);
    let o4 = orient(c, d, b);
    ((o1 > 1e-6 && o2 < -1e-6) || (o1 < -1e-6 && o2 > 1e-6))
        && ((o3 > 1e-6 && o4 < -1e-6) || (o3 < -1e-6 && o4 > 1e-6))
}

fn hunt0180_contours_cross(a: &[(f32, f32)], b: &[(f32, f32)]) -> bool {
    for i in 0..a.len() {
        let p0 = a[i];
        let p1 = a[(i + 1) % a.len()];
        for j in 0..b.len() {
            let q0 = b[j];
            let q1 = b[(j + 1) % b.len()];
            if hunt0180_segments_cross(p0, p1, q0, q1) {
                return true;
            }
        }
    }
    false
}

/// The Pie text rectangle is fixed to the lower-left quadrant even when adjustment
/// values rotate the wedge to the upper-left, so the text is placed over empty slide.
#[test]
fn hunt0180_e_pie_text_rect_ignores_angle_adjust() {
    let (w, h) = (200.0_f32, 120.0_f32);
    let adjust = [std::f32::consts::PI, std::f32::consts::PI * 1.5];
    let contours = shape_contours_adjusted(ShapeKind::Pie, w, h, &adjust);
    let (x, y, tw, th) = shape_text_rect(ShapeKind::Pie, w, h, &adjust);
    let centre = (x + tw * 0.5, y + th * 0.5);
    assert!(
        hunt0180_point_in_contours(&contours, centre.0, centre.1),
        "Pie text rect ({x},{y},{tw},{th}) centre {centre:?} is outside the rotated wedge"
    );
}

/// The default inset text rectangle ignores a large rounded-corner adjustment:
/// its corners land on the trimmed-away corner outside the rounded rectangle.
#[test]
fn hunt0180_e_rounded_rect_text_corners_ignore_radius_adjust() {
    let (w, h) = (200.0_f32, 120.0_f32);
    let adjust = [0.5_f32];
    let contours = shape_contours_adjusted(ShapeKind::RoundedRectangle, w, h, &adjust);
    let (x, y, _tw, _th) = shape_text_rect(ShapeKind::RoundedRectangle, w, h, &adjust);
    let corner = (x, y);
    assert!(
        hunt0180_point_in_contours(&contours, corner.0, corner.1),
        "RoundedRectangle text rect corner {corner:?} is outside the max-radius shape"
    );
}

/// Dragging a line callout's tail onto its own box overlaps the box and leader
/// contours. The even-odd fill turns the overlap into a hole and the outline
/// draws a seam across the box.
#[test]
fn hunt0180_e_line_callout_tail_inside_box_crosses_its_contours() {
    let (w, h) = (200.0_f32, 120.0_f32);
    let adjust = [0.5_f32, 0.5_f32];
    let contours = shape_contours_adjusted(ShapeKind::CalloutLine, w, h, &adjust);
    assert_eq!(contours.len(), 2, "box plus leader band expected");
    let crosses = hunt0180_contours_cross(&contours[0], &contours[1]);
    // A point on the leader inside the box must remain filled by the shape.
    let midpoint = (60.0_f32, 72.225_f32);
    let filled = hunt0180_point_in_contours(&contours, midpoint.0, midpoint.1);
    assert!(
        !crosses && filled,
        "CalloutLine tail inside its box crosses contours={crosses} and leaves midpoint filled={filled}"
    );
}

/// Validation explicitly allows a horizontal line shape to have zero height, but
/// the geometry rejects any frame with a zero side, so the line renders nothing.
#[test]
fn hunt0180_e_zero_height_line_shape_renders_nothing() {
    use crate::media::{MediaFetch, MediaSource};
    struct NoMedia;
    impl MediaSource for NoMedia {
        fn get(&self, _src: &str) -> MediaFetch {
            MediaFetch::Missing
        }
    }
    let course = Course::from_json(
        r##"{
            "schema_version": 1,
            "id": "zero-line",
            "title": "Zero line",
            "slide_size": { "w": 200, "h": 120 },
            "scenes": [{
                "id": "sc1",
                "title": "S",
                "slides": [{
                    "id": "s1",
                    "title": "S1",
                    "background": "#FFFFFF",
                    "duration_ms": 1000,
                    "objects": [{
                        "id": "line",
                        "frame": { "x": 0, "y": 60, "w": 200, "h": 0 },
                        "kind": { "type": "shape", "shape": "line_horizontal", "fill": "#FF0000" }
                    }]
                }]
            }]
        }"##,
    )
    .expect("parse course");
    let errors: Vec<_> = course
        .validate()
        .into_iter()
        .filter(|issue| issue.severity == coursecraft_course::Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "line with zero height should validate: {errors:?}"
    );
    let img = crate::offscreen::render_slide_rgba(
        &course,
        "s1",
        &crate::offscreen::RenderOptions {
            width: 400,
            ..Default::default()
        },
        &NoMedia,
    )
    .expect("render slide");
    let red = img
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 200 && px[1] < 80 && px[2] < 80)
        .count();
    assert!(
        red > 0,
        "zero-height horizontal line rendered {red} red pixels"
    );
}

/// The snip/round corner shapes inset their text rect by the corner
/// adjustment too, so every text corner stays on the solid part at the
/// maximum adjustment (the rounded-rectangle case has its own hunt test).
#[test]
fn m106_s8_corner_shape_text_corners_stay_on_the_shape_at_max_adjust() {
    let (w, h) = (200.0_f32, 120.0_f32);
    let cases: [(ShapeKind, &[f32]); 8] = [
        (ShapeKind::SnipSingleCorner, &[0.5]),
        (ShapeKind::SnipSameSide, &[0.5]),
        (ShapeKind::SnipDiagonal, &[0.5, 0.5]),
        (ShapeKind::SnipRound, &[0.5, 0.5]),
        (ShapeKind::RoundSingleCorner, &[0.5]),
        (ShapeKind::RoundSameSide, &[0.5]),
        (ShapeKind::RoundDiagonal, &[0.5]),
        (ShapeKind::RoundedRectangle, &[0.5]),
    ];
    for (kind, adjust) in cases {
        let contours = shape_contours_adjusted(kind, w, h, adjust);
        let (x, y, tw, th) = shape_text_rect(kind, w, h, adjust);
        for corner in [(x, y), (x + tw, y), (x, y + th), (x + tw, y + th)] {
            assert!(
                hunt0180_point_in_contours(&contours, corner.0, corner.1),
                "{kind:?} at max adjust: text corner {corner:?} outside the shape"
            );
        }
    }
}

/// A bent line callout whose bend/tail points are dragged inside its box
/// stops its leader at the box edge, like the straight line callout.
#[test]
fn m106_s8_bent_line_callout_tail_inside_box_stays_outside_it() {
    let (w, h) = (200.0_f32, 120.0_f32);
    let cases: [(ShapeKind, &[f32]); 6] = [
        (ShapeKind::CalloutLine, &[0.5, -0.5]),
        (ShapeKind::CalloutLine, &[0.5, 0.7]),
        (ShapeKind::CalloutLineBent, &[0.5, 0.7, 0.7, 1.1]),
        (ShapeKind::CalloutLine, &[0.5, 0.5]),
        (ShapeKind::CalloutLineBent, &[0.5, 0.5, 0.5, 0.5]),
        (
            ShapeKind::CalloutLineDoubleBent,
            &[0.5, 0.5, 0.5, 0.5, 0.5, 0.5],
        ),
    ];
    for (kind, adjust) in cases {
        let contours = shape_contours_adjusted(kind, w, h, adjust);
        assert!(contours.len() >= 2, "{kind:?}: box plus leader expected");
        for leader in &contours[1..] {
            assert!(
                !hunt0180_contours_cross(&contours[0], leader),
                "{kind:?}: leader crosses the box outline"
            );
            for &(px, py) in leader {
                assert!(
                    !(px > 0.0 && px < w && py > 0.0 && py < h * 0.7),
                    "{kind:?}: leader point ({px},{py}) lies inside the box"
                );
            }
        }
        if adjust[1] < 0.0 {
            assert!(
                contours
                    .iter()
                    .flatten()
                    .any(|&(x, y)| y <= -59.0 && (x - 100.0).abs() < 4.0)
            );
        }
        // The box interior stays filled (no even-odd hole).
        assert!(
            hunt0180_point_in_contours(&contours, w * 0.3, h * 0.6),
            "{kind:?}: box interior point is unfilled"
        );
    }
}

/// The pie text centre sits in the wedge for other angle sweeps too,
/// not only the hunt's upper-left case.
#[test]
fn m106_s8_pie_text_rect_fits_sweep() {
    use std::f32::consts::PI;
    for (w, h) in [(200.0, 120.0), (120.0, 200.0)] {
        for adjust in [
            [0.0, PI * 0.5],
            [PI * 0.5, PI],
            [PI, PI * 1.5],
            [PI * 1.5, PI * 2.0],
            [1.0, 1.08],
            [5.8, 0.4],
        ] {
            let contours = shape_contours_adjusted(ShapeKind::Pie, w, h, &adjust);
            let (x, y, tw, th) = shape_text_rect(ShapeKind::Pie, w, h, &adjust);
            assert!(tw > 0.0 && th > 0.0);
            for u in [0.0, 0.5, 1.0] {
                for v in [0.0, 0.5, 1.0] {
                    assert!(hunt0180_point_in_contours(
                        &contours,
                        x + u * tw,
                        y + v * th
                    ));
                }
            }
        }
    }
}

/// A vertical line at width 0 draws a band centred on its edge, the
/// mirror of the hunt's zero-height horizontal line.
#[test]
fn m106_s8_zero_width_vertical_line_has_a_band() {
    let contours = shape_contours(ShapeKind::LineVertical, 0.0, 120.0);
    assert!(
        !contours.is_empty(),
        "zero-width vertical line drew nothing"
    );
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    for contour in &contours {
        for &(px, py) in contour {
            assert!(px.is_finite() && py.is_finite(), "non-finite ({px},{py})");
            min_x = min_x.min(px);
            max_x = max_x.max(px);
        }
    }
    assert!(
        min_x < 0.0 && max_x > 0.0,
        "vertical line band should straddle x=0, got {min_x}..{max_x}"
    );
    assert!(shape_contours(ShapeKind::LineVertical, 0.0, 0.0).is_empty());
}

#[allow(dead_code)]
fn check_size(kind: ShapeKind, w: f32, h: f32) {
    let contours = shape_contours(kind, w, h);
    for contour in &contours {
        for &(x, y) in contour {
            assert!(
                x.is_finite() && y.is_finite(),
                "{kind:?} {w}x{h}: non-finite ({x},{y})"
            );
            assert!(
                x >= -0.5 && x <= w + 0.5 && y >= -0.5 && y <= h + 0.5,
                "{kind:?} at {w}x{h}: point ({x},{y}) outside frame (tol 0.5)"
            );
        }
    }
}

#[test]
fn hunt0170_e_shape_contours_never_panic_or_leave_frame_at_hostile_sizes() {
    let sizes = [
        (0.001_f32, 0.001_f32),
        (0.001, 1000.0),
        (1000.0, 0.001),
        (1e6, 1e6),
        (1e6, 1.0),
        (1.0, 1e6),
        (1e6, 0.001),
        (0.001, 1e6),
        (f32::NAN, 100.0),
        (100.0, f32::NAN),
        (f32::INFINITY, 100.0),
        (100.0, f32::INFINITY),
        (f32::MAX, f32::MAX),
        (f32::MIN_POSITIVE, f32::MIN_POSITIVE),
        (0.0, 100.0),
        (-1.0, 100.0),
    ];
    let mut failures: Vec<String> = Vec::new();
    for info in SHAPE_CATALOG {
        for (w, h) in sizes {
            let result = std::panic::catch_unwind(|| {
                let contours = shape_contours(info.kind, w, h);
                let mut bad = Vec::new();
                for contour in &contours {
                    for &(x, y) in contour {
                        // A line shape with one zero dimension draws a band
                        // centred on that edge, reaching past it by design
                        // (M106 s8), so the frame-bounds check does not
                        // apply to it; finiteness still does.
                        let zero_line = info.category == coursecraft_course::ShapeCategory::Lines
                            && (w == 0.0 || h == 0.0);
                        if !(x.is_finite() && y.is_finite()) {
                            bad.push(format!("non-finite ({x},{y})"));
                        } else if !zero_line && (x < -0.5 || x > w + 0.5 || y < -0.5 || y > h + 0.5)
                        {
                            bad.push(format!("({x},{y}) outside {w}x{h}"));
                        }
                    }
                }
                bad
            });
            match result {
                Err(_) => failures.push(format!("{:?} at {w}x{h}: PANIC", info.kind)),
                Ok(bad) => {
                    if let Some(first) = bad.first() {
                        failures.push(format!("{:?} at {w}x{h}: {first}", info.kind));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "shape_contours failures ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn hunt0170_e_thought_bubble_hostile_sizes_stay_inside_round_frame() {
    let sizes = [
        (0.001_f32, 0.001_f32),
        (0.001, 1000.0),
        (1000.0, 0.001),
        (1e6, 1e6),
        (1e6, 1.0),
        (1.0, 1e6),
        (f32::NAN, 100.0),
        (100.0, f32::NAN),
        (f32::INFINITY, 100.0),
        (100.0, f32::INFINITY),
        (f32::MAX, f32::MAX),
    ];
    for (w, h) in sizes {
        let contours = shape_contours(ShapeKind::ThoughtBubble, w, h);
        for contour in &contours {
            for &(x, y) in contour {
                assert!(
                    x.is_finite() && y.is_finite(),
                    "ThoughtBubble {w}x{h}: non-finite ({x},{y})"
                );
                assert!(
                    x >= -0.5 && x <= w + 0.5 && y >= -0.5 && y <= h + 0.5,
                    "ThoughtBubble at {w}x{h}: point ({x},{y}) outside frame"
                );
            }
        }
    }
}

#[test]
fn hunt0170_e_shape_contours_with_hostile_detail_never_panics() {
    for ppu in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0, 1e30] {
        for (w, h) in [(200.0_f32, 120.0_f32), (1e6, 0.001), (0.001, 1e6)] {
            let _ = shape_contours_with_detail(ShapeKind::ThoughtBubble, w, h, &[], ppu);
            let _ = shape_contours_with_detail(ShapeKind::Gear, w, h, &[], ppu);
        }
    }
}
