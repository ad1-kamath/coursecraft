//! Regression tests for M100 s17d: Lottie exact masks, track mattes, and embedded pictures.

use std::collections::HashMap;
use std::sync::Arc;

use coursecraft_course::Course;
use serde_json::{Value, json};

use crate::lottie::{
    LottieMaskMode, MAX_MASK_POLYGONS, decode_embedded_images_with_limits, frame_cache_key,
    info_of, paint_composition, parse_lottie, render_composition_cached,
    render_composition_cached_with_extras,
};
use crate::media::{MediaCache, MediaFetch, MediaSource};
use crate::offscreen::{RenderMode, RenderOptions, RgbaImage, encode_png, render_slide_rgba};

struct MapSource(HashMap<String, Vec<u8>>);

impl MediaSource for MapSource {
    fn get(&self, src: &str) -> MediaFetch {
        match self.0.get(src) {
            Some(bytes) => MediaFetch::Ready(Arc::from(bytes.as_slice())),
            None => MediaFetch::Missing,
        }
    }
}

fn render_lottie_slide(lottie_json: &[u8], w: u32, h: u32, at_ms: Option<u32>) -> RgbaImage {
    let mut files = HashMap::new();
    files.insert("anim.json".to_string(), lottie_json.to_vec());
    let src = MapSource(files);
    let course_json = json!({
        "schema_version": 1,
        "id": "m100-s17d",
        "title": "Lottie test",
        "slide_size": { "w": w, "h": h },
        "scenes": [{
            "id": "s1",
            "title": "Scene",
            "slides": [{
                "id": "slide1",
                "title": "Slide",
                "background": "#00000000",
                "duration_ms": 5000,
                "objects": [{
                    "id": "lot",
                    "kind": { "type": "lottie", "src": "anim.json", "autoplay": true, "loop": false },
                    "frame": { "x": 0, "y": 0, "w": w, "h": h }
                }]
            }]
        }]
    });
    let course = Course::from_json(&course_json.to_string()).expect("valid course");
    let opts = RenderOptions {
        width: w,
        mode: RenderMode::Player,
        layers: Vec::new(),
        at_ms,
    };
    render_slide_rgba(&course, "slide1", &opts, &src).expect("offscreen render")
}

fn pixel(img: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let idx = ((y * img.width + x) * 4) as usize;
    [
        img.pixels[idx],
        img.pixels[idx + 1],
        img.pixels[idx + 2],
        img.pixels[idx + 3],
    ]
}

fn rect_shape_layer(ind: u32, r: f64, g: f64, b: f64, masks: Value) -> Value {
    let mut layer = json!({
        "ddd": 0,
        "ind": ind,
        "ty": 4,
        "nm": format!("Rect{ind}"),
        "sr": 1,
        "ks": {
            "a": {"a": 0, "k": [0, 0]},
            "p": {"a": 0, "k": [100, 100]},
            "s": {"a": 0, "k": [100, 100]},
            "r": {"a": 0, "k": 0},
            "o": {"a": 0, "k": 100}
        },
        "ao": 0,
        "shapes": [{
            "ty": "gr",
            "it": [
                {"ty": "rc", "d": 1, "s": {"a": 0, "k": [200, 200]}, "p": {"a": 0, "k": [0, 0]}, "r": {"a": 0, "k": 0}},
                {"ty": "fl", "c": {"a": 0, "k": [r, g, b, 1]}, "o": {"a": 0, "k": 100}, "r": 1},
                {"ty": "tr", "p": {"a": 0, "k": [0, 0]}, "a": {"a": 0, "k": [0, 0]}, "s": {"a": 0, "k": [100, 100]}, "r": {"a": 0, "k": 0}, "o": {"a": 0, "k": 100}}
            ]
        }],
        "ip": 0,
        "op": 30,
        "st": 0,
        "bm": 0
    });
    if !masks.is_null() {
        layer["masksProperties"] = masks;
    }
    layer
}

fn circle_mask_vertices(cx: f64, cy: f64, radius: f64) -> Value {
    // 4-point cubic bezier circle centered at (cx, cy) in layer-local coords (layer p is [100, 100]).
    let k = radius * 0.552_284_749_8;
    json!({
        "c": true,
        "v": [[cx, cy - radius], [cx + radius, cy], [cx, cy + radius], [cx - radius, cy]],
        "i": [[-k, 0], [0, -k], [k, 0], [0, k]],
        "o": [[k, 0], [0, k], [-k, 0], [0, -k]]
    })
}

fn poly_mask_vertices(pts: &[[f64; 2]]) -> Value {
    let zeros: Vec<[f64; 2]> = vec![[0.0, 0.0]; pts.len()];
    json!({
        "c": true,
        "v": pts,
        "i": zeros,
        "o": zeros
    })
}

fn lottie_doc(w: u32, h: u32, layers: Value, assets: Value) -> Vec<u8> {
    json!({
        "v": "5.5.7",
        "fr": 30,
        "ip": 0,
        "op": 30,
        "w": w,
        "h": h,
        "nm": "test",
        "ddd": 0,
        "assets": assets,
        "layers": layers
    })
    .to_string()
    .into_bytes()
}

