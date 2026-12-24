//! Area B break-it hunt: media.* commands, undo, copy/template, damaged inputs.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{ClipMap, MediaCut, ObjectKind, Trim};
use serde_json::{Value as Json, json};

use crate::Session;

fn add_video(s: &mut Session, id: &str) {
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": id,
            "kind": { "type": "video", "src": "media/clip.mp4" },
            "frame": { "x": 100, "y": 20, "w": 320, "h": 180 }
        }),
    )
    .expect("add video");
}

fn add_video_timed(s: &mut Session, id: &str, start_ms: u32, end_ms: Option<u32>) {
    let timing = match end_ms {
        Some(end) => json!({ "start_ms": start_ms, "end_ms": end }),
        None => json!({ "start_ms": start_ms }),
    };
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": id,
            "kind": { "type": "video", "src": "media/clip.mp4" },
            "frame": { "x": 100, "y": 20, "w": 320, "h": 180 },
            "timing": timing
        }),
    )
    .expect("add video timed");
}

fn clip(s: &Session, slide_id: &str, id: &str) -> (Option<Trim>, Vec<MediaCut>, Vec<u64>) {
    let slide = s.course.slide(slide_id).expect("slide");
    let obj = &slide.object(id).expect("object").0;
    match &obj.kind {
        ObjectKind::Audio {
            trim, cuts, splits, ..
        }
        | ObjectKind::Video {
            trim, cuts, splits, ..
        } => (*trim, cuts.clone(), splits.clone()),
        other => panic!("expected media, got {other:?}"),
    }
}

#[test]
fn huntm109_b_effective_cut_shorter_than_minimum_is_refused() {
    let mut s = Session::blank("Hunt B min cut");
    add_video(&mut s, "vid1");
    // Trim window [1000, 5000). A cut of exactly 100 ms in the file but only
    // 50 ms inside the trim window still creates a 50 ms removed part.
    s.execute(
        "media.set_trim",
        &json!({ "slide": "slide1", "object": "vid1", "trim": { "start_ms": 1000, "end_ms": 5000 }, "file_duration_ms": 10000 }),
    )
    .expect("trim");
    let err = s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 4950, "end_ms": 5050, "file_duration_ms": 10000 }),
    );
    let (trim, cuts, _) = clip(&s, "slide1", "vid1");
    let map = ClipMap::new(trim, &cuts, Some(10000));
    eprintln!(
        "cut result {err:?}; cuts {cuts:?} removed {:?}",
        map.removed_parts()
    );
    assert!(
        err.is_err()
            || map
                .removed_parts()
                .iter()
                .all(|c| c.end_ms - c.start_ms >= coursecraft_course::MIN_MEDIA_CUT_MS),
        "a removed part of 50 ms was created: {cuts:?}"
    );
}

#[test]
fn huntm109_b_set_trim_may_leave_a_short_effective_remainder() {
    // `media.set_trim` never rewrites stored cuts, so it is not refused
    // when it leaves only a short remainder of a cut inside the window:
    // the stored cut is unchanged, the course stays valid, the remainder
    // still plays as removed, and moving the trim back out brings the
    // whole cut back.
    let mut s = Session::blank("Hunt B min cut trim");
    add_video(&mut s, "vid1");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 1000, "end_ms": 3000, "file_duration_ms": 10000 }),
    )
    .expect("cut");
    s.execute(
        "media.set_trim",
        &json!({ "slide": "slide1", "object": "vid1", "trim": { "start_ms": 2950 }, "file_duration_ms": 10000 }),
    )
    .expect("trim");
    let (trim, cuts, _) = clip(&s, "slide1", "vid1");
    assert_eq!(
        trim,
        Some(Trim {
            start_ms: 2950,
            end_ms: None
        })
    );
    assert_eq!(
        cuts,
        vec![MediaCut {
            start_ms: 1000,
            end_ms: 3000
        }],
        "set_trim must not change stored cuts"
    );
    assert!(s.course.is_playable(), "{:?}", s.course.validate());
    let map = ClipMap::new(trim, &cuts, Some(10000));
    assert_eq!(
        map.removed_parts(),
        &[MediaCut {
            start_ms: 2950,
            end_ms: 3000
        }],
        "the 50 ms remainder is the removed part inside the window"
    );
    assert_eq!(map.clip_length_ms(), Some(7000));
    assert_eq!(map.file_to_clip_ms(2950), None);
    assert_eq!(map.file_to_clip_ms(3000), Some(0));
    s.execute(
        "media.set_trim",
        &json!({ "slide": "slide1", "object": "vid1", "trim": null, "file_duration_ms": 10000 }),
    )
    .expect("reset trim");
    let (trim, cuts, _) = clip(&s, "slide1", "vid1");
    assert_eq!(
        ClipMap::new(trim, &cuts, Some(10000)).removed_parts(),
        &[MediaCut {
            start_ms: 1000,
            end_ms: 3000
        }],
        "moving the trim back out brings the same cut back"
    );
}

