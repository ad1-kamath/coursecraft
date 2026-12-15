//! The Size and Position settings panel (`docs/ui/panels.md`): the selected
//! object's width and height with an aspect lock, rotation and flips, its place
//! measured from the top left or the centre, and the lock. Opened by
//! Animations › Size and Position (button and ↘). Every change is one command,
//! so it undoes in one step.

use coursecraft_course::Rect;
use egui::Ui;
use serde_json::{Value as Json, json};

use crate::Editor;
use crate::panels::{Section, section_header};
use crate::properties::{inspector_row, inspector_separator};

/// Largest width, height or position offset the panel offers, in slide pixels.
const MAX_SPAN: f32 = 20_000.0;

/// Draw the panel's body.
pub fn show(editor: &mut Editor, ui: &mut Ui) {
    let mut actions: Vec<(&'static str, Json)> = Vec::new();
    egui::ScrollArea::vertical()
        .id_salt("size_panel_scroll")
        .max_height(ui.available_height())
        .animated(false)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::same(coursecraft_render::PANEL_MARGIN as i8))
                .show(ui, |ui| sections(editor, ui, &mut actions));
        });
    for (cmd, params) in actions {
        editor.run(cmd, params);
    }
}

/// What the panel edits: the selected objects of the current slide.
struct Target {
    slide: String,
    ids: Vec<String>,
    /// The single selected object's frame, rotation, flips and lock.
    one: Option<(Rect, f32, bool, bool, bool)>,
    /// Every selected object is locked.
    all_locked: bool,
    /// At least one selected object is locked: position, size, rotation and
    /// flips stay disabled (BH-B7), only the lock checkbox remains usable.
    any_locked: bool,
    /// Every selected object is flipped horizontally.
    all_flip_h: bool,
    /// Every selected object is flipped vertically.
    all_flip_v: bool,
    /// The single selected object's picture source and crop, when it is a picture.
    picture: Option<(String, Option<coursecraft_course::CropRect>)>,
    /// The rotation of the first selected object (`N104`).
    rotation: f32,
    /// The selected objects do not all have the same rotation.
    mixed_rotation: bool,
    /// While a state of the single selected object is edited: its name and what it overrides.
    state: Option<StateOverrides>,
}

/// The overrides the edited state carries (`N92`, `M93`).
struct StateOverrides {
    name: String,
    frame: Option<Rect>,
    rotation: Option<f32>,
    flip_h: Option<bool>,
    flip_v: Option<bool>,
    scale: Option<f32>,
}

/// Why a locked object gives no Size & Position controls (BH-B7).
pub(crate) const LOCKED_TOOLTIP: &str =
    "Locked objects cannot be moved or resized. Unlock the object to change it.";

/// Runs `add` in a disabled area with the Edit-State Mode tooltip when `locked`, else plainly.
fn gated(ui: &mut Ui, locked: bool, add: impl FnOnce(&mut Ui)) {
    gated_with_tip(ui, locked, crate::STATE_LOCK_TOOLTIP, add);
}

/// Like [`gated`], with the tooltip for the reason the area is disabled.
fn gated_with_tip(ui: &mut Ui, locked: bool, tip: &'static str, add: impl FnOnce(&mut Ui)) {
    if locked {
        ui.add_enabled_ui(false, add)
            .response
            .on_disabled_hover_text(tl!(tip));
    } else {
        add(ui);
    }
}

