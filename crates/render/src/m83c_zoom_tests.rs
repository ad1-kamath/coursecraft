//! Zoom picture in the shared renderer: layout, pointer, keys, focus and the access tree.

use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use egui::{Event, Rect, Vec2, pos2, vec2};
use serde_json::json;

use crate::access::{AccessRole, build_access_tree};
use crate::compose::compose;
use crate::focus::{ChromeButton, FocusManager, FocusTarget};
use crate::view::{SlideView, ZOOM_FIT, zoom_layout, zoom_picture_rect};
use crate::{FrameOutput, PlayerFrame};

fn course() -> Course {
    let text = json!({
        "schema_version": 1, "id": "zoom", "title": "Zoom",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
            "id": "s1", "title": "One", "objects": [
                { "id": "cat", "kind": { "type": "image", "src": "media/cat.png",
                  "alt": "A sleepy cat", "zoomable": true },
                  "frame": { "x": 100, "y": 100, "w": 400, "h": 200 } },
                { "id": "btn", "kind": { "type": "button", "label": "Other" },
                  "frame": { "x": 700, "y": 100, "w": 200, "h": 60 } }
            ] }] }]
    })
    .to_string();
    Course::from_json(&text).expect("valid course")
}

fn started(course: &Course) -> Player<'_> {
    let mut player = Player::new(course).expect("player");
    player.handle(&Input::Start);
    player
}

struct Harness {
    ctx: egui::Context,
    frame: PlayerFrame,
    view: SlideView,
    size: Vec2,
    time: f64,
    last_shapes: Vec<egui::epaint::ClippedShape>,
}

impl Harness {
    fn new() -> Self {
        let ctx = egui::Context::default();
        crate::install_fonts(&ctx);
        Self {
            ctx,
            frame: PlayerFrame::new(),
            view: SlideView::new(),
            size: vec2(1280.0, 800.0),
            time: 0.0,
            last_shapes: Vec::new(),
        }
    }

    fn run(&mut self, player: &Player<'_>, events: Vec<Event>) -> FrameOutput {
        self.time += 0.1;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut output = FrameOutput::default();
        let (frame, view) = (&mut self.frame, &mut self.view);
        let full = self.ctx.run_ui(raw, |ui| {
            output = frame.show(ui, player, view, None);
        });
        self.last_shapes = full.shapes.clone();
        full.drop_without_applying_deltas();
        output
    }
}

fn click_at(pos: egui::Pos2) -> Vec<Event> {
    let button = |pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    vec![Event::PointerMoved(pos), button(true), button(false)]
}

fn key(key: egui::Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    }
}

/// Screen position of a slide point, from the rect the frame painted the slide into.
fn at(slide_rect: Rect, x: f32, y: f32) -> egui::Pos2 {
    pos2(
        slide_rect.left() + x / 1280.0 * slide_rect.width(),
        slide_rect.top() + y / 720.0 * slide_rect.height(),
    )
}

#[test]
fn the_picture_fits_ninety_percent_of_the_stage_and_keeps_its_shape() {
    let stage = Rect::from_min_size(pos2(10.0, 20.0), vec2(1000.0, 500.0));
    // A wide picture is limited by the stage width, a tall one by its height.
    let wide = zoom_picture_rect(stage, 400.0, 100.0).expect("wide");
    assert!((wide.width() - 1000.0 * ZOOM_FIT).abs() < 0.01, "{wide:?}");
    assert!((wide.width() / wide.height() - 4.0).abs() < 1e-3);
    let tall = zoom_picture_rect(stage, 100.0, 400.0).expect("tall");
    assert!((tall.height() - 500.0 * ZOOM_FIT).abs() < 0.01, "{tall:?}");
    assert!((tall.width() / tall.height() - 0.25).abs() < 1e-3);
    for r in [wide, tall] {
        assert!(stage.contains_rect(r));
        assert!((r.center() - stage.center()).length() < 0.01, "centred");
    }
    // A small picture is enlarged, not left small.
    let small = zoom_picture_rect(stage, 20.0, 10.0).expect("small");
    assert!(small.width() > 800.0);
}

#[test]
fn hostile_sizes_give_no_layout() {
    let stage = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0));
    for (w, h) in [
        (0.0, 10.0),
        (10.0, 0.0),
        (-5.0, 10.0),
        (f32::NAN, 10.0),
        (10.0, f32::INFINITY),
    ] {
        assert_eq!(zoom_picture_rect(stage, w, h), None, "{w} x {h}");
    }
    assert_eq!(zoom_picture_rect(Rect::NOTHING, 10.0, 10.0), None);
    assert_eq!(
        zoom_picture_rect(
            Rect::from_min_size(pos2(0.0, 0.0), vec2(0.0, 50.0)),
            10.0,
            10.0
        ),
        None
    );
}

