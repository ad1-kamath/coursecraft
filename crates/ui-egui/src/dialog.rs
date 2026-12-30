//! The one dialog frame every CourseCraft dialog goes through.
//!
//! A dialog built with [`Dialog`] always:
//! - opens centred in the area below the menu bar and toolbar, never over the menu bar and
//!   never past a window edge (it is constrained to [`dialog_area`] every frame);
//! - is no taller than that area: a tall body scrolls inside the dialog;
//! - has a compact title bar, with the title at the left and the close button at the right;
//! - keeps its action buttons in a footer strip that does not scroll, so they are always
//!   visible, right-aligned in one order (see [`Actions`]);
//! - has the same corners, margins and row spacing as every other dialog.
//!
//! Most dialogs only call [`Dialog::show`]. A dialog with action buttons calls
//! [`Dialog::show_with_footer`] and fills [`DialogUi::body`] then [`DialogUi::actions`].
//! A dialog with three or more groups of settings puts [`DialogUi::categories`] around its
//! body. Widths come from [`DIALOG_SMALL`], [`DIALOG_MEDIUM`], [`DIALOG_LARGE`] and
//! [`DIALOG_WIDE`]. The rules are in `docs/ui/shell-panels-dialogs.md`, "Dialogs".

use coursecraft_render::{
    CONTROL_PRIMARY, Icon, RADIUS_SM, SPACE_20, SPACE_LG, SPACE_MD, SPACE_XL,
};
use egui::{
    Align2, Context, CornerRadius, Frame, Id, InnerResponse, Margin, Pos2, Rect, ScrollArea, Sense,
    Shape, Stroke, Ui, UiBuilder, Vec2, WidgetText, Window, pos2, vec2,
};

pub use crate::dialog_form::{
    Form, GROUP_GAP, ROW_GAP, check_help, check_row, help, intro, section, two_columns,
};

/// Width of a confirmation, a warning or a form with a few short fields.
pub const DIALOG_SMALL: f32 = 420.0;
/// Width of a dialog with one form or one list.
pub const DIALOG_MEDIUM: f32 = 600.0;
/// Width of a dialog with categories, a preview or two columns.
pub const DIALOG_LARGE: f32 = 820.0;
/// Width of a dialog with categories, rows and a preview beside them. It leaves the learner's
/// player 500 points and still fits a window 1366 points wide.
pub const DIALOG_WIDE: f32 = 1160.0;
/// Height of a footer with one row of buttons.
const FOOTER_HEIGHT: f32 = CONTROL_PRIMARY + 2.0 * SPACE_LG;
/// Height of a dialog with categories. It does not change with the category.
pub const DIALOG_LARGE_HEIGHT: f32 = 560.0;

/// Gap between a dialog and the window edge or the toolbar above it.
pub const DIALOG_EDGE_GAP: f32 = 8.0;
/// Space between the dialog's left and right edges and its content.
pub const DIALOG_MARGIN: f32 = 20.0;
/// Width the window frame takes besides the body: left and right margins plus border.
const FRAME_CHROME_X: f32 = 2.0 * (DIALOG_MARGIN + 2.0);
/// Height of the title bar.
pub const TITLE_BAR_HEIGHT: f32 = 38.0;
/// Space above and below the body.
const BODY_MARGIN_Y: f32 = SPACE_20;
/// Height the window takes besides the body and the footer strip: the title bar, the space
/// above and below the body, and the outline. A little generous, so a capped dialog never
/// clips its footer.
const FRAME_CHROME: f32 = TITLE_BAR_HEIGHT + 2.0 * BODY_MARGIN_Y + 4.0;
/// How far the body's scrollbar moves into the dialog's right margin, so it never sits on
/// the content.
const SCROLL_GUTTER: f32 = 14.0;
/// Width of the side column with the categories.
pub const CATEGORY_WIDTH: f32 = 188.0;
/// Width of the side column in a dialog too narrow for [`CATEGORY_WIDTH`].
const CATEGORY_WIDTH_NARROW: f32 = 148.0;
/// Width of the side column when only the icons fit; the names are then tooltips.
const CATEGORY_WIDTH_ICONS: f32 = 44.0;
/// Height of one category.
pub const CATEGORY_ROW: f32 = 32.0;

fn top_inset_id() -> Id {
    Id::unique("coursecraft_dialog_top_inset")
}

fn footer_id(window: Id) -> Id {
    window.with("dialog_footer_height")
}

fn body_size_id(window: Id) -> Id {
    window.with("dialog_body_natural_size")
}

fn action_rect_id(action: Action) -> Id {
    Id::unique(("coursecraft_dialog_action_rect", action))
}
/// The frame in which a popup already answered the Escape key. Dialogs drawn later in the same
/// frame must not also close on that key press.
fn escape_claim_id() -> Id {
    Id::unique("coursecraft_dialog_escape_claim")
}

fn shown_id() -> Id {
    Id::unique("coursecraft_dialog_shown_frame")
}

/// Whether a [`Dialog`] was drawn this frame or the one before. Global shortcuts use it to
/// stay out of a dialog's way (the ribbon is drawn before the dialogs).
#[must_use]
pub fn any_open(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<u64>(shown_id()))
        .is_some_and(|frame| frame + 1 >= ctx.cumulative_frame_nr())
}

/// Whether a [`Dialog`] was drawn during the current frame (used by overlays drawn after
/// all dialogs, so they reappear immediately on the frame a dialog closes).
#[must_use]
pub(crate) fn any_open_this_frame(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<u64>(shown_id()))
        .is_some_and(|frame| frame == ctx.cumulative_frame_nr())
}

fn blocking_modal_id() -> Id {
    Id::unique("coursecraft_blocking_modal_shown_frame")
}

/// Whether a [`confirm_blocking`] modal was drawn on this frame or the previous frame
/// (app-level blocking modals such as unsaved-changes prompts draw after `Editor::show`).
#[must_use]
pub(crate) fn blocking_modal_open(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<u64>(blocking_modal_id()))
        .is_some_and(|frame| frame + 1 >= ctx.cumulative_frame_nr())
}

/// Record the y below the menu bar and toolbar. Dialogs open below it.
pub(crate) fn set_top_inset(ctx: &Context, y: f32) {
    ctx.data_mut(|d| d.insert_temp(top_inset_id(), y));
}

/// The area a dialog may occupy: the window below the menu bar and toolbar, inset by
/// [`DIALOG_EDGE_GAP`] on every side.
#[must_use]
pub fn dialog_area(ctx: &Context) -> Rect {
    let screen = ctx.content_rect();
    let top = ctx
        .data(|d| d.get_temp::<f32>(top_inset_id()))
        .unwrap_or(crate::TOP_BAR_HEIGHT)
        .max(crate::TOP_BAR_HEIGHT);
    let max_y = (screen.max.y - DIALOG_EDGE_GAP).max(screen.min.y + DIALOG_EDGE_GAP);
    let min_x = screen.min.x + DIALOG_EDGE_GAP;
    let max_x = (screen.max.x - DIALOG_EDGE_GAP).max(min_x);
    let min_area_h = 200.0_f32.min((max_y - (screen.min.y + DIALOG_EDGE_GAP)).max(0.0));
    let desired_min_y = screen.min.y + top + DIALOG_EDGE_GAP;
    let min_y = desired_min_y
        .min(max_y - min_area_h)
        .max(screen.min.y + DIALOG_EDGE_GAP);
    Rect::from_min_max(pos2(min_x, min_y), pos2(max_x, max_y))
}

/// A dialog window. See the module docs.
pub struct Dialog<'a> {
    title: WidgetText,
    id: Id,
    open: Option<&'a mut bool>,
    width: Option<f32>,
    height: Option<f32>,
    default_size: Option<Vec2>,
    resizable: bool,
    movable: bool,
    pinned_top: bool,
    close_on_escape: bool,
    fills: bool,
}

impl<'a> Dialog<'a> {
    /// A dialog with `title` and a fixed language-independent `id` (so its position,
    /// size and scroll state survive interface language changes).
    /// It is movable by its title bar, not resizable, not collapsible.
    pub fn new(title: impl Into<WidgetText>, id: Id) -> Self {
        Self {
            title: title.into(),
            id,
            open: None,
            width: None,
            height: None,
            default_size: None,
            resizable: false,
            movable: true,
            pinned_top: false,
            close_on_escape: true,
            fills: false,
        }
    }

