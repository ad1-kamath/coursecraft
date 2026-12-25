//! Slide Layers panel: base pinned at the bottom, front-to-back rows, drag
//! reorder, rename, duplicate/delete, eye and Dim, and the Layer Settings window.

use crate::Editor;
use crate::dialog::Dialog;
use coursecraft_course::{
    Course, Layer, LayerPresentation, ObjectKind, RevisitMode, SeekMode, Slide,
};
use egui::{
    Color32, CornerRadius, CursorIcon, FontFamily, FontId, Key, Modifiers, Rect, RichText, Sense,
    Stroke, TextEdit, Ui, pos2, vec2,
};
use serde_json::{Map, Value as Json};
use std::collections::{BTreeSet, HashMap};

/// Width of the Slide Layers panel in the bottom panel.
pub const LAYERS_PANEL_WIDTH: f32 = 260.0;
/// Narrower width used when the bottom panel is tight.
pub const LAYERS_PANEL_NARROW_WIDTH: f32 = 200.0;
/// Below this bottom-panel width the layers panel narrows rather than overlap.
pub const LAYERS_PANEL_NARROW_BELOW: f32 = 900.0;
/// Height of one layer row.
pub const LAYER_ROW_HEIGHT: f32 = 30.0;
const LAYERS_HEADER_HEIGHT: f32 = 28.0;

/// In-place rename of a layer row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerRename {
    pub slide: String,
    pub layer: String,
    pub buffer: String,
    pub original: String,
    pub just_entered: bool,
}

/// A row drag in the Slide Layers panel.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerRowDrag {
    pub layer: String,
    pub start_pointer_y: f32,
    pub moved: bool,
    /// Insertion slot in the displayed (front-to-back) layer list.
    pub target_slot: usize,
}

/// Editor-only view state and interaction state for the Slide Layers panel.
#[derive(Debug, Clone, PartialEq)]
pub struct LayersState {
    pub last_synced_revision: crate::SyncRevision,
    pub last_synced_selection: crate::Selection,

    /// Layers whose eye the author turned on (opt-in). Never course data.
    pub shown_layers: BTreeSet<String>,
    /// Dim everything except a focused layer. Never course data.
    pub dim_other_layers: bool,
    /// The slide the eye states belong to; changing slide clears them.
    eye_slide: String,

    /// Copied layers (source slide id + layer) kept across slide switches.
    pub copied_layers: Vec<(String, Layer)>,
    /// True while the Slide Layers panel has keyboard focus.
    pub panel_focused: bool,

    pub rename: Option<LayerRename>,
    pub active_row_drag: Option<LayerRowDrag>,
    /// All selected layer ids on the current slide.
    pub selected_layers: BTreeSet<String>,
    /// Anchor layer id for Shift+click range selection.
    pub selection_anchor: Option<String>,

    // Tracked rects for test interaction
    pub panel_rect: Option<Rect>,
    pub header_rect: Option<Rect>,
    pub base_row_rect: Option<Rect>,
    pub layer_row_rects: HashMap<String, Rect>,
    pub eye_rects: HashMap<String, Rect>,
    pub gear_rects: HashMap<String, Rect>,
    pub add_button_rect: Option<Rect>,
    pub duplicate_button_rect: Option<Rect>,
    pub delete_button_rect: Option<Rect>,
    pub settings_button_rect: Option<Rect>,
    pub dim_rect: Option<Rect>,
    pub rename_edit_rect: Option<Rect>,
}

impl Default for LayersState {
    fn default() -> Self {
        Self {
            last_synced_revision: crate::SyncRevision::default(),
            last_synced_selection: crate::Selection::default(),
            shown_layers: BTreeSet::new(),
            dim_other_layers: true,
            eye_slide: String::new(),
            copied_layers: Vec::new(),
            panel_focused: false,
            rename: None,
            active_row_drag: None,
            selected_layers: BTreeSet::new(),
            selection_anchor: None,
            panel_rect: None,
            header_rect: None,
            base_row_rect: None,
            layer_row_rects: HashMap::new(),
            eye_rects: HashMap::new(),
            gear_rects: HashMap::new(),
            add_button_rect: None,
            duplicate_button_rect: None,
            delete_button_rect: None,
            settings_button_rect: None,
            dim_rect: None,
            rename_edit_rect: None,
        }
    }
}

impl LayersState {
    /// Re-sync with the course and clear per-slide view state when the slide changes.
    pub fn sync(&mut self, course: &Course, selection: &crate::Selection, revision: u64) {
        if self.last_synced_revision.is(revision) && &self.last_synced_selection == selection {
            return;
        }
        let slide_changed = self.last_synced_selection.slide != selection.slide;
        self.last_synced_revision.set(revision);
        self.last_synced_selection = selection.clone();
        if slide_changed {
            self.selected_layers.clear();
            self.selection_anchor = None;
        }
        if slide_changed && self.eye_slide != selection.slide {
            self.shown_layers.clear();
            self.eye_slide = selection.slide.clone();
            if self
                .rename
                .as_ref()
                .is_some_and(|rename| rename.slide != selection.slide)
            {
                self.rename = None;
            }
            self.active_row_drag = None;
        }

        if let Some(slide) = course.slide(&selection.slide) {
            self.selected_layers.retain(|id| slide.layer(id).is_some());
            if self
                .selection_anchor
                .as_deref()
                .is_some_and(|id| slide.layer(id).is_none())
            {
                self.selection_anchor = None;
            }
        } else {
            self.selected_layers.clear();
            self.selection_anchor = None;
        }
        if let Some(ref lid) = selection.layer {
            if !self.selected_layers.contains(lid)
                && course
                    .slide(&selection.slide)
                    .is_some_and(|slide| slide.layer(lid).is_some())
            {
                self.selected_layers.clear();
                self.selected_layers.insert(lid.clone());
                self.selection_anchor = Some(lid.clone());
            }
        } else {
            self.selected_layers.clear();
            self.selection_anchor = None;
        }

        if let Some(rename) = &self.rename {
            let still_there = course
                .slide(&rename.slide)
                .and_then(|slide| slide.layer(&rename.layer))
                .is_some();
            if !still_there {
                self.rename = None;
            }
        }
        if let Some(drag) = &self.active_row_drag {
            let still_there = course
                .slide(&selection.slide)
                .and_then(|slide| slide.layer(&drag.layer))
                .is_some();
            if !still_there {
                self.active_row_drag = None;
            }
        }
    }

    /// All selected layer ids on `slide` in authored (`slide.layers`) order,
    /// falling back to `[primary]` when `selected_layers` is empty.
    #[must_use]
    pub fn selected_layer_ids_in_authored_order(
        &self,
        slide: &Slide,
        primary: Option<&str>,
    ) -> Vec<String> {
        if self.selected_layers.is_empty() {
            return primary
                .filter(|id| slide.layer(id).is_some())
                .map(|id| vec![id.to_owned()])
                .unwrap_or_default();
        }
        slide
            .layers
            .iter()
            .filter(|layer| self.selected_layers.contains(&layer.id))
            .map(|layer| layer.id.clone())
            .collect()
    }

    /// Whether the author turned a layer's eye on. Off by default.
    #[must_use]
    pub fn is_shown(&self, layer_id: &str) -> bool {
        self.shown_layers.contains(layer_id)
    }

    /// Ids of unfocused layers whose eye is on, to draw beside the focused layer.
    ///
    /// Every other layer is hidden. Empty on the base view: layers only appear
    /// beside a focused layer.
    #[must_use]
    pub fn extra_layer_ids(&self, slide: &Slide, focus: Option<&str>) -> Vec<String> {
        let Some(focus) = focus else {
            return Vec::new();
        };
        slide
            .layers
            .iter()
            .filter(|layer| layer.id != focus && self.is_shown(&layer.id))
            .map(|layer| layer.id.clone())
            .collect()
    }
}

/// The layer a settings window is editing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerSettingsTarget {
    pub slide: String,
    pub layer: String,
    pub layers: Vec<String>,
}

/// Buffers and tracked rects for the Layer Settings window.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayerSettingsState {
    pub open: Option<LayerSettingsTarget>,
    pub slide: String,
    pub layer: String,
    pub opened_revision: u64,
    pub original_name: String,
    pub original_duration_ms: u32,
    pub original_hide_other_layers: bool,
    pub original_pause_base_timeline: bool,
    pub original_prevent_base_clicks: bool,
    pub original_hide_base_objects: bool,
    pub original_hide_when_timeline_ends: bool,
    pub original_allow_seek: SeekMode,
    pub original_revisit: RevisitMode,
    pub original_presentation: LayerPresentation,
    pub original_dialog_label: Option<String>,
    pub original_dialog_description: Option<String>,
    pub name: String,
    pub duration_ms: u32,
    pub hide_other_layers: bool,
    pub pause_base_timeline: bool,
    pub prevent_base_clicks: bool,
    pub hide_base_objects: bool,
    pub hide_when_timeline_ends: bool,
    pub allow_seek: SeekMode,
    pub revisit: RevisitMode,
    pub presentation: LayerPresentation,
    pub dialog_label: Option<String>,
    pub dialog_description: Option<String>,

    // Multi-layer mixed/changed tracking
    pub multi_duration_text: String,
    pub multi_duration_mixed: bool,
    pub multi_duration_changed: bool,
    pub mixed_hide_other_layers: bool,
    pub changed_hide_other_layers: bool,
    pub mixed_hide_base_objects: bool,
    pub changed_hide_base_objects: bool,
    pub mixed_pause_base_timeline: bool,
    pub changed_pause_base_timeline: bool,
    pub mixed_prevent_base_clicks: bool,
    pub changed_prevent_base_clicks: bool,
    pub mixed_hide_when_timeline_ends: bool,
    pub changed_hide_when_timeline_ends: bool,
    pub mixed_allow_seek: bool,
    pub changed_allow_seek: bool,
    pub mixed_revisit: bool,
    pub changed_revisit: bool,
    pub mixed_presentation: bool,
    pub changed_presentation: bool,

    // Tracked rects for test interaction
    pub name_rect: Option<Rect>,
    pub duration_rect: Option<Rect>,
    pub show_as_rect: Option<Rect>,
    pub dialog_title_rect: Option<Rect>,
    pub dialog_description_rect: Option<Rect>,
    pub hide_other_rect: Option<Rect>,
    pub pause_base_rect: Option<Rect>,
    pub prevent_clicks_rect: Option<Rect>,
    pub hide_base_rect: Option<Rect>,
    pub hide_when_ends_rect: Option<Rect>,
    pub allow_seek_rect: Option<Rect>,
    pub revisit_rect: Option<Rect>,
    pub ok_rect: Option<Rect>,
    pub cancel_rect: Option<Rect>,
}

