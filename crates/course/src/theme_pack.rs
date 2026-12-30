//! Theme packs (`docs/spec/theme-pack.md`): the description a pack carries beside its
//! course, and the check that the course part holds only a look.
//!
//! Pure model code. `coursecraft-format` reads and writes the `.cctheme` file.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::{
    Action, Color, Course, Issue, Link, NextRequirement, Object, ObjectKind, PlaceholderKind,
    PlayerSettings, Severity, Slide, SlideTarget, StateExtraKind, TextRun, Trigger,
    builtin_variable_kind, contrast_ratio, parse_color,
};

/// The highest pack description version this build reads and writes.
///
/// Packs whose course part uses nothing CourseCraft 0.22.1 cannot read save as
/// version `1`; packs whose course part uses any version 2 feature save as `2`
/// (see [`required_pack_format_version`]).
pub const PACK_FORMAT_VERSION: u32 = 2;

/// The lowest `format_version` (`1` or `2`) that can represent a theme pack
/// holding `course` without failing to open in CourseCraft 0.22.1.
#[must_use]
pub fn required_pack_format_version(course: &Course) -> u32 {
    course.required_schema_version()
}
/// Most colour variants a pack holds.
pub const MAX_PACK_VARIANTS: usize = 6;
/// Most slide masters and designs, counted together.
pub const MAX_PACK_MASTERS: usize = 100;
/// Most slide templates.
pub const MAX_PACK_TEMPLATES: usize = 100;

const MAX_ID_CHARS: usize = 64;
const MAX_NAME_CHARS: usize = 80;
const MAX_AUTHOR_CHARS: usize = 120;
const MAX_DESCRIPTION_CHARS: usize = 1000;
const MAX_LICENCE_CHARS: usize = 200;
const MAX_CREDITS: usize = 50;
const MAX_CREDIT_CHARS: usize = 200;
const MAX_VERSION_CHARS: usize = 40;

/// What `theme.json` says about a pack. Unknown fields are ignored on reading.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackDescription {
    pub format_version: u32,
    /// Stable id, made when the pack is created: ASCII letters, digits and `-`.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub licence: String,
    #[serde(default)]
    pub credits: Vec<String>,
    /// Colour variants besides the pack's own theme, which is shown first and not
    /// repeated here.
    #[serde(default)]
    pub variants: Vec<PackVariant>,
    /// Version of the app that wrote the pack.
    #[serde(default)]
    pub made_with: String,
}

/// One colour variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackVariant {
    pub name: String,
    pub colors: PackColors,
}

/// The theme colours of a variant: colours only, no fonts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackColors {
    pub accent: Color,
    pub background: Color,
    pub text: Color,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_2: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_2: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_2: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_3: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_4: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_5: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_6: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visited_link: Option<Color>,
}

impl PackColors {
    fn all(&self) -> impl Iterator<Item = &Color> {
        [&self.accent, &self.background, &self.text]
            .into_iter()
            .chain(
                [
                    &self.text_2,
                    &self.background_2,
                    &self.accent_2,
                    &self.accent_3,
                    &self.accent_4,
                    &self.accent_5,
                    &self.accent_6,
                    &self.link,
                    &self.visited_link,
                ]
                .into_iter()
                .flatten(),
            )
    }
}

