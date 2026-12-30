//! Pure, linear-time Logic Guard checks (`Severity::Warning`) for
//! `Course::validate`. Never runs on `first_error()` / `is_playable()`.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use crate::{
    Action, Condition, Course, Event, Issue, Layer, Link, MAX_CONDITION_DEPTH, NextRequirement,
    Object, ObjectKind, OtherLayers, Severity, Slide, SlideTarget, Trigger, ValueSource, VarOp,
    builtin_variable_kind, course_map,
};

/// Safe, single-command fix for a Logic Guard warning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogicFix {
    MoveTriggerBefore {
        slide: String,
        layer: Option<String>,
        from: usize,
        to: usize,
    },
    KeepOtherLayersVisible {
        slide: String,
        layer: String,
    },
    AllowBaseClicks {
        slide: String,
        layer: String,
    },
}

/// Suggest a safe one-click fix for a Logic Guard warning, if one exists.
#[must_use]
pub fn suggest_logic_fix(course: &Course, path: &str, message: &str) -> Option<LogicFix> {
    let target = parse_path_target(course, path)?;
    match target {
        PathTarget::Trigger {
            slide,
            play_pos,
            layer,
            triggers,
            index,
        } => {
            let trigger = triggers.get(index)?;
            if trigger.disabled {
                return None;
            }
            if message.contains("earlier trigger on the same event leaves the slide") {
                let earliest = triggers.iter().take(index).position(|earlier| {
                    !earlier.disabled
                        && EventKey(&earlier.when) == EventKey(&trigger.when)
                        && earlier.condition.is_none()
                        && action_leaves_slide(&earlier.action, play_pos)
                })?;
                return Some(LogicFix::MoveTriggerBefore {
                    slide: slide.id.clone(),
                    layer: layer.map(|l| l.id.clone()),
                    from: index,
                    to: earliest,
                });
            }
            if message.contains("hides layer")
                && let Action::ShowLayer {
                    layer: shown,
                    others: None,
                } = &trigger.action
                && slide
                    .layers
                    .iter()
                    .any(|l| l.id == *shown && l.hide_other_layers)
            {
                return Some(LogicFix::KeepOtherLayersVisible {
                    slide: slide.id.clone(),
                    layer: shown.clone(),
                });
            }
            None
        }
        PathTarget::Layer { slide, layer } => {
            if message.contains("blocks clicks on the slide") && layer.prevent_base_clicks {
                Some(LogicFix::AllowBaseClicks {
                    slide: slide.id.clone(),
                    layer: layer.id.clone(),
                })
            } else {
                None
            }
        }
    }
}

/// Run all Logic Guard checks on `course` and return warnings.
pub fn check_logic_guard(course: &Course) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_unreachable_slides(course, &mut issues);
    check_unchanged_variables(course, &mut issues);

    let total_play = course.slides().count();
    let mut play_index = 0usize;
    for (si, scene) in course.scenes.iter().enumerate() {
        for (li, slide) in scene.slides.iter().enumerate() {
            let prefix = format!("/scenes/{si}/slides/{li}");
            check_slide_logic(slide, &prefix, Some((play_index, total_play)), &mut issues);
            play_index = play_index.saturating_add(1);
        }
    }
    for (bi, bank) in course.banks.iter().enumerate() {
        for (si, slide) in bank.slides.iter().enumerate() {
            let prefix = format!("/banks/{bi}/slides/{si}");
            check_slide_logic(slide, &prefix, None, &mut issues);
        }
    }

    issues
}

pub(crate) fn push_warning(issues: &mut Vec<Issue>, path: String, message: String) {
    issues.push(Issue {
        severity: Severity::Warning,
        path,
        message,
        font: None,
        objects: Vec::new(),
    });
}

pub(crate) fn check_unreachable_slides(course: &Course, issues: &mut Vec<Issue>) {
    let unreachable = course_map::unreachable_slide_ids(course);
    if unreachable.is_empty() {
        return;
    }
    for (si, scene) in course.scenes.iter().enumerate() {
        for (li, slide) in scene.slides.iter().enumerate() {
            if unreachable.contains(&slide.id) {
                let title = if slide.title.is_empty() {
                    &slide.id
                } else {
                    &slide.title
                };
                push_warning(
                    issues,
                    format!("/scenes/{si}/slides/{li}"),
                    format!("Slide \"{title}\" cannot be reached from the start of the course."),
                );
            }
        }
    }
}

