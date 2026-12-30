//! Course map: the whole course as a map, one column per scene.
//!
//! Read-only for branching (triggers are edited on the slide): lines are
//! computed from the course by [`coursecraft_course::course_map`] and never
//! stored. A quiet arrow leads from a slide to the next one of its scene; jumps
//! show for the selected and the hovered slide, or all of them with "Show all
//! lines" (`course_map_lines`). Clicking selects a
//! slide, double-clicking opens it in the slide editor, dragging reorders
//! through the `slide.move` engine command (undoable), and double-clicking
//! a scene title renames it through `scene.update`. Only thumbnails and
//! arrows near the viewport are drawn, so a 500-slide course stays
//! interactive.

use crate::course_map_lines::{self, MapLine};
use crate::course_map_view as view;
use crate::{Editor, slides::SceneRename};
use coursecraft_course::{Course, CourseMap, MapEdge, MapEdgeKind};
use coursecraft_render::{Highlight, SlideTransform, paint};
use egui::{
    Align2, Color32, CornerRadius, FontId, Id, Key, Modifiers, Rect, ScrollArea, Sense, Stroke,
    StrokeKind, TextEdit, Ui, pos2, vec2,
};
use std::collections::{HashMap, HashSet};

/// Active drag of a slide thumbnail in the Course map.
#[derive(Debug, Clone, PartialEq)]
pub struct MapDrag {
    /// Slide being dragged.
    pub slide_id: String,
    /// Scene it came from and its index there.
    pub source_scene: String,
    pub source_index: usize,
    /// Pointer position at the press, for the click threshold.
    pub start_pointer: egui::Pos2,
    /// True once the pointer moved past the click threshold.
    pub moved: bool,
    /// Insertion scene and index in that scene's current slide list.
    pub target_scene: String,
    pub target_index: usize,
}

/// Transient Course map state: drag, rename and the rects the last frame
/// laid out (test hooks), plus the cached course graph.
#[derive(Debug, Default)]
pub struct CourseMapState {
    pub drag: Option<MapDrag>,
    pub rename: Option<SceneRename>,
    pub slide_rename: Option<SceneRename>,
    pub thumb_rects: Vec<(String, Rect)>,
    pub title_rects: Vec<(String, Rect)>,
    pub scene_header_rects: Vec<(String, Rect)>,
    pub rename_edit_rect: Option<Rect>,
    pub slide_rename_edit_rect: Option<Rect>,
    /// Slide ID whose thumbnail and inline rename editor should be scrolled into view.
    pub pending_scroll_to_slide: Option<String>,
    /// Cached graph (ids, titles, edges); recomputed only when the course
    /// revision changes, so the map is not rebuilt every frame.
    pub cached_map: Option<CourseMap>,
    /// Course revision the cached map was built from (`u64::MAX` = never).
    pub cached_revision: u64,
    /// A text field had keyboard focus on the previous map-keys call.
    pub keyboard_was_focused: bool,
    /// Zoom, collapsed scenes and lines (editor state, not saved in the course).
    pub view: MapView,
}

/// How the Course Map is shown: kept while the course is open, never written to `course.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct MapView {
    /// 1.0 is the size the layout constants give; see `course_map_view::clamp_zoom`.
    pub zoom: f32,
    /// Scenes shown as one card with their first slide and slide count.
    pub collapsed: std::collections::BTreeSet<String>,
    /// Draw the jumps of every slide, not only of the selected and the hovered one.
    pub show_all_lines: bool,
    /// The window size the zoom was last fitted to, and the zoom that gave: a new size fits
    /// again until the author picks a zoom.
    pub fitted: Option<(egui::Vec2, f32)>,
    /// Size of the scroll area as last laid out, for Fit.
    pub view_size: egui::Vec2,
    /// Last scroll offset of the Course Map scroll area.
    pub scroll_offset: egui::Vec2,
    /// Last visible viewport rect of the Course Map scroll area (test hook).
    pub viewport_rect: Rect,
    /// Slides with a way to the next slide of their scene, rebuilt with the cached map.
    pub steps: HashSet<String>,
    /// Scene cards and collapse arrows from the last frame (test hooks).
    pub card_rects: Vec<(String, Rect)>,
    pub arrow_rects: Vec<(String, Rect)>,
    /// The "add slide" buttons from the last frame, by scene (test hook).
    pub add_rects: Vec<(String, Rect)>,
    /// Lines drawn last frame, as `(from slide, to slide, in focus)` (test hook).
    pub drawn_lines: Vec<(String, String, bool)>,
}

impl Default for MapView {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            collapsed: std::collections::BTreeSet::new(),
            show_all_lines: false,
            fitted: None,
            view_size: egui::Vec2::ZERO,
            scroll_offset: egui::Vec2::ZERO,
            viewport_rect: Rect::NOTHING,
            steps: HashSet::new(),
            card_rects: Vec::new(),
            arrow_rects: Vec::new(),
            add_rects: Vec::new(),
            drawn_lines: Vec::new(),
        }
    }
}

pub const MAP_COL_W: f32 = 204.0;
pub const MAP_THUMB_W: f32 = 176.0;
pub const MAP_THUMB_H: f32 = 99.0;
pub const MAP_TITLE_H: f32 = 18.0;
pub const MAP_ROW_H: f32 = 133.0;
/// Two lines of text, the scene's name and its slide count: the same height at every zoom.
pub const MAP_HEADER_H: f32 = 40.0;
/// Between two columns. The cards take 4 at each side, the lines run in the rest.
pub const MAP_COL_GAP: f32 = 36.0;
pub const MAP_PAD: f32 = 24.0;
/// Room at the end of a slide's title row for the arrow to the next slide.
const STEP_ARROW_W: f32 = 16.0;
/// Text size of a slide's title, the same at every zoom.
const TITLE_SIZE: f32 = 12.0;

/// Colour for an edge kind, from the design tokens.
fn edge_color(p: coursecraft_render::Palette, kind: MapEdgeKind) -> Color32 {
    match kind {
        MapEdgeKind::Jump => p.accent,
        MapEdgeKind::Lightbox => p.success,
        MapEdgeKind::Link => p.warning,
        MapEdgeKind::Next => p.text_tertiary,
    }
}

/// The stroke in front of a word of the legend.
fn legend_sample(ui: &mut Ui, color: Color32, dashed: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 2.0), Sense::hover());
    let ends = [rect.left_center(), rect.right_center()];
    let stroke = Stroke::new(2.0, color);
    if dashed {
        ui.painter()
            .extend(egui::Shape::dashed_line(&ends, stroke, 4.0, 3.0));
    } else {
        ui.painter().line_segment(ends, stroke);
    }
}