/// A character that can hide or reorder text on screen.
fn is_unclean(c: char, multiline: bool) -> bool {
    (c.is_control() && !(multiline && c == '\n'))
        || matches!(
            c,
            '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        )
}

/// Whether `url`, from someone else's file, shows plainly where it leads: a link the player
/// may open, in printable ASCII only (other letters come percent-encoded or as punycode), and
/// with no user name before the host, which could pass for the host.
#[must_use]
pub fn is_plain_link_url(url: &str) -> bool {
    // Browsers read a backslash as a slash, so the host could end before it seems to.
    let plain = |b: u8| b.is_ascii_graphic() && b != b'\\';
    if !crate::is_valid_link_url(url) || !url.bytes().all(plain) {
        return false;
    }
    let Some((_, after)) = url.split_once("://") else {
        return true;
    };
    let host = after.split(['/', '?', '#']).next().unwrap_or_default();
    // A name or number, and a port: no user name, no percent-encoding.
    let in_host = |b: u8| b.is_ascii_alphanumeric() || b".-_:[]".contains(&b);
    !host.is_empty() && host.bytes().all(in_host)
}

/// `text` from someone else's file, for a message: every character that can hide or reorder
/// text, or steer a terminal, becomes `\u{fffd}`.
#[must_use]
pub fn shown_plainly(text: &str) -> String {
    text.chars()
        .map(|c| if is_unclean(c, false) { '\u{fffd}' } else { c })
        .collect()
}

impl PackDescription {
    /// Every text field, with its path, longest length and whether it may hold
    /// line breaks.
    fn texts_mut(&mut self) -> Vec<(String, &mut String, usize, bool)> {
        let mut out: Vec<(String, &mut String, usize, bool)> = vec![
            ("/id".to_owned(), &mut self.id, MAX_ID_CHARS, false),
            ("/name".to_owned(), &mut self.name, MAX_NAME_CHARS, false),
            (
                "/author".to_owned(),
                &mut self.author,
                MAX_AUTHOR_CHARS,
                false,
            ),
            (
                "/description".to_owned(),
                &mut self.description,
                MAX_DESCRIPTION_CHARS,
                true,
            ),
            (
                "/licence".to_owned(),
                &mut self.licence,
                MAX_LICENCE_CHARS,
                false,
            ),
            (
                "/made_with".to_owned(),
                &mut self.made_with,
                MAX_VERSION_CHARS,
                false,
            ),
        ];
        for (i, credit) in self.credits.iter_mut().enumerate() {
            out.push((format!("/credits/{i}"), credit, MAX_CREDIT_CHARS, false));
        }
        for (i, variant) in self.variants.iter_mut().enumerate() {
            out.push((
                format!("/variants/{i}/name"),
                &mut variant.name,
                MAX_NAME_CHARS,
                false,
            ));
        }
        out
    }

    /// Remove control and text-direction override characters from every text.
    pub fn clean(&mut self) {
        for (_, text, _, multiline) in self.texts_mut() {
            text.retain(|c| !is_unclean(c, multiline));
        }
    }

    /// What is wrong with the description. All of it is an error.
    #[must_use]
    pub fn problems(&self) -> Vec<Issue> {
        let mut out = Vec::new();
        let mut error = |path: &str, message: String| {
            out.push(problem(
                Severity::Error,
                format!("/theme.json{path}"),
                message,
            ));
        };
        if self.format_version == 0 || self.format_version > PACK_FORMAT_VERSION {
            error(
                "/format_version",
                format!(
                    "unsupported format_version {} (this build reads 1..={PACK_FORMAT_VERSION})",
                    self.format_version
                ),
            );
        }
        if self.credits.len() > MAX_CREDITS {
            error("/credits", format!("at most {MAX_CREDITS} credits"));
            return out;
        }
        if self.variants.len() > MAX_PACK_VARIANTS {
            error(
                "/variants",
                format!("at most {MAX_PACK_VARIANTS} colour variants"),
            );
            return out;
        }
        if self.id.is_empty()
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            error("/id", "the id must be letters, digits and -".to_owned());
        }
        if self.name.trim().is_empty() {
            error("/name", "the name is empty".to_owned());
        }
        for (path, text, max, multiline) in self.clone().texts_mut() {
            if text.chars().count() > max {
                error(&path, format!("longer than {max} characters"));
            }
            if text.chars().any(|c| is_unclean(c, multiline)) {
                error(&path, "holds hidden or control characters".to_owned());
            }
        }
        let mut names = BTreeSet::new();
        for (i, variant) in self.variants.iter().enumerate() {
            let path = format!("/variants/{i}");
            if variant.name.trim().is_empty() {
                error(&path, "the variant has no name".to_owned());
            } else if !names.insert(variant.name.trim().to_lowercase()) {
                error(&path, "two variants have this name".to_owned());
            }
            if variant.colors.all().any(|c| parse_color(c).is_none()) {
                error(&path, "a colour is not a # hex colour".to_owned());
            }
        }
        out
    }
}

fn problem(severity: Severity, path: impl Into<String>, message: impl Into<String>) -> Issue {
    Issue {
        severity,
        path: path.into(),
        message: message.into(),
        font: None,
        objects: Vec::new(),
    }
}