pub(crate) fn check_slide_logic(
    slide: &Slide,
    prefix: &str,
    play_pos: Option<(usize, usize)>,
    issues: &mut Vec<Issue>,
) {
    let layer_map: HashMap<&str, &Layer> = slide
        .layers
        .iter()
        .map(|layer| (layer.id.as_str(), layer))
        .collect();

    check_trigger_list(
        slide,
        &slide.triggers,
        &format!("{prefix}/triggers"),
        play_pos,
        &layer_map,
        issues,
    );
    for (ly, layer) in slide.layers.iter().enumerate() {
        check_trigger_list(
            slide,
            &layer.triggers,
            &format!("{prefix}/layers/{ly}/triggers"),
            play_pos,
            &layer_map,
            issues,
        );
    }

    check_unshown_layers(slide, prefix, issues);
    check_modal_layer_traps(slide, prefix, &layer_map, issues);
    check_variable_cycles(slide, prefix, issues);
    crate::layer_loops::check_layer_loops(slide, prefix, issues);
    check_double_click_keyboard(slide, prefix, issues);
}

pub(crate) fn has_double_click_keyboard_equivalent(
    slide: &Slide,
    object: &str,
    action: &Action,
) -> bool {
    slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        .filter(|t| !t.disabled)
        .any(|t| match &t.when {
            Event::Click { object: o } => o == object,
            Event::KeyPressed {
                object: Some(o), ..
            } => o == object,
            Event::KeyPressed { object: None, .. } => t.action == *action,
            _ => false,
        })
}

fn check_double_click_keyboard(slide: &Slide, prefix: &str, issues: &mut Vec<Issue>) {
    let slide_path = format!("{prefix}/triggers");
    let lists = std::iter::once((&slide.triggers, slide_path)).chain(
        slide
            .layers
            .iter()
            .enumerate()
            .map(|(ly, layer)| (&layer.triggers, format!("{prefix}/layers/{ly}/triggers"))),
    );
    for (triggers, list_path) in lists {
        for (index, trigger) in triggers.iter().enumerate() {
            if trigger.disabled {
                continue;
            }
            if let Event::DoubleClick { object } = &trigger.when
                && !has_double_click_keyboard_equivalent(slide, object, &trigger.action)
            {
                push_warning(
                    issues,
                    format!("{list_path}/{index}"),
                    "Double-click has no keyboard equivalent; add a click or key trigger too."
                        .to_owned(),
                );
            }
        }
    }
}

/// One `variable_changes` trigger that sets a variable again, as a graph edge.
struct VarEdge<'a> {
    from: &'a str,
    to: &'a str,
    path: String,
}

/// True when running the action again keeps changing the variable, so a cycle
/// through it never settles. Assigning a constant or a copy of another
/// variable settles after one pass, so it is not an edge.
fn set_keeps_changing(op: VarOp, value: Option<&ValueSource>) -> bool {
    match op {
        VarOp::Assign => matches!(value, Some(ValueSource::Random { .. })),
        VarOp::Add
        | VarOp::Subtract
        | VarOp::Multiply
        | VarOp::Divide
        | VarOp::Toggle
        | VarOp::Append => true,
        // Doing these again with the same value changes nothing more.
        VarOp::Modulo | VarOp::Min | VarOp::Max | VarOp::Round | VarOp::Absolute => false,
    }
}

/// Warn about `variable_changes` triggers that can start each other forever
/// (for example `x` changes, add 1 to `x`). At run time the action cap
/// (`MAX_ACTIONS_PER_INPUT` in the logic crate) stops such a loop; this tells the author first.
/// Only unconditional triggers count: a condition is taken as the guard.
fn check_variable_cycles(slide: &Slide, prefix: &str, issues: &mut Vec<Issue>) {
    let mut edges: Vec<VarEdge<'_>> = Vec::new();
    let lists = std::iter::once((format!("{prefix}/triggers"), slide.triggers.as_slice())).chain(
        slide.layers.iter().enumerate().map(|(ly, layer)| {
            (
                format!("{prefix}/layers/{ly}/triggers"),
                layer.triggers.as_slice(),
            )
        }),
    );
    for (list_path, triggers) in lists {
        for (index, trigger) in triggers.iter().enumerate() {
            if trigger.disabled || trigger.condition.is_some() {
                continue;
            }
            let (
                Event::VariableChanges { variable: from },
                Action::SetVariable {
                    variable: to,
                    op,
                    value,
                },
            ) = (&trigger.when, &trigger.action)
            else {
                continue;
            };
            if set_keeps_changing(*op, value.as_ref()) {
                edges.push(VarEdge {
                    from: from.as_str(),
                    to: to.as_str(),
                    path: format!("{list_path}/{index}"),
                });
            }
        }
    }
    let mut warned: HashSet<&str> = HashSet::new();
    for edge in &edges {
        if warned.contains(edge.from) || !reaches(&edges, edge.to, edge.from) {
            continue;
        }
        warned.insert(edge.from);
        push_warning(
            issues,
            edge.path.clone(),
            format!(
                "Triggers that run when \"{}\" changes keep running each other: this one sets \
                 \"{}\", which leads back to \"{}\". The player cuts such a loop off; \
                 add a condition so it can end.",
                edge.from, edge.to, edge.from
            ),
        );
    }
}

