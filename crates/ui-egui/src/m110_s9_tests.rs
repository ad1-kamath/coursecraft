//! M110 s9: the six built-in theme packs, applied to a course, and pictures of them.
//!
//! `COURSECRAFT_PACK_SHEETS=<folder> cargo test -p coursecraft-ui-egui m110_s9_write -- --ignored`
//! writes the pictures.

use std::collections::HashMap;
use std::sync::Arc;

use coursecraft_engine::{builtin_theme_pack, builtin_theme_pack_list};
use coursecraft_render::{
    MediaFetch, MediaSource, RenderMode, RenderOptions, RgbaImage, encode_png,
    render_slide_rgba_with_provider,
};

use crate::m110_s4_tests::{DESIGNS, Words, slide_of, themed};
use crate::theme_packs::LoadedPack;
use crate::{Editor, IndexFontProvider};

struct Files(HashMap<String, Arc<[u8]>>);

impl MediaSource for Files {
    fn get(&self, src: &str) -> MediaFetch {
        self.0
            .get(src)
            .cloned()
            .map_or(MediaFetch::Missing, MediaFetch::Ready)
    }
}

fn files(editor: &Editor) -> Files {
    let hero: &[u8] = include_bytes!("../../../examples/safety-basics/media/hero.jpg");
    let lifting: &[u8] = include_bytes!("../../../examples/safety-basics/media/lifting.jpg");
    let mut out: HashMap<String, Arc<[u8]>> = editor
        .media
        .iter()
        .map(|(name, bytes)| (name.clone(), Arc::clone(bytes)))
        .collect();
    out.insert("media/hero.jpg".to_owned(), Arc::from(hero));
    out.insert("media/lifting.jpg".to_owned(), Arc::from(lifting));
    Files(out)
}

/// An editor whose course has the built-in pack `key` applied, in `variant`.
pub(super) fn with_pack(
    key: &str,
    variant: Option<&str>,
    size: (u32, u32),
    language: Option<&str>,
) -> Editor {
    let mut editor = themed(0, size, language);
    let pack = builtin_theme_pack(key).unwrap_or_else(|| panic!("{key}"));
    editor.open_theme_pack(
        Ok(LoadedPack {
            pack: Arc::new(pack),
            warnings: Vec::new(),
        }),
        false,
    );
    if let Some(dialog) = &mut editor.ui.theme_packs.dialog {
        dialog.variant = variant.map(str::to_owned);
    }
    editor.apply_open_theme_pack();
    assert!(!editor.has_open_theme_pack(), "{key} was not applied");
    editor
}

fn draw(editor: &Editor, id: &str, width: u32, system: bool) -> RgbaImage {
    let options = RenderOptions {
        width,
        mode: RenderMode::Player,
        layers: Vec::new(),
        at_ms: Some(4000),
    };
    let provider = system.then(|| {
        Arc::new(IndexFontProvider::desktop().clone())
            as Arc<dyn coursecraft_render::SystemFontProvider>
    });
    render_slide_rgba_with_provider(
        &editor.session.course,
        id,
        &options,
        &files(editor),
        provider,
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

/// `tiles` in `columns` columns on a mid grey ground.
fn sheet(tiles: &[RgbaImage], columns: u32) -> RgbaImage {
    const GAP: u32 = 14;
    let (tw, th) = (tiles[0].width, tiles[0].height);
    let rows = (tiles.len() as u32).div_ceil(columns);
    let width = columns * tw + (columns + 1) * GAP;
    let height = rows * th + (rows + 1) * GAP;
    let mut pixels = [128u8, 128, 128, 255].repeat((width * height) as usize);
    for (i, tile) in tiles.iter().enumerate() {
        let left = GAP + (i as u32 % columns) * (tw + GAP);
        let top = GAP + (i as u32 / columns) * (th + GAP);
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

fn tiles(
    editor: &mut Editor,
    designs: &[&str],
    text: Words,
    width: u32,
    system: bool,
) -> Vec<RgbaImage> {
    designs
        .iter()
        .map(|d| {
            let id = slide_of(editor, d, true, text);
            draw(editor, &id, width, system)
        })
        .collect()
}

#[test]
#[ignore = "writes pictures; set COURSECRAFT_PACK_SHEETS to a folder"]
fn m110_s9_write_pack_pictures() {
    let Ok(folder) = std::env::var("COURSECRAFT_PACK_SHEETS") else {
        return;
    };
    let folder = std::path::PathBuf::from(folder);
    std::fs::create_dir_all(&folder).unwrap_or_else(|e| panic!("{e}"));
    let save = |name: String, image: &RgbaImage| {
        let png = encode_png(image).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(folder.join(name), png).unwrap_or_else(|e| panic!("{e}"));
    };
    let only = std::env::var("COURSECRAFT_PACK_ONLY").unwrap_or_default();
    let wanted = std::env::var("COURSECRAFT_PACK_KINDS").unwrap_or_default();
    let kind = |k: &str| wanted.is_empty() || wanted.contains(k);
    for info in builtin_theme_pack_list() {
        let name = info.name.to_lowercase();
        if !only.is_empty() && !only.contains(&name) {
            continue;
        }
        if kind("main") {
            let mut editor = with_pack(info.key, None, (1280, 720), None);
            let all = tiles(&mut editor, &DESIGNS, Words::Normal, 480, false);
            save(format!("{name}-main.png"), &sheet(&all, 4));
        }
        if kind("variants") {
            let pack = builtin_theme_pack(info.key).unwrap_or_else(|| panic!("pack"));
            let mut all = Vec::new();
            let variants = std::iter::once(None).chain(
                pack.description
                    .variants
                    .iter()
                    .map(|v| Some(v.name.as_str())),
            );
            for variant in variants {
                let mut editor = with_pack(info.key, variant, (1280, 720), None);
                let designs = ["cover-block", "text-panel", "two-cards", "quote"];
                all.extend(tiles(&mut editor, &designs, Words::Normal, 480, false));
            }
            save(format!("{name}-variants.png"), &sheet(&all, 4));
        }
        for (tag, size, text, language, columns, width) in [
            ("long", (1280, 720), Words::Long, None, 4, 480),
            ("portrait", (720, 1280), Words::Normal, None, 5, 270),
            ("rtl", (1280, 720), Words::Arabic, Some("ar"), 4, 480),
            ("4x3", (960, 720), Words::Normal, None, 4, 360),
        ] {
            if !kind(tag) {
                continue;
            }
            let mut editor = with_pack(info.key, None, size, language);
            let all = tiles(&mut editor, &DESIGNS, text, width, language.is_some());
            save(format!("{name}-{tag}.png"), &sheet(&all, columns));
        }
    }
}

// ---------------------------------------------------------------- checks

use coursecraft_course::{
    Course, ObjectKind, Rect, Slide, ThemeColorSlot, contrast_ratio, parse_color,
};
use coursecraft_render::{Visual, compose_authoring, layout_text_with_columns};
use serde_json::{Value, json};

const SIZES: [(u32, u32); 3] = [(1280, 720), (960, 720), (720, 1280)];

fn variants(key: &str) -> Vec<Option<String>> {
    let pack = builtin_theme_pack(key).unwrap_or_else(|| panic!("{key}"));
    std::iter::once(None)
        .chain(pack.description.variants.into_iter().map(|v| Some(v.name)))
        .collect()
}

fn layout_of<'a>(course: &'a Course, slide: &Slide) -> &'a Slide {
    slide
        .master
        .as_deref()
        .and_then(|m| course.master(m))
        .unwrap_or_else(|| panic!("layout of {}", slide.id))
}

fn inside(point: (f32, f32), outline: &[(f32, f32)]) -> bool {
    let mut odd = false;
    for (i, a) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()];
        if (a.1 > point.1) != (b.1 > point.1)
            && point.0 < a.0 + (point.1 - a.1) / (b.1 - a.1) * (b.0 - a.0)
        {
            odd = !odd;
        }
    }
    odd
}

