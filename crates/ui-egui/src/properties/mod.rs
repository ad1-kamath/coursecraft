//! The Properties panel (`docs/ui/panels.md`): the selection's settings in three
//! tabs (Object, Animations, Slide), each a stack of collapsible sections.

mod a11y;
mod backdrop;
mod background_layers;
mod caption_tracks;
mod colour_picker;
mod inputs;
pub(crate) mod layer;
pub(crate) mod media;
mod motion_timing;
mod outline_extra;
pub use outline_extra::OutlineExtra;
use outline_extra::{OutlineEdit, outline_edit_commands};
mod sections;
mod shadows;
pub(crate) mod size;
mod text_levels;
pub use sections::{SectionPrefs, SectionRows, show_section};
pub(crate) use sections::{begin_section, more_link};
mod shape_text;
mod slide;
mod slide_navigation;
pub(crate) mod table_chart;

#[cfg(test)]
pub(crate) use self::inputs::renamed_start_value;
use self::inputs::{
    show_drag_controls, show_input_controls, show_marker_controls, show_meter_controls,
    show_panel_picker, show_scroll_panel_controls, show_timer_controls,
};
use self::media::{
    CropAction, ImagePropTarget, MediaCutsRow, PictureMore, commit_web_folder,
    handle_image_actions, is_loaded_image, show_audio_more_rows, show_captions_row,
    show_image_properties, show_media_cuts_row, show_media_trim_row, show_media_volume_row,
    show_picture_more_rows, show_video_controls_row, show_video_more_rows,
};
use self::shape_text::{
    TextControlsOptions, fill_style_json, outline_json, shape_fill_rows, shape_outline_rows,
    show_dash_controls, show_fill_style_editor, show_line_end_combo, show_paragraph_controls,
    show_state_extra_properties, show_state_extras_list, show_text_controls, sync_dash_fields,
};
use self::slide::{show_animate_tab, show_slide_tab};
pub(crate) use inputs::input_patch;
pub(crate) use media::{format_clip_time, media_compression_param, parse_clip_time};
pub use shape_text::PendingCaretStyle;
pub(crate) use shape_text::{
    effects_tri_for_range, font_for_range, no_inner_shadow_reason, run_at_caret, style_at_cursor,
    style_for_range, style_tri_for_range, weight_combo, weight_for_range,
};
#[cfg(test)]
pub(crate) use slide::{animation_command, animation_unchanged};
pub use slide::{show_animations_section, show_notes_panel};

use crate::Editor;
use coursecraft_course::{
    Align, AnimEffect, ClipMap, Color, Course, Easing, Glow, ObjectKind, RevisitMode, Shadow,
    ShapeKind, TextStyle, TimerFormat, VAlign,
};
use coursecraft_render::parse_color;
use egui::{
    Color32, CornerRadius, DragValue, FontId, Rect, Response, RichText, Sense, Stroke, StrokeKind,
    TextEdit, Ui, vec2,
};
use serde_json::Value as Json;

pub const PROPERTIES_PANEL_WIDTH: f32 = 320.0;
pub const PROPERTIES_PANEL_MIN_WIDTH: f32 = 260.0;
pub const PROPERTIES_PANEL_MAX_WIDTH: f32 = 400.0;
/// Width of the inspector's label column. "Navigation buttons", the longest label, measures
/// about 116 pt at the body size, so 120 shows every label whole; a longer one is elided.
pub const LABEL_COL_WIDTH: f32 = 120.0;

/// A tab of the Properties panel (`docs/ui/panels.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PropertiesTab {
    #[default]
    Object,
    Animations,
    Slide,
}

impl PropertiesTab {
    /// Every tab, in tab-row order.
    pub const ALL: [PropertiesTab; 3] = [
        PropertiesTab::Object,
        PropertiesTab::Animations,
        PropertiesTab::Slide,
    ];

    /// English tab name, looked up through `tl!` when drawn.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Object => "Object",
            Self::Animations => "Animations",
            Self::Slide => "Slide",
        }
    }
}

/// The Properties panel's tab row (Object, Animations, Slide). Every name is
/// drawn whole: at the body size when the row fits, else at the caption size, else
/// the row wraps.
fn properties_tabs(editor: &mut crate::Editor, ui: &mut Ui) {
    // The collapse button and the gap after it.
    let collapse_reserve = 26.0 + ui.spacing().item_spacing.x + 2.0;
    let padding = 4.0;
    let spacing = 2.0;
    let available = (ui.available_width() - collapse_reserve).max(96.0);
    let body = egui::TextStyle::Button.resolve(ui.style());
    let caption = FontId::new(coursecraft_render::SIZE_CAPTION, body.family.clone());
    // While a layer is being edited, the Slide tab holds the layer's settings.
    let layer_shown = layer::shown(editor);
    let tab_label = |tab: PropertiesTab| match tab {
        PropertiesTab::Slide if layer_shown => tl!("Layer"),
        _ => tl!(tab.name()),
    };
    let widths = |font: &FontId| -> Vec<f32> {
        PropertiesTab::ALL
            .iter()
            .map(|tab| {
                ui.painter()
                    .layout_no_wrap(tab_label(*tab).to_owned(), font.clone(), Color32::WHITE)
                    .size()
                    .x
                    + 2.0 * padding
            })
            .collect()
    };
    let total = |w: &[f32]| w.iter().sum::<f32>() + spacing * (w.len() as f32 - 1.0);
    let body_widths = widths(&body);
    let (font, natural) = if total(&body_widths) <= available {
        (body, body_widths)
    } else {
        let caption_widths = widths(&caption);
        (caption, caption_widths)
    };
    let wraps = total(&natural) > available;
    let tab_h = PropertiesTab::ALL
        .iter()
        .map(|tab| {
            ui.painter()
                .layout_no_wrap(tab_label(*tab).to_owned(), font.clone(), Color32::WHITE)
                .size()
                .y
                + 6.0
        })
        .fold(24.0_f32, f32::max);
    // Always reserve room for the collapse button at the right end of the first row;
    // wrapped tabs stay in the width left of it.
    let row_avail = available;
    // Share the spare width out evenly, so the row fills the space left of the button.
    let spare = ((row_avail - total(&natural)) / natural.len() as f32).max(0.0);
    let draw_tabs = |editor: &mut crate::Editor, ui: &mut Ui| {
        ui.with_layout(crate::i18n::row_layout().with_main_wrap(true), |ui| {
            ui.spacing_mut().item_spacing = vec2(spacing, 2.0);
            ui.spacing_mut().button_padding.x = padding;
            for (tab, width) in PropertiesTab::ALL.into_iter().zip(&natural) {
                let active = editor.ui.properties_tab == tab;
                let name = tab_label(tab);
                let text = RichText::new(name).font(font.clone());
                let resp = ui
                    .add_sized(
                        [*width + spare, tab_h],
                        egui::Button::selectable(active, text),
                    )
                    .on_hover_text(craft_i18n::fmt(tl!("Properties › {tab}"), &[("tab", name)]));
                if resp.clicked() && !active {
                    editor.flush_panel_edits();
                    editor.ui.properties_tab = tab;
                    editor.ui.panels.hint = None;
                }
            }
        });
    };
    ui.horizontal(|ui| {
        let align = if wraps {
            egui::Align::Min
        } else {
            egui::Align::Center
        };
        let trailing = if crate::i18n::is_rtl() {
            egui::Layout::left_to_right(align)
        } else {
            egui::Layout::right_to_left(align)
        };
        let leading = if crate::i18n::is_rtl() {
            egui::Layout::right_to_left(egui::Align::Min)
        } else {
            egui::Layout::left_to_right(egui::Align::Min)
        };
        ui.with_layout(trailing, |ui| {
            if crate::widgets::icon_button(
                ui,
                crate::i18n::mirror_icon(coursecraft_render::Icon::CaretRight),
                tl!("Collapse Properties panel"),
            )
            .clicked()
            {
                crate::dock::set_edge_collapsed(editor, crate::dock::CollapseEdge::Right, true);
            }
            if wraps {
                ui.allocate_ui_with_layout(
                    vec2(available, tab_h),
                    leading.with_main_wrap(true),
                    |ui| draw_tabs(editor, ui),
                );
            } else {
                draw_tabs(editor, ui);
            }
        });
    });
}

/// Local edit buffers for the properties panel.
///
/// Buffers are reset whenever the selection or `session.revision` changes,
/// ensuring that undo/redo immediately updates the fields.
/// One cue's inspector edit buffers.
#[derive(Debug, Clone, PartialEq)]
pub struct CueEdit {
    pub name: String,
    pub at_ms: f64,
    pub pause: bool,
}

