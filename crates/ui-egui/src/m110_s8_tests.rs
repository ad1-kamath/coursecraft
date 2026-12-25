//! M110 s8: theme packs in the editor.

use std::sync::Arc;

use egui::{Key, Modifiers};

use crate::test_harness::TestHarness;
use crate::theme_packs::{self, Sample};
use crate::{EditorRequest, LoadedPack, PackTarget, ThemePackEntry, load_pack, pack_file_name};

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");
const SIZE: (f32, f32) = (1280.0, 900.0);

fn harness() -> TestHarness {
    let course = coursecraft_course::Course::from_json(HELLO).unwrap_or_else(|e| panic!("{e}"));
    let mut h = TestHarness::new_with_size(course, SIZE);
    h.editor.set_theme_pack_support(true);
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        ..crate::dock::LayoutPrefs::default()
    });
    settle(&mut h);
    h
}

fn settle(h: &mut TestHarness) {
    for _ in 0..6 {
        h.idle_frame();
    }
}

fn pack(h: &mut TestHarness, name: &str) -> LoadedPack {
    theme_packs::sample_pack(&mut h.editor, name, "#0B5FA5").unwrap_or_else(|| panic!("no pack"))
}

fn open_pack(h: &mut TestHarness, name: &str) -> LoadedPack {
    let loaded = pack(h, name);
    h.editor.open_theme_pack(Ok(loaded.clone()), true);
    settle(h);
    loaded
}

fn click(h: &mut TestHarness, label: &str) -> Vec<EditorRequest> {
    let at = h
        .find_text_last(label)
        .unwrap_or_else(|| panic!("nothing says {label}"));
    let mut requests = h.click_at_requests(at);
    requests.extend(h.idle_frame());
    settle(h);
    requests
}

fn json_of(h: &TestHarness) -> String {
    serde_json::to_string(&h.editor.session.course).unwrap_or_else(|e| panic!("{e}"))
}

fn entry(key: &str, loaded: &LoadedPack) -> ThemePackEntry {
    ThemePackEntry::new(key.to_owned(), Ok(loaded.clone()))
}

#[test]
fn m110_s8_apply_in_the_dialog_is_one_undo_step() {
    let mut h = harness();
    let before = json_of(&h);
    open_pack(&mut h, "Harbour");
    assert_eq!(json_of(&h), before, "showing a pack adds nothing");
    click(&mut h, "Apply");
    assert_ne!(json_of(&h), before);
    assert!(h.editor.ui.theme_packs.dialog.is_none());
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(json_of(&h), before);
}

#[test]
fn m110_s8_cancel_leaves_the_course_as_it_was() {
    let mut h = harness();
    let before = json_of(&h);
    open_pack(&mut h, "Harbour");
    click(&mut h, "Cancel");
    assert!(h.editor.ui.theme_packs.dialog.is_none());
    assert_eq!(json_of(&h), before);
}

#[test]
fn m110_s8_the_same_pack_again_says_nothing_would_change() {
    let mut h = harness();
    let loaded = open_pack(&mut h, "Harbour");
    h.editor.apply_open_theme_pack();
    let applied = json_of(&h);
    h.editor.open_theme_pack(Ok(loaded), false);
    settle(&mut h);
    assert!(h.find_text_containing("Nothing would change").is_some());
    click(&mut h, "Apply");
    assert!(h.editor.ui.theme_packs.dialog.is_some(), "Apply is off");
    assert_eq!(json_of(&h), applied);
}

#[test]
fn m110_s8_colours_and_fonts_only_brings_no_designs() {
    let mut h = harness();
    open_pack(&mut h, "Harbour");
    click(&mut h, "Colours and fonts only");
    click(&mut h, "Apply");
    assert!(h.editor.session.course.masters.is_empty());
    assert!(h.editor.session.course.templates.is_empty());
    assert_eq!(h.editor.session.course.theme.accent.0, "#0B5FA5");
}

