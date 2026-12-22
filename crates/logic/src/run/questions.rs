use coursecraft_course::{
    CompletionStatus, Event, ObjectKind, QuestionKind, Scoring, Slide, Value,
};

use super::{Queue, warn};
use crate::{Answer, Effect, LearnerResponse, Player};

impl<'c> Player<'c> {
    pub(super) fn question_locked_on_slide(&self, slide: &Slide) -> bool {
        self.question_locked_on(slide)
    }

    pub(super) fn select_choice(&mut self, choice: &str, q: &mut Queue, out: &mut Vec<Effect>) {
        let Some(slide) = self.slide() else { return };
        // A base question under a `prevent_base_clicks` layer ignores input silently.
        if self.base_clicks_prevented_on(slide) {
            return;
        }
        let Some(question) = &slide.question else {
            warn(out, "this slide has no question");
            return;
        };
        if !self.question_on_screen(question) {
            warn(out, "the question's choices are not on screen yet");
            return;
        }
        if !is_choice_kind(question.kind) {
            warn(out, "select_choice does not apply to this question");
            return;
        }
        if !question.choices.iter().any(|c| c.id == choice) {
            warn(out, format!("choice {choice:?} does not exist"));
            return;
        }
        if self.question_locked_on_slide(slide) {
            warn(out, "this question is already answered");
            return;
        }
        if question.kind == QuestionKind::MultipleResponse {
            self.st.answer_required = false;
            let selected = if self.st.selected.remove(choice) {
                false
            } else {
                self.st.answer_required = false;
                self.st.selected.insert(choice.to_owned());
                true
            };
            out.push(Effect::ChoiceSelected {
                choice: choice.to_owned(),
                selected,
            });
            if selected {
                self.push(
                    q,
                    Event::ChoiceSelected {
                        choice: Some(choice.to_owned()),
                    },
                );
            }
            return;
        }
        for prev in std::mem::take(&mut self.st.selected) {
            if prev != choice {
                out.push(Effect::ChoiceSelected {
                    choice: prev,
                    selected: false,
                });
            }
        }
        self.st.answer_required = false;
        self.st.selected.insert(choice.to_owned());
        out.push(Effect::ChoiceSelected {
            choice: choice.to_owned(),
            selected: true,
        });
        self.push(
            q,
            Event::ChoiceSelected {
                choice: Some(choice.to_owned()),
            },
        );
    }

    /// Whether the question's answer rows are inside their timing window on the
    /// base timeline, so the learner can see and pick them.
    pub(super) fn question_on_screen(&self, question: &coursecraft_course::Question) -> bool {
        let at = self.st.base.ms;
        at >= question.timing.start_ms && question.timing.end_ms.is_none_or(|end| at < end)
    }

    pub(super) fn text_entered(&mut self, text: &str, out: &mut Vec<Effect>) {
        let Some(slide) = self.slide() else { return };
        // A base question under a `prevent_base_clicks` layer ignores input silently.
        if self.base_clicks_prevented_on(slide) {
            return;
        }
        let Some(question) = &slide.question else {
            warn(out, "this slide has no question");
            return;
        };
        if question.kind != QuestionKind::FillIn
            && question.kind != QuestionKind::Numeric
            && question.kind != QuestionKind::ShortAnswer
            && question.kind != QuestionKind::Essay
        {
            warn(out, "text_entered does not apply to this question");
            return;
        }
        if !self.question_on_screen(question) {
            warn(out, "the question is not on screen yet");
            return;
        }
        if self.question_locked_on_slide(slide) {
            warn(out, "this question is already answered");
            return;
        }
        let cap = if question.kind == QuestionKind::ShortAnswer {
            SHORT_ANSWER_CAP
        } else {
            TEXT_CAP
        };
        let text = cap_chars(text, cap);
        self.st.answer_required = false;
        self.st.text_entry.clone_from(&text);
        // A fill-in bound to a text entry grades that object's variable, so
        // text entered for the question is mirrored there too.
        if question.kind == QuestionKind::FillIn
            && let Some(variable) = question.input_object.as_deref().and_then(|id| {
                slide.object(id).and_then(|(object, _)| match &object.kind {
                    coursecraft_course::ObjectKind::TextEntry { variable, .. } => {
                        Some(variable.clone())
                    }
                    _ => None,
                })
            })
        {
            self.st
                .variables
                .insert(variable, coursecraft_course::Value::Text(text.clone()));
        }
        out.push(Effect::TextEntryChanged { text });
    }

    pub(super) fn sequence_moved(&mut self, choice: &str, to: usize, out: &mut Vec<Effect>) {
        let Some(slide) = self.slide() else { return };
        // A base question under a `prevent_base_clicks` layer ignores input silently.
        if self.base_clicks_prevented_on(slide) {
            return;
        }
        let Some(question) = &slide.question else {
            warn(out, "this slide has no question");
            return;
        };
        if question.kind != QuestionKind::Sequence {
            warn(out, "sequence_moved does not apply to this question");
            return;
        }
        if !self.question_on_screen(question) {
            warn(out, "the question is not on screen yet");
            return;
        }
        if !self.st.sequence.iter().any(|id| id == choice) {
            warn(out, format!("choice {choice:?} does not exist"));
            return;
        }
        if self.question_locked_on_slide(slide) {
            warn(out, "this question is already answered");
            return;
        }
        self.st.answer_required = false;
        move_item(&mut self.st.sequence, choice, to);
        out.push(Effect::SequenceChanged {
            order: self.st.sequence.clone(),
        });
    }

    pub(super) fn match_selected(
        &mut self,
        left: &str,
        right: Option<&str>,
        out: &mut Vec<Effect>,
    ) {
        let Some(slide) = self.slide() else { return };
        // A base question under a `prevent_base_clicks` layer ignores input silently.
        if self.base_clicks_prevented_on(slide) {
            return;
        }
        let Some(question) = &slide.question else {
            warn(out, "this slide has no question");
            return;
        };
        if question.kind != QuestionKind::Matching {
            warn(out, "match_selected does not apply to this question");
            return;
        }
        if !self.question_on_screen(question) {
            warn(out, "the question is not on screen yet");
            return;
        }
        if !question.pairs.iter().any(|p| p.id == left) {
            warn(out, format!("pair {left:?} does not exist"));
            return;
        }
        if let Some(right_id) = right
            && !question.pairs.iter().any(|p| p.id == right_id)
        {
            warn(out, format!("pair {right_id:?} does not exist"));
            return;
        }
        if self.question_locked_on_slide(slide) {
            warn(out, "this question is already answered");
            return;
        }
        self.st.answer_required = false;
        match right {
            Some(right_id) => {
                self.st.matches.insert(left.to_owned(), right_id.to_owned());
            }
            None => {
                self.st.matches.remove(left);
            }
        }
        out.push(Effect::MatchChanged {
            left: left.to_owned(),
            right: right.map(str::to_owned),
        });
    }

