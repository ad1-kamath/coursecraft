//! Quizzes with their own results slide, the quiz that reports to the LMS and the
//! course's defaults for new questions. See `docs/spec/course-model.md`, "Quiz options".

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::questions::Question;
use super::types::{BankDraw, Course, QuizSettings, QuizTracking, Slide};

/// The largest pass mark in points.
pub const MAX_PASSING_POINTS: u32 = 1_000_000;

/// The most times a quiz can be allowed to be taken.
pub const MAX_QUIZ_ATTEMPTS: u32 = 100;

/// Longest time limit of a quiz, in seconds (one day).
pub const MAX_QUIZ_TIME_LIMIT_S: u32 = 86_400;
/// Shortest time limit of a quiz, in seconds.
pub const MIN_QUIZ_TIME_LIMIT_S: u32 = 10;
/// Most points a wrong answer may take off.
pub const MAX_QUESTION_PENALTY: u32 = 1000;
/// Most quizzes with their own results slide in one course.
pub const MAX_QUIZ_SETS: usize = 100;

/// A quiz with its own results slide: the questions it scores, its pass mark and its
/// options. A course without any keeps the one course-wide quiz (`Course::quiz`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuizSet {
    pub id: String,
    pub title: String,
    /// The results slide: `submit_results`, `retry_quiz` and `review_quiz` on it act on
    /// this quiz only.
    pub slide: String,
    /// The question slides this quiz scores. A draw slide's id stands for every question
    /// it draws.
    pub questions: Vec<String>,
    pub settings: QuizSettings,
}

/// What a new question starts with, in place of the built-in values. An unset field
/// keeps the built-in value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionDefaults {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub penalty: Option<u32>,
    /// Attempts allowed; 0 = unlimited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempts: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shuffle: Option<bool>,
}

impl QuestionDefaults {
    /// Whether nothing is set: omitted from `course.json`.
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Give a newly made question these values. Each setting applies only when the
    /// question has it.
    pub fn apply(&self, question: &mut Question) {
        if let Some(points) = self.points
            && question.shows_points()
        {
            question.points = points;
        }
        if let Some(penalty) = self.penalty
            && question.shows_penalty()
        {
            question.penalty = penalty;
        }
        if let Some(attempts) = self.attempts
            && question.shows_attempts()
        {
            question.attempts = attempts;
        }
        if let Some(shuffle) = self.shuffle
            && question.shows_shuffle()
        {
            question.shuffle = shuffle;
        }
    }
}

impl Course {
    /// The quiz called `id`, among those with their own results slide.
    #[must_use]
    pub fn quiz_set(&self, id: &str) -> Option<&QuizSet> {
        self.quizzes.iter().find(|quiz| quiz.id == id)
    }

    /// The quiz whose results slide is `slide`. `None` is the course-wide quiz.
    #[must_use]
    pub fn quiz_set_of_results_slide(&self, slide: &str) -> Option<&QuizSet> {
        self.quizzes.iter().find(|quiz| quiz.slide == slide)
    }

    /// The quiz that sends its score and pass or fail to the LMS; `None` is the
    /// course-wide quiz.
    ///
    /// 1. With quiz-result tracking on, the quiz of the slide it names, or the
    ///    course-wide quiz when it names none or a slide of no quiz.
    /// 2. Otherwise the course-wide quiz when a results slide belongs to no quiz.
    /// 3. Otherwise the quiz whose results slide comes last in the course.
    #[must_use]
    pub fn reporting_quiz_set(&self) -> Option<&QuizSet> {
        if self.quizzes.is_empty() {
            return None;
        }
        if let Some(QuizTracking { slide }) = &self.tracking.quiz {
            return slide
                .as_deref()
                .and_then(|id| self.quiz_set_of_results_slide(id));
        }
        if self
            .results_slides()
            .any(|slide| self.quiz_set_of_results_slide(&slide.id).is_none())
        {
            return None;
        }
        self.slides()
            .filter_map(|slide| self.quiz_set_of_results_slide(&slide.id))
            .last()
    }

    /// The settings of the quiz that reports to the LMS (see
    /// [`Course::reporting_quiz_set`]).
    #[must_use]
    pub fn reporting_quiz(&self) -> Option<QuizSettings> {
        match self.reporting_quiz_set() {
            Some(quiz) => Some(quiz.settings),
            None => self.quiz,
        }
    }

    /// The most points a learner can get in `quiz` (`None` is the course-wide quiz), with
    /// the best questions its draws can pick from the banks. What draws of the same bank
    /// can pick together is counted, so the number is never too low.
    #[must_use]
    pub fn quiz_most_points(&self, quiz: Option<&QuizSet>) -> u64 {
        let mut most: u64 = 0;
        let mut draws: BTreeMap<&str, Vec<&BankDraw>> = BTreeMap::new();
        for slide in self
            .slides()
            .filter(|slide| quiz.is_none_or(|quiz| quiz.questions.contains(&slide.id)))
        {
            match &slide.draw {
                Some(draw) => draws.entry(draw.bank.as_str()).or_default().push(draw),
                None => most = most.saturating_add(slide_points(slide)),
            }
        }
        for (bank, draws) in draws {
            most = most.saturating_add(self.best_draw_points(bank, &draws));
        }
        most
    }

