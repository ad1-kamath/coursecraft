//! Status bar: course title, validation summary, and error notifications.

use crate::dialog::{Actions, Category, Dialog};
use crate::{AuditFindingSummary, Editor};
use coursecraft_course::logic_guard::LogicFix;
use coursecraft_course::{AuditFix, AuditFixRequest, AuditRepair, AuditTarget, Course};
use coursecraft_render::Icon;
use egui::{RichText, Ui};

pub const STATUS_BAR_HEIGHT: f32 = 26.0;

/// Status bar height measured from the active language's font and inter-line spacing.
/// English keeps [`STATUS_BAR_HEIGHT`] unchanged.
#[must_use]
pub fn status_bar_height(ctx: &egui::Context) -> f32 {
    let style = ctx.global_style();
    let font = egui::TextStyle::Small.resolve(&style);
    let extra = coursecraft_render::ui_line_height_extra(ctx);
    let col = egui::Color32::PLACEHOLDER;
    ctx.fonts_mut(|f| {
        let base = coursecraft_render::base_row_height(font.size);
        let mut max_h = base;
        let mut max_ink_need = 0.0_f32;
        for s in [
            tl!("Preview course"),
            tl!("Preview slide"),
            tl!("Fit"),
            tl!("Course Map"),
        ] {
            let g = f.layout_no_wrap(s.to_owned(), font.clone(), col);
            max_h = max_h.max(g.size().y);
            let mb = g.mesh_bounds;
            if mb.is_positive() && mb.is_finite() {
                let cy = g.rect.center().y;
                let half = (cy - mb.min.y).max(mb.max.y - cy).max(0.0);
                max_ink_need = max_ink_need.max((half * 2.0).ceil());
            }
        }
        let line_extra = if extra > 0.0 {
            (extra * 0.5).ceil()
        } else {
            0.0
        };
        let by_row = STATUS_BAR_HEIGHT + (max_h - base).max(0.0).ceil().max(line_extra);
        let by_ink = (max_ink_need + style.spacing.button_padding.y * 2.0 + 2.0).ceil();
        by_row.max(by_ink)
    })
}

/// Parse an issue path and navigate the selection to the referenced slide, layer, and object if possible.
/// Returns true if a slide was selected.
pub fn navigate_to_issue_path(
    course: &Course,
    selection: &mut crate::Selection,
    path: &str,
) -> bool {
    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if segments.is_empty() {
        return false;
    }

    // Pattern 1: scenes/{si}/slides/{li}/...
    if segments.first() == Some(&"scenes") {
        let Some(si_str) = segments.get(1) else {
            return false;
        };
        let Ok(si) = si_str.parse::<usize>() else {
            return false;
        };
        let Some(scene) = course.scenes.get(si) else {
            return false;
        };

        if segments.get(2) == Some(&"slides") {
            let Some(li_str) = segments.get(3) else {
                return false;
            };
            let Ok(li) = li_str.parse::<usize>() else {
                return false;
            };
            let Some(slide) = scene.slides.get(li) else {
                return false;
            };

            select_slide_subpath(slide, selection, &segments[4..]);
            return true;
        } else if let Some(first_slide) = scene.slides.first() {
            selection.slide = first_slide.id.clone();
            selection.layer = None;
            selection.clear_objects();
            return true;
        }
    }

    // Pattern 2: banks/{bi}/slides/{si}/...
    if segments.first() == Some(&"banks") {
        let Some(bi_str) = segments.get(1) else {
            return false;
        };
        let Ok(bi) = bi_str.parse::<usize>() else {
            return false;
        };
        let Some(bank) = course.banks.get(bi) else {
            return false;
        };
        if segments.get(2) == Some(&"slides") {
            let Some(si_str) = segments.get(3) else {
                return false;
            };
            let Ok(si) = si_str.parse::<usize>() else {
                return false;
            };
            let Some(slide) = bank.slides.get(si) else {
                return false;
            };
            select_slide_subpath(slide, selection, &segments[4..]);
            return true;
        } else if let Some(first_slide) = bank.slides.first() {
            selection.slide = first_slide.id.clone();
            selection.layer = None;
            selection.clear_objects();
            return true;
        }
    }

    // Pattern 2: masters/{mi}/objects/{oi}
    if segments.first() == Some(&"masters") {
        let Some(mi_str) = segments.get(1) else {
            return false;
        };
        let Ok(mi) = mi_str.parse::<usize>() else {
            return false;
        };
        let Some(master) = course.masters.get(mi) else {
            return false;
        };
        selection.slide = master.id.clone();
        selection.layer = None;
        selection.clear_objects();
        if segments.get(2) == Some(&"objects")
            && let Some(oi_str) = segments.get(3)
            && let Ok(oi) = oi_str.parse::<usize>()
            && let Some(object) = master.objects.get(oi)
        {
            selection.object = Some(object.id.clone());
        }
        return true;
    }

    // Pattern 2b: components/{ci}/...
    if segments.first() == Some(&"components") {
        let Some(component) = segments
            .get(1)
            .and_then(|ci| ci.parse::<usize>().ok())
            .and_then(|ci| course.components.get(ci))
        else {
            return false;
        };
        select_slide_subpath(component, selection, segments.get(2..).unwrap_or_default());
        return true;
    }

    // Pattern 3: start_slide
    if segments.first() == Some(&"start_slide")
        && let Some(ref start) = course.start_slide
        && course.play_slide(start).is_some()
    {
        selection.slide = start.clone();
        selection.layer = None;
        selection.clear_objects();
        return true;
    }

    false
}

pub use crate::issue_text::format_issue_path;

fn select_slide_subpath(
    slide: &coursecraft_course::Slide,
    selection: &mut crate::Selection,
    rest: &[&str],
) {
    selection.slide = slide.id.clone();
    selection.layer = None;
    selection.clear_objects();

    if rest.first() == Some(&"layers") {
        if let Some(lyi_str) = rest.get(1)
            && let Ok(lyi) = lyi_str.parse::<usize>()
            && let Some(layer) = slide.layers.get(lyi)
        {
            selection.layer = Some(layer.id.clone());
            if rest.get(2) == Some(&"objects")
                && let Some(oi_str) = rest.get(3)
                && let Ok(oi) = oi_str.parse::<usize>()
                && let Some(obj) = layer.objects.get(oi)
            {
                selection.object = Some(obj.id.clone());
            }
        }
    } else if rest.first() == Some(&"objects")
        && let Some(oi_str) = rest.get(1)
        && let Ok(oi) = oi_str.parse::<usize>()
        && let Some(obj) = slide.objects.get(oi)
    {
        selection.object = Some(obj.id.clone());
    }
}

/// Extract the state name from a `media_references` place string (`… › State "<name>"`).
pub(crate) fn state_name_from_place(place: &str) -> Option<String> {
    let (_, rest) = place.rsplit_once("› State \"")?;
    let name = rest.split('"').next()?;
    (!name.is_empty()).then(|| name.to_owned())
}

