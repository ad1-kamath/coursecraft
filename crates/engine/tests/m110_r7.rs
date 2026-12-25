//! M110 Part B review (R7) tests: pack_build media renaming, contrast, pack_fonts,
//! slide.paste, built-in packs round-trip, and places.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use coursecraft_course::{
    Color, Course, FontFace, FontStyle, ObjectKind, PACK_FORMAT_VERSION, PackDescription, Severity,
    Theme,
};
use coursecraft_engine::{
    LeftOut, PackChoice, Session, build_theme_pack, builtin_theme_pack, builtin_theme_pack_list,
    prepare_pack_media,
};
use coursecraft_format::{
    check_theme_pack, is_safe_pack_media_name, pack_media_key, read_theme_pack, write_theme_pack,
};
use serde_json::{Value, json};

const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

fn run(s: &mut Session, id: &str, params: Value) -> Value {
    s.execute(id, &params)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn choice_all(course: &Course, name: &str) -> PackChoice {
    PackChoice {
        description: PackDescription {
            format_version: PACK_FORMAT_VERSION,
            id: "pack-r7-test".to_owned(),
            name: name.to_owned(),
            author: "Tester".to_owned(),
            description: String::new(),
            licence: "CC0".to_owned(),
            credits: Vec::new(),
            variants: Vec::new(),
            made_with: "0.20.0".to_owned(),
        },
        masters: course.masters.iter().map(|m| m.id.clone()).collect(),
        templates: course.templates.iter().map(|t| t.id.clone()).collect(),
    }
}

#[test]
fn m110_r7_pack_build_renames_unsafe_and_colliding_media_and_keeps_unsafe_svg_out() {
    let mut s = Session::new_course("Media Names");
    let master_id = s.course.masters[0].id.clone();

    // Decomposed accent (macOS NFD), hidden bidi/zero-width char, ASCII & Unicode case twins,
    // a file that is also a folder, a font in a decomposed folder with OFL.txt, and an unsafe SVG.
    let decomposed_img = "cafe\u{0301}.png";
    let hidden_audio = "voice\u{200b}.mp3";
    let hidden_transcript = "voice\u{200b}.mp3.transcript.json";
    let twin_a = "Logo.png";
    let twin_b = "logo.png";
    let unicode_twin_a = "stra\u{00df}e.png";
    let unicode_twin_b = "STRASSE.png";
    let file_as_folder = "hero";
    let file_in_folder = "hero/bg.png";
    let font_src = "fonts/Cafe\u{0301}/Regular.ttf";
    let font_ofl = "fonts/Cafe\u{0301}/OFL.txt";
    let bad_svg_name = "bad.svg";

    for (id, kind) in [
        (
            "m-nfd",
            json!({ "type": "image", "src": decomposed_img, "alt": "NFD" }),
        ),
        ("m-aud", json!({ "type": "audio", "src": hidden_audio })),
        (
            "m-tw1",
            json!({ "type": "image", "src": twin_a, "alt": "Twin A" }),
        ),
        (
            "m-tw2",
            json!({ "type": "image", "src": twin_b, "alt": "Twin B" }),
        ),
        (
            "m-ut1",
            json!({ "type": "image", "src": unicode_twin_a, "alt": "UT A" }),
        ),
        (
            "m-ut2",
            json!({ "type": "image", "src": unicode_twin_b, "alt": "UT B" }),
        ),
        (
            "m-f1",
            json!({ "type": "image", "src": file_as_folder, "alt": "Bare" }),
        ),
        (
            "m-f2",
            json!({ "type": "image", "src": file_in_folder, "alt": "Nested" }),
        ),
        (
            "m-svg",
            json!({ "type": "image", "src": bad_svg_name, "alt": "Bad SVG" }),
        ),
    ] {
        run(
            &mut s,
            "object.add",
            json!({
                "slide": &master_id,
                "id": id,
                "kind": kind,
                "frame": { "x": 10, "y": 10, "w": 60, "h": 40 }
            }),
        );
    }
    s.course.theme.font = "CafeFont".to_owned();
    s.course.fonts.push(FontFace {
        family: "CafeFont".to_owned(),
        style: FontStyle::Regular,
        weight: Some(400),
        src: font_src.to_owned(),
        fallback: false,
    });

    let before = s.course.clone();
    let bad_svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;
    let media: Vec<(&str, &[u8])> = vec![
        (decomposed_img, b"img-nfd"),
        (hidden_audio, b"mp3-bytes"),
        (hidden_transcript, br#"{"schema_version":1,"cues":[]}"#),
        (twin_a, b"twin-a-bytes"),
        (twin_b, b"twin-b-bytes"),
        (unicode_twin_a, b"utwin-a"),
        (unicode_twin_b, b"utwin-b"),
        (file_as_folder, b"bare-hero"),
        (file_in_folder, b"nested-hero"),
        (font_src, b"ttf-bytes"),
        (font_ofl, b"OFL licence text"),
        (bad_svg_name, bad_svg.as_slice()),
        ("unused.png", TINY_PNG),
    ];

    let built = build_theme_pack(&s.course, media, &choice_all(&s.course, "Renamed Pack"))
        .expect("build_theme_pack must succeed");

    // Source course is never mutated.
    assert_eq!(s.course, before);

    // Unsafe SVG was left out and listed; none of the renamed files were reported missing or unsafe.
    assert!(
        built
            .left_out
            .iter()
            .any(|l| matches!(l, LeftOut::UnsafeMedia(_))),
        "unsafe SVG must be listed: {:?}",
        built.left_out
    );
    assert!(
        !built
            .left_out
            .iter()
            .any(|l| matches!(l, LeftOut::MissingMedia(_) | LeftOut::MissingFont(_))),
        "renamed media/fonts must not be left out: {:?}",
        built.left_out
    );

    // Every file in the pack has a safe, unique case-folded name and passes the strict pack checker.
    let mut keys = BTreeSet::new();
    for (name, _) in &built.pack.media {
        assert!(
            is_safe_pack_media_name(name),
            "unsafe pack media name: {name:?}"
        );
        assert!(
            keys.insert(pack_media_key(name)),
            "duplicate pack media key for {name:?}"
        );
    }

    let issues = check_theme_pack(&built.pack);
    let bad: Vec<_> = issues
        .iter()
        .filter(|i| i.severity == Severity::Error || i.path.starts_with("/media"))
        .collect();
    assert!(
        bad.is_empty(),
        "pack must have zero errors and zero media warnings: {issues:?}"
    );

    let zip_bytes = write_theme_pack(&built.pack).expect("write_theme_pack");
    let back = read_theme_pack(&zip_bytes).expect("read_theme_pack");
    let rt_bad: Vec<_> = check_theme_pack(&back)
        .into_iter()
        .filter(|i| i.severity == Severity::Error || i.path.starts_with("/media"))
        .collect();
    assert!(
        rt_bad.is_empty(),
        "roundtrip pack errors/media issues: {rt_bad:?}"
    );

    // All 8 safe objects + font + transcript sidecar + OFL.txt survived with their exact bytes.
    let by_bytes: BTreeMap<&[u8], &str> = back
        .media
        .iter()
        .map(|(n, b)| (b.as_slice(), n.as_str()))
        .collect();
    for expected in [
        &b"img-nfd"[..],
        b"mp3-bytes",
        br#"{"schema_version":1,"cues":[]}"#,
        b"twin-a-bytes",
        b"twin-b-bytes",
        b"utwin-a",
        b"utwin-b",
        b"bare-hero",
        b"nested-hero",
        b"ttf-bytes",
        b"OFL licence text",
    ] {
        assert!(
            by_bytes.contains_key(expected),
            "expected media payload missing after roundtrip: {:?}",
            String::from_utf8_lossy(expected)
        );
    }
    assert!(!back.media.iter().any(|(n, _)| n == bad_svg_name));
}

#[test]
fn m110_r7_all_builtin_packs_write_read_and_check_cleanly() {
    for info in builtin_theme_pack_list() {
        let pack = builtin_theme_pack(info.key).unwrap_or_else(|| panic!("missing {}", info.key));
        let issues: Vec<_> = check_theme_pack(&pack)
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .collect();
        assert!(
            issues.is_empty(),
            "built-in pack {} had check errors: {issues:?}",
            info.key
        );
        let bytes = write_theme_pack(&pack)
            .unwrap_or_else(|e| panic!("write_theme_pack failed for {}: {e}", info.key));
        let back = read_theme_pack(&bytes)
            .unwrap_or_else(|e| panic!("read_theme_pack failed for {}: {e}", info.key));
        let rt_errors: Vec<_> = check_theme_pack(&back)
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .collect();
        assert!(
            rt_errors.is_empty(),
            "roundtrip errors for {}: {rt_errors:?}",
            info.key
        );
    }
}

#[test]
fn m110_r7_contrast_plain_course_idempotent_keeps_readable_author_color_and_2000_slides_fast() {
    // 1. Plain course without designs: author's readable colour stays, unreadable link is fixed,
    // and applying the same theme twice changes nothing the second time.
    let mut s = Session::blank("Plain");
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "author_ok",
            "kind": {
                "type": "text",
                "text": "Author readable",
                "style": { "color": "#2E7D32", "size": 24 }
            },
            "frame": { "x": 40, "y": 40, "w": 400, "h": 60 }
        }),
    );
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "link_box",
            "kind": {
                "type": "text",
                "text": "Visit",
                "fill": "#0055AA",
                "style": { "color": "#FFFFFF", "size": 20 },
                "runs": [{ "text": "Visit", "link": { "type": "url", "url": "https://example.com" } }]
            },
            "frame": { "x": 40, "y": 140, "w": 400, "h": 60 }
        }),
    );

    let theme_params = json!({
        "background": "#FFFFFF",
        "background_2": "#F2F4F8",
        "text": "#111827",
        "accent": "#0055AA"
    });
    let first = run(&mut s, "theme.apply", theme_params.clone());
    assert!(
        first["contrast_fixes"].as_u64().unwrap_or(0) >= 1,
        "expected contrast fix for unreadable link: {first}"
    );

    // Author's readable green (#2E7D32 on #FFFFFF is 5.13:1) must NOT change.
    let author_obj = s
        .course
        .play_slide("slide1")
        .unwrap()
        .object("author_ok")
        .unwrap()
        .0;
    let ObjectKind::Text { style, .. } = &author_obj.kind else {
        panic!("expected text");
    };
    assert_eq!(style.color.0, "#2E7D32");

    // Uncoloured link on #0055AA accent box took box's white colour.
    let link_obj = s
        .course
        .play_slide("slide1")
        .unwrap()
        .object("link_box")
        .unwrap()
        .0;
    let ObjectKind::Text { runs, .. } = &link_obj.kind else {
        panic!("expected text");
    };
    assert_eq!(
        runs[0].color.as_ref().map(|c| c.0.as_str()),
        Some("#FFFFFF")
    );

    // Applying the same theme a second time changes nothing.
    let json_after_first = s.course.to_json().expect("json");
    let second = run(&mut s, "theme.apply", theme_params);
    assert_eq!(second["changed"], json!(0));
    assert_eq!(second["contrast_fixes"], json!(0));
    assert_eq!(s.course.to_json().expect("json"), json_after_first);

    // 2. Speed check on 2,000 slides.
    let mut big = Session::blank("Big").course;
    let template_slide = big.scenes[0].slides[0].clone();
    big.scenes[0].slides.reserve(2000);
    for i in 2..=2000 {
        let mut sl = template_slide.clone();
        sl.id = format!("slide{i}");
        sl.title = format!("Slide {i}");
        sl.objects.push(
            serde_json::from_value(json!({
                "id": format!("t{i}"),
                "kind": { "type": "text", "text": "Hello", "style": { "color": "#111111", "size": 24 } },
                "frame": { "x": 40, "y": 40, "w": 400, "h": 60 }
            }))
            .expect("obj"),
        );
        big.scenes[0].slides.push(sl);
    }
    let dark = Theme {
        background: Color("#10141C".to_owned()),
        background_2: Some(Color("#1A2230".to_owned())),
        text: Color("#F5F7FA".to_owned()),
        accent: Color("#60A5FA".to_owned()),
        ..Theme::default()
    };
    let start = Instant::now();
    let (rethemed, report) = coursecraft_course::apply_theme(&big, &dark).expect("apply_theme");
    let elapsed = start.elapsed();
    assert_eq!(rethemed.scenes[0].slides.len(), 2000);
    assert!(
        report.contrast_fixes >= 1999,
        "expected contrast fixes across 2,000 slides: {report:?}"
    );
    assert!(
        elapsed.as_secs() < 15,
        "theme.apply on 2,000 slides took too long: {elapsed:?}"
    );
}