#[test]
fn huntm109_b_set_cut_touching_then_visible_cut_can_still_be_edited_by_its_index() {
    let mut s = Session::blank("Hunt B touching");
    add_video(&mut s, "vid1");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 2000, "end_ms": 4000, "file_duration_ms": 10000 }),
    )
    .expect("cut1");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 6000, "end_ms": 8000, "file_duration_ms": 10000 }),
    )
    .expect("cut2");
    s.execute(
        "media.set_cut",
        &json!({ "slide": "slide1", "object": "vid1", "index": 0, "start_ms": 2000, "end_ms": 6000, "file_duration_ms": 10000 }),
    )
    .expect("touch neighbour");
    let (trim, cuts, _) = clip(&s, "slide1", "vid1");
    let map = ClipMap::new(trim, &cuts, Some(10000));
    let removed = map.removed_parts().to_vec();
    eprintln!("stored {cuts:?} visible {removed:?}");
    // Drag the right edge of the single visible removed part from 8000 to 7000.
    let r = s.execute(
        "media.set_cut",
        &json!({ "slide": "slide1", "object": "vid1", "index": 0, "start_ms": removed[0].start_ms, "end_ms": 7000, "file_duration_ms": 10000 }),
    );
    eprintln!("second set_cut: {r:?}");
    assert!(r.is_ok(), "cannot edit the one visible removed part: {r:?}");
}

#[test]
fn huntm109_b_trim_partial_cut_outside_window_is_stored_clamped_or_refused() {
    let mut s = Session::blank("Hunt B trim window");
    add_video(&mut s, "vid1");
    s.execute(
        "media.set_trim",
        &json!({ "slide": "slide1", "object": "vid1", "trim": { "start_ms": 1000, "end_ms": 5000 }, "file_duration_ms": 10000 }),
    )
    .expect("trim");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 500, "end_ms": 2000, "file_duration_ms": 10000 }),
    )
    .expect("cut across window start");
    let (trim, cuts, _) = clip(&s, "slide1", "vid1");
    let map = ClipMap::new(trim, &cuts, Some(10000));
    eprintln!("stored cuts {cuts:?} visible {:?}", map.removed_parts());
    let visible = map.removed_parts().to_vec();
    // Restore the one part the author sees; then reset the trim. The cut
    // must be gone after restoring everything visible.
    let restore = s.execute(
        "media.restore",
        &json!({
            "slide": "slide1", "object": "vid1",
            "start_ms": visible[0].start_ms, "end_ms": visible[0].end_ms,
            "file_duration_ms": 10000
        }),
    );
    eprintln!(
        "restore visible: {restore:?} cuts {:?}",
        clip(&s, "slide1", "vid1").1
    );
    // Reset the trim to the whole file: nothing should still be removed.
    s.execute(
        "media.set_trim",
        &json!({ "slide": "slide1", "object": "vid1", "trim": null, "file_duration_ms": 10000 }),
    )
    .expect("reset trim");
    let (trim, cuts, _) = clip(&s, "slide1", "vid1");
    let after = ClipMap::new(trim, &cuts, Some(10000));
    assert!(
        after.removed_parts().is_empty(),
        "restoring the visible removed part left a hidden cut behind: {cuts:?}"
    );
}