    pub(super) fn hotspot_clicked(&mut self, x: f32, y: f32, out: &mut Vec<Effect>) {
        let Some(slide) = self.slide() else { return };
        // A base question under a `prevent_base_clicks` layer ignores input silently.
        if self.base_clicks_prevented_on(slide) {
            return;
        }
        let Some(question) = &slide.question else {
            warn(out, "this slide has no question");
            return;
        };
        if question.kind != QuestionKind::Hotspot {
            warn(out, "hotspot_clicked does not apply to this question");
            return;
        }
        if !self.question_on_screen(question) {
            warn(out, "the question is not on screen yet");
            return;
        }
        if self.question_locked_on_slide(slide) {
            warn(out, "this question is already answered");
            return;
        }
        if !(1..=10).contains(&question.markers) {
            warn(out, "markers must be 1 to 10");
            return;
        }
        if !x.is_finite() || !y.is_finite() {
            warn(out, "hotspot coordinates must be finite");
            return;
        }
        let Some(image_id) = question.hotspot_image.clone() else {
            warn(out, "hotspot image is not set");
            return;
        };
        let Some((object, layer)) = slide.object(&image_id) else {
            warn(out, "hotspot image is not on this slide");
            return;
        };
        if layer.is_some() {
            warn(out, "hotspot image is not a base-layer object");
            return;
        }
        if self.object_state(&image_id).unwrap_or(object.start_state()) == "hidden" {
            warn(out, "hotspot image is not on screen");
            return;
        }
        let Some(sample) = self.sample_object(&image_id) else {
            warn(out, "hotspot image is not on screen");
            return;
        };
        if !point_in_sampled_frame(
            self.effective_object_frame(object),
            sample.offset,
            sample.scale,
            x,
            y,
        ) {
            warn(out, "click is outside the hotspot image");
            return;
        }
        let limit = question.markers as usize;
        if limit == 1 {
            self.st.hotspot_markers.clear();
        } else if self.st.hotspot_markers.len() >= limit {
            self.st.hotspot_markers.remove(0);
        }
        self.st.answer_required = false;
        self.st.hotspot_markers.push((x, y));
        out.push(Effect::HotspotMarked {
            markers: self.st.hotspot_markers.clone(),
        });
    }

    pub(super) fn hotspot_marker_removed(&mut self, index: usize, out: &mut Vec<Effect>) {
        let Some(slide) = self.slide() else { return };
        // A base question under a `prevent_base_clicks` layer ignores input silently.
        if self.base_clicks_prevented_on(slide) {
            return;
        }
        let Some(question) = &slide.question else {
            warn(out, "this slide has no question");
            return;
        };
        if question.kind != QuestionKind::Hotspot {
            warn(
                out,
                "hotspot_marker_removed does not apply to this question",
            );
            return;
        }
        if !self.question_on_screen(question) {
            warn(out, "the question is not on screen yet");
            return;
        }
        if self.question_locked_on_slide(slide) {
            warn(out, "this question is already answered");
            return;
        }
        if index >= self.st.hotspot_markers.len() {
            warn(out, "hotspot marker index out of bounds");
            return;
        }
        self.st.answer_required = false;
        self.st.hotspot_markers.remove(index);
        out.push(Effect::HotspotMarked {
            markers: self.st.hotspot_markers.clone(),
        });
    }

    pub(super) fn word_bank_placed(
        &mut self,
        blank: usize,
        word: Option<usize>,
        out: &mut Vec<Effect>,
    ) {
        let Some(slide) = self.slide() else { return };
        // A base question under a `prevent_base_clicks` layer ignores input silently.
        if self.base_clicks_prevented_on(slide) {
            return;
        }
        let Some(question) = &slide.question else {
            warn(out, "this slide has no question");
            return;
        };
        if question.kind != QuestionKind::WordBank {
            warn(out, "word_bank_placed does not apply to this question");
            return;
        }
        if !self.question_on_screen(question) {
            warn(out, "the question is not on screen yet");
            return;
        }
        if self.question_locked_on_slide(slide) {
            warn(out, "this question is already answered");
            return;
        }
        let blanks = question.word_bank_blanks().len();
        let bank = question.word_bank_words().len();
        if blank >= blanks {
            warn(out, format!("blank {blank} does not exist"));
            return;
        }
        if word.is_some_and(|idx| idx >= bank) {
            warn(out, "that word is not in the bank");
            return;
        }
        if self.st.word_bank.len() != blanks {
            self.st.word_bank = vec![None; blanks];
        }
        if let Some(idx) = word
            && !question.word_bank_reuse
        {
            // A bank word used once leaves the bank: using it again moves it.
            for (other, fill) in self.st.word_bank.iter_mut().enumerate() {
                if other != blank && *fill == Some(idx) {
                    *fill = None;
                    out.push(Effect::WordBankChanged {
                        blank: other,
                        word: None,
                    });
                }
            }
        }
        self.st.answer_required = false;
        if let Some(slot) = self.st.word_bank.get_mut(blank) {
            *slot = word;
        }
        out.push(Effect::WordBankChanged { blank, word });
    }

    pub(super) fn seed_word_bank(&mut self, slide: &Slide) {
        let Some(question) = &slide.question else {
            return;
        };
        if question.kind != QuestionKind::WordBank {
            return;
        }
        let blanks = question.word_bank_blanks().len();
        self.st.word_bank = vec![None; blanks];
        let attempt = self
            .st
            .answers
            .get(&slide.id)
            .map(|a| a.attempts)
            .unwrap_or(0);
        self.st.word_bank_order = shuffled_bank_order(question, seed_for(&slide.id, attempt));
    }