#[test]
fn m100_s17d_circular_and_concave_mask_clips_to_exact_shape_not_bbox() {
    // 1. Circle centered at (0, 0) in layer space (= (100, 100) on 200x200 canvas), radius 80.
    // Bbox corners at (25, 25) and (175, 175) are INSIDE the circle's bbox [20..180]^2
    // (distance from (100, 100) is ~106 > 80), so they MUST be transparent!
    let circle_mask = json!([{
        "mode": "a",
        "inv": false,
        "pt": { "a": 0, "k": circle_mask_vertices(0.0, 0.0, 80.0) },
        "o": { "a": 0, "k": 100 }
    }]);
    let bytes = lottie_doc(
        200,
        200,
        json!([rect_shape_layer(1, 1.0, 0.0, 0.0, circle_mask)]),
        json!([]),
    );
    let img = render_lottie_slide(&bytes, 200, 200, Some(0));

    let center = pixel(&img, 100, 100);
    assert!(
        center[0] > 230 && center[1] < 20 && center[3] > 230,
        "center inside circle must be red: {center:?}"
    );
    let bbox_corner = pixel(&img, 28, 28);
    assert_eq!(
        bbox_corner,
        [255, 255, 255, 255],
        "bbox corner outside circle must be background white: {bbox_corner:?}"
    );

    // 2. Concave L-shape mask in layer space [-80..80]^2 with top-right notch [0..80, -80..0] cut out.
    let l_shape = poly_mask_vertices(&[
        [-80.0, -80.0],
        [0.0, -80.0],
        [0.0, 0.0],
        [80.0, 0.0],
        [80.0, 80.0],
        [-80.0, 80.0],
    ]);
    let l_mask = json!([{
        "mode": "a",
        "inv": false,
        "pt": { "a": 0, "k": l_shape },
        "o": { "a": 0, "k": 100 }
    }]);
    let bytes = lottie_doc(
        200,
        200,
        json!([rect_shape_layer(1, 1.0, 0.0, 0.0, l_mask)]),
        json!([]),
    );
    let img = render_lottie_slide(&bytes, 200, 200, Some(0));

    let inside_arm = pixel(&img, 60, 60);
    assert!(
        inside_arm[0] > 230 && inside_arm[1] < 20 && inside_arm[3] > 230,
        "inside L-shape arm must be red: {inside_arm:?}"
    );
    let notch = pixel(&img, 140, 60);
    assert_eq!(
        notch,
        [255, 255, 255, 255],
        "concave notch inside bbox must be background white: {notch:?}"
    );
}

#[test]
fn m100_s17d_mask_modes_add_subtract_intersect_inverted_opacity_and_animated() {
    // A: Add two overlapping circles with opacity 50%: union must not double-blend in the overlap!
    let left_circle = circle_mask_vertices(-30.0, 0.0, 50.0);
    let right_circle = circle_mask_vertices(30.0, 0.0, 50.0);
    let add_masks = json!([
        { "mode": "a", "inv": false, "pt": { "a": 0, "k": left_circle }, "o": { "a": 0, "k": 50 } },
        { "mode": "a", "inv": false, "pt": { "a": 0, "k": right_circle }, "o": { "a": 0, "k": 50 } }
    ]);
    let add_bytes = lottie_doc(
        200,
        200,
        json!([rect_shape_layer(1, 1.0, 0.0, 0.0, add_masks)]),
        json!([]),
    );
    let add_img = render_lottie_slide(&add_bytes, 200, 200, Some(0));
    let left_only = pixel(&add_img, 40, 100);
    let overlap = pixel(&add_img, 100, 100);
    let right_only = pixel(&add_img, 160, 100);
    assert!(
        (100..=155).contains(&left_only[1]),
        "left circle ~50% red over white: {left_only:?}"
    );
    assert!(
        (100..=155).contains(&right_only[1]),
        "right circle ~50% red over white: {right_only:?}"
    );
    assert!(
        (overlap[1] as i32 - left_only[1] as i32).abs() <= 20,
        "Add overlap should not double-blend: overlap={overlap:?}, left={left_only:?}"
    );

    // B: Subtract cuts a hole out of a filled layer.
    let hole = poly_mask_vertices(&[[-40.0, -40.0], [40.0, -40.0], [40.0, 40.0], [-40.0, 40.0]]);
    let sub_masks = json!([
        { "mode": "s", "inv": false, "pt": { "a": 0, "k": hole }, "o": { "a": 0, "k": 100 } }
    ]);
    let sub_bytes = lottie_doc(
        200,
        200,
        json!([rect_shape_layer(1, 1.0, 0.0, 0.0, sub_masks)]),
        json!([]),
    );
    let sub_img = render_lottie_slide(&sub_bytes, 200, 200, Some(0));
    assert_eq!(
        pixel(&sub_img, 100, 100),
        [255, 255, 255, 255],
        "subtracted center must be background white"
    );
    assert!(
        pixel(&sub_img, 20, 20)[1] < 20,
        "outside subtracted hole must remain red"
    );

    // C: Intersect keeps only overlap of two squares.
    let sq1 = poly_mask_vertices(&[[-60.0, -60.0], [20.0, -60.0], [20.0, 60.0], [-60.0, 60.0]]);
    let sq2 = poly_mask_vertices(&[[-20.0, -60.0], [60.0, -60.0], [60.0, 60.0], [-20.0, 60.0]]);
    let inter_masks = json!([
        { "mode": "a", "inv": false, "pt": { "a": 0, "k": sq1 }, "o": { "a": 0, "k": 100 } },
        { "mode": "i", "inv": false, "pt": { "a": 0, "k": sq2 }, "o": { "a": 0, "k": 100 } }
    ]);
    let inter_bytes = lottie_doc(
        200,
        200,
        json!([rect_shape_layer(1, 1.0, 0.0, 0.0, inter_masks)]),
        json!([]),
    );
    let inter_img = render_lottie_slide(&inter_bytes, 200, 200, Some(0));
    assert!(
        pixel(&inter_img, 100, 100)[1] < 20,
        "overlap [80..120] must be red"
    );
    assert_eq!(
        pixel(&inter_img, 60, 100),
        [255, 255, 255, 255],
        "left-only [40..80] must be clipped"
    );
    assert_eq!(
        pixel(&inter_img, 140, 100),
        [255, 255, 255, 255],
        "right-only [120..160] must be clipped"
    );

    // D: Inverted mask keeps outside and cuts inside.
    let inv_masks = json!([
        { "mode": "a", "inv": true, "pt": { "a": 0, "k": hole }, "o": { "a": 0, "k": 100 } }
    ]);
    let inv_bytes = lottie_doc(
        200,
        200,
        json!([rect_shape_layer(1, 1.0, 0.0, 0.0, inv_masks)]),
        json!([]),
    );
    let inv_img = render_lottie_slide(&inv_bytes, 200, 200, Some(0));
    assert_eq!(
        pixel(&inv_img, 100, 100),
        [255, 255, 255, 255],
        "inverted mask interior must be background white"
    );
    assert!(
        pixel(&inv_img, 20, 20)[1] < 20,
        "inverted mask exterior must be red"
    );

    // E: Animated mask path moving from left half (frame 0) to right half (frame 10 = 333 ms at 30fps).
    let left_half = poly_mask_vertices(&[
        [-100.0, -100.0],
        [0.0, -100.0],
        [0.0, 100.0],
        [-100.0, 100.0],
    ]);
    let right_half =
        poly_mask_vertices(&[[0.0, -100.0], [100.0, -100.0], [100.0, 100.0], [0.0, 100.0]]);
    let anim_masks = json!([{
        "mode": "a",
        "inv": false,
        "pt": {
            "a": 1,
            "k": [
                { "t": 0, "s": [left_half], "h": 1 },
                { "t": 10, "s": [right_half], "h": 1 }
            ]
        },
        "o": { "a": 0, "k": 100 }
    }]);
    let anim_bytes = lottie_doc(
        200,
        200,
        json!([rect_shape_layer(1, 1.0, 0.0, 0.0, anim_masks)]),
        json!([]),
    );
    let img_f0 = render_lottie_slide(&anim_bytes, 200, 200, Some(0));
    assert!(
        pixel(&img_f0, 40, 100)[1] < 20,
        "frame 0: left half visible (red)"
    );
    assert_eq!(
        pixel(&img_f0, 160, 100),
        [255, 255, 255, 255],
        "frame 0: right half clipped"
    );

    let img_f10 = render_lottie_slide(&anim_bytes, 200, 200, Some(400));
    assert_eq!(
        pixel(&img_f10, 40, 100),
        [255, 255, 255, 255],
        "frame 10+: left half clipped"
    );
    assert!(
        pixel(&img_f10, 160, 100)[1] < 20,
        "frame 10+: right half visible (red)"
    );

    // Verify parse_lottie extracted exact mask modes too.
    let (_, extras) = parse_lottie(&inter_bytes).expect("parse_lottie");
    assert_eq!(extras.root_layer_masks[0][0].mode, LottieMaskMode::Add);
    assert_eq!(
        extras.root_layer_masks[0][1].mode,
        LottieMaskMode::Intersect
    );
}

