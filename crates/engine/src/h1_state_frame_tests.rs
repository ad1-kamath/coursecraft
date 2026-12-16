use crate::Session;
use coursecraft_course::{Object, Rect};
use serde_json::{Value, json};

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

fn run(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(command, &params)
        .unwrap_or_else(|e| panic!("{command}: {e}"))
}

fn add(s: &mut Session, id: &str, frame: Rect) {
    run(
        s,
        "object.add",
        json!({"slide":"slide1","id":id,"kind":{"type":"button","label":id},"frame":frame}),
    );
}

fn setup() -> Session {
    let mut s = Session::blank("Frames");
    add(&mut s, "btn", rect(100., 300., 200., 60.));
    run(
        &mut s,
        "object.add_state",
        json!({"slide":"slide1","object":"btn","state":{"name":"hover","frame":rect(110.,290.,220.,76.)}}),
    );
    assert_hover(&s, "btn", rect(110., 290., 220., 76.));
    s
}

fn object<'a>(s: &'a Session, id: &str) -> &'a Object {
    s.course.slide("slide1").unwrap().object(id).unwrap().0
}

fn assert_hover(s: &Session, id: &str, expected: Rect) {
    assert_eq!(object(s, id).resolved_frame("hover"), expected);
}

#[test]
fn duplicate_offsets_hover() {
    let mut s = setup();
    let result = run(
        &mut s,
        "object.duplicate",
        json!({"slide":"slide1","object":"btn"}),
    );
    assert_hover(
        &s,
        result["id"].as_str().unwrap(),
        rect(130., 310., 220., 76.),
    );
    assert_hover(&s, "btn", rect(110., 290., 220., 76.));
}

#[test]
fn paste_offsets_hover() {
    let mut s = setup();
    let source = object(&s, "btn").clone();
    let result = run(
        &mut s,
        "object.paste",
        json!({"slide":"slide1","objects":[source],"offset":35}),
    );
    assert_hover(
        &s,
        result["id"].as_str().unwrap(),
        rect(145., 325., 220., 76.),
    );
}

fn set_frame(frame: Rect) -> Value {
    json!({"slide":"slide1","object":"btn","frame":frame})
}

#[test]
fn move_and_undo_restore_both_frames() {
    let mut s = setup();
    let before = s.course.clone();
    run(
        &mut s,
        "object.set_frame",
        set_frame(rect(900., 600., 200., 60.)),
    );
    assert_hover(&s, "btn", rect(910., 590., 220., 76.));
    s.undo().unwrap();
    assert_eq!(s.course, before);
}

#[test]
fn resize_scales_hover_around_normal_origin() {
    let mut s = setup();
    run(
        &mut s,
        "object.set_frame",
        set_frame(rect(100., 300., 400., 120.)),
    );
    assert_hover(&s, "btn", rect(120., 280., 440., 152.));
}

#[test]
fn nudge_batch_moves_hover() {
    let mut s = setup();
    s.execute_batch(&[(
        "object.set_frame".into(),
        set_frame(rect(99., 300., 200., 60.)),
    )])
    .unwrap();
    assert_hover(&s, "btn", rect(109., 290., 220., 76.));
}

#[test]
fn align_moves_hover() {
    let mut s = setup();
    run(
        &mut s,
        "object.align",
        json!({"slide":"slide1","objects":["btn"],"edge":"left","to":"slide"}),
    );
    assert_hover(&s, "btn", rect(10., 290., 220., 76.));
}

#[test]
fn distribute_moves_hover() {
    let mut s = setup();
    add(&mut s, "left", rect(0., 300., 200., 60.));
    add(&mut s, "right", rect(800., 300., 200., 60.));
    run(
        &mut s,
        "object.distribute",
        json!({"slide":"slide1","objects":["left","btn","right"],"axis":"horizontal"}),
    );
    assert_hover(&s, "btn", rect(410., 290., 220., 76.));
}

#[test]
fn match_size_scales_axes_independently() {
    let mut s = setup();
    add(&mut s, "reference", rect(0., 0., 400., 30.));
    run(
        &mut s,
        "object.match_size",
        json!({"slide":"slide1","objects":["reference","btn"],"dimension":"both"}),
    );
    assert_hover(&s, "btn", rect(120., 295., 440., 38.));
}

#[test]
fn slide_resize_projects_hover_once() {
    let mut s = setup();
    run(
        &mut s,
        "course.set_slide_size",
        json!({"w":640,"h":360,"mode":"scale"}),
    );
    assert_hover(&s, "btn", rect(55., 145., 110., 38.));
}

#[test]
fn alt_drag_uses_canvas_delta() {
    let mut s = setup();
    let result = run(
        &mut s,
        "object.duplicate",
        json!({"slide":"slide1","objects":["btn"],"dx":80,"dy":-45}),
    );
    assert_hover(
        &s,
        result["id"].as_str().unwrap(),
        rect(190., 245., 220., 76.),
    );
}

#[test]
fn zero_height_path_translates_without_scaling() {
    let mut s = Session::blank("Line");
    run(
        &mut s,
        "object.add",
        json!({"slide":"slide1","id":"line",
        "kind":{"type":"path","points":[{"x":0,"y":0},{"x":1,"y":0}],"outline":{"color":"#000000","width":2}},
        "frame":rect(100.,300.,200.,0.)}),
    );
    run(
        &mut s,
        "object.add_state",
        json!({"slide":"slide1","object":"line","state":{"name":"hover","frame":rect(110.,290.,220.,76.)}}),
    );
    run(
        &mut s,
        "object.set_frame",
        json!({"slide":"slide1","object":"line","frame":rect(120.,310.,400.,60.)}),
    );
    assert_hover(&s, "line", rect(130., 300., 220., 76.));
}
