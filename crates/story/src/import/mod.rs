//! The import pipeline: package → project part → media library → scenes and slides →
//! course JSON → validated [`Course`](coursecraft_course::Course).
//!
//! Every part is read into the typed [`model`](crate::model), and one transformer per
//! structure turns it into course JSON. The modules follow the field catalog's pages
//! (`docs/formats/story/catalog/`), so a catalog row's import status points at the
//! module that reads it:
//!
//! | Module | Catalog page | Reads |
//! |---|---|---|
//! | [`package`] | `package.md` | The container, the main part, the authoring version, the title |
//! | [`project`] | `project.md` | Slide size, variables, media library, scenes, question banks |
//! | [`masters`] | `masters.md` | Master palettes, fonts, backgrounds and objects |
//! | [`slides`] | `slides.md` | Slides, layers, transitions, notes |
//! | [`objects`] | `objects.md` | Slide objects of every kind, frames, fills, outlines, media, inputs, vectors |
//! | [`states`] | `states.md` | Object states |
//! | [`timeline`] | `timeline.md` | Object timing, entrance and exit effects, motion paths |
//! | [`text`] | `text.md` | Rich text documents and notes |
//! | [`triggers`] | `triggers.md` | Triggers, events, actions, conditions |
//! | [`questions`] | `questions.md` | Multiple choice and multiple response questions |
//!
//! [`colors`] resolves the colour model all of them use, [`context`] holds the
//! import-wide state (variables, slide ids, media), and [`values`] reads attributes by
//! name for code that handles a family of elements alike.

pub(crate) mod checkbox;
pub(crate) mod colors;
pub(crate) mod context;
pub(crate) mod forms;
pub(crate) mod masters;
pub(crate) mod objects;
pub(crate) mod package;
mod player;
pub(crate) mod project;
pub(crate) mod questions;
pub(crate) mod slides;
pub(crate) mod states;
pub(crate) mod tables;
pub(crate) mod text;
pub(crate) mod timeline;
pub(crate) mod triggers;
pub(crate) mod values;

use std::collections::{HashMap, HashSet};

use coursecraft_course::SCHEMA_VERSION;
use serde_json::{Value, json};

use self::context::{Ctx, xml_part};
use self::masters::{Masters, with_background};
use self::text::Fonts;
use self::values::guid;
use crate::model::{Item, Story};
use crate::{Imported, Limits, NoteKind, StoryError, repair};