/// Render the Course map in the central area.
pub fn show_course_map(editor: &mut Editor, ui: &mut Ui) {
    // The map shows play slides only: in Master View it must not draw or
    // handle clicks (they would select a play slide under the masters),
    // and entering Master View leaves the Course map.
    if editor.ui.master_view {
        editor.ui.story_view = false;
        return;
    }
    // Cached graph: ids, titles and edges only (never the whole course).
    // Recomputed only when the course revision changes, not every frame; the steps inside the
    // scenes are derived in the same step.
    let revision = editor.session.revision;
    let stale = match &editor.ui.course_map.cached_map {
        Some(_) => editor.ui.course_map.cached_revision != revision,
        None => true,
    };
    if stale {
        let fresh = coursecraft_course::course_map(&editor.session.course);
        editor.ui.course_map.view.steps = course_map_lines::steps_in_scene(&fresh);
        editor.ui.course_map.cached_map = Some(fresh);
        editor.ui.course_map.cached_revision = revision;
    }
    let map = editor
        .ui
        .course_map
        .cached_map
        .take()
        .unwrap_or_else(|| coursecraft_course::course_map(&editor.session.course));
    // A scene that no longer exists leaves the collapsed set.
    editor
        .ui
        .course_map
        .view
        .collapsed
        .retain(|id| map.scenes.iter().any(|scene| scene.id == *id));
    let selected = editor.selection.slide.clone();
    show_map_toolbar(editor, ui, &map);

    // Ctrl/⌘ + wheel and pinch zoom while the pointer is over the map.
    let area = ui.available_rect_before_wrap();
    fit_to_window(editor, &map, area.size());
    let zoom_delta = ui.input(|i| i.zoom_delta());
    if (zoom_delta - 1.0).abs() > 0.0001
        && ui.rect_contains_pointer(area)
        && editor.ui.course_map.drag.is_none()
    {
        let v = &mut editor.ui.course_map.view;
        v.zoom = view::zoom_by(v.zoom, zoom_delta);
    }
    let z = view::clamp_zoom(editor.ui.course_map.view.zoom);
    editor.ui.course_map.view.zoom = z;
    let sc = |v: f32| v * z;
    let collapsed_set = editor.ui.course_map.view.collapsed.clone();
    let renaming_slide_id = editor
        .ui
        .course_map
        .slide_rename
        .as_ref()
        .map(|rename| rename.scene.clone());

    let mut scroll_area = ScrollArea::both()
        .id_salt("course_map_scroll")
        .auto_shrink([false, false]);
    let mut fallback_scroll_slide: Option<String> = None;
    if let Some(target_id) = editor.ui.course_map.pending_scroll_to_slide.take()
        && renaming_slide_id.as_deref() == Some(target_id.as_str())
    {
        let view_size = editor.ui.course_map.view.view_size;
        if view_size.x.is_finite()
            && view_size.y.is_finite()
            && view_size.x > 0.0
            && view_size.y > 0.0
            && let Some((target_rect, total_size)) = slide_content_target_rect(
                &map,
                &collapsed_set,
                z,
                renaming_slide_id.as_deref(),
                &target_id,
            )
        {
            let current_offset = editor.ui.course_map.view.scroll_offset;
            let visible = Rect::from_min_size(current_offset.to_pos2(), view_size);
            if !visible.contains_rect(target_rect) {
                let max_x = (total_size.x - view_size.x).max(0.0);
                let max_y = (total_size.y - view_size.y).max(0.0);
                if max_x.is_finite() && max_y.is_finite() {
                    let desired = vec2(
                        (target_rect.center().x - view_size.x * 0.5).clamp(0.0, max_x),
                        (target_rect.center().y - view_size.y * 0.5).clamp(0.0, max_y),
                    );
                    if desired.x.is_finite() && desired.y.is_finite() {
                        scroll_area = scroll_area.scroll_offset(desired);
                    }
                }
            }
        }
        fallback_scroll_slide = Some(target_id);
    }

    editor.ui.course_map.rename_edit_rect = None;
    let out = scroll_area.show(ui, |ui| {
        let p = coursecraft_render::palette(ui.ctx());
        if map.scenes.is_empty() {
            editor.ui.course_map.thumb_rects.clear();
            editor.ui.course_map.title_rects.clear();
            editor.ui.course_map.slide_rename_edit_rect = None;
            editor.ui.course_map.scene_header_rects.clear();
            editor.ui.course_map.view.card_rects.clear();
            editor.ui.course_map.view.arrow_rects.clear();
            editor.ui.course_map.view.add_rects.clear();
            editor.ui.course_map.view.drawn_lines.clear();
            ui.centered_and_justified(|ui| {
                ui.label(
                    coursecraft_render::body(crate::tl!("No scenes yet.")).color(p.text_secondary),
                );
            });
            return;
        }
        editor.ui.course_map.title_rects.clear();
        editor.ui.course_map.slide_rename_edit_rect = None;
        let total = view::content_size(&map, &collapsed_set, z);
        // A map narrower than the window sits in its middle.
        let space = ui.available_rect_before_wrap();
        let spare = ((space.width() - total.x) * 0.5).max(0.0).floor();
        let origin = space.translate(vec2(spare, 0.0));
        let clip = ui.clip_rect();
        // The right-click menu sits under the cards, so a card keeps its own clicks.
        let background = ui.interact(clip, ui.scope_id().with("map_background"), Sense::click());
        background.context_menu(|ui| show_map_menu(editor, ui, &map));
        let mut rects: HashMap<String, (usize, Rect)> = HashMap::new();
        let mut rows: Vec<(String, String, usize, Rect)> = Vec::new();
        let mut headers: Vec<(String, Rect)> = Vec::new();
        let mut arrows: Vec<(String, Rect)> = Vec::new();
        let mut adds: Vec<(String, Rect)> = Vec::new();
        // Each column starts at the top; the scroll height is the
        // tallest column, not the staircase of stacked columns.
        let top = origin.min.y + sc(MAP_PAD);
        let cards: Vec<Rect> = map
            .scenes
            .iter()
            .enumerate()
            .map(|(scene_idx, scene)| {
                let col_x =
                    origin.min.x + sc(MAP_PAD) + scene_idx as f32 * sc(MAP_COL_W + MAP_COL_GAP);
                let height = scene_column_height(
                    scene,
                    collapsed_set.contains(&scene.id),
                    z,
                    renaming_slide_id.as_deref(),
                );
                Rect::from_min_size(
                    pos2(col_x - sc(4.0), top - sc(4.0)),
                    vec2(sc(MAP_COL_W + 8.0), height - sc(6.0)),
                )
            })
            .collect();
        editor.ui.course_map.view.card_rects = map
            .scenes
            .iter()
            .zip(&cards)
            .map(|(scene, rect)| (scene.id.clone(), *rect))
            .collect();

        let hovered_scene = ui
            .input(|i| i.pointer.hover_pos())
            .and_then(|pos| cards.iter().position(|card| card.contains(pos)));

        let mut tallest = top;
        for (scene_idx, scene) in map.scenes.iter().enumerate() {
            let collapsed = collapsed_set.contains(&scene.id);
            let card = cards.get(scene_idx).copied().unwrap_or(Rect::NOTHING);
            let col_x = card.min.x + sc(4.0);
            tallest = tallest.max(card.max.y + sc(10.0));
            if clip.intersects(card.expand(2.0)) {
                paint_scene_card(ui, card, hovered_scene == Some(scene_idx));
            }
            let mut y = top;
            let header_rect =
                Rect::from_min_size(pos2(col_x, y), vec2(sc(MAP_COL_W), MAP_HEADER_H));
            let side = 24.0;
            let arrow_rect = Rect::from_min_size(
                pos2(header_rect.min.x, header_rect.center().y - side * 0.5),
                vec2(side, side),
            );
            let title_rect =
                Rect::from_min_max(pos2(arrow_rect.max.x, header_rect.min.y), header_rect.max);
            headers.push((scene.id.clone(), header_rect));
            arrows.push((scene.id.clone(), arrow_rect));
            if clip.intersects(header_rect.expand(2.0)) {
                show_scene_arrow(editor, ui, &scene.id, arrow_rect, collapsed);
                show_scene_header(
                    editor,
                    ui,
                    &scene.id,
                    &scene.title,
                    scene.slides.len(),
                    title_rect,
                );
            }
            y += MAP_HEADER_H + sc(8.0);
            if collapsed {
                // One thumbnail, the first slide.
                if let Some(first) = scene.slides.first() {
                    let thumb_rect = Rect::from_min_size(
                        pos2(col_x + sc((MAP_COL_W - MAP_THUMB_W) * 0.5), y),
                        vec2(sc(MAP_THUMB_W), sc(MAP_THUMB_H)),
                    );
                    for slide in &scene.slides {
                        rects.insert(slide.id.clone(), (scene_idx, thumb_rect));
                    }
                    let renaming_first = editor
                        .ui
                        .course_map
                        .slide_rename
                        .as_ref()
                        .is_some_and(|rename| rename.scene == first.id);
                    let cull_rect = slide_cull_rect(thumb_rect, z, false, renaming_first);
                    if fallback_scroll_slide.as_deref() == Some(first.id.as_str())
                        && !clip.contains_rect(cull_rect)
                    {
                        ui.scroll_to_rect(cull_rect.expand(12.0), Some(egui::Align::Center));
                        ui.ctx().request_repaint();
                    }
                    if clip.intersects(cull_rect.expand(2.0)) {
                        show_map_thumbnail(
                            editor,
                            ui,
                            &first.id,
                            thumb_rect,
                            &selected,
                            first.unreachable,
                            (z, false),
                        );
                    }
                } else {
                    paint_empty_note(ui, &clip, col_x, y, z, &p);
                }
                continue;
            }
            if scene.slides.is_empty() {
                paint_empty_note(ui, &clip, col_x, y, z, &p);
                y += EMPTY_NOTE_H;
            }
            let show_title = z >= TITLE_MIN_ZOOM;
            for (slide_idx, slide) in scene.slides.iter().enumerate() {
                let thumb_rect = Rect::from_min_size(
                    pos2(col_x + sc((MAP_COL_W - MAP_THUMB_W) * 0.5), y),
                    vec2(sc(MAP_THUMB_W), sc(MAP_THUMB_H)),
                );
                rects.insert(slide.id.clone(), (scene_idx, thumb_rect));
                rows.push((scene.id.clone(), slide.id.clone(), slide_idx, thumb_rect));
                let renaming_slide = editor
                    .ui
                    .course_map
                    .slide_rename
                    .as_ref()
                    .is_some_and(|rename| rename.scene == slide.id);
                let cull_rect = slide_cull_rect(thumb_rect, z, show_title, renaming_slide);
                if fallback_scroll_slide.as_deref() == Some(slide.id.as_str())
                    && !clip.contains_rect(cull_rect)
                {
                    ui.scroll_to_rect(cull_rect.expand(12.0), Some(egui::Align::Center));
                    ui.ctx().request_repaint();
                }
                if clip.intersects(cull_rect.expand(2.0)) {
                    show_map_thumbnail(
                        editor,
                        ui,
                        &slide.id,
                        thumb_rect,
                        &selected,
                        slide.unreachable,
                        (z, show_title),
                    );
                }
                y += row_step_at_zoom(z, renaming_slide_id.as_deref() == Some(slide.id.as_str()));
            }
            let add_rect = Rect::from_min_size(
                pos2(col_x + sc((MAP_COL_W - MAP_THUMB_W) * 0.5), y + ADD_ROW_GAP),
                vec2(sc(MAP_THUMB_W), ADD_ROW_H - ADD_ROW_GAP),
            );
            if clip.intersects(add_rect) {
                show_add_slide(editor, ui, &scene.id, &scene.title, add_rect);
                adds.push((scene.id.clone(), add_rect));
            }
        }

        let total_w = (total.x + spare).min(total.x.max(space.width()));
        let total_h = (tallest - origin.min.y) + sc(MAP_PAD);
        // Keep the laid-out rects for tests and for keyboard-free checks.
        editor.ui.course_map.thumb_rects = rows
            .iter()
            .map(|(_, id, _, rect)| (id.clone(), *rect))
            .collect();
        editor.ui.course_map.scene_header_rects = headers.clone();
        editor.ui.course_map.view.arrow_rects = arrows;
        editor.ui.course_map.view.add_rects = adds;
        ui.allocate_space(vec2(total_w, total_h));

        // The lines: quiet steps inside the scenes, then the jumps in the gaps between cards.
        let hovered_slide = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|pos| {
                editor.ui.course_map.drag.is_none() && crate::widgets::pointer_reaches(ui, *pos)
            })
            .and_then(|pos| {
                rows.iter()
                    .find(|(_, _, _, rect)| rect.contains(pos) && clip.contains(pos))
                    .map(|(_, id, _, _)| id.clone())
            });
        let mut focus = vec![selected.as_str()];
        focus.extend(hovered_slide.as_deref());
        draw_steps(editor, ui, &rows, &focus, &clip);
        draw_lines(
            editor,
            ui,
            &map,
            MapFrame {
                rects: &rects,
                cards: &cards,
                clip,
                z,
            },
            &focus,
        );

        // Insertion marker while dragging.
        let collapsed_counts: HashMap<String, usize> = map
            .scenes
            .iter()
            .filter(|scene| collapsed_set.contains(&scene.id))
            .map(|scene| (scene.id.clone(), scene.slides.len()))
            .collect();
        handle_map_drag(editor, ui, &rows, &headers, &collapsed_counts, z);
    });
    editor.ui.course_map.view.view_size = out.inner_rect.size();
    editor.ui.course_map.view.viewport_rect = out.inner_rect;
    let clamped_offset = out.state.clamped_offset();
    if clamped_offset.x.is_finite() && clamped_offset.y.is_finite() {
        editor.ui.course_map.view.scroll_offset = clamped_offset;
    }
    crate::content_region::mark_content_region(ui.ctx(), ui.layer_id(), out.inner_rect);
    if editor.ui.course_map.rename_edit_rect.is_none()
        && editor
            .ui
            .course_map
            .rename
            .as_ref()
            .is_some_and(|r| !r.just_entered)
    {
        commit_map_scene_rename(editor);
    }
    // A rename whose editor was culled offscreen this frame ends here
    // (committed like a click away), so it cannot keep the keyboard hostage.
    if editor.ui.course_map.slide_rename_edit_rect.is_none()
        && editor
            .ui
            .course_map
            .slide_rename
            .as_ref()
            .is_some_and(|rename| !rename.just_entered)
    {
        commit_map_slide_rename(editor);
    }
    editor.ui.course_map.cached_map = Some(map);
}

