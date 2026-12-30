//! Canvas gizmos, overlays, guides, and bars.

use super::drag_handles::{
    CROP_HANDLE_HIT_PX, CROP_HANDLE_SIZE_PX, DragOp, ResizeHandle, compute_drag_frame,
    crop_local_screen, crop_screen_rect, crop_xform, finite_rect, scale_frames,
};
use super::hit_test::{
    HANDLE_HIT_PX, cursor_for_angle, get_handle_centers, handle_cursor, handle_on_line,
    is_linked_spotlight, is_locked, placeholder_item, rotate_handle_center, rotate_point_2d,
    rotated_handle_centers, selected_state_extra_geometry, selection_handle_avoid_zones,
    spotlight_outlines, table_range_slide_rect,
};
use super::path_edit::{connector_site_target, connector_sites, connector_snap};
use crate::{DrawTool, Editor, PlacementTool, tl};
use coursecraft_course::{ConnectorStyle, HotspotShape, ObjectKind, PathStyle};
use coursecraft_render::{DrawItem, Hit, SlideTransform};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Painter, Pos2, Rect, RichText, Stroke,
    StrokeKind, Ui, pos2, vec2,
};

pub(super) fn draw_snap_guides(
    editor: &Editor,
    painter: &Painter,
    t: &SlideTransform,
    items: &[DrawItem],
    ui: &Ui,
) {
    if editor.ui.snap_guides.is_empty() && editor.ui.spacing_guides.is_empty() {
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let stroke = Stroke::new(1.0, p.accent);
    for guide in &editor.ui.snap_guides {
        if guide.vertical {
            let start = t.to_screen_pos(pos2(guide.at, guide.start));
            let end = t.to_screen_pos(pos2(guide.at, guide.end));
            painter.line_segment([start, end], stroke);
        } else {
            let start = t.to_screen_pos(pos2(guide.start, guide.at));
            let end = t.to_screen_pos(pos2(guide.end, guide.at));
            painter.line_segment([start, end], stroke);
        }
    }
    draw_spacing_guides(editor, painter, t, items, p.accent);
}

fn draw_spacing_guides(
    editor: &Editor,
    painter: &Painter,
    t: &SlideTransform,
    items: &[DrawItem],
    accent: Color32,
) {
    if editor.ui.spacing_guides.is_empty() {
        return;
    }
    let stroke = Stroke::new(1.0, accent);
    let tick = 4.0;
    let (moving_screen, handle_zones) = selection_handle_avoid_zones(editor, t, items);

    for guide in &editor.ui.spacing_guides {
        let (start, end) = if guide.vertical {
            let s = t.to_screen_pos(pos2(guide.across, guide.from));
            let e = t.to_screen_pos(pos2(guide.across, guide.to));
            painter.line_segment([s, e], stroke);
            painter.line_segment([pos2(s.x - tick, s.y), pos2(s.x + tick, s.y)], stroke);
            painter.line_segment([pos2(e.x - tick, e.y), pos2(e.x + tick, e.y)], stroke);
            (s, e)
        } else {
            let s = t.to_screen_pos(pos2(guide.from, guide.across));
            let e = t.to_screen_pos(pos2(guide.to, guide.across));
            painter.line_segment([s, e], stroke);
            painter.line_segment([pos2(s.x, s.y - tick), pos2(s.x, s.y + tick)], stroke);
            painter.line_segment([pos2(e.x, e.y - tick), pos2(e.x, e.y + tick)], stroke);
            (s, e)
        };

        let gap_px = (guide.to - guide.from).abs().round() as i32;
        let galley = painter.layout_no_wrap(gap_px.to_string(), FontId::proportional(10.0), accent);
        let size = galley.size();
        let mid = pos2((start.x + end.x) * 0.5, (start.y + end.y) * 0.5);

        let mut candidates = if guide.vertical {
            vec![
                pos2(mid.x + 5.0, mid.y - size.y * 0.5),
                pos2(mid.x - 5.0 - size.x, mid.y - size.y * 0.5),
            ]
        } else {
            vec![
                pos2(mid.x - size.x * 0.5, mid.y - 4.0 - size.y),
                pos2(mid.x - size.x * 0.5, mid.y + 4.0),
            ]
        };
        if let Some(rect) = moving_screen {
            if guide.vertical {
                candidates.push(pos2(rect.right() + 10.0, mid.y - size.y * 0.5));
                candidates.push(pos2(rect.left() - 10.0 - size.x, mid.y - size.y * 0.5));
            } else {
                candidates.push(pos2(mid.x - size.x * 0.5, rect.bottom() + 10.0));
                candidates.push(pos2(mid.x - size.x * 0.5, rect.top() - 28.0 - size.y));
            }
        }

        let label_pos = candidates
            .iter()
            .copied()
            .find(|&pos| {
                let label_rect = Rect::from_min_size(pos, size);
                !handle_zones.iter().any(|zone| zone.intersects(label_rect))
            })
            .or_else(|| candidates.last().copied())
            .unwrap_or(mid);

        painter.galley(label_pos, galley, accent);
    }
}

pub(super) fn show_layer_bar(editor: &mut Editor, ui: &mut Ui) {
    let has_layers = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .is_some_and(|slide| !slide.layers.is_empty());
    if editor.ui.master_view {
        return;
    }
    // Without layers there is nothing to switch between: the first one is added from the
    // Slide Layers panel or the Insert tab. The room stays, so the slide keeps its size and
    // place from slide to slide and when it gets its first layer. A low window has no room to
    // spare: the slide takes it there.
    let compact = editor.ui.dock.enabled && editor.ui.dock.compact;
    if !has_layers {
        if compact {
            return;
        }
        let fill = coursecraft_render::palette(ui.ctx()).canvas;
        let (rect, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), super::LAYER_BAR_MIN_H),
            egui::Sense::hover(),
        );
        ui.painter().rect_filled(rect, 0.0, fill);
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let pad_y = if compact { 1 } else { 4 };
    let frame_resp = egui::Frame::NONE
        .fill(p.canvas)
        .inner_margin(egui::Margin::symmetric(
            coursecraft_render::PANEL_MARGIN as i8,
            pad_y,
        ))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let render_pills = |pills_ui: &mut Ui| {
                pills_ui.spacing_mut().item_spacing = vec2(4.0, 4.0);

                let is_base = editor.selection.layer.is_none();
                if layer_bar_pill(pills_ui, tl!("Base"), is_base).clicked() {
                    editor.selection.layer = None;
                    editor.selection.repair(&editor.session.course);
                }

                if let Some(slide) = editor.session.course.slide(&editor.selection.slide) {
                    for layer in &slide.layers {
                        let is_sel = editor.selection.layer.as_deref() == Some(&layer.id);
                        if layer_bar_pill(pills_ui, &layer.name, is_sel).clicked() {
                            editor.selection.layer = Some(layer.id.clone());
                            editor.selection.repair(&editor.session.course);
                        }
                    }
                }

                if layer_bar_add_pill(pills_ui, tl!("Add layer")).clicked() {
                    editor.run(
                        "layer.add",
                        serde_json::json!({ "slide": editor.selection.slide }),
                    );
                }

                if !is_base {
                    pills_ui.add_space(8.0);
                    pills_ui.add(
                        egui::Label::new(
                            coursecraft_render::small(tl!("Base slide")).color(p.text_secondary),
                        )
                        .wrap_mode(egui::TextWrapMode::Extend),
                    );
                    let current = editor.session.course.editor.base_slide_view;
                    for (mode, label, api_val) in [
                        (coursecraft_course::BaseSlideView::Show, tl!("Show"), "show"),
                        (coursecraft_course::BaseSlideView::Dim, tl!("Dim"), "dim"),
                        (coursecraft_course::BaseSlideView::Hide, tl!("Hide"), "hide"),
                    ] {
                        let active = current == mode;
                        if layer_bar_pill(pills_ui, label, active).clicked() && !active {
                            editor.run(
                                "view.set",
                                serde_json::json!({ "base_slide_view": api_val }),
                            );
                        }
                    }
                }
            };
            if crate::i18n::is_rtl() {
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 24.0),
                    egui::Layout::right_to_left(egui::Align::Min).with_main_wrap(true),
                    render_pills,
                );
            } else {
                ui.horizontal_wrapped(render_pills);
            }
        });

    let rect = frame_resp.response.rect;
    ui.painter()
        .hline(rect.x_range(), rect.max.y - 0.5, Stroke::new(1.0, p.border));
}

fn layer_bar_pill(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let p = coursecraft_render::palette(ui.ctx());
    let pad_x = 10.0;
    let max_pill_w = ui.max_rect().width().clamp(0.0, 220.0);
    let max_text_w = (max_pill_w - 2.0 * pad_x).max(0.0);
    let galley = egui::WidgetText::from(coursecraft_render::small(label)).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        max_text_w,
        egui::TextStyle::Small,
    );
    let truncated = galley.elided;
    let size = vec2(galley.size().x + 2.0 * pad_x, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, selected, label.to_owned())
    });
    if ui.is_rect_visible(rect) {
        let radius = egui::CornerRadius::same(12);
        let fill = if resp.is_pointer_button_down_on() {
            Some(p.pressed)
        } else if resp.hovered() {
            Some(crate::widgets::hover_fill(ui, &p))
        } else if selected {
            Some(p.accent_subtle)
        } else {
            None
        };
        if let Some(fill) = fill {
            ui.painter().rect_filled(rect, radius, fill);
        }
        let color = if selected {
            p.accent_text
        } else if resp.hovered() {
            p.text
        } else {
            p.text_secondary
        };
        let pos = egui::pos2(rect.left() + pad_x, rect.center().y - galley.size().y * 0.5);
        ui.painter().galley(pos, galley, color);
        crate::widgets::paint_focus_ring(ui, rect, radius, &resp);
    }
    let resp = crate::widgets::with_pointer(resp, true);
    if truncated {
        resp.on_hover_text(label)
    } else {
        resp
    }
}