impl LayerSettingsState {
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    fn close(&mut self) {
        self.open = None;
        self.slide.clear();
        self.layer.clear();
        self.multi_duration_text.clear();
        self.multi_duration_mixed = false;
        self.multi_duration_changed = false;
        self.mixed_hide_other_layers = false;
        self.changed_hide_other_layers = false;
        self.mixed_hide_base_objects = false;
        self.changed_hide_base_objects = false;
        self.mixed_pause_base_timeline = false;
        self.changed_pause_base_timeline = false;
        self.mixed_prevent_base_clicks = false;
        self.changed_prevent_base_clicks = false;
        self.mixed_hide_when_timeline_ends = false;
        self.changed_hide_when_timeline_ends = false;
        self.mixed_allow_seek = false;
        self.changed_allow_seek = false;
        self.mixed_revisit = false;
        self.changed_revisit = false;
        self.mixed_presentation = false;
        self.changed_presentation = false;
        self.name_rect = None;
        self.duration_rect = None;
        self.show_as_rect = None;
        self.dialog_title_rect = None;
        self.dialog_description_rect = None;
        self.hide_other_rect = None;
        self.pause_base_rect = None;
        self.prevent_clicks_rect = None;
        self.hide_base_rect = None;
        self.hide_when_ends_rect = None;
        self.allow_seek_rect = None;
        self.revisit_rect = None;
        self.ok_rect = None;
        self.cancel_rect = None;
    }
}

fn load_layer_settings(
    state: &mut LayerSettingsState,
    slide: &Slide,
    layer: &Layer,
    revision: u64,
) {
    state.open = Some(LayerSettingsTarget {
        slide: slide.id.clone(),
        layer: layer.id.clone(),
        layers: vec![layer.id.clone()],
    });
    state.slide = slide.id.clone();
    state.layer = layer.id.clone();
    state.opened_revision = revision;
    state.multi_duration_text.clear();
    state.multi_duration_mixed = false;
    state.multi_duration_changed = false;
    state.mixed_hide_other_layers = false;
    state.changed_hide_other_layers = false;
    state.mixed_hide_base_objects = false;
    state.changed_hide_base_objects = false;
    state.mixed_pause_base_timeline = false;
    state.changed_pause_base_timeline = false;
    state.mixed_prevent_base_clicks = false;
    state.changed_prevent_base_clicks = false;
    state.mixed_hide_when_timeline_ends = false;
    state.changed_hide_when_timeline_ends = false;
    state.mixed_allow_seek = false;
    state.changed_allow_seek = false;
    state.mixed_revisit = false;
    state.changed_revisit = false;
    state.mixed_presentation = false;
    state.changed_presentation = false;
    state.original_name = layer.name.clone();
    state.original_duration_ms = layer.duration_ms;
    state.original_hide_other_layers = layer.hide_other_layers;
    state.original_pause_base_timeline = layer.pause_base_timeline;
    state.original_prevent_base_clicks = layer.prevent_base_clicks;
    state.original_hide_base_objects = layer.hide_base_objects;
    state.original_hide_when_timeline_ends = layer.hide_when_timeline_ends;
    state.original_allow_seek = layer.allow_seek;
    state.original_revisit = layer.revisit;
    state.original_presentation = layer.presentation;
    state.original_dialog_label = layer.dialog_label.clone();
    state.original_dialog_description = layer.dialog_description.clone();
    state.name = layer.name.clone();
    state.duration_ms = layer.duration_ms;
    state.hide_other_layers = layer.hide_other_layers;
    state.pause_base_timeline = layer.pause_base_timeline;
    state.prevent_base_clicks = layer.prevent_base_clicks;
    state.hide_base_objects = layer.hide_base_objects;
    state.hide_when_timeline_ends = layer.hide_when_timeline_ends;
    state.allow_seek = layer.allow_seek;
    state.revisit = layer.revisit;
    state.presentation = layer.presentation;
    state.dialog_label = layer.dialog_label.clone();
    state.dialog_description = layer.dialog_description.clone();
    state.name_rect = None;
    state.duration_rect = None;
    state.show_as_rect = None;
    state.dialog_title_rect = None;
    state.dialog_description_rect = None;
    state.hide_other_rect = None;
    state.pause_base_rect = None;
    state.prevent_clicks_rect = None;
    state.hide_base_rect = None;
    state.hide_when_ends_rect = None;
    state.allow_seek_rect = None;
    state.revisit_rect = None;
    state.ok_rect = None;
    state.cancel_rect = None;
}

/// Open the Layer Settings window for a layer on the current slide.
pub fn open_layer_settings(editor: &mut Editor, slide_id: &str, layer_id: &str) {
    let Some(slide) = editor.session.course.slide(slide_id) else {
        return;
    };
    let Some(layer) = slide.layer(layer_id) else {
        return;
    };
    load_layer_settings(
        &mut editor.ui.layer_settings,
        slide,
        layer,
        editor.session.revision,
    );
}

/// Open the Layer Settings window for one or more layers on `slide_id`.
///
/// Single-layer slices delegate to [`open_layer_settings`]. Multiple layers
/// load shared settings and track mixed/indeterminate values.
pub fn open_multi_layer_settings(editor: &mut Editor, slide_id: &str, layer_ids: &[String]) {
    if layer_ids.is_empty() {
        return;
    }
    if layer_ids.len() == 1 {
        open_layer_settings(editor, slide_id, &layer_ids[0]);
        return;
    }
    let Some(slide) = editor.session.course.slide(slide_id) else {
        return;
    };
    let layers: Vec<&Layer> = slide
        .layers
        .iter()
        .filter(|layer| layer_ids.iter().any(|id| id == &layer.id))
        .collect();
    let Some(first) = layers.first().copied() else {
        return;
    };
    if layers.len() == 1 {
        load_layer_settings(
            &mut editor.ui.layer_settings,
            slide,
            first,
            editor.session.revision,
        );
        return;
    }

    let state = &mut editor.ui.layer_settings;
    state.close();
    state.open = Some(LayerSettingsTarget {
        slide: slide.id.clone(),
        layer: first.id.clone(),
        layers: layers.iter().map(|l| l.id.clone()).collect(),
    });
    state.slide = slide.id.clone();
    state.layer = first.id.clone();
    state.opened_revision = editor.session.revision;

    let same_duration = layers.iter().all(|l| l.duration_ms == first.duration_ms);
    state.duration_ms = first.duration_ms;
    state.multi_duration_mixed = !same_duration;
    state.multi_duration_changed = false;
    state.multi_duration_text = if same_duration {
        format!("{:.1}", f64::from(first.duration_ms) / 1000.0)
    } else {
        String::new()
    };

    state.hide_other_layers = first.hide_other_layers;
    state.mixed_hide_other_layers = !layers
        .iter()
        .all(|l| l.hide_other_layers == first.hide_other_layers);
    state.hide_base_objects = first.hide_base_objects;
    state.mixed_hide_base_objects = !layers
        .iter()
        .all(|l| l.hide_base_objects == first.hide_base_objects);
    state.pause_base_timeline = first.pauses_base_timeline();
    state.mixed_pause_base_timeline = !layers
        .iter()
        .all(|l| l.pauses_base_timeline() == first.pauses_base_timeline());
    state.prevent_base_clicks = first.prevents_base_clicks();
    state.mixed_prevent_base_clicks = !layers
        .iter()
        .all(|l| l.prevents_base_clicks() == first.prevents_base_clicks());
    state.hide_when_timeline_ends = first.hide_when_timeline_ends;
    state.mixed_hide_when_timeline_ends = !layers
        .iter()
        .all(|l| l.hide_when_timeline_ends == first.hide_when_timeline_ends);
    state.allow_seek = first.allow_seek;
    state.mixed_allow_seek = !layers.iter().all(|l| l.allow_seek == first.allow_seek);
    state.revisit = first.revisit;
    state.mixed_revisit = !layers.iter().all(|l| l.revisit == first.revisit);
    state.presentation = first.presentation;
    state.mixed_presentation = !layers.iter().all(|l| l.presentation == first.presentation);
}

fn start_layer_rename(editor: &mut Editor, slide_id: &str, layer_id: &str) {
    let Some(layer) = editor
        .session
        .course
        .slide(slide_id)
        .and_then(|slide| slide.layer(layer_id))
    else {
        return;
    };
    editor.selection.layer = Some(layer_id.to_owned());
    editor.selection.repair(&editor.session.course);
    editor.ui.layers.rename = Some(LayerRename {
        slide: slide_id.to_owned(),
        layer: layer_id.to_owned(),
        buffer: layer.name.clone(),
        original: layer.name.clone(),
        just_entered: true,
    });
}

