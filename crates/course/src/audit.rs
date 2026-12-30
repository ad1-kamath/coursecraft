//! Automated accessibility checks.
//!
//! This module measures only what a tool can measure: names, sizes, captions,
//! focus order and text contrast against a background it can resolve. It says
//! nothing about whether a course is accessible; the manual checks in
//! [`MANUAL_CHECKS`] are always part of the report.
//!
//! Findings are in play order: course-wide findings first, then each slide in
//! play order, then each object on the base layer and every layer bottom to top.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::{
    Action, Align, Baseline, Color, Course, Event, Object, ObjectKind, Rect, ShapeKind, Slide,
    TextDirection, TextStyle, Theme, TimelineTarget, Trigger, VAlign,
};

/// How serious an audit finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditSeverity {
    Error,
    Warning,
    Note,
}

/// One automated finding. `check` is a stable id; `criterion` names the WCAG
/// success criterion or `"Best practice"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuditFinding {
    pub severity: AuditSeverity,
    pub check: &'static str,
    pub criterion: &'static str,
    pub slide: Option<String>,
    pub object: Option<String>,
    /// Object ids an off-slide note lists (empty for every other finding).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<String>,
    pub message: String,
    pub fix: String,
}

/// The automated findings plus the checks only a person can do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuditReport {
    pub findings: Vec<AuditFinding>,
    pub accepted: Vec<AuditFinding>,
    pub manual_checks: &'static [&'static str],
}

/// Things this tool cannot judge, always reported with the findings.
pub const MANUAL_CHECKS: &[&str] = &[
    "Check that the reading order makes sense when the slide is read aloud.",
    "Check that alt text and descriptions say what matters on each slide.",
    "Check that captions are accurate and include important sounds.",
    "Check that nothing relies on colour alone.",
    "Check that instructions do not rely on shape or position alone.",
    "Check that timed content can be paused or extended.",
    "Do a real screen reader and keyboard pass before publishing.",
];

const COURSE_TITLE: &str = "WCAG 2.4.2";
const SLIDE_TITLE: &str = "WCAG 2.4.2";
const ALT_TEXT: &str = "WCAG 1.1.1";
const CONTROL_NAME: &str = "WCAG 4.1.2";
const CONTRAST: &str = "WCAG 1.4.3";
const TEXT_SIZE: &str = "Best practice";
const TARGET_SIZE: &str = "WCAG 2.5.8 (WCAG 2.2)";
const VIDEO_CAPTIONS: &str = "WCAG 1.2.2";
const AUDIO_CAPTIONS: &str = "WCAG 1.2.1";
const AUTOPLAY_CONTROL: &str = "WCAG 1.4.2";
const FOCUS_ORDER: &str = "WCAG 2.4.3";
const DECORATIVE_INTERACTIVE: &str = "WCAG 4.1.2";
const HOTSPOT_ALTERNATIVE: &str = "WCAG 1.1.1 / 2.1.1";
const TIMED_ADVANCE: &str = "WCAG 2.2.1";
const DOUBLE_CLICK_KEYBOARD: &str = "2.1.1 Keyboard";
const PHONE_LAYOUT: &str = "Best practice";
/// The width of the phone the checker looks at, as in the preview.
const CHECKED_PHONE: f32 = 390.0;

/// Minimum slide-pixel size for body text (12 pt).
pub const MIN_TEXT_PX: f32 = 16.0;
/// Minimum slide-pixel size for keyboard and pointer targets.
pub const MIN_TARGET_PX: f32 = 24.0;
/// WCAG large text starts at 18 pt (24 px).
pub const LARGE_TEXT_PX: f32 = 24.0;
/// WCAG large bold text starts at 14 pt (about 18.66 px).
pub const LARGE_BOLD_PX: f32 = 18.66;
/// WCAG AA minimum for body text.
pub const NORMAL_CONTRAST: f64 = 4.5;
/// WCAG AA minimum for large text.
pub const LARGE_CONTRAST: f64 = 3.0;

/// Ratios this close are treated as equal, so a true 4.5:1 pair passes despite
/// floating-point rounding.
const CONTRAST_EPSILON: f64 = 1e-4;

const DEFAULT_TEXT: Rgba = Rgba {
    r: 0x1F,
    g: 0x1F,
    b: 0x1F,
    a: 255,
};
/// Dark ink colour (`#1F1F1F`) used for button labels on light fills.
pub const BUTTON_DARK_INK: Rgba = DEFAULT_TEXT;
pub(crate) const WHITE: Rgba = Rgba {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};
const DEFAULT_BUTTON: Rgba = Rgba {
    r: 0x2F,
    g: 0x6F,
    b: 0xEB,
    a: 255,
};

impl Course {
    /// Run the automated accessibility checks. Never panics, including on
    /// non-finite frames and sizes.
    #[must_use]
    pub fn audit(&self) -> AuditReport {
        let course = at_start(self);
        let mut audit = Audit::new(&course);
        audit.run();
        if self.accepted_checks.is_empty() {
            return AuditReport {
                findings: audit.findings,
                accepted: Vec::new(),
                manual_checks: MANUAL_CHECKS,
            };
        }
        let lookup = crate::accepted_checks::accepted_lookup(&self.accepted_checks);
        let mut findings = Vec::new();
        let mut accepted = Vec::new();
        for finding in audit.findings {
            if crate::accepted_checks::is_finding_in_accepted(self, &finding, &lookup) {
                accepted.push(finding);
            } else {
                findings.push(finding);
            }
        }
        AuditReport {
            findings,
            accepted,
            manual_checks: MANUAL_CHECKS,
        }
    }
}

/// The interactive groups of a slide and its layers that start hidden. Such a group has one
/// state for all its members, whatever each member's own start state says.
pub(crate) fn hidden_groups(slide: &Slide) -> BTreeSet<String> {
    slide
        .groups
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| &layer.groups))
        .filter(|group| group.interactive && slide.group_start_state(group) == "hidden")
        .map(|group| group.id.clone())
        .collect()
}

pub(crate) fn in_groups(object: &Object, groups: &BTreeSet<String>) -> bool {
    object.group.as_ref().is_some_and(|id| groups.contains(id))
}

/// The course as the learner first meets it: every member of an interactive group that starts
/// hidden starts hidden itself, so a check needs to look only at the object. Copied only when
/// there is such a group.
pub(crate) fn at_start(course: &Course) -> Cow<'_, Course> {
    let any = course
        .slides()
        .chain(&course.masters)
        .chain(course.banks.iter().flat_map(|bank| &bank.slides))
        .any(|slide| !hidden_groups(slide).is_empty());
    if !any {
        return Cow::Borrowed(course);
    }
    let mut course = course.clone();
    let slides = course
        .scenes
        .iter_mut()
        .flat_map(|scene| &mut scene.slides)
        .chain(&mut course.masters)
        .chain(course.banks.iter_mut().flat_map(|bank| &mut bank.slides));
    for slide in slides {
        let hidden = hidden_groups(slide);
        for object in slide
            .objects
            .iter_mut()
            .chain(slide.layers.iter_mut().flat_map(|l| &mut l.objects))
        {
            if in_groups(object, &hidden) {
                object.initial_state = "hidden".to_owned();
            }
        }
    }
    Cow::Owned(course)
}

/// What a measured text colour belongs to: an object, or a part of the question a slide draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum UsePart {
    Object,
    Prompt,
    Answer,
}

/// Text on a background whose colour is known.
#[derive(Clone)]
pub(crate) struct ContrastUse {
    pub(crate) slide: String,
    pub(crate) object: Option<String>,
    pub(crate) part: UsePart,
    /// The colour as written, before it is drawn over `background`.
    pub(crate) text: Rgba,
    pub(crate) background: Rgba,
    pub(crate) minimum: f64,
}

pub(crate) struct Audit<'a> {
    course: &'a Course,
    findings: Vec<AuditFinding>,
    /// Every text measured, readable or not.
    pub(crate) uses: Vec<ContrastUse>,
    /// Question parts drawn, at least once, over a background that cannot be measured.
    pub(crate) unknown_question_parts: BTreeSet<(String, UsePart)>,
    /// Objects (slide id, object id) whose text has, or can get, a background other than the
    /// one measured. The check still reports what the slide shows first; nothing may be
    /// changed on the strength of it.
    pub(crate) unsure_objects: BTreeSet<(String, String)>,
}

impl<'a> Audit<'a> {
    pub(crate) fn new(course: &'a Course) -> Self {
        Self {
            course,
            findings: Vec::new(),
            uses: Vec::new(),
            unknown_question_parts: BTreeSet::new(),
            unsure_objects: BTreeSet::new(),
        }
    }
}

