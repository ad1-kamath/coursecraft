//! The contextual tabs drawn in the editor (docs/ui/contextual-tabs.md).

use super::spec::{self, CONTEXT_TABS, Context, ContextOp};
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind};

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn harness(objects: serde_json::Value, question: bool) -> TestHarness {
    let mut slide = serde_json::json!({
        "id": "sl1",
        "title": "Slide 1",
        "duration_ms": 5000,
        "objects": objects,
    });
    if question {
        slide["question"] = serde_json::json!({
            "kind": "multiple_choice",
            "prompt": "Pick one",
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B", "correct": false }
            ]
        });
    }
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "ctx",
        "title": "Contextual tabs",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [slide] }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid course");
    let mut h = TestHarness::new_with_size(course, (2400.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    frames(&mut h, 2);
    h
}

fn shape() -> serde_json::Value {
    serde_json::json!([{
        "id": "sh1",
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
        "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
    }])
}

#[test]
fn every_context_has_its_tabs_and_they_end_with_publish() {
    for context in [
        Context::Drawing,
        Context::Button,
        Context::Picture,
        Context::Video,
        Context::Audio,
        Context::Table,
        Context::Spotlight,
        Context::Question,
    ] {
        let tabs: Vec<_> = CONTEXT_TABS
            .iter()
            .filter(|t| t.context == context)
            .collect();
        assert!(!tabs.is_empty(), "{context:?} has no tab");
        for t in tabs {
            assert_eq!(
                t.tab.groups.last().map(|g| g.label),
                Some("Publish"),
                "{} must end with Publish",
                t.tab.id
            );
            assert!(spec::tab(t.tab.id).is_some());
        }
    }
}

#[test]
fn selecting_a_shape_shows_drawing_tools_without_switching() {
    let mut h = harness(shape(), false);
    assert!(h.find_text("Drawing Tools").is_none());
    h.editor.selection.object = Some("sh1".into());
    frames(&mut h, 2);
    assert!(h.find_text("Drawing Tools").is_some(), "caption drawn");
    assert_eq!(h.editor.ui.ribbon.tab, "home", "selection keeps the tab");
    let caption = h.find_text("Drawing Tools").expect("caption");
    let format = h
        .find_texts("Format")
        .into_iter()
        .find(|p| (p.y - caption.y).abs() < 4.0 && p.x > caption.x)
        .expect("Format tab");
    h.click_at(format);
    frames(&mut h, 2);
    assert_eq!(h.editor.ui.ribbon.tab, "drawing_format");
    for text in [
        "Insert Shapes",
        "Shape Styles",
        "Arrange and Align",
        "Width",
    ] {
        assert!(h.find_text(text).is_some(), "{text:?} is not drawn");
    }
    // Deselecting hides the tab and goes back to Home.
    h.editor.selection.object = None;
    frames(&mut h, 2);
    assert_eq!(h.editor.ui.ribbon.tab, "home");
    assert!(h.find_text("Drawing Tools").is_none());
}

#[test]
fn shape_fill_opens_the_shape_style_panel() {
    // Step 7: Shape Fill opens Properties › Object › Style with More… open.
    let mut h = harness(shape(), false);
    h.editor.ui.dock.enabled = true;
    h.editor.selection.object = Some("sh1".into());
    h.editor.ui.ribbon.tab = "drawing_format";
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(crate::panels::Section::ObjectStyle, false);
    frames(&mut h, 3);
    let fill = h.find_text("Shape Fill").expect("Shape Fill");
    h.click_at(fill);
    frames(&mut h, 3);
    assert!(crate::panels::is_shown(
        &h.editor,
        crate::dock::Panel::Properties
    ));
    assert!(
        h.editor
            .ui
            .panels
            .sections
            .is_more_open(crate::panels::Section::ObjectStyle)
    );
}

#[test]
fn the_width_field_sets_the_frame_in_one_step() {
    let mut h = harness(shape(), false);
    h.editor.selection.object = Some("sh1".into());
    h.editor.ui.ribbon.tab = "drawing_format";
    frames(&mut h, 3);
    let width = h.find_text("Width").expect("Width label");
    let field = h
        .find_text_containing("200")
        .filter(|p| (p.y - width.y).abs() < 4.0 && p.x > width.x)
        .expect("width field");
    h.set_field(field, "320");
    frames(&mut h, 2);
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let frame = slide.object("sh1").expect("shape").0.frame;
    assert!((frame.w - 320.0).abs() < 0.01, "{frame:?}");
    assert!((frame.h - 120.0).abs() < 0.01, "{frame:?}");
}

#[test]
fn an_inserted_table_opens_table_design_and_layout_adds_a_row() {
    let mut h = harness(serde_json::json!([]), false);
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 3);
    assert_eq!(h.editor.ui.ribbon.tab, "table_design", "just inserted");
    assert!(h.find_text("Table Tools").is_some());
    let rows = |h: &TestHarness| {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        slide
            .objects
            .iter()
            .find_map(|o| match &o.kind {
                ObjectKind::Table { rows, .. } => Some(rows.len()),
                _ => None,
            })
            .expect("a table")
    };
    let before = rows(&h);
    let layout = h.find_text("Layout").expect("Layout tab");
    h.click_at(layout);
    frames(&mut h, 2);
    let below = h.find_text("Insert Below").expect("Insert Below");
    h.click_at(below);
    frames(&mut h, 2);
    assert_eq!(rows(&h), before + 1);
}

