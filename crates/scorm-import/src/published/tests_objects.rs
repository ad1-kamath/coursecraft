//! Objects of published slides: text, pictures, shapes, SVG drawings, groups, scroll areas,
//! video, audio, captions, the object limit and unknown kinds. Every package is built by the test
//! code; nothing comes from a sample.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value, json};

use super::limits::MAX_OBJECTS_PER_SLIDE;
use super::tests_course::{
    base_layer, course_json, data, encode, import, notes, png, rec, scene, solid,
};
use crate::Imported;

/// A slide file `s1` whose base layer holds `objects`, with timeline `events`.
pub(super) fn slide(objects: Vec<Value>, events: Vec<Value>) -> Value {
    let mut layer = base_layer(5000);
    layer["objects"] = Value::Array(objects);
    layer["timeline"]["events"] = Value::Array(events);
    json!({ "id": "s1", "width": 1280, "height": 720, "background": solid("0xFFFFFF"),
            "slideLayers": [layer] })
}

/// Import one slide `s` with `assets` in `assetLib`, `lib` as the `paths.js` `Lib` map, and the
/// `extra` files.
pub(super) fn run(
    s: Value,
    assets: Vec<Value>,
    lib: Value,
    extra: Vec<(&str, Vec<u8>)>,
) -> Imported {
    let mut d = data(vec![scene("x", "Scene1", vec![rec("s1", "T")])]);
    d["assetLib"] = Value::Array(assets);
    let paths = encode("paths", &json!({ "Lib": lib, "common": {} }));
    let mut files: Vec<(&str, Vec<u8>)> = vec![("html5/data/js/paths.js", paths)];
    files.extend(extra);
    import(&d, &[s], &files)
}

pub(super) fn objects(i: &Imported) -> Vec<Value> {
    course_json(i)["scenes"][0]["slides"][0]["objects"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

pub(super) fn by_id<'a>(objs: &'a [Value], id: &str) -> &'a Value {
    objs.iter()
        .find(|o| o["id"] == id)
        .unwrap_or_else(|| panic!("no object {id} in {objs:#?}"))
}

/// A `vectorshape` drawn by `Lib` entry `pr`.
pub(super) fn shape(id: &str, (x, y, w, h): (i64, i64, i64, i64), pr: u64) -> Value {
    json!({ "kind": "vectorshape", "id": id, "accType": "text", "xPos": x, "yPos": y,
        "width": w, "height": h, "alpha": 100, "rotation": 0, "depth": 1,
        "data": { "vectorData": { "left": 0, "top": 0, "right": w, "bottom": h,
            "altText": format!("{id} name"), "pr": { "l": "Lib", "i": pr } },
            "html5data": { "xPos": 0, "yPos": 0, "width": w, "height": h, "strokewidth": 0 } } })
}

/// A `textdata` entry whose one block says `text` in 12 pt `font`.
pub(super) fn text_entry(id: &str, text: &str, font: &str) -> Value {
    json!({ "kind": "textdata", "id": "01", "linkId": format!("txt__default_{id}"), "type": "acctext",
        "xPos": 10, "yPos": 10, "width": 180, "height": 30, "valign": "top", "wordwrap": true,
        "vartext": { "direction": "horizontal",
            "blocks": [{ "spans": [{ "text": text, "style": { "fontFamily": font } }],
                         "style": { "justification": "center" } }],
            "defaultBlockStyle": { "justification": "left", "lineSpacingRule": "multiple", "lineSpacing": 20,
                "baseSpanStyle": { "fontFamily": "Base", "fontSize": 12, "foregroundColor": "#123456" },
                "listStyle": { "listType": "none" } } } })
}

pub(super) fn with(mut v: Value, key: &str, field: Value) -> Value {
    v[key] = field;
    v
}

pub(super) fn rect_node(fill: &str) -> Value {
    json!({ "nodeType": "g", "children": [
        { "nodeType": "path", "d": "M0,0L200,0 200,50 0,50z", "fill": fill, "fill-opacity": 1 },
        { "nodeType": "use", "data-reference-type": "text", "data-reference-id": "01" } ] })
}

