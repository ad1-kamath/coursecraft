//! M110 s10: slide designs and theme packs from the command line.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use coursecraft_course::{Course, ObjectKind, Severity};
use serde_json::{Value, json};

use crate::themes::{ApplyPack, run_apply_pack, run_designs, run_packs, run_save_pack};
use crate::{load_project_any, main_with_args, write_course_output};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("m110-s10-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

fn cli(args: &[&str]) -> ExitCode {
    main_with_args(
        std::iter::once("coursecraft-cli")
            .chain(args.iter().copied())
            .map(std::ffi::OsString::from),
    )
}

fn text(path: &Path) -> &str {
    path.to_str().expect("utf8 path")
}

/// A wide picture, 40 by 10 pixels.
fn wide_png() -> Vec<u8> {
    let rgba = vec![200_u8; 40 * 10 * 4];
    coursecraft_media::encode_png_rgba(40, 10, &rgba).expect("png")
}

/// A course with a title and body text on one slide and a picture on another.
fn course(dir: &Path, name: &str) -> PathBuf {
    let mut session = coursecraft_engine::Session::new_course("Tidy benches");
    for (command, params) in [
        (
            "object.add",
            json!({"id": "head", "slide": "slide1",
                "kind": {"type": "text", "text": "Tidy benches"},
                "frame": {"x": 80, "y": 60, "w": 800, "h": 90}}),
        ),
        (
            "object.add",
            json!({"id": "body", "slide": "slide1",
                "kind": {"type": "text", "text": "Put tools away."},
                "frame": {"x": 80, "y": 200, "w": 800, "h": 200}}),
        ),
        ("slide.add", json!({"id": "pics", "title": "Picture"})),
        (
            "object.add",
            json!({"id": "photo", "slide": "pics",
                "kind": {"type": "image", "src": "wide.png", "alt": "A bench"},
                "frame": {"x": 100, "y": 100, "w": 400, "h": 100}}),
        ),
    ] {
        session.execute(command, &params).expect(command);
    }
    let out = dir.join(name);
    write_course_output(
        &out,
        &session.course,
        &[("wide.png".to_owned(), wide_png())],
    )
    .expect("write");
    out
}

fn open(path: &Path) -> (Course, Vec<(String, Vec<u8>)>) {
    let loaded = load_project_any(path).expect("open");
    (loaded.course, loaded.media)
}

fn assert_valid(course: &Course) {
    let errors: Vec<_> = course
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
}

/// Every font the course declares is among its media.
fn assert_fonts_present(path: &Path) {
    let (course, media) = open(path);
    assert!(!course.fonts.is_empty(), "no fonts brought");
    for face in &course.fonts {
        assert!(
            media
                .iter()
                .any(|(name, b)| *name == face.src && !b.is_empty()),
            "{} is missing",
            face.src
        );
    }
}

fn apply(course: &Path, pack: &str, out: Option<PathBuf>) -> ApplyPack {
    ApplyPack {
        course: course.to_path_buf(),
        pack: pack.to_owned(),
        variant: None,
        colors_only: false,
        no_templates: false,
        preview: out.is_none(),
        json: true,
        out,
    }
}

fn report(args: &ApplyPack) -> Value {
    let mut out = Vec::new();
    assert_eq!(
        run_apply_pack(args, &mut out).expect("apply-pack"),
        std::process::ExitCode::SUCCESS
    );
    serde_json::from_slice(&out).expect("json")
}

#[test]
fn m110_s10_designs_lists_what_fits_and_why_not() {
    let dir = scratch("designs");
    let path = course(&dir, "c.ccraft");
    let mut out = Vec::new();
    assert_eq!(
        run_designs(&path, &["pics".to_owned()], true, &mut out).expect("designs"),
        std::process::ExitCode::SUCCESS
    );
    let found: Value = serde_json::from_slice(&out).expect("json");
    assert_eq!(found["slides"].as_array().map(Vec::len), Some(1), "{found}");
    let slide = &found["slides"][0];
    let fits = slide["fits"].as_array().expect("fits");
    assert!(fits.contains(&json!("builtin:picture-full")), "{slide}");
    let refused = slide["does_not_fit"]
        .as_array()
        .expect("unfit")
        .iter()
        .find(|d| d["design"] == "builtin:quote")
        .expect("quote has no picture place");
    assert!(!refused["reason"].as_str().expect("reason").is_empty());

    let mut out = Vec::new();
    assert_eq!(
        run_designs(&path, &[], false, &mut out).expect("designs"),
        std::process::ExitCode::SUCCESS
    );
    let out = String::from_utf8(out).expect("utf8");
    assert!(out.contains("does not fit ("), "{out}");
    assert!(
        out.contains("Slide slide1") && out.contains("Slide pics"),
        "{out}"
    );
}

#[test]
fn m110_s10_designs_refuses_a_missing_slide_and_course() {
    let dir = scratch("designs-bad");
    let path = course(&dir, "c.ccraft");
    assert_eq!(
        cli(&["designs", text(&path), "--slide", "nope"]),
        ExitCode::from(2)
    );
    assert_eq!(
        cli(&["designs", text(&dir.join("none.ccraft"))]),
        ExitCode::from(2)
    );
    assert_eq!(cli(&["designs", text(&path)]), ExitCode::SUCCESS);
}

#[test]
fn m110_s10_set_design_writes_an_archive_and_a_folder_with_the_content_kept() {
    let dir = scratch("set");
    for (input, output) in [("a.ccraft", "b.ccraft"), ("folder", "folder-out")] {
        let path = course(&dir, input);
        let target = dir.join(output);
        let code = cli(&[
            "set-design",
            text(&path),
            "--slide",
            "slide1",
            "--design",
            "builtin:text-panel",
            "-o",
            text(&target),
        ]);
        assert_eq!(code, ExitCode::SUCCESS);
        let (course, media) = open(&target);
        assert_valid(&course);
        let slide = course.play_slide("slide1").expect("slide");
        let layout = slide.master.as_deref().expect("layout");
        assert!(layout.starts_with("design-text-panel"), "{layout}");
        let kept = slide.objects.iter().find(|o| o.id == "body").expect("body");
        assert!(matches!(&kept.kind, ObjectKind::Text { text, .. } if text == "Put tools away."));
        assert!(media.iter().any(|(name, _)| name == "wide.png"));
    }
}

#[test]
fn m110_s10_set_design_crops_a_picture_to_fill_an_edge_to_edge_place() {
    let dir = scratch("crop");
    let path = course(&dir, "a.ccraft");
    let out = dir.join("b.ccraft");
    assert_eq!(
        cli(&[
            "set-design",
            text(&path),
            "--slide",
            "pics",
            "--design",
            "builtin:picture-full",
            "-o",
            text(&out),
        ]),
        ExitCode::SUCCESS
    );
    let (course, _) = open(&out);
    let photo = &course.play_slide("pics").expect("slide").objects;
    let photo = photo.iter().find(|o| o.id == "photo").expect("photo");
    assert!(
        matches!(&photo.kind, ObjectKind::Image { crop: Some(_), .. }),
        "the picture's size was not given, so it was not cropped to fill: {photo:?}"
    );
}

#[test]
fn m110_s10_set_design_refuses_and_writes_nothing() {
    let dir = scratch("set-bad");
    let path = course(&dir, "a.ccraft");
    let before = std::fs::read(&path).expect("read");
    let out = dir.join("b.ccraft");
    let pack = dir.join("b.cctheme");
    for (design, target) in [
        ("builtin:quote", &out),       // no place for the picture
        ("builtin:no-such", &out),     // unknown design
        ("../../etc", &out),           // not a layout
        ("builtin:text-panel", &path), // the input
        ("builtin:text-panel", &pack), // a pack's file name
    ] {
        let slide = if design == "builtin:quote" {
            "pics"
        } else {
            "slide1"
        };
        let code = cli(&[
            "set-design",
            text(&path),
            "--slide",
            slide,
            "--design",
            design,
            "-o",
            text(target),
        ]);
        assert_eq!(code, ExitCode::from(2), "{design} {target:?}");
    }
    assert!(!out.exists() && !pack.exists());
    assert_eq!(std::fs::read(&path).expect("read"), before);
}

#[test]
fn m110_s10_packs_lists_the_built_in_packs_and_their_variants() {
    let mut out = Vec::new();
    assert_eq!(
        run_packs(true, &mut out).expect("packs"),
        std::process::ExitCode::SUCCESS
    );
    let found: Value = serde_json::from_slice(&out).expect("json");
    let packs = found["packs"].as_array().expect("packs");
    assert_eq!(packs.len(), 6);
    let harbour = packs
        .iter()
        .find(|p| p["key"] == "builtin:harbour")
        .expect("harbour");
    assert!(!harbour["variants"].as_array().expect("variants").is_empty());
}

#[test]
fn m110_s10_apply_pack_brings_the_fonts_into_an_archive_and_a_folder() {
    let dir = scratch("apply");
    for (input, output) in [("a.ccraft", "b.ccraft"), ("folder", "folder-out")] {
        let path = course(&dir, input);
        let out = dir.join(output);
        let said = report(&apply(&path, "builtin:harbour", Some(out.clone())));
        assert_eq!(said["changed"], true, "{said}");
        assert_fonts_present(&out);
        let (course, media) = open(&out);
        assert_valid(&course);
        assert!(media.iter().any(|(name, _)| name == "wide.png"));
    }
}

#[test]
fn m110_s10_apply_pack_preview_changes_nothing() {
    let dir = scratch("preview");
    let path = course(&dir, "a.ccraft");
    let before = std::fs::read(&path).expect("read");
    let said = report(&apply(&path, "builtin:harbour", None));
    assert_eq!(said["changed"], true, "{said}");
    assert_eq!(std::fs::read(&path).expect("read"), before);
    assert_eq!(std::fs::read_dir(&dir).expect("dir").count(), 1);
}

#[test]
fn m110_s10_apply_pack_colors_only_adds_no_design() {
    let dir = scratch("colors");
    let path = course(&dir, "a.ccraft");
    let mut args = apply(&path, "builtin:harbour", Some(dir.join("b.ccraft")));
    args.colors_only = true;
    let said = report(&args);
    assert_eq!(said["designs_added"], json!([]), "{said}");
    assert_eq!(said["slides_moved"], json!([]), "{said}");
    assert!(
        said["colors_changed"].as_u64().expect("count") > 0,
        "{said}"
    );
}

#[test]
fn m110_s10_apply_pack_refuses_hostile_arguments() {
    let dir = scratch("apply-bad");
    let path = course(&dir, "a.ccraft");
    let out = dir.join("b.ccraft");
    let junk = dir.join("junk.cctheme");
    std::fs::write(&junk, b"not a zip").expect("write");
    let before = std::fs::read(&path).expect("read");
    let (course_s, out_s, junk_s) = (text(&path), text(&out), text(&junk));
    let missing = dir.join("missing.cctheme");
    let cases: Vec<Vec<&str>> = vec![
        vec!["apply-pack", course_s, "builtin:none", "-o", out_s],
        vec!["apply-pack", course_s, "builtin:", "-o", out_s],
        vec!["apply-pack", course_s, course_s, "-o", out_s],
        vec!["apply-pack", course_s, junk_s, "-o", out_s],
        vec!["apply-pack", course_s, text(&missing), "-o", out_s],
        vec![
            "apply-pack",
            course_s,
            "builtin:harbour",
            "--variant",
            "Nope",
            "-o",
            out_s,
        ],
        vec!["apply-pack", course_s, "builtin:harbour"],
        vec![
            "apply-pack",
            course_s,
            "builtin:harbour",
            "--preview",
            "-o",
            out_s,
        ],
        vec!["apply-pack", course_s, "builtin:harbour", "-o", course_s],
        vec!["apply-pack", course_s, junk_s, "-o", junk_s],
    ];
    for case in cases {
        assert_eq!(cli(&case), ExitCode::from(2), "{case:?}");
    }
    assert!(!out.exists());
    assert_eq!(std::fs::read(&path).expect("read"), before);
}

#[test]
fn m110_s10_save_pack_then_apply_pack_dresses_another_course() {
    let dir = scratch("round");
    let first = course(&dir, "a.ccraft");
    let dressed = dir.join("dressed.ccraft");
    report(&apply(&first, "builtin:harbour", Some(dressed.clone())));
    let look = dir.join("look.cctheme");
    assert_eq!(
        cli(&[
            "save-pack",
            text(&dressed),
            "-o",
            text(&look),
            "--name",
            "Our look",
            "--author",
            "A. Writer",
            "--licence",
            "CC0"
        ]),
        ExitCode::SUCCESS
    );
    let pack = coursecraft_control::read_pack(text(&look)).expect("pack opens without errors");
    assert_eq!(pack.description.name, "Our look");
    assert_eq!(pack.description.author, "A. Writer");
    assert_eq!(pack.description.licence, "CC0");

    let second = course(&dir, "second.ccraft");
    let out = dir.join("second-out.ccraft");
    assert_eq!(
        cli(&["apply-pack", text(&second), text(&look), "-o", text(&out)]),
        ExitCode::SUCCESS
    );
    assert_fonts_present(&out);
    let (course, _) = open(&out);
    assert_valid(&course);
    assert_eq!(course.theme.accent, open(&dressed).0.theme.accent);
}

#[test]
fn m110_s10_save_pack_keeps_the_id_and_refuses_other_files() {
    let dir = scratch("save");
    let path = course(&dir, "a.ccraft");
    let look = dir.join("look.cctheme");
    let save = |target: &Path| {
        let mut out = Vec::new();
        run_save_pack(&path, target, &Default::default(), true, &mut out)
            .map(|_| serde_json::from_slice::<Value>(&out).expect("json"))
    };
    let first = save(&look).expect("saved");
    let again = save(&look).expect("saved again");
    assert_eq!(first["id"], again["id"]);
    assert_eq!(first["name"], "Tidy benches");

    let other = dir.join("notes.cctheme");
    std::fs::write(&other, b"my notes").expect("write");
    assert!(save(&other).is_err());
    assert_eq!(std::fs::read(&other).expect("read"), b"my notes");
    assert!(save(&dir.join("look.zip")).is_err());
    assert!(save(&path).is_err());
}

#[test]
fn m110_s10_run_applies_a_pack_named_in_a_script() {
    let dir = scratch("run");
    let path = course(&dir, "a.ccraft");
    let script = dir.join("s.json");
    let steps = json!([
        {"command": "theme.apply_pack", "params": {"pack": "builtin:harbour"}},
        {"command": "slide.set_design",
         "params": {"slides": ["slide1"], "design": "builtin:text-panel"}}
    ]);
    std::fs::write(&script, steps.to_string()).expect("write");
    let out = dir.join("b.ccraft");
    assert_eq!(
        cli(&["run", text(&path), text(&script), "-o", text(&out)]),
        ExitCode::SUCCESS
    );
    assert_fonts_present(&out);

    std::fs::write(
        &script,
        r#"[{"command": "theme.apply_pack", "params": {"pack": 7}}]"#,
    )
    .expect("write");
    let bad = dir.join("c.ccraft");
    assert_eq!(
        cli(&["run", text(&path), text(&script), "-o", text(&bad)]),
        ExitCode::from(2)
    );
    assert!(!bad.exists());
}

#[test]
fn m110_s10_batch_applies_a_pack_once_to_many_courses() {
    let dir = scratch("batch");
    let courses = dir.join("courses");
    std::fs::create_dir_all(&courses).expect("dir");
    let one = course(&courses, "one.ccraft");
    let two = course(&courses, "two");
    let script = dir.join("s.json");
    std::fs::write(
        &script,
        r#"[{"command": "theme.apply_pack", "params": {"pack": "builtin:harbour"}}]"#,
    )
    .expect("write");
    let args = [
        "batch",
        text(&script),
        "--dir",
        text(&courses),
        "--in-place",
    ];
    assert_eq!(cli(&args), ExitCode::SUCCESS);
    assert_fonts_present(&one);
    assert_fonts_present(&two);
    let first = std::fs::read(&one).expect("read");
    assert_eq!(cli(&args), ExitCode::SUCCESS);
    assert_eq!(std::fs::read(&one).expect("read"), first, "applied twice");
}

#[test]
fn m110_s10_the_sample_course_is_clean_and_shows_eight_designs() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/slide-designs");
    let (course, media) = open(&path);
    assert!(course.validate().is_empty(), "{:?}", course.validate());
    let designs: std::collections::BTreeSet<&str> = course
        .slides()
        .filter_map(|s| s.master.as_deref())
        .filter_map(coursecraft_course::builtin_design_key)
        .collect();
    assert_eq!(course.slides().count(), 8);
    assert_eq!(designs.len(), 8, "{designs:?}");
    assert_eq!(course.slides().filter(|s| s.question.is_some()).count(), 1);
    assert!(course.slides().any(|s| !s.layers.is_empty()));
    assert!(media.iter().any(|(name, _)| name == "spills.jpg"));
    assert_fonts_present(&path);
}