/// Last non-transparent fill (and optional fill style) remembered when the
/// Fill checkbox is unticked so re-ticking restores it.
#[derive(Debug, Clone, PartialEq)]
pub struct RememberedFill {
    pub color: String,
    pub fill_style: Option<coursecraft_course::FillStyle>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PendingColorDraftCommit {
    pub salt: &'static str,
    pub source: egui::Id,
    pub widget_id: egui::Id,
    pub pass: u64,
    pub cmd: &'static str,
    pub params: Json,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PropertiesState {
    pub last_synced_revision: u64,
    pub last_synced_selection: crate::Selection,
    pub last_synced_editing_state: Option<String>,
    pub last_synced_language: Option<String>,
    pub extra_cache_key: (u64, String, String, String, String),
    /// The canvas language the extra's buffers were filled in.
    pub extra_language: Option<String>,
    pub extra_name: String,
    pub extra_text: String,
    pub extra_alt: String,
    pub extra_x: f32,
    pub extra_y: f32,
    pub extra_w: f32,
    pub extra_h: f32,
    pub extra_rotation: f32,
    pub extra_opacity: f32,

    // Tracked rects for test interaction
    pub frame_x_rect: Option<Rect>,
    pub btn_label_rect: Option<Rect>,
    pub color_rect: Option<Rect>,
    pub slide_title_rect: Option<Rect>,
    pub slide_title_from_slide_rect: Option<Rect>,

    // Object fields
    pub name: String,
    pub frame_x: f32,
    pub frame_y: f32,
    pub frame_w: f32,
    pub frame_h: f32,
    pub rotation: f32,
    pub rotation_rect: Option<Rect>,
    pub opacity: f32,
    pub opacity_rect: Option<Rect>,
    /// Buffered fill style for a shape or button. `None` is a solid fill.
    pub fill_style: Option<coursecraft_course::FillStyle>,
    /// Keyed by `(slide_id, object_id, optional_state_name)`.
    pub remembered_fills:
        std::collections::HashMap<(String, String, Option<String>), RememberedFill>,
    pub fill_add_stop_rect: Option<Rect>,
    /// Set for one frame when the author asks to choose a picture file for the fill.
    pub pick_picture_fill: bool,
    pub shadow_enabled: bool,
    pub shadow: coursecraft_course::Shadow,
    pub shadow_alpha: u8,
    pub glow_enabled: bool,
    pub glow: coursecraft_course::Glow,
    pub glow_alpha: u8,
    pub drag_enabled: bool,
    pub drag: coursecraft_course::DragSpec,
    pub drag_toggle_rect: Option<Rect>,
    pub start_ms: u32,
    pub until_end: bool,
    pub end_ms: u32,
    pub initial_state: String,

    // Text buffers
    pub text_body: String,
    /// Spell check data for `text_body`, refreshed once per frame by the panel.
    pub spell_words: Vec<coursecraft_spell::Misspelling>,
    pub spell_suggestions: std::collections::BTreeMap<String, Vec<String>>,
    pub spell_add: Vec<String>,
    pub spell_ignore: Vec<String>,
    /// Where the word menu was opened, kept while the popup is open.
    pub spell_menu_pos: Option<egui::Pos2>,
    pub text_size: f32,
    pub text_size_seen: f32,
    /// The unit font sizes are shown in (copied from the preferences each frame).
    pub text_unit: crate::text_units::TextUnit,
    pub text_letter_spacing: f32,
    pub text_letter_spacing_seen: f32,
    pub text_color: String,
    pub text_bold: bool,
    pub text_italic: bool,
    pub text_underline: bool,
    pub text_align: Align,
    pub text_valign: VAlign,
    /// Link dialog state, shared by text and shape text.
    pub link_dialog_open: bool,
    pub link_url: String,
    pub link_slide: String,
    pub link_use_slide: bool,
    /// Last custom line-spacing value entered.
    pub line_spacing_custom: f32,
    pub line_spacing_seen: f32,
    /// The Text panel's Bullet… button asks the editor to open the Bullets and Numbering window.
    pub open_bullets: bool,
    /// Whether the custom line-spacing DragValue inside the ComboBox popup was interacted with.
    pub line_spacing_editing: bool,
    /// Space before and after the paragraph (Text panel), as typed, and the
    /// value last read from the course.
    pub space_before: f32,
    pub new_tab_stop_pos: f32,
    pub new_tab_stop_kind: coursecraft_course::TabStopKind,
    pub space_before_seen: f32,
    pub space_after: f32,
    pub space_after_seen: f32,
    /// Snapshot of active canvas inline-edit `(slide, object, selection_range, cursor_pos)`.
    pub inline_selection: Option<crate::InlineEditSelection>,
    /// Pending style overrides toggled at a caret (no selection), applied to the next typed chars.
    pub pending_caret_style: Option<PendingCaretStyle>,
    /// The font picker's "Add font…" entry was clicked.
    pub add_font_requested: bool,
    /// Search text for the "On this computer" font list.
    pub system_font_search: String,
    /// Whether we have already asked the app for the installed font list.
    pub system_fonts_list_requested: bool,
    /// Recently chosen font families (newest first).
    pub recent_fonts: Vec<String>,

    // Button buffers
    pub button_label: String,
    pub button_fill: String,

    // Shape buffers
    pub shape_kind: ShapeKind,
    pub shape_fill: String,
    pub shape_outline_enabled: bool,
    pub shape_outline_color: String,
    pub shape_outline_width: f32,
    pub shape_outline_dash: coursecraft_course::DashStyle,
    pub shape_outline_dash_pattern: Option<Vec<f32>>,
    pub shape_outline_dash_length: f32,
    pub shape_outline_gap: f32,
    pub shape_outline_join: coursecraft_course::LineJoin,
    pub shape_outline_extra: OutlineExtra,
    /// Search text in the shape gallery popup.
    pub shape_gallery_query: String,
    /// Icon rects painted by the last open gallery (test hook).
    pub shape_gallery_rects: Vec<(ShapeKind, Rect)>,
    /// Search field rect painted by the last open gallery (test hook).
    pub shape_gallery_search_rect: Option<Rect>,

    // Path buffers
    pub path_outline_color: String,
    pub path_outline_width: f32,
    pub path_outline_dash: coursecraft_course::DashStyle,
    pub path_outline_dash_pattern: Option<Vec<f32>>,
    pub path_outline_dash_length: f32,
    pub path_outline_gap: f32,
    pub path_outline_join: coursecraft_course::LineJoin,
    pub path_outline_extra: OutlineExtra,
    pub path_start_end: coursecraft_course::LineEnd,
    pub path_end_end: coursecraft_course::LineEnd,
    pub path_style: coursecraft_course::PathStyle,
    pub path_closed: bool,
    pub path_fill: String,
    pub path_connector: Option<coursecraft_course::ConnectorStyle>,

    // Image buffers
    pub image_src: String,
    pub image_alt: String,
    /// Hotspot accessible name buffer.
    pub hotspot_label: String,
    /// A `Suggest` click waiting to be sent after the panel finishes drawing.
    pub alt_suggest_request: Option<(String, String)>,

    // Media buffers
    pub media_src: String,
    pub media_autoplay: bool,
    pub media_captions: String,
    /// The rows for captions in further languages.
    pub caption_tracks: caption_tracks::CaptionTrackRows,
    /// What the Narration row asked for, opened after the panel is drawn.
    pub narration_ask: Option<crate::narration_again::NarrationAsk>,
    /// Volume shown in the inspector, in percent (0–100).
    pub media_volume: f32,
    /// Trim start text, as `m:ss.t`.
    pub media_trim_start: String,
    /// Trim end text, as `m:ss.t`; empty means to the end of the file.
    pub media_trim_end: String,
    /// Removed-part edit buffers keyed by sorted cut index: `(start, end)`
    /// as `m:ss.t`, committed exactly like the Trim rows.
    pub media_cut_edits: std::collections::BTreeMap<usize, (String, String)>,
    /// Removed-part row rects by sorted cut index, for headless tests.
    pub media_cut_row_rects: Vec<(usize, Rect)>,
    pub media_volume_rect: Option<Rect>,
    pub media_trim_start_rect: Option<Rect>,
    pub media_trim_end_rect: Option<Rect>,
    /// Video cue edit buffers keyed by cue id.
    pub cue_edits: std::collections::BTreeMap<String, CueEdit>,
    /// Cue row rects for headless tests.
    pub cue_row_rects: Vec<(String, Rect)>,

    // Lottie buffers
    pub lottie_loop: bool,
    pub lottie_autoplay: bool,
    pub lottie_speed: f32,

    // Web object buffers
    pub web_is_url: bool,
    pub web_url: String,
    pub web_path: String,
    pub web_entry: String,

    // Input object buffers
    pub input_variable: String,
    pub input_placeholder: String,
    pub input_multiline: bool,
    pub input_max_chars: u32,
    pub input_min: f64,
    pub input_max: f64,
    pub input_step: f64,
    pub input_orientation: coursecraft_course::Orientation,
    pub input_handle_size: f32,
    pub input_start_angle: f32,
    pub input_end_angle: f32,
    pub input_label: String,
    pub input_options: Vec<coursecraft_course::RadioOption>,
    /// Beside `input_options`, moved and removed with them: the main-language
    /// label of each option whose buffer shows a translation.
    pub input_option_main: Vec<Option<String>>,
    /// `input_placeholder` or `input_label` shows a translation.
    pub input_text_translated: bool,
    /// Inspector rects for headless tests.
    pub input_variable_rect: Option<Rect>,
    pub input_option_rects: Vec<Rect>,

    // Timer and progress meter buffers
    pub timer_duration_ms: u32,
    pub timer_format: TimerFormat,
    pub timer_autostart: bool,
    pub timer_font: String,
    pub timer_duration_rect: Option<Rect>,
    pub meter_style: coursecraft_course::MeterStyle,
    pub meter_show_value: bool,

    // Marker and scrolling panel buffers
    pub marker_title: String,
    pub marker_body: String,
    pub marker_icon: coursecraft_course::MarkerIcon,
    pub marker_color: String,
    pub marker_use_theme_color: bool,
    pub marker_title_rect: Option<Rect>,
    pub marker_icon_rects: Vec<Rect>,
    pub marker_label_width_auto: bool,
    pub marker_label_width: f32,
    pub marker_label_side: Option<coursecraft_course::MarkerLabelSide>,
    marker_width_draft: Option<f32>,
    pub multi_marker: bool,
    pub multi_marker_width: Option<Option<f32>>,
    pub multi_marker_width_auto_mixed: bool,
    pub multi_marker_side: Option<Option<coursecraft_course::MarkerLabelSide>>,
    marker_width_undo_revision: Option<u64>,
    #[cfg(test)]
    pub(crate) marker_width_rect: Option<Rect>,
    pub scroll_content_height: f32,
    pub scroll_bar_visible: bool,
    pub scroll_content_height_rect: Option<Rect>,
    /// The scrolling panel this object belongs to; empty means none.
    pub panel_target: String,
    pub panel_target_rect: Option<Rect>,

    /// What the author is typing in the Chart section.
    pub(super) chart: table_chart::ChartPropDrafts,

    // Table buffers
    pub table_outer_enabled: bool,
    pub table_outer_color: String,
    pub table_outer_width: f32,
    pub table_inner_enabled: bool,
    pub table_inner_color: String,
    pub table_inner_width: f32,
    /// The cell whose fill and text the inspector edits.
    pub table_cell: Option<(usize, usize)>,
    /// The `(slide, object)` the cell buffers above were filled from, so moving
    /// to the same cell coordinate on another table refills them.
    pub table_cell_owner: Option<(String, String)>,
    /// What `text_body` was filled from when it shows a cell's translation.
    pub(crate) table_cell_translation: Option<crate::languages::PropertyTranslation>,
    pub table_cell_fill: String,

    // Accessibility buffers
    pub description: String,
    pub decorative: bool,
    pub focus_order: Option<u32>,

    // Multi-selection buffers
    pub multi_count: usize,
    pub multi_x_rect: Option<Rect>,
    pub multi_x: String,
    pub multi_y: String,
    pub multi_w: String,
    pub multi_h: String,
    pub multi_x_mixed: bool,
    pub multi_y_mixed: bool,
    pub multi_w_mixed: bool,
    pub multi_h_mixed: bool,
    pub multi_text: bool,
    pub multi_text_size: String,
    pub multi_text_size_mixed: bool,
    pub multi_text_color: String,
    pub multi_text_color_mixed: bool,
    pub multi_bold: Option<bool>,
    pub multi_italic: Option<bool>,
    pub multi_underline: Option<bool>,
    pub multi_align: Option<Align>,
    pub multi_font: String,
    pub multi_font_mixed: bool,
    pub multi_fill_allowed: bool,
    pub multi_fill_enabled: Option<bool>,
    pub multi_fill: String,
    pub multi_fill_mixed: bool,
    pub multi_outline_enabled: Option<bool>,
    pub multi_decorative: Option<bool>,

    // Interactive group buffers
    pub group_name: String,
    pub group_description: String,
    pub group_focus_order: Option<u32>,
    pub group_name_rect: Option<Rect>,
    pub group_description_rect: Option<Rect>,

    // Slide buffers (no selection)
    pub slide_title: String,
    pub slide_duration_ms: u32,
    pub slide_background: String,
    pub slide_background_layers: Vec<coursecraft_course::BackgroundLayer>,
    pub slide_notes: String,
    pub slide_revisit: RevisitMode,
    /// Draw count field rect for headless tests.
    pub draw_count_rect: Option<Rect>,

    // Animation buffers
    pub entrance_effect: String,
    /// Options of the entrance effect (direction, shape, …); its id follows `entrance_effect`.
    pub entrance_fx: AnimEffect,
    pub entrance_duration_ms: u32,
    pub entrance_easing: Easing,
    pub entrance_sequence: coursecraft_course::Sequence,
    pub entrance_paragraph_starts_ms: Option<Vec<u32>>,

    pub exit_effect: String,
    /// Options of the exit effect; its id follows `exit_effect`.
    pub exit_fx: AnimEffect,
    pub exit_duration_ms: u32,
    pub exit_easing: Easing,
    pub exit_sequence: coursecraft_course::Sequence,

    // Slide transition buffers
    pub slide_transition_effect: String,
    /// The transition's options, in their entrance-effect form (`TransitionEffect::as_effect`).
    pub slide_transition_fx: AnimEffect,
    pub slide_transition_duration_ms: u32,
    pub pending_color_draft_commit: Option<PendingColorDraftCommit>,
}

impl Default for PropertiesState {
    fn default() -> Self {
        Self {
            last_synced_revision: u64::MAX,
            last_synced_selection: crate::Selection::default(),
            last_synced_editing_state: None,
            last_synced_language: None,
            extra_language: None,
            extra_cache_key: (
                u64::MAX,
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ),
            extra_name: String::new(),
            extra_text: String::new(),
            extra_alt: String::new(),
            extra_x: 0.0,
            extra_y: 0.0,
            extra_w: 100.0,
            extra_h: 100.0,
            extra_rotation: 0.0,
            extra_opacity: 1.0,
            frame_x_rect: None,
            btn_label_rect: None,
            color_rect: None,
            slide_title_rect: None,
            slide_title_from_slide_rect: None,
            name: String::new(),
            frame_x: 0.0,
            frame_y: 0.0,
            frame_w: 100.0,
            frame_h: 100.0,
            rotation: 0.0,
            rotation_rect: None,
            opacity: 1.0,
            opacity_rect: None,
            fill_style: None,
            fill_add_stop_rect: None,
            pick_picture_fill: false,
            shadow_enabled: false,
            shadow: Shadow {
                color: Color("#00000080".into()),
                offset_x: 4.0,
                offset_y: 4.0,
                blur: 8.0,
                inner: false,
                more: Vec::new(),
            },
            shadow_alpha: 0x80,
            glow_enabled: false,
            glow: Glow {
                color: Color("#2F6FEB80".into()),
                size: 8.0,
            },
            glow_alpha: 0x80,
            drag_enabled: false,
            drag: coursecraft_course::DragSpec::default(),
            drag_toggle_rect: None,
            start_ms: 0,
            until_end: true,
            end_ms: 5000,
            initial_state: "normal".into(),
            text_body: String::new(),
            spell_words: Vec::new(),
            spell_suggestions: std::collections::BTreeMap::new(),
            spell_add: Vec::new(),
            spell_ignore: Vec::new(),
            spell_menu_pos: None,
            text_size: 20.0,
            text_size_seen: f32::NAN,
            text_unit: crate::text_units::TextUnit::default(),
            text_letter_spacing: 0.0,
            text_letter_spacing_seen: f32::NAN,
            text_color: "#1F1F1F".into(),
            text_bold: false,
            text_italic: false,
            text_underline: false,
            text_align: Align::Left,
            text_valign: VAlign::Top,
            link_dialog_open: false,
            link_url: String::new(),
            link_slide: String::new(),
            link_use_slide: false,
            line_spacing_custom: 1.0,
            line_spacing_seen: f32::NAN,
            open_bullets: false,
            line_spacing_editing: false,
            space_before: 0.0,
            new_tab_stop_pos: 48.0,
            new_tab_stop_kind: coursecraft_course::TabStopKind::Left,
            space_before_seen: f32::NAN,
            space_after: 0.0,
            space_after_seen: f32::NAN,
            inline_selection: None,
            pending_caret_style: None,
            add_font_requested: false,
            system_font_search: String::new(),
            system_fonts_list_requested: false,
            recent_fonts: Vec::new(),
            button_label: String::new(),
            button_fill: "#2F6FEB".into(),
            shape_kind: ShapeKind::Rectangle,
            shape_fill: "#D0D7DE".into(),
            shape_outline_enabled: false,
            shape_outline_color: "#1F1F1F".into(),
            shape_outline_width: 1.5,
            shape_outline_dash: coursecraft_course::DashStyle::Solid,
            shape_outline_dash_pattern: None,
            shape_outline_dash_length: 3.0,
            shape_outline_gap: 2.0,
            shape_outline_join: coursecraft_course::LineJoin::Miter,
            shape_outline_extra: OutlineExtra::default(),
            shape_gallery_query: String::new(),
            shape_gallery_rects: Vec::new(),
            shape_gallery_search_rect: None,
            path_outline_color: "#1F1F1F".into(),
            path_outline_width: 2.0,
            path_outline_dash: coursecraft_course::DashStyle::Solid,
            path_outline_dash_pattern: None,
            path_outline_dash_length: 3.0,
            path_outline_gap: 2.0,
            path_outline_join: coursecraft_course::LineJoin::Miter,
            path_outline_extra: OutlineExtra::default(),
            path_start_end: coursecraft_course::LineEnd::None,
            path_end_end: coursecraft_course::LineEnd::None,
            path_style: coursecraft_course::PathStyle::Straight,
            path_closed: false,
            path_fill: "#2F6FEB".into(),
            path_connector: None,
            image_src: String::new(),
            image_alt: String::new(),
            hotspot_label: String::new(),
            alt_suggest_request: None,
            media_src: String::new(),
            web_is_url: true,
            web_url: String::new(),
            web_path: String::new(),
            web_entry: coursecraft_course::WEB_DEFAULT_ENTRY.to_owned(),
            timer_duration_ms: coursecraft_course::DEFAULT_TIMER_DURATION_MS,
            timer_format: TimerFormat::MmSs,
            timer_autostart: true,
            timer_font: "Inter".to_owned(),
            timer_duration_rect: None,
            meter_style: coursecraft_course::MeterStyle::Bar,
            meter_show_value: false,
            input_variable: String::new(),
            input_placeholder: String::new(),
            input_multiline: false,
            input_max_chars: 0,
            input_min: 0.0,
            input_max: 100.0,
            input_step: 0.0,
            input_orientation: coursecraft_course::Orientation::Horizontal,
            input_handle_size: coursecraft_course::DEFAULT_SLIDER_HANDLE_SIZE,
            input_start_angle: -135.0,
            input_end_angle: 135.0,
            input_label: String::new(),
            input_options: Vec::new(),
            input_option_main: Vec::new(),
            input_text_translated: false,
            input_variable_rect: None,
            input_option_rects: Vec::new(),
            marker_title: String::new(),
            marker_body: String::new(),
            marker_icon: coursecraft_course::MarkerIcon::Info,
            marker_color: "#2F6FEB".to_owned(),
            marker_use_theme_color: true,
            marker_title_rect: None,
            marker_icon_rects: Vec::new(),
            marker_label_width_auto: true,
            marker_label_width: 360.0,
            marker_label_side: None,
            marker_width_draft: None,
            multi_marker: false,
            multi_marker_width: None,
            multi_marker_width_auto_mixed: false,
            multi_marker_side: None,
            marker_width_undo_revision: None,
            #[cfg(test)]
            marker_width_rect: None,
            scroll_content_height: 0.0,
            scroll_bar_visible: true,
            scroll_content_height_rect: None,
            panel_target: String::new(),
            panel_target_rect: None,
            media_autoplay: false,
            media_captions: String::new(),
            caption_tracks: caption_tracks::CaptionTrackRows::default(),
            narration_ask: None,
            media_volume: 100.0,
            media_trim_start: format_clip_time(0),
            media_trim_end: String::new(),
            media_cut_edits: std::collections::BTreeMap::new(),
            media_cut_row_rects: Vec::new(),
            media_volume_rect: None,
            media_trim_start_rect: None,
            media_trim_end_rect: None,
            cue_edits: std::collections::BTreeMap::new(),
            cue_row_rects: Vec::new(),
            lottie_loop: true,
            lottie_autoplay: true,
            lottie_speed: 1.0,
            table_outer_enabled: true,
            table_outer_color: "#1F1F1F".into(),
            table_outer_width: 1.0,
            table_inner_enabled: true,
            table_inner_color: "#1F1F1F".into(),
            table_inner_width: 1.0,
            table_cell: None,
            table_cell_owner: None,
            table_cell_translation: None,
            chart: table_chart::ChartPropDrafts::default(),
            table_cell_fill: "#FFFFFF".into(),
            description: String::new(),
            decorative: false,
            focus_order: None,
            multi_count: 0,
            multi_x_rect: None,
            multi_x: String::new(),
            multi_y: String::new(),
            multi_w: String::new(),
            multi_h: String::new(),
            multi_x_mixed: false,
            multi_y_mixed: false,
            multi_w_mixed: false,
            multi_h_mixed: false,
            multi_text: false,
            multi_text_size: String::new(),
            multi_text_size_mixed: false,
            multi_text_color: String::new(),
            multi_text_color_mixed: false,
            multi_bold: None,
            multi_italic: None,
            multi_underline: None,
            multi_align: None,
            multi_font: String::new(),
            multi_font_mixed: false,
            multi_fill_allowed: false,
            multi_fill_enabled: None,
            multi_fill: String::new(),
            multi_fill_mixed: false,
            multi_outline_enabled: None,
            multi_decorative: None,
            group_name: String::new(),
            group_description: String::new(),
            group_focus_order: None,
            group_name_rect: None,
            group_description_rect: None,
            slide_title: String::new(),
            slide_duration_ms: 5000,
            slide_background: "#FFFFFF".into(),
            slide_background_layers: Vec::new(),
            slide_notes: String::new(),
            slide_revisit: RevisitMode::Auto,
            draw_count_rect: None,
            entrance_effect: "none".into(),
            entrance_fx: AnimEffect::default(),
            entrance_duration_ms: 500,
            entrance_easing: Easing::EaseOut,
            entrance_sequence: coursecraft_course::Sequence::AsOne,
            entrance_paragraph_starts_ms: None,
            exit_effect: "none".into(),
            exit_fx: AnimEffect::default(),
            exit_duration_ms: 500,
            exit_easing: Easing::EaseOut,
            exit_sequence: coursecraft_course::Sequence::AsOne,
            slide_transition_effect: "none".into(),
            slide_transition_fx: AnimEffect::default(),
            slide_transition_duration_ms: 500,
            remembered_fills: std::collections::HashMap::new(),
            pending_color_draft_commit: None,
        }
    }
}

impl PropertiesState {
    /// Load the removed-part rows from the object's removed parts as
    /// they take effect inside the trim window (the order
    /// `media.set_cut` indexes). The file length is not known here, so
    /// the map is built without it; cuts inside the file agree either
    /// way.
    fn sync_media_cut_edits(
        &mut self,
        cuts: &[coursecraft_course::MediaCut],
        trim: Option<coursecraft_course::Trim>,
    ) {
        let visible = ClipMap::new(trim, cuts, None).removed_parts().to_vec();
        self.media_cut_edits = visible
            .iter()
            .enumerate()
            .map(|(i, cut)| {
                (
                    i,
                    (format_clip_time(cut.start_ms), format_clip_time(cut.end_ms)),
                )
            })
            .collect();
    }

    /// Load the outline rows' fields from the effective outline of a shape or a button.
    fn sync_outline_fields(&mut self, eff_outline: Option<&coursecraft_course::Outline>) {
        self.shape_outline_enabled = eff_outline.is_some();
        if let Some(outline) = eff_outline {
            self.shape_outline_color = outline.color.0.clone();
            self.shape_outline_width = outline.width;
            sync_dash_fields(
                outline,
                &mut self.shape_outline_dash,
                &mut self.shape_outline_dash_pattern,
                &mut self.shape_outline_dash_length,
                &mut self.shape_outline_gap,
            );
            self.shape_outline_join = outline.join;
            self.shape_outline_extra = OutlineExtra::of(outline);
        } else {
            self.shape_outline_color = "#1F1F1F".into();
            self.shape_outline_width = 1.5;
            self.shape_outline_dash = coursecraft_course::DashStyle::Solid;
            self.shape_outline_dash_pattern = None;
            self.shape_outline_dash_length = 3.0;
            self.shape_outline_gap = 2.0;
            self.shape_outline_join = coursecraft_course::LineJoin::Miter;
            self.shape_outline_extra = OutlineExtra::default();
        }
    }

    pub fn remember_fill(
        &mut self,
        slide_id: &str,
        object_id: &str,
        state_name: Option<&str>,
        color: &str,
        fill_style: Option<coursecraft_course::FillStyle>,
    ) {
        let trimmed = color.trim();
        if !trimmed.is_empty() && trimmed != "#00000000" {
            self.remembered_fills.insert(
                (
                    slide_id.to_owned(),
                    object_id.to_owned(),
                    state_name.map(str::to_owned),
                ),
                RememberedFill {
                    color: trimmed.to_owned(),
                    fill_style,
                },
            );
        }
    }

    pub fn restore_fill(
        &self,
        slide_id: &str,
        object_id: &str,
        state_name: Option<&str>,
        candidate: &str,
        default_color: &str,
    ) -> (String, Option<coursecraft_course::FillStyle>) {
        if let Some(rem) = self.remembered_fills.get(&(
            slide_id.to_owned(),
            object_id.to_owned(),
            state_name.map(str::to_owned),
        )) && !rem.color.is_empty()
            && rem.color != "#00000000"
        {
            return (rem.color.clone(), rem.fill_style.clone());
        }
        let trimmed = candidate.trim();
        if !trimmed.is_empty() && trimmed != "#00000000" {
            return (trimmed.to_owned(), None);
        }
        (default_color.to_owned(), None)
    }

    /// Re-sync edit buffers with current course data if selection or revision changed.
    fn sync_object_visual_fields(
        &mut self,
        obj: &coursecraft_course::Object,
        edit_state: Option<&coursecraft_course::StateDef>,
    ) {
        self.rotation = coursecraft_course::normalize_rotation(
            edit_state.and_then(|s| s.rotation).unwrap_or(obj.rotation),
        );
        self.opacity = coursecraft_course::clamp_opacity(
            edit_state.and_then(|s| s.opacity).unwrap_or(obj.opacity),
        );
        let resolved_shadow = match edit_state {
            Some(s) if s.clear_shadow => None,
            Some(s) if s.shadow.is_some() => s.shadow.as_ref(),
            _ => obj.shadow.as_ref(),
        };
        self.shadow_enabled = resolved_shadow.is_some();
        if let Some(shadow) = resolved_shadow {
            self.shadow = shadow.clone();
        } else {
            // Turning the shadow on starts from one plain drop shadow, not from the inner or
            // further shadows of the object shown before.
            self.shadow.inner = false;
            self.shadow.more.clear();
        }
        self.shadow_alpha = parse_color(&self.shadow.color).map_or(255, |c| c.a());
        let resolved_glow = match edit_state {
            Some(s) if s.clear_glow => None,
            Some(s) if s.glow.is_some() => s.glow.as_ref(),
            _ => obj.glow.as_ref(),
        };
        self.glow_enabled = resolved_glow.is_some();
        if let Some(glow) = resolved_glow {
            self.glow = glow.clone();
        }
        self.glow_alpha = parse_color(&self.glow.color).map_or(255, |c| c.a());
        let base_fill_style = match &obj.kind {
            ObjectKind::Shape { fill_style, .. } | ObjectKind::Button { fill_style, .. } => {
                fill_style.clone()
            }
            _ => None,
        };
        self.fill_style = match edit_state {
            Some(s) if s.clear_fill_style => None,
            Some(s) if s.fill_style.is_some() => s.fill_style.clone(),
            Some(s) if s.fill.is_some() => None,
            _ => base_fill_style,
        };
    }

    pub fn sync(
        &mut self,
        course: &Course,
        selection: &crate::Selection,
        revision: u64,
        editing_state: Option<&crate::StateEditSession>,
    ) {
        self.sync_with_language(course, selection, revision, editing_state, None);
    }

    pub(crate) fn sync_with_language(
        &mut self,
        course: &Course,
        selection: &crate::Selection,
        revision: u64,
        editing_state: Option<&crate::StateEditSession>,
        lang: Option<crate::languages::PropertyLanguage<'_>>,
    ) {
        let active_state_name = editing_state
            .filter(|s| {
                s.is_custom()
                    && s.slide_id == selection.slide
                    && selection.object.as_deref() == Some(s.object_id.as_str())
            })
            .map(|s| s.state_name.clone());
        let lang_tag = lang.map(|l| l.tag.to_owned());
        if self.last_synced_revision == revision
            && &self.last_synced_selection == selection
            && self.last_synced_editing_state == active_state_name
            && self.last_synced_language == lang_tag
        {
            return;
        }
        if &self.last_synced_selection != selection {
            self.marker_width_undo_revision = None;
        }
        // The table's Text box reads the course again after any change to it.
        self.table_cell_translation = None;
        self.last_synced_revision = revision;
        self.marker_width_draft = None;
        self.last_synced_selection = selection.clone();
        self.last_synced_editing_state = active_state_name.clone();
        self.last_synced_language = lang_tag;
        self.input_text_translated = false;

        let Some(slide) = course.slide(&selection.slide) else {
            return;
        };

        self.sync_slide_fields(course, slide, selection, lang);

        if let Some(ref obj_id) = selection.object
            && let Some((obj, _)) = slide.object(obj_id)
        {
            let edit_state = active_state_name
                .as_deref()
                .and_then(|name| obj.states.iter().find(|s| s.name == name));
            self.sync_object_visual_fields(obj, edit_state);
            self.name = obj.name.clone();
            let eff_frame = active_state_name
                .as_deref()
                .map_or(obj.frame, |name| obj.resolved_frame(name));
            self.frame_x = eff_frame.x;
            self.frame_y = eff_frame.y;
            self.frame_w = eff_frame.w;
            self.frame_h = eff_frame.h;
            self.drag_enabled = obj.drag.is_some();
            self.drag_toggle_rect = None;
            if let Some(drag) = &obj.drag {
                self.drag = drag.clone();
            } else {
                self.drag = coursecraft_course::DragSpec::default();
            }
            self.start_ms = obj.timing.start_ms;
            self.until_end = obj.timing.end_ms.is_none();
            self.end_ms = obj.timing.end_ms.unwrap_or(slide.duration_ms);
            self.initial_state = obj.initial_state.clone();
            self.description = match edit_state {
                Some(state) => state.description.clone().unwrap_or_default(),
                None => obj.description.clone().unwrap_or_default(),
            };
            self.decorative = obj.decorative;
            self.focus_order = obj.focus_order;

            if !selection.is_multi() {
                if let Some(ref a) = obj.entrance {
                    self.entrance_effect = a.effect.id.clone();
                    self.entrance_fx = a.effect.clone();
                    self.entrance_duration_ms = a.duration_ms;
                    self.entrance_easing = a.easing;
                    self.entrance_sequence = a.sequence;
                    self.entrance_paragraph_starts_ms = a.paragraph_starts_ms.clone();
                } else {
                    self.entrance_effect = "none".to_owned();
                    self.entrance_fx = AnimEffect::default();
                    self.entrance_duration_ms = 500;
                    self.entrance_easing = Easing::EaseOut;
                    self.entrance_sequence = coursecraft_course::Sequence::AsOne;
                    self.entrance_paragraph_starts_ms = None;
                }

                if let Some(ref a) = obj.exit {
                    self.exit_effect = a.effect.id.clone();
                    self.exit_fx = a.effect.clone();
                    self.exit_duration_ms = a.duration_ms;
                    self.exit_easing = a.easing;
                    self.exit_sequence = a.sequence;
                } else {
                    self.exit_effect = "none".to_owned();
                    self.exit_fx = AnimEffect::default();
                    self.exit_duration_ms = 500;
                    self.exit_easing = Easing::EaseOut;
                    self.exit_sequence = coursecraft_course::Sequence::AsOne;
                }
            }

            match &obj.kind {
                ObjectKind::Text { text, style, .. } => {
                    let state_text = edit_state.and_then(crate::states::state_plain_text);
                    let eff_text = state_text.as_deref().unwrap_or(text.as_str());
                    let mut eff_style = edit_state
                        .and_then(|s| s.text_style.as_ref())
                        .unwrap_or(style)
                        .clone();
                    if let Some(s) = edit_state
                        && s.text_style.is_none()
                        && let Some(c) = &s.fill
                    {
                        eff_style.color = c.clone();
                    }
                    self.text_body = eff_text.to_owned();
                    self.text_size = eff_style.size;
                    self.text_color = eff_style.color.0.clone();
                    self.text_bold = eff_style.bold;
                    self.text_italic = eff_style.italic;
                    self.text_underline = eff_style.underline;
                    self.text_align = eff_style.align;
                    self.text_valign = eff_style.valign;
                }
                ObjectKind::Button {
                    label,
                    fill,
                    outline,
                    ..
                } => {
                    self.button_label = edit_state
                        .and_then(crate::states::state_plain_text)
                        .unwrap_or_else(|| label.clone());
                    self.text_body = self.button_label.clone();
                    self.button_fill = edit_state
                        .and_then(|s| s.fill.as_ref())
                        .unwrap_or(fill)
                        .0
                        .clone();
                    let eff_outline = match edit_state {
                        Some(s) if s.clear_outline => None,
                        Some(s) if s.outline.is_some() => s.outline.as_ref(),
                        _ => outline.as_ref(),
                    };
                    self.sync_outline_fields(eff_outline);
                }
                ObjectKind::Shape {
                    shape,
                    fill,
                    outline,
                    text,
                    ..
                } => {
                    self.shape_kind = *shape;
                    let eff_fill = edit_state.and_then(|s| s.fill.as_ref()).unwrap_or(fill);
                    self.shape_fill = eff_fill.0.clone();
                    let eff_outline = match edit_state {
                        Some(s) if s.clear_outline => None,
                        Some(s) if s.outline.is_some() => s.outline.as_ref(),
                        _ => outline.as_ref(),
                    };
                    self.sync_outline_fields(eff_outline);
                    let base_style = text.as_ref().map(|t| t.style.clone()).unwrap_or_else(|| {
                        default_shape_text_style_for_default(
                            course.editor.default_shape.as_ref(),
                            eff_fill,
                        )
                        .0
                    });
                    let eff_style = edit_state
                        .and_then(|s| s.text_style.as_ref())
                        .unwrap_or(&base_style);
                    self.text_body = edit_state
                        .and_then(crate::states::state_plain_text)
                        .or_else(|| text.as_ref().map(|t| t.text.clone()))
                        .unwrap_or_default();
                    self.text_size = eff_style.size;
                    self.text_color = eff_style.color.0.clone();
                    self.text_bold = eff_style.bold;
                    self.text_italic = eff_style.italic;
                    self.text_underline = eff_style.underline;
                    self.text_align = eff_style.align;
                    self.text_valign = eff_style.valign;
                }
                ObjectKind::Path { path } => {
                    let eff_outline = edit_state
                        .and_then(|s| s.outline.as_ref())
                        .unwrap_or(&path.outline);
                    self.path_outline_color = eff_outline.color.0.clone();
                    self.path_outline_width = eff_outline.width;
                    sync_dash_fields(
                        eff_outline,
                        &mut self.path_outline_dash,
                        &mut self.path_outline_dash_pattern,
                        &mut self.path_outline_dash_length,
                        &mut self.path_outline_gap,
                    );
                    self.path_outline_join = eff_outline.join;
                    self.path_outline_extra = OutlineExtra::of(eff_outline);
                    self.path_start_end = path.start_end;
                    self.path_end_end = path.end_end;
                    self.path_style = path.style;
                    self.path_closed = path.closed;
                    self.path_fill = edit_state
                        .and_then(|s| s.fill.as_ref())
                        .or(path.fill.as_ref())
                        .map_or_else(|| "#2F6FEB".into(), |fill| fill.0.clone());
                    self.path_connector = path.connector;
                }
                // The icon section reads the object directly (`crate::icon_ui`).
                ObjectKind::Icon { .. } => {}
                // The spotlight inspector section arrives with its editor UI.
                ObjectKind::Spotlight { .. } => {}
                // The hotspot inspector section arrives in s3.
                ObjectKind::Hotspot { label, .. } => {
                    self.hotspot_label = label.clone();
                }
                ObjectKind::Image {
                    src, alt, outline, ..
                } => {
                    self.image_src = edit_state
                        .and_then(|s| s.src.clone())
                        .unwrap_or_else(|| src.clone());
                    self.image_alt = alt.clone();
                    let eff_outline = match edit_state {
                        Some(s) if s.clear_outline => None,
                        Some(s) if s.outline.is_some() => s.outline.as_ref(),
                        _ => outline.as_ref(),
                    };
                    self.sync_outline_fields(eff_outline);
                }
                ObjectKind::Audio {
                    src,
                    autoplay,
                    captions,
                    volume,
                    trim,
                    cuts,
                    ..
                } => {
                    self.media_src = src.clone();
                    self.media_autoplay = *autoplay;
                    self.media_captions = captions.clone().unwrap_or_default();
                    self.media_volume = *volume * 100.0;
                    self.media_trim_start =
                        format_clip_time(trim.as_ref().map_or(0, |trim| trim.start_ms));
                    self.media_trim_end = trim
                        .as_ref()
                        .and_then(|trim| trim.end_ms)
                        .map(format_clip_time)
                        .unwrap_or_default();
                    self.sync_media_cut_edits(cuts, *trim);
                }
                ObjectKind::Video {
                    src,
                    autoplay,
                    captions,
                    cues,
                    volume,
                    trim,
                    cuts,
                    ..
                } => {
                    self.media_src = src.clone();
                    self.media_autoplay = *autoplay;
                    self.media_captions = captions.clone().unwrap_or_default();
                    self.media_volume = *volume * 100.0;
                    self.media_trim_start =
                        format_clip_time(trim.as_ref().map_or(0, |trim| trim.start_ms));
                    self.media_trim_end = trim
                        .as_ref()
                        .and_then(|trim| trim.end_ms)
                        .map(format_clip_time)
                        .unwrap_or_default();
                    self.sync_media_cut_edits(cuts, *trim);
                    for cue in cues {
                        self.cue_edits.insert(
                            cue.id.clone(),
                            CueEdit {
                                name: cue.name.clone(),
                                at_ms: cue.at_ms,
                                pause: cue.pause,
                            },
                        );
                    }
                }
                ObjectKind::Lottie {
                    src,
                    loop_playback,
                    autoplay,
                    speed,
                } => {
                    self.media_src = src.clone();
                    self.lottie_loop = *loop_playback;
                    self.lottie_autoplay = *autoplay;
                    self.lottie_speed = *speed;
                }
                ObjectKind::Web { source, .. } => match source {
                    coursecraft_course::WebSource::Url { url } => {
                        self.web_is_url = true;
                        self.web_url = url.clone();
                    }
                    coursecraft_course::WebSource::Folder { path, entry } => {
                        self.web_is_url = false;
                        self.web_path = path.clone();
                        self.web_entry = entry.clone();
                    }
                },
                ObjectKind::TextEntry {
                    variable,
                    placeholder,
                    multiline,
                    max_chars,
                } => {
                    self.input_variable = variable.clone();
                    self.input_placeholder = placeholder.clone();
                    self.input_multiline = *multiline;
                    self.input_max_chars = *max_chars;
                }
                ObjectKind::Slider {
                    variable,
                    min,
                    max,
                    step,
                    orientation,
                    handle_size,
                } => {
                    self.input_variable = variable.clone();
                    self.input_min = *min;
                    self.input_max = *max;
                    self.input_step = *step;
                    self.input_orientation = *orientation;
                    self.input_handle_size =
                        coursecraft_course::effective_slider_handle_size(*handle_size);
                }
                ObjectKind::Dial {
                    variable,
                    min,
                    max,
                    step,
                    start_angle,
                    end_angle,
                } => {
                    self.input_variable = variable.clone();
                    self.input_min = *min;
                    self.input_max = *max;
                    self.input_step = *step;
                    self.input_start_angle = *start_angle;
                    self.input_end_angle = *end_angle;
                }
                ObjectKind::Checkbox { variable, label } => {
                    self.input_variable = variable.clone();
                    self.input_label = label.clone();
                }
                ObjectKind::RadioGroup { variable, options } => {
                    self.input_variable = variable.clone();
                    self.input_options = options.clone();
                    self.input_option_main = vec![None; options.len()];
                }
                ObjectKind::Timer {
                    duration_ms,
                    format,
                    autostart,
                    style,
                } => {
                    self.timer_duration_ms = *duration_ms;
                    self.timer_format = *format;
                    self.timer_autostart = *autostart;
                    self.timer_font = style.font.clone();
                    self.text_size = style.size;
                    self.text_color = style.color.0.clone();
                    self.text_bold = style.bold;
                    self.text_italic = style.italic;
                    self.text_underline = style.underline;
                    self.text_align = style.align;
                    self.text_valign = style.valign;
                }
                ObjectKind::ProgressMeter {
                    variable,
                    min,
                    max,
                    style,
                    show_value,
                } => {
                    self.input_variable = variable.clone();
                    self.input_min = *min;
                    self.input_max = *max;
                    self.meter_style = *style;
                    self.meter_show_value = *show_value;
                }
                ObjectKind::Marker {
                    title,
                    body,
                    icon,
                    color,
                    label_width,
                    label_side,
                    ..
                } => {
                    self.marker_label_width_auto = label_width.is_none();
                    self.marker_label_width = label_width.unwrap_or(360.0);
                    self.marker_label_side = *label_side;
                    self.marker_title = title.clone();
                    self.marker_body = body.clone();
                    self.marker_icon = *icon;
                    self.marker_use_theme_color = color.is_none();
                    self.marker_color = color
                        .as_ref()
                        .map_or_else(|| "#2F6FEB".to_owned(), |color| color.0.clone());
                }
                ObjectKind::ScrollPanel {
                    content_height,
                    bar,
                } => {
                    self.scroll_content_height = *content_height;
                    self.scroll_bar_visible = *bar == coursecraft_course::ScrollBar::Visible;
                }
                ObjectKind::Table { borders, .. } => {
                    self.table_outer_enabled = borders.outer.is_some();
                    self.table_inner_enabled = borders.inner.is_some();
                    if let Some(outer) = &borders.outer {
                        self.table_outer_color = outer.color.0.clone();
                        self.table_outer_width = outer.width;
                    }
                    if let Some(inner) = &borders.inner {
                        self.table_inner_color = inner.color.0.clone();
                        self.table_inner_width = inner.width;
                    }
                }
                ObjectKind::Chart { .. } => {}
            }
            if let Some(l) = lang {
                self.sync_language_overlay(&slide.id, obj, edit_state, l);
            }
            self.panel_target = obj.panel.clone().unwrap_or_default();
        }
    }

    fn sync_slide_fields(
        &mut self,
        course: &Course,
        slide: &coursecraft_course::Slide,
        selection: &crate::Selection,
        lang: Option<crate::languages::PropertyLanguage<'_>>,
    ) {
        self.slide_title = slide.title.clone();
        self.slide_duration_ms = slide.duration_ms;
        self.slide_background = course.slide_background(slide).0.clone();
        self.slide_background_layers = slide.background_layers.clone();
        self.slide_notes = slide.notes.clone();
        self.slide_revisit = slide.revisit;
        if let Some(l) = lang {
            if course.master(&slide.id).is_none() {
                crate::languages::PropertyLanguage::sync_field(
                    l.slide(&slide.id, "title", coursecraft_course::LanguagePart::Player),
                    &mut self.slide_title,
                );
            }
            crate::languages::PropertyLanguage::sync_field(
                l.slide(
                    &slide.id,
                    "notes",
                    coursecraft_course::LanguagePart::Captions,
                ),
                &mut self.slide_notes,
            );
        }

        if let Some(ref t) = slide.transition {
            self.slide_transition_effect = t.effect.id().to_owned();
            self.slide_transition_fx = t.effect.as_effect().unwrap_or_default();
            self.slide_transition_duration_ms = t.duration_ms;
        } else {
            self.slide_transition_effect = "none".to_owned();
            self.slide_transition_fx = AnimEffect::default();
            self.slide_transition_duration_ms = 500;
        }

        if selection.is_multi() {
            self.sync_multi(course, slide, selection);
        }

        self.cue_edits.clear();
        self.cue_row_rects.clear();
        self.media_cut_edits.clear();
        self.media_cut_row_rects.clear();
        self.text_size_seen = f32::NAN;
        self.text_letter_spacing_seen = f32::NAN;
        self.line_spacing_seen = f32::NAN;
        self.space_before_seen = f32::NAN;
        self.space_after_seen = f32::NAN;
    }

    fn sync_language_overlay(
        &mut self,
        slide_id: &str,
        obj: &coursecraft_course::Object,
        edit_state: Option<&coursecraft_course::StateDef>,
        l: crate::languages::PropertyLanguage<'_>,
    ) {
        let desc_field = match edit_state {
            Some(state) => format!("state/{}/description", state.name),
            None => "description".to_owned(),
        };
        crate::languages::PropertyLanguage::sync_field(
            l.object(slide_id, &obj.id, &desc_field),
            &mut self.description,
        );
        let text_field = match edit_state {
            Some(state) => format!("state/{}/text", state.name),
            None => "text".to_owned(),
        };
        let label_field = match edit_state {
            Some(state) => format!("state/{}/text", state.name),
            None => "label".to_owned(),
        };
        match &obj.kind {
            ObjectKind::Text { .. } | ObjectKind::Shape { .. } => {
                crate::languages::PropertyLanguage::sync_field(
                    l.object(slide_id, &obj.id, &text_field),
                    &mut self.text_body,
                );
            }
            ObjectKind::Button { .. } => {
                crate::languages::PropertyLanguage::sync_field(
                    l.object(slide_id, &obj.id, &label_field),
                    &mut self.button_label,
                );
                self.text_body = self.button_label.clone();
            }
            ObjectKind::Hotspot { .. } => {
                crate::languages::PropertyLanguage::sync_field(
                    l.object(slide_id, &obj.id, "label"),
                    &mut self.hotspot_label,
                );
            }
            ObjectKind::Image { .. } => {
                crate::languages::PropertyLanguage::sync_field(
                    l.object(slide_id, &obj.id, "alt"),
                    &mut self.image_alt,
                );
            }
            ObjectKind::TextEntry { .. } => {
                let translation = l.object(slide_id, &obj.id, "placeholder");
                self.input_text_translated = translation.is_some();
                crate::languages::PropertyLanguage::sync_field(
                    translation,
                    &mut self.input_placeholder,
                );
            }
            ObjectKind::Checkbox { .. } => {
                let translation = l.object(slide_id, &obj.id, "label");
                self.input_text_translated = translation.is_some();
                crate::languages::PropertyLanguage::sync_field(translation, &mut self.input_label);
            }
            ObjectKind::RadioGroup { .. } => {
                for (index, (option, main)) in self
                    .input_options
                    .iter_mut()
                    .zip(self.input_option_main.iter_mut())
                    .enumerate()
                {
                    let translation =
                        l.object(slide_id, &obj.id, &format!("options/{index}/label"));
                    *main = translation.is_some().then(|| option.label.clone());
                    crate::languages::PropertyLanguage::sync_field(translation, &mut option.label);
                }
            }
            ObjectKind::Marker { .. } => {
                crate::languages::PropertyLanguage::sync_field(
                    l.object(slide_id, &obj.id, "title"),
                    &mut self.marker_title,
                );
                crate::languages::PropertyLanguage::sync_field(
                    l.object(slide_id, &obj.id, "body"),
                    &mut self.marker_body,
                );
            }
            _ => {}
        }
    }

    fn sync_multi(
        &mut self,
        course: &Course,
        slide: &coursecraft_course::Slide,
        selection: &crate::Selection,
    ) {
        let objects: Vec<&coursecraft_course::Object> = selection
            .ids()
            .iter()
            .filter_map(|id| slide.object(id).map(|(object, _)| object))
            .collect();
        self.multi_count = objects.len();
        self.multi_marker = !objects.is_empty()
            && objects
                .iter()
                .all(|object| matches!(object.kind, ObjectKind::Marker { .. }));
        self.multi_marker_width = None;
        self.multi_marker_width_auto_mixed = false;
        self.multi_marker_side = None;
        if self.multi_marker
            && let Some(ObjectKind::Marker {
                label_width,
                label_side,
                ..
            }) = objects.first().map(|object| &object.kind)
        {
            self.multi_marker_width = objects.iter()
                .all(|object| matches!(object.kind, ObjectKind::Marker { label_width: width, .. } if width == *label_width))
                .then_some(*label_width);
            let has_auto = objects.iter().any(|object| {
                matches!(
                    object.kind,
                    ObjectKind::Marker {
                        label_width: None,
                        ..
                    }
                )
            });
            let has_custom = objects.iter().any(|object| {
                matches!(
                    object.kind,
                    ObjectKind::Marker {
                        label_width: Some(_),
                        ..
                    }
                )
            });
            self.multi_marker_width_auto_mixed = has_auto && has_custom;
            self.multi_marker_side = objects.iter()
                .all(|object| matches!(object.kind, ObjectKind::Marker { label_side: side, .. } if side == *label_side))
                .then_some(*label_side);
            self.marker_label_width = self.multi_marker_width.flatten().unwrap_or(360.0);
        }
        if objects.is_empty() {
            return;
        }

        let common_f32 = |get: fn(&coursecraft_course::Object) -> f32| -> (String, bool) {
            let first = get(objects[0]);
            let all_same = objects
                .iter()
                .all(|object| (get(object) - first).abs() < 0.001);
            if all_same {
                (format!("{first}"), false)
            } else {
                (String::new(), true)
            }
        };
        (self.multi_x, self.multi_x_mixed) = common_f32(|object| object.frame.x);
        (self.multi_y, self.multi_y_mixed) = common_f32(|object| object.frame.y);
        (self.multi_w, self.multi_w_mixed) = common_f32(|object| object.frame.w);
        (self.multi_h, self.multi_h_mixed) = common_f32(|object| object.frame.h);
        if let Some(first) = objects.first() {
            self.rotation = coursecraft_course::normalize_rotation(first.rotation);
            self.opacity = coursecraft_course::clamp_opacity(first.opacity);
        }

        let (entrance_src, exit_src) = if let Some(gid) = selection.selected_group_id(course) {
            slide.group(&gid).map_or((None, None), |(group, _)| {
                (group.entrance.as_ref(), group.exit.as_ref())
            })
        } else {
            let same_entrance = objects
                .first()
                .is_some_and(|first| objects.iter().all(|o| o.entrance == first.entrance));
            let same_exit = objects
                .first()
                .is_some_and(|first| objects.iter().all(|o| o.exit == first.exit));
            (
                same_entrance
                    .then(|| objects.first().and_then(|o| o.entrance.as_ref()))
                    .flatten(),
                same_exit
                    .then(|| objects.first().and_then(|o| o.exit.as_ref()))
                    .flatten(),
            )
        };

        if let Some(a) = entrance_src {
            self.entrance_effect = a.effect.id.clone();
            self.entrance_fx = a.effect.clone();
            self.entrance_duration_ms = a.duration_ms;
            self.entrance_easing = a.easing;
            self.entrance_sequence = a.sequence;
            self.entrance_paragraph_starts_ms = a.paragraph_starts_ms.clone();
        } else {
            self.entrance_effect = "none".to_owned();
            self.entrance_fx = AnimEffect::default();
            self.entrance_duration_ms = 500;
            self.entrance_easing = Easing::EaseOut;
            self.entrance_sequence = coursecraft_course::Sequence::AsOne;
            self.entrance_paragraph_starts_ms = None;
        }

        if let Some(a) = exit_src {
            self.exit_effect = a.effect.id.clone();
            self.exit_fx = a.effect.clone();
            self.exit_duration_ms = a.duration_ms;
            self.exit_easing = a.easing;
            self.exit_sequence = a.sequence;
        } else {
            self.exit_effect = "none".to_owned();
            self.exit_fx = AnimEffect::default();
            self.exit_duration_ms = 500;
            self.exit_easing = Easing::EaseOut;
            self.exit_sequence = coursecraft_course::Sequence::AsOne;
        }

        self.multi_text = objects
            .iter()
            .all(|object| matches!(object.kind, ObjectKind::Text { .. }));
        self.multi_text_size = String::new();
        self.multi_text_size_mixed = false;
        self.multi_text_color = String::new();
        self.multi_text_color_mixed = false;
        self.multi_bold = None;
        self.multi_italic = None;
        self.multi_underline = None;
        self.multi_align = None;
        self.multi_font = String::new();
        self.multi_font_mixed = false;
        if self.multi_text {
            // What the characters draw with, not the box's base style: formatting a whole text
            // stores it on its characters.
            let looks: Vec<MultiTextLook> = objects
                .iter()
                .filter_map(|object| MultiTextLook::of(&object.kind))
                .collect();
            if let Some(first) = looks.first() {
                let size = first.size.filter(|size| {
                    looks
                        .iter()
                        .all(|l| l.size.is_some_and(|s| (s - size).abs() < 0.001))
                });
                self.multi_text_size = size.map(|s| format!("{s}")).unwrap_or_default();
                self.multi_text_size_mixed = size.is_none();
                let color = first
                    .color
                    .clone()
                    .filter(|c| looks.iter().all(|l| l.color.as_ref() == Some(c)));
                self.multi_text_color_mixed = color.is_none();
                self.multi_text_color = color.unwrap_or_default();
                let shared = |get: fn(&MultiTextLook) -> Option<bool>| {
                    get(first).filter(|v| looks.iter().all(|l| get(l) == Some(*v)))
                };
                self.multi_bold = shared(|l| l.bold);
                self.multi_italic = shared(|l| l.italic);
                self.multi_underline = shared(|l| l.underline);
                self.multi_align = all_same_align(looks.iter().map(|l| l.align));
                let mut fonts = objects.iter().filter_map(|object| match &object.kind {
                    ObjectKind::Text {
                        text, style, runs, ..
                    } => Some(font_for_range(runs, style, (0, text.chars().count()))),
                    _ => None,
                });
                let first_font = fonts.next().flatten();
                let same_font = first_font.as_deref().filter(|f| {
                    fonts.all(|o| o.as_deref().is_some_and(|of| of.eq_ignore_ascii_case(f)))
                });
                if let Some(font) = same_font {
                    self.multi_font = font.to_owned();
                    self.multi_font_mixed = false;
                } else {
                    self.multi_font = String::new();
                    self.multi_font_mixed = true;
                }
            }
        }

        let all_shapes = objects
            .iter()
            .all(|object| matches!(object.kind, ObjectKind::Shape { .. }));
        let all_buttons = objects
            .iter()
            .all(|object| matches!(object.kind, ObjectKind::Button { .. }));
        self.multi_fill_allowed = all_shapes || all_buttons;
        self.multi_fill_enabled = None;
        self.multi_fill = String::new();
        self.multi_fill_mixed = false;
        self.multi_outline_enabled = None;
        if self.multi_fill_allowed {
            let fills: Vec<&Color> = objects
                .iter()
                .filter_map(|object| match &object.kind {
                    ObjectKind::Shape { fill, .. } | ObjectKind::Button { fill, .. } => Some(fill),
                    _ => None,
                })
                .collect();
            self.multi_fill_enabled = all_same_bool(fills.iter().map(|fill| fill.0 != "#00000000"));
            if let Some(first) = fills.first() {
                let same = fills.iter().all(|fill| *fill == *first);
                self.multi_fill = if same { first.0.clone() } else { String::new() };
                self.multi_fill_mixed = !same;
            }
        }
        if all_shapes {
            self.multi_outline_enabled = all_same_bool(objects.iter().map(|object| {
                matches!(
                    &object.kind,
                    ObjectKind::Shape {
                        outline: Some(_),
                        ..
                    }
                )
            }));
            self.shape_outline_enabled = self.multi_outline_enabled != Some(false);
            if let Some(outline) = objects.iter().find_map(|object| match &object.kind {
                ObjectKind::Shape { outline, .. } => outline.as_ref(),
                _ => None,
            }) {
                self.shape_outline_color = outline.color.0.clone();
                self.shape_outline_width = outline.width;
                sync_dash_fields(
                    outline,
                    &mut self.shape_outline_dash,
                    &mut self.shape_outline_dash_pattern,
                    &mut self.shape_outline_dash_length,
                    &mut self.shape_outline_gap,
                );
                self.shape_outline_join = outline.join;
                self.shape_outline_extra = OutlineExtra::of(outline);
            } else {
                self.shape_outline_color = "#1F1F1F".to_owned();
                self.shape_outline_width = 1.5;
                self.shape_outline_dash = coursecraft_course::DashStyle::Solid;
                self.shape_outline_dash_pattern = None;
                self.shape_outline_dash_length = 3.0;
                self.shape_outline_gap = 2.0;
                self.shape_outline_join = coursecraft_course::LineJoin::Miter;
                self.shape_outline_extra = OutlineExtra::default();
            }
        }

        self.multi_decorative = all_same_bool(objects.iter().map(|object| object.decorative));

        self.group_name.clear();
        self.group_description.clear();
        self.group_focus_order = None;
        self.group_name_rect = None;
        self.group_description_rect = None;
        if let Some(first_group) = objects.first().and_then(|o| o.group.as_deref())
            && objects
                .iter()
                .all(|o| o.group.as_deref() == Some(first_group))
            && let Some((group, _)) = slide.interactive_group(first_group)
        {
            self.group_name = group.name.clone();
            self.group_description = group.description.clone().unwrap_or_default();
            self.group_focus_order = group.focus_order;
        }
    }
}

/// The formatting a whole text box draws with, for the rows of a multiple selection; `None`
/// where its characters differ.
struct MultiTextLook {
    size: Option<f32>,
    color: Option<String>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    align: Align,
}

impl MultiTextLook {
    fn of(kind: &ObjectKind) -> Option<Self> {
        let ObjectKind::Text {
            text, style, runs, ..
        } = kind
        else {
            return None;
        };
        let (bold, italic, underline) = style_tri_for_range(runs, style, (0, text.chars().count()));
        let drawn = || runs.iter().filter(|run| !run.text.is_empty());
        let size = drawn().next().and_then(|r| r.size).unwrap_or(style.size);
        let color = drawn()
            .next()
            .and_then(|r| r.color.as_ref())
            .unwrap_or(&style.color);
        Some(Self {
            size: drawn()
                .all(|r| (r.size.unwrap_or(style.size) - size).abs() < 0.001)
                .then_some(size),
            color: drawn()
                .all(|r| r.color.as_ref().unwrap_or(&style.color) == color)
                .then(|| color.0.clone()),
            bold,
            italic,
            underline,
            align: style.align,
        })
    }
}

fn all_same_bool(values: impl Iterator<Item = bool>) -> Option<bool> {
    let mut iter = values;
    let first = iter.next()?;
    if iter.all(|value| value == first) {
        Some(first)
    } else {
        None
    }
}

fn all_same_align(values: impl Iterator<Item = Align>) -> Option<Align> {
    let mut iter = values;
    let first = iter.next()?;
    if iter.all(|value| value == first) {
        Some(first)
    } else {
        None
    }
}

/// Width kept beside a slider's rail for its value box ("100%").
const SLIDER_VALUE_WIDTH: f32 = 52.0;

/// A slider that fills the rest of an inspector row: the rail shrinks so the
/// value box beside it stays inside the row at the 260 px minimum width.
pub(crate) fn add_inspector_slider(ui: &mut Ui, slider: egui::Slider<'_>) -> Response {
    let rem_w = ui.available_width().max(30.0);
    let gap = ui.spacing().item_spacing.x;
    ui.spacing_mut().slider_width = (rem_w - SLIDER_VALUE_WIDTH - gap).max(20.0);
    crate::widgets::with_slider_rail(ui, |ui| {
        ui.add_sized([rem_w, coursecraft_render::CONTROL_COMPACT], slider)
    })
}

/// A drag value laid out from the left of `size`, like the combos and text fields beside it
/// (`add_sized` would centre its text).
pub(crate) fn add_drag_left(ui: &mut Ui, size: [f32; 2], drag: DragValue<'_>) -> Response {
    ui.allocate_ui_with_layout(
        vec2(size[0], size[1]),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| ui.add(drag),
    )
    .inner
}

/// Standard inspector row layout: fixed 120 pt label column on the left, control filling the
/// remaining width. A label too long for the column is elided with "..." and shows in full on
/// hover. The controls never grow the row: whatever they need beyond the width is cut at the
/// row edge instead of pushing the following rows past the panel's right margin.
pub fn inspector_row<R>(ui: &mut Ui, label: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    inspector_row_inner(ui, label, true, None, add_contents)
}

/// Like [`inspector_row`], for a label that is already translated or is proper data
/// (such as a language's own name or a chart series name) and must not be looked up again.
pub(super) fn inspector_row_literal<R>(
    ui: &mut Ui,
    label: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    inspector_row_inner(ui, label, false, None, add_contents)
}

#[derive(Clone, Copy)]
pub(super) struct StateEditCtx<'a> {
    pub(super) slide_id: &'a str,
    pub(super) object_id: &'a str,
    pub(super) state_name: &'a str,
    pub(super) state: &'a coursecraft_course::StateDef,
}

pub(super) fn patch_state_action(ctx: &StateEditCtx<'_>, patch: Json) -> (&'static str, Json) {
    (
        "object.patch_state",
        serde_json::json!({
            "slide": ctx.slide_id,
            "object": ctx.object_id,
            "name": ctx.state_name,
            "patch": patch,
        }),
    )
}

/// Serialises `kind` to JSON, applies `f` to the resulting object map, and
/// returns the updated value (or `Json::Null` if serialisation fails).
pub(crate) fn patch_object_kind(
    kind: &coursecraft_course::ObjectKind,
    f: impl FnOnce(&mut serde_json::Map<String, Json>),
) -> Json {
    let mut val = serde_json::to_value(kind).unwrap_or(Json::Null);
    if let Some(map) = val.as_object_mut() {
        f(map);
    }
    val
}

/// The text of the edited state: its own values, or the base object's where it has none.
fn state_text_view<'a>(
    ctx: &'a StateEditCtx<'a>,
    base_style: &'a TextStyle,
    base_runs: &'a [coursecraft_course::TextRun],
    base_paragraphs: &'a [coursecraft_course::Paragraph],
    base_text: &'a str,
) -> crate::state_text_route::StateTextView<'a> {
    crate::state_text_route::StateTextView {
        style: ctx.state.text_style.as_ref().unwrap_or(base_style),
        runs: crate::states::effective_state_runs(ctx.state, base_runs),
        paragraphs: ctx.state.paragraphs.as_deref().unwrap_or(base_paragraphs),
        text: match crate::states::state_plain_text(ctx.state) {
            Some(t) => std::borrow::Cow::Owned(t),
            None => std::borrow::Cow::Borrowed(base_text),
        },
    }
}

