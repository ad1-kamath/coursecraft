//! Media Library window: every file in the project's media store in one place.
//!
//! The list lives outside `course.json`, so Import, Replace and Delete change
//! only the editor's media store. They are not undoable; the window says so.
//!
//! Only the tiles or rows on screen are drawn, their pictures are decoded elsewhere
//! ([`crate::media_thumbs`]), and what the list says of each file is worked out once per
//! course revision, so the window opens at once whatever the size of the course.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::dialog::{Actions, Dialog};
use crate::media_thumbs::{MediaThumbs, PREVIEW_PX, THUMB_PX, Thumb, is_svg};
use crate::timeline_playback::{TimelinePlayback, TrackSpec};
use coursecraft_course::{MediaReference, media_references};
use coursecraft_playback::MediaKind;
use coursecraft_render::{
    CONTROL_COMPACT, Icon, MediaView, RADIUS_MD, RADIUS_SM, SIZE_BODY, SIZE_SMALL, SPACE_MD,
    SPACE_SM, SPACE_XL, icon, palette,
};
use egui::{
    Align2, Button, Color32, Context, CornerRadius, FontFamily, FontId, Id, Key, Label, Modifiers,
    Rect, Response, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, pos2,
    vec2,
};

use crate::{Editor, EditorRequest};

/// Width a tile asks for; tiles grow to fill the row.
const TILE_MIN_WIDTH: f32 = 140.0;
const TILE_PICTURE: f32 = 96.0;
const TILE_HEIGHT: f32 = 148.0;
const TILE_GAP: f32 = 8.0;
const ROW_HEIGHT: f32 = 44.0;
const DETAILS_WIDTH: f32 = 280.0;
/// Narrower than this, the details go under the list.
const BESIDE_MIN_WIDTH: f32 = 620.0;
/// The name the library's own player gives the file it plays.
const PLAY_ID: &str = "media-library-clip";

/// The kind filter in the Media Library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaKindFilter {
    #[default]
    All,
    Images,
    Audio,
    Video,
    Lottie,
    Fonts,
    Captions,
    Web,
    Documents,
    Other,
}

impl MediaKindFilter {
    /// The filters offered above the list. Other stands for every kind without a filter of
    /// its own.
    pub const OFFERED: [Self; 5] = [
        Self::All,
        Self::Images,
        Self::Audio,
        Self::Video,
        Self::Other,
    ];

    /// The kind's name.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Images => "Pictures",
            Self::Audio => "Audio",
            Self::Video => "Video",
            Self::Lottie => "Lottie",
            Self::Fonts => "Fonts",
            Self::Captions => "Captions",
            Self::Web => "Web",
            Self::Documents => "Documents",
            Self::Other => "Other",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::All | Self::Other | Self::Documents => Icon::Article,
            Self::Images => Icon::Image,
            Self::Audio => Icon::Headphones,
            Self::Video => Icon::VideoCamera,
            Self::Lottie => Icon::Sparkle,
            Self::Fonts => Icon::TextAa,
            Self::Captions => Icon::Subtitles,
            Self::Web => Icon::Link,
        }
    }

    /// Whether this filter shows files of `kind`.
    fn shows(self, kind: Self) -> bool {
        match self {
            Self::All => true,
            Self::Other => !matches!(kind, Self::Images | Self::Audio | Self::Video),
            own => own == kind,
        }
    }
}

/// The order of the files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaSort {
    #[default]
    Name,
    Newest,
    Largest,
    MostUsed,
    Kind,
}

impl MediaSort {
    const ALL: [Self; 5] = [
        Self::Name,
        Self::Newest,
        Self::Largest,
        Self::MostUsed,
        Self::Kind,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Newest => "Last added",
            Self::Largest => "Largest first",
            Self::MostUsed => "Most used",
            Self::Kind => "Kind",
        }
    }
}

/// A pending Delete command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DeleteTarget {
    Selected(String),
    Unused,
}

/// Media Library filter and selection state, held in `UiState`.
#[derive(Debug, Clone, Default)]
pub struct MediaLibraryState {
    pub filter: String,
    pub kind: MediaKindFilter,
    pub sort: MediaSort,
    /// Rows with columns instead of the grid of pictures.
    pub list: bool,
    pub selected: Option<String>,
    pub scroll_to_selected: bool,
    pub(crate) confirm: Option<DeleteTarget>,
    index: LibraryIndex,
    view: LibraryView,
}

/// One file, as the list shows it.
#[derive(Debug, Clone)]
struct Item {
    src: String,
    lower: String,
    size: usize,
    kind: MediaKindFilter,
    used: usize,
}

/// What the list says of every file, worked out once for each course revision and media
/// change.
#[derive(Debug, Clone, Default)]
struct LibraryIndex {
    key: Option<(u64, u64)>,
    /// Goes up at every rebuild.
    stamp: u64,
    items: Arc<[Item]>,
    sidecars: Arc<BTreeSet<String>>,
    /// Files under each filter of [`MediaKindFilter::OFFERED`].
    counts: [usize; 5],
    any_unused: bool,
}

/// The files that pass the filter, in order.
#[derive(Debug, Clone, Default)]
struct LibraryView {
    key: Option<(u64, String, MediaKindFilter, MediaSort)>,
    order: Arc<[usize]>,
}

/// What the window holds outside the course's state: pictures and the player.
#[derive(Default)]
pub struct MediaLibraryRuntime {
    pub(crate) thumbs: MediaThumbs,
    /// Files the author brought into the library: saved with the course, used or not.
    pub(crate) kept: BTreeSet<String>,
    /// Created on the first Play, so no audio device is opened before one.
    player: Option<TimelinePlayback>,
    now: Option<Playing>,
    /// The video whose length is being read.
    probing: Option<String>,
    open: bool,
}

struct Playing {
    src: String,
    /// The media store at Play: a changed file stops it.
    generation: u64,
    playhead_ms: u32,
    started_mono: u64,
    has_position: bool,
}

impl MediaLibraryRuntime {
    fn stop_playing(&mut self) {
        if self.now.take().is_some()
            && let Some(player) = self.player.as_mut()
        {
            player.reset();
        }
    }

    fn close(&mut self) {
        if std::mem::take(&mut self.open) {
            self.stop_playing();
            self.thumbs.stop();
        }
    }
}

/// Open the Media Library window, clear active filters, and reveal `src`.
pub fn reveal(editor: &mut Editor, src: &str) {
    editor.ui.show_media_library = true;
    editor.ui.media_library.filter.clear();
    editor.ui.media_library.kind = MediaKindFilter::All;
    editor.ui.media_library.selected = Some(src.to_owned());
    editor.ui.media_library.scroll_to_selected = true;
    editor.ui.media_library.confirm = None;
}

enum Action {
    Import,
    Insert(String),
    Replace(String),
    Export(String),
    DeleteSelected(String),
    DeleteUnused,
    GoTo(MediaReference),
    TogglePlay(String),
}

