//! GitHub #32 (shape text off-centre while editing) and #33 (editing a state's text).

use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind, StateDef};
use coursecraft_render::offscreen::render_ui;
use egui::pos2;

const SIZE: (f32, f32) = (1280.0, 800.0);

/// A 200 × 200 ellipse in the middle of the slide with a bold Inter "X", centred both ways,
/// and a "selected" state with no text of its own.
fn ellipse_course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1, "id": "gh", "title": "GitHub 32 and 33",
            "scenes": [{ "id": "sc", "title": "Scene", "slides": [{ "id": "s1", "title": "Slide",
                "objects": [{ "id": "o", "frame": { "x": 540.0, "y": 260.0, "w": 200.0, "h": 200.0 },
                    "kind": { "type": "shape", "shape": "ellipse", "fill": "#FFFFFF",
                        "text": { "text": "X",
                            "style": { "font": "Inter", "size": 31.0, "bold": true,
                                "color": "#000000", "align": "center", "valign": "middle" },
                            "runs": [{ "text": "X", "font": "Lato", "size": 40.0 }] } },
                    "states": [{ "name": "selected" }] }] }] }]
        })
        .to_string(),
    )
    .expect("valid course")
}

/// The shape's centre on screen and the slide-to-screen scale.
fn shape_centre(h: &TestHarness) -> (egui::Pos2, f32) {
    let slide = h.editor.ui.last_slide_rect.expect("slide rect");
    let s = slide.width() / 1280.0;
    (pos2(slide.min.x + 640.0 * s, slide.min.y + 360.0 * s), s)
}

/// Vertical distance in screen points from the shape's centre to the middle of the dark
/// glyph ink near it. The caret is a lone one-pixel column, so a column whose neighbours have
/// no ink is left out.
fn ink_offset_y(h: &mut TestHarness) -> f32 {
    let (centre, s) = shape_centre(h);
    let half = 70.0 * s;
    let editor = &mut h.editor;
    let img = render_ui(
        SIZE.0 as u32,
        SIZE.1 as u32,
        1.0,
        |ctx| coursecraft_render::apply_style(ctx, coursecraft_render::ThemeMode::Light),
        |ctx| {
            ctx.root_ui(|ui| {
                let _ = editor.show(ui);
            });
        },
    )
    .expect("render");
    let dark = |x: u32, y: u32| {
        let i = ((y as usize) * (img.width as usize) + x as usize) * 4;
        img.pixels
            .get(i..i + 3)
            .is_some_and(|p| p.iter().all(|&c| c < 100))
    };
    let (x_range, y_range) = (
        (centre.x - half) as u32..(centre.x + half) as u32,
        (centre.y - half) as u32..(centre.y + half) as u32,
    );
    let (mut top, mut bottom) = (f32::MAX, f32::MIN);
    let column_has_ink = |x: u32| y_range.clone().any(|y| dark(x, y));
    for x in x_range {
        let rows: Vec<u32> = y_range.clone().filter(|&y| dark(x, y)).collect();
        let lone_column = !column_has_ink(x.saturating_sub(1)) && !column_has_ink(x + 1);
        if rows.is_empty() || lone_column {
            continue;
        }
        top = top.min(rows[0] as f32);
        bottom = bottom.max(*rows.last().unwrap_or(&rows[0]) as f32 + 1.0);
    }
    assert!(top < bottom, "no glyph ink found near the shape centre");
    (top + bottom) * 0.5 - centre.y
}

fn base_text(h: &TestHarness) -> String {
    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("o")
        .unwrap();
    match &obj.kind {
        ObjectKind::Shape { text: Some(t), .. } => {
            if t.runs.is_empty() {
                t.text.clone()
            } else {
                t.runs.iter().map(|r| r.text.as_str()).collect()
            }
        }
        _ => panic!("expected a shape with text"),
    }
}