#[test]
fn a_text_box_becomes_a_text_object_with_its_box() {
    let o = with(
        shape("t1", (100, 50, 200, 50), 1),
        "textLib",
        json!([text_entry(
            "t1",
            "Hello",
            "\"Face Charset0_vAB12\",\"Face\""
        )]),
    );
    let i = run(
        slide(vec![o], vec![]),
        vec![],
        json!({ "commandset-1": rect_node("none") }),
        vec![],
    );
    let objs = objects(&i);
    let t = by_id(&objs, "t1");
    assert_eq!(t["name"], "t1 name");
    assert_eq!(
        t["frame"],
        json!({ "x": 100.0, "y": 50.0, "w": 200.0, "h": 50.0 })
    );
    let k = &t["kind"];
    assert_eq!(k["type"], "text");
    assert_eq!(k["text"], "Hello");
    assert_eq!(k["style"]["font"], "Face");
    assert_eq!(k["style"]["size"], 16.0);
    assert_eq!(k["style"]["color"], "#123456");
    assert_eq!(k["style"]["align"], "center");
    assert_eq!(
        k["style"]["insets"],
        json!({ "left": 10.0, "top": 10.0, "right": 10.0, "bottom": 10.0 })
    );
}

#[test]
fn hidden_text_is_the_description_of_the_shape() {
    let o = with(
        shape("h1", (0, 0, 200, 50), 1),
        "textLib",
        json!([
        { "kind": "textdata", "type": "hiddentext", "linkId": "txt__default_h1",
          "vartext": { "blocks": [{ "spans": [{ "text": "What it shows", "style": {} }] }] } } ]),
    );
    let i = run(
        slide(vec![o], vec![]),
        vec![],
        json!({ "commandset-1": rect_node("#FF0000") }),
        vec![],
    );
    let objs = objects(&i);
    assert_eq!(objs.len(), 1);
    let s = by_id(&objs, "h1");
    assert_eq!(s["kind"]["type"], "shape");
    assert_eq!(s["kind"]["shape"], "rectangle");
    assert_eq!(s["kind"]["fill"], "#FF0000");
    assert!(s["kind"].get("text").is_none());
    assert_eq!(s["description"], "What it shows");
}

#[test]
fn text_with_only_a_drawn_copy_and_markup_text_are_read() {
    let drawn = with(
        shape("v1", (0, 0, 300, 40), 1),
        "textLib",
        json!([
        { "kind": "textdata", "type": "vectortext", "linkId": "v1_Review", "xPos": 0, "yPos": 0,
          "width": 0, "height": 0, "vectortext": { "pr": { "l": "Lib", "i": 2 } } } ]),
    );
    let markup = with(
        shape("m1", (0, 100, 300, 40), 1),
        "textLib",
        json!([
        { "kind": "textdata", "type": "vartext", "linkId": "txt__default_m1",
          "vartext": "<p>Line &amp; one</p><p>Two</p>" } ]),
    );
    let lib = json!({
        "commandset-1": rect_node("none"),
        "commandset-2": { "nodeType": "g", "children": [{ "nodeType": "text", "font-family": "Drawn Charset1_ 1F",
            "font-size": "20px", "fill": "#00FF00",
            "children": [{ "nodeType": "tspan", "x": "0", "y": 20, "children": ["Drawn words"] }] }] } });
    let i = run(slide(vec![drawn, markup], vec![]), vec![], lib, vec![]);
    let objs = objects(&i);
    let v = by_id(&objs, "v1");
    assert_eq!(v["kind"]["text"], "Drawn words");
    assert_eq!(v["kind"]["style"]["font"], "Drawn");
    assert_eq!(v["kind"]["style"]["size"], 20.0);
    assert_eq!(by_id(&objs, "m1")["kind"]["text"], "Line & one\nTwo");
}