fn layer_bar_add_pill(ui: &mut Ui, tooltip: &str) -> egui::Response {
    let p = coursecraft_render::palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tooltip.to_owned()));
    if ui.is_rect_visible(rect) {
        let radius = egui::CornerRadius::same(12);
        if resp.is_pointer_button_down_on() {
            ui.painter().rect_filled(rect, radius, p.pressed);
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(rect, radius, crate::widgets::hover_fill(ui, &p));
        }
        let galley = egui::WidgetText::from(
            coursecraft_render::icon(coursecraft_render::Icon::Plus, coursecraft_render::ICON_SM)
                .color(p.accent_text),
        )
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        );
        let pos = egui::pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(pos, galley, p.accent_text);
        crate::widgets::paint_focus_ring(ui, rect, radius, &resp);
    }
    crate::widgets::with_pointer(resp, true).on_hover_text(tooltip)
}

/// Paint the whole source dimmed under an accent outline, with the eight
/// handles of the kept window.
pub(super) fn draw_crop_overlay(editor: &Editor, painter: &Painter, t: &SlideTransform, ui: &Ui) {
    let Some((session, kept)) = crop_screen_rect(editor, t) else {
        return;
    };
    let p = coursecraft_render::palette(ui.ctx());
    let xform = crop_xform(editor);
    let full = session.edit.source_overlay();
    let whole = t.to_screen_rect(full);
    // Corners of an upright screen rect, turned to where the picture is drawn.
    let world_corners = |rect: Rect| -> [Pos2; 4] {
        [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ]
        .map(|corner| t.to_screen_pos(xform.world_point(t.to_slide_pos(corner))))
    };

    // The part outside the kept frame is what Apply will hide, so show it
    // dimmed behind the full-strength kept window.
    let src = editor
        .session
        .course
        .slide(&session.slide)
        .and_then(|slide| slide.object(&session.object))
        .and_then(|(object, _)| match &object.kind {
            coursecraft_course::ObjectKind::Image { src, .. } => Some(src.clone()),
            _ => None,
        });
    let texture = src
        .as_deref()
        .and_then(|src| editor.media_cache.texture_id(src));
    let full_uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let kept_uv = Rect::from_min_size(
        pos2(session.edit.crop.x, session.edit.crop.y),
        vec2(session.edit.crop.w, session.edit.crop.h),
    );
    let dim = Color32::from_rgba_unmultiplied(0, 0, 0, 150);
    let whole_quad = world_corners(whole);
    let kept_quad = world_corners(kept);
    if let Some(texture) = texture {
        paint_quad_image(painter, texture, whole_quad, full_uv);
        painter.add(egui::Shape::convex_polygon(
            whole_quad.to_vec(),
            dim,
            Stroke::NONE,
        ));
        paint_quad_image(painter, texture, kept_quad, kept_uv);
    } else {
        painter.add(egui::Shape::convex_polygon(
            whole_quad.to_vec(),
            dim,
            Stroke::NONE,
        ));
    }

    let dashed_corners = [
        whole_quad[0],
        whole_quad[1],
        whole_quad[2],
        whole_quad[3],
        whole_quad[0],
    ];
    painter.extend(egui::Shape::dashed_line(
        &dashed_corners,
        Stroke::new(1.0, p.text_tertiary),
        6.0,
        4.0,
    ));
    painter.add(egui::Shape::closed_line(
        kept_quad.to_vec(),
        Stroke::new(2.0, p.accent),
    ));

    let pointer = ui
        .input(|i| i.pointer.interact_pos())
        .map(|pos| crop_local_screen(editor, t, pos));
    if editor.ui.crop_drag.is_none()
        && let Some(pos) = pointer
        && let Some(handle) = crate::crop::CropHandle::at(kept, pos, CROP_HANDLE_HIT_PX)
    {
        let horizontal = handle.moves_left() || handle.moves_right();
        let vertical = handle.moves_top() || handle.moves_bottom();
        let base = if horizontal && !vertical {
            0.0_f32
        } else if vertical && !horizontal {
            90.0
        } else if handle.moves_left() == handle.moves_top() {
            45.0
        } else {
            135.0
        };
        let mut angle = base + xform.rotation;
        if xform.flip_h != xform.flip_v {
            angle = -angle;
        }
        ui.ctx().set_cursor_icon(cursor_for_angle(angle));
    }

    for (_, center) in crate::crop::CropHandle::positions(kept) {
        let center = t.to_screen_pos(xform.world_point(t.to_slide_pos(center)));
        let handle_rect =
            Rect::from_center_size(center, vec2(CROP_HANDLE_SIZE_PX, CROP_HANDLE_SIZE_PX));
        painter.rect_filled(handle_rect, CornerRadius::ZERO, Color32::WHITE);
        painter.rect_stroke(
            handle_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, p.accent),
            StrokeKind::Middle,
        );
    }

    if editor.ui.crop_drag.is_some() {
        let kept_bounds = Rect::from_points(&kept_quad);
        draw_dimension_pill(
            painter,
            ui,
            kept_bounds,
            session.edit.frame.width(),
            session.edit.frame.height(),
        );
    }
}

/// Compute the top-left position for a dimension pill anchored inside the
/// bottom-right of `anchor_rect`, clamped inside `clip` per axis when
/// `clip` is finite and large enough.
pub(crate) fn clamp_dimension_pill_origin(
    anchor_rect: Rect,
    size: egui::Vec2,
    clip: Rect,
) -> Option<Pos2> {
    if !size.x.is_finite() || !size.y.is_finite() {
        return None;
    }
    let mut min = anchor_rect.max - size - vec2(4.0, 4.0);
    let max_x = clip.max.x - size.x;
    let max_y = clip.max.y - size.y;
    if clip.min.x.is_finite() && max_x.is_finite() && clip.min.x <= max_x {
        min.x = min.x.clamp(clip.min.x, max_x);
    }
    if clip.min.y.is_finite() && max_y.is_finite() && clip.min.y <= max_y {
        min.y = min.y.clamp(clip.min.y, max_y);
    }
    (min.x.is_finite() && min.y.is_finite()).then_some(min)
}

/// Paint a small `W × H` dimension pill inside the bottom-right of `anchor_rect`,
/// clamped inside the painter's clip rect when it is large enough.
pub(crate) fn draw_dimension_pill(
    painter: &Painter,
    ui: &Ui,
    anchor_rect: Rect,
    width: f32,
    height: f32,
) {
    if !width.is_finite() || !height.is_finite() {
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let label = format!("{:.0} × {:.0}", width.max(0.0), height.max(0.0));
    let font = egui::TextStyle::Small.resolve(ui.style());
    let galley = painter.layout_no_wrap(label, font, p.text);
    let size = galley.size() + vec2(8.0, 4.0);
    let clip = painter.clip_rect().shrink(4.0);
    let Some(min) = clamp_dimension_pill_origin(anchor_rect, size, clip) else {
        return;
    };
    let bg = Rect::from_min_size(min, size);
    painter.rect_filled(bg, CornerRadius::same(3), p.raised);
    painter.rect_stroke(
        bg,
        CornerRadius::same(3),
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    painter.galley(bg.min + vec2(4.0, 2.0), galley, p.text);
}

/// Paint `uv` of a texture onto a (possibly turned or mirrored) screen quad,
/// corners in the order top-left, top-right, bottom-right, bottom-left.
fn paint_quad_image(painter: &Painter, texture: egui::TextureId, quad: [Pos2; 4], uv: Rect) {
    let uvs = [
        uv.left_top(),
        uv.right_top(),
        uv.right_bottom(),
        uv.left_bottom(),
    ];
    let mut mesh = egui::Mesh::with_texture(texture);
    for (pos, uv) in quad.into_iter().zip(uvs) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv,
            color: Color32::WHITE,
        });
    }
    mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

pub(super) fn draw_marquee(editor: &Editor, painter: &Painter, ui: &Ui) {
    let Some(drag) = editor.ui.canvas_drag.as_ref() else {
        return;
    };
    if !matches!(drag.op, DragOp::Marquee) {
        return;
    }
    let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) else {
        return;
    };
    let rect = Rect::from_two_pos(drag.start_screen, pointer);
    if rect.width() < 2.0 && rect.height() < 2.0 {
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let fill = Color32::from_rgba_unmultiplied(p.accent.r(), p.accent.g(), p.accent.b(), 28);
    painter.rect_filled(rect, CornerRadius::ZERO, fill);
    let stroke = Stroke::new(1.0, p.accent);
    if super::drag_handles::marquee_inside_only(drag.start_screen, pointer) {
        let corners = [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
            rect.left_top(),
        ];
        painter.extend(egui::Shape::dashed_line(&corners, stroke, 5.0, 4.0));
    } else {
        painter.rect_stroke(rect, CornerRadius::ZERO, stroke, StrokeKind::Inside);
    }
}

