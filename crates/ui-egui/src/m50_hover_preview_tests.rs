//! M50 Step s8 tests: live hover previews for Themes, Theme fonts, Text styles,
//! and Slide layouts with 150 ms settle delay and zero full-course clones.

use crate::test_harness::TestHarness;
use coursecraft_course::{Color, Course, NamedTextStyle, ObjectKind, TextStyle};
use egui::{Color32, Pos2, Rect, Shape, epaint::ClippedShape};

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn harness_with_ribbon(course: Course) -> TestHarness {
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.idle_frame();
    h
}

fn find_widget_center(h: &TestHarness, label: &str) -> Option<Pos2> {
    h.last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some(label))
        .map(|w| w.bounds.center())
}

fn collect_rect_fills(shapes: &[ClippedShape], within: Rect) -> Vec<Color32> {
    let mut fills = Vec::new();
    for cs in shapes {
        collect_shape_fills(&cs.shape, within, &mut fills);
    }
    fills
}

fn collect_shape_fills(shape: &Shape, within: Rect, out: &mut Vec<Color32>) {
    match shape {
        Shape::Rect(r) if within.intersects(r.rect) && r.fill != Color32::TRANSPARENT => {
            out.push(r.fill);
        }
        Shape::Vec(v) => {
            for s in v {
                collect_shape_fills(s, within, out);
            }
        }
        _ => {}
    }
}

fn collect_canvas_text_colors(shapes: &[ClippedShape], within: Rect) -> Vec<Color32> {
    let mut colors = Vec::new();
    for cs in shapes {
        collect_text_colors(&cs.shape, within, &mut colors);
    }
    colors
}

fn collect_text_colors(shape: &Shape, within: Rect, out: &mut Vec<Color32>) {
    match shape {
        Shape::Text(t) if within.intersects(t.visual_bounding_rect()) => {
            for section in &t.galley.job.sections {
                out.push(section.format.color);
            }
        }
        Shape::Vec(v) => {
            for s in v {
                collect_text_colors(s, within, out);
            }
        }
        _ => {}
    }
}

#[test]
fn m50_s8_hover_theme_changes_canvas_and_leave_restores() {
    let mut course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    course.theme.background = Color("#FFFFFF".to_owned());
    course.scenes[0].slides[0].background = None;
    let mut h = harness_with_ribbon(course);

    let design_tab = find_widget_center(&h, "Design").expect("Design tab");
    h.click_at(design_tab);

    // Below the ribbon: a hovered tile there draws its own fill.
    let mut canvas_rect = h.central_panel_rect();
    canvas_rect.min.y = h.editor.ui.ribbon.rect.max.y;
    let base_shapes = h.frame_shapes(Vec::new());
    let base_fills = collect_rect_fills(&base_shapes, canvas_rect);

    let lagoon_pos = find_widget_center(&h, "Lagoon").expect("Lagoon theme tile");
    // Before 150 ms settle delay, hovering must not preview.
    h.hover_at(lagoon_pos);
    h.advance_time(0.05);
    let unsettled_shapes = h.frame_shapes(vec![egui::Event::PointerMoved(lagoon_pos)]);
    let unsettled_fills = collect_rect_fills(&unsettled_shapes, canvas_rect);
    assert_eq!(unsettled_fills, base_fills);

    // Past 150 ms settle delay, hovering Lagoon (#F4FBFB background) changes the canvas.
    h.advance_time(0.20);
    let settled_shapes = h.frame_shapes(vec![egui::Event::PointerMoved(lagoon_pos)]);
    let settled_fills = collect_rect_fills(&settled_shapes, canvas_rect);
    let lagoon_bg = Color32::from_rgb(0xF4, 0xFB, 0xFB);
    assert!(
        settled_fills.contains(&lagoon_bg),
        "expected Lagoon theme background {lagoon_bg:?} in canvas fills"
    );

    // Moving pointer away restores immediately on the next frame.
    let away = canvas_rect.center();
    let restored_shapes = h.frame_shapes(vec![egui::Event::PointerMoved(away)]);
    let restored_fills = collect_rect_fills(&restored_shapes, canvas_rect);
    assert_eq!(restored_fills, base_fills);
}