#[test]
fn a_question_slide_shows_question_tools_and_shuffle_toggles() {
    let mut h = harness(serde_json::json!([]), true);
    assert!(h.find_text("Question Tools").is_some());
    let shuffled = |h: &TestHarness| {
        h.editor
            .session
            .course
            .slide("sl1")
            .and_then(|s| s.question.as_ref())
            .is_some_and(|q| q.shuffle)
    };
    let before = shuffled(&h);
    assert_eq!(
        super::contextual::available(&h.editor, ContextOp::QuestionShuffle),
        Ok(())
    );
    super::contextual::run(&mut h.editor, ContextOp::QuestionShuffle, &mut Vec::new());
    assert_ne!(shuffled(&h), before);
}

#[test]
fn picture_controls_need_a_picture() {
    let h = harness(shape(), false);
    assert!(super::contextual::available(&h.editor, ContextOp::Crop).is_err());
    assert!(super::contextual::available(&h.editor, ContextOp::ReplaceMedia).is_err());
}

#[test]
fn master_view_shows_the_slide_master_tab_and_its_strip() {
    let mut h = harness(shape(), false);
    h.editor.ui.ribbon.tab = "design";
    h.editor.create_master();
    frames(&mut h, 3);
    assert!(h.editor.ui.master_view);
    assert_eq!(h.editor.ui.ribbon.tab, "slide_master");
    for text in ["Slide Master", "Edit Master", "Close", "Home", "View"] {
        assert!(h.find_text(text).is_some(), "{text:?} is not drawn");
    }
    // Tabs that don't apply to masters leave the strip.
    for text in ["Slides", "Design"] {
        assert!(
            h.find_text(text).is_none(),
            "{text:?} is drawn in Master View"
        );
    }
    let masters = h.editor.session.course.masters.len();
    let insert = h
        .find_text("Insert\nSlide Master")
        .expect("Insert Slide Master");
    h.click_at(insert);
    frames(&mut h, 2);
    assert_eq!(h.editor.session.course.masters.len(), masters + 1);
    let close = h
        .find_text_containing("Master View")
        .expect("Close Master View");
    h.click_at(close);
    frames(&mut h, 2);
    assert!(!h.editor.ui.master_view);
    assert_eq!(h.editor.ui.ribbon.tab, "home");
}

fn grouped_shapes() -> serde_json::Value {
    serde_json::json!([
        {
            "id": "sh1",
            "group": "grp1",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
            "frame": { "x": 100, "y": 100, "w": 180, "h": 80 }
        },
        {
            "id": "lbl1",
            "group": "grp1",
            "kind": { "type": "text", "text": "Go", "point_text": true, "style": { "wrap": false } },
            "frame": { "x": 130, "y": 120, "w": 60, "h": 30 }
        }
    ])
}

#[test]
fn ribbon_group_button_toggles_interactive_group_and_uses_tl() {
    let mut h = harness(grouped_shapes(), false);
    h.editor.ui.dock.enabled = true;
    h.editor.selection.set_many(["sh1", "lbl1"]);
    h.editor.ui.ribbon.tab = "drawing_format";
    frames(&mut h, 3);

    // Clicking "Make button from group" in Drawing Tools › Format › Arrange and Align
    // dispatches group.set_interactive and flips the ribbon label to "Remove button behaviour".
    let ribbon = h.editor.ui.ribbon.rect;
    let make = h
        .find_text_in("Make button from group", ribbon)
        .expect("Make button from group on ribbon");
    h.click_at(make);
    frames(&mut h, 3);

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert!(
        slide.interactive_group("grp1").is_some(),
        "group should become interactive via group.set_interactive"
    );
    assert!(
        h.find_text_in("Remove button behaviour", ribbon).is_some(),
        "ribbon button label should flip to Remove button behaviour"
    );

    // Docked Format inspector shows "Act as one button" and docked Timeline shows the "Button" pill.
    let format_rect = h
        .editor
        .ui
        .dock
        .rect(crate::dock::Panel::Properties)
        .expect("Format panel");
    assert!(
        h.find_text_in("Act as one button", format_rect).is_some(),
        "Format dock panel should show Act as one button"
    );
    let timeline_rect = h
        .editor
        .ui
        .dock
        .rect(crate::dock::Panel::Timeline)
        .expect("Timeline panel");
    assert!(
        h.find_text_in("Button", timeline_rect).is_some(),
        "Timeline dock panel should show the Button pill for interactive groups"
    );

    // Pseudo-locale check: every new M37 ribbon/dock label goes through tl!.
    h.editor.set_language("pseudo");
    frames(&mut h, 2);
    assert!(
        h.find_text_in("⟦Remove button behaviour⟧", ribbon)
            .is_some()
    );
    assert!(h.find_text_in("⟦Act as one button⟧", format_rect).is_some());
    assert!(h.find_text_in("⟦Button⟧", timeline_rect).is_some());
    h.editor.set_language("en");
    frames(&mut h, 2);

    // Clicking "Remove button behaviour" toggles interactive back off.
    let remove = h
        .find_text_in("Remove button behaviour", ribbon)
        .expect("Remove button behaviour on ribbon");
    h.click_at(remove);
    frames(&mut h, 3);
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert!(
        slide.interactive_group("grp1").is_none(),
        "Remove button behaviour should clear interactive group"
    );
    assert!(h.find_text_in("Make button from group", ribbon).is_some());
}