#[test]
fn m110_s8_library_and_dialog_survive_another_course() {
    let mut h = harness();
    let loaded = open_pack(&mut h, "Harbour");
    h.editor
        .set_theme_pack_library(vec![entry("harbour.cctheme", &loaded)]);
    let course = h.editor.session.course.clone();
    h.editor.replace_course(course.clone());
    assert_eq!(h.editor.ui.theme_packs.library.len(), 1);
    assert!(h.editor.ui.theme_packs.library_available);
    assert!(h.editor.ui.theme_packs.dialog.is_some());
    h.editor.close_project(course);
    assert_eq!(h.editor.ui.theme_packs.library.len(), 1);
    assert!(h.editor.ui.theme_packs.dialog.is_some());
}

#[test]
fn m110_s8_the_start_page_offers_a_new_course_with_the_pack() {
    let mut h = harness();
    let loaded = pack(&mut h, "Harbour");
    h.editor.ui.show_welcome = true;
    h.editor.ui.has_loaded_course = false;
    let before = json_of(&h);
    h.editor.open_theme_pack(Ok(loaded), true);
    settle(&mut h);
    let requests = click(&mut h, "New course with this pack");
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, EditorRequest::NewCourseWithThemePack))
    );
    assert_eq!(json_of(&h), before, "the app makes the course first");
}

#[test]
fn m110_s8_the_themes_list_has_headings_packs_and_actions() {
    let mut h = harness();
    theme_packs::open_sample(&mut h.editor, Sample::List);
    settle(&mut h);
    for label in [
        "Themes",
        "Theme packs",
        "Open theme pack…",
        "Save theme as pack…",
        "Manage theme packs…",
    ] {
        assert!(h.find_text_last(label).is_some(), "missing {label}");
    }
    // Pack names are wrapped in direction marks.
    assert!(h.find_text_containing("Harbour").is_some());
    let requests = click(&mut h, "Open theme pack…");
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, EditorRequest::PickThemePack))
    );
}

#[test]
fn m110_s8_pointing_at_a_pack_previews_its_colours() {
    let mut h = harness();
    theme_packs::open_sample(&mut h.editor, Sample::List);
    settle(&mut h);
    let before = json_of(&h);
    let at = h
        .find_text_containing_last("Harbour")
        .unwrap_or_else(|| panic!("no pack in the list"));
    h.hover_at(at);
    for _ in 0..4 {
        h.advance_time(0.3);
        h.idle_frame();
    }
    let shown = h.editor.ui.hover_preview.previewed_course();
    assert_eq!(
        shown.map(|c| c.theme.accent.0.clone()),
        Some("#0B5FA5".to_owned()),
        "the slide shows the pack's colours"
    );
    assert_eq!(json_of(&h), before);
}

