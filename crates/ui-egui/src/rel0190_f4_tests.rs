//! Release 0.19.0 step f4: panels open where asked, and related panel fixes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::dock::{self, CollapseEdge, Panel};
use crate::panels::{self, Section};
use crate::properties::{PropertiesTab, section_applies};
use crate::test_harness::TestHarness;
use coursecraft_course::{Comment, CommentStatus, Course};
use egui::{Event, Key, Modifiers};
use serde_json::json;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn hello_harness() -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).unwrap();
    let mut h = TestHarness::new_with_size(course, (1600.0, 1400.0));
    h.editor
        .set_layout_prefs(&crate::dock::LayoutPrefs::default());
    for _ in 0..3 {
        h.idle_frame();
    }
    h
}

fn comment(id: &str, slide_id: &str) -> Comment {
    Comment {
        id: id.to_owned(),
        reply_to: None,
        slide_id: slide_id.to_owned(),
        layer_id: None,
        x: Some(100.0),
        y: Some(100.0),
        time_ms: None,
        reviewer: "Sam".to_owned(),
        date: "2026-12-21T10:00:00Z".to_owned(),
        text: "fix me".to_owned(),
        status: CommentStatus::Open,
        round: 1,
        source_course_id: "hello-course".to_owned(),
        source_course_version: "1".to_owned(),
    }
}

/// C1: with an object selected, selecting a comment shows Comments; the next
/// frames must not let the passive inspector-tab sync bury it behind Properties.
#[test]
fn rel0190_f4_comment_selection_not_buried_by_properties() {
    let mut h = hello_harness();
    let object_id = h.editor.session.course.slide("s-intro").unwrap().objects[0]
        .id
        .clone();
    h.editor.selection.slide = "s-intro".to_owned();
    h.editor.selection.set_many([object_id]);
    dock::request_properties_tab(&mut h.editor, PropertiesTab::Object);
    for _ in 0..2 {
        h.idle_frame();
    }
    let c = comment("c1", "s-intro");
    h.editor.session.course.comments.push(c.clone());
    h.editor.select_comment(&c);
    assert!(
        panels::is_shown(&h.editor, Panel::Comments),
        "selecting a comment shows Comments at once"
    );
    for _ in 0..2 {
        h.idle_frame();
    }
    assert!(
        panels::is_shown(&h.editor, Panel::Comments),
        "Comments must stay shown after the inspector tab syncs to the cleared selection"
    );
}

#[test]
fn rel0190_f4_comment_selection_does_not_reopen_closed_properties() {
    let mut h = hello_harness();
    let object_id = h.editor.session.course.slide("s-intro").unwrap().objects[0]
        .id
        .clone();
    h.editor.selection.slide = "s-intro".to_owned();
    h.editor.selection.set_many([object_id]);
    dock::request_properties_tab(&mut h.editor, PropertiesTab::Object);
    for _ in 0..2 {
        h.idle_frame();
    }
    dock::set_open(&mut h.editor, Panel::Properties, false);
    dock::set_open(&mut h.editor, Panel::Comments, true);
    for _ in 0..2 {
        h.idle_frame();
    }
    let c = comment("c1", "s-intro");
    h.editor.session.course.comments.push(c.clone());
    h.editor.select_comment(&c);
    for _ in 0..2 {
        h.idle_frame();
    }
    assert!(
        !dock::is_open(&h.editor, Panel::Properties),
        "selecting a comment must not reopen a closed Properties panel"
    );
    assert!(
        panels::is_shown(&h.editor, Panel::Comments),
        "Comments must stay shown when Properties is closed"
    );
}

/// C2/D8: with Properties and Triggers closed (or the right edge collapsed),
/// panels that start closed must still be able to open.
#[test]
fn rel0190_f4_panels_open_when_right_anchors_closed() {
    let mut h = hello_harness();
    dock::set_open(&mut h.editor, Panel::Properties, false);
    dock::set_open(&mut h.editor, Panel::Triggers, false);
    for panel in [
        Panel::Comments,
        Panel::Ai,
        Panel::GridGuides,
        Panel::Variables,
        Panel::Question,
    ] {
        dock::set_open(&mut h.editor, panel, true);
        assert!(
            dock::is_open(&h.editor, panel),
            "{panel:?} must open with no preferred anchor open"
        );
    }
}