/// The outline of a decoration, in slide units.
fn outline(object: &coursecraft_course::Object) -> (Vec<(f32, f32)>, &str) {
    let f = object.frame;
    match &object.kind {
        ObjectKind::Shape { fill, .. } => (
            vec![
                (f.x, f.y),
                (f.x + f.w, f.y),
                (f.x + f.w, f.y + f.h),
                (f.x, f.y + f.h),
            ],
            fill.0.as_str(),
        ),
        ObjectKind::Path { path } => {
            let points = serde_json::to_value(&path.points).map(|v| points_in(&v));
            (
                points
                    .unwrap_or_default()
                    .iter()
                    .map(|p| (f.x + p.0 * f.w, f.y + p.1 * f.h))
                    .collect(),
                path.fill.as_ref().map_or("", |c| c.0.as_str()),
            )
        }
        _ => (Vec::new(), ""),
    }
}

/// Every `x`/`y` pair in a path's JSON, in order.
fn points_in(value: &Value) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    match value {
        Value::Object(map) => {
            if let (Some(x), Some(y)) = (
                map.get("x").and_then(Value::as_f64),
                map.get("y").and_then(Value::as_f64),
            ) {
                out.push((x as f32, y as f32));
            }
            out.extend(map.values().flat_map(points_in));
        }
        Value::Array(items) => out.extend(items.iter().flat_map(points_in)),
        _ => {}
    }
    out
}

/// Points across `f`, just inside its edges.
fn samples(f: Rect) -> Vec<(f32, f32)> {
    let at = |a: f32, len: f32, i: u8| a + 1.0 + (len - 2.0) * f32::from(i) / 6.0;
    (0..=6)
        .flat_map(|i| (0..=6).map(move |j| (at(f.x, f.w, i), at(f.y, f.h, j))))
        .collect()
}

/// Every text of the layout against what is drawn behind each part of it.
fn assert_text_readable(course: &Course, layout: &Slide, what: &str) {
    for (index, object) in layout.objects.iter().enumerate() {
        let ObjectKind::Text { style, fill, .. } = &object.kind else {
            continue;
        };
        let ink = parse_color(&style.color).unwrap_or_else(|| panic!("{what}: text"));
        let under: Vec<_> = layout.objects[..index].iter().map(outline).collect();
        for point in samples(object.frame) {
            let behind = fill.as_ref().map(|c| c.0.as_str()).unwrap_or_else(|| {
                under
                    .iter()
                    .rev()
                    .find(|(shape, _)| !shape.is_empty() && inside(point, shape))
                    .map_or(course.slide_background(layout).0.as_str(), |(_, c)| c)
            });
            let ratio = contrast_ratio(
                ink,
                parse_color(&coursecraft_course::Color(behind.to_owned()))
                    .unwrap_or_else(|| panic!("{what}: fill {behind}")),
            );
            assert!(ratio >= 4.5, "{what} {}: {ratio} at {point:?}", object.id);
        }
    }
}

/// No decoration covers part of a place: what lies on top is the same all across it,
/// the bare background or the card the place sits on.
fn assert_clear_places(layout: &Slide, what: &str) {
    let shapes: Vec<_> = layout
        .objects
        .iter()
        .filter(|o| o.placeholder.is_none())
        .map(outline)
        .collect();
    for place in layout.objects.iter().filter(|o| o.placeholder.is_some()) {
        let tops: std::collections::BTreeSet<Option<usize>> = samples(place.frame)
            .into_iter()
            .map(|p| shapes.iter().rposition(|(shape, _)| inside(p, shape)))
            .collect();
        assert_eq!(tops.len(), 1, "{what}: {tops:?} cross {}", place.id);
    }
}

