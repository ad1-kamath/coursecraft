//! Checks on the ribbon spec, and the ribbon drawn in the editor
//! (docs/ui/implementation.md § 5).

use std::collections::HashSet;

use super::spec::{self, Action, Kind, Menu, TABS};
use crate::test_harness::TestHarness;
use coursecraft_course::Course;

const HELLO_COURSE: &str = include_str!("../../../../examples/hello-course/course.json");

fn harness_with_ribbon() -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.idle_frame();
    h
}

#[test]
fn every_command_exists_in_the_engine_registry() {
    for item in spec::all_items() {
        if let Action::Command(id) = item.action {
            assert!(
                coursecraft_engine::registry().iter().any(|c| c.id == id),
                "{}: unknown command {id}",
                item.id
            );
        }
    }
}

#[test]
fn disabled_controls_say_why() {
    for item in spec::all_items() {
        if let Action::NotYet(reason) | Action::NotPlanned(reason) = item.action {
            assert!(!reason.trim().is_empty(), "{} has no reason", item.id);
        }
        assert!(!item.label.trim().is_empty(), "{} has no label", item.id);
    }
}

#[test]
fn item_ids_are_unique_within_each_variant() {
    // Shared groups (Publish) appear in both Home variants by design.
    for tab in TABS {
        for groups in [Some(tab.groups), tab.map_groups].into_iter().flatten() {
            let mut seen = HashSet::new();
            for item in groups.iter().flat_map(|g| g.items.iter()) {
                assert!(
                    seen.insert(item.id),
                    "{}: duplicate item id {}",
                    tab.id,
                    item.id
                );
                if let Menu::Items(entries) = item.menu {
                    for entry in entries {
                        assert!(
                            seen.insert(entry.id),
                            "{}: duplicate item id {}",
                            tab.id,
                            entry.id
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn only_split_controls_have_menus() {
    for item in spec::all_items() {
        let has_menu = !matches!(item.menu, Menu::None);
        if has_menu {
            assert!(item.kind.is_split(), "{} has a menu but no ▾", item.id);
        }
        if let Menu::Items(entries) = item.menu {
            assert!(!entries.is_empty(), "{} has an empty menu", item.id);
        }
    }
}

#[test]
fn tab_strip_matches_the_documented_order() {
    let ids: Vec<&str> = TABS.iter().map(|t| t.id).collect();
    assert_eq!(
        ids,
        [
            "home",
            "insert",
            "slides",
            "design",
            "transitions",
            "animations",
            "view",
            "ai",
            "help"
        ],
        "docs/ui/ribbon.md › Tab strip"
    );
}

#[test]
fn preview_and_publish_are_in_the_strip_and_in_no_tab() {
    // They were a group at the end of most tabs; the strip shows them on every tab instead.
    let every_tab = TABS
        .iter()
        .chain(spec::CONTEXT_TABS.iter().map(|c| &c.tab))
        .chain([&spec::MASTER_TAB, &spec::FEEDBACK_TAB]);
    for tab in every_tab {
        for groups in [Some(tab.groups), tab.map_groups].into_iter().flatten() {
            for item in groups.iter().flat_map(|g| g.items) {
                assert!(
                    !matches!(
                        item.action,
                        Action::Ui(spec::UiAction::Preview | spec::UiAction::Publish)
                    ),
                    "{}: {} repeats the strip",
                    tab.id,
                    item.id
                );
            }
        }
    }
    // Player stays on Home, in both variants, and on Design.
    let has_player = |groups: &[spec::Group]| groups.iter().any(|g| g.label == "Player");
    let home = spec::tab("home").expect("home tab");
    assert!(has_player(home.groups) && home.map_groups.is_some_and(has_player));
    assert!(has_player(spec::tab("design").expect("design").groups));
}

#[test]
fn combo_fields_have_a_width() {
    for item in spec::all_items() {
        if let Kind::Combo { width } = item.kind {
            assert!(width >= 40.0, "{} is too narrow", item.id);
        }
    }
}

#[test]
fn ribbon_and_docking_are_the_default() {
    let editor = crate::Editor::new(Course::from_json(HELLO_COURSE).expect("parses"));
    assert!(editor.ui.ribbon.visible);
    assert!(editor.ui.dock.enabled);
    let prefs = crate::dock::LayoutPrefs::default();
    assert!(prefs.ribbon && prefs.docked && prefs.workspace.is_none());
}

#[test]
fn ribbon_follows_its_setting() {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.idle_frame();
    assert!(h.find_text("Clipboard").is_none());
    h.editor.ui.ribbon.visible = true;
    assert!(h.find_text("Clipboard").is_some());
}

#[test]
fn home_draws_its_groups_and_tab_strip() {
    let mut h = harness_with_ribbon();
    for text in [
        "File",
        "Home",
        "Insert",
        "Help",
        "Clipboard",
        "Slide",
        "AI",
        "Font",
        "Paragraph",
        "Drawing",
        "Player",
        "Preview",
        "Publish",
        "New\nSlide",
        "Format Painter",
    ] {
        assert!(h.find_text(text).is_some(), "{text:?} is not drawn");
    }
}

#[test]
fn disabled_control_explains_and_does_nothing() {
    // Controls of missing features aren't drawn any more; one that lacks a selection is.
    let mut h = harness_with_ribbon();
    let pos = h.find_text("Shape Fill").expect("Shape Fill");
    let tip = h.probe_tooltip(pos).unwrap_or_default();
    assert!(tip.contains("Select"), "tooltip was {tip:?}");
    let before = h.editor.session.course.clone();
    h.click_at(pos);
    h.idle_frame();
    assert_eq!(h.editor.session.course, before, "a disabled control ran");
}

#[test]
fn new_slide_adds_a_slide() {
    let mut h = harness_with_ribbon();
    let before = h.editor.session.course.slides().count();
    let pos = h.find_text("New\nSlide").expect("New Slide");
    // Click the top (icon) half of the split button to run the main action.
    h.click_at(egui::pos2(pos.x, pos.y - 26.0));
    h.idle_frame();
    assert_eq!(h.editor.session.course.slides().count(), before + 1);
}

#[test]
fn course_map_shows_the_map_variant_of_home() {
    let mut h = harness_with_ribbon();
    h.editor.ui.story_view = true;
    assert!(h.find_text("New\nScene").is_some());
    assert!(h.find_text("Paragraph").is_none());
}

#[test]
fn slide_tabs_are_disabled_in_the_course_map() {
    let mut h = harness_with_ribbon();
    h.editor.ui.story_view = true;
    let blocked = super::availability(
        &h.editor,
        Action::Ui(spec::UiAction::Preview),
        Some("Open a slide first"),
    );
    assert_eq!(blocked, Err("Open a slide first".to_owned()));
}

#[test]
fn start_section_toggle_makes_the_selected_slide_the_scene_start() {
    let mut h = harness_with_ribbon();
    h.editor.selection.slide = "s-intro".to_owned();
    h.editor.ui.story_view = true;
    h.editor.ui.ribbon.tab = "home";
    h.idle_frame();
    // The first slide is the effective scene start by default, so the
    // toggle shows pressed for it.
    assert!(super::ui_selected(&h.editor, spec::UiAction::StartSection));
    assert_eq!(
        super::availability(&h.editor, Action::Ui(spec::UiAction::StartSection), None),
        Ok(())
    );

    h.editor.selection.slide = "s-tabs".to_owned();
    h.idle_frame();
    assert!(!super::ui_selected(&h.editor, spec::UiAction::StartSection));

    let ribbon = h.editor.ui.ribbon.rect;
    let pos = h
        .find_text_in("Start\nSection", ribbon)
        .or_else(|| h.find_text_in("Start Section", ribbon))
        .expect("Start Section in the Course Map ribbon");
    h.click_at(pos);
    h.idle_frame();

    assert_eq!(
        h.editor.session.course.scenes[0].start_slide.as_deref(),
        Some("s-tabs")
    );
    assert!(super::ui_selected(&h.editor, spec::UiAction::StartSection));
}

#[test]
fn hide_background_graphics_toggle_needs_a_master_and_flips_the_slide_flag() {
    for id in ["design.hide_background", "master.hide_background"] {
        let item = spec::all_items()
            .find(|item| item.id == id)
            .unwrap_or_else(|| panic!("{id} in the spec"));
        assert_eq!(
            item.action,
            Action::Ui(spec::UiAction::HideMasterGraphics),
            "{id} is wired"
        );
    }

    let mut h = harness_with_ribbon();
    h.editor.selection.slide = "s-intro".to_owned();
    // The hello course has no masters: disabled with the reason, not selected.
    assert_eq!(
        super::availability(
            &h.editor,
            Action::Ui(spec::UiAction::HideMasterGraphics),
            None,
        ),
        Err("This slide has no master".to_owned())
    );
    assert!(!super::ui_selected(
        &h.editor,
        spec::UiAction::HideMasterGraphics
    ));

    let master = h
        .editor
        .run("master.add", serde_json::json!({ "title": "Brand" }))
        .expect("master added")["id"]
        .as_str()
        .expect("master id")
        .to_owned();
    h.editor.run(
        "slide.set_master",
        serde_json::json!({ "slides": ["s-intro"], "master": master }),
    );
    assert_eq!(
        super::availability(
            &h.editor,
            Action::Ui(spec::UiAction::HideMasterGraphics),
            None,
        ),
        Ok(())
    );

    let mut requests = Vec::new();
    super::dispatch_action(
        &mut h.editor,
        Action::Ui(spec::UiAction::HideMasterGraphics),
        &h.ctx,
        &mut requests,
    );
    h.idle_frame();
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    assert!(slide.hide_master_graphics);
    assert!(super::ui_selected(
        &h.editor,
        spec::UiAction::HideMasterGraphics
    ));

    // Properties › Slide › Background › More… carries the same choice as a checkbox.
    h.editor.ui.properties_tab = crate::PropertiesTab::Slide;
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(crate::panels::Section::SlideBackground, true);
    h.idle_frame();
    assert!(
        h.scroll_right_panel_to("Hide background graphics")
            .is_some(),
        "Slide Properties has the Hide background graphics checkbox"
    );
}

#[test]
fn start_section_toggle_on_the_effective_start_slide_is_a_no_op() {
    // The first slide is already the scene start (no start_slide stored),
    // so clicking the pressed toggle must not dirty the course or push an
    // undo step.
    let mut h = harness_with_ribbon();
    h.editor.selection.slide = "s-intro".to_owned();
    h.editor.ui.story_view = true;
    h.editor.ui.ribbon.tab = "home";
    h.idle_frame();
    assert!(super::ui_selected(&h.editor, spec::UiAction::StartSection));
    let revision = h.editor.session.revision;
    let before = h.editor.session.course.clone();

    let ribbon = h.editor.ui.ribbon.rect;
    let pos = h
        .find_text_in("Start\nSection", ribbon)
        .or_else(|| h.find_text_in("Start Section", ribbon))
        .expect("Start Section in the Course Map ribbon");
    h.click_at(pos);
    h.idle_frame();

    assert_eq!(h.editor.session.course.scenes[0].start_slide, None);
    assert_eq!(h.editor.session.revision, revision, "no phantom undo step");
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn hide_master_graphics_selected_state_needs_an_existing_master() {
    // A stale `hide_master_graphics: true` on a slide with no master (for
    // example imported that way) must not draw the disabled toggle pressed.
    let mut h = harness_with_ribbon();
    h.editor.selection.slide = "s-intro".to_owned();
    h.editor
        .session
        .course
        .slide_mut("s-intro")
        .expect("s-intro")
        .hide_master_graphics = true;
    assert_eq!(
        super::availability(
            &h.editor,
            Action::Ui(spec::UiAction::HideMasterGraphics),
            None,
        ),
        Err("This slide has no master".to_owned())
    );
    assert!(!super::ui_selected(
        &h.editor,
        spec::UiAction::HideMasterGraphics
    ));
}

#[test]
fn every_main_tab_is_built() {
    for tab in TABS {
        assert!(!tab.groups.is_empty(), "{} has no groups", tab.id);
    }
}

#[test]
fn design_tab_opens_the_slide_size_dialog() {
    let mut h = harness_with_ribbon();
    let pos = h.find_text("Design").expect("Design tab");
    h.click_at(pos);
    h.idle_frame();
    assert_eq!(h.editor.ui.ribbon.tab, "design");
    let pos = h
        .find_text("Slide\nSize")
        .or_else(|| h.find_text("Slide Size"));
    h.click_at(pos.expect("Slide Size"));
    h.idle_frame();
    assert!(h.editor.ui.slide_size_dialog.open);
}

#[test]
fn help_tab_opens_the_shortcuts_sheet() {
    let mut h = harness_with_ribbon();
    h.editor.ui.ribbon.tab = "help";
    h.idle_frame();
    let pos = h
        .find_text("Keyboard\nShortcuts")
        .expect("Keyboard Shortcuts");
    h.click_at(pos);
    h.idle_frame();
    assert!(h.editor.ui.show_shortcuts_dialog);
}

#[test]
fn add_motion_path_needs_an_object() {
    let h = harness_with_ribbon();
    let state = super::availability(&h.editor, Action::Ui(spec::UiAction::AddMotionPath), None);
    assert_eq!(state, Err("Select an object first".to_owned()));
}

/// A master with a `title` object and `s-intro` using it (with its own
/// background override), selected in the Course Map.
fn harness_with_resettable_slide() -> TestHarness {
    let mut h = harness_with_ribbon();
    let master = h
        .editor
        .run("master.add", serde_json::json!({ "title": "Brand" }))
        .expect("master.add")["id"]
        .as_str()
        .expect("master id")
        .to_owned();
    h.editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": master, "id": "title",
                "kind": { "type": "text", "text": "Master placeholder",
                          "style": { "size": 32 } },
                "frame": { "x": 40, "y": 30, "w": 500, "h": 80 }
            }),
        )
        .expect("master object");
    h.editor
        .run(
            "slide.set_master",
            serde_json::json!({ "slides": ["s-intro"], "master": master }),
        )
        .expect("set_master");
    h.editor
        .run(
            "slide.set_background",
            serde_json::json!({ "slide": "s-intro", "background": "#ABCDEF" }),
        )
        .expect("set_background");
    h.editor.selection.slide = "s-intro".to_owned();
    h.editor.ui.story_view = true;
    h.editor.ui.ribbon.tab = "home";
    h.idle_frame();
    h
}

#[test]
fn reset_button_in_course_map_restores_the_slide_to_its_master() {
    let mut h = harness_with_resettable_slide();
    let state = super::availability(
        &h.editor,
        Action::Ui(spec::UiAction::ResetSlideToMaster),
        None,
    );
    assert_eq!(state, Ok(()));

    let ribbon = h.editor.ui.ribbon.rect;
    let pos = h
        .find_text_in("Reset", ribbon)
        .expect("Reset in the Course Map ribbon");
    h.click_at(pos);
    h.idle_frame();

    let slide = h.editor.session.course.slide("s-intro").expect("s-intro");
    assert_eq!(slide.background, None, "background override cleared");
    let (title, _) = slide.object("title").expect("title object");
    assert_eq!(
        title.frame,
        coursecraft_course::Rect {
            x: 40.0,
            y: 30.0,
            w: 500.0,
            h: 80.0
        },
        "master frame restored"
    );
    match &title.kind {
        coursecraft_course::ObjectKind::Text { text, style, .. } => {
            assert_eq!(text, "Workplace Safety Basics", "slide text kept");
            assert_eq!(style.size, 32.0, "master formatting restored");
        }
        other => panic!("title is not text: {other:?}"),
    }
}

#[test]
fn reset_button_without_a_master_is_disabled_with_a_reason() {
    let mut h = harness_with_ribbon();
    h.editor
        .run(
            "slide.set_background",
            serde_json::json!({ "slide": "s-intro", "background": "#ABCDEF" }),
        )
        .expect("set_background");
    h.editor.selection.slide = "s-intro".to_owned();
    h.editor.ui.story_view = true;
    h.editor.ui.ribbon.tab = "home";
    h.idle_frame();

    let state = super::availability(
        &h.editor,
        Action::Ui(spec::UiAction::ResetSlideToMaster),
        None,
    );
    assert_eq!(state, Err("This slide has no master".to_owned()));

    let ribbon = h.editor.ui.ribbon.rect;
    let pos = h
        .find_text_in("Reset", ribbon)
        .expect("Reset in the Course Map ribbon");
    let before = h.editor.session.course.clone();
    h.click_at(pos);
    h.idle_frame();
    assert_eq!(h.editor.session.course, before, "a disabled Reset ran");
}

#[test]
fn double_clicking_the_open_tab_collapses_the_ribbon() {
    let mut h = harness_with_ribbon();
    let pos = h.find_text("Home").expect("Home tab");
    h.double_click_at(pos);
    h.idle_frame();
    assert!(h.editor.ui.ribbon.collapsed);
    assert!(h.find_text("Clipboard").is_none());
}

#[test]
fn ribbon_strings_go_through_tl() {
    let mut h = harness_with_ribbon();
    h.editor.set_language("pseudo");
    for text in [
        "Home",
        "Clipboard",
        "New\nSlide",
        "Paragraph",
        "Format Painter",
    ] {
        assert!(
            h.find_text(&format!("⟦{text}⟧")).is_some(),
            "{text:?} is not drawn through tl!"
        );
        assert!(h.find_text(text).is_none(), "{text:?} is drawn without tl!");
    }
}

fn has_action(action: spec::UiAction) -> bool {
    spec::all_items().any(|i| i.action == Action::Ui(action))
}

#[test]
fn every_insert_menu_command_has_a_ribbon_home() {
    // The menu bar's Insert menu is hidden while the ribbon is on.
    use spec::UiAction as U;
    for cmd in coursecraft_engine::registry() {
        if !cmd.menu.starts_with("Insert/") {
            continue;
        }
        let home = match cmd.id {
            "slide.add" => U::NewSlide,
            "scene.add" => U::NewScene,
            "layer.add" => U::SlideLayer,
            "course.import_outline" => U::ImportOutline,
            "trigger.add" => U::Trigger,
            "question.insert" => U::Question,
            "results.insert" => U::ResultsSlide,
            "certificate.insert" => U::Certificate,
            other => panic!("{other} ({}) has no ribbon home", cmd.menu),
        };
        assert!(has_action(home), "{} is not on the ribbon", cmd.id);
    }
}

#[test]
fn every_flat_toolbar_and_insert_menu_extra_has_a_ribbon_home() {
    use spec::UiAction as U;
    for action in [
        // Toolbar
        U::NewSlide,
        U::NewScene,
        U::SlideLayer,
        U::Preview,
        U::Publish,
        U::CourseMap,
        U::FormatPainter,
        U::TextBox,
        U::Shape,
        U::Picture,
        U::Video,
        U::Audio,
        U::Lottie,
        U::RecordNarration,
        U::Button,
        U::Question,
        U::Trigger,
        // Insert menu extras
        U::Table,
        U::InputText,
        U::InputCheckbox,
        U::InputRadio,
        U::Slider,
        U::Dial,
        U::Interaction,
        U::WebObject,
        U::NarrationFromText,
        U::ImportDocument,
    ] {
        assert!(has_action(action), "{action:?} has no ribbon home");
    }
}

#[test]
fn insert_tab_draws_and_places_a_text_box() {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (2600.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.idle_frame();
    let pos = h.find_text("Insert").expect("Insert tab");
    h.click_at(pos);
    h.idle_frame();
    for text in ["Media", "Text", "Interactive Objects", "Text Box"] {
        assert!(h.find_text(text).is_some(), "{text:?} is not drawn");
    }
    let pos = h.find_text("Text Box").expect("Text Box");
    h.click_at(pos);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.placement_tool,
        Some(crate::PlacementTool::TextBox)
    );
}

#[test]
fn view_tab_switches_to_the_course_map_and_back() {
    let mut h = harness_with_ribbon();
    h.editor.ui.ribbon.tab = "view";
    h.idle_frame();
    let pos = h.find_text("Course\nMap").expect("Course Map");
    h.click_at(pos);
    h.idle_frame();
    assert!(h.editor.ui.story_view);
    h.editor.ui.ribbon.tab = "view";
    h.idle_frame();
    let pos = h.find_text("Slide").expect("Slide view");
    h.click_at(pos);
    h.idle_frame();
    assert!(!h.editor.ui.story_view);
}

#[test]
fn view_tab_toggles_the_grid_through_the_command() {
    let mut h = harness_with_ribbon();
    h.editor.ui.ribbon.tab = "view";
    h.idle_frame();
    let before = h.editor.session.course.editor.show_grid;
    let pos = h.find_text("Grid").expect("Grid");
    h.click_at(pos);
    h.idle_frame();
    assert_eq!(h.editor.session.course.editor.show_grid, !before);
}

#[test]
fn the_ribbon_replaces_the_toolbar_and_the_insert_menu() {
    let mut h = harness_with_ribbon();
    for _ in 0..2 {
        h.idle_frame();
    }
    // The toolbar's "New slide" and the inspector switch are gone; the
    // inspector draws its own tabs.
    assert!(h.find_text("New slide").is_none());
    assert!(h.find_text("Animations").is_some(), "Properties tabs");
    h.editor.ui.ribbon.visible = false;
    h.idle_frame();
    assert!(
        h.find_text("New slide").is_some(),
        "the old toolbar comes back"
    );
}

#[test]
fn properties_tabs_switch_the_inspector() {
    let mut h = harness_with_ribbon();
    let pos = h
        .find_text_last("Animations")
        .expect("Animations inspector tab");
    h.click_at(pos);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.properties_tab,
        crate::properties::PropertiesTab::Animations
    );
}

#[test]
fn quick_access_undo_reverts_the_last_change() {
    let mut h = harness_with_ribbon();
    let before = h.editor.session.course.slides().count();
    crate::toolbar::add_new_slide(&mut h.editor);
    h.idle_frame();
    assert_eq!(h.editor.session.course.slides().count(), before + 1);
    let undo = h
        .last_widgets
        .iter()
        .find(|w| {
            w.label
                .as_deref()
                .is_some_and(|l| l.starts_with("Undo") && !l.starts_with("Undo History"))
                && !w.disabled
        })
        .map(|w| w.bounds)
        .expect("Undo in the quick access toolbar");
    h.click_at(undo.center());
    h.idle_frame();
    assert_eq!(h.editor.session.course.slides().count(), before);
}

#[test]
fn groups_that_do_not_fit_shrink_to_one_button() {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (1000.0, 800.0));
    h.editor.ui.ribbon.visible = true;
    // Insert fits here since it got its More menus; Home doesn't.
    h.editor.ui.ribbon.tab = "home";
    for _ in 0..3 {
        h.idle_frame();
    }
    let tab = spec::tab("home").expect("home");
    let visible: Vec<&'static spec::Group> = tab
        .groups
        .iter()
        .filter(|g| g.has_visible_items())
        .collect();
    let shrunk = super::shrunk_groups(&h.editor.ui.ribbon, &visible, 1000.0 - 30.0);
    assert!(shrunk.iter().any(|s| *s), "something shrinks at 1000 px");
    assert!(!shrunk[0], "the leftmost group stays whole");
    let wide = super::shrunk_groups(&h.editor.ui.ribbon, &visible, 5000.0);
    assert!(wide.iter().all(|s| !*s));
}

#[test]
fn ai_controls_live_on_their_own_tab() {
    let ai = spec::tab("ai").expect("ai tab");
    let ids: Vec<&str> = ai.groups.iter().map(|g| g.id).collect();
    assert_eq!(
        ids,
        [
            "ai.write",
            "ai.media",
            "ai.captions",
            "ai.assess",
            "ai.agents"
        ]
    );
    for id in ["home", "help"] {
        let tab = spec::tab(id).expect("tab");
        for groups in [Some(tab.groups), tab.map_groups].into_iter().flatten() {
            assert!(
                groups.iter().all(|g| !g.label.contains("AI")),
                "{id} still has an AI group"
            );
        }
    }
}

#[test]
fn renamed_coursecraft_labels_replace_coined_terms() {
    let labels: HashSet<&str> = spec::all_items().map(|i| i.label).collect();
    for expected in [
        "On Click",
        "Feedback Layouts",
        "Camera Zoom",
        "Start Section",
        "Focus Order",
        "Scrolling Panel",
        "Preserve",
    ] {
        assert!(
            labels.contains(expected),
            "missing expected label {expected:?}"
        );
    }
    for removed in [
        "When Clicked Action",
        "Feedback Master",
        "Zoom Region",
        "Button Set",
        "Starting Scene",
        "Index",
    ] {
        assert!(
            !labels.contains(removed),
            "coined/removed label {removed:?} still in spec"
        );
    }
    assert!(
        spec::all_items().all(|i| i.id != "map.index"),
        "removed placeholder map.index still in spec"
    );
}

#[test]
fn not_planned_controls_stay_in_spec_but_are_never_rendered_or_focusable() {
    // 1. The spec still retains the NotPlanned entries for possible future use.
    let not_planned: Vec<&'static spec::Item> = spec::all_items()
        .filter(|i| matches!(i.action, Action::NotPlanned(_)))
        .collect();
    let np_ids: HashSet<&str> = not_planned.iter().map(|i| i.id).collect();
    for expected in [
        "map.record_screen",
        "insert.characters",
        "insert.photos",
        "insert.illustrations",
        "insert.videos",
        "insert.image_360",
    ] {
        assert!(
            np_ids.contains(expected),
            "spec must still keep NotPlanned entry {expected}"
        );
    }
    let np_labels: Vec<&str> = not_planned.iter().map(|i| i.label).collect();

    // 2. Render every main tab (including Home's Course Map variant) and every
    //    contextual/master tab at wide width so no group shrinks, and verify no
    //    NotPlanned control is painted or present in the widget/accessibility tree.
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (2600.0, 900.0));
    h.editor.ui.ribbon.visible = true;

    let assert_no_not_planned = |h: &mut TestHarness, label: &str| {
        let ribbon = h.editor.ui.ribbon.rect;
        for np in &np_labels {
            let wrapped = np.replace(' ', "\n");
            assert!(
                h.find_text_in(np, ribbon).is_none() && h.find_text_in(&wrapped, ribbon).is_none(),
                "{label}: NotPlanned control {np:?} must not be painted"
            );
            assert!(
                !h.last_widgets.iter().any(|w| {
                    w.label
                        .as_deref()
                        .is_some_and(|l| l == *np || l == wrapped || l.contains("Not planned"))
                }),
                "{label}: NotPlanned control {np:?} must not exist in widget/a11y tree"
            );
        }
    };

    // Main tabs in Slide view
    for tab in TABS {
        h.editor.ui.story_view = false;
        h.editor.ui.master_view = false;
        h.editor.ui.ribbon.tab = tab.id;
        h.idle_frame();
        assert_no_not_planned(&mut h, tab.id);
    }

    // Home tab in Course Map view (where map.record_screen lives in spec)
    h.editor.ui.story_view = true;
    h.editor.ui.ribbon.tab = "home";
    h.idle_frame();
    assert_no_not_planned(&mut h, "home(map)");
    assert!(
        h.find_text_in("Duplicate", h.editor.ui.ribbon.rect)
            .is_some(),
        "visible sibling control Duplicate must still render in Course Map Slide group"
    );

    // 3. On Insert tab, verify no empty gaps in the Media group, no Library group (all its
    //    controls are hidden; Icons moved to Media) and that
    //    keyboard Tab traversal never reaches any NotPlanned widget.
    h.editor.ui.story_view = false;
    h.editor.ui.ribbon.tab = "insert";
    h.idle_frame();
    let ribbon = h.editor.ui.ribbon.rect;
    assert!(h.find_text_in("Icons", ribbon).is_some());
    assert!(
        h.find_text_in("Library", ribbon).is_none(),
        "a group without visible controls draws no caption"
    );
    let picture = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Picture") && ribbon.intersects(w.bounds))
        .map(|w| w.bounds)
        .expect("Media › Picture widget");
    let shape = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Shape") && ribbon.intersects(w.bounds))
        .map(|w| w.bounds)
        .expect("Media › Shape widget");
    let gap = shape.min.x - picture.max.x;
    assert!(
        (0.0..24.0).contains(&gap),
        "hiding 360° Image must not leave an empty gap between Picture and Shape (gap={gap:.1}px)"
    );

    // Walk keyboard focus with Tab and ensure no focused widget is a NotPlanned item.
    for _ in 0..40 {
        h.press(egui::Key::Tab, egui::Modifiers::NONE);
        h.idle_frame();
        if let Some(focused_id) = h.ctx.memory(|m| m.focused()) {
            let focused_label = h
                .last_widgets
                .iter()
                .find(|w| w.id == focused_id.accesskit_id())
                .and_then(|w| w.label.as_deref());
            if let Some(lbl) = focused_label {
                assert!(
                    !np_labels
                        .iter()
                        .any(|np| *np == lbl || np.replace(' ', "\n") == lbl),
                    "Tab focus reached hidden NotPlanned control {lbl:?}"
                );
            }
        }
    }
}

#[test]
fn insert_caption_spec_item_is_enabled() {
    let item = spec::all_items()
        .find(|i| i.id == "insert.caption")
        .expect("insert.caption exists in ribbon spec");
    assert_eq!(item.action, Action::Ui(spec::UiAction::Caption));
    assert!(matches!(item.menu, Menu::Ui(spec::UiMenu::Callouts)));
}

#[test]
fn insert_caption_opens_callout_shapes_and_arms_placement() {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (2600.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.ui.ribbon.tab = "insert";
    h.idle_frame();

    let ribbon = h.editor.ui.ribbon.rect;
    let more = h
        .last_widgets
        .iter()
        .find(|w| {
            w.label.as_deref() == Some("Special Text options") && ribbon.contains(w.bounds.center())
        })
        .map(|w| w.bounds.center())
        .expect("the Special Text button");
    h.click_at(more);
    h.idle_frame();
    let pos = h
        .find_text("Caption")
        .expect("Insert › Text › Special Text › Caption");
    h.click_at(pos);
    h.idle_frame();

    assert!(
        h.find_text("Callouts").is_some(),
        "Callouts category heading should be visible"
    );
    assert!(
        h.editor.ui.shape_gallery_draw_rects.is_empty(),
        "Draw tools should be hidden when filtered to Callouts"
    );
    assert!(
        !h.editor.ui.shape_gallery_rects.is_empty(),
        "Callout shapes should be populated in the gallery"
    );
    for (kind, _) in &h.editor.ui.shape_gallery_rects {
        let info = coursecraft_course::SHAPE_CATALOG
            .iter()
            .find(|info| info.kind == *kind)
            .expect("shape kind exists in SHAPE_CATALOG");
        assert_eq!(
            info.category,
            coursecraft_course::ShapeCategory::Callouts,
            "{kind:?} is not a Callouts shape"
        );
    }

    let callout_rect = h
        .editor
        .ui
        .shape_gallery_rects
        .iter()
        .find(|(kind, _)| *kind == coursecraft_course::ShapeKind::CalloutRectangle)
        .map(|(_, rect)| *rect)
        .expect("CalloutRectangle should be in Callouts gallery");
    h.click_at(callout_rect.center());
    h.idle_frame();

    assert_eq!(
        h.editor.ui.placement_tool,
        Some(crate::PlacementTool::Shape(
            coursecraft_course::ShapeKind::CalloutRectangle
        ))
    );
}

#[test]
fn m90_t6_every_visible_ribbon_control_has_tooltip_sentence() {
    let mut all_ids = HashSet::new();
    for item in spec::all_items() {
        all_ids.insert(item.id);
        if item.is_hidden() {
            continue;
        }
        let help = super::help::effective_help(item);
        assert!(
            !help.trim().is_empty(),
            "visible ribbon item {:?} ({:?}) has no tooltip help sentence",
            item.id,
            item.label
        );
        assert!(
            help.ends_with('.'),
            "tooltip help for {:?} should end with a period: {help:?}",
            item.id
        );
        let lower = help.to_ascii_lowercase();
        for forbidden in [
            "feedback master",
            "zoom region",
            "starting scene",
            "when clicked action",
            "button set",
            "center",
            "color",
            "behavior",
        ] {
            assert!(
                !lower.contains(forbidden),
                "tooltip help for {:?} contains disallowed term {forbidden:?}: {help:?}",
                item.id
            );
        }
    }

    let mut seen_help_ids = HashSet::new();
    for &(id, help) in super::help::all_entries() {
        assert!(
            seen_help_ids.insert(id),
            "duplicate id in ribbon::help::HELP_ENTRIES: {id:?}"
        );
        assert!(
            all_ids.contains(id),
            "dead id in ribbon::help::HELP_ENTRIES (not in spec::all_items()): {id:?}"
        );
        assert!(
            !help.trim().is_empty() && help.ends_with('.'),
            "invalid help entry for {id:?}: {help:?}"
        );
    }
}

#[test]
fn m90_t6_ribbon_tooltip_includes_name_shortcut_and_help() {
    let mut h = harness_with_ribbon();

    // Enabled control with a shortcut (Copy: Ctrl+C / Cmd+C).
    let copy_item = spec::all_items()
        .find(|i| i.id == "clipboard.copy")
        .expect("clipboard.copy exists");
    let copy_sc = super::shortcut_of(copy_item.action);
    assert!(copy_sc.is_some(), "clipboard.copy should have a shortcut");
    let copy_tip = super::tooltip(
        &h.ctx,
        copy_item.label,
        copy_sc,
        super::help::effective_help(copy_item),
        &Ok(()),
    );
    assert!(
        copy_tip.contains("Copy") && copy_tip.contains('(') && copy_tip.contains("clipboard."),
        "enabled+shortcut tooltip was {copy_tip:?}"
    );

    // UiAction controls backed by engine commands with shortcuts (New Slide, Find / Replace).
    let new_slide = spec::all_items()
        .find(|i| i.id == "slide.new")
        .expect("slide.new exists");
    let new_slide_sc = super::shortcut_of(new_slide.action);
    assert_eq!(new_slide_sc, Some("Ctrl+M"));
    let new_slide_tip = super::tooltip(
        &h.ctx,
        new_slide.label,
        new_slide_sc,
        super::help::effective_help(new_slide),
        &Ok(()),
    );
    assert!(
        new_slide_tip.contains("New Slide")
            && new_slide_tip.contains('(')
            && new_slide_tip.contains("M)")
            && new_slide_tip.contains(super::help::effective_help(new_slide)),
        "slide.new tooltip was {new_slide_tip:?}"
    );

    let find = spec::all_items()
        .find(|i| i.id == "paragraph.find")
        .expect("paragraph.find exists");
    let find_sc = super::shortcut_of(find.action);
    assert_eq!(find_sc, Some("Ctrl+F"));
    let find_tip = super::tooltip(
        &h.ctx,
        find.label,
        find_sc,
        super::help::effective_help(find),
        &Ok(()),
    );
    assert!(
        find_tip.contains("Find / Replace")
            && find_tip.contains('(')
            && find_tip.contains("F)")
            && find_tip.contains(super::help::effective_help(find)),
        "paragraph.find tooltip was {find_tip:?}"
    );

    // Enabled control without a shortcut.
    let grid_item = spec::all_items()
        .find(|i| i.id == "view.grid")
        .expect("view.grid exists");
    let grid_sc = super::shortcut_of(grid_item.action);
    assert!(grid_sc.is_none(), "view.grid should have no shortcut");
    let grid_tip = super::tooltip(
        &h.ctx,
        grid_item.label,
        grid_sc,
        super::help::effective_help(grid_item),
        &Ok(()),
    );
    assert!(
        grid_tip.starts_with("Grid\n") && grid_tip.contains("alignment grid"),
        "enabled without shortcut tooltip was {grid_tip:?}"
    );

    // Disabled control.
    let disabled_tip = super::tooltip(
        &h.ctx,
        "Paste",
        Some("Ctrl+V"),
        super::help::effective_help(copy_item),
        &Err("Nothing on the clipboard".to_owned()),
    );
    assert!(
        disabled_tip.contains("Paste")
            && disabled_tip.contains('\n')
            && disabled_tip.contains("Nothing on the clipboard"),
        "disabled tooltip was {disabled_tip:?}"
    );

    // Help sentences go through tl! when drawn on the ribbon.
    h.editor.set_language("pseudo");
    let pos = h
        .find_text("⟦Select All⟧")
        .expect("Select All in pseudo language");
    let tip = h.probe_tooltip(pos).unwrap_or_default();
    assert!(
        tip.contains("⟦Select all objects on the current slide or layer.⟧"),
        "pseudo tooltip should route help through tl!, got {tip:?}"
    );
}

#[test]
fn m90_t6_gallery_tiles_and_more_button_show_help_and_disabled_reason() {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (2000.0, 900.0));
    h.editor.ui.ribbon.visible = true;

    // 1. Enabled gallery (Design › Themes): both tiles and the `All Themes` ▾ button show help.
    h.editor.ui.ribbon.tab = "design";
    h.idle_frame();
    let themes_item = spec::all_items()
        .find(|i| i.id == "design.themes")
        .expect("design.themes exists");
    let themes_help = super::help::effective_help(themes_item);
    let ribbon = h.editor.ui.ribbon.rect;

    let lagoon_pos = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Lagoon") && ribbon.intersects(w.bounds))
        .map(|w| w.bounds.center())
        .expect("Themes gallery Lagoon tile");
    let lagoon_tip = h.probe_tooltip(lagoon_pos).unwrap_or_default();
    assert!(
        lagoon_tip.contains("Lagoon") && lagoon_tip.contains(themes_help),
        "enabled gallery tile tooltip should include gallery help, got {lagoon_tip:?}"
    );

    let all_themes_pos = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("All Themes") && ribbon.intersects(w.bounds))
        .map(|w| w.bounds.center())
        .expect("All Themes ▾ button");
    let all_themes_tip = h.probe_tooltip(all_themes_pos).unwrap_or_default();
    assert!(
        all_themes_tip.contains("All Themes") && all_themes_tip.contains(themes_help),
        "enabled gallery ▾ tooltip should include gallery help, got {all_themes_tip:?}"
    );

    // 2. Disabled gallery (Animations › Entrance with no object selected): both tiles and ▾
    //    explain why the gallery is unavailable.
    h.editor.selection.clear_objects();
    h.editor.ui.ribbon.tab = "animations";
    h.idle_frame();
    let ribbon = h.editor.ui.ribbon.rect;

    let fade_pos = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Fade in") && ribbon.intersects(w.bounds))
        .map(|w| w.bounds.center())
        .expect("Entrance gallery Fade in tile");
    let fade_tip = h.probe_tooltip(fade_pos).unwrap_or_default();
    assert!(
        fade_tip.contains("Fade in") && fade_tip.contains("Select an object first"),
        "disabled gallery tile tooltip should include disabled reason, got {fade_tip:?}"
    );

    let all_entrance_pos = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("All Entrance") && ribbon.intersects(w.bounds))
        .map(|w| w.bounds.center())
        .expect("All Entrance ▾ button");
    let all_entrance_tip = h.probe_tooltip(all_entrance_pos).unwrap_or_default();
    assert!(
        all_entrance_tip.contains("All Entrance")
            && all_entrance_tip.contains("Select an object first"),
        "disabled gallery ▾ tooltip should include disabled reason, got {all_entrance_tip:?}"
    );
}