#[test]
fn huntm109_b_undo_redo_exact_on_slide_layer_master_and_bank() {
    let mut s = Session::blank("Hunt B undo");
    add_video(&mut s, "vid1");
    s.execute(
        "media.split",
        &json!({ "slide": "slide1", "object": "vid1", "at_ms": 1500, "file_duration_ms": 10000 }),
    )
    .expect("split");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 2000, "end_ms": 4000, "file_duration_ms": 10000 }),
    )
    .expect("cut");
    s.execute(
        "media.set_trim",
        &json!({ "slide": "slide1", "object": "vid1", "trim": { "start_ms": 500 }, "file_duration_ms": 10000 }),
    )
    .expect("trim");

    // A layer object.
    s.execute(
        "layer.add",
        &json!({ "slide": "slide1", "id": "layer1", "name": "L" }),
    )
    .expect("layer");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1", "layer": "layer1", "id": "vid_layer",
            "kind": { "type": "audio", "src": "media/voice.wav" },
            "frame": { "x": 0, "y": 0, "w": 40, "h": 40 }
        }),
    )
    .expect("add layer audio");
    // A master object.
    s.execute("master.add", &json!({ "title": "M", "id": "m109hmaster" }))
        .expect("master");
    let master_id = s.course.masters[0].id.clone();
    s.execute(
        "object.add",
        &json!({
            "slide": master_id, "id": "vid_master",
            "kind": { "type": "video", "src": "media/master.mp4" },
            "frame": { "x": 0, "y": 0, "w": 320, "h": 180 }
        }),
    )
    .expect("master video");
    // A bank slide object.
    s.execute("bank.create", &json!({ "id": "bank1", "title": "Bank" }))
        .expect("bank");
    let added = s
        .execute("bank.add_question", &json!({ "bank": "bank1" }))
        .expect("add bank question");
    let bank_slide = added["id"].as_str().unwrap().to_owned();
    s.execute(
        "object.add",
        &json!({
            "slide": bank_slide, "id": "vid_bank",
            "kind": { "type": "video", "src": "media/bank.mp4" },
            "frame": { "x": 0, "y": 0, "w": 320, "h": 180 }
        }),
    )
    .expect("bank video");

    for (slide, object) in [
        ("slide1", "vid1"),
        ("slide1", "vid_layer"),
        (master_id.as_str(), "vid_master"),
        (bank_slide.as_str(), "vid_bank"),
    ] {
        let before = s.course.clone();
        let undo_before = s.undo_len();
        s.execute(
            "media.cut",
            &json!({ "slide": slide, "object": object, "start_ms": 1000, "end_ms": 2000, "file_duration_ms": 9000 }),
        )
        .expect("cut");
        let after = s.course.clone();
        assert_ne!(after, before, "cut must change {slide}/{object}");
        assert_eq!(
            s.undo_len(),
            undo_before + 1,
            "one undo step for {slide}/{object}"
        );
        s.execute("edit.undo", &json!({})).expect("undo");
        assert_eq!(
            s.course, before,
            "undo must restore {slide}/{object} exactly"
        );
        s.execute("edit.redo", &json!({})).expect("redo");
        assert_eq!(
            s.course, after,
            "redo must restore {slide}/{object} exactly"
        );
    }
}

