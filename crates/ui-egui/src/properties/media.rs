use super::{
    PropertiesState, StateEditCtx, add_inspector_slider, inspector_row, inspector_row_state,
    is_committed, patch_object_kind, patch_state_action,
};
use crate::Editor;
use coursecraft_course::{
    CropRect, MediaCompression, Object, ObjectKind, Rect, ShapeKind, Trim, VideoControls,
};
use egui::{RichText, TextEdit, Ui};
use serde_json::Value as Json;

pub(super) fn commit_web_folder(
    props: &mut PropertiesState,
    slide_id: &str,
    object_id: &str,
    current: &coursecraft_course::WebSource,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    let path = props.web_path.trim();
    if path.is_empty() {
        return;
    }
    let entry = props.web_entry.trim();
    let entry = if entry.is_empty() {
        coursecraft_course::WEB_DEFAULT_ENTRY
    } else {
        entry
    };
    let unchanged = matches!(
        current,
        coursecraft_course::WebSource::Folder { path: old_path, entry: old_entry }
            if old_path == path && old_entry == entry
    );
    if unchanged {
        return;
    }
    *action_to_run = Some((
        "object.set_web_source",
        serde_json::json!({
            "slide": slide_id,
            "object": object_id,
            "source": { "type": "folder", "path": path, "entry": entry },
        }),
    ));
}

pub(super) struct ImagePropTarget<'a> {
    pub(super) kind: &'a coursecraft_course::ObjectKind,
    pub(super) src: &'a str,
    pub(super) alt: &'a str,
    pub(super) slide_id: &'a str,
    pub(super) obj_id: &'a str,
    /// The object has a crop stored in the course (or active state).
    pub(super) has_crop: bool,
    /// The canvas is cropping this object right now.
    pub(super) cropping: bool,
    /// The picture file is loaded, so crop mode can show it.
    pub(super) can_crop: bool,
    pub(super) base_shape: Option<ShapeKind>,
    /// The picture's brightness, contrast and recolour, if set.
    pub(super) adjust: Option<&'a coursecraft_course::PictureAdjust>,
    /// The picture's reflection and soft edge, if set.
    pub(super) reflection: Option<&'a coursecraft_course::Reflection>,
    pub(super) soft_edge: Option<f32>,
    pub(super) effect_3d: Option<&'a coursecraft_course::Effect3d>,
    pub(super) state_ctx: Option<&'a StateEditCtx<'a>>,
    pub(super) media_names: &'a [String],
}

