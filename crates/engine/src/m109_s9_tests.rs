//! M109 step s9 tests: cue times compare in clip time, and narration
//! sync planning honors removed parts.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value as Json, json};

use crate::Session;

fn session_with_cut_video() -> Session {
    let mut s = Session::blank("M109 S9");
    s.execute(
        "slide.set_duration",
        &json!({ "slide": "slide1", "ms": 40000 }),
    )
    .expect("set duration");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": "vid1",
            "kind": { "type": "video", "src": "media/clip.mp4" },
            "frame": { "x": 100, "y": 20, "w": 320, "h": 180 }
        }),
    )
    .expect("add video");
    // Remove [10000, 32700): 22700 ms taken out.
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 10000, "end_ms": 32700, "file_duration_ms": 90000 }),
    )
    .expect("cut");
    s
}

#[test]
fn m109_s9_add_cue_compares_clip_time_with_timeline() {
    let mut s = session_with_cut_video();
    // File 45000 plays at clip 22300, inside the 40 s timeline: allowed
    // even though the file time itself is past the timeline.
    let res = s
        .execute(
            "video.add_cue",
            &json!({ "slide": "slide1", "object": "vid1", "at_ms": 45000, "id": "late" }),
        )
        .expect("cue at file 45000 is clip 22300");
    assert_eq!(res["id"], json!("late"));
    // File 65000 is clip 42300: past the timeline, refused by clip time.
    let err = s
        .execute(
            "video.add_cue",
            &json!({ "slide": "slide1", "object": "vid1", "at_ms": 65000 }),
        )
        .expect_err("clip 42300 is past the timeline");
    let msg = err.to_string();
    assert!(msg.contains("42300"), "{msg}");
    assert!(msg.contains("40000"), "{msg}");
    // A cue inside the removed part does not block the command; it is
    // kept and validation warns about it by name.
    s.execute(
        "video.add_cue",
        &json!({ "slide": "slide1", "object": "vid1", "at_ms": 20000, "id": "gone" }),
    )
    .expect("cue inside a removed part is allowed here");
    // Moving a kept cue into the removed part is allowed too, and
    // moving it back out past the timeline is refused.
    s.execute(
        "video.set_cue",
        &json!({ "slide": "slide1", "object": "vid1", "cue": "late", "patch": { "at_ms": 15000 } }),
    )
    .expect("set cue into removed part");
    let err = s
        .execute(
            "video.set_cue",
            &json!({ "slide": "slide1", "object": "vid1", "cue": "late", "patch": { "at_ms": 65000 } }),
        )
        .expect_err("clip past timeline refused");
    assert!(err.to_string().contains("42300"), "{err}");
}

#[test]
fn m109_s9_plain_video_cue_check_is_unchanged() {
    let mut s = Session::blank("M109 S9 Plain");
    s.execute(
        "slide.set_duration",
        &json!({ "slide": "slide1", "ms": 40000 }),
    )
    .expect("set duration");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": "vid1",
            "kind": { "type": "video", "src": "media/clip.mp4" },
            "frame": { "x": 100, "y": 20, "w": 320, "h": 180 }
        }),
    )
    .expect("add video");
    let err = s
        .execute(
            "video.add_cue",
            &json!({ "slide": "slide1", "object": "vid1", "at_ms": 45000 }),
        )
        .expect_err("plain clip keeps the file-time check");
    assert!(err.to_string().contains("45000"), "{err}");
    s.execute(
        "video.add_cue",
        &json!({ "slide": "slide1", "object": "vid1", "at_ms": 39000 }),
    )
    .expect("inside the timeline");
}

fn sync_session() -> Session {
    let mut s = Session::blank("M109 S9 Sync");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": "vid1",
            "kind": { "type": "video", "src": "media/clip.mp4" },
            "frame": { "x": 100, "y": 20, "w": 320, "h": 180 },
            "timing": { "start_ms": 5000 }
        }),
    )
    .expect("add video");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 2000, "end_ms": 6000, "file_duration_ms": 20000 }),
    )
    .expect("cut");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": "t1",
            "kind": { "type": "text", "text": "before\nremoved words here\nafter the join" },
            "frame": { "x": 20, "y": 240, "w": 300, "h": 80 }
        }),
    )
    .expect("add text");
    s
}

fn sync_transcript() -> Json {
    json!({
        "schema_version": 1, "model": "m", "language": "en",
        "words": [
            { "text": "before", "start_ms": 1000, "end_ms": 1800 },
            { "text": "removed", "start_ms": 3000, "end_ms": 3600 },
            { "text": "words", "start_ms": 3800, "end_ms": 4400 },
            { "text": "here", "start_ms": 4600, "end_ms": 5200 },
            { "text": "after", "start_ms": 6500, "end_ms": 7000 },
            { "text": "the", "start_ms": 7100, "end_ms": 7300 },
            { "text": "join", "start_ms": 7400, "end_ms": 8000 }
        ]
    })
}

