//! The right column, the bottom panel's fold, the Question tab that follows the slide,
//! the Course Map's workspace and the layer settings in Properties (docs/ui/panels.md).

use coursecraft_course::Course;
use craft_ui::docking::{Action, Node, Placement};

use crate::dock::{self, CollapseEdge, Panel};
use crate::test_harness::TestHarness;
use crate::{BottomTab, PropertiesTab};

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn sized(size: (f32, f32)) -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, size);
    h.editor.ui.dock.enabled = true;
    go_to(&mut h, "s-intro");
    h
}

fn docked() -> TestHarness {
    sized((1920.0, 1080.0))
}

fn go_to(h: &mut TestHarness, slide: &str) {
    h.editor.selection.slide = slide.into();
    h.editor.selection.layer = None;
    h.editor.selection.object = None;
    h.editor.selection.repair(&h.editor.session.course);
    settle(h);
}

fn settle(h: &mut TestHarness) {
    for _ in 0..3 {
        h.idle_frame();
    }
}

fn rect(h: &TestHarness, panel: Panel) -> egui::Rect {
    h.editor
        .ui
        .dock
        .rect(panel)
        .unwrap_or_else(|| panic!("{panel:?} is not drawn"))
}

/// Whether two panels are tabs of one docked group.
fn together(h: &TestHarness, a: Panel, b: Panel) -> bool {
    fn walk(node: &Node<Panel>, a: Panel, b: Panel) -> bool {
        match node {
            Node::Tabs { panels, .. } => panels.contains(&a) && panels.contains(&b),
            Node::Split { first, second, .. } => walk(first, a, b) || walk(second, a, b),
            _ => false,
        }
    }
    let root = &h.editor.ui.dock.workspace.layout.root;
    root.as_ref().is_some_and(|root| walk(root, a, b))
}

fn visible(h: &TestHarness, panel: Panel) -> bool {
    dock::is_visible(&h.editor, panel)
}

#[test]
fn the_right_column_is_one_group_over_the_layers_and_the_bottom_is_full_width() {
    for size in [(1366.0, 768.0), (1920.0, 1080.0)] {
        let h = sized(size);
        assert!(together(&h, Panel::Properties, Panel::Triggers));
        assert!(!together(&h, Panel::Properties, Panel::Layers));
        let (canvas, timeline) = (rect(&h, Panel::Canvas), rect(&h, Panel::Timeline));
        let (properties, layers) = (rect(&h, Panel::Properties), rect(&h, Panel::Layers));
        assert!(layers.min.y >= properties.max.y, "layers under the tabs");
        assert!(
            properties.height() > layers.height() * 1.5,
            "the tabs have most of the column: {properties:?} {layers:?}"
        );
        assert!((timeline.width() - canvas.width()).abs() < 1.0);
        assert!(timeline.max.x <= properties.min.x + 1.0);
    }
}

#[test]
fn the_triggers_tab_shows_its_count_and_keeps_its_name() {
    let mut h = docked();
    let n = dock::trigger_count(&h.editor);
    assert!(n > 0, "the slide has triggers");
    assert!(h.find_text(&format!("Triggers {n}")).is_some());
}

#[test]
fn selecting_an_object_or_editing_text_keeps_the_triggers_tab() {
    let mut h = docked();
    dock::reveal(&mut h.editor, Panel::Triggers);
    settle(&mut h);
    assert!(visible(&h, Panel::Triggers));
    let slide = h
        .editor
        .session
        .course
        .slide(&h.editor.selection.slide)
        .expect("slide");
    let object = slide.objects.first().expect("an object").clone();
    h.editor.selection.object = Some(object.id.clone());
    settle(&mut h);
    assert!(visible(&h, Panel::Triggers), "a selection changes no tab");

    let drawn = h.editor.ui.last_slide_rect.expect("slide drawn");
    let scale = drawn.width() / h.editor.session.course.slide_size.w as f32;
    let centre = egui::vec2(
        object.frame.x + object.frame.w / 2.0,
        object.frame.y + object.frame.h / 2.0,
    );
    h.double_click_at(drawn.min + centre * scale);
    settle(&mut h);
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "the title is being edited"
    );
    assert!(visible(&h, Panel::Triggers), "typing changes no tab");
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object);
}

