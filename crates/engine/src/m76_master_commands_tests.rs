//! M76: masters take states, triggers and interactive objects; id allocation and
//! id-taking commands keep master and slide ids apart.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::Session;
use serde_json::{Value as Json, json};

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn add_button(s: &mut Session, slide: &str, id: Option<&str>) -> Result<Json, crate::EngineError> {
    let mut p = json!({
        "slide": slide,
        "kind": { "type": "button", "label": "Go" },
        "frame": { "x": 40, "y": 40, "w": 160, "h": 48 }
    });
    if let Some(id) = id {
        p["id"] = json!(id);
    }
    s.execute("object.add", &p)
}

/// Session with master `m1` and slide `slide1` using it.
fn setup() -> Session {
    let mut s = Session::blank("M76");
    ok(&mut s, "master.add", json!({ "title": "M", "id": "m1" }));
    let m = s.course.masters[0].id.clone();
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": m }),
    );
    s
}

fn master_id(s: &Session) -> String {
    s.course.masters[0].id.clone()
}

#[test]
fn state_add_on_master_object_succeeds() {
    let mut s = setup();
    let m = master_id(&s);
    let id = add_button(&mut s, &m, None).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let before = s.course.clone();
    ok(
        &mut s,
        "object.add_state",
        json!({ "slide": m, "object": id, "state": { "name": "hover", "fill": "#112233" } }),
    );
    assert_eq!(s.course.masters[0].objects[0].states.len(), 1);
    s.undo().unwrap();
    assert_eq!(s.course, before);
}

#[test]
fn trigger_add_on_master_succeeds_and_targets_master_objects() {
    let mut s = setup();
    let m = master_id(&s);
    let id = add_button(&mut s, &m, None).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &mut s,
        "trigger.add",
        json!({ "slide": m, "trigger": {
            "action": { "action": "jump_to_slide", "target": "next" },
            "when": { "event": "click", "object": id } } }),
    );
    assert_eq!(s.course.masters[0].triggers.len(), 1);
}

#[test]
fn video_add_on_master_succeeds() {
    let mut s = setup();
    let m = master_id(&s);
    s.execute(
        "object.add",
        &json!({ "slide": m, "kind": { "type": "audio", "src": "a.mp3" },
                 "frame": { "x": 0, "y": 0, "w": 40, "h": 40 } }),
    )
    .unwrap();
}

#[test]
fn object_add_on_master_skips_ids_used_by_using_slides() {
    let mut s = setup();
    let m = master_id(&s);
    add_button(&mut s, "slide1", None).unwrap();
    assert_eq!(s.course.scenes[0].slides[0].objects[0].id, "button1");
    let id = add_button(&mut s, &m, None).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(id, "button1");
}

#[test]
fn object_add_on_slide_skips_ids_used_by_its_master() {
    let mut s = setup();
    let m = master_id(&s);
    let mid = add_button(&mut s, &m, None).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let sid = add_button(&mut s, "slide1", None).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(mid, sid);
}

#[test]
fn clashing_custom_id_is_kept_and_renamed_at_play_both_directions() {
    let mut s = setup();
    let m = master_id(&s);
    add_button(&mut s, "slide1", Some("clash")).unwrap();
    add_button(&mut s, &m, Some("clash")).unwrap();
    assert!(s.course.first_error().is_none());
    let play = s.course.for_play();
    let slide = &play.scenes[0].slides[0];
    assert!(slide.object("clash").is_some() && slide.object("clash_m").is_some());

    let mut s = setup();
    let m = master_id(&s);
    add_button(&mut s, &m, Some("clash")).unwrap();
    add_button(&mut s, "slide1", Some("clash")).unwrap();
    assert!(s.course.first_error().is_none());
}