#[allow(clippy::too_many_arguments)]
fn image_shape_label(shape: Option<ShapeKind>) -> &'static str {
    match shape {
        None | Some(ShapeKind::Rectangle) => tl!("Rectangle"),
        Some(ShapeKind::RoundedRectangle) => tl!("Rounded rectangle"),
        Some(ShapeKind::Ellipse) => tl!("Ellipse"),
        Some(ShapeKind::Triangle) => tl!("Triangle"),
        Some(ShapeKind::Diamond) => tl!("Diamond"),
        Some(ShapeKind::Star5) => tl!("Star"),
        Some(ShapeKind::Pentagon) => tl!("Pentagon"),
        Some(ShapeKind::Hexagon) => tl!("Hexagon"),
        Some(ShapeKind::ArrowRight) => tl!("Right arrow"),
        Some(_) => tl!("Shape"),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn show_image_properties(
    ui: &mut Ui,
    props: &mut PropertiesState,
    target: ImagePropTarget<'_>,
    pending_image_pick: &mut Option<crate::PendingImagePick>,
    replace_image_requested: &mut bool,
    reset_natural_size_src: &mut Option<String>,
    suggest_alt_requested: &mut bool,
    crop_action: &mut CropAction,
    actions: &mut Vec<(&'static str, Json)>,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    let state_ctx = target.state_ctx;
    if let Some(ctx) = state_ctx {
        let src_overridden = ctx.state.src.is_some();
        let display_src = ctx
            .state
            .src
            .as_deref()
            .unwrap_or_else(|| tl!("Same as normal"));
        inspector_row_state(
            ui,
            "Image",
            state_ctx,
            src_overridden,
            "Image",
            serde_json::json!({ "src": null }),
            actions,
            |ui| {
                ui.label(display_src);
            },
        );
        inspector_row(ui, "", |ui| {
            if ui.button(tl!("Choose image…")).clicked() {
                *pending_image_pick = Some(crate::PendingImagePick::StateImage {
                    slide: ctx.slide_id.to_owned(),
                    object: ctx.object_id.to_owned(),
                    state: ctx.state_name.to_owned(),
                });
                *replace_image_requested = true;
            }
            ui.menu_button(tl!("From project…"), |ui| {
                let images: Vec<&String> = target
                    .media_names
                    .iter()
                    .filter(|n| coursecraft_course::is_image_src(n))
                    .collect();
                if images.is_empty() {
                    ui.label(tl!("No images in project"));
                } else {
                    for name in images {
                        let selected = ctx.state.src.as_deref() == Some(name.as_str());
                        if ui.selectable_label(selected, name).clicked() {
                            actions
                                .push(patch_state_action(ctx, serde_json::json!({ "src": name })));
                            ui.close();
                        }
                    }
                }
            });
        });
        if src_overridden {
            inspector_row(ui, "", |ui| {
                if ui.button(tl!("Clear")).clicked() {
                    actions.push(patch_state_action(ctx, serde_json::json!({ "src": null })));
                }
            });
        }
    } else {
        inspector_row(ui, "Src", |ui| {
            ui.label(target.src);
        });
        inspector_row(ui, "", |ui| {
            if ui.button(tl!("Replace image…")).clicked() {
                *replace_image_requested = true;
            }
        });
    }
    ui.add_enabled_ui(state_ctx.is_none(), |ui| {
        inspector_row(ui, "", |ui| {
            if ui.button(tl!("Reset to natural size")).clicked() {
                *reset_natural_size_src = Some(target.src.to_owned());
            }
        });
        inspector_row(ui, "Alt", |ui| {
            let rem_w = (ui.available_width() - 76.0).max(30.0);
            let r = ui.add_sized(
                [rem_w, coursecraft_render::CONTROL_COMPACT],
                TextEdit::singleline(&mut props.image_alt).id_salt("prop_image_alt"),
            );
            if ui.button(tl!("Suggest")).clicked() {
                *suggest_alt_requested = true;
            }
            if is_committed(&r, ui) && props.image_alt != target.alt {
                let kind = patch_object_kind(target.kind, |map| {
                    map.insert("alt".into(), serde_json::json!(props.image_alt.trim()));
                });
                *action_to_run = Some((
                    "object.update",
                    serde_json::json!({
                        "slide": target.slide_id,
                        "object": target.obj_id,
                        "kind": kind,
                    }),
                ));
            }
        });
    })
    .response
    .on_disabled_hover_text(crate::STATE_LOCK_TOOLTIP);

    if state_ctx.is_none() {
        crate::picture_style::adjust_rows(
            ui,
            target.slide_id,
            target.obj_id,
            target.adjust,
            actions,
        );
        crate::picture_style::effect_rows(
            ui,
            target.slide_id,
            target.obj_id,
            target.reflection,
            target.soft_edge,
            "image.set_style",
            actions,
        );
        crate::effect_3d_ui::rows(
            ui,
            target.slide_id,
            target.obj_id,
            target.effect_3d,
            "image.set_style",
            actions,
        );
    }

    *crop_action = show_crop_row(
        ui,
        target.has_crop,
        target.cropping,
        target.can_crop,
        state_ctx,
        actions,
    );

    image_shape_row(
        ui,
        target.slide_id,
        target.obj_id,
        target.kind,
        target.base_shape,
        state_ctx,
        actions,
        action_to_run,
    );
}

/// Picture shape selector row, shared by the Format inspector and the Shape Style panel.
#[allow(clippy::too_many_arguments)]
pub(crate) fn image_shape_row(
    ui: &mut Ui,
    slide_id: &str,
    obj_id: &str,
    kind: &ObjectKind,
    base_shape: Option<ShapeKind>,
    state_ctx: Option<&StateEditCtx<'_>>,
    actions: &mut Vec<(&'static str, Json)>,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    let eff_shape = match state_ctx {
        Some(ctx) if ctx.state.clear_image_shape => None,
        Some(ctx) if ctx.state.image_shape.is_some() => ctx.state.image_shape,
        _ => base_shape,
    };
    let shape_overridden =
        state_ctx.is_some_and(|ctx| ctx.state.image_shape.is_some() || ctx.state.clear_image_shape);
    let mut shape_state_action = None;
    inspector_row_state(
        ui,
        "Image shape",
        state_ctx,
        shape_overridden,
        "Image shape",
        serde_json::json!({ "image_shape": null, "clear_image_shape": false }),
        actions,
        |ui| {
            let rem_w = ui.available_width().max(30.0);
            crate::widgets::styled_combo(ui, "prop_image_shape", rem_w)
                .selected_text(image_shape_label(eff_shape))
                .show_ui(ui, |ui| {
                    let choices: [(Option<ShapeKind>, &str); 9] = [
                        (None, tl!("Rectangle")),
                        (Some(ShapeKind::RoundedRectangle), tl!("Rounded rectangle")),
                        (Some(ShapeKind::Ellipse), tl!("Ellipse")),
                        (Some(ShapeKind::Triangle), tl!("Triangle")),
                        (Some(ShapeKind::Diamond), tl!("Diamond")),
                        (Some(ShapeKind::Star5), tl!("Star")),
                        (Some(ShapeKind::Pentagon), tl!("Pentagon")),
                        (Some(ShapeKind::Hexagon), tl!("Hexagon")),
                        (Some(ShapeKind::ArrowRight), tl!("Right arrow")),
                    ];
                    for (choice, label) in choices {
                        let selected = eff_shape == choice;
                        if ui.selectable_label(selected, label).clicked() && !selected {
                            if let Some(ctx) = state_ctx {
                                let patch = match choice {
                                    Some(shape_kind) => serde_json::json!({ "image_shape": shape_kind }),
                                    None if base_shape.is_some() => {
                                        serde_json::json!({ "clear_image_shape": true })
                                    }
                                    None => {
                                        serde_json::json!({ "image_shape": null, "clear_image_shape": false })
                                    }
                                };
                                shape_state_action = Some(patch_state_action(ctx, patch));
                            } else {
                                let next_kind = patch_object_kind(kind, |map| match choice {
                                    Some(shape_kind) => {
                                        map.insert("shape".into(), serde_json::json!(shape_kind));
                                    }
                                    None => {
                                        map.remove("shape");
                                    }
                                });
                                *action_to_run = Some((
                                    "object.update",
                                    serde_json::json!({
                                        "slide": slide_id,
                                        "object": obj_id,
                                        "kind": next_kind,
                                    }),
                                ));
                            }
                        }
                    }
                });
        },
    );
    if let Some(act) = shape_state_action {
        actions.push(act);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn show_captions_row(
    ui: &mut Ui,
    props: &PropertiesState,
    slide_id: &str,
    obj_id: &str,
    captions: &Option<String>,
    can_generate: bool,
    edit_requested: &mut bool,
    pick_requested: &mut bool,
    generate_requested: &mut bool,
    action: &mut Option<(&'static str, Json)>,
) {
    let label = if props.media_captions.is_empty() {
        tl!("None").to_owned()
    } else {
        props.media_captions.clone()
    };
    // Wrapped, so a long file name can't push the buttons off the panel.
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        if ui.button(tl!("Edit…")).clicked() {
            *edit_requested = true;
        }
        if ui.button(tl!("Choose…")).clicked() {
            *pick_requested = true;
        }
        if can_generate && ui.button(tl!("Generate…")).clicked() {
            *generate_requested = true;
        }
        if captions.is_some() && ui.button(tl!("Clear")).clicked() {
            *action = Some((
                "object.set_captions",
                serde_json::json!({
                    "slide": slide_id,
                    "object": obj_id,
                    "captions": null,
                }),
            ));
        }
    });
}

pub(crate) fn handle_image_actions(
    editor: &mut Editor,
    replace_image_requested: bool,
    replace_audio_requested: bool,
    replace_video_requested: bool,
    pick_captions_requested: bool,
    reset_natural_size_src: Option<String>,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    if std::mem::take(&mut editor.ui.properties.pick_picture_fill)
        && let Some(object) = editor.selection.object.clone()
    {
        editor.pending_image_pick = Some(crate::PendingImagePick::PictureFill {
            slide: editor.selection.slide.clone(),
            object,
        });
        editor.request(crate::EditorRequest::PickImage);
    }
    if replace_image_requested {
        if editor.pending_image_pick.is_none() {
            editor.pending_image_pick = editor
                .selection
                .object
                .clone()
                .map(crate::PendingImagePick::ReplaceObject);
        }
        editor.request(crate::EditorRequest::PickImage);
    }
    if replace_audio_requested {
        editor.pending_image_pick = editor
            .selection
            .object
            .clone()
            .map(crate::PendingImagePick::ReplaceObject);
        editor.request(crate::EditorRequest::PickAudio);
    }
    if replace_video_requested {
        editor.pending_image_pick = editor
            .selection
            .object
            .clone()
            .map(crate::PendingImagePick::ReplaceObject);
        editor.request(crate::EditorRequest::PickVideo);
    }
    if pick_captions_requested {
        editor.pending_image_pick = editor
            .selection
            .object
            .clone()
            .map(crate::PendingImagePick::ReplaceObject);
        editor.request(crate::EditorRequest::PickCaptions);
    }
    if let Some(src) = reset_natural_size_src
        && let Some((w, h)) = editor.natural_image_size(&src)
        && let Some(ref obj_id) = editor.selection.object
        && let Some(slide) = editor.session.course.slide(&editor.selection.slide)
        && let Some((obj, _)) = slide.object(obj_id)
    {
        actions_to_run.push((
            "object.set_frame",
            serde_json::json!({
                "slide": slide.id,
                "object": obj.id,
                "frame": {
                    "x": obj.frame.x,
                    "y": obj.frame.y,
                    "w": w,
                    "h": h,
                },
            }),
        ));
    }
}

/// Parse a clip time typed in the inspector: `ss`, `m:ss`, `m:ss.t` or
/// `h:mm:ss`, all as whole seconds except the optional tenths/fractions.
/// Returns milliseconds, or `None` for text that is not a time.
pub(crate) fn parse_clip_time(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let segments: Vec<&str> = text.split(':').collect();
    if segments.len() > 3 {
        return None;
    }
    let mut total_ms: u64 = 0;
    for (index, segment) in segments.iter().enumerate() {
        if segment.is_empty() {
            return None;
        }
        let last = index + 1 == segments.len();
        if last {
            let (seconds, millis) = match segment.split_once('.') {
                Some((whole, fraction)) => {
                    if whole.is_empty()
                        || fraction.is_empty()
                        || fraction.len() > 3
                        || !whole.bytes().all(|b| b.is_ascii_digit())
                        || !fraction.bytes().all(|b| b.is_ascii_digit())
                    {
                        return None;
                    }
                    let seconds: u64 = whole.parse().ok()?;
                    let frac_len = u32::try_from(fraction.len()).ok()?;
                    let fraction: u64 = fraction.parse().ok()?;
                    let scale = 10u64.checked_pow(frac_len)?;
                    (seconds, fraction.checked_mul(1000)? / scale)
                }
                None => {
                    if !segment.bytes().all(|b| b.is_ascii_digit()) {
                        return None;
                    }
                    (segment.parse().ok()?, 0)
                }
            };
            if segments.len() > 1 && seconds >= 60 {
                return None;
            }
            total_ms = total_ms
                .checked_add(seconds.checked_mul(1000)?)?
                .checked_add(millis)?;
        } else {
            if !segment.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let value: u64 = segment.parse().ok()?;
            // Minutes inside `h:mm:ss` must be under an hour.
            if index > 0 && value >= 60 {
                return None;
            }
            let remaining = u32::try_from(segments.len() - 1 - index).ok()?;
            let factor = 60u64.checked_pow(remaining)?;
            total_ms = total_ms.checked_add(value.checked_mul(1000)?.checked_mul(factor)?)?;
        }
    }
    Some(total_ms)
}

/// Format milliseconds as `m:ss.t` (`0:00.0`), the inspector's trim style.
#[must_use]
pub(crate) fn format_clip_time(ms: u64) -> String {
    let total_seconds = ms / 1000;
    let tenths = (ms % 1000) / 100;
    let minutes = total_seconds / 60;
    let seconds = total_seconds % 60;
    format!("{minutes}:{seconds:02}.{tenths}")
}

/// The inspector's Volume row for an audio or video object.
pub(crate) fn show_media_volume_row(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    object_id: &str,
    volume: f32,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    inspector_row(ui, "Volume", |ui| {
        let response = add_inspector_slider(
            ui,
            egui::Slider::new(&mut props.media_volume, 0.0..=100.0)
                .suffix("%")
                .max_decimals(0),
        );
        props.media_volume_rect = Some(response.rect);
        let enter = response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if response.drag_stopped() || response.lost_focus() || enter {
            let new_volume = (props.media_volume / 100.0).clamp(0.0, 1.0);
            props.media_volume = new_volume * 100.0;
            if (new_volume - volume).abs() > 0.001 {
                *action_to_run = Some((
                    "object.set_media",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "volume": new_volume,
                    }),
                ));
            }
        }
    });
}

/// The inspector's Trim rows: "Trim start" and "Trim end" plus a Reset button.
pub(crate) fn show_media_trim_row(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    object_id: &str,
    trim: Option<Trim>,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    let mut commit = false;
    inspector_row(ui, "Trim start", |ui| {
        let rem_w = ui.available_width().max(30.0);
        let start = ui.add_sized(
            [rem_w, coursecraft_render::CONTROL_COMPACT],
            TextEdit::singleline(&mut props.media_trim_start)
                .id_salt("prop_media_trim_start")
                .hint_text("0:00.0"),
        );
        props.media_trim_start_rect = Some(start.rect);
        commit |= is_committed(&start, ui);
    });
    inspector_row(ui, "Trim end", |ui| {
        let rem_w = ui.available_width().max(30.0);
        let end = ui.add_sized(
            [rem_w, coursecraft_render::CONTROL_COMPACT],
            TextEdit::singleline(&mut props.media_trim_end)
                .id_salt("prop_media_trim_end")
                .hint_text(tl!("end")),
        );
        props.media_trim_end_rect = Some(end.rect);
        commit |= is_committed(&end, ui);
    });
    let p = coursecraft_render::palette(ui.ctx());
    if trim.is_some() && ui.button(tl!("Reset")).clicked() {
        *action_to_run = Some((
            "object.set_media",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "trim": Json::Null,
            }),
        ));
        return;
    }
    let parsed_start = parse_clip_time(&props.media_trim_start);
    let parsed_end = if props.media_trim_end.trim().is_empty() {
        Some(None)
    } else {
        parse_clip_time(&props.media_trim_end).map(Some)
    };
    if parsed_start.is_none() || parsed_end.is_none() {
        ui.colored_label(p.danger, tl!("Use m:ss.t"));
    } else if commit && let (Some(start_ms), Some(end_ms)) = (parsed_start, parsed_end) {
        *action_to_run = Some((
            "object.set_media",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "trim": { "start_ms": start_ms, "end_ms": end_ms },
            }),
        ));
    }
    ui.label(RichText::new(tl!("End empty = to the end of the file")).color(p.text_secondary));
}