/// Turns a text command of the inspector into a patch of the edited state (`N84`). Without
/// this the engine would run it on the base object.
pub(super) fn route_text_set_to_state(
    action: (&'static str, Json),
    ctx: &StateEditCtx<'_>,
    view: &crate::state_text_route::StateTextView<'_>,
) -> (&'static str, Json) {
    if action.0 != "text.set" {
        return match crate::state_text_route::patch_for(&action, view) {
            Some(patch) => patch_state_action(ctx, patch),
            None => action,
        };
    }
    let params = action.1;
    let mut patch = serde_json::Map::new();
    for key in ["text", "runs", "paragraphs", "autofit"] {
        if let Some(val) = params.get(key) {
            patch.insert(key.to_owned(), val.clone());
        }
    }
    if let Some(text_val) = params.get("text")
        && params.get("runs").is_none()
    {
        if let Some(new_text) = text_val.as_str()
            && !view.runs.is_empty()
            && !new_text.is_empty()
        {
            let runs_plain: String = view.runs.iter().map(|r| r.text.as_str()).collect();
            let updated_runs = if runs_plain == view.text.as_ref() {
                coursecraft_course::apply_text_edit(&view.runs, &view.text, new_text)
            } else if let Some(first) = view.runs.first() {
                let mut run = first.clone();
                run.text = new_text.to_owned();
                run.link = None;
                vec![run]
            } else {
                Vec::new()
            };
            patch.insert(
                "runs".to_owned(),
                serde_json::to_value(updated_runs).unwrap_or(Json::Null),
            );
        } else if ctx.state.runs.as_deref() != Some(&[]) {
            patch.insert("runs".to_owned(), Json::Null);
        }
    }
    if let Some(style_patch) = params.get("style") {
        let mut merged = serde_json::to_value(view.style).unwrap_or(Json::Null);
        if let (Some(dst), Some(src)) = (merged.as_object_mut(), style_patch.as_object()) {
            for (k, v) in src {
                dst.insert(k.clone(), v.clone());
            }
        }
        patch.insert("text_style".to_owned(), merged);
    }
    patch_state_action(ctx, Json::Object(patch))
}

/// Route a deferred installed-font edit through the same state patch as a course font.
fn route_state_font_requests(
    requests: &mut [crate::EditorRequest],
    route: impl Fn((&'static str, Json)) -> (&'static str, Json),
) {
    for request in requests {
        match request {
            crate::EditorRequest::AddSystemFont {
                family,
                apply: Some((cmd, params)),
            } => {
                if cmd != "text.style_range" {
                    continue;
                }
                let weight = params
                    .get("weight")
                    .and_then(Json::as_f64)
                    .and_then(coursecraft_course::normalize_weight);
                let (routed_cmd, routed) = route(("text.style_range", std::mem::take(params)));
                if let Some(weight) = weight {
                    *request = crate::EditorRequest::AddWeightedSystemFont {
                        family: std::mem::take(family),
                        weight,
                        steps: vec![(routed_cmd.to_owned(), routed)],
                    };
                } else {
                    *cmd = routed_cmd.to_owned();
                    *params = routed;
                }
            }
            crate::EditorRequest::AddWeightedSystemFont { steps, .. } => {
                for (cmd, params) in steps {
                    if cmd == "text.style_range" {
                        let (routed_cmd, routed) =
                            route(("text.style_range", std::mem::take(params)));
                        *cmd = routed_cmd.to_owned();
                        *params = routed;
                    }
                }
            }
            _ => {}
        }
    }
}

struct OverrideIndicator<'a> {
    state_name: &'a str,
    reset_tooltip: String,
    reset_clicked: &'a mut bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn inspector_row_state<R>(
    ui: &mut Ui,
    label: &str,
    state_ctx: Option<&StateEditCtx<'_>>,
    overridden: bool,
    reset_label: &str,
    reset_patch: Json,
    actions: &mut Vec<(&'static str, Json)>,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let mut reset_clicked = false;
    let indicator = state_ctx
        .filter(|_| overridden)
        .map(|ctx| OverrideIndicator {
            state_name: ctx.state_name,
            reset_tooltip: craft_i18n::fmt(
                tl!("Reset {label} to Normal"),
                &[("label", tl!(reset_label))],
            ),
            reset_clicked: &mut reset_clicked,
        });
    let res = inspector_row_inner(ui, label, true, indicator, add_contents);
    if reset_clicked && let Some(ctx) = state_ctx {
        actions.push(patch_state_action(ctx, reset_patch));
    }
    res
}

fn inspector_row_inner<R>(
    ui: &mut Ui,
    label: &str,
    translate_label: bool,
    mut indicator: Option<OverrideIndicator<'_>>,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    use egui::text::{LayoutJob, TextWrapping};
    let p = coursecraft_render::palette(ui.ctx());
    // Keynote style: labels never carry a trailing colon. Every label of the shared Format,
    // Text and Shape Style rows goes through the lookup here (`N109`).
    let trimmed = label.trim_end_matches(':');
    let label = if translate_label {
        match trimmed {
            "Format" => crate::tc!("noun", "Format"),
            "Position" => crate::tc!("object position", "Position"),
            _ => tl!(trimmed),
        }
    } else {
        trimmed
    };
    let row_h = coursecraft_render::CONTROL_COMPACT;
    let total_w = ui.available_width();
    let gap = 6.0;
    let dot_reserve = if indicator.is_some() { 10.0 } else { 0.0 };
    let font_id = FontId::proportional(coursecraft_render::SIZE_BODY);

    // Measure label width: keep LABEL_COL_WIDTH whenever it fits (English stays
    // identical); if a translation is wider, grow the label column up to a cap
    // and then wrap onto additional lines instead of clipping.
    let single_w = if label.is_empty() {
        0.0
    } else {
        ui.painter()
            .layout_no_wrap(label.to_owned(), font_id.clone(), p.text_secondary)
            .size()
            .x
            + dot_reserve
    };
    let max_label_col_w = (total_w * 0.46).clamp(LABEL_COL_WIDTH, 156.0);
    let label_col_w = if single_w > LABEL_COL_WIDTH {
        single_w.min(max_label_col_w)
    } else {
        LABEL_COL_WIDTH
    };
    let text_max_w = (label_col_w - dot_reserve).max(10.0);
    let mut job = LayoutJob::simple(label.to_owned(), font_id, p.text_secondary, text_max_w);
    job.wrap = TextWrapping::wrap_at_width(text_max_w);
    let label_galley = ui.painter().layout_job(job);
    let label_h = if label.is_empty() {
        row_h
    } else {
        label_galley.size().y.max(row_h)
    };

    let reset_reserve = if indicator.is_some() { 34.0 } else { 0.0 };
    let rem_w = (total_w - label_col_w - gap - reset_reserve).max(30.0);
    let rtl = crate::i18n::is_rtl();
    let row_origin = ui.cursor().min;
    let row_max_x = row_origin.x + total_w;

    // Paint the label BEFORE the control so paint order matches previous rows
    // (label first, then control value) for both accessibility and hit-testing.
    let label_min_x = if rtl {
        row_max_x - label_col_w
    } else {
        row_origin.x
    };
    let label_rect = Rect::from_min_size(
        egui::pos2(label_min_x, row_origin.y),
        vec2(label_col_w, label_h),
    );
    if ui.is_rect_visible(label_rect) {
        let label_resp = ui.interact(
            label_rect,
            ui.scope_id()
                .with(("inspector_label", trimmed, row_origin.y.to_bits())),
            Sense::hover(),
        );
        let elided = label_galley.elided;
        let label_y = row_origin.y + (row_h - label_galley.size().y).max(0.0) * 0.5;
        let label_x = if rtl {
            label_rect.max.x - label_galley.size().x
        } else {
            label_rect.min.x
        };
        let pos = egui::pos2(label_x, label_y);
        ui.painter()
            .with_clip_rect(ui.clip_rect().intersect(label_rect))
            .galley(pos, label_galley, p.text_secondary);
        if let Some(ref ind) = indicator {
            let dot_x = if rtl {
                label_rect.left() + 4.0
            } else {
                label_rect.right() - 4.0
            };
            let dot_center = egui::pos2(dot_x, row_origin.y + row_h * 0.5);
            ui.painter().circle_filled(dot_center, 3.0, p.accent);
            label_resp.clone().on_hover_text(craft_i18n::fmt(
                tl!("Overridden in \u{201C}{state}\u{201D}"),
                &[("state", ind.state_name)],
            ));
        } else if elided {
            label_resp.on_hover_text(label);
        }
    }

    // Reserve label space on the reading start (left in LTR, right in RTL), render
    // controls on the reading end so wrapped controls can grow the row height cleanly.
    let control_origin = if rtl {
        egui::pos2(row_origin.x + reset_reserve, row_origin.y)
    } else {
        egui::pos2(row_origin.x + label_col_w + gap, row_origin.y)
    };
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_size(control_origin, vec2(rem_w, row_h)))
            .layout(crate::i18n::row_layout()),
    );
    child.spacing_mut().button_padding = vec2(4.0, 2.0);
    child.spacing_mut().item_spacing.x = 4.0;
    child.spacing_mut().text_edit_width =
        child.spacing().text_edit_width.min((rem_w - 8.0).max(30.0));
    let inner = add_contents(&mut child);
    let control_h = child.min_rect().height().max(row_h);
    let actual_h = label_h.max(control_h).max(row_h);

    let row_rect = Rect::from_min_size(row_origin, vec2(total_w, actual_h));
    ui.advance_cursor_after_rect(row_rect);
    if let Some(ref mut ind) = indicator {
        let reset_x = if rtl {
            row_rect.min.x
        } else {
            row_rect.max.x - reset_reserve + 4.0
        };
        let reset_rect = Rect::from_min_size(
            egui::pos2(reset_x, row_origin.y),
            vec2(reset_reserve - 4.0, row_h),
        );
        if ui
            .scope_builder(egui::UiBuilder::new().max_rect(reset_rect), |ui| {
                crate::widgets::icon_button(
                    ui,
                    coursecraft_render::Icon::ArrowCounterClockwise,
                    &ind.reset_tooltip,
                )
            })
            .inner
            .clicked()
        {
            *ind.reset_clicked = true;
        }
    }
    inner
}

/// Indented validation/error message aligned to the inspector control column.
fn inspector_error_row(ui: &mut Ui, color: Color32, text: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(LABEL_COL_WIDTH + 6.0);
        ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
    });
}

/// Format a duration in seconds with 1 to 2 decimals (`5.0 s`, `0.5 s`, `0.25 s`).
pub(crate) fn format_duration_secs(secs: f64) -> String {
    let safe = if secs.is_finite() { secs } else { 0.0 };
    let rounded = (safe * 100.0).round() / 100.0;
    let normalized = if rounded == 0.0 { 0.0 } else { rounded };
    let mut s = format!("{normalized:.2}");
    if s.ends_with('0') {
        s.pop();
    }
    s.push_str(" s");
    s
}

/// Parse a user-entered duration in seconds (with optional `"s"` suffix),
/// rejecting non-finite values.
pub(crate) fn parse_duration_secs(text: &str) -> Option<f64> {
    let trimmed = text.trim().trim_end_matches(['s', 'S']).trim();
    let v = trimmed.parse::<f64>().ok()?;
    v.is_finite().then_some(v)
}

/// Convert seconds to clamped integer milliseconds, safely handling NaN and infinity.
pub(crate) fn secs_to_clamped_ms(secs: f64, range_ms: std::ops::RangeInclusive<u32>) -> u32 {
    if secs.is_nan() || secs == f64::NEG_INFINITY {
        return *range_ms.start();
    }
    if secs == f64::INFINITY {
        return *range_ms.end();
    }
    let min_ms = f64::from(*range_ms.start());
    let max_ms = f64::from(*range_ms.end());
    let ms = (secs * 1000.0).round();
    if ms == f64::INFINITY {
        return *range_ms.end();
    }
    if !ms.is_finite() {
        return *range_ms.start();
    }
    ms.clamp(min_ms, max_ms) as u32
}

/// Configure a `DragValue` editing seconds for a `range_ms` millisecond range.
pub(crate) fn configure_duration_drag<'a>(
    drag: DragValue<'a>,
    range_ms: &std::ops::RangeInclusive<u32>,
    speed_secs: f64,
) -> DragValue<'a> {
    let min_s = f64::from(*range_ms.start()) / 1000.0;
    let max_s = f64::from(*range_ms.end()) / 1000.0;
    drag.speed(speed_secs)
        .range(min_s..=max_s)
        .custom_formatter(|v, _| format_duration_secs(v))
        .custom_parser(parse_duration_secs)
}

/// Parse a typed opacity percentage (`50`, `50%`, `100%`) into `[0.0, 1.0]`.
pub(crate) fn parse_opacity_percent(s: &str) -> Option<f64> {
    let trimmed = s.trim();
    let num = trimmed.strip_suffix('%').unwrap_or(trimmed).trim();
    let v: f64 = num.parse().ok()?;
    v.is_finite().then_some((v / 100.0).clamp(0.0, 1.0))
}

/// Edit a millisecond duration in seconds (`5.0 s`, `0.5 s`, `0.25 s`),
/// clamping and rounding back to `u32` ms on change.
pub(crate) fn duration_ms_drag(
    ui: &mut Ui,
    ms: &mut u32,
    range_ms: std::ops::RangeInclusive<u32>,
    speed_secs: f64,
) -> Response {
    let mut secs = f64::from(*ms) / 1000.0;
    let r = ui.add(configure_duration_drag(
        DragValue::new(&mut secs),
        &range_ms,
        speed_secs,
    ));
    if r.changed() {
        *ms = secs_to_clamped_ms(secs, range_ms);
    }
    r
}

/// Like [`duration_ms_drag`], sized to `size` and left-aligned via [`add_drag_left`].
pub(crate) fn duration_ms_drag_sized(
    ui: &mut Ui,
    size: [f32; 2],
    ms: &mut u32,
    range_ms: std::ops::RangeInclusive<u32>,
    speed_secs: f64,
) -> Response {
    let mut secs = f64::from(*ms) / 1000.0;
    let r = add_drag_left(
        ui,
        size,
        configure_duration_drag(DragValue::new(&mut secs), &range_ms, speed_secs),
    );
    if r.changed() {
        *ms = secs_to_clamped_ms(secs, range_ms);
    }
    r
}

/// 1 px hairline separator with 16 px spacing above and below.
pub fn inspector_separator(ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    ui.add_space(16.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0, p.border),
    );
    ui.add_space(16.0);
}

/// Section header using the `caption` style.
pub fn inspector_section_header(ui: &mut Ui, title: &str) {
    ui.label(coursecraft_render::caption(tl!(title)));
    ui.add_space(8.0);
}

/// Swatch (18×18, radius 4, 1 px border_strong) plus hex text input filling remaining width on one row.
pub(crate) fn show_color_field(
    ui: &mut Ui,
    label: &str,
    color_hex: &mut String,
    id_salt: &'static str,
) -> (Response, bool) {
    let mut render_swatch_and_input = |ui: &mut Ui| -> Response {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let picked = color_swatch_picker(ui, color_hex, id_salt, 18.0, 4);
            let rem_w = ui.available_width().max(30.0);
            let mut response = crate::widgets::text_field_sized(
                ui,
                [rem_w, coursecraft_render::CONTROL_COMPACT],
                TextEdit::singleline(color_hex)
                    .align(egui::Align2::LEFT_CENTER)
                    .id_salt(id_salt)
                    .desired_width(rem_w),
            );
            let valid = parse_color(&Color(color_hex.trim().to_owned())).is_some();
            if !valid && !color_hex.trim().is_empty() {
                let p = coursecraft_render::palette(ui.ctx());
                ui.painter().rect_stroke(
                    response.rect,
                    CornerRadius::same(4),
                    Stroke::new(1.5, p.danger),
                    StrokeKind::Outside,
                );
                response = response.on_hover_text(tl!(
                    "Invalid hex colour (expected #RGB, #RRGGBB, or #RRGGBBAA)"
                ));
            }
            if picked {
                mark_color_picked(&response);
            }
            response
        })
        .inner
    };

    let resp = if label.is_empty() {
        render_swatch_and_input(ui)
    } else {
        inspector_row(ui, label, |ui| render_swatch_and_input(ui))
    };
    let is_valid = parse_color(&Color(color_hex.trim().to_owned())).is_some();
    (resp, is_valid)
}

pub(super) struct ColorDraftOutcome {
    pub(super) response: Response,
    pub(super) committed: Option<String>,
    pub(super) source: egui::Id,
    pub(super) draft: String,
    pub(super) valid: bool,
}

/// Keep a draft for rows whose effective colour is computed every frame.
/// A gap between draws also ends the edit (e.g. deselect then reselect).
pub(super) fn show_color_draft(
    ui: &mut Ui,
    label: &str,
    model: &str,
    salt: &'static str,
    scope: egui::Id,
) -> ColorDraftOutcome {
    let id = egui::Id::unique(("color_draft", salt));
    let source = scope.with(model);
    let pass = ui.ctx().cumulative_pass_nr();
    let mut draft = ui
        .data(|d| d.get_temp::<(egui::Id, u64, String)>(id))
        .filter(|(previous, last, _)| *previous == source && pass.saturating_sub(*last) <= 1)
        .map_or_else(|| model.to_owned(), |(_, _, draft)| draft);
    let (response, valid) = show_color_field(ui, label, &mut draft, salt);
    let committed = (is_committed(&response, ui) && valid && draft.trim() != model)
        .then(|| draft.trim().to_owned());
    ui.data_mut(|d| d.insert_temp(id, (source, pass, draft.clone())));
    ColorDraftOutcome {
        response,
        committed,
        source,
        draft,
        valid,
    }
}

pub(super) fn sync_pending_color_draft(
    props: &mut PropertiesState,
    ui: &Ui,
    salt: &'static str,
    outcome: &ColorDraftOutcome,
    model: &str,
    build_action: impl FnOnce(String) -> (&'static str, Json),
) {
    let pass = ui.ctx().cumulative_pass_nr();
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    if outcome.committed.is_none()
        && !escape
        && outcome.response.has_focus()
        && outcome.valid
        && outcome.draft.trim() != model
    {
        let (cmd, params) = build_action(outcome.draft.trim().to_owned());
        props.pending_color_draft_commit = Some(PendingColorDraftCommit {
            salt,
            source: outcome.source,
            widget_id: outcome.response.id,
            pass,
            cmd,
            params,
        });
    } else if props
        .pending_color_draft_commit
        .as_ref()
        .is_some_and(|p| p.salt == salt && p.source == outcome.source)
    {
        props.pending_color_draft_commit = None;
    }
}

pub(super) fn route_pending_color_draft(
    props: &mut PropertiesState,
    pass: u64,
    salt: &'static str,
    route_fn: impl FnOnce((&'static str, Json)) -> (&'static str, Json),
) {
    if let Some(pending) = props.pending_color_draft_commit.as_mut()
        && pending.pass == pass
        && pending.salt == salt
    {
        let params = std::mem::replace(&mut pending.params, Json::Null);
        let (cmd, routed_params) = route_fn((pending.cmd, params));
        pending.cmd = cmd;
        pending.params = routed_params;
    }
}

pub(crate) fn flush_pending_color_draft_commit(editor: &mut Editor, ctx: &egui::Context) {
    let current_pass = ctx.cumulative_pass_nr();
    let should_commit = editor
        .ui
        .properties
        .pending_color_draft_commit
        .as_ref()
        .is_some_and(|p| p.pass < current_pass || !ctx.memory(|m| m.has_focus(p.widget_id)));
    if !should_commit {
        return;
    }
    let Some(pending) = editor.ui.properties.pending_color_draft_commit.take() else {
        return;
    };
    let draft_id = egui::Id::unique(("color_draft", pending.salt));
    ctx.data_mut(|d| {
        d.remove::<(egui::Id, u64, String)>(draft_id);
    });
    let _ = editor.run(pending.cmd, pending.params);
    ctx.request_repaint();
}

/// A colour as the hex the course stores: `#RRGGBB`, or `#RRGGBBAA` when it is
/// not fully opaque.
pub(crate) fn color_to_hex(color: Color32) -> String {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}

/// A clickable swatch that opens a colour picker and writes the choice into
/// `color_hex`. Returns true on the frame a choice is finished (the pointer is
/// released), so one drag across the picker is one undo step.
pub(crate) fn color_swatch_picker(
    ui: &mut Ui,
    color_hex: &mut String,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    side: f32,
    radius: u8,
) -> bool {
    named_color_swatch_picker(ui, color_hex, id_salt, side, radius, tl!("Pick a colour"))
}

pub(crate) fn color_picker_id(
    ui: &Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
) -> egui::Id {
    ui.make_persistent_id((id_salt, "color_picker"))
}

pub(crate) fn named_color_swatch_picker(
    ui: &mut Ui,
    color_hex: &mut String,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    side: f32,
    radius: u8,
    label: &str,
) -> bool {
    let p = coursecraft_render::palette(ui.ctx());
    let popup_id = color_picker_id(ui, id_salt);
    let pending_id = popup_id.with("pending");
    let drag_id = popup_id.with("drag_hex");
    let mut pending = ui.data(|d| d.get_temp::<bool>(pending_id)).unwrap_or(false);
    // Callers that pass a frame-local buffer lose the live dragged colour
    // between frames; restore it while the drag is still pending so the
    // release commits the dragged colour, not the buffer's old value.
    if pending && let Some(hex) = ui.data(|d| d.get_temp::<String>(drag_id)) {
        *color_hex = hex;
    }
    let parsed = parse_color(&Color(color_hex.trim().to_owned()));
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ColorWell, true, label));
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(radius),
        parsed.unwrap_or(Color32::TRANSPARENT),
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.0, p.border_strong),
        StrokeKind::Outside,
    );

    // Use the full 64-bit hash: `egui::Id`'s `Debug` output only keeps source
    // names in debug builds and truncates to 16 bits (`id_XXXX`) in release.
    let field_key = crate::eyedropper::field_key(&popup_id.value());
    let mut swatch_picked = false;
    // A finished eyedropper pick lands here on the next frame. It follows the
    // exact same path as a swatch click: one command, one undo step, remembered.
    if let Some(color) = crate::eyedropper::take_pending(ui.ctx(), &field_key) {
        *color_hex = color_to_hex(color);
        pending = true;
        swatch_picked = true;
    }
    egui::Popup::menu(&response)
        .id(popup_id)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            swatch_picked |=
                color_picker_body(ui, color_hex, parsed, popup_id, &field_key, &mut pending);
        });
    let picked = swatch_picked || (pending && !ui.input(|i| i.pointer.any_down()));
    if picked {
        pending = false;
        ui.data_mut(|d| d.remove::<String>(drag_id));
        remember_color(ui.ctx(), color_hex);
    } else if pending {
        ui.data_mut(|d| d.insert_temp(drag_id, color_hex.clone()));
    }
    ui.data_mut(|d| d.insert_temp(pending_id, pending));
    picked
}

pub(crate) use colour_picker::color_picker_body;

/// Most recent colours kept for the picker.
const MAX_RECENT_COLORS: usize = 8;

fn theme_colors_id() -> egui::Id {
    egui::Id::unique("coursecraft_theme_colors")
}

fn palette_colors_id() -> egui::Id {
    egui::Id::unique("coursecraft_palette_colors")
}

fn recent_colors_id() -> egui::Id {
    egui::Id::unique("coursecraft_recent_colors")
}

/// Store the course theme colours (label, hex) for the picker to read.
pub(crate) fn publish_theme_colors(ctx: &egui::Context, theme: &coursecraft_course::Theme) {
    ctx.data_mut(|d| {
        d.insert_temp(theme_colors_id(), theme_swatches(theme));
        d.insert_temp(palette_colors_id(), palette_swatches(theme));
    });
}

pub(crate) fn theme_swatches(theme: &coursecraft_course::Theme) -> Vec<(String, String)> {
    coursecraft_course::ALL_THEME_COLOR_SLOTS
        .into_iter()
        .map(|slot| {
            (
                crate::theme_dialog::slot_label(slot).to_owned(),
                theme.effective_slot(slot).0,
            )
        })
        .collect()
}

pub(crate) fn palette_swatches(theme: &coursecraft_course::Theme) -> Vec<(String, String)> {
    theme
        .palette
        .iter()
        .map(|c| (c.name.clone(), c.color.0.clone()))
        .collect()
}

/// Recent colours, newest first.
pub(crate) fn recent_colors(ctx: &egui::Context) -> Vec<String> {
    ctx.data(|d| d.get_temp::<Vec<String>>(recent_colors_id()))
        .unwrap_or_default()
}

/// Add a finished choice to the recent list: newest first, no duplicates.
pub(crate) fn remember_color(ctx: &egui::Context, hex: &str) {
    let hex = hex.trim().to_uppercase();
    if parse_color(&Color(hex.clone())).is_none() {
        return;
    }
    let mut list = recent_colors(ctx);
    list.retain(|c| *c != hex);
    list.insert(0, hex);
    list.truncate(MAX_RECENT_COLORS);
    ctx.data_mut(|d| d.insert_temp(recent_colors_id(), list));
}

/// A labelled row of small swatches `(tooltip label, hex)`. Returns the clicked hex.
pub(crate) fn swatch_row(ui: &mut Ui, title: &str, colors: &[(String, String)]) -> Option<String> {
    if colors.is_empty() {
        return None;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let mut clicked = None;
    ui.label(
        RichText::new(tl!(title))
            .size(coursecraft_render::SIZE_SMALL)
            .color(p.text_secondary),
    );
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for (label, hex) in colors {
            let Some(color) = parse_color(&Color(hex.clone())) else {
                continue;
            };
            let (rect, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
            ui.painter().rect_filled(rect, CornerRadius::same(3), color);
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(3),
                Stroke::new(1.0, p.border_strong),
                StrokeKind::Outside,
            );
            let name = if label == hex {
                hex.clone()
            } else {
                format!("{label} ({hex})")
            };
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
            ui.ctx().accesskit_node_builder(resp.id, |node| {
                node.set_role(egui::accesskit::Role::Button);
                node.set_label(name.clone());
            });
            let resp = resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(&name);
            if resp.clicked() {
                clicked = Some(hex.clone());
            }
        }
    });
    ui.add_space(4.0);
    clicked
}

fn color_picked_id() -> egui::Id {
    egui::Id::unique("coursecraft_color_picked")
}

/// Tell [`is_committed`] that `field`'s value was just set by the picker.
pub(crate) fn mark_color_picked(field: &Response) {
    let pass = field.ctx.cumulative_pass_nr();
    field
        .ctx
        .data_mut(|d| d.insert_temp(color_picked_id(), (field.id, pass)));
}

/// Paired numeric fields (X/Y, W/H) sitting on one row as two equal halves, each with a small leading label.
#[allow(clippy::too_many_arguments)]
pub(crate) fn show_paired_numeric_row(
    ui: &mut Ui,
    label: &str,
    l1: &str,
    v1: &mut f32,
    speed1: f32,
    range1: std::ops::RangeInclusive<f32>,
    l2: &str,
    v2: &mut f32,
    speed2: f32,
    range2: std::ops::RangeInclusive<f32>,
) -> ((Response, bool), (Response, bool)) {
    inspector_row(ui, label, |ui| {
        let p = coursecraft_render::palette(ui.ctx());
        let total_w = ui.available_width();
        let gap = 6.0;
        let half_w = ((total_w - gap) * 0.5).max(30.0);
        ui.spacing_mut().item_spacing.x = gap;

        let r1 = ui
            .allocate_ui_with_layout(
                vec2(half_w, coursecraft_render::CONTROL_COMPACT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(
                        RichText::new(l1.trim_end_matches(':'))
                            .size(coursecraft_render::SIZE_SMALL)
                            .color(p.text_secondary),
                    );
                    let rem = ui.available_width().max(20.0);
                    let r = add_drag_left(
                        ui,
                        [rem, coursecraft_render::CONTROL_COMPACT],
                        DragValue::new(v1)
                            .speed(speed1)
                            .range(range1.clone())
                            .max_decimals(1)
                            .suffix(" px"),
                    );
                    let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    (r, enter)
                },
            )
            .inner;

        let r2 = ui
            .allocate_ui_with_layout(
                vec2(half_w, coursecraft_render::CONTROL_COMPACT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(
                        RichText::new(l2.trim_end_matches(':'))
                            .size(coursecraft_render::SIZE_SMALL)
                            .color(p.text_secondary),
                    );
                    let rem = ui.available_width().max(20.0);
                    let r = add_drag_left(
                        ui,
                        [rem, coursecraft_render::CONTROL_COMPACT],
                        DragValue::new(v2)
                            .speed(speed2)
                            .range(range2.clone())
                            .max_decimals(1)
                            .suffix(" px"),
                    );
                    let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    (r, enter)
                },
            )
            .inner;

        (r1, r2)
    })
}

/// Like [`show_paired_numeric_row`], for values that come from the document every frame:
/// each half keeps what the author types or drags in a buffer (`committed_drag`) and
/// returns the new value once, when the edit ends. `ids` are the two buffer ids.
pub(crate) fn show_paired_committed_row(
    ui: &mut Ui,
    label: &str,
    halves: [(&str, f32, egui::Id); 2],
    slide_id: &str,
    mut build_cmd: impl FnMut(usize, f32) -> (&'static str, Json),
) -> [Option<f32>; 2] {
    inspector_row(ui, label, |ui| {
        let p = coursecraft_render::palette(ui.ctx());
        let gap = 6.0;
        let half_w = ((ui.available_width() - gap) * 0.5).max(30.0);
        ui.spacing_mut().item_spacing.x = gap;
        let mut out = [None, None];
        for (idx, (slot, (l, current, id))) in out.iter_mut().zip(halves).enumerate() {
            *slot = ui
                .allocate_ui_with_layout(
                    vec2(half_w, coursecraft_render::CONTROL_COMPACT),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(
                            RichText::new(tl!(l.trim_end_matches(':')))
                                .size(coursecraft_render::SIZE_SMALL)
                                .color(p.text_secondary),
                        );
                        let rem = ui.available_width().max(20.0);
                        ui.allocate_ui_with_layout(
                            vec2(rem, coursecraft_render::CONTROL_COMPACT),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                crate::drag_preview::live_committed_drag(
                                    ui,
                                    id,
                                    current,
                                    |d| d.speed(1.0).suffix(tl!(" px")),
                                    slide_id,
                                    |v| build_cmd(idx, v),
                                )
                                .1
                                .map(|(v, _)| v)
                            },
                        )
                        .inner
                    },
                )
                .inner;
        }
        out
    })
}

