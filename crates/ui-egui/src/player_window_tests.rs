//! Home › Player: the Player window, its draft, its live preview and its launchers.

use crate::player_preview::PreviewPane;
use crate::ribbon::{
    self,
    spec::{self, Action, UiAction},
};
use crate::test_harness::{TestHarness, capture_layers, check_nested_scrolls};
use crate::{EditorRequest, PlayerCategory, PlayerImage, PlayerWindow};
use coursecraft_course::{
    ChromeMode, Course, LIGHT_BAR_COLOR, LIGHT_BAR_TEXT_COLOR, PlayerLayout, SeekbarBehaviour,
};
use coursecraft_render::{DrawerTab, ThemeMode};
use egui::{Key, Modifiers, Pos2, Rect};
use serde_json::json;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");
const SHOWCASE: &str = include_str!("../../../examples/showcase/course.json");

fn hello() -> Course {
    Course::from_json(HELLO_COURSE).expect("hello course parses")
}

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn harness(course: Course, size: (f32, f32)) -> TestHarness {
    let mut h = TestHarness::new_with_size(course, size);
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    frames(&mut h, 2);
    h
}

fn open(category: PlayerCategory) -> TestHarness {
    let mut h = harness(hello(), (1366.0, 768.0));
    h.editor.open_player_window_at(category, false);
    frames(&mut h, 3);
    h
}

fn window(h: &TestHarness) -> &PlayerWindow {
    h.editor.player_window.as_deref().expect("Player window")
}

/// Bring `label` into view in the options column and return where it is.
fn row(h: &mut TestHarness, label: &str) -> Pos2 {
    let anchor = h
        .find_text_last(window(h).category.label())
        .expect("category heading");
    for _ in 0..40 {
        if let Some((pos, _)) = h
            .find_texts_clipped(label)
            .into_iter()
            .find(|(pos, clip)| clip.shrink(6.0).contains(*pos))
        {
            return pos;
        }
        h.scroll_over(egui::pos2(anchor.x.max(500.0), 400.0), -120.0);
        frames(h, 1);
    }
    panic!("{label:?} is not reachable in the Player window")
}

fn click(h: &mut TestHarness, label: &str) {
    let pos = row(h, label);
    h.click_at(pos);
    frames(h, 1);
}

fn footer(h: &mut TestHarness, label: &str) {
    let pos = h.find_text_last(label).unwrap_or_else(|| panic!("{label}"));
    h.click_at(pos);
    frames(h, 1);
}

fn dispatch(h: &mut TestHarness, action: Action) {
    let mut requests = Vec::new();
    ribbon::dispatch_action(&mut h.editor, action, &h.ctx, &mut requests);
    frames(h, 3);
}

fn group_launcher(id: &str) -> Action {
    spec::TABS
        .iter()
        .flat_map(|t| t.groups.iter())
        .find(|g| g.id == id)
        .and_then(|g| g.launcher)
        .unwrap_or_else(|| panic!("ribbon group {id} has a launcher"))
}

// --- Launchers -----------------------------------------------------------------

#[test]
fn the_ribbon_opens_the_player_course_info_and_theme_colours_windows() {
    let mut h = harness(hello(), (1280.0, 720.0));
    dispatch(&mut h, Action::Ui(UiAction::Player));
    assert!(h.editor.player_window.is_some());
    h.editor.player_window = None;
    dispatch(&mut h, group_launcher("design.setup"));
    assert!(h.editor.ui.show_course_settings_window);
    h.editor.ui.show_course_settings_window = false;
    for launcher in [
        group_launcher("design.themes"),
        group_launcher("design.options"),
        Action::Ui(UiAction::Themes),
    ] {
        dispatch(&mut h, launcher);
        assert!(h.editor.ui.show_theme_window);
        assert!(
            h.find_text("Recolour matching uses across course")
                .is_some()
        );
        h.editor.ui.show_theme_window = false;
    }
}

#[test]
fn properties_has_three_tabs_and_old_saved_course_sections_are_harmless() {
    assert_eq!(crate::PropertiesTab::ALL.len(), 3);
    // Saved by a version whose Properties had a Course tab.
    let prefs = crate::properties::SectionPrefs {
        collapsed: vec!["course_general".to_owned(), "object_text".to_owned()],
        more_open: vec!["course_player_features".to_owned()],
    };
    let mut h = harness(hello(), (1280.0, 720.0));
    h.editor.ui.panels.sections = prefs;
    for tab in crate::PropertiesTab::ALL {
        h.editor.ui.properties_tab = tab;
        frames(&mut h, 2);
    }
    assert!(h.editor.ui.last_error.is_none());
}