/// Below this zoom the slide titles under the thumbnails are left out (they would overlap).
pub(crate) const TITLE_MIN_ZOOM: f32 = 0.6;
/// Height of the line that says a scene has no slides.
const EMPTY_NOTE_H: f32 = 24.0;
/// The "New slide" row at the end of a scene, with the space above it.
const ADD_ROW_H: f32 = 32.0;
const ADD_ROW_GAP: f32 = 4.0;
/// Minimum hit-target height for a slide title button or inline rename field.
const MAP_TITLE_HIT_H: f32 = 24.0;
/// Minimum vertical space below a thumbnail when titles or an inline rename editor are shown
/// (2 pt top clearance + 24 pt hit target + 2 pt bottom clearance).
const MAP_TITLE_SLOT_H: f32 = 28.0;
/// Minimum zoom when starting inline slide rename so the editor fits cleanly inside its column.
const RENAME_MIN_ZOOM: f32 = 0.75;

struct SlideTitleGeometry {
    hit_rect: Rect,
    paint_rect: Rect,
    edit_rect: Rect,
}

fn slide_title_geometry(thumb_rect: Rect, z: f32) -> SlideTitleGeometry {
    let hit_top_offset = (4.0 * z - (MAP_TITLE_HIT_H - MAP_TITLE_H) * 0.5).max(2.0);
    let hit_rect = Rect::from_min_size(
        pos2(thumb_rect.min.x, thumb_rect.max.y + hit_top_offset),
        vec2(
            (thumb_rect.width() - STEP_ARROW_W).max(MAP_TITLE_HIT_H),
            MAP_TITLE_HIT_H,
        ),
    );
    let paint_rect = Rect::from_center_size(hit_rect.center(), vec2(hit_rect.width(), MAP_TITLE_H));
    let edit_rect = Rect::from_min_size(
        hit_rect.min,
        vec2(thumb_rect.width().max(120.0), MAP_TITLE_HIT_H),
    );
    SlideTitleGeometry {
        hit_rect,
        paint_rect,
        edit_rect,
    }
}

fn slide_cull_rect(thumb_rect: Rect, z: f32, show_title: bool, renaming: bool) -> Rect {
    let geom = slide_title_geometry(thumb_rect, z);
    if renaming {
        thumb_rect.union(geom.edit_rect)
    } else if show_title {
        thumb_rect.union(geom.hit_rect)
    } else {
        thumb_rect
    }
}

fn row_gap_at_zoom(z: f32, force_title_slot: bool) -> f32 {
    let scaled = (MAP_ROW_H - MAP_THUMB_H) * z;
    if force_title_slot || z >= TITLE_MIN_ZOOM {
        scaled.max(MAP_TITLE_SLOT_H)
    } else {
        scaled
    }
}

fn row_step_at_zoom(z: f32, force_title_slot: bool) -> f32 {
    MAP_THUMB_H * z + row_gap_at_zoom(z, force_title_slot)
}

pub(crate) fn scene_column_height(
    scene: &coursecraft_course::MapScene,
    collapsed: bool,
    z: f32,
    renaming_slide: Option<&str>,
) -> f32 {
    let body = if collapsed {
        let renaming_first = scene
            .slides
            .first()
            .is_some_and(|first| renaming_slide == Some(first.id.as_str()));
        let title_h = if renaming_first {
            MAP_TITLE_SLOT_H
        } else {
            0.0
        };
        MAP_THUMB_H * z + title_h
    } else if scene.slides.is_empty() {
        EMPTY_NOTE_H + ADD_ROW_H
    } else {
        let rows: f32 = scene
            .slides
            .iter()
            .map(|slide| row_step_at_zoom(z, renaming_slide == Some(slide.id.as_str())))
            .sum();
        rows + ADD_ROW_H
    };
    MAP_HEADER_H + 8.0 * z + body + 16.0 * z
}

fn slide_content_target_rect(
    map: &CourseMap,
    collapsed: &std::collections::BTreeSet<String>,
    z: f32,
    renaming_slide: Option<&str>,
    target_slide_id: &str,
) -> Option<(Rect, egui::Vec2)> {
    let sc = |v: f32| v * z;
    let top = sc(MAP_PAD);
    let mut found = None;
    let mut tallest = top;
    for (scene_idx, scene) in map.scenes.iter().enumerate() {
        let is_collapsed = collapsed.contains(&scene.id);
        let col_x = sc(MAP_PAD) + scene_idx as f32 * sc(MAP_COL_W + MAP_COL_GAP);
        let col_h = scene_column_height(scene, is_collapsed, z, renaming_slide);
        let card_bottom = (top - sc(4.0)) + (col_h - sc(6.0));
        tallest = tallest.max(card_bottom + sc(10.0));
        let mut y = top + MAP_HEADER_H + sc(8.0);
        if is_collapsed {
            if let Some(first) = scene.slides.first()
                && first.id == target_slide_id
            {
                let thumb_rect = Rect::from_min_size(
                    pos2(col_x + sc((MAP_COL_W - MAP_THUMB_W) * 0.5), y),
                    vec2(sc(MAP_THUMB_W), sc(MAP_THUMB_H)),
                );
                let geom = slide_title_geometry(thumb_rect, z);
                found = Some(thumb_rect.union(geom.edit_rect));
            }
            continue;
        }
        for slide in &scene.slides {
            let thumb_rect = Rect::from_min_size(
                pos2(col_x + sc((MAP_COL_W - MAP_THUMB_W) * 0.5), y),
                vec2(sc(MAP_THUMB_W), sc(MAP_THUMB_H)),
            );
            let is_renaming = renaming_slide == Some(slide.id.as_str());
            if slide.id == target_slide_id {
                let geom = slide_title_geometry(thumb_rect, z);
                found = Some(thumb_rect.union(geom.edit_rect));
            }
            y += row_step_at_zoom(z, is_renaming);
        }
    }
    let total_w = view::content_size(map, collapsed, z).x;
    let total_h = tallest + sc(MAP_PAD);
    found.map(|rect| (rect, vec2(total_w, total_h)))
}

