//! M101 (#56): Keep inline text selection when opening ribbon popups and
//! inspector / Text panel controls, applying edits only to the selected range
//! or paragraphs in one undo step.

use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ListKind, ObjectKind, Paragraph, TextRun};
use egui::{Key, Modifiers, Pos2, Rect, pos2};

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

fn harness_with_montserrat() -> TestHarness {
    let mut course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let bytes: std::sync::Arc<[u8]> = include_bytes!("../../render/fonts/Inter-Medium.ttf")
        .as_slice()
        .into();
    let src = "fonts/montserrat-test.ttf".to_owned();
    course.fonts = (1..=9)
        .map(|step| coursecraft_course::FontFace {
            family: "Montserrat".to_owned(),
            style: coursecraft_course::FontStyle::Regular,
            weight: Some(step * 100),
            src: src.clone(),
        })
        .collect();
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.set_media(vec![(src, bytes)]);
    h.editor.ui.system_fonts = Some(vec![]);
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

fn title_edit_id() -> egui::Id {
    egui::Id::unique(("canvas_inline_edit", "s-intro", "title"))
}

fn widget_center_in(h: &TestHarness, label: &str, in_rect: Rect) -> Pos2 {
    h.last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some(label) && in_rect.contains(w.bounds.center()))
        .map(|w| w.bounds.center())
        .unwrap_or_else(|| {
            let avail: Vec<_> = h
                .last_widgets
                .iter()
                .filter(|w| in_rect.contains(w.bounds.center()))
                .filter_map(|w| w.label.as_deref())
                .collect();
            panic!("missing widget '{label}' in {in_rect:?}; available: {avail:?}")
        })
}

fn widget_center_any(h: &TestHarness, label: &str) -> Pos2 {
    h.last_widgets
        .iter()
        .rev()
        .find(|w| w.label.as_deref() == Some(label))
        .map(|w| w.bounds.center())
        .unwrap_or_else(|| {
            let avail: Vec<_> = h
                .last_widgets
                .iter()
                .filter_map(|w| w.label.as_deref())
                .collect();
            panic!("missing widget '{label}'; available: {avail:?}")
        })
}

fn scroll_until_text(h: &mut TestHarness, label: &str, panel_rect: Rect) -> Pos2 {
    for _ in 0..14 {
        if let Some(pos) = h.find_text_in(label, panel_rect) {
            return pos;
        }
        h.scroll_over(panel_rect.center(), -200.0);
        h.idle_frame();
    }
    panic!("text '{label}' not found in {panel_rect:?} after scrolling")
}

/// Double-click the title box on the canvas, enter `"Line 1\nLine 2"`, and
/// select `"Line 2"` using real keyboard events (`Shift+ArrowLeft`).
fn enter_two_line_edit_with_line2_selected(h: &mut TestHarness) -> Pos2 {
    h.advance_time(0.5);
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
    title_pos
}

fn char_span_of(runs: &[TextRun], needle: &str) -> (usize, usize) {
    let full: String = runs.iter().map(|r| r.text.as_str()).collect();
    let byte_start = full
        .find(needle)
        .unwrap_or_else(|| panic!("'{needle}' not found in '{full}'"));
    let char_start = full[..byte_start].chars().count();
    (char_start, char_start + needle.chars().count())
}

fn weight_of_substring(
    style: &coursecraft_course::TextStyle,
    runs: &[TextRun],
    needle: &str,
) -> Option<u16> {
    let span = char_span_of(runs, needle);
    crate::properties::weight_for_range(runs, style, span)
}

fn font_of_substring(
    style: &coursecraft_course::TextStyle,
    runs: &[TextRun],
    needle: &str,
) -> Option<String> {
    let (start, end) = char_span_of(runs, needle);
    let mut offset = 0usize;
    let mut seen: Option<&str> = None;
    for run in runs {
        let len = run.text.chars().count();
        let run_end = offset + len;
        if run_end > start && offset < end {
            let f = run.font.as_deref().unwrap_or(style.font.as_str());
            match seen {
                None => seen = Some(f),
                Some(prev) if prev != f => return None,
                Some(_) => {}
            }
        }
        offset = run_end;
    }
    seen.map(str::to_owned)
}

