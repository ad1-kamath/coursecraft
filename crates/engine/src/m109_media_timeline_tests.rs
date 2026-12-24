//! M109 step s2 tests for the `media.*` timeline cutting commands.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{MediaCut, ObjectKind, Trim};
use serde_json::{Value as Json, json};

use crate::Session;

fn add_video(s: &mut Session, id: &str) {
    add_video_timed(s, id, None);
}

fn add_video_timed(s: &mut Session, id: &str, timing: Option<Json>) {
    let mut params = json!({
        "slide": "slide1",
        "id": id,
        "kind": { "type": "video", "src": "media/clip.mp4" },
        "frame": { "x": 100, "y": 20, "w": 320, "h": 180 }
    });
    if let Some(timing) = timing {
        params["timing"] = timing;
    }
    s.execute("object.add", &params).expect("add video");
}

fn add_audio(s: &mut Session, id: &str) {
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": id,
            "kind": { "type": "audio", "src": "media/voice.wav" },
            "frame": { "x": 20, "y": 20, "w": 40, "h": 40 }
        }),
    )
    .expect("add audio");
}

fn add_text(s: &mut Session, id: &str) {
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": id,
            "kind": { "type": "text", "text": "Hello" },
            "frame": { "x": 20, "y": 240, "w": 200, "h": 40 }
        }),
    )
    .expect("add text");
}

/// (src, trim, cuts, splits, timing end) of media object `id` on slide1.
fn clip(s: &Session, id: &str) -> (String, Option<Trim>, Vec<MediaCut>, Vec<u64>, Option<u32>) {
    let obj = &s.course.slide("slide1").unwrap().object(id).unwrap().0;
    match &obj.kind {
        ObjectKind::Audio {
            src,
            trim,
            cuts,
            splits,
            ..
        }
        | ObjectKind::Video {
            src,
            trim,
            cuts,
            splits,
            ..
        } => (
            src.clone(),
            *trim,
            cuts.clone(),
            splits.clone(),
            obj.timing.end_ms,
        ),
        other => panic!("expected audio/video, got {other:?}"),
    }
}

fn cut(start_ms: u64, end_ms: u64) -> MediaCut {
    MediaCut { start_ms, end_ms }
}

#[test]
fn m109_s2_cut_merges_touching_and_overlapping_and_removes_splits_inside() {
    let mut s = Session::blank("M109 Cut");
    add_video(&mut s, "vid1");
    s.execute(
        "media.split",
        &json!({ "slide": "slide1", "object": "vid1", "at_ms": 3000, "file_duration_ms": 10000 }),
    )
    .expect("split at 3000");
    s.execute(
        "media.split",
        &json!({ "slide": "slide1", "object": "vid1", "at_ms": 6000, "file_duration_ms": 10000 }),
    )
    .expect("split at 6000");

    // The split at 3000 is inside [2500, 3500) and goes with it.
    let res = s
        .execute(
            "media.cut",
            &json!({ "slide": "slide1", "object": "vid1", "start_ms": 2500, "end_ms": 3500, "file_duration_ms": 10000 }),
        )
        .expect("cut");
    assert_eq!(res["changed"], json!(true));
    assert_eq!(clip(&s, "vid1").2, vec![cut(2500, 3500)]);
    assert_eq!(clip(&s, "vid1").3, vec![6000]);

    // Touching the existing cut merges into one.
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 3500, "end_ms": 5000, "file_duration_ms": 10000 }),
    )
    .expect("cut touching");
    assert_eq!(clip(&s, "vid1").2, vec![cut(2500, 5000)]);

    // Overlapping also merges.
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 4500, "end_ms": 5500, "file_duration_ms": 10000 }),
    )
    .expect("cut overlapping");
    assert_eq!(clip(&s, "vid1").2, vec![cut(2500, 5500)]);

    // One undo step per command.
    s.execute("edit.undo", &json!({})).expect("undo");
    assert_eq!(clip(&s, "vid1").2, vec![cut(2500, 5000)]);
    s.execute("edit.undo", &json!({})).expect("undo");
    assert_eq!(clip(&s, "vid1").2, vec![cut(2500, 3500)]);
    s.execute("edit.redo", &json!({})).expect("redo");
    assert_eq!(clip(&s, "vid1").2, vec![cut(2500, 5000)]);
}