fn state_name_from_issue_path(
    course: &Course,
    slide_id: &str,
    object_id: Option<&str>,
    path: &str,
) -> Option<String> {
    if let Some(name) = state_name_from_place(path) {
        return Some(name);
    }
    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let idx = segments.windows(2).find_map(|pair| {
        (pair[0] == "states")
            .then(|| pair[1].parse::<usize>().ok())
            .flatten()
    })?;
    let slide = course.slide(slide_id)?;
    let (obj, _) = slide.object(object_id?)?;
    obj.states.get(idx).map(|state| state.name.clone())
}

fn finish_slide_navigation(editor: &mut Editor, previous: String) {
    editor.ui.story_view = false;
    // Navigating away from the layouts slide ends Feedback Layouts mode.
    editor.ui.feedback_layouts_view = false;
    editor.ui.pending_apply_feedback = None;
    // The original of a component is edited as a master is.
    let on_component = editor
        .session
        .course
        .component(&editor.selection.slide)
        .is_some();
    editor.ui.components.editing = on_component.then(|| editor.selection.slide.clone());
    if editor
        .session
        .course
        .master(&editor.selection.slide)
        .is_some()
        || on_component
    {
        if !editor.ui.master_view {
            editor.ui.master_view_return_slide = Some(previous);
            editor.ui.master_view = true;
            crate::dock::request_bottom_tab(editor, crate::BottomTab::Timeline);
        }
    } else {
        editor.ui.master_view = false;
        editor.ui.master_view_return_slide = None;
    }
    if let Some(object_id) = editor.selection.object.clone() {
        editor.ui.scroll_to_object = Some(object_id);
    }
}

fn slide_id_for_issue_path(course: &Course, path: &str) -> Option<String> {
    let mut selection = crate::Selection::new("");
    navigate_to_issue_path(course, &mut selection, path).then_some(selection.slide)
}

fn render_object_jump_buttons(
    ui: &mut Ui,
    course: &Course,
    slide_id: &str,
    objects: &[String],
    clicked: &mut Option<(String, String)>,
) {
    let Some(slide) = course.slide(slide_id) else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.add_space(12.0);
        for object_id in objects {
            let label = crate::triggers::object_name(slide, object_id);
            if ui
                .small_button(label)
                .on_hover_text(tl!("Jump to this object"))
                .clicked()
            {
                *clicked = Some((slide_id.to_owned(), object_id.clone()));
            }
        }
    });
}

fn show_object_jump_buttons(
    ui: &mut Ui,
    course: &Course,
    salt: (&str, usize),
    slide_id: Option<&str>,
    objects: &[String],
    clicked: &mut Option<(String, String)>,
) {
    let Some(slide_id) = slide_id else {
        return;
    };
    ui.push_id(("object_jump_buttons", salt, slide_id), |ui| {
        if objects.len() > 12 {
            egui::ScrollArea::vertical()
                .id_salt(("object_jump_buttons", salt, slide_id))
                .max_height(72.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    render_object_jump_buttons(ui, course, slide_id, objects, clicked);
                });
        } else {
            render_object_jump_buttons(ui, course, slide_id, objects, clicked);
        }
    });
}

/// Select the slide and object named by an accessibility finding.
///
/// Returns true if a slide was selected.
pub fn navigate_to_audit_finding(
    course: &Course,
    selection: &mut crate::Selection,
    slide: Option<&str>,
    object: Option<&str>,
) -> bool {
    let Some(slide_id) = slide else {
        return false;
    };
    let Some(slide) = course.slide(slide_id) else {
        return false;
    };
    selection.slide = slide_id.to_owned();
    selection.layer = None;
    selection.clear_objects();
    if let Some(object_id) = object
        && let Some((found, layer)) = slide.object(object_id)
    {
        selection.object = Some(found.id.clone());
        selection.layer = layer.map(str::to_owned);
    }
    true
}

/// Render the status bar at the bottom of the editor.
/// What the status bar says while a painter is armed: it names what is copied (`N109`).
pub(crate) fn painter_hint(kind: crate::format_painter::PainterKind, sticky: bool) -> &'static str {
    use crate::format_painter::PainterKind;
    match (kind, sticky) {
        (PainterKind::Format, true) => "Click objects to copy the format onto them (Esc to cancel)",
        (PainterKind::Format, false) => {
            "Click an object to copy the format onto it (Esc to cancel)"
        }
        (PainterKind::Animation, true) => {
            "Click objects to copy the animations onto them (Esc to cancel)"
        }
        (PainterKind::Animation, false) => {
            "Click an object to copy the animations onto it (Esc to cancel)"
        }
    }
}

/// What a click or a drag does while a placement tool is armed, in the status bar and beside
/// the pointer on the canvas.
pub(crate) fn placement_hint(tool: &crate::PlacementTool) -> String {
    let hint = match tool {
        crate::PlacementTool::Draw(crate::DrawTool::Curve | crate::DrawTool::Freeform) => {
            tl!("Click to add points; double-click or press Enter to finish the {tool}")
        }
        crate::PlacementTool::Draw(_) => tl!("Drag to draw the {tool}"),
        crate::PlacementTool::Hotspot(coursecraft_course::HotspotObjectShape::Freeform) => {
            tl!("Click to add points; double-click or press Enter to finish the {tool}")
        }
        _ => tl!("Click for the default size, or drag to draw {tool}"),
    };
    let tool_name = tool.name();
    craft_i18n::fmt(hint, &[("tool", crate::tl!(tool_name.as_str()))])
}

/// Advice about a course that is not finished: no Finish button yet, a scene, slide or layer
/// with nothing on it. Check Course and Publish list it; the status bar chip does not count
/// it, so work in progress is not marked as a problem.
pub(crate) fn is_unfinished_advice(course: &Course, issue: &crate::ValidationIssueSummary) -> bool {
    if issue.severity != "warning" {
        return false;
    }
    let segments: Vec<&str> = issue.path.trim_start_matches('/').split('/').collect();
    let index = |s: &str| s.parse::<usize>().ok();
    let (slide, rest) = match segments.as_slice() {
        // The course never reports a result.
        ["scenes"] => return true,
        ["scenes", si, "slides"] => {
            return index(si)
                .and_then(|i| course.scenes.get(i))
                .is_some_and(|scene| scene.slides.is_empty());
        }
        ["scenes", si, "slides", li, rest @ ..] => (
            index(si)
                .and_then(|i| course.scenes.get(i))
                .zip(index(li))
                .and_then(|(scene, i)| scene.slides.get(i)),
            rest,
        ),
        ["banks", bi, "slides", si, rest @ ..] => (
            index(bi)
                .and_then(|i| course.banks.get(i))
                .zip(index(si))
                .and_then(|(bank, i)| bank.slides.get(i)),
            rest,
        ),
        _ => return false,
    };
    let Some(slide) = slide else {
        return false;
    };
    match rest {
        [] => crate::toolbar::slide_is_untouched(slide),
        ["layers", ly] => index(ly)
            .and_then(|i| slide.layers.get(i))
            .is_some_and(|layer| layer.objects.is_empty() && layer.triggers.is_empty()),
        _ => false,
    }
}