#[test]
fn m109_s9_plan_sync_uses_kept_words_at_clip_times() {
    let mut s = sync_session();
    let plan: Json = s
        .execute(
            "slide.plan_transcript_sync",
            &json!({ "slide": "slide1", "transcript": sync_transcript(), "clip": "vid1", "objects": ["t1"] }),
        )
        .expect("plan with clip");
    let proposals = plan["proposals"].as_array().expect("proposals");
    assert_eq!(proposals.len(), 3, "{plan:?}");
    // "before" is file 1000, clip 1000; the clip starts at 5000.
    assert_eq!(proposals[0]["start_ms"], json!(6000), "{proposals:?}");
    // The middle bullet only exists inside the removed part: not matched.
    assert_eq!(proposals[1]["start_ms"], Json::Null, "{proposals:?}");
    assert_eq!(proposals[1]["matched_phrase"], json!(""), "{proposals:?}");
    // "after" is file 6500, clip 2500 (4000 removed), planned at 7500:
    // right after the join, not at its file time.
    assert_eq!(proposals[2]["start_ms"], json!(7500), "{proposals:?}");
    assert!(
        !proposals[2]["flagged"].as_bool().unwrap_or(true),
        "{proposals:?}"
    );
}

#[test]
fn m109_s9_plan_sync_without_clip_keeps_legacy_times() {
    let mut s = sync_session();
    let plan: Json = s
        .execute(
            "slide.plan_transcript_sync",
            &json!({ "slide": "slide1", "transcript": sync_transcript(), "objects": ["t1"] }),
        )
        .expect("plan without clip");
    let proposals = plan["proposals"].as_array().expect("proposals");
    assert_eq!(proposals[1]["start_ms"], json!(3000), "{proposals:?}");
    assert_eq!(proposals[2]["start_ms"], json!(6500), "{proposals:?}");
}

#[test]
fn m109_s9_plan_sync_with_explicit_cuts_and_bad_clip_refuses() {
    let mut s = sync_session();
    let plan: Json = s
        .execute(
            "slide.plan_transcript_sync",
            &json!({
                "slide": "slide1", "transcript": sync_transcript(), "objects": ["t1"],
                "cuts": [{ "start_ms": 2000, "end_ms": 6000 }]
            }),
        )
        .expect("plan with explicit cuts");
    let proposals = plan["proposals"].as_array().expect("proposals");
    // No clip_start_ms given and no clip object: clip times from 0.
    assert_eq!(proposals[0]["start_ms"], json!(1000), "{proposals:?}");
    assert_eq!(proposals[2]["start_ms"], json!(2500), "{proposals:?}");

    let err = s
        .execute(
            "slide.plan_transcript_sync",
            &json!({ "slide": "slide1", "transcript": sync_transcript(), "clip": "nope" }),
        )
        .expect_err("unknown clip");
    assert!(err.to_string().contains("nope"), "{err}");
    let err = s
        .execute(
            "slide.plan_transcript_sync",
            &json!({ "slide": "slide1", "transcript": sync_transcript(), "clip": "t1" }),
        )
        .expect_err("text object is not a clip");
    assert!(err.to_string().contains("not audio or video"), "{err}");
}

