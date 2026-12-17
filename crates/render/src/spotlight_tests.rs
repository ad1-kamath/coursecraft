//! Spotlight veil rendering: the veil dims everything below it outside the
//! holes, overlapping holes merge, a fading target weights its hole, and the
//! entrance ends on the resting look (triggers.md › Spotlight).

use coursecraft_course::{Color, Course, Rect, ShapeKind, Size};
use coursecraft_logic::{HoleOutline, SpotlightHoleSample, SpotlightSample, hole_scale_to_cover};
use serde_json::{Value, json};

use crate::compose::{Hit, Visual, compose};
use crate::media::{MediaFetch, MediaSource};
use crate::offscreen::{RenderMode, RenderOptions, RgbaImage, render_slide_rgba};
use crate::spotlight::{MAX_SLABS, MAX_VEIL_VERTICES, hole_contour, veil_build, veil_mesh};

struct NoMedia;
impl MediaSource for NoMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

const RED: [u8; 3] = [255, 0, 0];
const WHITE: [u8; 3] = [255, 255, 255];
/// White under a black veil at 0.6.
const DIMMED: [u8; 3] = [102, 102, 102];

#[test]
fn m100_s12_spotlight_oval_scales_with_detail() {
    use crate::spotlight::hole_contour_with_detail;

    let oval = hole(
        HoleOutline::Ellipse,
        Rect {
            x: 10.0,
            y: 20.0,
            w: 843.0,
            h: 720.0,
        },
        1.0,
    );
    let rest = hole_contour(&oval);
    let detailed = hole_contour_with_detail(&oval, 2.0);
    assert_eq!(rest.len(), 96);
    assert!(detailed.len() > rest.len());
    for pixels_per_unit in [f32::NAN, f32::INFINITY, 0.0, -5.0, 1e9] {
        let contour = hole_contour_with_detail(&oval, pixels_per_unit);
        assert!((96..=256).contains(&contour.len()));
        assert!(contour.iter().all(|&(x, y)| x.is_finite() && y.is_finite()));
    }
}

fn course(objects: Value, triggers: Value) -> Course {
    let json = json!({
        "schema_version": 1,
        "id": "spot-render",
        "title": "Spotlight render",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "background": "#FFFFFF",
                "duration_ms": 5000,
                "objects": objects,
                "triggers": triggers
            }]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn merge(mut base: Value, extra: Value) -> Value {
    if let (Some(b), Some(e)) = (base.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            b.insert(k.clone(), v.clone());
        }
    }
    base
}

fn shape(id: &str, kind: &str, frame: [f32; 4], fill: &str, extra: Value) -> Value {
    merge(
        json!({
            "id": id,
            "kind": { "type": "shape", "shape": kind, "fill": fill },
            "frame": { "x": frame[0], "y": frame[1], "w": frame[2], "h": frame[3] }
        }),
        extra,
    )
}

fn red_box(id: &str, frame: [f32; 4]) -> Value {
    shape(id, "rectangle", frame, "#FF0000", json!({}))
}

fn spot(kind: Value, extra: Value) -> Value {
    merge(
        json!({
            "id": "spot",
            "kind": merge(json!({ "type": "spotlight", "padding": 20.0 }), kind),
            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
        }),
        extra,
    )
}

fn render(c: &Course, ms: u32) -> RgbaImage {
    let opts = RenderOptions {
        width: 1280,
        mode: RenderMode::Player,
        layers: Vec::new(),
        at_ms: Some(ms),
    };
    render_slide_rgba(c, "s1", &opts, &NoMedia).expect("render")
}

fn px(img: &RgbaImage, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * img.width + x) * 4) as usize;
    [img.pixels[i], img.pixels[i + 1], img.pixels[i + 2]]
}

fn near(got: [u8; 3], want: [u8; 3]) -> bool {
    got.iter()
        .zip(want)
        .all(|(&g, w)| (i32::from(g) - i32::from(w)).abs() <= 2)
}

#[track_caller]
fn assert_px(img: &RgbaImage, x: u32, y: u32, want: [u8; 3]) {
    let got = px(img, x, y);
    assert!(near(got, want), "pixel ({x}, {y}) = {got:?}, want {want:?}");
}

