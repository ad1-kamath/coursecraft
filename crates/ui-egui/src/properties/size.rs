//! Object › Size and Position (`docs/ui/panels.md`): the selected object's place and
//! size, rotation and timing as the common rows; the aspect lock, where Position
//! measures from, Scale, the flips and the lock behind **More…**. Every change is one engine
//! command, so it undoes in one step.

use coursecraft_course::{Object, Rect, Timing};
use egui::{DragValue, RichText, TextEdit, Ui};
use serde_json::{Value as Json, json};

use super::{
    PropertiesState, StateEditCtx, add_drag_left, inspector_row, inspector_row_state,
    inspector_section_header, inspector_separator, parse_finite, patch_state_action,
};
use crate::panels::{PanelsState, Section};
use crate::properties::sections::{SectionRows, begin_section, more_link};

/// Where Position measures from, kept for the session.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Origin {
    #[default]
    TopLeft,
    Centre,
}

fn lock_aspect_id() -> egui::Id {
    egui::Id::unique("properties_size_lock_aspect")
}

/// Whether **Lock aspect ratio** is ticked, for the other ways to resize.
pub(crate) fn aspect_locked(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(lock_aspect_id())) == Some(true)
}

fn origin_id() -> egui::Id {
    egui::Id::unique("properties_size_origin")
}

/// Runs `add` disabled with `tip` as the reason when `locked`, else plainly.
fn gated(ui: &mut Ui, locked: bool, tip: &'static str, add: impl FnOnce(&mut Ui)) {
    if locked {
        ui.add_enabled_ui(false, add)
            .response
            .on_disabled_hover_text(tl!(tip));
    } else {
        add(ui);
    }
}

/// Largest width, height or position offset a Scale field offers, in slide pixels.
const MAX_SPAN: f32 = 20_000.0;

/// Why a locked object gives no Size and Position controls (BH-B7).
pub(crate) const LOCKED_TOOLTIP: &str =
    "Locked objects cannot be moved or resized. Unlock the object to change it.";

/// What the Scale fields measure against for an object that is not a picture: the object, the size
/// it had when the base was taken, and the frame size it had then.
pub(crate) type ScaleBase = (String, f32, f32, f32, f32);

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

/// Scale `(w, h)` down together so neither side passes the frame maximum (BH-B9): an
/// aspect-locked resize of a tall object must not derive a side `object.set_frame` rejects.
fn clamp_pair(w: f32, h: f32) -> (f32, f32) {
    clamped_aspect_pair(w, h, coursecraft_course::MAX_OBJECT_FRAME_SIZE)
}

/// What the section draws for one selected object.
pub(super) struct SingleTarget<'a> {
    pub slide_id: &'a str,
    pub object: &'a Object,
    /// While a custom state of the object is edited.
    pub state: Option<&'a StateEditCtx<'a>>,
    /// A custom state is being edited (Edit-State Mode).
    pub state_edit_locked: bool,
    /// A picture's original size (natural size narrowed by its crop), once loaded: what
    /// Scale measures against. Other objects measure against the size they had when selected.
    pub original: Option<(f32, f32)>,
}

fn scale_base_id() -> egui::Id {
    egui::Id::unique("properties_size_scale_base")
}

/// Drop the Scale base: the next object selected takes a fresh one, so an object resized
/// elsewhere in between reads 100 %.
pub(super) fn forget_scale_base(ui: &Ui) {
    ui.data_mut(|d| d.remove::<ScaleBase>(scale_base_id()));
}

/// The section for the single selected object.
pub(super) fn show_single(
    ui: &mut Ui,
    panels: &mut PanelsState,
    props: &mut PropertiesState,
    target: &SingleTarget<'_>,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    if !begin_section(panels, ui, Section::ObjectSize) {
        return;
    }
    draw_single(ui, props, target, SectionRows::Common, actions_to_run);
    if more_link(panels, ui, Section::ObjectSize) {
        draw_single(ui, props, target, SectionRows::More, actions_to_run);
    }
}

