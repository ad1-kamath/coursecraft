//! What the editor calls an object.
//!
//! One rule for every place that names an object on screen (timeline rows, the States header,
//! trigger sentences, trigger pickers, Focus Order, the hint of an empty Name field):
//!
//! 1. the name the author gave it (the name a layout's place came with, such as "Title
//!    placeholder", is not one);
//! 2. else the text it shows: its first line, shortened;
//! 3. else its kind and a number, such as "Button 1" or "Picture 2".
//!
//! Two objects of the same layer that would read the same get " (2)", " (3)" and so on, so they
//! can be told apart in a list. The course model is not changed, and nothing here is written to
//! a file.

use coursecraft_course::{Object, ObjectKind, PlaceholderKind, Slide};
use std::cmp::Ordering;

/// The most characters of an object's own text used as its name.
const MAX_TEXT_CHARS: usize = 32;

/// The word for an object's kind, as the Insert tab calls it.
#[must_use]
pub fn kind_name(kind: &ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Text { .. } => tl!("Text box"),
        ObjectKind::Shape { .. } => tl!("Shape"),
        ObjectKind::Image { .. } => tl!("Picture"),
        ObjectKind::Audio { .. } => tl!("Audio"),
        ObjectKind::Video { .. } => tl!("Video"),
        ObjectKind::Web { .. } => tl!("Web object"),
        ObjectKind::TextEntry { .. } => tl!("Text entry"),
        ObjectKind::Slider { .. } => tl!("Slider"),
        ObjectKind::Dial { .. } => tl!("Dial"),
        ObjectKind::Checkbox { .. } => tl!("Checkbox"),
        ObjectKind::RadioGroup { .. } => tl!("Radio buttons"),
        ObjectKind::Marker { .. } => tl!("Marker"),
        ObjectKind::ScrollPanel { .. } => tl!("Scrolling panel"),
        ObjectKind::Timer { .. } => tl!("Timer"),
        ObjectKind::ProgressMeter { .. } => tl!("Progress meter"),
        ObjectKind::Lottie { .. } => tl!("Lottie animation"),
        ObjectKind::Button { .. } => tl!("Button"),
        ObjectKind::Path { .. } => tl!("Drawing"),
        ObjectKind::Icon { .. } => tl!("Icon"),
        ObjectKind::Table { .. } => tl!("Table"),
        ObjectKind::Spotlight { .. } => tl!("Spotlight"),
        ObjectKind::Hotspot { .. } => tl!("Hotspot"),
    }
}

/// The first line with something on it of the text the object shows, if any.
fn own_text(kind: &ObjectKind) -> Option<&str> {
    let text = match kind {
        ObjectKind::Text { text, .. } => text,
        ObjectKind::Button { label, .. }
        | ObjectKind::Checkbox { label, .. }
        | ObjectKind::Hotspot { label, .. } => label,
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => &shape_text.text,
        ObjectKind::Marker { title, .. } => title,
        _ => return None,
    };
    text.lines().map(str::trim).find(|line| !line.is_empty())
}

/// `line` cut to [`MAX_TEXT_CHARS`], with "…" when something was cut.
fn shorten(line: &str) -> String {
    match line.char_indices().nth(MAX_TEXT_CHARS) {
        Some((cut, _)) => format!("{}…", line.get(..cut).unwrap_or(line).trim_end()),
        None => line.to_owned(),
    }
}

/// The place a layout's object was made for, when it still has the name it came with.
fn placeholder_name(name: &str) -> Option<PlaceholderKind> {
    let label = name.strip_suffix(" placeholder")?;
    [
        PlaceholderKind::Title,
        PlaceholderKind::Text,
        PlaceholderKind::Content,
        PlaceholderKind::Picture,
        PlaceholderKind::Media,
    ]
    .into_iter()
    .find(|kind| kind.label() == label)
}

