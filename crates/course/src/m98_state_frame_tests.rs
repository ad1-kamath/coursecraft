use crate::{Course, Rect, StateDef};

#[test]
fn m98_m15_resize_below_one_px_and_back_keeps_hover_frame() {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course");
    let slide = &mut course.scenes[0].slides[0];
    let mut btn = slide.objects[0].clone();
    btn.id = "btn".into();
    btn.frame = Rect {
        x: 100.0,
        y: 100.0,
        w: 200.0,
        h: 50.0,
    };
    btn.states = vec![StateDef {
        name: "hover".into(),
        frame: Some(Rect {
            x: 90.0,
            y: 95.0,
            w: 220.0,
            h: 60.0,
        }),
        ..Default::default()
    }];

    btn.set_frame_moving_states(Rect {
        x: 100.0,
        y: 100.0,
        w: 0.5,
        h: 50.0,
    });
    let hover_w = btn.states[0].frame.expect("hover frame").w;
    assert!((hover_w - 1.1).abs() < 0.01, "expected ~1.1, got {hover_w}");

    btn.set_frame_moving_states(Rect {
        x: 100.0,
        y: 100.0,
        w: 200.0,
        h: 50.0,
    });
    let restored_w = btn.states[0].frame.expect("hover frame").w;
    assert!(
        (restored_w - 220.0).abs() < 0.01,
        "expected ~220.0, got {restored_w}"
    );

    btn.set_frame_moving_states(Rect {
        x: 100.0,
        y: 100.0,
        w: 1e-30,
        h: 50.0,
    });
    let tiny_w = btn.states[0].frame.expect("hover frame").w;
    assert!((tiny_w - 1.1).abs() < 0.01, "expected ~1.1, got {tiny_w}");

    btn.set_frame_moving_states(Rect {
        x: 100.0,
        y: 100.0,
        w: 200.0,
        h: 50.0,
    });
    let restored_tiny_w = btn.states[0].frame.expect("hover frame").w;
    assert!(
        (restored_tiny_w - 220.0).abs() < 0.01,
        "expected ~220.0 after 1e-30 resize, got {restored_tiny_w}"
    );

    slide.objects.push(btn);
}
