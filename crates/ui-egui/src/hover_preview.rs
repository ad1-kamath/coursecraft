//! Live hover preview state for Themes, Theme fonts, Text styles, Slide layouts,
//! and Transitions.
//!
//! Hovering an item records a candidate and waits [`SETTLE_DELAY_SECS`] (150 ms)
//! before activating, so sweeping the pointer across tiles never flashes. Moving the
//! pointer away drops the preview immediately on the next frame without touching
//! `Course`, `Session::revision`, dirty state, or undo history.

use std::sync::Arc;
use std::time::Duration;

use coursecraft_course::{Color, Course, QuestionBank, Scene, Slide, Theme, TransitionEffect};
use coursecraft_render::{AuthoringPreviewOverride, DrawItem};

/// Settle delay before a hovered item previews on the canvas.
pub const SETTLE_DELAY_SECS: f64 = 0.15;

/// What a hovered gallery or picker item previews on the authoring canvas.
#[derive(Debug, Clone, PartialEq)]
pub enum HoverTarget {
    Theme {
        index: usize,
        theme: Box<Theme>,
    },
    /// An installed theme pack's colours and fonts.
    PackTheme {
        key: String,
        theme: Box<Theme>,
    },
    ThemeFonts {
        heading: String,
        body: String,
    },
    TextStyle {
        style_id: String,
        objects: Vec<String>,
    },
    SlideLayout(Option<String>),
    /// A slide design: `design` is `builtin:<key>` or a layout id, `params` what
    /// `slide.set_design` is given for the open slide.
    SlideDesign {
        design: String,
        params: serde_json::Value,
    },
    Transition(Option<TransitionEffect>),
}

/// Compact cache key for [`crate::CanvasComposeCache`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum HoverPreviewKey {
    Theme(usize),
    PackTheme(String),
    ThemeFonts {
        heading: String,
        body: String,
    },
    TextStyle {
        style_id: String,
        objects: Vec<String>,
    },
    SlideLayout(Option<String>),
    SlideDesign(String),
    Transition(Option<String>),
}

impl HoverTarget {
    #[must_use]
    pub fn key(&self) -> HoverPreviewKey {
        match self {
            Self::Theme { index, .. } => HoverPreviewKey::Theme(*index),
            Self::PackTheme { key, .. } => HoverPreviewKey::PackTheme(key.clone()),
            Self::ThemeFonts { heading, body } => HoverPreviewKey::ThemeFonts {
                heading: heading.clone(),
                body: body.clone(),
            },
            Self::TextStyle { style_id, objects } => HoverPreviewKey::TextStyle {
                style_id: style_id.clone(),
                objects: objects.clone(),
            },
            Self::SlideLayout(master) => HoverPreviewKey::SlideLayout(master.clone()),
            Self::SlideDesign { design, .. } => HoverPreviewKey::SlideDesign(design.clone()),
            Self::Transition(effect) => {
                HoverPreviewKey::Transition(effect.as_ref().map(|e| format!("{e:?}")))
            }
        }
    }
}

#[derive(Debug)]
struct PrevSlideCache {
    revision: u64,
    slide_id: String,
    items: Arc<[DrawItem]>,
    bg: Color,
}

/// Editor state for live hover previews on the canvas.
#[derive(Debug)]
pub struct HoverPreviewState {
    enabled: bool,
    candidate: Option<HoverTarget>,
    candidate_key: Option<HoverPreviewKey>,
    candidate_since: f64,
    play_started_at: Option<f64>,
    last_pass: u64,
    /// Pass number when [`Self::active`] was last queried by the canvas.
    last_canvas_pass: Option<u64>,
    /// True when the hovered panel drew after the canvas (e.g. docked Inspector).
    after_canvas: bool,
    /// True if [`Self::active`] returned `Some` on `last_canvas_pass`.
    shown_on_canvas: bool,
    revision: u64,
    slide_id: String,
    prev_slide_cache: Option<PrevSlideCache>,
    themed: Option<ThemedCache>,
}

