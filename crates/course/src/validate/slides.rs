use std::collections::{BTreeMap, BTreeSet};

use crate::{
    Action, Course, Event, Group, Object, ObjectKind, QuestionKind, Slide, StateExtraKind,
};

use super::objects::{check_anim_windows, check_animations, check_fill_style_at, check_object};
use super::questions::check_question;
use super::triggers::check_trigger;
use super::{Ctx, valid_name};

/// A picture cursor names a safe PNG or SVG under `media/`; a built-in
/// cursor needs no check (serde rejects unknown kinds). The hotspot is in
/// picture pixels and is clamped inside the picture by the hosts that draw
/// it, so validation only bounds it to the largest picture the decoder
/// accepts on a side.
fn check_cursor(cx: &mut Ctx<'_>, slide: &Slide) {
    let Some(cursor) = &slide.cursor else { return };
    let crate::SlideCursor::Picture {
        src,
        hotspot_x,
        hotspot_y,
    } = cursor
    else {
        return;
    };
    cx.with_field("cursor", |cx| {
        if src.trim().is_empty() {
            cx.err_at("src", "cursor picture path is empty");
        } else if !crate::is_safe_media_path(src) {
            cx.err_at(
                "src",
                format!("cursor picture path {src:?} is not a safe relative media path"),
            );
        } else {
            let extension = src
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_ascii_lowercase())
                .unwrap_or_default();
            if !matches!(extension.as_str(), "png" | "svg") {
                cx.err_at(
                    "src",
                    format!("cursor picture {src:?} must be a PNG or SVG"),
                );
            }
        }
        if *hotspot_x > 8192 || *hotspot_y > 8192 {
            cx.err_at(
                "hotspot",
                "cursor hotspot must be within the picture (at most 8192 px)",
            );
        }
    });
}

fn check_hidden_placeholders(course: &Course, cx: &mut Ctx<'_>, slide: &Slide) {
    const MAX_HIDDEN_PLACEHOLDERS: usize = 256;
    if slide.hidden_placeholders.len() > MAX_HIDDEN_PLACEHOLDERS {
        cx.err_at(
            "hidden_placeholders",
            "at most 256 placeholders may be hidden",
        );
    } else if !slide.hidden_placeholders.is_empty() {
        let mut seen = BTreeSet::new();
        let available = (!cx.skip_warnings).then(|| course.all_slide_placeholders(slide));
        for id in &slide.hidden_placeholders {
            if id.len() > 128 || id.trim().is_empty() || !seen.insert(id) {
                cx.err_at(
                    "hidden_placeholders",
                    "expected unique nonblank ids of at most 128 bytes",
                );
            } else if let Some(ref placeholders) = available
                && !placeholders.iter().any(|ph| ph.id == *id)
            {
                cx.warn_at("hidden_placeholders", format!("unknown placeholder {id:?}"));
            }
        }
    }
}

pub(super) fn check_slide(course: &Course, cx: &mut Ctx<'_>, slide: &Slide) {
    check_hidden_placeholders(course, cx, slide);
    if slide.preserve {
        cx.err_at(
            "preserve",
            "preserve is only for a master; a slide or template cannot be preserved",
        );
    }
    if slide.duration_ms > crate::MAX_TIMELINE_DURATION_MS {
        cx.err_at(
            "duration_ms",
            format!(
                "slide duration_ms must be at most {}",
                crate::MAX_TIMELINE_DURATION_MS
            ),
        );
    }
    if let Some(ref bg) = slide.background
        && !bg.is_valid()
    {
        cx.err_at(
            "background",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", bg.0),
        );
    }
    if let Some(ref fill) = slide.background_fill {
        check_fill_style_at(cx, "background_fill", fill);
    }
    check_cursor(cx, slide);
    if let Some(ref tr) = slide.transition {
        if tr.duration_ms == 0 || tr.duration_ms > 60000 {
            cx.err_at(
                "transition/duration_ms",
                "transition duration_ms must be 1..=60000",
            );
        }
        if let crate::TransitionEffect::Clock { spokes } = tr.effect
            && !matches!(spokes, 1 | 2 | 3 | 4 | 8)
        {
            cx.err_at(
                "transition/spokes",
                format!("clock transition spokes must be 1, 2, 3, 4, or 8 (got {spokes})"),
            );
        }
    }
    if cx.should_stop() {
        return;
    }
    let mut ids = BTreeSet::new();
    for id in slide
        .objects
        .iter()
        .map(|o| o.id.as_str())
        .chain(slide.layers.iter().map(|l| l.id.as_str()))
        .chain(
            slide
                .layers
                .iter()
                .flat_map(|l| l.objects.iter().map(|o| o.id.as_str())),
        )
    {
        if !valid_name(id) {
            cx.err(format!(
                "object/layer id {id:?} must be 1-128 chars of [A-Za-z0-9_-]"
            ));
        }
        if !ids.insert(id) {
            cx.err(format!(
                "duplicate object/layer id {id:?} on slide {:?}",
                slide.id
            ));
        }
        if cx.should_stop() {
            return;
        }
    }
    if !slide.objects.is_empty() {
        cx.with_field("objects", |cx| {
            for (i, o) in slide.objects.iter().enumerate() {
                cx.with_index(i, |cx| {
                    check_object(course, cx, o, slide.duration_ms, &slide.id);
                    if !cx.skip_warnings {
                        check_connector_glue_targets(cx, slide, o);
                    }
                    if o.placeholder.is_some() {
                        cx.err_at(
                            "placeholder",
                            format!(
                                "object {:?} is a placeholder; placeholders are only allowed on a master",
                                o.id
                            ),
                        );
                    }
                });
                if cx.should_stop() {
                    return;
                }
            }
            if !cx.skip_warnings {
                check_group_members(cx, &slide.objects);
            }
            check_panel_members(cx, &slide.objects);
            check_spotlight_targets(cx, &slide.objects, slide);
        });
    }
    if cx.should_stop() {
        return;
    }
    if !slide.groups.is_empty() {
        cx.with_field("groups", |cx| {
            check_groups_list(
                cx,
                slide,
                &slide.objects,
                &slide.groups,
                &mut ids,
                false,
                slide.duration_ms,
            );
        });
    }
    if cx.should_stop() {
        return;
    }
    check_slide_draggable_objects(cx, slide);
    if cx.should_stop() {
        return;
    }
    check_base_triggers(course, cx, slide);
    if cx.should_stop() {
        return;
    }
    check_slide_cues(cx, &slide.cue_points, slide.duration_ms);
    if cx.should_stop() {
        return;
    }
    check_slide_layers(course, cx, slide, &mut ids);
    if cx.should_stop() {
        return;
    }
    check_question(course, cx, slide);
    if cx.should_stop() {
        return;
    }
    check_button_set_names(cx, slide);
    if cx.skip_warnings || cx.should_stop() {
        return;
    }
    check_off_slide_objects_note(course, cx, slide);
    if slide.revisit == crate::RevisitMode::Auto
        && slide_changes_states_from_timeline_or_media(slide)
    {
        cx.warn_at(
            "revisit",
            format!(
                "Slide \u{201C}{}\u{201D} changes object states from its timeline or media, but revisiting keeps old states while the timeline restarts. Set When revisiting to Reset to start fresh.",
                slide.title
            ),
        );
    }
    if slide_has_unsupported_script(slide) {
        cx.warn(
            "text uses characters the bundled Inter font has no glyphs for; right-to-left and complex shaping are not supported",
        );
    }
    check_decorative_triggers(cx, slide);
    check_zoomable_pictures(cx, slide);
    check_video_new_window(cx, slide);
    check_button_sets(cx, slide);
    if slide.title_from_slide == Some(true) && !course.slide_has_title_source(slide) {
        cx.warn_at(
            "title_from_slide",
            "title_from_slide is enabled, but this slide has no visible layout title placeholder",
        );
    }
}