impl Audit<'_> {
    pub(crate) fn run(&mut self) {
        if self.course.title.trim().is_empty() {
            self.push(
                AuditSeverity::Error,
                "course-title",
                COURSE_TITLE,
                None,
                None,
                "The course title is empty.",
                "Write a title that names the course.",
            );
        }
        self.check_theme_contrast();
        for slide in self.course.slides() {
            self.check_slide(slide);
        }
        for master in &self.course.masters {
            self.check_slide(master);
        }
        for bank in &self.course.banks {
            for slide in &bank.slides {
                self.check_slide(slide);
            }
        }
        self.disambiguate_duplicate_findings();
    }

    /// When two findings share the same check, slide, object(s), and message
    /// (for example two identical small-text runs in one text box), append
    /// ` (1 of N)` .. ` (N of N)` so each finding can be accepted and undone
    /// independently.
    fn disambiguate_duplicate_findings(&mut self) {
        use std::collections::HashMap;
        type FindingKey<'a> = (
            &'static str,
            Option<&'a str>,
            Option<&'a str>,
            &'a [String],
            &'a str,
        );
        let mut groups: HashMap<FindingKey<'_>, Vec<usize>> = HashMap::new();
        for (index, finding) in self.findings.iter().enumerate() {
            groups
                .entry((
                    finding.check,
                    finding.slide.as_deref(),
                    finding.object.as_deref(),
                    finding.objects.as_slice(),
                    finding.message.as_str(),
                ))
                .or_default()
                .push(index);
        }
        let updates: Vec<(usize, usize, usize)> = groups
            .into_values()
            .filter(|indices| indices.len() > 1)
            .flat_map(|indices| {
                let total = indices.len();
                indices
                    .into_iter()
                    .enumerate()
                    .map(move |(pos, idx)| (idx, pos.saturating_add(1), total))
            })
            .collect();
        for (idx, pos, total) in updates {
            if let Some(finding) = self.findings.get_mut(idx) {
                finding.message.push_str(&format!(" ({pos} of {total})"));
            }
        }
    }

    /// Course-wide contrast checks for the theme's second text/background pair
    /// and its link colours. A slot is checked once it is explicitly set; the
    /// other half of the secondary pair falls back to its derived value.
    fn check_theme_contrast(&mut self) {
        use crate::ThemeColorSlot as Slot;
        let theme = self.course.theme.clone();
        let background = parse_color(&theme.background).unwrap_or(WHITE);
        if theme.slot(Slot::Text2).is_some() || theme.slot(Slot::Background2).is_some() {
            let foreground =
                parse_color(&theme.effective_slot(Slot::Text2)).unwrap_or(DEFAULT_TEXT);
            let backdrop = parse_color(&theme.effective_slot(Slot::Background2)).unwrap_or(WHITE);
            self.push_theme_contrast(
                "Secondary text",
                foreground.over(backdrop),
                backdrop,
                "Set a secondary text colour and secondary background colour that contrast at least 4.5:1.",
            );
        }
        if let Some(link) = theme.slot(Slot::Link) {
            let foreground = parse_color(link).unwrap_or(DEFAULT_BUTTON).over(background);
            self.push_theme_contrast(
                "Link",
                foreground,
                background,
                "Set a link colour that contrasts at least 4.5:1 with the theme background.",
            );
        }
        if let Some(visited) = theme.slot(Slot::VisitedLink) {
            let foreground = parse_color(visited)
                .unwrap_or(DEFAULT_TEXT)
                .over(background);
            self.push_theme_contrast(
                "Visited link",
                foreground,
                background,
                "Set a visited link colour that contrasts at least 4.5:1 with the theme background.",
            );
        }
    }

    fn push_theme_contrast(
        &mut self,
        subject: &str,
        foreground: Rgba,
        background: Rgba,
        fix: &'static str,
    ) {
        let ratio = contrast_ratio(foreground, background);
        if ratio + CONTRAST_EPSILON >= NORMAL_CONTRAST {
            return;
        }
        self.push(
            AuditSeverity::Error,
            "contrast",
            CONTRAST,
            None,
            None,
            format!(
                "{subject} colour has {ratio:.1}:1 contrast against its background; {NORMAL_CONTRAST:.1}:1 is the minimum here."
            ),
            fix,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        severity: AuditSeverity,
        check: &'static str,
        criterion: &'static str,
        slide: Option<&Slide>,
        object: Option<&Object>,
        message: impl Into<String>,
        fix: impl Into<String>,
    ) {
        self.push_finding(
            severity,
            check,
            criterion,
            slide,
            object.map(|o| o.id.clone()),
            Vec::new(),
            message,
            fix,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn push_finding(
        &mut self,
        severity: AuditSeverity,
        check: &'static str,
        criterion: &'static str,
        slide: Option<&Slide>,
        object: Option<String>,
        objects: Vec<String>,
        message: impl Into<String>,
        fix: impl Into<String>,
    ) {
        let mut message = message.into();
        if let Some(slide) = slide
            && self.course.master(&slide.id).is_some()
        {
            message = format!("Master {:?}: {message}", slide.title);
        }
        self.findings.push(AuditFinding {
            severity,
            check,
            criterion,
            slide: slide.map(|s| s.id.clone()),
            object,
            objects,
            message,
            fix: fix.into(),
        });
    }

    fn check_slide(&mut self, slide: &Slide) {
        if slide.title.trim().is_empty() {
            self.push(
                AuditSeverity::Error,
                "slide-title",
                SLIDE_TITLE,
                Some(slide),
                None,
                "The slide title is empty.",
                "Write a title that describes the slide.",
            );
        }
        let is_master = self.course.master(&slide.id).is_some();
        let masters = master_graphics(self.course, slide);
        for (index, object) in slide.objects.iter().enumerate() {
            let mut below = masters.clone();
            below.extend(slide.objects.iter().take(index));
            let first_use = self.uses.len();
            self.check_object(slide, object, &below);
            if is_master {
                self.measure_on_users(slide, index, object, first_use);
            }
        }
        for layer in &slide.layers {
            for (index, object) in layer.objects.iter().enumerate() {
                let mut below = masters.clone();
                below.extend(
                    slide
                        .objects
                        .iter()
                        .filter(|o| !layer.hides_base_object(&o.id)),
                );
                let own = below.len();
                below.extend(layer.objects.iter().take(index));
                let first_use = self.uses.len();
                self.check_object(slide, object, &below);
                // A dialog dims the slide under it by a colour of the player's.
                if self.uses.len() > first_use
                    && layer.presentation == crate::LayerPresentation::Dialog
                    && !has_opaque_ground(object, &self.course.theme)
                    && Frame::from_rect(&object.frame).is_none_or(|frame| {
                        !below
                            .iter()
                            .skip(own)
                            .any(|o| opaque_cover(o, frame).is_some())
                    })
                {
                    self.mark_unsure(slide, object);
                }
            }
        }
        self.check_question_text(slide);
        self.check_hotspot_alternative(slide);
        self.check_interactive_groups(slide);
        self.check_focus_order(slide);
        self.check_timed_advance(slide);
        self.check_double_click_keyboard(slide);
        self.check_phone_layout(slide);
        self.check_phone_videos(slide);
        let off = crate::off_slide_unreachable_objects(self.course, slide);
        if !off.is_empty() {
            let ids: Vec<String> = off.iter().map(|object| object.id.clone()).collect();
            let object = if ids.len() == 1 {
                ids.first().cloned()
            } else {
                None
            };
            let message = crate::off_slide_summary(&off);
            self.push_finding(
                AuditSeverity::Note,
                "off-slide-objects",
                "2.4.3",
                Some(slide),
                object,
                ids,
                message,
                "Move the object onto the slide, hide it in the editor, or remove it if it is a draft.",
            );
        }
    }

    fn mark_unsure(&mut self, slide: &Slide, object: &Object) {
        self.unsure_objects
            .insert((slide.id.clone(), object.id.clone()));
    }

    /// Mark text that starts hidden, or that lies over something hidden at first: when it
    /// shows, its background can be another one. Text on its own opaque fill never changes
    /// background. Call it only for an object whose text was measured.
    fn note_hidden_ground(&mut self, slide: &Slide, object: &Object, below: &[&Object]) {
        if has_opaque_ground(object, &self.course.theme) {
            return;
        }
        let hidden = object.start_state() == "hidden"
            || Frame::from_rect(&object.frame).is_some_and(|frame| hidden_behind(frame, below));
        if hidden {
            self.mark_unsure(slide, object);
        }
    }

    /// Measure the text of a master's object, recorded from `first_use` on, on every slide
    /// that draws the master too: a slide can have its own background. The findings stay
    /// those of the master itself.
    fn measure_on_users(
        &mut self,
        master: &Slide,
        index: usize,
        object: &Object,
        first_use: usize,
    ) {
        let course = self.course;
        let own: Vec<ContrastUse> = self.uses.get(first_use..).unwrap_or_default().to_vec();
        if own.is_empty() || has_opaque_ground(object, &course.theme) {
            return;
        }
        let Some(frame) = Frame::from_rect(&object.frame) else {
            return;
        };
        let mut grounds: Vec<Rgba> = own.iter().map(|u| u.background).collect();
        let users = course
            .slides()
            .chain(course.banks.iter().flat_map(|bank| &bank.slides));
        for user in users {
            let chain = course.slide_masters(user);
            let Some(at) = chain.iter().position(|m| m.id == master.id) else {
                continue;
            };
            let below: Vec<&Object> = chain
                .iter()
                .take(at)
                .flat_map(|m| &m.objects)
                .chain(master.objects.iter().take(index))
                .filter(|o| !o.is_placeholder())
                .collect();
            let ground = match measure_background(course, user, frame, &below) {
                Background::Known(behind) => {
                    object_fill(object, &course.theme).map_or(behind, |fill| fill.over(behind))
                }
                Background::Unknown => {
                    self.mark_unsure(master, object);
                    return;
                }
            };
            if grounds.contains(&ground) {
                continue;
            }
            grounds.push(ground);
            self.uses.extend(own.iter().map(|u| ContrastUse {
                background: ground,
                ..u.clone()
            }));
        }
    }

    /// Where the phone layout is on: slides that cannot use it, and text that stays small.
    fn check_phone_layout(&mut self, slide: &Slide) {
        if !crate::phone_column_wanted(self.course, slide)
            || self.course.master(&slide.id).is_some()
        {
            return;
        }
        let orders = crate::phone_bad_orders(slide);
        if !orders.is_empty() {
            self.push_phone_finding(
                (AuditSeverity::Note, "phone-order"),
                slide,
                orders,
                "The place of an object in the phone's column is not between 1 and 999.",
                "Give it a place from 1 on, or none.",
            );
        }
        if let Some(why) = crate::phone_fallback(self.course, slide) {
            self.push_finding(
                AuditSeverity::Note,
                "phone-layout",
                PHONE_LAYOUT,
                Some(slide),
                None,
                Vec::new(),
                format!("On a phone this slide shows whole, because {}.", why.reason()),
                "Check it in Preview at a phone size, or set Phone layout to Whole slide for this slide.",
            );
            return;
        }
        let way_on = crate::phone_hidden_way_on(self.course, slide);
        if !way_on.is_empty() {
            self.push_phone_finding(
                (AuditSeverity::Warning, "phone-hidden-way-on"),
                slide,
                way_on,
                "On a phone nothing on this slide leads on, because what does is hidden on phones.",
                "Show the object on phones, or show Previous and Next on this slide.",
            );
        }
        let small = crate::phone_small_text(self.course, slide, CHECKED_PHONE);
        if !small.is_empty() {
            self.push_phone_finding(
                (AuditSeverity::Note, "phone-text-size"),
                slide,
                small,
                "On a phone some text on this slide is smaller than 14 points, because it is part of a control or drawn as one block with what is around it.",
                "Move the text apart from what it overlaps, make it larger, or hide the block on phones.",
            );
        }
        let tight = crate::phone_tight_labels(self.course, slide, CHECKED_PHONE);
        if !tight.is_empty() {
            self.push_phone_finding(
                (AuditSeverity::Note, "phone-label-room"),
                slide,
                tight,
                "On a phone a control on this slide gets narrower, and its label may need more lines than it has room for.",
                "Make the control higher or its label shorter.",
            );
        }
    }

    /// Videos hidden on phones that Next waits for. A question several slides draw is
    /// named once.
    fn check_phone_videos(&mut self, slide: &Slide) {
        const CHECK: &str = "phone-hidden-video";
        let course = self.course;
        // A question that is drawn is judged with the settings of the slide that draws it.
        let drawn = course.banks.iter().any(|bank| {
            bank.slides.iter().any(|own| own.id == slide.id)
                && course
                    .slides()
                    .any(|s| s.draw.as_ref().is_some_and(|draw| draw.bank == bank.id))
        });
        if drawn || course.master(&slide.id).is_some() {
            return;
        }
        for (on, videos) in crate::phone_hidden_videos(course, slide) {
            if self
                .findings
                .iter()
                .any(|f| f.check == CHECK && f.slide.as_ref() == Some(&on.id))
            {
                continue;
            }
            self.push_phone_finding(
                (AuditSeverity::Warning, CHECK),
                on,
                videos,
                "On a phone Next stays locked on this slide: it waits until a video is watched, but the video is hidden on phones and nothing starts it.",
                "Show the video on phones, let it start by itself, or change when Next unlocks on this slide.",
            );
        }
    }

    fn push_phone_finding(
        &mut self,
        (severity, check): (AuditSeverity, &'static str),
        slide: &Slide,
        objects: Vec<String>,
        message: &str,
        fix: &str,
    ) {
        let object = match objects.as_slice() {
            [only] => Some(only.clone()),
            _ => None,
        };
        self.push_finding(
            severity,
            check,
            PHONE_LAYOUT,
            Some(slide),
            object,
            objects,
            message,
            fix,
        );
    }

    fn check_double_click_keyboard(&mut self, slide: &Slide) {
        let mut warned = std::collections::BTreeSet::new();
        for trigger in all_triggers(slide) {
            if let Event::DoubleClick { object } = &trigger.when
                && !crate::logic_guard::has_double_click_keyboard_equivalent(
                    slide,
                    object,
                    &trigger.action,
                )
                && warned.insert(object.as_str())
            {
                self.push(
                    AuditSeverity::Warning,
                    "double-click-keyboard",
                    DOUBLE_CLICK_KEYBOARD,
                    Some(slide),
                    slide.object(object).map(|(o, _)| o),
                    "Double-click has no keyboard equivalent; add a click or key trigger too.",
                    "Add a click or key press trigger on the same object so keyboard users can reach it.",
                );
            }
        }
    }

    fn check_timed_advance(&mut self, slide: &Slide) {
        let all_triggers: Vec<&Trigger> = slide
            .triggers
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| layer.triggers.iter()))
            .filter(|t| !t.disabled)
            .collect();

        let has_timeline_pause = slide.triggers.iter().filter(|t| !t.disabled).any(|t| {
            matches!(t.when, Event::Click { .. } | Event::KeyPressed { .. })
                && matches!(
                    t.action,
                    Action::PauseTimeline {
                        timeline: None | Some(TimelineTarget::Slide)
                    }
                )
        }) || slide
            .layers
            .iter()
            .flat_map(|l| l.triggers.iter())
            .filter(|t| !t.disabled)
            .any(|t| {
                matches!(t.when, Event::Click { .. } | Event::KeyPressed { .. })
                    && matches!(
                        t.action,
                        Action::PauseTimeline {
                            timeline: Some(TimelineTarget::Slide)
                        }
                    )
            });

        if slide.duration_ms > 0
            && !has_timeline_pause
            && all_triggers.iter().any(|t| {
                matches!(
                    t.when,
                    Event::TimelineEnds { layer: None }
                        | Event::TimelineReaches { layer: None, .. }
                ) && matches!(
                    t.action,
                    Action::JumpToSlide { .. } | Action::ExitCourse | Action::RestartCourse { .. }
                )
            })
        {
            self.push(
                AuditSeverity::Warning,
                "timed-advance",
                TIMED_ADVANCE,
                Some(slide),
                None,
                "This slide advances automatically when its timeline ends or reaches a cue, without a pause control.",
                "Add a clickable or key-triggered Pause timeline action, or let the learner advance with Next.",
            );
        }

        for trigger in &all_triggers {
            let Event::TimerEnds { timer } = &trigger.when else {
                continue;
            };
            if !matches!(
                trigger.action,
                Action::JumpToSlide { .. }
                    | Action::ExitCourse
                    | Action::RestartCourse { .. }
                    | Action::SubmitQuestion
            ) {
                continue;
            }
            let has_timer_control = all_triggers.iter().any(|other| match &other.action {
                Action::PauseTimer { timer: t } | Action::ResetTimer { timer: t } => t == timer,
                _ => false,
            });
            if !has_timer_control {
                self.push(
                    AuditSeverity::Warning,
                    "timed-advance",
                    TIMED_ADVANCE,
                    Some(slide),
                    None,
                    format!(
                        "Timer {timer:?} advances or submits automatically when it ends without a pause or reset control."
                    ),
                    "Add a Pause timer or Reset timer trigger so learners can extend or stop the countdown.",
                );
            }
        }
    }

    fn check_hotspot_alternative(&mut self, slide: &Slide) {
        let Some(question) = &slide.question else {
            return;
        };
        if question.kind != crate::QuestionKind::Hotspot {
            return;
        }
        let labelled: Vec<&crate::HotspotRegion> = question
            .regions
            .iter()
            .filter(|r| !r.label.trim().is_empty())
            .collect();
        if labelled.is_empty() {
            self.push(
                AuditSeverity::Warning,
                "hotspot-alternative",
                HOTSPOT_ALTERNATIVE,
                Some(slide),
                None,
                "Screen-reader users can't answer this hotspot. Give its areas a screen-reader label.",
                "Add a screen-reader label to each hotspot area, including incorrect ones.",
            );
            return;
        }
        if labelled.iter().all(|r| r.correct) {
            self.push(
                AuditSeverity::Warning,
                "hotspot-alternative",
                HOTSPOT_ALTERNATIVE,
                Some(slide),
                None,
                "Label some incorrect areas too, or the list gives the answer away.",
                "Add at least one incorrect hotspot region with a screen-reader label.",
            );
        }
        let image_frame = question
            .hotspot_image
            .as_deref()
            .and_then(|id| slide.objects.iter().find(|o| o.id == id))
            .and_then(|obj| Frame::from_rect(&obj.frame));
        if let Some(frame) = image_frame {
            for region in &labelled {
                let (cx, cy) = region.center();
                if !cx.is_finite()
                    || !cy.is_finite()
                    || cx < frame.x
                    || cx > frame.x + frame.w
                    || cy < frame.y
                    || cy > frame.y + frame.h
                {
                    self.push(
                        AuditSeverity::Warning,
                        "hotspot-alternative",
                        HOTSPOT_ALTERNATIVE,
                        Some(slide),
                        None,
                        format!(
                            "Hotspot area {:?} has its centre outside the hotspot image.",
                            region.label.trim()
                        ),
                        "Move the hotspot area so its centre lies inside the hotspot image.",
                    );
                }
            }
        }
        for region in &labelled {
            if region.correct {
                continue;
            }
            let (cx, cy) = region.center();
            if question
                .regions
                .iter()
                .any(|other| other.correct && other.contains_point(cx, cy))
            {
                self.push(
                    AuditSeverity::Warning,
                    "hotspot-alternative",
                    HOTSPOT_ALTERNATIVE,
                    Some(slide),
                    None,
                    format!(
                        "Incorrect hotspot area {:?} has its centre inside a correct area, so choosing it would grade as correct.",
                        region.label.trim()
                    ),
                    "Move the incorrect hotspot area so its centre does not overlap a correct area.",
                );
            }
        }
    }

    fn check_object(&mut self, slide: &Slide, object: &Object, below: &[&Object]) {
        // A master placeholder never draws and has no accessibility node.
        if object.is_placeholder() {
            return;
        }
        if object.decorative {
            if needs_keyboard_access(slide, object) {
                self.push(
                    AuditSeverity::Error,
                    "decorative-interactive",
                    DECORATIVE_INTERACTIVE,
                    Some(slide),
                    Some(object),
                    "The object is marked decorative but takes pointer input.",
                    "Remove `decorative` and give the object a label, or stop it taking clicks.",
                );
            }
            return;
        }
        self.check_alt_text(slide, object);
        self.check_control_name(slide, object);
        let first_use = self.uses.len();
        match &object.kind {
            ObjectKind::Text { .. } => self.check_text(slide, object, below),
            ObjectKind::Shape { text: Some(_), .. } => {
                self.check_shape_text(slide, object, below);
            }
            ObjectKind::Button { .. } => self.check_button(slide, object, below),
            ObjectKind::Audio { autoplay, .. } => {
                self.check_audio(slide, object, *autoplay, object.kind.caption_files().next());
            }
            ObjectKind::Video { autoplay, .. } => {
                self.check_video(slide, object, *autoplay, object.kind.caption_files().next());
            }
            ObjectKind::Chart { .. } => self.check_chart(slide, object, below),
            // A path has no text of its own. Its `description` is its only name,
            // and an unnamed path is decorative by default, so there is nothing
            // automated to measure.
            ObjectKind::Path { .. } => {}
            _ => {}
        }
        if self.uses.len() > first_use {
            self.note_hidden_ground(slide, object, below);
        }
        self.check_target_size(slide, object);
    }

    fn check_alt_text(&mut self, slide: &Slide, object: &Object) {
        let ObjectKind::Image { alt, .. } = &object.kind else {
            return;
        };
        if alt.trim().is_empty() && !has_description(object) {
            self.push(
                AuditSeverity::Error,
                "alt-text",
                ALT_TEXT,
                Some(slide),
                Some(object),
                "The image has no alt text.",
                "Add alt text that says what the image shows, or mark it decorative.",
            );
        }
    }

    fn check_control_name(&mut self, slide: &Slide, object: &Object) {
        if is_interactive(slide, object) {
            if !has_label(object) && !has_description(object) {
                self.push(
                    AuditSeverity::Error,
                    "control-name",
                    CONTROL_NAME,
                    Some(slide),
                    Some(object),
                    "The interactive object has no label.",
                    "Add a label or description that names what it does, or mark it decorative.",
                );
            }
            return;
        }
        if matches!(object.kind, ObjectKind::Video { .. }) && !has_description(object) {
            self.push(
                AuditSeverity::Warning,
                "control-name",
                CONTROL_NAME,
                Some(slide),
                Some(object),
                "The video has no description.",
                "Add a description that says what the video shows, or mark it decorative.",
            );
        }
    }

    fn check_interactive_groups(&mut self, slide: &Slide) {
        for group in slide
            .groups
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| layer.groups.iter()))
        {
            if !group.interactive && !has_pointer_trigger(slide, &group.id) {
                continue;
            }
            let has_group_desc = group
                .description
                .as_deref()
                .is_some_and(|d| !d.trim().is_empty());
            let has_group_name = !group.name.trim().is_empty();
            let has_member_label = slide
                .group_members(&group.id)
                .into_iter()
                .any(|member| !member.decorative && (has_label(member) || has_description(member)));
            if !has_group_desc && !has_group_name && !has_member_label {
                self.push(
                    AuditSeverity::Warning,
                    "control-name",
                    CONTROL_NAME,
                    Some(slide),
                    None,
                    format!("Interactive group {:?} has no label.", group.id),
                    "Add a description or name to the group, or give one of its members text or alt text.",
                );
            }
        }
    }

    fn check_text(&mut self, slide: &Slide, object: &Object, below: &[&Object]) {
        let frame = Frame::from_rect(&object.frame);
        for run in resolved_runs(object, &self.course.theme) {
            if run.text.trim().is_empty() {
                continue;
            }
            self.check_text_size(slide, object, &run);
            if let Some(frame) = frame {
                self.check_text_contrast(slide, object, frame, &run, below);
            }
        }
    }

    fn check_text_size(&mut self, slide: &Slide, object: &Object, run: &ResolvedRun<'_>) {
        if run.size < MIN_TEXT_PX {
            self.push(
                AuditSeverity::Warning,
                "text-size",
                TEXT_SIZE,
                Some(slide),
                Some(object),
                format!(
                    "Text {:?} is {:.0} slide px, under 16 px (12 pt).",
                    snippet(run.text),
                    run.size
                ),
                "Raise it to at least 16 slide px. The player may scale text, so treat this as a floor.",
            );
        }
    }

    fn check_text_contrast(
        &mut self,
        slide: &Slide,
        object: &Object,
        frame: Frame,
        run: &ResolvedRun<'_>,
        below: &[&Object],
    ) {
        if frame.w <= 0.0 || frame.h <= 0.0 {
            return;
        }
        let subject = format!("Text {:?}", snippet(run.text));
        let course = self.course;
        self.push_measured(
            slide,
            Some(object),
            (UsePart::Object, &subject),
            below,
            |below| text_box_background(object, || measure_background(course, slide, frame, below)),
            |background| ContrastSpec {
                part: UsePart::Object,
                subject: &subject,
                foreground: run.color,
                background,
                size: run.size,
                bold: run.bold,
            },
        );
    }

    fn check_chart(&mut self, slide: &Slide, object: &Object, below: &[&Object]) {
        let ObjectKind::Chart {
            title,
            text_size,
            text_color,
            background,
            ..
        } = &object.kind
        else {
            return;
        };
        let has_title = title.as_deref().is_some_and(|t| !t.trim().is_empty());
        if !has_title && !has_description(object) {
            self.push(
                AuditSeverity::Warning,
                "control-name",
                CONTROL_NAME,
                Some(slide),
                Some(object),
                "The chart has no title or description.",
                "Add a chart title or an accessibility description explaining what the chart shows.",
            );
        }
        let Some(frame) = Frame::from_rect(&object.frame) else {
            return;
        };
        if frame.w <= 0.0 || frame.h <= 0.0 {
            return;
        }
        let subject = match title.as_deref().filter(|t| !t.trim().is_empty()) {
            Some(t) => format!("Chart {:?}", snippet(t)),
            None => "Chart".to_owned(),
        };
        let measured = chart_background(
            self.course,
            slide,
            frame,
            background.as_ref(),
            object.opacity,
            || measure_background(self.course, slide, frame, below),
        );
        let fg = text_color
            .as_ref()
            .and_then(parse_color)
            .unwrap_or_else(|| resolve_theme_text(&self.course.theme));
        let size = text_size
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(14.0);
        match measured {
            Background::Unknown => self.push_contrast_unknown(slide, Some(object), &subject),
            Background::Known(bg) => self.push_contrast(
                slide,
                Some(object),
                ContrastSpec {
                    part: UsePart::Object,
                    subject: &subject,
                    foreground: fg,
                    background: bg,
                    size,
                    bold: false,
                },
            ),
        }
    }

    fn check_shape_text(&mut self, slide: &Slide, object: &Object, below: &[&Object]) {
        let course = self.course;
        let frame = Frame::from_rect(&object.frame);
        for run in resolved_runs(object, &self.course.theme) {
            if run.text.trim().is_empty() {
                continue;
            }
            self.check_text_size(slide, object, &run);
            let Some(frame) = frame else {
                continue;
            };
            if frame.w <= 0.0 || frame.h <= 0.0 {
                continue;
            }
            let subject = format!("Shape text {:?}", snippet(run.text));
            self.push_measured(
                slide,
                Some(object),
                (UsePart::Object, &subject),
                below,
                |below| {
                    shape_text_background(object, || {
                        measure_background(course, slide, frame, below)
                    })
                },
                |background| ContrastSpec {
                    part: UsePart::Object,
                    subject: &subject,
                    foreground: run.color,
                    background,
                    size: run.size,
                    bold: run.bold,
                },
            );
        }
    }

    fn check_button(&mut self, slide: &Slide, object: &Object, below: &[&Object]) {
        let ObjectKind::Button {
            label,
            fill,
            fill_style,
            style,
            ..
        } = &object.kind
        else {
            return;
        };
        if label.trim().is_empty() {
            return;
        }
        let Some(frame) = Frame::from_rect(&object.frame) else {
            return;
        };
        let fill = parse_color(fill)
            .or_else(|| parse_color(&self.course.theme.accent))
            .unwrap_or(DEFAULT_BUTTON);
        let course = self.course;
        let faded = fill_style.is_some() || !object.opacity.is_finite() || object.opacity < 1.0;
        let subject = format!("Button label {:?}", snippet(label));
        self.push_measured(
            slide,
            Some(object),
            (UsePart::Object, &subject),
            below,
            |below| {
                if faded {
                    return Background::Unknown;
                }
                with_own_fill(Some(fill), || {
                    measure_background(course, slide, frame, below)
                })
            },
            |background| {
                let (foreground, size, bold) = match style {
                    None => (button_label_color(background, None), 20.0, false),
                    Some(st) => {
                        let fg = parse_color(&st.color)
                            .unwrap_or_else(|| button_label_color(background, None));
                        let size = if st.size.is_finite() && st.size > 0.0 {
                            st.size
                        } else {
                            20.0
                        };
                        let bold = crate::effective_weight(st.bold, st.weight) >= 600;
                        (fg, size, bold)
                    }
                };
                ContrastSpec {
                    part: UsePart::Object,
                    subject: &subject,
                    foreground,
                    background,
                    size,
                    bold,
                }
            },
        );
    }

    fn check_audio(
        &mut self,
        slide: &Slide,
        object: &Object,
        autoplay: bool,
        captions: Option<&str>,
    ) {
        if captions.is_none_or(|c| c.trim().is_empty()) {
            self.push(
                AuditSeverity::Warning,
                "audio-captions",
                AUDIO_CAPTIONS,
                Some(slide),
                Some(object),
                "The audio has no captions.",
                "Add a WebVTT captions file, or make a transcript available elsewhere.",
            );
        }
        self.check_autoplay(slide, object, autoplay, "audio");
    }

    fn check_video(
        &mut self,
        slide: &Slide,
        object: &Object,
        autoplay: bool,
        captions: Option<&str>,
    ) {
        if captions.is_none_or(|c| c.trim().is_empty()) {
            self.push(
                AuditSeverity::Error,
                "video-captions",
                VIDEO_CAPTIONS,
                Some(slide),
                Some(object),
                "The video has no captions.",
                "Add a WebVTT captions file in the object's Properties panel.",
            );
        }
        self.check_autoplay(slide, object, autoplay, "video");
    }

    fn check_autoplay(&mut self, slide: &Slide, object: &Object, autoplay: bool, kind: &str) {
        // Media that start hidden never autoplay (docs/spec/triggers.md, Media).
        if !autoplay || object.start_state() == "hidden" || has_pause_or_stop(slide, &object.id) {
            return;
        }
        self.push(
            AuditSeverity::Warning,
            "autoplay-control",
            AUTOPLAY_CONTROL,
            Some(slide),
            Some(object),
            format!("The {kind} plays automatically and no trigger pauses or stops it."),
            "Add a trigger that pauses or stops it, or turn off autoplay.",
        );
    }

    fn check_target_size(&mut self, slide: &Slide, object: &Object) {
        if !is_interactive(slide, object) {
            return;
        }
        let Some(frame) = Frame::from_rect(&object.frame) else {
            return;
        };
        if frame.w < MIN_TARGET_PX || frame.h < MIN_TARGET_PX {
            self.push(
                AuditSeverity::Warning,
                "target-size",
                TARGET_SIZE,
                Some(slide),
                Some(object),
                format!(
                    "The interactive area is {:.0} by {:.0} slide px, under 24 by 24 px.",
                    frame.w, frame.h
                ),
                "Make the clickable area at least 24 by 24 slide px, or move the action to a larger control.",
            );
        }
    }

    fn check_question_text(&mut self, slide: &Slide) {
        let Some(question) = &slide.question else {
            return;
        };
        let theme = &self.course.theme;
        let text = resolve_theme_text(theme);
        let background = parse_color(self.course.slide_background(slide))
            .unwrap_or(WHITE)
            .over(WHITE);
        let metrics = |style: Option<&crate::TextStyle>, size, heading| {
            style.map_or((text, size, heading), |s| {
                (
                    parse_color(&s.color).unwrap_or(text),
                    s.size,
                    crate::question_layout::question_face(s, Some(theme), heading).1 >= 600,
                )
            })
        };
        let (foreground, size, bold) = metrics(question.prompt_style.as_ref(), 28., true);
        let answer = metrics(question.answer_style.as_ref(), 22., false);
        let master_below = master_graphics(self.course, slide);
        let q_layout = crate::question_layout::question_layout(
            slide,
            self.course.slide_size.w as f32,
            self.course.slide_size.h as f32,
            &[],
        );
        let course = self.course;
        let fallback_bg = || {
            if course.slide_background_is_plain(slide) {
                Background::Known(background)
            } else {
                Background::Unknown
            }
        };
        if !question.prompt.trim().is_empty() {
            let subject = format!("Question prompt {:?}", snippet(&question.prompt));
            let frame = q_layout
                .as_ref()
                .and_then(|ql| Frame::from_rect(&ql.prompt));
            if frame.is_some_and(|frame| hidden_behind(frame, &master_below)) {
                self.unknown_question_parts
                    .insert((slide.id.clone(), UsePart::Prompt));
            }
            self.push_measured(
                slide,
                None,
                (UsePart::Prompt, &subject),
                &master_below,
                |below| {
                    frame.map_or_else(fallback_bg, |frame| {
                        measure_background(course, slide, frame, below)
                    })
                },
                |background| ContrastSpec {
                    part: UsePart::Prompt,
                    subject: &subject,
                    foreground,
                    background,
                    size,
                    bold,
                },
            );
        }
        for choice in &question.choices {
            let Some(picture) = &choice.picture else {
                continue;
            };
            // A picture on an answer drawn by an object is not drawn, so its
            // alt text is never read.
            if choice.object.is_some() {
                continue;
            }
            if picture.alt.trim().is_empty() {
                let label = if choice.text.trim().is_empty() {
                    choice.id.clone()
                } else {
                    snippet(&choice.text)
                };
                self.push(
                    AuditSeverity::Error,
                    "alt-text",
                    ALT_TEXT,
                    Some(slide),
                    None,
                    format!("The picture for choice {label:?} has no alt text."),
                    "Add alt text that says what the answer picture shows, or remove the picture.",
                );
            }
        }
        let (text, size, bold) = answer;
        const QUESTION_BOX: Rgba = Rgba {
            r: 0xF7,
            g: 0xF8,
            b: 0xFA,
            a: 255,
        };
        match question.kind {
            crate::QuestionKind::MultipleChoice
            | crate::QuestionKind::MultipleResponse
            | crate::QuestionKind::TrueFalse
            | crate::QuestionKind::Likert => {
                for choice in &question.choices {
                    if choice.text.trim().is_empty() {
                        continue;
                    }
                    let subject = format!("Choice {:?}", snippet(&choice.text));
                    let frame = q_layout
                        .as_ref()
                        .and_then(|ql| ql.choices.iter().find(|slot| slot.id == choice.id))
                        .and_then(|slot| Frame::from_rect(&slot.rect));
                    if frame.is_some_and(|frame| hidden_behind(frame, &master_below)) {
                        self.unknown_question_parts
                            .insert((slide.id.clone(), UsePart::Answer));
                    }
                    self.push_measured(
                        slide,
                        None,
                        (UsePart::Answer, &subject),
                        &master_below,
                        |below| {
                            frame.map_or_else(fallback_bg, |frame| {
                                measure_background(course, slide, frame, below)
                            })
                        },
                        |background| ContrastSpec {
                            part: UsePart::Answer,
                            subject: &subject,
                            foreground: text,
                            background,
                            size,
                            bold,
                        },
                    );
                }
            }
            crate::QuestionKind::Sequence => {
                for choice in &question.choices {
                    if choice.text.trim().is_empty() {
                        continue;
                    }
                    let subject = format!("Choice {:?}", snippet(&choice.text));
                    self.push_contrast(
                        slide,
                        None,
                        ContrastSpec {
                            part: UsePart::Answer,
                            subject: &subject,
                            foreground: legible_ink(text, QUESTION_BOX),
                            background: QUESTION_BOX,
                            size,
                            bold,
                        },
                    );
                }
            }
            crate::QuestionKind::Matching => {
                for pair in &question.pairs {
                    if !pair.left.trim().is_empty() {
                        let subject = format!("Match item {:?}", snippet(&pair.left));
                        self.push_contrast(
                            slide,
                            None,
                            ContrastSpec {
                                part: UsePart::Answer,
                                subject: &subject,
                                foreground: legible_ink(text, QUESTION_BOX),
                                background: QUESTION_BOX,
                                size,
                                bold,
                            },
                        );
                    }
                    if !pair.right.trim().is_empty() {
                        let subject = format!("Match target {:?}", snippet(&pair.right));
                        self.push_contrast(
                            slide,
                            None,
                            ContrastSpec {
                                part: UsePart::Answer,
                                subject: &subject,
                                foreground: legible_ink(text, WHITE),
                                background: WHITE,
                                size,
                                bold,
                            },
                        );
                    }
                }
            }
            crate::QuestionKind::FillIn
            | crate::QuestionKind::Numeric
            | crate::QuestionKind::ShortAnswer
            | crate::QuestionKind::Essay => {
                self.push_contrast(
                    slide,
                    None,
                    ContrastSpec {
                        part: UsePart::Answer,
                        subject: "Answer input",
                        foreground: legible_ink(text, QUESTION_BOX),
                        background: QUESTION_BOX,
                        size,
                        bold,
                    },
                );
            }
            crate::QuestionKind::WordBank => {
                let sentence = crate::word_bank_text_with_gaps(&question.word_bank_text);
                if !sentence.trim().is_empty() {
                    let subject = format!("Word bank sentence {:?}", snippet(&sentence));
                    match word_bank_backdrop(self.course, slide) {
                        Background::Unknown => self.push_contrast_unknown(slide, None, &subject),
                        Background::Known(bg) => self.push_contrast(
                            slide,
                            None,
                            ContrastSpec {
                                part: UsePart::Answer,
                                subject: &subject,
                                foreground: legible_on_slide(text, resolve_theme_text(theme), bg),
                                background: bg,
                                size,
                                bold,
                            },
                        ),
                    }
                }
                for word in question.word_bank_words() {
                    if word.trim().is_empty() {
                        continue;
                    }
                    let subject = format!("Word bank word {:?}", snippet(&word));
                    self.push_contrast(
                        slide,
                        None,
                        ContrastSpec {
                            part: UsePart::Answer,
                            subject: &subject,
                            foreground: legible_ink(text, QUESTION_BOX),
                            background: QUESTION_BOX,
                            size,
                            bold,
                        },
                    );
                }
            }
            crate::QuestionKind::DragDrop
            | crate::QuestionKind::Hotspot
            | crate::QuestionKind::Freeform => {}
        }
    }

    fn check_focus_order(&mut self, slide: &Slide) {
        let mut groups: BTreeMap<u32, Vec<&str>> = BTreeMap::new();
        for object in slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
        {
            if object.decorative {
                continue;
            }
            if let Some(order) = object.focus_order {
                groups.entry(order).or_default().push(object.id.as_str());
            }
        }
        for group in slide
            .groups
            .iter()
            .chain(slide.layers.iter().flat_map(|l| l.groups.iter()))
        {
            if let Some(order) = group.focus_order {
                groups.entry(order).or_default().push(group.id.as_str());
            }
        }
        for (order, ids) in groups {
            if ids.len() < 2 {
                continue;
            }
            self.push(
                AuditSeverity::Warning,
                "focus-order",
                FOCUS_ORDER,
                Some(slide),
                None,
                format!(
                    "Objects {} share focus_order {order}.",
                    ids.iter()
                        .map(|id| format!("{id:?}"))
                        .collect::<Vec<_>>()
                        .join(" and ")
                ),
                "Give each object its own focus_order, or remove it to keep the default reading order.",
            );
        }
    }

    /// Report the contrast of one text. `measure` gives its background from what lies under it.
    /// Where that is unknown nothing may be changed. The finding is a note then, unless a
    /// control, table, marker or icon is all that hides the background and the text fails on
    /// what is behind that too: the object may only touch the edge of the text's box.
    fn push_measured<'s>(
        &mut self,
        slide: &Slide,
        object: Option<&Object>,
        (part, subject): (UsePart, &str),
        below: &[&Object],
        measure: impl Fn(&[&Object]) -> Background,
        spec: impl Fn(Rgba) -> ContrastSpec<'s>,
    ) {
        if let Background::Known(background) = measure(below) {
            self.push_contrast(slide, object, spec(background));
            return;
        }
        match object {
            Some(object) => self.mark_unsure(slide, object),
            None => {
                self.unknown_question_parts.insert((slide.id.clone(), part));
            }
        }
        let rest = without_controls(below);
        if rest.len() < below.len()
            && let Background::Known(background) = measure(&rest)
        {
            let spec = spec(background);
            if !spec.reads() {
                self.push_contrast(slide, object, spec);
                return;
            }
        }
        self.push_contrast_unknown(slide, object, subject);
    }

    fn push_contrast(&mut self, slide: &Slide, object: Option<&Object>, spec: ContrastSpec<'_>) {
        let large = is_large_text(spec.size, spec.bold);
        let minimum = if large {
            LARGE_CONTRAST
        } else {
            NORMAL_CONTRAST
        };
        self.uses.push(ContrastUse {
            slide: slide.id.clone(),
            object: object.map(|o| o.id.clone()),
            part: spec.part,
            text: spec.foreground,
            background: spec.background,
            minimum,
        });
        let foreground = spec.foreground.over(spec.background);
        let ratio = contrast_ratio(foreground, spec.background);
        if contrast_passes(ratio, large) {
            return;
        }
        self.push(
            AuditSeverity::Error,
            "contrast",
            CONTRAST,
            Some(slide),
            object,
            format!(
                "{} has {ratio:.1}:1 contrast against its background; {minimum:.1}:1 is the minimum here.",
                spec.subject
            ),
            "Use a darker or lighter colour for the text or its background. The player may scale text, so check the slide at the size it will be shown.",
        );
    }

    fn push_contrast_unknown(&mut self, slide: &Slide, object: Option<&Object>, subject: &str) {
        self.push(
            AuditSeverity::Note,
            "contrast-unknown",
            CONTRAST,
            Some(slide),
            object,
            format!("{subject} sits over an image, video, control or partly covering shape, so its background cannot be measured."),
            "Check the text where it appears and keep enough contrast on every part of the background. The player may scale text.",
        );
    }
}

