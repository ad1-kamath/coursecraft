use super::{
    PropertiesState, StateEditCtx, add_inspector_slider, inspector_row, inspector_row_state,
    is_committed, patch_object_kind, patch_state_action,
};
use crate::Editor;
use coursecraft_course::{
    ClipMap, CropRect, MAX_TRIM_MS, MediaCompression, MediaCut, Object, ObjectKind, Rect,
    ShapeKind, Trim, VideoControls,
};
use egui::{RichText, TextEdit, Ui};
use serde_json::Value as Json;

pub(super) fn commit_web_folder(
    props: &mut PropertiesState,
    slide_id: &str,
    object_id: &str,
    current: &coursecraft_course::WebSource,
    actions_to_run: &mut Vec<(&'static str, Json)>,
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
    actions_to_run.push((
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
    /// The picture's brightness, contrast and recolour, if set.
    pub(super) adjust: Option<&'a coursecraft_course::PictureAdjust>,
    pub(super) state_ctx: Option<&'a StateEditCtx<'a>>,
    pub(super) media_names: &'a [String],
    /// A locked picture cannot be reset or cropped.
    pub(super) locked: bool,
    pub(super) alt_translation: Option<crate::languages::PropertyTranslation>,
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
        inspector_row(ui, "File", |ui| {
            ui.label(target.src);
        });
        inspector_row(ui, "", |ui| {
            if ui.button(tl!("Replace image…")).clicked() {
                *replace_image_requested = true;
            }
        });
    }
    gated_locked(ui, target.locked, |ui| {
        inspector_row(ui, "", |ui| {
            if ui.button(tl!("Reset to natural size")).clicked() {
                *reset_natural_size_src = Some(target.src.to_owned());
            }
        });
    });
    ui.add_enabled_ui(state_ctx.is_none(), |ui| {
        inspector_row(ui, "Alt", |ui| {
            if target.alt_translation.is_none() && ui.button(tl!("Suggest")).clicked() {
                *suggest_alt_requested = true;
            }
        });
        match &target.alt_translation {
            Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
                crate::languages::show_needs_main_language_notice(ui);
            }
            Some(
                tr @ crate::languages::PropertyTranslation::Unit {
                    language,
                    unit_id,
                    value,
                    source,
                },
            ) => {
                let r = alt_field(ui, &mut props.image_alt, tr.hint().as_deref());
                if is_committed(&r, ui) && props.image_alt != *value {
                    actions.push(crate::languages::set_property_translation_action(
                        language,
                        unit_id,
                        source,
                        &props.image_alt,
                    ));
                }
            }
            None => {
                let r = alt_field(ui, &mut props.image_alt, None);
                if is_committed(&r, ui) && props.image_alt != target.alt {
                    let kind = patch_object_kind(target.kind, |map| {
                        map.insert("alt".into(), serde_json::json!(props.image_alt.trim()));
                    });
                    actions.push((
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
    })
    .response
    .on_disabled_hover_text(crate::tl!(crate::STATE_LOCK_TOOLTIP));

    if state_ctx.is_none() {
        crate::picture_style::adjust_rows(
            ui,
            target.slide_id,
            target.obj_id,
            target.adjust,
            actions,
        );
    }

    *crop_action = show_crop_row(
        ui,
        target.has_crop,
        target.cropping,
        target.can_crop,
        target.locked,
        state_ctx,
        actions,
    );
    // The picture's shape, frame and effects are rows of Object › Style › More….
}

/// Picture shape selector row, in Properties › Object › Style › More….
#[allow(clippy::too_many_arguments)]
pub(crate) fn image_shape_row(
    ui: &mut Ui,
    slide_id: &str,
    obj_id: &str,
    kind: &ObjectKind,
    base_shape: Option<ShapeKind>,
    state_ctx: Option<&StateEditCtx<'_>>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let eff_shape = match state_ctx {
        Some(ctx) if ctx.state.clear_image_shape => None,
        Some(ctx) if ctx.state.image_shape.is_some() => ctx.state.image_shape,
        _ => base_shape,
    };
    let shape_overridden =
        state_ctx.is_some_and(|ctx| ctx.state.image_shape.is_some() || ctx.state.clear_image_shape);
    let mut shape_state_action = None;
    let mut row_actions: Vec<(&'static str, Json)> = Vec::new();
    inspector_row_state(
        ui,
        "Image shape",
        state_ctx,
        shape_overridden,
        "Image shape",
        serde_json::json!({ "image_shape": null, "clear_image_shape": false }),
        actions,
        |ui| {
            let actions = &mut row_actions;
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
                                actions.push((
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
    actions.extend(row_actions);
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
    action: &mut Vec<(&'static str, Json)>,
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
            action.push((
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
        && let Some(natural) = editor.natural_image_size(&src)
        && let Some(ref obj_id) = editor.selection.object
        && let Some(slide) = editor.session.course.slide(&editor.selection.slide)
        && let Some((obj, _)) = slide.object(obj_id)
        && !obj.locked
        && let ObjectKind::Image { crop, .. } = &obj.kind
        && let Some(original) = super::size::original_size(natural, *crop)
    {
        #[allow(clippy::cast_precision_loss)]
        let slide_size = (
            editor.session.course.slide_size.w as f32,
            editor.session.course.slide_size.h as f32,
        );
        let state_session = editor
            .editing_custom_state()
            .filter(|s| s.slide_id == slide.id && s.object_id == obj.id)
            .cloned();
        let base_frame = match &state_session {
            Some(s) => obj.resolved_frame(&s.state_name),
            None => obj.frame,
        };
        let frame = super::size::reset_frame(base_frame, original, slide_size);
        match state_session {
            Some(s) => {
                actions_to_run.push((
                    "object.patch_state",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "name": s.state_name,
                        "patch": { "frame": frame },
                    }),
                ));
            }
            None => {
                actions_to_run.push((
                    "object.set_frame",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "frame": frame,
                    }),
                ));
            }
        }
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
    actions_to_run: &mut Vec<(&'static str, Json)>,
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
                actions_to_run.push((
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

/// The inspector's Trim rows: "Trim start" and "Trim end" plus a Reset trim button.
pub(crate) fn show_media_trim_row(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    object_id: &str,
    trim: Option<Trim>,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let mut commit = false;
    inspector_row(ui, "Trim start", |ui| {
        let rem_w = ui.available_width().max(30.0);
        let start = crate::widgets::text_field_sized(
            ui,
            [rem_w, coursecraft_render::CONTROL_COMPACT],
            TextEdit::singleline(&mut props.media_trim_start)
                .align(egui::Align2::LEFT_CENTER)
                .id_salt("prop_media_trim_start")
                .hint_text("0:00.0"),
        );
        props.media_trim_start_rect = Some(start.rect);
        commit |= is_committed(&start, ui);
    });
    inspector_row(ui, "Trim end", |ui| {
        let rem_w = ui.available_width().max(30.0);
        let end = crate::widgets::text_field_sized(
            ui,
            [rem_w, coursecraft_render::CONTROL_COMPACT],
            TextEdit::singleline(&mut props.media_trim_end)
                .align(egui::Align2::LEFT_CENTER)
                .id_salt("prop_media_trim_end")
                .hint_text(tl!("end")),
        );
        props.media_trim_end_rect = Some(end.rect);
        commit |= is_committed(&end, ui);
    });
    let p = coursecraft_render::palette(ui.ctx());
    if trim.is_some() && ui.button(tl!("Reset trim")).clicked() {
        actions_to_run.push((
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
        actions_to_run.push((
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

/// The inspector's Removed parts rows, under the Trim rows: one row per
/// removed part as it takes effect inside the trim window (the map's
/// removed parts, so a stored cut reaching outside the window shows
/// only its inside part and the rows add up to the new length), with
/// exact start/end fields (same `m:ss.t` format and commit rules as
/// Trim: nothing typed is ever lost), Restore per row, Restore all,
/// and the clip's new length through [`ClipMap`]. The row index is the
/// visible part's index, which `media.set_cut` resolves the same way.
/// With none the list is hidden and a short hint says how to cut on
/// the timeline.
/// What the Removed parts rows need from the caller.
pub(crate) struct MediaCutsRow<'a> {
    pub(crate) slide_id: &'a str,
    pub(crate) object_id: &'a str,
    pub(crate) trim: Option<Trim>,
    pub(crate) cuts: &'a [MediaCut],
    /// The author's playback rate.
    pub(crate) rate: f32,
    /// Probed file length in milliseconds, when known.
    pub(crate) file_ms: Option<u64>,
}

pub(crate) fn show_media_cuts_row(
    ui: &mut Ui,
    props: &mut PropertiesState,
    target: MediaCutsRow<'_>,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let MediaCutsRow {
        slide_id,
        object_id,
        trim,
        cuts,
        rate,
        file_ms,
    } = target;
    let p = coursecraft_render::palette(ui.ctx());
    let map = ClipMap::new(trim, cuts, file_ms).at_rate(rate);
    let visible: Vec<MediaCut> = map.removed_parts().to_vec();
    if visible.is_empty() {
        ui.label(
            RichText::new(tl!(
                "No removed parts. Use Split at playhead on the timeline, then Remove, to cut this clip."
            ))
            .color(p.text_secondary),
        );
        return;
    }
    ui.label(RichText::new(tl!("Removed parts")).color(p.text_secondary));
    props
        .media_cut_row_rects
        .retain(|(i, _)| *i < visible.len());
    let file_param = |params: &mut serde_json::Map<String, Json>| {
        if let Some(file_ms) = file_ms.filter(|ms| *ms <= MAX_TRIM_MS) {
            params.insert("file_duration_ms".to_owned(), serde_json::json!(file_ms));
        }
    };
    for (i, cut) in visible.iter().enumerate() {
        let edit = props
            .media_cut_edits
            .entry(i)
            .or_insert_with(|| (format_clip_time(cut.start_ms), format_clip_time(cut.end_ms)));
        let rect = inspector_row(ui, "", |ui| {
            let mut commit = false;
            ui.horizontal(|ui| {
                let field_w = ((ui.available_width() - 76.0) / 2.0).max(44.0);
                let start = crate::widgets::text_field_sized(
                    ui,
                    [field_w, coursecraft_render::CONTROL_COMPACT],
                    TextEdit::singleline(&mut edit.0)
                        .align(egui::Align2::LEFT_CENTER)
                        .id_salt(("prop_media_cut_start", i))
                        .hint_text("0:00.0"),
                );
                commit |= is_committed(&start, ui);
                let end = crate::widgets::text_field_sized(
                    ui,
                    [field_w, coursecraft_render::CONTROL_COMPACT],
                    TextEdit::singleline(&mut edit.1)
                        .align(egui::Align2::LEFT_CENTER)
                        .id_salt(("prop_media_cut_end", i))
                        .hint_text("0:00.0"),
                );
                commit |= is_committed(&end, ui);
                if ui.button(tl!("Restore")).clicked() {
                    let mut params = serde_json::Map::new();
                    params.insert("slide".to_owned(), serde_json::json!(slide_id));
                    params.insert("object".to_owned(), serde_json::json!(object_id));
                    params.insert("start_ms".to_owned(), serde_json::json!(cut.start_ms));
                    params.insert("end_ms".to_owned(), serde_json::json!(cut.end_ms));
                    file_param(&mut params);
                    actions_to_run.push(("media.restore", Json::Object(params)));
                }
            });
            if parse_clip_time(&edit.0).is_none() || parse_clip_time(&edit.1).is_none() {
                ui.colored_label(p.danger, tl!("Use m:ss.t"));
            } else if commit
                && let (Some(start_ms), Some(end_ms)) =
                    (parse_clip_time(&edit.0), parse_clip_time(&edit.1))
                && (start_ms != cut.start_ms || end_ms != cut.end_ms)
                && end_ms > start_ms
                && start_ms <= MAX_TRIM_MS
                && end_ms <= MAX_TRIM_MS
            {
                let mut params = serde_json::Map::new();
                params.insert("slide".to_owned(), serde_json::json!(slide_id));
                params.insert("object".to_owned(), serde_json::json!(object_id));
                params.insert("index".to_owned(), serde_json::json!(i));
                params.insert("start_ms".to_owned(), serde_json::json!(start_ms));
                params.insert("end_ms".to_owned(), serde_json::json!(end_ms));
                file_param(&mut params);
                actions_to_run.push(("media.set_cut", Json::Object(params)));
            }
            ui.min_rect()
        });
        props
            .media_cut_row_rects
            .retain(|(existing, _)| *existing != i);
        props.media_cut_row_rects.push((i, rect));
    }
    inspector_row(ui, "", |ui| {
        if ui.button(tl!("Restore all")).clicked() {
            let mut params = serde_json::Map::new();
            params.insert("slide".to_owned(), serde_json::json!(slide_id));
            params.insert("object".to_owned(), serde_json::json!(object_id));
            file_param(&mut params);
            actions_to_run.push(("media.clear_cuts", Json::Object(params)));
        }
    });
    match map.clip_length_ms() {
        Some(len) => {
            let time = format_clip_time(len);
            ui.label(
                RichText::new(craft_i18n::fmt(
                    tl!("New length {time}"),
                    &[("time", &time)],
                ))
                .color(p.text_secondary),
            );
        }
        None => {
            ui.label(
                RichText::new(tl!("New length unknown until the file is loaded"))
                    .color(p.text_secondary),
            );
        }
    }
}

fn media_compression_label(compression: Option<MediaCompression>) -> &'static str {
    match compression {
        None => tl!("Course setting"),
        Some(MediaCompression::Original) => tl!("Original"),
        Some(MediaCompression::High) => tl!("High"),
        Some(MediaCompression::Standard) => tl!("Standard"),
        Some(MediaCompression::Light) => crate::tc!("compression", "Light"),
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
    actions_to_run: &mut Vec<(&'static str, Json)>,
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
                    actions_to_run.push((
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
    actions_to_run: &mut Vec<(&'static str, Json)>,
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
                    actions_to_run.push((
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

/// The Playback speed row for Audio and Video: how fast the clip plays before the learner's
/// own speed. A known file length lets the clip's bar follow the change.
fn show_media_rate_row(
    ui: &mut Ui,
    rate: f32,
    file_ms: Option<u64>,
    slide_id: &str,
    object_id: &str,
    actions: &mut Vec<(&'static str, Json)>,
) {
    use coursecraft_course::{MAX_MEDIA_RATE, MIN_MEDIA_RATE, sane_media_rate};
    let rate = sane_media_rate(rate);
    inspector_row(ui, "Playback speed", |ui| {
        let id = ui.scope_id().with(("media_rate", slide_id, object_id));
        let (_, committed) = ui
            .allocate_ui_with_layout(
                egui::vec2(
                    ui.available_width().max(30.0),
                    coursecraft_render::CONTROL_COMPACT,
                ),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    crate::grid_panel::committed_drag(ui, id, rate, |d| {
                        d.speed(0.01)
                            .range(MIN_MEDIA_RATE..=MAX_MEDIA_RATE)
                            .suffix("×")
                            .max_decimals(2)
                    })
                },
            )
            .inner;
        let Some(new_rate) = committed.map(sane_media_rate) else {
            return;
        };
        if (new_rate - rate).abs() <= f32::EPSILON {
            return;
        }
        let mut params = serde_json::json!({
            "slide": slide_id,
            "object": object_id,
            "rate": new_rate,
        });
        if let Some(file_ms) = file_ms.filter(|ms| *ms <= MAX_TRIM_MS) {
            params["file_duration_ms"] = serde_json::json!(file_ms);
        }
        actions.push(("object.set_media", params));
    });
}

/// The Loop checkbox row for Audio and Video objects.
pub(crate) fn show_media_loop_row(
    ui: &mut Ui,
    loop_playback: bool,
    slide_id: &str,
    object_id: &str,
    actions: &mut Vec<(&'static str, Json)>,
) {
    inspector_row(ui, "Loop", |ui| {
        let mut value = loop_playback;
        if crate::widgets::checkbox(ui, &mut value, "").changed() {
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
    locked: bool,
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
            gated_locked(ui, locked, |ui| {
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
            });
        },
    );
    action
}

/// Whether the media cache holds a decoded texture for `src`.
pub(crate) fn is_loaded_image(cache: &coursecraft_render::MediaCache, src: &str) -> bool {
    cache.is_loaded_image(src)
}

/// Run `add` greyed out with the locked tooltip while the object is locked.
/// The picture's alternative text: as wide as the panel, as tall as the text. Enter stores
/// it, like the one-line fields; Shift+Enter starts a line.
fn alt_field(ui: &mut Ui, text: &mut String, hint: Option<&str>) -> egui::Response {
    let mut edit = TextEdit::multiline(text)
        .id_salt("prop_image_alt")
        .desired_width(ui.available_width())
        .desired_rows(2)
        .return_key(egui::KeyboardShortcut::new(
            egui::Modifiers::SHIFT,
            egui::Key::Enter,
        ));
    if let Some(hint) = hint {
        edit = edit.hint_text(hint);
    }
    crate::widgets::text_field(ui, edit)
}

fn gated_locked(ui: &mut Ui, locked: bool, add: impl FnOnce(&mut Ui)) {
    if locked {
        ui.add_enabled_ui(false, add)
            .response
            .on_disabled_hover_text(tl!(super::size::LOCKED_TOOLTIP));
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
    /// Edit-State Mode is on: the rows change the base object, so they are drawn disabled.
    pub(super) editing_state: bool,
}

/// Picture › More…: numeric crop and Compression. (Scale is in Size and Position › More….)
pub(super) fn show_picture_more_rows(
    ui: &mut Ui,
    more: &PictureMore<'_>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let PictureMore {
        obj,
        slide_id,
        editing_state,
    } = *more;
    let ObjectKind::Image { compression, .. } = &obj.kind else {
        return;
    };
    let locked = obj.locked;
    ui.add_enabled_ui(!editing_state, |ui| {
        gated_locked(ui, locked, |ui| {
            show_picture_numeric_crop_rows(ui, obj, slide_id, actions);
        });
    })
    .response
    .on_disabled_hover_text(tl!(crate::STATE_LOCK_TOOLTIP));

    gated_locked(ui, locked, |ui| {
        show_media_compression_row(ui, slide_id, &obj.id, *compression, actions);
    });
}

/// Video › More…: Fade in/out and Compression.
pub(super) fn show_video_more_rows(
    ui: &mut Ui,
    slide_id: &str,
    obj: &Object,
    file_ms: Option<u64>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let ObjectKind::Video {
        fade_in_ms,
        fade_out_ms,
        loop_playback,
        rate,
        compression,
        ..
    } = &obj.kind
    else {
        return;
    };
    show_media_fade_rows(ui, *fade_in_ms, *fade_out_ms, slide_id, &obj.id, actions);
    show_media_loop_row(ui, *loop_playback, slide_id, &obj.id, actions);
    show_media_rate_row(ui, *rate, file_ms, slide_id, &obj.id, actions);
    show_media_compression_row(ui, slide_id, &obj.id, *compression, actions);
}

/// Audio › More…: Fade in/out, Loop, Playback speed and Compression.
pub(super) fn show_audio_more_rows(
    ui: &mut Ui,
    slide_id: &str,
    obj: &Object,
    file_ms: Option<u64>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let ObjectKind::Audio {
        fade_in_ms,
        fade_out_ms,
        loop_playback,
        rate,
        compression,
        ..
    } = &obj.kind
    else {
        return;
    };
    show_media_fade_rows(ui, *fade_in_ms, *fade_out_ms, slide_id, &obj.id, actions);
    show_media_loop_row(ui, *loop_playback, slide_id, &obj.id, actions);
    show_media_rate_row(ui, *rate, file_ms, slide_id, &obj.id, actions);
    show_media_compression_row(ui, slide_id, &obj.id, *compression, actions);
}