fn draw_single(
    ui: &mut Ui,
    props: &mut PropertiesState,
    target: &SingleTarget<'_>,
    rows: SectionRows,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let obj = target.object;
    let slide_id = target.slide_id;
    let state_ctx_ref = target.state;
    let state_edit_locked = target.state_edit_locked;
    let frame_locked = obj.locked || (state_edit_locked && state_ctx_ref.is_none());
    let lock_tip = if obj.locked {
        LOCKED_TOOLTIP
    } else {
        crate::STATE_LOCK_TOOLTIP
    };
    match rows {
        SectionRows::Common => {
            let lock_aspect = ui.data(|d| d.get_temp::<bool>(lock_aspect_id())) == Some(true);
            let origin = ui
                .data(|d| d.get_temp::<Origin>(origin_id()))
                .unwrap_or_default();
            frame_rows(
                ui,
                props,
                target,
                frame_locked,
                lock_tip,
                lock_aspect,
                origin,
                actions_to_run,
            );
            gated(ui, frame_locked, lock_tip, |ui| {
                rotation_row(ui, props, target, actions_to_run);
            });
            inspector_separator(ui);
            timing_rows(ui, props, target, actions_to_run);
        }
        SectionRows::More => {
            let mut lock_aspect = ui.data(|d| d.get_temp::<bool>(lock_aspect_id())) == Some(true);
            let mut origin = ui
                .data(|d| d.get_temp::<Origin>(origin_id()))
                .unwrap_or_default();
            ui.add_enabled_ui(!frame_locked, |ui| {
                inspector_row(ui, "Aspect", |ui| {
                    crate::widgets::checkbox(ui, &mut lock_aspect, tl!("Lock aspect ratio"));
                });
                inspector_row(ui, "From", |ui| {
                    egui::ComboBox::from_id_salt("properties_size_origin_combo")
                        .selected_text(match origin {
                            Origin::TopLeft => tl!("Top left corner"),
                            Origin::Centre => tl!("Centre"),
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut origin,
                                Origin::TopLeft,
                                tl!("Top left corner"),
                            );
                            ui.selectable_value(&mut origin, Origin::Centre, tl!("Centre"));
                        });
                });
            })
            .response
            .on_disabled_hover_text(tl!(lock_tip));
            ui.data_mut(|d| {
                d.insert_temp(lock_aspect_id(), lock_aspect);
                d.insert_temp(origin_id(), origin);
            });
            gated(ui, frame_locked, lock_tip, |ui| {
                scale_rows(ui, target, lock_aspect, actions_to_run);
            });
            gated(ui, frame_locked, lock_tip, |ui| {
                flip_row(ui, target, actions_to_run);
            });
            if let Some(ctx) = state_ctx_ref {
                gated(ui, frame_locked, lock_tip, |ui| {
                    state_scale_row(ui, ctx, actions_to_run);
                });
            }
            let mut locked = obj.locked;
            gated(ui, state_edit_locked, crate::STATE_LOCK_TOOLTIP, |ui| {
                lock_row(ui, &mut locked);
            });
            if locked != obj.locked {
                actions_to_run.push((
                    "object.lock",
                    json!({ "slide": slide_id, "objects": [obj.id], "locked": locked }),
                ));
            }
        }
    }
}

/// Scale width and height: a percentage of the picture's original size, or for other
/// objects of the size they had when selected. Each field sets the frame itself (the
/// edited state's frame in Edit-State Mode) and keeps the base it measured against.
fn scale_rows(
    ui: &mut Ui,
    target: &SingleTarget<'_>,
    lock_aspect: bool,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let obj = target.object;
    let slide_id = target.slide_id;
    let state_ctx_ref = target.state;
    let frame = state_ctx_ref.map_or(obj.frame, |ctx| obj.resolved_frame(ctx.state_name));
    let base_id = scale_base_id();
    let stored = ui.data(|d| d.get_temp::<ScaleBase>(base_id));
    let base = match target.original {
        Some(o) => o,
        None => scale_base(stored.as_ref(), &obj.id, (frame.w, frame.h)),
    };
    ui.data_mut(|d| {
        d.insert_temp(base_id, (obj.id.clone(), base.0, base.1, frame.w, frame.h));
    });
    let set_frame = |new_frame: Rect| match state_ctx_ref {
        Some(ctx) => patch_state_action(ctx, json!({ "frame": new_frame })),
        None => (
            "object.set_frame",
            json!({ "slide": slide_id, "object": obj.id, "frame": new_frame }),
        ),
    };
    // A Scale field sets the frame itself, so it keeps the base.
    let keep_base = |ui: &Ui, new: Rect| {
        ui.data_mut(|d| {
            d.insert_temp(base_id, (obj.id.clone(), base.0, base.1, new.w, new.h));
        });
    };
    for (label, id, width) in [
        ("Scale width", "properties_size_scale_w", true),
        ("Scale height", "properties_size_scale_h", false),
    ] {
        inspector_row(ui, label, |ui| {
            let (side, basis) = if width {
                (frame.w, base.0)
            } else {
                (frame.h, base.1)
            };
            if let Some(cmd) = crate::drag_preview::live_committed_number(
                ui,
                egui::Id::unique(id),
                scale_percent(side, basis),
                SCALE_RANGE,
                "%",
                slide_id,
                |pct| set_frame(scaled_frame(frame, base, pct, width, lock_aspect)),
            ) {
                if let Some(f) = cmd
                    .1
                    .get("frame")
                    .or_else(|| cmd.1.pointer("/patch/frame"))
                    .and_then(|v| serde_json::from_value::<Rect>(v.clone()).ok())
                {
                    keep_base(ui, f);
                }
                actions_to_run.push(cmd);
            }
        });
    }
}