/// The course as picking the hovered theme would leave the visible slide.
#[derive(Debug)]
struct ThemedCache {
    key: HoverPreviewKey,
    revision: u64,
    slide_id: String,
    media_fp: (usize, u64),
    params: Option<serde_json::Value>,
    course: Option<Arc<Course>>,
}

/// The theme a hovered theme or font pair would set.
fn hovered_theme(current: &Theme, target: &HoverTarget) -> Option<Theme> {
    match target {
        HoverTarget::Theme { theme, .. } | HoverTarget::PackTheme { theme, .. } => {
            Some(theme.as_ref().clone())
        }
        HoverTarget::ThemeFonts { heading, body } => {
            // The same values picking the pair sends.
            let params = crate::theme_dialog::font_pair_params(heading, body);
            let mut theme = current.clone();
            theme.font = params["font"].as_str()?.to_owned();
            theme.heading_font = params["heading_font"].as_str().map(str::to_owned);
            theme.heading_font_weight = None;
            theme.font_weight = None;
            Some(theme)
        }
        _ => None,
    }
}

/// `course` cut down to what drawing `slide_id` reads: no other slide is
/// copied, so recolouring it is quick however many slides there are.
fn only_slide(course: &Course, slide_id: &str) -> Course {
    let wanted = |slides: &[Slide]| -> Vec<Slide> {
        slides
            .iter()
            .filter(|s| s.id == slide_id)
            .cloned()
            .collect()
    };
    Course {
        schema_version: course.schema_version,
        id: course.id.clone(),
        title: course.title.clone(),
        slide_size: course.slide_size,
        variables: course.variables.clone(),
        scenes: course
            .scenes
            .iter()
            .filter(|scene| scene.slides.iter().any(|s| s.id == slide_id))
            .map(|scene| Scene {
                id: scene.id.clone(),
                title: scene.title.clone(),
                start_slide: scene.start_slide.clone(),
                slides: wanted(&scene.slides),
            })
            .collect(),
        masters: course.masters.clone(),
        templates: wanted(&course.templates),
        feedback_layouts: course.feedback_layouts.clone(),
        components: course.components.clone(),
        banks: course
            .banks
            .iter()
            .filter(|bank| bank.slides.iter().any(|s| s.id == slide_id))
            .map(|bank| QuestionBank {
                id: bank.id.clone(),
                title: bank.title.clone(),
                slides: wanted(&bank.slides),
            })
            .collect(),
        start_slide: course.start_slide.clone(),
        quiz: course.quiz,
        tracking: course.tracking.clone(),
        player: course.player.clone(),
        theme: course.theme.clone(),
        language: course.language.clone(),
        strings: course.strings.clone(),
        fonts: course.fonts.clone(),
        background_audio: course.background_audio.clone(),
        text_styles: course.text_styles.clone(),
        resources: Vec::new(),
        glossary: course.glossary.clone(),
        quizzes: Vec::new(),
        question_defaults: coursecraft_course::QuestionDefaults::default(),
        editor: course.editor.clone(),
        build_id: None,
        comments: Vec::new(),
        menu: None,
        languages: Vec::new(),
        shown: None,
        accepted_checks: Vec::new(),
    }
}

impl Default for HoverPreviewState {
    fn default() -> Self {
        Self {
            enabled: true,
            candidate: None,
            candidate_key: None,
            candidate_since: 0.0,
            play_started_at: None,
            last_pass: 0,
            last_canvas_pass: None,
            after_canvas: false,
            shown_on_canvas: false,
            revision: 0,
            slide_id: String::new(),
            prev_slide_cache: None,
            themed: None,
        }
    }
}

