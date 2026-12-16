//! Regression tests for M18 & M19 desktop window placement and macOS zoom tracking.
#![allow(clippy::unwrap_used)]

use crate::desktop_window::{WindowSample, placement, restore, track_frame, track_sample};
use crate::prefs::{Prefs, WindowPrefs};
use egui::{Pos2, Rect, ViewportInfo, pos2, vec2};
use egui_winit::winit::dpi::PhysicalPosition;

#[test]
fn m98_m18_mixed_dpi_right_secondary_reopens_in_same_physical_position() {
    let primary = (Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.)), 1.0);
    let secondary = (
        Rect::from_min_size(pos2(1920., 0.), vec2(2560., 1440.)),
        2.0,
    );

    let mut saved = None;
    track_sample(
        &mut saved,
        WindowSample {
            minimized: false,
            fullscreen: false,
            maximized: Some(false),
            inner_size_points: Some(vec2(640., 360.)),
            outer_position_physical: Some(pos2(1920., 200.)),
        },
    );
    let saved = saved.unwrap();
    assert!(saved.position_physical);
    assert_eq!(saved.position, Some([1920, 200]));

    assert_eq!(
        placement(saved, [primary, secondary]),
        Some(PhysicalPosition::new(1920, 200))
    );
    assert_eq!(
        placement(saved, [secondary, primary]),
        Some(PhysicalPosition::new(1920, 200))
    );
}

#[test]
fn m98_m19_zoomed_window_saved_as_maximized_and_unzoomed_restores_tracking() {
    let mut saved = None;
    track_sample(
        &mut saved,
        WindowSample {
            minimized: false,
            fullscreen: false,
            maximized: Some(false),
            inner_size_points: Some(vec2(1280., 720.)),
            outer_position_physical: Some(pos2(80., 50.)),
        },
    );
    assert_eq!(
        saved,
        Some(WindowPrefs {
            position: Some([80, 50]),
            position_physical: true,
            size: [1280, 720],
            maximized: false,
        })
    );

    // Zoomed state reported by winit even if egui ViewportInfo.maximized is stale on macOS.
    track_sample(
        &mut saved,
        WindowSample {
            minimized: false,
            fullscreen: false,
            maximized: Some(true),
            inner_size_points: Some(vec2(1728., 1085.)),
            outer_position_physical: Some(pos2(0., 0.)),
        },
    );
    assert_eq!(
        saved,
        Some(WindowPrefs {
            position: Some([80, 50]),
            position_physical: true,
            size: [1280, 720],
            maximized: true,
        })
    );

    // Unzooming records the new normal geometry and clears maximized.
    track_sample(
        &mut saved,
        WindowSample {
            minimized: false,
            fullscreen: false,
            maximized: Some(false),
            inner_size_points: Some(vec2(1100., 700.)),
            outer_position_physical: Some(pos2(120., 90.)),
        },
    );
    assert_eq!(
        saved,
        Some(WindowPrefs {
            position: Some([120, 90]),
            position_physical: true,
            size: [1100, 700],
            maximized: false,
        })
    );
}

#[test]
fn m98_m18_hostile_window_samples_and_screens_never_panic() {
    let mut saved = None;
    for bad in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        0.0,
        -1.0,
        f32::MAX,
    ] {
        track_sample(
            &mut saved,
            WindowSample {
                minimized: false,
                fullscreen: false,
                maximized: Some(false),
                inner_size_points: Some(vec2(bad, bad)),
                outer_position_physical: Some(pos2(bad, bad)),
            },
        );
        let _ = restore(crate::editor_viewport_builder(), saved);
    }

    let hostile_prefs = [
        WindowPrefs {
            position: Some([i32::MIN, i32::MAX]),
            position_physical: true,
            size: [i32::MIN, i32::MAX],
            maximized: false,
        },
        WindowPrefs {
            position: Some([100, 100]),
            position_physical: false,
            size: [1280, 720],
            maximized: false,
        },
    ];
    let hostile_screens = [
        (Rect::from_min_size(Pos2::ZERO, vec2(f32::NAN, 1080.)), 1.0),
        (
            Rect::from_min_size(pos2(f32::INFINITY, 0.), vec2(1920., 1080.)),
            1.0,
        ),
        (
            Rect::from_min_size(pos2(f32::MAX, 0.), vec2(f32::MAX, f32::MAX)),
            1.0,
        ),
        (
            Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.)),
            f32::NAN,
        ),
        (
            Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.)),
            f32::INFINITY,
        ),
        (Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.)), 0.0),
        (Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.)), -2.0),
        (
            Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.)),
            f32::MAX,
        ),
    ];

    for prefs in hostile_prefs {
        let _ = restore(crate::editor_viewport_builder(), Some(prefs));
        let _ = placement(prefs, hostile_screens);
    }
}

#[test]
fn m98_m18_track_frame_without_winit_window_scales_outer_position_and_guards_bad_ppp() {
    let info = ViewportInfo {
        maximized: Some(false),
        inner_rect: Some(Rect::from_min_size(pos2(960., 120.), vec2(1280., 720.))),
        outer_rect: Some(Rect::from_min_size(pos2(960., 100.), vec2(1292., 756.))),
        ..Default::default()
    };

    let mut saved = None;
    track_frame(&mut saved, &info, None, 2.0);
    assert_eq!(
        saved,
        Some(WindowPrefs {
            position: Some([1920, 200]),
            position_physical: true,
            size: [1280, 720],
            maximized: false,
        })
    );

    // Non-finite or non-positive pixels_per_point falls back to 1.0 safely.
    for bad_ppp in [f32::NAN, 0.0, -2.0, f32::INFINITY, f32::NEG_INFINITY] {
        let mut fallback = None;
        track_frame(&mut fallback, &info, None, bad_ppp);
        assert_eq!(
            fallback,
            Some(WindowPrefs {
                position: Some([960, 100]),
                position_physical: true,
                size: [1280, 720],
                maximized: false,
            })
        );
    }

    // Overflowing scale rejects non-finite coordinates without panicking.
    let mut overflow = None;
    track_frame(&mut overflow, &info, None, f32::MAX);
    assert_eq!(
        overflow,
        Some(WindowPrefs {
            position: None,
            position_physical: false,
            size: [1280, 720],
            maximized: false,
        })
    );
}

#[test]
fn m98_m18_legacy_0150_window_prefs_deserialize_as_non_physical() {
    let legacy_json = r#"{
        "window": {
            "position": [-1500, 100],
            "size": [1280, 720],
            "maximized": false
        }
    }"#;
    let prefs: Prefs = serde_json::from_str(legacy_json).unwrap();
    let window = prefs.window.unwrap();
    assert_eq!(
        window,
        WindowPrefs {
            position: Some([-1500, 100]),
            position_physical: false,
            size: [1280, 720],
            maximized: false,
        }
    );

    // Legacy false flag is omitted on serialization, while true is preserved.
    let legacy_val = serde_json::to_value(window).unwrap();
    assert!(legacy_val.get("position_physical").is_none());

    let physical = WindowPrefs {
        position_physical: true,
        ..window
    };
    let physical_val = serde_json::to_value(physical).unwrap();
    assert_eq!(
        physical_val.get("position_physical"),
        Some(&serde_json::json!(true))
    );
    assert_eq!(
        serde_json::from_value::<WindowPrefs>(physical_val).unwrap(),
        physical
    );
}
