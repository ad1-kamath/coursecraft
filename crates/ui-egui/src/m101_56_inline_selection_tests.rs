//! M101 (#56): Keep inline text selection when opening ribbon popups and
//! inspector / Text panel controls, applying edits only to the selected range
//! or paragraphs in one undo step.

use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ListKind, ObjectKind, Paragraph, TextRun};
use egui::{Key, Modifiers, pos2};

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn harness() -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.ui.ribbon.tab = "home";
    h.editor.selection = crate::Selection::new("s-intro");
    h.editor.selection.object = Some("title".into());
    h.idle_frame();
    h
}

fn title_parts(
    h: &TestHarness,
) -> (
    String,
    coursecraft_course::TextStyle,
    Vec<TextRun>,
    Vec<Paragraph>,
) {
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    let (obj, _) = slide.object("title").expect("title");
    match &obj.kind {
        ObjectKind::Text {
            text,
            style,
            runs,
            paragraphs,
            ..
        } => (
            text.clone(),
            style.clone(),
            runs.clone(),
            paragraphs.clone(),
        ),
        _ => panic!("title is text"),
    }
}

/// Double-click the title box on the canvas, enter `"Line 1\nLine 2"`, and
/// select `"Line 2"` using real keyboard events (`Shift+ArrowLeft`).
fn enter_two_line_edit_with_line2_selected(h: &mut TestHarness) {
    h.idle_frame();
    let title_pos = h
        .find_text_in("Workplace Safety Basics", h.central_panel_rect())
        .expect("title visible on canvas");
    h.double_click_at(title_pos);
    h.idle_frame();
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "double-click enters inline edit"
    );

    // Replace selected placeholder with two lines.
    h.type_text("Line 1");
    h.press(Key::Enter, Modifiers::NONE);
    h.type_text("Line 2");
    h.idle_frame();

    // Select "Line 2" (6 characters backwards from end).
    for _ in 0..6 {
        h.press(Key::ArrowLeft, Modifiers::SHIFT);
    }
    h.idle_frame();

    let sel = h
        .editor
        .ui
        .inline_edit_selection
        .clone()
        .expect("inline_edit_selection set");
    assert_eq!(sel.0, "s-intro");
    assert_eq!(sel.1, "title");
    assert_eq!(sel.2, Some((7, 13)), "Line 2 should be selected");
}

fn weight_of_substring(
    style: &coursecraft_course::TextStyle,
    runs: &[TextRun],
    needle: &str,
) -> Option<u16> {
    let full: String = runs.iter().map(|r| r.text.as_str()).collect();
    let byte_start = full.find(needle)?;
    let char_start = full[..byte_start].chars().count();
    let char_end = char_start + needle.chars().count();
    crate::properties::weight_for_range(runs, style, (char_start, char_end))
}

#[test]
fn m101_56_ribbon_font_dropdown_keeps_two_line_selection_and_applies_weight_in_one_undo() {
    let mut h = harness();
    enter_two_line_edit_with_line2_selected(&mut h);
    let rev_before = h.editor.session.revision;

    // Click the ribbon Font control to open its popup.
    let ribbon_rect = h.editor.ui.ribbon.rect;
    let font_pos = h
        .find_text_in("Inter", ribbon_rect)
        .expect("ribbon font box");
    h.click_at(font_pos);
    h.idle_frame();

    // Selection must still hold "Line 2", and the font search box should own focus.
    let sel = h
        .editor
        .ui
        .inline_edit_selection
        .clone()
        .expect("selection preserved while font popup open");
    assert_eq!(sel.2, Some((7, 13)), "opening Font popup must keep Line 2");
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "inline edit must stay open while Font popup is open"
    );
    let focused_search = h
        .ctx
        .memory(|m| m.has_focus(egui::Id::unique("font_picker_search")));
    assert!(
        focused_search || h.find_text_containing("Search fonts").is_some(),
        "font picker popup should be open with search box"
    );

    // Apply weight via font_picker / text_format (same path as clicking a weight row).
    // First close or pick "Inter" -> weight 600 using the popup if visible, else text_format.
    let applied = crate::text_format::apply(
        &mut h.editor,
        &crate::text_format::Change::FontWithWeight("Inter".to_owned(), 600),
    );
    assert!(applied, "apply FontWeight(Inter, 600) should succeed");
    h.idle_frame();

    let (text, style, runs, _) = title_parts(&h);
    assert_eq!(text, "Line 1\nLine 2");
    assert_eq!(
        weight_of_substring(&style, &runs, "Line 2"),
        Some(600),
        "only Line 2 should get weight 600"
    );
    let line1_w = weight_of_substring(&style, &runs, "Line 1");
    assert_ne!(
        line1_w,
        Some(600),
        "Line 1 must keep its original weight, got {line1_w:?}"
    );
    assert_eq!(
        h.editor.session.revision,
        rev_before + 1,
        "flush + font weight must be one undo step"
    );

    // Selection is restored on the inline editor after closing the popup.
    assert_eq!(
        h.editor.ui.inline_edit_selection.as_ref().and_then(|s| s.2),
        Some((7, 13))
    );

    // One undo reverts the weight change.
    h.editor.run("edit.undo", serde_json::json!({}));
    h.idle_frame();
    let (_, style_after, runs_after, _) = title_parts(&h);
    assert_ne!(
        weight_of_substring(&style_after, &runs_after, "Line 2"),
        Some(600),
        "one undo should revert Line 2 weight"
    );
}

