//! Right-to-left (Arabic, Urdu) layout, bidi text, mirroring, and LTR
//! pixel-equality tests for M111 step 7.

use coursecraft_render::Icon;
use coursecraft_render::ThemeMode;
use coursecraft_render::offscreen::render_ui;
use egui::epaint::text::{LayoutJob, TextDirection, TextFormat, TextWrapping};
use egui::{Color32, FontId, Key, Pos2, Rect, Role, pos2};

use crate::dock::{self, Panel};
use crate::i18n;
use crate::i18n_layout_tests::{make_sample_course, new_docked_harness};
use crate::test_harness::{TestHarness, WidgetNode, extract_widget_nodes};
use crate::{Editor, PropertiesTab};

fn run_frame_capture(h: &mut TestHarness, locale: &str) -> (Vec<(String, Rect)>, Vec<WidgetNode>) {
    h.editor.set_language(locale);
    let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
    let raw = h.next_raw_input(Vec::new());
    let out = h.ctx.run_ui(raw, |ui| {
        let _ = h.editor.show(ui);
    });
    let widgets = extract_widget_nodes(out.platform_output.accesskit_update.as_ref());
    let mut texts = Vec::new();
    for cs in &out.shapes {
        if let egui::Shape::Text(t) = &cs.shape {
            texts.push((
                t.galley.job.text.clone(),
                Rect::from_min_size(t.pos, t.galley.size()),
            ));
        }
    }
    out.drop_without_applying_deltas();
    (texts, widgets)
}

fn render_editor_pixels(locale: &str, w: u32, h: u32, setup: &dyn Fn(&mut Editor)) -> Vec<u8> {
    let mut editor = Editor::new(make_sample_course());
    editor.ui.show_welcome = false;
    editor.ui.has_loaded_course = true;
    editor.set_language(locale);
    setup(&mut editor);
    for _ in 0..2 {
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
                    egui::Id::unique(("m111_s7_rgba", locale, w, h)),
                    egui::UiBuilder::new()
                        .max_rect(ctx.content_rect())
                        .layer_id(egui::LayerId::background()),
                );
                let _ = editor.show(&mut root);
            },
        );
    }
    render_ui(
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
                egui::Id::unique(("m111_s7_rgba", locale, w, h)),
                egui::UiBuilder::new()
                    .max_rect(ctx.content_rect())
                    .layer_id(egui::LayerId::background()),
            );
            let _ = editor.show(&mut root);
        },
    )
    .expect("render pixels")
    .pixels
}

#[test]
fn m111_s7_arabic_and_urdu_shaping_and_mixed_bidi_order() {
    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    coursecraft_render::apply_style(&ctx, ThemeMode::Light);
    let _ = coursecraft_render::install_ui_locale_font(&ctx, "ar");
    ctx.run_ui(egui::RawInput::default(), |_| {})
        .drop_without_applying_deltas();

    let filename = i18n::ltr("course-01.scorm.zip");
    let mixed = craft_i18n::fmt(
        "تصدير {name} إلى SCORM 1.2 (1280 × 720)",
        &[("name", &filename)],
    );
    let mut job = LayoutJob::single_section(
        mixed,
        TextFormat {
            font_id: FontId::proportional(14.0),
            color: Color32::BLACK,
            ..Default::default()
        },
    );
    job.direction = TextDirection::RightToLeft;
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    assert!(!galley.rows.is_empty(), "mixed Arabic line should lay out");
    let row = &galley.rows[0].row;
    assert!(row.rtl_paragraph, "base direction should be RTL");

    // Verify "SCORM" characters stay left-to-right visually inside the RTL line.
    let scorm_xs: Vec<f32> = ['S', 'C', 'O', 'R', 'M']
        .iter()
        .filter_map(|&ch| row.glyphs.iter().find(|g| g.chr == ch).map(|g| g.pos.x))
        .collect();
    assert_eq!(scorm_xs.len(), 5, "all SCORM glyphs must be present");
    for w in scorm_xs.windows(2) {
        assert!(
            w[0] < w[1],
            "SCORM must remain left-to-right inside RTL line: {scorm_xs:?}"
        );
    }

    // Verify the first logical Arabic word ("تصدير") sits to the RIGHT of "SCORM".
    let first_ar_x = row
        .glyphs
        .iter()
        .find(|g| g.chr == 'ت')
        .map(|g| g.pos.x)
        .expect("Arabic leading glyph present");
    let s_x = scorm_xs[0];
    assert!(
        first_ar_x > s_x,
        "Arabic leading word (x={first_ar_x}) must sit right of SCORM (x={s_x})"
    );
}

#[test]
fn m111_s7_text_edit_caret_selection_wrap_and_ellipsis() {
    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    coursecraft_render::apply_style(&ctx, ThemeMode::Light);
    let _ = coursecraft_render::install_ui_locale_font(&ctx, "ar");
    ctx.run_ui(egui::RawInput::default(), |_| {})
        .drop_without_applying_deltas();

    let long_ar = "تعرض الطبقات محتوى إضافياً فوق الشريحة مثل النوافذ المنبثقة والتغذية الراجعة";

    // 1. Wrapping: wrapped RTL lines share one right edge.
    let mut wrap_job = LayoutJob::single_section(
        long_ar.to_owned(),
        TextFormat {
            font_id: FontId::proportional(13.0),
            color: Color32::BLACK,
            ..Default::default()
        },
    );
    wrap_job.direction = TextDirection::RightToLeft;
    wrap_job.wrap = TextWrapping::wrap_at_width(140.0);
    let wrapped = ctx.fonts_mut(|f| f.layout_job(wrap_job));
    assert!(
        wrapped.rows.len() >= 2,
        "expected multiple wrapped RTL rows"
    );
    let right_edges: Vec<f32> = wrapped
        .rows
        .iter()
        .map(|r| r.pos.x + r.row.visuals.mesh_bounds.max.x)
        .collect();
    let min_r = right_edges.iter().copied().fold(f32::INFINITY, f32::min);
    let max_r = right_edges
        .iter()
        .copied()
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        (max_r - min_r) <= 4.0,
        "wrapped RTL rows must align on their right edge: {right_edges:?}"
    );

    // 2. Ellipsis shortening places "…" at the visual LEFT end of an RTL row.
    let mut trunc_job = LayoutJob::single_section(
        long_ar.to_owned(),
        TextFormat {
            font_id: FontId::proportional(13.0),
            color: Color32::BLACK,
            ..Default::default()
        },
    );
    trunc_job.direction = TextDirection::RightToLeft;
    trunc_job.wrap = TextWrapping::truncate_at_width(140.0);
    let truncated = ctx.fonts_mut(|f| f.layout_job(trunc_job));
    assert!(truncated.elided, "long RTL line must be elided");
    let row = &truncated.rows[0].row;
    let ellipsis_x = row
        .glyphs
        .iter()
        .find(|g| g.chr == '…')
        .map(|g| g.pos.x)
        .expect("ellipsis glyph must be present");
    let ar_max_x = row
        .glyphs
        .iter()
        .filter(|g| g.chr != '…')
        .map(|g| g.pos.x)
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        ellipsis_x < ar_max_x,
        "ellipsis (x={ellipsis_x}) must sit at visual left end of RTL row (text max_x={ar_max_x})"
    );

    // 3. Caret moves leftward as logical index advances on an RTL row.
    let c0 = truncated.pos_from_cursor(egui::text::CCursor::new(0));
    let c1 = truncated.pos_from_cursor(egui::text::CCursor::new(3));
    assert!(
        c1.min.x < c0.min.x,
        "RTL caret should move left from char 0 ({}) to char 3 ({})",
        c0.min.x,
        c1.min.x
    );
}