#[test]
fn m110_r7_pack_fonts_undo_redo_remove_replace_paste_roundtrip_and_templates() {
    let atlas = builtin_theme_pack("builtin:atlas").unwrap();
    let harbour = builtin_theme_pack("builtin:harbour").unwrap();

    // 1. Undo / redo & save / open roundtrip.
    let mut s = Session::new_course("Pack Fonts");
    run(
        &mut s,
        "theme.apply_pack",
        json!({ "description": atlas.description, "course": atlas.course }),
    );
    let atlas_fonts = s.course.fonts.clone();
    let atlas_pack_fonts = s.course.editor.pack_fonts.clone();
    assert!(!atlas_pack_fonts.is_empty());

    // Save + open via JSON and .ccraft keeps pack_fonts.
    let saved_json = s.course.to_json().expect("json");
    let reopened = Course::from_json(&saved_json).expect("reopen");
    assert_eq!(reopened.editor.pack_fonts, atlas_pack_fonts);

    let media_owned: Vec<(String, Vec<u8>)> = atlas.media.clone();
    let ccraft = coursecraft_format::save_project(&s.course, &media_owned).expect("save ccraft");
    let opened_proj = coursecraft_format::open_project(&ccraft).expect("open ccraft");
    assert_eq!(opened_proj.course.editor.pack_fonts, atlas_pack_fonts);

    // Undo and redo restore fonts and pack_fonts.
    s.undo().expect("undo");
    assert!(s.course.fonts.is_empty());
    assert!(s.course.editor.pack_fonts.is_empty());
    s.redo().expect("redo");
    assert_eq!(s.course.fonts, atlas_fonts);
    assert_eq!(s.course.editor.pack_fonts, atlas_pack_fonts);

    // 2. Author replaces a pack font at the SAME src path: switching packs must NOT delete it.
    let replaced_src = s.course.fonts[0].src.clone();
    let replaced_family = s.course.fonts[0].family.clone();
    run(
        &mut s,
        "course.remove_font",
        json!({ "src": &replaced_src }),
    );
    assert!(!s.course.editor.pack_fonts.contains(&replaced_src));
    run(
        &mut s,
        "course.add_font",
        json!({
            "family": "AuthorOwn",
            "style": "regular",
            "src": &replaced_src
        }),
    );
    assert!(!s.course.editor.pack_fonts.contains(&replaced_src));

    // Also test author adding a second face at an existing pack_font src without removing first.
    let second_pack_src = s
        .course
        .editor
        .pack_fonts
        .iter()
        .next()
        .cloned()
        .expect("another pack font");
    run(
        &mut s,
        "course.add_font",
        json!({
            "family": "AuthorSharedPath",
            "style": "italic",
            "src": &second_pack_src
        }),
    );
    assert!(!s.course.editor.pack_fonts.contains(&second_pack_src));

    // 3. A template using a pack font family keeps that family when switching packs.
    let kept_family = atlas.course.theme.font.clone();
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "tpl-custom",
            "kind": {
                "type": "text",
                "text": "Template text",
                "style": { "font": "CustomTplFont", "size": 20 }
            },
            "frame": { "x": 20, "y": 20, "w": 200, "h": 40 }
        }),
    );
    run(
        &mut s,
        "template.save",
        json!({ "slide": "slide1", "title": "Tpl" }),
    );
    run(
        &mut s,
        "object.delete",
        json!({ "slide": "slide1", "object": "tpl-custom" }),
    );
    // Simulate a pack font matching "CustomTplFont" (marked in pack_fonts).
    s.course.fonts.push(FontFace {
        family: "CustomTplFont".to_owned(),
        style: FontStyle::Regular,
        weight: Some(400),
        src: "fonts/custom-tpl/regular.ttf".to_owned(),
        fallback: false,
    });
    s.course
        .editor
        .pack_fonts
        .insert("fonts/custom-tpl/regular.ttf".to_owned());

    // Switch to Harbour: AuthorOwn, AuthorSharedPath, and template-used CustomTplFont all stay!
    run(
        &mut s,
        "theme.apply_pack",
        json!({ "description": harbour.description, "course": harbour.course }),
    );
    assert!(s.course.has_font_family("AuthorOwn"));
    assert!(s.course.has_font_family("AuthorSharedPath"));
    assert!(s.course.has_font_family("CustomTplFont"));
    let _ = (replaced_family, kept_family);

    // 4. Author font deduplicated by prepare_pack_media onto the same bytes/src must never be
    // marked in pack_fonts or deleted on a subsequent pack switch.
    let mut s2 = Session::new_course("Dedup Author Font");
    let harbour_font_bytes = harbour
        .media
        .iter()
        .find(|(n, _)| n.ends_with(".ttf"))
        .expect("harbour ttf");
    run(
        &mut s2,
        "course.add_font",
        json!({
            "family": "MyPersonalFont",
            "style": "regular",
            "src": "fonts/my-personal/regular.ttf"
        }),
    );
    let mut pack_course = harbour.course.clone();
    let _added = prepare_pack_media(
        [(
            "fonts/my-personal/regular.ttf",
            harbour_font_bytes.1.as_slice(),
        )],
        &mut pack_course,
        harbour.media.clone(),
    )
    .expect("prepare_pack_media");
    run(
        &mut s2,
        "theme.apply_pack",
        json!({ "description": harbour.description, "course": pack_course }),
    );
    assert!(
        !s2.course
            .editor
            .pack_fonts
            .contains("fonts/my-personal/regular.ttf"),
        "author's own font path must never be added to pack_fonts"
    );
    run(
        &mut s2,
        "theme.apply_pack",
        json!({ "description": atlas.description, "course": atlas.course }),
    );
    assert!(
        s2.course.has_font_family("MyPersonalFont"),
        "switching packs must never delete the author's own font even after byte deduplication"
    );
}

