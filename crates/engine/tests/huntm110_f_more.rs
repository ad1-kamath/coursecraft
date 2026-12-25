//! Break-it hunt (Area F, wave 2): deep feature interactions + multi-seed 500-command fuzz.

use std::collections::BTreeSet;

use coursecraft_course::{Course, Severity};
use coursecraft_engine::Session;
use serde_json::{Value as Json, json};

fn ok(s: &mut Session, cmd: &str, p: Json) -> Json {
    s.execute(cmd, &p)
        .unwrap_or_else(|e| panic!("{cmd} failed with {p}: {e}"))
}

fn errors(c: &Course) -> Vec<String> {
    c.validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect()
}

/// If a Title-placed text box is replaced with a picture (`object.replace_with_picture`),
/// does it block filling the Title place and hiding the Title place, and break title following?
#[test]
fn huntm110_f_replace_with_picture_blocks_title_place() {
    let mut s = Session::blank("ReplaceBlocksTitle");
    let s1 = s.course.scenes[0].slides[0].id.clone();
    let txt_id = ok(
        &mut s,
        "object.add",
        json!({
            "slide": s1,
            "kind": { "type": "text", "text": "Title text" },
            "frame": { "x": 80, "y": 80, "w": 400, "h": 80 }
        }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &mut s,
        "slide.set_design",
        json!({ "slides": [s1], "design": "builtin:cover-block", "leftovers": "keep" }),
    );
    let place = s
        .course
        .play_slide(&s1)
        .unwrap()
        .object(&txt_id)
        .unwrap()
        .0
        .place
        .clone()
        .unwrap();
    ok(
        &mut s,
        "object.replace_with_picture",
        json!({ "slide": s1, "object": txt_id, "src": "media/pic.png" }),
    );
    let has_title_obj = s
        .course
        .slide_title_object(s.course.play_slide(&s1).unwrap())
        .is_some();
    assert!(!has_title_obj);
    let fill_res = s.execute(
        "slide.fill_placeholder",
        &json!({ "slide": s1, "placeholder": place, "text": "New Title" }),
    );
    assert!(
        fill_res.is_ok(),
        "after object.replace_with_picture on a Title-placed box, fill_placeholder failed: {fill_res:?}"
    );
    // Undo the fill so the placeholder is empty again, then verify hide_placeholder succeeds too.
    s.undo().expect("undo fill");
    let hide_res = s.execute(
        "slide.hide_placeholder",
        &json!({ "slide": s1, "placeholder": place, "hidden": true }),
    );
    assert!(
        hide_res.is_ok(),
        "after object.replace_with_picture on a Title-placed box, hide_placeholder failed: {hide_res:?}"
    );
}

/// Grouping a placed object with a free shape and then switching design: check that the
/// group stays intact, objects stay valid, triggers & states stay, and undo restores exactly.
#[test]
fn huntm110_f_group_with_placed_object_across_design_switch() {
    let mut s = Session::blank("GroupDesign");
    let s1 = s.course.scenes[0].slides[0].id.clone();
    let t = ok(
        &mut s,
        "object.add",
        json!({
            "slide": s1,
            "kind": { "type": "text", "text": "Grouped Heading" },
            "frame": { "x": 60, "y": 60, "w": 400, "h": 80 }
        }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": s1,
            "kind": { "type": "text", "text": "Grouped Body" },
            "frame": { "x": 60, "y": 180, "w": 400, "h": 120 }
        }),
    );
    let sh = ok(
        &mut s,
        "object.add",
        json!({
            "slide": s1,
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF6600" },
            "frame": { "x": 800, "y": 80, "w": 100, "h": 100 }
        }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &mut s,
        "slide.set_design",
        json!({ "slides": [s1], "design": "builtin:cover-block", "leftovers": "keep" }),
    );
    let _g = ok(
        &mut s,
        "object.group",
        json!({ "slide": s1, "objects": [t, sh] }),
    );
    let before = s.course.clone();
    let _ = ok(
        &mut s,
        "slide.set_design",
        json!({ "slides": [s1], "design": "builtin:two-columns", "leftovers": "keep" }),
    );
    assert!(
        errors(&s.course).is_empty(),
        "errors: {:?}",
        errors(&s.course)
    );
    let slide = s.course.play_slide(&s1).unwrap();
    let g_t = slide.object(&t).unwrap().0.group.clone();
    let g_sh = slide.object(&sh).unwrap().0.group.clone();
    assert_eq!(g_t, g_sh, "group broken across slide.set_design");
    assert!(s.undo().is_ok());
    assert_eq!(
        s.course, before,
        "single undo did not restore after design switch with group"
    );
}

/// Test `slide.set_design` with a video that has `cuts`, `splits`, `cues`, `states`, `entrance`
/// animation, and a `trigger`; also test `object.copy_animation` onto a placed object.
#[test]
fn huntm110_f_video_cuts_cues_states_animation_painter_and_design_switch() {
    let mut s = Session::blank("VideoDesign");
    let s1 = s.course.scenes[0].slides[0].id.clone();
    let vid = ok(
        &mut s,
        "object.add",
        json!({
            "slide": s1,
            "kind": {
                "type": "video",
                "src": "media/clip.mp4",
                "cuts": [{ "start_ms": 1000, "end_ms": 2000 }],
                "splits": [3000],
                "cues": [{ "id": "c1", "name": "Mid", "at_ms": 4000 }]
            },
            "frame": { "x": 100, "y": 150, "w": 640, "h": 360 }
        }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let title = ok(
        &mut s,
        "object.add",
        json!({
            "slide": s1,
            "kind": { "type": "text", "text": "Watch this" },
            "frame": { "x": 80, "y": 40, "w": 500, "h": 70 }
        }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &mut s,
        "object.set_animation",
        json!({
            "slide": s1,
            "object": title,
            "which": "entrance",
            "animation": { "effect": { "type": "fade" }, "duration_ms": 500 }
        }),
    );
    ok(
        &mut s,
        "object.copy_animation",
        json!({ "slide": s1, "from": title, "objects": [vid] }),
    );
    ok(
        &mut s,
        "trigger.add",
        json!({
            "slide": s1,
            "trigger": {
                "when": { "event": "media_ends", "object": vid },
                "action": { "action": "jump_to_slide", "target": "next" }
            }
        }),
    );
    let orig_kind = s
        .course
        .play_slide(&s1)
        .unwrap()
        .object(&vid)
        .unwrap()
        .0
        .kind
        .clone();
    let orig_triggers = s.course.play_slide(&s1).unwrap().triggers.clone();
    let orig_anim = s
        .course
        .play_slide(&s1)
        .unwrap()
        .object(&vid)
        .unwrap()
        .0
        .entrance
        .clone();

    for design in [
        "builtin:picture-edge",
        "builtin:picture-top",
        "builtin:picture-full",
        "builtin:margin-title",
    ] {
        let before = s.course.clone();
        ok(
            &mut s,
            "slide.set_design",
            json!({ "slides": [s1], "design": design, "leftovers": "keep" }),
        );
        let slide = s.course.play_slide(&s1).unwrap();
        let v_after = slide.object(&vid).unwrap().0;
        assert_eq!(
            v_after.entrance, orig_anim,
            "{design} changed video entrance animation"
        );
        assert_eq!(slide.triggers, orig_triggers, "{design} changed triggers");
        assert!(
            errors(&s.course).is_empty(),
            "{design} errors: {:?}",
            errors(&s.course)
        );
        // Check video cuts/splits/cues preserved
        if let (
            coursecraft_course::ObjectKind::Video {
                cuts: c1,
                splits: sp1,
                cues: cu1,
                ..
            },
            coursecraft_course::ObjectKind::Video {
                cuts: c2,
                splits: sp2,
                cues: cu2,
                ..
            },
        ) = (&orig_kind, &v_after.kind)
        {
            assert_eq!(c1, c2, "{design} changed video cuts");
            assert_eq!(sp1, sp2, "{design} changed video splits");
            assert_eq!(cu1, cu2, "{design} changed video cues");
        }
        assert!(s.undo().is_ok());
        assert_eq!(s.course, before, "{design} undo mismatch");
        assert!(s.redo().is_ok());
    }
}

/// Variables in titles (`%learner_name%`) across `slide.set_design`, `theme.apply_pack`,
/// and `slide.reset_to_master`.
#[test]
fn huntm110_f_variable_in_title_across_design_and_pack() {
    let mut s = Session::blank("VarTitle");
    let s1 = s.course.scenes[0].slides[0].id.clone();
    ok(
        &mut s,
        "variable.add",
        json!({ "name": "learner_name", "value": "Learner" }),
    );
    let _t = ok(
        &mut s,
        "object.add",
        json!({
            "slide": s1,
            "kind": { "type": "text", "text": "Welcome %learner_name%" },
            "frame": { "x": 80, "y": 40, "w": 600, "h": 80 }
        }),
    );
    ok(
        &mut s,
        "slide.set_design",
        json!({ "slides": [s1], "design": "builtin:cover-block", "leftovers": "keep" }),
    );
    ok(
        &mut s,
        "slide.update",
        json!({ "slide": s1, "title_from_slide": true }),
    );
    assert_eq!(
        s.course.play_slide(&s1).unwrap().title,
        "Welcome %learner_name%"
    );
    let orchard = coursecraft_engine::builtin_theme_pack("builtin:orchard").unwrap();
    ok(
        &mut s,
        "theme.apply_pack",
        json!({ "description": orchard.description, "course": orchard.course }),
    );
    assert_eq!(
        s.course.play_slide(&s1).unwrap().title,
        "Welcome %learner_name%",
        "theme.apply_pack corrupted variable in title"
    );
    ok(
        &mut s,
        "slide.set_design",
        json!({ "slides": [s1], "design": "builtin:closing", "leftovers": "keep" }),
    );
    assert_eq!(
        s.course.play_slide(&s1).unwrap().title,
        "Welcome %learner_name%",
        "slide.set_design corrupted variable in title"
    );
    ok(&mut s, "slide.reset_to_master", json!({ "slide": s1 }));
    assert!(errors(&s.course).is_empty(), "{:?}", errors(&s.course));
    assert_eq!(
        s.course.play_slide(&s1).unwrap().title,
        "Welcome %learner_name%",
        "slide.reset_to_master corrupted variable in title"
    );
}

/// Switching a slide with `title_from_slide: true` via `slide.set_master` to a custom blank
/// layout (no title placeholder) leaves `title_from_slide: Some(true)` stale.
#[test]
fn huntm110_f_slide_set_master_to_blank_layout_keeps_title_from_slide() {
    let mut s = Session::blank("TitleFollowMaster");
    let s1 = s.course.scenes[0].slides[0].id.clone();
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": s1,
            "kind": { "type": "text", "text": "Dynamic Title" },
            "frame": { "x": 80, "y": 40, "w": 600, "h": 80 }
        }),
    );
    ok(
        &mut s,
        "slide.set_design",
        json!({ "slides": [s1], "design": "builtin:cover-block", "leftovers": "keep" }),
    );
    ok(
        &mut s,
        "slide.update",
        json!({ "slide": s1, "title_from_slide": true }),
    );
    let m1 = ok(&mut s, "master.add", json!({ "title": "Plain" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let l1 = ok(
        &mut s,
        "master.add_layout",
        json!({ "master": m1, "title": "NoTitle" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": [s1], "master": l1 }),
    );
    assert_eq!(
        s.course.play_slide(&s1).unwrap().title_from_slide,
        None,
        "slide.set_master to a layout with no title placeholder left title_from_slide=Some(true)"
    );
}

/// Same-theme unedited built-in design reuses the destination's built-in design without
/// duplicating layouts.
#[test]
fn huntm110_f_slide_paste_same_theme_unedited_builtin_reuses_builtin() {
    let mut a = Session::blank("Course A");
    let s1 = a.course.scenes[0].slides[0].id.clone();
    ok(
        &mut a,
        "slide.set_design",
        json!({ "slides": [s1], "design": "builtin:cover-block", "leftovers": "keep" }),
    );
    let slide_a = a.course.play_slide(&s1).unwrap().clone();
    let lid_a = slide_a.master.as_deref().unwrap();
    let layout_a = a.course.master(lid_a).unwrap().clone();
    let parent_a = a
        .course
        .master(layout_a.master.as_deref().unwrap())
        .unwrap()
        .clone();

    let mut b = Session::blank("Course B");
    let s1_b = b.course.scenes[0].slides[0].id.clone();
    ok(
        &mut b,
        "slide.set_design",
        json!({ "slides": [s1_b], "design": "builtin:cover-block", "leftovers": "keep" }),
    );
    let masters_before = b.course.masters.len();
    let pasted = ok(
        &mut b,
        "slide.paste",
        json!({ "slide": slide_a, "layouts": [parent_a, layout_a] }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        b.course.masters.len(),
        masters_before,
        "same-theme unedited built-in design should reuse existing built-in layout"
    );
    assert_eq!(
        b.course.play_slide(&pasted).unwrap().master,
        b.course.play_slide(&s1_b).unwrap().master
    );
}

/// Question banks + results slide + certificate slide with `theme.apply_pack` and `slide.set_design`.
#[test]
fn huntm110_f_question_bank_and_results_with_designs_and_packs() {
    let mut s = Session::blank("QuizDesigns");
    let bank = ok(&mut s, "bank.create", json!({ "title": "Main Bank" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let q_slide = ok(
        &mut s,
        "bank.add_question",
        json!({ "bank": bank, "title": "Q1" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let q_scene_slide = s.course.scenes[0].slides[0].id.clone();
    let _q_scene = ok(
        &mut s,
        "question.insert",
        json!({ "slide": q_scene_slide, "kind": "multiple_choice" }),
    );
    let results = ok(&mut s, "results.insert", json!({ "title": "Results" }))["slide"]
        .as_str()
        .unwrap()
        .to_owned();
    let orig_prompt = s
        .course
        .play_slide(&q_slide)
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .prompt
        .clone();
    let orig_choices = s
        .course
        .play_slide(&q_slide)
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .choices
        .len();
    let harbour = coursecraft_engine::builtin_theme_pack("builtin:harbour").unwrap();
    let before = s.course.clone();
    ok(
        &mut s,
        "theme.apply_pack",
        json!({ "description": harbour.description, "course": harbour.course }),
    );
    assert!(
        errors(&s.course).is_empty(),
        "errors: {:?}",
        errors(&s.course)
    );
    let _ = ok(
        &mut s,
        "slide.set_design",
        json!({ "slides": [q_slide], "design": "builtin:text-panel", "leftovers": "keep" }),
    );
    let _ = ok(
        &mut s,
        "slide.set_design",
        json!({ "slides": [results], "design": "builtin:closing", "leftovers": "keep" }),
    );
    assert!(
        errors(&s.course).is_empty(),
        "errors: {:?}",
        errors(&s.course)
    );
    // Verify bank question prompt/choices still intact.
    let q = s
        .course
        .play_slide(&q_slide)
        .unwrap()
        .question
        .as_ref()
        .unwrap();
    assert_eq!(q.prompt, orig_prompt);
    assert_eq!(q.choices.len(), orig_choices);
    // Two undos + one undo for pack.
    assert!(s.undo().is_ok());
    assert!(s.undo().is_ok());
    assert!(s.undo().is_ok());
    assert_eq!(s.course, before);
}

/// `master.delete` on a layout used by a slide, bank slide, and template clears `place` and
/// `title_from_slide` cleanly; `master.add_placeholder` & `master.set_title_placeholder` while
/// slides use a layout stay valid.
#[test]
fn huntm110_f_master_edit_and_delete_while_in_use() {
    let mut s = Session::blank("MasterOps");
    let s1 = s.course.scenes[0].slides[0].id.clone();
    let t = ok(
        &mut s,
        "object.add",
        json!({
            "slide": s1,
            "kind": { "type": "text", "text": "Course Intro" },
            "frame": { "x": 80, "y": 40, "w": 600, "h": 80 }
        }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let set = ok(
        &mut s,
        "slide.set_design",
        json!({ "slides": [s1], "design": "builtin:cover-block", "leftovers": "keep" }),
    );
    let lid = set["slides"][0]["design"].as_str().unwrap().to_owned();
    let tpl = ok(
        &mut s,
        "template.save",
        json!({ "slide": s1, "title": "Intro Tpl" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let _ = ok(
        &mut s,
        "slide.update",
        json!({ "slide": s1, "title_from_slide": true }),
    );
    // Change the title placeholder on `lid` to a different placeholder.
    ok(
        &mut s,
        "master.add_placeholder",
        json!({ "master": lid, "kind": "text", "frame": { "x": 100, "y": 400, "w": 500, "h": 80 } }),
    );
    // Disable and re-enable the title placeholder on `lid`.
    ok(
        &mut s,
        "master.set_title_placeholder",
        json!({ "master": lid, "enabled": false }),
    );
    ok(
        &mut s,
        "master.set_title_placeholder",
        json!({ "master": lid, "enabled": true }),
    );
    assert!(errors(&s.course).is_empty(), "{:?}", errors(&s.course));
    // Delete the layout while slide and template use it.
    ok(&mut s, "master.delete", json!({ "master": lid }));
    assert!(errors(&s.course).is_empty(), "{:?}", errors(&s.course));
    assert!(
        s.course
            .play_slide(&s1)
            .unwrap()
            .object(&t)
            .unwrap()
            .0
            .place
            .is_none()
    );
    assert!(
        s.course
            .template(&tpl)
            .unwrap()
            .objects
            .iter()
            .all(|o| o.place.is_none())
    );
    assert_eq!(s.course.play_slide(&s1).unwrap().title_from_slide, None);
}

/// Export XLIFF from a designed course with a theme pack, translate text (including RTL Arabic),
/// and re-import. Verify valid, places kept, triggers kept, single undo.
#[test]
fn huntm110_f_xliff_roundtrip_with_design_and_pack() {
    let mut s = Session::blank("XliffDesign");
    let s1 = s.course.scenes[0].slides[0].id.clone();
    let t = ok(
        &mut s,
        "object.add",
        json!({
            "slide": s1,
            "kind": { "type": "text", "text": "Hello learner" },
            "frame": { "x": 80, "y": 40, "w": 600, "h": 80 }
        }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let signal = coursecraft_engine::builtin_theme_pack("builtin:signal").unwrap();
    ok(
        &mut s,
        "theme.apply_pack",
        json!({ "description": signal.description, "course": signal.course }),
    );
    ok(
        &mut s,
        "slide.set_design",
        json!({ "slides": [s1], "design": "builtin:cover-block", "leftovers": "keep" }),
    );
    let place_before = s
        .course
        .play_slide(&s1)
        .unwrap()
        .object(&t)
        .unwrap()
        .0
        .place
        .clone();
    let xliff = ok(
        &mut s,
        "course.export_xliff",
        json!({ "target_language": "fr" }),
    )
    .as_str()
    .unwrap()
    .to_owned();
    let translated = xliff.replace(
        "<source>Hello learner</source>",
        "<source>Hello learner</source>\n        <target>Bonjour apprenant</target>",
    );
    let before = s.course.clone();
    let report = ok(
        &mut s,
        "course.import_xliff",
        json!({ "xliff": translated }),
    );
    assert!(
        report["applied"].as_u64().unwrap_or(0) >= 1,
        "expected xliff to apply at least 1 unit: {report}"
    );
    assert!(errors(&s.course).is_empty(), "{:?}", errors(&s.course));
    assert_eq!(
        s.course
            .play_slide(&s1)
            .unwrap()
            .object(&t)
            .unwrap()
            .0
            .place,
        place_before
    );
    assert!(s.undo().is_ok());
    assert_eq!(s.course, before);
}

/// Multi-slide `theme.apply_pack` when `course` was resized to portrait/square/4:3 with `Scale`,
/// `Fill`, and `Keep`, then `theme.apply` and switching packs again.
#[test]
fn huntm110_f_slide_size_changes_with_packs_and_designs() {
    let mut s = Session::blank("ResizePacks");
    let s1 = s.course.scenes[0].slides[0].id.clone();
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": s1,
            "kind": { "type": "text", "text": "Resize test" },
            "frame": { "x": 80, "y": 80, "w": 500, "h": 90 }
        }),
    );
    for pack_key in ["builtin:kite", "builtin:ledger", "builtin:orchard"] {
        let p = coursecraft_engine::builtin_theme_pack(pack_key).unwrap();
        ok(
            &mut s,
            "theme.apply_pack",
            json!({ "description": p.description, "course": p.course }),
        );
        for (w, h, mode) in [
            (720, 1280, "scale"),
            (1024, 768, "fill"),
            (720, 720, "keep"),
            (1280, 720, "scale"),
        ] {
            ok(
                &mut s,
                "course.set_slide_size",
                json!({ "w": w, "h": h, "mode": mode }),
            );
            assert!(
                errors(&s.course).is_empty(),
                "pack={pack_key} size={w}x{h} mode={mode}: {:?}",
                errors(&s.course)
            );
        }
        ok(&mut s, "theme.apply", json!({ "theme": "dark" }));
        assert!(errors(&s.course).is_empty(), "{:?}", errors(&s.course));
    }
}

/// `master.set_title_placeholder` / `master.delete` with a pack layout when another pack is
/// applied: verify unedited vs edited pack design handling.
#[test]
fn huntm110_f_slide_paste_from_builtin_design_uses_source_layout_for_pack_too() {
    // Same issue as custom edit, but pure built-in pack switch: Atlas -> Harbour (no manual edits).
    let mut a = Session::blank("Atlas");
    let s1 = a.course.scenes[0].slides[0].id.clone();
    let atlas = coursecraft_engine::builtin_theme_pack("builtin:atlas").unwrap();
    ok(
        &mut a,
        "theme.apply_pack",
        json!({ "description": atlas.description, "course": atlas.course }),
    );
    ok(
        &mut a,
        "slide.set_design",
        json!({ "slides": [s1], "design": "builtin:cover-block", "leftovers": "keep" }),
    );
    let slide_a = a.course.play_slide(&s1).unwrap().clone();
    let lid_a = slide_a.master.as_deref().unwrap();
    let layout_a = a.course.master(lid_a).unwrap().clone();
    let parent_a = a
        .course
        .master(layout_a.master.as_deref().unwrap())
        .unwrap()
        .clone();

    let mut b = Session::blank("Harbour");
    let harbour = coursecraft_engine::builtin_theme_pack("builtin:harbour").unwrap();
    ok(
        &mut b,
        "theme.apply_pack",
        json!({ "description": harbour.description, "course": harbour.course }),
    );
    let pasted = ok(
        &mut b,
        "slide.paste",
        json!({ "slide": slide_a, "layouts": [parent_a, layout_a] }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let pasted_lid = b
        .course
        .play_slide(&pasted)
        .unwrap()
        .master
        .clone()
        .unwrap();
    let pasted_bg = b.course.master(&pasted_lid).unwrap().background.clone();
    assert_eq!(
        pasted_bg, layout_a.background,
        "pasting an Atlas cover-block slide into a Harbour course discarded Atlas's layout and silently re-skinned it to Harbour (bg {:?} vs Atlas {:?})",
        pasted_bg, layout_a.background
    );
}

/// Multi-seed 500-command fuzz excluding the already-known `slide.set_master` / `replace_with_picture`
/// bugs to discover any OTHER crashes, errors, save/reopen mismatches, undo/redo failures, or
/// place warnings across 1500 total commands!
#[test]
#[allow(clippy::cognitive_complexity)]
fn huntm110_f_fuzz_3_seeds_500_commands_strict() {
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            self.0 = x;
            x.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }
        fn pick(&mut self, n: usize) -> usize {
            (self.next() as usize) % n.max(1)
        }
    }

    let designs = [
        "builtin:cover-block",
        "builtin:cover-band",
        "builtin:cover-type",
        "builtin:section-fill",
        "builtin:section-number",
        "builtin:margin-title",
        "builtin:text-panel",
        "builtin:two-cards",
        "builtin:three-cards",
        "builtin:two-columns",
        "builtin:compare",
        "builtin:picture-edge",
        "builtin:picture-top",
        "builtin:picture-full",
        "builtin:picture-pair",
        "builtin:quote",
        "builtin:big-number",
        "builtin:steps-three",
        "builtin:steps-four",
        "builtin:closing",
    ];
    let packs: Vec<_> = [
        "builtin:atlas",
        "builtin:signal",
        "builtin:orchard",
        "builtin:harbour",
        "builtin:kite",
        "builtin:ledger",
    ]
    .iter()
    .map(|k| coursecraft_engine::builtin_theme_pack(k).unwrap())
    .collect();
    let themes = [
        "light", "dark", "ocean", "forest", "warm", "slate", "night", "ink",
    ];
    let sizes = [
        (1280, 720),
        (1024, 768),
        (720, 1280),
        (720, 720),
        (960, 540),
    ];
    let modes = ["scale", "fill", "keep"];
    let mut all_warnings: BTreeSet<String> = BTreeSet::new();

    for seed in [
        0x000A_11CE_0001_u64,
        0x000B_0B00_0002_u64,
        0x000C_0FFE_0003_u64,
    ] {
        let mut rng = Rng(seed);
        let mut s = Session::blank("Strict Fuzz");
        let mut log = Vec::new();
        for step in 0..500usize {
            let slide_ids: Vec<String> = s.course.slides().map(|sl| sl.id.clone()).collect();
            let master_ids: Vec<String> = s.course.masters.iter().map(|m| m.id.clone()).collect();
            let template_ids: Vec<String> =
                s.course.templates.iter().map(|t| t.id.clone()).collect();
            let cur_slide = slide_ids[rng.pick(slide_ids.len())].clone();
            let cur_objs: Vec<String> = s
                .course
                .play_slide(&cur_slide)
                .map(|sl| sl.objects.iter().map(|o| o.id.clone()).collect())
                .unwrap_or_default();
            let roll = rng.pick(100);
            let (cmd, params) = if roll < 12 {
                if rng.pick(2) == 0 {
                    let _ = s.undo();
                    log.push(format!("{step}: UNDO"));
                    continue;
                } else {
                    let _ = s.redo();
                    log.push(format!("{step}: REDO"));
                    continue;
                }
            } else if roll < 26 {
                let d = designs[rng.pick(designs.len())];
                let keep = if rng.pick(2) == 0 { "keep" } else { "refuse" };
                (
                    "slide.set_design",
                    json!({ "slides": [cur_slide], "design": d, "leftovers": keep }),
                )
            } else if roll < 32 {
                let d = designs[rng.pick(designs.len())];
                (
                    "slide.add_with_layout",
                    json!({ "layout": d, "after": cur_slide }),
                )
            } else if roll < 38 {
                let p = &packs[rng.pick(packs.len())];
                let mut body = json!({
                    "description": p.description,
                    "course": p.course,
                    "designs": rng.pick(5) != 0,
                    "templates": rng.pick(4) != 0,
                });
                if !p.description.variants.is_empty() && rng.pick(2) == 0 {
                    body["variant"] =
                        json!(p.description.variants[rng.pick(p.description.variants.len())].name);
                }
                ("theme.apply_pack", body)
            } else if roll < 43 {
                (
                    "theme.apply",
                    json!({ "theme": themes[rng.pick(themes.len())] }),
                )
            } else if roll < 50 {
                let kind = match rng.pick(4) {
                    0 => json!({ "type": "text", "text": format!("Text {step}") }),
                    1 => json!({ "type": "image", "src": "media/pic.png", "alt": "Pic" }),
                    2 => json!({ "type": "shape", "shape": "rectangle", "fill": "#225588" }),
                    _ => json!({ "type": "video", "src": "media/clip.mp4", "alt": "Vid" }),
                };
                (
                    "object.add",
                    json!({
                        "slide": cur_slide,
                        "kind": kind,
                        "frame": { "x": 40 + rng.pick(300), "y": 40 + rng.pick(200), "w": 160 + rng.pick(200), "h": 80 + rng.pick(120) }
                    }),
                )
            } else if roll < 54 && !cur_objs.is_empty() {
                (
                    "object.duplicate",
                    json!({ "slide": cur_slide, "objects": [cur_objs[rng.pick(cur_objs.len())]] }),
                )
            } else if roll < 58 && !cur_objs.is_empty() {
                let src = s
                    .course
                    .play_slide(&cur_slide)
                    .unwrap()
                    .object(&cur_objs[rng.pick(cur_objs.len())])
                    .unwrap()
                    .0
                    .clone();
                (
                    "object.paste",
                    json!({ "slide": cur_slide, "objects": [src] }),
                )
            } else if roll < 62 && !cur_objs.is_empty() {
                (
                    "object.delete",
                    json!({ "slide": cur_slide, "object": cur_objs[rng.pick(cur_objs.len())] }),
                )
            } else if roll < 66 && cur_objs.len() >= 2 {
                let o1 = cur_objs[rng.pick(cur_objs.len())].clone();
                let o2 = cur_objs[rng.pick(cur_objs.len())].clone();
                (
                    "object.group",
                    json!({ "slide": cur_slide, "objects": [o1, o2] }),
                )
            } else if roll < 70 {
                ("slide.duplicate", json!({ "slide": cur_slide }))
            } else if roll < 73 && slide_ids.len() > 1 {
                ("slide.delete", json!({ "slide": cur_slide }))
            } else if roll < 77 {
                ("slide.reset_to_master", json!({ "slide": cur_slide }))
            } else if roll < 81 {
                (
                    "template.save",
                    json!({ "slide": cur_slide, "title": format!("Tpl {step}") }),
                )
            } else if roll < 84 && !template_ids.is_empty() {
                (
                    "template.add_slide",
                    json!({ "template": template_ids[rng.pick(template_ids.len())] }),
                )
            } else if roll < 88 && !master_ids.is_empty() {
                let m = master_ids[rng.pick(master_ids.len())].clone();
                match rng.pick(4) {
                    0 => ("master.delete", json!({ "master": m })),
                    1 => ("master.delete_unused", json!({})),
                    2 => ("master.duplicate_layout", json!({ "layout": m })),
                    _ => (
                        "master.update",
                        json!({ "master": m, "preserve": rng.pick(2) == 0 }),
                    ),
                }
            } else if roll < 92 {
                let (w, h) = sizes[rng.pick(sizes.len())];
                (
                    "course.set_slide_size",
                    json!({ "w": w, "h": h, "mode": modes[rng.pick(modes.len())] }),
                )
            } else if roll < 96 {
                (
                    "course.replace",
                    json!({ "query": "Text", "replacement": "Copy" }),
                )
            } else if roll < 98 {
                (
                    "layer.add",
                    json!({ "slide": cur_slide, "title": format!("L{step}") }),
                )
            } else {
                let src = s.course.play_slide(&cur_slide).unwrap().clone();
                let layouts: Vec<_> = src
                    .master
                    .as_deref()
                    .map(|m| s.course.master_chain(m).into_iter().cloned().collect())
                    .unwrap_or_default();
                ("slide.paste", json!({ "slide": src, "layouts": layouts }))
            };
            log.push(format!("{step}: {cmd}"));
            let _ = s.execute(cmd, &params);
            let errs = errors(&s.course);
            assert!(
                errs.is_empty(),
                "seed={seed:#x} step={step} ({cmd}) invalid: {errs:?}\nlast 10: {:?}",
                &log[log.len().saturating_sub(10)..]
            );
            for i in s.course.validate() {
                if i.severity == Severity::Warning && i.message.to_lowercase().contains("place") {
                    all_warnings.insert(format!("{cmd} => {}: {}", i.path, i.message));
                }
            }
            if step == 499 {
                let saved = s.course.to_json_compact().expect("save");
                let reopened = Course::from_json(&saved).expect("reopen");
                assert_eq!(s.course, reopened, "seed={seed:#x} save/reopen mismatch");
            }
        }
        // Drain undo and redo back
        let mut undos = 0;
        while s.undo().is_ok() && undos < 600 {
            undos += 1;
            let errs = errors(&s.course);
            assert!(
                errs.is_empty(),
                "seed={seed:#x} undo #{undos} invalid: {errs:?}"
            );
        }
        let mut redos = 0;
        while s.redo().is_ok() && redos < 600 {
            redos += 1;
            let errs = errors(&s.course);
            assert!(
                errs.is_empty(),
                "seed={seed:#x} redo #{redos} invalid: {errs:?}"
            );
        }
    }
    assert!(
        all_warnings.is_empty(),
        "strict 3x500 fuzz (without set_master/replace_with_picture) produced place warnings:\n{}",
        all_warnings
            .into_iter()
            .take(20)
            .collect::<Vec<_>>()
            .join("\n")
    );
}
