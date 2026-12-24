//! M110 s5: Slide designs in the editor.
//!
//! `COURSECRAFT_DESIGN_SHEETS=<folder> cargo test -p coursecraft-ui-egui m110_s5_write -- --ignored`
//! writes pictures of the gallery.

use std::sync::Arc;

use coursecraft_course::Course;
use coursecraft_engine::Session;
use coursecraft_render::compose_authoring;
use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use serde_json::{Value, json};

use crate::design_gallery::{self, DesignEntry};
use crate::test_harness::TestHarness;

const HERO: &[u8] = include_bytes!("../../../examples/safety-basics/media/hero.jpg");

fn run(session: &mut Session, id: &str, params: Value) -> Value {
    session
        .execute(id, &params)
        .unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn text(session: &mut Session, slide: &str, id: &str, words: &str, y: f32) {
    run(
        session,
        "object.add",
        json!({ "slide": slide, "id": id, "kind": { "type": "text", "text": words },
                "frame": { "x": 40, "y": y, "w": 600, "h": 80 } }),
    );
}

fn picture(session: &mut Session, slide: &str, id: &str, x: f32) {
    run(
        session,
        "object.add",
        json!({ "slide": slide, "id": id,
                "kind": { "type": "image", "src": "media/p.jpg", "alt": "A photo" },
                "frame": { "x": x, "y": 320, "w": 320, "h": 240 } }),
    );
}

/// A course whose first slide holds a title, a line of text and `pictures` pictures, and
/// whose second slide holds a title alone.
fn course(pictures: usize) -> Course {
    let mut s = Session::new_course("Course");
    let second = run(&mut s, "slide.add", json!({ "title": "Second" }));
    let second = second["id"].as_str().unwrap_or("slide2").to_owned();
    text(&mut s, "slide1", "head", "Working safely", 40.0);
    text(
        &mut s,
        "slide1",
        "body",
        "Check the area before you start.",
        160.0,
    );
    for i in 0..pictures {
        picture(
            &mut s,
            "slide1",
            &format!("photo{i}"),
            40.0 + 340.0 * i as f32,
        );
    }
    text(&mut s, &second, "head2", "Next", 40.0);
    s.course.clone()
}

fn harness(pictures: usize, size: (f32, f32)) -> TestHarness {
    let mut h = TestHarness::new_with_size(course(pictures), size);
    h.editor
        .media
        .set_all(vec![("media/p.jpg".to_owned(), Arc::from(HERO))]);
    h.editor.selection.slide = "slide1".into();
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        ..crate::dock::LayoutPrefs::default()
    });
    h.editor.ui.ribbon.tab = "design";
    for _ in 0..3 {
        h.idle_frame();
    }
    h
}

fn open(h: &mut TestHarness) {
    design_gallery::open(&mut h.editor, None);
    for _ in 0..6 {
        h.idle_frame();
    }
}

fn choice(h: &mut TestHarness, id: &str) -> (DesignEntry, Option<String>) {
    design_gallery::choices(&mut h.editor)
        .into_iter()
        .find(|(e, _)| e.id == id)
        .unwrap_or_else(|| panic!("no design {id}"))
}

/// The middle of the tile whose name is `name`: the panel is on top, and its name is under
/// the thumbnail. Scrolls the panel when the tile sits below the initial fold (3-column
/// layout at 1280x800 scrolls for groups below Columns).
fn tile_at(h: &mut TestHarness, name: &str) -> Pos2 {
    if let Some(at) = h.find_text_last(name) {
        return at - egui::vec2(0.0, 56.0);
    }
    if let Some(rect) = h
        .ctx
        .memory(|m| m.area_rect(egui::Id::unique("slide_designs_panel")))
    {
        let center = rect.center();
        for _ in 0..16 {
            h.frame(vec![
                Event::PointerMoved(center),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -140.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Modifiers::NONE,
                },
            ]);
            h.idle_frame();
            if let Some(at) = h.find_text_last(name)
                && at.y <= rect.bottom() - 20.0
            {
                // End scroll gesture and settle kinetic scroll before reading the final position.
                h.frame(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, 0.0),
                    phase: egui::TouchPhase::End,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Modifiers::NONE,
                }]);
                h.advance_time(0.5);
                h.idle_frame();
                h.idle_frame();
                if let Some(settled) = h.find_text_last(name) {
                    return settled - egui::vec2(0.0, 56.0);
                }
            }
        }
    }
    panic!("no tile named {name}")
}

