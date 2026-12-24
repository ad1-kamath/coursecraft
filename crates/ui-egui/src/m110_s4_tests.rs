//! M110 s4: all the built-in designs with content, across the built-in themes, and pictures
//! of them to judge.
//!
//! `COURSECRAFT_DESIGN_SHEETS=<folder> cargo test -p coursecraft-ui-egui m110_s4_write -- --ignored`
//! writes the pictures.

use std::collections::HashMap;
use std::sync::Arc;

use coursecraft_course::{Color, Course, ObjectKind, PlaceholderKind, Size, Slide};
use coursecraft_logic::Player;
use coursecraft_render::{
    FocusTarget, MediaFetch, MediaSource, RenderMode, RenderOptions, RgbaImage, encode_png,
    render_slide_rgba_with_provider,
};
use serde_json::{Value, json};

use crate::Editor;
use crate::ribbon::gallery::apply;
use crate::ribbon::spec::Gallery;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

pub(super) const DESIGNS: [&str; 20] = [
    "cover-block",
    "cover-band",
    "cover-type",
    "section-fill",
    "section-number",
    "margin-title",
    "text-panel",
    "two-cards",
    "three-cards",
    "two-columns",
    "compare",
    "picture-edge",
    "picture-top",
    "picture-full",
    "picture-pair",
    "quote",
    "big-number",
    "steps-three",
    "steps-four",
    "closing",
];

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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Words {
    Normal,
    Short,
    Long,
    Arabic,
}

/// The pixel size in a JPEG's frame header.
fn natural(src: &str) -> [f32; 2] {
    let MediaFetch::Ready(b) = pictures().get(src) else {
        panic!("{src}")
    };
    let mut i = 2;
    while i + 9 < b.len() {
        let (marker, len) = (b[i + 1], u16::from_be_bytes([b[i + 2], b[i + 3]]));
        if matches!(marker, 0xC0..=0xC3) {
            let h = u16::from_be_bytes([b[i + 5], b[i + 6]]);
            let w = u16::from_be_bytes([b[i + 7], b[i + 8]]);
            return [f32::from(w), f32::from(h)];
        }
        i += 2 + usize::from(len);
    }
    panic!("no size in {src}")
}