fn paint_empty_note(
    ui: &Ui,
    clip: &Rect,
    col_x: f32,
    y: f32,
    z: f32,
    p: &coursecraft_render::Palette,
) {
    let note_rect = Rect::from_min_size(pos2(col_x, y), vec2(MAP_COL_W * z, EMPTY_NOTE_H));
    if clip.intersects(note_rect) {
        let galley = one_line(
            ui,
            crate::tl!("No slides yet"),
            FontId::proportional(coursecraft_render::SIZE_SMALL),
            p.text_secondary,
            note_rect.width(),
        );
        let at = note_rect.center() - galley.size() * 0.5;
        ui.painter().galley(at, galley, p.text_secondary);
    }
}

/// `text` on one line, cut with "…" at `width`.
fn one_line(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(16.0));
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// The card behind one scene's column.
fn paint_scene_card(ui: &Ui, card: Rect, hovered: bool) {
    let p = coursecraft_render::palette(ui.ctx());
    let radius = CornerRadius::same(coursecraft_render::RADIUS_MD as u8);
    ui.painter().rect_filled(card, radius, p.panel);
    ui.painter().rect_stroke(
        card,
        radius,
        Stroke::new(1.0, if hovered { p.border_strong } else { p.border }),
        StrokeKind::Inside,
    );
}

/// The collapse arrow in front of a scene's title.
fn show_scene_arrow(editor: &mut Editor, ui: &mut Ui, scene_id: &str, rect: Rect, collapsed: bool) {
    let p = coursecraft_render::palette(ui.ctx());
    let resp = ui.interact(
        rect,
        ui.scope_id().with("map_scene_arrow").with(scene_id),
        Sense::click(),
    );
    let label = if collapsed {
        crate::tl!("Expand scene")
    } else {
        crate::tl!("Collapse scene")
    };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let resp = crate::widgets::with_pointer(resp, true).on_hover_text(label);
    if resp.hovered() {
        ui.painter().rect_filled(
            rect.shrink(2.0),
            CornerRadius::same(coursecraft_render::RADIUS_SM as u8),
            p.hover,
        );
    }
    let icon = if collapsed {
        coursecraft_render::Icon::CaretRight
    } else {
        coursecraft_render::Icon::CaretDown
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon.codepoint().to_string(),
        FontId::new(
            coursecraft_render::SIZE_CAPTION,
            egui::FontFamily::Name("phosphor".into()),
        ),
        p.text_secondary,
    );
    if resp.clicked() {
        toggle_scene_collapsed(editor, scene_id);
    }
}

/// Collapse `scene_id`, or expand it when it is collapsed.
pub fn toggle_scene_collapsed(editor: &mut Editor, scene_id: &str) {
    let set = &mut editor.ui.course_map.view.collapsed;
    if !set.remove(scene_id) {
        set.insert(scene_id.to_owned());
    }
}

/// Collapse every scene (`true`) or expand them all.
pub fn set_all_collapsed(editor: &mut Editor, collapsed: bool) {
    let ids: Vec<String> = editor
        .session
        .course
        .scenes
        .iter()
        .map(|scene| scene.id.clone())
        .collect();
    let set = &mut editor.ui.course_map.view.collapsed;
    set.clear();
    if collapsed {
        set.extend(ids);
    }
}

/// Zoom so the whole map is in view.
pub fn fit_map(editor: &mut Editor) {
    let course = coursecraft_course::course_map(&editor.session.course);
    fit_whole(&mut editor.ui.course_map.view, &course);
}

fn fit_whole(v: &mut MapView, map: &CourseMap) {
    v.zoom = view::fit_zoom(
        |zoom| view::content_size(map, &v.collapsed, zoom),
        v.view_size,
    );
    v.fitted = Some((v.view_size, f32::NAN));
}

/// Fit the map to the window when it is first shown, and again when the window changes size,
/// until the author picks a zoom.
fn fit_to_window(editor: &mut Editor, map: &CourseMap, window: egui::Vec2) {
    let renaming = editor.ui.course_map.slide_rename.is_some();
    let v = &mut editor.ui.course_map.view;
    if v.fitted.is_none() && v.zoom != 1.0 {
        // Zoomed before the first look: that is the author's choice too.
        v.fitted = Some((window, f32::NAN));
    }
    let untouched = match v.fitted {
        None => v.zoom == 1.0,
        Some((size, zoom)) => v.zoom == zoom && size != window,
    };
    if !untouched || map.scenes.is_empty() || renaming {
        return;
    }
    let size_at = |zoom| view::content_size(map, &v.collapsed, zoom);
    let whole = view::fit_zoom(size_at, window);
    let wide = view::fit_zoom(size_at, vec2(window.x, f32::MAX));
    v.zoom = view::opening_zoom(whole, wide);
    v.fitted = Some((window, v.zoom));
}

/// The line above the map: what is shown at the left, what the lines mean at the right. The
/// zoom is in the status bar. A map with nothing to choose has no such line.
fn show_map_toolbar(editor: &mut Editor, ui: &mut Ui, map: &CourseMap) {
    let jumps = map.edges.iter().any(|edge| edge.kind != MapEdgeKind::Next);
    let several = map.scenes.len() > 1;
    if !jumps && !several {
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let bar_h = ui.spacing().interact_size.y.max(28.0);
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), bar_h),
        crate::i18n::row_layout(),
        |ui| {
            ui.set_min_height(bar_h);
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(12.0);
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                crate::widgets::checkbox(
                    ui,
                    &mut editor.ui.course_map.view.show_all_lines,
                    crate::tl!("Show all lines"),
                )
                .on_hover_text(crate::tl!(
                    "Off, the map shows the jumps of the selected slide and of the slide under the pointer"
                ));
            });
            if several {
                ui.add_space(16.0);
                let shut = map
                    .scenes
                    .iter()
                    .all(|scene| editor.ui.course_map.view.collapsed.contains(&scene.id));
                let label = if shut {
                    crate::tl!("Expand scenes")
                } else {
                    crate::tl!("Collapse scenes")
                };
                if crate::quiet_button(ui, label, crate::QuietTone::Secondary, true).clicked() {
                    set_all_collapsed(editor, !shut);
                }
            }
            if !jumps {
                return;
            }
            // The legend names only what this course has. It is laid out from the trailing edge,
            // so the last entry and, in each, the word before its sample come first.
            ui.with_layout(crate::i18n::trailing_layout(), |ui| {
                let mut entries: Vec<(Color32, bool, &str)> = [
                    (MapEdgeKind::Jump, crate::tl!("Jump")),
                    (MapEdgeKind::Lightbox, crate::tl!("Lightbox")),
                    (MapEdgeKind::Link, crate::tl!("Link")),
                    (MapEdgeKind::Next, crate::tl!("Next")),
                ]
                .into_iter()
                .filter(|(kind, _)| map.edges.iter().any(|edge| edge.kind == *kind))
                .map(|(kind, label)| (edge_color(p, kind), false, label))
                .collect();
                if map.edges.iter().any(|edge| edge.condition.is_some()) {
                    entries.push((p.text_secondary, true, crate::tl!("Conditional")));
                }
                for (color, dashed, label) in entries.into_iter().rev() {
                    ui.add_space(16.0);
                    ui.label(coursecraft_render::small(label.to_owned()));
                    ui.add_space(6.0);
                    legend_sample(ui, color, dashed);
                }
            });
        },
    );
}

/// The map's right-click menu.
fn show_map_menu(editor: &mut Editor, ui: &mut Ui, map: &CourseMap) {
    if ui.button(crate::tl!("Collapse All")).clicked() {
        set_all_collapsed(editor, true);
        ui.close();
    }
    if ui.button(crate::tl!("Expand All")).clicked() {
        set_all_collapsed(editor, false);
        ui.close();
    }
    ui.separator();
    if ui.button(crate::tl!("Fit in Window")).clicked() {
        let v = &mut editor.ui.course_map.view;
        fit_whole(v, map);
        ui.close();
    }
    if ui.button(crate::tl!("Zoom 100%")).clicked() {
        editor.ui.course_map.view.zoom = 1.0;
        ui.close();
    }
}