fn dispatch_flush_actions(editor: &mut Editor, mut actions: Vec<(&'static str, Json)>) {
    if actions.len() > 1 {
        let steps: Vec<(String, Json)> = actions
            .into_iter()
            .map(|(cmd, params)| (cmd.to_owned(), params))
            .collect();
        editor.run_batch(&steps);
    } else if let Some((cmd, params)) = actions.pop() {
        editor.run(cmd, params);
    }
}

pub(super) fn flush_state_extra_pending_edits(editor: &mut Editor) {
    let actions = collect_state_extra_pending_edits(editor, editor.session.revision);
    apply_state_extra_pending_edits(editor, actions);
}

fn collect_state_extra_pending_edits(
    editor: &Editor,
    expected_rev: u64,
) -> Vec<(&'static str, Json)> {
    let (cached_rev, prev_slide_id, prev_object_id, prev_state_name, prev_extra_id) =
        editor.ui.properties.extra_cache_key.clone();
    if cached_rev != expected_rev
        || prev_slide_id.is_empty()
        || editor.ui.properties.extra_language != editor.ui.properties.last_synced_language
    {
        return Vec::new();
    }

    let props = &editor.ui.properties;
    let Some(slide) = editor.session.course.slide(&prev_slide_id) else {
        return Vec::new();
    };
    let Some((obj, _)) = slide.object(&prev_object_id) else {
        return Vec::new();
    };
    let Some(state) = obj.states.iter().find(|s| s.name == prev_state_name) else {
        return Vec::new();
    };
    let Some(extra) = state.extras.iter().find(|e| e.id == prev_extra_id) else {
        return Vec::new();
    };

    let mut actions: Vec<(&'static str, Json)> = Vec::new();
    let push_patch = |patch: Json, actions: &mut Vec<(&'static str, Json)>| {
        actions.push((
            "object.state_update_extra",
            serde_json::json!({
                "slide": prev_slide_id,
                "object": prev_object_id,
                "state": prev_state_name,
                "extra": prev_extra_id,
                "patch": patch,
            }),
        ));
    };

    if props.extra_name != extra.name && props.extra_name.trim() != extra.name {
        push_patch(
            serde_json::json!({ "name": props.extra_name.trim() }),
            &mut actions,
        );
    }

    let extra_lang_texts = props.last_synced_language.as_deref().map(|tag| {
        (
            tag,
            coursecraft_format::languages::language_texts(&editor.session.course, tag)
                .unwrap_or_default(),
        )
    });
    let extra_lang =
        extra_lang_texts
            .as_ref()
            .map(|(tag, texts)| crate::languages::PropertyLanguage {
                course: &editor.session.course,
                tag,
                texts,
            });
    match &extra.kind {
        coursecraft_course::StateExtraKind::Shape { text, fill, .. } => {
            let unit = format!("state/{prev_state_name}/extra/{prev_extra_id}/text");
            if !extra_lang.is_some_and(|l| {
                crate::languages::PropertyLanguage::flush_field(
                    l.object(&prev_slide_id, &prev_object_id, &unit),
                    &props.extra_text,
                    &mut actions,
                )
            }) {
                let cur = text.as_ref().map_or("", |t| t.text.as_str());
                if props.extra_text != cur {
                    let fill_color = fill.clone();
                    let mut new_kind = extra.kind.clone();
                    if let coursecraft_course::StateExtraKind::Shape {
                        text: ref mut st, ..
                    } = new_kind
                    {
                        let (default_style, default_autofit) = default_shape_text_style_for_default(
                            editor.session.course.editor.default_shape.as_ref(),
                            &fill_color,
                        );
                        let entry = st.get_or_insert_with(|| coursecraft_course::ShapeText {
                            text: String::new(),
                            style: default_style,
                            runs: Vec::new(),
                            paragraphs: Vec::new(),
                            autofit: default_autofit,
                        });
                        entry.text = props.extra_text.clone();
                        entry.runs.clear();
                    }
                    push_patch(serde_json::json!({ "kind": new_kind }), &mut actions);
                }
            }
        }
        coursecraft_course::StateExtraKind::Text { text, .. } => {
            let unit = format!("state/{prev_state_name}/extra/{prev_extra_id}/text");
            if !extra_lang.is_some_and(|l| {
                crate::languages::PropertyLanguage::flush_field(
                    l.object(&prev_slide_id, &prev_object_id, &unit),
                    &props.extra_text,
                    &mut actions,
                )
            }) && props.extra_text != *text
            {
                let mut new_kind = extra.kind.clone();
                if let coursecraft_course::StateExtraKind::Text {
                    text: ref mut t,
                    runs: ref mut rns,
                    ..
                } = new_kind
                {
                    *t = props.extra_text.clone();
                    rns.clear();
                }
                push_patch(serde_json::json!({ "kind": new_kind }), &mut actions);
            }
        }
        coursecraft_course::StateExtraKind::Image { alt, .. } => {
            let unit = format!("state/{prev_state_name}/extra/{prev_extra_id}/alt");
            if !extra_lang.is_some_and(|l| {
                crate::languages::PropertyLanguage::flush_field(
                    l.object(&prev_slide_id, &prev_object_id, &unit),
                    &props.extra_alt,
                    &mut actions,
                )
            }) && props.extra_alt != *alt
            {
                let mut new_kind = extra.kind.clone();
                if let coursecraft_course::StateExtraKind::Image { alt: ref mut a, .. } = new_kind {
                    *a = props.extra_alt.clone();
                }
                push_patch(serde_json::json!({ "kind": new_kind }), &mut actions);
            }
        }
        _ => {}
    }

    actions
}

fn apply_state_extra_pending_edits(editor: &mut Editor, actions: Vec<(&'static str, Json)>) {
    if !actions.is_empty() {
        let rev_before = editor.session.revision;
        dispatch_flush_actions(editor, actions);
        if editor.session.revision != rev_before {
            editor.ui.properties.extra_cache_key.0 = editor.session.revision;
            if editor.ui.properties.last_synced_revision == rev_before {
                editor.ui.properties.last_synced_revision = editor.session.revision;
            }
        }
    }
}

/// The numeric inspector buffers (frame, rotation, opacity, timing) a flush
/// must not lose when the selection, tab or another control takes over
/// before Enter/blur committed them. A buffer still equal to the object's
/// (or the edited state's resolved) value is not an edit.
fn collect_object_numeric_pending_edits(
    props: &PropertiesState,
    slide: &coursecraft_course::Slide,
    obj: &coursecraft_course::Object,
    edit_state: Option<&coursecraft_course::StateDef>,
    state_name: Option<&str>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let eff_frame = state_name.map_or(obj.frame, |name| obj.resolved_frame(name));
    if [props.frame_x, props.frame_y, props.frame_w, props.frame_h]
        .iter()
        .all(|v| v.is_finite())
    {
        let frame = coursecraft_course::Rect {
            x: props.frame_x.clamp(-20_000.0, 20_000.0),
            y: props.frame_y.clamp(-20_000.0, 20_000.0),
            w: props.frame_w.clamp(1.0, 20_000.0),
            h: props.frame_h.clamp(1.0, 20_000.0),
        };
        // A field pulls a size below its own range up to it (an audio has no size
        // of its own), which is not an edit.
        let shown = coursecraft_course::Rect {
            x: eff_frame.x.clamp(-20_000.0, 20_000.0),
            y: eff_frame.y.clamp(-20_000.0, 20_000.0),
            w: eff_frame.w.clamp(1.0, 20_000.0),
            h: eff_frame.h.clamp(1.0, 20_000.0),
        };
        if frame != shown {
            if let Some(sname) = state_name {
                actions.push((
                    "object.patch_state",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "name": sname,
                        "patch": { "frame": frame },
                    }),
                ));
            } else {
                actions.push((
                    "object.set_frame",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "frame": frame,
                    }),
                ));
            }
        }
    }

    if props.rotation.is_finite() {
        let eff_rotation = coursecraft_course::normalize_rotation(
            edit_state.and_then(|s| s.rotation).unwrap_or(obj.rotation),
        );
        let rotation = coursecraft_course::normalize_rotation(props.rotation);
        if (rotation - eff_rotation).abs() > 0.001 {
            if let Some(sname) = state_name {
                actions.push((
                    "object.patch_state",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "name": sname,
                        "patch": { "rotation": rotation },
                    }),
                ));
            } else {
                actions.push((
                    "object.set_rotation",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "degrees": rotation,
                    }),
                ));
            }
        }
    }

    if props.opacity.is_finite() {
        let eff_opacity = coursecraft_course::clamp_opacity(
            edit_state.and_then(|s| s.opacity).unwrap_or(obj.opacity),
        );
        let opacity = coursecraft_course::clamp_opacity(props.opacity);
        if (opacity - eff_opacity).abs() > 0.001 {
            if let Some(sname) = state_name {
                actions.push((
                    "object.patch_state",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "name": sname,
                        "patch": { "opacity": opacity },
                    }),
                ));
            } else {
                actions.push((
                    "object.set_opacity",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "opacity": opacity,
                    }),
                ));
            }
        }
    }

    if state_name.is_none() {
        let timing = coursecraft_course::Timing {
            start_ms: props.start_ms,
            end_ms: if props.until_end {
                None
            } else {
                Some(props.end_ms)
            },
        };
        if timing != obj.timing {
            actions.push((
                "object.update",
                serde_json::json!({
                    "slide": slide.id,
                    "object": obj.id,
                    "timing": timing,
                }),
            ));
        }
    }
}

fn collect_object_pending_edits(
    props: &PropertiesState,
    slide: &coursecraft_course::Slide,
    obj: &coursecraft_course::Object,
    prev_editing_state: Option<&str>,
    lang: Option<crate::languages::PropertyLanguage<'_>>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let edit_state = prev_editing_state.and_then(|name| obj.states.iter().find(|s| s.name == name));
    let state_name = edit_state.and(prev_editing_state);

    let desc_field = match state_name {
        Some(name) => format!("state/{name}/description"),
        None => "description".to_owned(),
    };
    let desc_handled = lang.is_some_and(|l| {
        crate::languages::PropertyLanguage::flush_field(
            l.object(&slide.id, &obj.id, &desc_field),
            &props.description,
            actions,
        )
    });
    if state_name.is_none() {
        if props.name != obj.name && !props.name.trim().is_empty() && props.name.trim() != obj.name
        {
            actions.push((
                "object.update",
                serde_json::json!({
                    "slide": slide.id,
                    "object": obj.id,
                    "name": props.name.trim(),
                }),
            ));
        }
        if !desc_handled {
            let cur_desc = obj.description.as_deref().unwrap_or("");
            if props.description != cur_desc && props.description.trim() != cur_desc {
                let value = if props.description.trim().is_empty() {
                    Json::Null
                } else {
                    Json::String(props.description.trim().to_owned())
                };
                actions.push((
                    "object.update",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "description": value,
                    }),
                ));
            }
        }
    } else if !desc_handled
        && let (Some(state), Some(name)) = (edit_state, state_name)
        && props.description.trim() != state.description.as_deref().unwrap_or("").trim()
    {
        actions.push(a11y::state_description_action(
            &slide.id,
            &obj.id,
            name,
            &props.description,
        ));
    }

    collect_object_numeric_pending_edits(props, slide, obj, edit_state, state_name, actions);

    match &obj.kind {
        ObjectKind::Text { .. }
        | ObjectKind::Button { .. }
        | ObjectKind::Shape { .. }
        | ObjectKind::Path { .. }
        | ObjectKind::Image { .. }
        | ObjectKind::Hotspot { .. } => {
            collect_visual_kind_edits(props, slide, obj, edit_state, state_name, lang, actions);
        }
        ObjectKind::Audio { .. } | ObjectKind::Video { .. } | ObjectKind::Lottie { .. } => {
            if state_name.is_none() {
                collect_media_kind_edits(props, slide, obj, actions);
            }
        }
        _ => {
            if state_name.is_none() {
                collect_interactive_kind_edits(props, slide, obj, lang, actions);
            }
        }
    }
}

/// Patch for a state's text replaced from the Format inspector: the new text keeps the
/// formatting of the state's first run, or of the object's first run when the state has
/// none (`restyled_state_runs`, as in the States panel). `runs: null` only when neither
/// has runs (or the new text is empty), so the text takes the box style (BH-A3).
fn state_text_patch(
    edit_state: Option<&coursecraft_course::StateDef>,
    kind: &ObjectKind,
    new_text: &str,
) -> Json {
    let runs = if new_text.is_empty() {
        Json::Null
    } else {
        edit_state
            .and_then(|s| crate::states::restyled_state_runs(s, kind, new_text))
            .map(|runs| serde_json::to_value(runs).unwrap_or(Json::Null))
            .unwrap_or(Json::Null)
    };
    serde_json::json!({ "text": new_text, "runs": runs })
}

fn collect_visual_kind_edits(
    props: &PropertiesState,
    slide: &coursecraft_course::Slide,
    obj: &coursecraft_course::Object,
    edit_state: Option<&coursecraft_course::StateDef>,
    state_name: Option<&str>,
    lang: Option<crate::languages::PropertyLanguage<'_>>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let push_state_patch = |patch: Json, actions: &mut Vec<(&'static str, Json)>| {
        if let Some(sname) = state_name {
            actions.push((
                "object.patch_state",
                serde_json::json!({
                    "slide": slide.id,
                    "object": obj.id,
                    "name": sname,
                    "patch": patch,
                }),
            ));
        }
    };

    match &obj.kind {
        ObjectKind::Text { text, .. } => {
            let field = match state_name {
                Some(sname) => format!("state/{sname}/text"),
                None => "text".to_owned(),
            };
            if !lang.is_some_and(|l| {
                crate::languages::PropertyLanguage::flush_field(
                    l.object(&slide.id, &obj.id, &field),
                    &props.text_body,
                    actions,
                )
            }) {
                let state_text = edit_state.and_then(crate::states::state_plain_text);
                let eff_text = state_text.as_deref().unwrap_or(text.as_str());
                if props.text_body != eff_text {
                    if state_name.is_some() {
                        push_state_patch(
                            state_text_patch(edit_state, &obj.kind, &props.text_body),
                            actions,
                        );
                    } else {
                        actions.push((
                            "text.set",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "text": props.text_body,
                            }),
                        ));
                    }
                }
            }
        }
        ObjectKind::Button { label, fill, .. } => {
            let field = match state_name {
                Some(sname) => format!("state/{sname}/text"),
                None => "label".to_owned(),
            };
            let label_handled = lang.is_some_and(|l| {
                crate::languages::PropertyLanguage::flush_field(
                    l.object(&slide.id, &obj.id, &field),
                    &props.button_label,
                    actions,
                )
            });
            let state_text = edit_state.and_then(crate::states::state_plain_text);
            let eff_label = state_text.as_deref().unwrap_or(label.as_str());
            let eff_fill = edit_state.and_then(|s| s.fill.as_ref()).unwrap_or(fill);
            let label_changed = !label_handled && props.button_label != eff_label;
            let fill_trimmed = props.button_fill.trim();
            let fill_changed = fill_trimmed != eff_fill.0.as_str()
                && parse_color(&Color(fill_trimmed.to_owned())).is_some();

            if state_name.is_some() {
                if label_changed {
                    push_state_patch(
                        state_text_patch(edit_state, &obj.kind, &props.button_label),
                        actions,
                    );
                }
                if fill_changed {
                    push_state_patch(serde_json::json!({ "fill": fill_trimmed }), actions);
                }
            } else if label_changed || fill_changed {
                let mut new_kind = obj.kind.clone();
                if let ObjectKind::Button {
                    label: ref mut lbl,
                    fill: ref mut fl,
                    ..
                } = new_kind
                {
                    if label_changed {
                        *lbl = props.button_label.clone();
                    }
                    if fill_changed {
                        *fl = Color(fill_trimmed.to_owned());
                    }
                }
                actions.push((
                    "object.update",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "kind": new_kind,
                    }),
                ));
            }
        }
        ObjectKind::Shape { .. } => {
            collect_shape_pending_edits(props, slide, obj, edit_state, state_name, lang, actions);
        }
        ObjectKind::Path { path } => {
            let eff_outline = edit_state
                .and_then(|s| s.outline.as_ref())
                .unwrap_or(&path.outline);
            let outline_color_trimmed = props.path_outline_color.trim();
            let outline_changed = outline_color_trimmed != eff_outline.color.0.as_str()
                && parse_color(&Color(outline_color_trimmed.to_owned())).is_some();

            let has_path_fill = path.closed;
            let eff_fill_color = edit_state
                .and_then(|s| s.fill.as_ref())
                .or(path.fill.as_ref())
                .map_or("#2F6FEB", |c| c.0.as_str());
            let fill_trimmed = props.path_fill.trim();
            let fill_changed = has_path_fill
                && fill_trimmed != eff_fill_color
                && parse_color(&Color(fill_trimmed.to_owned())).is_some();

            if state_name.is_some() {
                if outline_changed {
                    push_state_patch(
                        serde_json::json!({
                            "outline": outline_json(
                                &props.path_outline_color,
                                props.path_outline_width,
                                props.path_outline_dash,
                                &props.path_outline_dash_pattern,
                                props.path_outline_join,
                                &props.path_outline_extra.with_colour(
                                    outline_color_trimmed,
                                    Some(&eff_outline.color),
                                ),
                            )
                        }),
                        actions,
                    );
                }
                if fill_changed {
                    push_state_patch(serde_json::json!({ "fill": fill_trimmed }), actions);
                }
            } else if outline_changed || fill_changed {
                let mut new_kind = obj.kind.clone();
                if let ObjectKind::Path { path: ref mut p } = new_kind {
                    if outline_changed {
                        p.outline.color = Color(outline_color_trimmed.to_owned());
                        p.outline.gradient = None;
                    }
                    if fill_changed {
                        p.fill = Some(Color(fill_trimmed.to_owned()));
                    }
                }
                actions.push((
                    "object.update",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "kind": new_kind,
                    }),
                ));
            }
        }
        ObjectKind::Image { alt, .. } if state_name.is_none() => {
            if !lang.is_some_and(|l| {
                crate::languages::PropertyLanguage::flush_field(
                    l.object(&slide.id, &obj.id, "alt"),
                    &props.image_alt,
                    actions,
                )
            }) && props.image_alt != alt.as_str()
                && props.image_alt.trim() != alt.as_str()
            {
                let kind = patch_object_kind(&obj.kind, |map| {
                    map.insert("alt".into(), serde_json::json!(props.image_alt.trim()));
                });
                actions.push((
                    "object.update",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "kind": kind,
                    }),
                ));
            }
        }
        ObjectKind::Hotspot { label, .. }
            if state_name.is_none()
                && !lang.is_some_and(|l| {
                    crate::languages::PropertyLanguage::flush_field(
                        l.object(&slide.id, &obj.id, "label"),
                        &props.hotspot_label,
                        actions,
                    )
                })
                && props.hotspot_label != label.as_str() =>
        {
            actions.push((
                "object.set_hotspot",
                serde_json::json!({
                    "slide": slide.id,
                    "object": obj.id,
                    "label": props.hotspot_label,
                }),
            ));
        }
        _ => {}
    }
}

fn collect_shape_pending_edits(
    props: &PropertiesState,
    slide: &coursecraft_course::Slide,
    obj: &coursecraft_course::Object,
    edit_state: Option<&coursecraft_course::StateDef>,
    state_name: Option<&str>,
    lang: Option<crate::languages::PropertyLanguage<'_>>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let ObjectKind::Shape {
        fill,
        outline,
        text,
        ..
    } = &obj.kind
    else {
        return;
    };
    let eff_fill = edit_state.and_then(|s| s.fill.as_ref()).unwrap_or(fill);
    let fill_trimmed = props.shape_fill.trim();
    let fill_changed = fill_trimmed != eff_fill.0.as_str()
        && parse_color(&Color(fill_trimmed.to_owned())).is_some();

    let eff_outline = match edit_state {
        Some(s) if s.clear_outline => None,
        Some(s) if s.outline.is_some() => s.outline.as_ref(),
        _ => outline.as_ref(),
    };
    let outline_color_trimmed = props.shape_outline_color.trim();
    let outline_changed = props.shape_outline_enabled
        && eff_outline.is_some_and(|o| o.color.0.as_str() != outline_color_trimmed)
        && parse_color(&Color(outline_color_trimmed.to_owned())).is_some();

    let text_field = match state_name {
        Some(sname) => format!("state/{sname}/text"),
        None => "text".to_owned(),
    };
    let text_handled = lang.is_some_and(|l| {
        crate::languages::PropertyLanguage::flush_field(
            l.object(&slide.id, &obj.id, &text_field),
            &props.text_body,
            actions,
        )
    });
    let state_text = edit_state.and_then(crate::states::state_plain_text);
    let eff_text = state_text
        .as_deref()
        .or_else(|| text.as_ref().map(|t| t.text.as_str()))
        .unwrap_or("");
    let text_changed = !text_handled && props.text_body != eff_text;

    if let Some(sname) = state_name {
        let push = |patch: Json, actions: &mut Vec<(&'static str, Json)>| {
            actions.push((
                "object.patch_state",
                serde_json::json!({
                    "slide": slide.id,
                    "object": obj.id,
                    "name": sname,
                    "patch": patch,
                }),
            ));
        };
        if fill_changed {
            push(serde_json::json!({ "fill": fill_trimmed }), actions);
        }
        if outline_changed {
            push(
                serde_json::json!({
                    "outline": outline_json(
                        &props.shape_outline_color,
                        props.shape_outline_width,
                        props.shape_outline_dash,
                        &props.shape_outline_dash_pattern,
                        props.shape_outline_join,
                        &props
                            .shape_outline_extra
                            .with_colour(outline_color_trimmed, eff_outline.map(|o| &o.color)),
                    )
                }),
                actions,
            );
        }
        if text_changed {
            push(
                state_text_patch(edit_state, &obj.kind, &props.text_body),
                actions,
            );
        }
    } else {
        if fill_changed || outline_changed {
            let mut new_kind = obj.kind.clone();
            if let ObjectKind::Shape {
                fill: ref mut fl,
                outline: ref mut ol,
                ..
            } = new_kind
            {
                if fill_changed {
                    *fl = Color(fill_trimmed.to_owned());
                }
                if outline_changed && let Some(out) = ol.as_mut() {
                    out.color = Color(outline_color_trimmed.to_owned());
                    out.gradient = None;
                }
            }
            actions.push((
                "object.update",
                serde_json::json!({
                    "slide": slide.id,
                    "object": obj.id,
                    "kind": new_kind,
                }),
            ));
        }
        if text_changed {
            actions.push((
                "text.set",
                serde_json::json!({
                    "slide": slide.id,
                    "object": obj.id,
                    "text": props.text_body,
                }),
            ));
        }
    }
}

fn collect_media_kind_edits(
    props: &PropertiesState,
    slide: &coursecraft_course::Slide,
    obj: &coursecraft_course::Object,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let state_name: Option<&str> = None;
    match &obj.kind {
        ObjectKind::Audio {
            src, trim, cuts, ..
        } => {
            if state_name.is_none() {
                if props.media_src != src.as_str()
                    && !props.media_src.trim().is_empty()
                    && props.media_src.trim() != src.as_str()
                {
                    let kind = patch_object_kind(&obj.kind, |map| {
                        map.insert("src".into(), serde_json::json!(props.media_src.trim()));
                    });
                    actions.push((
                        "object.update",
                        serde_json::json!({
                            "slide": slide.id,
                            "object": obj.id,
                            "kind": kind,
                        }),
                    ));
                }
                flush_media_trim(props, &slide.id, &obj.id, *trim, actions);
                flush_media_cuts(props, &slide.id, &obj.id, cuts, *trim, actions);
            }
        }
        ObjectKind::Video {
            src,
            trim,
            cuts,
            cues,
            ..
        } => {
            if state_name.is_none() {
                if props.media_src != src.as_str()
                    && !props.media_src.trim().is_empty()
                    && props.media_src.trim() != src.as_str()
                {
                    let kind = patch_object_kind(&obj.kind, |map| {
                        map.insert("src".into(), serde_json::json!(props.media_src.trim()));
                    });
                    actions.push((
                        "object.update",
                        serde_json::json!({
                            "slide": slide.id,
                            "object": obj.id,
                            "kind": kind,
                        }),
                    ));
                }
                flush_media_trim(props, &slide.id, &obj.id, *trim, actions);
                flush_media_cuts(props, &slide.id, &obj.id, cuts, *trim, actions);
                for cue in cues {
                    if let Some(edit) = props.cue_edits.get(&cue.id)
                        && (edit.name != cue.name
                            || edit.at_ms != cue.at_ms
                            || edit.pause != cue.pause)
                    {
                        actions.push((
                            "video.set_cue",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "cue": cue.id,
                                "patch": {
                                    "at_ms": edit.at_ms,
                                    "name": edit.name,
                                    "pause": edit.pause,
                                },
                            }),
                        ));
                    }
                }
            }
        }
        ObjectKind::Lottie { src, .. }
            if state_name.is_none()
                && props.media_src != src.as_str()
                && !props.media_src.trim().is_empty()
                && props.media_src.trim() != src.as_str() =>
        {
            let kind = patch_object_kind(&obj.kind, |map| {
                map.insert("src".into(), serde_json::json!(props.media_src.trim()));
            });
            actions.push((
                "object.update",
                serde_json::json!({
                    "slide": slide.id,
                    "object": obj.id,
                    "kind": kind,
                }),
            ));
        }
        _ => {}
    }
}

fn collect_interactive_kind_edits(
    props: &PropertiesState,
    slide: &coursecraft_course::Slide,
    obj: &coursecraft_course::Object,
    lang: Option<crate::languages::PropertyLanguage<'_>>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    match &obj.kind {
        ObjectKind::Web { source, .. } => collect_web_edits(props, slide, obj, source, actions),
        ObjectKind::Table { .. } => {
            if let Some(cell) = props.table_cell
                && props
                    .table_cell_owner
                    .as_ref()
                    .is_some_and(|(s, o)| *s == slide.id && *o == obj.id)
            {
                table_chart::flush_cell_translation(props, &slide.id, &obj.id, cell, lang, actions);
            }
        }
        ObjectKind::TextEntry { .. }
        | ObjectKind::Checkbox { .. }
        | ObjectKind::RadioGroup { .. }
        | ObjectKind::Slider { .. }
        | ObjectKind::Dial { .. }
        | ObjectKind::ProgressMeter { .. } => {
            collect_input_kind_edits(props, slide, obj, lang, actions);
        }
        ObjectKind::Marker {
            title,
            body,
            color,
            label_width,
            ..
        } => {
            collect_marker_edits(
                props,
                slide,
                obj,
                title,
                body,
                color.as_ref(),
                *label_width,
                lang,
                actions,
            );
        }
        ObjectKind::Chart { .. } => props.chart.pending(&slide.id, obj, lang, actions),
        _ => {}
    }
}

fn collect_web_edits(
    props: &PropertiesState,
    slide: &coursecraft_course::Slide,
    obj: &coursecraft_course::Object,
    source: &coursecraft_course::WebSource,
    actions: &mut Vec<(&'static str, Json)>,
) {
    if props.web_is_url {
        if let Some(url) = coursecraft_course::normalize_web_url(&props.web_url)
            && !matches!(source, coursecraft_course::WebSource::Url { url: old } if old == &url)
        {
            actions.push((
                "object.set_web_source",
                serde_json::json!({
                    "slide": slide.id,
                    "object": obj.id,
                    "source": { "type": "url", "url": url },
                }),
            ));
        }
        return;
    }
    let path = props.web_path.trim();
    let entry = props.web_entry.trim();
    let entry = if entry.is_empty() {
        coursecraft_course::WEB_DEFAULT_ENTRY
    } else {
        entry
    };
    if !path.is_empty()
        && !matches!(
            source,
            coursecraft_course::WebSource::Folder { path: old_path, entry: old_entry }
                if old_path == path && old_entry == entry
        )
    {
        actions.push((
            "object.set_web_source",
            serde_json::json!({
                "slide": slide.id,
                "object": obj.id,
                "source": { "type": "folder", "path": path, "entry": entry },
            }),
        ));
    }
}

fn collect_input_kind_edits(
    props: &PropertiesState,
    slide: &coursecraft_course::Slide,
    obj: &coursecraft_course::Object,
    lang: Option<crate::languages::PropertyLanguage<'_>>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    match &obj.kind {
        ObjectKind::TextEntry {
            variable,
            placeholder,
            ..
        } => {
            let ph_handled = lang.is_some_and(|l| {
                crate::languages::PropertyLanguage::flush_field(
                    l.object(&slide.id, &obj.id, "placeholder"),
                    &props.input_placeholder,
                    actions,
                )
            });
            if props.input_variable != *variable
                || (!ph_handled && props.input_placeholder != *placeholder)
            {
                let mut patch = input_patch(&obj.kind, props);
                if ph_handled && let Some(map) = patch.as_object_mut() {
                    map.insert("placeholder".into(), serde_json::json!(placeholder));
                }
                actions.push((
                    "object.set_input",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "patch": patch,
                    }),
                ));
            }
        }
        ObjectKind::Checkbox { variable, label } => {
            let label_handled = lang.is_some_and(|l| {
                crate::languages::PropertyLanguage::flush_field(
                    l.object(&slide.id, &obj.id, "label"),
                    &props.input_label,
                    actions,
                )
            });
            if props.input_variable != *variable || (!label_handled && props.input_label != *label)
            {
                let mut patch = input_patch(&obj.kind, props);
                if label_handled && let Some(map) = patch.as_object_mut() {
                    map.insert("label".into(), serde_json::json!(label));
                }
                actions.push((
                    "object.set_input",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "patch": patch,
                    }),
                ));
            }
        }
        ObjectKind::RadioGroup { variable, options } => {
            if let Some(l) = lang {
                for (index, option) in props.input_options.iter().enumerate() {
                    crate::languages::PropertyLanguage::flush_field(
                        l.object(&slide.id, &obj.id, &format!("options/{index}/label")),
                        &option.label,
                        actions,
                    );
                }
            }
            // Translated labels go back to the main words in the patch, so only
            // a changed value, variable or main label shows here.
            let patch = input_patch(&obj.kind, props);
            let patched = serde_json::json!({ "variable": variable, "options": options });
            if patch != patched {
                actions.push((
                    "object.set_input",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "patch": patch,
                    }),
                ));
            }
        }
        ObjectKind::Slider { variable, .. } | ObjectKind::Dial { variable, .. }
            if props.input_variable != *variable =>
        {
            actions.push((
                "object.set_input",
                serde_json::json!({
                    "slide": slide.id,
                    "object": obj.id,
                    "patch": input_patch(&obj.kind, props),
                }),
            ));
        }
        ObjectKind::ProgressMeter { variable, .. } if props.input_variable != *variable => {
            actions.push((
                "object.set_meter",
                serde_json::json!({
                    "slide": slide.id,
                    "object": obj.id,
                    "patch": {
                        "variable": props.input_variable,
                        "min": props.input_min,
                        "max": props.input_max,
                        "style": props.meter_style,
                        "show_value": props.meter_show_value,
                    },
                }),
            ));
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_marker_edits(
    props: &PropertiesState,
    slide: &coursecraft_course::Slide,
    obj: &coursecraft_course::Object,
    title: &str,
    body: &str,
    color: Option<&Color>,
    label_width: Option<f32>,
    lang: Option<crate::languages::PropertyLanguage<'_>>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let mut patch = serde_json::Map::new();
    if let Some(width) = props.marker_width_draft.filter(|width| width.is_finite())
        && Some(width) != label_width
    {
        patch.insert(
            "label_width".into(),
            serde_json::json!(width.clamp(80.0, 800.0)),
        );
    }
    let title_handled = lang.is_some_and(|l| {
        crate::languages::PropertyLanguage::flush_field(
            l.object(&slide.id, &obj.id, "title"),
            &props.marker_title,
            actions,
        )
    });
    let body_handled = lang.is_some_and(|l| {
        crate::languages::PropertyLanguage::flush_field(
            l.object(&slide.id, &obj.id, "body"),
            &props.marker_body,
            actions,
        )
    });
    if !title_handled && props.marker_title != title {
        patch.insert("title".into(), serde_json::json!(props.marker_title));
    }
    if !body_handled && props.marker_body != body {
        patch.insert("body".into(), serde_json::json!(props.marker_body));
    }
    if !props.marker_use_theme_color {
        let c_trimmed = props.marker_color.trim();
        if color.map(|c| c.0.as_str()) != Some(c_trimmed)
            && parse_color(&Color(c_trimmed.to_owned())).is_some()
        {
            patch.insert("color".into(), serde_json::json!(c_trimmed));
        }
    }
    if !patch.is_empty() {
        actions.push((
            "object.set_marker",
            serde_json::json!({
                "slide": slide.id,
                "object": obj.id,
                "patch": Json::Object(patch),
            }),
        ));
    }
}

fn flush_media_trim(
    props: &PropertiesState,
    slide_id: &str,
    object_id: &str,
    trim: Option<coursecraft_course::Trim>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let synced_start = format_clip_time(trim.as_ref().map_or(0, |t| t.start_ms));
    let synced_end = trim
        .as_ref()
        .and_then(|t| t.end_ms)
        .map(format_clip_time)
        .unwrap_or_default();
    if props.media_trim_start == synced_start && props.media_trim_end == synced_end {
        return;
    }
    let parsed_start = parse_clip_time(&props.media_trim_start);
    let parsed_end = if props.media_trim_end.trim().is_empty() {
        Some(None)
    } else {
        parse_clip_time(&props.media_trim_end).map(Some)
    };
    if let (Some(start_ms), Some(end_ms)) = (parsed_start, parsed_end)
        && start_ms <= coursecraft_course::MAX_TRIM_MS
        && end_ms.is_none_or(|end| end <= coursecraft_course::MAX_TRIM_MS && end > start_ms)
    {
        actions.push((
            "object.set_media",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "trim": { "start_ms": start_ms, "end_ms": end_ms },
            }),
        ));
    }
}

/// Flush typed removed-part edges through `media.set_cut`, exactly like
/// the Trim rows flush through `object.set_media`: text that does not
/// parse (or would empty/reverse the part) pushes nothing and stays in
/// its buffer, so nothing typed is ever lost. Rows are the removed
/// parts inside the trim window, the same list `media.set_cut`
/// indexes; the file length is not known here, so the map is built
/// without it (cuts inside the file agree either way).
fn flush_media_cuts(
    props: &PropertiesState,
    slide_id: &str,
    object_id: &str,
    cuts: &[coursecraft_course::MediaCut],
    trim: Option<coursecraft_course::Trim>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let visible = ClipMap::new(trim, cuts, None).removed_parts().to_vec();
    for (i, cut) in visible.iter().enumerate() {
        let Some((start_text, end_text)) = props.media_cut_edits.get(&i) else {
            continue;
        };
        if start_text == &format_clip_time(cut.start_ms)
            && end_text == &format_clip_time(cut.end_ms)
        {
            continue;
        }
        if let (Some(start_ms), Some(end_ms)) =
            (parse_clip_time(start_text), parse_clip_time(end_text))
            && end_ms > start_ms
            && start_ms <= coursecraft_course::MAX_TRIM_MS
            && end_ms <= coursecraft_course::MAX_TRIM_MS
        {
            actions.push((
                "media.set_cut",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "index": i,
                    "start_ms": start_ms,
                    "end_ms": end_ms,
                }),
            ));
        }
    }
}

