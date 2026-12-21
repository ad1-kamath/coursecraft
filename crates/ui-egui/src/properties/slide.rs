use super::{
    PropertiesState, configure_duration_drag, duration_ms_drag_sized, finish, inspector_row,
    inspector_section_header, inspector_separator, is_committed, prepare, secs_to_clamped_ms,
    show_color_field, show_paired_committed_row,
};
use crate::Editor;
use coursecraft_course::{AnimEffect, Easing, MotionPathRestart, RevisitMode};
use egui::{CornerRadius, RichText, Stroke, TextEdit, Ui, vec2};
use serde_json::Value as Json;

/// One Entrance or Exit card of the Animate panel (`anim_panel`): a change sets
/// `action_to_run` to the `object.set_animation` call for `obj_id`.
#[allow(clippy::too_many_arguments)]
fn show_anim_row(
    ui: &mut Ui,
    title: &str,
    which: &'static str,
    effect_str: &mut String,
    fx: &mut AnimEffect,
    duration_ms: &mut u32,
    easing: &mut Easing,
    (sequence, has_text, spotlight): (&mut coursecraft_course::Sequence, bool, bool),
    slide_id: &str,
    obj_id: &str,
    action_to_run: &mut Option<(&'static str, Json)>,
    pv: &mut crate::anim_preview::PreviewState,
    preview: &mut Option<crate::anim_panel::PanelPreview>,
) {
    inspector_section_header(ui, title);
    let changed = crate::anim_panel::show_card(
        ui,
        which,
        crate::anim_panel::CardState {
            effect: effect_str,
            fx,
            duration_ms,
            easing,
            sequence: has_text.then_some(&mut *sequence),
            spotlight,
        },
        pv,
        preview,
    );
    if changed {
        *action_to_run = Some(with_sequence(
            animation_command(
                which,
                effect_str,
                fx,
                *duration_ms,
                *easing,
                slide_id,
                obj_id,
            ),
            *sequence,
        ));
        if pv.auto && effect_str.as_str() != "none" {
            *preview = Some(crate::anim_panel::PanelPreview::Play);
        }
    }
}

/// Start the canvas preview a card asked for, on the selected objects.
fn run_card_preview(
    editor: &mut Editor,
    ctx: &egui::Context,
    exit: bool,
    preview: Option<crate::anim_panel::PanelPreview>,
) {
    let slide = editor.selection.slide.clone();
    let ids = editor.selection.ids();
    apply_card_preview(
        &mut editor.ui.anim_preview,
        &editor.ui.properties,
        (&slide, ids),
        ctx,
        exit,
        preview,
    );
}

/// [`run_card_preview`] on borrowed parts of the editor.
fn apply_card_preview(
    pv: &mut crate::anim_preview::PreviewState,
    props: &PropertiesState,
    (slide, ids): (&str, Vec<String>),
    ctx: &egui::Context,
    exit: bool,
    preview: Option<crate::anim_panel::PanelPreview>,
) {
    apply_card_preview_for(pv, props, (slide, ids, None), ctx, exit, preview);
}

fn apply_card_preview_for(
    pv: &mut crate::anim_preview::PreviewState,
    props: &PropertiesState,
    (slide, ids, group): (&str, Vec<String>, Option<&str>),
    ctx: &egui::Context,
    exit: bool,
    preview: Option<crate::anim_panel::PanelPreview>,
) {
    let Some(preview) = preview else {
        return;
    };
    let (effect, fx, duration_ms, easing) = if exit {
        (
            &props.exit_effect,
            &props.exit_fx,
            props.exit_duration_ms,
            props.exit_easing,
        )
    } else {
        (
            &props.entrance_effect,
            &props.entrance_fx,
            props.entrance_duration_ms,
            props.entrance_easing,
        )
    };
    let slot = crate::anim_preview::Slot::of_exit(exit);
    match preview {
        crate::anim_panel::PanelPreview::Play => {
            if effect.as_str() == "none" {
                return;
            }
            let sequence = if exit {
                props.exit_sequence
            } else {
                props.entrance_sequence
            };
            let animation = coursecraft_course::Animation {
                effect: fx.switched_to(effect),
                duration_ms,
                easing,
                sequence,
                paragraph_starts_ms: if !exit
                    && sequence == coursecraft_course::Sequence::ByParagraph
                {
                    props.entrance_paragraph_starts_ms.clone()
                } else {
                    None
                },
            };
            if let Some(gid) = group {
                pv.play_group(slide, ids, gid.to_owned(), slot, animation);
            } else {
                pv.play(slide, ids, slot, animation);
            }
        }
        crate::anim_panel::PanelPreview::Hover(hovered) => {
            let duration = if effect.as_str() == "none" {
                hovered.def().map_or(500, |d| d.default_duration_ms)
            } else {
                duration_ms
            };
            if let Some(gid) = group {
                pv.hover_group(
                    slide,
                    ids,
                    gid.to_owned(),
                    slot,
                    hovered,
                    duration,
                    easing,
                    ctx.cumulative_pass_nr(),
                );
            } else {
                pv.hover(
                    slide,
                    ids,
                    slot,
                    hovered,
                    duration,
                    easing,
                    ctx.cumulative_pass_nr(),
                );
            }
        }
    }
}

/// Where a new motion path starts on the timeline: at `playhead` when it is inside the
/// object's time on screen, else at the object's start (as a new emphasis does).
pub(crate) fn path_start_at(playhead: u32, timing: &coursecraft_course::Timing) -> u32 {
    let inside = playhead >= timing.start_ms && timing.end_ms.is_none_or(|end| playhead < end);
    if inside { playhead } else { timing.start_ms }
}

/// `cmd` (an `object.set_animation` call) with the animation's text `sequence` set.
pub(crate) fn with_sequence(
    mut cmd: (&'static str, Json),
    sequence: coursecraft_course::Sequence,
) -> (&'static str, Json) {
    if !sequence.is_as_one()
        && let Some(anim) = cmd.1.get_mut("animation").and_then(Json::as_object_mut)
    {
        anim.insert("sequence".to_owned(), serde_json::json!(sequence));
    }
    cmd
}

/// The `object.set_animation` call for one row of the Animations section.
///
/// The engine stores an [`coursecraft_course::Animation`]: the effect (with
/// its options) nested under `effect`, plus duration and easing. `none`
/// clears the animation.
pub(crate) fn animation_command(
    which: &'static str,
    effect: &str,
    options: &AnimEffect,
    duration_ms: u32,
    easing: Easing,
    slide_id: &str,
    obj_id: &str,
) -> (&'static str, Json) {
    let animation = if effect == "none" {
        Json::Null
    } else {
        // The chosen effect with every option of `options` it also takes.
        serde_json::json!({
            "effect": options.switched_to(effect),
            "duration_ms": duration_ms.clamp(1, 60_000),
            "easing": easing,
        })
    };
    (
        "object.set_animation",
        serde_json::json!({
            "slide": slide_id,
            "object": obj_id,
            "which": which,
            "animation": animation,
        }),
    )
}

pub(super) fn show_animate_tab(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    show_animate_cards(editor, ui, actions_to_run, true);
}

/// The Animation settings panel's cards: the Animate inspector's, without the slide transition.
pub(super) fn show_animation_cards(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    show_animate_cards(editor, ui, actions_to_run, false);
}

/// The Transition settings panel's card: the slide's transition, as in the Animate inspector.
pub(super) fn show_transition_cards(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    if editor.ui.master_view {
        ui.label(
            RichText::new(crate::tl!("Slide masters have no transition.")).color(p.text_secondary),
        );
        return;
    }
    if editor.is_editing_custom_state() {
        ui.label(RichText::new(crate::STATE_LOCK_TOOLTIP).color(p.text_secondary));
        return;
    }
    if let Some(slide) = editor.session.course.slide(&editor.selection.slide) {
        let mut action = None;
        show_transition_section(&mut editor.ui.properties, slide, ui, &mut action);
        if let Some(act) = action {
            actions_to_run.push(act);
        }
    }
}

fn show_animate_cards(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
    with_transition: bool,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let state_edit_locked = editor.is_editing_custom_state();
    if state_edit_locked {
        ui.label(RichText::new(crate::STATE_LOCK_TOOLTIP).color(p.text_secondary));
        ui.add_space(6.0);
    }

    ui.add_enabled_ui(!state_edit_locked, |ui| {
        let selected_group = editor.selected_group_for_animation();
        if let Some(gid) = selected_group {
            show_group_animations_section(editor, ui, &gid, actions_to_run);
        } else if editor.selection.is_multi() {
            let slide_id = editor.selection.slide.clone();
            let ids = editor.selection.ids();
            // Only spotlights selected: their cards allow only the spotlight's effects.
            let all_spotlights = editor.session.course.slide(&slide_id).is_some_and(|s| {
                !ids.is_empty()
                    && ids.iter().all(|id| {
                        s.object(id).is_some_and(|(o, _)| {
                            matches!(o.kind, coursecraft_course::ObjectKind::Spotlight { .. })
                        })
                    })
            });
            auto_preview_toggle(ui, &mut editor.ui.anim_preview.auto);
            let props = &mut editor.ui.properties;
            let pv = &mut editor.ui.anim_preview;
            let mut entrance_action: Option<(&'static str, Json)> = None;
            let mut exit_action: Option<(&'static str, Json)> = None;
            let (mut entrance_preview, mut exit_preview) = (None, None);
            show_anim_row(
                ui,
                "Entrance animation",
                "entrance",
                &mut props.entrance_effect,
                &mut props.entrance_fx,
                &mut props.entrance_duration_ms,
                &mut props.entrance_easing,
                (&mut props.entrance_sequence, true, all_spotlights),
                &slide_id,
                "",
                &mut entrance_action,
                pv,
                &mut entrance_preview,
            );
            inspector_separator(ui);
            show_anim_row(
                ui,
                "Exit animation",
                "exit",
                &mut props.exit_effect,
                &mut props.exit_fx,
                &mut props.exit_duration_ms,
                &mut props.exit_easing,
                (&mut props.exit_sequence, true, all_spotlights),
                &slide_id,
                "",
                &mut exit_action,
                pv,
                &mut exit_preview,
            );
            run_card_preview(editor, ui.ctx(), false, entrance_preview);
            run_card_preview(editor, ui.ctx(), true, exit_preview);
            let props = &mut editor.ui.properties;
            if entrance_action.is_some() {
                for id in &ids {
                    actions_to_run.push(with_sequence(
                        animation_command(
                            "entrance",
                            &props.entrance_effect,
                            &props.entrance_fx,
                            props.entrance_duration_ms,
                            props.entrance_easing,
                            &slide_id,
                            id,
                        ),
                        props.entrance_sequence,
                    ));
                }
            }
            if exit_action.is_some() {
                for id in &ids {
                    actions_to_run.push(with_sequence(
                        animation_command(
                            "exit",
                            &props.exit_effect,
                            &props.exit_fx,
                            props.exit_duration_ms,
                            props.exit_easing,
                            &slide_id,
                            id,
                        ),
                        props.exit_sequence,
                    ));
                }
            }
        } else if editor.selection.object.is_some() {
            show_animations_section(editor, ui, actions_to_run);
        } else {
            ui.vertical_centered(|ui| {
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Select an object to animate it")
                        .color(p.text_secondary)
                        .size(coursecraft_render::SIZE_BODY),
                );
                ui.add_space(8.0);
            });
        }

        if with_transition && !editor.ui.master_view {
            inspector_separator(ui);
            inspector_section_header(ui, "Transition");
            if let Some(slide) = editor.session.course.slide(&editor.selection.slide) {
                let mut action = None;
                show_transition_section(&mut editor.ui.properties, slide, ui, &mut action);
                if let Some(act) = action {
                    actions_to_run.push(act);
                }
            }
        }
    })
    .response
    .on_disabled_hover_text(crate::STATE_LOCK_TOOLTIP);
}

/// The Slide Properties settings panel (`docs/ui/panels.md`): Background, Slide options
/// and Player overrides for the selected slide, sharing controls with the Slide inspector.
pub(crate) fn show_slide_properties_panel(editor: &mut Editor, ui: &mut Ui) {
    super::prepare(editor, ui);
    let mut actions_to_run: Vec<(&'static str, Json)> = Vec::new();
    let avail_w = ui.available_width();
    let inner_w = (avail_w - 2.0 * coursecraft_render::PANEL_MARGIN).max(40.0);
    egui::ScrollArea::vertical()
        .id_salt("slide_properties_panel_scroll")
        .max_width(avail_w)
        .max_height(ui.available_height())
        .animated(false)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(coursecraft_render::PANEL_MARGIN);
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(
                    coursecraft_render::PANEL_MARGIN as i8,
                    0,
                ))
                .show(ui, |ui| {
                    ui.set_max_width(inner_w);
                    ui.spacing_mut().text_edit_width = ui
                        .spacing()
                        .text_edit_width
                        .min((inner_w - super::LABEL_COL_WIDTH - 16.0).max(40.0));
                    show_slide_properties_panel_inner(editor, ui, &mut actions_to_run);
                });
            ui.add_space(coursecraft_render::PANEL_MARGIN);
        });
    super::finish(editor, actions_to_run);
}

fn show_slide_properties_panel_inner(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let slide_id = editor.selection.slide.clone();
    if editor.ui.feedback_layouts_view || editor.session.course.is_feedback_layouts(&slide_id) {
        let p = coursecraft_render::palette(ui.ctx());
        ui.label(
            RichText::new(crate::tl!(
                "Feedback layouts have no slide settings. Edit the selected layout layer instead."
            ))
            .color(p.text_secondary),
        );
        return;
    }
    let Some(is_master) = editor
        .session
        .course
        .slide(&slide_id)
        .map(|slide| editor.session.course.master(&slide.id).is_some())
    else {
        let p = coursecraft_render::palette(ui.ctx());
        let msg = if editor.ui.story_view {
            crate::tl!("Select a slide to edit its properties.")
        } else {
            crate::tl!("No slide selected")
        };
        ui.label(RichText::new(msg).color(p.text_secondary));
        return;
    };

    let bool_names = crate::course_settings::bool_variable_names(&editor.session.course);
    let show_notes = show_inline_notes_fallback(editor);

    // 1. Background
    let mut state = std::mem::take(&mut editor.ui.panels);
    crate::panels::section_header(&mut state, ui, crate::panels::Section::SlideBackground);
    editor.ui.panels = state;
    if let Some(slide) = editor.session.course.slide(&slide_id) {
        let has_master = slide
            .master
            .as_deref()
            .is_some_and(|id| editor.session.course.master(id).is_some());
        if let Some(act) = show_slide_background_controls(
            &mut editor.ui.properties,
            slide,
            ui,
            is_master,
            has_master,
        ) {
            actions_to_run.push(act);
        }
    }

    // 2. Slide options
    inspector_separator(ui);
    let mut state = std::mem::take(&mut editor.ui.panels);
    crate::panels::section_header(&mut state, ui, crate::panels::Section::SlideOptions);
    editor.ui.panels = state;
    if !is_master {
        show_master_picker_row(editor, ui, &slide_id, actions_to_run);
    }
    let mut mouse_requested = false;
    let mut narrate_requested = false;
    let title_placeholder_follow = editor
        .session
        .course
        .slide(&slide_id)
        .filter(|slide| !is_master && editor.session.course.slide_has_title_source(slide))
        .map(|slide| editor.session.course.slide_follows_title_box(slide));
    if let Some(slide) = editor.session.course.slide(&slide_id) {
        if let Some(act) = show_slide_options_controls(
            &mut editor.ui.properties,
            slide,
            ui,
            is_master,
            title_placeholder_follow,
        ) {
            actions_to_run.push(act);
        }
        if !is_master {
            show_slide_cursor_row(slide, ui, &mut mouse_requested);
        }
        if !is_master
            && show_notes
            && let Some(act) = notes_editor(
                ui,
                &mut editor.ui.properties,
                slide,
                &mut narrate_requested,
                52.0,
            )
        {
            actions_to_run.push(act);
        }
    }

    // 3. Player overrides
    inspector_separator(ui);
    let mut state = std::mem::take(&mut editor.ui.panels);
    crate::panels::section_header(&mut state, ui, crate::panels::Section::SlidePlayer);
    editor.ui.panels = state;
    if let Some(slide) = editor.session.course.slide(&slide_id) {
        if is_master {
            let p = coursecraft_render::palette(ui.ctx());
            ui.label(
                RichText::new(crate::tl!(
                    "Slide masters do not have per-slide player overrides."
                ))
                .color(p.text_secondary),
            );
        } else {
            show_slide_player_controls(slide, ui, &bool_names, actions_to_run);
        }
    }

    if narrate_requested {
        editor.open_narration_from_notes(&slide_id);
    }
    if mouse_requested {
        crate::cursor_dialog::open_cursor_dialog(editor);
    }
}

fn show_master_picker_row(
    editor: &mut Editor,
    ui: &mut Ui,
    slide_id: &str,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let masters = editor.session.course.masters.clone();
    if masters.is_empty() {
        inspector_row(ui, "Master", |ui| {
            if crate::quiet_button(ui, "Create a master", crate::QuietTone::Accent, true).clicked()
            {
                editor.enter_master_view();
            }
        });
        return;
    }
    let current = editor
        .session
        .course
        .slide(slide_id)
        .and_then(|slide| slide.master.clone());
    let selected_label = current
        .as_deref()
        .map(|id| crate::slides::master_display_name(&editor.session.course, id))
        .unwrap_or_else(|| "None".to_owned());
    let mut set_to: Option<Option<String>> = None;
    let mut hovered_master: Option<Option<String>> = None;
    inspector_row(ui, "Master", |ui| {
        let rem_w = ui.available_width().max(30.0);
        crate::widgets::styled_combo(ui, "prop_master", rem_w)
            .selected_text(selected_label)
            .show_ui(ui, |ui| {
                let none_resp = ui.selectable_label(current.is_none(), "None");
                if none_resp.hovered() {
                    hovered_master = Some(None);
                }
                if none_resp.clicked() {
                    set_to = Some(None);
                    ui.close();
                }
                for (master_idx, is_layout) in
                    crate::slides::master_panel_rows(&editor.session.course)
                {
                    let Some(master) = masters.get(master_idx) else {
                        continue;
                    };
                    // A layout reads indented under its master.
                    let label = if is_layout {
                        format!("    {}", master.title)
                    } else {
                        master.title.clone()
                    };
                    let resp =
                        ui.selectable_label(current.as_deref() == Some(master.id.as_str()), label);
                    if resp.hovered() {
                        hovered_master = Some(Some(master.id.clone()));
                    }
                    if resp.clicked() {
                        set_to = Some(Some(master.id.clone()));
                        ui.close();
                    }
                }
            });
    });
    if let Some(master) = set_to {
        editor.ui.hover_preview.clear();
        actions_to_run.push((
            "slide.set_master",
            serde_json::json!({ "slides": [slide_id], "master": master }),
        ));
    } else if let Some(master_id) = hovered_master {
        let rev = editor.session.revision;
        let slide_key = editor.selection.slide.clone();
        editor.ui.hover_preview.hover(
            ui.ctx(),
            crate::hover_preview::HoverTarget::SlideLayout(master_id),
            rev,
            &slide_key,
        );
    }
}

pub(super) fn show_slide_tab(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let slide_id = editor.selection.slide.clone();
    // The feedback layouts slide is not a play slide: it has no slide-level
    // settings (no master, duration, player overrides or notes). Its layers
    // are edited as layers.
    if editor.ui.feedback_layouts_view || editor.session.course.is_feedback_layouts(&slide_id) {
        let p = coursecraft_render::palette(ui.ctx());
        ui.label(
            RichText::new(crate::tl!(
                "Feedback layouts have no slide settings. Edit the selected layout layer instead."
            ))
            .color(p.text_secondary),
        );
        return;
    }
    let Some(is_master) = editor
        .session
        .course
        .slide(&slide_id)
        .map(|slide| editor.session.course.master(&slide.id).is_some())
    else {
        let p = coursecraft_render::palette(ui.ctx());
        let msg = if editor.ui.story_view {
            crate::tl!("Select a slide to edit its properties.")
        } else {
            crate::tl!("No slide selected")
        };
        ui.label(RichText::new(msg).color(p.text_secondary));
        return;
    };

    if editor.ui.story_view && !editor.selection.also_slides.is_empty() {
        let p = coursecraft_render::palette(ui.ctx());
        ui.label(
            RichText::new(crate::tl!("Showing properties for the focused slide."))
                .color(p.text_secondary),
        );
        ui.add_space(4.0);
    }

    if !is_master {
        show_master_picker_row(editor, ui, &slide_id, actions_to_run);
        inspector_separator(ui);
    }

    let has_question = editor
        .session
        .course
        .slide(&slide_id)
        .is_some_and(|slide| slide.question.is_some());
    if has_question {
        inspector_section_header(ui, "Question");
        crate::question::show_question_section(editor, ui, actions_to_run);
        inspector_separator(ui);
    }

    let Some(slide) = editor.session.course.slide(&slide_id) else {
        ui.label("No slide selected");
        return;
    };

    // A draw slide edits its bank and count here (through draw.update).
    if let Some(draw) = slide.draw.clone() {
        inspector_section_header(ui, "Draw");
        let banks = editor.session.course.banks.clone();
        let current_label = banks
            .iter()
            .find(|bank| bank.id == draw.bank)
            .map(|bank| bank.title.clone())
            .unwrap_or_else(|| draw.bank.clone());
        let bank_size = banks
            .iter()
            .find(|bank| bank.id == draw.bank)
            .map_or(0, |bank| bank.slides.len());
        let mut set_bank: Option<String> = None;
        inspector_row(ui, "Bank", |ui| {
            let rem_w = ui.available_width().max(30.0);
            crate::widgets::styled_combo(ui, "prop_draw_bank", rem_w)
                .selected_text(current_label)
                .show_ui(ui, |ui| {
                    for bank in &banks {
                        if ui
                            .selectable_label(draw.bank == bank.id, &bank.title)
                            .clicked()
                        {
                            set_bank = Some(bank.id.clone());
                            ui.close();
                        }
                    }
                });
        });
        if let Some(bank_id) = set_bank {
            actions_to_run.push((
                "draw.update",
                serde_json::json!({ "slide": slide_id, "bank": bank_id }),
            ));
        }
        // The widget clamps the count to the bank's size.
        let max_count = bank_size.max(1) as u32;
        let mut count_rect = None;
        inspector_row(ui, "Count", |ui| {
            let id = ui.make_persistent_id("prop_draw_count");
            let (resp, committed) = crate::grid_panel::committed_drag(ui, id, draw.count, |d| {
                d.speed(1.0).range(1..=max_count)
            });
            count_rect = Some(resp.rect);
            if let Some(count) = committed {
                actions_to_run.push((
                    "draw.update",
                    serde_json::json!({ "slide": slide_id, "count": count }),
                ));
            }
        });
        if let Some(rect) = count_rect {
            editor.ui.properties.draw_count_rect = Some(rect);
        }
        inspector_separator(ui);
    }

    // The pinned inspector header already reads "Slide"; don't repeat it as a caption.
    let mut narrate_requested = false;
    let mut mouse_requested = false;
    let bool_names = crate::course_settings::bool_variable_names(&editor.session.course);
    let show_notes = show_inline_notes_fallback(editor);
    let has_master = slide
        .master
        .as_deref()
        .is_some_and(|id| editor.session.course.master(id).is_some());
    let title_placeholder_follow = (!is_master
        && editor.session.course.slide_has_title_source(slide))
    .then(|| editor.session.course.slide_follows_title_box(slide));
    if let Some(act) = show_slide_properties(
        &mut editor.ui.properties,
        slide,
        ui,
        is_master,
        has_master,
        title_placeholder_follow,
        &mut narrate_requested,
        &mut mouse_requested,
        &bool_names,
        show_notes,
    ) {
        actions_to_run.push(act);
    }
    if narrate_requested {
        editor.open_narration_from_notes(&slide_id);
    }
    if mouse_requested {
        crate::cursor_dialog::open_cursor_dialog(editor);
    }
}

pub(super) fn show_course_tab(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    // The pinned inspector header already reads "Course"; don't repeat it as a caption.
    let title = editor.session.course.title.clone();
    let slide_count = editor.session.course.slides().count();
    let quiz = editor.session.course.quiz;

    inspector_row(ui, "Title", |ui| {
        let rem_w = ui.available_width().max(30.0);
        let r = ui.add_sized(
            [rem_w, coursecraft_render::CONTROL_COMPACT],
            TextEdit::singleline(&mut editor.ui.properties.course_title)
                .id_salt("course_inspector_title"),
        );
        let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (r.lost_focus() || enter) && editor.ui.properties.course_title.trim() != title.as_str() {
            actions_to_run.push((
                "course.update",
                serde_json::json!({ "title": editor.ui.properties.course_title.trim() }),
            ));
        }
    });
    inspector_row(ui, "Slides", |ui| {
        let count_u64 = u64::try_from(slide_count).unwrap_or(u64::MAX);
        ui.label(crate::i18n::I18N.trn(crate::i18n::current(), count_u64, "1 slide", "{n} slides"));
    });
    let slide_size = editor.session.course.slide_size;
    let ratio = crate::slide_size_dialog::format_aspect_ratio(slide_size.w, slide_size.h);
    inspector_row(ui, "Slide size", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} × {} px ({ratio})", slide_size.w, slide_size.h));
            if ui.button("Change…").clicked() {
                editor.open_slide_size_dialog();
            }
        });
    });
    if let Some(q) = quiz {
        inspector_row(ui, "Pass mark", |ui| {
            ui.label(format!("{}%", q.passing_percent));
        });
    }
    inspector_row(ui, tl!("Tracking"), |ui| {
        ui.add(
            egui::Label::new(crate::tracking_ui::tracking_summary(&editor.session.course)).wrap(),
        );
    });

    inspector_separator(ui);
    ui.horizontal(|ui| {
        if ui.button("Course settings…").clicked() {
            editor.ui.course_settings.open_resources = false;
            editor.ui.course_settings.tab = crate::course_settings::CourseSettingsTab::General;
            crate::panels::open_at(
                editor,
                crate::dock::Panel::CoursePlayer,
                Some(crate::panels::Section::CourseGeneral),
            );
        }
        if ui.button("Theme…").clicked() {
            crate::panels::open_at(
                editor,
                crate::dock::Panel::Theme,
                Some(crate::panels::Section::ThemeColors),
            );
        }
    });
}