/// WCAG AA threshold check with a small tolerance for floating-point equality.
#[must_use]
pub fn contrast_passes(ratio: f64, large: bool) -> bool {
    let minimum = if large {
        LARGE_CONTRAST
    } else {
        NORMAL_CONTRAST
    };
    passes_minimum(ratio, minimum)
}

/// Whether `ratio` reaches `minimum`, with the tolerance of [`contrast_passes`].
pub(crate) fn passes_minimum(ratio: f64, minimum: f64) -> bool {
    ratio + CONTRAST_EPSILON >= minimum
}

/// WCAG large text: 18 pt (24 px), or 14 pt (about 18.66 px) when bold.
#[must_use]
pub fn is_large_text(size: f32, bold: bool) -> bool {
    size >= LARGE_TEXT_PX || (bold && size >= LARGE_BOLD_PX)
}

// ------------------------------------------------------------------ colours

/// Unmultiplied sRGB colour with 8-bit channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// Parse `#RRGGBB` or `#RRGGBBAA`. Any other format returns `None`.
#[must_use]
pub fn parse_color(color: &Color) -> Option<Rgba> {
    let hex = color.0.strip_prefix('#')?;
    if !hex.is_ascii() {
        return None;
    }
    let channel = |start: usize| u8::from_str_radix(hex.get(start..start + 2)?, 16).ok();
    match hex.len() {
        6 => Some(Rgba {
            r: channel(0)?,
            g: channel(2)?,
            b: channel(4)?,
            a: 255,
        }),
        8 => Some(Rgba {
            r: channel(0)?,
            g: channel(2)?,
            b: channel(4)?,
            a: channel(6)?,
        }),
        _ => None,
    }
}

