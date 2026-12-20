//! Properties › Animations and Slide (`docs/ui/panels.md`, step 8): the Animation,
//! Transition and Slide Properties panels fold into the Animations and Slide tabs; their
//! launchers open Properties at a section with its More… open.

use crate::PropertiesTab;
use crate::dock::{self, Panel};
use crate::panels::{self, Section};
use crate::ribbon::{
    self,
    spec::{self, Action, UiAction},
};
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use serde_json::json;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

/// The More…-only labels of this step, with the section that holds each.
const MORE_ONLY: [(Section, &str); 4] = [
    (Section::AnimEntrance, "Paragraph start times"),
    (Section::Transition, "Apply to All"),
    (Section::SlideBackground, "Hide background graphics"),
    (Section::SlideGeneral, "Use the title on the slide"),
];

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

/// The hello course with a by-paragraph entrance on a two-paragraph text box `para` on
/// `s-intro`, so Entrance › More… has paragraph start times to show.
fn course() -> Course {
    let mut json: serde_json::Value =
        serde_json::from_str(HELLO_COURSE).expect("hello course is JSON");
    let intro = json["scenes"][0]["slides"]
        .as_array_mut()
        .and_then(|slides| slides.iter_mut().find(|s| s["id"] == "s-intro"))
        .expect("s-intro");
    intro["objects"]
        .as_array_mut()
        .expect("objects")
        .push(json!({
            "id": "para",
            "kind": { "type": "text", "text": "First point\nSecond point" },
            "frame": { "x": 40.0, "y": 300.0, "w": 400.0, "h": 120.0 },
            "entrance": {
                "effect": { "type": "fade" },
                "sequence": "by_paragraph",
                "duration_ms": 1800
            }
        }));
    Course::from_json(&json.to_string()).expect("valid course")
}

