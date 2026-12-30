//! The timeline's own right-click menus: object rows and bars, and the empty track area.
//!
//! The shared object menu (`menu::object_menu`) also serves the canvas. Here the timing entries
//! stand above it; on the canvas they are its "Timing and animation" submenu.

use crate::Editor;
use crate::dialog::{Action, Actions};
use crate::timeline::{CachedTimelineObject, bullets};
use crate::timeline_timing::{self as timing, EndMode};
use egui::Ui;
use serde_json::json;

/// Confirmation before removing every cue point of the timeline's owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingClearCues {
    pub slide: String,
    pub layer: Option<String>,
    pub cues: usize,
    pub triggers: usize,
}

/// Cue points of the timeline's owner as `(id, name, at_ms)`, in time order.
#[must_use]
pub fn owner_cues(editor: &Editor) -> Vec<(String, String, u32)> {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return Vec::new();
    };
    let cues = match editor
        .selection
        .layer
        .as_deref()
        .and_then(|id| slide.layer(id))
    {
        Some(layer) => &layer.cue_points,
        None => &slide.cue_points,
    };
    let mut list: Vec<_> = cues
        .iter()
        .map(|c| (c.id.clone(), c.name.clone(), c.at_ms))
        .collect();
    list.sort_by_key(|c| c.2);
    list
}

pub(crate) fn keyboard_menu(
    ui: &Ui,
    response: &egui::Response,
    active: bool,
    contents: impl FnOnce(&mut Ui),
) {
    let id = response.id.with("keyboard_menu");
    if (response.has_focus() || active)
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::SHIFT, egui::Key::F10))
    {
        egui::Popup::open_id(ui.ctx(), id);
    }
    if egui::Popup::is_id_open(ui.ctx(), id) {
        egui::Popup::menu(response).id(id).show(contents);
    }
}

/// The menu of an object row or bar (or a group row): timing entries, then the shared
/// stacking, edit and select entries.
pub fn show_row_menu(editor: &mut Editor, ui: &mut Ui) {
    show_object_timing_menu(editor, ui, None);
}

/// Split, mark, remove and restore entries for one clip's bar menu
/// (M109 s7). Each says why when it cannot run.
fn show_media_cut_menu(editor: &mut Editor, ui: &mut Ui, _object_id: &str) {
    let split_state = crate::timeline::cuts::split_at_playhead(editor).map(|_| ());
    if ui
        .add_enabled(
            split_state.is_ok(),
            egui::Button::new(tl!("Split at playhead")),
        )
        .on_disabled_hover_text(split_state.err().unwrap_or_default())
        .clicked()
    {
        crate::timeline::cuts::split_selected_at_playhead(editor);
        ui.close();
    }
    let mark_state = crate::timeline::cuts::mark_state(editor);
    if ui
        .add_enabled(mark_state.is_ok(), egui::Button::new(tl!("Mark start")))
        .on_disabled_hover_text(mark_state.err().unwrap_or_default())
        .clicked()
    {
        crate::timeline::cuts::mark_at_playhead(editor, true);
        ui.close();
    }
    let mark_state = crate::timeline::cuts::mark_state(editor);
    if ui
        .add_enabled(mark_state.is_ok(), egui::Button::new(tl!("Mark end")))
        .on_disabled_hover_text(mark_state.err().unwrap_or_default())
        .clicked()
    {
        crate::timeline::cuts::mark_at_playhead(editor, false);
        ui.close();
    }
    let remove_state = crate::timeline::cuts::remove_state(editor);
    if ui
        .add_enabled(remove_state.is_ok(), egui::Button::new(tl!("Remove")))
        .on_disabled_hover_text(remove_state.err().unwrap_or_default())
        .clicked()
    {
        crate::timeline::cuts::remove_selected_part(editor);
        ui.close();
    }
    let restore_state = crate::timeline::cuts::restore_state(editor);
    if ui
        .add_enabled(restore_state.is_ok(), egui::Button::new(tl!("Restore")))
        .on_disabled_hover_text(restore_state.err().unwrap_or_default())
        .clicked()
    {
        crate::timeline::cuts::restore_selected_part(editor);
        ui.close();
    }
}

pub(crate) fn show_object_timing_menu(
    editor: &mut Editor,
    ui: &mut Ui,
    object: Option<&CachedTimelineObject>,
) {
    show_timing_items(editor, ui, object);
    ui.separator();
    crate::menu::show_object_menu_after_timing(editor, ui);
}

