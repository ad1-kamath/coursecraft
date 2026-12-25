//! Human-readable labels for the JSON pointer paths in validation issues
//! (`/scenes/0/slides/2/objects/1`), shared by the editor and the course report.

use crate::{Course, Object, Slide};

/// What to call an object of a slide or master.
type ObjectNamer<'a> = &'a dyn Fn(&Slide, &Object) -> String;

/// Format a validation issue JSON pointer into a human-readable location label.
#[must_use]
pub fn format_issue_path(course: &Course, path: &str) -> String {
    format_issue_path_with(course, path, &|_, object| object_label(object))
}

/// [`format_issue_path`] with the caller's own names for objects.
#[must_use]
pub fn format_issue_path_with(course: &Course, path: &str, name: ObjectNamer) -> String {
    if !path.starts_with('/') {
        return path.to_owned();
    }
    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if segments.is_empty() || (segments.len() == 1 && segments[0].is_empty()) {
        return "Course".to_owned();
    }

    let mut parts: Vec<String> = Vec::new();
    match segments.first().copied() {
        Some("scenes") => {
            if let Some(si) = segments.get(1).and_then(|s| s.parse::<usize>().ok())
                && let Some(scene) = course.scenes.get(si)
            {
                if segments.get(2) == Some(&"slides")
                    && let Some(li) = segments.get(3).and_then(|s| s.parse::<usize>().ok())
                    && let Some(slide) = scene.slides.get(li)
                {
                    let slide_num = course
                        .scenes
                        .get(..si)
                        .into_iter()
                        .flatten()
                        .map(|s| s.slides.len())
                        .fold(0usize, usize::saturating_add)
                        .saturating_add(li)
                        .saturating_add(1);
                    let slide_label = if slide.title.trim().is_empty() {
                        format!("Slide {slide_num}")
                    } else {
                        format!("Slide {slide_num} ({})", slide.title.trim())
                    };
                    parts.push(slide_label);
                    push_slide_subpath(slide, &segments[4..], &mut parts, name);
                } else if scene.title.trim().is_empty() {
                    parts.push(format!("Scene {}", si.saturating_add(1)));
                } else {
                    parts.push(format!(
                        "Scene {} ({})",
                        si.saturating_add(1),
                        scene.title.trim()
                    ));
                }
            }
        }
        Some("banks") => {
            if let Some(bi) = segments.get(1).and_then(|s| s.parse::<usize>().ok())
                && let Some(bank) = course.banks.get(bi)
            {
                let bank_label = if bank.title.trim().is_empty() {
                    format!("Question bank {}", bi.saturating_add(1))
                } else {
                    bank.title.trim().to_owned()
                };
                parts.push(bank_label);
                if segments.get(2) == Some(&"slides")
                    && let Some(si) = segments.get(3).and_then(|s| s.parse::<usize>().ok())
                    && let Some(slide) = bank.slides.get(si)
                {
                    let slide_label = if slide.title.trim().is_empty() {
                        format!("Question {}", si.saturating_add(1))
                    } else {
                        slide.title.trim().to_owned()
                    };
                    parts.push(slide_label);
                    push_slide_subpath(slide, &segments[4..], &mut parts, name);
                }
            }
        }
        Some("masters") => {
            if let Some(mi) = segments.get(1).and_then(|s| s.parse::<usize>().ok())
                && let Some(master) = course.masters.get(mi)
            {
                let master_label = if master.title.trim().is_empty() {
                    format!("Master {}", mi.saturating_add(1))
                } else {
                    format!("Master ({})", master.title.trim())
                };
                parts.push(master_label);
                if segments.get(2) == Some(&"objects")
                    && let Some(oi) = segments.get(3).and_then(|s| s.parse::<usize>().ok())
                    && let Some(obj) = master.objects.get(oi)
                {
                    parts.push(name(master, obj));
                }
            }
        }
        Some("start_slide") => parts.push("Start slide".to_owned()),
        Some("quiz") => parts.push("Quiz settings".to_owned()),
        Some("tracking") => parts.push("Tracking".to_owned()),
        Some("variables") => {
            parts.push("Variables".to_owned());
            if let Some(vi) = segments.get(1).and_then(|s| s.parse::<usize>().ok())
                && let Some(var) = course.variables.get(vi)
            {
                parts.push(var.name.clone());
            }
        }
        _ => {}
    }

    if parts.is_empty() {
        for seg in &segments {
            if seg.parse::<usize>().is_err() && !seg.is_empty() {
                parts.push(humanize_segment(seg));
            }
        }
    }
    if parts.is_empty() {
        "Course".to_owned()
    } else {
        parts.join(" › ")
    }
}