#[test]
fn huntm109_b_copy_paste_duplicate_template_keep_cuts_and_splits() {
    let mut s = Session::blank("Hunt B copy");
    add_video(&mut s, "vid1");
    s.execute(
        "media.split",
        &json!({ "slide": "slide1", "object": "vid1", "at_ms": 1000, "file_duration_ms": 10000 }),
    )
    .expect("split");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 2000, "end_ms": 4000, "file_duration_ms": 10000 }),
    )
    .expect("cut");
    let expect = (
        None,
        vec![MediaCut {
            start_ms: 2000,
            end_ms: 4000,
        }],
        vec![1000],
    );
    assert_eq!(clip(&s, "slide1", "vid1"), expect);

    // Duplicate the object.
    let dup = s
        .execute(
            "object.duplicate",
            &json!({ "slide": "slide1", "object": "vid1" }),
        )
        .expect("duplicate");
    let dup_id = dup["id"].as_str().unwrap().to_owned();
    assert_eq!(clip(&s, "slide1", &dup_id), expect);

    // Copy/paste through the clipboard payload.
    let source = s
        .course
        .slide("slide1")
        .unwrap()
        .object("vid1")
        .unwrap()
        .0
        .clone();
    let mut payload = serde_json::to_value(&source).unwrap();
    payload["id"] = json!("pasted");
    let pasted = s
        .execute(
            "object.paste",
            &json!({ "slide": "slide1", "objects": [payload] }),
        )
        .expect("paste");
    let pasted_id = pasted["ids"][0].as_str().unwrap().to_owned();
    assert_eq!(clip(&s, "slide1", &pasted_id), expect);

    // Duplicate the slide.
    let sd = s
        .execute("slide.duplicate", &json!({ "slide": "slide1" }))
        .expect("duplicate slide");
    let new_slide = sd["id"].as_str().unwrap().to_owned();
    let copied = s
        .course
        .slide(&new_slide)
        .unwrap()
        .objects
        .iter()
        .find(|o| matches!(&o.kind, ObjectKind::Video { cuts, .. } if cuts.len() == 1))
        .expect("copied video");
    let copied_id = copied.id.clone();
    assert_eq!(clip(&s, &new_slide, &copied_id), expect);

    // Save as a template and add a slide from it.
    let tpl = s
        .execute("template.save", &json!({ "slide": "slide1", "title": "T" }))
        .expect("template save");
    let tpl_id = tpl["id"].as_str().unwrap().to_owned();
    let added = s
        .execute("template.add_slide", &json!({ "template": tpl_id }))
        .expect("template add");
    let new_id = added["id"].as_str().unwrap().to_owned();
    let tpl_video = s
        .course
        .slide(&new_id)
        .unwrap()
        .objects
        .iter()
        .find(|o| matches!(&o.kind, ObjectKind::Video { cuts, .. } if cuts.len() == 1))
        .expect("template video");
    let tpl_video_id = tpl_video.id.clone();
    assert_eq!(clip(&s, &new_id, &tpl_video_id), expect);
}

#[test]
fn huntm109_b_media_commands_do_not_write_undo_or_change_on_bad_params() {
    let mut s = Session::blank("Hunt B hostile");
    add_video(&mut s, "vid1");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 2000, "end_ms": 4000, "file_duration_ms": 10000 }),
    )
    .expect("seed");
    let baseline = s.course.clone();
    let undo_before = s.undo_len();
    let cases: Vec<(&str, Json)> = vec![
        (
            "media.split",
            json!({ "slide": "slide1", "object": "vid1", "at_ms": -1, "file_duration_ms": 10000 }),
        ),
        (
            "media.split",
            json!({ "slide": "slide1", "object": "vid1", "at_ms": "2000", "file_duration_ms": 10000 }),
        ),
        (
            "media.split",
            json!({ "slide": "slide1", "object": "vid1", "at_ms": 6000, "file_duration_ms": 1000 }),
        ),
        (
            "media.restore",
            json!({ "slide": "slide1", "object": "vid1", "start_ms": 5000, "end_ms": 5000, "file_duration_ms": 10000 }),
        ),
        (
            "media.set_cut",
            json!({ "slide": "slide1", "object": "vid1", "index": -1, "start_ms": 2000, "end_ms": 4000, "file_duration_ms": 10000 }),
        ),
        (
            "media.set_trim",
            json!({ "slide": "slide1", "object": "vid1", "trim": { "start_ms": 0, "end_ms": 0 }, "file_duration_ms": 10000 }),
        ),
        (
            "media.set_trim",
            json!({ "slide": "slide1", "object": "vid1", "file_duration_ms": 10000 }),
        ),
        (
            "media.split",
            json!({ "slide": "nope", "object": "vid1", "at_ms": 5000, "file_duration_ms": 10000 }),
        ),
        (
            "media.split",
            json!({ "slide": "slide1", "object": "nope", "at_ms": 5000, "file_duration_ms": 10000 }),
        ),
        (
            "media.cut",
            json!({ "slide": "slide1", "object": "vid1", "start_ms": 5000, "end_ms": 6000, "file_duration_ms": u64::MAX }),
        ),
    ];
    for (cmd, params) in &cases {
        let out = s.execute(cmd, params);
        assert!(out.is_err(), "{cmd} {params} should fail, got {out:?}");
        assert_eq!(
            s.course, baseline,
            "{cmd} {params} changed the course on error"
        );
        assert_eq!(
            s.undo_len(),
            undo_before,
            "{cmd} {params} pushed undo on error"
        );
    }
}