/// One non-blocking note per slide when objects rest completely off the slide
/// and no motion path, trigger or state can bring them onto it.
fn check_off_slide_objects_note(course: &Course, cx: &mut Ctx<'_>, slide: &Slide) {
    if cx.skip_warnings {
        return;
    }
    let off = crate::off_slide_unreachable_objects(course, slide);
    if off.is_empty() {
        return;
    }
    let ids: Vec<String> = off.iter().map(|object| object.id.clone()).collect();
    let message = crate::off_slide_summary(&off);
    if ids.is_empty() {
        cx.note_at("", message);
    } else {
        cx.note_at_with_objects("", message, ids);
    }
}

/// Warns when a zoomable picture cannot zoom: a decorative picture is out of the
/// keyboard order, and a picture in an interactive group answers to the group.
fn check_zoomable_pictures(cx: &mut Ctx<'_>, slide: &Slide) {
    for object in slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
    {
        if !matches!(object.kind, ObjectKind::Image { zoomable: true, .. }) {
            continue;
        }
        if object.decorative {
            cx.warn(format!(
                "Picture {:?} is zoomable but marked decorative, so it does not zoom. Keyboard and screen-reader users cannot reach a decorative picture; remove decorative or turn Zoom Picture off.",
                object.id
            ));
        } else if slide.interactive_group_of_object(&object.id).is_some() {
            cx.warn(format!(
                "Picture {:?} is zoomable but belongs to an interactive group, so a click acts on the group and the picture does not zoom. Ungroup it or turn Zoom Picture off.",
                object.id
            ));
        }
    }
}

/// Warns when a video set to play in a new window cannot open: a decorative video
/// is out of the keyboard order, and a video in an interactive group answers to the group.
fn check_video_new_window(cx: &mut Ctx<'_>, slide: &Slide) {
    for object in slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
    {
        if !matches!(
            object.kind,
            ObjectKind::Video {
                new_window: true,
                ..
            }
        ) {
            continue;
        }
        if object.decorative {
            cx.warn(format!(
                "Video {:?} is set to play in a new window but marked decorative, so it cannot open. Keyboard and screen-reader users cannot reach a decorative video; remove decorative or turn Show Video: In New Window off.",
                object.id
            ));
        } else if slide.interactive_group_of_object(&object.id).is_some() {
            cx.warn(format!(
                "Video {:?} is set to play in a new window but belongs to an interactive group, so a click acts on the group and the video does not open. Ungroup it or turn Show Video: In New Window off.",
                object.id
            ));
        }
    }
}

/// Checks button set name lengths (errors; must run even when warnings are skipped).
fn check_button_set_names(cx: &mut Ctx<'_>, slide: &Slide) {
    for object in slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
    {
        if let Some(name) = object.button_set.as_deref()
            && name.len() > crate::BUTTON_SET_MAX_NAME
        {
            cx.err(format!(
                "Object {:?}: button set name must be at most {} bytes",
                object.id,
                crate::BUTTON_SET_MAX_NAME
            ));
            if cx.should_stop() {
                return;
            }
        }
    }
}