/// How many things the chip says there are to check: the problems and the accessibility
/// errors and warnings Check course lists, without the advice about unfinished work and the
/// accessibility notes, which only ask for a look.
pub(crate) fn things_to_check(editor: &Editor) -> usize {
    let advice = editor
        .ui
        .validation_issues
        .iter()
        .filter(|issue| is_unfinished_advice(&editor.session.course, issue))
        .count();
    editor
        .ui
        .validation_errors
        .saturating_add(editor.ui.validation_warnings.saturating_sub(advice))
        .saturating_add(
            editor
                .ui
                .audit_findings
                .iter()
                .filter(|finding| finding.severity != "note")
                .count(),
        )
}

/// The chip's words.
pub(crate) fn check_summary(count: usize) -> String {
    if count == 0 {
        tl!("No problems").to_owned()
    } else {
        crate::i18n::trn_count(count, "{n} thing to check", "{n} things to check")
    }
}

/// The project's name with `*` after it while it has unsaved changes.
#[must_use]
pub fn marked_title(name: &str, dirty: bool) -> String {
    if dirty {
        format!("{name}*")
    } else {
        name.to_owned()
    }
}

/// How wide [`validation_chip`] is.
fn validation_chip_width(editor: &Editor, ui: &Ui) -> f32 {
    let words = ui.painter().layout_no_wrap(
        check_summary(things_to_check(editor)),
        egui::TextStyle::Small.resolve(ui.style()),
        egui::Color32::PLACEHOLDER,
    );
    (8.0 + 6.0 + 6.0 + words.size().x + 8.0).max(24.0)
}

/// The pill that says how many things there are to check; a click opens Check course.
fn validation_chip(editor: &mut Editor, ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    let rtl = crate::i18n::is_rtl();
    let to_check = things_to_check(editor);
    let summary_text = check_summary(to_check);
    let dot_color = if editor.ui.validation_errors > 0 {
        p.danger
    } else if to_check > 0 {
        p.warning
    } else {
        p.success
    };

    let font_id = egui::TextStyle::Small.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(summary_text.clone(), font_id, p.text);
    let desired_width = validation_chip_width(editor, ui);
    let desired_height = 24.0;
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(desired_width, desired_height),
        egui::Sense::click(),
    );
    let validation_label = summary_text.clone();
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, validation_label.clone())
    });
    let open = editor.ui.show_validation_window;
    let bg = if resp.is_pointer_button_down_on() {
        p.pressed
    } else if open {
        if resp.hovered() {
            crate::widgets::selected_hover_fill(&p)
        } else {
            p.accent_subtle
        }
    } else if resp.hovered() {
        p.hover
    } else {
        p.input
    };
    // A 1px border marks the pill as a control at rest; it strengthens under the pointer.
    let pill_border = if open {
        p.accent
    } else if resp.hovered() {
        p.border_strong
    } else {
        p.border
    };
    ui.painter().rect(
        rect,
        egui::CornerRadius::same(12),
        bg,
        egui::Stroke::new(1.0, pill_border),
        egui::StrokeKind::Inside,
    );
    crate::widgets::paint_focus_ring(ui, rect, 12, &resp);
    let resp = crate::widgets::with_pointer(resp, true);
    let (dot_center, text_pos) = if rtl {
        (
            egui::pos2(rect.max.x - 8.0 - 3.0, rect.center().y),
            egui::pos2(rect.min.x + 8.0, rect.center().y - galley.size().y / 2.0),
        )
    } else {
        (
            egui::pos2(rect.min.x + 8.0 + 3.0, rect.center().y),
            egui::pos2(
                rect.min.x + 8.0 + 6.0 + 6.0,
                rect.center().y - galley.size().y / 2.0,
            ),
        )
    };
    ui.painter().circle_filled(dot_center, 3.0, dot_color);
    ui.painter().galley(text_pos, galley, p.text);
    if crate::tutorials::is_recording(ui.ctx()) {
        crate::tutorials::record_status(ui.ctx(), "status.check_course", rect);
    }

    if resp
        .on_hover_text(tl!("Check course: what to look at before you publish"))
        .clicked()
    {
        editor.ui.show_validation_window = !editor.ui.show_validation_window;
    }
}

/// What happened last, for a few seconds.
fn toasts(editor: &mut Editor, ui: &mut Ui) {
    const TOAST_SECONDS: f64 = 5.0;
    let p = coursecraft_render::palette(ui.ctx());
    // Toasts: the last error (red) and a neutral status message, each for
    // TOAST_SECONDS. Long text is cut with an ellipsis so the size pill
    // keeps its place; the full text is in the hover tooltip.
    let now = editor.ui.current_time;
    let error_left = editor
        .ui
        .last_error
        .as_ref()
        .map(|(_, at)| TOAST_SECONDS - (now - at))
        .filter(|left| *left >= 0.0);
    let status_left = editor
        .ui
        .status_message
        .as_ref()
        .map(|(_, at)| TOAST_SECONDS - (now - at))
        .filter(|left| *left >= 0.0);
    let toasts = usize::from(error_left.is_some()) + usize::from(status_left.is_some());
    let toast_max_w = if toasts == 0 {
        0.0
    } else {
        ((ui.available_width() - 240.0) / toasts as f32).clamp(80.0, 360.0)
    };
    if error_left.is_some()
        && let Some((ref err_msg, _)) = editor.ui.last_error
    {
        ui.separator();
        let err_loc = crate::i18n::t_msg(err_msg);
        let clicked = ui
            .scope(|ui| {
                ui.set_max_width(toast_max_w);
                ui.add(
                    egui::Button::new(coursecraft_render::small(&err_loc).color(p.danger))
                        .truncate(),
                )
                .on_hover_ui(|ui| {
                    ui.label(&err_loc);
                    ui.label(
                        coursecraft_render::small(tl!("Click to view error history"))
                            .color(p.text_secondary),
                    );
                })
                .clicked()
            })
            .inner;
        if clicked {
            editor.ui.show_error_history_window = !editor.ui.show_error_history_window;
        }
    }
    // Neutral status message (paste results, skipped triggers)
    if status_left.is_some()
        && let Some((ref message, _)) = editor.ui.status_message
    {
        ui.separator();
        ui.scope(|ui| {
            ui.set_max_width(toast_max_w);
            ui.add(
                egui::Label::new(coursecraft_render::small(message).color(p.text_secondary))
                    .truncate(),
            )
            .on_hover_text(message);
        });
    }
    // Wake up when the next toast expires, so it does not stay on screen
    // until the pointer moves.
    if let Some(left) = [error_left, status_left]
        .into_iter()
        .flatten()
        .reduce(f64::min)
    {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(
                left.clamp(0.0, TOAST_SECONDS) + 0.05,
            ));
    }
}