#[test]
fn m50_s8_hover_leaves_course_unchanged_and_click_makes_one_undo_step() {
    let mut course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    course.scenes[0].slides[0].background = None;
    let mut h = harness_with_ribbon(course);

    let design_tab = find_widget_center(&h, "Design").expect("Design tab");
    h.click_at(design_tab);

    let rev_before = h.editor.session.revision;
    assert!(h.editor.session.undo_names().is_empty());

    let lagoon_pos = find_widget_center(&h, "Lagoon").expect("Lagoon theme tile");
    h.hover_at(lagoon_pos);
    h.advance_time(0.20);
    h.frame(vec![egui::Event::PointerMoved(lagoon_pos)]);

    assert_eq!(h.editor.session.revision, rev_before);
    assert!(h.editor.session.undo_names().is_empty());

    h.click_at(lagoon_pos);
    assert!(h.editor.session.revision > rev_before);
    assert_eq!(h.editor.session.undo_names().len(), 1);
}

#[test]
fn m50_s8_hover_text_style_affects_only_selected_objects() {
    let mut course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let template_text = course.scenes[0].slides[0]
        .objects
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::Text { .. }))
        .expect("hello-course has a text object")
        .clone();
    let mut t1 = template_text.clone();
    t1.id = "hover_t1".to_owned();
    let mut t2 = template_text;
    t2.id = "hover_t2".to_owned();
    t2.frame.y += 120.0;
    course.scenes[0].slides[0].objects = vec![t1, t2];
    course.text_styles.push(NamedTextStyle {
        id: "red_style".to_owned(),
        name: "Bright Red".to_owned(),
        style: TextStyle {
            color: Color("#FF0000".to_owned()),
            size: 28.0,
            bold: true,
            ..TextStyle::default()
        },
        paragraphs: None,
    });

    let mut h = harness_with_ribbon(course);
    h.editor.selection.set_many(["hover_t1".to_owned()]);
    h.idle_frame();

    let canvas_rect = h.central_panel_rect();
    let base_shapes = h.frame_shapes(Vec::new());
    let base_colors = collect_canvas_text_colors(&base_shapes, canvas_rect);
    let red = Color32::from_rgb(0xFF, 0x00, 0x00);
    assert!(!base_colors.contains(&red));

    // Open Ribbon Home -> Text Styles menu and hover "Bright Red".
    let text_styles_btn = find_widget_center(&h, "Text Styles").expect("Text Styles button");
    h.click_at(text_styles_btn);
    h.idle_frame();
    let style_pos = find_widget_center(&h, "Bright Red").expect("Bright Red style item");
    h.hover_at(style_pos);
    h.advance_time(0.20);
    let settled_shapes = h.frame_shapes(vec![egui::Event::PointerMoved(style_pos)]);
    let settled_colors = collect_canvas_text_colors(&settled_shapes, canvas_rect);
    let red_count = settled_colors.iter().filter(|c| **c == red).count();
    assert!(
        red_count >= 1,
        "expected selected text box to preview in red"
    );
    assert!(
        settled_colors.iter().any(|c| *c != red),
        "expected unselected text box to keep its original color"
    );
}