/// Render the Slide Layers panel that sits on the right side of the bottom panel.
pub fn show_layers_panel(
    editor: &mut Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
) {
    editor.ui.layers.sync(
        &editor.session.course,
        &editor.selection,
        editor.session.revision,
    );

    // Escape cancels a row drag before the canvas clears the selection.
    if editor.ui.layers.active_row_drag.is_some()
        && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
    {
        editor.ui.layers.active_row_drag = None;
    }

    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return;
    };
    let slide_id = slide.id.clone();
    let selected_layer = editor.selection.layer.clone();
    // Front to back: the top row is the frontmost layer.
    let layers: Vec<(String, String)> = slide
        .layers
        .iter()
        .rev()
        .map(|layer| (layer.id.clone(), layer.name.clone()))
        .collect();

    let p = coursecraft_render::palette(ui.ctx());
    let panel_rect = ui.available_rect_before_wrap();
    editor.ui.layers.panel_rect = Some(panel_rect);
    if ui.input(|i| i.pointer.primary_pressed())
        && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
    {
        if panel_rect.contains(pos) && crate::widgets::pointer_reaches(ui, pos) {
            editor.ui.layers.panel_focused = true;
        } else if !panel_rect.contains(pos) {
            editor.ui.layers.panel_focused = false;
        }
    }
    editor.ui.layers.layer_row_rects.clear();
    editor.ui.layers.eye_rects.clear();
    editor.ui.layers.gear_rects.clear();
    editor.ui.layers.rename_edit_rect = None;

    let header_rect = Rect::from_min_size(
        panel_rect.min,
        vec2(panel_rect.width(), LAYERS_HEADER_HEIGHT),
    );
    editor.ui.layers.header_rect = Some(header_rect);
    painter_header(ui, header_rect, &p);
    if editor.ui.dock.enabled {
        let btn_size = vec2(
            coursecraft_render::CONTROL_COMPACT,
            coursecraft_render::CONTROL_COMPACT,
        );
        let btn_x = if crate::i18n::is_rtl() {
            header_rect.left() + 4.0 + btn_size.x * 0.5
        } else {
            header_rect.right() - 4.0 - btn_size.x * 0.5
        };
        let btn_rect = Rect::from_center_size(pos2(btn_x, header_rect.center().y), btn_size);
        if ui
            .scope_builder(egui::UiBuilder::new().max_rect(btn_rect), |ui| {
                crate::widgets::icon_button(
                    ui,
                    coursecraft_render::Icon::CaretDown,
                    crate::tl!("Collapse bottom panel"),
                )
            })
            .inner
            .clicked()
        {
            crate::dock::set_edge_collapsed(editor, crate::dock::CollapseEdge::Bottom, true);
        }
    }

    let dim_row_wraps = footer_needs_two_rows(ui, panel_rect.width());
    let empty_msg_h = if layers.is_empty() {
        let msg =
            crate::tl!("Layers show extra content on top of the slide, like popups and feedback.");
        let msg_w = (panel_rect.width() - 16.0).max(40.0);
        let font_id = FontId::proportional(coursecraft_render::SIZE_SMALL);
        let line_height = coursecraft_render::ui_line_height(ui.ctx(), font_id.size);
        let mut job = egui::text::LayoutJob::single_section(
            msg.to_owned(),
            egui::TextFormat {
                font_id,
                color: Color32::PLACEHOLDER,
                line_height,
                ..Default::default()
            },
        );
        job.wrap = egui::text::TextWrapping::wrap_at_width(msg_w);
        (ui.painter().layout_job(job).size().y + 12.0).max(38.0)
    } else {
        0.0
    };
    let base_footer_h = if dim_row_wraps { 64.0 } else { 38.0 };
    let footer_height = base_footer_h + empty_msg_h;
    let content_top = header_rect.max.y;
    let content_avail = (panel_rect.max.y - content_top).max(0.0);
    if content_avail < LAYER_ROW_HEIGHT + footer_height {
        // Panel is too short for pinned Base row + footer: scroll rows, Base row and footer
        // together beneath the header so the Base row never overlaps the header.
        let body_rect = Rect::from_min_max(
            pos2(panel_rect.min.x, content_top),
            pos2(panel_rect.max.x, panel_rect.max.y.max(content_top)),
        );
        editor.ui.layers.base_row_rect = Some(Rect::from_min_size(
            pos2(body_rect.min.x, content_top),
            vec2(body_rect.width(), 0.0),
        ));
        let mut body_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(body_rect)
                .layout(crate::i18n::column_layout()),
        );
        body_ui.set_clip_rect(body_rect.intersect(ui.clip_rect()));
        let mut rows_bottom = content_top;
        egui::ScrollArea::vertical()
            .id_salt("slide_layers_scroll")
            .auto_shrink([false, false])
            .show(&mut body_ui, |ui| {
                for (layer_id, layer_name) in &layers {
                    let row_selected = editor.ui.layers.selected_layers.contains(layer_id)
                        || selected_layer.as_deref() == Some(layer_id.as_str());
                    show_layer_row(
                        editor,
                        ui,
                        &slide_id,
                        layer_id,
                        layer_name,
                        &layers,
                        body_rect.width(),
                        row_selected,
                        actions,
                    );
                }
                rows_bottom = ui.cursor().min.y;
                let (scrolled_base, _) = ui
                    .allocate_exact_size(vec2(body_rect.width(), LAYER_ROW_HEIGHT), Sense::hover());
                editor.ui.layers.base_row_rect = Some(Rect::from_min_max(
                    pos2(scrolled_base.min.x, scrolled_base.min.y.max(content_top)),
                    pos2(scrolled_base.max.x, scrolled_base.max.y.max(content_top)),
                ));
                show_base_row(
                    editor,
                    ui,
                    &slide_id,
                    scrolled_base,
                    selected_layer.is_none(),
                    &p,
                );
                let footer_resp = ui.scope(|ui| {
                    show_footer(
                        editor,
                        ui,
                        &slide_id,
                        selected_layer.as_deref(),
                        layers.is_empty(),
                        actions,
                    );
                });
                let _ = footer_resp;
            });
        let rows_rect = Rect::from_min_max(
            pos2(body_rect.min.x, content_top),
            pos2(
                body_rect.max.x,
                rows_bottom.max(content_top).min(body_rect.max.y),
            ),
        );
        handle_row_drag(editor, ui, &layers, rows_rect, actions);
        return;
    }

    let footer_rect = Rect::from_min_max(
        pos2(panel_rect.min.x, panel_rect.max.y - footer_height),
        panel_rect.max,
    );
    let base_row_rect = Rect::from_min_max(
        pos2(panel_rect.min.x, footer_rect.min.y - LAYER_ROW_HEIGHT),
        pos2(panel_rect.max.x, footer_rect.min.y),
    );
    editor.ui.layers.base_row_rect = Some(base_row_rect);

    let rows_rect = Rect::from_min_max(
        pos2(panel_rect.min.x, header_rect.max.y),
        pos2(panel_rect.max.x, base_row_rect.min.y),
    );
    if rows_rect.height() > 0.0 {
        let mut rows_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rows_rect)
                .layout(crate::i18n::column_layout()),
        );
        rows_ui.set_clip_rect(rows_rect.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .id_salt("slide_layers_scroll")
            .auto_shrink([false, false])
            .show(&mut rows_ui, |ui| {
                for (layer_id, layer_name) in &layers {
                    let row_selected = editor.ui.layers.selected_layers.contains(layer_id)
                        || selected_layer.as_deref() == Some(layer_id.as_str());
                    show_layer_row(
                        editor,
                        ui,
                        &slide_id,
                        layer_id,
                        layer_name,
                        &layers,
                        rows_rect.width(),
                        row_selected,
                        actions,
                    );
                }
                let remaining_h = ui.available_height();
                if remaining_h > 0.0 {
                    let empty_resp =
                        ui.allocate_response(vec2(rows_rect.width(), remaining_h), Sense::click());
                    empty_resp.context_menu(|ui| {
                        show_paste_layer_menu_item(editor, ui, &slide_id);
                    });
                }
            });
    }

    handle_row_drag(editor, ui, &layers, rows_rect, actions);

    show_base_row(
        editor,
        ui,
        &slide_id,
        base_row_rect,
        selected_layer.is_none(),
        &p,
    );

    let mut footer_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(footer_rect)
            .layout(crate::i18n::column_layout()),
    );
    footer_ui.set_clip_rect(footer_rect.intersect(ui.clip_rect()));
    show_footer(
        editor,
        &mut footer_ui,
        &slide_id,
        selected_layer.as_deref(),
        layers.is_empty(),
        actions,
    );
}

fn painter_header(ui: &Ui, rect: Rect, p: &coursecraft_render::Palette) {
    let painter = ui.painter_at(rect);
    let rtl = crate::i18n::is_rtl();
    // Leave room for the collapse chevron at the trailing edge.
    let trailing_reserve = coursecraft_render::CONTROL_COMPACT + 8.0;
    let max_w = (rect.width() - trailing_reserve - 8.0).max(16.0);
    let font_id = FontId::new(
        coursecraft_render::SIZE_CAPTION,
        FontFamily::Name("ui-semibold".into()),
    );
    let line_height = coursecraft_render::ui_line_height(ui.ctx(), font_id.size);
    let mut job = egui::text::LayoutJob::single_section(
        crate::tl!("Slide Layers").to_owned(),
        egui::TextFormat {
            font_id,
            color: p.text_secondary,
            line_height,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    let galley = painter.layout_job(job);
    let x = if rtl {
        rect.right() - 8.0 - galley.size().x
    } else {
        rect.left() + 8.0
    };
    let y = rect.center().y - galley.size().y * 0.5;
    painter.galley(pos2(x, y), galley, p.text_secondary);
}

fn show_paste_layer_menu_item(editor: &mut Editor, ui: &mut Ui, slide_id: &str) {
    let has_copied = !editor.ui.layers.copied_layers.is_empty();
    if ui
        .add_enabled(has_copied, egui::Button::new(crate::tl!("Paste layer")))
        .on_disabled_hover_text(crate::tl!("Copy a layer first"))
        .clicked()
    {
        crate::clipboard::paste_layers(editor, slide_id);
        ui.close();
    }
}

fn show_base_row(
    editor: &mut Editor,
    ui: &mut Ui,
    slide_id: &str,
    rect: Rect,
    selected: bool,
    p: &coursecraft_render::Palette,
) {
    let painter = ui.painter_at(rect.expand2(vec2(0.0, 0.0)));
    painter.line_segment(
        [
            pos2(rect.left(), rect.top()),
            pos2(rect.right(), rect.top()),
        ],
        Stroke::new(1.0, p.border),
    );
    let response = ui.interact(
        rect,
        ui.scope_id().with("slide_layers_base_row"),
        Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, selected, crate::tl!("Base layer"))
    });
    if selected {
        let fill = if response.hovered() {
            crate::widgets::selected_hover_fill(p)
        } else {
            p.accent_subtle
        };
        painter.rect_filled(rect, CornerRadius::ZERO, fill);
    } else if response.hovered() {
        painter.rect_filled(rect, CornerRadius::ZERO, p.hover);
    }
    let rtl = crate::i18n::is_rtl();
    let base_x = if rtl {
        rect.right() - 8.0
    } else {
        rect.left() + 8.0
    };
    painter.text(
        pos2(base_x, rect.center().y),
        crate::i18n::start_align2(egui::Align::Center),
        crate::tl!("Base layer"),
        FontId::proportional(coursecraft_render::SIZE_BODY),
        if selected || response.hovered() {
            p.text
        } else {
            p.text_secondary
        },
    );
    crate::widgets::paint_focus_ring(ui, rect.shrink(2.0), CornerRadius::ZERO, &response);
    let response = crate::widgets::with_pointer(response, true);
    if response.clicked() {
        editor.ui.layers.panel_focused = true;
        editor.ui.layers.selected_layers.clear();
        editor.ui.layers.selection_anchor = None;
        editor.selection.layer = None;
        editor.selection.repair(&editor.session.course);
    }
    response.context_menu(|ui| {
        show_paste_layer_menu_item(editor, ui, slide_id);
    });
}

/// The fill behind a layer row: hover while dragged, the selection wash (deeper under the
/// pointer) when selected, and the hover fill under the pointer.
fn layer_row_fill(
    p: &coursecraft_render::Palette,
    is_dragged: bool,
    selected: bool,
    hovered: bool,
) -> Option<egui::Color32> {
    if is_dragged {
        Some(p.hover)
    } else if selected && hovered {
        Some(crate::widgets::selected_hover_fill(p))
    } else if selected {
        Some(p.accent_subtle)
    } else if hovered {
        Some(p.hover)
    } else {
        None
    }
}

