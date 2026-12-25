//! Break-it hunt (Area F): slide designs and theme packs combined with the rest of CourseCraft.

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

fn place_warnings(c: &Course) -> Vec<String> {
    c.validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Warning && i.message.to_lowercase().contains("place"))
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect()
}

/// Copying a slide that uses a built-in design id whose layout was edited (or came from a
/// built-in theme pack) into another course drops the source layout because `slide.paste`
/// skips `bring_layout` whenever `builtin_designs::design_of(&mid).is_some()`.
#[test]
fn huntm110_f_slide_paste_drops_edited_or_pack_builtin_design() {
    // Course A applies the "atlas" built-in theme pack and puts a slide on `cover-block`.
    let mut a = Session::blank("Course A");
    let s1_a = a.course.scenes[0].slides[0].id.clone();
    let atlas = coursecraft_engine::builtin_theme_pack("builtin:atlas").unwrap();
    ok(
        &mut a,
        "theme.apply_pack",
        json!({ "description": atlas.description, "course": atlas.course }),
    );
    let _ = ok(
        &mut a,
        "slide.set_design",
        json!({ "slides": [s1_a], "design": "builtin:cover-block", "leftovers": "keep" }),
    );
    let layout_id_a = a.course.play_slide(&s1_a).unwrap().master.clone().unwrap();
    assert!(
        layout_id_a.starts_with("design-cover-block"),
        "expected design-cover-block id, got {layout_id_a}"
    );
    let slide_a = a.course.play_slide(&s1_a).unwrap().clone();
    let layout_a = a.course.master(&layout_id_a).unwrap().clone();
    let parent_a = a
        .course
        .master(layout_a.master.as_deref().unwrap())
        .unwrap()
        .clone();
    // Record Atlas's exact layout objects (decorations / background).
    let expected_bg = layout_a.background.clone();
    let expected_obj_count = layout_a.objects.len();

    // Also make an edited copy scenario: add a distinctive marker shape on Course A's layout.
    ok(
        &mut a,
        "object.add",
        json!({
            "slide": layout_id_a,
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF00AA" },
            "frame": { "x": 10, "y": 10, "w": 40, "h": 40 },
            "name": "CustomBadge"
        }),
    );
    let edited_layout_a = a.course.master(&layout_id_a).unwrap().clone();
    assert_eq!(edited_layout_a.objects.len(), expected_obj_count + 1);

    // Course B is a plain blank course (different theme, no Atlas pack).
    let mut b = Session::blank("Course B");
    let res = ok(
        &mut b,
        "slide.paste",
        json!({
            "slide": slide_a,
            "layouts": [parent_a, edited_layout_a]
        }),
    );
    let pasted_id = res["id"].as_str().unwrap().to_owned();
    let pasted_master = b
        .course
        .play_slide(&pasted_id)
        .unwrap()
        .master
        .clone()
        .unwrap();
    let got_layout = b.course.master(&pasted_master).unwrap();
    let has_badge = got_layout.objects.iter().any(|o| o.name == "CustomBadge");
    assert!(
        has_badge,
        "slide.paste dropped Course A's custom edit on {layout_id_a} (pasted master={pasted_master:?}, bg={:?} vs expected {:?}, objects={} vs {})",
        got_layout.background,
        expected_bg,
        got_layout.objects.len(),
        expected_obj_count + 1
    );
}