/// Whether `target` can be reached from `start` along `edges` (a variable
/// reaches itself).
fn reaches(edges: &[VarEdge<'_>], start: &str, target: &str) -> bool {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut stack = vec![start];
    while let Some(node) = stack.pop() {
        if node == target {
            return true;
        }
        if !seen.insert(node) {
            continue;
        }
        stack.extend(edges.iter().filter(|e| e.from == node).map(|e| e.to));
    }
    false
}

fn check_trigger_list(
    slide: &Slide,
    triggers: &[Trigger],
    list_prefix: &str,
    play_pos: Option<(usize, usize)>,
    layer_map: &HashMap<&str, &Layer>,
    issues: &mut Vec<Issue>,
) {
    let mut left_on_event: HashSet<EventKey<'_>> = HashSet::new();
    let mut shown_on_event: HashMap<EventKey<'_>, Vec<(&str, Option<&Condition>)>> = HashMap::new();

    for (ti, trigger) in triggers.iter().enumerate() {
        if trigger.disabled {
            continue;
        }
        let trigger_path = format!("{list_prefix}/{ti}");
        let key = EventKey(&trigger.when);

        if left_on_event.contains(&key) {
            push_warning(
                issues,
                trigger_path.clone(),
                "Trigger can never run because an earlier trigger on the same event leaves the slide.".to_owned(),
            );
        } else if trigger.condition.is_none() && action_leaves_slide(&trigger.action, play_pos) {
            left_on_event.insert(key);
        }

        if let Action::ShowLayer {
            layer: l2_id,
            others,
        } = &trigger.action
            && let Some(l2) = layer_map.get(l2_id.as_str())
        {
            if OtherLayers::hidden_by(*others, l2)
                && let Some(earlier) = shown_on_event.get(&key)
            {
                for &(l1_id, c1) in earlier.iter().rev() {
                    if l1_id != l2_id.as_str()
                        && (trigger.condition.is_none() || trigger.condition.as_ref() == c1)
                    {
                        let l1_name = layer_map
                            .get(l1_id)
                            .map(|l| display_layer_name(l))
                            .unwrap_or(l1_id);
                        push_warning(
                            issues,
                            trigger_path.clone(),
                            format!(
                                "This Show layer trigger hides layer \"{l1_name}\" shown by an earlier trigger on the same event."
                            ),
                        );
                        break;
                    }
                }
            }
            shown_on_event
                .entry(key)
                .or_default()
                .push((l2_id.as_str(), trigger.condition.as_ref()));
        }

        if let Event::KeyPressed {
            key: pressed_key,
            object: Some(obj_id),
        } = &trigger.when
            && key_is_for_control(slide, obj_id, pressed_key)
        {
            push_warning(
                issues,
                trigger_path,
                format!(
                    "Key \"{pressed_key}\" is handled by focused control \"{obj_id}\", so this trigger never fires."
                ),
            );
        }
    }
}

fn action_leaves_slide(action: &Action, play_pos: Option<(usize, usize)>) -> bool {
    match action {
        Action::ExitCourse | Action::RestartCourse { confirm: false } => true,
        Action::JumpToSlide { target } => match target {
            SlideTarget::Next => match play_pos {
                Some((idx, total)) => idx.saturating_add(1) < total,
                None => true,
            },
            SlideTarget::Previous => match play_pos {
                Some((idx, _)) => idx > 0,
                None => true,
            },
            SlideTarget::LastVisited | SlideTarget::Id(_) | SlideTarget::Scene(_) => true,
        },
        _ => false,
    }
}

fn check_unshown_layers(slide: &Slide, prefix: &str, issues: &mut Vec<Issue>) {
    if slide.layers.is_empty() {
        return;
    }
    let mut shown: HashSet<&str> = HashSet::new();
    for trigger in slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
    {
        if !trigger.disabled
            && let Action::ShowLayer { layer, .. } = &trigger.action
        {
            shown.insert(layer.as_str());
        }
    }
    if let Some(q) = &slide.question {
        if let Some(id) = q.correct_layer.as_deref() {
            shown.insert(id);
        }
        if let Some(id) = q.incorrect_layer.as_deref() {
            shown.insert(id);
        }
        if let Some(id) = q.try_again_layer.as_deref() {
            shown.insert(id);
        }
        for entry in &q.object_feedback {
            shown.insert(entry.layer.as_str());
        }
        for choice in &q.choices {
            if let Some(id) = choice.feedback_layer.as_deref() {
                shown.insert(id);
            }
        }
    }

    for (ly, layer) in slide.layers.iter().enumerate() {
        if !shown.contains(layer.id.as_str()) {
            let name = display_layer_name(layer);
            push_warning(
                issues,
                format!("{prefix}/layers/{ly}"),
                format!("Layer \"{name}\" is never shown by any trigger or question."),
            );
        }
    }
}

fn check_modal_layer_traps(
    slide: &Slide,
    prefix: &str,
    layer_map: &HashMap<&str, &Layer>,
    issues: &mut Vec<Issue>,
) {
    for (ly, layer) in slide.layers.iter().enumerate() {
        if !layer.prevent_base_clicks {
            continue;
        }
        if is_modal_layer_escapable(slide, layer, layer_map) {
            continue;
        }
        let name = display_layer_name(layer);
        push_warning(
            issues,
            format!("{prefix}/layers/{ly}"),
            format!(
                "Layer \"{name}\" blocks clicks on the slide and has no way to close or leave."
            ),
        );
    }
}

fn is_modal_layer_escapable(
    slide: &Slide,
    layer: &Layer,
    layer_map: &HashMap<&str, &Layer>,
) -> bool {
    if layer.is_dialog() {
        return true;
    }
    if layer.hide_when_timeline_ends && layer.duration_ms > 0 {
        return true;
    }
    if layer
        .triggers
        .iter()
        .any(|t| !t.disabled && action_escapes_modal(&t.action, &layer.id, true, layer_map))
    {
        return true;
    }
    if slide.triggers.iter().any(|t| {
        !t.disabled
            && event_reachable_while_modal(&t.when, layer)
            && action_escapes_modal(&t.action, &layer.id, false, layer_map)
    }) {
        return true;
    }
    layer.objects.iter().any(object_has_slide_link)
}

fn event_reachable_while_modal(event: &Event, layer: &Layer) -> bool {
    match event {
        Event::TimelineEnds { layer: target } => match target.as_deref() {
            None => !layer.pauses_base_timeline(),
            Some(id) if id == layer.id => layer.duration_ms > 0,
            Some(_) => true,
        },
        Event::TimelineReaches {
            layer: target, cue, ..
        } => match target.as_deref() {
            None => !layer.pauses_base_timeline(),
            Some(id) if id == layer.id => layer.duration_ms > 0 || cue.is_some(),
            Some(_) => true,
        },
        Event::KeyPressed { .. }
        | Event::TimerEnds { .. }
        | Event::MediaEnds { .. }
        | Event::VariableChanges { .. }
        | Event::CueReached { .. }
        | Event::StateChanges { .. }
        | Event::MediaStarts { .. }
        | Event::MediaPauses { .. }
        | Event::MediaReaches { .. }
        | Event::AnimationCompletes { .. } => true,
        Event::LayerShown { layer: shown } => *shown == layer.id,
        Event::Click { object }
        | Event::DoubleClick { object }
        | Event::ClickOutside { object }
        | Event::HoverStart { object, .. }
        | Event::HoverEnd { object }
        | Event::MarkerOpened { object }
        | Event::MarkerClosed { object }
        | Event::FocusGained { object }
        | Event::FocusLost { object }
        | Event::RightClick { object }
        | Event::SliderReleased { object }
        | Event::DroppedOn { object, .. } => {
            layer.objects.iter().any(|o| o.id == *object)
                || layer.groups.iter().any(|g| g.id == *object)
        }
        _ => false,
    }
}

fn action_escapes_modal(
    action: &Action,
    layer_id: &str,
    on_this_layer: bool,
    layer_map: &HashMap<&str, &Layer>,
) -> bool {
    match action {
        Action::HideLayer { layer: None } => on_this_layer,
        Action::HideLayer { layer: Some(id) } => id == layer_id,
        Action::JumpToSlide { .. }
        | Action::ExitCourse
        | Action::RestartCourse { .. }
        | Action::CloseLightbox
        | Action::RetryQuiz
        | Action::ReviewQuiz => true,
        Action::ShowLayer {
            layer: other,
            others,
        } => {
            other != layer_id
                && layer_map
                    .get(other.as_str())
                    .is_some_and(|l| OtherLayers::hidden_by(*others, l))
        }
        _ => false,
    }
}

fn object_has_slide_link(object: &Object) -> bool {
    let mut found = false;
    course_map::visit_object_runs(object, |runs| {
        if !found
            && runs
                .iter()
                .any(|run| matches!(run.link, Some(Link::Slide { .. })))
        {
            found = true;
        }
    });
    found
}

pub(crate) fn check_unchanged_variables(course: &Course, issues: &mut Vec<Issue>) {
    let user_vars: HashSet<&str> = course
        .variables
        .iter()
        .map(|v| v.name.as_str())
        .filter(|name| builtin_variable_kind(name).is_none())
        .collect();
    let mut modified: HashSet<&str> = HashSet::new();
    let mut has_js = false;

    for slide in course
        .slides()
        .chain(course.banks.iter().flat_map(|b| b.slides.iter()))
        .chain(course.masters.iter())
    {
        collect_slide_var_writers(slide, &mut modified, &mut has_js);
    }
    for step in course.player.buttons.iter().flat_map(|b| &b.steps) {
        match &step.action {
            Action::SetVariable { variable, .. } => {
                modified.insert(variable.as_str());
            }
            Action::RunJavaScript { .. } => has_js = true,
            _ => {}
        }
    }

    let total_play = course.slides().count();
    let mut play_index = 0usize;
    for (si, scene) in course.scenes.iter().enumerate() {
        for (li, slide) in scene.slides.iter().enumerate() {
            let prefix = format!("/scenes/{si}/slides/{li}");
            check_lock_states(course, slide, &prefix, issues);
            play_index = play_index.saturating_add(1);
            if !has_js && play_index < total_play {
                check_next_never_opens(course, slide, &prefix, &modified, issues);
            }
        }
    }
    for (bi, bank) in course.banks.iter().enumerate() {
        for (si, slide) in bank.slides.iter().enumerate() {
            check_lock_states(course, slide, &format!("/banks/{bi}/slides/{si}"), issues);
        }
    }
    if user_vars.is_empty() {
        return;
    }

    if let NextRequirement::Variable { name } = &course.player.next_requires
        && user_vars.contains(name.as_str())
        && !modified.contains(name.as_str())
    {
        push_warning(
            issues,
            "/player/next_requires".to_owned(),
            unchanged_var_message(name, has_js),
        );
    }

    if let Some(cond) = &course.tracking.variable {
        check_condition_unchanged_vars(
            cond,
            "/tracking/variable",
            &user_vars,
            &modified,
            has_js,
            issues,
        );
    }

    for (si, scene) in course.scenes.iter().enumerate() {
        for (li, slide) in scene.slides.iter().enumerate() {
            let prefix = format!("/scenes/{si}/slides/{li}");
            check_slide_unchanged_var_reads(slide, &prefix, &user_vars, &modified, has_js, issues);
        }
    }
    for (bi, bank) in course.banks.iter().enumerate() {
        for (si, slide) in bank.slides.iter().enumerate() {
            let prefix = format!("/banks/{bi}/slides/{si}");
            check_slide_unchanged_var_reads(slide, &prefix, &user_vars, &modified, has_js, issues);
        }
    }
}

/// Warn about a lock on Next or Previous that waits for an object state nothing sets.
fn check_lock_states(course: &Course, slide: &Slide, prefix: &str, issues: &mut Vec<Issue>) {
    let Some(player) = &slide.player else {
        return;
    };
    for (field, condition) in [
        ("next_when", &player.next_when),
        ("previous_when", &player.previous_when),
    ] {
        let states = condition
            .as_ref()
            .map(Condition::awaited_states)
            .unwrap_or_default();
        for (object, state) in states {
            if course.state_is_never_set(slide, object, state) {
                push_warning(
                    issues,
                    format!("{prefix}/player/{field}"),
                    format!(
                        "The lock waits for the state \u{201C}{state}\u{201D} of \u{201C}{object}\u{201D}, but no trigger on this slide sets it."
                    ),
                );
            }
        }
    }
}

/// Warn about a slide the learner cannot leave because the condition that locks its
/// Next never holds, and neither a trigger nor the menu leads on.
fn check_next_never_opens(
    course: &Course,
    slide: &Slide,
    prefix: &str,
    modified: &HashSet<&str>,
    issues: &mut Vec<Issue>,
) {
    let stays_locked = slide
        .player
        .as_ref()
        .and_then(|player| player.next_when.as_ref())
        .is_some_and(|condition| never_holds(course, slide, condition, modified, 0));
    if !stays_locked
        || crate::validate::slide_has_forward_trigger(course, slide)
        || crate::validate::player_buttons::menu_leads_on(course, slide)
    {
        return;
    }
    let name = if slide.title.is_empty() {
        slide.id.as_str()
    } else {
        slide.title.as_str()
    };
    push_warning(
        issues,
        format!("{prefix}/player/next_when"),
        format!(
            "Slide \u{201C}{name}\u{201D} keeps Next locked: nothing in the course makes its condition true, and nothing else on the slide leads on."
        ),
    );
}

/// Whether `condition` is certain to stay false: it compares variables that nothing
/// changes, or waits for an object state that nothing sets. Anything the course can
/// change may hold.
fn never_holds(
    course: &Course,
    slide: &Slide,
    condition: &Condition,
    modified: &HashSet<&str>,
    depth: usize,
) -> bool {
    if depth > MAX_CONDITION_DEPTH {
        return false;
    }
    let inner = |c: &Condition| never_holds(course, slide, c, modified, depth.saturating_add(1));
    match condition {
        Condition::All(list) => list.iter().any(inner),
        Condition::Any(list) => list.iter().all(inner),
        Condition::ObjectState {
            object,
            state,
            is: true,
        } => course.state_is_never_set(slide, object, state),
        Condition::Compare {
            variable,
            op,
            value: ValueSource::Constant(value),
        } if builtin_variable_kind(variable).is_none() && !modified.contains(variable.as_str()) => {
            let Some(start) = course
                .variable(variable)
                .filter(|def| def.random_start.is_none())
                .map(|def| &def.value)
            else {
                return false;
            };
            match op {
                crate::CmpOp::Eq => start != value,
                crate::CmpOp::Ne => start == value,
                _ => false,
            }
        }
        _ => false,
    }
}

fn collect_slide_var_writers<'a>(
    slide: &'a Slide,
    modified: &mut HashSet<&'a str>,
    has_js: &mut bool,
) {
    for trigger in slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
    {
        if trigger.disabled {
            continue;
        }
        match &trigger.action {
            Action::SetVariable { variable, .. } => {
                modified.insert(variable.as_str());
            }
            Action::RunJavaScript { .. } => {
                *has_js = true;
            }
            _ => {}
        }
    }
    for obj in slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
    {
        if matches!(
            obj.kind,
            ObjectKind::TextEntry { .. }
                | ObjectKind::Slider { .. }
                | ObjectKind::Dial { .. }
                | ObjectKind::Checkbox { .. }
                | ObjectKind::RadioGroup { .. }
        ) && let Some((var_name, _)) = obj.kind.input_variable()
        {
            modified.insert(var_name);
        }
    }
}