/// Draw the Media Library window when it is open.
pub fn show_media_library(editor: &mut Editor, ctx: &Context) {
    if !editor.ui.show_media_library {
        editor.media_library.close();
        return;
    }
    editor.media_library.open = true;
    let mut open = true;
    let mut close = false;
    let mut action = None;
    let has_confirm = editor.ui.media_library.confirm.is_some();
    ensure_index(editor);
    tick_player(editor, ctx);
    editor.media_library.thumbs.begin(ctx);
    Dialog::new(tl!("Media library"), Id::unique("media_library_window"))
        .open(&mut open)
        .close_on_escape(!has_confirm)
        .default_size(vec2(crate::dialog::DIALOG_WIDE, 680.0))
        .fills()
        .resizable(true)
        .show_with_footer(ctx, |dialog| {
            dialog.body_unscrolled(|ui| {
                action = window_body(editor, ui);
            });
            let insert = insert_reason(editor);
            let actions = Actions::new().cancel(tl!("Close")).primary_enabled(
                tl!("Insert on slide"),
                insert.is_none(),
                insert.unwrap_or_default(),
            );
            let (from_footer, clicked) = dialog.actions_with(actions, |ui| footer(editor, ui));
            action = from_footer.or(action.take());
            match clicked {
                Some(crate::dialog::Action::Primary) => {
                    action = editor.ui.media_library.selected.clone().map(Action::Insert);
                }
                Some(_) => close = true,
                None => {}
            }
        });
    editor.media_library.thumbs.finish(ctx);
    editor.ui.show_media_library = open && !close;
    if !open || close {
        editor.ui.media_library.confirm = None;
        editor.media_library.close();
        return;
    }
    apply(editor, action);
    show_confirm(editor, ctx);
}

/// Files can be picked and saved: the desktop app.
fn file_ops(editor: &Editor) -> bool {
    editor.file_ops_available && !cfg!(target_arch = "wasm32")
}

fn has_slide(editor: &Editor) -> bool {
    !editor.ui.master_view
        && editor
            .session
            .course
            .slide(&editor.selection.slide)
            .is_some()
}

/// Why the chosen file cannot be put on the slide.
fn insert_reason(editor: &Editor) -> Option<&'static str> {
    let insertable = editor
        .ui
        .media_library
        .selected
        .as_deref()
        .is_some_and(|src| insert_kind(kind_for(src)));
    if editor.ui.master_view {
        Some(tl!("Not available in slide masters"))
    } else if !has_slide(editor) {
        Some(tl!("Select a slide first"))
    } else if !insertable {
        Some(tl!("Select an image, audio, video or Lottie file"))
    } else {
        None
    }
}

/// Import and Delete unused, at the start of the footer.
fn footer(editor: &Editor, ui: &mut Ui) -> Option<Action> {
    let mut action = None;
    ui.horizontal(|ui| {
        let ops = file_ops(editor);
        let import = ui
            .add_enabled(
                ops,
                Button::new(tl!("Import…")).min_size(vec2(0.0, CONTROL_COMPACT)),
            )
            .on_disabled_hover_text(tl!("Available in the desktop app"));
        if import.clicked() {
            action = Some(Action::Import);
        }
        if crate::quiet_button_enabled(
            ui,
            tl!("Delete unused"),
            crate::QuietTone::Danger,
            editor.ui.media_library.index.any_unused,
            tl!("Every file is used"),
        )
        .clicked()
        {
            action = Some(Action::DeleteUnused);
        }
    });
    action
}

/// Bring what the list says of each file up to date with the course and the media.
fn ensure_index(editor: &mut Editor) {
    let key = (editor.session.revision, editor.media.generation());
    if editor.ui.media_library.index.key == Some(key) {
        return;
    }
    editor
        .ui
        .media_refs_cache
        .ensure(editor.session.revision, &editor.session.course);
    let references = Arc::clone(&editor.ui.media_refs_cache.references);
    let sidecars = protected_sidecars(editor);
    let uses = Uses::new(&references, &sidecars);
    let mut counts = [0; 5];
    let items: Vec<Item> = editor
        .media
        .iter()
        .map(|(src, bytes)| {
            let kind = kind_for(src);
            for (count, filter) in counts.iter_mut().zip(MediaKindFilter::OFFERED) {
                *count += usize::from(filter.shows(kind));
            }
            Item {
                src: src.clone(),
                lower: src.to_lowercase(),
                size: bytes.len(),
                kind,
                used: uses.count(src),
            }
        })
        .collect();
    let old = &editor.ui.media_library.index;
    editor.ui.media_library.index = LibraryIndex {
        key: Some(key),
        stamp: old.stamp.wrapping_add(1),
        any_unused: items.iter().any(|item| item.used == 0),
        items: items.into(),
        sidecars: Arc::new(sidecars),
        counts,
    };
}

/// The files that pass the filter, in the chosen order.
fn ensure_view(state: &mut MediaLibraryState) -> Arc<[usize]> {
    let filter = state.filter.trim().to_lowercase();
    let key = (state.index.stamp, filter, state.kind, state.sort);
    if state.view.key.as_ref() != Some(&key) {
        let items = &state.index.items;
        let mut order: Vec<(usize, &Item)> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| state.kind.shows(item.kind) && item.lower.contains(&key.1))
            .collect();
        match state.sort {
            MediaSort::Newest => order.reverse(),
            MediaSort::Name => order.sort_by(|a, b| a.1.lower.cmp(&b.1.lower)),
            MediaSort::Largest => order.sort_by_key(|(_, item)| std::cmp::Reverse(item.size)),
            MediaSort::MostUsed => order.sort_by(|a, b| {
                b.1.used
                    .cmp(&a.1.used)
                    .then_with(|| a.1.lower.cmp(&b.1.lower))
            }),
            MediaSort::Kind => order.sort_by(|a, b| {
                (a.1.kind as u8)
                    .cmp(&(b.1.kind as u8))
                    .then_with(|| a.1.lower.cmp(&b.1.lower))
            }),
        }
        let order = order.into_iter().map(|(index, _)| index).collect();
        state.view = LibraryView {
            key: Some(key),
            order,
        };
    }
    Arc::clone(&state.view.order)
}

fn search_id() -> Id {
    Id::unique("media_library_search")
}

/// The id of the tile or row of the file at `index` in the media store.
fn item_id(index: usize) -> Id {
    Id::unique("media_library_item").with(index)
}

fn window_body(editor: &mut Editor, ui: &mut Ui) -> Option<Action> {
    let p = palette(ui.ctx());
    let keys_free =
        editor.ui.media_library.confirm.is_none() && !egui::Popup::is_any_open(ui.ctx());
    if keys_free {
        start_typing_in_search(editor, ui);
    }
    toolbar(editor, ui);
    let order = ensure_view(&mut editor.ui.media_library);

    // The line under the list is one control high: more would make the window grow every frame.
    let status_height = ui.spacing().interact_size.y;
    let room = ui.available_rect_before_wrap();
    let beside = room.width() >= BESIDE_MIN_WIDTH;
    let least = if beside { 150.0 } else { 300.0 };
    let height = if room.height().is_finite() {
        (room.height() - status_height - ui.spacing().item_spacing.y).max(least)
    } else {
        least
    };
    let main = Rect::from_min_size(room.min, vec2(room.width(), height));
    let (list_rect, line, details_rect) = split(main, beside);
    ui.painter()
        .line_segment(line, Stroke::new(1.0, palette(ui.ctx()).border));

    let mut list_ui = ui.new_child(
        UiBuilder::new()
            .id_salt("media_library_list")
            .max_rect(list_rect)
            .layout(crate::i18n::column_layout()),
    );
    let mut action = files(editor, &mut list_ui, &order, keys_free);
    let mut details_ui = ui.new_child(
        UiBuilder::new()
            .id_salt("media_library_details")
            .max_rect(details_rect)
            .layout(crate::i18n::column_layout()),
    );
    action = details(editor, &mut details_ui).or(action);
    ui.advance_cursor_after_rect(main);

    let total = crate::i18n::translate_with(
        "Total {size}",
        &[("size", &format_size_usize(editor.media.total_bytes()))],
    );
    let files = crate::i18n::trn_count(editor.media.len(), "{n} file", "{n} files");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_XL;
        for text in [
            files,
            total,
            tl!("File operations are not undoable.").to_owned(),
        ] {
            ui.add(
                Label::new(RichText::new(text).size(SIZE_SMALL).color(p.text_tertiary)).truncate(),
            );
        }
    });
    action
}