pub(super) fn draw_placement_preview(
    editor: &Editor,
    painter: &Painter,
    t: &SlideTransform,
    ui: &Ui,
) {
    let Some(drag) = editor.ui.placement_drag.as_ref() else {
        return;
    };
    if !finite_rect(drag.frame) {
        return;
    }
    if drag.frame.width() < 0.5 && drag.frame.height() < 0.5 {
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let screen_rect = t.to_screen_rect(drag.frame);
    let fill = Color32::from_rgba_unmultiplied(p.accent.r(), p.accent.g(), p.accent.b(), 24);
    if let Some(PlacementTool::Shape(kind) | PlacementTool::Spotlight(kind)) =
        editor.ui.placement_tool
    {
        coursecraft_render::paint_shape(painter, screen_rect, kind, &[], fill);
        let outline = coursecraft_render::ResolvedOutline {
            color: p.accent,
            width: 1.5,
            dash: coursecraft_course::DashStyle::Solid,
            dash_pattern: None,
            join: coursecraft_course::LineJoin::Miter,
            miter_limit: None,
            cap: Default::default(),
            gradient: None,
        };
        coursecraft_render::paint_outline(painter, screen_rect, kind, &[], &outline, 1.0);
    } else if let Some(PlacementTool::Hotspot(shape)) = editor.ui.placement_tool {
        coursecraft_render::paint_hotspot_shape(
            painter,
            screen_rect,
            t.scale(),
            shape,
            &[],
            false,
            1.0,
        );
    } else {
        painter.rect_filled(screen_rect, CornerRadius::ZERO, fill);
        painter.rect_stroke(
            screen_rect,
            CornerRadius::ZERO,
            Stroke::new(1.5, p.accent),
            StrokeKind::Inside,
        );
    }

    draw_dimension_pill(
        painter,
        ui,
        screen_rect,
        drag.frame.width(),
        drag.frame.height(),
    );
}

/// While a tool is armed and nothing is being drawn yet, say beside the pointer what a click
/// and a drag do, as the status bar does.
pub(super) fn draw_placement_hint(editor: &Editor, painter: &Painter, ui: &Ui) {
    let Some(tool) = editor.ui.placement_tool.as_ref() else {
        return;
    };
    if editor.ui.placement_drag.is_some() || editor.ui.draw.is_some() {
        return;
    }
    let clip = painter.clip_rect().shrink(4.0);
    let Some(pointer) = ui
        .input(|i| i.pointer.hover_pos())
        .filter(|at| clip.contains(*at))
    else {
        return;
    };
    // Nothing of the canvas shows over an open menu or window.
    if ui
        .ctx()
        .layer_id_at(pointer)
        .is_some_and(|layer| layer.order > ui.layer_id().order)
    {
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let galley = painter.layout(
        crate::status::placement_hint(tool),
        egui::FontId::proportional(coursecraft_render::SIZE_SMALL),
        p.text,
        260.0,
    );
    let size = galley.size() + vec2(12.0, 8.0);
    // Below and right of the pointer; on the other side near the canvas edges.
    let mut min = pointer + vec2(16.0, 18.0);
    if min.x + size.x > clip.max.x {
        min.x = pointer.x - 12.0 - size.x;
    }
    if min.y + size.y > clip.max.y {
        min.y = pointer.y - 12.0 - size.y;
    }
    let bg = Rect::from_min_size(min.max(clip.min), size);
    let radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
    painter.rect(
        bg,
        radius,
        p.raised,
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    painter.galley(bg.min + vec2(6.0, 4.0), galley, p.text);
}

pub(super) fn draw_draw_preview(editor: &Editor, painter: &Painter, t: &SlideTransform, ui: &Ui) {
    let Some(session) = editor.ui.draw.as_ref() else {
        return;
    };
    let p = coursecraft_render::palette(ui.ctx());
    let stroke = Stroke::new(1.5, p.accent);
    let mut points: Vec<Pos2> = session
        .points
        .iter()
        .map(|point| t.to_screen_pos(*point))
        .collect();
    if !session.tool.is_drag()
        && let Some(pointer) = ui.input(|i| i.pointer.interact_pos())
        && let Some(last) = points.last()
        && (pointer - *last).length() > 1.0
    {
        points.push(pointer);
    }
    if session.tool.is_drag() && session.points.len() < 2 {
        return;
    }
    if points.len() < 2 {
        return;
    }
    if session.tool == DrawTool::CurvedConnector || session.tool == DrawTool::Curve {
        let mut shaped = Vec::new();
        let style = if session.tool == DrawTool::Curve {
            PathStyle::Curved
        } else {
            PathStyle::Straight
        };
        let connector = if session.tool == DrawTool::CurvedConnector {
            Some(ConnectorStyle::Curved)
        } else {
            None
        };
        let screen_points: Vec<coursecraft_render::ShapePoint> =
            points.iter().map(|point| (point.x, point.y)).collect();
        for (x, y) in coursecraft_render::flatten_path(&screen_points, style, connector, false) {
            shaped.push(pos2(x, y));
        }
        painter.add(egui::Shape::line(shaped, stroke));
    } else {
        painter.add(egui::Shape::line(points.clone(), stroke));
    }
    for point in &points {
        painter.circle_filled(*point, 3.0, p.accent);
    }
}

/// Show the four connection sites on the object under or near the pointer while
/// a connector end is being dragged or a connector tool is armed.
pub(super) fn draw_connector_sites(
    editor: &Editor,
    painter: &Painter,
    t: &SlideTransform,
    ui: &Ui,
) {
    let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) else {
        return;
    };
    let connector_tool = matches!(
        editor.ui.placement_tool,
        Some(PlacementTool::Draw(
            DrawTool::ElbowConnector | DrawTool::CurvedConnector
        ))
    );
    let dragging = editor.ui.canvas_drag.as_ref().and_then(|drag| {
        if !matches!(drag.op, DragOp::PathPoint { .. }) {
            return None;
        }
        let is_connector = editor
            .session
            .course
            .slide(&editor.selection.slide)
            .and_then(|slide| slide.object(&drag.object_id))
            .is_some_and(|(object, _)| {
                matches!(&object.kind, ObjectKind::Path { path } if path.connector.is_some())
            });
        is_connector.then(|| drag.object_id.clone())
    });
    if !connector_tool && dragging.is_none() {
        return;
    }
    let exclude = dragging.as_deref();
    let Some((object_id, frame)) = connector_site_target(editor, t, pointer, exclude) else {
        return;
    };
    let alt = ui.input(|i| i.modifiers.alt);
    let highlight = connector_snap(editor, t, pointer, exclude, alt)
        .filter(|snap| snap.glue.object == object_id)
        .map(|snap| snap.glue.site());
    let p = coursecraft_render::palette(ui.ctx());
    for (site, point) in connector_sites(frame).into_iter().enumerate() {
        let screen = t.to_screen_pos(point);
        if !screen.x.is_finite() || !screen.y.is_finite() {
            continue;
        }
        #[allow(clippy::cast_possible_truncation)]
        let site = site as u8;
        if highlight == Some(site) {
            painter.circle_filled(screen, 5.0, p.accent);
            painter.circle_stroke(screen, 5.0, Stroke::new(1.0, p.accent_text));
        } else {
            painter.circle_filled(screen, 4.0, p.raised);
            painter.circle_stroke(screen, 4.0, Stroke::new(1.5, p.accent));
        }
    }
}

/// The frame `object_id` shows while a move/resize drag is in flight: the
/// drag preview for that object, or `orig` when it is not being dragged.
/// (Real items get their rect mutated by the drag pass; placeholders have
/// no item, so their hint and outline compute the preview here.)
fn live_drag_frame(
    editor: &Editor,
    t: &SlideTransform,
    current_pointer: Option<Pos2>,
    shift: bool,
    object_id: &str,
    orig: Rect,
) -> Rect {
    let Some(curr) = current_pointer else {
        return orig;
    };
    let Some(drag) = editor.ui.canvas_drag.as_ref() else {
        return orig;
    };
    if !matches!(drag.op, DragOp::Move | DragOp::Resize { .. })
        || !drag.frames.iter().any(|(id, _)| id == object_id)
    {
        return orig;
    }
    if drag.frames.len() == 1 {
        return compute_drag_frame(drag, curr, shift, t.scale());
    }
    let preview_bbox = compute_drag_frame(drag, curr, shift, t.scale());
    match drag
        .frames
        .iter()
        .find(|(id, _)| id == object_id)
        .map(|(id, frame)| (id.clone(), *frame))
    {
        Some((id, frame)) => scale_frames(drag.orig_frame, preview_bbox, &[(id, frame)])
            .into_iter()
            .next()
            .map_or(orig, |(_, rect)| rect),
        None => orig,
    }
}

/// The geometry-only item for a selected master placeholder (with its
/// live drag preview), or `None` when `id` is not one.
fn placeholder_selection_item(
    editor: &Editor,
    t: &SlideTransform,
    current_pointer: Option<Pos2>,
    ui: &Ui,
    id: &str,
) -> Option<DrawItem> {
    editor
        .session
        .course
        .slide(&editor.selection.slide)
        .and_then(|slide| slide.object(id))
        .and_then(|(object, _)| placeholder_item(object))
        .map(|mut synthesized| {
            let shift = ui.input(|i| i.modifiers.shift);
            synthesized.rect =
                live_drag_frame(editor, t, current_pointer, shift, id, synthesized.rect);
            synthesized
        })
}

#[allow(clippy::cognitive_complexity)]
pub(super) fn draw_handles_and_outline(
    editor: &Editor,
    painter: &Painter,
    t: &SlideTransform,
    items: &[DrawItem],
    current_pointer: Option<Pos2>,
    ui: &Ui,
) {
    let ids = editor.selection.ids();
    if ids.is_empty() {
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let accent_color = p.accent;

    let mut bbox: Option<Rect> = None;
    for id in &ids {
        // A selected master placeholder has no item: synthesize its
        // geometry (with the live drag preview) so it still gets an
        // outline and handles in Master View.
        let found = items.iter().find(|it| it.hit == Hit::Object(id.clone()));
        let synth_item: Option<DrawItem> = if found.is_none() {
            placeholder_selection_item(editor, t, current_pointer, ui, id)
        } else {
            None
        };
        let Some(item) = found.or(synth_item.as_ref()) else {
            continue;
        };
        let mut live_item;
        let active_item = if let Some(live_rect) = editor.ui.inline_edit_live_rect
            && editor.ui.inline_edit.as_ref().is_some_and(|edit| {
                edit.object == *id && edit.extra_id.is_none() && edit.cell.is_none()
            }) {
            live_item = item.clone();
            live_item.rect = live_rect;
            &live_item
        } else {
            item
        };
        let corners: Vec<Pos2> = coursecraft_render::item_corners(active_item)
            .into_iter()
            .map(|point| t.to_screen_pos(point))
            .collect();
        if corners.len() == 4 {
            if editor.ui.editing_state.is_some() {
                for i in 0..4 {
                    painter.add(egui::Shape::dashed_line(
                        &[corners[i], corners[(i + 1) % 4]],
                        Stroke::new(1.5, accent_color),
                        6.0,
                        4.0,
                    ));
                }
            } else {
                painter.add(egui::Shape::closed_line(
                    corners,
                    Stroke::new(2.0, accent_color),
                ));
            }
        }
        let bounds = coursecraft_render::item_bounds(active_item);
        bbox = Some(match bbox {
            Some(current) => current.union(bounds),
            None => bounds,
        });
    }
    let Some(bbox) = bbox else {
        return;
    };

    if ids.iter().any(|id| is_locked(editor, id)) {
        // Locked: outline and a lock marker, no handles to grab.
        let corner = t.to_screen_rect(bbox).left_top();
        let marker = Rect::from_min_size(corner + vec2(2.0, 2.0), vec2(16.0, 16.0));
        painter.rect_filled(marker, CornerRadius::same(3), accent_color);
        painter.text(
            marker.center(),
            Align2::CENTER_CENTER,
            coursecraft_render::Icon::Lock.codepoint().to_string(),
            FontId::new(11.0, egui::FontFamily::Name("phosphor".into())),
            Color32::WHITE,
        );
        return;
    }
    if ids.iter().any(|id| is_linked_spotlight(editor, id)) {
        // A linked spotlight's frame follows its targets: outlines only, no handles.
        return;
    }

    if editor.is_editing_custom_state()
        && let Some((extra_id, mut world_rect, mut world_rot)) =
            selected_state_extra_geometry(editor)
    {
        if let Some(live_rect) = editor.ui.inline_edit_live_rect
            && editor
                .ui
                .inline_edit
                .as_ref()
                .and_then(|edit| edit.extra_id.as_deref())
                == Some(extra_id.as_str())
        {
            world_rect = live_rect;
        }
        if let Some(drag) = editor.ui.canvas_drag.as_ref()
            && drag.object_id == extra_id
        {
            match &drag.op {
                DragOp::StateExtraMove | DragOp::StateExtraResize { .. } => {
                    if let Some(curr) = current_pointer {
                        let moved = (curr - drag.start_screen).length() >= 2.0;
                        if moved {
                            let shift = ui.input(|i| i.modifiers.shift);
                            world_rect = compute_drag_frame(drag, curr, shift, t.scale());
                        }
                    }
                }
                DragOp::StateExtraRotate {
                    centre,
                    start_angle,
                    orig_rotation,
                } => {
                    if let Some(curr) = current_pointer {
                        let current_angle = (curr.y - centre.y).atan2(curr.x - centre.x);
                        let mut degrees =
                            orig_rotation + (current_angle - start_angle).to_degrees();
                        if ui.input(|i| i.modifiers.shift) {
                            degrees = (degrees / 15.0).round() * 15.0;
                        }
                        world_rot = coursecraft_course::normalize_rotation(degrees);
                    }
                }
                _ => {}
            }
        }
        let extra_screen = t.to_screen_rect(world_rect);
        let extra_corners: Vec<Pos2> = [
            extra_screen.left_top(),
            extra_screen.right_top(),
            extra_screen.right_bottom(),
            extra_screen.left_bottom(),
        ]
        .into_iter()
        .map(|pt| rotate_point_2d(pt, extra_screen.center(), world_rot))
        .collect();
        painter.add(egui::Shape::closed_line(
            extra_corners,
            Stroke::new(2.0, accent_color),
        ));
        let centers = rotated_handle_centers(extra_screen, world_rot);
        let rot_handle = rotate_handle_center(extra_screen, world_rot);
        let top = rotated_handle_centers(extra_screen, world_rot)[1].1;
        painter.line_segment([top, rot_handle], Stroke::new(1.0, accent_color));
        painter.circle_filled(rot_handle, 6.0, Color32::WHITE);
        painter.circle_stroke(rot_handle, 6.0, Stroke::new(1.5, accent_color));
        for (_, c) in centers {
            let handle_rect = Rect::from_center_size(c, vec2(8.0, 8.0));
            painter.rect_filled(handle_rect, CornerRadius::ZERO, Color32::WHITE);
            painter.rect_stroke(
                handle_rect,
                CornerRadius::ZERO,
                Stroke::new(1.0, accent_color),
                StrokeKind::Middle,
            );
        }
        if editor.ui.canvas_drag.is_none()
            && editor.ui.placement_tool.is_none()
            && let Some(pos) = current_pointer
        {
            if Rect::from_center_size(rot_handle, vec2(14.0, 14.0)).contains(pos) {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            } else {
                for (h, c) in centers {
                    if Rect::from_center_size(c, vec2(HANDLE_HIT_PX, HANDLE_HIT_PX)).contains(pos) {
                        ui.ctx().set_cursor_icon(handle_cursor(h, world_rot));
                        break;
                    }
                }
            }
        }
        return;
    }

    let single_item_live: Option<DrawItem> = if editor.selection.is_multi() {
        None
    } else if let Some(id) = editor.selection.object.as_ref()
        && let Some(item) = items
            .iter()
            .find(|item| item.hit == Hit::Object(id.clone()))
            .cloned()
            .or_else(|| placeholder_selection_item(editor, t, current_pointer, ui, id))
    {
        let mut live = item;
        if let Some(live_rect) = editor.ui.inline_edit_live_rect
            && editor.ui.inline_edit.as_ref().is_some_and(|edit| {
                edit.object == *id && edit.extra_id.is_none() && edit.cell.is_none()
            })
        {
            live.rect = live_rect;
        }
        Some(live)
    } else {
        None
    };
    let single_item = single_item_live.as_ref();
    let screen_rect = t.to_screen_rect(bbox);
    let handle_size = 8.0;
    let centers = match single_item {
        Some(item) => rotated_handle_centers(t.to_screen_rect(item.rect), item.rotation),
        None => get_handle_centers(screen_rect),
    };
    let rotate_handle =
        single_item.map(|item| rotate_handle_center(t.to_screen_rect(item.rect), item.rotation));
    let handle_frame = single_item.map_or(bbox, |item| item.rect);
    let handle_rotation = single_item.map_or(0.0, |item| item.rotation);

    let path_visual = if !editor.selection.is_multi() {
        editor
            .selection
            .object
            .as_ref()
            .and_then(|id| {
                editor
                    .session
                    .course
                    .slide(&editor.selection.slide)
                    .and_then(|slide| slide.object(id))
                    .map(|(object, _)| (id.clone(), object))
            })
            .and_then(|(id, object)| match &object.kind {
                ObjectKind::Path { path } => Some((id, object, path)),
                _ => None,
            })
    } else {
        None
    };
    let editing_path = path_visual.as_ref().is_some_and(|(id, _, _)| {
        editor
            .ui
            .path_edit
            .as_ref()
            .is_some_and(|edit| &edit.object == id)
    });
    let two_point_path = path_visual
        .as_ref()
        .is_some_and(|(_, _, path)| path.points.len() == 2);
    let connector_path = path_visual
        .as_ref()
        .is_some_and(|(_, _, path)| path.connector.is_some());
    let suppress_box = two_point_path || connector_path;

    if !suppress_box {
        if let (Some(item), Some(handle)) = (single_item, rotate_handle) {
            let frame_screen = t.to_screen_rect(item.rect);
            let top = coursecraft_render::rotate_point(
                pos2(frame_screen.center().x, frame_screen.top()),
                frame_screen.center(),
                item.rotation,
            );
            if editor.ui.canvas_drag.is_none()
                && editor.ui.placement_tool.is_none()
                && editor.ui.format_painter.is_none()
                && current_pointer.is_some_and(|pos| {
                    Rect::from_center_size(handle, vec2(14.0, 14.0)).contains(pos)
                })
            {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
            painter.line_segment([top, handle], Stroke::new(1.0, accent_color));
            painter.circle_filled(handle, 6.0, Color32::WHITE);
            painter.circle_stroke(handle, 6.0, Stroke::new(1.5, accent_color));
        }

        if editor.ui.canvas_drag.is_none()
            && editor.ui.placement_tool.is_none()
            && editor.ui.format_painter.is_none()
            && let Some(pos) = current_pointer
        {
            for (h, c) in centers {
                if handle_on_line(h, handle_frame) {
                    continue;
                }
                let handle_rect = Rect::from_center_size(c, vec2(HANDLE_HIT_PX, HANDLE_HIT_PX));
                if handle_rect.contains(pos) {
                    ui.ctx().set_cursor_icon(handle_cursor(h, handle_rotation));
                    break;
                }
            }
        }

        for (h, c) in centers {
            if handle_on_line(h, handle_frame) {
                continue;
            }
            let handle_rect = Rect::from_center_size(c, vec2(handle_size, handle_size));
            painter.rect_filled(handle_rect, CornerRadius::ZERO, Color32::WHITE);
            painter.rect_stroke(
                handle_rect,
                CornerRadius::ZERO,
                Stroke::new(1.0, accent_color),
                StrokeKind::Middle,
            );
        }
    }

    if let Some((_, object, path)) = &path_visual
        && (editing_path || two_point_path || connector_path)
    {
        let selected = if editing_path {
            editor
                .ui
                .path_edit
                .as_ref()
                .and_then(|edit| edit.selected_point)
        } else {
            None
        };
        let last_index = path.points.len().saturating_sub(1);
        for (index, point) in path.points.iter().enumerate() {
            if !editing_path && connector_path && index != 0 && index != last_index {
                continue;
            }
            let centre = t.to_screen_pos(pos2(
                object.frame.x + point.x * object.frame.w,
                object.frame.y + point.y * object.frame.h,
            ));
            let glued = path.connector.is_some()
                && ((index == 0 && path.start_glue.is_some())
                    || (index == last_index && path.end_glue.is_some()));
            painter.circle_filled(
                centre,
                4.5,
                if glued { accent_color } else { Color32::WHITE },
            );
            let is_selected = selected == Some(index);
            painter.circle_stroke(
                centre,
                4.5,
                Stroke::new(
                    if is_selected { 2.0 } else { 1.2 },
                    if is_selected {
                        p.accent_text
                    } else {
                        accent_color
                    },
                ),
            );
            if is_selected {
                painter.circle_filled(centre, 2.0, accent_color);
            }
        }
        if editor.ui.canvas_drag.is_none()
            && editor.ui.placement_tool.is_none()
            && let Some(pos) = current_pointer
        {
            // Only the points drawn above can be dragged: a connector outside point
            // editing shows its two ends, so its middle points get no cursor.
            let over_point = path.points.iter().enumerate().any(|(index, point)| {
                if !editing_path && connector_path && index != 0 && index != last_index {
                    return false;
                }
                let centre = t.to_screen_pos(pos2(
                    object.frame.x + point.x * object.frame.w,
                    object.frame.y + point.y * object.frame.h,
                ));
                Rect::from_center_size(centre, vec2(12.0, 12.0)).contains(pos)
            });
            if over_point {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
        }
    }

    // Yellow diamonds for shape adjustment handles sit above the white resize
    // handles, so the smaller target wins where they overlap.
    if !editor.selection.is_multi()
        && !editor.is_editing_custom_state()
        && editor.ui.canvas_drag.is_none()
        && editor.ui.placement_tool.is_none()
        && editor.ui.format_painter.is_none()
        && let Some(pos) = current_pointer
        && let Some((_, column, _, _)) = crate::canvas::hit_test::table_border_hit(editor, t, pos)
    {
        ui.ctx().set_cursor_icon(if column {
            CursorIcon::ResizeColumn
        } else {
            CursorIcon::ResizeRow
        });
    }

    if !editor.selection.is_multi()
        && editor.ui.preview_state.is_none()
        && let Some(primary) = editor.selection.object.as_ref()
        && let Some(slide) = editor.session.course.slide(&editor.selection.slide)
        && let Some((obj, _)) = slide.object(primary)
        && let coursecraft_course::ObjectKind::Shape { shape, adjust, .. } = &obj.kind
        && coursecraft_course::shape_is_adjustable(*shape)
    {
        let hits = coursecraft_render::adjust_handles(*shape, obj.frame.w, obj.frame.h, adjust);
        for (index, (x, y)) in hits.iter().enumerate() {
            let center = t.to_screen_pos(pos2(obj.frame.x + x, obj.frame.y + y));
            let hit_rect = Rect::from_center_size(center, vec2(12.0, 12.0));
            if editor.ui.canvas_drag.is_none()
                && editor.ui.placement_tool.is_none()
                && current_pointer.is_some_and(|pos| hit_rect.contains(pos))
            {
                // An adjust handle moves along a path that depends on the shape, so it
                // takes the move hand rather than one fixed resize axis.
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
                egui::Tooltip::always_open(
                    ui.ctx().clone(),
                    painter.layer_id(),
                    Id::unique(("shape_adjust_tip", index)),
                    egui::PopupAnchor::Pointer,
                )
                .show(|ui| {
                    ui.label(coursecraft_render::adjust_handle_name(*shape, index));
                });
            }
            let diamond = vec![
                pos2(center.x, center.y - 6.0),
                pos2(center.x + 6.0, center.y),
                pos2(center.x, center.y + 6.0),
                pos2(center.x - 6.0, center.y),
            ];
            painter.add(egui::Shape::convex_polygon(
                diamond,
                p.adjust_handle,
                Stroke::new(1.0, p.app),
            ));
        }
    }

    if !editor.selection.is_multi()
        && let Some(primary) = editor.selection.object.as_ref()
        && let Some(slide) = editor.session.course.slide(&editor.selection.slide)
        && let Some((obj, _)) = slide.object(primary)
        && !obj.motion_paths.is_empty()
    {
        draw_motion_paths(editor, painter, t, obj, ui, current_pointer);
    }
}

/// The selected table cells: a translucent accent fill under an accent outline.
pub(super) fn draw_table_cell_range(
    editor: &Editor,
    painter: &Painter,
    t: &SlideTransform,
    ui: &Ui,
) {
    if editor.selection.is_multi() || editor.ui.editing_state.is_some() {
        return;
    }
    let Some(object) = editor.selection.object.as_deref().and_then(|id| {
        editor
            .session
            .course
            .slide(&editor.selection.slide)
            .and_then(|slide| slide.object(id))
            .map(|(object, _)| object)
    }) else {
        return;
    };
    // A cell being typed in shows its own editor instead.
    if editor
        .ui
        .inline_edit
        .as_ref()
        .is_some_and(|edit| edit.object == object.id && edit.cell.is_some())
    {
        return;
    }
    let Some(rect) = editor
        .ui
        .table_range(object)
        .and_then(|range| table_range_slide_rect(object, range))
    else {
        return;
    };
    let centre = pos2(
        object.frame.x + object.frame.w / 2.0,
        object.frame.y + object.frame.h / 2.0,
    );
    let corners: Vec<Pos2> = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ]
    .into_iter()
    .map(|corner| t.to_screen_pos(rotate_point_2d(corner, centre, object.rotation)))
    .collect();
    if !corners.iter().all(|c| c.x.is_finite() && c.y.is_finite()) {
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let fill = Color32::from_rgba_unmultiplied(p.accent.r(), p.accent.g(), p.accent.b(), 40);
    painter.add(egui::Shape::convex_polygon(
        corners,
        fill,
        Stroke::new(1.5, p.accent),
    ));
}

fn draw_dashed_line(
    painter: &Painter,
    p1: Pos2,
    p2: Pos2,
    stroke: Stroke,
    dash_len: f32,
    gap_len: f32,
) {
    let dir = p2 - p1;
    let total_len = dir.length();
    if total_len <= 0.0 {
        return;
    }
    let norm = dir / total_len;
    let mut dist = 0.0;
    while dist < total_len {
        let seg_end = (dist + dash_len).min(total_len);
        painter.line_segment([p1 + norm * dist, p1 + norm * seg_end], stroke);
        dist += dash_len + gap_len;
    }
}

/// A dashed line along `pts`, the dash pattern running on across the corners so
/// a curve split into short steps still reads as dashed.
fn draw_dashed_polyline(
    painter: &Painter,
    pts: &[Pos2],
    stroke: Stroke,
    dash_len: f32,
    gap_len: f32,
) {
    let period = dash_len + gap_len;
    if !(dash_len > 0.0 && period.is_finite()) {
        return;
    }
    // Distance into the current period where the next segment starts.
    let mut phase = 0.0_f32;
    // At most this many dash steps per path, however far a hostile path reaches.
    let mut budget: u32 = 20_000;
    for w in pts.windows(2) {
        let (p1, p2) = (w[0], w[1]);
        let dir = p2 - p1;
        let len = dir.length();
        if !(len.is_finite() && len > 0.0) {
            continue;
        }
        let norm = dir / len;
        let mut dist = 0.0_f32;
        while dist < len && budget > 0 {
            budget -= 1;
            let in_period = (phase + dist) % period;
            let next = if in_period < dash_len {
                let end = (dist + dash_len - in_period).min(len);
                painter.line_segment([p1 + norm * dist, p1 + norm * end], stroke);
                end
            } else {
                dist + (period - in_period)
            };
            // Float rounding on a huge segment must never stall the loop.
            if next <= dist {
                break;
            }
            dist = next;
        }
        phase = (phase + len) % period;
    }
}

fn draw_motion_paths(
    editor: &Editor,
    painter: &Painter,
    t: &SlideTransform,
    obj: &coursecraft_course::Object,
    ui: &Ui,
    current_pointer: Option<Pos2>,
) {
    let path_color = coursecraft_render::palette(ui.ctx()).success;

    for (path_idx, path) in obj.motion_paths.iter().enumerate() {
        // A relative path that follows another on the timeline starts where that one
        // leaves the object.
        let from =
            coursecraft_logic::timeline_path_from(&obj.motion_paths, path_idx, obj.frame).offset;
        let origin = pos2(obj.frame.x + from.0, obj.frame.y + from.1);
        // The path as it will be after the drag in progress: the dragged anchor
        // moves and its curve controls move with it, as `object.update_motion_path`
        // does on release.
        let mut preview = path.clone();
        for (idx, pt) in path.points.iter().enumerate() {
            let mut pt_coords = *pt;
            if let Some(ref drag) = editor.ui.canvas_drag
                && let DragOp::MotionPathPoint {
                    ref path_id,
                    point_index,
                    relative,
                    obj_origin,
                    press_offset,
                    ..
                } = drag.op
                && path_id == &path.id
                && point_index == idx
                && let Some(cur_pos) = current_pointer
                && (cur_pos - drag.start_screen).length() >= 3.0
            {
                let slide_pos = t.to_slide_pos(cur_pos) + press_offset;
                if relative {
                    pt_coords.x = slide_pos.x - obj_origin.x;
                    pt_coords.y = slide_pos.y - obj_origin.y;
                } else {
                    pt_coords.x = slide_pos.x;
                    pt_coords.y = slide_pos.y;
                }
            }
            if let Some(p) = preview.points.get_mut(idx) {
                *p = pt_coords;
            }
        }
        preview.controls = path.controls_for_points(&preview.points);
        if let (Some(drag), Some(pointer)) = (editor.ui.canvas_drag.as_ref(), current_pointer)
            && let Some(bent) = super::motion_handles::dragged_controls(drag, path, t, pointer)
        {
            preview.controls = bent;
        }

        let to_screen = |pt: &coursecraft_course::Point| {
            let slide_pos = if path.relative {
                pos2(origin.x + pt.x, origin.y + pt.y)
            } else {
                pos2(pt.x, pt.y)
            };
            t.to_screen_pos(slide_pos)
        };
        let line: Vec<Pos2> = preview.flattened().iter().map(to_screen).collect();
        draw_dashed_polyline(painter, &line, Stroke::new(2.0, path_color), 6.0, 4.0);
        super::motion_handles::draw(
            painter,
            t,
            obj,
            &preview,
            super::motion_handles::path_origin(obj, path_idx),
            path_color,
            current_pointer,
        );
        let screen_pts: Vec<Pos2> = preview.points.iter().map(to_screen).collect();

        for (idx, &s_pt) in screen_pts.iter().enumerate() {
            let handle_rect = Rect::from_center_size(s_pt, vec2(8.0, 8.0));
            if let Some(pos) = current_pointer
                && handle_rect.contains(pos)
                && !(path.relative && idx == 0)
            {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            painter.circle_filled(s_pt, 4.0, Color32::WHITE);
            painter.circle_stroke(s_pt, 4.0, Stroke::new(1.5, path_color));
        }
    }
}

pub(super) fn show_edit_state_banner(editor: &mut Editor, ui: &mut Ui) {
    editor.ui.edit_state_dim_toggle_rect = None;
    let Some(session) = editor.ui.editing_state.clone() else {
        return;
    };
    let p = coursecraft_render::palette(ui.ctx());
    let (object_label, has_overrides) = editor
        .session
        .course
        .slide(&session.slide_id)
        .and_then(|slide| Some((slide, slide.object(&session.object_id)?.0)))
        .map_or_else(
            || (session.object_id.clone(), false),
            |(slide, obj)| {
                let label = crate::triggers::object_name(slide, &obj.id);
                let has = session.is_custom()
                    && obj
                        .states
                        .iter()
                        .find(|st| st.name == session.state_name)
                        .is_some_and(crate::states::state_has_overrides);
                (label, has)
            },
        );

    let mut do_reset = false;
    let mut do_done = false;
    let display_state = if session.is_normal() {
        std::borrow::Cow::Borrowed(crate::tc!("object state", "Normal"))
    } else {
        crate::states::state_label(&session.state_name)
    };
    let banner_title = craft_i18n::fmt(
        tl!("Editing state \u{201c}{state}\u{201d} of {object}"),
        &[("state", &display_state), ("object", &object_label)],
    );
    let show_title = |ui: &mut Ui| {
        ui.label(
            RichText::new(
                coursecraft_render::Icon::SlidersHorizontal
                    .codepoint()
                    .to_string(),
            )
            .font(FontId::new(15.0, egui::FontFamily::Name("phosphor".into())))
            .color(p.accent),
        );
        ui.add(egui::Label::new(RichText::new(&banner_title).strong().color(p.text)).truncate());
    };
    let show_reset = |ui: &mut Ui, do_reset: &mut bool| {
        let reset_btn = ui
            .add_enabled(
                has_overrides,
                egui::Button::new(tl!("Reset overrides")).min_size(vec2(0.0, 24.0)),
            )
            .on_disabled_hover_text(tl!("No overrides to reset"));
        if reset_btn.clicked() {
            *do_reset = true;
        }
    };
    let show_dim_toggle = |editor: &mut Editor, ui: &mut Ui| {
        let dim_resp = crate::widgets::checkbox(
            ui,
            &mut editor.ui.dim_other_objects_in_edit_state,
            tl!("Dim other objects"),
        );
        editor.ui.edit_state_dim_toggle_rect = Some(dim_resp.rect);
    };

    egui::Frame::NONE
        .fill(p.accent.gamma_multiply(0.12))
        .stroke(Stroke::new(1.0, p.accent))
        .inner_margin(egui::Margin::symmetric(
            coursecraft_render::PANEL_MARGIN as i8,
            2,
        ))
        .show(ui, |ui| {
            let narrow = ui.available_width() < 480.0;
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 32.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    if crate::primary_button_sized(ui, tl!("Done editing"), true, "", 32.0)
                        .clicked()
                    {
                        do_done = true;
                    }
                    if !narrow {
                        show_reset(ui, &mut do_reset);
                        show_dim_toggle(editor, ui);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        show_title(ui);
                    });
                },
            );
            if narrow {
                ui.horizontal_wrapped(|ui| {
                    show_dim_toggle(editor, ui);
                    show_reset(ui, &mut do_reset);
                });
            }
        });

    if do_reset && session.is_custom() {
        editor.run(
            "object.patch_state",
            serde_json::json!({
                "slide": session.slide_id,
                "object": session.object_id,
                "name": session.state_name,
                "reset_all": true,
            }),
        );
    }
    if do_done {
        editor.exit_edit_state();
    }
}

/// Each selected spotlight's holes outlined with a dashed line, and a thin connector from
/// each hole to the target it follows. A click on the outline picks the spotlight
/// (`hit_test::pick_spotlight_outline`).
pub(super) fn draw_spotlight_outlines(
    editor: &Editor,
    painter: &Painter,
    t: &SlideTransform,
    ui: &Ui,
) {
    let selected = editor.selection.ids();
    if selected.is_empty() {
        return;
    }
    let outlines = spotlight_outlines(
        &editor.session.course,
        &editor.selection,
        Some(&selected),
        t.scale() * painter.pixels_per_point(),
    );
    if outlines.is_empty() {
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let stroke = Stroke::new(1.5, p.accent);
    let thin = Stroke::new(1.0, p.accent);
    for outline in outlines {
        let mut screen: Vec<Pos2> = outline
            .contour
            .iter()
            .map(|pt| t.to_screen_pos(*pt))
            .filter(|pt| pt.is_finite())
            .collect();
        if let Some(&first) = screen.first() {
            screen.push(first);
            draw_dashed_polyline(painter, &screen, stroke, 6.0, 4.0);
        }
        // Connector: from the top of the hole to the top of its target.
        let Some(target) = outline.target else {
            continue;
        };
        let Some(top) = screen.iter().copied().min_by(|a, b| a.y.total_cmp(&b.y)) else {
            continue;
        };
        let to = t.to_screen_pos(target.center_top());
        if to.is_finite() && (to - top).length() > 0.5 {
            painter.line_segment([top, to], thin);
            painter.circle_filled(to, 2.0, p.accent);
        }
    }
}

/// Resolved visual style for a placeholder's canvas prompt label.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlaceholderPromptStyle {
    pub(crate) family: Option<String>,
    pub(crate) weight: u16,
    pub(crate) italic: bool,
    pub(crate) px: f32,
    pub(crate) color: Color32,
}

/// Computes the font family, weight, italic flag, screen pixel size, and muted
/// colour for a placeholder's prompt label from its own text style.
pub(crate) fn placeholder_prompt_style(
    object: &coursecraft_course::Object,
    scale: f32,
    fallback_color: Color32,
) -> PlaceholderPromptStyle {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    match &object.kind {
        ObjectKind::Text { style, .. } => {
            let raw_size = if style.size.is_finite() && style.size > 0.0 {
                style.size
            } else {
                18.0
            };
            let px = (raw_size * scale).clamp(6.0, 200.0);
            let weight = coursecraft_course::effective_weight(style.bold, style.weight);
            let base_color =
                coursecraft_render::parse_color(&style.color).unwrap_or(fallback_color);
            let family = (!style.font.trim().is_empty()).then(|| style.font.clone());
            PlaceholderPromptStyle {
                family,
                weight,
                italic: style.italic,
                px,
                color: base_color.gamma_multiply(0.55),
            }
        }
        _ => PlaceholderPromptStyle {
            family: None,
            weight: 400,
            italic: false,
            px: (18.0 * scale).clamp(coursecraft_render::SIZE_BODY, 48.0),
            color: fallback_color.gamma_multiply(0.55),
        },
    }
}

/// Where a placeholder's "Click to add…" prompt goes on screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PromptPlacement {
    pub rect: Rect,
    pub halign: egui::Align,
    pub valign: egui::Align,
}

/// A text placeholder's prompt follows its text box: the frame less its insets, its
/// horizontal and vertical alignment, so filling it puts typed text where the prompt
/// was (GitHub #37). Picture, media and other placeholders centre the prompt.
pub(crate) fn placeholder_prompt_placement(
    object: &coursecraft_course::Object,
    rect: Rect,
    scale: f32,
) -> PromptPlacement {
    let ObjectKind::Text { style, .. } = &object.kind else {
        return PromptPlacement {
            rect,
            halign: egui::Align::Center,
            valign: egui::Align::Center,
        };
    };
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let inner = style.insets.map_or(rect, |ins| {
        let side = |v: f32, limit: f32| (v.max(0.0) * scale).min(limit * 0.45);
        Rect::from_min_max(
            pos2(
                rect.left() + side(ins.left, rect.width()),
                rect.top() + side(ins.top, rect.height()),
            ),
            pos2(
                rect.right() - side(ins.right, rect.width()),
                rect.bottom() - side(ins.bottom, rect.height()),
            ),
        )
    });
    let inner = if inner.is_positive() { inner } else { rect };
    let halign = match style.align {
        coursecraft_course::Align::Left | coursecraft_course::Align::Justify => egui::Align::Min,
        coursecraft_course::Align::Center => egui::Align::Center,
        coursecraft_course::Align::Right => egui::Align::Max,
    };
    let valign = match style.valign {
        coursecraft_course::VAlign::Top => egui::Align::Min,
        coursecraft_course::VAlign::Middle => egui::Align::Center,
        coursecraft_course::VAlign::Bottom => egui::Align::Max,
    };
    PromptPlacement {
        rect: inner,
        halign,
        valign,
    }
}

/// Dashed placeholder hints: in Master View each placeholder on the master being
/// edited shows its kind label; on a slide using a master, each placeholder the
/// slide has not filled shows its click hint. Placeholders the slide has filled
/// (an object with the same id) draw nothing here — the filled object draws.
pub(super) fn draw_placeholder_hints(
    editor: &Editor,
    course: &coursecraft_course::Course,
    painter: &Painter,
    t: &SlideTransform,
    ui: &Ui,
    hovered_border: Option<&str>,
) {
    let Some(slide) = course.slide(&editor.selection.slide) else {
        return;
    };
    let p = coursecraft_render::palette(ui.ctx());
    let stroke = Stroke::new(1.5, p.accent);
    let draw_one = |object: &coursecraft_course::Object,
                    frame: coursecraft_course::Rect,
                    label: &str| {
        let slide_rect = Rect::from_min_size(pos2(frame.x, frame.y), vec2(frame.w, frame.h));
        let rect = t.to_screen_rect(slide_rect);
        if !rect.is_finite() || !rect.is_positive() {
            return;
        }
        if !editor.ui.master_view
            && editor.ui.selected_placeholder.as_deref() == Some(object.id.as_str())
        {
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(2.0, p.accent),
                egui::StrokeKind::Inside,
            );
            for corner in [
                rect.left_top(),
                rect.right_top(),
                rect.left_bottom(),
                rect.right_bottom(),
            ] {
                painter.rect_filled(
                    Rect::from_center_size(corner, egui::Vec2::splat(5.0)),
                    0.0,
                    p.accent,
                );
            }
        } else if hovered_border == Some(object.id.as_str()) {
            draw_dashed_rect(painter, rect, Stroke::new(2.0, p.accent));
        } else {
            draw_dashed_rect(painter, rect, stroke);
        }
        let clip = painter.clip_rect().intersect(rect);
        if !clip.is_positive() {
            return;
        }
        let prompt = placeholder_prompt_style(object, t.scale(), p.text);
        // Placeholder hints are interface text, not slide content: draw them with
        // the editor's UI font family (Inter + Google Sans fallback) so Indic and
        // Arabic scripts shape properly on web without changing published output.
        let family = if prompt.weight >= 700 {
            if prompt.italic {
                egui::FontFamily::Name("ui-bold-italic".into())
            } else {
                egui::FontFamily::Name("ui-bold".into())
            }
        } else if prompt.weight >= 600 {
            egui::FontFamily::Name("ui-semibold".into())
        } else if prompt.weight >= 500 {
            egui::FontFamily::Name("ui-medium".into())
        } else if prompt.italic {
            egui::FontFamily::Name("ui-italic".into())
        } else {
            egui::FontFamily::Proportional
        };
        let font = egui::FontId::new(prompt.px, family);
        let slant = prompt.italic && (500..700).contains(&prompt.weight);
        let clipped = painter.with_clip_rect(clip);
        // The prompt sits where typed text will go: a text placeholder's own alignment
        // and insets (GitHub #37); other placeholders centre it.
        let place = placeholder_prompt_placement(object, rect, t.scale());
        let max_w = (place.rect.width() - 8.0).max(1.0);
        let mut job = egui::text::LayoutJob::simple(label.to_owned(), font, prompt.color, max_w);
        job.halign = place.halign;
        if slant {
            for section in &mut job.sections {
                section.format.italics = true;
            }
        }
        let galley = clipped.layout_job(job);
        let x = match place.halign {
            egui::Align::Min => place.rect.left(),
            egui::Align::Center => place.rect.center().x,
            egui::Align::Max => place.rect.right(),
        };
        let h = galley.size().y;
        let y = match place.valign {
            egui::Align::Min => place.rect.top(),
            egui::Align::Center => (place.rect.center().y - h * 0.5).max(place.rect.top()),
            egui::Align::Max => (place.rect.bottom() - h).max(place.rect.top()),
        };
        clipped.galley(pos2(x, y), galley, prompt.color);
    };
    if editor.ui.master_view {
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let shift = ui.input(|i| i.modifiers.shift);
        for object in &slide.objects {
            if object.editor_hidden {
                continue;
            }
            if let Some(kind) = object.placeholder {
                let label = match kind {
                    coursecraft_course::PlaceholderKind::Text => tl!("Text placeholder"),
                    coursecraft_course::PlaceholderKind::Picture => tl!("Picture placeholder"),
                    coursecraft_course::PlaceholderKind::Media => tl!("Media placeholder"),
                    coursecraft_course::PlaceholderKind::Content => tl!("Content placeholder"),
                    coursecraft_course::PlaceholderKind::Title => tl!("Title placeholder"),
                };
                let frame = object.frame;
                let rect = Rect::from_min_size(pos2(frame.x, frame.y), vec2(frame.w, frame.h));
                let live = live_drag_frame(editor, t, pointer, shift, &object.id, rect);
                draw_one(
                    object,
                    coursecraft_course::Rect {
                        x: live.min.x,
                        y: live.min.y,
                        w: live.width(),
                        h: live.height(),
                    },
                    label,
                );
            }
        }
        return;
    }
    // Editing a slide layer: base-layer placeholder hints stay off the
    // layer canvas (and must not intercept its clicks).
    if editor.selection.layer.is_some() {
        return;
    }
    // The slide's layout and its parent master (a layout's placeholder replaces the
    // parent's of the same id); nothing when the slide hides master graphics.
    let claimed = course.question_claimed_placeholder_ids(slide);
    for object in course.slide_placeholders(slide) {
        if claimed.contains(&object.id) {
            continue;
        }
        let Some(kind) = object.placeholder else {
            continue;
        };
        if object.editor_hidden || slide.place_is_filled(&object.id) {
            continue;
        }
        let label = match kind {
            coursecraft_course::PlaceholderKind::Text => tl!("Click to add text"),
            coursecraft_course::PlaceholderKind::Picture => tl!("Click to add picture"),
            coursecraft_course::PlaceholderKind::Media => tl!("Click to add media"),
            coursecraft_course::PlaceholderKind::Content => tl!("Click to add content"),
            coursecraft_course::PlaceholderKind::Title => tl!("Click to add title"),
        };
        draw_one(object, object.frame, label);
    }
    // The empty text boxes a basic layout starts with say what they are for, as places do.
    for object in &slide.objects {
        let blank = matches!(&object.kind, ObjectKind::Text { text, runs, .. }
            if text.is_empty() && runs.iter().all(|run| run.text.is_empty()));
        if !blank
            || object.editor_hidden
            || object.place.is_some()
            || !matches!(object.name.as_str(), "Title" | "Text" | "Text 2")
            || course
                .all_slide_placeholders(slide)
                .iter()
                .any(|place| place.id == object.id)
            || editor
                .ui
                .inline_edit
                .as_ref()
                .is_some_and(|edit| edit.object == object.id)
        {
            continue;
        }
        let label = if object.name == "Title" {
            tl!("Click to add title")
        } else {
            tl!("Click to add text")
        };
        draw_one(object, object.frame, label);
    }
}

/// The open content-placeholder choice (text or picture) as a small menu at the
/// click point. Choosing runs the fill (text now, picture through the picker);
/// clicking away or pressing Escape closes it without filling.
pub(super) fn draw_placeholder_choice(editor: &mut Editor, ui: &Ui) {
    let Some(choice) = editor.ui.placeholder_choice.clone() else {
        return;
    };
    // Stale choices (slide changed, placeholder filled or gone) close quietly.
    let still_open = editor.selection.slide == choice.slide
        && !editor.ui.master_view
        && editor
            .session
            .course
            .play_slide(&choice.slide)
            .is_some_and(|slide| {
                editor.selection.layer.is_none()
                    && !slide.place_is_filled(&choice.placeholder)
                    && !editor
                        .session
                        .course
                        .question_claimed_placeholder_ids(slide)
                        .contains(&choice.placeholder)
                    && editor
                        .session
                        .course
                        .slide_placeholders(slide)
                        .iter()
                        .any(|object| object.id == choice.placeholder)
            });
    if !still_open {
        editor.ui.placeholder_choice = None;
        return;
    }
    let mut picked: Option<coursecraft_course::PlaceholderKind> = None;
    let mut cancel = false;
    let inner = egui::Area::new(Id::unique("placeholder_choice"))
        .fixed_pos(choice.pos)
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                if ui.button(tl!("Add text")).clicked() {
                    picked = Some(coursecraft_course::PlaceholderKind::Text);
                }
                if ui.button(tl!("Add picture")).clicked() {
                    picked = Some(coursecraft_course::PlaceholderKind::Picture);
                }
            });
        });
    let pass = ui.ctx().cumulative_pass_nr();
    if choice.pass == 0 && pass != 0 {
        if let Some(open) = editor.ui.placeholder_choice.as_mut() {
            open.pass = pass;
        }
    } else if ui.input(|i| {
        i.pointer.primary_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|pos| !inner.response.rect.contains(pos))
    }) {
        cancel = true;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        cancel = true;
    }
    if let Some(kind) = picked {
        editor.ui.placeholder_choice = None;
        super::hit_test::start_placeholder_fill_choice(
            editor,
            &choice.slide,
            &choice.placeholder,
            kind,
        );
    } else if cancel {
        editor.ui.placeholder_choice = None;
    }
}

