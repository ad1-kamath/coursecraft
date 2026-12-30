//! Every author-visible string in a course, in play order, then masters and
//! bank slides: the walker behind find and replace. It also holds the matcher
//! and the pure replacement helpers, so the engine and the UI share one
//! definition.
//!
//! The walker covers what the XLIFF export covers, plus the layer and question
//! strings of masters and bank slides, and the strings of components. Templates are not included. The player labels the
//! author changed come from [`player_label_strings`], which find and replace adds: they are not
//! slide text, so the other users of the walker do not see them. Captions are files next to
//! the course, so whoever holds those files searches them.
//!
//! Matching is by simple lowercase folding. `ß` is not folded to `ss`, and a
//! query that matches only part of a character that folds to several (such as
//! `i` inside `İ`) is not a match.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::{Course, Object, ObjectKind, Question, Slide, StateExtraKind, TextRun};

/// Most hits [`find_in_course`] returns before it reports `truncated`.
pub const MAX_HITS: usize = 1000;
/// Start of the `field` of a player label, before the label's key.
pub const PLAYER_LABEL_PREFIX: &str = "player/";
/// Characters of context shown on each side of a hit.
const SNIPPET_CONTEXT: usize = 30;

/// Where a string lives. `slide` is `None` for course and scene titles.
/// `field` names the string inside that place, for example `text`, `label`,
/// `question/choice/<id>` or `scene/<id>/title`. Serialises so a hit can be
/// passed back as an `only` entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Location {
    #[serde(default)]
    pub slide: Option<String>,
    #[serde(default)]
    pub object: Option<String>,
    #[serde(default)]
    pub layer: Option<String>,
    pub field: String,
}

/// One author-visible string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StringItem {
    pub location: Location,
    /// Human label such as `Slide 3 › Title`.
    pub label: String,
    /// The text as the author sees it: the joined runs when there are runs.
    pub text: String,
}

/// One match returned by [`find_in_course`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hit {
    pub slide: Option<String>,
    pub object: Option<String>,
    pub layer: Option<String>,
    pub field: String,
    pub label: String,
    pub snippet: String,
    /// Byte range of the match inside `snippet`.
    pub snippet_match: Range<usize>,
    /// Byte range of the match inside the string.
    pub start: usize,
    pub end: usize,
}

/// A mutable view of one string, for replacement.
pub enum StringTarget<'a> {
    /// A plain string.
    Plain(&'a mut String),
    /// An optional string, such as a description or a state's text.
    Optional(&'a mut Option<String>),
    /// A text object with runs. `text` is the joined runs.
    Runs {
        text: &'a mut String,
        runs: &'a mut Vec<TextRun>,
    },
}

/// What one replacement did to one string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReplaceOutcome {
    /// Matches replaced.
    pub replaced: usize,
    /// Matches left alone because they overlap a `%name%` reference.
    pub skipped: usize,
    /// True when the result would be longer than `max_bytes`. Nothing changed.
    pub too_long: bool,
}

// ---------------------------------------------------------------- walker

trait StringSink {
    const NEEDS_LABELS: bool;
    fn emit(&mut self, location: Location, label: impl FnOnce() -> String, text: &str);
    fn emit_themed(
        &mut self,
        location: Location,
        label: impl FnOnce() -> String,
        text: &str,
        _style: Option<&crate::TextStyle>,
        _heading: bool,
    ) {
        self.emit(location, label, text);
    }
    fn styled(
        &mut self,
        location: Location,
        label: impl FnOnce() -> String,
        text: &str,
        runs: &[TextRun],
        _style: Option<&crate::TextStyle>,
    ) {
        self.emit_runs(location, label, text, runs);
    }

    /// Styled text that `visit_text_runs` needs for font coverage/subsetting (e.g. `Path.text`,
    /// `Timer` digits, `state.text_style`-only states) without altering `course_strings`.
    fn visit_extra_styled(
        &mut self,
        _location: Location,
        _text: &str,
        _runs: &[TextRun],
        _style: Option<&crate::TextStyle>,
        _fallback_theme_body: bool,
    ) {
    }

    /// A chart's word. A chart draws in its own font, or else the theme's, regular
    /// and bold.
    fn emit_chart(
        &mut self,
        location: Location,
        label: impl FnOnce() -> String,
        text: &str,
        _face: ChartFace<'_>,
    ) {
        self.emit(location, label, text);
    }

    /// What a chart writes besides its words: the numbers, and the line that takes
    /// the place of an empty pie. Only font coverage needs it.
    fn visit_chart_numbers(&mut self, _location: Location, _face: ChartFace<'_>) {}

    fn emit_runs(
        &mut self,
        location: Location,
        label: impl FnOnce() -> String,
        text: &str,
        runs: &[TextRun],
    );
}

/// The look of a chart's text.
#[derive(Clone, Copy)]
struct ChartFace<'a> {
    /// `None` for the font of the theme.
    font: Option<&'a str>,
    bold: bool,
    italic: bool,
}

impl ChartFace<'_> {
    /// The weights a chart draws in: its headings are bold in any case.
    fn weights(self) -> &'static [u16] {
        if self.bold { &[700] } else { &[400, 700] }
    }
}

/// Visit visible strings before joining runs, preserving resolved font families and weights.
pub fn visit_text_runs(course: &Course, visit: impl FnMut(&Location, &str, &str, u16, bool)) {
    fn resolve_slot(raw: &str, real_open_sans: bool) -> &str {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && (real_open_sans || !trimmed.eq_ignore_ascii_case("Open Sans")) {
            trimmed
        } else {
            "Inter"
        }
    }
    struct FontEnv<'a> {
        course: &'a Course,
        theme_body: &'a str,
        theme_heading: &'a str,
        real_open_sans: bool,
    }
    impl<'a> FontEnv<'a> {
        fn resolve_family<'b>(&self, raw: &'b str, heading: bool) -> &'b str
        where
            'a: 'b,
        {
            let trimmed = raw.trim();
            if trimmed.is_empty()
                || (!self.real_open_sans && trimmed.eq_ignore_ascii_case("Open Sans"))
            {
                if heading {
                    self.theme_heading
                } else {
                    self.theme_body
                }
            } else {
                trimmed
            }
        }
    }
    let real_open_sans = course
        .fonts
        .iter()
        .any(|face| face.family.trim().eq_ignore_ascii_case("Open Sans"));
    let theme_body = resolve_slot(&course.theme.font, real_open_sans);
    let theme_heading = {
        let h = resolve_slot(course.theme.heading_font_or_body(), real_open_sans);
        if h == "Inter" && course.theme.heading_font.is_none() {
            theme_body
        } else {
            h
        }
    };
    struct Visitor<'a, F> {
        env: FontEnv<'a>,
        visit: F,
    }
    impl<F: FnMut(&Location, &str, &str, u16, bool)> Visitor<'_, F> {
        fn emit_styled(
            &mut self,
            loc: &Location,
            text: &str,
            runs: &[TextRun],
            style: Option<&crate::TextStyle>,
            fallback_theme_body: bool,
        ) {
            let default;
            let style = match style {
                Some(style) => style,
                None => {
                    default = crate::TextStyle {
                        font: if fallback_theme_body {
                            self.env.theme_body.to_owned()
                        } else {
                            "Inter".to_owned()
                        },
                        ..crate::TextStyle::default()
                    };
                    &default
                }
            };
            let base_family = self.env.resolve_family(&style.font, false);
            let inherited_weight = |family: &str, bold: bool, weight: Option<u16>| {
                if !bold && weight.is_none() {
                    self.env.course.theme.effective_font_weight(family)
                } else {
                    None
                }
            };
            if runs.is_empty() {
                let weight = crate::effective_weight(
                    style.bold,
                    style
                        .weight
                        .or_else(|| inherited_weight(base_family, style.bold, style.weight)),
                );
                (self.visit)(loc, text, base_family, weight, style.italic);
            }
            for run in runs {
                let run_family = run
                    .font
                    .as_deref()
                    .map_or(base_family, |f| self.env.resolve_family(f, false));
                let bold = run.bold.unwrap_or(style.bold);
                let raw_weight = crate::run_weight(style, run);
                let weight = crate::effective_weight(
                    bold,
                    raw_weight.or_else(|| inherited_weight(run_family, bold, raw_weight)),
                );
                (self.visit)(
                    loc,
                    &run.text,
                    run_family,
                    weight,
                    run.italic.unwrap_or(style.italic),
                );
            }
        }
    }
    impl<F: FnMut(&Location, &str, &str, u16, bool)> StringSink for Visitor<'_, F> {
        const NEEDS_LABELS: bool = false;

        fn emit(&mut self, loc: Location, _: impl FnOnce() -> String, text: &str) {
            (self.visit)(&loc, text, "Inter", 400, false);
        }

        fn emit_themed(
            &mut self,
            loc: Location,
            _: impl FnOnce() -> String,
            text: &str,
            style: Option<&crate::TextStyle>,
            heading: bool,
        ) {
            let (family, weight, italic) = match style {
                Some(s) => {
                    let (raw, weight) = crate::question_layout::question_face(
                        s,
                        Some(&self.env.course.theme),
                        heading,
                    );
                    let fam = self.env.resolve_family(raw.unwrap_or_default(), heading);
                    (fam, weight, s.italic)
                }
                None if heading => (
                    self.env.theme_heading,
                    self.env.course.theme.heading_font_weight.unwrap_or(700),
                    false,
                ),
                None => (
                    self.env.theme_body,
                    self.env.course.theme.font_weight.unwrap_or(400),
                    false,
                ),
            };
            (self.visit)(&loc, text, family, weight, italic);
        }

        fn emit_runs(
            &mut self,
            loc: Location,
            label: impl FnOnce() -> String,
            text: &str,
            runs: &[TextRun],
        ) {
            self.styled(loc, label, text, runs, None);
        }

        fn styled(
            &mut self,
            loc: Location,
            _: impl FnOnce() -> String,
            text: &str,
            runs: &[TextRun],
            style: Option<&crate::TextStyle>,
        ) {
            self.emit_styled(&loc, text, runs, style, false);
        }

        fn visit_extra_styled(
            &mut self,
            loc: Location,
            text: &str,
            runs: &[TextRun],
            style: Option<&crate::TextStyle>,
            fallback_theme_body: bool,
        ) {
            self.emit_styled(&loc, text, runs, style, fallback_theme_body);
        }

        fn emit_chart(
            &mut self,
            loc: Location,
            _: impl FnOnce() -> String,
            text: &str,
            face: ChartFace<'_>,
        ) {
            let family = self
                .env
                .resolve_family(face.font.unwrap_or_default(), false);
            for weight in face.weights() {
                (self.visit)(&loc, text, family, *weight, face.italic);
            }
        }

        fn visit_chart_numbers(&mut self, loc: Location, face: ChartFace<'_>) {
            let empty = self.env.course.chrome_string("chartNoPositiveData");
            for text in ["0123456789-.,\u{a0}%e", empty] {
                self.emit_chart(loc.clone(), String::new, text, face);
            }
        }
    }
    walk_course(
        course,
        &mut Visitor {
            env: FontEnv {
                course,
                theme_body,
                theme_heading,
                real_open_sans,
            },
            visit,
        },
    );
}

