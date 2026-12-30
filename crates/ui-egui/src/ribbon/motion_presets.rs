//! Animations › Add Motion Path ▾: the ready-made path shapes and Draw Path.

use crate::{DrawTool, Editor, PropertiesTab};
use coursecraft_course::MotionPreset;
use egui::Ui;
use serde_json::{Value as Json, json};

/// Add a motion path to the selected object with `extra` parameters of
/// `object.add_motion_path`. The path plays by itself when the object appears, and
/// Properties › Animations opens on it.
pub fn add(editor: &mut Editor, extra: Json) {
    let Some(object) = editor.selection.object.clone() else {
        return;
    };
    let slide = editor.selection.slide.clone();
    let start_ms = editor
        .session
        .course
        .slide(&slide)
        .and_then(|s| s.object(&object))
        .map_or(0, |(o, _)| o.timing.start_ms);
    let mut params = json!({ "slide": slide, "object": object, "start_ms": start_ms });
    if let (Some(all), Json::Object(extra)) = (params.as_object_mut(), extra) {
        all.extend(extra);
    }
    editor.run("object.add_motion_path", params);
    crate::dock::request_properties_tab(editor, PropertiesTab::Animations);
}

/// Whether Draw Path can be used now, with the reason when it cannot: the drawn line becomes a
/// path of one object.
pub fn draw_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.selection.object.is_none() || editor.selection.is_multi() {
        Err(super::contextual::ONE)
    } else {
        Ok(())
    }
}

/// The ▾ menu: one row per shape, then Draw Path.
pub fn menu(editor: &mut Editor, ui: &mut Ui) {
    for preset in MotionPreset::ALL {
        if ui.button(tl!(preset.label())).clicked() {
            add(editor, json!({ "preset": preset }));
            ui.close();
        }
    }
    ui.separator();
    let can_draw = draw_available(editor);
    if ui
        .add_enabled(can_draw.is_ok(), egui::Button::new(tl!("Draw Path")))
        .on_hover_text(tl!(
            "Drag on the slide to draw the way the object goes. The line is smoothed into a few curves."
        ))
        .on_disabled_hover_text(can_draw.err().map_or("", |reason| tl!(reason)))
        .clicked()
    {
        crate::toolbar::insert_draw(editor, DrawTool::MotionPath);
        ui.close();
    }
}