/// Check the course part of a pack. `media` names the pack's media files (without
/// `media/`); `bundled` says whether the app ships the font family `name`.
///
/// Errors make the pack unusable; warnings do not. The description has its own
/// [`PackDescription::problems`].
#[must_use]
pub fn theme_pack_course_issues(
    course: &Course,
    media: &[&str],
    bundled: &dyn Fn(&str) -> bool,
) -> Vec<Issue> {
    let mut out = Vec::new();
    if course.masters.len() > MAX_PACK_MASTERS {
        out.push(problem(
            Severity::Error,
            "/masters",
            format!("a pack holds at most {MAX_PACK_MASTERS} slide masters and designs"),
        ));
    }
    if course.templates.len() > MAX_PACK_TEMPLATES {
        out.push(problem(
            Severity::Error,
            "/templates",
            format!("a pack holds at most {MAX_PACK_TEMPLATES} templates"),
        ));
    }
    if !out.is_empty() {
        return out;
    }
    check_extra_content(course, &mut out);
    if !course.masters.iter().any(|m| m.master.is_none()) {
        out.push(problem(
            Severity::Error,
            "/masters",
            "a pack needs a slide master",
        ));
    }
    for (i, master) in course.masters.iter().enumerate() {
        if let Some(parent_id) = master.master.as_deref()
            && course.layout_parent(master).is_none()
        {
            out.push(problem(
                Severity::Error,
                format!("/masters/{i}/master"),
                format!(
                    "master {:?} has a cyclic or broken parent link {parent_id:?}",
                    master.id
                ),
            ));
        }
    }

    let mut fonts: BTreeSet<String> = BTreeSet::new();
    for issue in course.validate() {
        // A pack has no slides by design. Fonts are reported once, below.
        if let Some(family) = issue.font {
            fonts.insert(family);
        } else if !(issue.path == "/scenes" && course.scenes.is_empty()) {
            out.push(issue);
        }
    }

    check_look_only(course, &mut out);
    check_media(course, media, &mut out);
    check_designs(course, &mut out);
    check_contrast(course, &mut out);

    fonts.extend(
        crate::used_font_weights(course)
            .into_iter()
            .map(|(family, _, _)| family),
    );
    let mut seen = BTreeSet::new();
    for family in fonts {
        let family = family.trim();
        if !family.is_empty()
            && seen.insert(family.to_lowercase())
            && !course.has_font_family(family)
            && !bundled(family)
        {
            out.push(problem(
                Severity::Warning,
                "/fonts",
                format!("font {family:?} is not in the pack and is not bundled with the app"),
            ));
        }
    }
    out
}

/// Course content that has no place in a pack.
fn check_extra_content(course: &Course, out: &mut Vec<Issue>) {
    // Every field is named, so a new one has to be decided here.
    let Course {
        schema_version: _,
        id: _,
        title: _,
        slide_size: _,
        variables,
        scenes,
        masters: _,
        templates: _,
        feedback_layouts,
        components,
        banks,
        start_slide,
        quiz,
        quizzes,
        question_defaults,
        tracking,
        player,
        menu,
        theme: _,
        language: _,
        strings,
        fonts: _,
        background_audio,
        text_styles: _,
        resources,
        glossary,
        editor,
        build_id,
        comments,
        languages,
        shown,
        accepted_checks: _,
    } = course;
    let extra = [
        ("scenes", !scenes.is_empty()),
        ("variables", !variables.is_empty()),
        ("banks", !banks.is_empty()),
        ("feedback_layouts", feedback_layouts.is_some()),
        ("components", !components.is_empty()),
        ("start_slide", start_slide.is_some()),
        ("quiz", quiz.is_some()),
        ("quizzes", !quizzes.is_empty()),
        ("question_defaults", !question_defaults.is_default()),
        ("tracking", !tracking.is_default()),
        ("player", *player != PlayerSettings::default()),
        ("menu", menu.is_some()),
        ("strings", !strings.is_empty()),
        ("background_audio", background_audio.is_some()),
        ("resources", !resources.is_empty()),
        ("glossary", !glossary.is_empty()),
        ("editor", !editor.is_default()),
        ("build_id", build_id.is_some()),
        ("comments", !comments.is_empty()),
        ("languages", !languages.is_empty()),
        ("shown", shown.is_some()),
    ];
    for (name, present) in extra {
        if present {
            out.push(problem(
                Severity::Error,
                format!("/{name}"),
                format!("a pack is look only and cannot hold {name}"),
            ));
        }
    }
}

