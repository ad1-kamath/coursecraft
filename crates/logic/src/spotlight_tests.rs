//! Spotlight sampling in the player: holes follow their targets, groups give one hole,
//! skipped targets, padding and effects (triggers.md › Spotlight).

use crate::{HoleOutline, Input, Player, SpotlightSample, hole_scale_to_cover};
use coursecraft_course::{Course, ShapeKind, Size};
use serde_json::{Value, json};

const SLIDE: Size = Size { w: 1280, h: 720 };

fn course(objects: Value, groups: Value, triggers: Value) -> Course {
    let json = json!({
        "schema_version": 1,
        "id": "spot-test",
        "title": "Spotlight Test",
        "slide_size": { "w": SLIDE.w, "h": SLIDE.h },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 10000,
                "objects": objects,
                "groups": groups,
                "triggers": triggers
            }]
        }]
    })
    .to_string();
    Course::from_json(&json).expect("valid course")
}

fn merge(mut base: Value, extra: Value) -> Value {
    if let (Some(b), Some(e)) = (base.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            b.insert(k.clone(), v.clone());
        }
    }
    base
}

fn rect(id: &str, frame: [f32; 4], extra: Value) -> Value {
    merge(
        json!({
            "id": id,
            "kind": { "type": "shape", "shape": "ellipse", "fill": "#FF0000" },
            "frame": { "x": frame[0], "y": frame[1], "w": frame[2], "h": frame[3] }
        }),
        extra,
    )
}

fn spot(kind: Value, extra: Value) -> Value {
    let mut k = json!({ "type": "spotlight", "padding": 0.0 });
    k = merge(k, kind);
    merge(
        json!({
            "id": "spot",
            "kind": k,
            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
        }),
        extra,
    )
}

fn linear(effect: &str, ms: u32) -> Value {
    json!({ "effect": { "type": effect }, "duration_ms": ms, "easing": "linear" })
}

fn at(course: &Course, ms: u32) -> Player<'_> {
    let mut p = Player::new(course).expect("player");
    let _ = p.handle(&Input::Start);
    if ms > 0 {
        let _ = p.handle(&Input::Tick { ms });
    }
    p
}

fn sample(course: &Course, ms: u32) -> SpotlightSample {
    at(course, ms)
        .sample_spotlight("spot")
        .expect("spotlight visible")
}

/// [`sample`] for a course validation refuses: the runtime must still cope.
fn sample_hostile(course: &Course, ms: u32) -> SpotlightSample {
    let mut p = Player::new_unvalidated(course);
    let _ = p.handle(&Input::Start);
    let _ = p.handle(&Input::Tick { ms });
    p.sample_spotlight("spot").expect("spotlight visible")
}

#[test]
fn spotlight_hole_follows_motion_path() {
    let c = course(
        json!([
            rect(
                "a",
                [100.0, 100.0, 40.0, 40.0],
                json!({
                    "motion_paths": [{ "id": "p", "points": [{ "x": 0.0, "y": 0.0 }, { "x": 300.0, "y": 0.0 }],
                                       "duration_ms": 1000, "easing": "linear", "relative": true }]
                })
            ),
            spot(json!({ "targets": ["a"] }), json!({})),
        ]),
        json!([]),
        json!([{ "action": { "action": "move_on_path", "object": "a", "path": "p" },
                 "when": { "event": "timeline_starts" } }]),
    );
    let p = at(&c, 500);
    let target = p.sample_object("a").expect("target visible");
    let s = p.sample_spotlight("spot").expect("visible");
    assert_eq!(s.holes.len(), 1);
    let h = &s.holes[0];
    let hole_cx = h.frame.x + h.frame.w / 2.0 + h.offset.0;
    let hole_cy = h.frame.y + h.frame.h / 2.0 + h.offset.1;
    let cx = 100.0 + 20.0 + target.offset.0;
    let cy = 100.0 + 20.0 + target.offset.1;
    assert!(target.offset.0 > 100.0, "target moved: {:?}", target.offset);
    assert!((hole_cx - cx).abs() < 0.01 && (hole_cy - cy).abs() < 0.01);
}

