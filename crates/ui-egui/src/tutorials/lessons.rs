//! Built-in guided tutorial lessons.
//!
//! Texts reference exact interface names through the same `tl!` keys as the
//! ribbon and panels, so they match in every language.

use coursecraft_course::{
    Action, Course, Event, ObjectKind, PlaceholderKind, PublishSettings, QuestionKind, Slide,
};
use serde_json::json;

use super::{ActiveLesson, Lesson, ObjectMatcher, Step, Target, current_slide};
use crate::publish::PublishDestination;
use crate::{Editor, dock, i18n::translate_with};

/// Default placeholder prompt installed by `question.insert`.
const DEFAULT_QUESTION_PROMPT: &str = "Enter question prompt here";

/// All built-in guided tutorials in display order.
pub const LESSONS: &[Lesson] = &[FIRST_SLIDE, FIRST_QUIZ, BUTTON_OPENS_LAYER, PUBLISH_COURSE];

/// Look up a built-in lesson by its stable id.
#[must_use]
pub fn find_lesson(id: &str) -> Option<&'static Lesson> {
    LESSONS.iter().find(|l| l.id == id)
}

/// Build a fresh practice course tailored for `lesson`.
#[must_use]
pub(super) fn build_practice_course(lesson: &Lesson) -> Course {
    let mut course = match lesson.id {
        "first-quiz" => titled_practice_course(
            tl!("Quick check"),
            tl!("Add a multiple choice question after this slide."),
        ),
        "button-opens-layer" => titled_practice_course(
            tl!("Try a button"),
            tl!("Add a button below, then show a layer when it is clicked."),
        ),
        "publish-course" => publish_practice_course(),
        _ => blank_practice_course(),
    };
    course.title = translate_with("Practice: {lesson}", &[("lesson", tl!(lesson.title))]);
    course
}

fn blank_practice_course() -> Course {
    crate::welcome::template_course(crate::TemplateId::Blank).unwrap_or_else(|_| {
        coursecraft_engine::Session::new_course_with_size(
            "Practice Course",
            coursecraft_course::Size { w: 1280, h: 720 },
        )
        .course
    })
}

fn titled_practice_course(heading: &str, body: &str) -> Course {
    let mut session = coursecraft_engine::Session::new_course_with_size(
        "Practice Course",
        coursecraft_course::Size { w: 1280, h: 720 },
    );
    let first_slide_id = session.course.slides().next().map(|s| s.id.clone());
    if let Some(slide_id) = first_slide_id {
        let _ = session.execute(
            "slide.update",
            &json!({ "slide": slide_id, "title": heading }),
        );
        fill_layout(&mut session, &slide_id, heading, body);
    }
    session.course
}

/// Write `heading` and `body` into the title and text places of the slide's layout, so
/// a practice slide looks like one a person filled in, with no empty place left over it.
fn fill_layout(
    session: &mut coursecraft_engine::Session,
    slide_id: &str,
    heading: &str,
    body: &str,
) {
    let places: Vec<(String, bool)> = session
        .course
        .slide(slide_id)
        .map(|slide| {
            session
                .course
                .slide_placeholders(slide)
                .into_iter()
                .map(|o| {
                    let title = o.placeholder == Some(PlaceholderKind::Title);
                    (o.id.clone(), title)
                })
                .collect()
        })
        .unwrap_or_default();
    let title = places.iter().find(|(_, title)| *title);
    let text = places.iter().find(|(_, title)| !*title);
    for (place, words) in [(title, heading), (text, body)] {
        if let Some((id, _)) = place {
            let _ = session.execute(
                "slide.fill_placeholder",
                &json!({
                    "slide": slide_id,
                    "placeholder": id,
                    "kind": { "type": "text", "text": words }
                }),
            );
        }
    }
}

