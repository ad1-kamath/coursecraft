//! M100 s5: visited links live in player state for the session only.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{Course, Link};

use crate::{Effect, Input, Player, decode_suspend, encode_suspend};

fn course() -> Course {
    let doc = serde_json::json!({
        "schema_version": 1,
        "id": "visited-links",
        "title": "Visited Links",
        "scenes": [{
            "id": "scene",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "One",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "linked",
                        "kind": {
                            "type": "text",
                            "text": "Open",
                            "style": { "size": 20 },
                            "runs": [{
                                "text": "Open",
                                "link": { "type": "url", "url": "https://example.com/guide" }
                            }]
                        },
                        "frame": { "x": 40, "y": 40, "w": 300, "h": 60 }
                    },
                    {
                        "id": "restart",
                        "kind": { "type": "button", "label": "Restart" },
                        "frame": { "x": 40, "y": 140, "w": 160, "h": 48 }
                    }
                ],
                "triggers": [{
                    "when": { "event": "click", "object": "restart" },
                    "action": { "action": "restart_course" }
                }]
            }]
        }]
    });
    Course::from_json(&doc.to_string()).expect("course parses")
}

fn link_clicked(object: &str, link: Link) -> Input {
    Input::LinkClicked {
        object: object.into(),
        link,
    }
}

#[test]
fn m100_52_visited_link_session_only_not_in_suspend_cleared_on_restart() {
    let course = course();
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    let url = Link::Url {
        url: "https://example.com/guide".into(),
    };
    let slide = Link::Slide { slide: "s1".into() };
    let bad_url = Link::Url {
        url: "javascript:alert(1)".into(),
    };
    let bad_slide = Link::Slide {
        slide: "missing".into(),
    };
    assert!(!player.is_link_visited(&url));
    assert!(player.state().visited_links.is_empty());

    let suspend_before = encode_suspend(&course, player.state());
    let effects = player.handle(&link_clicked("linked", url.clone()));
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::OpenUrl { url: u } if u == "https://example.com/guide")),
        "{effects:?}"
    );
    assert!(player.is_link_visited(&url));
    assert!(!player.is_link_visited(&slide));
    assert_eq!(player.state().visited_links.len(), 1);

    // A valid link click does not change suspend data: visited links are
    // session-only and never serialised.
    let suspend_after = encode_suspend(&course, player.state());
    assert_eq!(
        suspend_before, suspend_after,
        "visited links must not be written to suspend data"
    );
    let decoded = decode_suspend(&course, &suspend_after).expect("suspend decodes");
    assert!(decoded.visited_links.is_empty());

    // Invalid links are refused and never marked visited.
    player.handle(&link_clicked("linked", bad_url.clone()));
    player.handle(&link_clicked("linked", bad_slide.clone()));
    assert!(!player.is_link_visited(&bad_url));
    assert!(!player.is_link_visited(&bad_slide));

    // A valid slide link is visited too and survives navigation.
    player.handle(&link_clicked("linked", slide.clone()));
    assert!(player.is_link_visited(&url));
    assert!(player.is_link_visited(&slide));

    // A new player (fresh session) starts with no visited links.
    let mut other = Player::new(&course).expect("other player");
    other.handle(&Input::Start);
    assert!(!other.is_link_visited(&url));
    assert!(other.state().visited_links.is_empty());

    // Restarting the course clears the session's visited links.
    let effects = player.handle(&Input::Click {
        object: "restart".into(),
    });
    assert!(
        effects.iter().any(|e| matches!(e, Effect::Restarted)),
        "{effects:?}"
    );
    assert!(!player.is_link_visited(&url));
    assert!(!player.is_link_visited(&slide));
    assert!(player.state().visited_links.is_empty());
}