fn target(editor: &Editor) -> Option<Target> {
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let ids: Vec<String> = editor
        .selection
        .ids()
        .into_iter()
        .filter(|id| slide.object(id).is_some())
        .collect();
    if ids.is_empty() {
        return None;
    }
    let state = editor
        .editing_custom_state()
        .filter(|s| s.slide_id == slide.id && ids.len() == 1 && s.object_id == ids[0])
        .and_then(|s| {
            let (object, _) = slide.object(&s.object_id)?;
            let def = object.states.iter().find(|st| st.name == s.state_name)?;
            Some(StateOverrides {
                name: def.name.clone(),
                frame: def.frame,
                rotation: def.rotation,
                flip_h: def.flip_h,
                flip_v: def.flip_v,
                scale: def.scale,
            })
        });
    let one = (ids.len() == 1)
        .then(|| slide.object(&ids[0]))
        .flatten()
        .map(|(o, _)| {
            let frame = state.as_ref().and_then(|s| s.frame).unwrap_or(o.frame);
            (frame, o.rotation, o.flip_h, o.flip_v, o.locked)
        });
    let all_locked = ids
        .iter()
        .all(|id| slide.object(id).is_some_and(|(o, _)| o.locked));
    let any_locked = ids
        .iter()
        .any(|id| slide.object(id).is_some_and(|(o, _)| o.locked));
    let all_flip_h = ids
        .iter()
        .all(|id| slide.object(id).is_some_and(|(o, _)| o.flip_h));
    let all_flip_v = ids
        .iter()
        .all(|id| slide.object(id).is_some_and(|(o, _)| o.flip_v));
    let picture = (ids.len() == 1)
        .then(|| slide.object(&ids[0]))
        .flatten()
        .and_then(|(o, _)| match &o.kind {
            coursecraft_course::ObjectKind::Image { src, crop, .. } => Some((src.clone(), *crop)),
            _ => None,
        });
    let rotations: Vec<f32> = ids
        .iter()
        .filter_map(|id| slide.object(id).map(|(o, _)| o.rotation))
        .collect();
    let rotation = rotations.first().copied().unwrap_or(0.0);
    let mixed_rotation = rotations.iter().any(|r| (*r - rotation).abs() > 1e-3);
    Some(Target {
        slide: slide.id.clone(),
        ids,
        one,
        all_locked,
        any_locked,
        all_flip_h,
        all_flip_v,
        picture,
        rotation,
        mixed_rotation,
        state,
    })
}

/// What the Scale fields measure against for an object that is not a picture: the object, the size
/// it had when the base was taken, and the frame size it had then.
type ScaleBase = (String, f32, f32, f32, f32);

/// The size the Scale fields measure against, for an object with no original size of its own.
///
/// `stored` is the base kept from the last frame. It still holds when the object's frame is the
/// one the base was last seen with (or the one the Scale field itself set). Any other change to the
/// size (a drag on the canvas, an undo, a Size field) takes a new base from the current size.
pub(crate) fn scale_base(stored: Option<&ScaleBase>, id: &str, frame: (f32, f32)) -> (f32, f32) {
    match stored {
        Some((sid, bw, bh, fw, fh)) if sid == id && (*fw, *fh) == frame => (*bw, *bh),
        _ => frame,
    }
}

/// The least and most a Scale field accepts, in percent.
pub(crate) const SCALE_RANGE: std::ops::RangeInclusive<f32> = 1.0..=10_000.0;

/// `frame` as a percentage of `base`; 100 when `base` is not positive.
pub(crate) fn scale_percent(frame: f32, base: f32) -> f32 {
    if base > 0.0 && base.is_finite() && frame.is_finite() {
        frame / base * 100.0
    } else {
        100.0
    }
}

/// Scale `(w, h)` down proportionally so neither side exceeds `max_dim`
/// (BH-B9): an aspect-locked resize of a tall object must not derive a
/// height past the frame maximum and then fail `object.set_frame`
/// outright — both sides shrink together, keeping the ratio.
pub(crate) fn clamped_aspect_pair(w: f32, h: f32, max_dim: f32) -> (f32, f32) {
    if !(w.is_finite() && h.is_finite() && max_dim.is_finite() && max_dim > 0.0) {
        return (w, h);
    }
    let mut scale = 1.0_f32;
    if w > max_dim {
        scale = scale.min(max_dim / w);
    }
    if h > max_dim {
        scale = scale.min(max_dim / h);
    }
    if scale.is_finite() && scale > 0.0 && scale < 1.0 {
        (w * scale, h * scale)
    } else {
        (w, h)
    }
}