/// The button that adds a slide at the end of a scene, under its last slide.
fn show_add_slide(editor: &mut Editor, ui: &mut Ui, scene_id: &str, title: &str, rect: Rect) {
    let resp = ui.interact(
        rect,
        ui.scope_id().with("map_add_slide").with(scene_id),
        Sense::click(),
    );
    let tip = craft_i18n::fmt(crate::tl!("New slide in {scene}"), &[("scene", title)]);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &tip));
    let resp = crate::widgets::with_pointer(resp, true).on_hover_text(&tip);
    let p = coursecraft_render::palette(ui.ctx());
    let radius = CornerRadius::same(coursecraft_render::RADIUS_MD as u8);
    if resp.hovered() {
        ui.painter().rect_filled(rect, radius, p.hover);
    }
    let icon = FontId::new(14.0, egui::FontFamily::Name("phosphor".into()));
    let plus = coursecraft_render::Icon::Plus.codepoint().to_string();
    let plus = one_line(ui, &plus, icon, p.accent_text, rect.width());
    let word = one_line(
        ui,
        crate::tl!("New slide"),
        FontId::proportional(TITLE_SIZE),
        p.accent_text,
        rect.width() - 22.0,
    );
    let gap = 6.0;
    let left = rect.center().x - (plus.size().x + gap + word.size().x) * 0.5;
    let y = |galley: &egui::Galley| rect.center().y - galley.size().y * 0.5;
    let (plus_x, word_x) = if crate::i18n::is_rtl() {
        (left + word.size().x + gap, left)
    } else {
        (left, left + plus.size().x + gap)
    };
    ui.painter()
        .galley(pos2(plus_x, y(&plus)), plus.clone(), p.accent_text);
    // Next to nothing of the word fits on the smallest cards: the sign says it.
    if !word.elided {
        ui.painter()
            .galley(pos2(word_x, y(&word)), word.clone(), p.accent_text);
    }
    crate::widgets::paint_focus_ring(ui, rect, radius, &resp);
    if resp.clicked() {
        let title = crate::toolbar::next_slide_title(&editor.session.course);
        editor.run(
            "slide.add",
            serde_json::json!({ "scene": scene_id, "title": title }),
        );
    }
}

/// A scene title header: double-click renames through `scene.update`.
fn show_scene_header(
    editor: &mut Editor,
    ui: &mut Ui,
    scene_id: &str,
    title: &str,
    slides: usize,
    rect: Rect,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let resp = ui.interact(
        rect,
        ui.scope_id().with("map_scene_header").with(scene_id),
        Sense::click(),
    );
    let scene_label = craft_i18n::fmt(crate::tl!("Scene {title}"), &[("title", title)]);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, scene_label.clone()));
    let resp = crate::widgets::with_pointer(resp, editor.ui.course_map.rename.is_none());
    let mut rename = resp.double_clicked();
    resp.context_menu(|ui| {
        rename |= crate::slides::show_map_scene_menu(editor, ui, scene_id);
    });
    if rename {
        editor.ui.course_map.slide_rename = None;
        editor.ui.course_map.slide_rename_edit_rect = None;
        editor.ui.course_map.pending_scroll_to_slide = None;
        editor.ui.course_map.rename = Some(SceneRename {
            scene: scene_id.to_owned(),
            buffer: title.to_owned(),
            original: title.to_owned(),
            just_entered: true,
        });
    }
    let renaming = editor
        .ui
        .course_map
        .rename
        .as_ref()
        .is_some_and(|rename| rename.scene == scene_id);
    if renaming {
        let field = Rect::from_center_size(rect.center(), vec2(rect.width(), 24.0));
        show_map_rename_editor(editor, ui, field);
    } else {
        let hovered = resp.hovered();
        let pressed = resp.is_pointer_button_down_on();
        let radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
        let painter = ui.painter_at(rect);
        if pressed {
            painter.rect_filled(rect, radius, p.pressed);
        } else if hovered {
            painter.rect_filled(rect, radius, p.hover);
        }
        let name = one_line(
            ui,
            title,
            FontId::new(
                coursecraft_render::SIZE_BODY_STRONG,
                egui::FontFamily::Name("ui-bold".into()),
            ),
            p.text,
            rect.width() - 4.0,
        );
        let count = one_line(
            ui,
            &crate::i18n::trn_count(slides, "{n} slide", "{n} slides"),
            FontId::proportional(coursecraft_render::SIZE_SMALL),
            p.text_secondary,
            rect.width() - 4.0,
        );
        let elided = name.elided;
        let top = rect.center().y - (name.size().y + count.size().y) * 0.5;
        let below = top + name.size().y;
        painter.galley(pos2(rect.min.x + 2.0, top), name, p.text);
        painter.galley(pos2(rect.min.x + 2.0, below), count, p.text_secondary);
        crate::widgets::paint_focus_ring(ui, rect, radius, &resp);
        if elided {
            resp.on_hover_text(title);
        }
    }
}

fn show_map_rename_editor(editor: &mut Editor, ui: &mut Ui, rect: Rect) {
    let Some(rename) = editor.ui.course_map.rename.clone() else {
        return;
    };
    let mut buffer = rename.buffer.clone();
    let edit_id = Id::unique(("map_scene_rename", &rename.scene));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.spacing_mut().item_spacing = egui::Vec2::ZERO;
    let mut output = crate::widgets::text_field_show(
        &mut child,
        TextEdit::singleline(&mut buffer)
            .align(egui::Align2::LEFT_CENTER)
            .id(edit_id)
            .font(FontId::new(
                coursecraft_render::SIZE_BODY_STRONG,
                egui::FontFamily::Name("ui-bold".into()),
            ))
            .desired_width(rect.width())
            .margin(egui::Margin::same(1)),
    );
    crate::languages::hint_main_language(editor, &output.response);
    editor.ui.course_map.rename_edit_rect = ui
        .is_rect_visible(output.response.rect)
        .then_some(output.response.rect);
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
        if let Some(state) = editor.ui.course_map.rename.as_mut() {
            state.just_entered = false;
        }
    }
    if let Some(state) = editor.ui.course_map.rename.as_mut() {
        state.buffer = buffer.clone();
    }
    let enter = ui.input(|i| i.key_pressed(Key::Enter));
    let escaped = ui.input(|i| i.key_pressed(Key::Escape));
    let lost = output.response.lost_focus();
    if escaped {
        editor.ui.course_map.rename = None;
        editor.ui.course_map.rename_edit_rect = None;
    } else if enter || lost {
        commit_map_scene_rename(editor);
    }
}

fn commit_map_scene_rename(editor: &mut Editor) {
    let Some(rename) = editor.ui.course_map.rename.take() else {
        return;
    };
    editor.ui.course_map.rename_edit_rect = None;
    let title = single_line_title(&rename.buffer);
    if !title.is_empty() && title != rename.original {
        editor.run(
            "scene.update",
            serde_json::json!({ "scene": rename.scene, "title": title }),
        );
    }
}

/// Start an inline rename for `slide_id` directly on its Course map thumbnail.
pub(crate) fn start_map_slide_rename(editor: &mut Editor, slide_id: &str) {
    let title = editor
        .session
        .course
        .slide(slide_id)
        .map(|slide| slide.title.clone())
        .unwrap_or_default();
    editor.ui.last_active_area = crate::ActiveArea::Navigator;
    editor.ui.slide_rename = None;
    editor.ui.course_map.rename = None;
    editor.ui.course_map.rename_edit_rect = None;
    if editor.ui.course_map.view.zoom < RENAME_MIN_ZOOM {
        editor.ui.course_map.view.zoom = RENAME_MIN_ZOOM;
    }
    editor.ui.course_map.pending_scroll_to_slide = Some(slide_id.to_owned());
    editor.ui.course_map.slide_rename = Some(SceneRename {
        scene: slide_id.to_owned(),
        buffer: title.clone(),
        original: title,
        just_entered: true,
    });
}

/// A single-line title: pasted newlines become spaces, then trim.
fn single_line_title(buffer: &str) -> String {
    buffer
        .replace("\r\n", " ")
        .replace(['\n', '\r'], " ")
        .trim()
        .to_owned()
}

/// Commit the Course Map slide rename (Enter, click away, or scrolled off).
fn commit_map_slide_rename(editor: &mut Editor) {
    let Some(rename) = editor.ui.course_map.slide_rename.take() else {
        return;
    };
    editor.ui.course_map.slide_rename_edit_rect = None;
    editor.ui.course_map.pending_scroll_to_slide = None;
    let title = single_line_title(&rename.buffer);
    if !title.is_empty() && title != rename.original {
        editor.run(
            "slide.update",
            serde_json::json!({ "slide": rename.scene, "title": title }),
        );
    }
}

fn show_map_slide_rename_editor(editor: &mut Editor, ui: &mut Ui, rect: Rect) {
    let Some(rename) = editor.ui.course_map.slide_rename.clone() else {
        return;
    };
    let mut buffer = rename.buffer.clone();
    let edit_id = Id::unique(("map_slide_rename", &rename.scene));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.spacing_mut().item_spacing = egui::Vec2::ZERO;
    child.spacing_mut().interact_size.y = rect.height();
    let mut output = crate::widgets::text_field_show(
        &mut child,
        TextEdit::singleline(&mut buffer)
            .align(egui::Align2::LEFT_CENTER)
            .id(edit_id)
            .font(FontId::new(
                coursecraft_render::SIZE_SMALL,
                egui::FontFamily::Name("ui".into()),
            ))
            .desired_width(rect.width())
            .min_size(rect.size())
            .margin(egui::Margin::same(1)),
    );
    crate::languages::hint_main_language(editor, &output.response);
    editor.ui.course_map.slide_rename_edit_rect = ui
        .is_rect_visible(output.response.rect)
        .then_some(output.response.rect);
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
        if let Some(state) = editor.ui.course_map.slide_rename.as_mut() {
            state.just_entered = false;
        }
        return;
    }
    if let Some(state) = editor.ui.course_map.slide_rename.as_mut() {
        state.buffer = buffer.clone();
    }
    let enter = ui.input(|i| i.key_pressed(Key::Enter));
    let escaped = ui.input(|i| i.key_pressed(Key::Escape));
    let lost = output.response.lost_focus();
    if escaped {
        editor.ui.course_map.slide_rename = None;
        editor.ui.course_map.slide_rename_edit_rect = None;
        editor.ui.course_map.pending_scroll_to_slide = None;
    } else if enter || lost {
        commit_map_slide_rename(editor);
    }
}