#[test]
fn slide_set_master_accepts_clashing_ids_and_play_renames() {
    let mut s = Session::blank("M76");
    ok(&mut s, "master.add", json!({ "title": "M", "id": "m1" }));
    let m = master_id(&s);
    add_button(&mut s, &m, Some("clash")).unwrap();
    add_button(&mut s, "slide1", Some("clash")).unwrap();
    s.execute(
        "slide.set_master",
        &json!({ "slides": ["slide1"], "master": m }),
    )
    .unwrap();
    assert_eq!(
        s.course.scenes[0].slides[0].master.as_deref(),
        Some(m.as_str())
    );
    assert!(s.course.first_error().is_none());
    let play = s.course.for_play();
    assert!(play.scenes[0].slides[0].object("clash_m").is_some());
}

#[test]
fn trigger_add_on_master_refuses_cue_and_question_events() {
    let mut s = setup();
    let m = master_id(&s);
    s.course.masters[0].cue_points = vec![coursecraft_course::SlideCue {
        id: "mc".into(),
        name: "Cue".into(),
        at_ms: 500,
    }];
    for when in [
        json!({ "event": "timeline_reaches", "ms": 500, "cue": "mc" }),
        json!({ "event": "choice_selected" }),
        json!({ "event": "submit" }),
    ] {
        let err = s
            .execute(
                "trigger.add",
                &json!({ "slide": m, "trigger": {
                    "action": { "action": "pause_timeline" }, "when": when } }),
            )
            .unwrap_err()
            .to_string();
        assert!(err.contains("not allowed on a master"), "{when}: {err}");
        assert!(s.course.masters[0].triggers.is_empty());
    }
}

/// Master `m1` with a video object, a cue at `cue_ms`, and `slide1` using it.
fn setup_master_video(cue_ms: u32) -> (Session, String, String) {
    let mut s = setup();
    let m = master_id(&s);
    ok(
        &mut s,
        "slide.set_duration",
        json!({ "slide": m, "ms": 20000 }),
    );
    let video = ok(
        &mut s,
        "object.add",
        json!({ "slide": m, "kind": { "type": "video", "src": "clip.mp4" },
                "frame": { "x": 0, "y": 0, "w": 160, "h": 90 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &mut s,
        "video.add_cue",
        json!({ "slide": m, "object": video, "at_ms": cue_ms, "name": "C" }),
    );
    (s, m, video)
}

#[test]
fn shortening_a_using_slide_below_a_master_video_cue_is_refused() {
    let (mut s, _m, _video) = setup_master_video(5000);
    ok(
        &mut s,
        "slide.set_duration",
        json!({ "slide": "slide1", "ms": 8000 }),
    );
    let before = s.course.clone();
    let err = s
        .execute(
            "slide.set_duration",
            &json!({ "slide": "slide1", "ms": 2000 }),
        )
        .unwrap_err()
        .to_string();
    assert!(err.contains("cue") && err.contains("slide1"), "{err}");
    assert_eq!(s.course, before);
}

#[test]
fn adding_a_master_video_cue_past_a_using_slide_is_refused() {
    let (mut s, m, video) = setup_master_video(1000);
    ok(
        &mut s,
        "slide.set_duration",
        json!({ "slide": "slide1", "ms": 3000 }),
    );
    let before = s.course.clone();
    let err = s
        .execute(
            "video.add_cue",
            &json!({ "slide": m, "object": video, "at_ms": 9000, "name": "Late" }),
        )
        .unwrap_err()
        .to_string();
    assert!(err.contains("cue") && err.contains("slide1"), "{err}");
    assert_eq!(s.course, before);
}

#[test]
fn adding_a_master_video_cue_within_all_using_slides_succeeds() {
    let (mut s, m, video) = setup_master_video(1000);
    ok(
        &mut s,
        "slide.set_duration",
        json!({ "slide": "slide1", "ms": 3000 }),
    );
    ok(
        &mut s,
        "video.add_cue",
        json!({ "slide": m, "object": video, "at_ms": 2500, "name": "Ok" }),
    );
}

// ---------------------------------------------------------------------------
// M41: slide.reset_to_master. The reset matches base-layer objects by id
// (same kind, or a filled placeholder of the matching kind), restores
// their frame and formatting, keeps their content, and clears the slide's
// own background override and hidden-master-graphics flag.

/// Master `m1` with text object `title1`, used by `slide1`, which carries its
/// own `title1` (moved and restyled, with slide text) plus an unrelated
/// object; both slides have backgrounds.
fn reset_setup() -> Session {
    let mut s = Session::blank("M41 Reset");
    ok(&mut s, "master.add", json!({ "title": "M", "id": "m1" }));
    let m = master_id(&s);
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": m, "id": "title1",
            "kind": { "type": "text", "text": "Master title",
                      "style": { "size": 32, "color": "#112233", "bold": true } },
            "frame": { "x": 40, "y": 30, "w": 500, "h": 80 }
        }),
    );
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": m }),
    );
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "title1",
            "kind": { "type": "text", "text": "My slide title",
                      "style": { "size": 12, "color": "#FF0000" } },
            "frame": { "x": 200, "y": 200, "w": 100, "h": 40 }
        }),
    );
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "own1",
            "kind": { "type": "text", "text": "Mine" },
            "frame": { "x": 10, "y": 600, "w": 120, "h": 40 }
        }),
    );
    ok(
        &mut s,
        "slide.set_background",
        json!({ "slide": m, "background": "#123456" }),
    );
    ok(
        &mut s,
        "slide.set_background",
        json!({ "slide": "slide1", "background": "#ABCDEF",
                "fill_style": { "type": "linear", "angle": 90, "stops": [
                    { "color": "#1B3A5C", "position": 0 },
                    { "color": "#4F86C6", "position": 1 } ] } }),
    );
    s
}