fn highlight_of_substring(runs: &[TextRun], needle: &str) -> Option<String> {
    let (start, end) = char_span_of(runs, needle);
    let mut offset = 0usize;
    let mut seen: Option<Option<&str>> = None;
    for run in runs {
        let len = run.text.chars().count();
        let run_end = offset + len;
        if run_end > start && offset < end {
            let hl = run.highlight.as_ref().map(|c| c.0.as_str());
            match seen {
                None => seen = Some(hl),
                Some(prev) if prev != hl => return None,
                Some(_) => {}
            }
        }
        offset = run_end;
    }
    seen.flatten().map(str::to_owned)
}

#[test]
fn m101_56_ribbon_font_dropdown_keeps_two_line_selection_and_applies_weight_in_one_undo() {
    let mut h = harness_with_montserrat();
    let title_pos = enter_two_line_edit_with_line2_selected(&mut h);
    let edit_id = title_edit_id();
    let rev_before = h.editor.session.revision;

    // Click the ribbon Font control to open its popup.
    let ribbon_rect = h.editor.ui.ribbon.rect;
    let font_pos = h
        .find_text_in("Inter Bold", ribbon_rect)
        .expect("ribbon font box");
    h.click_at(font_pos);
    h.idle_frame();

    // Selection must still hold "Line 2", and the font search box must own focus.
    assert!(
        egui::Popup::is_any_open(&h.ctx),
        "ribbon Font popup should be open"
    );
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
    let focused_while_open = h.ctx.memory(|m| m.focused());
    assert!(
        focused_while_open.is_some() && focused_while_open != Some(edit_id),
        "font search box (not canvas TextEdit) should own keyboard focus, got {focused_while_open:?}"
    );

    // Typing into the open popup must filter fonts without editing the slide text.
    h.type_text("montserrat semibold");
    h.idle_frame();
    assert_eq!(
        h.editor.ui.properties.system_font_search,
        "montserrat semibold"
    );
    assert_eq!(
        h.editor.ui.inline_edit.as_ref().expect("edit").buffer,
        "Line 1\nLine 2",
        "typing in font search must not alter the inline edit buffer"
    );

    // Click the weight row directly inside the open Ribbon Font popup.
    let row = h
        .find_text("Montserrat SemiBold")
        .expect("Montserrat SemiBold row in open Ribbon Font popup");
    h.click_at(row);
    h.idle_frame();
    h.idle_frame();

    assert!(
        !egui::Popup::is_any_open(&h.ctx),
        "picking a font weight closes the popup"
    );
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

    // Selection must be restored both in inline_edit_selection and in canvas TextEdit state.
    assert_eq!(
        h.editor.ui.inline_edit_selection.as_ref().and_then(|s| s.2),
        Some((7, 13))
    );
    let restored_range = egui::TextEdit::load_state(&h.ctx, edit_id)
        .and_then(|s| s.cursor.char_range())
        .map(|cr| {
            let r = cr.as_sorted_char_range();
            (r.start.0, r.end.0)
        });
    assert_eq!(
        restored_range,
        Some((7, 13)),
        "canvas TextEdit cursor range must be restored to Line 2 after closing popup"
    );

    // Clicking back inside the unfocused canvas TextEdit must place a new caret
    // without re-applying the stale (7, 13) selection.
    let right = h.right_panel_rect();
    h.click_at(pos2(right.right() - 8.0, right.top() + 44.0));
    h.idle_frame();
    assert!(
        !egui::Popup::is_any_open(&h.ctx),
        "no popup should be open after clicking right panel margin"
    );
    assert!(
        !h.ctx.memory(|m| m.has_focus(edit_id)),
        "canvas TextEdit should yield focus when right panel is clicked"
    );
    assert_eq!(
        h.editor.ui.inline_edit_selection.as_ref().and_then(|s| s.2),
        Some((7, 13)),
        "selection stays remembered while unfocused"
    );
    let central = h.central_panel_rect();
    let canvas_text_box = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::MultilineTextInput
                && central.contains(w.bounds.center())
        })
        .map(|w| pos2(w.bounds.left() + 8.0, w.bounds.top() + 10.0))
        .unwrap_or(title_pos);
    h.click_at(canvas_text_box);
    h.idle_frame();
    assert!(
        h.ctx.memory(|m| m.has_focus(edit_id)),
        "clicking back inside canvas TextEdit re-focuses it"
    );
    assert_eq!(
        h.editor.ui.inline_edit_selection.as_ref().and_then(|s| s.2),
        None,
        "clicking back inside TextEdit must collapse to a new caret, not restore (7, 13)"
    );

    // One undo reverts both the initial flush and weight change together.
    h.editor.run("edit.undo", serde_json::json!({}));
    h.idle_frame();
    let (undone_text, style_after, runs_after, _) = title_parts(&h);
    assert_eq!(undone_text, "Workplace Safety Basics");
    assert!(
        runs_after.is_empty()
            || weight_of_substring(&style_after, &runs_after, "Workplace") != Some(600),
        "one undo should revert the weight change"
    );
}