#[test]
fn m109_s2_cut_and_split_refuse_hostile_and_degenerate_ranges() {
    let mut s = Session::blank("M109 Hostile");
    add_video(&mut s, "vid1");
    add_text(&mut s, "txt1");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 2000, "end_ms": 4000, "file_duration_ms": 10000 }),
    )
    .expect("seed cut");

    let baseline = s.course.clone();
    let baseline_undo = s.undo_len();
    let bad_cases = [
        // Removes the whole file.
        json!({ "slide": "slide1", "object": "vid1", "start_ms": 0, "end_ms": 10000, "file_duration_ms": 10000 }),
        // Leaves a 50 ms kept sliver before the existing cut.
        json!({ "slide": "slide1", "object": "vid1", "start_ms": 4050, "end_ms": 6000, "file_duration_ms": 10000 }),
        // Shorter than the 100 ms minimum.
        json!({ "slide": "slide1", "object": "vid1", "start_ms": 6000, "end_ms": 6050, "file_duration_ms": 10000 }),
        // Reversed and empty.
        json!({ "slide": "slide1", "object": "vid1", "start_ms": 7000, "end_ms": 6000, "file_duration_ms": 10000 }),
        json!({ "slide": "slide1", "object": "vid1", "start_ms": 6000, "end_ms": 6000, "file_duration_ms": 10000 }),
        // Zero.
        json!({ "slide": "slide1", "object": "vid1", "start_ms": 0, "end_ms": 0, "file_duration_ms": 10000 }),
        // Past the end of the file.
        json!({ "slide": "slide1", "object": "vid1", "start_ms": 9000, "end_ms": 11000, "file_duration_ms": 10000 }),
        // Hostile magnitude.
        json!({ "slide": "slide1", "object": "vid1", "start_ms": 9000, "end_ms": u64::MAX, "file_duration_ms": 10000 }),
        json!({ "slide": "slide1", "object": "vid1", "start_ms": 0, "end_ms": 1000, "file_duration_ms": u64::MAX }),
        // Missing end.
        json!({ "slide": "slide1", "object": "vid1", "start_ms": 9000, "file_duration_ms": 10000 }),
        // Not a media object.
        json!({ "slide": "slide1", "object": "txt1", "start_ms": 1000, "end_ms": 2000, "file_duration_ms": 10000 }),
        // Missing object.
        json!({ "slide": "slide1", "object": "nope", "start_ms": 1000, "end_ms": 2000, "file_duration_ms": 10000 }),
    ];
    for params in &bad_cases {
        assert!(
            s.execute("media.cut", params).is_err(),
            "cut must fail: {params}"
        );
        assert_eq!(s.course, baseline, "course changed after error: {params}");
        assert_eq!(
            s.undo_len(),
            baseline_undo,
            "undo pushed after error: {params}"
        );
    }
}