#[test]
fn m100_s17d_track_matte_alpha_and_inverted_alpha() {
    let make_matte_doc = |tt: u32| -> Vec<u8> {
        // Matte layer (ind=1, td=1): green circle centered at (100,100) radius 60.
        let matte = json!({
            "ddd": 0, "ind": 1, "ty": 4, "nm": "Matte", "sr": 1, "td": 1,
            "ks": { "a": {"a":0,"k":[0,0]}, "p": {"a":0,"k":[100,100]}, "s": {"a":0,"k":[100,100]}, "r": {"a":0,"k":0}, "o": {"a":0,"k":100} },
            "ao": 0,
            "shapes": [{
                "ty": "gr",
                "it": [
                    {"ty": "el", "d": 1, "s": {"a":0,"k":[120,120]}, "p": {"a":0,"k":[0,0]}},
                    {"ty": "fl", "c": {"a":0,"k":[0,1,0,1]}, "o": {"a":0,"k":100}, "r": 1},
                    {"ty": "tr", "p": {"a":0,"k":[0,0]}, "a": {"a":0,"k":[0,0]}, "s": {"a":0,"k":[100,100]}, "r": {"a":0,"k":0}, "o": {"a":0,"k":100}}
                ]
            }],
            "ip": 0, "op": 30, "st": 0, "bm": 0
        });
        // Target layer (ind=2, tt=1 or 2, tp=1): red full-canvas rectangle.
        let mut target = rect_shape_layer(2, 1.0, 0.0, 0.0, Value::Null);
        target["tt"] = json!(tt);
        target["tp"] = json!(1);
        lottie_doc(200, 200, json!([matte, target]), json!([]))
    };

    // Alpha track matte (tt: 1): red inside matte circle, background white outside, NO green matte drawn!
    let alpha_img = render_lottie_slide(&make_matte_doc(1), 200, 200, Some(0));
    let center = pixel(&alpha_img, 100, 100);
    assert!(
        center[0] > 230 && center[1] < 20 && center[3] > 230,
        "center must be red (not green matte): {center:?}"
    );
    let outside = pixel(&alpha_img, 20, 20);
    assert_eq!(
        outside,
        [255, 255, 255, 255],
        "outside alpha matte must be background white: {outside:?}"
    );

    // Inverted Alpha track matte (tt: 2): background white inside matte circle, red outside.
    let inv_img = render_lottie_slide(&make_matte_doc(2), 200, 200, Some(0));
    let inv_center = pixel(&inv_img, 100, 100);
    assert_eq!(
        inv_center,
        [255, 255, 255, 255],
        "inside inverted alpha matte must be background white: {inv_center:?}"
    );
    let inv_outside = pixel(&inv_img, 20, 20);
    assert!(
        inv_outside[0] > 230 && inv_outside[1] < 20 && inv_outside[3] > 230,
        "outside inverted alpha matte must be red: {inv_outside:?}"
    );

    // MatteMode::Normal (tt: 0): target layer must NOT be swallowed by matte capture.
    let normal_img = render_lottie_slide(&make_matte_doc(0), 200, 200, Some(0));
    let normal_center = pixel(&normal_img, 100, 100);
    let normal_outside = pixel(&normal_img, 20, 20);
    assert!(
        normal_center[0] > 230 && normal_center[1] < 20 && normal_center[3] > 230,
        "tt: 0 center must remain red: {normal_center:?}"
    );
    assert!(
        normal_outside[0] > 230 && normal_outside[1] < 20 && normal_outside[3] > 230,
        "tt: 0 outside must remain red: {normal_outside:?}"
    );
}