#[test]
fn m110_s8_save_stays_open_until_the_file_is_written() {
    let mut h = harness();
    theme_packs::open_save(&mut h.editor);
    settle(&mut h);
    let before = json_of(&h);
    let requests = click(&mut h, "Save to my theme packs");
    let (file_name, bytes, target) = requests
        .into_iter()
        .find_map(|r| match r {
            EditorRequest::SaveThemePack {
                file_name,
                bytes,
                target,
            } => Some((file_name, bytes, target)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("nothing to write"));
    assert!(file_name.ends_with(".cctheme"));
    assert_eq!(target, PackTarget::Library { replace: None });
    assert!(load_pack(&bytes).is_ok());
    assert_eq!(json_of(&h), before, "saving does not change the course");
    assert!(h.editor.ui.theme_packs.save.is_some());
    h.editor
        .theme_pack_saved(Err("The disk is full".to_owned()));
    settle(&mut h);
    assert!(h.find_text_containing("The disk is full").is_some());
    h.editor.theme_pack_saved(Ok(()));
    assert!(h.editor.ui.theme_packs.save.is_none());
}

#[test]
fn m110_s8_replace_keeps_the_pack_id() {
    let mut h = harness();
    let old = pack(&mut h, "Harbour");
    let id = old.pack.description.id.clone();
    h.editor
        .set_theme_pack_library(vec![entry("harbour.cctheme", &old)]);
    theme_packs::open_save(&mut h.editor);
    if let Some(save) = &mut h.editor.ui.theme_packs.save {
        save.name = "Harbour".to_owned();
    }
    settle(&mut h);
    click(&mut h, "Replace it");
    let requests = click(&mut h, "Save to my theme packs");
    let saved = requests.into_iter().find_map(|r| match r {
        EditorRequest::SaveThemePack { bytes, target, .. } => Some((bytes, target)),
        _ => None,
    });
    let (bytes, target) = saved.unwrap_or_else(|| panic!("nothing to write"));
    assert_eq!(
        target,
        PackTarget::Library {
            replace: Some("harbour.cctheme".to_owned())
        }
    );
    let written = load_pack(&bytes).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(written.pack.description.id, id);
}

#[test]
fn m110_s8_delete_asks_first() {
    let mut h = harness();
    theme_packs::open_sample(&mut h.editor, Sample::Delete);
    settle(&mut h);
    assert!(h.find_text_containing("Delete “").is_some());
    let requests = click(&mut h, "Delete theme pack");
    assert!(
        requests.iter().any(
            |r| matches!(r, EditorRequest::DeleteThemePack { key } if key == "harbour.cctheme")
        )
    );
}

#[test]
fn m110_s8_escape_closes_the_pack_dialog() {
    let mut h = harness();
    open_pack(&mut h, "Harbour");
    h.press(Key::Escape, Modifiers::NONE);
    settle(&mut h);
    assert!(h.editor.ui.theme_packs.dialog.is_none());
}

#[test]
fn m110_s8_command_search_finds_each_installed_pack() {
    let mut h = harness();
    let loaded = pack(&mut h, "Harbour");
    h.editor
        .set_theme_pack_library(vec![entry("harbour.cctheme", &loaded)]);
    h.press(Key::K, Modifiers::COMMAND);
    settle(&mut h);
    h.type_text("theme pack");
    settle(&mut h);
    assert!(
        h.find_text_containing("Apply theme pack: ").is_some(),
        "no entry for the installed pack"
    );
}

#[test]
fn m110_s8_broken_files_are_refused_in_plain_words() {
    for bytes in [&b""[..], &b"not a zip"[..], &[0x50, 0x4B, 3, 4, 0, 0][..]] {
        let Err(reason) = load_pack(bytes) else {
            panic!("accepted a broken file");
        };
        assert!(reason.starts_with("The file is damaged"), "{reason}");
    }
}

#[test]
fn m110_s8_file_names_are_safe_everywhere() {
    for name in [
        "../../etc/passwd",
        "CON",
        "lpt1",
        "   ",
        "a/b\\c:d*e?f\"g<h>i|j",
        "Étude «1»",
        &"x".repeat(500),
    ] {
        let file = pack_file_name(name);
        let stem = file.strip_suffix(".cctheme").unwrap_or_default();
        assert!(!stem.is_empty() && stem.len() <= 200, "{file}");
        assert!(
            stem.chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_'),
            "{file}"
        );
        assert!(!["con", "lpt1"].contains(&stem), "{file}");
    }
}

#[test]
fn m110_s8_the_windows_are_translated() {
    for (which, english) in [
        (Sample::Pack, "What will happen"),
        (Sample::Save, "Save theme as pack"),
        (Sample::Manager, "Manage theme packs"),
        (Sample::Error, "Theme pack problem"),
    ] {
        let mut h = harness();
        h.editor.set_language("pseudo");
        theme_packs::open_sample(&mut h.editor, which);
        settle(&mut h);
        assert!(
            h.find_text(english).is_none(),
            "{english} is not translated"
        );
    }
}

/// The harbour sample with a picture on its master, under a name the course also uses.
fn pack_with_picture(h: &mut TestHarness, bytes: &[u8]) -> LoadedPack {
    let mut loaded = pack(h, "Harbour");
    let inner = Arc::make_mut(&mut loaded.pack);
    let picture = serde_json::from_value(serde_json::json!({
        "id": "made-up-picture",
        "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 },
        "kind": { "type": "image", "src": "images/logo.png", "alt": "" }
    }))
    .unwrap_or_else(|e| panic!("{e}"));
    if let Some(master) = inner.course.masters.first_mut() {
        master.objects.push(picture);
    }
    inner.media = vec![("images/logo.png".to_owned(), bytes.to_vec())];
    loaded
}

#[test]
fn m110_s8_pack_pictures_arrive_beside_a_course_file_of_the_same_name() {
    let mut h = harness();
    h.editor
        .add_raw_media("images/logo.png".to_owned(), Arc::from(&b"ours"[..]));
    let loaded = pack_with_picture(&mut h, b"theirs");
    h.editor.open_theme_pack(Ok(loaded.clone()), true);
    settle(&mut h);
    click(&mut h, "Apply");
    let used = coursecraft_course::theme_pack_media_keys(&h.editor.session.course);
    assert!(!used.is_empty(), "the pack's picture is used");
    let held = |name: &str| {
        h.editor
            .media
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, b)| b.to_vec())
    };
    for name in &used {
        assert_eq!(held(name), Some(b"theirs".to_vec()), "{name}");
    }
    assert_eq!(held("images/logo.png"), Some(b"ours".to_vec()));
    h.editor.open_theme_pack(Ok(loaded), true);
    settle(&mut h);
    assert!(h.find_text_containing("Nothing would change").is_some());
}

