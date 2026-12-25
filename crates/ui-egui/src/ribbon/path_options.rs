//! Animations › Path Options ▾: the checked rows of the selected object's motion path.
//!
//! With several paths on the object the rows act on the first one (the Animate panel's cards
//! list them in the same order). Each row runs `object.update_motion_path`.

use crate::Editor;
use coursecraft_course::MotionPath;
use egui::Ui;
use serde_json::{Value as Json, json};

/// A path option the menu toggles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathOption {
    Relative,
    Orient,
    Reverse,
    PlayBack,
}

impl PathOption {
    pub const ALL: [PathOption; 4] = [Self::Relative, Self::Orient, Self::Reverse, Self::PlayBack];

    /// English label, looked up through `tl!` when drawn.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Relative => "Relative",
            Self::Orient => "Orient to Path",
            Self::Reverse => "Reverse",
            Self::PlayBack => "Play Back to Start",
        }
    }

    /// The `object.update_motion_path` key.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Relative => "relative",
            Self::Orient => "orient",
            Self::Reverse => "reverse",
            Self::PlayBack => "auto_reverse",
        }
    }

    /// Whether `path` has the option on.
    #[must_use]
    pub fn is_on(self, path: &MotionPath) -> bool {
        match self {
            Self::Relative => path.relative,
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

/// The ▾ menu: one checked row per option.
pub fn menu(editor: &mut Editor, ui: &mut Ui) {
    let Some((_, _, path)) = target(editor) else {
        return;
    };
    for option in PathOption::ALL {
        let mut on = option.is_on(&path);
        if crate::widgets::checkbox(ui, &mut on, tl!(option.label())).clicked() {
            toggle(editor, option);
            ui.close();
        }
    }
}
