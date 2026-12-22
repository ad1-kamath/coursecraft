use coursecraft_course::{Course, Severity};

fn bank_course(draw_player: serde_json::Value) -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "hunt-bank",
        "title": "Hunt Bank",
        "slide_size": { "w": 800, "h": 600 },
        "player": { "show_submit": true, "show_nav": false },
        "scenes": [{
            "id": "sc", "title": "Scene",
            "slides": [
                {
                    "id": "draw", "title": "Draw", "duration_ms": 1000,
                    "draw": { "bank": "bank1", "count": 1 },
                    "player": draw_player
                },
                { "id": "res", "title": "Results", "duration_ms": 1000 }
            ]
        }],
        "banks": [{
            "id": "bank1", "title": "Bank",
            "slides": [{
                "id": "bq", "title": "Bank Q", "duration_ms": 5000,
                "objects": [],
                "question": {
                    "kind": "multiple_choice", "prompt": "Pick",
                    "choices": [
                        { "id": "a", "text": "A", "correct": true },
                        { "id": "b", "text": "B" }
                    ],
                    "points": 10, "attempts": 1
                }
            }]
        }]
    }))
    .expect("course")
}

#[test]
#[ignore = "M108 Part B b2: break-it hunt finding C7"]
fn hunt0191_c_bank_warns_about_missing_submit_when_draw_slide_hides_bar_submit() {
    let c = bank_course(serde_json::json!({ "show_submit": false }));
    let errors: Vec<_> = c
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    // In the player the draw slide's show_submit: false wins, so the bank
    // question has no way to be graded at all; validation must warn.
    let warnings: Vec<String> = c
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Warning)
        .map(|i| i.message)
        .collect();
    assert!(
        warnings
            .iter()
            .any(|m| m.contains("submit_question") || m.contains("never be graded")),
        "validation said nothing about a bank question the draw slide makes ungradable: {warnings:?}"
    );
}

#[test]
#[ignore = "M108 Part B b2: break-it hunt finding C7"]
fn hunt0191_c_bank_no_false_warning_when_draw_slide_shows_bar_submit() {
    let mut c = bank_course(serde_json::json!({ "show_submit": true }));
    c.player.show_submit = false;
    let errors: Vec<_> = c
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    let warnings: Vec<String> = c
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Warning)
        .map(|i| i.message)
        .collect();
    assert!(
        !warnings
            .iter()
            .any(|m| m.contains("submit_question") || m.contains("never be graded")),
        "validation warns about a bank question the draw slide's bar Submit grades: {warnings:?}"
    );
}