    pub(super) fn seed_sequence(&mut self, slide: &Slide) {
        let Some(question) = &slide.question else {
            return;
        };
        if question.kind != QuestionKind::Sequence {
            return;
        }
        let ids: Vec<String> = question.choices.iter().map(|c| c.id.clone()).collect();
        let attempt = self
            .st
            .answers
            .get(&slide.id)
            .map(|a| a.attempts)
            .unwrap_or(0);
        self.st.sequence = sequence_order(&ids, seed_for(&slide.id, attempt));
    }

    pub(super) fn grade(&mut self, q: &mut Queue, out: &mut Vec<Effect>) {
        let Some(slide) = self.slide() else { return };
        let Some(question) = &slide.question else {
            warn(out, "submit_question on a slide without a question");
            return;
        };
        if self.question_locked_on_slide(slide) {
            warn(out, "this question is already answered");
            return;
        }
        // A fill-in bound to a text entry grades the text in that object's
        // variable, however it got there (typing in the object, a trigger,
        // or `text_entered`, which mirrors into the variable above).
        if question.kind == QuestionKind::FillIn
            && let Some(id) = question.input_object.as_deref()
            && let Some((object, _)) = slide.object(id)
            && let coursecraft_course::ObjectKind::TextEntry { variable, .. } = &object.kind
            && let Some(coursecraft_course::Value::Text(text)) = self.st.variables.get(variable)
        {
            self.st.text_entry = cap_chars(text, TEXT_CAP);
        }
        let verdict = if question.kind == QuestionKind::Freeform {
            GradeCheck::Graded(
                question
                    .correct_when
                    .as_ref()
                    .is_some_and(|condition| self.eval(condition, 0)),
            )
        } else {
            let decimal_comma =
                coursecraft_course::language_uses_decimal_comma(self.course.language.as_deref());
            grade_answer(
                question,
                &self.st.selected,
                &self.st.text_entry,
                &self.st.sequence,
                &self.st.matches,
                &self.st.word_bank,
                &self.st.hotspot_markers,
                &self.st.drops,
                decimal_comma,
            )
        };
        let correct = match verdict {
            GradeCheck::Required => {
                self.st.answer_required = true;
                out.push(Effect::AnswerRequired);
                return;
            }
            GradeCheck::Graded(correct) => {
                self.st.answer_required = false;
                correct
            }
        };
        // Capture the submitted answer before any shuffle or reset. The effect
        // stream is unchanged; hosts read it from the player state.
        self.st.last_response = Some(learner_response(
            question,
            correct,
            &self.st.selected,
            &self.st.text_entry,
            &self.st.sequence,
            &self.st.matches,
            &self.st.word_bank,
            &self.st.hotspot_markers,
            &self.st.drops,
        ));
        let kind = question.kind;
        let limit = question.attempts;
        let choice_ids: Vec<String> = question.choices.iter().map(|c| c.id.clone()).collect();
        let slide_id = slide.id.clone();
        let prev = self.st.answers.get(&slide_id).map_or(0, |a| a.attempts);
        let attempts = prev.saturating_add(1);
        let still_open = !correct && (limit == 0 || attempts < limit);
        let by_choice = choice_feedback(question, &self.st.selected)
            .or_else(|| self.object_feedback_layer(question));
        // A wrong answer with attempts left shows the try again layer when one is
        // set, even with feedback by choice; the choice's own feedback layer
        // shows on the final attempt (and for a correct answer).
        let feedback = if !correct && still_open {
            question
                .try_again_layer
                .clone()
                .or_else(|| by_choice.clone())
                .or_else(|| question.incorrect_layer.clone())
        } else {
            by_choice.clone().or_else(|| {
                if correct {
                    question.correct_layer.clone()
                } else {
                    question.incorrect_layer.clone()
                }
            })
        };
        let points = awarded_points(
            question,
            correct,
            &self.st.selected,
            &self.st.sequence,
            &self.st.matches,
            &self.st.word_bank,
            &self.st.hotspot_markers,
            &self.st.drops,
        );
        self.st.answers.insert(
            slide_id.clone(),
            Answer {
                correct,
                attempts,
                points,
            },
        );
        // Snapshot the submitted answer state for answer review, before any
        // sequence reshuffle below. Re-grading replaces the snapshot.
        self.st.review_answers.insert(
            slide_id.clone(),
            crate::AnswerSnapshot {
                selected: self.st.selected.clone(),
                text_entry: self.st.text_entry.clone(),
                sequence: self.st.sequence.clone(),
                matches: self.st.matches.clone(),
                word_bank: self.st.word_bank.clone(),
                word_bank_order: self.st.word_bank_order.clone(),
                hotspot_markers: self.st.hotspot_markers.clone(),
                drops: self.st.drops.clone(),
                drop_offsets: self
                    .st
                    .drops
                    .keys()
                    .filter_map(|item| {
                        self.st
                            .object_offsets
                            .get(item)
                            .map(|offset| (item.clone(), *offset))
                    })
                    .collect(),
                // The pick's feedback layer for a freeform question, resolved
                // while the pick is still in its submitted state.
                object_feedback_layer: if kind == QuestionKind::Freeform {
                    by_choice.clone()
                } else {
                    None
                },
            },
        );
        let attempts_left = (limit != 0).then(|| limit.saturating_sub(attempts));
        out.push(Effect::QuestionAnswered {
            slide: slide_id.clone(),
            correct,
            points,
            attempts_left,
        });
        if kind == QuestionKind::Sequence && still_open {
            self.st.sequence = sequence_order(&choice_ids, seed_for(&slide_id, attempts));
        }
        if kind == QuestionKind::WordBank && still_open {
            self.st.word_bank_order = shuffled_bank_order(question, seed_for(&slide_id, attempts));
        }
        if kind == QuestionKind::DragDrop && question.drop_states_on_submit {
            let snap_to_center = question.snap_to_center;
            let placed: Vec<(String, bool)> = question
                .drag_items
                .iter()
                .filter_map(|d| {
                    self.st
                        .drops
                        .get(&d.item)
                        .map(|t| (d.item.clone(), d.is_right_on(Some(t))))
                })
                .collect();
            for (item, on_own) in placed {
                self.set_drop_state(&item, Some(on_own), q, out);
                if snap_to_center
                    && let Some(target_id) = self.st.drops.get(&item).cloned()
                    && let Some(slide) = self.slide()
                    && let Some((obj, _)) = slide.object(&item)
                    && let Some((tobj, _)) = slide.object(&target_id)
                {
                    let obj_frame = self.effective_object_frame(obj);
                    let tobj_frame = self.effective_object_frame(tobj);
                    if obj_frame.x.is_finite()
                        && obj_frame.y.is_finite()
                        && obj_frame.w.is_finite()
                        && obj_frame.h.is_finite()
                        && tobj_frame.x.is_finite()
                        && tobj_frame.y.is_finite()
                        && tobj_frame.w.is_finite()
                        && tobj_frame.h.is_finite()
                    {
                        let offset = (
                            tobj_frame.x + tobj_frame.w * 0.5 - obj_frame.w * 0.5 - obj_frame.x,
                            tobj_frame.y + tobj_frame.h * 0.5 - obj_frame.h * 0.5 - obj_frame.y,
                        );
                        if offset.0.is_finite() && offset.1.is_finite() {
                            self.st.object_offsets.insert(item.clone(), offset);
                            if let Some(snapshot) = self.st.review_answers.get_mut(&slide_id) {
                                snapshot.drop_offsets.insert(item, offset);
                            }
                        }
                    }
                }
            }
        }
        if let Some(layer) = feedback {
            self.show_layer(&layer, q, out);
        }
    }