#[test]
fn m110_s8_a_pack_with_only_a_new_picture_can_replace_the_copy() {
    let mut h = harness();
    let old = pack_with_picture(&mut h, b"old");
    let new = pack_with_picture(&mut h, b"new");
    h.editor
        .set_theme_pack_library(vec![entry("harbour.cctheme", &old)]);
    h.editor.open_theme_pack(Ok(new), true);
    settle(&mut h);
    assert!(h.find_text_last("Replace my copy").is_some());
    h.editor.open_theme_pack(Ok(old), true);
    settle(&mut h);
    assert!(h.find_text_last("In my theme packs").is_some());
}

#[test]
fn m110_s8_an_unticked_design_is_not_written() {
    let mut h = harness();
    theme_packs::sample_own_look(&mut h.editor);
    theme_packs::open_save(&mut h.editor);
    settle(&mut h);
    let title = h.editor.session.course.masters[1].title.clone();
    click(&mut h, &crate::i18n::ltr(&title));
    let requests = click(&mut h, "Save to my theme packs");
    let bytes = requests.into_iter().find_map(|r| match r {
        EditorRequest::SaveThemePack { bytes, .. } => Some(bytes),
        _ => None,
    });
    let written = load_pack(&bytes.unwrap_or_else(|| panic!("nothing to write")))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(written.pack.course.masters.iter().all(|m| m.title != title));
    assert!(!written.pack.course.masters.is_empty());
}

#[test]
fn m110_s8_escape_closes_only_the_window_on_top() {
    let mut h = harness();
    theme_packs::open_sample(&mut h.editor, Sample::Delete);
    settle(&mut h);
    h.press(Key::Escape, Modifiers::NONE);
    settle(&mut h);
    assert!(h.editor.ui.theme_packs.confirm_delete.is_none());
    assert!(h.editor.ui.theme_packs.manager_open);
    open_pack(&mut h, "Orchard");
    h.press(Key::Escape, Modifiers::NONE);
    settle(&mut h);
    assert!(h.editor.ui.theme_packs.dialog.is_none());
    assert!(h.editor.ui.theme_packs.manager_open);
    h.press(Key::Escape, Modifiers::NONE);
    settle(&mut h);
    assert!(!h.editor.ui.theme_packs.manager_open);
}

#[test]
fn m110_s8_closing_the_manager_drops_the_delete_question() {
    let mut h = harness();
    theme_packs::open_sample(&mut h.editor, Sample::Delete);
    settle(&mut h);
    click(&mut h, "Close");
    assert!(!h.editor.ui.theme_packs.manager_open);
    assert!(h.editor.ui.theme_packs.confirm_delete.is_none());
}

const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