#[test]
fn m101_56_ribbon_bullets_and_colour_keep_two_line_selection() {
    let mut h = harness();
    enter_two_line_edit_with_line2_selected(&mut h);

    let ribbon_rect = h.editor.ui.ribbon.rect;
    let rev_before_bullets = h.editor.session.revision;

    // Click the real Ribbon Bullets ▾ dropdown arrow.
    let bullets_arrow = widget_center_in(&h, "Bullets options", ribbon_rect);
    h.click_at(bullets_arrow);
    h.idle_frame();
    assert!(
        egui::Popup::is_any_open(&h.ctx),
        "Bullets ▾ popup must open"
    );
    assert_eq!(
        h.editor.ui.inline_edit_selection.as_ref().and_then(|s| s.2),
        Some((7, 13)),
        "opening Bullets ▾ popup must keep Line 2 selected"
    );

    // Click a real bullet style tile inside the open Bullets ▾ popup.
    let bullet_tile = h
        .find_text_last("Item")
        .expect("bullet sample tile inside open Bullets ▾ popup");
    h.click_at(bullet_tile);
    h.idle_frame();
    h.idle_frame();

    let (_, _, _, paras) = title_parts(&h);
    let p0 = paras.first().map(|p| p.list).unwrap_or(ListKind::None);
    let p1 = paras.get(1).map(|p| p.list).unwrap_or(ListKind::None);
    assert_eq!(p0, ListKind::None, "Line 1 must not get bullets");
    assert_eq!(p1, ListKind::Bullet, "Line 2 must get bullets");
    assert_eq!(h.editor.session.revision, rev_before_bullets + 1);
    assert_eq!(
        h.editor.ui.inline_edit_selection.as_ref().and_then(|s| s.2),
        Some((7, 13)),
        "Line 2 must stay selected after applying Bullets"
    );

    // Click the real Ribbon Font Colour ▾ dropdown arrow and pick a swatch inside it.
    let rev_before_color = h.editor.session.revision;
    let color_arrow = widget_center_in(&h, "Font Colour options", ribbon_rect);
    h.click_at(color_arrow);
    h.idle_frame();
    assert!(
        egui::Popup::is_any_open(&h.ctx),
        "Font Colour ▾ popup must open"
    );
    assert_eq!(
        h.editor.ui.inline_edit_selection.as_ref().and_then(|s| s.2),
        Some((7, 13)),
        "opening Font Colour ▾ popup must keep Line 2 selected"
    );
    let (_, orig_style, _, _) = title_parts(&h);
    let orig_hex = orig_style.color.0.to_uppercase();
    let accent_swatch = h
        .last_widgets
        .iter()
        .rev()
        .find(|w| {
            w.label.as_deref().is_some_and(|l| {
                l.contains(" (#")
                    && l.split(" (#")
                        .nth(1)
                        .and_then(|s| s.strip_suffix(')'))
                        .is_some_and(|hex| format!("#{}", hex.to_uppercase()) != orig_hex)
            })
        })
        .expect("theme/palette colour swatch in open Font Colour popup");
    let expected_hex = accent_swatch
        .label
        .as_deref()
        .and_then(|l| l.split('(').nth(1))
        .and_then(|s| s.strip_suffix(')'))
        .expect("swatch hex")
        .to_uppercase();
    let swatch_pos = accent_swatch.bounds.center();
    h.click_at(swatch_pos);
    h.idle_frame();
    h.idle_frame();

    let (_, style, runs, _) = title_parts(&h);
    let line2_span = char_span_of(&runs, "Line 2");
    let line1_span = char_span_of(&runs, "Line 1");
    let line2_color = crate::properties::style_for_range(&runs, &style, line2_span).4;
    let line1_color = crate::properties::style_for_range(&runs, &style, line1_span).4;
    assert_eq!(line2_color.to_uppercase(), expected_hex);
    assert_ne!(line1_color.to_uppercase(), expected_hex);
    assert_eq!(h.editor.session.revision, rev_before_color + 1);
    assert_eq!(
        h.editor.ui.inline_edit_selection.as_ref().and_then(|s| s.2),
        Some((7, 13)),
        "Line 2 must stay selected after applying Font Colour"
    );
}