#[test]
fn pictures_come_from_the_asset_library() {
    let o = with(
        shape("p1", (10, 20, 100, 80), 1),
        "imagelib",
        json!([
        { "kind": "imagedata", "assetId": 7, "id": "01", "url": "", "altText": "A red door", "width": 50, "height": 40 } ]),
    );
    let o = with(o, "alpha", json!(50));
    let lib = json!({ "commandset-1": { "nodeType": "g", "children": [
        { "nodeType": "path", "d": "M50,0C77.6,0 100,17.9 100,40C100,62.1 77.6,80 50,80C22.4,80 0,62.1 0,40C0,17.9 22.4,0 50,0z", "fill": "none" },
        { "nodeType": "image", "data-original-image": "01" } ] } });
    let assets = vec![json!({ "kind": "asset", "id": 7, "url": "mobile/pic.png" })];
    let i = run(
        slide(vec![o], vec![]),
        assets,
        lib,
        vec![("mobile/pic.png", png())],
    );
    let objs = objects(&i);
    let p = by_id(&objs, "p1");
    assert_eq!(p["kind"]["type"], "image");
    assert_eq!(p["kind"]["alt"], "A red door");
    assert_eq!(p["kind"]["shape"], "ellipse");
    assert_eq!(p["opacity"], 0.5);
    let src = p["kind"]["src"].as_str().unwrap();
    assert!(i.media.iter().any(|(k, _)| k == src));
}

#[test]
fn a_plain_shape_becomes_a_path_with_holes_fill_and_outline() {
    let d = "M0,0L100,0 100,100 0,100z m20,20 h60 v60 h-60 z M120,0 C130,0 140,10 140,20 S130,40 120,40 Q110,30 120,20 T120,0 A5,5 0 0,1 125,5 z";
    let lib = json!({ "commandset-1": { "nodeType": "g", "children": [
        { "nodeType": "path", "d": d, "fill": "#336699", "fill-opacity": 0.5,
          "stroke": "#000000", "stroke-width": 3, "stroke-opacity": 1 } ] } });
    let i = run(
        slide(vec![shape("s1", (10, 10, 140, 100), 1)], vec![]),
        vec![],
        lib,
        vec![],
    );
    let objs = objects(&i);
    let s = by_id(&objs, "s1");
    let k = &s["kind"];
    assert_eq!(k["type"], "path");
    assert_eq!(k["style"], "bezier");
    assert_eq!(k["closed"], true);
    assert_eq!(k["fill"], "#33669980");
    assert_eq!(k["outline"]["color"], "#000000");
    assert_eq!(k["outline"]["width"], 3.0);
    let subs = k["subpaths"].as_array().unwrap();
    assert_eq!(subs.len(), 2);
    assert_eq!(subs[0]["closed"], true);
    // The hole drawn with relative commands sits at 20..80 of the first square.
    let pts = subs[0]["points"].as_array().unwrap();
    let near = |v: &Value, want: f64| (v.as_f64().unwrap() - want).abs() < 1e-4;
    assert!(
        near(&pts[0]["x"], 0.1429) && near(&pts[0]["y"], 0.2),
        "{:?}",
        pts[0]
    );
    assert_eq!(
        s["frame"],
        json!({ "x": 10.0, "y": 10.0, "w": 140.0, "h": 100.0 })
    );
}

#[test]
fn a_complex_shape_becomes_an_svg_picture_with_its_text_on_top() {
    let o = with(
        shape("c1", (100, 100, 200, 50), 1),
        "textLib",
        json!([text_entry("c1", "Label", "Face")]),
    );
    let o = with(
        o,
        "data",
        json!({ "vectorData": { "altText": "Badge", "pr": { "l": "Lib", "i": 1 } },
        "html5data": { "xPos": -2, "yPos": -2, "width": 204, "height": 54, "strokewidth": 2 } }),
    );
    let lib = json!({ "commandset-1": { "nodeType": "g", "children": [
        { "nodeType": "defs", "children": [{ "nodeType": "linearGradient", "id": "g1", "children": [
            { "nodeType": "stop", "offset": "0", "stop-color": "#FFFFFF" },
            { "nodeType": "stop", "offset": "1", "stop-color": "#000000" } ] }] },
        { "nodeType": "path", "d": "M0,0L200,0 200,50 0,50z", "fill": "url(#g1)" },
        { "nodeType": "use", "data-reference-type": "text", "data-reference-id": "01" } ] } });
    let i = run(slide(vec![o], vec![]), vec![], lib, vec![]);
    let objs = objects(&i);
    assert_eq!(objs.len(), 2);
    let pic = &objs[0];
    assert_eq!(pic["id"], "c1");
    assert_eq!(pic["kind"]["type"], "image");
    assert_eq!(
        pic["frame"],
        json!({ "x": 98.0, "y": 98.0, "w": 204.0, "h": 54.0 })
    );
    let src = pic["kind"]["src"].as_str().unwrap();
    assert!(src.ends_with(".svg"));
    let svg = i
        .media
        .iter()
        .find(|(k, _)| k == src)
        .map(|(_, b)| String::from_utf8(b.clone()).unwrap())
        .unwrap();
    assert!(svg.contains("<linearGradient") && svg.contains("viewBox=\"-2 -2 204 54\""));
    assert!(!svg.contains("data-reference"));
    let txt = &objs[1];
    assert_eq!(txt["id"], "c1-text");
    assert_eq!(txt["kind"]["type"], "text");
    assert_eq!(txt["kind"]["text"], "Label");
    assert_eq!(
        txt["frame"],
        json!({ "x": 100.0, "y": 100.0, "w": 200.0, "h": 50.0 })
    );
}