/// Warns when two members of one button set start `selected`.
fn check_button_sets(cx: &mut Ctx<'_>, slide: &Slide) {
    let mut starting: Vec<(String, Option<String>, String)> = Vec::new();
    for (unit, name, owner) in slide.button_set_units() {
        let start = slide.group(&unit).map_or_else(
            || {
                slide
                    .object(&unit)
                    .map_or("normal", |(o, _)| o.start_state())
            },
            |(g, _)| slide.group_start_state(g),
        );
        if start != "selected" {
            continue;
        }
        if let Some((_, _, first)) = starting.iter().find(|(n, o, _)| *n == name && *o == owner) {
            cx.warn(format!(
                "Button set {name:?}: {first:?} and {unit:?} both start selected. Only one member of a set can stay selected, so the later click rule will keep one."
            ));
        } else {
            starting.push((name, owner, unit));
        }
    }
}

/// Check the base-layer triggers of a slide or master: events, actions and
/// conditions against the objects, groups and variables of `slide`.
fn check_base_triggers(course: &Course, cx: &mut Ctx<'_>, slide: &Slide) {
    if slide.triggers.is_empty() {
        return;
    }
    cx.with_field("triggers", |cx| {
        for (i, t) in slide.triggers.iter().enumerate() {
            cx.with_index(i, |cx| check_trigger(course, cx, slide, None, t));
            if cx.should_stop() {
                return;
            }
        }
    });
}

/// Warns when an enabled trigger targets a `decorative` object. The player
/// leaves decorative objects out of the focus order and the accessibility
/// tree, so keyboard and screen-reader learners cannot reach the trigger.
fn check_decorative_triggers(cx: &mut Ctx<'_>, slide: &Slide) {
    let decorative: BTreeSet<&str> = slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
        .filter(|o| o.decorative)
        .map(|o| o.id.as_str())
        .collect();
    if decorative.is_empty() {
        return;
    }
    let mut reported = BTreeSet::new();
    for trigger in slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        .filter(|t| !t.disabled)
    {
        let target = match &trigger.when {
            Event::Click { object }
            | Event::DoubleClick { object }
            | Event::HoverStart { object, .. }
            | Event::HoverEnd { object }
            | Event::KeyPressed {
                object: Some(object),
                ..
            } => object.as_str(),
            _ => continue,
        };
        if decorative.contains(target) && reported.insert(target) {
            cx.warn(format!(
                "Object {target:?} is marked decorative but a trigger responds to it. Keyboard and screen-reader users cannot reach a decorative object. Remove decorative, or use a button."
            ));
        }
    }
}

fn check_slide_layers<'a>(
    course: &Course,
    cx: &mut Ctx<'_>,
    slide: &'a Slide,
    ids: &mut BTreeSet<&'a str>,
) {
    if slide.layers.is_empty() {
        return;
    }
    cx.with_field("layers", |cx| {
        for (li, layer) in slide.layers.iter().enumerate() {
            cx.with_index(li, |cx| {
                if layer.name.trim().is_empty() {
                    cx.err_at("name", "layer name is empty");
                }
                if layer.duration_ms > crate::MAX_TIMELINE_DURATION_MS {
                    cx.err_at(
                        "duration_ms",
                        format!(
                            "layer duration_ms must be at most {}",
                            crate::MAX_TIMELINE_DURATION_MS
                        ),
                    );
                }
                if layer.hidden_base_objects.len() > crate::MAX_HIDDEN_BASE_OBJECTS {
                    cx.err_at(
                        "hidden_base_objects",
                        format!(
                            "hidden_base_objects has more than {} entries",
                            crate::MAX_HIDDEN_BASE_OBJECTS
                        ),
                    );
                } else {
                    for id in &layer.hidden_base_objects {
                        if id.trim().is_empty() {
                            cx.err_at("hidden_base_objects", "hidden_base_objects entry is empty");
                        } else if id.len() > crate::MAX_HIDDEN_BASE_OBJECT_ID_BYTES {
                            cx.err_at(
                                "hidden_base_objects",
                                format!(
                                    "hidden_base_objects entry exceeds {} bytes",
                                    crate::MAX_HIDDEN_BASE_OBJECT_ID_BYTES
                                ),
                            );
                        } else if !cx.skip_warnings && !slide.objects.iter().any(|o| o.id == *id) {
                            cx.warn_at(
                                "hidden_base_objects",
                                format!(
                                    "hidden_base_objects entry {id:?} does not name a base object on slide {:?}",
                                    slide.id
                                ),
                            );
                        }
                        if cx.should_stop() {
                            break;
                        }
                    }
                }
                if !cx.skip_warnings && !cx.should_stop() {
                    if let Some(ref id) = layer.dialog_label
                        && !layer.objects.iter().any(|o| o.id == *id)
                    {
                        cx.warn_at(
                            "dialog_label",
                            format!(
                                "dialog_label {id:?} does not name an object on layer {:?}",
                                layer.id
                            ),
                        );
                    }
                    if let Some(ref id) = layer.dialog_description
                        && !layer.objects.iter().any(|o| o.id == *id)
                    {
                        cx.warn_at(
                            "dialog_description",
                            format!(
                                "dialog_description {id:?} does not name an object on layer {:?}",
                                layer.id
                            ),
                        );
                    }
                }
                if !cx.should_stop() && !layer.objects.is_empty() {
                    cx.with_field("objects", |cx| {
                        for (i, o) in layer.objects.iter().enumerate() {
                            cx.with_index(i, |cx| {
                                check_object(course, cx, o, layer.duration_ms, &slide.id);
                                if !cx.skip_warnings {
                                    check_connector_glue_targets(cx, slide, o);
                                }
                                if o.placeholder.is_some() {
                                    cx.err_at(
                                        "placeholder",
                                        format!(
                                            "object {:?} is a placeholder; placeholders are only allowed on a master",
                                            o.id
                                        ),
                                    );
                                }
                            });
                            if cx.should_stop() {
                                return;
                            }
                        }
                        if !cx.skip_warnings {
                            check_group_members(cx, &layer.objects);
                        }
                        check_panel_members(cx, &layer.objects);
                        check_spotlight_targets(cx, &layer.objects, slide);
                    });
                }
                if !cx.should_stop() && !layer.groups.is_empty() {
                    cx.with_field("groups", |cx| {
                        check_groups_list(
                            cx,
                            slide,
                            &layer.objects,
                            &layer.groups,
                            ids,
                            false,
                            layer.duration_ms,
                        );
                    });
                }
                if !cx.should_stop() && !layer.triggers.is_empty() {
                    cx.with_field("triggers", |cx| {
                        for (i, t) in layer.triggers.iter().enumerate() {
                            cx.with_index(i, |cx| check_trigger(course, cx, slide, Some(layer), t));
                            if cx.should_stop() {
                                return;
                            }
                        }
                    });
                }
                if !cx.should_stop() {
                    check_slide_cues(cx, &layer.cue_points, layer.duration_ms);
                }
            });
            if cx.should_stop() {
                return;
            }
        }
    });
}