impl Rgba {
    /// Composite this colour over an opaque backdrop, in sRGB space.
    #[must_use]
    pub fn over(self, backdrop: Self) -> Self {
        let alpha = f32::from(self.a) / 255.0;
        let blend = |src: u8, dst: u8| -> u8 {
            let value = f32::from(src) * alpha + f32::from(dst) * (1.0 - alpha);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                value.round().clamp(0.0, 255.0) as u8
            }
        };
        let out_alpha = f32::from(self.a) + f32::from(backdrop.a) * (1.0 - alpha);
        Self {
            r: blend(self.r, backdrop.r),
            g: blend(self.g, backdrop.g),
            b: blend(self.b, backdrop.b),
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            a: out_alpha.round().clamp(0.0, 255.0) as u8,
        }
    }
}

/// WCAG relative luminance of an sRGB colour. Alpha is ignored; composite
/// translucent colours over their background first.
#[must_use]
pub fn relative_luminance(color: Rgba) -> f64 {
    fn linear(channel: u8) -> f64 {
        let s = f64::from(channel) / 255.0;
        if s <= 0.040_45 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

/// The ink text is drawn with inside a question's answer box, whose fill is always light:
/// `ink`, or black or white when `ink` could not be read there, as light theme text on a dark
/// course could not.
#[must_use]
pub fn legible_ink(ink: Rgba, fill: Rgba) -> Rgba {
    const BLACK: Rgba = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    if contrast_ratio(ink.over(fill), fill) >= LARGE_CONTRAST {
        ink
    } else if contrast_ratio(BLACK, fill) >= contrast_ratio(WHITE, fill) {
        BLACK
    } else {
        WHITE
    }
}

/// `ink` for text straight on the slide, else the theme's text colour, else black or white.
fn legible_on_slide(ink: Rgba, theme_text: Rgba, backdrop: Rgba) -> Rgba {
    if legible_ink(ink, backdrop) == ink {
        ink
    } else {
        legible_ink(theme_text, backdrop)
    }
}

/// What a word bank question's sentence is drawn on.
fn word_bank_backdrop(course: &Course, slide: &Slide) -> Background {
    let fallback = || {
        if course.slide_background_fill(slide).is_some() {
            Background::Unknown
        } else {
            Background::Known(
                parse_color(course.slide_background(slide))
                    .unwrap_or(WHITE)
                    .over(WHITE),
            )
        }
    };
    crate::question_layout::question_layout(
        slide,
        course.slide_size.w as f32,
        course.slide_size.h as f32,
        &[],
    )
    .and_then(|layout| {
        // The first line of the sentence.
        Frame::from_rect(&crate::Rect {
            x: layout.grid.row_x,
            y: layout.grid.row_top,
            w: layout.grid.row_w,
            h: 40.0,
        })
    })
    .map_or_else(fallback, |frame| {
        measure_background(course, slide, frame, &master_graphics(course, slide))
    })
}

/// The colour a word bank question's sentence is drawn with when the answer text colour, which
/// also colours the words in their light boxes, could not be read on the slide.
#[must_use]
pub fn word_bank_sentence_ink(course: &Course, slide: &Slide) -> Option<Rgba> {
    let question = slide.question.as_ref()?;
    let theme_text = resolve_theme_text(&course.theme);
    let ink = question
        .answer_style
        .as_ref()
        .and_then(|style| parse_color(&style.color))
        .unwrap_or(theme_text);
    let Background::Known(backdrop) = word_bank_backdrop(course, slide) else {
        return None;
    };
    let shown = legible_on_slide(ink, theme_text, backdrop);
    (shown != ink).then_some(shown)
}

/// WCAG contrast ratio in `1.0..=21.0`.
#[must_use]
pub fn contrast_ratio(a: Rgba, b: Rgba) -> f64 {
    let first = relative_luminance(a);
    let second = relative_luminance(b);
    let (lighter, darker) = if first >= second {
        (first, second)
    } else {
        (second, first)
    };
    (lighter + 0.05) / (darker + 0.05)
}

/// Choose white (`#FFFFFF`) or dark ink (`#1F1F1F`) for a button label,
/// picking whichever has the higher WCAG contrast ratio against `fill`
/// (composited over `backdrop` when `fill` is translucent).
///
/// When `fill` is translucent and `backdrop` is `None`, returns white.
#[must_use]
pub fn button_label_color(fill: Rgba, backdrop: Option<Rgba>) -> Rgba {
    let effective = if fill.a < 255 {
        let Some(bg) = backdrop else {
            return WHITE;
        };
        fill.over(bg)
    } else {
        fill
    };
    let white_ratio = contrast_ratio(WHITE, effective);
    let dark_ratio = contrast_ratio(BUTTON_DARK_INK, effective);
    if white_ratio >= dark_ratio {
        WHITE
    } else {
        BUTTON_DARK_INK
    }
}

/// Resolve the effective slide background color, composited over white.
#[must_use]
pub fn effective_slide_background(
    slide_bg: Option<&Color>,
    theme_bg: Option<&Color>,
) -> Option<Rgba> {
    slide_bg
        .and_then(parse_color)
        .or_else(|| theme_bg.and_then(parse_color))
        .map(|bg| bg.over(WHITE))
}

/// Resolved default [`TextStyle`] for an unstyled button.
#[must_use]
pub fn button_default_style(fill: &Color, slide_bg: Option<Rgba>) -> TextStyle {
    let color = match parse_color(fill) {
        Some(rgba) => {
            let c = button_label_color(rgba, slide_bg);
            Color(format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b))
        }
        None => Color("#FFFFFF".to_owned()),
    };
    TextStyle {
        font: "Inter".to_owned(),
        size: 20.0,
        color,
        bold: false,
        weight: None,
        italic: false,
        underline: false,
        strikethrough: false,
        baseline: Baseline::Normal,
        letter_spacing: 0.0,
        align: Align::Center,
        valign: VAlign::Middle,
        wrap: true,
        insets: None,
        direction: TextDirection::Horizontal,
        ..TextStyle::default()
    }
}

// ------------------------------------------------------------------ helpers

pub(crate) struct ResolvedRun<'a> {
    pub(crate) text: &'a str,
    pub(crate) size: f32,
    pub(crate) color: Rgba,
    pub(crate) bold: bool,
}

