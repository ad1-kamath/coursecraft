//! Designer picture frames: layout rules, every kind paints, seeded shapes are stable,
//! and a few pixel checks. `COURSECRAFT_FRAME_SHEET=<path>` also writes a contact sheet.

use coursecraft_course::{Course, FrameKind};
use egui::{Rect, pos2};
use serde_json::{Value, json};

use crate::frame_layout::{
    MIN_CONTENT_FRACTION, blob_outline, frame_content_rect, frame_metrics, frame_outer_for_content,
    seed_for_id, torn_paper_outline,
};
use crate::offscreen::{RenderMode, RenderOptions, RgbaImage, encode_png, render_slide_rgba};
use crate::sample_picture::{SAMPLE_PICTURE_KEY, SampleMedia};

fn object(id: &str, kind: FrameKind, x: f32, y: f32, w: f32, h: f32, extra: Value) -> Value {
    let mut o = json!({
        "id": id,
        "frame": { "x": x, "y": y, "w": w, "h": h },
        "kind": { "type": "image", "src": SAMPLE_PICTURE_KEY, "alt": "Sample",
                  "frame": { "kind": kind.id() } }
    });
    if let Some(map) = extra.as_object() {
        for (k, v) in map {
            if k == "style" {
                if let Some(style) = v.as_object() {
                    for (sk, sv) in style {
                        if sk == "frame" {
                            for (fk, fv) in sv.as_object().into_iter().flatten() {
                                o["kind"]["frame"][fk] = fv.clone();
                            }
                        } else {
                            o["kind"][sk] = sv.clone();
                        }
                    }
                }
            } else {
                o[k] = v.clone();
            }
        }
    }
    o
}

fn course(w: u32, h: u32, objects: Vec<Value>) -> Course {
    course_on(w, h, "#FFFFFF", objects)
}

fn course_on(w: u32, h: u32, background: &str, objects: Vec<Value>) -> Course {
    let json = json!({
        "schema_version": 1, "id": "fr", "title": "Frames",
        "slide_size": { "w": w, "h": h },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "background": background, "duration_ms": 3000,
            "objects": objects
        }] }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn render(c: &Course, width: u32) -> RgbaImage {
    let opts = RenderOptions {
        width,
        mode: RenderMode::Player,
        layers: Vec::new(),
        at_ms: Some(1000),
    };
    render_slide_rgba(c, "slide1", &opts, &SampleMedia).expect("render")
}

fn px(img: &RgbaImage, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * img.width + x) * 4) as usize;
    [img.pixels[i], img.pixels[i + 1], img.pixels[i + 2]]
}

#[test]
fn the_content_rect_is_never_below_forty_percent_on_either_axis() {
    let sizes = [
        (400.0, 300.0),
        (1000.0, 40.0),
        (40.0, 1000.0),
        (30.0, 30.0),
        (6.0, 4.0),
        (3000.0, 20.0),
        (0.5, 0.5),
        (200.0, 200.0),
    ];
    for kind in FrameKind::ALL {
        for (w, h) in sizes {
            for thickness in [0.25, 1.0, 3.0, f32::NAN, 1.0e9] {
                let outer = Rect::from_min_size(pos2(10.0, 20.0), egui::vec2(w, h));
                let m = frame_metrics(kind, outer, thickness);
                if kind == FrameKind::GradientRing {
                    let min_side = outer.width().min(outer.height());
                    assert!(
                        (m.content.width() - m.content.height()).abs() < 1e-3,
                        "{kind:?} {w}x{h} t{thickness}: {:?}",
                        m.content
                    );
                    assert!(
                        (m.content.center().x - outer.center().x).abs() < 1e-3
                            && (m.content.center().y - outer.center().y).abs() < 1e-3,
                        "{kind:?} {w}x{h} t{thickness}: {:?}",
                        m.content
                    );
                    assert!(
                        m.content.width() >= min_side * MIN_CONTENT_FRACTION - 1e-3
                            && m.content.height() >= min_side * MIN_CONTENT_FRACTION - 1e-3,
                        "{kind:?} {w}x{h} t{thickness}: {:?}",
                        m.content
                    );
                } else {
                    assert!(
                        m.content.width() >= outer.width() * MIN_CONTENT_FRACTION - 1e-3,
                        "{kind:?} {w}x{h} t{thickness}: {:?}",
                        m.content
                    );
                    assert!(
                        m.content.height() >= outer.height() * MIN_CONTENT_FRACTION - 1e-3,
                        "{kind:?} {w}x{h} t{thickness}: {:?}",
                        m.content
                    );
                }
                assert!(outer.contains_rect(m.content.expand(-1e-3).intersect(m.content)));
                assert_eq!(m.content, frame_content_rect(kind, outer, thickness));
            }
        }
    }
}