impl StringSink for Vec<StringItem> {
    const NEEDS_LABELS: bool = true;

    fn emit(&mut self, location: Location, label: impl FnOnce() -> String, text: &str) {
        if text.is_empty() {
            return;
        }
        self.push(StringItem {
            location,
            label: label(),
            text: text.to_owned(),
        });
    }

    fn emit_runs(
        &mut self,
        location: Location,
        label: impl FnOnce() -> String,
        text: &str,
        runs: &[TextRun],
    ) {
        if runs.is_empty() {
            self.emit(location, label, text);
        } else {
            let joined: String = runs.iter().map(|run| run.text.as_str()).collect();
            self.emit(location, label, &joined);
        }
    }
}

impl StringSink for Vec<Location> {
    const NEEDS_LABELS: bool = false;

    fn emit(&mut self, location: Location, _label: impl FnOnce() -> String, text: &str) {
        if !text.is_empty() {
            self.push(location);
        }
    }

    fn emit_runs(
        &mut self,
        location: Location,
        _label: impl FnOnce() -> String,
        text: &str,
        runs: &[TextRun],
    ) {
        let non_empty = if runs.is_empty() {
            !text.is_empty()
        } else {
            runs.iter().any(|run| !run.text.is_empty())
        };
        if non_empty {
            self.push(location);
        }
    }
}

/// Every author-visible string, in play order, then masters, bank slides and components.
#[must_use]
pub fn course_strings(course: &Course) -> Vec<StringItem> {
    let mut out = Vec::new();
    walk_course(course, &mut out);
    out
}

/// Locations of every author-visible string, in the same order as
/// [`course_strings`], without cloning the text or building labels.
#[must_use]
pub fn course_string_locations(course: &Course) -> Vec<Location> {
    let mut out = Vec::new();
    walk_course(course, &mut out);
    out
}

/// The player labels the author changed. A label left at its default is the player's own text,
/// which no replacement should reach.
#[must_use]
pub fn player_label_strings(course: &Course) -> Vec<StringItem> {
    course
        .strings
        .iter()
        .filter_map(|(key, text)| {
            let default = crate::chrome_string_default(key)?;
            Some(StringItem {
                location: Location {
                    slide: None,
                    object: None,
                    layer: None,
                    field: format!("{PLAYER_LABEL_PREFIX}{key}"),
                },
                label: format!("Player labels › {default}"),
                text: text.clone(),
            })
        })
        .collect()
}

fn walk_course<S: StringSink>(course: &Course, out: &mut S) {
    out.emit(
        Location {
            slide: None,
            object: None,
            layer: None,
            field: "course/title".to_owned(),
        },
        || "Course › Title".to_owned(),
        &course.title,
    );
    let mut number = 0usize;
    for (scene_index, scene) in course.scenes.iter().enumerate() {
        out.emit(
            Location {
                slide: None,
                object: None,
                layer: None,
                field: format!("scene/{}/title", scene.id),
            },
            || format!("Scene {} › Title", scene_index.saturating_add(1)),
            &scene.title,
        );
        for slide in &scene.slides {
            number = number.saturating_add(1);
            let place = if S::NEEDS_LABELS {
                format!("Slide {number}")
            } else {
                String::new()
            };
            walk_slide(out, slide, &place);
        }
    }
    for master in &course.masters {
        let place = if S::NEEDS_LABELS {
            let name = if master.title.is_empty() {
                master.id.as_str()
            } else {
                master.title.as_str()
            };
            if course.is_layout(&master.id) {
                format!("Layout \"{name}\"")
            } else {
                format!("Master \"{name}\"")
            }
        } else {
            String::new()
        };
        walk_slide(out, master, &place);
    }
    for bank in &course.banks {
        let place = if S::NEEDS_LABELS {
            let name = if bank.title.is_empty() {
                bank.id.as_str()
            } else {
                bank.title.as_str()
            };
            format!("Bank \"{name}\"")
        } else {
            String::new()
        };
        for slide in &bank.slides {
            walk_slide(out, slide, &place);
        }
    }
    for component in &course.components {
        let place = if S::NEEDS_LABELS {
            let name = if component.title.is_empty() {
                component.id.as_str()
            } else {
                component.title.as_str()
            };
            format!("Component \"{name}\"")
        } else {
            String::new()
        };
        walk_slide(out, component, &place);
    }
    for entry in &course.glossary {
        out.emit(
            Location {
                slide: None,
                object: None,
                layer: None,
                field: format!("glossary/{}/term", entry.id),
            },
            || format!("Glossary › {} › Term", entry.term),
            &entry.term,
        );
        out.emit(
            Location {
                slide: None,
                object: None,
                layer: None,
                field: format!("glossary/{}/definition", entry.id),
            },
            || format!("Glossary › {} › Definition", entry.term),
            &entry.definition,
        );
    }
    for entry in course.menu.iter().flat_map(|menu| &menu.entries) {
        if entry.title.is_empty() {
            continue;
        }
        out.emit(
            Location {
                slide: None,
                object: None,
                layer: None,
                field: format!("menu/{}/title", entry.id),
            },
            || format!("Menu › {}", entry.title),
            &entry.title,
        );
    }
    for button in &course.player.buttons {
        out.emit(
            Location {
                slide: None,
                object: None,
                layer: None,
                field: format!("player_button/{}/label", button.id),
            },
            || format!("Player button › {}", button.label),
            &button.label,
        );
    }
    for resource in &course.resources {
        out.emit(
            Location {
                slide: None,
                object: None,
                layer: None,
                field: format!("resource/{}/title", resource.id),
            },
            || format!("Resource › {} › Title", resource.title),
            &resource.title,
        );
    }
}

fn slide_location(
    slide: &str,
    object: Option<&str>,
    layer: Option<&str>,
    field: String,
) -> Location {
    Location {
        slide: Some(slide.to_owned()),
        object: object.map(str::to_owned),
        layer: layer.map(str::to_owned),
        field,
    }
}

fn walk_slide<S: StringSink>(out: &mut S, slide: &Slide, place: &str) {
    let sid = slide.id.as_str();
    out.emit(
        slide_location(sid, None, None, "title".to_owned()),
        || format!("{place} › Title"),
        &slide.title,
    );
    out.emit(
        slide_location(sid, None, None, "notes".to_owned()),
        || format!("{place} › Notes"),
        &slide.notes,
    );
    for object in &slide.objects {
        walk_object(out, sid, place, None, object);
    }
    for layer in &slide.layers {
        let layer_place = if S::NEEDS_LABELS {
            let name = if layer.name.is_empty() {
                layer.id.as_str()
            } else {
                layer.name.as_str()
            };
            format!("{place} › Layer \"{name}\"")
        } else {
            String::new()
        };
        for object in &layer.objects {
            walk_object(out, sid, &layer_place, Some(layer.id.as_str()), object);
        }
    }
    if let Some(question) = &slide.question {
        walk_question(out, sid, place, question);
    }
}