#[test]
fn reset_to_master_restores_geometry_and_formatting_keeping_text() {
    let mut s = reset_setup();
    let m = master_id(&s);
    let result = ok(
        &mut s,
        "slide.reset_to_master",
        json!({ "slide": "slide1" }),
    );
    assert_eq!(result["master"], json!(m));
    assert_eq!(result["reset"], json!(1));
    assert!(s.course.first_error().is_none());

    let slide = s.course.slide("slide1").unwrap();
    // The background override is gone, so the master's background shows.
    assert_eq!(slide.background, None);
    assert_eq!(slide.background_fill, None);
    assert_eq!(s.course.slide_background(slide).0, "#123456");

    let (object, _) = slide.object("title1").unwrap();
    assert_eq!(
        object.frame,
        coursecraft_course::Rect {
            x: 40.0,
            y: 30.0,
            w: 500.0,
            h: 80.0
        }
    );
    match &object.kind {
        coursecraft_course::ObjectKind::Text { text, style, .. } => {
            assert_eq!(text, "My slide title");
            assert_eq!(style.size, 32.0);
            assert_eq!(style.color.0, "#112233");
            assert!(style.bold);
        }
        other => panic!("title1 is not text: {other:?}"),
    }

    // An object with no master counterpart is untouched.
    let (own, _) = slide.object("own1").unwrap();
    assert_eq!(own.frame.x, 10.0);
    assert_eq!(own.frame.y, 600.0);
}

#[test]
fn reset_to_master_is_one_undo_step() {
    let mut s = reset_setup();
    let before = s.course.clone();
    ok(
        &mut s,
        "slide.reset_to_master",
        json!({ "slide": "slide1" }),
    );
    let after = s.course.clone();
    assert_ne!(after, before);
    s.undo().unwrap();
    assert_eq!(s.course, before);
    s.redo().unwrap();
    assert_eq!(s.course, after);
}

#[test]
fn reset_to_master_unknown_slide_and_hostile_params_are_errors() {
    let mut s = reset_setup();
    let before = s.course.clone();
    for params in [
        json!({ "slide": "ghost" }),
        json!({}),
        json!({ "slide": 7 }),
        json!({ "slide": null }),
        json!({ "slide": "" }),
        json!({ "slide": ["slide1"] }),
        Json::Null,
        Json::Array(vec![Json::String("slide1".into())]),
    ] {
        let err = s
            .execute("slide.reset_to_master", &params)
            .unwrap_err()
            .to_string();
        assert!(!err.is_empty(), "{params}: empty error");
        assert_eq!(s.course, before, "{params} changed the course");
    }
    // A master cannot be reset to itself.
    let m = master_id(&s);
    assert!(
        s.execute("slide.reset_to_master", &json!({ "slide": m }))
            .is_err()
    );
    assert_eq!(s.course, before);
}

