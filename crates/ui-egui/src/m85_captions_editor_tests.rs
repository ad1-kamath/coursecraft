//! Step s6 tests for the Closed Captions editor, WebVTT/SRT export, and delete.

use std::sync::Arc;

use coursecraft_course::ObjectKind;
use coursecraft_engine::Session;
use coursecraft_media::{Cue, parse_webvtt};
use coursecraft_playback::NullBackend;
use serde_json::json;

use crate::captions_editor::{
    CaptionRow, CaptionsEditorState, close_captions_editor, delete_captions, export_captions,
    format_cue_time, parse_cue_time, save_captions_editor, start_playback, tick_playback,
};
use crate::ribbon::contextual;
use crate::ribbon::spec::{Action, CONTEXT_TABS, Context, ContextOp, Menu, UiMenu};
use crate::test_harness::TestHarness;
use crate::{EditorRequest, PendingImagePick};

fn harness_with_audio(src: &str, captions: Option<(&str, &str)>) -> (TestHarness, String, String) {
    let mut h = TestHarness::new_with_size(
        Session::blank("Captions Editor Test").course,
        (2400.0, 1400.0),
    );
    h.editor.ui.ribbon.visible = true;
    let slide_id = h.editor.session.course.scenes[0].slides[0].id.clone();
    h.editor.selection = crate::Selection::new(slide_id.clone());

    h.editor
        .media
        .push(src.to_owned(), Arc::from(b"RIFFfakewav".as_slice()));
    if let Some((cap_src, cap_text)) = captions {
        h.editor
            .media
            .push(cap_src.to_owned(), Arc::from(cap_text.as_bytes()));
    }

    let mut kind = json!({ "type": "audio", "src": src });
    if let Some((cap_src, _)) = captions {
        kind["captions"] = json!(cap_src);
    }

    let added = h
        .editor
        .run(
            "object.add",
            json!({
                "slide": slide_id,
                "kind": kind,
                "frame": { "x": 40.0, "y": 40.0, "w": 64.0, "h": 64.0 }
            }),
        )
        .expect("add audio object");
    let obj_id = added["id"].as_str().expect("object id").to_owned();
    h.editor.selection.set_many([obj_id.as_str()]);
    (h, slide_id, obj_id)
}

fn captions_of(h: &TestHarness, slide_id: &str, obj_id: &str) -> Option<String> {
    let slide = h.editor.session.course.slide(slide_id)?;
    let (obj, _) = slide.object(obj_id)?;
    match &obj.kind {
        ObjectKind::Audio { captions, .. } | ObjectKind::Video { captions, .. } => captions.clone(),
        _ => None,
    }
}

#[test]
fn m85_s6_time_helpers_and_validation() {
    assert_eq!(format_cue_time(0), "00:00.000");
    assert_eq!(format_cue_time(65_432), "01:05.432");
    assert_eq!(format_cue_time(3_723_004), "01:02:03.004");

    assert_eq!(parse_cue_time("00:01.250"), Some(1_250));
    assert_eq!(parse_cue_time("01:02:03.004"), Some(3_723_004));
    assert_eq!(parse_cue_time("0:03.0"), Some(3_000));
    assert_eq!(parse_cue_time("1:05.5"), Some(65_500));
    assert_eq!(parse_cue_time("1:30"), Some(90_000));
    assert_eq!(parse_cue_time("05"), Some(5_000));
    assert_eq!(parse_cue_time("5.25"), Some(5_250));
    assert_eq!(parse_cue_time("00:00:01,500"), Some(1_500));
    assert_eq!(parse_cue_time(""), None);
    assert_eq!(parse_cue_time("00:60"), None);
    assert_eq!(parse_cue_time("abc"), None);

    let mut st = CaptionsEditorState::default();
    st.add_cue();
    assert_eq!(st.cues.len(), 1);
    assert_eq!(st.cues[0].start, "00:00.000");
    assert_eq!(st.cues[0].end, "00:02.000");
    // Empty text is rejected.
    assert!(st.build_cues().is_err());

    st.cues[0].text = "First\r\rline".to_owned();
    st.add_cue();
    assert_eq!(st.cues[1].start, "00:02.000");
    assert_eq!(st.cues[1].end, "00:04.000");
    st.cues[1].end = "00:01.000".to_owned();
    st.cues[1].text = "Bad range".to_owned();
    assert!(st.build_cues().is_err());

    st.remove_cue(1);
    let built = st.build_cues().expect("valid single cue");
    assert_eq!(
        built,
        vec![Cue {
            start_ms: 0,
            end_ms: 2_000,
            text: "First\nline".to_owned(),
        }]
    );
}

