//! M78 step 3a: View › Panels › More panels lists every panel, so a closed one comes back
//! with the ribbon on.

use crate::dock::Panel;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn view_tab() -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.ui.ribbon.tab = "view";
    for _ in 0..3 {
        h.idle_frame();
    }
    h
}

#[test]
fn m78_more_panels_reopens_a_closed_panel() {
    let mut h = view_tab();
    // Triggers is a tab of the bottom group, behind the active Timeline tab:
    // it is in the layout but not shown until brought forward.
    assert!(crate::dock::is_open(&h.editor, Panel::Triggers));
    assert!(!crate::panels::is_shown(&h.editor, Panel::Triggers));
    crate::panels::close(&mut h.editor, Panel::Triggers);
    h.idle_frame();
    assert!(!crate::panels::is_shown(&h.editor, Panel::Triggers));

    let pos = h.find_text_last("More panels").expect("More panels button");
    h.click_at(pos);
    h.idle_frame();
    // Every family heading and every panel (but the canvas) is listed.
    for heading in ["Workspace", "Properties", "Tools"] {
        assert!(h.find_text(heading).is_some(), "heading {heading}");
    }
    for panel in Panel::ALL {
        if panel != Panel::Canvas {
            assert!(h.find_text(panel.label()).is_some(), "{panel:?} listed");
        }
    }
    // The retired settings panels are gone (their rows live in Properties).
    for retired in [
        "Settings",
        "Shape Style",
        "Slide Properties",
        "Course and Player",
    ] {
        assert!(h.find_text(retired).is_none(), "{retired} not listed");
    }
    let item = h.find_text("Triggers").expect("Triggers entry");
    h.click_at(item);
    h.idle_frame();
    assert!(
        crate::panels::is_shown(&h.editor, Panel::Triggers),
        "ticking Triggers in More panels reopens it"
    );
}