/// An editor on a course of `size` in built-in theme `theme`, with no slides of its own.
pub(super) fn themed(theme: usize, (w, h): (u32, u32), language: Option<&str>) -> Editor {
    let mut course = Course::from_json(HELLO_COURSE).unwrap_or_else(|e| panic!("{e}"));
    course.slide_size = Size { w, h };
    course.language = language.map(str::to_owned);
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

/// A heading-sized string for the place, by what it is for.
fn words(design: &str, place: &str, words: Words) -> Vec<String> {
    let one = |s: &str| vec![s.to_owned()];
    let list = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect();
    if words == Words::Arabic {
        return match place {
            "title" => one("العمل الآمن على ارتفاع"),
            "number" => one("3"),
            "quote" => one("السلامة تبدأ قبل أن تصعد أول درجة من السلم."),
            "name" => one("مشرف المستودع"),
            "subtitle" => one("دورة قصيرة لفرق المستودعات"),
            "next" => one("التالي: فحص السلم"),
            p if p.starts_with("heading") => one("افحص أولا"),
            p if p.starts_with("caption") => one("ضع السلم على أرض مستوية"),
            _ => list(&["افحص السلم قبل استخدامه.", "ثبته على أرض مستوية."]),
        };
    }
    if words == Words::Short {
        return match place {
            "title" => one("Ladder safety"),
            "number" => one("3"),
            "quote" => one("Look first."),
            "name" => one("Site lead"),
            "subtitle" => one("For site teams"),
            "next" => one("Next: the checklist"),
            p if p.starts_with("heading") => one("Check"),
            p if p.starts_with("caption") => one("On firm ground"),
            _ => one("Check it before you climb."),
        };
    }
    if words == Words::Long {
        return match place {
            "title" => one("Working safely at height in busy warehouses and on open sites"),
            "number" => one("12/14"),
            "quote" => one(
                "The safest climb is the one you planned on the ground: check the ladder, \
                 clear the area, and ask someone to hold the base before you take the first step.",
            ),
            "name" => one("A warehouse supervisor with twenty years on the floor"),
            "subtitle" => one(
                "A short course for warehouse, site and maintenance teams, including new \
                 starters and contractors",
            ),
            "next" => {
                one("Next, walk through the pre-use checklist with a colleague on your shift")
            }
            p if p.starts_with("heading") => one("Before you start the job"),
            p if p.starts_with("caption") => {
                one("Stand it on firm, level ground, one metre out for every four metres up")
            }
            _ if design.starts_with("steps") => one(
                "Check the ladder for cracks, bent rungs and missing feet, and tag it out if \
                 anything looks wrong.",
            ),
            _ => list(&[
                "Check the ladder for cracks, bent rungs, loose fittings and missing feet.",
                "Stand it on firm, level ground, one metre out for every four metres up.",
                "Keep three points of contact while you climb and never carry heavy loads.",
                "Ask a colleague to hold the base wherever people walk past.",
                "Report damaged equipment to your supervisor and tag it out of use.",
            ]),
        };
    }
    match (design, place) {
        ("cover-block" | "cover-band" | "cover-type", "title") => one("Working safely at height"),
        ("cover-block" | "cover-band" | "cover-type", "subtitle") => {
            one("A short course for warehouse and site teams")
        }
        ("section-fill", "title") => one("Using ladders"),
        ("section-fill", "content") => one("Part two of four. About six minutes."),
        ("section-number", "number") => one("2"),
        ("section-number", "title") => one("Using ladders"),
        ("section-number", "content") => {
            one("Choose the right ladder, set it up well and climb it safely.")
        }
        ("margin-title", "title") => one("Before you climb"),
        ("text-panel", "title") => one("Three points of contact"),
        ("text-panel", "content") => list(&[
            "Two hands and one foot, or two feet and one hand, stay on the ladder.",
            "Carry tools on a belt, not in your hands.",
            "Face the rungs on the way up and down.",
        ]),
        ("two-cards", "title") => one("Fix it or report it?"),
        ("two-cards", "content") => one(
            "Wipe up a small spill, move a loose cable out of the walkway and close open drawers \
             as soon as you see them.",
        ),
        ("two-cards", "content2") => one(
            "Damaged racking, bare wiring and leaking chemicals go to your supervisor before \
             anyone works nearby.",
        ),
        ("three-cards", "title") => one("Choose your access"),
        ("three-cards", "content") => one("Kick stool: reach up to half a metre higher."),
        ("three-cards", "content2") => one("Stepladder: short jobs on a level floor."),
        ("three-cards", "content3") => one("Platform: longer work that needs both hands."),
        ("two-columns", "title") => one("Indoors and outdoors"),
        ("two-columns", "content") => list(&[
            "Keep aisles clear around the base.",
            "Lock doors that open towards you.",
        ]),
        ("two-columns", "content2") => list(&[
            "Stop when the wind picks up.",
            "Never lean a ladder on a gutter.",
        ]),
        ("compare", "title") => one("Safe or unsafe?"),
        ("compare", "heading") => one("Do"),
        ("compare", "heading2") => one("Do not"),
        ("compare", "content") => list(&[
            "Set the ladder on firm ground.",
            "Keep your belt buckle between the rails.",
        ]),
        ("compare", "content2") => list(&[
            "Stand on the top two rungs.",
            "Reach out to move further along.",
        ]),
        ("picture-edge", "title") => one("Lift with your legs"),
        ("picture-top", "title") => one("A clear walkway"),
        ("picture-top", "content") => one(
            "Put stock away as it arrives. A clear walkway means nobody has to step round a box \
             while carrying a load.",
        ),
        ("picture-full", "title") => one("Your shift starts here"),
        ("picture-full", "content") => one("Walk your area before you begin."),
        ("picture-pair", "title") => one("Spot the difference"),
        ("picture-pair", "caption") => one("Ready: the aisle is clear and lit."),
        ("picture-pair", "caption2") => one("Ready: the load is held close."),
        ("quote", "quote") => {
            one("I check the ladder every time, even when I used it an hour ago.")
        }
        ("quote", "name") => one("A warehouse team leader"),
        ("big-number", "number") => one("40%"),
        ("big-number", "title") => one("of falls start on a ladder"),
        ("big-number", "content") => {
            one("A two-minute check before you climb removes most of the causes.")
        }
        ("steps-three" | "steps-four", "title") => one("Set up in order"),
        ("steps-three" | "steps-four", "heading") => one("Check"),
        ("steps-three" | "steps-four", "heading2") => one("Place"),
        ("steps-three" | "steps-four", "heading3") => one("Secure"),
        ("steps-four", "heading4") => one("Climb"),
        ("steps-three" | "steps-four", "content") => one("Look at the rungs, feet and locks."),
        ("steps-three" | "steps-four", "content2") => one("Firm ground, four up for one out."),
        ("steps-three" | "steps-four", "content3") => one("Tie it off or have it held."),
        ("steps-four", "content4") => one("Face the rungs. Three points."),
        ("closing", "title") => one("Climb safely"),
        ("closing", "content") => list(&[
            "Check before every use.",
            "Keep three points of contact.",
            "Report damage at once.",
        ]),
        ("closing", "next") => one("Next: take the five-question check."),
        _ => list(&[
            "Check the ladder for cracks, bent rungs and missing feet.",
            "Stand it on firm, level ground.",
            "Keep three points of contact while you climb.",
        ]),
    }
}

/// A new slide on `design` with content in every place; returns its id.
pub(super) fn slide_of(
    editor: &mut Editor,
    design: &str,
    with_picture: bool,
    text: Words,
) -> String {
    filled(editor, design, with_picture, text, false)
}

/// [`slide_of`], filling the places last to first when `backwards`.
fn filled(
    editor: &mut Editor,
    design: &str,
    with_picture: bool,
    text: Words,
    backwards: bool,
) -> String {
    let out = run(
        editor,
        "slide.add_with_layout",
        json!({ "layout": format!("builtin:{design}") }),
    );
    let id = out["id"]
        .as_str()
        .unwrap_or_else(|| panic!("id"))
        .to_owned();
    // Starting a slide fills its title with an empty box; take it out to fill it with words.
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
    let course = &editor.session.course;
    let slide = course.slide(&id).unwrap_or_else(|| panic!("slide"));
    let places: Vec<(String, PlaceholderKind)> = course
        .slide_placeholders(slide)
        .into_iter()
        .filter_map(|p| Some((p.id.clone(), p.placeholder?)))
        .collect();
    let mut shown = 0;
    let mut places = places;
    if backwards {
        places.reverse();
    }
    for (place, kind) in places {
        if kind == PlaceholderKind::Picture {
            if with_picture {
                let src = ["media/hero.jpg", "media/lifting.jpg"][shown % 2];
                shown += 1;
                run(
                    editor,
                    "slide.fill_placeholder",
                    json!({ "slide": id, "placeholder": place, "size": natural(src),
                            "kind": { "type": "image", "src": src, "alt": "Work area" } }),
                );
                // The people in these pictures stand on the right: move the crop there.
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
            continue;
        }
        let lines = words(design, &place, text);
        let listed = lines.len() > 1;
        let kind = if listed {
            json!({ "type": "text", "text": lines.join("\n"),
                    "paragraphs": lines.iter()
                        .map(|_| json!({ "list": "bullet", "space_after": 14.0 }))
                        .collect::<Vec<_>>() })
        } else {
            json!({ "type": "text", "text": lines.join("") })
        };
        run(
            editor,
            "slide.fill_placeholder",
            json!({ "slide": id, "placeholder": place, "kind": kind }),
        );
    }
    id
}

/// Every text on `slide` and on its layout against what is drawn behind it.
fn assert_readable(course: &Course, slide: &Slide, what: &str) {
    let layout = slide
        .master
        .as_deref()
        .and_then(|m| course.master(m))
        .unwrap_or_else(|| panic!("layout"));
    for object in slide.objects.iter().chain(&layout.objects) {
        let ObjectKind::Text { style, fill, .. } = &object.kind else {
            continue;
        };
        let f = object.frame;
        let under: &Color = fill.as_ref().unwrap_or_else(|| {
            layout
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
                .unwrap_or_else(|| course.slide_background(slide))
        });
        let ratio = coursecraft_course::contrast_ratio(
            coursecraft_course::parse_color(&style.color).unwrap_or_else(|| panic!("text")),
            coursecraft_course::parse_color(under).unwrap_or_else(|| panic!("fill")),
        );
        assert!(ratio >= 4.5, "{what} {}: {ratio}", object.id);
    }
}

#[test]
fn m110_s4_every_design_stays_readable_from_any_theme_to_any_other() {
    for from in 0..8 {
        let mut editor = themed(from, (1280, 720), None);
        let ids: Vec<String> = DESIGNS
            .iter()
            .map(|d| slide_of(&mut editor, d, false, Words::Short))
            .collect();
        let course = editor.session.course.clone();
        for to in 0..8 {
            let target = themed(to, (1280, 720), None).session.course.theme;
            let (redrawn, _) =
                coursecraft_engine::apply_theme(&course, &target).unwrap_or_else(|e| panic!("{e}"));
            for (design, id) in DESIGNS.iter().zip(&ids) {
                let slide = redrawn.slide(id).unwrap_or_else(|| panic!("slide"));
                assert_readable(&redrawn, slide, &format!("{from}->{to} {design}"));
            }
        }
    }
}

/// The learner's Tab and screen-reader order of the slide's filled places is the design's.
fn assert_read_in_design_order(course: &Course, id: &str, what: &str) {
    let slide = course.slide(id).unwrap_or_else(|| panic!("slide"));
    let layout = slide
        .master
        .as_deref()
        .and_then(|m| course.master(m))
        .unwrap_or_else(|| panic!("layout"));
    let want: Vec<String> = layout
        .objects
        .iter()
        .filter(|p| p.is_placeholder())
        .filter_map(|p| Some(slide.place_filler(&p.id, p.placeholder?)?.id.clone()))
        .collect();
    let mut alone = course.clone();
    alone.start_slide = Some(id.to_owned());
    let mut player = Player::new(&alone).unwrap_or_else(|e| panic!("{what}: {e:?}"));
    player.handle(&coursecraft_logic::Input::Start);
    let items = coursecraft_render::compose(&player);
    let tree = coursecraft_render::build_access_tree(
        &player,
        &coursecraft_render::PlayerFrame::new(),
        &items,
        false,
        false,
    );
    let read: Vec<String> = tree
        .nodes
        .iter()
        .filter_map(|n| match &n.target {
            Some(FocusTarget::Object(o)) if want.contains(o) => Some(o.clone()),
            _ => n
                .key
                .strip_prefix(&format!("object:{id}:"))
                .filter(|o| want.iter().any(|w| w.as_str() == *o))
                .map(str::to_owned),
        })
        .collect();
    assert_eq!(read, want, "{what}");
}

#[test]
fn m110_s4_the_learner_tabs_and_hears_places_in_the_designs_order() {
    let mut editor = themed(0, (1280, 720), None);
    for design in DESIGNS {
        let id = filled(&mut editor, design, true, Words::Normal, true);
        assert_read_in_design_order(&editor.session.course, &id, design);
    }
}

#[test]
fn m110_s4_a_switched_slide_is_read_in_the_new_designs_order() {
    let mut editor = themed(0, (1280, 720), None);
    // The full picture is read before its title; the designs switched to read the title first.
    for (from, to) in [
        ("picture-full", "picture-pair"),
        ("picture-full", "picture-edge"),
        ("compare", "steps-four"),
        ("big-number", "closing"),
    ] {
        let id = filled(&mut editor, from, true, Words::Normal, true);
        run(
            &mut editor,
            "slide.set_design",
            json!({ "slides": [id], "design": format!("builtin:{to}"), "leftovers": "keep" }),
        );
        assert_read_in_design_order(&editor.session.course, &id, &format!("{from} -> {to}"));
    }
}

#[test]
fn m110_s4_switching_from_any_design_to_any_other_loses_nothing() {
    let content = |course: &Course, id: &str| -> Vec<String> {
        let slide = course.slide(id).unwrap_or_else(|| panic!("slide"));
        let mut all: Vec<String> = slide
            .objects
            .iter()
            .filter_map(|o| match &o.kind {
                ObjectKind::Text { text, .. } => Some(format!("{}: {text}", o.id)),
                ObjectKind::Image { src, .. } => Some(format!("{}: {src}", o.id)),
                _ => None,
            })
            .collect();
        all.sort();
        all
    };
    let mut editor = themed(0, (1280, 720), None);
    let ids: Vec<String> = DESIGNS
        .iter()
        .map(|d| slide_of(&mut editor, d, true, Words::Normal))
        .collect();
    let full = editor.session.course.clone();
    for (from, id) in DESIGNS.iter().zip(&ids) {
        let before = content(&full, id);
        assert!(!before.is_empty(), "{from}");
        for to in DESIGNS {
            let mut editor = Editor::new(full.clone());
            run(
                &mut editor,
                "slide.design_fit",
                json!({ "slide": id, "design": format!("builtin:{to}") }),
            );
            run(
                &mut editor,
                "slide.set_design",
                json!({ "slides": [id], "design": format!("builtin:{to}"), "leftovers": "keep" }),
            );
            assert_eq!(
                content(&editor.session.course, id),
                before,
                "{from} -> {to}"
            );
        }
    }
}

/// `fonts` also draws with installed fonts, for scripts the bundled ones leave out.
fn draw(course: &Course, id: &str, width: u32, fonts: bool) -> RgbaImage {
    let options = RenderOptions {
        width,
        mode: RenderMode::Player,
        layers: Vec::new(),
        at_ms: Some(4000),
    };
    let provider = fonts.then(|| {
        Arc::new(crate::IndexFontProvider::desktop().clone())
            as Arc<dyn coursecraft_render::SystemFontProvider>
    });
    render_slide_rgba_with_provider(course, id, &options, &pictures(), provider)
        .unwrap_or_else(|e| panic!("{e}"))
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

/// A set of sheets: name, theme, slide size, pictures, words and language.
type Run = (
    &'static str,
    usize,
    (u32, u32),
    bool,
    Words,
    Option<&'static str>,
);

#[test]
#[ignore = "writes pictures; set COURSECRAFT_DESIGN_SHEETS to a folder"]
fn m110_s4_write_design_pictures() {
    let Ok(folder) = std::env::var("COURSECRAFT_DESIGN_SHEETS") else {
        return;
    };
    let folder = std::path::PathBuf::from(folder);
    std::fs::create_dir_all(&folder).unwrap_or_else(|e| panic!("{e}"));
    let runs: [Run; 9] = [
        ("default", 0, (1280, 720), true, Words::Normal, None),
        ("ember", 3, (1280, 720), true, Words::Normal, None),
        ("night", 6, (1280, 720), true, Words::Normal, None),
        ("nopicture", 0, (1280, 720), false, Words::Normal, None),
        ("short", 0, (1280, 720), true, Words::Short, None),
        ("long", 0, (1280, 720), true, Words::Long, None),
        ("4x3", 0, (960, 720), true, Words::Normal, None),
        ("tall", 0, (720, 1280), true, Words::Normal, None),
        ("rtl", 0, (1280, 720), true, Words::Arabic, Some("ar")),
    ];
    for (tag, theme, size, picture, text, language) in runs {
        let mut editor = themed(theme, size, language);
        let tiles: Vec<RgbaImage> = DESIGNS
            .iter()
            .map(|d| {
                let id = slide_of(&mut editor, d, picture, text);
                draw(&editor.session.course, &id, size.0 / 2, language.is_some())
            })
            .collect();
        let per = if size.1 > size.0 { 4 } else { 6 };
        for (n, chunk) in tiles.chunks(per).enumerate() {
            let png = encode_png(&sheet(chunk)).unwrap_or_else(|e| panic!("{e}"));
            std::fs::write(folder.join(format!("{tag}-{}.png", n + 1)), png)
                .unwrap_or_else(|e| panic!("{e}"));
        }
    }
}

#[test]
fn m110_s4_a_picture_picked_for_a_place_is_cropped_to_fill_it() {
    let mut editor = themed(0, (1280, 720), None);
    let id = slide_of(&mut editor, "cover-block", false, Words::Short);
    let src = "media/hero.jpg";
    let MediaFetch::Ready(bytes) = pictures().get(src) else {
        panic!("no picture");
    };
    editor.set_media(vec![(src.to_owned(), bytes)]);
    let filled = editor.run_placeholder_fill(
        &id,
        "picture",
        json!({ "type": "image", "src": src, "alt": "Work area" }),
    );
    assert!(filled);
    let slide = editor
        .session
        .course
        .slide(&id)
        .unwrap_or_else(|| panic!("slide"));
    let cropped = slide
        .objects
        .iter()
        .any(|o| matches!(&o.kind, ObjectKind::Image { crop: Some(_), .. }));
    assert!(cropped, "the picture was fitted inside, not cropped");
}