#[test]
fn spotlight_hidden_target_gives_no_hole() {
    let c = course(
        json!([
            rect(
                "a",
                [100.0, 100.0, 40.0, 40.0],
                json!({ "initial_state": "hidden" })
            ),
            spot(json!({ "targets": ["a"] }), json!({})),
        ]),
        json!([]),
        json!([]),
    );
    assert!(sample(&c, 100).holes.is_empty());
}

#[test]
fn spotlight_target_outside_timing_gives_no_hole() {
    let c = course(
        json!([
            rect(
                "a",
                [100.0, 100.0, 40.0, 40.0],
                json!({ "timing": { "start_ms": 2000 } })
            ),
            spot(json!({ "targets": ["a"] }), json!({})),
        ]),
        json!([]),
        json!([]),
    );
    assert!(sample(&c, 1000).holes.is_empty());
    assert_eq!(sample(&c, 2500).holes.len(), 1);
}

#[test]
fn spotlight_fading_target_weights_hole() {
    let c = course(
        json!([
            rect(
                "a",
                [100.0, 100.0, 40.0, 40.0],
                json!({ "entrance": linear("fade", 1000) })
            ),
            spot(json!({ "targets": ["a"] }), json!({})),
        ]),
        json!([]),
        json!([]),
    );
    let s = sample(&c, 500);
    assert_eq!(s.holes.len(), 1);
    assert!(
        (s.holes[0].weight - 0.5).abs() < 0.02,
        "{}",
        s.holes[0].weight
    );
}

#[test]
fn spotlight_group_target_one_hole_follows_group_emphasis() {
    let c = course(
        json!([
            rect("m1", [100.0, 100.0, 40.0, 40.0], json!({ "group": "g" })),
            rect("m2", [200.0, 100.0, 40.0, 40.0], json!({ "group": "g" })),
            rect("m3", [150.0, 200.0, 40.0, 40.0], json!({ "group": "g" })),
            spot(json!({ "targets": ["g"] }), json!({})),
        ]),
        json!([{
            "id": "g",
            "emphasis": [{ "effect": { "type": "spin" }, "start_ms": 0, "duration_ms": 1000,
                           "easing": "linear" }]
        }]),
        json!([]),
    );
    let p = at(&c, 250);
    let g = p.sample_group("g").expect("group visible");
    assert!(
        g.rotation_deg.abs() > 1.0,
        "group spins: {}",
        g.rotation_deg
    );
    let s = p.sample_spotlight("spot").expect("visible");
    assert_eq!(s.holes.len(), 1);
    let h = &s.holes[0];
    assert!((h.rotation_deg - g.rotation_deg).abs() < 1e-3);
    assert_eq!(h.outline, HoleOutline::Rectangle);
    assert!((h.frame.x - 100.0).abs() < 0.01 && (h.frame.y - 100.0).abs() < 0.01);
    assert!((h.frame.w - 140.0).abs() < 0.01 && (h.frame.h - 140.0).abs() < 0.01);
}

#[test]
fn spotlight_standalone_uses_own_shape() {
    let c = course(
        json!([spot(
            json!({ "shape": "ellipse", "adjust": [0.3] }),
            json!({ "frame": { "x": 50.0, "y": 60.0, "w": 200.0, "h": 100.0 } })
        )]),
        json!([]),
        json!([]),
    );
    let s = sample(&c, 100);
    assert_eq!(s.holes.len(), 1);
    let h = &s.holes[0];
    assert_eq!(
        h.outline,
        HoleOutline::Shape {
            kind: ShapeKind::Ellipse,
            adjust: vec![0.3],
            flip_h: false,
            flip_v: false,
        }
    );
    assert_eq!(
        (h.frame.x, h.frame.y, h.frame.w, h.frame.h),
        (50.0, 60.0, 200.0, 100.0)
    );
    assert_eq!(h.weight, 1.0);
}