/// One slide thumbnail with its title, selection ring and interactions.
/// The full slide is looked up only when drawn: the caller keeps ids and
/// titles, so the course itself is never cloned per frame.
fn show_map_thumbnail(
    editor: &mut Editor,
    ui: &mut Ui,
    slide_id: &str,
    thumb_rect: Rect,
    selected: &str,
    unreachable: bool,
    (z, show_title): (f32, bool),
) {
    let renaming_before = editor
        .ui
        .course_map
        .slide_rename
        .as_ref()
        .is_some_and(|rename| rename.scene == slide_id);
    let geom = slide_title_geometry(thumb_rect, z);
    let combined_rect = slide_cull_rect(thumb_rect, z, show_title, renaming_before);
    if !combined_rect.expand(4.0).intersects(ui.clip_rect()) {
        return;
    }

    let p = coursecraft_render::palette(ui.ctx());
    let Some(slide) = editor.session.course.play_slide(slide_id) else {
        return;
    };
    let slide_title = slide.title.clone();
    let is_selected = selected == slide_id;
    let is_scene_start = crate::slides::slide_is_scene_start(&editor.session.course, slide_id);
    let is_course_start = editor
        .session
        .course
        .start_index()
        .and_then(|index| editor.session.course.slides().nth(index))
        .is_some_and(|start| start.id == slide_id);

    // Shared revision/fingerprint-keyed thumbnail cache, as in the navigator.
    let (thumb_bg, items) = editor.ui.thumbnail_cache.get_or_compose_ctx(
        ui.ctx(),
        editor.session.revision,
        editor.session.last_changed_slide(),
        &editor.session.course,
        slide,
    );
    let painter = ui.painter_at(thumb_rect);
    painter.rect_filled(
        thumb_rect,
        CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
        thumb_bg,
    );
    if let Some(t) = SlideTransform::fit(thumb_rect, editor.session.course.slide_size) {
        let source = crate::MemoryMediaSource::from_store(&editor.media);
        paint(
            &painter,
            &t,
            &items,
            Highlight::default(),
            Some((&mut editor.media_cache, &source)),
            Some(&editor.session.course.theme),
            Some(editor.session.course.slide_background(slide)),
        );
    }

    crate::content_region::mark_content_region(ui.ctx(), ui.layer_id(), thumb_rect);
    let resp = ui.interact(
        thumb_rect,
        ui.scope_id().with("map_thumb").with(slide_id),
        Sense::click(),
    );
    // Tab reachability: a clicked thumbnail can take keyboard focus, and
    // Enter on it opens the slide (handled with the global map keys too).
    let thumb_label = craft_i18n::fmt(crate::tl!("Slide {title}"), &[("title", &slide_title)]);
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, is_selected, thumb_label.clone())
    });
    let resp = resp.on_hover_text(slide_title.clone());
    resp.context_menu(|ui| {
        crate::slides::show_slide_context_menu_for_id(editor, ui, slide_id, true);
    });
    if editor.ui.course_map.drag.is_none() && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    let raw_pointer = ui.input(|i| i.pointer.interact_pos());
    let covered = raw_pointer.is_some_and(|pos| !crate::widgets::pointer_reaches(ui, pos));
    if !covered
        && editor.ui.course_map.drag.is_none()
        && ui.input(|i| i.pointer.primary_pressed())
        && resp.contains_pointer()
    {
        editor.ui.last_active_area = crate::ActiveArea::Navigator;
        select_single_slide(editor, slide_id);
        let start = ui
            .input(|i| i.pointer.interact_pos())
            .unwrap_or(thumb_rect.center());
        let (source_scene, source_index) = find_slide_position(&editor.session.course, slide_id);
        let source_scene = source_scene.unwrap_or_default();
        editor.ui.course_map.drag = Some(MapDrag {
            slide_id: slide_id.to_owned(),
            source_scene: source_scene.clone(),
            source_index,
            start_pointer: start,
            moved: false,
            target_scene: source_scene,
            target_index: source_index,
        });
    }
    if !covered && resp.clicked() {
        editor.ui.last_active_area = crate::ActiveArea::Navigator;
        select_single_slide(editor, slide_id);
    }
    if !covered && resp.double_clicked() {
        select_single_slide(editor, slide_id);
        crate::doc_tabs::open_slide(editor, slide_id);
        crate::doc_tabs::pin(editor, slide_id);
    }

    let thumb_radius = CornerRadius::same(coursecraft_render::RADIUS_MD as u8);
    let pressed = resp.is_pointer_button_down_on();
    if pressed {
        ui.painter()
            .rect_filled(thumb_rect, thumb_radius, p.pressed.gamma_multiply(0.28));
    } else if resp.hovered() && !is_selected && editor.ui.course_map.drag.is_none() {
        ui.painter()
            .rect_filled(thumb_rect, thumb_radius, p.hover.gamma_multiply(0.18));
    }
    let border = if pressed {
        p.accent
    } else if resp.hovered() && !is_selected {
        p.border_strong
    } else {
        p.border
    };
    ui.painter().rect_stroke(
        thumb_rect,
        thumb_radius,
        Stroke::new(1.0, border),
        StrokeKind::Outside,
    );
    if is_selected {
        ui.painter().rect_stroke(
            thumb_rect.expand(1.0),
            CornerRadius::same((coursecraft_render::RADIUS_MD + 2.0) as u8),
            Stroke::new(2.0, p.accent),
            StrokeKind::Outside,
        );
    } else {
        crate::widgets::paint_focus_ring(
            ui,
            thumb_rect,
            CornerRadius::same(coursecraft_render::RADIUS_MD as u8),
            &resp,
        );
    }

    // Unreachable warning mark.
    if unreachable {
        let mark_rect = Rect::from_center_size(
            pos2(thumb_rect.min.x + 10.0, thumb_rect.min.y + 10.0),
            vec2(16.0, 16.0),
        );
        ui.painter()
            .circle_filled(mark_rect.center(), 8.0, p.warning);
        ui.painter().text(
            mark_rect.center(),
            Align2::CENTER_CENTER,
            "!",
            FontId::new(
                coursecraft_render::SIZE_SMALL,
                egui::FontFamily::Name("ui-bold".into()),
            ),
            p.app,
        );
        ui.interact(
            mark_rect,
            ui.scope_id().with("map_unreachable").with(slide_id),
            Sense::hover(),
        )
        .on_hover_text(crate::tl!("Unreachable: nothing leads to this slide"));
    }

    // Start flag at the thumbnail's top-right (the unreachable mark sits at
    // the top-left): the scene's start slide, and the course's too.
    if is_scene_start || is_course_start {
        crate::slides::paint_start_flag(
            ui,
            slide_id,
            pos2(thumb_rect.max.x - 12.0, thumb_rect.min.y + 12.0),
            is_course_start,
        );
    }

    let renaming = editor
        .ui
        .course_map
        .slide_rename
        .as_ref()
        .is_some_and(|rename| rename.scene == slide_id);
    if renaming {
        show_map_slide_rename_editor(editor, ui, geom.edit_rect);
    } else if show_title {
        let title_hit_rect = geom.hit_rect;
        let title_rect = geom.paint_rect;
        let title_resp = ui.interact(
            title_hit_rect,
            ui.scope_id().with("map_thumb_title").with(slide_id),
            Sense::click(),
        );
        let title_label = craft_i18n::fmt(crate::tl!("Slide {title}"), &[("title", &slide_title)]);
        title_resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, is_selected, title_label.clone())
        });
        let title_resp =
            crate::widgets::with_pointer(title_resp, true).on_hover_text(slide_title.clone());
        title_resp.context_menu(|ui| {
            crate::slides::show_slide_context_menu_for_id(editor, ui, slide_id, true);
        });
        if !covered && title_resp.clicked() {
            editor.ui.last_active_area = crate::ActiveArea::Navigator;
            select_single_slide(editor, slide_id);
        }
        if !covered && title_resp.double_clicked() {
            select_single_slide(editor, slide_id);
            start_map_slide_rename(editor, slide_id);
        }
        editor
            .ui
            .course_map
            .title_rects
            .push((slide_id.to_owned(), title_hit_rect));
        if title_resp.hovered() {
            ui.painter().rect_filled(
                title_hit_rect,
                CornerRadius::same(coursecraft_render::RADIUS_SM as u8),
                p.hover,
            );
        }
        let title_color = if is_selected || resp.hovered() || title_resp.hovered() || pressed {
            p.text
        } else {
            p.text_secondary
        };
        let galley = one_line(
            ui,
            &slide_title,
            FontId::new(TITLE_SIZE, egui::FontFamily::Name("ui".into())),
            title_color,
            title_rect.width(),
        );
        let title_pos = pos2(
            title_rect.min.x,
            title_rect.center().y - galley.size().y * 0.5,
        );
        ui.painter_at(title_rect)
            .galley(title_pos, galley, title_color);
    }
}