/// The list's rectangle, the line beside it and the details' rectangle: at the reading end,
/// or below in a narrow window.
fn split(main: Rect, beside: bool) -> (Rect, [egui::Pos2; 2], Rect) {
    let gap = SPACE_XL;
    if !beside {
        let below = (main.height() * 0.42).min(230.0);
        let y = main.max.y - below;
        return (
            Rect::from_min_max(main.min, pos2(main.max.x, y - SPACE_MD)),
            [pos2(main.min.x, y), pos2(main.max.x, y)],
            Rect::from_min_max(pos2(main.min.x, y + SPACE_MD), main.max),
        );
    }
    let width = DETAILS_WIDTH.min(main.width() * 0.4);
    if crate::i18n::is_rtl() {
        let x = main.min.x + width;
        (
            Rect::from_min_max(pos2(x + gap, main.min.y), main.max),
            [
                pos2(x + gap * 0.5, main.min.y),
                pos2(x + gap * 0.5, main.max.y),
            ],
            Rect::from_min_max(main.min, pos2(x, main.max.y)),
        )
    } else {
        let x = main.max.x - width;
        (
            Rect::from_min_max(main.min, pos2(x - gap, main.max.y)),
            [
                pos2(x - gap * 0.5, main.min.y),
                pos2(x - gap * 0.5, main.max.y),
            ],
            Rect::from_min_max(pos2(x, main.min.y), main.max),
        )
    }
}

/// Typing with the list in use goes into the search field.
fn start_typing_in_search(editor: &Editor, ui: &Ui) {
    let focused = ui.memory(|m| m.focused());
    if focused.is_some() && focused != tab_stop(editor) {
        return;
    }
    let typed = ui.input(|i| {
        !i.modifiers.command
            && !i.modifiers.alt
            && i.events
                .iter()
                .any(|event| matches!(event, egui::Event::Text(text) if !text.trim().is_empty()))
    });
    if typed {
        ui.memory_mut(|m| m.request_focus(search_id()));
    }
}

/// The one tile or row Tab reaches: the chosen file, or the first of the list.
fn tab_stop(editor: &Editor) -> Option<Id> {
    let state = &editor.ui.media_library;
    let order = &state.view.order;
    selected_position(state)
        .or(Some(0))
        .and_then(|position| order.get(position))
        .map(|index| item_id(*index))
}

/// Where the chosen file is in the list as filtered.
fn selected_position(state: &MediaLibraryState) -> Option<usize> {
    let selected = state.selected.as_deref()?;
    state.view.order.iter().position(|index| {
        state
            .index
            .items
            .get(*index)
            .is_some_and(|item| item.src == selected)
    })
}

/// Search, kinds with their counts, order, and grid or list.
fn toolbar(editor: &mut Editor, ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        let state = &mut editor.ui.media_library;
        let width = 220.0_f32.min(ui.available_width());
        crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut state.filter)
                .id(search_id())
                .align(crate::i18n::text_edit_align())
                .hint_text(crate::widgets::hint_text(ui, tl!("Search by file name")))
                .desired_width(width),
        )
        .on_hover_text(tl!("Search by file name"));
        ui.add_space(SPACE_SM);
        for (kind, count) in MediaKindFilter::OFFERED.into_iter().zip(state.index.counts) {
            let text = crate::i18n::translate_with(
                "{kind} ({count})",
                &[
                    ("kind", crate::tl!(kind.label())),
                    ("count", &crate::i18n::format_integer(count)),
                ],
            );
            let on = state.kind == kind;
            let button = ui.add(Button::selectable(on, text).min_size(vec2(0.0, CONTROL_COMPACT)));
            if crate::widgets::with_pointer(button, true).clicked() {
                state.kind = kind;
            }
        }
        ui.add_space(SPACE_SM);
        crate::widgets::styled_combo(ui, "media_library_sort", 130.0)
            .selected_text(crate::tl!(state.sort.label()))
            .show_ui(ui, |ui| {
                for sort in MediaSort::ALL {
                    ui.selectable_value(&mut state.sort, sort, crate::tl!(sort.label()));
                }
            })
            .response
            .on_hover_text(tl!("Sort by"));
        if crate::widgets::icon_toggle(ui, Icon::SquaresFour, !state.list, tl!("Grid")).clicked() {
            state.list = false;
            state.scroll_to_selected = true;
        }
        if crate::widgets::icon_toggle(ui, Icon::Rows, state.list, tl!("List")).clicked() {
            state.list = true;
            state.scroll_to_selected = true;
        }
    });
    ui.add_space(SPACE_SM);
}

/// Where the tiles or rows go.
#[derive(Clone, Copy)]
struct Cells {
    columns: usize,
    size: egui::Vec2,
    gap: f32,
}

impl Cells {
    fn new(width: f32, list: bool) -> Self {
        if list {
            return Self {
                columns: 1,
                size: vec2(width.max(1.0), ROW_HEIGHT),
                gap: 0.0,
            };
        }
        let columns = (((width + TILE_GAP) / (TILE_MIN_WIDTH + TILE_GAP)).floor() as usize).max(1);
        let tile = (width - TILE_GAP * (columns - 1) as f32) / columns as f32;
        Self {
            columns,
            size: vec2(tile.max(1.0), TILE_HEIGHT),
            gap: TILE_GAP,
        }
    }

    fn step(&self) -> f32 {
        self.size.y + self.gap
    }

    fn height(&self, count: usize) -> f32 {
        (count.div_ceil(self.columns) as f32 * self.step() - self.gap).max(0.0)
    }

    /// The place of the cell at `position`, in an area whose top is `area.min.y`.
    fn rect(&self, area: Rect, position: usize) -> Rect {
        let row = position / self.columns;
        let column = position % self.columns;
        let along = column as f32 * (self.size.x + self.gap);
        let x = if crate::i18n::is_rtl() {
            area.max.x - along - self.size.x
        } else {
            area.min.x + along
        };
        Rect::from_min_size(pos2(x, area.min.y + row as f32 * self.step()), self.size)
    }

    /// The positions whose rows meet `viewport`.
    fn visible(&self, viewport: Rect, count: usize) -> std::ops::Range<usize> {
        let first = (viewport.min.y / self.step()).floor().max(0.0) as usize;
        let last = (viewport.max.y / self.step()).ceil().max(0.0) as usize;
        let start = first.saturating_mul(self.columns).min(count);
        let end = last.saturating_mul(self.columns).min(count);
        start..end.max(start)
    }
}