#[test]
fn spotlight_padding_grows_frame() {
    let c = course(
        json!([
            rect("a", [100.0, 100.0, 40.0, 30.0], json!({})),
            spot(json!({ "targets": ["a"], "padding": 8.0 }), json!({})),
        ]),
        json!([]),
        json!([]),
    );
    let h = &sample(&c, 100).holes[0];
    assert_eq!(
        (h.frame.x, h.frame.y, h.frame.w, h.frame.h),
        (92.0, 92.0, 56.0, 46.0)
    );
    assert_eq!(
        h.outline,
        HoleOutline::Shape {
            kind: ShapeKind::Ellipse,
            adjust: vec![],
            flip_h: false,
            flip_v: false,
        }
    );
}

#[test]
fn spotlight_zero_size_target_skipped() {
    let mut c = course(
        json!([
            rect("a", [100.0, 100.0, 40.0, 30.0], json!({})),
            rect("b", [300.0, 100.0, 40.0, 30.0], json!({})),
            spot(json!({ "targets": ["a", "b"] }), json!({})),
        ]),
        json!([]),
        json!([]),
    );
    // Loading repairs a zero-size frame to 1 px and validation refuses one, so set it
    // afterwards: the runtime must still skip it.
    c.scenes[0].slides[0].objects[0].frame.w = 0.0;
    let s = sample_hostile(&c, 100);
    assert_eq!(s.holes.len(), 1);
    assert_eq!(s.holes[0].frame.x, 300.0);
}

#[test]
fn spotlight_nan_frame_target_skipped() {
    let mut c = course(
        json!([
            rect("a", [100.0, 100.0, 40.0, 30.0], json!({})),
            spot(json!({ "targets": ["a"] }), json!({})),
        ]),
        json!([]),
        json!([]),
    );
    c.scenes[0].slides[0].objects[0].frame.w = f32::NAN;
    let s = sample_hostile(&c, 100);
    assert!(s.holes.is_empty());
}

#[test]
fn spotlight_missing_target_skipped() {
    let c = course(
        json!([
            rect("a", [100.0, 100.0, 40.0, 30.0], json!({})),
            spot(json!({ "targets": ["gone", "spot", "a"] }), json!({})),
        ]),
        json!([]),
        json!([]),
    );
    assert_eq!(sample_hostile(&c, 100).holes.len(), 1);
}

#[test]
fn spotlight_entrance_shrink_starts_covering_slide() {
    let c = course(
        json!([
            rect("a", [100.0, 100.0, 40.0, 40.0], json!({})),
            spot(
                json!({ "targets": ["a"] }),
                json!({ "entrance": linear("shrink", 1000) })
            ),
        ]),
        json!([]),
        json!([]),
    );
    let h = &sample(&c, 0).holes[0];
    let cover = hole_scale_to_cover((120.0, 120.0), (20.0, 20.0), SLIDE);
    assert!(
        h.scale.0 >= cover - 1e-3 && h.scale.1 >= cover - 1e-3,
        "{:?} vs {cover}",
        h.scale
    );
    let rest = &sample(&c, 1500).holes[0];
    assert!((rest.scale.0 - 1.0).abs() < 1e-5);
}

/// A flipped object turns the other way on screen (the painter turns, then
/// mirrors), so a symmetric hole around it is turned by −θ.
#[test]
fn spotlight_flipped_target_turns_symmetric_hole_back() {
    for (hole, flip_v, want) in [
        ("rectangle", false, -30.0),
        ("rounded", false, -30.0),
        ("ellipse", false, -30.0),
        ("rectangle", true, 30.0),
        ("match", false, 30.0),
    ] {
        let c = course(
            json!([
                rect(
                    "a",
                    [100.0, 100.0, 40.0, 30.0],
                    json!({ "rotation": 30.0, "flip_h": true, "flip_v": flip_v })
                ),
                spot(json!({ "targets": ["a"], "hole": hole }), json!({})),
            ]),
            json!([]),
            json!([]),
        );
        let h = &sample(&c, 100).holes[0];
        assert!(
            (h.rotation_deg - want).abs() < 1e-4,
            "{hole} flip_v={flip_v}: {} want {want}",
            h.rotation_deg
        );
    }
}

#[test]
fn spotlight_veil_alpha_multiplies() {
    let c = course(
        json!([spot(
            json!({ "shape": "rectangle", "opacity": 0.5 }),
            json!({ "opacity": 0.5, "entrance": linear("fade", 1000) })
        )]),
        json!([]),
        json!([]),
    );
    let s = sample(&c, 500);
    assert!((s.veil_alpha - 0.125).abs() < 0.01, "{}", s.veil_alpha);
}