#[test]
fn clicking_the_picture_in_the_frame_opens_it_and_paints_the_backdrop() {
    let course = course();
    let mut player = started(&course);
    let mut h = Harness::new();
    let out = h.run(&player, Vec::new());
    let click = click_at(at(out.slide_rect, 300.0, 200.0));
    let out = h.run(&player, click);
    let clicks: Vec<&Input> = out
        .inputs
        .iter()
        .filter(|i| matches!(i, Input::Click { .. }))
        .collect();
    assert_eq!(
        clicks,
        vec![&Input::Click {
            object: "cat".into()
        }]
    );
    for input in &out.inputs {
        player.handle(input);
    }
    assert_eq!(player.zoomed_object(), Some("cat"));

    let before = h.last_shapes.len();
    let out = h.run(&player, Vec::new());
    assert!(h.last_shapes.len() >= before, "overlay adds shapes");
    let backdrop = h.last_shapes.iter().any(|clipped| {
        matches!(&clipped.shape, egui::Shape::Rect(r)
            if r.fill.a() == 184 && r.fill.r() == 0 && r.rect.contains_rect(out.slide_rect.shrink(1.0)))
    });
    assert!(backdrop, "a dim backdrop covers the slide");
    let close = h.frame.zoom_close_rect().expect("close button");
    let layout = zoom_layout(&player, out.slide_rect).expect("layout");
    assert_eq!(close, layout.close);
    assert!(
        layout.picture.contains_rect(close),
        "close sits on the picture"
    );
    assert!(
        (layout.picture.width() - out.slide_rect.width() * ZOOM_FIT).abs() < 1.0,
        "a 2:1 picture on a 16:9 stage is width limited"
    );
}

#[test]
fn close_button_backdrop_and_escape_close_but_the_picture_does_not() {
    let course = course();
    let mut player = started(&course);
    player.handle(&Input::Click {
        object: "cat".into(),
    });
    assert!(player.zoomed_object().is_some());
    let mut h = Harness::new();
    let out = h.run(&player, Vec::new());
    let layout = zoom_layout(&player, out.slide_rect).expect("layout");

    // A click on the picture itself does nothing.
    let out = h.run(&player, click_at(layout.picture.center()));
    assert!(!out.inputs.contains(&Input::CloseZoom), "{:?}", out.inputs);

    // A click on the backdrop closes.
    let corner = pos2(out.slide_rect.left() + 4.0, out.slide_rect.top() + 4.0);
    assert!(!layout.picture.contains(corner));
    let out = h.run(&player, click_at(corner));
    assert_eq!(
        out.inputs
            .iter()
            .filter(|i| **i == Input::CloseZoom)
            .count(),
        1,
        "{:?}",
        out.inputs
    );

    // The close button closes (once).
    let out = h.run(&player, click_at(layout.close.center()));
    assert_eq!(
        out.inputs
            .iter()
            .filter(|i| **i == Input::CloseZoom)
            .count(),
        1,
        "{:?}",
        out.inputs
    );

    // Escape closes.
    let out = h.run(&player, vec![key(egui::Key::Escape)]);
    assert!(out.inputs.contains(&Input::CloseZoom), "{:?}", out.inputs);
}

#[test]
fn the_slide_takes_no_pointer_events_while_the_picture_is_enlarged() {
    let course = course();
    let mut player = started(&course);
    player.handle(&Input::Click {
        object: "cat".into(),
    });
    let mut h = Harness::new();
    let out = h.run(&player, Vec::new());
    // The button is outside the picture, so this lands on the backdrop.
    let out = h.run(&player, click_at(at(out.slide_rect, 800.0, 130.0)));
    assert!(
        !out.inputs.iter().any(|i| matches!(i, Input::Click { .. })),
        "{:?}",
        out.inputs
    );
}

#[test]
fn focus_is_trapped_on_the_close_button_and_returns_to_the_picture() {
    let course = course();
    let mut player = started(&course);
    let mut focus = FocusManager::new();
    focus.rebuild(&player, false, false, false);
    assert!(
        focus.list().contains(&FocusTarget::Object("cat".into())),
        "a focus stop"
    );
    player.handle(&Input::Click {
        object: "cat".into(),
    });
    focus.rebuild(&player, false, false, false);
    assert_eq!(
        focus.list(),
        &[FocusTarget::Chrome(ChromeButton::CloseZoom)]
    );
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Chrome(ChromeButton::CloseZoom))
    );
    player.handle(&Input::CloseZoom);
    focus.rebuild(&player, false, false, false);
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("cat".into())));
}

#[test]
fn the_access_tree_announces_a_dialog_named_by_the_alt_text() {
    let course = course();
    let mut player = started(&course);
    let build = |player: &Player<'_>| {
        let mut frame = PlayerFrame::new();
        let drawer = frame.drawer_open();
        frame.focus_mut().rebuild(player, true, true, drawer);
        build_access_tree(player, &frame, &compose(player), true, true)
    };
    let tree = build(&player);
    assert!(tree.nodes.iter().all(|n| n.role != AccessRole::Dialog));
    assert!(
        tree.nodes.iter().any(|n| n.label == "A sleepy cat"),
        "the picture is read with its alt text, and can be pressed"
    );
    player.handle(&Input::Click {
        object: "cat".into(),
    });
    let tree = build(&player);
    let dialog = tree
        .nodes
        .iter()
        .find(|n| n.role == AccessRole::Dialog)
        .expect("zoom dialog");
    assert_eq!(dialog.label, "A sleepy cat");
    let button = tree
        .nodes
        .iter()
        .find(|n| n.role == AccessRole::Button && n.label == "Close picture")
        .expect("close button");
    assert_eq!(
        button.target,
        Some(FocusTarget::Chrome(ChromeButton::CloseZoom))
    );
    assert!(
        tree.nodes.iter().all(|n| n.label != "Other"),
        "the slide behind the picture is not read"
    );
}
