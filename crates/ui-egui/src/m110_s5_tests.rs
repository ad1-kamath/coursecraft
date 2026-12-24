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
/// the thumbnail.
fn tile_at(h: &mut TestHarness, name: &str) -> Pos2 {
    let at = h
        .find_text_last(name)
        .unwrap_or_else(|| panic!("no tile named {name}"));
    at - egui::vec2(0.0, 60.0)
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
