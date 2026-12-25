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