#[test]
fn m110_r7_slide_paste_ten_slides_edited_and_pack_designs_no_pile_100_limit_and_places() {
    let atlas = builtin_theme_pack("builtin:atlas").unwrap();
    let harbour = builtin_theme_pack("builtin:harbour").unwrap();

    // Source course with Atlas pack and slide on cover-block.
    let mut src = Session::new_course("Atlas Src");
    run(
        &mut src,
        "theme.apply_pack",
        json!({ "description": atlas.description, "course": atlas.course }),
    );
    run(
        &mut src,
        "slide.set_design",
        json!({ "slides": ["slide1"], "design": "builtin:cover-block", "leftovers": "keep" }),
    );
    let src_slide = src.course.play_slide("slide1").unwrap().clone();
    let src_layouts: Vec<_> = src
        .course
        .master_chain(src_slide.master.as_deref().unwrap())
        .into_iter()
        .cloned()
        .collect();

    // Target course with Harbour pack: paste the Atlas slide 10 times.
    let mut dst = Session::new_course("Harbour Dst");
    run(
        &mut dst,
        "theme.apply_pack",
        json!({ "description": harbour.description, "course": harbour.course }),
    );
    let masters_before = dst.course.masters.len();
    run(
        &mut dst,
        "slide.paste",
        json!({ "slide": src_slide, "layouts": src_layouts }),
    );
    let masters_after_first = dst.course.masters.len();
    assert!(
        masters_after_first > masters_before && masters_after_first <= masters_before + 2,
        "first paste should add at most parent + layout (before={masters_before}, after={masters_after_first})"
    );
    for _ in 0..9 {
        run(
            &mut dst,
            "slide.paste",
            json!({ "slide": src_slide, "layouts": src_layouts }),
        );
    }
    // Zero additional layouts across the remaining 9 pastes!
    assert_eq!(
        dst.course.masters.len(),
        masters_after_first,
        "pasting 10 pack-design slides must not create a pile of layouts"
    );

    // Edit a built-in design on src, add a custom placeholder, paste 10 times into dst.
    let design_id = src_slide.master.clone().unwrap();
    run(
        &mut src,
        "master.add_placeholder",
        json!({
            "master": &design_id,
            "kind": "text",
            "id": "custom_note",
            "frame": { "x": 80, "y": 600, "w": 400, "h": 60 }
        }),
    );
    run(
        &mut src,
        "slide.fill_placeholder",
        json!({ "slide": "slide1", "placeholder": "custom_note" }),
    );
    let edited_slide = src.course.play_slide("slide1").unwrap().clone();
    let edited_layouts: Vec<_> = src
        .course
        .master_chain(edited_slide.master.as_deref().unwrap())
        .into_iter()
        .cloned()
        .collect();
    let masters_before_edited = dst.course.masters.len();
    let mut last_pasted = String::new();
    for _ in 0..10 {
        let res = run(
            &mut dst,
            "slide.paste",
            json!({ "slide": edited_slide, "layouts": edited_layouts }),
        );
        last_pasted = res["id"].as_str().unwrap().to_owned();
    }
    // Only 1 additional layout (reuses existing Atlas parent master!).
    assert_eq!(dst.course.masters.len(), masters_before_edited + 1);
    assert!(
        dst.course
            .validate()
            .into_iter()
            .all(|i| !i.path.ends_with("/place")),
        "pasted edited-design slide must have zero place warnings"
    );
    let pasted = dst.course.play_slide(&last_pasted).unwrap();
    assert!(
        pasted
            .objects
            .iter()
            .any(|o| o.place.as_deref() == Some("custom_note") || o.id == "custom_note")
    );

    // Pasting WITHOUT `layouts` onto a course whose layout lacks `custom_note` clears the stale
    // place rather than leaving a validation warning.
    let mut bare_dst = Session::new_course("Bare Dst");
    let res = run(
        &mut bare_dst,
        "slide.paste",
        json!({ "slide": edited_slide }),
    );
    let bare_pasted = res["id"].as_str().unwrap();
    let place_warnings: Vec<_> = bare_dst
        .course
        .validate()
        .into_iter()
        .filter(|i| i.path.ends_with("/place"))
        .collect();
    assert!(
        place_warnings.is_empty(),
        "pasting without layouts must clear unknown places: {place_warnings:?} (slide {bare_pasted})"
    );

    // At the 100-layout limit (MAX_PACK_MASTERS), pasting an already-present layout adds nothing
    // and keeps the course within the 100-layout pack limit.
    let top_id = dst
        .course
        .masters
        .iter()
        .find(|m| m.master.is_none())
        .unwrap()
        .id
        .clone();
    while dst.course.masters.len() < coursecraft_course::MAX_PACK_MASTERS {
        let title = format!("Extra {}", dst.course.masters.len());
        run(
            &mut dst,
            "master.add_layout",
            json!({
                "master": &top_id,
                "title": title
            }),
        );
    }
    assert_eq!(
        dst.course.masters.len(),
        coursecraft_course::MAX_PACK_MASTERS
    );
    run(
        &mut dst,
        "slide.paste",
        json!({ "slide": edited_slide, "layouts": edited_layouts }),
    );
    assert_eq!(
        dst.course.masters.len(),
        coursecraft_course::MAX_PACK_MASTERS,
        "re-pasting at the 100-layout limit must reuse the existing layout"
    );
}