#[test]
fn rel0190_f4_comments_open_when_right_edge_collapsed() {
    let mut h = hello_harness();
    dock::set_edge_collapsed(&mut h.editor, CollapseEdge::Right, true);
    dock::set_open(&mut h.editor, Panel::Comments, true);
    h.idle_frame();
    h.idle_frame();
    assert!(
        panels::is_shown(&h.editor, Panel::Comments),
        "View > Comments must open the panel when the right edge was collapsed"
    );
}

/// C3: editing Preferences › Your name asks the app to save the name (and
/// nothing else), so it survives a restart.
#[test]
fn rel0190_f4_your_name_emits_set_author_name() {
    let mut h = hello_harness();
    h.editor.open_preferences();
    h.idle_frame();
    h.idle_frame();
    let field_pos = h
        .find_texts("Your name")
        .into_iter()
        .max_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
        .expect("Your name field");
    h.click_at(field_pos);
    let reqs = h.frame(vec![
        Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        },
        Event::Text("Alex Author".to_owned()),
        Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    assert_eq!(h.editor.ui.prefs.author_name, "Alex Author");
    assert!(
        reqs.contains(&crate::EditorRequest::SetAuthorName(
            "Alex Author".to_owned()
        )),
        "typing the name must emit SetAuthorName, got {reqs:?}"
    );
    assert!(
        !reqs
            .iter()
            .any(|r| matches!(r, crate::EditorRequest::SetPreferences { .. })),
        "the name alone must not emit the general preferences save, got {reqs:?}"
    );
}

/// C8: the Reset theme confirmation is a modal: canvas shortcuts must not leak.
#[test]
fn rel0190_f4_reset_theme_confirm_blocks_delete_shortcut() {
    let mut h = hello_harness();
    let object_id = h.editor.session.course.slide("s-intro").unwrap().objects[0]
        .id
        .clone();
    h.editor.selection.slide = "s-intro".to_owned();
    h.editor.selection.set_many([object_id]);
    let before = h
        .editor
        .session
        .course
        .slide("s-intro")
        .unwrap()
        .objects
        .len();
    h.editor.ui.theme_dialog.confirm_reset = true;
    h.frame(vec![Event::Key {
        key: Key::Delete,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    h.frame(vec![Event::Key {
        key: Key::Delete,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    let after = h
        .editor
        .session
        .course
        .slide("s-intro")
        .unwrap()
        .objects
        .len();
    assert_eq!(after, before, "Delete behind Reset theme must not delete");
}

/// C15: typing in Search labels (Common) must reveal the label grid (More).
#[test]
fn rel0190_f4_labels_search_reveals_grid() {
    let mut h = hello_harness();
    h.editor.ui.properties_tab = PropertiesTab::Course;
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::CourseLabels, false);
    // Bring the section into the panel's scroll viewport first.
    h.editor.ui.panels.focus = Some(Section::CourseLabels);
    h.editor.ui.panels.focus_tries = 0;
    for _ in 0..10 {
        h.idle_frame();
    }
    h.editor.ui.course_settings.label_search = "Next".to_owned();
    for _ in 0..6 {
        h.idle_frame();
    }
    assert!(
        h.editor
            .ui
            .panels
            .sections
            .is_more_open(Section::CourseLabels),
        "a non-empty label search opens the grid's More rows"
    );
    assert!(
        h.find_text("Course text").is_some(),
        "the label grid header is drawn for the search"
    );
}

/// C16: stale Advanced, animation sections for multi/master, state extras.
#[test]
fn rel0190_f4_section_applies_matches_what_is_drawn() {
    let mut h = hello_harness();
    // Stale selected object: Advanced must not claim to apply.
    h.editor.selection.slide = "s-intro".to_owned();
    h.editor.selection.set_many(["deleted-object"]);
    assert!(
        !section_applies(&h.editor, Section::ObjectAdvanced),
        "Advanced does not apply to a deleted object"
    );
    // Multi-selection: Emphasis and Motion Paths are not drawn for many objects.
    h.editor.selection.set_many(["title", "btn-start"]);
    assert!(
        !section_applies(&h.editor, Section::AnimEmphasis),
        "Emphasis is not drawn for a multi-selection"
    );
    assert!(
        !section_applies(&h.editor, Section::AnimMotionPaths),
        "Motion Paths is not drawn for a multi-selection"
    );
    // Master view: Motion Paths is skipped, Emphasis still is drawn for one object.
    h.editor.selection.set_many(["title"]);
    h.editor.ui.master_view = true;
    assert!(
        !section_applies(&h.editor, Section::AnimMotionPaths),
        "Motion Paths is not drawn in Master View"
    );
    assert!(
        section_applies(&h.editor, Section::AnimEmphasis),
        "Emphasis applies to a single text object"
    );
    h.editor.ui.master_view = false;
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.editor.selection.set_many(["deleted-object"]);
    h.idle_frame();
    assert!(
        h.find_text("deleted-object").is_none(),
        "the stale object ID is not rendered under Advanced"
    );
}

#[test]
fn rel0190_f4_section_applies_false_for_parent_sections_of_selected_extra() {
    let raw = json!({
        "schema_version": 1,
        "id": "rel0190-f4",
        "title": "Rel0190 F4",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{ "id": "m1", "title": "Default", "objects": [] }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [{
                    "id": "btn1",
                    "name": "Button",
                    "frame": { "x": 40, "y": 40, "w": 200, "h": 60 },
                    "kind": { "type": "button", "label": "Click", "fill": "#2F6FEB" },
                    "states": [{
                        "name": "Hover",
                        "extras": [{
                            "id": "extra_1",
                            "name": "Badge",
                            "frame": { "x": 10, "y": 10, "w": 80, "h": 30 },
                            "kind": { "type": "text", "text": "Old extra text" }
                        }]
                    }]
                }]
            }]
        }]
    });
    let course: Course = serde_json::from_value(raw).unwrap();
    let mut h = TestHarness::new_with_size(course, (1600.0, 1400.0));
    h.editor.enter_edit_state("s1", "btn1", "Hover");
    if let Some(session) = h.editor.ui.editing_state.as_mut() {
        session.selected_extra = Some("extra_1".to_owned());
    }
    assert!(
        !section_applies(&h.editor, Section::ObjectStyle),
        "parent Style rows are not drawn while a state extra is selected"
    );
    assert!(
        !section_applies(&h.editor, Section::ObjectText),
        "parent Text rows are not drawn while a state extra is selected"
    );
}

/// C17: only the Course settings dialog may consume the scroll-to-quality flag;
/// the Properties panel drawing the same section first must leave it in place.
#[test]
fn rel0190_f4_output_scroll_not_consumed_by_properties_panel() {
    let mut h = hello_harness();
    h.editor.ui.properties_tab = PropertiesTab::Course;
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::CourseGeneral, true);
    h.editor.ui.course_settings.scroll_to_output = true;
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor.ui.course_settings.scroll_to_output,
        "Properties drew Output quality but must not consume the dialog's scroll request"
    );
    h.editor.open_output_quality();
    h.idle_frame();
    h.idle_frame();
    assert!(
        !h.editor.ui.course_settings.scroll_to_output,
        "the Course settings dialog consumes the scroll request"
    );
}

/// C2 follow-up: a panel opened with no anchor must actually be drawn with a
/// usable rect (not just present in the workspace layout).
#[test]
fn hunt0191_f_panel_opened_with_no_anchor_is_drawn() {
    for panel in [
        Panel::Comments,
        Panel::Ai,
        Panel::GridGuides,
        Panel::Variables,
        Panel::Question,
    ] {
        let mut h = hello_harness();
        dock::set_open(&mut h.editor, Panel::Properties, false);
        dock::set_open(&mut h.editor, Panel::Triggers, false);
        for _ in 0..2 {
            h.idle_frame();
        }
        dock::set_open(&mut h.editor, panel, true);
        for _ in 0..3 {
            h.idle_frame();
        }
        assert!(dock::is_open(&h.editor, panel), "{panel:?} open");
        assert!(panels::is_shown(&h.editor, panel), "{panel:?} shown");
        let rect = h
            .editor
            .ui
            .dock
            .rect(panel)
            .unwrap_or_else(|| panic!("{panel:?} has no drawn rect"));
        assert!(
            rect.width() >= 80.0 && rect.height() >= 80.0,
            "{panel:?} drawn tiny: {rect:?}"
        );
    }
}