#[test]
fn the_question_tab_follows_the_slide_without_coming_forward() {
    let mut h = docked();
    dock::reveal(&mut h.editor, Panel::Triggers);
    settle(&mut h);
    assert!(!dock::is_open(&h.editor, Panel::Question));

    go_to(&mut h, "s-quiz");
    assert!(dock::is_open(&h.editor, Panel::Question));
    assert!(visible(&h, Panel::Triggers), "the tab in front stays");
    assert!(together(&h, Panel::Question, Panel::Triggers));

    go_to(&mut h, "s-intro");
    assert!(!dock::is_open(&h.editor, Panel::Question));
    assert!(visible(&h, Panel::Triggers));
}

#[test]
fn a_question_tab_the_author_opened_or_closed_stays_that_way() {
    let mut h = docked();
    dock::request_bottom_tab(&mut h.editor, BottomTab::Question);
    settle(&mut h);
    assert!(
        visible(&h, Panel::Question),
        "opened on a slide without one"
    );
    go_to(&mut h, "s-quiz");
    go_to(&mut h, "s-intro");
    assert!(
        dock::is_open(&h.editor, Panel::Question),
        "it was asked for"
    );

    go_to(&mut h, "s-quiz");
    dock::set_open(&mut h.editor, Panel::Question, false);
    go_to(&mut h, "s-intro");
    go_to(&mut h, "s-quiz");
    assert!(!dock::is_open(&h.editor, Panel::Question), "it was closed");
}

#[test]
fn the_bottom_folds_to_one_line_and_back_with_one_click() {
    let mut h = docked();
    dock::request_bottom_tab(&mut h.editor, BottomTab::States);
    settle(&mut h);
    let canvas_before = rect(&h, Panel::Canvas);
    let tab = h
        .find_text_in("Timeline", h.screen_rect)
        .expect("the Timeline tab");
    let icon = |h: &mut TestHarness, icon: coursecraft_render::Icon| {
        h.find_texts(&icon.codepoint().to_string())
    };
    let button = icon(&mut h, coursecraft_render::Icon::CaretDown)
        .into_iter()
        .find(|pos| (pos.y - tab.y).abs() < 8.0 && canvas_before.x_range().contains(pos.x))
        .expect("the fold button is in the tab strip");
    h.click_at(button);
    settle(&mut h);
    assert!(h.editor.ui.dock.collapsed.bottom);
    let canvas_folded = rect(&h, Panel::Canvas);
    assert!(canvas_folded.height() > canvas_before.height() + 100.0);
    assert!((canvas_folded.width() - canvas_before.width()).abs() < 1.0);
    assert!(h.editor.layout_prefs().collapsed.bottom, "remembered");

    let up = icon(&mut h, coursecraft_render::Icon::CaretUp)
        .into_iter()
        .find(|pos| pos.y > canvas_folded.max.y && canvas_before.x_range().contains(pos.x))
        .expect("the button that opens it is under the canvas");
    h.click_at(up);
    settle(&mut h);
    assert!(!h.editor.ui.dock.collapsed.bottom);
    assert!(visible(&h, Panel::States), "the tab that was in front");
}

#[test]
fn an_older_saved_layout_is_reset_once() {
    let mut h = docked();
    let float = Action::Float {
        panel: Panel::Triggers,
        rect: [50.0, 50.0, 300.0, 300.0],
    };
    dock::apply(&mut h.editor, vec![float]);
    let mut prefs = h.editor.layout_prefs();
    let saved = prefs.clone();
    h.editor.set_layout_prefs(&saved);
    settle(&mut h);
    assert!(
        !h.editor.ui.dock.workspace.layout.floating.is_empty(),
        "a layout of this version is kept"
    );
    prefs.layout_generation = 2;
    h.editor.set_layout_prefs(&prefs);
    settle(&mut h);
    assert_eq!(
        h.editor.ui.dock.workspace.layout,
        dock::DockState::default().workspace.layout
    );
}

