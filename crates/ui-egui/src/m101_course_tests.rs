//! Properties › Course (`docs/ui/panels.md`, step 6): the Theme panel, the Course
//! and Player panel and the Player Properties dialog fold into the Course tab's
//! sections; their launchers open Properties at a section with its More… open.

use crate::PropertiesTab;
use crate::dock::{self, Panel};
use crate::panels::Section;
use crate::player_preview::PreviewDrawerTab;
use crate::ribbon::{
    self,
    spec::{self, Action, UiAction},
};
use crate::test_harness::TestHarness;
use coursecraft_course::{ChromeMode, Course, LIGHT_BAR_COLOR, LIGHT_BAR_TEXT_COLOR, PlayerLayout};

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

/// The Course tab's sections, top to bottom.
const COURSE_SECTIONS: [Section; 9] = [
    Section::CourseGeneral,
    Section::CourseTheme,
    Section::CoursePlayerFeatures,
    Section::CourseMenu,
    Section::CourseResources,
    Section::CourseGlossary,
    Section::CoursePlayerColours,
    Section::CourseLabels,
    Section::CourseQuiz,
];

fn hello() -> Course {
    Course::from_json(HELLO_COURSE).expect("hello course parses")
}

fn harness_sized(size: (f32, f32)) -> TestHarness {
    let mut h = TestHarness::new_with_size(hello(), size);
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("s-intro");
    frames(&mut h, 3);
    h
}

fn harness() -> TestHarness {
    harness_sized((1280.0, 720.0))
}

/// A window tall enough that the whole Course tab, every More… open, is on screen.
fn tall() -> TestHarness {
    let mut h = harness_sized((1600.0, 6000.0));
    h.inspectors_take_the_right_column();
    frames(&mut h, 2);
    h
}

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn run(h: &mut TestHarness, action: Action) {
    let mut requests = Vec::new();
    ribbon::dispatch_action(&mut h.editor, action, &h.ctx, &mut requests);
    frames(h, 4);
}

fn group_launcher(id: &str) -> Action {
    spec::TABS
        .iter()
        .chain(spec::CONTEXT_TABS.iter().map(|c| &c.tab))
        .flat_map(|t| t.groups.iter().chain(t.map_groups.unwrap_or(&[]).iter()))
        .find(|g| g.id == id)
        .and_then(|g| g.launcher)
        .unwrap_or_else(|| panic!("ribbon group {id} has a launcher"))
}

fn properties_rect(h: &TestHarness) -> egui::Rect {
    h.editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn")
}

/// Expand every Course section with its More… open and show the Course tab.
fn open_every_course_section(h: &mut TestHarness) {
    for section in COURSE_SECTIONS {
        h.editor.ui.panels.sections.set_collapsed(section, false);
        h.editor.ui.panels.sections.set_more_open(section, true);
    }
    dock::request_properties_tab(&mut h.editor, PropertiesTab::Course);
    frames(h, 4);
}

/// Only `section` of the Course tab expanded, with its More… open.
fn only_section(h: &mut TestHarness, section: Section) {
    h.collapse_sections_except(&[section]);
    h.editor.ui.panels.sections.set_more_open(section, true);
    dock::request_properties_tab(&mut h.editor, PropertiesTab::Course);
    frames(h, 4);
}

fn count_in_properties(h: &mut TestHarness, label: &str) -> usize {
    let rect = properties_rect(h);
    h.find_texts(label)
        .into_iter()
        .filter(|p| rect.contains(*p))
        .count()
}

fn assert_opened_at(h: &mut TestHarness, section: Section, more_label: &str) {
    assert!(dock::is_open(&h.editor, Panel::Properties));
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Course);
    assert!(!h.editor.ui.panels.sections.is_collapsed(section));
    assert!(h.editor.ui.panels.sections.is_more_open(section));
    assert!(
        h.scroll_right_panel_to(more_label).is_some(),
        "{more_label:?} (a More… row of {section:?}) visible"
    );
}

// --- Launchers -----------------------------------------------------------------

#[test]
fn design_setup_opens_properties_at_course_general_with_more_open() {
    let mut h = harness();
    run(&mut h, group_launcher("design.setup"));
    assert_opened_at(&mut h, Section::CourseGeneral, "Course ID");
}

