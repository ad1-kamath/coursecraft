//! The Accessibility settings panel (`docs/ui/panels.md`): Alt text & name,
//! Focus & tab order, and Contrast check sections.

use coursecraft_course::{ContrastStatus, ObjectKind, Rgba, check_selection_contrast};
use coursecraft_render::focus_order_candidates;
use egui::{Color32, CornerRadius, RichText, Stroke, TextEdit, Ui};
use serde_json::{Value as Json, json};

use crate::Editor;
use crate::panels::{Section, section_header};
use crate::properties::{
    finish, inspector_row, inspector_separator, is_committed, patch_object_kind, prepare,
    show_accessibility_controls,
};

/// Draw the Accessibility settings panel's body.
pub fn show(editor: &mut Editor, ui: &mut Ui) {
    prepare(editor, ui);
    let mut actions_to_run: Vec<(&'static str, Json)> = Vec::new();
    let avail_w = ui.available_width();

    egui::ScrollArea::vertical()
        .id_salt("a11y_panel_scroll")
        .max_width(avail_w)
        .max_height(ui.available_height())
        .animated(false)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::same(coursecraft_render::PANEL_MARGIN as i8))
                .show(ui, |ui| {
                    show_section_header(editor, ui, Section::A11yObject);
                    show_object_section(editor, ui, &mut actions_to_run);

                    inspector_separator(ui);
                    show_section_header(editor, ui, Section::A11yFocusOrder);
                    show_focus_order_section(editor, ui);

                    inspector_separator(ui);
                    show_section_header(editor, ui, Section::A11yContrast);
                    show_contrast_section(editor, ui);
                });
        });

    finish(editor, actions_to_run);
}

fn show_section_header(editor: &mut Editor, ui: &mut Ui, section: Section) {
    let mut state = std::mem::take(&mut editor.ui.panels);
    section_header(&mut state, ui, section);
    editor.ui.panels = state;
}

fn show_object_section(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let single_obj = (!editor.selection.is_multi())
        .then(|| {
            let slide = editor.session.course.slide(&editor.selection.slide)?;
            let obj_id = editor.selection.object.as_ref()?;
            let (obj, _) = slide.object(obj_id)?;
            Some((slide.id.clone(), obj.id.clone(), obj.kind.clone()))
        })
        .flatten();

    let Some((slide_id, obj_id, kind)) = single_obj else {
        let p = coursecraft_render::palette(ui.ctx());
        ui.label(
            RichText::new(tl!(
                "Select an object to edit its accessible name and alt text."
            ))
            .color(p.text_secondary)
            .size(coursecraft_render::SIZE_SMALL),
        );
        ui.add_space(4.0);
        if ui.button(tl!("Bulk alt text…")).clicked() {
            editor.open_alt_text_dialog();
        }
        return;
    };

    match &kind {
        ObjectKind::Image { alt, .. } => {
            let mut suggest_clicked = false;
            let props = &mut editor.ui.properties;
            inspector_row(ui, "Alt text", |ui| {
                let rem_w = (ui.available_width() - 76.0).max(30.0);
                let r = ui.add_sized(
                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                    TextEdit::singleline(&mut props.image_alt).id_salt("a11y_image_alt"),
                );
                if ui.button(tl!("Suggest")).clicked() {
                    suggest_clicked = true;
                }
                if is_committed(&r, ui) && props.image_alt != *alt {
                    let patched = patch_object_kind(&kind, |map| {
                        map.insert("alt".into(), json!(props.image_alt.trim()));
                    });
                    actions_to_run.push((
                        "object.update",
                        json!({
                            "slide": slide_id,
                            "object": obj_id,
                            "kind": patched,
                        }),
                    ));
                }
            });
            if suggest_clicked {
                props.alt_suggest_request = Some((slide_id.clone(), obj_id.clone()));
            }
            inspector_row(ui, "", |ui| {
                if ui.button(tl!("Bulk alt text…")).clicked() {
                    editor.open_alt_text_dialog();
                }
            });
        }
        ObjectKind::Hotspot { label, .. } => {
            let props = &mut editor.ui.properties;
            inspector_row(ui, "Accessible name", |ui| {
                let rem_w = ui.available_width().max(30.0);
                let r = ui.add_sized(
                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                    TextEdit::singleline(&mut props.hotspot_label).id_salt("a11y_hotspot_label"),
                );
                if is_committed(&r, ui) && props.hotspot_label != label.as_str() {
                    actions_to_run.push((
                        "object.set_hotspot",
                        json!({
                            "slide": slide_id,
                            "object": obj_id,
                            "label": props.hotspot_label,
                        }),
                    ));
                }
            });
        }
        _ => {}
    }

    show_accessibility_controls(editor, ui, actions_to_run);
}

