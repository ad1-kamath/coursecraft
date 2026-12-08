//! M85 step s8: Video in a new window in the shared renderer — layout, pointer, keys, focus, access tree, and MediaDriver.

use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use coursecraft_playback::NullBackend;
use egui::{Event, Rect, Vec2, pos2, vec2};
use serde_json::json;

use crate::access::{AccessRole, build_access_tree};
use crate::compose::{Visual, compose};
use crate::focus::{ChromeButton, FocusTarget};
use crate::media_driver::MediaDriver;
use crate::view::{SlideView, ZOOM_FIT, video_window_layout, zoom_picture_rect};
use crate::{FrameOutput, PlayerFrame};

fn course() -> Course {
    let text = json!({
        "schema_version": 1, "id": "video-window", "title": "Video Window",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
            "id": "s1", "title": "One", "objects": [
                { "id": "vid", "description": "Product demo video",
                  "kind": { "type": "video", "src": "media/demo.mp4", "new_window": true },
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

fn at(slide_rect: Rect, x: f32, y: f32) -> egui::Pos2 {
    pos2(
        slide_rect.left() + x / 1280.0 * slide_rect.width(),
        slide_rect.top() + y / 720.0 * slide_rect.height(),
    )
}

#[test]
fn m85_s8_video_window_layout_fits_stage_and_rejects_empty() {
    let course = course();
    let mut player = started(&course);
    let stage = Rect::from_min_size(pos2(10.0, 20.0), vec2(1000.0, 500.0));

    // Closed -> None.
    assert_eq!(video_window_layout(&player, stage), None);

    // Open -> fitted inside ZOOM_FIT of stage, centred, with close inside video rect.
    player.handle(&Input::Click {
        object: "vid".into(),
    });
    assert_eq!(player.video_window_object(), Some("vid"));

    let layout = video_window_layout(&player, stage).expect("video window layout");
    assert!(stage.contains_rect(layout.video));
    assert!(layout.video.contains_rect(layout.close));
    assert!((layout.video.center() - stage.center()).length() < 0.01);
    assert!((layout.video.width() - 1000.0 * ZOOM_FIT).abs() < 0.01);
    assert!((layout.video.width() / layout.video.height() - 2.0).abs() < 1e-3);

    // Empty or non-finite stage -> None.
    assert_eq!(video_window_layout(&player, Rect::NOTHING), None);
    assert_eq!(
        video_window_layout(
            &player,
            Rect::from_min_size(pos2(0.0, 0.0), vec2(0.0, 100.0))
        ),
        None
    );
    assert_eq!(zoom_picture_rect(stage, 0.0, 100.0), None);

    // Clicking the video opens it in PlayerFrame; backdrop/close/escape close it while video rect stays open.
    let mut player2 = started(&course);
    let mut h = Harness::new();
    let out = h.run(&player2, Vec::new());
    let out = h.run(&player2, click_at(at(out.slide_rect, 300.0, 200.0)));
    for input in &out.inputs {
        player2.handle(input);
    }
    assert_eq!(player2.video_window_object(), Some("vid"));

    let out = h.run(&player2, Vec::new());
    let frame_layout = video_window_layout(&player2, out.slide_rect).expect("frame layout");
    assert_eq!(h.frame.video_window_close_rect(), Some(frame_layout.close));

    // Slide behind the overlay takes no clicks (clicking button area lands on backdrop).
    let out = h.run(&player2, click_at(at(out.slide_rect, 800.0, 130.0)));
    assert!(
        !out.inputs.iter().any(|i| matches!(i, Input::Click { .. })),
        "slide behind video window must not receive clicks: {:?}",
        out.inputs
    );

    // Clicking inside the video window itself does not close it.
    let out = h.run(&player2, click_at(frame_layout.video.center()));
    assert!(!out.inputs.contains(&Input::CloseVideoWindow));

    // Clicking the backdrop closes it.
    let corner = pos2(out.slide_rect.left() + 4.0, out.slide_rect.top() + 4.0);
    let out = h.run(&player2, click_at(corner));
    assert_eq!(
        out.inputs
            .iter()
            .filter(|i| **i == Input::CloseVideoWindow)
            .count(),
        1
    );

    // Clicking the close button closes it.
    let out = h.run(&player2, click_at(frame_layout.close.center()));
    assert_eq!(
        out.inputs
            .iter()
            .filter(|i| **i == Input::CloseVideoWindow)
            .count(),
        1
    );

    // Pressing Escape closes it.
    let out = h.run(&player2, vec![key(egui::Key::Escape)]);
    assert!(out.inputs.contains(&Input::CloseVideoWindow));
}

#[test]
fn m85_s8_focus_moves_to_close_and_returns_to_video_object() {
    let course = course();
    let mut player = started(&course);
    let mut h = Harness::new();

    // Initial frame: first focus target on slide is "vid".
    let _ = h.run(&player, Vec::new());
    assert!(
        h.frame
            .focus()
            .list()
            .contains(&FocusTarget::Object("vid".into()))
    );
    assert_eq!(
        h.frame.focus().focused(),
        Some(&FocusTarget::Object("vid".into()))
    );

    // Tab enters keyboard focus mode on the first target ("vid"); Enter activates it.
    let _ = h.run(&player, vec![key(egui::Key::Tab)]);
    let out = h.run(&player, vec![key(egui::Key::Enter)]);
    assert!(
        out.inputs.contains(&Input::Click {
            object: "vid".into()
        }),
        "Enter on video must emit Click: {:?}",
        out.inputs
    );
    for input in &out.inputs {
        player.handle(input);
    }
    assert_eq!(player.video_window_object(), Some("vid"));

    // Next frame traps focus on CloseVideoWindow.
    let _ = h.run(&player, Vec::new());
    assert_eq!(
        h.frame.focus().list(),
        &[FocusTarget::Chrome(ChromeButton::CloseVideoWindow)]
    );
    assert_eq!(
        h.frame.focus().focused(),
        Some(&FocusTarget::Chrome(ChromeButton::CloseVideoWindow))
    );

    // Pressing Enter on CloseVideoWindow emits CloseVideoWindow and returns focus to "vid".
    let out = h.run(&player, vec![key(egui::Key::Enter)]);
    assert!(
        out.inputs.contains(&Input::CloseVideoWindow),
        "Enter on CloseVideoWindow must emit CloseVideoWindow: {:?}",
        out.inputs
    );
    for input in &out.inputs {
        player.handle(input);
    }
    assert_eq!(player.video_window_object(), None);

    let _ = h.run(&player, Vec::new());
    assert_eq!(
        h.frame.focus().focused(),
        Some(&FocusTarget::Object("vid".into()))
    );

    // Re-open with Enter and close with Escape: focus also returns to "vid".
    let out = h.run(&player, vec![key(egui::Key::Enter)]);
    for input in &out.inputs {
        player.handle(input);
    }
    assert_eq!(player.video_window_object(), Some("vid"));
    let _ = h.run(&player, Vec::new());
    assert_eq!(
        h.frame.focus().focused(),
        Some(&FocusTarget::Chrome(ChromeButton::CloseVideoWindow))
    );
    let out = h.run(&player, vec![key(egui::Key::Escape)]);
    assert!(out.inputs.contains(&Input::CloseVideoWindow));
    for input in &out.inputs {
        player.handle(input);
    }
    let _ = h.run(&player, Vec::new());
    assert_eq!(
        h.frame.focus().focused(),
        Some(&FocusTarget::Object("vid".into()))
    );
}

#[test]
fn m85_s8_access_tree_dialog_uses_video_description_and_hides_slide() {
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
        tree.nodes.iter().any(|n| n.label == "Product demo video"),
        "video is announced by its description before activation"
    );

    player.handle(&Input::Click {
        object: "vid".into(),
    });
    let tree = build(&player);
    let dialog = tree
        .nodes
        .iter()
        .find(|n| n.role == AccessRole::Dialog)
        .expect("video window dialog");
    assert_eq!(dialog.label, "Product demo video");
    assert_eq!(dialog.key, "dialog:video:vid");

    let button = tree
        .nodes
        .iter()
        .find(|n| n.role == AccessRole::Button && n.label == "Close video")
        .expect("close video button");
    assert_eq!(
        button.target,
        Some(FocusTarget::Chrome(ChromeButton::CloseVideoWindow))
    );
    assert!(
        tree.nodes.iter().all(|n| n.label != "Other"),
        "slide objects behind the video window must not be read"
    );
}

#[test]
fn m85_s8_media_driver_hides_inline_new_window_video_and_lays_out_overlay_when_open() {
    let text = json!({
        "schema_version": 1, "id": "driver-nw", "title": "Driver",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
            "id": "s1", "title": "One", "objects": [
                { "id": "inline_vid", "kind": { "type": "video", "src": "media/inline.mp4", "new_window": false },
                  "frame": { "x": 40, "y": 40, "w": 320, "h": 180 } },
                { "id": "nw_vid", "kind": { "type": "video", "src": "media/nw.mp4", "new_window": true },
                  "frame": { "x": 400, "y": 40, "w": 400, "h": 200 } }
            ] }] }]
    })
    .to_string();
    let course = Course::from_json(&text).expect("valid course");
    let mut player = started(&course);

    let ctx = egui::Context::default();
    let mut frame = PlayerFrame::new();
    let mut view = SlideView::new();
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0))),
        ..Default::default()
    };
    let full = ctx.run_ui(raw.clone(), |ui| {
        let _ = frame.show(ui, &player, &mut view, None);
    });
    full.drop_without_applying_deltas();

    // Composed items carry the `new_window` flag accurately.
    assert!(view.last_items().iter().any(|item| matches!(
        &item.visual,
        Visual::Video {
            src,
            new_window: true,
            ..
        } if src == "media/nw.mp4"
    )));

    let backend = NullBackend::new();
    let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));

    // 1. Before opening: inline_vid is laid out on the slide, nw_vid stays hidden (None).
    driver.layout_videos_with_visibility(&player, &view, false);
    let calls = backend.recorded_calls();
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("layout_video:inline_vid:Some(")),
        "expected inline_vid laid out: {calls:?}"
    );
    assert!(
        calls.iter().any(|c| c == "layout_video:nw_vid:None"),
        "expected nw_vid hidden on slide: {calls:?}"
    );

    // 2. Open nw_vid -> inline_vid hides (None) and nw_vid lays out at video_window_layout.video.
    player.handle(&Input::Click {
        object: "nw_vid".into(),
    });
    assert_eq!(player.video_window_object(), Some("nw_vid"));
    let full = ctx.run_ui(raw.clone(), |ui| {
        let _ = frame.show(ui, &player, &mut view, None);
    });
    full.drop_without_applying_deltas();

    let before_open = backend.recorded_calls().len();
    driver.layout_videos_with_visibility(&player, &view, false);
    let open_calls = &backend.recorded_calls()[before_open..];
    let overlay_rect = video_window_layout(
        &player,
        view.last_transform().expect("transform").slide_rect(),
    )
    .expect("overlay layout")
    .video;
    let expected_overlay = format!(
        "layout_video:nw_vid:Some([{:?}, {:?}, {:?}, {:?}])",
        overlay_rect.left(),
        overlay_rect.top(),
        overlay_rect.width(),
        overlay_rect.height()
    );
    assert!(
        open_calls
            .iter()
            .any(|c| c == "layout_video:inline_vid:None"),
        "expected inline_vid hidden while video window open: {open_calls:?}"
    );
    assert!(
        open_calls.iter().any(|c| c == &expected_overlay),
        "expected nw_vid laid out at {expected_overlay}: {open_calls:?}"
    );

    // 3. Close nw_vid -> nw_vid hides (None) and inline_vid returns to the slide.
    player.handle(&Input::CloseVideoWindow);
    let full = ctx.run_ui(raw, |ui| {
        let _ = frame.show(ui, &player, &mut view, None);
    });
    full.drop_without_applying_deltas();

    let before_close = backend.recorded_calls().len();
    driver.layout_videos_with_visibility(&player, &view, false);
    let close_calls = &backend.recorded_calls()[before_close..];
    assert!(
        close_calls.iter().any(|c| c == "layout_video:nw_vid:None"),
        "expected nw_vid hidden after close: {close_calls:?}"
    );
    assert!(
        close_calls
            .iter()
            .any(|c| c.starts_with("layout_video:inline_vid:Some(")),
        "expected inline_vid restored after close: {close_calls:?}"
    );
}