#[test]
fn design_themes_opens_properties_at_course_theme_with_more_open() {
    let mut h = harness();
    run(&mut h, group_launcher("design.themes"));
    assert_opened_at(
        &mut h,
        Section::CourseTheme,
        "Recolour matching uses across course",
    );
}

#[test]
fn theme_options_opens_properties_at_course_theme_with_more_open() {
    let mut h = harness();
    run(&mut h, group_launcher("design.options"));
    assert_opened_at(
        &mut h,
        Section::CourseTheme,
        "Recolour matching uses across course",
    );
    // Design › Theme Options › Colours goes to the same place.
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::CourseTheme, false);
    dock::request_properties_tab(&mut h.editor, PropertiesTab::Slide);
    run(&mut h, Action::Ui(UiAction::Themes));
    assert_opened_at(
        &mut h,
        Section::CourseTheme,
        "Recolour matching uses across course",
    );
}

#[test]
fn status_bar_theme_pill_opens_course_theme_with_more_open() {
    let mut h = harness();
    let name = crate::ribbon::gallery::active_theme_name(&h.editor.session.course.theme);
    let pill = h
        .find_texts(name)
        .into_iter()
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .expect("theme pill in the status bar");
    h.click_at(pill);
    frames(&mut h, 4);
    assert_opened_at(
        &mut h,
        Section::CourseTheme,
        "Recolour matching uses across course",
    );
}

#[test]
fn home_player_opens_course_player_features() {
    let mut h = harness();
    run(&mut h, Action::Ui(UiAction::Player));
    assert_opened_at(&mut h, Section::CoursePlayerFeatures, "Next unlocks");
    assert!(
        h.find_text("Player properties").is_none(),
        "no Player Properties dialog"
    );
}

#[test]
fn course_launcher_with_an_object_selected_draws_the_section_without_hint() {
    // Course sections apply to any selection: there is no hint to show.
    let mut h = harness();
    h.editor.selection.object = Some("title".into());
    frames(&mut h, 2);
    run(&mut h, group_launcher("design.setup"));
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Course);
    assert!(h.find_text_containing("This section").is_none());
    assert!(h.scroll_right_panel_to("Course ID").is_some());
}

#[test]
fn course_tab_has_no_course_settings_or_theme_buttons() {
    let mut h = tall();
    open_every_course_section(&mut h);
    assert_eq!(count_in_properties(&mut h, "Course settings…"), 0);
    assert_eq!(count_in_properties(&mut h, "Theme…"), 0);
}

// --- Rows drawn once -------------------------------------------------------------

#[test]
fn player_properties_other_rows_drawn_once() {
    let mut h = tall();
    open_every_course_section(&mut h);
    for label in ["Seekbar", "Next unlocks", "Cover image"] {
        assert_eq!(
            count_in_properties(&mut h, label),
            1,
            "{label:?} drawn once in Properties › Course"
        );
    }
}

#[test]
fn course_more_rows_drawn_once() {
    let mut h = tall();
    open_every_course_section(&mut h);
    // Text labels lists every player string: alone it is taller than the window.
    assert_eq!(count_in_properties(&mut h, "Reset All"), 1);
    h.editor
        .ui
        .panels
        .sections
        .set_collapsed(Section::CourseLabels, true);
    frames(&mut h, 2);
    for label in [
        // General ("Title" is also the player bar's title switch)
        "Slide size",
        "Course ID",
        "Language",
        "Background audio",
        "Output quality",
        // Theme
        "Font name",
        "Theme fonts…",
        "Recolour matching uses across course",
        "Reset to defaults",
        // Player features
        "Live preview",
        "Player bar",
        "Show seekbar",
        "Show playback speed",
        "Logo",
        "Save Player…",
        "Import Player…",
        // Menu
        "Menu access",
        "Checked slides appear in the player menu.",
        // Resources, Glossary
        "Add resource",
        // Player colours and effects
        "Chrome mode",
        "Bar fill",
        "Bar text",
        "Accent colour",
        "Caption font",
        "Box opacity",
        // Quiz & tracking
        "Enable quiz grading and passing percentage",
    ] {
        assert_eq!(
            count_in_properties(&mut h, label),
            1,
            "{label:?} drawn once in Properties › Course"
        );
    }
}

