//! Built-in guided tutorial lessons.
//!
//! Texts reference exact interface names through the same `tl!` keys as the
//! ribbon and panels, so they match in every language.

use coursecraft_course::ObjectKind;

use super::{ActiveLesson, Lesson, ObjectMatcher, Step, Target, current_slide};
use crate::{Editor, i18n::translate_with};

/// All built-in guided tutorials in display order.
pub const LESSONS: &[Lesson] = &[FIRST_SLIDE];

/// Look up a built-in lesson by its stable id.
#[must_use]
pub fn find_lesson(id: &str) -> Option<&'static Lesson> {
    LESSONS.iter().find(|l| l.id == id)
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
        expected_dialog: None,
        done: |editor, _| has_shape_or_image(editor),
    },
    Step {
        id: "move-visual",
        text: || tl!("Drag the shape or picture to a new spot on the slide.").to_owned(),
        target: |_| Target::CanvasObject(ObjectMatcher::FirstShapeOrImage),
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
        expected_dialog: None,
        done: |editor, _| {
            current_slide(editor).is_some_and(|s| {
                s.objects.iter().any(|o| {
                    matches!(o.kind, ObjectKind::Shape { .. } | ObjectKind::Image { .. })
                        && o.entrance.is_some()
                })
            })
        },
    },
    Step {
        id: "preview-slide",
        text: || {
            translate_with(
                "Click {preview} at the top of the window to see how your slide looks and moves.",
                &[("preview", tl!("Preview"))],
            )
        },
        target: |_| Target::TopBarButton("strip.preview"),
        expected_dialog: Some("preview"),
        done: |editor, _| editor.preview.is_some(),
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

fn visual_is_selected(editor: &Editor) -> bool {
    let Some(slide) = current_slide(editor) else {
        return false;
    };
    let is_visual = |id: &str| {
        slide.object(id).is_some_and(|(o, _)| {
            matches!(o.kind, ObjectKind::Shape { .. } | ObjectKind::Image { .. })
        })
    };
    editor.selection.object.as_deref().is_some_and(is_visual)
        || editor.selection.also.iter().any(|id| is_visual(id))
}