    /// Show a close button in the title bar that clears `open`.
    #[must_use]
    pub fn open(mut self, open: &'a mut bool) -> Self {
        self.open = Some(open);
        self
    }

    /// The dialog's outer width in points.
    #[must_use]
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// A fixed outer height, for a dialog whose size must not follow its content (one with
    /// categories, say). It is capped to the room the window has.
    #[must_use]
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// The first size of a resizable dialog.
    #[must_use]
    pub fn default_size(mut self, size: impl Into<Vec2>) -> Self {
        self.default_size = Some(size.into());
        self
    }

    /// The body takes the height the dialog has, so the footer stays at the bottom edge of a
    /// resizable dialog and its list grows with it. Without this the dialog follows its content.
    #[must_use]
    pub fn fills(mut self) -> Self {
        self.fills = true;
        self
    }

    /// Let the user resize the dialog.
    #[must_use]
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// Whether the title bar drags the dialog (on by default).
    #[must_use]
    pub fn movable(mut self, movable: bool) -> Self {
        self.movable = movable;
        self
    }

    /// Open near the top of the dialog area and keep the top edge fixed as the height changes,
    /// instead of centring (for dialogs that grow, such as Find and Replace).
    #[must_use]
    pub fn pinned_top(mut self) -> Self {
        self.pinned_top = true;
        self
    }

    /// Whether pressing `Escape` closes the dialog when no popup is open (on by default).
    #[must_use]
    pub fn close_on_escape(mut self, close: bool) -> Self {
        self.close_on_escape = close;
        self
    }

    /// Show the dialog with one scrolling body.
    pub fn show<R>(
        self,
        ctx: &Context,
        add_body: impl FnOnce(&mut Ui) -> R,
    ) -> Option<InnerResponse<Option<R>>> {
        self.show_with_footer(ctx, |dialog| dialog.body(add_body))
    }

    /// Show the dialog. `content` calls [`DialogUi::body`] once and, if the dialog has action
    /// buttons, [`DialogUi::actions`] once after it.
    pub fn show_with_footer<R>(
        self,
        ctx: &Context,
        content: impl FnOnce(&mut DialogUi<'_>) -> R,
    ) -> Option<InnerResponse<Option<R>>> {
        let area = dialog_area(ctx);
        let font_h =
            coursecraft_render::ui_line_height(ctx, coursecraft_render::SIZE_BODY).unwrap_or(20.0);
        // Keep exact heights for standard line heights (English / Latin); grow only for taller scripts.
        let (title_bar_h, frame_chrome) = if font_h > 22.0 {
            let tbh = (font_h + 24.0).max(TITLE_BAR_HEIGHT);
            (tbh, (tbh + 2.0 * BODY_MARGIN_Y + 4.0).max(FRAME_CHROME))
        } else {
            (TITLE_BAR_HEIGHT, FRAME_CHROME)
        };
        let max_inner_w = (area.width() - FRAME_CHROME_X).max(120.0);
        let max_outer_h = area.height();
        let window_id = self.id;
        let title = self.title.text().to_owned();
        let style = ctx.global_style();
        let corner = CornerRadius::same(RADIUS_SM as u8);
        let mut window = Window::new(self.title)
            .id(window_id)
            .title_bar(false)
            .frame(
                Frame::window(&style)
                    .inner_margin(Margin::ZERO)
                    .corner_radius(corner),
            )
            .collapsible(false)
            .resizable(self.resizable)
            // The title bar below moves the window; a drag inside the body must not.
            .movable(false)
            .constrain_to(area)
            .max_size(vec2(area.width(), max_outer_h));
        // The place the dialog opens at. It returns there when the room for dialogs changes
        // (the program window is resized, the ribbon folds), unless the user has moved it.
        let (pivot, home) = if self.pinned_top {
            (
                Align2::CENTER_TOP,
                pos2(
                    area.center().x,
                    area.min.y + (area.height() * 0.1).min(40.0),
                ),
            )
        } else {
            (Align2::CENTER_CENTER, area.center())
        };
        window = window.pivot(pivot).default_pos(home);
        let drag_id = window_id.with("dialog_title_drag");
        let home_id = window_id.with("dialog_home");
        let last_home = ctx.data(|d| d.get_temp::<Option<Pos2>>(home_id));
        if self.movable
            && let Some(drag) = ctx.read_response(drag_id)
            && drag.dragged()
            && let Some(rect) = ctx.memory(|m| m.area_rect(window_id))
        {
            window =
                window.current_pos(pivot.pos_in_rect(&rect) + ctx.input(|i| i.pointer.delta()));
            ctx.data_mut(|d| d.insert_temp(home_id, None::<Pos2>));
        } else if last_home != Some(None) && last_home != Some(Some(home)) {
            window = window.current_pos(home);
            ctx.data_mut(|d| d.insert_temp(home_id, Some(home)));
        }
        let movable = self.movable;
        if let Some(size) = self.default_size {
            window = window.default_size(size.min(area.size()));
        } else if let Some(width) = self.width {
            window = window.default_width(width.min(area.width()));
        }
        let fixed_width = !self.resizable;
        let auto_sized = self.width.is_none() && self.default_size.is_none();
        let fixed_height = self.height.map(|h| h.min(area.height()));
        let fills = self.fills;
        let popup_was_open = egui::Popup::is_any_open(ctx);
        let frame = ctx.cumulative_frame_nr();
        if popup_was_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.data_mut(|d| d.insert_temp(escape_claim_id(), frame));
        }
        let close_on_escape = self.close_on_escape;
        let has_close = self.open.is_some();
        let mut close_clicked = false;
        let close_flag = &mut close_clicked;
        let show_window = |window: Window<'_>| {
            window.show(ctx, move |ui| {
                // Dialogs sit on `raised`: use the raised button rest and hover fills.
                coursecraft_render::raised_widget_visuals(ui.visuals_mut());
                visible_fields(ui);
                if auto_sized {
                    ui.set_max_width(area.width());
                }
                let raw_footer_h = ui
                    .ctx()
                    .data(|d| d.get_temp::<f32>(footer_id(window_id)))
                    // Not drawn yet: assume one row of buttons, so the dialog does not
                    // change its size and place on the next frame.
                    .unwrap_or(FOOTER_HEIGHT);
                let max_footer_h = (area.height() * 0.45).max(80.0);
                let footer_h = if raw_footer_h.is_finite() {
                    raw_footer_h.clamp(0.0, max_footer_h)
                } else {
                    0.0
                };
                let mut outer_height = area.height();
                let fill_height = if let Some(height) = fixed_height {
                    outer_height = height;
                    true
                } else {
                    if fills {
                        outer_height = outer_height.min(ui.available_height() + 2.0);
                    }
                    fills
                };
                let max_body_height = (outer_height - frame_chrome - footer_h).max(16.0);
                let gap = ui.spacing().item_spacing;
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                // Filled in after the content, when the dialog's real width is known.
                let title_shape = ui.painter().add(Shape::Noop);
                let text_shape = ui.painter().add(Shape::Noop);
                let strip_shape = ui.painter().add(Shape::Noop);
                let (title_rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), title_bar_h), Sense::hover());
                let content_top = ui.cursor().min.y;
                let mut strip = None;
                let result = Frame::NONE
                    .inner_margin(Margin {
                        left: DIALOG_MARGIN as i8,
                        right: DIALOG_MARGIN as i8,
                        top: BODY_MARGIN_Y as i8,
                        bottom: 0,
                    })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(gap.x, ROW_GAP);
                        let start_y = ui.cursor().min.y;
                        let mut dialog = DialogUi {
                            ui,
                            window_id,
                            max_body_width: max_inner_w,
                            max_body_height,
                            footer_height: footer_h,
                            start_y,
                            fixed_width,
                            force_wrap: auto_sized || max_inner_w < 720.0,
                            fill_height,
                            strip_top: None,
                            column: None,
                        };
                        let result = content(&mut dialog);
                        strip = dialog.strip_top;
                        let column = dialog.column;
                        if strip.is_none() {
                            ui.ctx()
                                .data_mut(|d| d.insert_temp(footer_id(window_id), 0.0_f32));
                            ui.add_space(BODY_MARGIN_Y - ROW_GAP);
                        }
                        if let Some((shape, rect)) = column {
                            // The side column runs from the title bar to the footer strip.
                            let bottom = strip.unwrap_or(ui.min_rect().max.y);
                            let rect = Rect::from_min_max(rect.min, pos2(rect.max.x, bottom));
                            let p = coursecraft_render::palette(ui.ctx());
                            let rtl = crate::i18n::is_rtl();
                            let radius = if rtl {
                                CornerRadius {
                                    se: if strip.is_none() { corner.se } else { 0 },
                                    ..CornerRadius::ZERO
                                }
                            } else {
                                CornerRadius {
                                    sw: if strip.is_none() { corner.sw } else { 0 },
                                    ..CornerRadius::ZERO
                                }
                            };
                            let border_x = if rtl { rect.min.x } else { rect.max.x };
                            ui.painter().set(
                                shape,
                                Shape::Vec(vec![
                                    Shape::rect_filled(rect, radius, p.panel),
                                    Shape::vline(
                                        border_x,
                                        rect.y_range(),
                                        Stroke::new(1.0, p.border),
                                    ),
                                ]),
                            );
                        }
                        result
                    })
                    .inner;
                let title_rect =
                    paint_chrome(ui, title_shape, strip_shape, title_rect, content_top, strip);
                *close_flag = title_bar(
                    ui,
                    text_shape,
                    title_rect,
                    &title,
                    has_close,
                    movable.then_some(drag_id),
                );
                result
            })
        };

        let mark_shown = |shown: bool, rect: Option<Rect>| {
            if shown {
                let frame = ctx.cumulative_frame_nr();
                ctx.data_mut(|d| d.insert_temp(shown_id(), frame));
                if let Some(r) = rect {
                    crate::tutorials::record_dialog(ctx, window_id, r);
                }
            }
        };
        if let Some(open) = self.open {
            let mut still_open = *open;
            let response = show_window(window.open(&mut still_open));
            still_open &= !close_clicked;
            mark_shown(
                response.is_some(),
                response.as_ref().map(|r| r.response.rect),
            );
            if response.is_some()
                && still_open
                && close_on_escape
                && ctx.data(|d| d.get_temp::<u64>(escape_claim_id())) != Some(frame)
                && !egui::Popup::is_any_open(ctx)
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                still_open = false;
            }
            *open = still_open;
            response
        } else {
            let response = show_window(window);
            mark_shown(
                response.is_some(),
                response.as_ref().map(|r| r.response.rect),
            );
            response
        }
    }
}