#[test]
fn quiz_tracking_summary_gives_way_to_the_tracking_rows() {
    let mut h = tall();
    only_section(&mut h, Section::CourseQuiz);
    assert_eq!(count_in_properties(&mut h, "Tracking"), 0);
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::CourseQuiz, false);
    frames(&mut h, 2);
    assert_eq!(count_in_properties(&mut h, "Tracking"), 1);
}

// --- More… rows dispatch their commands ---------------------------------------------

#[test]
fn course_general_more_row_dispatches_course_update() {
    let mut h = harness();
    only_section(&mut h, Section::CourseGeneral);
    let before = h.editor.session.course.id.clone();
    let label = h.scroll_right_panel_to("Course ID").expect("Course ID row");
    let rect = properties_rect(&h);
    h.set_field(egui::pos2(rect.max.x - 40.0, label.y), "course-renamed");
    frames(&mut h, 2);
    assert_eq!(h.editor.session.course.id, "course-renamed");
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(h.editor.session.course.id, before);
}

#[test]
fn course_general_title_commits_through_course_update() {
    let mut h = harness();
    only_section(&mut h, Section::CourseGeneral);
    let before = h.editor.session.course.title.clone();
    let label = h.scroll_right_panel_to("Title").expect("Title row");
    let rect = properties_rect(&h);
    h.set_field(egui::pos2(rect.max.x - 40.0, label.y), "Updated Title");
    frames(&mut h, 2);
    assert_eq!(h.editor.session.course.title, "Updated Title");
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(h.editor.session.course.title, before);
}

#[test]
fn player_features_more_row_dispatches_course_set_player() {
    let mut h = harness();
    only_section(&mut h, Section::CoursePlayerFeatures);
    let before = h.editor.session.course.player.show_speed;
    let pos = h
        .scroll_right_panel_to("Show playback speed")
        .expect("Show playback speed");
    h.click_at(pos);
    frames(&mut h, 2);
    assert_ne!(h.editor.session.course.player.show_speed, before);
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(h.editor.session.course.player.show_speed, before);

    // A common row too: Show seekbar.
    let before = h.editor.session.course.player.show_seekbar;
    let pos = h
        .scroll_right_panel_to("Show seekbar")
        .expect("Show seekbar");
    h.click_at(pos);
    frames(&mut h, 2);
    assert_ne!(h.editor.session.course.player.show_seekbar, before);
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(h.editor.session.course.player.show_seekbar, before);
}

#[test]
fn player_features_layout_card_sets_the_player_layout() {
    let mut h = harness();
    only_section(&mut h, Section::CoursePlayerFeatures);
    let card = h
        .scroll_right_panel_to("Fixed side menu")
        .expect("Fixed side menu card");
    h.click_at(card);
    frames(&mut h, 2);
    assert_eq!(h.editor.session.course.player.layout, PlayerLayout::Sidebar);
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(h.editor.session.course.player.layout, PlayerLayout::Classic);
}

#[test]
fn course_menu_more_row_dispatches_slide_update_hide_from_menu() {
    let mut h = tall();
    only_section(&mut h, Section::CourseMenu);
    let first = &h.editor.session.course.scenes[0].slides[0];
    let title = first.title.clone();
    let before = first.hide_from_menu;
    let hint = h
        .find_text("Checked slides appear in the player menu.")
        .expect("menu hint");
    let rect = properties_rect(&h);
    let pos = h
        .find_texts(&title)
        .into_iter()
        .find(|p| rect.contains(*p) && p.y > hint.y)
        .expect("slide checkbox in Menu");
    h.click_at(pos);
    frames(&mut h, 2);
    assert_ne!(
        h.editor.session.course.scenes[0].slides[0].hide_from_menu,
        before
    );
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(
        h.editor.session.course.scenes[0].slides[0].hide_from_menu,
        before
    );
}