/// Where a slide sits: (scene id, index in that scene).
fn find_slide_position(course: &Course, slide_id: &str) -> (Option<String>, usize) {
    for scene in &course.scenes {
        if let Some(index) = scene.slides.iter().position(|slide| slide.id == slide_id) {
            return (Some(scene.id.clone()), index);
        }
    }
    (None, 0)
}

/// The arrows from each slide to the next one of its scene, in the gap under the thumbnail:
/// quiet, and in the jump colour at a slide in focus.
fn draw_steps(
    editor: &Editor,
    ui: &Ui,
    rows: &[(String, String, usize, Rect)],
    focus: &[&str],
    clip: &Rect,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let steps = &editor.ui.course_map.view.steps;
    for (row, next) in rows.iter().zip(rows.iter().skip(1)) {
        let ((scene, id, _, from), (next_scene, next_id, _, to)) = (row, next);
        if scene != next_scene || !steps.contains(id) || !clip.intersects(from.union(*to)) {
            continue;
        }
        let lit = focus.contains(&id.as_str()) || focus.contains(&next_id.as_str());
        let (width, color) = if lit {
            (2.0, edge_color(p, MapEdgeKind::Jump))
        } else {
            (1.0, p.text_tertiary)
        };
        let x = from.max.x - STEP_ARROW_W * 0.5;
        let path = [pos2(x, from.max.y + 4.0), pos2(x, to.min.y - 4.0)];
        if path[1].y - path[0].y < 4.0 {
            continue;
        }
        let stroke = Stroke::new(width, color);
        ui.painter().line_segment(path, stroke);
        paint_arrow_head(ui, &path, 4.0, stroke);
    }
}

/// An open arrow head at the end of `path`.
fn paint_arrow_head(ui: &Ui, path: &[egui::Pos2], size: f32, stroke: Stroke) {
    let &[.., before, end] = path else {
        return;
    };
    let dir = (end - before).normalized();
    if !(dir.x.is_finite() && dir.y.is_finite()) || dir.length() <= 0.0 {
        return;
    }
    let back = end - dir * size;
    let side = vec2(-dir.y, dir.x) * size * 0.7;
    ui.painter().line_segment([end, back + side], stroke);
    ui.painter().line_segment([end, back - side], stroke);
}

/// Where the map's parts are in this frame.
struct MapFrame<'a> {
    rects: &'a HashMap<String, (usize, Rect)>,
    cards: &'a [Rect],
    clip: Rect,
    z: f32,
}

/// Draw the jumps that touch a slide in `focus`, and with "Show all lines" the others behind
/// them.
fn draw_lines(editor: &mut Editor, ui: &Ui, map: &CourseMap, frame: MapFrame<'_>, focus: &[&str]) {
    let state = &editor.ui.course_map.view;
    let lines = course_map_lines::lines(map, &state.collapsed, focus, state.show_all_lines);
    let p = coursecraft_render::palette(ui.ctx());
    let z = frame.z;
    let gap = (MAP_COL_GAP - 8.0) * z;
    let band = (MAP_PAD - 4.0) * z;
    // Lines of one kind from one slide leave together.
    let mut lanes: HashMap<(&str, u8), usize> = HashMap::new();
    let mut drawn = Vec::new();
    for line in &lines {
        let next = lanes.len();
        let lane = *lanes.entry((line.from, line.kind as u8)).or_insert(next);
        let (Some(from), Some(to)) = (frame.rects.get(line.from), frame.rects.get(line.to)) else {
            continue;
        };
        let corners = course_map_lines::route(frame.cards, *from, *to, gap, band, lane + 2);
        if !frame
            .clip
            .intersects(Rect::from_points(&corners).expand(8.0))
        {
            continue;
        }
        let out = focus.contains(&line.from);
        let mut color = edge_color(p, line.kind);
        if !line.lit {
            color = color.gamma_multiply(0.4);
        }
        let stroke = Stroke::new(if out { 2.0 } else { 1.25 }, color);
        let path = course_map_lines::rounded(&corners, 8.0 * z);
        if line.conditional {
            ui.painter()
                .extend(egui::Shape::dashed_line(&path, stroke, 6.0, 4.0));
        } else {
            ui.painter().add(egui::Shape::line(path.clone(), stroke));
        }
        paint_arrow_head(ui, &path, 6.0, stroke);
        if line.lit {
            explain_line(editor, ui, line, &corners);
        }
        drawn.push((line.from.to_owned(), line.to.to_owned(), line.lit));
    }
    editor.ui.course_map.view.drawn_lines = drawn;
}

/// What a line stands for, as a tooltip along its last stretch.
fn explain_line(editor: &Editor, ui: &Ui, line: &MapLine<'_>, corners: &[egui::Pos2]) {
    let &[.., before, end] = corners else {
        return;
    };
    let area = Rect::from_two_pos(before, end).expand(5.0);
    ui.interact(
        area,
        ui.scope_id()
            .with(("map_line", line.from, line.to, line.kind as u8)),
        Sense::hover(),
    )
    .on_hover_ui(|ui| {
        let title = |id: &str| {
            editor
                .session
                .course
                .slide(id)
                .map(|slide| slide.title.clone())
                .unwrap_or_default()
        };
        ui.label(craft_i18n::fmt(
            crate::tl!("From “{from}” to “{to}”"),
            &[("from", &title(line.from)), ("to", &title(line.to))],
        ));
        let mut told: Vec<String> = Vec::new();
        for edge in &line.edges {
            let reason = edge_reason(&editor.session.course, edge);
            if !told.contains(&reason) {
                ui.label(coursecraft_render::small(reason.clone()));
                told.push(reason);
            }
        }
    });
}

/// Why the learner takes `edge`, in words.
fn edge_reason(course: &Course, edge: &MapEdge) -> String {
    let slide = course.slide(&edge.from);
    let (what, id) = edge.via.split_once(':').unwrap_or((edge.via.as_str(), ""));
    let named = |text: &str, name: Option<String>| {
        craft_i18n::fmt(text, &[("name", name.as_deref().unwrap_or(""))])
    };
    let object = || slide.and_then(|s| crate::object_names::display_name(s, id));
    let reason = match what {
        "button" => named(crate::tl!("Click on “{name}”"), object()),
        "link" => named(crate::tl!("Link in “{name}”"), object()),
        "layer" => named(
            crate::tl!("Trigger on layer “{name}”"),
            slide.and_then(|s| {
                s.layers
                    .iter()
                    .find(|layer| layer.id == id)
                    .map(|layer| layer.name.clone())
            }),
        ),
        "question_pass" => crate::tl!("After a correct answer").to_owned(),
        "question_fail" => crate::tl!("After an incorrect answer").to_owned(),
        "player_next" => crate::tl!("The player's Next button").to_owned(),
        _ => crate::tl!("Trigger on the slide").to_owned(),
    };
    match &edge.condition {
        Some(condition) => craft_i18n::fmt(
            crate::tl!("{reason}, if {condition}"),
            &[("reason", &reason), ("condition", condition)],
        ),
        None => reason,
    }
}

/// Insertion target for a pointer position across the laid-out rows.
/// Scene headers count as hit areas too, so a scene with no slides can
/// still receive a drop at index 0.
fn map_drop_target(
    rows: &[(String, String, usize, Rect)],
    headers: &[(String, Rect)],
    pointer: egui::Pos2,
    z: f32,
) -> Option<(String, usize)> {
    // The column under the pointer: rows share an x centre per scene.
    let column_scene = rows
        .iter()
        .find(|(_, _, _, rect)| {
            pointer.x >= rect.min.x - MAP_COL_GAP * z * 0.5
                && pointer.x <= rect.max.x + MAP_COL_GAP * z * 0.5
        })
        .map(|(scene, _, _, _)| scene.clone())
        .or_else(|| {
            headers
                .iter()
                .find(|(_, rect)| {
                    pointer.x >= rect.min.x - MAP_COL_GAP * z * 0.5
                        && pointer.x <= rect.max.x + MAP_COL_GAP * z * 0.5
                })
                .map(|(scene, _)| scene.clone())
        })?;
    let column_rows: Vec<&(String, String, usize, Rect)> = rows
        .iter()
        .filter(|(scene, _, _, _)| *scene == column_scene)
        .collect();
    // An empty scene has no rows: it takes the drop at index 0.
    if column_rows.is_empty() {
        return Some((column_scene, 0));
    }
    for (scene, _, index, rect) in &column_rows {
        if pointer.y < rect.center().y {
            return Some((scene.clone(), *index));
        }
    }
    column_rows
        .last()
        .map(|(_, _, index, _)| (column_scene.clone(), index.saturating_add(1)))
}