fn walk_object<S: StringSink>(
    out: &mut S,
    slide: &str,
    place: &str,
    layer: Option<&str>,
    object: &Object,
) {
    let object_place = if S::NEEDS_LABELS {
        let name = if object.name.trim().is_empty() {
            crate::object_words::kind_name(&object.kind)
        } else {
            object.name.as_str()
        };
        format!("{place} › {name}")
    } else {
        String::new()
    };
    let at = |field: String| slide_location(slide, Some(object.id.as_str()), layer, field);
    match &object.kind {
        ObjectKind::Text {
            text, runs, style, ..
        } => {
            out.styled(
                at("text".to_owned()),
                || format!("{object_place} › Text"),
                text,
                runs,
                Some(style),
            );
        }
        ObjectKind::Button { label, style, .. } => match style {
            Some(style) => out.styled(
                at("label".to_owned()),
                || format!("{object_place} › Button label"),
                label,
                &[],
                Some(style),
            ),
            None => out.emit_themed(
                at("label".to_owned()),
                || format!("{object_place} › Button label"),
                label,
                None,
                false,
            ),
        },
        ObjectKind::Hotspot { label, .. } => out.emit(
            at("label".to_owned()),
            || format!("{object_place} › Hotspot label"),
            label,
        ),
        ObjectKind::Image { alt, .. } => out.emit(
            at("alt".to_owned()),
            || format!("{object_place} › Alt text"),
            alt,
        ),
        ObjectKind::Shape {
            text: Some(text), ..
        } => {
            out.styled(
                at("text".to_owned()),
                || format!("{object_place} › Shape text"),
                &text.text,
                &text.runs,
                Some(&text.style),
            );
        }
        ObjectKind::Table { rows, .. } => {
            for (row_index, row) in rows.iter().enumerate() {
                for (column, cell) in row.cells.iter().enumerate() {
                    out.styled(
                        at(format!("table/{row_index}/{column}/text")),
                        || {
                            format!(
                                "{object_place} › Table cell {},{}",
                                row_index.saturating_add(1),
                                column.saturating_add(1)
                            )
                        },
                        &cell.text,
                        &cell.runs,
                        Some(&cell.style),
                    );
                }
            }
        }
        ObjectKind::Chart { .. } => walk_chart_strings(out, &object.kind, &object_place, at),
        ObjectKind::TextEntry { placeholder, .. } => out.emit_themed(
            at("placeholder".to_owned()),
            || format!("{object_place} › Placeholder"),
            placeholder,
            None,
            false,
        ),
        ObjectKind::Checkbox { label, .. } => out.emit_themed(
            at("label".to_owned()),
            || format!("{object_place} › Checkbox label"),
            label,
            None,
            false,
        ),
        ObjectKind::RadioGroup { options, .. } => {
            for (index, option) in options.iter().enumerate() {
                out.emit_themed(
                    at(format!("options/{index}/label")),
                    || format!("{object_place} › Radio option {}", index.saturating_add(1)),
                    &option.label,
                    None,
                    false,
                );
            }
        }
        ObjectKind::Marker {
            title, body, runs, ..
        } => {
            out.emit(
                at("title".to_owned()),
                || format!("{object_place} › Marker title"),
                title,
            );
            out.emit_runs(
                at("body".to_owned()),
                || format!("{object_place} › Marker body"),
                body,
                runs,
            );
        }
        ObjectKind::Path { path } => {
            if let Some(text) = &path.text {
                out.visit_extra_styled(
                    at("text".to_owned()),
                    &text.text,
                    &text.runs,
                    Some(&text.style),
                    false,
                );
            }
        }
        ObjectKind::Timer { style, .. } => {
            out.visit_extra_styled(
                at("timer".to_owned()),
                "0123456789:.",
                &[],
                Some(style),
                false,
            );
        }
        ObjectKind::Shape { text: None, .. }
        | ObjectKind::Icon { .. }
        | ObjectKind::Audio { .. }
        | ObjectKind::Video { .. }
        | ObjectKind::Slider { .. }
        | ObjectKind::Dial { .. }
        | ObjectKind::ScrollPanel { .. }
        | ObjectKind::ProgressMeter { .. }
        | ObjectKind::Web { .. }
        | ObjectKind::Lottie { .. }
        | ObjectKind::Spotlight { .. } => {}
    }
    if let Some(description) = &object.description {
        out.emit(
            at("description".to_owned()),
            || format!("{object_place} › Description"),
            description,
        );
    }
    let is_unstyled_button = matches!(object.kind, ObjectKind::Button { style: None, .. });
    let base_style = match &object.kind {
        ObjectKind::Text { style, .. } => Some(style),
        ObjectKind::Shape {
            text: Some(text), ..
        } => Some(&text.style),
        ObjectKind::Path { path } => path.text.as_ref().map(|text| &text.style),
        ObjectKind::Button { style, .. } => style.as_ref(),
        ObjectKind::Timer { style, .. } => Some(style),
        _ => None,
    };
    for state in &object.states {
        let runs = state.runs.as_deref().unwrap_or(&[]);
        let text = state.text.as_deref().unwrap_or("");
        let effective_style = state.text_style.as_ref().or(base_style);
        if let Some(description) = &state.description {
            out.emit(
                at(format!("state/{}/description", state.name)),
                || format!("{object_place} › State \"{}\" description", state.name),
                description,
            );
        }
        if state.text.is_some() || !runs.is_empty() {
            if is_unstyled_button && effective_style.is_none() && runs.is_empty() {
                out.emit_themed(
                    at(format!("state/{}/text", state.name)),
                    || format!("{object_place} › State \"{}\" text", state.name),
                    text,
                    None,
                    false,
                );
            } else {
                out.styled(
                    at(format!("state/{}/text", state.name)),
                    || format!("{object_place} › State \"{}\" text", state.name),
                    text,
                    runs,
                    effective_style,
                );
                if is_unstyled_button && effective_style.is_none() && !runs.is_empty() {
                    out.visit_extra_styled(
                        at(format!("state/{}/text", state.name)),
                        text,
                        runs,
                        None,
                        true,
                    );
                }
            }
        } else if let Some(ts) = &state.text_style {
            match &object.kind {
                ObjectKind::Text {
                    text: bt, runs: br, ..
                } => out.visit_extra_styled(
                    at(format!("state/{}/text", state.name)),
                    bt,
                    br,
                    Some(ts),
                    false,
                ),
                ObjectKind::Shape { text: Some(bt), .. } => out.visit_extra_styled(
                    at(format!("state/{}/text", state.name)),
                    &bt.text,
                    &bt.runs,
                    Some(ts),
                    false,
                ),
                ObjectKind::Path { path } => {
                    if let Some(bt) = &path.text {
                        out.visit_extra_styled(
                            at(format!("state/{}/text", state.name)),
                            &bt.text,
                            &bt.runs,
                            Some(ts),
                            false,
                        );
                    }
                }
                ObjectKind::Button { label, .. } => out.visit_extra_styled(
                    at(format!("state/{}/text", state.name)),
                    label,
                    &[],
                    Some(ts),
                    false,
                ),
                ObjectKind::Timer { .. } => out.visit_extra_styled(
                    at(format!("state/{}/text", state.name)),
                    "0123456789:.",
                    &[],
                    Some(ts),
                    false,
                ),
                _ => {}
            }
        }
        for extra in &state.extras {
            let extra_name = if extra.name.is_empty() {
                extra.id.as_str()
            } else {
                extra.name.as_str()
            };
            match &extra.kind {
                StateExtraKind::Text {
                    text, runs, style, ..
                } => out.styled(
                    at(format!("state/{}/extra/{}/text", state.name, extra.id)),
                    || {
                        format!(
                            "{object_place} › State \"{}\" › {extra_name} text",
                            state.name
                        )
                    },
                    text,
                    runs,
                    Some(style),
                ),
                StateExtraKind::Shape {
                    text: Some(text), ..
                } => out.styled(
                    at(format!("state/{}/extra/{}/text", state.name, extra.id)),
                    || {
                        format!(
                            "{object_place} › State \"{}\" › {extra_name} text",
                            state.name
                        )
                    },
                    &text.text,
                    &text.runs,
                    Some(&text.style),
                ),
                StateExtraKind::Path { path } => {
                    if let Some(text) = &path.text {
                        out.visit_extra_styled(
                            at(format!("state/{}/extra/{}/text", state.name, extra.id)),
                            &text.text,
                            &text.runs,
                            Some(&text.style),
                            false,
                        );
                    }
                }
                StateExtraKind::Image { alt, .. } => out.emit(
                    at(format!("state/{}/extra/{}/alt", state.name, extra.id)),
                    || {
                        format!(
                            "{object_place} › State \"{}\" › {extra_name} alt text",
                            state.name
                        )
                    },
                    alt,
                ),
                StateExtraKind::Shape { text: None, .. } => {}
            }
        }
    }
}

fn walk_question<S: StringSink>(out: &mut S, slide: &str, place: &str, question: &Question) {
    let at = |field: String| slide_location(slide, None, None, field);
    out.emit_themed(
        at("question/prompt".to_owned()),
        || format!("{place} › Question prompt"),
        &question.prompt,
        question.prompt_style.as_ref(),
        true,
    );
    for (index, choice) in question.choices.iter().enumerate() {
        out.emit_themed(
            at(format!("question/choice/{}", choice.id)),
            || format!("{place} › Choice {}", index.saturating_add(1)),
            &choice.text,
            question.answer_style.as_ref(),
            false,
        );
        if let Some(picture) = &choice.picture
            && !picture.alt.is_empty()
        {
            out.emit(
                at(format!("question/choice/{}/picture/alt", choice.id)),
                || {
                    format!(
                        "{place} › Choice {} picture alt text",
                        index.saturating_add(1)
                    )
                },
                &picture.alt,
            );
        }
    }
    for (index, answer) in question.accepted.iter().enumerate() {
        out.emit_themed(
            at(format!("question/accepted/{index}")),
            || format!("{place} › Accepted answer {}", index.saturating_add(1)),
            answer,
            question.answer_style.as_ref(),
            false,
        );
    }
    for pair in &question.pairs {
        out.emit_themed(
            at(format!("question/pair/{}/left", pair.id)),
            || format!("{place} › Pair {} left", pair.id),
            &pair.left,
            question.answer_style.as_ref(),
            false,
        );
        out.emit_themed(
            at(format!("question/pair/{}/right", pair.id)),
            || format!("{place} › Pair {} right", pair.id),
            &pair.right,
            question.answer_style.as_ref(),
            false,
        );
    }
    for (index, region) in question.regions.iter().enumerate() {
        if !region.label.is_empty() {
            out.emit_themed(
                at(format!("question/region/{}", region.id)),
                || format!("{place} › Hotspot region {}", index.saturating_add(1)),
                &region.label,
                question.answer_style.as_ref(),
                false,
            );
        }
    }
    if !question.word_bank_text.is_empty() {
        out.emit_themed(
            at("question/word_bank_text".to_owned()),
            || format!("{place} › Word bank sentence"),
            &question.word_bank_text,
            question.answer_style.as_ref(),
            false,
        );
    }
    for (index, word) in question.word_bank_distractors.iter().enumerate() {
        if !word.is_empty() {
            out.emit_themed(
                at(format!("question/word_bank_distractor/{index}")),
                || format!("{place} › Extra word {}", index.saturating_add(1)),
                word,
                question.answer_style.as_ref(),
                false,
            );
        }
    }
}

