use super::{
    PropertiesState, StateEditCtx, add_inspector_slider, inspector_row, inspector_row_state,
    is_committed, patch_object_kind, patch_state_action,
};
use crate::Editor;
use coursecraft_course::{MediaCompression, ShapeKind, Trim};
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

    let eff_shape = match state_ctx {
        Some(ctx) if ctx.state.clear_image_shape => None,
        Some(ctx) if ctx.state.image_shape.is_some() => ctx.state.image_shape,
        _ => target.base_shape,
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
                                    Some(kind) => serde_json::json!({ "image_shape": kind }),
                                    None if target.base_shape.is_some() => {
                                        serde_json::json!({ "clear_image_shape": true })
                                    }
                                    None => {
                                        serde_json::json!({ "image_shape": null, "clear_image_shape": false })
                                    }
                                };
                                shape_state_action = Some(patch_state_action(ctx, patch));
                            } else {
                                let kind = patch_object_kind(target.kind, |map| match choice {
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
                                        "slide": target.slide_id,
                                        "object": target.obj_id,
                                        "kind": kind,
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
pub(super) fn show_captions_row(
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

pub(super) fn handle_image_actions(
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
pub(super) fn show_media_volume_row(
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
pub(super) fn show_media_trim_row(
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

/// The inspector's Compression row for audio and video clips.
pub(super) fn show_media_compression_row(
    ui: &mut Ui,
    slide_id: &str,
    object_id: &str,
    compression: Option<MediaCompression>,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    inspector_row(ui, "Compression", |ui| {
        let rem_w = ui.available_width().max(30.0);
        crate::widgets::styled_combo(ui, "prop_media_compression", rem_w)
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

/// What the inspector's Crop row can ask the editor to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CropAction {
    None,
    Start,
    Reset,
    Apply,
    Cancel,
}

/// The inspector's Crop row: opens crop mode, clears the crop, and shows
/// Apply/Cancel while the canvas is cropping.
pub(super) fn show_crop_row(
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
pub(super) fn is_loaded_image(cache: &coursecraft_render::MediaCache, src: &str) -> bool {
    cache.is_loaded_image(src)
}
