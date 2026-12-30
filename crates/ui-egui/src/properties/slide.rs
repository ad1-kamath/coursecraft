//! Properties › Animations and Slide (`docs/ui/panels.md`): the selection's entrance,
//! emphasis, exit and motion paths and the slide's transition; then the slide's General,
//! Background, Player on this slide, Draw, Question and Notes sections. Each section's
//! extras (the former Animation, Transition and Slide Properties panels' rows) are More….

use super::{
    PropertiesState, PropertiesTab, SectionRows, begin_section, duration_ms_drag_sized, finish,
    inspector_row, inspector_section_header, is_committed, launcher_hint_shown, more_link,
    motion_timing, prepare, section_applies, show_color_field, show_paired_committed_row,
    show_section,
};
use crate::Editor;
use crate::panels::{PanelsState, Section};
use coursecraft_course::{AnimEffect, Easing, RevisitMode};
use egui::{CornerRadius, RichText, Stroke, TextEdit, Ui};
use serde_json::Value as Json;

/// One Entrance or Exit card of the Animate panel (`anim_panel`): a change sets
/// `action_to_run` to the `object.set_animation` call for `obj_id`.
#[allow(clippy::too_many_arguments)]
fn show_anim_row(
    ui: &mut Ui,
    (panels, section): (&mut PanelsState, Section),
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
) -> bool {
    if !begin_section(panels, ui, section) {
        return false;
    }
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
    true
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

/// `object.update_motion_path` of `path` with the values in `change`.
fn motion_path_change(
    slide: &str,
    object: &str,
    path: &coursecraft_course::MotionPath,
    mut change: Json,
) -> (&'static str, Json) {
    change["slide"] = serde_json::json!(slide);
    change["object"] = serde_json::json!(object);
    change["path"] = serde_json::json!(path.id);
    ("object.update_motion_path", change)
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

/// Properties › Animations: the selection's Entrance, Emphasis, Exit and Motion paths, then
/// the slide's Transition.
pub(super) fn show_animate_tab(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let state_edit_locked = editor.is_editing_custom_state();
    if state_edit_locked {
        ui.label(RichText::new(crate::tl!(crate::STATE_LOCK_TOOLTIP)).color(p.text_secondary));
        ui.add_space(6.0);
    }

    ui.add_enabled_ui(!state_edit_locked, |ui| {
        let selected_group = editor.selected_group_for_animation();
        if let Some(gid) = selected_group {
            show_group_animations_section(editor, ui, &gid, actions_to_run);
        } else if editor.selection.is_multi() {
            show_multi_animations(editor, ui, actions_to_run);
        } else if editor.selection.object.is_some() {
            show_animations_section(editor, ui, actions_to_run);
        } else if !launcher_hint_shown(editor, PropertiesTab::Animations) {
            ui.vertical_centered(|ui| {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(crate::tl!("Select an object to animate it"))
                        .color(p.text_secondary)
                        .size(coursecraft_render::SIZE_BODY),
                );
                ui.add_space(8.0);
            });
        }

        if section_applies(editor, Section::Transition) {
            show_transition_rows(editor, ui, actions_to_run);
        }
    })
    .response
    .on_disabled_hover_text(crate::tl!(crate::STATE_LOCK_TOOLTIP));
}

/// Entrance and Exit for several selected objects: one change applies to each of them.
fn show_multi_animations(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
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
        (&mut editor.ui.panels, Section::AnimEntrance),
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
    show_anim_row(
        ui,
        (&mut editor.ui.panels, Section::AnimExit),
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
    if entrance_action.is_some()
        && let Some(slide) = editor.session.course.slide(&slide_id)
    {
        actions_to_run.extend(multi_animation_actions(
            slide,
            &ids,
            "entrance",
            &props.entrance_effect,
            &props.entrance_fx,
            props.entrance_duration_ms,
            props.entrance_easing,
            props.entrance_sequence,
        ));
    }
    if exit_action.is_some()
        && let Some(slide) = editor.session.course.slide(&slide_id)
    {
        actions_to_run.extend(multi_animation_actions(
            slide,
            &ids,
            "exit",
            &props.exit_effect,
            &props.exit_fx,
            props.exit_duration_ms,
            props.exit_easing,
            props.exit_sequence,
        ));
    }
}

/// The `object.set_animation` calls a multi-selection card change makes:
/// one per selected object whose stored animation actually changes.
/// A spotlight in a mixed selection is skipped when the chosen effect is
/// not one a spotlight can play (or carries options), instead of letting
/// the engine reject the whole batch and dropping the change for every
/// other object too.
#[allow(clippy::too_many_arguments)]
fn multi_animation_actions(
    slide: &coursecraft_course::Slide,
    ids: &[String],
    which: &'static str,
    effect: &str,
    fx: &AnimEffect,
    duration_ms: u32,
    easing: Easing,
    sequence: coursecraft_course::Sequence,
) -> Vec<(&'static str, Json)> {
    let mut out = Vec::new();
    for id in ids {
        let Some((obj, _)) = slide.object(id) else {
            continue;
        };
        let cmd = with_sequence(
            animation_command(which, effect, fx, duration_ms, easing, &slide.id, id),
            sequence,
        );
        if animation_unchanged(&cmd, obj) {
            continue;
        }
        if matches!(obj.kind, coursecraft_course::ObjectKind::Spotlight { .. }) && effect != "none"
        {
            if coursecraft_course::spotlight_effect_def(effect).is_none() {
                continue;
            }
            // A spotlight effect takes no options: the built effect must
            // be the bare id.
            let bare = cmd
                .1
                .get("animation")
                .and_then(|a| a.get("effect"))
                .and_then(Json::as_object)
                .is_some_and(|m| m.len() == 1);
            if !bare {
                continue;
            }
        }
        out.push(cmd);
    }
    out
}

/// The Transition section: effect, duration and options; More… adds Apply to All. A slide
/// master has none: the section says so instead.
fn show_transition_rows(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    if editor.ui.master_view {
        show_section(editor, ui, Section::Transition, false, |_, ui, _| {
            let p = coursecraft_render::palette(ui.ctx());
            ui.label(
                RichText::new(crate::tl!("Slide masters have no transition."))
                    .color(p.text_secondary),
            );
        });
        return;
    }
    let slide_id = editor.selection.slide.clone();
    show_section(editor, ui, Section::Transition, true, |editor, ui, rows| {
        let Some(slide) = editor.session.course.slide(&slide_id) else {
            return;
        };
        match rows {
            SectionRows::Common => {
                let mut action = None;
                show_transition_section(&mut editor.ui.properties, slide, ui, &mut action);
                if let Some(act) = action {
                    actions_to_run.push(act);
                }
            }
            SectionRows::More => {
                if ui
                    .button(crate::tl!("Apply to All"))
                    .on_hover_text(crate::tl!("Give every slide this slide's transition."))
                    .clicked()
                {
                    actions_to_run.push((
                        "slide.set_transition_all",
                        serde_json::json!({ "transition": slide.transition }),
                    ));
                }
            }
        }
    });
}

fn show_master_picker_row(
    editor: &mut Editor,
    ui: &mut Ui,
    slide_id: &str,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let editing_state = editor.ui.editing_state.is_some();
    let masters = editor.session.course.masters.clone();
    if masters.is_empty() {
        inspector_row(ui, "Master", |ui| {
            let resp = ui
                .add_enabled_ui(!editing_state, |ui| {
                    if crate::quiet_button(
                        ui,
                        crate::tl!("Create a master"),
                        crate::QuietTone::Accent,
                        true,
                    )
                    .clicked()
                    {
                        editor.enter_master_view();
                    }
                })
                .response;
            if editing_state {
                resp.on_disabled_hover_text(crate::tl!(crate::ribbon::STATE));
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
        .unwrap_or_else(|| crate::tl!("None").to_owned());
    let mut set_to: Option<Option<String>> = None;
    let mut hovered_master: Option<Option<String>> = None;
    inspector_row(ui, "Master", |ui| {
        let rem_w = ui.available_width().max(30.0);
        let resp = ui
            .add_enabled_ui(!editing_state, |ui| {
                crate::widgets::styled_combo(ui, "prop_master", rem_w)
                    .selected_text(selected_label)
                    .show_ui(ui, |ui| {
                        let none_resp = ui.selectable_label(current.is_none(), crate::tl!("None"));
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
                            let resp = ui.selectable_label(
                                current.as_deref() == Some(master.id.as_str()),
                                label,
                            );
                            if resp.hovered() {
                                hovered_master = Some(Some(master.id.clone()));
                            }
                            if resp.clicked() {
                                set_to = Some(Some(master.id.clone()));
                                ui.close();
                            }
                        }
                    });
            })
            .response;
        if editing_state {
            resp.on_disabled_hover_text(crate::tl!(crate::ribbon::STATE));
        }
    });
    if editing_state {
        return;
    }
    if let Some(master) = set_to {
        // Typed text is its own undo step, before the master or layout.
        editor.flush_pending_edits();
        editor.ui.hover_preview.clear();
        match master {
            // A layout is applied to the focused slide only, using `slide.set_design`.
            Some(id) if editor.session.course.is_layout(&id) => {
                crate::slides::apply_layout_to(editor, &[slide_id.to_owned()], &id);
            }
            master => actions_to_run.push((
                "slide.set_master",
                serde_json::json!({ "slides": [slide_id], "master": master }),
            )),
        }
    } else if let Some(master_id) = hovered_master {
        let rev = editor.session.revision;
        let slide_key = editor.selection.slide.clone();
        let target = match &master_id {
            Some(design) if editor.session.course.is_layout(design) => {
                if cfg!(target_arch = "wasm32") {
                    return;
                }
                let params = crate::design_gallery::hover_params(editor, &slide_key, design);
                crate::hover_preview::HoverTarget::SlideDesign {
                    design: design.clone(),
                    params,
                }
            }
            _ => crate::hover_preview::HoverTarget::SlideLayout(master_id),
        };
        editor
            .ui
            .hover_preview
            .hover(ui.ctx(), target, rev, &slide_key);
    }
}

/// Properties › Slide: General, Background, Player on this slide, Draw, Question and Notes.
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
    // Nor has the original of a component: it is never played as a slide.
    if editor.is_component_view() {
        let p = coursecraft_render::palette(ui.ctx());
        ui.label(
            RichText::new(crate::tl!(
                "A component has no slide settings. Select an object to change it in every copy."
            ))
            .color(p.text_secondary),
        );
        return;
    }
    if super::layer::shown(editor) {
        super::layer::show(editor, ui, actions_to_run);
        return;
    }
    let Some(is_master) = editor
        .session
        .course
        .slide(&slide_id)
        .map(|slide| editor.session.course.master(&slide.id).is_some())
    else {
        if !launcher_hint_shown(editor, PropertiesTab::Slide) {
            let p = coursecraft_render::palette(ui.ctx());
            let msg = if editor.ui.story_view {
                crate::tl!("Select a slide to edit its properties.")
            } else {
                crate::tl!("No slide selected")
            };
            ui.label(RichText::new(msg).color(p.text_secondary));
        }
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

    let bool_names = crate::course_settings::bool_variable_names(&editor.session.course);
    let mut narrate_requested = false;
    let mut mouse_requested = false;

    // General: master, title, duration, revisit, navigation, cursor; More… follows the
    // title on the slide.
    let title_placeholder_follow = editor
        .session
        .course
        .slide(&slide_id)
        .filter(|slide| !is_master && editor.session.course.slide_has_title_source(slide))
        .map(|slide| editor.session.course.slide_follows_title_box(slide));
    editor.ui.properties.slide_title_from_slide_rect = None;
    show_section(
        editor,
        ui,
        Section::SlideGeneral,
        title_placeholder_follow.is_some() || (is_master && has_text_places(editor, &slide_id)),
        |editor, ui, rows| match rows {
            SectionRows::Common => {
                if !is_master {
                    show_master_picker_row(editor, ui, &slide_id, actions_to_run);
                }
                let title_tr = (!is_master)
                    .then(|| {
                        crate::languages::property_translation(
                            editor,
                            &format!("slide/{slide_id}/title"),
                            coursecraft_course::LanguagePart::Player,
                        )
                    })
                    .flatten();
                if let Some(slide) = editor.session.course.slide(&slide_id) {
                    let mut focus_slide_title = editor.ui.focus_slide_title;
                    actions_to_run.extend(show_slide_options_controls(
                        &mut editor.ui.properties,
                        slide,
                        ui,
                        is_master,
                        title_tr.as_ref(),
                        &mut focus_slide_title,
                    ));
                    editor.ui.focus_slide_title = focus_slide_title;
                    if !is_master {
                        show_slide_cursor_row(slide, ui, &mut mouse_requested);
                    }
                }
            }
            SectionRows::More => {
                if let Some(slide) = editor.session.course.slide(&slide_id)
                    && let Some(follow) = title_placeholder_follow
                    && let Some(act) =
                        show_title_from_slide_row(&mut editor.ui.properties, slide, ui, follow)
                {
                    actions_to_run.push(act);
                }
                if is_master {
                    super::text_levels::show(editor, ui, &slide_id, actions_to_run);
                }
            }
        },
    );

    // Background; More… hides the master's graphics.
    if section_applies(editor, Section::SlideBackground) {
        show_section(
            editor,
            ui,
            Section::SlideBackground,
            !is_master,
            |editor, ui, rows| {
                let Some(slide) = editor.session.course.slide(&slide_id) else {
                    return;
                };
                let effective_bg = editor.session.course.slide_background(slide).0.clone();
                let acts = match rows {
                    SectionRows::Common => {
                        let mut acts = show_slide_background_controls(
                            &mut editor.ui.properties,
                            slide,
                            &effective_bg,
                            ui,
                        );
                        acts.extend(super::background_layers::show_background_layers(
                            ui,
                            &mut editor.ui.properties.slide_background_layers,
                            &slide.id,
                            &editor.ui.properties_lists.media_names,
                        ));
                        acts
                    }
                    SectionRows::More => {
                        let has_master = slide
                            .master
                            .as_deref()
                            .is_some_and(|id| editor.session.course.master(id).is_some());
                        show_hide_master_graphics_row(slide, ui, has_master)
                            .into_iter()
                            .collect()
                    }
                };
                actions_to_run.extend(acts);
            },
        );
    }

    // The player on this slide, with the swipe gestures and the navigation rules.
    if section_applies(editor, Section::SlidePlayer) {
        show_section(editor, ui, Section::SlidePlayer, false, |editor, ui, _| {
            let Some(slide) = editor.session.course.slide(&slide_id) else {
                return;
            };
            show_slide_player_chrome_controls(
                &editor.session.course,
                slide,
                ui,
                &bool_names,
                actions_to_run,
            );
            show_slide_swipe_controls(slide, ui, actions_to_run);
            super::slide_navigation::show_slide_navigation_rules(
                slide,
                &editor.session.course,
                ui,
                actions_to_run,
            );
        });
    }

    // A draw slide edits its bank and count here (through draw.update).
    if let Some(draw) = editor
        .session
        .course
        .slide(&slide_id)
        .and_then(|slide| slide.draw.clone())
    {
        show_section(editor, ui, Section::SlideDraw, false, |editor, ui, _| {
            show_draw_rows(editor, ui, &slide_id, &draw, actions_to_run);
        });
    }

    if section_applies(editor, Section::SlideQuestion) {
        show_section(
            editor,
            ui,
            Section::SlideQuestion,
            false,
            |editor, ui, _| {
                crate::question::show_question_link(editor, ui);
            },
        );
    }

    // With the Notes panel open the notes live there instead of duplicating them here.
    if section_applies(editor, Section::SlideNotes) {
        show_section(editor, ui, Section::SlideNotes, false, |editor, ui, _| {
            let audio_window = editor.audio_window_open();
            let notes_tr = crate::languages::property_translation(
                editor,
                &format!("slide/{slide_id}/notes"),
                coursecraft_course::LanguagePart::Captions,
            );
            if let Some(slide) = editor.session.course.slide(&slide_id)
                && let Some(act) = notes_editor(
                    ui,
                    &mut editor.ui.properties,
                    slide,
                    (&mut narrate_requested, audio_window),
                    52.0,
                    false,
                    notes_tr.as_ref(),
                )
            {
                actions_to_run.push(act);
            }
        });
    }

    show_section(editor, ui, Section::SlideA11y, true, |editor, ui, rows| {
        super::a11y::show_slide_a11y(editor, ui, rows);
    });

    if narrate_requested {
        // Opening the window stores the typed notes itself.
        actions_to_run.retain(|(_, params)| params.get("notes").is_none());
        editor.open_narration_from_notes(&slide_id);
    }
    if mouse_requested {
        crate::cursor_dialog::open_cursor_dialog(editor);
    }
}

/// Whether a master or its layouts have places whose text goes by list level.
fn has_text_places(editor: &Editor, master: &str) -> bool {
    let course = &editor.session.course;
    course.master(master).is_some_and(|found| {
        std::iter::once(found)
            .chain(course.layouts_of(master))
            .chain(course.layout_parent(found))
            .any(|m| m.objects.iter().any(coursecraft_course::has_levels))
    })
}

/// A draw slide's Bank and Count rows (through `draw.update`).
fn show_draw_rows(
    editor: &mut Editor,
    ui: &mut Ui,
    slide_id: &str,
    draw: &coursecraft_course::BankDraw,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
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
    crate::quiz_ui::show_draw_rules(&editor.session.course, ui, slide_id, draw, actions_to_run);
}

fn show_slide_options_controls(
    props: &mut PropertiesState,
    slide: &coursecraft_course::Slide,
    ui: &mut Ui,
    is_master: bool,
    title_tr: Option<&crate::languages::PropertyTranslation>,
    focus_slide_title: &mut bool,
) -> Vec<(&'static str, Json)> {
    let mut actions_to_run = Vec::new();

    inspector_row(ui, "Slide title", |ui| match title_tr {
        Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
            if *focus_slide_title && !ui.is_sizing_pass() {
                *focus_slide_title = false;
            }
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
            let rem_w = ui.available_width().max(30.0);
            let mut edit = TextEdit::singleline(&mut props.slide_title)
                .align(egui::Align2::LEFT_CENTER)
                .desired_width(rem_w)
                .id_salt("prop_slide_title");
            if let Some(hint) = tr.hint() {
                edit = edit.hint_text(hint);
            }
            let r = crate::widgets::text_field_sized(
                ui,
                [rem_w, coursecraft_render::CONTROL_COMPACT],
                edit,
            );
            props.slide_title_rect = Some(r.rect);
            if *focus_slide_title && !ui.is_sizing_pass() {
                r.request_focus();
                *focus_slide_title = false;
            }
            if is_committed(&r, ui) && props.slide_title != *value {
                actions_to_run.push(crate::languages::set_property_translation_action(
                    language,
                    unit_id,
                    source,
                    &props.slide_title,
                ));
            }
        }
        None => {
            let rem_w = ui.available_width().max(30.0);
            let r = crate::widgets::text_field_sized(
                ui,
                [rem_w, coursecraft_render::CONTROL_COMPACT],
                TextEdit::singleline(&mut props.slide_title)
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(rem_w)
                    .id_salt("prop_slide_title"),
            );
            props.slide_title_rect = Some(r.rect);
            if *focus_slide_title && !ui.is_sizing_pass() {
                r.request_focus();
                *focus_slide_title = false;
            }
            if is_committed(&r, ui)
                && !props.slide_title.trim().is_empty()
                && props.slide_title.trim() != slide.title
            {
                actions_to_run.push((
                    "slide.update",
                    serde_json::json!({
                        "slide": slide.id,
                        "title": props.slide_title.trim(),
                    }),
                ));
            }
        }
    });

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
                actions_to_run.push((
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
                RevisitMode::Auto => crate::tl!("Automatic"),
                RevisitMode::Reset => crate::tl!("Start over"),
                RevisitMode::Resume => crate::tl!("Resume where it left off"),
            };
            let mut chosen = props.slide_revisit;
            let rem_w = ui.available_width().max(90.0);
            crate::widgets::styled_combo(ui, "prop_slide_revisit", rem_w)
                .selected_text(label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, RevisitMode::Auto, crate::tl!("Automatic"));
                    ui.selectable_value(&mut chosen, RevisitMode::Reset, crate::tl!("Start over"));
                    ui.selectable_value(
                        &mut chosen,
                        RevisitMode::Resume,
                        crate::tl!("Resume where it left off"),
                    );
                });
            if chosen != props.slide_revisit {
                props.slide_revisit = chosen;
                let value = match chosen {
                    RevisitMode::Auto => "auto",
                    RevisitMode::Reset => "reset",
                    RevisitMode::Resume => "resume",
                };
                actions_to_run.push((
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
            let resp =
                crate::widgets::wrapping_checkbox(ui, &mut hide, tl!("Hide from navigation"))
                    .on_hover_text(tl!(
                        "Leaves the slide out of the player's slide menu; it still plays in order"
                    ));
            if resp.changed() {
                actions_to_run.push((
                    "slide.update",
                    serde_json::json!({
                        "slide": slide.id,
                        "hide_from_menu": hide,
                    }),
                ));
            }
        });
    }

    actions_to_run
}

/// General › More…: "Use the title on the slide", for a slide whose title box or question
/// can name it.
fn show_title_from_slide_row(
    props: &mut PropertiesState,
    slide: &coursecraft_course::Slide,
    ui: &mut Ui,
    mut follow: bool,
) -> Option<(&'static str, Json)> {
    let mut action_to_run = None;
    inspector_row(ui, "", |ui| {
        let p = coursecraft_render::palette(ui.ctx());
        ui.vertical(|ui| {
            let caption = if slide.question.is_some() {
                tl!("Renames this slide when you edit its question text.")
            } else {
                tl!("Renames this slide when you edit its title box.")
            };
            let r = crate::widgets::checkbox(ui, &mut follow, tl!("Use the title on the slide"))
                .on_hover_text(caption);
            props.slide_title_from_slide_rect = Some(r.rect);
            ui.add(
                egui::Label::new(coursecraft_render::small(caption).color(p.text_secondary)).wrap(),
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
    action_to_run
}

fn show_slide_cursor_row(
    slide: &coursecraft_course::Slide,
    ui: &mut Ui,
    mouse_requested: &mut bool,
) {
    inspector_row(ui, "Mouse cursor", |ui| {
        let summary = crate::cursor_dialog::cursor_summary(slide.cursor.as_ref());
        let btn_label = crate::tl!("Change…");
        let btn_w = ui
            .painter()
            .layout_no_wrap(
                btn_label.to_owned(),
                egui::TextStyle::Button.resolve(ui.style()),
                egui::Color32::PLACEHOLDER,
            )
            .size()
            .x
            + ui.spacing().button_padding.x * 2.0
            + 8.0;
        let lbl_w = (ui.available_width() - btn_w - 4.0).max(40.0);
        let single_w = ui
            .painter()
            .layout_no_wrap(
                summary.clone(),
                egui::TextStyle::Body.resolve(ui.style()),
                egui::Color32::PLACEHOLDER,
            )
            .size()
            .x;
        if single_w <= lbl_w {
            ui.with_layout(crate::i18n::trailing_layout(), |ui| {
                if ui.button(btn_label).clicked() {
                    *mouse_requested = true;
                }
                ui.add(egui::Label::new(summary.as_str()).selectable(false))
                    .on_hover_text(&summary);
            });
        } else {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add(egui::Label::new(summary.as_str()).wrap())
                    .on_hover_text(&summary);
                if ui.button(btn_label).clicked() {
                    *mouse_requested = true;
                }
            });
        }
    });
}

/// Background › More…: hide the master's objects on this slide.
fn show_hide_master_graphics_row(
    slide: &coursecraft_course::Slide,
    ui: &mut Ui,
    has_master: bool,
) -> Option<(&'static str, Json)> {
    let mut action_to_run = None;
    inspector_row(ui, "", |ui| {
        let mut hide = has_master && slide.hide_master_graphics;
        let resp = crate::widgets::checkbox_enabled(
            ui,
            has_master,
            &mut hide,
            tl!("Hide background graphics"),
            tl!("This slide has no master"),
        );
        let changed = resp.changed();
        if has_master {
            resp.on_hover_text(tl!(
                "Leaves the master's objects off this slide; its background still applies"
            ));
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
    action_to_run
}

fn show_slide_background_controls(
    props: &mut PropertiesState,
    slide: &coursecraft_course::Slide,
    effective_bg: &str,
    ui: &mut Ui,
) -> Vec<(&'static str, Json)> {
    let mut actions_to_run = Vec::new();
    inspector_row(ui, "Background", |ui| {
        let (cr, valid_color) =
            show_color_field(ui, "", &mut props.slide_background, "prop_slide_bg");
        if is_committed(&cr, ui) && valid_color {
            let typed = props.slide_background.trim();
            let typed_hex = coursecraft_course::normalize_hex(typed);
            let effective_hex = coursecraft_course::normalize_hex(effective_bg);
            // The field shows the effective background (theme or master), so
            // committing it unchanged must not write an explicit slide
            // background that detaches the slide from it.
            if typed_hex != effective_hex {
                actions_to_run.push((
                    "slide.set_background",
                    serde_json::json!({
                        "slide": slide.id,
                        "background": typed,
                    }),
                ));
            }
        }
    });
    // On its own row: beside the colour field it overflows the panel.
    // A gradient/picture `background_fill` counts too, or a gradient-only slide
    // could never be reset to the theme from here (BH-A15).
    if slide.background.is_some()
        || slide.background_fill.is_some()
        || !slide.background_layers.is_empty()
    {
        inspector_row(ui, "", |ui| {
            if ui.button(crate::tl!("Use theme")).clicked() {
                actions_to_run.push((
                    "slide.set_background",
                    serde_json::json!({
                        "slide": slide.id,
                        "background": serde_json::Value::Null,
                        "fill_style": serde_json::Value::Null,
                        "layers": serde_json::Value::Null,
                    }),
                ));
            }
        });
    }
    actions_to_run
}

fn show_slide_player_chrome_controls(
    course: &coursecraft_course::Course,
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
    if slide
        .player
        .as_ref()
        .and_then(|overrides| overrides.next_requires.as_ref())
        == Some(&coursecraft_course::NextRequirement::VideosWatched)
    {
        let p = coursecraft_render::palette(ui.ctx());
        let mut video_count = 0usize;
        let mut has_web_video = false;
        for gv in course.guard_videos_for_slide(slide) {
            match &gv.object.kind {
                coursecraft_course::ObjectKind::Video { .. } => {
                    video_count += 1;
                }
                coursecraft_course::ObjectKind::Web {
                    source: coursecraft_course::WebSource::Url { url },
                    ..
                } if coursecraft_course::video_host(url).is_some() => {
                    has_web_video = true;
                }
                _ => {}
            }
        }
        let small_lh = coursecraft_render::ui_line_height(ui.ctx(), coursecraft_render::SIZE_SMALL);
        if has_web_video {
            ui.add(
                egui::Label::new(
                    RichText::new(crate::tl!(
                        "Web videos (YouTube or Vimeo) cannot be tracked by When videos are watched and will not hold Next."
                    ))
                    .size(coursecraft_render::SIZE_SMALL)
                    .color(p.warning)
                    .line_height(small_lh),
                )
                .wrap(),
            );
        }
        if video_count == 0 {
            ui.add(
                egui::Label::new(
                    RichText::new(crate::tl!(
                        "This slide requires videos to be watched before Next, but has no video objects; Next will be unlocked immediately."
                    ))
                    .size(coursecraft_render::SIZE_SMALL)
                    .color(p.warning)
                    .line_height(small_lh),
                )
                .wrap(),
            );
        }
        if course.player_for(slide).menu_available()
            && course.player.navigation == coursecraft_course::NavMode::Free
        {
            ui.add(
                egui::Label::new(
                    RichText::new(crate::tl!(
                        "Learners can still pick another slide in the menu. Set navigation to Restricted to prevent this."
                    ))
                    .size(coursecraft_render::SIZE_SMALL)
                    .color(p.text_secondary)
                    .line_height(small_lh),
                )
                .wrap(),
            );
        }
    }
    let overrides = slide.player.clone().unwrap_or_default();
    ui.label(RichText::new(crate::tl!("Player on this slide")).strong());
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
            "show_submit",
            "Submit button",
            overrides.show_submit,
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
        // Only a slide with a question, or one that draws them, has a Submit.
        if key == "show_submit" && slide.question.is_none() && slide.draw.is_none() {
            continue;
        }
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
    inspector_row(ui, "Phone layout", |ui| {
        let own = overrides
            .phone_layout
            .map(|layout| layout == coursecraft_course::PhoneLayout::Column);
        if let Some(choice) = tri_state_combo(
            ui,
            ("prop_slide_player", "phone_layout"),
            own,
            crate::tl!("One column"),
            crate::tl!("Whole slide"),
        ) {
            action_to_run = Some((
                "slide.set_player_overrides",
                serde_json::json!({
                    "slide": slide.id,
                    "phone_layout": choice.map(crate::player_window::phone_layout_name),
                }),
            ));
        }
    });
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

/// The slide's notes, full width: a "Notes" caption with Narrate…, then the
/// text, at least `height` tall. Shared by the Slide inspector and the Notes panel.
fn notes_editor(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide: &coursecraft_course::Slide,
    // Set when Narrate… is pressed; and whether an audio window is open already.
    (narrate_requested, audio_window): (&mut bool, bool),
    height: f32,
    // Off inside the Notes section, whose header already names it.
    with_label: bool,
    notes_tr: Option<&crate::languages::PropertyTranslation>,
) -> Option<(&'static str, Json)> {
    let p = coursecraft_render::palette(ui.ctx());
    ui.horizontal(|ui| {
        if with_label {
            ui.label(coursecraft_render::body(tl!("Notes")).color(p.text_secondary));
        }
        ui.with_layout(crate::i18n::trailing_layout(), |ui| {
            if crate::quiet_button_enabled(
                ui,
                tl!("Narrate…"),
                crate::QuietTone::Accent,
                !audio_window,
                tl!(crate::audio_ai::AUDIO_WINDOW_OPEN),
            )
            .clicked()
            {
                *narrate_requested = true;
            }
        });
    });
    match notes_tr {
        Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
            crate::languages::show_needs_main_language_notice(ui);
            None
        }
        Some(
            tr @ crate::languages::PropertyTranslation::Unit {
                language,
                unit_id,
                value,
                source,
            },
        ) => {
            let mut edit = TextEdit::multiline(&mut props.slide_notes)
                .id_salt("prop_slide_notes")
                .desired_rows(3);
            if let Some(hint) = tr.hint() {
                edit = edit.hint_text(hint);
            }
            let r = crate::widgets::text_field_sized(
                ui,
                [ui.available_width(), height.max(52.0)],
                edit,
            );
            (is_committed(&r, ui) && props.slide_notes != *value).then(|| {
                crate::languages::set_property_translation_action(
                    language,
                    unit_id,
                    source,
                    &props.slide_notes,
                )
            })
        }
        None => {
            let r = crate::widgets::text_field_sized(
                ui,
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
    }
}

/// The Notes dock panel: the current slide's notes, filling the panel.
pub fn show_notes_panel(editor: &mut Editor, ui: &mut Ui) {
    prepare(editor, ui);
    let slide_id = editor.selection.slide.clone();
    let notes_tr = crate::languages::property_translation(
        editor,
        &format!("slide/{slide_id}/notes"),
        coursecraft_course::LanguagePart::Captions,
    );
    let Some(slide) = editor.session.course.slide(&slide_id) else {
        ui.add_space(8.0);
        ui.label(tl!("Select a slide to write its notes."));
        return;
    };
    let mut actions_to_run = Vec::new();
    let mut narrate_requested = false;
    let audio_window = editor.audio_window_open();
    egui::Frame::NONE
        .inner_margin(egui::Margin::same(coursecraft_render::PANEL_MARGIN as i8))
        .show(ui, |ui| {
            let height = ui.available_height() - 28.0;
            if let Some(act) = notes_editor(
                ui,
                &mut editor.ui.properties,
                slide,
                (&mut narrate_requested, audio_window),
                height,
                true,
                notes_tr.as_ref(),
            ) {
                actions_to_run.push(act);
            }
        });
    if narrate_requested {
        // Opening the window stores the typed notes itself.
        actions_to_run.retain(|(_, params)| params.get("notes").is_none());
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
        if let Some(choice) = tri_state_combo(
            ui,
            ("prop_slide_player", key),
            value,
            crate::tl!(on_label),
            crate::tl!(off_label),
        ) {
            *action_to_run = Some((
                "slide.set_player_overrides",
                serde_json::json!({ "slide": slide_id, key: choice }),
            ));
        }
    });
}

/// The localized texts of a tri-state combo: the selected text for `value`
/// and the three options ("Course default", on, off). `on_label` and `off_label`
/// are already translated.
fn tri_state_texts(
    value: Option<bool>,
    on_label: &str,
    off_label: &str,
) -> (String, [(Option<bool>, String); 3]) {
    let options = [
        (None, crate::tl!("Course default").to_owned()),
        (Some(true), on_label.to_owned()),
        (Some(false), off_label.to_owned()),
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
        .truncate()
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
        // Re-picking the current effect, or blurring Duration unchanged,
        // must not add a no-op undo step.
        let unchanged = matches!(
            serde_json::from_value::<Option<coursecraft_course::Transition>>(trans_json.clone()),
            Ok(new) if new == slide.transition
        );
        if !unchanged {
            *action_to_run = Some((
                "slide.set_transition",
                serde_json::json!({
                    "slide": slide.id,
                    "transition": trans_json,
                }),
            ));
        }
    }
}

/// The Auto-preview switch at the top of the Animate panel.
fn auto_preview_toggle(ui: &mut Ui, auto: &mut bool) {
    crate::widgets::checkbox(ui, auto, crate::tl!("Auto-preview")).on_hover_text(crate::tl!(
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

    let entrance_open = show_anim_row(
        ui,
        (&mut editor.ui.panels, Section::AnimEntrance),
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
    // Entrance › More…: the start time of each paragraph of a by-paragraph entrance.
    let paragraphs = (selected_ids.len() == 1 && has_text && obj.kind.allows_paragraph_starts())
        .then_some(obj.entrance.as_ref())
        .flatten()
        .filter(|entrance| entrance.sequence == coursecraft_course::Sequence::ByParagraph)
        .map(|entrance| (entrance, crate::timeline::CachedTimelineObject::from(obj)))
        .filter(|(entrance, timing)| {
            !timing.bullet_previews.is_empty() || entrance.paragraph_starts_ms.is_some()
        });
    if entrance_open
        && let Some((entrance, timing)) = paragraphs
        && more_link(&mut editor.ui.panels, ui, Section::AnimEntrance)
        && action_to_run.is_none()
    {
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
    let mut emphasis_requests = Vec::new();
    if !spotlight && begin_section(&mut editor.ui.panels, ui, Section::AnimEmphasis) {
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
    }
    show_anim_row(
        ui,
        (&mut editor.ui.panels, Section::AnimExit),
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
    if !editor.ui.master_view
        && !spotlight
        && begin_section(&mut editor.ui.panels, ui, Section::AnimMotionPaths)
    {
        let duration_ms = slide
            .object(&obj.id)
            .and_then(|(_, layer)| layer)
            .and_then(|id| slide.layer(id))
            .map_or(slide.duration_ms, |layer| layer.duration_ms);
        if crate::quiet_button(
            ui,
            crate::tl!("+ Add motion path"),
            crate::QuietTone::Accent,
            true,
        )
        .clicked()
        {
            // It plays by itself when the object appears; **Starts** changes that.
            action_to_run = Some((
                "object.add_motion_path",
                serde_json::json!({
                    "slide": slide.id,
                    "object": obj.id,
                    "start_ms": obj.timing.start_ms,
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
                        ui.label(crate::triggers::motion_path_label(slide, &obj.id, &path.id));
                        ui.with_layout(crate::i18n::trailing_layout(), |ui| {
                            if crate::widgets::icon_button_danger(
                                ui,
                                coursecraft_render::Icon::Trash,
                                true,
                                crate::tl!("Delete motion path"),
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

                    // Shape: a ready-made shape replaces the path's points.
                    inspector_row(ui, "Shape", |ui| {
                        crate::widgets::styled_combo(
                            ui,
                            format!("mp_shape_{}", path.id),
                            ui.available_width().max(30.0),
                        )
                        .selected_text(crate::tl!("Change shape\u{2026}"))
                        .show_ui(ui, |ui| {
                            for preset in coursecraft_course::MotionPreset::ALL {
                                if ui
                                    .selectable_label(false, crate::tl!(preset.label()))
                                    .clicked()
                                {
                                    action_to_run = Some((
                                        "object.update_motion_path",
                                        serde_json::json!({
                                            "slide": slide.id,
                                            "object": obj.id,
                                            "path": path.id,
                                            "preset": preset,
                                        }),
                                    ));
                                }
                            }
                        });
                    });

                    // What starts it, and when; then where its points are.
                    let start =
                        motion_timing::start_rows(ui, path, obj.timing.start_ms, duration_ms);
                    if let Some(change) = motion_timing::position_row(ui, path).or(start) {
                        action_to_run = Some(motion_path_change(&slide.id, &obj.id, path, change));
                    }

                    // Path options: one checkbox row each, labels looked up by
                    // `inspector_row` (Orient to path, Reverse, Play back to start).
                    for (label, key, value) in [
                        ("Orient to path", "orient", path.orient),
                        ("Reverse", "reverse", path.reverse),
                        ("Play back to start", "auto_reverse", path.auto_reverse),
                    ] {
                        inspector_row(ui, label, |ui| {
                            let mut on = value;
                            if crate::widgets::checkbox(ui, &mut on, "").changed() && on != value {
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

                    // How it runs again, how often, and what times it.
                    let restart = motion_timing::restart_row(ui, path);
                    if let Some(change) = motion_timing::run_rows(ui, path).or(restart) {
                        action_to_run = Some(motion_path_change(&slide.id, &obj.id, path, change));
                    }

                    // Duration or speed: drag value and easing combo on one row.
                    inspector_row(ui, motion_timing::time_label(path), |ui| {
                        if let Some(change) = motion_timing::time_field(ui, path) {
                            action_to_run =
                                Some(motion_path_change(&slide.id, &obj.id, path, change));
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
        (&mut editor.ui.panels, Section::AnimEntrance),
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
    let mut emphasis_requests = Vec::new();
    if begin_section(&mut editor.ui.panels, ui, Section::AnimEmphasis) {
        crate::anim_panel::show_emphasis_card(
            ui,
            &group_emphasis,
            emphasis_start,
            &mut emphasis_requests,
        );
    }
    show_anim_row(
        ui,
        (&mut editor.ui.panels, Section::AnimExit),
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
pub(super) fn show_inline_notes_fallback(editor: &Editor) -> bool {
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
    use super::{multi_animation_actions, show_inline_notes_fallback, tri_state_texts};
    use crate::i18n::{Lang, set_current};

    #[test]
    fn tri_state_combo_texts_go_through_tl() {
        set_current(Lang::PSEUDO);
        let (selected, options) = tri_state_texts(None, crate::tl!("On"), crate::tl!("Off"));
        assert_eq!(selected, "⟦Course default⟧");
        let texts: Vec<&str> = options.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(texts, ["⟦Course default⟧", "⟦On⟧", "⟦Off⟧"]);
        let (selected, _) = tri_state_texts(Some(true), crate::tl!("On"), crate::tl!("Off"));
        assert_eq!(selected, "⟦On⟧");
        let (selected, _) = tri_state_texts(Some(false), crate::tl!("On"), crate::tl!("Off"));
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

    /// C19: a mixed Spotlight + Shape batch applies a non-spotlight effect
    /// to the shape only (instead of failing atomically), a spotlight
    /// effect to both, and nothing when the animation is unchanged.
    #[test]
    fn rel0190_f5_multi_animation_skips_spotlight_for_plain_effects() {
        let course = coursecraft_course::Course::from_json(
            r##"{
                "schema_version": 1,
                "id": "mixed-anim",
                "title": "Mixed",
                "slide_size": { "w": 1000, "h": 600 },
                "scenes": [{ "id": "sc1", "title": "S1", "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "objects": [
                        { "id": "spot1",
                          "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 60.0 },
                          "kind": { "type": "spotlight", "targets": ["sh1"] } },
                        { "id": "sh1",
                          "frame": { "x": 200.0, "y": 10.0, "w": 100.0, "h": 60.0 },
                          "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" } }
                    ]
                }] }]
            }"##,
        )
        .expect("course");
        let slide = course.slide("s1").expect("slide");
        let ids = vec!["spot1".to_owned(), "sh1".to_owned()];
        let bare = coursecraft_course::AnimEffect::default();

        let wipe = multi_animation_actions(
            slide,
            &ids,
            "entrance",
            "wipe",
            &bare,
            500,
            coursecraft_course::Easing::EaseOut,
            coursecraft_course::Sequence::AsOne,
        );
        assert_eq!(wipe.len(), 1, "only the shape takes Wipe: {wipe:?}");
        assert_eq!(
            wipe[0].1.get("object").and_then(|v| v.as_str()),
            Some("sh1")
        );

        let fade = multi_animation_actions(
            slide,
            &ids,
            "entrance",
            "fade",
            &bare,
            500,
            coursecraft_course::Easing::EaseOut,
            coursecraft_course::Sequence::AsOne,
        );
        assert_eq!(fade.len(), 2, "both take a bare Fade: {fade:?}");

        let none = multi_animation_actions(
            slide,
            &ids,
            "entrance",
            "none",
            &bare,
            500,
            coursecraft_course::Easing::EaseOut,
            coursecraft_course::Sequence::AsOne,
        );
        assert!(none.is_empty(), "clearing an unset animation is a no-op");
    }
}
