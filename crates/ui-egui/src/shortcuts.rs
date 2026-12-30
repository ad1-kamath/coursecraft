//! Keyboard shortcuts cheat sheet dialog.
//!
//! Opened via `?` (Shift+/) and `Help ▸ Keyboard shortcuts`.
//! Displays a two-column list grouped by menu category, showing action names and
//! platform-formatted keycap chips.

use std::borrow::Cow;

use coursecraft_engine::registry;
use coursecraft_render::{
    RADIUS_SM, SIZE_BODY, SIZE_CAPTION, SIZE_HEADING, SIZE_SMALL, dialog_shadow, palette,
    theme_mode,
};
use egui::{Area, CornerRadius, Id, Key, Modifiers, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

use crate::menu::shortcut_label;
use crate::{
    ActiveArea, BottomTab, Editor, EditorRequest, NudgeBurst, PublishPhase, ZoomLevel, alt_text,
    audio_editor, captions_editor, clipboard, document, find, menu, outline, record_narration,
    record_webcam, slides, spell_check, translate_ai, video_editor,
};
use serde_json::Value as Json;

/// Non-registry editor and shell actions that have a canonical keyboard shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    NewCourse,
    CloseCourse,
    OpenCourse,
    Save,
    SaveAs,
    Preferences,
    Publish,
    Cut,
    Copy,
    Paste,
    SelectAll,
    CheckSpelling,
    CourseMap,
    ZoomFit,
    ZoomIn,
    ZoomOut,
    PreviewThisSlide,
    PreviewFromHere,
    PreviewWholeCourse,
    FormatPainter,
    RenameSlide,
    CommandSearch,
    KeyboardShortcuts,
    Bold,
    Italic,
    Underline,
    InsertTextBox,
    InsertPicture,
}

/// Return the canonical raw shortcut string for a non-registry editor or shell action.
#[must_use]
pub const fn shortcut_for_action(action: ShortcutAction) -> &'static str {
    match action {
        ShortcutAction::NewCourse => {
            if cfg!(target_arch = "wasm32") {
                "Ctrl+Alt+N"
            } else {
                "Ctrl+N"
            }
        }
        ShortcutAction::CloseCourse => "Ctrl+W",
        ShortcutAction::OpenCourse => "Ctrl+O",
        ShortcutAction::Save => "Ctrl+S",
        ShortcutAction::SaveAs => "Ctrl+Shift+S",
        ShortcutAction::Preferences => "Ctrl+,",
        ShortcutAction::Publish => "Ctrl+Shift+P",
        ShortcutAction::Cut => "Ctrl+X",
        ShortcutAction::Copy => "Ctrl+C",
        ShortcutAction::Paste => "Ctrl+V",
        ShortcutAction::SelectAll => "Ctrl+A",
        ShortcutAction::CheckSpelling => "F7",
        ShortcutAction::CourseMap => "Ctrl+Shift+M",
        ShortcutAction::ZoomFit => "Ctrl+0",
        ShortcutAction::ZoomIn => "Ctrl+=",
        ShortcutAction::ZoomOut => "Ctrl+-",
        ShortcutAction::PreviewThisSlide => "F12",
        ShortcutAction::PreviewFromHere => "Ctrl+F12",
        ShortcutAction::PreviewWholeCourse => "Shift+F12",
        ShortcutAction::FormatPainter => "Ctrl+Alt+C",
        ShortcutAction::RenameSlide => "F2",
        ShortcutAction::CommandSearch => "Ctrl+K",
        ShortcutAction::KeyboardShortcuts => "?",
        ShortcutAction::Bold => "Ctrl+B",
        ShortcutAction::Italic => "Ctrl+I",
        ShortcutAction::Underline => "Ctrl+U",
        ShortcutAction::InsertTextBox => "Ctrl+T",
        ShortcutAction::InsertPicture => "Ctrl+J",
    }
}

/// Return the canonical raw shortcut string for a registry command id, if it defines one.
#[must_use]
pub fn shortcut_for_command(id: &str) -> Option<&'static str> {
    registry()
        .iter()
        .find(|cmd| cmd.id == id)
        .and_then(|cmd| cmd.shortcut)
}

/// A shortcut entry representing an action and its platform-aware key description.
pub(crate) struct ShortcutRow {
    pub(crate) action: &'static str,
    pub(crate) shortcut: Cow<'static, str>,
}

/// A group of shortcuts under a category header.
pub(crate) struct ShortcutGroup {
    pub(crate) category: &'static str,
    pub(crate) items: Vec<ShortcutRow>,
}

/// Dialog width in points with one column of shortcuts.
const DIALOG_WIDTH: f32 = 480.0;
/// Dialog width in points with two columns, on a window that has the room.
const DIALOG_WIDTH_TWO: f32 = 960.0;
/// Space between the two columns.
const COLUMN_GAP: f32 = 24.0;
/// Dialog height is capped at this fraction of the window height.
const DIALOG_MAX_HEIGHT_FRACTION: f32 = 0.8;
/// Height reserved for the pinned title, hint, and separator above the list.
const DIALOG_HEADER_HEIGHT: f32 = 82.0;
/// Height of one shortcut row.
const SHORTCUT_ROW_HEIGHT: f32 = 22.0;
/// Vertical gap between consecutive shortcut rows (`item_spacing.y`).
const SHORTCUT_ROW_GAP: f32 = 0.0;
/// Height of a category caption line.
const SHORTCUT_GROUP_HEADER_HEIGHT: f32 = 14.0;
/// Space above each category.
const SHORTCUT_GROUP_TOP_SPACE: f32 = 6.0;
/// Space below each category.
const SHORTCUT_GROUP_BOTTOM_SPACE: f32 = 4.0;

/// Show the modal keyboard shortcuts dialog if `editor.ui.show_shortcuts_dialog` is true.
pub fn show_shortcuts_dialog(editor: &mut Editor, ctx: &egui::Context) {
    if !editor.ui.show_shortcuts_dialog {
        return;
    }

    let p = palette(ctx);
    let mode = theme_mode(ctx);
    let screen_rect = ctx.content_rect();

    // Backdrop click-detector area (transparent, captures clicks outside dialog to close)
    let backdrop_id = Id::unique("shortcuts_backdrop");
    let mut close = false;

    // Check Escape key
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        close = true;
    }

    Area::new(backdrop_id)
        .order(egui::Order::Middle)
        .fixed_pos(screen_rect.min)
        .show(ctx, |ui| {
            ui.painter()
                .rect_filled(screen_rect, 0.0, crate::widgets::modal_backdrop_color(mode));
            let (_, response) = ui.allocate_exact_size(screen_rect.size(), Sense::click());
            if response.clicked() {
                close = true;
            }
        });

    let groups = build_shortcut_groups();
    let area = crate::dialog::dialog_area(ctx);
    let two_columns = area.width() >= DIALOG_WIDTH_TWO;
    let dialog_w = if two_columns {
        DIALOG_WIDTH_TWO
    } else {
        DIALOG_WIDTH.min(area.width())
    };
    let (groups, second) = if two_columns {
        split_columns(groups)
    } else {
        (groups, Vec::new())
    };
    let dialog_h = dialog_height(&groups, screen_rect.height())
        .max(dialog_height(&second, screen_rect.height()))
        .min(area.height());
    let dialog_x = area.min.x + (area.width() - dialog_w) * 0.5;
    let dialog_y = area.min.y + (area.height() - dialog_h) * 0.5;
    let dialog_rect = Rect::from_min_size(pos2(dialog_x, dialog_y), vec2(dialog_w, dialog_h));

    Area::new(Id::unique("shortcuts_dialog_area"))
        .order(egui::Order::Foreground)
        .fade_in(false)
        .constrain_to(area)
        .fixed_pos(dialog_rect.min)
        .show(ctx, |ui| {
            let frame = egui::Frame::NONE
                .fill(p.raised)
                .corner_radius(RADIUS_SM as u8)
                .stroke(Stroke::new(1.0, p.border))
                .shadow(dialog_shadow(mode))
                .inner_margin(16.0);

            frame.show(ui, |ui| {
                ui.set_width(dialog_w - 32.0);
                ui.set_min_height(dialog_h - 32.0);
                ui.set_max_height(dialog_h - 32.0);
                crate::i18n::column(ui, |ui| {
                    // Dialog Header: Title and Close button
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(tl!("Keyboard shortcuts"))
                                .size(SIZE_HEADING)
                                .strong()
                                .color(p.text),
                        );

                        ui.with_layout(crate::i18n::trailing_layout(), |ui| {
                            if crate::widgets::icon_button(
                                ui,
                                coursecraft_render::Icon::X,
                                tl!("Close (Esc)"),
                            )
                            .clicked()
                            {
                                close = true;
                            }
                        });
                    });

                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tl!("Press Esc or click outside to close."))
                            .size(SIZE_SMALL)
                            .color(p.text_tertiary),
                    );

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(4.0);

                    let list_height = (dialog_h - 32.0 - DIALOG_HEADER_HEIGHT).max(60.0);
                    egui::ScrollArea::vertical()
                        .id_salt("shortcuts_scroll_area")
                        .auto_shrink([false, false])
                        .max_height(list_height)
                        .show(ui, |ui| {
                            if two_columns {
                                ui.spacing_mut().item_spacing.x = COLUMN_GAP;
                                ui.columns(2, |columns| {
                                    if let [start, end] = columns {
                                        // The first column is on the side reading starts from.
                                        let (start, end) = if crate::i18n::is_rtl() {
                                            (end, start)
                                        } else {
                                            (start, end)
                                        };
                                        crate::i18n::column(start, |ui| show_groups(ui, groups));
                                        crate::i18n::column(end, |ui| show_groups(ui, second));
                                    }
                                });
                            } else {
                                show_groups(ui, groups);
                            }
                        });
                });
            });
        });

    if close {
        editor.ui.show_shortcuts_dialog = false;
    }
}