/// The edited state's size factor about the object's centre, in percent (M87), with a
/// Reset that drops the override.
fn state_scale_row(
    ui: &mut Ui,
    ctx: &StateEditCtx<'_>,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let percent = ctx.state.scale.unwrap_or(1.0) * 100.0;
    inspector_row(ui, "Scale", |ui| {
        let (resp, committed) = crate::drag_preview::live_committed_drag(
            ui,
            egui::Id::unique("properties_size_state_scale"),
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
            ctx.slide_id,
            |percent| {
                patch_state_action(
                    ctx,
                    json!({ "scale": (percent / 100.0).clamp(
                        coursecraft_course::MIN_STATE_SCALE,
                        coursecraft_course::MAX_STATE_SCALE,
                    ) }),
                )
            },
        );
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::SpinButton, true, tl!("Scale")));
        if let Some((_, cmd)) = committed {
            actions_to_run.push(cmd);
        }
        if crate::quiet_button(
            ui,
            tl!("Reset"),
            crate::QuietTone::Secondary,
            ctx.state.scale.is_some(),
        )
        .clicked()
        {
            actions_to_run.push(patch_state_action(ctx, json!({ "scale": Json::Null })));
        }
    });
}

/// The checkbox that locks the objects against moving, resizing, rotating and editing.
fn lock_row(ui: &mut Ui, locked: &mut bool) {
    crate::widgets::checkbox(ui, locked, tl!("Lock")).on_hover_text(tl!(
        "A locked object can't be moved, resized, rotated, flipped, text-edited or deleted until you unlock it."
    ));
}