/// What the browser check relies on, checked without a browser.
#[test]
fn m110_s10_a_designed_slide_is_read_as_title_text_button() {
    use coursecraft_logic::{Input, Player};
    use coursecraft_render::{AccessRole, PlayerFrame, build_access_tree, compose};

    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/slide-designs");
    let (course, _) = open(&path);
    let slide = course
        .slides()
        .find(|s| s.title == "Start of the day")
        .expect("slide");
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::GoTo {
        slide: slide.id.clone(),
    });
    let frame = PlayerFrame::new();
    let items = compose(&player);
    let tree = build_access_tree(&player, &frame, &items, true, true);

    let headings: Vec<usize> = tree
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.role == AccessRole::Heading)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(headings.len(), 1, "{:?}", tree.nodes);
    assert_eq!(tree.nodes[headings[0]].label, "Start of the day");
    let body = slide
        .objects
        .iter()
        .find(|o| o.id == "content")
        .expect("content");
    let at = |role: AccessRole, label: &str| {
        tree.nodes
            .iter()
            .position(|n| n.role == role && n.label == label)
            .unwrap_or_else(|| panic!("no {role:?} {label:?}: {:?}", tree.nodes))
    };
    let ObjectKind::Text { text: words, .. } = &body.kind else {
        panic!("not text");
    };
    let text = at(AccessRole::Text, words);
    let button = at(AccessRole::Button, "Why it matters");
    assert!(headings[0] < text && text < button, "{:?}", tree.nodes);
    assert_eq!(tree.nodes[text].rect.width(), body.frame.w);
    at(AccessRole::Button, "Next slide");
}

#[test]
fn m110_s10_apply_pack_takes_a_colour_variant() {
    let dir = scratch("variant");
    let path = course(&dir, "a.ccraft");
    let plain = dir.join("plain.ccraft");
    report(&apply(&path, "builtin:harbour", Some(plain.clone())));
    let fjord = dir.join("fjord.ccraft");
    let mut args = apply(&path, "builtin:harbour", Some(fjord.clone()));
    args.variant = Some("Fjord".to_owned());
    report(&args);
    assert_ne!(open(&plain).0.theme.accent, open(&fjord).0.theme.accent);
}