fn publish_practice_course() -> Course {
    let mut session = coursecraft_engine::Session::new_course_with_size(
        "Practice Course",
        coursecraft_course::Size { w: 1280, h: 720 },
    );
    let scene_id = session.course.scenes.first().map(|sc| sc.id.clone());
    let first_slide_id = session.course.slides().next().map(|s| s.id.clone());
    if let Some(slide_id) = first_slide_id {
        let _ = session.execute(
            "slide.update",
            &json!({ "slide": slide_id, "title": tl!("Welcome") }),
        );
        fill_layout(
            &mut session,
            &slide_id,
            tl!("Welcome"),
            tl!("Click the button to see a note."),
        );
        let btn_id = session
            .execute(
                "object.add",
                &json!({
                    "slide": slide_id,
                    "kind": { "type": "button", "label": tl!("Read more") },
                    "frame": { "x": 530.0, "y": 540.0, "w": 220.0, "h": 54.0 },
                    "name": tl!("Read more")
                }),
            )
            .ok()
            .and_then(|v| v["id"].as_str().map(str::to_owned));
        let layer_id = session
            .execute(
                "layer.add",
                &json!({ "slide": slide_id, "name": tl!("Note") }),
            )
            .ok()
            .and_then(|v| v["id"].as_str().map(str::to_owned));
        if let Some(lid) = layer_id {
            let _ = session.execute(
                "object.add",
                &json!({
                    "slide": slide_id,
                    "layer": lid,
                    "kind": { "type": "text", "text": tl!("This note blocks clicks until it is fixed.") },
                    "frame": { "x": 160.0, "y": 200.0, "w": 960.0, "h": 88.0 },
                    "name": tl!("Note")
                }),
            );
            let _ = session.execute(
                "layer.update",
                &json!({
                    "slide": slide_id,
                    "layer": lid,
                    "prevent_base_clicks": true
                }),
            );
            if let Some(bid) = btn_id {
                let _ = session.execute(
                    "trigger.add",
                    &json!({
                        "slide": slide_id,
                        "trigger": {
                            "when": { "event": "click", "object": bid },
                            "action": { "action": "show_layer", "layer": lid }
                        }
                    }),
                );
            }
        }
    }
    if let Some(sc_id) = scene_id
        && let Ok(v) = session.execute(
            "slide.add",
            &json!({ "scene": sc_id, "title": tl!("Summary") }),
        )
        && let Some(slide2) = v["id"].as_str()
    {
        let layout = session
            .course
            .slides()
            .next()
            .and_then(|s| s.master.clone());
        if let Some(slide) = session.course.slide_mut(slide2) {
            slide.master = layout;
        }
        fill_layout(
            &mut session,
            slide2,
            tl!("Summary"),
            tl!("Everything is ready to check and publish."),
        );
        let finish_id = session
            .execute(
                "object.add",
                &json!({
                    "slide": slide2,
                    "kind": { "type": "button", "label": tl!("Finish") },
                    "frame": { "x": 550.0, "y": 540.0, "w": 180.0, "h": 54.0 },
                    "name": tl!("Finish")
                }),
            )
            .ok()
            .and_then(|v| v["id"].as_str().map(str::to_owned));
        if let Some(fid) = finish_id {
            let _ = session.execute(
                "trigger.add",
                &json!({
                    "slide": slide2,
                    "trigger": {
                        "when": { "event": "click", "object": fid },
                        "action": { "action": "complete_course", "status": "completed" }
                    }
                }),
            );
        }
    }
    // Start Publish on "For review" so choosing Web or LMS is a real user choice.
    session.course.editor.last_publish = Some(PublishSettings {
        standard: "review".to_owned(),
        ..PublishSettings::default()
    });
    session.course
}