#[test]
fn m110_s8_apply_pack_flushes_inline_edit_and_respects_state_edit_mode() {
    use coursecraft_course::ObjectKind;

    // 1. Inline text edit is flushed before Apply, leaving two clean undo steps.
    let mut h = harness();
    let slide_id = h.editor.selection.slide.clone();
    let old_accent = h.editor.session.course.theme.accent.0.clone();
    let obj_id = h
        .editor
        .session
        .course
        .play_slide(&slide_id)
        .unwrap_or_else(|| panic!("slide"))
        .objects
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::Text { .. }))
        .unwrap_or_else(|| panic!("text object"))
        .id
        .clone();
    let read_text_and_color = |h: &TestHarness| -> (String, Option<String>) {
        match &h
            .editor
            .session
            .course
            .play_slide(&slide_id)
            .unwrap_or_else(|| panic!("slide"))
            .object(&obj_id)
            .unwrap_or_else(|| panic!("obj"))
            .0
            .kind
        {
            ObjectKind::Text { text, runs, .. } => (
                text.clone(),
                runs.first()
                    .and_then(|r| r.color.as_ref())
                    .map(|c| c.0.clone()),
            ),
            _ => panic!("expected text"),
        }
    };

    h.editor.run(
        "text.style_range",
        serde_json::json!({
            "slide": slide_id,
            "object": obj_id,
            "start": 0,
            "end": 5,
            "color": old_accent
        }),
    );
    let (original_text, _) = read_text_and_color(&h);
    let undo_before = h.editor.undo_len_for_test();

    crate::canvas::start_inline_edit(&mut h.editor, &obj_id);
    if let Some(edit) = h.editor.ui.inline_edit.as_mut() {
        edit.buffer = "Typed headline".to_owned();
    }

    let loaded = theme_packs::sample_pack(&mut h.editor, "Crimson", "#B4531F")
        .unwrap_or_else(|| panic!("pack"));
    h.editor.open_theme_pack(Ok(loaded), true);
    settle(&mut h);
    click(&mut h, "Apply");

    assert!(
        h.editor.ui.inline_edit.is_none(),
        "inline edit must be closed"
    );
    assert_eq!(h.editor.undo_len_for_test(), undo_before + 2);
    let (after_apply_text, after_apply_color) = read_text_and_color(&h);
    assert_eq!(after_apply_text, "Typed headline");
    assert_eq!(after_apply_color.as_deref(), Some("#B4531F"));

    // Undo #1: restores the old look while keeping the exact text as typed.
    h.editor.run("edit.undo", serde_json::json!({}));
    let (after_undo1_text, after_undo1_color) = read_text_and_color(&h);
    assert_eq!(after_undo1_text, "Typed headline");
    assert_eq!(after_undo1_color.as_deref(), Some(old_accent.as_str()));
    assert_eq!(h.editor.session.course.theme.accent.0, old_accent);

    // Undo #2: restores the original text before typing.
    h.editor.run("edit.undo", serde_json::json!({}));
    let (after_undo2_text, _) = read_text_and_color(&h);
    assert_eq!(after_undo2_text, original_text);

    // 2. Normal-state edit mode blocks Apply just like custom state edit mode.
    let mut h2 = harness();
    let slide2 = h2.editor.selection.slide.clone();
    let obj2 = h2
        .editor
        .session
        .course
        .play_slide(&slide2)
        .unwrap_or_else(|| panic!("slide"))
        .objects[0]
        .id
        .clone();
    h2.editor.enter_edit_state(&slide2, &obj2, "normal");
    let before2 = json_of(&h2);
    open_pack(&mut h2, "Harbour");
    assert!(
        h2.find_text_containing("Not available inside a state")
            .is_some()
    );
    click(&mut h2, "Apply");
    assert!(h2.editor.ui.theme_packs.dialog.is_some());
    assert!(h2.editor.ui.editing_state.is_some());
    assert_eq!(json_of(&h2), before2);
}