/// Copying a slide from a course using pack A (Atlas) whose `design-cover-block` has an
/// extra placeholder filled by the slide, and pasting into Course B (default theme):
/// `slide.paste` throws away the source layout and leaves a dangling `Object.place` warning.
#[test]
fn huntm110_f_slide_paste_strands_place_from_edited_builtin_design() {
    let mut a = Session::blank("Course A");
    let s1 = a.course.scenes[0].slides[0].id.clone();
    let res = ok(
        &mut a,
        "slide.set_design",
        json!({ "slides": [s1], "design": "builtin:cover-block", "leftovers": "keep" }),
    );
    let lid = res["slides"][0]["design"].as_str().unwrap().to_owned();
    let ph_id = ok(
        &mut a,
        "master.add_placeholder",
        json!({ "master": lid, "kind": "text", "frame": { "x": 40, "y": 500, "w": 300, "h": 60 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &mut a,
        "slide.fill_placeholder",
        json!({ "slide": s1, "placeholder": ph_id, "text": "Extra note" }),
    );
    // Switch design and back so the filler carries an explicit `place`.
    ok(
        &mut a,
        "slide.set_design",
        json!({ "slides": [s1], "design": "builtin:text-panel", "leftovers": "keep" }),
    );
    ok(
        &mut a,
        "slide.set_design",
        json!({ "slides": [s1], "design": lid, "leftovers": "keep" }),
    );
    let slide_a = a.course.play_slide(&s1).unwrap().clone();
    let layout_a = a.course.master(&lid).unwrap().clone();
    let parent_a = a
        .course
        .master(layout_a.master.as_deref().unwrap())
        .unwrap()
        .clone();

    let mut b = Session::blank("Course B");
    let pasted = ok(
        &mut b,
        "slide.paste",
        json!({ "slide": slide_a, "layouts": [parent_a, layout_a] }),
    );
    let pw = place_warnings(&b.course);
    assert!(
        pw.is_empty(),
        "slide.paste into Course B left dangling place warnings on {}: {pw:?}",
        pasted["id"]
    );
}

/// `slide.set_master` switching a slide from one layout to another leaves stale `Object.place`
/// values instead of clearing them (it only clears `place` when `master` is `None`).
#[test]
fn huntm110_f_slide_set_master_leaves_stale_place_warnings() {
    let mut s = Session::blank("SetMaster");
    let s1 = s.course.scenes[0].slides[0].id.clone();
    // Create a text object with id `txt_hero` on s1.
    let txt_id = ok(
        &mut s,
        "object.add",
        json!({
            "slide": s1,
            "kind": { "type": "text", "text": "Hero Title" },
            "frame": { "x": 80, "y": 80, "w": 400, "h": 80 }
        }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // Move onto builtin:cover-block so `txt_hero` gets `place: Some(<title-place-id>)`.
    ok(
        &mut s,
        "slide.set_design",
        json!({ "slides": [s1], "design": "builtin:cover-block", "leftovers": "keep" }),
    );
    assert!(
        s.course
            .play_slide(&s1)
            .unwrap()
            .object(&txt_id)
            .unwrap()
            .0
            .place
            .is_some(),
        "expected txt_hero to have a place on cover-block"
    );
    // Add a custom blank layout and switch using `slide.set_master`.
    let m1 = ok(&mut s, "master.add", json!({ "title": "Custom" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let l1 = ok(
        &mut s,
        "master.add_layout",
        json!({ "master": m1, "title": "Empty" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": [s1], "master": l1 }),
    );
    let pw = place_warnings(&s.course);
    assert!(
        pw.is_empty(),
        "slide.set_master to another layout left stale Object.place warnings: {pw:?}"
    );
}

/// `object.replace_with_picture` on a text box that fills a `Title` place keeps
/// `place: Some("...title...")`, producing a kind-mismatch warning and stranding the object.
#[test]
fn huntm110_f_replace_with_picture_keeps_text_place() {
    let mut s = Session::blank("ReplacePic");
    let s1 = s.course.scenes[0].slides[0].id.clone();
    let txt_id = ok(
        &mut s,
        "object.add",
        json!({
            "slide": s1,
            "kind": { "type": "text", "text": "Replace me" },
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
    let place_before = s
        .course
        .play_slide(&s1)
        .unwrap()
        .object(&txt_id)
        .unwrap()
        .0
        .place
        .clone();
    assert!(place_before.is_some());
    ok(
        &mut s,
        "object.replace_with_picture",
        json!({ "slide": s1, "object": txt_id, "src": "media/pic.png" }),
    );
    let place_after = s
        .course
        .play_slide(&s1)
        .unwrap()
        .object(&txt_id)
        .unwrap()
        .0
        .place
        .clone();
    // An Image cannot fill a Title place; check whether `place` was cleared or left pointing at Title.
    let pw = place_warnings(&s.course);
    assert!(
        place_after.is_none() && pw.is_empty(),
        "object.replace_with_picture turned a Title-placed text box into an Image but left place={place_after:?} (warnings={pw:?})"
    );
}

/// `object.update` changing a placed text object's kind to `shape` keeps `place` pointing
/// at a `Title`/`Text` placeholder.
#[test]
fn huntm110_f_object_update_kind_keeps_stale_place() {
    let mut s = Session::blank("UpdateKind");
    let s1 = s.course.scenes[0].slides[0].id.clone();
    let txt_id = ok(
        &mut s,
        "object.add",
        json!({
            "slide": s1,
            "kind": { "type": "text", "text": "Heading" },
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
    ok(
        &mut s,
        "object.update",
        json!({
            "slide": s1,
            "object": txt_id,
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" }
        }),
    );
    let place_after = s
        .course
        .play_slide(&s1)
        .unwrap()
        .object(&txt_id)
        .unwrap()
        .0
        .place
        .clone();
    let pw = place_warnings(&s.course);
    assert!(
        place_after.is_none() && pw.is_empty(),
        "object.update changing Text to Shape left place={place_after:?} pointing at a Title placeholder (warnings={pw:?})"
    );
}

/// `theme.apply_pack` moving a slide from the old main top-level master to the pack's main
/// master checks only `places.contains(p)` and not placeholder kind, leaving a mismatched
/// `Object.place` warning when both masters reuse a placeholder id for different kinds.
#[test]
fn huntm110_f_apply_pack_top_master_keeps_wrong_kind_place() {
    let mut s = Session::blank("TopMasterKind");
    let s1 = s.course.scenes[0].slides[0].id.clone();
    let m1 = ok(&mut s, "master.add", json!({ "title": "Old Main" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let ph_id = ok(
        &mut s,
        "master.add_placeholder",
        json!({ "master": m1, "kind": "text", "frame": { "x": 40, "y": 40, "w": 300, "h": 80 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // Put s1 on old main master, fill `ph_id` with a text box whose id != `ph_id` so it uses `place`.
    ok(
        &mut s,
        "slide.set_master",
        json!({ "slides": [s1], "master": m1 }),
    );
    let txt_id = ok(
        &mut s,
        "object.add",
        json!({
            "slide": s1,
            "kind": { "type": "text", "text": "Hello" },
            "frame": { "x": 40, "y": 40, "w": 300, "h": 80 }
        }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    s.course
        .play_slide_mut(&s1)
        .unwrap()
        .objects
        .iter_mut()
        .find(|o| o.id == txt_id)
        .unwrap()
        .place = Some(ph_id.clone());
    assert!(errors(&s.course).is_empty());
    assert!(place_warnings(&s.course).is_empty());

    // Build a valid pack whose main master has a PICTURE placeholder with the SAME id `ph_id`.
    let mut pack_session = Session::blank("PackSrc");
    let pm = ok(
        &mut pack_session,
        "master.add",
        json!({ "title": "Pack Main" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let pph = ok(
        &mut pack_session,
        "master.add_placeholder",
        json!({ "master": pm, "kind": "picture", "frame": { "x": 40, "y": 40, "w": 300, "h": 200 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    pack_session
        .course
        .masters
        .iter_mut()
        .find(|m| m.id == pm)
        .unwrap()
        .objects
        .iter_mut()
        .find(|o| o.id == pph)
        .unwrap()
        .id = ph_id;
    let pack_course = json!({
        "schema_version": pack_session.course.schema_version,
        "id": "pack-kind-test",
        "title": "Pack Kind",
        "slide_size": pack_session.course.slide_size,
        "theme": pack_session.course.theme,
        "scenes": [],
        "masters": pack_session.course.masters,
    });
    let desc = json!({
        "format_version": 1,
        "id": "pack-kind-test",
        "name": "Kind Pack"
    });
    ok(
        &mut s,
        "theme.apply_pack",
        json!({ "description": desc, "course": pack_course }),
    );
    let place_after = s
        .course
        .play_slide(&s1)
        .unwrap()
        .object(&txt_id)
        .unwrap()
        .0
        .place
        .clone();
    let pw = place_warnings(&s.course);
    assert!(
        place_after.is_none() && pw.is_empty(),
        "theme.apply_pack kept a Text object's place={place_after:?} pointing at a Picture placeholder (warnings={pw:?})"
    );
}

/// Custom theme pack whose layout has an ID matching a built-in design (`design-cover-block`)
/// skips `prefix_objects` when brought in, so its decorative object IDs can collide with
/// objects on slides that move to it (or with slide object IDs).
#[test]
fn huntm110_f_custom_pack_with_builtin_design_id_skips_prefix_objects() {
    let mut pack_s = Session::blank("CustomPack");
    let pm = ok(&mut pack_s, "master.add", json!({ "title": "Pack Master" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let pl = ok(
        &mut pack_s,
        "master.add_layout",
        json!({ "master": pm, "title": "Custom Cover" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let _ph = ok(
        &mut pack_s,
        "master.add_placeholder",
        json!({ "master": pl, "kind": "title", "frame": { "x": 60, "y": 60, "w": 600, "h": 100 } }),
    );
    // Add a decoration with common id `shape1` (wait: let's rename it explicitly to `shape-1`).
    let deco = ok(
        &mut pack_s,
        "object.add",
        json!({
            "slide": pl,
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
            "frame": { "x": 0, "y": 0, "w": 1280, "h": 100 },
            "name": "HeaderBar"
        }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    pack_s
        .course
        .masters
        .iter_mut()
        .find(|m| m.id == pl)
        .unwrap()
        .id = "design-cover-block".to_owned();

    let mut course = Session::blank("Target");
    let s1 = course.course.scenes[0].slides[0].id.clone();
    // Create an object on s1 with the exact same id `deco`!
    let obj_id = ok(
        &mut course,
        "object.add",
        json!({
            "slide": s1,
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#AABBCC" },
            "frame": { "x": 200, "y": 200, "w": 100, "h": 100 },
            "name": "MyCard"
        }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    course
        .course
        .play_slide_mut(&s1)
        .unwrap()
        .objects
        .iter_mut()
        .find(|o| o.id == obj_id)
        .unwrap()
        .id = deco.clone();
    // Apply a custom pack whose layout id is `design-cover-block`.
    let pack_course = json!({
        "schema_version": pack_s.course.schema_version,
        "id": "custom-id-pack",
        "title": "Custom ID Pack",
        "slide_size": pack_s.course.slide_size,
        "theme": pack_s.course.theme,
        "scenes": [],
        "masters": pack_s.course.masters,
    });
    let desc = json!({
        "format_version": 1,
        "id": "custom-id-pack",
        "name": "Custom ID Pack"
    });
    let report = ok(
        &mut course,
        "theme.apply_pack",
        json!({ "description": desc, "course": pack_course }),
    );
    let added_id = report["designs_added"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .find(|id| id.starts_with("design-cover-block"))
        .unwrap()
        .to_owned();
    let brought_master = course.course.master(&added_id).unwrap();
    let collides = brought_master.objects.iter().any(|o| o.id == deco);
    assert!(
        !collides,
        "custom pack layout named design-cover-block skipped prefix_objects; decoration id {deco:?} stayed unprefixed and collides with slide object ids"
    );
}

/// Long random sequence of 500 commands mixing designs, theme packs, masters, templates,
/// groups, objects, slide resize, find/replace, theme colours, text styles, layers, and
/// random undo/redo. At checkpoints and the end, the course must remain valid, save/reopen
/// equal, and publish without error.
#[test]
#[allow(clippy::cognitive_complexity)]
fn huntm110_f_fuzz_500_commands_undo_redo_save_publish() {
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            // xorshift64*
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
    let pack_keys = [
        "builtin:atlas",
        "builtin:signal",
        "builtin:orchard",
        "builtin:harbour",
        "builtin:kite",
        "builtin:ledger",
    ];
    let packs: Vec<_> = pack_keys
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

    let mut rng = Rng(0xF110_CAFE_BABE_1234);
    let mut s = Session::blank("Fuzz Course");
    let mut warnings_seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut cmd_log: Vec<String> = Vec::new();
    let mut ok_count = 0usize;
    let mut err_count = 0usize;

    for step in 0..500usize {
        let slide_ids: Vec<String> = s.course.slides().map(|sl| sl.id.clone()).collect();
        let master_ids: Vec<String> = s.course.masters.iter().map(|m| m.id.clone()).collect();
        let layout_ids: Vec<String> = s
            .course
            .masters
            .iter()
            .filter(|m| s.course.layout_parent(m).is_some())
            .map(|m| m.id.clone())
            .collect();
        let template_ids: Vec<String> = s.course.templates.iter().map(|t| t.id.clone()).collect();
        let cur_slide = slide_ids[rng.pick(slide_ids.len())].clone();
        let cur_objs: Vec<String> = s
            .course
            .play_slide(&cur_slide)
            .map(|sl| sl.objects.iter().map(|o| o.id.clone()).collect())
            .unwrap_or_default();

        let roll = rng.pick(100);
        let (cmd, params) = if roll < 10 {
            if rng.pick(2) == 0 {
                let _ = s.undo();
                cmd_log.push(format!("{step}: UNDO"));
                continue;
            } else {
                let _ = s.redo();
                cmd_log.push(format!("{step}: REDO"));
                continue;
            }
        } else if roll < 22 {
            let d = designs[rng.pick(designs.len())];
            let keep = if rng.pick(2) == 0 { "keep" } else { "refuse" };
            let target_slides = if slide_ids.len() >= 2 && rng.pick(3) == 0 {
                let other = slide_ids[rng.pick(slide_ids.len())].clone();
                vec![cur_slide.clone(), other]
            } else {
                vec![cur_slide.clone()]
            };
            (
                "slide.set_design",
                json!({ "slides": target_slides, "design": d, "leftovers": keep }),
            )
        } else if roll < 28 {
            let d = designs[rng.pick(designs.len())];
            (
                "slide.add_with_layout",
                json!({ "layout": d, "after": cur_slide }),
            )
        } else if roll < 33 {
            let p = &packs[rng.pick(packs.len())];
            let mut body = json!({
                "description": p.description,
                "course": p.course,
                "designs": rng.pick(5) != 0,
                "templates": rng.pick(4) != 0,
            });
            if !p.description.variants.is_empty() && rng.pick(2) == 0 {
                let v = &p.description.variants[rng.pick(p.description.variants.len())];
                body["variant"] = json!(v.name);
            }
            ("theme.apply_pack", body)
        } else if roll < 38 {
            let t = themes[rng.pick(themes.len())];
            ("theme.apply", json!({ "theme": t }))
        } else if roll < 44 {
            let k = rng.pick(4);
            let kind = match k {
                0 => json!({ "type": "text", "text": format!("Block {step} %score%") }),
                1 => json!({ "type": "image", "src": "media/pic.png", "alt": "Sample" }),
                2 => json!({ "type": "shape", "shape": "rectangle", "fill": "#225588" }),
                _ => json!({ "type": "video", "src": "media/clip.mp4", "alt": "Clip" }),
            };
            (
                "object.add",
                json!({
                    "slide": cur_slide,
                    "kind": kind,
                    "frame": {
                        "x": (rng.pick(400)) as f32,
                        "y": (rng.pick(300)) as f32,
                        "w": 120.0 + (rng.pick(300)) as f32,
                        "h": 60.0 + (rng.pick(180)) as f32
                    }
                }),
            )
        } else if roll < 48 && !cur_objs.is_empty() {
            let o = cur_objs[rng.pick(cur_objs.len())].clone();
            (
                "object.duplicate",
                json!({ "slide": cur_slide, "objects": [o] }),
            )
        } else if roll < 52 && !cur_objs.is_empty() {
            let o = cur_objs[rng.pick(cur_objs.len())].clone();
            ("object.delete", json!({ "slide": cur_slide, "object": o }))
        } else if roll < 56 && cur_objs.len() >= 2 {
            let o1 = cur_objs[rng.pick(cur_objs.len())].clone();
            let o2 = cur_objs[rng.pick(cur_objs.len())].clone();
            (
                "object.group",
                json!({ "slide": cur_slide, "objects": [o1, o2] }),
            )
        } else if roll < 59 && !cur_objs.is_empty() {
            let o = cur_objs[rng.pick(cur_objs.len())].clone();
            (
                "object.replace_with_picture",
                json!({ "slide": cur_slide, "object": o, "src": "media/r.png" }),
            )
        } else if roll < 63 {
            ("slide.duplicate", json!({ "slide": cur_slide }))
        } else if roll < 66 && slide_ids.len() > 1 {
            ("slide.delete", json!({ "slide": cur_slide }))
        } else if roll < 70 {
            ("slide.reset_to_master", json!({ "slide": cur_slide }))
        } else if roll < 74 && !layout_ids.is_empty() {
            let l = if rng.pick(4) == 0 {
                Json::Null
            } else {
                json!(layout_ids[rng.pick(layout_ids.len())])
            };
            (
                "slide.set_master",
                json!({ "slides": [cur_slide], "master": l }),
            )
        } else if roll < 78 {
            (
                "template.save",
                json!({ "slide": cur_slide, "title": format!("Tpl {step}") }),
            )
        } else if roll < 81 && !template_ids.is_empty() {
            let t = template_ids[rng.pick(template_ids.len())].clone();
            ("template.add_slide", json!({ "template": t }))
        } else if roll < 84 && !master_ids.is_empty() {
            let m = master_ids[rng.pick(master_ids.len())].clone();
            match rng.pick(4) {
                0 => ("master.delete", json!({ "master": m })),
                1 => ("master.delete_unused", json!({})),
                2 => ("master.duplicate_layout", json!({ "layout": m })),
                _ => {
                    let kind = ["title", "text", "picture", "content"][rng.pick(4)];
                    (
                        "master.add_placeholder",
                        json!({
                            "master": m,
                            "kind": kind,
                            "frame": { "x": 40, "y": 40, "w": 300, "h": 120 }
                        }),
                    )
                }
            }
        } else if roll < 88 {
            let (w, h) = sizes[rng.pick(sizes.len())];
            let mode = modes[rng.pick(modes.len())];
            (
                "course.set_slide_size",
                json!({ "w": w, "h": h, "mode": mode }),
            )
        } else if roll < 92 {
            (
                "course.replace",
                json!({ "query": "Block", "replacement": "Item" }),
            )
        } else if roll < 95 {
            (
                "layer.add",
                json!({ "slide": cur_slide, "title": format!("Layer {step}") }),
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

        cmd_log.push(format!("{step}: {cmd}"));
        match s.execute(cmd, &params) {
            Ok(_) => ok_count += 1,
            Err(_) => err_count += 1,
        }

        let errs = errors(&s.course);
        assert!(
            errs.is_empty(),
            "step {step} ({cmd}) left invalid course (ok={ok_count}, err={err_count}): {errs:?}\nlast 10: {:?}",
            &cmd_log[cmd_log.len().saturating_sub(10)..]
        );
        for w in place_warnings(&s.course) {
            warnings_seen.insert(format!("{cmd} => {w}"));
        }

        if step % 100 == 99 || step == 499 {
            let saved = s.course.to_json_compact().expect("serialize");
            let reopened = Course::from_json(&saved).expect("deserialize");
            assert_eq!(
                s.course, reopened,
                "save/reopen mismatch at step {step} ({cmd})"
            );
        }
    }

    // Drain undo completely and redo back, verifying validity throughout.
    let mut undos = 0;
    while s.undo().is_ok() {
        undos += 1;
        let errs = errors(&s.course);
        assert!(
            errs.is_empty(),
            "undo #{undos} left invalid course: {errs:?}"
        );
        if undos > 600 {
            panic!("undo loop did not terminate");
        }
    }
    let mut redos = 0;
    while s.redo().is_ok() {
        redos += 1;
        let errs = errors(&s.course);
        assert!(
            errs.is_empty(),
            "redo #{redos} left invalid course: {errs:?}"
        );
        if redos > 600 {
            panic!("redo loop did not terminate");
        }
    }

    // Verify it still saves and opens equal.
    let saved = s.course.to_json_compact().expect("final serialize");
    let reopened = Course::from_json(&saved).expect("final deserialize");
    assert_eq!(s.course, reopened, "final save/reopen mismatch");

    if !warnings_seen.is_empty() {
        let sample: Vec<_> = warnings_seen.into_iter().take(20).collect();
        panic!(
            "500-command fuzz (ok={ok_count}, err={err_count}, undos={undos}, redos={redos}) produced {} distinct place warnings:\n{}",
            sample.len(),
            sample.join("\n")
        );
    }
}