#[test]
fn m50_s8_hover_theme_fonts_and_slide_layout_preview_without_mutating() {
    let mut course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    course.scenes[0].slides[0].background = None;
    course.scenes[0].slides[0].master = None;
    course.fonts.push(coursecraft_course::FontFace {
        family: "Lora".to_owned(),
        style: coursecraft_course::FontStyle::Regular,
        src: "fonts/lora-regular.ttf".to_owned(),
        weight: None,
        fallback: false,
    });
    for obj in &mut course.scenes[0].slides[0].objects {
        if let ObjectKind::Text { style, runs, .. } = &mut obj.kind {
            style.font = "Open Sans".to_owned();
            for run in runs {
                run.font = None;
            }
        }
    }
    let mut master = course.scenes[0].slides[0].clone();
    master.id = "master_1".to_owned();
    master.title = "Dark Master".to_owned();
    master.background = Some(Color("#223344".to_owned()));
    master.objects.clear();
    course.masters.push(master);

    let mut h = harness_with_ribbon(course);
    let rev_before = h.editor.session.revision;
    let font_before = h.editor.session.course.theme.font.clone();
    let canvas_rect = h.central_panel_rect();

    // 1. Hover Theme Fonts item ("Inter / Lora") in Design -> Fonts menu.
    let design_tab = find_widget_center(&h, "Design").expect("Design tab");
    h.click_at(design_tab);
    h.idle_frame();
    let fonts_options = find_widget_center(&h, "Fonts options").expect("Fonts options button");
    h.click_at(fonts_options);
    h.idle_frame();
    let font_pair = find_widget_center(&h, "Inter / Lora").expect("Inter / Lora font pair entry");
    h.hover_at(font_pair);
    h.advance_time(0.20);
    h.frame(vec![egui::Event::PointerMoved(font_pair)]);
    let preview_has_lora = h
        .editor
        .ui
        .canvas_compose_cache
        .items()
        .iter()
        .any(|item| match &item.visual {
            coursecraft_render::Visual::Text { runs, .. } => {
                runs.iter().any(|r| r.font.as_deref() == Some("Lora"))
            }
            _ => false,
        });
    assert!(
        preview_has_lora,
        "hovering Inter / Lora should compose canvas text items with Lora"
    );
    assert_eq!(h.editor.session.course.theme.font, font_before);
    assert_eq!(h.editor.session.revision, rev_before);
    assert!(h.editor.session.undo_names().is_empty());

    // Close menu and hover Slide Layout (Master) in Slide inspector.
    h.click_at(canvas_rect.center());
    h.editor.selection.set_many(Vec::<String>::new());
    h.idle_frame();

    let master_label = h.find_text("Master").expect("Master label");
    let master_row = egui::Rect::from_min_max(
        egui::pos2(master_label.x, master_label.y - 18.0),
        egui::pos2(h.screen_rect.max.x, master_label.y + 18.0),
    );
    let master_combo = h.find_text_in("None", master_row).expect("Master combo");
    h.click_at(master_combo);
    h.idle_frame();
    let dark_master_pos = h
        .find_text("Dark Master")
        .or_else(|| find_widget_center(&h, "Dark Master"))
        .expect("Dark Master option");
    h.hover_at(dark_master_pos);
    h.advance_time(0.20);
    let layout_shapes = h.frame_shapes(vec![egui::Event::PointerMoved(dark_master_pos)]);
    let layout_fills = collect_rect_fills(&layout_shapes, canvas_rect);
    let master_bg = Color32::from_rgb(0x22, 0x33, 0x44);
    assert!(
        layout_fills.contains(&master_bg),
        "expected hovered master background {master_bg:?} in canvas fills"
    );
    assert_eq!(h.editor.session.revision, rev_before);
    assert!(h.editor.session.undo_names().is_empty());
}

