//! M111 s6: long and tall translated text layout verification and screenshot capture.
//!
//! Checks that English dimensions remain unchanged while taller and longer
//! translations fit without clipping, overlapping, or dropping tooltips.

use crate::dock::Panel;
use crate::properties::PropertiesTab;
use crate::test_harness::TestHarness;
use coursecraft_course::{Action, Event, SlideTarget, Trigger, Value, ValueSource, VarOp};
use coursecraft_engine::Session;
use coursecraft_render::ThemeMode;
use egui::epaint::{ClippedShape, Shape};
use egui::{FontFamily, Pos2, Rect, pos2, vec2};

const SWEEP_LOCALES: &[&str] = &["de", "ru", "ta", "kn", "ja", "ar", "ur"];
const SWEEP_SIZES: &[(f32, f32)] = &[(1440.0, 900.0), (1280.0, 720.0)];

#[derive(Debug, Clone)]
pub(super) struct PaintedText {
    pub(super) text: String,
    pub(super) rect: Rect,
    /// Full layout bounds (`galley.rect`), including trailing glyphs/padding.
    #[allow(dead_code)]
    layout_rect: Rect,
    /// Per-row ink bounds (`row.visuals.mesh_bounds`) in screen coordinates.
    row_glyph_boxes: Vec<Rect>,
    /// Per-row logical origin x (in screen coordinates) for non-empty rows.
    row_origin_xs: Vec<f32>,
    /// Per-row text content for non-empty rows.
    row_texts: Vec<String>,
    /// Horizontal alignment of the galley job.
    halign: egui::Align,
    /// Whether the galley job used justification.
    justify: bool,
    pub(super) clip_rect: Rect,
    pub(super) visible_rect: Rect,
    pub(super) elided: bool,
    layer_id: egui::LayerId,
}

pub(super) fn collect_texts(shapes: &[ClippedShape], out: &mut Vec<PaintedText>) {
    fn walk(shape: &Shape, clip_rect: Rect, layer_id: egui::LayerId, out: &mut Vec<PaintedText>) {
        match shape {
            Shape::Vec(children) => {
                for child in children {
                    walk(child, clip_rect, layer_id, out);
                }
            }
            Shape::Text(t) => {
                let raw = t.galley.text();
                let text = raw.trim();
                if text.is_empty() {
                    return;
                }
                let is_icon = t.galley.job.sections.iter().all(|s| {
                    matches!(
                        &s.format.font_id.family,
                        FontFamily::Name(n) if n.as_ref() == "phosphor" || n.as_ref() == "phosphor-fill"
                    )
                });
                if is_icon {
                    return;
                }
                let rect = t.visual_bounding_rect();
                let layout_rect = t.galley.rect.translate(t.pos.to_vec2());
                let row_glyph_boxes: Vec<Rect> = t
                    .galley
                    .rows
                    .iter()
                    .filter_map(|placed| {
                        let mb = placed.row.visuals.mesh_bounds;
                        if !mb.is_positive() || !mb.is_finite() {
                            return None;
                        }
                        let shifted = mb.translate(t.pos.to_vec2() + placed.pos.to_vec2());
                        (shifted.width() > 0.5 && shifted.height() > 0.5).then_some(shifted)
                    })
                    .collect();
                let row_origin_xs: Vec<f32> = t
                    .galley
                    .rows
                    .iter()
                    .filter(|placed| {
                        placed.row.visuals.mesh_bounds.is_positive()
                            && placed.row.visuals.mesh_bounds.is_finite()
                    })
                    .map(|placed| t.pos.x + placed.pos.x)
                    .collect();
                let row_texts: Vec<String> = t
                    .galley
                    .rows
                    .iter()
                    .filter(|placed| {
                        placed.row.visuals.mesh_bounds.is_positive()
                            && placed.row.visuals.mesh_bounds.is_finite()
                    })
                    .map(|placed| placed.row.text())
                    .collect();
                if !rect.is_positive()
                    || !rect.is_finite()
                    || rect.width() < 1.0
                    || rect.height() < 1.0
                {
                    return;
                }
                // Skip pure 1-glyph punctuation/symbols like "×", "•", "…".
                if text.chars().count() == 1 && !text.chars().any(|c| c.is_alphanumeric()) {
                    return;
                }
                let visible_rect = rect.intersect(clip_rect);
                out.push(PaintedText {
                    text: text.to_owned(),
                    rect,
                    layout_rect,
                    row_glyph_boxes,
                    row_origin_xs,
                    row_texts,
                    halign: t.galley.job.halign,
                    justify: t.galley.job.justify,
                    clip_rect,
                    visible_rect,
                    elided: t.galley.elided,
                    layer_id,
                });
            }
            _ => {}
        }
    }
    for cs in shapes {
        walk(&cs.shape, cs.clip_rect, egui::LayerId::background(), out);
    }
}

pub(super) fn collect_modal_texts(
    shapes: &[ClippedShape],
    screen: Rect,
    out: &mut Vec<PaintedText>,
) {
    // Only inspect text painted strictly after the full-screen modal backdrop (if present).
    let start = shapes
        .iter()
        .rposition(|cs| match &cs.shape {
            Shape::Rect(r) => {
                r.rect.width() >= screen.width() - 4.0
                    && r.rect.height() >= screen.height() - 4.0
                    && r.fill.a() > 0
                    && r.fill.a() < 250
            }
            _ => false,
        })
        .map_or(0, |idx| idx + 1);
    if start == 0 {
        // Fallback for non-modal dialogs: take shapes in the trailing window clip region.
        if let Some(last) = shapes.last() {
            let win_clip = last.clip_rect;
            let subset: Vec<ClippedShape> = shapes
                .iter()
                .filter(|cs| cs.clip_rect == win_clip)
                .cloned()
                .collect();
            collect_texts(&subset, out);
            return;
        }
    }
    collect_texts(&shapes[start..], out);
}

/// Capture painted texts with layer ids by running one frame and inspecting `output.shapes`.
pub(super) fn render_with_texts(
    h: &mut TestHarness,
    locale: &str,
) -> (Vec<PaintedText>, Vec<crate::test_harness::WidgetNode>) {
    h.editor.set_language(locale);
    let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
    let mut texts = Vec::new();
    let raw_input = h.next_raw_input(Vec::new());
    let output = h.ctx.run_ui(raw_input, |ui| {
        let _ = h.editor.show(ui);
    });
    let widgets =
        crate::test_harness::extract_widget_nodes(output.platform_output.accesskit_update.as_ref());
    collect_texts(&output.shapes, &mut texts);
    output.drop_without_applying_deltas();
    (texts, widgets)
}

pub(super) fn make_sample_course() -> coursecraft_course::Course {
    let mut session = Session::blank("CourseCraft Sample");
    let first_slide_id = session.course.slides().next().map(|s| s.id.clone());
    if let Some(id) = first_slide_id {
        let _ = session.execute(
            "object.add",
            &serde_json::json!({
                "slide": id,
                "id": "obj_rect",
                "name": "Hero Box",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                "frame": { "x": 120.0, "y": 120.0, "w": 220.0, "h": 90.0 }
            }),
        );
        if let Some(slide) = session.course.slide_mut(&id) {
            slide.title = "Welcome".to_owned();
            slide.triggers.push(Trigger {
                when: Event::TimelineStarts { layer: None },
                action: Action::ShowLayer {
                    layer: "intro".into(),
                    others: None,
                },
                condition: None,
                disabled: false,
            });
            slide.triggers.push(Trigger {
                when: Event::Click {
                    object: "next_btn".into(),
                },
                action: Action::JumpToSlide {
                    target: SlideTarget::Next,
                },
                condition: None,
                disabled: false,
            });
            slide.triggers.push(Trigger {
                when: Event::TimelineEnds { layer: None },
                action: Action::SetVariable {
                    variable: "done".into(),
                    op: VarOp::Assign,
                    value: Some(ValueSource::Constant(Value::Bool(true))),
                },
                condition: None,
                disabled: false,
            });
        }
    }
    session.course
}

pub(super) fn new_docked_harness(size: (f32, f32), locale: &str) -> TestHarness {
    let course = make_sample_course();
    let mut h = TestHarness::new_with_theme(course, size, ThemeMode::Light);
    coursecraft_render::install_fonts(&h.ctx);
    let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        docked: true,
        ..crate::dock::LayoutPrefs::default()
    });
    h.editor.ui.show_welcome = false;
    h.editor.ui.has_loaded_course = true;
    h.editor.set_language(locale);
    // Warm up once so panel geometry settles.
    h.idle_frame();
    h.idle_frame();
    h
}

#[derive(Debug)]
pub(super) struct LayoutIssue {
    pub(super) kind: &'static str,
    pub(super) detail: String,
}

fn check_wrap_align(t: &PaintedText, issues: &mut Vec<LayoutIssue>) {
    let rtl_para = t
        .row_texts
        .first()
        .is_some_and(|s| craft_i18n::base_direction(s) == Some(craft_i18n::Direction::Rtl));
    if rtl_para {
        let min_ink = t
            .row_glyph_boxes
            .iter()
            .map(|r| r.max.x)
            .fold(f32::INFINITY, f32::min);
        let max_ink = t
            .row_glyph_boxes
            .iter()
            .map(|r| r.max.x)
            .fold(f32::NEG_INFINITY, f32::max);
        if (max_ink - min_ink) > 4.0 {
            issues.push(LayoutIssue {
                kind: "wrap-align",
                detail: format!(
                    "{:?} wrapped right edges drift (max_xs={:?}, rows={:?})",
                    t.text,
                    t.row_glyph_boxes
                        .iter()
                        .map(|r| r.max.x)
                        .collect::<Vec<_>>(),
                    t.row_texts,
                ),
            });
        }
    } else {
        let min_origin = t
            .row_origin_xs
            .iter()
            .copied()
            .fold(f32::INFINITY, f32::min);
        let max_origin = t
            .row_origin_xs
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max);
        let min_ink = t
            .row_glyph_boxes
            .iter()
            .map(|r| r.min.x)
            .fold(f32::INFINITY, f32::min);
        let max_ink = t
            .row_glyph_boxes
            .iter()
            .map(|r| r.min.x)
            .fold(f32::NEG_INFINITY, f32::max);
        let starts_with_fullwidth_open = t.row_texts.iter().any(|r| {
            r.chars()
                .next()
                .is_some_and(|c| matches!(c, '「' | '『' | '（' | '【' | '《' | '〈' | '“' | '‘'))
        });
        if (max_origin - min_origin) > 2.0
            || (!starts_with_fullwidth_open && (max_ink - min_ink) > 3.0)
        {
            issues.push(LayoutIssue {
                kind: "wrap-align",
                detail: format!(
                    "{:?} wrapped left edges drift (origins={:?}, ink_xs={:?}, rows={:?})",
                    t.text,
                    t.row_origin_xs,
                    t.row_glyph_boxes
                        .iter()
                        .map(|r| r.min.x)
                        .collect::<Vec<_>>(),
                    t.row_texts,
                ),
            });
        }
    }
}

pub(super) fn check_frame_texts(
    texts: &[PaintedText],
    widgets: &[crate::test_harness::WidgetNode],
    screen: Rect,
    ribbon_rect: Rect,
    status_top: f32,
    skip_canvas: Option<Rect>,
    include_vertical_chrome: bool,
) -> Vec<LayoutIssue> {
    let mut issues = Vec::new();
    let tol = 2.0_f32;
    let visible: Vec<&PaintedText> = texts
        .iter()
        .filter(|t| t.visible_rect.is_positive() && t.visible_rect.area() > 0.5)
        .filter(|t| {
            // Skip authored content inside the slide canvas area.
            skip_canvas.is_none_or(|c| !c.contains(t.rect.center()))
        })
        .collect();

    for t in &visible {
        // Horizontal clipping: any text that starts inside clip_rect but spills past left/right.
        let left_clip = t.clip_rect.min.x - t.rect.min.x;
        let right_clip = t.rect.max.x - t.clip_rect.max.x;
        if (left_clip > tol || right_clip > tol) && t.clip_rect.width() > 16.0 {
            issues.push(LayoutIssue {
                kind: "clip-x",
                detail: format!(
                    "{:?} rect={:?} clip={:?} (L={left_clip:.1}, R={right_clip:.1})",
                    t.text, t.rect, t.clip_rect
                ),
            });
        }
        // Vertical clipping in fixed chrome (ribbon and status bar).
        let in_ribbon = ribbon_rect.is_positive() && t.rect.center().y <= ribbon_rect.max.y + 1.0;
        if include_vertical_chrome {
            // Only treat bottom text as status bar chrome when its clip rect reaches the bottom
            // edge of the screen; scrollable panel rows clipped above the status bar are excluded.
            let in_status =
                t.rect.center().y >= status_top - 1.0 && t.clip_rect.max.y >= screen.max.y - 2.0;
            if in_ribbon || in_status {
                let top_clip = t.clip_rect.min.y - t.rect.min.y;
                let bot_clip = t.rect.max.y - t.clip_rect.max.y;
                let region_bot = if in_ribbon {
                    ribbon_rect.max.y
                } else {
                    screen.max.y
                };
                let edge_bot = t.rect.max.y - region_bot;
                if top_clip > tol || bot_clip > tol || edge_bot > tol {
                    issues.push(LayoutIssue {
                        kind: "clip-y",
                        detail: format!(
                            "{:?} rect={:?} clip={:?} region_bot={region_bot:.1} (T={top_clip:.1}, B={bot_clip:.1}, E={edge_bot:.1})",
                            t.text, t.rect, t.clip_rect
                        ),
                    });
                }
            }
        }
        // Check between-line glyph box (mesh_bounds) overlap on ALL multi-line texts.
        if t.row_glyph_boxes.len() >= 2 {
            for pair in t.row_glyph_boxes.windows(2) {
                let (top, bot) = (pair[0], pair[1]);
                let overlap_y = top.max.y - bot.min.y;
                if overlap_y > 0.0 && top.min.x < bot.max.x && bot.min.x < top.max.x {
                    issues.push(LayoutIssue {
                        kind: "line-touch",
                        detail: format!(
                            "{:?} row glyph boxes overlap by {overlap_y:.1}px (top={top:?}, bot={bot:?})",
                            t.text
                        ),
                    });
                }
            }
            // Wrapped UI text must not be justified (stretched word/letter gaps).
            if t.justify {
                issues.push(LayoutIssue {
                    kind: "justified",
                    detail: format!("{:?} rect={:?}", t.text, t.rect),
                });
            }
            // Reading-start-aligned wrapped lines must share one start edge
            // (left in LTR, right in RTL).
            if t.halign == egui::Align::LEFT && t.row_glyph_boxes.len() >= 2 {
                check_wrap_align(t, &mut issues);
            }
        }
        // Elided text must have an accessible widget / hover label covering it.
        if t.elided {
            let has_label = widgets.iter().any(|w| {
                w.bounds.expand(3.0).contains(t.rect.center())
                    && w.label.as_deref().is_some_and(|l| !l.trim().is_empty())
            });
            if !has_label {
                issues.push(LayoutIssue {
                    kind: "elided-no-tip",
                    detail: format!("{:?} rect={:?}", t.text, t.rect),
                });
            }
        }
    }

    // Pairwise text overlap check within the same layer & intersecting clip rects.
    for i in 0..visible.len() {
        let a = visible[i];
        if a.text.len() < 2 {
            continue;
        }
        for b in visible.iter().skip(i + 1) {
            if b.text.len() < 2 || a.layer_id != b.layer_id {
                continue;
            }
            // Skip pairs from different panel clip regions (e.g. a dialog over background).
            if (a.clip_rect.min.x - b.clip_rect.min.x).abs() > 4.0
                || (a.clip_rect.max.x - b.clip_rect.max.x).abs() > 4.0
                || (a.clip_rect.min.y - b.clip_rect.min.y).abs() > 4.0
                || (a.clip_rect.max.y - b.clip_rect.max.y).abs() > 4.0
            {
                if !a.clip_rect.intersects(b.clip_rect) {
                    continue;
                }
                // If one clip rect strictly contains the other and matches a modal area, skip.
                if (a.clip_rect.width() - b.clip_rect.width()).abs() > 80.0
                    && (a.clip_rect.height() - b.clip_rect.height()).abs() > 80.0
                {
                    continue;
                }
            }
            // Identical text drawn at virtually the exact same spot is a double-paint/shadow.
            if a.text == b.text && (a.rect.center() - b.rect.center()).length() < 3.0 {
                continue;
            }
            let inter = a.visible_rect.intersect(b.visible_rect);
            if inter.width() > 3.5 && inter.height() > 5.0 {
                let min_area = a.visible_rect.area().min(b.visible_rect.area());
                if min_area > 0.0 && inter.area() / min_area > 0.15 {
                    issues.push(LayoutIssue {
                        kind: "overlap",
                        detail: format!(
                            "{:?} {:?} overlaps {:?} {:?} (inter={:.1}x{:.1})",
                            a.text,
                            a.visible_rect,
                            b.text,
                            b.visible_rect,
                            inter.width(),
                            inter.height()
                        ),
                    });
                }
            }
        }
    }

    issues
}

#[test]
fn m111_s6_english_ribbon_and_status_heights_unchanged() {
    let h = new_docked_harness((1440.0, 900.0), "en");
    crate::i18n::set_current(crate::i18n::Lang::EN);
    let metrics = crate::ribbon::measure_metrics(&h.ctx, &h.editor);
    assert_eq!(metrics.strip_h, crate::ribbon::STRIP_H);
    assert_eq!(metrics.controls_h, crate::ribbon::widgets::CONTROLS_H);
    assert_eq!(metrics.caption_h, crate::ribbon::widgets::CAPTION_H);
    assert_eq!(metrics.small_h, crate::ribbon::widgets::SMALL_H);
    assert_eq!(
        crate::ribbon::height_for(&h.ctx, &h.editor),
        crate::ribbon::RIBBON_H
    );
    assert_eq!(
        crate::status::status_bar_height(&h.ctx),
        crate::status::STATUS_BAR_HEIGHT
    );
}

#[test]
fn m111_s6_ribbon_grows_for_taller_font_not_english() {
    let en_h = new_docked_harness((1440.0, 900.0), "en");
    crate::i18n::set_current(crate::i18n::Lang::EN);
    let en_total = crate::ribbon::height_for(&en_h.ctx, &en_h.editor);

    for locale in ["hi", "kn", "ta"] {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        h.editor.ui.ribbon.tab = "home";
        let (texts, _) = render_with_texts(&mut h, locale);
        let ribbon_h = crate::ribbon::height_for(&h.ctx, &h.editor);
        assert!(
            ribbon_h >= en_total,
            "{locale}: ribbon height {ribbon_h} shrank below English {en_total}"
        );
        // Every ribbon text must sit completely inside the ribbon panel vertically.
        let rrect = h.editor.ui.ribbon.rect;
        for t in &texts {
            if t.rect.center().y <= rrect.max.y {
                assert!(
                    t.rect.max.y <= rrect.max.y + 1.5,
                    "{locale}: ribbon text {:?} cut at bottom ({:.1} > {:.1})",
                    t.text,
                    t.rect.max.y,
                    rrect.max.y
                );
            }
        }
    }
}

#[test]
fn m111_s6_triggers_header_and_wrapped_span_clickable() {
    for locale in ["kn", "ta", "de", "ru"] {
        let mut h = new_docked_harness((1280.0, 720.0), locale);
        crate::dock::reveal(&mut h.editor, Panel::Triggers);
        let (texts, widgets) = render_with_texts(&mut h, locale);
        let panel_rect = h
            .editor
            .ui
            .dock
            .rects
            .iter()
            .find(|(p, _)| *p == Panel::Triggers)
            .map(|(_, r)| *r)
            .expect("Triggers panel rect");

        let header = crate::tl!("Triggers on this slide");
        let vars = crate::tl!("Variables");
        let header_t = texts
            .iter()
            .find(|t| t.text == header && panel_rect.contains(t.rect.center()));
        let vars_t = texts
            .iter()
            .find(|t| t.text == vars && panel_rect.contains(t.rect.center()));

        if let Some(ht) = header_t {
            assert!(
                ht.rect.min.x >= panel_rect.min.x + 5.0,
                "{locale}: Triggers header {:?} starts outside left padding ({:.1} < {:.1})",
                ht.text,
                ht.rect.min.x,
                panel_rect.min.x + 5.0
            );
            if let Some(vt) = vars_t {
                assert!(
                    !ht.rect.intersects(vt.rect),
                    "{locale}: Triggers header {:?} overlaps Variables {:?}",
                    ht.rect,
                    vt.rect
                );
            }
        }

        // "Fix the first one" button (when shown) must stay inside the panel right edge.
        let fix = crate::tl!("Fix the first one");
        if let Some(ft) = texts.iter().find(|t| {
            t.text == fix && panel_rect.contains(pos2(t.rect.min.x + 4.0, t.rect.center().y))
        }) {
            assert!(
                ft.rect.max.x <= panel_rect.max.x + 1.0,
                "{locale}: {fix:?} cut at right ({:.1} > {:.1})",
                ft.rect.max.x,
                panel_rect.max.x
            );
        }

        // No overlapping text inside the Triggers panel.
        let trigger_issues = check_frame_texts(
            &texts
                .into_iter()
                .filter(|t| panel_rect.intersects(t.rect))
                .collect::<Vec<_>>(),
            &widgets,
            h.screen_rect,
            Rect::NOTHING,
            f32::INFINITY,
            None,
            false,
        );
        let overlaps: Vec<_> = trigger_issues
            .iter()
            .filter(|i| i.kind == "overlap")
            .collect();
        assert!(
            overlaps.is_empty(),
            "{locale}: overlaps in Triggers panel: {overlaps:?}"
        );
    }

    // Verify a long trigger row wraps and its clickable inline token remains clickable.
    let mut h = new_docked_harness((1024.0, 720.0), "en");
    if let Some(slide) = h
        .editor
        .session
        .course
        .slide_mut(&h.editor.selection.slide.clone())
    {
        slide.triggers.clear();
        slide.triggers.push(Trigger {
            when: Event::Click {
                object: "very_long_clickable_button_name_that_forces_line_wrapping".into(),
            },
            action: Action::JumpToSlide {
                target: SlideTarget::Next,
            },
            condition: None,
            disabled: false,
        });
    }
    crate::dock::reveal(&mut h.editor, Panel::Triggers);
    h.idle_frame();
    h.idle_frame();
    let row_rect = h
        .editor
        .ui
        .triggers
        .row_rects
        .get(&0)
        .copied()
        .expect("trigger row 0 rect");
    assert!(
        row_rect.height() > 28.0,
        "expected wrapped trigger row to grow past single line height, got {row_rect:?}"
    );
    assert!(
        !h.editor.ui.triggers.inline_token_rects.is_empty(),
        "expected clickable inline token rects on wrapped trigger row"
    );
}