/// y of the insertion line for a target, or `None` without rows.
fn map_drop_line_y(
    rows: &[(String, String, usize, Rect)],
    headers: &[(String, Rect)],
    scene: &str,
    index: usize,
    z: f32,
) -> Option<f32> {
    if let Some((_, _, _, rect)) = rows
        .iter()
        .find(|(row_scene, _, row_index, _)| row_scene == scene && *row_index == index)
    {
        return Some(rect.min.y - 6.0);
    }
    if let Some(y) = rows
        .iter()
        .rev()
        .find(|(row_scene, _, _, _)| row_scene == scene)
        .map(|(_, _, _, rect)| rect.max.y + MAP_TITLE_H + 6.0 * z)
    {
        return Some(y);
    }
    // No rows (empty scene): draw the line under the header.
    headers
        .iter()
        .find(|(header_scene, _)| header_scene == scene)
        .map(|(_, rect)| rect.max.y + 6.0)
}

/// Update, draw and finish a Course map drag.
fn handle_map_drag(
    editor: &mut Editor,
    ui: &mut Ui,
    rows: &[(String, String, usize, Rect)],
    headers: &[(String, Rect)],
    collapsed_counts: &HashMap<String, usize>,
    z: f32,
) {
    let Some(mut drag) = editor.ui.course_map.drag.take() else {
        return;
    };
    let pointer_pos = ui.input(|i| i.pointer.interact_pos());
    let pointer_down = ui.input(|i| i.pointer.primary_down());
    if pointer_down {
        if let Some(pos) = pointer_pos {
            if (pos - drag.start_pointer).length() >= 4.0 {
                drag.moved = true;
            }
            if drag.moved
                && let Some((scene, index)) = map_drop_target(rows, headers, pos, z)
            {
                // A collapsed scene shows no slide rows: a drop on it goes to its end.
                drag.target_index = collapsed_counts.get(&scene).copied().unwrap_or(index);
                drag.target_scene = scene;
            }
        }
        if drag.moved {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if drag.moved
            && let Some(y) =
                map_drop_line_y(rows, headers, &drag.target_scene, drag.target_index, z)
        {
            let p = coursecraft_render::palette(ui.ctx());
            let col_x = rows
                .iter()
                .find(|(scene, _, _, _)| *scene == drag.target_scene)
                .map(|(_, _, _, rect)| rect.min.x)
                .or_else(|| {
                    headers
                        .iter()
                        .find(|(scene, _)| *scene == drag.target_scene)
                        .map(|(_, rect)| rect.min.x + (MAP_COL_W - MAP_THUMB_W) * z * 0.5)
                })
                .unwrap_or(0.0);
            ui.painter().line_segment(
                [pos2(col_x, y), pos2(col_x + MAP_THUMB_W * z, y)],
                Stroke::new(2.0, p.accent),
            );
        }
        editor.ui.course_map.drag = Some(drag);
    } else if drag.moved {
        let mut index = drag.target_index;
        if drag.source_scene == drag.target_scene && drag.source_index < index {
            index = index.saturating_sub(1);
        }
        if drag.source_scene != drag.target_scene || index != drag.source_index {
            editor.run(
                "slide.move",
                serde_json::json!({
                    "slide": drag.slide_id,
                    "scene": drag.target_scene,
                    "index": index,
                }),
            );
        }
    }
}

fn select_single_slide(editor: &mut Editor, slide_id: &str) {
    editor.selection.slide = slide_id.to_owned();
    editor.selection.also_slides.clear();
    editor.selection.layer = None;
    editor.selection.clear_objects();
    crate::dock::request_properties_tab(editor, crate::PropertiesTab::Slide);
}

fn has_open_modal_or_preview(editor: &Editor) -> bool {
    let ui = &editor.ui;
    editor.preview.is_some()
        || ui.find.open
        || ui.all_triggers.open
        || ui.contrast_fix.open
        || ui.spell_check.open
        || ui.publish.open
        || ui.ai.open
        || ui.alt.open
        || ui.captions.open
        || ui.speech.open
        || ui.record_narration.open
        || ui.record_webcam.open
        || ui.audio_editor.open
        || ui.video_editor.open
        || ui.translate.open
        || ui.document.open
        || ui.prefs.open
        || ui.versions.open
        || ui.report.open
        || ui.slide_size_dialog.open
        || ui.show_course_settings_window
        || editor.player_window.is_some()
        || ui.show_theme_window
        || ui.show_shortcuts_dialog
        || ui.show_welcome
        || ui.show_media_library
        || ui.show_fonts_window
        || ui.show_history
        || ui.show_validation_window
        || ui.show_error_history_window
        || ui.show_export_translation
        || ui.languages.open
        || ui.show_outline_dialog
        || ui.show_export_video
        || ui.show_export_review
        || ui.show_shape_gallery_window
        || ui.show_interaction_gallery
        || ui.show_web_window
        || ui.components.open
        || ui.components.delete.is_some()
        || ui.show_cursor_window
        || ui.trigger_form.is_some()
        || ui.pending_delete_scene.is_some()
        || ui.pending_delete_master.is_some()
        || ui.confirm_delete_library_template.is_some()
        || ui.pending_remove_font.is_some()
        || editor.edit_keys_blocked()
}

/// Course map keyboard: arrows move the selection in play order, Enter
/// opens the slide in the editor. Called from the central panel while
/// the Course map is shown and no text field owns the keyboard.
pub fn handle_map_keys(editor: &mut Editor, ui: &mut Ui) {
    if editor.ui.master_view {
        editor.ui.story_view = false;
        return;
    }
    // A slide rename scrolled out of view ends (committed) instead of
    // blocking Escape, F2 and the arrow keys while it is offscreen.
    if editor.ui.course_map.slide_rename_edit_rect.is_none()
        && editor
            .ui
            .course_map
            .slide_rename
            .as_ref()
            .is_some_and(|rename| !rename.just_entered)
    {
        commit_map_slide_rename(editor);
    }
    if editor.ui.course_map.rename.is_some()
        || editor.ui.course_map.slide_rename.is_some()
        || has_open_modal_or_preview(editor)
    {
        return;
    }
    // A focused text field (for example in the inspector) owns arrows and
    // Enter: do not move the map selection or close the Course map while
    // the user is typing there. The inspector is drawn before the map, so
    // a singleline field's Enter commits and blurs *before* this check:
    // the blur frame is still the field's keypress, not a map key.
    if ui.ctx().egui_wants_keyboard_input() {
        editor.ui.course_map.keyboard_was_focused = true;
        return;
    }
    if editor.ui.course_map.keyboard_was_focused {
        editor.ui.course_map.keyboard_was_focused = false;
        return;
    }
    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F2))
        && !editor.selection.slide.is_empty()
    {
        let slide_id = editor.selection.slide.clone();
        let scene_info = editor
            .session
            .course
            .scenes
            .iter()
            .find(|scene| scene.slides.iter().any(|slide| slide.id == slide_id))
            .map(|scene| {
                (
                    scene.id.clone(),
                    scene
                        .slides
                        .first()
                        .is_some_and(|first| first.id == slide_id),
                )
            });
        if let Some((scene_id, is_first)) = scene_info {
            if !is_first {
                editor.ui.course_map.view.collapsed.remove(&scene_id);
            }
            start_map_slide_rename(editor, &slide_id);
            return;
        }
    }
    let next = ui.input_mut(|i| {
        i.consume_key(Modifiers::NONE, Key::ArrowRight)
            || i.consume_key(Modifiers::NONE, Key::ArrowDown)
    });
    let prev = ui.input_mut(|i| {
        i.consume_key(Modifiers::NONE, Key::ArrowLeft)
            || i.consume_key(Modifiers::NONE, Key::ArrowUp)
    });
    let enter = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    if enter {
        editor.ui.story_view = false;
        return;
    }
    if !next && !prev {
        return;
    }
    // A collapsed scene is one stop (its first slide): the arrows skip the hidden slides.
    let collapsed = &editor.ui.course_map.view.collapsed;
    let mut ids: Vec<String> = Vec::new();
    let mut stop_of_selected: Option<usize> = None;
    for scene in &editor.session.course.scenes {
        let hidden = collapsed.contains(&scene.id);
        for (index, slide) in scene.slides.iter().enumerate() {
            if hidden && index > 0 {
                if slide.id == editor.selection.slide {
                    stop_of_selected = Some(ids.len().saturating_sub(1));
                }
                continue;
            }
            ids.push(slide.id.clone());
        }
    }
    let current =
        stop_of_selected.or_else(|| ids.iter().position(|id| *id == editor.selection.slide));
    let Some(current) = current else {
        return;
    };
    let target = if next {
        current.saturating_add(1)
    } else {
        current.saturating_sub(1)
    };
    if let Some(id) = ids.get(target) {
        select_single_slide(editor, id);
        editor.ui.last_active_area = crate::ActiveArea::Navigator;
    }
}