#[test]
fn m110_r7_places_clear_incompatible_and_set_master_never_lose_valid_place() {
    let mut s = Session::new_course("Places");
    let master_id = s.course.masters[0].id.clone();

    // Two layouts sharing `title` (Title) and `body` (Content), plus `pic` (Picture) on layout A.
    let la = run(
        &mut s,
        "master.add_layout",
        json!({ "master": &master_id, "title": "Layout A" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let lb = run(
        &mut s,
        "master.add_layout",
        json!({ "master": &master_id, "title": "Layout B" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for (layout, add_pic) in [(&la, true), (&lb, false)] {
        run(
            &mut s,
            "master.add_placeholder",
            json!({ "master": layout, "kind": "title", "id": "ph_title", "frame": { "x": 40, "y": 20, "w": 600, "h": 80 } }),
        );
        run(
            &mut s,
            "master.add_placeholder",
            json!({ "master": layout, "kind": "content", "id": "ph_body", "frame": { "x": 40, "y": 120, "w": 600, "h": 300 } }),
        );
        if add_pic {
            run(
                &mut s,
                "master.add_placeholder",
                json!({ "master": layout, "kind": "picture", "id": "ph_pic", "frame": { "x": 700, "y": 120, "w": 400, "h": 300 } }),
            );
        }
    }

    run(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": &la }),
    );
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "t_obj",
            "kind": { "type": "text", "text": "Heading" },
            "frame": { "x": 40, "y": 20, "w": 600, "h": 80 }
        }),
    );
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "b_obj",
            "kind": { "type": "text", "text": "Body" },
            "frame": { "x": 40, "y": 120, "w": 600, "h": 300 }
        }),
    );
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "p_obj",
            "kind": { "type": "image", "src": "a.png", "alt": "A" },
            "frame": { "x": 700, "y": 120, "w": 400, "h": 300 }
        }),
    );
    for (oid, place) in [
        ("t_obj", "ph_title"),
        ("b_obj", "ph_body"),
        ("p_obj", "ph_pic"),
    ] {
        s.course
            .play_slide_mut("slide1")
            .unwrap()
            .objects
            .iter_mut()
            .find(|o| o.id == oid)
            .unwrap()
            .place = Some(place.to_owned());
    }

    // 1. Replacing a Content-place text box with a picture keeps its valid `ph_body` place!
    run(
        &mut s,
        "object.replace_with_picture",
        json!({ "slide": "slide1", "object": "b_obj", "src": "b.png", "alt": "B" }),
    );
    assert_eq!(
        s.course
            .play_slide("slide1")
            .unwrap()
            .object("b_obj")
            .unwrap()
            .0
            .place
            .as_deref(),
        Some("ph_body"),
        "Content placeholder accepts Image, so replace_with_picture must keep its place"
    );

    // 2. Updating a Picture-place image's src keeps its valid `ph_pic` place!
    run(
        &mut s,
        "object.update",
        json!({
            "slide": "slide1",
            "object": "p_obj",
            "kind": { "type": "image", "src": "p2.png", "alt": "P2" }
        }),
    );
    assert_eq!(
        s.course
            .play_slide("slide1")
            .unwrap()
            .object("p_obj")
            .unwrap()
            .0
            .place
            .as_deref(),
        Some("ph_pic")
    );

    // 3. Updating a Title-place text box's text keeps `ph_title` even when hide_master_graphics is true!
    run(
        &mut s,
        "slide.update",
        json!({ "slide": "slide1", "hide_master_graphics": true }),
    );
    run(
        &mut s,
        "object.update",
        json!({
            "slide": "slide1",
            "object": "t_obj",
            "kind": { "type": "text", "text": "Updated Heading" }
        }),
    );
    assert_eq!(
        s.course
            .play_slide("slide1")
            .unwrap()
            .object("t_obj")
            .unwrap()
            .0
            .place
            .as_deref(),
        Some("ph_title")
    );

    // 4. slide.set_master to Layout B keeps valid `ph_title` and `ph_body`, clears missing `ph_pic`.
    run(
        &mut s,
        "slide.set_master",
        json!({ "slides": ["slide1"], "master": &lb }),
    );
    let slide = s.course.play_slide("slide1").unwrap();
    assert_eq!(
        slide.object("t_obj").unwrap().0.place.as_deref(),
        Some("ph_title")
    );
    assert_eq!(
        slide.object("b_obj").unwrap().0.place.as_deref(),
        Some("ph_body")
    );
    assert_eq!(slide.object("p_obj").unwrap().0.place, None);
}