#[allow(clippy::too_many_arguments)]
fn frame_rows(
    ui: &mut Ui,
    props: &mut PropertiesState,
    target: &SingleTarget<'_>,
    frame_locked: bool,
    lock_tip: &'static str,
    lock_aspect: bool,
    origin: Origin,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let obj = target.object;
    let slide_id = target.slide_id;
    let state_ctx_ref = target.state;
    let mut frame_committed = false;
    let mut frame_preview_id: Option<egui::Id> = None;
    let (mut x_active, mut y_active, mut w_active, mut h_active) = (false, false, false, false);
    let eff_frame = state_ctx_ref.map_or(obj.frame, |ctx| obj.resolved_frame(ctx.state_name));
    // With Position measured from the centre the fields show the centre point; the
    // offset comes off again before the frame is built.
    let (dx, dy) = match origin {
        Origin::TopLeft => (0.0, 0.0),
        Origin::Centre => (eff_frame.w / 2.0, eff_frame.h / 2.0),
    };
    let (typed_w, typed_h) = (props.frame_w, props.frame_h);

    ui.add_enabled_ui(!frame_locked, |ui| {
        props.frame_x += dx;
        props.frame_y += dy;
        let ((rx, _), (ry, _)) = super::show_paired_numeric_row(
            ui,
            "Position",
            "X",
            &mut props.frame_x,
            1.0,
            -MAX_SPAN..=MAX_SPAN,
            "Y",
            &mut props.frame_y,
            1.0,
            -MAX_SPAN..=MAX_SPAN,
        );
        props.frame_x_rect = Some(rx.rect);
        match crate::drag_preview::track_drag_value(ui, &rx, &mut props.frame_x, eff_frame.x + dx) {
            crate::drag_preview::DragPhase::Preview => {
                frame_preview_id = Some(rx.id);
                x_active = true;
            }
            crate::drag_preview::DragPhase::Commit => {
                frame_committed = true;
                x_active = true;
            }
            _ => {}
        }
        match crate::drag_preview::track_drag_value(ui, &ry, &mut props.frame_y, eff_frame.y + dy) {
            crate::drag_preview::DragPhase::Preview => {
                frame_preview_id = Some(ry.id);
                y_active = true;
            }
            crate::drag_preview::DragPhase::Commit => {
                frame_committed = true;
                y_active = true;
            }
            _ => {}
        }
        props.frame_x -= dx;
        props.frame_y -= dy;

        let ((rw, _), (rh, _)) = super::show_paired_numeric_row(
            ui,
            "Size",
            "W",
            &mut props.frame_w,
            1.0,
            1.0..=MAX_SPAN,
            "H",
            &mut props.frame_h,
            1.0,
            1.0..=MAX_SPAN,
        );
        match crate::drag_preview::track_drag_value(ui, &rw, &mut props.frame_w, eff_frame.w) {
            crate::drag_preview::DragPhase::Preview => {
                frame_preview_id = Some(rw.id);
                w_active = true;
            }
            crate::drag_preview::DragPhase::Commit => {
                frame_committed = true;
                w_active = true;
            }
            _ => {}
        }
        match crate::drag_preview::track_drag_value(ui, &rh, &mut props.frame_h, eff_frame.h) {
            crate::drag_preview::DragPhase::Preview => {
                frame_preview_id = Some(rh.id);
                h_active = true;
            }
            crate::drag_preview::DragPhase::Commit => {
                frame_committed = true;
                h_active = true;
            }
            _ => {}
        }
    })
    .response
    .on_disabled_hover_text(tl!(lock_tip));

    // A side counts as edited when it was dragged or committed this frame,
    // or its typed value changed from one already inside the field range
    // (a value clamped by the field range alone is not an edit).
    let w_edited = w_active
        || ((props.frame_w - typed_w).abs() > f32::EPSILON && (1.0..=MAX_SPAN).contains(&typed_w));
    let h_edited = h_active
        || ((props.frame_h - typed_h).abs() > f32::EPSILON && (1.0..=MAX_SPAN).contains(&typed_h));
    let (mut w_derived, mut h_derived) = (false, false);
    // With the aspect locked, the side that was not edited follows the one that was.
    if lock_aspect && !frame_locked {
        if w_edited && !h_edited && eff_frame.w > 0.0 && props.frame_w.is_finite() {
            let w = props.frame_w.clamp(1.0, MAX_SPAN);
            let (w, h) = clamp_pair(w, eff_frame.h * w / eff_frame.w);
            props.frame_w = w;
            props.frame_h = h;
            h_derived = true;
        } else if h_edited && !w_edited && eff_frame.h > 0.0 && props.frame_h.is_finite() {
            let h = props.frame_h.clamp(1.0, MAX_SPAN);
            let (w, h) = clamp_pair(eff_frame.w * h / eff_frame.h, h);
            props.frame_w = w;
            props.frame_h = h;
            w_derived = true;
        }
    }

    // Build from the effective frame, replacing only the sides that were
    // edited: an X/Y move never resizes (a 2 px divider stays 2 px), and
    // fractional values are kept as typed (one decimal, not rounded).
    let mut cand = eff_frame;
    if x_active {
        cand.x = props.frame_x.clamp(-MAX_SPAN, MAX_SPAN);
    }
    if y_active {
        cand.y = props.frame_y.clamp(-MAX_SPAN, MAX_SPAN);
    }
    if w_edited {
        cand.w = props.frame_w.clamp(1.0, MAX_SPAN);
    }
    if h_edited {
        cand.h = props.frame_h.clamp(1.0, MAX_SPAN);
    }
    if w_derived {
        cand.w = props
            .frame_w
            .clamp(1.0, coursecraft_course::MAX_OBJECT_FRAME_SIZE);
    }
    if h_derived {
        cand.h = props
            .frame_h
            .clamp(1.0, coursecraft_course::MAX_OBJECT_FRAME_SIZE);
    }
    let valid_changed = [cand.x, cand.y, cand.w, cand.h]
        .iter()
        .all(|v| v.is_finite())
        && cand != eff_frame;
    let build = || {
        let frame = cand;
        match state_ctx_ref {
            Some(ctx) => patch_state_action(ctx, json!({ "frame": frame })),
            None => (
                "object.set_frame",
                json!({ "slide": slide_id, "object": obj.id, "frame": frame }),
            ),
        }
    };
    if let Some(wid) = frame_preview_id {
        if valid_changed {
            crate::drag_preview::submit_preview(ui.ctx(), wid, slide_id, vec![build()]);
        } else {
            crate::drag_preview::clear_preview_for(ui.ctx(), wid);
        }
    }
    if frame_committed && valid_changed {
        actions_to_run.push(build());
    }
}