#[test]
fn home_arrange_menu_toggles_interactive_group() {
    let mut h = harness(grouped_shapes(), false);
    h.editor.selection.set_many(["sh1", "lbl1"]);
    h.editor.ui.ribbon.tab = "home";
    frames(&mut h, 3);

    let ribbon = h.editor.ui.ribbon.rect;
    let arrange = h
        .find_text_in("Arrange", ribbon)
        .expect("Home › Drawing › Arrange");
    h.click_at(arrange);
    frames(&mut h, 2);
    let make = h
        .find_text("Make button from group")
        .expect("Make button from group in Arrange menu");
    h.click_at(make);
    frames(&mut h, 2);
    assert!(
        h.editor
            .session
            .course
            .slide("sl1")
            .and_then(|s| s.interactive_group("grp1"))
            .is_some(),
        "Home › Arrange menu must dispatch group.set_interactive"
    );
}

#[test]
fn table_design_styles_bands_shades_and_layout_distributes() {
    let mut h = harness(serde_json::json!([]), false);
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 3);
    let table = |h: &TestHarness| {
        h.editor
            .session
            .course
            .slide("sl1")
            .expect("slide")
            .objects
            .iter()
            .find(|o| matches!(o.kind, ObjectKind::Table { .. }))
            .expect("a table")
            .kind
            .clone()
    };
    let ObjectKind::Table {
        style, header_row, ..
    } = table(&h)
    else {
        panic!("table");
    };
    assert!(style.is_some() && header_row, "a new table starts styled");
    // The gallery's second tile is the first preset in the theme text colour.
    super::gallery::apply(&mut h.editor, spec::Gallery::TableStyles, 1);
    super::contextual::run(&mut h.editor, ContextOp::TableBandedRows, &mut Vec::new());
    let ObjectKind::Table {
        style,
        banded_rows,
        borders,
        ..
    } = table(&h)
    else {
        panic!("table");
    };
    assert_eq!(
        style.map(|s| s.preset),
        Some(coursecraft_course::TablePreset::Grid)
    );
    assert!(
        !banded_rows,
        "a new table starts banded; the toggle turns it off"
    );
    assert!(borders.is_empty());

    h.editor.ui.table_cell = Some((1, 1));
    h.editor.ui.table_pen.shading = "#FF0000".into();
    super::contextual::run(&mut h.editor, ContextOp::TableShading, &mut Vec::new());
    super::contextual::run(
        &mut h.editor,
        ContextOp::TableValign(coursecraft_course::VAlign::Bottom),
        &mut Vec::new(),
    );
    assert!(super::contextual::selected(
        &h.editor,
        ContextOp::TableValign(coursecraft_course::VAlign::Bottom)
    ));
    super::contextual::run(
        &mut h.editor,
        ContextOp::TableDistributeColumns,
        &mut Vec::new(),
    );
    let ObjectKind::Table { rows, columns, .. } = table(&h) else {
        panic!("table");
    };
    assert_eq!(
        rows[1].cells[1].fill.as_ref().map(|f| f.0.as_str()),
        Some("#FF0000")
    );
    assert!(rows[0].cells[0].fill.is_none(), "only the selected cell");
    assert!(columns.windows(2).all(|w| (w[0] - w[1]).abs() < 0.001));
}

#[test]
fn contextual_caption_colours_reach_aa_contrast_in_both_themes() {
    use coursecraft_render::{Palette, ThemeMode, contrast_ratio};
    let contexts = [
        Context::Drawing,
        Context::Button,
        Context::Picture,
        Context::Video,
        Context::Audio,
        Context::Table,
        Context::Icon,
        Context::Spotlight,
        Context::Question,
    ];
    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        let panel = Palette::for_mode(mode).panel;
        for context in contexts {
            let color = super::contextual::caption_color(context, mode);
            let on_panel = contrast_ratio(color, panel);
            assert!(
                on_panel >= 4.5,
                "{context:?} caption in {mode:?}: {on_panel:.2}:1 on the panel"
            );
            // The caption sits on a block tinted with 16% of its own colour.
            let tint = |c: u8, bg: u8| (f32::from(c) * 0.16 + f32::from(bg) * 0.84).round() as u8;
            let block = egui::Color32::from_rgb(
                tint(color.r(), panel.r()),
                tint(color.g(), panel.g()),
                tint(color.b(), panel.b()),
            );
            let on_block = contrast_ratio(color, block);
            assert!(
                on_block >= 4.5,
                "{context:?} caption in {mode:?}: {on_block:.2}:1 on its tinted block"
            );
        }
    }
}

/// A shape, a second shape, a shape inside a scrolling panel, a spotlight linked to the first
/// shape and a standalone spotlight.
fn spotlights() -> serde_json::Value {
    serde_json::json!([
        {
            "id": "sh1",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
            "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
        },
        {
            "id": "sh2",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#445566" },
            "frame": { "x": 500, "y": 100, "w": 100, "h": 80 }
        },
        {
            "id": "sc1",
            "kind": { "type": "scroll_panel", "content_height": 600.0 },
            "frame": { "x": 600, "y": 300, "w": 200, "h": 200 }
        },
        {
            "id": "inpanel",
            "panel": "sc1",
            "kind": { "type": "shape", "shape": "ellipse", "fill": "#778899" },
            "frame": { "x": 620, "y": 320, "w": 60, "h": 60 }
        },
        {
            "id": "sp1",
            "name": "Linked spotlight",
            "kind": { "type": "spotlight", "targets": ["sh1"] },
            "frame": { "x": 100, "y": 100, "w": 200, "h": 120 },
            "entrance": { "effect": { "type": "fade" }, "duration_ms": 500 },
            "exit": { "effect": { "type": "fade" }, "duration_ms": 500 }
        },
        {
            "id": "sp2",
            "kind": { "type": "spotlight", "shape": "rounded_rectangle" },
            "frame": { "x": 300, "y": 300, "w": 150, "h": 100 }
        }
    ])
}