/// The frame after Scale sets one side to `percent` of `base`. With
/// `lock_aspect` the other side follows by the same ratio. The top left stays.
pub(crate) fn scaled_frame(
    frame: Rect,
    base: (f32, f32),
    percent: f32,
    width_side: bool,
    lock_aspect: bool,
) -> Rect {
    let percent = percent.clamp(*SCALE_RANGE.start(), *SCALE_RANGE.end());
    let mut out = frame;
    if width_side {
        out.w = (base.0 * percent / 100.0).clamp(1.0, MAX_SPAN);
        if lock_aspect && frame.w > 0.0 {
            out.h = frame.h * out.w / frame.w;
            // Both sides shrink together past the panel maximum, instead
            // of clamping the derived side alone and breaking the ratio.
            let (w, h) = clamped_aspect_pair(out.w, out.h, MAX_SPAN);
            out.w = w.clamp(1.0, MAX_SPAN);
            out.h = h.clamp(1.0, MAX_SPAN);
        }
    } else {
        out.h = (base.1 * percent / 100.0).clamp(1.0, MAX_SPAN);
        if lock_aspect && frame.h > 0.0 {
            out.w = frame.w * out.h / frame.h;
            let (w, h) = clamped_aspect_pair(out.w, out.h, MAX_SPAN);
            out.w = w.clamp(1.0, MAX_SPAN);
            out.h = h.clamp(1.0, MAX_SPAN);
        }
    }
    out
}

/// A picture's original size in slide pixels: the source's natural size
/// narrowed by its crop. `None` for a size that is not positive.
pub(crate) fn original_size(
    natural: (f32, f32),
    crop: Option<coursecraft_course::CropRect>,
) -> Option<(f32, f32)> {
    let (cw, ch) = crop.map_or((1.0, 1.0), |c| (c.w.clamp(0.0, 1.0), c.h.clamp(0.0, 1.0)));
    let (w, h) = (natural.0 * cw, natural.1 * ch);
    (w.is_finite() && h.is_finite() && w >= 1.0 && h >= 1.0).then_some((w, h))
}

/// The frame "Reset to original size" sets: the original size, shrunk (keeping
/// the aspect ratio) to fit the slide, around the old centre and moved back
/// inside the slide.
pub(crate) fn reset_frame(frame: Rect, original: (f32, f32), slide: (f32, f32)) -> Rect {
    let (mut w, mut h) = original;
    let fit = (slide.0 / w).min(slide.1 / h).min(1.0);
    if fit.is_finite() && fit > 0.0 {
        w = (w * fit).max(1.0);
        h = (h * fit).max(1.0);
    }
    let cx = frame.x + frame.w / 2.0;
    let cy = frame.y + frame.h / 2.0;
    let x = (cx - w / 2.0).clamp(0.0, (slide.0 - w).max(0.0));
    let y = (cy - h / 2.0).clamp(0.0, (slide.1 - h).max(0.0));
    Rect { x, y, w, h }
}

/// Where Position measures from, kept for the session.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Origin {
    #[default]
    TopLeft,
    Centre,
}

