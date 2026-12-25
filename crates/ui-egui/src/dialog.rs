//! The one dialog frame every CourseCraft dialog goes through.
//!
//! A dialog built with [`Dialog`] always:
//! - opens centred in the area below the menu bar and toolbar, never over the menu bar and
//!   never past a window edge (it is constrained to [`dialog_area`] every frame);
//! - is no taller than that area: a tall body scrolls inside the dialog;
//! - can keep its action buttons (OK, Save, Publish, Cancel, Close) in a footer that does not
//!   scroll, so they are always visible;
//! - uses the same window style and inner margins as every other dialog.
//!
//! Most dialogs only call [`Dialog::show`]. A dialog with action buttons calls
//! [`Dialog::show_with_footer`] and fills [`DialogUi::body`] then [`DialogUi::footer`].

use egui::{
    Align2, Context, Id, InnerResponse, Rect, ScrollArea, Ui, Vec2, WidgetText, Window, pos2,
};

/// Gap between a dialog and the window edge or the toolbar above it.
pub const DIALOG_EDGE_GAP: f32 = 8.0;
/// Width the window frame takes besides the body: left and right window margins plus border.
const FRAME_CHROME_X: f32 = 2.0 * (coursecraft_render::PANEL_MARGIN + 2.0);
/// Height the window frame takes besides the body: the title bar, the frame margins and the
/// gap above the footer. A little generous, so a capped dialog never clips its footer.
const FRAME_CHROME: f32 = 84.0;

fn top_inset_id() -> Id {
    Id::unique("coursecraft_dialog_top_inset")
}

fn footer_id(window: Id) -> Id {
    window.with("dialog_footer_height")
}

fn body_size_id(window: Id) -> Id {
    window.with("dialog_body_natural_size")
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
    default_size: Option<Vec2>,
    resizable: bool,
    movable: bool,
    pinned_top: bool,
    close_on_escape: bool,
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
            default_size: None,
            resizable: false,
            movable: true,
            pinned_top: false,
            close_on_escape: true,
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

    /// The first size of a resizable dialog.
    #[must_use]
    pub fn default_size(mut self, size: impl Into<Vec2>) -> Self {
        self.default_size = Some(size.into());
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
    /// buttons, [`DialogUi::footer`] once after it.
    pub fn show_with_footer<R>(
        self,
        ctx: &Context,
        content: impl FnOnce(&mut DialogUi<'_>) -> R,
    ) -> Option<InnerResponse<Option<R>>> {
        let area = dialog_area(ctx);
        let font_h =
            coursecraft_render::ui_line_height(ctx, coursecraft_render::SIZE_BODY).unwrap_or(20.0);
        let margin_y = ctx.global_style().spacing.window_margin.sum().y;
        // Keep exact 84.0 chrome for standard line heights (English / Latin) so
        // normal-size dialogs keep their present look; grow only for taller scripts.
        let (title_bar_h, frame_chrome) = if font_h > 22.0 {
            let tbh = (font_h + 24.0).max(36.0);
            (tbh, (tbh + margin_y + 24.0).max(FRAME_CHROME))
        } else {
            (32.0, FRAME_CHROME)
        };
        let max_inner_w = (area.width() - FRAME_CHROME_X).max(120.0);
        let max_inner_h = if area.height() < 420.0 || font_h > 22.0 {
            (area.height() - title_bar_h - margin_y).max(60.0)
        } else {
            area.height()
        };
        let window_id = self.id;
        let mut window = Window::new(self.title)
            .id(window_id)
            .collapsible(false)
            .resizable(self.resizable)
            .movable(self.movable)
            .constrain_to(area)
            .max_size(egui::vec2(max_inner_w, max_inner_h));
        window = if self.pinned_top {
            window.pivot(Align2::CENTER_TOP).default_pos(pos2(
                area.center().x,
                area.min.y + (area.height() * 0.1).min(40.0),
            ))
        } else {
            window
                .pivot(Align2::CENTER_CENTER)
                .default_pos(area.center())
        };
        if let Some(size) = self.default_size {
            window =
                window.default_size(egui::vec2(size.x.min(max_inner_w), size.y.min(max_inner_h)));
        } else if let Some(width) = self.width {
            window = window.default_width(width.min(max_inner_w));
        }
        let fixed_width = !self.resizable;
        let auto_sized = self.width.is_none() && self.default_size.is_none();
        let popup_was_open = egui::Popup::is_any_open(ctx);
        let frame = ctx.cumulative_frame_nr();
        if popup_was_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.data_mut(|d| d.insert_temp(escape_claim_id(), frame));
        }
        let close_on_escape = self.close_on_escape;
        let show_window = |window: Window<'_>| {
            window.show(ctx, move |ui| {
                // Dialogs sit on `raised`: use the raised button rest and hover fills.
                coursecraft_render::raised_widget_visuals(ui.visuals_mut());
                if auto_sized {
                    ui.set_max_width(max_inner_w);
                }
                let raw_footer_h = ui
                    .ctx()
                    .data(|d| d.get_temp::<f32>(footer_id(window_id)))
                    .unwrap_or(0.0);
                let max_footer_h = (area.height() * 0.45).max(36.0);
                let footer_h = if raw_footer_h.is_finite() {
                    raw_footer_h.clamp(0.0, max_footer_h)
                } else {
                    0.0
                };
                let start_y = ui.cursor().min.y;
                let mut dialog = DialogUi {
                    ui,
                    window_id,
                    max_body_width: max_inner_w,
                    max_body_height: (area.height() - frame_chrome - footer_h).max(16.0),
                    start_y,
                    fixed_width,
                    force_wrap: auto_sized || max_inner_w < 720.0,
                };
                content(&mut dialog)
            })
        };

        let mark_shown = |shown: bool| {
            if shown {
                let frame = ctx.cumulative_frame_nr();
                ctx.data_mut(|d| d.insert_temp(shown_id(), frame));
            }
        };
        if let Some(open) = self.open {
            let mut still_open = *open;
            let response = show_window(window.open(&mut still_open));
            mark_shown(response.is_some());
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
            mark_shown(response.is_some());
            response
        }
    }
}