#[test]
fn the_content_rect_scales_with_the_frame() {
    for kind in FrameKind::ALL {
        let small = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(160.0, 120.0));
        let big = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(480.0, 360.0));
        let a = frame_content_rect(kind, small, 1.0);
        let b = frame_content_rect(kind, big, 1.0);
        assert!((b.width() - a.width() * 3.0).abs() < 0.05, "{kind:?}");
        assert!((b.min.x - a.min.x * 3.0).abs() < 0.05, "{kind:?}");
    }
}

#[test]
fn a_frame_keeps_the_picture_inside_and_gives_it_less_room_than_no_frame() {
    let outer = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(400.0, 300.0));
    for kind in FrameKind::ALL {
        let c = frame_content_rect(kind, outer, 1.0);
        assert!(outer.contains_rect(c), "{kind:?}");
    }
    let mat = frame_content_rect(FrameKind::GalleryMat, outer, 1.0);
    assert!((mat.min.x - 33.0).abs() < 0.01, "{mat:?}");
    let thick = frame_content_rect(FrameKind::GalleryMat, outer, 2.0);
    assert!(thick.width() < mat.width());
}

#[test]
fn a_degenerate_rect_comes_back_unchanged() {
    for r in [
        Rect::from_min_size(pos2(5.0, 5.0), egui::vec2(0.0, 10.0)),
        Rect::from_min_size(pos2(f32::NAN, 5.0), egui::vec2(10.0, 10.0)),
    ] {
        let m = frame_metrics(FrameKind::Phone, r, 1.0);
        assert_eq!(m.unit, 0.0);
    }
}

#[test]
fn seeded_shapes_are_stable_and_follow_the_seed() {
    assert_eq!(seed_for_id("pic-1"), seed_for_id("pic-1"));
    assert_ne!(seed_for_id("pic-1"), seed_for_id("pic-2"));
    // A fixed value pins the hash across toolchains.
    assert_eq!(seed_for_id("a"), 0xaf63_dc4c_8601_ec8c);
    let r = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(300.0, 200.0));
    let a = blob_outline(r, seed_for_id("x"));
    assert_eq!(a, blob_outline(r, seed_for_id("x")));
    assert_ne!(a, blob_outline(r, seed_for_id("y")));
    for (x, y) in &a {
        let (dx, dy) = ((x - 150.0) / 150.0, (y - 100.0) / 100.0);
        assert!(dx * dx + dy * dy <= 1.0001, "inside the ellipse");
        assert!(dx * dx + dy * dy >= 0.5, "never pinched");
    }
    let t = torn_paper_outline(r, 200.0, seed_for_id("x"));
    assert_eq!(t, torn_paper_outline(r, 200.0, seed_for_id("x")));
    assert_ne!(t, torn_paper_outline(r, 200.0, seed_for_id("y")));
    assert!(t.len() >= 16 && t.len() <= 400);
    for (x, y) in &t {
        assert!((0.0..=300.0).contains(x) && (0.0..=200.0).contains(y));
    }
    // The same object id gives the same pixels in two renders.
    let c = course(
        400,
        300,
        vec![object(
            "same",
            FrameKind::TornPaper,
            50.0,
            50.0,
            300.0,
            200.0,
            json!({}),
        )],
    );
    assert_eq!(render(&c, 400).pixels, render(&c, 400).pixels);
}

