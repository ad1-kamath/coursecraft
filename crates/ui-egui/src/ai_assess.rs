//! AI Assess dialogs: Quiz… and Question… (§ M43 step s9).
//!
//! Each flow runs one background `EditorRequest::AiChat` at a time, lets the
//! author review and edit the drafted question(s), and applies the result in
//! one `Editor::run_batch` call so it is a single undo step.

use crate::dialog::Dialog;
use crate::{AiPurpose, Editor, EditorRequest};
use coursecraft_ai::{
    ChatReply, DraftQuestion, DraftQuestionKind, MAX_CHOICE_CHARS, MAX_FEEDBACK_CHARS,
    MAX_QUIZ_QUESTIONS, MAX_QUIZ_SOURCE_CHARS, MAX_STEM_CHARS, ParsedQuiz, QuizRequestOptions,
    parse_quiz_json, quiz_request, single_question_request,
};
use coursecraft_course::{Course, ObjectKind, Slide};
use coursecraft_render::{SPACE_MD, SPACE_SM, palette};
use egui::{Button, RichText, TextEdit};
use serde_json::{Value as Json, json};
use std::collections::BTreeSet;

/// Engine `text.set` (`MAX_TEXT`) rejects text longer than 4096 UTF-8 bytes.
const MAX_ENGINE_TEXT_BYTES: usize = 4096;

/// One drafted question in the review list, with an include toggle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewQuestion {
    pub include: bool,
    pub draft: DraftQuestion,
}

/// One scene row in the Quiz… source selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneChoice {
    pub id: String,
    pub title: String,
    pub include: bool,
}

/// State for the AI › Assess › Quiz… dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuizDialogState {
    pub open: bool,
    pub scenes: Vec<SceneChoice>,
    pub count: usize,
    pub allow_mc: bool,
    pub allow_mr: bool,
    pub allow_tf: bool,
    pub passing_percent: u8,
    pub questions: Vec<ReviewQuestion>,
    pub dropped: Vec<String>,
    pub has_reply: bool,
    pub running: bool,
    pub error: Option<String>,
    pub course_epoch: u64,
}

impl Default for QuizDialogState {
    fn default() -> Self {
        Self {
            open: false,
            scenes: Vec::new(),
            count: 5,
            allow_mc: true,
            allow_mr: false,
            allow_tf: false,
            passing_percent: 80,
            questions: Vec::new(),
            dropped: Vec::new(),
            has_reply: false,
            running: false,
            error: None,
            course_epoch: 0,
        }
    }
}

/// State for the AI › Assess › Question… dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionDialogState {
    pub open: bool,
    pub slide_id: String,
    pub kind: DraftQuestionKind,
    pub draft: Option<DraftQuestion>,
    pub running: bool,
    pub error: Option<String>,
    pub course_epoch: u64,
}

impl Default for QuestionDialogState {
    fn default() -> Self {
        Self {
            open: false,
            slide_id: String::new(),
            kind: DraftQuestionKind::MultipleChoice,
            draft: None,
            running: false,
            error: None,
            course_epoch: 0,
        }
    }
}

/// Combined per-course state for AI Assess dialogs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AiAssessState {
    pub quiz: QuizDialogState,
    pub question: QuestionDialogState,
}

/// Open the AI › Assess › Quiz… dialog, or AI Settings if AI is not configured.
pub fn open_quiz(editor: &mut Editor) {
    if !editor.ai_ready() {
        editor.open_ai_settings_with_notice(crate::tl!("Set up an AI source to draft a quiz."));
        return;
    }
    if editor.ui.ai_assess.quiz.running {
        editor.request(EditorRequest::CancelAi(AiPurpose::AssessQuiz));
    }
    let scenes = editor
        .session
        .course
        .scenes
        .iter()
        .map(|sc| SceneChoice {
            id: sc.id.clone(),
            title: sc.title.clone(),
            include: true,
        })
        .collect();
    let passing_percent = editor
        .session
        .course
        .quiz
        .as_ref()
        .map_or(80, |q| q.passing_percent.min(100));
    editor.ui.ai_assess.quiz = QuizDialogState {
        open: true,
        scenes,
        count: 5,
        allow_mc: true,
        allow_mr: false,
        allow_tf: false,
        passing_percent,
        questions: Vec::new(),
        dropped: Vec::new(),
        has_reply: false,
        running: false,
        error: None,
        course_epoch: editor.course_epoch,
    };
}

/// Open the AI › Assess › Question… dialog, or AI Settings if AI is not configured.
pub fn open_question(editor: &mut Editor) {
    if !editor.ai_ready() {
        editor.open_ai_settings_with_notice(crate::tl!("Set up an AI source to draft a question."));
        return;
    }
    if editor.ui.story_view || editor.ui.master_view || editor.is_editing_custom_state() {
        editor.set_status(crate::tl!("Open a slide to draft a question."));
        return;
    }
    let slide_id = editor.selection.slide.clone();
    if !editor.session.course.slides().any(|s| s.id == slide_id) {
        editor.set_status(crate::tl!("Select a slide first."));
        return;
    }
    if editor.ui.ai_assess.question.running {
        editor.request(EditorRequest::CancelAi(AiPurpose::AssessQuestion));
    }
    editor.ui.ai_assess.question = QuestionDialogState {
        open: true,
        slide_id,
        kind: DraftQuestionKind::MultipleChoice,
        draft: None,
        running: false,
        error: None,
        course_epoch: editor.course_epoch,
    };
}

/// Route a finished AI reply to Quiz… or Question….
pub fn set_result(editor: &mut Editor, purpose: AiPurpose, result: Result<ChatReply, String>) {
    match purpose {
        AiPurpose::AssessQuiz => {
            let state = &mut editor.ui.ai_assess.quiz;
            if !state.running || state.course_epoch != editor.course_epoch {
                return;
            }
            state.running = false;
            match result {
                Ok(chat) => match parse_quiz_json(&chat.text) {
                    Ok(ParsedQuiz { questions, dropped }) => {
                        state.questions = questions
                            .into_iter()
                            .map(|draft| ReviewQuestion {
                                include: true,
                                draft,
                            })
                            .collect();
                        state.dropped = dropped;
                        state.has_reply = true;
                        state.error = None;
                    }
                    Err(msg) => {
                        state.error = Some(msg);
                    }
                },
                Err(msg) => {
                    state.error = Some(msg);
                }
            }
        }
        AiPurpose::AssessQuestion => {
            let state = &mut editor.ui.ai_assess.question;
            if !state.running || state.course_epoch != editor.course_epoch {
                return;
            }
            state.running = false;
            match result {
                Ok(chat) => match parse_quiz_json(&chat.text) {
                    Ok(mut parsed) => {
                        if let Some(first) = parsed.questions.drain(..).next() {
                            state.draft = Some(first);
                            state.error = None;
                        } else {
                            state.error = Some(
                                crate::tl!("The AI reply did not contain a valid question.")
                                    .to_string(),
                            );
                        }
                    }
                    Err(msg) => {
                        state.error = Some(msg);
                    }
                },
                Err(msg) => {
                    state.error = Some(msg);
                }
            }
        }
        _ => {}
    }
}