struct ContrastSpec<'a> {
    part: UsePart,
    subject: &'a str,
    foreground: Rgba,
    background: Rgba,
    size: f32,
    bold: bool,
}

impl ContrastSpec<'_> {
    fn reads(&self) -> bool {
        let ratio = contrast_ratio(self.foreground.over(self.background), self.background);
        contrast_passes(ratio, is_large_text(self.size, self.bold))
    }
}

/// The colours of text with no colour of its own: plain text, and links.
pub(crate) fn resolved_text_colors(style: &TextStyle, theme: &Theme) -> (Rgba, Rgba) {
    let style_color = parse_color(&style.color)
        .or_else(|| parse_color(&theme.text))
        .unwrap_or(DEFAULT_TEXT);
    let link_color = parse_color(&theme.effective_slot(crate::ThemeColorSlot::Link))
        .unwrap_or_else(|| parse_color(&theme.accent).unwrap_or(DEFAULT_BUTTON));
    (style_color, link_color)
}

pub(crate) fn resolved_runs<'a>(object: &'a Object, theme: &Theme) -> Vec<ResolvedRun<'a>> {
    let (text, style, runs) = match &object.kind {
        ObjectKind::Text {
            text, style, runs, ..
        } => (text.as_str(), style, runs.as_slice()),
        ObjectKind::Shape {
            text: Some(text), ..
        } => (text.text.as_str(), &text.style, text.runs.as_slice()),
        _ => return Vec::new(),
    };
    let (style_color, link_color) = resolved_text_colors(style, theme);
    let base_size = if style.size.is_finite() && style.size > 0.0 {
        style.size
    } else {
        20.0
    };
    if runs.is_empty() {
        return vec![ResolvedRun {
            text,
            size: base_size,
            color: style_color,
            bold: style.bold,
        }];
    }
    runs.iter()
        .take(1000)
        .map(|run| {
            let size = run.size.unwrap_or(base_size);
            let size = if size.is_finite() && size > 0.0 {
                size
            } else {
                20.0
            };
            let color = run.color.as_ref().and_then(parse_color).unwrap_or_else(|| {
                if run.link.is_some() {
                    link_color
                } else {
                    style_color
                }
            });
            ResolvedRun {
                text: run.text.as_str(),
                size,
                color,
                bold: run.bold.unwrap_or(style.bold),
            }
        })
        .collect()
}