/// Ask a short question: a small dialog with one message and the buttons of `actions`.
///
/// Returns the clicked button; Escape and the close button count as [`Action::Cancel`]. The
/// title says what is about to happen and the primary button repeats the verb ("Delete
/// scene"), so the question can be answered without reading the message.
pub fn confirm(
    ctx: &Context,
    id: Id,
    title: &str,
    message: &str,
    actions: Actions<'_>,
) -> Option<Action> {
    let mut open = true;
    let clicked = Dialog::new(title, id)
        .open(&mut open)
        .width(DIALOG_SMALL)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                ui.add(egui::Label::new(message).wrap());
            });
            dialog.actions(actions)
        })
        .and_then(|response| response.inner)
        .flatten();
    if open { clicked } else { Some(Action::Cancel) }
}

/// Paint the title bar's and the footer strip's backgrounds and lines into the shapes kept for
/// them, now that the dialog's real size is known. Returns the title bar at its real width.
fn paint_chrome(
    ui: &Ui,
    title_shape: egui::layers::ShapeIdx,
    strip_shape: egui::layers::ShapeIdx,
    title_rect: Rect,
    content_top: f32,
    strip: Option<f32>,
) -> Rect {
    let corner = RADIUS_SM as u8;
    let full = ui.min_rect();
    let p = coursecraft_render::palette(ui.ctx());
    let line = Stroke::new(1.0, p.border);
    let title_rect = Rect::from_min_max(title_rect.min, pos2(full.max.x, title_rect.max.y));
    let top = CornerRadius {
        nw: corner,
        ne: corner,
        ..CornerRadius::ZERO
    };
    ui.painter().set(
        title_shape,
        Shape::Vec(vec![
            Shape::rect_filled(title_rect, top, p.panel),
            Shape::hline(title_rect.x_range(), content_top, line),
        ]),
    );
    if let Some(y) = strip {
        let rect = Rect::from_min_max(pos2(full.min.x, y), full.max);
        let bottom = CornerRadius {
            sw: corner,
            se: corner,
            ..CornerRadius::ZERO
        };
        ui.painter().set(
            strip_shape,
            Shape::Vec(vec![
                Shape::rect_filled(rect, bottom, p.panel),
                Shape::hline(rect.x_range(), y, line),
            ]),
        );
    }
    title_rect
}

/// Like [`confirm`], for a question that must be answered before anything else: the rest of
/// the window is dimmed and takes no input. A click outside counts as [`Action::Cancel`].
pub fn confirm_blocking(
    ctx: &Context,
    id: Id,
    title: &str,
    message: &str,
    actions: Actions<'_>,
) -> Option<Action> {
    let mode = coursecraft_render::theme_mode(ctx);
    let screen = ctx.content_rect();
    let width = DIALOG_SMALL.min((screen.width() - 2.0 * DIALOG_EDGE_GAP).max(120.0));
    let frame = Frame::window(&ctx.global_style())
        .inner_margin(Margin::ZERO)
        .corner_radius(CornerRadius::same(RADIUS_SM as u8));
    let mut close_clicked = false;
    let modal = egui::Modal::new(id)
        .frame(frame)
        .backdrop_color(crate::modal_backdrop_color(mode))
        .show(ctx, |ui| {
            ui.set_width(width);
            coursecraft_render::raised_widget_visuals(ui.visuals_mut());
            let gap = ui.spacing().item_spacing;
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let title_shape = ui.painter().add(Shape::Noop);
            let text_shape = ui.painter().add(Shape::Noop);
            let strip_shape = ui.painter().add(Shape::Noop);
            let (title_rect, _) =
                ui.allocate_exact_size(vec2(width, TITLE_BAR_HEIGHT), Sense::hover());
            let content_top = ui.cursor().min.y;
            let mut strip = None;
            let clicked = Frame::NONE
                .inner_margin(Margin {
                    left: DIALOG_MARGIN as i8,
                    right: DIALOG_MARGIN as i8,
                    top: BODY_MARGIN_Y as i8,
                    bottom: 0,
                })
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(gap.x, ROW_GAP);
                    let start_y = ui.cursor().min.y;
                    let mut dialog = DialogUi {
                        ui,
                        window_id: id,
                        max_body_width: (width - 2.0 * DIALOG_MARGIN).max(120.0),
                        max_body_height: (screen.height() * 0.6).max(80.0),
                        footer_height: 0.0,
                        start_y,
                        fixed_width: true,
                        force_wrap: true,
                        fill_height: false,
                        strip_top: None,
                        column: None,
                    };
                    dialog.body(|ui| {
                        ui.add(egui::Label::new(message).wrap());
                    });
                    let clicked = dialog.actions(actions);
                    strip = dialog.strip_top;
                    clicked
                })
                .inner;
            let title_rect =
                paint_chrome(ui, title_shape, strip_shape, title_rect, content_top, strip);
            close_clicked = title_bar(ui, text_shape, title_rect, title, true, None);
            clicked
        });
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(blocking_modal_id(), frame));
    crate::tutorials::record_dialog(ctx, id, modal.response.rect);
    let dismissed = modal.should_close() || close_clicked;
    modal.inner.or(dismissed.then_some(Action::Cancel))
}

