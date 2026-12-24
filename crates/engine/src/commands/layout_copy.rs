//! A slide brought from elsewhere (pasted, or made from a saved template) brings the layout
//! it used: one the course already has with the same look, else a copy of it.

use std::collections::BTreeSet;

use coursecraft_course::{Course, ObjectKind, Slide};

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

/// `master` as another course would hold it: it belongs to no theme pack, and with
/// `unlink`, its links to named text styles other than the built-in ones are dropped (the
/// text keeps its own look). Another course's style of the same id is a different style.
fn as_held(master: &Slide, unlink: bool) -> Slide {
    let mut out = master.clone();
    out.pack.clear();
    out.uid.clear();
    for object in out
        .objects
        .iter_mut()
        .chain(out.layers.iter_mut().flat_map(|l| l.objects.iter_mut()))
    {
        if unlink
            && let ObjectKind::Text { text_style, .. } = &mut object.kind
            && text_style
                .as_deref()
                .is_some_and(|id| !coursecraft_course::is_builtin_text_style(id))
        {
            *text_style = None;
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
        let wanted = as_held(wanted, unlink);
        let parent = parent.map(|p| as_held(p, unlink));
        if let Some(found) = find_same(course, id, &wanted, parent.as_ref()) {
            return Some(found);
        }
    }
    let wanted = as_held(wanted, true);
    let parent = parent.map(|p| as_held(p, true));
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