pub(crate) fn resolve_theme_text(theme: &Theme) -> Rgba {
    parse_color(&theme.text).unwrap_or(DEFAULT_TEXT)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Frame {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) w: f32,
    pub(crate) h: f32,
}

impl Frame {
    pub(crate) fn from_rect(rect: &Rect) -> Option<Self> {
        if !rect.x.is_finite()
            || !rect.y.is_finite()
            || !rect.w.is_finite()
            || !rect.h.is_finite()
            || rect.w < 0.0
            || rect.h < 0.0
        {
            return None;
        }
        let right = rect.x + rect.w;
        let bottom = rect.y + rect.h;
        if !right.is_finite() || !bottom.is_finite() {
            return None;
        }
        Some(Self {
            x: rect.x,
            y: rect.y,
            w: rect.w,
            h: rect.h,
        })
    }

    pub(crate) fn contains(self, other: Self) -> bool {
        self.x <= other.x
            && self.y <= other.y
            && self.x + self.w >= other.x + other.w
            && self.y + self.h >= other.y + other.h
    }

    pub(crate) fn overlaps(self, other: Self) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }
}

pub(crate) enum Background {
    Known(Rgba),
    Unknown,
}

/// A text box's own visible fill, `None` when it has none or it cannot be read.
fn text_box_fill(object: &Object) -> Option<Rgba> {
    match &object.kind {
        ObjectKind::Text {
            fill: Some(fill), ..
        } => parse_color(fill).filter(|c| c.a > 0),
        _ => None,
    }
}

/// The solid colour an object draws behind its own text, `None` when it draws none.
fn object_fill(object: &Object, theme: &Theme) -> Option<Rgba> {
    match &object.kind {
        ObjectKind::Text { .. } => text_box_fill(object),
        ObjectKind::Shape { fill, .. } => parse_color(fill).filter(|c| c.a > 0),
        ObjectKind::Button { fill, .. } => parse_color(fill)
            .or_else(|| parse_color(&theme.accent))
            .or(Some(DEFAULT_BUTTON)),
        _ => None,
    }
}

/// Whether nothing behind the object can show through under its text. A shape whose text can
/// lie off its filled body, as in the hole of a ring, does not count.
pub(crate) fn has_opaque_ground(object: &Object, theme: &Theme) -> bool {
    if let ObjectKind::Shape { shape, adjust, .. } = &object.kind
        && !crate::shape_text_on_fill(*shape, adjust)
    {
        return false;
    }
    object_fill(object, theme).is_some_and(|fill| fill.a == 255)
}

/// Whether something that starts hidden, or a spotlight's veil, can come between `text` and
/// the background measured for it. `below` is what lies under the text, bottom first; what
/// an opaque object covers does not count.
fn hidden_behind(text: Frame, below: &[&Object]) -> bool {
    for object in below.iter().rev() {
        if opaque_cover(object, text).is_some() {
            return false;
        }
        if matches!(object.kind, ObjectKind::Spotlight { .. }) {
            return true;
        }
        if object.start_state() == "hidden"
            && !object.is_placeholder()
            && paints_ground(object)
            && visual_bounds(object).is_some_and(|bounds| bounds.overlaps(text))
        {
            return true;
        }
    }
    false
}

/// Whether the object can colour the area it covers. Text, outlines and the kinds a learner
/// never sees do not count.
fn paints_ground(object: &Object) -> bool {
    let solid = |fill: &Color| parse_color(fill).is_some_and(|c| c.a > 0);
    match &object.kind {
        ObjectKind::Text { .. } => text_box_fill(object).is_some(),
        ObjectKind::Shape {
            fill, fill_style, ..
        } => fill_style.is_some() || solid(fill),
        ObjectKind::Path { path } => {
            path.closed && (path.fill_style.is_some() || path.fill.as_ref().is_some_and(solid))
        }
        ObjectKind::Audio { .. }
        | ObjectKind::Hotspot { .. }
        | ObjectKind::ScrollPanel { .. }
        | ObjectKind::Spotlight { .. } => false,
        _ => true,
    }
}

/// The backdrop behind a text box's text, with the box's own fill counted only
/// at full object opacity: a faded box draws both fill and text faded over what
/// is behind it, so its unfaded colours say nothing about the contrast drawn.
fn text_box_background(object: &Object, below: impl FnOnce() -> Background) -> Background {
    let own = text_box_fill(object);
    if own.is_some() && (!object.opacity.is_finite() || object.opacity < 1.0) {
        return Background::Unknown;
    }
    with_own_fill(own, below)
}

/// The backdrop behind a shape's text: its fill, or what `below` measures when it has none.
/// Unknown for a faded, gradient or picture fill, and for a shape whose text can lie off the
/// filled body.
fn shape_text_background(object: &Object, below: impl FnOnce() -> Background) -> Background {
    let ObjectKind::Shape {
        shape,
        adjust,
        fill,
        fill_style,
        ..
    } = &object.kind
    else {
        return Background::Unknown;
    };
    if fill_style.is_some() || !object.opacity.is_finite() || object.opacity < 1.0 {
        return Background::Unknown;
    }
    let own = parse_color(fill).filter(|c| c.a > 0);
    if own.is_some() && !crate::shape_text_on_fill(*shape, adjust) {
        return Background::Unknown;
    }
    with_own_fill(own, below)
}

/// `below` without the controls, tables, markers and icons in it.
fn without_controls<'a>(below: &[&'a Object]) -> Vec<&'a Object> {
    below
        .iter()
        .copied()
        .filter(|object| {
            !matches!(
                object.kind,
                ObjectKind::Button { .. }
                    | ObjectKind::Checkbox { .. }
                    | ObjectKind::Dial { .. }
                    | ObjectKind::Icon { .. }
                    | ObjectKind::Marker { .. }
                    | ObjectKind::ProgressMeter { .. }
                    | ObjectKind::RadioGroup { .. }
                    | ObjectKind::Slider { .. }
                    | ObjectKind::Table { .. }
                    | ObjectKind::TextEntry { .. }
                    | ObjectKind::Timer { .. }
            )
        })
        .collect()
}

/// The backdrop behind a box's text: its own fill when opaque, else the fill over
/// what `below` measures (unknown when that is unknown).
fn with_own_fill(own: Option<Rgba>, below: impl FnOnce() -> Background) -> Background {
    match own {
        Some(fill) if fill.a == 255 => Background::Known(fill),
        Some(fill) => match below() {
            Background::Known(b) => Background::Known(fill.over(b)),
            Background::Unknown => Background::Unknown,
        },
        None => below(),
    }
}

fn is_unrotated(rotation: f32) -> bool {
    if !rotation.is_finite() {
        return false;
    }
    let rem = rotation.rem_euclid(360.0);
    rem < 1e-4 || (360.0 - rem) < 1e-4
}

pub(crate) fn visual_bounds(object: &Object) -> Option<Frame> {
    let f = Frame::from_rect(&object.frame)?;
    if is_unrotated(object.rotation) {
        return Some(f);
    }
    let rad = object.rotation.to_radians();
    let c = rad.cos().abs();
    let s = rad.sin().abs();
    let rw = f.w * c + f.h * s;
    let rh = f.w * s + f.h * c;
    let cx = f.x + f.w * 0.5;
    let cy = f.y + f.h * 0.5;
    Some(Frame {
        x: cx - rw * 0.5,
        y: cy - rh * 0.5,
        w: rw,
        h: rh,
    })
}

fn shape_covers_frame(candidate: Frame, shape: ShapeKind, adjust: &[f32], text: Frame) -> bool {
    if !candidate.contains(text) {
        return false;
    }
    match shape {
        ShapeKind::Rectangle => true,
        ShapeKind::RoundedRectangle => {
            let frac = adjust
                .first()
                .copied()
                .filter(|v| v.is_finite())
                .unwrap_or(0.1)
                .clamp(0.0, 0.5);
            let r = candidate.w.min(candidate.h) * frac;
            if r <= 0.0 {
                return true;
            }
            let inner_l = candidate.x + r;
            let inner_r = candidate.x + candidate.w - r;
            let inner_t = candidate.y + r;
            let inner_b = candidate.y + candidate.h - r;
            let corners = [
                (text.x, text.y),
                (text.x + text.w, text.y),
                (text.x, text.y + text.h),
                (text.x + text.w, text.y + text.h),
            ];
            corners.into_iter().all(|(px, py)| {
                let dx = (inner_l - px).max(0.0).max(px - inner_r);
                let dy = (inner_t - py).max(0.0).max(py - inner_b);
                dx * dx + dy * dy <= r * r + 1e-3
            })
        }
        _ => false,
    }
}

/// Whether a blend mode decides the colours the object shows.
fn blends_with_backdrop(object: &Object) -> bool {
    object.backdrop.is_some_and(|b| {
        b.blend != crate::BlendMode::Normal && crate::Backdrop::blends(&object.kind)
    })
}