#[test]
fn reset_to_master_without_master_or_with_missing_master_is_an_error() {
    let mut s = Session::blank("M41 Reset");
    let before = s.course.clone();
    let err = s
        .execute("slide.reset_to_master", &json!({ "slide": "slide1" }))
        .unwrap_err()
        .to_string();
    assert!(err.contains("has no master"), "{err}");
    assert_eq!(s.course, before);

    ok(&mut s, "master.add", json!({ "title": "M", "id": "m1" }));
    s.course.scenes[0].slides[0].master = Some("ghost".into());
    let before = s.course.clone();
    let err = s
        .execute("slide.reset_to_master", &json!({ "slide": "slide1" }))
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("ghost") && err.contains("does not exist"),
        "{err}"
    );
    assert_eq!(s.course, before);
}

#[test]
fn reset_to_master_skips_an_id_match_with_a_different_kind() {
    let mut s = reset_setup();
    // Reuse the master text object's id for a shape on the slide.
    s.course.scenes[0].slides[0]
        .objects
        .retain(|o| o.id != "title1");
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "title1",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#00FF00" },
            "frame": { "x": 200, "y": 200, "w": 100, "h": 40 }
        }),
    );
    let result = ok(
        &mut s,
        "slide.reset_to_master",
        json!({ "slide": "slide1" }),
    );
    assert_eq!(result["reset"], json!(0));
    let slide = s.course.slide("slide1").unwrap();
    assert_eq!(slide.background, None);
    let (object, _) = slide.object("title1").unwrap();
    assert_eq!(object.frame.x, 200.0);
}

#[test]
fn slide_update_hide_master_graphics_sets_one_undo_step_and_refuses_no_master() {
    let mut s = setup();
    let before = s.course.clone();
    ok(
        &mut s,
        "slide.update",
        json!({ "slide": "slide1", "hide_master_graphics": true }),
    );
    assert!(s.course.scenes[0].slides[0].hide_master_graphics);
    s.undo().unwrap();
    assert_eq!(s.course, before, "one undo step restores the slide");
    s.redo().unwrap();
    assert!(s.course.scenes[0].slides[0].hide_master_graphics);
    s.undo().unwrap();

    // Without a master there is nothing to hide: refused, course unchanged.
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": null }),
    );
    let before = s.course.clone();
    let err = s
        .execute(
            "slide.update",
            &json!({ "slide": "slide1", "hide_master_graphics": true }),
        )
        .unwrap_err()
        .to_string();
    assert!(err.contains("has no master"), "{err}");
    assert_eq!(s.course, before);
}

#[test]
fn reset_to_master_clears_run_formatting_but_keeps_text_and_links() {
    // The editor formats text through `text.style_range`, which writes
    // per-run overrides instead of changing `style`: reset must strip
    // those, or the slide keeps its overridden look.
    let mut s = reset_setup();
    ok(
        &mut s,
        "text.style_range",
        json!({
            "slide": "slide1", "object": "title1", "start": 0, "end": 0,
            "size": 12, "color": "#FF0000", "bold": false
        }),
    );
    ok(
        &mut s,
        "text.set_link",
        json!({
            "slide": "slide1", "object": "title1", "start": 0, "end": 2,
            "link": { "type": "url", "url": "https://example.com" }
        }),
    );
    ok(
        &mut s,
        "slide.reset_to_master",
        json!({ "slide": "slide1" }),
    );
    let slide = s.course.slide("slide1").unwrap();
    let (object, _) = slide.object("title1").unwrap();
    match &object.kind {
        coursecraft_course::ObjectKind::Text {
            text, style, runs, ..
        } => {
            assert_eq!(text, "My slide title", "reset keeps the slide text");
            assert_eq!(style.size, 32.0, "reset restores the master style");
            assert_eq!(style.color.0, "#112233");
            assert!(
                runs.iter()
                    .all(|r| r.size.is_none() && r.color.is_none() && r.bold.is_none()),
                "no run keeps a formatting override: {runs:?}"
            );
            assert!(
                runs.iter().any(|r| r.link.is_some()),
                "the link survives the reset: {runs:?}"
            );
        }
        other => panic!("title1 is not text: {other:?}"),
    }
}