/// Buffered Inspector/Notes edits collected against a pre-flush course snapshot.
pub(crate) struct PendingEdits {
    extra_actions: Vec<(&'static str, Json)>,
    actions: Vec<(&'static str, Json)>,
}

/// Flush any buffered Inspector/Notes text edits that haven't lost focus yet
/// before a selection/state change or save/undo, provided no external command
/// has already advanced `session.revision`.
#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn flush_pending_edits(editor: &mut Editor) {
    let pending = collect_pending_edits(editor, editor.session.revision);
    apply_pending_edits(editor, pending);
}

pub(crate) fn collect_pending_edits(editor: &Editor, expected_rev: u64) -> PendingEdits {
    let extra_actions = collect_state_extra_pending_edits(editor, expected_rev);
    let props_synced = editor.ui.properties.last_synced_revision == expected_rev
        && !(editor.ui.properties.last_synced_revision == 0
            && editor.ui.properties.last_synced_selection.slide.is_empty());

    if !props_synced {
        return PendingEdits {
            extra_actions,
            actions: Vec::new(),
        };
    }
    let props = &editor.ui.properties;

    let prev_sel = props.last_synced_selection.clone();
    let prev_editing_state = props.last_synced_editing_state.clone();
    let prev_slide_id = prev_sel.slide.clone();

    let mut actions: Vec<(&'static str, Json)> = Vec::new();
    let course = &editor.session.course;
    let pending_lang_texts = props.last_synced_language.as_deref().map(|tag| {
        (
            tag,
            coursecraft_format::languages::language_texts(course, tag).unwrap_or_default(),
        )
    });
    let pending_lang = pending_lang_texts
        .as_ref()
        .map(|(tag, texts)| crate::languages::PropertyLanguage { course, tag, texts });

    if let Some(slide) = course.slide(&prev_slide_id) {
        let title_handled = course.master(&slide.id).is_none()
            && pending_lang.is_some_and(|l| {
                crate::languages::PropertyLanguage::flush_field(
                    l.slide(&slide.id, "title", coursecraft_course::LanguagePart::Player),
                    &props.slide_title,
                    &mut actions,
                )
            });
        if !title_handled
            && props.slide_title != slide.title
            && !props.slide_title.trim().is_empty()
            && props.slide_title.trim() != slide.title
        {
            actions.push((
                "slide.update",
                serde_json::json!({
                    "slide": slide.id,
                    "title": props.slide_title.trim(),
                }),
            ));
        }
        let notes_handled = pending_lang.is_some_and(|l| {
            crate::languages::PropertyLanguage::flush_field(
                l.slide(
                    &slide.id,
                    "notes",
                    coursecraft_course::LanguagePart::Captions,
                ),
                &props.slide_notes,
                &mut actions,
            )
        });
        if !notes_handled
            && props.slide_notes != slide.notes
            && props.slide_notes.trim() != slide.notes
        {
            actions.push((
                "slide.update",
                serde_json::json!({
                    "slide": slide.id,
                    "notes": props.slide_notes.trim(),
                }),
            ));
        }
        if props.slide_duration_ms != slide.duration_ms
            && (100..=86_400_000).contains(&props.slide_duration_ms)
        {
            actions.push((
                "slide.update",
                serde_json::json!({
                    "slide": slide.id,
                    "duration_ms": props.slide_duration_ms,
                }),
            ));
        }
        let bg_trimmed = props.slide_background.trim();
        if coursecraft_course::normalize_hex(bg_trimmed)
            != coursecraft_course::normalize_hex(course.slide_background(slide).0.as_str())
            && parse_color(&Color(bg_trimmed.to_owned())).is_some()
        {
            actions.push((
                "slide.set_background",
                serde_json::json!({
                    "slide": slide.id,
                    "background": bg_trimmed,
                }),
            ));
        }

        if prev_sel.is_multi() {
            if props.multi_marker
                && let Some(width) = props.marker_width_draft.filter(|width| width.is_finite())
                && Some(Some(width)) != props.multi_marker_width
            {
                actions.push((
                    "object.set_marker",
                    serde_json::json!({
                        "slide": slide.id,
                        "objects": prev_sel.ids(),
                        "patch": { "label_width": width.clamp(80.0, 800.0) },
                    }),
                ));
            }
            let objects: Vec<&coursecraft_course::Object> = prev_sel
                .ids()
                .iter()
                .filter_map(|id| slide.object(id).map(|(o, _)| o))
                .collect();
            // Numeric multi buffers: the frame fields hold the common value
            // (empty while mixed), rotation/opacity show the first object's,
            // so only a buffer different from what was shown is an edit and
            // a mixed selection stays mixed until then.
            let set_x = parse_finite(&props.multi_x).map(|v| v.clamp(-20_000.0, 20_000.0));
            let set_y = parse_finite(&props.multi_y).map(|v| v.clamp(-20_000.0, 20_000.0));
            let set_w = parse_finite(&props.multi_w).map(|v| v.clamp(1.0, 20_000.0));
            let set_h = parse_finite(&props.multi_h).map(|v| v.clamp(1.0, 20_000.0));
            if set_x.is_some() || set_y.is_some() || set_w.is_some() || set_h.is_some() {
                for object in &objects {
                    let frame = coursecraft_course::Rect {
                        x: set_x.unwrap_or(object.frame.x),
                        y: set_y.unwrap_or(object.frame.y),
                        w: set_w.unwrap_or(object.frame.w),
                        h: set_h.unwrap_or(object.frame.h),
                    };
                    if frame != object.frame {
                        actions.push((
                            "object.set_frame",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": object.id,
                                "frame": frame,
                            }),
                        ));
                    }
                }
            }
            if props.rotation.is_finite()
                && let Some(first) = objects.first()
            {
                let first_rotation = coursecraft_course::normalize_rotation(first.rotation);
                let rotation = coursecraft_course::normalize_rotation(props.rotation);
                if (rotation - first_rotation).abs() > 0.001 {
                    actions.push((
                        "object.set_rotation",
                        serde_json::json!({
                            "slide": slide.id,
                            "objects": prev_sel.ids(),
                            "degrees": rotation,
                        }),
                    ));
                }
            }
            if props.opacity.is_finite()
                && let Some(first) = objects.first()
            {
                let opacity = coursecraft_course::clamp_opacity(props.opacity);
                if (opacity - first.opacity).abs() > 0.001 {
                    for object in &objects {
                        if (opacity - object.opacity).abs() > 0.001 {
                            actions.push((
                                "object.set_opacity",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": object.id,
                                    "opacity": opacity,
                                }),
                            ));
                        }
                    }
                }
            }
            if let Some(first_group) = objects.first().and_then(|o| o.group.as_deref())
                && objects
                    .iter()
                    .all(|o| o.group.as_deref() == Some(first_group))
                && let Some((group, _)) = slide.interactive_group(first_group)
            {
                if props.group_name != group.name {
                    actions.push((
                        "group.update",
                        serde_json::json!({
                            "slide": slide.id,
                            "group": group.id,
                            "name": props.group_name,
                        }),
                    ));
                }
                let cur_desc = group.description.as_deref().unwrap_or("");
                if props.group_description != cur_desc && props.group_description.trim() != cur_desc
                {
                    let value = if props.group_description.trim().is_empty() {
                        Json::Null
                    } else {
                        Json::String(props.group_description.trim().to_owned())
                    };
                    actions.push((
                        "group.update",
                        serde_json::json!({
                            "slide": slide.id,
                            "group": group.id,
                            "description": value,
                        }),
                    ));
                }
            }
        } else if let Some(ref obj_id) = prev_sel.object
            && let Some((obj, _)) = slide.object(obj_id)
        {
            collect_object_pending_edits(
                props,
                slide,
                obj,
                prev_editing_state.as_deref(),
                pending_lang,
                &mut actions,
            );
        }
    }

    PendingEdits {
        extra_actions,
        actions,
    }
}

impl PendingEdits {
    /// The commands a flush would run, in its order.
    pub(crate) fn into_commands(self) -> Vec<(&'static str, Json)> {
        let mut commands = self.extra_actions;
        commands.extend(self.actions);
        commands
    }
}

pub(crate) fn apply_pending_edits(editor: &mut Editor, pending: PendingEdits) {
    apply_state_extra_pending_edits(editor, pending.extra_actions);
    if !pending.actions.is_empty() {
        let rev_before = editor.session.revision;
        let width_edit = marker_width_edit(editor, &pending.actions);
        dispatch_flush_actions(editor, pending.actions);
        finish_marker_width_edit(editor, rev_before, width_edit);
        if editor.session.revision != rev_before {
            editor.ui.properties.last_synced_revision = editor.session.revision;
            if editor.ui.properties.extra_cache_key.0 == rev_before {
                editor.ui.properties.extra_cache_key.0 = editor.session.revision;
            }
        }
    }
}

/// Render the segmented inspector panel (Format · Animate · Slide · Course).
/// Bring the shared inspector state up to date for this frame: the selection,
/// the canvas text selection, spelling. Returns whether the selection changed.
pub(crate) fn prepare(editor: &mut Editor, ui: &Ui) -> bool {
    editor.ui.properties.text_unit = editor.ui.prefs.text_unit;
    let active_state_name = editor
        .editing_custom_state()
        .filter(|s| {
            s.slide_id == editor.selection.slide
                && editor.selection.object.as_deref() == Some(s.object_id.as_str())
        })
        .map(|s| s.state_name.clone());
    let selection_changed = editor.ui.properties.last_synced_selection != editor.selection;
    let state_changed = editor.ui.properties.last_synced_editing_state != active_state_name;
    let canvas_lang = editor
        .ui
        .languages
        .canvas_language(&editor.session.course)
        .map(ToOwned::to_owned);
    let lang_changed = editor.ui.properties.last_synced_language != canvas_lang;
    // A focused numeric field keeps its typed text inside the widget until
    // it loses focus, so syncing to the new selection now would rebind the
    // widget before the text is parsed into the old object's value.
    // Surrender focus and let the panel draw the old selection once more
    // (see `show_properties_panel`); the sync happens next frame.
    if selection_changed || state_changed || lang_changed {
        editor.flush_panel_edits();
    }
    let sync_lang_texts = canvas_lang.as_ref().map(|tag| {
        editor
            .ui
            .course
            .languages
            .texts(&editor.session.course, editor.session.revision, tag)
    });
    let sync_lang = canvas_lang
        .as_deref()
        .zip(sync_lang_texts.as_deref())
        .map(|(tag, texts)| crate::languages::PropertyLanguage {
            course: &editor.session.course,
            tag,
            texts: texts.as_slice(),
        });
    editor.ui.properties.sync_with_language(
        &editor.session.course,
        &editor.selection,
        editor.session.revision,
        editor.ui.editing_state.as_ref().filter(|s| s.is_custom()),
        sync_lang,
    );
    editor.ui.properties.inline_selection = if editor.ui.inline_edit.is_some() {
        editor.ui.inline_edit_selection.clone()
    } else {
        None
    };

    // Spell data is computed once per frame here, where the editor is mutable,
    // and read by the Text Content box without threading `Editor` through the
    // whole inspector. Skip when viewing translated slide text (different language).
    let spelled = if editor.ui.properties_tab == PropertiesTab::Object
        && !editor.ui.properties.text_body.is_empty()
        && editor
            .ui
            .languages
            .canvas_slide_language(&editor.session.course)
            .is_none()
    {
        let spell_text = editor.ui.properties.text_body.clone();
        editor.spell_words(&spell_text)
    } else {
        Vec::new()
    };
    // Suggestions are slow to work out, so only when the word menu is open
    // or about to open (a secondary press arrives a frame before the menu).
    let menu_coming = editor.ui.properties.spell_menu_pos.is_some()
        || ui.input(|i| i.pointer.secondary_pressed() || i.pointer.secondary_down());
    let suggestions = if menu_coming && !spelled.is_empty() {
        editor.spell_suggestion_map(&spelled)
    } else {
        std::collections::BTreeMap::new()
    };
    let props = &mut editor.ui.properties;
    props.spell_words = spelled
        .iter()
        .map(|word| word.misspelling.clone())
        .collect();
    props.spell_suggestions = suggestions;
    props.spell_add.clear();
    props.spell_ignore.clear();

    selection_changed
}

/// A launcher's hint and its pending scroll and flash belong to the selection it was
/// asked for: a later selection does not inherit them, even when the panel was closed
/// or hidden while it changed.
fn forget_launcher_on_new_selection(editor: &mut Editor) {
    let panels = &mut editor.ui.panels;
    if panels
        .asked_for
        .as_ref()
        .is_none_or(|asked| *asked == editor.selection)
    {
        return;
    }
    panels.asked_for = None;
    panels.hint = None;
    if panels.focus.is_some_and(|section| section.tab().is_some()) {
        panels.focus = None;
        panels.focus_tries = 0;
    }
}

/// The hint a launcher left when its section does not apply to the selection, at the
/// top of the section's tab: "Select a picture to change its settings".
fn show_launcher_hint(editor: &mut Editor, ui: &mut Ui, tab: PropertiesTab) {
    let Some(section) = editor.ui.panels.hint else {
        return;
    };
    if !launcher_hint_shown(editor, tab) {
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    ui.label(RichText::new(tl!(section.hint())).color(p.text_secondary));
    ui.add_space(8.0);
}

/// Whether `tab` shows a launcher's hint at its top, so the tab's own "select something"
/// line would repeat it. The Object tab drawing a multi-selection's rows shows none: a
/// "Select an object…" line above rows for the selected objects would mislead.
pub(crate) fn launcher_hint_shown(editor: &Editor, tab: PropertiesTab) -> bool {
    if tab == PropertiesTab::Object && editor.selection.is_multi() {
        return false;
    }
    editor
        .ui
        .panels
        .hint
        .is_some_and(|section| section.tab() == Some(tab) && !section_applies(editor, section))
}

/// Whether numbers in the language of the slides take a decimal comma.
pub(crate) fn decimal_comma(course: &Course) -> bool {
    coursecraft_course::language_uses_decimal_comma(course.slides_language())
}

/// Whether an object section that depends only on the object's kind applies to `kind`.
fn section_applies_to(section: crate::panels::Section, kind: &ObjectKind) -> bool {
    use crate::panels::Section;
    match section {
        Section::ObjectText => match kind {
            ObjectKind::Text { .. } | ObjectKind::Button { .. } => true,
            ObjectKind::Shape { shape, .. } => coursecraft_course::shape_allows_text(*shape),
            _ => false,
        },
        Section::ObjectPicture => matches!(kind, ObjectKind::Image { .. }),
        Section::ObjectVideo => matches!(kind, ObjectKind::Video { .. }),
        Section::ObjectAudio => matches!(kind, ObjectKind::Audio { .. }),
        Section::ObjectTable => matches!(kind, ObjectKind::Table { .. }),
        Section::ObjectChart => matches!(kind, ObjectKind::Chart { .. }),
        _ => true,
    }
}

/// Whether the Properties panel draws `section` for the current selection.
pub(crate) fn section_applies(editor: &Editor, section: crate::panels::Section) -> bool {
    use crate::panels::Section;
    let course = &editor.session.course;
    let slide = course.slide(&editor.selection.slide);
    let single = (!editor.selection.is_multi())
        .then(|| {
            let id = editor.selection.object.as_deref()?;
            slide?.object(id).map(|(object, _)| object)
        })
        .flatten();
    let kind = single.map(|object| &object.kind);
    // While a state extra is selected, the parent object's own rows are not
    // drawn (the extra's rows are), so its sections do not apply. The sections
    // drawn below the extra's rows (Question, States, A11y, Advanced) still do.
    let extra_selected = editor.editing_custom_state().is_some_and(|session| {
        let Some(extra_id) = session.selected_extra.as_ref() else {
            return false;
        };
        session.slide_id == editor.selection.slide
            && editor.selection.object.as_deref() == Some(session.object_id.as_str())
            && slide.is_some_and(|slide| {
                slide.object(&session.object_id).is_some_and(|(object, _)| {
                    object.states.iter().any(|state| {
                        state.name == session.state_name
                            && state.extras.iter().any(|extra| &extra.id == extra_id)
                    })
                })
            })
    });
    match section {
        Section::ObjectStyle | Section::ObjectKind => single.is_some() && !extra_selected,
        Section::ObjectA11y | Section::ObjectAdvanced => single.is_some(),
        // A group of selected objects has the frame, rotation, flips and lock rows too.
        Section::ObjectSize => {
            !extra_selected
                && (single.is_some()
                    || slide.is_some_and(|s| {
                        editor.selection.is_multi()
                            && editor
                                .selection
                                .ids()
                                .iter()
                                .any(|id| s.object(id).is_some())
                    }))
        }
        Section::ObjectComponent => crate::components_ui::section_applies(editor),
        Section::ObjectStates => single.is_some() && !editor.ui.master_view,
        Section::ObjectText => {
            !extra_selected && kind.is_some_and(|kind| section_applies_to(section, kind))
        }
        Section::ObjectPicture
        | Section::ObjectVideo
        | Section::ObjectAudio
        | Section::ObjectTable
        | Section::ObjectChart => {
            !extra_selected && kind.is_some_and(|kind| section_applies_to(section, kind))
        }
        Section::ObjectQuestion => {
            single.is_some()
                && crate::question::selected_object_is_question_related(course, &editor.selection)
        }
        Section::AnimEntrance | Section::AnimExit => {
            editor.selected_group_for_animation().is_some()
                || single.is_some()
                || editor.selection.is_multi()
        }
        // Emphasis is drawn for one object (never a spotlight) and for a whole
        // group, but not for a general multi-selection.
        Section::AnimEmphasis => {
            editor.selected_group_for_animation().is_some()
                || single.is_some_and(|object| !matches!(object.kind, ObjectKind::Spotlight { .. }))
        }
        // Motion paths are one object's only, never a spotlight's, and never
        // on a slide master.
        Section::AnimMotionPaths => {
            !editor.ui.master_view
                && single.is_some_and(|object| !matches!(object.kind, ObjectKind::Spotlight { .. }))
        }
        // A slide master has no transition: the section says so.
        Section::Transition => slide.is_some(),
        Section::SlideGeneral | Section::SlideBackground | Section::SlideA11y => slide.is_some(),
        Section::SlidePlayer => slide.is_some_and(|s| course.master(&s.id).is_none()),
        Section::SlideDraw => slide.is_some_and(|s| s.draw.is_some()),
        Section::SlideQuestion => slide.is_some_and(|s| s.question.is_some()),
        Section::SlideNotes => {
            slide.is_some_and(|s| course.master(&s.id).is_none())
                && slide::show_inline_notes_fallback(editor)
        }
        // Grid and Guides and AI sections are drawn by their own panels.
        _ => false,
    }
}

pub fn show_properties_panel(editor: &mut Editor, ui: &mut Ui, docked: bool) {
    let selection_changed = prepare(editor, ui);
    let mut actions_to_run: Vec<(&'static str, Json)> = Vec::new();
    let p = coursecraft_render::palette(ui.ctx());

    // 1. Pinned header: the tab row; with the older toolbar (which switches the tabs) and
    // docking off, the current tab's name.
    egui::Frame::NONE
        .fill(p.panel)
        .inner_margin(egui::Margin::symmetric(
            coursecraft_render::PANEL_MARGIN as i8,
            8,
        ))
        .show(ui, |ui| {
            if docked || editor.ui.ribbon.visible {
                properties_tabs(editor, ui);
                return;
            }
            ui.horizontal(|ui| {
                ui.label(coursecraft_render::title(tl!(editor
                    .ui
                    .properties_tab
                    .name())));
                ui.with_layout(crate::i18n::trailing_layout(), |ui| {
                    if crate::widgets::icon_button(
                        ui,
                        crate::i18n::mirror_icon(coursecraft_render::Icon::CaretRight),
                        tl!("Collapse Properties panel"),
                    )
                    .clicked()
                    {
                        crate::dock::set_edge_collapsed(
                            editor,
                            crate::dock::CollapseEdge::Right,
                            true,
                        );
                    }
                });
            });
        });
    let tab = editor.ui.properties_tab;

    ui.separator();

    // 2. ScrollArea with panel padding
    let avail_w = ui.available_width();
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt(("properties_panel_scroll", tab.name()))
        .max_width(avail_w)
        .auto_shrink([false, false]);
    if selection_changed {
        scroll = scroll.vertical_scroll_offset(0.0);
    }
    scroll.show(ui, |ui| {
        ui.add_space(coursecraft_render::PANEL_MARGIN);
        let inner_w = (avail_w - 2.0 * coursecraft_render::PANEL_MARGIN).max(40.0);
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(
                coursecraft_render::PANEL_MARGIN as i8,
                0,
            ))
            .show(ui, |ui| {
                ui.set_max_width(inner_w);
                ui.spacing_mut().text_edit_width = ui
                    .spacing()
                    .text_edit_width
                    .min((inner_w - LABEL_COL_WIDTH - 16.0).max(40.0));
                forget_launcher_on_new_selection(editor);
                show_launcher_hint(editor, ui, tab);
                editor.ui.panels.first_section = true;
                if editor.selection.object.is_none() || editor.selection.is_multi() {
                    // The next single selection takes a fresh Scale base, whatever tab shows.
                    size::forget_scale_base(ui);
                }
                match tab {
                    PropertiesTab::Object => show_object_tab(editor, ui, &mut actions_to_run),
                    PropertiesTab::Animations => show_animate_tab(editor, ui, &mut actions_to_run),
                    PropertiesTab::Slide => show_slide_tab(editor, ui, &mut actions_to_run),
                }
                editor.ui.panels.first_section = false;
            });
        ui.add_space(coursecraft_render::PANEL_MARGIN);
    });

    finish(editor, actions_to_run);
}

/// Builds a `("text.set", params)` step for an active, dirty inline edit on a
/// base object or table cell (including matching live runs/paragraphs).
fn dirty_inline_flush(editor: &Editor) -> Option<(String, String, String, Json)> {
    let e = editor.ui.inline_edit.as_ref().filter(|e| {
        e.state_name.is_none()
            && e.extra_id.is_none()
            && (e.buffer != e.original
                || crate::text_format::inline_live_differs_from_stored(editor, e))
    })?;
    let mut params = serde_json::json!({
        "slide": e.slide,
        "object": e.object,
        "text": e.buffer,
    });
    if let Some((row, column)) = e.cell {
        params["row"] = serde_json::json!(row);
        params["column"] = serde_json::json!(column);
    }
    if !e.is_button {
        let live_plain: String = e.live_runs.iter().map(|r| r.text.as_str()).collect();
        if !e.live_runs.is_empty() && live_plain == e.buffer {
            params["runs"] = serde_json::to_value(&e.live_runs).unwrap_or(Json::Null);
            params["paragraphs"] = serde_json::to_value(&e.live_paragraphs).unwrap_or(Json::Null);
        }
    }
    Some((e.slide.clone(), e.object.clone(), e.buffer.clone(), params))
}

fn targets_inline_object(cmd: &str, params: &Json, slide: &str, object: &str) -> bool {
    cmd != "text.set"
        && params.get("slide").and_then(Json::as_str) == Some(slide)
        && params.get("object").and_then(Json::as_str) == Some(object)
}

/// Run what the inspector or a settings panel asked for this frame.
pub(crate) fn finish(editor: &mut Editor, mut actions_to_run: Vec<(&'static str, Json)>) {
    let spell_add = std::mem::take(&mut editor.ui.properties.spell_add);
    for word in spell_add {
        editor.add_spell_word(&word);
    }
    let spell_ignore = std::mem::take(&mut editor.ui.properties.spell_ignore);
    for word in spell_ignore {
        editor.ignore_spell_word(&word);
    }

    if std::mem::take(&mut editor.ui.properties.add_font_requested) {
        editor
            .pending_requests
            .push(crate::EditorRequest::PickFonts);
    }

    if std::mem::take(&mut editor.ui.properties.open_bullets) {
        crate::bullets_dialog::open(editor);
    }

    if let Some((slide, object)) = editor.ui.properties.alt_suggest_request.take() {
        crate::alt_text::suggest_for_object(editor, &slide, &object);
    }

    let mut synced_inline_text = None;
    if let Some((slide, object, buffer, flush_params)) = dirty_inline_flush(editor) {
        if actions_to_run
            .iter()
            .any(|(cmd, params)| targets_inline_object(cmd, params, &slide, &object))
        {
            actions_to_run.insert(0, ("text.set", flush_params.clone()));
            synced_inline_text = Some(buffer);
        }
        for request in &mut editor.pending_requests {
            match request {
                crate::EditorRequest::AddWeightedSystemFont { steps, .. }
                    if steps.iter().any(|(cmd, params)| {
                        targets_inline_object(cmd, params, &slide, &object)
                    }) && !steps.iter().any(|(cmd, _)| cmd == "text.set") =>
                {
                    steps.insert(0, ("text.set".to_owned(), flush_params.clone()));
                }
                crate::EditorRequest::AddSystemFont {
                    family,
                    apply: Some((cmd, params)),
                } if targets_inline_object(cmd, params, &slide, &object) => {
                    let weight = params
                        .get("weight")
                        .and_then(Json::as_f64)
                        .and_then(coursecraft_course::normalize_weight)
                        .unwrap_or(0);
                    *request = crate::EditorRequest::AddWeightedSystemFont {
                        family: std::mem::take(family),
                        weight,
                        steps: vec![
                            ("text.set".to_owned(), flush_params.clone()),
                            (std::mem::take(cmd), std::mem::take(params)),
                        ],
                    };
                }
                _ => {}
            }
        }
    }

    let panel_text_edit = actions_to_run.iter().find_map(|(cmd, params)| {
        if *cmd != "text.set" || params.get("row").is_some() {
            return None;
        }
        let sid = params.get("slide").and_then(Json::as_str)?;
        let oid = params.get("object").and_then(Json::as_str)?;
        let txt = params.get("text").and_then(Json::as_str)?;
        Some((sid.to_owned(), oid.to_owned(), txt.to_owned()))
    });

    let rev_before = editor.session.revision;
    let width_edit = marker_width_edit(editor, &actions_to_run);
    let ran = if actions_to_run.len() > 1 {
        let steps: Vec<(String, Json)> = actions_to_run
            .into_iter()
            .map(|(cmd, params)| (cmd.to_owned(), params))
            .collect();
        editor.run_batch(&steps).is_some()
    } else if let Some((cmd, params)) = actions_to_run.pop() {
        let deleted_state = (cmd == "object.delete_state")
            .then(|| {
                params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned)
            })
            .flatten();
        let ok = editor.run(cmd, params).is_some();
        if ok
            && let Some(name) = deleted_state
            && editor.ui.preview_state.as_deref() == Some(name.as_str())
        {
            editor.ui.preview_state = None;
        }
        ok
    } else {
        false
    };
    finish_marker_width_edit(editor, rev_before, width_edit);

    if ran
        && let Some(buf) = synced_inline_text
        && let Some(edit) = editor.ui.inline_edit.as_mut()
    {
        edit.original = buf;
    } else if ran
        && let Some((sid, oid, new_text)) = panel_text_edit
        && let Some(edit) = editor.ui.inline_edit.as_mut()
        && edit.slide == sid
        && edit.object == oid
        && edit.state_name.is_none()
        && edit.extra_id.is_none()
        && edit.cell.is_none()
        && edit.buffer != new_text
    {
        edit.buffer = new_text.clone();
        edit.original = new_text;
        editor.ui.inline_edit_measured_size = None;
        editor.ui.inline_edit_live_rect = None;
    }
}

// Keep the switch from Auto and the first custom value in the same undo step
// when they are consecutive edits of the same marker.
fn marker_width_edit(editor: &Editor, actions: &[(&str, Json)]) -> Option<bool> {
    let [("object.set_marker", params)] = actions else {
        return None;
    };
    let patch = params.get("patch")?.as_object()?;
    if patch.len() != 1 || !patch.get("label_width")?.is_number() {
        return None;
    }
    let slide = editor
        .session
        .course
        .slide(params.get("slide")?.as_str()?)?;
    let (object, _) = slide.object(params.get("object")?.as_str()?)?;
    match object.kind {
        ObjectKind::Marker { label_width, .. } => Some(label_width.is_none()),
        _ => None,
    }
}

fn finish_marker_width_edit(editor: &mut Editor, before: u64, starts_custom_width: Option<bool>) {
    let revision = editor.session.revision;
    if revision != before {
        let previous = editor.ui.properties.marker_width_undo_revision.take();
        match starts_custom_width {
            Some(true) => editor.ui.properties.marker_width_undo_revision = Some(revision),
            Some(false) if previous == Some(before) => {
                editor.session.merge_last_two_undos(None);
            }
            _ => {}
        }
    }
}

/// Compact list of `StateExtra`s inside the active state, allowing select, reorder, and delete.
fn show_object_tab(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());

    if editor.selection.object.is_none() {
        // A launcher's hint at the top already says what to select.
        if launcher_hint_shown(editor, PropertiesTab::Object) {
            return;
        }
        // Centered empty state
        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            ui.label(
                RichText::new(tl!("Select an object on the slide to edit it"))
                    .color(p.text_secondary)
                    .size(coursecraft_render::SIZE_BODY),
            );
            ui.add_space(8.0);
            let edit_link = egui::Button::new(
                RichText::new(tl!("Edit slide"))
                    .color(p.accent_text)
                    .size(coursecraft_render::SIZE_BODY),
            )
            .frame(false);
            if ui.add(edit_link).clicked() {
                editor.ui.properties_tab = PropertiesTab::Slide;
            }
        });
        return;
    }

    if editor.selection.is_multi() {
        show_multi_properties(editor, ui, actions_to_run);
        show_component_section(editor, ui, actions_to_run);
        return;
    }

    let active_state_extra = editor
        .editing_custom_state()
        .cloned()
        .filter(|s| {
            s.slide_id == editor.selection.slide
                && editor.selection.object.as_deref() == Some(s.object_id.as_str())
        })
        .and_then(|session| {
            let slide = editor.session.course.slide(&session.slide_id)?;
            let (obj, _) = slide.object(&session.object_id)?;
            let state = obj
                .states
                .iter()
                .find(|st| st.name == session.state_name)?
                .clone();
            Some((session, state))
        });

    if let Some((ref session, ref state)) = active_state_extra
        && !state.extras.is_empty()
    {
        inspector_section_header(ui, "Items in this state");
        show_state_extras_list(editor, ui, session, state, actions_to_run);
        inspector_separator(ui);
    }

    if let Some((ref session, ref state)) = active_state_extra
        && let Some(ref extra_id) = session.selected_extra
        && let Some(extra) = state.extras.iter().find(|e| e.id == *extra_id)
    {
        show_state_extra_properties(
            editor,
            ui,
            &session.slide_id,
            &session.object_id,
            &session.state_name,
            extra,
            actions_to_run,
        );
    } else {
        if editor.ui.properties.extra_cache_key.0 == editor.session.revision
            && !editor.ui.properties.extra_cache_key.1.is_empty()
        {
            flush_state_extra_pending_edits(editor);
            editor.ui.properties.extra_cache_key.1.clear();
        }
        show_object_properties(editor, ui, actions_to_run);
    }

    use crate::panels::Section;
    if section_applies(editor, Section::ObjectQuestion) {
        show_section(
            editor,
            ui,
            Section::ObjectQuestion,
            false,
            |editor, ui, _| {
                crate::question::show_question_link(editor, ui);
            },
        );
    }

    if section_applies(editor, Section::ObjectStates) {
        show_section(editor, ui, Section::ObjectStates, false, |editor, ui, _| {
            crate::states::show_compact_states_section(editor, ui, actions_to_run);
        });
    }

    show_component_section(editor, ui, actions_to_run);

    if section_applies(editor, Section::ObjectA11y) {
        show_section(editor, ui, Section::ObjectA11y, true, |editor, ui, rows| {
            a11y::show_object_a11y(editor, ui, rows, actions_to_run);
        });
    }

    // Advanced: the object's technical ID, last.
    if section_applies(editor, Section::ObjectAdvanced)
        && let Some(id) = editor.selection.object.clone()
    {
        show_section(editor, ui, Section::ObjectAdvanced, false, |_, ui, _| {
            inspector_row(ui, "ID", |ui| {
                ui.label(RichText::new(&id).monospace().strong());
            });
        });
    }
}

/// The Component section, when the selection is (part of) a copy of a component.
fn show_component_section(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    use crate::panels::Section;
    if section_applies(editor, Section::ObjectComponent) {
        show_section(
            editor,
            ui,
            Section::ObjectComponent,
            false,
            |editor, ui, _| crate::components_ui::show_section(editor, ui, actions_to_run),
        );
    }
}

fn parse_finite(value: &str) -> Option<f32> {
    let value: f32 = value.trim().parse().ok()?;
    value.is_finite().then_some(value)
}

/// A default shape text style that contrasts with the fill, centred both ways.
pub(crate) fn default_shape_text_style(fill: &Color) -> TextStyle {
    let dark = Color("#1F1F1F".to_owned());
    let light = Color("#FFFFFF".to_owned());
    let color = match coursecraft_course::parse_color(fill) {
        Some(fill) if fill.a > 0 => {
            let luminance = coursecraft_course::relative_luminance(fill);
            if luminance < 0.45 { light } else { dark }
        }
        _ => dark,
    };
    TextStyle {
        color,
        align: Align::Center,
        valign: VAlign::Middle,
        ..TextStyle::default()
    }
}

/// Shape text style and autofit when a shape has no text yet, inheriting `editor.default_shape`.
pub(crate) fn default_shape_text_style_for_default(
    default_shape: Option<&coursecraft_course::DefaultShapeStyle>,
    fill: &Color,
) -> (TextStyle, coursecraft_course::Autofit) {
    if let Some(ds) = default_shape {
        let style = ds
            .text_style
            .clone()
            .unwrap_or_else(|| default_shape_text_style(fill));
        let autofit = ds.autofit.unwrap_or(coursecraft_course::Autofit::None);
        return (style, autofit);
    }
    (
        default_shape_text_style(fill),
        coursecraft_course::Autofit::None,
    )
}

fn format_group_state_label(state: &str) -> String {
    crate::states::state_label(state).into_owned()
}

#[allow(clippy::too_many_arguments)]
fn show_multi_marker_section(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    group_ids: &[String],
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    if !props.multi_marker {
        return;
    }
    inspector_separator(ui);
    inspector_section_header(ui, tl!("Marker"));
    inputs::show_marker_label_controls(ui, props, slide_id, group_ids, actions_to_run);
}