#[test]
fn huntm109_e_apply_edits_retimes_cues_to_clip_time() {
    let mut s = Session::blank("M109 E Cues");
    s.execute(
        "slide.set_duration",
        &json!({ "slide": "slide1", "ms": 40000 }),
    )
    .expect("set duration");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": "vid1",
            "kind": {
                "type": "video", "src": "media/clip.mp4",
                "trim": { "start_ms": 1000, "end_ms": 8000 },
                "cuts": [{ "start_ms": 2000, "end_ms": 4000 }],
                "cues": [
                    { "id": "before", "at_ms": 1500, "name": "Before" },
                    { "id": "after", "at_ms": 5000, "name": "After" }
                ]
            },
            "frame": { "x": 100, "y": 20, "w": 320, "h": 180 }
        }),
    )
    .expect("add video");
    // The destructive Video Editor seeds this exact edit stack from
    // trim [1000, 8000) and cut [2000, 4000) on a 10 s file and calls
    // media.apply_edits with include_cuts: true.
    s.execute(
        "media.apply_edits",
        &json!({
            "slide": "slide1",
            "object": "vid1",
            "src": "media/clip-edit-1.mp4",
            "include_cuts": true,
            "duration_ms": 10000,
            "edits": [
                { "op": "cut_range", "start_ms": 8000, "end_ms": 10000 },
                { "op": "cut_range", "start_ms": 2000, "end_ms": 4000 },
                { "op": "cut_range", "start_ms": 0, "end_ms": 1000 }
            ]
        }),
    )
    .expect("apply edits");
    let (obj, _) = s
        .course
        .slide("slide1")
        .and_then(|sl| sl.object("vid1"))
        .expect("video remains");
    let cues = match &obj.kind {
        coursecraft_course::ObjectKind::Video { cues, .. } => cues.clone(),
        _ => panic!("video"),
    };
    // The new file starts at file 1000 and has [2000, 4000) removed:
    // file 1500 is clip 500, file 5000 is clip 2000.
    let times: Vec<(String, f64)> = cues.iter().map(|c| (c.id.clone(), c.at_ms)).collect();
    assert_eq!(
        times,
        vec![("before".to_owned(), 500.0), ("after".to_owned(), 2000.0)],
        "cues must be rewritten from file time into the rendered file's clip time"
    );
}

#[test]
fn m109_b3_apply_edits_deletes_removed_cues_and_their_triggers() {
    let mut s = Session::blank("M109 B3 Removed Cues");
    s.execute(
        "slide.set_duration",
        &json!({ "slide": "slide1", "ms": 40000 }),
    )
    .expect("set duration");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1", "id": "vid1",
            "kind": {
                "type": "video", "src": "media/clip.mp4",
                "captions": "media/clip.vtt",
                "cues": [
                    { "id": "gone", "at_ms": 2500, "name": "Gone" },
                    { "id": "kept", "at_ms": 5000, "name": "Kept" }
                ]
            },
            "frame": { "x": 0, "y": 0, "w": 320, "h": 180 }
        }),
    )
    .expect("add video");
    s.execute(
        "trigger.add",
        &json!({
            "slide": "slide1",
            "trigger": {
                "action": { "action": "play_media", "object": "vid1" },
                "when": { "event": "cue_reached", "object": "vid1", "cue": "gone" }
            }
        }),
    )
    .expect("trigger for the removed cue");
    let res = s
        .execute(
            "media.apply_edits",
            &json!({
                "slide": "slide1", "object": "vid1",
                "src": "media/clip-edit-1.mp4",
                "duration_ms": 10000,
                "edits": [{ "op": "cut_range", "start_ms": 2000, "end_ms": 4000 }]
            }),
        )
        .expect("apply edits");
    assert_eq!(res["removed_cues"], json!(1));
    // No new captions were passed: the stale-times warning is reported.
    let warning = res["warning"].as_str().expect("captions warning");
    assert!(warning.contains("captions"), "{warning}");
    assert!(warning.contains("old times"), "{warning}");
    let slide = s.course.slide("slide1").expect("slide");
    let (obj, _) = slide.object("vid1").expect("video");
    let cues = match &obj.kind {
        coursecraft_course::ObjectKind::Video { cues, .. } => cues.clone(),
        _ => panic!("video"),
    };
    assert_eq!(cues.len(), 1);
    assert_eq!(cues[0].id, "kept");
    assert_eq!(cues[0].at_ms, 3000.0);
    assert!(
        slide.triggers.is_empty(),
        "the trigger naming the deleted cue goes with it: {:?}",
        slide.triggers
    );
    // One undo restores the cue and its trigger together.
    s.execute("edit.undo", &json!({})).expect("undo");
    let slide = s.course.slide("slide1").expect("slide");
    assert_eq!(slide.triggers.len(), 1);
}

#[test]
fn m109_b3_apply_edits_accepts_retimed_captions_and_silence() {
    let mut s = Session::blank("M109 B3 Captions");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1", "id": "aud1",
            "kind": {
                "type": "audio", "src": "media/note.wav",
                "captions": "media/note.vtt"
            },
            "frame": { "x": 0, "y": 0, "w": 48, "h": 48 }
        }),
    )
    .expect("add audio");
    let res = s
        .execute(
            "media.apply_edits",
            &json!({
                "slide": "slide1", "object": "aud1",
                "src": "media/note-edit-1.m4a",
                "captions": "media/note-edit-1.vtt",
                "duration_ms": 10000,
                "edits": [
                    { "op": "insert_silence", "at_ms": 2000, "duration_ms": 1000 },
                    { "op": "fade_in", "start_ms": 0, "end_ms": 1000 }
                ]
            }),
        )
        .expect("apply edits with new captions");
    assert!(
        res.get("warning").is_none(),
        "new captions were passed: {res}"
    );
    let slide = s.course.slide("slide1").expect("slide");
    let (obj, _) = slide.object("aud1").expect("audio");
    match &obj.kind {
        coursecraft_course::ObjectKind::Audio { captions, .. } => {
            assert_eq!(captions.as_deref(), Some("media/note-edit-1.vtt"));
        }
        _ => panic!("audio"),
    }
    // A fade-only save on a captioned clip moves no times: no warning.
    let res = s
        .execute(
            "media.apply_edits",
            &json!({
                "slide": "slide1", "object": "aud1",
                "src": "media/note-edit-2.m4a",
                "edits": [{ "op": "fade_in", "start_ms": 0, "end_ms": 500 }]
            }),
        )
        .expect("fade only");
    assert!(res.get("warning").is_none(), "fade only: {res}");
}