fn harness() -> TestHarness {
    let mut h = TestHarness::new_with_size(course(), (1280.0, 720.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("s-intro");
    frames(&mut h, 3);
    h
}

fn select(h: &mut TestHarness, slide: &str, object: Option<&str>) {
    h.editor.selection = crate::Selection::new(slide);
    if let Some(object) = object {
        h.editor.selection.set_many([object]);
    }
    frames(h, 2);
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
        .chain(std::iter::once(&spec::MASTER_TAB))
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

fn count_in_properties(h: &mut TestHarness, label: &str) -> usize {
    let rect = properties_rect(h);
    h.find_texts(label)
        .into_iter()
        .filter(|p| rect.contains(*p))
        .count()
}

/// Only `section` expanded, with its More… open, on its tab.
fn only_section(h: &mut TestHarness, section: Section) {
    h.collapse_sections_except(&[section]);
    h.editor.ui.panels.sections.set_more_open(section, true);
    if let Some(tab) = section.tab() {
        dock::request_properties_tab(&mut h.editor, tab);
    }
    frames(h, 4);
}

fn assert_opened_at(h: &mut TestHarness, section: Section, tab: PropertiesTab, label: &str) {
    assert!(dock::is_open(&h.editor, Panel::Properties));
    assert_eq!(h.editor.ui.properties_tab, tab);
    assert!(!h.editor.ui.panels.sections.is_collapsed(section));
    assert!(h.editor.ui.panels.sections.is_more_open(section));
    assert!(
        h.scroll_right_panel_to(label).is_some(),
        "{label:?} (a row of {section:?}) visible"
    );
}

// --- Launchers -----------------------------------------------------------------

#[test]
fn animation_launchers_point_at_their_sections() {
    for (group, section) in [
        ("animations.advanced", Section::AnimEntrance),
        ("animations.entrance", Section::AnimEntrance),
        ("animations.exit", Section::AnimExit),
        ("animations.emphasis", Section::AnimEmphasis),
        ("animations.motion", Section::AnimMotionPaths),
        ("transitions.timing", Section::Transition),
        ("slides.slide", Section::SlideGeneral),
        ("design.background", Section::SlideBackground),
        ("master.background", Section::SlideBackground),
    ] {
        assert_eq!(
            group_launcher(group),
            Action::Ui(UiAction::PanelAt(Panel::Properties, Some(section))),
            "{group}"
        );
    }
}

#[test]
fn entrance_launcher_opens_properties_at_anim_entrance_with_more_open() {
    let mut h = harness();
    select(&mut h, "s-intro", Some("para"));
    run(&mut h, group_launcher("animations.entrance"));
    assert_opened_at(
        &mut h,
        Section::AnimEntrance,
        PropertiesTab::Animations,
        "Paragraph start times",
    );
    // The object's cards, as the Animation panel showed them; opening edits nothing.
    assert!(h.scroll_right_panel_to("Entrance animation").is_some());
    assert!(h.scroll_right_panel_to("Exit animation").is_some());
    assert_eq!(h.editor.undo_len_for_test(), 0);
}

#[test]
fn advanced_launcher_opens_properties_at_anim_entrance_with_more_open() {
    let mut h = harness();
    select(&mut h, "s-intro", Some("para"));
    run(&mut h, group_launcher("animations.advanced"));
    assert_opened_at(
        &mut h,
        Section::AnimEntrance,
        PropertiesTab::Animations,
        "Paragraph start times",
    );
}

#[test]
fn exit_emphasis_and_motion_launchers_open_their_sections() {
    for (group, section, label) in [
        ("animations.exit", Section::AnimExit, "Exit animation"),
        (
            "animations.emphasis",
            Section::AnimEmphasis,
            "+ Add emphasis",
        ),
        (
            "animations.motion",
            Section::AnimMotionPaths,
            "+ Add motion path",
        ),
    ] {
        let mut h = harness();
        select(&mut h, "s-intro", Some("title"));
        run(&mut h, group_launcher(group));
        assert_opened_at(&mut h, section, PropertiesTab::Animations, label);
    }
}

#[test]
fn transitions_timing_launcher_opens_properties_at_transition_with_more_open() {
    let mut h = harness();
    run(&mut h, group_launcher("transitions.timing"));
    assert_opened_at(
        &mut h,
        Section::Transition,
        PropertiesTab::Animations,
        "Apply to All",
    );
}

#[test]
fn slides_slide_launcher_opens_properties_at_slide_general_with_more_open() {
    let mut h = harness();
    // A question slide can follow its question text for its name.
    select(&mut h, "s-quiz", None);
    run(&mut h, group_launcher("slides.slide"));
    assert_opened_at(
        &mut h,
        Section::SlideGeneral,
        PropertiesTab::Slide,
        "Use the title on the slide",
    );
}

#[test]
fn background_launchers_open_properties_at_slide_background_with_more_open() {
    let mut h = harness();
    run(&mut h, group_launcher("design.background"));
    assert_opened_at(
        &mut h,
        Section::SlideBackground,
        PropertiesTab::Slide,
        "Hide background graphics",
    );
}

#[test]
fn launchers_with_docking_off_show_properties_not_a_floating_panel() {
    let mut h = harness();
    h.editor.ui.dock.enabled = false;
    frames(&mut h, 2);
    run(&mut h, group_launcher("transitions.timing"));
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Animations);
    assert!(h.editor.ui.panels.floating.is_empty());
    assert!(h.find_text("Apply to All").is_some());
}

// --- Hints (Review Focus 2) ----------------------------------------------------------

#[test]
fn animation_launcher_with_no_object_shows_one_hint_and_no_section() {
    let mut h = harness();
    run(&mut h, group_launcher("animations.entrance"));
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Animations);
    assert!(dock::is_open(&h.editor, Panel::Properties));
    assert_eq!(
        count_in_properties(&mut h, "Select an object to animate it"),
        1
    );
    assert_eq!(count_in_properties(&mut h, "Entrance animation"), 0);
    // The slide's own section still draws.
    assert_eq!(count_in_properties(&mut h, "Transition"), 1);
}

#[test]
fn transition_launcher_in_master_view_says_masters_have_no_transition() {
    let mut h = harness();
    let master = h
        .editor
        .run("master.add", json!({ "title": "Master" }))
        .expect("master added")["id"]
        .as_str()
        .expect("master id")
        .to_owned();
    h.editor.ui.master_view = true;
    h.editor.selection = crate::Selection::new(&master);
    frames(&mut h, 2);
    run(&mut h, group_launcher("transitions.timing"));
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Animations);
    assert!(
        h.scroll_right_panel_to("Slide masters have no transition.")
            .is_some()
    );
    assert_eq!(
        count_in_properties(&mut h, "Select a slide to change its settings"),
        0
    );
    assert_eq!(count_in_properties(&mut h, "Apply to All"), 0);
    assert_eq!(count_in_properties(&mut h, "Effect"), 0);
}

#[test]
fn a_settings_section_never_leaves_a_properties_hint() {
    let mut h = harness();
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::Font));
    assert_eq!(h.editor.ui.panels.hint, None);
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::Transition));
    assert_eq!(h.editor.ui.panels.hint, Some(Section::Transition));
}

// --- Rows drawn once -----------------------------------------------------------------

#[test]
fn more_only_rows_drawn_once() {
    for (section, label) in MORE_ONLY {
        let mut h = harness();
        let (slide, object) = match section {
            Section::AnimEntrance => ("s-intro", Some("para")),
            Section::SlideGeneral => ("s-quiz", None),
            _ => ("s-intro", None),
        };
        select(&mut h, slide, object);
        only_section(&mut h, section);
        assert!(
            h.scroll_right_panel_to(label).is_some(),
            "{label:?} drawn in {section:?}"
        );
        assert_eq!(count_in_properties(&mut h, label), 1, "{label:?} once");
        // Closing More… hides the row.
        h.editor.ui.panels.sections.set_more_open(section, false);
        frames(&mut h, 2);
        assert_eq!(count_in_properties(&mut h, label), 0, "{label:?} is More…");
    }
}

