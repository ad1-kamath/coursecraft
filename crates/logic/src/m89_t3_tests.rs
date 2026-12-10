//! M89 T3: a cap on the actions one input may run, beside the event cap.

use coursecraft_course::{Action, Course, Event, Trigger, Value, VarOp, VariableDef};

use crate::{Effect, Input, MAX_ACTIONS_PER_INPUT, MAX_EVENTS_PER_INPUT, Player};

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");

fn adder() -> Action {
    Action::SetVariable {
        variable: "x".into(),
        op: VarOp::Add,
        value: Some(Value::Number(1.0).into()),
    }
}

/// Many triggers on one event, each re-arming the loop: few events, many actions.
fn wide_loop(width: usize) -> Course {
    let mut c = Course::from_json(HELLO).unwrap();
    c.variables.push(VariableDef {
        name: "x".into(),
        value: Value::Number(0.0),
    });
    let slide = c.slide_mut("s-intro").unwrap();
    for _ in 0..width {
        slide.triggers.push(Trigger {
            action: adder(),
            when: Event::VariableChanges {
                variable: "x".into(),
            },
            condition: None,
            disabled: false,
        });
    }
    slide.triggers.push(Trigger {
        action: adder(),
        when: Event::TimelineStarts { layer: None },
        condition: None,
        disabled: false,
    });
    c
}

#[test]
fn a_wide_trigger_loop_is_stopped_by_the_action_cap() {
    let c = wide_loop(64);
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    let changes = fx
        .iter()
        .filter(|e| matches!(e, Effect::VariableChanged { .. }))
        .count();
    assert!(
        changes <= MAX_ACTIONS_PER_INPUT,
        "{changes} actions ran for one input"
    );
    assert!(fx.iter().any(
        |e| matches!(e, Effect::Warning { message } if message.contains("actions from one input"))
    ));
    const { assert!(MAX_ACTIONS_PER_INPUT > MAX_EVENTS_PER_INPUT) };
    // The player is usable afterwards, with a fresh budget.
    let again = p.handle(&Input::Tick { ms: 1000 });
    assert!(!again.iter().any(
        |e| matches!(e, Effect::Warning { message } if message.contains("actions from one input"))
    ));
}