#[test]
fn m110_s9_every_text_is_readable_in_every_pack_variant_shape_and_direction() {
    for info in builtin_theme_pack_list() {
        for variant in variants(info.key) {
            for size in SIZES {
                for language in [None, Some("ar")] {
                    let editor = with_pack(info.key, variant.as_deref(), size, language);
                    let course = &editor.session.course;
                    assert_eq!(course.masters.len(), 21, "{}", info.key);
                    for layout in &course.masters {
                        let what = format!(
                            "{} {variant:?} {size:?} {language:?} {}",
                            info.key, layout.id
                        );
                        assert_text_readable(course, layout, &what);
                    }
                }
            }
        }
    }
}

#[test]
fn m110_s9_decoration_keeps_clear_of_places_and_is_skipped_by_screen_readers() {
    for info in builtin_theme_pack_list() {
        for size in SIZES {
            for language in [None, Some("ar")] {
                let editor = with_pack(info.key, None, size, language);
                for layout in &editor.session.course.masters {
                    let what = format!("{} {size:?} {language:?} {}", info.key, layout.id);
                    assert_clear_places(layout, &what);
                    for object in &layout.objects {
                        if object.placeholder.is_none() {
                            assert!(object.decorative, "{what} {}", object.id);
                            assert!(object.locked, "{what} {}", object.id);
                        }
                        let f = object.frame;
                        assert!(
                            f.w > 0.0
                                && f.h > 0.0
                                && f.x >= -0.5
                                && f.y >= -0.5
                                && f.x + f.w <= size.0 as f32 + 0.5
                                && f.y + f.h <= size.1 as f32 + 0.5,
                            "{what} {}: {f:?}",
                            object.id
                        );
                    }
                }
            }
        }
    }
}

/// The places of a design, in reading order.
fn places(layout: &Slide) -> Vec<(String, String, String)> {
    layout
        .objects
        .iter()
        .filter_map(|o| {
            Some((
                o.id.clone(),
                o.name.clone(),
                format!("{:?}", o.placeholder?),
            ))
        })
        .collect()
}

#[test]
fn m110_s9_packs_have_the_same_places_as_the_built_in_designs() {
    let mut plain = themed(0, (1280, 720), None);
    for design in DESIGNS {
        slide_of(&mut plain, design, false, Words::Short);
    }
    for info in builtin_theme_pack_list() {
        let pack = builtin_theme_pack(info.key).unwrap_or_else(|| panic!("pack"));
        for design in DESIGNS {
            let id = format!("design-{design}");
            let ours = pack.course.master(&id).unwrap_or_else(|| panic!("{id}"));
            let built_in = plain
                .session
                .course
                .master(&id)
                .unwrap_or_else(|| panic!("{id}"));
            assert_eq!(places(ours), places(built_in), "{} {design}", info.key);
            assert_eq!(ours.title, built_in.title);
        }
    }
}

#[test]
fn m110_s9_built_in_packs_pass_the_pack_checks_and_survive_a_file() {
    for info in builtin_theme_pack_list() {
        let pack = builtin_theme_pack(info.key).unwrap_or_else(|| panic!("pack"));
        assert_eq!(
            coursecraft_format::check_theme_pack(&pack),
            Vec::new(),
            "{}",
            info.key
        );
        let bytes = coursecraft_format::write_theme_pack(&pack).unwrap_or_else(|e| panic!("{e}"));
        let read = coursecraft_format::read_theme_pack(&bytes).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(read.description, pack.description);
        assert_eq!(
            coursecraft_format::check_theme_pack(&read),
            Vec::new(),
            "{}",
            info.key
        );
        assert_eq!(read.course.masters, pack.course.masters, "{}", info.key);
    }
}

#[test]
fn m110_s9_unknown_pack_keys_give_nothing() {
    for key in [
        "",
        "atlas",
        "builtin:",
        "builtin:Atlas",
        "builtin:atlas ",
        "builtin:atlas/../signal",
        "builtin:builtin:atlas",
        "builtin:\u{0}",
    ] {
        assert!(builtin_theme_pack(key).is_none(), "{key:?}");
    }
}

/// Apply the built-in pack `key` to the editor's course; whether it changed anything.
fn apply_pack(editor: &mut Editor, key: &str) -> Value {
    let pack = builtin_theme_pack(key).unwrap_or_else(|| panic!("{key}"));
    editor.open_theme_pack(
        Ok(LoadedPack {
            pack: Arc::new(pack),
            warnings: Vec::new(),
        }),
        false,
    );
    let before = serde_json::to_string(&editor.session.course).unwrap_or_default();
    editor.apply_open_theme_pack();
    let after = serde_json::to_string(&editor.session.course).unwrap_or_default();
    json!(before != after)
}

#[test]
fn m110_s9_applying_again_changes_nothing_and_switching_leaves_no_strays() {
    for info in builtin_theme_pack_list() {
        let mut editor = with_pack("builtin:atlas", None, (1280, 720), None);
        let slides: Vec<String> = DESIGNS
            .iter()
            .map(|d| slide_of(&mut editor, d, true, Words::Normal))
            .collect();
        apply_pack(&mut editor, info.key);
        assert_eq!(
            apply_pack(&mut editor, info.key),
            json!(false),
            "{}",
            info.key
        );
        apply_pack(&mut editor, "builtin:signal");
        apply_pack(&mut editor, "builtin:atlas");
        apply_pack(&mut editor, info.key);
        let course = &editor.session.course;
        assert_eq!(course.masters.len(), 21, "{}", info.key);
        for (design, id) in DESIGNS.iter().zip(&slides) {
            let slide = course.slide(id).unwrap_or_else(|| panic!("slide"));
            let layout = layout_of(course, slide);
            assert_eq!(
                coursecraft_course::builtin_design_key(&layout.id),
                Some(*design),
                "{}",
                info.key
            );
        }
    }
}

