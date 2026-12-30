//! The learner's language picker of a course in several languages: a button on
//! the control strip and on the start gate, and the menu both open.
//!
//! Every language is named in itself. By keyboard, Up and Down move the
//! highlight, Enter or Space picks, Escape closes. The frame only reports a
//! pick ([`super::FrameOutput::language`]); the host shows the course in it.

use coursecraft_logic::Player;
use egui::{Align2, Color32, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, vec2};

use super::{
    SIZE_BODY, caption_menu::MenuKey, contrasting_fg, dim_text_color, paint_truncated_text,
    valid_rect,
};

const ROW: f32 = 34.0;
const PAD: f32 = 4.0;
const MIN_WIDTH: f32 = 160.0;
const MAX_WIDTH: f32 = 280.0;
const GATE_HEIGHT: f32 = 36.0;
const GATE_MARGIN: f32 = 10.0;
const FOCUS_RING: Color32 = Color32::from_rgb(0x4D, 0x9D, 0xFF);

/// A language the learner can pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageChoice {
    /// The language's tag.
    pub tag: String,
    /// Its name, in the language itself.
    pub name: String,
}

/// The languages on offer and the state of the menu. With fewer than two
/// languages there is no button and no menu.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LanguagePicker {
    /// The languages, the course's main one first.
    pub choices: Vec<LanguageChoice>,
    /// The language shown, an index into `choices`.
    pub current: usize,
    /// The start gate's control in the host's DOM layer has keyboard focus, so
    /// the button shows a focus ring.
    pub gate_focused: bool,
    pub(super) open: bool,
    /// The highlighted row while the menu is open.
    pub(super) cursor: usize,
    /// The highlight moved by keyboard: bring it into view.
    reveal: bool,
    /// Whether the open menu is being navigated by keyboard.
    keyboard_nav: bool,
    /// The row picked since the last frame was reported.
    picked: Option<usize>,
    /// The start gate's button on the last frame.
    pub(super) gate_button: Option<Rect>,
    /// The open menu on the last frame.
    pub(super) popup: Option<Rect>,
    /// Its rows on the last frame, cut to the menu's window.
    pub(super) row_rects: Vec<Rect>,
}

/// The colours of the control the menu belongs to.
#[derive(Debug, Clone, Copy)]
pub(super) struct Colors {
    pub text: Color32,
    pub accent: Color32,
    pub bar: Color32,
}

impl LanguagePicker {
    /// Whether there is something to pick.
    #[must_use]
    pub fn offered(&self) -> bool {
        self.choices.len() > 1
    }

    /// The start gate's button, while the gate shows one.
    #[must_use]
    pub fn gate_button_rect(&self) -> Option<Rect> {
        self.gate_button
    }

    /// Whether the menu is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The name of the highlighted language while the menu is open, else of the one shown.
    #[must_use]
    pub fn announced_name(&self) -> &str {
        let index = self.open_cursor().unwrap_or(self.current);
        self.choices
            .get(index)
            .map_or("", |choice| choice.name.as_str())
    }

    /// The name of the language shown.
    #[must_use]
    pub fn shown_name(&self) -> &str {
        self.choices
            .get(self.current)
            .map_or("", |choice| choice.name.as_str())
    }

    /// The highlighted row while the menu is open.
    pub(super) fn open_cursor(&self) -> Option<usize> {
        self.open.then_some(self.cursor)
    }

    /// How many rows the menu shows: none while it is closed.
    pub(super) fn rows(&self) -> usize {
        if self.open { self.choices.len() } else { 0 }
    }

    /// Highlight the row that has keyboard focus.
    pub(super) fn highlight(&mut self, row: usize) {
        if self.open && row != self.cursor && row < self.choices.len() {
            self.cursor = row;
            self.reveal = true;
        }
    }

    /// Open the menu, or close it when it is open.
    pub(super) fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.show_menu();
        }
    }

    pub(super) fn show_menu(&mut self) {
        self.open = self.offered();
        self.cursor = self.current;
        self.reveal = true;
        self.keyboard_nav = self.gate_focused;
    }

    /// Handle a key while the menu is open.
    pub(super) fn key(&mut self, key: MenuKey) {
        match key {
            MenuKey::Up => {
                self.cursor = self.cursor.saturating_sub(1);
                self.keyboard_nav = true;
            }
            MenuKey::Down => {
                self.cursor = (self.cursor + 1).min(self.choices.len().saturating_sub(1));
                self.keyboard_nav = true;
            }
            MenuKey::Close => {
                self.open = false;
                self.keyboard_nav = false;
            }
            MenuKey::Swallow => return,
            MenuKey::Pick => {
                self.keyboard_nav = false;
                self.pick(self.cursor);
            }
        }
        self.reveal = true;
    }

    pub(super) fn pick(&mut self, index: usize) {
        self.open = false;
        if index != self.current && index < self.choices.len() {
            self.picked = Some(index);
        }
    }

    /// The tag picked since the last call.
    pub(super) fn take_picked(&mut self) -> Option<String> {
        let index = self.picked.take()?;
        self.choices.get(index).map(|choice| choice.tag.clone())
    }

    pub(super) fn close(&mut self) {
        self.open = false;
        self.keyboard_nav = false;
        self.popup = None;
        self.row_rects.clear();
    }
}