#[test]
fn groups_flatten_into_one_group_with_offsets() {
    let inner = json!({ "kind": "objgroup", "id": "g2", "xPos": 5, "yPos": 5, "width": 50, "height": 50,
        "objects": [shape("b", (1, 1, 10, 10), 1), shape("c", (20, 1, 10, 10), 1)] });
    let outer = json!({ "kind": "stategroup", "id": "g1", "xPos": 100, "yPos": 200, "width": 100, "height": 100,
        "objects": [shape("a", (0, 0, 10, 10), 1), inner] });
    let lone = json!({ "kind": "objgroup", "id": "g3", "xPos": 0, "yPos": 0, "width": 10, "height": 10,
        "objects": [shape("d", (0, 0, 10, 10), 1)] });
    let lib = json!({ "commandset-1": rect_node("#000000") });
    let events = vec![json!({ "kind": "ontimelinetick", "time": 0, "actions": [] })];
    let i = run(slide(vec![outer, lone], events), vec![], lib, vec![]);
    let objs = objects(&i);
    assert_eq!(objs.len(), 4);
    for id in ["a", "b", "c"] {
        assert_eq!(by_id(&objs, id)["group"], "g1");
    }
    assert_eq!(by_id(&objs, "b")["frame"]["x"], 106.0);
    assert_eq!(by_id(&objs, "b")["frame"]["y"], 206.0);
    // A group of one object is no group.
    assert!(by_id(&objs, "d").get("group").is_none());
}

#[test]
fn scroll_areas_become_panels_holding_their_objects() {
    let area = json!({ "kind": "scrollarea", "id": "sa", "xPos": 100, "yPos": 100, "width": 400, "height": 200,
        "contentwidth": 380, "contentheight": 600,
        "background": { "type": "vector", "vectorData": { "pr": { "l": "Lib", "i": 2 } } },
        "objects": [shape("in", (10, 300, 50, 50), 1)] });
    let lib = json!({ "commandset-1": rect_node("#000000"),
        "commandset-2": { "nodeType": "path", "d": "M0,0L400,0 400,200 0,200z", "fill": "#EEEEEE", "stroke": "#999999" } });
    let i = run(slide(vec![area], vec![]), vec![], lib, vec![]);
    let objs = objects(&i);
    assert_eq!(objs.len(), 3);
    assert_eq!(objs[0]["id"], "sa-frame");
    let panel = by_id(&objs, "sa");
    assert_eq!(
        panel["kind"],
        json!({ "type": "scroll_panel", "content_height": 600.0 })
    );
    let child = by_id(&objs, "in");
    assert_eq!(child["panel"], "sa");
    assert_eq!(child["frame"]["y"], 400.0);
}