#[test]
fn spotlight_not_visible_before_start() {
    let c = course(
        json!([spot(
            json!({ "shape": "rectangle" }),
            json!({ "timing": { "start_ms": 2000 } })
        )]),
        json!([]),
        json!([]),
    );
    assert!(at(&c, 1000).sample_spotlight("spot").is_none());
    assert!(at(&c, 2100).sample_spotlight("spot").is_some());
}

#[test]
fn spotlight_sample_of_non_spotlight_is_none() {
    let c = course(
        json!([rect("a", [100.0, 100.0, 40.0, 30.0], json!({}))]),
        json!([]),
        json!([]),
    );
    assert!(at(&c, 0).sample_spotlight("a").is_none());
}

/// Centre of a hole after its offset.
fn hole_centre(h: &crate::SpotlightHoleSample) -> (f32, f32) {
    (
        h.frame.x + h.frame.w / 2.0 + h.offset.0,
        h.frame.y + h.frame.h / 2.0 + h.offset.1,
    )
}

/// `p` moved by group sample `g` about `pivot`, as the renderer moves a group's members:
/// scale, then turn clockwise, about the pivot, then offset.
fn through_group(p: (f32, f32), g: &crate::ObjectSample, pivot: (f32, f32)) -> (f32, f32) {
    let (dx, dy) = ((p.0 - pivot.0) * g.scale.0, (p.1 - pivot.1) * g.scale.1);
    let (sin, cos) = g.rotation_deg.to_radians().sin_cos();
    (
        pivot.0 + dx * cos - dy * sin + g.offset.0,
        pivot.1 + dx * sin + dy * cos + g.offset.1,
    )
}

fn spinning_group() -> Value {
    json!([{
        "id": "g",
        "emphasis": [{ "effect": { "type": "spin" }, "start_ms": 0, "duration_ms": 1000,
                       "easing": "linear" }]
    }])
}

fn group_pivot(c: &Course) -> (f32, f32) {
    let f = c.scenes[0].slides[0]
        .group_frame("g", None)
        .expect("group frame");
    (f.x + f.w / 2.0, f.y + f.h / 2.0)
}

#[test]
fn spotlight_member_of_spinning_group_follows_group() {
    let c = course(
        json!([
            rect("m1", [100.0, 100.0, 40.0, 40.0], json!({ "group": "g" })),
            rect("m2", [300.0, 200.0, 40.0, 40.0], json!({ "group": "g" })),
            spot(json!({ "targets": ["m1"] }), json!({})),
        ]),
        spinning_group(),
        json!([]),
    );
    let p = at(&c, 250);
    let g = p.sample_group("g").expect("group visible");
    assert!(g.rotation_deg.abs() > 1.0);
    let h = &p.sample_spotlight("spot").expect("visible").holes[0];
    let want = through_group((120.0, 120.0), &g, group_pivot(&c));
    let got = hole_centre(h);
    assert!(
        (got.0 - want.0).abs() < 0.01 && (got.1 - want.1).abs() < 0.01,
        "{got:?} vs {want:?}"
    );
    assert!((h.rotation_deg - g.rotation_deg).abs() < 1e-3);
}

#[test]
fn spotlight_member_of_fading_group_weights_hole() {
    let c = course(
        json!([
            rect("m1", [100.0, 100.0, 40.0, 40.0], json!({ "group": "g" })),
            rect("m2", [300.0, 200.0, 40.0, 40.0], json!({ "group": "g" })),
            spot(json!({ "targets": ["m1"] }), json!({})),
        ]),
        json!([{ "id": "g", "entrance": linear("fade", 1000) }]),
        json!([]),
    );
    let s = sample(&c, 500);
    assert_eq!(s.holes.len(), 1);
    assert!(
        (s.holes[0].weight - 0.5).abs() < 0.02,
        "{}",
        s.holes[0].weight
    );
}