const FIRST_SLIDE_STEPS: &[Step] = &[
    Step {
        id: "add-title",
        text: || {
            translate_with(
                "Open the {tab} tab, click {button}, then click near the top of the slide.",
                &[("tab", tl!("Insert")), ("button", tl!("Text Box"))],
            )
        },
        target: |_| Target::RibbonButton("insert.text_box"),
        spec_targets: &[Target::RibbonButton("insert.text_box")],
        expected_dialog: None,
        done: |editor, _| {
            current_slide(editor).is_some_and(|s| {
                s.objects
                    .iter()
                    .any(|o| matches!(o.kind, ObjectKind::Text { .. }))
            })
        },
    },
    Step {
        id: "type-title",
        text: || {
            tl!("Type a title for your slide, then click an empty part of the slide when you are done.")
                .to_owned()
        },
        target: |_| Target::CanvasObject(ObjectMatcher::FirstText),
        spec_targets: &[Target::CanvasObject(ObjectMatcher::FirstText)],
        expected_dialog: None,
        done: |editor, _| {
            let Some(slide) = current_slide(editor) else {
                return false;
            };
            let committed = slide.objects.iter().any(|o| match &o.kind {
                ObjectKind::Text { text, runs, .. } => {
                    !text.trim().is_empty() || runs.iter().any(|r| !r.text.trim().is_empty())
                }
                _ => false,
            });
            if committed {
                return true;
            }
            // Count live typing before the user commits the inline edit.
            editor.ui.inline_edit.as_ref().is_some_and(|edit| {
                edit.slide == slide.id
                    && !edit.is_button
                    && !edit.is_shape
                    && edit.cell.is_none()
                    && !edit.buffer.trim().is_empty()
            })
        },
    },
    Step {
        id: "add-visual",
        text: || {
            translate_with(
                "Open the {tab} tab and choose {shape} or {picture} to add something visual to the slide.",
                &[
                    ("tab", tl!("Insert")),
                    ("shape", tl!("Shape")),
                    ("picture", tl!("Picture")),
                ],
            )
        },
        target: |_| Target::RibbonButtonAny(&["insert.shape", "insert.picture"]),
        spec_targets: &[Target::RibbonButtonAny(&["insert.shape", "insert.picture"])],
        expected_dialog: None,
        done: |editor, _| has_shape_or_image(editor),
    },
    Step {
        id: "move-visual",
        text: || tl!("Drag the shape or picture to a new spot on the slide.").to_owned(),
        target: |_| Target::CanvasObject(ObjectMatcher::FirstShapeOrImage),
        spec_targets: &[Target::CanvasObject(ObjectMatcher::FirstShapeOrImage)],
        expected_dialog: None,
        done: |editor, active| has_moved_shape_or_image(editor, active),
    },
    Step {
        id: "animate-visual",
        text: || {
            translate_with(
                "Select your shape or picture, open the {tab} tab, and pick an effect under {group}.",
                &[
                    ("tab", tl!("Animations")),
                    ("group", tl!("Entrance Animations")),
                ],
            )
        },
        target: |editor| {
            if visual_is_selected(editor) {
                Target::RibbonButton("animations.entrance")
            } else {
                Target::CanvasObject(ObjectMatcher::FirstShapeOrImage)
            }
        },
        spec_targets: &[
            Target::RibbonButton("animations.entrance"),
            Target::CanvasObject(ObjectMatcher::FirstShapeOrImage),
        ],
        expected_dialog: None,
        done: |editor, _| current_slide(editor).is_some_and(slide_has_animated_visual),
    },
    Step {
        id: "preview-slide",
        text: || {
            translate_with(
                "Click {preview} at the top of the window to see how your slide looks and moves.",
                &[("preview", tl!("Preview"))],
            )
        },
        target: |editor| {
            if editor.preview.is_some() {
                Target::Dialog("preview")
            } else {
                Target::TopBarButton("strip.preview")
            }
        },
        spec_targets: &[
            Target::Dialog("preview"),
            Target::TopBarButton("strip.preview"),
        ],
        expected_dialog: Some("preview"),
        done: |editor, active| {
            current_slide(editor).is_some_and(|s| {
                slide_has_animated_visual(s)
                    && (active.previewed_animated_slides.contains(&s.id)
                        || editor.preview.as_ref().is_some_and(|p| {
                            p.is_valid() && p.current_slide_id() == Some(s.id.as_str())
                        }))
            })
        },
    },
];