fn sections(editor: &mut Editor, ui: &mut Ui, actions: &mut Vec<(&'static str, Json)>) {
    let Some(t) = target(editor) else {
        // Nothing is selected: the next selection takes a fresh Scale base.
        ui.data_mut(|d| d.remove::<ScaleBase>(egui::Id::unique("size_panel_scale_base")));
        section_header(&mut editor.ui.panels, ui, Section::Size);
        ui.label(
            egui::RichText::new(tl!("Select an object to set its size and position."))
                .color(coursecraft_render::palette(ui.ctx()).text_secondary),
        );
        return;
    };
    let objects = json!(t.ids);
    let lock_id = egui::Id::unique("size_panel_lock_aspect");
    let origin_id = egui::Id::unique("size_panel_origin");
    let mut lock_aspect = ui.data(|d| d.get_temp::<bool>(lock_id)).unwrap_or(false);
    let mut origin = ui
        .data(|d| d.get_temp::<Origin>(origin_id))
        .unwrap_or_default();
    let one_only = tl!("Select one object to set its size and position.");

    section_header(&mut editor.ui.panels, ui, Section::Size);
    let state_locked = t.state.is_some();
    let set_frame_cmd = |frame: Rect| match &t.state {
        Some(st) => (
            "object.patch_state",
            json!({
                "slide": t.slide,
                "object": t.ids[0],
                "name": st.name,
                "patch": { "frame": frame },
            }),
        ),
        None => (
            "object.set_frame",
            json!({ "slide": t.slide, "object": t.ids[0], "frame": frame }),
        ),
    };
    // Locked objects keep their size and position where they are (BH-B7).
    // In Edit-State Mode, custom states can override their own frame (M93).
    gated_with_tip(ui, t.any_locked, LOCKED_TOOLTIP, |ui| {
        match t.one {
            Some((frame, ..)) => {
                let set_frame = set_frame_cmd;
                inspector_row(ui, tl!("Width"), |ui| {
                    let build_w = |w: f32| {
                        let h = if lock_aspect && frame.w > 0.0 {
                            frame.h * w / frame.w
                        } else {
                            frame.h
                        };
                        // A tall object's derived height can pass the
                        // frame maximum: shrink both sides together (BH-B9).
                        let (w, h) = if lock_aspect {
                            clamped_aspect_pair(w, h, coursecraft_course::MAX_OBJECT_FRAME_SIZE)
                        } else {
                            (w, h)
                        };
                        set_frame(Rect { w, h, ..frame })
                    };
                    if let Some(cmd) = crate::drag_preview::live_committed_value(
                        ui,
                        egui::Id::unique("size_panel_w"),
                        frame.w,
                        1.0..=MAX_SPAN,
                        &t.slide,
                        build_w,
                    ) {
                        actions.push(cmd);
                    }
                });
                inspector_row(ui, tl!("Height"), |ui| {
                    let build_h = |h: f32| {
                        let w = if lock_aspect && frame.h > 0.0 {
                            frame.w * h / frame.h
                        } else {
                            frame.w
                        };
                        let (w, h) = if lock_aspect {
                            clamped_aspect_pair(w, h, coursecraft_course::MAX_OBJECT_FRAME_SIZE)
                        } else {
                            (w, h)
                        };
                        set_frame(Rect { w, h, ..frame })
                    };
                    if let Some(cmd) = crate::drag_preview::live_committed_value(
                        ui,
                        egui::Id::unique("size_panel_h"),
                        frame.h,
                        1.0..=MAX_SPAN,
                        &t.slide,
                        build_h,
                    ) {
                        actions.push(cmd);
                    }
                });
                ui.checkbox(&mut lock_aspect, tl!("Lock aspect ratio"));

                // Scale: a percentage of the picture's original size, or for
                // other objects of the size they had when selected.
                let original = t.picture.as_ref().and_then(|(src, crop)| {
                    editor
                        .loaded_image_size(src)
                        .and_then(|natural| original_size(natural, *crop))
                });
                let base_id = egui::Id::unique("size_panel_scale_base");
                let stored = ui.data(|d| d.get_temp::<ScaleBase>(base_id));
                let base = match original {
                    Some(o) => o,
                    None => scale_base(stored.as_ref(), &t.ids[0], (frame.w, frame.h)),
                };
                ui.data_mut(|d| {
                    d.insert_temp(
                        base_id,
                        (t.ids[0].clone(), base.0, base.1, frame.w, frame.h),
                    );
                });
                // A Scale field sets the frame itself, so it keeps the base.
                let keep_base = |ui: &Ui, new: Rect| {
                    ui.data_mut(|d| {
                        d.insert_temp(base_id, (t.ids[0].clone(), base.0, base.1, new.w, new.h));
                    });
                };
                inspector_row(ui, tl!("Scale width"), |ui| {
                    if let Some(cmd) = crate::drag_preview::live_committed_number(
                        ui,
                        egui::Id::unique("size_panel_scale_w"),
                        scale_percent(frame.w, base.0),
                        SCALE_RANGE,
                        "%",
                        &t.slide,
                        |pct| set_frame(scaled_frame(frame, base, pct, true, lock_aspect)),
                    ) {
                        if let Some(f) = cmd
                            .1
                            .get("frame")
                            .or_else(|| cmd.1.pointer("/patch/frame"))
                            .and_then(|v| serde_json::from_value::<Rect>(v.clone()).ok())
                        {
                            keep_base(ui, f);
                        }
                        actions.push(cmd);
                    }
                });
                inspector_row(ui, tl!("Scale height"), |ui| {
                    if let Some(cmd) = crate::drag_preview::live_committed_number(
                        ui,
                        egui::Id::unique("size_panel_scale_h"),
                        scale_percent(frame.h, base.1),
                        SCALE_RANGE,
                        "%",
                        &t.slide,
                        |pct| set_frame(scaled_frame(frame, base, pct, false, lock_aspect)),
                    ) {
                        if let Some(f) = cmd
                            .1
                            .get("frame")
                            .or_else(|| cmd.1.pointer("/patch/frame"))
                            .and_then(|v| serde_json::from_value::<Rect>(v.clone()).ok())
                        {
                            keep_base(ui, f);
                        }
                        actions.push(cmd);
                    }
                });
                if t.picture.is_some() {
                    let slide_size = editor.session.course.slide_size;
                    let reason = tl!(
                        "The picture's original size is not known until the picture has loaded."
                    );
                    let mut button = ui.add_enabled(
                        original.is_some(),
                        egui::Button::new(tl!("Reset to original size")),
                    );
                    if original.is_none() {
                        button = button.on_disabled_hover_text(reason);
                    }
                    if button.clicked()
                        && let Some(o) = original
                    {
                        #[allow(clippy::cast_precision_loss)]
                        let slide = (slide_size.w as f32, slide_size.h as f32);
                        actions.push(set_frame(reset_frame(frame, o, slide)));
                    }
                }
            }
            None => {
                ui.label(
                    egui::RichText::new(one_only)
                        .color(coursecraft_render::palette(ui.ctx()).text_secondary),
                );
            }
        }
    });

    inspector_separator(ui);
    section_header(&mut editor.ui.panels, ui, Section::Rotate);
    // In Edit-State Mode the state's own rotation shows, and changes patch the state, never the
    // base object (`N92`).
    let rotation = match &t.state {
        Some(state) => state.rotation.unwrap_or(t.rotation),
        None => t.rotation,
    };
    // Locked objects are not rotated or flipped either (BH-B7); only the
    // lock checkbox below stays usable, so the author can unlock again.
    gated_with_tip(ui, t.any_locked, LOCKED_TOOLTIP, |ui| {
        inspector_row(ui, tl!("Rotation"), |ui| {
            if let Some(cmd) = crate::drag_preview::live_committed_number(
                ui,
                egui::Id::unique("size_panel_rotation"),
                rotation,
                -360.0..=360.0,
                "°",
                &t.slide,
                |degrees| match &t.state {
                    Some(state) => (
                        "object.patch_state",
                        json!({
                            "slide": t.slide,
                            "object": t.ids[0],
                            "name": state.name,
                            "patch": { "rotation": degrees },
                        }),
                    ),
                    None => (
                        "object.set_rotation",
                        json!({ "slide": t.slide, "objects": objects, "degrees": degrees }),
                    ),
                },
            ) {
                actions.push(cmd);
            }
        });
        if t.mixed_rotation {
            ui.label(
                egui::RichText::new(tl!("The rotations differ. The first object's is shown."))
                    .color(coursecraft_render::palette(ui.ctx()).text_secondary),
            );
        }
        ui.horizontal_wrapped(|ui| {
            let flip_h_active = t
                .state
                .as_ref()
                .and_then(|s| s.flip_h)
                .unwrap_or(t.all_flip_h);
            let flip_v_active = t
                .state
                .as_ref()
                .and_then(|s| s.flip_v)
                .unwrap_or(t.all_flip_v);
            for (label, axis, active) in [
                (tl!("Flip horizontal"), "horizontal", flip_h_active),
                (tl!("Flip vertical"), "vertical", flip_v_active),
            ] {
                let resp = ui.add(egui::Button::selectable(active, label));
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Button, true, active, label.to_owned())
                });
                ui.ctx().accesskit_node_builder(resp.id, |builder| {
                    builder.set_toggled(if active {
                        egui::accesskit::Toggled::True
                    } else {
                        egui::accesskit::Toggled::False
                    });
                });
                if resp.clicked() {
                    actions.push(match &t.state {
                        Some(state) => {
                            let (field, now) = if axis == "horizontal" {
                                ("flip_h", state.flip_h.or(t.one.map(|o| o.2)))
                            } else {
                                ("flip_v", state.flip_v.or(t.one.map(|o| o.3)))
                            };
                            (
                                "object.patch_state",
                                json!({
                                    "slide": t.slide,
                                    "object": t.ids[0],
                                    "name": state.name,
                                    "patch": { field: !now.unwrap_or(false) },
                                }),
                            )
                        }
                        None => (
                            "object.flip",
                            json!({ "slide": t.slide, "objects": objects, "axis": axis }),
                        ),
                    });
                }
            }
        });

        if let Some(state) = &t.state {
            // The state's size factor about the object's centre, in percent (M87).
            let percent = state.scale.unwrap_or(1.0) * 100.0;
            inspector_row(ui, tl!("Scale"), |ui| {
                let (resp, committed) = crate::drag_preview::live_committed_drag(
                    ui,
                    egui::Id::unique("size_panel_state_scale"),
                    percent,
                    |drag| {
                        drag.range(
                            coursecraft_course::MIN_STATE_SCALE * 100.0
                                ..=coursecraft_course::MAX_STATE_SCALE * 100.0,
                        )
                        .speed(5.0)
                        .max_decimals(0)
                        .suffix(" %")
                    },
                    &t.slide,
                    |percent| {
                        (
                            "object.patch_state",
                            json!({
                                "slide": t.slide,
                                "object": t.ids[0],
                                "name": state.name,
                                "patch": { "scale": (percent / 100.0).clamp(
                                    coursecraft_course::MIN_STATE_SCALE,
                                    coursecraft_course::MAX_STATE_SCALE,
                                ) },
                            }),
                        )
                    },
                );
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::SpinButton, true, tl!("Scale"))
                });
                if let Some((_, cmd)) = committed {
                    actions.push(cmd);
                }
                if crate::quiet_button(
                    ui,
                    tl!("Reset"),
                    crate::QuietTone::Secondary,
                    state.scale.is_some(),
                )
                .clicked()
                {
                    actions.push((
                        "object.patch_state",
                        json!({
                            "slide": t.slide,
                            "object": t.ids[0],
                            "name": state.name,
                            "patch": { "scale": Json::Null },
                        }),
                    ));
                }
            });
        }
    });

    inspector_separator(ui);
    section_header(&mut editor.ui.panels, ui, Section::Position);
    gated_with_tip(ui, t.any_locked, LOCKED_TOOLTIP, |ui| {
        if let Some((frame, ..)) = t.one {
            inspector_row(ui, tl!("From"), |ui| {
                egui::ComboBox::from_id_salt("size_panel_origin_combo")
                    .selected_text(match origin {
                        Origin::TopLeft => tl!("Top left corner"),
                        Origin::Centre => tl!("Centre"),
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut origin, Origin::TopLeft, tl!("Top left corner"));
                        ui.selectable_value(&mut origin, Origin::Centre, tl!("Centre"));
                    });
            });
            let (dx, dy) = match origin {
                Origin::TopLeft => (0.0, 0.0),
                Origin::Centre => (frame.w / 2.0, frame.h / 2.0),
            };
            let set_pos = |x: f32, y: f32| set_frame_cmd(Rect { x, y, ..frame });
            inspector_row(ui, tl!("Horizontal"), |ui| {
                if let Some(cmd) = crate::drag_preview::live_committed_value(
                    ui,
                    egui::Id::unique(("size_panel_x", origin == Origin::Centre)),
                    frame.x + dx,
                    -MAX_SPAN..=MAX_SPAN,
                    &t.slide,
                    |x| set_pos(x - dx, frame.y),
                ) {
                    actions.push(cmd);
                }
            });
            inspector_row(ui, tl!("Vertical"), |ui| {
                if let Some(cmd) = crate::drag_preview::live_committed_value(
                    ui,
                    egui::Id::unique(("size_panel_y", origin == Origin::Centre)),
                    frame.y + dy,
                    -MAX_SPAN..=MAX_SPAN,
                    &t.slide,
                    |y| set_pos(frame.x, y - dy),
                ) {
                    actions.push(cmd);
                }
            });
        } else {
            ui.label(
                egui::RichText::new(one_only)
                    .color(coursecraft_render::palette(ui.ctx()).text_secondary),
            );
        }
    });

    inspector_separator(ui);
    let mut locked = t.all_locked;
    gated(ui, state_locked, |ui| {
        if ui
            .checkbox(&mut locked, tl!("Lock"))
            .on_hover_text(tl!(
                "A locked object can't be moved, resized, rotated, flipped, text-edited or deleted until you unlock it."
            ))
            .changed()
        {
            actions.push((
                "object.lock",
                json!({ "slide": t.slide, "objects": objects, "locked": locked }),
            ));
        }
    });

    ui.data_mut(|d| {
        d.insert_temp(lock_id, lock_aspect);
        d.insert_temp(origin_id, origin);
    });
}