pub(super) fn draw_dashed_rect(painter: &Painter, rect: Rect, stroke: Stroke) {
    draw_dashed_line(painter, rect.left_top(), rect.right_top(), stroke, 6.0, 4.0);
    draw_dashed_line(
        painter,
        rect.right_top(),
        rect.right_bottom(),
        stroke,
        6.0,
        4.0,
    );
    draw_dashed_line(
        painter,
        rect.right_bottom(),
        rect.left_bottom(),
        stroke,
        6.0,
        4.0,
    );
    draw_dashed_line(
        painter,
        rect.left_bottom(),
        rect.left_top(),
        stroke,
        6.0,
        4.0,
    );
}

fn draw_dashed_ellipse(painter: &Painter, center: Pos2, radius: egui::Vec2, stroke: Stroke) {
    let steps = coursecraft_render::paint::ellipse_segment_count(
        radius.x.max(radius.y) * painter.pixels_per_point(),
    );
    let mut points: Vec<_> = (0..steps)
        .map(|i| {
            let angle = (i as f32) * std::f32::consts::TAU / (steps as f32);
            pos2(
                center.x + radius.x * angle.cos(),
                center.y + radius.y * angle.sin(),
            )
        })
        .collect();
    if let Some(&first) = points.first() {
        points.push(first);
        draw_dashed_polyline(painter, &points, stroke, 6.0, 4.0);
    }
}