#[test]
fn m100_s17d_embedded_data_uri_image_draws_and_respects_masks_and_limits() {
    use base64_encode as b64;
    // Build a solid blue 8x8 PNG data URI.
    let mut pixels = Vec::with_capacity(8 * 8 * 4);
    for _ in 0..64 {
        pixels.extend_from_slice(&[20, 80, 240, 255]);
    }
    let png = encode_png(&RgbaImage {
        width: 8,
        height: 8,
        pixels,
    })
    .expect("png");
    let data_uri = format!("data:image/png;base64,{}", b64(&png));

    let assets = json!([
        { "id": "img_blue", "w": 200, "h": 200, "u": "", "p": data_uri, "e": 1 },
        { "id": "img_svg", "w": 50, "h": 50, "u": "", "p": "data:image/svg+xml;base64,PHN2Zy8+", "e": 1 },
        { "id": "img_bad", "w": 50, "h": 50, "u": "", "p": "data:image/png;base64,!!!corrupt!!!", "e": 1 },
        { "id": "img_utf8", "w": 50, "h": 50, "u": "", "p": "data:éééé,AA==", "e": 1 }
    ]);
    let circle_mask = json!([{
        "mode": "a",
        "inv": false,
        "pt": { "a": 0, "k": circle_mask_vertices(0.0, 0.0, 80.0) },
        "o": { "a": 0, "k": 100 }
    }]);
    let img_layer = json!({
        "ddd": 0, "ind": 1, "ty": 2, "nm": "BlueImg", "sr": 1, "refId": "img_blue",
        "ks": { "a": {"a":0,"k":[0,0]}, "p": {"a":0,"k":[100,100]}, "s": {"a":0,"k":[100,100]}, "r": {"a":0,"k":0}, "o": {"a":0,"k":100} },
        "ao": 0,
        "masksProperties": circle_mask,
        "ip": 0, "op": 30, "st": 0, "bm": 0
    });
    // Position image layer at (0,0) by setting p=[0,0] so (0..200, 0..200) covers the canvas,
    // and circle mask centered at (100,100) in layer space!
    let mut img_layer = img_layer;
    img_layer["ks"]["p"] = json!({"a":0,"k":[0,0]});
    img_layer["masksProperties"][0]["pt"]["k"] = circle_mask_vertices(100.0, 100.0, 80.0);

    let bytes = lottie_doc(200, 200, json!([img_layer]), assets);
    let (comp, extras) = parse_lottie(&bytes).expect("parse_lottie");
    assert!(
        extras.decoded_images.contains_key("img_blue"),
        "blue PNG decoded"
    );
    assert!(
        !extras.decoded_images.contains_key("img_svg"),
        "SVG data URI rejected"
    );
    assert!(
        !extras.decoded_images.contains_key("img_bad"),
        "corrupt PNG data URI rejected"
    );
    assert!(
        !extras.decoded_images.contains_key("img_utf8"),
        "non-ASCII UTF-8 data URI rejected without panicking"
    );
    assert!(
        extras.warnings.len() >= 3,
        "rejected data URIs recorded warnings: {:?}",
        extras.warnings
    );

    // Render offscreen through MediaCache + paint_lottie:
    let rendered = render_lottie_slide(&bytes, 200, 200, Some(0));
    let center = pixel(&rendered, 100, 100);
    assert!(
        center[2] > 220 && center[0] < 40 && center[3] > 230,
        "embedded blue image visible inside mask: {center:?}"
    );
    let corner = pixel(&rendered, 25, 25);
    assert_eq!(
        corner,
        [255, 255, 255, 255],
        "embedded image clipped outside circle mask: {corner:?}"
    );

    // Direct uncached `paint_composition` also draws the embedded image!
    let ctx = egui::Context::default();
    let mut direct_shapes = ctx.run_ui(egui::RawInput::default(), |ui| {
        let layer_id = egui::LayerId::new(
            egui::Order::Background,
            egui::Id::unique("lottie_img_direct"),
        );
        let painter = ui.ctx().layer_painter(layer_id);
        let ok = paint_composition(
            &painter,
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(200.0, 200.0)),
            &comp,
            0.0,
            1.0,
            1.0,
        );
        assert!(ok);
    });
    direct_shapes.textures_delta.clear();
    assert!(
        direct_shapes.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default())),
        "direct paint_composition must emit textured mesh for embedded image"
    );
}

#[test]
fn m100_s17d_external_image_filename_and_url_refused_with_warning() {
    let assets = json!([
        { "id": "ext_file", "w": 100, "h": 100, "u": "images/", "p": "secret.png", "e": 0 },
        { "id": "ext_url", "w": 100, "h": 100, "u": "", "p": "https://example.com/a.png", "e": 0 }
    ]);
    let layers = json!([
        {
            "ddd": 0, "ind": 1, "ty": 2, "nm": "Ext1", "sr": 1, "refId": "ext_file",
            "ks": { "a":{"a":0,"k":[0,0]}, "p":{"a":0,"k":[0,0]}, "s":{"a":0,"k":[100,100]}, "r":{"a":0,"k":0}, "o":{"a":0,"k":100} },
            "ao": 0, "ip": 0, "op": 30, "st": 0, "bm": 0
        },
        {
            "ddd": 0, "ind": 2, "ty": 2, "nm": "Ext2", "sr": 1, "refId": "ext_url",
            "ks": { "a":{"a":0,"k":[0,0]}, "p":{"a":0,"k":[0,0]}, "s":{"a":0,"k":[100,100]}, "r":{"a":0,"k":0}, "o":{"a":0,"k":100} },
            "ao": 0, "ip": 0, "op": 30, "st": 0, "bm": 0
        }
    ]);
    let bytes = lottie_doc(100, 100, layers, assets);
    let (_, extras) = parse_lottie(&bytes).expect("parse_lottie");
    assert!(
        extras.decoded_images.is_empty(),
        "external images must not decode"
    );
    assert_eq!(
        extras.warnings.len(),
        2,
        "both external images must warn: {:?}",
        extras.warnings
    );

    let img = render_lottie_slide(&bytes, 100, 100, Some(0));
    assert_eq!(
        pixel(&img, 50, 50),
        [255, 255, 255, 255],
        "refused external images draw nothing"
    );
}