#[test]
fn m90_t6_quick_access_add_run_remove_and_reset() {
    let mut h = harness_with_ribbon();
    // 1. Right-click the visible "New Slide" label half of the LargeSplit button
    //    and click "Add to Quick Access Toolbar".
    let new_slide_pos = h.find_text("New\nSlide").expect("New Slide");
    h.right_click_at(new_slide_pos);
    let add_pos = h
        .find_text("Add to Quick Access Toolbar")
        .expect("Add to Quick Access Toolbar menu item");
    let reqs = h.click_at_requests(add_pos);
    assert_eq!(h.editor.ui.ribbon.quick_access, vec!["slide.new"]);
    assert!(
        reqs.iter()
            .any(|r| matches!(r, crate::EditorRequest::SaveLayout(p) if p.quick_access == vec!["slide.new".to_owned()])),
        "pinning should emit SaveLayout, got {reqs:?}"
    );

    // 2. Click the pinned New Slide button in the QAT (top strip) and verify it adds a slide.
    h.idle_frame();
    let before_slides = h.editor.session.course.slides().count();
    let qat_new_slide = h
        .last_widgets
        .iter()
        .find(|w| {
            w.bounds.max.y <= crate::ribbon::STRIP_H + 4.0
                && w.label
                    .as_deref()
                    .is_some_and(|l| l.starts_with("New Slide"))
        })
        .map(|w| w.bounds.center())
        .expect("New Slide button in QAT");
    h.click_at(qat_new_slide);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.slides().count(),
        before_slides + 1,
        "clicking pinned QAT button should run New Slide"
    );

    // 3. Right-click the pinned QAT button and remove it.
    h.right_click_at(qat_new_slide);
    let remove_pos = h
        .find_text("Remove from Quick Access Toolbar")
        .expect("Remove from Quick Access Toolbar menu item");
    h.click_at(remove_pos);
    h.idle_frame();
    assert!(h.editor.ui.ribbon.quick_access.is_empty());

    // 4. Pin via Customize ▾, then Reset Quick Access Toolbar and verify SaveLayout.
    let customize_pos = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Customise Quick Access Toolbar"))
        .map(|w| w.bounds.center())
        .expect("Customize button in QAT");
    h.click_at(customize_pos);
    let toggle_publish = h
        .find_text_last("Publish")
        .expect("Publish toggle in Customize menu");
    h.click_at(toggle_publish);
    h.idle_frame();
    assert_eq!(h.editor.ui.ribbon.quick_access, vec!["publish.publish"]);

    let customize_pos = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Customise Quick Access Toolbar"))
        .map(|w| w.bounds.center())
        .expect("Customize button in QAT after pin");
    h.click_at(customize_pos);
    let reset_pos = h
        .find_text("Reset Quick Access Toolbar")
        .expect("Reset Quick Access Toolbar item");
    let reset_reqs = h.click_at_requests(reset_pos);
    assert!(h.editor.ui.ribbon.quick_access.is_empty());
    assert!(
        reset_reqs
            .iter()
            .any(|r| matches!(r, crate::EditorRequest::SaveLayout(p) if p.quick_access.is_empty())),
        "Reset should emit SaveLayout with empty quick_access, got {reset_reqs:?}"
    );
}