fn spotlight_kind(h: &TestHarness, id: &str) -> ObjectKind {
    h.editor
        .session
        .course
        .slide("sl1")
        .and_then(|s| s.object(id))
        .map(|(o, _)| o.kind.clone())
        .expect("spotlight")
}

#[test]
fn spotlight_selected_shows_spotlight_tools() {
    let mut h = harness(spotlights(), false);
    assert!(h.find_text("Spotlight Tools").is_none());
    h.editor.selection.object = Some("sp1".into());
    frames(&mut h, 2);
    assert!(
        super::contextual::contexts(&h.editor).contains(&Context::Spotlight),
        "a spotlight needs Spotlight Tools"
    );
    let caption = h.find_text("Spotlight Tools").expect("caption drawn");
    let format = h
        .find_texts("Format")
        .into_iter()
        .find(|p| (p.y - caption.y).abs() < 4.0 && p.x > caption.x)
        .expect("Format tab");
    h.click_at(format);
    frames(&mut h, 2);
    assert_eq!(h.editor.ui.ribbon.tab, "spotlight_format");
    for text in [
        "Targets",
        "Veil",
        "Hole",
        "Reveal",
        "Hide",
        "Link\nSelected",
    ] {
        assert!(h.find_text(text).is_some(), "{text:?} is not drawn");
    }
    // The spotlight with other objects selected (to link them) keeps the tab.
    h.editor.selection.set_many(["sp1", "sh2"]);
    frames(&mut h, 2);
    assert!(super::contextual::contexts(&h.editor).contains(&Context::Spotlight));
    assert_eq!(h.editor.ui.ribbon.tab, "spotlight_format");
    // Two spotlights are not one spotlight to edit.
    h.editor.selection.set_many(["sp1", "sp2"]);
    frames(&mut h, 2);
    assert!(
        super::contextual::available(&h.editor, ContextOp::SpotlightUnlink).is_err(),
        "two spotlights selected"
    );
}

#[test]
fn opacity_slider_dispatches_set_style() {
    let mut h = harness(spotlights(), false);
    h.editor.selection.object = Some("sp1".into());
    h.editor.ui.ribbon.tab = "spotlight_format";
    frames(&mut h, 3);
    let label = h.find_text("Opacity").expect("Opacity label");
    let field = h
        .find_text_containing("60")
        .filter(|p| (p.y - label.y).abs() < 4.0 && p.x > label.x)
        .expect("opacity field at 60 %");
    let before = h.editor.session.revision;
    h.set_field(field, "25");
    frames(&mut h, 2);
    let ObjectKind::Spotlight { opacity, .. } = spotlight_kind(&h, "sp1") else {
        panic!("spotlight");
    };
    assert!((opacity - 0.25).abs() < 0.001, "{opacity}");
    assert!(h.editor.session.revision > before);
    // Padding goes through the same command, in slide pixels.
    super::contextual::set_spotlight_style(&mut h.editor, serde_json::json!({ "padding": 20.0 }));
    let ObjectKind::Spotlight { padding, .. } = spotlight_kind(&h, "sp1") else {
        panic!("spotlight");
    };
    assert!((padding - 20.0).abs() < 0.001, "{padding}");
}

#[test]
fn reveal_gallery_lists_four_effects() {
    let mut h = harness(spotlights(), false);
    h.editor.selection.object = Some("sp1".into());
    frames(&mut h, 2);
    let reveal = super::gallery::tiles(&h.editor, spec::Gallery::SpotlightReveal);
    let labels: Vec<_> = reveal.iter().map(|t| t.label).collect();
    assert_eq!(labels, ["Appear", "Fade in", "Grow", "Close in"]);
    assert!(
        reveal.iter().all(|t| t.spotlight.is_some()),
        "drawn by sample"
    );
    let selected: Vec<_> = reveal
        .iter()
        .filter(|t| t.selected)
        .map(|t| t.label)
        .collect();
    assert_eq!(selected, ["Fade in"]);
    let hide = super::gallery::tiles(&h.editor, spec::Gallery::SpotlightHide);
    let labels: Vec<_> = hide.iter().map(|t| t.label).collect();
    assert_eq!(labels, ["Disappear", "Fade out", "Open", "Close"]);
    // A pick sets the effect and keeps the duration.
    super::gallery::apply(&mut h.editor, spec::Gallery::SpotlightReveal, 2);
    let entrance = h
        .editor
        .session
        .course
        .slide("sl1")
        .and_then(|s| s.object("sp1"))
        .and_then(|(o, _)| o.entrance.clone())
        .expect("entrance");
    assert_eq!(entrance.effect.id, "grow");
    assert_eq!(entrance.duration_ms, 500);
    // The tile art runs the sample: half way into Grow the hole is half its size.
    let half = super::effect_art::spotlight_sample("grow", false, Some(0.5));
    assert!((half.hole_scale - 0.5).abs() < 0.01, "{half:?}");
}