#[test]
fn m110_s8_escape_and_save_callback_respect_stacked_theme_pack_dialogs() {
    // 1. PackDialog + Error: Escape closes only Error.
    {
        let mut h = harness();
        open_pack(&mut h, "Harbour");
        h.editor.theme_pack_added(Err("Disk full".to_owned()));
        settle(&mut h);
        assert!(h.editor.ui.theme_packs.dialog.is_some());
        assert!(h.editor.ui.theme_packs.error.is_some());
        h.press(Key::Escape, Modifiers::NONE);
        settle(&mut h);
        assert!(h.editor.ui.theme_packs.error.is_none());
        assert!(h.editor.ui.theme_packs.dialog.is_some());
    }

    // 2. DeleteConfirm + PackDialog: Escape closes only PackDialog.
    {
        let mut h = harness();
        theme_packs::open_sample(&mut h.editor, Sample::Delete);
        open_pack(&mut h, "Orchard");
        h.press(Key::Escape, Modifiers::NONE);
        settle(&mut h);
        assert!(h.editor.ui.theme_packs.dialog.is_none());
        assert!(h.editor.ui.theme_packs.confirm_delete.is_some());
    }

    // 3. SaveDialog draft + PackDialog "Add to my theme packs": SaveDialog stays open intact.
    {
        let mut h = harness();
        theme_packs::open_save(&mut h.editor);
        if let Some(save) = &mut h.editor.ui.theme_packs.save {
            save.name = "Unsaved Draft".to_owned();
            save.description = "Carefully written notes".to_owned();
        }
        open_pack(&mut h, "Orchard");
        let requests = click(&mut h, "Add to my theme packs");
        assert!(requests.iter().any(|r| matches!(
            r,
            EditorRequest::SaveThemePack {
                target: PackTarget::AddToLibrary { replace: None },
                ..
            }
        )));
        h.editor.theme_pack_added(Ok(()));
        let save = h
            .editor
            .ui
            .theme_packs
            .save
            .as_ref()
            .unwrap_or_else(|| panic!("SaveDialog was wiped"));
        assert_eq!(save.name, "Unsaved Draft");
        assert_eq!(save.description, "Carefully written notes");
    }
}

#[test]
fn m110_s8_manager_thumbnail_keeps_first_design_media() {
    let mut h = harness();
    let mut loaded = pack(&mut h, "HeroPack");
    let inner = Arc::make_mut(&mut loaded.pack);
    inner.course.masters[1].objects.push(
        serde_json::from_value(serde_json::json!({
            "id": "hero-img",
            "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 120.0 },
            "kind": { "type": "image", "src": "images/hero.png", "alt": "" }
        }))
        .unwrap_or_else(|e| panic!("{e}")),
    );
    if inner.course.masters.len() > 2 {
        inner.course.masters[2].objects.push(
            serde_json::from_value(serde_json::json!({
                "id": "other-img",
                "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 120.0 },
                "kind": { "type": "image", "src": "images/other.png", "alt": "" }
            }))
            .unwrap_or_else(|e| panic!("{e}")),
        );
    }
    inner.media = vec![
        ("images/hero.png".to_owned(), TINY_PNG.to_vec()),
        ("images/other.png".to_owned(), TINY_PNG.to_vec()),
    ];

    let entry = ThemePackEntry::new("hero.cctheme".to_owned(), Ok(loaded));
    let look = entry.look.as_ref().unwrap_or_else(|| panic!("look"));
    assert!(
        look.media.iter().any(|(k, _)| k == "images/hero.png"),
        "first design media must be kept for manager thumbnail"
    );
    assert!(
        look.media.iter().all(|(k, _)| k != "images/other.png"),
        "later design media should not be kept on entry.look"
    );

    // Open Manager with > 6 packs and confirm thumbnails compose within the shared frame budget.
    let mut many = vec![entry];
    for i in 0..8 {
        let p = pack(&mut h, &format!("Pack {i}"));
        many.push(ThemePackEntry::new(format!("pack-{i}.cctheme"), Ok(p)));
    }
    h.editor.set_theme_pack_library(many);
    h.editor.ui.theme_packs.manager_open = true;
    h.idle_frame();
    let composed_frame_1 = h.editor.ui.theme_packs.manager_composed_count();
    assert!(
        composed_frame_1 <= 6,
        "shared per-frame budget must cap manager thumbnails at 6, got {composed_frame_1}"
    );
    settle(&mut h);
    assert!(h.find_text_containing("HeroPack").is_some());
    assert!(
        h.editor
            .ui
            .theme_packs
            .manager_media_has("hero.cctheme", "images/hero.png"),
        "manager thumbnail media store must contain the first design's image"
    );
}