#[test]
fn m101_56_inspector_and_text_panel_apply_font_weight_and_bullets_to_selected_line_only() {
    let mut h = harness_with_montserrat();
    enter_two_line_edit_with_line2_selected(&mut h);
    let rev_before_weight = h.editor.session.revision;

    // Apply Weight directly from the Format Inspector Weight dropdown.
    let right = h.right_panel_rect();
    let weight_combo = scroll_until_text(&mut h, "Bold (700)", right);
    h.click_at(weight_combo);
    h.idle_frame();
    let semibold = h
        .find_text_last("Semibold (600)")
        .expect("Semibold (600) option in Weight combo");
    h.click_at(semibold);
    h.idle_frame();

    let (text, style, runs, _) = title_parts(&h);
    assert_eq!(text, "Line 1\nLine 2");
    assert_eq!(
        weight_of_substring(&style, &runs, "Line 2"),
        Some(600),
        "Format Inspector Weight must apply SemiBold to Line 2"
    );
    assert_ne!(
        weight_of_substring(&style, &runs, "Line 1"),
        Some(600),
        "Format Inspector Weight must leave Line 1 unchanged"
    );
    assert_eq!(
        h.editor.session.revision,
        rev_before_weight + 1,
        "dirty flush + Weight must be one undo step"
    );

    // One undo reverts both flush and Weight together.
    h.editor.run("edit.undo", serde_json::json!({}));
    h.idle_frame();
    let (undone_text, _, _, _) = title_parts(&h);
    assert_eq!(undone_text, "Workplace Safety Basics");

    // Re-enter dirty two-line inline edit with Line 2 selected and apply Bullets.
    if h.editor.ui.inline_edit.is_some() {
        h.press(Key::Escape, Modifiers::NONE);
        h.idle_frame();
    }
    enter_two_line_edit_with_line2_selected(&mut h);
    let rev_before_bullets = h.editor.session.revision;
    let bullets_btn = scroll_until_text(&mut h, "Bullets", right);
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
        rev_before_bullets + 1,
        "dirty flush + bullets must be one undo step"
    );

    // One undo reverts both flush and bullets together.
    h.editor.run("edit.undo", serde_json::json!({}));
    h.idle_frame();
    let (undone_text, _, _, undone_paras) = title_parts(&h);
    assert_eq!(undone_text, "Workplace Safety Basics");
    assert!(undone_paras.iter().all(|p| p.list == ListKind::None));

    // Verify caret-only (inline_range == None, caret on Line 2) targets only paragraph 1.
    if h.editor.ui.inline_edit.is_some() {
        h.press(Key::Escape, Modifiers::NONE);
        h.idle_frame();
    }
    enter_two_line_edit_with_line2_selected(&mut h);
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    let caret_sel = h
        .editor
        .ui
        .inline_edit_selection
        .clone()
        .expect("caret selection");
    assert_eq!(caret_sel.2, None, "caret-only should have no range");
    assert!(caret_sel.3 >= 7, "caret should sit on Line 2");
    let bullets_btn = scroll_until_text(&mut h, "Bullets", right);
    h.click_at(bullets_btn);
    h.idle_frame();
    let (_, _, _, caret_paras) = title_parts(&h);
    assert_eq!(
        caret_paras
            .first()
            .map(|p| p.list)
            .unwrap_or(ListKind::None),
        ListKind::None,
        "caret-only on Line 2 must not add bullets to paragraph 0"
    );
    assert_eq!(
        caret_paras.get(1).map(|p| p.list).unwrap_or(ListKind::None),
        ListKind::Bullet,
        "caret-only on Line 2 must add bullets to paragraph 1"
    );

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

    let ribbon_rect = h.editor.ui.ribbon.rect;

    // 1. Drive Ribbon Font Size dropdown -> pick 24.
    let size_box = widget_center_in(&h, "Font size", ribbon_rect);
    h.click_at(size_box);
    h.idle_frame();
    assert!(egui::Popup::is_any_open(&h.ctx), "Font size popup opens");
    let size_label = crate::text_units::TextUnit::Pixels.format(24.0);
    let size_24 = h
        .find_text_last(&size_label)
        .unwrap_or_else(|| panic!("'{size_label}' option in Font size menu"));
    h.click_at(size_24);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        h.editor.ui.inline_edit_selection.as_ref().and_then(|s| s.2),
        Some((7, 13)),
        "Line 2 must stay selected after Ribbon Font size"
    );

    // 2. Drive Ribbon Highlight ▾ dropdown -> pick Yellow (#FFFF00).
    let highlight_arrow = widget_center_in(&h, "Highlight options", ribbon_rect);
    h.click_at(highlight_arrow);
    h.idle_frame();
    assert!(egui::Popup::is_any_open(&h.ctx), "Highlight ▾ popup opens");
    let yellow_swatch = widget_center_any(&h, "Yellow (#FFFF00)");
    h.click_at(yellow_swatch);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        h.editor.ui.inline_edit_selection.as_ref().and_then(|s| s.2),
        Some((7, 13)),
        "Line 2 must stay selected after Ribbon Highlight"
    );

    // 3. Drive Ribbon Change Case dropdown -> pick UPPERCASE.
    let case_btn = widget_center_in(&h, "Change Case", ribbon_rect);
    h.click_at(case_btn);
    h.idle_frame();
    assert!(egui::Popup::is_any_open(&h.ctx), "Change Case popup opens");
    let upper = h
        .find_text_last("UPPERCASE")
        .expect("UPPERCASE item in Change Case popup");
    h.click_at(upper);
    h.idle_frame();
    h.idle_frame();

    let (text, style, runs, _) = title_parts(&h);
    assert_eq!(text, "Line 1\nLINE 2", "only Line 2 should be uppercased");
    let l1_span = char_span_of(&runs, "Line 1");
    let l2_span = char_span_of(&runs, "LINE 2");
    let l1_size = crate::properties::style_for_range(&runs, &style, l1_span).3;
    let l2_size = crate::properties::style_for_range(&runs, &style, l2_span).3;
    assert_eq!(l2_size, 24.0, "Line 2 should have size 24");
    assert_ne!(l1_size, 24.0, "Line 1 must keep original size");
    assert_eq!(
        highlight_of_substring(&runs, "LINE 2").as_deref(),
        Some("#FFFF00"),
        "Line 2 should have Yellow highlight"
    );
    assert_eq!(
        highlight_of_substring(&runs, "Line 1"),
        None,
        "Line 1 must have no highlight"
    );
}