#[test]
fn m100_s17d_hostile_masks_stay_bounded_and_unmasked_perf_unchanged() {
    // 1. Hostile many overlapping complex masks stay bounded and never panic.
    let star_pts: Vec<[f64; 2]> = (0..32)
        .map(|i| {
            let angle = (i as f64) * std::f64::consts::TAU / 32.0;
            let r = if i % 2 == 0 { 90.0 } else { 30.0 };
            [angle.cos() * r, angle.sin() * r]
        })
        .collect();
    let star = poly_mask_vertices(&star_pts);
    let mut hostile_masks = Vec::new();
    for i in 0..40 {
        hostile_masks.push(json!({
            "mode": if i % 2 == 0 { "a" } else { "s" },
            "inv": i % 3 == 0,
            "pt": { "a": 0, "k": star },
            "o": { "a": 0, "k": 80 }
        }));
    }
    let hostile_bytes = lottie_doc(
        200,
        200,
        json!([rect_shape_layer(
            1,
            1.0,
            0.0,
            0.0,
            Value::Array(hostile_masks)
        )]),
        json!([]),
    );
    let (comp, extras) = parse_lottie(&hostile_bytes).expect("parse hostile");
    let info = info_of(&comp).expect("info");
    let key = frame_cache_key(0.0, 200.0, 200.0, 1.0, 1.0);
    let cached = render_composition_cached_with_extras(
        &comp,
        &info,
        Some(&extras),
        None,
        egui::vec2(200.0, 200.0),
        key,
        1.0,
        1.0,
    );
    assert!(cached.shapes.len() <= MAX_MASK_POLYGONS * 4);

    // 2. Unmasked Lottie: identical output and fast frame time across 200 frames.
    let unmasked_bytes = lottie_doc(
        200,
        200,
        json!([rect_shape_layer(1, 1.0, 0.0, 0.0, Value::Null)]),
        json!([]),
    );
    let (u_comp, u_extras) = parse_lottie(&unmasked_bytes).expect("parse unmasked");
    let u_info = info_of(&u_comp).expect("info");
    let t0 = std::time::Instant::now();
    for f in 0..200 {
        let frame = (f % 30) as f64;
        let k = frame_cache_key(frame, 200.0, 200.0, 1.0, 1.0);
        let a = render_composition_cached(&u_comp, &u_info, egui::vec2(200.0, 200.0), k, 1.0, 1.0);
        let b = render_composition_cached_with_extras(
            &u_comp,
            &u_info,
            Some(&u_extras),
            None,
            egui::vec2(200.0, 200.0),
            k,
            1.0,
            1.0,
        );
        assert_eq!(a.within_budget, b.within_budget);
        assert!(!a.shapes.is_empty());
        assert_eq!(a.shapes.len(), b.shapes.len());
        for ((clip_a, mesh_a), (clip_b, mesh_b)) in a.shapes.iter().zip(b.shapes.iter()) {
            assert_eq!(clip_a, clip_b, "unmasked clip rects must match");
            assert_eq!(mesh_a.texture_id, mesh_b.texture_id);
            assert_eq!(
                mesh_a.indices, mesh_b.indices,
                "unmasked indices must match"
            );
            assert_eq!(
                mesh_a.vertices, mesh_b.vertices,
                "unmasked vertices must match"
            );
        }
    }
    let elapsed = t0.elapsed();
    // Hang guard only (the whole test ran in a fraction of a second here):
    // the frame-for-frame equality above is what proves the unmasked path
    // is unchanged; frame-time budgets live in the release perf tests.
    assert!(
        elapsed.as_secs_f64() < 10.0,
        "400 unmasked frames took too long: {elapsed:?}"
    );
}