/// `groups` in two columns of about the same height, in reading order.
fn split_columns(mut groups: Vec<ShortcutGroup>) -> (Vec<ShortcutGroup>, Vec<ShortcutGroup>) {
    let half = shortcut_list_height(&groups) * 0.5;
    let mut height = 0.0;
    let mut first = 0usize;
    for group in &groups {
        let next = height + group_height(group);
        // A group goes where it leaves the columns most alike.
        if first > 0 && next - half > half - height {
            break;
        }
        height = next;
        first += 1;
    }
    let second = groups.split_off(first.min(groups.len()));
    (groups, second)
}

/// The groups of shortcuts, one under the other.
fn show_groups(ui: &mut Ui, groups: Vec<ShortcutGroup>) {
    let p = palette(ui.ctx());
    for group in groups {
        ui.add_space(SHORTCUT_GROUP_TOP_SPACE);
        ui.label(
            RichText::new(group.category)
                .size(SIZE_CAPTION)
                .strong()
                .color(p.text_secondary),
        );
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.y = SHORTCUT_ROW_GAP;

        for item in group.items {
            let formatted_key = shortcut_label(ui.ctx(), &item.shortcut);
            let key_w = ui
                .painter()
                .layout_no_wrap(
                    formatted_key.clone(),
                    egui::FontId::proportional(SIZE_SMALL),
                    p.text,
                )
                .size()
                .x
                + 12.0;
            let action_max_w = (ui.available_width() - key_w - 12.0).max(60.0);
            let single_w = ui
                .painter()
                .layout_no_wrap(
                    item.action.to_owned(),
                    egui::FontId::proportional(SIZE_BODY),
                    p.text,
                )
                .size()
                .x;
            let action_galley = if single_w <= action_max_w {
                ui.painter().layout_no_wrap(
                    item.action.to_owned(),
                    egui::FontId::proportional(SIZE_BODY),
                    p.text,
                )
            } else {
                let action_font = egui::FontId::proportional(SIZE_BODY);
                let action_line_h = coursecraft_render::ui_line_height(ui.ctx(), action_font.size);
                let mut action_job = egui::text::LayoutJob::single_section(
                    item.action.to_owned(),
                    egui::TextFormat {
                        font_id: action_font,
                        color: p.text,
                        line_height: action_line_h,
                        ..Default::default()
                    },
                );
                action_job.wrap = egui::text::TextWrapping::wrap_at_width(action_max_w);
                ui.painter().layout_job(action_job)
            };
            let ink_h = action_galley.mesh_bounds.height();
            let needs_extra_h = ui.spacing().extra_text_line_spacing > 0.0 || crate::i18n::is_rtl();
            let row_h = if single_w <= action_max_w
                && (!needs_extra_h || ink_h <= SHORTCUT_ROW_HEIGHT - 2.0)
            {
                SHORTCUT_ROW_HEIGHT
            } else {
                (action_galley.size().y.max(ink_h) + 6.0).max(SHORTCUT_ROW_HEIGHT)
            };
            let (row_rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
            if ui.is_rect_visible(row_rect) {
                let rtl = crate::i18n::is_rtl();
                let text_pos = if rtl {
                    pos2(
                        row_rect.max.x - action_galley.size().x,
                        row_rect.center().y - action_galley.size().y * 0.5,
                    )
                } else {
                    pos2(
                        row_rect.min.x,
                        row_rect.center().y - action_galley.size().y * 0.5,
                    )
                };
                ui.painter().galley(text_pos, action_galley, p.text);

                // Formatted keycap chip at the reading end (right in LTR, left in RTL).
                let chip_right_x = if rtl {
                    let chip_w = ui
                        .painter()
                        .layout_no_wrap(
                            formatted_key.clone(),
                            egui::FontId::proportional(SIZE_SMALL),
                            p.text,
                        )
                        .size()
                        .x
                        + 16.0;
                    row_rect.min.x + chip_w
                } else {
                    row_rect.max.x
                };
                draw_keycap_chip(ui, chip_right_x, row_rect.center().y, &formatted_key);
            }
        }
        ui.add_space(SHORTCUT_GROUP_BOTTOM_SPACE);
    }
}

/// Height of the scrollable shortcut list, including row gaps and category headings.
fn shortcut_list_height(groups: &[ShortcutGroup]) -> f32 {
    groups.iter().map(group_height).sum()
}

/// Height of one group: its heading and rows.
fn group_height(group: &ShortcutGroup) -> f32 {
    let rows = group.items.len() as f32;
    SHORTCUT_GROUP_TOP_SPACE
        + SHORTCUT_GROUP_HEADER_HEIGHT
        + 4.0
        + rows * SHORTCUT_ROW_HEIGHT
        + rows * SHORTCUT_ROW_GAP
        + SHORTCUT_GROUP_BOTTOM_SPACE
}

/// Height the dialog needs for `groups`, capped at 80% of the window.
pub(crate) fn dialog_height(groups: &[ShortcutGroup], screen_h: f32) -> f32 {
    let content = 32.0 + DIALOG_HEADER_HEIGHT + shortcut_list_height(groups);
    let max_h = (screen_h * DIALOG_MAX_HEIGHT_FRACTION).max(160.0);
    content.min(max_h).max(160.0)
}

fn draw_keycap_chip(ui: &mut Ui, right_x: f32, center_y: f32, key_text: &str) {
    let p = palette(ui.ctx());
    let font_id = egui::FontId::proportional(SIZE_SMALL);
    let galley = ui
        .painter()
        .layout_no_wrap(key_text.to_owned(), font_id, p.text);

    let pad_x = 8.0f32;
    let pad_y = 1.0f32;
    let chip_w = galley.size().x + pad_x * 2.0;
    let chip_h = galley.size().y + pad_y * 2.0;

    let chip_rect = Rect::from_min_size(
        pos2(right_x - chip_w, center_y - chip_h * 0.5),
        vec2(chip_w, chip_h),
    );

    ui.painter()
        .rect_filled(chip_rect, CornerRadius::same(RADIUS_SM as u8), p.input);
    ui.painter().rect_stroke(
        chip_rect,
        CornerRadius::same(RADIUS_SM as u8),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );

    let text_pos = pos2(chip_rect.min.x + pad_x, chip_rect.min.y + pad_y);
    ui.painter().galley(text_pos, galley, p.text);
}

fn join_actions(actions: &[ShortcutAction]) -> Cow<'static, str> {
    Cow::Owned(
        actions
            .iter()
            .map(|&a| shortcut_for_action(a))
            .collect::<Vec<_>>()
            .join(" / "),
    )
}