/// The grid or the list, with its keys.
fn files(editor: &mut Editor, ui: &mut Ui, order: &[usize], keys_free: bool) -> Option<Action> {
    let p = palette(ui.ctx());
    if order.is_empty() {
        let text = if !editor.media.is_empty() {
            tl!("No media files match the filter.")
        } else if file_ops(editor) {
            tl!(
                "No media files in this course yet. Use Import… to add images, audio, video, or fonts."
            )
        } else {
            tl!(
                "No media files in this course yet. Insert images, audio, or video on a slide to add them here."
            )
        };
        ui.add(Label::new(RichText::new(text).color(p.text_secondary)).wrap());
        return None;
    }
    let items = Arc::clone(&editor.ui.media_library.index.items);
    let list = editor.ui.media_library.list;
    // The bar takes its own room, so that it never covers the last column.
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    crate::dialog::apply_thin_scrollbar(&mut ui.spacing_mut().scroll);
    let scroll = &ui.spacing().scroll;
    let width =
        ui.available_width() - scroll.bar_width - scroll.bar_inner_margin - scroll.bar_outer_margin;
    let cells = Cells::new(width, list);
    if list {
        list_header(ui, width);
    }
    let height = ui.available_height().max(60.0);
    let mut action = None;
    if keys_free {
        action = keys(editor, ui, &items, order, cells, height);
    }
    let reveal = std::mem::take(&mut editor.ui.media_library.scroll_to_selected);
    let stop = tab_stop(editor);
    let selected_at = selected_position(&editor.ui.media_library);
    ScrollArea::vertical()
        .id_salt(("media_library_table", list))
        .auto_shrink([false, false])
        .min_scrolled_height(height)
        .max_height(height)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        .show_viewport(ui, |ui, viewport| {
            #[cfg(test)]
            crate::scroll_audit::record_scroll(
                ui.ctx(),
                ui.layer_id(),
                ui.clip_rect(),
                true,
                false,
            );
            ui.set_width(width);
            ui.set_height(cells.height(order.len()));
            let area = ui.max_rect();
            if reveal && let Some(position) = selected_at {
                ui.scroll_to_rect_animation(
                    cells.rect(area, position),
                    Some(egui::Align::Center),
                    egui::style::ScrollAnimation::none(),
                );
            }
            let visible = cells.visible(viewport, order.len());
            // The chosen file keeps the keyboard even while it is scrolled out of view.
            let outside = selected_at.filter(|position| !visible.contains(position));
            for position in visible.clone().chain(outside) {
                let Some((index, item)) = order
                    .get(position)
                    .and_then(|index| Some((*index, items.get(*index)?)))
                else {
                    continue;
                };
                let rect = cells.rect(area, position);
                let id = item_id(index);
                let selected = editor.ui.media_library.selected.as_deref() == Some(&item.src);
                let sense = if stop == Some(id) {
                    Sense::click()
                } else {
                    Sense::CLICK
                };
                let response = ui.interact(rect, id, sense);
                name_item(&response, item, selected);
                if response.has_focus() {
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(
                            id,
                            egui::EventFilter {
                                vertical_arrows: true,
                                horizontal_arrows: true,
                                ..Default::default()
                            },
                        );
                    });
                }
                if response.clicked() {
                    choose(editor, &item.src);
                }
                if response.double_clicked() && insert_kind(item.kind) && has_slide(editor) {
                    action = Some(Action::Insert(item.src.clone()));
                }
                if !visible.contains(&position) {
                    continue;
                }
                let thumb = small_picture(editor, item);
                if list {
                    paint_row(ui, rect, item, &response, selected, thumb);
                } else {
                    paint_tile(ui, rect, item, &response, selected, thumb);
                }
                crate::widgets::paint_focus_ring(
                    ui,
                    rect.shrink(2.0),
                    CornerRadius::same(RADIUS_MD as u8),
                    &response,
                );
                crate::widgets::with_pointer(response, true).on_hover_text(&item.src);
            }
        });
    action
}

fn choose(editor: &mut Editor, src: &str) {
    editor.ui.media_library.selected = Some(src.to_owned());
}

fn name_item(response: &Response, item: &Item, selected: bool) {
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Button,
            true,
            selected,
            craft_i18n::fmt(crate::tl!("Select media {name}"), &[("name", &item.src)]),
        )
    });
}

/// Arrows, Home, End and Page keys choose a file; Enter puts it on the slide; Delete asks to
/// delete it. They work while the list has the keyboard, or nothing has.
fn keys(
    editor: &mut Editor,
    ui: &Ui,
    items: &[Item],
    order: &[usize],
    cells: Cells,
    height: f32,
) -> Option<Action> {
    let focused = ui.memory(|m| m.focused());
    let current = selected_position(&editor.ui.media_library);
    let searching = focused == Some(search_id());
    if focused.is_some() && !searching && focused != tab_stop(editor) {
        return None;
    }
    let last = order.len().saturating_sub(1);
    let page = ((height / cells.step()).floor() as usize)
        .max(1)
        .saturating_mul(cells.columns);
    let (back, forward) = if crate::i18n::is_rtl() {
        (Key::ArrowRight, Key::ArrowLeft)
    } else {
        (Key::ArrowLeft, Key::ArrowRight)
    };
    let next = ui.input_mut(|i| {
        let mut pressed = |key| i.consume_key(Modifiers::NONE, key);
        if pressed(Key::ArrowDown) {
            return Some(match current {
                // From the search field the list is entered where it was.
                Some(at) if searching => at,
                Some(at) if at + cells.columns <= last => at + cells.columns,
                Some(at) if at / cells.columns < last / cells.columns => last,
                Some(at) => at,
                None => 0,
            });
        }
        if searching {
            return None;
        }
        let at = current.unwrap_or(0);
        if pressed(Key::ArrowUp) {
            Some(if at >= cells.columns {
                at - cells.columns
            } else {
                at
            })
        } else if cells.columns > 1 && pressed(back) {
            Some(at.saturating_sub(1))
        } else if cells.columns > 1 && pressed(forward) {
            Some(if current.is_some() {
                (at + 1).min(last)
            } else {
                0
            })
        } else if pressed(Key::Home) {
            Some(0)
        } else if pressed(Key::End) {
            Some(last)
        } else if pressed(Key::PageUp) {
            Some(at.saturating_sub(page))
        } else if pressed(Key::PageDown) {
            Some(at.saturating_add(page).min(last))
        } else {
            None
        }
    });
    if let Some((index, item)) = next
        .and_then(|position| order.get(position))
        .and_then(|index| Some((*index, items.get(*index)?)))
    {
        choose(editor, &item.src);
        editor.ui.media_library.scroll_to_selected = true;
        ui.memory_mut(|m| {
            m.request_focus(item_id(index));
            // The arrow is used up: egui must not move the focus once more with it.
            m.move_focus(egui::FocusDirection::None);
        });
        return None;
    }
    let item = current
        .and_then(|position| order.get(position))
        .and_then(|index| items.get(*index))
        .filter(|_| !searching)?;
    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete)) {
        return Some(Action::DeleteSelected(item.src.clone()));
    }
    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
        if let Some(reason) = insert_reason(editor) {
            editor.set_status(reason);
            return None;
        }
        return Some(Action::Insert(item.src.clone()));
    }
    None
}

/// The small picture of `item`, for the kinds that have one.
fn small_picture(editor: &mut Editor, item: &Item) -> Option<Thumb> {
    if item.kind != MediaKindFilter::Images {
        return None;
    }
    let bytes = editor.media.get(&item.src)?;
    Some(editor.media_library.thumbs.get(&item.src, bytes, THUMB_PX))
}