#[test]
fn m100_s17d_multi_mask_disjoint_rects_circles_none_and_nested_intersection() {
    // (a) Two disjoint Add axis-aligned rectangle masks: BOTH must be visible!
    let left_rect =
        poly_mask_vertices(&[[-80.0, -60.0], [-20.0, -60.0], [-20.0, 60.0], [-80.0, 60.0]]);
    let right_rect =
        poly_mask_vertices(&[[20.0, -60.0], [80.0, -60.0], [80.0, 60.0], [20.0, 60.0]]);
    let two_rects = json!([
        { "mode": "a", "inv": false, "pt": { "a": 0, "k": left_rect }, "o": { "a": 0, "k": 100 } },
        { "mode": "a", "inv": false, "pt": { "a": 0, "k": right_rect }, "o": { "a": 0, "k": 100 } }
    ]);
    let disjoint_img = render_lottie_slide(
        &lottie_doc(
            200,
            200,
            json!([rect_shape_layer(1, 1.0, 0.0, 0.0, two_rects)]),
            json!([]),
        ),
        200,
        200,
        Some(0),
    );
    assert!(
        pixel(&disjoint_img, 50, 100)[1] < 20,
        "left disjoint Add rect must be red: {:?}",
        pixel(&disjoint_img, 50, 100)
    );
    assert!(
        pixel(&disjoint_img, 150, 100)[1] < 20,
        "right disjoint Add rect must be red: {:?}",
        pixel(&disjoint_img, 150, 100)
    );
    assert_eq!(
        pixel(&disjoint_img, 100, 100),
        [255, 255, 255, 255],
        "gap between disjoint Add rects must be white"
    );

    // (b) Two overlapping circular Intersect masks (exercises `intersect_regions`).
    let c1 = circle_mask_vertices(-25.0, 0.0, 55.0);
    let c2 = circle_mask_vertices(25.0, 0.0, 55.0);
    let inter_circles = json!([
        { "mode": "a", "inv": false, "pt": { "a": 0, "k": c1 }, "o": { "a": 0, "k": 100 } },
        { "mode": "i", "inv": false, "pt": { "a": 0, "k": c2 }, "o": { "a": 0, "k": 100 } }
    ]);
    let inter_img = render_lottie_slide(
        &lottie_doc(
            200,
            200,
            json!([rect_shape_layer(1, 1.0, 0.0, 0.0, inter_circles)]),
            json!([]),
        ),
        200,
        200,
        Some(0),
    );
    assert!(
        pixel(&inter_img, 100, 100)[1] < 20,
        "circle intersection center must be red"
    );
    assert_eq!(
        pixel(&inter_img, 45, 100),
        [255, 255, 255, 255],
        "left-only circle area must be clipped"
    );
    assert_eq!(
        pixel(&inter_img, 155, 100),
        [255, 255, 255, 255],
        "right-only circle area must be clipped"
    );

    // (c) [None, Add(circle)]: disabled mask must NOT unmask the circle.
    let none_then_add = json!([
        { "mode": "n", "inv": false, "pt": { "a": 0, "k": left_rect }, "o": { "a": 0, "k": 100 } },
        { "mode": "a", "inv": false, "pt": { "a": 0, "k": circle_mask_vertices(0.0, 0.0, 50.0) }, "o": { "a": 0, "k": 100 } }
    ]);
    let none_img = render_lottie_slide(
        &lottie_doc(
            200,
            200,
            json!([rect_shape_layer(1, 1.0, 0.0, 0.0, none_then_add)]),
            json!([]),
        ),
        200,
        200,
        Some(0),
    );
    assert!(
        pixel(&none_img, 100, 100)[1] < 20,
        "inside circle after None mask must be red"
    );
    assert_eq!(
        pixel(&none_img, 20, 20),
        [255, 255, 255, 255],
        "outside circle after None mask must remain clipped"
    );

    // (d) Alpha track matte + Add mask on same layer: must INTERSECT (not union!).
    let matte = json!({
        "ddd": 0, "ind": 1, "ty": 4, "nm": "Matte", "sr": 1, "td": 1,
        "ks": { "a": {"a":0,"k":[0,0]}, "p": {"a":0,"k":[75,100]}, "s": {"a":0,"k":[100,100]}, "r": {"a":0,"k":0}, "o": {"a":0,"k":100} },
        "ao": 0,
        "shapes": [{
            "ty": "gr",
            "it": [
                {"ty": "el", "d": 1, "s": {"a":0,"k":[110,110]}, "p": {"a":0,"k":[0,0]}},
                {"ty": "fl", "c": {"a":0,"k":[0,1,0,1]}, "o": {"a":0,"k":100}, "r": 1},
                {"ty": "tr", "p": {"a":0,"k":[0,0]}, "a": {"a":0,"k":[0,0]}, "s": {"a":0,"k":[100,100]}, "r": {"a":0,"k":0}, "o": {"a":0,"k":100}}
            ]
        }],
        "ip": 0, "op": 30, "st": 0, "bm": 0
    });
    let target_mask = json!([
        { "mode": "a", "inv": false, "pt": { "a": 0, "k": circle_mask_vertices(25.0, 0.0, 55.0) }, "o": { "a": 0, "k": 100 } }
    ]);
    let mut target = rect_shape_layer(2, 1.0, 0.0, 0.0, target_mask);
    target["tt"] = json!(1);
    target["tp"] = json!(1);
    let matte_and_mask_img = render_lottie_slide(
        &lottie_doc(200, 200, json!([matte, target]), json!([])),
        200,
        200,
        Some(0),
    );
    assert!(
        pixel(&matte_and_mask_img, 100, 100)[1] < 20,
        "matte + mask intersection center must be red"
    );
    assert_eq!(
        pixel(&matte_and_mask_img, 45, 100),
        [255, 255, 255, 255],
        "matte-only area outside target mask must be clipped"
    );
    assert_eq!(
        pixel(&matte_and_mask_img, 155, 100),
        [255, 255, 255, 255],
        "target-mask-only area outside matte must be clipped"
    );

    // (e) Matte layer with an axis-aligned rect mask: matte capture must apply the rect mask.
    let matte_rect_mask = json!([{
        "mode": "a",
        "inv": false,
        "pt": { "a": 0, "k": poly_mask_vertices(&[[-100.0, -100.0], [0.0, -100.0], [0.0, 100.0], [-100.0, 100.0]]) },
        "o": { "a": 0, "k": 100 }
    }]);
    let mut masked_matte = rect_shape_layer(1, 0.0, 1.0, 0.0, matte_rect_mask);
    masked_matte["td"] = json!(1);
    let mut plain_target = rect_shape_layer(2, 1.0, 0.0, 0.0, Value::Null);
    plain_target["tt"] = json!(1);
    plain_target["tp"] = json!(1);
    let masked_matte_img = render_lottie_slide(
        &lottie_doc(200, 200, json!([masked_matte, plain_target]), json!([])),
        200,
        200,
        Some(0),
    );
    assert!(
        pixel(&masked_matte_img, 50, 100)[1] < 20,
        "left half inside rect-masked matte must be red"
    );
    assert_eq!(
        pixel(&masked_matte_img, 150, 100),
        [255, 255, 255, 255],
        "right half clipped off matte by rect mask must be white"
    );

    // (f) Masked precomposition + masked child layer: child must stay inside their intersection.
    let precomp_child = rect_shape_layer(
        1,
        1.0,
        0.0,
        0.0,
        json!([{
            "mode": "a",
            "inv": false,
            "pt": { "a": 0, "k": circle_mask_vertices(25.0, 0.0, 55.0) },
            "o": { "a": 0, "k": 100 }
        }]),
    );
    let precomp_asset = json!({
        "id": "comp_0",
        "layers": [precomp_child]
    });
    let precomp_layer = json!({
        "ddd": 0, "ind": 1, "ty": 0, "nm": "Precomp", "sr": 1, "refId": "comp_0",
        "w": 200, "h": 200,
        "ks": { "a": {"a":0,"k":[0,0]}, "p": {"a":0,"k":[0,0]}, "s": {"a":0,"k":[100,100]}, "r": {"a":0,"k":0}, "o": {"a":0,"k":100} },
        "ao": 0,
        "masksProperties": [{
            "mode": "a",
            "inv": false,
            "pt": { "a": 0, "k": circle_mask_vertices(75.0, 100.0, 55.0) },
            "o": { "a": 0, "k": 100 }
        }],
        "ip": 0, "op": 30, "st": 0, "bm": 0
    });
    let precomp_img = render_lottie_slide(
        &lottie_doc(200, 200, json!([precomp_layer]), json!([precomp_asset])),
        200,
        200,
        Some(0),
    );
    assert!(
        pixel(&precomp_img, 100, 100)[1] < 20,
        "precomp + child mask intersection center must be red"
    );
    assert_eq!(
        pixel(&precomp_img, 45, 100),
        [255, 255, 255, 255],
        "parent-only area outside child mask must be clipped"
    );
    assert_eq!(
        pixel(&precomp_img, 155, 100),
        [255, 255, 255, 255],
        "child-only area outside parent precomp mask must be clipped"
    );
}

