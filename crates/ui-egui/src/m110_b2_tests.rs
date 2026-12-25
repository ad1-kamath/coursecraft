//! M110: the slide design gallery, the Themes list and the theme pack windows.

use std::sync::Arc;

use coursecraft_course::{Color, Course, PackColors, PackDescription, PackVariant};
use coursecraft_engine::{PackChoice, Session, build_theme_pack, pack_colors};
use coursecraft_render::ThemeMode;
use egui::{Event, Id, Key, Modifiers, Pos2, Rect};
use serde_json::{Value, json};

use crate::EditorRequest;
use crate::design_gallery;
use crate::test_harness::TestHarness;
use crate::theme_packs::{self, LoadedPack, ThemePackEntry};

fn run(session: &mut Session, id: &str, params: Value) -> Value {
    session
        .execute(id, &params)
        .unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn course_with_objects() -> Course {
    let mut s = Session::new_course("Hunt Course");
    let s2 = run(&mut s, "slide.add", json!({ "title": "Second" }));
    let s2 = s2["id"].as_str().unwrap_or("slide2").to_owned();
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "head",
            "kind": { "type": "text", "text": "Title text" },
            "frame": { "x": 40, "y": 40, "w": 600, "h": 80 }
        }),
    );
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "body",
            "kind": { "type": "text", "text": "Body text" },
            "frame": { "x": 40, "y": 160, "w": 600, "h": 120 }
        }),
    );
    run(
        &mut s,
        "object.add",
        json!({
            "slide": &s2,
            "id": "head2",
            "kind": { "type": "text", "text": "Second title" },
            "frame": { "x": 40, "y": 40, "w": 600, "h": 80 }
        }),
    );
    s.course
}

fn harness(course: Course, size: (f32, f32)) -> TestHarness {
    let mut h = TestHarness::new_with_size(course, size);
    h.editor.set_theme_pack_support(true);
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        ..crate::dock::LayoutPrefs::default()
    });
    h.editor.ui.ribbon.tab = "design";
    settle(&mut h);
    h
}

fn harness_light(course: Course, size: (f32, f32)) -> TestHarness {
    let mut h = TestHarness::new_with_theme(course, size, ThemeMode::Light);
    h.editor.set_theme_pack_support(true);
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        ..crate::dock::LayoutPrefs::default()
    });
    h.editor.ui.ribbon.tab = "design";
    settle(&mut h);
    h
}

fn settle(h: &mut TestHarness) {
    for _ in 0..6 {
        h.idle_frame();
    }
}

fn press(h: &mut TestHarness, key: Key, modifiers: Modifiers) -> Vec<EditorRequest> {
    let reqs = h.frame(vec![Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }]);
    h.idle_frame();
    reqs
}

fn key_esc(h: &mut TestHarness) {
    press(h, Key::Escape, Modifiers::NONE);
}

fn json_of(h: &TestHarness) -> String {
    serde_json::to_string(&h.editor.session.course).unwrap_or_else(|e| panic!("{e}"))
}

fn sample_pack(h: &mut TestHarness, name: &str) -> LoadedPack {
    theme_packs::sample_pack(&mut h.editor, name, "#0B5FA5").unwrap_or_else(|| panic!("no pack"))
}

fn pack_entry(key: &str, loaded: &LoadedPack) -> ThemePackEntry {
    ThemePackEntry::new(key.to_owned(), Ok(loaded.clone()))
}

fn scroll_find_text(h: &mut TestHarness, area_id: &str, label: &str) -> Option<Pos2> {
    if let Some(at) = h.find_text_last(label) {
        return Some(at);
    }
    let rect = h.ctx.memory(|m| m.area_rect(Id::unique(area_id)))?;
    let center = rect.center();
    for _ in 0..20 {
        h.frame(vec![
            Event::PointerMoved(center),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -200.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            },
        ]);
        h.idle_frame();
        if let Some(at) = h.find_text_last(label)
            && at.y <= rect.bottom() - 24.0
        {
            return Some(at);
        }
    }
    h.find_text_last(label)
}