#[test]
fn link_selected_disabled_with_reason_for_scroll_panel_target() {
    let mut h = harness(spotlights(), false);
    h.editor.selection.object = Some("sp1".into());
    frames(&mut h, 2);
    assert!(
        super::contextual::available(&h.editor, ContextOp::SpotlightLink).is_err(),
        "nothing else is selected"
    );
    h.editor.selection.set_many(["sp1", "inpanel"]);
    let reason = super::contextual::available(&h.editor, ContextOp::SpotlightLink)
        .expect_err("an object in a scrolling panel cannot be linked");
    assert!(reason.contains("scrolling panel"), "{reason}");
    h.editor.selection.set_many(["sp1", "sh2"]);
    assert_eq!(
        super::contextual::available(&h.editor, ContextOp::SpotlightLink),
        Ok(())
    );
    super::contextual::run(&mut h.editor, ContextOp::SpotlightLink, &mut Vec::new());
    let ObjectKind::Spotlight { targets, .. } = spotlight_kind(&h, "sp1") else {
        panic!("spotlight");
    };
    assert_eq!(targets, ["sh1", "sh2"]);
    super::contextual::run(&mut h.editor, ContextOp::SpotlightUnlink, &mut Vec::new());
    let ObjectKind::Spotlight { targets, .. } = spotlight_kind(&h, "sp1") else {
        panic!("spotlight");
    };
    assert!(targets.is_empty(), "{targets:?}");
}

#[test]
fn link_selected_links_a_whole_group_by_its_id() {
    let mut objects = grouped_shapes();
    if let Some(list) = objects.as_array_mut() {
        list.push(serde_json::json!({
            "id": "sp9",
            "kind": { "type": "spotlight", "shape": "ellipse" },
            "frame": { "x": 400, "y": 300, "w": 100, "h": 100 }
        }));
    }
    let mut h = harness(objects, false);
    h.editor.selection.set_many(["sp9", "sh1", "lbl1"]);
    super::contextual::run(&mut h.editor, ContextOp::SpotlightLink, &mut Vec::new());
    let ObjectKind::Spotlight { targets, .. } = spotlight_kind(&h, "sp9") else {
        panic!("spotlight");
    };
    assert_eq!(targets, ["grp1"]);
}

#[test]
fn hole_choice_hidden_for_standalone() {
    let mut h = harness(spotlights(), false);
    h.editor.selection.object = Some("sp2".into());
    h.editor.ui.ribbon.tab = "spotlight_format";
    frames(&mut h, 3);
    let ribbon = h.editor.ui.ribbon.rect;
    assert!(h.find_text_in("Match Object", ribbon).is_none());
    assert!(h.find_text_in("Change Shape", ribbon).is_some());
    super::contextual::set_spotlight_shape(&mut h.editor, coursecraft_course::ShapeKind::Ellipse);
    let ObjectKind::Spotlight { shape, .. } = spotlight_kind(&h, "sp2") else {
        panic!("spotlight");
    };
    assert_eq!(shape, Some(coursecraft_course::ShapeKind::Ellipse));

    h.editor.selection.object = Some("sp1".into());
    frames(&mut h, 3);
    let ribbon = h.editor.ui.ribbon.rect;
    assert!(h.find_text_in("Match Object", ribbon).is_some());
    assert!(h.find_text_in("Change Shape", ribbon).is_none());
    let ellipse = ContextOp::SpotlightHole(coursecraft_course::SpotlightHole::Ellipse);
    super::contextual::run(&mut h.editor, ellipse, &mut Vec::new());
    let ObjectKind::Spotlight { hole, .. } = spotlight_kind(&h, "sp1") else {
        panic!("spotlight");
    };
    assert_eq!(hole, coursecraft_course::SpotlightHole::Ellipse);
    assert!(super::contextual::selected(&h.editor, ellipse));
}

fn media_course_harness() -> TestHarness {
    let objects = serde_json::json!([
        {
            "id": "aud1",
            "kind": { "type": "audio", "src": "voice.wav", "volume": 0.75 },
            "frame": { "x": 40, "y": 40, "w": 48, "h": 48 }
        },
        {
            "id": "vid1",
            "kind": { "type": "video", "src": "clip.mp4", "volume": 0.75 },
            "frame": { "x": 120, "y": 40, "w": 320, "h": 180 }
        },
        {
            "id": "vid2",
            "kind": { "type": "video", "src": "muted.mp4", "volume": 0.0 },
            "frame": { "x": 460, "y": 40, "w": 320, "h": 180 }
        }
    ]);
    harness(objects, false)
}

fn media_volume(h: &TestHarness, id: &str) -> f32 {
    let slide = h
        .editor
        .session
        .course
        .slide(&h.editor.selection.slide)
        .expect("slide");
    let (obj, _) = slide.object(id).expect("object");
    match &obj.kind {
        ObjectKind::Audio { volume, .. } | ObjectKind::Video { volume, .. } => *volume,
        other => panic!("expected audio or video, got {other:?}"),
    }
}

fn widget_center(h: &TestHarness, label: &str) -> egui::Pos2 {
    h.last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some(label))
        .map(|w| w.bounds.center())
        .unwrap_or_else(|| panic!("widget '{label}' not found"))
}

