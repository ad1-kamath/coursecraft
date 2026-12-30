//! Quiz options in the editor: the time limit and review of a quiz, quizzes with their own
//! results slide and the defaults for new questions (Course Info › Quiz), points off and
//! draw group (question settings), and what a draw always or never includes (Properties ›
//! Slide of a draw slide).

use coursecraft_course::{
    BankDraw, Course, MAX_PASSING_POINTS, MAX_QUESTION_PENALTY, MAX_QUIZ_ATTEMPTS,
    MAX_QUIZ_TIME_LIMIT_S, MIN_QUIZ_TIME_LIMIT_S, QuizSet, QuizSettings, Slide,
};
use egui::{Id, TextEdit, Ui};
use serde_json::{Value as Json, json};

use crate::Editor;
use crate::dialog_form::{Form, section};
use crate::grid_panel::committed_drag;

/// The time a new limit starts with: ten minutes.
const NEW_TIME_LIMIT_S: u32 = 600;
/// The limit a question starts with.
pub(crate) const NEW_QUESTION_LIMIT_S: u32 = 60;

/// A text field whose draft is kept while it is typed in. Returns the text once, when the
/// field is left and it changed.
fn committed_text(ui: &mut Ui, id: Id, current: &str, width: f32) -> Option<String> {
    let mut draft = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| current.to_owned());
    let response = crate::widgets::text_field(
        ui,
        TextEdit::singleline(&mut draft)
            .id_salt(id)
            .desired_width(width),
    );
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, draft));
        return None;
    }
    ui.data_mut(|d| d.remove::<String>(id));
    let text = draft.trim();
    (response.lost_focus() && text != current).then(|| text.to_owned())
}

/// The labels of the rows of [`settings_rows`], for a [`Form`].
fn settings_labels() -> [&'static str; 5] {
    [
        tl!("Passing score"),
        tl!("Pass mark"),
        tl!("Attempts"),
        tl!("Time limit"),
        tl!("Review"),
    ]
}

/// Minutes and seconds of a time limit. Returns the new limit once it is set.
fn limit_fields(ui: &mut Ui, id: Id, limit: u32) -> Option<u32> {
    let (_, minutes) = committed_drag(ui, id.with("minutes"), limit / 60, |d| {
        d.speed(0.1)
            .range(0..=MAX_QUIZ_TIME_LIMIT_S / 60)
            .suffix(tl!(" min"))
    });
    let (_, seconds) = committed_drag(ui, id.with("seconds"), limit % 60, |d| {
        d.speed(0.2).range(0..=59).suffix(tl!(" s"))
    });
    if minutes.is_none() && seconds.is_none() {
        return None;
    }
    let total = minutes
        .unwrap_or(limit / 60)
        .saturating_mul(60)
        .saturating_add(seconds.unwrap_or(limit % 60))
        .clamp(MIN_QUIZ_TIME_LIMIT_S, MAX_QUIZ_TIME_LIMIT_S);
    (total != limit).then_some(total)
}

/// The pass mark in points a quiz starts with: what its passing score in percent asks for,
/// of the most points it can give.
fn new_passing_points(course: &Course, quiz: Option<&QuizSet>, settings: QuizSettings) -> u32 {
    let points = course
        .quiz_most_points(quiz)
        .saturating_mul(u64::from(settings.passing_percent.min(100)))
        .div_ceil(100);
    u32::try_from(points)
        .unwrap_or(MAX_PASSING_POINTS)
        .clamp(1, MAX_PASSING_POINTS)
}

/// The pass mark in points and the attempts of a quiz. Merges every changed
/// field into `patch`.
fn mark_rows(
    ui: &mut Ui,
    form: &Form,
    id: Id,
    course: &Course,
    quiz: Option<&QuizSet>,
    settings: QuizSettings,
    patch: &mut serde_json::Map<String, Json>,
) {
    form.row(ui, tl!("Pass mark"), |ui, _| {
        let mut in_points = settings.passing_points.is_some();
        if crate::widgets::checkbox(ui, &mut in_points, tl!("Pass by points"))
            .on_hover_text(tl!(
                "The learner passes with this many points. The passing score in percent is then not used."
            ))
            .changed()
        {
            let mark = in_points.then(|| new_passing_points(course, quiz, settings));
            patch.insert("passing_points".to_owned(), json!(mark));
        }
        if let Some(points) = settings.passing_points {
            let (_, set) = committed_drag(ui, id.with("points"), points, |d| {
                d.speed(1.0).range(1..=MAX_PASSING_POINTS)
            });
            if let Some(set) = set {
                patch.insert("passing_points".to_owned(), json!(set));
            }
        }
    });
    form.row(ui, tl!("Attempts"), |ui, _| {
        let (response, set) = committed_drag(ui, id.with("attempts"), settings.attempts, |d| {
            d.speed(0.1).range(0..=MAX_QUIZ_ATTEMPTS)
        });
        response.on_hover_text(tl!("How many times the quiz can be taken. 0 = unlimited."));
        if let Some(set) = set {
            patch.insert("attempts".to_owned(), json!(set));
        }
    });
}