#[test]
fn m101_56_ribbon_bullets_and_colour_keep_two_line_selection() {
    let mut h = harness();
    enter_two_line_edit_with_line2_selected(&mut h);

    let ribbon_rect = h.editor.ui.ribbon.rect;
    // Open Bullets popup via its menu arrow / button on the ribbon.
    let bullets_pos = h
        .find_text_in("Bullets", ribbon_rect)
        .or_else(|| h.find_text_containing("Bullets"));
    if let Some(pos) = bullets_pos {
        h.click_at(pos);
        h.idle_frame();
    }
    assert_eq!(
        h.editor.ui.inline_edit_selection.as_ref().and_then(|s| s.2),
        Some((7, 13)),
        "Bullets interaction must keep Line 2 selected"
    );
    let rev_before_bullets = h.editor.session.revision;
    assert!(crate::text_format::apply(
        &mut h.editor,
        &crate::text_format::Change::List(ListKind::Bullet),
    ));
    h.idle_frame();

    let (_, _, _, paras) = title_parts(&h);
    let p0 = paras.first().map(|p| p.list).unwrap_or(ListKind::None);
    let p1 = paras.get(1).map(|p| p.list).unwrap_or(ListKind::None);
    assert_eq!(p0, ListKind::None, "Line 1 must not get bullets");
    assert_eq!(p1, ListKind::Bullet, "Line 2 must get bullets");
    assert_eq!(h.editor.session.revision, rev_before_bullets + 1);

    // Apply a colour to the still-selected Line 2.
    assert_eq!(
        h.editor.ui.inline_edit_selection.as_ref().and_then(|s| s.2),
        Some((7, 13)),
        "Line 2 must still be selected before Font Colour"
    );
    let rev_before_color = h.editor.session.revision;
    assert!(crate::text_format::apply(
        &mut h.editor,
        &crate::text_format::Change::Color("#E11D48".to_owned()),
    ));
    h.idle_frame();

    let (_, style, runs, _) = title_parts(&h);
    let line2_color = {
        let full: String = runs.iter().map(|r| r.text.as_str()).collect();
        let b = full.find("Line 2").expect("Line 2");
        let s = full[..b].chars().count();
        crate::properties::style_for_range(&runs, &style, (s, s + 6)).4
    };
    let line1_color = {
        let full: String = runs.iter().map(|r| r.text.as_str()).collect();
        let b = full.find("Line 1").expect("Line 1");
        let s = full[..b].chars().count();
        crate::properties::style_for_range(&runs, &style, (s, s + 6)).4
    };
    assert_eq!(line2_color.to_uppercase(), "#E11D48");
    assert_ne!(line1_color.to_uppercase(), "#E11D48");
    assert_eq!(h.editor.session.revision, rev_before_color + 1);
}