/// The timing entries of the selected objects and, for a clip, those that cut and transcribe
/// it. The canvas shows them in a submenu of the object menu.
pub(crate) fn show_timing_items(
    editor: &mut Editor,
    ui: &mut Ui,
    object: Option<&CachedTimelineObject>,
) {
    let selected = timing::has_timeline_selection(editor) && !editor.is_editing_custom_state();
    let reason = tl!("Select an object first");
    if ui
        .add_enabled(selected, egui::Button::new(tl!("Timing…")))
        .on_disabled_hover_text(reason)
        .clicked()
    {
        timing::open_timing_dialog(editor);
        ui.close();
    }
    let stagger = crate::timeline_stagger::available(editor);
    let stagger_reason = stagger.err().map_or("", |reason| tl!(reason));
    if ui
        .add_enabled(
            stagger.is_ok(),
            egui::Button::new(tl!("One after another…")),
        )
        .on_disabled_hover_text(stagger_reason)
        .clicked()
    {
        crate::timeline_stagger::open_stagger_dialog(editor);
        ui.close();
    }
    if ui
        .add_enabled(selected, egui::Button::new(tl!("Align to Playhead")))
        .on_disabled_hover_text(reason)
        .clicked()
    {
        let at = editor.ui.timeline.playhead_ms;
        timing::align_selection(editor, at);
        ui.close();
    }
    let cues = owner_cues(editor);
    if let Some(object) = object.filter(|object| object.by_paragraph_entrance) {
        let matching = cues.partition_point(|(_, _, time)| *time < object.timing.start_ms);
        let has_bullets = !object.bullet_starts_ms.is_empty();
        if ui
            .add_enabled(
                selected && has_bullets && matching < cues.len(),
                egui::Button::new(tl!("Align bullets to cues")),
            )
            .on_disabled_hover_text(if !selected {
                reason
            } else if !has_bullets {
                tl!("No bullets to align")
            } else {
                tl!("No cue points at or after the entrance starts")
            })
            .clicked()
        {
            let len = object
                .bullet_end(editor.ui.timeline.duration_ms)
                .saturating_sub(object.timing.start_ms);
            let mut starts = object.bullet_starts_ms.clone();
            let mut previous = 0;
            for (part, start) in starts.iter_mut().enumerate() {
                *start = if let Some((_, _, time)) = cues.get(matching + part) {
                    time.saturating_sub(object.timing.start_ms).min(len)
                } else if *start < previous {
                    previous
                        .saturating_add(object.entrance_duration_ms)
                        .min(len)
                } else {
                    (*start).min(len)
                };
                previous = *start;
            }
            editor.run(
                "object.set_paragraph_starts",
                bullets::command_params(&editor.selection.slide, &object.id, Some(&starts)),
            );
            ui.close();
        }
    }
    ui.add_enabled_ui(selected && !cues.is_empty(), |ui| {
        ui.menu_button(tl!("Align to Cue Point"), |ui| {
            for (id, name, at_ms) in &cues {
                let label = craft_i18n::fmt(
                    tl!("{name} ({time})"),
                    &[
                        ("name", name),
                        ("time", &crate::timeline::format_timeline_ms(*at_ms)),
                    ],
                );
                if ui.button(label).on_hover_text(id.as_str()).clicked() {
                    timing::align_selection(editor, *at_ms);
                    ui.close();
                }
            }
        })
        .response
        .on_disabled_hover_text(if selected {
            tl!("This timeline has no cue points")
        } else {
            reason
        });
    });
    if ui
        .add_enabled(selected, egui::Button::new(tl!("Reset Timing")))
        .on_disabled_hover_text(reason)
        .on_hover_text(tl!("Start at 0 and show until the end of the slide"))
        .clicked()
    {
        timing::set_mode(editor, EndMode::Always);
        ui.close();
    }
    if ui
        .add_enabled(selected, egui::Button::new(tl!("Show Until End")))
        .on_disabled_hover_text(reason)
        .clicked()
    {
        timing::set_mode(editor, EndMode::UntilEnd);
        ui.close();
    }
    if ui
        .add_enabled(selected, egui::Button::new(tl!("Show Always")))
        .on_disabled_hover_text(reason)
        .clicked()
    {
        timing::set_mode(editor, EndMode::Always);
        ui.close();
    }
    // Clip cutting on this bar (M109 s7), for audio and video rows.
    if let Some(media_object_id) = object
        .map(|o| o.id.clone())
        .or_else(|| editor.selection.object.clone())
        .filter(|id| crate::timeline::cuts::clip_info(editor, id).is_some())
    {
        show_media_cut_menu(editor, ui, &media_object_id);
    }
    if let Some((object_id, media_src)) = object
        .map(|o| o.id.clone())
        .or_else(|| editor.selection.object.clone())
        .and_then(|oid| {
            crate::transcription::media_src_for_object(editor, &editor.selection.slide, &oid)
                .map(|src| (oid, src))
        })
    {
        let busy = editor.audio_window_open();
        crate::audio_ai::while_no_audio_window(ui, busy, |ui| {
            let slide_id = editor.selection.slide.clone();
            let has_transcript = editor.transcript_for(&media_src).is_some();
            let label = if has_transcript {
                tl!("Re-transcribe…")
            } else {
                tl!("Transcribe…")
            };
            let enabled = editor.transcription_available && editor.media_contains(&media_src);
            let response = ui.add_enabled(enabled, egui::Button::new(label));
            if response.clicked() {
                crate::transcription::open_transcribe_dialog(
                    editor, &slide_id, &object_id, &media_src,
                );
                ui.close();
            }
            if !editor.transcription_available {
                response.on_disabled_hover_text(tl!("Transcription needs the desktop app"));
            } else if !enabled {
                response.on_disabled_hover_text(tl!("Media file not found in the media library"));
            }
            if has_transcript {
                if ui.button(tl!("Sync to narration…")).clicked() {
                    editor.open_sync_to_narration(Some(&object_id));
                    ui.close();
                }
                if ui.button(tl!("Captions from transcript…")).clicked() {
                    editor.open_captions_editor_from_transcript(&slide_id, &object_id);
                    ui.close();
                }
            }
        });
    }
    // Selected text/shape objects can sync when this slide/layer has a
    // transcribed clip to match against.
    let text_target = object
        .and_then(|o| {
            editor
                .session
                .course
                .slide(&editor.selection.slide)
                .and_then(|slide| slide.object(&o.id).map(|(obj, _)| obj.clone()))
        })
        .or_else(|| {
            editor.selection.object.as_ref().and_then(|oid| {
                editor
                    .session
                    .course
                    .slide(&editor.selection.slide)
                    .and_then(|slide| slide.object(oid).map(|(obj, _)| obj.clone()))
            })
        });
    if text_target.as_ref().is_some_and(|obj| {
        obj.kind
            .paragraph_animation_text()
            .is_some_and(|t| !t.trim().is_empty())
    }) && crate::sync_narration::slide_has_transcribed_clip(editor)
        && ui
            .add_enabled(
                !editor.audio_window_open(),
                egui::Button::new(tl!("Sync to narration…")),
            )
            .on_disabled_hover_text(tl!(crate::audio_ai::AUDIO_WINDOW_OPEN))
            .clicked()
    {
        editor.open_sync_to_narration(None);
        ui.close();
    }
    if !editor.selection.is_multi() && ui.button(tl!("Animations…")).clicked() {
        crate::panels::open_at(
            editor,
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::AnimEntrance),
        );
        ui.close();
    }
}

