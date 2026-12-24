//! M110 s3: the built-in designs in every built-in theme, and pictures of them to judge.
//!
//! `COURSECRAFT_DESIGN_SHEETS=<folder> cargo test -p coursecraft-ui-egui m110_s3_write -- --ignored`
//! writes the pictures.

use std::collections::HashMap;
use std::sync::Arc;

use coursecraft_course::{Course, ObjectKind, Size};
use coursecraft_render::{
    MediaFetch, MediaSource, RenderMode, RenderOptions, RgbaImage, encode_png, render_slide_rgba,
};
use serde_json::{Value, json};

use crate::Editor;
use crate::ribbon::gallery::apply;
use crate::ribbon::spec::Gallery;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");
const DESIGNS: [&str; 4] = ["cover-block", "margin-title", "two-cards", "picture-edge"];
const SIZES: [(u32, u32); 3] = [(1280, 720), (960, 720), (720, 1280)];

struct Pictures(HashMap<&'static str, Arc<[u8]>>);

impl MediaSource for Pictures {
    fn get(&self, src: &str) -> MediaFetch {
        self.0
            .get(src)
            .cloned()
            .map_or(MediaFetch::Missing, MediaFetch::Ready)
    }
}

fn pictures() -> Pictures {
    let hero: &[u8] = include_bytes!("../../../examples/safety-basics/media/hero.jpg");
    let lifting: &[u8] = include_bytes!("../../../examples/safety-basics/media/lifting.jpg");
    Pictures(HashMap::from([
        ("media/hero.jpg", Arc::from(hero)),
        ("media/lifting.jpg", Arc::from(lifting)),
    ]))
}

/// An editor on a course of `size` in built-in theme `theme`.
fn themed(theme: usize, (w, h): (u32, u32)) -> Editor {
    let mut course = Course::from_json(HELLO_COURSE).unwrap_or_else(|e| panic!("{e}"));
    course.slide_size = Size { w, h };
    let mut editor = Editor::new(course);
    apply(&mut editor, Gallery::Themes, theme);
    editor
}

fn run(editor: &mut Editor, id: &str, params: Value) -> Value {
    editor
        .session
        .execute(id, &params)
        .unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn fill(editor: &mut Editor, slide: &str, place: &str, kind: Value) {
    run(
        editor,
        "slide.fill_placeholder",
        json!({ "slide": slide, "placeholder": place, "kind": kind }),
    );
}

fn words(text: &str) -> Value {
    json!({ "type": "text", "text": text })
}

fn bullets(lines: &[&str]) -> Value {
    json!({
        "type": "text",
        "text": lines.join("\n"),
        "paragraphs": lines.iter().map(|_| json!({ "list": "bullet", "space_after": 14.0 }))
            .collect::<Vec<_>>()
    })
}

fn headed(heading: &str, body: &str) -> Value {
    json!({
        "type": "text",
        "text": format!("{heading}\n{body}"),
        "runs": [ { "text": format!("{heading}\n"), "bold": true }, { "text": body } ],
        "paragraphs": [ { "space_after": 16.0 }, { "line_spacing": 1.15 } ]
    })
}

/// A new slide on `design` with training content; returns its id.
fn slide_of(editor: &mut Editor, design: &str, with_picture: bool) -> String {
    let out = run(
        editor,
        "slide.add_with_layout",
        json!({ "layout": format!("builtin:{design}") }),
    );
    let id = out["id"]
        .as_str()
        .unwrap_or_else(|| panic!("id"))
        .to_owned();
    // Starting a slide fills its title with an empty box; take it out and fill it with words.
    let empty: Vec<String> = editor
        .session
        .course
        .slide(&id)
        .map(|s| s.objects.iter().map(|o| o.id.clone()).collect())
        .unwrap_or_default();
    for object in empty {
        run(
            editor,
            "object.delete",
            json!({ "slide": id, "object": object }),
        );
    }
    let picture = |src: &str| json!({ "type": "image", "src": src, "alt": "Work area" });
    let src = match design {
        "cover-block" => {
            fill(editor, &id, "title", words("Working safely at height"));
            fill(
                editor,
                &id,
                "subtitle",
                words("A short course for warehouse and site teams"),
            );
            Some("media/hero.jpg")
        }
        "margin-title" => {
            fill(editor, &id, "title", words("Before you climb"));
            fill(
                editor,
                &id,
                "content",
                bullets(&[
                    "Check the ladder for cracks, bent rungs and missing feet.",
                    "Stand it on firm, level ground, one metre out for every four metres up.",
                    "Keep three points of contact while you climb.",
                    "Ask a colleague to hold the base where people walk past.",
                ]),
            );
            None
        }
        "two-cards" => {
            fill(editor, &id, "title", words("Fix it or report it?"));
            fill(
                editor,
                &id,
                "content",
                headed(
                    "Fix it yourself",
                    "Wipe up a small spill, move a loose cable out of the walkway and close \
                     open drawers as soon as you see them.",
                ),
            );
            fill(
                editor,
                &id,
                "content2",
                headed(
                    "Report it",
                    "Damaged racking, bare wiring and leaking chemicals go to your supervisor \
                     before anyone works nearby.",
                ),
            );
            None
        }
        _ => {
            fill(editor, &id, "title", words("Lift with your legs"));
            fill(
                editor,
                &id,
                "content",
                words(
                    "Stand close to the load, bend your knees and keep your back straight. If \
                     it is heavy or awkward, ask for help or use a trolley.",
                ),
            );
            Some("media/lifting.jpg")
        }
    };
    if let Some(src) = src.filter(|_| with_picture) {
        fill(editor, &id, "picture", picture(src));
        // Moving to the same design with the picture's size crops it to fill the place.
        run(
            editor,
            "slide.set_design",
            json!({ "slides": [id], "design": format!("builtin:{design}"),
                    "sizes": { src: natural(src) } }),
        );
        // The people in these pictures stand on the right: move the crop there, as an
        // author would.
        for object in editor
            .session
            .course
            .slide_mut(&id)
            .into_iter()
            .flat_map(|s| &mut s.objects)
        {
            if let ObjectKind::Image { crop: Some(c), .. } = &mut object.kind {
                c.x = (1.0 - c.w) * 0.94;
            }
        }
    }
    id
}

fn natural(src: &str) -> [f32; 2] {
    let bytes = match pictures().get(src) {
        MediaFetch::Ready(bytes) => bytes,
        _ => panic!("{src}"),
    };
    let size = image_size(&bytes).unwrap_or_else(|| panic!("size of {src}"));
    [size.0 as f32, size.1 as f32]
}

/// The pixel size in a JPEG's frame header.
fn image_size(b: &[u8]) -> Option<(u16, u16)> {
    let mut i = 2;
    while i + 9 < b.len() {
        let (marker, len) = (b[i + 1], u16::from_be_bytes([b[i + 2], b[i + 3]]));
        if matches!(marker, 0xC0..=0xC3) {
            let h = u16::from_be_bytes([b[i + 5], b[i + 6]]);
            return Some((u16::from_be_bytes([b[i + 7], b[i + 8]]), h));
        }
        i += 2 + usize::from(len);
    }
    None
}

#[test]
fn m110_s3_every_design_is_readable_in_every_built_in_theme_and_size() {
    for theme in 0..8 {
        for size in SIZES {
            let mut editor = themed(theme, size);
            for design in DESIGNS {
                let id = slide_of(&mut editor, design, false);
                let course = &editor.session.course;
                let slide = course.slide(&id).unwrap_or_else(|| panic!("slide"));
                let layout = slide
                    .master
                    .as_deref()
                    .and_then(|m| course.master(m))
                    .unwrap_or_else(|| panic!("layout"));
                for object in &slide.objects {
                    let ObjectKind::Text { style, .. } = &object.kind else {
                        continue;
                    };
                    let f = object.frame;
                    let under = layout
                        .objects
                        .iter()
                        .filter(|o| {
                            o.frame.x <= f.x + 0.01
                                && o.frame.y <= f.y + 0.01
                                && o.frame.x + o.frame.w + 0.01 >= f.x + f.w
                                && o.frame.y + o.frame.h + 0.01 >= f.y + f.h
                        })
                        .filter_map(|o| match &o.kind {
                            ObjectKind::Shape { fill, .. } => Some(fill),
                            _ => None,
                        })
                        .next_back()
                        .unwrap_or_else(|| course.slide_background(slide));
                    let ratio = coursecraft_course::contrast_ratio(
                        coursecraft_course::parse_color(&style.color)
                            .unwrap_or_else(|| panic!("text colour")),
                        coursecraft_course::parse_color(under).unwrap_or_else(|| panic!("fill")),
                    );
                    assert!(
                        ratio >= 4.5,
                        "theme {theme} {size:?} {design} {}: {ratio}",
                        object.name
                    );
                }
                let findings: Vec<String> = course
                    .audit()
                    .findings
                    .iter()
                    .filter(|f| f.check == "contrast" && f.slide.as_deref() == Some(id.as_str()))
                    .map(|f| format!("{:?}: {}", f.object, f.message))
                    .collect();
                assert!(findings.is_empty(), "theme {theme} {design}: {findings:?}");
            }
        }
    }
}

fn draw(course: &Course, id: &str, width: u32) -> RgbaImage {
    let options = RenderOptions {
        width,
        mode: RenderMode::Player,
        layers: Vec::new(),
        at_ms: Some(4000),
    };
    render_slide_rgba(course, id, &options, &pictures()).unwrap_or_else(|e| panic!("{e}"))
}

/// `tiles` in two columns on a mid grey ground.
fn sheet(tiles: &[RgbaImage]) -> RgbaImage {
    const GAP: u32 = 16;
    let (tw, th) = (tiles[0].width, tiles[0].height);
    let rows = tiles.len().div_ceil(2) as u32;
    let width = 2 * tw + 3 * GAP;
    let height = rows * th + (rows + 1) * GAP;
    let mut pixels = [128u8, 128, 128, 255].repeat((width * height) as usize);
    for (i, tile) in tiles.iter().enumerate() {
        let left = GAP + (i as u32 % 2) * (tw + GAP);
        let top = GAP + (i as u32 / 2) * (th + GAP);
        for y in 0..th.min(tile.height) {
            let from = (y * tile.width * 4) as usize;
            let to = (((top + y) * width + left) * 4) as usize;
            let len = (tw * 4) as usize;
            pixels[to..to + len].copy_from_slice(&tile.pixels[from..from + len]);
        }
    }
    RgbaImage {
        width,
        height,
        pixels,
    }
}

#[test]
#[ignore = "writes pictures; set COURSECRAFT_DESIGN_SHEETS to a folder"]
fn m110_s3_write_design_pictures() {
    let Ok(folder) = std::env::var("COURSECRAFT_DESIGN_SHEETS") else {
        return;
    };
    let folder = std::path::PathBuf::from(folder);
    std::fs::create_dir_all(&folder).unwrap_or_else(|e| panic!("{e}"));
    let save = |name: String, image: &RgbaImage| {
        let png = encode_png(image).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(folder.join(name), png).unwrap_or_else(|e| panic!("{e}"));
    };
    let themes = [(0, "coursecraft"), (3, "ember"), (6, "night")];
    for (size, tag) in [
        ((1280, 720), "16x9"),
        ((960, 720), "4x3"),
        ((720, 1280), "tall"),
    ] {
        for (theme, name) in themes {
            let mut editor = themed(theme, size);
            let mut tiles = Vec::new();
            let mut jobs: Vec<(&str, bool, &str)> =
                DESIGNS.iter().map(|d| (*d, true, "")).collect();
            jobs.push(("cover-block", false, "-empty"));
            jobs.push(("picture-edge", false, "-empty"));
            for (design, with_picture, suffix) in jobs {
                let id = slide_of(&mut editor, design, with_picture);
                let full = draw(&editor.session.course, &id, size.0);
                save(format!("{name}-{tag}-{design}{suffix}.png"), &full);
                tiles.push(draw(&editor.session.course, &id, size.0 / 2));
            }
            save(format!("sheet-{name}-{tag}.png"), &sheet(&tiles));
        }
    }
}