#[test]
fn m110_s9_a_theme_change_redraws_in_the_pack_style() {
    let mut editor = with_pack("builtin:signal", None, (1280, 720), None);
    let slide = slide_of(&mut editor, "two-cards", false, Words::Short);
    let count = |editor: &Editor| {
        let course = &editor.session.course;
        let slide = course.slide(&slide).unwrap_or_else(|| panic!("slide"));
        layout_of(course, slide).objects.len()
    };
    let before = count(&editor);
    crate::ribbon::gallery::apply(&mut editor, crate::ribbon::spec::Gallery::Themes, 1);
    assert_eq!(count(&editor), before);
    let course = &editor.session.course;
    let accent = course.theme.effective_slot(ThemeColorSlot::Accent);
    let layout = course
        .master("design-two-cards")
        .unwrap_or_else(|| panic!("layout"));
    assert!(
        layout
            .objects
            .iter()
            .any(|o| matches!(&o.kind, ObjectKind::Shape { fill, .. } if *fill == accent)),
        "the bars did not take the new accent"
    );
    // A design added afterwards is drawn in the pack's style too.
    slide_of(&mut editor, "big-number", false, Words::Short);
    let layout = editor
        .session
        .course
        .master("design-big-number")
        .unwrap_or_else(|| panic!("layout"));
    assert!(layout.objects.iter().any(|o| o.name == "Rule"));
}

/// The smallest size, in slide units, any text of `slide` is drawn at.
fn smallest_text(editor: &Editor, id: &str) -> Vec<(f32, String)> {
    let course = &editor.session.course;
    let slide = course.slide(id).unwrap_or_else(|| panic!("slide"));
    let ctx = egui::Context::default();
    coursecraft_render::install_course_fonts(&ctx, course, &files(editor));
    let mut out = Vec::new();
    for _ in 0..2 {
        ctx.begin_pass(egui::RawInput::default());
        out = compose_authoring(course, slide, None)
            .into_iter()
            .filter_map(|item| {
                let Visual::Text {
                    runs,
                    align,
                    valign,
                    paragraphs,
                    autofit,
                    wrap,
                    insets,
                    columns,
                    column_gap,
                    ..
                } = &item.visual
                else {
                    return None;
                };
                let mut rect = item.rect;
                if let Some(i) = insets {
                    rect.min += egui::vec2(i.left, i.top);
                    rect.max -= egui::vec2(i.right, i.bottom);
                }
                let laid = layout_text_with_columns(
                    &ctx,
                    rect,
                    1.0,
                    runs,
                    paragraphs,
                    *align,
                    *valign,
                    *autofit,
                    *wrap,
                    *columns,
                    *column_gap,
                );
                let size = runs.iter().map(|r| r.size).fold(f32::MAX, f32::min);
                let text: String = runs.iter().map(|r| r.text.as_str()).collect();
                (!text.is_empty()).then_some((size * laid.shrink, text))
            })
            .collect();
        ctx.end_pass().textures_delta.clear();
    }
    out
}

#[test]
fn m110_s9_long_text_shrinks_but_stays_at_least_12_px() {
    let mut small = Vec::new();
    for info in builtin_theme_pack_list() {
        let mut editor = with_pack(info.key, None, (1280, 720), None);
        for design in DESIGNS {
            let id = slide_of(&mut editor, design, true, Words::Long);
            let texts = smallest_text(&editor, &id);
            assert!(!texts.is_empty(), "{} {design}", info.key);
            for (size, text) in texts {
                if size < 12.0 {
                    let start: String = text.chars().take(20).collect();
                    small.push(format!("{} {design} {size:.1} {start}", info.key));
                }
            }
        }
    }
    assert!(small.is_empty(), "{}", small.join("\n"));
}

#[test]
fn m110_s9_the_pack_fonts_travel_with_the_course_into_the_package() {
    for info in builtin_theme_pack_list() {
        let editor = with_pack(info.key, None, (1280, 720), None);
        let course = &editor.session.course;
        let wanted: Vec<String> = [Some(&course.theme.font), course.theme.heading_font.as_ref()]
            .into_iter()
            .flatten()
            .filter(|f| *f != "Inter")
            .cloned()
            .collect();
        for family in &wanted {
            assert!(
                course.fonts.iter().any(|f| &f.family == family),
                "{} {family}",
                info.key
            );
        }
        let json = course.to_json().unwrap_or_else(|e| panic!("{e}"));
        let index = [coursecraft_publish::PackageFile {
            path: "index.html".to_owned(),
            bytes: Arc::from(&b"<!doctype html>"[..]),
        }];
        let source = files(&editor);
        let media = |src: &str| match source.get(src) {
            MediaFetch::Ready(bytes) => Some(bytes),
            _ => None,
        };
        let package = coursecraft_publish::build_package(&coursecraft_publish::PackageInput {
            course,
            course_json: &json,
            player_files: &index,
            media: &media,
            transcoder: None,
            progress: None,
            cancel: None,
        })
        .unwrap_or_else(|e| panic!("{e}"));
        for face in &course.fonts {
            assert!(
                package.iter().any(|f| f.path.ends_with(&face.src)),
                "{} {}",
                info.key,
                face.src
            );
        }
    }
}