fn check_slide_unchanged_var_reads(
    slide: &Slide,
    prefix: &str,
    user_vars: &HashSet<&str>,
    modified: &HashSet<&str>,
    has_js: bool,
    issues: &mut Vec<Issue>,
) {
    if let Some(player) = &slide.player
        && let Some(NextRequirement::Variable { name }) = &player.next_requires
        && user_vars.contains(name.as_str())
        && !modified.contains(name.as_str())
    {
        push_warning(
            issues,
            format!("{prefix}/player/next_requires"),
            unchanged_var_message(name, has_js),
        );
    }

    for (field, cond) in slide.player.iter().flat_map(|player| {
        [
            ("next_when", &player.next_when),
            ("previous_when", &player.previous_when),
        ]
    }) {
        if let Some(cond) = cond {
            check_condition_unchanged_vars(
                cond,
                &format!("{prefix}/player/{field}"),
                user_vars,
                modified,
                has_js,
                issues,
            );
        }
    }
    for (ti, trigger) in slide.triggers.iter().enumerate() {
        if !trigger.disabled
            && let Some(cond) = &trigger.condition
        {
            check_condition_unchanged_vars(
                cond,
                &format!("{prefix}/triggers/{ti}"),
                user_vars,
                modified,
                has_js,
                issues,
            );
        }
    }
    for (ly, layer) in slide.layers.iter().enumerate() {
        for (ti, trigger) in layer.triggers.iter().enumerate() {
            if !trigger.disabled
                && let Some(cond) = &trigger.condition
            {
                check_condition_unchanged_vars(
                    cond,
                    &format!("{prefix}/layers/{ly}/triggers/{ti}"),
                    user_vars,
                    modified,
                    has_js,
                    issues,
                );
            }
        }
    }
    if let Some(cond) = slide
        .question
        .as_ref()
        .and_then(|q| q.correct_when.as_ref())
    {
        check_condition_unchanged_vars(
            cond,
            &format!("{prefix}/question/correct_when"),
            user_vars,
            modified,
            has_js,
            issues,
        );
    }
}