#[cfg(test)]
mod neon_tests {
    use super::*;
    use crate::test_harness::TestHarness;

    fn course() -> coursecraft_course::Course {
        serde_json::from_value(json!({
            "schema_version": 1, "id": "c", "title": "C",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{ "id": "sc", "title": "S", "slides": [{
                "id": "s1", "title": "One",
                "objects": [
                    { "id": "a", "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 50.0 },
                      "rotation": 45.0,
                      "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                      "states": [{ "name": "hover" }] },
                    { "id": "b", "frame": { "x": 200.0, "y": 10.0, "w": 100.0, "h": 50.0 },
                      "rotation": 45.0,
                      "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" } }
                ]
            }] }]
        }))
        .expect("course")
    }

    /// `N104`: two objects with the same rotation show that rotation, not 0.
    #[test]
    fn n104_multi_selection_shows_the_shared_rotation() {
        let mut h = TestHarness::new(course());
        h.editor
            .selection
            .set_many(["a".to_owned(), "b".to_owned()]);
        let t = target(&h.editor).expect("target");
        assert!((t.rotation - 45.0).abs() < 1e-3);
        assert!(!t.mixed_rotation);
        assert!(t.state.is_none());
    }

    /// `N92`: in Edit-State Mode the panel knows the edited state.
    #[test]
    fn n92_edit_state_mode_targets_the_state() {
        let mut h = TestHarness::new(course());
        h.editor.selection.set_many(["a".to_owned()]);
        h.editor.enter_edit_state("s1", "a", "hover");
        let t = target(&h.editor).expect("target");
        let state = t.state.expect("the edited state");
        assert_eq!(state.name, "hover");
        // The panel draws without error and targets the edited state's frame overrides.
        h.idle_frame();
    }
}