/// The pass mark, attempts, time limit and review rows of a quiz. Merges every
/// changed field into `patch`.
fn settings_rows(
    ui: &mut Ui,
    form: &Form,
    id: Id,
    course: &Course,
    quiz: Option<&QuizSet>,
    settings: QuizSettings,
    patch: &mut serde_json::Map<String, Json>,
) {
    mark_rows(ui, form, id, course, quiz, settings, patch);
    form.row(ui, tl!("Time limit"), |ui, _| {
        let mut limited = settings.time_limit_s.is_some();
        if crate::widgets::checkbox(ui, &mut limited, tl!("Limit the time to answer"))
            .on_hover_text(tl!(
                "The clock starts at the first question. When it ends, the quiz is submitted with the answers given so far."
            ))
            .changed()
        {
            patch.insert(
                "time_limit_s".to_owned(),
                json!(limited.then_some(NEW_TIME_LIMIT_S)),
            );
        }
        if let Some(limit) = settings.time_limit_s
            && let Some(total) = limit_fields(ui, id, limit)
        {
            patch.insert("time_limit_s".to_owned(), json!(total));
        }
    });
    form.row_top(ui, tl!("Review"), |ui, _| {
        let mut show_correct = !settings.review_hide_correct;
        if crate::widgets::checkbox(ui, &mut show_correct, tl!("Show the correct answers"))
            .changed()
        {
            patch.insert("review_hide_correct".to_owned(), json!(!show_correct));
        }
        let mut only_wrong = settings.review_only_wrong;
        if crate::widgets::checkbox(ui, &mut only_wrong, tl!("Show only the wrong answers"))
            .changed()
        {
            patch.insert("review_only_wrong".to_owned(), json!(only_wrong));
        }
    });
}

/// Course Info › Quiz: time limit and review of the course-wide quiz.
pub(crate) fn show_course_quiz_options(editor: &mut Editor, ui: &mut Ui) {
    let Some(settings) = editor.session.course.quiz else {
        return;
    };
    let form = Form::new(ui, &settings_labels());
    let id = ui.make_persistent_id("course_quiz_options");
    let mut patch = serde_json::Map::new();
    settings_rows(
        ui,
        &form,
        id,
        &editor.session.course,
        None,
        settings,
        &mut patch,
    );
    if !patch.is_empty() {
        editor.run("course.set_quiz", Json::Object(patch));
    }
}

fn slide_label(slide: &Slide) -> &str {
    if slide.title.trim().is_empty() {
        &slide.id
    } else {
        &slide.title
    }
}

/// The slides a quiz can score, in course order: questions and draws.
fn question_slides(course: &Course) -> impl Iterator<Item = &Slide> {
    course
        .slides()
        .filter(|slide| slide.question.is_some() || slide.draw.is_some())
}

/// The questions a new quiz starts with: those between its results slide and the one
/// before, or every question when there are none.
pub(crate) fn questions_before(course: &Course, results: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for slide in course.slides() {
        if slide.id == results {
            break;
        }
        if slide.question.is_some() || slide.draw.is_some() {
            found.push(slide.id.clone());
        } else if course.slide_submits_results(slide) {
            found.clear();
        }
    }
    if found.is_empty() {
        found = question_slides(course).map(|s| s.id.clone()).collect();
    }
    found
}