fn check_condition_unchanged_vars(
    cond: &Condition,
    path: &str,
    user_vars: &HashSet<&str>,
    modified: &HashSet<&str>,
    has_js: bool,
    issues: &mut Vec<Issue>,
) {
    let mut seen: HashSet<&str> = HashSet::new();
    collect_condition_vars(cond, 0, &mut |name| {
        if user_vars.contains(name) && !modified.contains(name) && seen.insert(name) {
            push_warning(issues, path.to_owned(), unchanged_var_message(name, has_js));
        }
    });
}

fn collect_condition_vars<'a>(cond: &'a Condition, depth: usize, visit: &mut impl FnMut(&'a str)) {
    if depth > MAX_CONDITION_DEPTH {
        return;
    }
    match cond {
        Condition::All(items) | Condition::Any(items) => {
            for item in items {
                collect_condition_vars(item, depth.saturating_add(1), visit);
            }
        }
        Condition::Not(inner) => collect_condition_vars(inner, depth.saturating_add(1), visit),
        Condition::Compare {
            variable, value, ..
        } => {
            visit(variable.as_str());
            if let Some(rhs) = value.as_variable() {
                visit(rhs);
            }
        }
        Condition::ObjectState { .. } | Condition::ObjectVisited { .. } => {}
    }
}