#[test]
fn m92_t1_volume_menu_levels_set_volume_and_undo_in_one_step() {
    let levels = [
        ("0% (Muted)", 0.0_f32),
        ("25%", 0.25),
        ("50%", 0.5),
        ("75%", 0.75),
        ("100%", 1.0),
    ];

    for (id, tab, arrow_label, options_label, expected_section) in [
        (
            "aud1",
            "audio_options",
            "Audio Volume options",
            "Audio options…",
            crate::panels::Section::ObjectAudio,
        ),
        (
            "vid1",
            "video_options",
            "Volume options",
            "Video options…",
            crate::panels::Section::ObjectVideo,
        ),
    ] {
        let mut h = media_course_harness();
        h.editor.selection.set_many([id]);
        h.editor.ui.ribbon.tab = tab;
        frames(&mut h, 2);

        let ribbon = h.editor.ui.ribbon.rect;
        let arrow_pos = h
            .last_widgets
            .iter()
            .find(|w| w.label.as_deref() == Some(arrow_label) && ribbon.contains(w.bounds.center()))
            .map(|w| w.bounds.center())
            .unwrap_or_else(|| panic!("widget '{arrow_label}' not found in ribbon"));
        for (label, target) in levels {
            let before = media_volume(&h, id);
            h.click_at(arrow_pos);
            h.idle_frame();
            let anchor = h.find_text("0% (Muted)").unwrap_or_else(|| {
                panic!("volume menu anchor '0% (Muted)' for {id} ({label}) at {arrow_pos:?}")
            });
            let menu_bounds = egui::Rect::from_min_max(
                egui::pos2(anchor.x - 100.0, anchor.y - 40.0),
                egui::pos2(anchor.x + 200.0, anchor.y + 300.0),
            );
            let item_pos = h
                .find_text_in(label, menu_bounds)
                .unwrap_or_else(|| panic!("menu item '{label}' not found"));
            h.click_at(item_pos);
            h.idle_frame();
            assert!(
                (media_volume(&h, id) - target).abs() < 1e-4,
                "{id} {label}: expected {target}, got {}",
                media_volume(&h, id)
            );
            if (before - target).abs() >= 1e-4 {
                assert!(h.editor.session.undo().is_ok());
                assert!(
                    (media_volume(&h, id) - before).abs() < 1e-4,
                    "{id} undo from {target} should restore {before}"
                );
                assert!(h.editor.session.redo().is_ok());
                h.idle_frame();
            }
        }

        h.click_at(arrow_pos);
        h.idle_frame();
        let anchor = h.find_text("0% (Muted)").unwrap_or_else(|| {
            panic!("volume menu anchor '0% (Muted)' for {id} ({options_label})")
        });
        let menu_bounds = egui::Rect::from_min_max(
            egui::pos2(anchor.x - 100.0, anchor.y - 40.0),
            egui::pos2(anchor.x + 200.0, anchor.y + 300.0),
        );
        let more_pos = h
            .find_text_in(options_label, menu_bounds)
            .unwrap_or_else(|| panic!("menu item '{options_label}' not found"));
        h.click_at(more_pos);
        assert_eq!(
            h.editor.ui.panels.focus,
            Some(expected_section),
            "{options_label} should focus {expected_section:?}"
        );
        frames(&mut h, 2);
        // Docking is off: the fixed Properties panel shows the section with More… open.
        assert_eq!(
            h.editor.ui.properties_tab,
            crate::PropertiesTab::Object,
            "{options_label} opens the Object tab"
        );
        assert!(
            h.editor.ui.panels.sections.is_more_open(expected_section),
            "{options_label} opens More…"
        );
    }
}

#[test]
fn m92_t1_volume_split_main_toggles_mute_and_restores_previous_volume() {
    let mut h = media_course_harness();
    let volume_item = super::spec::tab("video_options")
        .expect("video_options tab")
        .groups
        .iter()
        .flat_map(|g| g.items.iter())
        .find(|i| i.id == "video_opt.volume")
        .expect("video_opt.volume");

    h.editor.selection.set_many(["vid1"]);
    h.editor.ui.ribbon.tab = "video_options";
    frames(&mut h, 2);
    assert_eq!(
        super::item_icon(&h.editor, volume_item),
        coursecraft_render::Icon::SpeakerHigh
    );

    // Main click mutes 0.75 -> 0.0.
    h.click_at(widget_center(&h, "Volume"));
    frames(&mut h, 2);
    assert!((media_volume(&h, "vid1") - 0.0).abs() < 1e-4);
    assert_eq!(
        super::item_icon(&h.editor, volume_item),
        coursecraft_render::Icon::SpeakerSlash
    );

    // Main click restores 0.75.
    h.click_at(widget_center(&h, "Volume"));
    frames(&mut h, 2);
    assert!((media_volume(&h, "vid1") - 0.75).abs() < 1e-4);
    assert_eq!(
        super::item_icon(&h.editor, volume_item),
        coursecraft_render::Icon::SpeakerHigh
    );

    // 50% shows SpeakerLow.
    h.editor
        .run(
            "object.set_media",
            serde_json::json!({ "slide": "sl1", "object": "vid1", "volume": 0.5 }),
        )
        .expect("set 0.5");
    assert_eq!(
        super::item_icon(&h.editor, volume_item),
        coursecraft_render::Icon::SpeakerLow
    );

    // Muted object with no prior history restores 1.0.
    h.editor.selection.set_many(["vid2"]);
    frames(&mut h, 2);
    assert_eq!(
        super::item_icon(&h.editor, volume_item),
        coursecraft_render::Icon::SpeakerSlash
    );
    h.click_at(widget_center(&h, "Volume"));
    frames(&mut h, 2);
    assert!((media_volume(&h, "vid2") - 1.0).abs() < 1e-4);
    assert_eq!(
        super::item_icon(&h.editor, volume_item),
        coursecraft_render::Icon::SpeakerHigh
    );
}