#[test]
fn m50_s8_hover_slide_layout_works_in_docked_mode() {
    let mut course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    course.theme.background = Color("#FFFFFF".to_owned());
    course.scenes[0].slides[0].background = None;
    course.scenes[0].slides[0].master = None;
    let mut master = course.scenes[0].slides[0].clone();
    master.id = "master_dock".to_owned();
    master.title = "Docked Master".to_owned();
    master.background = Some(Color("#223344".to_owned()));
    master.objects.clear();
    course.masters.push(master);

    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        docked: true,
        workspace: None,
        collapsed: crate::dock::CollapsedEdges::default(),
        quick_access: Vec::new(),
        ..crate::dock::LayoutPrefs::default()
    });
    h.editor.selection.set_many(Vec::<String>::new());
    h.idle_frame();
    // Activate the Slide inspector tab in the docked Inspector group.
    if let Some(slide_tab) = h.find_text("Slide") {
        h.click_at(slide_tab);
    }
    h.idle_frame();

    let canvas_rect = h
        .editor
        .ui
        .dock
        .rect(crate::dock::Panel::Canvas)
        .expect("docked canvas rect");
    let base_shapes = h.frame_shapes(Vec::new());
    let base_fills = collect_rect_fills(&base_shapes, canvas_rect);
    let master_bg = Color32::from_rgb(0x22, 0x33, 0x44);
    assert!(!base_fills.contains(&master_bg));

    let master_label = h
        .find_text("Master")
        .expect("Master label in docked Slide panel");
    let master_row = egui::Rect::from_min_max(
        egui::pos2(master_label.x, master_label.y - 18.0),
        egui::pos2(h.screen_rect.max.x, master_label.y + 18.0),
    );
    let master_combo = h.find_text_in("None", master_row).expect("Master combo");
    h.click_at(master_combo);
    h.idle_frame();
    let docked_master_pos = h
        .find_text("Docked Master")
        .or_else(|| find_widget_center(&h, "Docked Master"))
        .expect("Docked Master option");

    // First hover frame (canvas renders before docked Inspector).
    h.hover_at(docked_master_pos);
    h.advance_time(0.20);
    let layout_shapes = h.frame_shapes(vec![egui::Event::PointerMoved(docked_master_pos)]);
    let layout_fills = collect_rect_fills(&layout_shapes, canvas_rect);
    assert!(
        layout_fills.contains(&master_bg),
        "expected docked Slide Inspector hover preview {master_bg:?} in canvas fills"
    );

    // Moving pointer away clears at end_pass and restores on the repaint frame.
    let away = canvas_rect.center();
    h.frame(vec![egui::Event::PointerMoved(away)]);
    let restored_shapes = h.frame_shapes(vec![egui::Event::PointerMoved(away)]);
    let restored_fills = collect_rect_fills(&restored_shapes, canvas_rect);
    assert!(
        !restored_fills.contains(&master_bg),
        "expected canvas to restore after pointer leaves docked inspector option"
    );
}

#[test]
fn m50_s8_hover_preview_does_zero_full_course_clones() {
    let mut course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    course.scenes[0].slides[0].background = None;
    let mut h = harness_with_ribbon(course);

    let design_tab = find_widget_center(&h, "Design").expect("Design tab");
    h.click_at(design_tab);

    let lagoon_pos = find_widget_center(&h, "Lagoon").expect("Lagoon theme tile");
    h.hover_at(lagoon_pos);
    h.advance_time(0.20);
    // First settled frame composes once.
    h.frame(vec![egui::Event::PointerMoved(lagoon_pos)]);

    crate::guard_counters::reset();
    for _ in 0..10 {
        h.advance_time(0.016);
        h.frame(vec![egui::Event::PointerMoved(lagoon_pos)]);
    }
    assert_eq!(crate::guard_counters::course_copies(), 0);
    assert_eq!(crate::guard_counters::canvas_composes(), 0);
}

fn two_slide_transition_course() -> Course {
    let mut course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut s0 = course.scenes[0].slides[0].clone();
    s0.id = "s0_prev".to_owned();
    s0.title = "Prev Slide".to_owned();
    s0.background = Some(Color("#FF0000".to_owned()));
    s0.objects.clear();

    let mut s1 = course.scenes[0].slides[0].clone();
    s1.id = "s1_curr".to_owned();
    s1.title = "Curr Slide".to_owned();
    s1.background = Some(Color("#FFFFFF".to_owned()));
    s1.transition = None;
    course.scenes[0].slides = vec![s0, s1];
    course
}

fn collect_rect_bounds(shapes: &[ClippedShape], within: Rect) -> Vec<(Rect, Color32)> {
    let mut out = Vec::new();
    for cs in shapes {
        collect_shape_rect_bounds(&cs.shape, within, &mut out);
    }
    out
}

fn collect_shape_rect_bounds(shape: &Shape, within: Rect, out: &mut Vec<(Rect, Color32)>) {
    match shape {
        Shape::Rect(r) if within.intersects(r.rect) && r.fill != Color32::TRANSPARENT => {
            out.push((r.rect, r.fill));
        }
        Shape::Vec(v) => {
            for s in v {
                collect_shape_rect_bounds(s, within, out);
            }
        }
        _ => {}
    }
}