#[test]
fn the_retired_panels_draw_nothing() {
    let mut h = harness();
    for panel in [Panel::Animation, Panel::Transition, Panel::SlideProperties] {
        assert!(panels::sections(panel).iter().all(|s| s.panel() == panel));
        panels::open_at(&mut h.editor, panel, None);
        frames(&mut h, 2);
    }
    // Nothing panics, and the Properties sections are not drawn a second time.
    dock::request_properties_tab(&mut h.editor, PropertiesTab::Animations);
    frames(&mut h, 3);
    assert!(count_in_properties(&mut h, "Transition") <= 1);
}

// --- More… rows dispatch their commands ----------------------------------------------

#[test]
fn transition_more_row_dispatches_slide_set_transition_all() {
    let mut h = harness();
    h.editor
        .run(
            "slide.set_transition",
            json!({
                "slide": "s-intro",
                "transition": { "type": "fade", "duration_ms": 700 }
            }),
        )
        .expect("transition set");
    frames(&mut h, 1);
    let before = h.editor.session.course.clone();
    only_section(&mut h, Section::Transition);
    let button = h
        .scroll_right_panel_to("Apply to All")
        .expect("Apply to All");
    h.click_at(button);
    frames(&mut h, 2);
    let course = &h.editor.session.course;
    for id in ["s-tabs", "s-quiz", "s-results"] {
        assert!(
            course
                .slide(id)
                .and_then(|s| s.transition.as_ref())
                .is_some(),
            "{id} has the transition"
        );
    }
    assert!(h.editor.run("edit.undo", json!({})).is_some());
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn transition_effect_sets_the_slide_transition() {
    let mut h = harness();
    only_section(&mut h, Section::Transition);
    let effect = h.scroll_right_panel_to("Effect").expect("Effect row");
    let rect = properties_rect(&h);
    h.click_at(egui::pos2(rect.max.x - 60.0, effect.y));
    frames(&mut h, 2);
    let fade = h.find_text("Fade").expect("Fade in the list");
    h.click_at(fade);
    frames(&mut h, 3);
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    let transition = slide.transition.as_ref().expect("a transition is set");
    assert_eq!(
        serde_json::to_value(transition).expect("json")["type"],
        "fade"
    );
    assert_eq!(h.editor.undo_len_for_test(), 1);
}

#[test]
fn slide_general_more_row_dispatches_slide_update_title_from_slide() {
    let mut h = harness();
    select(&mut h, "s-quiz", None);
    only_section(&mut h, Section::SlideGeneral);
    h.scroll_right_panel_to("Use the title on the slide")
        .expect("row");
    let before = h.editor.session.course.clone();
    let follows = |h: &TestHarness| {
        let course = &h.editor.session.course;
        course
            .slide("s-quiz")
            .is_some_and(|s| course.slide_follows_title_box(s))
    };
    let was = follows(&h);
    let check = h
        .editor
        .ui
        .properties
        .slide_title_from_slide_rect
        .expect("checkbox drawn");
    h.click_at(check.center());
    frames(&mut h, 2);
    assert_ne!(follows(&h), was);
    assert!(h.editor.run("edit.undo", json!({})).is_some());
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn slide_player_swipe_row_is_common_and_dispatches_slide_set_player_overrides() {
    let mut h = harness();
    only_section(&mut h, Section::SlidePlayer);
    // The swipes show without More… (there is none).
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::SlidePlayer, false);
    frames(&mut h, 2);
    let label = h
        .scroll_right_panel_to("Swipe Next")
        .expect("Swipe Next row");
    let before = h.editor.session.course.clone();
    let rect = properties_rect(&h);
    h.click_at(egui::pos2(rect.max.x - 60.0, label.y));
    frames(&mut h, 2);
    let on = h.find_text("On").expect("On in the list");
    h.click_at(on);
    frames(&mut h, 2);
    let swipe = h
        .editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.player.as_ref())
        .and_then(|p| p.swipe_next);
    assert_eq!(swipe, Some(true));
    assert!(h.editor.run("edit.undo", json!({})).is_some());
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn entrance_more_reset_dispatches_object_set_paragraph_starts() {
    let mut h = harness();
    h.editor
        .run(
            "object.set_paragraph_starts",
            json!({ "slide": "s-intro", "object": "para", "starts_ms": [0, 900] }),
        )
        .expect("starts set");
    select(&mut h, "s-intro", Some("para"));
    only_section(&mut h, Section::AnimEntrance);
    let before = h.editor.session.course.clone();
    let reset = h
        .scroll_right_panel_to("Reset to even spacing")
        .expect("Reset button");
    h.click_at(reset);
    frames(&mut h, 2);
    let starts = h
        .editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object("para"))
        .and_then(|(o, _)| o.entrance.as_ref())
        .and_then(|a| a.paragraph_starts_ms.clone());
    assert_eq!(starts, None);
    assert!(h.editor.run("edit.undo", json!({})).is_some());
    assert_eq!(h.editor.session.course, before);
}