fn media_compression_label(compression: Option<MediaCompression>) -> &'static str {
    match compression {
        None => tl!("Course setting"),
        Some(MediaCompression::Original) => tl!("Original"),
        Some(MediaCompression::High) => tl!("High"),
        Some(MediaCompression::Standard) => tl!("Standard"),
        Some(MediaCompression::Light) => tl!("Light"),
    }
}

/// JSON value passed to `object.set_media`'s `"compression"` parameter.
pub(crate) fn media_compression_param(compression: Option<MediaCompression>) -> Json {
    match compression {
        None => Json::Null,
        Some(MediaCompression::Original) => serde_json::json!("original"),
        Some(MediaCompression::High) => serde_json::json!("high"),
        Some(MediaCompression::Standard) => serde_json::json!("standard"),
        Some(MediaCompression::Light) => serde_json::json!("light"),
    }
}

/// The inspector's Compression row for pictures, audio, and video clips.
pub(crate) fn show_media_compression_row(
    ui: &mut Ui,
    slide_id: &str,
    object_id: &str,
    compression: Option<MediaCompression>,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    inspector_row(ui, "Compression", |ui| {
        let rem_w = ui.available_width().max(30.0);
        crate::widgets::styled_combo(
            ui,
            ui.scope_id()
                .with(("media_compression", slide_id, object_id)),
            rem_w,
        )
        .selected_text(media_compression_label(compression))
        .show_ui(ui, |ui| {
            let choices: [Option<MediaCompression>; 5] = [
                None,
                Some(MediaCompression::Original),
                Some(MediaCompression::High),
                Some(MediaCompression::Standard),
                Some(MediaCompression::Light),
            ];
            for choice in choices {
                let selected = compression == choice;
                if ui
                    .selectable_label(selected, media_compression_label(choice))
                    .clicked()
                    && !selected
                {
                    *action_to_run = Some((
                        "object.set_media",
                        serde_json::json!({
                            "slide": slide_id,
                            "object": object_id,
                            "compression": media_compression_param(choice),
                        }),
                    ));
                }
            }
        });
    });
}