fn show_slide_options_controls(
    props: &mut PropertiesState,
    slide: &coursecraft_course::Slide,
    ui: &mut Ui,
    is_master: bool,
    title_placeholder_follow: Option<bool>,
) -> Option<(&'static str, Json)> {
    let mut action_to_run = None;

    inspector_row(ui, "Slide title", |ui| {
        let rem_w = ui.available_width().max(30.0);
        let r = ui.add_sized(
            [rem_w, coursecraft_render::CONTROL_COMPACT],
            TextEdit::singleline(&mut props.slide_title)
                .desired_width(rem_w)
                .id_salt("prop_slide_title"),
        );
        props.slide_title_rect = Some(r.rect);
        if is_committed(&r, ui)
            && !props.slide_title.trim().is_empty()
            && props.slide_title.trim() != slide.title
        {
            action_to_run = Some((
                "slide.update",
                serde_json::json!({
                    "slide": slide.id,
                    "title": props.slide_title.trim(),
                }),
            ));
        }
    });

    props.slide_title_from_slide_rect = None;
    if let Some(mut follow) = title_placeholder_follow {
        inspector_row(ui, "", |ui| {
            let p = coursecraft_render::palette(ui.ctx());
            ui.vertical(|ui| {
                let caption = if slide.question.is_some() {
                    tl!("Renames this slide when you edit its question text.")
                } else {
                    tl!("Renames this slide when you edit its title box.")
                };
                let r = ui
                    .checkbox(&mut follow, tl!("Use the title on the slide"))
                    .on_hover_text(caption);
                props.slide_title_from_slide_rect = Some(r.rect);
                ui.add(
                    egui::Label::new(coursecraft_render::small(caption).color(p.text_secondary))
                        .wrap(),
                );
                if r.changed() {
                    action_to_run = Some((
                        "slide.update",
                        serde_json::json!({
                            "slide": slide.id,
                            "title_from_slide": follow,
                        }),
                    ));
                }
            });
        });
    }

    if !is_master {
        inspector_row(ui, "Duration", |ui| {
            let rem_w = ui.available_width().max(30.0);
            let r = duration_ms_drag_sized(
                ui,
                [rem_w, coursecraft_render::CONTROL_COMPACT],
                &mut props.slide_duration_ms,
                100..=86_400_000,
                0.1,
            );
            let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (r.drag_stopped() || r.lost_focus() || enter)
                && props.slide_duration_ms != slide.duration_ms
            {
                action_to_run = Some((
                    "slide.update",
                    serde_json::json!({
                        "slide": slide.id,
                        "duration_ms": props.slide_duration_ms,
                    }),
                ));
            }
        });

        inspector_row(ui, "When revisiting", |ui| {
            let label = match props.slide_revisit {
                RevisitMode::Auto => "Automatic",
                RevisitMode::Reset => "Start over",
                RevisitMode::Resume => "Resume where it left off",
            };
            let mut chosen = props.slide_revisit;
            let rem_w = ui.available_width().max(90.0);
            crate::widgets::styled_combo(ui, "prop_slide_revisit", rem_w)
                .selected_text(label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, RevisitMode::Auto, "Automatic");
                    ui.selectable_value(&mut chosen, RevisitMode::Reset, "Start over");
                    ui.selectable_value(
                        &mut chosen,
                        RevisitMode::Resume,
                        "Resume where it left off",
                    );
                });
            if chosen != props.slide_revisit {
                props.slide_revisit = chosen;
                let value = match chosen {
                    RevisitMode::Auto => "auto",
                    RevisitMode::Reset => "reset",
                    RevisitMode::Resume => "resume",
                };
                action_to_run = Some((
                    "slide.update",
                    serde_json::json!({
                        "slide": slide.id,
                        "revisit": value,
                    }),
                ));
            }
        });

        inspector_row(ui, "", |ui| {
            let mut hide = slide.hide_from_menu;
            let resp = ui
                .checkbox(&mut hide, tl!("Hide slide from navigation"))
                .on_hover_text(tl!(
                    "Leaves the slide out of the player's slide menu; it still plays in order"
                ));
            if resp.changed() {
                action_to_run = Some((
                    "slide.update",
                    serde_json::json!({
                        "slide": slide.id,
                        "hide_from_menu": hide,
                    }),
                ));
            }
        });
    }

    action_to_run
}

