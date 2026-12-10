//! Interactive slide masters (M76): resolve master triggers and playing objects into
//! the slides that use them, so the runtime sees one flat slide. Pure model transform.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use crate::{Action, Condition, Course, Event, Object, ObjectKind, Slide, Trigger, ValueSource};

/// Whether an object's own definition makes it play (before group closure and
/// trigger references). A placeholder never plays: it is an authoring hint,
/// filled on each slide by that slide's own object.
fn plays_by_itself(o: &Object) -> bool {
    if o.is_placeholder() {
        return false;
    }
    !o.states.is_empty()
        || !o.motion_paths.is_empty()
        || (o.initial_state != "normal" && o.initial_state != "hidden")
        || matches!(
            o.kind,
            ObjectKind::Audio { .. }
                | ObjectKind::Video { .. }
                | ObjectKind::Lottie { .. }
                | ObjectKind::Button { .. }
                | ObjectKind::Marker { .. }
        )
        || o.kind.input_kind().is_some()
        || o.drag.is_some()
}

/// The timer a `Timer.<id>.Remaining` variable name reads, if it is one.
fn timer_of(name: &str) -> Option<&str> {
    crate::timer_id_for_remaining_variable(name)
}

fn collect_value<'a>(v: &'a ValueSource, out: &mut BTreeSet<&'a str>) {
    if let ValueSource::Variable { variable } = v {
        out.extend(timer_of(variable));
    }
}

fn collect_condition<'a>(c: &'a Condition, out: &mut BTreeSet<&'a str>) {
    match c {
        Condition::All(v) | Condition::Any(v) => v.iter().for_each(|c| collect_condition(c, out)),
        Condition::Not(c) => collect_condition(c, out),
        Condition::Compare {
            variable, value, ..
        } => {
            out.extend(timer_of(variable));
            collect_value(value, out);
        }
        Condition::ObjectState { object, .. } => {
            out.insert(object);
        }
    }
}

/// Object (or group) ids a trigger names, as event object, action target or condition.
fn collect_trigger_refs<'a>(t: &'a Trigger, out: &mut BTreeSet<&'a str>) {
    match &t.when {
        Event::Click { object }
        | Event::HoverStart { object }
        | Event::HoverEnd { object }
        | Event::StateChanges { object, .. }
        | Event::MediaEnds { object }
        | Event::CueReached { object, .. }
        | Event::AnimationCompletes { object, .. }
        | Event::MarkerOpened { object }
        | Event::MarkerClosed { object }
        | Event::TimerEnds { timer: object } => {
            out.insert(object);
        }
        Event::KeyPressed { object, .. } => {
            out.extend(object.as_deref());
        }
        Event::DroppedOn { object, target } => {
            out.insert(object);
            out.insert(target);
        }
        Event::ObjectsIntersect { a, b } | Event::ObjectsStopIntersecting { a, b } => {
            out.insert(a);
            out.insert(b);
        }
        Event::VariableChanges { variable } => {
            out.extend(timer_of(variable));
        }
        _ => {}
    }
    match &t.action {
        Action::ChangeState { object, .. }
        | Action::PlayMedia { object }
        | Action::PauseMedia { object }
        | Action::ToggleMedia { object }
        | Action::StopMedia { object }
        | Action::MoveOnPath { object, .. }
        | Action::Emphasize { object, .. }
        | Action::StartTimer { timer: object }
        | Action::PauseTimer { timer: object }
        | Action::ResetTimer { timer: object } => {
            out.insert(object);
        }
        Action::SetVariable {
            variable, value, ..
        } => {
            out.extend(timer_of(variable));
            if let Some(v) = value {
                collect_value(v, out);
            }
        }
        _ => {}
    }
    if let Some(c) = &t.condition {
        collect_condition(c, out);
    }
}

/// Rename `id` when `map` has it.
fn rename(id: &mut String, map: &BTreeMap<String, String>) {
    if let Some(new) = map.get(id.as_str()) {
        id.clone_from(new);
    }
}

