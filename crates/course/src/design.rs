//! Places and slide designs.
//!
//! A *place* is a placeholder of a layout (a master with a parent) or of its parent. A slide
//! object fills the place named by [`Object::place_id`]. A *design* is a layout; this module
//! answers which object fills which place, and whether a slide's content fits another design
//! ([`design_fit`]). Matching uses fixed rules only: the object's kind, the place it already
//! fills, and reading order.

use std::collections::{BTreeSet, HashSet};

use serde::Serialize;

use crate::{
    Course, Object, ObjectKind, PlaceholderKind, Rect, Slide, is_automatic_slide_title,
    language_is_right_to_left,
};

/// The twenty built-in slide design keys, in gallery order. None ends in `-<digits>`.
pub const BUILTIN_DESIGN_KEYS: [&str; 20] = [
    "cover-block",
    "cover-band",
    "cover-type",
    "section-fill",
    "section-number",
    "margin-title",
    "text-panel",
    "two-cards",
    "three-cards",
    "two-columns",
    "compare",
    "picture-edge",
    "picture-top",
    "picture-full",
    "picture-pair",
    "quote",
    "big-number",
    "steps-three",
    "steps-four",
    "closing",
];

/// Whether `id` marks the layout of built-in design `key`: `design-<key>` or `design-<key>-<n>`.
#[must_use]
pub fn is_builtin_design_id_for(id: &str, key: &str) -> bool {
    let Some(rest) = id
        .strip_prefix("design-")
        .and_then(|rest| rest.strip_prefix(key))
    else {
        return false;
    };
    rest.is_empty()
        || rest
            .strip_prefix('-')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The built-in design key named by layout id `id`, if any.
#[must_use]
pub fn builtin_design_key(id: &str) -> Option<&'static str> {
    BUILTIN_DESIGN_KEYS
        .into_iter()
        .find(|&key| is_builtin_design_id_for(id, key))
}

impl Course {
    /// The places a slide on master or layout `master` can use, bottom first: the parent's
    /// then the layout's, a layout's place replacing its parent's of the same id. The
    /// slide's `hide_master_graphics` is not considered, so content keeps its places.
    #[must_use]
    pub fn design_places(&self, master: &str) -> Vec<&Object> {
        let mut out: Vec<&Object> = Vec::new();
        let mut index = std::collections::HashMap::new();
        for m in self.slide_masters_with(Some(master), false) {
            for object in m.objects.iter().filter(|o| o.is_placeholder()) {
                match index.get(object.id.as_str()) {
                    Some(&i) => {
                        if let Some(slot) = out.get_mut(i) {
                            *slot = object;
                        }
                    }
                    None => {
                        index.insert(object.id.as_str(), out.len());
                        out.push(object);
                    }
                }
            }
        }
        out
    }
}

impl Slide {
    /// The base-layer objects that claim place `place`, the winner first: those that name it
    /// in [`Object::place`] in z order, then the object with that id that names no place.
    /// An empty `place` (`""`) is reserved for waiting leftovers and claims nothing.
    pub fn place_claimants<'a, 'p>(
        &'a self,
        place: &'p str,
    ) -> impl Iterator<Item = &'a Object> + use<'a, 'p> {
        let valid = !place.is_empty();
        let named =
            move |o: &&Object| valid && !o.is_placeholder() && o.place.as_deref() == Some(place);
        let by_id = move |o: &&Object| {
            valid && !o.is_placeholder() && o.place.is_none() && o.id.as_str() == place
        };
        self.objects
            .iter()
            .filter(named)
            .chain(self.objects.iter().filter(by_id))
    }

    /// The base-layer object that fills place `place` of kind `kind`, if any.
    #[must_use]
    pub fn place_filler(&self, place: &str, kind: PlaceholderKind) -> Option<&Object> {
        self.place_claimants(place)
            .find(|o| kind.matches_kind(&o.kind))
    }

    /// Whether something on the slide already takes place `place`, so it shows no hint and
    /// cannot be filled again: a base object claiming it, or a layer object with its id.
    #[must_use]
    pub fn place_is_filled(&self, place: &str) -> bool {
        self.place_claimants(place).next().is_some()
            || self
                .layers
                .iter()
                .any(|l| l.objects.iter().any(|o| o.id == place))
    }
}