#[test]
fn m101_56_escape_closes_ribbon_popup_without_exiting_inline_edit() {
    let mut h = harness();
    enter_two_line_edit_with_line2_selected(&mut h);

    let ribbon_rect = h.editor.ui.ribbon.rect;
    let font_pos = h
        .find_text_in("Inter Bold", ribbon_rect)
        .expect("ribbon font box");
    h.click_at(font_pos);
    h.idle_frame();
    assert!(
        egui::Popup::is_any_open(&h.ctx),
        "ribbon Font popup should be open"
    );

    // Pressing Escape must close only the popup, keeping inline edit and selection alive.
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert!(
        !egui::Popup::is_any_open(&h.ctx),
        "Escape should close the ribbon popup"
    );
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "Escape closing a ribbon popup must not exit inline edit"
    );
    assert_eq!(
        h.editor.ui.inline_edit_selection.as_ref().and_then(|s| s.2),
        Some((7, 13)),
        "selection must stay on Line 2 after Escape closes the ribbon popup"
    );
}

#[test]
fn m101_56_state_edit_weighted_system_font_routes_to_patch_state() {
    use coursecraft_render::SystemFontData;
    use std::sync::Arc;

    struct WeightedSystemProvider;
    impl crate::SystemFontProvider for WeightedSystemProvider {
        fn load_face(
            &self,
            _: &str,
            _: coursecraft_course::FontStyle,
        ) -> Option<(coursecraft_course::FontStyle, SystemFontData)> {
            None
        }
        fn weights(&self, family: &str, italic: bool) -> Vec<u16> {
            if !italic && family == "Installed Display" {
                vec![400, 600, 700]
            } else {
                Vec::new()
            }
        }
    }

    let mut h = harness();
    h.editor
        .run(
            "object.add_state",
            serde_json::json!({
                "slide": "s-intro",
                "object": "title",
                "state": { "name": "Hover" }
            }),
        )
        .expect("add Hover state");
    h.editor.enter_edit_state("s-intro", "title", "Hover");
    h.editor
        .set_system_font_provider(Some(Arc::new(WeightedSystemProvider)));
    h.editor.ui.system_fonts = Some(vec![crate::SystemFontChoice {
        name: "Installed Display".to_owned(),
        embedding_restricted: false,
    }]);
    h.idle_frame();

    // Open the Format Inspector font picker and click the weighted system font row.
    let right = h.right_panel_rect();
    let font_btn = scroll_until_text(&mut h, "Inter Bold", right);
    h.click_at(font_btn);
    h.idle_frame();
    h.type_text("installed display semibold");
    h.idle_frame();
    let row = h
        .find_text("Installed Display SemiBold")
        .expect("weighted system font row in inspector picker");
    let requests = h.click_at_requests(row);

    let weighted_req = requests.iter().find_map(|r| match r {
        crate::EditorRequest::AddWeightedSystemFont {
            family,
            weight,
            steps,
        } => Some((family.as_str(), *weight, steps)),
        _ => None,
    });
    let (family, weight, steps) =
        weighted_req.expect("picking weighted system font emits AddWeightedSystemFont");
    assert_eq!(family, "Installed Display");
    assert_eq!(weight, 600);
    assert!(
        steps.iter().any(|(cmd, params)| {
            cmd == "object.patch_state"
                && params["object"].as_str() == Some("title")
                && params["name"].as_str() == Some("Hover")
        }),
        "weighted system font in state edit mode must route to object.patch_state, got {steps:?}"
    );
    assert!(
        !steps.iter().any(|(cmd, _)| cmd == "text.style_range"),
        "weighted system font in state edit mode must not mutate base object via text.style_range"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m101_56_dirty_inline_family_only_non_400_system_font_embeds_in_one_undo() {
    // `crates/render/fonts` contains only Inter-Medium (500) and Inter-SemiBold (600) — no 400.
    let folder = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../render/fonts");
    let index = coursecraft_media::system_fonts::SystemFontIndex::from_folders(&[folder]);
    let found = index
        .find_family("Inter")
        .expect("bundled Inter faces in render/fonts");
    assert!(
        found.faces.iter().all(|f| f.weight != 400),
        "test requires a non-400-only system font family"
    );

    let mut h = harness();
    // Switch the title to Georgia first so picking "Inter" from system_fonts triggers AddSystemFont.
    h.editor
        .run(
            "text.style_range",
            serde_json::json!({
                "slide": "s-intro",
                "object": "title",
                "start": 0,
                "end": 0,
                "font": "Georgia"
            }),
        )
        .expect("set Georgia");
    h.editor.ui.system_fonts = Some(vec![crate::SystemFontChoice {
        name: "DisplayOnly".to_owned(),
        embedding_restricted: false,
    }]);
    h.idle_frame();

    enter_two_line_edit_with_line2_selected(&mut h);
    let rev_before = h.editor.session.revision;

    // Pick family-only "DisplayOnly" (no weight) from Format Inspector while inline edit is dirty.
    let right = h.right_panel_rect();
    let font_btn = scroll_until_text(&mut h, "Georgia Bold", right);
    h.click_at(font_btn);
    h.idle_frame();
    h.type_text("DisplayOnly");
    h.idle_frame();
    let row = h
        .find_text_last("DisplayOnly")
        .expect("family-only DisplayOnly row in inspector picker");
    let requests = h.click_at_requests(row);

    let (family, weight, mut steps) = requests
        .into_iter()
        .find_map(|r| match r {
            crate::EditorRequest::AddWeightedSystemFont {
                family,
                weight,
                steps,
            } => Some((family, weight, steps)),
            _ => None,
        })
        .expect("dirty inline family-only system font pick emits AddWeightedSystemFont");
    assert_eq!(family, "DisplayOnly");
    assert_eq!(
        weight, 0,
        "family-only pick must not force weight 400 on a non-400-only family"
    );

    // Run `apply_installed_font_weight` against the real non-400-only "Inter" family
    // in `crates/render/fonts` using the emitted `weight` (0) and rewritten steps.
    for (_, params) in &mut steps {
        if params.get("font").and_then(serde_json::Value::as_str) == Some("DisplayOnly") {
            params["font"] = serde_json::json!("Inter");
        }
    }
    h.editor
        .apply_installed_font_weight(&index, "Inter", weight, steps);
    h.idle_frame();

    assert!(
        h.editor
            .session
            .course
            .fonts
            .iter()
            .any(|f| f.family.eq_ignore_ascii_case("Inter")),
        "non-400-only system font must embed cleanly without failing"
    );
    let (text, style, runs, _) = title_parts(&h);
    assert_eq!(text, "Line 1\nLine 2");
    let l1_font = font_of_substring(&style, &runs, "Line 1");
    let l2_font = font_of_substring(&style, &runs, "Line 2");
    assert_eq!(
        l2_font.as_deref(),
        Some("Inter"),
        "Line 2 should receive Inter"
    );
    assert_eq!(
        l1_font.as_deref(),
        Some("Georgia"),
        "Line 1 should remain Georgia"
    );
    assert_eq!(
        h.editor.session.revision,
        rev_before + 1,
        "embed + flush + style must share one undo step"
    );
}

#[test]
fn m101_56_tab_stops_targets_inline_selection_over_stale_inspector_caret() {
    let mut h = harness();
    // Open Panel::Text and click inside its "Text content" box so prop_text_body
    // has a stored empty TextEditState at paragraph 0.
    crate::panels::open_at(
        &mut h.editor,
        crate::dock::Panel::Text,
        Some(crate::panels::Section::Font),
    );
    h.idle_frame();
    let body_pos = h
        .find_text_last("Workplace Safety Basics")
        .expect("Text content box in Panel::Text");
    h.click_at(body_pos);
    h.idle_frame();

    // Verify Panel::Text's prop_text_body now holds a stored TextEditState,
    // then close the floating window briefly so we can double-click the canvas title.
    let text_panel_body_id = egui::Id::unique(("prop_text_body", "text@text_panel"));
    assert!(
        egui::TextEdit::load_state(&h.ctx, text_panel_body_id)
            .and_then(|s| s.cursor.char_range())
            .is_some(),
        "Panel::Text Text content box should have a stored caret in egui memory"
    );
    crate::panels::close(&mut h.editor, crate::dock::Panel::Text);
    h.idle_frame();

    // Now enter inline edit on canvas, type two lines, and select Line 2 (paragraph 1).
    enter_two_line_edit_with_line2_selected(&mut h);

    // Reopen Panel::Text at Paragraph so Tab stops and "+ Add" are visible, then click "+ Add".
    crate::panels::open_at(
        &mut h.editor,
        crate::dock::Panel::Text,
        Some(crate::panels::Section::Paragraph),
    );
    h.idle_frame();
    let add_tab = h
        .find_text_last("+ Add")
        .expect("+ Add tab stop button in Panel::Text");
    h.click_at(add_tab);
    h.idle_frame();

    let (text, _, _, paras) = title_parts(&h);
    assert_eq!(text, "Line 1\nLine 2");
    assert!(
        paras
            .first()
            .map(|p| p.tab_stops.is_empty())
            .unwrap_or(true),
        "paragraph 0 must not receive the tab stop despite stale prop_text_body caret"
    );
    assert!(
        paras.get(1).is_some_and(|p| !p.tab_stops.is_empty()),
        "paragraph 1 (active inline selection) must receive the new tab stop"
    );
}

#[test]
#[ignore = "M103 s5: hunt bug, fixed in step s5"]
fn hunt0170_c_paragraph_command_skips_trailing_empty_paragraph_in_selection() {
    let mut h = harness();
    let buffer = "Line 1\n\nLine 3";
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "s-intro".into(),
        object: "title".into(),
        original: "Workplace Safety Basics".into(),
        buffer: buffer.into(),
        is_button: false,
        is_shape: false,
        cell: None,
        just_entered: false,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: h.editor.session.revision,
        state_name: None,
        extra_id: None,
    });
    // Select paragraphs 1 and the empty paragraph 2: chars 0..8 of "Line 1\n\nLine 3".
    h.editor.ui.inline_edit_selection = Some(("s-intro".into(), "title".into(), Some((0, 8)), 8));
    h.idle_frame();
    assert!(
        crate::text_format::apply(
            &mut h.editor,
            &crate::text_format::Change::List(ListKind::Bullet)
        ),
        "bullets should apply to the selected paragraphs"
    );
    let (text, _, _, paras) = title_parts(&h);
    assert_eq!(text, buffer);
    let p0 = paras.first().map(|p| p.list).unwrap_or(ListKind::None);
    let p1 = paras.get(1).map(|p| p.list).unwrap_or(ListKind::None);
    assert_eq!(p0, ListKind::Bullet, "paragraph 0 is selected");
    assert_eq!(
        p1,
        ListKind::Bullet,
        "the selected empty paragraph 2 was skipped: {paras:?}"
    );
}