/// Course Info › Quiz: the quizzes with their own results slide.
pub(crate) fn show_quiz_list(editor: &mut Editor, ui: &mut Ui) {
    section(ui, tl!("Quizzes with their own results slide"));
    crate::dialog_form::help(
        ui,
        tl!("Each one scores its own questions and has its own passing score."),
    );
    let course = &editor.session.course;
    let reporting = course.reporting_quiz_set().map(|quiz| quiz.id.clone());
    let mut actions: Vec<(&'static str, Json)> = Vec::new();
    for quiz in &course.quizzes {
        let id = ui.make_persistent_id(("quiz_set", &quiz.id));
        egui::CollapsingHeader::new(quiz.title.as_str())
            .id_salt(id)
            .show(ui, |ui| {
                if reporting.as_deref() == Some(quiz.id.as_str()) {
                    ui.weak(tl!("This quiz sends its score to the LMS"));
                }
                if let Some(found) = show_quiz_set(course, ui, id, quiz) {
                    actions.push(found);
                }
            });
    }
    let free: Vec<&Slide> = course
        .results_slides()
        .filter(|slide| course.quiz_set_of_results_slide(&slide.id).is_none())
        .filter(|slide| slide.question.is_none())
        .collect();
    let blocked = if question_slides(course).next().is_none() {
        Some(tl!("Add a question first"))
    } else if free.is_empty() {
        Some(tl!("Add a results slide first"))
    } else {
        None
    };
    ui.add_enabled_ui(blocked.is_none(), |ui| {
        let response = crate::widgets::styled_combo(ui, "quiz_set_add", 220.0)
            .selected_text(tl!("Add a quiz for a results slide…"))
            .show_ui(ui, |ui| {
                for slide in &free {
                    if ui.selectable_label(false, slide_label(slide)).clicked() {
                        actions.push((
                            "quiz.insert",
                            json!({
                                "slide": slide.id,
                                "questions": questions_before(course, &slide.id),
                            }),
                        ));
                        ui.close();
                    }
                }
            })
            .response;
        if let Some(reason) = blocked {
            response.on_disabled_hover_text(reason);
        }
    });
    for (command, params) in actions {
        editor.run(command, params);
    }
}

fn show_quiz_set(
    course: &Course,
    ui: &mut Ui,
    id: Id,
    quiz: &QuizSet,
) -> Option<(&'static str, Json)> {
    let mut patch = serde_json::Map::new();
    let [passing, mark, attempts, time, review] = settings_labels();
    let form = Form::new(
        ui,
        &[
            tl!("Name"),
            tl!("Results slide"),
            passing,
            mark,
            attempts,
            time,
            review,
            tl!("Questions"),
        ],
    );
    form.row(ui, tl!("Name"), |ui, width| {
        if let Some(title) = committed_text(ui, id.with("title"), &quiz.title, width.min(280.0))
            && !title.is_empty()
        {
            patch.insert("title".to_owned(), json!(title));
        }
    });
    form.row(ui, tl!("Results slide"), |ui, _| {
        let shown = course
            .slide(&quiz.slide)
            .map_or(quiz.slide.as_str(), slide_label);
        crate::widgets::styled_combo(ui, id.with("slide"), 220.0)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for slide in course.results_slides().filter(|slide| {
                    slide.question.is_none()
                        && (slide.id == quiz.slide
                            || course.quiz_set_of_results_slide(&slide.id).is_none())
                }) {
                    let selected = slide.id == quiz.slide;
                    if ui.selectable_label(selected, slide_label(slide)).clicked() && !selected {
                        patch.insert("slide".to_owned(), json!(slide.id));
                        ui.close();
                    }
                }
            });
    });
    form.row(ui, passing, |ui, _| {
        let (_, percent) =
            committed_drag(ui, id.with("passing"), quiz.settings.passing_percent, |d| {
                d.speed(1.0).range(0..=100).suffix("%")
            });
        if let Some(percent) = percent {
            patch.insert("passing_percent".to_owned(), json!(percent));
        }
    });
    settings_rows(ui, &form, id, course, Some(quiz), quiz.settings, &mut patch);
    form.row_top(ui, tl!("Questions"), |ui, _| {
        for slide in question_slides(course) {
            let mut on = quiz.questions.contains(&slide.id);
            let last = on && quiz.questions.len() == 1;
            if crate::widgets::checkbox_enabled(
                ui,
                !last,
                &mut on,
                slide_label(slide),
                tl!("A quiz needs at least one question"),
            )
            .changed()
            {
                let questions: Vec<&str> = question_slides(course)
                    .map(|s| s.id.as_str())
                    .filter(|s| {
                        if *s == slide.id {
                            on
                        } else {
                            quiz.questions.iter().any(|q| q == s)
                        }
                    })
                    .collect();
                patch.insert("questions".to_owned(), json!(questions));
            }
        }
    });
    if ui
        .button(tl!("Delete quiz"))
        .on_hover_text(tl!("The questions and the results slide stay"))
        .clicked()
    {
        return Some(("quiz.delete", json!({ "quiz": quiz.id })));
    }
    if patch.is_empty() {
        return None;
    }
    patch.insert("quiz".to_owned(), json!(quiz.id));
    Some(("quiz.update", Json::Object(patch)))
}

