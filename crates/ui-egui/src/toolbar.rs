//! Keynote-style editor toolbar.
//!
//! Provides the 52 px toolbar panel below the menu row:
//! - Left: Add Slide (with caret dropdown for New slide/scene/layer) and Preview;
//! - Centre: Text, Shape (dropdown), Image, Media (dropdown), Button, Question, Trigger;
//! - Right: Undo, Redo, thin separator, and Properties tab toggles (Object, Animations, Slide).
//!
//! Shares actions with the menu bar and navigator.

use coursecraft_course::ShapeKind;
use coursecraft_render::Icon;
use egui::{Align, Layout, Rect, Ui, UiBuilder, pos2, vec2};

use crate::menu::tooltip_with_shortcut;
use crate::shortcuts::{ShortcutAction, shortcut_for_action, shortcut_for_command};
use crate::{DrawTool, Editor, EditorRequest, PlacementTool, PropertiesTab, widgets};

pub const TOOLBAR_HEIGHT: f32 = 52.0;

// ----------------------------------------------------------------------------
// Shared editor actions
// ----------------------------------------------------------------------------

/// Name for the next slide added from the editor: `Slide {count + 1}`.
#[must_use]
pub fn next_slide_title(course: &coursecraft_course::Course) -> String {
    format!("Slide {}", course.slides().count().saturating_add(1))
}

/// Add a new slide to the current or first scene, after current selection if any.
pub fn add_new_slide(editor: &mut Editor) {
    if editor.ui.master_view {
        editor.set_status(tl!("Not available in slide masters"));
        return;
    }
    let scene_id = editor
        .session
        .course
        .scenes
        .iter()
        .find(|sc| sc.slides.iter().any(|s| s.id == editor.selection.slide))
        .map(|sc| sc.id.clone())
        .or_else(|| editor.session.course.scenes.first().map(|s| s.id.clone()));
    if let Some(sc_id) = scene_id {
        let mut params = serde_json::json!({
            "scene": sc_id,
            "title": next_slide_title(&editor.session.course),
        });
        if !editor.selection.slide.is_empty() {
            params["after"] = serde_json::json!(editor.selection.slide);
        }
        editor.run("slide.add", params);
    }
}

/// Add a new scene to the course.
///
/// The new scene starts with one slide, which becomes the selection, so
/// New Slide (toolbar, Ctrl+M) then keeps adding to this scene. Scene and
/// slide are one undo step.
pub fn add_new_scene(editor: &mut Editor) {
    if editor.ui.master_view {
        editor.set_status(tl!("Not available in slide masters"));
        return;
    }
    let course = &editor.session.course;
    let scene_id = first_free_id("scene", course.scenes.iter().map(|sc| sc.id.as_str()));
    let slide_id = first_free_id("slide", course.all_slide_ids());
    let title = next_slide_title(course);
    editor.run_batch(&[
        (
            "scene.add".to_owned(),
            serde_json::json!({ "id": scene_id }),
        ),
        (
            "slide.add".to_owned(),
            serde_json::json!({ "id": slide_id, "scene": scene_id, "title": title }),
        ),
    ]);
}

/// The first `prefix<N>` not in `taken`.
fn first_free_id<'a>(prefix: &str, taken: impl Iterator<Item = &'a str>) -> String {
    let taken: std::collections::BTreeSet<&str> = taken.collect();
    (1u64..)
        .map(|n| format!("{prefix}{n}"))
        .find(|id| !taken.contains(id.as_str()))
        .unwrap_or_else(|| prefix.to_owned())
}

/// Add a new layer to the currently selected slide.
pub fn add_new_layer(editor: &mut Editor) {
    if editor.ui.master_view {
        editor.set_status(tl!("Not available in slide masters"));
        return;
    }
    if !editor.selection.slide.is_empty() {
        editor.run(
            "layer.add",
            serde_json::json!({ "slide": editor.selection.slide }),
        );
    }
}

fn arm_placement_tool(editor: &mut Editor, tool: PlacementTool) {
    if editor.ui.inline_edit.is_some() {
        crate::canvas::commit_inline_edit(editor);
    }
    editor.ui.placement_tool = Some(tool);
}

/// Arm the text box placement tool.
pub fn insert_text_box(editor: &mut Editor) {
    arm_placement_tool(editor, PlacementTool::TextBox);
}

/// Insert a 3x3 table centred on the slide.
pub fn insert_table(editor: &mut Editor) {
    insert_table_sized(editor, 3, 3);
}