/// Hover cursor for a layer row: a hand over the gear and over an eye that can
/// be toggled, a grab hand elsewhere on the row. The focused layer's eye
/// cannot be turned off, so it keeps the default cursor.
fn set_layer_row_cursor(ui: &Ui, over_eye: bool, over_gear: bool, focused: bool) {
    if over_gear || (over_eye && !focused && ui.is_enabled()) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    } else if !over_eye {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
}

fn handle_layer_row_click(
    editor: &mut Editor,
    layer_id: &str,
    displayed_layers: &[(String, String)],
    modifiers: Modifiers,
) {
    editor.ui.layers.panel_focused = true;
    if modifiers.shift {
        let anchor = editor
            .ui
            .layers
            .selection_anchor
            .clone()
            .or_else(|| editor.selection.layer.clone())
            .unwrap_or_else(|| layer_id.to_owned());
        let anchor_idx = displayed_layers.iter().position(|(id, _)| id == &anchor);
        let target_idx = displayed_layers.iter().position(|(id, _)| id == layer_id);
        editor.ui.layers.selected_layers.clear();
        if let (Some(a), Some(b)) = (anchor_idx, target_idx) {
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            for (id, _) in &displayed_layers[lo..=hi] {
                editor.ui.layers.selected_layers.insert(id.clone());
            }
        } else {
            editor.ui.layers.selected_layers.insert(layer_id.to_owned());
        }
        if editor.ui.layers.selection_anchor.is_none() {
            editor.ui.layers.selection_anchor = Some(anchor);
        }
        editor.selection.layer = Some(layer_id.to_owned());
    } else if modifiers.command {
        if editor.ui.layers.selected_layers.contains(layer_id) {
            editor.ui.layers.selected_layers.remove(layer_id);
            if editor.selection.layer.as_deref() == Some(layer_id) {
                editor.selection.layer = editor.ui.layers.selected_layers.iter().next().cloned();
            }
        } else {
            editor.ui.layers.selected_layers.insert(layer_id.to_owned());
            editor.ui.layers.selection_anchor = Some(layer_id.to_owned());
            editor.selection.layer = Some(layer_id.to_owned());
        }
    } else {
        editor.ui.layers.selected_layers.clear();
        editor.ui.layers.selected_layers.insert(layer_id.to_owned());
        editor.ui.layers.selection_anchor = Some(layer_id.to_owned());
        editor.selection.layer = Some(layer_id.to_owned());
    }
    editor.selection.repair(&editor.session.course);
}

fn handle_layer_row_eye_or_gear(
    editor: &mut Editor,
    slide_id: &str,
    layer_id: &str,
    over_eye: bool,
    over_gear: bool,
    focused: bool,
    shown: bool,
) {
    if over_gear {
        let selected_ids = editor
            .session
            .course
            .slide(slide_id)
            .map(|slide| {
                editor
                    .ui
                    .layers
                    .selected_layer_ids_in_authored_order(slide, editor.selection.layer.as_deref())
            })
            .unwrap_or_default();
        if selected_ids.len() > 1 && selected_ids.iter().any(|id| id == layer_id) {
            open_multi_layer_settings(editor, slide_id, &selected_ids);
        } else {
            open_layer_settings(editor, slide_id, layer_id);
        }
    } else if over_eye && !focused {
        if shown {
            editor.ui.layers.shown_layers.remove(layer_id);
        } else {
            editor.ui.layers.shown_layers.insert(layer_id.to_owned());
        }
    }
}

fn layer_row_rects(row_rect: Rect, rtl: bool) -> (Rect, Rect, Rect) {
    let icon_sz = vec2(26.0, 26.0);
    if rtl {
        let eye =
            Rect::from_center_size(pos2(row_rect.right() - 15.0, row_rect.center().y), icon_sz);
        let gear =
            Rect::from_center_size(pos2(row_rect.left() + 15.0, row_rect.center().y), icon_sz);
        let name = Rect::from_min_max(
            pos2(gear.right() + 4.0, row_rect.top()),
            pos2(eye.left() - 4.0, row_rect.bottom()),
        );
        (eye, gear, name)
    } else {
        let eye =
            Rect::from_center_size(pos2(row_rect.left() + 15.0, row_rect.center().y), icon_sz);
        let gear =
            Rect::from_center_size(pos2(row_rect.right() - 15.0, row_rect.center().y), icon_sz);
        let name = Rect::from_min_max(
            pos2(eye.right() + 4.0, row_rect.top()),
            pos2(gear.left() - 4.0, row_rect.bottom()),
        );
        (eye, gear, name)
    }
}

#[allow(clippy::too_many_arguments)]
fn show_layer_row(
    editor: &mut Editor,
    ui: &mut Ui,
    slide_id: &str,
    layer_id: &str,
    layer_name: &str,
    displayed_layers: &[(String, String)],
    row_width: f32,
    selected: bool,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let renaming = editor
        .ui
        .layers
        .rename
        .as_ref()
        .is_some_and(|rename| rename.slide == slide_id && rename.layer == layer_id);
    let (row_rect, _) = ui.allocate_exact_size(vec2(row_width, LAYER_ROW_HEIGHT), Sense::hover());
    let response = ui.interact(
        row_rect,
        ui.scope_id().with(("layer_row", slide_id, layer_id)),
        Sense::click(),
    );
    let layer_label = craft_i18n::fmt(crate::tl!("Layer {name}"), &[("name", layer_name)]);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, selected, layer_label.clone())
    });
    editor
        .ui
        .layers
        .layer_row_rects
        .insert(layer_id.to_owned(), row_rect);

    let is_dragged = editor
        .ui
        .layers
        .active_row_drag
        .as_ref()
        .is_some_and(|drag| drag.layer == layer_id);
    let painter = ui.painter_at(row_rect);
    if let Some(fill) = layer_row_fill(&p, is_dragged, selected, response.hovered()) {
        painter.rect_filled(row_rect, CornerRadius::ZERO, fill);
    }
    crate::widgets::paint_focus_ring(ui, row_rect.shrink(2.0), CornerRadius::ZERO, &response);

    if renaming {
        show_rename_editor(editor, ui, row_rect, slide_id, layer_id, actions);
        return;
    }

    let rtl = crate::i18n::is_rtl();
    let (eye_rect, gear_rect, name_rect) = layer_row_rects(row_rect, rtl);
    let name_color = if selected { p.text } else { p.text_secondary };
    let mut name_job = egui::text::LayoutJob::simple_singleline(
        layer_name.to_owned(),
        FontId::proportional(coursecraft_render::SIZE_BODY),
        name_color,
    );
    name_job.wrap = egui::text::TextWrapping::truncate_at_width(name_rect.width().max(0.0));
    let name_galley = painter.layout_job(name_job);
    let name_elided = name_galley.elided;
    let name_x = if rtl {
        name_rect.right() - name_galley.size().x
    } else {
        name_rect.left()
    };
    let painted_name_rect = Rect::from_min_size(
        pos2(name_x, name_rect.center().y - name_galley.size().y * 0.5),
        name_galley.size(),
    );
    painter.galley(painted_name_rect.min, name_galley, name_color);
    if name_elided {
        ui.interact(
            name_rect,
            ui.scope_id().with(("layer_name_tip", slide_id, layer_id)),
            Sense::hover(),
        )
        .on_hover_text(layer_name);
    }

    let focus_layer = editor.selection.layer.as_deref();
    let focused = focus_layer == Some(layer_id);
    let shown = editor.ui.layers.is_shown(layer_id);

    // A pointer over a menu or window drawn on top of the panel is not over the row.
    let raw_pointer = ui.input(|input| input.pointer.interact_pos());
    let covered = raw_pointer.is_some_and(|pos| !crate::widgets::pointer_reaches(ui, pos));
    let pointer = raw_pointer.filter(|_| !covered);
    let primary_pressed = pointer.is_some() && ui.input(|input| input.pointer.primary_pressed());
    let over_eye = pointer.is_some_and(|pos| eye_rect.contains(pos));
    let over_gear = pointer.is_some_and(|pos| gear_rect.contains(pos));
    if editor.ui.layers.active_row_drag.is_none() && !renaming && response.hovered() {
        set_layer_row_cursor(ui, over_eye, over_gear, focused);
    }

    // The eye and gear sit inside the row, so handle their presses here rather
    // than adding overlapping click widgets. The row only selects elsewhere.
    let modifiers = ui.input(|input| input.modifiers);
    if primary_pressed {
        handle_layer_row_eye_or_gear(
            editor, slide_id, layer_id, over_eye, over_gear, focused, shown,
        );
    }

    if !covered && !over_eye && !over_gear {
        if response.double_clicked() {
            start_layer_rename(editor, slide_id, layer_id);
        } else if response.clicked() {
            handle_layer_row_click(editor, layer_id, displayed_layers, modifiers);
        }
        if response.secondary_clicked() || response.container_secondary_clicked() {
            editor.ui.layers.panel_focused = true;
            if !editor.ui.layers.selected_layers.contains(layer_id) {
                editor.ui.layers.selected_layers.clear();
                editor.ui.layers.selected_layers.insert(layer_id.to_owned());
                editor.ui.layers.selection_anchor = Some(layer_id.to_owned());
            }
            editor.selection.layer = Some(layer_id.to_owned());
            editor.selection.repair(&editor.session.course);
        }
    }

    let index = editor
        .session
        .course
        .slide(slide_id)
        .and_then(|slide| slide.layers.iter().position(|layer| layer.id == layer_id));
    let layer_count = editor
        .session
        .course
        .slide(slide_id)
        .map_or(0, |slide| slide.layers.len());
    if let Some(index) = index {
        response.context_menu(|ui| {
            show_layer_row_menu(editor, ui, slide_id, layer_id, index, layer_count, actions);
        });
    }

    if primary_pressed
        && !modifiers.shift
        && !modifiers.command
        && let Some(pos) = pointer
        && row_rect.contains(pos)
        && !over_eye
        && !over_gear
        && editor.ui.layers.rename.is_none()
    {
        if !editor.ui.layers.selected_layers.contains(layer_id) {
            editor.ui.layers.selected_layers.clear();
            editor.ui.layers.selected_layers.insert(layer_id.to_owned());
            editor.ui.layers.selection_anchor = Some(layer_id.to_owned());
        }
        editor.selection.layer = Some(layer_id.to_owned());
        editor.selection.repair(&editor.session.course);
        editor.ui.layers.active_row_drag = Some(LayerRowDrag {
            layer: layer_id.to_owned(),
            start_pointer_y: pos.y,
            moved: false,
            target_slot: 0,
        });
    }

    // Eye: the focused layer always reads as on and cannot be turned off.
    editor
        .ui
        .layers
        .eye_rects
        .insert(layer_id.to_owned(), eye_rect);
    if ui.is_rect_visible(eye_rect) {
        let icon = if focused || shown {
            coursecraft_render::Icon::Eye
        } else {
            coursecraft_render::Icon::EyeSlash
        };
        // Off is a normal, clickable state: muted, not the disabled colour.
        let color = if !focused && ui.is_enabled() && ui.rect_contains_pointer(eye_rect) {
            p.text
        } else if focused || shown {
            p.text_secondary
        } else {
            p.text_tertiary
        };
        paint_icon(ui, eye_rect, icon, color);
    }
    let eye_tooltip = if focused {
        crate::tl!("The focused layer stays visible")
    } else if shown {
        crate::tl!("Hide layer")
    } else {
        crate::tl!("Show layer")
    };
    let eye_resp = ui
        .interact(
            eye_rect,
            ui.scope_id().with(("layer_eye", slide_id, layer_id)),
            Sense::hover(),
        )
        .on_hover_text(eye_tooltip);
    // The focused layer's eye cannot be turned off, so it shows no hand.
    let eye_resp = crate::widgets::with_pointer(eye_resp, !focused && ui.is_enabled());
    eye_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !focused, eye_tooltip));

    // Gear opens Layer Settings.
    editor
        .ui
        .layers
        .gear_rects
        .insert(layer_id.to_owned(), gear_rect);
    if ui.is_rect_visible(gear_rect) {
        let color = if ui.is_enabled() && ui.rect_contains_pointer(gear_rect) {
            p.text
        } else {
            p.text_secondary
        };
        paint_icon(ui, gear_rect, coursecraft_render::Icon::Gear, color);
    }
    let gear_resp = ui
        .interact(
            gear_rect,
            ui.scope_id().with(("layer_gear", slide_id, layer_id)),
            Sense::hover(),
        )
        .on_hover_text(crate::tl!("Layer settings"))
        .on_hover_cursor(CursorIcon::PointingHand);
    gear_resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, crate::tl!("Layer settings"))
    });
}

