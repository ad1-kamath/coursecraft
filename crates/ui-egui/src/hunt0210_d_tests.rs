//! Hunt0210 area D probes (RTL and web editor).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::dock::{self, Panel};
use crate::i18n;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn docked_harness(size: (f32, f32), locale: &str) -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_theme(course, size, coursecraft_render::ThemeMode::Light);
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
use craft_ui::docking::Action;
use egui::{Rect, pos2, vec2};

fn texts_with_rects(h: &mut TestHarness) -> Vec<(String, Rect)> {
    let shapes = h.frame_shapes(Vec::new());
    let mut out = Vec::new();
    fn walk(shape: &egui::epaint::Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::epaint::Shape::Text(t) => {
                let raw = t.galley.text();
                if !raw.trim().is_empty() {
                    out.push((raw.to_owned(), t.visual_bounding_rect()));
                }
            }
            egui::epaint::Shape::Vec(v) => {
                for s in v {
                    walk(s, out);
                }
            }
            _ => {}
        }
    }
    for cs in &shapes {
        if cs.clip_rect.is_positive() {
            walk(&cs.shape, &mut out);
        }
    }
    out
}

fn find_normalized(texts: &[(String, Rect)], needle: &str) -> Option<Rect> {
    let want: String = i18n::strip_rlm(needle).split_whitespace().collect();
    texts.iter().find_map(|(t, r)| {
        let got: String = i18n::strip_rlm(t).split_whitespace().collect();
        (got == want).then_some(*r)
    })
}

#[test]
fn hunt0210_d_welcome_screen_rtl_tiles_mirror() {
    let mut h = TestHarness::new_with_size(
        coursecraft_engine::Session::blank("Course").course,
        (1280.0, 900.0),
    );
    h.editor.ui.show_welcome = true;
    h.editor.ui.has_loaded_course = false;
    h.editor.ui.ribbon.visible = false;
    h.editor.set_language("ar");
    let _ = coursecraft_render::install_ui_locale_font(&h.ctx, "ar");
    h.idle_frame();
    h.idle_frame();
    let texts = texts_with_rects(&mut h);
    i18n::set_current(i18n::I18N.from_code("ar").unwrap());
    let new_lbl = i18n::t("New blank course").to_owned();
    let open_lbl = i18n::t("Open…").to_owned();
    i18n::set_current(i18n::Lang::EN);
    let new_r = find_normalized(&texts, &new_lbl).expect("New blank course tile");
    let open_r = find_normalized(&texts, &open_lbl).expect("Open tile");
    assert!(
        new_r.center().x > open_r.center().x,
        "ar welcome: first tile New blank course {new_r:?} must sit right of Open {open_r:?} in RTL"
    );
}

#[test]
fn hunt0210_d_file_page_start_rtl_tiles_mirror() {
    let mut h = docked_harness((1440.0, 900.0), "ar");
    crate::file_page::open(&mut h.editor);
    for _ in 0..2 {
        h.idle_frame();
    }
    let texts = texts_with_rects(&mut h);
    i18n::set_current(i18n::I18N.from_code("ar").unwrap());
    let new_lbl = i18n::t("New blank course").to_owned();
    let import_lbl = i18n::t("Import PowerPoint…").to_owned();
    i18n::set_current(i18n::Lang::EN);
    let detail = Rect::from_min_max(pos2(0.0, 0.0), pos2(1200.0, 900.0));
    let new_r = texts
        .iter()
        .find(|(t, r)| {
            detail.contains(r.center())
                && i18n::strip_rlm(t).split_whitespace().collect::<String>()
                    == i18n::strip_rlm(&new_lbl)
                        .split_whitespace()
                        .collect::<String>()
        })
        .map(|(_, r)| *r)
        .expect("New blank course tile");
    let import_r = texts
        .iter()
        .find(|(t, r)| {
            detail.contains(r.center())
                && i18n::strip_rlm(t).split_whitespace().collect::<String>()
                    == i18n::strip_rlm(&import_lbl)
                        .split_whitespace()
                        .collect::<String>()
        })
        .map(|(_, r)| *r)
        .expect("Import PowerPoint tile");
    assert!(
        new_r.center().x > import_r.center().x,
        "ar file page: first tile New blank course {new_r:?} must sit right of Import PowerPoint {import_r:?} in RTL"
    );
}