#[test]
fn video_audio_and_captions() {
    let video = json!({ "kind": "video", "id": "vid", "xPos": 0, "yPos": 0, "width": 640, "height": 360,
        "autoplay": true, "data": { "videodata": { "assetId": 1, "posterAssetId": 2 } } });
    let mut s = slide(
        vec![video],
        vec![json!({ "kind": "ontimelinetick", "time": 2500, "actions": [
        { "kind": "media_play", "objRef": { "type": "string", "value": "snd" } }] })],
    );
    s["slideLayers"][0]["audiolib"] = json!([{ "kind": "audio", "id": "snd", "assetId": 3 },
                                            { "kind": "audio", "id": "later", "assetId": 3 }]);
    let assets = vec![
        json!({ "kind": "asset", "id": 1, "url": "story_content/clip.mp4", "captions": "story_content/c1_captions.js" }),
        json!({ "kind": "asset", "id": 2, "url": "mobile/poster.png" }),
        json!({ "kind": "asset", "id": 3, "url": "story_content/voice.mp3" }),
    ];
    let captions = b"window.globalLoadJsAsset('story_content/c1_captions.js', {\"captions\":[{\"langCode\":\"en-US\",\"data\":\"WEBVTT%0D%0A%0D%0A00%3A00%3A00.000%20--%3E%2000%3A00%3A01.000%0D%0AHi%0D%0A\"}]});".to_vec();
    let extra = vec![
        (
            "story_content/clip.mp4",
            b"\x00\x00\x00\x18ftypmp42".to_vec(),
        ),
        ("mobile/poster.png", png()),
        ("story_content/voice.mp3", b"ID3\x03\x00".to_vec()),
        ("story_content/c1_captions.js", captions),
    ];
    let i = run(s, assets, json!({}), extra);
    let objs = objects(&i);
    let v = by_id(&objs, "vid");
    assert_eq!(v["kind"]["type"], "video");
    assert_eq!(v["kind"]["autoplay"], true);
    assert!(v["kind"]["poster"].as_str().is_some());
    let vtt = v["kind"]["captions"].as_str().unwrap();
    assert!(vtt.ends_with(".vtt"));
    let body = i
        .media
        .iter()
        .find(|(k, _)| k == vtt)
        .map(|(_, b)| b.clone())
        .unwrap();
    assert_eq!(body, b"WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nHi\n");
    let a = by_id(&objs, "snd");
    assert_eq!(a["kind"]["type"], "audio");
    assert_eq!(a["kind"]["autoplay"], true);
    assert_eq!(a["timing"]["start_ms"], 2500);
    let later = by_id(&objs, "later");
    assert_eq!(later["kind"]["autoplay"], false);
}

#[test]
fn svg_assets_become_svg_pictures() {
    let o = json!({ "kind": "svgimage", "id": "icon", "xPos": 5, "yPos": 5, "width": 64, "height": 64,
        "data": { "imagedata": { "assetId": 4, "altText": "help_icon.svg" } } });
    let assets = vec![
        json!({ "kind": "asset", "id": 4, "jsType": "jssvg", "dataId": "svg-ab",
        "url": "story_content/ab.js" }),
    ];
    let file = b"window.globalProvideSvgData('svg-ab', \"<svg xmlns=\\\"http://www.w3.org/2000/svg\\\" viewBox=\\\"0 0 10 10\\\"></svg>\");".to_vec();
    let i = run(
        slide(vec![o], vec![]),
        assets,
        json!({}),
        vec![("story_content/ab.js", file)],
    );
    let objs = objects(&i);
    let p = by_id(&objs, "icon");
    assert_eq!(p["kind"]["type"], "image");
    // A bare file name is not alternative text.
    assert_eq!(p["kind"]["alt"], "");
    let src = p["kind"]["src"].as_str().unwrap();
    assert!(src.ends_with("ab.svg"), "{src}");
    let body = i
        .media
        .iter()
        .find(|(k, _)| k == src)
        .map(|(_, b)| b.clone())
        .unwrap();
    assert!(String::from_utf8(body).unwrap().starts_with("<svg"));
}

#[test]
fn zero_size_helpers_are_left_out_silently_unless_shown() {
    let helper = shape("h", (0, 0, 0, 10), 1);
    let line = shape("ln", (0, 20, 100, 0), 1);
    let events = vec![json!({ "kind": "ontimelinetick", "time": 0, "actions": [
        { "kind": "show", "objRef": { "type": "string", "value": "ln" } }] })];
    let lib =
        json!({ "commandset-1": { "nodeType": "path", "d": "M0,0L100,0", "stroke": "#000000" } });
    let i = run(slide(vec![helper, line], events), vec![], lib, vec![]);
    let objs = objects(&i);
    assert_eq!(objs.len(), 1);
    assert_eq!(objs[0]["id"], "ln");
    assert_eq!(objs[0]["kind"]["type"], "path");
    assert!(
        notes(&i).iter().all(|n| !n.contains("Left out")),
        "{:?}",
        notes(&i)
    );
}