pub(crate) fn show_bullet_menu(
    editor: &mut Editor,
    ui: &mut Ui,
    object: &CachedTimelineObject,
    part: usize,
) {
    if ui.button(tl!("Set to playhead")).clicked() {
        let offset = editor
            .ui
            .timeline
            .playhead_ms
            .saturating_sub(object.timing.start_ms);
        bullets::set_bullet(editor, object, part, offset);
        ui.close();
    }
    ui.menu_button(tl!("Align to cue"), |ui| {
        let cues = owner_cues(editor);
        if cues.is_empty() {
            ui.add_enabled(false, egui::Button::new(tl!("No cue points")))
                .on_disabled_hover_text(tl!("This timeline has no cue points"));
        }
        for (id, name, time) in cues {
            let label = craft_i18n::fmt(
                tl!("{name} ({time})"),
                &[
                    ("name", &name),
                    ("time", &crate::timeline::format_timeline_ms(time)),
                ],
            );
            if ui.button(label).on_hover_text(id).clicked() {
                bullets::set_bullet(
                    editor,
                    object,
                    part,
                    time.saturating_sub(object.timing.start_ms),
                );
                ui.close();
            }
        }
    });
    if ui
        .add_enabled(
            object.has_custom_bullet_starts,
            egui::Button::new(tl!("Reset to even spacing")),
        )
        .on_disabled_hover_text(tl!("Bullets are already evenly spaced"))
        .clicked()
    {
        editor.run(
            "object.set_paragraph_starts",
            bullets::command_params(&editor.selection.slide, &object.id, None),
        );
        ui.close();
    }
}

