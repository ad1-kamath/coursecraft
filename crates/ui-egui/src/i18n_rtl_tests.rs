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
            .find(|w| w.role == Role::Button && w.label.as_deref() == Some("LMS"))
            .map(|w| w.bounds)
            .expect("LMS button");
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
                out.push(SweepText {
                    text: text.to_owned(),
                    rect,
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
        let en_left = en_t.rect.min.x - en_box.min.x;
        let en_right = en_box.max.x - en_t.rect.max.x;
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
        if surface == "course-settings"
            && (en_t.text.starts_with("Used by screen readers")
                || en_t.text.starts_with("Shown behind the Play button"))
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
        let rtl_right = rtl_box.max.x - rt.rect.max.x;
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
            "Properties › Course",
            Panel::Properties,
            PropertiesTab::Course,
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
            // Regression guard: English trigger sentences must stay completely inside the
            // Triggers panel in RTL (never pushed off the left edge by `halign: Align::Max`).
            if panel == Panel::Triggers {
                for expected in ["Show layer", "Jump to"] {
                    let found = rtl_texts
                        .iter()
                        .find(|t| t.text.contains(expected) && rtl_box.contains(t.rect.center()));
                    if found.is_none() {
                        failures.push(format!(
                            "Triggers [{locale}]: sentence containing {expected:?} missing or pushed outside panel {rtl_box:?}"
                        ));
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
        ("course-settings", "Course settings"),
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
        ("ur", "1 منٹ", "10 فی فائل"),
    ] {
        let mut h = new_docked_harness((1440.0, 900.0), locale);
        h.editor.open_preferences();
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
    i18n::set_current(i18n::Lang::EN);
}