/// The author's name or the object's own text, before shortening. An object with the name of
/// its place shows its text, and while it is empty what the place is for ("Title").
fn explicit_name(object: &Object) -> Option<(&str, bool)> {
    let name = object.name.trim();
    let place = placeholder_name(name);
    if name.is_empty() || place.is_some() {
        own_text(&object.kind)
            .map(|line| (line, true))
            .or_else(|| place.map(|kind| (tl!(kind.label()), false)))
    } else {
        Some((name, false))
    }
}

/// The name the author or the object's text gives, ready to show.
fn explicit_label(object: &Object) -> Option<String> {
    explicit_name(object).map(|(name, is_text)| {
        if is_text {
            shorten(name)
        } else {
            name.to_owned()
        }
    })
}

/// `button2` before `button10`. The order of ids does not change when objects are moved to the
/// front or to the back, so neither do the numbers.
fn id_order(a: &str, b: &str) -> Ordering {
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

fn numbered(word: &str, number: usize) -> String {
    craft_i18n::fmt(
        tl!("{kind} {n}"),
        &[("kind", word), ("n", &number.to_string())],
    )
}

fn with_rank(base: String, before: usize) -> String {
    if before == 0 {
        base
    } else {
        format!("{base} ({})", before.saturating_add(1))
    }
}

/// The objects of the layer (or base layer) that holds `object_id`, and the object.
fn find<'a>(slide: &'a Slide, object_id: &str) -> Option<(&'a [Object], &'a Object)> {
    std::iter::once(slide.objects.as_slice())
        .chain(slide.layers.iter().map(|layer| layer.objects.as_slice()))
        .find_map(|objects| {
            objects
                .iter()
                .find(|object| object.id == object_id)
                .map(|object| (objects, object))
        })
}

/// What to call the object `object_id` of `slide`, or `None` when the slide has no such object.
#[must_use]
pub fn display_name(slide: &Slide, object_id: &str) -> Option<String> {
    let (siblings, object) = find(slide, object_id)?;
    Some(name_among(slide, siblings, object))
}

/// What the object would be called with an empty Name field.
#[must_use]
pub fn name_without_author(slide: &Slide, object: &Object) -> String {
    match own_text(&object.kind) {
        Some(line) => shorten(line),
        None => kind_and_number(slide, object),
    }
}

fn kind_and_number(slide: &Slide, object: &Object) -> String {
    let same_kind = std::mem::discriminant(&object.kind);
    let before = slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
        .filter(|other| {
            std::mem::discriminant(&other.kind) == same_kind
                && id_order(&other.id, &object.id).is_lt()
        })
        .count();
    numbered(kind_name(&object.kind), before.saturating_add(1))
}

fn name_among(slide: &Slide, siblings: &[Object], object: &Object) -> String {
    let reads_as = |other: &Object, base: &str| {
        explicit_name(other).is_some_and(|(name, is_text)| {
            name == base || (is_text && base.ends_with('…') && shorten(name) == base)
        })
    };
    match explicit_label(object) {
        Some(base) => {
            let before = siblings
                .iter()
                .filter(|other| id_order(&other.id, &object.id).is_lt() && reads_as(other, &base))
                .count();
            with_rank(base, before)
        }
        None => {
            // Numbers differ within a kind; only a name an author typed can read the same.
            let base = kind_and_number(slide, object);
            let before = siblings
                .iter()
                .filter(|other| reads_as(other, &base))
                .count();
            with_rank(base, before)
        }
    }
}

/// What to call the interactive group `group_id` of `slide`: its name, else "Group 1".
#[must_use]
pub fn group_display_name(slide: &Slide, group_id: &str) -> Option<String> {
    let (group, _) = slide.interactive_group(group_id)?;
    let name = group.name.trim();
    if !name.is_empty() {
        return Some(name.to_owned());
    }
    let before = crate::triggers::all_interactive_groups(slide)
        .into_iter()
        .filter(|other| id_order(&other.id, &group.id).is_lt())
        .count();
    Some(numbered(tl!("Group"), before.saturating_add(1)))
}
