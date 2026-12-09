//! Every place a course names a variable, walked once.
//!
//! Two kinds of reference exist:
//!
//! - **Fields**: a variable name stored in the model (trigger events and
//!   actions, conditions, input objects, the Next rule, freeform grading).
//!   [`visit_variable_fields`] and [`visit_variable_fields_mut`] walk them;
//!   both are generated from one body, so the read and write walks can never
//!   disagree about where names live.
//! - **Text**: `%Name%` references inside author text, found through the
//!   string walk in [`crate::strings`].
//!
//! [`variable_use_counts`] and [`rename_variable`] build on both.

use std::collections::BTreeMap;

use crate::strings::{StringTarget, course_string_locations, string_mut, variable_reference_spans};
use crate::{
    Action, Condition, Course, Event, NextRequirement, Object, ObjectKind, Slide, Trigger,
    ValueSource,
};

macro_rules! define_walk {
    ($course_fn:ident, $slide_fn:ident, $object_fn:ident, $trigger_fn:ident, $condition_fn:ident; $($m:tt)?) => {
        fn $slide_fn(slide: & $($m)? Slide, f: &mut dyn FnMut(& $($m)? String)) {
            if let Some(player) = & $($m)? slide.player
                && let Some(NextRequirement::Variable { name }) = & $($m)? player.next_requires
            {
                f(name);
            }
            for object in & $($m)? slide.objects {
                $object_fn(object, f);
            }
            for trigger in & $($m)? slide.triggers {
                $trigger_fn(trigger, f);
            }
            for layer in & $($m)? slide.layers {
                for object in & $($m)? layer.objects {
                    $object_fn(object, f);
                }
                for trigger in & $($m)? layer.triggers {
                    $trigger_fn(trigger, f);
                }
            }
            if let Some(question) = & $($m)? slide.question
                && let Some(condition) = & $($m)? question.correct_when
            {
                $condition_fn(condition, f);
            }
        }

        fn $object_fn(object: & $($m)? Object, f: &mut dyn FnMut(& $($m)? String)) {
            match & $($m)? object.kind {
                ObjectKind::TextEntry { variable, .. }
                | ObjectKind::RadioGroup { variable, .. }
                | ObjectKind::Slider { variable, .. }
                | ObjectKind::Dial { variable, .. }
                | ObjectKind::ProgressMeter { variable, .. }
                | ObjectKind::Checkbox { variable, .. } => f(variable),
                _ => {}
            }
        }

        fn $trigger_fn(trigger: & $($m)? Trigger, f: &mut dyn FnMut(& $($m)? String)) {
            if let Event::VariableChanges { variable } = & $($m)? trigger.when {
                f(variable);
            }
            if let Action::SetVariable { variable, value, .. } = & $($m)? trigger.action {
                f(variable);
                if let Some(ValueSource::Variable { variable }) = value {
                    f(variable);
                }
            }
            if let Some(condition) = & $($m)? trigger.condition {
                $condition_fn(condition, f);
            }
        }

        fn $condition_fn(condition: & $($m)? Condition, f: &mut dyn FnMut(& $($m)? String)) {
            match condition {
                Condition::All(list) | Condition::Any(list) => {
                    for c in list {
                        $condition_fn(c, f);
                    }
                }
                Condition::Not(inner) => $condition_fn(inner, f),
                Condition::Compare { variable, value, .. } => {
                    f(variable);
                    if let ValueSource::Variable { variable } = value {
                        f(variable);
                    }
                }
                Condition::ObjectState { .. } => {}
            }
        }

        /// Visit every variable name stored in a field of `course`: the Next
        /// rule, then scene slides, masters, templates and bank slides.
        pub fn $course_fn(course: & $($m)? Course, f: &mut dyn FnMut(& $($m)? String)) {
            if let NextRequirement::Variable { name } = & $($m)? course.player.next_requires {
                f(name);
            }
            for scene in & $($m)? course.scenes {
                for slide in & $($m)? scene.slides {
                    $slide_fn(slide, f);
                }
            }
            for slide in & $($m)? course.masters {
                $slide_fn(slide, f);
            }
            for slide in & $($m)? course.templates {
                $slide_fn(slide, f);
            }
            for slide in & $($m)? course.feedback_layouts {
                $slide_fn(slide, f);
            }
            for bank in & $($m)? course.banks {
                for slide in & $($m)? bank.slides {
                    $slide_fn(slide, f);
                }
            }
        }
    };
}