/// First guided lesson: create a simple animated slide and preview it.
pub const FIRST_SLIDE: Lesson = Lesson {
    id: "first-slide",
    title: "Your first slide",
    summary: "Add a title, insert a shape or picture, animate it, and preview it.",
    minutes: 3,
    steps: FIRST_SLIDE_STEPS,
};

const FIRST_QUIZ_STEPS: &[Step] = &[
    Step {
        id: "add-question",
        text: || {
            translate_with(
                "Open the {tab} tab, click the arrow beside {button}, and choose {kind}.",
                &[
                    ("tab", tl!("Slides")),
                    ("button", tl!("Question")),
                    ("kind", tl!("Multiple choice")),
                ],
            )
        },
        target: |_| Target::RibbonButton("slides.question"),
        spec_targets: &[Target::RibbonButton("slides.question")],
        expected_dialog: None,
        done: |editor, _| first_mc_slide(editor).is_some(),
    },
    Step {
        id: "write-question",
        text: || {
            translate_with(
                "Open the {panel} panel and type your question under {field}.",
                &[("panel", tl!("Question")), ("field", tl!("Prompt"))],
            )
        },
        target: |editor| {
            if current_slide_is_mc(editor) {
                Target::Panel(dock::Panel::Question)
            } else if let Some(idx) = first_mc_slide_index(editor) {
                Target::SlideInList(idx)
            } else {
                Target::Panel(dock::Panel::Question)
            }
        },
        spec_targets: &[Target::Panel(dock::Panel::Question), Target::SlideInList(1)],
        expected_dialog: None,
        done: |editor, _| {
            let committed = editor.session.course.slides().any(|s| {
                s.question.as_ref().is_some_and(|q| {
                    q.kind == QuestionKind::MultipleChoice
                        && !q.prompt.trim().is_empty()
                        && q.prompt.trim() != DEFAULT_QUESTION_PROMPT
                })
            });
            if committed {
                return true;
            }
            // Count live typing in the Question panel before the field loses focus.
            editor
                .session
                .course
                .slide(&editor.ui.question.last_synced_slide)
                .and_then(|s| s.question.as_ref())
                .is_some_and(|q| q.kind == QuestionKind::MultipleChoice)
                && !editor.ui.question.prompt.trim().is_empty()
                && editor.ui.question.prompt.trim() != DEFAULT_QUESTION_PROMPT
        },
    },
    Step {
        id: "mark-correct",
        text: || {
            translate_with(
                "Under {panel}, click the circle beside another choice to mark it as the right answer.",
                &[("panel", tl!("Question"))],
            )
        },
        target: |editor| {
            if current_slide_is_mc(editor) {
                Target::Panel(dock::Panel::Question)
            } else if let Some(idx) = first_mc_slide_index(editor) {
                Target::SlideInList(idx)
            } else {
                Target::Panel(dock::Panel::Question)
            }
        },
        spec_targets: &[Target::Panel(dock::Panel::Question), Target::SlideInList(1)],
        expected_dialog: None,
        done: |editor, active| {
            editor.session.course.slides().any(|s| {
                s.question.as_ref().is_some_and(|q| {
                    q.kind == QuestionKind::MultipleChoice
                        && active.has_changed_correct_choice(&s.id, q)
                })
            })
        },
    },
    Step {
        id: "look-at-feedback",
        text: || {
            translate_with(
                "In {panel}, click the {correct} or {incorrect} layer to see the feedback learners get.",
                &[
                    ("panel", tl!("Slide Layers")),
                    ("correct", tl!("Correct")),
                    ("incorrect", tl!("Incorrect")),
                ],
            )
        },
        target: |editor| {
            if current_slide_is_mc(editor) {
                Target::Panel(dock::Panel::Layers)
            } else if let Some(idx) = first_mc_slide_index(editor) {
                Target::SlideInList(idx)
            } else {
                Target::Panel(dock::Panel::Layers)
            }
        },
        spec_targets: &[Target::Panel(dock::Panel::Layers), Target::SlideInList(1)],
        expected_dialog: None,
        done: |editor, active| has_viewed_feedback_layer(editor, active),
    },
    Step {
        id: "add-results-slide",
        text: || {
            translate_with(
                "Open the {tab} tab and click {button} to add a slide that shows the learner's score.",
                &[("tab", tl!("Slides")), ("button", tl!("Results Slide"))],
            )
        },
        target: |_| Target::RibbonButton("slides.results"),
        spec_targets: &[Target::RibbonButton("slides.results")],
        expected_dialog: None,
        done: |editor, _| editor.session.course.results_slides().next().is_some(),
    },
    Step {
        id: "preview-quiz",
        text: || {
            translate_with(
                "Click the arrow beside {preview} at the top of the window and choose {whole_course} to try your question and see your score.",
                &[
                    ("preview", tl!("Preview")),
                    ("whole_course", tl!("Preview whole course")),
                ],
            )
        },
        target: |editor| {
            if editor.preview.is_some() {
                Target::Dialog("preview")
            } else {
                Target::TopBarButton("strip.preview")
            }
        },
        spec_targets: &[
            Target::Dialog("preview"),
            Target::TopBarButton("strip.preview"),
        ],
        expected_dialog: Some("preview"),
        done: |editor, active| {
            active.previewed_whole_course
                || editor
                    .preview
                    .as_ref()
                    .is_some_and(|p| p.is_valid() && !p.is_partial_preview())
        },
    },
];