// --- Draft, Apply and Cancel ------------------------------------------------------

#[test]
fn ok_applies_every_change_as_one_undo_step() {
    let mut h = open(PlayerCategory::Features);
    let before = h.editor.session.course.clone();
    let undo = h.editor.undo_len_for_test();
    click(&mut h, "Fixed side menu");
    click(&mut h, "Playback speed");
    assert_eq!(window(&h).course().player.layout, PlayerLayout::Sidebar);
    assert_eq!(
        h.editor.session.course, before,
        "nothing applied before Apply"
    );
    footer(&mut h, "Apply");
    assert!(h.editor.player_window.is_none());
    let player = &h.editor.session.course.player;
    assert_eq!(player.layout, PlayerLayout::Sidebar);
    assert_ne!(player.show_speed, before.player.show_speed);
    assert_eq!(h.editor.undo_len_for_test(), undo + 1);
    h.editor.run("edit.undo", json!({}));
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn cancel_leaves_the_course_as_it_was() {
    let mut h = open(PlayerCategory::Menu);
    let before = h.editor.session.course.clone();
    let revision = h.editor.session.revision;
    click(&mut h, "Transcript");
    assert!(window(&h).course().player.show_transcript);
    // Escape does not throw changes away.
    h.press(Key::Escape, Modifiers::NONE);
    frames(&mut h, 1);
    assert!(h.editor.player_window.is_some());
    footer(&mut h, "Cancel");
    assert!(h.editor.player_window.is_none());
    assert_eq!(h.editor.session.course, before);
    assert_eq!(h.editor.session.revision, revision);
}

#[test]
fn ok_with_nothing_changed_makes_no_undo_step() {
    let mut h = open(PlayerCategory::Features);
    let revision = h.editor.session.revision;
    footer(&mut h, "Apply");
    assert!(h.editor.player_window.is_none());
    assert_eq!(h.editor.session.revision, revision);
}

#[test]
fn an_edit_behind_the_window_is_kept_and_the_changes_go_on_top() {
    let mut h = open(PlayerCategory::Features);
    click(&mut h, "Playback speed");
    let speed = window(&h).course().player.show_speed;
    h.editor.run("course.update", json!({ "title": "Renamed" }));
    frames(&mut h, 2);
    assert_eq!(window(&h).course().title, "Renamed");
    assert_eq!(window(&h).course().player.show_speed, speed);
    // Undo behind the window is safe too.
    h.editor.run("edit.undo", json!({}));
    frames(&mut h, 2);
    assert_ne!(window(&h).course().title, "Renamed");
    footer(&mut h, "Apply");
    assert_eq!(h.editor.session.course.player.show_speed, speed);
    assert_ne!(h.editor.session.course.title, "Renamed");
}

#[test]
fn a_change_that_no_longer_applies_is_left_out_and_said() {
    let mut course = hello();
    course.glossary.push(coursecraft_course::GlossaryEntry {
        id: "g1".to_owned(),
        term: "Hazard".to_owned(),
        definition: String::new(),
    });
    let mut h = harness(course, (1366.0, 768.0));
    h.editor
        .open_player_window_at(PlayerCategory::Glossary, false);
    h.editor
        .player_window
        .as_mut()
        .expect("window")
        .run("glossary.update", json!({ "id": "g1", "term": "Risk" }));
    h.editor.run("glossary.remove", json!({ "id": "g1" }));
    frames(&mut h, 2);
    assert!(window(&h).course().glossary.is_empty());
    assert!(
        h.find_text_containing("no longer applies was left out")
            .is_some()
    );
}

#[test]
fn opening_another_course_closes_the_window() {
    let mut h = open(PlayerCategory::Features);
    click(&mut h, "Playback speed");
    let other = Course::from_json(SHOWCASE).expect("showcase");
    h.editor.replace_course(other.clone());
    frames(&mut h, 2);
    assert!(h.editor.player_window.is_none());
    assert_eq!(h.editor.session.course.player, other.player);
}

#[test]
fn text_typed_but_not_committed_is_applied_by_ok() {
    let mut h = open(PlayerCategory::Labels);
    let settings = &mut h.editor.player_window.as_mut().expect("window").settings;
    settings
        .label_drafts
        .insert("nextSlide".to_owned(), "Continue".to_owned());
    footer(&mut h, "Apply");
    assert_eq!(
        h.editor
            .session
            .course
            .strings
            .get("nextSlide")
            .map(String::as_str),
        Some("Continue")
    );
}

#[test]
fn a_new_resource_and_its_later_edits_survive_a_rebase() {
    let mut h = open(PlayerCategory::Resources);
    click(&mut h, "Add resource");
    let id = window(&h).course().resources[0].id.clone();
    h.editor
        .player_window
        .as_mut()
        .expect("window")
        .run("resource.update", json!({ "id": id, "title": "Handbook" }));
    // The course gets a resource of its own meanwhile.
    h.editor.run(
        "resource.add",
        json!({ "title": "Other", "target": { "kind": "url", "url": "https://a.co" } }),
    );
    frames(&mut h, 2);
    footer(&mut h, "Apply");
    let titles: Vec<&str> = h
        .editor
        .session
        .course
        .resources
        .iter()
        .map(|r| r.title.as_str())
        .collect();
    assert_eq!(titles, ["Other", "Handbook"]);
}

#[test]
fn a_logo_added_and_cancelled_leaves_no_file_behind() {
    let mut h = open(PlayerCategory::Features);
    let add = row(&mut h, "Add…");
    let requests = h.click_at_requests(add);
    assert!(requests.contains(&EditorRequest::PickPlayerImage {
        target: PlayerImage::Logo
    }));
    let count = h.editor.media().len();
    let src = h
        .editor
        .add_player_media("logo.svg", br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8"/></svg>"#)
        .expect("added");
    h.editor.set_player_image(PlayerImage::Logo, Some(&src));
    frames(&mut h, 2);
    assert_eq!(
        window(&h).course().player.logo.as_deref(),
        Some(src.as_str())
    );
    assert!(h.editor.session.course.player.logo.is_none());
    footer(&mut h, "Cancel");
    assert_eq!(h.editor.media().len(), count);
}

#[test]
fn import_and_save_player_work_on_the_draft() {
    let mut source = hello();
    source.player.show_speed = !source.player.show_speed;
    let preset = coursecraft_course::PlayerPreset::from_course(&source);
    let text = serde_json::to_string(&preset).expect("preset");
    let mut h = open(PlayerCategory::Features);
    let before = h.editor.session.course.clone();
    h.editor.import_player_json(&text).expect("imports");
    frames(&mut h, 1);
    assert_eq!(
        window(&h).course().player.show_speed,
        source.player.show_speed
    );
    assert_eq!(h.editor.session.course, before);
    assert!(h.editor.import_player_json("{}").is_err());
    let save = h.find_text("Save Player…").expect("Save Player…");
    let requests = h.click_at_requests(save);
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, EditorRequest::SaveText { file_name, .. }
                if file_name.ends_with(".ccplayer.json"))),
        "{requests:?}"
    );
}