pub(crate) fn build_shortcut_groups() -> Vec<ShortcutGroup> {
    let file_items = vec![
        ShortcutRow {
            action: tl!("New / Open"),
            shortcut: join_actions(&[ShortcutAction::NewCourse, ShortcutAction::OpenCourse]),
        },
        ShortcutRow {
            action: tl!("Save / Save as"),
            shortcut: join_actions(&[ShortcutAction::Save, ShortcutAction::SaveAs]),
        },
        ShortcutRow {
            action: tl!("Close course"),
            shortcut: Cow::Borrowed(shortcut_for_action(ShortcutAction::CloseCourse)),
        },
        ShortcutRow {
            action: tl!("Publish course"),
            shortcut: Cow::Borrowed(shortcut_for_action(ShortcutAction::Publish)),
        },
    ];
    let mut edit_items = vec![
        ShortcutRow {
            action: tl!("Cut / Copy / Paste / Select all"),
            shortcut: join_actions(&[
                ShortcutAction::Cut,
                ShortcutAction::Copy,
                ShortcutAction::Paste,
                ShortcutAction::SelectAll,
            ]),
        },
        ShortcutRow {
            action: tl!("Copy style / Paste style (Format Painter)"),
            shortcut: Cow::Borrowed("Ctrl+Alt+C / Ctrl+Alt+V"),
        },
        ShortcutRow {
            action: tl!("Bold / Italic / Underline"),
            shortcut: join_actions(&[
                ShortcutAction::Bold,
                ShortcutAction::Italic,
                ShortcutAction::Underline,
            ]),
        },
        ShortcutRow {
            action: tl!("Edit the text of the selected object"),
            shortcut: Cow::Borrowed("Enter"),
        },
        ShortcutRow {
            action: tl!("Check spelling"),
            shortcut: Cow::Borrowed(shortcut_for_action(ShortcutAction::CheckSpelling)),
        },
    ];
    let mut slide_items = vec![
        ShortcutRow {
            action: tl!("Rename slide or state"),
            shortcut: Cow::Borrowed(shortcut_for_action(ShortcutAction::RenameSlide)),
        },
        ShortcutRow {
            action: tl!("Insert text box / picture"),
            shortcut: join_actions(&[ShortcutAction::InsertTextBox, ShortcutAction::InsertPicture]),
        },
    ];
    let mut arrange_items = Vec::new();

    for cmd in registry() {
        let Some(sc) = cmd.shortcut else {
            continue;
        };
        if let Some(sub) = cmd.menu.strip_prefix("Edit/") {
            edit_items.push(ShortcutRow {
                action: tl!(sub),
                shortcut: if cmd.id == "edit.redo" {
                    Cow::Owned(format!("{sc} / Ctrl+Shift+Z"))
                } else {
                    Cow::Borrowed(sc)
                },
            });
        } else if let Some(sub) = cmd
            .menu
            .strip_prefix("Slide/")
            .or_else(|| cmd.menu.strip_prefix("Insert/"))
        {
            slide_items.push(ShortcutRow {
                action: tl!(sub),
                shortcut: Cow::Borrowed(sc),
            });
        } else if let Some(sub) = cmd.menu.strip_prefix("Arrange/") {
            arrange_items.push(ShortcutRow {
                action: tl!(sub),
                shortcut: Cow::Borrowed(sc),
            });
        }
    }

    // Editor-only shortcuts
    let view_items = vec![
        ShortcutRow {
            action: tl!("Course map / Zoom to fit"),
            shortcut: join_actions(&[ShortcutAction::CourseMap, ShortcutAction::ZoomFit]),
        },
        ShortcutRow {
            action: tl!("Zoom in / out"),
            shortcut: join_actions(&[ShortcutAction::ZoomIn, ShortcutAction::ZoomOut]),
        },
        ShortcutRow {
            action: tl!("Zoom canvas or timeline"),
            shortcut: Cow::Borrowed("Ctrl + Wheel"),
        },
        ShortcutRow {
            action: tl!("Collapse or expand ribbon"),
            shortcut: Cow::Borrowed("Ctrl+F1"),
        },
        ShortcutRow {
            action: tl!("Pan canvas"),
            shortcut: Cow::Borrowed("Space + Drag"),
        },
        ShortcutRow {
            action: tl!("Preview slide / from here / course"),
            shortcut: join_actions(&[
                ShortcutAction::PreviewThisSlide,
                ShortcutAction::PreviewFromHere,
                ShortcutAction::PreviewWholeCourse,
            ]),
        },
    ];

    let timeline_items = vec![
        ShortcutRow {
            action: tl!("Play or pause the timeline"),
            shortcut: Cow::Borrowed("Space"),
        },
        ShortcutRow {
            action: tl!("Whole slide / Fixed scale at its normal distance"),
            shortcut: Cow::Borrowed("Alt+0 / Alt+1"),
        },
        ShortcutRow {
            action: tl!("Add cue point on focused timeline"),
            shortcut: Cow::Borrowed("C"),
        },
    ];

    let preview_items = vec![ShortcutRow {
        action: tl!("Effect log / Variables / Why? / LMS / Full screen"),
        shortcut: Cow::Borrowed("F2 / F3 / F4 / F6 / F11"),
    }];

    let general_items = vec![
        ShortcutRow {
            action: tl!("Command search"),
            shortcut: Cow::Borrowed(shortcut_for_action(ShortcutAction::CommandSearch)),
        },
        ShortcutRow {
            action: tl!("Delete selected objects or the selected part of a clip"),
            shortcut: Cow::Borrowed(shortcut_for_command("object.delete").unwrap_or("Delete")),
        },
        ShortcutRow {
            // Canvas nudging (Shift: 10 px instead of 1 px) and the
            // timeline clip parts, joins and grips (Tab to reach one,
            // arrows move it, Shift for a larger step) share this row.
            action: tl!("Nudge / move clip parts (Shift: larger)"),
            shortcut: Cow::Borrowed("Tab, arrow keys"),
        },
        ShortcutRow {
            action: tl!("Resize selected objects (Shift: larger)"),
            shortcut: Cow::Borrowed("Ctrl+arrow keys"),
        },
        ShortcutRow {
            action: tl!("Duplicate selection"),
            shortcut: Cow::Borrowed("Alt + Drag"),
        },
        ShortcutRow {
            action: tl!("Suspend snapping while dragging"),
            shortcut: Cow::Borrowed("Ctrl + Drag"),
        },
        ShortcutRow {
            action: tl!("Keep proportions while resizing"),
            shortcut: Cow::Borrowed("Shift+drag a handle"),
        },
        ShortcutRow {
            action: tl!("Add to selection / clip range"),
            shortcut: Cow::Borrowed("Shift+click / Ctrl+click / Alt+drag a clip bar"),
        },
        ShortcutRow {
            action: tl!("Select more cells of a table"),
            shortcut: Cow::Borrowed("Shift+arrow keys"),
        },
        ShortcutRow {
            action: tl!("Cancel tool / close dialog / clear selection"),
            shortcut: Cow::Borrowed("Escape"),
        },
        ShortcutRow {
            action: tl!("Keyboard shortcuts cheat sheet / Preferences"),
            shortcut: join_actions(&[
                ShortcutAction::KeyboardShortcuts,
                ShortcutAction::Preferences,
            ]),
        },
    ];

    // Never show an empty heading: a category with no commands disappears.
    vec![
        ShortcutGroup {
            category: tl!("File"),
            items: file_items,
        },
        ShortcutGroup {
            category: tl!("Edit"),
            items: edit_items,
        },
        ShortcutGroup {
            category: tl!("Slide"),
            items: slide_items,
        },
        ShortcutGroup {
            category: tl!("Arrange"),
            items: arrange_items,
        },
        ShortcutGroup {
            category: tl!("View & canvas"),
            items: view_items,
        },
        ShortcutGroup {
            category: tl!("Timeline"),
            items: timeline_items,
        },
        ShortcutGroup {
            category: tl!("Preview"),
            items: preview_items,
        },
        ShortcutGroup {
            category: tl!("General"),
            items: general_items,
        },
    ]
    .into_iter()
    .filter(|group| !group.items.is_empty())
    .collect()
}

/// The least width and height the keys leave an object, as its handles do.
const MIN_RESIZE: f32 = 4.0;