#[test]
fn every_frame_paints_with_turns_flips_dimming_and_hostile_sizes() {
    for kind in FrameKind::ALL {
        for (x, y, w, h, rot, flip) in [
            (100.0, 100.0, 300.0, 200.0, 0.0, false),
            (100.0, 100.0, 300.0, 200.0, 37.0, true),
            (100.0, 100.0, 40.0, 30.0, 90.0, false),
            (100.0, 100.0, 1.0, 1.0, 0.0, true),
            (100.0, 100.0, 0.0, 0.0, 12.0, false),
            (100.0, 100.0, 0.001, 700.0, 0.0, false),
            (100.0, 100.0, 4000.0, 2.0, 0.0, false),
            (-300.0, -300.0, 900.0, 900.0, 200.0, false),
            (100.0, 100.0, 99999.0, 99999.0, 10.0, true),
        ] {
            let thicknesses: &[f32] = if w == 300.0 {
                &[0.25, 1.0, 3.0]
            } else {
                &[1.0]
            };
            for &thickness in thicknesses {
                let c = course(
                    640,
                    480,
                    vec![object(
                        "p",
                        kind,
                        x,
                        y,
                        w,
                        h,
                        json!({ "rotation": rot, "flip_h": flip, "flip_v": flip,
                                "style": { "frame": { "thickness": thickness },
                                           "soft_edge": 1.0e9,
                                           "reflection": { "size": 1.0, "opacity": 1.0, "gap": 5 } } }),
                    )],
                );
                let _ = render(&c, 320);
            }
        }
    }
}

#[test]
fn a_frame_changes_the_pixels_and_the_picture_sits_in_the_content_rect() {
    let plain = course(
        400,
        300,
        vec![json!({
            "id": "p", "frame": { "x": 50, "y": 50, "w": 300, "h": 200 },
            "kind": { "type": "image", "src": SAMPLE_PICTURE_KEY, "alt": "Sample" }
        })],
    );
    let framed = course(
        400,
        300,
        vec![object(
            "p",
            FrameKind::GalleryMat,
            50.0,
            50.0,
            300.0,
            200.0,
            json!({}),
        )],
    );
    let (a, b) = (render(&plain, 400), render(&framed, 400));
    assert_ne!(a.pixels, b.pixels);
    // Gallery mat: moulding is dark at the very edge, the mat off-white just inside it,
    // and the picture (blue sky) starts at the content rect, 22 px in.
    let edge = px(&b, 52, 150);
    assert!(edge[0] < 90, "dark moulding: {edge:?}");
    let mat = px(&b, 50 + 14, 150);
    assert!(mat[0] > 225 && mat[1] > 220, "mat: {mat:?}");
    let sky = px(&b, 200, 50 + 25);
    assert!(sky[2] > sky[0] + 40, "blue sky inside the mat: {sky:?}");
    // Without a frame the sky starts at the object's top edge.
    assert!(px(&a, 200, 52)[2] > px(&a, 200, 52)[0] + 40);
}

#[test]
fn the_frame_colour_and_accent_change_what_is_drawn() {
    let base = |style: Value| {
        render(
            &course(
                400,
                300,
                vec![object(
                    "p",
                    FrameKind::OffsetBlock,
                    40.0,
                    40.0,
                    300.0,
                    200.0,
                    json!({ "style": style }),
                )],
            ),
            400,
        )
    };
    let red = base(json!({ "frame": { "accent": "#D01010" } }));
    let green = base(json!({ "frame": { "accent": "#10A030" } }));
    // The block shows to the right of the picture (picture ends at x = 40 + 300 - 18).
    let (r, g) = (px(&red, 335, 150), px(&green, 335, 150));
    assert!(r[0] > 150 && r[1] < 80, "{r:?}");
    assert!(g[1] > 120 && g[0] < 80, "{g:?}");
}

#[test]
fn a_neon_frame_has_a_dark_plate_and_a_bright_line() {
    let c = course(
        400,
        300,
        vec![object(
            "p",
            FrameKind::Neon,
            50.0,
            50.0,
            300.0,
            200.0,
            json!({ "style": { "frame": { "accent": "#00E0FF" } } }),
        )],
    );
    let img = render(&c, 400);
    assert!(px(&img, 53, 53)[0] < 60, "plate: {:?}", px(&img, 53, 53));
    let line = (60..90)
        .map(|x| px(&img, x, 150))
        .max_by_key(|p| u32::from(p[1]) + u32::from(p[2]));
    let line = line.expect("pixels");
    assert!(line[2] > 200, "bright accent line: {line:?}");
}

#[test]
fn gradient_ring_is_a_centred_circle_on_a_wide_frame() {
    let c = course_on(
        400,
        280,
        "#FFFFFF",
        vec![object(
            "p",
            FrameKind::GradientRing,
            50.0,
            50.0,
            300.0,
            180.0,
            json!({ "style": { "frame": { "accent": "#0080FF" } } }),
        )],
    );
    let img = render(&c, 400);
    // Outside the centred 180x180 circle (x in 110..290) stays white.
    assert_eq!(px(&img, 60, 140), [255, 255, 255]);
    assert_eq!(px(&img, 340, 140), [255, 255, 255]);
    // On the ring itself (radius 90, inner 83.7 around centre 200,140 -> x = 113).
    let ring = px(&img, 113, 140);
    assert_ne!(ring, [255, 255, 255]);
    assert!(ring[2] > ring[0], "ring should be coloured: {ring:?}");
}