pub fn show_status_bar(
    editor: &mut Editor,
    ui: &mut Ui,
    _requests: &mut Vec<crate::EditorRequest>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let bar = ui.max_rect();
    ui.with_layout(crate::i18n::row_layout(), |ui| {
        // Placement mode prompt
        if let Some(ref tool) = editor.ui.placement_tool {
            ui.label(
                RichText::new(placement_hint(tool))
                    .strong()
                    .color(p.accent_text),
            );
            ui.separator();
        }

        // Course / file title info (truncate long filenames so validation & error chips stay visible)
        let title_text = if let Some((ref name, dirty)) = editor.title_info {
            marked_title(name, dirty)
        } else {
            editor.session.course.title.clone()
        };
        let mut max_title_w = (ui.available_width() * 0.35).clamp(60.0, 260.0);
        let export = crate::export_dialog::export_status_room(editor, ui);
        if export > 0.0 {
            // The buttons of a video export are worth more than the end of a title.
            let between = crate::export_dialog::SEPARATOR + ui.spacing().item_spacing.x * 3.0;
            let rest = ui.available_width() - export - between - validation_chip_width(editor, ui);
            max_title_w = max_title_w.min(rest);
        }
        if max_title_w >= 24.0 {
            ui.scope(|ui| {
                ui.set_max_width(max_title_w);
                ui.add(
                    egui::Label::new(
                        coursecraft_render::small(&title_text).color(p.text_secondary),
                    )
                    .truncate(),
                )
                .on_hover_text(&title_text);
            });
            ui.separator();
        }

        validation_chip(editor, ui);

        toasts(editor, ui);
        if let Some(painter) = editor.ui.format_painter.as_ref() {
            ui.separator();
            let hint = tl!(painter_hint(painter.kind, painter.sticky));
            ui.label(coursecraft_render::small(hint).color(p.accent_text));
        }
        // MP4 export progress or the finished report
        crate::export_dialog::show_export_status(editor, ui);
        // Trailing status strip: zoom controls (Fit, %, slider), slide size,
        // theme name, and slide n of m, each guarded by available_width so
        // narrow windows degrade cleanly without clipping start-side items.
        ui.with_layout(crate::i18n::trailing_layout(), |ui| {
            show_status_right_strip(editor, ui, &p, bar);
        });
    });

    check_window(editor, ui);
}

/// Go to the place a problem speaks about.
fn open_issue(editor: &mut Editor, path: &str, single_object: Option<String>) {
    let previous = editor.selection.slide.clone();
    let navigated = navigate_to_issue_path(&editor.session.course, &mut editor.selection, path)
        || coursecraft_course::media_references(&editor.session.course)
            .into_iter()
            .find(|r| r.place == path)
            .is_some_and(|r| {
                navigate_to_audit_finding(
                    &editor.session.course,
                    &mut editor.selection,
                    r.slide.as_deref(),
                    r.object.as_deref(),
                )
            });
    if navigated {
        if let Some(object_id) = single_object {
            let slide_id = editor.selection.slide.clone();
            if let Some((object, layer)) = editor
                .session
                .course
                .slide(&slide_id)
                .and_then(|slide| slide.object(&object_id))
            {
                editor.selection.object = Some(object.id.clone());
                editor.selection.layer = layer.map(str::to_owned);
            }
        }
        finish_slide_navigation(editor, previous);
        if !editor.ui.master_view && (path.contains("/triggers/") || path.ends_with("/triggers")) {
            crate::dock::request_bottom_tab(editor, crate::BottomTab::Triggers);
        }
        if path.ends_with("/revisit") {
            crate::dock::request_properties_tab(editor, crate::properties::PropertiesTab::Slide);
        } else if !editor.ui.master_view
            && let Some(state_name) = state_name_from_issue_path(
                &editor.session.course,
                &editor.selection.slide,
                editor.selection.object.as_deref(),
                path,
            )
        {
            editor.preview_navigated_state(state_name);
        }
    }
}

/// What was clicked on the Accessibility tab.
#[derive(Default)]
struct AccessibilityPicks {
    /// The slide and object of a finding.
    finding: Option<(Option<String>, Option<String>)>,
    suggest_alt: bool,
    fix_contrast: bool,
    fix_all: bool,
    fix_one: Option<AuditFixRequest>,
    go_to: Option<AuditTarget>,
    accept_toggle: Option<(AuditFindingSummary, bool)>,
}

/// The findings slide by slide, the slides with errors first, and in each the errors
/// before the warnings and the notes.
fn accessibility_order(editor: &Editor) -> Vec<usize> {
    let findings = &editor.ui.audit_findings;
    let rank = |severity: &str| match severity {
        "error" => 0_u8,
        "warning" => 1,
        _ => 2,
    };
    // Per slide: its worst finding and where it first comes.
    let mut slides: std::collections::HashMap<Option<&str>, (u8, usize)> =
        std::collections::HashMap::new();
    for (index, finding) in findings.iter().enumerate() {
        let worst = rank(&finding.severity);
        slides
            .entry(finding.slide.as_deref())
            .and_modify(|(known, _)| *known = worst.min(*known))
            .or_insert((worst, index));
    }
    let mut order: Vec<usize> = (0..findings.len()).collect();
    order.sort_by_key(|index| {
        findings.get(*index).map(|finding| {
            (
                slides.get(&finding.slide.as_deref()).copied(),
                rank(&finding.severity),
                *index,
            )
        })
    });
    order
}

/// The heading over the findings of one slide.
fn finding_place(editor: &Editor, slide: Option<&str>) -> String {
    let Some(id) = slide else {
        return tl!("Whole course").to_owned();
    };
    let title = crate::triggers::slide_title_or_id(&editor.session.course, id);
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    match crate::doc_tabs::slide_number(&editor.session.course, id) {
        Some(number) => format!("{} {title}", crate::i18n::ltr(&number)),
        None => title,
    }
}

fn audit_fix_button_label(fix: &AuditFix) -> &'static str {
    match fix {
        AuditFix::Safe(AuditRepair::FocusOrder { .. })
        | AuditFix::OneAtATime(AuditRepair::FocusOrder { .. }) => tl!("Fix tab order"),
        AuditFix::Safe(AuditRepair::PhoneOrder { .. })
        | AuditFix::OneAtATime(AuditRepair::PhoneOrder { .. }) => tl!("Clear phone place"),
        AuditFix::Safe(AuditRepair::ClearDecorative { .. })
        | AuditFix::OneAtATime(AuditRepair::ClearDecorative { .. }) => tl!("No longer decorative"),
        AuditFix::Safe(AuditRepair::SlideTitle { .. })
        | AuditFix::OneAtATime(AuditRepair::SlideTitle { .. }) => tl!("Use slide text as title"),
        AuditFix::Safe(AuditRepair::TextSize { .. })
        | AuditFix::OneAtATime(AuditRepair::TextSize { .. }) => tl!("Make the text 16 px"),
        AuditFix::Safe(AuditRepair::TargetSize { .. })
        | AuditFix::OneAtATime(AuditRepair::TargetSize { .. }) => tl!("Make it larger"),
        AuditFix::Safe(AuditRepair::TurnOffAutoplay { .. })
        | AuditFix::OneAtATime(AuditRepair::TurnOffAutoplay { .. }) => tl!("Turn off autoplay"),
        AuditFix::Safe(AuditRepair::ShowOnPhones { .. })
        | AuditFix::OneAtATime(AuditRepair::ShowOnPhones { .. }) => tl!("Show on phones"),
        AuditFix::GoTo(AuditTarget::AltText { .. }) => tl!("Add alt text…"),
        AuditFix::GoTo(AuditTarget::Captions { .. }) => tl!("Add captions…"),
        AuditFix::GoTo(AuditTarget::ControlName { .. }) => tl!("Add description"),
        AuditFix::GoTo(AuditTarget::Contrast { .. }) => tl!("Fix colours…"),
        AuditFix::GoTo(AuditTarget::SlideTitle { .. }) => tl!("Go to slide"),
    }
}