/// Second guided lesson: build a multiple choice question with feedback and results.
pub const FIRST_QUIZ: Lesson = Lesson {
    id: "first-quiz",
    title: "Your first quiz",
    summary: "Add a multiple choice question, mark the answer, check feedback, and add a results slide.",
    minutes: 4,
    steps: FIRST_QUIZ_STEPS,
};

const BUTTON_OPENS_LAYER_STEPS: &[Step] = &[
    Step {
        id: "add-button",
        text: || {
            translate_with(
                "Open the {tab} tab, click {button}, then drag on the slide to place it.",
                &[("tab", tl!("Insert")), ("button", tl!("Button"))],
            )
        },
        target: |_| Target::RibbonButton("insert.button"),
        spec_targets: &[Target::RibbonButton("insert.button")],
        expected_dialog: None,
        done: |editor, _| {
            current_slide(editor).is_some_and(|s| {
                s.objects
                    .iter()
                    .any(|o| matches!(o.kind, ObjectKind::Button { .. }))
            })
        },
    },
    Step {
        id: "add-layer",
        text: || {
            translate_with(
                "Open the {tab} tab and click {button} to add a layer on top of the slide.",
                &[("tab", tl!("Insert")), ("button", tl!("Slide Layer"))],
            )
        },
        target: |_| Target::RibbonButton("insert.slide_layer"),
        spec_targets: &[Target::RibbonButton("insert.slide_layer")],
        expected_dialog: None,
        done: |editor, _| current_slide(editor).is_some_and(|s| !s.layers.is_empty()),
    },
    Step {
        id: "write-on-layer",
        text: || {
            translate_with(
                "Select your new layer in {panel}, add a {text_box} or {shape}, and write a short message on it.",
                &[
                    ("panel", tl!("Slide Layers")),
                    ("text_box", tl!("Text Box")),
                    ("shape", tl!("Shape")),
                ],
            )
        },
        target: |editor| {
            if editor.selection.layer.is_none() {
                Target::Panel(dock::Panel::Layers)
            } else {
                Target::RibbonButtonAny(&["insert.text_box", "insert.shape"])
            }
        },
        spec_targets: &[
            Target::Panel(dock::Panel::Layers),
            Target::RibbonButtonAny(&["insert.text_box", "insert.shape"]),
        ],
        expected_dialog: None,
        done: |editor, _| has_text_on_layer(editor),
    },
    Step {
        id: "add-trigger",
        text: || {
            translate_with(
                "Click {base} in {panel}, select your button, open {tab}, click {action}, choose {show_layer}, and click {add}.",
                &[
                    ("base", tl!("Base layer")),
                    ("panel", tl!("Slide Layers")),
                    ("tab", tl!("Format")),
                    ("action", tl!("On Click")),
                    ("show_layer", tl!("Show layer")),
                    ("add", tl!("Add")),
                ],
            )
        },
        target: |editor| {
            if editor.ui.trigger_form.is_some() {
                Target::Dialog("trigger_editor")
            } else if editor.selection.layer.is_some() {
                Target::Panel(dock::Panel::Layers)
            } else if button_is_selected(editor) {
                Target::RibbonButton("button_fmt.action")
            } else {
                Target::CanvasObject(ObjectMatcher::FirstButton)
            }
        },
        spec_targets: &[
            Target::Dialog("trigger_editor"),
            Target::RibbonButton("button_fmt.action"),
            Target::Panel(dock::Panel::Layers),
            Target::CanvasObject(ObjectMatcher::FirstButton),
        ],
        expected_dialog: Some("trigger_editor"),
        done: |editor, _| has_button_show_layer_trigger(editor),
    },
    Step {
        id: "preview-button",
        text: || {
            translate_with(
                "Click {preview} at the top of the window, then click your button to open the layer.",
                &[("preview", tl!("Preview"))],
            )
        },
        target: |editor| {
            if editor.preview.is_some() {
                Target::Dialog("preview")
            } else {
                Target::TopBarButton("strip.preview")
            }
        },
        spec_targets: &[
            Target::Dialog("preview"),
            Target::TopBarButton("strip.preview"),
        ],
        expected_dialog: Some("preview"),
        done: |editor, active| {
            current_slide(editor).is_some_and(|s| {
                active.previewed_layer_slides.contains(&s.id)
                    || editor.preview.as_ref().is_some_and(|p| {
                        p.is_valid()
                            && p.current_slide_id() == Some(s.id.as_str())
                            && p.state.as_ref().is_some_and(|st| {
                                st.visible_layers.iter().any(|lid| s.layer(lid).is_some())
                            })
                    })
            })
        },
    },
];