#[test]
fn m109_b3_fit_to_file_shortens_drops_and_clears() {
    let mut s = Session::blank("M109 B3 Fit");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1", "id": "vid1",
            "kind": {
                "type": "video", "src": "media/clip.mp4",
                "trim": { "start_ms": 1000, "end_ms": 9000 },
                "cuts": [
                    { "start_ms": 2000, "end_ms": 4000 },
                    { "start_ms": 5000, "end_ms": 7000 }
                ],
                "splits": [1500, 6500, 8500]
            },
            "frame": { "x": 0, "y": 0, "w": 320, "h": 180 }
        }),
    )
    .expect("add video");
    // The new file is 6000 ms: the second cut crosses the end and is
    // shortened, the trim clamps, and the split inside the shortened
    // cut (6500) and past the end (8500) go.
    let res = s
        .execute(
            "media.fit_to_file",
            &json!({ "src": "media/clip.mp4", "file_duration_ms": 6000 }),
        )
        .expect("fit to 6000");
    assert_eq!(res["changed"], json!(true));
    assert_eq!(res["shortened_cuts"], json!(1));
    assert_eq!(res["clamped_trims"], json!(1));
    let slide = s.course.slide("slide1").expect("slide");
    let (obj, _) = slide.object("vid1").expect("video");
    match &obj.kind {
        coursecraft_course::ObjectKind::Video {
            trim, cuts, splits, ..
        } => {
            assert_eq!(
                *trim,
                Some(coursecraft_course::Trim {
                    start_ms: 1000,
                    end_ms: Some(6000)
                })
            );
            assert_eq!(
                *cuts,
                vec![
                    coursecraft_course::MediaCut {
                        start_ms: 2000,
                        end_ms: 4000
                    },
                    coursecraft_course::MediaCut {
                        start_ms: 5000,
                        end_ms: 6000
                    }
                ]
            );
            assert_eq!(*splits, vec![1500]);
        }
        _ => panic!("video"),
    }
    // Fitting again changes nothing and records no undo step.
    let revision = s.revision;
    let res = s
        .execute(
            "media.fit_to_file",
            &json!({ "src": "media/clip.mp4", "file_duration_ms": 6000 }),
        )
        .expect("fit again");
    assert_eq!(res["changed"], json!(false));
    assert_eq!(s.revision, revision);
    // A 1500 ms file: both cuts are wholly past the end and drop, the
    // trim clamps to the file, and the split at the new end goes too.
    let res = s
        .execute(
            "media.fit_to_file",
            &json!({ "src": "media/clip.mp4", "file_duration_ms": 1500 }),
        )
        .expect("fit to 1500");
    assert_eq!(res["dropped_cuts"], json!(2));
    assert_eq!(res["clamped_trims"], json!(1));
    let slide = s.course.slide("slide1").expect("slide");
    let (obj, _) = slide.object("vid1").expect("video");
    match &obj.kind {
        coursecraft_course::ObjectKind::Video {
            trim, cuts, splits, ..
        } => {
            assert_eq!(
                *trim,
                Some(coursecraft_course::Trim {
                    start_ms: 1000,
                    end_ms: Some(1500)
                })
            );
            assert!(cuts.is_empty());
            assert!(
                splits.is_empty(),
                "the split at the new end goes too: {splits:?}"
            );
        }
        _ => panic!("video"),
    }
    // A file shorter than the trim start leaves nothing of the trimmed
    // clip: the trim is cleared outright.
    let res = s
        .execute(
            "media.fit_to_file",
            &json!({ "src": "media/clip.mp4", "file_duration_ms": 500 }),
        )
        .expect("fit to 500");
    assert_eq!(res["cleared_trims"], json!(1));
    // Hostile lengths are refused before anything changes.
    let baseline = s.course.clone();
    for hostile in [json!(u64::MAX), json!(-1)] {
        assert!(
            s.execute(
                "media.fit_to_file",
                &json!({ "src": "media/clip.mp4", "file_duration_ms": hostile })
            )
            .is_err(),
            "{hostile}"
        );
        assert_eq!(s.course, baseline);
    }
    // One undo step per fit: undoing brings back the 1500 ms fit.
    s.execute("edit.undo", &json!({})).expect("undo fit");
    let slide = s.course.slide("slide1").expect("slide");
    let (obj, _) = slide.object("vid1").expect("video");
    match &obj.kind {
        coursecraft_course::ObjectKind::Video { trim, .. } => {
            assert_eq!(
                *trim,
                Some(coursecraft_course::Trim {
                    start_ms: 1000,
                    end_ms: Some(1500)
                })
            );
        }
        _ => panic!("video"),
    }
}