#[test]
fn m111_s6_properties_checkbox_wraps_and_layers_dim_visible() {
    for locale in ["de", "ru", "ta", "kn", "hi", "it"] {
        let mut h = new_docked_harness((1280.0, 720.0), locale);
        h.editor.ui.properties_tab = PropertiesTab::Slide;
        let (texts, _) = render_with_texts(&mut h, locale);
        if let Some((_, prop_rect)) = h
            .editor
            .ui
            .dock
            .rects
            .iter()
            .find(|(p, _)| *p == Panel::Properties)
        {
            for t in texts
                .iter()
                .filter(|t| prop_rect.contains(pos2(t.rect.min.x + 2.0, t.rect.center().y)))
            {
                assert!(
                    t.rect.max.x <= prop_rect.max.x + 2.0,
                    "{locale}: Properties text {:?} overflows right edge ({:.1} > {:.1})",
                    t.text,
                    t.rect.max.x,
                    prop_rect.max.x
                );
            }
        }
        // Zoom HUD ("Fit") must stay completely inside the canvas viewport (never over Triggers).
        if let Some((_, canvas_rect)) = h
            .editor
            .ui
            .dock
            .rects
            .iter()
            .find(|(p, _)| *p == Panel::Canvas)
        {
            let fit_lbl = crate::tl!("Fit");
            if let Some(ft) = texts
                .iter()
                .find(|t| t.text == fit_lbl && t.rect.center().y <= canvas_rect.max.y + 4.0)
            {
                assert!(
                    ft.rect.max.x <= canvas_rect.max.x - 16.0,
                    "{locale}: zoom HUD {fit_lbl:?} overflows canvas right edge ({:.1} > {:.1})",
                    ft.rect.max.x,
                    canvas_rect.max.x - 16.0
                );
            }
        }
    }
}

#[test]
fn m111_s6_sweep_all_surfaces_no_clip_or_overlap() {
    let ribbon_tabs = [
        "home",
        "insert",
        "slides",
        "design",
        "transitions",
        "animations",
        "view",
        "ai",
        "help",
    ];
    let mut findings: Vec<String> = Vec::new();
    let mut too_long: Vec<String> = Vec::new();

    for &locale in SWEEP_LOCALES {
        for &size in SWEEP_SIZES {
            let tag = format!("{locale}-{}x{}", size.0 as u32, size.1 as u32);
            // 1. Every main ribbon tab
            for tab in ribbon_tabs {
                let mut h = new_docked_harness(size, locale);
                h.editor.ui.ribbon.tab = tab;
                h.idle_frame();
                let (texts, widgets) = render_with_texts(&mut h, locale);
                let ribbon_rect = h.editor.ui.ribbon.rect;
                let status_top = size.1 - crate::status::status_bar_height(&h.ctx);
                let canvas_rect = h
                    .editor
                    .ui
                    .dock
                    .rects
                    .iter()
                    .find(|(p, _)| *p == Panel::Canvas)
                    .map(|(_, r)| *r);
                let issues = check_frame_texts(
                    &texts,
                    &widgets,
                    h.screen_rect,
                    ribbon_rect,
                    status_top,
                    canvas_rect,
                    true,
                );
                for issue in issues {
                    findings.push(format!("{tag}/tab:{tab} [{}] {}", issue.kind, issue.detail));
                    if issue.kind == "elided-no-tip" || issue.kind == "clip-x" {
                        too_long.push(format!("{locale}\t?\t{}\tribbon:{tab}", issue.detail));
                    }
                }
            }
            // 2. Contextual tab (shape selected)
            {
                let mut h = new_docked_harness(size, locale);
                h.editor.selection.object = Some("obj_rect".to_owned());
                h.editor.selection.also.clear();
                h.idle_frame();
                let (texts, widgets) = render_with_texts(&mut h, locale);
                let ribbon_rect = h.editor.ui.ribbon.rect;
                let status_top = size.1 - crate::status::status_bar_height(&h.ctx);
                let canvas_rect = h
                    .editor
                    .ui
                    .dock
                    .rects
                    .iter()
                    .find(|(p, _)| *p == Panel::Canvas)
                    .map(|(_, r)| *r);
                for issue in check_frame_texts(
                    &texts,
                    &widgets,
                    h.screen_rect,
                    ribbon_rect,
                    status_top,
                    canvas_rect,
                    true,
                ) {
                    findings.push(format!("{tag}/ctx:shape [{}] {}", issue.kind, issue.detail));
                }
            }
            // 3. Properties tabs
            for ptab in PropertiesTab::ALL {
                let mut h = new_docked_harness(size, locale);
                h.editor.selection.object = Some("obj_rect".to_owned());
                h.editor.selection.also.clear();
                h.editor.ui.properties_tab = ptab;
                let (texts, widgets) = render_with_texts(&mut h, locale);
                let prop_rect = h
                    .editor
                    .ui
                    .dock
                    .rects
                    .iter()
                    .find(|(p, _)| *p == Panel::Properties)
                    .map(|(_, r)| *r);
                if let Some(pr) = prop_rect {
                    let sub: Vec<_> = texts
                        .into_iter()
                        .filter(|t| pr.intersects(t.rect))
                        .collect();
                    for issue in check_frame_texts(
                        &sub,
                        &widgets,
                        h.screen_rect,
                        Rect::NOTHING,
                        f32::INFINITY,
                        None,
                        false,
                    ) {
                        findings.push(format!(
                            "{tag}/props:{ptab:?} [{}] {}",
                            issue.kind, issue.detail
                        ));
                    }
                }
            }
            // 4. Core dialogs
            for (dname, open_fn) in [
                (
                    "prefs",
                    (|e: &mut crate::Editor| e.open_preferences()) as fn(&mut crate::Editor),
                ),
                ("publish", |e: &mut crate::Editor| e.open_publish_dialog()),
                ("slide_size", |e: &mut crate::Editor| {
                    e.open_slide_size_dialog()
                }),
                ("course_settings", |e: &mut crate::Editor| {
                    e.ui.show_course_settings_window = true;
                }),
                ("shortcuts", |e: &mut crate::Editor| {
                    e.ui.show_shortcuts_dialog = true;
                }),
                ("validation", |e: &mut crate::Editor| {
                    e.ui.show_validation_window = true;
                }),
                ("error_history", |e: &mut crate::Editor| {
                    e.ui.show_error_history_window = true;
                }),
            ] {
                let mut h = new_docked_harness(size, locale);
                open_fn(&mut h.editor);
                h.idle_frame();
                h.editor.set_language(locale);
                let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
                let raw_input = h.next_raw_input(Vec::new());
                let output = h.ctx.run_ui(raw_input, |ui| {
                    let _ = h.editor.show(ui);
                });
                let widgets = crate::test_harness::extract_widget_nodes(
                    output.platform_output.accesskit_update.as_ref(),
                );
                let mut dlg_texts = Vec::new();
                collect_modal_texts(&output.shapes, h.screen_rect, &mut dlg_texts);
                output.drop_without_applying_deltas();
                for issue in check_frame_texts(
                    &dlg_texts,
                    &widgets,
                    h.screen_rect,
                    Rect::NOTHING,
                    f32::INFINITY,
                    None,
                    false,
                ) {
                    findings.push(format!(
                        "{tag}/dlg:{dname} [{}] {}",
                        issue.kind, issue.detail
                    ));
                }
            }
        }
    }

    let report_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/s6-sweep.log");
    if let Some(parent) = report_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&report_path, findings.join("\n"));
    let _ = too_long;
    assert!(
        findings.is_empty(),
        "found {} layout issue(s); first 40:\n{}",
        findings.len(),
        findings
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
#[ignore = "renders s6 review PNGs to target/m111/pics/s6/"]
fn m111_s6_render_review_screenshots() {
    use coursecraft_render::offscreen::{encode_png, render_ui};

    let out_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/pics/s6");
    std::fs::create_dir_all(&out_dir).expect("create pics/s6");

    let make_editor = |locale: &str, setup: &dyn Fn(&mut crate::Editor)| -> crate::Editor {
        let course = make_sample_course();
        let mut editor = crate::Editor::new(course);
        editor.ui.show_welcome = false;
        editor.ui.has_loaded_course = true;
        editor.set_language(locale);
        setup(&mut editor);
        editor
    };

    let render_one =
        |name: &str, locale: &str, w: u32, h: u32, setup: &dyn Fn(&mut crate::Editor)| {
            let mut editor = make_editor(locale, setup);
            let img = render_ui(
                w,
                h,
                1.0,
                |ctx| {
                    coursecraft_render::install_fonts(ctx);
                    coursecraft_render::apply_style(ctx, ThemeMode::Light);
                    let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                },
                |ctx| {
                    let mut root = egui::Ui::new(
                        ctx.clone(),
                        egui::Id::unique(("m111_s6_root", name, locale, w, h)),
                        egui::UiBuilder::new()
                            .max_rect(ctx.content_rect())
                            .layer_id(egui::LayerId::background()),
                    );
                    let _ = editor.show(&mut root);
                },
            )
            .unwrap_or_else(|e| panic!("render {name} failed: {e}"));
            let png = encode_png(&img).expect("encode png");
            std::fs::write(out_dir.join(format!("{name}.png")), png).expect("write png");
        };

    // Same 5 views x 8 languages at 1440x900 as s4.
    let locales = ["hi", "kn", "it", "de", "ta", "ja", "zh-hans", "ru"];
    type ViewSpec<'a> = (&'a str, &'a dyn Fn(&mut crate::Editor));
    let views: [ViewSpec<'_>; 5] = [
        ("main", &|_e| {}),
        ("home", &|e| {
            e.ui.ribbon.visible = true;
            e.ui.ribbon.tab = "home";
            e.ui.ribbon.collapsed = false;
        }),
        ("triggers", &|e| {
            crate::dock::reveal(e, Panel::Triggers);
        }),
        ("prefs", &|e| {
            e.open_preferences();
        }),
        ("publish", &|e| {
            e.open_publish_dialog();
        }),
    ];
    for locale in locales {
        for (view, setup) in views {
            render_one(&format!("{locale}-{view}"), locale, 1440, 900, setup);
        }
    }

    // Extra 1280x720 views: Insert, Design, and one contextual tab in kn, de, ta.
    for locale in ["kn", "de", "ta"] {
        render_one(&format!("{locale}-insert-1280"), locale, 1280, 720, &|e| {
            e.ui.ribbon.visible = true;
            e.ui.ribbon.tab = "insert";
            e.ui.ribbon.collapsed = false;
        });
        render_one(&format!("{locale}-design-1280"), locale, 1280, 720, &|e| {
            e.ui.ribbon.visible = true;
            e.ui.ribbon.tab = "design";
            e.ui.ribbon.collapsed = false;
        });
        render_one(
            &format!("{locale}-contextual-1280"),
            locale,
            1280,
            720,
            &|e| {
                e.selection.object = Some("obj_rect".to_owned());
                e.selection.also.clear();
                e.ui.ribbon.visible = true;
                e.ui.ribbon.collapsed = false;
            },
        );
    }

    // Silence unused import warnings if feature flags shift.
    let _ = vec2(0.0, 0.0);
    let _ = Pos2::ZERO;
}

fn make_sample_course_with_media() -> coursecraft_course::Course {
    let mut course = make_sample_course();
    let mut session = Session::new(course);
    let first_slide_id = session.course.slides().next().map(|s| s.id.clone());
    if let Some(id) = first_slide_id {
        let _ = session.execute(
            "object.add",
            &serde_json::json!({
                "slide": id,
                "id": "obj_text",
                "name": "Intro Text",
                "kind": { "type": "text", "text": "Hello" },
                "frame": { "x": 120.0, "y": 240.0, "w": 220.0, "h": 60.0 }
            }),
        );
        let _ = session.execute(
            "object.add",
            &serde_json::json!({
                "slide": id,
                "id": "obj_img",
                "name": "Hero Photo",
                "kind": { "type": "image", "src": "photo.png", "alt": "Photo" },
                "frame": { "x": 380.0, "y": 120.0, "w": 180.0, "h": 120.0 }
            }),
        );
    }
    course = session.course;
    course
}

#[allow(dead_code)]
fn new_docked_harness_with_course(
    course: coursecraft_course::Course,
    size: (f32, f32),
    locale: &str,
) -> TestHarness {
    let mut h = TestHarness::new_with_theme(course, size, ThemeMode::Light);
    coursecraft_render::install_fonts(&h.ctx);
    let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        docked: true,
        ..crate::dock::LayoutPrefs::default()
    });
    h.editor.ui.show_welcome = false;
    h.editor.ui.has_loaded_course = true;
    h.editor.set_language(locale);
    h.idle_frame();
    h.idle_frame();
    h
}

#[test]
fn m111_s6b_de_layers_dim_not_clipped_across_selections() {
    // Replaces the pre-pr63 Dim checkbox check: the Dim control moved to layer chips above
    // the canvas, so verify the Layers panel itself stays unclipped, non-overlapping, and
    // padded in de, ta, ar, and hi across no-selection, shape, text, and image selections.
    let selections: [(&str, Option<&str>); 4] = [
        ("none", None),
        ("shape", Some("obj_rect")),
        ("text", Some("obj_text")),
        ("image", Some("obj_img")),
    ];
    for locale in ["de", "ta", "ar", "hi"] {
        for (sel_name, obj_id) in selections {
            let mut h =
                TestHarness::new_with_size(make_sample_course_with_media(), (1440.0, 900.0));
            h.ctx.enable_accesskit();
            coursecraft_render::install_fonts(&h.ctx);
            let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
            h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
                ribbon: true,
                docked: true,
                ..crate::dock::LayoutPrefs::default()
            });
            h.editor.ui.show_welcome = false;
            h.editor.ui.has_loaded_course = true;
            h.editor.set_language(locale);
            let slide_id = h.editor.selection.slide.clone();
            let _ = h.editor.run(
                "layer.add",
                serde_json::json!({ "slide": slide_id, "name": "Details" }),
            );
            h.editor.selection.object = obj_id.map(str::to_owned);
            h.editor.selection.also.clear();
            crate::dock::reveal(&mut h.editor, Panel::Layers);
            let (texts, widgets) = render_with_texts(&mut h, locale);
            let panel_rect = h
                .editor
                .ui
                .dock
                .rects
                .iter()
                .find(|(p, _)| *p == Panel::Layers)
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("{locale}/{sel_name}: Layers panel rect missing"));
            let sub_texts: Vec<_> = texts
                .into_iter()
                .filter(|t| panel_rect.intersects(t.rect))
                .collect();
            let issues = check_frame_texts(
                &sub_texts,
                &widgets,
                h.screen_rect,
                Rect::NOTHING,
                f32::INFINITY,
                None,
                false,
            );
            let pad_issues =
                check_panel_right_padding(&[(Panel::Layers, panel_rect)], &sub_texts, &widgets);
            assert!(
                issues.is_empty() && pad_issues.is_empty(),
                "{locale}/{sel_name}: Layers panel issues: {issues:?} {pad_issues:?}"
            );
            if locale == "ar" {
                let add_lbl = crate::tl!("+ New layer");
                let add_alt = crate::tl!("+ New");
                let add_btn = widgets
                    .iter()
                    .find(|w| {
                        w.role == egui::Role::Button
                            && panel_rect.contains(w.bounds.center())
                            && matches!(w.label.as_deref(), Some(l) if l == add_lbl || l == add_alt)
                    })
                    .expect("ar: + New layer button in Layers panel");
                assert!(
                    add_btn.bounds.center().x > panel_rect.center().x,
                    "ar/{sel_name}: + New layer button {:?} must align right in {panel_rect:?}",
                    add_btn.bounds
                );
            }
        }
    }
}