#[test]
fn m90_t6_quick_access_ignores_unknown_and_non_pinnable_ids() {
    let mut h = harness_with_ribbon();
    assert!(
        !spec::find_item("font.family")
            .expect("font.family exists")
            .can_pin_to_quick_access()
    );
    assert!(
        !spec::find_item("design.themes")
            .expect("design.themes exists")
            .can_pin_to_quick_access()
    );

    let mut prefs = h.editor.layout_prefs();
    let mut hostile: Vec<String> = (0..15).map(|i| format!("no.such.item.{i}")).collect();
    hostile.extend([
        "font.family".to_owned(),
        "design.themes".to_owned(),
        "publish.publish".to_owned(),
        "publish.publish".to_owned(),
        "publish.publish".to_owned(),
    ]);
    prefs.quick_access = hostile;
    h.editor.set_layout_prefs(&prefs);
    assert_eq!(
        h.editor.ui.ribbon.quick_access,
        vec!["publish.publish"],
        "set_layout_prefs must sanitize, deduplicate, and ignore unknown/non-pinnable ids"
    );
    let startup_reqs = h.idle_frame();
    assert!(
        !startup_reqs
            .iter()
            .any(|r| matches!(r, crate::EditorRequest::SaveLayout(_))),
        "sanitizing loaded prefs should not emit a spurious SaveLayout on startup, got {startup_reqs:?}"
    );

    let qat_widgets: Vec<&str> = h
        .last_widgets
        .iter()
        .filter(|w| w.bounds.max.y <= crate::ribbon::STRIP_H + 4.0)
        .filter_map(|w| w.label.as_deref())
        .collect();
    // The strip's own Publish is at the right end, not on the toolbar.
    let publish_count = qat_widgets
        .iter()
        .filter(|l| l.starts_with("Publish") && **l != "Publish")
        .count();
    assert_eq!(
        publish_count, 1,
        "duplicate publish.publish entries must draw only 1 Publish button on QAT, got {qat_widgets:?}"
    );
    assert!(
        !qat_widgets
            .iter()
            .any(|l| l.contains("Font") || l.contains("Themes")),
        "non-pinnable items must not draw in QAT, got {qat_widgets:?}"
    );

    // Pinning another valid item must succeed (not blocked as full by the 15 unknown ids).
    let customize_pos = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Customise Quick Access Toolbar"))
        .map(|w| w.bounds.center())
        .expect("Customize button in QAT");
    h.click_at(customize_pos);
    let toggle_new_slide = h
        .find_text_last("New Slide")
        .expect("New Slide toggle in Customize menu");
    h.click_at(toggle_new_slide);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.ribbon.quick_access,
        vec!["publish.publish", "slide.new"]
    );
}