#[test]
fn m92_t1_volume_disabled_when_locked_or_edit_state() {
    let mut h = media_course_harness();
    h.editor.selection.set_many(["vid1"]);
    assert_eq!(
        super::contextual::available(&h.editor, ContextOp::MediaVolume),
        Ok(())
    );

    h.editor
        .run(
            "object.lock",
            serde_json::json!({ "slide": "sl1", "object": "vid1", "locked": true }),
        )
        .expect("lock vid1");
    assert_eq!(
        super::contextual::available(&h.editor, ContextOp::MediaVolume),
        Err(crate::properties::size::LOCKED_TOOLTIP)
    );

    h.editor
        .run(
            "object.lock",
            serde_json::json!({ "slide": "sl1", "object": "vid1", "locked": false }),
        )
        .expect("unlock vid1");
    h.editor.ui.editing_state = Some(crate::ui_state::StateEditSession {
        slide_id: "sl1".into(),
        object_id: "vid1".into(),
        state_name: "Hover".into(),
        selected_extra: None,
    });
    assert_eq!(
        super::contextual::available(&h.editor, ContextOp::MediaVolume),
        Err(super::STATE)
    );
}

#[test]
fn m92_t1_volume_memory_clears_on_replace_course() {
    let mut h = media_course_harness();
    h.editor.selection.set_many(["vid1"]);
    h.editor.ui.ribbon.tab = "video_options";
    frames(&mut h, 2);

    // Mute vid1 (0.75 -> 0.0) so (sl1, vid1) -> 0.75 is recorded in last_media_volume.
    h.click_at(widget_center(&h, "Volume"));
    frames(&mut h, 2);
    assert!((media_volume(&h, "vid1") - 0.0).abs() < 1e-4);
    assert!(!h.editor.ui.ribbon.last_media_volume.is_empty());

    // Load a different course whose (sl1, vid1) starts muted (0.0).
    let course_b_json = serde_json::json!({
        "schema_version": 1,
        "id": "course_b",
        "title": "Course B",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "sl1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "vid1",
                    "kind": { "type": "video", "src": "other.mp4", "volume": 0.0 },
                    "frame": { "x": 120, "y": 40, "w": 320, "h": 180 }
                }]
            }]
        }]
    });
    let course_b = Course::from_json(&course_b_json.to_string()).expect("valid course B");
    h.editor.replace_course(course_b);
    assert!(h.editor.ui.ribbon.last_media_volume.is_empty());

    h.editor.selection.set_many(["vid1"]);
    h.editor.ui.ribbon.tab = "video_options";
    frames(&mut h, 2);

    // Unmuting in Course B must fall back to 1.0, not Course A's 0.75.
    h.click_at(widget_center(&h, "Volume"));
    frames(&mut h, 2);
    assert!(
        (media_volume(&h, "vid1") - 1.0).abs() < 1e-4,
        "expected 1.0 fallback after replace_course, got {}",
        media_volume(&h, "vid1")
    );
}

#[test]
fn m92_t1_pinned_quick_access_volume_uses_dynamic_icon() {
    use coursecraft_render::Icon;

    let mut h = media_course_harness();
    h.editor.ui.ribbon.quick_access = vec!["video_opt.volume".to_owned()];
    h.editor.selection.set_many(["vid1"]);
    h.editor.ui.ribbon.tab = "home";
    frames(&mut h, 2);

    let qat_strip = egui::Rect::from_min_max(
        egui::pos2(0.0, 0.0),
        egui::pos2(h.editor.ui.ribbon.rect.max.x, super::STRIP_H + 4.0),
    );
    let qat_vol = h
        .last_widgets
        .iter()
        .find(|w| {
            qat_strip.contains(w.bounds.center())
                && w.label.as_deref().is_some_and(|l| l.starts_with("Volume"))
        })
        .expect("pinned Volume button in Quick Access Toolbar")
        .bounds;

    assert!(
        h.find_text_in(&Icon::SpeakerHigh.codepoint().to_string(), qat_vol)
            .is_some(),
        "pinned QAT Volume at 75% should draw SpeakerHigh"
    );

    // Clicking the pinned QAT button mutes to 0% and switches its glyph to SpeakerSlash.
    h.click_at(qat_vol.center());
    frames(&mut h, 2);
    assert!((media_volume(&h, "vid1") - 0.0).abs() < 1e-4);
    assert!(
        h.find_text_in(&Icon::SpeakerSlash.codepoint().to_string(), qat_vol)
            .is_some(),
        "pinned QAT Volume when muted should draw SpeakerSlash"
    );

    // Setting volume to 50% switches the pinned QAT glyph to SpeakerLow.
    h.editor
        .run(
            "object.set_media",
            serde_json::json!({ "slide": "sl1", "object": "vid1", "volume": 0.5 }),
        )
        .expect("set 0.5");
    frames(&mut h, 2);
    assert!(
        h.find_text_in(&Icon::SpeakerLow.codepoint().to_string(), qat_vol)
            .is_some(),
        "pinned QAT Volume at 50% should draw SpeakerLow"
    );
}