fn check_slide_cues(cx: &mut Ctx<'_>, cues: &[crate::SlideCue], timeline_ms: u32) {
    if cues.is_empty() {
        return;
    }
    if cues.len() > crate::MAX_CUES {
        cx.err_at(
            "cue_points",
            format!("at most {} cue points are allowed", crate::MAX_CUES),
        );
        if cx.should_stop() {
            return;
        }
    }
    let mut seen = BTreeSet::new();
    cx.with_field("cue_points", |cx| {
        for (i, cue) in cues.iter().enumerate() {
            cx.with_index(i, |cx| {
                if !valid_name(&cue.id) {
                    cx.err_at(
                        "id",
                        format!("cue id {:?} must be 1-128 chars of [A-Za-z0-9_-]", cue.id),
                    );
                } else if !seen.insert(cue.id.as_str()) {
                    cx.err_at("id", format!("duplicate cue id {:?}", cue.id));
                }
                if cue.name.trim().is_empty() {
                    cx.err_at("name", "cue name is empty");
                }
                if cue.at_ms > crate::MAX_TIMELINE_DURATION_MS {
                    cx.err_at(
                        "at_ms",
                        format!(
                            "cue at_ms must be at most {}",
                            crate::MAX_TIMELINE_DURATION_MS
                        ),
                    );
                } else if !cx.skip_warnings && cue.at_ms > timeline_ms {
                    cx.warn_at(
                        "at_ms",
                        format!(
                            "cue {:?} ({} ms) is past the timeline end ({timeline_ms} ms)",
                            cue.name, cue.at_ms
                        ),
                    );
                }
            });
            if cx.should_stop() {
                return;
            }
        }
    });
}

fn slide_changes_states_from_timeline_or_media(slide: &Slide) -> bool {
    slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        .any(|t| {
            !t.disabled
                && matches!(
                    t.when,
                    Event::TimelineStarts { .. }
                        | Event::TimelineEnds { .. }
                        | Event::TimelineReaches { .. }
                        | Event::CueReached { .. }
                        | Event::MediaEnds { .. }
                )
                && matches!(t.action, Action::ChangeState { .. })
        })
}

/// Events a master trigger cannot use: they read what only a using slide has. A
/// master's own `cue_points` never play, and a master has no question.
fn check_master_only_events(cx: &mut Ctx<'_>, master: &Slide) {
    for (i, t) in master.triggers.iter().enumerate() {
        let message = match &t.when {
            Event::TimelineReaches { cue: Some(_), .. } => {
                "timeline_reaches on a cue point is not allowed on a master: a master's cue points never play; use a time in ms"
            }
            Event::ChoiceSelected { .. } | Event::Submit => {
                "question events (choice_selected, submit) are not allowed on a master: a master has no question"
            }
            _ => continue,
        };
        cx.with_field_index("triggers", i, |cx| cx.err_at("when", message));
        if cx.should_stop() {
            return;
        }
    }
}

pub(super) fn master_label(master: &Slide) -> String {
    if master.title.trim().is_empty() {
        format!("master {:?}", master.id)
    } else {
        format!("master {:?} ({:?})", master.id, master.title)
    }
}

/// Check a slide master. A master is a slide for authoring. It may carry triggers,
/// states and interactive objects (they play on every slide that uses it), but no
/// layers, question or draw. Its objects get the same checks as a slide's, named
/// with the master.
fn check_master_disallowed_fields(cx: &mut Ctx<'_>, master: &Slide) {
    let label = master_label(master);
    if !master.layers.is_empty() {
        cx.err_at("layers", format!("{label} must not have layers"));
    }
    if master.question.is_some() {
        cx.err_at("question", format!("{label} must not have a question"));
    }
    if master.draw.is_some() {
        cx.err_at("draw", format!("{label} must not have draw"));
    }
    if master.title_from_slide.is_some() {
        cx.err_at(
            "title_from_slide",
            format!("{label} must not set title_from_slide"),
        );
    }
}