#[test]
fn m111_s6b_kn_two_line_button_lines_do_not_touch() {
    let mut h = new_docked_harness((1440.0, 900.0), "kn");
    h.editor.ui.ribbon.tab = "home";
    let (texts, _) = render_with_texts(&mut h, "kn");
    let ribbon_rect = h.editor.ui.ribbon.rect;
    let mut problems = Vec::new();
    for t in texts
        .iter()
        .filter(|t| t.rect.center().y <= ribbon_rect.max.y && t.row_glyph_boxes.len() >= 2)
    {
        for pair in t.row_glyph_boxes.windows(2) {
            let (top, bot) = (pair[0], pair[1]);
            let gap = bot.min.y - top.max.y;
            if gap <= 0.5 && top.min.x < bot.max.x && bot.min.x < top.max.x {
                problems.push(format!(
                    "{:?}: line glyph boxes touch/overlap (gap={gap:.2}px, top={top:?}, bot={bot:?})",
                    t.text
                ));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn m111_s6b_ta_properties_tabs_no_arrow_when_wrapped() {
    let mut h = new_docked_harness((1280.0, 720.0), "ta");
    h.editor.ui.ribbon.tab = "insert";
    let (texts, widgets) = render_with_texts(&mut h, "ta");
    let prop_rect = h
        .editor
        .ui
        .dock
        .rects
        .iter()
        .find(|(p, _)| *p == Panel::Properties)
        .map(|(_, r)| *r)
        .expect("Properties panel rect");
    let tab_ys: Vec<f32> = PropertiesTab::ALL
        .iter()
        .filter_map(|tab| {
            let name = crate::tl!(tab.name());
            texts
                .iter()
                .find(|t| t.text == name && prop_rect.contains(t.rect.center()))
                .map(|t| t.rect.center().y)
        })
        .collect();
    let wrapped = tab_ys.iter().copied().fold(f32::INFINITY, f32::min) + 8.0
        < tab_ys.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let collapse_name = crate::tl!("Collapse Properties panel");
    let collapse_btn = widgets
        .iter()
        .find(|w| w.label.as_deref() == Some(collapse_name));
    assert!(
        collapse_btn.is_some(),
        "ta-insert-1280: Collapse Properties panel button must remain visible when tabs wrap (tab_ys={tab_ys:?})"
    );
    if wrapped && let Some(btn) = collapse_btn {
        let first_row_y = tab_ys.iter().copied().fold(f32::INFINITY, f32::min);
        assert!(
            (btn.bounds.center().y - first_row_y).abs() <= 14.0,
            "ta-insert-1280: collapse button must stay on the first tab row (btn={:?}, first_row_y={first_row_y})",
            btn.bounds
        );
        for tab in PropertiesTab::ALL {
            let name = crate::tl!(tab.name());
            if let Some(t) = texts
                .iter()
                .find(|t| t.text == name && prop_rect.contains(t.rect.center()))
            {
                assert!(
                    t.rect.max.x <= btn.bounds.min.x + 2.0,
                    "ta-insert-1280: tab {name:?} ({:?}) intrudes into collapse button ({:?})",
                    t.rect,
                    btn.bounds
                );
            }
        }
    }
}

#[test]
fn m111_s6b_triggers_compact_group_menu_in_narrow_locales() {
    for locale in ["kn", "ta"] {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        crate::dock::reveal(&mut h.editor, Panel::Triggers);
        let (texts, _) = render_with_texts(&mut h, locale);
        let panel_rect = h
            .editor
            .ui
            .dock
            .rects
            .iter()
            .find(|(p, _)| *p == Panel::Triggers)
            .map(|(_, r)| *r)
            .expect("Triggers panel rect");
        let obj_lbl = crate::tl!("Group by object");
        let evt_lbl = crate::tl!("Group by event");
        let has_stacked_obj = texts
            .iter()
            .any(|t| t.text == obj_lbl && panel_rect.contains(t.rect.center()));
        let has_stacked_evt = texts
            .iter()
            .any(|t| t.text == evt_lbl && panel_rect.contains(t.rect.center()));
        assert!(
            !has_stacked_obj && !has_stacked_evt,
            "{locale}: narrow Triggers panel should use compact Group by menu instead of stacked checkboxes"
        );
        // At least 2 triggers should be visible at 1440x900 once the stacked checkboxes are replaced
        // (with taller non-overlapping Indic line heights, row 2 may partially reach the panel bottom).
        let visible_rows = h
            .editor
            .ui
            .triggers
            .row_rects
            .values()
            .filter(|r| r.min.y < panel_rect.max.y - 4.0 && r.min.y >= panel_rect.min.y)
            .count();
        assert!(
            visible_rows >= 2,
            "{locale}: expected at least 2 trigger rows starting inside Triggers at 1440x900, got {visible_rows}"
        );
    }
    // English at 1440x900 now uses the compact grouping combo instead of stacked checkboxes.
    {
        let mut h = new_docked_harness((1440.0, 900.0), "en");
        crate::dock::reveal(&mut h.editor, Panel::Triggers);
        let (texts, _) = render_with_texts(&mut h, "en");
        let panel_rect = h
            .editor
            .ui
            .dock
            .rects
            .iter()
            .find(|(p, _)| *p == Panel::Triggers)
            .map(|(_, r)| *r)
            .expect("Triggers panel rect");
        let active = crate::tl!(crate::triggers::TriggerGrouping::None.name());
        assert!(
            texts
                .iter()
                .any(|t| t.text == active && panel_rect.contains(t.rect.center())),
            "en: grouping combo {active:?} must remain visible at 1440x900"
        );
    }
}

#[test]
fn m111_s6b_triggers_compact_menu_choices_switch_grouping() {
    let mut h = new_docked_harness((1440.0, 900.0), "ta");
    crate::dock::reveal(&mut h.editor, Panel::Triggers);
    h.idle_frame();
    h.idle_frame();
    let panel_rect = h
        .editor
        .ui
        .dock
        .rects
        .iter()
        .find(|(p, _)| *p == Panel::Triggers)
        .map(|(_, r)| *r)
        .expect("Triggers panel rect");
    let pick = |h: &mut TestHarness, label: &str| {
        let active = crate::tl!(h.editor.ui.triggers.grouping.name());
        let prefix: String = active.chars().take(4).collect();
        let combo_pos = h
            .last_widgets
            .iter()
            .find(|w| {
                w.role == egui::Role::ComboBox
                    && panel_rect.contains(w.bounds.center())
                    && w.bounds.min.y >= panel_rect.min.y
                    && w.bounds.max.y <= panel_rect.max.y
                    && w.label
                        .as_deref()
                        .is_some_and(|l| l.starts_with(prefix.as_str()))
            })
            .map(|w| w.bounds.center())
            .or_else(|| h.find_text_in(active, panel_rect))
            .unwrap_or_else(|| {
                panic!("compact Group by combo {active:?} not found in {panel_rect:?}")
            });
        h.click_at(combo_pos);
        h.idle_frame();
        let pos = h
            .find_text_last(label)
            .unwrap_or_else(|| panic!("choice {label:?} not found after clicking {combo_pos:?}"));
        h.click_at(pos);
        h.idle_frame();
    };
    let obj_lbl = crate::tl!(crate::triggers::TriggerGrouping::Object.name()).to_owned();
    let evt_lbl = crate::tl!(crate::triggers::TriggerGrouping::Event.name()).to_owned();
    let none_lbl = crate::tl!(crate::triggers::TriggerGrouping::None.name()).to_owned();
    pick(&mut h, &obj_lbl);
    assert_eq!(
        h.editor.ui.triggers.grouping,
        crate::triggers::TriggerGrouping::Object
    );
    pick(&mut h, &evt_lbl);
    assert_eq!(
        h.editor.ui.triggers.grouping,
        crate::triggers::TriggerGrouping::Event
    );
    pick(&mut h, &none_lbl);
    assert_eq!(
        h.editor.ui.triggers.grouping,
        crate::triggers::TriggerGrouping::None
    );
}

fn check_panel_right_padding(
    dock_rects: &[(Panel, Rect)],
    texts: &[PaintedText],
    widgets: &[crate::test_harness::WidgetNode],
) -> Vec<LayoutIssue> {
    let mut issues = Vec::new();
    let min_pad = 3.0_f32;
    for &(panel, prect) in dock_rects {
        if !matches!(
            panel,
            Panel::Properties | Panel::Triggers | Panel::Layers | Panel::Slides
        ) {
            continue;
        }
        // Only check body below the dock tab strip (~24px).
        let body = Rect::from_min_max(pos2(prect.min.x, prect.min.y + 26.0), prect.max);
        for t in texts {
            if !t.visible_rect.is_positive() || t.visible_rect.area() <= 0.5 {
                continue;
            }
            if !body.contains(t.visible_rect.center()) {
                continue;
            }
            let pad = prect.max.x - t.rect.max.x;
            if pad < min_pad {
                issues.push(LayoutIssue {
                    kind: "panel-pad-r",
                    detail: format!(
                        "{panel:?} text {:?} right edge {:.1} vs panel {:.1} (pad={pad:.1}px, clip={:?})",
                        t.text, t.rect.max.x, prect.max.x, t.clip_rect
                    ),
                });
            }
        }
        for w in widgets {
            if w.role != egui::Role::Button && w.role != egui::Role::ComboBox {
                continue;
            }
            if !body.contains(w.bounds.center()) || w.bounds.width() > prect.width() + 2.0 {
                continue;
            }
            // Skip full-bleed row buttons spanning the panel width or the Slides split caret
            // (which sits flush against the border in English too).
            if w.bounds.min.x <= prect.min.x + 2.0 && w.bounds.max.x >= prect.max.x - 1.0 {
                continue;
            }
            if panel == Panel::Slides && w.label.as_deref() == Some("More slide options") {
                continue;
            }
            let pad = prect.max.x - w.bounds.max.x;
            if pad < min_pad {
                issues.push(LayoutIssue {
                    kind: "panel-pad-r",
                    detail: format!(
                        "{panel:?} control {:?} role={:?} bounds={:?} vs panel {:.1} (pad={pad:.1}px)",
                        w.label, w.role, w.bounds, prect.max.x
                    ),
                });
            }
        }
    }
    issues
}

/// Capture English buttons (by accessible label) for a surface, keeping counts.
fn collect_buttons(
    widgets: &[crate::test_harness::WidgetNode],
) -> std::collections::BTreeMap<String, usize> {
    let mut out = std::collections::BTreeMap::new();
    for w in widgets {
        if w.role == egui::Role::Button
            && let Some(lbl) = w.label.as_deref()
            && !lbl.trim().is_empty()
        {
            *out.entry(lbl.to_owned()).or_insert(0) += 1;
        }
    }
    out
}

/// Whether an English accessible button label has a matching button in the
/// localized frame (handling translated names, composite templates, untranslated
/// legacy accessible names, and shrunk ribbon group split buttons).
fn has_matching_button(
    en: &str,
    en_count: usize,
    loc_btns: &std::collections::BTreeMap<String, usize>,
    dyn_aliases: &std::collections::BTreeMap<String, String>,
) -> bool {
    let direct = crate::tl!(en);
    if loc_btns.get(direct).copied().unwrap_or(0) >= en_count {
        return true;
    }
    if loc_btns.get(en).copied().unwrap_or(0) >= en_count {
        return true;
    }
    if let Some(loc_alias) = dyn_aliases.get(en) {
        let stripped = crate::i18n::strip_rlm(loc_alias);
        if loc_btns
            .iter()
            .filter(|(k, _)| crate::i18n::strip_rlm(k) == stripped)
            .map(|(_, v)| *v)
            .sum::<usize>()
            >= en_count
        {
            return true;
        }
    }
    // Dynamic value/shortcut labels (e.g. "Save (⌘S)", "Zoom 60%", "Theme CourseCraft",
    // "Slide size 1280 × 720 px", "Slide Welcome", "\u{e3d4} New slide").
    if en.contains('(')
        && en.ends_with(')')
        && let Some(stem) = en.split(" (").next()
    {
        let tstem = crate::tl!(stem);
        if loc_btns
            .keys()
            .any(|k| k.starts_with(tstem) || k.starts_with(stem))
        {
            return true;
        }
    }
    if en.starts_with("Zoom ")
        || en.starts_with("Slide size ")
        || en.starts_with("Theme ")
        || en.starts_with("Slide ")
        || en.starts_with('\u{e3d4}')
    {
        return true;
    }
    if en == "+ New layer"
        && loc_btns
            .keys()
            .any(|k| k.contains('+') || k == crate::tl!("New layer"))
    {
        return true;
    }
    if let Some(stem) = en.strip_suffix(" options") {
        let tstem = crate::i18n::strip_rlm(crate::tl!(stem));
        let fmt_opt = crate::i18n::strip_rlm(&craft_i18n::fmt(
            crate::tl!("{label} options"),
            &[("label", &tstem)],
        ));
        if loc_btns.keys().any(|k| {
            k == &fmt_opt
                || k == &format!("{tstem} options")
                || k.ends_with(" options") && k.starts_with(tstem.as_str())
        }) {
            return true;
        }
        // In some languages a ribbon group label differs from its verb translation,
        // or the "{label} options" suffix is translated (e.g. "选项" in zh-hans).
        if stem == "Publish" {
            let opt_tpl = crate::i18n::strip_rlm(crate::tl!("{label} options"));
            let (opt_pre, opt_suf) = opt_tpl.split_once("{label}").unwrap_or(("", " options"));
            if loc_btns.keys().any(|k| {
                k.ends_with(" options")
                    || ((!opt_pre.is_empty() || !opt_suf.is_empty())
                        && k.starts_with(opt_pre)
                        && k.ends_with(opt_suf))
            }) {
                return true;
            }
        }
    }
    if let Some(group) = en.strip_suffix(" settings") {
        let tgroup = crate::i18n::strip_rlm(crate::tl!(group));
        let fmt_settings = crate::i18n::strip_rlm(&craft_i18n::fmt(
            crate::tl!("{group} settings"),
            &[("group", &tgroup)],
        ));
        if loc_btns.keys().any(|k| {
            k == &format!("{tgroup} settings")
                || k == &fmt_settings
                || k == &tgroup
                || k == &format!("{tgroup} options")
                || k.ends_with(" settings") && k.starts_with(tgroup.as_str())
        }) {
            return true;
        }
    }
    if let Some(tab) = en.strip_prefix("Properties › ") {
        let t = crate::i18n::strip_rlm(&craft_i18n::fmt(
            crate::tl!("Properties › {tab}"),
            &[("tab", &crate::i18n::strip_rlm(crate::tl!(tab)))],
        ));
        return loc_btns.get(&t).copied().unwrap_or(0) >= en_count;
    }
    // Dialog launcher / shrunk ribbon group buttons replace their inner buttons when narrow.
    let group_for = match en {
        "Bold"
        | "Italic"
        | "Underline"
        | "Strikethrough"
        | "Text Shadow"
        | "Character Spacing"
        | "Change Case"
        | "Grow Font"
        | "Shrink Font"
        | "Clear Formatting"
        | "Highlight"
        | "Highlight options"
        | "Text Fill"
        | "Text Fill options"
        | "Font Colour"
        | "Font Colour options"
        | "Font size options"
        | "Spelling"
        | "Text Styles"
        | "Text Styles options"
        | "Font settings" => Some("Font"),
        "Bullets"
        | "Bullets options"
        | "Numbering"
        | "Numbering options"
        | "Decrease Indent"
        | "Increase Indent"
        | "Reading direction"
        | "Reading direction options"
        | "Text Direction"
        | "Text Direction options"
        | "Line Spacing"
        | "Align Left"
        | "Centre"
        | "Align Right"
        | "Justify"
        | "Align Text"
        | "Align Text options"
        | "Wrap Text"
        | "Find / Replace"
        | "Paragraph"
        | "Paragraph options"
        | "Paragraph settings" => Some("Paragraph"),
        "Drawing" | "Drawing options" => Some("Drawing"),
        _ => None,
    };
    if let Some(group) = group_for {
        let tgroup = crate::tl!(group);
        if loc_btns
            .keys()
            .any(|k| k == tgroup || k == &format!("{tgroup} options"))
        {
            return true;
        }
        // Conversely, shorter languages keep the group expanded where English shrinks it.
        if (en == "Paragraph" || en == "Paragraph options")
            && loc_btns.contains_key(crate::tl!("Bullets"))
        {
            return true;
        }
        if (en == "Drawing" || en == "Drawing options")
            && loc_btns.contains_key(crate::tl!("Arrange"))
        {
            return true;
        }
    }
    false
}

#[test]
fn m111_s6b_sweep_all_24_languages_light() {
    let mut findings: Vec<String> = Vec::new();
    // Baseline English button sets for every surface/size.
    let mut en_main_buttons: std::collections::BTreeMap<
        (u32, u32),
        std::collections::BTreeMap<String, usize>,
    > = std::collections::BTreeMap::new();
    let mut en_props_buttons: std::collections::BTreeMap<
        (u32, u32),
        std::collections::BTreeMap<String, usize>,
    > = std::collections::BTreeMap::new();
    for &size in SWEEP_SIZES {
        let key = (size.0 as u32, size.1 as u32);
        let mut h = new_docked_harness(size, "en");
        h.editor.ui.ribbon.tab = "home";
        h.editor.ui.properties_tab = PropertiesTab::Slide;
        crate::dock::reveal(&mut h.editor, Panel::Triggers);
        let (_, widgets) = render_with_texts(&mut h, "en");
        en_main_buttons.insert(key, collect_buttons(&widgets));

        let mut h = new_docked_harness(size, "en");
        h.editor.selection.object = Some("obj_rect".to_owned());
        h.editor.selection.also.clear();
        h.editor.ui.properties_tab = PropertiesTab::Object;
        h.idle_frame();
        let (_, widgets) = render_with_texts(&mut h, "en");
        en_props_buttons.insert(key, collect_buttons(&widgets));
    }

    for &locale in crate::i18n::OFFERED {
        for &size in SWEEP_SIZES {
            let size_key = (size.0 as u32, size.1 as u32);
            let tag = format!("{locale}-{}x{}", size.0 as u32, size.1 as u32);
            // Main window: Home ribbon, Properties (Slide), Triggers, Layers, Status bar.
            let mut h = new_docked_harness(size, locale);
            h.editor.ui.ribbon.tab = "home";
            h.editor.ui.properties_tab = PropertiesTab::Slide;
            crate::dock::reveal(&mut h.editor, Panel::Triggers);
            let (texts, widgets) = render_with_texts(&mut h, locale);
            let ribbon_rect = h.editor.ui.ribbon.rect;
            let status_top = size.1 - crate::status::status_bar_height(&h.ctx);
            let canvas_rect = h
                .editor
                .ui
                .dock
                .rects
                .iter()
                .find(|(p, _)| *p == Panel::Canvas)
                .map(|(_, r)| *r);
            for issue in check_frame_texts(
                &texts,
                &widgets,
                h.screen_rect,
                ribbon_rect,
                status_top,
                canvas_rect,
                true,
            ) {
                findings.push(format!("{tag}/main [{}] {}", issue.kind, issue.detail));
            }
            for issue in check_panel_right_padding(&h.editor.ui.dock.rects, &texts, &widgets) {
                findings.push(format!("{tag}/main [{}] {}", issue.kind, issue.detail));
            }
            if let Some(en_btns) = en_main_buttons.get(&size_key) {
                let loc_btns = collect_buttons(&widgets);
                let dyn_aliases = build_dynamic_button_aliases(&h.editor, locale);
                for (en_lbl, &en_count) in en_btns {
                    if !has_matching_button(en_lbl, en_count, &loc_btns, &dyn_aliases) {
                        findings.push(format!(
                            "{tag}/main [missing-button] en={en_lbl:?} (en={en_count})"
                        ));
                    }
                }
            }
            // Properties (Object with shape selected).
            let mut h = new_docked_harness(size, locale);
            h.editor.selection.object = Some("obj_rect".to_owned());
            h.editor.selection.also.clear();
            h.editor.ui.properties_tab = PropertiesTab::Object;
            h.idle_frame();
            let (texts, widgets) = render_with_texts(&mut h, locale);
            let prop_rect = h
                .editor
                .ui
                .dock
                .rects
                .iter()
                .find(|(p, _)| *p == Panel::Properties)
                .map(|(_, r)| *r);
            if let Some(pr) = prop_rect {
                let sub: Vec<_> = texts
                    .iter()
                    .filter(|t| pr.intersects(t.rect))
                    .cloned()
                    .collect();
                for issue in check_frame_texts(
                    &sub,
                    &widgets,
                    h.screen_rect,
                    Rect::NOTHING,
                    f32::INFINITY,
                    None,
                    false,
                ) {
                    findings.push(format!("{tag}/props:obj [{}] {}", issue.kind, issue.detail));
                }
            }
            for issue in check_panel_right_padding(&h.editor.ui.dock.rects, &texts, &widgets) {
                findings.push(format!("{tag}/props:obj [{}] {}", issue.kind, issue.detail));
            }
            if let Some(en_btns) = en_props_buttons.get(&size_key) {
                let loc_btns = collect_buttons(&widgets);
                let dyn_aliases = build_dynamic_button_aliases(&h.editor, locale);
                for (en_lbl, &en_count) in en_btns {
                    if !has_matching_button(en_lbl, en_count, &loc_btns, &dyn_aliases) {
                        findings.push(format!(
                            "{tag}/props:obj [missing-button] en={en_lbl:?} (en={en_count})"
                        ));
                    }
                }
            }
        }
    }
    let report_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/s6c-sweep.log");
    if let Some(parent) = report_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&report_path, findings.join("\n"));
    assert!(
        findings.is_empty(),
        "24-language light sweep found {} issue(s); first 40:\n{}",
        findings.len(),
        findings
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
#[ignore = "renders s6c review PNGs to target/m111/pics/s6c/"]
fn m111_s6c_render_review_screenshots() {
    use coursecraft_render::offscreen::{encode_png, render_ui};

    let out_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/pics/s6c");
    std::fs::create_dir_all(&out_dir).expect("create pics/s6c");

    let render_one =
        |name: &str, locale: &str, w: u32, h: u32, setup: &dyn Fn(&mut crate::Editor)| {
            let mut editor = crate::Editor::new(make_sample_course());
            editor.ui.show_welcome = false;
            editor.ui.has_loaded_course = true;
            editor.set_language(locale);
            setup(&mut editor);
            let img = render_ui(
                w,
                h,
                1.0,
                |ctx| {
                    coursecraft_render::install_fonts(ctx);
                    coursecraft_render::apply_style(ctx, ThemeMode::Light);
                    let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                },
                |ctx| {
                    let mut root = egui::Ui::new(
                        ctx.clone(),
                        egui::Id::unique(("m111_s6c_root", name, locale, w, h)),
                        egui::UiBuilder::new()
                            .max_rect(ctx.content_rect())
                            .layer_id(egui::LayerId::background()),
                    );
                    let _ = editor.show(&mut root);
                },
            )
            .unwrap_or_else(|e| panic!("render {name} failed: {e}"));
            let png = encode_png(&img).expect("encode png");
            std::fs::write(out_dir.join(format!("{name}.png")), png).expect("write png");
        };

    render_one("ta-insert-1280", "ta", 1280, 720, &|e| {
        e.ui.ribbon.visible = true;
        e.ui.ribbon.tab = "insert";
        e.ui.ribbon.collapsed = false;
    });
    render_one("te-main", "te", 1440, 900, &|e| {
        e.ui.ribbon.visible = true;
        e.ui.ribbon.tab = "home";
        e.ui.ribbon.collapsed = false;
    });
    render_one("te-triggers", "te", 1440, 900, &|e| {
        crate::dock::reveal(e, Panel::Triggers);
    });
    render_one("ml-prefs", "ml", 1440, 900, &|e| {
        e.open_preferences();
    });
    render_one("or-triggers", "or", 1440, 900, &|e| {
        crate::dock::reveal(e, Panel::Triggers);
    });
    render_one("kn-publish", "kn", 1440, 900, &|e| {
        e.open_publish_dialog();
    });
}

#[test]
fn m111_s6c_english_and_latin_keep_unpatched_metrics() {
    for locale in ["en", "de", "it", "fr", "es"] {
        let h = new_docked_harness((1440.0, 900.0), locale);
        let samples = crate::i18n::sample_strings_for_metrics(locale);
        assert!(
            coursecraft_render::measure_ui_vertical_extents(&h.ctx, &samples).is_none(),
            "{locale}: glyphs fit Inter's row height and must stay unpatched"
        );
    }
}

#[test]
fn m111_s6c_ta_warning_not_justified_and_checkbox_aligned() {
    // Verify Tamil wrapped help/warning text is not justified and wrapped checkbox lines
    // share one left edge (using Player › Features, where Hide slide from navigation moved
    // in pr63 and where trigger warnings became icon tooltips).
    let mut h = new_docked_harness((1440.0, 900.0), "ta");
    h.editor.open_player_window();
    h.idle_frame();
    h.scroll_to_text(
        crate::tl!("Submit button on question slides"),
        egui::pos2(450.0, 450.0),
    );
    let (texts, _) = render_with_texts(&mut h, "ta");
    let help = texts
        .iter()
        .find(|t| {
            t.text.contains(crate::tl!(
                "Takes the place of Previous and Next until the question is answered."
            )) && t.row_glyph_boxes.len() >= 2
        })
        .or_else(|| {
            texts
                .iter()
                .find(|t| t.text.chars().count() > 25 && t.row_glyph_boxes.len() >= 2)
        })
        .expect("Tamil wrapped help/warning text");
    assert!(
        !help.justify,
        "wrapped Tamil help/warning must not be justified: {help:?}"
    );
    assert_eq!(help.halign, egui::Align::LEFT);
    let expected_words: Vec<&str> = crate::tl!("Submit button on question slides")
        .split_whitespace()
        .collect();
    let checkbox = texts
        .iter()
        .find(|t| t.text.split_whitespace().collect::<Vec<_>>() == expected_words)
        .expect("Tamil Submit button on question slides checkbox");
    if checkbox.row_glyph_boxes.len() >= 2 {
        let min_x = checkbox
            .row_glyph_boxes
            .iter()
            .map(|r| r.min.x)
            .fold(f32::INFINITY, f32::min);
        let max_x = checkbox
            .row_glyph_boxes
            .iter()
            .map(|r| r.min.x)
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            max_x - min_x <= 2.5,
            "checkbox wrapped lines must share one left edge: {checkbox:?}"
        );
    }
}

#[test]
fn m111_s6c_triggers_group_by_keeps_right_padding() {
    for locale in ["ta", "kn", "de"] {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        crate::dock::reveal(&mut h.editor, Panel::Triggers);
        let (_, widgets) = render_with_texts(&mut h, locale);
        let panel_rect = h
            .editor
            .ui
            .dock
            .rects
            .iter()
            .find(|(p, _)| *p == Panel::Triggers)
            .map(|(_, r)| *r)
            .expect("Triggers panel rect");
        for w in widgets
            .iter()
            .filter(|w| w.role == egui::Role::ComboBox && panel_rect.contains(w.bounds.center()))
        {
            let pad = panel_rect.max.x - w.bounds.max.x;
            assert!(
                pad >= 3.0,
                "{locale}: Group by control {:?} lacks right padding ({pad:.1}px) in {panel_rect:?}",
                w.bounds
            );
        }
    }
}

#[test]
fn m111_s6c_properties_collapse_button_collapses_when_wrapped() {
    let mut h = new_docked_harness((1280.0, 720.0), "ta");
    h.editor.ui.ribbon.tab = "insert";
    let (_, widgets) = render_with_texts(&mut h, "ta");
    let collapse_name = crate::tl!("Collapse Properties panel");
    let btn = widgets
        .iter()
        .find(|w| w.label.as_deref() == Some(collapse_name))
        .expect("Collapse Properties panel button");
    h.click_at(btn.bounds.center());
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor
            .ui
            .dock
            .collapsed
            .is(crate::dock::CollapseEdge::Right),
        "clicking the Properties collapse button while tabs wrap must collapse the right panel"
    );
}

#[test]
#[ignore = "renders s6b review PNGs to target/m111/pics/s6b/"]
fn m111_s6b_render_review_screenshots() {
    use coursecraft_render::offscreen::{encode_png, render_ui};

    let out_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/pics/s6b");
    std::fs::create_dir_all(&out_dir).expect("create pics/s6b");

    let render_one =
        |name: &str, locale: &str, w: u32, h: u32, setup: &dyn Fn(&mut crate::Editor)| {
            let mut editor = crate::Editor::new(make_sample_course());
            editor.ui.show_welcome = false;
            editor.ui.has_loaded_course = true;
            editor.set_language(locale);
            setup(&mut editor);
            let img = render_ui(
                w,
                h,
                1.0,
                |ctx| {
                    coursecraft_render::install_fonts(ctx);
                    coursecraft_render::apply_style(ctx, ThemeMode::Light);
                    let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                },
                |ctx| {
                    let mut root = egui::Ui::new(
                        ctx.clone(),
                        egui::Id::unique(("m111_s6b_root", name, locale, w, h)),
                        egui::UiBuilder::new()
                            .max_rect(ctx.content_rect())
                            .layer_id(egui::LayerId::background()),
                    );
                    let _ = editor.show(&mut root);
                },
            )
            .unwrap_or_else(|e| panic!("render {name} failed: {e}"));
            let png = encode_png(&img).expect("encode png");
            std::fs::write(out_dir.join(format!("{name}.png")), png).expect("write png");
        };

    for locale in ["kn", "ta", "de", "it"] {
        render_one(&format!("{locale}-main"), locale, 1440, 900, &|e| {
            e.ui.ribbon.visible = true;
            e.ui.ribbon.tab = "home";
            e.ui.ribbon.collapsed = false;
        });
        render_one(&format!("{locale}-triggers"), locale, 1440, 900, &|e| {
            crate::dock::reveal(e, Panel::Triggers);
        });
        render_one(&format!("{locale}-insert-1280"), locale, 1280, 720, &|e| {
            e.ui.ribbon.visible = true;
            e.ui.ribbon.tab = "insert";
            e.ui.ribbon.collapsed = false;
        });
        render_one(
            &format!("{locale}-contextual-1280"),
            locale,
            1280,
            720,
            &|e| {
                e.selection.object = Some("obj_rect".to_owned());
                e.selection.also.clear();
                e.ui.ribbon.visible = true;
                e.ui.ribbon.collapsed = false;
            },
        );
    }
}

const INDIC_PATCHED_LOCALES: &[&str] =
    &["bn", "gu", "hi", "kn", "ml", "mr", "or", "pa", "ta", "te"];

/// Detailed vertical geometry extracted from one `Shape::Text` row.
#[derive(Debug, Clone)]
struct TextVertGeom {
    text: String,
    clip_rect: Rect,
    widget_hint_rect: Rect,
    baseline_y: f32,
    ink_top: f32,
    ink_bot: f32,
    row_h: f32,
    has_underline: bool,
    underline_y: Option<f32>,
}

fn collect_text_vert_geoms(shapes: &[ClippedShape], out: &mut Vec<TextVertGeom>) {
    fn collect_hlines(shape: &Shape, lines: &mut Vec<(Pos2, Pos2)>) {
        match shape {
            Shape::Vec(children) => {
                for child in children {
                    collect_hlines(child, lines);
                }
            }
            Shape::LineSegment { points: [a, b], .. }
                if (a.y - b.y).abs() < 0.5 && (b.x - a.x).abs() >= 8.0 =>
            {
                lines.push((*a, *b));
            }
            _ => {}
        }
    }
    let mut hlines = Vec::new();
    for cs in shapes {
        collect_hlines(&cs.shape, &mut hlines);
    }
    fn walk(shape: &Shape, clip_rect: Rect, hlines: &[(Pos2, Pos2)], out: &mut Vec<TextVertGeom>) {
        match shape {
            Shape::Vec(children) => {
                for child in children {
                    walk(child, clip_rect, hlines, out);
                }
            }
            Shape::Text(t) => {
                let raw = t.galley.text();
                let text = raw.trim();
                if text.is_empty() {
                    return;
                }
                let is_icon = t.galley.job.sections.iter().all(|s| {
                    matches!(
                        &s.format.font_id.family,
                        FontFamily::Name(n) if n.as_ref() == "phosphor" || n.as_ref() == "phosphor-fill"
                    )
                });
                if is_icon {
                    return;
                }
                let has_underline = t
                    .galley
                    .job
                    .sections
                    .iter()
                    .any(|s| s.format.underline != egui::Stroke::NONE);
                for placed in &t.galley.rows {
                    let mb = placed.row.visuals.mesh_bounds;
                    if !mb.is_positive() || !mb.is_finite() {
                        continue;
                    }
                    let origin = t.pos + placed.pos.to_vec2();
                    let row_rect = placed.rect().translate(t.pos.to_vec2());
                    let Some(first_glyph) = placed
                        .row
                        .glyphs
                        .iter()
                        .find(|g| g.font_face_align == egui::epaint::text::FallbackAlign::Baseline)
                        .or_else(|| placed.row.glyphs.first())
                    else {
                        continue;
                    };
                    let baseline_y = origin.y + first_glyph.pos.y;
                    let verts = &placed.row.visuals.mesh.vertices;
                    let gvr = placed.row.visuals.glyph_vertex_range.clone();
                    let mut ink_top = f32::INFINITY;
                    let mut ink_bot = f32::NEG_INFINITY;
                    if let Some(gverts) = verts.get(gvr.clone()) {
                        for v in gverts {
                            ink_top = ink_top.min(origin.y + v.pos.y);
                            ink_bot = ink_bot.max(origin.y + v.pos.y);
                        }
                    }
                    if !ink_top.is_finite() || !ink_bot.is_finite() {
                        ink_top = origin.y + mb.min.y;
                        ink_bot = origin.y + mb.max.y;
                    }
                    let mesh_underline = if has_underline {
                        verts.get(gvr.end..).and_then(|extra| {
                            if extra.is_empty() {
                                None
                            } else {
                                let sum: f32 = extra.iter().map(|v| origin.y + v.pos.y).sum();
                                Some(sum / extra.len() as f32)
                            }
                        })
                    } else {
                        None
                    };
                    let seg_underline = hlines
                        .iter()
                        .find(|(a, b)| {
                            let y = a.y;
                            y >= baseline_y
                                && y <= row_rect.max.y + 4.0
                                && b.x > row_rect.min.x + 2.0
                                && a.x < row_rect.max.x - 2.0
                                && a.x >= row_rect.min.x - 1.0
                                && b.x <= row_rect.max.x + 1.0
                                && (b.x - a.x) < row_rect.width() * 0.9
                        })
                        .map(|(a, _)| a.y);
                    let underline_y = mesh_underline.or(seg_underline);
                    out.push(TextVertGeom {
                        text: placed.row.text().trim().to_owned(),
                        clip_rect,
                        widget_hint_rect: row_rect,
                        baseline_y,
                        ink_top,
                        ink_bot,
                        row_h: placed.row.size.y,
                        has_underline: has_underline || seg_underline.is_some(),
                        underline_y,
                    });
                }
            }
            _ => {}
        }
    }
    for cs in shapes {
        walk(&cs.shape, cs.clip_rect, &hlines, out);
    }
}

fn render_with_geom(
    h: &mut TestHarness,
    locale: &str,
) -> (
    Vec<PaintedText>,
    Vec<TextVertGeom>,
    Vec<crate::test_harness::WidgetNode>,
) {
    h.editor.set_language(locale);
    let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
    let mut all_texts = Vec::new();
    let mut all_geoms = Vec::new();
    let mut widgets = Vec::new();
    for _ in 0..4 {
        let raw_input = h.next_raw_input(Vec::new());
        let out = h.ctx.run_ui(raw_input, |ui| {
            let _ = h.editor.show(ui);
        });
        all_texts.clear();
        all_geoms.clear();
        collect_texts(&out.shapes, &mut all_texts);
        collect_text_vert_geoms(&out.shapes, &mut all_geoms);
        widgets = crate::test_harness::extract_widget_nodes(
            out.platform_output.accesskit_update.as_ref(),
        );
        out.drop_without_applying_deltas();
    }
    (all_texts, all_geoms, widgets)
}

fn build_dynamic_button_aliases(
    editor: &crate::Editor,
    locale: &str,
) -> std::collections::BTreeMap<String, String> {
    let mut map = std::collections::BTreeMap::new();
    let saved = crate::i18n::current();
    let loc_lang = crate::i18n::I18N
        .from_code(locale)
        .unwrap_or(crate::i18n::Lang::EN);

    // Status bar chip: "{n} things to check".
    let count = crate::status::things_to_check(editor);
    let summary_for = |lang| {
        crate::i18n::set_current(lang);
        crate::status::check_summary(count)
    };
    map.insert(summary_for(crate::i18n::Lang::EN), summary_for(loc_lang));

    // Scene header "+ New slide in {scene}" buttons.
    for scene in &editor.session.course.scenes {
        crate::i18n::set_current(crate::i18n::Lang::EN);
        let en = craft_i18n::fmt(
            crate::tl!("New slide in {scene}"),
            &[("scene", scene.title.as_str())],
        );
        crate::i18n::set_current(loc_lang);
        let loc = craft_i18n::fmt(
            crate::tl!("New slide in {scene}"),
            &[("scene", scene.title.as_str())],
        );
        map.insert(en, loc);
    }

    // Trigger row description buttons on the selected slide.
    if let Some(slide) = editor.session.course.slide(&editor.selection.slide) {
        for trig in &slide.triggers {
            crate::i18n::set_current(crate::i18n::Lang::EN);
            let en = crate::triggers::describe_with_course(trig, slide, &editor.session.course);
            crate::i18n::set_current(loc_lang);
            let loc = crate::triggers::describe_with_course(trig, slide, &editor.session.course);
            map.insert(en, loc);
        }
    }

    crate::i18n::set_current(saved);
    map
}

#[test]
fn m111_s6d_trigger_underline_distance_matches_english() {
    let measure = |locale: &str| -> (f32, String) {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        crate::dock::reveal(&mut h.editor, Panel::Triggers);
        let (_, geoms, _) = render_with_geom(&mut h, locale);
        let trig_rect = h
            .editor
            .ui
            .dock
            .rects
            .iter()
            .find(|(p, _)| *p == Panel::Triggers)
            .map(|(_, r)| *r)
            .expect("Triggers panel rect");
        let u = geoms
            .iter()
            .find(|g| {
                g.has_underline
                    && g.underline_y.is_some()
                    && trig_rect.contains(g.widget_hint_rect.center())
                    && g.clip_rect.contains(g.widget_hint_rect.center())
                    && g.clip_rect.intersects(trig_rect)
                    && g.clip_rect.min.y >= trig_rect.min.y - 2.0
            })
            .unwrap_or_else(|| panic!("{locale}: expected underlined trigger row text"));
        let dist = u.underline_y.unwrap() - u.baseline_y;
        (dist, u.text.clone())
    };
    let (en_dist, en_txt) = measure("en");
    let mut failures = Vec::new();
    for &locale in INDIC_PATCHED_LOCALES {
        let (loc_dist, loc_txt) = measure(locale);
        if (loc_dist - en_dist).abs() > 1.0 {
            failures.push(format!(
                "{locale}: underline-to-baseline={loc_dist:.2}px (en={en_dist:.2}px, diff={:+.2}px) on {loc_txt:?} vs {en_txt:?}",
                loc_dist - en_dist
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "trigger underline distance drifted from English:\n{}",
        failures.join("\n")
    );
}

#[test]
fn m111_s6d_text_vertical_center_and_bounds_across_widgets() {
    // Compare baseline offset relative to widget center against English,
    // and ensure glyph ink stays inside each widget across ribbon, doc tabs,
    // fields, combo boxes, dialog buttons and status bar.
    type BaselineMap = std::collections::BTreeMap<&'static str, (f32, f32, f32, Rect)>;
    let measure_widget_baselines = |locale: &str| -> (BaselineMap, Vec<String>) {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        h.editor.ui.properties_tab = PropertiesTab::Slide;
        crate::dock::reveal(&mut h.editor, Panel::Triggers);
        let (_, geoms, widgets) = render_with_geom(&mut h, locale);
        let mut map = std::collections::BTreeMap::new();
        let mut ink_issues = Vec::new();

        // Record representative controls present in every language:
        let find_widget =
            |role: egui::Role, pred: &dyn Fn(&crate::test_harness::WidgetNode) -> bool| {
                widgets.iter().find(|w| w.role == role && pred(w))
            };
        let find_geom_in = |bounds: Rect, needle: Option<&str>| {
            geoms.iter().find(|g| {
                let c = g.widget_hint_rect.center();
                bounds.expand(2.0).contains(c)
                    && g.clip_rect.intersects(bounds)
                    && g.clip_rect.contains(c)
                    && needle.is_none_or(|n| g.text.contains(n))
            })
        };
        let mut check = |key: &'static str,
                         w: Option<&crate::test_harness::WidgetNode>,
                         needle: Option<&str>| {
            let Some(w) = w else { return };
            let Some(g) = find_geom_in(w.bounds, needle) else {
                return;
            };
            let rel = g.baseline_y - w.bounds.center().y;
            let top_out = w.bounds.min.y - g.ink_top;
            let bot_out = g.ink_bot - w.bounds.max.y;
            if top_out > 1.0 || bot_out > 1.0 {
                ink_issues.push(format!(
                    "{locale}/{key} {:?}: ink [{:.1}, {:.1}] outside widget [{:.1}, {:.1}] (top_out={top_out:.1}, bot_out={bot_out:.1})",
                    g.text, g.ink_top, g.ink_bot, w.bounds.min.y, w.bounds.max.y
                ));
            }
            map.insert(key, (rel, g.ink_top, g.ink_bot, w.bounds));
        };

        // Ribbon File tab
        let file_lbl = crate::tl!("File");
        check(
            "ribbon_file",
            find_widget(egui::Role::Tab, &|w| w.label.as_deref() == Some(file_lbl)),
            None,
        );
        // Ribbon Home tab
        let home_lbl = crate::tl!("Home");
        check(
            "ribbon_home",
            find_widget(egui::Role::Tab, &|w| w.label.as_deref() == Some(home_lbl)),
            None,
        );
        // Slide doc tab "1.1 Welcome"
        check(
            "doc_tab_welcome",
            find_widget(egui::Role::Button, &|w| {
                w.label.as_deref().is_some_and(|l| l.contains("1.1"))
            }),
            Some("1.1"),
        );
        // Slide Title text field "Welcome"
        check(
            "field_welcome",
            geoms.iter().find(|g| g.text == "Welcome").and_then(|g| {
                widgets.iter().find(|w| {
                    w.bounds.expand(2.0).contains(g.widget_hint_rect.center())
                        && w.role == egui::Role::TextInput
                })
            }),
            Some("Welcome"),
        );
        // Duration field "5.0 s"
        check(
            "field_duration",
            widgets.iter().find(|w| {
                w.bounds.x_range().min > 1000.0 && find_geom_in(w.bounds, Some("5.0 s")).is_some()
            }),
            Some("5.0 s"),
        );
        // Status bar "1280 × 720 px" and "55%" (or zoom)
        check(
            "status_size",
            widgets
                .iter()
                .filter(|w| {
                    w.role == egui::Role::Button
                        && w.bounds.min.y > 850.0
                        && find_geom_in(w.bounds, Some("1280")).is_some()
                })
                .min_by(|a, b| a.bounds.height().total_cmp(&b.bounds.height())),
            Some("1280"),
        );
        check(
            "status_zoom",
            widgets
                .iter()
                .filter(|w| {
                    w.role == egui::Role::Button
                        && w.bounds.min.y > 850.0
                        && find_geom_in(w.bounds, Some("%")).is_some()
                })
                .min_by(|a, b| a.bounds.height().total_cmp(&b.bounds.height())),
            Some("%"),
        );
        // Combo box "Group by" in Triggers panel: match widget label, panel bounds, and label text.
        let group_lbl = crate::tl!("Group by");
        let triggers_rect = h
            .editor
            .ui
            .dock
            .rects
            .iter()
            .find(|(p, _)| *p == Panel::Triggers)
            .map(|(_, r)| *r);
        check(
            "combo_group_by",
            find_widget(egui::Role::ComboBox, &|w| {
                w.label.as_deref() == Some(group_lbl)
                    && triggers_rect.is_some_and(|r| r.contains(w.bounds.center()))
            }),
            Some(group_lbl),
        );
        // Triggers filter field hint text (single-line placeholder stays centred in Indic scripts).
        let filter_hint = crate::tl!("Filter triggers…");
        check(
            "field_triggers_filter_hint",
            find_widget(egui::Role::TextInput, &|w| {
                w.bounds.min.y > 600.0
                    && w.bounds.min.x > 1000.0
                    && find_geom_in(w.bounds, Some(filter_hint)).is_some()
            }),
            Some(filter_hint),
        );

        // Publish dialog: left nav "LMS" and dialog buttons
        let mut h_pub = new_docked_harness((1440.0, 900.0), locale);
        h_pub.editor.open_publish_dialog();
        let (_, pgeoms, pwidgets) = render_with_geom(&mut h_pub, locale);
        let pub_find_geom = |bounds: Rect, needle: Option<&str>| {
            pgeoms.iter().find(|g| {
                let c = g.widget_hint_rect.center();
                bounds.expand(2.0).contains(c) && needle.is_none_or(|n| g.text.contains(n))
            })
        };
        let mut pcheck = |key: &'static str,
                          w: Option<&crate::test_harness::WidgetNode>,
                          needle: Option<&str>| {
            let Some(w) = w else { return };
            let Some(g) = pub_find_geom(w.bounds, needle) else {
                return;
            };
            let rel = g.baseline_y - w.bounds.center().y;
            let top_out = w.bounds.min.y - g.ink_top;
            let bot_out = g.ink_bot - w.bounds.max.y;
            if top_out > 1.0 || bot_out > 1.0 {
                ink_issues.push(format!(
                    "{locale}/{key} {:?}: ink [{:.1}, {:.1}] outside widget [{:.1}, {:.1}] (top_out={top_out:.1}, bot_out={bot_out:.1})",
                    g.text, g.ink_top, g.ink_bot, w.bounds.min.y, w.bounds.max.y
                ));
            }
            map.insert(key, (rel, g.ink_top, g.ink_bot, w.bounds));
        };
        pcheck(
            "dialog_lms",
            pwidgets
                .iter()
                .find(|w| w.role == egui::Role::Button && w.label.as_deref() == Some("LMS")),
            Some("LMS"),
        );
        let cancel_lbl = crate::tl!("Cancel");
        pcheck(
            "dialog_cancel",
            pwidgets
                .iter()
                .find(|w| w.role == egui::Role::Button && w.label.as_deref() == Some(cancel_lbl)),
            None,
        );

        (map, ink_issues)
    };

    let (en_map, en_ink) = measure_widget_baselines("en");
    assert!(
        en_ink.is_empty(),
        "English ink issues:\n{}",
        en_ink.join("\n")
    );
    let mut failures = Vec::new();
    for &locale in INDIC_PATCHED_LOCALES {
        let (loc_map, ink_issues) = measure_widget_baselines(locale);
        failures.extend(ink_issues);
        for (key, &(en_rel, _, _, _)) in &en_map {
            let Some(&(loc_rel, _, _, loc_b)) = loc_map.get(key) else {
                continue;
            };
            let diff = loc_rel - en_rel;
            if diff.abs() > 1.5 {
                failures.push(format!(
                    "{locale}/{key}: baseline-to-center={loc_rel:+.2}px (en={en_rel:+.2}px, diff={diff:+.2}px) widget_h={:.1}",
                    loc_b.height()
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "vertical centering / widget ink bounds failures:\n{}",
        failures.join("\n")
    );
}

#[test]
fn m111_s6d_tab_bars_fit_text_vertically() {
    let mut failures = Vec::new();
    for &locale in INDIC_PATCHED_LOCALES {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        let (_, geoms, widgets) = render_with_geom(&mut h, locale);
        let file_lbl = crate::tl!("File");
        let strip_bottom = crate::ribbon::measure_metrics(&h.ctx, &h.editor).strip_h;
        let doc_bottom = strip_bottom + crate::ribbon::height_for(&h.ctx, &h.editor)
            - crate::ribbon::measure_metrics(&h.ctx, &h.editor).strip_h
            + crate::doc_tabs::row_height(&h.ctx);
        // Check File pill and every tab in the ribbon tab strip.
        for w in widgets
            .iter()
            .filter(|w| w.role == egui::Role::Tab && w.bounds.max.y <= strip_bottom + 2.0)
        {
            if let Some(g) = geoms
                .iter()
                .find(|g| w.bounds.expand(2.0).contains(g.widget_hint_rect.center()))
            {
                let top_out = w.bounds.min.y - g.ink_top;
                let bot_out = g.ink_bot - w.bounds.max.y;
                if top_out > 0.5 || bot_out > 0.5 {
                    failures.push(format!(
                        "{locale}/ribbon_tab {:?}: ink [{:.1}, {:.1}] outside tab [{:.1}, {:.1}]",
                        g.text, g.ink_top, g.ink_bot, w.bounds.min.y, w.bounds.max.y
                    ));
                }
                if w.label.as_deref() == Some(file_lbl) {
                    let pill = w.bounds.shrink(2.0);
                    if g.ink_top < pill.min.y - 0.5 || g.ink_bot > pill.max.y + 0.5 {
                        failures.push(format!(
                            "{locale}/file_pill {:?}: ink [{:.1}, {:.1}] outside pill [{:.1}, {:.1}]",
                            g.text, g.ink_top, g.ink_bot, pill.min.y, pill.max.y
                        ));
                    }
                }
            }
        }
        // Check document tab "1.1 Welcome" stays inside both its button and clip rect.
        if let Some(g) = geoms
            .iter()
            .find(|g| g.text.contains("1.1") && g.widget_hint_rect.max.y <= doc_bottom + 4.0)
            && (g.ink_top < g.clip_rect.min.y - 0.5 || g.ink_bot > g.clip_rect.max.y + 0.5)
        {
            failures.push(format!(
                "{locale}/doc_tab {:?}: ink [{:.1}, {:.1}] outside clip [{:.1}, {:.1}]",
                g.text, g.ink_top, g.ink_bot, g.clip_rect.min.y, g.clip_rect.max.y
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "tab bar vertical clipping:\n{}",
        failures.join("\n")
    );
}

#[test]
fn m111_s6d_telugu_line_height_compact() {
    let mut h = new_docked_harness((1440.0, 900.0), "te");
    crate::dock::reveal(&mut h.editor, Panel::Triggers);
    let (_, geoms, _) = render_with_geom(&mut h, "te");
    let trig_rect = h
        .editor
        .ui
        .dock
        .rects
        .iter()
        .find(|(p, _)| *p == Panel::Triggers)
        .map(|(_, r)| *r)
        .expect("Triggers panel rect");
    let trig = geoms
        .iter()
        .find(|g| {
            g.has_underline
                && trig_rect.contains(g.widget_hint_rect.center())
                && g.clip_rect.contains(g.widget_hint_rect.center())
                && g.clip_rect.min.y >= trig_rect.min.y - 2.0
        })
        .expect("underlined trigger row in Telugu");
    let extra = coursecraft_render::ui_line_height_extra(&h.ctx);
    let lh_13 = coursecraft_render::ui_line_height(&h.ctx, 13.0).unwrap_or(trig.row_h);
    // Google Sans Telugu conjuncts reach 15 px above + 12 px below the baseline at 13 pt
    // (27.0 px ink span), so 27.0 px is the minimum row height without overlapping lines;
    // keep it well below symmetric font-metric growth (33.5 px).
    assert!(
        lh_13 <= 27.2,
        "Telugu 13pt line height should stay compact (<= 27.2 px), got {lh_13:.2} px (extra={extra:.2})"
    );
    assert!(
        trig.row_h <= 28.0,
        "Telugu trigger row_h should stay compact (<= 28.0 px), got {:.2} px (lh_13={lh_13:.2}, extra={extra:.2}, text={:?})",
        trig.row_h,
        trig.text
    );
}

#[test]
#[ignore = "renders s7 RTL review PNGs to target/m111/pics/s7/"]
fn m111_s7_render_review_screenshots() {
    use coursecraft_render::offscreen::{encode_png, render_ui};

    let out_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/pics/s7");
    std::fs::create_dir_all(&out_dir).expect("create pics/s7");

    let render_one =
        |name: &str, locale: &str, w: u32, h: u32, setup: &dyn Fn(&mut crate::Editor)| {
            let mut editor = crate::Editor::new(make_sample_course());
            editor.ui.show_welcome = false;
            editor.ui.has_loaded_course = true;
            editor.set_language(locale);
            setup(&mut editor);
            // Warm one frame so fonts, vertical metrics, and direction settle.
            let mut warm = |ctx: &egui::Context| {
                let mut root = egui::Ui::new(
                    ctx.clone(),
                    egui::Id::unique(("m111_s7_root", name, locale, w, h)),
                    egui::UiBuilder::new()
                        .max_rect(ctx.content_rect())
                        .layer_id(egui::LayerId::background()),
                );
                let _ = editor.show(&mut root);
            };
            let _ = render_ui(
                w,
                h,
                1.0,
                |ctx| {
                    coursecraft_render::install_fonts(ctx);
                    coursecraft_render::apply_style(ctx, ThemeMode::Light);
                    let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                },
                &mut warm,
            );
            let img = render_ui(
                w,
                h,
                1.0,
                |ctx| {
                    coursecraft_render::install_fonts(ctx);
                    coursecraft_render::apply_style(ctx, ThemeMode::Light);
                    let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                },
                |ctx| {
                    let mut root = egui::Ui::new(
                        ctx.clone(),
                        egui::Id::unique(("m111_s7_root", name, locale, w, h)),
                        egui::UiBuilder::new()
                            .max_rect(ctx.content_rect())
                            .layer_id(egui::LayerId::background()),
                    );
                    let _ = editor.show(&mut root);
                },
            )
            .unwrap_or_else(|e| panic!("render {name} failed: {e}"));
            let png = encode_png(&img).expect("encode png");
            std::fs::write(out_dir.join(format!("{name}.png")), png).expect("write png");
        };

    for locale in ["ar", "ur"] {
        // 1. Slide view (Home + Properties + Triggers)
        render_one(&format!("{locale}-1-slide"), locale, 1440, 900, &|e| {
            e.ui.ribbon.tab = "home";
            e.ui.properties_tab = PropertiesTab::Slide;
            crate::dock::reveal(e, Panel::Triggers);
        });
        // 2. Course Map (Story) view
        render_one(&format!("{locale}-2-map"), locale, 1440, 900, &|e| {
            e.ui.story_view = true;
        });
        // 3. Master view
        render_one(&format!("{locale}-3-master"), locale, 1440, 900, &|e| {
            e.ui.master_view = true;
        });
        // 4. States / Timeline view
        render_one(&format!("{locale}-4-states"), locale, 1440, 900, &|e| {
            e.ui.properties_tab = PropertiesTab::Object;
            crate::dock::reveal(e, Panel::States);
        });
        // 5. File page view
        render_one(&format!("{locale}-5-file"), locale, 1440, 900, &|e| {
            crate::file_page::open(e);
        });
        // Insert tab at 1280x720
        render_one(&format!("{locale}-insert-1280"), locale, 1280, 720, &|e| {
            e.ui.ribbon.visible = true;
            e.ui.ribbon.tab = "insert";
            e.ui.ribbon.collapsed = false;
        });
        // Publish dialog
        render_one(&format!("{locale}-publish"), locale, 1440, 900, &|e| {
            e.open_publish_dialog();
        });
        // Preferences dialog
        render_one(&format!("{locale}-prefs"), locale, 1440, 900, &|e| {
            e.open_preferences();
        });
    }
    // Also render Telugu Triggers so we can visually verify leftover item 7.
    render_one("te-triggers-check", "te", 1440, 900, &|e| {
        crate::dock::reveal(e, Panel::Triggers);
    });
}

#[test]
#[ignore = "renders s7b RTL review PNGs to target/m111/pics/s7b/"]
fn m111_s7b_render_review_screenshots() {
    use coursecraft_render::offscreen::{encode_png, render_ui};

    let out_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/pics/s7b");
    std::fs::create_dir_all(&out_dir).expect("create pics/s7b");

    let render_one =
        |name: &str, locale: &str, w: u32, h: u32, setup: &dyn Fn(&mut crate::Editor)| {
            let mut editor = crate::Editor::new(make_sample_course());
            editor.ui.show_welcome = false;
            editor.ui.has_loaded_course = true;
            editor.set_language(locale);
            setup(&mut editor);
            // Warm 3 frames so fonts, vertical metrics, scrollbars, and direction settle.
            for _ in 0..3 {
                let _ = render_ui(
                    w,
                    h,
                    1.0,
                    |ctx| {
                        coursecraft_render::install_fonts(ctx);
                        coursecraft_render::apply_style(ctx, ThemeMode::Light);
                        let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                    },
                    |ctx| {
                        let mut root = egui::Ui::new(
                            ctx.clone(),
                            egui::Id::unique(("m111_s7b_root", name, locale, w, h)),
                            egui::UiBuilder::new()
                                .max_rect(ctx.content_rect())
                                .layer_id(egui::LayerId::background()),
                        );
                        let _ = editor.show(&mut root);
                    },
                );
            }
            let img = render_ui(
                w,
                h,
                1.0,
                |ctx| {
                    coursecraft_render::install_fonts(ctx);
                    coursecraft_render::apply_style(ctx, ThemeMode::Light);
                    let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                },
                |ctx| {
                    let mut root = egui::Ui::new(
                        ctx.clone(),
                        egui::Id::unique(("m111_s7b_root", name, locale, w, h)),
                        egui::UiBuilder::new()
                            .max_rect(ctx.content_rect())
                            .layer_id(egui::LayerId::background()),
                    );
                    let _ = editor.show(&mut root);
                },
            )
            .unwrap_or_else(|e| panic!("render {name} failed: {e}"));
            let png = encode_png(&img).expect("encode png");
            std::fs::write(out_dir.join(format!("{name}.png")), png).expect("write png");
        };

    for locale in ["ar", "ur", "en"] {
        render_one(&format!("{locale}-1-slide"), locale, 1440, 900, &|e| {
            e.ui.ribbon.tab = "home";
            e.ui.properties_tab = PropertiesTab::Slide;
            crate::dock::reveal(e, Panel::Triggers);
        });
        render_one(&format!("{locale}-publish"), locale, 1440, 900, &|e| {
            e.open_publish_dialog();
        });
        render_one(&format!("{locale}-prefs"), locale, 1440, 900, &|e| {
            e.open_preferences();
        });
        render_one(&format!("{locale}-shape-props"), locale, 1440, 900, &|e| {
            e.ui.ribbon.tab = "home";
            e.ui.properties_tab = PropertiesTab::Object;
            if let Some(obj_id) = e
                .session
                .course
                .slides()
                .next()
                .and_then(|s| s.objects.first())
                .map(|o| o.id.clone())
            {
                e.selection.object = Some(obj_id);
            }
            crate::dock::reveal(e, Panel::Triggers);
        });
        render_one(
            &format!("{locale}-trigger-dialog"),
            locale,
            1440,
            900,
            &|e| {
                let _ = crate::snapshot::open_window(e, "trigger-editor");
            },
        );
        render_one(&format!("{locale}-insert-slide"), locale, 1440, 900, &|e| {
            let _ = crate::snapshot::open_window(e, "insert-slide");
        });
        if locale != "en" {
            render_one(&format!("{locale}-2-map"), locale, 1440, 900, &|e| {
                e.ui.story_view = true;
            });
            render_one(&format!("{locale}-3-master"), locale, 1440, 900, &|e| {
                e.ui.master_view = true;
            });
            render_one(&format!("{locale}-4-states"), locale, 1440, 900, &|e| {
                e.ui.properties_tab = PropertiesTab::Object;
                crate::dock::reveal(e, Panel::States);
            });
            render_one(&format!("{locale}-5-file"), locale, 1440, 900, &|e| {
                crate::file_page::open(e);
            });
            render_one(&format!("{locale}-insert-1280"), locale, 1280, 720, &|e| {
                e.ui.ribbon.visible = true;
                e.ui.ribbon.tab = "insert";
                e.ui.ribbon.collapsed = false;
            });
        }
    }
}

#[test]
#[ignore = "renders s7c RTL review PNGs to target/m111/pics/s7c/"]
fn m111_s7c_render_review_screenshots() {
    use coursecraft_render::offscreen::{encode_png, render_ui};

    let out_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/pics/s7c");
    std::fs::create_dir_all(&out_dir).expect("create pics/s7c");

    let render_one =
        |name: &str, locale: &str, w: u32, h: u32, setup: &dyn Fn(&mut crate::Editor)| {
            let mut editor = crate::Editor::new(make_sample_course());
            editor.ui.show_welcome = false;
            editor.ui.has_loaded_course = true;
            editor.theme_pref = coursecraft_render::ThemePref::Light;
            editor.set_language(locale);
            setup(&mut editor);
            for _ in 0..3 {
                let _ = render_ui(
                    w,
                    h,
                    1.0,
                    |ctx| {
                        coursecraft_render::install_fonts(ctx);
                        coursecraft_render::apply_style(ctx, ThemeMode::Light);
                        let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                    },
                    |ctx| {
                        let mut root = egui::Ui::new(
                            ctx.clone(),
                            egui::Id::unique(("m111_s7c_root", name, locale, w, h)),
                            egui::UiBuilder::new()
                                .max_rect(ctx.content_rect())
                                .layer_id(egui::LayerId::background()),
                        );
                        let _ = editor.show(&mut root);
                    },
                );
            }
            let img = render_ui(
                w,
                h,
                1.0,
                |ctx| {
                    coursecraft_render::install_fonts(ctx);
                    coursecraft_render::apply_style(ctx, ThemeMode::Light);
                    let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                },
                |ctx| {
                    let mut root = egui::Ui::new(
                        ctx.clone(),
                        egui::Id::unique(("m111_s7c_root", name, locale, w, h)),
                        egui::UiBuilder::new()
                            .max_rect(ctx.content_rect())
                            .layer_id(egui::LayerId::background()),
                    );
                    let _ = editor.show(&mut root);
                },
            )
            .unwrap_or_else(|e| panic!("render {name} failed: {e}"));
            let png = encode_png(&img).expect("encode png");
            std::fs::write(out_dir.join(format!("{name}.png")), png).expect("write png");
        };

    for locale in ["ar", "ur", "en"] {
        render_one(&format!("{locale}-1-slide"), locale, 1440, 900, &|e| {
            e.ui.ribbon.tab = "home";
            e.ui.properties_tab = PropertiesTab::Slide;
            crate::dock::reveal(e, Panel::Triggers);
        });
        render_one(&format!("{locale}-5-file"), locale, 1440, 900, &|e| {
            crate::file_page::open(e);
        });
        render_one(&format!("{locale}-publish"), locale, 1440, 900, &|e| {
            e.open_publish_dialog();
        });
        render_one(&format!("{locale}-prefs"), locale, 1440, 900, &|e| {
            e.open_preferences();
        });
    }
}

#[test]
#[ignore = "renders s6d review PNGs to target/m111/pics/s6d/"]
fn m111_s6d_render_review_screenshots() {
    use coursecraft_render::offscreen::{encode_png, render_ui};

    let out_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/pics/s6d");
    std::fs::create_dir_all(&out_dir).expect("create pics/s6d");

    let render_one =
        |name: &str, locale: &str, w: u32, h: u32, setup: &dyn Fn(&mut crate::Editor)| {
            let mut editor = crate::Editor::new(make_sample_course());
            editor.ui.show_welcome = false;
            editor.ui.has_loaded_course = true;
            editor.set_language(locale);
            setup(&mut editor);
            let img = render_ui(
                w,
                h,
                1.0,
                |ctx| {
                    coursecraft_render::install_fonts(ctx);
                    coursecraft_render::apply_style(ctx, ThemeMode::Light);
                    let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                },
                |ctx| {
                    let mut root = egui::Ui::new(
                        ctx.clone(),
                        egui::Id::unique(("m111_s6d_root", name, locale, w, h)),
                        egui::UiBuilder::new()
                            .max_rect(ctx.content_rect())
                            .layer_id(egui::LayerId::background()),
                    );
                    let _ = editor.show(&mut root);
                },
            )
            .unwrap_or_else(|e| panic!("render {name} failed: {e}"));
            let png = encode_png(&img).expect("encode png");
            std::fs::write(out_dir.join(format!("{name}.png")), png).expect("write png");
        };

    for locale in ["en", "te", "kn", "ml", "hi", "or"] {
        render_one(&format!("{locale}-triggers"), locale, 1440, 900, &|e| {
            crate::dock::reveal(e, Panel::Triggers);
        });
        render_one(&format!("{locale}-publish"), locale, 1440, 900, &|e| {
            e.open_publish_dialog();
        });
        render_one(&format!("{locale}-prefs"), locale, 1440, 900, &|e| {
            e.open_preferences();
        });
        render_one(&format!("{locale}-insert-1280"), locale, 1280, 720, &|e| {
            e.ui.ribbon.visible = true;
            e.ui.ribbon.tab = "insert";
            e.ui.ribbon.collapsed = false;
        });
    }
}

#[test]
fn m111_s6d_no_line_touch_across_indic_languages() {
    let mut findings = Vec::new();
    for &locale in INDIC_PATCHED_LOCALES {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        h.editor.ui.properties_tab = PropertiesTab::Slide;
        crate::dock::reveal(&mut h.editor, Panel::Triggers);
        let (texts, widgets) = render_with_texts(&mut h, locale);
        let ribbon_rect = h.editor.ui.ribbon.rect;
        let status_top = 900.0 - crate::status::status_bar_height(&h.ctx);
        let canvas_rect = h
            .editor
            .ui
            .dock
            .rects
            .iter()
            .find(|(p, _)| *p == Panel::Canvas)
            .map(|(_, r)| *r);
        for issue in check_frame_texts(
            &texts,
            &widgets,
            h.screen_rect,
            ribbon_rect,
            status_top,
            canvas_rect,
            true,
        ) {
            if issue.kind == "line-touch" {
                findings.push(format!("{locale}/main {}", issue.detail));
            }
        }
        // Publish dialog
        let mut hp = new_docked_harness((1440.0, 900.0), locale);
        hp.editor.open_publish_dialog();
        let (ptexts, pwidgets) = render_with_texts(&mut hp, locale);
        for issue in check_frame_texts(
            &ptexts,
            &pwidgets,
            hp.screen_rect,
            Rect::NOTHING,
            f32::INFINITY,
            None,
            false,
        ) {
            if issue.kind == "line-touch" {
                findings.push(format!("{locale}/publish {}", issue.detail));
            }
        }
    }
    assert!(
        findings.is_empty(),
        "line-touch found in Indic languages:\n{}",
        findings.join("\n")
    );
}

fn hunt_harness(size: (f32, f32), locale: &str, zoom: f32) -> TestHarness {
    let course = make_sample_course();
    let mut h = TestHarness::new_with_config(course, size, ThemeMode::Light, zoom, true);
    coursecraft_render::install_fonts(&h.ctx);
    let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        docked: true,
        ..crate::dock::LayoutPrefs::default()
    });
    h.editor.ui.show_welcome = false;
    h.editor.ui.has_loaded_course = true;
    h.editor.set_language(locale);
    h.idle_frame();
    h.idle_frame();
    h
}

#[test]
fn hunt0210_c_ribbon_tabs_offscreen_at_200_scale() {
    for locale in ["ta", "te", "de", "ur"] {
        let mut h = hunt_harness((1280.0, 720.0), locale, 2.0);
        h.editor.ui.ribbon.tab = "home";
        let (_, widgets) = render_with_texts(&mut h, locale);
        let search_label = crate::tl!("Search").to_owned();
        let search_btn = widgets
            .iter()
            .find(|w| {
                w.role == egui::Role::Button && w.label.as_deref() == Some(search_label.as_str())
            })
            .unwrap_or_else(|| {
                panic!("{locale}: Search button missing from the accessibility tree")
            });
        assert!(
            search_btn.bounds.min.x >= h.screen_rect.min.x - 1.0
                && search_btn.bounds.max.x <= h.screen_rect.max.x + 1.0
                && search_btn.bounds.max.y <= h.screen_rect.max.y + 1.0,
            "{locale}: Search button is outside 640x360 at 200% scale: {:?} vs {:?}",
            search_btn.bounds,
            h.screen_rect
        );

        let all_tabs = [
            "File",
            "Home",
            "Insert",
            "Slides",
            "Design",
            "Transitions",
            "Animations",
            "View",
            "AI",
            "Help",
        ];
        let mut overflowed = Vec::new();
        for tab in all_tabs {
            let label = crate::tl!(tab).to_owned();
            if let Some(w) = widgets
                .iter()
                .find(|w| w.role == egui::Role::Tab && w.label.as_deref() == Some(label.as_str()))
            {
                assert!(
                    w.bounds.min.x >= h.screen_rect.min.x - 1.0
                        && w.bounds.max.x <= h.screen_rect.max.x + 1.0
                        && w.bounds.max.y <= h.screen_rect.max.y + 1.0,
                    "{locale}: visible ribbon tab {tab:?} is outside the {:.0}x{:.0} window at 200% scale: bounds {:?} screen {:?}",
                    h.screen_rect.width(),
                    h.screen_rect.height(),
                    w.bounds,
                    h.screen_rect
                );
            } else {
                overflowed.push((tab, label));
            }
        }
        if !overflowed.is_empty() {
            let more_label = crate::tl!("More tabs").to_owned();
            let more_btn = widgets
                .iter()
                .find(|w| {
                    w.role == egui::Role::Button && w.label.as_deref() == Some(more_label.as_str())
                })
                .unwrap_or_else(|| {
                    panic!(
                        "{locale}: tabs {overflowed:?} overflowed but {more_label:?} button is missing"
                    )
                })
                .clone();
            assert!(
                more_btn.bounds.min.x >= h.screen_rect.min.x - 1.0
                    && more_btn.bounds.max.x <= h.screen_rect.max.x + 1.0
                    && more_btn.bounds.max.y <= h.screen_rect.max.y + 1.0,
                "{locale}: More tabs button {:?} is outside screen {:?}",
                more_btn.bounds,
                h.screen_rect
            );
            h.click_at(more_btn.bounds.center());
            h.idle_frame();
            let (_, menu_widgets) = render_with_texts(&mut h, locale);
            for (tab, label) in overflowed {
                let found = menu_widgets
                    .iter()
                    .find(|w| w.label.as_deref() == Some(label.as_str()))
                    .unwrap_or_else(|| {
                        panic!(
                            "{locale}: overflowed ribbon tab {tab:?} ({label:?}) missing from More tabs menu"
                        )
                    });
                assert!(
                    found.bounds.min.x >= h.screen_rect.min.x - 1.0
                        && found.bounds.max.x <= h.screen_rect.max.x + 1.0
                        && found.bounds.max.y <= h.screen_rect.max.y + 1.0,
                    "{locale}: More tabs item {tab:?} {:?} is outside screen {:?}",
                    found.bounds,
                    h.screen_rect
                );
            }
        }
    }
    crate::i18n::set_current(crate::i18n::Lang::EN);
}

#[test]
fn m111_f2_ribbon_all_tabs_fit_has_no_more_button() {
    let mut h = hunt_harness((1440.0, 900.0), "en", 1.0);
    h.editor.ui.ribbon.tab = "home";
    let (_, widgets) = render_with_texts(&mut h, "en");
    assert!(
        widgets
            .iter()
            .all(|w| w.label.as_deref() != Some("More tabs")),
        "More tabs button must not appear when all tabs fit at 1440x900"
    );
    for tab in [
        "File",
        "Home",
        "Insert",
        "Slides",
        "Design",
        "Transitions",
        "Animations",
        "View",
        "AI",
        "Help",
    ] {
        assert!(
            widgets
                .iter()
                .any(|w| w.role == egui::Role::Tab && w.label.as_deref() == Some(tab)),
            "expected tab {tab:?} visible directly at 1440x900"
        );
    }
}

#[test]
fn m111_f2_trigger_row_actions_never_cover_sentence() {
    use crate::triggers_inline::InlineSlotKind;

    for locale in ["en", "de", "ta", "ar"] {
        for panel_w in [240.0_f32, 280.0, 400.0] {
            let course: coursecraft_course::Course = serde_json::from_value(serde_json::json!({
                "schema_version": 1,
                "id": "c-f2",
                "title": "F2 Triggers",
                "slide_size": { "w": 1280, "h": 720 },
                "scenes": [{
                    "id": "sc1",
                    "title": "Scene",
                    "slides": [{
                        "id": "s1",
                        "title": "Slide 1",
                        "duration_ms": 60000,
                        "objects": [
                            {
                                "id": "short_btn",
                                "name": "Go",
                                "frame": { "x": 100, "y": 100, "w": 120, "h": 40 },
                                "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" }
                            },
                            {
                                "id": "long_btn",
                                "name": "Primary Navigation Continue Button",
                                "frame": { "x": 100, "y": 160, "w": 220, "h": 40 },
                                "kind": { "type": "shape", "shape": "rectangle", "fill": "#10B981" }
                            }
                        ],
                        "layers": [
                            { "id": "l1", "name": "Tip", "objects": [] },
                            { "id": "l2", "name": "Detailed Completion Feedback Layer", "objects": [] }
                        ],
                        "triggers": [
                            {
                                "when": { "event": "click", "object": "short_btn" },
                                "action": { "action": "show_layer", "layer": "l1" }
                            },
                            {
                                "when": { "event": "click", "object": "long_btn" },
                                "action": { "action": "show_layer", "layer": "l2" }
                            }
                        ]
                    }]
                }]
            }))
            .expect("valid f2 course");

            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            coursecraft_render::install_fonts(&ctx);
            coursecraft_render::apply_style(&ctx, ThemeMode::Light);
            let _ = coursecraft_render::install_ui_locale_font(&ctx, locale);
            let mut editor = crate::Editor::new(course);
            editor.set_language(locale);
            // Apply thread-local CURRENT_LANG and RTL state matching `locale`.
            {
                let mut tmp = hunt_harness((280.0, 220.0), locale, 1.0);
                tmp.idle_frame();
            }

            let mut frame_time = 0.0_f64;
            let mut run_panel = |ctx: &egui::Context,
                                 editor: &mut crate::Editor,
                                 events: Vec<egui::Event>|
             -> (Vec<Rect>, Vec<crate::test_harness::WidgetNode>) {
                frame_time += 0.5;
                editor.ui.triggers.inline_token_rects.clear();
                let raw = egui::RawInput {
                    time: Some(frame_time),
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(panel_w, 420.0),
                    )),
                    events,
                    ..Default::default()
                };
                let out = ctx.run_ui(raw, |ui| {
                    let mut root = egui::Ui::new(
                        ui.ctx().clone(),
                        egui::Id::unique(("m111_f2_trig_root", locale, panel_w as u32)),
                        egui::UiBuilder::new()
                            .max_rect(Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(panel_w, 420.0),
                            ))
                            .layer_id(egui::LayerId::background()),
                    );
                    let mut actions = Vec::new();
                    crate::triggers::show_triggers_tab(&mut *editor, &mut root, &mut actions);
                });
                let mut text_rects = Vec::new();
                for s in &out.shapes {
                    if let egui::epaint::Shape::Text(t) = &s.shape {
                        let txt = t.galley.text();
                        // Skip Phosphor icon glyphs (rendered inside buttons themselves).
                        if !txt.is_empty()
                            && txt.chars().all(|c| ('\u{E000}'..='\u{F8FF}').contains(&c))
                        {
                            continue;
                        }
                        let origin = t.pos;
                        for row in &t.galley.rows {
                            let r = row.rect().translate(origin.to_vec2());
                            if r.is_positive() {
                                text_rects.push(r);
                            }
                        }
                    }
                }
                let widgets = crate::test_harness::extract_widget_nodes(
                    out.platform_output.accesskit_update.as_ref(),
                );
                out.drop_without_applying_deltas();
                (text_rects, widgets)
            };

            // Warm up layout.
            let _ = run_panel(&ctx, &mut editor, Vec::new());
            let _ = run_panel(&ctx, &mut editor, Vec::new());
            let base_tokens = editor.ui.triggers.inline_token_rects.clone();
            let base_rows = editor.ui.triggers.row_rects.clone();
            assert!(!base_rows.is_empty(), "{locale}@{panel_w}: no trigger rows");

            for row_idx in [0usize, 1usize] {
                // Start each row check cleanly unselected so prior row strips don't shift it.
                editor.ui.triggers.selected_rows.clear();
                let _ = run_panel(&ctx, &mut editor, Vec::new());
                let row_rect = editor
                    .ui
                    .triggers
                    .row_rects
                    .get(&row_idx)
                    .copied()
                    .unwrap_or(base_rows[&row_idx]);
                let before_row_tokens: std::collections::HashMap<_, _> = editor
                    .ui
                    .triggers
                    .inline_token_rects
                    .iter()
                    .filter(|((r, _), _)| *r == row_idx)
                    .map(|(k, v)| (*k, *v))
                    .collect();
                // Select the row so actions show in narrow strip mode too, then hover it.
                let click_pt = egui::pos2(row_rect.min.x + 8.0, row_rect.min.y + 10.0);
                let _ = run_panel(
                    &ctx,
                    &mut editor,
                    vec![
                        egui::Event::PointerMoved(click_pt),
                        egui::Event::PointerButton {
                            pos: click_pt,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers: egui::Modifiers::NONE,
                        },
                        egui::Event::PointerButton {
                            pos: click_pt,
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
                let _ = run_panel(&ctx, &mut editor, Vec::new());
                let active_row_rect = editor
                    .ui
                    .triggers
                    .row_rects
                    .get(&row_idx)
                    .copied()
                    .unwrap_or(row_rect);
                let (text_rects, widgets) = run_panel(&ctx, &mut editor, Vec::new());
                // Token rects must stay at the same place inside their row on select.
                for (key, before_r) in &before_row_tokens {
                    let after_r = editor
                        .ui
                        .triggers
                        .inline_token_rects
                        .get(key)
                        .unwrap_or_else(|| {
                            panic!(
                                "{locale}@{panel_w} row {row_idx}: token {key:?} vanished on select"
                            )
                        });
                    let before_dy = before_r.min.y - row_rect.min.y;
                    let after_dy = after_r.min.y - active_row_rect.min.y;
                    assert!(
                        (before_r.min.x - after_r.min.x).abs() <= 0.5
                            && (before_r.max.x - after_r.max.x).abs() <= 0.5
                            && (before_dy - after_dy).abs() <= 0.5
                            && (before_r.height() - after_r.height()).abs() <= 0.5,
                        "{locale}@{panel_w} row {row_idx}: token {key:?} shifted inside row on select: {before_r:?} (in {row_rect:?}) -> {after_r:?} (in {active_row_rect:?})"
                    );
                }

                // Every action button inside this row must stay clear of all sentence glyph rows.
                let row_tokens: Vec<Rect> = editor
                    .ui
                    .triggers
                    .inline_token_rects
                    .iter()
                    .filter(|((r, _), _)| *r == row_idx)
                    .map(|(_, rect)| *rect)
                    .collect();
                let sentence_rows: Vec<Rect> = text_rects
                    .into_iter()
                    .filter(|tr| {
                        active_row_rect.intersects(*tr)
                            && row_tokens.iter().any(|tok| {
                                (tr.center().y - tok.center().y).abs()
                                    < tr.height().max(tok.height())
                            })
                    })
                    .collect();
                for w in &widgets {
                    if w.role != egui::Role::Button {
                        continue;
                    }
                    // Exclude the row button itself (which covers the whole row).
                    if w.bounds.width() > active_row_rect.width() * 0.6 {
                        continue;
                    }
                    if !active_row_rect.contains(w.bounds.center()) {
                        continue;
                    }
                    for tr in &sentence_rows {
                        assert!(
                            !w.bounds.shrink(0.5).intersects(tr.shrink(0.5)),
                            "{locale}@{panel_w} row {row_idx}: button {:?} ({:?}) covers glyph row {:?}",
                            w.label,
                            w.bounds,
                            tr
                        );
                    }
                }

                // Every row action must be reachable (either direct button on row or in More menu).
                let more_label = crate::tl!("More trigger actions").to_owned();
                let more_btn = widgets
                    .iter()
                    .find(|w| {
                        w.role == egui::Role::Button
                            && w.label.as_deref() == Some(more_label.as_str())
                            && active_row_rect.contains(w.bounds.center())
                    })
                    .unwrap_or_else(|| {
                        panic!(
                            "{locale}@{panel_w} row {row_idx}: More trigger actions button missing"
                        )
                    })
                    .clone();
                let _ = run_panel(
                    &ctx,
                    &mut editor,
                    vec![
                        egui::Event::PointerMoved(more_btn.bounds.center()),
                        egui::Event::PointerButton {
                            pos: more_btn.bounds.center(),
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers: egui::Modifiers::NONE,
                        },
                        egui::Event::PointerButton {
                            pos: more_btn.bounds.center(),
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
                let (_, menu_widgets) = run_panel(&ctx, &mut editor, Vec::new());
                for action_key in ["Duplicate", "Copy", "Disable"] {
                    let action_label = crate::tl!(action_key).to_owned();
                    assert!(
                        menu_widgets
                            .iter()
                            .any(|w| w.label.as_deref() == Some(action_label.as_str())),
                        "{locale}@{panel_w} row {row_idx}: More menu missing {action_key:?} ({action_label:?})"
                    );
                }
                for direct_key in ["Edit trigger", "Delete trigger"] {
                    let direct_label = crate::tl!(direct_key).to_owned();
                    assert!(
                        widgets.iter().any(|w| {
                            w.role == egui::Role::Button
                                && w.label.as_deref() == Some(direct_label.as_str())
                                && active_row_rect.contains(w.bounds.center())
                        }),
                        "{locale}@{panel_w} row {row_idx}: direct button {direct_key:?} ({direct_label:?}) missing"
                    );
                }
                // Close menu.
                let _ = run_panel(
                    &ctx,
                    &mut editor,
                    vec![egui::Event::Key {
                        key: egui::Key::Escape,
                        physical_key: Some(egui::Key::Escape),
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
                let _ = run_panel(&ctx, &mut editor, Vec::new());

                // Clicking every token in the row opens its own picker.
                for (slot, _) in [
                    (0usize, InlineSlotKind::ActionLayer),
                    (1usize, InlineSlotKind::EventObject),
                ] {
                    let Some(&tok_r) = base_tokens.get(&(row_idx, slot)) else {
                        continue;
                    };
                    editor.ui.triggers.inline_picker = None;
                    let _ = run_panel(
                        &ctx,
                        &mut editor,
                        vec![egui::Event::PointerMoved(tok_r.center())],
                    );
                    let _ = run_panel(
                        &ctx,
                        &mut editor,
                        vec![egui::Event::PointerButton {
                            pos: tok_r.center(),
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers: egui::Modifiers::NONE,
                        }],
                    );
                    let _ = run_panel(
                        &ctx,
                        &mut editor,
                        vec![egui::Event::PointerButton {
                            pos: tok_r.center(),
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers: egui::Modifiers::NONE,
                        }],
                    );
                    let _ = run_panel(&ctx, &mut editor, Vec::new());
                    assert!(
                        editor
                            .ui
                            .triggers
                            .inline_picker
                            .as_ref()
                            .is_some_and(|p| p.trigger_index == row_idx),
                        "{locale}@{panel_w} row {row_idx} slot {slot}: clicking token {tok_r:?} did not open picker"
                    );
                    editor.ui.triggers.inline_picker = None;
                }
            }
        }
    }
    crate::i18n::set_current(crate::i18n::Lang::EN);
}

#[test]
#[ignore = "renders hovered trigger row review PNGs to target/m111/f2-pictures/"]
fn m111_f2_render_trigger_row_pictures() {
    use coursecraft_render::offscreen::{encode_png, render_ui};

    let out_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/f2-pictures");
    std::fs::create_dir_all(&out_dir).expect("create f2-pictures");

    for locale in ["en", "ar"] {
        for (kind, trig_obj, trig_layer) in [
            ("short", "Go", "Tip"),
            (
                "long",
                "Primary Navigation Continue Button",
                "Detailed Completion Feedback Layer",
            ),
        ] {
            let course: coursecraft_course::Course = serde_json::from_value(serde_json::json!({
                "schema_version": 1,
                "id": "c-f2-pic",
                "title": "F2 Triggers",
                "slide_size": { "w": 1280, "h": 720 },
                "scenes": [{
                    "id": "sc1",
                    "title": "Scene",
                    "slides": [{
                        "id": "s1",
                        "title": "Slide 1",
                        "duration_ms": 60000,
                        "objects": [{
                            "id": "obj1",
                            "name": trig_obj,
                            "frame": { "x": 100, "y": 100, "w": 160, "h": 40 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" }
                        }],
                        "layers": [{ "id": "l1", "name": trig_layer, "objects": [] }],
                        "triggers": [{
                            "when": { "event": "click", "object": "obj1" },
                            "action": { "action": "show_layer", "layer": "l1" }
                        }]
                    }]
                }]
            }))
            .expect("valid f2 pic course");

            let mut editor = crate::Editor::new(course);
            editor.set_language(locale);
            // Ensure thread-local CURRENT_LANG matches `locale`.
            let _lang_warm = hunt_harness((280.0, 220.0), locale, 1.0);
            for _ in 0..2 {
                let _ = render_ui(
                    280,
                    220,
                    2.0,
                    |ctx| {
                        coursecraft_render::install_fonts(ctx);
                        coursecraft_render::apply_style(ctx, ThemeMode::Light);
                        let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                        crate::i18n::set_current(
                            crate::i18n::I18N
                                .from_code(locale)
                                .unwrap_or(crate::i18n::Lang::EN),
                        );
                        craft_ui::direction::apply(ctx, crate::i18n::direction());
                    },
                    |ctx| {
                        let mut root = egui::Ui::new(
                            ctx.clone(),
                            egui::Id::unique(("m111_f2_pic", locale, kind)),
                            egui::UiBuilder::new()
                                .max_rect(Rect::from_min_size(
                                    egui::Pos2::ZERO,
                                    egui::vec2(280.0, 220.0),
                                ))
                                .layout(crate::i18n::column_layout())
                                .layer_id(egui::LayerId::background()),
                        );
                        let mut actions = Vec::new();
                        crate::triggers::show_triggers_tab(&mut editor, &mut root, &mut actions);
                    },
                );
            }
            // Select row 0 after warmup so row action buttons render clearly.
            editor.ui.triggers.selected_rows.insert(0);
            editor.ui.triggers.selection_cursor = Some(0);
            let img = render_ui(
                280,
                220,
                2.0,
                |ctx| {
                    coursecraft_render::install_fonts(ctx);
                    coursecraft_render::apply_style(ctx, ThemeMode::Light);
                    let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                    crate::i18n::set_current(
                        crate::i18n::I18N
                            .from_code(locale)
                            .unwrap_or(crate::i18n::Lang::EN),
                    );
                    craft_ui::direction::apply(ctx, crate::i18n::direction());
                },
                |ctx| {
                    let mut root = egui::Ui::new(
                        ctx.clone(),
                        egui::Id::unique(("m111_f2_pic", locale, kind)),
                        egui::UiBuilder::new()
                            .max_rect(Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(280.0, 220.0),
                            ))
                            .layout(crate::i18n::column_layout())
                            .layer_id(egui::LayerId::background()),
                    );
                    let mut actions = Vec::new();
                    crate::triggers::show_triggers_tab(&mut editor, &mut root, &mut actions);
                },
            )
            .expect("render trigger row");
            let path = out_dir.join(format!("{locale}_{kind}_hovered_280.png"));
            std::fs::write(&path, encode_png(&img).expect("encode png")).expect("write png");
        }
    }
    crate::i18n::set_current(crate::i18n::Lang::EN);
}

#[test]
fn m111_f2_all_dialogs_footer_in_window_at_640x360() {
    type DialogEntry = (&'static str, fn(&mut crate::Editor));
    let extra_dialogs: &[DialogEntry] = &[
        ("history", |e| e.ui.show_history = true),
        ("spell_check", crate::spell_check::open),
        ("delete_unused_masters", |e| {
            e.ui.pending_delete_unused_masters = true;
        }),
        ("paste_special", |e| e.open_paste_special()),
        ("text_styles", |e| e.ui.open_text_styles_window = true),
        ("reference", crate::insert_text::open_reference_picker),
        ("symbol", crate::insert_text::open_symbol_picker),
        ("bullets", |e| {
            e.selection.object = e
                .session
                .course
                .scenes
                .first()
                .and_then(|s| s.slides.first())
                .and_then(|s| s.objects.first())
                .map(|o| o.id.clone());
            crate::bullets_dialog::open(e);
        }),
        ("cursor", crate::cursor_dialog::open_cursor_dialog),
        ("timing", crate::timeline_timing::open_timing_dialog),
        ("captions", |e| {
            let sid = e.selection.slide.clone();
            e.open_captions_editor(&sid, "obj1");
        }),
        ("ai_quiz", crate::ai_assess::open_quiz),
        ("ai_question", crate::ai_assess::open_question),
        ("ai_write_insert", crate::ai_write::open_insert_text),
        ("ai_write_edit", |e| {
            e.selection.object = e
                .session
                .course
                .scenes
                .first()
                .and_then(|s| s.slides.first())
                .and_then(|s| s.objects.first())
                .map(|o| o.id.clone());
            crate::ai_write::open_edit_text(e);
        }),
        ("ai_write_summary", crate::ai_write::open_summary),
        ("theme_reset", |e| {
            e.ui.show_theme_window = true;
            e.ui.theme_dialog.confirm_reset = true;
        }),
        ("theme_fonts", crate::theme_dialog::open_theme_fonts_dialog),
        ("record_webcam", |e| e.open_record_webcam()),
        ("convert_question", crate::convert_question::open_dialog),
        ("remove_font", |e| {
            e.ui.pending_remove_font = Some((
                "SampleFont".to_owned(),
                coursecraft_course::FontStyle::Regular,
            ));
        }),
        ("delete_files", |e| {
            e.ui.show_media_library = true;
            e.ui.media_library.confirm = Some(crate::media_library::DeleteTarget::Selected(
                "sample.png".to_owned(),
            ));
        }),
        ("sync_narration", |e| e.open_sync_to_narration(None)),
        ("audio_editor", |e| {
            let sid = e.selection.slide.clone();
            e.open_audio_editor(&sid, "obj1");
        }),
        ("video_editor", |e| {
            let sid = e.selection.slide.clone();
            e.open_video_editor(&sid, "obj1");
        }),
        ("transcribe", |e| {
            let sid = e.selection.slide.clone();
            e.open_transcribe_dialog(&sid, "obj1", "audio.wav");
        }),
        ("link_dialog", |e| {
            e.ui.properties_tab = crate::PropertiesTab::Object;
            e.ui.properties.link_dialog_open = true;
        }),
        ("apply_feedback", |e| {
            e.ui.pending_apply_feedback = Some(coursecraft_course::FeedbackKind::Correct);
        }),
    ];

    let mut failures = Vec::new();
    let footer_words = [
        "OK",
        "Cancel",
        "Close",
        "Save",
        "Apply",
        "Add",
        "Add slides",
        "Insert",
        "Publish",
        "Done",
        "Export",
        "Replace",
        "Delete",
        "Reset",
        "Convert",
        "Transcribe",
        "Import",
        "Remove",
    ];
    for locale in ["en", "ta", "de", "ur"] {
        // Run one frame first so thread-local CURRENT_LANG matches `locale`.
        let _warm = hunt_harness((1280.0, 720.0), locale, 2.0);
        let translated_footer: Vec<String> = footer_words
            .iter()
            .map(|w| crate::tl!(w).to_owned())
            .collect();
        type NamedOpener = (String, fn(&mut crate::Editor));
        let all_openers: Vec<NamedOpener> = crate::snapshot::WINDOWS
            .iter()
            .filter(|s| s.name != "welcome")
            .map(|s| (format!("window:{}", s.name), s.open))
            .chain(
                extra_dialogs
                    .iter()
                    .map(|(n, f)| (format!("extra:{n}"), *f)),
            )
            .collect();
        for (name, open) in all_openers {
            let mut h = hunt_harness((1280.0, 720.0), locale, 2.0);
            h.editor.selection.slide = h
                .editor
                .session
                .course
                .scenes
                .first()
                .and_then(|s| s.slides.first())
                .map(|s| s.id.clone())
                .unwrap_or_default();
            h.editor.selection.object = h
                .editor
                .session
                .course
                .scenes
                .first()
                .and_then(|s| s.slides.first())
                .and_then(|s| s.objects.first())
                .map(|o| o.id.clone());
            open(&mut h.editor);
            h.idle_frame();
            h.idle_frame();
            h.idle_frame();
            let raw = h.next_raw_input(Vec::new());
            let out = h.ctx.run_ui(raw, |ui| {
                let _ = h.editor.show(ui);
            });
            let layers = crate::test_harness::capture_layers(&h.ctx);
            let widgets = crate::test_harness::extract_widget_nodes(
                out.platform_output.accesskit_update.as_ref(),
            );
            out.drop_without_applying_deltas();
            let screen = h.screen_rect;
            for (layer_id, shapes) in &layers {
                if layer_id.order == egui::Order::Middle && !shapes.is_empty() {
                    let mut bounds = Rect::NOTHING;
                    for s in shapes {
                        let clipped = s.shape.visual_bounding_rect().intersect(s.clip_rect);
                        if clipped.is_positive() {
                            bounds = bounds.union(clipped);
                        }
                    }
                    if bounds.is_positive()
                        && (bounds.min.x < screen.min.x - 1.5
                            || bounds.max.x > screen.max.x + 1.5
                            || bounds.min.y < screen.min.y - 1.5
                            || bounds.max.y > screen.max.y + 1.5)
                    {
                        failures.push(format!(
                            "{locale} {name}: dialog window rect {:?} exceeds screen {:?}",
                            bounds, screen
                        ));
                    }
                }
            }
            for w in &widgets {
                if w.role != egui::Role::Button {
                    continue;
                }
                let Some(lbl) = w.label.as_deref() else {
                    continue;
                };
                // Skip non-footer buttons that live inside a scrolled dialog body or toolbar.
                let is_body_button = (name.ends_with("text-styles")
                    || name.ends_with("text_styles"))
                    && lbl == translated_footer[13]
                    || name.ends_with("player-labels") && lbl == translated_footer[13]
                    || name.ends_with("translations-add")
                        && (lbl == translated_footer[1] || lbl == translated_footer[5])
                    || name.ends_with("translations-edit") && lbl == translated_footer[9]
                    || name.ends_with("theme-pack-save") && lbl == translated_footer[17]
                    || (name.ends_with("media-library") || name.ends_with("delete_files"))
                        && lbl == translated_footer[12];
                if !is_body_button
                    && translated_footer.iter().any(|f| f == lbl)
                    && (w.bounds.min.x < screen.min.x - 1.5
                        || w.bounds.max.x > screen.max.x + 1.5
                        || w.bounds.min.y < screen.min.y - 1.5
                        || w.bounds.max.y > screen.max.y + 1.5)
                {
                    failures.push(format!(
                        "{locale} {name}: footer button {lbl:?} {:?} outside screen {:?}",
                        w.bounds, screen
                    ));
                }
            }
        }
    }
    crate::i18n::set_current(crate::i18n::Lang::EN);
    assert!(
        failures.is_empty(),
        "dialogs overflowing 640x360:\n{}",
        failures.join("\n")
    );
}

#[test]
fn hunt0210_c_layers_header_overlaps_base_row_at_1024() {
    let mut findings = Vec::new();
    for locale in ["ta", "te"] {
        let mut h = hunt_harness((1024.0, 640.0), locale, 1.0);
        h.editor.ui.ribbon.tab = "home";
        h.editor.ui.properties_tab = PropertiesTab::Slide;
        crate::dock::reveal(&mut h.editor, Panel::Triggers);
        let _ = render_with_texts(&mut h, locale);
        let header = h.editor.ui.layers.header_rect.expect("layers header rect");
        let base = h.editor.ui.layers.base_row_rect.expect("base row rect");
        if base.min.y < header.max.y {
            findings.push(format!(
                "{locale}: layers base row {:?} overlaps header {:?} by {:.1}px",
                base,
                header,
                header.max.y - base.min.y
            ));
        }
    }
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

#[test]
fn hunt0210_c_media_library_close_unreachable_at_200_scale() {
    let mut failures = Vec::new();
    for locale in ["ta", "de", "ur"] {
        let mut h = hunt_harness((1280.0, 720.0), locale, 2.0);
        h.editor.ui.show_media_library = true;
        h.idle_frame();
        h.idle_frame();
        let (_, widgets) = render_with_texts(&mut h, locale);
        let close_label = crate::tl!("Close").to_owned();
        let close = widgets
            .iter()
            .find(|w| {
                w.role == egui::Role::Button && w.label.as_deref() == Some(close_label.as_str())
            })
            .or_else(|| {
                widgets.iter().find(|w| {
                    w.role == egui::Role::Button
                        && w.label
                            .as_deref()
                            .is_some_and(|l| l == "Close" || l == close_label)
                })
            });
        match close {
            Some(w) => {
                if w.bounds.max.y > h.screen_rect.max.y + 1.0
                    || w.bounds.min.x < h.screen_rect.min.x - 1.0
                    || w.bounds.max.x > h.screen_rect.max.x + 1.0
                {
                    failures.push(format!(
                        "{locale}: Media library Close button {:?} is outside the screen {:?}",
                        w.bounds, h.screen_rect
                    ));
                }
            }
            None => failures.push(format!(
                "{locale}: Media library Close button not in the accessibility tree (buttons: {:?})",
                widgets
                    .iter()
                    .filter(|w| w.role == egui::Role::Button)
                    .filter_map(|w| w.label.clone())
                    .take(20)
                    .collect::<Vec<_>>()
            )),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn hunt0210_c_outline_footer_buttons_unreachable_at_200_scale() {
    let mut failures = Vec::new();
    for locale in ["ta", "de", "ur"] {
        let mut h = hunt_harness((1280.0, 720.0), locale, 2.0);
        h.editor
            .set_outline_text_for_test("# Scene\n## Slide\n- line\n");
        h.editor.open_outline_dialog();
        h.idle_frame();
        h.idle_frame();
        let (_, widgets) = render_with_texts(&mut h, locale);
        for label in [
            crate::tl!("Add slides").to_owned(),
            crate::tl!("Cancel").to_owned(),
        ] {
            let Some(w) = widgets.iter().find(|w| {
                w.role == egui::Role::Button && w.label.as_deref() == Some(label.as_str())
            }) else {
                failures.push(format!("{locale}: outline button {label:?} not found"));
                continue;
            };
            if w.bounds.max.y > h.screen_rect.max.y + 1.0
                || w.bounds.min.x < h.screen_rect.min.x - 1.0
                || w.bounds.max.x > h.screen_rect.max.x + 1.0
                || w.bounds.min.y < h.screen_rect.min.y - 1.0
            {
                failures.push(format!(
                    "{locale}: Slides from outline button {label:?} {:?} is outside the screen {:?}",
                    w.bounds, h.screen_rect
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn hunt0210_c_web_dialog_input_offscreen_at_200_scale() {
    let mut failures = Vec::new();
    for locale in ["ta", "de", "ur"] {
        let mut h = hunt_harness((1280.0, 720.0), locale, 2.0);
        h.editor.ui.show_web_window = true;
        h.idle_frame();
        h.idle_frame();
        let (_, widgets) = render_with_texts(&mut h, locale);
        let inputs: Vec<_> = widgets
            .iter()
            .filter(|w| w.role == egui::Role::TextInput && w.bounds.width() > 150.0)
            .collect();
        if inputs.is_empty() {
            failures.push(format!(
                "{locale}: no web URL input in the accessibility tree"
            ));
        }
        for w in inputs {
            if w.bounds.min.x < h.screen_rect.min.x - 1.0
                || w.bounds.max.x > h.screen_rect.max.x + 1.0
                || w.bounds.max.y > h.screen_rect.max.y + 1.0
            {
                failures.push(format!(
                    "{locale}: Insert web object URL field {:?} is outside the screen {:?}",
                    w.bounds, h.screen_rect
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
#[allow(clippy::cognitive_complexity)]
fn m111_g2_trigger_rows_all_26_languages() {
    use coursecraft_course::{Action, CmpOp, Condition, Event, Trigger, Value, ValueSource};

    let make_course = || {
        let mut s = Session::blank("Triggers26");
        let sid = s.course.slides().next().expect("slide").id.clone();
        let _ = s.execute(
            "object.add",
            &serde_json::json!({
                "slide": sid,
                "id": "obj_btn",
                "name": "Continue button",
                "kind": { "type": "button", "label": "Continue" },
                "frame": { "x": 100.0, "y": 100.0, "w": 180.0, "h": 48.0 }
            }),
        );
        let _ = s.execute(
            "layer.add",
            &serde_json::json!({ "slide": sid, "name": "Summary" }),
        );
        let _ = s.execute(
            "variable.add",
            &serde_json::json!({ "name": "Score", "value": 0 }),
        );
        if let Some(slide) = s.course.slide_mut(&sid) {
            slide.triggers.push(Trigger {
                action: Action::ShowLayer {
                    layer: "Summary".into(),
                    others: None,
                },
                when: Event::Click {
                    object: "obj_btn".into(),
                },
                condition: Some(Condition::Compare {
                    variable: "Score".into(),
                    op: CmpOp::Ge,
                    value: ValueSource::Constant(Value::Number(10.0)),
                }),
                disabled: false,
            });
        }
        s.course
    };

    let mut locales: Vec<&str> = crate::i18n::OFFERED.to_vec();
    assert_eq!(locales.len(), 26, "expected 26 offered languages");
    locales.push("en");

    let mut failures = Vec::new();
    for locale in locales {
        let is_rtl = matches!(locale, "ar" | "ur");
        for panel_w in [320.0_f32, 240.0_f32] {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            coursecraft_render::install_fonts(&ctx);
            coursecraft_render::apply_style(&ctx, coursecraft_render::ThemeMode::Light);
            let _ = coursecraft_render::install_ui_locale_font(&ctx, locale);
            let mut editor = crate::Editor::new(make_course());
            editor.ui.show_welcome = false;
            editor.ui.has_loaded_course = true;
            editor.set_language(locale);
            craft_ui::direction::apply(&ctx, crate::i18n::direction());
            let panel_rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(panel_w, 520.0));

            let run = |events: Vec<egui::Event>, editor: &mut crate::Editor| {
                let lang = crate::i18n::I18N
                    .from_code(locale)
                    .unwrap_or(crate::i18n::Lang::EN);
                crate::i18n::set_current(lang);
                craft_ui::direction::apply(&ctx, crate::i18n::direction());
                let raw = egui::RawInput {
                    screen_rect: Some(panel_rect),
                    events,
                    time: Some(0.0),
                    predicted_dt: 1.0 / 60.0,
                    ..Default::default()
                };
                let out = ctx.run_ui(raw, |ui| {
                    let mut root = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(panel_rect)
                            .layer_id(egui::LayerId::background()),
                    );
                    let mut actions = Vec::new();
                    crate::triggers::show_triggers_tab(editor, &mut root, &mut actions);
                });
                let mut texts = Vec::new();
                collect_texts(&out.shapes, &mut texts);
                let widgets = crate::test_harness::extract_widget_nodes(
                    out.platform_output.accesskit_update.as_ref(),
                );
                out.drop_without_applying_deltas();
                (texts, widgets)
            };

            let _ = run(Vec::new(), &mut editor);
            let (texts, widgets) = run(Vec::new(), &mut editor);
            let Some(&row_rect) = editor.ui.triggers.row_rects.get(&0) else {
                failures.push(format!("{locale}@{panel_w}: trigger row 0 missing"));
                continue;
            };
            // Collect non-icon text rows drawn inside row 0.
            let mut line_rects: Vec<Rect> = Vec::new();
            let mut elided_found = None;
            let mut clipped_found = None;
            for t in &texts {
                if !row_rect.intersects(t.rect) {
                    continue;
                }
                if t.text.trim().is_empty()
                    || t.text
                        .chars()
                        .all(|c| ('\u{E000}'..='\u{F8FF}').contains(&c))
                    || t.text.trim() == "1."
                {
                    continue;
                }
                if t.elided {
                    elided_found = Some(t.text.clone());
                }
                if t.rect.min.x < panel_rect.min.x - 1.5
                    || t.rect.max.x > panel_rect.max.x + 1.5
                    || t.rect.min.x < t.clip_rect.min.x - 1.5
                    || t.rect.max.x > t.clip_rect.max.x + 1.5
                {
                    clipped_found = Some(format!(
                        "{:?} rect={:?} clip={:?}",
                        t.text, t.rect, t.clip_rect
                    ));
                }
                if t.row_glyph_boxes.is_empty() {
                    line_rects.push(t.rect);
                } else {
                    for r in &t.row_glyph_boxes {
                        line_rects.push(*r);
                    }
                }
            }
            if let Some(el) = elided_found {
                failures.push(format!("{locale}@{panel_w}: elided trigger line {el:?}"));
            }
            if let Some(cl) = clipped_found {
                failures.push(format!("{locale}@{panel_w}: clipped trigger line {cl}"));
            }
            // Merge boxes on the same visual band (within 6px) to count distinct lines.
            line_rects.sort_by(|a, b| a.center().y.total_cmp(&b.center().y));
            let mut bands: Vec<Rect> = Vec::new();
            for r in line_rects {
                if let Some(last) = bands.last_mut()
                    && (r.center().y - last.center().y).abs() < 6.0
                {
                    *last = last.union(r);
                } else {
                    bands.push(r);
                }
            }
            if bands.len() < 3 {
                failures.push(format!(
                    "{locale}@{panel_w}: expected >= 3 lines (action, When, If), got {}: {bands:?}",
                    bands.len()
                ));
            }
            if is_rtl {
                for (bi, b) in bands.iter().enumerate() {
                    if b.max.x < row_rect.center().x {
                        let sample: Vec<_> = texts
                            .iter()
                            .filter(|t| row_rect.intersects(t.rect))
                            .map(|t| (t.text.clone(), t.rect))
                            .collect();
                        failures.push(format!(
                            "{locale}@{panel_w}: RTL band {bi} {b:?} not right-aligned in {row_rect:?} all={sample:?}"
                        ));
                    }
                }
            }
            // Verify no row action button covers any text band when selected.
            let sel_pt = pos2(
                if is_rtl {
                    row_rect.max.x - 10.0
                } else {
                    row_rect.min.x + 10.0
                },
                row_rect.min.y + 10.0,
            );
            let _ = run(
                vec![
                    egui::Event::PointerMoved(sel_pt),
                    egui::Event::PointerButton {
                        pos: sel_pt,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: sel_pt,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                &mut editor,
            );
            let (sel_texts, sel_widgets) = run(Vec::new(), &mut editor);
            let active_row = editor
                .ui
                .triggers
                .row_rects
                .get(&0)
                .copied()
                .unwrap_or(row_rect);
            let mut active_lines: Vec<Rect> = Vec::new();
            for t in &sel_texts {
                if active_row.intersects(t.rect)
                    && !t.text.trim().is_empty()
                    && !t
                        .text
                        .chars()
                        .all(|c| ('\u{E000}'..='\u{F8FF}').contains(&c))
                    && t.text.trim() != "1."
                {
                    if t.row_glyph_boxes.is_empty() {
                        active_lines.push(t.rect);
                    } else {
                        active_lines.extend(t.row_glyph_boxes.iter().copied());
                    }
                }
            }
            for w in &sel_widgets {
                if w.role != egui::Role::Button || w.bounds.width() > active_row.width() * 0.6 {
                    continue;
                }
                if !active_row.contains(w.bounds.center()) {
                    continue;
                }
                for lr in &active_lines {
                    if w.bounds.shrink(0.5).intersects(lr.shrink(0.5)) {
                        failures.push(format!(
                            "{locale}@{panel_w}: button {:?} ({:?}) covers text {lr:?}",
                            w.label, w.bounds
                        ));
                    }
                }
            }
            // Clicking a token opens its inline picker.
            let _ = widgets;
            if let Some((_, tok_rect)) = editor
                .ui
                .triggers
                .inline_token_rects
                .iter()
                .find(|((r, _), _)| *r == 0)
            {
                let tp = tok_rect.center();
                let _ = run(
                    vec![
                        egui::Event::PointerMoved(tp),
                        egui::Event::PointerButton {
                            pos: tp,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers: egui::Modifiers::NONE,
                        },
                        egui::Event::PointerButton {
                            pos: tp,
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    &mut editor,
                );
                if editor.ui.triggers.inline_picker.is_none() {
                    failures.push(format!(
                        "{locale}@{panel_w}: clicking token at {tp:?} did not open inline picker"
                    ));
                }
            } else {
                failures.push(format!("{locale}@{panel_w}: no inline token rect on row 0"));
            }
        }
    }
    crate::i18n::set_current(crate::i18n::Lang::EN);
    assert!(
        failures.is_empty(),
        "m111_g2_trigger_rows_all_26_languages found {} issue(s):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
#[allow(clippy::cognitive_complexity)]
fn m111_g2_new_windows_26_language_sweep() {
    use crate::course_settings::CourseSettingsTab;
    use crate::player_preview::PreviewPane;
    use crate::player_window::PlayerCategory;
    use crate::publish::PublishDestination;

    let mut locales: Vec<&str> = crate::i18n::OFFERED.to_vec();
    assert_eq!(locales.len(), 26, "expected 26 offered languages");
    locales.push("en");

    let mut failures = Vec::new();
    let check_buttons_in_screen = |tag: &str,
                                   screen: Rect,
                                   widgets: &[crate::test_harness::WidgetNode],
                                   failures: &mut Vec<String>| {
        for w in widgets {
            if w.role != egui::Role::Button || !w.bounds.is_positive() {
                continue;
            }
            // Only check top-level/footer-like buttons that appear on screen vertically.
            if w.bounds.max.y > screen.max.y + 40.0 || w.bounds.min.y < screen.min.y - 40.0 {
                continue;
            }
            if w.bounds.min.x < screen.min.x - 2.0 || w.bounds.max.x > screen.max.x + 2.0 {
                failures.push(format!(
                    "{tag}: button {:?} ({:?}) outside screen x {screen:?}",
                    w.label, w.bounds
                ));
            }
        }
    };

    // Full 26-language sweep at 1366x768 and 640x360 over THEIRS' new windows and panels.
    for locale in locales {
        let is_rtl = matches!(locale, "ar" | "ur");
        for size in [(1366.0_f32, 768.0_f32), (640.0_f32, 360.0_f32)] {
            let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size.0, size.1));
            // 1. Player window (every category and preview pane)
            for cat in PlayerCategory::ALL {
                let mut h = TestHarness::new_with_size(make_sample_course_with_media(), size);
                h.ctx.enable_accesskit();
                coursecraft_render::install_fonts(&h.ctx);
                let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
                h.editor.set_language(locale);
                h.editor.ui.show_welcome = false;
                h.editor.ui.has_loaded_course = true;
                h.editor.open_player_window_at(cat, false);
                if let Some(win) = h.editor.player_window.as_mut() {
                    win.pane = PreviewPane::Slide;
                }
                h.idle_frame();
                let (texts, widgets) = render_with_texts(&mut h, locale);
                let tag = format!(
                    "{locale}-{}x{}/player:{cat:?}",
                    size.0 as u32, size.1 as u32
                );
                if size.0 >= 1000.0 {
                    check_buttons_in_screen(&tag, screen, &widgets, &mut failures);
                    if is_rtl
                        && let Some(ok) = widgets.iter().find(|w| {
                            w.role == egui::Role::Button
                                && w.label.as_deref()
                                    == Some(crate::i18n::strip_rlm(crate::tl!("OK")).as_str())
                        })
                        && ok.bounds.center().x > screen.center().x
                    {
                        failures.push(format!(
                            "{tag}: RTL OK button {:?} not on left half",
                            ok.bounds
                        ));
                    }
                } else {
                    for w in &widgets {
                        if w.role == egui::Role::Button
                            && matches!(w.label.as_deref(), Some(l) if l == crate::tl!("OK") || l == crate::tl!("Cancel"))
                            && (w.bounds.min.x < screen.min.x - 1.5
                                || w.bounds.max.x > screen.max.x + 1.5
                                || w.bounds.max.y > screen.max.y + 1.5)
                        {
                            failures.push(format!(
                                "{tag}: footer {:?} {:?} outside {screen:?}",
                                w.label, w.bounds
                            ));
                        }
                    }
                }
                let _ = texts;
            }
            // Preview panes on Player window
            if size.0 >= 1000.0 {
                let mut h = TestHarness::new_with_size(make_sample_course_with_media(), size);
                h.ctx.enable_accesskit();
                coursecraft_render::install_fonts(&h.ctx);
                let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
                h.editor.set_language(locale);
                h.editor.ui.show_welcome = false;
                h.editor.ui.has_loaded_course = true;
                h.editor
                    .open_player_window_at(PlayerCategory::Features, false);
                for pane in [
                    PreviewPane::Slide,
                    PreviewPane::Drawer(coursecraft_render::DrawerTab::Menu),
                    PreviewPane::Captions,
                    PreviewPane::StartScreen,
                ] {
                    if let Some(win) = h.editor.player_window.as_mut() {
                        win.pane = pane;
                    }
                    h.idle_frame();
                    let (_, widgets) = render_with_texts(&mut h, locale);
                    check_buttons_in_screen(
                        &format!("{locale}-1366/player-pane:{pane:?}"),
                        screen,
                        &widgets,
                        &mut failures,
                    );
                }
            }
            // 2. Publish (every category)
            for dest in PublishDestination::ALL {
                let mut h = TestHarness::new_with_size(make_sample_course_with_media(), size);
                h.ctx.enable_accesskit();
                coursecraft_render::install_fonts(&h.ctx);
                let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
                h.editor.set_language(locale);
                h.editor.ui.show_welcome = false;
                h.editor.ui.has_loaded_course = true;
                h.editor.open_publish_dialog();
                h.editor.ui.publish.destination = dest;
                h.idle_frame();
                let (_, widgets) = render_with_texts(&mut h, locale);
                let tag = format!(
                    "{locale}-{}x{}/publish:{dest:?}",
                    size.0 as u32, size.1 as u32
                );
                if size.0 >= 1000.0 {
                    check_buttons_in_screen(&tag, screen, &widgets, &mut failures);
                } else {
                    for w in &widgets {
                        if w.role == egui::Role::Button
                            && matches!(w.label.as_deref(), Some(l) if l == crate::tl!("Cancel") || l == crate::tl!("Publish"))
                            && (w.bounds.min.x < screen.min.x - 1.5
                                || w.bounds.max.x > screen.max.x + 1.5
                                || w.bounds.max.y > screen.max.y + 1.5)
                        {
                            failures.push(format!(
                                "{tag}: footer {:?} {:?} outside {screen:?}",
                                w.label, w.bounds
                            ));
                        }
                    }
                }
            }
            // 3. Course Info (every tab) & Hyperlink dialog
            for tab in CourseSettingsTab::ALL {
                let mut h = TestHarness::new_with_size(make_sample_course_with_media(), size);
                h.ctx.enable_accesskit();
                coursecraft_render::install_fonts(&h.ctx);
                let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
                h.editor.set_language(locale);
                h.editor.ui.show_welcome = false;
                h.editor.ui.has_loaded_course = true;
                h.editor.open_course_info(tab);
                h.idle_frame();
                let (_, widgets) = render_with_texts(&mut h, locale);
                let tag = format!(
                    "{locale}-{}x{}/course-info:{tab:?}",
                    size.0 as u32, size.1 as u32
                );
                if size.0 >= 1000.0 {
                    check_buttons_in_screen(&tag, screen, &widgets, &mut failures);
                }
            }
            // 4. Hyperlink dialog, Design tab, Course Map (with/without lines), Folded timeline, States tab, Start page
            if size.0 >= 1000.0 {
                // Hyperlink dialog
                let mut h = TestHarness::new_with_size(make_sample_course_with_media(), size);
                h.ctx.enable_accesskit();
                coursecraft_render::install_fonts(&h.ctx);
                let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
                h.editor.set_language(locale);
                h.editor.ui.show_welcome = false;
                h.editor.ui.has_loaded_course = true;
                h.editor.selection.object = Some("obj_text".to_owned());
                crate::ribbon::text_link::open(&mut h.editor);
                h.idle_frame();
                let (_, widgets) = render_with_texts(&mut h, locale);
                check_buttons_in_screen(
                    &format!("{locale}/hyperlink"),
                    screen,
                    &widgets,
                    &mut failures,
                );

                // Design tab, Course Map (lines on & off), Folded timeline, States tab
                let mut h = new_docked_harness(size, locale);
                h.editor.ui.ribbon.tab = "design";
                h.idle_frame();
                let (texts, widgets) = render_with_texts(&mut h, locale);
                let ribbon_rect = h.editor.ui.ribbon.rect;
                for issue in check_frame_texts(
                    &texts,
                    &widgets,
                    screen,
                    ribbon_rect,
                    size.1 - 24.0,
                    None,
                    true,
                ) {
                    if issue.kind == "clip-x" || issue.kind == "overlap" {
                        failures.push(format!("{locale}/design [{}] {}", issue.kind, issue.detail));
                    }
                }
                for lines in [true, false] {
                    h.editor.ui.story_view = true;
                    h.editor.ui.prefs.flow_arrows = lines;
                    h.idle_frame();
                    let (_, widgets) = render_with_texts(&mut h, locale);
                    check_buttons_in_screen(
                        &format!("{locale}/course-map:{lines}"),
                        screen,
                        &widgets,
                        &mut failures,
                    );
                }
                h.editor.ui.story_view = false;
                crate::dock::set_edge_collapsed(
                    &mut h.editor,
                    crate::dock::CollapseEdge::Bottom,
                    true,
                );
                h.idle_frame();
                let (_, widgets) = render_with_texts(&mut h, locale);
                check_buttons_in_screen(
                    &format!("{locale}/folded-timeline"),
                    screen,
                    &widgets,
                    &mut failures,
                );
                crate::dock::set_edge_collapsed(
                    &mut h.editor,
                    crate::dock::CollapseEdge::Bottom,
                    false,
                );
                crate::dock::reveal(&mut h.editor, Panel::States);
                h.idle_frame();
                let (_, widgets) = render_with_texts(&mut h, locale);
                check_buttons_in_screen(
                    &format!("{locale}/states-tab"),
                    screen,
                    &widgets,
                    &mut failures,
                );

                // Start page
                let mut hw = TestHarness::new_with_size(make_sample_course_with_media(), size);
                hw.ctx.enable_accesskit();
                coursecraft_render::install_fonts(&hw.ctx);
                let _ = coursecraft_render::install_ui_locale_font(&hw.ctx, locale);
                hw.editor.set_language(locale);
                hw.editor.ui.show_welcome = true;
                hw.idle_frame();
                let (_, widgets) = render_with_texts(&mut hw, locale);
                check_buttons_in_screen(
                    &format!("{locale}/start-page"),
                    screen,
                    &widgets,
                    &mut failures,
                );

                // Standalone popups/menus: New Slide, Table grid, palettes (fill/outline/button fill/border), colour picker, object menu
                let popup_rect = Rect::from_min_size(pos2(20.0, 20.0), egui::vec2(520.0, 520.0));
                let run_popup = |name: &str,
                                 draw: &mut dyn FnMut(&mut crate::Editor, &mut egui::Ui),
                                 failures: &mut Vec<String>| {
                    let mut hp = TestHarness::new_with_size(make_sample_course_with_media(), size);
                    hp.ctx.enable_accesskit();
                    coursecraft_render::install_fonts(&hp.ctx);
                    let _ = coursecraft_render::install_ui_locale_font(&hp.ctx, locale);
                    hp.editor.set_language(locale);
                    hp.editor.selection.object = Some("obj_rect".to_owned());
                    craft_ui::direction::apply(&hp.ctx, crate::i18n::direction());
                    let raw = hp.next_raw_input(Vec::new());
                    let out = hp.ctx.run_ui(raw, |ui| {
                        egui::Area::new(egui::Id::unique(("g2_popup", name, locale)))
                            .fixed_pos(popup_rect.min)
                            .show(ui.ctx(), |ui| {
                                ui.set_max_width(popup_rect.width());
                                draw(&mut hp.editor, ui);
                            });
                    });
                    let mut ptexts = Vec::new();
                    collect_texts(&out.shapes, &mut ptexts);
                    let pwidgets = crate::test_harness::extract_widget_nodes(
                        out.platform_output.accesskit_update.as_ref(),
                    );
                    out.drop_without_applying_deltas();
                    check_buttons_in_screen(
                        &format!("{locale}/popup:{name}"),
                        screen,
                        &pwidgets,
                        failures,
                    );
                    for t in &ptexts {
                        if t.rect.min.x < screen.min.x - 1.5 || t.rect.max.x > screen.max.x + 1.5 {
                            failures.push(format!(
                                "{locale}/popup:{name}: text {:?} clipped at {:?}",
                                t.text, t.rect
                            ));
                        }
                    }
                };
                run_popup(
                    "new-slide",
                    &mut |e, ui| crate::new_slide_menu::show(e, ui),
                    &mut failures,
                );
                run_popup(
                    "table-grid",
                    &mut |e, ui| crate::ribbon::table_grid::show(e, ui),
                    &mut failures,
                );
                run_popup(
                    "palette-fill",
                    &mut |_, ui| {
                        let _ = crate::ribbon::style_menus::palette(ui, "fill", "#2F6FEB");
                    },
                    &mut failures,
                );
                run_popup(
                    "palette-outline",
                    &mut |_, ui| {
                        let _ = crate::ribbon::style_menus::palette(ui, "outline", "#1F2937");
                    },
                    &mut failures,
                );
                run_popup(
                    "palette-button-border",
                    &mut |e, ui| crate::button_border::border_menu(e, ui),
                    &mut failures,
                );
                run_popup(
                    "colour-picker",
                    &mut |_, ui| {
                        let mut hex = "#2F6FEB".to_owned();
                        let mut pending = false;
                        let _ = crate::properties::color_picker_body(
                            ui,
                            &mut hex,
                            Some(egui::Color32::from_rgb(0x2F, 0x6F, 0xEB)),
                            egui::Id::unique("g2_picker"),
                            "g2_picker",
                            &mut pending,
                        );
                    },
                    &mut failures,
                );
                run_popup(
                    "object-menu",
                    &mut |e, ui| crate::menu::show_object_row_menu(e, ui),
                    &mut failures,
                );
            }
        }
    }
    crate::i18n::set_current(crate::i18n::Lang::EN);
    assert!(
        failures.is_empty(),
        "m111_g2_new_windows_26_language_sweep found {} issue(s):\n{}",
        failures.len(),
        failures
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
#[ignore = "renders g2 1440x900 review PNGs to target/m111/g2-pictures/"]
fn m111_g2_render_pictures() {
    use coursecraft_render::ThemeMode;
    use coursecraft_render::offscreen::{encode_png, render_ui};

    let out_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/g2-pictures");
    std::fs::create_dir_all(&out_dir).expect("create g2-pictures dir");

    let save = |name: &str, locale: &str, theme: ThemeMode, editor: &mut crate::Editor| {
        editor.set_language(locale);
        let img = render_ui(
            1440,
            900,
            1.0,
            |ctx| {
                coursecraft_render::install_fonts(ctx);
                coursecraft_render::apply_style(ctx, theme);
                let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                craft_ui::direction::apply(ctx, crate::i18n::direction());
            },
            |ctx| {
                let mut root = egui::Ui::new(
                    ctx.clone(),
                    egui::Id::unique(("m111_g2_pic", name)),
                    egui::UiBuilder::new()
                        .max_rect(Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1440.0, 900.0),
                        ))
                        .layer_id(egui::LayerId::background()),
                );
                let _ = editor.show(&mut root);
            },
        )
        .expect("render g2 screenshot");
        let path = out_dir.join(format!("{name}.png"));
        std::fs::write(&path, encode_png(&img).expect("encode png")).expect("write g2 png");
    };

    let make_editor = |locale: &str| {
        let mut h = TestHarness::new_with_size(make_sample_course_with_media(), (1440.0, 900.0));
        h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
            ribbon: true,
            docked: true,
            ..crate::dock::LayoutPrefs::default()
        });
        h.editor.ui.show_welcome = false;
        h.editor.ui.has_loaded_course = true;
        h.editor.selection.object = Some("obj_rect".to_owned());
        h.editor.set_language(locale);
        let sid = h.editor.selection.slide.clone();
        let _ = h.editor.run(
            "layer.add",
            serde_json::json!({ "slide": sid, "name": "Details" }),
        );
        let _ = h.editor.run(
            "variable.add",
            serde_json::json!({ "name": "Score", "value": 0 }),
        );
        if let Some(slide) = h.editor.session.course.slide_mut(&sid) {
            slide.triggers.push(coursecraft_course::Trigger {
                action: coursecraft_course::Action::ShowLayer {
                    layer: "Details".into(),
                    others: None,
                },
                when: coursecraft_course::Event::Click {
                    object: "obj_rect".into(),
                },
                condition: Some(coursecraft_course::Condition::Compare {
                    variable: "Score".into(),
                    op: coursecraft_course::CmpOp::Ge,
                    value: coursecraft_course::ValueSource::Constant(
                        coursecraft_course::Value::Number(10.0),
                    ),
                }),
                disabled: false,
            });
        }
        h.editor
    };

    // Main window with selected object and Triggers open in en, hi, kn, de, ta, ar, ur, ja (light + dark where it differs)
    for locale in ["en", "hi", "kn", "de", "ta", "ar", "ur", "ja"] {
        let mut e = make_editor(locale);
        crate::dock::reveal(&mut e, Panel::Triggers);
        save(
            &format!("main-{locale}-light"),
            locale,
            ThemeMode::Light,
            &mut e,
        );
        if matches!(locale, "en" | "hi" | "ar") {
            save(
                &format!("main-{locale}-dark"),
                locale,
                ThemeMode::Dark,
                &mut e,
            );
        }
    }

    // Player, Publish, trigger dialog, Course Map, start page in en, hi, de, ar
    for locale in ["en", "hi", "de", "ar"] {
        let mut e = make_editor(locale);
        e.open_player_window();
        save(
            &format!("player-{locale}"),
            locale,
            ThemeMode::Light,
            &mut e,
        );

        let mut e = make_editor(locale);
        e.open_publish_dialog();
        save(
            &format!("publish-{locale}"),
            locale,
            ThemeMode::Light,
            &mut e,
        );

        let mut e = make_editor(locale);
        let _ = crate::snapshot::open_window(&mut e, "trigger-editor");
        save(
            &format!("trigger-dialog-{locale}"),
            locale,
            ThemeMode::Light,
            &mut e,
        );

        let mut e = make_editor(locale);
        e.ui.story_view = true;
        save(
            &format!("course-map-{locale}"),
            locale,
            ThemeMode::Light,
            &mut e,
        );

        let mut e = make_editor(locale);
        e.ui.show_welcome = true;
        save(
            &format!("start-page-{locale}"),
            locale,
            ThemeMode::Light,
            &mut e,
        );

        // New Slide menu and object right-click menu
        let save_popup = |fname: &str, draw: &mut dyn FnMut(&mut crate::Editor, &mut egui::Ui)| {
            let mut e = make_editor(locale);
            let img = render_ui(
                1440,
                900,
                1.0,
                |ctx| {
                    coursecraft_render::install_fonts(ctx);
                    coursecraft_render::apply_style(ctx, ThemeMode::Light);
                    let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                    craft_ui::direction::apply(ctx, crate::i18n::direction());
                },
                |ctx| {
                    let mut root = egui::Ui::new(
                        ctx.clone(),
                        egui::Id::unique(("m111_g2_popup_pic", fname)),
                        egui::UiBuilder::new()
                            .max_rect(Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(1440.0, 900.0),
                            ))
                            .layer_id(egui::LayerId::background()),
                    );
                    let _ = e.show(&mut root);
                    let pos = if crate::i18n::is_rtl() {
                        pos2(980.0, 110.0)
                    } else {
                        pos2(140.0, 110.0)
                    };
                    egui::Area::new(egui::Id::unique(("m111_g2_area", fname)))
                        .fixed_pos(pos)
                        .order(egui::Order::Foreground)
                        .show(ctx, |ui| {
                            egui::Frame::menu(&ctx.global_style()).show(ui, |ui| {
                                draw(&mut e, ui);
                            });
                        });
                },
            )
            .expect("render g2 popup png");
            std::fs::write(
                out_dir.join(format!("{fname}.png")),
                encode_png(&img).expect("encode png"),
            )
            .expect("write popup png");
        };
        save_popup(&format!("new-slide-menu-{locale}"), &mut |e, ui| {
            crate::new_slide_menu::show(e, ui)
        });
        save_popup(&format!("object-menu-{locale}"), &mut |e, ui| {
            crate::menu::show_object_row_menu(e, ui)
        });
    }
    crate::i18n::set_current(crate::i18n::Lang::EN);
}