/// `frame` made `dw` wider and `dh` taller from its top left corner, never under
/// [`MIN_RESIZE`]. With `keep_proportions` the side that was not asked for follows.
fn resized_frame(
    frame: coursecraft_course::Rect,
    dw: f32,
    dh: f32,
    keep_proportions: bool,
) -> coursecraft_course::Rect {
    const MAX: f32 = coursecraft_course::MAX_OBJECT_FRAME_SIZE;
    let side = |now: f32, by: f32| {
        if by < 0.0 {
            // One already under the least size stays as it is.
            (now + by).max(MIN_RESIZE.min(now))
        } else {
            (now + by).min(MAX.max(now))
        }
    };
    let mut out = frame;
    out.w = side(frame.w, dw);
    out.h = side(frame.h, dh);
    if keep_proportions && frame.w > 0.0 && frame.h > 0.0 {
        let scale = if dw == 0.0 {
            out.h / frame.h
        } else {
            out.w / frame.w
        };
        let least = (MIN_RESIZE / frame.w).max(MIN_RESIZE / frame.h).min(1.0);
        let most = (MAX / frame.w).min(MAX / frame.h).max(1.0);
        let scale = scale.max(least).min(most);
        out.w = frame.w * scale;
        out.h = frame.h * scale;
    }
    out
}

/// An engine command and its parsed keyboard shortcut.
type RegistryShortcut = (&'static coursecraft_engine::Command, egui::KeyboardShortcut);

/// Every engine command that has a shortcut, most specific first (so Cmd+Shift+G
/// is not swallowed by Cmd+G). The registry is static, so this is built once.
pub(crate) fn registry_shortcuts() -> &'static [RegistryShortcut] {
    static TABLE: std::sync::OnceLock<Vec<RegistryShortcut>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table: Vec<(&'static coursecraft_engine::Command, &'static str)> = registry()
            .iter()
            .filter_map(|cmd| cmd.shortcut.map(|shortcut| (cmd, shortcut)))
            .collect();
        table.sort_by_key(|(_, shortcut)| std::cmp::Reverse(shortcut.matches('+').count()));
        table
            .into_iter()
            .filter_map(|(cmd, shortcut)| menu::parse_shortcut(shortcut).map(|sc| (cmd, sc)))
            .collect()
    })
}

/// Repeats of a held arrow key within this time stay one undo step.
const NUDGE_BURST_SECS: f64 = 1.0;

/// See [`Editor::escape_window`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EscapeWindow {
    CommandSearch,
    Other,
    InsertSlide,
    PackError,
    Pack,
    PackSave,
    PackDelete,
    PackManager,
    SlideDesigns,
}

impl Editor {
    /// True when a dialog or window that owns the keyboard is open.
    ///
    /// Shortcuts that act on the course (Delete, arrows, Undo, Select All,
    /// New, Open) must not reach the editor behind it. Publish, Layer Settings,
    /// Fonts and the trigger editor are left out on purpose: they follow the
    /// course live, so Undo works behind them and they close or refresh with it.
    #[must_use]
    pub(crate) fn modal_dialog_open(&self) -> bool {
        self.other_dialog_open()
            || self.theme_pack_window_open()
            || self.ui.command_search.open
            || self.ui.insert_slide_dialog.open
            || self.ui.design_gallery.open
    }

    /// The modal dialogs that [`Editor::escape_window`] does not tell apart.
    fn other_dialog_open(&self) -> bool {
        let ui = &self.ui;
        ui.ai.open
            || ui.alt.open
            || ui.captions.open
            || ui.speech.open
            || ui.record_narration.open
            || ui.record_webcam.open
            || ui.audio_editor.open
            || ui.video_editor.open
            || ui.captions_editor.open
            || self.narration_dialog_open()
            || ui.translate.open
            || ui.document.open
            || ui.prefs.open
            || ui.versions.open
            || ui.report.open
            || ui.slide_size_dialog.open
            || ui.show_course_settings_window
            || ui.chart_data.is_some()
            || self.player_window.is_some()
            || ui.show_theme_window
            || ui.paste_special.open
            || ui.focus_order.open
            || ui.theme_dialog.fonts_open
            || ui.theme_dialog.confirm_reset
            || ui.show_shortcuts_dialog
            || ui.show_about
            || ui.tutorials.show_picker
            || ui.narration_again.open
            || ui.show_outline_dialog
            || ui.show_export_video
            || ui.show_export_review
            || ui.show_export_translation
            || ui.languages.open
            || ui.languages.has_blocking_modal()
            || ui.show_web_window
            || ui.components.open
            || ui.components.delete.is_some()
            || ui.show_cursor_window
            || ui.convert_dialog.is_some()
            || ui.insert_text.any_window_open()
            || ui.pending_delete_scene.is_some()
            || ui.pending_delete_master.is_some()
            || ui.confirm_delete_library_template.is_some()
            || ui.pending_remove_font.is_some()
            || ui.timeline.pending_delete_cue.is_some()
            || ui.timeline.timing_dialog.is_some()
            || ui.timeline.stagger_dialog.is_some()
            || ui.timeline.pending_clear_cues.is_some()
            || ui.replace_crop.is_some()
            || ui.states.pending_builtin_rename.is_some()
            || ui.pending_delete_unused_masters
            || ui.pending_apply_feedback.is_some()
            || ui.pending_feedback_import.is_some()
            || ui.feedback_report.is_some()
            || ui.pptx_import_report.is_some()
            || ui.translation_report.is_some()
            || ui.ai_write.insert.open
            || ui.ai_write.edit.open
            || ui.ai_write.summary.open
            || ui.ai_assess.quiz.open
            || ui.ai_assess.question.open
    }

    fn theme_pack_window_open(&self) -> bool {
        let packs = &self.ui.theme_packs;
        packs.manager_open
            || packs.dialog.is_some()
            || packs.save.is_some()
            || packs.confirm_delete.is_some()
            || packs.error.is_some()
    }

    /// The window the Escape key belongs to, of those that can lie over one another.
    /// Ask before a window takes its own state out to draw itself.
    #[must_use]
    pub(crate) fn escape_window(&self) -> Option<EscapeWindow> {
        let ui = &self.ui;
        let packs = &ui.theme_packs;
        [
            (ui.command_search.open, EscapeWindow::CommandSearch),
            (ui.insert_slide_dialog.open, EscapeWindow::InsertSlide),
            // Opened from a menu, so over any window below.
            (
                self.other_dialog_open() || ui.publish.open,
                EscapeWindow::Other,
            ),
            (packs.error.is_some(), EscapeWindow::PackError),
            (packs.dialog.is_some(), EscapeWindow::Pack),
            (packs.save.is_some(), EscapeWindow::PackSave),
            (packs.confirm_delete.is_some(), EscapeWindow::PackDelete),
            (packs.manager_open, EscapeWindow::PackManager),
            (ui.design_gallery.open, EscapeWindow::SlideDesigns),
        ]
        .into_iter()
        .find_map(|(open, window)| open.then_some(window))
    }

    fn narration_dialog_open(&self) -> bool {
        self.ui.sync_narration.open
            || self.transcription.transcribe_dialog.is_some()
            || self.transcription.download_dialog.is_some()
            || (self.ui.prefs.open && self.transcription.confirm_remove.is_some())
    }

    /// The one guard for editor keys that change the course or the selection:
    /// the start page, the File page and every modal dialog block them.
    #[must_use]
    pub(crate) fn global_keys_blocked(&self) -> bool {
        self.ui.show_welcome || self.ui.file_page.open || self.modal_dialog_open()
    }

    /// True when a window that follows the course live is open: Publish, Layer Settings, the
    /// trigger editor, Fonts, the Media Library, a cue rename or the box that translates a
    /// text on the canvas. Undo and Redo work behind
    /// them, but the keys that edit the canvas behind them (Delete, Enter, arrows, Select All,
    /// Cut, Copy, Paste) do not (`N89`).
    #[must_use]
    pub(crate) fn soft_dialog_open(&self) -> bool {
        let ui = &self.ui;
        ui.publish.open
            || ui.trigger_form.is_some()
            || ui.layer_settings.is_open()
            || ui.show_media_library
            || ui.show_fonts_window
            || ui.all_triggers.open
            || ui.contrast_fix.open
            || ui.timeline.cue_rename.is_some()
            || ui.timeline.slide_cue_rename.is_some()
            || (ui.languages.canvas_box_open() && !ui.story_view)
    }

    /// Tool windows that block only the insert shortcuts (Ctrl+T, Ctrl+J). They stay
    /// out of [`Self::soft_dialog_open`] so the existing canvas keys keep working
    /// behind them (no existing shortcut changes).
    #[must_use]
    fn insert_keys_blocked_by_tool_window(&self) -> bool {
        let ui = &self.ui;
        ui.find.open
            || ui.spell_check.open
            || ui.show_history
            || ui.show_validation_window
            || ui.show_error_history_window
            || ui.show_interaction_gallery
    }