#[test]
fn m50_s9_transition_hover_plays_and_stops_on_leave() {
    let course = two_slide_transition_course();
    let mut h = harness_with_ribbon(course);
    h.editor.selection.slide = "s1_curr".to_owned();
    h.idle_frame();

    let transitions_tab = find_widget_center(&h, "Transitions").expect("Transitions tab");
    h.click_at(transitions_tab);

    let canvas_rect = h.central_panel_rect();
    let base_shapes = h.frame_shapes(Vec::new());
    let base_fills = collect_rect_fills(&base_shapes, canvas_rect);
    let prev_red = Color32::from_rgb(0xFF, 0x00, 0x00);
    assert!(!base_fills.contains(&prev_red));

    let rev_before = h.editor.session.revision;
    let push_pos = find_widget_center(&h, "Push").expect("Push transition tile");
    h.hover_at(push_pos);
    h.advance_time(0.25);
    let playing_shapes = h.frame_shapes(vec![egui::Event::PointerMoved(push_pos)]);
    let playing_fills = collect_rect_fills(&playing_shapes, canvas_rect);
    assert!(
        playing_fills.contains(&prev_red),
        "expected previous slide red {prev_red:?} during Push transition hover preview"
    );
    assert!(
        h.editor.ui.hover_preview.play_started_at().is_some(),
        "expected transition hover preview to record play_started_at"
    );
    assert_eq!(h.editor.session.revision, rev_before);
    assert!(h.editor.session.undo_names().is_empty());

    // Moving pointer away stops immediately.
    let away = canvas_rect.center();
    let restored_shapes = h.frame_shapes(vec![egui::Event::PointerMoved(away)]);
    let restored_fills = collect_rect_fills(&restored_shapes, canvas_rect);
    assert!(h.editor.ui.hover_preview.play_started_at().is_none());
    assert!(!restored_fills.contains(&prev_red));
}

fn has_translucent_mesh_in(shapes: &[ClippedShape], within: Rect) -> bool {
    shapes
        .iter()
        .any(|cs| shape_has_translucent_mesh(&cs.shape, within))
}

fn shape_has_translucent_mesh(shape: &Shape, within: Rect) -> bool {
    match shape {
        Shape::Mesh(m) => {
            m.vertices.iter().any(|v| within.contains(v.pos))
                && m.vertices
                    .iter()
                    .any(|v| v.color.a() > 0 && v.color.a() < 255)
        }
        Shape::Vec(v) => v.iter().any(|s| shape_has_translucent_mesh(s, within)),
        _ => false,
    }
}