fn unchanged_var_message(name: &str, has_js: bool) -> String {
    if has_js {
        format!(
            "Variable \"{name}\" is checked here; no trigger or input changes it (JavaScript may change it)."
        )
    } else {
        format!("Variable \"{name}\" is checked here but nothing in the course changes it.")
    }
}

/// Mirrors `coursecraft_logic::Player::key_is_for_control` rules.
fn key_is_for_control(slide: &Slide, id: &str, key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    let arrow = matches!(
        lower.as_str(),
        "arrow_up" | "arrow_down" | "arrow_left" | "arrow_right"
    );
    let activate = matches!(lower.as_str(), "enter" | "space");
    if slide.interactive_group(id).is_some() {
        return activate;
    }
    let Some((object, _)) = slide.object(id) else {
        return false;
    };
    match &object.kind {
        ObjectKind::TextEntry { .. } => true,
        ObjectKind::Slider { .. } | ObjectKind::Dial { .. } | ObjectKind::RadioGroup { .. } => {
            arrow
        }
        ObjectKind::Checkbox { .. }
        | ObjectKind::Marker { .. }
        | ObjectKind::Button { .. }
        | ObjectKind::Hotspot { .. } => activate,
        ObjectKind::ScrollPanel { .. } => arrow || lower == "space",
        ObjectKind::Text { .. } if object.scrolls_text() => {
            matches!(lower.as_str(), "arrow_up" | "arrow_down")
        }
        _ => object.drag.is_some() && activate,
    }
}