/// Draw a picture inside `rect`, whole and never larger than it is, or the icon of its kind.
fn paint_picture(
    ui: &Ui,
    rect: Rect,
    kind: MediaKindFilter,
    vector: bool,
    thumb: Option<Thumb>,
    icon_size: f32,
) {
    let p = palette(ui.ctx());
    if let Some(Thumb::Ready(texture, [width, height])) = thumb {
        let (width, height) = (width.max(1) as f32, height.max(1) as f32);
        let mut scale = (rect.width() / width).min(rect.height() / height);
        if !vector {
            scale = scale.min(1.0);
        }
        let place = Rect::from_center_size(rect.center(), vec2(width, height) * scale);
        ui.painter().image(
            texture,
            place,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        return;
    }
    let (glyph, ink) = match thumb {
        Some(Thumb::Broken) => (Icon::Warning, p.warning),
        Some(_) => (kind.icon(), p.text_disabled),
        None => (kind.icon(), p.text_secondary),
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon(glyph, icon_size).text().to_owned(),
        FontId::new(icon_size, FontFamily::Name("phosphor".into())),
        ink,
    );
}

/// One line of text from the reading start of `rect`, cut with an ellipsis.
fn paint_line(ui: &Ui, rect: Rect, text: &str, size: f32, ink: Color32) {
    let mut job =
        egui::text::LayoutJob::simple_singleline(text.to_owned(), FontId::proportional(size), ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width().max(1.0));
    let galley = ui.painter().layout_job(job);
    let x = if crate::i18n::is_rtl() {
        rect.max.x - galley.size().x
    } else {
        rect.min.x
    };
    let y = rect.center().y - galley.size().y * 0.5;
    ui.painter().galley(pos2(x, y), galley, ink);
}

/// The ground under a tile or row.
fn cell_fill(ui: &Ui, response: &Response, selected: bool) -> Option<Color32> {
    let p = palette(ui.ctx());
    if response.is_pointer_button_down_on() {
        Some(p.pressed)
    } else if selected && response.hovered() {
        Some(crate::widgets::selected_hover_fill(&p))
    } else if selected {
        Some(p.accent_subtle)
    } else if response.hovered() {
        Some(p.hover_raised)
    } else {
        None
    }
}

fn used_text(used: usize) -> String {
    if used == 0 {
        tl!("Unused").to_owned()
    } else {
        crate::i18n::translate_with(
            "Used by {count}",
            &[("count", &crate::i18n::format_integer(used))],
        )
    }
}

/// The name without its folder.
fn file_name(src: &str) -> &str {
    src.rsplit('/').next().unwrap_or(src)
}

fn paint_tile(
    ui: &Ui,
    rect: Rect,
    item: &Item,
    response: &Response,
    selected: bool,
    thumb: Option<Thumb>,
) {
    let p = palette(ui.ctx());
    let radius = CornerRadius::same(RADIUS_MD as u8);
    if let Some(fill) = cell_fill(ui, response, selected) {
        ui.painter().rect_filled(rect, radius, fill);
    }
    let inner = rect.shrink(SPACE_SM);
    let picture = Rect::from_min_size(inner.min, vec2(inner.width(), TILE_PICTURE));
    ui.painter()
        .rect_filled(picture, CornerRadius::same(RADIUS_SM as u8), p.input);
    paint_picture(
        ui,
        picture.shrink(2.0),
        item.kind,
        is_svg(&item.src),
        thumb,
        30.0,
    );
    if selected {
        ui.painter()
            .rect_stroke(rect, radius, Stroke::new(1.0, p.accent), StrokeKind::Inside);
    }
    let name = Rect::from_min_size(
        pos2(inner.min.x + 2.0, picture.max.y + SPACE_SM),
        vec2(inner.width() - 4.0, 20.0),
    );
    paint_line(ui, name, file_name(&item.src), SIZE_BODY, p.text);
    let under = Rect::from_min_size(
        pos2(name.min.x, name.max.y),
        vec2(name.width(), (inner.max.y - name.max.y).max(1.0)),
    );
    let ink = if item.used == 0 {
        p.warning
    } else {
        p.text_secondary
    };
    paint_line(ui, under, &used_text(item.used), SIZE_SMALL, ink);
}

/// The columns of the list from the reading start: name, kind, size and uses. A narrow list
/// leaves the kind out.
fn list_columns(rect: Rect) -> [Option<Rect>; 4] {
    let start = ROW_HEIGHT + SPACE_SM;
    let width = rect.width();
    let kind = if width >= 420.0 { 90.0 } else { 0.0 };
    let size = 80.0;
    let used = 90.0;
    let name = (width - start - kind - size - used - SPACE_MD).max(40.0);
    let place = |from: f32, wide: f32| {
        let wide = (wide - SPACE_MD).max(1.0);
        let x = if crate::i18n::is_rtl() {
            rect.max.x - from - wide
        } else {
            rect.min.x + from
        };
        Rect::from_min_size(pos2(x, rect.min.y), vec2(wide, rect.height()))
    };
    [
        Some(place(start, name)),
        (kind > 0.0).then(|| place(start + name, kind)),
        Some(place(start + name + kind, size)),
        Some(place(start + name + kind + size, used)),
    ]
}

fn list_header(ui: &mut Ui, width: f32) {
    let p = palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(width, 22.0), Sense::hover());
    let titles = [tl!("Name"), tl!("Kind"), tl!("Size"), tl!("Used by")];
    for (column, title) in list_columns(rect).into_iter().zip(titles) {
        if let Some(column) = column {
            paint_line(ui, column, title, SIZE_SMALL, p.text_secondary);
        }
    }
    ui.painter()
        .hline(rect.x_range(), rect.max.y, Stroke::new(1.0, p.border));
}

fn paint_row(
    ui: &Ui,
    rect: Rect,
    item: &Item,
    response: &Response,
    selected: bool,
    thumb: Option<Thumb>,
) {
    let p = palette(ui.ctx());
    if let Some(fill) = cell_fill(ui, response, selected) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_SM as u8), fill);
    }
    let side = ROW_HEIGHT - 6.0;
    let x = if crate::i18n::is_rtl() {
        rect.max.x - 3.0 - side
    } else {
        rect.min.x + 3.0
    };
    let picture = Rect::from_min_size(pos2(x, rect.min.y + 3.0), vec2(side, side));
    paint_picture(ui, picture, item.kind, is_svg(&item.src), thumb, 20.0);
    let used_ink = if item.used == 0 {
        p.warning
    } else {
        p.text_secondary
    };
    let texts = [
        (item.src.clone(), p.text),
        (crate::tl!(item.kind.label()).to_owned(), p.text_secondary),
        (format_size(item.size), p.text_secondary),
        (used_text(item.used), used_ink),
    ];
    for (column, (text, ink)) in list_columns(rect).into_iter().zip(texts) {
        if let Some(column) = column {
            paint_line(ui, column, &text, SIZE_BODY, ink);
        }
    }
}