fn rotation_row(
    ui: &mut Ui,
    props: &mut PropertiesState,
    target: &SingleTarget<'_>,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let obj = target.object;
    let slide_id = target.slide_id;
    let state_ctx_ref = target.state;
    let overridden = state_ctx_ref.is_some_and(|ctx| ctx.state.rotation.is_some());
    let mut rot_commit: Option<(&'static str, Json)> = None;
    inspector_row_state(
        ui,
        "Rotation",
        state_ctx_ref,
        overridden,
        "Rotation",
        json!({ "rotation": null }),
        actions_to_run,
        |ui| {
            let rem_w = ui.available_width().max(30.0);
            let r = add_drag_left(
                ui,
                [rem_w, coursecraft_render::CONTROL_COMPACT],
                DragValue::new(&mut props.rotation)
                    .speed(1.0)
                    .range(-360.0..=360.0)
                    .suffix("°"),
            );
            props.rotation_rect = Some(r.rect);
            let curr = state_ctx_ref
                .and_then(|ctx| ctx.state.rotation)
                .unwrap_or(obj.rotation);
            let mut rot_val = props.rotation;
            let rotation = coursecraft_course::normalize_rotation(rot_val);
            let valid = rot_val.is_finite()
                && (rotation - coursecraft_course::normalize_rotation(curr)).abs() > 0.001;
            let phase = crate::drag_preview::handle_drag(
                ui,
                &r,
                &mut rot_val,
                curr,
                valid,
                slide_id,
                |v| {
                    let deg = coursecraft_course::normalize_rotation(v);
                    if let Some(ctx) = state_ctx_ref {
                        patch_state_action(ctx, json!({ "rotation": deg }))
                    } else {
                        (
                            "object.set_rotation",
                            json!({ "slide": slide_id, "object": obj.id, "degrees": deg }),
                        )
                    }
                },
                &mut rot_commit,
            );
            props.rotation = if phase == crate::drag_preview::DragPhase::Commit {
                coursecraft_course::normalize_rotation(rot_val)
            } else {
                rot_val
            };
        },
    );
    if let Some(cmd) = rot_commit {
        actions_to_run.push(cmd);
    }
}

fn flip_row(
    ui: &mut Ui,
    target: &SingleTarget<'_>,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let obj = target.object;
    let state_ctx_ref = target.state;
    let overridden =
        state_ctx_ref.is_some_and(|ctx| ctx.state.flip_h.is_some() || ctx.state.flip_v.is_some());
    let mut row_actions: Vec<(&'static str, Json)> = Vec::new();
    inspector_row_state(
        ui,
        "Flip",
        state_ctx_ref,
        overridden,
        "Flip",
        json!({ "flip_h": null, "flip_v": null }),
        actions_to_run,
        |ui| {
            let actions_to_run = &mut row_actions;
            let is_chart = matches!(obj.kind, coursecraft_course::ObjectKind::Chart { .. });
            let eff_flip_h = state_ctx_ref
                .and_then(|ctx| ctx.state.flip_h)
                .unwrap_or(obj.flip_h);
            let eff_flip_v = state_ctx_ref
                .and_then(|ctx| ctx.state.flip_v)
                .unwrap_or(obj.flip_v);
            for (icon, label, axis, active) in [
                (
                    coursecraft_render::Icon::ArrowsOut,
                    tl!("Flip horizontal"),
                    "horizontal",
                    eff_flip_h,
                ),
                (
                    coursecraft_render::Icon::ArrowsDownUp,
                    tl!("Flip vertical"),
                    "vertical",
                    eff_flip_v,
                ),
            ] {
                let enabled = ui.is_enabled() && !is_chart;
                let reason = if is_chart {
                    tl!("Charts can't be flipped.")
                } else {
                    tl!(LOCKED_TOOLTIP)
                };
                if crate::widgets::icon_toggle_enabled_reason(
                    ui, icon, active, enabled, label, reason,
                )
                .clicked()
                {
                    actions_to_run.push(if let Some(ctx) = state_ctx_ref {
                        let key = if axis == "horizontal" {
                            "flip_h"
                        } else {
                            "flip_v"
                        };
                        patch_state_action(ctx, json!({ (key): !active }))
                    } else {
                        (
                            "object.flip",
                            json!({ "slide": target.slide_id, "object": obj.id, "axis": axis }),
                        )
                    });
                }
            }
        },
    );
    actions_to_run.extend(row_actions);
}

fn timing_rows(
    ui: &mut Ui,
    props: &mut PropertiesState,
    target: &SingleTarget<'_>,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let obj = target.object;
    let slide_id = target.slide_id;
    let mut timing_committed = false;
    let mut timing_preview_id: Option<egui::Id> = None;
    inspector_section_header(ui, "Timing");
    ui.add_enabled_ui(!target.state_edit_locked, |ui| {
        inspector_row(ui, "Start", |ui| {
            let rem_w = ui.available_width().max(30.0);
            let r = super::duration_ms_drag_sized(
                ui,
                [rem_w, coursecraft_render::CONTROL_COMPACT],
                &mut props.start_ms,
                0..=u32::MAX,
                0.05,
            );
            match crate::drag_preview::track_drag_value(
                ui,
                &r,
                &mut props.start_ms,
                obj.timing.start_ms,
            ) {
                crate::drag_preview::DragPhase::Preview => timing_preview_id = Some(r.id),
                crate::drag_preview::DragPhase::Commit => timing_committed = true,
                _ => {}
            }
        });
        inspector_row(ui, "End", |ui| {
            if crate::widgets::checkbox(ui, &mut props.until_end, tl!("Until slide end")).changed()
            {
                timing_committed = true;
            }
        });
        if !props.until_end {
            inspector_row(ui, "End", |ui| {
                let rem_w = ui.available_width().max(30.0);
                let orig_end = obj.timing.end_ms.unwrap_or(props.end_ms);
                let r = super::duration_ms_drag_sized(
                    ui,
                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                    &mut props.end_ms,
                    0..=u32::MAX,
                    0.05,
                );
                match crate::drag_preview::track_drag_value(ui, &r, &mut props.end_ms, orig_end) {
                    crate::drag_preview::DragPhase::Preview => timing_preview_id = Some(r.id),
                    crate::drag_preview::DragPhase::Commit => timing_committed = true,
                    _ => {}
                }
            });
        }
    })
    .response
    .on_disabled_hover_text(tl!(crate::STATE_LOCK_TOOLTIP));

    let new_timing = Timing {
        start_ms: props.start_ms,
        end_ms: if props.until_end {
            None
        } else {
            Some(props.end_ms)
        },
    };
    let update = || {
        (
            "object.update",
            json!({ "slide": slide_id, "object": obj.id, "timing": new_timing }),
        )
    };
    if let Some(wid) = timing_preview_id {
        if new_timing != obj.timing {
            crate::drag_preview::submit_preview(ui.ctx(), wid, slide_id, vec![update()]);
        } else {
            crate::drag_preview::clear_preview_for(ui.ctx(), wid);
        }
    }
    if timing_committed && new_timing != obj.timing {
        actions_to_run.push(update());
    }
}

/// The section for a multi-selection: the group's frame, the shared rotation, and
/// behind More… the flips and the lock.
pub(super) fn show_multi(
    ui: &mut Ui,
    panels: &mut PanelsState,
    props: &mut PropertiesState,
    slide_id: &str,
    objects: &[Object],
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    if !begin_section(panels, ui, Section::ObjectSize) {
        return;
    }
    draw_multi(
        ui,
        props,
        slide_id,
        objects,
        SectionRows::Common,
        actions_to_run,
    );
    if more_link(panels, ui, Section::ObjectSize) {
        draw_multi(
            ui,
            props,
            slide_id,
            objects,
            SectionRows::More,
            actions_to_run,
        );
    }
}

fn draw_multi(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    objects: &[Object],
    rows: SectionRows,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let ids: Vec<String> = objects.iter().map(|object| object.id.clone()).collect();
    let any_locked = objects.iter().any(|object| object.locked);
    match rows {
        SectionRows::Common => {
            gated(ui, any_locked, LOCKED_TOOLTIP, |ui| {
                multi_frame_rows(ui, props, slide_id, objects, actions_to_run);
                multi_rotation_row(ui, props, slide_id, objects, &ids, actions_to_run);
            });
        }
        SectionRows::More => {
            gated(ui, any_locked, LOCKED_TOOLTIP, |ui| {
                inspector_row(ui, "Flip", |ui| {
                    let all_charts = objects
                        .iter()
                        .all(|o| matches!(o.kind, coursecraft_course::ObjectKind::Chart { .. }));
                    let all_flip_h = !all_charts
                        && objects
                            .iter()
                            .filter(|o| {
                                !matches!(o.kind, coursecraft_course::ObjectKind::Chart { .. })
                            })
                            .all(|o| o.flip_h);
                    let all_flip_v = !all_charts
                        && objects
                            .iter()
                            .filter(|o| {
                                !matches!(o.kind, coursecraft_course::ObjectKind::Chart { .. })
                            })
                            .all(|o| o.flip_v);
                    for (icon, label, axis, active) in [
                        (
                            coursecraft_render::Icon::ArrowsOut,
                            tl!("Flip horizontal"),
                            "horizontal",
                            all_flip_h,
                        ),
                        (
                            coursecraft_render::Icon::ArrowsDownUp,
                            tl!("Flip vertical"),
                            "vertical",
                            all_flip_v,
                        ),
                    ] {
                        let enabled = ui.is_enabled() && !all_charts;
                        let reason = if all_charts {
                            tl!("Charts can't be flipped.")
                        } else {
                            tl!(LOCKED_TOOLTIP)
                        };
                        if crate::widgets::icon_toggle_enabled_reason(
                            ui, icon, active, enabled, label, reason,
                        )
                        .clicked()
                        {
                            actions_to_run.push((
                                "object.flip",
                                json!({ "slide": slide_id, "objects": ids, "axis": axis }),
                            ));
                        }
                    }
                });
            });
            let all_locked = objects.iter().all(|object| object.locked);
            let mut locked = all_locked;
            lock_row(ui, &mut locked);
            if locked != all_locked {
                actions_to_run.push((
                    "object.lock",
                    json!({ "slide": slide_id, "objects": ids, "locked": locked }),
                ));
            }
        }
    }
}

fn multi_frame_rows(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    objects: &[Object],
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let mut set_x: Option<f32> = None;
    let mut set_y: Option<f32> = None;
    let mut set_w: Option<f32> = None;
    let mut set_h: Option<f32> = None;

    inspector_row(ui, "Position", |ui| {
        ui.label(RichText::new("X").color(p.text_secondary));
        let mut r = crate::widgets::text_field_sized(
            ui,
            [44.0, coursecraft_render::CONTROL_COMPACT],
            TextEdit::singleline(&mut props.multi_x)
                .align(egui::Align2::LEFT_CENTER)
                .id_salt("prop_multi_x")
                .hint_text(if props.multi_x_mixed { "–" } else { "" }),
        );
        if props.multi_x_mixed {
            r = r.on_hover_text(tl!("Mixed values"));
        }
        props.multi_x_rect = Some(r.rect);
        let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if r.lost_focus() || enter {
            set_x = parse_finite(&props.multi_x).map(|value| value.clamp(-MAX_SPAN, MAX_SPAN));
        }
        ui.label(RichText::new("Y").color(p.text_secondary));
        let mut r = crate::widgets::text_field_sized(
            ui,
            [44.0, coursecraft_render::CONTROL_COMPACT],
            TextEdit::singleline(&mut props.multi_y)
                .align(egui::Align2::LEFT_CENTER)
                .id_salt("prop_multi_y")
                .hint_text(if props.multi_y_mixed { "–" } else { "" }),
        );
        if props.multi_y_mixed {
            r = r.on_hover_text(tl!("Mixed values"));
        }
        let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if r.lost_focus() || enter {
            set_y = parse_finite(&props.multi_y).map(|value| value.clamp(-MAX_SPAN, MAX_SPAN));
        }
    });

    inspector_row(ui, "Size", |ui| {
        ui.label(RichText::new("W").color(p.text_secondary));
        let mut r = crate::widgets::text_field_sized(
            ui,
            [44.0, coursecraft_render::CONTROL_COMPACT],
            TextEdit::singleline(&mut props.multi_w)
                .align(egui::Align2::LEFT_CENTER)
                .id_salt("prop_multi_w")
                .hint_text(if props.multi_w_mixed { "–" } else { "" }),
        );
        if props.multi_w_mixed {
            r = r.on_hover_text(tl!("Mixed values"));
        }
        let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if r.lost_focus() || enter {
            set_w = parse_finite(&props.multi_w).map(|value| value.clamp(1.0, MAX_SPAN));
        }
        ui.label(RichText::new("H").color(p.text_secondary));
        let mut r = crate::widgets::text_field_sized(
            ui,
            [44.0, coursecraft_render::CONTROL_COMPACT],
            TextEdit::singleline(&mut props.multi_h)
                .align(egui::Align2::LEFT_CENTER)
                .id_salt("prop_multi_h")
                .hint_text(if props.multi_h_mixed { "–" } else { "" }),
        );
        if props.multi_h_mixed {
            r = r.on_hover_text(tl!("Mixed values"));
        }
        let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if r.lost_focus() || enter {
            set_h = parse_finite(&props.multi_h).map(|value| value.clamp(1.0, MAX_SPAN));
        }
    });

    if set_x.is_some() || set_y.is_some() || set_w.is_some() || set_h.is_some() {
        for object in objects {
            let frame = Rect {
                x: set_x.unwrap_or(object.frame.x),
                y: set_y.unwrap_or(object.frame.y),
                w: set_w.unwrap_or(object.frame.w),
                h: set_h.unwrap_or(object.frame.h),
            };
            if [frame.x, frame.y, frame.w, frame.h]
                .iter()
                .all(|value| value.is_finite())
                && frame != object.frame
            {
                actions_to_run.push((
                    "object.set_frame",
                    json!({
                        "slide": slide_id,
                        "object": object.id,
                        "frame": { "x": frame.x, "y": frame.y, "w": frame.w, "h": frame.h },
                    }),
                ));
            }
        }
    }
}

fn multi_rotation_row(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    objects: &[Object],
    ids: &[String],
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    inspector_row(ui, "Rotation", |ui| {
        let orig_rot = objects.first().map_or(props.rotation, |o| {
            coursecraft_course::normalize_rotation(o.rotation)
        });
        let rem_w = ui.available_width().max(30.0);
        let r = add_drag_left(
            ui,
            [rem_w, coursecraft_render::CONTROL_COMPACT],
            DragValue::new(&mut props.rotation)
                .speed(1.0)
                .range(-360.0..=360.0)
                .suffix("°"),
        );
        let valid = props.rotation.is_finite() && {
            let rotation = coursecraft_course::normalize_rotation(props.rotation);
            // Allow an explicit edit that aligns other objects to the first
            // object's rotation; `track_drag_value` ignores unchanged commits.
            objects.iter().any(|o| {
                (rotation - coursecraft_course::normalize_rotation(o.rotation)).abs() > 0.001
            })
        };
        let mut rot_val = props.rotation;
        let mut commit_cmd = None;
        let phase = crate::drag_preview::handle_drag(
            ui,
            &r,
            &mut rot_val,
            orig_rot,
            valid,
            slide_id,
            |v| {
                let rotation = coursecraft_course::normalize_rotation(v);
                (
                    "object.set_rotation",
                    json!({ "slide": slide_id, "objects": ids, "degrees": rotation }),
                )
            },
            &mut commit_cmd,
        );
        props.rotation = if phase == crate::drag_preview::DragPhase::Commit {
            coursecraft_course::normalize_rotation(rot_val)
        } else {
            rot_val
        };
        if let Some(cmd) = commit_cmd {
            actions_to_run.push(cmd);
        }
    });
    let first = objects.first().map_or(0.0, |o| o.rotation);
    if objects.iter().any(|o| (o.rotation - first).abs() > 1e-3) {
        ui.label(
            RichText::new(tl!("The rotations differ. The first object's is shown."))
                .color(coursecraft_render::palette(ui.ctx()).text_secondary),
        );
    }
}