/// Insert a table of `row_count` × `column_count` cells centred on the slide.
pub fn insert_table_sized(editor: &mut Editor, row_count: usize, column_count: usize) {
    if editor.ui.master_view {
        editor.set_status(tl!("Not available in slide masters"));
        return;
    }
    let size = editor.session.course.slide_size;
    let width = (size.w as f32 * 0.6).clamp(120.0, 900.0);
    let height = (size.h as f32 * 0.4).clamp(90.0, 500.0);
    let frame = coursecraft_course::Rect {
        x: ((size.w as f32 - width) * 0.5).max(0.0),
        y: ((size.h as f32 - height) * 0.5).max(0.0),
        w: width,
        h: height,
    };
    let (row_count, column_count) = (row_count.clamp(1, 20), column_count.clamp(1, 20));
    let columns = vec![1.0 / column_count as f32; column_count];
    let rows = (0..row_count)
        .map(|_| coursecraft_course::TableRow {
            height: 1.0 / row_count as f32,
            cells: vec![coursecraft_course::TableCell::default(); column_count],
        })
        .collect();
    // A new table starts styled: a solid header and banded rows in the theme accent.
    let kind = coursecraft_course::ObjectKind::Table {
        columns,
        rows,
        borders: coursecraft_course::TableBorders::default(),
        header_row: true,
        plain_header: false,
        total_row: false,
        first_column: false,
        last_column: false,
        banded_rows: true,
        banded_columns: false,
        style: Some(coursecraft_course::TableStyle {
            preset: coursecraft_course::TablePreset::Medium2,
            color: editor.session.course.theme.accent.clone(),
        }),
    };
    let Ok(kind) = serde_json::to_value(kind) else {
        return;
    };
    let result = editor.run(
        "object.add",
        serde_json::json!({
            "slide": editor.selection.slide,
            "layer": editor.selection.layer,
            "kind": kind,
            "frame": frame,
        }),
    );
    if let Some(id) = result
        .as_ref()
        .and_then(|value| value.get("id"))
        .and_then(serde_json::Value::as_str)
    {
        editor.selection.set_many([id.to_owned()]);
        editor.ui.set_table_cell(Some((0, 0)));
        // Typing fills the highlighted cell.
        editor.ui.last_active_area = crate::ActiveArea::Canvas;
        editor.ui.timeline.focused = false;
    }
}

/// Insert an editable data chart of `chart_kind` centred on the slide, and show its settings
/// in Properties.
pub fn insert_chart(editor: &mut Editor, chart_kind: coursecraft_course::ChartKind) {
    if editor.ui.master_view {
        editor.set_status(tl!("Not available in slide masters"));
        return;
    }
    // Sample numbers, with names in the language of the interface.
    let series = |number: &str, values: [f64; 4]| {
        serde_json::json!({
            "name": crate::i18n::translate_with("Series {n}", &[("n", number)]),
            "values": values,
        })
    };
    let series = if chart_kind.is_pie_like() {
        vec![series("1", [40.0, 30.0, 20.0, 10.0])]
    } else {
        vec![
            series("1", [40.0, 65.0, 50.0, 80.0]),
            series("2", [30.0, 45.0, 70.0, 60.0]),
        ]
    };
    let result = editor.run(
        "chart.insert",
        serde_json::json!({
            "slide": editor.selection.slide,
            "layer": editor.selection.layer,
            "chart_kind": chart_kind,
            "series": series,
        }),
    );
    if let Some(id) = result
        .as_ref()
        .and_then(|value| value.get("id"))
        .and_then(serde_json::Value::as_str)
    {
        editor.selection.set_many([id.to_owned()]);
        editor.ui.set_table_cell(None);
        crate::panels::open_at(
            editor,
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectChart),
        );
    }
}

/// Arm the button placement tool.
pub fn insert_button(editor: &mut Editor) {
    editor.ui.placement_tool = Some(PlacementTool::Button);
}

/// Arm the placement tool for a shape kind.
pub fn insert_shape(editor: &mut Editor, kind: ShapeKind) {
    arm_placement_tool(editor, PlacementTool::Shape(kind));
    editor.ui.draw = None;
}

/// `base` numbered with the first free `base n` among the current slide's object names.
pub(crate) fn next_object_name(editor: &Editor, base: &str) -> String {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return base.to_owned();
    };
    for n in 1..=10_000u32 {
        let candidate = format!("{base} {n}");
        let taken = slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
            .any(|object| object.name == candidate);
        if !taken {
            return candidate;
        }
    }
    base.to_owned()
}