#[test]
fn m90_t6_quick_access_disabled_button_can_be_removed_via_right_click() {
    let mut h = harness_with_ribbon();
    h.editor.selection.clear_objects();
    let mut prefs = h.editor.layout_prefs();
    prefs.quick_access = vec!["clipboard.copy".to_owned()];
    h.editor.set_layout_prefs(&prefs);
    h.idle_frame();

    let copy_widget = h
        .last_widgets
        .iter()
        .find(|w| {
            w.bounds.max.y <= crate::ribbon::STRIP_H + 4.0
                && w.label.as_deref().is_some_and(|l| l.starts_with("Copy"))
        })
        .expect("pinned Copy button in QAT");
    assert!(
        copy_widget.disabled,
        "Copy QAT button should be disabled with nothing selected"
    );
    let copy_pos = copy_widget.bounds.center();

    h.right_click_at(copy_pos);
    let remove_pos = h
        .find_text("Remove from Quick Access Toolbar")
        .expect("right-clicking disabled QAT button should open Remove menu");
    h.click_at(remove_pos);
    h.idle_frame();
    assert!(
        h.editor.ui.ribbon.quick_access.is_empty(),
        "removing disabled QAT button should clear quick_access"
    );
}

#[test]
fn m90_t6_quick_access_respects_course_map_and_mode_tab_gating() {
    let mut h = harness_with_ribbon();
    let mut prefs = h.editor.layout_prefs();
    prefs.quick_access = vec![
        "insert.text_box".to_owned(),
        "master.insert".to_owned(),
        "feedback.close_view".to_owned(),
        "slide.new".to_owned(),
    ];
    h.editor.set_layout_prefs(&prefs);
    h.editor.ui.story_view = true;
    h.idle_frame();

    fn qat_button<'a>(h: &'a TestHarness, prefix: &str) -> &'a crate::test_harness::WidgetNode {
        h.last_widgets
            .iter()
            .find(|w| {
                w.bounds.max.y <= crate::ribbon::STRIP_H + 4.0
                    && w.label.as_deref().is_some_and(|l| l.starts_with(prefix))
            })
            .unwrap_or_else(|| panic!("QAT button starting with {prefix:?} not found"))
    }

    let text_box_w = qat_button(&h, "Text Box");
    assert!(
        text_box_w.disabled,
        "Insert › Text Box must be disabled in Course Map"
    );
    let text_box_pos = text_box_w.bounds.center();
    let master_w = qat_button(&h, "Insert Slide Master");
    assert!(
        master_w.disabled,
        "Slide Master button must be disabled outside Master View"
    );
    let master_pos = master_w.bounds.center();
    let feedback_w = qat_button(&h, "Close Feedback Layouts");
    assert!(
        feedback_w.disabled,
        "Feedback Layouts button must be disabled outside Feedback Layouts view"
    );
    let feedback_pos = feedback_w.bounds.center();
    let new_slide_w = qat_button(&h, "New Slide");
    assert!(
        !new_slide_w.disabled,
        "New Slide should remain enabled in Course Map"
    );

    let text_box_tip = h.probe_tooltip(text_box_pos).unwrap_or_default();
    assert!(
        text_box_tip.contains("Open a slide first"),
        "expected Course Map disabled reason, got {text_box_tip:?}"
    );
    let master_tip = h.probe_tooltip(master_pos).unwrap_or_default();
    assert!(
        master_tip.contains("Open Slide Master first"),
        "expected Slide Master disabled reason, got {master_tip:?}"
    );
    let feedback_tip = h.probe_tooltip(feedback_pos).unwrap_or_default();
    assert!(
        feedback_tip.contains("Open Feedback Layouts first"),
        "expected Feedback Layouts disabled reason, got {feedback_tip:?}"
    );

    let before = h.editor.session.course.clone();
    h.click_at(text_box_pos);
    h.idle_frame();
    assert!(
        h.editor.ui.placement_tool.is_none(),
        "clicking disabled Text Box QAT button must not arm placement_tool"
    );
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn m90_t6_quick_access_text_split_click_does_not_both_mutate_and_open_popup() {
    let mut h = harness_with_ribbon();
    let slide_id = h.editor.selection.slide.clone();
    let text_id = h
        .editor
        .session
        .course
        .slide(&slide_id)
        .expect("current slide")
        .objects
        .iter()
        .find(|o| matches!(o.kind, coursecraft_course::ObjectKind::Text { .. }))
        .map(|o| o.id.clone())
        .expect("hello course slide has a text object");
    h.editor.selection.object = Some(text_id);
    h.editor.selection.also.clear();

    let mut prefs = h.editor.layout_prefs();
    prefs.quick_access = vec![
        "paragraph.bullets".to_owned(),
        "paragraph.line_spacing".to_owned(),
    ];
    h.editor.set_layout_prefs(&prefs);
    h.idle_frame();
    assert_eq!(
        h.editor
            .ui
            .ribbon
            .text
            .as_ref()
            .expect("text state active")
            .list,
        Some(coursecraft_course::ListKind::None)
    );

    let bullets_pos = h
        .last_widgets
        .iter()
        .find(|w| {
            w.bounds.max.y <= crate::ribbon::STRIP_H + 4.0
                && w.label.as_deref().is_some_and(|l| l.starts_with("Bullets"))
        })
        .map(|w| w.bounds.center())
        .expect("Bullets QAT button");
    h.click_at(bullets_pos);
    h.idle_frame();
    assert_eq!(
        h.editor
            .ui
            .ribbon
            .text
            .as_ref()
            .expect("text state after bullets")
            .list,
        Some(coursecraft_course::ListKind::Bullet),
        "clicking Bullets on QAT should toggle bullets directly"
    );
    assert!(
        !egui::Popup::is_any_open(&h.ctx),
        "clicking Bullets on QAT must not also pop open a menu"
    );

    let line_spacing_pos = h
        .last_widgets
        .iter()
        .find(|w| {
            w.bounds.max.y <= crate::ribbon::STRIP_H + 4.0
                && w.label
                    .as_deref()
                    .is_some_and(|l| l.starts_with("Line Spacing"))
        })
        .map(|w| w.bounds.center())
        .expect("Line Spacing QAT button");
    h.click_at(line_spacing_pos);
    h.idle_frame();
    assert!(
        egui::Popup::is_any_open(&h.ctx),
        "menu-only text item Line Spacing should open its popup on QAT click"
    );
}