// ---------------------------------------------------------------- lookup

/// A mutable view of the string at `location`, or `None` when nothing there
/// matches. Every location [`course_strings`] returns resolves here.
#[must_use]
pub fn string_mut<'a>(course: &'a mut Course, location: &Location) -> Option<StringTarget<'a>> {
    let field = location.field.as_str();
    match &location.slide {
        None => {
            if field == "course/title" {
                return Some(StringTarget::Plain(&mut course.title));
            }
            if let Some(key) = field.strip_prefix(PLAYER_LABEL_PREFIX) {
                return course.strings.get_mut(key).map(StringTarget::Plain);
            }
            if let Some(rest) = field.strip_prefix("glossary/") {
                if let Some(glossary_id) = rest.strip_suffix("/term") {
                    let entry = course
                        .glossary
                        .iter_mut()
                        .find(|entry| entry.id == glossary_id)?;
                    return Some(StringTarget::Plain(&mut entry.term));
                }
                if let Some(glossary_id) = rest.strip_suffix("/definition") {
                    let entry = course
                        .glossary
                        .iter_mut()
                        .find(|entry| entry.id == glossary_id)?;
                    return Some(StringTarget::Plain(&mut entry.definition));
                }
                return None;
            }
            if let Some(resource_id) = field
                .strip_prefix("resource/")
                .and_then(|rest| rest.strip_suffix("/title"))
            {
                let resource = course
                    .resources
                    .iter_mut()
                    .find(|resource| resource.id == resource_id)?;
                return Some(StringTarget::Plain(&mut resource.title));
            }
            if let Some(entry_id) = field
                .strip_prefix("menu/")
                .and_then(|rest| rest.strip_suffix("/title"))
            {
                let entry = course
                    .menu
                    .as_mut()?
                    .entries
                    .iter_mut()
                    .find(|entry| entry.id == entry_id)?;
                return Some(StringTarget::Plain(&mut entry.title));
            }
            if let Some(button_id) = field
                .strip_prefix("player_button/")
                .and_then(|rest| rest.strip_suffix("/label"))
            {
                let mut buttons = course.player.buttons.iter_mut();
                let button = buttons.find(|button| button.id == button_id)?;
                return Some(StringTarget::Plain(&mut button.label));
            }
            let scene_id = field.strip_prefix("scene/")?.strip_suffix("/title")?;
            let scene = course
                .scenes
                .iter_mut()
                .find(|scene| scene.id == scene_id)?;
            Some(StringTarget::Plain(&mut scene.title))
        }
        Some(slide_id) => {
            let slide = course.slide_mut(slide_id)?;
            slide_target(slide, location)
        }
    }
}

fn slide_target<'a>(slide: &'a mut Slide, location: &Location) -> Option<StringTarget<'a>> {
    let field = location.field.as_str();
    if let Some(object_id) = location.object.as_deref() {
        let object = object_mut(slide, location.layer.as_deref(), object_id)?;
        return object_target(object, field);
    }
    match field {
        "title" => Some(StringTarget::Plain(&mut slide.title)),
        "notes" => Some(StringTarget::Plain(&mut slide.notes)),
        _ => question_target(slide.question.as_mut()?, field),
    }
}

fn object_mut<'a>(slide: &'a mut Slide, layer: Option<&str>, id: &str) -> Option<&'a mut Object> {
    match layer {
        None => slide.objects.iter_mut().find(|object| object.id == id),
        Some(layer_id) => slide
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)?
            .objects
            .iter_mut()
            .find(|object| object.id == id),
    }
}

/// A text of one of the object's states; `rest` is the field after `state/`.
fn state_target<'a>(object: &'a mut Object, rest: &str) -> Option<StringTarget<'a>> {
    if let Some(before_text) = rest.strip_suffix("/text") {
        if let Some((state_name, extra_id)) = before_text.rsplit_once("/extra/")
            && let Some((si, ei)) = object.states.iter().enumerate().find_map(|(si, s)| {
                (s.name == state_name)
                    .then(|| {
                        s.extras
                            .iter()
                            .position(|e| e.id == extra_id)
                            .map(|ei| (si, ei))
                    })
                    .flatten()
            })
        {
            let extra = object.states.get_mut(si)?.extras.get_mut(ei)?;
            return match &mut extra.kind {
                StateExtraKind::Text { text, runs, .. } => {
                    if runs.is_empty() {
                        Some(StringTarget::Plain(text))
                    } else {
                        Some(StringTarget::Runs { text, runs })
                    }
                }
                StateExtraKind::Shape {
                    text: Some(shape_text),
                    ..
                } => {
                    if shape_text.runs.is_empty() {
                        Some(StringTarget::Plain(&mut shape_text.text))
                    } else {
                        Some(StringTarget::Runs {
                            text: &mut shape_text.text,
                            runs: &mut shape_text.runs,
                        })
                    }
                }
                _ => None,
            };
        }
        let state = object
            .states
            .iter_mut()
            .find(|state| state.name == before_text)?;
        if let Some(runs) = &mut state.runs
            && !runs.is_empty()
        {
            let text = state
                .text
                .get_or_insert_with(|| runs.iter().map(|r| r.text.as_str()).collect());
            return Some(StringTarget::Runs { text, runs });
        }
        return Some(StringTarget::Optional(&mut state.text));
    }
    if let Some(state_name) = rest.strip_suffix("/description") {
        let state = object
            .states
            .iter_mut()
            .find(|state| state.name == state_name)?;
        return Some(StringTarget::Optional(&mut state.description));
    }
    if let Some(before_alt) = rest.strip_suffix("/alt")
        && let Some((state_name, extra_id)) = before_alt.rsplit_once("/extra/")
    {
        let state = object
            .states
            .iter_mut()
            .find(|state| state.name == state_name)?;
        let extra = state.extras.iter_mut().find(|e| e.id == extra_id)?;
        if let StateExtraKind::Image { alt, .. } = &mut extra.kind {
            return Some(StringTarget::Plain(alt));
        }
        return None;
    }
    None
}

fn object_target<'a>(object: &'a mut Object, field: &str) -> Option<StringTarget<'a>> {
    if let Some(rest) = field.strip_prefix("state/") {
        return state_target(object, rest);
    }
    if let Some(rest) = field
        .strip_prefix("table/")
        .and_then(|rest| rest.strip_suffix("/text"))
    {
        return table_string_target(&mut object.kind, rest);
    }
    if let Some(rest) = field
        .strip_prefix("options/")
        .and_then(|rest| rest.strip_suffix("/label"))
    {
        let index: usize = rest.parse().ok()?;
        let ObjectKind::RadioGroup { options, .. } = &mut object.kind else {
            return None;
        };
        return Some(StringTarget::Plain(&mut options.get_mut(index)?.label));
    }
    if field == "description" {
        return Some(StringTarget::Optional(&mut object.description));
    }
    if matches!(object.kind, ObjectKind::Chart { .. }) {
        return chart_string_target(&mut object.kind, field);
    }
    match field {
        "title" => match &mut object.kind {
            ObjectKind::Marker { title, .. } => Some(StringTarget::Plain(title)),
            _ => None,
        },
        "body" => match &mut object.kind {
            ObjectKind::Marker { body, runs, .. } => {
                if runs.is_empty() {
                    Some(StringTarget::Plain(body))
                } else {
                    Some(StringTarget::Runs { text: body, runs })
                }
            }
            _ => None,
        },
        "text" => match &mut object.kind {
            ObjectKind::Text { text, runs, .. } => {
                if runs.is_empty() {
                    Some(StringTarget::Plain(text))
                } else {
                    Some(StringTarget::Runs { text, runs })
                }
            }
            ObjectKind::Shape {
                text: Some(text), ..
            } => {
                if text.runs.is_empty() {
                    Some(StringTarget::Plain(&mut text.text))
                } else {
                    Some(StringTarget::Runs {
                        text: &mut text.text,
                        runs: &mut text.runs,
                    })
                }
            }
            _ => None,
        },
        "label" => match &mut object.kind {
            ObjectKind::Button { label, .. }
            | ObjectKind::Checkbox { label, .. }
            | ObjectKind::Hotspot { label, .. } => Some(StringTarget::Plain(label)),
            _ => None,
        },
        "placeholder" => match &mut object.kind {
            ObjectKind::TextEntry { placeholder, .. } => Some(StringTarget::Plain(placeholder)),
            _ => None,
        },
        "alt" => match &mut object.kind {
            ObjectKind::Image { alt, .. } => Some(StringTarget::Plain(alt)),
            _ => None,
        },
        _ => None,
    }
}