fn show_slide_cursor_row(
    slide: &coursecraft_course::Slide,
    ui: &mut Ui,
    mouse_requested: &mut bool,
) {
    inspector_row(ui, "Mouse cursor", |ui| {
        let summary = crate::cursor_dialog::cursor_summary(slide.cursor.as_ref());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(crate::tl!("Change…")).clicked() {
                *mouse_requested = true;
            }
            ui.add(egui::Label::new(summary.as_str()).truncate())
                .on_hover_text(summary);
        });
    });
}

fn show_slide_background_controls(
    props: &mut PropertiesState,
    slide: &coursecraft_course::Slide,
    ui: &mut Ui,
    is_master: bool,
    has_master: bool,
) -> Option<(&'static str, Json)> {
    let mut action_to_run = None;
    if !is_master {
        inspector_row(ui, "", |ui| {
            let mut hide = has_master && slide.hide_master_graphics;
            let resp = ui.add_enabled(
                has_master,
                egui::Checkbox::new(&mut hide, tl!("Hide background graphics")),
            );
            let changed = resp.changed();
            if has_master {
                resp.on_hover_text(tl!(
                    "Leaves the master's objects off this slide; its background still applies"
                ));
            } else {
                resp.on_disabled_hover_text(tl!("This slide has no master"));
            }
            if changed {
                action_to_run = Some((
                    "slide.update",
                    serde_json::json!({
                        "slide": slide.id,
                        "hide_master_graphics": hide,
                    }),
                ));
            }
        });
    }

    inspector_row(ui, "Background", |ui| {
        let (cr, valid_color) =
            show_color_field(ui, "", &mut props.slide_background, "prop_slide_bg");
        if is_committed(&cr, ui)
            && valid_color
            && slide.background.as_ref().map(|c| c.0.as_str())
                != Some(props.slide_background.trim())
        {
            action_to_run = Some((
                "slide.set_background",
                serde_json::json!({
                    "slide": slide.id,
                    "background": props.slide_background.trim(),
                }),
            ));
        }
    });
    // On its own row: beside the colour field it overflows the panel.
    // A gradient/picture `background_fill` counts too, or a gradient-only slide
    // could never be reset to the theme from here (BH-A15).
    if slide.background.is_some() || slide.background_fill.is_some() {
        inspector_row(ui, "", |ui| {
            if ui.button("Use theme").clicked() {
                action_to_run = Some((
                    "slide.set_background",
                    serde_json::json!({
                        "slide": slide.id,
                        "background": serde_json::Value::Null,
                        "fill_style": serde_json::Value::Null,
                    }),
                ));
            }
        });
    }
    action_to_run
}