fn key(h: &mut TestHarness, key: Key) {
    h.frame(vec![Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    h.idle_frame();
}

fn json_of(h: &TestHarness) -> String {
    serde_json::to_string(&h.editor.session.course).unwrap_or_else(|e| panic!("{e}"))
}

fn master_of(h: &TestHarness, slide: &str) -> String {
    h.editor
        .session
        .course
        .play_slide(slide)
        .and_then(|s| s.master.clone())
        .unwrap_or_default()
}

fn drawn(course: &Course, slide: &str) -> String {
    let slide = course
        .play_slide(slide)
        .unwrap_or_else(|| panic!("no slide {slide}"));
    format!("{:?}", compose_authoring(course, slide, None))
}

#[test]
fn m110_s5_the_ribbon_button_opens_every_design_and_escape_closes_it() {
    let mut h = harness(0, (1280.0, 800.0));
    let button = h
        .find_text("Slide\ndesigns")
        .unwrap_or_else(|| panic!("no Slide designs button"));
    h.click_at(button);
    for _ in 0..6 {
        h.idle_frame();
    }
    assert!(h.editor.ui.design_gallery.open);
    let choices = design_gallery::choices(&mut h.editor);
    let built_in: Vec<_> = choices.iter().filter(|(e, _)| e.builtin).collect();
    assert_eq!(built_in.len(), 20);
    // The course's own standard layouts follow them.
    assert!(choices.iter().any(|(e, _)| !e.builtin));
    key(&mut h, Key::Escape);
    assert!(!h.editor.ui.design_gallery.open);
    let focused = h.ctx.memory(|m| m.focused());
    let button_id = h.editor.ui.design_gallery.button.map(|(id, _)| id);
    assert_eq!(focused, button_id, "focus returns to the button");
}

#[test]
fn m110_s5_the_panel_stays_inside_the_window() {
    for size in [(1280.0_f32, 800.0_f32), (1100.0, 700.0), (1024.0, 600.0)] {
        let mut h = harness(0, size);
        open(&mut h);
        let rect = h
            .ctx
            .memory(|m| m.area_rect(egui::Id::unique("slide_designs_panel")))
            .unwrap_or_else(|| panic!("no panel at {size:?}"));
        assert!(
            rect.left() >= 0.0 && rect.right() <= size.0 && rect.bottom() <= size.1,
            "{rect:?} is outside {size:?}"
        );
    }
}

#[test]
fn m110_s5_hovering_shows_what_picking_gives_and_changes_nothing() {
    let mut h = harness(1, (1280.0, 800.0));
    open(&mut h);
    let before = json_of(&h);
    let undo = h.editor.session.undo_names().len();
    let revision = h.editor.session.revision;
    let at = tile_at(&mut h, "Picture edge");
    h.hover_at(at);
    h.advance_time(0.5);
    h.idle_frame();
    h.idle_frame();
    let shown = h
        .editor
        .ui
        .hover_preview
        .previewed_course()
        .unwrap_or_else(|| panic!("no preview"));
    let preview = drawn(&shown, "slide1");
    assert_ne!(preview, drawn(&h.editor.session.course, "slide1"));
    assert_eq!(json_of(&h), before);
    assert_eq!(h.editor.session.undo_names().len(), undo);
    assert_eq!(h.editor.session.revision, revision);
    h.click_at(at);
    assert_eq!(h.editor.session.undo_names().len(), undo + 1);
    assert_eq!(drawn(&h.editor.session.course, "slide1"), preview);
    assert!(!h.editor.ui.design_gallery.open);
}

#[test]
fn m110_s5_moving_away_restores_the_slide() {
    let mut h = harness(1, (1280.0, 800.0));
    open(&mut h);
    let at = tile_at(&mut h, "Picture edge");
    h.hover_at(at);
    h.advance_time(0.5);
    h.idle_frame();
    assert!(
        h.editor
            .ui
            .hover_preview
            .active(
                h.ctx.input(|i| i.time),
                h.ctx.cumulative_pass_nr(),
                h.editor.session.revision,
                "slide1"
            )
            .is_some()
    );
    h.hover_at(Pos2::new(5.0, 790.0));
    h.idle_frame();
    assert!(h.editor.ui.hover_preview.previewed_course().is_none());
}

#[test]
fn m110_s5_a_design_without_room_is_shown_disabled_with_the_reason() {
    let mut h = harness(2, (1280.0, 800.0));
    open(&mut h);
    let (entry, reason) = choice(&mut h, "builtin:picture-edge");
    assert_eq!(
        reason.as_deref(),
        Some("2 pictures, this design has room for 1")
    );
    let label = design_gallery::tile_label(
        &entry,
        design_gallery::TileLook {
            blocked: reason.as_deref(),
            ..Default::default()
        },
    );
    assert_eq!(
        label,
        "Picture edge, Pictures, 2 pictures, this design has room for 1"
    );
    // Still listed, and clicking it does nothing.
    let revision = h.editor.session.revision;
    let at = tile_at(&mut h, "Picture edge");
    h.click_at(at);
    assert_eq!(h.editor.session.revision, revision);
    assert!(h.editor.ui.design_gallery.open);
    assert!(choice(&mut h, "builtin:picture-pair").1.is_none());
}

#[test]
fn m110_s5_several_slides_change_in_one_undo_step_only_when_all_fit() {
    let mut h = harness(2, (1280.0, 800.0));
    let second = h
        .editor
        .session
        .course
        .slides()
        .nth(1)
        .map(|s| s.id.clone())
        .unwrap_or_default();
    h.editor.selection.also_slides = vec![second.clone()];
    open(&mut h);
    assert_eq!(
        choice(&mut h, "builtin:picture-edge").1.as_deref(),
        Some("1 of 2 selected slides does not fit: 2 pictures, this design has room for 1")
    );
    let undo = h.editor.session.undo_names().len();
    let at = tile_at(&mut h, "Picture pair");
    h.click_at(at);
    assert_eq!(h.editor.session.undo_names().len(), undo + 1);
    assert_eq!(master_of(&h, "slide1"), "design-picture-pair");
    assert_eq!(master_of(&h, &second), "design-picture-pair");
}

#[test]
fn m110_s5_a_bank_slide_takes_a_design() {
    let mut h = harness(0, (1280.0, 800.0));
    let bank = h
        .editor
        .run("bank.create", json!({ "title": "Pool" }))
        .and_then(|v| v["id"].as_str().map(str::to_owned))
        .unwrap_or_else(|| panic!("no bank"));
    let id = h
        .editor
        .run(
            "bank.add_question",
            json!({ "bank": bank, "kind": "true_false" }),
        )
        .and_then(|v| v["id"].as_str().map(str::to_owned))
        .unwrap_or_else(|| panic!("no bank slide"));
    h.editor.selection.slide = id.clone();
    open(&mut h);
    assert!(choice(&mut h, "builtin:text-panel").1.is_none());
    let at = tile_at(&mut h, "Text panel");
    h.hover_at(at);
    h.advance_time(0.5);
    h.idle_frame();
    h.idle_frame();
    let shown = h
        .editor
        .ui
        .hover_preview
        .previewed_course()
        .unwrap_or_else(|| panic!("no preview"));
    let preview = drawn(&shown, &id);
    h.click_at(at);
    assert_eq!(master_of(&h, &id), "design-text-panel");
    assert_eq!(drawn(&h.editor.session.course, &id), preview);
}

#[test]
fn m110_s5_the_keyboard_moves_picks_and_marks_the_design_in_use() {
    let mut h = harness(0, (1280.0, 800.0));
    open(&mut h);
    // The slide's own layout is one of the course's, listed last: it is marked, and the
    // keyboard starts at the first design.
    assert_eq!(h.editor.ui.design_gallery.cursor, 0);
    key(&mut h, Key::ArrowRight);
    assert_eq!(h.editor.ui.design_gallery.cursor, 1);
    key(&mut h, Key::ArrowDown);
    let below = h.editor.ui.design_gallery.cursor;
    assert!(below > 1, "down goes to a later row");
    key(&mut h, Key::ArrowUp);
    assert_eq!(h.editor.ui.design_gallery.cursor, 1);
    key(&mut h, Key::ArrowLeft);
    key(&mut h, Key::ArrowLeft);
    assert_eq!(
        h.editor.ui.design_gallery.cursor, 0,
        "stops at the first tile"
    );
    key(&mut h, Key::End);
    key(&mut h, Key::Home);
    key(&mut h, Key::ArrowRight);
    let undo = h.editor.session.undo_names().len();
    key(&mut h, Key::Enter);
    assert_eq!(h.editor.session.undo_names().len(), undo + 1);
    assert_eq!(master_of(&h, "slide1"), "design-cover-band");
    assert!(!h.editor.ui.design_gallery.open);
    // Opened again, the keyboard starts on the design in use.
    open(&mut h);
    assert_eq!(h.editor.ui.design_gallery.cursor, 1);
}

#[test]
fn m110_s5_arrows_do_not_nudge_the_selected_object_while_it_is_open() {
    let mut h = harness(0, (1280.0, 800.0));
    h.editor.selection.object = Some("head".into());
    open(&mut h);
    let before = json_of(&h);
    key(&mut h, Key::ArrowRight);
    key(&mut h, Key::ArrowDown);
    key(&mut h, Key::Delete);
    assert_eq!(json_of(&h), before);
}

#[test]
fn m110_s5_master_view_refuses_with_a_reason() {
    let mut h = harness(0, (1280.0, 800.0));
    h.editor.toggle_master_view();
    h.idle_frame();
    assert_eq!(
        design_gallery::available(&h.editor),
        Err("Not available in Master View")
    );
    design_gallery::open(&mut h.editor, None);
    assert!(!h.editor.ui.design_gallery.open);
    h.editor.toggle_master_view();
    h.editor.enter_feedback_layouts_view();
    h.idle_frame();
    assert_eq!(
        design_gallery::available(&h.editor),
        Err("Not available in Feedback Layouts")
    );
}

#[test]
fn m110_s5_no_slide_and_unknown_designs_do_nothing() {
    let mut h = harness(0, (1280.0, 800.0));
    let revision = h.editor.session.revision;
    crate::slides::apply_layout(&mut h.editor, "builtin:no-such-design");
    crate::slides::apply_layout(&mut h.editor, "builtin:");
    assert_eq!(h.editor.session.revision, revision);
    h.editor.selection.slide = "no-such-slide".into();
    design_gallery::open(&mut h.editor, None);
    assert!(!h.editor.ui.design_gallery.open);
}

#[test]
fn m110_s5_a_new_theme_redraws_the_thumbnails() {
    let mut h = harness(0, (1280.0, 800.0));
    open(&mut h);
    let stamp = h.editor.ui.design_gallery.thumbnail_stamp();
    let light = h.editor.ui.design_gallery.thumbnail_backgrounds();
    assert!(h.editor.ui.design_gallery.thumbnail_count() > 0);
    design_gallery::close(&mut h.editor, None);
    crate::ribbon::gallery::apply(&mut h.editor, crate::ribbon::spec::Gallery::Themes, 6);
    open(&mut h);
    assert_ne!(h.editor.ui.design_gallery.thumbnail_stamp(), stamp);
    assert_ne!(h.editor.ui.design_gallery.thumbnail_backgrounds(), light);
}

#[test]
fn m110_s5_the_first_frame_composes_only_a_few_thumbnails() {
    let mut h = harness(0, (1280.0, 800.0));
    design_gallery::open(&mut h.editor, None);
    let mut first = 0;
    for _ in 0..3 {
        h.idle_frame();
        first = h.editor.ui.design_gallery.thumbnail_count();
        if first > 0 {
            break;
        }
    }
    assert!(first > 0 && first <= 6, "{first} composed at once");
    for _ in 0..8 {
        h.idle_frame();
    }
    let all = h.editor.ui.design_gallery.thumbnail_count();
    assert!(all > first);
    // Nothing is composed again while nothing changes.
    h.idle_frame();
    assert_eq!(h.editor.ui.design_gallery.thumbnail_count(), all);
}

#[test]
fn m110_s5_apply_layout_and_the_panel_give_the_same_course() {
    let mut by_panel = harness(1, (1280.0, 1600.0));
    open(&mut by_panel);
    let (entry, _) = design_gallery::choices(&mut by_panel.editor)
        .into_iter()
        .find(|(e, b)| !e.builtin && b.is_none() && e.layout != master_of(&by_panel, "slide1"))
        .unwrap_or_else(|| panic!("no course layout that fits"));
    let at = tile_at(&mut by_panel, &entry.name);
    by_panel.click_at(at);
    assert_eq!(master_of(&by_panel, "slide1"), entry.id);
    let mut by_menu = harness(1, (1280.0, 1600.0));
    crate::slides::apply_layout(&mut by_menu.editor, &entry.id);
    assert_eq!(json_of(&by_menu), json_of(&by_panel));
}

/// Properties › Slide › Master, the dropdown.
#[test]
fn m110_s5_the_properties_dropdown_moves_content_like_the_panel() {
    let mut by_menu = harness(1, (1280.0, 800.0));
    let layout = by_menu
        .editor
        .session
        .course
        .masters
        .iter()
        .find(|m| m.title == "Title and Content")
        .map(|m| m.id.clone())
        .unwrap_or_default();
    crate::slides::apply_layout(&mut by_menu.editor, &layout);

    let mut h = harness(1, (1600.0, 1000.0));
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: false,
        docked: false,
        ..crate::dock::LayoutPrefs::default()
    });
    h.editor.selection.object = None;
    h.editor.ui.properties_tab = crate::PropertiesTab::Slide;
    h.inspectors_take_the_right_column();
    for _ in 0..3 {
        h.idle_frame();
    }
    let current =
        crate::slides::master_display_name(&h.editor.session.course, &master_of(&h, "slide1"));
    let combo = h
        .find_text_last(&current)
        .unwrap_or_else(|| panic!("no Master dropdown showing {current}"));
    h.click_at(combo);
    h.idle_frame();
    for _ in 0..3 {
        h.idle_frame();
    }
    let item = h
        .find_text_containing_last("Title and Content")
        .unwrap_or_else(|| panic!("no Title and Content in the list"));
    h.click_at(item);
    assert_eq!(json_of(&h), json_of(&by_menu));
}