#[test]
fn m110_s8_manager_rename_focuses_text_field() {
    let mut h = harness();
    theme_packs::open_sample(&mut h.editor, Sample::Manager);
    settle(&mut h);
    click(&mut h, "Rename");
    let focused_input = h.ctx.memory(|m| m.focused());
    assert!(
        focused_input.is_some(),
        "clicking Rename must focus the name input"
    );
    h.type_text(" Plus");
    settle(&mut h);
    let (_, typed) = h
        .editor
        .ui
        .theme_packs
        .rename
        .as_ref()
        .unwrap_or_else(|| panic!("rename active"));
    assert!(
        typed.ends_with(" Plus"),
        "typing immediately after clicking Rename should edit the name: {typed:?}"
    );
    h.press(Key::Escape, Modifiers::NONE);
    settle(&mut h);
    assert!(h.editor.ui.theme_packs.rename.is_none());
    let returned_focus = h.ctx.memory(|m| m.focused());
    assert!(
        returned_focus.is_some() && returned_focus != focused_input,
        "Escape should return focus to the row's Rename button"
    );
}

#[test]
fn m110_s8_save_dialog_enforces_limits_with_plain_translated_messages() {
    // 1. Credits > 50 lines and > 200-char line are blocked before clicking Save.
    let mut h = harness();
    theme_packs::open_save(&mut h.editor);
    if let Some(save) = &mut h.editor.ui.theme_packs.save {
        save.name = "Credits Test".to_owned();
        save.credits = (1..=55)
            .map(|i| format!("Line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
    }
    settle(&mut h);
    assert!(h.find_text_containing("50 credit lines").is_some());
    assert!(click(&mut h, "Save to my theme packs").is_empty());

    if let Some(save) = &mut h.editor.ui.theme_packs.save {
        save.credits = "x".repeat(201);
    }
    settle(&mut h);
    assert!(h.find_text_containing("200 characters").is_some());
    assert!(click(&mut h, "Save to my theme packs").is_empty());

    // 2. Unticking all masters shows plain translated wording with no raw JSON path `(/masters)`.
    let mut h2 = harness();
    theme_packs::sample_own_look(&mut h2.editor);
    theme_packs::open_save(&mut h2.editor);
    if let Some(save) = &mut h2.editor.ui.theme_packs.save {
        save.masters.clear();
        save.templates.clear();
    }
    settle(&mut h2);
    assert!(h2.find_text_containing("(/masters)").is_none());
    assert!(
        h2.find_text_containing("Choose at least one slide master or design")
            .is_some()
    );

    // 3. 100 ticked layouts with unticked parent master (101 total) is blocked with plain message.
    let mut h3 = harness();
    theme_packs::sample_own_look(&mut h3.editor);
    let base_layout = h3.editor.session.course.masters[1].clone();
    for i in 0..100 {
        let mut l = base_layout.clone();
        l.id = format!("extra-layout-{i}");
        l.title = format!("Extra {i}");
        h3.editor.session.course.masters.push(l);
    }
    theme_packs::open_save(&mut h3.editor);
    if let Some(save) = &mut h3.editor.ui.theme_packs.save {
        save.masters = h3.editor.session.course.masters[1..=100]
            .iter()
            .map(|m| m.id.clone())
            .collect();
        save.templates.clear();
    }
    settle(&mut h3);
    assert!(h3.find_text_containing("(/masters)").is_none());
    assert!(
        h3.find_text_containing("at most 100 slide masters")
            .is_some()
    );
    assert!(click(&mut h3, "Save to my theme packs").is_empty());
}