fn show_multi_properties(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return;
    };
    let objects: Vec<coursecraft_course::Object> = editor
        .selection
        .ids()
        .iter()
        .filter_map(|id| slide.object(id).map(|(object, _)| object.clone()))
        .collect();
    if objects.is_empty() {
        return;
    }
    let is_one_group = editor.selection.is_one_group(&editor.session.course);
    let selected_group_id = is_one_group
        .then(|| objects.first().and_then(|object| object.group.clone()))
        .flatten();
    let interactive_group = selected_group_id
        .as_deref()
        .and_then(|gid| slide.interactive_group(gid))
        .map(|(g, _)| g.clone());
    let group_states: Vec<String> = selected_group_id
        .as_deref()
        .filter(|_| interactive_group.is_some())
        .map(|gid| {
            let mut states = vec![
                "normal".to_owned(),
                "hidden".to_owned(),
                "disabled".to_owned(),
            ];
            let mut extra: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
            for member in slide.group_members(gid) {
                for st in &member.states {
                    if !matches!(st.name.as_str(), "normal" | "hidden" | "disabled") {
                        extra.insert(st.name.clone());
                    }
                }
            }
            states.extend(extra);
            states
        })
        .unwrap_or_default();
    let master_view = editor.ui.master_view;
    let group_ids: Vec<String> = objects.iter().map(|object| object.id.clone()).collect();
    let font_families = editor.ui.properties_lists.font_families.clone();
    let system_fonts = editor.ui.system_fonts.as_deref();
    let mut font_requests: Vec<crate::EditorRequest> = Vec::new();
    let mut open_trigger_for_group: Option<String> = None;
    let props = &mut editor.ui.properties;
    let count_u64 = u64::try_from(objects.len()).unwrap_or(u64::MAX);
    let header = if is_one_group {
        crate::i18n::I18N.trn(
            crate::i18n::current(),
            count_u64,
            "Group of {n} object",
            "Group of {n} objects",
        )
    } else {
        crate::i18n::I18N.trn(
            crate::i18n::current(),
            count_u64,
            "{n} object selected",
            "{n} objects selected",
        )
    };
    ui.label(
        RichText::new(header)
            .strong()
            .size(coursecraft_render::SIZE_BODY)
            .color(p.text),
    );

    ui.horizontal(|ui| {
        let label = if is_one_group {
            tl!("Ungroup")
        } else {
            tl!("Group")
        };
        let command = if is_one_group {
            "object.ungroup"
        } else {
            "object.group"
        };
        let enabled = objects.len() >= 2;
        let response = ui.add_enabled(enabled, egui::Button::new(label));
        let response = if enabled {
            response
        } else {
            response.on_disabled_hover_text(tl!("Select at least two objects"))
        };
        if response.clicked() {
            actions_to_run.push((
                command,
                serde_json::json!({
                    "slide": slide.id,
                    "objects": group_ids,
                }),
            ));
        }
    });

    if let Some(ref group_id) = selected_group_id
        && !master_view
    {
        ui.add_space(coursecraft_render::SPACE_SM);
        let mut interactive = interactive_group.is_some();
        let cb = crate::widgets::checkbox(ui, &mut interactive, tl!("Act as one button"))
            .on_hover_text(tl!(
                "Share hover, down, selected, visited, and disabled states across all objects in this group"
            ));
        if cb.changed() {
            actions_to_run.push((
                "group.set_interactive",
                serde_json::json!({
                    "slide": slide.id,
                    "group": group_id,
                    "interactive": interactive,
                }),
            ));
        }

        if let Some(ref group) = interactive_group {
            ui.add_space(coursecraft_render::SPACE_SM);

            inspector_row(ui, "Name", |ui| {
                let rem_w = ui.available_width().max(30.0);
                let r = crate::widgets::text_field_sized(
                    ui,
                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                    TextEdit::singleline(&mut props.group_name)
                        .align(egui::Align2::LEFT_CENTER)
                        .id_salt("prop_group_name"),
                );
                props.group_name_rect = Some(r.rect);
                if is_committed(&r, ui) && props.group_name != group.name {
                    actions_to_run.push((
                        "group.update",
                        serde_json::json!({
                            "slide": slide.id,
                            "group": group_id,
                            "name": props.group_name,
                        }),
                    ));
                }
            });

            inspector_row(ui, "Initial state", |ui| {
                let rem_w = ui.available_width().max(30.0);
                let mut current_state = group.initial_state.clone();
                crate::widgets::styled_combo(ui, "prop_group_initial_state", rem_w)
                    .selected_text(format_group_state_label(&current_state))
                    .show_ui(ui, |ui| {
                        for state in &group_states {
                            let label = format_group_state_label(state);
                            if ui
                                .selectable_value(&mut current_state, state.clone(), label)
                                .clicked()
                                && current_state != group.initial_state
                            {
                                actions_to_run.push((
                                    "group.update",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "group": group_id,
                                        "initial_state": state,
                                    }),
                                ));
                            }
                        }
                    });
            });

            inspector_row(ui, "Accessible description", |ui| {
                let rem_w = ui.available_width().max(30.0);
                let r = crate::widgets::text_field_sized(
                    ui,
                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                    TextEdit::singleline(&mut props.group_description)
                        .align(egui::Align2::LEFT_CENTER)
                        .id_salt("prop_group_description"),
                );
                props.group_description_rect = Some(r.rect);
                let current = group.description.as_deref().unwrap_or("");
                if is_committed(&r, ui) && props.group_description.trim() != current {
                    let value = if props.group_description.trim().is_empty() {
                        Json::Null
                    } else {
                        Json::String(props.group_description.trim().to_owned())
                    };
                    actions_to_run.push((
                        "group.update",
                        serde_json::json!({
                            "slide": slide.id,
                            "group": group_id,
                            "description": value,
                        }),
                    ));
                }
            });

            inspector_row(ui, "Focus order", |ui| {
                let mut order = props.group_focus_order.unwrap_or(0);
                let r = ui.add(DragValue::new(&mut order).speed(1.0));
                if r.changed() {
                    props.group_focus_order = Some(order);
                }
                let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (r.drag_stopped() || r.lost_focus() || enter)
                    && props.group_focus_order != group.focus_order
                {
                    let committed = props.group_focus_order.unwrap_or(order);
                    props.group_focus_order = Some(committed);
                    actions_to_run.push((
                        "group.update",
                        serde_json::json!({
                            "slide": slide.id,
                            "group": group_id,
                            "focus_order": committed,
                        }),
                    ));
                }
                if ui
                    .add_enabled(
                        props.group_focus_order.is_some(),
                        egui::Button::new(tl!("Clear"))
                            .min_size(vec2(24.0, coursecraft_render::CONTROL_COMPACT)),
                    )
                    .on_disabled_hover_text(tl!("No focus order set"))
                    .clicked()
                {
                    props.group_focus_order = None;
                    actions_to_run.push((
                        "group.update",
                        serde_json::json!({
                            "slide": slide.id,
                            "group": group_id,
                            "focus_order": Json::Null,
                        }),
                    ));
                }
            });

            ui.add_space(coursecraft_render::SPACE_SM);
            if ui
                .add(
                    egui::Button::new(tl!("Add trigger…"))
                        .min_size(vec2(0.0, coursecraft_render::CONTROL_COMPACT)),
                )
                .clicked()
            {
                open_trigger_for_group = Some(group_id.clone());
            }
        }
    }

    show_multi_marker_section(ui, props, &slide.id, &group_ids, actions_to_run);

    size::show_multi(
        ui,
        &mut editor.ui.panels,
        props,
        &slide.id,
        &objects,
        actions_to_run,
    );

    if props.multi_text {
        inspector_separator(ui);
        inspector_section_header(ui, "Text");

        // One weight when every text box draws at the same one.
        let mut weights = objects.iter().filter_map(|object| match &object.kind {
            ObjectKind::Text {
                text, style, runs, ..
            } => Some(weight_for_range(runs, style, (0, text.chars().count()))),
            _ => None,
        });
        let first_weight = weights.next().flatten();
        let multi_weight = first_weight.filter(|w| weights.all(|o| o == Some(*w)));
        inspector_row(ui, "Font", |ui| {
            let label = if props.multi_font_mixed {
                tl!("Mixed")
            } else if props.multi_font.is_empty() {
                "Inter"
            } else {
                props.multi_font.as_str()
            };
            if let Some(picked) = crate::font_picker::show_font_picker(
                ui,
                "multi_text",
                label,
                if props.multi_font_mixed {
                    None
                } else {
                    multi_weight
                },
                true,
                &font_families,
                &mut props.recent_fonts,
                system_fonts,
                &mut props.system_fonts_list_requested,
                &mut props.system_font_search,
                &mut font_requests,
            ) {
                use crate::font_picker::FontPickerAction;
                let (family, weight, system) = match picked {
                    FontPickerAction::PickCourseOrRecent { family, weight } => {
                        (family, weight, false)
                    }
                    FontPickerAction::PickSystem { family, weight } => (family, weight, true),
                    FontPickerAction::AddFont => {
                        props.add_font_requested = true;
                        return;
                    }
                };
                if system
                    || props.multi_font_mixed
                    || props.multi_font != family
                    || weight.is_some()
                {
                    props.multi_font = family.clone();
                    props.multi_font_mixed = false;
                    let steps = objects.iter().map(|object| {
                        let mut params = crate::font_picker::font_fields(&family, weight);
                        params["slide"] = serde_json::json!(slide.id);
                        params["object"] = serde_json::json!(object.id);
                        params["start"] = serde_json::json!(0);
                        params["end"] = serde_json::json!(0);
                        ("text.style_range", params)
                    });
                    if system && let Some(weight) = weight {
                        let steps = steps
                            .map(|(cmd, params)| (cmd.to_owned(), params))
                            .collect();
                        font_requests.push(crate::EditorRequest::AddWeightedSystemFont {
                            family,
                            weight,
                            steps,
                        });
                    } else {
                        actions_to_run.extend(steps);
                        if system {
                            font_requests.push(crate::EditorRequest::AddSystemFont {
                                family,
                                apply: None,
                            });
                        }
                    }
                }
            }
        });

        let multi_family = if props.multi_font_mixed || props.multi_font.is_empty() {
            "Inter".to_owned()
        } else {
            props.multi_font.clone()
        };
        inspector_row(ui, "Weight", |ui| {
            if let Some(w) = weight_combo(ui, "multi_text", &multi_family, false, multi_weight) {
                for object in &objects {
                    if matches!(object.kind, ObjectKind::Text { .. }) {
                        actions_to_run.push((
                            "text.style_range",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": object.id,
                                "start": 0,
                                "end": 0,
                                "weight": w,
                                "bold": w >= 600,
                            }),
                        ));
                    }
                }
            }
        });

        inspector_row(ui, "Style", |ui| {
            let bold_tip = crate::menu::tooltip_with_shortcut(
                ui.ctx(),
                tl!("Bold"),
                Some(crate::shortcuts::shortcut_for_action(
                    crate::shortcuts::ShortcutAction::Bold,
                )),
            );
            let bold = props.multi_bold;
            if crate::widgets::mixed_toggle(ui, RichText::new("B").strong(), bold, &bold_tip)
                .clicked()
            {
                let value = bold != Some(true);
                for object in &objects {
                    let needs = MultiTextLook::of(&object.kind)
                        .is_some_and(|look| look.bold != Some(value));
                    if needs {
                        actions_to_run.push((
                            "text.style_range",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": object.id,
                                "start": 0,
                                "end": 0,
                                "bold": value,
                                "weight": null,
                            }),
                        ));
                    }
                }
            }
            let italic_tip = crate::menu::tooltip_with_shortcut(
                ui.ctx(),
                tl!("Italic"),
                Some(crate::shortcuts::shortcut_for_action(
                    crate::shortcuts::ShortcutAction::Italic,
                )),
            );
            let italic = props.multi_italic;
            if crate::widgets::mixed_toggle(ui, RichText::new("I").italics(), italic, &italic_tip)
                .clicked()
            {
                let value = italic != Some(true);
                for object in &objects {
                    let needs = MultiTextLook::of(&object.kind)
                        .is_some_and(|look| look.italic != Some(value));
                    if needs {
                        actions_to_run.push((
                            "text.style_range",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": object.id,
                                "start": 0,
                                "end": 0,
                                "italic": value,
                            }),
                        ));
                    }
                }
            }
            let underline_tip = crate::menu::tooltip_with_shortcut(
                ui.ctx(),
                tl!("Underline"),
                Some(crate::shortcuts::shortcut_for_action(
                    crate::shortcuts::ShortcutAction::Underline,
                )),
            );
            let underline = props.multi_underline;
            if crate::widgets::mixed_toggle(
                ui,
                RichText::new("U").underline(),
                underline,
                &underline_tip,
            )
            .clicked()
            {
                let value = underline != Some(true);
                for object in &objects {
                    let needs = MultiTextLook::of(&object.kind)
                        .is_some_and(|look| look.underline != Some(value));
                    if needs {
                        actions_to_run.push((
                            "text.style_range",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": object.id,
                                "start": 0,
                                "end": 0,
                                "underline": value,
                            }),
                        ));
                    }
                }
            }
        });

        inspector_row(ui, "Size", |ui| {
            let mixed = props.multi_text_size_mixed;
            let mut size_val = if mixed {
                16.0
            } else {
                parse_finite(&props.multi_text_size).unwrap_or(16.0)
            };
            let orig_size = size_val;
            let unit = props.text_unit;
            let r = unit.drag_px(ui, &mut size_val, 0.5, 1.0..=400.0, mixed);
            if r.changed() {
                props.multi_text_size = format!("{size_val}");
                props.multi_text_size_mixed = false;
            }
            let valid = size_val.is_finite()
                && (1.0..=400.0).contains(&size_val)
                && !props.multi_text_size_mixed;
            let phase = crate::drag_preview::handle_drag_many(
                ui,
                &r,
                &mut size_val,
                orig_size,
                valid,
                &slide.id,
                |v| {
                    let mut cmds = Vec::new();
                    for object in &objects {
                        let needs = MultiTextLook::of(&object.kind)
                            .is_some_and(|look| look.size.is_none_or(|s| !unit.same(s, v)));
                        if needs {
                            cmds.push((
                                "text.style_range",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": object.id,
                                    "start": 0,
                                    "end": 0,
                                    "size": v,
                                }),
                            ));
                        }
                    }
                    cmds
                },
                actions_to_run,
            );
            if phase == crate::drag_preview::DragPhase::Cancelled {
                let mut sizes = objects
                    .iter()
                    .filter_map(|object| MultiTextLook::of(&object.kind))
                    .map(|look| look.size);
                let same_size = sizes.next().is_none_or(|first| {
                    first.is_some_and(|first| {
                        sizes.all(|s| s.is_some_and(|s| (s - first).abs() < 0.001))
                    })
                });
                if same_size {
                    props.multi_text_size = format!("{size_val}");
                    props.multi_text_size_mixed = false;
                } else {
                    props.multi_text_size.clear();
                    props.multi_text_size_mixed = true;
                }
            }
        });

        let (color_response, valid_color) = show_color_field(
            ui,
            "Colour",
            &mut props.multi_text_color,
            "prop_multi_text_color",
        );
        if is_committed(&color_response, ui)
            && valid_color
            && !props.multi_text_color.trim().is_empty()
        {
            let color = props.multi_text_color.trim().to_owned();
            for object in &objects {
                let needs = MultiTextLook::of(&object.kind)
                    .is_some_and(|look| look.color.as_deref() != Some(color.as_str()));
                if needs {
                    actions_to_run.push((
                        "text.style_range",
                        serde_json::json!({
                            "slide": slide.id,
                            "object": object.id,
                            "start": 0,
                            "end": 0,
                            "color": color,
                        }),
                    ));
                }
            }
        }

        inspector_row(ui, "Align", |ui| {
            let current = props.multi_align;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().button_padding.x = 2.0;
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().item_spacing.y = 2.0;
                for (align, label) in [
                    (Align::Left, tl!("Left")),
                    (Align::Center, tl!("Centre")),
                    (Align::Right, tl!("Right")),
                    (Align::Justify, tl!("Justify")),
                ] {
                    if ui.selectable_label(current == Some(align), label).clicked() {
                        let name = match align {
                            Align::Left => "left",
                            Align::Center => "center",
                            Align::Right => "right",
                            Align::Justify => "justify",
                        };
                        for object in &objects {
                            let needs = matches!(
                                &object.kind,
                                ObjectKind::Text { style, .. } if style.align != align
                            );
                            if needs {
                                actions_to_run.push((
                                    "text.set_paragraph",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": object.id,
                                        "align": name,
                                    }),
                                ));
                            }
                        }
                    }
                }
            });
        });
    }

    if props.multi_fill_allowed {
        inspector_separator(ui);
        inspector_row(ui, "Fill", |ui| {
            let mut checked = props.multi_fill_enabled == Some(true);
            let r = crate::widgets::checkbox_indeterminate(
                ui,
                &mut checked,
                "",
                props.multi_fill_enabled.is_none(),
            );
            if r.changed() {
                props.multi_fill_enabled = Some(checked);
                if !checked {
                    for object in &objects {
                        let (mut kind, fill_color, fill_style) = match &object.kind {
                            ObjectKind::Shape {
                                fill, fill_style, ..
                            }
                            | ObjectKind::Button {
                                fill, fill_style, ..
                            } if fill.0 != "#00000000" => (
                                serde_json::to_value(&object.kind).unwrap_or(Json::Null),
                                fill.0.as_str(),
                                fill_style.clone(),
                            ),
                            _ => continue,
                        };
                        props.remember_fill(&slide.id, &object.id, None, fill_color, fill_style);
                        kind["fill"] = serde_json::json!("#00000000");
                        kind["fill_style"] = Json::Null;
                        actions_to_run.push((
                            "object.update",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": object.id,
                                "kind": kind,
                            }),
                        ));
                    }
                } else {
                    for object in &objects {
                        let (mut kind, default_color) = match &object.kind {
                            ObjectKind::Shape { fill, .. } if fill.0 == "#00000000" => (
                                serde_json::to_value(&object.kind).unwrap_or(Json::Null),
                                "#D0D7DE",
                            ),
                            ObjectKind::Button { fill, .. } if fill.0 == "#00000000" => (
                                serde_json::to_value(&object.kind).unwrap_or(Json::Null),
                                "#2F6FEB",
                            ),
                            _ => continue,
                        };
                        let (next_color, next_style) = props.restore_fill(
                            &slide.id,
                            &object.id,
                            None,
                            &props.multi_fill,
                            default_color,
                        );
                        kind["fill"] = serde_json::json!(next_color);
                        kind["fill_style"] = fill_style_json(&next_style);
                        actions_to_run.push((
                            "object.update",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": object.id,
                                "kind": kind,
                            }),
                        ));
                    }
                }
            }
            if props.multi_fill_enabled != Some(false) {
                let (fill_response, valid_fill) =
                    show_color_field(ui, "", &mut props.multi_fill, "prop_multi_fill");
                if is_committed(&fill_response, ui)
                    && valid_fill
                    && !props.multi_fill.trim().is_empty()
                {
                    let fill = props.multi_fill.trim().to_owned();
                    for object in &objects {
                        let (kind, needs) = match &object.kind {
                            ObjectKind::Shape { fill: current, .. }
                            | ObjectKind::Button { fill: current, .. } => {
                                let mut kind =
                                    serde_json::to_value(&object.kind).unwrap_or(Json::Null);
                                kind["fill"] = serde_json::json!(fill);
                                (kind, current.0 != fill)
                            }
                            _ => continue,
                        };
                        if needs {
                            actions_to_run.push((
                                "object.update",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": object.id,
                                    "kind": kind,
                                }),
                            ));
                        }
                    }
                }
            }
        });
        let all_shapes = objects
            .iter()
            .all(|object| matches!(object.kind, ObjectKind::Shape { .. }));
        if all_shapes {
            inspector_separator(ui);
            let mut outline_edit = None;
            // The commands that make `edit` with what the panel shows, for the objects it changes.
            let edit_outlines = |props: &PropertiesState, width: f32, edit: OutlineEdit| {
                let shown = outline_json(
                    &props.shape_outline_color,
                    width,
                    props.shape_outline_dash,
                    &props.shape_outline_dash_pattern,
                    props.shape_outline_join,
                    &props.shape_outline_extra,
                );
                outline_edit_commands(&slide.id, &objects, &shown, edit)
            };
            inspector_row(ui, "Outline", |ui| {
                let mut checked = props.multi_outline_enabled == Some(true);
                let r = crate::widgets::checkbox_indeterminate(
                    ui,
                    &mut checked,
                    "",
                    props.multi_outline_enabled.is_none(),
                );
                if r.changed() {
                    props.shape_outline_enabled = checked;
                    props.multi_outline_enabled = Some(checked);
                    outline_edit = Some(OutlineEdit::Shown(checked));
                }
            });
            if props.multi_outline_enabled != Some(false) {
                inspector_row(ui, "Colour", |ui| {
                    let (cr, valid_color) = show_color_field(
                        ui,
                        "",
                        &mut props.shape_outline_color,
                        "prop_multi_shape_outline_color",
                    );
                    if is_committed(&cr, ui) && valid_color {
                        outline_edit = Some(OutlineEdit::Colour);
                    }
                });
                inspector_row(ui, "Width", |ui| {
                    let rem_w = ui.available_width().max(30.0);
                    let orig_w = props.shape_outline_width;
                    let r = add_drag_left(
                        ui,
                        [rem_w, coursecraft_render::CONTROL_COMPACT],
                        DragValue::new(&mut props.shape_outline_width)
                            .speed(0.25)
                            .range(0.0..=50.0)
                            .suffix(" px"),
                    );
                    let valid = props.shape_outline_width.is_finite()
                        && (0.0..=50.0).contains(&props.shape_outline_width);
                    let mut width_val = props.shape_outline_width;
                    crate::drag_preview::handle_drag_many(
                        ui,
                        &r,
                        &mut width_val,
                        orig_w,
                        valid,
                        &slide.id,
                        |w| edit_outlines(props, w, OutlineEdit::Width),
                        actions_to_run,
                    );
                    props.shape_outline_width = width_val;
                });
                let mut dash_preview_id = None;
                if show_dash_controls(
                    ui,
                    "prop_multi_shape_outline",
                    &mut props.shape_outline_dash,
                    &mut props.shape_outline_dash_pattern,
                    &mut props.shape_outline_dash_length,
                    &mut props.shape_outline_gap,
                    &mut dash_preview_id,
                ) {
                    outline_edit = Some(OutlineEdit::Dash);
                } else if let Some(wid) = dash_preview_id {
                    let cmds = edit_outlines(props, props.shape_outline_width, OutlineEdit::Dash);
                    crate::drag_preview::submit_preview(ui.ctx(), wid, &slide.id, cmds);
                }
            }
            if let Some(edit) = outline_edit {
                actions_to_run.extend(edit_outlines(props, props.shape_outline_width, edit));
            }
        }
    }

    inspector_separator(ui);
    inspector_row(ui, "Opacity", |ui| {
        let orig_opacity = objects.first().map_or(props.opacity, |o| o.opacity);
        let response = add_inspector_slider(
            ui,
            egui::Slider::new(&mut props.opacity, 0.0..=1.0)
                .custom_formatter(|value, _| format!("{:.0}%", value * 100.0))
                .custom_parser(parse_opacity_percent),
        );
        props.opacity_rect = Some(response.rect);
        // Allow an explicit edit that aligns other objects to the first
        // object's opacity; `track_drag_value` ignores unchanged commits.
        let valid = props.opacity.is_finite() && {
            let opacity = coursecraft_course::clamp_opacity(props.opacity);
            objects.iter().any(|o| (opacity - o.opacity).abs() > 0.001)
        };
        let mut op_val = props.opacity;
        let phase = crate::drag_preview::handle_drag_many(
            ui,
            &response,
            &mut op_val,
            orig_opacity,
            valid,
            &slide.id,
            |v| {
                let opacity = coursecraft_course::clamp_opacity(v);
                objects
                    .iter()
                    .filter(|object| (opacity - object.opacity).abs() > 0.001)
                    .map(|object| {
                        (
                            "object.set_opacity",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": object.id,
                                "opacity": opacity,
                            }),
                        )
                    })
                    .collect()
            },
            actions_to_run,
        );
        props.opacity = if phase == crate::drag_preview::DragPhase::Commit {
            coursecraft_course::clamp_opacity(op_val)
        } else {
            op_val
        };
    });

    inspector_separator(ui);
    inspector_row(ui, "Decorative", |ui| {
        let mut checked = props.multi_decorative.unwrap_or(false);
        let response = crate::widgets::checkbox(ui, &mut checked, "");
        if props.multi_decorative.is_none() {
            ui.label(
                RichText::new(tl!("Mixed"))
                    .size(coursecraft_render::SIZE_SMALL)
                    .color(p.text_tertiary),
            );
        }
        if response.changed() {
            for object in &objects {
                if object.decorative != checked {
                    actions_to_run.push((
                        "object.update",
                        serde_json::json!({
                            "slide": slide.id,
                            "object": object.id,
                            "decorative": checked,
                        }),
                    ));
                }
            }
        }
    });

    editor.pending_requests.append(&mut font_requests);
    if let Some(group_id) = open_trigger_for_group {
        let slide_clone = slide.clone();
        let selected_layer = editor.selection.layer.clone();
        editor.ui.trigger_form = Some(
            crate::triggers::TriggerFormState::new_for_owner(
                &slide_clone,
                selected_layer.as_deref(),
                &editor.session.course,
            )
            .with_selected_object(&slide_clone, Some(&group_id)),
        );
    }
}

/// Style › Fill for a text box: the colour behind its text, or none (`text.set_fill`).
/// States do not change it, so the row is read-only while a state is edited.
fn show_text_fill_row(
    ui: &mut Ui,
    (slide_id, obj): (&str, &coursecraft_course::Object),
    in_state: bool,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let ObjectKind::Text { fill, .. } = &obj.kind else {
        return;
    };
    let (fill, obj_id) = (fill.as_ref(), obj.id.as_str());
    inspector_row(ui, "Fill", |ui| {
        ui.add_enabled_ui(!in_state, |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let mut on = fill.is_some();
            let toggled = ui
                .add(egui::Checkbox::without_text(&mut on))
                .on_hover_text(tl!("Fill the text box behind its text"))
                .changed();
            let mut hex = fill.map_or_else(|| "#FFFFFF".to_owned(), |c| c.0.clone());
            let picked = color_swatch_picker(ui, &mut hex, ("prop_text_fill", obj_id), 18.0, 4);
            let hex = hex.trim().to_owned();
            let next = if toggled && !on {
                Some(None)
            } else if (picked || toggled) && parse_color(&Color(hex.clone())).is_some() {
                Some(Some(hex))
            } else {
                None
            };
            if let Some(next) = next
                && next.as_deref() != fill.map(|c| c.0.as_str())
            {
                actions_to_run.push((
                    "text.set_fill",
                    serde_json::json!({ "slide": slide_id, "object": obj_id, "fill": next }),
                ));
            }
        })
        .response
        .on_disabled_hover_text(crate::tl!(crate::STATE_LOCK_TOOLTIP));
    });
}

