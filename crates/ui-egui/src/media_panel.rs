//! The Media settings panel (`docs/ui/panels.md`): Picture, Video, and Audio
//! sections opened by Picture Adjust ↘, Video Options ↘, and Audio Options ↘.
//! Every edit dispatches an engine command (`object.set_media`, `object.set_crop`,
//! `object.set_frame`, `object.set_captions`) and reuses the inspector's media rows.

use coursecraft_course::{Object, ObjectKind, Rect, Size};
use egui::{RichText, Ui};
use serde_json::{Value as Json, json};

use crate::Editor;
use crate::panels::{Section, section_header};
use crate::properties::media::{
    CropAction, handle_image_actions, is_loaded_image, show_audio_loop_row, show_captions_row,
    show_crop_row, show_media_compression_row, show_media_fade_rows, show_media_trim_row,
    show_media_volume_row, show_picture_numeric_crop_rows, show_video_controls_row,
};
use crate::properties::{inspector_row, inspector_separator, prepare};
use crate::size_panel::{
    LOCKED_TOOLTIP, SCALE_RANGE, original_size, reset_frame, scale_base, scale_percent,
    scaled_frame,
};

struct MediaCallbacks {
    replace_image: bool,
    replace_audio: bool,
    replace_video: bool,
    edit_audio: bool,
    edit_video: bool,
    edit_captions: bool,
    pick_captions: bool,
    generate_captions: bool,
    transcribe: bool,
    cancel_transcribe: bool,
    sync_to_narration: bool,
    captions_from_transcript: bool,
    crop_action: CropAction,
}

impl Default for MediaCallbacks {
    fn default() -> Self {
        Self {
            replace_image: false,
            replace_audio: false,
            replace_video: false,
            edit_audio: false,
            edit_video: false,
            edit_captions: false,
            pick_captions: false,
            generate_captions: false,
            transcribe: false,
            cancel_transcribe: false,
            sync_to_narration: false,
            captions_from_transcript: false,
            crop_action: CropAction::None,
        }
    }
}

