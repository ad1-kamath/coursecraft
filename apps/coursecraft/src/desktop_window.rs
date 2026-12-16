//! Desktop root window geometry. Only the existing preference saves touch disk.

use crate::prefs::WindowPrefs;
use egui::{Pos2, Rect, Vec2, ViewportBuilder, ViewportInfo, vec2};
use egui_winit::winit::dpi::PhysicalPosition;

pub(crate) const DEFAULT_SIZE: Vec2 = vec2(1440.0, 900.0);
pub(crate) const MIN_SIZE: Vec2 = vec2(1024.0, 600.0);

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct WindowSample {
    pub(crate) minimized: bool,
    pub(crate) fullscreen: bool,
    pub(crate) maximized: Option<bool>,
    pub(crate) inner_size_points: Option<Vec2>,
    pub(crate) outer_position_physical: Option<Pos2>,
}

fn checked_size(size: Vec2) -> Option<Vec2> {
    (size.is_finite() && size.x > 0.0 && size.y > 0.0)
        .then(|| size.max(MIN_SIZE).min(Vec2::splat(16384.0)))
}

fn checked_position(pos: Pos2) -> Option<Pos2> {
    (pos.is_finite() && pos.x.abs() <= 32768.0 && pos.y.abs() <= 32768.0).then_some(pos)
}

pub(crate) fn track_sample(saved: &mut Option<WindowPrefs>, sample: WindowSample) {
    if sample.minimized || sample.fullscreen {
        return;
    }
    match sample.maximized {
        Some(true) => {
            saved
                .get_or_insert(WindowPrefs {
                    position: None,
                    position_physical: false,
                    size: [DEFAULT_SIZE.x as i32, DEFAULT_SIZE.y as i32],
                    maximized: true,
                })
                .maximized = true;
        }
        Some(false) => {
            let Some(size) = sample.inner_size_points.and_then(checked_size) else {
                return;
            };
            let position = sample
                .outer_position_physical
                .and_then(checked_position)
                .map(|p| [p.x.round() as i32, p.y.round() as i32]);
            *saved = Some(WindowPrefs {
                position,
                position_physical: position.is_some(),
                size: [size.x.round() as i32, size.y.round() as i32],
                maximized: false,
            });
        }
        None => {}
    }
}

pub(crate) fn track_frame(
    saved: &mut Option<WindowPrefs>,
    info: &ViewportInfo,
    window: Option<&egui_winit::winit::window::Window>,
    pixels_per_point: f32,
) {
    let fallback_scale = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };
    let sample = if let Some(w) = window {
        let winit_scale = w.scale_factor() as f32;
        let scale = if winit_scale.is_finite() && winit_scale > 0.0 {
            winit_scale
        } else {
            fallback_scale
        };
        let inner_size_points = Some(w.inner_size())
            .filter(|s| s.width > 0 && s.height > 0)
            .map(|s| vec2(s.width as f32 / scale, s.height as f32 / scale))
            .or_else(|| info.inner_rect.map(|r| r.size()));
        let outer_position_physical = w
            .outer_position()
            .ok()
            .map(|p| egui::pos2(p.x as f32, p.y as f32))
            .or_else(|| info.outer_rect.map(|r| r.min * scale));
        WindowSample {
            minimized: w.is_minimized().unwrap_or(info.minimized == Some(true)),
            fullscreen: w.fullscreen().is_some() || info.fullscreen == Some(true),
            maximized: Some(w.is_maximized()),
            inner_size_points,
            outer_position_physical,
        }
    } else {
        WindowSample {
            minimized: info.minimized == Some(true),
            fullscreen: info.fullscreen == Some(true),
            maximized: info.maximized,
            inner_size_points: info.inner_rect.map(|r| r.size()),
            outer_position_physical: info.outer_rect.map(|r| r.min * fallback_scale),
        }
    };
    track_sample(saved, sample);
}

#[cfg(test)]
pub(crate) fn track(saved: &mut Option<WindowPrefs>, info: &ViewportInfo) {
    track_frame(saved, info, None, 1.0);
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
        let origin = if saved.position_physical {
            pos
        } else {
            (pos * scale).round()
        };
        if !origin.is_finite() {
            return None;
        }
        let top_width = width * scale;
        if !top_width.is_finite() {
            return None;
        }
        let top = Rect::from_min_size(origin, vec2(top_width, 100.0));
        let visible = top.intersect(screen);
        (visible.width() >= 200.0 && visible.height() >= 100.0)
            .then(|| PhysicalPosition::new(origin.x.round() as i32, origin.y.round() as i32))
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