#[test]
fn spotlight_group_hole_pivots_about_resting_group_centre() {
    let c = course(
        json!([
            rect("m1", [100.0, 100.0, 40.0, 40.0], json!({ "group": "g" })),
            rect(
                "m2",
                [200.0, 100.0, 40.0, 40.0],
                json!({
                    "group": "g",
                    "motion_paths": [{ "id": "p", "points": [{ "x": 0.0, "y": 0.0 }, { "x": 400.0, "y": 0.0 }],
                                       "duration_ms": 1000, "easing": "linear", "relative": true }]
                })
            ),
            spot(json!({ "targets": ["g"] }), json!({})),
        ]),
        spinning_group(),
        json!([{ "action": { "action": "move_on_path", "object": "m2", "path": "p" },
                 "when": { "event": "timeline_starts" } }]),
    );
    let p = at(&c, 250);
    let g = p.sample_group("g").expect("group visible");
    let h = &p.sample_spotlight("spot").expect("visible").holes[0];
    let union_centre = (h.frame.x + h.frame.w / 2.0, h.frame.y + h.frame.h / 2.0);
    let pivot = group_pivot(&c);
    assert!(
        (union_centre.0 - pivot.0).abs() > 10.0,
        "member moved the union"
    );
    let want = through_group(union_centre, &g, pivot);
    let got = hole_centre(h);
    assert!(
        (got.0 - want.0).abs() < 0.01 && (got.1 - want.1).abs() < 0.01,
        "{got:?} vs {want:?}"
    );
}

#[test]
fn spotlight_transparent_member_left_out_of_group_union() {
    let c = course(
        json!([
            rect("m1", [100.0, 100.0, 40.0, 40.0], json!({ "group": "g" })),
            rect(
                "m2",
                [300.0, 300.0, 40.0, 40.0],
                json!({ "group": "g", "opacity": 0.0 })
            ),
            spot(json!({ "targets": ["g"] }), json!({})),
        ]),
        json!([{ "id": "g" }]),
        json!([]),
    );
    let h = &sample(&c, 100).holes[0];
    assert_eq!(
        (h.frame.x, h.frame.y, h.frame.w, h.frame.h),
        (100.0, 100.0, 40.0, 40.0)
    );
}

#[test]
fn spotlight_cross_layer_target_gives_no_hole() {
    let mut c = course(
        json!([spot(json!({ "targets": ["a"] }), json!({}))]),
        json!([]),
        json!([]),
    );
    let layer = serde_json::from_value(json!({
        "id": "l1",
        "name": "Layer",
        "duration_ms": 5000,
        "objects": [rect("a", [100.0, 100.0, 40.0, 40.0], json!({}))]
    }))
    .expect("layer");
    c.scenes[0].slides[0].layers.push(layer);
    assert!(sample_hostile(&c, 100).holes.is_empty());
}

#[test]
fn spotlight_scroll_panel_target_gives_no_hole() {
    let c = course(
        json!([
            rect("a", [100.0, 100.0, 40.0, 40.0], json!({ "panel": "pnl" })),
            spot(json!({ "targets": ["a"] }), json!({})),
        ]),
        json!([]),
        json!([]),
    );
    assert!(sample_hostile(&c, 100).holes.is_empty());
}

#[test]
fn spotlight_shape_outline_carries_flips() {
    let c = course(
        json!([
            rect("a", [100.0, 100.0, 40.0, 40.0], json!({ "flip_h": true })),
            spot(json!({ "targets": ["a"] }), json!({})),
        ]),
        json!([]),
        json!([]),
    );
    assert_eq!(
        sample(&c, 100).holes[0].outline,
        HoleOutline::Shape {
            kind: ShapeKind::Ellipse,
            adjust: vec![],
            flip_h: true,
            flip_v: false,
        }
    );
    let c = course(
        json!([spot(
            json!({ "shape": "right_triangle" }),
            json!({ "flip_v": true })
        )]),
        json!([]),
        json!([]),
    );
    assert_eq!(
        sample(&c, 100).holes[0].outline,
        HoleOutline::Shape {
            kind: ShapeKind::RightTriangle,
            adjust: vec![],
            flip_h: false,
            flip_v: true,
        }
    );
}

