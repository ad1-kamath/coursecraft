//! Built-in variable values and change events (`docs/spec/triggers.md`,
//! "Built-in variables").

use coursecraft_course::{Action, BUILTINS, Course, Event, Trigger, Value, VarOp, VariableDef};

use crate::{Input, Player};

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");

fn course() -> Course {
    Course::from_json(HELLO).unwrap()
}

fn v(p: &Player<'_>, name: &str) -> Value {
    p.value(name).unwrap()
}

#[test]
fn script_after_extlang_controls_direction() {
    for (tag, rtl) in [("ar-aao-Latn", false), ("ar-x-Latn", true)] {
        let mut c = course();
        c.language = Some(tag.into());
        assert_eq!(
            v(&Player::new(&c).unwrap(), "Player.RightToLeft"),
            Value::Bool(rtl)
        );
    }
}

#[test]
fn every_builtin_has_a_value_of_its_kind() {
    let c = course();
    let mut p = Player::new(&c).unwrap();
    for started in [false, true] {
        if started {
            p.handle(&Input::Start);
        }
        for &b in BUILTINS {
            assert_eq!(p.builtin_value(b).kind(), b.kind(), "{}", b.name());
            assert_eq!(p.value(b.name()), Some(p.builtin_value(b)));
        }
    }
}

#[test]
fn position_progress_and_menu_values() {
    let mut c = course();
    c.language = Some("he".into());
    c.slide_mut("s-tabs").unwrap().hide_from_menu = true;
    let mut p = Player::new(&c).unwrap();
    assert_eq!(v(&p, "Slide.Reference"), Value::Text(String::new()));
    assert_eq!(v(&p, "Scene.Number"), Value::Number(0.0));
    p.handle(&Input::Start);
    assert_eq!(v(&p, "Course.Id"), Value::Text(c.id.clone()));
    assert_eq!(v(&p, "Course.SlidesViewed"), Value::Number(1.0));
    assert_eq!(v(&p, "Course.TotalScenes"), Value::Number(1.0));
    assert_eq!(v(&p, "Course.ScenesViewed"), Value::Number(1.0));
    assert_eq!(v(&p, "Scene.Title"), Value::Text("Main".into()));
    assert_eq!(v(&p, "Scene.TotalSlides"), Value::Number(4.0));
    assert_eq!(v(&p, "Scene.Progress"), Value::Number(25.0));
    assert_eq!(v(&p, "Slide.Id"), Value::Text("s-intro".into()));
    assert_eq!(v(&p, "Slide.Title"), Value::Text("Welcome".into()));
    assert_eq!(v(&p, "Slide.Reference"), Value::Text("1.1".into()));
    assert_eq!(v(&p, "Menu.TotalSlides"), Value::Number(3.0));
    assert_eq!(v(&p, "Menu.SlideNumber"), Value::Number(1.0));
    assert_eq!(v(&p, "Menu.Progress"), Value::Number(33.0));
    assert_eq!(v(&p, "Player.Language"), Value::Text("he".into()));
    assert_eq!(v(&p, "Player.RightToLeft"), Value::Bool(true));
    assert_eq!(v(&p, "Question.Answered"), Value::Bool(false));
    assert!(matches!(v(&p, "Quiz.MaxPoints"), Value::Number(n) if n > 0.0));
}

#[test]
fn time_spent_counts_ticks_per_course_scene_and_slide() {
    let c = course();
    let mut p = Player::new(&c).unwrap();
    p.handle(&Input::Tick { ms: 500 });
    assert_eq!(v(&p, "Course.TimeSpentMs"), Value::Number(0.0));
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 700 });
    p.handle(&Input::Tick { ms: 800 });
    assert_eq!(v(&p, "Course.TimeSpentMs"), Value::Number(1500.0));
    assert_eq!(v(&p, "Scene.TimeSpentMs"), Value::Number(1500.0));
    assert_eq!(v(&p, "Slide.TimeSpentMs"), Value::Number(1500.0));
}

#[test]
fn builtin_change_events_fire_on_change_and_clocks_once_a_second() {
    let mut c = course();
    c.variables.push(VariableDef {
        name: "seconds".into(),
        value: Value::Number(0.0),
    });
    c.slide_mut("s-intro").unwrap().triggers.push(Trigger {
        action: Action::SetVariable {
            variable: "seconds".into(),
            op: VarOp::Add,
            value: Some(Value::Number(1.0).into()),
        },
        when: Event::VariableChanges {
            variable: "Course.TimeSpentMs".into(),
        },
        condition: None,
        disabled: false,
    });
    assert!(c.is_playable(), "{:?}", c.validate());
    let mut p = Player::new(&c).unwrap();
    p.handle(&Input::Start);
    // Entering records the value; no event.
    assert_eq!(v(&p, "seconds"), Value::Number(0.0));
    for _ in 0..10 {
        p.handle(&Input::Tick { ms: 250 });
    }
    // 2500 ms: the whole-second value moved twice.
    assert_eq!(v(&p, "seconds"), Value::Number(2.0));
}