fn paint_icon(ui: &Ui, rect: Rect, icon: coursecraft_render::Icon, color: Color32) {
    let painter = ui.painter_at(rect);
    let galley = painter.layout_no_wrap(
        icon.codepoint().to_string(),
        FontId::new(
            coursecraft_render::ICON_SM,
            FontFamily::Name("phosphor".into()),
        ),
        color,
    );
    painter.galley(
        pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        color,
    );
}

#[allow(clippy::too_many_arguments)]
fn show_rename_editor(
    editor: &mut Editor,
    ui: &mut Ui,
    row_rect: Rect,
    slide_id: &str,
    layer_id: &str,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let Some(rename) = editor.ui.layers.rename.clone() else {
        return;
    };
    let mut buffer = rename.buffer.clone();
    let edit_id = ui.scope_id().with(("layer_rename", slide_id, layer_id));
    let edit_rect = Rect::from_min_max(
        pos2(row_rect.left() + 8.0, row_rect.top() + 3.0),
        pos2(row_rect.right() - 8.0, row_rect.bottom() - 3.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(edit_rect)
            .layout(crate::i18n::column_layout()),
    );
    let mut output = crate::widgets::text_field_show(
        &mut child,
        TextEdit::singleline(&mut buffer)
            .align(egui::Align2::LEFT_CENTER)
            .id(edit_id)
            .desired_width(edit_rect.width())
            .margin(egui::Margin::same(1)),
    );
    editor.ui.layers.rename_edit_rect = Some(output.response.rect);

    if rename.just_entered {
        output.response.request_focus();
        let chars = buffer.chars().count();
        output
            .state
            .cursor
            .set_char_range(Some(egui::text_selection::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(chars),
            )));
        output.state.store(ui.ctx(), output.response.id);
        if let Some(state) = editor.ui.layers.rename.as_mut() {
            state.just_entered = false;
        }
    }

    if let Some(state) = editor.ui.layers.rename.as_mut() {
        state.buffer = buffer.clone();
    }

    let enter = output.response.has_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    let escaped = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
    let lost = output.response.lost_focus();
    let clicked_outside = ui.input(|input| {
        input.pointer.primary_pressed()
            && input
                .pointer
                .interact_pos()
                .is_some_and(|pos| !row_rect.contains(pos))
    });

    if escaped {
        editor.ui.layers.rename = None;
    } else if enter || lost || clicked_outside {
        let name = buffer.trim().to_owned();
        if !name.is_empty() && name != rename.original {
            actions.push((
                "layer.update",
                serde_json::json!({
                    "slide": slide_id,
                    "layer": layer_id,
                    "name": name,
                }),
            ));
        }
        editor.ui.layers.rename = None;
    }
}

fn show_layer_row_menu(
    editor: &mut Editor,
    ui: &mut Ui,
    slide_id: &str,
    layer_id: &str,
    index: usize,
    layer_count: usize,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let selected_ids = editor
        .session
        .course
        .slide(slide_id)
        .map(|slide| {
            editor
                .ui
                .layers
                .selected_layer_ids_in_authored_order(slide, editor.selection.layer.as_deref())
        })
        .unwrap_or_default();
    let multi = selected_ids.len() > 1 && selected_ids.iter().any(|id| id == layer_id);

    if ui.button(crate::tl!("Rename")).clicked() {
        start_layer_rename(editor, slide_id, layer_id);
        ui.close();
    }
    if ui.button(crate::tl!("Layer settings…")).clicked() {
        if multi {
            open_multi_layer_settings(editor, slide_id, &selected_ids);
        } else {
            open_layer_settings(editor, slide_id, layer_id);
        }
        ui.close();
    }
    if ui.button(crate::tl!("Duplicate")).clicked() {
        actions.push((
            "layer.duplicate",
            serde_json::json!({ "slide": slide_id, "layer": layer_id }),
        ));
        ui.close();
    }
    if ui.button(crate::tl!("Copy")).clicked() {
        if multi {
            crate::clipboard::copy_layers(editor, slide_id, &selected_ids);
        } else {
            crate::clipboard::copy_layers(editor, slide_id, &[layer_id.to_owned()]);
        }
        ui.close();
    }
    let has_copied = !editor.ui.layers.copied_layers.is_empty();
    if ui
        .add_enabled(has_copied, egui::Button::new(crate::tl!("Paste")))
        .on_disabled_hover_text(crate::tl!("Copy a layer first"))
        .clicked()
    {
        crate::clipboard::paste_layers(editor, slide_id);
        ui.close();
    }
    let can_forward = index.saturating_add(1) < layer_count;
    if ui
        .add_enabled(can_forward, egui::Button::new(crate::tl!("Bring forward")))
        .on_disabled_hover_text(crate::tl!("Already at the front"))
        .clicked()
    {
        actions.push((
            "layer.move",
            serde_json::json!({
                "slide": slide_id,
                "layer": layer_id,
                "to": index.saturating_add(1),
            }),
        ));
        ui.close();
    }
    let can_backward = index > 0;
    if ui
        .add_enabled(can_backward, egui::Button::new(crate::tl!("Send backward")))
        .on_disabled_hover_text(crate::tl!("Already at the back"))
        .clicked()
    {
        actions.push((
            "layer.move",
            serde_json::json!({
                "slide": slide_id,
                "layer": layer_id,
                "to": index.saturating_sub(1),
            }),
        ));
        ui.close();
    }
    if crate::destructive_action_button(ui, crate::tl!("Delete")).clicked() {
        if multi {
            delete_layers_batch(editor, slide_id, &selected_ids);
        } else {
            actions.push((
                "layer.delete",
                serde_json::json!({ "slide": slide_id, "layer": layer_id }),
            ));
        }
        ui.close();
    }
}

fn delete_layers_batch(editor: &mut Editor, slide_id: &str, layer_ids: &[String]) {
    if layer_ids.is_empty() {
        return;
    }
    let steps: Vec<(String, Json)> = layer_ids
        .iter()
        .map(|id| {
            (
                "layer.delete".to_owned(),
                serde_json::json!({ "slide": slide_id, "layer": id }),
            )
        })
        .collect();
    if editor.run_batch(&steps).is_some() {
        editor.ui.layers.selected_layers.clear();
        editor.ui.layers.selection_anchor = None;
        editor.selection.repair(&editor.session.course);
    }
}

fn footer_label_width(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER)
        .size()
        .x
}

fn footer_needs_two_rows(ui: &Ui, avail_w: f32) -> bool {
    let body_font = egui::TextStyle::Body.resolve(ui.style());
    let btn_font = FontId::proportional(coursecraft_render::SIZE_BODY);
    let short_add_w =
        footer_label_width(ui, crate::tl!("+ New"), btn_font) + coursecraft_render::SPACE_MD * 2.0;
    let icons_w = coursecraft_render::CONTROL_COMPACT * 3.0 + 3.0 * 2.0;
    let check_chrome = ui.spacing().icon_width + ui.spacing().icon_spacing + 6.0;
    let dim_w = footer_label_width(ui, crate::tl!("Dim"), body_font) + check_chrome;
    let right_pad = coursecraft_render::SPACE_MD;
    short_add_w + icons_w + 2.0 + dim_w + right_pad > avail_w
}