// --- Rows ------------------------------------------------------------------------

#[test]
fn every_player_setting_is_reachable() {
    for (category, labels) in [
        (
            PlayerCategory::Features,
            &[
                "Classic",
                "Fixed side menu",
                "Show the player bar",
                "Previous and Next buttons",
                "Submit button on question slides",
                "Swipe to navigate",
                "Next unlocks",
                "Seekbar",
                "Volume",
                "Captions",
                "Playback speed",
                "Full screen",
                "Course title",
                "Logo",
            ][..],
        ),
        (
            PlayerCategory::Menu,
            &[
                "Slide menu",
                "Transcript",
                "Menu access",
                "Checked slides appear in the player menu.",
            ][..],
        ),
        (PlayerCategory::Resources, &["Add resource"][..]),
        (PlayerCategory::Glossary, &["Add term", "Sort A–Z"][..]),
        (
            PlayerCategory::Colours,
            &["Dark", "Light", "Bar fill", "Bar text", "Accent 1"][..],
        ),
        (
            PlayerCategory::Captions,
            &[
                "Font",
                "Size",
                "Text colour",
                "Box colour",
                "Box opacity",
                "Position",
            ][..],
        ),
        (PlayerCategory::Labels, &["Reset All"][..]),
    ] {
        let mut h = open(category);
        for label in labels {
            row(&mut h, label);
        }
    }
}

#[test]
fn seekbar_behaviour_shows_while_the_seekbar_is_on() {
    let mut course = hello();
    course.player.show_seekbar = true;
    let mut h = harness(course, (1366.0, 768.0));
    h.editor.open_player_window();
    frames(&mut h, 2);
    let free = row(&mut h, "Free");
    h.click_at(free);
    frames(&mut h, 1);
    let locked = h.find_text_last("Locked").expect("Locked");
    h.click_at(locked);
    frames(&mut h, 2);
    assert_eq!(window(&h).course().player.seekbar, SeekbarBehaviour::Locked);
    click(&mut h, "Seekbar");
    assert!(!window(&h).course().player.show_seekbar);
}