fn show_slide_player_controls(
    slide: &coursecraft_course::Slide,
    ui: &mut Ui,
    bool_names: &[String],
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    show_slide_player_chrome_controls(slide, ui, bool_names, actions_to_run);
    show_slide_swipe_controls(slide, ui, actions_to_run);
}

fn show_slide_player_chrome_controls(
    slide: &coursecraft_course::Slide,
    ui: &mut Ui,
    bool_names: &[String],
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let mut action_to_run = None;
    inspector_row(ui, "Next unlocks", |ui| {
        let current = slide
            .player
            .as_ref()
            .and_then(|overrides| overrides.next_requires.as_ref());
        if let Some(choice) = crate::course_settings::next_rule_editor(
            ui,
            "prop_slide_next",
            current,
            true,
            true,
            bool_names,
        ) {
            action_to_run = Some((
                "slide.set_player_overrides",
                serde_json::json!({ "slide": slide.id, "next_requires": choice }),
            ));
        }
    });
    let overrides = slide.player.clone().unwrap_or_default();
    ui.label(RichText::new("Player on this slide").strong());
    for (key, label, value, on_label, off_label) in [
        ("show_bar", "Player bar", overrides.show_bar, "On", "Off"),
        (
            "show_nav",
            "Navigation buttons",
            overrides.show_nav,
            "Show",
            "Hide",
        ),
        (
            "show_seekbar",
            "Seekbar",
            overrides.show_seekbar,
            "Show",
            "Hide",
        ),
        (
            "show_menu",
            "Slide menu",
            overrides.show_menu,
            "Show",
            "Hide",
        ),
    ] {
        player_override_row(
            ui,
            &slide.id,
            key,
            label,
            value,
            on_label,
            off_label,
            &mut action_to_run,
        );
    }
    if let Some(act) = action_to_run {
        actions_to_run.push(act);
    }
}