fn accessibility_tab(
    editor: &Editor,
    ui: &mut Ui,
    jump_to: &mut Option<(String, String)>,
) -> AccessibilityPicks {
    let p = coursecraft_render::palette(ui.ctx());
    let mut picked = AccessibilityPicks::default();
    let safe_count = editor.ui.audit_safe_fix_count;
    let has_contrast_pairs = crate::contrast_fix::has_pairs(editor);
    let has_missing_alt = editor
        .ui
        .audit_findings
        .iter()
        .any(|finding| finding.check == "alt-text" && finding.object.is_some());
    if safe_count > 0 || has_missing_alt || has_contrast_pairs {
        ui.horizontal_wrapped(|ui| {
            if safe_count > 0 {
                let label = crate::i18n::translate_with(
                    "Fix all ({n})",
                    &[("n", &crate::i18n::format_integer(safe_count))],
                );
                if ui
                    .button(label)
                    .on_hover_text(tl!(
                        "Fixes repeated tab order numbers, invalid phone places, decorative controls that already have a name, and empty slide titles in one step."
                    ))
                    .clicked()
                {
                    picked.fix_all = true;
                }
            }
            if has_missing_alt && ui.button(tl!("Suggest alt text…")).clicked() {
                picked.suggest_alt = true;
            }
            if has_contrast_pairs && ui.button(tl!("Fix hard-to-read colours…")).clicked() {
                picked.fix_contrast = true;
            }
        });
    }
    if editor.ui.audit_findings.is_empty() {
        ui.label(
            coursecraft_render::small(tl!("No automated accessibility findings."))
                .color(p.text_secondary),
        );
    } else {
        let mut shown: Option<Option<&str>> = None;
        for idx in accessibility_order(editor) {
            let Some(finding) = editor.ui.audit_findings.get(idx) else {
                continue;
            };
            if shown != Some(finding.slide.as_deref()) {
                if shown.is_some() {
                    ui.add_space(coursecraft_render::SPACE_SM);
                }
                shown = Some(finding.slide.as_deref());
                ui.label(RichText::new(finding_place(editor, finding.slide.as_deref())).strong());
            }
            let color = match finding.severity.as_str() {
                "error" => p.danger,
                "warning" => p.warning,
                _ => p.text_secondary,
            };
            let slide = finding
                .slide
                .as_deref()
                .and_then(|id| editor.session.course.slide(id));
            let object = finding.object.as_deref().map_or_else(String::new, |id| {
                let name = slide.map_or_else(
                    || id.to_owned(),
                    |slide| crate::triggers::object_name(slide, id),
                );
                format!(" {name}")
            });
            let message = crate::i18n::t_msg(&crate::issue_text::message_for_people(
                slide,
                &finding.message,
            ));
            let label = crate::i18n::translate_with(
                "{severity} [{criterion}]{object} — {message}",
                &[
                    ("severity", &crate::i18n::t_msg(&finding.severity)),
                    (
                        "criterion",
                        &crate::i18n::ltr(&crate::i18n::t_msg(&finding.criterion)),
                    ),
                    ("object", &object),
                    ("message", &message),
                ],
            );
            if ui
                .add(egui::Button::new(RichText::new(label).color(color)).wrap())
                .on_hover_text(tl!("Click to select the referenced slide and object"))
                .clicked()
            {
                let target_object = if finding.objects.len() == 1 {
                    finding.objects.first().cloned()
                } else if finding.objects.is_empty() {
                    finding.object.clone()
                } else {
                    None
                };
                picked.finding = Some((finding.slide.clone(), target_object));
            }
            if !finding.objects.is_empty() {
                show_object_jump_buttons(
                    ui,
                    &editor.session.course,
                    ("audit", idx),
                    finding.slide.as_deref(),
                    &finding.objects,
                    jump_to,
                );
            }
            ui.label(
                coursecraft_render::small(crate::i18n::translate_with(
                    "Fix: {fix}",
                    &[("fix", &crate::i18n::t_msg(&finding.fix))],
                ))
                .color(p.text_secondary),
            );
            let fix = editor.ui.audit_fixes.get(idx).and_then(Option::as_ref);
            ui.horizontal_wrapped(|ui| {
                ui.add_space(12.0);
                if let Some(fix) = fix {
                    let button_label = audit_fix_button_label(fix);
                    ui.push_id(("audit_fix", idx), |ui| {
                        if ui.small_button(button_label).clicked() {
                            match fix {
                                AuditFix::Safe(_) | AuditFix::OneAtATime(_) => {
                                    picked.fix_one = Some(AuditFixRequest {
                                        check: finding.check.clone(),
                                        slide: finding.slide.clone(),
                                        object: finding.object.clone(),
                                    });
                                }
                                AuditFix::GoTo(target) => {
                                    picked.go_to = Some(target.clone());
                                }
                            }
                        }
                    });
                }
                ui.push_id(("audit_accept", idx), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                coursecraft_render::small(tl!("This is fine"))
                                    .color(p.text_secondary),
                            )
                            .frame(false),
                        )
                        .on_hover_text(tl!(
                            "Takes this off the list. It comes back if you change what it is about."
                        ))
                        .clicked()
                    {
                        picked.accept_toggle = Some((finding.clone(), true));
                    }
                });
            });
        }
    }
    if !editor.ui.audit_accepted.is_empty() {
        ui.add_space(coursecraft_render::SPACE_MD);
        let header = crate::i18n::translate_with(
            "Accepted ({n})",
            &[(
                "n",
                &crate::i18n::format_integer(editor.ui.audit_accepted.len()),
            )],
        );
        egui::CollapsingHeader::new(RichText::new(header).color(p.text_secondary))
            .id_salt("audit_accepted")
            .default_open(false)
            .show(ui, |ui| {
                for (idx, finding) in editor.ui.audit_accepted.iter().enumerate() {
                    let slide = finding
                        .slide
                        .as_deref()
                        .and_then(|id| editor.session.course.slide(id));
                    let place = finding_place(editor, finding.slide.as_deref());
                    let object = finding.object.as_deref().map_or_else(String::new, |id| {
                        let name = slide.map_or_else(
                            || id.to_owned(),
                            |slide| crate::triggers::object_name(slide, id),
                        );
                        format!(" {name}")
                    });
                    let message = crate::i18n::t_msg(&crate::issue_text::message_for_people(
                        slide,
                        &finding.message,
                    ));
                    let label = crate::i18n::translate_with(
                        "{severity} [{criterion}]{object} — {message}",
                        &[
                            ("severity", &crate::i18n::t_msg(&finding.severity)),
                            (
                                "criterion",
                                &crate::i18n::ltr(&crate::i18n::t_msg(&finding.criterion)),
                            ),
                            ("object", &object),
                            ("message", &message),
                        ],
                    );
                    ui.horizontal_wrapped(|ui| {
                        let line = crate::i18n::translate_with(
                            "{place}: {label}",
                            &[("place", &place), ("label", &label)],
                        );
                        ui.label(coursecraft_render::small(line).color(p.text_secondary));
                        ui.push_id(("audit_undo_accept", idx), |ui| {
                            if ui.small_button(tl!("Undo")).clicked() {
                                picked.accept_toggle = Some((finding.clone(), false));
                            }
                        });
                    });
                }
            });
    }
    picked
}