pub(super) fn check_master(course: &Course, cx: &mut Ctx<'_>, master: &Slide) {
    if !master.hidden_placeholders.is_empty() {
        cx.err_at(
            "hidden_placeholders",
            "only play slides can hide placeholders",
        );
    }
    check_master_disallowed_fields(cx, master);
    if cx.should_stop() {
        return;
    }
    if !master.objects.is_empty() {
        cx.with_field("objects", |cx| {
            for (i, object) in master.objects.iter().enumerate() {
                if matches!(object.kind, ObjectKind::Spotlight { .. }) {
                    let label = master_label(master);
                    cx.with_index(i, |cx| {
                        cx.err_at(
                            "kind",
                            format!(
                                "{label} must not hold spotlight {:?}; a spotlight plays only on a slide",
                                object.id
                            ),
                        );
                    });
                    if cx.should_stop() {
                        return;
                    }
                }
            }
        });
    }
    if cx.should_stop() {
        return;
    }
    // Placeholders are master-only authoring hints. A master holds at most one
    // title placeholder, each placeholder's object kind must match its declared
    // kind, and no master trigger may name a placeholder (they never play).
    {
        let label = master_label(master);
        let mut titles = 0usize;
        cx.with_field("objects", |cx| {
            for (i, object) in master.objects.iter().enumerate() {
                if let Some(kind) = object.placeholder {
                    if kind == crate::PlaceholderKind::Title {
                        titles = titles.saturating_add(1);
                    }
                    if !kind.matches_kind(&object.kind) {
                        cx.with_index(i, |cx| {
                            cx.err_at(
                                "placeholder",
                                format!(
                                    "{label}: placeholder {:?} is a {} placeholder but its object is not the matching kind",
                                    object.id,
                                    kind.id()
                                ),
                            );
                        });
                        if cx.should_stop() {
                            return;
                        }
                    }
                }
            }
        });
        if titles > 1 && !cx.should_stop() {
            cx.err_at(
                "objects",
                format!("{label} has {titles} title placeholders; a master holds at most one"),
            );
        }
        if !cx.should_stop() {
            cx.with_field("triggers", |cx| {
                for (i, trigger) in master.triggers.iter().enumerate() {
                    if master.master_trigger_names_placeholder(trigger) {
                        cx.with_index(i, |cx| {
                            cx.err_at(
                                "when",
                                format!(
                                    "{label}: a trigger naming a placeholder is not allowed; placeholders never play"
                                ),
                            );
                        });
                        if cx.should_stop() {
                            return;
                        }
                    }
                }
            });
        }
    }
    if cx.should_stop() {
        return;
    }
    if let Some(ref bg) = master.background
        && !bg.is_valid()
    {
        cx.err_at(
            "background",
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", bg.0),
        );
    }
    if let Some(ref fill) = master.background_fill {
        check_fill_style_at(cx, "background_fill", fill);
    }
    check_cursor(cx, master);
    if cx.should_stop() {
        return;
    }
    let mut ids = BTreeSet::new();
    for id in master
        .objects
        .iter()
        .map(|o| o.id.as_str())
        .chain(master.layers.iter().map(|l| l.id.as_str()))
        .chain(
            master
                .layers
                .iter()
                .flat_map(|l| l.objects.iter().map(|o| o.id.as_str())),
        )
    {
        if !valid_name(id) {
            let label = master_label(master);
            cx.err(format!(
                "{label}: object/layer id {id:?} must be 1-128 chars of [A-Za-z0-9_-]"
            ));
        }
        if !ids.insert(id) {
            let label = master_label(master);
            cx.err(format!("{label}: duplicate object/layer id {id:?}"));
        }
        if cx.should_stop() {
            return;
        }
    }
    // Run the ordinary object and group checks, then name the master in every new message.
    let first_new = cx.issues.len();
    if !master.objects.is_empty() {
        cx.with_field("objects", |cx| {
            for (i, o) in master.objects.iter().enumerate() {
                cx.with_index(i, |cx| {
                    check_object(course, cx, o, master.duration_ms, &master.id)
                });
                if cx.should_stop() {
                    return;
                }
            }
            if !cx.skip_warnings {
                check_group_members(cx, &master.objects);
            }
            check_panel_members(cx, &master.objects);
        });
    }
    if !cx.should_stop() && !master.groups.is_empty() {
        cx.with_field("groups", |cx| {
            check_groups_list(
                cx,
                master,
                &master.objects,
                &master.groups,
                &mut ids,
                true,
                master.duration_ms,
            );
        });
    }
    if !cx.should_stop() {
        check_slide_draggable_objects(cx, master);
    }
    if !cx.should_stop() {
        check_master_only_events(cx, master);
    }
    if !cx.should_stop() {
        check_base_triggers(course, cx, master);
    }
    if !cx.skip_warnings && !cx.should_stop() {
        check_off_slide_objects_note(course, cx, master);
    }
    if cx.issues.len() > first_new {
        let label = master_label(master);
        for issue in cx.issues.get_mut(first_new..).into_iter().flatten() {
            if !issue.message.starts_with(&label) {
                issue.message = format!("{label}: {}", issue.message);
            }
        }
    }
    if !cx.skip_warnings && !cx.should_stop() && slide_has_unsupported_script(master) {
        let label = master_label(master);
        cx.warn(format!(
            "{label}: text uses characters the bundled Inter font has no glyphs for; right-to-left and complex shaping are not supported"
        ));
    }
}