#[test]
fn m109_s2_split_and_join_respect_edges() {
    let mut s = Session::blank("M109 Split");
    add_video(&mut s, "vid1");

    for at_ms in [0u64, 10_000, u64::MAX] {
        assert!(
            s.execute(
                "media.split",
                &json!({ "slide": "slide1", "object": "vid1", "at_ms": at_ms, "file_duration_ms": 10000 })
            )
            .is_err(),
            "split at {at_ms} must fail"
        );
    }
    s.execute(
        "media.split",
        &json!({ "slide": "slide1", "object": "vid1", "at_ms": 2000, "file_duration_ms": 10000 }),
    )
    .expect("split at 2000");
    // Duplicate and within 100 ms of the existing split point.
    for at_ms in [2000u64, 2050, 1950] {
        assert!(
            s.execute(
                "media.split",
                &json!({ "slide": "slide1", "object": "vid1", "at_ms": at_ms, "file_duration_ms": 10000 })
            )
            .is_err(),
            "split at {at_ms} must fail"
        );
    }
    // Exactly 100 ms away is allowed.
    s.execute(
        "media.split",
        &json!({ "slide": "slide1", "object": "vid1", "at_ms": 2100, "file_duration_ms": 10000 }),
    )
    .expect("split exactly 100 ms away");

    // Inside a removed part, and within 100 ms of its edges, is refused.
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 4000, "end_ms": 6000, "file_duration_ms": 10000 }),
    )
    .expect("cut");
    for at_ms in [4000u64, 5000, 5950, 6000, 6099] {
        assert!(
            s.execute(
                "media.split",
                &json!({ "slide": "slide1", "object": "vid1", "at_ms": at_ms, "file_duration_ms": 10000 })
            )
            .is_err(),
            "split at {at_ms} must fail"
        );
    }
    s.execute(
        "media.split",
        &json!({ "slide": "slide1", "object": "vid1", "at_ms": 6100, "file_duration_ms": 10000 }),
    )
    .expect("split 100 ms past the cut end");

    // Join removes the split point; joining a missing one is refused.
    let res = s
        .execute(
            "media.join",
            &json!({ "slide": "slide1", "object": "vid1", "at_ms": 2000, "file_duration_ms": 10000 }),
        )
        .expect("join");
    assert_eq!(res["changed"], json!(true));
    assert_eq!(clip(&s, "vid1").3, vec![2100, 6100]);
    assert!(
        s.execute(
            "media.join",
            &json!({ "slide": "slide1", "object": "vid1", "at_ms": 2000, "file_duration_ms": 10000 })
        )
        .is_err()
    );
    s.execute("edit.undo", &json!({})).expect("undo join");
    assert_eq!(clip(&s, "vid1").3, vec![2000, 2100, 6100]);
}

#[test]
fn m109_s2_restore_middle_and_ends_absorbs_slivers() {
    let mut s = Session::blank("M109 Restore");
    add_video(&mut s, "vid1");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 1000, "end_ms": 4000, "file_duration_ms": 10000 }),
    )
    .expect("cut");

    // Restoring the middle leaves two cuts.
    s.execute(
        "media.restore",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 2000, "end_ms": 3000, "file_duration_ms": 10000 }),
    )
    .expect("restore middle");
    assert_eq!(clip(&s, "vid1").2, vec![cut(1000, 2000), cut(3000, 4000)]);

    // Restoring from 1050 leaves a 50 ms removed sliver, absorbed.
    s.execute(
        "media.restore",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 1050, "end_ms": 2000, "file_duration_ms": 10000 }),
    )
    .expect("restore leaving sliver");
    assert_eq!(clip(&s, "vid1").2, vec![cut(3000, 4000)]);

    // Restoring the whole remaining cut clears it.
    s.execute(
        "media.restore",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 0, "end_ms": 10000, "file_duration_ms": 10000 }),
    )
    .expect("restore all");
    assert!(clip(&s, "vid1").2.is_empty());

    // Restoring a 50 ms sliver inside a cut is absorbed: no change, no undo.
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 1000, "end_ms": 4000, "file_duration_ms": 10000 }),
    )
    .expect("cut again");
    let undo_before = s.undo_len();
    let res = s
        .execute(
            "media.restore",
            &json!({ "slide": "slide1", "object": "vid1", "start_ms": 2000, "end_ms": 2050, "file_duration_ms": 10000 }),
        )
        .expect("restore sliver");
    assert_eq!(res["changed"], json!(false));
    assert_eq!(clip(&s, "vid1").2, vec![cut(1000, 4000)]);
    assert_eq!(s.undo_len(), undo_before);

    // Restoring where nothing is removed changes nothing.
    let res = s
        .execute(
            "media.restore",
            &json!({ "slide": "slide1", "object": "vid1", "start_ms": 6000, "end_ms": 7000, "file_duration_ms": 10000 }),
        )
        .expect("restore elsewhere");
    assert_eq!(res["changed"], json!(false));
    assert_eq!(s.undo_len(), undo_before);
}