#[test]
fn m110_s5_new_slide_from_the_insert_dialog_and_search_finds_the_design() {
    let mut h = harness(0, (1280.0, 800.0));
    crate::insert_slide_dialog::open(
        &mut h.editor,
        crate::insert_slide_dialog::InsertSlideFilter::Designs,
    );
    h.editor.ui.insert_slide_dialog.search = "Quote".into();
    for _ in 0..4 {
        h.idle_frame();
    }
    let catalog = crate::insert_slide_dialog::build_catalog(&h.editor);
    let found =
        crate::insert_slide_dialog::visible_tiles(&catalog, &h.editor.ui.insert_slide_dialog);
    let found: Vec<_> = found
        .into_iter()
        .filter(|t| t.id == "design:quote")
        .collect();
    assert_eq!(found.len(), 1);
    let count = h.editor.session.course.slides().count();
    crate::insert_slide_dialog::insert_selected(&mut h.editor, &found);
    assert_eq!(h.editor.session.course.slides().count(), count + 1);
    let new = h.editor.selection.slide.clone();
    assert_eq!(master_of(&h, &new), "design-quote");
    // The design's layout is not listed a second time.
    let catalog = crate::insert_slide_dialog::build_catalog(&h.editor);
    let named = catalog
        .iter()
        .filter(|t| t.title.ends_with("Quote"))
        .count();
    assert_eq!(named, 1);
    assert!(
        catalog
            .iter()
            .any(|t| t.id == "design:quote" && t.use_count == 1)
    );
}