/// No triggers on masters; no scripts, web objects or outside addresses anywhere.
fn check_look_only(course: &Course, out: &mut Vec<Issue>) {
    for (i, master) in course.masters.iter().enumerate() {
        if !master.triggers.is_empty() || master.layers.iter().any(|l| !l.triggers.is_empty()) {
            out.push(problem(
                Severity::Error,
                format!("/masters/{i}"),
                "a slide master or design in a pack cannot have triggers",
            ));
        }
    }
    let slides: [(&str, &[Slide]); 2] = [
        ("masters", &course.masters),
        ("templates", &course.templates),
    ];
    for (list, slides) in slides {
        for (i, slide) in slides.iter().enumerate() {
            let path = format!("/{list}/{i}");
            match serde_json::to_value(slide) {
                Ok(value) => {
                    let mut found = BTreeSet::new();
                    walk(&value, &mut found);
                    out.extend(
                        found
                            .into_iter()
                            .map(|what| problem(Severity::Error, path.clone(), what)),
                    );
                }
                Err(e) => out.push(problem(Severity::Error, path, e.to_string())),
            }
        }
    }
    for (i, template) in course.templates.iter().enumerate() {
        check_template_content(course, i, template, out);
    }
    // Every media reference of any kind, whatever key it is stored under.
    let mut remote = BTreeSet::new();
    crate::visit_course_media(course, crate::MediaScope::AllIncludingTemplates, &mut |r| {
        if is_outside(r.src) {
            remote.insert(r.src.to_owned());
        }
    });
    out.extend(remote.into_iter().map(|src| {
        problem(
            Severity::Error,
            "/media",
            format!("a pack cannot use an outside address: {src:?}"),
        )
    }));
}

/// Check one template's triggers, slide links, and player rules: in-slide actions and
/// plain next/previous/last-visited navigation are allowed; course-ending, quiz-wide, and
/// dangling targets are errors.
fn check_template_content(course: &Course, index: usize, template: &Slide, out: &mut Vec<Issue>) {
    let base = format!("/templates/{index}");
    if let Some(overrides) = &template.player
        && let Some(NextRequirement::Variable { name }) = &overrides.next_requires
        && builtin_variable_kind(name).is_none()
    {
        out.push(problem(
            Severity::Error,
            format!("{base}/player/next_requires"),
            format!(
                "template next_requires names variable {name:?}, which does not exist in a pack"
            ),
        ));
    }
    for name in template
        .lock_conditions()
        .flat_map(crate::Condition::variables)
        .filter(|name| {
            builtin_variable_kind(name).is_none()
                && !crate::is_timer_remaining_variable_on(template, name)
        })
    {
        out.push(problem(
            Severity::Error,
            format!("{base}/player"),
            format!("template locks a player button by variable {name:?}, which does not exist in a pack"),
        ));
    }
    for (oi, obj) in template.objects.iter().enumerate() {
        check_template_object_links(obj, &format!("{base}/objects/{oi}"), out);
    }
    for (li, layer) in template.layers.iter().enumerate() {
        for (oi, obj) in layer.objects.iter().enumerate() {
            check_template_object_links(obj, &format!("{base}/layers/{li}/objects/{oi}"), out);
        }
    }
    for (ti, trigger) in template.triggers.iter().enumerate() {
        check_template_trigger(
            course,
            template,
            None,
            trigger,
            &format!("{base}/triggers/{ti}"),
            out,
        );
    }
    for (li, layer) in template.layers.iter().enumerate() {
        for (ti, trigger) in layer.triggers.iter().enumerate() {
            check_template_trigger(
                course,
                template,
                Some(layer.id.as_str()),
                trigger,
                &format!("{base}/layers/{li}/triggers/{ti}"),
                out,
            );
        }
    }
}

fn check_template_runs_links(runs: &[TextRun], path: &str, out: &mut Vec<Issue>) {
    for run in runs {
        if let Some(Link::Slide { slide }) = &run.link {
            out.push(problem(
                Severity::Error,
                path,
                format!("template links to slide {slide:?}, which does not exist in a pack"),
            ));
        }
    }
}