/// Course Info › Quiz: what a new question starts with. A value put back to the built-in
/// one is no longer stored.
pub(crate) fn show_question_defaults(editor: &mut Editor, ui: &mut Ui) {
    section(ui, tl!("New questions start with"));
    let defaults = editor.session.course.question_defaults;
    let built_in = coursecraft_course::scaffold::default_multiple_choice_question();
    let id = ui.make_persistent_id("question_defaults");
    let mut patch = serde_json::Map::new();
    let form = Form::new(
        ui,
        &[tl!("Points"), tl!("Points off when wrong"), tl!("Attempts")],
    );
    for (name, label, value, base, max) in [
        (
            "points",
            tl!("Points"),
            defaults.points,
            built_in.points,
            1000,
        ),
        (
            "penalty",
            tl!("Points off when wrong"),
            defaults.penalty,
            built_in.penalty,
            MAX_QUESTION_PENALTY,
        ),
        (
            "attempts",
            tl!("Attempts"),
            defaults.attempts,
            built_in.attempts,
            100,
        ),
    ] {
        form.row(ui, label, |ui, _| {
            let (response, value) = committed_drag(ui, id.with(name), value.unwrap_or(base), |d| {
                d.speed(1.0).range(0..=max)
            });
            if name == "attempts" {
                response.on_hover_text(tl!("0 = unlimited"));
            }
            if let Some(value) = value {
                patch.insert(name.to_owned(), json!((value != base).then_some(value)));
            }
        });
    }
    let mut shuffle = defaults.shuffle.unwrap_or(built_in.shuffle);
    if crate::widgets::checkbox(ui, &mut shuffle, tl!("Shuffle choices")).changed() {
        patch.insert(
            "shuffle".to_owned(),
            json!((shuffle != built_in.shuffle).then_some(shuffle)),
        );
    }
    if !patch.is_empty() {
        editor.run("course.set_question_defaults", Json::Object(patch));
    }
}

/// Points a wrong answer takes off, and, for a question in a bank, its draw group.
pub(crate) fn question_options_ui(
    editor: &mut Editor,
    ui: &mut Ui,
    slide: &Slide,
    committed: &mut bool,
) {
    let saved = slide.question.as_ref();
    if editor.ui.question.to_question().shows_penalty() {
        ui.label(tl!("Points off when wrong"));
        let response = ui
            .add(
                egui::DragValue::new(&mut editor.ui.question.penalty)
                    .speed(1.0)
                    .range(0..=MAX_QUESTION_PENALTY),
            )
            .on_hover_text(tl!(
                "Taken off the quiz score for a wrong answer. The score never goes below zero."
            ));
        let enter = response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (response.drag_stopped() || response.lost_focus() || enter)
            && Some(editor.ui.question.penalty) != saved.map(|q| q.penalty)
        {
            *committed = true;
        }
    }
    let mut limited = editor.ui.question.time_limit_s.is_some();
    if editor.ui.question.to_question().shows_time_limit() {
        if crate::widgets::checkbox(ui, &mut limited, tl!("Limit the time for this question"))
            .on_hover_text(tl!(
                "The clock runs while the question is on screen. When it ends, the answer is submitted as it stands and the question closes."
            ))
            .changed()
        {
            editor.ui.question.time_limit_s = limited.then_some(NEW_QUESTION_LIMIT_S);
            *committed = true;
        }
        let limit_id = ui.scope_id().with(("question-limit", &slide.id));
        if let Some(limit) = editor.ui.question.time_limit_s
            && let Some(total) = limit_fields(ui, limit_id, limit)
        {
            editor.ui.question.time_limit_s = Some(total);
            *committed = true;
        }
    }
    if editor.session.course.bank_slide(&slide.id).is_some() {
        ui.label(tl!("Draw group"));
        let response = crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut editor.ui.question.draw_group)
                .id_salt("question_draw_group")
                .desired_width(120.0),
        )
        .on_hover_text(tl!(
            "Questions of the bank with the same group name are drawn together or not at all"
        ));
        if response.lost_focus() {
            let group = editor.ui.question.draw_group.trim().to_owned();
            if Some(group.as_str()) != saved.map(|q| q.draw_group.as_str()) {
                *committed = true;
            }
            editor.ui.question.draw_group = group;
        }
    }
}

/// How a draw treats one question of its bank.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DrawRule {
    Random,
    Always,
    Never,
}

impl DrawRule {
    fn label(self) -> &'static str {
        match self {
            Self::Random => "At random",
            Self::Always => "Always include",
            Self::Never => "Never include",
        }
    }
}