#[allow(clippy::cognitive_complexity)]
fn show_object_properties(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    use crate::panels::Section;
    let mut font_requests: Vec<crate::EditorRequest> = Vec::new();
    let mut replace_image_requested = false;
    let mut replace_audio_requested = false;
    let audio_window = editor.audio_window_open();
    let mut edit_audio_requested = false;
    let mut edit_video_requested = false;
    let mut replace_video_requested = false;
    let mut edit_captions_requested = false;
    let mut transcribe_requested = false;
    let mut cancel_transcribe_requested = false;
    let mut sync_to_narration_requested = false;
    let mut captions_from_transcript_requested = false;
    let mut pick_captions_requested = false;
    let mut generate_captions_requested = false;
    let mut reset_natural_size_src: Option<String> = None;
    let mut suggest_alt_requested = false;
    let mut crop_action = CropAction::None;
    let mut edit_points_requested = false;
    // Resolve cached transcript word count before borrowing `slide` so
    // repeated Properties frames reuse `editor.transcript_cache` instead of
    // reparsing the sidecar JSON every frame.
    let transcript_src: Option<String> = editor.selection.object.as_deref().and_then(|oid| {
        crate::transcription::media_src_for_object(editor, &editor.selection.slide, oid)
    });
    let transcript_word_count: Option<usize> = transcript_src
        .as_deref()
        .and_then(|src| editor.transcript_for(src).map(|t| t.words.len()));

    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        ui.label(tl!("No slide selected"));
        return;
    };

    let Some(ref obj_id) = editor.selection.object else {
        return;
    };
    let Some((obj, _)) = slide.object(obj_id) else {
        ui.label(tl!("Object not found"));
        return;
    };
    let cue_duration_ms = match slide.object(obj_id) {
        Some((_, Some(layer))) => slide
            .layer(layer)
            .map(|layer| layer.duration_ms)
            .unwrap_or(slide.duration_ms),
        _ => slide.duration_ms,
    };
    editor.ui.properties_lists.ensure(
        editor.session.revision,
        &editor.session.course,
        &editor.media,
    );
    let selected_cell = editor.ui.table_cell;
    let table_cell_range = editor.ui.table_range(obj);
    let table_inline_cell = editor
        .ui
        .inline_edit
        .as_ref()
        .and_then(|e| (e.slide == slide.id && e.object == obj.id).then_some(e.cell))
        .flatten();
    let playhead_ms = editor.ui.timeline.playhead_ms;
    // Crop mode needs the decoded picture; look it up before the props borrow.
    let src_loaded = match &obj.kind {
        ObjectKind::Image { src, .. } => is_loaded_image(&editor.media_cache, src),
        _ => false,
    };
    let picture_original = match &obj.kind {
        ObjectKind::Image { src, crop, .. } => editor
            .loaded_image_size(src)
            .and_then(|natural| size::original_size(natural, *crop)),
        _ => None,
    };
    let editing_state_mode = editor.is_editing_custom_state();
    let picture_more_open = editor
        .ui
        .panels
        .sections
        .is_more_open(Section::ObjectPicture);
    let audio_source_ok = matches!(
        &obj.kind,
        ObjectKind::Audio { src, .. } if editor.media_contains(src)
    );
    let video_source_ok = matches!(
        &obj.kind,
        ObjectKind::Video { src, .. } if editor.media_contains(src)
    );
    let desktop_video_edit = editor.file_ops_available && !cfg!(target_arch = "wasm32");
    let caption_source_ok = match &obj.kind {
        ObjectKind::Audio { src, .. } | ObjectKind::Video { src, .. } => editor
            .media
            .iter()
            .find(|(name, _)| name == src)
            .is_some_and(|(_, bytes)| bytes.len() <= coursecraft_ai::MAX_AUDIO_UPLOAD),
        _ => false,
    };
    let video_preview_error: Option<&str> = match &obj.kind {
        ObjectKind::Video { .. } => editor.timeline_playback.video_error_for(&obj.id),
        _ => None,
    };
    let transcript_media_present = transcript_src
        .as_deref()
        .is_some_and(|src| editor.media_contains(src));
    let active_transcribe: Option<(usize, usize)> = editor
        .transcription
        .active_job
        .as_ref()
        .filter(|job| {
            transcript_src
                .as_ref()
                .is_some_and(|src| &job.media_src == src)
                && job.slide_id == slide.id
                && job.object_id == obj.id
        })
        .map(|job| (job.done_chunks, job.total_chunks));
    let transcription_available = editor.transcription_available;
    // Probed file length of the selected clip, for its clip map in the
    // Removed parts rows and the cue editor bounds below.
    let media_file_ms = match &obj.kind {
        ObjectKind::Audio { src, .. } => crate::timeline::cuts::probed_file_ms(editor, false, src),
        ObjectKind::Video { src, .. } => crate::timeline::cuts::probed_file_ms(editor, true, src),
        _ => None,
    };

    let course_epoch = editor.course_epoch();
    let canvas_lang_snapshot = editor
        .ui
        .languages
        .canvas_language(&editor.session.course)
        .map(ToOwned::to_owned)
        .map(|tag| {
            let texts = editor.ui.course.languages.texts(
                &editor.session.course,
                editor.session.revision,
                &tag,
            );
            (tag, texts)
        });
    let prop_lang =
        canvas_lang_snapshot
            .as_ref()
            .map(|(tag, texts)| crate::languages::PropertyLanguage {
                course: &editor.session.course,
                tag,
                texts: texts.as_slice(),
            });
    let props = &mut editor.ui.properties;
    let lists = &editor.ui.properties_lists;
    let system_fonts = editor.ui.system_fonts.as_deref();

    let panels: Vec<(String, String)> = {
        let layer = slide.object(obj_id).and_then(|(_, layer)| layer);
        let objects = match layer {
            Some(id) => slide
                .layer(id)
                .map_or(&[][..], |layer| layer.objects.as_slice()),
            None => slide.objects.as_slice(),
        };
        objects
            .iter()
            .filter(|object| matches!(object.kind, ObjectKind::ScrollPanel { .. }))
            .map(|object| {
                (
                    object.id.clone(),
                    crate::triggers::object_name(slide, &object.id),
                )
            })
            .collect()
    };

    let state_edit_locked = editor
        .ui
        .editing_state
        .as_ref()
        .is_some_and(crate::StateEditSession::is_custom);
    let state_ctx_owned = editor
        .ui
        .editing_state
        .as_ref()
        .filter(|s| s.is_custom() && s.slide_id == slide.id && s.object_id == obj.id)
        .and_then(|s| {
            obj.states
                .iter()
                .find(|st| st.name == s.state_name)
                .map(|st| (s.state_name.clone(), st.clone()))
        });
    let state_ctx = state_ctx_owned.as_ref().map(|(name, st)| StateEditCtx {
        slide_id: &slide.id,
        object_id: &obj.id,
        state_name: name,
        state: st,
    });
    let state_ctx_ref = state_ctx.as_ref();

    // Header: the name with the kind's icon at its end, then opacity.
    ui.add_enabled_ui(!state_edit_locked, |ui| {
        inspector_row(ui, "Name", |ui| {
            let icon_w = 16.0 + ui.spacing().item_spacing.x;
            let rem_w = (ui.available_width() - icon_w).max(30.0);
            let r = crate::widgets::text_field_sized(
                ui,
                [rem_w, coursecraft_render::CONTROL_COMPACT],
                TextEdit::singleline(&mut props.name)
                    .align(crate::i18n::text_edit_align())
                    .id_salt("prop_obj_name")
                    .hint_text(crate::object_names::name_without_author(slide, obj)),
            );
            ui.label(
                coursecraft_render::icon(crate::timeline_bars::kind_icon(&obj.kind), 16.0)
                    .color(coursecraft_render::palette(ui.ctx()).text_secondary),
            );
            if is_committed(&r, ui) && props.name != obj.name {
                actions_to_run.push((
                    "object.update",
                    serde_json::json!({
                        "slide": slide.id,
                        "object": obj.id,
                        "name": props.name.trim(),
                    }),
                ));
            }
        });
    })
    .response
    .on_disabled_hover_text(crate::tl!(crate::STATE_LOCK_TOOLTIP));

    let opacity_overridden = state_ctx_ref.is_some_and(|ctx| ctx.state.opacity.is_some());
    let mut opacity_action = None;
    inspector_row_state(
        ui,
        "Opacity",
        state_ctx_ref,
        opacity_overridden,
        "Opacity",
        serde_json::json!({ "opacity": null }),
        actions_to_run,
        |ui| {
            let response = add_inspector_slider(
                ui,
                egui::Slider::new(&mut props.opacity, 0.0..=1.0)
                    .custom_formatter(|value, _| format!("{:.0}%", value * 100.0))
                    .custom_parser(parse_opacity_percent),
            );
            props.opacity_rect = Some(response.rect);
            let base_or_curr = state_ctx_ref
                .and_then(|ctx| ctx.state.opacity)
                .unwrap_or(obj.opacity);
            let mut op_val = props.opacity;
            let clamped = coursecraft_course::clamp_opacity(op_val);
            let valid = op_val.is_finite() && (clamped - base_or_curr).abs() > 0.001;
            let phase = crate::drag_preview::handle_drag(
                ui,
                &response,
                &mut op_val,
                base_or_curr,
                valid,
                &slide.id,
                |v| {
                    let opacity = coursecraft_course::clamp_opacity(v);
                    if let Some(ctx) = state_ctx_ref {
                        patch_state_action(ctx, serde_json::json!({ "opacity": opacity }))
                    } else {
                        (
                            "object.set_opacity",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "opacity": opacity,
                            }),
                        )
                    }
                },
                &mut opacity_action,
            );
            props.opacity = if phase == crate::drag_preview::DragPhase::Commit {
                coursecraft_course::clamp_opacity(op_val)
            } else {
                op_val
            };
        },
    );
    if let Some(act) = opacity_action {
        actions_to_run.push(act);
    }

    // Style: shape, fill, outline and effects.
    if begin_section(&mut editor.ui.panels, ui, Section::ObjectStyle) {
        match &obj.kind {
            ObjectKind::Text { outline, .. } => {
                show_text_fill_row(
                    ui,
                    (&slide.id, obj),
                    state_ctx_ref.is_some(),
                    actions_to_run,
                );
                let outline_overridden = state_ctx_ref
                    .is_some_and(|ctx| ctx.state.outline.is_some() || ctx.state.clear_outline);
                let eff_outline = match state_ctx_ref {
                    Some(ctx) if ctx.state.clear_outline => None,
                    Some(ctx) if ctx.state.outline.is_some() => ctx.state.outline.as_ref(),
                    _ => outline.as_ref(),
                };
                let mut row_actions: Vec<(&'static str, Json)> = Vec::new();
                inspector_row_state(
                    ui,
                    "Outline",
                    state_ctx_ref,
                    outline_overridden,
                    "Outline",
                    serde_json::json!({ "outline": null, "clear_outline": false }),
                    actions_to_run,
                    |ui| {
                        let actions_to_run = &mut row_actions;
                        let mut has_border = eff_outline.is_some();
                        let mut changed =
                            crate::widgets::checkbox(ui, &mut has_border, "").changed();
                        let mut cur =
                            eff_outline
                                .cloned()
                                .unwrap_or_else(|| coursecraft_course::Outline {
                                    color: coursecraft_course::Color("#1F1F1F".to_owned()),
                                    width: 1.0,
                                    dash: coursecraft_course::DashStyle::Solid,
                                    dash_pattern: None,
                                    join: coursecraft_course::LineJoin::Miter,
                                    miter_limit: None,
                                    cap: Default::default(),
                                    gradient: None,
                                });
                        let scope = egui::Id::unique((
                            &slide.id,
                            &obj.id,
                            state_ctx_ref.map(|ctx| ctx.state_name),
                        ));
                        if has_border {
                            // The outline comes from the document every frame: edit a buffer and
                            // commit once, so a drag or a typed number is one undo step.
                            let id =
                                ui.make_persistent_id(("prop_text_border_width", obj.id.as_str()));
                            let (_, committed) = crate::drag_preview::live_committed_drag(
                                ui,
                                id,
                                cur.width,
                                |d| d.speed(0.25).range(0.5..=50.0).suffix(" px"),
                                &slide.id,
                                |width| {
                                    let mut next = cur.clone();
                                    next.width = width;
                                    if let Some(ctx) = state_ctx_ref {
                                        patch_state_action(
                                            ctx,
                                            serde_json::json!({ "outline": next }),
                                        )
                                    } else {
                                        let mut kind =
                                            serde_json::to_value(&obj.kind).unwrap_or(Json::Null);
                                        kind["outline"] =
                                            serde_json::to_value(&next).unwrap_or(Json::Null);
                                        (
                                            "object.update",
                                            serde_json::json!({
                                                "slide": slide.id,
                                                "object": obj.id,
                                                "kind": kind,
                                            }),
                                        )
                                    }
                                },
                            );
                            if let Some((width, _)) = committed {
                                cur.width = width;
                                changed = true;
                            }
                            let border_model = cur.color.0.clone();
                            let outcome = show_color_draft(
                                ui,
                                "",
                                &border_model,
                                "prop_text_border_color",
                                scope,
                            );
                            sync_pending_color_draft(
                                props,
                                ui,
                                "prop_text_border_color",
                                &outcome,
                                &border_model,
                                |hex| {
                                    let mut next = cur.clone();
                                    next.color = coursecraft_course::Color(hex);
                                    if let Some(ctx) = state_ctx_ref {
                                        patch_state_action(
                                            ctx,
                                            serde_json::json!({ "outline": next }),
                                        )
                                    } else {
                                        let mut kind =
                                            serde_json::to_value(&obj.kind).unwrap_or(Json::Null);
                                        kind["outline"] =
                                            serde_json::to_value(&next).unwrap_or(Json::Null);
                                        (
                                            "object.update",
                                            serde_json::json!({
                                                "slide": slide.id,
                                                "object": obj.id,
                                                "kind": kind,
                                            }),
                                        )
                                    }
                                },
                            );
                            if let Some(hex) = outcome.committed {
                                cur.color = coursecraft_course::Color(hex);
                                changed = true;
                            }
                        } else if changed
                            && props.pending_color_draft_commit.as_ref().is_some_and(|p| {
                                p.salt == "prop_text_border_color"
                                    && p.source == scope.with(&cur.color.0)
                            })
                        {
                            props.pending_color_draft_commit = None;
                        }
                        if changed {
                            if let Some(ctx) = state_ctx_ref {
                                let patch = if has_border {
                                    serde_json::json!({ "outline": cur })
                                } else if outline.is_some() {
                                    serde_json::json!({ "clear_outline": true })
                                } else {
                                    serde_json::json!({ "outline": null, "clear_outline": false })
                                };
                                actions_to_run.push(patch_state_action(ctx, patch));
                            } else {
                                let mut kind =
                                    serde_json::to_value(&obj.kind).unwrap_or(Json::Null);
                                kind["outline"] = if has_border {
                                    serde_json::to_value(&cur).unwrap_or(Json::Null)
                                } else {
                                    Json::Null
                                };
                                actions_to_run.push((
                                    "object.update",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "kind": kind,
                                    }),
                                ));
                            }
                        }
                    },
                );
                actions_to_run.extend(row_actions);
            }
            ObjectKind::Button {
                fill,
                fill_style,
                outline: button_outline,
                ..
            } => {
                button_fill_rows(
                    ui,
                    props,
                    slide,
                    obj,
                    fill,
                    fill_style,
                    state_ctx_ref,
                    &lists.media_names,
                    SectionRows::Common,
                    actions_to_run,
                );
                // The border (the shape outline rows), per state like the fill.
                inspector_separator(ui);
                let fill_rect_kept = props.color_rect;
                shape_outline_rows(
                    ui,
                    props,
                    slide,
                    obj,
                    None,
                    fill,
                    button_outline,
                    state_ctx_ref,
                    SectionRows::Common,
                    actions_to_run,
                );
                props.color_rect = fill_rect_kept;
            }
            ObjectKind::Shape {
                shape,
                fill,
                fill_style: _,
                outline,
                adjust,
                ..
            } => {
                let base_kind = serde_json::to_value(&obj.kind).unwrap_or(Json::Null);
                let kind_with = |shape: ShapeKind, fill: &str| -> Json {
                    let mut kind = base_kind.clone();
                    kind["shape"] = serde_json::json!(shape);
                    kind["fill"] = serde_json::json!(fill);
                    kind
                };
                ui.add_enabled_ui(!state_edit_locked, |ui| {
                    inspector_row(ui, "Shape", |ui| {
                        let rem_w = ui.available_width().max(30.0);
                        let response =
                            crate::shape_gallery::shape_picker_button(ui, props.shape_kind, rem_w);
                        egui::Popup::menu(&response)
                            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                            .show(|ui| {
                                let mut picked = None;
                                let output = crate::shape_gallery::show_shape_gallery_selected(
                                    ui,
                                    &mut props.shape_gallery_query,
                                    Some(props.shape_kind),
                                    &mut |pick| {
                                        if let crate::shape_gallery::GalleryPick::Shape(kind) = pick
                                        {
                                            picked = Some(kind);
                                        }
                                    },
                                );
                                props.shape_gallery_rects = output.icons;
                                props.shape_gallery_search_rect = output.search_rect;
                                if let Some(kind) = picked
                                    && kind != props.shape_kind
                                {
                                    props.shape_kind = kind;
                                    let mut kind_json = kind_with(kind, &fill.0);
                                    if !coursecraft_course::shape_allows_text(kind) {
                                        kind_json["text"] = Json::Null;
                                        kind_json["outline"] = Json::Null;
                                    }
                                    actions_to_run.push((
                                        "object.update",
                                        serde_json::json!({
                                            "slide": slide.id,
                                            "object": obj.id,
                                            "kind": kind_json,
                                        }),
                                    ));
                                }
                            });
                    });
                })
                .response
                .on_disabled_hover_text(crate::tl!(crate::STATE_LOCK_TOOLTIP));

                shape_fill_rows(
                    ui,
                    props,
                    slide,
                    obj,
                    shape,
                    fill,
                    state_ctx_ref,
                    &lists.media_names,
                    SectionRows::Common,
                    actions_to_run,
                );

                if !adjust.is_empty() {
                    ui.add_enabled_ui(!state_edit_locked, |ui| {
                        inspector_row(ui, "Adjust", |ui| {
                            if ui.button(tl!("Reset shape")).clicked() {
                                let mut kind = kind_with(*shape, &fill.0);
                                kind["adjust"] = serde_json::json!([]);
                                actions_to_run.push((
                                    "object.update",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "kind": kind,
                                    }),
                                ));
                            }
                        });
                    })
                    .response
                    .on_disabled_hover_text(crate::tl!(crate::STATE_LOCK_TOOLTIP));
                }

                inspector_separator(ui);
                shape_outline_rows(
                    ui,
                    props,
                    slide,
                    obj,
                    Some(shape),
                    fill,
                    outline,
                    state_ctx_ref,
                    SectionRows::Common,
                    actions_to_run,
                );
            }
            ObjectKind::Path { path } => {
                let base_kind = serde_json::to_value(&obj.kind).unwrap_or(Json::Null);
                inspector_row(ui, "Points", |ui| {
                    ui.label(format!("{}", path.points.len()));
                    if ui
                        .add_enabled(
                            !obj.locked && crate::canvas::path_points_editable(path),
                            egui::Button::new(tl!("Edit points")),
                        )
                        .on_disabled_hover_text(if obj.locked {
                            tl!(
                                "A locked object can't be moved, resized, rotated, flipped, text-edited or deleted until you unlock it."
                            )
                        } else {
                            tl!("A vector graphic is moved and resized by its frame")
                        })
                        .clicked()
                    {
                        edit_points_requested = true;
                    }
                });

                let path_outline_overridden = state_ctx_ref
                    .is_some_and(|ctx| ctx.state.outline.is_some() || ctx.state.clear_outline);
                let build_path_outline = |props: &PropertiesState| {
                    outline_json(
                        &props.path_outline_color,
                        props.path_outline_width,
                        props.path_outline_dash,
                        &props.path_outline_dash_pattern,
                        props.path_outline_join,
                        &props.path_outline_extra,
                    )
                };
                let mut row_actions: Vec<(&'static str, Json)> = Vec::new();
                inspector_row_state(
                    ui,
                    "Colour",
                    state_ctx_ref,
                    path_outline_overridden,
                    "Outline",
                    serde_json::json!({ "outline": null, "clear_outline": false }),
                    actions_to_run,
                    |ui| {
                        let actions_to_run = &mut row_actions;
                        let (cr, valid_color) = show_color_field(
                            ui,
                            "",
                            &mut props.path_outline_color,
                            "prop_path_outline_color",
                        );
                        props.color_rect = Some(cr.rect);
                        if is_committed(&cr, ui) && valid_color {
                            let before = state_ctx_ref
                                .and_then(|ctx| ctx.state.outline.as_ref())
                                .unwrap_or(&path.outline);
                            props.path_outline_extra = props
                                .path_outline_extra
                                .with_colour(&props.path_outline_color, Some(&before.color));
                            if let Some(ctx) = state_ctx_ref {
                                actions_to_run.push(patch_state_action(
                                    ctx,
                                    serde_json::json!({ "outline": build_path_outline(props) }),
                                ));
                            } else {
                                let mut kind = base_kind.clone();
                                kind["outline"] = build_path_outline(props);
                                actions_to_run.push((
                                    "object.update",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "kind": kind,
                                    }),
                                ));
                            }
                        }
                    },
                );
                actions_to_run.extend(row_actions);

                inspector_row(ui, "Width", |ui| {
                    let rem_w = ui.available_width().max(30.0);
                    let orig_w = state_ctx_ref
                        .and_then(|ctx| ctx.state.outline.as_ref().map(|o| o.width))
                        .unwrap_or(path.outline.width);
                    let r = add_drag_left(
                        ui,
                        [rem_w, coursecraft_render::CONTROL_COMPACT],
                        DragValue::new(&mut props.path_outline_width)
                            .speed(0.25)
                            .range(0.0..=50.0)
                            .suffix(" px"),
                    );
                    let mut width_val = props.path_outline_width;
                    let phase =
                        crate::drag_preview::track_drag_value(ui, &r, &mut width_val, orig_w);
                    props.path_outline_width = width_val;
                    let valid = width_val.is_finite()
                        && (0.0..=50.0).contains(&width_val)
                        && (width_val - orig_w).abs() > f32::EPSILON;
                    let build_cmd = |p: &PropertiesState| {
                        let out = outline_json(
                            &p.path_outline_color,
                            p.path_outline_width,
                            p.path_outline_dash,
                            &p.path_outline_dash_pattern,
                            p.path_outline_join,
                            &p.path_outline_extra,
                        );
                        if let Some(ctx) = state_ctx_ref {
                            patch_state_action(ctx, serde_json::json!({ "outline": out }))
                        } else {
                            let mut kind = base_kind.clone();
                            kind["outline"] = out;
                            (
                                "object.update",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "kind": kind,
                                }),
                            )
                        }
                    };
                    match phase {
                        crate::drag_preview::DragPhase::Preview => {
                            if valid {
                                crate::drag_preview::submit_preview(
                                    ui.ctx(),
                                    r.id,
                                    &slide.id,
                                    vec![build_cmd(props)],
                                );
                            } else {
                                crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
                            }
                        }
                        crate::drag_preview::DragPhase::Commit if valid => {
                            actions_to_run.push(build_cmd(props));
                        }
                        _ => {}
                    }
                });

                let mut dash_preview_id = None;
                let build_path_dash_cmd = |props: &PropertiesState| {
                    if let Some(ctx) = state_ctx_ref {
                        patch_state_action(
                            ctx,
                            serde_json::json!({ "outline": build_path_outline(props) }),
                        )
                    } else {
                        let mut kind = base_kind.clone();
                        kind["outline"] = build_path_outline(props);
                        (
                            "object.update",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "kind": kind,
                            }),
                        )
                    }
                };
                if show_dash_controls(
                    ui,
                    "prop_path_outline",
                    &mut props.path_outline_dash,
                    &mut props.path_outline_dash_pattern,
                    &mut props.path_outline_dash_length,
                    &mut props.path_outline_gap,
                    &mut dash_preview_id,
                ) {
                    actions_to_run.push(build_path_dash_cmd(props));
                } else if let Some(wid) = dash_preview_id {
                    crate::drag_preview::submit_preview(
                        ui.ctx(),
                        wid,
                        &slide.id,
                        vec![build_path_dash_cmd(props)],
                    );
                }
                let extra = outline_extra::show_outline_extra(
                    ui,
                    "prop_path_outline",
                    &props.path_outline_color,
                    &mut props.path_outline_extra,
                );
                if extra.changed {
                    actions_to_run.push(build_path_dash_cmd(props));
                } else if let Some(wid) = extra.preview {
                    crate::drag_preview::submit_preview(
                        ui.ctx(),
                        wid,
                        &slide.id,
                        vec![build_path_dash_cmd(props)],
                    );
                }

                inspector_separator(ui);
                ui.add_enabled_ui(!state_edit_locked, |ui| {
                    inspector_row(ui, "Begin", |ui| {
                        show_line_end_combo(ui, "prop_path_start_end", &mut props.path_start_end);
                    });
                })
                .response
                .on_disabled_hover_text(crate::tl!(crate::STATE_LOCK_TOOLTIP));
                if props.path_start_end != path.start_end {
                    let mut kind = base_kind.clone();
                    kind["start_end"] = serde_json::json!(props.path_start_end);
                    actions_to_run.push((
                        "object.update",
                        serde_json::json!({
                            "slide": slide.id,
                            "object": obj.id,
                            "kind": kind,
                        }),
                    ));
                }

                ui.add_enabled_ui(!state_edit_locked, |ui| {
                    inspector_row(ui, "End", |ui| {
                        show_line_end_combo(ui, "prop_path_end_end", &mut props.path_end_end);
                    });
                })
                .response
                .on_disabled_hover_text(crate::tl!(crate::STATE_LOCK_TOOLTIP));
                if props.path_end_end != path.end_end {
                    let mut kind = base_kind.clone();
                    kind["end_end"] = serde_json::json!(props.path_end_end);
                    actions_to_run.push((
                        "object.update",
                        serde_json::json!({
                            "slide": slide.id,
                            "object": obj.id,
                            "kind": kind,
                        }),
                    ));
                }

                if let Some(connector) = path.connector {
                    let label = match connector {
                        coursecraft_course::ConnectorStyle::Straight => tl!("Straight"),
                        coursecraft_course::ConnectorStyle::Elbow => tl!("Elbow"),
                        coursecraft_course::ConnectorStyle::Curved => tl!("Curved"),
                    };
                    inspector_row(ui, "Connector", |ui| {
                        let rem_w = ui.available_width().max(30.0);
                        let mut changed = false;
                        crate::widgets::styled_combo(ui, "prop_path_connector", rem_w)
                            .selected_text(label)
                            .show_ui(ui, |ui| {
                                for (style, label) in [
                                    (
                                        coursecraft_course::ConnectorStyle::Straight,
                                        tl!("Straight"),
                                    ),
                                    (coursecraft_course::ConnectorStyle::Elbow, tl!("Elbow")),
                                    (coursecraft_course::ConnectorStyle::Curved, tl!("Curved")),
                                ] {
                                    if ui
                                        .selectable_value(
                                            &mut props.path_connector,
                                            Some(style),
                                            label,
                                        )
                                        .clicked()
                                    {
                                        changed = true;
                                    }
                                }
                            });
                        if changed {
                            let mut kind = base_kind.clone();
                            kind["connector"] = serde_json::json!(props.path_connector);
                            actions_to_run.push((
                                "object.update",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "kind": kind,
                                }),
                            ));
                        }
                    });
                } else {
                    inspector_row(ui, "Style", |ui| {
                        let rem_w = ui.available_width().max(30.0);
                        let mut changed = false;
                        crate::widgets::styled_combo(ui, "prop_path_style", rem_w)
                            .selected_text(match props.path_style {
                                coursecraft_course::PathStyle::Straight => tl!("Straight"),
                                coursecraft_course::PathStyle::Curved => tl!("Curved"),
                                coursecraft_course::PathStyle::Bezier => tl!("Bézier"),
                            })
                            .show_ui(ui, |ui| {
                                for (style, label) in [
                                    (coursecraft_course::PathStyle::Straight, tl!("Straight")),
                                    (coursecraft_course::PathStyle::Curved, tl!("Curved")),
                                ] {
                                    if ui
                                        .selectable_value(&mut props.path_style, style, label)
                                        .clicked()
                                    {
                                        changed = true;
                                    }
                                }
                            });
                        if changed {
                            let mut kind = base_kind.clone();
                            kind["style"] = serde_json::json!(props.path_style);
                            actions_to_run.push((
                                "object.update",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "kind": kind,
                                }),
                            ));
                        }
                    });
                }

                inspector_row(ui, "Closed", |ui| {
                    let mut closed = path.closed;
                    if crate::widgets::checkbox(ui, &mut closed, "").changed() {
                        props.path_closed = closed;
                        let mut kind = base_kind.clone();
                        kind["closed"] = serde_json::json!(closed);
                        kind["fill"] = if closed {
                            serde_json::json!(props.path_fill.trim())
                        } else {
                            Json::Null
                        };
                        actions_to_run.push((
                            "object.update",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "kind": kind,
                            }),
                        ));
                    }
                });

                if path.closed {
                    let path_fill_overridden =
                        state_ctx_ref.is_some_and(|ctx| ctx.state.fill.is_some());
                    let mut row_actions: Vec<(&'static str, Json)> = Vec::new();
                    inspector_row_state(
                        ui,
                        "Fill",
                        state_ctx_ref,
                        path_fill_overridden,
                        "Fill",
                        serde_json::json!({ "fill": null }),
                        actions_to_run,
                        |ui| {
                            let actions_to_run = &mut row_actions;
                            let (cr, valid_color) =
                                show_color_field(ui, "", &mut props.path_fill, "prop_path_fill");
                            props.color_rect = Some(cr.rect);
                            if is_committed(&cr, ui) && valid_color {
                                if let Some(ctx) = state_ctx_ref {
                                    actions_to_run.push(patch_state_action(
                                        ctx,
                                        serde_json::json!({ "fill": props.path_fill.trim() }),
                                    ));
                                } else {
                                    let mut kind = base_kind.clone();
                                    kind["fill"] = serde_json::json!(props.path_fill.trim());
                                    actions_to_run.push((
                                        "object.update",
                                        serde_json::json!({
                                            "slide": slide.id,
                                            "object": obj.id,
                                            "kind": kind,
                                        }),
                                    ));
                                }
                            }
                        },
                    );
                    actions_to_run.extend(row_actions);
                }
            }
            // A picture's border: the outline rows, per state.
            ObjectKind::Image { outline, .. } => {
                let transparent = coursecraft_course::Color("#00000000".into());
                shape_outline_rows(
                    ui,
                    props,
                    slide,
                    obj,
                    None,
                    &transparent,
                    outline,
                    state_ctx_ref,
                    SectionRows::Common,
                    actions_to_run,
                );
            }
            _ => {}
        }
        // More…: gradient and picture fills, dashes and corners, a picture's frame and
        // shape, and the effects.
        if more_link(&mut editor.ui.panels, ui, Section::ObjectStyle) {
            shape_text::show_style_more_rows(
                ui,
                props,
                &shape_text::StyleMoreCtx {
                    slide,
                    obj,
                    state_ctx: state_ctx_ref,
                    media_names: &lists.media_names,
                },
                actions_to_run,
            );
        }
    }

    // Text: the text's font, paragraph and named style.
    if section_applies_to(Section::ObjectText, &obj.kind)
        && begin_section(&mut editor.ui.panels, ui, Section::ObjectText)
    {
        match &obj.kind {
            ObjectKind::Text {
                text,
                style,
                runs,
                paragraphs,
                autofit,
                point_text,
                ..
            } => {
                let mut eff_style = state_ctx_ref
                    .and_then(|ctx| ctx.state.text_style.as_ref())
                    .unwrap_or(style)
                    .clone();
                if let Some(ctx) = state_ctx_ref
                    && ctx.state.text_style.is_none()
                    && let Some(c) = &ctx.state.fill
                {
                    eff_style.color = c.clone();
                }
                let inline_live = if state_ctx_ref.is_none() {
                    editor.ui.inline_edit.as_ref().filter(|e| {
                        e.slide == slide.id
                            && e.object == obj.id
                            && e.state_name.is_none()
                            && e.extra_id.is_none()
                            && e.cell.is_none()
                    })
                } else {
                    None
                };
                let eff_runs = match (state_ctx_ref, inline_live) {
                    (Some(ctx), _) => crate::states::effective_state_runs(ctx.state, runs),
                    (None, Some(e))
                        if !e.live_runs.is_empty()
                            && e.live_runs
                                .iter()
                                .map(|r| r.text.as_str())
                                .collect::<String>()
                                == e.buffer =>
                    {
                        std::borrow::Cow::Borrowed(e.live_runs.as_slice())
                    }
                    _ => std::borrow::Cow::Borrowed(runs.as_slice()),
                };
                let state_text =
                    state_ctx_ref.and_then(|ctx| crate::states::state_plain_text(ctx.state));
                let eff_text = inline_live
                    .map(|e| e.buffer.as_str())
                    .or(state_text.as_deref())
                    .unwrap_or(text.as_str());
                let eff_autofit = state_ctx_ref
                    .and_then(|ctx| ctx.state.autofit)
                    .unwrap_or(*autofit);
                let text_field = match state_ctx_ref {
                    Some(ctx) => format!("state/{}/text", ctx.state_name),
                    None => "text".to_owned(),
                };
                let text_tr = prop_lang.and_then(|l| l.object(&slide.id, &obj.id, &text_field));
                let mut preview = None;
                if let Some(action) = show_text_controls(
                    ui,
                    props,
                    &slide.id,
                    &obj.id,
                    &eff_style,
                    &eff_runs,
                    eff_text,
                    "text",
                    &lists.font_families,
                    None,
                    Some(eff_autofit),
                    *point_text,
                    TextControlsOptions {
                        rows: Some(SectionRows::Common),
                        content_locked: obj.locked,
                        text_translation: text_tr,
                        ..Default::default()
                    },
                    system_fonts,
                    &mut font_requests,
                    &mut preview,
                ) {
                    actions_to_run.push(match state_ctx_ref {
                        Some(ctx) => {
                            let view = state_text_view(ctx, style, runs, paragraphs, text);
                            route_text_set_to_state(action, ctx, &view)
                        }
                        None => action,
                    });
                }
                if let Some(ctx) = state_ctx_ref {
                    let view = state_text_view(ctx, style, runs, paragraphs, text);
                    route_state_font_requests(&mut font_requests, |action| {
                        route_text_set_to_state(action, ctx, &view)
                    });
                    route_pending_color_draft(
                        props,
                        ui.ctx().cumulative_pass_nr(),
                        "prop_run_color",
                        |action| route_text_set_to_state(action, ctx, &view),
                    );
                }
                if let Some((wid, cmd)) = preview {
                    let routed = match state_ctx_ref {
                        Some(ctx) => {
                            let view = state_text_view(ctx, style, runs, paragraphs, text);
                            route_text_set_to_state(cmd, ctx, &view)
                        }
                        None => cmd,
                    };
                    crate::drag_preview::submit_preview(ui.ctx(), wid, &slide.id, vec![routed]);
                }
            }
            ObjectKind::Button {
                label,
                fill,
                fill_style,
                style,
                ..
            } => {
                let base_kind = serde_json::to_value(&obj.kind).unwrap_or(Json::Null);
                let state_label =
                    state_ctx_ref.and_then(|ctx| crate::states::state_plain_text(ctx.state));
                let eff_label = state_label.as_deref().unwrap_or(label.as_str());
                let fill_style_json = serde_json::to_value(fill_style).unwrap_or(Json::Null);
                let label_overridden = state_label.is_some();
                let label_field = match state_ctx_ref {
                    Some(ctx) => format!("state/{}/text", ctx.state_name),
                    None => "label".to_owned(),
                };
                let label_tr = prop_lang.and_then(|l| l.object(&slide.id, &obj.id, &label_field));
                let mut row_actions: Vec<(&'static str, Json)> = Vec::new();
                inspector_row_state(
                    ui,
                    "Label",
                    state_ctx_ref,
                    label_overridden,
                    "Label",
                    serde_json::json!({ "text": null, "runs": null }),
                    actions_to_run,
                    |ui| {
                        let actions_to_run = &mut row_actions;
                        if matches!(
                            label_tr,
                            Some(crate::languages::PropertyTranslation::NeedsMainLanguage)
                        ) {
                            crate::languages::show_needs_main_language_notice(ui);
                            return;
                        }
                        let rem_w = ui.available_width().max(30.0);
                        let added = ui.add_enabled_ui(!obj.locked, |ui| {
                            let mut edit = TextEdit::singleline(&mut props.button_label)
                                .align(egui::Align2::LEFT_CENTER)
                                .id_salt("prop_btn_label");
                            if let Some(hint) = label_tr
                                .as_ref()
                                .and_then(crate::languages::PropertyTranslation::hint)
                            {
                                edit = edit.hint_text(hint);
                            }
                            crate::widgets::text_field_sized(
                                ui,
                                [rem_w, coursecraft_render::CONTROL_COMPACT],
                                edit,
                            )
                        });
                        added.response.on_disabled_hover_text(tl!(
                            "A locked object can't be moved, resized, rotated, flipped, text-edited or deleted until you unlock it."
                        ));
                        let r = added.inner;
                        props.btn_label_rect = Some(r.rect);
                        if let Some(crate::languages::PropertyTranslation::Unit {
                            language,
                            unit_id,
                            value,
                            source,
                        }) = &label_tr
                        {
                            if !obj.locked && is_committed(&r, ui) && props.button_label != *value {
                                actions_to_run.push(
                                    crate::languages::set_property_translation_action(
                                        language,
                                        unit_id,
                                        source,
                                        &props.button_label,
                                    ),
                                );
                            }
                        } else if !obj.locked
                            && is_committed(&r, ui)
                            && props.button_label != eff_label
                        {
                            if let Some(ctx) = state_ctx_ref {
                                actions_to_run.push(patch_state_action(
                                    ctx,
                                    state_text_patch(
                                        Some(ctx.state),
                                        &obj.kind,
                                        &props.button_label,
                                    ),
                                ));
                            } else {
                                let mut kind = base_kind.clone();
                                kind["label"] = serde_json::json!(props.button_label);
                                kind["fill"] = serde_json::json!(fill.0);
                                kind["fill_style"] = fill_style_json.clone();
                                actions_to_run.push((
                                    "object.update",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "kind": kind,
                                    }),
                                ));
                            }
                        }
                    },
                );
                actions_to_run.extend(row_actions);

                let fill_color_rect = props.color_rect;
                let slide_bg = coursecraft_course::effective_slide_background(
                    slide.background.as_ref(),
                    Some(&editor.session.course.theme.background),
                );
                let eff_style = style
                    .clone()
                    .unwrap_or_else(|| coursecraft_course::button_default_style(fill, slide_bg));
                let mut preview = None;
                let text_resp = ui.add_enabled_ui(state_ctx_ref.is_none(), |ui| {
                    show_text_controls(
                        ui,
                        props,
                        &slide.id,
                        &obj.id,
                        &eff_style,
                        state_ctx_ref
                            .and_then(|ctx| ctx.state.runs.as_deref())
                            .unwrap_or(&[]),
                        eff_label,
                        "button",
                        &lists.font_families,
                        None,
                        None,
                        false,
                        TextControlsOptions {
                            button_mode: true,
                            hide_text_content: true,
                            rows: Some(SectionRows::Common),
                            ..Default::default()
                        },
                        system_fonts,
                        &mut font_requests,
                        &mut preview,
                    )
                });
                if fill_color_rect.is_some() {
                    props.color_rect = fill_color_rect;
                }
                if state_ctx_ref.is_none() {
                    if let Some(action) = text_resp.inner {
                        actions_to_run.push(action);
                    }
                    if let Some((wid, cmd)) = preview {
                        crate::drag_preview::submit_preview(ui.ctx(), wid, &slide.id, vec![cmd]);
                    }
                } else {
                    text_resp
                        .response
                        .on_disabled_hover_text(tl!("Button text style is shared by all states"));
                }
            }
            ObjectKind::Shape {
                shape,
                fill,
                fill_style: _,
                text,
                ..
            } => {
                let eff_fill = state_ctx_ref
                    .and_then(|ctx| ctx.state.fill.as_ref())
                    .unwrap_or(fill);
                if coursecraft_course::shape_allows_text(*shape) {
                    let default_style;
                    let (base_style, base_runs, base_text, base_autofit) = match text {
                        Some(text) => (
                            &text.style,
                            text.runs.as_slice(),
                            text.text.as_str(),
                            Some(text.autofit),
                        ),
                        None => {
                            let (style, _) = default_shape_text_style_for_default(
                                editor.session.course.editor.default_shape.as_ref(),
                                eff_fill,
                            );
                            default_style = style;
                            (&default_style, &[][..], "", None)
                        }
                    };
                    let eff_style = state_ctx_ref
                        .and_then(|ctx| ctx.state.text_style.as_ref())
                        .unwrap_or(base_style);
                    let inline_live = if state_ctx_ref.is_none() {
                        editor.ui.inline_edit.as_ref().filter(|e| {
                            e.slide == slide.id
                                && e.object == obj.id
                                && e.state_name.is_none()
                                && e.extra_id.is_none()
                                && e.cell.is_none()
                        })
                    } else {
                        None
                    };
                    let eff_runs = match (state_ctx_ref, inline_live) {
                        (Some(ctx), _) => crate::states::effective_state_runs(ctx.state, base_runs),
                        (None, Some(e))
                            if !e.live_runs.is_empty()
                                && e.live_runs
                                    .iter()
                                    .map(|r| r.text.as_str())
                                    .collect::<String>()
                                    == e.buffer =>
                        {
                            std::borrow::Cow::Borrowed(e.live_runs.as_slice())
                        }
                        _ => std::borrow::Cow::Borrowed(base_runs),
                    };
                    let state_text =
                        state_ctx_ref.and_then(|ctx| crate::states::state_plain_text(ctx.state));
                    let eff_text = inline_live
                        .map(|e| e.buffer.as_str())
                        .or(state_text.as_deref())
                        .unwrap_or(base_text);
                    let eff_autofit = state_ctx_ref
                        .and_then(|ctx| ctx.state.autofit)
                        .or(base_autofit);
                    let text_field = match state_ctx_ref {
                        Some(ctx) => format!("state/{}/text", ctx.state_name),
                        None => "text".to_owned(),
                    };
                    let text_tr = prop_lang.and_then(|l| l.object(&slide.id, &obj.id, &text_field));
                    let mut preview = None;
                    if let Some(action) = show_text_controls(
                        ui,
                        props,
                        &slide.id,
                        &obj.id,
                        eff_style,
                        &eff_runs,
                        eff_text,
                        "shape",
                        &lists.font_families,
                        None,
                        eff_autofit,
                        false,
                        TextControlsOptions {
                            rows: Some(SectionRows::Common),
                            content_locked: obj.locked,
                            text_translation: text_tr,
                            ..Default::default()
                        },
                        system_fonts,
                        &mut font_requests,
                        &mut preview,
                    ) {
                        actions_to_run.push(match state_ctx_ref {
                            Some(ctx) => {
                                let base_paras =
                                    text.as_ref().map_or(&[][..], |t| &t.paragraphs[..]);
                                let view = state_text_view(
                                    ctx, base_style, base_runs, base_paras, base_text,
                                );
                                route_text_set_to_state(action, ctx, &view)
                            }
                            None => action,
                        });
                    }
                    if let Some(ctx) = state_ctx_ref {
                        let base_paras = text.as_ref().map_or(&[][..], |t| &t.paragraphs[..]);
                        let view =
                            state_text_view(ctx, base_style, base_runs, base_paras, base_text);
                        route_state_font_requests(&mut font_requests, |action| {
                            route_text_set_to_state(action, ctx, &view)
                        });
                        route_pending_color_draft(
                            props,
                            ui.ctx().cumulative_pass_nr(),
                            "prop_run_color",
                            |action| route_text_set_to_state(action, ctx, &view),
                        );
                    }
                    if let Some((wid, cmd)) = preview {
                        let routed = match state_ctx_ref {
                            Some(ctx) => {
                                let base_paras =
                                    text.as_ref().map_or(&[][..], |t| &t.paragraphs[..]);
                                let view = state_text_view(
                                    ctx, base_style, base_runs, base_paras, base_text,
                                );
                                route_text_set_to_state(cmd, ctx, &view)
                            }
                            None => cmd,
                        };
                        crate::drag_preview::submit_preview(ui.ctx(), wid, &slide.id, vec![routed]);
                    }
                }
            }
            _ => {}
        }

        let mut hovered_text_style: Option<String> = None;
        if state_edit_locked {
            // The named text style is shared across all states.
            ui.add_enabled_ui(false, |ui| {
                crate::text_styles_ui::show_style_section(
                    ui,
                    &editor.session.course,
                    &slide.id,
                    obj,
                    &mut hovered_text_style,
                )
            })
            .response
            .on_disabled_hover_text(crate::tl!(crate::STATE_LOCK_TOOLTIP));
        } else if let Some(action) = crate::text_styles_ui::show_style_section(
            ui,
            &editor.session.course,
            &slide.id,
            obj,
            &mut hovered_text_style,
        ) {
            editor.ui.hover_preview.clear();
            actions_to_run.push(action);
        } else if let Some(style_id) = hovered_text_style {
            let rev = editor.session.revision;
            let slide_key = editor.selection.slide.clone();
            editor.ui.hover_preview.hover(
                ui.ctx(),
                crate::hover_preview::HoverTarget::TextStyle {
                    style_id,
                    objects: vec![obj.id.clone()],
                },
                rev,
                &slide_key,
            );
        }
        // More…: the Font, Paragraph and Text Box rows the common ones leave out.
        if more_link(&mut editor.ui.panels, ui, Section::ObjectText) {
            shape_text::show_text_more_rows(
                ui,
                props,
                &shape_text::TextMoreCtx {
                    course: &editor.session.course,
                    slide,
                    obj,
                    state_ctx: state_ctx_ref,
                    inline_edit: editor.ui.inline_edit.as_ref(),
                    slides: &lists.slides,
                },
                actions_to_run,
            );
        }
    }

    // Size and Position: frame, rotation, timing; the flips, lock and aspect behind More….
    size::show_single(
        ui,
        &mut editor.ui.panels,
        props,
        &size::SingleTarget {
            slide_id: &slide.id,
            object: obj,
            state: state_ctx_ref,
            state_edit_locked,
            original: picture_original,
        },
        actions_to_run,
    );

    // Picture, Video, Audio.
    match &obj.kind {
        ObjectKind::Image {
            src,
            alt,
            crop,
            adjust,
            ..
        } => {
            if begin_section(&mut editor.ui.panels, ui, Section::ObjectPicture) {
                let cropping = editor
                    .ui
                    .crop_edit
                    .as_ref()
                    .is_some_and(|session| session.object == obj.id);
                let can_crop = cropping || src_loaded;
                let eff_has_crop = match state_ctx_ref {
                    Some(ctx) if ctx.state.clear_crop => false,
                    Some(ctx) if ctx.state.crop.is_some() => true,
                    _ => crop.is_some(),
                };
                show_image_properties(
                    ui,
                    props,
                    ImagePropTarget {
                        kind: &obj.kind,
                        src,
                        alt,
                        slide_id: &slide.id,
                        obj_id: &obj.id,
                        // More… has its own Reset crop, so the Crop row's Reset goes while it is open.
                        has_crop: eff_has_crop && !(picture_more_open && state_ctx_ref.is_none()),
                        cropping,
                        can_crop,
                        adjust: adjust.as_ref(),
                        state_ctx: state_ctx_ref,
                        media_names: &lists.media_names,
                        locked: obj.locked,
                        alt_translation: prop_lang
                            .and_then(|l| l.object(&slide.id, &obj.id, "alt")),
                    },
                    &mut editor.pending_image_pick,
                    &mut replace_image_requested,
                    &mut reset_natural_size_src,
                    &mut suggest_alt_requested,
                    &mut crop_action,
                    actions_to_run,
                );
                if suggest_alt_requested {
                    props.alt_suggest_request = Some((slide.id.clone(), obj.id.clone()));
                }
                if more_link(&mut editor.ui.panels, ui, Section::ObjectPicture) {
                    show_picture_more_rows(
                        ui,
                        &PictureMore {
                            obj,
                            slide_id: &slide.id,
                            editing_state: state_ctx_ref.is_some(),
                        },
                        actions_to_run,
                    );
                }
            }
        }
        ObjectKind::Video {
            src,
            autoplay: _,
            captions,
            cues,
            volume,
            new_window,
            controls,
            trim,
            cuts,
            rate,
            ..
        } => {
            if begin_section(&mut editor.ui.panels, ui, Section::ObjectVideo) {
                let p = coursecraft_render::palette(ui.ctx());
                inspector_row(ui, "File", |ui| {
                    let rem_w = ui.available_width().max(30.0);
                    let r = crate::widgets::text_field_sized(
                        ui,
                        [rem_w, coursecraft_render::CONTROL_COMPACT],
                        TextEdit::singleline(&mut props.media_src)
                            .align(egui::Align2::LEFT_CENTER)
                            .id_salt("prop_video_src"),
                    );
                    if is_committed(&r, ui)
                        && !props.media_src.trim().is_empty()
                        && props.media_src.trim() != src
                    {
                        let kind = patch_object_kind(&obj.kind, |map| {
                            map.insert("src".into(), serde_json::json!(props.media_src.trim()));
                        });
                        actions_to_run.push((
                            "object.update",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "kind": kind,
                            }),
                        ));
                    }
                });
                if props.media_src.trim().is_empty() {
                    inspector_error_row(ui, p.danger, tl!("Required"));
                }

                inspector_row(ui, "Autoplay", |ui| {
                    if crate::widgets::checkbox(ui, &mut props.media_autoplay, "").changed() {
                        actions_to_run.push((
                            "object.set_media",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "autoplay": props.media_autoplay,
                            }),
                        ));
                    }
                });

                inspector_row(ui, "Show in new window", |ui| {
                    let mut show_new_window = *new_window;
                    if crate::widgets::checkbox(ui, &mut show_new_window, "").changed() {
                        actions_to_run.push((
                            "object.set_media",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "new_window": show_new_window,
                            }),
                        ));
                    }
                });

                show_media_volume_row(ui, props, &slide.id, &obj.id, *volume, actions_to_run);
                media::gated_locked_or_state(ui, obj.locked, editing_state_mode, |ui| {
                    show_video_controls_row(ui, &slide.id, &obj.id, *controls, actions_to_run);
                });

                crate::audio_ai::while_no_audio_window(ui, audio_window, |ui| {
                    inspector_row(ui, "Captions", |ui| {
                        show_captions_row(
                            ui,
                            props,
                            &slide.id,
                            &obj.id,
                            captions,
                            caption_source_ok,
                            &mut edit_captions_requested,
                            &mut pick_captions_requested,
                            &mut generate_captions_requested,
                            actions_to_run,
                        );
                    });
                });

                crate::audio_ai::while_no_audio_window(
                    ui,
                    audio_window && active_transcribe.is_none(),
                    |ui| {
                        crate::transcription::show_transcript_row(
                            ui,
                            transcript_word_count,
                            active_transcribe,
                            transcription_available,
                            transcript_media_present,
                            &mut transcribe_requested,
                            &mut cancel_transcribe_requested,
                            &mut sync_to_narration_requested,
                            &mut captions_from_transcript_requested,
                        );
                    },
                );

                show_media_trim_row(ui, props, &slide.id, &obj.id, *trim, actions_to_run);
                show_media_cuts_row(
                    ui,
                    props,
                    MediaCutsRow {
                        slide_id: &slide.id,
                        object_id: &obj.id,
                        trim: *trim,
                        cuts,
                        rate: *rate,
                        file_ms: media_file_ms,
                    },
                    actions_to_run,
                );

                ui.add_space(6.0);
                ui.label(RichText::new(tl!("Cues")).color(p.text_secondary));
                // Cue times are file time, so their editor bound is the
                // file position at the timeline end through the clip
                // map, not the timeline length itself. A clip with no
                // trim, no cuts and no rate keeps the old bound.
                let cue_map = ClipMap::new(*trim, cuts, media_file_ms).at_rate(*rate);
                let cue_legacy = trim.is_none() && cuts.is_empty() && cue_map.is_normal_rate();
                #[allow(clippy::cast_precision_loss)]
                let max_ms = if cue_legacy {
                    f64::from(cue_duration_ms.max(1))
                } else {
                    let timeline_file = cue_map
                        .clip_to_file_ms(u64::from(cue_duration_ms))
                        .or_else(|| cue_map.effective_end_ms())
                        .unwrap_or(u64::from(cue_duration_ms));
                    f64::from(cue_duration_ms.max(1)).max(timeline_file as f64)
                };
                #[allow(clippy::cast_precision_loss)]
                let playhead_file_ms = if cue_legacy {
                    f64::from(playhead_ms).min(f64::from(cue_duration_ms.max(1)))
                } else {
                    let clip_ms = u64::from(playhead_ms.saturating_sub(obj.timing.start_ms));
                    let file_ms = cue_map
                        .clip_to_file_ms(clip_ms)
                        .or_else(|| cue_map.effective_end_ms())
                        .unwrap_or(u64::from(playhead_ms));
                    (file_ms as f64).min(max_ms)
                };
                ui.horizontal_wrapped(|ui| {
                    let pause_point = ui
                        .button(tl!("Add pause point"))
                        .on_hover_text(tl!("Add a cue at the playhead that pauses the video there"))
                        .clicked();
                    let plain_cue = ui
                        .button(tl!("Add cue"))
                        .on_hover_text(tl!(
                            "Add a cue at the playhead that doesn't pause (for triggers)"
                        ))
                        .clicked();
                    if pause_point || plain_cue {
                        actions_to_run.push((
                            "video.add_cue",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "at_ms": playhead_file_ms,
                                "pause": pause_point,
                            }),
                        ));
                    }
                });
                if ui.button(tl!("Add question here")).clicked() {
                    actions_to_run.push((
                        "video.add_question_cue",
                        serde_json::json!({
                            "slide": slide.id,
                            "object": obj.id,
                            "at_ms": playhead_file_ms,
                        }),
                    ));
                }
                props.cue_row_rects.clear();
                let mut cue_action: Option<(&'static str, Json)> = None;
                for cue in cues {
                    let edit = props
                        .cue_edits
                        .entry(cue.id.clone())
                        .or_insert_with(|| CueEdit {
                            name: cue.name.clone(),
                            at_ms: cue.at_ms,
                            pause: cue.pause,
                        });
                    let row = ui.vertical(|ui| {
                        let mut name_commit = false;
                        let mut time_commit = false;
                        ui.horizontal(|ui| {
                            let name = crate::widgets::text_field_sized(
                                ui,
                                [ui.available_width() * 0.62, 20.0],
                                TextEdit::singleline(&mut edit.name)
                                    .align(egui::Align2::LEFT_CENTER)
                                    .id_salt(("inspector_cue_name", cue.id.as_str())),
                            );
                            let at = ui.add(
                                DragValue::new(&mut edit.at_ms)
                                    .speed(50.0)
                                    .range(0.0..=max_ms)
                                    .suffix(" ms"),
                            );
                            name_commit = is_committed(&name, ui);
                            let enter =
                                at.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            time_commit = at.drag_stopped() || at.lost_focus() || enter;
                        });
                        let mut pause_changed = false;
                        let mut delete = false;
                        ui.horizontal(|ui| {
                            pause_changed =
                                crate::widgets::checkbox(ui, &mut edit.pause, tl!("Pause"))
                                    .changed();
                            if cue_map.removed_at_f64(cue.at_ms).is_some() {
                                ui.label(
                                    RichText::new(tl!("Removed part")).color(p.text_secondary),
                                );
                            }
                            delete = ui.button(tl!("Delete cue")).clicked();
                        });
                        if delete {
                            cue_action = Some((
                                "video.remove_cue",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "cue": cue.id,
                                }),
                            ));
                        } else if (name_commit && edit.name != cue.name)
                            || (time_commit && edit.at_ms != cue.at_ms)
                            || pause_changed
                        {
                            cue_action = Some((
                                "video.set_cue",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "cue": cue.id,
                                    "patch": {
                                        "at_ms": edit.at_ms,
                                        "name": edit.name,
                                        "pause": edit.pause,
                                    },
                                }),
                            ));
                        }
                    });
                    props
                        .cue_row_rects
                        .push((cue.id.clone(), row.response.rect));
                }
                if let Some(action) = cue_action {
                    actions_to_run.push(action);
                }
                ui.add_space(6.0);

                inspector_row(ui, "", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(tl!("Replace video…")).clicked() {
                            replace_video_requested = true;
                        }
                        let can_edit = desktop_video_edit && video_source_ok;
                        let edit_resp =
                            ui.add_enabled(can_edit, egui::Button::new(tl!("Edit video…")));
                        if edit_resp.clicked() {
                            edit_video_requested = true;
                        }
                        if !desktop_video_edit {
                            edit_resp
                                .on_disabled_hover_text(tl!("Video editing needs the desktop app"));
                        } else if !video_source_ok {
                            edit_resp.on_disabled_hover_text(tl!(
                                "Video file not found in the media library"
                            ));
                        }
                    });
                });
                if let Some(err) = video_preview_error {
                    ui.colored_label(p.danger, err);
                }
                if more_link(&mut editor.ui.panels, ui, Section::ObjectVideo) {
                    show_video_more_rows(ui, &slide.id, obj, media_file_ms, actions_to_run);
                    crate::audio_ai::while_no_audio_window(ui, audio_window, |ui| {
                        caption_tracks::show_caption_track_rows(
                            ui,
                            props,
                            (&slide.id, obj),
                            editor.session.course.main_language(),
                            actions_to_run,
                        );
                    });
                }
            }
        }
        ObjectKind::Audio {
            src,
            autoplay: _,
            captions,
            volume,
            trim,
            cuts,
            rate,
            ..
        } => {
            let audio_open = begin_section(&mut editor.ui.panels, ui, Section::ObjectAudio);
            if audio_open {
                let p = coursecraft_render::palette(ui.ctx());
                inspector_row(ui, "File", |ui| {
                    let rem_w = ui.available_width().max(30.0);
                    let r = crate::widgets::text_field_sized(
                        ui,
                        [rem_w, coursecraft_render::CONTROL_COMPACT],
                        TextEdit::singleline(&mut props.media_src)
                            .align(egui::Align2::LEFT_CENTER)
                            .id_salt("prop_audio_src"),
                    );
                    if is_committed(&r, ui)
                        && !props.media_src.trim().is_empty()
                        && props.media_src.trim() != src
                    {
                        let kind = patch_object_kind(&obj.kind, |map| {
                            map.remove("narration");
                            map.insert("src".into(), serde_json::json!(props.media_src.trim()));
                        });
                        actions_to_run.push((
                            "object.update",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "kind": kind,
                            }),
                        ));
                    }
                });
                if props.media_src.trim().is_empty() {
                    inspector_error_row(ui, p.danger, tl!("Required"));
                }

                inspector_row(ui, "Autoplay", |ui| {
                    if crate::widgets::checkbox(ui, &mut props.media_autoplay, "").changed() {
                        actions_to_run.push((
                            "object.set_media",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "autoplay": props.media_autoplay,
                            }),
                        ));
                    }
                });

                crate::audio_ai::while_no_audio_window(ui, audio_window, |ui| {
                    crate::narration_again::show_narration_row(
                        ui,
                        (&editor.session.course, slide),
                        obj,
                        &mut props.narration_ask,
                    );
                });
                show_media_volume_row(ui, props, &slide.id, &obj.id, *volume, actions_to_run);

                crate::audio_ai::while_no_audio_window(ui, audio_window, |ui| {
                    inspector_row(ui, "Captions", |ui| {
                        show_captions_row(
                            ui,
                            props,
                            &slide.id,
                            &obj.id,
                            captions,
                            caption_source_ok,
                            &mut edit_captions_requested,
                            &mut pick_captions_requested,
                            &mut generate_captions_requested,
                            actions_to_run,
                        );
                    });
                });

                crate::audio_ai::while_no_audio_window(
                    ui,
                    audio_window && active_transcribe.is_none(),
                    |ui| {
                        crate::transcription::show_transcript_row(
                            ui,
                            transcript_word_count,
                            active_transcribe,
                            transcription_available,
                            transcript_media_present,
                            &mut transcribe_requested,
                            &mut cancel_transcribe_requested,
                            &mut sync_to_narration_requested,
                            &mut captions_from_transcript_requested,
                        );
                    },
                );

                show_media_trim_row(ui, props, &slide.id, &obj.id, *trim, actions_to_run);
                show_media_cuts_row(
                    ui,
                    props,
                    MediaCutsRow {
                        slide_id: &slide.id,
                        object_id: &obj.id,
                        trim: *trim,
                        cuts,
                        rate: *rate,
                        file_ms: media_file_ms,
                    },
                    actions_to_run,
                );

                inspector_row(ui, "", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(tl!("Replace audio…")).clicked() {
                            replace_audio_requested = true;
                        }
                        let edit_resp = ui.add_enabled(
                            audio_source_ok && !audio_window,
                            egui::Button::new(tl!("Edit audio…")),
                        );
                        if edit_resp.clicked() {
                            edit_audio_requested = true;
                        }
                        if !audio_source_ok {
                            edit_resp.on_disabled_hover_text(tl!(
                                "Audio file not found in the media library"
                            ));
                        } else if audio_window {
                            edit_resp
                                .on_disabled_hover_text(tl!(crate::audio_ai::AUDIO_WINDOW_OPEN));
                        }
                    });
                });
                if more_link(&mut editor.ui.panels, ui, Section::ObjectAudio) {
                    show_audio_more_rows(ui, &slide.id, obj, media_file_ms, actions_to_run);
                    crate::audio_ai::while_no_audio_window(ui, audio_window, |ui| {
                        caption_tracks::show_caption_track_rows(
                            ui,
                            props,
                            (&slide.id, obj),
                            editor.session.course.main_language(),
                            actions_to_run,
                        );
                    });
                }
            }
        }
        _ => {}
    }

    if matches!(obj.kind, ObjectKind::Table { .. })
        && begin_section(&mut editor.ui.panels, ui, Section::ObjectTable)
    {
        table_chart::show_table_controls(
            ui,
            props,
            &slide.id,
            obj,
            selected_cell,
            &lists.font_families,
            &lists.slides,
            actions_to_run,
            system_fonts,
            &mut font_requests,
            table_chart::TableMore {
                panels: &mut editor.ui.panels,
                pen: &mut editor.ui.table_pen,
                theme_accent: &editor.session.course.theme.accent.0,
                state_locked: state_edit_locked,
                inline_cell: table_inline_cell,
                cell_range: table_cell_range,
                lang: prop_lang,
            },
        );
    }

    let mut open_chart_data_id: Option<String> = None;
    if matches!(obj.kind, ObjectKind::Chart { .. })
        && begin_section(&mut editor.ui.panels, ui, Section::ObjectChart)
        && table_chart::show_chart_controls(
            ui,
            &mut props.chart,
            &editor.session.course,
            slide,
            obj,
            &lists.font_families,
            state_edit_locked,
            prop_lang,
            actions_to_run,
        )
    {
        if prop_lang
            .and_then(|l| l.course.course_language(l.tag))
            .is_some_and(|l| l.translates(coursecraft_course::LanguagePart::Slides))
        {
            open_chart_data_id = Some(obj.id.clone());
        } else if let Ok(Some(state)) = crate::chart_data::open_state(
            course_epoch,
            editor.session.revision,
            &editor.session.course,
            state_edit_locked,
            slide.id.clone(),
            obj,
        ) {
            editor.ui.chart_data = Some(state);
        }
    }

    // Behaviour: what the object's kind does, its panel and dragging.
    if begin_section(&mut editor.ui.panels, ui, Section::ObjectKind) {
        let kind_rows_from = ui.cursor().min.y;
        match &obj.kind {
            ObjectKind::Button { .. } => {
                // The icon is shared by every state too (M83 step C).
                if state_ctx_ref.is_none()
                    && let Some(action) = crate::icon_ui::button_icon_section(ui, &slide.id, obj)
                {
                    actions_to_run.push(action);
                }
            }
            ObjectKind::Lottie { src, speed, .. } => {
                let p = coursecraft_render::palette(ui.ctx());
                inspector_row(ui, "File", |ui| {
                    let rem_w = ui.available_width().max(30.0);
                    let r = crate::widgets::text_field_sized(
                        ui,
                        [rem_w, coursecraft_render::CONTROL_COMPACT],
                        TextEdit::singleline(&mut props.media_src)
                            .align(egui::Align2::LEFT_CENTER)
                            .id_salt("prop_lottie_src"),
                    );
                    if is_committed(&r, ui)
                        && !props.media_src.trim().is_empty()
                        && props.media_src.trim() != src
                    {
                        actions_to_run.push((
                            "object.update",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "kind": {
                                    "type": "lottie",
                                    "src": props.media_src.trim(),
                                    "loop": props.lottie_loop,
                                    "autoplay": props.lottie_autoplay,
                                    "speed": props.lottie_speed,
                                },
                            }),
                        ));
                    }
                });
                if props.media_src.trim().is_empty() {
                    inspector_error_row(ui, p.danger, tl!("Required"));
                }

                inspector_row(ui, "Loop", |ui| {
                    if crate::widgets::checkbox(ui, &mut props.lottie_loop, "").changed() {
                        actions_to_run.push((
                            "object.set_lottie",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "loop": props.lottie_loop,
                            }),
                        ));
                    }
                });

                inspector_row(ui, "Autoplay", |ui| {
                    if crate::widgets::checkbox(ui, &mut props.lottie_autoplay, "").changed() {
                        actions_to_run.push((
                            "object.set_lottie",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "autoplay": props.lottie_autoplay,
                            }),
                        ));
                    }
                });

                inspector_row(ui, "Speed", |ui| {
                    let r = ui.add(
                        egui::DragValue::new(&mut props.lottie_speed)
                            .speed(0.05)
                            .range(
                                coursecraft_course::LOTTIE_MIN_SPEED
                                    ..=coursecraft_course::LOTTIE_MAX_SPEED,
                            )
                            .suffix("×"),
                    );
                    if crate::grid_panel::drag_committed(ui, &r)
                        && (props.lottie_speed - speed).abs() > f32::EPSILON
                    {
                        actions_to_run.push((
                            "object.set_lottie",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "speed": props.lottie_speed,
                            }),
                        ));
                    }
                });
            }
            // The spotlight inspector section arrives with its editor UI.
            ObjectKind::Spotlight { .. } => {}
            ObjectKind::Hotspot { shape, label, .. } => {
                inspector_row(ui, "Shape", |ui| {
                    let shape_label = |s: coursecraft_course::HotspotObjectShape| match s {
                        coursecraft_course::HotspotObjectShape::Rect => tl!("Rectangle"),
                        coursecraft_course::HotspotObjectShape::Oval => tl!("Oval"),
                        coursecraft_course::HotspotObjectShape::Freeform => tl!("Freeform"),
                    };
                    let mut next_shape = *shape;
                    egui::ComboBox::from_id_salt("prop_hotspot_shape")
                        .selected_text(shape_label(*shape))
                        .show_ui(ui, |ui| {
                            for option in [
                                coursecraft_course::HotspotObjectShape::Rect,
                                coursecraft_course::HotspotObjectShape::Oval,
                                coursecraft_course::HotspotObjectShape::Freeform,
                            ] {
                                ui.selectable_value(&mut next_shape, option, shape_label(option));
                            }
                        });
                    if next_shape != *shape {
                        actions_to_run.push((
                            "object.set_hotspot",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "shape": next_shape,
                            }),
                        ));
                    }
                });
                let hotspot_tr = prop_lang.and_then(|l| l.object(&slide.id, &obj.id, "label"));
                ui.add_enabled_ui(state_ctx_ref.is_none(), |ui| {
                    inspector_row(ui, "Accessible name", |ui| match &hotspot_tr {
                        Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
                            crate::languages::show_needs_main_language_notice(ui);
                        }
                        Some(
                            tr @ crate::languages::PropertyTranslation::Unit {
                                language,
                                unit_id,
                                value,
                                source,
                            },
                        ) => {
                            let rem_w = ui.available_width().max(30.0);
                            let mut edit = TextEdit::singleline(&mut props.hotspot_label)
                                .align(egui::Align2::LEFT_CENTER)
                                .id_salt("prop_hotspot_label");
                            if let Some(hint) = tr.hint() {
                                edit = edit.hint_text(hint);
                            }
                            let r = crate::widgets::text_field_sized(
                                ui,
                                [rem_w, coursecraft_render::CONTROL_COMPACT],
                                edit,
                            );
                            if is_committed(&r, ui) && props.hotspot_label != *value {
                                actions_to_run.push(
                                    crate::languages::set_property_translation_action(
                                        language,
                                        unit_id,
                                        source,
                                        &props.hotspot_label,
                                    ),
                                );
                            }
                        }
                        None => {
                            let rem_w = ui.available_width().max(30.0);
                            let r = crate::widgets::text_field_sized(
                                ui,
                                [rem_w, coursecraft_render::CONTROL_COMPACT],
                                TextEdit::singleline(&mut props.hotspot_label)
                                    .align(egui::Align2::LEFT_CENTER)
                                    .id_salt("prop_hotspot_label"),
                            );
                            if is_committed(&r, ui) && props.hotspot_label != label.as_str() {
                                actions_to_run.push((
                                    "object.set_hotspot",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "label": props.hotspot_label,
                                    }),
                                ));
                            }
                        }
                    });
                })
                .response
                .on_disabled_hover_text(crate::tl!(crate::STATE_LOCK_TOOLTIP));
                let p = coursecraft_render::palette(ui.ctx());
                ui.label(
                    RichText::new(tl!(
                        "Invisible to learners; shows a focus ring for keyboard users."
                    ))
                    .small()
                    .color(p.text_secondary),
                );
            }
            ObjectKind::Icon { .. } => {
                if let Some(action) = crate::icon_ui::inspector_section(ui, &slide.id, obj) {
                    actions_to_run.push(action);
                }
            }
            ObjectKind::TextEntry { .. }
            | ObjectKind::Slider { .. }
            | ObjectKind::Dial { .. }
            | ObjectKind::Checkbox { .. }
            | ObjectKind::RadioGroup { .. } => {
                show_input_controls(
                    ui,
                    props,
                    &editor.session.course,
                    &slide.id,
                    &obj.id,
                    &obj.name,
                    &obj.kind,
                    prop_lang,
                    actions_to_run,
                );
            }
            ObjectKind::Web {
                source, trusted, ..
            } => {
                let p = coursecraft_render::palette(ui.ctx());
                inspector_row(ui, "Source", |ui| {
                    // Wraps so "Folder" moves under "Web address" in a narrow inspector.
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut props.web_is_url, true, tl!("Web address"));
                        ui.selectable_value(&mut props.web_is_url, false, tl!("Folder"));
                    });
                });
                if props.web_is_url {
                    inspector_row(ui, "URL", |ui| {
                        let rem_w = ui.available_width().max(30.0);
                        let r = crate::widgets::text_field_sized(
                            ui,
                            [rem_w, coursecraft_render::CONTROL_COMPACT],
                            TextEdit::singleline(&mut props.web_url)
                                .align(egui::Align2::LEFT_CENTER)
                                .id_salt("prop_web_url"),
                        );
                        if is_committed(&r, ui)
                            && let Some(url) = coursecraft_course::normalize_web_url(&props.web_url)
                        {
                            if !matches!(source, coursecraft_course::WebSource::Url { url: old } if old == &url)
                            {
                                props.web_url = url.clone();
                                actions_to_run.push((
                                    "object.set_web_source",
                                    serde_json::json!({
                                        "slide": slide.id,
                                        "object": obj.id,
                                        "source": { "type": "url", "url": url },
                                    }),
                                ));
                            } else if props.web_url.trim() != url {
                                props.web_url = url;
                            }
                        }
                    });
                    let url = props.web_url.trim();
                    if !url.is_empty() && coursecraft_course::normalize_web_url(url).is_none() {
                        inspector_error_row(ui, p.danger, tl!("Must start with https://"));
                    }
                } else {
                    inspector_row(ui, "Folder", |ui| {
                        let rem_w = ui.available_width().max(30.0);
                        let r = crate::widgets::text_field_sized(
                            ui,
                            [rem_w, coursecraft_render::CONTROL_COMPACT],
                            TextEdit::singleline(&mut props.web_path)
                                .align(egui::Align2::LEFT_CENTER)
                                .id_salt("prop_web_folder")
                                .hint_text("web/<name>"),
                        );
                        if is_committed(&r, ui) {
                            commit_web_folder(props, &slide.id, &obj.id, source, actions_to_run);
                        }
                    });
                    inspector_row(ui, "Entry", |ui| {
                        let rem_w = ui.available_width().max(30.0);
                        let r = crate::widgets::text_field_sized(
                            ui,
                            [rem_w, coursecraft_render::CONTROL_COMPACT],
                            TextEdit::singleline(&mut props.web_entry)
                                .align(egui::Align2::LEFT_CENTER)
                                .id_salt("prop_web_entry"),
                        );
                        if is_committed(&r, ui) {
                            commit_web_folder(props, &slide.id, &obj.id, source, actions_to_run);
                        }
                    });
                }
                if matches!(
                    source,
                    coursecraft_course::WebSource::Folder { entry, .. }
                        if !std::path::Path::new(entry)
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
                ) {
                    ui.add_space(coursecraft_render::SPACE_SM);
                    let mut is_trusted = *trusted;
                    let cb = crate::widgets::checkbox(ui, &mut is_trusted, tl!("Trust this content"))
                        .on_hover_text(tl!(
                            "Allows saved progress, browser storage, and modern module scripts. The content can also read the learner's LMS session and change scores, so only tick this for content you made or trust."
                        ));
                    if cb.changed() {
                        actions_to_run.push((
                            "object.set_web_trusted",
                            serde_json::json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "trusted": is_trusted,
                            }),
                        ));
                    }
                }
            }
            ObjectKind::Timer { .. } => {
                show_timer_controls(
                    ui,
                    props,
                    &editor.session.course,
                    &slide.id,
                    &obj.id,
                    &lists.font_families,
                    system_fonts,
                    &mut font_requests,
                    actions_to_run,
                );
            }
            ObjectKind::ProgressMeter { .. } => {
                show_meter_controls(
                    ui,
                    props,
                    &editor.session.course,
                    &slide.id,
                    &obj.id,
                    actions_to_run,
                );
            }
            ObjectKind::Marker { .. } => {
                show_marker_controls(ui, props, &slide.id, &obj.id, prop_lang, actions_to_run);
            }
            ObjectKind::ScrollPanel { content_height, .. } => {
                let fit_height = {
                    let top = obj.frame.y;
                    let layer = slide.object(&obj.id).and_then(|(_, layer)| layer);
                    let objects = match layer {
                        Some(id) => slide
                            .layer(id)
                            .map_or(&[][..], |layer| layer.objects.as_slice()),
                        None => slide.objects.as_slice(),
                    };
                    let bottom = objects
                        .iter()
                        .filter(|child| child.panel.as_deref() == Some(obj.id.as_str()))
                        .map(|child| child.frame.y + child.frame.h)
                        .fold(top + obj.frame.h, f32::max);
                    (bottom - top).max(obj.frame.h)
                };
                show_scroll_panel_controls(
                    ui,
                    props,
                    &slide.id,
                    &obj.id,
                    *content_height,
                    obj.frame.h,
                    fit_height,
                    actions_to_run,
                );
            }
            _ => {}
        }
        show_panel_picker(
            ui,
            props,
            &panels,
            &slide.id,
            &obj.id,
            &obj.kind,
            actions_to_run,
        );

        let after_rows = ui.cursor().min.y > kind_rows_from + 1.0;
        show_drag_controls(ui, props, slide, obj, after_rows, actions_to_run);
    }

    if edit_points_requested {
        editor.ui.path_edit = Some(crate::canvas::PathEdit::new(
            slide.id.clone(),
            obj.id.clone(),
        ));
    }

    handle_image_actions(
        editor,
        replace_image_requested,
        replace_audio_requested,
        replace_video_requested,
        pick_captions_requested,
        reset_natural_size_src,
        actions_to_run,
    );
    caption_tracks::handle_caption_track_ask(editor);
    crate::narration_again::handle_ask(editor);
    if edit_captions_requested && let Some(object) = editor.selection.object.clone() {
        editor.open_captions_editor(&editor.selection.slide.clone(), &object);
    }
    if cancel_transcribe_requested {
        editor.cancel_transcribe_clip();
    }
    if transcribe_requested
        && let Some(object) = editor.selection.object.clone()
        && let Some(media_src) = transcript_src.clone()
    {
        let slide_id = editor.selection.slide.clone();
        crate::transcription::open_transcribe_dialog(editor, &slide_id, &object, &media_src);
    }
    if sync_to_narration_requested && let Some(object) = editor.selection.object.clone() {
        editor.open_sync_to_narration(Some(&object));
    }
    if captions_from_transcript_requested && let Some(object) = editor.selection.object.clone() {
        let slide_id = editor.selection.slide.clone();
        editor.open_captions_editor_from_transcript(&slide_id, &object);
    }
    if generate_captions_requested && let Some(object) = editor.selection.object.clone() {
        editor.open_captions_dialog(&editor.selection.slide.clone(), &object);
    }
    if edit_audio_requested && let Some(object) = editor.selection.object.clone() {
        editor.open_audio_editor(&editor.selection.slide.clone(), &object);
    }
    if edit_video_requested && let Some(object) = editor.selection.object.clone() {
        editor.open_video_editor(&editor.selection.slide.clone(), &object);
    }
    match crop_action {
        CropAction::None => {}
        CropAction::Start => {
            if let Some(id) = editor.selection.object.clone() {
                editor.start_crop(&id);
            }
        }
        CropAction::Reset => editor.reset_crop(),
        CropAction::Apply => editor.apply_crop(),
        CropAction::Cancel => editor.cancel_crop(),
    }

    if let Some(chart_id) = open_chart_data_id {
        crate::languages::translate_in_place(editor, &chart_id, None);
    }
    editor.pending_requests.append(&mut font_requests);
}