/// A harness with a fresh table selected and Table Tools › Design open.
fn table_design_harness() -> TestHarness {
    let mut h = harness(serde_json::json!([]), false);
    crate::toolbar::insert_table(&mut h.editor);
    h.editor.ui.ribbon.tab = "table_design";
    frames(&mut h, 3);
    h
}

fn first_table(h: &TestHarness) -> ObjectKind {
    h.editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .objects
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::Table { .. }))
        .expect("a table")
        .kind
        .clone()
}

fn click_widget(h: &mut TestHarness, pred: impl Fn(&str) -> bool, what: &str) {
    let at = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref().is_some_and(&pred))
        .map(|w| w.bounds.center())
        .unwrap_or_else(|| panic!("{what}"));
    h.click_at(at);
    frames(h, 2);
}

#[test]
fn table_borders_menu_remembers_the_last_set_and_the_main_part_repeats_it() {
    let mut h = table_design_harness();
    assert_eq!(h.editor.ui.table_pen.last_border, "all");
    click_widget(&mut h, |l| l == "Borders options", "the Borders ▾");
    assert!(h.find_text("Pen Style").is_some(), "the menu has Pen Style");
    click_widget(&mut h, |l| l == "Top Border", "Top Border in the menu");
    assert_eq!(h.editor.ui.table_pen.last_border, "top");
    let ObjectKind::Table { rows, .. } = first_table(&h) else {
        panic!("table");
    };
    assert!(
        rows[0].cells[0].borders.top.is_some(),
        "the top edge is drawn"
    );
    assert!(rows[1].cells[0].borders.top.is_none(), "only the top rim");

    // Clear the borders, then the main part repeats Top Border.
    super::contextual::format_cells(
        &mut h.editor,
        serde_json::json!({ "border": "all", "line": null }),
    );
    click_widget(&mut h, |l| l == "Borders", "the Borders main part");
    let ObjectKind::Table { rows, .. } = first_table(&h) else {
        panic!("table");
    };
    assert!(
        rows[0].cells[0].borders.top.is_some(),
        "Top Border repeated"
    );
    assert!(
        rows[0].cells[0].borders.left.is_none(),
        "not All Borders: the left edge stays clear"
    );

    // No Border is remembered too.
    h.editor.ui.table_pen.last_border = super::contextual::NO_BORDER.into();
    super::contextual::run(&mut h.editor, ContextOp::TableBorders, &mut Vec::new());
    let ObjectKind::Table { rows, .. } = first_table(&h) else {
        panic!("table");
    };
    assert!(rows[0].cells[0].borders.top.is_none(), "No Border repeated");
}

#[test]
fn table_pen_style_dash_reaches_the_cell_edges() {
    use coursecraft_course::DashStyle;
    let mut h = table_design_harness();
    click_widget(&mut h, |l| l == "Borders options", "the Borders ▾");
    click_widget(&mut h, |l| l == "Pen Style", "Pen Style submenu");
    click_widget(&mut h, |l| l == "Dash-dot", "Dash-dot style");
    assert_eq!(h.editor.ui.table_pen.dash, DashStyle::DashDot);
    assert_eq!(
        h.editor.ui.table_pen.line()["dash"],
        serde_json::json!("dash_dot")
    );
    h.editor.ui.table_cell = Some((1, 1));
    super::contextual::run(&mut h.editor, ContextOp::TableBorders, &mut Vec::new());
    let ObjectKind::Table { rows, .. } = first_table(&h) else {
        panic!("table");
    };
    let edges = &rows[1].cells[1].borders;
    for side in [&edges.top, &edges.right, &edges.bottom, &edges.left] {
        assert_eq!(side.as_ref().map(|o| o.dash), Some(DashStyle::DashDot));
    }
    // A solid pen leaves `dash` out of the outline.
    h.editor.ui.table_pen.dash = DashStyle::Solid;
    assert!(h.editor.ui.table_pen.line().get("dash").is_none());
}

#[test]
fn table_shading_menu_applies_a_theme_colour_and_shows_it_on_the_button() {
    let mut h = table_design_harness();
    let accent = h.editor.session.course.theme.accent.0.to_uppercase();
    h.editor.ui.table_cell = Some((0, 1));
    click_widget(&mut h, |l| l == "Shading options", "the Shading ▾");
    assert!(
        h.find_text("No Fill").is_some(),
        "No Fill stays in the menu"
    );
    click_widget(
        &mut h,
        |l| l.starts_with("Accent 1 ("),
        "the Accent 1 theme swatch",
    );
    let ObjectKind::Table { rows, .. } = first_table(&h) else {
        panic!("table");
    };
    assert_eq!(
        rows[0].cells[1].fill.as_ref().map(|f| f.0.to_uppercase()),
        Some(accent.clone())
    );
    assert_eq!(h.editor.ui.table_pen.shading.to_uppercase(), accent);
    let bar = super::contextual::shading_bar(&h.editor);
    assert_eq!(
        Some(bar),
        coursecraft_render::parse_color(&coursecraft_course::Color(accent))
    );
}