#[test]
fn m109_b3_fit_to_file_reaches_layers_masters_and_banks() {
    let mut s = Session::blank("M109 B3 Fit Everywhere");
    let clip = |id: &str| {
        json!({
            "id": id,
            "kind": {
                "type": "audio", "src": "media/shared.wav",
                "cuts": [{ "start_ms": 2000, "end_ms": 4000 }]
            },
            "frame": { "x": 0, "y": 0, "w": 48, "h": 48 }
        })
    };
    let kind = clip("x")["kind"].clone();
    s.execute(
        "object.add",
        &json!({ "slide": "slide1", "id": "base1", "kind": kind, "frame": { "x": 0, "y": 0, "w": 48, "h": 48 } }),
    )
    .expect("base clip");
    s.execute(
        "layer.add",
        &json!({ "slide": "slide1", "id": "layer1", "name": "Layer" }),
    )
    .expect("layer");
    s.execute(
        "object.add",
        &json!({ "slide": "slide1", "layer": "layer1", "id": "lay1", "kind": clip("x")["kind"].clone(), "frame": { "x": 0, "y": 0, "w": 48, "h": 48 } }),
    )
    .expect("layer clip");
    s.execute("master.add", &json!({ "title": "M", "id": "master9" }))
        .expect("master");
    let master_id = s.course.masters[0].id.clone();
    s.execute(
        "object.add",
        &json!({ "slide": master_id.clone(), "id": "mst1", "kind": clip("x")["kind"].clone(), "frame": { "x": 0, "y": 0, "w": 48, "h": 48 } }),
    )
    .expect("master clip");
    let res = s
        .execute(
            "media.fit_to_file",
            &json!({ "src": "media/shared.wav", "file_duration_ms": 1500 }),
        )
        .expect("fit everywhere");
    assert_eq!(res["adjusted_clips"], json!(3));
    let count_cuts = |s: &Session, slide_id: &str, object_id: &str| {
        let slide = s
            .course
            .slide(slide_id)
            .or_else(|| s.course.master(slide_id))
            .expect("slide");
        let (obj, _) = slide.object(object_id).expect("object");
        match &obj.kind {
            coursecraft_course::ObjectKind::Audio { cuts, .. } => cuts.len(),
            _ => panic!("audio"),
        }
    };
    assert_eq!(count_cuts(&s, "slide1", "base1"), 0);
    assert_eq!(count_cuts(&s, "slide1", "lay1"), 0);
    assert_eq!(count_cuts(&s, &master_id, "mst1"), 0);
}

#[test]
fn m109_b3_apply_edits_trailing_silence_extends_matching_bar() {
    let mut s = Session::blank("M109 B3 Trailing Silence");
    s.execute(
        "slide.set_duration",
        &json!({ "slide": "slide1", "ms": 20000 }),
    )
    .expect("set duration");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": "aud1",
            "kind": { "type": "audio", "src": "media/note.wav" },
            "frame": { "x": 0, "y": 0, "w": 48, "h": 48 },
            "timing": { "start_ms": 0, "end_ms": 10000 }
        }),
    )
    .expect("add audio");
    s.execute(
        "media.apply_edits",
        &json!({
            "slide": "slide1",
            "object": "aud1",
            "src": "media/note-edit-1.wav",
            "duration_ms": 10000,
            "edits": [{ "op": "insert_silence", "at_ms": 10000, "duration_ms": 2000 }]
        }),
    )
    .expect("apply trailing silence");
    let slide = s.course.slide("slide1").expect("slide");
    let (obj, _) = slide.object("aud1").expect("audio");
    assert_eq!(
        obj.timing.end_ms,
        Some(12_000),
        "trailing silence must extend a matching bar from 10000 to 12000"
    );
}