/// Draw the Media settings panel's body.
pub fn show(editor: &mut Editor, ui: &mut Ui) {
    prepare(editor, ui);
    let mut actions: Vec<(&'static str, Json)> = Vec::new();
    let mut callbacks = MediaCallbacks::default();

    let slide_id = editor.selection.slide.clone();
    let slide_size = editor.session.course.slide_size;
    let selected_obj = editor.selection.object.as_ref().and_then(|oid| {
        editor
            .session
            .course
            .slide(&slide_id)
            .and_then(|s| s.object(oid).map(|(o, _)| o.clone()))
    });

    let src_loaded = selected_obj.as_ref().is_some_and(|obj| match &obj.kind {
        ObjectKind::Image { src, .. } => is_loaded_image(&editor.media_cache, src),
        _ => false,
    });
    let original_image_size = selected_obj.as_ref().and_then(|obj| match &obj.kind {
        ObjectKind::Image { src, crop, .. } => editor
            .loaded_image_size(src)
            .and_then(|natural| original_size(natural, *crop)),
        _ => None,
    });
    let audio_source_ok = selected_obj.as_ref().is_some_and(|obj| match &obj.kind {
        ObjectKind::Audio { src, .. } => editor.media_contains(src),
        _ => false,
    });
    let video_source_ok = selected_obj.as_ref().is_some_and(|obj| match &obj.kind {
        ObjectKind::Video { src, .. } => editor.media_contains(src),
        _ => false,
    });
    let desktop_video_edit = editor.file_ops_available && !cfg!(target_arch = "wasm32");
    let caption_source_ok = selected_obj.as_ref().is_some_and(|obj| match &obj.kind {
        ObjectKind::Audio { src, .. } | ObjectKind::Video { src, .. } => editor
            .media
            .iter()
            .find(|(name, _)| name == src)
            .is_some_and(|(_, bytes)| bytes.len() <= coursecraft_ai::MAX_AUDIO_UPLOAD),
        _ => false,
    });
    let cropping_this = selected_obj
        .as_ref()
        .zip(editor.ui.crop_edit.as_ref())
        .is_some_and(|(obj, crop)| crop.object == obj.id);
    let transcript_src: Option<String> = selected_obj.as_ref().and_then(|obj| match &obj.kind {
        ObjectKind::Audio { src, .. } | ObjectKind::Video { src, .. } => Some(src.clone()),
        _ => None,
    });
    let transcript_word_count: Option<usize> = transcript_src
        .as_deref()
        .and_then(|src| editor.transcript_for(src).map(|t| t.words.len()));
    let transcript_media_present = transcript_src
        .as_deref()
        .is_some_and(|src| editor.media_contains(src));
    let active_transcribe: Option<(usize, usize)> = editor
        .transcription
        .active_job
        .as_ref()
        .filter(|job| {
            selected_obj
                .as_ref()
                .is_some_and(|obj| job.object_id == obj.id)
                && job.slide_id == slide_id
                && transcript_src
                    .as_ref()
                    .is_some_and(|src| &job.media_src == src)
        })
        .map(|job| (job.done_chunks, job.total_chunks));
    let transcription_available = editor.transcription_available;

    egui::ScrollArea::vertical()
        .id_salt("media_panel_scroll")
        .max_height(ui.available_height())
        .animated(false)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::same(coursecraft_render::PANEL_MARGIN as i8))
                .show(ui, |ui| {
                    let mut panels_state = std::mem::take(&mut editor.ui.panels);

                    section_header(&mut panels_state, ui, Section::MediaPicture);
                    show_picture_section(
                        ui,
                        selected_obj.as_ref(),
                        &slide_id,
                        slide_size,
                        original_image_size,
                        src_loaded,
                        cropping_this,
                        &mut callbacks,
                        &mut actions,
                    );

                    inspector_separator(ui);
                    section_header(&mut panels_state, ui, Section::MediaVideo);
                    let editing_state = editor.is_editing_custom_state();
                    show_video_section(
                        ui,
                        &mut editor.ui.properties,
                        selected_obj.as_ref(),
                        &slide_id,
                        editing_state,
                        desktop_video_edit,
                        video_source_ok,
                        caption_source_ok,
                        transcript_word_count,
                        active_transcribe,
                        transcription_available,
                        transcript_media_present,
                        &mut callbacks,
                        &mut actions,
                    );

                    inspector_separator(ui);
                    section_header(&mut panels_state, ui, Section::MediaAudio);
                    show_audio_section(
                        ui,
                        &mut editor.ui.properties,
                        selected_obj.as_ref(),
                        &slide_id,
                        audio_source_ok,
                        caption_source_ok,
                        transcript_word_count,
                        active_transcribe,
                        transcription_available,
                        transcript_media_present,
                        &mut callbacks,
                        &mut actions,
                    );

                    editor.ui.panels = panels_state;
                });
        });

    handle_image_actions(
        editor,
        callbacks.replace_image,
        callbacks.replace_audio,
        callbacks.replace_video,
        callbacks.pick_captions,
        None,
        &mut actions,
    );
    if callbacks.edit_captions
        && let Some(object) = editor.selection.object.clone()
    {
        editor.open_captions_editor(&slide_id, &object);
    }
    if callbacks.generate_captions
        && let Some(object) = editor.selection.object.clone()
    {
        editor.open_captions_dialog(&slide_id, &object);
    }
    if callbacks.cancel_transcribe {
        editor.cancel_transcribe_clip();
    }
    if callbacks.transcribe
        && let Some(object) = editor.selection.object.clone()
        && let Some(media_src) = transcript_src.clone()
    {
        crate::transcription::open_transcribe_dialog(editor, &slide_id, &object, &media_src);
    }
    if callbacks.sync_to_narration
        && let Some(object) = editor.selection.object.clone()
    {
        editor.open_sync_to_narration(Some(&object));
    }
    if callbacks.captions_from_transcript
        && let Some(object) = editor.selection.object.clone()
    {
        editor.open_captions_editor_from_transcript(&slide_id, &object);
    }
    if callbacks.edit_audio
        && let Some(object) = editor.selection.object.clone()
    {
        editor.open_audio_editor(&slide_id, &object);
    }
    if callbacks.edit_video
        && let Some(object) = editor.selection.object.clone()
    {
        editor.open_video_editor(&slide_id, &object);
    }
    match callbacks.crop_action {
        CropAction::None => {}
        CropAction::Start => {
            if let Some(id) = editor.selection.object.clone() {
                editor.start_crop(&id);
            }
        }
        CropAction::Reset => editor.reset_crop(),
        CropAction::Apply => editor.apply_crop(),
        CropAction::Cancel => editor.cancel_crop(),
    }

    crate::properties::finish(editor, actions);
}