/// A content object and the place it takes on the new design.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Assignment {
    pub object: String,
    pub place: String,
}

/// The kind of content that does not fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentKind {
    Text,
    Picture,
    Video,
}

impl ContentKind {
    fn of(kind: &ObjectKind) -> Option<Self> {
        match kind {
            ObjectKind::Text { .. } => Some(Self::Text),
            ObjectKind::Image { .. } => Some(Self::Picture),
            ObjectKind::Video { .. } => Some(Self::Video),
            _ => None,
        }
    }

    const fn exact(self) -> PlaceholderKind {
        match self {
            Self::Text => PlaceholderKind::Text,
            Self::Picture => PlaceholderKind::Picture,
            Self::Video => PlaceholderKind::Media,
        }
    }

    const fn noun(self, n: usize) -> &'static str {
        match (self, n == 1) {
            (Self::Text, true) => "text box",
            (Self::Text, false) => "text boxes",
            (Self::Picture, true) => "picture",
            (Self::Picture, false) => "pictures",
            (Self::Video, true) => "video",
            (Self::Video, false) => "videos",
        }
    }
}

/// How much of one kind of content there is, and how much the design has room for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Shortfall {
    pub kind: ContentKind,
    pub have: usize,
    pub room: usize,
}

/// What a design would do with one slide's content.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Fit {
    pub assignments: Vec<Assignment>,
    /// Content that has no place; with "keep" it stays where it is.
    pub leftovers: Vec<String>,
    /// Empty text boxes nothing refers to, which have no place and are removed.
    pub removed: Vec<String>,
    pub shortfalls: Vec<Shortfall>,
    /// Why the content does not fit, in words. `None` when it fits.
    pub reason: Option<String>,
}

impl Fit {
    #[must_use]
    pub fn fits(&self) -> bool {
        self.leftovers.is_empty()
    }
}

fn plain_text(object: &Object) -> Option<&str> {
    match &object.kind {
        ObjectKind::Text { text, .. } => Some(text),
        _ => None,
    }
}

/// An empty text box with nothing drawn or animated about it.
fn is_blank_box(o: &Object) -> bool {
    matches!(&o.kind, ObjectKind::Text { text, outline: None, fill: None, .. } if text.trim().is_empty())
        && o.states.is_empty()
        && o.entrance.is_none()
        && o.exit.is_none()
        && o.motion_paths.is_empty()
        && o.emphasis.is_empty()
        && o.drag.is_none()
        && o.button_set.is_none()
}

fn collect_strings(value: &serde_json::Value, out: &mut HashSet<String>) {
    match value {
        serde_json::Value::String(s) => {
            out.insert(s.clone());
        }
        serde_json::Value::Array(list) => {
            for v in list {
                collect_strings(v, out);
            }
        }
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                out.insert(k.clone());
                collect_strings(v, out);
            }
        }
        _ => {}
    }
}

/// Every string in `value`, object keys included.
fn strings_in<T: Serialize>(value: &T) -> Option<HashSet<String>> {
    let value = serde_json::to_value(value).ok()?;
    let mut out = HashSet::new();
    collect_strings(&value, &mut out);
    Some(out)
}

/// Indices of `items` in reading order: top to bottom in rows, then along the row. An item
/// joins a row while its middle is above the bottom of the row's first item. Ties keep the
/// given (z) order.
fn reading_order(items: &[&Object], right_to_left: bool) -> Vec<usize> {
    let frames: Vec<Rect> = items.iter().map(|o| o.frame).collect();
    frames_in_reading_order(&frames, right_to_left)
}

/// [`reading_order`] of plain frames.
pub fn frames_in_reading_order(frames: &[Rect], right_to_left: bool) -> Vec<usize> {
    let mut by_top: Vec<(usize, &Rect)> = frames.iter().enumerate().collect();
    by_top.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
    let mut rows: Vec<Vec<(usize, &Rect)>> = Vec::new();
    for item in by_top {
        let middle = item.1.y + item.1.h * 0.5;
        let joins = rows
            .last()
            .and_then(|row| row.first())
            .is_some_and(|(_, first)| middle < first.y + first.h);
        match rows.last_mut() {
            Some(row) if joins => row.push(item),
            _ => rows.push(vec![item]),
        }
    }
    let mut out = Vec::with_capacity(frames.len());
    for mut row in rows {
        if right_to_left {
            row.sort_by(|a, b| (b.1.x + b.1.w).total_cmp(&(a.1.x + a.1.w)));
        } else {
            row.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        }
        out.extend(row.into_iter().map(|(i, _)| i));
    }
    out
}