    /// True when the keys that edit the canvas must not reach it.
    #[must_use]
    pub(crate) fn edit_keys_blocked(&self) -> bool {
        self.global_keys_blocked() || self.soft_dialog_open()
    }

    /// Nudge every selected object by `(dx, dy)` as one undo step.
    pub fn nudge_selection(&mut self, dx: f32, dy: f32) {
        if self.editing_custom_state().is_none()
            && self.selection.object.is_none()
            && self.ui.question.selected_item.is_some()
        {
            let by = egui::vec2(dx, dy);
            let nudge = &mut self.ui.question.pending_nudge;
            *nudge = Some(nudge.map_or(by, |earlier| earlier + by));
            return;
        }
        self.change_selected_frames(false, |frame| coursecraft_course::Rect {
            x: frame.x + dx,
            y: frame.y + dy,
            ..frame
        });
    }

    /// Resize every selected object by `(dw, dh)`, each from its own top left corner, as one
    /// undo step. With `keep_proportions` the other side follows.
    pub(crate) fn resize_selection(&mut self, dw: f32, dh: f32, keep_proportions: bool) {
        self.change_selected_frames(true, |frame| resized_frame(frame, dw, dh, keep_proportions));
    }

    /// Give every selected object that is not locked the frame `change` makes of its own, as
    /// one undo step. A held key's repeats join the step before.
    fn change_selected_frames(
        &mut self,
        resize: bool,
        change: impl Fn(coursecraft_course::Rect) -> coursecraft_course::Rect,
    ) {
        let finite =
            |f: &coursecraft_course::Rect| [f.x, f.y, f.w, f.h].iter().all(|side| side.is_finite());
        let mut steps: Vec<(String, Json)> = Vec::new();
        let mut moved: Vec<String> = Vec::new();
        let slide_id;
        if let Some(session) = self.editing_custom_state().cloned() {
            slide_id = session.slide_id.clone();
            let Some((object, _)) = self
                .session
                .course
                .slide(&session.slide_id)
                .and_then(|s| s.object(&session.object_id))
            else {
                return;
            };
            if let Some(extra_id) = session.selected_extra {
                let Some(before) = object
                    .states
                    .iter()
                    .find(|st| st.name == session.state_name)
                    .and_then(|st| st.extras.iter().find(|ex| ex.id == extra_id))
                    .map(|ex| ex.frame)
                else {
                    return;
                };
                let frame = change(before);
                if finite(&frame) && frame != before {
                    steps.push((
                        "object.state_update_extra".to_owned(),
                        serde_json::json!({
                            "slide": session.slide_id,
                            "object": session.object_id,
                            "state": session.state_name,
                            "extra": extra_id,
                            "patch": { "frame": frame },
                        }),
                    ));
                    moved.push(extra_id);
                }
            } else if !object.locked {
                let before = object.resolved_frame(&session.state_name);
                let frame = change(before);
                if finite(&frame) && frame != before {
                    steps.push((
                        "object.patch_state".to_owned(),
                        serde_json::json!({
                            "slide": session.slide_id,
                            "object": session.object_id,
                            "name": session.state_name,
                            "patch": { "frame": frame },
                        }),
                    ));
                    moved.push(session.object_id);
                }
            }
        } else {
            slide_id = self.selection.slide.clone();
            let Some(slide) = self.session.course.slide(&slide_id) else {
                return;
            };
            for id in self.selection.ids() {
                let Some((object, _)) = slide.object(&id) else {
                    continue;
                };
                // A locked object stays as it is, whatever put it in the selection.
                if object.locked {
                    continue;
                }
                let frame = change(object.frame);
                if !finite(&frame) || frame == object.frame {
                    continue;
                }
                steps.push((
                    "object.set_frame".to_owned(),
                    serde_json::json!({ "slide": slide.id, "object": id, "frame": frame }),
                ));
                moved.push(id);
            }
        }
        if steps.is_empty() {
            return;
        }
        let revision_before = self.session.revision;
        let continues_burst = self.ui.nudge_burst.as_ref().is_some_and(|burst| {
            burst.revision == revision_before
                && burst.resize == resize
                && burst.slide == slide_id
                && burst.ids == moved
                && self.ui.current_time - burst.time <= NUDGE_BURST_SECS
        });
        if self.run_batch(&steps).is_none() {
            self.ui.nudge_burst = None;
            return;
        }
        // A held arrow key is one undo step, not one per repeat.
        if continues_burst && self.session.revision != revision_before {
            self.session.merge_last_two_undos(None);
        }
        self.ui.nudge_burst = Some(NudgeBurst {
            revision: self.session.revision,
            slide: slide_id,
            ids: moved,
            time: self.ui.current_time,
            resize,
        });
    }

    /// Focus conditions shared by the paste event block and the desktop image
    /// paste, so both ignore a focused text field, the preview and modal panes.
    fn paste_focus(&self, ctx: &egui::Context) -> (bool, bool) {
        let preview_has_focus = self.preview.as_ref().is_some_and(|p| p.has_focus);
        let text_focus = ctx.egui_wants_keyboard_input()
            || ctx.memory(|m| m.focused().is_some())
            || self.ui.inline_edit.is_some()
            || self.is_cropping()
            || self.ui.ai.open
            || self.ui.alt.open;
        (preview_has_focus, text_focus)
    }

    fn paste_input_allowed(preview_has_focus: bool, text_focus: bool) -> bool {
        !preview_has_focus && !text_focus
    }

    /// Whether a desktop image paste shortcut should reach the editor.
    ///
    /// This uses the same focus conditions as the copy/cut/paste event block in
    /// [`Self::show`], so Cmd/Ctrl+V while typing never inserts a picture.
    #[must_use]
    pub fn wants_image_paste(&self, ctx: &egui::Context) -> bool {
        let (preview_has_focus, text_focus) = self.paste_focus(ctx);
        Self::paste_input_allowed(preview_has_focus, text_focus) && !self.edit_keys_blocked()
    }

    /// Consume a pressed `target` key with Command/Ctrl held and no Shift or Alt.
    fn consume_command_only_key(i: &mut egui::InputState, target: Key) -> bool {
        let Some(idx) = i.events.iter().position(|e| {
            matches!(
                e,
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if *key == target && modifiers.command && !modifiers.shift && !modifiers.alt
            )
        }) else {
            return false;
        };
        i.events.remove(idx);
        true
    }

    pub(crate) fn handle_shortcuts(&mut self, ui: &mut Ui, requests: &mut Vec<EditorRequest>) {
        // Editor shortcuts must not act on the editor's selection while the user is
        // interacting with the preview window. Crop mode owns the keyboard: only
        // Enter (apply) and Escape (cancel) act there.
        let (preview_has_focus, text_focus) = self.paste_focus(ui.ctx());

        // A focused bullet claims horizontal arrows before the canvas's nudge shortcuts.
        if !preview_has_focus
            && !self.edit_keys_blocked()
            && self.ui.inline_edit.is_none()
            && !self.is_cropping()
        {
            // A focused clip part, join or grip claims the arrows first (M109 s8).
            crate::timeline::cuts::handle_media_keyboard(self, ui);
            crate::timeline::handle_bullet_shortcuts(self, ui);
        }
        self.handle_clipboard_events(ui, preview_has_focus, text_focus);
        self.handle_file_shortcuts(ui, preview_has_focus, requests);
        self.handle_dialog_and_global_shortcuts(ui, preview_has_focus, text_focus);
        self.handle_registry_shortcuts(ui, preview_has_focus, text_focus);

        // Ctrl+T inserts a text box at the pointer (or slide centre) and starts typing;
        // Ctrl+J opens the picture picker. Neither fires while typing in a text box or field.
        if !preview_has_focus
            && !text_focus
            && self.ui.inline_edit.is_none()
            && !self.is_cropping()
            && !self.edit_keys_blocked()
            && !self.ui.story_view
            && !self.ui.ai.open
            && !self.ui.document.open
            && !self.ui.alt.open
            && !self.ui.translate.open
            && !self.soft_dialog_open()
            && !self.insert_keys_blocked_by_tool_window()
            && !ui.ctx().egui_wants_keyboard_input()
            && !ui.memory(|m| m.focused().is_some())
        {
            if ui.input_mut(|i| Self::consume_command_only_key(i, Key::T)) {
                crate::canvas::insert_text_box_at_pointer_or_center(self, ui.ctx());
            } else if ui.input_mut(|i| Self::consume_command_only_key(i, Key::J)) {
                crate::toolbar::insert_image(self, requests);
            }
        }

        // Publish is a shell action, not an engine command, so it has its own binding.
        if !preview_has_focus
            && !self.ui.ai.open
            && !self.ui.alt.open
            && !self.ui.translate.open
            && self.file_ops_available
            && !self.global_keys_blocked()
            && let Some(sc) = menu::parse_shortcut("Ctrl+Shift+P")
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input_mut(|i| i.consume_shortcut(&sc))
        {
            self.open_publish_dialog();
        }

        self.handle_canvas_keys(ui, preview_has_focus);
    }