#[test]
fn m110_s5_new_slide_menu_adds_a_slide_with_the_design() {
    let mut h = harness(0, (1100.0, 700.0));
    h.editor.ui.ribbon.tab = "home";
    h.idle_frame();
    let count = h.editor.session.course.slides().count();
    let arrow = h
        .find_text("New\nSlide")
        .unwrap_or_else(|| panic!("no New Slide"));
    h.click_at(arrow);
    for _ in 0..5 {
        h.idle_frame();
    }
    let submenu = h
        .find_text_containing_last("Slide designs")
        .unwrap_or_else(|| panic!("no Slide designs in the New Slide menu"));
    h.click_at(submenu);
    for _ in 0..5 {
        h.idle_frame();
    }
    let at = tile_at(&mut h, "Cover block");
    h.click_at(at);
    assert_eq!(h.editor.session.course.slides().count(), count + 1);
    let new = h.editor.selection.slide.clone();
    assert_eq!(master_of(&h, &new), "design-cover-block");
}

#[test]
fn m110_s5_command_search_finds_the_panel_and_each_design() {
    let mut h = harness(0, (1280.0, 800.0));
    h.editor.ui.command_search.open_fresh();
    h.editor.ui.command_search.query = "Three steps".into();
    for _ in 0..3 {
        h.idle_frame();
    }
    key(&mut h, Key::Enter);
    assert_eq!(master_of(&h, "slide1"), "design-steps-three");
    h.editor.ui.command_search.open_fresh();
    h.editor.ui.command_search.query = "Slide designs".into();
    for _ in 0..3 {
        h.idle_frame();
    }
    key(&mut h, Key::Enter);
    assert!(h.editor.ui.design_gallery.open);
}

#[test]
fn m110_s5_every_string_goes_through_the_lookup() {
    let mut h = harness(2, (1280.0, 800.0));
    h.editor.set_language("pseudo");
    open(&mut h);
    for name in [
        "Cover block",
        "Titles",
        "Designs in this course",
        "Body text",
    ] {
        assert!(h.find_text(name).is_none(), "{name:?} is drawn without tl!");
    }
    assert!(h.find_text("⟦Cover block⟧").is_some());
    let reason = choice(&mut h, "builtin:picture-edge").1.unwrap_or_default();
    assert!(reason.starts_with('⟦'), "{reason}");
}