fn object_label(obj: &Object) -> String {
    if obj.name.trim().is_empty() {
        obj.id.clone()
    } else {
        obj.name.trim().to_owned()
    }
}

fn push_slide_subpath(slide: &Slide, rest: &[&str], parts: &mut Vec<String>, name: ObjectNamer) {
    match rest.first().copied() {
        Some("layers") => {
            if let Some(lyi) = rest.get(1).and_then(|s| s.parse::<usize>().ok())
                && let Some(layer) = slide.layers.get(lyi)
            {
                let layer_label = if layer.name.trim().is_empty() {
                    format!("Layer {}", lyi.saturating_add(1))
                } else {
                    layer.name.trim().to_owned()
                };
                parts.push(layer_label);
                match rest.get(2).copied() {
                    Some("objects") => {
                        if let Some(oi) = rest.get(3).and_then(|s| s.parse::<usize>().ok())
                            && let Some(obj) = layer.objects.get(oi)
                        {
                            parts.push(name(slide, obj));
                            push_object_subpath(obj, &rest[4..], parts);
                        }
                    }
                    Some("triggers") => push_trigger_subpath(&rest[3..], parts),
                    _ => {}
                }
            }
        }
        Some("objects") => {
            if let Some(oi) = rest.get(1).and_then(|s| s.parse::<usize>().ok())
                && let Some(obj) = slide.objects.get(oi)
            {
                parts.push(name(slide, obj));
                push_object_subpath(obj, &rest[2..], parts);
            }
        }
        Some("triggers") => push_trigger_subpath(&rest[1..], parts),
        Some("question") => parts.push("Question".to_owned()),
        Some("revisit") => parts.push("Revisit".to_owned()),
        Some("draw") => parts.push("Question bank draw".to_owned()),
        Some("cue_points") => {
            if let Some(ci) = rest.get(1).and_then(|s| s.parse::<usize>().ok()) {
                let label = slide
                    .cue_points
                    .get(ci)
                    .map(|c| c.name.trim())
                    .filter(|cue| !cue.is_empty())
                    .map_or_else(|| format!("Cue {}", ci.saturating_add(1)), str::to_owned);
                parts.push(label);
            } else {
                parts.push("Cue points".to_owned());
            }
        }
        Some(other) if !other.is_empty() => parts.push(humanize_segment(other)),
        _ => {}
    }
}

fn push_object_subpath(obj: &Object, rest: &[&str], parts: &mut Vec<String>) {
    if rest.first() == Some(&"states")
        && let Some(sti) = rest.get(1).and_then(|s| s.parse::<usize>().ok())
        && let Some(state) = obj.states.get(sti)
    {
        parts.push(format!("State {}", state.name));
    }
}

fn push_trigger_subpath(rest: &[&str], parts: &mut Vec<String>) {
    if let Some(ti) = rest.first().and_then(|s| s.parse::<usize>().ok()) {
        parts.push(format!("Trigger {}", ti.saturating_add(1)));
    } else {
        parts.push("Triggers".to_owned());
    }
}

fn humanize_segment(seg: &str) -> String {
    let replaced = seg.replace('_', " ");
    let mut chars = replaced.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

/// The play slide a validation path points into, with its 1-based number in
/// course order. `None` for question bank, master and course-level paths.
#[must_use]
pub fn issue_slide<'a>(course: &'a Course, path: &str) -> Option<(usize, &'a Slide)> {
    let mut segments = path.trim_start_matches('/').split('/');
    if segments.next() != Some("scenes") {
        return None;
    }
    let si = segments.next()?.parse::<usize>().ok()?;
    if segments.next() != Some("slides") {
        return None;
    }
    let li = segments.next()?.parse::<usize>().ok()?;
    let slide = course.scenes.get(si)?.slides.get(li)?;
    let number = course
        .scenes
        .get(..si)?
        .iter()
        .map(|s| s.slides.len())
        .fold(0usize, usize::saturating_add)
        .saturating_add(li)
        .saturating_add(1);
    Some((number, slide))
}