    pub(super) fn results(&mut self, out: &mut Vec<Effect>) {
        self.st.quiz_attempts = self.st.quiz_attempts.saturating_add(1);
        let (raw, max) = self.score_points_and_max();
        // `score_percent` is the one percent rule (points share, with the
        // BH-B5 graded-share fallback when graded questions total 0 points,
        // and 100 when there are no graded questions): `Course.ScorePercent`
        // and `Quiz.Passed` read the same value.
        let percent = u8::try_from(self.score_percent()).unwrap_or(100);
        let status = match self.course.quiz {
            Some(qz) if percent >= qz.passing_percent => CompletionStatus::Passed,
            Some(_) => CompletionStatus::Failed,
            None => CompletionStatus::Completed,
        };
        let clamp = |v: u64| u32::try_from(v).unwrap_or(u32::MAX);
        out.push(Effect::Score {
            raw: clamp(raw),
            max: clamp(max),
            percent,
            status,
        });
        out.push(Effect::Completion { status });
    }

    /// Whether `slide` holds a question the quiz covers: any question but a practice
    /// one, or any question at all when every question is practice (`quiz` is
    /// [`Self::has_quiz_questions`]). Practice questions stay out of retry and review.
    fn in_quiz(slide: &Slide, quiz: bool) -> bool {
        slide
            .question
            .as_ref()
            .is_some_and(|q| !quiz || !q.practice)
    }

    /// Whether the course has a question that is not practice, in a scene or a bank.
    fn has_quiz_questions(&self) -> bool {
        self.course
            .slides()
            .chain(self.course.banks.iter().flat_map(|b| b.slides.iter()))
            .any(|s| s.question.as_ref().is_some_and(|q| !q.practice))
    }

    /// First play-order slide with a quiz question that has been answered.
    fn first_answered_question(&self) -> Option<usize> {
        let graded = self.has_quiz_questions();
        self.slides
            .iter()
            .position(|s| Self::in_quiz(s, graded) && self.st.answers.contains_key(&s.id))
    }

    pub(super) fn retry_quiz(&mut self, q: &mut Queue, out: &mut Vec<Effect>) {
        // Check first: with no question anywhere, warn and do nothing (or hit preview boundary).
        if !self.slides.iter().any(|s| s.question.is_some()) {
            if self.preview_subset.is_some() {
                self.preview_boundary_hit = true;
            } else {
                warn(out, "retry_quiz on a course without any question");
            }
            return;
        }
        self.close_lightbox(false, out);
        let graded = self.has_quiz_questions();
        let course = self.course;
        // Answers to questions outside the quiz (practice) are kept.
        let keep = |id: &String| {
            course
                .play_slide(id)
                .is_some_and(|s| s.question.is_some() && !Self::in_quiz(s, graded))
        };
        let was_reviewing = self.st.reviewing_from.is_some();
        self.st.reviewing_from = None;
        self.st.answers.retain(|id, _| keep(id));
        self.st.review_answers.retain(|id, _| keep(id));
        self.st.selected.clear();
        self.st.text_entry.clear();
        self.st.sequence.clear();
        self.st.matches.clear();
        self.st.word_bank.clear();
        self.st.word_bank_order.clear();
        self.st.hotspot_markers.clear();
        self.st.drops.clear();
        self.clear_drag_over_silently();
        self.st.last_response = None;
        // BH-B6: a FillIn question bound to a text entry grades that object's
        // variable, so clearing the answer must also reset the variable to
        // its initial value (emitting `VariableChanged`), or the old answer
        // would carry into the retry. Collected from the pre-rebuild play
        // order, for quiz questions only (practice answers are kept), and
        // de-duplicated when questions share a variable.
        let mut fill_in_resets: Vec<(String, Value)> = Vec::new();
        for slide in self.slides.iter().filter(|s| Self::in_quiz(s, graded)) {
            let Some(question) = slide.question.as_ref() else {
                continue;
            };
            if question.kind != QuestionKind::FillIn {
                continue;
            }
            let Some(input_id) = question.input_object.as_deref() else {
                continue;
            };
            let Some((object, _)) = slide.object(input_id) else {
                continue;
            };
            let ObjectKind::TextEntry { variable, .. } = &object.kind else {
                continue;
            };
            if fill_in_resets.iter().any(|(name, _)| name == variable) {
                continue;
            }
            if let Some(definition) = course.variables.iter().find(|v| &v.name == variable) {
                fill_in_resets.push((variable.clone(), definition.value.clone()));
            }
        }
        for (name, initial) in fill_in_resets {
            if self
                .st
                .variables
                .get(&name)
                .is_some_and(|current| *current == initial)
            {
                continue;
            }
            self.st.variables.insert(name.clone(), initial.clone());
            out.push(Effect::VariableChanged {
                variable: name,
                value: initial,
            });
        }
        // Run leave steps before clearing `saved_slides` or replacing `self.slides`
        // so `self.st.slide` still indexes the current play order and the current slide's
        // state is saved before question slides are forgotten.
        if self.entered {
            self.note_timeline_completed();
            self.save_current_slide();
        }
        let prev_id = (self.entered || self.st.started)
            .then(|| self.slides.get(self.st.slide).map(|s| s.id.clone()))
            .flatten();
        self.entered = false;
        // Saved slide state for question slides is forgotten.
        let question_ids: Vec<String> = self
            .slides
            .iter()
            .filter(|s| Self::in_quiz(s, graded))
            .map(|s| s.id.clone())
            .collect();
        for id in &question_ids {
            self.st.saved_slides.remove(id);
        }
        // The drops are gone, so the drop states they set go too. A freeform
        // pick is an object state too, so the objects the answer reads (the
        // `correct_when` condition and the `object_feedback` entries) go back
        // to their start states; otherwise the retried question would still
        // be answered before the learner picks anything.
        for slide in self.slides.iter().filter(|s| Self::in_quiz(s, graded)) {
            let Some(question) = slide.question.as_ref() else {
                continue;
            };
            let starts: Vec<(String, String)> = freeform_answer_objects(question)
                .into_iter()
                .map(|object| {
                    let start = slide
                        .object(&object)
                        .map_or("normal", |(obj, _)| obj.start_state())
                        .to_owned();
                    (object, start)
                })
                .collect();
            let Some(states) = self.st.object_states.get_mut(&slide.id) else {
                continue;
            };
            for drag in &question.drag_items {
                if matches!(
                    states.get(&drag.item).map(String::as_str),
                    Some("drop_correct" | "drop_incorrect")
                ) {
                    states.insert(drag.item.clone(), "normal".to_owned());
                }
            }
            for (object, start) in starts {
                states.insert(object, start);
            }
        }
        if !self.course.banks.is_empty() {
            let new_seed = seed_for(&self.st.draw_seed.to_string(), self.st.quiz_attempts) as u32;
            self.st.draw_seed = new_seed;
            let new_slides = if let Some(ref subset) = self.preview_subset {
                crate::draw::filter_subset(self.course, new_seed, subset)
                    .into_iter()
                    .map(|(slide, _)| slide)
                    .collect()
            } else {
                crate::draw::play_order(self.course, new_seed)
            };
            if !new_slides.is_empty() {
                self.slides = new_slides;
            }
        }
        if was_reviewing {
            out.push(Effect::ReviewChanged { reviewing: false });
        }
        if let Some(idx) = self.slides.iter().position(|s| Self::in_quiz(s, graded)) {
            if let Some(prev) = prev_id {
                if self.slides.get(idx).is_some_and(|next| next.id != prev) {
                    if self.st.visit_history.len() >= 50 {
                        self.st.visit_history.remove(0);
                    }
                    self.st.visit_history.push(prev);
                }
                self.enter_slide_inner(idx, false, q, out);
            } else {
                self.enter_slide(idx, q, out);
            }
        } else if self.preview_subset.is_some() {
            self.preview_boundary_hit = true;
        } else {
            warn(out, "retry_quiz on a course without any question");
        }
    }