#[test]
fn frame_outer_for_content_round_trips_and_never_diverges_for_gradient_ring() {
    let square = Rect::from_min_size(pos2(80.0, 60.0), egui::vec2(160.0, 160.0));
    for thickness in [0.25, 1.0, 3.0] {
        let outer = frame_outer_for_content(FrameKind::GradientRing, square, thickness);
        let recovered = frame_content_rect(FrameKind::GradientRing, outer, thickness);
        assert!(
            (recovered.min.x - square.min.x).abs() < 1e-2
                && (recovered.min.y - square.min.y).abs() < 1e-2
                && (recovered.max.x - square.max.x).abs() < 1e-2
                && (recovered.max.y - square.max.y).abs() < 1e-2,
            "thickness {thickness}: outer={outer:?}, recovered={recovered:?}, expected={square:?}"
        );
    }

    for (w, h) in [(300.0_f32, 180.0_f32), (140.0, 200.0)] {
        let content = Rect::from_min_size(pos2(50.0, 40.0), egui::vec2(w, h));
        let outer = frame_outer_for_content(FrameKind::GradientRing, content, 1.0);
        assert!(
            (outer.width() - outer.height()).abs() < 1e-3,
            "expected square outer for {w}x{h}: {outer:?}"
        );
        assert!(
            outer.width() < 250.0,
            "outer should not diverge for {w}x{h}: {outer:?}"
        );
        assert!(
            (outer.center().x - content.center().x).abs() < 1e-3
                && (outer.center().y - content.center().y).abs() < 1e-3,
            "outer should stay centred on content for {w}x{h}: {outer:?}"
        );
        let recovered = frame_content_rect(FrameKind::GradientRing, outer, 1.0);
        let min_side = w.min(h);
        assert!(
            (recovered.width() - min_side).abs() < 1e-2
                && (recovered.height() - min_side).abs() < 1e-2,
            "expected square content of side {min_side} for {w}x{h}: {recovered:?}"
        );
    }
}

#[test]
fn tape_corners_draws_warm_translucent_tape_over_the_top_corners() {
    let outer = Rect::from_min_size(pos2(50.0, 50.0), egui::vec2(300.0, 200.0));
    let c = course(
        400,
        300,
        vec![object(
            "p",
            FrameKind::TapeCorners,
            outer.min.x,
            outer.min.y,
            outer.width(),
            outer.height(),
            json!({ "style": { "frame": { "accent": "#0040FF" } } }),
        )],
    );
    let img = render(&c, 400);
    // Tape centres at top-left (54, 54) and top-right (346, 54) sit over the white border:
    // each must be visibly tinted away from pure white, warm off-white, and not saturated blue.
    for (label, x, y) in [("top-left", 54, 54), ("top-right", 346, 54)] {
        let tape = px(&img, x, y);
        assert!(
            tape[0] < 245 && tape[0] > 180 && tape[1] > 180 && tape[2].saturating_sub(tape[0]) < 40,
            "{label} tape should be warm translucent off-white over paper: {tape:?}"
        );
    }
    // Place an unframed photo at the exact content rect so UVs match identically.
    let content = frame_content_rect(FrameKind::TapeCorners, outer, 1.0);
    let plain = course(
        400,
        300,
        vec![json!({
            "id": "p",
            "frame": {
                "x": content.min.x,
                "y": content.min.y,
                "w": content.width(),
                "h": content.height()
            },
            "kind": { "type": "image", "src": SAMPLE_PICTURE_KEY, "alt": "Sample" }
        })],
    );
    let plain_img = render(&plain, 400);
    for (label, x, y) in [("top-left", 60, 58), ("top-right", 340, 58)] {
        let covered = px(&img, x, y);
        let uncovered = px(&plain_img, x, y);
        assert!(
            covered[0].abs_diff(uncovered[0]) > 25,
            "{label} corner of photo should be visibly altered by warm tape: covered={covered:?}, plain={uncovered:?}"
        );
    }
    let mid = px(&img, 200, 58);
    let mid_plain = px(&plain_img, 200, 58);
    assert!(
        mid[0].abs_diff(mid_plain[0]) <= 2
            && mid[1].abs_diff(mid_plain[1]) <= 2
            && mid[2].abs_diff(mid_plain[2]) <= 2,
        "uncovered middle-top of photo should match plain photo: framed={mid:?}, plain={mid_plain:?}"
    );
}