/// Third guided lesson: connect a button to a slide layer with a trigger.
pub const BUTTON_OPENS_LAYER: Lesson = Lesson {
    id: "button-opens-layer",
    title: "A button that opens a layer",
    summary: "Add a button, make a layer with a message, connect them with a trigger, and preview it.",
    minutes: 3,
    steps: BUTTON_OPENS_LAYER_STEPS,
};

const PUBLISH_COURSE_STEPS: &[Step] = &[
    Step {
        id: "open-check-course",
        text: || {
            translate_with(
                "Click the check button at the bottom of the window to open {dialog}.",
                &[("dialog", tl!("Check course"))],
            )
        },
        target: |_| Target::StatusButton("status.check_course"),
        spec_targets: &[Target::StatusButton("status.check_course")],
        expected_dialog: Some("Check course"),
        done: |editor, active| editor.ui.show_validation_window || active.visited_validation,
    },
    Step {
        id: "fix-issue",
        text: || {
            translate_with(
                "Under {section}, click {fix} to fix the warning.",
                &[
                    ("section", tl!("Problems")),
                    ("fix", tl!("Allow clicks on base slide")),
                ],
            )
        },
        target: |editor| {
            if editor.ui.show_validation_window {
                Target::Dialog("Check course")
            } else {
                Target::StatusButton("status.check_course")
            }
        },
        spec_targets: &[
            Target::Dialog("Check course"),
            Target::StatusButton("status.check_course"),
        ],
        expected_dialog: Some("Check course"),
        done: |editor, _| !course_has_modal_layer_warning(editor),
    },
    Step {
        id: "close-check-course",
        text: || {
            translate_with(
                "Click {close} in {dialog} to go back to your slide.",
                &[("close", tl!("Close")), ("dialog", tl!("Check course"))],
            )
        },
        target: |_| Target::Dialog("Check course"),
        spec_targets: &[Target::Dialog("Check course")],
        expected_dialog: Some("Check course"),
        done: |editor, _| !editor.ui.show_validation_window,
    },
    Step {
        id: "open-publish",
        text: || {
            translate_with(
                "Click {publish} at the top of the window to open {dialog}.",
                &[
                    ("publish", tl!("Publish")),
                    ("dialog", tl!("Publish course")),
                ],
            )
        },
        target: |_| Target::TopBarButton("strip.publish"),
        spec_targets: &[Target::TopBarButton("strip.publish")],
        expected_dialog: Some("Publish course"),
        done: |editor, active| editor.ui.publish.open || active.chose_publish_destination,
    },
    Step {
        id: "choose-destination",
        text: || {
            translate_with(
                "Choose {web} or {lms} (SCORM) in the side list. When you click {publish}, CourseCraft asks where to save the zip file or downloads it in your browser.",
                &[
                    ("web", tl!("Web")),
                    ("lms", tl!("LMS")),
                    ("publish", tl!("Publish")),
                ],
            )
        },
        target: |editor| {
            if editor.ui.publish.open {
                Target::Dialog("Publish course")
            } else {
                Target::TopBarButton("strip.publish")
            }
        },
        spec_targets: &[
            Target::Dialog("Publish course"),
            Target::TopBarButton("strip.publish"),
        ],
        expected_dialog: Some("Publish course"),
        done: |editor, active| {
            active.chose_publish_destination
                || (editor.ui.publish.open
                    && matches!(
                        editor.ui.publish.destination,
                        PublishDestination::Web | PublishDestination::Lms
                    ))
        },
    },
];