#[test]
fn objects_past_the_limit_and_unknown_kinds_are_noted() {
    let mut list: Vec<Value> = (0..MAX_OBJECTS_PER_SLIDE + 3)
        .map(|n| shape(&format!("o{n}"), (0, 0, 10, 10), 1))
        .collect();
    list.insert(0, json!({ "kind": "hologram", "id": "x" }));
    list.insert(1, json!({ "kind": "table", "id": "t", "objects": [] }));
    let lib = json!({ "commandset-1": rect_node("#000000") });
    let i = run(slide(list, vec![]), vec![], lib, vec![]);
    let objs = objects(&i);
    assert_eq!(objs.len(), MAX_OBJECTS_PER_SLIDE - 2);
    let n = notes(&i);
    assert!(
        n.iter()
            .any(|s| s.contains("Left out: 5 objects past the limit of 4,000 per slide.")),
        "{n:?}"
    );
    assert!(n.iter().any(|s| s.contains("Left out: 1 tables.")), "{n:?}");
    assert!(
        n.iter().any(|s| s.contains("does not read (hologram)")),
        "{n:?}"
    );
}

#[test]
fn a_shape_whose_drawing_is_missing_keeps_its_text() {
    let with_text = with(
        shape("t", (0, 0, 200, 50), 99),
        "textLib",
        json!([text_entry("t", "Kept", "Face")]),
    );
    let bare = shape("b", (0, 0, 200, 50), 98);
    let i = run(
        slide(vec![with_text, bare], vec![]),
        vec![],
        json!({}),
        vec![],
    );
    let objs = objects(&i);
    assert_eq!(objs.len(), 1);
    assert_eq!(objs[0]["kind"]["text"], "Kept");
    assert!(
        notes(&i)
            .iter()
            .any(|s| s.contains("1 shapes whose drawing is missing"))
    );
}

#[test]
fn hostile_values_do_not_break_the_slide() {
    let weird = json!({ "kind": "vectorshape", "id": "w", "xPos": "x", "yPos": 1e300, "width": -5, "height": 10,
        "rotation": -90, "alpha": "half", "textLib": "nope", "imagelib": [{ "assetId": { "a": 1 } }],
        "data": { "vectorData": { "pr": { "l": "Elsewhere", "i": -1 } } } });
    let deep = (0..40).fold(shape("leaf", (0, 0, 10, 10), 1), |acc, n| {
        json!({ "kind": "objgroup", "id": format!("g{n}"), "xPos": 0, "yPos": 0, "width": 10, "height": 10, "objects": [acc] })
    });
    let bad_path = shape("bp", (0, 0, 10, 10), 2);
    let lib = json!({ "commandset-1": rect_node("#000000"),
        "commandset-2": { "nodeType": "path", "d": "M0 0 L 5", "fill": "#000000" } });
    let i = run(
        slide(vec![weird, deep, bad_path, json!(7), json!(null)], vec![]),
        vec![],
        lib,
        vec![],
    );
    let objs = objects(&i);
    assert!(objs.iter().all(|o| o["id"] != "leaf"));
    assert!(
        notes(&i).iter().any(|s| s.contains("nested too deep")),
        "{:?}",
        notes(&i)
    );
}