    fn handle_clipboard_events(&mut self, ui: &mut Ui, preview_has_focus: bool, text_focus: bool) {
        // Copy, cut and paste arrive as events so they work in the browser too.
        // Leave them to a focused text field or the in-place editor.
        // Not behind a window that owns the keys, nor on the Start page (`N89`).
        if Self::paste_input_allowed(preview_has_focus, text_focus) && !self.edit_keys_blocked() {
            let (copy, cut, paste) = ui.input_mut(|i| {
                let mut copy = false;
                let mut cut = false;
                let mut paste = None;
                i.events.retain(|event| match event {
                    egui::Event::Copy => {
                        copy = true;
                        false
                    }
                    egui::Event::Cut => {
                        cut = true;
                        false
                    }
                    egui::Event::Paste(text) => {
                        paste = Some(text.clone());
                        false
                    }
                    _ => true,
                });
                (copy, cut, paste)
            });
            if copy {
                clipboard::copy(self);
            }
            if cut {
                clipboard::cut(self);
            }
            if let Some(text) = paste {
                clipboard::paste_text(self, &text);
            }
        }
        clipboard::expire_pending_paste_mode(self, ui.ctx().cumulative_frame_nr());
    }

    fn handle_file_shortcuts(
        &mut self,
        ui: &mut Ui,
        preview_has_focus: bool,
        requests: &mut Vec<EditorRequest>,
    ) {
        // File shortcuts (Save As before Save because egui's COMMAND match ignores extra Shift).
        let file_shortcuts_base = !preview_has_focus
            && !self.is_cropping()
            && !self.ui.ai.open
            && !self.ui.document.open
            && !self.ui.alt.open
            && !self.ui.translate.open
            && !self.ui.show_shortcuts_dialog
            && !self.ui.command_search.open
            && !matches!(self.ui.publish.phase, PublishPhase::Busy);
        let file_shortcuts_allowed = file_shortcuts_base
            && self.ui.inline_edit.is_none()
            && !ui.ctx().egui_wants_keyboard_input();
        // Ctrl+S in a text field commits the field first (it loses focus), then
        // saves one frame later, so the save holds what was just typed.
        if self.ui.save_after_commit {
            self.ui.save_after_commit = false;
            if self.file_ops_available && !self.ui.show_welcome {
                requests.push(EditorRequest::Save);
            }
        } else if file_shortcuts_base && !self.modal_dialog_open() && self.ui.inline_edit.is_some()
        {
            if self.file_ops_available
                && !self.ui.show_welcome
                && let Some(save_as) = menu::parse_shortcut("Ctrl+Shift+S")
                && let Some(sc) = menu::parse_shortcut("Ctrl+S")
            {
                if ui.input_mut(|i| i.consume_shortcut(&save_as)) {
                    self.flush_pending_edits();
                    requests.push(EditorRequest::SaveAs);
                } else if ui.input_mut(|i| i.consume_shortcut(&sc)) {
                    self.flush_pending_edits();
                    requests.push(EditorRequest::Save);
                }
            }
        } else if file_shortcuts_base
            && !self.modal_dialog_open()
            && !self.ui.show_welcome
            && ui.ctx().egui_wants_keyboard_input()
            && let Some(save_as) = menu::parse_shortcut("Ctrl+Shift+S")
            && let Some(sc) = menu::parse_shortcut("Ctrl+S")
            // Ctrl+Shift+S stays suppressed in a field; egui would match it as Ctrl+S.
            && !ui.input_mut(|i| i.consume_shortcut(&save_as))
            && ui.input_mut(|i| i.consume_shortcut(&sc))
            && let Some(focused) = ui.memory(|m| m.focused())
        {
            ui.memory_mut(|m| m.surrender_focus(focused));
            self.ui.save_after_commit = true;
            ui.ctx().request_repaint();
        }
        if file_shortcuts_allowed && !self.narration_dialog_open() {
            if self.file_ops_available && !self.ui.show_welcome {
                if let Some(sc) = menu::parse_shortcut("Ctrl+Shift+S")
                    && ui.input_mut(|i| i.consume_shortcut(&sc))
                {
                    self.flush_pending_edits();
                    requests.push(EditorRequest::SaveAs);
                } else if let Some(sc) = menu::parse_shortcut("Ctrl+S")
                    && ui.input_mut(|i| i.consume_shortcut(&sc))
                {
                    self.flush_pending_edits();
                    requests.push(EditorRequest::Save);
                }
            }
            // New and Open stay on the start page and File page; a dialog blocks them.
            if !self.modal_dialog_open() {
                if self.file_ops_available
                    && let Some(sc) = menu::parse_shortcut("Ctrl+O")
                    && ui.input_mut(|i| i.consume_shortcut(&sc))
                {
                    requests.push(EditorRequest::Open);
                }
                // Ctrl+W closes the course (desktop only: in a browser it closes the tab).
                if self.file_ops_available
                    && !cfg!(target_arch = "wasm32")
                    && !self.ui.show_welcome
                    && let Some(sc) = menu::parse_shortcut("Ctrl+W")
                    && ui.input_mut(|i| i.consume_shortcut(&sc))
                {
                    self.flush_pending_edits();
                    requests.push(EditorRequest::Close);
                }
                let ctrl_alt_n_cmd = menu::parse_shortcut("Ctrl+Alt+N");
                let ctrl_alt_n_ctrl =
                    egui::KeyboardShortcut::new(Modifiers::CTRL | Modifiers::ALT, Key::N);
                if ctrl_alt_n_cmd.is_some_and(|sc| ui.input_mut(|i| i.consume_shortcut(&sc)))
                    || ui.input_mut(|i| i.consume_shortcut(&ctrl_alt_n_ctrl))
                {
                    requests.push(EditorRequest::New);
                } else if let Some(sc) = menu::parse_shortcut("Ctrl+N")
                    && ui.input_mut(|i| i.consume_shortcut(&sc))
                {
                    requests.push(EditorRequest::New);
                }
            }
        }
    }