fn show_focus_order_section(editor: &mut Editor, ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    if editor.ui.master_view {
        ui.label(
            RichText::new(tl!("Slide masters have no tab order."))
                .color(p.text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        );
        return;
    }
    let Some(slide) = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .cloned()
    else {
        ui.label(
            RichText::new(tl!("Select a slide to edit tab order."))
                .color(p.text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        );
        return;
    };

    if editor.ui.a11y_focus_order.slide != slide.id
        || editor.ui.a11y_focus_order.revision != editor.session.revision
    {
        let prev_selected = if editor.ui.a11y_focus_order.slide == slide.id {
            editor.ui.a11y_focus_order.selected
        } else {
            None
        };
        let items = crate::focus_order::grouped_items(&slide, focus_order_candidates(&slide));
        let selected = prev_selected.filter(|&i| i < items.len());
        let mut next = crate::focus_order::FocusOrderState::default();
        next.slide = slide.id.clone();
        next.revision = editor.session.revision;
        next.items = items;
        next.selected = selected;
        editor.ui.a11y_focus_order = next;
    }

    if editor.ui.a11y_focus_order.items.is_empty() {
        ui.label(
            RichText::new(tl!("Nothing on this slide can take keyboard focus."))
                .color(p.text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        );
        return;
    }

    crate::focus_order::draw_rows(ui, &mut editor.ui.a11y_focus_order, &slide);
    ui.add_space(6.0);

    ui.horizontal_wrapped(|ui| {
        let state = &mut editor.ui.a11y_focus_order;
        let selected = state.selected;
        if ui
            .add_enabled(
                selected.is_some_and(|i| state.can_move_up(i)),
                egui::Button::new(tl!("Move Up")),
            )
            .on_disabled_hover_text(tl!("Select a row below the first row of its layer"))
            .clicked()
            && let Some(i) = selected
        {
            state.move_up(i);
        }
        if ui
            .add_enabled(
                selected.is_some_and(|i| state.can_move_down(i)),
                egui::Button::new(tl!("Move Down")),
            )
            .on_disabled_hover_text(tl!("Select a row above the last row of its layer"))
            .clicked()
            && let Some(i) = selected
        {
            state.move_down(i);
        }
        if ui.button(tl!("Reset to default order")).clicked() {
            state.reset_to_default(&slide);
        }
    });

    if editor.ui.a11y_focus_order.dirty {
        let steps = editor.ui.a11y_focus_order.steps();
        editor.ui.a11y_focus_order.dirty = false;
        editor.ui.a11y_focus_order.cleared = false;
        if !steps.is_empty() && editor.run_batch(&steps).is_some() {
            editor.ui.a11y_focus_order.revision = editor.session.revision;
        }
    }
}

fn show_contrast_section(editor: &Editor, ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    let selection = (!editor.selection.is_multi())
        .then(|| {
            let slide = editor.session.course.slide(&editor.selection.slide)?;
            let obj_id = editor.selection.object.as_ref()?;
            Some((slide, obj_id))
        })
        .flatten();

    let Some((slide, obj_id)) = selection else {
        ui.label(
            RichText::new(tl!("Select an object to check its text contrast."))
                .color(p.text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        );
        return;
    };

    let check = check_selection_contrast(&editor.session.course, slide, obj_id);

    let (badge_text, badge_color) = match &check.status {
        ContrastStatus::Pass => (tl!("Pass"), p.success),
        ContrastStatus::Fail => (tl!("Fail"), p.danger),
        ContrastStatus::Unknown { .. } => (tl!("Unknown"), p.text_secondary),
    };
    inspector_row(ui, "Status", |ui| {
        ui.label(RichText::new(badge_text).strong().color(badge_color));
    });

    if let (Some(fg), Some(bg)) = (check.foreground, check.background) {
        inspector_row(ui, "Colours", |ui| {
            draw_swatch(ui, fg, p.border_strong);
            ui.label(
                RichText::new(format!("#{:02X}{:02X}{:02X}", fg.r, fg.g, fg.b))
                    .size(coursecraft_render::SIZE_SMALL),
            );
            ui.label(RichText::new(tl!("on")).color(p.text_secondary));
            draw_swatch(ui, bg, p.border_strong);
            ui.label(
                RichText::new(format!("#{:02X}{:02X}{:02X}", bg.r, bg.g, bg.b))
                    .size(coursecraft_render::SIZE_SMALL),
            );
        });
    }

    if let Some(ratio) = check.ratio {
        inspector_row(ui, "Ratio", |ui| {
            ui.label(format!("{ratio:.1} : 1"));
        });
        let size_kind = if check.large_text {
            tl!("large text")
        } else {
            tl!("normal text")
        };
        inspector_row(ui, "Required", |ui| {
            ui.label(format!("{:.1} : 1 ({size_kind})", check.required_ratio));
        });
    }

    if let ContrastStatus::Unknown { reason } = &check.status {
        ui.add_space(4.0);
        ui.label(
            RichText::new(reason)
                .color(p.text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        );
    }
}

fn draw_swatch(ui: &mut Ui, rgba: Rgba, border: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(3),
        Color32::from_rgba_unmultiplied(rgba.r, rgba.g, rgba.b, rgba.a),
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use crate::dock::Panel;
    use crate::panels::{self, Section};
    use crate::test_harness::TestHarness;
    use coursecraft_course::{Color, Course, Object, ObjectKind, Rect, TextStyle, Timing};

    fn base_course() -> Course {
        let mut course =
            Course::from_json(include_str!("../../../examples/hello-course/course.json"))
                .expect("example course parses");
        let slide = &mut course.scenes[0].slides[0];
        slide.background = Some(Color("#FFFFFF".to_owned()));
        slide.objects.clear();
        course
    }

    fn make_obj(id: &str, name: &str, kind: ObjectKind, y: f32) -> Object {
        Object {
            button_set: None,
            id: id.to_owned(),
            name: name.to_owned(),
            kind,
            frame: Rect {
                x: 40.0,
                y,
                w: 240.0,
                h: 48.0,
            },
            timing: Timing::default(),
            states: Vec::new(),
            initial_state: "normal".to_owned(),
            state_transition_ms: 0,
            entrance: None,
            exit: None,
            motion_paths: Vec::new(),
            emphasis: Vec::new(),
            focus_order: None,
            decorative: false,
            description: None,
            group: None,
            panel: None,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
            opacity: 1.0,
            shadow: None,
            glow: None,
            drag: None,
            locked: false,
            editor_hidden: false,
            placeholder: None,
        }
    }

    fn make_text(id: &str, text: &str, color: &str, y: f32) -> Object {
        make_obj(
            id,
            id,
            ObjectKind::Text {
                text: text.to_owned(),
                style: TextStyle {
                    size: 16.0,
                    color: Color(color.to_owned()),
                    ..TextStyle::default()
                },
                runs: Vec::new(),
                paragraphs: Vec::new(),
                autofit: coursecraft_course::Autofit::None,
                text_style: None,
                outline: None,
                point_text: false,
            },
            y,
        )
    }

    fn make_button(id: &str, label: &str, y: f32) -> Object {
        make_obj(
            id,
            label,
            ObjectKind::Button {
                label: label.to_owned(),
                fill: Color("#1D4ED8".to_owned()),
                fill_style: None,
                style: None,
                outline: None,
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                icon: None,
            },
            y,
        )
    }

    fn make_image(id: &str, alt: &str, y: f32) -> Object {
        make_obj(
            id,
            "Picture",
            ObjectKind::Image {
                src: "pic.png".to_owned(),
                alt: alt.to_owned(),
                crop: None,
                shape: None,
                adjust: None,
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                outline: None,
                zoomable: false,
                frame: None,
            },
            y,
        )
    }

    #[test]
    fn m91_t3_a11y_panel_edits_alt_text_decorative_and_focus_order() {
        let mut course = base_course();
        let slide_id = course.scenes[0].slides[0].id.clone();
        course.scenes[0].slides[0].objects = vec![
            make_image("img1", "Old alt", 40.0),
            make_button("btn1", "First", 120.0),
            make_button("btn2", "Second", 200.0),
        ];

        let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
        h.editor.ui.dock.enabled = true;
        h.editor.ui.ribbon.visible = true;
        h.editor.selection.slide = slide_id.clone();
        h.editor.selection.object = Some("img1".to_owned());
        for _ in 0..3 {
            h.idle_frame();
        }
        panels::open_at(
            &mut h.editor,
            Panel::Accessibility,
            Some(Section::A11yObject),
        );
        for _ in 0..4 {
            h.idle_frame();
        }

        // Edit alt text via the Alt text field in the panel.
        let panel = h.editor.ui.dock.rect(Panel::Accessibility).expect("panel");
        let field_pos = h
            .find_text_in("Old alt", panel)
            .expect("Alt text field in panel");
        h.type_field_then_enter(field_pos, "Updated diagram");
        h.idle_frame();

        let (img, _) = h
            .editor
            .session
            .course
            .slide(&slide_id)
            .expect("slide")
            .object("img1")
            .expect("img1");
        if let ObjectKind::Image { alt, .. } = &img.kind {
            assert_eq!(alt, "Updated diagram");
        } else {
            panic!("expected image");
        }

        // Toggle Decorative checkbox.
        let dec_label = h
            .find_text_in("Decorative", panel)
            .expect("Decorative label in panel");
        let checkbox_x = panel.left()
            + coursecraft_render::PANEL_MARGIN
            + crate::properties::LABEL_COL_WIDTH
            + 14.0;
        h.click_at(egui::pos2(checkbox_x, dec_label.y));
        h.idle_frame();
        let (img, _) = h
            .editor
            .session
            .course
            .slide(&slide_id)
            .expect("slide")
            .object("img1")
            .expect("img1");
        assert!(img.decorative);

        // Undo decorative toggle cleanly.
        assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
        let (img, _) = h
            .editor
            .session
            .course
            .slide(&slide_id)
            .expect("slide")
            .object("img1")
            .expect("img1");
        assert!(!img.decorative);

        // Move the second button up in Focus & tab order.
        let row2 = h
            .find_text_containing("2.  Second")
            .expect("second focus row");
        h.click_at(row2);
        h.idle_frame();
        let move_up = h.find_text_in("Move Up", panel).expect("Move Up button");
        h.click_at(move_up);
        h.idle_frame();

        let s = h.editor.session.course.slide(&slide_id).expect("slide");
        assert_eq!(s.object("btn2").expect("btn2").0.focus_order, Some(1));
        assert_eq!(s.object("btn1").expect("btn1").0.focus_order, Some(2));

        assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
        let s = h.editor.session.course.slide(&slide_id).expect("slide");
        assert_eq!(s.object("btn2").expect("btn2").0.focus_order, None);
        assert_eq!(s.object("btn1").expect("btn1").0.focus_order, None);
    }

    #[test]
    fn m91_t3_a11y_panel_shows_contrast_pass_and_fail() {
        let mut course = base_course();
        let slide_id = course.scenes[0].slides[0].id.clone();
        course.scenes[0].slides[0].objects = vec![
            make_text("t_pass", "High contrast", "#000000", 40.0),
            make_text("t_fail", "Low contrast", "#BBBBBB", 120.0),
        ];

        let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
        h.editor.ui.dock.enabled = true;
        h.editor.ui.ribbon.visible = true;
        h.editor.selection.slide = slide_id;
        h.editor.selection.object = Some("t_pass".to_owned());
        for _ in 0..3 {
            h.idle_frame();
        }
        panels::open_at(
            &mut h.editor,
            Panel::Accessibility,
            Some(Section::A11yContrast),
        );
        for _ in 0..4 {
            h.idle_frame();
        }
        let panel = h.editor.ui.dock.rect(Panel::Accessibility).expect("panel");
        assert!(h.find_text_in("Pass", panel).is_some());
        assert!(h.find_text_containing("21.0 : 1").is_some());

        h.editor.selection.object = Some("t_fail".to_owned());
        for _ in 0..3 {
            h.idle_frame();
        }
        let panel = h.editor.ui.dock.rect(Panel::Accessibility).expect("panel");
        assert!(h.find_text_in("Fail", panel).is_some());
    }

    #[test]
    fn m91_t3_a11y_panel_reachable_on_laptop_sizes() {
        for (width, height) in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
            let mut course = base_course();
            let slide_id = course.scenes[0].slides[0].id.clone();
            course.scenes[0].slides[0].objects = vec![make_image("img1", "Diagram", 40.0)];

            let mut h = TestHarness::new_with_size(course, (width, height));
            h.editor.ui.dock.enabled = true;
            h.editor.ui.ribbon.visible = true;
            h.editor.selection.slide = slide_id;
            h.editor.selection.object = Some("img1".to_owned());
            for _ in 0..3 {
                h.idle_frame();
            }
            panels::open_at(
                &mut h.editor,
                Panel::Accessibility,
                Some(Section::A11yObject),
            );
            for _ in 0..4 {
                h.idle_frame();
            }

            let panel = h
                .editor
                .ui
                .dock
                .rect(Panel::Accessibility)
                .expect("Accessibility panel shown");
            for label in ["Alt text & name", "Bulk alt text…"] {
                let (pos, clip) = h
                    .find_text_clipped(label)
                    .unwrap_or_else(|| panic!("{label} drawn at {width}x{height}"));
                assert!(
                    panel.contains(pos) && clip.contains(pos),
                    "{label} at {pos:?} outside panel {panel:?} / clip {clip:?} at {width}x{height}"
                );
            }
        }
    }
}
