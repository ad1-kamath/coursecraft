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

const SWEEP_LOCALES: &[&str] = &["de", "ru", "ta", "kn", "ja"];
const SWEEP_SIZES: &[(f32, f32)] = &[(1440.0, 900.0), (1280.0, 720.0)];

#[derive(Debug, Clone)]
struct PaintedText {
    text: String,
    rect: Rect,
    clip_rect: Rect,
    visible_rect: Rect,
    elided: bool,
    layer_id: egui::LayerId,
}

fn collect_texts(shapes: &[ClippedShape], out: &mut Vec<PaintedText>) {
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

fn collect_modal_texts(shapes: &[ClippedShape], screen: Rect, out: &mut Vec<PaintedText>) {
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
fn render_with_texts(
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

fn make_sample_course() -> coursecraft_course::Course {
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

fn new_docked_harness(size: (f32, f32), locale: &str) -> TestHarness {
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
struct LayoutIssue {
    kind: &'static str,
    detail: String,
}

fn check_frame_texts(
    texts: &[PaintedText],
    widgets: &[crate::test_harness::WidgetNode],
    screen: Rect,
    ribbon_rect: Rect,
    status_top: f32,
    skip_canvas: Option<Rect>,
    include_vertical_chrome: bool,
) -> Vec<LayoutIssue> {
    let mut issues = Vec::new();
    let tol = 3.0_f32;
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
        if include_vertical_chrome {
            let in_ribbon =
                ribbon_rect.is_positive() && t.rect.center().y <= ribbon_rect.max.y + 1.0;
            let in_status = t.rect.center().y >= status_top - 1.0;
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
        if let Some(dim_rect) = h.editor.ui.layers.dim_rect
            && let Some(panel_rect) = h.editor.ui.layers.panel_rect
        {
            assert!(
                dim_rect.max.x <= panel_rect.max.x + 1.0
                    && dim_rect.max.y <= panel_rect.max.y + 1.0,
                "{locale}: Slide Layers Dim rect {dim_rect:?} clipped by panel {panel_rect:?}"
            );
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