/// Insert › Spotlight. With objects selected it adds a spotlight linked to them at once
/// (a wholly selected group is linked by its group id; spotlights are left out); with none
/// it opens the shape gallery without the draw tools, whose pick arms
/// [`PlacementTool::Spotlight`].
pub fn insert_spotlight(editor: &mut Editor, _requests: &mut Vec<EditorRequest>) {
    editor.flush_pending_edits();
    let selected = editor.selection.ids();
    if selected.is_empty() {
        editor.ui.shape_gallery_category = None;
        editor.ui.shape_gallery_query.clear();
        editor.ui.shape_gallery_spotlight = true;
        editor.ui.show_shape_gallery_window = true;
        return;
    }
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return;
    };
    let mut targets: Vec<String> = Vec::new();
    for id in &selected {
        let Some((obj, _)) = slide.object(id) else {
            continue;
        };
        if matches!(obj.kind, coursecraft_course::ObjectKind::Spotlight { .. }) {
            continue;
        }
        let whole_group = obj.group.as_deref().filter(|gid| {
            slide.group(gid).is_some()
                && slide
                    .group_members(gid)
                    .iter()
                    .all(|member| selected.contains(&member.id))
        });
        let target = whole_group.map_or_else(|| id.clone(), str::to_owned);
        if !targets.contains(&target) {
            targets.push(target);
        }
    }
    if targets.is_empty() {
        editor.set_status(crate::tl!("Select the objects to light up first"));
        return;
    }
    let name = next_object_name(editor, "Spotlight");
    let result = editor.run(
        "object.add",
        serde_json::json!({
            "slide": editor.selection.slide,
            "layer": editor.selection.layer,
            "kind": { "type": "spotlight", "targets": targets },
            "name": name,
        }),
    );
    if let Some(id) = result
        .as_ref()
        .and_then(|r| r.get("id"))
        .and_then(serde_json::Value::as_str)
    {
        editor.selection.set_many([id.to_owned()]);
    }
}

/// Arm the placement tool for a standalone spotlight whose hole is `kind`.
pub fn insert_spotlight_shape(editor: &mut Editor, kind: ShapeKind) {
    editor.ui.placement_tool = Some(PlacementTool::Spotlight(kind));
    editor.ui.placement_drag = None;
    editor.ui.draw = None;
}

/// Arm a drawing tool.
pub fn insert_draw(editor: &mut Editor, tool: DrawTool) {
    arm_placement_tool(editor, PlacementTool::Draw(tool));
    editor.ui.placement_drag = None;
    editor.ui.draw = None;
    editor.ui.path_edit = None;
}

/// Arm the rectangle placement tool.
pub fn insert_rectangle(editor: &mut Editor) {
    insert_shape(editor, ShapeKind::Rectangle);
}

/// Arm the rounded rectangle placement tool.
pub fn insert_rounded_rectangle(editor: &mut Editor) {
    insert_shape(editor, ShapeKind::RoundedRectangle);
}

/// Arm the ellipse placement tool.
pub fn insert_ellipse(editor: &mut Editor) {
    insert_shape(editor, ShapeKind::Ellipse);
}

/// Request image file picker for insertion.
pub fn insert_image(editor: &mut Editor, requests: &mut Vec<EditorRequest>) {
    editor.pending_image_pick =
        editor
            .editing_custom_state()
            .map(|session| crate::PendingImagePick::StateExtraImage {
                slide: session.slide_id.clone(),
                object: session.object_id.clone(),
                state: session.state_name.clone(),
            });
    requests.push(EditorRequest::PickImage);
}

/// Request video file picker for insertion.
pub fn insert_video(editor: &mut Editor, requests: &mut Vec<EditorRequest>) {
    if editor.ui.master_view {
        editor.set_status(tl!("Not available in slide masters"));
        return;
    }
    editor.pending_image_pick = None;
    requests.push(EditorRequest::PickVideo);
}

/// Request audio file picker for insertion.
pub fn insert_audio(editor: &mut Editor, requests: &mut Vec<EditorRequest>) {
    if editor.ui.master_view {
        editor.set_status(tl!("Not available in slide masters"));
        return;
    }
    editor.pending_image_pick = None;
    requests.push(EditorRequest::PickAudio);
}

/// Request Lottie file picker for insertion.
pub fn insert_lottie(editor: &mut Editor, requests: &mut Vec<EditorRequest>) {
    if editor.ui.master_view {
        editor.set_status(tl!("Not available in slide masters"));
        return;
    }
    editor.pending_image_pick = None;
    requests.push(EditorRequest::PickLottie);
}