#[test]
fn hunt0210_d_dock_resize_ar_then_en_roundtrip() {
    let mut h = docked_harness((1440.0, 900.0), "ar");
    let rect = |e: &crate::Editor, p: Panel| -> Rect {
        e.ui.dock
            .rects
            .iter()
            .find(|(panel, _)| *panel == p)
            .map(|(_, r)| *r)
            .unwrap()
    };
    let slides_before = rect(&h.editor, Panel::Slides);
    let canvas_before = rect(&h.editor, Panel::Canvas);
    let canonical_before = h.editor.ui.dock.workspace.layout.clone();
    // In RTL the Slides panel is right of the canvas: divider is at the slides left edge.
    let divider_x = slides_before.min.x - 1.0;
    let y = slides_before.center().y;
    h.drag_by(
        pos2(divider_x, y),
        vec2(-60.0, 0.0),
        6,
        egui::Modifiers::NONE,
    );
    for _ in 0..2 {
        h.idle_frame();
    }
    let slides_after = rect(&h.editor, Panel::Slides);
    let canvas_after = rect(&h.editor, Panel::Canvas);
    assert!(
        slides_after.width() > slides_before.width() + 20.0,
        "dragging the divider left in RTL must widen the right-hand Slides panel: before {slides_before:?}, after {slides_after:?}"
    );
    assert!(
        canvas_after.width() < canvas_before.width() - 20.0,
        "dragging left must narrow Canvas: before {canvas_before:?}, after {canvas_after:?}"
    );
    let layout_ar = h.editor.ui.dock.workspace.layout.clone();
    assert_ne!(
        layout_ar, canonical_before,
        "resize must update the canonical layout"
    );
    // Switching to English and back must not alter the saved layout.
    h.editor.set_language("en");
    for _ in 0..2 {
        h.idle_frame();
    }
    assert_eq!(
        h.editor.ui.dock.workspace.layout, layout_ar,
        "en visit changed canonical layout"
    );
    h.editor.set_language("ar");
    for _ in 0..2 {
        h.idle_frame();
    }
    assert_eq!(
        h.editor.ui.dock.workspace.layout, layout_ar,
        "ar return changed canonical layout"
    );
    let slides_back = rect(&h.editor, Panel::Slides);
    assert!(
        (slides_back.width() - slides_after.width()).abs() < 2.0,
        "Slides width changed after language round trip: {slides_after:?} vs {slides_back:?}"
    );
}

#[test]
fn hunt0210_d_dock_drop_panel_on_right_half_in_ar() {
    let mut h = docked_harness((1440.0, 900.0), "ar");
    let _ = h.find_texts("");
    let canvas = h
        .editor
        .ui
        .dock
        .rects
        .iter()
        .find(|(p, _)| *p == Panel::Canvas)
        .map(|(_, r)| *r)
        .unwrap();
    // Find the Triggers dock tab in the accesskit tree.
    h.idle_frame();
    i18n::set_current(i18n::I18N.from_code("ar").unwrap());
    let trig_lbl = i18n::t("Triggers").to_owned();
    i18n::set_current(i18n::Lang::EN);
    let widgets = h.last_widgets.clone();
    let tab = widgets
        .iter()
        .find(|w| w.role == egui::Role::Tab && w.label.as_deref() == Some(trig_lbl.as_str()))
        .map(|w| w.bounds)
        .or_else(|| {
            // Fall back to any widget labelled Triggers inside the docked area above the canvas.
            widgets
                .iter()
                .find(|w| w.label.as_deref() == Some(trig_lbl.as_str()))
                .map(|w| w.bounds)
        })
        .unwrap_or_else(|| {
            panic!(
                "Triggers dock tab not found; labels: {:?}",
                widgets
                    .iter()
                    .filter_map(|w| w.label.as_deref())
                    .collect::<Vec<_>>()
            )
        });
    let target = pos2(canvas.center().x + canvas.width() * 0.30, canvas.center().y);
    h.drag_by(
        tab.center(),
        target - tab.center(),
        12,
        egui::Modifiers::NONE,
    );
    for _ in 0..4 {
        h.idle_frame();
    }
    let trig_rect = h
        .editor
        .ui
        .dock
        .rects
        .iter()
        .find(|(p, _)| *p == Panel::Triggers)
        .map(|(_, r)| *r);
    let trig_rect = trig_rect.expect("Triggers panel is drawn after drop");
    assert!(
        trig_rect.center().x > canvas.center().x,
        "dropping Triggers on the right half of Canvas in RTL put it at {trig_rect:?}, not right of Canvas {canvas:?}"
    );
}