    /// Shift+Arrow on a table with a selected cell extends the range of cells.
    fn table_cell_arrows(&mut self, ui: &mut Ui) {
        if self.ui.last_active_area != ActiveArea::Canvas
            || self.ui.table_cell.is_none()
            || !crate::canvas::extend_table_cells(self, 0, 0)
        {
            return;
        }
        for (key, rows_step, columns_step) in [
            (Key::ArrowLeft, 0, -1),
            (Key::ArrowRight, 0, 1),
            (Key::ArrowUp, -1, 0),
            (Key::ArrowDown, 1, 0),
        ] {
            if ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, key)) {
                crate::canvas::extend_table_cells(self, rows_step, columns_step);
            }
        }
    }

    fn handle_dialog_and_global_shortcuts(
        &mut self,
        ui: &mut Ui,
        preview_has_focus: bool,
        text_focus: bool,
    ) {
        // Escape closes Command Search before the canvas can act on it.
        if self.ui.command_search.open
            && ui
                .ctx()
                .input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.ui.command_search.close();
        }
        // Ctrl+K / Cmd+K opens Command Search when no modal owns the keys. While text is typed it
        // keeps the text and leaves the field first: a text field would delete to the line's end.
        if !preview_has_focus
            && !self.is_cropping()
            && ui
                .ctx()
                .input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K))
            && !self.ui.command_search.open
            && !self.global_keys_blocked()
        {
            if self.ui.inline_edit.is_some() {
                self.flush_pending_edits();
            }
            // A refused text stays open, with the reason in the status bar.
            if self.ui.inline_edit.is_none() {
                if let Some(focused) = ui.memory(|m| m.focused()) {
                    ui.memory_mut(|m| m.surrender_focus(focused));
                }
                self.ui.command_search.open_fresh();
            }
        }
        // Escape disarms the format painter before the canvas can act on it.
        if !preview_has_focus && !text_focus {
            self.consume_format_painter_escape(ui.ctx());
            self.handle_format_painter_shortcuts(ui.ctx());
            if !self.narration_dialog_open()
                && ui.ctx().input_mut(|i| {
                    i.consume_shortcut(&egui::KeyboardShortcut::new(
                        egui::Modifiers::COMMAND,
                        egui::Key::Comma,
                    ))
                })
            {
                self.open_preferences();
            }
        }
        // F7 opens the course-wide spelling check when no dialog owns the keys.
        if !preview_has_focus
            && !text_focus
            && !self.ui.ai.open
            && !self.ui.document.open
            && !self.global_keys_blocked()
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F7))
        {
            spell_check::open(self);
        }
        // Escape closes the spelling check before the canvas can act on it.
        spell_check::consume_escape(self, ui.ctx());
        // Escape closes Find and Replace before the canvas can act on it.
        find::consume_escape(self, ui.ctx());
        crate::contrast_fix::consume_escape(self, ui.ctx());
        // Escape closes All triggers, but not while a trigger is edited above it.
        crate::all_triggers::consume_escape(self, ui.ctx());
        // Escape closes Slides from Outline before the canvas can act on it.
        outline::consume_escape(self, ui.ctx());
        // Escape closes Course from Document too.
        document::consume_escape(self, ui.ctx());
        // Escape closes Suggest Alt Text when nothing is running.
        alt_text::consume_escape(self, ui.ctx());
        // Escape closes Translate with AI, cancelling a run first.
        translate_ai::consume_escape(self, ui.ctx());
        // Escape closes Record Narration, stopping capture and playback.
        record_narration::consume_escape(self, ui.ctx());
        // Escape closes Record Webcam, stopping preview, capture and playback.
        record_webcam::consume_escape(self, ui.ctx());
        // Escape closes Audio Editor, stopping playback.
        audio_editor::consume_escape(self, ui.ctx());
        // Escape closes Video Editor, cancelling any active background save.
        video_editor::consume_escape(self, ui.ctx());
        // Escape closes Closed Captions Editor, stopping playback.
        captions_editor::consume_escape(self, ui.ctx());

        // Course map toggle comes before the registry shortcuts: egui
        // matches Ctrl+M logically (extra Shift ignored), so the
        // Ctrl+Shift+M binding must be consumed first.
        if !preview_has_focus
            && !self.is_cropping()
            && !self.ui.master_view
            && !self.ui.ai.open
            && !self.ui.alt.open
            && !self.ui.translate.open
            && !self.ui.document.open
            && !self.global_keys_blocked()
            && let Some(sc) = menu::parse_shortcut("Ctrl+Shift+M")
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input_mut(|i| i.consume_shortcut(&sc))
        {
            self.flush_pending_edits();
            self.ui.story_view = !self.ui.story_view;
            if self.ui.story_view {
                crate::dock::request_properties_tab(self, crate::PropertiesTab::Slide);
            }
        }

        // Redo with Ctrl+Shift+Z / Cmd+Shift+Z comes before the registry
        // shortcuts: egui matches Ctrl+Z logically (extra Shift ignored), so
        // Ctrl+Shift+Z must be consumed before edit.undo's Ctrl+Z.
        if !preview_has_focus
            && !text_focus
            && !self.is_cropping()
            && !self.ui.ai.open
            && !self.ui.document.open
            && !self.ui.alt.open
            && !self.ui.translate.open
            && !self.global_keys_blocked()
            && let Some(sc) = menu::parse_shortcut("Ctrl+Shift+Z")
            && ui.input_mut(|i| i.consume_shortcut(&sc))
            && let Some(params) = menu::adapter(self, "edit.redo")
        {
            self.run("edit.redo", params);
        }
    }

    fn handle_registry_shortcuts(
        &mut self,
        ui: &mut Ui,
        preview_has_focus: bool,
        text_focus: bool,
    ) {
        // Handle keyboard shortcuts from registry. More specific shortcuts run
        // first so Cmd+Shift+G is not swallowed by Cmd+G. While a text field or
        // the inline text editor has focus, skip registry shortcuts (Save, Save
        // As, Open, Preview, and Cmd+B/I/U are handled outside the registry).
        // Crop mode owns the keyboard until Enter applies or Escape cancels, AI
        // Settings owns it while the dialog is open, and the start page, File page
        // and every modal dialog block the keys that change the course.
        let registry_keys_allowed = !preview_has_focus
            && !text_focus
            && !self.is_cropping()
            && !self.ui.ai.open
            && !self.ui.document.open
            && !self.ui.alt.open
            && !self.ui.translate.open
            && !self.global_keys_blocked();
        let shortcuts: &[RegistryShortcut] = if registry_keys_allowed {
            registry_shortcuts()
        } else {
            &[]
        };
        let soft_dialog = self.soft_dialog_open();
        for &(cmd, sc) in shortcuts {
            if soft_dialog && !matches!(cmd.id, "edit.undo" | "edit.redo") {
                continue;
            }
            if cmd.id == "object.delete"
                && self.ui.bottom_tab == BottomTab::States
                && self.ui.states.card_strip_focused
            {
                continue;
            }
            if ui.input_mut(|i| i.consume_shortcut(&sc)) {
                if cmd.id == "course.find" {
                    find::open(self);
                } else if cmd.id == "object.duplicate" && self.selection.is_multi() {
                    self.duplicate_selection();
                } else if cmd.id == "object.delete" {
                    // A selected part of a clip owns Delete first (M109 s7):
                    // it removes the part, never the object.
                    if crate::timeline::cuts::remove_selected_part(self) {
                    } else if let Some((object, cue)) = self.ui.timeline.cue_selected.take() {
                        self.run(
                            "video.remove_cue",
                            serde_json::json!({
                                "slide": self.selection.slide,
                                "object": object,
                                "cue": cue,
                            }),
                        );
                    } else if let Some((layer, cue)) = self.ui.timeline.slide_cue_selected.take() {
                        let mut params = serde_json::json!({
                            "slide": self.selection.slide,
                            "cue": cue,
                        });
                        if let Some(lid) = layer {
                            params["layer"] = serde_json::json!(lid);
                        }
                        self.run("slide.remove_cue", params);
                    } else if self.ui.last_active_area == ActiveArea::Navigator
                        && !self.ui.master_view
                        && !self.ui.story_view
                    {
                        self.delete_selected_slides();
                    } else {
                        self.delete_selection();
                    }
                } else if let Some(params) = menu::adapter(self, cmd.id) {
                    self.run(cmd.id, params);
                }
            }
        }
    }

    /// Ctrl+Arrow: right and left make the selected objects wider and narrower, down and up
    /// taller and shorter.
    fn resize_by_arrows(&mut self, ui: &Ui, step: f32) {
        for (key, dw, dh) in [
            (Key::ArrowRight, step, 0.0),
            (Key::ArrowLeft, -step, 0.0),
            (Key::ArrowDown, 0.0, step),
            (Key::ArrowUp, 0.0, -step),
        ] {
            if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, key)) {
                let keep = crate::properties::size::aspect_locked(ui.ctx());
                self.resize_selection(dw, dh, keep);
                ui.ctx().request_repaint();
            }
        }
    }

    /// Ctrl+B, Ctrl+I and Ctrl+U on a selected text box or shape act on all its text, as the
    /// ribbon's buttons do.
    fn format_selected_text(&mut self, ui: &Ui) {
        let has_text = crate::text_format::targets(self).is_ok_and(|targets| {
            targets.iter().any(|target| {
                self.session
                    .course
                    .slide(&target.slide)
                    .and_then(|slide| slide.object(&target.object))
                    .is_some_and(|(object, _)| {
                        matches!(
                            object.kind,
                            coursecraft_course::ObjectKind::Text { .. }
                                | coursecraft_course::ObjectKind::Shape { .. }
                        )
                    })
            })
        });
        if !has_text {
            return;
        }
        for (key, change) in [
            (Key::B, crate::text_format::Change::Bold),
            (Key::I, crate::text_format::Change::Italic),
            (Key::U, crate::text_format::Change::Underline),
        ] {
            if ui.input_mut(|i| Self::consume_command_only_key(i, key)) {
                crate::text_format::apply(self, &change);
            }
        }
    }

    /// Nudge what is selected for the arrow keys pressed: left, right, up, down.
    fn nudge_by_arrows(&mut self, ui: &Ui, step: f32, [left, right, up, down]: [bool; 4]) {
        let (dx, dy) = if left {
            (-step, 0.0)
        } else if right {
            (step, 0.0)
        } else if up {
            (0.0, -step)
        } else if down {
            (0.0, step)
        } else {
            return;
        };
        self.nudge_selection(dx, dy);
        ui.ctx().request_repaint();
    }

    fn handle_canvas_keys(&mut self, ui: &mut Ui, preview_has_focus: bool) {
        // Also bind Delete / Backspace (when no text field has focus) to object.delete
        if !preview_has_focus
            && !self.is_cropping()
            && self.ui.placement_tool.is_none()
            && self.ui.draw.is_none()
            && !self.ui.ai.open
            && !self.ui.alt.open
            && !self.ui.translate.open
            && !ui.ctx().egui_wants_keyboard_input()
            && !ui.memory(|m| m.focused().is_some())
            && !(self.ui.bottom_tab == BottomTab::States && self.ui.states.card_strip_focused)
        {
            let keys_blocked = self.edit_keys_blocked();
            let del_pressed = !keys_blocked
                && ui.input_mut(|i| {
                    i.consume_key(Modifiers::NONE, Key::Delete)
                        || i.consume_key(Modifiers::NONE, Key::Backspace)
                });
            if del_pressed {
                if crate::timeline::cuts::remove_selected_part(self) {
                    // A selected part of a clip owns Delete (M109 s7).
                } else if let Some((object, cue)) = self.ui.timeline.cue_selected.take() {
                    self.run(
                        "video.remove_cue",
                        serde_json::json!({
                            "slide": self.selection.slide,
                            "object": object,
                            "cue": cue,
                        }),
                    );
                } else if let Some((layer, cue)) = self.ui.timeline.slide_cue_selected.take() {
                    let mut params = serde_json::json!({
                        "slide": self.selection.slide,
                        "cue": cue,
                    });
                    if let Some(lid) = layer {
                        params["layer"] = serde_json::json!(lid);
                    }
                    self.run("slide.remove_cue", params);
                } else if self.ui.last_active_area == ActiveArea::Navigator
                    && !self.ui.master_view
                    && !self.ui.story_view
                {
                    self.delete_selected_slides();
                } else {
                    self.delete_selection();
                }
            }
            // A rename owns the keyboard from the frame it opens, before its
            // text field has taken egui focus, so the rename state itself must
            // block the C shortcut (the first typed letter belongs to the name).
            let rename_owns_keyboard = self.ui.inline_edit.is_some()
                || self.ui.timeline.object_rename.is_some()
                || self.ui.timeline.cue_rename.is_some()
                || self.ui.timeline.slide_cue_rename.is_some()
                || self.ui.scene_rename.is_some()
                || self.ui.slide_rename.is_some()
                || self.ui.master_rename.is_some()
                || self.ui.bank_rename.is_some()
                || self.ui.layers.rename.is_some()
                || self.ui.course_map.rename.is_some()
                || self.ui.course_map.slide_rename.is_some()
                || self.ui.states.renaming_state.is_some();
            // The cue lands on the selected layer's (or the slide's) timeline,
            // whose length can be shorter than the slide the playhead ticks
            // against, so clamp to the owner: past its end the cue sits at the
            // end, and a zero-length owner adds no cue at all.
            let cue_at_ms = self
                .session
                .course
                .slide(&self.selection.slide)
                .and_then(|slide| {
                    let owner_ms = match &self.selection.layer {
                        Some(lid) => slide
                            .layer(lid)
                            .map_or(slide.duration_ms, |layer| layer.duration_ms),
                        None => slide.duration_ms,
                    };
                    (owner_ms > 0).then(|| self.ui.timeline.playhead_ms.min(owner_ms))
                });
            if !keys_blocked
                && self.preview.is_none()
                && !rename_owns_keyboard
                && self.timeline_visible()
                && self.ui.timeline.timing_dialog.is_none()
                && self.ui.timeline.stagger_dialog.is_none()
                && self.ui.timeline.pending_clear_cues.is_none()
                && self.ui.timeline.pending_delete_cue.is_none()
                && (self.ui.timeline.focused || self.timeline_playback.is_playing())
                && cue_at_ms.is_some()
                && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::C))
            {
                let mut params = serde_json::json!({
                    "slide": self.selection.slide,
                    "at_ms": cue_at_ms.unwrap_or_default(),
                });
                if let Some(ref lid) = self.selection.layer {
                    params["layer"] = serde_json::json!(lid);
                }
                self.run("slide.add_cue", params);
            }

            if !keys_blocked && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)) {
                self.select_all_objects();
            }

            let shift = ui.input(|i| i.modifiers.shift);
            let nudge_mods = if shift {
                Modifiers::SHIFT
            } else {
                Modifiers::NONE
            };
            let step = if shift { 10.0 } else { 1.0 };
            // A key that is not held ends an arrow-key burst: the next nudge is a new undo step.
            let arrow_down = ui.input(|i| {
                [
                    Key::ArrowLeft,
                    Key::ArrowRight,
                    Key::ArrowUp,
                    Key::ArrowDown,
                ]
                .iter()
                .any(|key| i.key_down(*key))
            });
            if !arrow_down {
                self.ui.nudge_burst = None;
            }
            // With the slide list active, Up and Down walk the slides; Home and End
            // jump to the first and last. Shift extends the range.
            let slide_list_keys = !keys_blocked
                && self.ui.last_active_area == ActiveArea::Navigator
                && !self.ui.master_view
                && !self.ui.story_view;
            let slide_nav = if slide_list_keys {
                [
                    (Key::ArrowUp, slides::SlideNav::Prev),
                    (Key::ArrowDown, slides::SlideNav::Next),
                    (Key::Home, slides::SlideNav::First),
                    (Key::End, slides::SlideNav::Last),
                ]
                .into_iter()
                .find(|(key, _)| ui.input_mut(|i| i.consume_key(nudge_mods, *key)))
            } else {
                None
            };
            if let Some((_, nav)) = slide_nav {
                self.navigate_slides(nav, shift);
            }
            if shift && !keys_blocked && !self.ui.story_view && !slide_list_keys {
                self.table_cell_arrows(ui);
            }
            // Ctrl+Arrow resizes the selected objects instead of moving them.
            if !keys_blocked && !self.ui.story_view && !slide_list_keys {
                self.resize_by_arrows(ui, step);
                self.format_selected_text(ui);
            }
            // In the Course map the arrows move the map selection instead.
            let left = !keys_blocked
                && !self.ui.story_view
                && ui.input_mut(|i| i.consume_key(nudge_mods, Key::ArrowLeft));
            let right = !keys_blocked
                && !self.ui.story_view
                && ui.input_mut(|i| i.consume_key(nudge_mods, Key::ArrowRight));
            let up = !keys_blocked
                && !self.ui.story_view
                && !slide_list_keys
                && ui.input_mut(|i| i.consume_key(nudge_mods, Key::ArrowUp));
            let down = !keys_blocked
                && !self.ui.story_view
                && !slide_list_keys
                && ui.input_mut(|i| i.consume_key(nudge_mods, Key::ArrowDown));
            self.nudge_by_arrows(ui, step, [left, right, up, down]);

            // Alt+0 shows the whole slide on the timeline, Alt+1 the fixed scale at its normal
            // distance.
            if self.timeline_visible() && !keys_blocked {
                if ui.input_mut(|i| i.consume_key(Modifiers::ALT, Key::Num0)) {
                    crate::timeline_scale::whole_slide(self);
                } else if ui.input_mut(|i| i.consume_key(Modifiers::ALT, Key::Num1)) {
                    crate::timeline_scale::normal_distance(self);
                }
            }

            let fit_pressed = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Num0));
            let in_pressed = ui.input_mut(|i| {
                i.consume_key(Modifiers::COMMAND, Key::Equals)
                    || i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Plus)
                    || i.consume_key(Modifiers::COMMAND, Key::Plus)
            });
            let out_pressed = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Minus));
            if fit_pressed {
                self.ui.zoom = ZoomLevel::Fit;
            } else if in_pressed {
                self.zoom_in();
            } else if out_pressed {
                self.zoom_out();
            }

            let question_pressed = ui.input_mut(|i| {
                i.consume_key(Modifiers::SHIFT, Key::Slash)
                    || i.consume_key(Modifiers::NONE, Key::Questionmark)
            });
            if question_pressed {
                self.ui.show_shortcuts_dialog = !self.ui.show_shortcuts_dialog;
            }
        }
    }
}
