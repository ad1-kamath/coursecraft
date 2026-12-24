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
    let requests = click(&mut h, "Delete");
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