// ---------------------------------------------------------------- the lists

use crate::test_harness::TestHarness;
use crate::{EditorRequest, PackTarget, load_pack};

fn harness() -> TestHarness {
    let course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .unwrap_or_else(|e| panic!("{e}"));
    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        ..crate::dock::LayoutPrefs::default()
    });
    h.editor.ui.ribbon.tab = "design";
    settle(&mut h);
    h
}

fn settle(h: &mut TestHarness) {
    for _ in 0..6 {
        h.idle_frame();
    }
}

fn click(h: &mut TestHarness, label: &str) -> Vec<EditorRequest> {
    let at = h
        .find_text(label)
        .unwrap_or_else(|| panic!("nothing says {label}"));
    let mut requests = h.click_at_requests(at);
    requests.extend(h.idle_frame());
    settle(h);
    requests
}

/// The browser build has neither pack files nor a library: the built-in packs are still
/// listed and apply without asking the app for anything.
#[test]
fn m110_s9_the_themes_list_offers_the_built_in_packs_without_a_library() {
    let mut h = harness();
    h.editor.ui.theme_packs.open_list = true;
    settle(&mut h);
    let places: Vec<_> = builtin_theme_pack_list()
        .iter()
        .map(|p| h.find_text(p.name).unwrap_or_else(|| panic!("{}", p.name)))
        .collect();
    assert_eq!(places.len(), 6);
    let requests = click(&mut h, "Kite");
    assert!(
        requests
            .iter()
            .all(|r| !matches!(r, EditorRequest::LoadThemePack { .. }))
    );
    let dialog = h.editor.ui.theme_packs.dialog.as_ref();
    let dialog = dialog.unwrap_or_else(|| panic!("no dialog"));
    assert_eq!(dialog.loaded.pack.description.id, "builtin-kite");
    assert!(dialog.loaded.warnings.is_empty());
}

#[test]
fn m110_s9_a_built_in_pack_can_be_exported_but_not_renamed_or_deleted() {
    let mut h = harness();
    h.editor.set_theme_pack_support(true);
    h.editor.ui.theme_packs.manager_open = true;
    settle(&mut h);
    assert!(h.find_text("Built in").is_some());
    for label in ["Rename", "Delete", "Show in folder"] {
        assert!(h.find_text(label).is_none(), "{label}");
    }
    let requests = click(&mut h, "Export…");
    let written = requests.iter().find_map(|r| match r {
        EditorRequest::SaveThemePack {
            file_name,
            bytes,
            target: PackTarget::File,
        } => Some((file_name, bytes)),
        _ => None,
    });
    let (file_name, bytes) = written.unwrap_or_else(|| panic!("nothing was written"));
    assert_eq!(file_name, "atlas.cctheme");
    let read = load_pack(bytes).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(read.pack.description.id, "builtin-atlas");
    assert!(read.warnings.is_empty(), "{:?}", read.warnings);
}

#[test]
fn m110_s9_command_search_applies_a_built_in_pack() {
    let h = harness();
    // As in the browser before it says it can open files.
    let mut found = Vec::new();
    crate::command_search::push_theme_pack_entries(&h.editor, &mut found);
    for info in builtin_theme_pack_list() {
        let id = format!("theme_pack:apply:{}", info.key);
        assert!(found.iter().any(|e| e.id == id), "{id}");
    }
}

/// A regular heading over regular body text in another font leaves body text blank in
/// scripts neither font has, so everything a pack sets in its heading font is bold.
#[test]
fn m110_s9_everything_in_the_heading_font_is_bold() {
    for info in builtin_theme_pack_list() {
        let pack = builtin_theme_pack(info.key).unwrap_or_else(|| panic!("pack"));
        for master in &pack.course.masters {
            for object in &master.objects {
                let id = object.id.as_str();
                if let ObjectKind::Text { style, .. } = &object.kind
                    && (id == "title"
                        || id.starts_with("heading")
                        || id == "number"
                        || id == "quote")
                {
                    assert!(style.bold, "{} {} {id}", info.key, master.id);
                }
            }
        }
    }
}

/// The tiles' fonts go in as one tracked change: one new font epoch, then none, so the
/// slide text already laid out is rebuilt with the new font atlas and left alone after.
#[test]
fn m110_s9_tile_fonts_are_added_once() {
    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let pass = |run: &mut dyn FnMut(&egui::Context)| {
        ctx.run_pass(egui::RawInput::default(), |ctx| run(ctx))
            .textures_delta
            .clear();
    };
    pass(&mut |_| {});
    let faces: Vec<(String, Arc<[u8]>)> = builtin_theme_pack_list()
        .iter()
        .filter_map(|info| builtin_theme_pack(info.key))
        .filter_map(|pack| pack.media.into_iter().next())
        .enumerate()
        .map(|(n, (_, bytes))| (format!("face-{n}"), Arc::from(bytes.as_slice())))
        .collect();
    assert_eq!(faces.len(), 6);
    let before = coursecraft_render::font_epoch(&ctx);
    for _ in 0..3 {
        pass(&mut |ctx| coursecraft_render::ensure_interface_faces(ctx, &faces));
    }
    assert_eq!(coursecraft_render::font_epoch(&ctx), before + 1);
}

// ---------------------------------------------------------------- r6 review audit