fn state(h: &TestHarness) -> StateDef {
    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("o")
        .unwrap();
    obj.states
        .iter()
        .find(|s| s.name == "selected")
        .cloned()
        .expect("selected state")
}

#[test]
fn gh32_middle_aligned_shape_text_stays_centred_while_editing() {
    let mut h = TestHarness::new_with_size(ellipse_course(), SIZE);
    h.idle_frame();
    let on_canvas = ink_offset_y(&mut h);
    assert!(
        on_canvas.abs() <= 2.0,
        "canvas text off centre by {on_canvas}"
    );

    let (centre, _) = shape_centre(&h);
    h.click_at(centre);
    h.double_click_at(centre);
    h.idle_frame();
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "double-click opens the text editor"
    );
    let editing = ink_offset_y(&mut h);
    assert!(
        editing.abs() <= 2.0,
        "text being edited is {editing} pt off the shape's centre (it was drawn at the top)"
    );
}

#[test]
fn gh33_double_click_while_a_state_is_showing_edits_that_state_only() {
    let mut h = TestHarness::new_with_size(ellipse_course(), SIZE);
    h.idle_frame();
    let (centre, _) = shape_centre(&h);
    h.click_at(centre);
    h.idle_frame();
    // Pick the state in the States panel without pressing Edit state.
    h.editor.ui.preview_state = Some("selected".to_owned());
    h.idle_frame();

    h.double_click_at(centre);
    h.idle_frame();
    let edit = h.editor.ui.inline_edit.as_mut().expect("inline edit open");
    assert_eq!(edit.state_name.as_deref(), Some("selected"));
    edit.buffer = "Picked".to_owned();
    crate::canvas::commit_inline_edit(&mut h.editor);
    h.idle_frame();

    assert_eq!(
        crate::states::state_plain_text(&state(&h)).as_deref(),
        Some("Picked")
    );
    assert_eq!(base_text(&h), "X", "the Normal text must not change");
}

#[test]
fn gh33_double_click_on_normal_still_edits_the_object() {
    let mut h = TestHarness::new_with_size(ellipse_course(), SIZE);
    h.idle_frame();
    let (centre, _) = shape_centre(&h);
    h.click_at(centre);
    h.double_click_at(centre);
    h.idle_frame();
    let edit = h.editor.ui.inline_edit.as_mut().expect("inline edit open");
    assert_eq!(edit.state_name, None);
    assert!(h.editor.ui.editing_state.is_none());
    edit.buffer = "Y".to_owned();
    crate::canvas::commit_inline_edit(&mut h.editor);
    h.idle_frame();
    assert_eq!(base_text(&h), "Y");
    assert_eq!(crate::states::state_plain_text(&state(&h)), None);
}

#[test]
fn gh33_state_text_field_keeps_the_text_formatting() {
    let course = ellipse_course();
    let (obj, _) = course.slide("s1").unwrap().object("o").unwrap();
    let st = obj.states[0].clone();

    // A state without runs borrows the object's first run, so the font and size stay.
    let runs = crate::states::restyled_state_runs(&st, &obj.kind, "Hello").expect("runs");
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].text, "Hello");
    assert_eq!(runs[0].font.as_deref(), Some("Lato"));
    assert_eq!(runs[0].size, Some(40.0));

    // A state with its own runs keeps its own formatting.
    let mut own = st.clone();
    own.runs = Some(vec![
        serde_json::from_value(serde_json::json!({ "text": "Old", "bold": true })).expect("run"),
    ]);
    let runs = crate::states::restyled_state_runs(&own, &obj.kind, "New").expect("runs");
    assert_eq!(runs[0].text, "New");
    assert_eq!(runs[0].bold, Some(true));
    assert_eq!(runs[0].font, None);

    // Plain text with no runs anywhere keeps using the box style.
    let button: ObjectKind =
        serde_json::from_value(serde_json::json!({ "type": "button", "label": "Go" }))
            .expect("button");
    assert!(crate::states::restyled_state_runs(&st, &button, "Hi").is_none());
}