/// Draw the title at the left of `rect` and the close button at its right. Returns true when
/// the close button was clicked. `drag` is the id that moves the dialog. The text goes into
/// `text_shape`, kept before the content, so the title stays the first text of the dialog.
fn title_bar(
    ui: &mut Ui,
    text_shape: egui::layers::ShapeIdx,
    rect: Rect,
    title: &str,
    has_close: bool,
    drag: Option<Id>,
) -> bool {
    let p = coursecraft_render::palette(ui.ctx());
    let rtl = crate::i18n::is_rtl();
    let (mut text_left, mut text_right) = (rect.min.x + DIALOG_MARGIN, rect.max.x - DIALOG_MARGIN);
    let mut close_rect = None;
    if has_close {
        let button_cx = if rtl {
            rect.min.x + 6.0 + 14.0
        } else {
            rect.max.x - 6.0 - 14.0
        };
        let button = Rect::from_center_size(pos2(button_cx, rect.center().y), Vec2::splat(28.0));
        if rtl {
            text_left = button.max.x + SPACE_MD;
        } else {
            text_right = button.min.x - SPACE_MD;
        }
        close_rect = Some(button);
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        title.to_owned(),
        egui::TextStyle::Name("title".into()).resolve(ui.style()),
        p.text,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((text_right - text_left).max(20.0));
    let galley = ui.painter().layout_job(job);
    let elided = galley.elided;
    let text_x = if rtl {
        text_right - galley.size().x
    } else {
        text_left
    };
    let pos = pos2(text_x, rect.center().y - galley.size().y * 0.5);
    ui.painter()
        .set(text_shape, Shape::galley(pos, galley, p.text));

    let handle = if rtl {
        Rect::from_min_max(pos2(text_left, rect.min.y), rect.max)
    } else {
        Rect::from_min_max(rect.min, pos2(text_right, rect.max.y))
    };
    if let Some(id) = drag {
        let resp = ui.interact(handle, id, Sense::DRAG);
        if elided {
            resp.on_hover_text(title);
        }
    }
    let Some(button) = close_rect else {
        return false;
    };
    let resp = ui
        .interact(
            button,
            ui.scope_id().with("dialog_close_button"),
            Sense::click(),
        )
        .on_hover_text(crate::tl!("Close"));
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, crate::tl!("Close window"))
    });
    let radius = CornerRadius::same(RADIUS_SM as u8);
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(button, radius, p.pressed);
    } else if resp.hovered() {
        ui.painter().rect_filled(button, radius, p.hover);
    }
    let color = if resp.hovered() || resp.has_focus() {
        p.text
    } else {
        p.text_secondary
    };
    let cross = Rect::from_center_size(button.center(), Vec2::splat(10.0));
    let stroke = Stroke::new(1.5, color);
    ui.painter()
        .line_segment([cross.left_top(), cross.right_bottom()], stroke);
    ui.painter()
        .line_segment([cross.right_top(), cross.left_bottom()], stroke);
    crate::widgets::paint_focus_ring(ui, button, radius, &resp);
    resp.clicked()
}

/// Give the text fields the button fill where the dialog and the fields have the same colour
/// (the light mode), so an empty field can be seen.
fn visible_fields(ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    if p.raised == p.input {
        let fill = ui.visuals().widgets.inactive.weak_bg_fill;
        ui.visuals_mut().text_edit_bg_color = Some(fill);
    }
}

/// The dialog scrollbar: slim, grey, and only as visible as it needs to be.
fn slim_scrollbar(ui: &mut Ui) {
    ui.spacing_mut().scroll = egui::style::ScrollStyle {
        bar_width: 8.0,
        floating_width: 6.0,
        floating_allocated_width: 0.0,
        dormant_background_opacity: 0.0,
        active_background_opacity: 0.0,
        interact_background_opacity: 0.0,
        dormant_handle_opacity: 0.35,
        active_handle_opacity: 0.45,
        interact_handle_opacity: 0.6,
        ..egui::style::ScrollStyle::floating()
    };
}

/// One entry of the side column of [`DialogUi::categories`].
#[derive(Debug, Clone, Copy)]
pub struct Category<'a, K> {
    /// What the dialog remembers as selected.
    pub key: K,
    /// None for a long list of names, such as the actions of a trigger.
    pub icon: Option<Icon>,
    /// The translated name.
    pub label: &'a str,
    /// The heading this category is the first one under.
    heading: Option<&'a str>,
    /// Why the category cannot be chosen now.
    disabled: Option<&'a str>,
}

impl<'a, K> Category<'a, K> {
    #[must_use]
    pub fn new(key: K, icon: Icon, label: &'a str) -> Self {
        Self {
            icon: Some(icon),
            ..Self::plain(key, label)
        }
    }

    /// A name without an icon.
    #[must_use]
    pub fn plain(key: K, label: &'a str) -> Self {
        Self {
            key,
            icon: None,
            label,
            heading: None,
            disabled: None,
        }
    }

    /// Write `heading` above this category: it is the first of a group.
    #[must_use]
    pub fn under(mut self, heading: &'a str) -> Self {
        self.heading = Some(heading);
        self
    }

    /// When not `enabled` the category cannot be chosen, and its tooltip gives `reason`.
    #[must_use]
    pub fn enabled(mut self, enabled: bool, reason: &'a str) -> Self {
        self.disabled = (!enabled).then_some(reason);
        self
    }
}

/// The inside of a [`Dialog`]: a scrolling body and an optional fixed footer.
pub struct DialogUi<'u> {
    ui: &'u mut Ui,
    window_id: Id,
    max_body_width: f32,
    max_body_height: f32,
    /// The footer height the body was sized for: the one drawn last time.
    footer_height: f32,
    start_y: f32,
    fixed_width: bool,
    force_wrap: bool,
    /// The body takes its whole height even when its content is shorter.
    fill_height: bool,
    /// Top of the footer strip, once drawn.
    strip_top: Option<f32>,
    /// The side column's background shape and area, once drawn.
    column: Option<(egui::layers::ShapeIdx, Rect)>,
}

/// Thin, space-reserving scrollbar matching the panels in both light and dark
/// themes (avoids egui's 10 px solid black/white bar when `floating = false`).
pub(crate) fn apply_thin_scrollbar(scroll: &mut egui::style::ScrollStyle) {
    scroll.floating = true;
    scroll.bar_width = 8.0;
    scroll.floating_width = 4.0;
    scroll.floating_allocated_width = 8.0;
    scroll.foreground_color = true;
    scroll.dormant_background_opacity = 0.0;
    scroll.active_background_opacity = 0.12;
    scroll.interact_background_opacity = 0.2;
    scroll.dormant_handle_opacity = 0.3;
    scroll.active_handle_opacity = 0.5;
    scroll.interact_handle_opacity = 0.75;
}