/// Forget an in-flight AI Assess request after cancellation.
pub fn set_cancelled(editor: &mut Editor, purpose: AiPurpose) {
    match purpose {
        AiPurpose::AssessQuiz => {
            editor.ui.ai_assess.quiz.running = false;
        }
        AiPurpose::AssessQuestion => {
            editor.ui.ai_assess.question.running = false;
        }
        _ => {}
    }
}

fn course_language(editor: &Editor) -> Option<String> {
    editor
        .session
        .course
        .language
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn collect_slide_object_text(slide: &Slide) -> Vec<String> {
    let mut parts = Vec::new();
    for obj in &slide.objects {
        match &obj.kind {
            ObjectKind::Text { text, runs, .. } => {
                let s = if runs.is_empty() {
                    text.clone()
                } else {
                    runs.iter().map(|r| r.text.as_str()).collect()
                };
                if !s.trim().is_empty() {
                    parts.push(s);
                }
            }
            ObjectKind::Shape {
                text: Some(shape_text),
                ..
            } => {
                let s = if shape_text.runs.is_empty() {
                    shape_text.text.clone()
                } else {
                    shape_text.runs.iter().map(|r| r.text.as_str()).collect()
                };
                if !s.trim().is_empty() {
                    parts.push(s);
                }
            }
            ObjectKind::Button { label, .. } if !label.trim().is_empty() => {
                parts.push(label.clone());
            }
            _ => {}
        }
    }
    if let Some(q) = &slide.question
        && !q.prompt.trim().is_empty()
    {
        parts.push(q.prompt.clone());
    }
    parts
}

fn push_capped(out: &mut String, out_chars: &mut usize, chunk: &str, max_chars: usize) -> bool {
    if *out_chars >= max_chars {
        return false;
    }
    let remaining = max_chars.saturating_sub(*out_chars);
    for ch in chunk.chars().take(remaining) {
        out.push(ch);
        *out_chars = out_chars.saturating_add(1);
    }
    *out_chars < max_chars
}

fn append_slide_text(slide: &Slide, out: &mut String, out_chars: &mut usize, max_chars: usize) {
    let mut slide_parts = Vec::new();
    if !slide.title.trim().is_empty() {
        slide_parts.push(format!("Slide: {}", slide.title.trim()));
    }
    slide_parts.extend(collect_slide_object_text(slide));
    if !slide.notes.trim().is_empty() {
        slide_parts.push(format!("Notes: {}", slide.notes.trim()));
    }
    if slide_parts.is_empty() {
        return;
    }
    if !out.is_empty() && !push_capped(out, out_chars, "\n\n", max_chars) {
        return;
    }
    let block = slide_parts.join("\n");
    push_capped(out, out_chars, &block, max_chars);
}

fn collect_scenes_source(course: &Course, scene_ids: &[String], max_chars: usize) -> String {
    let mut out = String::new();
    let mut out_chars = 0usize;
    let selected: BTreeSet<&str> = scene_ids.iter().map(String::as_str).collect();
    for scene in &course.scenes {
        if !selected.contains(scene.id.as_str()) {
            continue;
        }
        for slide in &scene.slides {
            append_slide_text(slide, &mut out, &mut out_chars, max_chars);
            if out_chars >= max_chars {
                return out;
            }
        }
    }
    out
}

fn collect_single_slide_source(course: &Course, slide_id: &str, max_chars: usize) -> String {
    let Some(slide) = course.slides().find(|s| s.id == slide_id) else {
        return String::new();
    };
    let mut out = String::new();
    let mut out_chars = 0usize;
    append_slide_text(slide, &mut out, &mut out_chars, max_chars);
    out
}

fn fresh_id_with_base(base: &str, taken: &BTreeSet<String>) -> String {
    if !taken.contains(base) {
        return base.to_owned();
    }
    (1u64..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken.contains(id))
        .unwrap_or_else(|| format!("{base}-item"))
}

fn fresh_numbered_id(prefix: &str, start: usize, taken: &BTreeSet<String>) -> String {
    (start..)
        .map(|n| format!("{prefix}{n}"))
        .find(|id| !taken.contains(id))
        .unwrap_or_else(|| format!("{prefix}{start}"))
}

fn choice_id(index: usize) -> String {
    if index < 26 {
        let ch = char::from(b'a' + u8::try_from(index).unwrap_or(0));
        ch.to_string()
    } else {
        format!("choice_{}", index + 1)
    }
}

fn validate_draft_question(q: &DraftQuestion) -> Result<(), String> {
    if q.stem.trim().is_empty() {
        return Err(crate::tl!("Every question must have a non-empty prompt.").to_string());
    }
    if q.choices.len() < 2 {
        return Err(crate::tl!("Every question must have at least 2 choices.").to_string());
    }
    if q.choices.iter().any(|c| c.text.trim().is_empty()) {
        return Err(crate::tl!("All answer choices must have text.").to_string());
    }
    let correct_count = q.choices.iter().filter(|c| c.correct).count();
    if correct_count == 0 {
        return Err(
            crate::tl!("Every question must have at least one correct answer.").to_string(),
        );
    }
    match q.kind {
        DraftQuestionKind::MultipleChoice | DraftQuestionKind::TrueFalse => {
            if correct_count != 1 {
                return Err(crate::tl!(
                    "Multiple choice and True / False questions must have exactly one correct answer."
                )
                .to_string());
            }
            if q.kind == DraftQuestionKind::TrueFalse && q.choices.len() != 2 {
                return Err(crate::tl!("True / False questions must have 2 choices.").to_string());
            }
        }
        DraftQuestionKind::MultipleResponse => {}
    }
    Ok(())
}

fn question_json(q: &DraftQuestion) -> Json {
    let choices: Vec<Json> = q
        .choices
        .iter()
        .enumerate()
        .map(|(i, c)| {
            json!({
                "id": choice_id(i),
                "text": c.text.trim(),
                "correct": c.correct,
            })
        })
        .collect();
    json!({
        "kind": q.kind.as_str(),
        "prompt": q.stem.trim(),
        "choices": choices,
        "correct_layer": "Correct1",
        "incorrect_layer": "Incorrect1",
        "points": 10,
        "attempts": 1,
    })
}

/// Drafted feedback worth inserting: trimmed, non-empty and no longer than
/// the engine's text limit. It rides on `question.insert`, which puts it in
/// the generated layers' first text objects whatever ids they were minted
/// with (a course feedback layout changes those ids).
fn feedback_text(feedback: Option<&str>) -> Option<&str> {
    feedback
        .map(str::trim)
        .filter(|fb| !fb.is_empty() && fb.len() <= MAX_ENGINE_TEXT_BYTES)
}

fn insert_params_for(slide_id: &str, q: &DraftQuestion) -> Json {
    let mut params = json!({
        "slide": slide_id,
        "kind": q.kind.as_str(),
    });
    if let Some(fb) = feedback_text(q.correct_feedback.as_deref()) {
        params["correct_feedback"] = json!(fb);
    }
    if let Some(fb) = feedback_text(q.incorrect_feedback.as_deref()) {
        params["incorrect_feedback"] = json!(fb);
    }
    params
}

/// Insert a drafted quiz scene (question slides + wired results slide) in one undo step.
pub fn apply_quiz(
    editor: &mut Editor,
    questions: &[ReviewQuestion],
    passing_percent: u8,
) -> Result<(), String> {
    let included: Vec<&DraftQuestion> = questions
        .iter()
        .filter(|q| q.include)
        .map(|q| &q.draft)
        .collect();
    if included.is_empty() {
        return Err(crate::tl!("Select at least one question to insert.").to_string());
    }
    for q in &included {
        validate_draft_question(q)?;
    }

    let taken_scenes: BTreeSet<String> = editor
        .session
        .course
        .scenes
        .iter()
        .map(|sc| sc.id.clone())
        .collect();
    let scene_id = fresh_id_with_base("quiz", &taken_scenes);

    let mut taken_slides: BTreeSet<String> = editor
        .session
        .course
        .all_slide_ids()
        .map(str::to_owned)
        .collect();
    let mut slide_ids = Vec::with_capacity(included.len());
    for i in 0..included.len() {
        let sid = fresh_numbered_id("q-", i + 1, &taken_slides);
        taken_slides.insert(sid.clone());
        slide_ids.push(sid);
    }

    let mut steps: Vec<(String, Json)> = Vec::new();
    steps.push((
        "scene.add".to_owned(),
        json!({ "id": scene_id, "title": "Quiz" }),
    ));

    for (i, (q, sid)) in included.iter().zip(slide_ids.iter()).enumerate() {
        steps.push((
            "slide.add".to_owned(),
            json!({
                "id": sid,
                "scene": scene_id,
                "title": format!("Question {}", i + 1),
            }),
        ));
        steps.push(("question.insert".to_owned(), insert_params_for(sid, q)));
        steps.push((
            "question.set".to_owned(),
            json!({
                "slide": sid,
                "question": question_json(q),
            }),
        ));
    }

    steps.push((
        "course.set_quiz".to_owned(),
        json!({ "passing_percent": passing_percent.min(100) }),
    ));
    if let Some(last_sid) = slide_ids.last() {
        steps.push(("results.insert".to_owned(), json!({ "after": last_sid })));
    }

    if editor.run_batch(&steps).is_some() {
        if let Some(first_sid) = slide_ids.into_iter().next() {
            editor.ui.story_view = false;
            editor.ui.master_view = false;
            editor.ui.feedback_layouts_view = false;
            editor.ui.pending_apply_feedback = None;
            editor.ui.editing_state = None;
            editor.selection.slide = first_sid;
            editor.selection.layer = None;
            editor.selection.object = None;
            editor.selection.also.clear();
        }
        Ok(())
    } else {
        Err(crate::tl!("Could not insert the quiz.").to_string())
    }
}

/// Insert a single drafted question slide after `after_slide` in one undo step.
pub fn apply_single_question(
    editor: &mut Editor,
    after_slide: &str,
    question: &DraftQuestion,
) -> Result<(), String> {
    validate_draft_question(question)?;
    if !editor.session.course.slides().any(|s| s.id == after_slide) {
        return Err(crate::tl!("Target slide no longer exists.").to_string());
    }

    let taken_slides: BTreeSet<String> = editor
        .session
        .course
        .all_slide_ids()
        .map(str::to_owned)
        .collect();
    let slide_id = fresh_numbered_id("q-", 1, &taken_slides);

    let steps: Vec<(String, Json)> = vec![
        (
            "slide.add".to_owned(),
            json!({
                "id": slide_id,
                "after": after_slide,
                "title": "Question",
            }),
        ),
        (
            "question.insert".to_owned(),
            insert_params_for(&slide_id, question),
        ),
        (
            "question.set".to_owned(),
            json!({
                "slide": slide_id,
                "question": question_json(question),
            }),
        ),
    ];

    if editor.run_batch(&steps).is_some() {
        editor.ui.story_view = false;
        editor.ui.master_view = false;
        editor.ui.feedback_layouts_view = false;
        editor.ui.pending_apply_feedback = None;
        editor.ui.editing_state = None;
        editor.selection.slide = slide_id;
        editor.selection.layer = None;
        editor.selection.object = None;
        editor.selection.also.clear();
        Ok(())
    } else {
        Err(crate::tl!("Could not insert the question slide.").to_string())
    }
}

fn kind_label(kind: DraftQuestionKind) -> &'static str {
    match kind {
        DraftQuestionKind::MultipleChoice => crate::tl!("Multiple choice"),
        DraftQuestionKind::MultipleResponse => crate::tl!("Multiple response"),
        DraftQuestionKind::TrueFalse => crate::tl!("True / False"),
    }
}