/// The menu of the empty part of the track area.
pub fn show_track_menu(editor: &mut Editor, ui: &mut Ui) {
    let fit = timing::fit_target_ms(editor);
    if ui
        .add_enabled(fit.is_some(), egui::Button::new(tl!("Fit to Longest")))
        .on_disabled_hover_text(tl!("No object on this timeline has an end"))
        .clicked()
    {
        timing::fit_to_longest(editor);
        ui.close();
    }
    crate::timeline_scale::menu_row(editor, ui);
    ui.separator();
    if ui.button(tl!("Add Cue Point at Playhead")).clicked() {
        add_cue_at_playhead(editor);
        ui.close();
    }
    let cues = owner_cues(editor);
    if ui
        .add_enabled(
            !cues.is_empty(),
            egui::Button::new(tl!("Remove All Cue Points")),
        )
        .on_disabled_hover_text(tl!("This timeline has no cue points"))
        .clicked()
    {
        ask_clear_cues(editor);
        ui.close();
    }
}

/// `slide.add_cue` at `at_ms` on the timeline's owner.
pub(crate) fn add_cue_at(editor: &mut Editor, at_ms: u32) {
    let mut params = json!({
        "slide": editor.selection.slide,
        "at_ms": at_ms,
    });
    if let Some(layer) = &editor.selection.layer {
        params["layer"] = json!(layer);
    }
    editor.run("slide.add_cue", params);
}

/// `slide.add_cue` at the playhead on the timeline's owner.
pub fn add_cue_at_playhead(editor: &mut Editor) {
    let at_ms = editor.ui.timeline.playhead_ms;
    add_cue_at(editor, at_ms);
}

/// The menu of one word-strip chip: time the current selection (or the focused bullet)
/// to this word, or add a cue point here. Each entry is one undo step, and opening the
/// menu never changes the selection.
pub(crate) fn show_word_menu(
    editor: &mut Editor,
    ui: &mut Ui,
    item: &crate::timeline_transcript::WordStripItem,
) {
    let selected = timing::has_timeline_selection(editor) && !editor.is_editing_custom_state();
    let timings = timing::selected_timings(editor);
    let locked_reason =
        tl!("Locked objects cannot be moved or resized. Unlock the object to change it.");
    let selected_locked = timings.iter().any(|(id, _)| {
        editor
            .session
            .course
            .slide(&editor.selection.slide)
            .and_then(|slide| slide.object(id))
            .is_some_and(|(obj, _)| obj.locked)
    });
    let start_reason = if selected_locked {
        locked_reason
    } else {
        tl!("Select an object first")
    };
    let start_label = if timings.len() == 1 {
        let id = &timings[0].0;
        let display_name = editor
            .session
            .course
            .slide(&editor.selection.slide)
            .map_or_else(
                || id.clone(),
                |slide| crate::triggers::object_name(slide, id),
            );
        craft_i18n::fmt(tl!("Start \"{name}\" here"), &[("name", &display_name)])
    } else {
        tl!("Start selected objects here").to_owned()
    };
    if ui
        .add_enabled(selected && !selected_locked, egui::Button::new(start_label))
        .on_disabled_hover_text(start_reason)
        .clicked()
    {
        timing::align_selection(editor, item.start_ms);
        ui.close();
    }
    let end_fits = !timings.is_empty()
        && timings
            .iter()
            .all(|(_, t)| t.start_ms.saturating_add(timing::MIN_BAR_MS) <= item.end_ms);
    let end_enabled = selected && !selected_locked && end_fits;
    let end_reason = if selected_locked {
        locked_reason
    } else if selected {
        tl!("Word ends before the selected object starts")
    } else {
        start_reason
    };
    if ui
        .add_enabled(end_enabled, egui::Button::new(tl!("End here")))
        .on_disabled_hover_text(end_reason)
        .clicked()
    {
        timing::end_selection_at(editor, item.end_ms);
        ui.close();
    }
    let focused = editor.ui.timeline.focused_bullet.clone();
    let bullet_object = focused.and_then(|(id, part)| {
        editor
            .ui
            .timeline
            .cached_objects
            .iter()
            .find(|object| object.id == id && object.bullet_starts_ms.get(part).is_some())
            .map(|object| (object.clone(), part))
    });
    let bullet_locked = bullet_object.as_ref().is_some_and(|(object, _)| {
        editor
            .session
            .course
            .slide(&editor.selection.slide)
            .and_then(|slide| slide.object(&object.id))
            .is_some_and(|(obj, _)| obj.locked)
    });
    let bullet_enabled = !bullet_locked
        && bullet_object.as_ref().is_some_and(|(object, _)| {
            object.by_paragraph_entrance && item.start_ms >= object.timing.start_ms
        });
    let bullet_reason = if bullet_locked {
        locked_reason
    } else {
        match &bullet_object {
            Some((object, _)) if object.by_paragraph_entrance => {
                tl!("Word is before the object starts")
            }
            _ => tl!("Focus a bullet row first"),
        }
    };
    if ui
        .add_enabled(
            bullet_enabled,
            egui::Button::new(tl!("Start this bullet here")),
        )
        .on_disabled_hover_text(bullet_reason)
        .clicked()
    {
        if let Some((object, part)) = &bullet_object {
            let offset = item.start_ms.saturating_sub(object.timing.start_ms);
            bullets::set_bullet(editor, object, *part, offset);
        }
        ui.close();
    }
    if ui.button(tl!("Add cue here")).clicked() {
        add_cue_at(editor, item.start_ms);
        ui.close();
    }
}