#[test]
fn spotlight_rest_sample_matches_player_at_rest() {
    // A turned and mirrored shape, a group, a target hidden at start and a missing id; no
    // animations, so at 2 s every target is at rest.
    let c = course(
        json!([
            rect(
                "a",
                [100.0, 100.0, 200.0, 120.0],
                json!({ "rotation": 30.0, "flip_h": true })
            ),
            rect("b", [400.0, 100.0, 80.0, 60.0], json!({ "group": "g1" })),
            rect(
                "c",
                [520.0, 140.0, 80.0, 60.0],
                json!({ "group": "g1", "rotation": 15.0 })
            ),
            rect(
                "hid",
                [700.0, 400.0, 50.0, 50.0],
                json!({ "initial_state": "hidden" })
            ),
            rect(
                "faint",
                [900.0, 400.0, 50.0, 50.0],
                json!({ "opacity": 0.5 })
            ),
            spot(
                json!({
                    "targets": ["a", "g1", "hid", "missing", "faint"],
                    "padding": 12.0,
                    "hole": "match",
                    "opacity": 0.7
                }),
                json!({ "opacity": 0.8 })
            ),
        ]),
        json!([{ "id": "g1" }]),
        json!([]),
    );
    let played = sample(&c, 2000);
    let slide = &c.scenes[0].slides[0];
    let (obj, layer) = slide.object("spot").expect("spot");
    let rest = crate::spotlight_rest_sample(slide, layer, obj, SLIDE).expect("rest sample");
    assert_eq!(rest, played);
    assert_eq!(rest.holes.len(), 3, "a, g1 and faint give holes");
    let targets: Vec<Option<String>> = crate::spotlight_rest_holes(slide, layer, obj, SLIDE)
        .expect("holes")
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    assert_eq!(
        targets,
        vec![Some("a".into()), Some("g1".into()), Some("faint".into())]
    );
}

#[test]
fn spotlight_rest_sample_standalone_and_non_spotlight() {
    let c = course(
        json!([
            rect("a", [100.0, 100.0, 200.0, 120.0], json!({})),
            spot(json!({ "shape": "ellipse" }), json!({})),
        ]),
        json!([]),
        json!([]),
    );
    let slide = &c.scenes[0].slides[0];
    let (obj, layer) = slide.object("spot").expect("spot");
    assert_eq!(
        crate::spotlight_rest_sample(slide, layer, obj, SLIDE),
        Some(sample(&c, 2000))
    );
    let holes = crate::spotlight_rest_holes(slide, layer, obj, SLIDE).expect("holes");
    assert_eq!(holes.len(), 1);
    assert_eq!(holes[0].0, None, "a standalone hole has no target");
    let (a, layer) = slide.object("a").expect("a");
    assert_eq!(crate::spotlight_rest_sample(slide, layer, a, SLIDE), None);
}

#[test]
fn spotlight_huge_padding_on_tiny_target_stays_finite_and_clamped() {
    for (padding, want) in [(200.0_f32, 200.0_f32), (1.0e30, 200.0)] {
        let c = course(
            json!([
                rect("a", [600.0, 300.0, 1.0, 1.0], json!({})),
                spot(json!({ "targets": ["a"], "padding": padding }), json!({})),
            ]),
            json!([]),
            json!([]),
        );
        let s = sample_hostile(&c, 100);
        assert_eq!(s.holes.len(), 1, "padding {padding}");
        let f = s.holes[0].frame;
        assert!(
            [f.x, f.y, f.w, f.h].iter().all(|v| v.is_finite()),
            "padding {padding}: {f:?}"
        );
        assert_eq!(
            (f.x, f.y, f.w, f.h),
            (
                600.0 - want,
                300.0 - want,
                1.0 + 2.0 * want,
                1.0 + 2.0 * want
            ),
            "padding {padding}"
        );
    }
}