/// True when any learner-visible string on `slide` uses a script the bundled
/// font cannot draw.
pub(super) fn slide_has_unsupported_script(slide: &Slide) -> bool {
    let bad = |s: &str| s.chars().any(crate::script_unsupported);
    if bad(&slide.title) || bad(&slide.notes) {
        return true;
    }
    let object_bad = |o: &Object| {
        if let Some(description) = &o.description
            && bad(description)
        {
            return true;
        }
        (match &o.kind {
            ObjectKind::Text { text, runs, .. } => {
                bad(text) || runs.iter().any(|run| bad(&run.text))
            }
            ObjectKind::Button { label, .. } => bad(label),
            ObjectKind::Image { alt, .. } => bad(alt),
            ObjectKind::Shape { text, .. } => text
                .as_ref()
                .is_some_and(|text| bad(&text.text) || text.runs.iter().any(|run| bad(&run.text))),
            ObjectKind::Table { rows, .. } => rows.iter().any(|row| {
                row.cells
                    .iter()
                    .any(|cell| bad(&cell.text) || cell.runs.iter().any(|run| bad(&run.text)))
            }),
            ObjectKind::TextEntry { placeholder, .. } => bad(placeholder),
            ObjectKind::Checkbox { label, .. } => bad(label),
            ObjectKind::RadioGroup { options, .. } => {
                options.iter().any(|option| bad(&option.label))
            }
            ObjectKind::Marker {
                title, body, runs, ..
            } => bad(title) || bad(body) || runs.iter().any(|run| bad(&run.text)),
            ObjectKind::Audio { .. }
            | ObjectKind::Video { .. }
            | ObjectKind::Lottie { .. }
            | ObjectKind::Web { .. }
            | ObjectKind::Slider { .. }
            | ObjectKind::Dial { .. }
            | ObjectKind::ScrollPanel { .. }
            | ObjectKind::Timer { .. }
            | ObjectKind::ProgressMeter { .. }
            | ObjectKind::Path { .. }
            | ObjectKind::Icon { .. }
            | ObjectKind::Spotlight { .. }
            | ObjectKind::Hotspot { .. } => false,
        }) || o.states.iter().any(|state| {
            state.text.as_deref().is_some_and(bad)
                || state
                    .runs
                    .as_deref()
                    .is_some_and(|runs| runs.iter().any(|run| bad(&run.text)))
                || state.extras.iter().any(|extra| match &extra.kind {
                    StateExtraKind::Text { text, runs, .. } => {
                        bad(text) || runs.iter().any(|run| bad(&run.text))
                    }
                    StateExtraKind::Shape { text: Some(t), .. } => {
                        bad(&t.text) || t.runs.iter().any(|run| bad(&run.text))
                    }
                    StateExtraKind::Image { alt, .. } => bad(alt),
                    StateExtraKind::Shape { text: None, .. } | StateExtraKind::Path { .. } => false,
                })
        })
    };
    if slide.objects.iter().any(object_bad)
        || slide
            .layers
            .iter()
            .flat_map(|layer| layer.objects.iter())
            .any(object_bad)
    {
        return true;
    }
    slide.question.as_ref().is_some_and(|question| {
        bad(&question.prompt)
            || question.choices.iter().any(|choice| bad(&choice.text))
            || question.accepted.iter().any(|answer| bad(answer))
            || question
                .pairs
                .iter()
                .any(|pair| bad(&pair.left) || bad(&pair.right))
    })
}

/// Validate explicit [`Group`] records on a slide base layer or slide layer.
fn check_groups_list<'a>(
    cx: &mut Ctx<'_>,
    slide: &'a Slide,
    owner_objects: &[Object],
    groups: &'a [Group],
    ids: &mut BTreeSet<&'a str>,
    is_master: bool,
    timeline_ms: u32,
) {
    for (gi, g) in groups.iter().enumerate() {
        cx.with_index(gi, |cx| {
            if !valid_name(&g.id) {
                cx.err_at(
                    "id",
                    format!("group id {:?} must be 1-128 chars of [A-Za-z0-9_-]", g.id),
                );
            }
            if !ids.insert(g.id.as_str()) {
                cx.err_at(
                    "id",
                    format!(
                        "group id {:?} is duplicated or collides with an object or layer id on slide {:?}",
                        g.id, slide.id
                    ),
                );
            }
            if cx.should_stop() {
                return;
            }
            let members: Vec<&Object> = owner_objects
                .iter()
                .filter(|o| o.group.as_deref() == Some(g.id.as_str()))
                .collect();
            if members.is_empty() {
                cx.err(format!(
                    "group {:?} has no member objects on this layer",
                    g.id
                ));
                if cx.should_stop() {
                    return;
                }
            }
            check_animations(
                cx,
                g.entrance.as_ref(),
                g.exit.as_ref(),
                &g.emphasis,
                "a group",
                false,
            );
            if !members.is_empty() {
                let mut start_ms = u32::MAX;
                let mut end_ms: Option<u32> = Some(0);
                for m in &members {
                    start_ms = start_ms.min(m.timing.start_ms);
                    end_ms = match (end_ms, m.timing.end_ms) {
                        (Some(cur), Some(e)) => Some(cur.max(e)),
                        _ => None,
                    };
                }
                let timing = crate::Timing { start_ms, end_ms };
                let who = if is_master || slide.id.is_empty() {
                    format!("group {:?}", g.id)
                } else {
                    format!("group {:?} on slide {:?}", g.id, slide.id)
                };
                check_anim_windows(
                    cx,
                    &who,
                    &timing,
                    g.entrance.as_ref(),
                    g.exit.as_ref(),
                    &g.emphasis,
                    timeline_ms,
                );
            }
            if cx.should_stop() {
                return;
            }
            if !g.interactive {
                return;
            }
            for member in &members {
                if crate::is_disallowed_interactive_group_member(member, slide.question.as_ref()) {
                    cx.err(format!(
                        "interactive group {:?} cannot contain object {:?} (inputs, scrolling panels, web, media, markers, tables, draggable objects, and question items are not allowed)",
                        g.id, member.id
                    ));
                    if cx.should_stop() {
                        return;
                    }
                }
            }
            if !slide.group_has_state(&g.id, &g.initial_state) {
                cx.err_at(
                    "initial_state",
                    format!(
                        "initial_state {:?} is not defined on any member of interactive group {:?}",
                        g.initial_state, g.id
                    ),
                );
            }
        });
        if cx.should_stop() {
            return;
        }
    }
}