#[test]
fn m50_s9_transition_hover_respects_reduced_motion_and_lite_profile() {
    let mut course = two_slide_transition_course();
    course.scenes[0].slides[1].objects.clear();
    let mut h = harness_with_ribbon(course);
    h.editor.selection.slide = "s1_curr".to_owned();
    h.editor
        .set_performance_mode(coursecraft_render::PerformanceMode::Standard);
    h.idle_frame();

    let transitions_tab = find_widget_center(&h, "Transitions").expect("Transitions tab");
    h.click_at(transitions_tab);

    let canvas_rect = h.central_panel_rect();
    let base_shapes = h.frame_shapes(Vec::new());
    let base_white_rect = collect_rect_bounds(&base_shapes, canvas_rect)
        .into_iter()
        .find(|(_, c)| *c == Color32::WHITE)
        .map(|(r, _)| r)
        .expect("base white slide rect");
    let prev_red = Color32::from_rgb(0xFF, 0x00, 0x00);

    let push_pos = find_widget_center(&h, "Push").expect("Push transition tile");

    // Full motion: Push shifts the white slide rect horizontally.
    h.hover_at(push_pos);
    h.advance_time(0.25);
    let full_shapes = h.frame_shapes(vec![egui::Event::PointerMoved(push_pos)]);
    let full_white_rect = collect_rect_bounds(&full_shapes, canvas_rect)
        .into_iter()
        .find(|(_, c)| *c == Color32::WHITE)
        .map(|(r, _)| r)
        .expect("shifted white slide rect in Push");
    assert!(
        (full_white_rect.min.x - base_white_rect.min.x).abs() > 1.0
            || (full_white_rect.width() - base_white_rect.width()).abs() > 1.0
            || (full_white_rect.height() - base_white_rect.height()).abs() > 1.0,
        "expected Push to shift/clip slide rect when full motion is enabled: base={base_white_rect:?}, full={full_white_rect:?}"
    );

    let assert_cross_fade = |shapes: &[ClippedShape], label: &str| {
        let rects = collect_rect_bounds(shapes, canvas_rect);
        let red_rect = rects
            .iter()
            .find(|(_, c)| *c == prev_red)
            .map(|(r, _)| *r)
            .unwrap_or_else(|| panic!("{label}: expected unshifted previous slide red rect"));
        assert!(
            (red_rect.min.x - base_white_rect.min.x).abs() < 0.5
                && (red_rect.width() - base_white_rect.width()).abs() < 0.5,
            "{label}: expected full unshifted previous slide rect (no Push slide): base={base_white_rect:?}, red={red_rect:?}"
        );
        assert!(
            !rects.iter().any(|(_, c)| *c == Color32::WHITE),
            "{label}: expected next slide to cross-fade via translucent mesh, not an opaque shifted rect"
        );
        assert!(
            has_translucent_mesh_in(shapes, base_white_rect),
            "{label}: expected translucent cross-fade mesh inside slide rect"
        );
    };

    // Leave to reset hover state, then enable reduced motion.
    let away = canvas_rect.center();
    h.frame(vec![egui::Event::PointerMoved(away)]);
    h.editor.set_reduced_motion(true);
    h.hover_at(push_pos);
    h.advance_time(0.25);
    let reduced_shapes = h.frame_shapes(vec![egui::Event::PointerMoved(push_pos)]);
    assert_cross_fade(&reduced_shapes, "reduced_motion");

    // Leave, disable reduced motion, and switch to Lite performance profile.
    h.frame(vec![egui::Event::PointerMoved(away)]);
    h.editor.set_reduced_motion(false);
    h.editor
        .set_performance_mode(coursecraft_render::PerformanceMode::Lite);
    h.hover_at(push_pos);
    h.advance_time(0.25);
    let lite_shapes = h.frame_shapes(vec![egui::Event::PointerMoved(push_pos)]);
    assert_cross_fade(&lite_shapes, "Lite profile");
}