/// Rename the timer a `Timer.<id>.Remaining` variable name reads, when `map` has it.
fn rename_variable(name: &mut String, map: &BTreeMap<String, String>) {
    if let Some(new) = timer_of(name).and_then(|t| map.get(t)) {
        *name = crate::timer_remaining_variable(new);
    }
}

fn rename_value(v: &mut ValueSource, map: &BTreeMap<String, String>) {
    if let ValueSource::Variable { variable } = v {
        rename_variable(variable, map);
    }
}

fn rename_condition(c: &mut Condition, map: &BTreeMap<String, String>) {
    match c {
        Condition::All(v) | Condition::Any(v) => {
            v.iter_mut().for_each(|c| rename_condition(c, map))
        }
        Condition::Not(c) => rename_condition(c, map),
        Condition::Compare {
            variable, value, ..
        } => {
            rename_variable(variable, map);
            rename_value(value, map);
        }
        Condition::ObjectState { object, .. } => rename(object, map),
    }
}

/// Rewrite every object or group id (and timer variable) a trigger names through `map`:
/// the same references [`collect_trigger_refs`] reads.
fn rename_trigger_refs(t: &mut Trigger, map: &BTreeMap<String, String>) {
    match &mut t.when {
        Event::Click { object }
        | Event::HoverStart { object }
        | Event::HoverEnd { object }
        | Event::StateChanges { object, .. }
        | Event::MediaEnds { object }
        | Event::CueReached { object, .. }
        | Event::AnimationCompletes { object, .. }
        | Event::MarkerOpened { object }
        | Event::MarkerClosed { object }
        | Event::TimerEnds { timer: object } => rename(object, map),
        Event::KeyPressed {
            object: Some(o), ..
        } => rename(o, map),
        Event::DroppedOn { object, target } => {
            rename(object, map);
            rename(target, map);
        }
        Event::ObjectsIntersect { a, b } | Event::ObjectsStopIntersecting { a, b } => {
            rename(a, map);
            rename(b, map);
        }
        Event::VariableChanges { variable } => rename_variable(variable, map),
        _ => {}
    }
    match &mut t.action {
        Action::ChangeState { object, .. }
        | Action::PlayMedia { object }
        | Action::PauseMedia { object }
        | Action::ToggleMedia { object }
        | Action::StopMedia { object }
        | Action::MoveOnPath { object, .. }
        | Action::Emphasize { object, .. }
        | Action::StartTimer { timer: object }
        | Action::PauseTimer { timer: object }
        | Action::ResetTimer { timer: object } => rename(object, map),
        Action::SetVariable {
            variable, value, ..
        } => {
            rename_variable(variable, map);
            if let Some(v) = value {
                rename_value(v, map);
            }
        }
        _ => {}
    }
    if let Some(c) = &mut t.condition {
        rename_condition(c, map);
    }
}

/// Rewrite the ids a copied master object carries, and those it names (group, panel,
/// drag targets, connector glue), through `map`.
fn rename_object(o: &mut Object, map: &BTreeMap<String, String>) {
    rename(&mut o.id, map);
    if let Some(g) = &mut o.group {
        rename(g, map);
    }
    if let Some(p) = &mut o.panel {
        rename(p, map);
    }
    if let Some(d) = &mut o.drag {
        d.targets.iter_mut().for_each(|t| rename(t, map));
    }
    if let ObjectKind::Path { path } = &mut o.kind {
        for glue in [&mut path.start_glue, &mut path.end_glue]
            .into_iter()
            .flatten()
        {
            rename(&mut glue.object, map);
        }
    }
}