fn edit_question_fields(ui: &mut egui::Ui, draft: &mut DraftQuestion, id_prefix: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(kind_label(draft.kind)).strong());
    });
    ui.add_space(SPACE_SM);
    ui.label(crate::tl!("Question:"));
    ui.add(
        TextEdit::multiline(&mut draft.stem)
            .id_salt(format!("{id_prefix}_stem"))
            .desired_rows(2)
            .desired_width(f32::INFINITY)
            .char_limit(MAX_STEM_CHARS),
    );
    ui.add_space(SPACE_SM);
    ui.label(crate::tl!("Choices:"));
    let single_correct = matches!(
        draft.kind,
        DraftQuestionKind::MultipleChoice | DraftQuestionKind::TrueFalse
    );
    let mut clicked_single: Option<usize> = None;
    for (ci, choice) in draft.choices.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            if single_correct {
                if ui.radio(choice.correct, "").clicked() {
                    clicked_single = Some(ci);
                }
            } else {
                ui.checkbox(&mut choice.correct, "");
            }
            ui.add(
                TextEdit::singleline(&mut choice.text)
                    .id_salt(format!("{id_prefix}_choice_{ci}"))
                    .desired_width(f32::INFINITY)
                    .char_limit(MAX_CHOICE_CHARS),
            );
        });
    }
    if let Some(chosen) = clicked_single {
        for (ci, choice) in draft.choices.iter_mut().enumerate() {
            choice.correct = ci == chosen;
        }
    }

    ui.add_space(SPACE_SM);
    let mut has_correct = draft.correct_feedback.is_some();
    ui.horizontal(|ui| {
        ui.label(crate::tl!("Correct feedback:"));
        if has_correct {
            let text = draft.correct_feedback.get_or_insert_with(String::new);
            ui.add(
                TextEdit::singleline(text)
                    .id_salt(format!("{id_prefix}_fb_ok"))
                    .desired_width(f32::INFINITY)
                    .char_limit(MAX_FEEDBACK_CHARS),
            );
        } else if ui.small_button(crate::tl!("Add")).clicked() {
            has_correct = true;
            draft.correct_feedback = Some(String::new());
        }
    });
    if has_correct && draft.correct_feedback.as_deref().is_some_and(str::is_empty) {
        // Keep empty string editable until applied.
    }

    let mut has_incorrect = draft.incorrect_feedback.is_some();
    ui.horizontal(|ui| {
        ui.label(crate::tl!("Incorrect feedback:"));
        if has_incorrect {
            let text = draft.incorrect_feedback.get_or_insert_with(String::new);
            ui.add(
                TextEdit::singleline(text)
                    .id_salt(format!("{id_prefix}_fb_bad"))
                    .desired_width(f32::INFINITY)
                    .char_limit(MAX_FEEDBACK_CHARS),
            );
        } else if ui.small_button(crate::tl!("Add")).clicked() {
            has_incorrect = true;
            draft.incorrect_feedback = Some(String::new());
        }
    });
    let _ = (has_correct, has_incorrect);
}

