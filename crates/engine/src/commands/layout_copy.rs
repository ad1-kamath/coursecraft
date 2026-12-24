//! A slide brought from elsewhere (pasted, or made from a saved template) brings the layout
//! it used: one the course already has with the same look, else a copy of it.

use std::collections::BTreeSet;

use coursecraft_course::{
    Action, Condition, Course, Event, Link, NextRequirement, Object, ObjectKind, Slide,
    SlideTarget, StateExtraKind, TextRun, Trigger, ValueSource, builtin_variable_kind,
    is_timer_remaining_variable_on,
};

use super::pack::print_of;

/// `base`, or `base-2`, `base-3` and so on: the first no slide or master has had.
fn free_id(course: &Course, base: &str) -> String {
    let taken: BTreeSet<&str> = course.taken_slide_ids().collect();
    let base: String = base.chars().take(100).collect();
    std::iter::once(base.clone())
        .chain((2u64..).map(|n| format!("{base}-{n}")))
        .find(|id| !taken.contains(id.as_str()))
        .unwrap_or(base)
}

fn clear_slide_links_in_runs(runs: &mut [TextRun]) {
    for run in runs {
        if matches!(run.link, Some(Link::Slide { .. })) {
            run.link = None;
        }
    }
}

fn clear_slide_links(obj: &mut Object) {
    match &mut obj.kind {
        ObjectKind::Text { runs, .. } | ObjectKind::Marker { runs, .. } => {
            clear_slide_links_in_runs(runs);
        }
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => clear_slide_links_in_runs(&mut shape_text.runs),
        ObjectKind::Path { path } => {
            if let Some(shape_text) = &mut path.text {
                clear_slide_links_in_runs(&mut shape_text.runs);
            }
        }
        ObjectKind::Table { rows, .. } => {
            for row in rows {
                for cell in &mut row.cells {
                    clear_slide_links_in_runs(&mut cell.runs);
                }
            }
        }
        _ => {}
    }
    for state in &mut obj.states {
        if let Some(runs) = &mut state.runs {
            clear_slide_links_in_runs(runs);
        }
        for extra in &mut state.extras {
            match &mut extra.kind {
                StateExtraKind::Text { runs, .. } => clear_slide_links_in_runs(runs),
                StateExtraKind::Shape {
                    text: Some(shape_text),
                    ..
                } => clear_slide_links_in_runs(&mut shape_text.runs),
                StateExtraKind::Path { path } => {
                    if let Some(shape_text) = &mut path.text {
                        clear_slide_links_in_runs(&mut shape_text.runs);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Whether `name` is a custom course variable rather than a built-in or a timer on `master`.
fn is_course_variable(master: &Slide, name: &str) -> bool {
    builtin_variable_kind(name).is_none() && !is_timer_remaining_variable_on(master, name)
}

fn condition_uses_course_target(master: &Slide, cond: &Condition) -> bool {
    match cond {
        Condition::All(list) | Condition::Any(list) => list
            .iter()
            .any(|inner| condition_uses_course_target(master, inner)),
        Condition::Not(inner) => condition_uses_course_target(master, inner),
        Condition::Compare {
            variable, value, ..
        } => {
            is_course_variable(master, variable)
                || matches!(
                    value,
                    ValueSource::Variable { variable } if is_course_variable(master, variable)
                )
        }
        Condition::ObjectState { .. } => false,
    }
}

/// Whether `trigger` names a source-course slide, scene, or custom variable.
/// Another course's slide or variable of the same id is a different target (and may even
/// have another type), so a brought master drops it rather than failing or silently retargeting.
fn trigger_uses_course_target(master: &Slide, trigger: &Trigger) -> bool {
    let event_external = matches!(
        &trigger.when,
        Event::VariableChanges { variable } if is_course_variable(master, variable)
    );
    let action_external = match &trigger.action {
        Action::JumpToSlide {
            target: SlideTarget::Id(_) | SlideTarget::Scene(_),
        }
        | Action::LightboxSlide { .. } => true,
        Action::SetVariable {
            variable, value, ..
        } => {
            is_course_variable(master, variable)
                || matches!(
                    value,
                    Some(ValueSource::Variable { variable })
                        if is_course_variable(master, variable)
                )
        }
        _ => false,
    };
    let cond_external = trigger
        .condition
        .as_ref()
        .is_some_and(|c| condition_uses_course_target(master, c));
    event_external || action_external || cond_external
}

/// `master` as another course would hold it: it belongs to no theme pack, and with
/// `unlink`, its links to named text styles (other than built-in ones), slide links, and
/// source-course or invalid triggers are dropped (the text keeps its own look). Another
/// course's style, slide, or variable of the same id is a different target.
fn as_held(course: &Course, master: &Slide, unlink: bool) -> Slide {
    let mut out = master.clone();
    out.pack.clear();
    out.uid.clear();
    for object in out
        .objects
        .iter_mut()
        .chain(out.layers.iter_mut().flat_map(|l| l.objects.iter_mut()))
    {
        if unlink {
            if let ObjectKind::Text { text_style, .. } = &mut object.kind
                && text_style
                    .as_deref()
                    .is_some_and(|id| !coursecraft_course::is_builtin_text_style(id))
            {
                *text_style = None;
            }
            clear_slide_links(object);
        }
    }
    if unlink {
        if let Some(overrides) = &mut out.player
            && let Some(NextRequirement::Variable { name }) = &overrides.next_requires
            && builtin_variable_kind(name).is_none()
        {
            overrides.next_requires = None;
        }
        let triggers = std::mem::take(&mut out.triggers);
        out.triggers = triggers
            .into_iter()
            .filter(|t| {
                !trigger_uses_course_target(&out, t)
                    && course
                        .validate_trigger_errors(&out, None, t, true)
                        .is_none()
            })
            .collect();
        let mut layer_triggers: Vec<Vec<Trigger>> = out
            .layers
            .iter_mut()
            .map(|l| std::mem::take(&mut l.triggers))
            .collect();
        for (i, triggers) in layer_triggers.iter_mut().enumerate() {
            let Some(layer_id) = out.layers.get(i).map(|l| l.id.clone()) else {
                continue;
            };
            let kept: Vec<Trigger> = std::mem::take(triggers)
                .into_iter()
                .filter(|t| {
                    !trigger_uses_course_target(&out, t)
                        && course
                            .validate_trigger_errors(&out, Some(&layer_id), t, true)
                            .is_none()
                })
                .collect();
            if let Some(layer) = out.layers.get_mut(i) {
                layer.triggers = kept;
            }
        }
    }
    out
}

/// The course's master that looks like `wanted` under an equal slide master.
fn find_same(course: &Course, id: &str, wanted: &Slide, parent: Option<&Slide>) -> Option<String> {
    let wanted_print = print_of(wanted);
    let parent_print = parent.map(print_of);
    let same = |master: &Slide| {
        let above = match &master.master {
            Some(_) => course.layout_parent(master).map(print_of),
            None => None,
        };
        master.master.is_some() == parent_print.is_some()
            && above == parent_print
            && print_of(master) == wanted_print
    };
    course
        .master(id)
        .filter(|m| same(m))
        .or_else(|| course.masters.iter().find(|m| same(m)))
        .map(|m| m.id.clone())
}

/// The course's id for master `id` of `layouts` (a layout and its slide master, or a slide
/// master alone), adding what the course does not have. `None` when `layouts` does not
/// hold it whole.
pub(super) fn bring_layout(course: &mut Course, id: &str, layouts: &[Slide]) -> Option<String> {
    let wanted = layouts.iter().find(|m| m.id == id)?;
    let parent = match wanted.master.as_deref() {
        Some(parent) => Some(
            layouts
                .iter()
                .find(|m| m.id == parent && m.id != id && m.master.is_none())?,
        ),
        None => None,
    };
    // First as given, which finds the layout in the course it was copied from.
    for unlink in [false, true] {
        let wanted = as_held(course, wanted, unlink);
        let parent = parent.map(|p| as_held(course, p, unlink));
        if let Some(found) = find_same(course, id, &wanted, parent.as_ref()) {
            return Some(found);
        }
    }
    let wanted = as_held(course, wanted, true);
    let parent = parent.map(|p| as_held(course, p, true));
    let mut copy = wanted;
    if let Some(mut parent) = parent {
        let print = print_of(&parent);
        let held = course
            .masters
            .iter()
            .find(|m| m.master.is_none() && print_of(m) == print)
            .map(|m| m.id.clone());
        let parent_id = held.unwrap_or_else(|| {
            parent.id = free_id(course, &parent.id);
            let id = parent.id.clone();
            course.masters.push(parent);
            id
        });
        copy.master = Some(parent_id);
    }
    copy.id = free_id(course, &copy.id);
    let id = copy.id.clone();
    let at = course
        .masters
        .iter()
        .rposition(|m| {
            copy.master.is_some()
                && (Some(m.id.as_str()) == copy.master.as_deref() || m.master == copy.master)
        })
        .map_or(course.masters.len(), |i| i.saturating_add(1));
    course.masters.insert(at.min(course.masters.len()), copy);
    Some(id)
}