fn gated_locked(ui: &mut Ui, locked: bool, add: impl FnOnce(&mut Ui)) {
    if locked {
        ui.add_enabled_ui(false, add)
            .response
            .on_disabled_hover_text(tl!(LOCKED_TOOLTIP));
    } else {
        add(ui);
    }
}

fn gated_locked_or_state(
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

#[allow(clippy::too_many_arguments)]
fn show_picture_section(
    ui: &mut Ui,
    selected_obj: Option<&Object>,
    slide_id: &str,
    slide_size: Size,
    original: Option<(f32, f32)>,
    src_loaded: bool,
    cropping: bool,
    callbacks: &mut MediaCallbacks,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let Some(obj) = selected_obj.filter(|o| matches!(o.kind, ObjectKind::Image { .. })) else {
        ui.label(
            RichText::new(tl!("Select a picture to edit picture settings."))
                .color(p.text_secondary),
        );
        return;
    };
    let ObjectKind::Image { compression, .. } = &obj.kind else {
        return;
    };
    let frame = obj.frame;
    let base_id = egui::Id::unique("media_panel_scale_base");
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
            json!({ "slide": slide_id, "object": obj.id, "frame": new_frame }),
        )
    };
    let keep_base = |ui: &Ui, new: Rect| {
        ui.data_mut(|d| {
            d.insert_temp(base_id, (obj.id.clone(), base.0, base.1, new.w, new.h));
        });
    };

    gated_locked(ui, obj.locked, |ui| {
        inspector_row(ui, "Scale width", |ui| {
            if let Some(cmd) = crate::drag_preview::live_committed_number(
                ui,
                egui::Id::unique("media_panel_scale_w"),
                scale_percent(frame.w, base.0),
                SCALE_RANGE,
                "%",
                slide_id,
                |pct| set_frame(scaled_frame(frame, base, pct, true, false)),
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
        inspector_row(ui, "Scale height", |ui| {
            if let Some(cmd) = crate::drag_preview::live_committed_number(
                ui,
                egui::Id::unique("media_panel_scale_h"),
                scale_percent(frame.h, base.1),
                SCALE_RANGE,
                "%",
                slide_id,
                |pct| set_frame(scaled_frame(frame, base, pct, false, false)),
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
        inspector_row(ui, "", |ui| {
            let reason =
                tl!("The picture's original size is not known until the picture has loaded.");
            let mut button = ui.add_enabled(
                original.is_some(),
                egui::Button::new(tl!("Reset to original size")),
            );
            if original.is_none() && !obj.locked {
                button = button.on_disabled_hover_text(reason);
            }
            if button.clicked()
                && let Some(o) = original
            {
                #[allow(clippy::cast_precision_loss)]
                let slide = (slide_size.w as f32, slide_size.h as f32);
                actions.push(set_frame(reset_frame(frame, o, slide)));
            }
        });

        show_picture_numeric_crop_rows(ui, obj, slide_id, actions);
    });

    inspector_row(ui, "", |ui| {
        if ui.button(tl!("Replace image…")).clicked() {
            callbacks.replace_image = true;
        }
    });
    // `show_picture_numeric_crop_rows` already renders `Reset crop`, so pass
    // `has_crop = false` here and keep this row for canvas Crop / Apply / Cancel.
    gated_locked(ui, obj.locked, |ui| {
        let action = show_crop_row(ui, false, cropping, src_loaded, None, actions);
        if !obj.locked {
            callbacks.crop_action = action;
        }
    });

    let mut single_action: Option<(&'static str, Json)> = None;
    gated_locked(ui, obj.locked, |ui| {
        show_media_compression_row(ui, slide_id, &obj.id, *compression, &mut single_action);
    });
    if let Some(act) = single_action {
        actions.push(act);
    }
}

#[allow(clippy::too_many_arguments)]
fn show_video_section(
    ui: &mut Ui,
    props: &mut crate::properties::PropertiesState,
    selected_obj: Option<&Object>,
    slide_id: &str,
    editing_state: bool,
    desktop_video_edit: bool,
    video_source_ok: bool,
    caption_source_ok: bool,
    transcript_word_count: Option<usize>,
    active_transcribe: Option<(usize, usize)>,
    transcription_available: bool,
    transcript_media_present: bool,
    callbacks: &mut MediaCallbacks,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let Some(obj) = selected_obj.filter(|o| matches!(o.kind, ObjectKind::Video { .. })) else {
        ui.label(
            RichText::new(tl!("Select a video to edit video settings.")).color(p.text_secondary),
        );
        return;
    };
    let ObjectKind::Video {
        autoplay,
        captions,
        volume,
        fade_in_ms,
        fade_out_ms,
        trim,
        compression,
        new_window,
        controls,
        ..
    } = &obj.kind
    else {
        return;
    };

    let mut single_action: Option<(&'static str, Json)> = None;
    show_media_volume_row(ui, props, slide_id, &obj.id, *volume, &mut single_action);
    if let Some(act) = single_action.take() {
        actions.push(act);
    }

    show_media_fade_rows(ui, *fade_in_ms, *fade_out_ms, slide_id, &obj.id, actions);

    show_media_trim_row(ui, props, slide_id, &obj.id, *trim, &mut single_action);
    if let Some(act) = single_action.take() {
        actions.push(act);
    }

    inspector_row(ui, "", |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.button(tl!("Replace video…")).clicked() {
                callbacks.replace_video = true;
            }
            let can_edit = desktop_video_edit && video_source_ok;
            let edit_resp = ui.add_enabled(can_edit, egui::Button::new(tl!("Edit video…")));
            if edit_resp.clicked() {
                callbacks.edit_video = true;
            }
            if !desktop_video_edit {
                edit_resp.on_disabled_hover_text(tl!("Video editing needs the desktop app"));
            } else if !video_source_ok {
                edit_resp.on_disabled_hover_text(tl!("Video file not found in the media library"));
            }
        });
    });

    inspector_row(ui, "Autoplay", |ui| {
        let mut value = *autoplay;
        if ui.checkbox(&mut value, "").changed() {
            actions.push((
                "object.set_media",
                json!({ "slide": slide_id, "object": obj.id, "autoplay": value }),
            ));
        }
    });
    inspector_row(ui, "Show in new window", |ui| {
        let mut value = *new_window;
        if ui.checkbox(&mut value, "").changed() {
            actions.push((
                "object.set_media",
                json!({ "slide": slide_id, "object": obj.id, "new_window": value }),
            ));
        }
    });
    gated_locked_or_state(ui, obj.locked, editing_state, |ui| {
        show_video_controls_row(ui, slide_id, &obj.id, *controls, &mut single_action);
    });
    if let Some(act) = single_action.take() {
        actions.push(act);
    }

    inspector_row(ui, "Captions", |ui| {
        show_captions_row(
            ui,
            props,
            slide_id,
            &obj.id,
            captions,
            caption_source_ok,
            &mut callbacks.edit_captions,
            &mut callbacks.pick_captions,
            &mut callbacks.generate_captions,
            &mut single_action,
        );
    });
    if let Some(act) = single_action.take() {
        actions.push(act);
    }

    crate::transcription::show_transcript_row(
        ui,
        transcript_word_count,
        active_transcribe,
        transcription_available,
        transcript_media_present,
        &mut callbacks.transcribe,
        &mut callbacks.cancel_transcribe,
        &mut callbacks.sync_to_narration,
        &mut callbacks.captions_from_transcript,
    );

    show_media_compression_row(ui, slide_id, &obj.id, *compression, &mut single_action);
    if let Some(act) = single_action {
        actions.push(act);
    }
}

#[allow(clippy::too_many_arguments)]
fn show_audio_section(
    ui: &mut Ui,
    props: &mut crate::properties::PropertiesState,
    selected_obj: Option<&Object>,
    slide_id: &str,
    audio_source_ok: bool,
    caption_source_ok: bool,
    transcript_word_count: Option<usize>,
    active_transcribe: Option<(usize, usize)>,
    transcription_available: bool,
    transcript_media_present: bool,
    callbacks: &mut MediaCallbacks,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let Some(obj) = selected_obj.filter(|o| matches!(o.kind, ObjectKind::Audio { .. })) else {
        ui.label(
            RichText::new(tl!("Select an audio object to edit audio settings."))
                .color(p.text_secondary),
        );
        return;
    };
    let ObjectKind::Audio {
        autoplay,
        captions,
        volume,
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

    let mut single_action: Option<(&'static str, Json)> = None;
    show_media_volume_row(ui, props, slide_id, &obj.id, *volume, &mut single_action);
    if let Some(act) = single_action.take() {
        actions.push(act);
    }

    show_media_fade_rows(ui, *fade_in_ms, *fade_out_ms, slide_id, &obj.id, actions);
    show_audio_loop_row(ui, *loop_playback, slide_id, &obj.id, actions);

    inspector_row(ui, "Autoplay", |ui| {
        let mut value = *autoplay;
        if ui.checkbox(&mut value, "").changed() {
            actions.push((
                "object.set_media",
                json!({ "slide": slide_id, "object": obj.id, "autoplay": value }),
            ));
        }
    });

    show_media_trim_row(ui, props, slide_id, &obj.id, *trim, &mut single_action);
    if let Some(act) = single_action.take() {
        actions.push(act);
    }

    inspector_row(ui, "", |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.button(tl!("Replace audio…")).clicked() {
                callbacks.replace_audio = true;
            }
            let edit_resp = ui.add_enabled(audio_source_ok, egui::Button::new(tl!("Edit audio…")));
            if edit_resp.clicked() {
                callbacks.edit_audio = true;
            }
            if !audio_source_ok {
                edit_resp.on_disabled_hover_text(tl!("Audio file not found in the media library"));
            }
        });
    });

    inspector_row(ui, "Captions", |ui| {
        show_captions_row(
            ui,
            props,
            slide_id,
            &obj.id,
            captions,
            caption_source_ok,
            &mut callbacks.edit_captions,
            &mut callbacks.pick_captions,
            &mut callbacks.generate_captions,
            &mut single_action,
        );
    });
    if let Some(act) = single_action.take() {
        actions.push(act);
    }

    crate::transcription::show_transcript_row(
        ui,
        transcript_word_count,
        active_transcribe,
        transcription_available,
        transcript_media_present,
        &mut callbacks.transcribe,
        &mut callbacks.cancel_transcribe,
        &mut callbacks.sync_to_narration,
        &mut callbacks.captions_from_transcript,
    );

    show_media_compression_row(ui, slide_id, &obj.id, *compression, &mut single_action);
    if let Some(act) = single_action {
        actions.push(act);
    }
}