/// Draw any open AI Assess dialogs (`Quiz…`, `Question…`).
pub fn show_ai_assess_windows(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    show_quiz_window(editor, ctx, requests);
    show_question_window(editor, ctx, requests);
}

fn show_quiz_window(editor: &mut Editor, ctx: &egui::Context, requests: &mut Vec<EditorRequest>) {
    if !editor.ui.ai_assess.quiz.open {
        return;
    }
    let p = palette(ctx);
    let mut open = true;
    let mut close = false;
    let mut generate = false;
    let mut insert = false;
    let mut cancel_request = false;

    Dialog::new(crate::tl!("Generate quiz with AI"))
        .id(egui::Id::unique("ai_assess_quiz_dialog"))
        .width(620.0)
        .open(&mut open)
        .resizable(true)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                let state = &mut editor.ui.ai_assess.quiz;

                ui.label(crate::tl!("Source scenes:"));
                for scene in &mut state.scenes {
                    ui.add_enabled(
                        !state.running,
                        egui::Checkbox::new(&mut scene.include, &scene.title),
                    )
                    .on_disabled_hover_text(crate::tl!("Wait for the AI reply to finish"));
                }

                ui.add_space(SPACE_SM);
                ui.horizontal(|ui| {
                    ui.label(crate::tl!("Number of questions:"));
                    let mut count = state.count as u32;
                    if ui
                        .add_enabled(
                            !state.running,
                            egui::DragValue::new(&mut count).range(1..=(MAX_QUIZ_QUESTIONS as u32)),
                        )
                        .on_disabled_hover_text(crate::tl!("Wait for the AI reply to finish"))
                        .changed()
                    {
                        state.count = (count as usize).clamp(1, MAX_QUIZ_QUESTIONS);
                    }
                    ui.add_space(SPACE_MD);
                    ui.label(crate::tl!("Passing score (%):"));
                    let mut pass = u32::from(state.passing_percent);
                    if ui
                        .add_enabled(
                            !state.running,
                            egui::DragValue::new(&mut pass).range(0..=100),
                        )
                        .on_disabled_hover_text(crate::tl!("Wait for the AI reply to finish"))
                        .changed()
                    {
                        state.passing_percent = u8::try_from(pass.min(100)).unwrap_or(80);
                    }
                });

                ui.add_space(SPACE_SM);
                ui.horizontal(|ui| {
                    ui.label(crate::tl!("Question types:"));
                    let mc_only = state.allow_mc && !state.allow_mr && !state.allow_tf;
                    let mr_only = !state.allow_mc && state.allow_mr && !state.allow_tf;
                    let tf_only = !state.allow_mc && !state.allow_mr && state.allow_tf;
                    ui.add_enabled(
                        !state.running && !mc_only,
                        egui::Checkbox::new(&mut state.allow_mc, crate::tl!("Multiple choice")),
                    )
                    .on_disabled_hover_text(crate::tl!("Keep at least one question type selected"));
                    ui.add_enabled(
                        !state.running && !mr_only,
                        egui::Checkbox::new(&mut state.allow_mr, crate::tl!("Multiple response")),
                    )
                    .on_disabled_hover_text(crate::tl!("Keep at least one question type selected"));
                    ui.add_enabled(
                        !state.running && !tf_only,
                        egui::Checkbox::new(&mut state.allow_tf, crate::tl!("True / False")),
                    )
                    .on_disabled_hover_text(crate::tl!("Keep at least one question type selected"));
                });

                ui.add_space(SPACE_SM);
                ui.horizontal(|ui| {
                    let any_scene = state.scenes.iter().any(|s| s.include);
                    let any_kind = state.allow_mc || state.allow_mr || state.allow_tf;
                    let can_generate = !state.running && any_scene && any_kind;
                    let label = if state.has_reply {
                        crate::tl!("Try Again")
                    } else {
                        crate::tl!("Generate")
                    };
                    if ui
                        .add_enabled(can_generate, Button::new(label))
                        .on_disabled_hover_text(crate::tl!("Select at least one scene"))
                        .clicked()
                    {
                        generate = true;
                    }
                    if state.running {
                        crate::widgets::spinner(ui);
                        ui.label(crate::tl!("Drafting quiz…"));
                        if ui.button(crate::tl!("Cancel")).clicked() {
                            cancel_request = true;
                        }
                    }
                });

                if let Some(err) = &state.error {
                    ui.add_space(SPACE_SM);
                    ui.label(RichText::new(err).color(p.danger));
                }

                if state.has_reply {
                    ui.add_space(SPACE_MD);
                    if !state.dropped.is_empty() {
                        ui.label(
                            RichText::new(craft_i18n::fmt(
                                crate::tl!("Some invalid items were skipped ({count}):"),
                                &[("count", &state.dropped.len().to_string())],
                            ))
                            .small()
                            .color(p.text_secondary),
                        );
                        for note in &state.dropped {
                            ui.label(
                                RichText::new(format!("• {note}"))
                                    .small()
                                    .color(p.text_secondary),
                            );
                        }
                        ui.add_space(SPACE_SM);
                    }
                    ui.label(crate::tl!("Review before inserting:"));
                    ui.add_space(SPACE_SM);
                    for (qi, item) in state.questions.iter_mut().enumerate() {
                        ui.group(|ui| {
                            ui.checkbox(
                                &mut item.include,
                                craft_i18n::fmt(
                                    crate::tl!("Include question {n}"),
                                    &[("n", &(qi + 1).to_string())],
                                ),
                            );
                            edit_question_fields(ui, &mut item.draft, &format!("quiz_q_{qi}"));
                        });
                        ui.add_space(SPACE_SM);
                    }
                }
            });

            dialog.footer(|ui| {
                let state = &editor.ui.ai_assess.quiz;
                ui.add_space(SPACE_SM);
                ui.horizontal(|ui| {
                    let any_included = state.questions.iter().any(|q| q.include);
                    let can_insert = state.has_reply && !state.running && any_included;
                    if ui
                        .add_enabled(can_insert, Button::new(crate::tl!("Insert Quiz")))
                        .on_disabled_hover_text(crate::tl!("Generate a quiz first"))
                        .clicked()
                    {
                        insert = true;
                    }
                    if ui.button(crate::tl!("Cancel")).clicked() {
                        close = true;
                    }
                });
            });
        });

    if !open {
        close = true;
    }

    if cancel_request {
        editor.ui.ai_assess.quiz.running = false;
        requests.push(EditorRequest::CancelAi(AiPurpose::AssessQuiz));
    }
    if generate {
        let scene_ids: Vec<String> = editor
            .ui
            .ai_assess
            .quiz
            .scenes
            .iter()
            .filter(|s| s.include)
            .map(|s| s.id.clone())
            .collect();
        let source =
            collect_scenes_source(&editor.session.course, &scene_ids, MAX_QUIZ_SOURCE_CHARS);
        if source.trim().is_empty() {
            editor.ui.ai_assess.quiz.error = Some(
                crate::tl!("Selected scenes have no text to generate questions from.").to_string(),
            );
        } else {
            let mut kinds = Vec::new();
            if editor.ui.ai_assess.quiz.allow_mc {
                kinds.push(DraftQuestionKind::MultipleChoice);
            }
            if editor.ui.ai_assess.quiz.allow_mr {
                kinds.push(DraftQuestionKind::MultipleResponse);
            }
            if editor.ui.ai_assess.quiz.allow_tf {
                kinds.push(DraftQuestionKind::TrueFalse);
            }
            let opts = QuizRequestOptions {
                count: editor.ui.ai_assess.quiz.count,
                kinds,
                language: course_language(editor),
            };
            let request = quiz_request(&source, &opts);
            let state = &mut editor.ui.ai_assess.quiz;
            state.running = true;
            state.error = None;
            state.course_epoch = editor.course_epoch;
            requests.push(EditorRequest::AiChat {
                purpose: AiPurpose::AssessQuiz,
                request,
            });
        }
    }
    if insert {
        let questions = editor.ui.ai_assess.quiz.questions.clone();
        let passing = editor.ui.ai_assess.quiz.passing_percent;
        match apply_quiz(editor, &questions, passing) {
            Ok(()) => {
                editor.ui.ai_assess.quiz.open = false;
                editor.ui.ai_assess.quiz.error = None;
            }
            Err(msg) => {
                editor.ui.ai_assess.quiz.error = Some(msg);
            }
        }
    } else if close {
        if editor.ui.ai_assess.quiz.running {
            requests.push(EditorRequest::CancelAi(AiPurpose::AssessQuiz));
        }
        editor.ui.ai_assess.quiz.running = false;
        editor.ui.ai_assess.quiz.open = false;
    }
}