fn walk_chart_strings<S: StringSink>(
    out: &mut S,
    kind: &ObjectKind,
    object_place: &str,
    at: impl Fn(String) -> Location,
) {
    let ObjectKind::Chart {
        title,
        category_axis_title,
        value_axis_title,
        prefix,
        suffix,
        categories,
        series,
        font,
        bold,
        italic,
        ..
    } = kind
    else {
        return;
    };
    let face = ChartFace {
        font: font.as_deref(),
        bold: *bold,
        italic: *italic,
    };
    for (field, label_suffix, opt_text) in [
        ("title", "Chart title", title),
        (
            "category_axis_title",
            "Category axis title",
            category_axis_title,
        ),
        ("value_axis_title", "Value axis title", value_axis_title),
        ("prefix", "Value prefix", prefix),
        ("suffix", "Value suffix", suffix),
    ] {
        if let Some(value) = opt_text {
            out.emit_chart(
                at(field.to_owned()),
                || format!("{object_place} › {label_suffix}"),
                value,
                face,
            );
        }
    }
    for (index, label) in categories.iter().enumerate() {
        out.emit_chart(
            at(format!("categories/{index}")),
            || format!("{object_place} › Category {}", index.saturating_add(1)),
            label,
            face,
        );
    }
    for (index, item) in series.iter().enumerate() {
        out.emit_chart(
            at(format!("series/{index}/name")),
            || format!("{object_place} › Series {}", index.saturating_add(1)),
            &item.name,
            face,
        );
    }
    out.visit_chart_numbers(at("chart/numbers".to_owned()), face);
}

fn table_string_target<'a>(kind: &'a mut ObjectKind, rest: &str) -> Option<StringTarget<'a>> {
    let (row, column) = rest.split_once('/')?;
    let row: usize = row.parse().ok()?;
    let column: usize = column.parse().ok()?;
    let ObjectKind::Table { rows, .. } = kind else {
        return None;
    };
    let cell = rows.get_mut(row)?.cells.get_mut(column)?;
    if cell.runs.is_empty() {
        Some(StringTarget::Plain(&mut cell.text))
    } else {
        Some(StringTarget::Runs {
            text: &mut cell.text,
            runs: &mut cell.runs,
        })
    }
}

fn chart_string_target<'a>(kind: &'a mut ObjectKind, field: &str) -> Option<StringTarget<'a>> {
    let ObjectKind::Chart {
        title,
        category_axis_title,
        value_axis_title,
        prefix,
        suffix,
        categories,
        series,
        ..
    } = kind
    else {
        return None;
    };
    if let Some(rest) = field.strip_prefix("categories/") {
        let index: usize = rest.parse().ok()?;
        return Some(StringTarget::Plain(categories.get_mut(index)?));
    }
    if let Some(rest) = field
        .strip_prefix("series/")
        .and_then(|rest| rest.strip_suffix("/name"))
    {
        let index: usize = rest.parse().ok()?;
        return Some(StringTarget::Plain(&mut series.get_mut(index)?.name));
    }
    match field {
        "title" => Some(StringTarget::Optional(title)),
        "category_axis_title" => Some(StringTarget::Optional(category_axis_title)),
        "value_axis_title" => Some(StringTarget::Optional(value_axis_title)),
        "prefix" => Some(StringTarget::Optional(prefix)),
        "suffix" => Some(StringTarget::Optional(suffix)),
        _ => None,
    }
}

fn question_target<'a>(question: &'a mut Question, field: &str) -> Option<StringTarget<'a>> {
    if field == "question/prompt" {
        return Some(StringTarget::Plain(&mut question.prompt));
    }
    if let Some(choice_id) = field
        .strip_prefix("question/choice/")
        .and_then(|rest| rest.strip_suffix("/picture/alt"))
    {
        let choice = question
            .choices
            .iter_mut()
            .find(|choice| choice.id == choice_id)?;
        return Some(StringTarget::Plain(&mut choice.picture.as_mut()?.alt));
    }
    if let Some(choice_id) = field.strip_prefix("question/choice/") {
        let choice = question
            .choices
            .iter_mut()
            .find(|choice| choice.id == choice_id)?;
        return Some(StringTarget::Plain(&mut choice.text));
    }
    if let Some(index) = field.strip_prefix("question/accepted/") {
        let index: usize = index.parse().ok()?;
        return Some(StringTarget::Plain(question.accepted.get_mut(index)?));
    }
    if field == "question/word_bank_text" {
        return Some(StringTarget::Plain(&mut question.word_bank_text));
    }
    if let Some(index) = field.strip_prefix("question/word_bank_distractor/") {
        let index: usize = index.parse().ok()?;
        return Some(StringTarget::Plain(
            question.word_bank_distractors.get_mut(index)?,
        ));
    }
    if let Some(rest) = field.strip_prefix("question/pair/") {
        let (pair_id, side) = rest.rsplit_once('/')?;
        let pair = question.pairs.iter_mut().find(|pair| pair.id == pair_id)?;
        return match side {
            "left" => Some(StringTarget::Plain(&mut pair.left)),
            "right" => Some(StringTarget::Plain(&mut pair.right)),
            _ => None,
        };
    }
    if let Some(region_id) = field.strip_prefix("question/region/") {
        let region = question
            .regions
            .iter_mut()
            .find(|region| region.id == region_id)?;
        return Some(StringTarget::Plain(&mut region.label));
    }
    None
}

// ---------------------------------------------------------------- search

/// Find every match of `query` in `course`, in walk order, then in the player labels. Returns at most
/// [`MAX_HITS`] hits and whether there were more.
#[must_use]
pub fn find_in_course(
    course: &Course,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
) -> (Vec<Hit>, bool) {
    let mut hits = Vec::new();
    if query.is_empty() {
        return (hits, false);
    }
    for item in course_strings(course)
        .into_iter()
        .chain(player_label_strings(course))
    {
        if item.location.is_question_title_copy(course) {
            continue;
        }
        for range in find_matches(&item.text, query, case_sensitive, whole_word) {
            let (snippet, snippet_match) = snippet(&item.text, range.clone());
            hits.push(Hit {
                slide: item.location.slide.clone(),
                object: item.location.object.clone(),
                layer: item.location.layer.clone(),
                field: item.location.field.clone(),
                label: item.label.clone(),
                snippet,
                snippet_match,
                start: range.start,
                end: range.end,
            });
            if hits.len() > MAX_HITS {
                hits.truncate(MAX_HITS);
                return (hits, true);
            }
        }
    }
    (hits, false)
}

impl Location {
    /// Search and replace the editable prompt once when the title mirrors it exactly.
    pub fn is_question_title_copy(&self, course: &Course) -> bool {
        if self.field != "title" || self.object.is_some() || self.layer.is_some() {
            return false;
        }
        let Some(slide) = self.slide.as_deref().and_then(|id| course.play_slide(id)) else {
            return false;
        };
        slide
            .question
            .as_ref()
            .is_some_and(|q| q.prompt_object.is_none() && q.prompt == slide.title)
            && course.slide_title_box_text(slide).is_none()
            && course.slide_follows_title_box(slide)
    }
}

/// Byte ranges of the non-overlapping matches of `query` in `text`, left to
/// right. Every range starts and ends on a character boundary of `text`. An
/// empty query matches nothing. With `whole_word`, a match whose neighbour
/// is alphanumeric or `_` is skipped.
#[must_use]
pub fn find_matches(
    text: &str,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    if query.is_empty() || text.is_empty() {
        return found;
    }
    let (folded_text, map) = fold(text, case_sensitive);
    let (folded_query, _) = fold(query, case_sensitive);
    if folded_query.is_empty() {
        return found;
    }
    let mut from = 0usize;
    while let Some(rest) = folded_text.get(from..) {
        let Some(relative) = rest.find(folded_query.as_str()) else {
            break;
        };
        let folded_start = from.saturating_add(relative);
        let folded_end = folded_start.saturating_add(folded_query.len());
        let step = folded_text
            .get(folded_start..)
            .and_then(|tail| tail.chars().next())
            .map_or(1, char::len_utf8);
        let next_from = folded_start.saturating_add(step);
        let start = map.get(folded_start).copied().flatten();
        let end = map.get(folded_end).copied().flatten();
        let (Some(start), Some(end)) = (start, end) else {
            from = next_from;
            continue;
        };
        if whole_word && (word_before(text, start) || word_after(text, end)) {
            from = next_from;
            continue;
        }
        found.push(start..end);
        from = folded_end;
    }
    found
}