fn show_slide_swipe_controls(
    slide: &coursecraft_course::Slide,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let mut action_to_run = None;
    let overrides = slide.player.clone().unwrap_or_default();
    for (key, label, value) in [
        ("swipe_prev", "Swipe Previous", overrides.swipe_prev),
        ("swipe_next", "Swipe Next", overrides.swipe_next),
    ] {
        player_override_row(
            ui,
            &slide.id,
            key,
            label,
            value,
            "On",
            "Off",
            &mut action_to_run,
        );
    }
    if let Some(act) = action_to_run {
        actions_to_run.push(act);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn show_slide_properties(
    props: &mut PropertiesState,
    slide: &coursecraft_course::Slide,
    ui: &mut Ui,
    is_master: bool,
    has_master: bool,
    title_placeholder_follow: Option<bool>,
    narrate_requested: &mut bool,
    mouse_requested: &mut bool,
    bool_names: &[String],
    show_notes: bool,
) -> Option<(&'static str, Json)> {
    let mut action_to_run = None;
    if let Some(act) =
        show_slide_options_controls(props, slide, ui, is_master, title_placeholder_follow)
    {
        action_to_run = Some(act);
    }
    if let Some(act) = show_slide_background_controls(props, slide, ui, is_master, has_master) {
        action_to_run = Some(act);
    }
    if !is_master {
        let mut player_actions = Vec::new();
        show_slide_player_chrome_controls(slide, ui, bool_names, &mut player_actions);
        if let Some(act) = player_actions.into_iter().next() {
            action_to_run = Some(act);
        }
        // With the Notes panel open the notes live there instead of duplicating them here.
        if show_notes && let Some(act) = notes_editor(ui, props, slide, narrate_requested, 52.0) {
            action_to_run = Some(act);
        }
        // The swipe switches and Mouse cursor sit below the notes so the notes
        // (and its Narrate button) stay in the first screenful of the inspector.
        let mut swipe_actions = Vec::new();
        show_slide_swipe_controls(slide, ui, &mut swipe_actions);
        if let Some(act) = swipe_actions.into_iter().next() {
            action_to_run = Some(act);
        }
        show_slide_cursor_row(slide, ui, mouse_requested);
    }
    action_to_run
}

/// The slide's notes, full width: a "Notes" caption with Narrate…, then the
/// text, at least `height` tall. Shared by the Slide inspector and the Notes panel.
fn notes_editor(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide: &coursecraft_course::Slide,
    narrate_requested: &mut bool,
    height: f32,
) -> Option<(&'static str, Json)> {
    let p = coursecraft_render::palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(coursecraft_render::body(tl!("Notes")).color(p.text_secondary));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::quiet_button(ui, tl!("Narrate…"), crate::QuietTone::Accent, true).clicked()
            {
                *narrate_requested = true;
            }
        });
    });
    let r = ui.add_sized(
        [ui.available_width(), height.max(52.0)],
        TextEdit::multiline(&mut props.slide_notes)
            .id_salt("prop_slide_notes")
            .desired_rows(3),
    );
    (is_committed(&r, ui) && props.slide_notes != slide.notes).then(|| {
        (
            "slide.update",
            serde_json::json!({
                "slide": slide.id,
                "notes": props.slide_notes.trim(),
            }),
        )
    })
}

/// The Notes dock panel: the current slide's notes, filling the panel.
pub fn show_notes_panel(editor: &mut Editor, ui: &mut Ui) {
    prepare(editor, ui);
    let slide_id = editor.selection.slide.clone();
    let Some(slide) = editor.session.course.slide(&slide_id) else {
        ui.add_space(8.0);
        ui.label(tl!("Select a slide to write its notes."));
        return;
    };
    let mut actions_to_run = Vec::new();
    let mut narrate_requested = false;
    egui::Frame::NONE
        .inner_margin(egui::Margin::same(coursecraft_render::PANEL_MARGIN as i8))
        .show(ui, |ui| {
            let height = ui.available_height() - 28.0;
            if let Some(act) = notes_editor(
                ui,
                &mut editor.ui.properties,
                slide,
                &mut narrate_requested,
                height,
            ) {
                actions_to_run.push(act);
            }
        });
    if narrate_requested {
        editor.open_narration_from_notes(&slide_id);
    }
    finish(editor, actions_to_run);
}

/// One "Player on this slide" row: a tri-state combo (course default, on,
/// off) that dispatches `slide.set_player_overrides` for `key`.
#[allow(clippy::too_many_arguments)]
fn player_override_row(
    ui: &mut Ui,
    slide_id: &str,
    key: &str,
    label: &str,
    value: Option<bool>,
    on_label: &str,
    off_label: &str,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    inspector_row(ui, label, |ui| {
        if let Some(choice) =
            tri_state_combo(ui, ("prop_slide_player", key), value, on_label, off_label)
        {
            *action_to_run = Some((
                "slide.set_player_overrides",
                serde_json::json!({ "slide": slide_id, key: choice }),
            ));
        }
    });
}

/// The localized texts of a tri-state combo: the selected text for `value`
/// and the three options ("Course default", on, off). Every string goes
/// through `tl!`, like the row label beside the combo.
fn tri_state_texts(
    value: Option<bool>,
    on_label: &str,
    off_label: &str,
) -> (String, [(Option<bool>, String); 3]) {
    let options = [
        (None, crate::tl!("Course default").to_owned()),
        (Some(true), crate::tl!(on_label).to_owned()),
        (Some(false), crate::tl!(off_label).to_owned()),
    ];
    let selected = match value {
        None => options[0].1.clone(),
        Some(true) => options[1].1.clone(),
        Some(false) => options[2].1.clone(),
    };
    (selected, options)
}

/// "Course default / <on_label> / <off_label>". Returns the new choice (`None` clears it).
fn tri_state_combo(
    ui: &mut Ui,
    id_salt: (&str, &str),
    value: Option<bool>,
    on_label: &str,
    off_label: &str,
) -> Option<Option<bool>> {
    let (selected, options) = tri_state_texts(value, on_label, off_label);
    let mut chosen = None;
    let rem_w = ui.available_width().max(90.0);
    crate::widgets::styled_combo(ui, id_salt, rem_w)
        .selected_text(selected)
        .show_ui(ui, |ui| {
            for (option, text) in &options {
                if ui.selectable_label(value == *option, text).clicked() && value != *option {
                    chosen = Some(*option);
                }
            }
        });
    chosen
}

