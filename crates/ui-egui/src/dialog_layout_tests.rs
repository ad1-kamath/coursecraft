//! The shared dialog frame: place, corners, title bar, footer order and side categories.

use crate::dialog::{
    Action, Actions, CATEGORY_WIDTH, Category, DIALOG_LARGE, DIALOG_LARGE_HEIGHT, DIALOG_MARGIN,
    DIALOG_SMALL, DIALOG_WIDE, Dialog, TITLE_BAR_HEIGHT, confirm, dialog_area,
};
use coursecraft_render::Icon;
use egui::{Context, Event, Id, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};

const SMALL_SCREEN: egui::Vec2 = vec2(1366.0, 768.0);

fn context() -> Context {
    let ctx = Context::default();
    coursecraft_render::apply_style(&ctx, coursecraft_render::ThemeMode::Dark);
    ctx
}

fn frame<R>(ctx: &Context, events: Vec<Event>, draw: impl FnOnce(&Context) -> R) -> R {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SMALL_SCREEN)),
        events,
        ..Default::default()
    };
    let mut draw = Some(draw);
    let mut result = None;
    let output = ctx.run_ui(raw, |ui| {
        if let Some(draw) = draw.take() {
            result = Some(draw(ui.ctx()));
        }
    });
    output.drop_without_applying_deltas();
    result.expect("drawn")
}

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn click(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn rect_of(ctx: &Context, id: Id) -> Rect {
    ctx.memory(|m| m.area_rect(id)).expect("dialog rect")
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    First,
    Second,
    Third,
}

fn parts() -> [Category<'static, Part>; 3] {
    [
        Category::new(Part::First, Icon::Gear, "First"),
        Category::new(Part::Second, Icon::Palette, "Second"),
        Category::new(Part::Third, Icon::List, "Third"),
    ]
}

fn categories_dialog(ctx: &Context, part: &mut Part, body_left: &mut f32) {
    Dialog::new("Parts")
        .id(Id::unique("parts"))
        .width(DIALOG_LARGE)
        .height(DIALOG_LARGE_HEIGHT)
        .show_with_footer(ctx, |dialog| {
            dialog.categories(part, &parts(), |dialog, part| {
                dialog.body(|ui| {
                    *body_left = ui.min_rect().min.x;
                    // The three parts have very different heights.
                    let rows = match part {
                        Part::First => 1,
                        Part::Second => 12,
                        Part::Third => 200,
                    };
                    for i in 0..rows {
                        ui.label(format!("Row {i}"));
                    }
                });
            });
            dialog.actions(Actions::close());
        });
}

#[test]
fn a_dialog_opens_in_the_middle_with_the_width_it_asked_for() {
    let ctx = context();
    let id = Id::unique("ask");
    for _ in 0..4 {
        frame(&ctx, vec![], |ctx| {
            confirm(
                ctx,
                id,
                "Delete scene",
                "The scene has 4 slides.",
                Actions::new().cancel("Cancel").danger("Delete scene"),
            )
        });
    }
    let rect = rect_of(&ctx, id);
    let area = dialog_area(&ctx);
    assert!((rect.width() - DIALOG_SMALL).abs() < 3.0, "{rect:?}");
    assert!(
        (rect.center() - area.center()).length() < 3.0,
        "{rect:?} in {area:?}"
    );
    assert!(rect.height() < 220.0, "a question stays small: {rect:?}");
}

#[test]
fn the_dialog_keeps_its_size_when_the_category_changes() {
    let ctx = context();
    let mut left = 0.0;
    let mut sizes = Vec::new();
    for mut part in [Part::First, Part::Second, Part::Third] {
        for _ in 0..3 {
            frame(&ctx, vec![], |ctx| {
                categories_dialog(ctx, &mut part, &mut left);
            });
        }
        let rect = rect_of(&ctx, Id::unique("parts"));
        assert!(dialog_area(&ctx).contains_rect(rect), "{rect:?}");
        assert!(
            (left - (rect.min.x + CATEGORY_WIDTH + DIALOG_MARGIN)).abs() < 3.0,
            "the content starts right of the column: {left} in {rect:?}"
        );
        sizes.push(rect);
    }
    assert_eq!(sizes.first(), sizes.get(1));
    assert_eq!(sizes.first(), sizes.get(2));
}

#[test]
fn the_keyboard_moves_through_the_categories() {
    let ctx = context();
    let mut part = Part::First;
    let mut left = 0.0;
    let mut run = |events: Vec<Event>, part: &mut Part| {
        frame(&ctx, events, |ctx| categories_dialog(ctx, part, &mut left));
    };
    run(vec![], &mut part);
    run(vec![], &mut part);
    let rect = rect_of(&ctx, Id::unique("parts"));
    let second = pos2(
        rect.min.x + 60.0,
        rect.min.y + TITLE_BAR_HEIGHT + 8.0 + 34.0 + 16.0,
    );
    run(vec![Event::PointerMoved(second)], &mut part);
    run(vec![click(second, true)], &mut part);
    run(vec![click(second, false)], &mut part);
    run(vec![], &mut part);
    assert_eq!(part, Part::Second, "a click picks a category");
    // Clicking gives the row the keyboard focus, or Tab does.
    if ctx.memory(|m| m.focused()).is_none() {
        run(vec![key(Key::Tab)], &mut part);
        run(vec![], &mut part);
    }
    run(vec![key(Key::ArrowDown)], &mut part);
    assert_eq!(part, Part::Third);
    run(vec![key(Key::ArrowDown)], &mut part);
    assert_eq!(part, Part::Third, "the last category is the end");
    run(vec![key(Key::Home)], &mut part);
    assert_eq!(part, Part::First);
}

#[test]
fn footer_buttons_stand_at_the_right_with_the_primary_last() {
    let ctx = context();
    let id = Id::unique("order");
    let mut rects = Vec::new();
    for _ in 0..3 {
        rects = frame(&ctx, vec![], |ctx| {
            Dialog::new("Order")
                .id(id)
                .width(DIALOG_LARGE)
                .show_with_footer(ctx, |dialog| {
                    dialog.body(|ui| ui.label("Text"));
                    dialog.actions(
                        Actions::new()
                            .primary("Apply")
                            .cancel("Cancel")
                            .other("Export file…"),
                    );
                    [Action::Other(0), Action::Cancel, Action::Primary]
                        .iter()
                        .filter_map(|a| dialog.action_rect(*a))
                        .collect::<Vec<_>>()
                })
                .and_then(|r| r.inner)
                .expect("shown")
        });
    }
    for button in &rects {
        assert_eq!(
            button.y_range(),
            rects[0].y_range(),
            "every button of the footer has the same top and height"
        );
    }
    let rect = rect_of(&ctx, id);
    let [other, cancel, primary] = rects.as_slice() else {
        panic!("three buttons: {rects:?}");
    };
    assert!(other.max.x < cancel.min.x && cancel.max.x < primary.min.x);
    assert!((primary.max.x - (rect.max.x - DIALOG_MARGIN)).abs() < 3.0);
}

#[test]
fn the_title_bar_moves_the_dialog_and_closes_it() {
    let ctx = context();
    let id = Id::unique("moved");
    let mut open = true;
    let run = |events: Vec<Event>, open: &mut bool| {
        frame(&ctx, events, |ctx| {
            Dialog::new("Moved")
                .id(id)
                .open(open)
                .width(DIALOG_SMALL)
                .show(ctx, |ui| ui.label("Text"));
        });
        rect_of(&ctx, id)
    };
    run(vec![], &mut open);
    run(vec![], &mut open);
    let before = run(vec![], &mut open);
    let grip = before.min + vec2(60.0, 18.0);
    run(vec![Event::PointerMoved(grip)], &mut open);
    run(vec![click(grip, true)], &mut open);
    for step in 1..=4 {
        run(
            vec![Event::PointerMoved(grip + vec2(-10.0, 5.0) * step as f32)],
            &mut open,
        );
    }
    run(vec![click(grip + vec2(-40.0, 20.0), false)], &mut open);
    let after = run(vec![], &mut open);
    assert!(
        (after.min - before.min - vec2(-40.0, 20.0)).length() < 12.0,
        "{before:?} to {after:?}"
    );
    let close = pos2(after.max.x - 20.0, after.min.y + TITLE_BAR_HEIGHT * 0.5);
    run(vec![Event::PointerMoved(close)], &mut open);
    run(vec![click(close, true)], &mut open);
    run(vec![click(close, false)], &mut open);
    assert!(!open, "the close button closes it");
}

/// A dialog opens at its final size and place: it must not jump on its first frames.
#[test]
fn a_dialog_does_not_jump_after_it_opens() {
    let mut h = crate::test_harness::TestHarness::new_with_size(
        coursecraft_course::Course::from_json(include_str!(
            "../../../examples/hello-course/course.json"
        ))
        .expect("example"),
        (1366.0, 768.0),
    );
    h.idle_frame();
    h.editor.open_preferences();
    h.idle_frame();
    let first = h.find_text("Preferences");
    for _ in 0..4 {
        h.idle_frame();
    }
    assert!(first.is_some());
    assert_eq!(first, h.find_text("Preferences"));
}

/// Every setting of the Preferences window, in the category that holds it.
#[test]
fn preferences_keeps_every_setting() {
    use crate::preferences::PrefsTab;
    let mut h = crate::test_harness::TestHarness::new_with_size(
        coursecraft_course::Course::from_json(include_str!(
            "../../../examples/hello-course/course.json"
        ))
        .expect("example"),
        (1366.0, 768.0),
    );
    h.editor.open_preferences();
    for (tab, labels) in [
        (
            PrefsTab::General,
            &["Your name", "Slide size", "Width and height"][..],
        ),
        (PrefsTab::Appearance, &["Theme", "Ribbon", "Docked panels"]),
        (
            PrefsTab::Editing,
            &[
                "Check spelling as you type",
                "Text size unit",
                "Preview choices on hover",
            ],
        ),
        (PrefsTab::Saving, &["Autosave every", "Versions to keep"]),
        (PrefsTab::Performance, &["Performance"]),
        (PrefsTab::Language, &["Interface language"]),
    ] {
        h.editor.ui.prefs.tab = tab;
        h.idle_frame();
        for label in labels {
            assert!(h.find_text(label).is_some(), "{label} is in {tab:?}");
        }
    }
}

#[test]
fn a_disabled_category_cannot_be_chosen() {
    let ctx = context();
    let id = Id::unique("disabled part");
    let mut part = Part::First;
    let run = |events: Vec<Event>, part: &mut Part| {
        frame(&ctx, events, |ctx| {
            Dialog::new("Parts")
                .id(id)
                .width(DIALOG_LARGE)
                .height(DIALOG_LARGE_HEIGHT)
                .show_with_footer(ctx, |dialog| {
                    let list = parts().map(|c| c.enabled(c.key != Part::Second, "Not now"));
                    dialog.categories(part, &list, |dialog, _| dialog.body(|ui| ui.label("Text")));
                });
        });
    };
    run(vec![], &mut part);
    run(vec![], &mut part);
    let rect = rect_of(&ctx, id);
    let second = pos2(
        rect.min.x + 60.0,
        rect.min.y + TITLE_BAR_HEIGHT + 8.0 + 34.0 + 16.0,
    );
    run(vec![Event::PointerMoved(second)], &mut part);
    run(vec![click(second, true)], &mut part);
    run(vec![click(second, false)], &mut part);
    run(vec![], &mut part);
    assert_eq!(part, Part::First);
}

#[test]
fn a_preview_stands_beside_the_rows_and_goes_when_there_is_no_room() {
    let ctx = context();
    for (width, beside) in [(DIALOG_WIDE, true), (DIALOG_SMALL, false)] {
        let id = Id::unique(("beside", beside));
        let mut seen = (Rect::NOTHING, None);
        for _ in 0..3 {
            seen = (Rect::NOTHING, None);
            frame(&ctx, vec![], |ctx| {
                Dialog::new("Beside")
                    .id(id)
                    .width(width)
                    .height(DIALOG_LARGE_HEIGHT)
                    .show_with_footer(ctx, |dialog| {
                        dialog.body_beside(
                            &mut seen,
                            360.0,
                            |ui, seen| seen.0 = ui.max_rect(),
                            |ui, seen| seen.1 = Some(ui.max_rect()),
                        );
                        dialog.actions(Actions::close());
                    });
            });
        }
        assert_eq!(seen.1.is_some(), beside, "{width}");
        if let Some(preview) = seen.1 {
            assert!(preview.min.x > seen.0.max.x, "{seen:?}");
            assert!(rect_of(&ctx, id).contains_rect(preview), "{seen:?}");
        }
    }
}