/// If `object` is an opaque solid unrotated rectangle (or rounded rectangle whose interior
/// holds `text`) or filled text box that completely covers `text`, returns its solid colour;
/// anything beneath it cannot affect `text`'s backdrop.
pub(crate) fn opaque_cover(object: &Object, text: Frame) -> Option<Rgba> {
    if object.is_placeholder()
        || object.start_state() == "hidden"
        || !object.opacity.is_finite()
        || object.opacity < 1.0
        || !is_unrotated(object.rotation)
        || blends_with_backdrop(object)
    {
        return None;
    }
    let candidate = Frame::from_rect(&object.frame)?;
    let fill = match &object.kind {
        ObjectKind::Shape {
            shape,
            adjust,
            fill,
            fill_style: None,
            ..
        } if shape_covers_frame(candidate, *shape, adjust, text) => fill,
        ObjectKind::Text {
            fill: Some(fill), ..
        } if candidate.contains(text) => fill,
        _ => return None,
    };
    let fill = parse_color(fill)?;
    (fill.a == 255).then_some(fill)
}

pub(crate) fn composite_above(mut background: Rgba, text: Frame, above: &[&Object]) -> Background {
    for object in above {
        if object.is_placeholder()
            || object.start_state() == "hidden"
            || !object.opacity.is_finite()
            || object.opacity <= 0.0
        {
            continue;
        }
        let Some(bounds) = visual_bounds(object) else {
            continue;
        };
        if !bounds.overlaps(text) {
            continue;
        }
        if blends_with_backdrop(object) {
            return Background::Unknown;
        }
        match &object.kind {
            ObjectKind::Shape {
                shape,
                adjust,
                fill,
                fill_style,
                ..
            } => {
                if fill_style.is_some() {
                    return Background::Unknown;
                }
                let Some(fill) = parse_color(fill) else {
                    continue;
                };
                if fill.a == 0 {
                    continue;
                }
                if object.opacity < 1.0
                    || !is_unrotated(object.rotation)
                    || !shape_covers_frame(bounds, *shape, adjust, text)
                {
                    return Background::Unknown;
                }
                background = fill.over(background);
            }
            ObjectKind::Text {
                fill: Some(fill), ..
            } => {
                let Some(fill) = parse_color(fill) else {
                    continue;
                };
                if fill.a == 0 {
                    continue;
                }
                if object.opacity < 1.0 || !is_unrotated(object.rotation) || !bounds.contains(text)
                {
                    return Background::Unknown;
                }
                background = fill.over(background);
            }
            _ if paints_ground(object) => return Background::Unknown,
            _ => {}
        }
    }
    Background::Known(background)
}

pub(crate) fn measure_background(
    course: &Course,
    slide: &Slide,
    text: Frame,
    below: &[&Object],
) -> Background {
    if let Some((idx, color)) = below
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, o)| opaque_cover(o, text).map(|c| (i, c)))
    {
        return composite_above(color, text, below.get(idx + 1..).unwrap_or(&[]));
    }
    if !course.slide_background_is_plain(slide) {
        return Background::Unknown;
    }
    let background = parse_color(course.slide_background(slide))
        .unwrap_or(WHITE)
        .over(WHITE);
    composite_above(background, text, below)
}

pub(crate) fn is_interactive(slide: &Slide, object: &Object) -> bool {
    matches!(
        object.kind,
        ObjectKind::Button { .. }
            | ObjectKind::Hotspot { .. }
            | ObjectKind::Marker { .. }
            | ObjectKind::ScrollPanel { .. }
            | ObjectKind::TextEntry { .. }
            | ObjectKind::Slider { .. }
            | ObjectKind::Dial { .. }
            | ObjectKind::Checkbox { .. }
            | ObjectKind::RadioGroup { .. }
    ) || object.drag.is_some()
        || has_pointer_trigger(slide, &object.id)
        || is_question_target(slide, &object.id)
}

/// Whether the player gives `object` a keyboard or screen-reader stop that a
/// `decorative` mark would remove: anything [`is_interactive`], plus a video
/// (it has controls) and text that carries a link.
pub(crate) fn needs_keyboard_access(slide: &Slide, object: &Object) -> bool {
    is_interactive(slide, object)
        || matches!(object.kind, ObjectKind::Video { .. })
        || has_object_key_trigger(slide, &object.id)
        || has_link_run(object)
}

/// Whether any text run owned by `object` carries a link. A link is a Tab stop
/// in the player, so the object is not decorative.
fn has_link_run(object: &Object) -> bool {
    let mut found = false;
    crate::course_map::visit_object_runs(object, |runs| {
        if !found && runs.iter().any(|run| run.link.is_some()) {
            found = true;
        }
    });
    found
}

fn has_pointer_trigger(slide: &Slide, id: &str) -> bool {
    all_triggers(slide).any(|trigger| match &trigger.when {
        Event::Click { object }
        | Event::DoubleClick { object }
        | Event::RightClick { object }
        | Event::HoverStart { object, .. }
        | Event::HoverEnd { object } => object.as_str() == id,
        _ => false,
    })
}

fn has_object_key_trigger(slide: &Slide, id: &str) -> bool {
    all_triggers(slide).any(|trigger| {
        matches!(
            &trigger.when,
            Event::KeyPressed { object: Some(object), .. } if object.as_str() == id
        )
    })
}

fn is_question_target(slide: &Slide, id: &str) -> bool {
    let Some(question) = &slide.question else {
        return false;
    };
    question.hotspot_image.as_deref() == Some(id)
        || question
            .drag_items
            .iter()
            .any(|drag| drag.item.as_str() == id)
        || question
            .drop_targets
            .iter()
            .any(|target| target.as_str() == id)
}

pub(crate) fn has_pause_or_stop(slide: &Slide, id: &str) -> bool {
    all_triggers(slide).any(|trigger| {
        match &trigger.action {
            crate::Action::PauseMedia { object }
            | crate::Action::ToggleMedia { object }
            | crate::Action::StopMedia { object } => object.as_str() == id,
            // It leaves the background audio playing.
            crate::Action::StopAllMedia => id != crate::BACKGROUND_AUDIO_ID,
            _ => false,
        }
    })
}

fn all_triggers(slide: &Slide) -> impl Iterator<Item = &crate::Trigger> {
    slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| layer.triggers.iter()))
        .filter(|trigger| !trigger.disabled)
}

pub(crate) fn has_description(object: &Object) -> bool {
    object
        .description
        .as_deref()
        .is_some_and(|d| !d.trim().is_empty())
}

pub(crate) fn has_label(object: &Object) -> bool {
    match &object.kind {
        ObjectKind::Button { label, .. }
        | ObjectKind::Checkbox { label, .. }
        | ObjectKind::Hotspot { label, .. } => !label.trim().is_empty(),
        ObjectKind::ScrollPanel { .. } => !object.name.trim().is_empty(),
        ObjectKind::TextEntry { placeholder, .. } => !placeholder.trim().is_empty(),
        ObjectKind::Marker { title, body, .. } => {
            !title.trim().is_empty() || !body.trim().is_empty()
        }
        ObjectKind::Text { text, runs, .. } => {
            !text.trim().is_empty() || runs.iter().any(|run| !run.text.trim().is_empty())
        }
        ObjectKind::Chart { title, .. } => title.as_deref().is_some_and(|t| !t.trim().is_empty()),
        ObjectKind::Image { alt, .. } => !alt.trim().is_empty(),
        ObjectKind::Shape {
            text: Some(text), ..
        } => {
            !text.text.trim().is_empty() || text.runs.iter().any(|run| !run.text.trim().is_empty())
        }
        _ => false,
    }
}

fn snippet(text: &str) -> String {
    // One line, so the message reads as a sentence.
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut short: String = text.chars().take(40).collect();
    if text.chars().count() > 40 {
        short.push_str("...");
    }
    short
}

/// Result of checking a single object's text contrast against its backdrop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContrastStatus {
    Pass,
    Fail,
    Unknown { reason: String },
}

/// Measured contrast details for the selected object.
#[derive(Debug, Clone, PartialEq)]
pub struct ContrastCheck {
    pub foreground: Option<Rgba>,
    pub background: Option<Rgba>,
    pub ratio: Option<f64>,
    pub large_text: bool,
    pub required_ratio: f64,
    pub status: ContrastStatus,
}

fn unknown_contrast(reason: impl Into<String>) -> ContrastCheck {
    ContrastCheck {
        foreground: None,
        background: None,
        ratio: None,
        large_text: false,
        required_ratio: NORMAL_CONTRAST,
        status: ContrastStatus::Unknown {
            reason: reason.into(),
        },
    }
}

struct ContrastSample {
    foreground: Rgba,
    background: Rgba,
    size: f32,
    bold: bool,
}

fn evaluate_contrast_samples(samples: &[ContrastSample]) -> Option<ContrastCheck> {
    let mut worst: Option<(ContrastCheck, bool)> = None;
    for sample in samples {
        let large = is_large_text(sample.size, sample.bold);
        let required = if large {
            LARGE_CONTRAST
        } else {
            NORMAL_CONTRAST
        };
        let fg = sample.foreground.over(sample.background);
        let ratio = contrast_ratio(fg, sample.background);
        let passes = contrast_passes(ratio, large);
        let check = ContrastCheck {
            foreground: Some(fg),
            background: Some(sample.background),
            ratio: Some(ratio),
            large_text: large,
            required_ratio: required,
            status: if passes {
                ContrastStatus::Pass
            } else {
                ContrastStatus::Fail
            },
        };
        let replace = match &worst {
            None => true,
            Some((prev, prev_pass)) => {
                if *prev_pass && !passes {
                    true
                } else if *prev_pass == passes {
                    ratio < prev.ratio.unwrap_or(f64::MAX)
                } else {
                    false
                }
            }
        };
        if replace {
            worst = Some((check, passes));
        }
    }
    worst.map(|(check, _)| check)
}

/// What the slide's masters draw under it, bottom first.
pub(crate) fn master_graphics<'a>(course: &'a Course, slide: &Slide) -> Vec<&'a Object> {
    course
        .slide_masters(slide)
        .into_iter()
        .flat_map(|m| &m.objects)
        .filter(|o| !o.is_placeholder())
        .collect()
}

fn find_object_with_below<'a>(
    slide: &'a Slide,
    object_id: &str,
) -> Option<(&'a Object, Vec<&'a Object>)> {
    if let Some(idx) = slide.objects.iter().position(|o| o.id == object_id) {
        let below = slide.objects[..idx].iter().collect();
        return Some((&slide.objects[idx], below));
    }
    for layer in &slide.layers {
        if let Some(idx) = layer.objects.iter().position(|o| o.id == object_id) {
            let below = if layer.hide_base_objects {
                layer.objects[..idx].iter().collect()
            } else {
                slide
                    .objects
                    .iter()
                    .filter(|o| !layer.hides_base_object(&o.id))
                    .chain(layer.objects[..idx].iter())
                    .collect()
            };
            return Some((&layer.objects[idx], below));
        }
    }
    None
}

fn measure_selection_backdrop(
    course: &Course,
    slide: &Slide,
    frame: Frame,
    below: &[&Object],
) -> Background {
    measure_background(course, slide, frame, below)
}