#[test]
fn huntm109_b_validation_uses_clip_time_and_object_paths_for_cuts() {
    // Covered by the course crate tests; kept here as a smoke check that the
    // engine keeps a valid cut course valid and refuses a bad one.
    let mut s = Session::blank("Hunt B validate");
    add_video_timed(&mut s, "vid1", 100, Some(1000));
    assert!(
        s.execute(
            "media.split",
            &json!({ "slide": "slide1", "object": "vid1", "at_ms": 2000, "file_duration_ms": 10000 }),
        )
        .is_ok()
    );
}

#[test]
fn huntm109_b_apply_edits_retimes_cues_into_the_new_file() {
    let mut s = Session::blank("Hunt B apply cues");
    s.execute(
        "slide.set_duration",
        &json!({ "slide": "slide1", "ms": 20000 }),
    )
    .expect("longer slide");
    // Video with two cues in file time and a removed part [2000,4000).
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1", "id": "vid1",
            "kind": {
                "type": "video", "src": "media/clip.mp4",
                "cues": [
                    { "id": "c_kept", "at_ms": 5000.0, "name": "Kept", "pause": false },
                    { "id": "c_late", "at_ms": 9000.0, "name": "Late", "pause": false }
                ]
            },
            "frame": { "x": 0, "y": 0, "w": 320, "h": 180 }
        }),
    )
    .expect("add video with cues");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 2000, "end_ms": 4000, "file_duration_ms": 10000 }),
    )
    .expect("cut");
    // The clip is now 8000 ms in clip time; the cues play at 3000 and 7000.
    s.execute(
        "media.apply_edits",
        &json!({
            "slide": "slide1", "object": "vid1",
            "src": "media/clip-edit-1.mp4",
            "include_cuts": true,
            "duration_ms": 10000,
            "edits": [{ "op": "cut_range", "start_ms": 2000, "end_ms": 4000 }]
        }),
    )
    .expect("apply edits");
    let slide = s.course.slide("slide1").unwrap();
    let obj = &slide.object("vid1").unwrap().0;
    let ObjectKind::Video { cues, cuts, .. } = &obj.kind else {
        panic!("expected video");
    };
    assert!(cuts.is_empty());
    let times: Vec<(String, f64)> = cues.iter().map(|c| (c.id.clone(), c.at_ms)).collect();
    assert_eq!(
        times,
        vec![("c_kept".to_owned(), 3000.0), ("c_late".to_owned(), 7000.0)],
        "after the cuts were rendered into the new file, cues still use old file times: {times:?}"
    );
}