/// The Check course window, while it is open.
fn check_window(editor: &mut Editor, ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    if !editor.ui.show_validation_window {
        editor.ui.check_shown = false;
    }
    if editor.ui.show_validation_window {
        if editor.ui.audit_dirty {
            editor.refresh_audit_now();
        }
        let mut path_to_navigate: Option<(String, Option<String>)> = None;
        let mut audit_to_navigate = None;
        let mut jump_to: Option<(String, String)> = None;
        let mut fix_to_apply: Option<LogicFix> = None;
        let mut suggest_alt = false;
        let mut fix_contrast = false;
        let mut fix_all = false;
        let mut fix_one: Option<AuditFixRequest> = None;
        let mut audit_go_to: Option<AuditTarget> = None;
        let mut accept_toggle: Option<(AuditFindingSummary, bool)> = None;
        let mut open = editor.ui.show_validation_window;
        let mut close = false;
        if !editor.ui.check_shown {
            editor.ui.check_shown = true;
            // Open on the category that has something to say.
            let problems = !editor.ui.validation_issues.is_empty();
            let findings = !editor.ui.audit_findings.is_empty();
            editor.ui.check_tab = match editor.ui.check_tab {
                CheckTab::Problems if !problems && findings => CheckTab::Accessibility,
                CheckTab::Accessibility if !findings && problems => CheckTab::Problems,
                tab => tab,
            };
        }
        Dialog::new(
            tl!("Check course"),
            egui::Id::unique(("coursecraft_dialog", "Check course")),
        )
        .open(&mut open)
        .width(crate::dialog::DIALOG_LARGE)
        .height(crate::dialog::DIALOG_LARGE_HEIGHT)
        .show_with_footer(ui.ctx(), |dialog| {
            let problems = counted(tl!("Problems"), editor.ui.validation_issues.len());
            let accessibility = counted(tl!("Accessibility"), editor.ui.audit_findings.len());
            let categories = [
                Category::new(CheckTab::Problems, Icon::WarningCircle, &problems),
                Category::new(CheckTab::Accessibility, Icon::Eye, &accessibility),
                Category::new(CheckTab::ByHand, Icon::ListChecks, tl!("Check by hand")),
            ];
            let mut tab = editor.ui.check_tab;
            dialog.categories(&mut tab, &categories, |dialog, tab| {
                dialog.body(|ui| {
                    editor.ui.check_tab = tab;
                    match tab {
                        CheckTab::Problems => {
                            if editor.ui.validation_issues.is_empty() {
                                ui.label(tl!("No validation issues found."));
                            } else {
                                for (idx, issue) in editor.ui.validation_issues.iter().enumerate() {
                                    let color = match issue.severity.as_str() {
                                        "error" => p.danger,
                                        "warning" => p.warning,
                                        _ => p.text_secondary,
                                    };
                                    let path_label =
                                        format_issue_path(&editor.session.course, &issue.path);
                                    let slide = slide_id_for_issue_path(
                                        &editor.session.course,
                                        &issue.path,
                                    );
                                    let message = crate::issue_text::message_for_people(
                                        slide
                                            .as_deref()
                                            .and_then(|id| editor.session.course.slide(id)),
                                        &issue.message,
                                    );
                                    let message = crate::i18n::t_msg(&message);
                                    let label = crate::i18n::translate_with(
                                        "{path} — {message}",
                                        &[("path", &path_label), ("message", &message)],
                                    );
                                    if ui
                                        .add(
                                            egui::Button::new(RichText::new(label).color(color))
                                                .wrap(),
                                        )
                                        .on_hover_text(tl!(
                                            "Click to select referenced slide/object"
                                        ))
                                        .clicked()
                                    {
                                        let single = if issue.objects.len() == 1 {
                                            issue.objects.first().cloned()
                                        } else {
                                            None
                                        };
                                        path_to_navigate = Some((issue.path.clone(), single));
                                    }
                                    if !issue.objects.is_empty() {
                                        let slide_id = slide_id_for_issue_path(
                                            &editor.session.course,
                                            &issue.path,
                                        );
                                        show_object_jump_buttons(
                                            ui,
                                            &editor.session.course,
                                            ("validation", idx),
                                            slide_id.as_deref(),
                                            &issue.objects,
                                            &mut jump_to,
                                        );
                                    }
                                    if let Some(fix) =
                                        coursecraft_course::logic_guard::suggest_logic_fix(
                                            &editor.session.course,
                                            &issue.path,
                                            &issue.message,
                                        )
                                    {
                                        let fix_label = match &fix {
                                            LogicFix::MoveTriggerBefore { .. } => {
                                                tl!("Move before the jump")
                                            }
                                            LogicFix::KeepOtherLayersVisible { .. } => {
                                                tl!("Keep other layers visible")
                                            }
                                            LogicFix::AllowBaseClicks { .. } => {
                                                tl!("Allow clicks on base slide")
                                            }
                                        };
                                        ui.horizontal(|ui| {
                                            ui.add_space(12.0);
                                            ui.push_id(idx, |ui| {
                                                if ui.small_button(fix_label).clicked() {
                                                    fix_to_apply = Some(fix);
                                                }
                                            });
                                        });
                                    }
                                }
                            }
                        }
                        CheckTab::Accessibility => {
                            if editor.ui.audit_fixes_revision != Some(editor.session.revision) {
                                editor.refresh_audit_fixes_cache();
                            }
                            let picked = accessibility_tab(editor, ui, &mut jump_to);
                            audit_to_navigate = picked.finding;
                            suggest_alt = picked.suggest_alt;
                            fix_contrast = picked.fix_contrast;
                            fix_all = picked.fix_all;
                            fix_one = picked.fix_one;
                            audit_go_to = picked.go_to;
                            accept_toggle = picked.accept_toggle;
                        }
                        CheckTab::ByHand => {
                            ui.label(
                                coursecraft_render::small(tl!(
                                    "Automated checks only. These still need a person:"
                                ))
                                .color(p.text_secondary),
                            );
                            for check in &editor.ui.audit_manual_checks {
                                ui.label(
                                    coursecraft_render::small(crate::i18n::translate_with(
                                        "• {check}",
                                        &[("check", tl!(check.as_str()))],
                                    ))
                                    .color(p.text_secondary),
                                );
                            }
                        }
                    }
                })
            });
            let ((), closed) = dialog.actions_with(Actions::close(), |ui| {
                crate::course_report_ui::show_report_actions(editor, ui);
            });
            close = closed.is_some();
        });
        editor.ui.show_validation_window = open && !close;

        if let Some((path, single_object)) = path_to_navigate {
            open_issue(editor, &path, single_object);
        }
        if let Some((slide, object)) = audit_to_navigate {
            if slide.is_none() {
                editor.ui.story_view = false;
                editor.ui.master_view = false;
                editor.ui.feedback_layouts_view = false;
                editor.ui.pending_apply_feedback = None;
                editor.ui.master_view_return_slide = None;
                editor.open_course_info(crate::course_settings::CourseSettingsTab::General);
            } else {
                let previous = editor.selection.slide.clone();
                if navigate_to_audit_finding(
                    &editor.session.course,
                    &mut editor.selection,
                    slide.as_deref(),
                    object.as_deref(),
                ) {
                    finish_slide_navigation(editor, previous);
                }
            }
        }
        if let Some((slide_id, object_id)) = jump_to {
            go_to_finding(editor, &slide_id, Some(&object_id));
        }
        if suggest_alt {
            editor.open_alt_text_dialog();
        }
        if fix_contrast {
            crate::contrast_fix::open(editor);
        }
        if fix_all {
            apply_audit_fix_all(editor);
        }
        if let Some(req) = fix_one {
            apply_audit_fix_one(editor, req);
        }
        if let Some((finding, accept)) = accept_toggle {
            toggle_accept_finding(editor, &finding, accept);
        }
        if let Some(target) = audit_go_to {
            go_to_audit_target(editor, target);
        }
        if let Some(fix) = fix_to_apply {
            apply_logic_fix(editor, fix);
        }
    }

    // Error history popup window
    if editor.ui.show_error_history_window {
        let mut open = editor.ui.show_error_history_window;
        let mut close = false;
        Dialog::new(
            tl!("Error history"),
            egui::Id::unique(("coursecraft_dialog", "Error history")),
        )
        .open(&mut open)
        .width(crate::dialog::DIALOG_MEDIUM)
        .show_with_footer(ui.ctx(), |dialog| {
            dialog.body(|ui| {
                if editor.ui.error_history.is_empty() {
                    ui.label(tl!("No errors recorded."));
                } else {
                    for (idx, err) in editor.ui.error_history.iter().enumerate() {
                        ui.label(format!("{}. {}", idx + 1, crate::i18n::t_msg(err)));
                    }
                }
            });
            close = dialog.actions(Actions::close()).is_some();
        });
        editor.ui.show_error_history_window = open && !close;
    }

    crate::import_report::show(editor, ui.ctx());
}