/// Lowercase (or keep, when case-sensitive) `text`, and map each byte of the
/// result to the original byte offset where a character starts. Positions in
/// the middle of one character's folded form map to `None`. The last entry
/// maps the end of the text.
fn fold(text: &str, case_sensitive: bool) -> (String, Vec<Option<usize>>) {
    let mut folded = String::with_capacity(text.len());
    let mut map: Vec<Option<usize>> = Vec::with_capacity(text.len().saturating_add(1));
    for (offset, ch) in text.char_indices() {
        let start = folded.len();
        if case_sensitive {
            folded.push(ch);
        } else {
            folded.extend(ch.to_lowercase());
        }
        map.resize(folded.len(), None);
        if let Some(slot) = map.get_mut(start) {
            *slot = Some(offset);
        }
    }
    map.push(Some(text.len()));
    (folded, map)
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn word_before(text: &str, position: usize) -> bool {
    text.get(..position)
        .and_then(|head| head.chars().next_back())
        .is_some_and(is_word_char)
}

fn word_after(text: &str, position: usize) -> bool {
    text.get(position..)
        .and_then(|tail| tail.chars().next())
        .is_some_and(is_word_char)
}

/// Up to 30 characters either side of `range`, with `…` where cut, and the
/// byte range of the match inside the returned snippet.
#[must_use]
pub fn snippet(text: &str, range: Range<usize>) -> (String, Range<usize>) {
    let before = text.get(..range.start).unwrap_or("");
    let matched = text.get(range.clone()).unwrap_or("");
    let after = text.get(range.end..).unwrap_or("");
    let mut out = String::new();
    let before_len = before.chars().count();
    if before_len > SNIPPET_CONTEXT {
        out.push('…');
    }
    out.extend(
        before
            .chars()
            .skip(before_len.saturating_sub(SNIPPET_CONTEXT)),
    );
    let match_start = out.len();
    out.push_str(matched);
    let match_end = out.len();
    out.extend(after.chars().take(SNIPPET_CONTEXT));
    if after.chars().count() > SNIPPET_CONTEXT {
        out.push('…');
    }
    (out, match_start..match_end)
}

/// Parse a `%name%` or `%name:format%` variable reference starting at byte index `start`
/// in `text`. Returns the name and the index after the reference; see
/// [`parse_formatted_reference_at`] for the rules.
#[must_use]
pub fn parse_variable_reference_at(text: &str, start: usize) -> Option<(&str, usize)> {
    parse_formatted_reference_at(text, start).map(|(name, _, next)| (name, next))
}

/// Parse a variable reference starting at byte index `start` in `text`.
///
/// Returns `Some((name, format, next_index))` when `text` at `start` begins with a
/// single `%` (not `%%`), has a closing `%` with `1..=128` bytes between them,
/// and every character in `name` is ASCII alphanumeric, `_`, `-`, or `.`. A number
/// format may follow the name after a colon: ASCII letters, digits, `.`, `,` and `:`.
/// Whether the format is one the player knows is not checked here.
#[must_use]
pub fn parse_formatted_reference_at(
    text: &str,
    start: usize,
) -> Option<(&str, Option<&str>, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(start) != Some(&b'%') {
        return None;
    }
    let after_open = start.saturating_add(1);
    if bytes.get(after_open) == Some(&b'%') {
        return None;
    }
    let close = bytes
        .iter()
        .enumerate()
        .skip(after_open)
        .find(|(_, byte)| **byte == b'%')
        .map(|(index, _)| index)?;
    let inner = text.get(after_open..close)?;
    let (name, format) = match inner.split_once(':') {
        Some((name, format)) => (name, Some(format)),
        None => (inner, None),
    };
    if name.is_empty()
        || inner.len() > 128
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
        || !format.is_none_or(|format| {
            format
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ',' | ':'))
        })
    {
        return None;
    }
    Some((name, format, close.saturating_add(1)))
}

/// The variable name inside a whole reference such as `%name%` or `%name:0.00%`
/// (a span of [`variable_reference_spans`]).
#[must_use]
pub fn variable_reference_name(reference: &str) -> &str {
    let inner = reference.trim_matches('%');
    inner.split_once(':').map_or(inner, |(name, _)| name)
}

/// Byte ranges of the `%name%` and `%name:format%` references in `text`, including both `%`
/// signs. The rules match the XLIFF placeholder check: `%%` is an escape, and
/// a name is non-empty and at most 128 bytes.
#[must_use]
pub fn variable_reference_spans(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes.get(i) != Some(&b'%') {
            i = i.saturating_add(1);
            continue;
        }
        if bytes.get(i.saturating_add(1)) == Some(&b'%') {
            i = i.saturating_add(2);
            continue;
        }
        if let Some((_, next)) = parse_variable_reference_at(text, i) {
            spans.push(i..next);
            i = next;
        } else {
            i = i.saturating_add(1);
        }
    }
    spans
}

// ---------------------------------------------------------------- replace

/// Optional `(max_bytes, max_chars)` bounds for chart text fields, or `None` for non-chart fields.
#[must_use]
pub fn chart_text_limit(course: &Course, location: &Location) -> Option<(usize, Option<usize>)> {
    let oid = location.object.as_deref()?;
    let sid = location.slide.as_deref()?;
    let slide = course
        .scenes
        .iter()
        .flat_map(|s| &s.slides)
        .chain(&course.masters)
        .chain(&course.templates)
        .chain(&course.feedback_layouts)
        .chain(course.banks.iter().flat_map(|b| &b.slides))
        .find(|s| s.id == sid)?;
    let obj = match location.layer.as_deref() {
        Some(lid) => slide.layer(lid)?.objects.iter().find(|o| o.id == oid)?,
        None => slide.objects.iter().find(|o| o.id == oid)?,
    };
    chart_field_limit(&obj.kind, &location.field)
}

/// [`chart_text_limit`] for a text of an object at hand: `field` as in
/// [`Location::field`].
#[must_use]
pub fn chart_field_limit(kind: &ObjectKind, field: &str) -> Option<(usize, Option<usize>)> {
    if !matches!(kind, ObjectKind::Chart { .. }) {
        return None;
    }
    match field {
        "prefix" | "suffix" => Some((usize::MAX, Some(crate::CHART_MAX_AFFIX_CHARS))),
        "title" | "category_axis_title" | "value_axis_title" => {
            Some((crate::CHART_MAX_LABEL_BYTES, None))
        }
        f if f.starts_with("categories/") || (f.starts_with("series/") && f.ends_with("/name")) => {
            Some((crate::CHART_MAX_LABEL_BYTES, None))
        }
        _ => None,
    }
}

/// [`chart_field_limit`] for a text by its translation unit id, such as
/// `slide/s1/object/o1/title`. `None` when the id names no text of a chart.
#[must_use]
pub fn chart_unit_limit(course: &Course, unit_id: &str) -> Option<(usize, Option<usize>)> {
    let (owner, rest) = unit_id.split_once('/')?;
    let (slide, rest) = rest.split_once('/')?;
    let (object, field) = rest.strip_prefix("object/")?.split_once('/')?;
    let slide = match owner {
        "slide" => course.play_slide(slide)?,
        "master" => course.masters.iter().find(|master| master.id == slide)?,
        "component" => course.component(slide)?,
        _ => return None,
    };
    let (object, _) = slide.object(object)?;
    chart_field_limit(&object.kind, field)
}

/// True when `location` points to a chart's `prefix` or `suffix` (which are never interpolated as variables).
#[must_use]
pub fn is_chart_affix_location(course: &Course, location: &Location) -> bool {
    matches!(location.field.as_str(), "prefix" | "suffix")
        && chart_text_limit(course, location).is_some()
}

/// Replace the matches of `query` in one string with `replacement`. Matches
/// that overlap a `%name%` reference are left alone and counted in `skipped`.
/// Nothing changes when there is nothing to replace, or when the result would
/// be longer than `max_bytes` and longer than it is now.
pub fn replace_in_target(
    target: StringTarget<'_>,
    query: &str,
    replacement: &str,
    case_sensitive: bool,
    whole_word: bool,
    max_bytes: usize,
) -> ReplaceOutcome {
    replace_in_target_limited(
        target,
        query,
        replacement,
        case_sensitive,
        whole_word,
        max_bytes,
        None,
    )
}

/// Like [`replace_in_target`], also enforcing an optional UTF-8 character limit.
pub fn replace_in_target_limited(
    target: StringTarget<'_>,
    query: &str,
    replacement: &str,
    case_sensitive: bool,
    whole_word: bool,
    max_bytes: usize,
    max_chars: Option<usize>,
) -> ReplaceOutcome {
    match target {
        StringTarget::Plain(text) => replace_text(
            text,
            query,
            replacement,
            case_sensitive,
            whole_word,
            max_bytes,
            max_chars,
        ),
        StringTarget::Optional(slot) => match slot.as_mut() {
            Some(text) => replace_text(
                text,
                query,
                replacement,
                case_sensitive,
                whole_word,
                max_bytes,
                max_chars,
            ),
            None => ReplaceOutcome::default(),
        },
        StringTarget::Runs { text, runs } => {
            let plain: String = runs.iter().map(|run| run.text.as_str()).collect();
            let (matches, skipped) = accepted_matches(&plain, query, case_sensitive, whole_word);
            if matches.is_empty() {
                return ReplaceOutcome {
                    replaced: 0,
                    skipped,
                    too_long: false,
                };
            }
            if grows_past(&plain, &matches, replacement, max_bytes)
                || max_chars.is_some_and(|mc| grows_past_chars(&plain, &matches, replacement, mc))
            {
                return ReplaceOutcome {
                    replaced: 0,
                    skipped,
                    too_long: true,
                };
            }
            let new_text = splice(&plain, &matches, replacement);
            let new_runs = replace_runs(runs, &matches, replacement);
            *runs = if all_plain(&new_runs) {
                Vec::new()
            } else {
                new_runs
            };
            *text = new_text;
            ReplaceOutcome {
                replaced: matches.len(),
                skipped,
                too_long: false,
            }
        }
    }
}

fn replace_text(
    text: &mut String,
    query: &str,
    replacement: &str,
    case_sensitive: bool,
    whole_word: bool,
    max_bytes: usize,
    max_chars: Option<usize>,
) -> ReplaceOutcome {
    let (matches, skipped) = accepted_matches(text, query, case_sensitive, whole_word);
    if matches.is_empty() {
        return ReplaceOutcome {
            replaced: 0,
            skipped,
            too_long: false,
        };
    }
    if grows_past(text, &matches, replacement, max_bytes)
        || max_chars.is_some_and(|mc| grows_past_chars(text, &matches, replacement, mc))
    {
        return ReplaceOutcome {
            replaced: 0,
            skipped,
            too_long: true,
        };
    }
    *text = splice(text, &matches, replacement);
    ReplaceOutcome {
        replaced: matches.len(),
        skipped,
        too_long: false,
    }
}