fn show_question_window(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.ui.ai_assess.question.open {
        return;
    }
    let p = palette(ctx);
    let mut open = true;
    let mut close = false;
    let mut generate = false;
    let mut insert = false;
    let mut cancel_request = false;

    Dialog::new(crate::tl!("Generate question with AI"))
        .id(egui::Id::unique("ai_assess_question_dialog"))
        .width(540.0)
        .open(&mut open)
        .resizable(true)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                let state = &mut editor.ui.ai_assess.question;
                ui.horizontal(|ui| {
                    ui.label(crate::tl!("Question type:"));
                    for kind in [
                        DraftQuestionKind::MultipleChoice,
                        DraftQuestionKind::MultipleResponse,
                        DraftQuestionKind::TrueFalse,
                    ] {
                        if ui
                            .add_enabled(
                                !state.running,
                                egui::RadioButton::new(state.kind == kind, kind_label(kind)),
                            )
                            .on_disabled_hover_text(crate::tl!("Wait for the AI reply to finish"))
                            .clicked()
                        {
                            state.kind = kind;
                        }
                    }
                });

                ui.add_space(SPACE_SM);
                ui.horizontal(|ui| {
                    let label = if state.draft.is_some() {
                        crate::tl!("Try Again")
                    } else {
                        crate::tl!("Generate")
                    };
                    if ui
                        .add_enabled(!state.running, Button::new(label))
                        .on_disabled_hover_text(crate::tl!("Wait for the AI reply to finish"))
                        .clicked()
                    {
                        generate = true;
                    }
                    if state.running {
                        crate::widgets::spinner(ui);
                        ui.label(crate::tl!("Drafting question…"));
                        if ui.button(crate::tl!("Cancel")).clicked() {
                            cancel_request = true;
                        }
                    }
                });

                if let Some(err) = &state.error {
                    ui.add_space(SPACE_SM);
                    ui.label(RichText::new(err).color(p.danger));
                }

                if let Some(draft) = &mut state.draft {
                    ui.add_space(SPACE_MD);
                    ui.label(crate::tl!("Review before inserting:"));
                    ui.add_space(SPACE_SM);
                    edit_question_fields(ui, draft, "single_q");
                }
            });

            dialog.footer(|ui| {
                let state = &editor.ui.ai_assess.question;
                ui.add_space(SPACE_SM);
                ui.horizontal(|ui| {
                    let can_insert = state.draft.is_some() && !state.running;
                    if ui
                        .add_enabled(can_insert, Button::new(crate::tl!("Insert Slide")))
                        .on_disabled_hover_text(crate::tl!("Generate a question first"))
                        .clicked()
                    {
                        insert = true;
                    }
                    if ui.button(crate::tl!("Cancel")).clicked() {
                        close = true;
                    }
                });
            });
        });

    if !open {
        close = true;
    }

    if cancel_request {
        editor.ui.ai_assess.question.running = false;
        requests.push(EditorRequest::CancelAi(AiPurpose::AssessQuestion));
    }
    if generate {
        let slide_id = editor.ui.ai_assess.question.slide_id.clone();
        let source =
            collect_single_slide_source(&editor.session.course, &slide_id, MAX_QUIZ_SOURCE_CHARS);
        if source.trim().is_empty() {
            editor.ui.ai_assess.question.error =
                Some(crate::tl!("This slide has no text to generate a question from.").to_string());
        } else {
            let kind = editor.ui.ai_assess.question.kind;
            let lang = course_language(editor);
            let request = single_question_request(&source, kind, lang.as_deref());
            let state = &mut editor.ui.ai_assess.question;
            state.running = true;
            state.error = None;
            state.course_epoch = editor.course_epoch;
            requests.push(EditorRequest::AiChat {
                purpose: AiPurpose::AssessQuestion,
                request,
            });
        }
    }
    if insert {
        if let Some(draft) = editor.ui.ai_assess.question.draft.clone() {
            let after_slide = editor.ui.ai_assess.question.slide_id.clone();
            match apply_single_question(editor, &after_slide, &draft) {
                Ok(()) => {
                    editor.ui.ai_assess.question.open = false;
                    editor.ui.ai_assess.question.error = None;
                }
                Err(msg) => {
                    editor.ui.ai_assess.question.error = Some(msg);
                }
            }
        }
    } else if close {
        if editor.ui.ai_assess.question.running {
            requests.push(EditorRequest::CancelAi(AiPurpose::AssessQuestion));
        }
        editor.ui.ai_assess.question.running = false;
        editor.ui.ai_assess.question.open = false;
    }
}