#[test]
fn the_course_map_has_its_own_workspace_and_gives_the_panels_back() {
    let mut h = docked();
    dock::apply(
        &mut h.editor,
        vec![Action::Move {
            panel: Panel::Triggers,
            anchor: Panel::Layers,
            placement: Placement::Tab { before: None },
        }],
    );
    dock::set_edge_collapsed(&mut h.editor, CollapseEdge::Left, true);
    settle(&mut h);
    let before = h.editor.ui.dock.workspace.clone();
    let collapsed = h.editor.ui.dock.collapsed.clone();
    let saved = h.editor.layout_prefs();

    h.editor.ui.story_view = true;
    settle(&mut h);
    for gone in [
        Panel::Slides,
        Panel::Timeline,
        Panel::Layers,
        Panel::Triggers,
    ] {
        assert!(!visible(&h, gone), "{gone:?} makes room for the map");
    }
    assert!(visible(&h, Panel::Properties));
    assert!(rect(&h, Panel::Canvas).width() > 1500.0);
    assert_eq!(
        h.editor.layout_prefs().workspace,
        saved.workspace,
        "the map's panels are never saved"
    );

    h.editor.ui.story_view = false;
    settle(&mut h);
    assert_eq!(h.editor.ui.dock.workspace, before);
    assert_eq!(h.editor.ui.dock.collapsed, collapsed);
}

#[test]
fn a_panel_asked_for_on_the_way_out_of_the_map_opens_in_the_authors_workspace() {
    let mut h = docked();
    h.editor.ui.story_view = true;
    settle(&mut h);
    h.editor.ui.story_view = false;
    dock::reveal(&mut h.editor, Panel::Triggers);
    settle(&mut h);
    assert!(visible(&h, Panel::Triggers));
    assert!(visible(&h, Panel::Slides));
}

#[test]
fn a_selected_layer_shows_its_settings_instead_of_the_slide_s() {
    let mut h = docked();
    let slide = h.editor.selection.slide.clone();
    let layer = h
        .editor
        .session
        .course
        .slide(&slide)
        .and_then(|s| s.layers.first())
        .expect("a layer")
        .clone();
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    settle(&mut h);
    assert!(h.find_text("Hide from navigation").is_some());

    h.editor.selection.layer = Some(layer.id.clone());
    settle(&mut h);
    assert!(h.find_text("Hide from navigation").is_none());
    let check = h.find_text("Hide other layers").expect("layer settings");
    let undo_before = h.editor.session.revision;
    h.click_at(check);
    settle(&mut h);
    let now = |h: &TestHarness| {
        h.editor
            .session
            .course
            .slide(&slide)
            .and_then(|s| s.layer(&layer.id))
            .expect("layer")
            .hide_other_layers
    };
    assert_eq!(now(&h), !layer.hide_other_layers);
    assert!(h.editor.session.revision > undo_before);
    h.editor.session.undo().expect("one step back");
    settle(&mut h);
    assert_eq!(now(&h), layer.hide_other_layers);
}

#[test]
fn a_typed_layer_name_survives_a_change_of_selection() {
    let mut h = docked();
    let slide = h.editor.selection.slide.clone();
    let layer = h
        .editor
        .session
        .course
        .slide(&slide)
        .and_then(|s| s.layers.first())
        .expect("a layer")
        .id
        .clone();
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    h.editor.selection.layer = Some(layer.clone());
    settle(&mut h);
    h.editor.ui.layers.fields.name = "Typed".to_owned();
    go_to(&mut h, "s-quiz");
    let name = h
        .editor
        .session
        .course
        .slide(&slide)
        .and_then(|s| s.layer(&layer))
        .map(|l| l.name.clone());
    assert_eq!(name.as_deref(), Some("Typed"));
}