/// Warn when a group id has only one member on this layer.
fn check_group_members(cx: &mut Ctx<'_>, objects: &[Object]) {
    if cx.skip_warnings {
        return;
    }
    let mut counts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (index, object) in objects.iter().enumerate() {
        if let Some(group) = object.group.as_deref() {
            let entry = counts.entry(group).or_insert((0, index));
            entry.0 = entry.0.saturating_add(1);
        }
    }
    for (group, (count, index)) in counts {
        if count == 1 {
            cx.with_index(index, |cx| {
                cx.warn(format!("group {group:?} has only one member on this layer"));
            });
        }
    }
}

/// A spotlight's targets must be objects or groups on its own layer. A target that cannot be
/// used is skipped at play time, so every case but "the target is itself a spotlight" is a
/// warning. With warnings skipped only that error is looked for.
fn check_spotlight_targets(cx: &mut Ctx<'_>, objects: &[Object], slide: &Slide) {
    for (index, object) in objects.iter().enumerate() {
        let ObjectKind::Spotlight { targets, .. } = &object.kind else {
            continue;
        };
        for (t, target) in targets.iter().enumerate() {
            let found = objects.iter().find(|o| o.id == *target);
            if cx.skip_warnings
                && !found.is_some_and(|o| matches!(o.kind, ObjectKind::Spotlight { .. }))
            {
                continue;
            }
            let suffix = format!("kind/targets/{t}");
            cx.with_index(index, |cx| {
                if let Some(found) = found {
                    if matches!(found.kind, ObjectKind::Spotlight { .. }) {
                        cx.err_at(&suffix, "a spotlight cannot target another spotlight");
                    } else if found.panel.is_some() {
                        cx.warn_at(
                            &suffix,
                            format!(
                                "target {target:?} is inside a scrolling panel; its hole is skipped"
                            ),
                        );
                    }
                    return;
                }
                if objects.iter().any(|o| o.group.as_deref() == Some(target)) {
                    if objects
                        .iter()
                        .any(|o| o.group.as_deref() == Some(target) && o.panel.is_some())
                    {
                        cx.warn_at(
                            &suffix,
                            format!(
                                "target {target:?} has a member inside a scrolling panel; that member is left out of its hole"
                            ),
                        );
                    }
                    return;
                }
                let on_other_layer = slide.objects.iter().any(|o| o.id == *target)
                    || slide
                        .layers
                        .iter()
                        .any(|l| l.objects.iter().any(|o| o.id == *target))
                    || slide.groups.iter().any(|g| g.id == *target)
                    || slide
                        .layers
                        .iter()
                        .any(|l| l.groups.iter().any(|g| g.id == *target));
                if on_other_layer {
                    cx.warn_at(
                        &suffix,
                        format!("target {target:?} is on another layer; its hole is skipped"),
                    );
                } else {
                    cx.warn_at(
                        &suffix,
                        format!("target {target:?} does not exist; its hole is skipped"),
                    );
                }
            });
        }
        if cx.should_stop() {
            return;
        }
    }
}

/// Check that every `panel` link names a scrolling panel on the same layer,
/// and that no panel sits inside another panel.
fn check_panel_members(cx: &mut Ctx<'_>, objects: &[Object]) {
    for (index, object) in objects.iter().enumerate() {
        let Some(panel_id) = object.panel.as_deref() else {
            continue;
        };
        cx.with_index(index, |cx| {
            if matches!(object.kind, ObjectKind::ScrollPanel { .. }) {
                cx.err_at(
                    "panel",
                    "a scrolling panel cannot be inside another scrolling panel",
                );
                return;
            }
            match objects.iter().find(|candidate| candidate.id == panel_id) {
                None => cx.err_at(
                    "panel",
                    format!("panel {panel_id:?} is not a scrolling panel on this layer"),
                ),
                Some(panel) if !matches!(panel.kind, ObjectKind::ScrollPanel { .. }) => cx.err_at(
                    "panel",
                    format!("object {panel_id:?} is not a scrolling panel"),
                ),
                Some(_) => {}
            }
        });
        if cx.should_stop() {
            return;
        }
    }
}