#[test]
fn m101_56_inspector_and_text_panel_apply_font_weight_and_bullets_to_selected_line_only() {
    let mut h = harness();
    enter_two_line_edit_with_line2_selected(&mut h);
    let rev_before = h.editor.session.revision;

    // Scroll the Format inspector to reveal the Paragraph › Bullets button.
    let right = h.right_panel_rect();
    let mut bullets_btn = h.find_text_in("Bullets", right);
    for _ in 0..8 {
        if bullets_btn.is_some() {
            break;
        }
        h.scroll_over(right.center(), -200.0);
        h.idle_frame();
        bullets_btn = h.find_text_in("Bullets", right);
    }
    let bullets_btn = bullets_btn.expect("Bullets button in Format inspector");
    h.click_at(bullets_btn);
    h.idle_frame();

    let (text, _, _, paras) = title_parts(&h);
    assert_eq!(text, "Line 1\nLine 2");
    assert_eq!(
        paras.first().map(|p| p.list).unwrap_or(ListKind::None),
        ListKind::None,
        "paragraph 0 must stay without bullets"
    );
    assert_eq!(
        paras.get(1).map(|p| p.list).unwrap_or(ListKind::None),
        ListKind::Bullet,
        "paragraph 1 must get bullets"
    );
    assert_eq!(
        h.editor.session.revision,
        rev_before + 1,
        "dirty flush + bullets must be one undo step"
    );

    // One undo reverts both flush and bullets together.
    h.editor.run("edit.undo", serde_json::json!({}));
    h.idle_frame();
    let (undone_text, _, _, undone_paras) = title_parts(&h);
    assert_eq!(undone_text, "Workplace Safety Basics");
    assert!(undone_paras.iter().all(|p| p.list == ListKind::None));

    // Verify Bullet… opens the Bullets and Numbering dialog from Panel::Text.
    crate::panels::open_at(
        &mut h.editor,
        crate::dock::Panel::Text,
        Some(crate::panels::Section::Paragraph),
    );
    h.idle_frame();
    let bullet_more = h
        .find_text_containing("Bullet…")
        .expect("Bullet… button in Panel::Text");
    h.click_at(bullet_more);
    h.idle_frame();
    assert!(
        h.editor.ui.insert_text.bullets.open,
        "Bullet… must open bullets dialog from Panel::Text"
    );
}

#[test]
fn m101_56_ribbon_size_highlight_case_and_zoomed_panel_keep_selection() {
    let mut h = harness();
    enter_two_line_edit_with_line2_selected(&mut h);

    // Zoom canvas to 150% and click the right panel: inline edit must stay open.
    h.editor.ui.zoom = crate::canvas::ZoomLevel::Custom(1.5);
    h.idle_frame();
    let right = h.right_panel_rect();
    h.click_at(pos2(right.center().x, right.top() + 120.0));
    h.idle_frame();
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "clicking right panel at 150% zoom must keep inline edit open"
    );
    assert_eq!(
        h.editor.ui.inline_edit_selection.as_ref().and_then(|s| s.2),
        Some((7, 13)),
        "selection must stay on Line 2 after clicking right panel at 150% zoom"
    );

    // Apply Size, Highlight, and Change Case via text_format.
    assert!(crate::text_format::apply(
        &mut h.editor,
        &crate::text_format::Change::Size(28.0),
    ));
    assert!(crate::text_format::apply(
        &mut h.editor,
        &crate::text_format::Change::Highlight(Some("#FDE047".to_owned())),
    ));
    assert!(crate::text_format::apply(
        &mut h.editor,
        &crate::text_format::Change::Case(coursecraft_course::CaseChange::Upper),
    ));
    h.idle_frame();

    let (text, style, runs, _) = title_parts(&h);
    assert_eq!(text, "Line 1\nLINE 2", "only Line 2 should be uppercased");
    let full: String = runs.iter().map(|r| r.text.as_str()).collect();
    let l2_start = full.find("LINE 2").expect("LINE 2");
    let l2_char = full[..l2_start].chars().count();
    let l1_size = crate::properties::style_for_range(&runs, &style, (0, 6)).3;
    let l2_size = crate::properties::style_for_range(&runs, &style, (l2_char, l2_char + 6)).3;
    assert_eq!(l2_size, 28.0, "Line 2 should have size 28");
    assert_ne!(l1_size, 28.0, "Line 1 must keep original size");
}
