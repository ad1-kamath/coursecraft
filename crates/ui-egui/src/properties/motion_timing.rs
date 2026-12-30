//! The rows of a motion path card that say how it runs: what starting it again does, how many
//! times it repeats, and whether a duration or a speed times it.

use coursecraft_course::{MAX_MOTION_REPEAT, MOTION_SPEED_RANGE, MotionPath, MotionPathRestart};
use egui::{Ui, vec2};
use serde_json::{Value as Json, json};

use crate::ribbon::path_options::{POSITIONS, PathStart};

use super::{configure_duration_drag, inspector_row, secs_to_clamped_ms};

/// **Starts**, and **Start** in seconds for a path that starts by itself; returns the
/// `object.update_motion_path` values to run. `appears_ms` is the object's start on its timeline,
/// which is `duration_ms` long.
pub(super) fn start_rows(
    ui: &mut Ui,
    path: &MotionPath,
    appears_ms: u32,
    duration_ms: u32,
) -> Option<Json> {
    let mut out = None;
    let now = PathStart::of(path);
    inspector_row(ui, "Starts", |ui| {
        let width = ui.available_width().max(30.0);
        crate::widgets::styled_combo(ui, format!("mp_starts_{}", path.id), width)
            .selected_text(tl!(now.label()))
            .show_ui(ui, |ui| {
                for choice in PathStart::ALL {
                    let picked = ui
                        .selectable_label(now == choice, tl!(choice.label()))
                        .on_hover_text(tl!(choice.help()))
                        .clicked();
                    if picked && now != choice {
                        out = Some(choice.change(path, appears_ms));
                    }
                }
            })
            .response
            .on_hover_text(tl!(now.help()));
    });
    let start_ms = path.start_ms?;
    // Seconds shown count from here; a path that starts before its object shows a minus.
    let zero_ms = if now == PathStart::ObjectTimeline {
        appears_ms
    } else {
        0
    };
    // A start at or past the end of the timeline is never reached.
    let last_ms = duration_ms.saturating_sub(1).max(start_ms);
    inspector_row(ui, "Start", |ui| {
        let id = ui.make_persistent_id(("mp_start", path.id.as_str()));
        let secs = |ms: u32| (f64::from(ms) - f64::from(zero_ms)) / 1000.0;
        let (resp, committed) = crate::grid_panel::committed_drag(ui, id, secs(start_ms), |d| {
            d.speed(0.05)
                .range(secs(0)..=secs(last_ms))
                .custom_formatter(|v, _| super::format_duration_secs(v))
                .custom_parser(super::parse_duration_secs)
        });
        resp.on_hover_text(if now == PathStart::ObjectTimeline {
            tl!("Seconds after the object appears")
        } else {
            tl!("Seconds after the slide or layer starts")
        });
        if let Some(secs) = committed {
            let ms = secs_to_clamped_ms(secs + f64::from(zero_ms) / 1000.0, 0..=last_ms);
            if ms != start_ms {
                out = Some(json!({ "start_ms": ms }));
            }
        }
    });
    if start_ms >= duration_ms {
        let p = coursecraft_render::palette(ui.ctx());
        let caption = coursecraft_render::caption(tl!(
            "The timeline ends before this start, so the path never plays. Start it earlier or make the timeline longer."
        ))
        .color(p.text_secondary);
        ui.add(egui::Label::new(caption).wrap());
    }
    out
}

/// **Path position**; returns the `object.update_motion_path` values to run.
pub(super) fn position_row(ui: &mut Ui, path: &MotionPath) -> Option<Json> {
    let mut out = None;
    inspector_row(ui, "Path position", |ui| {
        let width = ui.available_width().max(30.0);
        let (now, help) = POSITIONS
            .iter()
            .find(|(relative, ..)| *relative == path.relative)
            .map_or(("", ""), |(_, label, help)| (*label, *help));
        crate::widgets::styled_combo(ui, format!("mp_position_{}", path.id), width)
            .selected_text(tl!(now))
            .show_ui(ui, |ui| {
                for (relative, label, help) in POSITIONS {
                    let picked = ui
                        .selectable_label(path.relative == relative, tl!(label))
                        .on_hover_text(tl!(help))
                        .clicked();
                    if picked && path.relative != relative {
                        out = Some(json!({ "relative": relative }));
                    }
                }
            })
            .response
            .on_hover_text(tl!(help));
    });
    out
}