fn make_pack_with_layouts(
    name: &str,
    variant_names: Vec<&str>,
    design_count: usize,
    description: &str,
    author: &str,
    credits: Vec<String>,
) -> LoadedPack {
    let mut s = Session::new_course("Pack Base");
    let master = run(&mut s, "master.add", json!({ "title": "Main Master" }));
    let master_id = master["id"].as_str().unwrap().to_owned();
    for i in 0..design_count {
        run(
            &mut s,
            "master.add_layout",
            json!({
                "title": format!("Design {i}"),
                "master": &master_id,
            }),
        );
    }
    let colors = pack_colors(&s.course.theme).unwrap();
    let variants: Vec<PackVariant> = variant_names
        .into_iter()
        .enumerate()
        .map(|(i, vn)| PackVariant {
            name: vn.to_owned(),
            colors: PackColors {
                accent: Color(format!("#{:02X}4488", (i * 37) % 256)),
                ..colors.clone()
            },
        })
        .collect();
    let desc = PackDescription {
        format_version: coursecraft_course::PACK_FORMAT_VERSION,
        id: format!("hunt-pack-{design_count}"),
        name: name.to_owned(),
        author: author.to_owned(),
        description: description.to_owned(),
        licence: "CC BY 4.0".to_owned(),
        credits,
        variants,
        made_with: "0.20.0".to_owned(),
    };
    let choice = PackChoice {
        description: desc,
        masters: s.course.masters.iter().map(|m| m.id.clone()).collect(),
        templates: Default::default(),
    };
    let built = build_theme_pack(&s.course, [], &choice)
        .unwrap_or_else(|e| panic!("build_theme_pack failed: {e}"));
    LoadedPack {
        pack: Arc::new(built.pack),
        warnings: Vec::new(),
    }
}

#[test]
fn m110_b2_theme_pack_windows_keep_shortcuts_away() {
    let mut leaked = Vec::new();
    for case in ["pack", "save", "manager", "delete", "error"] {
        let mut h = harness(course_with_objects(), (1280.0, 720.0));
        let loaded = sample_pack(&mut h, "Harbour");
        h.editor
            .set_theme_pack_library(vec![pack_entry("harbour.cctheme", &loaded)]);
        h.editor.selection.slide = "slide1".into();
        h.editor.selection.set_many(["head".to_owned()]);
        h.editor.run(
            "object.set_opacity",
            json!({ "slide": "slide1", "object": "head", "opacity": 0.5 }),
        );
        let obj_before = h
            .editor
            .session
            .course
            .play_slide("slide1")
            .unwrap()
            .objects
            .len();
        let undo_before = h.editor.session.undo_names().len();
        let before = json_of(&h);

        match case {
            "pack" => h.editor.open_theme_pack(Ok(loaded), true),
            "save" => theme_packs::open_save(&mut h.editor),
            "manager" => h.editor.ui.theme_packs.manager_open = true,
            "delete" => {
                h.editor.ui.theme_packs.manager_open = true;
                h.editor.ui.theme_packs.confirm_delete = Some("harbour.cctheme".into());
            }
            "error" => h.editor.open_theme_pack(Err("Damaged pack".into()), true),
            other => panic!("unknown window {other}"),
        }
        settle(&mut h);
        if let Some(id) = h.ctx.memory(|m| m.focused()) {
            h.ctx.memory_mut(|m| m.surrender_focus(id));
        }
        settle(&mut h);

        let modal = h.editor.modal_dialog_open();
        let blocked = h.editor.global_keys_blocked();
        press(&mut h, Key::Delete, Modifiers::NONE);
        let obj_after_del = h
            .editor
            .session
            .course
            .play_slide("slide1")
            .unwrap()
            .objects
            .len();
        press(&mut h, Key::Z, Modifiers::COMMAND);
        let undo_after_z = h.editor.session.undo_names().len();
        if !modal
            || !blocked
            || json_of(&h) != before
            || obj_after_del != obj_before
            || undo_after_z != undo_before
        {
            leaked.push(format!(
                "{case}: modal={modal} blocked={blocked} objects={obj_before}->{obj_after_del} undo={undo_before}->{undo_after_z}"
            ));
        }
    }
    assert!(
        leaked.is_empty(),
        "shortcuts leaked behind theme pack dialogs:\n{}",
        leaked.join("\n")
    );
}