#[test]
fn m110_r7_set_design_keeps_free_hand_colors_and_partial_runs_while_fixing_theme_colors() {
    let mut s = Session::new_course("Hand Colors");
    let theme_text = s.course.theme.text.0.clone();
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "head",
            "kind": {
                "type": "text",
                "text": "Working safely",
                "runs": [
                    { "text": "Working " },
                    { "text": "safely", "color": "#112233" }
                ]
            },
            "frame": { "x": 40, "y": 40, "w": 600, "h": 80 }
        }),
    );
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "free_hand",
            "kind": { "type": "text", "text": "Custom", "style": { "color": "#123456" } },
            "frame": { "x": 100, "y": 540, "w": 300, "h": 60 }
        }),
    );
    run(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "free_theme",
            "kind": { "type": "text", "text": "Theme", "style": { "color": theme_text } },
            "frame": { "x": 100, "y": 460, "w": 300, "h": 60 }
        }),
    );
    for id in ["free_hand", "free_theme"] {
        run(
            &mut s,
            "object.update",
            json!({ "slide": "slide1", "object": id, "locked": true }),
        );
    }
    run(
        &mut s,
        "slide.set_design",
        json!({ "slides": ["slide1"], "design": "builtin:section-fill", "leftovers": "keep" }),
    );
    let slide = s.course.play_slide("slide1").unwrap();
    let ObjectKind::Text { style: hand, .. } = &slide.object("free_hand").unwrap().0.kind else {
        panic!("expected text");
    };
    let ObjectKind::Text { style: themed, .. } = &slide.object("free_theme").unwrap().0.kind else {
        panic!("expected text");
    };
    let ObjectKind::Text { runs, .. } = &slide.object("head").unwrap().0.kind else {
        panic!("expected text");
    };
    assert_eq!(hand.color.0, "#123456");
    assert_eq!(themed.color.0, s.course.theme.background.0);
    assert_eq!(
        runs.get(1)
            .and_then(|r| r.color.as_ref())
            .map(|c| c.0.as_str()),
        Some("#112233")
    );
}