#[test]
fn m100_s17d_mask_edge_crossing_star_and_opaque_matte_single_mesh() {
    // (a) Subtract mask crossing the left edge of the canvas: circle centered at (0, 100) radius 60
    // (layer p=[100, 100], so local center is (-100, 0)).
    let edge_circle = circle_mask_vertices(-100.0, 0.0, 60.0);
    let sub_edge_masks = json!([{
        "mode": "s",
        "inv": false,
        "pt": { "a": 0, "k": edge_circle },
        "o": { "a": 0, "k": 100 }
    }]);
    let sub_edge_img = render_lottie_slide(
        &lottie_doc(
            200,
            200,
            json!([rect_shape_layer(1, 1.0, 0.0, 0.0, sub_edge_masks)]),
            json!([]),
        ),
        200,
        200,
        Some(0),
    );
    assert_eq!(
        pixel(&sub_edge_img, 30, 100),
        [255, 255, 255, 255],
        "edge-crossing Subtract mask must cut out interior half-circle"
    );
    assert!(
        pixel(&sub_edge_img, 120, 100)[1] < 20,
        "outside edge-crossing Subtract mask must stay red"
    );
    assert!(
        pixel(&sub_edge_img, 30, 20)[1] < 20,
        "above edge-crossing Subtract mask must stay red"
    );

    // (b) Opaque Alpha track matte emits a single merged mesh (no AA fringe partial-alpha triangles).
    let matte = json!({
        "ddd": 0, "ind": 1, "ty": 4, "nm": "Matte", "sr": 1, "td": 1,
        "ks": { "a": {"a":0,"k":[0,0]}, "p": {"a":0,"k":[100,100]}, "s": {"a":0,"k":[100,100]}, "r": {"a":0,"k":0}, "o": {"a":0,"k":100} },
        "ao": 0,
        "shapes": [{
            "ty": "gr",
            "it": [
                {"ty": "el", "d": 1, "s": {"a":0,"k":[120,120]}, "p": {"a":0,"k":[0,0]}},
                {"ty": "fl", "c": {"a":0,"k":[0,1,0,1]}, "o": {"a":0,"k":100}, "r": 1},
                {"ty": "tr", "p": {"a":0,"k":[0,0]}, "a": {"a":0,"k":[0,0]}, "s": {"a":0,"k":[100,100]}, "r": {"a":0,"k":0}, "o": {"a":0,"k":100}}
            ]
        }],
        "ip": 0, "op": 30, "st": 0, "bm": 0
    });
    let mut target = rect_shape_layer(2, 1.0, 0.0, 0.0, Value::Null);
    target["tt"] = json!(1);
    target["tp"] = json!(1);
    let matte_doc = lottie_doc(200, 200, json!([matte, target]), json!([]));
    let (m_comp, m_extras) = parse_lottie(&matte_doc).expect("parse matte");
    let m_info = info_of(&m_comp).expect("info");
    let m_key = frame_cache_key(0.0, 200.0, 200.0, 2.0, 1.0);
    let m_cached = render_composition_cached_with_extras(
        &m_comp,
        &m_info,
        Some(&m_extras),
        None,
        egui::vec2(200.0, 200.0),
        m_key,
        1.0,
        2.0,
    );
    assert_eq!(
        m_cached.shapes.len(),
        1,
        "opaque Alpha track matte must merge into a single mesh (no AA fringe split), got {}",
        m_cached.shapes.len()
    );

    // (c) Self-intersecting 5-point star mask (pentagram): tips must NOT be collapsed to inner pentagon!
    let mut star_5 = Vec::with_capacity(5);
    for i in 0..5 {
        let idx = (i * 2) % 5;
        let angle = -std::f64::consts::FRAC_PI_2 + (idx as f64) * std::f64::consts::TAU / 5.0;
        star_5.push([angle.cos() * 80.0, angle.sin() * 80.0]);
    }
    let star_mask = json!([{
        "mode": "a",
        "inv": false,
        "pt": { "a": 0, "k": poly_mask_vertices(&star_5) },
        "o": { "a": 0, "k": 100 }
    }]);
    let star_img = render_lottie_slide(
        &lottie_doc(
            200,
            200,
            json!([rect_shape_layer(1, 1.0, 0.0, 0.0, star_mask)]),
            json!([]),
        ),
        200,
        200,
        Some(0),
    );
    // Top point extends to (100, 20), well outside the inner pentagon (y >= 69).
    let tip = pixel(&star_img, 100, 42);
    assert!(
        tip[0] > 230 && tip[1] < 20 && tip[3] > 230,
        "self-intersecting 5-point star tip must remain visible (not collapsed to inner pentagon): {tip:?}"
    );
}