#[test]
fn an_unrelated_edit_keeps_asymmetric_swipe_directions() {
    let mut course = hello();
    course.player.swipe_prev = true;
    course.player.swipe_next = false;
    let mut h = harness(course, (1366.0, 768.0));
    h.editor.open_player_window();
    frames(&mut h, 2);
    click(&mut h, "Playback speed");
    footer(&mut h, "Apply");
    let player = &h.editor.session.course.player;
    assert!(player.swipe_prev && !player.swipe_next);
}

#[test]
fn the_side_menu_warns_when_the_menu_is_off() {
    let mut course = hello();
    course.player.layout = PlayerLayout::Sidebar;
    course.player.show_menu = false;
    let mut h = harness(course, (1366.0, 768.0));
    h.editor.open_player_window();
    frames(&mut h, 2);
    row(
        &mut h,
        "The side menu needs the player bar and the slide menu: turn them on.",
    );
}

#[test]
fn light_sets_the_mode_and_matching_bar_colours() {
    let mut h = open(PlayerCategory::Colours);
    click(&mut h, "Light");
    let player = &window(&h).course().theme.player;
    assert_eq!(player.mode, ChromeMode::Light);
    assert_eq!(player.bar.0, LIGHT_BAR_COLOR);
    assert_eq!(player.bar_text.0, LIGHT_BAR_TEXT_COLOR);
}

#[test]
fn a_slide_can_be_hidden_from_the_menu() {
    let mut h = open(PlayerCategory::Menu);
    let hint = row(&mut h, "Checked slides appear in the player menu.");
    let title = window(&h).course().scenes[0].slides[0].title.clone();
    let pos = h
        .find_texts(&title)
        .into_iter()
        .find(|p| p.y > hint.y && (p.x - hint.x).abs() < 200.0)
        .expect("slide row");
    h.click_at(pos);
    frames(&mut h, 1);
    assert!(window(&h).course().scenes[0].slides[0].hide_from_menu);
}

#[test]
fn text_labels_search_reset_and_unknown_keys() {
    let mut course = hello();
    course
        .strings
        .insert("nextSlide".to_owned(), "Continue".to_owned());
    course
        .strings
        .insert("legacyKey".to_owned(), "Old".to_owned());
    let mut h = harness(course, (1366.0, 768.0));
    h.editor
        .open_player_window_at(PlayerCategory::Labels, false);
    frames(&mut h, 3);
    let nested = check_nested_scrolls(
        &capture_layers(&h.ctx),
        &crate::scroll_audit::last_recorded_scrolls(&h.ctx),
    );
    assert!(nested.is_empty(), "{nested:?}");
    assert!(
        h.find_text(coursecraft_course::CHROME_STRINGS[0].1)
            .is_some()
    );
    h.editor
        .player_window
        .as_mut()
        .expect("window")
        .settings
        .label_search = "scrollPanel".to_owned();
    frames(&mut h, 1);
    let english = |key: &str| coursecraft_course::chrome_string_default(key).expect("a label");
    assert!(h.find_text(english("scrollPanel")).is_some());
    assert!(h.find_text(english("playTooltip")).is_none());
    footer(&mut h, "Reset All");
    let strings = &window(&h).course().strings;
    assert!(!strings.contains_key("nextSlide"));
    assert_eq!(strings.get("legacyKey").map(String::as_str), Some("Old"));
}

// --- Live preview ------------------------------------------------------------------

/// Where the preview's player is drawn.
fn preview_rect(h: &TestHarness) -> Rect {
    window(h).preview.last_rect.expect("the preview is drawn")
}

#[test]
fn the_preview_is_the_learners_player_with_the_current_slide() {
    let mut h = open(PlayerCategory::Features);
    let rect = preview_rect(&h);
    assert!(rect.width() > 450.0, "large at 1366x768: {rect:?}");
    let menu = h.find_text_last("Menu").expect("the menu view");
    h.click_at(menu);
    frames(&mut h, 2);
    assert!(h.find_text("Start over").is_some(), "the menu's own button");
    // The player's own words follow the draft at once.
    h.editor.player_window.as_mut().expect("window").run(
        "course.set_strings",
        json!({ "strings": { "startOver": "Begin again" } }),
    );
    frames(&mut h, 2);
    assert!(h.find_text("Begin again").is_some());
    // Nothing in it takes the pointer.
    let before = window(&h).course().clone();
    h.click_at(preview_rect(&h).center());
    assert_eq!(*window(&h).course(), before);
}