fn check_template_object_links(obj: &Object, path: &str, out: &mut Vec<Issue>) {
    match &obj.kind {
        ObjectKind::Text { runs, .. } | ObjectKind::Marker { runs, .. } => {
            check_template_runs_links(runs, path, out);
        }
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => check_template_runs_links(&shape_text.runs, path, out),
        ObjectKind::Path { path: p } => {
            if let Some(shape_text) = &p.text {
                check_template_runs_links(&shape_text.runs, path, out);
            }
        }
        ObjectKind::Table { rows, .. } => {
            for row in rows {
                for cell in &row.cells {
                    check_template_runs_links(&cell.runs, path, out);
                }
            }
        }
        _ => {}
    }
    for state in &obj.states {
        if let Some(runs) = &state.runs {
            check_template_runs_links(runs, path, out);
        }
        for extra in &state.extras {
            match &extra.kind {
                StateExtraKind::Text { runs, .. } => check_template_runs_links(runs, path, out),
                StateExtraKind::Shape {
                    text: Some(shape_text),
                    ..
                } => check_template_runs_links(&shape_text.runs, path, out),
                StateExtraKind::Path { path: p } => {
                    if let Some(shape_text) = &p.text {
                        check_template_runs_links(&shape_text.runs, path, out);
                    }
                }
                _ => {}
            }
        }
    }
}

fn check_template_trigger(
    course: &Course,
    template: &Slide,
    owner_layer: Option<&str>,
    trigger: &Trigger,
    path: &str,
    out: &mut Vec<Issue>,
) {
    match &trigger.action {
        // Already reported by `walk` with their specific messages.
        Action::RunJavaScript { .. } | Action::OpenUrl { .. } => return,
        Action::CompleteCourse { .. }
        | Action::ExitCourse
        | Action::RestartCourse { .. }
        | Action::SubmitResults
        | Action::RetryQuiz
        | Action::ReviewQuiz
        | Action::ExitReview => {
            out.push(problem(
                Severity::Error,
                path,
                "a template in a pack cannot end or reset the course or submit quiz results",
            ));
            return;
        }
        Action::JumpToSlide {
            target: SlideTarget::Id(id),
        } => {
            out.push(problem(
                Severity::Error,
                path,
                format!("template trigger jumps to slide {id:?}, which does not exist in a pack"),
            ));
            return;
        }
        Action::JumpToSlide {
            target: SlideTarget::Scene(id),
        } => {
            out.push(problem(
                Severity::Error,
                path,
                format!("template trigger jumps to scene {id:?}, which does not exist in a pack"),
            ));
            return;
        }
        Action::LightboxSlide { slide } => {
            out.push(problem(
                Severity::Error,
                path,
                format!(
                    "template trigger opens slide {slide:?} in a lightbox, which does not exist in a pack"
                ),
            ));
            return;
        }
        Action::OpenFile { resource, .. } => {
            out.push(problem(
                Severity::Error,
                path,
                format!(
                    "template trigger opens resource {resource:?}, which does not exist in a pack"
                ),
            ));
            return;
        }
        Action::SetVariable { variable, .. } => {
            out.push(problem(
                Severity::Error,
                path,
                format!(
                    "template trigger sets variable {variable:?}, which does not exist in a pack"
                ),
            ));
            return;
        }
        Action::JumpToSlide {
            target: SlideTarget::Next | SlideTarget::Previous | SlideTarget::LastVisited,
        }
        | Action::ShowLayer { .. }
        | Action::HideLayer { .. }
        | Action::ChangeState { .. }
        | Action::PlayMedia { .. }
        | Action::PauseMedia { .. }
        | Action::ToggleMedia { .. }
        | Action::StopMedia { .. }
        | Action::MoveOnPath { .. }
        | Action::MoveToStart { .. }
        | Action::Emphasize { .. }
        | Action::PauseTimeline { .. }
        | Action::ResumeTimeline { .. }
        | Action::SeekTimeline { .. }
        | Action::StopAllMedia
        | Action::SetFocus { .. }
        | Action::ResetObjectStates
        | Action::SubmitQuestion
        | Action::PrintSlide
        | Action::PrintResults
        | Action::CloseLightbox
        | Action::StartTimer { .. }
        | Action::PauseTimer { .. }
        | Action::ResetTimer { .. } => {}
    }
    if let Some(issue) = course.validate_trigger_errors(template, owner_layer, trigger, false) {
        out.push(problem(Severity::Error, path, issue.message));
    }
}

/// A media path cannot hold `:`, so anything with a scheme is outside the pack.
fn is_outside(src: &str) -> bool {
    src.contains(':') || src.starts_with("//")
}

