//! Desktop root window geometry. Only the existing preference saves touch disk.

use crate::prefs::WindowPrefs;
use egui::{Pos2, Rect, Vec2, ViewportBuilder, ViewportInfo, vec2};
use egui_winit::winit::dpi::PhysicalPosition;

pub(crate) const DEFAULT_SIZE: Vec2 = vec2(1440.0, 900.0);
pub(crate) const MIN_SIZE: Vec2 = vec2(1024.0, 600.0);

fn checked_size(size: Vec2) -> Option<Vec2> {
    (size.is_finite() && size.x > 0.0 && size.y > 0.0)
        .then(|| size.max(MIN_SIZE).min(Vec2::splat(16384.0)))
}

fn checked_position(pos: Pos2) -> Option<Pos2> {
    (pos.x.abs() <= 32768.0 && pos.y.abs() <= 32768.0).then_some(pos)
}

pub(crate) fn track(saved: &mut Option<WindowPrefs>, info: &ViewportInfo) {
    if info.minimized == Some(true) || info.fullscreen == Some(true) {
        return;
    }
    match info.maximized {
        Some(true) => {
            saved
                .get_or_insert(WindowPrefs {
                    position: None,
                    size: [DEFAULT_SIZE.x as i32, DEFAULT_SIZE.y as i32],
                    maximized: true,
                })
                .maximized = true;
        }
        Some(false) => {
            let Some(size) = info.inner_rect.and_then(|r| checked_size(r.size())) else {
                return;
            };
            let position = info.outer_rect.and_then(|r| checked_position(r.min));
            *saved = Some(WindowPrefs {
                position: position.map(|p| [p.x.round() as i32, p.y.round() as i32]),
                size: [size.x.round() as i32, size.y.round() as i32],
                maximized: false,
            });
        }
        None => {}
    }
}

fn normal_size(saved: WindowPrefs) -> Option<Vec2> {
    checked_size(vec2(saved.size[0] as f32, saved.size[1] as f32))
}

pub(crate) fn restore(mut builder: ViewportBuilder, saved: Option<WindowPrefs>) -> ViewportBuilder {
    if let Some(saved) = saved {
        if let Some(size) = normal_size(saved) {
            builder = builder.with_inner_size(size);
        }
        if saved.maximized {
            builder = builder.with_maximized(true);
        }
    }
    builder
}

/// Each screen is in physical pixels with its own scale. Test separately so
/// a gap between displays can never qualify as visible title-bar space.
pub(crate) fn placement(
    saved: WindowPrefs,
    screens: impl IntoIterator<Item = (Rect, f32)>,
) -> Option<PhysicalPosition<i32>> {
    if saved.maximized {
        return None;
    }
    let [x, y] = saved.position?;
    let pos = checked_position(egui::pos2(x as f32, y as f32))?;
    let width = normal_size(saved)?.x;
    screens.into_iter().find_map(|(screen, scale)| {
        if !screen.is_finite() || !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        let origin = (pos * scale).round();
        let top = Rect::from_min_size(origin, vec2(width * scale, 100.0));
        let visible = top.intersect(screen);
        (visible.width() >= 200.0 && visible.height() >= 100.0)
            .then(|| PhysicalPosition::new(origin.x as i32, origin.y as i32))
    })
}

/// NativeOptions has no monitor list. Place the still-hidden window as
/// soon as eframe supplies winit access, before the first frame.
pub(crate) fn place(cc: &eframe::CreationContext<'_>, saved: Option<WindowPrefs>) {
    let (Some(window), Some(saved)) = (cc.winit_window(), saved) else {
        return;
    };
    let screens = window.available_monitors().map(|monitor| {
        let pos = monitor.position();
        let size = monitor.size();
        let rect = Rect::from_min_size(
            egui::pos2(pos.x as f32, pos.y as f32),
            vec2(size.width as f32, size.height as f32),
        );
        (rect, monitor.scale_factor() as f32)
    });
    if let Some(pos) = placement(saved, screens) {
        window.set_outer_position(pos);
    }
}
