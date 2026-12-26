//! Insert ▸ Icons, the Icon Tools › Format tab and the icon inspector section.

use coursecraft_course::{Course, IconBackgroundShape, IconStyle, ObjectKind};

use crate::icon_ui::{PickerMode, insert_icon};
use crate::ribbon::spec::{self, Action, ContextOp, UiAction};
use crate::test_harness::TestHarness;

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");

fn harness() -> TestHarness {
    let course = Course::from_json(HELLO).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (2600.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.idle_frame();
    h
}

fn selected_icon(h: &TestHarness) -> (String, ObjectKind) {
    let ids = h.editor.selection.ids();
    let id = ids.first().cloned().expect("one selected object");
    let slide = h
        .editor
        .session
        .course
        .slide(&h.editor.selection.slide)
        .expect("slide");
    let (object, _) = slide.object(&id).expect("object");
    (id, object.kind.clone())
}

#[test]
fn insert_icons_is_wired_in_the_spec() {
    let item = spec::all_items()
        .find(|i| i.id == "insert.icons")
        .expect("insert.icons");
    assert_eq!(item.action, Action::Ui(UiAction::Icon));
    assert!(spec::context_tab_of("icon_format").is_some());
}

#[test]
fn the_ribbon_button_opens_the_picker_and_a_pick_inserts_a_selected_icon() {
    let mut h = harness();
    h.editor.ui.ribbon.tab = "insert";
    h.idle_frame();
    let pos = h
        .find_text_in("Icons", h.editor.ui.ribbon.rect)
        .expect("Insert › Library › Icons");
    h.click_at(pos);
    h.idle_frame();
    assert!(h.editor.ui.insert_text.icon.open);
    assert_eq!(h.editor.ui.insert_text.icon.mode, PickerMode::Insert);
    assert!(h.find_text(coursecraft_icons::ATTRIBUTION).is_some());

    // Pick through the window's own Insert button.
    h.editor.ui.insert_text.icon.query = "arrow forward".into();
    h.editor.ui.insert_text.icon.selected = Some("arrow_forward");
    h.idle_frame();
    let before = h.editor.session.undo_len();
    let insert = h.find_text_last("Insert").expect("Insert button");
    h.click_at(insert);
    h.idle_frame();
    assert_eq!(h.editor.session.undo_len(), before + 1);
    assert!(!h.editor.ui.insert_text.icon.open, "the window closes");
    let (_, kind) = selected_icon(&h);
    assert!(matches!(kind, ObjectKind::Icon { ref name, .. } if name == "arrow_forward"));
    // Its contextual tab shows, and the author stays on Insert to add the next object.
    assert!(h.find_text("Icon Tools").is_some());
    assert_eq!(h.editor.ui.ribbon.tab, "insert");
}

#[test]
fn icon_tools_set_style_and_background_through_icon_set() {
    let mut h = harness();
    assert!(insert_icon(&mut h.editor, "home", IconStyle::Filled));
    h.idle_frame();
    let run = |h: &mut TestHarness, op: ContextOp| {
        assert_eq!(crate::ribbon::contextual::available(&h.editor, op), Ok(()));
        let mut requests = Vec::new();
        crate::ribbon::contextual::run(&mut h.editor, op, &mut requests);
        h.idle_frame();
    };
    run(&mut h, ContextOp::IconStyle(IconStyle::Sharp));
    let (_, kind) = selected_icon(&h);
    assert!(matches!(
        kind,
        ObjectKind::Icon {
            style: IconStyle::Sharp,
            ..
        }
    ));
    assert!(crate::ribbon::contextual::selected(
        &h.editor,
        ContextOp::IconStyle(IconStyle::Sharp)
    ));

    run(
        &mut h,
        ContextOp::IconBackground(Some(IconBackgroundShape::Circle)),
    );
    let (_, kind) = selected_icon(&h);
    assert!(matches!(
        kind,
        ObjectKind::Icon { background: Some(ref b), .. } if b.shape == IconBackgroundShape::Circle
    ));
    run(&mut h, ContextOp::IconBackground(None));
    let (_, kind) = selected_icon(&h);
    assert!(matches!(
        kind,
        ObjectKind::Icon {
            background: None,
            ..
        }
    ));

    // Change Icon opens the picker on this icon.
    run(&mut h, ContextOp::IconChange);
    assert!(matches!(
        h.editor.ui.insert_text.icon.mode,
        PickerMode::Replace(..)
    ));
}

#[test]
fn icon_ops_need_an_icon() {
    let h = harness();
    for op in [
        ContextOp::IconChange,
        ContextOp::IconStyle(IconStyle::Round),
        ContextOp::IconBackground(None),
    ] {
        assert!(crate::ribbon::contextual::available(&h.editor, op).is_err());
    }
}

#[test]
fn the_icon_format_tab_draws_for_a_selected_icon() {
    let mut h = harness();
    assert!(insert_icon(&mut h.editor, "star", IconStyle::Outlined));
    h.idle_frame();
    let tabs = crate::ribbon::contextual::visible_tabs(&h.editor);
    assert!(tabs.iter().any(|t| t.tab.id == "icon_format"));
    h.editor.ui.ribbon.tab = "icon_format";
    h.idle_frame();
    let rect = h.editor.ui.ribbon.rect;
    assert!(
        h.find_text_in("Change Icon", rect).is_some()
            || h.find_text_in("Change\nIcon", rect).is_some()
    );
    assert!(h.find_text("Icon Tools").is_some());
}

#[test]
fn the_format_inspector_shows_the_icon_section() {
    let mut h = harness();
    assert!(insert_icon(&mut h.editor, "home", IconStyle::Filled));
    crate::dock::request_properties_tab(&mut h.editor, crate::PropertiesTab::Object);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.scroll_right_panel_to("Background").is_some(),
        "background row"
    );
    assert!(
        h.find_text("Padding").is_none(),
        "no padding without a background"
    );
}