#[test]
fn hunt0210_d_dock_float_close_hide_roundtrip_keeps_canonical() {
    let mut h = docked_harness((1440.0, 900.0), "ar");
    dock::apply(
        &mut h.editor,
        vec![
            Action::Float {
                panel: Panel::Triggers,
                rect: [120.0, 120.0, 320.0, 240.0],
            },
            Action::Close {
                panel: Panel::Variables,
            },
        ],
    );
    for _ in 0..2 {
        h.idle_frame();
    }
    let before = h.editor.ui.dock.workspace.layout.clone();
    for lang in ["en", "ar", "ur", "en", "ar"] {
        h.editor.set_language(lang);
        for _ in 0..2 {
            h.idle_frame();
        }
        assert_eq!(
            h.editor.ui.dock.workspace.layout, before,
            "switching to {lang} changed the canonical dock layout (mirrored layout saved?)"
        );
    }
}

#[test]
fn hunt0210_d_ribbon_group_items_mirror_in_rtl() {
    let mut h = docked_harness((1440.0, 900.0), "ar");
    h.editor.ui.ribbon.tab = "home";
    h.idle_frame();
    h.idle_frame();
    let widgets = h.last_widgets.clone();
    i18n::set_current(i18n::I18N.from_code("ar").unwrap());
    let paste = i18n::t("Paste").to_owned();
    let cut = i18n::t("Cut").to_owned();
    i18n::set_current(i18n::Lang::EN);
    let rect_of = |lbl: &str| {
        widgets
            .iter()
            .find(|w| w.label.as_deref() == Some(lbl))
            .map(|w| w.bounds)
    };
    let paste_r = rect_of(&paste).unwrap_or_else(|| {
        panic!(
            "Paste button missing; labels {:?}",
            widgets
                .iter()
                .filter_map(|w| w.label.as_deref())
                .collect::<Vec<_>>()
        )
    });
    let cut_r = rect_of(&cut).expect("Cut button missing");
    assert!(
        paste_r.center().x > cut_r.center().x,
        "ar ribbon: Paste {paste_r:?} must be right of Cut {cut_r:?} in RTL reading order"
    );
}

#[test]
fn hunt0210_d_rtl_slide_drag_reorders() {
    let mut h = docked_harness((1440.0, 900.0), "ar");
    let panel = h.editor.ui.dock.rect(Panel::Slides).expect("Slides rect");
    let r0 = crate::slides::slide_thumbnail_rect(&h.editor.session.course, panel, "s-intro")
        .expect("s-intro rect");
    let r1 = crate::slides::slide_thumbnail_rect(&h.editor.session.course, panel, "s-tabs")
        .expect("s-tabs rect");
    let delta = r1.center() - r0.center() + vec2(0.0, 12.0);
    h.drag_by(r0.center(), delta, 6, egui::Modifiers::NONE);
    h.idle_frame();
    let order: Vec<&str> = h.editor.session.course.scenes[0]
        .slides
        .iter()
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(
        order.first().copied(),
        Some("s-tabs"),
        "drag s-intro below s-tabs in Arabic should reorder, got {order:?}"
    );
}

#[test]
fn hunt0210_d_rtl_layers_eye_click_toggles_visibility() {
    let mut h = docked_harness((1440.0, 900.0), "ar");
    let res = h
        .editor
        .run(
            "layer.add",
            serde_json::json!({ "slide": "s-intro", "name": "Pop-up" }),
        )
        .expect("layer.add");
    let lid = res["id"].as_str().expect("layer id").to_owned();
    let res2 = h
        .editor
        .run(
            "layer.add",
            serde_json::json!({ "slide": "s-intro", "name": "Second" }),
        )
        .expect("layer.add 2");
    let lid2 = res2["id"].as_str().expect("layer id 2").to_owned();
    h.editor.selection.layer = None;
    dock::reveal(&mut h.editor, Panel::Layers);
    for _ in 0..2 {
        h.idle_frame();
    }
    let eye = *h.editor.ui.layers.eye_rects.get(&lid).expect("eye rect");
    let gear = *h.editor.ui.layers.gear_rects.get(&lid2).expect("gear rect");
    assert!(
        eye.center().x > gear.center().x,
        "RTL: eye {eye:?} should be right of gear {gear:?}"
    );
    let before = h.editor.ui.layers.is_shown(&lid);
    h.click_at(eye.center());
    for _ in 0..2 {
        h.idle_frame();
    }
    let after = h.editor.ui.layers.is_shown(&lid);
    assert_ne!(
        before, after,
        "clicking the eye in RTL should toggle the layer's visibility"
    );
    h.click_at(gear.center());
    for _ in 0..2 {
        h.idle_frame();
    }
    assert!(
        h.editor.ui.layer_settings.open.is_some(),
        "clicking the gear in RTL should open Layer settings"
    );
}