pub(crate) fn video_controls_label(controls: VideoControls) -> &'static str {
    match controls {
        VideoControls::None => tl!("None"),
        VideoControls::OnHover => tl!("On hover"),
        VideoControls::Always => tl!("Always"),
    }
}

/// JSON value passed to `object.set_media`'s `"controls"` parameter.
pub(crate) fn video_controls_param(controls: VideoControls) -> &'static str {
    match controls {
        VideoControls::None => "none",
        VideoControls::OnHover => "on_hover",
        VideoControls::Always => "always",
    }
}

/// The inspector's Player controls row for video clips.
pub(crate) fn show_video_controls_row(
    ui: &mut Ui,
    slide_id: &str,
    object_id: &str,
    controls: VideoControls,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    inspector_row(ui, "Player controls", |ui| {
        let rem_w = ui.available_width().max(30.0);
        crate::widgets::styled_combo(
            ui,
            ui.scope_id().with(("video_controls", slide_id, object_id)),
            rem_w,
        )
        .selected_text(video_controls_label(controls))
        .show_ui(ui, |ui| {
            let choices = [
                VideoControls::None,
                VideoControls::OnHover,
                VideoControls::Always,
            ];
            for choice in choices {
                let selected = controls == choice;
                if ui
                    .selectable_label(selected, video_controls_label(choice))
                    .clicked()
                    && !selected
                {
                    *action_to_run = Some((
                        "object.set_media",
                        serde_json::json!({
                            "slide": slide_id,
                            "object": object_id,
                            "controls": video_controls_param(choice),
                        }),
                    ));
                }
            }
        });
    });
}

