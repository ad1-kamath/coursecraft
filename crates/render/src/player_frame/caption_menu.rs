//! The learner's caption menu (size and background) and the frame-drawn
//! caption box.
//!
//! The menu hangs above the "Aa" strip button. It is mouse and keyboard
//! operable: Up and Down move the highlight, Enter or Space picks, Escape
//! closes. Both choices are the learner's own ([`CaptionPrefs`]); they never
//! enter the course.

use coursecraft_course::{
    CaptionBackground, CaptionPrefs, CaptionSize, ResolvedCaption, resolve_caption_style,
};
use coursecraft_logic::Player;
use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Id, Pos2, Rect, Sense, Ui, vec2};

use super::{
    CAPTION_MENU_HEADER, CAPTION_MENU_ROW, CAPTION_MENU_WIDTH, SIZE_BODY, SIZE_SMALL,
    contrasting_fg, valid_rect,
};

/// Read-only view of the open caption (`Aa`) menu so a web host can mirror it
/// as a DOM overlay above `<video>` elements at the exact same rect and styling.
#[derive(Debug, Clone, PartialEq)]
pub struct CaptionMenuView {
    /// Popup bounds in logical UI points.
    pub rect: Rect,
    /// Current learner caption preferences.
    pub prefs: CaptionPrefs,
    /// Currently highlighted row index (`0..7`).
    pub cursor: usize,
    /// Whether keyboard focus ring should be drawn on `cursor`.
    pub keyboard: bool,
    /// Popup background colour `[r, g, b, a]`.
    pub bar: [u8; 4],
    /// Popup text colour `[r, g, b]`.
    pub text: [u8; 3],
    /// Selected row accent colour `[r, g, b]`.
    pub accent: [u8; 3],
    /// Contrasting text colour on `accent` `[r, g, b]`.
    pub accent_fg: [u8; 3],
}

/// Chrome-string keys for the seven pickable caption menu rows (four sizes,
/// then three backgrounds), in top-to-bottom order.
#[must_use]
pub fn caption_menu_choice_keys() -> [&'static str; 7] {
    [
        CaptionSize::Small.label_key(),
        CaptionSize::Medium.label_key(),
        CaptionSize::Large.label_key(),
        CaptionSize::ExtraLarge.label_key(),
        CaptionBackground::Author.label_key(),
        CaptionBackground::Solid.label_key(),
        CaptionBackground::None.label_key(),
    ]
}

/// Chrome-string keys for the two section headers of the caption menu.
#[must_use]
pub const fn caption_menu_header_keys() -> [&'static str; 2] {
    ["captionSize", "captionBackground"]
}

/// Whether row `index` (`0..7`) is currently selected in `prefs`.
#[must_use]
pub fn is_choice_index_selected(prefs: CaptionPrefs, index: usize) -> bool {
    caption_choices()
        .get(index)
        .is_some_and(|choice| is_selected(prefs, *choice))
}

/// One pickable row of the caption menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CaptionChoice {
    /// A size row.
    Size(CaptionSize),
    /// A background row.
    Background(CaptionBackground),
}

/// Every pickable row, top to bottom: the four sizes, then the three backgrounds.
pub(super) fn caption_choices() -> Vec<CaptionChoice> {
    CaptionSize::ALL
        .into_iter()
        .map(CaptionChoice::Size)
        .chain(
            CaptionBackground::ALL
                .into_iter()
                .map(CaptionChoice::Background),
        )
        .collect()
}

/// The chrome-string key naming one row.
pub(super) fn choice_label_key(choice: CaptionChoice) -> &'static str {
    match choice {
        CaptionChoice::Size(size) => size.label_key(),
        CaptionChoice::Background(background) => background.label_key(),
    }
}

/// Whether `choice` is the one in force.
pub(super) fn is_selected(prefs: CaptionPrefs, choice: CaptionChoice) -> bool {
    match choice {
        CaptionChoice::Size(size) => prefs.size == size,
        CaptionChoice::Background(background) => prefs.background == background,
    }
}

/// Apply one pick; true when it changed the preferences.
pub(super) fn apply_choice(prefs: &mut CaptionPrefs, choice: CaptionChoice) -> bool {
    let before = *prefs;
    match choice {
        CaptionChoice::Size(size) => prefs.size = size,
        CaptionChoice::Background(background) => prefs.background = background,
    }
    *prefs != before
}