#[test]
fn hunt0210_d_rtl_properties_tab_click() {
    let mut h = docked_harness((1440.0, 900.0), "ar");
    h.editor.ui.properties_tab = crate::PropertiesTab::Slide;
    h.idle_frame();
    h.idle_frame();
    let widgets = h.last_widgets.clone();
    i18n::set_current(i18n::I18N.from_code("ar").unwrap());
    let target_lbl = i18n::t("Object").to_owned();
    i18n::set_current(i18n::Lang::EN);
    let btn = widgets
        .iter()
        .find(|w| w.label.as_deref() == Some(target_lbl.as_str()) && w.role == egui::Role::Button)
        .or_else(|| {
            widgets
                .iter()
                .find(|w| w.label.as_deref() == Some(target_lbl.as_str()))
        })
        .map(|w| w.bounds)
        .unwrap_or_else(|| {
            panic!(
                "Object properties tab not found; labels {:?}",
                widgets
                    .iter()
                    .filter_map(|w| w.label.as_deref())
                    .collect::<Vec<_>>()
            )
        });
    h.click_at(btn.center());
    h.idle_frame();
    assert_eq!(
        h.editor.ui.properties_tab,
        crate::PropertiesTab::Object,
        "clicking the Object tab in Arabic must select it"
    );
}

#[test]
fn hunt0210_d_rtl_contextual_tab_click() {
    let mut h = docked_harness((1440.0, 900.0), "ar");
    h.editor.selection = crate::Selection::new("s-intro");
    h.editor.selection.object = Some("btn-start".to_owned());
    h.editor.ui.ribbon.tab = "home";
    for _ in 0..2 {
        h.idle_frame();
    }
    let widgets = h.last_widgets.clone();
    i18n::set_current(i18n::I18N.from_code("ar").unwrap());
    let format_lbl = i18n::tc("verb", "Format").to_owned();
    let options_lbl = i18n::t("Options").to_owned();
    i18n::set_current(i18n::Lang::EN);
    let candidates: Vec<_> = widgets
        .iter()
        .filter(|w| {
            w.role == egui::Role::Tab
                && w.label.as_deref().is_some_and(|l| {
                    l.contains(':')
                        && (l.contains(format_lbl.as_str()) || l.contains(options_lbl.as_str()))
                })
        })
        .map(|w| (w.label.clone(), w.bounds))
        .collect();
    let (_, rect) = candidates.first().cloned().unwrap_or_else(|| {
        panic!(
            "no contextual tab found; tabs: {:?}",
            widgets
                .iter()
                .filter(|w| w.role == egui::Role::Tab)
                .filter_map(|w| w.label.clone())
                .collect::<Vec<_>>()
        )
    });
    h.click_at(rect.center());
    h.idle_frame();
    assert!(
        crate::ribbon::spec::context_tab_of(h.editor.ui.ribbon.tab).is_some(),
        "clicking the contextual tab in Arabic should switch to it, got {}",
        h.editor.ui.ribbon.tab
    );
}

#[test]
fn hunt0210_d_rtl_welcome_language_button_opens_menu() {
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
    let btn = h
        .find_text_last("العربية")
        .expect("Arabic name on start-screen language button");
    h.click_at(btn);
    for _ in 0..2 {
        h.idle_frame();
    }
    let de = h
        .find_text_last("Deutsch")
        .expect("Deutsch in start-screen language menu in RTL");
    let reqs = h.click_at_requests(de);
    assert_eq!(h.editor.language, "de");
    assert!(
        reqs.iter()
            .any(|r| matches!(r, crate::EditorRequest::SetLanguage(c) if c == "de")),
        "expected SetLanguage(de), got {reqs:?}"
    );
}