/// `{id}_m`, `{id}_m2`, `{id}_m3`… : the first not in `taken`, cut to the 128-character
/// id limit.
fn fresh_master_id(id: &str, taken: &BTreeSet<String>) -> String {
    (1u64..)
        .map(|n| {
            let suffix = if n == 1 {
                "_m".to_owned()
            } else {
                format!("_m{n}")
            };
            let keep = 128usize.saturating_sub(suffix.len());
            let base: String = id.chars().take(keep).collect();
            base + &suffix
        })
        .find(|c| !taken.contains(c))
        .unwrap_or_else(|| format!("{id}_m"))
}

/// Copy master `m`'s playing objects and kept triggers into `slide`. `hidden`: the master's
/// graphics are hidden on this slide (it contributes no objects, and only the triggers that
/// name none of them).
fn apply_master(slide: &mut Slide, m: &Slide, hidden: bool) {
        let moving_all = m.master_playing_objects();
        if m.triggers.is_empty() && moving_all.is_empty() {
            return;
        }
        // A slide that hides its master's graphics gets none of the master's
        // objects, and only the master triggers that name none of them
        // (`master_triggers_kept_on_slide`).
        let moving: BTreeSet<&str> = if hidden {
            BTreeSet::new()
        } else {
            moving_all
        };
        // Ids the copies carry: the moving objects and the groups they belong to.
        let moved_groups: BTreeSet<&str> = m
            .objects
            .iter()
            .filter(|o| moving.contains(o.id.as_str()))
            .filter_map(|o| o.group.as_deref())
            .collect();
        // A copied id the slide already uses is renamed for this slide only.
        let mut taken: BTreeSet<String> = slide
            .local_ids()
            .chain(slide.objects.iter().filter_map(|o| o.group.as_deref()))
            .chain(
                slide
                    .layers
                    .iter()
                    .flat_map(|l| l.objects.iter().filter_map(|o| o.group.as_deref())),
            )
            .chain(moving.iter().copied())
            .chain(moved_groups.iter().copied())
            .map(str::to_owned)
            .collect();
        let slide_ids: BTreeSet<String> = slide
            .local_ids()
            .chain(slide.objects.iter().filter_map(|o| o.group.as_deref()))
            .chain(
                slide
                    .layers
                    .iter()
                    .flat_map(|l| l.objects.iter().filter_map(|o| o.group.as_deref())),
            )
            .map(str::to_owned)
            .collect();
        let mut map = BTreeMap::new();
        for id in m
            .objects
            .iter()
            .map(|o| o.id.as_str())
            .filter(|id| moving.contains(id))
            .chain(moved_groups.iter().copied())
        {
            if slide_ids.contains(id) && !map.contains_key(id) {
                let new = fresh_master_id(id, &taken);
                taken.insert(new.clone());
                map.insert(id.to_owned(), new);
            }
        }
        let triggers = m
            .master_triggers_kept(&slide.id, hidden)
            .into_iter()
            .filter_map(|i| m.triggers.get(i))
            .filter(|t| !m.master_trigger_names_placeholder(t))
            .cloned()
            .map(|mut t| {
                rename_trigger_refs(&mut t, &map);
                t
            });
        slide.triggers.splice(0..0, triggers);
        let at = usize::from(
            slide
                .objects
                .first()
                .is_some_and(|o| o.id.starts_with("background")),
        )
        .min(slide.objects.len());
        let objects = m
            .objects
            .iter()
            .filter(|o| moving.contains(o.id.as_str()))
            .cloned()
            .map(|mut o| {
                rename_object(&mut o, &map);
                o
            });
        slide.objects.splice(at..at, objects);
        let groups = m
            .groups
            .iter()
            .filter(|g| moved_groups.contains(g.id.as_str()))
            .cloned()
            .map(|mut g| {
                rename(&mut g.id, &map);
                g
            });
        slide.groups.extend(groups);
}