fn show_transition_section(
    props: &mut PropertiesState,
    slide: &coursecraft_course::Slide,
    ui: &mut Ui,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    let mut trans_changed = false;
    let label = coursecraft_course::transition_def(&props.slide_transition_effect)
        .map_or("None", |d| d.label);
    inspector_row(ui, "Effect", |ui| {
        let rem_w = ui.available_width().max(30.0);
        crate::widgets::styled_combo(ui, "slide_transition_combo", rem_w)
            .selected_text(crate::tl!(label))
            .show_ui(ui, |ui| {
                let ids = std::iter::once(("none", "None")).chain(
                    coursecraft_course::TRANSITIONS
                        .iter()
                        .map(|d| (d.id, d.label)),
                );
                for (id, name) in ids {
                    if ui
                        .selectable_value(
                            &mut props.slide_transition_effect,
                            id.to_owned(),
                            crate::tl!(name),
                        )
                        .clicked()
                    {
                        trans_changed = true;
                    }
                }
            });
    });

    let def = coursecraft_course::transition_def(&props.slide_transition_effect);
    if let Some(def) = def {
        // Options follow the effect: keep the ones the new one also takes.
        match def.options_like {
            Some(like) if props.slide_transition_fx.id != like => {
                props.slide_transition_fx = if props.slide_transition_fx.id.is_empty() {
                    AnimEffect::new(like)
                } else {
                    props.slide_transition_fx.switched_to(like)
                };
            }
            None => props.slide_transition_fx = AnimEffect::default(),
            _ => {}
        }
        inspector_row(ui, "Duration", |ui| {
            let rem_w = ui.available_width().max(30.0);
            let r = duration_ms_drag_sized(
                ui,
                [rem_w, coursecraft_render::CONTROL_COMPACT],
                &mut props.slide_transition_duration_ms,
                1..=60_000,
                0.05,
            );
            let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if r.drag_stopped() || r.lost_focus() || enter {
                trans_changed = true;
            }
        });
        if def.options_like.is_some() {
            trans_changed |=
                crate::anim_panel::option_rows(ui, false, &mut props.slide_transition_fx);
        }
    }

    if trans_changed {
        let trans_json = def
            .and_then(|d| {
                let fx = d.options_like.map(|_| &props.slide_transition_fx);
                coursecraft_course::TransitionEffect::from_parts(d.id, fx)
            })
            .map_or(Json::Null, |effect| {
                serde_json::to_value(coursecraft_course::Transition {
                    effect,
                    duration_ms: props.slide_transition_duration_ms,
                })
                .unwrap_or(Json::Null)
            });
        *action_to_run = Some((
            "slide.set_transition",
            serde_json::json!({
                "slide": slide.id,
                "transition": trans_json,
            }),
        ));
    }
}

/// The Auto-preview switch at the top of the Animate panel.
fn auto_preview_toggle(ui: &mut Ui, auto: &mut bool) {
    ui.checkbox(auto, crate::tl!("Auto-preview"))
        .on_hover_text(crate::tl!(
            "Play an animation on the canvas when you pick it or hover over an effect"
        ));
    ui.add_space(6.0);
}