/// True geometric hit-test for shapes (rectangles, rounded rectangles, ellipses)
/// and polygon paths, rather than approximating ellipses/rounded rects as full boxes.
fn shape_contains(object: &coursecraft_course::Object, pt: (f32, f32)) -> Option<&str> {
    let f = object.frame;
    match &object.kind {
        ObjectKind::Shape {
            shape,
            fill,
            adjust,
            ..
        } => {
            if pt.0 < f.x || pt.0 > f.x + f.w || pt.1 < f.y || pt.1 > f.y + f.h {
                return None;
            }
            match shape {
                coursecraft_course::ShapeKind::Ellipse => {
                    let cx = f.x + f.w * 0.5;
                    let cy = f.y + f.h * 0.5;
                    let rx = (f.w * 0.5).max(1e-4);
                    let ry = (f.h * 0.5).max(1e-4);
                    let dx = (pt.0 - cx) / rx;
                    let dy = (pt.1 - cy) / ry;
                    (dx * dx + dy * dy <= 1.0 + 1e-4).then_some(fill.0.as_str())
                }
                coursecraft_course::ShapeKind::RoundedRectangle => {
                    let frac = adjust.first().copied().unwrap_or(0.0).clamp(0.0, 0.5);
                    let r = frac * f.w.min(f.h);
                    let x0 = f.x + r;
                    let x1 = f.x + f.w - r;
                    let y0 = f.y + r;
                    let y1 = f.y + f.h - r;
                    let dx = if pt.0 < x0 {
                        x0 - pt.0
                    } else if pt.0 > x1 {
                        pt.0 - x1
                    } else {
                        0.0
                    };
                    let dy = if pt.1 < y0 {
                        y0 - pt.1
                    } else if pt.1 > y1 {
                        pt.1 - y1
                    } else {
                        0.0
                    };
                    (dx * dx + dy * dy <= r * r + 1e-3).then_some(fill.0.as_str())
                }
                _ => Some(fill.0.as_str()),
            }
        }
        ObjectKind::Path { .. } => {
            let (poly, fill) = outline(object);
            (!poly.is_empty() && inside(pt, &poly)).then_some(fill)
        }
        _ => None,
    }
}