/// **When started again**; returns the `object.update_motion_path` values to run.
pub(super) fn restart_row(ui: &mut Ui, path: &MotionPath) -> Option<Json> {
    let label = |restart: MotionPathRestart| match restart {
        MotionPathRestart::Stay => tl!("Stay at the end"),
        MotionPathRestart::StartOver => tl!("Start over"),
        MotionPathRestart::Continue => tl!("Move on from there"),
    };
    let mut out = None;
    inspector_row(ui, "When started again", |ui| {
        let width = ui.available_width().max(30.0);
        crate::widgets::styled_combo(ui, format!("mp_restart_{}", path.id), width)
            .selected_text(label(path.restart))
            .show_ui(ui, |ui| {
                for choice in [
                    MotionPathRestart::Stay,
                    MotionPathRestart::StartOver,
                    MotionPathRestart::Continue,
                ] {
                    // A path in slide coordinates names the same places every time.
                    let can = choice != MotionPathRestart::Continue || path.relative;
                    let item = egui::Button::selectable(path.restart == choice, label(choice));
                    let picked = ui
                        .add_enabled(can, item)
                        .on_disabled_hover_text(tl!(
                            "Only a path relative to the object can move on: change Path position"
                        ))
                        .clicked();
                    if picked {
                        ui.close();
                        if choice != path.restart {
                            out = Some(json!({ "restart": choice }));
                        }
                    }
                }
            });
    });
    out
}

/// **Repeat** and **Timed by**; returns the `object.update_motion_path` values to run.
pub(super) fn run_rows(ui: &mut Ui, path: &MotionPath) -> Option<Json> {
    let mut out = None;
    inspector_row(ui, "Repeat", |ui| {
        let id = ui.make_persistent_id(("mp_repeat", path.id.as_str()));
        let (_, committed) = crate::grid_panel::committed_drag(ui, id, path.repeat, |d| {
            d.speed(0.1).range(1..=MAX_MOTION_REPEAT).suffix("×")
        });
        if let Some(repeat) = committed {
            out = Some(json!({ "repeat": repeat }));
        }
    });
    inspector_row(ui, "Timed by", |ui| {
        let by_speed = path.speed_px_s.is_some();
        let label = |speed: bool| if speed { tl!("Speed") } else { tl!("Duration") };
        let width = ui.available_width().max(30.0);
        crate::widgets::styled_combo(ui, format!("mp_timed_{}", path.id), width)
            .selected_text(label(by_speed))
            .show_ui(ui, |ui| {
                for speed in [false, true] {
                    let picked = ui
                        .selectable_label(by_speed == speed, label(speed))
                        .clicked();
                    if picked && by_speed != speed {
                        let (change, limited) = timing_switch(path, speed);
                        let expected = limited.then(|| switched(path, &change)).flatten();
                        ui.data_mut(|d| d.insert_temp(limited_id(), expected));
                        out = Some(change);
                    }
                }
            });
    });
    // Shown while the path still is what the switch made of it.
    let limited = ui
        .data(|d| d.get_temp::<Option<MotionPath>>(limited_id()))
        .flatten();
    if limited.is_some_and(|expected| expected == *path) {
        let text = if path.speed_px_s.is_some() {
            tl!("The speed was limited to 1–10000 px/s, so the path takes a different time now.")
        } else {
            tl!("The duration was limited to 60 s, so the path is faster now.")
        };
        let p = coursecraft_render::palette(ui.ctx());
        let caption = coursecraft_render::caption(text).color(p.text_secondary);
        ui.add(egui::Label::new(caption).wrap());
    }
    out
}

/// Where the path whose last timing switch was limited is kept, as the switch left it.
fn limited_id() -> egui::Id {
    egui::Id::unique("mp_timing_limited")
}

/// `path` once `change` is made.
fn switched(path: &MotionPath, change: &Json) -> Option<MotionPath> {
    let mut value = serde_json::to_value(path).ok()?;
    let all = value.as_object_mut()?;
    for (key, v) in change.as_object()? {
        all.insert(key.clone(), v.clone());
    }
    serde_json::from_value(value).ok()
}