pub(crate) fn run(
    bytes: &[u8],
    fallback_title: &str,
    limits: Limits,
) -> Result<Imported, StoryError> {
    let pkg = package::open(bytes, limits)?;
    let main = package::main_part(&pkg);
    let root = xml_part(&pkg, &main)?.ok_or(StoryError::MissingProject)?;
    // A main part with another root holds no scenes, and fails as "no slides" below.
    let empty = Story::default();
    let story = root.get::<Story>().unwrap_or(&empty);

    let mut cx = Ctx::new(&pkg, limits);
    cx.report.app_version = package::app_version(&pkg);

    let title = package::title(&pkg).unwrap_or_else(|| fallback_title.to_string());
    let size = project::slide_size(story);
    cx.slide_size = size;
    let variables = project::variables(&mut cx, story);
    project::media_library(&mut cx, story);
    let masters = Masters::read(&pkg, &main, &mut cx.report);

    let story_rels = pkg.rels(&main);
    let scene_defs = project::scenes(story);
    // Slides taken out of the menu sit in `toc › deleted`, not in the scene tree.
    let hidden: HashSet<&str> = root
        .child("toc")
        .and_then(|t| t.child("deleted"))
        .into_iter()
        .flat_map(|d| d.elements().take(10_000))
        .filter_map(|e| guid(e, "refG"))
        .collect();
    let bank_defs = project::banks(story);
    // Scene slides first, so their ids and numbers stay the same with or without
    // banks; bank slides follow.
    let places = scene_defs
        .iter()
        .enumerate()
        .flat_map(|(si, scene)| scene.slides.iter().map(move |r| (Place::Scene(si), r)))
        .chain(
            bank_defs
                .iter()
                .enumerate()
                .flat_map(|(bi, bank)| bank.slides.iter().map(move |r| (Place::Bank(bi), r))),
        );
    let mut planned: Vec<(Place, Item)> = Vec::new();
    for (place, rid) in places {
        let Some(part) = story_rels.target(rid) else {
            cx.report.note(
                None,
                NoteKind::Object,
                "a slide listed in the project is missing its part reference and was left out",
            );
            continue;
        };
        let Some(root) = xml_part(&pkg, part)? else {
            cx.report.note(
                None,
                NoteKind::Object,
                "a slide listed in the project has a missing part in the package and was left out",
            );
            continue;
        };
        if planned.len() >= limits.max_slides {
            return Err(StoryError::TooManySlides(planned.len().saturating_add(1)));
        }
        let id = format!("slide{}", planned.len().saturating_add(1));
        if let Some(g) = guid(&root, "g") {
            cx.slides.insert(g.to_string(), id);
        }
        planned.push((place, root));
    }
    if !planned.iter().any(|(p, _)| matches!(p, Place::Scene(_))) {
        return Err(StoryError::NoSlides);
    }
    scene_jumps(&mut cx, &scene_defs, &planned);
    let results_scene = practice_rule(&root, &planned);

    let scale = text::size_scale(planned.iter().map(|(_, root)| root))
        .or_else(|| project::new_font_scale(&root, size))
        .unwrap_or(1.0);
    let mut scene_slides: Vec<Vec<Value>> = vec![Vec::new(); scene_defs.len()];
    let mut bank_slides: Vec<Vec<Value>> = vec![Vec::new(); bank_defs.len()];
    // Draw slides: (scene, position in it, bank GUID, how many it draws).
    let mut draws: Vec<(usize, usize, String, Option<u32>)> = Vec::new();
    let mut master_list: Vec<Value> = Vec::new();
    // Layout index → the CourseCraft master made from it (`None` when nothing of the
    // layout and its master is the same on every slide) and what each slide gets.
    let mut master_for: HashMap<usize, (Option<String>, masters::MasterParts)> = HashMap::new();
    // Layout index → the numbers of the slides made from it.
    let mut slides_of: HashMap<usize, Vec<usize>> = HashMap::new();
    for (n, (_, root)) in planned.iter().enumerate() {
        if let Some((li, _, _)) = masters.parts(guid(root, "layoutG")) {
            slides_of.entry(li).or_default().push(n.saturating_add(1));
        }
    }
    // The master text styles each slide uses, for the course's built-in styles.
    let mut style_sets: Vec<(Vec<text::MasterTextStyle>, usize)> = Vec::new();
    // Master index → how many slides use it; the most used one gives the theme.
    let mut master_use: HashMap<usize, usize> = HashMap::new();
    for (n, (place, root)) in planned.iter().enumerate() {
        let id = format!("slide{}", n.saturating_add(1));
        let layout = guid(root, "layoutG");
        if let Some(m) = masters.master_of(layout) {
            *master_use.entry(m).or_insert(0usize) += 1;
        }
        let (palette, fonts, background) = masters.for_layout(layout);
        let fonts = Fonts {
            scale,
            ..fonts.clone()
        };
        text::tally_styles(&mut style_sets, &fonts.styles);
        let slide = slides::convert(
            &mut cx,
            root,
            masters.parts(layout).map(|(_, m, l)| (m, l)),
            &|g| masters.parts(Some(g)).map(|(_, m, l)| (m, l)),
            n.saturating_add(1),
            &id,
            palette,
            &fonts,
        );
        let mut slide = with_background(slide, background);
        if guid(root, "g").is_some_and(|g| hidden.contains(g))
            && let Value::Object(s) = &mut slide
        {
            s.insert("hide_from_menu".into(), json!(true));
        }
        if let Some(player) = slide_player(root, &slide)
            && let Value::Object(s) = &mut slide
        {
            s.insert("player".into(), player);
        }
        if let Place::Scene(si) = place
            && results_scene.is_some_and(|rs| rs != *si)
            && let Some(Value::Object(q)) = slide.get_mut("question")
        {
            q.insert("practice".into(), json!(true));
        }
        if let Some((li, master, layout_el)) = masters.parts(layout) {
            let (mid, parts) = master_for.entry(li).or_insert_with(|| {
                let mid = format!("master{}", master_list.len().saturating_add(1));
                let mut parts = masters::convert(
                    &mut cx,
                    (master, layout_el),
                    slides_of.get(&li).map_or(&[][..], Vec::as_slice),
                    &mid,
                    (palette, &fonts),
                    background,
                );
                let mid = parts.master.take().map(|m| {
                    master_list.push(m);
                    mid
                });
                (mid, parts)
            });
            masters::place_on_slide(
                &mut cx,
                &mut slide,
                mid.as_deref(),
                parts,
                n.saturating_add(1),
            );
        }
        match place {
            Place::Scene(si) => {
                if let Some(list) = scene_slides.get_mut(*si) {
                    if root.local() == "bankSld"
                        && let Some(bank) = guid(root, "bankG")
                    {
                        let count = root
                            .attr("incCnt")
                            .and_then(|c| c.trim().parse::<i64>().ok())
                            .filter(|c| *c > 0)
                            .and_then(|c| u32::try_from(c).ok());
                        draws.push((*si, list.len(), bank.to_string(), count));
                    }
                    list.push(slide);
                }
            }
            // A bank holds questions only.
            Place::Bank(bi) => {
                if slide.get("question").is_some() {
                    if let Some(list) = bank_slides.get_mut(*bi) {
                        list.push(slide);
                    }
                } else {
                    cx.report.note(
                        Some(n.saturating_add(1)),
                        NoteKind::Bank,
                        "bank slide without a question",
                    );
                }
            }
        }
    }
    let bank_ids: HashMap<&str, (String, usize)> = bank_defs
        .iter()
        .zip(&bank_slides)
        .enumerate()
        .filter(|(_, (_, slides))| !slides.is_empty())
        .filter_map(|(i, (b, slides))| {
            let id = format!("bank{}", i.saturating_add(1));
            b.g.as_deref().map(|g| (g, (id, slides.len())))
        })
        .collect();
    // Each draw takes its count (all of the bank when unset) from what is left.
    let mut left: HashMap<&str, usize> = bank_ids.iter().map(|(g, (_, n))| (*g, *n)).collect();
    for (si, pos, bank, count) in &draws {
        let slide_no = scene_slides
            .iter()
            .take(*si)
            .map(Vec::len)
            .sum::<usize>()
            .saturating_add(pos.saturating_add(1));
        let room = left.get_mut(bank.as_str());
        let target = bank_ids.get(bank.as_str());
        let (Some(room), Some((id, _))) = (room, target) else {
            cx.report.note(
                Some(slide_no),
                NoteKind::Bank,
                "slide that draws from an empty or missing question bank",
            );
            continue;
        };
        let want = count.map_or(*room, |c| (c as usize).min(*room));
        if want == 0 {
            cx.report.note(
                Some(slide_no),
                NoteKind::Bank,
                "slide that draws from a question bank already drawn in full",
            );
            continue;
        }
        *room = room.saturating_sub(want);
        if let Some(Value::Object(s)) = scene_slides.get_mut(*si).and_then(|l| l.get_mut(*pos)) {
            s.insert("draw".into(), json!({ "bank": id, "count": want }));
        }
    }

    let scenes_json: Vec<Value> = scene_defs
        .into_iter()
        .enumerate()
        .zip(scene_slides)
        .filter(|(_, slides)| !slides.is_empty())
        .map(|((i, scene), slides)| {
            json!({
                "id": format!("scene{}", i.saturating_add(1)),
                "title": scene.title,
                "slides": slides,
            })
        })
        .collect();
    let banks_json: Vec<Value> = bank_defs
        .iter()
        .zip(bank_slides)
        .enumerate()
        .filter(|(_, (_, slides))| !slides.is_empty())
        .map(|(i, (bank, slides))| {
            json!({
                "id": format!("bank{}", i.saturating_add(1)),
                "title": bank.title,
                "slides": slides,
            })
        })
        .collect();
    cx.report.scenes = scenes_json.len();
    cx.report.slides = planned.len();
    cx.report.media = cx.media.len();

    let mut course = json!({
        "schema_version": SCHEMA_VERSION,
        "id": "imported-story",
        "title": title,
        "slide_size": { "w": size.0, "h": size.1 },
        "variables": variables,
        "scenes": scenes_json,
    });
    if let Value::Object(c) = &mut course {
        if !master_list.is_empty() {
            c.insert("masters".into(), Value::Array(master_list));
        }
        let list = text::most_used_styles(&style_sets);
        if !list.is_empty() {
            c.insert("text_styles".into(), Value::Array(list));
        }
        if !banks_json.is_empty() {
            c.insert("banks".into(), Value::Array(banks_json));
        }
        insert_theme_and_player(c, cx.pkg, &masters, &master_use);
        insert_submit_label(c, &cx);
        if let Some((quiz, tracking)) = quiz_settings(&cx, &root) {
            c.insert("quiz".into(), quiz);
            if let Some(t) = tracking {
                c.insert("tracking".into(), t);
            }
        }
    }
    rename_variable_refs(&cx, &mut course);
    let mut report = std::mem::take(&mut cx.report);
    let media = std::mem::take(&mut cx.media);
    let course = repair::validated(course, &mut report).map_err(StoryError::Build)?;
    Ok(Imported {
        course,
        media,
        report,
    })
}