/// Go to a slide, and to an object on it or on one of its layers while it is there.
pub(crate) fn go_to_finding(editor: &mut Editor, slide: &str, object: Option<&str>) {
    let previous = editor.selection.slide.clone();
    if navigate_to_audit_finding(
        &editor.session.course,
        &mut editor.selection,
        Some(slide),
        object,
    ) {
        finish_slide_navigation(editor, previous);
    }
}

/// The categories of the Check course dialog.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CheckTab {
    /// Things that stop the course from working or publishing.
    #[default]
    Problems,
    /// What the automatic accessibility check found.
    Accessibility,
    /// What only a person can check.
    ByHand,
}

/// "Problems (3)", or only the name when there is nothing.
fn counted(name: &str, count: usize) -> String {
    if count == 0 {
        name.to_owned()
    } else {
        crate::i18n::translate_with(
            "{name} ({count})",
            &[
                ("name", name),
                ("count", &crate::i18n::format_integer(count)),
            ],
        )
    }
}

fn apply_audit_fix_all(editor: &mut Editor) {
    let Some(res) = editor.run("course.fix_accessibility", serde_json::json!({})) else {
        return;
    };
    editor.refresh_audit_now();
    let fixed = res
        .get("fixed")
        .and_then(serde_json::Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0);
    let left = res
        .get("left")
        .and_then(serde_json::Value::as_array)
        .map_or(editor.ui.audit_findings.len(), Vec::len);
    if fixed > 0 {
        editor.set_status(crate::i18n::translate_with(
            "Fixed {n} things. {m} still need you.",
            &[
                ("n", &crate::i18n::format_integer(fixed)),
                ("m", &crate::i18n::format_integer(left)),
            ],
        ));
    }
}

fn apply_audit_fix_one(editor: &mut Editor, req: AuditFixRequest) {
    if editor
        .run(
            "course.fix_accessibility",
            serde_json::json!({ "fixes": [req] }),
        )
        .is_some()
    {
        editor.refresh_audit_now();
    }
}

fn toggle_accept_finding(editor: &mut Editor, finding: &AuditFindingSummary, accept: bool) {
    if editor
        .run(
            "course.accept_finding",
            serde_json::json!({
                "check": finding.check,
                "slide": finding.slide,
                "object": finding.object,
                "message": finding.message,
                "accept": accept,
            }),
        )
        .is_some()
    {
        editor.refresh_audit_now();
    }
}

fn go_to_audit_target(editor: &mut Editor, target: AuditTarget) {
    match target {
        AuditTarget::AltText { slide, object } => {
            if let Some(object) = object {
                go_to_finding(editor, &slide, Some(&object));
                editor.open_alt_text_dialog();
            } else {
                go_to_finding(editor, &slide, None);
                editor.ui.show_validation_window = false;
                crate::panels::open_at(editor, crate::dock::Panel::Question, None);
            }
        }
        AuditTarget::Captions { slide, object } => {
            go_to_finding(editor, &slide, Some(&object));
            editor.open_captions_editor(&slide, &object);
        }
        AuditTarget::Contrast { slide, object } => {
            go_to_finding(editor, &slide, object.as_deref());
            crate::contrast_fix::open(editor);
        }
        AuditTarget::ControlName { slide, object } => {
            go_to_finding(editor, &slide, Some(&object));
            editor.ui.editing_state = None;
            editor.ui.show_validation_window = false;
            crate::panels::open_at(
                editor,
                crate::dock::Panel::Properties,
                Some(crate::panels::Section::ObjectA11y),
            );
            editor.ui.focus_a11y_description = true;
        }
        AuditTarget::SlideTitle { slide } => {
            go_to_finding(editor, &slide, None);
            editor.ui.show_validation_window = false;
            crate::panels::open_at(
                editor,
                crate::dock::Panel::Properties,
                Some(crate::panels::Section::SlideGeneral),
            );
            editor.ui.focus_slide_title = true;
        }
    }
}

fn apply_logic_fix(editor: &mut Editor, fix: LogicFix) {
    let applied = match fix {
        LogicFix::MoveTriggerBefore {
            slide,
            layer,
            from,
            to,
        } => editor
            .run(
                "trigger.move",
                serde_json::json!({
                    "slide": slide,
                    "layer": layer,
                    "from": from,
                    "to": to,
                }),
            )
            .is_some(),
        LogicFix::KeepOtherLayersVisible { slide, layer } => editor
            .run(
                "layer.update",
                serde_json::json!({
                    "slide": slide,
                    "layer": layer,
                    "hide_other_layers": false,
                }),
            )
            .is_some(),
        LogicFix::AllowBaseClicks { slide, layer } => editor
            .run(
                "layer.update",
                serde_json::json!({
                    "slide": slide,
                    "layer": layer,
                    "prevent_base_clicks": false,
                }),
            )
            .is_some(),
    };
    if applied {
        editor.refresh_validate_only();
    }
}