#[test]
fn m109_s2_set_cut_moves_edges_and_refuses_crossing() {
    let mut s = Session::blank("M109 SetCut");
    add_video(&mut s, "vid1");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 2000, "end_ms": 4000, "file_duration_ms": 10000 }),
    )
    .expect("cut 1");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 6000, "end_ms": 8000, "file_duration_ms": 10000 }),
    )
    .expect("cut 2");

    s.execute(
        "media.set_cut",
        &json!({ "slide": "slide1", "object": "vid1", "index": 0, "start_ms": 2500, "end_ms": 3500, "file_duration_ms": 10000 }),
    )
    .expect("move first cut");
    assert_eq!(clip(&s, "vid1").2, vec![cut(2500, 3500), cut(6000, 8000)]);

    let baseline = s.course.clone();
    for params in [
        // Crosses the next cut.
        json!({ "slide": "slide1", "object": "vid1", "index": 0, "start_ms": 2500, "end_ms": 6500, "file_duration_ms": 10000 }),
        // Crosses the previous cut.
        json!({ "slide": "slide1", "object": "vid1", "index": 1, "start_ms": 3000, "end_ms": 8000, "file_duration_ms": 10000 }),
        // Out of range index.
        json!({ "slide": "slide1", "object": "vid1", "index": 9, "start_ms": 1000, "end_ms": 2000, "file_duration_ms": 10000 }),
        // Hostile index.
        json!({ "slide": "slide1", "object": "vid1", "index": u64::MAX, "start_ms": 1000, "end_ms": 2000, "file_duration_ms": 10000 }),
        // Shrinking below the minimum.
        json!({ "slide": "slide1", "object": "vid1", "index": 0, "start_ms": 2500, "end_ms": 2550, "file_duration_ms": 10000 }),
    ] {
        assert!(s.execute("media.set_cut", &params).is_err(), "{params}");
        assert_eq!(s.course, baseline, "{params}");
    }

    // Touching the neighbour at its edge is allowed and merges into it:
    // stored cuts stay merged when they touch, as the one visible
    // removed part the author sees.
    s.execute(
        "media.set_cut",
        &json!({ "slide": "slide1", "object": "vid1", "index": 0, "start_ms": 2500, "end_ms": 6000, "file_duration_ms": 10000 }),
    )
    .expect("touch next cut");
    assert_eq!(clip(&s, "vid1").2, vec![cut(2500, 8000)]);
}

#[test]
fn m109_s2_clear_cuts_restores_all_and_reports() {
    let mut s = Session::blank("M109 Clear");
    add_audio(&mut s, "aud1");
    s.execute(
        "media.split",
        &json!({ "slide": "slide1", "object": "aud1", "at_ms": 1500, "file_duration_ms": 8000 }),
    )
    .expect("split");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "aud1", "start_ms": 2000, "end_ms": 3000, "file_duration_ms": 8000 }),
    )
    .expect("cut audio");

    let res = s
        .execute(
            "media.clear_cuts",
            &json!({ "slide": "slide1", "object": "aud1", "file_duration_ms": 8000 }),
        )
        .expect("clear");
    assert_eq!(res["changed"], json!(true));
    assert_eq!(res["cleared_cuts"], json!(1));
    assert!(clip(&s, "aud1").2.is_empty());
    // Split points survive clearing the cuts.
    assert_eq!(clip(&s, "aud1").3, vec![1500]);

    // Clearing again changes nothing and adds no undo step.
    let undo_before = s.undo_len();
    let res = s
        .execute(
            "media.clear_cuts",
            &json!({ "slide": "slide1", "object": "aud1", "file_duration_ms": 8000 }),
        )
        .expect("clear again");
    assert_eq!(res["changed"], json!(false));
    assert_eq!(s.undo_len(), undo_before);

    s.execute("edit.undo", &json!({})).expect("undo");
    assert_eq!(clip(&s, "aud1").2, vec![cut(2000, 3000)]);
}