#[test]
fn m110_b2_escape_closes_only_the_pack_window_over_the_gallery() {
    let mut bad = Vec::new();
    for case in ["pack", "save", "manager", "error"] {
        let mut h = harness(course_with_objects(), (1280.0, 720.0));
        let loaded = sample_pack(&mut h, "Harbour");
        h.editor
            .set_theme_pack_library(vec![pack_entry("harbour.cctheme", &loaded)]);
        design_gallery::open(&mut h.editor, None);
        settle(&mut h);
        match case {
            "pack" => h.editor.open_theme_pack(Ok(loaded), true),
            "save" => theme_packs::open_save(&mut h.editor),
            "manager" => h.editor.ui.theme_packs.manager_open = true,
            "error" => h.editor.open_theme_pack(Err("Damaged".into()), true),
            other => panic!("unknown window {other}"),
        }
        settle(&mut h);

        key_esc(&mut h);
        let gallery_open = h.editor.ui.design_gallery.open;
        let top_open = match case {
            "pack" => h.editor.ui.theme_packs.dialog.is_some(),
            "save" => h.editor.ui.theme_packs.save.is_some(),
            "manager" => h.editor.ui.theme_packs.manager_open,
            "error" => h.editor.ui.theme_packs.error.is_some(),
            other => panic!("unknown window {other}"),
        };
        if !gallery_open || top_open {
            bad.push(format!(
                "{case}: gallery_open={gallery_open}, top_open={top_open}"
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "Escape closed design_gallery under theme pack dialog:\n{}",
        bad.join("\n")
    );
}

#[test]
fn m110_b2_escape_closes_only_command_search_or_insert_slide_on_top() {
    let mut bad = Vec::new();

    // 1. design_gallery + command_search
    {
        let mut h = harness(course_with_objects(), (1280.0, 720.0));
        design_gallery::open(&mut h.editor, None);
        settle(&mut h);
        h.editor.ui.command_search.open = true;
        settle(&mut h);
        key_esc(&mut h);
        if !h.editor.ui.design_gallery.open || h.editor.ui.command_search.open {
            bad.push(format!(
                "gallery+command_search: gallery={}, cmd_search={}",
                h.editor.ui.design_gallery.open, h.editor.ui.command_search.open
            ));
        }
    }
    // 2. pack_dialog + command_search
    {
        let mut h = harness(course_with_objects(), (1280.0, 720.0));
        let loaded = sample_pack(&mut h, "Harbour");
        h.editor.open_theme_pack(Ok(loaded), true);
        settle(&mut h);
        h.editor.ui.command_search.open = true;
        settle(&mut h);
        key_esc(&mut h);
        if h.editor.ui.theme_packs.dialog.is_none() || h.editor.ui.command_search.open {
            bad.push(format!(
                "pack+command_search: pack={}, cmd_search={}",
                h.editor.ui.theme_packs.dialog.is_some(),
                h.editor.ui.command_search.open
            ));
        }
    }
    // 3. design_gallery + insert_slide_dialog
    {
        let mut h = harness(course_with_objects(), (1280.0, 720.0));
        design_gallery::open(&mut h.editor, None);
        settle(&mut h);
        crate::insert_slide_dialog::open(
            &mut h.editor,
            crate::insert_slide_dialog::InsertSlideFilter::Designs,
        );
        settle(&mut h);
        key_esc(&mut h);
        if !h.editor.ui.design_gallery.open || h.editor.ui.insert_slide_dialog.open {
            bad.push(format!(
                "gallery+insert_slide: gallery={}, insert_slide={}",
                h.editor.ui.design_gallery.open, h.editor.ui.insert_slide_dialog.open
            ));
        }
    }
    // 4. pack_dialog + insert_slide_dialog
    {
        let mut h = harness(course_with_objects(), (1280.0, 720.0));
        let loaded = sample_pack(&mut h, "Harbour");
        h.editor.open_theme_pack(Ok(loaded), true);
        settle(&mut h);
        crate::insert_slide_dialog::open(
            &mut h.editor,
            crate::insert_slide_dialog::InsertSlideFilter::Designs,
        );
        settle(&mut h);
        key_esc(&mut h);
        if h.editor.ui.theme_packs.dialog.is_none() || h.editor.ui.insert_slide_dialog.open {
            bad.push(format!(
                "pack+insert_slide: pack={}, insert_slide={}",
                h.editor.ui.theme_packs.dialog.is_some(),
                h.editor.ui.insert_slide_dialog.open
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "Escape closed lower dialog instead of top dialog:\n{}",
        bad.join("\n")
    );
}

#[test]
fn m110_b2_escape_over_the_manager_keeps_its_rename() {
    let mut bad = Vec::new();
    for case in ["confirm_delete", "error", "pack", "save"] {
        let mut h = harness(course_with_objects(), (1280.0, 900.0));
        let loaded = sample_pack(&mut h, "Harbour");
        h.editor
            .set_theme_pack_library(vec![pack_entry("harbour.cctheme", &loaded)]);
        h.editor.ui.theme_packs.manager_open = true;
        settle(&mut h);

        let rename_btn = scroll_find_text(&mut h, "theme_pack_manager", "Rename")
            .unwrap_or_else(|| panic!("no Rename button"));
        h.click_at(rename_btn);
        settle(&mut h);
        h.type_text("Typed");
        settle(&mut h);
        assert!(h.editor.ui.theme_packs.rename.is_some());

        match case {
            "confirm_delete" => {
                h.editor.ui.theme_packs.confirm_delete = Some("harbour.cctheme".into())
            }
            "error" => h.editor.open_theme_pack(Err("Oops".into()), true),
            "pack" => h.editor.open_theme_pack(Ok(loaded), true),
            "save" => theme_packs::open_save(&mut h.editor),
            other => panic!("unknown window {other}"),
        }
        settle(&mut h);

        key_esc(&mut h);
        let top_still_open = match case {
            "confirm_delete" => h.editor.ui.theme_packs.confirm_delete.is_some(),
            "error" => h.editor.ui.theme_packs.error.is_some(),
            "pack" => h.editor.ui.theme_packs.dialog.is_some(),
            "save" => h.editor.ui.theme_packs.save.is_some(),
            other => panic!("unknown window {other}"),
        };
        let rename_still_open = h.editor.ui.theme_packs.rename.is_some();
        if top_still_open || !rename_still_open {
            bad.push(format!(
                "{case}: top_still_open={top_still_open}, rename_still_open={rename_still_open}"
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "Escape in stacked dialog also cancelled manager inline rename:\n{}",
        bad.join("\n")
    );
}

#[test]
fn m110_b2_blank_rename_disables_ok_and_keeps_focus() {
    let mut h = harness(course_with_objects(), (1280.0, 900.0));
    let loaded = sample_pack(&mut h, "Harbour");
    h.editor
        .set_theme_pack_library(vec![pack_entry("harbour.cctheme", &loaded)]);
    h.editor.ui.theme_packs.manager_open = true;
    settle(&mut h);

    let rename_btn = scroll_find_text(&mut h, "theme_pack_manager", "Rename").unwrap();
    h.click_at(rename_btn);
    settle(&mut h);

    h.editor.ui.theme_packs.rename = Some(("harbour.cctheme".into(), "   ".into()));
    settle(&mut h);

    let ok_node = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("OK"))
        .cloned();
    let ok_disabled = ok_node.as_ref().is_some_and(|w| w.disabled);
    let ok_pos = scroll_find_text(&mut h, "theme_pack_manager", "OK").unwrap();
    let reqs = h.click_at_requests(ok_pos);
    assert!(
        reqs.is_empty(),
        "empty rename must not emit RenameThemePack"
    );

    let field_node = h
        .last_widgets
        .iter()
        .find(|w| w.role == egui::accesskit::Role::TextInput && w.label.as_deref() == Some("Name"))
        .cloned();
    if let Some(f) = field_node {
        h.click_at(f.bounds.center());
        settle(&mut h);
    }
    let focused_on_input = h.ctx.memory(|m| m.focused());
    press(&mut h, Key::Enter, Modifiers::NONE);
    let focused_after_enter = h.ctx.memory(|m| m.focused());

    assert!(
        ok_disabled && focused_after_enter == focused_on_input,
        "empty rename: ok_disabled={ok_disabled}, focused_on_input={focused_on_input:?}, focused_after_enter={focused_after_enter:?}"
    );
}

#[test]
fn m110_b2_rename_ends_when_its_pack_is_gone() {
    let mut h = harness(course_with_objects(), (1280.0, 900.0));
    let loaded = sample_pack(&mut h, "Harbour");
    h.editor
        .set_theme_pack_library(vec![pack_entry("harbour.cctheme", &loaded)]);
    h.editor.ui.theme_packs.manager_open = true;
    settle(&mut h);

    let rename_btn = scroll_find_text(&mut h, "theme_pack_manager", "Rename").unwrap();
    h.click_at(rename_btn);
    settle(&mut h);
    h.type_text("Draft");
    settle(&mut h);

    // Pack disappears from disk while manager is open.
    h.editor.set_theme_pack_library(Vec::new());
    settle(&mut h);
    assert!(
        h.editor.ui.theme_packs.rename.is_none(),
        "stale rename lingered after pack deleted from disk: {:?}",
        h.editor.ui.theme_packs.rename
    );
}

#[test]
fn m110_b2_design_commits_an_open_text_edit_first() {
    let mut h = harness(course_with_objects(), (1280.0, 720.0));
    h.editor.selection.slide = "slide1".into();
    h.editor.selection.set_many(["head".to_owned()]);
    let undo_before = h.editor.session.undo_names().len();

    crate::canvas::start_inline_edit(&mut h.editor, "head");
    if let Some(edit) = h.editor.ui.inline_edit.as_mut() {
        edit.buffer = "NEW UNSAVED TITLE".to_owned();
    }
    design_gallery::open(&mut h.editor, None);
    settle(&mut h);
    crate::slides::apply_layout(&mut h.editor, "builtin:cover-block");
    let undo_after = h.editor.session.undo_names().len();
    assert_eq!(
        undo_after,
        undo_before + 2,
        "one step for the text, one for the design"
    );
    let inline_open = h.editor.ui.inline_edit.is_some();
    let text_after = match &h
        .editor
        .session
        .course
        .play_slide("slide1")
        .unwrap()
        .object("head")
        .unwrap()
        .0
        .kind
    {
        coursecraft_course::ObjectKind::Text { text, .. } => text.clone(),
        _ => String::new(),
    };
    assert!(
        !inline_open && text_after == "NEW UNSAVED TITLE",
        "applying design mid-inline-edit left inline_edit={inline_open} with text={text_after:?} (undo {undo_before}->{undo_after})"
    );
}

#[test]
fn m110_b2_long_variant_name_stays_inside_the_dialog() {
    let long_variant = "A".repeat(80);
    let loaded = make_pack_with_layouts(
        &"B".repeat(80),
        vec![&long_variant],
        4,
        &"C".repeat(300),
        &"D".repeat(120),
        (0..50)
            .map(|i| format!("Credit line {i} {}", "x".repeat(40)))
            .collect(),
    );
    let mut bad = Vec::new();
    for size in [(1280.0_f32, 720.0_f32), (800.0, 600.0), (640.0, 480.0)] {
        let mut h = harness_light(course_with_objects(), size);
        h.editor.open_theme_pack(Ok(loaded.clone()), true);
        settle(&mut h);
        let dlg = h
            .ctx
            .memory(|m| m.area_rect(Id::unique("theme_pack_dialog")))
            .unwrap_or(Rect::NOTHING);
        if dlg.left() < 0.0 || dlg.right() > size.0 + 1.0 {
            bad.push(format!("size={size:?}: dlg={dlg:?} overflows screen"));
        }
    }
    assert!(
        bad.is_empty(),
        "Theme pack dialog overflows viewport on 80-char variant name:\n{}",
        bad.join("\n")
    );
}

#[test]
fn m110_b2_play_ends_the_hover_preview() {
    let mut h = harness(course_with_objects(), (1280.0, 720.0));
    design_gallery::open(&mut h.editor, None);
    settle(&mut h);
    let at = h.find_text_last("Cover block").unwrap() - egui::vec2(0.0, 56.0);
    h.hover_at(at);
    h.advance_time(0.5);
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.hover_preview.previewed_course().is_some());

    h.editor.open_preview();
    h.idle_frame();
    assert!(
        h.editor.ui.hover_preview.previewed_course().is_none(),
        "hover preview stayed active inside hover_preview after open_preview()"
    );
}

#[test]
fn m110_b2_no_pack_preview_while_editing_the_normal_state() {
    let mut h = harness(course_with_objects(), (1280.0, 720.0));
    let loaded = sample_pack(&mut h, "Harbour");
    h.editor
        .set_theme_pack_library(vec![pack_entry("harbour.cctheme", &loaded)]);
    h.editor.selection.slide = "slide1".into();
    h.editor.selection.set_many(["head".to_owned()]);
    h.editor.enter_edit_state("slide1", "head", "normal");
    h.editor.ui.theme_packs.open_list = true;
    settle(&mut h);
    let tile = h.find_text_last("Harbour").expect("Harbour tile");
    h.hover_at(tile);
    h.advance_time(0.5);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor.ui.hover_preview.previewed_course().is_none(),
        "hovering a pack tile in Themes list started a hover preview while editing Normal state"
    );
}

#[test]
fn m110_b2_designs_are_off_while_editing_the_normal_state() {
    let mut h = harness(course_with_objects(), (1280.0, 720.0));
    h.editor.selection.slide = "slide1".into();
    h.editor.selection.set_many(["head".to_owned()]);
    h.editor.enter_edit_state("slide1", "head", "normal");
    let avail = design_gallery::available(&h.editor);
    design_gallery::open(&mut h.editor, None);
    let opened = h.editor.ui.design_gallery.open;
    crate::slides::apply_layout(&mut h.editor, "builtin:cover-block");
    let state_still_open = h.editor.ui.editing_state.is_some();
    assert!(
        avail.is_err() && !opened,
        "Slide designs allowed in Normal-state edit mode: avail={avail:?}, opened={opened}, editing_state_still_open={state_still_open}"
    );
}

#[test]
fn m110_b2_no_pack_preview_while_editing_a_state() {
    let mut h = harness(course_with_objects(), (1280.0, 720.0));
    let loaded = sample_pack(&mut h, "Harbour");
    h.editor
        .set_theme_pack_library(vec![pack_entry("harbour.cctheme", &loaded)]);
    h.editor.selection.slide = "slide1".into();
    h.editor.selection.set_many(["head".to_owned()]);
    h.editor.run(
        "object.add_state",
        json!({ "slide": "slide1", "object": "head", "state": { "name": "Hover" } }),
    );
    h.editor.enter_edit_state("slide1", "head", "Hover");
    assert!(h.editor.is_editing_custom_state());
    h.editor.ui.theme_packs.open_list = true;
    settle(&mut h);
    let tile = h.find_text_last("Harbour");
    if let Some(pos) = tile {
        h.hover_at(pos);
        h.advance_time(0.5);
        h.idle_frame();
        h.idle_frame();
        let active = h.editor.ui.hover_preview.previewed_course().is_some();
        assert!(
            !active,
            "hovering a pack tile in Themes list started a hover preview during custom state edit"
        );
    }
}

#[test]
fn m110_b2_insert_slide_fits_a_640x480_window() {
    let mut h = harness(course_with_objects(), (640.0, 480.0));
    crate::insert_slide_dialog::open(
        &mut h.editor,
        crate::insert_slide_dialog::InsertSlideFilter::Designs,
    );
    settle(&mut h);
    let dlg = h
        .ctx
        .memory(|m| m.area_rect(Id::unique("insert_slide_dialog")))
        .unwrap_or(Rect::NOTHING);
    assert!(
        dlg.bottom() <= 481.0 && dlg.right() <= 641.0,
        "Insert Slide dialog overflows 640x480 viewport: {dlg:?}"
    );
}

#[test]
fn m110_b2_reports_and_ai_windows_keep_shortcuts_away() {
    let mut h = harness(course_with_objects(), (1280.0, 800.0));
    assert!(!h.editor.modal_dialog_open());
    h.editor.ui.translation_report = Some("Done".to_owned());
    assert!(h.editor.modal_dialog_open());
    h.editor.ui.translation_report = None;
    h.editor.ui.pptx_import_report = Some("Done".to_owned());
    assert!(h.editor.modal_dialog_open());
    h.editor.ui.pptx_import_report = None;
    h.editor.ui.ai_write.summary.open = true;
    assert!(h.editor.modal_dialog_open());
}

#[test]
fn m110_b2_escape_goes_to_preferences_over_the_gallery_and_the_manager() {
    for manager in [false, true] {
        let mut h = harness(course_with_objects(), (1280.0, 800.0));
        if manager {
            h.editor.ui.theme_packs.manager_open = true;
        } else {
            design_gallery::open(&mut h.editor, None);
        }
        settle(&mut h);
        h.editor.ui.prefs.open = true;
        settle(&mut h);
        key_esc(&mut h);
        assert!(!h.editor.ui.prefs.open, "manager={manager}");
        assert_eq!(h.editor.ui.theme_packs.manager_open, manager);
        assert_eq!(h.editor.ui.design_gallery.open, !manager);
    }
}

#[test]
fn m110_b2_an_arriving_pack_takes_over_from_insert_slide() {
    let mut h = harness(course_with_objects(), (1280.0, 800.0));
    crate::insert_slide_dialog::open(
        &mut h.editor,
        crate::insert_slide_dialog::InsertSlideFilter::Designs,
    );
    settle(&mut h);
    h.editor
        .open_theme_pack(Err("Damaged pack".to_owned()), true);
    settle(&mut h);
    key_esc(&mut h);
    assert!(!h.editor.ui.insert_slide_dialog.open);
    assert!(h.editor.ui.theme_packs.error.is_none());
}

#[test]
fn m110_r7_orphaned_delete_confirm_does_not_lock_keyboard() {
    let mut h = harness(course_with_objects(), (1280.0, 720.0));
    let loaded = sample_pack(&mut h, "Harbour");
    h.editor
        .set_theme_pack_library(vec![pack_entry("harbour.cctheme", &loaded)]);
    h.editor.ui.theme_packs.manager_open = false;
    h.editor.ui.theme_packs.confirm_delete = Some("harbour.cctheme".to_owned());
    settle(&mut h);
    assert!(h.editor.modal_dialog_open());

    // Escape reaches the delete confirmation even when manager_open is false.
    key_esc(&mut h);
    assert!(h.editor.ui.theme_packs.confirm_delete.is_none());
    assert!(!h.editor.modal_dialog_open());

    // Delete shortcut works again on the canvas.
    h.editor.selection.slide = "slide1".into();
    h.editor.selection.set_many(["head".to_owned()]);
    settle(&mut h);
    let before = h
        .editor
        .session
        .course
        .play_slide("slide1")
        .unwrap()
        .objects
        .len();
    press(&mut h, Key::Delete, Modifiers::NONE);
    let after = h
        .editor
        .session
        .course
        .play_slide("slide1")
        .unwrap()
        .objects
        .len();
    assert_eq!(
        after,
        before - 1,
        "Delete must work once confirm_delete closes"
    );
}

#[test]
fn m110_r7_undrawable_design_gallery_closes_instead_of_locking_keyboard() {
    let mut h = harness(course_with_objects(), (1280.0, 720.0));
    design_gallery::open(&mut h.editor, None);
    assert!(h.editor.ui.design_gallery.open);
    // Point selection at a missing slide so `design_gallery::data` returns None.
    h.editor.selection.slide = "no-such-slide".into();
    settle(&mut h);
    assert!(
        !h.editor.ui.design_gallery.open,
        "undrawable design gallery must close itself"
    );
    assert!(!h.editor.modal_dialog_open());
}

#[test]
fn m110_r7_file_page_welcome_and_close_project_never_lock_keyboard() {
    // 1. Opening File page closes design gallery / insert slide / command search so Esc returns.
    let mut h = harness(course_with_objects(), (1280.0, 720.0));
    design_gallery::open(&mut h.editor, None);
    h.editor.ui.insert_slide_dialog.open = true;
    h.editor.ui.command_search.open_fresh();
    settle(&mut h);
    crate::file_page::open(&mut h.editor);
    settle(&mut h);
    assert!(!h.editor.ui.design_gallery.open);
    assert!(!h.editor.ui.insert_slide_dialog.open);
    assert!(!h.editor.ui.command_search.open);
    assert!(!h.editor.modal_dialog_open());

    // Escape leaves File page back to the editor.
    key_esc(&mut h);
    assert!(!h.editor.ui.file_page.open);

    // 2. Theme pack manager opened over File page is still drawn and Escape closes it.
    crate::file_page::open(&mut h.editor);
    h.editor.ui.theme_packs.manager_open = true;
    settle(&mut h);
    assert!(h.editor.modal_dialog_open());
    key_esc(&mut h);
    assert!(!h.editor.ui.theme_packs.manager_open);
    assert!(!h.editor.modal_dialog_open());
    key_esc(&mut h);
    assert!(!h.editor.ui.file_page.open);

    // 3. Entering Welcome screen directly closes editor-only overlays instead of locking Esc.
    design_gallery::open(&mut h.editor, None);
    h.editor.ui.insert_slide_dialog.open = true;
    h.editor.ui.show_welcome = true;
    settle(&mut h);
    assert!(!h.editor.ui.design_gallery.open);
    assert!(!h.editor.ui.insert_slide_dialog.open);
    assert!(!h.editor.modal_dialog_open());

    // 4. close_project + replace_course leaves keyboard unlocked.
    theme_packs::open_save(&mut h.editor);
    settle(&mut h);
    assert!(h.editor.modal_dialog_open());
    h.editor.close_project(Session::new_course("Blank").course);
    settle(&mut h);
    assert!(!h.editor.modal_dialog_open());
    h.editor.replace_course(course_with_objects());
    settle(&mut h);
    assert!(!h.editor.modal_dialog_open());
}

#[test]
fn m110_r7_shortcuts_work_again_after_every_pack_window_closes() {
    for case in ["pack", "save", "manager", "delete", "error"] {
        let mut h = harness(course_with_objects(), (1280.0, 720.0));
        let loaded = sample_pack(&mut h, "Harbour");
        h.editor
            .set_theme_pack_library(vec![pack_entry("harbour.cctheme", &loaded)]);
        h.editor.selection.slide = "slide1".into();
        h.editor.selection.set_many(["head".to_owned()]);
        settle(&mut h);

        match case {
            "pack" => h.editor.open_theme_pack(Ok(loaded), true),
            "save" => theme_packs::open_save(&mut h.editor),
            "manager" => h.editor.ui.theme_packs.manager_open = true,
            "delete" => {
                h.editor.ui.theme_packs.manager_open = true;
                h.editor.ui.theme_packs.confirm_delete = Some("harbour.cctheme".into());
            }
            "error" => h.editor.open_theme_pack(Err("Damaged pack".into()), true),
            other => panic!("unknown {other}"),
        }
        settle(&mut h);
        // Close with Escape (twice for delete-over-manager).
        key_esc(&mut h);
        if case == "delete" {
            key_esc(&mut h);
        }
        assert!(
            !h.editor.modal_dialog_open(),
            "{case}: modal still open after Esc"
        );
        if let Some(id) = h.ctx.memory(|m| m.focused()) {
            h.ctx.memory_mut(|m| m.surrender_focus(id));
        }
        settle(&mut h);

        let before = h
            .editor
            .session
            .course
            .play_slide("slide1")
            .unwrap()
            .objects
            .len();
        press(&mut h, Key::Delete, Modifiers::NONE);
        assert_eq!(
            h.editor
                .session
                .course
                .play_slide("slide1")
                .unwrap()
                .objects
                .len(),
            before - 1,
            "{case}: Delete did not work after closing"
        );
        press(&mut h, Key::Z, Modifiers::COMMAND);
        assert_eq!(
            h.editor
                .session
                .course
                .play_slide("slide1")
                .unwrap()
                .objects
                .len(),
            before,
            "{case}: Undo did not work after closing"
        );
    }
}

#[test]
fn m110_r7_text_fields_in_save_pack_dialog_take_delete_and_undo() {
    let mut h = harness(course_with_objects(), (1280.0, 720.0));
    h.editor.selection.slide = "slide1".into();
    h.editor.selection.set_many(["head".to_owned()]);
    h.editor.run(
        "object.set_opacity",
        json!({ "slide": "slide1", "object": "head", "opacity": 0.6 }),
    );
    let course_before = json_of(&h);
    let undo_before = h.editor.session.undo_names().len();

    theme_packs::open_save(&mut h.editor);
    settle(&mut h);

    // Click inside the Name text field (starts with "Hunt Course"), select all and type "MyPack".
    let name_pos = h
        .find_text_last("Hunt Course")
        .expect("Name field text visible");
    h.click_at(name_pos);
    settle(&mut h);
    press(&mut h, Key::A, Modifiers::COMMAND);
    h.frame(vec![Event::Text("MyPack".to_owned())]);
    h.idle_frame();
    assert!(
        h.find_text_last("MyPack").is_some(),
        "Name field must receive typed text"
    );
    // Move left once so Delete removes 'k' -> "MyPac", then Cmd+Z undoes back to "MyPack".
    press(&mut h, Key::ArrowLeft, Modifiers::NONE);
    press(&mut h, Key::Delete, Modifiers::NONE);
    assert!(
        h.find_text_last("MyPac").is_some() && h.find_text_last("MyPack").is_none(),
        "Name field must take Delete"
    );
    press(&mut h, Key::Z, Modifiers::COMMAND);
    assert!(
        h.find_text_last("MyPack").is_some() || h.find_text_last("Hunt Course").is_some(),
        "Name field must take Undo"
    );

    // Course behind the dialog must be completely untouched (no object deleted, no course undo).
    assert_eq!(json_of(&h), course_before);
    assert_eq!(h.editor.session.undo_names().len(), undo_before);
}