/// Find scripts, web content and addresses in one serialised slide. The depth is
/// that of a course that was read, which the reader bounds.
fn walk(value: &Json, found: &mut BTreeSet<&'static str>) {
    match value {
        Json::Array(items) => items.iter().for_each(|item| walk(item, found)),
        Json::Object(map) => {
            let text = |key: &str| map.get(key).and_then(Json::as_str);
            match text("action") {
                Some("run_javascript") => {
                    found.insert("a pack cannot run scripts");
                }
                Some("open_url") => {
                    found.insert("a pack cannot open web addresses");
                }
                _ => {}
            }
            if text("type") == Some("web") {
                found.insert("a pack cannot hold web objects");
            }
            if text("url").is_some_and(|url| !url.is_empty()) {
                found.insert("a pack cannot hold links to web addresses");
            }
            if ["src", "poster", "captions"]
                .into_iter()
                .any(|key| text(key).is_some_and(is_outside))
            {
                found.insert("a pack cannot use an outside address");
            }
            map.values().for_each(|item| walk(item, found));
        }
        _ => {}
    }
}

fn check_media(course: &Course, media: &[&str], out: &mut Vec<Issue>) {
    let (files, _) = crate::referenced_media_keys(course);
    let held: BTreeSet<&str> = media.iter().copied().collect();
    for key in &files {
        if !held.contains(key.as_str()) {
            out.push(problem(
                Severity::Error,
                format!("/media/{key}"),
                "the course uses this file, but the pack does not hold it",
            ));
        }
    }
    let kept = theme_pack_media_keys(course);
    for name in held {
        if !kept.contains(name) {
            out.push(problem(
                Severity::Warning,
                format!("/media/{name}"),
                "nothing uses this file",
            ));
        }
    }
}

/// The media names a pack keeps: what the course uses, and the licence and
/// transcript files that travel with it.
#[must_use]
pub fn theme_pack_media_keys(course: &Course) -> BTreeSet<String> {
    let (mut keys, _) = crate::referenced_media_keys(course);
    keys.extend(crate::font_licence_keys(course));
    keys.extend(crate::transcript_sidecar_keys(course));
    keys
}

fn check_designs(course: &Course, out: &mut Vec<Issue>) {
    let mut names: BTreeMap<(&str, String), usize> = BTreeMap::new();
    for (i, master) in course.masters.iter().enumerate() {
        let Some(parent) = course.layout_parent(master) else {
            continue;
        };
        let name = master.title.trim().to_lowercase();
        if names.insert((parent.id.as_str(), name), i).is_some() {
            out.push(problem(
                Severity::Error,
                format!("/masters/{i}/title"),
                format!(
                    "two designs of one slide master are named {:?}",
                    master.title
                ),
            ));
        }
        // The built-in quote design, in any look, is a quotation and a name by intent.
        if crate::builtin_design_key(&master.id) != Some("quote")
            && !course
                .design_places(&master.id)
                .iter()
                .any(|p| p.placeholder == Some(PlaceholderKind::Title))
        {
            out.push(problem(
                Severity::Warning,
                format!("/masters/{i}"),
                format!("the design {:?} has no title place", master.title),
            ));
        }
    }
}

/// Theme and variant text against its background.
fn check_contrast_pair(path: &str, text: &Color, background: &Color, out: &mut Vec<Issue>) {
    let (Some(text), Some(background), Some(white)) = (
        parse_color(text),
        parse_color(background),
        parse_color(&Color("#FFFFFF".to_owned())),
    ) else {
        return;
    };
    let background = background.over(white);
    if !crate::contrast_passes(contrast_ratio(text.over(background), background), false) {
        out.push(problem(
            Severity::Warning,
            path,
            "text is hard to read on the background",
        ));
    }
}

fn check_contrast(course: &Course, out: &mut Vec<Issue>) {
    check_contrast_pair("/theme", &course.theme.text, &course.theme.background, out);
}

/// Contrast of each variant's text on its background.
#[must_use]
pub fn pack_variant_issues(description: &PackDescription) -> Vec<Issue> {
    let mut out = Vec::new();
    for (i, variant) in description
        .variants
        .iter()
        .take(MAX_PACK_VARIANTS)
        .enumerate()
    {
        check_contrast_pair(
            &format!("/theme.json/variants/{i}"),
            &variant.colors.text,
            &variant.colors.background,
            &mut out,
        );
    }
    out
}