#[test]
fn reset_to_master_keeps_the_slide_icons_own_glyph_tuple() {
    // `name`/`style`/`path`/`even_odd` are coupled (the winding rule
    // belongs to the path): reset copies only appearance formatting.
    let mut s = setup();
    let m = master_id(&s);
    let icon = |name: &str, path: &str, style: &str, even_odd: bool, fill: &str| {
        json!({
            "type": "icon", "name": name, "path": path, "style": style,
            "even_odd": even_odd, "fill": fill
        })
    };
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": m, "id": "ic1",
            "kind": icon("home", "M0 0h10v10z", "outlined", true, "#112233"),
            "frame": { "x": 40, "y": 30, "w": 48, "h": 48 }
        }),
    );
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "ic1",
            "kind": icon("star", "M1 1h9v9z", "filled", false, "#FF0000"),
            "frame": { "x": 200, "y": 200, "w": 20, "h": 20 }
        }),
    );
    ok(
        &mut s,
        "slide.reset_to_master",
        json!({ "slide": "slide1" }),
    );
    let slide = s.course.slide("slide1").unwrap();
    let (object, _) = slide.object("ic1").unwrap();
    assert_eq!(object.frame.x, 40.0, "frame resets to the master's");
    match &object.kind {
        coursecraft_course::ObjectKind::Icon {
            name,
            style,
            path,
            even_odd,
            fill,
            ..
        } => {
            assert_eq!(fill.0, "#112233", "fill resets to the master's");
            assert_eq!(name, "star", "the slide icon keeps its own glyph");
            assert_eq!(path, "M1 1h9v9z");
            assert_eq!(*style, coursecraft_course::IconStyle::Filled);
            assert!(!even_odd, "the winding rule stays with the slide path");
        }
        other => panic!("ic1 is not an icon: {other:?}"),
    }
}

#[test]
fn reset_to_master_also_unhides_master_graphics() {
    // Owner decision: reset means "back to the layout", so a hiding slide
    // shows its master's graphics again (one undo step restores both).
    let mut s = reset_setup();
    ok(
        &mut s,
        "slide.update",
        json!({ "slide": "slide1", "hide_master_graphics": true }),
    );
    ok(
        &mut s,
        "slide.reset_to_master",
        json!({ "slide": "slide1" }),
    );
    let slide = s.course.slide("slide1").unwrap();
    assert!(!slide.hide_master_graphics);
    assert_eq!(slide.background, None);
    s.undo().unwrap();
    assert!(
        s.course.slide("slide1").unwrap().hide_master_graphics,
        "undo restores the hide flag with the rest of the slide"
    );
}

#[test]
fn clearing_a_master_clears_the_stale_hide_flag_with_undo() {
    let mut s = setup();
    let m = master_id(&s);
    ok(
        &mut s,
        "slide.update",
        json!({ "slide": "slide1", "hide_master_graphics": true }),
    );
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": null }),
    );
    let slide = s.course.slide("slide1").unwrap();
    assert_eq!(slide.master, None);
    assert!(
        !slide.hide_master_graphics,
        "no stale hide flag without a master"
    );
    s.undo().unwrap();
    let slide = s.course.slide("slide1").unwrap();
    assert_eq!(slide.master.as_deref(), Some(m.as_str()));
    assert!(
        slide.hide_master_graphics,
        "undo restores master and flag together"
    );

    ok(&mut s, "master.delete", json!({ "master": m }));
    let slide = s.course.slide("slide1").unwrap();
    assert!(s.course.master(&m).is_none());
    assert_eq!(slide.master, None);
    assert!(
        !slide.hide_master_graphics,
        "deleting the master clears the flag"
    );
    s.undo().unwrap();
    let slide = s.course.slide("slide1").unwrap();
    assert!(s.course.master(&m).is_some());
    assert_eq!(slide.master.as_deref(), Some(m.as_str()));
    assert!(slide.hide_master_graphics, "undo restores both again");
}