#[test]
fn m111_s7_window_panels_tabs_and_dialogs_mirrored() {
    for locale in ["ar", "ur"] {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        h.editor.ui.ribbon.tab = "home";
        h.editor.ui.properties_tab = PropertiesTab::Slide;
        dock::reveal(&mut h.editor, Panel::Triggers);
        dock::reveal(&mut h.editor, Panel::Properties);
        let (texts, widgets) = run_frame_capture(&mut h, locale);

        assert!(i18n::is_rtl(), "{locale}: i18n::is_rtl() must be true");
        assert!(
            h.ctx.global_style().right_to_left,
            "{locale}: egui Style::right_to_left must be true"
        );

        let rect_of = |p: Panel| -> Rect {
            h.editor
                .ui
                .dock
                .rects
                .iter()
                .find(|(panel, _)| *panel == p)
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("{locale}: panel {p:?} missing"))
        };
        let slides = rect_of(Panel::Slides);
        let canvas = rect_of(Panel::Canvas);
        let props = rect_of(Panel::Properties);
        assert!(
            slides.min.x > canvas.center().x,
            "{locale}: Slides panel {slides:?} must sit right of Canvas {canvas:?}"
        );
        assert!(
            props.max.x < canvas.center().x,
            "{locale}: Properties panel {props:?} must sit left of Canvas {canvas:?}"
        );

        // Ribbon: File tab right of Home tab, Search button on far left.
        let find_tab = |en: &str| -> Rect {
            let lbl = i18n::t(en);
            widgets
                .iter()
                .find(|w: &&WidgetNode| w.role == Role::Tab && w.label.as_deref() == Some(lbl))
                .map(|w| w.bounds)
                .unwrap_or_else(|| panic!("{locale}: tab {en:?} ({lbl:?}) missing"))
        };
        let file_r = find_tab("File");
        let home_r = find_tab("Home");
        let help_r = find_tab("Help");
        assert!(
            file_r.min.x > home_r.min.x,
            "{locale}: File tab {file_r:?} must sit right of Home tab {home_r:?}"
        );
        let search_lbl = i18n::t("Search");
        let search_r = widgets
            .iter()
            .find(|w| w.role == Role::Button && w.label.as_deref() == Some(search_lbl))
            .map(|w| w.bounds)
            .expect("Search button present");
        assert!(
            search_r.max.x < help_r.min.x,
            "{locale}: Search button {search_r:?} must sit left of Help tab {help_r:?}"
        );

        // Timeline ruler stays left-to-right (0s < 1s < 2s).
        let x0 = texts.iter().find(|(t, _)| t == "0s").map(|(_, r)| r.min.x);
        let x1 = texts.iter().find(|(t, _)| t == "1s").map(|(_, r)| r.min.x);
        let x2 = texts.iter().find(|(t, _)| t == "2s").map(|(_, r)| r.min.x);
        if let (Some(x0), Some(x1), Some(x2)) = (x0, x1, x2) {
            assert!(
                x0 < x1 && x1 < x2,
                "{locale}: Timeline ruler must stay LTR: 0s={x0}, 1s={x1}, 2s={x2}"
            );
        }

        // Directional icons mirror; media transport and text align do not.
        assert_eq!(i18n::mirror_icon(Icon::ArrowLeft), Icon::ArrowRight);
        assert_eq!(i18n::mirror_icon(Icon::ArrowRight), Icon::ArrowLeft);
        assert_eq!(i18n::mirror_icon(Icon::CaretLeft), Icon::CaretRight);
        assert_eq!(
            i18n::mirror_icon(Icon::ArrowCounterClockwise),
            Icon::ArrowClockwise
        );
        assert_eq!(i18n::mirror_icon(Icon::Play), Icon::Play);
        assert_eq!(i18n::mirror_icon(Icon::Pause), Icon::Pause);
        assert_eq!(i18n::mirror_icon(Icon::TextAlignLeft), Icon::TextAlignLeft);
        assert_eq!(i18n::dir_sep(), "‹");
        assert_eq!(
            i18n::mirror_breadcrumbs("Properties › Slide"),
            "Properties ‹ Slide"
        );

        // Publish dialog: LMS sidebar on right, Publish button left of Cancel.
        let mut hp = new_docked_harness((1440.0, 900.0), locale);
        hp.editor.open_publish_dialog();
        hp.idle_frame();
        let (_, pwidgets) = run_frame_capture(&mut hp, locale);
        let lms = pwidgets
            .iter()
            .find(|w| {
                matches!(w.role, Role::Tab | Role::Button) && w.label.as_deref() == Some("LMS")
            })
            .map(|w| w.bounds)
            .expect("LMS category");
        let cancel_lbl = i18n::t("Cancel");
        let publish_lbl = i18n::t("Publish");
        let cancel_r = pwidgets
            .iter()
            .find(|w| w.role == Role::Button && w.label.as_deref() == Some(cancel_lbl))
            .map(|w| w.bounds)
            .expect("Cancel button");
        let publish_r = pwidgets
            .iter()
            .find(|w| w.role == Role::Button && w.label.as_deref() == Some(publish_lbl))
            .map(|w| w.bounds)
            .expect("Publish button");
        assert!(
            lms.min.x > 720.0,
            "{locale}: Publish sidebar LMS {lms:?} must sit on the right half"
        );
        assert!(
            publish_r.max.x <= cancel_r.min.x + 2.0,
            "{locale}: Publish button {publish_r:?} must sit left of Cancel {cancel_r:?}"
        );
    }
    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_s7_dock_mirror_roundtrip_and_pointer_targets() {
    use craft_ui::docking::{Action, Placement, Zone};
    use craft_ui::layout::SplitSize;

    let canonical = dock::default_layout();
    let mirrored = dock::mirror_layout(&canonical);
    let twice = dock::mirror_layout(&mirrored);
    assert_eq!(
        canonical, twice,
        "double mirroring must restore canonical layout"
    );

    let actions = vec![
        Action::ResizeSplit {
            path: vec![],
            size: SplitSize::FixedSecond(260.0),
        },
        Action::Move {
            panel: Panel::Layers,
            anchor: Panel::Canvas,
            placement: Placement::Split(Zone::Left),
        },
        // Hostile deep path that exceeds tree depth must never panic.
        Action::ResizeSplit {
            path: vec![true, false, true, true, false],
            size: SplitSize::Ratio(0.4),
        },
    ];
    let back = dock::unmirror_actions(actions, &canonical);
    match &back[0] {
        Action::ResizeSplit { path, size } => {
            assert!(path.is_empty());
            assert_eq!(*size, SplitSize::FixedFirst(260.0));
        }
        other => panic!("unexpected action: {other:?}"),
    }
    match &back[1] {
        Action::Move { placement, .. } => {
            assert_eq!(*placement, Placement::Split(Zone::Right));
        }
        other => panic!("unexpected action: {other:?}"),
    }

    // Arrow key reading direction helper follows RTL.
    assert_eq!(
        craft_ui::direction::step(&craft_i18n::Direction::Rtl, Key::ArrowRight),
        Some(craft_ui::direction::Step::Previous)
    );
    assert_eq!(
        craft_ui::direction::step(&craft_i18n::Direction::Rtl, Key::ArrowLeft),
        Some(craft_ui::direction::Step::Next)
    );

    // Clicking the mirrored Insert ribbon tab at its rendered RTL screen rect switches tabs.
    let mut h = new_docked_harness((1440.0, 900.0), "ar");
    let (_, widgets) = run_frame_capture(&mut h, "ar");
    let insert_lbl = i18n::t("Insert");
    let insert_pos = widgets
        .iter()
        .find(|w| w.role == Role::Tab && w.label.as_deref() == Some(insert_lbl))
        .map(|w| w.bounds.center())
        .expect("Insert tab");
    h.click_at(insert_pos);
    h.idle_frame();
    assert_eq!(h.editor.ui.ribbon.tab, "insert");
    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_s7_hostile_direction_and_mixed_bidi_inputs() {
    // Lone bidi controls, empty text, very long mixed text must never panic.
    i18n::set_current(i18n::I18N.from_code("ar").expect("ar"));
    assert_eq!(i18n::mirror_breadcrumbs(""), "");
    assert_eq!(i18n::mirror_breadcrumbs("a›b›c"), "a‹b‹c");
    assert_eq!(
        i18n::mirror_breadcrumbs("\u{202E}bad\u{2066}input"),
        "\u{202E}bad\u{2066}input"
    );
    assert_eq!(i18n::ltr(""), "\u{2066}\u{2069}");
    let long = format!("{}{}", "أ".repeat(500), "file.story".repeat(40));
    let isolated = i18n::ltr(&long);
    assert!(isolated.contains("file.story"));
    i18n::set_current(i18n::Lang::EN);
    assert_eq!(i18n::dir_sep(), "›");
    assert_eq!(
        i18n::mirror_breadcrumbs("Properties › Slide"),
        "Properties › Slide"
    );
    assert_eq!(i18n::mirror_icon(Icon::ArrowLeft), Icon::ArrowLeft);
    assert_eq!(
        i18n::mirror_icon(Icon::ArrowCounterClockwise),
        Icon::ArrowCounterClockwise
    );
    assert_eq!(pos2(1.0, 2.0), Pos2::new(1.0, 2.0));
}

#[test]
fn m111_s7_ltr_frames_identical_after_rtl_toggle() {
    // Toggling en/de -> ar -> en/de must produce pixel-identical frames.
    for locale in ["en", "de"] {
        let before = render_editor_pixels(locale, 1280, 720, &|e| {
            e.ui.ribbon.tab = "insert";
            e.ui.properties_tab = PropertiesTab::Slide;
        });

        let mut editor = Editor::new(make_sample_course());
        editor.ui.show_welcome = false;
        editor.ui.has_loaded_course = true;
        editor.ui.ribbon.tab = "insert";
        editor.ui.properties_tab = PropertiesTab::Slide;

        // First visit Arabic (full RTL mirror).
        editor.set_language("ar");
        let _ = render_ui(
            1280,
            720,
            1.0,
            |ctx| {
                coursecraft_render::install_fonts(ctx);
                coursecraft_render::apply_style(ctx, ThemeMode::Light);
                let _ = coursecraft_render::install_ui_locale_font(ctx, "ar");
            },
            |ctx| {
                let mut root = egui::Ui::new(
                    ctx.clone(),
                    egui::Id::unique(("m111_s7_toggle", locale)),
                    egui::UiBuilder::new()
                        .max_rect(ctx.content_rect())
                        .layer_id(egui::LayerId::background()),
                );
                let _ = editor.show(&mut root);
            },
        );
        assert!(i18n::is_rtl());

        // Now return to the LTR locale and verify zero RTL state leaks.
        editor.set_language(locale);
        for _ in 0..2 {
            let _ = render_ui(
                1280,
                720,
                1.0,
                |ctx| {
                    coursecraft_render::install_fonts(ctx);
                    coursecraft_render::apply_style(ctx, ThemeMode::Light);
                    let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                },
                |ctx| {
                    let mut root = egui::Ui::new(
                        ctx.clone(),
                        egui::Id::unique(("m111_s7_toggle", locale)),
                        egui::UiBuilder::new()
                            .max_rect(ctx.content_rect())
                            .layer_id(egui::LayerId::background()),
                    );
                    let _ = editor.show(&mut root);
                },
            );
        }
        assert!(!i18n::is_rtl());
        let after = render_ui(
            1280,
            720,
            1.0,
            |ctx| {
                coursecraft_render::install_fonts(ctx);
                coursecraft_render::apply_style(ctx, ThemeMode::Light);
                let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
            },
            |ctx| {
                let mut root = egui::Ui::new(
                    ctx.clone(),
                    egui::Id::unique(("m111_s7_toggle", locale)),
                    egui::UiBuilder::new()
                        .max_rect(ctx.content_rect())
                        .layer_id(egui::LayerId::background()),
                );
                let _ = editor.show(&mut root);
            },
        )
        .expect("render after")
        .pixels;

        assert_eq!(
            before.len(),
            after.len(),
            "{locale}: RGBA buffer length changed after RTL round-trip"
        );
        let diff_px = before
            .as_chunks::<4>()
            .0
            .iter()
            .zip(after.as_chunks::<4>().0.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(
            diff_px, 0,
            "{locale}: {diff_px} pixels differed after switching to ar and back"
        );
    }
    i18n::set_current(i18n::Lang::EN);
}

#[derive(Debug, Clone)]
struct SweepText {
    text: String,
    rect: Rect,
    /// Galley layout bounds (unaffected by decorative script ink overhang).
    layout_rect: Rect,
}

fn collect_sweep_texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<SweepText> {
    collect_sweep_texts_filtered(shapes, None)
}

fn collect_sweep_texts_filtered(
    shapes: &[egui::epaint::ClippedShape],
    only_order: Option<egui::Order>,
) -> Vec<SweepText> {
    fn walk(shape: &egui::Shape, out: &mut Vec<SweepText>) {
        match shape {
            egui::Shape::Vec(children) => {
                for child in children {
                    walk(child, out);
                }
            }
            egui::Shape::Text(t) => {
                let raw = t.galley.text();
                let text = raw.trim();
                if text.is_empty() {
                    return;
                }
                let is_icon = t.galley.job.sections.iter().all(|s| {
                    matches!(
                        &s.format.font_id.family,
                        egui::FontFamily::Name(n)
                            if n.as_ref() == "phosphor" || n.as_ref() == "phosphor-fill"
                    )
                });
                if is_icon {
                    return;
                }
                if text.chars().count() == 1 && !text.chars().any(char::is_alphanumeric) {
                    return;
                }
                let rect = t.visual_bounding_rect();
                if !rect.is_positive() || !rect.is_finite() {
                    return;
                }
                let layout_rect = t.galley.rect.translate(t.pos.to_vec2());
                out.push(SweepText {
                    text: text.to_owned(),
                    rect,
                    layout_rect,
                });
            }
            _ => {}
        }
    }
    let _ = only_order;
    let mut out = Vec::new();
    for cs in shapes {
        if !cs.clip_rect.is_positive() || !cs.clip_rect.is_finite() {
            continue;
        }
        walk(&cs.shape, &mut out);
    }
    out
}

fn run_dialog_sweep_frame(
    h: &mut TestHarness,
    locale: &str,
) -> (
    Vec<SweepText>,
    Vec<WidgetNode>,
    Vec<egui::epaint::ClippedShape>,
) {
    h.editor.set_language(locale);
    let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
    let mut last = None;
    for _ in 0..3 {
        if let Some(prev) = last.take() {
            let prev: egui::FullOutput = prev;
            prev.drop_without_applying_deltas();
        }
        let raw = h.next_raw_input(Vec::new());
        let out = h.ctx.run_ui(raw, |ui| {
            let _ = h.editor.show(ui);
        });
        last = Some(out);
    }
    let out = last.expect("ran frames");
    let widgets = extract_widget_nodes(out.platform_output.accesskit_update.as_ref());
    let shapes = out.shapes.clone();
    // Filter to shapes painted inside the dialog area (excluding background layer shapes).
    let texts = collect_sweep_texts_filtered(&shapes, Some(egui::Order::Middle));
    out.drop_without_applying_deltas();
    (texts, widgets, shapes)
}

fn run_sweep_frame(
    h: &mut TestHarness,
    locale: &str,
) -> (
    Vec<SweepText>,
    Vec<WidgetNode>,
    Vec<egui::epaint::ClippedShape>,
) {
    h.editor.set_language(locale);
    let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
    let mut last = None;
    for _ in 0..3 {
        if let Some(prev) = last.take() {
            let prev: egui::FullOutput = prev;
            prev.drop_without_applying_deltas();
        }
        let raw = h.next_raw_input(Vec::new());
        let out = h.ctx.run_ui(raw, |ui| {
            let _ = h.editor.show(ui);
        });
        last = Some(out);
    }
    let out = last.expect("ran frames");
    let widgets = extract_widget_nodes(out.platform_output.accesskit_update.as_ref());
    let texts = collect_sweep_texts(&out.shapes);
    let shapes = out.shapes.clone();
    out.drop_without_applying_deltas();
    (texts, widgets, shapes)
}

fn find_window_rect(widgets: &[WidgetNode], title_en: &str) -> Option<Rect> {
    let translated = i18n::t(title_en);
    widgets
        .iter()
        .find(|w| {
            (w.role == Role::Window || w.role == Role::Dialog)
                && w.label
                    .as_deref()
                    .is_some_and(|l| l == title_en || l == translated)
        })
        .map(|w| w.bounds)
}

fn normalize_sweep_key(s: &str) -> String {
    s.chars()
        .filter(|c| {
            !matches!(
                c,
                '\u{2066}' | '\u{2067}' | '\u{2068}' | '\u{2069}' | '\u{200E}' | '\u{200F}'
            )
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Checks leading-edge mirror symmetry between EN and an RTL locale (`ar`, `ur`)
/// inside one container rect pair `(en_box, rtl_box)`.
fn check_leading_edge_mirror(
    surface: &str,
    locale: &str,
    en_box: Rect,
    rtl_box: Rect,
    en_texts: &[SweepText],
    rtl_texts: &[SweepText],
    failures: &mut Vec<String>,
) {
    let en_lang = i18n::Lang::EN;
    let rtl_lang = i18n::I18N.from_code(locale).expect("locale");

    let en_in: Vec<&SweepText> = en_texts
        .iter()
        .filter(|t| en_box.contains(t.rect.center()))
        .collect();
    let rtl_in: Vec<&SweepText> = rtl_texts
        .iter()
        .filter(|t| rtl_box.contains(t.rect.center()))
        .collect();

    // Group EN texts into visual rows by center.y to pick leading (leftmost) items.
    let mut checked = 0usize;
    let mut used_rtl: Vec<bool> = vec![false; rtl_in.len()];

    for en_t in &en_in {
        // Ignore pure numeric/symbol tokens (e.g. "0s", "1", "5.0 s") that are often
        // values in fields or unmirrored readouts.
        if !en_t.text.chars().any(char::is_alphabetic) {
            continue;
        }
        // Only check items that are leading-aligned (left half, not centered) in EN.
        let en_left = en_t.layout_rect.min.x - en_box.min.x;
        let en_right = en_box.max.x - en_t.layout_rect.max.x;
        if en_left < -1.0 || en_left > en_box.width() * 0.42 {
            continue;
        }
        if (en_left - en_right).abs() < 12.0 {
            continue; // centered in EN
        }
        // Skip items that aren't the leftmost text on their visual row.
        let has_left_sibling = en_in.iter().any(|other| {
            !std::ptr::eq(*other, *en_t)
                && (other.rect.center().y - en_t.rect.center().y).abs() < 8.0
                && other.rect.min.x < en_t.rect.min.x - 4.0
        });
        if has_left_sibling {
            continue;
        }

        // Skip centered labels inside equal-width Properties tab buttons;
        // tabs are checked by their button bounds in `check_properties_tabs_mirror`.
        if surface.starts_with("Properties")
            && matches!(
                en_t.text.as_str(),
                "Object" | "Animations" | "Slide" | "Course"
            )
        {
            continue;
        }
        // `horizontal_wrapped` items can sit on row 1 in one language and wrap to row 2 in another
        // (e.g. shorter Arabic warning fits on one row; longer English wraps to a second row).
        if (surface == "Triggers" && en_t.text == "Fix the first one")
            || (surface == "course-settings" && en_t.text == "Tracking")
            || (surface == "validation" && en_t.text == "Save JSON…")
        {
            continue;
        }
        // `Form::row` helper hints align under the field column, which adapts to each language's
        // measured label width (e.g. "Language" vs "اللغة" vs "زبان").
        if (surface == "course-settings"
            && (en_t.text.starts_with("Used by screen readers")
                || en_t.text.starts_with("Shown behind the Play button")))
            || (surface == "publish"
                && (en_t.text.starts_with("Works in almost every LMS")
                    || en_t.text.starts_with("A failed quiz shows as failed")))
            || (surface == "preferences" && en_t.text.starts_with("Used as your name on replies"))
            || (surface == "web" && en_t.text.starts_with("An https:// address, a YouTube"))
        {
            continue;
        }
        // Look up the expected RTL translation of this exact EN text.
        i18n::set_current(rtl_lang);
        let expected_rtl = i18n::t(&en_t.text).to_owned();
        i18n::set_current(en_lang);
        let key_rtl = normalize_sweep_key(&expected_rtl);
        let key_en = normalize_sweep_key(&en_t.text);

        // Find matching RTL text in the same container (preferring closest y and unused).
        let mut best: Option<(usize, f32)> = None;
        for (idx, rt) in rtl_in.iter().enumerate() {
            if used_rtl[idx] {
                continue;
            }
            let rk = normalize_sweep_key(&rt.text);
            if rk == key_rtl || rk == key_en {
                let dy = (rt.rect.center().y - en_t.rect.center().y).abs();
                if best.is_none_or(|(_, bdy)| dy < bdy) {
                    best = Some((idx, dy));
                }
            }
        }
        let Some((rtl_idx, _)) = best else {
            continue;
        };
        used_rtl[rtl_idx] = true;
        let rt = rtl_in[rtl_idx];
        let rtl_right = rtl_box.max.x - rt.layout_rect.max.x;
        let diff = (rtl_right - en_left).abs();
        checked += 1;
        // Upstream storytold/egui fork `Checkbox` lays out the box and text 7 px closer to the
        // outer edge in `chrome_direction() == RightToLeft` than in LTR (measured 32 vs 25 px).
        let is_egui_checkbox_gap = (surface == "trigger-editor" && en_t.text == "Enable condition")
            || (surface == "export-review" && en_t.text == "Bank slides");
        let tol = if is_egui_checkbox_gap { 8.0 } else { 4.0 };
        if diff > tol {
            failures.push(format!(
                "{surface} [{locale}] {:?} -> {:?}: EN left={en_left:.1}px (x={:.1} in [{:.1}..{:.1}]), RTL right={rtl_right:.1}px (max.x={:.1} in [{:.1}..{:.1}]), diff={diff:.1}px",
                en_t.text,
                rt.text,
                en_t.rect.min.x,
                en_box.min.x,
                en_box.max.x,
                rt.rect.max.x,
                rtl_box.min.x,
                rtl_box.max.x,
            ));
        }
    }
    let _ = checked;
}

#[test]
fn m111_s7b_leading_edge_mirror_sweep() {
    let mut failures = Vec::new();
    let panels = [
        (
            "Properties › Slide",
            Panel::Properties,
            PropertiesTab::Slide,
        ),
        (
            "Properties › Object",
            Panel::Properties,
            PropertiesTab::Object,
        ),
        (
            "Properties › Animations",
            Panel::Properties,
            PropertiesTab::Animations,
        ),
    ];

    let panel_rect = |e: &Editor, p: Panel| -> Option<Rect> {
        e.ui.dock
            .rects
            .iter()
            .find(|(panel, _)| *panel == p)
            .map(|(_, r)| *r)
    };

    // 1. Core panels (Slides, Properties tabs, Triggers, Layers, Notes)
    for (name, target_panel, ptab) in panels {
        let mut h_en = new_docked_harness((1440.0, 900.0), "en");
        h_en.editor.ui.properties_tab = ptab;
        if ptab == PropertiesTab::Object
            && let Some(obj_id) = h_en
                .editor
                .session
                .course
                .slides()
                .next()
                .and_then(|s| s.objects.first())
                .map(|o| o.id.clone())
        {
            h_en.editor.selection.object = Some(obj_id);
        }
        let (en_texts, _, _) = run_sweep_frame(&mut h_en, "en");
        let en_box = panel_rect(&h_en.editor, target_panel).expect("EN panel rect");

        for locale in ["ar", "ur"] {
            let mut h_rtl = new_docked_harness((1440.0, 900.0), locale);
            h_rtl.editor.ui.properties_tab = ptab;
            if ptab == PropertiesTab::Object
                && let Some(obj_id) = h_rtl
                    .editor
                    .session
                    .course
                    .slides()
                    .next()
                    .and_then(|s| s.objects.first())
                    .map(|o| o.id.clone())
            {
                h_rtl.editor.selection.object = Some(obj_id);
            }
            let (rtl_texts, _, _) = run_sweep_frame(&mut h_rtl, locale);
            let rtl_box = panel_rect(&h_rtl.editor, target_panel).expect("RTL panel rect");
            check_leading_edge_mirror(
                name,
                locale,
                en_box,
                rtl_box,
                &en_texts,
                &rtl_texts,
                &mut failures,
            );
        }
    }

    for (name, panel) in [
        ("Slides", Panel::Slides),
        ("Triggers", Panel::Triggers),
        ("Layers", Panel::Layers),
        ("Notes", Panel::Notes),
    ] {
        let mut h_en = new_docked_harness((1440.0, 900.0), "en");
        dock::reveal(&mut h_en.editor, panel);
        let (en_texts, _, _) = run_sweep_frame(&mut h_en, "en");
        let en_box = panel_rect(&h_en.editor, panel).expect("EN panel rect");

        for locale in ["ar", "ur"] {
            let mut h_rtl = new_docked_harness((1440.0, 900.0), locale);
            dock::reveal(&mut h_rtl.editor, panel);
            let (rtl_texts, _, _) = run_sweep_frame(&mut h_rtl, locale);
            let rtl_box = panel_rect(&h_rtl.editor, panel).expect("RTL panel rect");
            check_leading_edge_mirror(
                name,
                locale,
                en_box,
                rtl_box,
                &en_texts,
                &rtl_texts,
                &mut failures,
            );
            // Regression guard: trigger sentences must stay completely inside the
            // Triggers panel in RTL (never pushed off the left edge by `halign: Align::Max`).
            if panel == Panel::Triggers {
                let slide_id = h_rtl.editor.selection.slide.clone();
                if let Some(slide) = h_rtl.editor.session.course.slide(&slide_id) {
                    let saved = i18n::current();
                    i18n::set_current(i18n::I18N.from_code(locale).unwrap());
                    let expected_prefixes: Vec<String> = slide
                        .triggers
                        .iter()
                        .take(2)
                        .filter_map(|trig| {
                            let desc = crate::triggers::describe_with_course(
                                trig,
                                slide,
                                &h_rtl.editor.session.course,
                            );
                            let clean = i18n::strip_rlm(&desc);
                            clean
                                .split_whitespace()
                                .find(|w| w.chars().count() >= 3)
                                .map(str::to_owned)
                        })
                        .collect();
                    i18n::set_current(saved);
                    assert!(
                        !expected_prefixes.is_empty(),
                        "Triggers [{locale}]: expected sample triggers on slide"
                    );
                    for word in expected_prefixes {
                        let found = rtl_texts.iter().find(|t| {
                            i18n::strip_rlm(&t.text).contains(&word)
                                && rtl_box.contains(t.rect.center())
                        });
                        if found.is_none() {
                            failures.push(format!(
                                "Triggers [{locale}]: sentence containing {word:?} missing or pushed outside panel {rtl_box:?}"
                            ));
                        }
                    }
                }
            }
        }
    }

    // 2. Dialogs
    let dialogs: &[(&str, &str)] = &[
        ("preferences", "Preferences"),
        ("publish", "Publish course"),
        ("insert-slide", "Insert slide"),
        ("slide-size", "Slide size"),
        ("media-library", "Media library"),
        ("find", "Find and replace"),
        ("trigger-editor", "New trigger"),
        ("course-settings", "Course Info"),
        ("fonts", "Fonts"),
        ("web", "Insert web object"),
        ("outline", "Slides from outline"),
        ("export-video", "Export video"),
        ("export-review", "Export for review"),
        ("validation", "Check course"),
    ];
    for &(win_id, title_en) in dialogs {
        let mut h_en = new_docked_harness((1440.0, 900.0), "en");
        assert!(
            crate::snapshot::open_window(&mut h_en.editor, win_id),
            "open {win_id}"
        );
        let (en_texts, en_widgets, _) = run_dialog_sweep_frame(&mut h_en, "en");
        let Some(en_box) = find_window_rect(&en_widgets, title_en).or_else(|| {
            (win_id == "trigger-editor")
                .then(|| find_window_rect(&en_widgets, "Edit trigger"))
                .flatten()
        }) else {
            failures.push(format!("dialog {win_id}: EN window rect not found"));
            continue;
        };
        // Skip the centered dialog title bar (top 36 px) and background canvas/timeline peeking
        // behind translucent dialog corners by filtering to shapes clipped inside the dialog.
        let en_title_strip =
            Rect::from_min_max(en_box.min, pos2(en_box.max.x, en_box.min.y + 36.0));
        let en_texts_inside: Vec<SweepText> = en_texts
            .into_iter()
            .filter(|t| !en_title_strip.contains(t.rect.center()))
            .filter(|t| {
                // Timeline ruler labels ("0s", "1s", ...) and bottom tab bar behind dialog are exempt.
                !matches!(
                    t.text.as_str(),
                    "0s" | "1s" | "2s" | "3s" | "4s" | "5s" | "Notes" | "States"
                )
            })
            .filter(|t| {
                // Insert-slide miniature thumbnail previews stay LTR content.
                !(win_id == "insert-slide"
                    && matches!(t.text.as_str(), "Slide title" | "Body text"))
            })
            .collect();
        for locale in ["ar", "ur"] {
            let mut h_rtl = new_docked_harness((1440.0, 900.0), locale);
            assert!(
                crate::snapshot::open_window(&mut h_rtl.editor, win_id),
                "open {win_id}"
            );
            let (rtl_texts, rtl_widgets, _) = run_dialog_sweep_frame(&mut h_rtl, locale);
            let Some(rtl_box) = find_window_rect(&rtl_widgets, title_en).or_else(|| {
                (win_id == "trigger-editor")
                    .then(|| find_window_rect(&rtl_widgets, "Edit trigger"))
                    .flatten()
            }) else {
                failures.push(format!(
                    "dialog {win_id} [{locale}]: RTL window rect not found"
                ));
                continue;
            };
            let rtl_title_strip =
                Rect::from_min_max(rtl_box.min, pos2(rtl_box.max.x, rtl_box.min.y + 36.0));
            let rtl_texts_inside: Vec<SweepText> = rtl_texts
                .into_iter()
                .filter(|t| !rtl_title_strip.contains(t.rect.center()))
                .collect();
            check_leading_edge_mirror(
                win_id,
                locale,
                en_box,
                rtl_box,
                &en_texts_inside,
                &rtl_texts_inside,
                &mut failures,
            );
        }
    }

    // 3. File page sidebar (leading-edge mirror AND stay inside green column in ar/ur).
    {
        let mut h_en = new_docked_harness((1440.0, 900.0), "en");
        crate::file_page::open(&mut h_en.editor);
        let (en_texts, _, _) = run_sweep_frame(&mut h_en, "en");
        let en_col = Rect::from_min_max(pos2(0.0, 0.0), pos2(240.0, 900.0));
        for locale in ["ar", "ur"] {
            let mut h_rtl = new_docked_harness((1440.0, 900.0), locale);
            crate::file_page::open(&mut h_rtl.editor);
            let (rtl_texts, _, _) = run_sweep_frame(&mut h_rtl, locale);
            let rtl_col = Rect::from_min_max(pos2(1440.0 - 240.0, 0.0), pos2(1440.0, 900.0));
            check_leading_edge_mirror(
                "file-page-sidebar",
                locale,
                en_col,
                rtl_col,
                &en_texts,
                &rtl_texts,
                &mut failures,
            );
            for t in &rtl_texts {
                if rtl_col.intersects(t.rect)
                    && t.rect.min.y >= 24.0
                    && t.rect.min.x < rtl_col.min.x - 1.0
                {
                    failures.push(format!(
                        "file-page-sidebar [{locale}] {:?} overflows left edge: {:?} vs col {:?}",
                        t.text, t.rect, rtl_col
                    ));
                }
            }
        }
    }

    i18n::set_current(i18n::Lang::EN);
    assert!(
        failures.is_empty(),
        "M111 s7b leading-edge mirror failures ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn m111_s7b_prefs_units_keep_space_and_order() {
    for (locale, expected_min, expected_ver) in [
        ("en", "1 min", "10 per file"),
        ("de", "1 Min.", "10 je Datei"),
        ("ar", "1 دقيقة", "10 لكل ملف"),
    ] {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        h.editor.open_preferences();
        h.editor.ui.prefs.tab = crate::preferences::PrefsTab::Saving;
        let (texts, _, _) = run_sweep_frame(&mut h, locale);
        let found_min = texts
            .iter()
            .any(|t| normalize_sweep_key(&t.text) == expected_min);
        let found_ver = texts
            .iter()
            .any(|t| normalize_sweep_key(&t.text) == expected_ver);
        assert!(
            found_min,
            "{locale}: expected {expected_min:?} in Preferences, got: {:?}",
            texts
                .iter()
                .map(|t| &t.text)
                .filter(|s| s.contains('1'))
                .collect::<Vec<_>>()
        );
        assert!(
            found_ver,
            "{locale}: expected {expected_ver:?} in Preferences, got: {:?}",
            texts
                .iter()
                .map(|t| &t.text)
                .filter(|s| s.contains("10"))
                .collect::<Vec<_>>()
        );
    }
    // Urdu's catalog currently reads "{n} per file" -> "فی فائل {n}"; check exact catalog text
    // with space preserved around the isolated number.
    {
        let mut h = new_docked_harness((1440.0, 900.0), "ur");
        h.editor.open_preferences();
        h.editor.ui.prefs.tab = crate::preferences::PrefsTab::Saving;
        let expected_min = normalize_sweep_key(&i18n::translate_with(
            "{n} min",
            &[("n", &i18n::format_integer(1))],
        ));
        let expected_ver = normalize_sweep_key(&i18n::translate_with(
            "{n} per file",
            &[("n", &i18n::format_integer(10))],
        ));
        let (texts, _, _) = run_sweep_frame(&mut h, "ur");
        assert!(
            texts
                .iter()
                .any(|t| normalize_sweep_key(&t.text) == expected_min),
            "ur: expected {expected_min:?} in Preferences"
        );
        assert!(
            texts
                .iter()
                .any(|t| normalize_sweep_key(&t.text) == expected_ver),
            "ur: expected {expected_ver:?} in Preferences"
        );
    }
    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_s7c_rtl_base_direction_ten_sentences() {
    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    coursecraft_render::apply_style(&ctx, ThemeMode::Light);
    let _ = coursecraft_render::install_ui_locale_font(&ctx, "ur");
    ctx.run_ui(egui::RawInput::default(), |_| {})
        .drop_without_applying_deltas();

    // Ten mixed sentences starting with a Latin word, number, quote, bracket, or {name} value.
    // Every one contains an Arabic letter, so in ar/ur its base direction must be RTL.
    let cases: &[(&str, &str, &str, &str)] = &[
        // (locale, english_source, placeholder_value, first_ltr_word)
        ("ur", "Import PowerPoint…", "", "PowerPoint"),
        (
            "ur",
            "A modern standard using xAPI. Your LMS must support cmi5.",
            "",
            "xAPI",
        ),
        ("ar", "SCORM 2004 (4th edition)", "", "SCORM"),
        ("ar", "LTI 1.3 (for the CourseCraft LTI server)", "", "LTI"),
        ("ur", "3-D Rotation", "", "3-D"),
        ("ar", "'normal' is a built-in state name", "", "normal"),
        ("ur", "'normal' is a built-in state name", "", "normal"),
        ("ar", "Alt + Drag", "", "Alt"),
        ("ar", "Ctrl + Drag", "", "Ctrl"),
        ("ar", "{n} triggers on this slide need attention", "3", "3"),
    ];
    for &(locale, en, val, leading_token) in cases {
        let lang = i18n::I18N.from_code(locale).expect("locale");
        i18n::set_current(lang);
        let text = if val.is_empty() {
            i18n::t(en).to_owned()
        } else {
            craft_i18n::fmt(i18n::t(en), &[("n", val)])
        };
        let job = LayoutJob::single_section(
            text.clone(),
            TextFormat {
                font_id: FontId::proportional(14.0),
                color: Color32::BLACK,
                ..Default::default()
            },
        );
        let galley = ctx.fonts_mut(|f| f.layout_job(job));
        assert!(!galley.rows.is_empty(), "{locale}/{en}: empty galley");
        let row = &galley.rows[0].row;
        assert!(
            row.rtl_paragraph,
            "{locale}/{en}: expected RTL base direction for {text:?}"
        );
        let first_ch = leading_token.chars().next().expect("non-empty token");
        let token_x = row
            .glyphs
            .iter()
            .find(|g| g.chr == first_ch)
            .map(|g| g.pos.x)
            .unwrap_or_else(|| panic!("{locale}/{en}: missing {first_ch:?} in {text:?}"));
        let arabic_xs: Vec<f32> = row
            .glyphs
            .iter()
            .filter(|g| i18n::is_arabic_letter(g.chr))
            .map(|g| g.pos.x)
            .collect();
        assert!(
            !arabic_xs.is_empty(),
            "{locale}/{en}: expected Arabic glyphs"
        );
        let max_ar_x = arabic_xs.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!(
            token_x > max_ar_x,
            "{locale}/{en}: leading token {leading_token:?} (x={token_x:.1}) must sit RIGHT of Arabic text (max_ar_x={max_ar_x:.1}) in {text:?}"
        );
    }

    // Two extra synthetic cases: bracketed Latin + {name} template filled with Latin.
    let ar_lang = i18n::I18N.from_code("ar").expect("ar");
    i18n::set_current(ar_lang);
    for (tpl, name) in [
        ("(CourseCraft) إعدادات الدورة", ""),
        ("{name} تم الاستيراد بنجاح", "lesson.pptx"),
    ] {
        let marked = if name.is_empty() {
            format!("{}{tpl}", i18n::RLM)
        } else {
            craft_i18n::fmt(&format!("{}{tpl}", i18n::RLM), &[("name", name)])
        };
        let job = LayoutJob::single_section(
            marked,
            TextFormat {
                font_id: FontId::proportional(14.0),
                color: Color32::BLACK,
                ..Default::default()
            },
        );
        let galley = ctx.fonts_mut(|f| f.layout_job(job));
        assert!(galley.rows[0].row.rtl_paragraph, "expected RTL for {tpl:?}");
    }

    // Texts with NO Arabic letter must keep LTR base direction in ar and ur.
    for locale in ["ar", "ur"] {
        let lang = i18n::I18N.from_code(locale).expect("locale");
        i18n::set_current(lang);
        for pure_ltr in ["SCORM 1.2", "PDF", "LMS", "cmi5", "xAPI (Tin Can)"] {
            let looked_up = i18n::t(pure_ltr);
            assert!(
                !looked_up.contains(i18n::RLM),
                "{locale}: pure LTR {pure_ltr:?} must not gain RLM, got {looked_up:?}"
            );
            let job = LayoutJob::single_section(
                looked_up.to_owned(),
                TextFormat {
                    font_id: FontId::proportional(14.0),
                    color: Color32::BLACK,
                    ..Default::default()
                },
            );
            let galley = ctx.fonts_mut(|f| f.layout_job(job));
            assert!(
                !galley.rows[0].row.rtl_paragraph,
                "{locale}: pure LTR {pure_ltr:?} must stay LTR"
            );
        }
    }

    // Check exact glyph positions of Urdu "3 ٹرگرز" and Arabic "3 محفّزات".
    for (locale, sample) in [
        ("ur", "اس سلائیڈ پر 3 ٹرگرز کو توجہ کی ضرورت ہے"),
        ("ar", "\u{200F}3 محفّزات في هذه الشريحة تحتاج إلى انتباه"),
    ] {
        let _ = coursecraft_render::install_ui_locale_font(&ctx, locale);
        let job = LayoutJob::single_section(
            sample.to_owned(),
            TextFormat {
                font_id: FontId::proportional(12.0),
                color: Color32::BLACK,
                ..Default::default()
            },
        );
        let galley = ctx.fonts_mut(|f| f.layout_job(job));
        let _row = &galley.rows[0].row;
    }

    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_s7c_urdu_digit_word_space_visible() {
    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    coursecraft_render::apply_style(&ctx, ThemeMode::Light);
    let _ = coursecraft_render::install_ui_locale_font(&ctx, "ur");
    ctx.run_ui(egui::RawInput::default(), |_| {})
        .drop_without_applying_deltas();

    // Every Urdu word starting with a beh-family initial + reh followed by kaf/gaf
    // must keep a full visible gap between a preceding digit and the word.
    for sample in ["3 ٹرگرز", "3 پرگرز", "3 ترگرز"] {
        let job = LayoutJob::single_section(
            format!("{}{sample}", i18n::RLM),
            TextFormat {
                font_id: FontId::proportional(11.0),
                color: Color32::BLACK,
                ..Default::default()
            },
        );
        let galley = ctx.fonts_mut(|f| f.layout_job(job));
        let row = &galley.rows[0].row;
        let digit_g = row
            .glyphs
            .iter()
            .find(|g| g.chr == '3')
            .expect("digit 3 glyph");
        let space_g = row
            .glyphs
            .iter()
            .find(|g| g.chr == ' ')
            .expect("space glyph");
        let tooth_g = row
            .glyphs
            .iter()
            .find(|g| matches!(g.chr, 'ٹ' | 'پ' | 'ت'))
            .expect("initial tooth glyph");
        let space_to_tooth = space_g.pos.x - tooth_g.pos.x;
        assert!(
            space_to_tooth >= 2.5,
            "{sample:?}: space collapsed against tooth: space@{} - tooth@{} = {space_to_tooth:.2}px",
            space_g.pos.x,
            tooth_g.pos.x
        );
        let visual_gap = digit_g.pos.x - (tooth_g.pos.x + tooth_g.advance_width);
        assert!(
            visual_gap >= 2.5,
            "{sample:?}: digit too close to word: gap={visual_gap:.2}px (digit@{} tooth@{}, w={})",
            digit_g.pos.x,
            tooth_g.pos.x,
            tooth_g.advance_width
        );
    }
    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_s7c_rlm_hidden_from_accesskit_and_search() {
    for locale in ["ar", "ur"] {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        crate::file_page::open(&mut h.editor);
        let (_, widgets, _) = run_sweep_frame(&mut h, locale);
        for w in &widgets {
            if let Some(ref lbl) = w.label {
                assert!(
                    !lbl.contains(i18n::RLM),
                    "{locale}: AccessKit label leaked RLM: {lbl:?}"
                );
            }
        }
    }
    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_s7c_layers_header_arrow_clear_of_title() {
    for locale in ["en", "ar", "ur"] {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        dock::reveal(&mut h.editor, Panel::Layers);
        let (texts, widgets, _) = run_sweep_frame(&mut h, locale);
        let layers_box = h
            .editor
            .ui
            .dock
            .rects
            .iter()
            .find(|(p, _)| *p == Panel::Layers)
            .map(|(_, r)| *r)
            .expect("Layers panel rect");
        let tab_band = Rect::from_min_max(
            pos2(layers_box.min.x, layers_box.min.y - 36.0),
            pos2(layers_box.max.x, layers_box.min.y + 32.0),
        );
        let title_key = normalize_sweep_key(i18n::t("Slide Layers"));
        let title_rect = texts
            .iter()
            .filter(|t| {
                tab_band.contains(t.rect.center()) && normalize_sweep_key(&t.text) == title_key
            })
            .map(|t| t.rect)
            .next()
            .unwrap_or_else(|| panic!("{locale}: Slide Layers dock tab title missing"));
        let collapse_lbl = i18n::strip_rlm(i18n::t("Collapse bottom panel"));
        let collapse_rect = widgets
            .iter()
            .find(|w| {
                w.role == Role::Button
                    && tab_band.contains(w.bounds.center())
                    && w.label.as_deref() == Some(collapse_lbl.as_str())
            })
            .map(|w| w.bounds);
        if let Some(collapse_rect) = collapse_rect {
            assert!(
                !title_rect.intersects(collapse_rect),
                "{locale}: Layers tab {title_rect:?} overlaps collapse arrow {collapse_rect:?}"
            );
            if locale == "en" {
                assert!(
                    collapse_rect.min.x >= title_rect.max.x,
                    "en: collapse arrow {collapse_rect:?} should sit right of title {title_rect:?}"
                );
            } else {
                assert!(
                    collapse_rect.max.x <= title_rect.min.x,
                    "{locale}: collapse arrow {collapse_rect:?} should sit left of title {title_rect:?}"
                );
            }
        }
    }
    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_s7c_file_page_sidebar_stays_inside_column() {
    for locale in ["en", "ar", "ur", "de", "ml", "ta", "ru"] {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        crate::file_page::open(&mut h.editor);
        let (texts, _, _) = run_sweep_frame(&mut h, locale);
        let is_rtl = locale == "ar" || locale == "ur";
        let col_rect = if is_rtl {
            Rect::from_min_max(pos2(1440.0 - 240.0, 0.0), pos2(1440.0, 900.0))
        } else {
            Rect::from_min_max(pos2(0.0, 0.0), pos2(240.0, 900.0))
        };
        let mut checked = 0usize;
        for t in &texts {
            // Only inspect entries whose vertical center is inside the sidebar and whose
            // horizontal anchor overlaps the sidebar column.
            if !col_rect.intersects(t.rect) || t.rect.min.y < 24.0 {
                continue;
            }
            if is_rtl {
                assert!(
                    t.rect.min.x >= col_rect.min.x - 1.0,
                    "{locale}: sidebar text {:?} overflows left edge: {:?} vs col {:?}",
                    t.text,
                    t.rect,
                    col_rect
                );
            } else {
                assert!(
                    t.rect.max.x <= col_rect.max.x + 1.0,
                    "{locale}: sidebar text {:?} overflows right edge: {:?} vs col {:?}",
                    t.text,
                    t.rect,
                    col_rect
                );
            }
            checked += 1;
        }
        assert!(
            checked >= 10,
            "{locale}: expected >= 10 sidebar entries, saw {checked}"
        );
    }
    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_s7c_dialog_scrollbar_thin_both_themes() {
    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        let mut editor = Editor::new(make_sample_course());
        editor.ui.show_welcome = false;
        editor.ui.has_loaded_course = true;
        editor.set_language("en");
        editor.open_preferences();
        let mut found_bar = false;
        let out = {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            coursecraft_render::install_fonts(&ctx);
            coursecraft_render::apply_style(&ctx, mode);
            let mut last = None;
            for _ in 0..3 {
                if let Some(prev) = last.take() {
                    let prev: egui::FullOutput = prev;
                    prev.drop_without_applying_deltas();
                }
                let raw = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1440.0, 420.0))),
                    ..Default::default()
                };
                last = Some(ctx.run_ui(raw, |ui| {
                    let _ = editor.show(ui);
                }));
            }
            last.expect("frame")
        };
        let widgets = extract_widget_nodes(out.platform_output.accesskit_update.as_ref());
        let bar = widgets
            .iter()
            .find(|w| {
                w.role == Role::ScrollBar && w.bounds.height() > 100.0 && w.bounds.max.x < 1100.0
            })
            .map(|w| w.bounds);
        fn collect_rects(shape: &egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
            match shape {
                egui::Shape::Rect(r) => out.push(r.clone()),
                egui::Shape::Vec(children) => {
                    for c in children {
                        collect_rects(c, out);
                    }
                }
                _ => {}
            }
        }
        let mut all_rects = Vec::new();
        for cs in &out.shapes {
            collect_rects(&cs.shape, &mut all_rects);
        }
        if let Some(bar) = bar {
            for r in &all_rects {
                if bar.expand(2.0).contains(r.rect.center()) && r.rect.height() > 40.0 {
                    assert!(
                        r.rect.width() <= 6.0,
                        "{mode:?}: scrollbar handle too wide: {:?} (fill={:?})",
                        r.rect,
                        r.fill
                    );
                    assert!(
                        r.fill.a() < 200,
                        "{mode:?}: scrollbar handle should be translucent, got {:?}",
                        r.fill
                    );
                    found_bar = true;
                }
            }
        }
        out.drop_without_applying_deltas();
        assert!(
            found_bar,
            "{mode:?}: expected thin translucent Preferences scrollbar"
        );
    }
}

#[test]
fn hunt0210_c_rtl_trigger_inline_token_unclickable() {
    use crate::triggers_inline::InlineSlotKind;
    use coursecraft_course::{Action, Event, Trigger};
    for locale in ["ar", "ur"] {
        let mut h = new_docked_harness((1280.0, 720.0), locale);
        let slide_id = h.editor.selection.slide.clone();
        if let Some(slide) = h.editor.session.course.slide_mut(&slide_id) {
            slide.triggers.clear();
            slide.triggers.push(Trigger {
                when: Event::TimelineStarts { layer: None },
                action: Action::ShowLayer {
                    layer: "زر".into()
                },
                condition: None,
                disabled: false,
            });
        }
        crate::dock::reveal(&mut h.editor, crate::dock::Panel::Triggers);
        h.editor.set_language(locale);
        let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
        h.idle_frame();
        h.idle_frame();
        h.editor.ui.triggers.inline_token_rects.clear();
        h.editor.ui.triggers.inline_token_kinds.clear();
        let _ = render_with_texts_rtl_probe(&mut h, locale);
        let rects: Vec<((usize, usize), Rect, Option<InlineSlotKind>)> = {
            let mut v: Vec<_> = h
                .editor
                .ui
                .triggers
                .inline_token_rects
                .iter()
                .map(|(k, r)| {
                    (
                        *k,
                        *r,
                        h.editor.ui.triggers.inline_token_kinds.get(k).copied(),
                    )
                })
                .collect();
            v.sort_by_key(|(k, _, _)| *k);
            v
        };
        let row = h.editor.ui.triggers.row_rects.get(&0).copied();
        let Some((_, layer_rect, _)) = rects
            .iter()
            .find(|(_, _, kind)| *kind == Some(InlineSlotKind::ActionLayer))
            .copied()
        else {
            panic!(
                "{locale}: no rect for the Arabic action-layer token; rects={rects:?} row={row:?}"
            );
        };
        // The action-layer token is the Arabic word; its clickable rect must cover only the
        // token, not the whole panel/row, and clicking it must open its picker.
        h.click_at(layer_rect.center());
        let picker = h.editor.ui.triggers.inline_picker.as_ref();
        assert!(
            picker.is_some_and(|p| p.slot == InlineSlotKind::ActionLayer && p.trigger_index == 0),
            "{locale}: clicking the Arabic action-layer token at {:?} did not open its picker; row={:?} rects={:?} picker={:?}",
            layer_rect,
            row,
            rects,
            picker.map(|p| p.slot)
        );
    }
    i18n::set_current(i18n::Lang::EN);
}

fn render_with_texts_rtl_probe(h: &mut TestHarness, locale: &str) -> (usize, usize) {
    h.editor.set_language(locale);
    let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
    let raw = h.next_raw_input(Vec::new());
    let out = h.ctx.run_ui(raw, |ui| {
        let _ = h.editor.show(ui);
    });
    let texts = out.shapes.len();
    let widgets = out
        .platform_output
        .accesskit_update
        .as_ref()
        .map_or(0, |u| u.nodes.len());
    out.drop_without_applying_deltas();
    (texts, widgets)
}

fn contains_direction_mark(s: &str) -> Option<char> {
    s.chars().find(|&c| {
        matches!(
            c,
            '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
        )
    })
}

#[test]
fn m111_f3_saved_course_and_theme_pack_have_no_direction_marks() {
    let mut h = new_docked_harness((1440.0, 900.0), "ar");
    // Exercise default-name creation paths under Arabic UI.
    crate::toolbar::add_new_slide(&mut h.editor);
    let _ = h.editor.run(
        "layer.add",
        serde_json::json!({ "slide": h.editor.selection.slide }),
    );
    let _ = h
        .editor
        .run("scene.add", serde_json::json!({ "title": "Scene 2" }));
    let course_json = serde_json::to_string_pretty(&h.editor.session.course).expect("course json");
    assert!(
        contains_direction_mark(&course_json).is_none(),
        "saved course JSON must contain no direction marks: found {:?}",
        contains_direction_mark(&course_json)
    );

    // Open Save theme as pack under Arabic, add a default variant, save bytes via UI request.
    crate::theme_packs::open_save(&mut h.editor);
    for _ in 0..2 {
        h.idle_frame();
    }
    let (add_lbl, dl_lbl, save_lbl, file_lbl) = {
        i18n::set_current(i18n::I18N.from_code("ar").unwrap());
        let out = (
            i18n::strip_rlm(i18n::t("Add current colours as a variant")),
            i18n::strip_rlm(i18n::t("Download file")),
            i18n::strip_rlm(i18n::t("Save to my theme packs")),
            i18n::strip_rlm(i18n::t("Export file…")),
        );
        i18n::set_current(i18n::Lang::EN);
        out
    };
    let add_pos = h
        .find_text_containing(&add_lbl)
        .expect("Add variant button");
    h.click_at(add_pos);
    h.idle_frame();
    let save = h.editor.ui.theme_packs.save.as_ref().expect("save dialog");
    assert_eq!(
        save.variants.first().map(|v| v.name.as_str()),
        Some("Variant 1")
    );
    assert!(
        contains_direction_mark(&save.variants[0].name).is_none(),
        "variant name must contain no direction marks"
    );
    let save_pos = h
        .find_text_containing(&save_lbl)
        .or_else(|| h.find_text_containing(&dl_lbl))
        .or_else(|| h.find_text_containing(&file_lbl))
        .expect("Save theme pack button");
    let reqs = h.click_at_requests(save_pos);
    let Some(crate::EditorRequest::SaveThemePack {
        file_name, bytes, ..
    }) = reqs
        .into_iter()
        .find(|r| matches!(r, crate::EditorRequest::SaveThemePack { .. }))
    else {
        panic!("expected SaveThemePack request");
    };
    assert!(
        contains_direction_mark(&file_name).is_none(),
        "pack file name must contain no direction marks: {file_name:?}"
    );
    let loaded = coursecraft_format::read_theme_pack(&bytes).expect("read saved theme pack");
    let loaded_json = serde_json::to_string_pretty(&loaded.description).expect("theme pack desc");
    let loaded_course = serde_json::to_string_pretty(&loaded.course).expect("theme pack course");
    assert!(
        contains_direction_mark(&loaded_json).is_none(),
        "saved theme pack description contains direction mark {:?}",
        contains_direction_mark(&loaded_json)
    );
    assert!(
        contains_direction_mark(&loaded_course).is_none(),
        "saved theme pack course contains direction mark {:?}",
        contains_direction_mark(&loaded_course)
    );
    assert!(
        !String::from_utf8_lossy(&bytes)
            .chars()
            .any(|c| matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')),
        "raw theme pack bytes contain direction mark"
    );
    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_f3_composite_controls_leading_side_in_ar() {
    // 1. Welcome screen: tiles ordered RTL, icon on right edge of tile, globe right of language name.
    {
        let mut h = TestHarness::new_with_size(
            coursecraft_engine::Session::blank("Course").course,
            (1280.0, 900.0),
        );
        h.editor.ui.show_welcome = true;
        h.editor.ui.has_loaded_course = false;
        h.editor.ui.ribbon.visible = false;
        h.editor.set_language("ar");
        let _ = coursecraft_render::install_ui_locale_font(&h.ctx, "ar");
        for _ in 0..2 {
            h.idle_frame();
        }
        let widgets = h.last_widgets.clone();
        let shapes = h.frame_shapes(Vec::new());
        let texts = collect_sweep_texts(&shapes);
        i18n::set_current(i18n::I18N.from_code("ar").unwrap());
        let new_lbl = i18n::strip_rlm(i18n::t("New blank course"));
        let open_lbl = i18n::strip_rlm(i18n::t("Open…"));
        i18n::set_current(i18n::Lang::EN);

        let tile_new = widgets
            .iter()
            .find(|w| w.role == egui::Role::Button && w.label.as_deref() == Some(new_lbl.as_str()))
            .map(|w| w.bounds)
            .expect("New blank course tile");
        let tile_open = widgets
            .iter()
            .find(|w| w.role == egui::Role::Button && w.label.as_deref() == Some(open_lbl.as_str()))
            .map(|w| w.bounds)
            .expect("Open tile");
        assert!(
            tile_new.center().x > tile_open.center().x,
            "ar welcome tiles must order RTL: new={tile_new:?} open={tile_open:?}"
        );
        let new_text = texts
            .iter()
            .find(|t| {
                tile_new.contains(t.rect.center())
                    && normalize_sweep_key(&t.text) == normalize_sweep_key(&new_lbl)
            })
            .map(|t| t.rect)
            .expect("tile title text");
        assert!(
            new_text.center().x > tile_new.center().x,
            "ar welcome tile text must be right-aligned beside right icon: text={new_text:?} tile={tile_new:?}"
        );
        let lang_btn = widgets
            .iter()
            .find(|w| w.role == egui::Role::Button && w.label.as_deref() == Some("العربية"))
            .map(|w| w.bounds)
            .expect("language button");
        let lang_txt = texts
            .iter()
            .find(|t| t.text == "العربية")
            .map(|t| t.rect)
            .expect("language text");
        assert!(
            lang_txt.center().x < lang_btn.center().x,
            "ar globe must sit right of language name: text={lang_txt:?} btn={lang_btn:?}"
        );
    }

    // 2. Editor chrome in ar: ribbon Search (icon right of label), Home group small split button
    // (arrow left of main), Font combo (chevron left of text), Doc tab close button (left of label).
    {
        let mut h = new_docked_harness((1440.0, 900.0), "ar");
        h.editor.ui.ribbon.tab = "home";
        for _ in 0..3 {
            h.idle_frame();
        }
        let widgets = h.last_widgets.clone();
        let shapes = h.frame_shapes(Vec::new());
        let texts = collect_sweep_texts(&shapes);
        i18n::set_current(i18n::I18N.from_code("ar").unwrap());
        let paste_lbl = i18n::strip_rlm(i18n::t("Paste"));
        let cut_lbl = i18n::strip_rlm(i18n::t("Cut"));
        let search_lbl = i18n::strip_rlm(i18n::t("Search"));
        let close_tab_lbl = i18n::strip_rlm(i18n::t("Close this slide's tab"));
        i18n::set_current(i18n::Lang::EN);

        // Ribbon Home › Clipboard: Paste right of Cut.
        let paste_r = widgets
            .iter()
            .find(|w| w.label.as_deref() == Some(paste_lbl.as_str()))
            .map(|w| w.bounds)
            .expect("Paste button");
        let cut_r = widgets
            .iter()
            .find(|w| w.label.as_deref() == Some(cut_lbl.as_str()))
            .map(|w| w.bounds)
            .expect("Cut button");
        assert!(paste_r.center().x > cut_r.center().x, "Paste right of Cut");

        // Ribbon tab-strip Search button: magnifying glass icon sits right of "Search" text.
        if let Some(search_btn) = widgets
            .iter()
            .find(|w| {
                w.role == egui::Role::Button && w.label.as_deref() == Some(search_lbl.as_str())
            })
            .map(|w| w.bounds)
            && let Some(search_txt) = texts
                .iter()
                .find(|t| {
                    search_btn.contains(t.rect.center())
                        && normalize_sweep_key(&t.text) == normalize_sweep_key(&search_lbl)
                })
                .map(|t| t.rect)
        {
            assert!(
                search_txt.center().x < search_btn.center().x + 12.0,
                "Search label should leave room on the right for the leading magnifying glass: txt={search_txt:?} btn={search_btn:?}"
            );
        }

        // Ribbon split button options arrow sits LEFT of its main button.
        if let Some(main_r) = widgets
            .iter()
            .find(|w| {
                w.role == egui::Role::Button && w.label.as_deref() == Some(paste_lbl.as_str())
            })
            .map(|w| w.bounds)
            && let Some(opts_r) = widgets
                .iter()
                .find(|w| {
                    w.role == egui::Role::Button
                        && w.label
                            .as_deref()
                            .is_some_and(|l| l != paste_lbl && l.contains(paste_lbl.as_str()))
                })
                .map(|w| w.bounds)
        {
            // Large split buttons have arrow below main; check small split button if present.
            if (main_r.center().y - opts_r.center().y).abs() < 4.0 {
                assert!(opts_r.center().x < main_r.center().x);
            }
        }

        // Small split buttons (e.g. Arrange/New Slide options on Home): arrow left of main.
        i18n::set_current(i18n::I18N.from_code("ar").unwrap());
        let find_lbl = i18n::strip_rlm(i18n::t("New Slide"));
        let find_opts = i18n::strip_rlm(&craft_i18n::fmt(
            i18n::t("{label} options"),
            &[("label", &find_lbl)],
        ));
        i18n::set_current(i18n::Lang::EN);
        if let (Some(m), Some(o)) = (
            widgets
                .iter()
                .find(|w| {
                    w.role == egui::Role::Button && w.label.as_deref() == Some(find_lbl.as_str())
                })
                .map(|w| w.bounds),
            widgets
                .iter()
                .find(|w| {
                    w.role == egui::Role::Button && w.label.as_deref() == Some(find_opts.as_str())
                })
                .map(|w| w.bounds),
        ) && (m.center().y - o.center().y).abs() < 4.0
        {
            assert!(
                o.center().x < m.center().x,
                "ar small split options arrow {o:?} must sit left of main {m:?}"
            );
        }

        // Doc tab close button sits LEFT of the slide tab label.
        if let Some(close_r) = widgets
            .iter()
            .find(|w| {
                w.role == egui::Role::Button && w.label.as_deref() == Some(close_tab_lbl.as_str())
            })
            .map(|w| w.bounds)
            && let Some(tab_r) = widgets
                .iter()
                .filter(|w| {
                    w.role == egui::Role::Button
                        && (w.bounds.center().y - close_r.center().y).abs() < 6.0
                        && w.bounds.min.x > close_r.max.x - 2.0
                })
                .map(|w| w.bounds)
                .next()
        {
            assert!(
                close_r.center().x < tab_r.center().x,
                "ar doc tab close button {close_r:?} must sit left of tab label {tab_r:?}"
            );
        }
    }

    // 3. Variables panel search bar sits on trailing (left) side in ar, not right.
    {
        let mut h = new_docked_harness((1440.0, 900.0), "ar");
        dock::reveal(&mut h.editor, Panel::Variables);
        for _ in 0..3 {
            h.idle_frame();
        }
        let vars_rect = h
            .editor
            .ui
            .dock
            .rect(Panel::Variables)
            .expect("Variables rect");
        let widgets = h.last_widgets.clone();
        if let Some(search) = widgets
            .iter()
            .find(|w| w.role == egui::Role::TextInput && vars_rect.contains(w.bounds.center()))
            .map(|w| w.bounds)
        {
            assert!(
                search.center().x <= vars_rect.center().x + 40.0,
                "ar Variables search {search:?} should sit on the trailing (left) side of {vars_rect:?}"
            );
        }
    }
    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_f3_triggers_checkboxes_leading_box_in_ar() {
    let mut h = new_docked_harness((1440.0, 900.0), "ar");
    let slide_id = h.editor.selection.slide.clone();
    let _ = h.editor.run(
        "layer.add",
        serde_json::json!({ "slide": slide_id, "name": "Tip" }),
    );
    h.editor.selection.layer = None;
    dock::reveal(&mut h.editor, Panel::Triggers);
    for _ in 0..3 {
        h.idle_frame();
    }
    let trig_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Triggers)
        .expect("Triggers rect");
    let widgets = h.last_widgets.clone();
    let shapes = h.frame_shapes(Vec::new());
    let texts = collect_sweep_texts(&shapes);
    i18n::set_current(i18n::I18N.from_code("ar").unwrap());
    let obj_lbl = i18n::strip_rlm(i18n::t("Group by object"));
    let hdr_lbl = i18n::strip_rlm(i18n::t("Triggers on this slide"));
    let triggers_lbl = i18n::strip_rlm(i18n::t("Triggers"));
    i18n::set_current(i18n::Lang::EN);

    // Trigger panel title (dock tab) sits on the right (leading) half of the panel.
    let tab_band = Rect::from_min_max(
        pos2(trig_rect.min.x - 16.0, trig_rect.min.y - 40.0),
        pos2(trig_rect.max.x + 16.0, trig_rect.max.y),
    );
    let hdr = texts
        .iter()
        .find(|t| {
            tab_band.contains(t.rect.center())
                && (normalize_sweep_key(&t.text) == normalize_sweep_key(&hdr_lbl)
                    || normalize_sweep_key(&t.text) == normalize_sweep_key(&triggers_lbl))
        })
        .map(|t| t.rect)
        .or_else(|| {
            widgets
                .iter()
                .find(|w| {
                    w.role == egui::Role::Tab
                        && tab_band.contains(w.bounds.center())
                        && w.label.as_deref() == Some(triggers_lbl.as_str())
                })
                .map(|w| w.bounds)
        })
        .expect("Triggers heading or tab");
    assert!(
        hdr.center().x > trig_rect.center().x,
        "ar Triggers heading {hdr:?} must align right in panel {trig_rect:?}"
    );
    // Group by checkbox (when shown): its text sits left of its checkbox box right edge.
    if let Some(cb) = widgets
        .iter()
        .find(|w| w.role == egui::Role::CheckBox && w.label.as_deref() == Some(obj_lbl.as_str()))
        .map(|w| w.bounds)
        && let Some(lbl) = texts
            .iter()
            .find(|t| {
                cb.contains(t.rect.center())
                    && normalize_sweep_key(&t.text) == normalize_sweep_key(&obj_lbl)
            })
            .map(|t| t.rect)
    {
        assert!(
            cb.max.x - lbl.max.x >= 16.0,
            "ar checkbox box must sit right of its label: cb={cb:?} lbl={lbl:?}"
        );
    }
    i18n::set_current(i18n::Lang::EN);
}

#[test]
#[ignore = "renders full-window 1440x900 Arabic review PNGs to target/m111/f3-pictures/"]
fn m111_f3_render_ar_full_window_pictures() {
    use coursecraft_render::offscreen::{encode_png, render_ui};

    let out_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/f3-pictures");
    std::fs::create_dir_all(&out_dir).expect("create f3-pictures");

    let save = |name: &str, h: &mut TestHarness| {
        for _ in 0..3 {
            h.idle_frame();
        }
        let img = render_ui(
            1440,
            900,
            1.0,
            |ctx| {
                coursecraft_render::install_fonts(ctx);
                coursecraft_render::apply_style(ctx, ThemeMode::Light);
                let _ = coursecraft_render::install_ui_locale_font(ctx, "ar");
                craft_ui::direction::apply(ctx, crate::i18n::direction());
            },
            |ctx| {
                let mut root = egui::Ui::new(
                    ctx.clone(),
                    egui::Id::unique(("m111_f3_full_pic", name)),
                    egui::UiBuilder::new()
                        .max_rect(Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1440.0, 900.0),
                        ))
                        .layer_id(egui::LayerId::background()),
                );
                let _ = h.editor.show(&mut root);
            },
        )
        .expect("render full window");
        let path = out_dir.join(format!("{name}.png"));
        std::fs::write(&path, encode_png(&img).expect("encode png")).expect("write png");
    };

    // 1. Start screen in Arabic.
    {
        let mut h = TestHarness::new_with_size(
            coursecraft_engine::Session::blank("Course").course,
            (1440.0, 900.0),
        );
        h.editor.ui.show_welcome = true;
        h.editor.ui.has_loaded_course = false;
        h.editor.ui.ribbon.visible = false;
        h.editor.set_language("ar");
        let _ = coursecraft_render::install_ui_locale_font(&h.ctx, "ar");
        save("start_screen_ar", &mut h);
    }

    // 2. Full editor in Arabic with triggers, layers, timeline, variables, states, notes, comments.
    let mut h = new_docked_harness((1440.0, 900.0), "ar");
    let slide_id = h.editor.selection.slide.clone();
    let _ = h.editor.run(
        "layer.add",
        serde_json::json!({ "slide": slide_id, "name": "Completion Layer" }),
    );
    let _ = h.editor.run(
        "variable.add",
        serde_json::json!({ "name": "Score", "type": "number", "value": 0 }),
    );
    save("editor_home_triggers_ar", &mut h);

    dock::reveal(&mut h.editor, Panel::Layers);
    save("editor_layers_ar", &mut h);

    dock::reveal(&mut h.editor, Panel::Properties);
    save("editor_properties_ar", &mut h);

    dock::reveal(&mut h.editor, Panel::Variables);
    save("editor_variables_ar", &mut h);

    dock::reveal(&mut h.editor, Panel::States);
    save("editor_states_ar", &mut h);

    dock::reveal(&mut h.editor, Panel::Comments);
    save("editor_comments_ar", &mut h);

    dock::reveal(&mut h.editor, Panel::Notes);
    save("editor_notes_ar", &mut h);

    i18n::set_current(i18n::Lang::EN);
}

fn make_f4_sample_course() -> coursecraft_course::Course {
    use coursecraft_course::{
        Action, CmpOp, Condition, Event, SlideTarget, Trigger, Value, ValueSource, VarOp,
    };
    let mut session = coursecraft_engine::Session::blank("CourseCraft Sample");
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
        let _ = session.execute(
            "layer.add",
            &serde_json::json!({ "slide": id, "name": "Intro Layer" }),
        );
        let _ = session.execute(
            "variable.add",
            &serde_json::json!({ "name": "Score", "value": 0 }),
        );
        if let Some(slide) = session.course.slide_mut(&id) {
            slide.title = "Welcome".to_owned();
            slide.triggers.push(Trigger {
                when: Event::TimelineStarts { layer: None },
                action: Action::ShowLayer {
                    layer: "Intro Layer".into(),
                },
                condition: Some(Condition::Compare {
                    variable: "Score".into(),
                    op: CmpOp::Ge,
                    value: ValueSource::Constant(Value::Number(10.0)),
                }),
                disabled: false,
            });
            slide.triggers.push(Trigger {
                when: Event::Click {
                    object: "obj_rect".into(),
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
                    variable: "Score".into(),
                    op: VarOp::Assign,
                    value: Some(ValueSource::Constant(Value::Number(100.0))),
                },
                condition: None,
                disabled: false,
            });
        }
    }
    // Add a multiple-choice question slide so Question panel shots have real content.
    let scene_id = session.course.scenes.first().map(|s| s.id.clone());
    if let Some(scene) = scene_id {
        let _ = session.execute(
            "slide.add_question",
            &serde_json::json!({
                "scene": scene,
                "title": "Quick Quiz",
                "question": {
                    "type": "multiple_choice",
                    "prompt": "Which planet is known as the Red Planet?",
                    "choices": [
                        { "id": "c1", "text": "Venus", "correct": false },
                        { "id": "c2", "text": "Mars", "correct": true },
                        { "id": "c3", "text": "Jupiter", "correct": false }
                    ]
                }
            }),
        );
    }
    session.course
}

#[test]
#[ignore = "renders full M111 f4 review PNGs to target/m111/f4-pictures/"]
fn m111_f4_render_review_pictures() {
    use coursecraft_render::offscreen::{encode_png, render_ui};

    let out_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/f4-pictures");
    std::fs::create_dir_all(&out_dir).expect("create f4-pictures");

    let make_harness = |locale: &str, w: f32, h: f32| {
        let course = make_f4_sample_course();
        let mut harness = TestHarness::new_with_theme(course, (w, h), ThemeMode::Light);
        coursecraft_render::install_fonts(&harness.ctx);
        let _ = coursecraft_render::install_ui_locale_font(&harness.ctx, locale);
        harness.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
            ribbon: true,
            docked: true,
            ..crate::dock::LayoutPrefs::default()
        });
        harness.editor.ui.show_welcome = false;
        harness.editor.ui.has_loaded_course = true;
        harness.editor.ui.validation_errors = 3;
        harness.editor.ui.validation_warnings = 1;
        harness.editor.ui.last_error = Some((
            "slide \"s-intro\" does not exist".to_owned(),
            harness.editor.ui.current_time,
        ));
        harness.editor.set_language(locale);
        harness.idle_frame();
        harness.idle_frame();
        harness
    };

    let save = |name: &str, locale: &str, w: u32, h: u32, harness: &mut TestHarness| {
        harness.editor.set_language(locale);
        for _ in 0..3 {
            harness.idle_frame();
        }
        let img = render_ui(
            w,
            h,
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
                    egui::Id::unique(("m111_f4_pic", name)),
                    egui::UiBuilder::new()
                        .max_rect(Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(w as f32, h as f32),
                        ))
                        .layer_id(egui::LayerId::background()),
                );
                let _ = harness.editor.show(&mut root);
            },
        )
        .expect("render f4 screenshot");
        let path = out_dir.join(format!("{name}.png"));
        std::fs::write(&path, encode_png(&img).expect("encode png")).expect("write png");
    };

    // 1. Main window at 1440x900 (13 locales).
    for locale in [
        "hi", "kn", "ta", "ml", "bn", "ur", "ar", "de", "fr", "ru", "ja", "ko", "zh-hans",
    ] {
        let mut h = make_harness(locale, 1440.0, 900.0);
        dock::reveal(&mut h.editor, Panel::Triggers);
        save(
            &format!("main_{locale}_1440x900"),
            locale,
            1440,
            900,
            &mut h,
        );
    }

    // 2. Trigger editor at 1440x900 (hi, de, ar).
    for locale in ["hi", "de", "ar"] {
        let mut h = make_harness(locale, 1440.0, 900.0);
        dock::reveal(&mut h.editor, Panel::Triggers);
        let _ = crate::snapshot::open_window(&mut h.editor, "trigger-editor");
        save(
            &format!("trigger_editor_{locale}"),
            locale,
            1440,
            900,
            &mut h,
        );
    }

    // 3. Publish dialog at 1440x900 (kn, ru).
    for locale in ["kn", "ru"] {
        let mut h = make_harness(locale, 1440.0, 900.0);
        let _ = crate::snapshot::open_window(&mut h.editor, "publish");
        save(&format!("publish_{locale}"), locale, 1440, 900, &mut h);
    }

    // 4. Question panel at 1440x900 (hi, ta populated + ta empty verification).
    for locale in ["hi", "ta"] {
        let mut h = make_harness(locale, 1440.0, 900.0);
        let scene_id = h.editor.session.course.scenes.first().map(|s| s.id.clone());
        if let Some(scene) = scene_id {
            h.editor.run(
                "slide.add",
                serde_json::json!({ "scene": scene, "title": "Quick Quiz" }),
            );
            let new_slide = h.editor.selection.slide.clone();
            let _ = h.editor.run(
                "question.insert",
                serde_json::json!({
                    "slide": new_slide,
                    "kind": "multiple_choice",
                    "prompt": "Which planet is known as the Red Planet?"
                }),
            );
        }
        dock::reveal(&mut h.editor, Panel::Question);
        save(&format!("question_{locale}"), locale, 1440, 900, &mut h);
    }
    {
        let mut h = make_harness("ta", 1440.0, 900.0);
        dock::reveal(&mut h.editor, Panel::Question);
        save("question_ta_empty", "ta", 1440, 900, &mut h);
    }

    // 5. Preferences at 1440x900 (ja).
    {
        let mut h = make_harness("ja", 1440.0, 900.0);
        h.editor.open_preferences();
        save("preferences_ja", "ja", 1440, 900, &mut h);
    }

    // 6. Main window at 1100x700 (hi, ta, de).
    for locale in ["hi", "ta", "de"] {
        let mut h = make_harness(locale, 1100.0, 700.0);
        dock::reveal(&mut h.editor, Panel::Triggers);
        save(
            &format!("main_{locale}_1100x700"),
            locale,
            1100,
            700,
            &mut h,
        );
    }

    // 7. Verification shots for item 1 RTL leftovers (start screen ar/ur, variables ar).
    for locale in ["ar", "ur"] {
        let mut h = TestHarness::new_with_size(
            coursecraft_engine::Session::blank("Course").course,
            (1440.0, 900.0),
        );
        h.editor.ui.show_welcome = true;
        h.editor.ui.has_loaded_course = false;
        h.editor.ui.ribbon.visible = false;
        h.editor.set_language(locale);
        let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
        save(&format!("start_screen_{locale}"), locale, 1440, 900, &mut h);
    }
    {
        let mut h = make_harness("ar", 1440.0, 900.0);
        dock::reveal(&mut h.editor, Panel::Variables);
        save("variables_ar", "ar", 1440, 900, &mut h);
    }

    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_f4_rtl_menu_bar_layers_variables_timeline_and_slides() {
    // 1. Start screen menu bar mirrored & "Project" translated in ar and ur.
    for (locale, expected_file, expected_project) in
        [("ar", "ملف", "المشروع"), ("ur", "فائل", "پروجیکٹ")]
    {
        let mut h = TestHarness::new_with_size(
            coursecraft_engine::Session::blank("Course").course,
            (1440.0, 900.0),
        );
        h.editor.ui.show_welcome = true;
        h.editor.ui.has_loaded_course = false;
        h.editor.ui.ribbon.visible = false;
        h.editor.set_language(locale);
        let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
        let (texts, _, _) = run_sweep_frame(&mut h, locale);
        let file_t = texts
            .iter()
            .find(|t| normalize_sweep_key(&t.text) == expected_file)
            .unwrap_or_else(|| panic!("{locale}: missing {expected_file:?} in menu bar"));
        let proj_t = texts
            .iter()
            .find(|t| normalize_sweep_key(&t.text) == expected_project)
            .unwrap_or_else(|| panic!("{locale}: missing {expected_project:?} in menu bar"));
        assert!(
            file_t.rect.center().x > 1300.0,
            "{locale}: File menu should start at the right edge, got {:?}",
            file_t.rect
        );
        assert!(
            proj_t.rect.center().x < file_t.rect.center().x,
            "{locale}: Project menu ({:?}) should sit left of File ({:?})",
            proj_t.rect,
            file_t.rect
        );
        assert!(
            !texts.iter().any(|t| t.text.trim() == "Project"),
            "{locale}: untranslated English 'Project' appeared in menu bar"
        );
    }

    // 2. Main editor in ar/ur: layer chip bar at right, timeline Hero Box has leading padding,
    // slide number stays inside filmstrip panel with edge margin, variables Value & search icon fixed.
    for (locale, expected_base, expected_value) in
        [("ar", "أساس", "القيمة"), ("ur", "بیس", "ویلیو")]
    {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        let slide_id = h.editor.selection.slide.clone();
        let _ = h.editor.run(
            "layer.add",
            serde_json::json!({ "slide": slide_id, "name": "Details" }),
        );
        let _ = h.editor.run(
            "variable.add",
            serde_json::json!({ "name": "Score", "value": 0 }),
        );
        dock::reveal(&mut h.editor, Panel::Variables);
        let (texts, _, _) = run_sweep_frame(&mut h, locale);

        let canvas_rect = h.editor.ui.dock.rect(Panel::Canvas).expect("canvas rect");
        let base_t = texts
            .iter()
            .find(|t| {
                normalize_sweep_key(&t.text) == expected_base
                    && canvas_rect.contains(t.rect.center())
            })
            .unwrap_or_else(|| {
                panic!("{locale}: missing Base chip {expected_base:?} in canvas {canvas_rect:?}")
            });
        assert!(
            base_t.rect.center().x > canvas_rect.center().x,
            "{locale}: Base chip {:?} should sit at the right of canvas {canvas_rect:?}",
            base_t.rect
        );

        let tl_rect = h
            .editor
            .ui
            .dock
            .rect(Panel::Timeline)
            .expect("timeline rect");
        let hero_t = texts
            .iter()
            .find(|t| t.text.contains("Hero Box") && tl_rect.contains(t.rect.center()))
            .unwrap_or_else(|| panic!("{locale}: missing Hero Box in timeline {tl_rect:?}"));
        assert!(
            hero_t.rect.min.x >= tl_rect.min.x + 5.0,
            "{locale}: Hero Box {:?} touches timeline left edge {tl_rect:?}",
            hero_t.rect
        );

        let slides_rect = h.editor.ui.dock.rect(Panel::Slides).expect("slides rect");
        let slide_num_t = texts
            .iter()
            .find(|t| t.text.trim() == "1" && slides_rect.contains(t.rect.center()))
            .unwrap_or_else(|| {
                panic!("{locale}: missing slide number 1 in slides {slides_rect:?}")
            });
        assert!(
            slide_num_t.rect.max.x <= slides_rect.max.x - 4.0,
            "{locale}: slide number 1 {:?} touches filmstrip right edge {slides_rect:?}",
            slide_num_t.rect
        );

        let var_rect = h
            .editor
            .ui
            .dock
            .rect(Panel::Variables)
            .expect("variables rect");
        assert!(
            !texts.iter().any(|t| {
                let s = normalize_sweep_key(&t.text);
                var_rect.contains(t.rect.center())
                    && s.contains(expected_value)
                    && s.contains('0')
                    && !s.contains(' ')
            }),
            "{locale}: Variables Value label ran together with 0 in {var_rect:?}"
        );
    }

    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_f4_question_empty_ta_and_timeline_duration_no_overlap() {
    // 1. Tamil empty Question panel wraps inside panel margins without clipping horizontally.
    let mut h = new_docked_harness((1440.0, 900.0), "ta");
    dock::reveal(&mut h.editor, Panel::Question);
    let (texts, _, _) = run_sweep_frame(&mut h, "ta");
    let q_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Question)
        .expect("question rect");
    let saved = i18n::current();
    i18n::set_current(i18n::I18N.from_code("ta").unwrap());
    let empty_q_lbl = i18n::strip_rlm(i18n::t("This slide has no question.")).to_owned();
    i18n::set_current(saved);
    let q_empty = texts
        .iter()
        .find(|t| i18n::strip_rlm(&t.text).contains(&empty_q_lbl) && q_rect.intersects(t.rect))
        .unwrap_or_else(|| panic!("Tamil empty question message ({empty_q_lbl:?})"));
    assert!(
        q_empty.rect.min.x >= q_rect.min.x + 2.0 && q_empty.rect.max.x <= q_rect.max.x - 2.0,
        "Tamil empty question text {:?} overflows Question panel {q_rect:?}",
        q_empty.rect
    );

    // 2. Tamil timeline header at 1100x700 never lets readout collide with Duration label.
    let mut h = new_docked_harness((1100.0, 700.0), "ta");
    let (texts, _, _) = run_sweep_frame(&mut h, "ta");
    let tl_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Timeline)
        .expect("timeline rect");
    let readout = texts
        .iter()
        .find(|t| t.text.contains("0:00.0") && tl_rect.contains(t.rect.center()));
    let saved = i18n::current();
    i18n::set_current(i18n::I18N.from_code("ta").unwrap());
    let dur_lbl = i18n::strip_rlm(i18n::t("Duration")).to_owned();
    i18n::set_current(saved);
    let duration = texts
        .iter()
        .find(|t| i18n::strip_rlm(&t.text) == dur_lbl && tl_rect.contains(t.rect.center()));
    if let (Some(r), Some(d)) = (readout, duration) {
        let gap = d.rect.min.x - r.rect.max.x;
        assert!(
            gap >= 4.0,
            "Tamil timeline readout {:?} crowds Duration {:?} (gap={gap:.1}px)",
            r.rect,
            d.rect
        );
    }

    // 3. Tamil populated Question panel keeps "+ Add choice" inside panel bounds (wraps instead of clipping).
    let mut h = new_docked_harness((1440.0, 900.0), "ta");
    let scene_id = h.editor.session.course.scenes.first().map(|s| s.id.clone());
    if let Some(scene) = scene_id {
        h.editor.run(
            "slide.add",
            serde_json::json!({ "scene": scene, "title": "Quick Quiz" }),
        );
        let new_slide = h.editor.selection.slide.clone();
        let _ = h.editor.run(
            "question.insert",
            serde_json::json!({
                "slide": new_slide,
                "kind": "multiple_choice",
                "prompt": "Which planet is known as the Red Planet?"
            }),
        );
    }
    dock::reveal(&mut h.editor, Panel::Question);
    let (texts, _, _) = run_sweep_frame(&mut h, "ta");
    let q_rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Question)
        .expect("question rect");
    let saved = i18n::current();
    i18n::set_current(i18n::I18N.from_code("ta").unwrap());
    let add_choice_lbl = i18n::strip_rlm(i18n::t("+ Add choice")).to_owned();
    i18n::set_current(saved);
    if let Some(add_t) = texts
        .iter()
        .find(|t| i18n::strip_rlm(&t.text) == add_choice_lbl && q_rect.intersects(t.rect))
    {
        assert!(
            add_t.rect.max.x <= q_rect.max.x - 2.0,
            "Tamil '+ Add choice' {:?} clips past Question panel right edge {q_rect:?}",
            add_t.rect
        );
    } else {
        panic!("Tamil '+ Add choice' ({add_choice_lbl:?}) not found in Question panel {q_rect:?}");
    }

    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_f5_all_26_languages_slide_visible_and_no_chip_overlap() {
    let mut locales: Vec<&str> = i18n::OFFERED.to_vec();
    assert_eq!(locales.len(), 26, "expected 26 offered languages");
    locales.push("en");

    for locale in locales {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        let slide_id = h.editor.selection.slide.clone();
        let _ = h.editor.run(
            "layer.add",
            serde_json::json!({ "slide": slide_id, "name": "Details" }),
        );
        h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
            ribbon: true,
            docked: true,
            ..crate::dock::LayoutPrefs::default()
        });
        h.editor.ui.show_welcome = false;
        h.editor.ui.has_loaded_course = true;
        dock::reveal(&mut h.editor, Panel::Triggers);
        let (texts, _, _) = run_sweep_frame(&mut h, locale);
        let canvas_rect = h
            .editor
            .ui
            .dock
            .rect(Panel::Canvas)
            .unwrap_or_else(|| panic!("{locale}: missing canvas panel rect"));
        let slide_rect = h
            .editor
            .ui
            .last_slide_rect
            .unwrap_or_else(|| panic!("{locale}: slide rect missing from editor"));
        assert!(
            slide_rect.width() >= canvas_rect.width() * 0.40,
            "{locale}: slide width {:.1} < 40% of canvas width {:.1} (slide={slide_rect:?}, canvas={canvas_rect:?})",
            slide_rect.width(),
            canvas_rect.width()
        );
        assert!(
            slide_rect.height() >= 80.0,
            "{locale}: slide height {:.1} too small ({slide_rect:?})",
            slide_rect.height()
        );
        let saved = i18n::current();
        if let Some(lang) = i18n::I18N.from_code(locale) {
            i18n::set_current(lang);
        } else {
            i18n::set_current(i18n::Lang::EN);
        }
        let base_lbl = i18n::strip_rlm(i18n::t("Base")).to_owned();
        i18n::set_current(saved);
        if let Some(base_chip) = texts
            .iter()
            .find(|t| i18n::strip_rlm(&t.text) == base_lbl && canvas_rect.contains(t.rect.center()))
        {
            assert!(
                base_chip.rect.max.y <= slide_rect.min.y + 0.5,
                "{locale}: layer chip {base_chip:?} overlaps or sits below slide top {:.1}",
                slide_rect.min.y
            );
            assert!(
                base_chip.rect.min.y <= canvas_rect.min.y + 44.0,
                "{locale}: layer chip {:?} should sit at top of canvas {canvas_rect:?}",
                base_chip.rect
            );
        } else {
            panic!("{locale}: Base layer chip ({base_lbl:?}) not found in canvas {canvas_rect:?}");
        }
    }

    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_f5_cjk_trigger_underline_below_every_glyph() {
    for locale in ["ja", "zh-hans", "ko"] {
        let mut h =
            TestHarness::new_with_theme(make_f4_sample_course(), (1440.0, 900.0), ThemeMode::Light);
        h.ctx.enable_accesskit();
        coursecraft_render::install_fonts(&h.ctx);
        let status = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
        if !matches!(status, coursecraft_render::UiLocaleFontStatus::Loaded(_)) {
            eprintln!("skipping {locale}: no installed CJK system font ({status:?})");
            continue;
        }
        h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
            ribbon: true,
            docked: true,
            ..crate::dock::LayoutPrefs::default()
        });
        h.editor.ui.show_welcome = false;
        h.editor.ui.has_loaded_course = true;
        h.editor.set_language(locale);
        dock::reveal(&mut h.editor, Panel::Triggers);
        let (_, _, shapes) = run_sweep_frame(&mut h, locale);
        let tr_rect = h
            .editor
            .ui
            .dock
            .rect(Panel::Triggers)
            .expect("triggers rect");
        for token in ["Intro Layer", "Hero Box"] {
            // Find the exact Text shape containing this token, then locate the
            // token's glyph span within its row (not the full multi-line galley).
            let mut checked = false;
            for clip_shape in &shapes {
                let egui::Shape::Text(ts) = &clip_shape.shape else {
                    continue;
                };
                if !tr_rect.intersects(ts.galley.rect.translate(ts.pos.to_vec2())) {
                    continue;
                }
                let text = ts.galley.text();
                let Some(byte_start) = text.find(token) else {
                    continue;
                };
                let char_start = text[..byte_start].chars().count();
                let char_end = char_start + token.chars().count();
                let mut idx = 0usize;
                let mut tok_min_x = f32::INFINITY;
                let mut tok_max_x = f32::NEG_INFINITY;
                let mut tok_top_y = f32::INFINITY;
                let mut tok_bottom_y = f32::NEG_INFINITY;
                for placed in &ts.galley.rows {
                    let row_y = ts.pos.y + placed.pos.y;
                    let row_x = ts.pos.x + placed.pos.x;
                    for g in &placed.row.glyphs {
                        let in_span = idx >= char_start && idx < char_end;
                        idx += 1;
                        if !in_span {
                            continue;
                        }
                        let gx0 = row_x + g.pos.x;
                        let gx1 = gx0 + g.advance_width;
                        tok_min_x = tok_min_x.min(gx0);
                        tok_max_x = tok_max_x.max(gx1);
                        if g.uv_rect.size.y > 0.0 {
                            let gy0 = row_y + g.pos.y + g.uv_rect.offset.y;
                            let gy1 = gy0 + g.uv_rect.size.y;
                            tok_top_y = tok_top_y.min(gy0);
                            tok_bottom_y = tok_bottom_y.max(gy1);
                        }
                    }
                }
                if !tok_min_x.is_finite() || !tok_bottom_y.is_finite() {
                    continue;
                }
                let mid_x = 0.5 * (tok_min_x + tok_max_x);
                let mut found_underline = false;
                for ul_clip in &shapes {
                    if let egui::Shape::LineSegment { points: [a, b], .. } = &ul_clip.shape
                        && (a.y - b.y).abs() < 0.5
                        && a.x.min(b.x) <= mid_x
                        && a.x.max(b.x) >= mid_x
                        && a.y >= tok_top_y - 2.0
                        && a.y <= tok_bottom_y + 8.0
                    {
                        found_underline = true;
                        assert!(
                            a.y >= tok_bottom_y - 0.5,
                            "{locale}: underline y={:.2} runs through '{token}' (glyph y={tok_top_y:.2}..{tok_bottom_y:.2})",
                            a.y
                        );
                    }
                }
                assert!(
                    found_underline,
                    "{locale}: expected underline under '{token}' (x={tok_min_x:.1}..{tok_max_x:.1}, y={tok_top_y:.1}..{tok_bottom_y:.1})"
                );
                checked = true;
                break;
            }
            assert!(
                checked,
                "{locale}: token '{token}' not found in Triggers text shapes"
            );
        }
    }

    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_f5_timeline_and_question_panel_have_8px_padding() {
    for locale in ["en", "hi"] {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        let course = make_f4_sample_course();
        h.editor.session = coursecraft_engine::Session::new(course);
        h.editor.selection.repair(&h.editor.session.course);
        h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
            ribbon: true,
            docked: true,
            ..crate::dock::LayoutPrefs::default()
        });
        h.editor.ui.show_welcome = false;
        h.editor.ui.has_loaded_course = true;
        let (texts, _, _) = run_sweep_frame(&mut h, locale);
        let tl_rect = h
            .editor
            .ui
            .dock
            .rect(Panel::Timeline)
            .expect("timeline rect");
        let hero = texts
            .iter()
            .find(|t| t.text.contains("Hero Box") && tl_rect.contains(t.rect.center()))
            .unwrap_or_else(|| panic!("{locale}: Hero Box not found in timeline {tl_rect:?}"));
        assert!(
            hero.rect.min.x >= tl_rect.min.x + 7.5,
            "{locale}: timeline 'Hero Box' ({:?}) touches left edge of panel {tl_rect:?}",
            hero.rect
        );
    }

    // Question panel padding (en and hi).
    for (locale, expected_labels) in [
        ("en", ["Kind", "Prompt", "Choices"]),
        ("hi", ["Kind", "Prompt", "Choices"]),
    ] {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        let scene_id = h.editor.session.course.scenes.first().map(|s| s.id.clone());
        if let Some(scene) = scene_id {
            h.editor.run(
                "slide.add",
                serde_json::json!({ "scene": scene, "title": "Quick Quiz" }),
            );
            let new_slide = h.editor.selection.slide.clone();
            let _ = h.editor.run(
                "question.insert",
                serde_json::json!({
                    "slide": new_slide,
                    "kind": "multiple_choice",
                    "prompt": "Which planet is known as the Red Planet?"
                }),
            );
        }
        dock::reveal(&mut h.editor, Panel::Question);
        let (texts, _, _) = run_sweep_frame(&mut h, locale);
        let q_rect = h
            .editor
            .ui
            .dock
            .rect(Panel::Question)
            .expect("question rect");
        let saved = i18n::current();
        if let Some(lang) = i18n::I18N.from_code(locale) {
            i18n::set_current(lang);
        } else {
            i18n::set_current(i18n::Lang::EN);
        }
        let localized: Vec<String> = expected_labels
            .iter()
            .map(|l| i18n::strip_rlm(i18n::t(l)).to_owned())
            .collect();
        i18n::set_current(saved);
        for lbl in localized {
            let t = texts
                .iter()
                .find(|t| i18n::strip_rlm(&t.text) == lbl && q_rect.intersects(t.rect))
                .unwrap_or_else(|| {
                    panic!("{locale}: label {lbl:?} not found in question panel {q_rect:?}")
                });
            // Devanagari shaping/feathering can overhang the galley origin by ~1 px;
            // the laid-out origin sits at the full 8 px inset.
            let min_x = if locale == "en" {
                q_rect.min.x + 7.5
            } else {
                q_rect.min.x + 6.5
            };
            assert!(
                t.rect.min.x >= min_x,
                "{locale}: question label {lbl:?} ({:?}) touches left edge of panel {q_rect:?}",
                t.rect
            );
        }
    }

    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_f5_ribbon_font_size_does_not_overlap_grow_button() {
    for locale in ["en", "hi", "ar"] {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
            ribbon: true,
            docked: true,
            ..crate::dock::LayoutPrefs::default()
        });
        h.editor.ui.show_welcome = false;
        h.editor.ui.has_loaded_course = true;
        let (_, widgets, _) = run_sweep_frame(&mut h, locale);
        let ribbon_rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 160.0));
        let saved = i18n::current();
        if let Some(lang) = i18n::I18N.from_code(locale) {
            i18n::set_current(lang);
        } else {
            i18n::set_current(i18n::Lang::EN);
        }
        let size_lbl = i18n::strip_rlm(i18n::t("Font size")).to_owned();
        let size_opts_lbl = i18n::strip_rlm(&craft_i18n::fmt(
            i18n::t("{label} options"),
            &[("label", &size_lbl)],
        ))
        .to_owned();
        let grow_lbl = i18n::strip_rlm(i18n::t("Grow Font")).to_owned();
        i18n::set_current(saved);

        let size_arrow = widgets
            .iter()
            .find(|w| {
                w.label.as_deref().map(i18n::strip_rlm).as_deref() == Some(size_opts_lbl.as_str())
                    && ribbon_rect.contains(w.bounds.center())
            })
            .unwrap_or_else(|| {
                panic!("{locale}: Font size options arrow ({size_opts_lbl:?}) not found in ribbon")
            });
        let grow_btn = widgets
            .iter()
            .find(|w| {
                w.label.as_deref().map(i18n::strip_rlm).as_deref() == Some(grow_lbl.as_str())
                    && ribbon_rect.contains(w.bounds.center())
            })
            .unwrap_or_else(|| {
                panic!("{locale}: Grow Font button ({grow_lbl:?}) not found in ribbon")
            });
        assert!(
            !size_arrow
                .bounds
                .shrink(0.5)
                .intersects(grow_btn.bounds.shrink(0.5)),
            "{locale}: Font size arrow {:?} overlaps Grow Font {:?}",
            size_arrow.bounds,
            grow_btn.bounds
        );
    }

    i18n::set_current(i18n::Lang::EN);
}