pub fn show_animations_section(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return;
    };
    let Some(ref obj_id) = editor.selection.object else {
        return;
    };
    let Some((obj, layer)) = slide.object(obj_id) else {
        return;
    };

    auto_preview_toggle(ui, &mut editor.ui.anim_preview.auto);
    let editor_playhead = editor.ui.timeline.playhead_ms;
    // By paragraph and by letter only mean something for objects with text.
    // A spotlight plays only its own entrance and exit: no emphasis, no motion path.
    let spotlight = matches!(obj.kind, coursecraft_course::ObjectKind::Spotlight { .. });
    let has_text = match &obj.kind {
        coursecraft_course::ObjectKind::Text { .. } => true,
        coursecraft_course::ObjectKind::Shape { text, .. } => text.is_some(),
        _ => false,
    };
    let selected_ids = editor.selection.ids();
    let props = &mut editor.ui.properties;
    let pv = &mut editor.ui.anim_preview;
    let mut action_to_run: Option<(&'static str, Json)> = None;
    let (mut entrance_preview, mut exit_preview) = (None, None);

    show_anim_row(
        ui,
        "Entrance animation",
        "entrance",
        &mut props.entrance_effect,
        &mut props.entrance_fx,
        &mut props.entrance_duration_ms,
        &mut props.entrance_easing,
        (&mut props.entrance_sequence, has_text, spotlight),
        &slide.id,
        &obj.id,
        &mut action_to_run,
        pv,
        &mut entrance_preview,
    );
    if selected_ids.len() == 1
        && action_to_run.is_none()
        && has_text
        && let Some(entrance) = &obj.entrance
        && entrance.sequence == coursecraft_course::Sequence::ByParagraph
        && obj.kind.allows_paragraph_starts()
    {
        let timing = crate::timeline::CachedTimelineObject::from(obj);
        if !timing.bullet_previews.is_empty() || entrance.paragraph_starts_ms.is_some() {
            let duration_ms = layer
                .and_then(|id| slide.layer(id))
                .map_or(slide.duration_ms, |layer| layer.duration_ms);
            let edit = ui
                .push_id(("paragraph_starts", &slide.id, &obj.id), |ui| {
                    crate::anim_panel::paragraph_start_rows(
                        ui,
                        &timing,
                        duration_ms,
                        entrance.paragraph_starts_ms.is_some(),
                    )
                })
                .inner;
            if let Some(starts) = edit {
                actions_to_run.push((
                    "object.set_paragraph_starts",
                    crate::timeline::bullets::command_params(&slide.id, &obj.id, starts.as_deref()),
                ));
            }
        }
    }
    inspector_separator(ui);
    let mut emphasis_requests = Vec::new();
    if !spotlight {
        inspector_section_header(ui, "Emphasis");
        let playhead = editor_playhead;
        let emphasis_start = if playhead >= obj.timing.start_ms
            && obj.timing.end_ms.is_none_or(|end| playhead < end)
        {
            playhead
        } else {
            obj.timing.start_ms
        };
        crate::anim_panel::show_emphasis_card(
            ui,
            &obj.emphasis,
            emphasis_start,
            &mut emphasis_requests,
        );
        inspector_separator(ui);
    }
    show_anim_row(
        ui,
        "Exit animation",
        "exit",
        &mut props.exit_effect,
        &mut props.exit_fx,
        &mut props.exit_duration_ms,
        &mut props.exit_easing,
        (&mut props.exit_sequence, has_text, spotlight),
        &slide.id,
        &obj.id,
        &mut action_to_run,
        pv,
        &mut exit_preview,
    );
    if !editor.ui.master_view && !spotlight {
        inspector_separator(ui);
        inspector_section_header(ui, "Motion paths");
        if crate::quiet_button(ui, "+ Add motion path", crate::QuietTone::Accent, true).clicked() {
            // It plays by itself at the playhead (or when the object appears); untick
            // "On timeline" to start it only from a trigger.
            action_to_run = Some((
                "object.add_motion_path",
                serde_json::json!({
                    "slide": slide.id,
                    "object": obj.id,
                    "start_ms": path_start_at(editor.ui.timeline.playhead_ms, &obj.timing),
                }),
            ));
        }

        let p = coursecraft_render::palette(ui.ctx());
        for path in &obj.motion_paths {
            ui.add_space(coursecraft_render::SPACE_MD);
            let card_margin = coursecraft_render::SPACE_MD;
            let card_w = ui.available_width();
            egui::Frame::NONE
                .fill(p.raised)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(CornerRadius::same(coursecraft_render::RADIUS_MD as u8))
                .inner_margin(egui::Margin::same(card_margin as i8))
                .show(ui, |ui| {
                    ui.set_width((card_w - 2.0 * (card_margin + 1.0)).max(60.0));

                    // Path: name on the left, quiet delete on the right.
                    inspector_row(ui, "Path", |ui| {
                        ui.label(RichText::new(&path.id).monospace());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::widgets::icon_button_danger(
                                ui,
                                coursecraft_render::Icon::Trash,
                                true,
                                "Delete motion path",
                            )
                            .clicked()
                            {
                                action_to_run = Some((
                                    "object.remove_motion_path",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "path": path.id,
                                    }),
                                ));
                            }
                        });
                    });

                    // On timeline: the path starts by itself at Start; otherwise only a
                    // "Move on path" trigger starts it.
                    inspector_row(ui, "On timeline", |ui| {
                        let mut on = path.start_ms.is_some();
                        if ui
                            .checkbox(&mut on, "")
                            .on_hover_text(crate::tl!(
                                "Start the path by itself at its start time. Off: only a trigger starts it."
                            ))
                            .changed()
                            && on != path.start_ms.is_some()
                        {
                            let start = on.then(|| {
                                path_start_at(editor.ui.timeline.playhead_ms, &obj.timing)
                            });
                            action_to_run = Some((
                                "object.update_motion_path",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "path": path.id,
                                    "start_ms": start,
                                }),
                            ));
                        }
                    });
                    if let Some(start_ms) = path.start_ms {
                        inspector_row(ui, "Start", |ui| {
                            let start_id = ui.make_persistent_id(("mp_start", path.id.as_str()));
                            let max = coursecraft_course::MAX_TIMELINE_DURATION_MS;
                            let (_, committed) = crate::grid_panel::committed_drag(
                                ui,
                                start_id,
                                f64::from(start_ms) / 1000.0,
                                |d| configure_duration_drag(d, &(0..=max), 0.05),
                            );
                            if let Some(secs) = committed {
                                let ms = secs_to_clamped_ms(secs, 0..=max);
                                if ms != start_ms {
                                    action_to_run = Some((
                                        "object.update_motion_path",
                                        serde_json::json!({
                                            "slide": slide.id,
                                            "object": obj.id,
                                            "path": path.id,
                                            "start_ms": ms,
                                        }),
                                    ));
                                }
                            }
                        });
                    }

                    // Relative: checkbox.
                    inspector_row(ui, "Relative", |ui| {
                        let mut rel = path.relative;
                        if ui.checkbox(&mut rel, "").changed() && rel != path.relative {
                            action_to_run = Some((
                                "object.update_motion_path",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "path": path.id,
                                    "relative": rel,
                                }),
                            ));
                        }
                    });

                    // Path options: one checkbox row each, labels looked up by
                    // `inspector_row` (Orient to path, Reverse, Play back to start).
                    for (label, key, value) in [
                        ("Orient to path", "orient", path.orient),
                        ("Reverse", "reverse", path.reverse),
                        ("Play back to start", "auto_reverse", path.auto_reverse),
                    ] {
                        inspector_row(ui, label, |ui| {
                            let mut on = value;
                            if ui.checkbox(&mut on, "").changed() && on != value {
                                action_to_run = Some((
                                    "object.update_motion_path",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "path": path.id,
                                        key: on,
                                    }),
                                ));
                            }
                        });
                    }

                    inspector_row(ui, "When started again", |ui| {
                        let mut restart = path.restart;
                        let restart_label = match restart {
                            MotionPathRestart::Stay => crate::tl!("Stay at the end"),
                            MotionPathRestart::StartOver => crate::tl!("Start over"),
                            MotionPathRestart::Continue => {
                                crate::tl!("Continue from here (legacy)")
                            }
                        };
                        crate::widgets::styled_combo(
                            ui,
                            format!("mp_restart_{}", path.id),
                            ui.available_width().max(30.0),
                        )
                        .selected_text(restart_label)
                        .show_ui(ui, |ui| {
                            for (choice, label) in [
                                (MotionPathRestart::Stay, crate::tl!("Stay at the end")),
                                (MotionPathRestart::StartOver, crate::tl!("Start over")),
                            ] {
                                if ui.selectable_value(&mut restart, choice, label).clicked()
                                    && choice != path.restart
                                {
                                    action_to_run = Some((
                                        "object.update_motion_path",
                                        serde_json::json!({
                                            "slide": slide.id,
                                            "object": obj.id,
                                            "path": path.id,
                                            "restart": choice,
                                        }),
                                    ));
                                }
                            }
                        });
                    });
                    if path.restart == MotionPathRestart::Continue {
                        let p = coursecraft_render::palette(ui.ctx());
                        ui.add(
                            egui::Label::new(
                                coursecraft_render::caption(crate::tl!(
                                    "Legacy course setting; choose Stay at the end or Start over to replace it."
                                ))
                                .color(p.text_secondary),
                            )
                            .wrap(),
                        );
                    }

                    // Duration: drag value and easing combo on one row.
                    inspector_row(ui, "Duration", |ui| {
                        let dur_id = ui.make_persistent_id(("mp_duration", path.id.as_str()));
                        let (_, committed_dur) = ui
                            .allocate_ui_with_layout(
                                vec2(64.0, coursecraft_render::CONTROL_COMPACT),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    let (r, committed_secs) = crate::grid_panel::committed_drag(
                                        ui,
                                        dur_id,
                                        f64::from(path.duration_ms) / 1000.0,
                                        |d| configure_duration_drag(d, &(1..=60_000), 0.05),
                                    );
                                    (r, committed_secs.map(|s| secs_to_clamped_ms(s, 1..=60_000)))
                                },
                            )
                            .inner;
                        if let Some(dur) = committed_dur {
                            action_to_run = Some((
                                "object.update_motion_path",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "path": path.id,
                                    "duration_ms": dur,
                                }),
                            ));
                        }

                        let mut ease = path.easing;
                        let ease_label = crate::tl!(ease.label());
                        let rem_w = ui.available_width().max(30.0);
                        crate::widgets::styled_combo(ui, format!("mp_easing_{}", path.id), rem_w)
                            .selected_text(ease_label)
                            .show_ui(ui, |ui| {
                                for val in Easing::ALL {
                                    let l = crate::tl!(val.label());
                                    if ui.selectable_value(&mut ease, val, l).clicked()
                                        && val != path.easing
                                    {
                                        action_to_run = Some((
                                            "object.update_motion_path",
                                            serde_json::json!({
                                                "slide": slide.id,
                                                "object": obj.id,
                                                "path": path.id,
                                                "easing": val,
                                            }),
                                        ));
                                    }
                                }
                            });
                    });

                    // One row per point, with paired X/Y halves.
                    // Each field buffers typed or dragged text and commits once.
                    let mut updated_points = path.points.clone();
                    let mut points_changed = false;
                    for (pt_idx, pt) in path.points.iter().enumerate() {
                        let id_x = ui.make_persistent_id(("mp_pt", path.id.as_str(), pt_idx, 'x'));
                        let id_y = ui.make_persistent_id(("mp_pt", path.id.as_str(), pt_idx, 'y'));
                        let [cx, cy] = show_paired_committed_row(
                            ui,
                            &format!("Point {}", pt_idx + 1),
                            [("X", pt.x, id_x), ("Y", pt.y, id_y)],
                            &slide.id,
                            |axis, val| {
                                let mut pts = path.points.clone();
                                if let Some(target) = pts.get_mut(pt_idx) {
                                    if axis == 0 {
                                        target.x = val;
                                    } else {
                                        target.y = val;
                                    }
                                }
                                (
                                    "object.update_motion_path",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "path": path.id,
                                        "points": pts,
                                    }),
                                )
                            },
                        );
                        if let Some(target) = updated_points.get_mut(pt_idx) {
                            if let Some(x) = cx {
                                target.x = x;
                                points_changed = true;
                            }
                            if let Some(y) = cy {
                                target.y = y;
                                points_changed = true;
                            }
                        }
                    }
                    if points_changed {
                        action_to_run = Some((
                            "object.update_motion_path",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "path": path.id,
                                "points": updated_points,
                            }),
                        ));
                    }
                });
        }
    }

    let ctx = ui.ctx().clone();
    apply_card_preview(
        pv,
        props,
        (&slide.id, selected_ids.clone()),
        &ctx,
        false,
        entrance_preview,
    );
    apply_card_preview(
        pv,
        props,
        (&slide.id, selected_ids.clone()),
        &ctx,
        true,
        exit_preview,
    );
    for request in emphasis_requests {
        use crate::anim_panel::EmphasisRequest as R;
        match request {
            R::Add(e) => {
                if pv.auto {
                    pv.play_emphasis(&slide.id, selected_ids.clone(), e.clone());
                }
                actions_to_run.push((
                    "object.add_emphasis",
                    serde_json::json!({
                        "slide": slide.id, "object": obj.id, "effect": e.effect.id,
                        "start_ms": e.start_ms,
                    }),
                ));
            }
            R::Set(index, e) => {
                if pv.auto {
                    pv.play_emphasis(&slide.id, selected_ids.clone(), e.clone());
                }
                actions_to_run.push((
                    "object.set_emphasis",
                    serde_json::json!({
                        "slide": slide.id, "object": obj.id, "index": index, "emphasis": e,
                    }),
                ));
            }
            R::Remove(index) => actions_to_run.push((
                "object.remove_emphasis",
                serde_json::json!({ "slide": slide.id, "object": obj.id, "index": index }),
            )),
            R::Play(index) => {
                if let Some(e) = obj.emphasis.get(index) {
                    pv.play_emphasis(&slide.id, selected_ids.clone(), e.clone());
                }
            }
            R::Hover(effect) => {
                pv.hover_emphasis(
                    &slide.id,
                    selected_ids.clone(),
                    &effect,
                    ctx.cumulative_pass_nr(),
                );
            }
        }
    }

    if let Some(act) = action_to_run
        && !animation_unchanged(&act, obj)
    {
        actions_to_run.push(act);
    }
}