/// A click outside closes the panel.
#[test]
fn m110_s5_a_click_outside_closes_it() {
    let mut h = harness(0, (1280.0, 800.0));
    open(&mut h);
    let outside = Pos2::new(5.0, 700.0);
    h.frame(vec![Event::PointerMoved(outside)]);
    h.frame(vec![Event::PointerButton {
        pos: outside,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    assert!(!h.editor.ui.design_gallery.open);
}

#[test]
fn m110_s5_set_design_keeps_readable_contrast_on_own_background_and_respects_hand_colors() {
    use coursecraft_course::{
        BUILTIN_DESIGN_KEYS, ObjectKind, ThemeColorSlot, contrast_ratio, parse_color,
    };

    // 1. All 8 built-in themes x all 20 built-in designs x dark, light, and mid-tone own slide
    //    backgrounds: placed text always takes the best readable colour from {theme.text,
    //    theme.background} against a solid backdrop, and a theme change afterwards keeps it
    //    readable without undoing or doubling.
    for theme_idx in 0..8usize {
        let mut themed_h = harness(0, (1280.0, 800.0));
        crate::ribbon::gallery::apply(
            &mut themed_h.editor,
            crate::ribbon::spec::Gallery::Themes,
            theme_idx,
        );
        let themed_course = themed_h.editor.session.course.clone();
        for own_bg in ["#0B162C", "#FAFAFA", "#767676"] {
            let bg_rgba = parse_color(&coursecraft_course::Color(own_bg.to_owned())).unwrap();
            for key in BUILTIN_DESIGN_KEYS {
                let mut s = Session::new(themed_course.clone());
                run(
                    &mut s,
                    "slide.set_background",
                    json!({ "slide": "slide1", "background": own_bg }),
                );
                let undo_before = s.undo_names().len();
                let before_json = serde_json::to_string(&s.course).unwrap();
                run(
                    &mut s,
                    "slide.set_design",
                    json!({
                        "slides": ["slide1"],
                        "design": format!("builtin:{key}"),
                        "leftovers": "keep"
                    }),
                );
                assert_eq!(
                    s.undo_names().len(),
                    undo_before + 1,
                    "one undo step for theme {theme_idx} {own_bg} {key}"
                );
                // Any placed text box sitting directly on the slide's own background must have
                // contrast at least as good as the best of {theme.text, theme.background} (and
                // >= 4.5 whenever either theme colour reaches 4.5).
                let t_text = parse_color(&s.course.theme.text).unwrap();
                let t_bg = parse_color(&s.course.theme.background).unwrap();
                let best_on_own = contrast_ratio(t_text.over(bg_rgba), bg_rgba)
                    .max(contrast_ratio(t_bg.over(bg_rgba), bg_rgba));
                let audit = s.course.audit();
                for f in &audit.findings {
                    if f.slide.as_deref() == Some("slide1")
                        && f.check == "contrast"
                        && matches!(f.object.as_deref(), Some("head" | "body"))
                        && best_on_own >= 4.5
                    {
                        panic!(
                            "unreadable placed text for theme {theme_idx} own_bg={own_bg} design={key}: {}",
                            f.message
                        );
                    }
                }
                // Undo restores exact pre-design state in one step.
                assert!(s.undo().is_ok());
                assert_eq!(serde_json::to_string(&s.course).unwrap(), before_json);
            }
        }
    }

    // 2. Theme change afterwards (light -> another light, light -> dark, dark -> light) keeps
    //    contrast readable and does not undo or double the adjustment.
    for (from_theme, to_theme, own_bg, design) in [
        (0usize, 1usize, "#0B162C", "builtin:two-cards"),
        (0, 6, "#0B162C", "builtin:two-cards"),
        (6, 0, "#FAFAFA", "builtin:text-panel"),
        (6, 7, "#FAFAFA", "builtin:text-panel"),
    ] {
        let mut h = harness(0, (1280.0, 800.0));
        crate::ribbon::gallery::apply(
            &mut h.editor,
            crate::ribbon::spec::Gallery::Themes,
            from_theme,
        );
        h.editor.run(
            "slide.set_background",
            json!({ "slide": "slide1", "background": own_bg }),
        );
        h.editor.run(
            "slide.set_design",
            json!({ "slides": ["slide1"], "design": design, "leftovers": "keep" }),
        );
        crate::ribbon::gallery::apply(
            &mut h.editor,
            crate::ribbon::spec::Gallery::Themes,
            to_theme,
        );
        let audit = h.editor.session.course.audit();
        let bad: Vec<_> = audit
            .findings
            .iter()
            .filter(|f| f.slide.as_deref() == Some("slide1") && f.check == "contrast")
            .map(|f| f.message.clone())
            .collect();
        assert!(
            bad.is_empty(),
            "theme {from_theme}->{to_theme} own_bg={own_bg} {design} contrast findings: {bad:?}"
        );
    }

    // 3. Question slide on dark own background + theme change afterwards keeps prompt & answers readable.
    {
        let mut qs = Session::new_course("Q Contrast");
        run(
            &mut qs,
            "question.insert",
            json!({ "slide": "slide1", "kind": "multiple_choice" }),
        );
        run(
            &mut qs,
            "slide.set_background",
            json!({ "slide": "slide1", "background": "#0B162C" }),
        );
        run(
            &mut qs,
            "slide.set_design",
            json!({ "slides": ["slide1"], "design": "builtin:two-cards", "leftovers": "keep" }),
        );
        let qslide = qs.course.play_slide("slide1").unwrap();
        let q = qslide.question.as_ref().unwrap();
        let ps = q.prompt_style.as_ref().unwrap();
        let p_fg = parse_color(&ps.color).unwrap();
        let bg = parse_color(qs.course.slide_background(qslide)).unwrap();
        assert!(
            contrast_ratio(p_fg.over(bg), bg) >= 4.5,
            "question prompt should be readable on dark own background, got {}",
            ps.color.0
        );
        // Switching theme afterwards to another light theme must keep both prompt (on dark bg)
        // and answers (on light card) readable.
        let before_prompt = ps.color.0.clone();
        let mut hq = TestHarness::new_with_size(qs.course, (1280.0, 800.0));
        crate::ribbon::gallery::apply(&mut hq.editor, crate::ribbon::spec::Gallery::Themes, 1);
        let after_q = hq
            .editor
            .session
            .course
            .play_slide("slide1")
            .unwrap()
            .question
            .as_ref()
            .unwrap();
        let q_errors: Vec<_> = hq
            .editor
            .session
            .course
            .audit()
            .findings
            .iter()
            .filter(|f| {
                f.slide.as_deref() == Some("slide1")
                    && f.check == "contrast"
                    && (f.message.contains("Question prompt") || f.message.contains("Choice"))
            })
            .map(|f| f.message.clone())
            .collect();
        assert!(
            q_errors.is_empty(),
            "question contrast after theme change (before={before_prompt}, after_prompt={:?}, after_ans={:?}): {q_errors:?}",
            after_q.prompt_style.as_ref().map(|s| &s.color.0),
            after_q.answer_style.as_ref().map(|s| &s.color.0),
        );
    }

    // 4. Free theme-coloured text over new solid master decoration IS fixed; hand-coloured free
    //    text and partial run colours are NEVER touched; gradient background is skipped.
    {
        let mut s = Session::new(course(0));
        let theme_text = s.course.theme.effective_slot(ThemeColorSlot::Text).0;
        // Replace head with a box carrying a partial run colour: must survive untouched.
        run(
            &mut s,
            "object.delete",
            json!({ "slide": "slide1", "object": "head" }),
        );
        run(
            &mut s,
            "object.add",
            json!({
                "slide": "slide1",
                "id": "head",
                "kind": {
                    "type": "text",
                    "text": "Working safely",
                    "runs": [
                        { "text": "Working " },
                        { "text": "safely", "color": "#112233" }
                    ]
                },
                "frame": { "x": 40, "y": 40, "w": 600, "h": 80 }
            }),
        );
        // Free theme-coloured text box (locked so it stays unplaced).
        run(
            &mut s,
            "object.add",
            json!({
                "slide": "slide1", "id": "free_theme",
                "kind": { "type": "text", "text": "Pinned note", "style": { "color": theme_text } },
                "frame": { "x": 100, "y": 500, "w": 300, "h": 60 },
                "locked": true
            }),
        );
        // Free hand-coloured text box (NOT a theme colour): must NEVER be touched.
        run(
            &mut s,
            "object.add",
            json!({
                "slide": "slide1", "id": "free_hand",
                "kind": { "type": "text", "text": "Hand note", "style": { "color": "#123456" } },
                "frame": { "x": 100, "y": 580, "w": 300, "h": 60 },
                "locked": true
            }),
        );
        run(
            &mut s,
            "slide.set_design",
            json!({ "slides": ["slide1"], "design": "builtin:section-fill", "leftovers": "keep" }),
        );
        let slide = s.course.play_slide("slide1").unwrap();
        let free_theme = slide.objects.iter().find(|o| o.id == "free_theme").unwrap();
        let ObjectKind::Text { style: ft_st, .. } = &free_theme.kind else {
            panic!("not text")
        };
        assert_eq!(
            ft_st.color.0, s.course.theme.background.0,
            "free theme-coloured text over section-fill must flip to readable theme colour"
        );
        let free_hand = slide.objects.iter().find(|o| o.id == "free_hand").unwrap();
        let ObjectKind::Text { style: fh_st, .. } = &free_hand.kind else {
            panic!("not text")
        };
        assert_eq!(
            fh_st.color.0, "#123456",
            "free hand-coloured text must never be touched"
        );
        let head = slide.objects.iter().find(|o| o.id == "head").unwrap();
        let ObjectKind::Text { runs, .. } = &head.kind else {
            panic!("not text")
        };
        assert_eq!(
            runs.get(1)
                .and_then(|r| r.color.as_ref())
                .map(|c| c.0.as_str()),
            Some("#112233"),
            "partial run colour must never be touched"
        );
    }

    // 5. Gradient slide background_fill is skipped (never guesses against non-solid backdrop).
    {
        let mut s = Session::new(course(0));
        run(
            &mut s,
            "slide.set_background",
            json!({
                "slide": "slide1",
                "background": "#0B162C",
                "fill_style": {
                    "type": "linear",
                    "angle": 90.0,
                    "stops": [
                        { "position": 0.0, "color": "#0B162C" },
                        { "position": 1.0, "color": "#1E3A5F" }
                    ]
                }
            }),
        );
        run(
            &mut s,
            "slide.set_design",
            json!({ "slides": ["slide1"], "design": "builtin:two-cards", "leftovers": "keep" }),
        );
        let slide = s.course.play_slide("slide1").unwrap();
        let head = slide.objects.iter().find(|o| o.id == "head").unwrap();
        let ObjectKind::Text { style, .. } = &head.kind else {
            panic!("not text")
        };
        assert_eq!(
            style.color.0, s.course.theme.text.0,
            "gradient slide background must not trigger solid-backdrop contrast flip"
        );
    }
}

#[test]
fn m110_s5_panel_uses_at_most_three_columns_below_1500_and_leaves_slide_visible() {
    for (w, h_px) in [
        (1600.0_f32, 900.0_f32),
        (1280.0, 800.0),
        (1100.0, 700.0),
        (900.0, 600.0),
    ] {
        let mut h = harness(0, (w, h_px));
        let slide_rect = h.editor.ui.last_slide_rect.expect("slide rect");
        open(&mut h);
        let panel_rect = h
            .ctx
            .memory(|m| m.area_rect(egui::Id::unique("slide_designs_panel")))
            .unwrap_or_else(|| panic!("no panel at {w}x{h_px}"));
        assert!(
            panel_rect.left() >= 0.0
                && panel_rect.right() <= w + 0.5
                && panel_rect.bottom() <= h_px + 0.5,
            "panel {panel_rect:?} overflows {w}x{h_px}"
        );
        if w < 1500.0 {
            // 3 columns max: even with full 176px tiles + chrome, width <= 600px.
            assert!(
                panel_rect.width() <= 600.0,
                "panel width {:.1} at {w}x{h_px} exceeds 3-column ceiling",
                panel_rect.width()
            );
        }
        let inter = slide_rect.intersect(panel_rect);
        let covered = if inter.is_positive() {
            inter.width() / slide_rect.width().max(1.0)
        } else {
            0.0
        };
        assert!(
            covered <= 0.50,
            "panel at {w}x{h_px} covers {:.1}% of the slide (panel={panel_rect:?}, slide={slide_rect:?})",
            covered * 100.0
        );
    }

    // New Slide -> Slide designs submenu fits inside 900x600 without overflowing the right edge.
    let mut h = harness(0, (900.0, 600.0));
    h.editor.ui.ribbon.tab = "home";
    h.idle_frame();
    let btn = h.find_text("New\nSlide").expect("New Slide button");
    h.click_at(btn);
    for _ in 0..4 {
        h.idle_frame();
    }
    let sub = h
        .find_text_containing_last("Slide designs")
        .expect("Slide designs submenu");
    h.click_at(sub);
    for _ in 0..4 {
        h.idle_frame();
    }
    let cover = h.find_text_last("Cover block").expect("Cover block tile");
    let band = h.find_text_last("Cover band").expect("Cover band tile");
    let third = h.find_text_last("Type cover").expect("Type cover tile");
    assert!(
        cover.x < 880.0 && band.x < 880.0 && third.x < 880.0,
        "submenu tiles overflow 900px width: cover={cover:?} band={band:?} third={third:?}"
    );
    // At 900px the submenu uses 2 columns, so the 3rd tile wraps onto the next row.
    assert!(
        third.y > cover.y + 40.0,
        "expected 2-column wrap at 900px: cover={cover:?} third={third:?}"
    );
}

#[test]
fn m110_s5_new_slide_and_insert_slide_work_when_a_bank_slide_is_selected() {
    let mut h = harness(0, (1280.0, 800.0));
    let bank = h
        .editor
        .run("bank.create", json!({ "title": "Pool" }))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let bslide = h
        .editor
        .run(
            "bank.add_question",
            json!({ "bank": bank, "kind": "true_false" }),
        )
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    h.editor.selection.slide = bslide.clone();
    h.idle_frame();

    // Insert Slide -> Designs while bank slide is selected.
    let before = h.editor.session.course.slides().count();
    let catalog = crate::insert_slide_dialog::build_catalog(&h.editor);
    let cover: Vec<_> = catalog
        .into_iter()
        .filter(|t| t.id == "design:cover-block")
        .collect();
    crate::insert_slide_dialog::insert_selected(&mut h.editor, &cover);
    assert_eq!(h.editor.session.course.slides().count(), before + 1);
    let added1 = h.editor.selection.slide.clone();
    assert_eq!(master_of(&h, &added1), "design-cover-block");

    // New Slide -> Slide designs while bank slide is selected.
    h.editor.selection.slide = bslide;
    h.editor.ui.ribbon.tab = "home";
    h.idle_frame();
    let btn = h.find_text("New\nSlide").expect("New Slide button");
    h.click_at(btn);
    for _ in 0..4 {
        h.idle_frame();
    }
    let sub = h
        .find_text_containing_last("Slide designs")
        .expect("Slide designs submenu");
    h.click_at(sub);
    for _ in 0..4 {
        h.idle_frame();
    }
    let tile = tile_at(&mut h, "Cover band");
    h.click_at(tile);
    assert_eq!(h.editor.session.course.slides().count(), before + 2);
    let added2 = h.editor.selection.slide.clone();
    assert_eq!(master_of(&h, &added2), "design-cover-band");
}

#[test]
fn m110_s5_2000_slide_multi_select_stays_fast_and_over_96_layouts_do_not_thrash() {
    let mut big = Session::new_course("Big").course;
    let proto_slide = big.scenes[0].slides[0].clone();
    for i in 2..=2000 {
        let mut sl = proto_slide.clone();
        sl.id = format!("slide{i}");
        sl.title = format!("Slide {i}");
        big.scenes[0].slides.push(sl);
    }
    let mut h = TestHarness::new_with_size(big, (1280.0, 800.0));
    h.editor.selection.slide = "slide1".into();
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        ..crate::dock::LayoutPrefs::default()
    });
    h.editor.ui.ribbon.tab = "design";
    for _ in 0..3 {
        h.idle_frame();
    }
    open(&mut h);
    // Select all 2,000 slides and measure cache miss + steady idle frames.
    h.editor.selection.also_slides = (2..=2000).map(|i| format!("slide{i}")).collect();
    let t_miss = std::time::Instant::now();
    h.idle_frame();
    let miss_ms = t_miss.elapsed().as_secs_f64() * 1000.0;
    let t_steady = std::time::Instant::now();
    for _ in 0..5 {
        h.idle_frame();
    }
    let steady_ms = t_steady.elapsed().as_secs_f64() * 1000.0 / 5.0;
    assert!(
        miss_ms < 500.0,
        "2000-slide multi-select cache miss took {miss_ms:.1}ms (expected < 500ms)"
    );
    assert!(
        steady_ms < 100.0,
        "2000-slide multi-select steady frame took {steady_ms:.1}ms/f (expected < 100ms/f)"
    );

    // >96 layouts must evict LRU entries cleanly rather than clearing the entire cache.
    let mut many = Session::new_course("Many Layouts").course;
    let parent = many.masters[0].id.clone();
    let proto_layout = many.masters[1].clone();
    for i in 0..95 {
        let mut l = proto_layout.clone();
        l.id = format!("custom-layout-{i}");
        l.title = format!("Custom {i}");
        l.master = Some(parent.clone());
        many.masters.push(l);
    }
    let mut h2 = TestHarness::new_with_size(many, (1280.0, 20000.0));
    h2.editor.selection.slide = "slide1".into();
    h2.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        ..crate::dock::LayoutPrefs::default()
    });
    h2.editor.ui.ribbon.tab = "design";
    for _ in 0..3 {
        h2.idle_frame();
    }
    design_gallery::open(&mut h2.editor, None);
    let mut reached_cap = false;
    for _ in 0..24 {
        h2.idle_frame();
        let count = h2.editor.ui.design_gallery.thumbnail_count();
        if count == 96 {
            reached_cap = true;
        }
        if reached_cap {
            assert_eq!(
                count, 96,
                "thumbnail cache cleared instead of LRU eviction (dropped to {count})"
            );
        }
    }
    assert!(reached_cap, "expected cache to reach MAX_THUMBS (96)");
}