impl DialogUi<'_> {
    /// The dialog's scrolling body. It grows with its content up to the dialog's maximum
    /// height, then scrolls. In a dialog of fixed height it fills that height.
    pub fn body<R>(&mut self, add_body: impl FnOnce(&mut Ui) -> R) -> R {
        let fixed_width = self.fixed_width;
        let force_wrap = self.force_wrap;
        let max_w = self.max_body_width;
        let fill = self.fill_height;
        // Whatever the dialog drew above the body is not available to it.
        let above = (self.ui.cursor().min.y - self.start_y).max(0.0);
        // egui sizes a scroll area from the room it has, and a window's room is only what it
        // already is, so give the area its full height up front; it shrinks to its content.
        let height = (self.max_body_height - above).max(16.0);
        let width = self.ui.available_width().min(max_w);
        let rtl = crate::i18n::is_rtl();
        // Put the scrollbar gutter on the trailing edge (left in RTL, right in LTR) so
        // the scrollbar never crowds the text, and indent RTL content by the same gutter
        // so the leading edge stays flush with `content_rect.max.x`.
        let mut room = self.ui.available_rect_before_wrap();
        if rtl {
            room.min.x -= SCROLL_GUTTER;
        } else {
            room.max.x += SCROLL_GUTTER;
        }
        let mut child = self.ui.new_child(UiBuilder::new().max_rect(room));
        slim_scrollbar(&mut child);
        let prev_size = self
            .ui
            .ctx()
            .data(|d| d.get_temp::<Vec2>(body_size_id(self.window_id)))
            .unwrap_or(Vec2::ZERO);
        let needs_h_scroll = prev_size.x > max_w + 1.0;
        let mut scroll = ScrollArea::new([needs_h_scroll, true])
            .id_salt(self.window_id.with("dialog_body"))
            .auto_shrink([!fixed_width && !fill, !fill])
            .max_height(height)
            .min_scrolled_height(height);
        if needs_h_scroll || child.available_width() > max_w + SCROLL_GUTTER {
            scroll = scroll.max_width(max_w + SCROLL_GUTTER);
        }
        let output = scroll.show(&mut child, |ui| {
            #[cfg(test)]
            crate::scroll_audit::record_scroll(ui.ctx(), ui.layer_id(), ui.clip_rect(), true, true);
            if rtl {
                ui.set_max_width((width + SCROLL_GUTTER).min(self.max_body_width + SCROLL_GUTTER));
            } else {
                ui.set_max_width(width);
                if fixed_width || fill {
                    ui.set_min_width(width);
                }
            }
            if force_wrap {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            }
            if rtl {
                Frame::NONE
                    .inner_margin(Margin {
                        left: SCROLL_GUTTER as i8,
                        ..Margin::ZERO
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(width);
                        if fixed_width || fill {
                            ui.set_min_width(width);
                        }
                        crate::i18n::column(ui, add_body).inner
                    })
                    .inner
            } else {
                add_body(ui)
            }
        });
        let content_size = output.content_size;
        self.ui
            .ctx()
            .data_mut(|d| d.insert_temp(body_size_id(self.window_id), content_size));
        if (content_size.x > max_w + 1.0) != needs_h_scroll {
            self.ui.ctx().request_repaint();
        }
        let mut used = child.min_rect();
        if rtl {
            let inner_w = (content_size.x - SCROLL_GUTTER).max(0.0);
            used.min.x = (used.min.x + SCROLL_GUTTER)
                .min(used.max.x - inner_w)
                .min(used.max.x);
        } else {
            used.max.x = (used.max.x - SCROLL_GUTTER)
                .max(used.min.x + content_size.x)
                .max(used.min.x);
        }
        self.ui.advance_cursor_after_rect(used);
        output.inner
    }

    /// The dialog's body without an outer [`ScrollArea`], for dialogs that manage their own
    /// internal scrolling (such as a table or virtualised list) so they never nest vertical
    /// scroll areas. When the window is too small to hold the body alongside the footer and
    /// close button, it falls back to scrolling so every control stays reachable on screen.
    pub fn body_unscrolled<R>(&mut self, add_body: impl FnOnce(&mut Ui) -> R) -> R {
        let fixed_width = self.fixed_width;
        let force_wrap = self.force_wrap;
        let max_w = self.max_body_width;
        let fill = self.fill_height;
        let above = (self.ui.cursor().min.y - self.start_y).max(0.0);
        let height = (self.max_body_height - above).max(16.0);
        let window_tight = self.max_body_height < 360.0 || max_w < 720.0;
        let prev_size = self
            .ui
            .ctx()
            .data(|d| d.get_temp::<Vec2>(body_size_id(self.window_id)))
            .unwrap_or(Vec2::ZERO);
        let needs_h_scroll = window_tight && prev_size.x > max_w + 2.0;
        let needs_v_scroll = window_tight && prev_size.y > height + 4.0;
        if needs_h_scroll || needs_v_scroll {
            slim_scrollbar(self.ui);
            let mut scroll = ScrollArea::new([needs_h_scroll, needs_v_scroll])
                .id_salt(self.window_id.with("dialog_body_overflow"))
                .auto_shrink([!fill, !fill])
                .max_height(height);
            if needs_h_scroll || self.ui.available_width() > max_w {
                scroll = scroll.max_width(max_w);
            }
            let out = scroll.show(self.ui, |ui| {
                if ui.available_width() > max_w {
                    ui.set_max_width(max_w);
                }
                if force_wrap {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                }
                if fill {
                    ui.set_min_height(height);
                }
                if fixed_width {
                    ui.set_min_width(ui.available_width().min(max_w));
                }
                if crate::i18n::is_rtl() {
                    crate::i18n::column(ui, add_body).inner
                } else {
                    add_body(ui)
                }
            });
            let content_size = out.content_size;
            self.ui
                .ctx()
                .data_mut(|d| d.insert_temp(body_size_id(self.window_id), content_size));
            if (content_size.x > max_w + 2.0) != needs_h_scroll
                || (content_size.y > height + 4.0) != needs_v_scroll
            {
                self.ui.ctx().request_repaint();
            }
            out.inner
        } else {
            let scoped = self.ui.scope(|ui| {
                if crate::i18n::is_rtl() {
                    apply_thin_scrollbar(&mut ui.spacing_mut().scroll);
                }
                if ui.available_width() > max_w {
                    ui.set_max_width(max_w);
                }
                if force_wrap {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                }
                if fill || ui.available_height() > height {
                    ui.set_max_height(height);
                }
                if fill {
                    ui.set_min_height(height);
                }
                if fixed_width {
                    ui.set_min_width(ui.available_width().min(max_w));
                }
                if crate::i18n::is_rtl() {
                    crate::i18n::column(ui, add_body).inner
                } else {
                    add_body(ui)
                }
            });
            let content_size = scoped.response.rect.size();
            self.ui
                .ctx()
                .data_mut(|d| d.insert_temp(body_size_id(self.window_id), content_size));
            if content_size.x > max_w + 2.0 || content_size.y > height + 4.0 {
                self.ui.ctx().request_repaint();
            }
            scoped.inner
        }
    }

    /// Side categories: names in a column at the left, the content of the selected one at the
    /// right. `content` calls [`DialogUi::body`] or [`DialogUi::body_unscrolled`] once. The
    /// footer comes after this call and runs across the whole dialog.
    ///
    /// The dialog's size does not depend on the category, so give it a [`Dialog::height`] or
    /// a first size. Keep `selected` in the editor's state: the dialog then opens again where
    /// the author left it. Up, Down, Home and End move through the column when it has the
    /// keyboard focus.
    pub fn categories<K: Copy + PartialEq, R>(
        &mut self,
        selected: &mut K,
        categories: &[Category<'_, K>],
        content: impl FnOnce(&mut DialogUi<'_>, K) -> R,
    ) -> R {
        let inner = self.ui.available_rect_before_wrap();
        let above = (inner.min.y - self.start_y).max(0.0);
        let height = (self.max_body_height - above).max(60.0);
        let whole = inner.width() + 2.0 * DIALOG_MARGIN;
        let column_width = if whole >= DIALOG_MEDIUM {
            CATEGORY_WIDTH
        } else if whole >= DIALOG_SMALL || categories.iter().any(|c| c.icon.is_none()) {
            CATEGORY_WIDTH_NARROW
        } else {
            CATEGORY_WIDTH_ICONS
        };
        let rtl = crate::i18n::is_rtl();
        let column = if rtl {
            Rect::from_min_size(
                pos2(
                    inner.max.x + DIALOG_MARGIN - column_width,
                    inner.min.y - BODY_MARGIN_Y,
                ),
                vec2(column_width, height + 2.0 * BODY_MARGIN_Y),
            )
        } else {
            Rect::from_min_size(
                pos2(inner.min.x - DIALOG_MARGIN, inner.min.y - BODY_MARGIN_Y),
                vec2(column_width, height + 2.0 * BODY_MARGIN_Y),
            )
        };
        let shape = self.ui.painter().add(Shape::Noop);
        self.column = Some((shape, column));
        let mut column_ui = self.ui.new_child(
            UiBuilder::new()
                .id_salt("dialog_categories")
                .max_rect(column.shrink2(vec2(0.0, SPACE_MD))),
        );
        category_column(&mut column_ui, selected, categories);

        let current = *selected;
        let index = categories.iter().position(|c| c.key == current);
        let content_rect = if rtl {
            Rect::from_min_max(
                inner.min,
                pos2(column.min.x - DIALOG_MARGIN, inner.min.y + height),
            )
        } else {
            Rect::from_min_max(
                pos2(column.max.x + DIALOG_MARGIN, inner.min.y),
                pos2(inner.max.x, inner.min.y + height),
            )
        };
        let mut content_ui = self.ui.new_child(
            UiBuilder::new()
                .id_salt(("dialog_category", index))
                .max_rect(content_rect),
        );
        let mut dialog = DialogUi {
            window_id: self.window_id.with(("category", index)),
            max_body_width: content_rect.width().max(120.0),
            max_body_height: height,
            footer_height: 0.0,
            start_y: inner.min.y,
            fixed_width: true,
            force_wrap: self.force_wrap || content_rect.width() < 720.0,
            fill_height: true,
            strip_top: None,
            column: None,
            ui: &mut content_ui,
        };
        let result = content(&mut dialog, current);
        let mut used = content_ui.min_rect().union(content_rect);
        used.min.x = inner.min.x;
        used.max.x = inner.max.x;
        self.ui.advance_cursor_after_rect(used);
        result
    }

    /// A scrolling body `width` wide, with something beside it that stays in view: the preview
    /// of what the rows change. Both use `state`. A dialog too narrow for both shows the rows.
    pub fn body_beside<S>(
        &mut self,
        state: &mut S,
        width: f32,
        rows: impl FnOnce(&mut Ui, &mut S),
        beside: impl FnOnce(&mut Ui, &mut S),
    ) {
        let room = self.ui.available_rect_before_wrap();
        let above = (room.min.y - self.start_y).max(0.0);
        let height = (self.max_body_height - above).max(60.0);
        let rtl = crate::i18n::is_rtl();
        let rest = room.width() - width - 2.0 * DIALOG_MARGIN;
        let width = if rest < 120.0 { room.width() } else { width };
        let rows_rect = if rtl {
            Rect::from_min_size(pos2(room.max.x - width, room.min.y), vec2(width, height))
        } else {
            Rect::from_min_size(room.min, vec2(width, height))
        };
        let mut rows_ui = self
            .ui
            .new_child(UiBuilder::new().id_salt("dialog_rows").max_rect(rows_rect));
        DialogUi {
            window_id: self.window_id.with("rows"),
            max_body_width: width.max(120.0),
            max_body_height: height,
            footer_height: 0.0,
            start_y: room.min.y,
            fixed_width: true,
            force_wrap: self.force_wrap || width < 720.0,
            fill_height: true,
            strip_top: None,
            column: None,
            ui: &mut rows_ui,
        }
        .body(|ui| rows(ui, state));
        if rest >= 120.0 {
            let x = if rtl {
                rows_rect.min.x - DIALOG_MARGIN
            } else {
                rows_rect.max.x + DIALOG_MARGIN
            };
            let border = coursecraft_render::palette(self.ui.ctx()).border;
            self.ui.painter().vline(
                x,
                rows_rect.y_range().expand(BODY_MARGIN_Y),
                Stroke::new(1.0, border),
            );
            let beside_rect = if rtl {
                Rect::from_min_max(room.min, pos2(x - DIALOG_MARGIN, rows_rect.max.y))
            } else {
                Rect::from_min_max(
                    pos2(x + DIALOG_MARGIN, room.min.y),
                    pos2(room.max.x, rows_rect.max.y),
                )
            };
            let mut beside_ui = self.ui.new_child(
                UiBuilder::new()
                    .id_salt("dialog_beside")
                    .max_rect(beside_rect),
            );
            beside(&mut beside_ui, state);
        }
        self.ui
            .advance_cursor_after_rect(Rect::from_min_size(room.min, vec2(room.width(), height)));
    }

    /// The footer strip for the action buttons: below the body, set apart by a line, never
    /// scrolled away. Dialogs reach it through [`DialogUi::actions`], which fixes the order.
    fn footer<R>(&mut self, add_footer: impl FnOnce(&mut Ui) -> R) -> R {
        self.ui.add_space(BODY_MARGIN_Y - ROW_GAP);
        let top = self.ui.cursor().min.y;
        self.strip_top = Some(top);
        let mut child = self
            .ui
            .new_child(UiBuilder::new().max_rect(self.ui.available_rect_before_wrap()));
        child.add_space(SPACE_LG);
        let result = if crate::i18n::is_rtl() {
            crate::i18n::column(&mut child, add_footer).inner
        } else {
            add_footer(&mut child)
        };
        child.add_space(SPACE_LG - ROW_GAP);
        let mut used = child.min_rect();
        let height = (used.max.y - top).max(0.0);
        // A footer that just grew (a progress row appeared) would push the edge of a dialog of a
        // set height, and a resizable window keeps the size it was pushed to. The body gives way
        // on the next frame instead.
        if self.fill_height && height > self.footer_height {
            used.max.y = top + self.footer_height;
            self.ui.ctx().request_repaint();
        }
        self.ui.advance_cursor_after_rect(used);
        let window_id = self.window_id;
        let prev = self
            .ui
            .ctx()
            .data(|d| d.get_temp::<f32>(footer_id(window_id)))
            .unwrap_or(0.0);
        self.ui
            .ctx()
            .data_mut(|d| d.insert_temp(footer_id(window_id), height));
        if (prev - height).abs() > 1.0 {
            self.ui.ctx().request_repaint();
        }
        result
    }

    /// The footer with its buttons in the one order CourseCraft uses. See [`Actions`].
    pub fn actions(&mut self, actions: Actions<'_>) -> Option<Action> {
        self.footer(|ui| actions.show(ui))
    }

    /// Like [`DialogUi::actions`], with something at the far left of the footer: help, a
    /// secondary command or a short note.
    pub fn actions_with<R>(
        &mut self,
        actions: Actions<'_>,
        start: impl FnOnce(&mut Ui) -> R,
    ) -> (R, Option<Action>) {
        self.footer(|ui| actions.show_with(ui, start))
    }

    /// Where a button of [`DialogUi::actions`] was drawn, right after that call.
    #[must_use]
    pub fn action_rect(&self, action: Action) -> Option<Rect> {
        self.ui.ctx().data(|d| d.get_temp(action_rect_id(action)))
    }

    /// The underlying ui, for content that sits outside the body and footer (rare).
    pub fn ui(&mut self) -> &mut Ui {
        self.ui
    }
}

/// Draw the side column and move the selection.
#[allow(clippy::cognitive_complexity)]
fn category_column<K: Copy + PartialEq>(
    ui: &mut Ui,
    selected: &mut K,
    categories: &[Category<'_, K>],
) {
    let p = coursecraft_render::palette(ui.ctx());
    let rtl = crate::i18n::is_rtl();
    ui.spacing_mut().item_spacing.y = 2.0;
    let width = ui.available_width();
    let icons_only = width < CATEGORY_WIDTH_NARROW - 1.0;
    let list_id = ui.scope_id().with("list");
    let current = categories.iter().position(|c| c.key == *selected);
    let row_id = |index: usize| list_id.with(index);

    // Move with the keyboard before drawing, so the new row is drawn selected at once.
    let focused = current.filter(|i| ui.memory(|m| m.has_focus(row_id(*i))));
    let mut picked = None;
    if let Some(index) = focused {
        let last = categories.len().saturating_sub(1);
        let next = ui.input_mut(|i| {
            let none = egui::Modifiers::NONE;
            if i.consume_key(none, egui::Key::ArrowDown) {
                Some((index + 1).min(last))
            } else if i.consume_key(none, egui::Key::ArrowUp) {
                Some(index.saturating_sub(1))
            } else if i.consume_key(none, egui::Key::Home) {
                Some(0)
            } else if i.consume_key(none, egui::Key::End) {
                Some(last)
            } else {
                None
            }
        });
        if let Some(next) = next {
            picked = Some(next);
            ui.memory_mut(|m| m.request_focus(row_id(next)));
        }
    }
    if let Some(category) = picked
        .and_then(|i| categories.get(i))
        .filter(|c| c.disabled.is_none())
    {
        *selected = category.key;
    }

    slim_scrollbar(ui);
    // A long list opens at the current choice, not where it was last scrolled to.
    let pass = ui.ctx().cumulative_pass_nr();
    let shown_id = list_id.with("shown");
    let last_shown = ui.data_mut(|d| {
        let last = d.get_temp::<u64>(shown_id);
        d.insert_temp(shown_id, pass);
        last
    });
    let just_opened = last_shown.is_none_or(|last| last + 1 < pass);
    let nothing_selected = !categories.iter().any(|c| c.key == *selected);
    ScrollArea::vertical()
        .id_salt("dialog_category_list")
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for (index, category) in categories.iter().enumerate() {
                let is_selected = category.key == *selected;
                let enabled = category.disabled.is_none();
                if let Some(heading) = category.heading {
                    if index > 0 {
                        ui.add_space(SPACE_MD);
                    }
                    ui.allocate_ui_with_layout(
                        vec2(width, ui.spacing().interact_size.y),
                        crate::i18n::row_layout(),
                        |ui| {
                            ui.add_space(DIALOG_MARGIN);
                            ui.label(coursecraft_render::caption(heading).color(p.text_secondary));
                        },
                    );
                }
                let (rect, _) = ui.allocate_exact_size(vec2(width, CATEGORY_ROW), Sense::hover());
                // Only the selected row is a Tab stop; the arrows reach the others.
                let sense = if !enabled {
                    Sense::hover()
                } else if is_selected || (nothing_selected && index == 0) {
                    Sense::click()
                } else {
                    Sense::CLICK
                };
                let resp = ui.interact(rect, row_id(index), sense);
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::Tab,
                        enabled,
                        is_selected,
                        category.label,
                    )
                });
                if resp.has_focus() {
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(
                            resp.id,
                            egui::EventFilter {
                                vertical_arrows: true,
                                ..Default::default()
                            },
                        );
                    });
                }
                if resp.clicked() {
                    *selected = category.key;
                }
                if is_selected && (just_opened || picked.is_some()) {
                    ui.scroll_to_rect_animation(
                        rect,
                        just_opened.then_some(egui::Align::Center),
                        egui::style::ScrollAnimation::none(),
                    );
                }
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                if is_selected {
                    ui.painter()
                        .rect_filled(rect, CornerRadius::ZERO, p.accent_subtle);
                    let stripe_x = if rtl { rect.max.x - 3.0 } else { rect.min.x };
                    ui.painter().rect_filled(
                        Rect::from_min_size(pos2(stripe_x, rect.min.y), vec2(3.0, rect.height())),
                        CornerRadius::ZERO,
                        p.accent,
                    );
                } else if enabled && resp.hovered() {
                    ui.painter().rect_filled(rect, CornerRadius::ZERO, p.hover);
                }
                let icon_x = if icons_only {
                    rect.center().x
                } else if rtl {
                    rect.max.x - DIALOG_MARGIN - coursecraft_render::ICON_SM * 0.5
                } else {
                    rect.min.x + DIALOG_MARGIN + coursecraft_render::ICON_SM * 0.5
                };
                let ink = if enabled { p.text } else { p.text_disabled };
                let icon_color = if !enabled {
                    p.text_disabled
                } else if is_selected {
                    p.accent_text
                } else {
                    p.text_secondary
                };
                if let Some(icon) = category.icon {
                    ui.painter().text(
                        pos2(icon_x, rect.center().y),
                        Align2::CENTER_CENTER,
                        icon.codepoint(),
                        egui::FontId::new(
                            coursecraft_render::ICON_SM,
                            egui::FontFamily::Name("phosphor".into()),
                        ),
                        icon_color,
                    );
                }
                let mut elided = icons_only;
                if !icons_only {
                    let (text_left, text_right) = if rtl {
                        let right = if category.icon.is_some() {
                            icon_x - coursecraft_render::ICON_SM * 0.5 - SPACE_MD
                        } else {
                            rect.max.x - DIALOG_MARGIN
                        };
                        (rect.min.x + SPACE_MD, right)
                    } else {
                        let left = if category.icon.is_some() {
                            icon_x + coursecraft_render::ICON_SM * 0.5 + SPACE_MD
                        } else {
                            rect.min.x + DIALOG_MARGIN
                        };
                        (left, rect.max.x - SPACE_MD)
                    };
                    let style = if is_selected {
                        egui::TextStyle::Name("body_strong".into())
                    } else {
                        egui::TextStyle::Body
                    };
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        category.label.to_owned(),
                        style.resolve(ui.style()),
                        ink,
                    );
                    job.wrap = egui::text::TextWrapping::truncate_at_width(
                        (text_right - text_left).max(10.0),
                    );
                    let galley = ui.painter().layout_job(job);
                    elided = galley.elided;
                    let tx = if rtl {
                        text_right - galley.size().x
                    } else {
                        text_left
                    };
                    ui.painter().galley(
                        pos2(tx, rect.center().y - galley.size().y * 0.5),
                        galley,
                        ink,
                    );
                }
                crate::widgets::paint_focus_ring(
                    ui,
                    rect.shrink(3.0),
                    CornerRadius::same(RADIUS_SM as u8),
                    &resp,
                );
                if let Some(reason) = category.disabled {
                    resp.on_hover_text(reason);
                } else if elided {
                    resp.on_hover_text(category.label);
                }
            }
        });
}

