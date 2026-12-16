//! Desktop geometry without opening an OS window.
#![allow(clippy::unwrap_used)]

use crate::desktop_window::{placement, restore, track};
use crate::prefs::{Prefs, WindowPrefs, load_prefs_recovering, save_prefs};
use egui::{Pos2, Rect, ViewportInfo, pos2, vec2};
use egui_winit::winit::dpi::PhysicalPosition;

const NORMAL: WindowPrefs = WindowPrefs {
    position: Some([80, 50]),
    position_physical: true,
    size: [1280, 720],
    maximized: false,
};

fn screen() -> (Rect, f32) {
    (Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.)), 1.)
}

#[test]
fn prefs_round_trip_and_ignore_bad_window_without_recovery() {
    let dir = std::env::temp_dir().join(format!("coursecraft-window-{}", std::process::id()));
    let prefs = Prefs {
        window: Some(NORMAL),
        ..Default::default()
    };
    save_prefs(&dir, &prefs).unwrap();
    assert_eq!(load_prefs_recovering(&dir), (prefs, None));
    std::fs::write(
        dir.join("prefs.json"),
        r#"{"recent":["a"],"window":{"size":"oops"}}"#,
    )
    .unwrap();
    let (loaded, notice) = load_prefs_recovering(&dir);
    assert!(notice.is_none());
    assert_eq!(loaded.window, None);
    assert_eq!(loaded.recent, ["a"]);
    assert!(loaded.automation_enabled);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn old_prefs_keep_the_default_viewport() {
    let prefs: Prefs = serde_json::from_str(r#"{"recent":[]}"#).unwrap();
    assert!(
        serde_json::to_value(&prefs)
            .unwrap()
            .get("window")
            .is_none()
    );
    let vp = restore(crate::editor_viewport_builder(), prefs.window);
    assert_eq!(vp.inner_size, Some(vec2(1440., 900.)));
    assert_eq!(vp.position, None);
    assert_eq!(vp.maximized, None);
}

#[test]
fn normal_then_maximized_preserves_normal_geometry() {
    let mut saved = None;
    let mut info = ViewportInfo {
        maximized: Some(false),
        inner_rect: Some(Rect::from_min_size(pos2(86., 80.), vec2(1280., 720.))),
        outer_rect: Some(Rect::from_min_size(pos2(80., 50.), vec2(1292., 756.))),
        ..Default::default()
    };
    track(&mut saved, &info);
    assert_eq!(saved, Some(NORMAL));
    assert_eq!(
        placement(NORMAL, [screen()]),
        Some(PhysicalPosition::new(80, 50))
    );
    info.inner_rect = Some(screen().0);
    info.outer_rect = info.inner_rect;
    info.maximized = Some(true);
    track(&mut saved, &info);
    let maximized = WindowPrefs {
        maximized: true,
        ..NORMAL
    };
    assert_eq!(saved, Some(maximized));
    let vp = restore(crate::editor_viewport_builder(), saved);
    assert_eq!(vp.maximized, Some(true));
    assert_eq!(vp.inner_size, Some(vec2(1280., 720.)));
    assert_eq!(placement(maximized, [screen()]), None);
    info.maximized = Some(false);
    info.minimized = Some(true);
    track(&mut saved, &info);
    info.minimized = Some(false);
    info.fullscreen = Some(true);
    track(&mut saved, &info);
    assert_eq!(saved, Some(maximized));
    info.fullscreen = Some(false);
    track(&mut saved, &info);
    assert!(!saved.unwrap().maximized);
}

#[test]
fn invalid_or_extreme_dimensions_are_bounded() {
    for (size, expected) in [
        ([-1, 700], vec2(1440., 900.)),
        ([1, 1], vec2(1024., 600.)),
        ([i32::MAX, 99999], vec2(16384., 16384.)),
    ] {
        let saved = WindowPrefs { size, ..NORMAL };
        assert_eq!(
            restore(crate::editor_viewport_builder(), Some(saved)).inner_size,
            Some(expected)
        );
    }
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut saved = Some(NORMAL);
        let mut info = ViewportInfo {
            maximized: Some(false),
            inner_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(bad, 700.))),
            ..Default::default()
        };
        track(&mut saved, &info);
        assert_eq!(saved, Some(NORMAL));
        info.inner_rect = Some(screen().0);
        info.outer_rect = Some(Rect::from_min_size(pos2(bad, 0.), vec2(1200., 700.)));
        track(&mut saved, &info);
        assert_eq!(saved.unwrap().position, None);
    }
}

#[test]
fn only_restore_position_with_two_hundred_by_one_hundred_visible_at_top() {
    for (x, y) in [(1721, 0), (0, 981), (0, -1), (-2000, 50), (32769, 0)] {
        let saved = WindowPrefs {
            position: Some([x, y]),
            ..NORMAL
        };
        assert_eq!(placement(saved, [screen()]), None);
    }
    let edge = WindowPrefs {
        position: Some([1720, 980]),
        ..NORMAL
    };
    assert!(placement(edge, [screen()]).is_some());
    assert_eq!(placement(NORMAL, []), None);
    assert_eq!(
        restore(crate::editor_viewport_builder(), Some(NORMAL)).inner_size,
        Some(vec2(1280., 720.))
    );
}

#[test]
fn scaled_secondary_screen_can_be_left_of_primary() {
    let left = (
        Rect::from_min_size(pos2(-3200., 0.), vec2(2800., 1800.)),
        2.,
    );
    let saved = WindowPrefs {
        position: Some([-1500, 100]),
        position_physical: false,
        ..NORMAL
    };
    assert_eq!(
        placement(saved, [screen(), left]),
        Some(PhysicalPosition::new(-3000, 200))
    );
}