/// The scene of the results slide whose quiz lists no questions of its own, when the
/// project has one. Such a quiz is published scoring only the questions in that scene
/// (the questions drawn there from banks); questions in other scenes are self-checks
/// that add nothing to the score.
fn practice_rule(root: &Item, planned: &[(Place, Item)]) -> Option<usize> {
    let quizzes: Vec<&Item> = root
        .child("quizMgr")?
        .child("quizLst")?
        .elements()
        .take(100)
        .collect();
    if quizzes.is_empty()
        || quizzes.iter().any(|q| {
            q.child("questionIdLst")
                .is_some_and(|l| l.elements().next().is_some())
        })
    {
        return None;
    }
    let results: Vec<usize> = planned
        .iter()
        .filter(|(_, slide)| {
            slide
                .child("shapeLst")
                .is_some_and(|l| l.elements().any(|e| e.local() == "rsltsIntr"))
        })
        .filter_map(|(place, _)| match place {
            Place::Scene(si) => Some(*si),
            Place::Bank(_) => None,
        })
        .collect();
    match results.as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

/// Where a planned slide goes: a scene or a question bank, by index.
#[derive(Clone, Copy)]
enum Place {
    Scene(usize),
    Bank(usize),
}

/// Fill the scene maps a scene jump uses: each scene's first slide, and for every scene
/// slide the first slide of the next scene that has slides.
fn scene_jumps(cx: &mut Ctx<'_>, scenes: &[project::SceneDef], planned: &[(Place, Item)]) {
    let mut first: Vec<Option<String>> = vec![None; scenes.len()];
    for (n, (place, _)) in planned.iter().enumerate() {
        if let Place::Scene(si) = place
            && let Some(slot) = first.get_mut(*si)
            && slot.is_none()
        {
            *slot = Some(format!("slide{}", n.saturating_add(1)));
        }
    }
    for (scene, id) in scenes.iter().zip(&first) {
        if let (Some(g), Some(id)) = (&scene.g, id) {
            cx.scene_first.insert(g.clone(), id.clone());
        }
    }
    for (n, (place, _)) in planned.iter().enumerate() {
        let Place::Scene(si) = *place else { continue };
        let next = first
            .iter()
            .skip(si.saturating_add(1))
            .flatten()
            .next()
            .cloned();
        let Some(next) = next else { continue };
        let last_in_scene = !matches!(
            planned.get(n.saturating_add(1)),
            Some((Place::Scene(s), _)) if *s == si
        );
        cx.next_scene
            .insert(n.saturating_add(1), (next, last_in_scene));
    }
}

/// The course's quiz settings from the project's quiz (`quizMgr › quizLst › quiz`)
/// whose results slide was imported: `quiz.passing_percent` from `@passScore`, and
/// tracking from `quizMgr@trackMode`: `Results` reports the quiz from that slide,
/// `Slides` completes on slides viewed (`@slidesViewedNumber` in `@slidesViewedUnit`).
fn quiz_settings(cx: &Ctx<'_>, root: &Item) -> Option<(Value, Option<Value>)> {
    let mgr = root.child("quizMgr")?;
    let (quiz, results) = mgr.child("quizLst")?.elements().take(100).find_map(|q| {
        let slide = q.attr("resultSldG").and_then(|g| cx.slide_id(g.trim()))?;
        Some((q, slide))
    })?;
    let pass = quiz
        .attr("passScore")
        .and_then(|p| p.trim().parse::<f64>().ok())
        .filter(|p| p.is_finite())
        .map_or(80, |p| p.round().clamp(0.0, 100.0) as u8);
    let mode = mgr.attr("trackMode").unwrap_or_default();
    let has = |what: &str| mode.split(',').any(|m| m.trim() == what);
    let mut tracking = serde_json::Map::new();
    if has("Results") {
        tracking.insert("quiz".into(), json!({ "slide": results }));
    }
    if has("Slides") {
        let number = mgr
            .attr("slidesViewedNumber")
            .and_then(|v| v.trim().parse::<i64>().ok())
            .unwrap_or(100);
        let viewed = match mgr.attr("slidesViewedUnit") {
            Some("Percentage") if number >= 100 => Some(json!({ "mode": "all" })),
            Some("Percentage") => None,
            _ if number > 0 => Some(json!({ "mode": "at_least", "count": number.min(100_000) })),
            _ => None,
        };
        if let Some(v) = viewed {
            tracking.insert("slides_viewed".into(), v);
        }
    }
    let tracking = (!tracking.is_empty()).then_some(Value::Object(tracking));
    Some((json!({ "passing_percent": pass }), tracking))
}

/// Text names variables by their source names (`%Quiz1.ScorePercent%`): point each at
/// its CourseCraft name (`%Course.ScorePercent%`), for built-ins and renamed variables.
fn rename_variable_refs(cx: &Ctx<'_>, course: &mut Value) {
    let names: HashMap<&str, &str> = cx
        .vars
        .values()
        .filter_map(|v| {
            let name = v.name.as_deref()?;
            (name != v.source_name).then_some((v.source_name.as_str(), name))
        })
        .collect();
    if !names.is_empty() {
        rename_in(course, &names, 0);
    }
}

fn rename_in(v: &mut Value, names: &HashMap<&str, &str>, depth: usize) {
    if depth > 64 {
        return;
    }
    match v {
        Value::String(s) if s.contains('%') => {
            if let Some(out) = renamed(s, names) {
                *s = out;
            }
        }
        Value::Array(items) => {
            for item in items {
                rename_in(item, names, depth.saturating_add(1));
            }
        }
        Value::Object(map) => {
            for item in map.values_mut() {
                rename_in(item, names, depth.saturating_add(1));
            }
        }
        _ => {}
    }
}

/// `text` with every `%Source%` whose name `names` maps replaced, or `None` when
/// nothing changes.
fn renamed(text: &str, names: &HashMap<&str, &str>) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut changed = false;
    while let Some(open) = rest.find('%') {
        let (before, from_open) = rest.split_at(open);
        out.push_str(before);
        let inner = from_open.get(1..).unwrap_or_default();
        match inner.find('%') {
            Some(close) => {
                let name = inner.get(..close).unwrap_or_default();
                if let Some(new) = names.get(name) {
                    out.push('%');
                    out.push_str(new);
                    out.push('%');
                    rest = inner.get(close.saturating_add(1)..).unwrap_or_default();
                    changed = true;
                } else {
                    // Not a renamed variable: keep this `%`, the next may open one.
                    out.push('%');
                    rest = inner;
                }
            }
            None => {
                out.push_str(from_open);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    changed.then_some(out)
}

/// The slide's player overrides from its `navData`: a control the slide turns
/// off. Previous and Next share one switch, hidden only when both are off (a
/// question slide hides both and shows Submit in their place). A control the
/// slide keeps on needs no override: it shows only when the player shows it.
/// Submit is the exception: it is off for the course, so a slide with a
/// question that shows it turns it on.
/// `@seek` is not read: a published package keeps the seekbar on slides that
/// set it to `false`.
fn slide_player(root: &Item, slide: &Value) -> Option<Value> {
    let nav = root.child("navData")?;
    let off = |name: &str| nav.attr(name).is_some_and(|v| v.trim() == "false");
    let mut player = serde_json::Map::new();
    if off("prev") && off("next") {
        player.insert("show_nav".into(), json!(false));
    }
    let has_question = slide.get("question").is_some_and(|q| !q.is_null());
    if has_question && nav.attr("submit").is_some_and(|v| v.trim() == "true") {
        player.insert("show_submit".into(), json!(true));
    }
    if off("menu") {
        player.insert("show_menu".into(), json!(false));
    }
    (!player.is_empty()).then_some(Value::Object(player))
}

/// The course theme from the master most slides use: its fonts (body and
/// headings), its text, background and first accent colours, and its ten
/// named colours as the palette the editor offers first.
fn theme_from_master(palette: &colors::Palette, fonts: &Fonts) -> serde_json::Map<String, Value> {
    let mut theme = serde_json::Map::new();
    let hex = |name: &str| palette.slot(name).map(colors::to_hex);
    if let Some(accent) = hex("accent1") {
        theme.insert("accent".into(), json!(accent));
    }
    if let Some(text) = hex("dk1") {
        theme.insert("text".into(), json!(text));
    }
    if let Some(background) = hex("lt1") {
        theme.insert("background".into(), json!(background));
    }
    for (key, slot) in [
        ("text_2", "dk2"),
        ("background_2", "lt2"),
        ("accent_2", "accent2"),
        ("accent_3", "accent3"),
        ("accent_4", "accent4"),
        ("accent_5", "accent5"),
        ("accent_6", "accent6"),
        ("link", "hlink"),
        ("visited_link", "folHlink"),
    ] {
        if let Some(color) = hex(slot) {
            theme.insert(key.into(), json!(color));
        }
    }
    let minor = fonts.minor.trim();
    let major = fonts.major.trim();
    if !minor.is_empty() {
        theme.insert("font".into(), json!(minor));
        if !major.is_empty() && major != minor {
            theme.insert("heading_font".into(), json!(major));
        }
    }
    let named: Vec<Value> = [
        ("dk1", "Dark 1"),
        ("lt1", "Light 1"),
        ("dk2", "Dark 2"),
        ("lt2", "Light 2"),
        ("accent1", "Accent 1"),
        ("accent2", "Accent 2"),
        ("accent3", "Accent 3"),
        ("accent4", "Accent 4"),
        ("accent5", "Accent 5"),
        ("accent6", "Accent 6"),
    ]
    .iter()
    .filter_map(|(slot, name)| {
        hex(slot).map(|color| json!({ "id": slot, "name": name, "color": color }))
    })
    .collect();
    if !named.is_empty() {
        theme.insert("palette".into(), Value::Array(named));
    }
    theme
}

/// The project's own Submit label, the one label the player draws as text on its bar.
fn insert_submit_label(course: &mut serde_json::Map<String, Value>, cx: &Ctx<'_>) {
    let Some(label) = cx.player_strings.get("submit") else {
        return;
    };
    let label: String = label.trim().chars().take(80).collect();
    if !label.is_empty() && label != "Submit" {
        course.insert("strings".into(), json!({ "submit": label }));
    }
}

/// The course `theme` (from the master most slides use, plus the light or dark
/// player preset) and `player` settings (from `playerProps.xml`).
fn insert_theme_and_player(
    course: &mut serde_json::Map<String, Value>,
    pkg: &craft_opc::Package,
    masters: &Masters,
    master_use: &HashMap<usize, usize>,
) {
    let most_used = master_use
        .iter()
        .max_by_key(|(i, n)| (**n, std::cmp::Reverse(**i)))
        .and_then(|(i, _)| masters.master(*i));
    let mut theme = most_used.map_or_else(serde_json::Map::new, |(palette, fonts)| {
        theme_from_master(palette, fonts)
    });
    if let Some(props) = context::soft_part(pkg, "story/playerProps.xml") {
        let imported = player::convert(&props);
        if let Some(settings) = imported.player {
            course.insert("player".into(), settings);
        }
        if let Some(chrome) = imported.chrome {
            theme.insert("player".into(), chrome);
        }
    }
    if !theme.is_empty() {
        course.insert("theme".into(), Value::Object(theme));
    }
}