#[test]
fn m85_s6_captions_edit_export_vtt_and_srt_import_roundtrip() {
    let (mut h, slide_id, obj_id) = harness_with_audio("media/voice.wav", None);

    h.editor.open_captions_editor(&slide_id, &obj_id);
    assert!(h.editor.ui.captions_editor.open);
    assert!(h.editor.ui.captions_editor.cues.is_empty());

    // Edit two cues (including multi-line text and markup characters).
    h.editor.ui.captions_editor.add_cue();
    h.editor.ui.captions_editor.cues[0] = CaptionRow {
        start: "0:01.0".to_owned(),
        end: "0:02.5".to_owned(),
        text: "Hello\nworld".to_owned(),
    };
    h.editor.ui.captions_editor.add_cue();
    h.editor.ui.captions_editor.cues[1] = CaptionRow {
        start: "00:03.000".to_owned(),
        end: "00:05.250".to_owned(),
        text: "a <b> & c".to_owned(),
    };

    assert!(save_captions_editor(&mut h.editor));
    assert!(!h.editor.ui.captions_editor.open);

    let saved_src = captions_of(&h, &slide_id, &obj_id).expect("saved captions path");
    let saved_cues =
        parse_webvtt(h.editor.media_get(&saved_src).expect("vtt bytes")).expect("parse saved vtt");
    assert_eq!(
        saved_cues,
        vec![
            Cue {
                start_ms: 1_000,
                end_ms: 2_500,
                text: "Hello\nworld".to_owned(),
            },
            Cue {
                start_ms: 3_000,
                end_ms: 5_250,
                text: "a <b> & c".to_owned(),
            },
        ]
    );

    // Export as WebVTT and as SRT via EditorRequest::SaveText.
    export_captions(&mut h.editor, &slide_id, &obj_id, false);
    export_captions(&mut h.editor, &slide_id, &obj_id, true);
    let requests = h.idle_frame();
    let exported: Vec<(String, String)> = requests
        .into_iter()
        .filter_map(|req| match req {
            EditorRequest::SaveText { text, file_name } => Some((file_name, text)),
            _ => None,
        })
        .collect();
    assert_eq!(exported.len(), 2);
    assert!(exported[0].0.ends_with(".vtt"));
    assert!(exported[1].0.ends_with(".srt"));

    // Re-import both exported files onto a second object and compare cues.
    let (mut h2, slide2, obj2) = harness_with_audio("media/voice2.wav", None);
    h2.editor.pending_image_pick = Some(PendingImagePick::ReplaceObject(obj2.clone()));
    let imported_vtt = h2
        .editor
        .import_captions(&exported[0].0, exported[0].1.as_bytes())
        .expect("re-import vtt");
    let vtt_cues =
        parse_webvtt(h2.editor.media_get(&imported_vtt).expect("vtt bytes")).expect("parse vtt");
    assert_eq!(vtt_cues, saved_cues);

    h2.editor.pending_image_pick = Some(PendingImagePick::ReplaceObject(obj2.clone()));
    let imported_srt = h2
        .editor
        .import_captions(&exported[1].0, exported[1].1.as_bytes())
        .expect("re-import srt");
    let srt_cues =
        parse_webvtt(h2.editor.media_get(&imported_srt).expect("srt->vtt bytes")).expect("parse");
    assert_eq!(srt_cues, saved_cues);
    let _ = slide2;
}