#[test]
fn m110_s5_hover_preview_updates_when_picture_finishes_loading() {
    use coursecraft_course::ObjectKind;

    let mut h = TestHarness::new_with_size(course(1), (1280.0, 800.0));
    // Media intentionally NOT loaded yet.
    h.editor.selection.slide = "slide1".into();
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        ..crate::dock::LayoutPrefs::default()
    });
    h.editor.ui.ribbon.tab = "design";
    for _ in 0..3 {
        h.idle_frame();
    }
    open(&mut h);
    let at = tile_at(&mut h, "Picture edge");
    h.hover_at(at);
    h.advance_time(0.5);
    h.idle_frame();
    h.idle_frame();

    let crop_of = |c: &Course| {
        c.play_slide("slide1")
            .unwrap()
            .objects
            .iter()
            .find(|o| o.id == "photo0")
            .and_then(|o| match &o.kind {
                ObjectKind::Image { crop, .. } => *crop,
                _ => None,
            })
    };
    let before = h
        .editor
        .ui
        .hover_preview
        .previewed_course()
        .expect("preview before load");
    assert!(crop_of(&before).is_none());

    // Media finishes loading while the pointer stays hovered (same session revision).
    let rev = h.editor.session.revision;
    h.editor
        .media
        .set_all(vec![("media/p.jpg".to_owned(), Arc::from(HERO))]);
    assert_eq!(h.editor.session.revision, rev);
    h.hover_at(at);
    h.idle_frame();
    h.idle_frame();
    let after_hover = h
        .editor
        .ui
        .hover_preview
        .previewed_course()
        .expect("preview after load");
    let hover_crop = crop_of(&after_hover);
    assert!(
        hover_crop.is_some(),
        "hover preview must update with full-bleed crop once picture loads"
    );

    h.click_at(at);
    let pick_crop = crop_of(&h.editor.session.course);
    assert_eq!(hover_crop, pick_crop);
}