#[test]
fn player_colours_chrome_mode_dispatches_course_set_theme() {
    let mut h = tall();
    only_section(&mut h, Section::CoursePlayerColours);
    let before = h.editor.session.course.theme.player.mode;
    let (target, label) = match before {
        ChromeMode::Dark => (ChromeMode::Light, "Light"),
        ChromeMode::Light => (ChromeMode::Dark, "Dark"),
    };
    let rect = properties_rect(&h);
    let pos = h.find_text_in(label, rect).expect("chrome mode preset");
    h.click_at(pos);
    frames(&mut h, 2);
    assert_eq!(h.editor.session.course.theme.player.mode, target);
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(h.editor.session.course.theme.player.mode, before);
}

#[test]
fn player_colours_preset_click_with_focused_colour_field() {
    let mut h = tall();
    h.editor.run(
        "course.set_theme",
        serde_json::json!({ "player_mode": "dark" }),
    );
    only_section(&mut h, Section::CoursePlayerColours);
    let rect = properties_rect(&h);
    // Focus the Bar fill text field first, then click the Light preset.
    let bar_hex = h.editor.session.course.theme.player.bar.0.clone();
    let bar_pos = h.find_text_in(&bar_hex, rect).expect("Bar fill hex input");
    h.click_at(bar_pos);
    frames(&mut h, 1);
    let light = h.find_text_in("Light", rect).expect("Light preset");
    h.click_at(light);
    frames(&mut h, 2);
    let player = &h.editor.session.course.theme.player;
    assert_eq!(player.mode, ChromeMode::Light);
    assert_eq!(player.bar.0, LIGHT_BAR_COLOR);
    assert_eq!(player.bar_text.0, LIGHT_BAR_TEXT_COLOR);
}

#[test]
fn player_colours_captions_are_more_rows() {
    let mut h = tall();
    only_section(&mut h, Section::CoursePlayerColours);
    assert!(
        h.find_text("Caption font").is_some(),
        "captions under More…"
    );
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::CoursePlayerColours, false);
    frames(&mut h, 2);
    assert!(
        h.find_text("Caption font").is_none(),
        "captions only under More…"
    );
}

#[test]
fn course_theme_reset_asks_first_and_leaving_the_tab_clears_it() {
    let mut h = tall();
    only_section(&mut h, Section::CourseTheme);
    let rect = properties_rect(&h);
    let reset = h
        .find_text_in("Reset to defaults", rect)
        .expect("Reset to defaults");
    h.click_at(reset);
    frames(&mut h, 2);
    assert!(h.editor.ui.theme_dialog.confirm_reset);
    assert!(h.find_text("Reset theme").is_some(), "confirm modal shown");

    // Switching to another tab clears the pending confirmation.
    dock::request_properties_tab(&mut h.editor, PropertiesTab::Slide);
    frames(&mut h, 3);
    assert!(!h.editor.ui.theme_dialog.confirm_reset);
    dock::request_properties_tab(&mut h.editor, PropertiesTab::Course);
    frames(&mut h, 3);
    assert!(h.find_text("Reset theme").is_none(), "no stale modal");

    // Confirming resets the theme in one undo step.
    h.editor
        .run("course.set_theme", serde_json::json!({ "font": "Georgia" }));
    frames(&mut h, 2);
    let reset = h
        .find_text_in("Reset to defaults", rect)
        .expect("Reset to defaults");
    h.click_at(reset);
    frames(&mut h, 2);
    let yes = h.find_text_last("Reset").expect("Reset in the modal");
    h.click_at(yes);
    frames(&mut h, 2);
    assert_ne!(h.editor.session.course.theme.font, "Georgia");
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(h.editor.session.course.theme.font, "Georgia");
}

#[test]
fn closing_properties_clears_a_pending_theme_reset() {
    let mut h = tall();
    only_section(&mut h, Section::CourseTheme);
    let rect = properties_rect(&h);
    let reset = h
        .find_text_in("Reset to defaults", rect)
        .expect("Reset to defaults");
    h.click_at(reset);
    frames(&mut h, 2);
    assert!(h.editor.ui.theme_dialog.confirm_reset);

    crate::panels::close(&mut h.editor, Panel::Properties);
    assert!(!h.editor.ui.theme_dialog.confirm_reset, "cleared on close");
    frames(&mut h, 2);
    crate::panels::open_at(&mut h.editor, Panel::Properties, Some(Section::CourseTheme));
    frames(&mut h, 3);
    assert!(!h.editor.ui.theme_dialog.confirm_reset);
    assert!(h.find_text("Reset theme").is_none(), "no stale modal");
}