/// Open the confirmation for Remove All Cue Points.
pub fn ask_clear_cues(editor: &mut Editor) {
    let cues = owner_cues(editor);
    if cues.is_empty() {
        return;
    }
    let layer = editor.selection.layer.clone();
    let triggers = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .map_or(0, |slide| {
            cues.iter()
                .map(|(id, _, _)| {
                    crate::timeline::count_slide_cue_triggers(slide, layer.as_deref(), id)
                })
                .sum()
        });
    editor.ui.timeline.pending_clear_cues = Some(PendingClearCues {
        slide: editor.selection.slide.clone(),
        layer,
        cues: cues.len(),
        triggers,
    });
}

/// Remove every cue point of the timeline's owner in one undo step.
pub fn clear_cues(editor: &mut Editor, slide: &str, layer: Option<&str>) {
    let Some(s) = editor.session.course.slide(slide) else {
        return;
    };
    let cues = match layer.and_then(|id| s.layer(id)) {
        Some(l) => &l.cue_points,
        None => &s.cue_points,
    };
    let steps: Vec<(String, serde_json::Value)> = cues
        .iter()
        .map(|c| {
            let mut params = json!({ "slide": slide, "cue": c.id });
            if let Some(layer) = layer {
                params["layer"] = json!(layer);
            }
            ("slide.remove_cue".to_owned(), params)
        })
        .collect();
    if !steps.is_empty() {
        editor.run_batch(&steps);
    }
    editor.ui.timeline.slide_cue_selected = None;
}

/// Draw the Remove All Cue Points confirmation while it is pending.
pub fn show_clear_cues_confirm(editor: &mut Editor, ctx: &egui::Context) {
    let Some(pending) = editor.ui.timeline.pending_clear_cues.clone() else {
        return;
    };
    if editor.session.course.slide(&pending.slide).is_none() {
        editor.ui.timeline.pending_clear_cues = None;
        return;
    }
    let message = if pending.triggers == 0 {
        craft_i18n::fmt(
            tl!("Remove all {cues} cue points from this timeline?"),
            &[("cues", &pending.cues.to_string())],
        )
    } else {
        craft_i18n::fmt(
            tl!(
                "Remove all {cues} cue points from this timeline? This also removes {triggers} triggers that use them."
            ),
            &[
                ("cues", &pending.cues.to_string()),
                ("triggers", &pending.triggers.to_string()),
            ],
        )
    };
    let answer = crate::dialog::confirm(
        ctx,
        egui::Id::unique(("coursecraft_dialog", "Remove all cue points?")),
        tl!("Remove all cue points?"),
        &message,
        Actions::new()
            .cancel(tl!("Cancel"))
            .danger(tl!("Remove all")),
    );
    if answer == Some(Action::Primary) {
        clear_cues(editor, &pending.slide, pending.layer.as_deref());
        editor.ui.timeline.pending_clear_cues = None;
    } else if answer.is_some() {
        editor.ui.timeline.pending_clear_cues = None;
    }
}