#[test]
fn m110_s5_tab_and_shift_tab_stay_inside_the_slide_designs_panel() {
    let mut h = harness(0, (1280.0, 800.0));
    let button = h.find_text("Slide\ndesigns").expect("Slide designs button");
    h.click_at(button);
    for _ in 0..6 {
        h.idle_frame();
    }
    assert!(h.editor.ui.design_gallery.open);
    let choices = design_gallery::choices(&mut h.editor);
    let last = choices.len() - 1;
    let tile_ids: std::collections::HashSet<egui::Id> = choices
        .iter()
        .map(|(e, _)| egui::Id::unique(("slide_design_tile", &e.id)))
        .collect();

    // Shift+Tab from tile 0 wraps to last tile and keeps focus inside the panel.
    h.frame(vec![Event::Key {
        key: Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::SHIFT,
    }]);
    h.idle_frame();
    assert!(h.editor.ui.design_gallery.open);
    assert_eq!(h.editor.ui.design_gallery.cursor, last);
    let focused = h.ctx.memory(|m| m.focused());
    assert!(
        focused.is_some_and(|id| tile_ids.contains(&id)),
        "Shift+Tab escaped panel: focused={focused:?}"
    );

    // Tab from last tile wraps back to tile 0 and stays inside the panel.
    key(&mut h, Key::Tab);
    assert!(h.editor.ui.design_gallery.open);
    assert_eq!(h.editor.ui.design_gallery.cursor, 0);
    let focused = h.ctx.memory(|m| m.focused());
    assert!(
        focused.is_some_and(|id| tile_ids.contains(&id)),
        "Tab escaped panel: focused={focused:?}"
    );

    // Esc still closes and returns focus to the ribbon button.
    key(&mut h, Key::Escape);
    assert!(!h.editor.ui.design_gallery.open);
    let button_id = h.editor.ui.design_gallery.button.map(|(id, _)| id);
    assert_eq!(h.ctx.memory(|m| m.focused()), button_id);
}

#[test]
fn m110_s5_properties_dropdown_focused_slide_only_and_disabled_in_state_edit() {
    // 1. Multi-slide selection: picking a layout in Properties › Slide › Master changes ONLY
    //    the focused slide.
    let mut h = harness(0, (1600.0, 1000.0));
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: false,
        docked: false,
        ..crate::dock::LayoutPrefs::default()
    });
    let s2 = h.editor.session.course.slides().nth(1).unwrap().id.clone();
    h.editor.selection.slide = "slide1".into();
    h.editor.selection.also_slides = vec![s2.clone()];
    h.editor.selection.object = None;
    h.editor.ui.properties_tab = crate::PropertiesTab::Slide;
    h.inspectors_take_the_right_column();
    for _ in 0..3 {
        h.idle_frame();
    }
    let s2_before = master_of(&h, &s2);
    let current =
        crate::slides::master_display_name(&h.editor.session.course, &master_of(&h, "slide1"));
    let combo = h.find_text_last(&current).expect("Master combo");
    h.click_at(combo);
    for _ in 0..3 {
        h.idle_frame();
    }
    let item = h
        .find_text_containing_last("Title and Content")
        .expect("Title and Content layout");
    h.click_at(item);
    assert_ne!(master_of(&h, "slide1"), "");
    assert_eq!(
        master_of(&h, &s2),
        s2_before,
        "Properties › Slide › Master must only change the focused slide"
    );

    // 2. While editing a custom state, Properties › Slide › Master is disabled and cannot run.
    let mut h2 = harness(0, (1600.0, 1000.0));
    h2.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: false,
        docked: false,
        ..crate::dock::LayoutPrefs::default()
    });
    h2.editor.run(
        "object.add_state",
        json!({ "slide": "slide1", "object": "head", "state": { "name": "hover" } }),
    );
    h2.editor.enter_edit_state("slide1", "head", "hover");
    h2.editor.ui.properties_tab = crate::PropertiesTab::Slide;
    h2.inspectors_take_the_right_column();
    for _ in 0..3 {
        h2.idle_frame();
    }
    assert!(h2.editor.is_editing_custom_state());
    let before = master_of(&h2, "slide1");
    let rev_before = h2.editor.session.revision;
    let cur_lbl = crate::slides::master_display_name(&h2.editor.session.course, &before);
    let combo = h2.find_text_last(&cur_lbl).expect("disabled Master combo");
    h2.click_at(combo);
    for _ in 0..3 {
        h2.idle_frame();
    }
    assert!(
        h2.find_text_containing_last("Title and Content").is_none(),
        "disabled Master dropdown must not open while editing a custom state"
    );
    assert_eq!(master_of(&h2, "slide1"), before);
    assert_eq!(h2.editor.session.revision, rev_before);
}