pub(super) fn opaque(color: Color32) -> Color32 {
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    Color32::from_rgb(r, g, b)
}

/// A globe, drawn: the player's icon font has none.
fn paint_globe(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    let stroke = Stroke::new(1.4, color);
    painter.circle_stroke(center, radius, stroke);
    painter.line_segment(
        [center - vec2(radius, 0.0), center + vec2(radius, 0.0)],
        stroke,
    );
    let meridian: Vec<Pos2> = (0..=24_u8)
        .map(|step| {
            let angle = f32::from(step) / 24.0 * std::f32::consts::TAU;
            center + vec2(angle.cos() * radius * 0.45, angle.sin() * radius)
        })
        .collect();
    painter.add(egui::Shape::line(meridian, stroke));
}

/// The strip's button and, while it is open, its menu.
pub(super) fn draw_strip_button(
    ui: &Ui,
    player: &Player<'_>,
    full: Rect,
    rect: Option<Rect>,
    focus: &crate::focus::FocusManager,
    picker: &mut LanguagePicker,
    colors: Colors,
) {
    let enabled = !player.dialog_layer_open();
    let Some(rect) = rect.filter(|_| enabled) else {
        picker.close();
        return;
    };
    let was_open = picker.open;
    let response = ui
        .interact(rect, super::strip_id("language"), Sense::click())
        .on_hover_text(player.course().chrome_string("courseLanguage"))
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let corner = super::look::corner(ui.ctx(), 8);
    if was_open {
        ui.painter().rect_filled(rect, corner, colors.accent);
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, corner, Color32::from_white_alpha(0x1A));
    }
    let color = if was_open {
        contrasting_fg(colors.accent)
    } else {
        colors.text
    };
    paint_globe(ui.painter(), rect.center(), 8.0, color);
    if response.clicked() {
        if was_open {
            picker.close();
        } else {
            picker.show_menu();
        }
    }
    focus.paint_chrome(
        ui,
        rect,
        &crate::focus::ChromeButton::Language,
        colors.accent,
        colors.bar,
    );
    draw_menu(ui, full, rect, picker, focus.keyboard_mode(), colors);
}

/// The start gate's button, at the top corner the reading ends in, and its
/// menu while it is open.
pub(super) fn draw_gate_button(
    ui: &Ui,
    full: Rect,
    course: &coursecraft_course::Course,
    picker: &mut LanguagePicker,
) {
    picker.gate_button = None;
    let name = match picker.choices.get(picker.current) {
        Some(choice) if picker.offered() => choice.name.clone(),
        _ => {
            picker.close();
            return;
        }
    };
    let pal = super::look::palette_in(ui.ctx(), course);
    let colors = Colors {
        text: pal.drawer_text,
        accent: super::look::accent_in(ui.ctx(), course),
        bar: pal.ended_card,
    };
    let font = super::look::font(ui.ctx(), SIZE_BODY, false);
    let room = full.width() - 2.0 * GATE_MARGIN;
    let width = (super::measure(ui, &name, &font) + 46.0).min(room);
    let size = vec2(width, GATE_HEIGHT);
    let rtl = crate::chrome::course_is_rtl(course);
    let left = if rtl {
        full.left() + GATE_MARGIN
    } else {
        full.right() - GATE_MARGIN - width
    };
    let rect = Rect::from_min_size(Pos2::new(left, full.top() + GATE_MARGIN), size);
    if !valid_rect(rect) || !full.contains_rect(rect) {
        picker.close();
        return;
    }
    let response = ui
        .interact(
            rect,
            Id::unique("coursecraft_gate_language"),
            Sense::click(),
        )
        .on_hover_text(course.chrome_string("courseLanguage"))
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter().with_clip_rect(rect.expand(3.0));
    let corner = super::look::corner(ui.ctx(), 8);
    painter.rect_filled(rect, corner, colors.bar);
    if response.hovered() {
        painter.rect_filled(rect, corner, Color32::from_white_alpha(0x18));
    }
    if picker.gate_focused {
        painter.rect_stroke(
            rect.expand(2.0),
            corner,
            Stroke::new(2.0, FOCUS_RING),
            StrokeKind::Inside,
        );
    }
    let globe_x = if rtl {
        rect.right() - 18.0
    } else {
        rect.left() + 18.0
    };
    paint_globe(
        &painter,
        Pos2::new(globe_x, rect.center().y),
        7.0,
        colors.text,
    );
    let (at, align) = if rtl {
        (rect.right() - 34.0, Align2::RIGHT_CENTER)
    } else {
        (rect.left() + 34.0, Align2::LEFT_CENTER)
    };
    paint_truncated_text(
        &painter,
        Pos2::new(at, rect.center().y),
        align,
        rtl,
        &name,
        font,
        colors.text,
        rect.width() - 44.0,
        Some(&response),
    );
    if response.clicked() {
        if picker.open {
            picker.close();
        } else {
            picker.show_menu();
        }
    }
    picker.gate_button = Some(rect);
    draw_menu(
        ui,
        full,
        rect,
        picker,
        picker.gate_focused || picker.keyboard_nav,
        colors,
    );
}