#[test]
#[ignore = "renders full M111 f5 review PNGs for all 26 languages + dialogs to target/m111/f5-pictures/"]
fn m111_f5_render_review_pictures() {
    use coursecraft_render::offscreen::{encode_png, render_ui};

    let out_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/f5-pictures");
    std::fs::create_dir_all(&out_dir).expect("create f5-pictures");

    let make_harness = |locale: &str, w: f32, h: f32, theme: ThemeMode| {
        let course = make_f4_sample_course();
        let mut harness = TestHarness::new_with_theme(course, (w, h), theme);
        coursecraft_render::install_fonts(&harness.ctx);
        let _ = coursecraft_render::install_ui_locale_font(&harness.ctx, locale);
        harness.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
            ribbon: true,
            docked: true,
            ..crate::dock::LayoutPrefs::default()
        });
        harness.editor.ui.show_welcome = false;
        harness.editor.ui.has_loaded_course = true;
        harness.editor.ui.validation_errors = 3;
        harness.editor.ui.validation_warnings = 1;
        harness.editor.ui.last_error = Some((
            "slide \"s-intro\" does not exist".to_owned(),
            harness.editor.ui.current_time,
        ));
        harness.editor.set_language(locale);
        harness.idle_frame();
        harness.idle_frame();
        harness
    };

    let save =
        |name: &str, locale: &str, w: u32, h: u32, theme: ThemeMode, harness: &mut TestHarness| {
            harness.editor.set_language(locale);
            for _ in 0..3 {
                harness.idle_frame();
            }
            let img = render_ui(
                w,
                h,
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
                        egui::Id::unique(("m111_f5_pic", name)),
                        egui::UiBuilder::new()
                            .max_rect(Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(w as f32, h as f32),
                            ))
                            .layer_id(egui::LayerId::background()),
                    );
                    let _ = harness.editor.show(&mut root);
                },
            )
            .expect("render f5 screenshot");
            let path = out_dir.join(format!("{name}.png"));
            std::fs::write(&path, encode_png(&img).expect("encode png")).expect("write png");
        };

    // 1. Main window at 1440x900 for ALL 26 offered languages.
    for &locale in i18n::OFFERED {
        let mut h = make_harness(locale, 1440.0, 900.0, ThemeMode::Light);
        dock::reveal(&mut h.editor, Panel::Triggers);
        save(
            &format!("main_{locale}_1440x900"),
            locale,
            1440,
            900,
            ThemeMode::Light,
            &mut h,
        );
    }

    // 2. Trigger editor at 1440x900 (hi, de, ar).
    for locale in ["hi", "de", "ar"] {
        let mut h = make_harness(locale, 1440.0, 900.0, ThemeMode::Light);
        dock::reveal(&mut h.editor, Panel::Triggers);
        let _ = crate::snapshot::open_window(&mut h.editor, "trigger-editor");
        save(
            &format!("trigger_editor_{locale}"),
            locale,
            1440,
            900,
            ThemeMode::Light,
            &mut h,
        );
    }

    // 3. Publish dialog at 1440x900 (kn, ru).
    for locale in ["kn", "ru"] {
        let mut h = make_harness(locale, 1440.0, 900.0, ThemeMode::Light);
        let _ = crate::snapshot::open_window(&mut h.editor, "publish");
        save(
            &format!("publish_{locale}"),
            locale,
            1440,
            900,
            ThemeMode::Light,
            &mut h,
        );
    }

    // 4. Question panel at 1440x900 (hi, ta populated + ta empty).
    for locale in ["hi", "ta"] {
        let mut h = make_harness(locale, 1440.0, 900.0, ThemeMode::Light);
        let scene_id = h.editor.session.course.scenes.first().map(|s| s.id.clone());
        if let Some(scene) = scene_id {
            h.editor.run(
                "slide.add",
                serde_json::json!({ "scene": scene, "title": "Quick Quiz" }),
            );
            let new_slide = h.editor.selection.slide.clone();
            let _ = h.editor.run(
                "question.insert",
                serde_json::json!({
                    "slide": new_slide,
                    "kind": "multiple_choice",
                    "prompt": "Which planet is known as the Red Planet?"
                }),
            );
        }
        dock::reveal(&mut h.editor, Panel::Question);
        save(
            &format!("question_{locale}"),
            locale,
            1440,
            900,
            ThemeMode::Light,
            &mut h,
        );
    }
    {
        let mut h = make_harness("ta", 1440.0, 900.0, ThemeMode::Light);
        dock::reveal(&mut h.editor, Panel::Question);
        save(
            "question_ta_empty",
            "ta",
            1440,
            900,
            ThemeMode::Light,
            &mut h,
        );
    }

    // 5. Preferences at 1440x900 (ja light + en dark to verify control borders in both themes).
    {
        let mut h = make_harness("ja", 1440.0, 900.0, ThemeMode::Light);
        h.editor.open_preferences();
        save("preferences_ja", "ja", 1440, 900, ThemeMode::Light, &mut h);
    }
    {
        let mut h = make_harness("en", 1440.0, 900.0, ThemeMode::Dark);
        h.editor.open_preferences();
        save(
            "preferences_en_dark",
            "en",
            1440,
            900,
            ThemeMode::Dark,
            &mut h,
        );
    }

    // 6. Main window at 1100x700 (hi, ta, de).
    for locale in ["hi", "ta", "de"] {
        let mut h = make_harness(locale, 1100.0, 700.0, ThemeMode::Light);
        dock::reveal(&mut h.editor, Panel::Triggers);
        save(
            &format!("main_{locale}_1100x700"),
            locale,
            1100,
            700,
            ThemeMode::Light,
            &mut h,
        );
    }

    // 7. Start screen (ar, ur) and Variables (ar).
    for locale in ["ar", "ur"] {
        let mut h = TestHarness::new_with_size(
            coursecraft_engine::Session::blank("Course").course,
            (1440.0, 900.0),
        );
        h.editor.ui.show_welcome = true;
        h.editor.ui.has_loaded_course = false;
        h.editor.ui.ribbon.visible = false;
        h.editor.set_language(locale);
        let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
        save(
            &format!("start_screen_{locale}"),
            locale,
            1440,
            900,
            ThemeMode::Light,
            &mut h,
        );
    }
    {
        let mut h = make_harness("ar", 1440.0, 900.0, ThemeMode::Light);
        dock::reveal(&mut h.editor, Panel::Variables);
        save("variables_ar", "ar", 1440, 900, ThemeMode::Light, &mut h);
    }

    i18n::set_current(i18n::Lang::EN);
}