impl HoverPreviewState {
    /// Enable or disable live hover previews. Disabling clears any active preview.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.clear();
        }
    }

    /// Record that `target` is hovered during the current UI pass.
    pub fn hover(
        &mut self,
        ctx: &egui::Context,
        target: HoverTarget,
        revision: u64,
        slide_id: &str,
    ) {
        if !self.enabled {
            self.clear();
            return;
        }
        let now = ctx.input(|i| i.time);
        let pass = ctx.cumulative_pass_nr();
        let after_canvas = self.last_canvas_pass == Some(pass);
        let key = target.key();
        if self.revision != revision
            || self.slide_id != slide_id
            || self.candidate_key.as_ref() != Some(&key)
        {
            let was_shown = self.shown_on_canvas && after_canvas;
            self.candidate = Some(target);
            self.candidate_key = Some(key);
            self.candidate_since = now;
            self.play_started_at = None;
            self.revision = revision;
            self.slide_id = slide_id.to_owned();
            self.shown_on_canvas = false;
            if was_shown {
                ctx.request_repaint();
            }
            ctx.request_repaint_after(Duration::from_millis(160));
        } else {
            let payload_changed = self.candidate.as_ref() != Some(&target);
            if payload_changed {
                self.candidate = Some(target);
            }
            let elapsed = now - self.candidate_since;
            if !elapsed.is_finite() || elapsed < SETTLE_DELAY_SECS {
                let remaining = (SETTLE_DELAY_SECS - elapsed).clamp(0.0, SETTLE_DELAY_SECS);
                let wait_ms = ((remaining * 1000.0) as u64).saturating_add(10);
                ctx.request_repaint_after(Duration::from_millis(wait_ms));
            } else if payload_changed
                || matches!(self.candidate, Some(HoverTarget::Transition(Some(_))))
                || (after_canvas && !self.shown_on_canvas)
            {
                ctx.request_repaint();
            }
        }
        self.after_canvas = after_canvas;
        self.last_pass = pass;
    }

    /// Return the active hover preview if it was refreshed and has settled.
    pub fn active(
        &mut self,
        now: f64,
        pass: u64,
        revision: u64,
        slide_id: &str,
    ) -> Option<&HoverTarget> {
        self.last_canvas_pass = Some(pass);
        self.shown_on_canvas = false;
        if !self.enabled {
            self.clear();
            return None;
        }
        self.candidate.as_ref()?;
        let alive = if self.after_canvas {
            self.last_pass.saturating_add(1) >= pass
        } else {
            self.last_pass == pass
        };
        if self.revision != revision || self.slide_id != slide_id || !alive {
            self.clear();
            return None;
        }
        if now - self.candidate_since >= SETTLE_DELAY_SECS {
            self.shown_on_canvas = true;
            if self.play_started_at.is_none() {
                self.play_started_at = Some(self.candidate_since + SETTLE_DELAY_SECS);
            }
            self.candidate.as_ref()
        } else {
            None
        }
    }

    /// The course to draw while a theme, font pair or slide design is previewed: the visible
    /// slide exactly as picking it would leave it. `None` for other previews.
    /// Worked out once per hovered item, revision and slide.
    #[cfg(test)]
    pub fn themed_course(
        &mut self,
        course: &Course,
        target: &HoverTarget,
        revision: u64,
        slide_id: &str,
    ) -> Option<Arc<Course>> {
        self.themed_course_with_media(course, target, revision, slide_id, (0, 0))
    }

    /// As [`Self::themed_course`], also keyed on the editor media fingerprint so newly loaded
    /// picture sizes refresh full-bleed design previews immediately.
    pub fn themed_course_with_media(
        &mut self,
        course: &Course,
        target: &HoverTarget,
        revision: u64,
        slide_id: &str,
        media_fp: (usize, u64),
    ) -> Option<Arc<Course>> {
        let key = target.key();
        let target_params = match target {
            HoverTarget::SlideDesign { params, .. } => Some(params),
            _ => None,
        };
        let fresh = self.themed.as_ref().is_some_and(|c| {
            c.key == key
                && c.revision == revision
                && c.slide_id == slide_id
                && c.media_fp == media_fp
                && c.params.as_ref() == target_params
        });
        if !fresh {
            let themed = if let HoverTarget::SlideDesign { params, .. } = target {
                // The command a pick runs, on a copy of the open slide only.
                let mut session = coursecraft_engine::Session::new(only_slide(course, slide_id));
                session
                    .execute("slide.set_design", params)
                    .ok()
                    .map(|_| Arc::new(session.course))
            } else {
                let theme = hovered_theme(&course.theme, target)?;
                coursecraft_engine::apply_theme(&only_slide(course, slide_id), &theme)
                    .ok()
                    .map(|(course, _)| Arc::new(course))
            };
            self.themed = Some(ThemedCache {
                key,
                revision,
                slide_id: slide_id.to_owned(),
                media_fp,
                params: target_params.cloned(),
                course: themed,
            });
        }
        self.themed.as_ref()?.course.clone()
    }

    /// The course the last theme preview drew from.
    #[cfg(test)]
    pub(crate) fn previewed_course(&self) -> Option<Arc<Course>> {
        self.themed.as_ref()?.course.clone()
    }

    /// Timestamp when the settled hover preview began playing.
    #[must_use]
    pub fn play_started_at(&self) -> Option<f64> {
        self.play_started_at
    }

    /// Return the cached composed items and background for the slide immediately
    /// preceding `current_slide_id` (or empty items + course theme background if
    /// on the first slide), composing at most once per `(revision, current_slide_id)`.
    pub fn prev_slide_for_transition(
        &mut self,
        course: &Course,
        current_slide_id: &str,
        revision: u64,
    ) -> (&[DrawItem], &Color) {
        let needs_rebuild = !self
            .prev_slide_cache
            .as_ref()
            .is_some_and(|c| c.revision == revision && c.slide_id == current_slide_id);
        if needs_rebuild {
            self.prev_slide_cache = None;
        }
        let cache = self.prev_slide_cache.get_or_insert_with(|| {
            let mut prev_slide = None;
            let mut found = false;
            for s in course.slides() {
                if s.id == current_slide_id {
                    found = true;
                    break;
                }
                prev_slide = Some(s);
            }
            let prev_slide = if found { prev_slide } else { None };
            let (items, bg) = if let Some(prev) = prev_slide {
                let composed =
                    coursecraft_render::compose_authoring_layers(course, prev, None, &[], false);
                let bg = coursecraft_render::slide_background_with_override(
                    course,
                    prev,
                    &AuthoringPreviewOverride::default(),
                )
                .clone();
                (Arc::from(composed), bg)
            } else {
                (Arc::from(Vec::new()), course.theme.background.clone())
            };
            PrevSlideCache {
                revision,
                slide_id: current_slide_id.to_owned(),
                items,
                bg,
            }
        });
        (&cache.items, &cache.bg)
    }

    /// End-of-pass cleanup after all panels have rendered.
    ///
    /// Clears a hover candidate from a panel drawn after the canvas if that
    /// panel did not refresh it this pass, and requests a repaint when the
    /// canvas just painted it so the slide restores on the next frame.
    pub fn end_pass(&mut self, ctx: &egui::Context) {
        if self.candidate.is_none() {
            return;
        }
        let pass = ctx.cumulative_pass_nr();
        if self.last_pass != pass {
            let needs_restore = self.shown_on_canvas;
            self.clear();
            if needs_restore {
                ctx.request_repaint();
            }
        }
    }

    /// Clear any pending or active hover preview immediately.
    pub fn clear(&mut self) {
        self.candidate = None;
        self.candidate_key = None;
        self.candidate_since = 0.0;
        self.play_started_at = None;
        self.after_canvas = false;
        self.shown_on_canvas = false;
        self.prev_slide_cache = None;
        self.themed = None;
    }
}
