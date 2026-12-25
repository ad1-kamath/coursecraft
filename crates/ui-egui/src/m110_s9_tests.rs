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