/// Fourth guided lesson: check the course for warnings and pick a publish format.
pub const PUBLISH_COURSE: Lesson = Lesson {
    id: "publish-course",
    title: "Publish your course",
    summary: "Open Check course, fix a warning, open Publish, and choose Web or LMS (SCORM).",
    minutes: 3,
    steps: PUBLISH_COURSE_STEPS,
};

fn has_shape_or_image(editor: &Editor) -> bool {
    current_slide(editor).is_some_and(|s| {
        s.objects
            .iter()
            .any(|o| matches!(o.kind, ObjectKind::Shape { .. } | ObjectKind::Image { .. }))
    })
}

fn has_moved_shape_or_image(editor: &Editor, active: &ActiveLesson) -> bool {
    current_slide(editor).is_some_and(|s| {
        s.objects.iter().any(|o| {
            matches!(o.kind, ObjectKind::Shape { .. } | ObjectKind::Image { .. })
                && active.has_object_moved(&o.id, o.frame.x, o.frame.y)
        })
    })
}

pub(super) fn slide_has_animated_visual(slide: &Slide) -> bool {
    slide.objects.iter().any(|o| {
        if !matches!(o.kind, ObjectKind::Shape { .. } | ObjectKind::Image { .. }) {
            return false;
        }
        o.entrance.is_some()
            || o.group.as_deref().is_some_and(|gid| {
                slide
                    .groups
                    .iter()
                    .any(|g| g.id == gid && g.entrance.is_some())
            })
    })
}

fn visual_is_selected(editor: &Editor) -> bool {
    let Some(slide) = current_slide(editor) else {
        return false;
    };
    let is_visual = |id: &str| {
        slide.object(id).is_some_and(|(o, _)| {
            matches!(o.kind, ObjectKind::Shape { .. } | ObjectKind::Image { .. })
        }) || slide.objects.iter().any(|o| {
            o.group.as_deref() == Some(id)
                && matches!(o.kind, ObjectKind::Shape { .. } | ObjectKind::Image { .. })
        })
    };
    editor.selection.object.as_deref().is_some_and(is_visual)
        || editor.selection.also.iter().any(|id| is_visual(id))
}