#[test]
fn every_properties_launcher_and_button_names_its_section() {
    use spec::{CONTEXT_TABS, FEEDBACK_TAB, MASTER_TAB, UiAction};
    fn check(action: Action, owner: &str) {
        if let Action::Ui(UiAction::PanelAt(crate::dock::Panel::Properties, section)) = action {
            assert!(
                section.is_some(),
                "{owner} opens Properties without a section"
            );
        }
    }
    let tabs = TABS
        .iter()
        .chain(std::iter::once(&MASTER_TAB))
        .chain(std::iter::once(&FEEDBACK_TAB))
        .chain(CONTEXT_TABS.iter().map(|c| &c.tab));
    for tab in tabs {
        for group in tab.groups.iter().chain(tab.map_groups.unwrap_or(&[])) {
            if let Some(launcher) = group.launcher {
                check(launcher, group.id);
            }
        }
    }
    for item in spec::all_items() {
        check(item.action, item.id);
    }
}

/// A control hidden because its feature is missing must stay on record in the roadmap.
#[test]
fn hidden_controls_are_listed_in_the_roadmap() {
    let roadmap = include_str!("../../../../docs/roadmap.md");
    let section = roadmap
        .split("### Controls taken out of view")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .expect("the roadmap section");
    let mut hidden = 0;
    for item in spec::all_items().filter(|i| i.action.is_hidden()) {
        hidden += 1;
        assert!(
            section.contains(&format!("`{}`", item.id)),
            "{} ({}) is hidden but not in docs/roadmap.md",
            item.id,
            item.label
        );
    }
    assert!(hidden > 0, "no hidden control was checked");
    // And the other way: a listed control is still hidden.
    for id in section
        .lines()
        .filter(|l| l.starts_with('|'))
        .filter_map(|l| l.split('`').nth(1))
    {
        assert!(
            spec::all_items().any(|i| i.id == id && i.action.is_hidden()),
            "{id} is listed as missing but is not a hidden control"
        );
    }
}

#[test]
fn the_slides_tab_opens_translations() {
    let mut h = harness_with_ribbon();
    h.editor.ui.ribbon.tab = "slides";
    h.idle_frame();
    assert!(h.find_text("Captions").is_none(), "hidden until built");
    let button = h.find_text("Translations").expect("Translations");
    h.click_at(button);
    h.idle_frame();
    assert!(h.editor.ui.languages.open);
}
