//! The timeline's scale: the whole slide in the panel (as wide as it fits), or a fixed number
//! of points for each second, the same on every slide.

use egui::Ui;
use serde::{Deserialize, Serialize};

use crate::{Editor, EditorRequest};

/// Points for each second at the normal distance (Alt+1).
pub const NORMAL_POINTS_PER_S: f32 = 100.0;
/// How far the fixed scale zooms out and in, in points for each second.
const POINTS_PER_S: std::ops::RangeInclusive<f32> = 1.0..=1000.0;

/// The timeline scale kept as a program setting.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimelineScale {
    /// Whether a second is as long on every slide. Off, the whole slide fills the panel.
    pub fixed: bool,
    /// How long a second is with the fixed scale, in points.
    pub points_per_s: f32,
}

impl Default for TimelineScale {
    fn default() -> Self {
        Self {
            fixed: false,
            points_per_s: NORMAL_POINTS_PER_S,
        }
    }
}

impl TimelineScale {
    /// The points for each second, inside what the timeline can draw.
    #[must_use]
    pub fn points(self) -> f32 {
        if self.points_per_s.is_finite() {
            self.points_per_s
                .clamp(*POINTS_PER_S.start(), *POINTS_PER_S.end())
        } else {
            NORMAL_POINTS_PER_S
        }
    }

    /// The track's zoom for this scale: how many times `width` the `duration_ms` is long.
    #[must_use]
    pub fn zoom(self, duration_ms: u32, width: f32) -> f32 {
        let zoom = self.points() * (duration_ms as f32 / 1000.0) / width;
        if zoom.is_finite() && zoom > 0.0 {
            zoom
        } else {
            1.0
        }
    }

    /// The points for each second that give the track `zoom`.
    #[must_use]
    pub(crate) fn points_for(zoom: f32, duration_ms: u32, width: f32) -> f32 {
        Self {
            fixed: true,
            points_per_s: zoom * width / (duration_ms.max(1) as f32 / 1000.0),
        }
        .points()
    }
}

/// Change the timeline's scale and keep it as a program setting.
pub(crate) fn set(editor: &mut Editor, scale: TimelineScale) {
    if editor.ui.timeline_scale.fixed && !scale.fixed {
        editor.ui.timeline.zoom = 1.0;
        editor.ui.timeline.scroll_x = 0.0;
    }
    if editor.ui.timeline_scale != scale {
        editor.ui.timeline_scale = scale;
        remember(editor);
    }
}

/// Ask the program to keep the scale.
pub(crate) fn remember(editor: &mut Editor) {
    editor.ui.timeline.scale_changed = false;
    editor
        .pending_requests
        .push(EditorRequest::SetTimelineScale(editor.ui.timeline_scale));
}

/// Show the whole slide, whatever its length (Alt+0).
pub(crate) fn whole_slide(editor: &mut Editor) {
    let scale = TimelineScale {
        fixed: false,
        ..editor.ui.timeline_scale
    };
    set(editor, scale);
    editor.ui.timeline.zoom = 1.0;
    editor.ui.timeline.scroll_x = 0.0;
}

/// Turn the fixed scale on at its normal distance (Alt+1).
pub(crate) fn normal_distance(editor: &mut Editor) {
    set(
        editor,
        TimelineScale {
            fixed: true,
            points_per_s: NORMAL_POINTS_PER_S,
        },
    );
}

/// What the Fixed scale controls say when pointed at.
pub(crate) fn tip() -> &'static str {
    tl!(
        "Fixed scale: a second is as long on every slide. Ctrl + wheel zooms in and out. Off, the whole slide always fits (Alt+0)."
    )
}

/// The **Fixed scale** row of a timeline menu.
pub(crate) fn menu_row(editor: &mut Editor, ui: &mut Ui) {
    let mut fixed = editor.ui.timeline_scale.fixed;
    if crate::widgets::checkbox(ui, &mut fixed, tl!("Fixed scale"))
        .on_hover_text(tip())
        .changed()
    {
        toggle(editor);
        ui.close();
    }
}

/// Turn the fixed scale on or off, keeping its distance.
pub(crate) fn toggle(editor: &mut Editor) {
    let scale = editor.ui.timeline_scale;
    set(
        editor,
        TimelineScale {
            fixed: !scale.fixed,
            ..scale
        },
    );
}