/// The label of the row holding [`time_field`].
pub(super) fn time_label(path: &MotionPath) -> &'static str {
    if path.speed_px_s.is_some() {
        "Speed"
    } else {
        "Duration"
    }
}

/// The duration or speed field, whichever times the path; returns the
/// `object.update_motion_path` values to run.
pub(super) fn time_field(ui: &mut Ui, path: &MotionPath) -> Option<Json> {
    let size = vec2(64.0, coursecraft_render::CONTROL_COMPACT);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        if let Some(speed) = path.speed_px_s {
            let id = ui.make_persistent_id(("mp_speed", path.id.as_str()));
            let (min, max) = MOTION_SPEED_RANGE;
            let (field, committed) = crate::grid_panel::committed_drag(ui, id, speed, |d| {
                d.speed(2.0)
                    .range(min..=max)
                    .max_decimals(1)
                    .suffix(tl!(" px/s"))
            });
            let seconds = format!("{:.2}", f64::from(path.leg_ms()) / 1000.0);
            field.on_hover_text(craft_i18n::fmt(
                tl!("One way takes {seconds} s"),
                &[("seconds", &seconds)],
            ));
            committed.map(|speed| json!({ "speed_px_s": speed }))
        } else {
            let id = ui.make_persistent_id(("mp_duration", path.id.as_str()));
            let seconds = f64::from(path.duration_ms) / 1000.0;
            let (_, committed) = crate::grid_panel::committed_drag(ui, id, seconds, |d| {
                configure_duration_drag(d, &(1..=60_000), 0.05)
            });
            committed.map(|s| json!({ "duration_ms": secs_to_clamped_ms(s, 1..=60_000) }))
        }
    })
    .inner
}

/// The values that time `path` by speed or by duration and keep it as fast as it is (a speed
/// to a tenth of a pixel), and whether the limits of the new value made it another pace.
fn timing_switch(path: &MotionPath, by_speed: bool) -> (Json, bool) {
    if by_speed {
        let (min, max) = MOTION_SPEED_RANGE;
        let seconds = path.leg_ms().max(1) as f32 / 1000.0;
        let wanted = path.length() / seconds;
        let speed = if wanted.is_finite() {
            ((wanted * 10.0).round() / 10.0).clamp(min, max)
        } else {
            max
        };
        let limited = !(min..=max).contains(&wanted);
        (json!({ "speed_px_s": speed }), limited)
    } else {
        let wanted = path.leg_ms();
        let duration_ms = wanted.clamp(1, 60_000);
        (
            json!({ "speed_px_s": null, "duration_ms": duration_ms }),
            duration_ms != wanted,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(extra: Json) -> MotionPath {
        let mut value = json!({
            "id": "p", "relative": true, "duration_ms": 2000,
            "points": [{ "x": 0, "y": 0 }, { "x": 300, "y": 400 }]
        });
        for (key, v) in extra.as_object().expect("object") {
            value[key] = v.clone();
        }
        serde_json::from_value(value).expect("path")
    }

    #[test]
    fn switching_the_timing_keeps_the_pace() {
        assert_eq!(
            timing_switch(&path(json!({})), true),
            (json!({ "speed_px_s": 250.0 }), false)
        );
        assert_eq!(
            timing_switch(&path(json!({ "speed_px_s": 100.0 })), false),
            (json!({ "speed_px_s": null, "duration_ms": 5000 }), false)
        );
    }

    #[test]
    fn a_limited_switch_says_so() {
        // 500 px at 1 px/s is longer than a duration may be; 500 px in 1 ms faster than a speed.
        assert_eq!(
            timing_switch(&path(json!({ "speed_px_s": 1.0 })), false),
            (json!({ "speed_px_s": null, "duration_ms": 60_000 }), true)
        );
        assert_eq!(
            timing_switch(&path(json!({ "duration_ms": 1 })), true),
            (json!({ "speed_px_s": 10_000.0 }), true)
        );
        // A path of no length still gets a speed the command takes.
        let still = path(json!({ "points": [{ "x": 0, "y": 0 }, { "x": 0, "y": 0 }] }));
        let (change, limited) = timing_switch(&still, true);
        assert_eq!((&change, limited), (&json!({ "speed_px_s": 1.0 }), true));
        let after = switched(&still, &change).expect("path");
        assert_eq!(after.speed_px_s, Some(1.0));
        assert_eq!(after.points, still.points);
    }
}