#[test]
fn hunt0210_d_rtl_preferences_close_button_click() {
    for locale in ["en", "ar"] {
        let mut h = docked_harness((1440.0, 900.0), locale);
        h.editor.open_preferences();
        for _ in 0..3 {
            h.idle_frame();
        }
        let widgets = h.last_widgets.clone();
        i18n::set_current(i18n::I18N.from_code(locale).unwrap());
        let close_lbl = i18n::t("Close").to_owned();
        i18n::set_current(i18n::Lang::EN);
        let rect = widgets
            .iter()
            .find(|w| {
                w.role == egui::Role::Button && w.label.as_deref() == Some(close_lbl.as_str())
            })
            .map(|w| w.bounds)
            .unwrap_or_else(|| panic!("{locale}: Close button missing"));
        h.click_at(rect.center());
        h.idle_frame();
        assert!(
            !h.editor.ui.prefs.open,
            "{locale}: clicking Close should close Preferences"
        );
    }
}

#[test]
fn hunt0210_d_file_page_start_tile_inside_mirrors() {
    let mut h = docked_harness((1440.0, 900.0), "ar");
    crate::file_page::open(&mut h.editor);
    for _ in 0..3 {
        h.idle_frame();
    }
    let widgets = h.last_widgets.clone();
    i18n::set_current(i18n::I18N.from_code("ar").unwrap());
    let new_lbl = i18n::t("New blank course").to_owned();
    i18n::set_current(i18n::Lang::EN);
    let want_clean = i18n::strip_rlm(&new_lbl);
    let tile = widgets
        .iter()
        .find(|w| w.role == egui::Role::Button && w.label.as_deref() == Some(want_clean.as_str()))
        .map(|w| w.bounds)
        .unwrap_or_else(|| {
            panic!(
                "tile button missing; buttons {:?}",
                widgets
                    .iter()
                    .filter(|w| w.role == egui::Role::Button)
                    .filter_map(|w| w.label.clone())
                    .collect::<Vec<_>>()
            )
        });
    assert!(
        tile.center().x < 1200.0,
        "tile should be in the detail area: {tile:?}"
    );
    let texts = texts_with_rects(&mut h);
    let title_rect = texts
        .iter()
        .filter(|(t, r)| {
            tile.contains(r.center())
                && i18n::strip_rlm(t).split_whitespace().collect::<String>()
                    == i18n::strip_rlm(&new_lbl)
                        .split_whitespace()
                        .collect::<String>()
        })
        .map(|(_, r)| *r)
        .next()
        .expect("tile title text");
    assert!(
        title_rect.center().x > tile.center().x,
        "ar File Start tile: title {title_rect:?} should sit on the right half of its tile {tile:?} in RTL (icon on the right, text right-aligned)"
    );
}

#[test]
fn hunt0210_d_rtl_welcome_language_button_inside_mirrors() {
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
    let btn = widgets
        .iter()
        .find(|w| w.role == egui::Role::Button && w.label.as_deref() == Some("العربية"))
        .map(|w| w.bounds)
        .expect("language button");
    let texts = texts_with_rects(&mut h);
    let name_rect = texts
        .iter()
        .find(|(t, _)| t == "العربية")
        .map(|(_, r)| *r)
        .expect("language name text");
    assert!(
        name_rect.center().x < btn.center().x,
        "ar start screen language button: globe should be on the right of the name, not left; name {name_rect:?} in button {btn:?}"
    );
}

#[test]
fn hunt0210_d_theme_pack_variant_default_name_not_interface_text() {
    let mut h = docked_harness((1440.0, 900.0), "ar");
    crate::theme_packs::open_save(&mut h.editor);
    for _ in 0..2 {
        h.idle_frame();
    }
    let add_lbl = crate::i18n::t("Add current colours as a variant");
    let add_lbl = crate::i18n::strip_rlm(add_lbl);
    let pos = h
        .find_text_containing(&add_lbl)
        .or_else(|| h.find_text_containing("التنويعة"))
        .unwrap_or_else(|| panic!("add-variant button not painted"));
    h.click_at(pos);
    h.idle_frame();
    let save = h.editor.ui.theme_packs.save.as_ref().expect("save dialog");
    let name = save
        .variants
        .first()
        .map(|v| v.name.clone())
        .unwrap_or_default();
    assert_eq!(
        name, "Variant 1",
        "the default variant name written into a saved .cctheme should not be localized Arabic interface text, got {name:?}"
    );
}