#[test]
fn m110_s5_multi_master_builtin_designs_do_not_duplicate_in_course_designs() {
    let mut s = Session::new(course(0));
    let m2 = run(&mut s, "master.add", json!({ "title": "Second Master" }));
    let m2_id = m2["id"].as_str().unwrap().to_owned();
    let custom = run(
        &mut s,
        "master.add_layout",
        json!({ "master": m2_id, "title": "Custom Split" }),
    );
    let custom_id = custom["id"].as_str().unwrap().to_owned();
    let s2_id = s.course.slides().nth(1).unwrap().id.clone();
    run(
        &mut s,
        "slide.set_master",
        json!({ "slides": [s2_id], "master": m2_id }),
    );
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": [s2_id], "design": "builtin:cover-block", "leftovers": "keep" }),
    );
    let mut h = TestHarness::new_with_size(s.course, (1280.0, 800.0));
    h.editor.selection.slide = "slide1".into();
    h.editor.selection.also_slides = vec![s2_id];
    let choices = design_gallery::choices(&mut h.editor);
    let leaked: Vec<_> = choices
        .iter()
        .filter(|(e, _)| !e.builtin && coursecraft_course::builtin_design_key(&e.id).is_some())
        .map(|(e, _)| e.id.clone())
        .collect();
    assert!(
        leaked.is_empty(),
        "built-in designs from other masters must not duplicate under course designs: {leaked:?}"
    );
    // Genuine custom layouts still appear under "Designs in this course".
    assert!(
        choices.iter().any(|(e, _)| !e.builtin && e.id == custom_id),
        "custom layout {custom_id} should still appear under Designs in this course"
    );
}

#[test]
fn m110_s5_reason_numbers_use_locale_format_and_command_search_keeps_english_names() {
    // 1. Arabic-Egypt locale digits: every number in multi-slide fit reason uses locale digits
    //    (no mixed raw ASCII digits). Use thread-local test format so parallel tests never race.
    crate::i18n::set_test_format(Some(craft_i18n::Format::new(
        &craft_i18n::Region::from_tag("ar-EG"),
        craft_i18n::Digits::Locale,
    )));
    let mut h = harness(2, (1280.0, 800.0));
    let second = h.editor.session.course.slides().nth(1).unwrap().id.clone();
    h.editor.selection.also_slides = vec![second];
    let reason = choice(&mut h, "builtin:picture-edge")
        .1
        .expect("blocked reason");
    crate::i18n::set_test_format(None);
    assert!(
        !reason.chars().any(|c| c.is_ascii_digit()),
        "reason mixed raw ASCII digits under ar-EG: {reason:?}"
    );
    assert!(
        reason.contains('١') && reason.contains('٢'),
        "expected Arabic-Indic digits in reason: {reason:?}"
    );

    // 2. Command search in a non-English locale still matches English design name & group.
    let mut h2 = harness(0, (1280.0, 800.0));
    h2.editor.set_language("pseudo");
    h2.idle_frame();
    let entries = design_gallery::choices(&mut h2.editor);
    let cover = entries
        .iter()
        .find(|(e, _)| e.id == "builtin:cover-block")
        .map(|(e, _)| e)
        .expect("cover-block entry");
    assert_eq!(cover.english_name, "Cover block");
    assert_eq!(cover.english_group, "Titles");
    assert_ne!(cover.name, cover.english_name);

    h2.editor.ui.command_search.open_fresh();
    h2.editor.ui.command_search.query = "Cover block".into();
    for _ in 0..3 {
        h2.idle_frame();
    }
    key(&mut h2, Key::Enter);
    assert_eq!(master_of(&h2, "slide1"), "design-cover-block");
}

#[test]
#[ignore = "writes pictures; set COURSECRAFT_DESIGN_SHEETS to a folder"]
fn m110_s5_write_r3_hover_sheets() {
    use coursecraft_render::{ThemeMode, apply_style, encode_png, render_ui};

    let Ok(folder) = std::env::var("COURSECRAFT_DESIGN_SHEETS") else {
        return;
    };
    let folder = std::path::PathBuf::from(folder);
    std::fs::create_dir_all(&folder).unwrap_or_else(|e| panic!("{e}"));

    for (mode, tag) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
        for (w, h_px) in [(1600u32, 900u32), (1280, 800), (1100, 700), (900, 600)] {
            let mut editor = crate::Editor::new(course(1));
            editor
                .media
                .set_all(vec![("media/p.jpg".to_owned(), Arc::from(HERO))]);
            editor.selection.slide = "slide1".into();
            editor.set_layout_prefs(&crate::dock::LayoutPrefs {
                ribbon: true,
                ..crate::dock::LayoutPrefs::default()
            });
            editor.ui.ribbon.tab = "design";
            design_gallery::open(&mut editor, None);
            let params =
                design_gallery::hover_params(&mut editor, "slide1", "builtin:picture-edge");
            let rev = editor.session.revision;
            let img = render_ui(
                w,
                h_px,
                1.0,
                |ctx| {
                    apply_style(ctx, mode);
                    let mut style = (*ctx.global_style()).clone();
                    style.animation_time = 0.0;
                    ctx.set_global_style(style);
                },
                |ctx| {
                    editor.ui.hover_preview.hover(
                        ctx,
                        crate::hover_preview::HoverTarget::SlideDesign {
                            design: "builtin:picture-edge".to_owned(),
                            params: params.clone(),
                        },
                        rev,
                        "slide1",
                    );
                    ctx.root_ui(|ui| {
                        let _ = editor.show(ui);
                    });
                },
            )
            .unwrap_or_else(|e| panic!("render {tag} {w}x{h_px}: {e}"));
            let png = encode_png(&img).unwrap_or_else(|e| panic!("encode: {e}"));
            std::fs::write(folder.join(format!("hover-{tag}-{w}x{h_px}.png")), png)
                .unwrap_or_else(|e| panic!("write: {e}"));
        }
    }
}