/// Whether nothing at all has been put on `slide`, so a question can use it as it is.
#[must_use]
pub(crate) fn slide_is_untouched(slide: &coursecraft_course::Slide) -> bool {
    slide.objects.is_empty()
        && slide.layers.is_empty()
        && slide.triggers.is_empty()
        && slide.cue_points.is_empty()
        && slide.question.is_none()
        && slide.draw.is_none()
        && slide.notes.is_empty()
}

/// The kind's name, short enough for a slide's title.
fn question_slide_title(kind: coursecraft_course::QuestionKind) -> &'static str {
    match kind {
        coursecraft_course::QuestionKind::Freeform => "Custom question",
        _ => crate::question::question_kind_name(kind),
    }
}

/// The steps that add a slide called after the question kind, with the question on it. The
/// slide's name then follows the question's text.
pub(crate) fn question_slide_steps(
    slide_id: &str,
    kind: coursecraft_course::QuestionKind,
    after: Option<&str>,
    scene: Option<&str>,
) -> Vec<(String, serde_json::Value)> {
    let title = question_slide_title(kind);
    let mut slide = serde_json::json!({ "id": slide_id, "title": title });
    if let Some(after) = after {
        slide["after"] = serde_json::json!(after);
    }
    if let Some(scene) = scene {
        slide["scene"] = serde_json::json!(scene);
    }
    vec![
        ("slide.add".to_owned(), slide),
        (
            "question.insert".to_owned(),
            serde_json::json!({ "slide": slide_id, "kind": kind }),
        ),
        (
            "slide.update".to_owned(),
            serde_json::json!({ "slide": slide_id, "title": title, "title_from_slide": true }),
        ),
    ]
}

/// Add a question on a new slide after the current one, as one undo step, select it and open
/// the Question panel. A slide with nothing on it takes the question itself. In a question
/// bank the new question joins the bank.
pub fn insert_question(editor: &mut Editor, kind: coursecraft_course::QuestionKind) {
    if editor.ui.master_view {
        editor.set_status(tl!("Not available in slide masters"));
        return;
    }
    // What is being typed is a step of its own, on the slide it belongs to.
    editor.flush_pending_edits();
    let current = editor.selection.slide.clone();
    let course = &editor.session.course;
    let slide_id = if course
        .play_slide(&current)
        .or_else(|| course.bank_slide(&current))
        .is_some_and(slide_is_untouched)
    {
        editor
            .run(
                "question.insert",
                serde_json::json!({ "slide": current, "kind": kind }),
            )
            .map(|_| current)
    } else if let Some(bank) = course
        .banks
        .iter()
        .find(|bank| bank.slides.iter().any(|slide| slide.id == current))
        .map(|bank| bank.id.clone())
    {
        editor
            .run(
                "bank.add_question",
                serde_json::json!({
                    "bank": bank,
                    "kind": kind,
                    "title": question_slide_title(kind),
                }),
            )
            .and_then(|added| {
                added
                    .get("id")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            })
    } else {
        let after = course.play_slide(&current).map(|slide| slide.id.clone());
        let id = first_free_id("slide", course.taken_slide_ids());
        let steps = question_slide_steps(&id, kind, after.as_deref(), None);
        editor.run_batch(&steps).map(|_| id)
    };
    let Some(slide_id) = slide_id else {
        return;
    };
    editor.ui.story_view = false;
    editor.ui.feedback_layouts_view = false;
    editor.ui.pending_apply_feedback = None;
    editor.ui.editing_state = None;
    editor.selection.slide = slide_id;
    editor.selection.also_slides.clear();
    editor.selection.layer = None;
    editor.selection.clear_objects();
    editor.ui.bottom_tab = crate::BottomTab::Question;
}

/// Insert a results slide after the selected slide and select it.
pub fn insert_results_slide(editor: &mut Editor) {
    if editor.ui.master_view {
        editor.set_status(tl!("Not available in slide masters"));
        return;
    }
    let mut params = serde_json::json!({});
    if !editor.selection.slide.is_empty() {
        params["after"] = serde_json::json!(editor.selection.slide);
    }
    let Some(result) = editor.run("results.insert", params) else {
        return;
    };
    let Some(id) = result.get("slide").and_then(serde_json::Value::as_str) else {
        return;
    };
    editor.selection.slide = id.to_owned();
    editor.selection.layer = None;
    editor.selection.clear_objects();
}