/// A button's Fill rows: `Common` the fill on or off and its colour, `More` the fill
/// style (gradient, picture). Properties › Object › Style draws both.
#[allow(clippy::too_many_arguments)]
pub(super) fn button_fill_rows(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide: &coursecraft_course::Slide,
    obj: &coursecraft_course::Object,
    fill: &coursecraft_course::Color,
    fill_style: &Option<coursecraft_course::FillStyle>,
    state_ctx_ref: Option<&StateEditCtx<'_>>,
    media_names: &[String],
    rows: SectionRows,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let base_kind = serde_json::to_value(&obj.kind).unwrap_or(Json::Null);
    let eff_fill = state_ctx_ref
        .and_then(|ctx| ctx.state.fill.as_ref())
        .unwrap_or(fill);
    let fill_style_json = serde_json::to_value(fill_style).unwrap_or(Json::Null);
    // As for shapes (BH-A14): a `fill_style` counts as a fill even when the
    // solid fallback colour is transparent.
    let has_fill = eff_fill.0 != "#00000000" || props.fill_style.is_some();
    let fill_overridden = state_ctx_ref.is_some_and(|ctx| ctx.state.fill.is_some());
    if rows == SectionRows::Common {
        let mut row_actions: Vec<(&'static str, Json)> = Vec::new();
        inspector_row_state(
            ui,
            "Fill",
            state_ctx_ref,
            fill_overridden,
            "Fill",
            serde_json::json!({ "fill": null }),
            actions_to_run,
            |ui| {
                let actions_to_run = &mut row_actions;
                let mut checked = has_fill;
                if crate::widgets::checkbox(ui, &mut checked, "").changed() {
                    let state_name = state_ctx_ref.map(|ctx| ctx.state_name);
                    if !checked {
                        let current_fill_style = if state_ctx_ref.is_some() {
                            props.fill_style.clone()
                        } else {
                            fill_style.clone()
                        };
                        props.remember_fill(
                            &slide.id,
                            &obj.id,
                            state_name,
                            &eff_fill.0,
                            current_fill_style,
                        );
                        props.button_fill = "#00000000".to_owned();
                        props.fill_style = None;
                        if let Some(ctx) = state_ctx_ref {
                            actions_to_run.push(patch_state_action(
                                ctx,
                                serde_json::json!({
                                    "fill": "#00000000",
                                    "fill_style": null,
                                    "clear_fill_style": false,
                                }),
                            ));
                        } else {
                            let mut kind = base_kind.clone();
                            if props.last_synced_language.is_none() {
                                kind["label"] = serde_json::json!(props.button_label);
                            }
                            kind["fill"] = serde_json::json!("#00000000");
                            kind["fill_style"] = Json::Null;
                            actions_to_run.push((
                                "object.update",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "kind": kind,
                                }),
                            ));
                        }
                    } else {
                        let (next_color, next_style) = props.restore_fill(
                            &slide.id,
                            &obj.id,
                            state_name,
                            &props.button_fill,
                            "#2F6FEB",
                        );
                        props.button_fill = next_color.clone();
                        props.fill_style = next_style.clone();
                        if let Some(ctx) = state_ctx_ref {
                            actions_to_run.push(patch_state_action(
                                ctx,
                                serde_json::json!({
                                    "fill": next_color,
                                    "fill_style": crate::properties::fill_style_json(&next_style),
                                    "clear_fill_style": false,
                                }),
                            ));
                        } else {
                            let mut kind = base_kind.clone();
                            if props.last_synced_language.is_none() {
                                kind["label"] = serde_json::json!(props.button_label);
                            }
                            kind["fill"] = serde_json::json!(next_color);
                            kind["fill_style"] = crate::properties::fill_style_json(&next_style);
                            actions_to_run.push((
                                "object.update",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "kind": kind,
                                }),
                            ));
                        }
                    }
                }
                if has_fill {
                    let (cr, valid_color) =
                        show_color_field(ui, "", &mut props.button_fill, "prop_btn_fill");
                    props.color_rect = Some(cr.rect);
                    if is_committed(&cr, ui)
                        && valid_color
                        && props.button_fill.trim() != eff_fill.0
                    {
                        if let Some(ctx) = state_ctx_ref {
                            actions_to_run.push(patch_state_action(
                                ctx,
                                serde_json::json!({ "fill": props.button_fill.trim() }),
                            ));
                        } else {
                            let mut kind = base_kind.clone();
                            if props.last_synced_language.is_none() {
                                kind["label"] = serde_json::json!(props.button_label);
                            }
                            kind["fill"] = serde_json::json!(props.button_fill.trim());
                            kind["fill_style"] = fill_style_json.clone();
                            actions_to_run.push((
                                "object.update",
                                serde_json::json!({
                                    "slide": slide.id,
                                    "object": obj.id,
                                    "kind": kind,
                                }),
                            ));
                        }
                    }
                }
            },
        );
        actions_to_run.extend(row_actions);
    }

    if has_fill && rows == SectionRows::More {
        show_fill_style_editor(
            ui,
            props,
            &eff_fill.0,
            &slide.id,
            &obj.id,
            media_names,
            state_ctx_ref,
            fill_style.is_some(),
            actions_to_run,
        );
    }
}

pub(crate) fn is_committed(r: &Response, ui: &Ui) -> bool {
    if r.lost_focus() {
        ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
        });
        return true;
    }
    if r.has_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
        return true;
    }
    ui.data(|d| d.get_temp::<(egui::Id, u64)>(color_picked_id()))
        == Some((r.id, ui.ctx().cumulative_pass_nr()))
}