#[test]
fn layer_chips_show_only_on_a_slide_with_layers_and_there_is_no_zoom_box() {
    let mut h = docked();
    let canvas = rect(&h, Panel::Canvas);
    assert!(h.find_text_in("Base", canvas).is_some());
    h.editor.selection.layer = Some("about".into());
    settle(&mut h);
    for control in ["Base slide", "Show", "Dim", "Hide"] {
        assert_eq!(h.find_texts(control).len(), 1, "{control} is offered once");
    }
    go_to(&mut h, "s-quiz");
    let layers = h
        .editor
        .session
        .course
        .slide("s-quiz")
        .map(|s| s.layers.clone())
        .unwrap_or_default();
    for layer in &layers {
        h.editor
            .run(
                "layer.delete",
                serde_json::json!({ "slide": "s-quiz", "layer": layer.id }),
            )
            .expect("delete layer");
    }
    settle(&mut h);
    assert!(h.find_text_in("Base slide", canvas).is_none());
    assert!(h.find_text_in("Base", canvas).is_none());
    let percent = h.find_texts("%").len();
    assert_eq!(percent, 0, "no lone percent label over the canvas");
    assert!(h.find_text_containing("Slide Layers").is_some());
}

#[test]
fn the_panels_keep_the_margin_on_both_sides() {
    for size in [(1366.0, 768.0), (1920.0, 1080.0)] {
        let mut h = sized(size);
        go_to(&mut h, "s-quiz");
        dock::request_bottom_tab(&mut h.editor, BottomTab::Question);
        settle(&mut h);
        let panel = rect(&h, Panel::Question);
        let margin = coursecraft_render::PANEL_MARGIN - 1.0;
        for label in ["Kind", "Prompt", "Choices"] {
            let (pos, _) = h
                .find_texts_clipped(label)
                .into_iter()
                .find(|(pos, _)| panel.contains(*pos))
                .unwrap_or_else(|| panic!("{label} is in the panel"));
            assert!(pos.x > panel.min.x + margin, "{label} at {pos:?}");
        }
        let trash: Vec<_> = h
            .find_texts(&coursecraft_render::Icon::Trash.codepoint().to_string())
            .into_iter()
            .filter(|pos| panel.contains(*pos))
            .collect();
        assert!(!trash.is_empty(), "delete on the answer's own row");
        for pos in trash {
            assert!(pos.x < panel.max.x - margin, "{pos:?} in {panel:?}");
        }
    }
}

fn fixed_sizes(h: &TestHarness) -> (f32, f32) {
    let width = |panel| h.editor.ui.dock.rect(panel).expect("drawn").width();
    let height = |panel| h.editor.ui.dock.rect(panel).expect("drawn").height();
    (width(Panel::Slides), height(Panel::Timeline))
}

#[test]
fn a_low_window_gives_the_slide_the_room_and_keeps_the_authors_sizes() {
    let low = egui::vec2(1366.0, 768.0);
    let tall = egui::vec2(1366.0, 1000.0);
    let mut h = docked();
    h.screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, tall);
    settle(&mut h);
    let usual = fixed_sizes(&h);
    let _ = h.editor.layout_changed();

    h.screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, low);
    settle(&mut h);
    let small = fixed_sizes(&h);
    assert!(
        small.0 < usual.0 && small.1 < usual.1,
        "{small:?} {usual:?}"
    );
    let slide = h.editor.ui.last_slide_rect.expect("slide drawn");
    assert!(slide.width() >= 560.0, "slide is {} wide", slide.width());
    assert!(
        h.editor.layout_changed().is_none(),
        "the window's change is not the author's: nothing to save"
    );

    h.screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, tall);
    settle(&mut h);
    assert_eq!(
        fixed_sizes(&h),
        usual,
        "a taller window brings the sizes back"
    );

    // The author's own height stays in both windows.
    dock::apply(
        &mut h.editor,
        vec![craft_ui::docking::Action::ResizeSplit {
            path: vec![true, false],
            size: craft_ui::layout::SplitSize::FixedSecond(260.0),
        }],
    );
    settle(&mut h);
    let own = fixed_sizes(&h).1;
    assert!(own > usual.1);
    h.screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, low);
    settle(&mut h);
    assert_eq!(fixed_sizes(&h).1, own, "a size set by hand stays");
}