/// Insert a certificate slide after the selected slide and select it.
pub fn insert_certificate_slide(editor: &mut Editor) {
    if editor.ui.master_view {
        editor.set_status(tl!("Not available in slide masters"));
        return;
    }
    let mut params = serde_json::json!({});
    if !editor.selection.slide.is_empty() {
        params["after"] = serde_json::json!(editor.selection.slide);
    }
    let Some(result) = editor.run("certificate.insert", params) else {
        return;
    };
    let Some(id) = result.get("slide").and_then(serde_json::Value::as_str) else {
        return;
    };
    editor.selection.slide = id.to_owned();
    editor.selection.layer = None;
    editor.selection.clear_objects();
}

/// Insert a trigger on the current slide/layer.
pub fn insert_trigger(editor: &mut Editor) {
    if editor.ui.master_view {
        editor.set_status(tl!("Not available in slide masters"));
        return;
    }
    if let Some(slide) = editor.session.course.slide(&editor.selection.slide) {
        let slide_clone = slide.clone();
        let selected_layer = editor.selection.layer.clone();
        let default_target = crate::triggers::default_trigger_target(
            &editor.selection,
            &editor.session.course,
            &slide_clone,
        );
        editor.ui.trigger_form = Some(
            crate::triggers::TriggerFormState::new_for_owner(
                &slide_clone,
                selected_layer.as_deref(),
                &editor.session.course,
            )
            .with_selected_object(&slide_clone, default_target.as_deref()),
        );
    }
}

/// Open preview of the currently selected slide.
pub fn preview_slide(editor: &mut Editor, requests: &mut Vec<EditorRequest>) {
    editor.flush_pending_edits();
    let slide_id = editor.selection.slide.clone();
    editor.open_preview_at(Some(&slide_id));
    requests.push(EditorRequest::Preview { slide: slide_id });
}

/// A click on a Format Painter button: click arms it once, double-click keeps it
/// armed, a click while armed turns it off. Shared by the toolbar and the ribbon.
pub(crate) fn format_painter_clicked(editor: &mut Editor, painter_resp: &egui::Response) {
    painter_clicked(
        editor,
        painter_resp,
        crate::format_painter::PainterKind::Format,
    );
}

/// [`format_painter_clicked`] for either painter; a click on one while the other is armed
/// switches to it.
pub(crate) fn painter_clicked(
    editor: &mut Editor,
    painter_resp: &egui::Response,
    kind: crate::format_painter::PainterKind,
) {
    let arm = |editor: &mut Editor, sticky: bool| match kind {
        crate::format_painter::PainterKind::Format => editor.arm_format_painter(sticky),
        crate::format_painter::PainterKind::Animation => editor.arm_animation_painter(sticky),
    };
    if painter_resp.double_clicked() {
        arm(editor, true);
        if let Some(p) = editor.ui.format_painter.as_mut() {
            p.sticky = true;
            p.just_double_clicked = true;
        }
    } else if painter_resp.clicked() {
        if let Some(p) = editor.ui.format_painter.as_mut() {
            if p.kind != kind {
                arm(editor, false);
            } else if p.just_double_clicked {
                p.just_double_clicked = false;
            } else {
                editor.ui.format_painter = None;
            }
        } else {
            arm(editor, false);
        }
    }
}

// ----------------------------------------------------------------------------
// Toolbar display
// ----------------------------------------------------------------------------