    pub(super) fn review_quiz(&mut self, q: &mut Queue, out: &mut Vec<Effect>) {
        if self.st.reviewing_from.is_some() {
            warn(out, "already reviewing answers");
            return;
        }
        let Some(idx) = self.first_answered_question() else {
            if self.preview_subset.is_some() {
                self.preview_boundary_hit = true;
            } else {
                warn(out, "review_quiz with nothing answered");
            }
            return;
        };
        self.close_lightbox(false, out);
        let Some(current) = self.slide() else {
            warn(out, "review_quiz with no slide showing");
            return;
        };
        self.st.reviewing_from = Some(current.id.clone());
        self.enter_slide(idx, q, out);
        out.push(Effect::ReviewChanged { reviewing: true });
    }

    pub(super) fn exit_review(&mut self, q: &mut Queue, out: &mut Vec<Effect>) {
        let Some(from) = self.st.reviewing_from.take() else {
            warn(out, "exit_review while not reviewing");
            return;
        };
        self.close_lightbox(false, out);
        let idx = self.slide_position(&from);
        out.push(Effect::ReviewChanged { reviewing: false });
        match idx {
            Some(idx) => self.enter_slide(idx, q, out),
            None if self.preview_subset.is_some() => {
                self.preview_boundary_hit = true;
            }
            None => warn(out, format!("review return slide {from:?} does not exist")),
        }
    }

    /// Player Next/Previous while reviewing. Returns true when handled.
    pub(super) fn review_nav(
        &mut self,
        forward: bool,
        q: &mut Queue,
        out: &mut Vec<Effect>,
    ) -> bool {
        if self.st.reviewing_from.is_none() {
            return false;
        }
        let cur = self.st.slide;
        let graded = self.has_quiz_questions();
        let reviewed = |i: usize| {
            self.slides
                .get(i)
                .is_some_and(|s| Self::in_quiz(s, graded) && self.st.answers.contains_key(&s.id))
        };
        let target = if forward {
            (cur.saturating_add(1)..self.slides.len()).find(|&i| reviewed(i))
        } else {
            (0..cur).rev().find(|&i| reviewed(i))
        };
        match target {
            Some(idx) => {
                self.enter_slide(idx, q, out);
            }
            None if forward => {
                self.exit_review(q, out);
            }
            None if self.preview_subset.is_some() => {
                self.preview_boundary_hit = true;
            }
            None => {}
        }
        true
    }
}

impl Player<'_> {
    /// The layer a freeform question shows for the object picked when it is
    /// submitted (feedback by choice): the first `object_feedback` entry whose
    /// object is in its `selected` state.
    pub(super) fn object_feedback_layer(
        &self,
        question: &coursecraft_course::Question,
    ) -> Option<String> {
        if question.kind != QuestionKind::Freeform {
            return None;
        }
        question
            .object_feedback
            .iter()
            .find(|entry| {
                self.eval(
                    &coursecraft_course::Condition::ObjectState {
                        object: entry.object.clone(),
                        state: "selected".to_string(),
                        is: true,
                    },
                    0,
                )
            })
            .map(|entry| entry.layer.clone())
    }
}