/// Reusable Fade in / Fade out rows (0.0 to 30.0 s) for Audio and Video.
pub(crate) fn show_media_fade_rows(
    ui: &mut Ui,
    fade_in_ms: u64,
    fade_out_ms: u64,
    slide_id: &str,
    object_id: &str,
    actions: &mut Vec<(&'static str, Json)>,
) {
    #[allow(clippy::cast_precision_loss)]
    let fade_in_s = fade_in_ms as f64 / 1000.0;
    inspector_row(ui, "Fade in", |ui| {
        let id = ui.scope_id().with(("media_fade_in", slide_id, object_id));
        let (_, committed) = ui
            .allocate_ui_with_layout(
                egui::vec2(
                    ui.available_width().max(30.0),
                    coursecraft_render::CONTROL_COMPACT,
                ),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    crate::grid_panel::committed_drag(ui, id, fade_in_s, |d| {
                        d.speed(0.1).range(0.0..=30.0).suffix(" s").max_decimals(1)
                    })
                },
            )
            .inner;
        if let Some(new_s) = committed
            && new_s.is_finite()
        {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let new_ms = (new_s.clamp(0.0, 30.0) * 1000.0).round() as u64;
            if new_ms != fade_in_ms {
                actions.push((
                    "object.set_media",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "fade_in_ms": new_ms,
                    }),
                ));
            }
        }
    });

    #[allow(clippy::cast_precision_loss)]
    let fade_out_s = fade_out_ms as f64 / 1000.0;
    inspector_row(ui, "Fade out", |ui| {
        let id = ui.scope_id().with(("media_fade_out", slide_id, object_id));
        let (_, committed) = ui
            .allocate_ui_with_layout(
                egui::vec2(
                    ui.available_width().max(30.0),
                    coursecraft_render::CONTROL_COMPACT,
                ),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    crate::grid_panel::committed_drag(ui, id, fade_out_s, |d| {
                        d.speed(0.1).range(0.0..=30.0).suffix(" s").max_decimals(1)
                    })
                },
            )
            .inner;
        if let Some(new_s) = committed
            && new_s.is_finite()
        {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let new_ms = (new_s.clamp(0.0, 30.0) * 1000.0).round() as u64;
            if new_ms != fade_out_ms {
                actions.push((
                    "object.set_media",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "fade_out_ms": new_ms,
                    }),
                ));
            }
        }
    });
}