/// The questions of a draw's bank, each drawn at random, always or never.
pub(crate) fn show_draw_rules(
    course: &Course,
    ui: &mut Ui,
    slide_id: &str,
    draw: &BankDraw,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let Some(bank) = course.banks.iter().find(|bank| bank.id == draw.bank) else {
        return;
    };
    if bank.slides.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(tl!("Always or never include"))
        .id_salt(("draw_rules", slide_id))
        .show(ui, |ui| {
            for slide in &bank.slides {
                let now = if draw.always.contains(&slide.id) {
                    DrawRule::Always
                } else if draw.never.contains(&slide.id) {
                    DrawRule::Never
                } else {
                    DrawRule::Random
                };
                ui.label(slide_label(slide));
                crate::widgets::styled_combo(ui, ("draw_rule", slide_id, &slide.id), 140.0)
                    .selected_text(tl!(now.label()))
                    .show_ui(ui, |ui| {
                        for rule in [DrawRule::Random, DrawRule::Always, DrawRule::Never] {
                            if ui
                                .selectable_label(rule == now, tl!(rule.label()))
                                .clicked()
                                && rule != now
                            {
                                actions.push((
                                    "draw.update",
                                    draw_rule_params(slide_id, draw, &slide.id, rule),
                                ));
                                ui.close();
                            }
                        }
                    });
            }
        });
}

fn draw_rule_params(slide_id: &str, draw: &BankDraw, question: &str, rule: DrawRule) -> Json {
    let list = |ids: &[String], add: bool| -> Vec<String> {
        ids.iter()
            .filter(|id| id.as_str() != question)
            .cloned()
            .chain(add.then(|| question.to_owned()))
            .collect()
    };
    json!({
        "slide": slide_id,
        "always": list(&draw.always, rule == DrawRule::Always),
        "never": list(&draw.never, rule == DrawRule::Never),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn course() -> Course {
        let slide = |id: &str, results: bool, question: bool| {
            let mut slide = json!({ "id": id, "title": id, "objects": [] });
            if results {
                slide["triggers"] = json!([{ "when": { "event": "timeline_starts" },
                    "action": { "action": "submit_results" } }]);
            }
            if question {
                slide["question"] = json!({ "kind": "true_false", "prompt": "P", "choices": [
                    { "id": "true", "text": "True", "correct": true },
                    { "id": "false", "text": "False" }] });
            }
            slide
        };
        serde_json::from_value(json!({ "schema_version": 1, "id": "c", "title": "C",
            "scenes": [{ "id": "sc", "title": "Sc", "slides": [
                slide("r0", true, false), slide("q1", false, true), slide("q2", false, true),
                slide("r1", true, false), slide("q3", false, true), slide("r2", true, false)
            ] }] }))
        .expect("course")
    }

    #[test]
    fn a_new_quiz_starts_with_the_questions_since_the_last_results_slide() {
        let course = course();
        assert_eq!(questions_before(&course, "r1"), ["q1", "q2"]);
        assert_eq!(questions_before(&course, "r2"), ["q3"]);
        // Nothing before the first one: every question.
        assert_eq!(questions_before(&course, "r0"), ["q1", "q2", "q3"]);
    }

    #[test]
    fn a_pass_mark_in_points_starts_where_the_percentage_is() {
        let mut course = course();
        let most = u32::try_from(course.quiz_most_points(None)).expect("points");
        assert!(most > 0);
        let mark = |course: &Course, percent: u8| {
            let settings = QuizSettings {
                passing_percent: percent,
                ..QuizSettings::default()
            };
            new_passing_points(course, None, settings)
        };
        assert_eq!(mark(&course, 100), most);
        assert_eq!(mark(&course, 50), most.div_ceil(2));
        assert_eq!(mark(&course, 0), 1);
        course.scenes[0].slides.clear();
        assert_eq!(mark(&course, 80), 1, "no question yet");
    }

    #[test]
    fn a_question_is_in_one_draw_list_at_a_time() {
        let draw: BankDraw = serde_json::from_value(
            json!({ "bank": "b", "count": 1, "always": ["q1"], "never": ["q2"] }),
        )
        .expect("draw");
        assert_eq!(
            draw_rule_params("d", &draw, "q1", DrawRule::Never),
            json!({ "slide": "d", "always": [], "never": ["q2", "q1"] })
        );
        assert_eq!(
            draw_rule_params("d", &draw, "q2", DrawRule::Random),
            json!({ "slide": "d", "always": ["q1"], "never": [] })
        );
    }
}
