//! Built-in variable values and their change events (see `docs/spec/triggers.md`,
//! "Built-in variables").
//!
//! The list of built-ins lives in `coursecraft_course::BUILTINS`;
//! [`Player::builtin_value`] matches on every [`Builtin`], so a new built-in
//! does not compile until it has a value here.

use coursecraft_course::{Builtin, Event, Value};

use crate::Player;
use crate::run::Queue;

/// Runtime-only time the learner has spent, counted on ticks while the
/// player runs (not while paused or reviewing). Never in suspend data.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct TimeSpent {
    pub course_ms: u64,
    /// Scene index (course order) -> milliseconds.
    pub scenes: std::collections::BTreeMap<usize, u64>,
    /// Slide id -> milliseconds.
    pub slides: std::collections::BTreeMap<String, u64>,
}

impl TimeSpent {
    /// Whether nothing has been counted: omitted from serialised state.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.course_ms == 0 && self.scenes.is_empty() && self.slides.is_empty()
    }
}

fn number<T: Into<f64>>(n: T) -> Value {
    Value::Number(n.into())
}

fn count(n: usize) -> Value {
    Value::Number(n as f64)
}

/// `floor(part * 100 / total)`, clamped to 100; 0 when `total` is 0.
fn percent(part: usize, total: usize) -> Value {
    let p = (part as u64)
        .saturating_mul(100)
        .checked_div(total as u64)
        .unwrap_or(0)
        .min(100);
    Value::Number(p as f64)
}