fn draw_status_pill(
    ui: &mut Ui,
    text: &str,
    a11y_label: &str,
    hover_text: &str,
    min_guard_w: f32,
    p: &coursecraft_render::Palette,
) -> bool {
    let font = egui::TextStyle::Small.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, p.text_secondary);
    let pill_w = (10.0 + galley.size().x + 10.0).max(24.0);
    if ui.available_width() < pill_w.max(min_guard_w) + 12.0 {
        return false;
    }
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(pill_w, 24.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, a11y_label.to_owned()));
    let bg = if resp.is_pointer_button_down_on() {
        p.pressed
    } else if resp.hovered() {
        p.hover
    } else {
        p.input
    };
    let pill_border = if resp.hovered() {
        p.border_strong
    } else {
        p.border
    };
    ui.painter().rect(
        rect,
        egui::CornerRadius::same(12),
        bg,
        egui::Stroke::new(1.0, pill_border),
        egui::StrokeKind::Inside,
    );
    crate::widgets::paint_focus_ring(ui, rect, 12, &resp);
    let resp = crate::widgets::with_pointer(resp, true);
    let text_pos = egui::pos2(rect.min.x + 10.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(text_pos, galley, p.text_secondary);
    resp.on_hover_text(hover_text).clicked()
}

fn slide_position_label(editor: &Editor) -> Option<String> {
    if editor.ui.feedback_layouts_view
        || editor
            .session
            .course
            .is_feedback_layouts(&editor.selection.slide)
    {
        return Some(tl!("Feedback layouts").to_owned());
    }
    if editor.is_component_view() {
        return Some(tl!("Component").to_owned());
    }
    if editor.ui.master_view {
        return Some(tl!("Master view").to_owned());
    }
    if editor
        .session
        .course
        .bank_slide(&editor.selection.slide)
        .is_some()
    {
        return Some(tl!("Question bank").to_owned());
    }
    let total: usize = editor
        .session
        .course
        .scenes
        .iter()
        .map(|s| s.slides.len())
        .sum();
    if total == 0 {
        return None;
    }
    let pos = editor
        .session
        .course
        .scenes
        .iter()
        .flat_map(|s| s.slides.iter())
        .position(|s| s.id == editor.selection.slide)?;
    let n = (pos + 1).to_string();
    let m = total.to_string();
    Some(craft_i18n::fmt(
        tl!("Slide {n} of {m}"),
        &[("n", &n), ("m", &m)],
    ))
}

fn show_status_zoom_controls(editor: &mut Editor, ui: &mut Ui, p: &coursecraft_render::Palette) {
    let fit_label = tl!("Fit");
    let fit_hover = if editor.ui.story_view {
        tl!("Fit course map to view")
    } else {
        tl!("Fit slide to view")
    };
    if draw_status_pill(ui, fit_label, fit_label, fit_hover, 36.0, p) {
        if editor.ui.story_view {
            crate::course_map::fit_map(editor);
        } else {
            editor.ui.zoom = crate::ZoomLevel::Fit;
        }
    }

    let map_zoom = crate::course_map_view::clamp_zoom(editor.ui.course_map.view.zoom);
    let zoom_pct = if editor.ui.story_view {
        (map_zoom * 100.0).round() as i32
    } else {
        editor.effective_zoom_percent()
    };
    let pct_text = format!("{zoom_pct}%");
    let pct_a11y = craft_i18n::fmt(tl!("Zoom {pct}"), &[("pct", &pct_text)]);
    if draw_status_pill(ui, &pct_text, &pct_a11y, tl!("Reset zoom to 100%"), 44.0, p) {
        if editor.ui.story_view {
            editor.ui.course_map.view.zoom = 1.0;
        } else {
            editor.ui.zoom = crate::ZoomLevel::Percent100;
        }
    }

    if ui.available_width() < 150.0 {
        return;
    }
    // Drawn right to left: in, slider, out.
    if crate::widgets::icon_button(
        ui,
        coursecraft_render::Icon::MagnifyingGlassPlus,
        tl!("Zoom in"),
    )
    .clicked()
    {
        if editor.ui.story_view {
            editor.ui.course_map.view.zoom = crate::course_map_view::zoom_by(map_zoom, 1.25);
        } else {
            editor.ui.zoom = editor.zoom_in_level();
        }
    }
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = 100.0;
        // The rail has to show on the bar, on both sides of the knob.
        ui.visuals_mut().widgets.inactive.bg_fill = p.text_tertiary;
        let (now, max) = if editor.ui.story_view {
            (map_zoom * 100.0, 200.0)
        } else {
            (editor.effective_zoom_percent() as f32, 400.0)
        };
        let mut pct = now.round().clamp(25.0, max);
        // Even steps by eye: half the size is as far from 100% as double.
        let slider = egui::Slider::new(&mut pct, 25.0..=max)
            .logarithmic(true)
            .show_value(false);
        if ui.add(slider).on_hover_text(tl!("Zoom")).changed() {
            if editor.ui.story_view {
                editor.ui.course_map.view.zoom = crate::course_map_view::clamp_zoom(pct / 100.0);
            } else {
                editor.ui.zoom = crate::ZoomLevel::Custom(pct / 100.0);
            }
        }
    });
    if crate::widgets::icon_button(
        ui,
        coursecraft_render::Icon::MagnifyingGlassMinus,
        tl!("Zoom out"),
    )
    .clicked()
    {
        if editor.ui.story_view {
            editor.ui.course_map.view.zoom = crate::course_map_view::zoom_by(map_zoom, 0.8);
        } else {
            editor.ui.zoom = editor.zoom_out_level();
        }
    }
}

fn show_status_right_strip(
    editor: &mut Editor,
    ui: &mut Ui,
    p: &coursecraft_render::Palette,
    bar: egui::Rect,
) {
    // First, so it is the last thing in the corner.
    crate::languages::show_status(editor, ui, bar);
    show_status_zoom_controls(editor, ui, p);

    let slide_size = editor.session.course.slide_size;
    let size_text = format!("{} × {} px", slide_size.w, slide_size.h);
    let ratio = crate::slide_size_dialog::format_aspect_ratio(slide_size.w, slide_size.h);
    let size_a11y = craft_i18n::fmt(tl!("Slide size {size}"), &[("size", &size_text)]);
    let size_hover = craft_i18n::fmt(
        tl!("Slide size ({ratio}) — click to change"),
        &[("ratio", &ratio)],
    );
    if draw_status_pill(ui, &size_text, &size_a11y, &size_hover, 96.0, p) {
        editor.open_slide_size_dialog();
    }

    let theme_name = tl!(crate::ribbon::gallery::active_theme_name(
        &editor.session.course.theme
    ));
    let theme_a11y = craft_i18n::fmt(tl!("Theme {name}"), &[("name", theme_name)]);
    if draw_status_pill(
        ui,
        theme_name,
        &theme_a11y,
        tl!("Change the theme colours"),
        56.0,
        p,
    ) {
        crate::theme_dialog::open_theme_colours(editor);
    }

    if let Some(pos_label) = slide_position_label(editor) {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let galley = ui
            .painter()
            .layout_no_wrap(pos_label.clone(), font, p.text_secondary);
        if ui.available_width() >= galley.size().x + 24.0 {
            ui.label(coursecraft_render::small(&pos_label).color(p.text_secondary));
        }
    }
}