#[test]
fn veil_dims_outside_hole() {
    let c = course(
        json!([
            red_box("a", [540.0, 260.0, 200.0, 200.0]),
            spot(json!({ "targets": ["a"] }), json!({})),
        ]),
        json!([]),
    );
    let img = render(&c, 1000);
    assert_px(&img, 100, 100, DIMMED);
    assert_px(&img, 1200, 650, DIMMED);
    // Inside the hole: the target and the padding around it are untouched.
    assert_px(&img, 640, 360, RED);
    assert_px(&img, 530, 360, WHITE);
    // Just past the padding the veil starts.
    assert_px(&img, 510, 360, DIMMED);
}

#[test]
fn veil_colour_and_opacity_apply() {
    let c = course(
        json!([
            red_box("a", [540.0, 260.0, 200.0, 200.0]),
            spot(
                json!({ "targets": ["a"], "veil": "#0000FF", "opacity": 0.5 }),
                json!({})
            ),
        ]),
        json!([]),
    );
    let img = render(&c, 1000);
    assert_px(&img, 100, 100, [128, 128, 255]);
    assert_px(&img, 640, 360, RED);
}

#[test]
fn overlapping_holes_merge() {
    // Holes (270..530) and (490..750) overlap on x 490..530; the objects do not.
    let c = course(
        json!([
            red_box("a", [300.0, 200.0, 200.0, 200.0]),
            red_box("b", [520.0, 200.0, 200.0, 200.0]),
            spot(json!({ "targets": ["a", "b"], "padding": 30.0 }), json!({})),
        ]),
        json!([]),
    );
    let img = render(&c, 1000);
    assert_px(&img, 510, 300, WHITE);
    assert_px(&img, 400, 300, RED);
    assert_px(&img, 600, 300, RED);
    assert_px(&img, 100, 100, DIMMED);
}

#[test]
fn half_weight_hole_half_dimmed() {
    let c = course(
        json!([
            shape(
                "a",
                "rectangle",
                [540.0, 260.0, 200.0, 200.0],
                "#FF0000",
                json!({ "opacity": 0.5 })
            ),
            spot(json!({ "targets": ["a"] }), json!({})),
        ]),
        json!([]),
    );
    let img = render(&c, 1000);
    // Padding area: white under the veil at 0.6 × (1 − 0.5) = 0.3.
    assert_px(&img, 530, 360, [178, 178, 178]);
    assert_px(&img, 100, 100, DIMMED);
}

#[test]
fn hole_follows_moving_target() {
    let c = course(
        json!([
            merge(
                red_box("a", [100.0, 300.0, 100.0, 100.0]),
                json!({
                    "motion_paths": [{ "id": "p", "points": [{ "x": 0.0, "y": 0.0 }, { "x": 600.0, "y": 0.0 }],
                                       "duration_ms": 1000, "easing": "linear", "relative": true }]
                })
            ),
            spot(json!({ "targets": ["a"] }), json!({})),
        ]),
        json!([{ "action": { "action": "move_on_path", "object": "a", "path": "p" },
                 "when": { "event": "timeline_starts" } }]),
    );
    let start = render(&c, 0);
    let end = render(&c, 2000);
    // Padding left of the resting box, and padding left of the moved box.
    assert_px(&start, 90, 350, WHITE);
    assert_px(&start, 690, 350, DIMMED);
    assert_px(&end, 90, 350, DIMMED);
    assert_px(&end, 690, 350, WHITE);
}

#[test]
fn entrance_end_pixel_identical_to_rest() {
    for effect in ["appear", "fade", "grow", "shrink"] {
        let target = shape(
            "a",
            "ellipse",
            [540.0, 260.0, 200.0, 200.0],
            "#FF0000",
            json!({}),
        );
        let rest = course(
            json!([target.clone(), spot(json!({ "targets": ["a"] }), json!({}))]),
            json!([]),
        );
        let animated = course(
            json!([
                target,
                spot(
                    json!({ "targets": ["a"] }),
                    json!({ "entrance": { "effect": { "type": effect }, "duration_ms": 500, "easing": "linear" } })
                )
            ]),
            json!([]),
        );
        let a = render(&rest, 500);
        let b = render(&animated, 500);
        assert!(
            a.pixels == b.pixels,
            "{effect}: entrance end differs from rest"
        );
    }
}

fn hole(outline: HoleOutline, frame: Rect, scale: f32) -> SpotlightHoleSample {
    SpotlightHoleSample {
        outline,
        frame,
        offset: (0.0, 0.0),
        scale: (scale, scale),
        rotation_deg: 0.0,
        weight: 1.0,
    }
}