pub(super) fn draw_hotspot_regions(
    editor: &Editor,
    painter: &Painter,
    t: &SlideTransform,
    q: &coursecraft_course::Question,
    ui: &Ui,
    current_pointer: Option<Pos2>,
) {
    let scale = t.scale();
    let shift_held = ui.input(|i| i.modifiers.shift);
    let p = coursecraft_render::palette(ui.ctx());

    for region in &q.regions {
        let is_selected = editor.ui.question.selected_region.as_deref() == Some(&region.id);
        let orig_rect = Rect::from_min_size(pos2(region.x, region.y), vec2(region.w, region.h));

        let current_rect = if let Some(ref drag) = editor.ui.canvas_drag
            && drag.object_id == region.id
            && matches!(drag.op, DragOp::RegionMove | DragOp::RegionResize(_))
        {
            let curr_screen = current_pointer.unwrap_or(drag.start_screen);
            let delta = curr_screen - drag.start_screen;
            if delta.length() >= 3.0 {
                compute_drag_frame(drag, curr_screen, shift_held, scale)
            } else {
                orig_rect
            }
        } else {
            orig_rect
        };

        let screen_rect = t.to_screen_rect(current_rect);
        let color = if region.correct {
            p.success
        } else {
            p.text_tertiary
        };

        match region.shape {
            HotspotShape::Rect => {
                draw_dashed_rect(painter, screen_rect, Stroke::new(2.0, color));
            }
            HotspotShape::Ellipse => {
                draw_dashed_ellipse(
                    painter,
                    screen_rect.center(),
                    vec2(screen_rect.width() * 0.5, screen_rect.height() * 0.5),
                    Stroke::new(2.0, color),
                );
            }
        }

        if is_selected {
            let handle_size = 8.0;
            let centers = get_handle_centers(screen_rect);

            if editor.ui.canvas_drag.is_none()
                && editor.ui.placement_tool.is_none()
                && let Some(pos) = current_pointer
            {
                for (h, c) in centers {
                    let handle_rect = Rect::from_center_size(c, vec2(handle_size, handle_size));
                    if handle_rect.contains(pos) {
                        let cursor = match h {
                            ResizeHandle::TopLeft | ResizeHandle::BottomRight => {
                                CursorIcon::ResizeNwSe
                            }
                            ResizeHandle::TopRight | ResizeHandle::BottomLeft => {
                                CursorIcon::ResizeNeSw
                            }
                            ResizeHandle::Top | ResizeHandle::Bottom => CursorIcon::ResizeVertical,
                            ResizeHandle::Left | ResizeHandle::Right => {
                                CursorIcon::ResizeHorizontal
                            }
                        };
                        ui.ctx().set_cursor_icon(cursor);
                        break;
                    }
                }
            }

            for (_, c) in centers {
                let handle_rect = Rect::from_center_size(c, vec2(handle_size, handle_size));
                painter.rect_filled(handle_rect, CornerRadius::ZERO, Color32::WHITE);
                painter.rect_stroke(
                    handle_rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.0, color),
                    StrokeKind::Middle,
                );
            }
        }
    }
}