#[test]
fn with_docking_off_a_collapsed_properties_clears_a_pending_theme_reset() {
    let mut h = tall();
    h.editor.ui.dock.enabled = false;
    dock::request_properties_tab(&mut h.editor, PropertiesTab::Course);
    frames(&mut h, 2);
    h.editor.ui.theme_dialog.confirm_reset = true;
    frames(&mut h, 1);
    assert!(h.editor.ui.theme_dialog.confirm_reset, "kept while shown");
    assert!(crate::properties::course_tab_shown(&h.editor));
    dock::set_edge_collapsed(&mut h.editor, dock::CollapseEdge::Right, true);
    assert!(!crate::properties::course_tab_shown(&h.editor));
    frames(&mut h, 2);
    assert!(!h.editor.ui.theme_dialog.confirm_reset);
}

#[test]
fn course_theme_fonts_button_opens_the_theme_fonts_window() {
    let mut h = tall();
    only_section(&mut h, Section::CourseTheme);
    let rect = properties_rect(&h);
    let button = h.find_text_in("Theme fonts…", rect).expect("Theme fonts…");
    h.click_at(button);
    frames(&mut h, 2);
    assert!(h.editor.ui.theme_dialog.fonts_open);
    assert!(h.find_text("Create New Theme Fonts").is_some());
}

#[test]
fn labels_reset_and_resource_remove_stay_reachable() {
    for size in [(1280.0, 900.0), (1024.0, 600.0)] {
        let mut h = harness_sized(size);
        for (cmd, params) in [
            (
                "resource.add",
                serde_json::json!({
                    "title": "Guide",
                    "target": { "kind": "url", "url": "https://a.co" }
                }),
            ),
            (
                "glossary.add",
                serde_json::json!({ "term": "SCORM", "definition": "Packaging standard" }),
            ),
            (
                "course.set_strings",
                serde_json::json!({ "strings": { "play": "Start now" } }),
            ),
        ] {
            assert!(h.editor.run(cmd, params).is_some());
        }

        only_section(&mut h, Section::CourseLabels);
        let reset = h
            .scroll_right_panel_to("Reset")
            .expect("Reset in Text labels");
        h.click_at(reset);
        frames(&mut h, 2);
        assert!(
            !h.editor.session.course.strings.contains_key("play"),
            "Reset clears the play override at {size:?}"
        );

        only_section(&mut h, Section::CourseResources);
        let remove = h.scroll_right_panel_to("✕").expect("Remove in Resources");
        h.click_at(remove);
        frames(&mut h, 2);
        assert!(
            h.editor.session.course.resources.is_empty(),
            "✕ removes the resource at {size:?}"
        );

        only_section(&mut h, Section::CourseGlossary);
        assert!(
            h.scroll_right_panel_to("✕").is_some(),
            "glossary rows reachable at {size:?}"
        );
    }
}

// --- Live preview -------------------------------------------------------------------

#[test]
fn live_preview_reflects_chrome_and_labels() {
    let mut h = tall();
    only_section(&mut h, Section::CoursePlayerFeatures);
    h.editor.run(
        "course.set_strings",
        serde_json::json!({ "strings": { "nextSlide": "Continue →" } }),
    );
    frames(&mut h, 2);
    assert!(
        h.find_text("Continue →").is_some(),
        "live preview renders the nextSlide label"
    );
    for mode in [ChromeMode::Dark, ChromeMode::Light] {
        h.editor.run(
            "course.set_theme",
            serde_json::json!({ "player_mode": mode }),
        );
        for layout in [PlayerLayout::Classic, PlayerLayout::Sidebar] {
            h.editor.run(
                "course.set_player",
                serde_json::json!({ "layout": layout, "show_bar": true }),
            );
            frames(&mut h, 1);
            assert!(h.find_text("Live preview").is_some());
        }
    }
}