/// The chosen file: its picture or player, what it is, what can be done with it, and the
/// places that use it.
fn details(editor: &mut Editor, ui: &mut Ui) -> Option<Action> {
    let p = palette(ui.ctx());
    let items = Arc::clone(&editor.ui.media_library.index.items);
    let item = editor
        .ui
        .media_library
        .selected
        .as_deref()
        .and_then(|src| items.iter().find(|item| item.src == src));
    let Some(item) = item else {
        let text = if editor.media.is_empty() {
            ""
        } else {
            tl!("Choose a file to see it here, with the slides that use it.")
        };
        ui.add(Label::new(RichText::new(text).color(p.text_secondary)).wrap());
        return None;
    };
    let height = ui.available_height().max(60.0);
    crate::dialog::apply_thin_scrollbar(&mut ui.spacing_mut().scroll);
    ScrollArea::vertical()
        .id_salt("media_library_details")
        .auto_shrink([false, false])
        .max_height(height)
        .show(ui, |ui| {
            #[cfg(test)]
            crate::scroll_audit::record_scroll(
                ui.ctx(),
                ui.layer_id(),
                ui.clip_rect(),
                true,
                false,
            );
            let natural = preview(editor, ui, item);
            ui.add_space(SPACE_SM);
            ui.add(Label::new(RichText::new(&item.src).strong()).wrap());
            facts(editor, ui, item, natural);
            ui.add_space(SPACE_SM);
            let action = file_actions(editor, ui, item);
            ui.add_space(SPACE_MD);
            places(editor, ui, item).or(action)
        })
        .inner
}

/// The larger picture, or the newest frame of a video that plays. Returns the size of a
/// picture as drawn, when it is known.
fn preview(editor: &mut Editor, ui: &mut Ui, item: &Item) -> Option<[u32; 2]> {
    let p = palette(ui.ctx());
    let height = if item.kind == MediaKindFilter::Images || item.kind == MediaKindFilter::Video {
        170.0
    } else {
        72.0
    };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(RADIUS_MD as u8), p.input);
    let inner = rect.shrink(SPACE_SM);
    if let Some(now) = editor.media_library.now.as_ref()
        && let Some(frame) = editor
            .media_library
            .player
            .as_ref()
            .and_then(|player| player.video_frame_for(PLAY_ID, now.playhead_ms))
        && let Some(MediaView::Ready { texture, size }) =
            editor.media_cache.video_texture(ui.ctx(), PLAY_ID, &frame)
    {
        let shown = Thumb::Ready(texture.id(), size);
        paint_picture(ui, inner, item.kind, false, Some(shown), 40.0);
        return None;
    }
    let mut natural = None;
    let mut thumb = small_picture(editor, item);
    if thumb.is_some()
        && let Some(bytes) = editor.media.get(&item.src)
    {
        let large = editor
            .media_library
            .thumbs
            .get(&item.src, bytes, PREVIEW_PX);
        // The small picture stands in while the larger one is on its way.
        if large != Thumb::Waiting {
            thumb = Some(large);
        }
    }
    if let Some(Thumb::Ready(_, size)) = thumb {
        natural = Some(size);
    }
    paint_picture(ui, inner, item.kind, is_svg(&item.src), thumb, 40.0);
    natural
}

/// Kind, dimensions, file size and length.
fn facts(editor: &mut Editor, ui: &mut Ui, item: &Item, natural: Option<[u32; 2]>) {
    let p = palette(ui.ctx());
    let mut lines = vec![(tl!("Kind"), crate::tl!(item.kind.label()).to_owned())];
    if let Some([width, height]) = natural {
        lines.push((
            tl!("Dimensions"),
            crate::i18n::translate_with(
                "{width} × {height} px",
                &[
                    ("width", &width.to_string()),
                    ("height", &height.to_string()),
                ],
            ),
        ));
    }
    lines.push((tl!("File size"), format_size(item.size)));
    if let Some(ms) = length_ms(editor, ui.ctx(), item) {
        let ms = u32::try_from(ms).unwrap_or(u32::MAX);
        lines.push((tl!("Length"), crate::timeline::format_timeline_ms(ms)));
    }
    for (name, value) in lines {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(name).color(p.text_secondary));
            ui.label(value);
        });
    }
}

/// How long a sound or a video lasts, once it has been read away from the interface thread.
fn length_ms(editor: &mut Editor, ctx: &Context, item: &Item) -> Option<u64> {
    match item.kind {
        MediaKindFilter::Audio => {
            editor.ensure_audio_waveform(&item.src);
            editor.audio_durations.get(&item.src).copied().flatten()
        }
        MediaKindFilter::Video => {
            let known = editor
                .video_durations
                .lock()
                .ok()
                .and_then(|map| map.get(&item.src).copied());
            if let Some(length) = known {
                return length;
            }
            if editor.media_library.probing.as_deref() != Some(&item.src)
                && !cfg!(target_arch = "wasm32")
            {
                editor.media_library.probing = Some(item.src.clone());
                let bytes = Arc::clone(editor.media.get(&item.src)?);
                let durations = Arc::clone(&editor.video_durations);
                let (src, ctx) = (item.src.clone(), ctx.clone());
                let started = std::thread::Builder::new()
                    .name("media-length".to_owned())
                    .spawn(move || {
                        let ms =
                            coursecraft_playback::media_duration_ms(MediaKind::Video, &src, &bytes);
                        if let Ok(mut map) = durations.lock() {
                            map.insert(src, ms);
                        }
                        ctx.request_repaint();
                    });
                drop(started);
            }
            None
        }
        _ => None,
    }
}

/// Play, Replace, Save to disk and Delete for the chosen file.
fn file_actions(editor: &Editor, ui: &mut Ui, item: &Item) -> Option<Action> {
    let mut action = None;
    let src = item.src.as_str();
    ui.horizontal_wrapped(|ui| {
        let button = |ui: &mut Ui, text: &str, reason: Option<&str>, hint: &str| {
            let response = ui.add_enabled(
                reason.is_none(),
                Button::new(text).min_size(vec2(0.0, CONTROL_COMPACT)),
            );
            let response = match reason {
                Some(reason) => response.on_disabled_hover_text(reason),
                None if hint.is_empty() => response,
                None => response.on_hover_text(hint),
            };
            response.clicked()
        };
        if matches!(item.kind, MediaKindFilter::Audio | MediaKindFilter::Video) {
            let playing = editor
                .media_library
                .now
                .as_ref()
                .is_some_and(|now| now.src == src);
            let label = if playing { tl!("Stop") } else { tl!("Play") };
            let reason = cfg!(target_arch = "wasm32").then(|| tl!("Available in the desktop app"));
            if button(ui, label, reason, "") {
                action = Some(Action::TogglePlay(src.to_owned()));
            }
        }
        let reason = (!file_ops(editor)).then(|| tl!("Available in the desktop app"));
        if button(ui, tl!("Replace file…"), reason, "") {
            action = Some(Action::Replace(src.to_owned()));
        }
        let reason = src
            .ends_with('/')
            .then(|| tl!("This entry has no file to save"));
        if button(
            ui,
            tl!("Save to disk…"),
            reason,
            tl!("Save a copy of this file to your computer"),
        ) {
            action = Some(Action::Export(src.to_owned()));
        }
        if crate::quiet_button_enabled(
            ui,
            tl!("Delete"),
            crate::QuietTone::Danger,
            item.used == 0,
            tl!("Delete is only available for files nothing uses"),
        )
        .clicked()
        {
            action = Some(Action::DeleteSelected(src.to_owned()));
        }
    });
    action
}