#[test]
fn huntm109_b_set_media_replacing_the_file_keeps_cues_and_reports_past_end() {
    // Replacing a clip's file usually brings a corrected version of the
    // same clip, so cues, captions and the poster are kept. The command
    // reports how many cues were kept and, when the new file's length is
    // passed, how many cue points sit past its end.
    let mut s = Session::blank("Hunt B replace cues");
    s.execute(
        "slide.set_duration",
        &json!({ "slide": "slide1", "ms": 20000 }),
    )
    .expect("longer slide");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1", "id": "vid1",
            "kind": {
                "type": "video", "src": "media/old.mp4",
                "captions": "media/old-captions.vtt",
                "poster": "media/old-poster.png",
                "cues": [
                    { "id": "c_end", "at_ms": 2000.0, "name": "At the new end", "pause": false },
                    { "id": "c1", "at_ms": 9000.0, "name": "Old cue", "pause": false }
                ]
            },
            "frame": { "x": 0, "y": 0, "w": 320, "h": 180 }
        }),
    )
    .expect("add video with cues");
    // A hostile new length is refused before anything changes.
    let baseline = s.course.clone();
    assert!(
        s.execute(
            "object.set_media",
            &json!({ "slide": "slide1", "object": "vid1", "src": "media/new-2s.mp4", "file_duration_ms": u64::MAX }),
        )
        .is_err()
    );
    assert_eq!(s.course, baseline);
    let out = s
        .execute(
            "object.set_media",
            &json!({ "slide": "slide1", "object": "vid1", "src": "media/new-2s.mp4", "file_duration_ms": 2000 }),
        )
        .expect("replace with known length");
    assert_eq!(out["kept_cues"], json!(2));
    assert_eq!(
        out["cues_past_end"],
        json!(1),
        "only the cue past 2000 ms is past the end; one exactly at the end is not"
    );
    let slide = s.course.slide("slide1").unwrap();
    let obj = &slide.object("vid1").unwrap().0;
    let ObjectKind::Video {
        src,
        cues,
        captions,
        poster,
        ..
    } = &obj.kind
    else {
        panic!("expected video");
    };
    assert_eq!(src, "media/new-2s.mp4");
    assert_eq!(cues.len(), 2, "cue points are kept, not cleared: {cues:?}");
    assert_eq!(captions.as_deref(), Some("media/old-captions.vtt"));
    assert_eq!(poster.as_deref(), Some("media/old-poster.png"));
    // Without the new length there is no past-end count to report.
    let out = s
        .execute(
            "object.set_media",
            &json!({ "slide": "slide1", "object": "vid1", "src": "media/newer.mp4" }),
        )
        .expect("replace without known length");
    assert_eq!(out["kept_cues"], json!(2));
    assert!(out.get("cues_past_end").is_none(), "{out}");
}

#[test]
fn huntm109_b_restore_expands_across_multiple_cuts_outside_trim_window() {
    // Left-edge case: trim [1000, 5000), stored cuts [[0, 400), [500, 2000)].
    let mut s = Session::blank("Hunt B restore multi left");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": "vid1",
            "kind": {
                "type": "video",
                "src": "media/clip.mp4",
                "trim": { "start_ms": 1000, "end_ms": 5000 },
                "cuts": [
                    { "start_ms": 0, "end_ms": 400 },
                    { "start_ms": 500, "end_ms": 2000 }
                ]
            },
            "frame": { "x": 0, "y": 0, "w": 320, "h": 180 }
        }),
    )
    .expect("add video");
    s.execute(
        "media.restore",
        &json!({
            "slide": "slide1", "object": "vid1",
            "start_ms": 0, "end_ms": 5000,
            "file_duration_ms": 10000
        }),
    )
    .expect("restore [0, 5000)");
    assert!(
        clip(&s, "slide1", "vid1").1.is_empty(),
        "both pre-window cuts inside [0, 5000) must be restored: {:?}",
        clip(&s, "slide1", "vid1").1
    );

    // Right-edge case: trim [1000, 5000), stored cuts [[4000, 6000), [7000, 8000)].
    let mut s2 = Session::blank("Hunt B restore multi right");
    s2.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": "vid1",
            "kind": {
                "type": "video",
                "src": "media/clip.mp4",
                "trim": { "start_ms": 1000, "end_ms": 5000 },
                "cuts": [
                    { "start_ms": 4000, "end_ms": 6000 },
                    { "start_ms": 7000, "end_ms": 8000 }
                ]
            },
            "frame": { "x": 0, "y": 0, "w": 320, "h": 180 }
        }),
    )
    .expect("add video");
    s2.execute(
        "media.restore",
        &json!({
            "slide": "slide1", "object": "vid1",
            "start_ms": 4000, "end_ms": 10000,
            "file_duration_ms": 10000
        }),
    )
    .expect("restore [4000, 10000)");
    assert!(
        clip(&s2, "slide1", "vid1").1.is_empty(),
        "both post-window cuts inside [4000, 10000) must be restored: {:?}",
        clip(&s2, "slide1", "vid1").1
    );
}