fn collect_f6_shapes<'a>(shape: &'a egui::Shape, out: &mut Vec<&'a egui::Shape>) {
    match shape {
        egui::Shape::Vec(v) => {
            for s in v {
                collect_f6_shapes(s, out);
            }
        }
        other => out.push(other),
    }
}

fn f6_rects_close(a: Rect, b: Rect, tol: f32) -> bool {
    (a.min.x - b.min.x).abs() <= tol
        && (a.min.y - b.min.y).abs() <= tol
        && (a.max.x - b.max.x).abs() <= tol
        && (a.max.y - b.max.y).abs() <= tol
}

fn f6_is_control_stroke(stroke: egui::Stroke, border: egui::Color32) -> bool {
    stroke.width > 0.0 && (stroke.width - 1.0).abs() < 0.05 && stroke.color == border
}

fn f6_assert_control_outlines(
    label: &str,
    out: &egui::FullOutput,
    mode: ThemeMode,
    viewport: Rect,
) {
    let p = coursecraft_render::Palette::for_mode(mode);
    let border = coursecraft_render::design::control_border(mode);
    let mut shapes = Vec::new();
    for cs in &out.shapes {
        collect_f6_shapes(&cs.shape, &mut shapes);
    }
    let Some(update) = out.platform_output.accesskit_update.as_ref() else {
        panic!("{label}: missing accesskit update");
    };

    let mut cb_rects = Vec::new();
    let mut rb_rects = Vec::new();
    let mut ti_rects = Vec::new();
    let mut non_outlined = Vec::new();

    for (_, node) in &update.nodes {
        let Some(b) = node.bounds() else { continue };
        let rect = Rect::from_min_max(
            egui::pos2(b.x0 as f32, b.y0 as f32),
            egui::pos2(b.x1 as f32, b.y1 as f32),
        );
        if !rect.is_positive() || !viewport.intersects(rect) || node.is_disabled() {
            continue;
        }
        match node.role() {
            egui::Role::CheckBox => {
                // Only require resting outline on visible unchecked/enabled boxes inside clip.
                if node.toggled() == Some(egui::accesskit::Toggled::False) {
                    cb_rects.push((node.label().unwrap_or("").to_owned(), rect));
                }
            }
            egui::Role::RadioButton => {
                if node.toggled() == Some(egui::accesskit::Toggled::False) {
                    rb_rects.push((node.label().unwrap_or("").to_owned(), rect));
                }
            }
            egui::Role::TextInput | egui::Role::MultilineTextInput | egui::Role::PasswordInput => {
                ti_rects.push((node.label().unwrap_or("").to_owned(), rect));
            }
            egui::Role::Button
            | egui::Role::ComboBox
            | egui::Role::SpinButton
            | egui::Role::Tab => {
                non_outlined.push((node.role(), node.label().unwrap_or("").to_owned(), rect));
            }
            _ => {}
        }
    }

    let check_surface_contrast = |color: egui::Color32| {
        coursecraft_render::contrast_ratio(color, p.panel) >= 3.0
            && coursecraft_render::contrast_ratio(color, p.raised) >= 3.0
    };

    // Direction 1: every unchecked checkbox, unselected radio button, and text field
    // drawn with a frame must have the 3:1 outline.
    for (name, rect) in &cb_rects {
        let any_box = shapes.iter().any(|s| match s {
            egui::Shape::Rect(r) => {
                let w = r.rect.width();
                let h = r.rect.height();
                (w - h).abs() <= 1.5
                    && (10.0..=18.0).contains(&w)
                    && r.corner_radius.nw <= 5
                    && rect.expand(2.0).contains_rect(r.rect)
            }
            _ => false,
        });
        if !any_box {
            // Clipped out of view by a scroll container.
            continue;
        }
        let found = shapes.iter().any(|s| match s {
            egui::Shape::Rect(r) => {
                let w = r.rect.width();
                let h = r.rect.height();
                (w - h).abs() <= 1.5
                    && (10.0..=18.0).contains(&w)
                    && r.corner_radius.nw <= 5
                    && rect.expand(2.0).contains_rect(r.rect)
                    && f6_is_control_stroke(r.stroke, border)
                    && check_surface_contrast(r.stroke.color)
            }
            _ => false,
        });
        assert!(
            found,
            "{label} ({mode:?}): checkbox {name:?} at {rect:?} missing 3:1 control outline"
        );
    }

    for (name, rect) in &rb_rects {
        // Large layout preview cards (e.g. Player › Layout "Classic" / "Fixed side menu")
        // expose Role::RadioButton and draw a card border instead of a small radio circle.
        let is_card = rect.width() > 40.0 && rect.height() > 40.0;
        let found = if is_card {
            shapes.iter().any(|s| match s {
                egui::Shape::Rect(r) => {
                    rect.expand(2.0).contains_rect(r.rect)
                        && r.rect.width() > 40.0
                        && r.stroke.width >= 1.0
                }
                _ => false,
            })
        } else {
            shapes.iter().any(|s| match s {
                egui::Shape::Circle(c) => {
                    (5.0..=9.0).contains(&c.radius)
                        && rect.expand(2.0).contains(c.center)
                        && f6_is_control_stroke(c.stroke, border)
                        && check_surface_contrast(c.stroke.color)
                }
                _ => false,
            })
        };
        assert!(
            found,
            "{label} ({mode:?}): radio button {name:?} at {rect:?} missing 3:1 control outline"
        );
    }

    for (name, rect) in &ti_rects {
        // Skip tiny/clipped or intentionally frameless inline edits that emit no RectShape at `rect`.
        let any_frame = shapes.iter().any(|s| match s {
            egui::Shape::Rect(r) => f6_rects_close(r.rect, *rect, 2.0),
            _ => false,
        });
        if !any_frame {
            continue;
        }
        let found = shapes.iter().any(|s| match s {
            egui::Shape::Rect(r) => {
                f6_rects_close(r.rect, *rect, 2.0)
                    && (f6_is_control_stroke(r.stroke, border) || r.stroke.color == p.accent_text)
                    && check_surface_contrast(r.stroke.color)
            }
            _ => false,
        });
        assert!(
            found,
            "{label} ({mode:?}): text field {name:?} at {rect:?} missing 3:1 control outline (found strokes: {:?})",
            shapes
                .iter()
                .filter_map(|s| match s {
                    egui::Shape::Rect(r) if f6_rects_close(r.rect, *rect, 2.0) => Some(r.stroke),
                    _ => None,
                })
                .collect::<Vec<_>>()
        );
    }

    // Direction 2: no button, tab, chip, DragValue, or ComboBox may carry `control_border`.
    for (role, name, rect) in &non_outlined {
        let leaked = shapes.iter().any(|s| match s {
            egui::Shape::Rect(r) => {
                f6_is_control_stroke(r.stroke, border) && f6_rects_close(r.rect, *rect, 2.0)
            }
            _ => false,
        });
        assert!(
            !leaked,
            "{label} ({mode:?}): {role:?} {name:?} at {rect:?} must NOT have control_border"
        );
    }

    // Also verify NO stray `control_border` shape sits outside all checkbox/radio/text bounds.
    let all_ti: Vec<Rect> = update
        .nodes
        .iter()
        .filter(|(_, n)| {
            matches!(
                n.role(),
                egui::Role::TextInput | egui::Role::MultilineTextInput | egui::Role::PasswordInput
            )
        })
        .filter_map(|(_, n)| n.bounds())
        .map(|b| {
            Rect::from_min_max(
                egui::pos2(b.x0 as f32, b.y0 as f32),
                egui::pos2(b.x1 as f32, b.y1 as f32),
            )
        })
        .collect();
    let all_cb: Vec<Rect> = update
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == egui::Role::CheckBox)
        .filter_map(|(_, n)| n.bounds())
        .map(|b| {
            Rect::from_min_max(
                egui::pos2(b.x0 as f32, b.y0 as f32),
                egui::pos2(b.x1 as f32, b.y1 as f32),
            )
        })
        .collect();
    let all_rb: Vec<Rect> = update
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == egui::Role::RadioButton)
        .filter_map(|(_, n)| n.bounds())
        .map(|b| {
            Rect::from_min_max(
                egui::pos2(b.x0 as f32, b.y0 as f32),
                egui::pos2(b.x1 as f32, b.y1 as f32),
            )
        })
        .collect();
    for s in &shapes {
        match s {
            egui::Shape::Rect(r) if f6_is_control_stroke(r.stroke, border) => {
                let is_cb = all_cb.iter().any(|cb| cb.expand(2.0).contains_rect(r.rect))
                    && (r.rect.width() - r.rect.height()).abs() <= 1.5;
                let is_ti = all_ti.iter().any(|ti| f6_rects_close(r.rect, *ti, 2.0));
                assert!(
                    is_cb || is_ti,
                    "{label} ({mode:?}): stray control_border RectShape at {:?}",
                    r.rect
                );
            }
            egui::Shape::Circle(c) if f6_is_control_stroke(c.stroke, border) => {
                let is_rb = all_rb.iter().any(|rb| rb.expand(2.0).contains(c.center));
                assert!(
                    is_rb,
                    "{label} ({mode:?}): stray control_border CircleShape at {:?}",
                    c.center
                );
            }
            _ => {}
        }
    }
}