fn show_footer(
    editor: &mut Editor,
    ui: &mut Ui,
    slide_id: &str,
    selected_layer: Option<&str>,
    no_layers: bool,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    if no_layers {
        ui.add_space(4.0);
        // Same 8 pt inner margin on both sides as the rows above.
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(8, 0))
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::tl!(
                            "Layers show extra content on top of the slide, like popups and feedback."
                        ))
                        .color(p.text_secondary)
                        .size(coursecraft_render::SIZE_SMALL)
                        .line_height(coursecraft_render::ui_line_height(
                            ui.ctx(),
                            coursecraft_render::SIZE_SMALL,
                        )),
                    )
                    .wrap(),
                );
            });
        ui.add_space(4.0);
    }
    let avail_w = ui.available_width();
    let body_font = egui::TextStyle::Body.resolve(ui.style());
    let btn_font = FontId::proportional(coursecraft_render::SIZE_BODY);
    let full_add_w = footer_label_width(ui, crate::tl!("+ New layer"), btn_font.clone())
        + coursecraft_render::SPACE_MD * 2.0;
    let short_add_w =
        footer_label_width(ui, crate::tl!("+ New"), btn_font) + coursecraft_render::SPACE_MD * 2.0;
    let icons_w = coursecraft_render::CONTROL_COMPACT * 3.0 + 4.0 * 3.0;
    let check_chrome = ui.spacing().icon_width + ui.spacing().icon_spacing + 6.0;
    let dim_w = footer_label_width(ui, crate::tl!("Dim"), body_font) + check_chrome;
    let right_pad = coursecraft_render::SPACE_MD;

    let two_rows = footer_needs_two_rows(ui, avail_w);
    let narrow =
        avail_w < 230.0 || (!two_rows && full_add_w + icons_w + 4.0 + dim_w + right_pad > avail_w);
    let item_gap = if narrow || two_rows { 2.0 } else { 4.0 };
    let add_label = if narrow {
        crate::tl!("+ New")
    } else {
        crate::tl!("+ New layer")
    };
    let _ = short_add_w;

    let draw_row =
        |editor: &mut Editor, footer: &mut Ui, actions: &mut Vec<(&'static str, Json)>| {
            if crate::i18n::is_rtl() {
                footer.spacing_mut().item_spacing.x = 0.0;
                footer.add_space(4.0);
            }
            footer.spacing_mut().item_spacing.x = item_gap;

            let mut add = crate::quiet_button(footer, add_label, crate::QuietTone::Accent, true);
            if narrow {
                add = add.on_hover_text(crate::tl!("New layer"));
            }
            editor.ui.layers.add_button_rect = Some(add.rect);
            if add.clicked() {
                actions.push(("layer.add", serde_json::json!({ "slide": slide_id })));
            }

            let selected_ids = editor
                .session
                .course
                .slide(slide_id)
                .map(|slide| {
                    editor
                        .ui
                        .layers
                        .selected_layer_ids_in_authored_order(slide, selected_layer)
                })
                .unwrap_or_default();
            let has_selection = !selected_ids.is_empty();

            let duplicate = crate::widgets::icon_button_enabled(
                footer,
                coursecraft_render::Icon::Copy,
                has_selection,
                if has_selection {
                    "Duplicate layer"
                } else {
                    "Select a layer to duplicate"
                },
            );
            editor.ui.layers.duplicate_button_rect = Some(duplicate.rect);
            if duplicate.clicked() {
                if selected_ids.len() > 1 {
                    let steps: Vec<(String, Json)> = selected_ids
                        .iter()
                        .map(|id| {
                            (
                                "layer.duplicate".to_owned(),
                                serde_json::json!({ "slide": slide_id, "layer": id }),
                            )
                        })
                        .collect();
                    editor.run_batch(&steps);
                } else if let Some(layer_id) = selected_ids.first() {
                    actions.push((
                        "layer.duplicate",
                        serde_json::json!({ "slide": slide_id, "layer": layer_id }),
                    ));
                }
            }

            let delete = crate::widgets::icon_button_danger(
                footer,
                coursecraft_render::Icon::Trash,
                has_selection,
                if has_selection {
                    "Delete layer"
                } else {
                    "Select a layer to delete"
                },
            );
            editor.ui.layers.delete_button_rect = Some(delete.rect);
            if delete.clicked() {
                if selected_ids.len() > 1 {
                    delete_layers_batch(editor, slide_id, &selected_ids);
                } else if let Some(layer_id) = selected_ids.first() {
                    actions.push((
                        "layer.delete",
                        serde_json::json!({ "slide": slide_id, "layer": layer_id }),
                    ));
                }
            }

            let settings = crate::widgets::icon_button_enabled(
                footer,
                coursecraft_render::Icon::Gear,
                has_selection,
                if has_selection {
                    crate::tl!("Layer settings")
                } else {
                    crate::tl!("Select a layer for settings")
                },
            );
            editor.ui.layers.settings_button_rect = Some(settings.rect);
            if settings.clicked() && has_selection {
                open_multi_layer_settings(editor, slide_id, &selected_ids);
            }

            if !two_rows {
                footer.with_layout(crate::i18n::trailing_layout(), |ui| {
                    ui.add_space(coursecraft_render::SPACE_MD);
                    let dim = crate::widgets::checkbox(
                        ui,
                        &mut editor.ui.layers.dim_other_layers,
                        crate::tl!("Dim"),
                    );
                    editor.ui.layers.dim_rect = Some(dim.rect);
                    dim.on_hover_text(crate::tl!("Dim everything except the focused layer"));
                });
            }
        };

    if two_rows {
        crate::i18n::column(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.horizontal(|ui| {
                draw_row(editor, ui, actions);
            });
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                let dim = crate::widgets::wrapping_checkbox(
                    ui,
                    &mut editor.ui.layers.dim_other_layers,
                    crate::tl!("Dim"),
                );
                editor.ui.layers.dim_rect = Some(dim.rect);
                dim.on_hover_text(crate::tl!("Dim everything except the focused layer"));
            });
        });
    } else {
        let mut footer = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(ui.available_rect_before_wrap())
                .layout(crate::i18n::row_layout()),
        );
        draw_row(editor, &mut footer, actions);
    }
}

fn drop_slot(display: &[(String, String)], row_rects: &HashMap<String, Rect>, y: f32) -> usize {
    for (index, (id, _)) in display.iter().enumerate() {
        if let Some(rect) = row_rects.get(id)
            && y < rect.center().y
        {
            return index;
        }
    }
    display.len()
}

fn drop_line_y(
    display: &[(String, String)],
    row_rects: &HashMap<String, Rect>,
    slot: usize,
) -> Option<f32> {
    if let Some((id, _)) = display.get(slot)
        && let Some(rect) = row_rects.get(id)
    {
        return Some(rect.min.y);
    }
    display
        .last()
        .and_then(|(id, _)| row_rects.get(id))
        .map(|rect| rect.max.y)
}

fn handle_row_drag(
    editor: &mut Editor,
    ui: &Ui,
    display: &[(String, String)],
    total_area: Rect,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let Some(mut drag) = editor.ui.layers.active_row_drag.take() else {
        return;
    };
    let pointer = ui.input(|input| input.pointer.interact_pos());
    let down = ui.input(|input| input.pointer.primary_down());

    if down {
        if let Some(pos) = pointer {
            if (pos.y - drag.start_pointer_y).abs() >= 4.0 {
                drag.moved = true;
            }
            if drag.moved {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                drag.target_slot = drop_slot(display, &editor.ui.layers.layer_row_rects, pos.y);
                if let Some(y) =
                    drop_line_y(display, &editor.ui.layers.layer_row_rects, drag.target_slot)
                {
                    let p = coursecraft_render::palette(ui.ctx());
                    ui.painter().line_segment(
                        [pos2(total_area.min.x, y), pos2(total_area.max.x, y)],
                        Stroke::new(2.0, p.accent),
                    );
                }
            }
        }
        editor.ui.layers.active_row_drag = Some(drag);
    } else if drag.moved {
        let mut remaining: Vec<String> = display
            .iter()
            .map(|(id, _)| id.clone())
            .filter(|id| id != &drag.layer)
            .collect();
        let before = display
            .iter()
            .take(drag.target_slot)
            .filter(|(id, _)| id == &drag.layer)
            .count();
        let at = drag.target_slot.saturating_sub(before).min(remaining.len());
        remaining.insert(at, drag.layer.clone());
        // The engine's index counts from the back, so reverse the displayed list.
        if let Some(new_index) = remaining.iter().rev().position(|id| id == &drag.layer) {
            let current = editor
                .session
                .course
                .slide(&editor.selection.slide)
                .and_then(|slide| slide.layers.iter().position(|layer| layer.id == drag.layer));
            if current != Some(new_index) {
                actions.push((
                    "layer.move",
                    serde_json::json!({
                        "slide": editor.selection.slide,
                        "layer": drag.layer,
                        "to": new_index,
                    }),
                ));
            }
        }
    }
}

fn seek_label(mode: SeekMode) -> &'static str {
    match mode {
        SeekMode::Auto => crate::tl!("Automatic"),
        SeekMode::Yes => crate::tl!("Yes"),
        SeekMode::No => crate::tl!("No"),
    }
}

fn revisit_label(mode: RevisitMode) -> &'static str {
    match mode {
        RevisitMode::Auto => crate::tl!("Automatic"),
        RevisitMode::Reset => crate::tl!("Start over"),
        RevisitMode::Resume => crate::tl!("Resume where it left off"),
    }
}

fn seek_value(mode: SeekMode) -> &'static str {
    match mode {
        SeekMode::Auto => "auto",
        SeekMode::Yes => "yes",
        SeekMode::No => "no",
    }
}

fn revisit_value(mode: RevisitMode) -> &'static str {
    match mode {
        RevisitMode::Auto => "auto",
        RevisitMode::Reset => "reset",
        RevisitMode::Resume => "resume",
    }
}

fn presentation_label(mode: LayerPresentation) -> &'static str {
    match mode {
        LayerPresentation::Standard => crate::tl!("Standard layer"),
        LayerPresentation::Dialog => crate::tl!("Dialog"),
    }
}

fn truncate_dialog_label(text: &str) -> String {
    const MAX_CHARS: usize = 32;
    if text.chars().count() > MAX_CHARS {
        let mut cut: String = text.chars().take(MAX_CHARS).collect();
        cut.push('…');
        cut
    } else {
        text.to_owned()
    }
}

/// Text objects on `layer` that can name or describe a dialog.
fn dialog_text_objects(layer: &Layer) -> Vec<(String, String)> {
    layer
        .objects
        .iter()
        .filter_map(|object| {
            let ObjectKind::Text { text, .. } = &object.kind else {
                return None;
            };
            let name = object.name.trim();
            let label = if !name.is_empty() {
                name.to_owned()
            } else {
                let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if collapsed.is_empty() {
                    object.id.clone()
                } else {
                    truncate_dialog_label(&collapsed)
                }
            };
            Some((object.id.clone(), label))
        })
        .collect()
}

fn dialog_choice_label(selected: &Option<String>, text_objects: &[(String, String)]) -> String {
    match selected {
        None => crate::tl!("None").to_owned(),
        Some(id) => text_objects
            .iter()
            .find(|(object_id, _)| object_id == id)
            .map_or_else(
                || crate::tl!("Missing object").to_owned(),
                |(_, label)| label.clone(),
            ),
    }
}

fn dialog_object_picker(
    ui: &mut Ui,
    id_salt: &str,
    width: f32,
    selected: &mut Option<String>,
    text_objects: &[(String, String)],
) -> egui::Response {
    let current = dialog_choice_label(selected, text_objects);
    crate::widgets::styled_combo(ui, id_salt, width)
        .selected_text(current)
        .show_ui(ui, |ui| {
            ui.selectable_value(selected, None, crate::tl!("None"));
            for (id, label) in text_objects {
                ui.selectable_value(selected, Some(id.clone()), label.as_str());
            }
        })
        .response
}