fn is_hidden(o: &Object) -> bool {
    o.editor_hidden || o.initial_state == "hidden"
}

/// The title among `content`: what fills the current title place, else the box showing the
/// slide's name, one named "Title", or one whose own id is the new title place. A slide with
/// no layout content also offers a heading-styled box, then the topmost box; not on a slide
/// that draws a question's prompt, which is its title, so a label of the question stays put.
fn title_of<'a>(
    course: &Course,
    slide: &Slide,
    content: &[&'a Object],
    new_title_place: Option<&str>,
    free: bool,
) -> Option<&'a Object> {
    let texts: Vec<&'a Object> = content
        .iter()
        .copied()
        .filter(|o| matches!(o.kind, ObjectKind::Text { .. }))
        .collect();
    let find = |test: &dyn Fn(&Object) -> bool| texts.iter().copied().find(|o| test(o));
    let current_title_place = slide.master.as_deref().and_then(|master| {
        course
            .design_places(master)
            .into_iter()
            .rev()
            .find(|p| p.placeholder == Some(PlaceholderKind::Title) && !p.editor_hidden)
    });
    let current =
        current_title_place.and_then(|p| slide.place_filler(&p.id, PlaceholderKind::Title));
    let name = slide.title.trim();
    current
        .and_then(|c| find(&|o| o.id == c.id))
        .or_else(|| {
            find(&|o| {
                !is_automatic_slide_title(name)
                    && plain_text(o)
                        .and_then(crate::normalize_slide_title_from_text)
                        .is_some_and(|t| t == name)
            })
        })
        .or_else(|| find(&|o| o.name.trim().eq_ignore_ascii_case("title")))
        .or_else(|| find(&|o| new_title_place.is_some_and(|p| o.id == p)))
        .or_else(|| {
            if !free && current_title_place.is_some() {
                return None;
            }
            let prompt_is_title = slide
                .question
                .as_ref()
                .is_some_and(|q| !crate::question_layout::has_own_prompt(q));
            if prompt_is_title {
                return None;
            }
            let heading = find(&|o| {
                if is_blank_box(o) {
                    return false;
                }
                let ObjectKind::Text {
                    text_style: Some(id),
                    ..
                } = &o.kind
                else {
                    return false;
                };
                crate::text_style_by_id(course, id)
                    .is_some_and(|s| crate::retheme::is_heading_style(&s.id, &s.name))
            });
            heading.or_else(|| {
                texts
                    .iter()
                    .copied()
                    .filter(|o| !is_blank_box(o))
                    .min_by(|a, b| a.frame.y.total_cmp(&b.frame.y))
            })
        })
}

/// Whether layout `id` is a built-in slide design, whose places are declared in reading order.
fn is_design_layout(id: &str) -> bool {
    builtin_design_key(id).is_some()
}

/// Places of a built-in design that take other text only when nothing else is left.
fn is_side_place(id: &str) -> bool {
    matches!(id, "number" | "name" | "next")
        || id.starts_with("heading")
        || id.starts_with("caption")
}

/// Indices of `wanted` in the order they are read: by position, or as the slide's built-in
/// design says.
fn content_order(course: &Course, slide: &Slide, wanted: &[&Object], rtl: bool) -> Vec<usize> {
    let mut order = reading_order(wanted, rtl);
    if let Some(master) = slide.master.as_deref().filter(|m| is_design_layout(m)) {
        let now = course.design_places(master);
        order.sort_by_key(|&i| {
            wanted
                .get(i)
                .and_then(|o| {
                    now.iter().position(|p| {
                        p.placeholder
                            .and_then(|k| slide.place_filler(&p.id, k))
                            .is_some_and(|f| f.id == o.id)
                    })
                })
                .unwrap_or(usize::MAX)
        });
    }
    order
}