#[test]
fn the_preview_follows_the_category() {
    let mut h = open(PlayerCategory::Captions);
    assert_eq!(window(&h).pane, PreviewPane::Captions);
    assert!(h.find_text("Sample closed caption text").is_some());
    let menu = h.find_text("Menu").expect("Menu category");
    h.click_at(menu);
    frames(&mut h, 2);
    assert_eq!(window(&h).pane, PreviewPane::Drawer(DrawerTab::Menu));
    assert!(h.find_text("Sample closed caption text").is_none());
}

/// The preview takes no input, but it shows the player as learners see it: not faded.
#[test]
fn the_preview_is_drawn_in_full_colour() {
    /// The strongest alpha of the glyphs of `text`; a faded painter lowers them all.
    fn alpha(shape: &egui::Shape, text: &str) -> Option<u8> {
        match shape {
            egui::Shape::Text(t) if t.galley.text() == text => t
                .galley
                .rows
                .iter()
                .flat_map(|row| row.row.visuals.mesh.vertices.iter())
                .map(|vertex| vertex.color.a())
                .max(),
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| alpha(s, text)),
            _ => None,
        }
    }
    let mut h = open(PlayerCategory::Captions);
    let caption = h
        .frame_shapes(Vec::new())
        .iter()
        .find_map(|clipped| alpha(&clipped.shape, "Sample closed caption text"))
        .expect("the sample caption");
    assert_eq!(caption, 255, "faded");
}

// --- Layout ------------------------------------------------------------------------

#[test]
fn every_category_lays_out_cleanly() {
    let mut course = hello();
    course.resources.push(coursecraft_course::Resource {
        id: "r1".to_owned(),
        title: "Handbook".to_owned(),
        target: coursecraft_course::ResourceTarget::Url {
            url: "https://example.com/a.pdf".to_owned(),
        },
    });
    course.glossary.push(coursecraft_course::GlossaryEntry {
        id: "g1".to_owned(),
        term: "Hazard".to_owned(),
        definition: "Something that can cause harm.".to_owned(),
    });
    for (size, mode) in [
        ((1920.0, 1080.0), ThemeMode::Dark),
        ((1366.0, 768.0), ThemeMode::Dark),
        ((1366.0, 768.0), ThemeMode::Light),
        ((1024.0, 600.0), ThemeMode::Light),
    ] {
        let mut h = TestHarness::new_with_config(course.clone(), size, mode, 1.0, true);
        for category in PlayerCategory::ALL {
            h.editor.open_player_window_at(category, false);
            let report = h.layout_report(3);
            assert!(
                report.findings.is_empty(),
                "{category:?} at {size:?} {mode:?}: {:#?}",
                report.findings
            );
        }
    }
}

#[test]
fn the_window_draws_its_words_through_tl() {
    let mut h = harness(hello(), (1366.0, 768.0));
    h.editor.set_language("pseudo");
    for category in PlayerCategory::ALL {
        h.editor.open_player_window_at(category, false);
        frames(&mut h, 2);
        for text in [
            category.label(),
            "Preview",
            "Start screen",
            "Import Player…",
        ] {
            assert!(
                h.find_text(&format!("⟦{text}⟧")).is_some(),
                "{text:?} in {category:?}"
            );
        }
    }
    h.editor.set_language("en");
}

#[test]
fn light_wins_over_a_colour_being_typed() {
    let mut h = open(PlayerCategory::Colours);
    let label = row(&mut h, "Bar fill");
    let field = h
        .last_widgets
        .iter()
        .filter(|w| w.role == egui::accesskit::Role::TextInput && w.bounds.min.x > label.x)
        .min_by_key(|w| ((w.bounds.center().y - label.y).abs() * 10.0) as i32)
        .map(|w| w.bounds.center())
        .expect("Bar fill field");
    h.click_at(field);
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("#123456");
    frames(&mut h, 1);
    click(&mut h, "Light");
    frames(&mut h, 2);
    let player = &window(&h).course().theme.player;
    assert_eq!(player.mode, ChromeMode::Light);
    assert_eq!(player.bar.0, LIGHT_BAR_COLOR);
}

#[test]
fn the_caption_sample_moves_with_its_position() {
    let mut h = open(PlayerCategory::Captions);
    let bottom = h.find_text("Sample closed caption text").expect("caption");
    click(&mut h, "Top");
    frames(&mut h, 2);
    let top = h.find_text("Sample closed caption text").expect("caption");
    assert!(top.y < bottom.y, "{top:?} above {bottom:?}");
}