/// Render the Keynote-style toolbar inside `ui`.
#[allow(clippy::cognitive_complexity)]
pub fn show_toolbar(editor: &mut Editor, ui: &mut Ui, requests: &mut Vec<EditorRequest>) {
    let max_rect = ui.max_rect();
    let center_x = max_rect.center().x;
    let label_threshold = 1220.0;
    let show_label = ui.ctx().content_rect().width() >= label_threshold;
    widgets::set_toolbar_show_labels(ui.ctx(), show_label);

    // Center group width calculation
    let center_w = if show_label {
        // Text: 52, Shape: 52, Image: 52, Media: 52, Button: 52, Question: ~62, Trigger: 52
        // 6 * 52 + 62 = 374 + 6 gaps * 6 = 410
        414.0
    } else {
        // 7 * 38 = 266 + 6 gaps * 6 = 302
        302.0
    };

    let center_rect = Rect::from_center_size(
        pos2(center_x, max_rect.center().y),
        vec2(center_w, TOOLBAR_HEIGHT),
    );

    let left_rect = Rect::from_min_max(max_rect.min, pos2(center_rect.min.x - 8.0, max_rect.max.y));
    let right_rect =
        Rect::from_min_max(pos2(center_rect.max.x + 8.0, max_rect.min.y), max_rect.max);

    // 1. Left group: Add Slide (+ Caret menu) and Preview
    let mut left_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(left_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    left_ui.spacing_mut().item_spacing.x = 2.0;

    let master_view = editor.ui.master_view;

    let add_slide_tooltip = if master_view {
        tl!("Not available in slide masters").to_owned()
    } else {
        tooltip_with_shortcut(
            left_ui.ctx(),
            tl!("New slide"),
            shortcut_for_command("slide.add"),
        )
    };
    let add_slide_resp = widgets::toolbar_button_enabled(
        &mut left_ui,
        Icon::Plus,
        tl!("New slide"),
        false,
        !master_view,
        &add_slide_tooltip,
    );
    if add_slide_resp.clicked() {
        add_new_slide(editor);
    }

    let caret_resp = widgets::toolbar_caret_button_enabled(
        &mut left_ui,
        crate::tl!("More slide options"),
        !master_view,
        crate::tl!("Not available in slide masters"),
    );
    if !master_view {
        egui::Popup::menu(&caret_resp)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                crate::slides::show_new_slide_popup(ui, editor);
                ui.separator();
                if ui.button(tl!("New scene")).clicked() {
                    add_new_scene(editor);
                    ui.close();
                }
                let can_add_layer = !editor.selection.slide.is_empty();
                if ui
                    .add_enabled(can_add_layer, egui::Button::new(tl!("New layer")))
                    .on_disabled_hover_text(tl!("Select a slide first"))
                    .clicked()
                {
                    add_new_layer(editor);
                    ui.close();
                }
            });
    }

    left_ui.add_space(coursecraft_render::SPACE_MD);

    let preview_tooltip = if master_view {
        tl!("Not available in slide masters").to_owned()
    } else {
        tooltip_with_shortcut(
            left_ui.ctx(),
            tl!("Preview this slide"),
            Some(shortcut_for_action(ShortcutAction::PreviewThisSlide)),
        )
    };
    let preview_resp = widgets::toolbar_button_enabled(
        &mut left_ui,
        Icon::Play,
        tl!("Preview"),
        false,
        !master_view,
        &preview_tooltip,
    );
    if preview_resp.clicked() {
        preview_slide(editor, requests);
    }
    let preview_caret = widgets::toolbar_caret_button_enabled(
        &mut left_ui,
        crate::tl!("More preview options"),
        !master_view,
        crate::tl!("Not available in slide masters"),
    );
    if !master_view {
        egui::Popup::menu(&preview_caret).show(|ui| {
            crate::menu::show_preview_menu_items(editor, ui, requests);
        });
    }

    left_ui.add_space(coursecraft_render::SPACE_MD);
    let publish_enabled = editor.file_ops_available && editor.publish_available;
    let publish_tooltip = if !editor.file_ops_available {
        crate::tl!(crate::menu::FILE_OPS_DISABLED_MSG).to_owned()
    } else if !editor.publish_available {
        crate::tl!("Publishing is not available in this build").to_owned()
    } else {
        tooltip_with_shortcut(
            left_ui.ctx(),
            tl!("Publish course"),
            Some(shortcut_for_action(ShortcutAction::Publish)),
        )
    };
    let publish_resp = widgets::toolbar_primary_button_enabled(
        &mut left_ui,
        Icon::UploadSimple,
        tl!("Publish"),
        publish_enabled,
        &publish_tooltip,
    );
    if publish_resp.clicked() {
        editor.open_publish_dialog();
    }

    // Course map toggle: the course map replaces the slide editor.
    left_ui.add_space(coursecraft_render::SPACE_MD);
    let map_tooltip = if master_view {
        tl!("Not available in slide masters").to_owned()
    } else {
        tooltip_with_shortcut(
            left_ui.ctx(),
            tl!("Course map"),
            Some(shortcut_for_action(ShortcutAction::CourseMap)),
        )
    };
    if widgets::toolbar_button_enabled(
        &mut left_ui,
        Icon::SquaresFour,
        tl!("Map"),
        editor.ui.story_view,
        !master_view,
        &map_tooltip,
    )
    .clicked()
    {
        editor.flush_pending_edits();
        editor.ui.story_view = !editor.ui.story_view;
    }

    // Format Painter: click arms once, double click keeps it armed.
    left_ui.add_space(coursecraft_render::SPACE_MD);
    let painter_armed = editor
        .ui
        .format_painter
        .as_ref()
        .is_some_and(|p| p.kind == crate::format_painter::PainterKind::Format);
    let state_edit_locked = editor.is_editing_custom_state();
    let painter_enabled =
        !master_view && !state_edit_locked && (painter_armed || editor.can_arm_format_painter());
    let painter_tooltip = if state_edit_locked {
        crate::STATE_LOCK_TOOLTIP.to_owned()
    } else if master_view {
        "Not available in slide masters".to_owned()
    } else if !painter_enabled {
        "Select an object to copy its format".to_owned()
    } else {
        tooltip_with_shortcut(
            left_ui.ctx(),
            "Format painter",
            Some(shortcut_for_action(ShortcutAction::FormatPainter)),
        )
    };
    let painter_resp = widgets::toolbar_button_enabled(
        &mut left_ui,
        Icon::PaintBrush,
        crate::tl!("Format Painter"),
        painter_armed,
        painter_enabled,
        &painter_tooltip,
    );
    format_painter_clicked(editor, &painter_resp);

    // 2. Right group: Undo, Redo, separator, and Properties tab toggles (Object, Animations, Slide)
    let mut right_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(right_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    right_ui.spacing_mut().item_spacing.x = 6.0;

    // Slide tab toggle
    let slide_active = editor.ui.properties_tab == PropertiesTab::Slide;
    if widgets::toolbar_toggle(
        &mut right_ui,
        Icon::Presentation,
        tl!("Slide"),
        slide_active,
        tl!("Slide properties"),
    )
    .clicked()
    {
        crate::dock::request_properties_tab(editor, PropertiesTab::Slide);
    }

    // Animations tab toggle
    let anim_active = editor.ui.properties_tab == PropertiesTab::Animations;
    if widgets::toolbar_toggle(
        &mut right_ui,
        Icon::Sparkle,
        tl!("Animations"),
        anim_active,
        tl!("Animation properties"),
    )
    .clicked()
    {
        crate::dock::request_properties_tab(editor, PropertiesTab::Animations);
    }

    // Object tab toggle
    let fmt_active = editor.ui.properties_tab == PropertiesTab::Object;
    if widgets::toolbar_toggle(
        &mut right_ui,
        Icon::SlidersHorizontal,
        tl!("Object"),
        fmt_active,
        tl!("Object properties"),
    )
    .clicked()
    {
        crate::dock::request_properties_tab(editor, PropertiesTab::Object);
    }

    // Thin vertical separator
    right_ui.separator();

    // Redo button
    let can_redo = editor.session.can_redo();
    let redo_tooltip = tooltip_with_shortcut(
        right_ui.ctx(),
        tl!("Redo"),
        shortcut_for_command("edit.redo"),
    );
    if widgets::icon_button_enabled_reason(
        &mut right_ui,
        Icon::ArrowClockwise,
        can_redo,
        &redo_tooltip,
        tl!("Nothing to redo"),
    )
    .clicked()
        && let Some(p) = crate::menu::adapter(editor, "edit.redo")
    {
        editor.run("edit.redo", p);
    }

    // Undo button
    let can_undo = editor.session.can_undo();
    let undo_tooltip = tooltip_with_shortcut(
        right_ui.ctx(),
        tl!("Undo"),
        shortcut_for_command("edit.undo"),
    );
    if widgets::icon_button_enabled_reason(
        &mut right_ui,
        Icon::ArrowCounterClockwise,
        can_undo,
        &undo_tooltip,
        tl!("Nothing to undo"),
    )
    .clicked()
        && let Some(p) = crate::menu::adapter(editor, "edit.undo")
    {
        // What is typed and not yet left is stored first, so Undo takes back that.
        editor.flush_pending_edits();
        editor.run("edit.undo", p);
    }

    // 3. Centre group: Text, Shape, Image, Media, Button, Question, Trigger
    let mut center_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(center_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    center_ui.spacing_mut().item_spacing.x = 6.0;

    // Text tool
    let text_active = editor.ui.placement_tool == Some(PlacementTool::TextBox);
    let text_tooltip = crate::menu::tooltip_with_shortcut(
        center_ui.ctx(),
        tl!("Insert text box"),
        Some(shortcut_for_action(ShortcutAction::InsertTextBox)),
    );
    if widgets::toolbar_toggle(
        &mut center_ui,
        Icon::TextT,
        tl!("Text"),
        text_active,
        &text_tooltip,
    )
    .clicked()
    {
        if text_active {
            editor.ui.placement_tool = None;
        } else {
            insert_text_box(editor);
        }
    }

    // Shape gallery
    let shape_active = matches!(
        editor.ui.placement_tool,
        Some(PlacementTool::Shape(_) | PlacementTool::Draw(_))
    );
    let shape_resp = widgets::toolbar_toggle(
        &mut center_ui,
        Icon::Shapes,
        tl!("Shape"),
        shape_active,
        tl!("Insert shape"),
    );
    egui::Popup::menu(&shape_resp)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let mut picked = None;
            let output = crate::shape_gallery::show_shape_gallery(
                ui,
                &mut editor.ui.shape_gallery_query,
                &mut |pick| picked = Some(pick),
            );
            editor.ui.shape_gallery_rects = output.icons;
            editor.ui.shape_gallery_draw_rects = output.draw_icons;
            editor.ui.shape_gallery_search_rect = output.search_rect;
            match picked {
                Some(crate::shape_gallery::GalleryPick::Shape(kind)) => insert_shape(editor, kind),
                Some(crate::shape_gallery::GalleryPick::Draw(tool)) => insert_draw(editor, tool),
                None => {}
            }
        });

    // Image button
    let image_tooltip = crate::menu::tooltip_with_shortcut(
        center_ui.ctx(),
        tl!("Insert image"),
        Some(shortcut_for_action(ShortcutAction::InsertPicture)),
    );
    if widgets::toolbar_button(&mut center_ui, Icon::Image, tl!("Image"), &image_tooltip).clicked()
    {
        insert_image(editor, requests);
    }

    // Media dropdown (Video…, Audio…)
    let non_visual_enabled = !master_view && !state_edit_locked;
    let media_tooltip = if state_edit_locked {
        tl!("Not available inside a state")
    } else if master_view {
        tl!("Not available in slide masters")
    } else {
        tl!("Insert media")
    };
    let media_resp = widgets::toolbar_button_enabled(
        &mut center_ui,
        Icon::FilmStrip,
        tl!("Media"),
        false,
        non_visual_enabled,
        media_tooltip,
    );
    egui::Popup::menu(&media_resp).show(|ui| {
        if !non_visual_enabled {
            let p = coursecraft_render::palette(ui.ctx());
            ui.label(coursecraft_render::small(media_tooltip).color(p.text_disabled));
            return;
        }
        if ui.button(tl!("Video…")).clicked() {
            insert_video(editor, requests);
            ui.close();
        }
        if ui.button(tl!("Audio…")).clicked() {
            insert_audio(editor, requests);
            ui.close();
        }
        if ui.button(tl!("Lottie…")).clicked() {
            insert_lottie(editor, requests);
            ui.close();
        }
        if ui
            .add_enabled(
                !editor.audio_window_open(),
                egui::Button::new(tl!("Record narration…")),
            )
            .on_disabled_hover_text(tl!(crate::audio_ai::AUDIO_WINDOW_OPEN))
            .clicked()
        {
            editor.open_record_narration();
            ui.close();
        }
    });

    // Button placement tool
    let btn_active = editor.ui.placement_tool == Some(PlacementTool::Button);
    let btn_tooltip = if state_edit_locked {
        tl!("Not available inside a state")
    } else {
        tl!("Insert button")
    };
    if widgets::toolbar_button_enabled(
        &mut center_ui,
        Icon::CursorClick,
        tl!("Button"),
        btn_active,
        !state_edit_locked,
        btn_tooltip,
    )
    .clicked()
    {
        if btn_active {
            editor.ui.placement_tool = None;
        } else {
            insert_button(editor);
        }
    }

    // Question button: the question kinds. A draw slide has no question action.
    let slide_is_draw = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .is_some_and(|slide| slide.draw.is_some());
    if !slide_is_draw {
        let question_tooltip = if state_edit_locked {
            tl!("Not available inside a state")
        } else if master_view {
            tl!("Not available in slide masters")
        } else {
            tl!("Insert question")
        };
        let question_resp = widgets::toolbar_button_enabled(
            &mut center_ui,
            Icon::Question,
            tl!("Question"),
            false,
            non_visual_enabled,
            question_tooltip,
        );
        if non_visual_enabled {
            egui::Popup::menu(&question_resp).show(|ui| {
                crate::new_slide_menu::question_menu(editor, ui);
            });
        }
    }

    // Trigger button
    let trigger_tooltip = if state_edit_locked {
        tl!("Not available inside a state")
    } else if master_view {
        tl!("Not available in slide masters")
    } else {
        tl!("Insert trigger")
    };
    let trigger_resp = widgets::toolbar_button_enabled(
        &mut center_ui,
        Icon::Lightning,
        tl!("Trigger"),
        false,
        non_visual_enabled,
        trigger_tooltip,
    );
    if trigger_resp.clicked() {
        insert_trigger(editor);
    }

    // Reserve the full toolbar rectangle so following panels don't overlap
    ui.advance_cursor_after_rect(max_rect);
}