/// Indices of `places` in the order content takes them.
fn target_order(places: &[&Object], built_in: bool, rtl: bool) -> Vec<usize> {
    if !built_in {
        return reading_order(places, rtl);
    }
    let mut all: Vec<usize> = (0..places.len()).collect();
    all.sort_by_key(|&i| places.get(i).is_some_and(|p| is_side_place(&p.id)));
    all
}

/// What layout `design` would do with `slide`'s content. `None` when `design` is not a
/// layout. Pure: changes nothing.
#[must_use]
pub fn design_fit(course: &Course, slide: &Slide, design: &str) -> Option<Fit> {
    if !course.is_layout(design) {
        return None;
    }
    let mut places: Vec<&Object> = course.design_places(design);
    places.retain(|p| !p.editor_hidden);
    let question_refs = slide
        .question
        .as_ref()
        .and_then(strings_in)
        .unwrap_or_default();
    let base: Vec<&Object> = slide
        .objects
        .iter()
        .filter(|o| !o.is_placeholder())
        .collect();
    let movable = |o: &Object| {
        ContentKind::of(&o.kind).is_some()
            && o.group.is_none()
            && o.panel.is_none()
            && !question_refs.contains(&o.id)
    };
    let free_to_take =
        |o: &Object| !o.locked && o.drag.is_none() && !is_hidden(o) && o.motion_paths.is_empty();
    let on_design = |o: &Object, id: &str| {
        places
            .iter()
            .any(|p| p.id == id && p.placeholder.is_some_and(|k| k.matches_kind(&o.kind)))
    };

    let current: HashSet<&str> = slide
        .master
        .as_deref()
        .map(|master| {
            course
                .design_places(master)
                .into_iter()
                .filter_map(|p| slide.place_filler(&p.id, p.placeholder?))
                .filter(|o| movable(o))
                .map(|o| o.id.as_str())
                .collect()
        })
        .unwrap_or_default();
    let waiting = |o: &Object| o.place.as_deref() == Some("");
    let free = current.is_empty() && !base.iter().any(|o| movable(o) && waiting(o));
    let mut content: Vec<&Object> = base
        .iter()
        .copied()
        .filter(|o| {
            movable(o)
                && if free {
                    free_to_take(o)
                } else {
                    current.contains(o.id.as_str())
                        || waiting(o)
                        || (free_to_take(o) && (on_design(o, o.place_id()) || on_design(o, &o.id)))
                }
        })
        .collect();

    let title_place = places
        .iter()
        .rev()
        .find(|p| p.placeholder == Some(PlaceholderKind::Title))
        .map(|p| p.id.as_str());
    let title = title_of(course, slide, &content, title_place, free);
    // On a question slide with no linked content only the title and pictures or videos are
    // the slide's own content; other text boxes belong to the question's look.
    if free && slide.question.is_some() {
        content.retain(|o| {
            !matches!(o.kind, ObjectKind::Text { .. }) || title.is_some_and(|t| t.id == o.id)
        });
    }
    let content_ids: HashSet<&str> = content.iter().map(|o| o.id.as_str()).collect();

    // Places already held by something that does not move.
    let mut taken: BTreeSet<&str> = places
        .iter()
        .filter(|p| {
            p.placeholder.is_some_and(|k| {
                slide
                    .place_claimants(&p.id)
                    .any(|o| !content_ids.contains(o.id.as_str()) && k.matches_kind(&o.kind))
            })
        })
        .map(|p| p.id.as_str())
        .collect();
    // A question keeps the body place for its answers.
    if slide.question.is_some()
        && let Some(body) = [PlaceholderKind::Content, PlaceholderKind::Text]
            .into_iter()
            .find_map(|k| places.iter().find(|p| p.placeholder == Some(k)))
    {
        taken.insert(body.id.as_str());
    }

    let mut removable: BTreeSet<&str> = content
        .iter()
        .filter(|o| is_blank_box(o) && !o.locked)
        .map(|o| o.id.as_str())
        .collect();
    let blank: BTreeSet<&str> = content
        .iter()
        .filter(|o| is_blank_box(o))
        .map(|o| o.id.as_str())
        .collect();
    if !removable.is_empty() {
        let mut rest = slide.clone();
        rest.objects.retain(|o| !removable.contains(o.id.as_str()));
        let mut used = strings_in(&rest).unwrap_or_default();
        used.extend(strings_in(&course.comments).unwrap_or_default());
        removable.retain(|id| !used.contains(*id));
    }

    let mut given: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
    let title = title.filter(|t| content_ids.contains(t.id.as_str()));
    let mut titled: Option<&str> = None;
    if let (Some(t), Some(place)) = (title, title_place)
        && !taken.contains(place)
    {
        given.insert(t.id.as_str(), place);
        taken.insert(place);
        titled = Some(t.id.as_str());
    }

    // Content with words or media goes first, then empty boxes.
    for empties in [false, true] {
        let wanted: Vec<&Object> = content
            .iter()
            .copied()
            .filter(|o| blank.contains(o.id.as_str()) == empties && titled != Some(o.id.as_str()))
            .collect();
        let mut done: HashSet<&str> = HashSet::new();
        // The place it already fills, then the place named by its own id.
        for own in [false, true] {
            for o in &wanted {
                if done.contains(o.id.as_str()) {
                    continue;
                }
                let want = if own { o.id.as_str() } else { o.place_id() };
                let place = places.iter().copied().find(|p| {
                    p.id == want
                        && p.placeholder
                            .is_some_and(|k| k != PlaceholderKind::Title && k.matches_kind(&o.kind))
                        && !taken.contains(p.id.as_str())
                });
                if let Some(p) = place {
                    given.insert(o.id.as_str(), p.id.as_str());
                    taken.insert(p.id.as_str());
                    done.insert(o.id.as_str());
                }
            }
        }
        let rtl = course
            .language
            .as_deref()
            .is_some_and(language_is_right_to_left);
        let order = content_order(course, slide, &wanted, rtl);
        let built_in = is_design_layout(design);
        let place_order = target_order(&places, built_in, rtl);
        for exact in [true, false] {
            for o in order.iter().filter_map(|&i| wanted.get(i).copied()) {
                if done.contains(o.id.as_str()) {
                    continue;
                }
                let Some(kind) = ContentKind::of(&o.kind) else {
                    continue;
                };
                let target = if exact {
                    kind.exact()
                } else {
                    PlaceholderKind::Content
                };
                let place = place_order
                    .iter()
                    .filter_map(|&i| places.get(i).copied())
                    .find(|p| {
                        let either = built_in && kind == ContentKind::Text;
                        (p.placeholder == Some(target)
                            || (either && p.placeholder == Some(PlaceholderKind::Content)))
                            && p.placeholder.is_some_and(|k| k.matches_kind(&o.kind))
                            && !taken.contains(p.id.as_str())
                    });
                if let Some(p) = place {
                    given.insert(o.id.as_str(), p.id.as_str());
                    taken.insert(p.id.as_str());
                    done.insert(o.id.as_str());
                }
            }
        }
    }

    let mut fit = Fit::default();
    for o in &content {
        match given.get(o.id.as_str()) {
            Some(place) => fit.assignments.push(Assignment {
                object: o.id.clone(),
                place: (*place).to_owned(),
            }),
            None if removable.contains(o.id.as_str()) => fit.removed.push(o.id.clone()),
            None if !blank.contains(o.id.as_str()) => fit.leftovers.push(o.id.clone()),
            None => {}
        }
    }
    for kind in [ContentKind::Text, ContentKind::Picture, ContentKind::Video] {
        let of_kind: Vec<&&Object> = content
            .iter()
            .filter(|o| ContentKind::of(&o.kind) == Some(kind) && !blank.contains(o.id.as_str()))
            .collect();
        let room = of_kind
            .iter()
            .filter(|o| given.contains_key(o.id.as_str()))
            .count();
        if room < of_kind.len() {
            fit.shortfalls.push(Shortfall {
                kind,
                have: of_kind.len(),
                room,
            });
        }
    }
    if !fit.shortfalls.is_empty() {
        let parts: Vec<String> = fit
            .shortfalls
            .iter()
            .map(|s| {
                format!(
                    "{} {}, this design has room for {}",
                    s.have,
                    s.kind.noun(s.have),
                    s.room
                )
            })
            .collect();
        fit.reason = Some(parts.join("; "));
    }
    Some(fit)
}