    /// The most points `draws`, all of the bank `id`, can bring together.
    fn best_draw_points(&self, id: &str, draws: &[&BankDraw]) -> u64 {
        let Some(bank) = self.bank(id) else { return 0 };
        // What a draw outside the quiz always includes is kept for that one.
        let reserved: BTreeSet<&str> = self
            .slides()
            .filter_map(|slide| slide.draw.as_ref())
            .filter(|draw| draw.bank == id && !draws.iter().any(|own| std::ptr::eq(*own, *draw)))
            .flat_map(|draw| draw.always.iter().map(String::as_str))
            .collect();
        let room = draws
            .iter()
            .fold(0usize, |sum, draw| sum.saturating_add(draw.count as usize));
        let names = |ids: &[String], unit: &[&Slide]| unit.iter().any(|s| ids.contains(&s.id));
        // The questions every draw of the quiz includes take their room first, when they
        // fit; the best of the others fill the rest.
        let mut always = (0usize, 0u64);
        let mut free: Vec<(usize, u64)> = Vec::new();
        for unit in draw_units(&bank.slides) {
            let unit: Vec<&Slide> = unit.iter().filter_map(|i| bank.slides.get(*i)).collect();
            let points = unit
                .iter()
                .fold(0u64, |sum, slide| sum.saturating_add(slide_points(slide)));
            let mut open = draws.iter().filter(|draw| !names(&draw.never, &unit));
            if open.clone().any(|draw| names(&draw.always, &unit)) {
                always.0 = always.0.saturating_add(unit.len());
                always.1 = always.1.saturating_add(points);
            } else if open.next().is_some()
                && !unit.iter().any(|s| reserved.contains(s.id.as_str()))
            {
                free.push((unit.len(), points));
            }
        }
        match room.checked_sub(always.0) {
            Some(left) => always.1.saturating_add(best_points(&free, left)),
            // More than fits is an error of its own; count it all.
            None => always.1,
        }
    }

    /// Forget slides that are gone: a quiz without its results slide or without any
    /// question goes, the others lose the missing questions, and draws lose the bank
    /// questions they always or never include.
    pub fn drop_quiz_references(&mut self, gone: impl Fn(&str) -> bool) {
        self.quizzes.retain_mut(|quiz| {
            quiz.questions.retain(|id| !gone(id));
            !gone(&quiz.slide) && !quiz.questions.is_empty()
        });
        for slide in self
            .scenes
            .iter_mut()
            .flat_map(|scene| scene.slides.iter_mut())
        {
            if let Some(draw) = &mut slide.draw {
                draw.always.retain(|id| !gone(id));
                draw.never.retain(|id| !gone(id));
            }
        }
    }
}

/// The points the question of `slide` adds to a quiz at best.
fn slide_points(slide: &Slide) -> u64 {
    slide
        .question
        .as_ref()
        .filter(|question| question.counts_toward_score())
        .map_or(0, |question| u64::from(question.max_points()))
}

/// The most points of `units` (how many questions, their points), each used at most once,
/// with at most `room` questions.
fn best_points(units: &[(usize, u64)], room: usize) -> u64 {
    if units.iter().all(|(size, _)| *size == 1) {
        let mut points: Vec<u64> = units.iter().map(|(_, points)| *points).collect();
        points.sort_unstable_by(|a, b| b.cmp(a));
        return points
            .iter()
            .take(room)
            .fold(0u64, |sum, n| sum.saturating_add(*n));
    }
    let all = units
        .iter()
        .fold(0usize, |sum, (size, _)| sum.saturating_add(*size));
    let room = room.min(all);
    // The most points by the number of questions, at most.
    let mut best = vec![0u64; room.saturating_add(1)];
    for (size, points) in units {
        for total in (*size..=room).rev() {
            let with = total
                .checked_sub(*size)
                .and_then(|rest| best.get(rest).copied())
                .unwrap_or(0)
                .saturating_add(*points);
            if let Some(slot) = best.get_mut(total) {
                *slot = (*slot).max(with);
            }
        }
    }
    best.last().copied().unwrap_or(0)
}

/// The parts of a bank a draw takes whole: a question on its own, or the questions that
/// share a `draw_group`, as indices into `slides`. Parts are listed by first question,
/// and the questions of a part keep the bank's order.
#[must_use]
pub fn draw_units(slides: &[Slide]) -> Vec<Vec<usize>> {
    let mut units: Vec<Vec<usize>> = Vec::new();
    let mut by_group: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, slide) in slides.iter().enumerate() {
        let group = slide
            .question
            .as_ref()
            .map_or("", |q| q.draw_group.as_str());
        if group.is_empty() {
            units.push(vec![i]);
            continue;
        }
        if let Some(unit) = by_group.get(group).and_then(|at| units.get_mut(*at)) {
            unit.push(i);
        } else {
            by_group.insert(group, units.len());
            units.push(vec![i]);
        }
    }
    units
}

/// The largest total of `sizes`, each used at most once, that is not above `target`.
#[must_use]
pub fn best_draw_total(sizes: &[usize], target: usize) -> usize {
    let target = target.min(sizes.iter().fold(0usize, |sum, n| sum.saturating_add(*n)));
    let mut reach = vec![false; target.saturating_add(1)];
    if let Some(first) = reach.first_mut() {
        *first = true;
    }
    for &size in sizes {
        for total in (size..=target).rev() {
            let from = total
                .checked_sub(size)
                .and_then(|i| reach.get(i).copied())
                .unwrap_or(false);
            if from && let Some(slot) = reach.get_mut(total) {
                *slot = true;
            }
        }
    }
    reach.iter().rposition(|ok| *ok).unwrap_or(0)
}

impl crate::Course {
    /// Whether what was reported so far is progress to save at once: other completion
    /// options look at it, or a submitted quiz uses up one of its attempts.
    #[must_use]
    pub fn reports_are_progress(&self) -> bool {
        self.tracking.reports_are_progress()
            || self
                .quiz
                .iter()
                .chain(self.quizzes.iter().map(|quiz| &quiz.settings))
                .any(|settings| settings.attempts > 0)
    }
}