fn parse_duration_seconds_ms(text: &str) -> Option<u32> {
    let secs: f64 = text.trim().parse().ok()?;
    if !secs.is_finite() || !(0.1..=86_400.0).contains(&secs) {
        return None;
    }
    Some((secs * 1000.0).round() as u32)
}

fn multi_checkbox(
    ui: &mut Ui,
    value: &mut bool,
    mixed: &mut bool,
    changed: &mut bool,
    label: &str,
) -> egui::Response {
    let mut checked = if *mixed { false } else { *value };
    let resp = crate::widgets::checkbox_indeterminate(ui, &mut checked, label, *mixed);
    if resp.clicked() {
        if *mixed {
            *mixed = false;
            *value = true;
        } else {
            *value = checked;
        }
        *changed = true;
    }
    resp
}

/// Render the Layer Settings modal window.
pub fn show_layer_settings_window(editor: &mut crate::Editor, ctx: &egui::Context) {
    if !editor.ui.layer_settings.is_open() {
        return;
    }

    let mut state = editor.ui.layer_settings.clone();
    let target = state.open.clone();
    let Some(target) = target else {
        return;
    };

    // A slide change, undo/redo or any other edit while open closes the window,
    // as does losing the layer. Nothing here can panic on a vanished layer.
    if editor.selection.slide != target.slide || state.opened_revision != editor.session.revision {
        state.close();
        editor.ui.layer_settings = state;
        return;
    }

    let is_multi = target.layers.len() > 1;
    let Some(slide) = editor.session.course.slide(&target.slide) else {
        state.close();
        editor.ui.layer_settings = state;
        return;
    };
    let text_objects = if is_multi {
        if !target.layers.iter().all(|id| slide.layer(id).is_some()) {
            state.close();
            editor.ui.layer_settings = state;
            return;
        }
        Vec::new()
    } else {
        let Some(layer) = slide.layer(&target.layer) else {
            state.close();
            editor.ui.layer_settings = state;
            return;
        };
        dialog_text_objects(layer)
    };

    let title = if is_multi {
        craft_i18n::fmt(
            crate::tl!("Layer settings ({n} layers)"),
            &[("n", &target.layers.len().to_string())],
        )
    } else {
        craft_i18n::fmt(
            crate::tl!("Layer settings: {name}"),
            &[("name", &state.original_name)],
        )
    };
    let mut open = true;
    let mut close = false;
    let mut commit = false;

    Dialog::new(title, egui::Id::unique(("coursecraft_dialog", "Layer settings")))
        .width(360.0)
        .open(&mut open)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
            let form = crate::dialog::Form::new(
                ui,
                &[
                    crate::tl!("Name"),
                    crate::tl!("Duration"),
                    crate::tl!("Show as"),
                    crate::tl!("Dialog title"),
                    crate::tl!("Dialog description"),
                    crate::tl!("Allow seeking"),
                    crate::tl!("When revisiting"),
                ],
            );
            form.row(ui, crate::tl!("Name"), |ui, width| {
                if is_multi {
                    let mut empty_name = String::new();
                    let name = crate::widgets::text_field_enabled(
                        ui,
                        false,
                        TextEdit::singleline(&mut empty_name)
                            .align(egui::Align2::LEFT_CENTER)
                            .desired_width(width)
                            .hint_text(crate::tl!("Multiple layers")),
                        crate::tl!("Select one layer to rename it"),
                    );
                    state.name_rect = Some(name.rect);
                } else {
                    let name = crate::widgets::text_field(ui, TextEdit::singleline(&mut state.name).align(egui::Align2::LEFT_CENTER).desired_width(width));
                    state.name_rect = Some(name.rect);
                }
            });

            form.row(ui, crate::tl!("Duration"), |ui, width| {
                if is_multi {
                    let duration = crate::widgets::text_field(ui, TextEdit::singleline(&mut state.multi_duration_text).align(egui::Align2::LEFT_CENTER)
                            .desired_width(width)
                            .hint_text(crate::tl!("Mixed")));
                    state.duration_rect = Some(duration.rect);
                    if duration.changed() {
                        state.multi_duration_mixed = false;
                        if let Some(ms) = parse_duration_seconds_ms(&state.multi_duration_text) {
                            state.duration_ms = ms;
                            state.multi_duration_changed = true;
                        } else if state.multi_duration_text.trim().is_empty() {
                            state.multi_duration_changed = false;
                        }
                    }
                } else {
                    let duration = crate::properties::duration_ms_drag(
                        ui,
                        &mut state.duration_ms,
                        100..=86_400_000,
                        0.1,
                    );
                    state.duration_rect = Some(duration.rect);
                }
            });

            form.row(ui, crate::tl!("Show as"), |ui, width| {
                let selected_text = if is_multi && state.mixed_presentation {
                    crate::tl!("Mixed")
                } else {
                    presentation_label(state.presentation)
                };
                let mut picked = false;
                let combo = crate::widgets::styled_combo(ui, "layer_presentation", width)
                    .selected_text(selected_text)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_value(
                                &mut state.presentation,
                                LayerPresentation::Standard,
                                crate::tl!("Standard layer"),
                            )
                            .clicked()
                        {
                            picked = true;
                        }
                        if ui
                            .selectable_value(
                                &mut state.presentation,
                                LayerPresentation::Dialog,
                                crate::tl!("Dialog"),
                            )
                            .clicked()
                        {
                            picked = true;
                        }
                    });
                if is_multi && picked {
                    state.mixed_presentation = false;
                    state.changed_presentation = true;
                }
                state.show_as_rect = Some(combo.response.rect);
            });

            let is_dialog = (!is_multi || !state.mixed_presentation)
                && state.presentation == LayerPresentation::Dialog;
            let dialog_pickers_enabled = !is_multi && is_dialog;
            let dialog_disabled_tip = if is_multi {
                crate::tl!("Select one layer to set dialog title and description")
            } else {
                crate::tl!("Choose Dialog to set the title and description")
            };
            ui.add_enabled_ui(dialog_pickers_enabled, |ui| {
                form.row(ui, crate::tl!("Dialog title"), |ui, width| {
                    let picker = dialog_object_picker(
                        ui,
                        "layer_dialog_label",
                        width,
                        &mut state.dialog_label,
                        &text_objects,
                    );
                    state.dialog_title_rect = Some(picker.rect);
                });
                form.row(ui, crate::tl!("Dialog description"), |ui, width| {
                    let picker = dialog_object_picker(
                        ui,
                        "layer_dialog_description",
                        width,
                        &mut state.dialog_description,
                        &text_objects,
                    );
                    state.dialog_description_rect = Some(picker.rect);
                });
            })
            .response
            .on_disabled_hover_text(dialog_disabled_tip);

            ui.add_space(6.0);
            ui.separator();
            ui.label(
                RichText::new(crate::tl!("While this layer shows"))
                    .strong()
                    .color(coursecraft_render::palette(ui.ctx()).text_secondary),
            );
            let hide = if is_multi {
                multi_checkbox(
                    ui,
                    &mut state.hide_other_layers,
                    &mut state.mixed_hide_other_layers,
                    &mut state.changed_hide_other_layers,
                    crate::tl!("Hide other layers"),
                )
            } else {
                crate::widgets::checkbox(ui, &mut state.hide_other_layers, crate::tl!("Hide other layers"))
            };
            state.hide_other_rect = Some(hide.rect);
            let hide_base = if is_multi {
                multi_checkbox(
                    ui,
                    &mut state.hide_base_objects,
                    &mut state.mixed_hide_base_objects,
                    &mut state.changed_hide_base_objects,
                    crate::tl!("Hide objects on the base layer"),
                )
            } else {
                crate::widgets::checkbox(ui,
                    &mut state.hide_base_objects,
                    crate::tl!("Hide objects on the base layer"),
                )
            };
            state.hide_base_rect = Some(hide_base.rect);
            if is_dialog {
                let mut implied = true;
                let pause = crate::widgets::checkbox_enabled(
                    ui,
                    false,
                    &mut implied,
                    crate::tl!("Pause the base timeline"),
                    crate::tl!("Always on for a dialog layer"),
                );
                state.pause_base_rect = Some(pause.rect);
                let prevent = crate::widgets::checkbox_enabled(
                    ui,
                    false,
                    &mut implied,
                    crate::tl!("Block clicks on the base layer"),
                    crate::tl!("Always on for a dialog layer"),
                );
                state.prevent_clicks_rect = Some(prevent.rect);
            } else if is_multi {
                let pause = multi_checkbox(
                    ui,
                    &mut state.pause_base_timeline,
                    &mut state.mixed_pause_base_timeline,
                    &mut state.changed_pause_base_timeline,
                    crate::tl!("Pause the base timeline"),
                );
                state.pause_base_rect = Some(pause.rect);
                let prevent = multi_checkbox(
                    ui,
                    &mut state.prevent_base_clicks,
                    &mut state.mixed_prevent_base_clicks,
                    &mut state.changed_prevent_base_clicks,
                    crate::tl!("Block clicks on the base layer"),
                );
                state.prevent_clicks_rect = Some(prevent.rect);
            } else {
                let pause = crate::widgets::checkbox(ui,
                    &mut state.pause_base_timeline,
                    crate::tl!("Pause the base timeline"),
                );
                state.pause_base_rect = Some(pause.rect);
                let prevent = crate::widgets::checkbox(ui,
                    &mut state.prevent_base_clicks,
                    crate::tl!("Block clicks on the base layer"),
                );
                state.prevent_clicks_rect = Some(prevent.rect);
            }

            ui.add_space(6.0);
            ui.separator();
            ui.label(
                RichText::new(crate::tl!("When its timeline ends"))
                    .strong()
                    .color(coursecraft_render::palette(ui.ctx()).text_secondary),
            );
            let ends = if is_multi {
                multi_checkbox(
                    ui,
                    &mut state.hide_when_timeline_ends,
                    &mut state.mixed_hide_when_timeline_ends,
                    &mut state.changed_hide_when_timeline_ends,
                    crate::tl!("Hide this layer"),
                )
            } else {
                crate::widgets::checkbox(ui, &mut state.hide_when_timeline_ends, crate::tl!("Hide this layer"))
            };
            state.hide_when_ends_rect = Some(ends.rect);

            ui.add_space(6.0);
            ui.separator();
            ui.label(
                RichText::new(crate::tl!("Learner seeking"))
                    .strong()
                    .color(coursecraft_render::palette(ui.ctx()).text_secondary),
            );
            form.row(ui, crate::tl!("Allow seeking"), |ui, width| {
                let selected_text = if is_multi && state.mixed_allow_seek {
                    crate::tl!("Mixed")
                } else {
                    seek_label(state.allow_seek)
                };
                let mut picked = false;
                let combo = crate::widgets::styled_combo(ui, "layer_allow_seek", width)
                    .selected_text(selected_text)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_value(
                                &mut state.allow_seek,
                                SeekMode::Auto,
                                crate::tl!("Automatic"),
                            )
                            .clicked()
                        {
                            picked = true;
                        }
                        if ui
                            .selectable_value(
                                &mut state.allow_seek,
                                SeekMode::Yes,
                                crate::tl!("Yes"),
                            )
                            .clicked()
                        {
                            picked = true;
                        }
                        if ui
                            .selectable_value(
                                &mut state.allow_seek,
                                SeekMode::No,
                                crate::tl!("No"),
                            )
                            .clicked()
                        {
                            picked = true;
                        }
                    });
                if is_multi && picked {
                    state.mixed_allow_seek = false;
                    state.changed_allow_seek = true;
                }
                state.allow_seek_rect = Some(combo.response.rect);
                combo.response.on_hover_text(
                    crate::tl!("Automatic means the seekbar controls this layer only if it pauses the base timeline."),
                );
            });

            ui.add_space(6.0);
            ui.separator();
            ui.label(
                RichText::new(crate::tl!("When shown again"))
                    .strong()
                    .color(coursecraft_render::palette(ui.ctx()).text_secondary),
            );
            form.row(ui, crate::tl!("When revisiting"), |ui, width| {
                let selected_text = if is_multi && state.mixed_revisit {
                    crate::tl!("Mixed")
                } else {
                    revisit_label(state.revisit)
                };
                let mut picked = false;
                let combo = crate::widgets::styled_combo(ui, "layer_revisit", width)
                    .selected_text(selected_text)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_value(
                                &mut state.revisit,
                                RevisitMode::Auto,
                                crate::tl!("Automatic"),
                            )
                            .clicked()
                        {
                            picked = true;
                        }
                        if ui
                            .selectable_value(
                                &mut state.revisit,
                                RevisitMode::Reset,
                                crate::tl!("Start over"),
                            )
                            .clicked()
                        {
                            picked = true;
                        }
                        if ui
                            .selectable_value(
                                &mut state.revisit,
                                RevisitMode::Resume,
                                crate::tl!("Resume where it left off"),
                            )
                            .clicked()
                        {
                            picked = true;
                        }
                    });
                if is_multi && picked {
                    state.mixed_revisit = false;
                    state.changed_revisit = true;
                }
                state.revisit_rect = Some(combo.response.rect);
            });

            });
            dialog.footer(|ui| {
            ui.add_space(coursecraft_render::SPACE_SM);
            ui.horizontal(|ui| {
                let cancel = ui.button(crate::tl!("Cancel"));
                state.cancel_rect = Some(cancel.rect);
                if cancel.clicked() {
                    close = true;
                }
                let ok_enabled = if is_multi {
                    state.multi_duration_text.trim().is_empty()
                        || parse_duration_seconds_ms(&state.multi_duration_text).is_some()
                } else {
                    !state.name.trim().is_empty()
                };
                let disabled_tip = if is_multi {
                    crate::tl!("Enter a duration from 0.1 to 86400 seconds")
                } else {
                    crate::tl!("Enter a layer name")
                };
                let ok =
                    crate::primary_button_enabled(ui, crate::tl!("OK"), ok_enabled, disabled_tip);
                state.ok_rect = Some(ok.rect);
                if ok.clicked() {
                    commit = true;
                }
            });
            });
        });

    if !open {
        close = true;
    }

    if commit {
        if is_multi {
            commit_multi_layer_settings(editor, &target, &state);
        } else {
            commit_single_layer_settings(editor, &target, &state);
        }
        close = true;
    }

    if close {
        state.close();
    }
    editor.ui.layer_settings = state;
}