#[test]
fn m85_s6_captions_save_and_delete_are_each_one_undo_step() {
    let initial_vtt = "WEBVTT\n\n00:00:00.500 --> 00:00:01.500\nInitial cue\n\n";
    let (mut h, slide_id, obj_id) =
        harness_with_audio("media/clip.wav", Some(("initial.vtt", initial_vtt)));
    let rev0 = h.editor.session.revision;

    // Open, modify cues, save -> exactly 1 revision step, new .vtt key, old asset preserved.
    h.editor.open_captions_editor(&slide_id, &obj_id);
    assert_eq!(h.editor.ui.captions_editor.cues.len(), 1);
    assert_eq!(h.editor.ui.captions_editor.cues[0].text, "Initial cue");

    h.editor.ui.captions_editor.cues[0].text = "Updated cue".to_owned();
    h.editor.ui.captions_editor.add_cue();
    h.editor.ui.captions_editor.cues[1].text = "Second cue".to_owned();

    assert!(save_captions_editor(&mut h.editor));
    assert_eq!(h.editor.session.revision, rev0 + 1);
    let updated_src = captions_of(&h, &slide_id, &obj_id).expect("updated captions");
    assert_ne!(updated_src, "initial.vtt");
    assert!(h.editor.media_contains("initial.vtt"));

    // One undo restores initial.vtt with original content intact.
    h.editor.run("edit.undo", json!({})).expect("undo save");
    assert_eq!(
        captions_of(&h, &slide_id, &obj_id).as_deref(),
        Some("initial.vtt")
    );
    let restored =
        parse_webvtt(h.editor.media_get("initial.vtt").expect("initial vtt")).expect("parse");
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].text, "Initial cue");

    // Delete captions -> exactly 1 revision step; one undo restores them.
    let rev_before_delete = h.editor.session.revision;
    delete_captions(&mut h.editor, &slide_id, &obj_id);
    assert_eq!(h.editor.session.revision, rev_before_delete + 1);
    assert_eq!(captions_of(&h, &slide_id, &obj_id), None);

    h.editor.run("edit.undo", json!({})).expect("undo delete");
    assert_eq!(
        captions_of(&h, &slide_id, &obj_id).as_deref(),
        Some("initial.vtt")
    );
}

#[test]
fn m85_s6_ribbon_captions_availability() {
    for (ctx_kind, group_id) in [
        (Context::Video, "video_captions"),
        (Context::Audio, "audio_captions"),
    ] {
        let tab = CONTEXT_TABS
            .iter()
            .find(|t| t.context == ctx_kind)
            .expect("context tab");
        let group = tab
            .tab
            .groups
            .iter()
            .find(|g| g.id == group_id)
            .expect("captions group");
        assert_eq!(group.items.len(), 4);
        assert!(
            group
                .items
                .iter()
                .all(|i| !matches!(i.action, Action::NotYet(_) | Action::NotPlanned(_))),
            "{group_id} still has unbuilt item"
        );
        let export_item = group
            .items
            .iter()
            .find(|i| i.label == "Export Captions")
            .expect("Export Captions item");
        assert!(matches!(export_item.menu, Menu::Ui(UiMenu::ExportCaptions)));
    }

    let (mut h, slide_id, obj_id) = harness_with_audio("media/no_caps.wav", None);
    // Audio selected with no captions -> Edit/Import enabled, Export/Delete disabled.
    assert_eq!(
        contextual::available(&h.editor, ContextOp::EditCaptions),
        Ok(())
    );
    assert_eq!(
        contextual::available(&h.editor, ContextOp::ImportCaptions),
        Ok(())
    );
    assert!(contextual::available(&h.editor, ContextOp::ExportCaptions).is_err());
    assert!(contextual::available(&h.editor, ContextOp::DeleteCaptions).is_err());

    // Attach captions with bytes in media -> Export and Delete enabled.
    h.editor.media.push(
        "caps.vtt".to_owned(),
        Arc::from(b"WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nHi\n".as_slice()),
    );
    h.editor
        .run(
            "object.set_captions",
            json!({ "slide": slide_id, "object": obj_id, "captions": "caps.vtt" }),
        )
        .expect("set captions");
    assert_eq!(
        contextual::available(&h.editor, ContextOp::ExportCaptions),
        Ok(())
    );
    assert_eq!(
        contextual::available(&h.editor, ContextOp::DeleteCaptions),
        Ok(())
    );

    // Captions pointing to missing media bytes -> Delete enabled, Export disabled.
    h.editor
        .run(
            "object.set_captions",
            json!({ "slide": slide_id, "object": obj_id, "captions": "missing.vtt" }),
        )
        .expect("set missing captions");
    assert!(contextual::available(&h.editor, ContextOp::ExportCaptions).is_err());
    assert_eq!(
        contextual::available(&h.editor, ContextOp::DeleteCaptions),
        Ok(())
    );

    // Nothing selected -> all 4 disabled.
    h.editor.selection.set_many(std::iter::empty::<&str>());
    assert!(contextual::available(&h.editor, ContextOp::EditCaptions).is_err());
    assert!(contextual::available(&h.editor, ContextOp::ImportCaptions).is_err());
    assert!(contextual::available(&h.editor, ContextOp::ExportCaptions).is_err());
    assert!(contextual::available(&h.editor, ContextOp::DeleteCaptions).is_err());
}