#[test]
fn hunt0170_c_delete_object_and_switch_slide_while_font_popup_open() {
    let mut h = harness_with_montserrat();
    enter_two_line_edit_with_line2_selected(&mut h);
    let ribbon_rect = h.editor.ui.ribbon.rect;
    let font_pos = h
        .find_text_in("Inter Bold", ribbon_rect)
        .expect("ribbon font box");
    h.click_at(font_pos);
    h.idle_frame();
    assert!(egui::Popup::is_any_open(&h.ctx), "font popup open");

    // Delete the object being edited while the font list is open.
    let res = h.editor.run(
        "object.delete",
        serde_json::json!({ "slide": "s-intro", "object": "title" }),
    );
    assert!(res.is_some(), "object.delete ran");
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor.ui.inline_edit.is_none()
            || h.editor.ui.inline_edit.as_ref().map(|e| e.object.as_str()) != Some("title"),
        "deleted object must not stay in inline edit"
    );

    // Re-open an inline edit, open the font list, then switch slides under it.
    let mut h = harness_with_montserrat();
    enter_two_line_edit_with_line2_selected(&mut h);
    let font_pos = h
        .find_text_in("Inter Bold", h.editor.ui.ribbon.rect)
        .expect("ribbon font box");
    h.click_at(font_pos);
    h.idle_frame();
    assert!(egui::Popup::is_any_open(&h.ctx), "font popup open");
    h.editor.selection = crate::Selection::new("s-tabs");
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor.ui.inline_edit.is_none(),
        "switching slides commits the inline edit"
    );
    // The remembered selection must not leak onto the other slide's object with the same id.
    if let Some((slide, object, ..)) = h.editor.ui.inline_edit_selection.as_ref() {
        assert!(
            slide != "s-tabs" || object != "title",
            "stale selection from s-intro leaked"
        );
    }
}