#[test]
fn photo_stack_back_prints_peek_out_on_two_sides() {
    // Dark background ensures the front card's dark drop shadow can never brighten pixels to paper.
    let c = course_on(
        400,
        300,
        "#203050",
        vec![object(
            "p",
            FrameKind::PhotoStack,
            50.0,
            50.0,
            300.0,
            200.0,
            json!({}),
        )],
    );
    let img = render(&c, 400);
    // Front card spans (66, 66)..(334, 234). Sample points squarely on both rotated back prints:
    // -4 deg back print peeks out on left (62, 150) and top (260, 61);
    // +3 deg back print peeks out on right (338, 150) and bottom (280, 239).
    for (label, x, y) in [
        ("left peek (-4 deg)", 62, 150),
        ("top peek (-4 deg)", 260, 61),
        ("right peek (+3 deg)", 338, 150),
        ("bottom peek (+3 deg)", 280, 239),
    ] {
        let p = px(&img, x, y);
        assert!(
            p[0] > 180 && p[1] > 180 && p[2] > 180,
            "{label} at ({x}, {y}) should show bright paper over dark background: {p:?}"
        );
    }
}

#[test]
fn soft_card_has_a_visible_subtle_shadow_below_the_card() {
    let c = course_on(
        400,
        300,
        "#FFFFFF",
        vec![object(
            "p",
            FrameKind::SoftCard,
            50.0,
            50.0,
            300.0,
            200.0,
            json!({}),
        )],
    );
    let img = render(&c, 400);
    let shadow = px(&img, 200, 258);
    assert!(
        shadow[0] < 248 && shadow[0] > 180,
        "expected subtle visible shadow below card: {shadow:?}"
    );
}

#[test]
fn neon_has_visible_wide_accent_glow_and_bright_inner_line() {
    let c = course_on(
        400,
        300,
        "#FFFFFF",
        vec![object(
            "p",
            FrameKind::Neon,
            50.0,
            50.0,
            300.0,
            200.0,
            json!({ "style": { "frame": { "accent": "#00E0FF" } } }),
        )],
    );
    let img = render(&c, 400);
    let halo = px(&img, 44, 150);
    assert!(
        halo[0] < 252 && halo[2] > halo[0],
        "expected wide tinted glow outside plate: {halo:?}"
    );
    let core = (56..68)
        .map(|x| px(&img, x, 150))
        .max_by_key(|p| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]))
        .expect("pixels");
    assert!(
        core[0] > 140 && core[2] > 230,
        "expected bright inner core line: {core:?}"
    );
}

fn classic_object(id: &str, x: f32, y: f32, w: f32, h: f32, style: Value) -> Value {
    let mut obj = json!({
        "id": id,
        "frame": { "x": x, "y": y, "w": w, "h": h },
        "kind": { "type": "image", "src": SAMPLE_PICTURE_KEY, "alt": "Sample" }
    });
    if let Some(src) = style.as_object() {
        for (k, v) in src {
            if k == "shadow" || k == "glow" {
                obj[k] = v.clone();
            } else {
                obj["kind"][k] = v.clone();
            }
        }
    }
    obj
}