/// Whether the canvas paints the veil that fades what lies off the slide.
fn veiled(h: &mut TestHarness) -> bool {
    fn has(shape: &egui::Shape, veil: egui::Color32) -> bool {
        match shape {
            egui::Shape::Rect(rect) => rect.fill == veil,
            egui::Shape::Vec(shapes) => shapes.iter().any(|s| has(s, veil)),
            _ => false,
        }
    }
    let veil = coursecraft_render::palette(&h.ctx)
        .canvas
        .gamma_multiply(0.75);
    let raw = h.next_raw_input(Vec::new());
    let output = h.ctx.run_ui(raw, |ui| {
        let _ = h.editor.show(ui);
    });
    let shapes = output.shapes.clone();
    output.drop_without_applying_deltas();
    shapes.iter().any(|clipped| has(&clipped.shape, veil))
}

#[test]
fn what_lies_off_the_slide_is_faded_and_can_still_be_dragged() {
    let mut h = docked();
    settle(&mut h);
    assert!(!veiled(&mut h), "nothing lies off this slide");
    let slide = h.editor.selection.slide.clone();
    let object = h
        .editor
        .session
        .course
        .slide(&slide)
        .expect("slide")
        .objects[0]
        .clone();
    h.editor
        .run(
            "object.set_frame",
            serde_json::json!({
                "slide": slide, "object": object.id,
                "frame": { "x": -100.0, "y": 200.0, "w": 200.0, "h": 100.0 }
            }),
        )
        .expect("move");
    settle(&mut h);
    assert!(veiled(&mut h), "{:?}", h.editor.ui.work_area_bounds);

    let drawn = h.editor.ui.last_slide_rect.expect("slide drawn");
    let scale = drawn.width() / h.editor.session.course.slide_size.w as f32;
    let outside = drawn.min + egui::vec2(-20.0, 250.0) * scale;
    h.drag_by(
        outside,
        egui::vec2(0.0, 100.0 * scale),
        5,
        egui::Modifiers::NONE,
    );
    settle(&mut h);
    let moved = h.editor.session.course.slide(&slide).expect("slide");
    let (moved, _) = moved.object(&object.id).expect("object");
    assert!(
        moved.frame.y > 250.0,
        "dragged from outside: {:?}",
        moved.frame
    );
    assert_eq!(
        h.editor.selection.object.as_deref(),
        Some(object.id.as_str())
    );

    h.editor.set_show_off_slide_objects(false);
    settle(&mut h);
    assert!(!veiled(&mut h), "the View option hides them as before");
}

#[test]
fn a_trigger_sentence_never_shows_a_path_id() {
    let h = docked();
    let mut slide = h
        .editor
        .session
        .course
        .slide(&h.editor.selection.slide)
        .expect("slide")
        .clone();
    let object = slide.objects[0].id.clone();
    let path = |id: &str| -> coursecraft_course::MotionPath {
        serde_json::from_value(serde_json::json!({
            "id": id, "points": [{ "x": 0.0, "y": 0.0 }, { "x": 50.0, "y": 0.0 }]
        }))
        .expect("path")
    };
    let sentence = |slide: &coursecraft_course::Slide, id: &str| {
        crate::triggers::describe_action(
            &coursecraft_course::Action::MoveOnPath {
                object: object.clone(),
                path: id.into(),
            },
            slide,
        )
    };
    slide.objects[0].motion_paths = vec![path("p_a")];
    assert!(sentence(&slide, "p_a").ends_with(" along a motion path"));
    slide.objects[0].motion_paths.push(path("p_b"));
    assert!(sentence(&slide, "p_b").ends_with(" along motion path 2"));
    assert!(sentence(&slide, "gone").ends_with(" along a motion path"));
}