#[test]
fn live_preview_strings_captions_and_long_notes() {
    let mut h = tall();
    h.editor.run(
        "course.set_strings",
        serde_json::json!({
            "strings": {
                "tabTranscript": "Audio notes",
                "startCourse": "Begin course",
                "transcriptEmpty": "Nothing written yet."
            }
        }),
    );
    h.editor.run(
        "course.set_player",
        serde_json::json!({ "cover": "media/cover.png" }),
    );
    only_section(&mut h, Section::CoursePlayerFeatures);
    h.editor.ui.player_preview.preview_drawer = PreviewDrawerTab::Notes;
    frames(&mut h, 2);
    assert!(h.find_text("Audio notes").is_some(), "tabTranscript string");
    assert!(
        h.find_text("Nothing written yet.").is_some(),
        "transcriptEmpty string"
    );

    h.editor.ui.player_preview.preview_cover = true;
    frames(&mut h, 1);
    assert!(h.find_text("Begin course").is_some(), "startCourse string");

    // Caption position Top vs Bottom moves the caption box above or below the slide title.
    h.editor.ui.player_preview.preview_cover = false;
    let slide_title = h.editor.session.course.scenes[0].slides[0].title.clone();
    let rect = properties_rect(&h);
    let preview_title = |h: &mut TestHarness| {
        h.find_texts(&slide_title)
            .into_iter()
            .filter(|p| rect.contains(*p))
            .min_by(|a, b| a.y.total_cmp(&b.y))
            .expect("slide title in preview")
    };
    h.editor.run(
        "course.set_player",
        serde_json::json!({
            "show_captions": true,
            "caption_style": { "position": "top", "background_opacity": 0 }
        }),
    );
    frames(&mut h, 1);
    let cap = h
        .find_text("Sample closed caption text")
        .expect("caption box");
    assert!(
        cap.y < preview_title(&mut h).y,
        "Top caption above the title"
    );
    h.editor.run(
        "course.set_player",
        serde_json::json!({ "caption_style": { "position": "bottom" } }),
    );
    frames(&mut h, 1);
    let cap = h
        .find_text("Sample closed caption text")
        .expect("caption box");
    assert!(
        cap.y > preview_title(&mut h).y,
        "Bottom caption below the title"
    );

    // Long notes do not push the preview bar out of the panel.
    let slide_id = h.editor.session.course.scenes[0].slides[0].id.clone();
    let long_notes = "Paragraph of slide notes explaining the concept in detail.\n\n".repeat(12);
    h.editor.run(
        "slide.update",
        serde_json::json!({ "slide": slide_id, "notes": long_notes }),
    );
    h.editor.ui.player_preview.preview_drawer = PreviewDrawerTab::Notes;
    frames(&mut h, 2);
    let (next, clip) = h
        .find_text_clipped("Next slide")
        .expect("preview bar Next slide label");
    assert!(clip.contains(next) && rect.contains(next));
}

#[test]
fn course_tab_draws_strings_through_tl() {
    let mut h = tall();
    h.editor.set_language("pseudo");
    open_every_course_section(&mut h);
    for text in [
        "Live preview",
        "Start screen",
        "Player bar",
        "Show navigation (Previous / Next buttons)",
        "Checked slides appear in the player menu.",
        "Chrome mode",
        "Dark",
        "Light",
        "Bar fill",
        "Box opacity",
        "Save Player…",
        "Import Player…",
        "Cover image",
        "Theme fonts…",
        "Player features",
        "Player colours and effects",
    ] {
        assert!(
            h.find_text(&format!("⟦{text}⟧")).is_some(),
            "{text:?} not drawn through tl! in Properties › Course"
        );
        assert!(
            h.find_text(text).is_none(),
            "{text:?} drawn without tl! in Properties › Course"
        );
    }
    h.editor.set_language("en");
}

#[test]
fn course_sections_lay_out_cleanly_on_laptop_sizes() {
    for size in [(1280.0, 900.0), (1024.0, 600.0)] {
        let mut h = harness_sized(size);
        assert!(
            h.editor
                .run(
                    "resource.add",
                    serde_json::json!({
                        "title": "Guide",
                        "target": { "kind": "url", "url": "https://a.co" }
                    }),
                )
                .is_some()
        );
        for section in COURSE_SECTIONS {
            only_section(&mut h, section);
            let report = h.layout_report(1);
            assert!(
                report.findings.is_empty(),
                "layout findings in {section:?} at {size:?}: {:?}",
                report.findings
            );
        }
    }
}
