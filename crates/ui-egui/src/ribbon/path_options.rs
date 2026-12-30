//! Animations › Path Options ▾: what starts the selected object's motion path, where its points
//! are, and its checked rows.
//!
//! With several paths on the object the rows act on the first one (the Animate panel's cards
//! list them in the same order). Each row runs `object.update_motion_path`.

use crate::Editor;
use coursecraft_course::{MotionPath, MotionPathClock};
use egui::Ui;
use serde_json::{Value as Json, json};

/// What starts a motion path: **Starts** in the menu and on the path's card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathStart {
    /// By itself, at a time counted from when the object appears.
    ObjectTimeline,
    /// By itself, at a time counted from the start of the slide (or layer).
    SlideTimeline,
    /// Only a trigger starts it.
    Trigger,
}

impl PathStart {
    pub const ALL: [PathStart; 3] = [Self::ObjectTimeline, Self::SlideTimeline, Self::Trigger];

    #[must_use]
    pub fn of(path: &MotionPath) -> Self {
        match (path.start_ms, path.clock) {
            (None, _) => Self::Trigger,
            (Some(_), MotionPathClock::Object) => Self::ObjectTimeline,
            (Some(_), MotionPathClock::Slide) => Self::SlideTimeline,
        }
    }

    /// English label, looked up through `tl!` when drawn.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::ObjectTimeline => "Object timeline",
            Self::SlideTimeline => "Slide timeline",
            Self::Trigger => "Only from a trigger",
        }
    }

    /// English explanation, looked up through `tl!` when drawn.
    #[must_use]
    pub fn help(self) -> &'static str {
        match self {
            Self::ObjectTimeline => {
                "The path starts by itself. Its start is counted from when the object appears, and moves with the object on the Timeline."
            }
            Self::SlideTimeline => {
                "The path starts by itself. Its start is counted from the start of the slide or layer, and stays there when you move the object on the Timeline."
            }
            Self::Trigger => "The path waits for a trigger with the Move on path action.",
        }
    }

    /// The `object.update_motion_path` values that switch `path` to this choice. Changing the
    /// clock keeps the time the path starts at; a path that waited for a trigger starts when the
    /// object appears, at `appears_ms`.
    #[must_use]
    pub fn change(self, path: &MotionPath, appears_ms: u32) -> Json {
        let start_ms = path.start_ms.unwrap_or(appears_ms);
        match self {
            Self::ObjectTimeline => json!({ "start_ms": start_ms, "clock": "object" }),
            Self::SlideTimeline => json!({ "start_ms": start_ms, "clock": "slide" }),
            Self::Trigger => json!({ "start_ms": null, "clock": "object" }),
        }
    }
}

/// The two choices of **Path position**, by the path's `relative`, with their explanations.
pub const POSITIONS: [(bool, &str, &str); 2] = [
    (
        true,
        "Relative to the object",
        "The path starts where the object is, and moves with it.",
    ),
    (
        false,
        "Fixed on the slide",
        "The path has its own place on the slide, wherever the object is.",
    ),
];

/// A path option the menu toggles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathOption {
    Orient,
    Reverse,
    PlayBack,
}

impl PathOption {
    pub const ALL: [PathOption; 3] = [Self::Orient, Self::Reverse, Self::PlayBack];

    /// English label, looked up through `tl!` when drawn.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Orient => "Orient to Path",
            Self::Reverse => "Reverse",
            Self::PlayBack => "Play Back to Start",
        }
    }

    /// The `object.update_motion_path` key.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Orient => "orient",
            Self::Reverse => "reverse",
            Self::PlayBack => "auto_reverse",
        }
    }

    /// Whether `path` has the option on.
    #[must_use]
    pub fn is_on(self, path: &MotionPath) -> bool {
        match self {
            Self::Orient => path.orient,
            Self::Reverse => path.reverse,
            Self::PlayBack => path.auto_reverse,
        }
    }
}

/// The selected object's motion path the options act on: `(slide, object, path)`.
fn target(editor: &Editor) -> Option<(String, String, MotionPath)> {
    let id = editor.selection.object.as_deref()?;
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let (object, _) = slide.object(id)?;
    let path = object.motion_paths.first()?.clone();
    Some((slide.id.clone(), object.id.clone(), path))
}

/// Whether Path Options can be used now.
pub fn available(editor: &Editor) -> Result<(), &'static str> {
    if editor.ui.master_view {
        return Err(super::MASTER);
    }
    if editor.is_editing_custom_state() {
        return Err(super::STATE);
    }
    if target(editor).is_some() {
        Ok(())
    } else {
        Err("Select an object with a motion path")
    }
}

/// The command a row sends: the option set to `on` on the first path.
#[must_use]
pub fn command(editor: &Editor, option: PathOption, on: bool) -> Option<(&'static str, Json)> {
    let (slide, object, path) = target(editor)?;
    Some((
        "object.update_motion_path",
        json!({ "slide": slide, "object": object, "path": path.id, option.key(): on }),
    ))
}

/// Toggle `option` on the first path.
pub fn toggle(editor: &mut Editor, option: PathOption) {
    let Some((_, _, path)) = target(editor) else {
        return;
    };
    if let Some((id, params)) = command(editor, option, !option.is_on(&path)) {
        editor.run(id, params);
    }
}

/// Run `object.update_motion_path` on the first path with the values in `change`.
pub fn update(editor: &mut Editor, mut change: Json) {
    let Some((slide, object, path)) = target(editor) else {
        return;
    };
    change["slide"] = json!(slide);
    change["object"] = json!(object);
    change["path"] = json!(path.id);
    editor.run("object.update_motion_path", change);
}

/// Switch what starts the first path.
pub fn set_start(editor: &mut Editor, start: PathStart) {
    let Some((slide, object, path)) = target(editor) else {
        return;
    };
    if PathStart::of(&path) == start {
        return;
    }
    let appears_ms = editor
        .session
        .course
        .slide(&slide)
        .and_then(|s| s.object(&object))
        .map_or(0, |(o, _)| o.timing.start_ms);
    update(editor, start.change(&path, appears_ms));
}

/// The ▾ menu: **Starts**, **Path position**, then one checked row per option.
pub fn menu(editor: &mut Editor, ui: &mut Ui) {
    let Some((_, _, path)) = target(editor) else {
        return;
    };
    ui.label(crate::widgets::hint_text(ui, tl!("Starts")));
    for start in PathStart::ALL {
        if crate::widgets::radio(ui, PathStart::of(&path) == start, tl!(start.label()))
            .on_hover_text(tl!(start.help()))
            .clicked()
        {
            set_start(editor, start);
            ui.close();
        }
    }
    ui.separator();
    ui.label(crate::widgets::hint_text(ui, tl!("Path position")));
    for (relative, label, help) in POSITIONS {
        if crate::widgets::radio(ui, path.relative == relative, tl!(label))
            .on_hover_text(tl!(help))
            .clicked()
        {
            if path.relative != relative {
                update(editor, json!({ "relative": relative }));
            }
            ui.close();
        }
    }
    ui.separator();
    for option in PathOption::ALL {
        let mut on = option.is_on(&path);
        if crate::widgets::checkbox(ui, &mut on, tl!(option.label())).clicked() {
            toggle(editor, option);
            ui.close();
        }
    }
}