/// The inside of a [`Dialog`]: a scrolling body and an optional fixed footer.
pub struct DialogUi<'u> {
    ui: &'u mut Ui,
    window_id: Id,
    max_body_width: f32,
    max_body_height: f32,
    start_y: f32,
    fixed_width: bool,
    force_wrap: bool,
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
    /// height, then scrolls.
    pub fn body<R>(&mut self, add_body: impl FnOnce(&mut Ui) -> R) -> R {
        let fixed_width = self.fixed_width;
        let force_wrap = self.force_wrap;
        let max_w = self.max_body_width;
        // Whatever the dialog drew above the body (a tab row, say) is not available to it.
        let above = (self.ui.cursor().min.y - self.start_y).max(0.0);
        apply_thin_scrollbar(&mut self.ui.spacing_mut().scroll);
        // egui sizes a scroll area from the room it has, and a window's room is only what it
        // already is, so give the area its full height up front; it shrinks to its content.
        let height = (self.max_body_height - above).max(16.0);
        let prev_size = self
            .ui
            .ctx()
            .data(|d| d.get_temp::<Vec2>(body_size_id(self.window_id)))
            .unwrap_or(Vec2::ZERO);
        let needs_h_scroll = prev_size.x > max_w + 1.0;
        let mut scroll = ScrollArea::new([needs_h_scroll, true])
            .id_salt(self.window_id.with("dialog_body"))
            .auto_shrink([true, true])
            .max_height(height)
            .min_scrolled_height(height);
        if needs_h_scroll || self.ui.available_width() > max_w {
            scroll = scroll.max_width(max_w);
        }
        let out = scroll.show(self.ui, |ui| {
            #[cfg(test)]
            crate::scroll_audit::record_scroll(ui.ctx(), ui.layer_id(), ui.clip_rect(), true, true);
            if ui.available_width() > max_w {
                ui.set_max_width(max_w);
            }
            if force_wrap {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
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
        if (content_size.x > max_w + 1.0) != needs_h_scroll {
            self.ui.ctx().request_repaint();
        }
        out.inner
    }

    /// The dialog's body without an outer [`ScrollArea`], for dialogs that manage their own
    /// internal scrolling (such as a table or virtualised list) so they never nest vertical
    /// scroll areas. When the window is too small to hold the body alongside the footer and
    /// close button, it falls back to scrolling so every control stays reachable on screen.
    pub fn body_unscrolled<R>(&mut self, add_body: impl FnOnce(&mut Ui) -> R) -> R {
        let fixed_width = self.fixed_width;
        let force_wrap = self.force_wrap;
        let max_w = self.max_body_width;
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
            apply_thin_scrollbar(&mut self.ui.spacing_mut().scroll);
            let mut scroll = ScrollArea::new([needs_h_scroll, needs_v_scroll])
                .id_salt(self.window_id.with("dialog_body_overflow"))
                .auto_shrink([true, true])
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
                if ui.available_height() > height {
                    ui.set_max_height(height);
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

    /// The footer for the action buttons: below the body, separated by a hairline, never
    /// scrolled away.
    pub fn footer<R>(&mut self, add_footer: impl FnOnce(&mut Ui) -> R) -> R {
        let top = self.ui.cursor().min.y;
        self.ui.add_space(coursecraft_render::SPACE_SM);
        self.ui.separator();
        let result = if crate::i18n::is_rtl() {
            crate::i18n::column(self.ui, add_footer).inner
        } else {
            add_footer(self.ui)
        };
        let extra = if self.max_body_height < 360.0 {
            self.ui.spacing().item_spacing.y
        } else {
            0.0
        };
        let height = (self.ui.min_rect().max.y - top + extra).max(0.0);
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

    /// The underlying ui, for content that sits outside the body and footer (rare).
    pub fn ui(&mut self) -> &mut Ui {
        self.ui
    }
}

/// A label-plus-field form inside a dialog.
///
/// The label column is as wide as the widest label of this form, measured with the real font,
/// so every field starts at the same x. [`Form::row`] hands the field the width left to the
/// dialog's right edge; a field that fills it ends at the same right edge as the rest. A field
/// meant to be short (a number, a pick list) takes less, and still starts at the same x.
#[derive(Debug, Clone, Copy)]
pub struct Form {
    label_width: f32,
}

impl Form {
    /// Gap between the label column and the fields.
    pub const LABEL_GAP: f32 = 12.0;

    /// A form whose label column fits every one of `labels`.
    #[must_use]
    pub fn new(ui: &Ui, labels: &[&str]) -> Self {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let widest = labels
            .iter()
            .map(|label| {
                ui.painter()
                    .layout_no_wrap((*label).to_owned(), font.clone(), egui::Color32::WHITE)
                    .size()
                    .x
            })
            .fold(0.0_f32, f32::max);
        Self {
            label_width: widest.ceil(),
        }
    }

    /// The width of the label column (without the gap).
    #[must_use]
    pub fn label_width(&self) -> f32 {
        self.label_width
    }

    /// One row: `label` in the label column (left in LTR, right in RTL), then `field`,
    /// which is given the remaining width.
    pub fn row<R>(&self, ui: &mut Ui, label: &str, field: impl FnOnce(&mut Ui, f32) -> R) -> R {
        let label_width = self.label_width;
        let row_height = coursecraft_render::CONTROL_COMPACT;
        let rtl = crate::i18n::is_rtl();
        let avail = ui.available_width();
        let row_w = if avail.is_finite() {
            avail.max(label_width + 60.0)
        } else {
            label_width + 160.0
        };
        let row_size = egui::vec2(row_w, row_height);
        ui.allocate_ui_with_layout(row_size, crate::i18n::row_layout(), |ui| {
            ui.spacing_mut().item_spacing.x = Self::LABEL_GAP;
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(label_width, row_height), egui::Sense::hover());
            if ui.is_rect_visible(rect) {
                let color = coursecraft_render::palette(ui.ctx()).text_secondary;
                let font = egui::TextStyle::Body.resolve(ui.style());
                let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
                let x = if rtl {
                    rect.max.x - galley.size().x
                } else {
                    rect.min.x
                };
                ui.painter().galley(
                    pos2(x, rect.center().y - galley.size().y * 0.5),
                    galley,
                    color,
                );
            }
            let width = ui.available_width().max(60.0);
            field(ui, width)
        })
        .inner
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