fn check_runs_against_background(
    runs: &[ResolvedRun<'_>],
    background: Rgba,
    empty_reason: &str,
) -> ContrastCheck {
    let samples: Vec<ContrastSample> = runs
        .iter()
        .filter(|run| !run.text.trim().is_empty())
        .map(|run| ContrastSample {
            foreground: run.color,
            background,
            size: run.size,
            bold: run.bold,
        })
        .collect();
    evaluate_contrast_samples(&samples).unwrap_or_else(|| unknown_contrast(empty_reason))
}

fn chart_background(
    _course: &Course,
    _slide: &Slide,
    _frame: Frame,
    background: Option<&Color>,
    opacity: f32,
    backdrop: impl FnOnce() -> Background,
) -> Background {
    if !opacity.is_finite() || opacity < 1.0 {
        return Background::Unknown;
    }
    match background.and_then(parse_color) {
        Some(fill) if fill.a == 255 => Background::Known(fill),
        Some(fill) if fill.a > 0 => match backdrop() {
            Background::Known(b) => Background::Known(fill.over(b)),
            Background::Unknown => Background::Unknown,
        },
        _ => backdrop(),
    }
}

fn check_chart_contrast(
    course: &Course,
    slide: &Slide,
    object: &Object,
    frame: Frame,
    below: &[&Object],
) -> ContrastCheck {
    let ObjectKind::Chart {
        text_size,
        text_color,
        background,
        ..
    } = &object.kind
    else {
        return unknown_contrast("Object has no text to check.");
    };
    let measured = chart_background(
        course,
        slide,
        frame,
        background.as_ref(),
        object.opacity,
        || measure_selection_backdrop(course, slide, frame, below),
    );
    match measured {
        Background::Unknown => {
            unknown_contrast("Background is a picture, video, gradient, or partly covering shape.")
        }
        Background::Known(bg) => {
            let fg = text_color
                .as_ref()
                .and_then(parse_color)
                .unwrap_or_else(|| resolve_theme_text(&course.theme));
            let size = text_size
                .filter(|s| s.is_finite() && *s > 0.0)
                .unwrap_or(14.0);
            evaluate_contrast_samples(&[ContrastSample {
                foreground: fg,
                background: bg,
                size,
                bold: false,
            }])
            .unwrap_or_else(|| unknown_contrast("Chart has no text to check."))
        }
    }
}

fn check_table_contrast(
    course: &Course,
    slide: &Slide,
    object: &Object,
    frame: Frame,
    below: &[&Object],
) -> ContrastCheck {
    let ObjectKind::Table {
        columns,
        rows,
        header_row,
        total_row,
        first_column,
        last_column,
        banded_rows,
        banded_columns,
        style,
        ..
    } = &object.kind
    else {
        return unknown_contrast("Object has no text to check.");
    };
    if !object.opacity.is_finite() || object.opacity < 1.0 {
        return unknown_contrast("Table is translucent.");
    }
    let opts = crate::table_style::TableStyleOptions {
        header_row: *header_row,
        total_row: *total_row,
        first_column: *first_column,
        last_column: *last_column,
        banded_rows: *banded_rows,
        banded_columns: *banded_columns,
    };
    let row_count = rows.len();
    let mut samples = Vec::new();
    let backdrop = measure_selection_backdrop(course, slide, frame, below);
    for (r_idx, row) in rows.iter().enumerate() {
        let col_count = columns.len().max(row.cells.len());
        for (c_idx, cell) in row.cells.iter().enumerate() {
            let has_text = if cell.runs.is_empty() {
                !cell.text.trim().is_empty()
            } else {
                cell.runs
                    .iter()
                    .take(1000)
                    .any(|r| !r.text.trim().is_empty())
            };
            if !has_text {
                continue;
            }
            let look = style.as_ref().map(|s| {
                crate::table_style::cell_look(
                    s,
                    crate::table_style::CellPlace::at(r_idx, c_idx, row_count, col_count, opts),
                    &course.theme.text,
                )
            });
            let cell_fill = cell.fill.as_ref().and_then(parse_color).or_else(|| {
                look.as_ref()
                    .and_then(|l| l.fill.as_ref())
                    .and_then(parse_color)
            });
            let cell_bg = match cell_fill {
                Some(f) if f.a == 255 => Some(f),
                Some(f) if f.a > 0 => match backdrop {
                    Background::Known(b) => Some(f.over(b)),
                    Background::Unknown => None,
                },
                _ => match backdrop {
                    Background::Known(b) => Some(b),
                    Background::Unknown => None,
                },
            };
            let Some(bg) = cell_bg else {
                return unknown_contrast(
                    "Table sits over a picture, video, gradient, or partly covering shape.",
                );
            };
            let base_fg = look
                .as_ref()
                .and_then(|l| l.text.as_ref())
                .and_then(parse_color)
                .or_else(|| parse_color(&cell.style.color))
                .unwrap_or_else(|| resolve_theme_text(&course.theme));
            let link_fg = parse_color(&course.theme.effective_slot(crate::ThemeColorSlot::Link))
                .unwrap_or_else(|| resolve_theme_text(&course.theme));
            let base_size = if cell.style.size.is_finite() && cell.style.size > 0.0 {
                cell.style.size
            } else {
                20.0
            };
            let base_bold = cell.style.bold || look.as_ref().is_some_and(|l| l.bold);
            if cell.runs.is_empty() {
                if !cell.text.trim().is_empty() {
                    samples.push(ContrastSample {
                        foreground: base_fg,
                        background: bg,
                        size: base_size,
                        bold: base_bold,
                    });
                }
            } else {
                for run in cell.runs.iter().take(1000) {
                    if run.text.trim().is_empty() {
                        continue;
                    }
                    let size = run.size.unwrap_or(base_size);
                    let size = if size.is_finite() && size > 0.0 {
                        size
                    } else {
                        20.0
                    };
                    let fg = run
                        .color
                        .as_ref()
                        .and_then(parse_color)
                        .unwrap_or_else(|| if run.link.is_some() { link_fg } else { base_fg });
                    samples.push(ContrastSample {
                        foreground: fg,
                        background: bg,
                        size,
                        bold: run.bold.unwrap_or(base_bold),
                    });
                }
            }
        }
    }
    evaluate_contrast_samples(&samples)
        .unwrap_or_else(|| unknown_contrast("Table has no text to check."))
}

/// `below`, all from `owner`, without the members of groups that start hidden: they are not
/// behind anything yet. The members of `object`'s own group show together with it.
fn shown_at_first<'a>(owner: &Slide, below: Vec<&'a Object>, object: &Object) -> Vec<&'a Object> {
    let hidden = hidden_groups(owner);
    below
        .into_iter()
        .filter(|o| !in_groups(o, &hidden) || o.group == object.group)
        .collect()
}

/// Check WCAG AA text contrast for a single object on `slide`.
#[must_use]
pub fn check_selection_contrast(course: &Course, slide: &Slide, object_id: &str) -> ContrastCheck {
    let Some((object, on_slide)) = find_object_with_below(slide, object_id) else {
        return unknown_contrast("Object not found on slide.");
    };
    let mut below: Vec<&Object> = Vec::new();
    for master in course.slide_masters(slide) {
        let graphics = master.objects.iter().filter(|o| !o.is_placeholder());
        below.extend(shown_at_first(master, graphics.collect(), object));
    }
    below.extend(shown_at_first(slide, on_slide, object));
    let check = check_object_contrast(course, slide, object, &below);
    // As in the audit: a control in the way does not excuse text that fails without it.
    if matches!(check.status, ContrastStatus::Unknown { .. }) {
        let rest = without_controls(&below);
        if rest.len() < below.len() {
            let behind = check_object_contrast(course, slide, object, &rest);
            if behind.status == ContrastStatus::Fail {
                return behind;
            }
        }
    }
    check
}

fn check_object_contrast(
    course: &Course,
    slide: &Slide,
    object: &Object,
    below: &[&Object],
) -> ContrastCheck {
    let Some(frame) = Frame::from_rect(&object.frame) else {
        return unknown_contrast("Object has an invalid frame.");
    };
    if frame.w <= 0.0 || frame.h <= 0.0 {
        return unknown_contrast("Object has an empty frame.");
    }
    match &object.kind {
        ObjectKind::Text { .. } => {
            let runs = resolved_runs(object, &course.theme);
            if !runs.iter().any(|r| !r.text.trim().is_empty()) {
                return unknown_contrast("Object has no text to check.");
            }
            let measured = text_box_background(object, || {
                measure_selection_backdrop(course, slide, frame, below)
            });
            match measured {
                Background::Unknown => unknown_contrast(
                    "Background is a picture, video, gradient, or partly covering shape.",
                ),
                Background::Known(bg) => {
                    check_runs_against_background(&runs, bg, "Object has no text to check.")
                }
            }
        }
        ObjectKind::Shape {
            fill_style,
            text: Some(_),
            ..
        } => {
            let runs = resolved_runs(object, &course.theme);
            if !runs.iter().any(|r| !r.text.trim().is_empty()) {
                return unknown_contrast("Shape has no text to check.");
            }
            if fill_style.is_some() || !object.opacity.is_finite() || object.opacity < 1.0 {
                return unknown_contrast("Shape fill is a gradient, picture, or translucent.");
            }
            let bg = shape_text_background(object, || {
                measure_selection_backdrop(course, slide, frame, below)
            });
            match bg {
                Background::Unknown => unknown_contrast(
                    "Background is a picture, video, gradient, or partly covering shape.",
                ),
                Background::Known(b) => {
                    check_runs_against_background(&runs, b, "Shape has no text to check.")
                }
            }
        }
        ObjectKind::Button {
            label,
            fill,
            fill_style,
            style,
            ..
        } => {
            if label.trim().is_empty() {
                return unknown_contrast("Button has no label text to check.");
            }
            if fill_style.is_some() || !object.opacity.is_finite() || object.opacity < 1.0 {
                return unknown_contrast("Button fill is a gradient, picture, or translucent.");
            }
            let fill = parse_color(fill)
                .or_else(|| parse_color(&course.theme.accent))
                .unwrap_or(DEFAULT_BUTTON);
            let bg = if fill.a == 255 {
                Background::Known(fill)
            } else {
                match measure_selection_backdrop(course, slide, frame, below) {
                    Background::Known(b) => Background::Known(fill.over(b)),
                    Background::Unknown => Background::Unknown,
                }
            };
            let Background::Known(bg) = bg else {
                return unknown_contrast(
                    "Button sits over a picture, video, gradient, or partly covering shape.",
                );
            };
            let (fg, size, bold) = match style {
                None => (button_label_color(bg, None), 20.0, false),
                Some(st) => {
                    let fg = parse_color(&st.color).unwrap_or_else(|| button_label_color(bg, None));
                    let size = if st.size.is_finite() && st.size > 0.0 {
                        st.size
                    } else {
                        20.0
                    };
                    let bold = crate::effective_weight(st.bold, st.weight) >= 600;
                    (fg, size, bold)
                }
            };
            evaluate_contrast_samples(&[ContrastSample {
                foreground: fg,
                background: bg,
                size,
                bold,
            }])
            .unwrap_or_else(|| unknown_contrast("Button has no label text to check."))
        }
        ObjectKind::Marker {
            title, body, runs, ..
        } => {
            let has_run_text = runs.iter().take(1000).any(|r| !r.text.trim().is_empty());
            if title.trim().is_empty() && body.trim().is_empty() && !has_run_text {
                return unknown_contrast("Marker has no text to check.");
            }
            let theme_fg = resolve_theme_text(&course.theme);
            let mut samples = Vec::new();
            if !title.trim().is_empty() {
                samples.push(ContrastSample {
                    foreground: theme_fg,
                    background: WHITE,
                    size: 16.0,
                    bold: true,
                });
            }
            if runs.is_empty() {
                if !body.trim().is_empty() {
                    samples.push(ContrastSample {
                        foreground: theme_fg,
                        background: WHITE,
                        size: 14.0,
                        bold: false,
                    });
                }
            } else {
                for run in runs.iter().take(1000) {
                    if run.text.trim().is_empty() {
                        continue;
                    }
                    let size = run.size.unwrap_or(14.0);
                    let size = if size.is_finite() && size > 0.0 {
                        size
                    } else {
                        14.0
                    };
                    samples.push(ContrastSample {
                        foreground: run.color.as_ref().and_then(parse_color).unwrap_or(theme_fg),
                        background: WHITE,
                        size,
                        bold: run.bold.unwrap_or(false),
                    });
                }
            }
            evaluate_contrast_samples(&samples)
                .unwrap_or_else(|| unknown_contrast("Marker has no text to check."))
        }
        ObjectKind::Table { .. } => check_table_contrast(course, slide, object, frame, below),
        ObjectKind::Chart { .. } => check_chart_contrast(course, slide, object, frame, below),
        _ => unknown_contrast("Object has no text to check."),
    }
}

#[cfg(test)]
mod tests;