#[test]
fn m110_s9_extreme_sizes_keep_places_clear_and_readable() {
    let sizes = [
        (1280, 720),
        (960, 720),
        (720, 1280),
        (720, 720),
        (500, 500),
        (720, 800),
        (800, 720),
        (1920, 600),
        (480, 1280),
        (320, 240),
    ];
    let mut problems: Vec<String> = Vec::new();
    for info in builtin_theme_pack_list() {
        for variant in variants(info.key) {
            for size in sizes {
                let scale = (size.0.min(size.1) as f32) / 720.0;
                for language in [None, Some("ar")] {
                    let editor = with_pack(info.key, variant.as_deref(), size, language);
                    let course = &editor.session.course;
                    for layout in &course.masters {
                        let what = format!(
                            "{} {variant:?} {size:?} {language:?} {}",
                            info.key, layout.id
                        );
                        let place_objs: Vec<&coursecraft_course::Object> = layout
                            .objects
                            .iter()
                            .filter(|o| o.placeholder.is_some())
                            .collect();
                        for p in &place_objs {
                            let f = p.frame;
                            if f.w < 16.0 * scale || f.h < 14.0 * scale {
                                problems.push(format!(
                                    "COLLAPSED {what} {}: {:.1}x{:.1} (scale={scale:.2})",
                                    p.id, f.w, f.h
                                ));
                            }
                            if f.x < -0.5
                                || f.y < -0.5
                                || f.x + f.w > size.0 as f32 + 0.5
                                || f.y + f.h > size.1 as f32 + 0.5
                            {
                                problems.push(format!("OUTSIDE {what} {}: {f:?}", p.id));
                            }
                        }
                        if layout.id != "design-picture-full" {
                            for (i, a) in place_objs.iter().enumerate() {
                                for b in &place_objs[i + 1..] {
                                    let ox = (a.frame.x + a.frame.w).min(b.frame.x + b.frame.w)
                                        - a.frame.x.max(b.frame.x);
                                    let oy = (a.frame.y + a.frame.h).min(b.frame.y + b.frame.h)
                                        - a.frame.y.max(b.frame.y);
                                    if ox > 1.0 * scale && oy > 1.0 * scale {
                                        problems.push(format!(
                                            "OVERLAP {what}: {} & {} ({ox:.1}x{oy:.1})",
                                            a.id, b.id
                                        ));
                                    }
                                }
                            }
                        }
                        if variant.is_none() || size == (1280, 720) || size == (720, 720) {
                            let decos: Vec<&coursecraft_course::Object> = layout
                                .objects
                                .iter()
                                .filter(|o| o.placeholder.is_none())
                                .collect();
                            for (index, object) in layout.objects.iter().enumerate() {
                                if object.placeholder.is_some() {
                                    let tops: std::collections::BTreeSet<Option<usize>> =
                                        samples(object.frame)
                                            .into_iter()
                                            .map(|pt| {
                                                decos
                                                    .iter()
                                                    .rposition(|d| shape_contains(d, pt).is_some())
                                            })
                                            .collect();
                                    if tops.len() != 1 {
                                        problems.push(format!(
                                            "DECO_CROSS {what} {}: {tops:?}",
                                            object.id
                                        ));
                                    }
                                }
                                let ObjectKind::Text { style, fill, .. } = &object.kind else {
                                    continue;
                                };
                                let ink = parse_color(&style.color)
                                    .unwrap_or_else(|| panic!("{what}: ink"));
                                for pt in samples(object.frame) {
                                    let behind =
                                        fill.as_ref().map(|c| c.0.as_str()).unwrap_or_else(|| {
                                            layout.objects[..index]
                                                .iter()
                                                .rev()
                                                .find_map(|d| shape_contains(d, pt))
                                                .unwrap_or(
                                                    course.slide_background(layout).0.as_str(),
                                                )
                                        });
                                    let bg =
                                        parse_color(&coursecraft_course::Color(behind.to_owned()))
                                            .unwrap_or_else(|| panic!("{what}: bg {behind}"));
                                    let ratio = contrast_ratio(ink, bg);
                                    if ratio < 4.5 {
                                        problems.push(format!(
                                            "CONTRAST {what} {}: {ratio:.2} on {behind} at {pt:?}",
                                            object.id
                                        ));
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "found {} geometry/contrast problems:\n{}",
        problems.len(),
        problems
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn m110_s9_rtl_mirrors_every_decoration_and_path() {
    for info in builtin_theme_pack_list() {
        let ltr = with_pack(info.key, None, (1280, 720), None);
        let rtl = with_pack(info.key, None, (1280, 720), Some("ar"));
        for (ml, mr) in ltr
            .session
            .course
            .masters
            .iter()
            .zip(&rtl.session.course.masters)
        {
            assert_eq!(ml.id, mr.id);
            assert_eq!(ml.objects.len(), mr.objects.len(), "{} {}", info.key, ml.id);
            for (ol, or) in ml.objects.iter().zip(&mr.objects) {
                let expected_x = 1280.0 - ol.frame.x - ol.frame.w;
                assert!(
                    (or.frame.x - expected_x).abs() <= 1.0,
                    "{} {} {}: rtl x={} expected {expected_x}",
                    info.key,
                    ml.id,
                    ol.id,
                    or.frame.x
                );
                if let (ObjectKind::Path { path: pl }, ObjectKind::Path { path: pr }) =
                    (&ol.kind, &or.kind)
                {
                    assert_eq!(pl.points.len(), pr.points.len());
                    for (a, b) in pl.points.iter().zip(&pr.points) {
                        assert!(
                            ((1.0 - a.x) - b.x).abs() < 1e-4 && (a.y - b.y).abs() < 1e-4,
                            "{} {} {}: path point not mirrored",
                            info.key,
                            ml.id,
                            ol.id
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn m110_s9_switching_packs_builtin_designs_repeat_variant_and_edited_design() {
    let mut ed = themed(0, (1280, 720), None);
    let s_cards = slide_of(&mut ed, "two-cards", true, Words::Normal);
    let s_comp = slide_of(&mut ed, "compare", true, Words::Normal);

    // Built-in designs -> Atlas -> Signal -> back to Atlas.
    apply_pack(&mut ed, "builtin:atlas");
    apply_pack(&mut ed, "builtin:signal");
    apply_pack(&mut ed, "builtin:atlas");

    // Apply Atlas Night variant, then re-open and apply Night again (must be a no-op).
    let pack = builtin_theme_pack("builtin:atlas").unwrap();
    ed.open_theme_pack(
        Ok(LoadedPack {
            pack: Arc::new(pack.clone()),
            warnings: Vec::new(),
        }),
        false,
    );
    ed.ui.theme_packs.dialog.as_mut().unwrap().variant = Some("Night".to_owned());
    ed.apply_open_theme_pack();
    ed.open_theme_pack(
        Ok(LoadedPack {
            pack: Arc::new(pack),
            warnings: Vec::new(),
        }),
        false,
    );
    assert_eq!(
        ed.ui
            .theme_packs
            .dialog
            .as_ref()
            .unwrap()
            .variant
            .as_deref(),
        Some("Night"),
        "re-opening same pack in Night variant must pre-select Night"
    );
    let before_repeat = serde_json::to_string(&ed.session.course).unwrap();
    ed.apply_open_theme_pack();
    assert_eq!(
        serde_json::to_string(&ed.session.course).unwrap(),
        before_repeat,
        "applying same pack + variant twice must be a no-op"
    );

    // Edit the design currently used by `s_cards`, then apply Signal:
    // the edited design must be preserved in `course.masters` while unedited designs update.
    let cards_layout_id = ed
        .session
        .course
        .slide(&s_cards)
        .unwrap()
        .master
        .clone()
        .unwrap();
    {
        let mut custom_obj = ed.session.course.master(&cards_layout_id).unwrap().objects[0].clone();
        custom_obj.id = "author-custom-mark".to_owned();
        ed.session
            .course
            .masters
            .iter_mut()
            .find(|m| m.id == cards_layout_id)
            .unwrap()
            .objects
            .push(custom_obj);
    }
    apply_pack(&mut ed, "builtin:signal");
    let kept_cards = ed
        .session
        .course
        .master(&cards_layout_id)
        .expect("edited design must be kept when applying another pack");
    assert!(
        kept_cards
            .objects
            .iter()
            .any(|o| o.id == "author-custom-mark"),
        "author's custom edit on the kept design must remain intact"
    );
    assert_eq!(
        coursecraft_course::builtin_design_key(
            ed.session
                .course
                .slide(&s_comp)
                .unwrap()
                .master
                .as_deref()
                .unwrap()
        ),
        Some("compare")
    );
    assert!(ed.session.course.first_error().is_none());

    // Switch back to a built-in theme and then back to a built-in pack.
    crate::ribbon::gallery::apply(&mut ed, crate::ribbon::spec::Gallery::Themes, 0);
    apply_pack(&mut ed, "builtin:kite");
    assert!(ed.session.course.first_error().is_none());
}

#[test]
fn m110_s9_player_access_tree_and_tab_focus_skip_all_pack_decoration() {
    for info in builtin_theme_pack_list() {
        let mut editor = with_pack(info.key, None, (1280, 720), None);
        for design in DESIGNS {
            let sid = slide_of(&mut editor, design, true, Words::Normal);
            let play = editor.session.course.for_play();
            let mut player = coursecraft_logic::Player::new(&play).unwrap();
            player.handle(&coursecraft_logic::Input::Start);
            player.handle(&coursecraft_logic::Input::Jump { slide: sid.clone() });
            let layout = layout_of(
                &editor.session.course,
                editor.session.course.slide(&sid).unwrap(),
            );
            let deco_ids: std::collections::HashSet<&str> = layout
                .objects
                .iter()
                .filter(|o| o.decorative)
                .map(|o| o.id.as_str())
                .collect();
            assert!(!deco_ids.is_empty() || design == "picture-full");

            let items = coursecraft_render::compose(&player);
            let frame = coursecraft_render::PlayerFrame::new();
            let tree = coursecraft_render::build_access_tree(&player, &frame, &items, true, true);
            for node in &tree.nodes {
                assert!(
                    !deco_ids.contains(node.key.as_str())
                        && !deco_ids
                            .iter()
                            .any(|d| node.key.ends_with(&format!(":{d}"))),
                    "{} {design}: decorative object leaked into access tree: {:?}",
                    info.key,
                    node
                );
            }
            let focus = coursecraft_render::build_list(&player, true, true, false);
            for target in &focus {
                let id = match target {
                    coursecraft_render::FocusTarget::Object(id) => id.as_str(),
                    _ => "",
                };
                assert!(
                    !deco_ids.contains(id),
                    "{} {design}: decorative object {id} is Tab-focusable!",
                    info.key
                );
            }
        }
    }
}

#[test]
fn m110_s9_builtin_packs_are_lazy_at_startup_and_wasm_warns_without_fonts() {
    let fresh = harness();
    assert!(
        !fresh.editor.ui.theme_packs.has_builtin_cache(),
        "built-in packs must be lazy and not built at startup"
    );

    // Simulate wasm build where `coursecraft-open-fonts` is built without `bundled`:
    // `pack.media` is empty and the author gets a plain warning that text shows in Inter.
    let mut wasm_pack = builtin_theme_pack("builtin:atlas").unwrap();
    wasm_pack.media.clear();
    wasm_pack.course.fonts.clear();
    let warnings = crate::theme_packs::builtin_pack_warnings(&wasm_pack);
    assert_eq!(warnings.len(), 1);
    assert!(
        warnings[0].contains("Inter") && warnings[0].contains("fonts"),
        "unexpected wasm missing-font warning: {:?}",
        warnings[0]
    );
}

#[test]
fn m110_s9_builtin_pack_names_go_through_tl_in_pseudo_locale() {
    let mut h = harness();
    h.editor.set_language("pseudo");
    h.editor.ui.theme_packs.open_list = true;
    settle(&mut h);
    // Themes list shows translated built-in pack names.
    assert!(
        h.find_text("⟦Atlas⟧").is_some(),
        "built-in pack name in Themes list must go through tl!"
    );
    // Applying a built-in pack sets a status message with the translated pack name.
    let pack = builtin_theme_pack("builtin:atlas").unwrap();
    h.editor.open_theme_pack(
        Ok(LoadedPack {
            pack: Arc::new(pack),
            warnings: Vec::new(),
        }),
        false,
    );
    h.editor.apply_open_theme_pack();
    let status = h
        .editor
        .ui
        .status_message
        .as_ref()
        .map_or("", |(m, _)| m.as_str());
    assert!(
        status.contains("⟦Atlas⟧"),
        "applied status message must translate built-in pack name: {status:?}"
    );
    // Reset thread-local language back to English so other tests are unaffected.
    h.editor.set_language("en");
    settle(&mut h);
}

#[test]
fn m110_s9_command_search_opens_built_in_pack_dialog() {
    let mut h = harness();
    let mut found = Vec::new();
    crate::command_search::push_theme_pack_entries(&h.editor, &mut found);
    for info in builtin_theme_pack_list() {
        let id = format!("theme_pack:apply:{}", info.key);
        assert!(found.iter().any(|e| e.id == id), "missing {id}");
    }
    let mut reqs = Vec::new();
    crate::theme_packs::run_action(
        &mut h.editor,
        &crate::theme_packs::Action::Apply("builtin:ledger".to_owned()),
        &mut reqs,
    );
    assert!(reqs.is_empty(), "built-in pack opens without file request");
    let dialog = h
        .editor
        .ui
        .theme_packs
        .dialog
        .as_ref()
        .expect("pack dialog opened");
    assert_eq!(dialog.loaded.pack.description.id, "builtin-ledger");
}

#[test]
fn m110_r6_timeline_arabic_labels_ensure_coverage() {
    let mut course = Course::from_json(
        r#"{"schema_version":1,"id":"ar-tl","title":"T","language":"ar","slide_size":{"w":1280,"h":720},
          "scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"الشريحة","objects":[
            {"id":"obj1","name":"العمل الآمن","kind":{"type":"text","text":"افحص السلم قبل استخدامه"},"frame":{"x":60,"y":60,"w":400,"h":100}}
          ]}]}]}"#,
    )
    .expect("arabic course parses");
    course.theme.font = "Inter".to_owned();
    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    h.editor
        .set_system_font_provider(Some(Arc::new(IndexFontProvider::desktop().clone())));
    settle(&mut h);
    assert!(
        h.find_text("العمل الآمن").is_some(),
        "timeline must paint the Arabic object label"
    );
    // Timeline labels draw with `FontFamily::Proportional`; after rendering the
    // Arabic timeline, `Proportional` must cover Arabic (via the bundled
    // interface fallback font in M111, or an installed coverage face otherwise).
    let prop_chain = h.ctx.fonts(|f| {
        f.definitions()
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default()
    });
    assert!(
        prop_chain
            .iter()
            .any(|k| k == "ui_fallback_regular" || k.starts_with("coursecraft-coverage:")),
        "Proportional family must cover Arabic timeline labels, chain={prop_chain:?}"
    );
}