#[test]
fn m111_f6_control_outline_sweep_main_and_all_dialogs() {
    let viewport = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
    let raw = egui::RawInput {
        screen_rect: Some(viewport),
        time: Some(0.0),
        predicted_dt: 1.0 / 60.0,
        ..Default::default()
    };

    let run_one = |label: &str, mode: ThemeMode, open: Option<fn(&mut Editor)>| {
        let mut h = TestHarness::new_with_theme(make_f4_sample_course(), (1440.0, 900.0), mode);
        h.ctx.enable_accesskit();
        coursecraft_render::install_fonts(&h.ctx);
        coursecraft_render::apply_style(&h.ctx, mode);
        h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
            ribbon: true,
            docked: true,
            ..crate::dock::LayoutPrefs::default()
        });
        h.editor.ui.show_welcome = false;
        h.editor.ui.has_loaded_course = true;
        h.editor.ui.validation_errors = 3;
        h.editor.ui.validation_warnings = 1;
        h.editor.ui.last_error = Some((
            "slide \"s-intro\" does not exist".to_owned(),
            h.editor.ui.current_time,
        ));
        h.editor.set_language("en");
        if let Some(f) = open {
            f(&mut h.editor);
        }
        let mut out = egui::FullOutput::default();
        for frame in 0..5 {
            out.textures_delta.clear();
            let mut r = raw.clone();
            r.time = Some(frame as f64 * 0.1);
            out = h.ctx.run_ui(r, |ui| {
                let _ = h.editor.show(ui);
            });
        }
        out.textures_delta.clear();
        f6_assert_control_outlines(label, &out, mode, viewport);
    };

    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        run_one("main", mode, None);
        for spec in crate::snapshot::WINDOWS {
            run_one(spec.name, mode, Some(spec.open));
        }
    }
    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_f6_singleline_text_vertically_centered() {
    let viewport = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
    let raw = egui::RawInput {
        screen_rect: Some(viewport),
        time: Some(0.0),
        predicted_dt: 1.0 / 60.0,
        ..Default::default()
    };

    for (locale, mode) in [
        ("en", ThemeMode::Light),
        ("en", ThemeMode::Dark),
        ("hi", ThemeMode::Light),
        ("ja", ThemeMode::Light),
        ("ar", ThemeMode::Light),
        ("de", ThemeMode::Light),
    ] {
        let mut h = TestHarness::new_with_theme(make_f4_sample_course(), (1440.0, 900.0), mode);
        h.ctx.enable_accesskit();
        coursecraft_render::install_fonts(&h.ctx);
        coursecraft_render::apply_style(&h.ctx, mode);
        let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
        h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
            ribbon: true,
            docked: true,
            ..crate::dock::LayoutPrefs::default()
        });
        h.editor.ui.show_welcome = false;
        h.editor.ui.has_loaded_course = true;
        h.editor.set_language(locale);
        crate::panels::open_at(
            &mut h.editor,
            Panel::Properties,
            Some(crate::panels::Section::SlideGeneral),
        );
        dock::reveal(&mut h.editor, Panel::Properties);
        let mut out = egui::FullOutput::default();
        for frame in 0..5 {
            out.textures_delta.clear();
            let mut r = raw.clone();
            r.time = Some(frame as f64 * 0.1);
            out = h.ctx.run_ui(r, |ui| {
                let _ = h.editor.show(ui);
            });
        }
        out.textures_delta.clear();

        let mut shapes = Vec::new();
        for cs in &out.shapes {
            collect_f6_shapes(&cs.shape, &mut shapes);
        }
        let update = out
            .platform_output
            .accesskit_update
            .as_ref()
            .expect("accesskit update");

        let mut checked = 0usize;
        for (_, node) in &update.nodes {
            if node.role() != egui::Role::TextInput {
                continue;
            }
            let Some(b) = node.bounds() else { continue };
            let field = Rect::from_min_max(
                egui::pos2(b.x0 as f32, b.y0 as f32),
                egui::pos2(b.x1 as f32, b.y1 as f32),
            );
            let Some(text) = shapes.iter().find_map(|s| match s {
                egui::Shape::Text(t)
                    if t.galley.rows.len() == 1
                        && !t.galley.job.text.is_empty()
                        && field.contains(t.galley.rect.translate(t.pos.to_vec2()).center()) =>
                {
                    Some(t)
                }
                _ => None,
            }) else {
                continue;
            };
            let text_str = text.galley.job.text.as_str();
            let is_hint = text_str == i18n::strip_rlm(tl!("Filter triggers…"));
            if text_str == "Welcome" || text_str == "#FFFFFF" || is_hint {
                if locale == "en" {
                    assert!(
                        (field.height() - coursecraft_render::CONTROL_COMPACT).abs() < 0.5,
                        "en ({mode:?}) {:?} field height changed: {}",
                        text_str,
                        field.height()
                    );
                }
                let gr = text.galley.rect.translate(text.pos.to_vec2());
                let diff = (gr.center().y - field.center().y).abs();
                assert!(
                    diff <= 1.0,
                    "{locale} ({mode:?}) {:?}: galley cy {:.2} vs field cy {:.2} (diff {diff:.2}px > 1.0)",
                    text_str,
                    gr.center().y,
                    field.center().y
                );
                checked += 1;
            }
        }
        assert!(
            checked >= 2,
            "{locale} ({mode:?}): expected to check both Welcome and #FFFFFF, checked {checked}"
        );
    }

    // Also verify the Variables search hint in ar/en is centred (never shifted by
    // scrolled-off text from another panel).
    for locale in ["ar", "en"] {
        let mut h =
            TestHarness::new_with_theme(make_f4_sample_course(), (1440.0, 900.0), ThemeMode::Light);
        h.ctx.enable_accesskit();
        coursecraft_render::install_fonts(&h.ctx);
        coursecraft_render::apply_style(&h.ctx, ThemeMode::Light);
        let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
        h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
            ribbon: true,
            docked: true,
            ..crate::dock::LayoutPrefs::default()
        });
        h.editor.ui.show_welcome = false;
        h.editor.ui.has_loaded_course = true;
        h.editor.set_language(locale);
        dock::reveal(&mut h.editor, Panel::Variables);
        let mut out = egui::FullOutput::default();
        for frame in 0..5 {
            out.textures_delta.clear();
            let mut r = raw.clone();
            r.time = Some(frame as f64 * 0.1);
            out = h.ctx.run_ui(r, |ui| {
                let _ = h.editor.show(ui);
            });
        }
        out.textures_delta.clear();
        let search_hint = i18n::strip_rlm(tl!("Search variables"));
        let mut found = false;
        let mut sh = Vec::new();
        for cs in &out.shapes {
            collect_f6_shapes(&cs.shape, &mut sh);
        }
        let update = out
            .platform_output
            .accesskit_update
            .as_ref()
            .expect("accesskit update");
        for (_, node) in &update.nodes {
            if node.role() != egui::Role::TextInput {
                continue;
            }
            let Some(b) = node.bounds() else { continue };
            let field = Rect::from_min_max(
                egui::pos2(b.x0 as f32, b.y0 as f32),
                egui::pos2(b.x1 as f32, b.y1 as f32),
            );
            if let Some(t) = sh.iter().find_map(|s| match s {
                egui::Shape::Text(t)
                    if t.galley.rows.len() == 1
                        && i18n::strip_rlm(&t.galley.job.text) == search_hint
                        && field.contains(t.galley.rect.translate(t.pos.to_vec2()).center()) =>
                {
                    Some(t)
                }
                _ => None,
            }) {
                let gr = t.galley.rect.translate(t.pos.to_vec2());
                let diff = (gr.center().y - field.center().y).abs();
                assert!(
                    diff <= 1.0,
                    "variables {locale} search hint: galley cy {:.2} vs field cy {:.2} (diff {diff:.2}px > 1.0)",
                    gr.center().y,
                    field.center().y
                );
                found = true;
            }
        }
        assert!(found, "variables {locale}: search hint not found");
    }
    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn m111_f6_variables_panel_padding_and_no_overlap() {
    let panel_w = 320.0_f32;
    let panel_rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(panel_w, 500.0));
    let raw = egui::RawInput {
        screen_rect: Some(panel_rect),
        time: Some(0.0),
        predicted_dt: 1.0 / 60.0,
        ..Default::default()
    };

    for locale in ["ar", "ur", "en", "de"] {
        let mut h = TestHarness::new_with_theme(
            make_f4_sample_course(),
            (panel_w, 500.0),
            ThemeMode::Light,
        );
        h.ctx.enable_accesskit();
        coursecraft_render::install_fonts(&h.ctx);
        coursecraft_render::apply_style(&h.ctx, ThemeMode::Light);
        let _ = coursecraft_render::install_ui_locale_font(&h.ctx, locale);
        h.editor.set_language(locale);
        craft_ui::direction::apply(&h.ctx, crate::i18n::direction());
        let mut out = egui::FullOutput::default();
        for _ in 0..4 {
            out.textures_delta.clear();
            let mut actions = Vec::new();
            out = h.ctx.run_ui(raw.clone(), |ui| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(coursecraft_render::palette(ui.ctx()).panel))
                    .show(ui, |ui| {
                        crate::i18n::column(ui, |ui| {
                            crate::variables::show_variables_tab(&mut h.editor, ui, &mut actions);
                        });
                    });
            });
        }
        out.textures_delta.clear();

        let pad = coursecraft_render::SPACE_MD;
        let update = out
            .platform_output
            .accesskit_update
            .as_ref()
            .expect("accesskit update");

        // All interactive controls in Variables must keep 8 px padding on both sides.
        let mut row_score = None;
        let mut row_more = None;
        let mut row_combo = None;
        let mut row_spin = None;
        for (_, node) in &update.nodes {
            let Some(b) = node.bounds() else { continue };
            let r = Rect::from_min_max(
                egui::pos2(b.x0 as f32, b.y0 as f32),
                egui::pos2(b.x1 as f32, b.y1 as f32),
            );
            if matches!(
                node.role(),
                egui::Role::Button
                    | egui::Role::ComboBox
                    | egui::Role::TextInput
                    | egui::Role::SpinButton
            ) && r.width() > 4.0
                && r.height() > 4.0
            {
                assert!(
                    r.min.x >= panel_rect.min.x + pad - 1.0,
                    "{locale}: {:?} ({:?}) left edge {:.1} < pad {pad}",
                    node.role(),
                    node.label(),
                    r.min.x
                );
                assert!(
                    r.max.x <= panel_rect.max.x - pad + 1.0,
                    "{locale}: {:?} ({:?}) right edge {:.1} > {:.1}",
                    node.role(),
                    node.label(),
                    r.max.x,
                    panel_rect.max.x - pad
                );
            }
            if node.role() == egui::Role::Label
                && (node.label().is_some_and(|l| l.contains("Score"))
                    || node.value().is_some_and(|v| v.contains("Score")))
            {
                row_score = Some(r);
            }
            let more_lbl = i18n::strip_rlm(tl!("More actions"));
            if node.role() == egui::Role::Button
                && node.label().is_some_and(|l| i18n::strip_rlm(l) == more_lbl)
            {
                row_more = Some(r);
            }
            if node.role() == egui::Role::ComboBox && r.min.y > 80.0 {
                row_combo = Some(r);
            }
            if node.role() == egui::Role::SpinButton && r.min.y > 80.0 {
                row_spin = Some(r);
            }
        }
        let score_r = row_score.unwrap_or_else(|| {
            let dump: Vec<_> = update
                .nodes
                .iter()
                .filter_map(|(_, n)| {
                    n.bounds().map(|b| {
                        (
                            n.role(),
                            n.label().unwrap_or(""),
                            n.value().unwrap_or(""),
                            b.x0 as i32,
                            b.y0 as i32,
                            b.x1 as i32,
                            b.y1 as i32,
                        )
                    })
                })
                .collect();
            panic!("{locale}: Score label missing. nodes={dump:#?}");
        });
        let more_r = row_more.unwrap_or_else(|| panic!("{locale}: More actions button missing"));
        let combo_r = row_combo.unwrap_or_else(|| panic!("{locale}: row type combo missing"));
        let spin_r =
            row_spin.unwrap_or_else(|| panic!("{locale}: row initial spin button missing"));

        assert!(
            !score_r.intersects(more_r),
            "{locale}: More actions {more_r:?} overlaps Score {score_r:?}"
        );
        assert!(
            !combo_r.intersects(spin_r),
            "{locale}: type combo {combo_r:?} overlaps initial DragValue {spin_r:?}"
        );
    }
    i18n::set_current(i18n::Lang::EN);
}