#[test]
fn the_contact_sheet_is_written_when_asked() {
    let Ok(path) = std::env::var("COURSECRAFT_FRAME_SHEET") else {
        return;
    };
    let (cw, ch, gap) = (240.0_f32, 170.0_f32, 40.0_f32);
    let mut objects = Vec::new();
    // Rows 1-3: all 18 Designer frames.
    for (i, kind) in FrameKind::ALL.iter().enumerate() {
        let (col, row) = ((i % 6) as f32, (i / 6) as f32);
        objects.push(object(
            &format!("f{i}"),
            *kind,
            gap + col * (cw + gap),
            gap + row * (ch + gap),
            cw,
            ch,
            json!({}),
        ));
    }
    // Rows 4-5: the 12 Classic row styles.
    let accent = "#2B6CB0";
    let classics = [
        json!({
            "outline": { "color": "#FFFFFF", "width": 10.0 },
            "shadow": { "color": "#00000059", "offset_x": 0.0, "offset_y": 3.0, "blur": 9.0 }
        }),
        json!({ "outline": { "color": "#1B1B1F", "width": 18.0 } }),
        json!({ "soft_edge": 24.0 }),
        json!({
            "shape": "rounded_rectangle",
            "reflection": { "size": 0.45, "opacity": 0.45, "gap": 4.0, "blur": 0.0 }
        }),
        json!({ "shape": "ellipse", "soft_edge": 22.0 }),
        json!({ "shadow": { "color": "#00000066", "offset_x": 6.0, "offset_y": 6.0, "blur": 10.0 } }),
        json!({ "shadow": { "color": "#00000073", "offset_x": 0.0, "offset_y": 0.0, "blur": 24.0 } }),
        json!({ "outline": { "color": "#333333", "width": 6.0, "dash": "dash" } }),
        json!({ "glow": { "color": accent, "size": 16.0 } }),
        json!({
            "shape": "rounded_rectangle",
            "outline": { "color": accent, "width": 6.0 }
        }),
        json!({
            "shape": "ellipse",
            "outline": { "color": "#FFFFFF", "width": 10.0 },
            "shadow": { "color": "#00000059", "offset_x": 0.0, "offset_y": 4.0, "blur": 12.0 }
        }),
        json!({ "reflection": { "size": 0.5, "opacity": 0.5, "gap": 0.0, "blur": 0.0 } }),
    ];
    for (i, style) in classics.into_iter().enumerate() {
        let (col, row) = ((i % 6) as f32, 3.0 + (i / 6) as f32);
        objects.push(classic_object(
            &format!("cl{i}"),
            gap + col * (cw + gap),
            gap + row * (ch + gap),
            cw,
            ch,
            style,
        ));
    }
    // Row 6: awkward cases.
    let y = gap + 5.0 * (ch + gap);
    let cases: [(FrameKind, f32, f32, f32, Value); 6] = [
        (
            FrameKind::InstantPhoto,
            200.0,
            170.0,
            0.0,
            json!({ "rotation": 10 }),
        ),
        (
            FrameKind::Laptop,
            240.0,
            170.0,
            0.0,
            json!({ "flip_h": true }),
        ),
        (FrameKind::Stamp, 70.0, 50.0, 0.0, json!({})),
        (FrameKind::Phone, 100.0, 190.0, 0.0, json!({})),
        (FrameKind::FilmStrip, 240.0, 60.0, 0.0, json!({})),
        (
            FrameKind::SoftCard,
            240.0,
            170.0,
            0.0,
            json!({ "style": { "frame": { "thickness": 2.0 }, "soft_edge": 14 } }),
        ),
    ];
    for (i, (kind, w, h, _, extra)) in cases.into_iter().enumerate() {
        objects.push(object(
            &format!("c{i}"),
            kind,
            gap + i as f32 * (cw + gap),
            y,
            w,
            h,
            extra,
        ));
    }
    let c = course_on(1720, 1340, "#E4E9F0", objects);
    let img = render(&c, 3440);
    std::fs::write(path, encode_png(&img).expect("png")).expect("write");
}

#[test]
fn hit_testing_a_framed_picture_uses_the_content_rect() {
    let outer = Rect::from_min_size(pos2(50.0, 50.0), egui::vec2(300.0, 200.0));
    let c = course(
        400,
        300,
        vec![
            object(
                "p",
                FrameKind::GalleryMat,
                50.0,
                50.0,
                300.0,
                200.0,
                json!({}),
            ),
            object(
                "rot",
                FrameKind::GalleryMat,
                50.0,
                50.0,
                300.0,
                200.0,
                json!({ "rotation": 90.0 }),
            ),
        ],
    );
    let player = coursecraft_logic::Player::new(&c).expect("player");
    let items = crate::compose::compose(&player);
    let content = frame_content_rect(FrameKind::GalleryMat, outer, 1.0);

    let plain = &items[0];
    assert!(crate::compose::item_hit_test(plain, content.center()));
    assert!(
        !crate::compose::item_hit_test(plain, pos2(outer.min.x + 5.0, outer.center().y)),
        "outer mat margin should not hit"
    );

    // Rotated 90 deg around outer.center(): rotated outer spans x in [100..300], y in [0..300],
    // while rotated content spans x in [122..278], y in [22..278].
    let rotated = &items[1];
    let rotated_margin = pos2(
        outer.center().x + outer.height() * 0.5 - 5.0,
        outer.center().y,
    );
    let rotated_content = pos2(
        outer.center().x,
        outer.center().y - content.width() * 0.5 + 5.0,
    );
    assert!(outer.contains(crate::compose::item_local_point(rotated, rotated_margin)));
    assert!(!outer.contains(rotated_content));
    assert!(crate::compose::item_hit_test(rotated, outer.center()));
    assert!(
        crate::compose::item_hit_test(rotated, rotated_content),
        "rotated content area outside unrotated outer should hit"
    );
    assert!(
        !crate::compose::item_hit_test(rotated, rotated_margin),
        "rotated outer mat margin should not hit"
    );
}

