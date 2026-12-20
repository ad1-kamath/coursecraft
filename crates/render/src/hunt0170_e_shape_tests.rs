//! Bug hunt area E: thought balloon shape geometry (#60) and hostile frame sizes.

use crate::shape_geometry::{shape_contours, shape_contours_with_detail};
use coursecraft_course::{SHAPE_CATALOG, ShapeKind};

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
                        if !(x.is_finite() && y.is_finite()) {
                            bad.push(format!("non-finite ({x},{y})"));
                        } else if x < -0.5 || x > w + 0.5 || y < -0.5 || y > h + 0.5 {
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