/// The editor's timeline preview (no player): the spotlight is off screen before its start,
/// plays its entrance, and matches the player's sample at the same clock.
#[test]
fn spotlight_timed_sample_follows_timing_and_matches_player() {
    let c = course(
        json!([
            rect(
                "a",
                [100.0, 100.0, 40.0, 40.0],
                json!({ "entrance": linear("fade", 1000) })
            ),
            spot(
                json!({ "targets": ["a"] }),
                json!({ "timing": { "start_ms": 2000 }, "entrance": linear("fade", 1000) })
            ),
        ]),
        json!([]),
        json!([]),
    );
    let slide = c.slide("s1").expect("slide");
    let (obj, layer) = slide.object("spot").expect("spotlight");
    let timed = |ms| crate::spotlight_timed_sample(slide, layer, obj, SLIDE, ms);
    assert!(timed(0).is_none(), "not on screen before its start");
    assert!(timed(1999).is_none(), "not on screen before its start");
    let mid = timed(2500).expect("entrance playing");
    assert!((mid.veil_alpha - 0.3).abs() < 1e-3, "{}", mid.veil_alpha);
    for ms in [500, 2500, 5000] {
        assert_eq!(timed(ms), at(&c, ms).sample_spotlight("spot"), "at {ms} ms");
    }
}

/// `emphasize` on `a` when the slide starts, with `effect` over `ms`, once.
fn emphasized(effect: &str, ms: u32, extra_triggers: Value) -> Course {
    let mut triggers = vec![json!({
        "action": { "action": "emphasize", "object": "a",
                    "emphasis": { "effect": { "type": effect }, "duration_ms": ms } },
        "when": { "event": "timeline_starts" }
    })];
    if let Value::Array(more) = extra_triggers {
        triggers.extend(more);
    }
    course(
        json!([
            rect("a", [100.0, 100.0, 40.0, 40.0], json!({})),
            spot(json!({ "targets": ["a"] }), json!({})),
        ]),
        json!([]),
        Value::Array(triggers),
    )
}

#[test]
fn emphasize_plays_on_the_object_and_ends_at_rest() {
    let c = emphasized("grow_shrink", 1000, json!([]));
    let mid = at(&c, 500).sample_object("a").expect("visible");
    assert!(mid.scale.0 > 1.1, "grows mid-way: {:?}", mid.scale);
    let after = at(&c, 1500);
    assert_eq!(
        after.sample_object("a").expect("visible"),
        crate::ObjectSample::IDENTITY
    );
    assert!(after.state().running_emphasis.is_empty());
}

#[test]
fn emphasize_holds_while_its_timeline_is_paused() {
    let c = emphasized(
        "grow_shrink",
        1000,
        json!([{ "action": { "action": "pause_timeline" },
                 "when": { "event": "timeline_reaches", "ms": 250 } }]),
    );
    let mut p = at(&c, 0);
    for _ in 0..150 {
        let _ = p.handle(&Input::Tick { ms: 20 });
    }
    let running = p.state().running_emphasis.get("a").expect("still running");
    assert!(running.elapsed_ms <= 300, "held at {}", running.elapsed_ms);
    assert!(p.sample_object("a").expect("visible").scale.0 > 1.0);
}

#[test]
fn emphasize_on_a_missing_object_warns() {
    let mut c = emphasized("pulse", 500, json!([]));
    if let Some(s) = c.slide_mut("s1")
        && let Some(t) = s.triggers.first_mut()
        && let coursecraft_course::Action::Emphasize { object, .. } = &mut t.action
    {
        *object = "ghost".into();
    }
    let mut p = Player::new_unvalidated(&c);
    let out = p.handle(&Input::Start);
    assert!(
        out.iter()
            .any(|e| matches!(e, crate::Effect::Warning { message } if message.contains("ghost")))
    );
    assert!(p.state().running_emphasis.is_empty());
}

#[test]
fn spotlight_hole_follows_an_emphasized_target() {
    let c = emphasized("grow_shrink", 1000, json!([]));
    let rest = at(&c, 0).sample_spotlight("spot").expect("visible");
    let mid = at(&c, 500).sample_spotlight("spot").expect("visible");
    assert_eq!(mid.holes.len(), 1);
    assert!(
        mid.holes[0].scale.0 > rest.holes[0].scale.0 + 0.1,
        "the hole grows with its target: {:?} vs {:?}",
        mid.holes[0].scale,
        rest.holes[0].scale
    );
}