/// The matches that may be replaced, and how many were skipped because they
/// overlap a `%name%` reference.
fn accepted_matches(
    text: &str,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
) -> (Vec<Range<usize>>, usize) {
    let spans = variable_reference_spans(text);
    let mut accepted = Vec::new();
    let mut skipped = 0usize;
    for found in find_matches(text, query, case_sensitive, whole_word) {
        if spans
            .iter()
            .any(|span| found.start < span.end && span.start < found.end)
        {
            skipped = skipped.saturating_add(1);
        } else {
            accepted.push(found);
        }
    }
    (accepted, skipped)
}

/// True when the replaced text would be longer than `max_bytes` and longer
/// than the text it replaces. Checked before anything is built.
fn grows_past(text: &str, matches: &[Range<usize>], replacement: &str, max_bytes: usize) -> bool {
    let removed: usize = matches.iter().map(|range| range.len()).sum();
    let added = matches.len().saturating_mul(replacement.len());
    let new_len = text.len().saturating_sub(removed).saturating_add(added);
    new_len > max_bytes && new_len > text.len()
}

fn grows_past_chars(
    text: &str,
    matches: &[Range<usize>],
    replacement: &str,
    max_chars: usize,
) -> bool {
    let old_chars = text.chars().count();
    let removed_chars: usize = matches
        .iter()
        .filter_map(|r| text.get(r.clone()))
        .map(|s| s.chars().count())
        .sum();
    let added_chars = matches.len().saturating_mul(replacement.chars().count());
    let new_chars = old_chars
        .saturating_sub(removed_chars)
        .saturating_add(added_chars);
    new_chars > max_chars && new_chars > old_chars
}

/// `text` with each range replaced. Ranges must be sorted and non-overlapping.
fn splice(text: &str, ranges: &[Range<usize>], replacement: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    for range in ranges {
        out.push_str(text.get(last..range.start).unwrap_or(""));
        out.push_str(replacement);
        last = range.end;
    }
    out.push_str(text.get(last..).unwrap_or(""));
    out
}

/// Replace inside runs. Each match goes into the run where it starts, and the
/// matched text is removed from the runs it covers. Runs left empty are
/// dropped, and neighbours with the same formatting are merged.
fn replace_runs(runs: &[TextRun], ranges: &[Range<usize>], replacement: &str) -> Vec<TextRun> {
    let mut out = Vec::with_capacity(runs.len());
    let mut offset = 0usize;
    let mut next = 0usize;
    let mut skip_until = 0usize;
    for run in runs {
        let mut kept = String::new();
        for (index, ch) in run.text.char_indices() {
            let position = offset.saturating_add(index);
            if let Some(range) = ranges.get(next)
                && range.start == position
            {
                kept.push_str(replacement);
                skip_until = range.end;
                next = next.saturating_add(1);
            }
            if position >= skip_until {
                kept.push(ch);
            }
        }
        offset = offset.saturating_add(run.text.len());
        if !kept.is_empty() {
            out.push(TextRun {
                text: kept,
                ..run.clone()
            });
        }
    }
    crate::normalize_runs(&out)
}