fn commit_multi_layer_settings(
    editor: &mut crate::Editor,
    target: &LayerSettingsTarget,
    state: &LayerSettingsState,
) {
    let mut changes = Map::new();
    if state.multi_duration_changed {
        changes.insert("duration_ms".to_owned(), Json::from(state.duration_ms));
    }
    if state.changed_hide_other_layers {
        changes.insert(
            "hide_other_layers".to_owned(),
            Json::Bool(state.hide_other_layers),
        );
    }
    if state.changed_pause_base_timeline {
        changes.insert(
            "pause_base_timeline".to_owned(),
            Json::Bool(state.pause_base_timeline),
        );
    }
    if state.changed_prevent_base_clicks {
        changes.insert(
            "prevent_base_clicks".to_owned(),
            Json::Bool(state.prevent_base_clicks),
        );
    }
    if state.changed_hide_base_objects {
        changes.insert(
            "hide_base_objects".to_owned(),
            Json::Bool(state.hide_base_objects),
        );
    }
    if state.changed_hide_when_timeline_ends {
        changes.insert(
            "hide_when_timeline_ends".to_owned(),
            Json::Bool(state.hide_when_timeline_ends),
        );
    }
    if state.changed_allow_seek {
        changes.insert(
            "allow_seek".to_owned(),
            Json::String(seek_value(state.allow_seek).to_owned()),
        );
    }
    if state.changed_revisit {
        changes.insert(
            "revisit".to_owned(),
            Json::String(revisit_value(state.revisit).to_owned()),
        );
    }
    if state.changed_presentation {
        changes.insert(
            "presentation".to_owned(),
            Json::String(
                if state.presentation == LayerPresentation::Dialog {
                    "dialog"
                } else {
                    "standard"
                }
                .to_owned(),
            ),
        );
    }
    if !changes.is_empty() {
        let steps: Vec<(String, Json)> = target
            .layers
            .iter()
            .map(|layer_id| {
                let mut step = changes.clone();
                step.insert("slide".to_owned(), Json::String(target.slide.clone()));
                step.insert("layer".to_owned(), Json::String(layer_id.clone()));
                ("layer.update".to_owned(), Json::Object(step))
            })
            .collect();
        editor.run_batch(&steps);
    }
}

fn commit_single_layer_settings(
    editor: &mut crate::Editor,
    target: &LayerSettingsTarget,
    state: &LayerSettingsState,
) {
    let name = state.name.trim().to_owned();
    let mut changes = Map::new();
    if name != state.original_name {
        changes.insert("name".to_owned(), Json::String(name));
    }
    if state.duration_ms != state.original_duration_ms {
        changes.insert("duration_ms".to_owned(), Json::from(state.duration_ms));
    }
    if state.hide_other_layers != state.original_hide_other_layers {
        changes.insert(
            "hide_other_layers".to_owned(),
            Json::Bool(state.hide_other_layers),
        );
    }
    if state.pause_base_timeline != state.original_pause_base_timeline {
        changes.insert(
            "pause_base_timeline".to_owned(),
            Json::Bool(state.pause_base_timeline),
        );
    }
    if state.prevent_base_clicks != state.original_prevent_base_clicks {
        changes.insert(
            "prevent_base_clicks".to_owned(),
            Json::Bool(state.prevent_base_clicks),
        );
    }
    if state.hide_base_objects != state.original_hide_base_objects {
        changes.insert(
            "hide_base_objects".to_owned(),
            Json::Bool(state.hide_base_objects),
        );
    }
    if state.hide_when_timeline_ends != state.original_hide_when_timeline_ends {
        changes.insert(
            "hide_when_timeline_ends".to_owned(),
            Json::Bool(state.hide_when_timeline_ends),
        );
    }
    if state.allow_seek != state.original_allow_seek {
        changes.insert(
            "allow_seek".to_owned(),
            Json::String(seek_value(state.allow_seek).to_owned()),
        );
    }
    if state.revisit != state.original_revisit {
        changes.insert(
            "revisit".to_owned(),
            Json::String(revisit_value(state.revisit).to_owned()),
        );
    }
    if state.presentation != state.original_presentation {
        changes.insert(
            "presentation".to_owned(),
            Json::String(
                if state.presentation == LayerPresentation::Dialog {
                    "dialog"
                } else {
                    "standard"
                }
                .to_owned(),
            ),
        );
    }
    if state.dialog_label != state.original_dialog_label {
        changes.insert(
            "dialog_label".to_owned(),
            state.dialog_label.clone().map_or(Json::Null, Json::String),
        );
    }
    if state.dialog_description != state.original_dialog_description {
        changes.insert(
            "dialog_description".to_owned(),
            state
                .dialog_description
                .clone()
                .map_or(Json::Null, Json::String),
        );
    }
    if !changes.is_empty() {
        changes.insert("slide".to_owned(), Json::String(target.slide.clone()));
        changes.insert("layer".to_owned(), Json::String(target.layer.clone()));
        editor.run("layer.update", Json::Object(changes));
    }
}

/// Handle focused Copy/Paste keys while the Slide Layers panel owns focus.
pub(crate) fn handle_focused_keys(editor: &mut Editor, ui: &mut Ui) {
    if !editor.layers_visible() {
        editor.ui.layers.panel_focused = false;
        return;
    }
    if !editor.ui.layers.panel_focused
        || editor.ui.layers.rename.is_some()
        || editor.edit_keys_blocked()
        || editor.is_cropping()
        || editor.ui.inline_edit.is_some()
        || editor.preview.is_some()
        || ui.ctx().egui_wants_keyboard_input()
    {
        return;
    }
    editor.ui.layers.sync(
        &editor.session.course,
        &editor.selection,
        editor.session.revision,
    );
    let slide_id = editor.selection.slide.clone();
    if editor.session.course.slide(&slide_id).is_none() {
        return;
    }
    let selected_ids = editor
        .session
        .course
        .slide(&slide_id)
        .map(|slide| {
            editor
                .ui
                .layers
                .selected_layer_ids_in_authored_order(slide, editor.selection.layer.as_deref())
        })
        .unwrap_or_default();
    let can_copy = !selected_ids.is_empty();
    let can_paste = !editor.ui.layers.copied_layers.is_empty();
    let mut copied_event = false;
    let mut paste_event = false;
    ui.input_mut(|i| {
        i.events.retain(|event| match event {
            egui::Event::Copy if can_copy => {
                copied_event = true;
                false
            }
            egui::Event::Paste(_) if can_paste => {
                paste_event = true;
                false
            }
            _ => true,
        });
    });
    if copied_event && !selected_ids.is_empty() {
        crate::clipboard::copy_layers(editor, &slide_id, &selected_ids);
    } else if paste_event {
        crate::clipboard::paste_layers(editor, &slide_id);
    }
}