/// Reusable Loop checkbox row for Audio objects.
pub(crate) fn show_audio_loop_row(
    ui: &mut Ui,
    loop_playback: bool,
    slide_id: &str,
    object_id: &str,
    actions: &mut Vec<(&'static str, Json)>,
) {
    inspector_row(ui, "Loop", |ui| {
        let mut value = loop_playback;
        if ui.checkbox(&mut value, "").changed() {
            actions.push((
                "object.set_media",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "loop": value,
                }),
            ));
        }
    });
}

/// Reusable Left / Top / Right / Bottom numeric crop percentages (0–95%) and
/// Reset crop button for Picture objects.
pub(crate) fn show_picture_numeric_crop_rows(
    ui: &mut Ui,
    obj: &Object,
    slide_id: &str,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let crop = match &obj.kind {
        ObjectKind::Image { crop, .. } => *crop,
        _ => return,
    };
    let current = crop.unwrap_or(CropRect {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    });
    let safe_pct = |v: f32| {
        if v.is_finite() {
            v.clamp(0.0, 95.0)
        } else {
            0.0
        }
    };
    let mut left_pct = safe_pct(current.x * 100.0);
    let mut top_pct = safe_pct(current.y * 100.0);
    let mut right_pct = safe_pct((1.0 - current.x - current.w) * 100.0);
    let mut bottom_pct = safe_pct((1.0 - current.y - current.h) * 100.0);

    let mut changed = false;
    let obj_id = obj.id.as_str();
    let mut crop_field = |label: &'static str, key: &'static str, val: &mut f32| {
        inspector_row(ui, label, |ui| {
            let id = ui.scope_id().with(("picture_crop", slide_id, obj_id, key));
            let (_, committed) = ui
                .allocate_ui_with_layout(
                    egui::vec2(
                        ui.available_width().max(30.0),
                        coursecraft_render::CONTROL_COMPACT,
                    ),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        crate::grid_panel::committed_drag(ui, id, *val, |d| {
                            d.speed(0.5).range(0.0..=95.0).suffix("%").max_decimals(1)
                        })
                    },
                )
                .inner;
            if let Some(new_val) = committed
                && new_val.is_finite()
            {
                *val = new_val.clamp(0.0, 95.0);
                changed = true;
            }
        });
    };
    crop_field("Crop left", "left", &mut left_pct);
    crop_field("Crop top", "top", &mut top_pct);
    crop_field("Crop right", "right", &mut right_pct);
    crop_field("Crop bottom", "bottom", &mut bottom_pct);

    let frame_rect = egui::Rect::from_min_size(
        egui::pos2(obj.frame.x, obj.frame.y),
        egui::vec2(obj.frame.w, obj.frame.h),
    );
    let session = crate::crop::CropEdit::new(
        crop.map(crate::crop::CropEdit::model_rect),
        frame_rect,
        (1.0, 1.0),
    );

    if changed
        && left_pct.is_finite()
        && top_pct.is_finite()
        && right_pct.is_finite()
        && bottom_pct.is_finite()
    {
        // Keep at least 5% kept width/height so the crop stays valid.
        let x = (left_pct / 100.0_f32).clamp(0.0, 0.95);
        let y = (top_pct / 100.0_f32).clamp(0.0, 0.95);
        let right = (right_pct / 100.0_f32).clamp(0.0, (0.95 - x).max(0.0));
        let bottom = (bottom_pct / 100.0_f32).clamp(0.0, (0.95 - y).max(0.0));
        let w = (1.0_f32 - x - right).clamp(0.05, (1.0 - x).max(0.05));
        let h = (1.0_f32 - y - bottom).clamp(0.05, (1.0 - y).max(0.05));
        let new_crop = CropRect { x, y, w, h };
        if crate::crop::valid_crop(crate::crop::CropEdit::model_rect(new_crop)) {
            let new_frame = session.as_ref().map(|s| {
                let full = s.full_rect();
                Rect {
                    x: full.min.x + x * full.width(),
                    y: full.min.y + y * full.height(),
                    w: w * full.width(),
                    h: h * full.height(),
                }
            });
            let mut params = serde_json::json!({
                "slide": slide_id,
                "object": obj.id,
                "crop": new_crop,
            });
            if let Some(frame) = new_frame
                && let Some(map) = params.as_object_mut()
            {
                map.insert("frame".into(), serde_json::json!(frame));
            }
            actions.push(("object.set_crop", params));
        }
    }

    if crop.is_some() {
        inspector_row(ui, "", |ui| {
            if ui.button(tl!("Reset crop")).clicked() {
                let mut params = serde_json::json!({
                    "slide": slide_id,
                    "object": obj.id,
                    "crop": Json::Null,
                });
                if let Some(s) = &session {
                    let full = s.full_rect();
                    let frame = Rect {
                        x: full.min.x,
                        y: full.min.y,
                        w: full.width(),
                        h: full.height(),
                    };
                    if let Some(map) = params.as_object_mut() {
                        map.insert("frame".into(), serde_json::json!(frame));
                    }
                }
                actions.push(("object.set_crop", params));
            }
        });
    }
}