fn all_plain(runs: &[TextRun]) -> bool {
    runs.iter().all(TextRun::is_plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches<'a>(text: &'a str, query: &str, case: bool, whole: bool) -> Vec<&'a str> {
        find_matches(text, query, case, whole)
            .into_iter()
            .map(|range| text.get(range).unwrap_or("?"))
            .collect()
    }

    fn assert_boundaries(text: &str, ranges: &[Range<usize>]) {
        for range in ranges {
            assert!(text.is_char_boundary(range.start), "start {range:?}");
            assert!(text.is_char_boundary(range.end), "end {range:?}");
        }
    }

    #[test]
    fn case_sensitive_match_respects_case() {
        assert_eq!(matches("Cat cat CAT", "cat", true, false), vec!["cat"]);
    }

    #[test]
    fn case_insensitive_match_finds_every_case() {
        assert_eq!(
            matches("Cat cat CAT", "cat", false, false),
            vec!["Cat", "cat", "CAT"]
        );
    }

    #[test]
    fn whole_word_skips_partial_words() {
        assert_eq!(
            matches("cat catalog bobcat cat_1 cat.", "cat", true, true),
            vec!["cat", "cat"]
        );
    }

    #[test]
    fn whole_word_treats_underscore_and_digits_as_word_characters() {
        assert!(matches("cat1 _cat", "cat", true, true).is_empty());
    }

    #[test]
    fn empty_query_matches_nothing() {
        assert!(find_matches("anything", "", false, false).is_empty());
        assert!(find_matches("", "", false, false).is_empty());
    }

    #[test]
    fn adjacent_matches_are_all_found_without_overlap() {
        let text = "aaaa";
        assert_eq!(matches(text, "aa", true, false), vec!["aa", "aa"]);
        assert_eq!(matches(text, "aaa", true, false), vec!["aaa"]);
    }

    #[test]
    fn matches_are_left_to_right() {
        let found = find_matches("abcabcabc", "bc", true, false);
        let starts: Vec<usize> = found.iter().map(|r| r.start).collect();
        assert_eq!(starts, vec![1, 4, 7]);
    }

    #[test]
    fn non_ascii_text_matches_on_char_boundaries() {
        let text = "café naïve Ünïcode 日本語 café";
        let found = find_matches(text, "café", true, false);
        assert_eq!(found.len(), 2);
        assert_boundaries(text, &found);
        assert_eq!(matches(text, "CAFÉ", false, false), vec!["café", "café"]);
    }

    #[test]
    fn sharp_s_does_not_panic_and_keeps_boundaries() {
        let text = "Straße straße STRASSE";
        let found = find_matches(text, "straße", false, false);
        assert_eq!(found.len(), 2);
        assert_boundaries(text, &found);
        let found = find_matches(text, "ß", false, false);
        assert_boundaries(text, &found);
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn dotted_capital_i_changes_byte_length_when_folded() {
        let text = "İstanbul İ istanbul";
        // Searching for the full folded form matches the dotted capital.
        let found = find_matches(text, "İ", false, false);
        assert_eq!(found.len(), 2);
        assert_boundaries(text, &found);
        // A plain `i` matches the folded form's first byte only, which is the
        // middle of a folded character, so it is not a match inside `İ`.
        let found = find_matches(text, "i", false, false);
        assert_boundaries(text, &found);
        for range in &found {
            let slice = text.get(range.clone());
            assert_eq!(slice, Some("i"), "matched {range:?}");
        }
    }

    #[test]
    fn combining_marks_and_emoji_keep_boundaries() {
        let text = "e\u{301}clair 🎉 party 🎉 e\u{301}";
        let found = find_matches(text, "🎉", true, false);
        assert_eq!(found.len(), 2);
        assert_boundaries(text, &found);
        let found = find_matches(text, "e\u{301}", true, false);
        assert_eq!(found.len(), 2);
        assert_boundaries(text, &found);
    }

    #[test]
    fn long_query_and_text_do_not_panic() {
        let text = "x".repeat(5000);
        let query = "x".repeat(4096);
        let found = find_matches(&text, &query, false, false);
        assert!(!found.is_empty());
        assert_boundaries(&text, &found);
    }

    #[test]
    fn snippet_cuts_context_with_ellipses() {
        let text = format!("{}needle{}", "a".repeat(40), "b".repeat(40));
        let start = text.find("needle").unwrap_or(0);
        let (snip, range) = snippet(&text, start..start.saturating_add(6));
        assert!(snip.starts_with('…'));
        assert!(snip.ends_with('…'));
        assert_eq!(snip.get(range), Some("needle"));
        assert_eq!(snip.chars().filter(|c| *c == 'a').count(), 30);
        assert_eq!(snip.chars().filter(|c| *c == 'b').count(), 30);
    }

    #[test]
    fn snippet_without_cut_has_no_ellipsis() {
        let (snip, range) = snippet("hi cat there", 3..6);
        assert_eq!(snip, "hi cat there");
        assert_eq!(range, 3..6);
    }

    #[test]
    fn variable_spans_follow_xliff_rules() {
        assert_eq!(variable_reference_spans("Hi %name%!"), vec![3..9]);
        assert!(variable_reference_spans("100%% sure").is_empty());
        assert!(variable_reference_spans("%%name%%").len() <= 1);
        assert!(variable_reference_spans("50% off").is_empty());
        assert!(variable_reference_spans("%%").is_empty());
    }

    #[test]
    fn course_strings_include_bank_slides() {
        let json = serde_json::json!({
            "schema_version": 1,
            "id": "bank-strings",
            "title": "Bank Strings",
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s-draw",
                    "title": "Draw",
                    "draw": { "bank": "bank1", "count": 1 }
                }]
            }],
            "banks": [{
                "id": "bank1",
                "title": "Bank One",
                "slides": [{
                    "id": "bq1",
                    "title": "Bank question title",
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "Bank prompt text",
                        "choices": [
                            { "id": "a", "text": "Choice A" },
                            { "id": "b", "text": "Choice B", "correct": true }
                        ],
                        "attempts": 1
                    },
                    "triggers": [{
                        "action": { "action": "submit_question" },
                        "when": { "event": "submit" }
                    }]
                }]
            }]
        });
        let course = crate::Course::from_json(&json.to_string()).expect("valid course");
        let items = course_strings(&course);
        assert!(
            items.iter().any(|item| item.text == "Bank question title"
                && item.location.slide.as_deref() == Some("bq1")),
            "bank slide title is walked: {items:?}"
        );
        assert!(
            items.iter().any(|item| item.text == "Bank prompt text"),
            "bank question prompt is walked"
        );
        // And a bank slide string can be replaced through its location.
        let (hits, _) = find_in_course(&course, "Bank prompt", false, false);
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn variable_names_longer_than_the_limit_are_not_references() {
        let long = format!("%{}%", "n".repeat(129));
        assert!(variable_reference_spans(&long).is_empty());
    }

    #[test]
    fn replace_preserves_strikethrough_baseline_letter_spacing_and_font() {
        let mut text = "H2O".to_owned();
        let mut runs = vec![
            TextRun {
                weight: None,
                text: "H".to_owned(),
                bold: None,
                italic: None,
                underline: None,
                strikethrough: None,
                baseline: None,
                letter_spacing: None,
                highlight: None,
                shadow: None,
                size: None,
                color: None,
                link: None,
                font: None,
                caps: None,
                underline_style: None,
                underline_color: None,
            },
            TextRun {
                weight: None,
                text: "2".to_owned(),
                bold: None,
                italic: None,
                underline: None,
                strikethrough: Some(true),
                baseline: Some(crate::Baseline::Subscript),
                letter_spacing: Some(1.5),
                highlight: None,
                shadow: None,
                size: None,
                color: None,
                link: None,
                font: Some("Georgia".to_owned()),
                caps: None,
                underline_style: None,
                underline_color: None,
            },
            TextRun {
                weight: None,
                text: "O".to_owned(),
                bold: None,
                italic: None,
                underline: None,
                strikethrough: None,
                baseline: None,
                letter_spacing: None,
                highlight: None,
                shadow: None,
                size: None,
                color: None,
                link: None,
                font: None,
                caps: None,
                underline_style: None,
                underline_color: None,
            },
        ];
        let outcome = replace_in_target(
            StringTarget::Runs {
                text: &mut text,
                runs: &mut runs,
            },
            "H",
            "D",
            true,
            false,
            1000,
        );
        assert_eq!(outcome.replaced, 1);
        assert_eq!(text, "D2O");
        assert_eq!(runs.len(), 3, "runs should be preserved: {runs:?}");
        assert_eq!(runs[1].baseline, Some(crate::Baseline::Subscript));
        assert_eq!(runs[1].strikethrough, Some(true));
        assert_eq!(runs[1].letter_spacing, Some(1.5));
        assert_eq!(runs[1].font.as_deref(), Some("Georgia"));
    }

    #[test]
    fn variable_reference_spans_ignores_stray_percent_before_variable() {
        let text = "Save 50% today, %UserName%!";
        let spans = variable_reference_spans(text);
        assert_eq!(spans, vec![16..26]);
        let mut edited = text.to_owned();
        let outcome = replace_in_target(
            StringTarget::Plain(&mut edited),
            "User",
            "Member",
            true,
            false,
            1000,
        );
        assert_eq!(outcome.replaced, 0);
        assert_eq!(outcome.skipped, 1);
        assert_eq!(edited, text);
    }

    #[test]
    fn glossary_strings_walk_find_replace_and_protect_vars() {
        let mut course: Course = serde_json::from_value(serde_json::json!({
            "schema_version": 1,
            "id": "glossary-walk",
            "title": "Glossary Walk",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "objects": []
                }]
            }],
            "glossary": [{
                "id": "g1",
                "term": "CourseCraft Widget",
                "definition": "A reusable Widget for %WidgetName%."
            }]
        }))
        .expect("valid course");

        let items = course_strings(&course);
        assert!(items.iter().any(|item| {
            item.location.slide.is_none()
                && item.location.field == "glossary/g1/term"
                && item.text == "CourseCraft Widget"
        }));
        assert!(items.iter().any(|item| {
            item.location.slide.is_none()
                && item.location.field == "glossary/g1/definition"
                && item.text == "A reusable Widget for %WidgetName%."
        }));

        let (hits, _) = find_in_course(&course, "Widget", true, false);
        assert_eq!(hits.len(), 3, "expected term and definition hits: {hits:?}");
        assert!(hits.iter().any(|h| h.field == "glossary/g1/term"));
        assert!(hits.iter().any(|h| h.field == "glossary/g1/definition"));

        let term_loc = Location {
            slide: None,
            object: None,
            layer: None,
            field: "glossary/g1/term".to_owned(),
        };
        let def_loc = Location {
            slide: None,
            object: None,
            layer: None,
            field: "glossary/g1/definition".to_owned(),
        };

        let term_outcome = replace_in_target(
            string_mut(&mut course, &term_loc).expect("term target"),
            "Widget",
            "Gadget",
            true,
            false,
            100,
        );
        assert_eq!(term_outcome.replaced, 1);
        assert_eq!(course.glossary[0].term, "CourseCraft Gadget");

        let def_outcome = replace_in_target(
            string_mut(&mut course, &def_loc).expect("definition target"),
            "Widget",
            "Gadget",
            true,
            false,
            100,
        );
        assert_eq!(def_outcome.replaced, 1);
        assert_eq!(def_outcome.skipped, 1, "must protect %WidgetName%");
        assert_eq!(
            course.glossary[0].definition,
            "A reusable Gadget for %WidgetName%."
        );
    }

    #[test]
    fn m53_b51_strings_walk_and_mutate_resource_titles_and_extra_named_state() {
        let mut course = Course::from_json(
            r#"{
                "schema_version": 1,
                "id": "c-res",
                "title": "Course",
                "slide_size": { "w": 1280, "h": 720 },
                "resources": [
                    { "id": "res1", "title": "CourseCraft Guide", "target": { "kind": "file", "src": "media/guide.pdf" } }
                ],
                "scenes": [{
                    "id": "sc1",
                    "title": "Scene",
                    "slides": [{
                        "id": "s1",
                        "title": "Slide",
                        "objects": [{
                            "id": "obj1",
                            "frame": { "x": 10, "y": 10, "w": 100, "h": 40 },
                            "kind": { "type": "text", "text": "Base" },
                            "states": [{
                                "name": "foo/extra/bar",
                                "text": "CourseCraft State"
                            }]
                        }]
                    }]
                }]
            }"#,
        )
        .expect("valid course");

        let items = course_strings(&course);
        assert!(items.iter().any(|item| {
            item.location.slide.is_none()
                && item.location.field == "resource/res1/title"
                && item.text == "CourseCraft Guide"
        }));
        assert!(items.iter().any(|item| {
            item.location.slide.as_deref() == Some("s1")
                && item.location.object.as_deref() == Some("obj1")
                && item.location.field == "state/foo/extra/bar/text"
                && item.text == "CourseCraft State"
        }));

        let res_loc = Location {
            slide: None,
            object: None,
            layer: None,
            field: "resource/res1/title".to_owned(),
        };
        let res_outcome = replace_in_target(
            string_mut(&mut course, &res_loc).expect("resource title target"),
            "Guide",
            "Handbook",
            true,
            false,
            100,
        );
        assert_eq!(res_outcome.replaced, 1);
        assert_eq!(course.resources[0].title, "CourseCraft Handbook");

        let state_loc = Location {
            slide: Some("s1".to_owned()),
            object: Some("obj1".to_owned()),
            layer: None,
            field: "state/foo/extra/bar/text".to_owned(),
        };
        let state_outcome = replace_in_target(
            string_mut(&mut course, &state_loc).expect("state named foo/extra/bar target"),
            "State",
            "Updated",
            true,
            false,
            100,
        );
        assert_eq!(state_outcome.replaced, 1);
        assert_eq!(
            course.scenes[0].slides[0].objects[0].states[0]
                .text
                .as_deref(),
            Some("CourseCraft Updated")
        );
    }

    #[test]
    fn m67_s2_strings_walk_and_replace_hotspot_region_label() {
        let mut course = Course::from_json(
            &serde_json::json!({
                "schema_version": 1,
                "id": "hotspot-strings",
                "title": "Hotspot Strings",
                "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "img1",
                        "kind": { "type": "image", "src": "diagram.png", "alt": "Diagram" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 300.0 }
                    }],
                    "question": {
                        "kind": "hotspot",
                        "prompt": "Pick the valve",
                        "choices": [],
                        "hotspot_image": "img1",
                        "regions": [
                            { "id": "r1", "shape": "rect", "x": 10.0, "y": 10.0, "w": 40.0, "h": 40.0, "correct": true, "label": "Main valve" },
                            { "id": "r2", "shape": "rect", "x": 80.0, "y": 10.0, "w": 40.0, "h": 40.0, "correct": false }
                        ]
                    }
                }] }]
            })
            .to_string(),
        )
        .expect("hotspot course");

        let items = course_strings(&course);
        assert!(items.iter().any(|item| {
            item.location.slide.as_deref() == Some("s1")
                && item.location.field == "question/region/r1"
                && item.text == "Main valve"
                && item.label.contains("Hotspot region 1")
        }));
        assert!(
            !items
                .iter()
                .any(|item| item.location.field == "question/region/r2")
        );

        let loc = Location {
            slide: Some("s1".to_owned()),
            object: None,
            layer: None,
            field: "question/region/r1".to_owned(),
        };
        let outcome = replace_in_target(
            string_mut(&mut course, &loc).expect("region target"),
            "Main",
            "Primary",
            true,
            false,
            100,
        );
        assert_eq!(outcome.replaced, 1);
        assert_eq!(
            course.scenes[0].slides[0]
                .question
                .as_ref()
                .expect("question")
                .regions[0]
                .label,
            "Primary valve"
        );
    }
}