#[test]
fn m109_s2_bar_follows_clip_end_only_when_it_matched() {
    let mut s = Session::blank("M109 Bar");
    s.execute(
        "slide.set_duration",
        &json!({ "slide": "slide1", "ms": 30000 }),
    )
    .expect("longer slide");
    // Bar starts at 1000 and ends at 11000: the 10000 ms clip's matched end.
    add_video_timed(
        &mut s,
        "vid1",
        Some(json!({ "start_ms": 1000, "end_ms": 11000 })),
    );
    // Bar ends 100 ms past the clip end: not matched.
    add_video_timed(
        &mut s,
        "vid2",
        Some(json!({ "start_ms": 1000, "end_ms": 11100 })),
    );
    s = Session::new(s.course.clone());

    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 2000, "end_ms": 4000, "file_duration_ms": 10000 }),
    )
    .expect("cut matched bar");
    assert_eq!(clip(&s, "vid1").4, Some(9000));

    s.execute(
        "media.restore",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 2000, "end_ms": 4000, "file_duration_ms": 10000 }),
    )
    .expect("restore");
    assert_eq!(clip(&s, "vid1").4, Some(11000));

    // A trim through media.set_trim follows the same rule.
    s.execute(
        "media.set_trim",
        &json!({ "slide": "slide1", "object": "vid1", "trim": { "start_ms": 1000, "end_ms": 9000 }, "file_duration_ms": 10000 }),
    )
    .expect("trim");
    assert_eq!(clip(&s, "vid1").4, Some(9000));

    // The unmatched bar stays put.
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid2", "start_ms": 2000, "end_ms": 4000, "file_duration_ms": 10000 }),
    )
    .expect("cut unmatched bar");
    assert_eq!(clip(&s, "vid2").4, Some(11100));
}

#[test]
fn m109_s2_set_trim_sets_resets_and_refuses_slivers() {
    let mut s = Session::blank("M109 Trim");
    add_video(&mut s, "vid1");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 2000, "end_ms": 4000, "file_duration_ms": 10000 }),
    )
    .expect("cut");

    // Trimming to 1950 would leave a 50 ms kept part before the cut.
    assert!(
        s.execute(
            "media.set_trim",
            &json!({ "slide": "slide1", "object": "vid1", "trim": { "start_ms": 1950 }, "file_duration_ms": 10000 })
        )
        .is_err()
    );
    // Reversed trim and trim past the file end are refused.
    for params in [
        json!({ "slide": "slide1", "object": "vid1", "trim": { "start_ms": 5000, "end_ms": 4000 }, "file_duration_ms": 10000 }),
        json!({ "slide": "slide1", "object": "vid1", "trim": { "start_ms": 0, "end_ms": 11000 }, "file_duration_ms": 10000 }),
        json!({ "slide": "slide1", "object": "vid1", "trim": { "start_ms": 10000 }, "file_duration_ms": 10000 }),
    ] {
        assert!(s.execute("media.set_trim", &params).is_err(), "{params}");
    }

    let res = s
        .execute(
            "media.set_trim",
            &json!({ "slide": "slide1", "object": "vid1", "trim": { "start_ms": 1000, "end_ms": 9000 }, "file_duration_ms": 10000 }),
        )
        .expect("set trim");
    assert_eq!(res["changed"], json!(true));
    assert_eq!(
        clip(&s, "vid1").1,
        Some(Trim {
            start_ms: 1000,
            end_ms: Some(9000)
        })
    );
    assert_eq!(res["clip_length_ms"], json!(6000));

    // Setting the same trim again changes nothing.
    let undo_before = s.undo_len();
    let res = s
        .execute(
            "media.set_trim",
            &json!({ "slide": "slide1", "object": "vid1", "trim": { "start_ms": 1000, "end_ms": 9000 }, "file_duration_ms": 10000 }),
        )
        .expect("set same trim");
    assert_eq!(res["changed"], json!(false));
    assert_eq!(s.undo_len(), undo_before);

    // Null resets; the flat shape works too.
    s.execute(
        "media.set_trim",
        &json!({ "slide": "slide1", "object": "vid1", "trim": null, "file_duration_ms": 10000 }),
    )
    .expect("reset trim");
    assert_eq!(clip(&s, "vid1").1, None);
    s.execute(
        "media.set_trim",
        &json!({ "slide": "slide1", "object": "vid1", "start_ms": 500, "file_duration_ms": 10000 }),
    )
    .expect("flat trim");
    assert_eq!(
        clip(&s, "vid1").1,
        Some(Trim {
            start_ms: 500,
            end_ms: None
        })
    );
}