impl Slide {
    /// On a master: indices of its triggers that [`Course::for_play`] puts on the slide
    /// `slide_id`, in order. All of them, except a `lightbox_slide` of that slide itself
    /// (opening a lightbox of the slide you are on does nothing).
    #[must_use]
    pub fn master_triggers_kept_on(&self, slide_id: &str) -> Vec<usize> {
        self.triggers
            .iter()
            .enumerate()
            .filter(
                |(_, t)| !matches!(&t.action, Action::LightboxSlide { slide } if slide == slide_id),
            )
            .map(|(i, _)| i)
            .collect()
    }

    /// On a master: whether `trigger` names this master's objects or groups, as
    /// its event object, action target, condition object, or a
    /// `Timer.<id>.Remaining` timer.
    #[must_use]
    pub fn master_trigger_involves_objects(&self, trigger: &Trigger) -> bool {
        let mut refs = BTreeSet::new();
        collect_trigger_refs(trigger, &mut refs);
        if refs.is_empty() {
            return false;
        }
        let mut ids: BTreeSet<&str> = self.objects.iter().map(|o| o.id.as_str()).collect();
        ids.extend(self.groups.iter().map(|g| g.id.as_str()));
        for object in &self.objects {
            if let Some(group) = object.group.as_deref() {
                ids.insert(group);
            }
            if let Some(panel) = object.panel.as_deref() {
                ids.insert(panel);
            }
        }
        refs.iter().any(|r| ids.contains(*r))
    }

    /// On a master: indices of its triggers that [`Course::for_play`] puts on
    /// `slide`, in order. All of them, except a `lightbox_slide` of that slide
    /// itself, and — when the slide hides the master's graphics
    /// (`slide.hide_master_graphics`) — every trigger that names this master's
    /// objects or groups. Slide-level triggers that name no master object
    /// (a `timeline_starts` that sets a variable, jumps, and the like) still
    /// play on a hiding slide.
    #[must_use]
    pub fn master_triggers_kept_on_slide(&self, slide: &Slide) -> Vec<usize> {
        self.master_triggers_kept(&slide.id, slide.hide_master_graphics)
    }