#[test]
fn focus_ring_on_a_framed_picture_wraps_the_content_rect() {
    let outer = Rect::from_min_size(pos2(50.0, 50.0), egui::vec2(300.0, 200.0));
    let json = json!({
        "schema_version": 1, "id": "fr", "title": "Focus",
        "slide_size": { "w": 400, "h": 300 },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "duration_ms": 3000,
            "objects": [object("p", FrameKind::GalleryMat, 50.0, 50.0, 300.0, 200.0, json!({}))],
            "triggers": [{
                "when": { "event": "click", "object": "p" },
                "action": { "action": "jump_to_slide", "target": "next" }
            }]
        }] }]
    });
    let c = Course::from_json(&json.to_string()).expect("valid course");
    let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0));
    let transform = crate::layout::SlideTransform::fit(screen, c.slide_size).expect("fit");
    let player = coursecraft_logic::Player::new(&c).expect("player");
    let mut focus = crate::focus::FocusManager::new();
    focus.rebuild(&player, false, false, false);
    assert_eq!(
        focus.focused(),
        Some(&crate::focus::FocusTarget::Object("p".into()))
    );
    let items = crate::compose::compose(&player);
    let ctx = egui::Context::default();
    let raw = egui::RawInput {
        screen_rect: Some(screen),
        events: vec![egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    let mut drawer = false;
    let full = ctx.run_ui(raw, |ui| {
        focus.update(ui, &player, true, false, &mut drawer, None);
        focus.paint(ui, &player, &items, Some(&transform));
    });
    full.drop_without_applying_deltas();

    let ring = focus.ring_rect().expect("focus ring painted");
    let expected = transform.to_screen_rect(frame_content_rect(FrameKind::GalleryMat, outer, 1.0));
    assert!(
        (ring.min.x - expected.min.x).abs() < 0.5
            && (ring.min.y - expected.min.y).abs() < 0.5
            && (ring.max.x - expected.max.x).abs() < 0.5
            && (ring.max.y - expected.max.y).abs() < 0.5,
        "expected content ring {expected:?}, got {ring:?}"
    );
    assert!(ring.width() < outer.width() && ring.height() < outer.height());
}

#[test]
fn missing_framed_picture_draws_placeholder_inside_the_content_rect() {
    struct NoMedia;
    impl crate::media::MediaSource for NoMedia {
        fn get(&self, _key: &str) -> crate::media::MediaFetch {
            crate::media::MediaFetch::Missing
        }
    }
    let c = course(
        400,
        300,
        vec![object(
            "p",
            FrameKind::GalleryMat,
            50.0,
            50.0,
            300.0,
            200.0,
            json!({}),
        )],
    );
    let opts = RenderOptions {
        width: 400,
        mode: RenderMode::Player,
        layers: Vec::new(),
        at_ms: Some(1000),
    };
    let img = render_slide_rgba(&c, "slide1", &opts, &NoMedia).expect("render");
    // Outer moulding and mat still paint.
    let edge = px(&img, 52, 150);
    assert!(edge[0] < 90, "dark moulding: {edge:?}");
    let mat = px(&img, 50 + 14, 150);
    assert!(mat[0] > 225 && mat[1] > 220, "mat: {mat:?}");
    // Placeholder sits inside content rect (not white slide background).
    let content = frame_content_rect(
        FrameKind::GalleryMat,
        Rect::from_min_size(pos2(50.0, 50.0), egui::vec2(300.0, 200.0)),
        1.0,
    );
    let inside = px(&img, content.min.x as u32 + 4, content.min.y as u32 + 4);
    assert_ne!(inside, [255, 255, 255], "placeholder inside content rect");
}