#[cfg(test)]
mod m43_s9_ai_assess_tests {
    use super::*;
    use crate::test_harness::TestHarness;
    use coursecraft_course::{Course, ObjectKind, QuestionKind};

    const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

    fn assert_no_validation_errors(course: &Course) {
        let errors: Vec<_> = course
            .validate()
            .into_iter()
            .filter(|i| i.severity == coursecraft_course::Severity::Error)
            .collect();
        assert!(
            errors.is_empty(),
            "course should validate cleanly, got: {errors:?}"
        );
    }

    #[test]
    fn m43_s9_quiz_insert_creates_scene_questions_and_wired_result_slide_in_one_undo_step() {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);
        let initial_scenes = h.editor.session.course.scenes.len();
        let initial_quiz = h.editor.session.course.quiz;

        h.editor.ui.ai_assess.quiz.open = true;
        h.editor.ui.ai_assess.quiz.running = true;
        h.editor.ui.ai_assess.quiz.course_epoch = h.editor.course_epoch;

        let fake_reply = r#"{
            "questions": [
                {
                    "kind": "multiple_choice",
                    "stem": "What is the primary purpose of lockout/tagout?",
                    "choices": [
                        { "text": "Isolate hazardous energy", "correct": true },
                        { "text": "Speed up machine restarts", "correct": false }
                    ],
                    "correct_feedback": "Spot on — isolation comes first.",
                    "incorrect_feedback": "Review the energy isolation step."
                },
                {
                    "kind": "multiple_response",
                    "stem": "Which items are required PPE?",
                    "choices": [
                        { "text": "Safety glasses", "correct": true },
                        { "text": "Insulated gloves", "correct": true },
                        { "text": "Sandals", "correct": false }
                    ]
                },
                {
                    "kind": "true_false",
                    "stem": "You may remove someone else's lock without authorization.",
                    "choices": [
                        { "text": "True", "correct": false },
                        { "text": "False", "correct": true }
                    ]
                },
                {
                    "kind": "multiple_choice",
                    "stem": "Invalid question with no correct choice",
                    "choices": [
                        { "text": "Option A", "correct": false },
                        { "text": "Option B", "correct": false }
                    ]
                }
            ]
        }"#;

        h.editor.set_ai_result(
            AiPurpose::AssessQuiz,
            Ok(ChatReply {
                text: fake_reply.to_string(),
                truncated: false,
            }),
        );

        assert!(!h.editor.ui.ai_assess.quiz.running);
        assert!(h.editor.ui.ai_assess.quiz.has_reply);
        assert_eq!(h.editor.ui.ai_assess.quiz.questions.len(), 3);
        assert_eq!(h.editor.ui.ai_assess.quiz.dropped.len(), 1);

        let questions = h.editor.ui.ai_assess.quiz.questions.clone();
        apply_quiz(&mut h.editor, &questions, 75).expect("apply_quiz succeeds");

        assert_eq!(
            h.editor.session.course.scenes.len(),
            initial_scenes + 1,
            "quiz scene should be added"
        );
        let quiz_scene = h.editor.session.course.scenes.last().expect("quiz scene");
        assert_eq!(quiz_scene.slides.len(), 4, "3 questions + 1 result slide");

        let q1 = quiz_scene.slides[0].question.as_ref().expect("q1");
        assert_eq!(q1.kind, QuestionKind::MultipleChoice);
        assert_eq!(q1.choices.len(), 2);
        assert!(q1.choices[0].correct);
        assert!(!q1.choices[1].correct);
        // Custom feedback was applied to the feedback layers' text objects.
        let ok_layer = quiz_scene.slides[0].layer("Correct1").expect("Correct1");
        match &ok_layer
            .objects
            .iter()
            .find(|o| Some(&o.id) == ok_layer.dialog_description.as_ref())
            .expect("feedback body")
            .kind
        {
            ObjectKind::Text { text, .. } => {
                assert_eq!(text, "Spot on — isolation comes first.");
            }
            other => panic!("expected Text, got {other:?}"),
        }

        let q2 = quiz_scene.slides[1].question.as_ref().expect("q2");
        assert_eq!(q2.kind, QuestionKind::MultipleResponse);
        assert_eq!(q2.choices.iter().filter(|c| c.correct).count(), 2);

        let q3 = quiz_scene.slides[2].question.as_ref().expect("q3");
        assert_eq!(q3.kind, QuestionKind::TrueFalse);
        assert!(!q3.choices[0].correct);
        assert!(q3.choices[1].correct);

        let result_slide = &quiz_scene.slides[3];
        assert!(result_slide.question.is_none());
        assert!(result_slide.layer("passed").is_some());
        assert!(result_slide.layer("failed").is_some());

        assert_eq!(
            h.editor
                .session
                .course
                .quiz
                .as_ref()
                .map(|q| q.passing_percent),
            Some(75)
        );
        assert_no_validation_errors(&h.editor.session.course);

        // Single undo removes the entire quiz scene and restores prior quiz settings.
        assert!(h.editor.session.undo().is_ok());
        assert_eq!(h.editor.session.course.scenes.len(), initial_scenes);
        assert_eq!(h.editor.session.course.quiz, initial_quiz);
    }

    #[test]
    fn m43_s9_single_question_inserts_after_current_slide_in_one_undo_step() {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);
        let first_slide = h.editor.session.course.scenes[0].slides[0].id.clone();
        let before_count = h.editor.session.course.scenes[0].slides.len();

        h.editor.ui.ai_assess.question.open = true;
        h.editor.ui.ai_assess.question.slide_id = first_slide.clone();
        h.editor.ui.ai_assess.question.running = true;
        h.editor.ui.ai_assess.question.course_epoch = h.editor.course_epoch;

        let fake_reply = r#"{
            "questions": [
                {
                    "kind": "multiple_choice",
                    "stem": "Which action comes first?",
                    "choices": [
                        { "text": "Verify zero energy", "correct": true },
                        { "text": "Remove guards", "correct": false }
                    ]
                }
            ]
        }"#;
        h.editor.set_ai_result(
            AiPurpose::AssessQuestion,
            Ok(ChatReply {
                text: fake_reply.to_string(),
                truncated: false,
            }),
        );
        let draft = h
            .editor
            .ui
            .ai_assess
            .question
            .draft
            .clone()
            .expect("draft populated");

        apply_single_question(&mut h.editor, &first_slide, &draft)
            .expect("apply_single_question succeeds");

        let scene0 = &h.editor.session.course.scenes[0];
        assert_eq!(scene0.slides.len(), before_count + 1);
        let inserted = &scene0.slides[1];
        assert_eq!(h.editor.selection.slide, inserted.id);
        let q = inserted.question.as_ref().expect("inserted question");
        assert_eq!(q.prompt, "Which action comes first?");
        assert_eq!(q.choices.len(), 2);
        assert!(q.choices[0].correct);
        assert!(!q.choices[1].correct);
        assert!(inserted.layer("Correct1").is_some());
        assert!(inserted.layer("Incorrect1").is_some());
        assert!(
            inserted
                .objects
                .iter()
                .any(|o| matches!(o.kind, ObjectKind::Button { .. }))
        );

        assert_no_validation_errors(&h.editor.session.course);

        assert!(h.editor.session.undo().is_ok());
        assert_eq!(h.editor.session.course.scenes[0].slides.len(), before_count);
    }

    #[test]
    fn m43_s9_assess_not_ready_opens_ai_settings_with_message() {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);
        assert!(!h.editor.ai_ready());

        open_quiz(&mut h.editor);
        assert!(h.editor.ui.ai.open);
        assert!(h.editor.ui.ai.notice.is_some());
        assert!(!h.editor.ui.ai_assess.quiz.open);

        h.editor.ui.ai.open = false;
        h.editor.ui.ai.notice = None;
        open_question(&mut h.editor);
        assert!(h.editor.ui.ai.open);
        assert!(h.editor.ui.ai.notice.is_some());
        assert!(!h.editor.ui.ai_assess.question.open);
    }

    #[test]
    fn m43_s9_quiz_dialog_renders_review_without_nested_scrolls_and_localizes_labels() {
        use crate::test_harness::{capture_layers, check_nested_scrolls};

        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new_with_size(course, (1280.0, 800.0));
        let cfg = coursecraft_ai::AiConfig {
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-4o-mini".to_owned(),
            api_key: "sk-test-key".to_owned(),
            speech_to_text_model: "whisper-1".to_owned(),
            text_to_speech_model: "tts-1".to_owned(),
            voice: "alloy".to_owned(),
        };
        h.editor.ui.ai.config = cfg.clone();
        h.editor.ui.ai.saved = cfg;

        open_quiz(&mut h.editor);
        assert!(h.editor.ui.ai_assess.quiz.open);
        h.editor.ui.ai_assess.quiz.running = true;
        let fake_reply = r#"{
            "questions": [
                {
                    "kind": "multiple_choice",
                    "stem": "Question one stem?",
                    "choices": [
                        { "text": "Correct A", "correct": true },
                        { "text": "Wrong B", "correct": false }
                    ]
                },
                {
                    "kind": "true_false",
                    "stem": "Question two stem?",
                    "choices": [
                        { "text": "True", "correct": true },
                        { "text": "False", "correct": false }
                    ]
                },
                {
                    "kind": "multiple_choice",
                    "stem": "Invalid question",
                    "choices": [
                        { "text": "A", "correct": false },
                        { "text": "B", "correct": false }
                    ]
                }
            ]
        }"#;
        h.editor.set_ai_result(
            AiPurpose::AssessQuiz,
            Ok(ChatReply {
                text: fake_reply.to_string(),
                truncated: false,
            }),
        );

        h.editor.set_language("en");
        h.idle_frame();
        h.idle_frame();

        let layers = capture_layers(&h.ctx);
        let scrolls = crate::scroll_audit::last_recorded_scrolls(&h.ctx);
        let nested = check_nested_scrolls(&layers, &scrolls);
        assert!(
            nested.is_empty(),
            "Quiz dialog must have zero nested vertical scroll areas: {nested:?}"
        );
        assert!(
            h.find_text("Generate quiz with AI").is_some(),
            "sentence-case Quiz dialog title should render"
        );
        assert!(
            h.find_text("Some invalid items were skipped (1):")
                .is_some(),
            "formatted dropped-items notice should render"
        );
        assert!(
            h.find_text("Include question 1").is_some(),
            "formatted question toggle should render"
        );
        assert!(
            h.find_text("Insert Quiz").is_some(),
            "fixed footer CTA should remain visible"
        );

        // Pseudo locale verifies single-lookup localization without concatenation.
        h.editor.set_language("pseudo");
        h.idle_frame();
        assert!(
            h.find_text("⟦Generate quiz with AI⟧").is_some(),
            "Quiz title must go through tl!"
        );
        assert!(
            h.find_text("⟦Some invalid items were skipped (1):⟧")
                .is_some(),
            "dropped-items notice must use craft_i18n::fmt with single lookup"
        );
        assert!(
            h.find_text("⟦Include question 1⟧").is_some(),
            "Include question toggle must use craft_i18n::fmt with single lookup"
        );

        // Close Quiz dialog and verify Question dialog title in both locales.
        h.editor.ui.ai_assess.quiz.open = false;
        h.editor.set_language("en");
        open_question(&mut h.editor);
        assert!(h.editor.ui.ai_assess.question.open);
        h.idle_frame();
        assert!(
            h.find_text("Generate question with AI").is_some(),
            "sentence-case Question dialog title should render"
        );

        h.editor.set_language("pseudo");
        h.idle_frame();
        assert!(
            h.find_text("⟦Generate question with AI⟧").is_some(),
            "Question title must go through tl!"
        );
    }

    #[test]
    fn m43_s9_question_ribbon_and_apply_reject_course_map_and_bank_slides() {
        use crate::ribbon::spec::UiAction;
        use coursecraft_course::QuestionBank;

        let mut course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut bank_slide = course.scenes[0].slides[0].clone();
        bank_slide.id = "bank-slide-1".to_owned();
        course.banks.push(QuestionBank {
            id: "bank-1".to_owned(),
            title: "Bank 1".to_owned(),
            slides: vec![bank_slide],
        });
        let mut master_slide = course.scenes[0].slides[0].clone();
        master_slide.id = "master-slide-1".to_owned();
        course.masters.push(master_slide);

        let mut h = TestHarness::new(course);
        let cfg = coursecraft_ai::AiConfig {
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-4o-mini".to_owned(),
            api_key: "sk-test-key".to_owned(),
            speech_to_text_model: "whisper-1".to_owned(),
            text_to_speech_model: "tts-1".to_owned(),
            voice: "alloy".to_owned(),
        };
        h.editor.ui.ai.config = cfg.clone();
        h.editor.ui.ai.saved = cfg;

        // Course Map (story_view): AiQuestion disabled, AiQuiz enabled; open_question refuses.
        h.editor.ui.story_view = true;
        assert_eq!(
            crate::ribbon::ui_available(&h.editor, UiAction::AiQuestion),
            Err("Open a slide first")
        );
        assert!(crate::ribbon::ui_available(&h.editor, UiAction::AiQuiz).is_ok());
        open_question(&mut h.editor);
        assert!(!h.editor.ui.ai_assess.question.open);
        h.editor.ui.story_view = false;

        // Master view and state editing: AiQuestion disabled; open_question refuses.
        h.editor.ui.master_view = true;
        assert!(crate::ribbon::ui_available(&h.editor, UiAction::AiQuestion).is_err());
        open_question(&mut h.editor);
        assert!(!h.editor.ui.ai_assess.question.open);
        h.editor.ui.master_view = false;

        h.editor.ui.editing_state = Some(crate::ui_state::StateEditSession {
            slide_id: h.editor.selection.slide.clone(),
            object_id: "obj-1".to_owned(),
            state_name: "Hover".to_owned(),
            selected_extra: None,
        });
        assert!(crate::ribbon::ui_available(&h.editor, UiAction::AiQuestion).is_err());
        open_question(&mut h.editor);
        assert!(!h.editor.ui.ai_assess.question.open);
        h.editor.ui.editing_state = None;

        // Selecting a question-bank slide: AiQuestion disabled, AiQuiz still enabled,
        // and open_question refuses.
        h.editor.selection.slide = "bank-slide-1".to_owned();
        assert_eq!(
            crate::ribbon::ui_available(&h.editor, UiAction::AiQuestion),
            Err("Select a slide first")
        );
        assert!(crate::ribbon::ui_available(&h.editor, UiAction::AiQuiz).is_ok());
        open_question(&mut h.editor);
        assert!(!h.editor.ui.ai_assess.question.open);

        // apply_single_question rejects both bank and master slide IDs without mutating course.
        let before_course = h.editor.session.course.clone();
        let draft = DraftQuestion {
            kind: DraftQuestionKind::TrueFalse,
            stem: "Lockout/tagout isolates energy.".to_owned(),
            choices: vec![
                coursecraft_ai::DraftChoice {
                    text: "True".to_owned(),
                    correct: true,
                },
                coursecraft_ai::DraftChoice {
                    text: "False".to_owned(),
                    correct: false,
                },
            ],
            correct_feedback: None,
            incorrect_feedback: None,
        };
        assert!(apply_single_question(&mut h.editor, "bank-slide-1", &draft).is_err());
        assert!(apply_single_question(&mut h.editor, "master-slide-1", &draft).is_err());
        assert_eq!(h.editor.session.course, before_course);
    }

    #[test]
    fn m43_s9_feedback_survives_course_feedback_layouts() {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);
        let first_slide = h.editor.session.course.scenes[0].slides[0].id.clone();
        h.editor
            .run("feedback_layouts.init", json!({}))
            .expect("feedback layouts");

        let draft = DraftQuestion {
            kind: DraftQuestionKind::MultipleChoice,
            stem: "Which action comes first?".to_owned(),
            choices: vec![
                coursecraft_ai::DraftChoice {
                    text: "Verify zero energy".to_owned(),
                    correct: true,
                },
                coursecraft_ai::DraftChoice {
                    text: "Remove guards".to_owned(),
                    correct: false,
                },
            ],
            correct_feedback: Some("Drafted right".to_owned()),
            incorrect_feedback: Some("Drafted wrong".to_owned()),
        };

        apply_single_question(&mut h.editor, &first_slide, &draft)
            .expect("single question inserts with feedback layouts present");

        let slide = &h.editor.session.course.scenes[0].slides[1];
        let correct = slide.layer("Correct1").expect("Correct1");
        match &correct
            .objects
            .iter()
            .find(|o| Some(&o.id) == correct.dialog_description.as_ref())
            .expect("feedback body")
            .kind
        {
            ObjectKind::Text { text, .. } => assert_eq!(text, "Drafted right"),
            other => panic!("expected Text, got {other:?}"),
        }
        let incorrect = slide.layer("Incorrect1").expect("Incorrect1");
        match &incorrect
            .objects
            .iter()
            .find(|o| Some(&o.id) == incorrect.dialog_description.as_ref())
            .expect("feedback body")
            .kind
        {
            ObjectKind::Text { text, .. } => assert_eq!(text, "Drafted wrong"),
            other => panic!("expected Text, got {other:?}"),
        }
    }

    #[test]
    fn m43_s9_quiz_feedback_survives_course_feedback_layouts() {
        let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
        let mut h = TestHarness::new(course);
        h.editor
            .run("feedback_layouts.init", json!({}))
            .expect("feedback layouts");

        let questions = vec![ReviewQuestion {
            include: true,
            draft: DraftQuestion {
                kind: DraftQuestionKind::MultipleChoice,
                stem: "What comes first?".to_owned(),
                choices: vec![
                    coursecraft_ai::DraftChoice {
                        text: "A".to_owned(),
                        correct: true,
                    },
                    coursecraft_ai::DraftChoice {
                        text: "B".to_owned(),
                        correct: false,
                    },
                ],
                correct_feedback: Some("Quiz right".to_owned()),
                incorrect_feedback: Some("Quiz wrong".to_owned()),
            },
        }];

        apply_quiz(&mut h.editor, &questions, 80)
            .expect("quiz inserts with feedback layouts present");

        let quiz_scene = h.editor.session.course.scenes.last().expect("quiz scene");
        let correct = quiz_scene.slides[0].layer("Correct1").expect("Correct1");
        match &correct
            .objects
            .iter()
            .find(|o| Some(&o.id) == correct.dialog_description.as_ref())
            .expect("feedback body")
            .kind
        {
            ObjectKind::Text { text, .. } => assert_eq!(text, "Quiz right"),
            other => panic!("expected Text, got {other:?}"),
        }
        let incorrect = quiz_scene.slides[0]
            .layer("Incorrect1")
            .expect("Incorrect1");
        match &incorrect
            .objects
            .iter()
            .find(|o| Some(&o.id) == incorrect.dialog_description.as_ref())
            .expect("feedback body")
            .kind
        {
            ObjectKind::Text { text, .. } => assert_eq!(text, "Quiz wrong"),
            other => panic!("expected Text, got {other:?}"),
        }
    }
}