#[test]
fn m100_s17d_embedded_image_limits_and_cache_budget_eviction() {
    use base64_encode as b64;

    // 1. Oversized PNG IHDR (> DEFAULT_MAX_WIDTH=8192) is rejected cleanly without allocating.
    let mut oversized_png = encode_png(&RgbaImage {
        width: 2,
        height: 2,
        pixels: vec![255; 16],
    })
    .expect("png");
    // Overwrite IHDR width (bytes 16..20) to 9000 and leave CRC; decoder rejects header/dimensions cleanly.
    oversized_png[16..20].copy_from_slice(&9000u32.to_be_bytes());
    let oversized_uri = format!("data:image/png;base64,{}", b64(&oversized_png));
    let oversized_doc = lottie_doc(
        100,
        100,
        json!([]),
        json!([{ "id": "img_huge", "w": 100, "h": 100, "u": "", "p": oversized_uri, "e": 1 }]),
    );
    let (_, oversized_extras) = parse_lottie(&oversized_doc).expect("parse oversized");
    assert!(!oversized_extras.decoded_images.contains_key("img_huge"));
    assert!(
        !oversized_extras.warnings.is_empty(),
        "oversized PNG must record a warning"
    );

    // 2. Cumulative decoded-byte budget rejects excess images cleanly.
    let small_png = encode_png(&RgbaImage {
        width: 8,
        height: 8,
        pixels: vec![255; 8 * 8 * 4],
    })
    .expect("small png");
    let small_uri = format!("data:image/png;base64,{}", b64(&small_png));
    let multi_doc = lottie_doc(
        100,
        100,
        json!([]),
        json!([
            { "id": "img_a", "w": 8, "h": 8, "u": "", "p": small_uri, "e": 1 },
            { "id": "img_b", "w": 8, "h": 8, "u": "", "p": small_uri, "e": 1 },
            { "id": "img_c", "w": 8, "h": 8, "u": "", "p": small_uri, "e": 1 }
        ]),
    );
    let (multi_comp, _) = parse_lottie(&multi_doc).expect("parse multi");
    let mut warnings = Vec::new();
    let decoded = decode_embedded_images_with_limits(
        &multi_comp,
        coursecraft_media::Limits {
            max_width: 64,
            max_height: 64,
            max_decoded_bytes: 512, // Fits exactly two 8x8 RGBA images (256 bytes each).
        },
        &mut warnings,
    );
    assert_eq!(decoded.len(), 2, "cumulative budget should cap at 2 images");
    assert_eq!(warnings.len(), 1, "3rd image should warn: {warnings:?}");

    // 3. MediaCache accounts uploaded Lottie image bytes in `total_bytes()` and evicts under budget.
    let img_layer = |id: &str| {
        json!({
            "ddd": 0, "ind": 1, "ty": 2, "nm": "Img", "sr": 1, "refId": id,
            "ks": { "a": {"a":0,"k":[0,0]}, "p": {"a":0,"k":[0,0]}, "s": {"a":0,"k":[100,100]}, "r": {"a":0,"k":0}, "o": {"a":0,"k":100} },
            "ao": 0, "ip": 0, "op": 30, "st": 0, "bm": 0
        })
    };
    let doc1 = lottie_doc(
        8,
        8,
        json!([img_layer("i1")]),
        json!([{ "id": "i1", "w": 8, "h": 8, "u": "", "p": small_uri, "e": 1 }]),
    );
    let doc2 = lottie_doc(
        8,
        8,
        json!([img_layer("i2")]),
        json!([{ "id": "i2", "w": 8, "h": 8, "u": "", "p": small_uri, "e": 1 }]),
    );
    let mut files = HashMap::new();
    files.insert("a.json".to_string(), doc1);
    files.insert("b.json".to_string(), doc2);
    let source = MapSource(files);

    let mut cache = MediaCache::new();
    cache.set_picture_budget(300); // Holds one 8x8 image (256 bytes), forces eviction on 2nd.
    let ctx = egui::Context::default();
    let dest = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(8.0, 8.0));

    cache.begin_frame();
    let mut out1 = ctx.run_ui(egui::RawInput::default(), |ui| {
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Background,
            egui::Id::unique("l1"),
        ));
        let res = cache.paint_lottie(
            &painter,
            dest,
            "a.json",
            &source,
            (Some(0), 1.0, false),
            1.0,
        );
        assert!(res.is_ok());
    });
    out1.textures_delta.clear();
    assert_eq!(
        cache.total_bytes(),
        256,
        "MediaCache must count uploaded Lottie image bytes"
    );

    cache.begin_frame();
    let mut out2 = ctx.run_ui(egui::RawInput::default(), |ui| {
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Background,
            egui::Id::unique("l2"),
        ));
        let res = cache.paint_lottie(
            &painter,
            dest,
            "b.json",
            &source,
            (Some(0), 1.0, false),
            1.0,
        );
        assert!(res.is_ok());
    });
    out2.textures_delta.clear();
    assert!(
        cache.total_bytes() <= 300,
        "MediaCache must evict older Lottie image textures when over budget: {}",
        cache.total_bytes()
    );
    assert_eq!(cache.total_bytes(), 256);
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}