impl Player<'_> {
    /// Scene index (course order) of each play-order slide. A drawn bank
    /// question belongs to the scene it is drawn into.
    pub(crate) fn play_scenes(&self) -> Vec<Option<usize>> {
        let scene_of = |id: &str| {
            self.course
                .scenes
                .iter()
                .position(|sc| sc.slides.iter().any(|s| s.id == id))
        };
        // A drawn bank slide takes the scene of the draw slide that drew it.
        let origins: std::collections::BTreeMap<&str, &str> =
            crate::draw::play_order_with_origin(self.course, self.st.draw_seed)
                .into_iter()
                .filter_map(|(slide, origin)| Some((slide.id.as_str(), origin?.id.as_str())))
                .collect();
        let mut current = None;
        self.slides
            .iter()
            .map(|slide| {
                let own = scene_of(&slide.id)
                    .or_else(|| origins.get(slide.id.as_str()).and_then(|o| scene_of(o)));
                if own.is_some() {
                    current = own;
                }
                current
            })
            .collect()
    }

    /// Scene index (course order) of play-order slide `index`.
    pub(crate) fn play_scene_of(&self, index: usize) -> Option<usize> {
        self.play_scenes().get(index).copied().flatten()
    }

    /// The current slide's scene index and its 1-based position among the
    /// play-order slides of that scene; `None` before `start`.
    fn scene_position(&self, scenes: &[Option<usize>]) -> Option<(usize, usize)> {
        if !self.st.started {
            return None;
        }
        let scene = (*scenes.get(self.st.slide)?)?;
        let position = scenes
            .get(..=self.st.slide)?
            .iter()
            .filter(|s| **s == Some(scene))
            .count();
        Some((scene, position))
    }

    fn is_viewed(&self, index: usize) -> bool {
        self.slides
            .get(index)
            .is_some_and(|s| self.st.visited.contains(&s.id))
    }

    fn started_slide(&self) -> Option<&coursecraft_course::Slide> {
        if self.st.started {
            self.current_slide()
        } else {
            None
        }
    }

    pub(crate) fn score_percent(&self) -> u64 {
        let (raw, max) = self.score_points_and_max();
        if max == 0 {
            // BH-B5: graded questions exist but are worth 0 points in total,
            // so the points share is meaningless. The percent is then the
            // share of graded questions answered correctly (all correct =
            // 100, otherwise proportional, unanswered counts as not
            // correct). With no graded questions at all it stays 100, as
            // for a course without questions.
            let (correct, total) = self.graded_correct_and_total();
            if total == 0 {
                100
            } else {
                correct
                    .saturating_mul(100)
                    .checked_div(total)
                    .unwrap_or(0)
                    .min(100)
            }
        } else {
            raw.saturating_mul(100)
                .checked_div(max)
                .unwrap_or(100)
                .min(100)
        }
    }

    fn current_answer(&self) -> Option<&crate::Answer> {
        let slide = self.started_slide()?;
        slide.question.as_ref()?;
        self.st.answers.get(&slide.id)
    }

    /// The current value of built-in `b`.
    #[must_use]
    pub fn builtin_value(&self, b: Builtin) -> Value {
        let scenes = || self.play_scenes();
        let in_menu = |i: &usize| {
            self.slides
                .get(*i)
                .is_some_and(|s| !self.course.hidden_from_menu(s))
        };
        match b {
            Builtin::CourseTitle => Value::Text(self.course.title.clone()),
            Builtin::CourseId => Value::Text(self.course.id.clone()),
            Builtin::CourseDate => Value::Text(self.st.host.date.clone().unwrap_or_default()),
            Builtin::CourseSlideNumber => count(if self.st.started {
                self.st.slide.saturating_add(1)
            } else {
                0
            }),
            Builtin::CourseTotalSlides => count(self.slides.len()),
            Builtin::CourseSlidesViewed => count(
                (0..self.slides.len())
                    .filter(|i| self.is_viewed(*i))
                    .count(),
            ),
            Builtin::CourseProgress => percent(
                (0..self.slides.len())
                    .filter(|i| self.is_viewed(*i))
                    .count(),
                self.slides.len(),
            ),
            Builtin::CourseTotalScenes => count(self.course.scenes.len()),
            Builtin::CourseScenesViewed => {
                let scenes = scenes();
                let mut seen: Vec<usize> = (0..self.slides.len())
                    .filter(|i| self.is_viewed(*i))
                    .filter_map(|i| scenes.get(i).copied().flatten())
                    .collect();
                seen.sort_unstable();
                seen.dedup();
                count(seen.len())
            }
            Builtin::CourseScorePoints => number(self.score_points_and_max().0 as f64),
            Builtin::CourseScorePercent => number(self.score_percent() as f64),
            Builtin::CourseTimeSpentMs => number(self.st.time_spent.course_ms as f64),
            Builtin::SceneNumber => count(
                self.scene_position(&scenes())
                    .map_or(0, |(s, _)| s.saturating_add(1)),
            ),
            Builtin::SceneTitle => Value::Text(
                self.scene_position(&scenes())
                    .and_then(|(s, _)| self.course.scenes.get(s))
                    .map(|s| s.title.clone())
                    .unwrap_or_default(),
            ),
            Builtin::SceneSlideNumber => {
                count(self.scene_position(&scenes()).map_or(0, |(_, n)| n))
            }
            Builtin::SceneTotalSlides | Builtin::SceneSlidesViewed | Builtin::SceneProgress => {
                let scenes = scenes();
                let here = self.scene_position(&scenes).map(|(s, _)| s);
                let members: Vec<usize> = (0..self.slides.len())
                    .filter(|i| here.is_some() && scenes.get(*i).copied().flatten() == here)
                    .collect();
                let viewed = members.iter().filter(|i| self.is_viewed(**i)).count();
                match b {
                    Builtin::SceneTotalSlides => count(members.len()),
                    Builtin::SceneSlidesViewed => count(viewed),
                    _ => percent(viewed, members.len()),
                }
            }
            Builtin::SceneTimeSpentMs => number(
                self.slide_cache
                    .scene
                    .filter(|_| self.st.started)
                    .and_then(|s| self.st.time_spent.scenes.get(&s).copied())
                    .unwrap_or(0) as f64,
            ),
            Builtin::SlideId => Value::Text(
                self.started_slide()
                    .map(|s| s.id.clone())
                    .unwrap_or_default(),
            ),
            Builtin::SlideTitle => Value::Text(
                self.started_slide()
                    .map(|s| s.title.clone())
                    .unwrap_or_default(),
            ),
            Builtin::SlideReference => Value::Text(
                self.scene_position(&scenes())
                    .map(|(s, n)| format!("{}.{n}", s.saturating_add(1)))
                    .unwrap_or_default(),
            ),
            Builtin::SlideElapsedMs => number(self.st.base.ms),
            Builtin::SlideTimeSpentMs => number(
                self.started_slide()
                    .and_then(|s| self.st.time_spent.slides.get(&s.id).copied())
                    .unwrap_or(0) as f64,
            ),
            Builtin::MenuSlideNumber => count(if self.st.started && in_menu(&self.st.slide) {
                (0..=self.st.slide).filter(in_menu).count()
            } else {
                0
            }),
            Builtin::MenuTotalSlides => count((0..self.slides.len()).filter(in_menu).count()),
            Builtin::MenuSlidesViewed => count(
                (0..self.slides.len())
                    .filter(in_menu)
                    .filter(|i| self.is_viewed(*i))
                    .count(),
            ),
            Builtin::MenuProgress => percent(
                (0..self.slides.len())
                    .filter(in_menu)
                    .filter(|i| self.is_viewed(*i))
                    .count(),
                (0..self.slides.len()).filter(in_menu).count(),
            ),
            Builtin::QuestionAnswered => Value::Bool(self.current_answer().is_some()),
            Builtin::QuestionCorrect => {
                Value::Bool(self.current_answer().is_some_and(|a| a.correct))
            }
            Builtin::QuestionAttempts => number(self.current_answer().map_or(0, |a| a.attempts)),
            Builtin::QuestionPoints => number(self.current_answer().map_or(0, |a| a.points)),
            Builtin::QuizPassed => Value::Bool(
                self.course
                    .quiz
                    .is_some_and(|qz| self.score_percent() >= u64::from(qz.passing_percent)),
            ),
            Builtin::QuizPassingPercent => number(
                self.course
                    .quiz
                    .map_or(0.0, |qz| f64::from(qz.passing_percent)),
            ),
            Builtin::QuizPassingPoints => {
                // The fewest points that pass: ceil(max * passing / 100).
                let points = self.course.quiz.map_or(0, |qz| {
                    let (_, max) = self.score_points_and_max();
                    max.saturating_mul(u64::from(qz.passing_percent))
                        .saturating_add(99)
                        / 100
                });
                number(points as f64)
            }
            Builtin::QuizMaxPoints => number(self.score_points_and_max().1 as f64),
            Builtin::QuizAttempts => number(self.st.quiz_attempts),
            Builtin::QuizReviewing => Value::Bool(self.st.reviewing_from.is_some()),
            Builtin::LearnerName => {
                Value::Text(self.st.host.learner_name.clone().unwrap_or_default())
            }
            Builtin::PlayerLanguage => {
                Value::Text(self.course.language.clone().unwrap_or_default())
            }
            Builtin::PlayerRightToLeft => Value::Bool(
                self.course
                    .language
                    .as_deref()
                    .and_then(coursecraft_course::normalize_language_tag)
                    .as_deref()
                    .is_some_and(coursecraft_course::language_is_right_to_left),
            ),
        }
    }

    /// The value change events compare: clocks move in whole seconds.
    fn watched_value(&self, b: Builtin) -> Value {
        match self.builtin_value(b) {
            Value::Number(ms) if b.is_clock() => Value::Number((ms / 1000.0).floor() * 1000.0),
            v => v,
        }
    }

    /// Queue `variable_changes` for every built-in a trigger on this slide
    /// listens to whose value moved since the last look. The first look after
    /// entering a slide only records the values.
    pub(crate) fn queue_builtin_changes(&mut self, q: &mut Queue) {
        if self.slide_cache.builtins.is_empty() {
            return;
        }
        let mut changed = Vec::new();
        let mut watched = std::mem::take(&mut self.slide_cache.builtins);
        for (b, seen) in &mut watched {
            let now = self.watched_value(*b);
            if seen.as_ref().is_some_and(|old| *old != now) {
                changed.push(*b);
            }
            *seen = Some(now);
        }
        self.slide_cache.builtins = watched;
        for b in changed {
            self.push(
                q,
                Event::VariableChanges {
                    variable: b.name().to_owned(),
                },
            );
        }
    }

    /// Current raw milliseconds for a clock built-in (`b.is_clock()`).
    pub(crate) fn clock_builtin_ms(&self, b: Builtin) -> u64 {
        match b {
            Builtin::CourseTimeSpentMs => self.st.time_spent.course_ms,
            Builtin::SceneTimeSpentMs => self
                .slide_cache
                .scene
                .filter(|_| self.st.started)
                .and_then(|s| self.st.time_spent.scenes.get(&s).copied())
                .unwrap_or(0),
            Builtin::SlideElapsedMs => u64::from(self.st.base.ms),
            Builtin::SlideTimeSpentMs => self
                .started_slide()
                .and_then(|s| self.st.time_spent.slides.get(&s.id).copied())
                .unwrap_or(0),
            _ => 0,
        }
    }

    /// Count `dt` milliseconds of time spent on the current slide and scene.
    pub(crate) fn count_time_spent(&mut self, dt: u32) {
        if !self.st.started {
            return;
        }
        let dt = u64::from(dt);
        let scene = self.slide_cache.scene;
        let slide = self.current_slide().map(|s| s.id.clone());
        let spent = &mut self.st.time_spent;
        spent.course_ms = spent.course_ms.saturating_add(dt);
        if let Some(scene) = scene {
            let t = spent.scenes.entry(scene).or_default();
            *t = t.saturating_add(dt);
        }
        if let Some(slide) = slide {
            let t = spent.slides.entry(slide).or_default();
            *t = t.saturating_add(dt);
        }
    }
}