fn check_draggable_object(cx: &mut Ctx<'_>, slide: &Slide, o: &Object) {
    let Some(drag) = &o.drag else { return };
    if slide.question.as_ref().is_some_and(|q| match q.kind {
        QuestionKind::Hotspot => q.hotspot_image.as_deref() == Some(&o.id),
        QuestionKind::DragDrop => {
            q.drag_items.iter().any(|d| d.item == o.id) || q.drop_targets.iter().any(|t| t == &o.id)
        }
        QuestionKind::MultipleChoice
        | QuestionKind::MultipleResponse
        | QuestionKind::TrueFalse
        | QuestionKind::FillIn
        | QuestionKind::Numeric
        | QuestionKind::WordBank
        | QuestionKind::Sequence
        | QuestionKind::Matching
        | QuestionKind::Likert
        | QuestionKind::ShortAnswer
        | QuestionKind::Essay
        | QuestionKind::Freeform => false,
    }) {
        cx.err_at(
            "drag",
            format!(
                "draggable spec is not allowed on question widget {:?}",
                o.id
            ),
        );
    }
    if cx.should_stop() || drag.targets.is_empty() {
        return;
    }
    for (ti, target_id) in drag.targets.iter().enumerate() {
        if target_id == &o.id {
            cx.with_field("drag", |cx| {
                cx.with_field_index("targets", ti, |cx| {
                    cx.warn("a draggable object lists itself as a drop target");
                });
            });
            if cx.should_stop() {
                return;
            }
            continue;
        }
        if slide.object(target_id).is_none() {
            cx.with_field("drag", |cx| {
                cx.with_field_index("targets", ti, |cx| {
                    cx.err(format!(
                        "target {target_id:?} is not on slide {:?}",
                        slide.id
                    ));
                });
            });
            if cx.should_stop() {
                return;
            }
        }
    }
}

fn check_connector_glue_targets(cx: &mut Ctx<'_>, slide: &Slide, o: &Object) {
    let ObjectKind::Path { path } = &o.kind else {
        return;
    };
    for (end, glue) in [
        ("start_glue", &path.start_glue),
        ("end_glue", &path.end_glue),
    ] {
        if let Some(glue) = glue
            && !glue.object.is_empty()
            && slide.object(&glue.object).is_none()
        {
            cx.with_field("kind", |cx| {
                cx.with_field("path", |cx| {
                    cx.with_field(end, |cx| {
                        cx.warn_at(
                            "object",
                            format!(
                                "glue target {:?} is not on slide {:?}",
                                glue.object, slide.id
                            ),
                        );
                    });
                });
            });
        }
    }
}

fn check_slide_draggable_objects(cx: &mut Ctx<'_>, slide: &Slide) {
    for (i, o) in slide.objects.iter().enumerate() {
        if o.drag.is_some() {
            cx.with_field_index("objects", i, |cx| check_draggable_object(cx, slide, o));
            if cx.should_stop() {
                return;
            }
        }
    }
    for (li, layer) in slide.layers.iter().enumerate() {
        for (i, o) in layer.objects.iter().enumerate() {
            if o.drag.is_some() {
                cx.with_field_index("layers", li, |cx| {
                    cx.with_field_index("objects", i, |cx| check_draggable_object(cx, slide, o));
                });
                if cx.should_stop() {
                    return;
                }
            }
        }
    }
}

/// Check the hidden feedback layouts slide: the fixed id, only the layers `correct`,
/// `incorrect` and `try_again` (each at most once), and nothing else on the slide. Each
/// layer then gets the ordinary slide checks, as a layer of any slide would.
pub(super) fn check_feedback_layouts(course: &Course, cx: &mut Ctx<'_>, slide: &Slide) {
    if !slide.hidden_placeholders.is_empty() {
        cx.err_at(
            "hidden_placeholders",
            "only play slides can hide placeholders",
        );
    }
    let name = crate::FEEDBACK_LAYOUTS_ID;
    if slide.id != name {
        cx.err(format!(
            "feedback layouts slide id must be {name:?}, not {:?}",
            slide.id
        ));
    }
    let mut seen = BTreeSet::new();
    for (i, layer) in slide.layers.iter().enumerate() {
        if crate::FeedbackKind::from_layer_id(&layer.id).is_none() {
            cx.with_field_index("layers", i, |cx| {
                cx.err_at(
                    "id",
                    format!(
                        "feedback layouts hold only the layers correct, incorrect and try_again, not {:?}",
                        layer.id
                    ),
                );
            });
        } else if !seen.insert(layer.id.as_str()) {
            cx.with_field_index("layers", i, |cx| {
                cx.err_at("id", format!("duplicate feedback layout {:?}", layer.id));
            });
        }
        if cx.should_stop() {
            return;
        }
    }
    let message = if !slide.objects.is_empty() {
        Some(("objects", "feedback layouts must not have base objects"))
    } else if !slide.triggers.is_empty() {
        Some(("triggers", "feedback layouts must not have slide triggers"))
    } else if slide.question.is_some() {
        Some(("question", "feedback layouts must not have a question"))
    } else if slide.draw.is_some() {
        Some(("draw", "feedback layouts must not have draw"))
    } else if slide.master.is_some() {
        Some(("master", "feedback layouts must not have a master"))
    } else if slide.preserve {
        Some(("preserve", "feedback layouts cannot be preserved"))
    } else if slide.title_from_slide.is_some() {
        Some((
            "title_from_slide",
            "feedback layouts cannot set title_from_slide",
        ))
    } else if !slide.groups.is_empty() || !slide.cue_points.is_empty() {
        Some((
            "groups",
            "feedback layouts must not have base groups or cue points",
        ))
    } else {
        None
    };
    if let Some((field, message)) = message {
        cx.err_at(field, message);
        return;
    }
    check_slide(course, cx, slide);
}