/// Animate inspector for a selected whole group: edits the `Group` record directly.
pub(super) fn show_group_animations_section(
    editor: &mut Editor,
    ui: &mut Ui,
    gid: &str,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return;
    };
    let (group_opt, owner) = match slide.group(gid) {
        Some((group, owner)) => (Some(group), owner),
        None => (None, editor.selection.layer.as_deref()),
    };
    let slide_id = slide.id.clone();
    let group_entrance = group_opt.and_then(|g| g.entrance.clone());
    let group_exit = group_opt.and_then(|g| g.exit.clone());
    let group_emphasis = group_opt.map_or_else(Vec::new, |g| g.emphasis.clone());
    let editor_playhead = editor.ui.timeline.playhead_ms;
    let emphasis_start = slide.group_timing(gid, owner).map_or(editor_playhead, |t| {
        if editor_playhead >= t.start_ms && t.end_ms.is_none_or(|end| editor_playhead < end) {
            editor_playhead
        } else {
            t.start_ms
        }
    });

    inspector_section_header(ui, "Group animation");
    auto_preview_toggle(ui, &mut editor.ui.anim_preview.auto);
    let selected_ids = editor.selection.ids();
    let props = &mut editor.ui.properties;
    let pv = &mut editor.ui.anim_preview;
    let mut action_to_run: Option<(&'static str, Json)> = None;
    let (mut entrance_preview, mut exit_preview) = (None, None);

    show_anim_row(
        ui,
        "Entrance animation",
        "entrance",
        &mut props.entrance_effect,
        &mut props.entrance_fx,
        &mut props.entrance_duration_ms,
        &mut props.entrance_easing,
        (&mut props.entrance_sequence, false, false),
        &slide_id,
        gid,
        &mut action_to_run,
        pv,
        &mut entrance_preview,
    );
    inspector_separator(ui);
    inspector_section_header(ui, "Emphasis");
    let mut emphasis_requests = Vec::new();
    crate::anim_panel::show_emphasis_card(
        ui,
        &group_emphasis,
        emphasis_start,
        &mut emphasis_requests,
    );
    inspector_separator(ui);
    show_anim_row(
        ui,
        "Exit animation",
        "exit",
        &mut props.exit_effect,
        &mut props.exit_fx,
        &mut props.exit_duration_ms,
        &mut props.exit_easing,
        (&mut props.exit_sequence, false, false),
        &slide_id,
        gid,
        &mut action_to_run,
        pv,
        &mut exit_preview,
    );

    let ctx = ui.ctx().clone();
    apply_card_preview_for(
        pv,
        props,
        (&slide_id, selected_ids.clone(), Some(gid)),
        &ctx,
        false,
        entrance_preview,
    );
    apply_card_preview_for(
        pv,
        props,
        (&slide_id, selected_ids.clone(), Some(gid)),
        &ctx,
        true,
        exit_preview,
    );
    for request in emphasis_requests {
        use crate::anim_panel::EmphasisRequest as R;
        match request {
            R::Add(e) => {
                if pv.auto {
                    pv.play_group_emphasis(
                        &slide_id,
                        selected_ids.clone(),
                        gid.to_owned(),
                        e.clone(),
                    );
                }
                actions_to_run.push((
                    "object.add_emphasis",
                    serde_json::json!({
                        "slide": slide_id, "object": gid, "effect": e.effect.id,
                        "start_ms": e.start_ms,
                    }),
                ));
            }
            R::Set(index, e) => {
                if pv.auto {
                    pv.play_group_emphasis(
                        &slide_id,
                        selected_ids.clone(),
                        gid.to_owned(),
                        e.clone(),
                    );
                }
                actions_to_run.push((
                    "object.set_emphasis",
                    serde_json::json!({
                        "slide": slide_id, "object": gid, "index": index, "emphasis": e,
                    }),
                ));
            }
            R::Remove(index) => actions_to_run.push((
                "object.remove_emphasis",
                serde_json::json!({ "slide": slide_id, "object": gid, "index": index }),
            )),
            R::Play(index) => {
                if let Some(e) = group_emphasis.get(index) {
                    pv.play_group_emphasis(
                        &slide_id,
                        selected_ids.clone(),
                        gid.to_owned(),
                        e.clone(),
                    );
                }
            }
            R::Hover(effect) => {
                pv.hover_group_emphasis(
                    &slide_id,
                    selected_ids.clone(),
                    gid.to_owned(),
                    &effect,
                    ctx.cumulative_pass_nr(),
                );
            }
        }
    }

    if let Some(act) = action_to_run
        && !anim_slots_unchanged(&act, &group_entrance, &group_exit)
    {
        actions_to_run.push(act);
    }
}

/// Whether `act` is an `object.set_animation` that would store what `obj`
/// already has (a combo re-picking its value, a duration field losing focus
/// unchanged). Running it would add an undo step that changes nothing.
pub(crate) fn animation_unchanged(
    act: &(&'static str, Json),
    obj: &coursecraft_course::Object,
) -> bool {
    anim_slots_unchanged(act, &obj.entrance, &obj.exit)
}

fn anim_slots_unchanged(
    act: &(&'static str, Json),
    entrance: &Option<coursecraft_course::Animation>,
    exit: &Option<coursecraft_course::Animation>,
) -> bool {
    let (cmd, params) = act;
    if *cmd != "object.set_animation" {
        return false;
    }
    let stored = match params.get("which").and_then(Json::as_str) {
        Some("entrance") => entrance,
        Some("exit") => exit,
        _ => return false,
    };
    let wanted: Option<coursecraft_course::Animation> = match params.get("animation") {
        Some(Json::Null) | None => None,
        Some(value) => match serde_json::from_value(value.clone()) {
            Ok(animation) => Some(animation),
            Err(_) => return false,
        },
    };
    &wanted == stored
}

/// The inline notes editor is only a fallback for when there is no Notes
/// panel in the layout at all: in docked mode a Notes tab behind another
/// bottom tab still counts as having the panel; in floating mode an open
/// floating Notes window hides the fallback.
fn show_inline_notes_fallback(editor: &Editor) -> bool {
    if editor.ui.dock.enabled {
        !crate::dock::is_open(editor, crate::dock::Panel::Notes)
    } else {
        !editor
            .ui
            .panels
            .floating
            .contains(&crate::dock::Panel::Notes)
    }
}

#[cfg(test)]
mod tests {
    use super::{show_inline_notes_fallback, tri_state_texts};
    use crate::i18n::{Lang, set_current};

    #[test]
    fn tri_state_combo_texts_go_through_tl() {
        set_current(Lang::PSEUDO);
        let (selected, options) = tri_state_texts(None, "On", "Off");
        assert_eq!(selected, "⟦Course default⟧");
        let texts: Vec<&str> = options.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(texts, ["⟦Course default⟧", "⟦On⟧", "⟦Off⟧"]);
        let (selected, _) = tri_state_texts(Some(true), "On", "Off");
        assert_eq!(selected, "⟦On⟧");
        let (selected, _) = tri_state_texts(Some(false), "On", "Off");
        assert_eq!(selected, "⟦Off⟧");
        set_current(Lang::EN);
    }

    #[test]
    fn m105_b5_floating_notes_window_hides_inline_notes_fallback() {
        let course = coursecraft_course::Course::from_json(
            r#"{
                "schema_version": 1,
                "id": "notes-fallback",
                "title": "Notes Fallback",
                "scenes": [{ "id": "sc1", "title": "S1", "slides": [{ "id": "s1", "title": "Slide 1" }] }]
            }"#,
        )
        .expect("course");
        let mut editor = crate::Editor::new(course);

        // Floating mode: inline notes fallback hides when Panel::Notes is open
        // in floating, and shows when it is closed.
        editor.ui.dock.enabled = false;
        editor.ui.panels.floating.push(crate::dock::Panel::Notes);
        assert!(
            !show_inline_notes_fallback(&editor),
            "floating Notes window must hide inline notes fallback"
        );
        editor
            .ui
            .panels
            .floating
            .retain(|p| *p != crate::dock::Panel::Notes);
        assert!(
            show_inline_notes_fallback(&editor),
            "closed floating Notes window must show inline notes fallback"
        );
    }
}