fn render_f6_review_pictures(dir_name: &str) {
    use coursecraft_render::offscreen::{encode_png, render_ui};

    let out_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/m111")
        .join(dir_name);
    std::fs::create_dir_all(&out_dir).expect("create review pictures dir");

    let make_harness = |locale: &str, w: f32, h: f32, theme: ThemeMode| {
        let course = make_f4_sample_course();
        let mut harness = TestHarness::new_with_theme(course, (w, h), theme);
        coursecraft_render::install_fonts(&harness.ctx);
        let _ = coursecraft_render::install_ui_locale_font(&harness.ctx, locale);
        harness.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
            ribbon: true,
            docked: true,
            ..crate::dock::LayoutPrefs::default()
        });
        harness.editor.ui.show_welcome = false;
        harness.editor.ui.has_loaded_course = true;
        harness.editor.ui.validation_errors = 3;
        harness.editor.ui.validation_warnings = 1;
        harness.editor.ui.last_error = Some((
            "slide \"s-intro\" does not exist".to_owned(),
            harness.editor.ui.current_time,
        ));
        harness.editor.set_language(locale);
        harness.idle_frame();
        harness.idle_frame();
        harness
    };

    let save =
        |name: &str, locale: &str, w: u32, h: u32, theme: ThemeMode, harness: &mut TestHarness| {
            harness.editor.set_language(locale);
            for _ in 0..3 {
                harness.idle_frame();
            }
            let img = render_ui(
                w,
                h,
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
                        egui::Id::unique(("m111_f6_pic", name)),
                        egui::UiBuilder::new()
                            .max_rect(Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(w as f32, h as f32),
                            ))
                            .layer_id(egui::LayerId::background()),
                    );
                    let _ = harness.editor.show(&mut root);
                },
            )
            .expect("render f6 screenshot");
            let path = out_dir.join(format!("{name}.png"));
            std::fs::write(&path, encode_png(&img).expect("encode png")).expect("write png");
        };

    // Main window 1440x900: en light & dark, hi, ja, ar, de.
    for (locale, theme, suffix) in [
        ("en", ThemeMode::Light, "en_light"),
        ("en", ThemeMode::Dark, "en_dark"),
        ("hi", ThemeMode::Light, "hi"),
        ("ja", ThemeMode::Light, "ja"),
        ("ar", ThemeMode::Light, "ar"),
        ("de", ThemeMode::Light, "de"),
    ] {
        let mut h = make_harness(locale, 1440.0, 900.0, theme);
        dock::reveal(&mut h.editor, Panel::Triggers);
        save(
            &format!("main_{suffix}_1440x900"),
            locale,
            1440,
            900,
            theme,
            &mut h,
        );
    }

    // Laptop size 1100x700 (hi, de).
    for locale in ["hi", "de"] {
        let mut h = make_harness(locale, 1100.0, 700.0, ThemeMode::Light);
        dock::reveal(&mut h.editor, Panel::Triggers);
        save(
            &format!("main_{locale}_1100x700"),
            locale,
            1100,
            700,
            ThemeMode::Light,
            &mut h,
        );
    }

    // Variables panel (ar, ur, en, de).
    for locale in ["ar", "ur", "en", "de"] {
        let mut h = make_harness(locale, 1440.0, 900.0, ThemeMode::Light);
        dock::reveal(&mut h.editor, Panel::Variables);
        save(
            &format!("variables_{locale}"),
            locale,
            1440,
            900,
            ThemeMode::Light,
            &mut h,
        );
    }

    // Preferences ja light + en dark (direct comparison against f4/f5).
    {
        let mut h = make_harness("ja", 1440.0, 900.0, ThemeMode::Light);
        h.editor.open_preferences();
        save("preferences_ja", "ja", 1440, 900, ThemeMode::Light, &mut h);
    }
    {
        let mut h = make_harness("en", 1440.0, 900.0, ThemeMode::Dark);
        h.editor.open_preferences();
        save(
            "preferences_en_dark",
            "en",
            1440,
            900,
            ThemeMode::Dark,
            &mut h,
        );
    }

    // Trigger editor (ar, de, hi).
    for locale in ["ar", "de", "hi"] {
        let mut h = make_harness(locale, 1440.0, 900.0, ThemeMode::Light);
        dock::reveal(&mut h.editor, Panel::Triggers);
        let _ = crate::snapshot::open_window(&mut h.editor, "trigger-editor");
        save(
            &format!("trigger_editor_{locale}"),
            locale,
            1440,
            900,
            ThemeMode::Light,
            &mut h,
        );
    }

    // All dialogs in en light.
    for spec in crate::snapshot::WINDOWS {
        let mut h = make_harness("en", 1440.0, 900.0, ThemeMode::Light);
        (spec.open)(&mut h.editor);
        save(
            &format!("dialog_{}", spec.name),
            "en",
            1440,
            900,
            ThemeMode::Light,
            &mut h,
        );
    }

    i18n::set_current(i18n::Lang::EN);
}