/// What the inspector's Crop row can ask the editor to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CropAction {
    None,
    Start,
    Reset,
    Apply,
    Cancel,
}

/// The inspector's Crop row: opens crop mode, clears the crop, and shows
/// Apply/Cancel while the canvas is cropping.
pub(crate) fn show_crop_row(
    ui: &mut Ui,
    has_crop: bool,
    cropping: bool,
    can_crop: bool,
    state_ctx: Option<&StateEditCtx<'_>>,
    actions: &mut Vec<(&'static str, Json)>,
) -> CropAction {
    let mut action = CropAction::None;
    let crop_overridden =
        state_ctx.is_some_and(|ctx| ctx.state.crop.is_some() || ctx.state.clear_crop);
    inspector_row_state(
        ui,
        "Crop",
        state_ctx,
        crop_overridden,
        "Crop",
        serde_json::json!({ "crop": null, "clear_crop": false }),
        actions,
        |ui| {
            if cropping {
                if ui.button(tl!("Apply")).clicked() {
                    action = CropAction::Apply;
                }
                if ui.button(tl!("Cancel")).clicked() {
                    action = CropAction::Cancel;
                }
                return;
            }
            ui.add_enabled_ui(can_crop, |ui| {
                let crop = ui.button(tl!("Crop"));
                let crop = if can_crop {
                    crop
                } else {
                    crop.on_disabled_hover_text(tl!("Load the image file first"))
                };
                if crop.clicked() {
                    action = CropAction::Start;
                }
            });
            if has_crop && ui.button(tl!("Reset")).clicked() {
                action = CropAction::Reset;
            }
        },
    );
    action
}

/// Whether the media cache holds a decoded texture for `src`.
pub(crate) fn is_loaded_image(cache: &coursecraft_render::MediaCache, src: &str) -> bool {
    cache.is_loaded_image(src)
}

/// Run `add` greyed out with the locked tooltip while the object is locked.
fn gated_locked(ui: &mut Ui, locked: bool, add: impl FnOnce(&mut Ui)) {
    if locked {
        ui.add_enabled_ui(false, add)
            .response
            .on_disabled_hover_text(tl!(crate::size_panel::LOCKED_TOOLTIP));
    } else {
        add(ui);
    }
}

/// Like `gated_locked`, and also greyed out in Edit-State Mode (the row sets a shared field).
pub(super) fn gated_locked_or_state(
    ui: &mut Ui,
    locked: bool,
    editing_state: bool,
    add: impl FnOnce(&mut Ui),
) {
    if editing_state {
        ui.add_enabled_ui(false, add)
            .response
            .on_disabled_hover_text(tl!(crate::STATE_LOCK_TOOLTIP));
    } else {
        gated_locked(ui, locked, add);
    }
}

/// What the Picture section's More… rows need from the editor.
pub(super) struct PictureMore<'a> {
    pub(super) obj: &'a Object,
    pub(super) slide_id: &'a str,
    pub(super) slide_size: coursecraft_course::Size,
    /// The picture's original size (natural size narrowed by its crop), once loaded.
    pub(super) original: Option<(f32, f32)>,
    /// Edit-State Mode is on: the rows change the base object, so they are drawn disabled.
    pub(super) editing_state: bool,
}