/// Apply row `index` (`0..7`); `None` if `index` is out of range.
pub(super) fn apply_choice_index(prefs: &mut CaptionPrefs, index: usize) -> Option<bool> {
    let choice = *caption_choices().get(index)?;
    Some(apply_choice(prefs, choice))
}

/// A key the open menu understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MenuKey {
    Up,
    Down,
    Pick,
    Close,
    /// A key that is held back from the slide while the menu is open, and does nothing.
    Swallow,
}

/// What a key did to the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct MenuStep {
    /// The preferences changed.
    pub changed: bool,
}

/// Move the highlight or pick the highlighted row. Picking a row applies it and
/// closes the menu, so a keyboard learner gets one change per opening.
pub(super) fn menu_key(
    key: MenuKey,
    open: &mut bool,
    cursor: &mut usize,
    prefs: &mut CaptionPrefs,
) -> MenuStep {
    let choices = caption_choices();
    let last = choices.len().saturating_sub(1);
    match key {
        MenuKey::Up => *cursor = cursor.saturating_sub(1),
        MenuKey::Down => *cursor = (*cursor + 1).min(last),
        MenuKey::Close => *open = false,
        MenuKey::Swallow => {}
        MenuKey::Pick => {
            let changed = choices
                .get(*cursor)
                .is_some_and(|choice| apply_choice(prefs, *choice));
            *open = false;
            return MenuStep { changed };
        }
    }
    MenuStep::default()
}

/// The row the highlight starts on when the menu opens: the selected size.
pub(super) fn initial_cursor(prefs: CaptionPrefs) -> usize {
    caption_choices()
        .iter()
        .position(|choice| is_selected(prefs, *choice))
        .unwrap_or(0)
}

/// Total popup height: two headers, seven rows and padding.
fn menu_height() -> f32 {
    CAPTION_MENU_HEADER * 2.0 + CAPTION_MENU_ROW * caption_choices().len() as f32 + 8.0
}

/// Where the popup sits above its button, kept inside the frame.
pub(super) fn menu_rect(full: Rect, anchor: Rect) -> Rect {
    let height = menu_height();
    let width = CAPTION_MENU_WIDTH;
    let pad = 4.0_f32.min(((full.width() - width) * 0.5).max(0.0));
    let min_x = full.left() + pad;
    let max_x = (full.right() - width - pad).max(min_x);
    let x = coursecraft_course::safe_clamp(anchor.center().x - width * 0.5, min_x, max_x);
    let y = coursecraft_course::safe_clamp(
        anchor.top() - 6.0 - height,
        full.top(),
        (full.bottom() - height).max(full.top()),
    );
    Rect::from_min_size(Pos2::new(x, y), vec2(width, height))
}

/// The rectangle of choice `index` (the second header sits after the sizes).
fn row_rect(popup: Rect, index: usize) -> Rect {
    let headers = if index < CaptionSize::ALL.len() {
        1.0
    } else {
        2.0
    };
    let top = popup.top() + 4.0 + CAPTION_MENU_HEADER * headers + CAPTION_MENU_ROW * index as f32;
    Rect::from_min_size(
        Pos2::new(popup.left() + 4.0, top),
        vec2(popup.width() - 8.0, CAPTION_MENU_ROW),
    )
}

fn header_rect(popup: Rect, second: bool) -> Rect {
    let top = if second {
        popup.top() + 4.0 + CAPTION_MENU_HEADER + CAPTION_MENU_ROW * CaptionSize::ALL.len() as f32
    } else {
        popup.top() + 4.0
    };
    Rect::from_min_size(
        Pos2::new(popup.left() + 8.0, top),
        vec2(popup.width() - 16.0, CAPTION_MENU_HEADER),
    )
}