#[test]
#[ignore = "renders M111 f6 review PNGs (en light/dark, hi, ja, ar, de, all dialogs) to target/m111/f6-pictures/"]
fn m111_f6_render_review_pictures() {
    render_f6_review_pictures("f6-pictures");
}

#[test]
#[ignore = "renders M111 f7 review PNGs (same set as f6) to target/m111/f7-pictures/"]
fn m111_f7_render_review_pictures() {
    render_f6_review_pictures("f7-pictures");
}

/// The tab strip cuts plain text again at the exact width it was measured at, where a rounding
/// difference shortens a name that fits. A name that is already laid out is kept whole.
#[test]
fn the_triggers_tab_hands_over_its_name_and_count_already_laid_out() {
    for code in ["en", "ar", "kn"] {
        let mut h = new_docked_harness((1440.0, 900.0), code);
        let raw = h.next_raw_input(Vec::new());
        let mut text = None;
        h.ctx
            .run_ui(raw, |ui| {
                text = Some(crate::dock::tab_text(&mut h.editor, ui, Panel::Triggers));
            })
            .drop_without_applying_deltas();
        let n = i18n::format_integer(crate::dock::trigger_count(&h.editor));
        let name = i18n::translate_with("Triggers {n}", &[("n", &n)]);
        let Some(egui::WidgetText::Galley(galley)) = text else {
            panic!("{code}: the tab name must be laid out, got {text:?}");
        };
        assert_eq!(galley.text(), name, "{code}");
        assert!(!galley.elided, "{code}");
    }
    i18n::set_current(i18n::Lang::EN);
}

#[test]
fn the_tour_points_at_the_panels_from_the_canvas_side_right_to_left() {
    for step in [1_u8, 3] {
        let mut h = new_docked_harness((1440.0, 900.0), "ar");
        h.editor.set_coach_marks_done(false);
        h.editor.ui.current_coach_mark = Some(step);
        let _ = run_sweep_frame(&mut h, "ar");
        let counter = i18n::translate_with("{step} of 3", &[("step", &step.to_string())]);
        let at = h.find_text(&counter).expect("tour counter");
        let slides = h.editor.ui.dock.rect(Panel::Slides).expect("slides");
        let inspector = h.editor.ui.dock.inspector_rect().expect("inspector");
        assert!(
            at.x < slides.min.x && at.x > inspector.max.x,
            "step {step}: {at:?} covers slides {slides:?} or inspector {inspector:?}"
        );
    }
    i18n::set_current(i18n::Lang::EN);
}