/// The objects whose states make up a freeform question's answer: every
/// object named by its `correct_when` condition, plus the objects with an
/// `object_feedback` entry. Empty for every other kind.
pub(super) fn freeform_answer_objects(question: &coursecraft_course::Question) -> Vec<String> {
    if question.kind != QuestionKind::Freeform {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    if let Some(condition) = &question.correct_when {
        collect_condition_objects(condition, &mut out);
    }
    for entry in &question.object_feedback {
        if !out.iter().any(|object| object == &entry.object) {
            out.push(entry.object.clone());
        }
    }
    out
}

fn collect_condition_objects(condition: &coursecraft_course::Condition, out: &mut Vec<String>) {
    match condition {
        coursecraft_course::Condition::All(list) | coursecraft_course::Condition::Any(list) => {
            for child in list {
                collect_condition_objects(child, out);
            }
        }
        coursecraft_course::Condition::Not(inner) => collect_condition_objects(inner, out),
        coursecraft_course::Condition::ObjectState { object, .. } => {
            if !out.iter().any(|named| named == object) {
                out.push(object.clone());
            }
        }
        coursecraft_course::Condition::Compare { .. } => {}
    }
}

const TEXT_CAP: usize = 2000;
const SHORT_ANSWER_CAP: usize = 250;

/// The layer the one selected choice shows when submitted (feedback by choice),
/// for multiple choice and true/false.
pub(super) fn choice_feedback(
    question: &coursecraft_course::Question,
    selected: &std::collections::BTreeSet<String>,
) -> Option<String> {
    if !matches!(
        question.kind,
        QuestionKind::MultipleChoice | QuestionKind::TrueFalse
    ) || selected.len() != 1
    {
        return None;
    }
    let id = selected.iter().next()?;
    question
        .choices
        .iter()
        .find(|c| &c.id == id)
        .and_then(|c| c.feedback_layer.clone())
}

fn is_choice_kind(kind: QuestionKind) -> bool {
    matches!(
        kind,
        QuestionKind::MultipleChoice
            | QuestionKind::MultipleResponse
            | QuestionKind::TrueFalse
            | QuestionKind::Likert
    )
}

fn cap_chars(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, ch) in text.chars().enumerate() {
        if i >= max_chars {
            break;
        }
        out.push(ch);
    }
    out
}

/// FNV-1a 64 over the slide id's UTF-8 bytes followed by `attempt` as little-endian `u32`.
pub(crate) fn seed_for(slide_id: &str, attempt: u32) -> u64 {
    const OFFSET: u64 = 14_695_981_039_346_656_037;
    const PRIME: u64 = 1_099_511_628_211;
    let mut hash = OFFSET;
    for b in slide_id.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(PRIME);
    }
    for b in attempt.to_le_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

pub(crate) struct SplitMix64(pub(crate) u64);