#[test]
fn svg_files_are_named_by_their_view() {
    let node = json!({ "nodeType": "g", "children": [
        { "nodeType": "line", "x1": 0, "y1": 0, "x2": 10, "y2": 10, "stroke": "#000000" } ] });
    let at = |id: &str, hx: i64| {
        with(
            shape(id, (0, 0, 10, 10), 1),
            "data",
            json!({
            "vectorData": { "pr": { "l": "Lib", "i": 1 } },
            "html5data": { "xPos": hx, "yPos": hx, "width": 10, "height": 10 } }),
        )
    };
    let i = run(
        slide(vec![at("a", 0), at("b", -3), at("c", 0)], vec![]),
        vec![],
        json!({ "commandset-1": node }),
        vec![],
    );
    let objs = objects(&i);
    let src = |id: &str| by_id(&objs, id)["kind"]["src"].as_str().unwrap().to_owned();
    assert_ne!(src("a"), src("b"));
    assert_eq!(src("a"), src("c"));
    let body = |s: String| {
        i.media
            .iter()
            .find(|(k, _)| *k == s)
            .map(|(_, b)| String::from_utf8(b.clone()).unwrap())
            .unwrap()
    };
    assert!(body(src("a")).contains("viewBox=\"0 0 10 10\""));
    assert!(body(src("b")).contains("viewBox=\"-3 -3 13 13\""));
}

#[test]
fn package_svg_pictures_keep_only_the_cleaned_bytes() {
    let o = with(
        shape("p1", (10, 20, 100, 80), 1),
        "imagelib",
        json!([{ "kind": "imagedata", "assetId": 7, "id": "01", "url": "", "altText": "A sign" }]),
    );
    let lib = json!({ "commandset-1": { "nodeType": "g", "children": [
        { "nodeType": "image", "data-original-image": "01" } ] } });
    let assets = vec![json!({ "kind": "asset", "id": 7, "url": "story_content/sign.svg" })];
    let raw = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" onload="alert(1)"><script>alert(2)</script><path d="M0 0L1 1"/></svg>"#.to_vec();
    let i = run(
        slide(vec![o], vec![]),
        assets,
        lib,
        vec![("story_content/sign.svg", raw)],
    );
    let objs = objects(&i);
    let src = by_id(&objs, "p1")["kind"]["src"]
        .as_str()
        .unwrap()
        .to_owned();
    let body = i
        .media
        .iter()
        .find(|(k, _)| *k == src)
        .map(|(_, b)| b.clone())
        .unwrap();
    let body = String::from_utf8(body).unwrap();
    assert!(body.starts_with("<svg"), "{body}");
    assert!(!body.contains("alert"), "{body}");
    assert!(!body.contains("onload"), "{body}");
}

#[test]
fn generated_svg_files_never_share_a_key_with_package_files() {
    // The package holds a real picture at the path a converted SVG asset would be named after.
    let pic = with(
        shape("p1", (0, 0, 10, 10), 1),
        "imagelib",
        json!([{ "kind": "imagedata", "assetId": 7, "id": "01", "url": "" }]),
    );
    let lib = json!({ "commandset-1": { "nodeType": "g", "children": [
        { "nodeType": "image", "data-original-image": "01" } ] } });
    let icon = json!({ "kind": "svgimage", "id": "icon", "xPos": 20, "yPos": 0, "width": 10, "height": 10,
        "data": { "imagedata": { "assetId": 4 } } });
    let assets = vec![
        json!({ "kind": "asset", "id": 7, "url": "story_content/ab.svg" }),
        json!({ "kind": "asset", "id": 4, "jsType": "jssvg", "dataId": "svg-ab", "url": "story_content/ab.js" }),
    ];
    let real = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><path d="M0 0L1 1" fill="#111111"/></svg>"##.to_vec();
    let js = b"window.globalProvideSvgData('svg-ab', \"<svg xmlns=\\\"http://www.w3.org/2000/svg\\\" viewBox=\\\"0 0 2 2\\\"></svg>\");".to_vec();
    let i = run(
        slide(vec![pic, icon], vec![]),
        assets,
        lib,
        vec![("story_content/ab.svg", real), ("story_content/ab.js", js)],
    );
    let objs = objects(&i);
    let a = by_id(&objs, "p1")["kind"]["src"]
        .as_str()
        .unwrap()
        .to_owned();
    let b = by_id(&objs, "icon")["kind"]["src"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(a, b);
    let body = |k: &str| {
        String::from_utf8(
            i.media
                .iter()
                .find(|(m, _)| m == k)
                .map(|(_, b)| b.clone())
                .unwrap(),
        )
        .unwrap()
    };
    assert!(body(&a).contains("#111111"), "{}", body(&a));
    assert!(body(&b).contains("0 0 2 2"), "{}", body(&b));
}