fn sample(holes: Vec<SpotlightHoleSample>) -> SpotlightSample {
    SpotlightSample {
        veil: Color("#000000".into()),
        veil_alpha: 0.6,
        holes,
    }
}

fn slide_rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))
}

#[test]
fn degenerate_hole_no_nan() {
    // A 1×1 target grown by padding 200, a hole closed to nothing, and hostile numbers.
    let frame = Rect {
        x: 100.0 - 200.0,
        y: 100.0 - 200.0,
        w: 401.0,
        h: 401.0,
    };
    let holes = vec![
        hole(HoleOutline::Ellipse, frame, 1.0),
        hole(HoleOutline::Rounded, frame, 0.0),
        hole(
            HoleOutline::Shape {
                kind: ShapeKind::Star5,
                adjust: vec![],
                flip_h: true,
                flip_v: false,
            },
            frame,
            1e-30,
        ),
        hole(
            HoleOutline::Rectangle,
            Rect {
                x: f32::NAN,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            1.0,
        ),
        SpotlightHoleSample {
            rotation_deg: f32::INFINITY,
            offset: (f32::MAX, -f32::MAX),
            ..hole(HoleOutline::Rectangle, frame, f32::MAX)
        },
    ];
    for ppp in [0.0, 1.0, 2.0, f32::NAN] {
        let mesh = veil_mesh(&sample(holes.clone()), slide_rect(), ppp);
        assert!(!mesh.vertices.is_empty(), "the veil still draws");
        for v in &mesh.vertices {
            assert!(v.pos.x.is_finite() && v.pos.y.is_finite(), "{:?}", v.pos);
        }
        assert!(
            mesh.indices
                .iter()
                .all(|&i| (i as usize) < mesh.vertices.len())
        );
    }
    for h in &holes {
        assert!(
            hole_contour(h)
                .iter()
                .all(|p| p.0.is_finite() && p.1.is_finite())
        );
    }
}

#[test]
fn cover_scale_draws_no_veil_for_star() {
    let frame = Rect {
        x: 600.0,
        y: 320.0,
        w: 80.0,
        h: 80.0,
    };
    let cover = hole_scale_to_cover((640.0, 360.0), (40.0, 40.0), Size { w: 1280, h: 720 });
    let star = HoleOutline::Shape {
        kind: ShapeKind::Star5,
        adjust: vec![],
        flip_h: false,
        flip_v: false,
    };
    let mesh = veil_mesh(
        &sample(vec![hole(star.clone(), frame, cover)]),
        slide_rect(),
        1.0,
    );
    assert!(
        mesh.vertices.iter().all(|v| v.color.a() == 0),
        "a hole at cover scale uncovers the whole slide"
    );
    // At rest the star leaves the corners veiled.
    let mesh = veil_mesh(&sample(vec![hole(star, frame, 1.0)]), slide_rect(), 1.0);
    assert!(mesh.vertices.iter().any(|v| v.color.a() > 0));

    // In the player: a shrink entrance starts fully uncovered.
    let c = course(
        json!([
            shape(
                "a",
                "star_5",
                [600.0, 320.0, 80.0, 80.0],
                "#FF0000",
                json!({})
            ),
            spot(
                json!({ "targets": ["a"], "padding": 0.0 }),
                json!({ "entrance": { "effect": { "type": "shrink" }, "duration_ms": 1000, "easing": "linear" } })
            ),
        ]),
        json!([]),
    );
    let img = render(&c, 0);
    assert_px(&img, 2, 2, WHITE);
    assert_px(&img, 1277, 717, WHITE);
}

#[test]
fn objects_above_spotlight_not_dimmed() {
    let c = course(
        json!([
            red_box("a", [540.0, 260.0, 200.0, 200.0]),
            spot(json!({ "targets": ["a"] }), json!({})),
            shape(
                "top",
                "rectangle",
                [50.0, 50.0, 100.0, 100.0],
                "#00FF00",
                json!({})
            ),
        ]),
        json!([]),
    );
    let img = render(&c, 1000);
    assert_px(&img, 100, 100, [0, 255, 0]);
    assert_px(&img, 300, 600, DIMMED);
}

#[test]
fn spotlight_item_is_never_hit() {
    let c = course(
        json!([
            red_box("a", [540.0, 260.0, 200.0, 200.0]),
            spot(json!({ "targets": ["a"] }), json!({})),
        ]),
        json!([]),
    );
    let mut p = coursecraft_logic::Player::new(&c).expect("player");
    let _ = p.handle(&coursecraft_logic::Input::Start);
    let items = compose(&p);
    let veil = items
        .iter()
        .find(|i| matches!(i.visual, Visual::Spotlight { .. }))
        .expect("spotlight item");
    assert_eq!(veil.hit, Hit::None);
    // It sits above its target.
    let at_veil = items
        .iter()
        .position(|i| matches!(i.visual, Visual::Spotlight { .. }));
    let at_target = items.iter().position(|i| i.hit == Hit::Object("a".into()));
    assert!(at_target < at_veil);
}

fn star(kind: ShapeKind) -> HoleOutline {
    HoleOutline::Shape {
        kind,
        adjust: vec![],
        flip_h: false,
        flip_v: false,
    }
}

#[test]
fn hostile_overlapping_stars_stay_bounded() {
    // 64 overlapping, differently turned stars cross each other thousands of times.
    for kind in [ShapeKind::Star5, ShapeKind::Star32] {
        let holes: Vec<_> = (0..64)
            .map(|i| SpotlightHoleSample {
                rotation_deg: i as f32 * 7.0,
                offset: (i as f32 * 3.0, -(i as f32) * 2.0),
                ..hole(
                    star(kind),
                    Rect {
                        x: 340.0,
                        y: 60.0,
                        w: 600.0,
                        h: 600.0,
                    },
                    1.0,
                )
            })
            .collect();
        let (mesh, stats) = veil_build(&sample(holes), slide_rect(), 1.0);
        assert!(stats.slabs <= MAX_SLABS, "{kind:?}: {stats:?}");
        // 64 turned star_32 outlines are far over budget.
        if kind == ShapeKind::Star32 {
            assert!(stats.fallback, "{stats:?}");
        }
        assert!(
            mesh.vertices.len() <= MAX_VEIL_VERTICES,
            "{kind:?}: {} vertices",
            mesh.vertices.len()
        );
        // Past the caps the veil still draws: never a cleared slide.
        assert!(mesh.vertices.iter().any(|v| v.color.a() > 0), "{kind:?}");
        assert!(
            mesh.vertices
                .iter()
                .all(|v| v.pos.x.is_finite() && v.pos.y.is_finite())
        );
    }
}

#[test]
fn zero_weight_holes_do_not_use_up_the_cap() {
    let frame = Rect {
        x: 540.0,
        y: 260.0,
        w: 200.0,
        h: 200.0,
    };
    let real = hole(HoleOutline::Rectangle, frame, 1.0);
    let ghost = SpotlightHoleSample {
        weight: 0.0,
        ..hole(HoleOutline::Ellipse, frame, 1.0)
    };
    let mut holes = vec![ghost; 70];
    holes.push(real.clone());
    let with_ghosts = veil_mesh(&sample(holes), slide_rect(), 1.0);
    let alone = veil_mesh(&sample(vec![real]), slide_rect(), 1.0);
    assert_eq!(with_ghosts.vertices.len(), alone.vertices.len());
    assert!(with_ghosts.vertices.len() > 16, "the hole is cut out");
}

#[test]
fn tiny_hole_at_cover_scale_clears_the_slide() {
    // Under 2 px the runtime measures the hole as 1 px from its centre.
    let frame = Rect {
        x: 640.0,
        y: 360.0,
        w: 1.0,
        h: 1.0,
    };
    let cover = hole_scale_to_cover((640.5, 360.5), (0.5, 0.5), Size { w: 1280, h: 720 });
    let mesh = veil_mesh(
        &sample(vec![hole(HoleOutline::Ellipse, frame, cover)]),
        slide_rect(),
        1.0,
    );
    assert!(mesh.vertices.iter().all(|v| v.color.a() == 0));
}

#[test]
fn veil_vertex_cap_stays_near_64k() {
    // A veil is one mesh a frame: keep it light. 8 vertices per unit of slab work at most.
    const { assert!(MAX_VEIL_VERTICES <= 1 << 16) };
    assert_eq!(MAX_VEIL_VERTICES, 8 * crate::spotlight::MAX_SLAB_WORK);
}