impl SplitMix64 {
    pub(crate) fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// Shuffled bank indices for a word bank question, seeded like the sequence
/// and matching shuffles so a simulation is deterministic.
pub(crate) fn shuffled_bank_order(
    question: &coursecraft_course::Question,
    seed: u64,
) -> Vec<usize> {
    let authored: Vec<String> = question
        .word_bank_words()
        .into_iter()
        .enumerate()
        .map(|(i, _)| i.to_string())
        .collect();
    shuffled_ids(&authored, seed)
        .into_iter()
        .map(|idx| idx.parse::<usize>().unwrap_or(usize::MAX))
        .filter(|idx| *idx != usize::MAX)
        .collect()
}

/// Fisher–Yates shuffle. `ids` stays in its original order; the result is a new vec.
pub(crate) fn shuffled_ids(ids: &[String], seed: u64) -> Vec<String> {
    let mut order = ids.to_vec();
    let n = order.len();
    if n < 2 {
        return order;
    }
    let mut rng = SplitMix64(seed);
    for i in (1..n).rev() {
        let span = (i as u64).saturating_add(1);
        let j = usize::try_from(rng.next_u64() % span.max(1)).unwrap_or(i);
        if j < order.len() && i < order.len() {
            order.swap(i, j);
        }
    }
    order
}

/// Shuffled sequence order that is never the authored order when there are at least two items.
pub(crate) fn sequence_order(ids: &[String], seed: u64) -> Vec<String> {
    let mut order = shuffled_ids(ids, seed);
    if order.len() >= 2
        && order == ids
        && let Some(first) = order.first().cloned()
    {
        order.remove(0);
        order.push(first);
    }
    order
}

fn move_item(order: &mut Vec<String>, choice: &str, to: usize) {
    let Some(from) = order.iter().position(|id| id == choice) else {
        return;
    };
    let Some(id) = order.get(from).cloned() else {
        return;
    };
    order.remove(from);
    let dest = to.min(order.len());
    order.insert(dest, id);
}

enum GradeCheck {
    Required,
    Graded(bool),
}

fn answers_equal(entry: &str, accepted: &str, case_sensitive: bool) -> bool {
    if case_sensitive {
        entry == accepted
    } else {
        entry.to_lowercase() == accepted.to_lowercase()
    }
}

fn point_in_sampled_frame(
    frame: coursecraft_course::Rect,
    offset: (f32, f32),
    scale: (f32, f32),
    x: f32,
    y: f32,
) -> bool {
    if !x.is_finite()
        || !y.is_finite()
        || !frame.x.is_finite()
        || !frame.y.is_finite()
        || !frame.w.is_finite()
        || !frame.h.is_finite()
        || !offset.0.is_finite()
        || !offset.1.is_finite()
        || !scale.0.is_finite()
        || !scale.1.is_finite()
        || frame.w < 0.0
        || frame.h < 0.0
        || scale.0 < 0.0
        || scale.1 < 0.0
    {
        return false;
    }
    let cx = frame.x + offset.0 + frame.w * 0.5;
    let cy = frame.y + offset.1 + frame.h * 0.5;
    let hw = (frame.w * scale.0 * 0.5).abs();
    let hh = (frame.h * scale.1 * 0.5).abs();
    x >= cx - hw && x <= cx + hw && y >= cy - hh && y <= cy + hh
}

/// True when the point lies inside at least one correct region of the question. A point
/// that is also inside an incorrect region still counts.
fn in_correct_region(question: &coursecraft_course::Question, px: f32, py: f32) -> bool {
    question
        .regions
        .iter()
        .any(|region| region.correct && region.contains_point(px, py))
}

/// True when at least one marker lies inside the region.
fn region_has_marker(region: &coursecraft_course::HotspotRegion, markers: &[(f32, f32)]) -> bool {
    markers.iter().any(|(x, y)| region.contains_point(*x, *y))
}

/// Snapshot what the learner submitted, in the course's authored order where
/// one exists. Called only for a graded answer (never for `AnswerRequired`).
#[allow(clippy::too_many_arguments)]
fn learner_response(
    question: &coursecraft_course::Question,
    correct: bool,
    selected: &std::collections::BTreeSet<String>,
    text_entry: &str,
    sequence: &[String],
    matches: &std::collections::BTreeMap<String, String>,
    word_bank: &[Option<usize>],
    markers: &[(f32, f32)],
    drops: &std::collections::BTreeMap<String, String>,
) -> LearnerResponse {
    match question.kind {
        QuestionKind::MultipleChoice
        | QuestionKind::MultipleResponse
        | QuestionKind::TrueFalse
        | QuestionKind::Likert => LearnerResponse::Choices(
            question
                .choices
                .iter()
                .filter(|c| selected.contains(&c.id))
                .map(|c| c.id.clone())
                .collect(),
        ),
        QuestionKind::FillIn
        | QuestionKind::Numeric
        | QuestionKind::ShortAnswer
        | QuestionKind::Essay => LearnerResponse::Text(text_entry.trim().to_owned()),
        QuestionKind::Sequence => LearnerResponse::Sequence(sequence.to_vec()),
        QuestionKind::WordBank => {
            let bank = question.word_bank_words();
            LearnerResponse::Words(
                question
                    .word_bank_blanks()
                    .iter()
                    .enumerate()
                    .map(|(i, _)| {
                        word_bank
                            .get(i)
                            .copied()
                            .flatten()
                            .and_then(|idx| bank.get(idx))
                            .cloned()
                            .unwrap_or_default()
                    })
                    .collect(),
            )
        }
        QuestionKind::Matching => LearnerResponse::Pairs(
            question
                .pairs
                .iter()
                .filter_map(|p| {
                    matches
                        .get(&p.id)
                        .map(|right| (p.id.clone(), right.clone()))
                })
                .collect(),
        ),
        QuestionKind::Hotspot => {
            let mut regions = Vec::new();
            for region in &question.regions {
                let hit = markers.iter().any(|(x, y)| region.contains_point(*x, *y));
                if hit && !regions.contains(&region.id) {
                    regions.push(region.id.clone());
                }
            }
            LearnerResponse::Regions(regions)
        }
        QuestionKind::DragDrop => LearnerResponse::Pairs(
            question
                .drag_items
                .iter()
                .filter_map(|d| {
                    drops
                        .get(&d.item)
                        .map(|target| (d.item.clone(), target.clone()))
                })
                .collect(),
        ),
        QuestionKind::Freeform => {
            LearnerResponse::Text(if correct { "correct" } else { "incorrect" }.to_owned())
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn awarded_points(
    question: &coursecraft_course::Question,
    correct: bool,
    selected: &std::collections::BTreeSet<String>,
    sequence: &[String],
    matches: &std::collections::BTreeMap<String, String>,
    word_bank: &[Option<usize>],
    markers: &[(f32, f32)],
    drops: &std::collections::BTreeMap<String, String>,
) -> u32 {
    if question.is_survey() {
        return 0;
    }
    match question.scoring {
        Scoring::AllOrNothing => {
            if correct {
                question.points
            } else {
                0
            }
        }
        Scoring::PerAnswer => {
            let mut total: i64 = 0;
            for id in selected {
                if let Some(choice) = question.choices.iter().find(|c| c.id == *id) {
                    total = total.saturating_add(i64::from(choice.points));
                }
            }
            let max = i64::from(question.max_points());
            let clamped = total.clamp(0, max);
            u32::try_from(clamped).unwrap_or(0)
        }
        Scoring::Partial => {
            if correct {
                return question.points;
            }
            let (right_raw, total_raw) = match question.kind {
                QuestionKind::MultipleResponse => {
                    let selected_correct = question
                        .choices
                        .iter()
                        .filter(|c| c.correct && selected.contains(&c.id))
                        .count() as i64;
                    let selected_wrong = question
                        .choices
                        .iter()
                        .filter(|c| !c.correct && selected.contains(&c.id))
                        .count() as i64;
                    let right = selected_correct.saturating_sub(selected_wrong);
                    let total = question.choices.iter().filter(|c| c.correct).count() as i64;
                    (right, total)
                }
                QuestionKind::Sequence => {
                    let authored: Vec<&str> =
                        question.choices.iter().map(|c| c.id.as_str()).collect();
                    let mut right: i64 = 0;
                    for (i, id) in sequence.iter().enumerate() {
                        if authored.get(i).copied() == Some(id.as_str()) {
                            right = right.saturating_add(1);
                        }
                    }
                    let total = question.choices.len() as i64;
                    (right, total)
                }
                QuestionKind::Matching => {
                    let mut right: i64 = 0;
                    for p in &question.pairs {
                        if matches.get(p.id.as_str()).map(String::as_str) == Some(p.id.as_str()) {
                            right = right.saturating_add(1);
                        }
                    }
                    let total = question.pairs.len() as i64;
                    (right, total)
                }
                QuestionKind::Hotspot => {
                    if question.require_all_regions {
                        let found = question
                            .regions
                            .iter()
                            .filter(|r| r.correct && region_has_marker(r, markers))
                            .count() as i64;
                        let stray = markers
                            .iter()
                            .filter(|(x, y)| !in_correct_region(question, *x, *y))
                            .count() as i64;
                        let right = found.saturating_sub(stray);
                        let total = question.regions.iter().filter(|r| r.correct).count() as i64;
                        (right, total)
                    } else {
                        let right = markers
                            .iter()
                            .filter(|(x, y)| in_correct_region(question, *x, *y))
                            .count() as i64;
                        let total = markers.len() as i64;
                        (right, total)
                    }
                }
                QuestionKind::DragDrop => {
                    let mut right: i64 = 0;
                    let mut total: i64 = 0;
                    for drag in &question.drag_items {
                        let on = drops.get(&drag.item).map(String::as_str);
                        if drag.target.is_some() {
                            total = total.saturating_add(1);
                            if drag.is_right_on(on) {
                                right = right.saturating_add(1);
                            }
                        } else if on.is_some() {
                            // A distractor on a target cancels one right item.
                            right = right.saturating_sub(1);
                        }
                    }
                    (right.max(0), total)
                }
                QuestionKind::WordBank => {
                    let blanks = question.word_bank_blanks();
                    let bank = question.word_bank_words();
                    let mut right: i64 = 0;
                    for (i, word) in blanks.iter().enumerate() {
                        let held = word_bank
                            .get(i)
                            .copied()
                            .flatten()
                            .and_then(|idx| bank.get(idx));
                        if held == Some(word) {
                            right = right.saturating_add(1);
                        }
                    }
                    let total = blanks.len() as i64;
                    (right, total)
                }
                _ => (0, 0),
            };
            let right = right_raw.max(0);
            if total_raw <= 0 {
                return 0;
            }
            let points = i64::from(question.points);
            let result = points
                .saturating_mul(right)
                .checked_div(total_raw)
                .unwrap_or(0);
            let result = result.max(0);
            u32::try_from(result).unwrap_or(u32::MAX)
        }
    }
}

/// Parse a learner's numeric entry: surrounding spaces, one leading `+` or
/// `-`, digits with at most one decimal point (`.5` and `5.` count), and —
/// only when `decimal_comma` — one decimal comma instead of the point when
/// no point is present. Anything else (letters, exponents, a second
/// separator, thousands separators, a lone sign or point, a value too large
/// to stay finite) is `None`: not a number, graded incorrect, never a panic.
#[must_use]
pub fn parse_numeric_entry(text: &str, decimal_comma: bool) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (sign, digits) = match trimmed.strip_prefix(['+', '-']) {
        Some(rest) => {
            let sign = if trimmed.starts_with('-') { "-" } else { "" };
            (sign, rest)
        }
        None => ("", trimmed),
    };
    if digits.is_empty() {
        return None;
    }
    let points = digits.matches('.').count();
    let commas = digits.matches(',').count();
    let separator = if points == 1 && commas == 0 {
        '.'
    } else if points == 0 && commas == 1 && decimal_comma {
        ','
    } else if points == 0 && commas == 0 {
        '.'
    } else {
        return None;
    };
    if !digits.chars().all(|c| c.is_ascii_digit() || c == separator) {
        return None;
    }
    if !digits.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let normalized = format!("{sign}{}", digits.replace(',', "."));
    normalized
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

#[allow(clippy::too_many_arguments)]
fn grade_answer(
    question: &coursecraft_course::Question,
    selected: &std::collections::BTreeSet<String>,
    text_entry: &str,
    sequence: &[String],
    matches: &std::collections::BTreeMap<String, String>,
    word_bank: &[Option<usize>],
    markers: &[(f32, f32)],
    drops: &std::collections::BTreeMap<String, String>,
    decimal_comma: bool,
) -> GradeCheck {
    match question.kind {
        QuestionKind::MultipleChoice | QuestionKind::MultipleResponse | QuestionKind::TrueFalse => {
            if selected.is_empty() {
                GradeCheck::Required
            } else {
                let correct = question
                    .choices
                    .iter()
                    .all(|c| c.correct == selected.contains(&c.id));
                GradeCheck::Graded(correct)
            }
        }
        QuestionKind::FillIn => {
            let entry = text_entry.trim();
            if entry.is_empty() {
                GradeCheck::Required
            } else {
                let correct = question
                    .accepted
                    .iter()
                    .any(|answer| answers_equal(entry, answer.trim(), question.case_sensitive));
                GradeCheck::Graded(correct)
            }
        }
        QuestionKind::Numeric => {
            let entry = text_entry.trim();
            if entry.is_empty() {
                GradeCheck::Required
            } else {
                let correct = parse_numeric_entry(entry, decimal_comma)
                    .is_some_and(|value| question.numeric_answers.iter().any(|a| a.matches(value)));
                GradeCheck::Graded(correct)
            }
        }
        QuestionKind::Sequence => {
            let authored: Vec<&str> = question.choices.iter().map(|c| c.id.as_str()).collect();
            let current: Vec<&str> = sequence.iter().map(String::as_str).collect();
            GradeCheck::Graded(authored == current)
        }
        QuestionKind::WordBank => {
            let blanks = question.word_bank_blanks();
            let bank = question.word_bank_words();
            let complete = !blanks.is_empty()
                && blanks
                    .iter()
                    .enumerate()
                    .all(|(i, _)| word_bank.get(i).is_some_and(|fill| fill.is_some()));
            if !complete {
                GradeCheck::Required
            } else {
                // Exact word match, case as authored.
                let correct = blanks.iter().enumerate().all(|(i, word)| {
                    word_bank
                        .get(i)
                        .copied()
                        .flatten()
                        .and_then(|idx| bank.get(idx))
                        .map(String::as_str)
                        == Some(word.as_str())
                });
                GradeCheck::Graded(correct)
            }
        }
        QuestionKind::Matching => {
            let complete = question
                .pairs
                .iter()
                .all(|p| matches.contains_key(p.id.as_str()));
            if !complete {
                GradeCheck::Required
            } else {
                let correct = question
                    .pairs
                    .iter()
                    .all(|p| matches.get(p.id.as_str()).map(String::as_str) == Some(p.id.as_str()));
                GradeCheck::Graded(correct)
            }
        }
        QuestionKind::Hotspot => {
            if markers.is_empty() {
                GradeCheck::Required
            } else {
                let all_inside = markers
                    .iter()
                    .all(|(x, y)| in_correct_region(question, *x, *y));
                let all_found = !question.require_all_regions
                    || question
                        .regions
                        .iter()
                        .filter(|region| region.correct)
                        .all(|region| region_has_marker(region, markers));
                GradeCheck::Graded(all_inside && all_found)
            }
        }
        QuestionKind::DragDrop => {
            if drops.is_empty() {
                GradeCheck::Required
            } else {
                let correct = question
                    .drag_items
                    .iter()
                    .all(|drag| drag.is_right_on(drops.get(&drag.item).map(String::as_str)));
                GradeCheck::Graded(correct)
            }
        }
        QuestionKind::Likert => {
            if selected.is_empty() {
                GradeCheck::Required
            } else {
                GradeCheck::Graded(true)
            }
        }
        QuestionKind::ShortAnswer | QuestionKind::Essay => {
            if text_entry.trim().is_empty() {
                GradeCheck::Required
            } else {
                GradeCheck::Graded(true)
            }
        }
        // Graded in `grade`, which has the player state the condition needs.
        QuestionKind::Freeform => GradeCheck::Graded(false),
    }
}