    /// [`Slide::master_triggers_kept_on_slide`] for the slide `slide_id`, with `hidden`
    /// standing for whether this master's graphics are hidden there (the slide's own flag,
    /// or, for a parent master, its layout's).
    #[must_use]
    pub fn master_triggers_kept(&self, slide_id: &str, hidden: bool) -> Vec<usize> {
        self.triggers
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                if matches!(&t.action, Action::LightboxSlide { slide: target } if target == slide_id) {
                    return false;
                }
                if hidden && self.master_trigger_involves_objects(t) {
                    return false;
                }
                true
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// On a master: ids of the base-layer objects that move into each slide using it
    /// (see `docs/spec/triggers.md`, interactive masters). Empty on a slide with none.
    #[must_use]
    pub fn master_playing_objects(&self) -> BTreeSet<&str> {
        let mut named = BTreeSet::new();
        for t in &self.triggers {
            collect_trigger_refs(t, &mut named);
        }
        let mut moving: BTreeSet<&str> = self
            .objects
            .iter()
            .filter(|o| {
                !o.is_placeholder() && (plays_by_itself(o) || named.contains(o.id.as_str()))
            })
            .map(|o| o.id.as_str())
            .collect();
        // Closure, to a fixed point: an interactive or named group, or one with a moving
        // member, moves whole; a scrolling panel moves with its members and they with it;
        // a moving draggable takes its drop targets.
        loop {
            let before = moving.len();
            for g in &self.groups {
                let member = |o: &&Object| o.group.as_deref() == Some(g.id.as_str());
                let any_moving = self
                    .objects
                    .iter()
                    .filter(member)
                    .any(|o| moving.contains(o.id.as_str()));
                if any_moving || g.interactive || named.contains(g.id.as_str()) {
                    moving.extend(self.objects.iter().filter(member).map(|o| o.id.as_str()));
                }
            }
            // A group with no record moves whole when one member moves.
            for o in &self.objects {
                if let Some(g) = o.group.as_deref()
                    && !moving.contains(o.id.as_str())
                    && self
                        .objects
                        .iter()
                        .any(|x| x.group.as_deref() == Some(g) && moving.contains(x.id.as_str()))
                {
                    moving.insert(o.id.as_str());
                }
            }
            for o in &self.objects {
                let in_moving_panel = o.panel.as_deref().is_some_and(|p| moving.contains(p));
                if in_moving_panel {
                    moving.insert(o.id.as_str());
                }
                if moving.contains(o.id.as_str()) {
                    if let Some(p) = o.panel.as_deref()
                        && self.objects.iter().any(|x| x.id == p)
                    {
                        moving.insert(p);
                    }
                    if let Some(d) = &o.drag {
                        moving.extend(
                            d.targets
                                .iter()
                                .filter(|t| self.objects.iter().any(|x| x.id == **t))
                                .map(String::as_str),
                        );
                    }
                }
            }
            if moving.len() == before {
                break;
            }
        }
        // Placeholders never move onto a slide, even when a group, panel or drag
        // target pulled one in above.
        moving.retain(|id| {
            self.objects
                .iter()
                .find(|o| o.id == *id)
                .is_some_and(|o| !o.is_placeholder())
        });
        moving
    }

    /// On a master: whether `trigger` names one of its placeholder objects (or a
    /// group holding one), as its event object, action target, condition object,
    /// or a `Timer.<id>.Remaining` timer. Placeholders never play, so neither do
    /// such triggers.
    #[must_use]
    pub fn master_trigger_names_placeholder(&self, trigger: &Trigger) -> bool {
        let mut refs = BTreeSet::new();
        collect_trigger_refs(trigger, &mut refs);
        if refs.is_empty() {
            return false;
        }
        let mut ids: BTreeSet<&str> = self
            .objects
            .iter()
            .filter(|o| o.is_placeholder())
            .map(|o| o.id.as_str())
            .collect();
        for object in &self.objects {
            if object.is_placeholder()
                && let Some(group) = object.group.as_deref()
            {
                ids.insert(group);
            }
        }
        refs.iter().any(|r| ids.contains(*r))
    }
}

impl Course {
    /// Whether any master has triggers or playing objects, so [`Course::for_play`] must resolve.
    #[must_use]
    pub fn masters_need_play(&self) -> bool {
        self.masters
            .iter()
            .any(|m| !m.triggers.is_empty() || !m.master_playing_objects().is_empty())
    }

    /// The course as the runtime plays it: master triggers and playing objects copied into
    /// each slide (scenes and bank slides) that names the master. Borrowed when no master
    /// needs it, so such courses play byte-identically.
    #[must_use]
    pub fn for_play(&self) -> Cow<'_, Course> {
        if !self.masters_need_play() {
            return Cow::Borrowed(self);
        }
        let mut out = self.clone();
        let resolve = |slide: &mut Slide| {
            // Layout first, then its parent: the parent's objects land under the layout's
            // and its triggers come first. A copied id the slide (or the layout) already
            // uses is renamed for the later copy.
            let layers = self.master_layers(slide);
            for (m, hidden) in layers.into_iter().rev() {
                apply_master(slide, m, hidden);
            }
        };
        for slide in out
            .scenes
            .iter_mut()
            .flat_map(|s| s.slides.iter_mut())
            .chain(out.banks.iter_mut().flat_map(|b| b.slides.iter_mut()))
        {
            resolve(slide);
        }
        for (m, orig) in out.masters.iter_mut().zip(&self.masters) {
            let moving: BTreeSet<&str> = orig.master_playing_objects();
            m.triggers.clear();
            m.objects.retain(|o| !moving.contains(o.id.as_str()));
            m.groups.retain(|g| {
                !orig.objects.iter().any(|o| {
                    o.group.as_deref() == Some(g.id.as_str()) && moving.contains(o.id.as_str())
                })
            });
        }
        Cow::Owned(out)
    }
}