/// Where the menu goes: above its button when it fits there, else below, and
/// never outside the frame. A long list scrolls.
pub(super) fn menu_rect(full: Rect, anchor: Rect, width: f32, rows: usize) -> Rect {
    popup_rect(full, anchor, width, ROW * rows as f32 + PAD * 2.0)
}

/// [`menu_rect`] for a list `wanted` points high.
pub(super) fn popup_rect(full: Rect, anchor: Rect, width: f32, wanted: f32) -> Rect {
    let above = anchor.top() - full.top() - 12.0;
    let below = full.bottom() - anchor.bottom() - 12.0;
    let up = above >= wanted || above >= below;
    let height = wanted.min(if up { above } else { below }).max(0.0);
    let top = if up {
        anchor.top() - 6.0 - height
    } else {
        anchor.bottom() + 6.0
    };
    let min_x = full.left() + PAD;
    let max_x = (full.right() - width - PAD).max(min_x);
    let left = coursecraft_course::safe_clamp(anchor.center().x - width * 0.5, min_x, max_x);
    Rect::from_min_size(Pos2::new(left, top), vec2(width, height))
}

fn draw_menu(
    ui: &Ui,
    full: Rect,
    anchor: Rect,
    picker: &mut LanguagePicker,
    keyboard: bool,
    colors: Colors,
) {
    picker.popup = None;
    picker.row_rects.clear();
    if !picker.open {
        return;
    }
    let font = super::look::font(ui.ctx(), SIZE_BODY, false);
    let widest = picker
        .choices
        .iter()
        .map(|choice| super::measure(ui, &choice.name, &font))
        .fold(0.0_f32, f32::max);
    let width = (widest + 40.0)
        .clamp(MIN_WIDTH, MAX_WIDTH)
        .min((full.width() - PAD * 2.0).max(1.0));
    let popup = menu_rect(full, anchor, width, picker.choices.len());
    if !valid_rect(popup) {
        picker.open = false;
        return;
    }
    let reveal = std::mem::take(&mut picker.reveal);
    let mut clicked = None;
    let mut rows = Vec::with_capacity(picker.choices.len());
    egui::Area::new(Id::unique("coursecraft-language-menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(popup.min)
        .constrain(false)
        .show(ui.ctx(), |ui| {
            ui.allocate_rect(popup, Sense::hover());
            ui.painter()
                .rect_filled(popup, super::look::corner(ui.ctx(), 10), opaque(colors.bar));
            ui.painter().rect_stroke(
                popup,
                super::look::corner(ui.ctx(), 10),
                Stroke::new(1.0, dim_text_color(colors.text, colors.bar)),
                StrokeKind::Inside,
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(popup.shrink(PAD))
                    .id_salt("coursecraft-language-rows"),
            );
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(&mut child, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    for (index, choice) in picker.choices.iter().enumerate() {
                        let highlighted = index == picker.cursor;
                        let selected = index == picker.current;
                        let response =
                            draw_row(ui, choice, selected, keyboard && highlighted, colors);
                        rows.push(response.rect.intersect(popup));
                        if highlighted && reveal {
                            response.scroll_to_me(None);
                        }
                        if response.clicked() {
                            clicked = Some(index);
                        }
                    }
                });
        });
    picker.popup = Some(popup);
    picker.row_rects = rows;
    if let Some(index) = clicked {
        picker.pick(index);
    } else if ui.input(|i| i.pointer.any_pressed())
        && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
        && !popup.contains(pos)
        && !anchor.contains(pos)
    {
        picker.open = false;
    }
}

fn draw_row(
    ui: &mut Ui,
    choice: &LanguageChoice,
    selected: bool,
    focused: bool,
    colors: Colors,
) -> egui::Response {
    let (row, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let corner = super::look::corner(ui.ctx(), 6);
    if selected {
        ui.painter().rect_filled(row, corner, colors.accent);
    } else if response.hovered() || focused {
        ui.painter()
            .rect_filled(row, corner, Color32::from_white_alpha(0x1A));
    }
    if focused {
        ui.painter().rect_stroke(
            row.shrink(1.0),
            corner,
            Stroke::new(2.0, FOCUS_RING),
            StrokeKind::Inside,
        );
    }
    paint_truncated_text(
        ui.painter(),
        row.center(),
        Align2::CENTER_CENTER,
        coursecraft_course::language_is_right_to_left(&choice.tag),
        &choice.name,
        super::look::font(ui.ctx(), SIZE_BODY, false),
        if selected {
            contrasting_fg(colors.accent)
        } else {
            colors.text
        },
        row.width() - 12.0,
        Some(&response),
    );
    response
}