/// Which footer button was clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    /// The primary button.
    Primary,
    /// Cancel, or Close beside a primary button.
    Cancel,
    /// An [`Actions::other`] button, counted from 0.
    Other(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionKind {
    Primary,
    Danger,
    Plain,
}

struct ActionButton<'a> {
    label: &'a str,
    action: Action,
    kind: ActionKind,
    enabled: bool,
    disabled_reason: &'a str,
    /// Tooltip while the button can be used.
    hint: &'a str,
}

/// The buttons of a dialog footer, at its right edge in one order everywhere: other choices,
/// then Cancel, then the primary action last. Help and secondary commands go at the far left
/// ([`Actions::show_with`]).
///
/// The primary button says what it does with a verb ("Publish", "Delete scene"). A window that
/// applies each change at once has only [`Actions::close`].
#[derive(Default)]
pub struct Actions<'a> {
    primary: Option<ActionButton<'a>>,
    cancel: Option<ActionButton<'a>>,
    others: Vec<ActionButton<'a>>,
}

impl<'a> Actions<'a> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// One Close button, reported as [`Action::Primary`].
    #[must_use]
    pub fn close() -> Self {
        Self::new().primary(crate::tl!("Close"))
    }

    /// A Cancel button and a primary button called `label`.
    #[must_use]
    pub fn cancel_and(label: &'a str) -> Self {
        Self::new().cancel(crate::tl!("Cancel")).primary(label)
    }

    /// The primary button, at the far end (right in LTR, left in RTL).
    #[must_use]
    pub fn primary(self, label: &'a str) -> Self {
        self.primary_enabled(label, true, "")
    }

    /// The primary button; when not `enabled` its tooltip gives `disabled_reason`.
    #[must_use]
    pub fn primary_enabled(
        mut self,
        label: &'a str,
        enabled: bool,
        disabled_reason: &'a str,
    ) -> Self {
        self.primary = Some(ActionButton {
            label,
            action: Action::Primary,
            kind: ActionKind::Primary,
            enabled,
            disabled_reason,
            hint: "",
        });
        self
    }

    /// A primary button that destroys something: drawn in the danger colour.
    #[must_use]
    pub fn danger(mut self, label: &'a str) -> Self {
        self.primary = Some(ActionButton {
            label,
            action: Action::Primary,
            kind: ActionKind::Danger,
            enabled: true,
            disabled_reason: "",
            hint: "",
        });
        self
    }

    /// The way out, next to the primary button.
    #[must_use]
    pub fn cancel(self, label: &'a str) -> Self {
        self.cancel_enabled(label, "", true, "")
    }

    /// Like [`Actions::cancel`], with a tooltip; when not `enabled` the tooltip gives
    /// `disabled_reason`.
    #[must_use]
    pub fn cancel_enabled(
        mut self,
        label: &'a str,
        hint: &'a str,
        enabled: bool,
        disabled_reason: &'a str,
    ) -> Self {
        self.cancel = Some(ActionButton {
            label,
            action: Action::Cancel,
            kind: ActionKind::Plain,
            enabled,
            disabled_reason,
            hint,
        });
        self
    }

    /// Another choice, before Cancel. They keep the order they are added in.
    #[must_use]
    pub fn other(self, label: &'a str) -> Self {
        self.other_enabled(label, true, "")
    }

    /// Like [`Actions::other`]; when not `enabled` its tooltip gives `disabled_reason`.
    #[must_use]
    pub fn other_enabled(
        mut self,
        label: &'a str,
        enabled: bool,
        disabled_reason: &'a str,
    ) -> Self {
        self.others.push(ActionButton {
            label,
            action: Action::Other(self.others.len()),
            kind: ActionKind::Plain,
            enabled,
            disabled_reason,
            hint: "",
        });
        self
    }

    /// Draw the buttons at the end of the row (right in LTR, left in RTL). Returns the clicked one.
    pub fn show(self, ui: &mut Ui) -> Option<Action> {
        self.show_with(ui, |_| ()).1
    }

    /// Draw `start` at the start end of the row and the buttons at the end (left/right in LTR,
    /// right/left in RTL).
    pub fn show_with<R>(
        self,
        ui: &mut Ui,
        start: impl FnOnce(&mut Ui) -> R,
    ) -> (R, Option<Action>) {
        let buttons: Vec<ActionButton<'a>> = self
            .others
            .into_iter()
            .chain(self.cancel)
            .chain(self.primary)
            .collect();
        let sizes: Vec<Vec2> = buttons.iter().map(|b| b.size(ui)).collect();
        let gaps = SPACE_MD * buttons.len().saturating_sub(1) as f32;
        let total = sizes.iter().map(|s| s.x).sum::<f32>() + gaps;
        let avail = ui.available_width().max(0.0);
        // Reserve room for the action buttons so long leading content (e.g. attribution or
        // report actions at 640x360) never pushes buttons off the edge of the dialog.
        let stack = avail < total + 160.0;
        let draw_buttons = |ui: &mut Ui| {
            let room = ui.available_width() - total;
            if room > 0.0 {
                // `add_space` in a row does not add the item gap.
                ui.add_space(room);
            }
            let mut clicked = None;
            for (button, size) in buttons.iter().zip(sizes.iter().copied()) {
                if button.show(ui, size) {
                    clicked = Some(button.action);
                }
            }
            clicked
        };
        if stack {
            let result = ui
                .vertical(|ui| {
                    ui.set_max_width(avail);
                    let before = ui.cursor().min.y;
                    let result = ui
                        .scope(|ui| {
                            ui.set_max_width(avail);
                            start(ui)
                        })
                        .inner;
                    if ui.cursor().min.y > before + 1.0 {
                        ui.add_space(coursecraft_render::SPACE_XS);
                    }
                    let clicked = ui
                        .horizontal(|ui| {
                            ui.set_min_height(CONTROL_PRIMARY);
                            ui.spacing_mut().item_spacing.x = SPACE_MD;
                            draw_buttons(ui)
                        })
                        .inner;
                    (result, clicked)
                })
                .inner;
            return result;
        }
        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_PRIMARY);
            ui.spacing_mut().item_spacing.x = SPACE_MD;
            let start_w = (avail - total - SPACE_MD).max(80.0);
            let result = ui
                .allocate_ui_with_layout(
                    vec2(start_w, CONTROL_PRIMARY),
                    crate::i18n::row_layout(),
                    |ui| {
                        ui.set_max_width(start_w);
                        start(ui)
                    },
                )
                .inner;
            let clicked = draw_buttons(ui);
            (result, clicked)
        })
        .inner
    }
}