define_walk!(visit_variable_fields, slide_fields, object_fields, trigger_fields, condition_fields;);
define_walk!(visit_variable_fields_mut, slide_fields_mut, object_fields_mut, trigger_fields_mut, condition_fields_mut; mut);

/// How many times each variable name is used in `course`: stored fields plus
/// `%Name%` references in text. Names that are not variables (built-ins,
/// timers, unknown references) are counted too; callers look up what they need.
#[must_use]
pub fn variable_use_counts(course: &Course) -> BTreeMap<String, usize> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut bump = |name: &str| {
        let n = counts.entry(name.to_owned()).or_default();
        *n = n.saturating_add(1);
    };
    visit_variable_fields(course, &mut |name| bump(name));
    for item in crate::strings::course_strings(course) {
        for span in variable_reference_spans(&item.text) {
            if let Some(name) = item
                .text
                .get(span.start.saturating_add(1)..span.end.saturating_sub(1))
            {
                bump(name);
            }
        }
    }
    counts
}

/// Rename every use of variable `old` to `new`, in fields and in `%old%` text
/// references. Returns how many uses changed. Does not touch the variable's
/// definition; callers rename that themselves.
pub fn rename_variable(course: &mut Course, old: &str, new: &str) -> usize {
    let mut changed = 0usize;
    visit_variable_fields_mut(course, &mut |name| {
        if name == old {
            new.clone_into(name);
            changed = changed.saturating_add(1);
        }
    });
    for location in course_string_locations(course) {
        let Some(target) = string_mut(course, &location) else {
            continue;
        };
        changed = changed.saturating_add(match target {
            StringTarget::Plain(text) => rename_in_text(text, old, new),
            StringTarget::Optional(slot) => slot
                .as_mut()
                .map_or(0, |text| rename_in_text(text, old, new)),
            StringTarget::Runs { text, runs } => {
                if runs.is_empty() {
                    rename_in_text(text, old, new)
                } else {
                    // References never span runs: rename each run, then rejoin.
                    let n = runs
                        .iter_mut()
                        .map(|run| rename_in_text(&mut run.text, old, new))
                        .fold(0usize, usize::saturating_add);
                    *text = runs.iter().map(|run| run.text.as_str()).collect();
                    n
                }
            }
        });
    }
    changed
}

/// Replace each `%old%` reference in `text` with `%new%`; returns how many.
fn rename_in_text(text: &mut String, old: &str, new: &str) -> usize {
    let spans: Vec<_> = variable_reference_spans(text)
        .into_iter()
        .filter(|s| text.get(s.start.saturating_add(1)..s.end.saturating_sub(1)) == Some(old))
        .collect();
    if spans.is_empty() {
        return 0;
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    for span in &spans {
        out.push_str(text.get(last..span.start).unwrap_or_default());
        out.push('%');
        out.push_str(new);
        out.push('%');
        last = span.end;
    }
    out.push_str(text.get(last..).unwrap_or_default());
    *text = out;
    spans.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_in_text_keeps_escapes_and_other_names() {
        let mut t = "%a% and %ab% cost 100%% %a%".to_owned();
        assert_eq!(rename_in_text(&mut t, "a", "score"), 2);
        assert_eq!(t, "%score% and %ab% cost 100%% %score%");
        assert_eq!(rename_in_text(&mut t, "zz", "y"), 0);
    }
}