fn display_layer_name(layer: &Layer) -> &str {
    if layer.name.is_empty() {
        &layer.id
    } else {
        &layer.name
    }
}

enum PathTarget<'a> {
    Trigger {
        slide: &'a Slide,
        play_pos: Option<(usize, usize)>,
        layer: Option<&'a Layer>,
        triggers: &'a [Trigger],
        index: usize,
    },
    Layer {
        slide: &'a Slide,
        layer: &'a Layer,
    },
}

fn parse_path_target<'a>(course: &'a Course, path: &str) -> Option<PathTarget<'a>> {
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let (slide, play_pos, rest) = match parts.as_slice() {
        ["scenes", si_s, "slides", li_s, rest @ ..] => {
            let si: usize = si_s.parse().ok()?;
            let li: usize = li_s.parse().ok()?;
            let slide = course.scenes.get(si)?.slides.get(li)?;
            let mut offset = 0usize;
            for sc in course.scenes.iter().take(si) {
                offset = offset.saturating_add(sc.slides.len());
            }
            let total = course.slides().count();
            (slide, Some((offset.saturating_add(li), total)), rest)
        }
        ["banks", bi_s, "slides", si_s, rest @ ..] => {
            let bi: usize = bi_s.parse().ok()?;
            let si: usize = si_s.parse().ok()?;
            let slide = course.banks.get(bi)?.slides.get(si)?;
            (slide, None, rest)
        }
        _ => return None,
    };

    match rest {
        ["triggers", ti_s] => {
            let index: usize = ti_s.parse().ok()?;
            Some(PathTarget::Trigger {
                slide,
                play_pos,
                layer: None,
                triggers: &slide.triggers,
                index,
            })
        }
        ["layers", ly_s] => {
            let ly: usize = ly_s.parse().ok()?;
            let layer = slide.layers.get(ly)?;
            Some(PathTarget::Layer { slide, layer })
        }
        ["layers", ly_s, "triggers", ti_s] => {
            let ly: usize = ly_s.parse().ok()?;
            let index: usize = ti_s.parse().ok()?;
            let layer = slide.layers.get(ly)?;
            Some(PathTarget::Trigger {
                slide,
                play_pos,
                layer: Some(layer),
                triggers: &layer.triggers,
                index,
            })
        }
        _ => None,
    }
}