#[test]
fn m85_s6_playback_preview_and_ribbon_menu_export() {
    let vtt = "WEBVTT\n\n00:00:00.500 --> 00:00:02.000\nActive line\n\n";
    let (mut h, slide_id, obj_id) = harness_with_audio("media/play.wav", Some(("play.vtt", vtt)));
    h.editor.open_captions_editor(&slide_id, &obj_id);
    let backend = NullBackend::new();
    h.editor.ui.captions_editor.player = Some(Box::new(backend.clone()));

    start_playback(&mut h.editor, 10.0);
    assert!(h.editor.ui.captions_editor.playing);
    assert_eq!(h.editor.ui.captions_editor.active_caption_text(), None);

    tick_playback(&mut h.editor.ui.captions_editor, 11.0);
    assert_eq!(h.editor.ui.captions_editor.playhead_ms, 1_000);
    assert_eq!(
        h.editor.ui.captions_editor.active_caption_text().as_deref(),
        Some("Active line")
    );

    close_captions_editor(&mut h.editor);
    assert!(!h.editor.ui.captions_editor.open);
    assert!(backend.recorded_calls().iter().any(|c| c == "stop_all"));

    // Click Export Captions in the Audio Tools ribbon and pick Export as SRT (.srt).
    h.editor.ui.ribbon.tab = "audio_options";
    h.idle_frame();
    let export_btn = h
        .find_text_in("Export Captions", h.editor.ui.ribbon.rect)
        .expect("Export Captions button");
    h.click_at(export_btn);
    h.idle_frame();
    let srt_item = h
        .find_text("Export as SRT (.srt)")
        .expect("Export as SRT menu item");
    let reqs = h.click_at_requests(srt_item);
    assert!(reqs.iter().any(|r| matches!(
        r,
        EditorRequest::SaveText { file_name, text }
            if file_name == "play.srt" && text.contains("00:00:00,500 --> 00:00:02,000")
    )));

    // Format inspector Edit… button opens the Captions Editor.
    h.editor.ui.properties_tab = crate::properties::PropertiesTab::Object;
    h.idle_frame();
    let edit_pos = h
        .scroll_right_panel_to("Edit…")
        .expect("Format inspector Edit… button");
    h.click_at(edit_pos);
    h.idle_frame();
    assert!(h.editor.ui.captions_editor.open);
    assert!(h.find_text("Closed captions").is_some());
}

#[test]
fn m85_s6_save_rejects_oversized_vtt_without_mutating_course() {
    let initial_vtt = "WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nExisting\n\n";
    let (mut h, slide_id, obj_id) =
        harness_with_audio("media/big.wav", Some(("existing.vtt", initial_vtt)));
    h.editor.open_captions_editor(&slide_id, &obj_id);

    // 120 cues x 4,000 '&' chars is ~480 KiB raw, but expands via '&amp;' to ~2.4 MiB (> 2 MiB).
    let amp_line = "&".repeat(coursecraft_media::webvtt::MAX_CUE_CHARS);
    h.editor.ui.captions_editor.cues = (0_u64..120)
        .map(|i| CaptionRow {
            start: format_cue_time(i * 1_000),
            end: format_cue_time((i + 1) * 1_000),
            text: amp_line.clone(),
        })
        .collect();
    let built = h
        .editor
        .ui
        .captions_editor
        .build_cues()
        .expect("valid cues");
    assert!(
        coursecraft_media::to_webvtt(&built).len() > coursecraft_media::webvtt::MAX_INPUT_BYTES
    );

    let rev_before = h.editor.session.revision;
    let media_len_before = h.editor.media.len();

    assert!(!save_captions_editor(&mut h.editor));
    assert!(h.editor.ui.captions_editor.open);
    assert!(h.editor.ui.captions_editor.error.is_some());
    assert_eq!(h.editor.session.revision, rev_before);
    assert_eq!(
        captions_of(&h, &slide_id, &obj_id).as_deref(),
        Some("existing.vtt")
    );
    assert_eq!(h.editor.media.len(), media_len_before);
}