/// Where the chosen file is used, with a way to go there.
fn places(editor: &Editor, ui: &mut Ui, item: &Item) -> Option<Action> {
    let p = palette(ui.ctx());
    let sidecar = editor.ui.media_library.index.sidecars.contains(&item.src);
    let owner = item
        .src
        .strip_suffix(coursecraft_course::TRANSCRIPT_SIDECAR_SUFFIX)
        .filter(|_| sidecar);
    let references = Arc::clone(&editor.ui.media_refs_cache.references);
    let mut used = references
        .iter()
        .filter(|reference| {
            reference_matches(&reference.src, &item.src) || owner == Some(reference.src.as_str())
        })
        .peekable();
    if used.peek().is_none() {
        let text = if sidecar {
            tl!("This file is kept with its media asset.")
        } else {
            tl!("Nothing uses this file yet.")
        };
        ui.add(Label::new(RichText::new(text).color(p.text_secondary)).wrap());
        return None;
    }
    ui.label(RichText::new(tl!("Places using this file")).strong());
    let mut action = None;
    for reference in used {
        if reference.slide.is_none() {
            ui.add(Label::new(&reference.place).wrap());
            continue;
        }
        let link = ui.add(
            Button::new(RichText::new(&reference.place).color(p.accent_text))
                .wrap()
                .min_size(vec2(0.0, CONTROL_COMPACT)),
        );
        if crate::widgets::with_pointer(link, true).clicked() {
            action = Some(Action::GoTo(reference.clone()));
        }
    }
    action
}

/// Play `src` from its start, or stop it when it is the one playing.
fn toggle_play(editor: &mut Editor, src: &str) {
    let was = editor
        .media_library
        .now
        .as_ref()
        .is_some_and(|now| now.src == src);
    editor.media_library.stop_playing();
    if was {
        return;
    }
    let kind = match kind_for(src) {
        MediaKindFilter::Audio => MediaKind::Audio,
        MediaKindFilter::Video => MediaKind::Video,
        _ => return,
    };
    let Some(bytes) = editor.media.get(src).map(Arc::clone) else {
        return;
    };
    editor.stop_clip_play();
    editor.timeline_playback.pause_play();
    let spec = TrackSpec {
        object_id: PLAY_ID.to_owned(),
        src: src.to_owned(),
        kind,
        timing: coursecraft_course::Timing::default(),
        trim: None,
        cuts: Vec::new(),
        rate: 1.0,
    };
    let now_mono = editor.timeline_mono_ms;
    editor
        .media_library
        .player
        .get_or_insert_with(TimelinePlayback::create_default)
        .start_clip(PLAY_ID, &spec, bytes, 1.0, now_mono);
    editor.media_library.now = Some(Playing {
        src: src.to_owned(),
        generation: editor.media.generation(),
        playhead_ms: 0,
        started_mono: now_mono,
        has_position: false,
    });
}

/// Move the player on, or stop it when another file is chosen or the clip ended.
fn tick_player(editor: &mut Editor, ctx: &Context) {
    let now_mono = editor.timeline_mono_ms;
    let selected = editor.ui.media_library.selected.as_deref();
    let runtime = &mut editor.media_library;
    let (Some(now), Some(player)) = (runtime.now.as_mut(), runtime.player.as_mut()) else {
        return;
    };
    if selected != Some(&now.src) || now.generation != editor.media.generation() {
        runtime.stop_playing();
        return;
    }
    let next = player.tick(now.playhead_ms, now_mono, u32::MAX);
    let finished = !player.is_playing() || player.clip_finished();
    now.has_position |= player.clip_has_position(PLAY_ID);
    let timed_out = !now.has_position
        && now_mono.saturating_sub(now.started_mono)
            >= crate::timeline_playback::DEFAULT_VIDEO_DECODE_TIMEOUT_MS;
    let failed =
        player.clip_error(PLAY_ID).is_some() || (finished && now.playhead_ms == 0) || timed_out;
    let no_device = player.has_no_device();
    now.playhead_ms = next;
    if failed {
        let message = if no_device {
            tl!("No audio output device")
        } else {
            tl!("Could not play this clip")
        };
        runtime.stop_playing();
        editor.set_status(message);
    } else if finished {
        runtime.stop_playing();
    }
    ctx.request_repaint();
}

fn apply(editor: &mut Editor, action: Option<Action>) {
    let Some(action) = action else {
        return;
    };
    match action {
        Action::GoTo(reference) => go_to_place(editor, &reference),
        Action::TogglePlay(src) => toggle_play(editor, &src),
        Action::Import => editor.request(EditorRequest::PickMediaFiles),
        Action::Insert(src) => insert_on_slide(editor, &src),
        Action::Replace(src) => editor.request(EditorRequest::ReplaceMediaFile { src }),
        Action::Export(src) => editor.request(EditorRequest::ExportMedia { src }),
        Action::DeleteSelected(src) => {
            if is_unused(editor, &src) {
                editor.ui.media_library.confirm = Some(DeleteTarget::Selected(src));
            } else {
                editor.set_status(tl!("That file is used; remove its references first."));
            }
        }
        Action::DeleteUnused => {
            if unused_srcs(editor).is_empty() {
                editor.set_status(tl!("Every file is used."));
            } else {
                editor.ui.media_library.confirm = Some(DeleteTarget::Unused);
            }
        }
    }
}

fn show_confirm(editor: &mut Editor, ctx: &Context) {
    let Some(target) = editor.ui.media_library.confirm.clone() else {
        return;
    };
    let to_delete = match &target {
        DeleteTarget::Selected(src) => {
            if is_unused(editor, src) {
                vec![src.clone()]
            } else {
                Vec::new()
            }
        }
        DeleteTarget::Unused => unused_srcs(editor),
    };
    if to_delete.is_empty() {
        editor.ui.media_library.confirm = None;
        return;
    }
    let count = to_delete.len();
    let message = crate::i18n::I18N.trn(
        crate::i18n::current(),
        u64::try_from(count).unwrap_or(u64::MAX),
        "Delete {n} file? This cannot be undone.",
        "Delete {n} files? This cannot be undone.",
    );
    let (title, verb) = if count == 1 {
        (tl!("Delete file"), tl!("Delete file"))
    } else {
        (tl!("Delete files"), tl!("Delete files"))
    };
    let choice = crate::dialog::confirm(
        ctx,
        egui::Id::unique("media_library_delete_confirm"),
        title,
        &message,
        Actions::new().cancel(tl!("Cancel")).danger(verb),
    );
    if choice == Some(crate::dialog::Action::Primary) {
        editor
            .media
            .retain(|(src, _)| !to_delete.iter().any(|deleted| deleted == src));
        for src in &to_delete {
            editor.media_library.kept.remove(src);
        }
        editor.media_cache = coursecraft_render::MediaCache::new();
        editor.clear_transcript_cache();
        if editor
            .ui
            .media_library
            .selected
            .as_ref()
            .is_some_and(|selected| to_delete.contains(selected))
        {
            editor.ui.media_library.selected = None;
        }
        editor.mark_media_changed();
        let count_u64 = u64::try_from(count).unwrap_or(u64::MAX);
        editor.set_status(crate::i18n::I18N.trn(
            crate::i18n::current(),
            count_u64,
            "Deleted {n} file. File operations are not undoable.",
            "Deleted {n} files. File operations are not undoable.",
        ));
        editor.ui.media_library.confirm = None;
    } else if choice.is_some() {
        editor.ui.media_library.confirm = None;
    }
}