#[test]
fn m109_s2_apply_edits_refuses_cuts_without_include_and_reports_clearing() {
    let mut s = Session::blank("M109 ApplyEdits");
    add_video(&mut s, "vid1");
    s.execute(
        "object.set_media",
        &json!({ "slide": "slide1", "object": "vid1", "trim": { "start_ms": 100, "end_ms": 9000 } }),
    )
    .expect("trim");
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

    let baseline = s.course.clone();
    let err = s
        .execute(
            "media.apply_edits",
            &json!({
                "slide": "slide1", "object": "vid1", "src": "media/clip-edit-1.mp4",
                "edits": [{ "op": "cut_range", "start_ms": 2000, "end_ms": 4000 }]
            }),
        )
        .expect_err("apply_edits must refuse while cuts are present");
    assert!(err.to_string().contains("include_cuts"), "{err}");
    assert_eq!(s.course, baseline);

    let res = s
        .execute(
            "media.apply_edits",
            &json!({
                "slide": "slide1", "object": "vid1", "src": "media/clip-edit-1.mp4",
                "include_cuts": true,
                "edits": [{ "op": "cut_range", "start_ms": 2000, "end_ms": 4000 }]
            }),
        )
        .expect("apply_edits with include_cuts");
    assert_eq!(res["cleared_cuts"], json!(1));
    assert_eq!(res["cleared_splits"], json!(1));
    let (src, trim, cuts, splits, _) = clip(&s, "vid1");
    assert_eq!(src, "media/clip-edit-1.mp4");
    assert_eq!(trim, None);
    assert!(cuts.is_empty());
    assert!(splits.is_empty());

    s.execute("edit.undo", &json!({})).expect("undo");
    assert_eq!(s.course, baseline);
}

#[test]
fn m109_s2_replacing_the_file_clears_cuts_and_splits() {
    let mut s = Session::blank("M109 Replace");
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

    // Through object.set_media with a new src.
    let res = s
        .execute(
            "object.set_media",
            &json!({ "slide": "slide1", "object": "vid1", "src": "media/other.mp4" }),
        )
        .expect("set_media new src");
    assert_eq!(res["cleared_cuts"], json!(1));
    assert_eq!(res["cleared_splits"], json!(1));
    assert!(clip(&s, "vid1").2.is_empty());
    assert!(clip(&s, "vid1").3.is_empty());

    s.execute("edit.undo", &json!({})).expect("undo");
    assert_eq!(clip(&s, "vid1").2, vec![cut(2000, 4000)]);

    // Through object.update replacing the whole kind.
    let res = s
        .execute(
            "object.update",
            &json!({
                "slide": "slide1", "object": "vid1",
                "kind": { "type": "video", "src": "media/replaced.mp4" }
            }),
        )
        .expect("update kind");
    assert_eq!(res["cleared_cuts"], json!(1));
    let (src, _, cuts, splits, _) = clip(&s, "vid1");
    assert_eq!(src, "media/replaced.mp4");
    assert!(cuts.is_empty());
    assert!(splits.is_empty());
}

