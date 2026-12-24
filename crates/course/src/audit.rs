//! Automated accessibility checks.
//!
//! This module measures only what a tool can measure: names, sizes, captions,
//! focus order and text contrast against a background it can resolve. It says
//! nothing about whether a course is accessible; the manual checks in
//! [`MANUAL_CHECKS`] are always part of the report.
//!
//! Findings are in play order: course-wide findings first, then each slide in
//! play order, then each object on the base layer and every layer bottom to top.

use std::collections::BTreeMap;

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
const WHITE: Rgba = Rgba {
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
        let mut audit = Audit {
            course: self,
            findings: Vec::new(),
        };
        audit.run();
        AuditReport {
            findings: audit.findings,
            manual_checks: MANUAL_CHECKS,
        }
    }
}

struct Audit<'a> {
    course: &'a Course,
    findings: Vec<AuditFinding>,
}

impl Audit<'_> {
    fn run(&mut self) {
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
        let masters = master_graphics(self.course, slide);
        for (index, object) in slide.objects.iter().enumerate() {
            let mut below = masters.clone();
            below.extend(slide.objects.iter().take(index));
            self.check_object(slide, object, &below);
        }
        for layer in &slide.layers {
            for (index, object) in layer.objects.iter().enumerate() {
                let mut below = masters.clone();
                below.extend(&slide.objects);
                below.extend(layer.objects.iter().take(index));
                self.check_object(slide, object, &below);
            }
        }
        self.check_question_text(slide);
        self.check_hotspot_alternative(slide);
        self.check_interactive_groups(slide);
        self.check_focus_order(slide);
        self.check_timed_advance(slide);
        self.check_double_click_keyboard(slide);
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
                    Action::JumpToSlide { .. } | Action::ExitCourse | Action::RestartCourse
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
                    | Action::RestartCourse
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
        match &object.kind {
            ObjectKind::Text { .. } => self.check_text(slide, object, below),
            ObjectKind::Shape { text: Some(_), .. } => {
                self.check_shape_text(slide, object, below);
            }
            ObjectKind::Button { .. } => self.check_button(slide, object, below),
            ObjectKind::Audio {
                autoplay, captions, ..
            } => {
                self.check_audio(slide, object, *autoplay, captions.as_deref());
            }
            ObjectKind::Video {
                autoplay, captions, ..
            } => {
                self.check_video(slide, object, *autoplay, captions.as_deref());
            }
            // A path has no text of its own. Its `description` is its only name,
            // and an unnamed path is decorative by default, so there is nothing
            // automated to measure.
            ObjectKind::Path { .. } => {}
            _ => {}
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
        let measured = text_box_background(object, || {
            measure_background(self.course, slide, frame, below)
        });
        match measured {
            Background::Unknown => self.push_contrast_unknown(slide, Some(object), &subject),
            Background::Known(background) => self.push_contrast(
                slide,
                Some(object),
                ContrastSpec {
                    subject: &subject,
                    foreground: run.color,
                    background,
                    size: run.size,
                    bold: run.bold,
                },
            ),
        }
    }

    fn check_shape_text(&mut self, slide: &Slide, object: &Object, below: &[&Object]) {
        let ObjectKind::Shape {
            fill, fill_style, ..
        } = &object.kind
        else {
            return;
        };
        let frame = Frame::from_rect(&object.frame);
        let parsed_fill = parse_color(fill);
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
            let background = if fill_style.is_some() || object.opacity < 1.0 {
                Background::Unknown
            } else {
                match parsed_fill {
                    // No fill, or a fill that is not a usable colour: measure what
                    // is behind the shape exactly as text objects do.
                    None => measure_background(self.course, slide, frame, below),
                    Some(fill) if fill.a == 0 => {
                        measure_background(self.course, slide, frame, below)
                    }
                    Some(fill) if fill.a == 255 => Background::Known(fill),
                    Some(fill) => match measure_background(self.course, slide, frame, below) {
                        Background::Known(background) => Background::Known(fill.over(background)),
                        Background::Unknown => Background::Unknown,
                    },
                }
            };
            let subject = format!("Shape text {:?}", snippet(run.text));
            match background {
                Background::Unknown => self.push_contrast_unknown(slide, Some(object), &subject),
                Background::Known(background) => self.push_contrast(
                    slide,
                    Some(object),
                    ContrastSpec {
                        subject: &subject,
                        foreground: run.color,
                        background,
                        size: run.size,
                        bold: run.bold,
                    },
                ),
            }
        }
    }

    fn check_button(&mut self, slide: &Slide, object: &Object, below: &[&Object]) {
        let ObjectKind::Button {
            label, fill, style, ..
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
        let background = if fill.a == 255 {
            Background::Known(fill)
        } else {
            match measure_background(self.course, slide, frame, below) {
                Background::Known(background) => Background::Known(fill.over(background)),
                Background::Unknown => Background::Unknown,
            }
        };
        let subject = format!("Button label {:?}", snippet(label));
        match background {
            Background::Unknown => self.push_contrast_unknown(slide, Some(object), &subject),
            Background::Known(background) => {
                let (foreground, size, bold) = match style {
                    None => (button_label_color(background, None), 20.0, false),
                    Some(st) => {
                        let fg = match parse_color(&st.color) {
                            Some(fg) if fg.a < 255 => fg.over(background),
                            Some(fg) => fg,
                            None => button_label_color(background, None),
                        };
                        let size = if st.size.is_finite() && st.size > 0.0 {
                            st.size
                        } else {
                            20.0
                        };
                        let bold = crate::effective_weight(st.bold, st.weight) >= 600;
                        (fg, size, bold)
                    }
                };
                self.push_contrast(
                    slide,
                    Some(object),
                    ContrastSpec {
                        subject: &subject,
                        foreground,
                        background,
                        size,
                        bold,
                    },
                );
            }
        }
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
        let fallback_bg = || {
            if self.course.slide_background_fill(slide).is_some() {
                Background::Unknown
            } else {
                Background::Known(background)
            }
        };
        if !question.prompt.trim().is_empty() {
            let subject = format!("Question prompt {:?}", snippet(&question.prompt));
            let prompt_bg = q_layout
                .as_ref()
                .and_then(|ql| Frame::from_rect(&ql.prompt))
                .map_or_else(fallback_bg, |frame| {
                    measure_background(self.course, slide, frame, &master_below)
                });
            match prompt_bg {
                Background::Unknown => self.push_contrast_unknown(slide, None, &subject),
                Background::Known(bg) => self.push_contrast(
                    slide,
                    None,
                    ContrastSpec {
                        subject: &subject,
                        foreground,
                        background: bg,
                        size,
                        bold,
                    },
                ),
            }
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
                    let choice_bg = q_layout
                        .as_ref()
                        .and_then(|ql| ql.choices.iter().find(|slot| slot.id == choice.id))
                        .and_then(|slot| Frame::from_rect(&slot.rect))
                        .map_or_else(fallback_bg, |frame| {
                            measure_background(self.course, slide, frame, &master_below)
                        });
                    match choice_bg {
                        Background::Unknown => self.push_contrast_unknown(slide, None, &subject),
                        Background::Known(bg) => self.push_contrast(
                            slide,
                            None,
                            ContrastSpec {
                                subject: &subject,
                                foreground: text,
                                background: bg,
                                size,
                                bold,
                            },
                        ),
                    }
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
                            subject: &subject,
                            foreground: text,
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
                                subject: &subject,
                                foreground: text,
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
                                subject: &subject,
                                foreground: text,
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
                        subject: "Answer input",
                        foreground: text,
                        background: QUESTION_BOX,
                        size,
                        bold,
                    },
                );
            }
            crate::QuestionKind::WordBank => {
                for word in question.word_bank_words() {
                    if word.trim().is_empty() {
                        continue;
                    }
                    let subject = format!("Word bank word {:?}", snippet(&word));
                    self.push_contrast(
                        slide,
                        None,
                        ContrastSpec {
                            subject: &subject,
                            foreground: text,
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

    fn push_contrast(&mut self, slide: &Slide, object: Option<&Object>, spec: ContrastSpec<'_>) {
        let large = is_large_text(spec.size, spec.bold);
        let foreground = spec.foreground.over(spec.background);
        let ratio = contrast_ratio(foreground, spec.background);
        if contrast_passes(ratio, large) {
            return;
        }
        let minimum = if large {
            LARGE_CONTRAST
        } else {
            NORMAL_CONTRAST
        };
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
            format!("{subject} sits over an image, video or partly covering shape, so its background cannot be measured."),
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

struct ResolvedRun<'a> {
    text: &'a str,
    size: f32,
    color: Rgba,
    bold: bool,
}

struct ContrastSpec<'a> {
    subject: &'a str,
    foreground: Rgba,
    background: Rgba,
    size: f32,
    bold: bool,
}

fn resolved_runs<'a>(object: &'a Object, theme: &Theme) -> Vec<ResolvedRun<'a>> {
    let (text, style, runs) = match &object.kind {
        ObjectKind::Text {
            text, style, runs, ..
        } => (text.as_str(), style, runs.as_slice()),
        ObjectKind::Shape {
            text: Some(text), ..
        } => (text.text.as_str(), &text.style, text.runs.as_slice()),
        _ => return Vec::new(),
    };
    let style_color = parse_color(&style.color)
        .or_else(|| parse_color(&theme.text))
        .unwrap_or(DEFAULT_TEXT);
    let link_color = parse_color(&theme.effective_slot(crate::ThemeColorSlot::Link))
        .unwrap_or_else(|| parse_color(&theme.accent).unwrap_or(DEFAULT_BUTTON));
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

fn resolve_theme_text(theme: &Theme) -> Rgba {
    parse_color(&theme.text).unwrap_or(DEFAULT_TEXT)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Frame {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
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

fn visual_bounds(object: &Object) -> Option<Frame> {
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

/// If `object` is an opaque solid unrotated rectangle (or rounded rectangle whose interior
/// holds `text`) or filled text box that completely covers `text`, returns its solid colour;
/// anything beneath it cannot affect `text`'s backdrop.
pub(crate) fn opaque_cover(object: &Object, text: Frame) -> Option<Rgba> {
    if object.is_placeholder()
        || object.start_state() == "hidden"
        || !object.opacity.is_finite()
        || object.opacity < 1.0
        || !is_unrotated(object.rotation)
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
        match &object.kind {
            ObjectKind::Image { .. } | ObjectKind::Video { .. } => return Background::Unknown,
            ObjectKind::Path { path } => {
                let has_fill = path.closed
                    && (path.fill_style.is_some()
                        || path
                            .fill
                            .as_ref()
                            .and_then(parse_color)
                            .is_some_and(|c| c.a > 0));
                if has_fill {
                    return Background::Unknown;
                }
            }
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
    if course.slide_background_fill(slide).is_some() {
        return Background::Unknown;
    }
    let background = parse_color(course.slide_background(slide))
        .unwrap_or(WHITE)
        .over(WHITE);
    composite_above(background, text, below)
}

fn is_interactive(slide: &Slide, object: &Object) -> bool {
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
fn needs_keyboard_access(slide: &Slide, object: &Object) -> bool {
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

fn has_pause_or_stop(slide: &Slide, id: &str) -> bool {
    all_triggers(slide).any(|trigger| {
        matches!(
            &trigger.action,
            crate::Action::PauseMedia { object }
            | crate::Action::ToggleMedia { object }
            | crate::Action::StopMedia { object }
                if object.as_str() == id
        )
    })
}

fn all_triggers(slide: &Slide) -> impl Iterator<Item = &crate::Trigger> {
    slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| layer.triggers.iter()))
        .filter(|trigger| !trigger.disabled)
}

fn has_description(object: &Object) -> bool {
    object
        .description
        .as_deref()
        .is_some_and(|d| !d.trim().is_empty())
}

fn has_label(object: &Object) -> bool {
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
    let text = text.trim();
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
fn master_graphics<'a>(course: &'a Course, slide: &Slide) -> Vec<&'a Object> {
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

/// Check WCAG AA text contrast for a single object on `slide`.
#[must_use]
pub fn check_selection_contrast(course: &Course, slide: &Slide, object_id: &str) -> ContrastCheck {
    let Some((object, on_slide)) = find_object_with_below(slide, object_id) else {
        return unknown_contrast("Object not found on slide.");
    };
    let mut below = master_graphics(course, slide);
    below.extend(on_slide);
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
                measure_selection_backdrop(course, slide, frame, &below)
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
            fill,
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
            let bg = match parse_color(fill) {
                None => measure_selection_backdrop(course, slide, frame, &below),
                Some(f) if f.a == 0 => measure_selection_backdrop(course, slide, frame, &below),
                Some(f) if f.a == 255 => Background::Known(f),
                Some(f) => match measure_selection_backdrop(course, slide, frame, &below) {
                    Background::Known(b) => Background::Known(f.over(b)),
                    Background::Unknown => Background::Unknown,
                },
            };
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
                match measure_selection_backdrop(course, slide, frame, &below) {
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
        ObjectKind::Table { .. } => check_table_contrast(course, slide, object, frame, &below),
        _ => unknown_contrast("Object has no text to check."),
    }
}

#[cfg(test)]
mod tests;