fn insert_on_slide(editor: &mut Editor, src: &str) {
    if editor.ui.master_view {
        return;
    }
    let slide_id = editor.selection.slide.clone();
    if slide_id.is_empty() || editor.session.course.slide(&slide_id).is_none() {
        return;
    }
    let kind = kind_for(src);
    let (kind_json, (mut width, mut height)) = match kind {
        MediaKindFilter::Images => {
            let (width, height) = editor.natural_image_size(src).unwrap_or((320.0, 180.0));
            (
                serde_json::json!({ "type": "image", "src": src, "alt": "" }),
                (width, height),
            )
        }
        MediaKindFilter::Audio => (
            serde_json::json!({ "type": "audio", "src": src, "autoplay": false }),
            (48.0, 48.0),
        ),
        MediaKindFilter::Video => (
            serde_json::json!({ "type": "video", "src": src, "autoplay": false }),
            (640.0, 360.0),
        ),
        MediaKindFilter::Lottie => {
            let size = editor
                .media
                .iter()
                .find(|(name, _)| name == src)
                .and_then(|(_, bytes)| coursecraft_render::parse_info(bytes).ok())
                .map_or((320.0, 180.0), |info| {
                    (info.width as f32, info.height as f32)
                });
            (serde_json::json!({ "type": "lottie", "src": src }), size)
        }
        _ => return,
    };
    let slide_size = editor.session.course.slide_size;
    let slide_w = slide_size.w.max(1) as f32;
    let slide_h = slide_size.h.max(1) as f32;
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        width = 320.0;
        height = 180.0;
    }
    if (width > slide_w || height > slide_h) && slide_w > 0.0 && slide_h > 0.0 {
        let scale = (slide_w / width).min(slide_h / height);
        width = (width * scale).round().max(1.0);
        height = (height * scale).round().max(1.0);
    }
    let x = ((slide_w - width) * 0.5).max(0.0).round();
    let y = ((slide_h - height) * 0.5).max(0.0).round();
    let mut params = serde_json::json!({
        "slide": slide_id,
        "kind": kind_json,
        "frame": {
            "x": x,
            "y": y,
            "w": width.round().max(1.0),
            "h": height.round().max(1.0),
        },
    });
    if let Some(layer) = &editor.selection.layer {
        params["layer"] = serde_json::json!(layer);
    }
    let fit_media_kind = match kind {
        MediaKindFilter::Audio => Some(coursecraft_playback::MediaKind::Audio),
        MediaKindFilter::Video => Some(coursecraft_playback::MediaKind::Video),
        _ => None,
    };
    let fitted = fit_media_kind.and_then(|mk| {
        editor
            .media_fit_step(&slide_id, editor.selection.layer.as_deref(), mk, src)
            .map(|(step, ms)| (mk, step, ms))
    });
    let result = if let Some((_, fit_step, _)) = &fitted {
        editor
            .run_batch(&[("object.add".to_owned(), params), fit_step.clone()])
            .and_then(|mut results| results.drain(..).next())
    } else {
        editor.run("object.add", params)
    };
    if let Some(id) = result
        .as_ref()
        .and_then(|value| value.get("id"))
        .and_then(serde_json::Value::as_str)
    {
        editor.selection.set_many([id.to_owned()]);
    }
    if result.is_some() {
        if let Some((mk, _, duration_ms)) = fitted {
            editor.note_timeline_fitted(editor.selection.layer.is_some(), mk, duration_ms);
        } else {
            editor.set_status(crate::i18n::translate_with(
                "Inserted “{src}”.",
                &[("src", &crate::i18n::ltr(src))],
            ));
        }
    }
}

fn go_to_place(editor: &mut Editor, reference: &MediaReference) {
    let Some(slide) = reference.slide.as_deref() else {
        return;
    };
    editor.ui.story_view = false;
    if editor.session.course.master(slide).is_some() {
        editor.enter_master_view();
    } else {
        editor.leave_master_view();
    }
    crate::status::navigate_to_audit_finding(
        &editor.session.course,
        &mut editor.selection,
        Some(slide),
        reference.object.as_deref(),
    );
    if !editor.ui.master_view
        && let Some(state_name) = crate::status::state_name_from_place(&reference.place)
    {
        editor.preview_navigated_state(state_name);
    }
}

pub(crate) fn kind_for(src: &str) -> MediaKindFilter {
    let extension = src
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "svgz" => MediaKindFilter::Images,
        "mp3" | "wav" | "ogg" | "m4a" | "aac" | "flac" => MediaKindFilter::Audio,
        "mp4" | "webm" | "mov" | "m4v" => MediaKindFilter::Video,
        "json" | "lottie" => MediaKindFilter::Lottie,
        "ttf" | "otf" | "woff" | "woff2" | "ttc" | "otc" => MediaKindFilter::Fonts,
        "vtt" => MediaKindFilter::Captions,
        "html" | "htm" | "css" | "js" | "mjs" => MediaKindFilter::Web,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "rtf" | "odt"
        | "csv" | "zip" => MediaKindFilter::Documents,
        _ => MediaKindFilter::Other,
    }
}

fn insert_kind(kind: MediaKindFilter) -> bool {
    matches!(
        kind,
        MediaKindFilter::Images
            | MediaKindFilter::Audio
            | MediaKindFilter::Video
            | MediaKindFilter::Lottie
    )
}

fn reference_matches(reference: &str, src: &str) -> bool {
    reference == src || (reference.ends_with('/') && src.starts_with(reference))
}

/// Optional font licences and transcripts belong to referenced media.
fn protected_sidecars(editor: &Editor) -> BTreeSet<String> {
    let course = &editor.session.course;
    let mut keys = coursecraft_course::font_licence_keys(course);
    keys.extend(coursecraft_course::transcript_sidecar_keys(course));
    keys
}

/// How often each file is used, looked up without walking every reference for every file.
struct Uses<'a> {
    files: std::collections::HashMap<&'a str, usize>,
    /// Web folders, which stand for every file under them.
    folders: Vec<&'a str>,
    sidecars: &'a BTreeSet<String>,
}

impl<'a> Uses<'a> {
    fn new(references: &'a [MediaReference], sidecars: &'a BTreeSet<String>) -> Self {
        let mut files = std::collections::HashMap::new();
        let mut folders = Vec::new();
        for reference in references {
            if reference.src.ends_with('/') {
                folders.push(reference.src.as_str());
            } else {
                *files.entry(reference.src.as_str()).or_insert(0) += 1;
            }
        }
        Self {
            files,
            folders,
            sidecars,
        }
    }

    fn count(&self, src: &str) -> usize {
        self.files.get(src).copied().unwrap_or(0)
            + self
                .folders
                .iter()
                .filter(|folder| src.starts_with(**folder))
                .count()
            + usize::from(self.sidecars.contains(src))
    }
}

fn is_unused(editor: &Editor, src: &str) -> bool {
    let references = media_references(&editor.session.course);
    editor.media.contains(src)
        && Uses::new(&references, &protected_sidecars(editor)).count(src) == 0
}

pub(crate) fn unused_srcs(editor: &Editor) -> Vec<String> {
    let references = media_references(&editor.session.course);
    let sidecars = protected_sidecars(editor);
    let uses = Uses::new(&references, &sidecars);
    editor
        .media
        .iter()
        .filter(|(src, _)| uses.count(src) == 0)
        .map(|(src, _)| src.clone())
        .collect()
}

fn format_size(bytes: usize) -> String {
    format_size_usize(u64::try_from(bytes).unwrap_or(u64::MAX))
}

fn format_size_usize(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let bytes = bytes as f64;
    if bytes < MB {
        format!("{:.1} KB", bytes / KB)
    } else {
        format!("{:.1} MB", bytes / MB)
    }
}