/// Draw the menu and take mouse picks. Returns true when a pick changed the
/// preferences. Closing on an outside press is handled here; Escape and the
/// arrow keys are taken earlier by the frame (see `handle_menu_keys`).
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_caption_menu(
    ui: &Ui,
    player: &Player<'_>,
    full: Rect,
    anchor: Rect,
    prefs: &mut CaptionPrefs,
    open: &mut bool,
    cursor: &mut usize,
    keyboard: bool,
    text: Color32,
    accent: Color32,
    bar: Color32,
) -> bool {
    let popup = menu_rect(full, anchor);
    let course = player.course();
    let painter = ui.ctx().layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        Id::unique("coursecraft-caption-menu"),
    ));
    painter.rect_filled(popup, CornerRadius::same(10), bar);
    let rtl = crate::chrome::player_is_rtl(player);
    for (second, key) in [(false, "captionSize"), (true, "captionBackground")] {
        let header = header_rect(popup, second);
        let (pos, align) = if rtl {
            (header.right_center(), Align2::RIGHT_CENTER)
        } else {
            (header.left_center(), Align2::LEFT_CENTER)
        };
        super::paint_truncated_text(
            &painter,
            pos,
            align,
            rtl,
            course.chrome_string(key),
            FontId::new(SIZE_SMALL, FontFamily::Name("inter-bold".into())),
            text.gamma_multiply(0.75),
            header.width(),
            None,
        );
    }
    let mut chosen = None;
    for (index, choice) in caption_choices().into_iter().enumerate() {
        let row = row_rect(popup, index);
        let resp = ui
            .interact(
                row,
                Id::unique(("coursecraft-caption-row", index)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let selected = is_selected(*prefs, choice);
        if selected {
            painter.rect_filled(row, CornerRadius::same(6), accent);
        } else if resp.hovered() || (keyboard && index == *cursor) {
            painter.rect_filled(row, CornerRadius::same(6), Color32::from_white_alpha(0x1A));
        }
        // The focus ring belongs to the keyboard; a mouse learner sees only hover and pick.
        if keyboard && index == *cursor {
            painter.rect_stroke(
                row.shrink(1.0),
                CornerRadius::same(6),
                egui::Stroke::new(2.0, Color32::from_rgb(0x4D, 0x9D, 0xFF)),
                egui::StrokeKind::Inside,
            );
        }
        let key = choice_label_key(choice);
        super::paint_truncated_text(
            &painter,
            row.center(),
            Align2::CENTER_CENTER,
            rtl,
            course.chrome_string(key),
            FontId::new(SIZE_BODY, FontFamily::Name("inter".into())),
            if selected {
                contrasting_fg(accent)
            } else {
                text
            },
            row.width(),
            Some(&resp),
        );
        if resp.clicked() {
            chosen = Some(choice);
            *cursor = index;
        }
    }
    let mut changed = false;
    if let Some(choice) = chosen {
        // A pick leaves the menu open so size and background can both be set; an
        // outside press or Escape closes it.
        changed = apply_choice(prefs, choice);
    } else if ui.input(|i| i.pointer.any_pressed())
        && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
        && !popup.contains(pos)
        && !anchor.contains(pos)
    {
        *open = false;
    }
    changed
}

/// Draw one caption over the slide: the resolved look, wrapped to 80 % of the
/// slide width, bottom (above the strip) or top.
pub(super) fn draw_caption(
    ui: &Ui,
    text: &str,
    slide_rect: Rect,
    strip_top: Option<f32>,
    look: &ResolvedCaption,
) -> Option<Rect> {
    if !valid_rect(slide_rect) || text.is_empty() {
        return None;
    }
    let font =
        crate::font::slide_font_weighted(ui.ctx(), look.font.as_deref(), 400, false, look.font_px);
    let color = Color32::from_rgb(look.text[0], look.text[1], look.text[2]);
    let max_width = (slide_rect.width() * 0.8).max(1.0);
    let painter = ui.painter().with_clip_rect(slide_rect);
    let galley = crate::text_layout::layout_with_text_language(
        &painter,
        text.to_owned(),
        font,
        color,
        max_width,
    );
    let padding = look.padding_px;
    let size = galley.size();
    let box_size = vec2(size.x + padding * 2.0, size.y + padding * 2.0);
    let x = slide_rect.center().x - box_size.x * 0.5;
    let y = if look.top {
        slide_rect.top() + look.margin_px
    } else {
        let mut bottom = slide_rect.bottom() - look.margin_px;
        if let Some(top) = strip_top
            && top.is_finite()
        {
            bottom = bottom.min(top - 12.0);
        }
        bottom - box_size.y
    };
    let rect = Rect::from_min_size(Pos2::new(x, y), box_size);
    if !valid_rect(rect) {
        return None;
    }
    if look.background_alpha > 0.0 {
        let alpha = (look.background_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        let background = Color32::from_rgba_unmultiplied(
            look.background[0],
            look.background[1],
            look.background[2],
            alpha,
        );
        let radius = CornerRadius::same(look.radius_px.clamp(0.0, 255.0) as u8);
        painter.rect_filled(rect, radius, background);
    }
    painter.galley(
        Pos2::new(rect.center().x - size.x * 0.5, rect.top() + padding),
        galley,
        color,
    );
    Some(rect)
}

/// The look the frame draws with: the author's style, the learner's choice and
/// the displayed slide height.
pub(super) fn frame_look(
    player: &Player<'_>,
    prefs: CaptionPrefs,
    slide_rect: Rect,
) -> ResolvedCaption {
    resolve_caption_style(
        &player.course().player.caption_style,
        prefs,
        slide_rect.height(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_are_four_sizes_then_three_backgrounds() {
        let choices = caption_choices();
        assert_eq!(choices.len(), 7);
        assert_eq!(choices[0], CaptionChoice::Size(CaptionSize::Small));
        assert_eq!(
            choices[4],
            CaptionChoice::Background(CaptionBackground::Author)
        );
    }

    #[test]
    fn picking_applies_and_closes_and_reports_a_change() {
        let mut prefs = CaptionPrefs::default();
        let (mut open, mut cursor) = (true, 0usize);
        menu_key(MenuKey::Down, &mut open, &mut cursor, &mut prefs);
        menu_key(MenuKey::Down, &mut open, &mut cursor, &mut prefs);
        assert_eq!(cursor, 2);
        let step = menu_key(MenuKey::Pick, &mut open, &mut cursor, &mut prefs);
        assert!(step.changed && !open);
        assert_eq!(prefs.size, CaptionSize::Large);
        // Picking what is already chosen changes nothing.
        open = true;
        let again = menu_key(MenuKey::Pick, &mut open, &mut cursor, &mut prefs);
        assert!(!again.changed);
    }

    #[test]
    fn the_highlight_stays_inside_the_list_and_escape_closes() {
        let mut prefs = CaptionPrefs::default();
        let (mut open, mut cursor) = (true, 0usize);
        menu_key(MenuKey::Up, &mut open, &mut cursor, &mut prefs);
        assert_eq!(cursor, 0);
        for _ in 0..20 {
            menu_key(MenuKey::Down, &mut open, &mut cursor, &mut prefs);
        }
        assert_eq!(cursor, 6);
        menu_key(MenuKey::Pick, &mut open, &mut cursor, &mut prefs);
        assert_eq!(prefs.background, CaptionBackground::None);
        open = true;
        menu_key(MenuKey::Close, &mut open, &mut cursor, &mut prefs);
        assert!(!open);
    }

    #[test]
    fn the_highlight_starts_on_the_chosen_size() {
        let prefs = CaptionPrefs {
            size: CaptionSize::ExtraLarge,
            ..CaptionPrefs::default()
        };
        assert_eq!(initial_cursor(prefs), 3);
        assert_eq!(initial_cursor(CaptionPrefs::default()), 1);
    }

    #[test]
    fn the_popup_stays_inside_the_frame() {
        let full = Rect::from_min_size(Pos2::ZERO, vec2(320.0, 200.0));
        let anchor = Rect::from_min_size(Pos2::new(300.0, 150.0), vec2(36.0, 36.0));
        let popup = menu_rect(full, anchor);
        assert!(popup.left() >= full.left() && popup.right() <= full.right());
        assert!(popup.top() >= full.top());
    }

    #[test]
    fn rows_do_not_overlap_the_headers() {
        let popup = Rect::from_min_size(Pos2::ZERO, vec2(CAPTION_MENU_WIDTH, menu_height()));
        let first_size = row_rect(popup, 0);
        let last_size = row_rect(popup, 3);
        let second_header = header_rect(popup, true);
        let first_bg = row_rect(popup, 4);
        assert!(first_size.top() >= header_rect(popup, false).bottom() - 0.01);
        assert!((last_size.bottom() - second_header.top()).abs() < 0.01);
        assert!((second_header.bottom() - first_bg.top()).abs() < 0.01);
        assert!(row_rect(popup, 6).bottom() <= popup.bottom());
    }
}