fn first_mc_slide(editor: &Editor) -> Option<&Slide> {
    editor.session.course.slides().find(|s| {
        s.question
            .as_ref()
            .is_some_and(|q| q.kind == QuestionKind::MultipleChoice)
    })
}

fn first_mc_slide_index(editor: &Editor) -> Option<usize> {
    editor.session.course.slides().position(|s| {
        s.question
            .as_ref()
            .is_some_and(|q| q.kind == QuestionKind::MultipleChoice)
    })
}

fn current_slide_is_mc(editor: &Editor) -> bool {
    current_slide(editor).is_some_and(|s| {
        s.question
            .as_ref()
            .is_some_and(|q| q.kind == QuestionKind::MultipleChoice)
    })
}

fn has_viewed_feedback_layer(editor: &Editor, active: &ActiveLesson) -> bool {
    editor.session.course.slides().any(|s| {
        let Some(q) = s
            .question
            .as_ref()
            .filter(|q| q.kind == QuestionKind::MultipleChoice)
        else {
            return false;
        };
        [q.correct_layer.as_deref(), q.incorrect_layer.as_deref()]
            .into_iter()
            .flatten()
            .any(|lid| {
                s.layer(lid).is_some()
                    && (active.has_viewed_layer(&s.id, lid)
                        || (editor.selection.slide == s.id
                            && editor.selection.layer.as_deref() == Some(lid)))
            })
    })
}

fn has_text_on_layer(editor: &Editor) -> bool {
    let Some(slide) = current_slide(editor) else {
        return false;
    };
    let committed = slide.layers.iter().any(|layer| {
        layer.objects.iter().any(|obj| {
            obj.kind
                .paragraph_animation_text()
                .is_some_and(|text| !text.trim().is_empty())
        })
    });
    if committed {
        return true;
    }
    editor.ui.inline_edit.as_ref().is_some_and(|edit| {
        edit.slide == slide.id
            && !edit.is_button
            && edit.cell.is_none()
            && !edit.buffer.trim().is_empty()
            && slide.layers.iter().any(|layer| {
                layer.objects.iter().any(|obj| {
                    obj.id == edit.object
                        && matches!(obj.kind, ObjectKind::Text { .. } | ObjectKind::Shape { .. })
                })
            })
    })
}

fn button_is_selected(editor: &Editor) -> bool {
    if editor.selection.layer.is_some() {
        return false;
    }
    let Some(slide) = current_slide(editor) else {
        return false;
    };
    let is_button = |id: &str| {
        slide
            .objects
            .iter()
            .any(|o| o.id == id && matches!(o.kind, ObjectKind::Button { .. }))
    };
    editor.selection.object.as_deref().is_some_and(is_button)
        || editor.selection.also.iter().any(|id| is_button(id))
}

fn has_button_show_layer_trigger(editor: &Editor) -> bool {
    let Some(slide) = current_slide(editor) else {
        return false;
    };
    slide.triggers.iter().any(|t| {
        !t.disabled
            && matches!(
                &t.when,
                Event::Click { object }
                    if slide.objects.iter().any(|o| {
                        o.id == *object && matches!(o.kind, ObjectKind::Button { .. })
                    })
            )
            && matches!(
                &t.action,
                Action::ShowLayer { layer, .. } if slide.layer(layer).is_some()
            )
    })
}

fn course_has_modal_layer_warning(editor: &Editor) -> bool {
    editor.ui.validation_issues.iter().any(|issue| {
        matches!(
            coursecraft_course::logic_guard::suggest_logic_fix(
                &editor.session.course,
                &issue.path,
                &issue.message,
            ),
            Some(coursecraft_course::logic_guard::LogicFix::AllowBaseClicks { .. })
        )
    })
}