/// Whether the slide has an empty place with a "Click to add…" prompt of its own.
pub(super) fn slide_invites_content(
    course: &coursecraft_course::Course,
    slide: &coursecraft_course::Slide,
) -> bool {
    let claimed = course.question_claimed_placeholder_ids(slide);
    course.slide_placeholders(slide).iter().any(|place| {
        place.placeholder.is_some()
            && !place.editor_hidden
            && !claimed.contains(&place.id)
            && !slide.place_is_filled(&place.id)
    })
}

/// The card on a slide or layer with nothing on it and no places to fill.
pub(super) fn draw_empty_slide_hint(editor: &mut Editor, ui: &mut Ui, t: &SlideTransform) {
    let p = coursecraft_render::palette(ui.ctx());
    let s_rect = t.slide_rect();
    let hint_w = 340.0f32.min(s_rect.width() - 32.0);
    let hint_h = 84.0f32;
    let hint_rect = Rect::from_center_size(s_rect.center(), vec2(hint_w, hint_h));

    // The hint sits on a raised pill with a border so it reads on any slide
    // background, light or dark, photo or flat colour.
    ui.painter().rect(
        hint_rect,
        CornerRadius::same(8),
        p.raised,
        Stroke::new(1.0, p.border_strong),
        egui::StrokeKind::Inside,
    );

    let mut child =
        ui.new_child(egui::UiBuilder::new().max_rect(hint_rect.shrink2(vec2(8.0, 8.0))));
    child.vertical_centered(|ui| {
        ui.label(
            RichText::new(if editor.selection.layer.is_some() {
                tl!("Add something to this layer")
            } else {
                tl!("Add something to this slide")
            })
            .size(coursecraft_render::SIZE_BODY)
            .color(p.text_secondary),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let btn_total_w = 3.0 * 68.0 + 2.0 * 12.0;
            let pad = ((ui.available_width() - btn_total_w) * 0.5).max(0.0);
            ui.add_space(pad);

            // No frame at rest; the theme's hover fill shows on hover.
            let hint_button = |icon: coursecraft_render::Icon, label: &str| {
                egui::Button::new(
                    coursecraft_render::icon_text(icon, label)
                        .size(coursecraft_render::SIZE_BODY)
                        .color(p.text),
                )
                .frame_when_inactive(false)
            };

            if ui
                .add(hint_button(coursecraft_render::Icon::TextT, tl!("Text")))
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                crate::toolbar::insert_text_box(editor);
            }

            if ui
                .add(hint_button(coursecraft_render::Icon::Shapes, tl!("Shape")))
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                crate::toolbar::insert_rectangle(editor);
            }

            if ui
                .add(hint_button(coursecraft_render::Icon::Image, tl!("Image")))
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                let mut reqs = Vec::new();
                crate::toolbar::insert_image(editor, &mut reqs);
                editor.pending_requests.extend(reqs);
            }
        });
    });
}