impl ActionButton<'_> {
    fn size(&self, ui: &Ui) -> Vec2 {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let text = ui
            .painter()
            .layout_no_wrap(self.label.to_owned(), font, egui::Color32::WHITE)
            .size();
        let width = (text.x + 2.0 * SPACE_XL).max(80.0).ceil();
        vec2(width, CONTROL_PRIMARY)
    }

    fn show(&self, ui: &mut Ui, size: Vec2) -> bool {
        let p = coursecraft_render::palette(ui.ctx());
        let resp = ui
            .add_enabled_ui(self.enabled, |ui| {
                let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, self.enabled, self.label)
                });
                if ui.is_rect_visible(rect) {
                    let radius = CornerRadius::same(coursecraft_render::RADIUS_MD as u8);
                    let down = self.enabled && resp.is_pointer_button_down_on();
                    let hover = self.enabled && resp.hovered();
                    let (fill, stroke, text) = match self.kind {
                        ActionKind::Primary => {
                            let fill = if down {
                                p.accent_pressed
                            } else if hover {
                                p.accent_hover
                            } else {
                                p.accent
                            };
                            (fill, Stroke::NONE, egui::Color32::WHITE)
                        }
                        ActionKind::Danger | ActionKind::Plain => {
                            let danger = self.kind == ActionKind::Danger;
                            let ink = if danger { p.danger } else { p.text };
                            let rest = ui.visuals().widgets.inactive.weak_bg_fill;
                            let fill = if down {
                                p.pressed
                            } else if hover {
                                p.hover_raised
                            } else {
                                rest
                            };
                            let edge = if danger { p.danger } else { p.border_strong };
                            (fill, Stroke::new(1.0, edge), ink)
                        }
                    };
                    ui.painter()
                        .rect(rect, radius, fill, stroke, egui::StrokeKind::Inside);
                    let font = egui::TextStyle::Button.resolve(ui.style());
                    let galley = ui
                        .painter()
                        .layout_no_wrap(self.label.to_owned(), font, text);
                    ui.painter()
                        .galley(rect.center() - galley.size() * 0.5, galley, text);
                    crate::widgets::paint_focus_ring(ui, rect, radius, &resp);
                }
                resp
            })
            .inner;
        ui.ctx()
            .data_mut(|d| d.insert_temp(action_rect_id(self.action), resp.rect));
        let resp = if self.hint.is_empty() {
            resp
        } else {
            resp.on_hover_text(self.hint)
        };
        let resp = if self.disabled_reason.is_empty() {
            resp
        } else {
            resp.on_disabled_hover_text(self.disabled_reason)
        };
        crate::widgets::with_pointer(resp, self.enabled).clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, Pos2, RawInput, vec2};

    fn run_dialog_frame(
        ctx: &Context,
        open: &mut bool,
        popup_id: Id,
        open_popup: bool,
        press_escape: bool,
    ) {
        let mut events = Vec::new();
        if press_escape {
            events.push(Event::Key {
                key: Key::Escape,
                physical_key: Some(Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024.0, 768.0))),
            events,
            ..Default::default()
        };
        let output = ctx.run_ui(raw, |ui| {
            if open_popup {
                egui::Popup::open_id(ui.ctx(), popup_id);
            }
            Dialog::new(
                "Test Esc Dialog",
                Id::unique(("coursecraft_dialog", "Test Esc Dialog")),
            )
            .open(open)
            .show_with_footer(ui.ctx(), |dialog| {
                dialog.body(|ui| {
                    let resp = ui.button("Trigger");
                    egui::Popup::from_toggle_button_response(&resp)
                        .id(popup_id)
                        .show(|ui| {
                            ui.label("Popup item");
                        });
                });
            });
        });
        output.drop_without_applying_deltas();
    }

    #[test]
    fn dialog_handles_escape_only_when_no_popup_is_open() {
        let ctx = Context::default();
        coursecraft_render::apply_style(&ctx, coursecraft_render::ThemeMode::Dark);
        let mut open = true;
        let popup_id = Id::unique("dialog_esc_test_popup");

        // Initial frame + open popup.
        run_dialog_frame(&ctx, &mut open, popup_id, false, false);
        run_dialog_frame(&ctx, &mut open, popup_id, true, false);
        assert!(open, "dialog should be open");
        assert!(
            egui::Popup::is_any_open(&ctx),
            "popup should be open before pressing Escape"
        );

        // Escape while popup is open: popup closes, dialog stays open.
        run_dialog_frame(&ctx, &mut open, popup_id, false, true);
        assert!(
            open,
            "dialog must stay open when Escape dismisses an open popup"
        );
        assert!(
            !egui::Popup::is_any_open(&ctx),
            "popup should have closed on Escape"
        );

        // Escape when no popup is open: dialog closes.
        run_dialog_frame(&ctx, &mut open, popup_id, false, true);
        assert!(!open, "dialog should close on Escape when no popup is open");
    }

    #[test]
    fn dialog_body_unscrolled_emits_zero_outer_scroll_area() {
        let ctx = Context::default();
        coursecraft_render::apply_style(&ctx, coursecraft_render::ThemeMode::Dark);
        let mut open = true;
        let mut recorded_count = 0;
        let mut nested_findings = Vec::new();
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024.0, 768.0))),
            ..Default::default()
        };
        let output = ctx.run_ui(raw, |ui| {
            Dialog::new(
                "Unscrolled Dialog",
                Id::unique(("coursecraft_dialog", "Unscrolled Dialog")),
            )
            .open(&mut open)
            .show_with_footer(ui.ctx(), |dialog| {
                dialog.body_unscrolled(|ui| {
                    ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                        crate::scroll_audit::record_scroll(
                            ui.ctx(),
                            ui.layer_id(),
                            ui.clip_rect(),
                            true,
                            false,
                        );
                        for i in 0..30 {
                            ui.label(format!("Row {i}"));
                        }
                    });
                });
            });
            let scrolls = crate::scroll_audit::recorded_scrolls(ui.ctx());
            recorded_count = scrolls.iter().filter(|s| s.from_dialog_body).count();
            let layers = crate::test_harness::capture_layers(ui.ctx());
            nested_findings = crate::test_harness::check_nested_scrolls(&layers, &scrolls);
        });
        output.drop_without_applying_deltas();
        assert_eq!(
            recorded_count, 0,
            "DialogUi::body_unscrolled must not emit an outer DialogUi::body ScrollArea"
        );
        assert!(
            nested_findings.is_empty(),
            "inner ScrollArea inside body_unscrolled must have zero nested-scroll findings: {nested_findings:?}"
        );
    }
}