#[test]
fn m109_s2_remote_source_is_refused() {
    let mut s = Session::blank("M109 Remote");
    add_video(&mut s, "vid1");
    // Point the object at a remote file the way a streamed course would.
    if let Some(obj) = s.course.scenes[0].slides[0]
        .objects
        .iter_mut()
        .find(|o| o.id == "vid1")
        && let ObjectKind::Video { src, .. } = &mut obj.kind
    {
        *src = "https://example.com/clip.mp4".to_owned();
    }
    s = Session::new(s.course.clone());
    let err = s
        .execute(
            "media.cut",
            &json!({ "slide": "slide1", "object": "vid1", "start_ms": 1000, "end_ms": 2000, "file_duration_ms": 10000 }),
        )
        .expect_err("remote cut must fail");
    assert!(
        err.to_string()
            .contains("Add the file to the course to cut it."),
        "{err}"
    );
}

#[test]
fn m109_s2_layer_and_master_objects_and_duplicate_keep_cuts() {
    let mut s = Session::blank("M109 LayerMaster");
    // A media object on a slide layer.
    s.execute(
        "layer.add",
        &json!({ "slide": "slide1", "id": "layer1", "name": "Layer 1" }),
    )
    .expect("add layer");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1", "layer": "layer1", "id": "vid_layer",
            "kind": { "type": "video", "src": "media/layer.mp4" },
            "frame": { "x": 0, "y": 0, "w": 320, "h": 180 }
        }),
    )
    .expect("add layer video");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid_layer", "start_ms": 1000, "end_ms": 2000, "file_duration_ms": 9000 }),
    )
    .expect("cut layer video");

    // Duplicating it keeps the cuts.
    let dup = s
        .execute(
            "object.duplicate",
            &json!({ "slide": "slide1", "object": "vid_layer" }),
        )
        .expect("duplicate");
    let dup_id = dup["id"].as_str().expect("duplicate id").to_owned();
    let dup_obj = &s.course.slide("slide1").unwrap().object(&dup_id).unwrap().0;
    match &dup_obj.kind {
        ObjectKind::Video { cuts, .. } => assert_eq!(*cuts, vec![cut(1000, 2000)]),
        other => panic!("expected video, got {other:?}"),
    }

    // A media object on a master.
    s.execute("master.add", &json!({ "title": "M", "id": "m109master" }))
        .expect("add master");
    let master_id = s.course.masters[0].id.clone();
    s.execute(
        "object.add",
        &json!({
            "slide": master_id, "id": "vid_master",
            "kind": { "type": "video", "src": "media/master.mp4" },
            "frame": { "x": 0, "y": 0, "w": 320, "h": 180 }
        }),
    )
    .expect("add master video");
    s.execute(
        "media.cut",
        &json!({ "slide": "slide1", "object": "vid_master", "start_ms": 1000, "end_ms": 2000, "file_duration_ms": 9000 }),
    )
    .expect_err("master object is addressed by its master slide");
    s.execute(
        "media.cut",
        &json!({ "slide": master_id, "object": "vid_master", "start_ms": 1000, "end_ms": 2000, "file_duration_ms": 9000 }),
    )
    .expect("cut master video");
    let master_obj = &s.course.masters[0].objects[0];
    match &master_obj.kind {
        ObjectKind::Video { cuts, .. } => assert_eq!(*cuts, vec![cut(1000, 2000)]),
        other => panic!("expected video, got {other:?}"),
    }
}