fn ordered_pair<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str) {
    if a <= b { (a, b) } else { (b, a) }
}

#[derive(Clone, Copy)]
struct EventKey<'a>(&'a Event);

impl PartialEq for EventKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self.0, other.0) {
            (
                Event::KeyPressed {
                    key: k1,
                    object: o1,
                },
                Event::KeyPressed {
                    key: k2,
                    object: o2,
                },
            ) => k1.eq_ignore_ascii_case(k2) && o1 == o2,
            (Event::HoverStart { object: o1, .. }, Event::HoverStart { object: o2, .. }) => {
                o1 == o2
            }
            (
                Event::ObjectsIntersect { a: a1, b: b1 },
                Event::ObjectsIntersect { a: a2, b: b2 },
            )
            | (
                Event::ObjectsStopIntersecting { a: a1, b: b1 },
                Event::ObjectsStopIntersecting { a: a2, b: b2 },
            ) => ordered_pair(a1, b1) == ordered_pair(a2, b2),
            _ => self.0 == other.0,
        }
    }
}

impl Eq for EventKey<'_> {}

impl Hash for EventKey<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self.0).hash(state);
        match self.0 {
            Event::TimelineStarts { layer } | Event::TimelineEnds { layer } => layer.hash(state),
            Event::TimelineReaches { ms, layer, cue } => {
                ms.hash(state);
                layer.hash(state);
                cue.hash(state);
            }
            Event::Click { object }
            | Event::DoubleClick { object }
            | Event::ClickOutside { object }
            | Event::HoverStart { object, .. }
            | Event::HoverEnd { object }
            | Event::MediaEnds { object }
            | Event::MarkerOpened { object }
            | Event::FocusGained { object }
            | Event::FocusLost { object }
            | Event::MediaStarts { object }
            | Event::MediaPauses { object }
            | Event::RightClick { object }
            | Event::SliderReleased { object }
            | Event::MarkerClosed { object } => object.hash(state),
            Event::MediaReaches { object, ms } => {
                object.hash(state);
                ms.hash(state);
            }
            Event::LayerShown { layer } | Event::LayerHidden { layer } => layer.hash(state),
            Event::VariableChanges { variable } => variable.hash(state),
            Event::StateChanges { object, to } => {
                object.hash(state);
                to.hash(state);
            }
            Event::CueReached { object, cue } => {
                object.hash(state);
                cue.hash(state);
            }
            Event::KeyPressed { key, object } => {
                for b in key.bytes() {
                    b.to_ascii_lowercase().hash(state);
                }
                object.hash(state);
            }
            Event::DroppedOn { object, target } => {
                object.hash(state);
                target.hash(state);
            }
            Event::ObjectsIntersect { a, b } | Event::ObjectsStopIntersecting { a, b } => {
                let (first, second) = ordered_pair(a, b);
                first.hash(state);
                second.hash(state);
            }
            Event::Submit | Event::SlideLeft => {}
            Event::PlayerButtonPressed { button, .. } => button.hash(state),
            Event::AnimationCompletes { object, path } => {
                object.hash(state);
                path.hash(state);
            }
            Event::TimerEnds { timer } => timer.hash(state),
            Event::ChoiceSelected { choice } => choice.hash(state),
        }
    }
}