#[test]
fn m50_s9_preference_off_disables_all_hover_previews() {
    let mut course = two_slide_transition_course();
    let template_text = Course::from_json(HELLO_COURSE)
        .expect("hello course parses")
        .scenes[0]
        .slides[0]
        .objects
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::Text { .. }))
        .expect("hello-course has a text object")
        .clone();
    let mut t1 = template_text;
    t1.id = "pref_t1".to_owned();
    course.scenes[0].slides[1].objects = vec![t1];
    course.scenes[0].slides[1].background = None;
    course.theme.background = Color("#FFFFFF".to_owned());
    course.text_styles.push(NamedTextStyle {
        id: "red_style".to_owned(),
        name: "Bright Red".to_owned(),
        style: TextStyle {
            color: Color("#FF0000".to_owned()),
            size: 28.0,
            bold: true,
            ..TextStyle::default()
        },
        paragraphs: None,
    });

    let mut h = harness_with_ribbon(course);
    h.editor.selection.slide = "s1_curr".to_owned();
    h.editor.selection.set_many(["pref_t1".to_owned()]);
    h.idle_frame();

    // Toggle "Preview choices on hover" off in Preferences and verify EditorRequest.
    h.editor.open_preferences();
    h.editor.ui.prefs.tab = crate::preferences::PrefsTab::Editing;
    h.idle_frame();
    h.idle_frame();
    let toggle_pos = h
        .find_text("Preview choices on hover")
        .expect("Preview choices on hover checkbox");
    let reqs = h.click_at_requests(toggle_pos);
    assert!(!h.editor.ui.prefs.preview_choices_on_hover);
    assert!(
        reqs.contains(&crate::EditorRequest::SetPreviewOnHover(false)),
        "expected SetPreviewOnHover(false), got {reqs:?}"
    );
    h.editor.ui.prefs.open = false;
    h.idle_frame();

    let canvas_rect = h.central_panel_rect();
    let red = Color32::from_rgb(0xFF, 0x00, 0x00);
    let lagoon_bg = Color32::from_rgb(0xF4, 0xFB, 0xFB);

    // 1. Themes hover is suppressed.
    let design_tab = find_widget_center(&h, "Design").expect("Design tab");
    h.click_at(design_tab);
    let lagoon_pos = find_widget_center(&h, "Lagoon").expect("Lagoon theme tile");
    h.hover_at(lagoon_pos);
    h.advance_time(0.25);
    let theme_shapes = h.frame_shapes(vec![egui::Event::PointerMoved(lagoon_pos)]);
    assert!(!collect_rect_fills(&theme_shapes, canvas_rect).contains(&lagoon_bg));

    // 2. Text Styles hover is suppressed.
    let home_tab = find_widget_center(&h, "Home").expect("Home tab");
    h.click_at(home_tab);
    let text_styles_btn = find_widget_center(&h, "Text Styles").expect("Text Styles button");
    h.click_at(text_styles_btn);
    h.idle_frame();
    let style_pos = find_widget_center(&h, "Bright Red").expect("Bright Red style item");
    h.hover_at(style_pos);
    h.advance_time(0.25);
    let style_shapes = h.frame_shapes(vec![egui::Event::PointerMoved(style_pos)]);
    assert!(!collect_canvas_text_colors(&style_shapes, canvas_rect).contains(&red));
    // Close the Text Styles popup before clicking the next ribbon tab.
    h.press(egui::Key::Escape, egui::Modifiers::NONE);
    h.idle_frame();

    // 3. Transitions hover is suppressed.
    let transitions_tab = find_widget_center(&h, "Transitions").expect("Transitions tab");
    h.click_at(transitions_tab);
    let push_pos = find_widget_center(&h, "Push").expect("Push transition tile");
    h.hover_at(push_pos);
    h.advance_time(0.25);
    h.frame(vec![egui::Event::PointerMoved(push_pos)]);
    assert!(h.editor.ui.hover_preview.play_started_at().is_none());

    // 4. Animations hover is suppressed (both ribbon and Animate inspector panel paths).
    let anim_tab = find_widget_center(&h, "Animations").expect("Animations tab");
    h.click_at(anim_tab);
    let fade_pos = find_widget_center(&h, "Fade in").expect("Fade in entrance tile");
    h.hover_at(fade_pos);
    h.advance_time(0.25);
    h.frame(vec![egui::Event::PointerMoved(fade_pos)]);
    assert!(!h.editor.ui.anim_preview.is_playing());

    // Direct PreviewState hover (used by the Animate inspector panel) is also suppressed.
    h.editor.ui.anim_preview.hover(
        "s1_curr",
        vec!["pref_t1".to_owned()],
        crate::anim_preview::Slot::Entrance,
        coursecraft_course::AnimEffect::new("fade"),
        500,
        coursecraft_course::Easing::default(),
        1,
    );
    assert!(!h.editor.ui.anim_preview.is_playing());
}

#[test]
fn m50_s9_prev_slide_missing_id_and_course_replace_clears_cache() {
    let course_a = two_slide_transition_course();
    let mut h = harness_with_ribbon(course_a);

    // Unknown slide id must not fall back to the last slide of the course.
    let (missing_items, missing_bg) = h.editor.ui.hover_preview.prev_slide_for_transition(
        &h.editor.session.course,
        "does_not_exist",
        h.editor.session.revision,
    );
    assert!(missing_items.is_empty());
    assert_eq!(missing_bg, &h.editor.session.course.theme.background);

    // Populate the prev-slide cache for s1_curr at revision 0 (prev bg is #FF0000).
    let (_, bg_a) = h.editor.ui.hover_preview.prev_slide_for_transition(
        &h.editor.session.course,
        "s1_curr",
        h.editor.session.revision,
    );
    assert_eq!(bg_a.0, "#FF0000");

    // Replace with a second course that also starts at revision 0 with the same slide ids
    // but a different previous-slide background (#00FF00).
    let mut course_b = two_slide_transition_course();
    course_b.scenes[0].slides[0].background = Some(Color("#00FF00".to_owned()));
    h.editor.replace_course(course_b);
    let (_, bg_b) = h.editor.ui.hover_preview.prev_slide_for_transition(
        &h.editor.session.course,
        "s1_curr",
        h.editor.session.revision,
    );
    assert_eq!(bg_b.0, "#00FF00");
}