/// Picture › More…: Scale %, Reset to original size, numeric crop and Compression.
pub(super) fn show_picture_more_rows(
    ui: &mut Ui,
    more: &PictureMore<'_>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    use crate::size_panel::{SCALE_RANGE, reset_frame, scale_base, scale_percent, scaled_frame};
    let PictureMore {
        obj,
        slide_id,
        slide_size,
        original,
        editing_state,
    } = *more;
    let ObjectKind::Image { compression, .. } = &obj.kind else {
        return;
    };
    let frame = obj.frame;
    let locked = obj.locked;
    let base_id = egui::Id::unique("properties_picture_scale_base");
    let stored = ui.data(|d| d.get_temp::<(String, f32, f32, f32, f32)>(base_id));
    let base = match original {
        Some(o) => o,
        None => scale_base(stored.as_ref(), &obj.id, (frame.w, frame.h)),
    };
    ui.data_mut(|d| {
        d.insert_temp(base_id, (obj.id.clone(), base.0, base.1, frame.w, frame.h));
    });
    let set_frame = |new_frame: Rect| {
        (
            "object.set_frame",
            serde_json::json!({ "slide": slide_id, "object": obj.id, "frame": new_frame }),
        )
    };
    let keep_base = |ui: &Ui, new: Rect| {
        ui.data_mut(|d| {
            d.insert_temp(base_id, (obj.id.clone(), base.0, base.1, new.w, new.h));
        });
    };
    let scale_row = |ui: &mut Ui,
                     actions: &mut Vec<(&'static str, Json)>,
                     label: &'static str,
                     id: &'static str,
                     width: bool| {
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
                |pct| set_frame(scaled_frame(frame, base, pct, width, false)),
            ) {
                if let Some(f) = cmd
                    .1
                    .get("frame")
                    .and_then(|v| serde_json::from_value::<Rect>(v.clone()).ok())
                {
                    keep_base(ui, f);
                }
                actions.push(cmd);
            }
        });
    };

    ui.add_enabled_ui(!editing_state, |ui| {
        gated_locked(ui, locked, |ui| {
            scale_row(
                ui,
                actions,
                "Scale width",
                "properties_picture_scale_w",
                true,
            );
            scale_row(
                ui,
                actions,
                "Scale height",
                "properties_picture_scale_h",
                false,
            );
            inspector_row(ui, "", |ui| {
                let mut button = ui.add_enabled(
                    original.is_some(),
                    egui::Button::new(tl!("Reset to original size")),
                );
                if original.is_none() && !locked {
                    button = button.on_disabled_hover_text(tl!(
                        "The picture's original size is not known until the picture has loaded."
                    ));
                }
                if button.clicked()
                    && let Some(o) = original
                {
                    #[allow(clippy::cast_precision_loss)]
                    let slide = (slide_size.w as f32, slide_size.h as f32);
                    actions.push(set_frame(reset_frame(frame, o, slide)));
                }
            });
        });
    })
    .response
    .on_disabled_hover_text(tl!(crate::STATE_LOCK_TOOLTIP));
    ui.add_enabled_ui(!editing_state, |ui| {
        gated_locked(ui, locked, |ui| {
            show_picture_numeric_crop_rows(ui, obj, slide_id, actions);
        });
    });

    let mut single: Option<(&'static str, Json)> = None;
    gated_locked(ui, locked, |ui| {
        show_media_compression_row(ui, slide_id, &obj.id, *compression, &mut single);
    });
    actions.extend(single);
}

/// Video › More…: Fade in/out, Trim and Compression.
pub(super) fn show_video_more_rows(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    obj: &Object,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let ObjectKind::Video {
        fade_in_ms,
        fade_out_ms,
        trim,
        compression,
        ..
    } = &obj.kind
    else {
        return;
    };
    let mut single: Option<(&'static str, Json)> = None;
    show_media_fade_rows(ui, *fade_in_ms, *fade_out_ms, slide_id, &obj.id, actions);
    show_media_trim_row(ui, props, slide_id, &obj.id, *trim, &mut single);
    actions.extend(single.take());
    show_media_compression_row(ui, slide_id, &obj.id, *compression, &mut single);
    actions.extend(single);
}

/// Audio › More…: Fade in/out, Loop, Trim and Compression.
pub(super) fn show_audio_more_rows(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    obj: &Object,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let ObjectKind::Audio {
        fade_in_ms,
        fade_out_ms,
        loop_playback,
        trim,
        compression,
        ..
    } = &obj.kind
    else {
        return;
    };
    let mut single: Option<(&'static str, Json)> = None;
    show_media_fade_rows(ui, *fade_in_ms, *fade_out_ms, slide_id, &obj.id, actions);
    show_audio_loop_row(ui, *loop_playback, slide_id, &obj.id, actions);
    show_media_trim_row(ui, props, slide_id, &obj.id, *trim, &mut single);
    actions.extend(single.take());
    show_media_compression_row(ui, slide_id, &obj.id, *compression, &mut single);
    actions.extend(single);
}
