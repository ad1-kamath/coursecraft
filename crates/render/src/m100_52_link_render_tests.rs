//! M100 s5: Link and Visited link slots colour text link runs in the renderer.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{Color, Course, Link};
use coursecraft_logic::{Input, Player};
use egui::Color32;
use serde_json::{Value as Json, json};

use crate::{Hit, Visual, compose, parse_color};

fn hex(value: &str) -> Color32 {
    parse_color(&Color(value.to_owned())).expect("valid test colour")
}

fn link_course(theme: Json) -> Course {
    let doc = json!({
        "schema_version": 1,
        "id": "link-render",
        "title": "Link Render",
        "theme": theme,
        "scenes": [{
            "id": "scene",
            "title": "Scene",
            "slides": [{
                "id": "slide",
                "title": "Slide",
                "objects": [{
                    "id": "linked",
                    "kind": {
                        "type": "text",
                        "text": "plain first fixed second",
                        "style": { "size": 20, "color": "#1F1F1F" },
                        "runs": [
                            { "text": "plain " },
                            {
                                "text": "first",
                                "link": { "type": "url", "url": "https://one.test" }
                            },
                            {
                                "text": "fixed",
                                "color": "#FF0000",
                                "link": { "type": "url", "url": "https://fixed.test" }
                            },
                            {
                                "text": " second",
                                "link": { "type": "url", "url": "https://two.test" }
                            }
                        ]
                    },
                    "frame": { "x": 40, "y": 40, "w": 500, "h": 80 }
                }]
            }]
        }]
    });
    Course::from_json(&doc.to_string()).expect("course parses")
}

fn run_colors_for(player: &Player<'_>, id: &str) -> Vec<(String, Color32)> {
    let items = compose(player);
    let item = items
        .iter()
        .find(|item| matches!(&item.hit, Hit::Object(object) if object == id))
        .expect("text item");
    let Visual::Text { runs, .. } = &item.visual else {
        panic!("expected text visual, got {:?}", item.visual);
    };
    runs.iter()
        .map(|run| (run.text.clone(), run.color))
        .collect()
}

fn click_link(player: &mut Player<'_>, url: &str) -> Vec<coursecraft_logic::Effect> {
    player.handle(&Input::LinkClicked {
        object: "linked".into(),
        link: Link::Url { url: url.into() },
    })
}

#[test]
fn m100_52_link_and_visited_link_slot_rendering() {
    let course = link_course(json!({
        "accent": "#2F6FEB",
        "background": "#FFFFFF",
        "text": "#1F1F1F",
        "link": "#0A7F3F",
        "visited_link": "#A020F0"
    }));
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let colors = run_colors_for(&player, "linked");
    assert_eq!(
        colors,
        vec![
            ("plain ".into(), hex("#1F1F1F")),
            ("first".into(), hex("#0A7F3F")),
            ("fixed".into(), hex("#FF0000")),
            (" second".into(), hex("#0A7F3F")),
        ]
    );

    let effects = click_link(&mut player, "https://one.test");
    assert!(
        effects.iter().any(|e| matches!(
            e,
            coursecraft_logic::Effect::OpenUrl { url } if url == "https://one.test"
        )),
        "{effects:?}"
    );
    let colors = run_colors_for(&player, "linked");
    assert_eq!(
        colors,
        vec![
            ("plain ".into(), hex("#1F1F1F")),
            ("first".into(), hex("#A020F0")),
            ("fixed".into(), hex("#FF0000")),
            (" second".into(), hex("#0A7F3F")),
        ],
        "the opened link uses the visited slot, the other link and fixed colour do not change"
    );

    // Without the visited slot, a clicked link keeps the link colour.
    let no_visited = link_course(json!({
        "accent": "#2F6FEB",
        "background": "#FFFFFF",
        "text": "#1F1F1F",
        "link": "#0A7F3F"
    }));
    let mut player = Player::new(&no_visited).expect("player");
    player.handle(&Input::Start);
    click_link(&mut player, "https://one.test");
    assert_eq!(
        run_colors_for(&player, "linked")[1].1,
        hex("#0A7F3F"),
        "unset visited link never changes colour"
    );

    // Without the link slot, links keep today's colour (the theme accent).
    let default_link = link_course(json!({
        "accent": "#123456",
        "background": "#FFFFFF",
        "text": "#1F1F1F"
    }));
    let mut player = Player::new(&default_link).expect("player");
    player.handle(&Input::Start);
    assert_eq!(
        run_colors_for(&player, "linked")[1].1,
        hex("#123456"),
        "unset link falls back to the accent"
    );
    click_link(&mut player, "https://one.test");
    assert_eq!(
        run_colors_for(&player, "linked")[1].1,
        hex("#123456"),
        "an unset visited slot never changes links"
    );
}
