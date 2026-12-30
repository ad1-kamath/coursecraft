//! Integration tests for coursecraft-cli commands.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use coursecraft_course::{CompletionStatus, Course};
use coursecraft_format::{open_project, save_project};
use coursecraft_logic::{Effect, Input, Player};
use coursecraft_pptx::zip;
use coursecraft_render::{MediaFetch, MediaSource, RenderMode, RenderOptions, render_slide_rgba};

use crate::{
    Cli, Cmd, StandardArg, collect_font_scan_media, collect_svg_media, load,
    needs_system_font_scan, needs_system_font_scan_with_media, run, run_prove, run_simulate,
    run_validate,
};

const HELLO_JSON: &str = include_str!("../../../examples/hello-course/course.json");
const SHOWCASE_JSON: &str = include_str!("../../../examples/showcase/course.json");
const SHOWCASE_INPUTS: &str = include_str!("../../../examples/showcase/pass.inputs.json");
const HELLO_INPUTS: &str = include_str!("../../../examples/hello-course/pass.inputs.json");

fn scratch_dir(sub: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/agy-scratch")
        .join(sub);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

// ---------------------------------------------------------------- interactions

fn insert_interaction(kind: &str) -> (coursecraft_engine::Session, Vec<String>, Vec<String>) {
    let mut session = coursecraft_engine::Session::blank("Interaction");
    let result = session
        .execute(
            "interaction.insert",
            &serde_json::json!({ "slide": "slide1", "kind": kind }),
        )
        .expect("interaction.insert");
    let ids = |key: &str| -> Vec<String> {
        result[key]
            .as_array()
            .map(|values| {
                values
                    .iter()
                    .filter_map(|value| value.as_str())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    };
    (session, ids("objects"), ids("layers"))
}

#[test]
fn simulate_inserted_tabs_shows_clicked_layer_and_states() {
    let (session, objects, layers) = insert_interaction("tabs");
    let mut player = Player::new(&session.course).expect("player");
    let start = player.handle(&Input::Start);
    assert!(start.contains(&Effect::LayerShown {
        layer: layers[0].clone()
    }));

    let effects = player.handle(&Input::Click {
        object: objects[1].clone(),
    });
    assert!(effects.contains(&Effect::LayerShown {
        layer: layers[1].clone()
    }));
    assert!(effects.contains(&Effect::LayerHidden {
        layer: layers[0].clone()
    }));
    assert!(effects.contains(&Effect::StateChanged {
        object: objects[1].clone(),
        state: "selected".into()
    }));
    assert!(effects.contains(&Effect::StateChanged {
        object: objects[0].clone(),
        state: "normal".into()
    }));
}

#[test]
fn simulate_inserted_accordion_moves_headers_and_closes_again() {
    let (session, objects, layers) = insert_interaction("accordion");
    let slide = session.course.slide("slide1").expect("slide");
    let base_second_y = slide
        .objects
        .iter()
        .find(|object| object.name == "Header 2 button")
        .map(|object| object.frame.y)
        .expect("base header 2");
    let layer = slide.layer(&layers[0]).expect("section 1 layer");
    let moved_y = layer
        .objects
        .iter()
        .find(|object| object.name.starts_with("Header 2 button"))
        .map(|object| object.frame.y)
        .expect("moved header 2");
    assert!(moved_y > base_second_y);

    let mut player = Player::new(&session.course).expect("player");
    player.handle(&Input::Start);
    let effects = player.handle(&Input::Click {
        object: objects[0].clone(),
    });
    assert!(effects.contains(&Effect::LayerShown {
        layer: layers[0].clone()
    }));

    let next_header = slide
        .layer(&layers[0])
        .and_then(|layer| {
            layer
                .objects
                .iter()
                .find(|object| object.name.starts_with("Header 2 button"))
        })
        .map(|object| object.id.clone())
        .expect("header copy");
    let effects = player.handle(&Input::Click {
        object: next_header,
    });
    assert!(
        effects.contains(&Effect::LayerShown {
            layer: layers[1].clone()
        }),
        "clicking another header opens its section: {effects:?}"
    );

    let own_header = slide
        .layer(&layers[1])
        .and_then(|layer| {
            layer
                .objects
                .iter()
                .find(|object| object.name.starts_with("Header 2 button"))
        })
        .map(|object| object.id.clone())
        .expect("own header");
    let effects = player.handle(&Input::Click { object: own_header });
    assert!(effects.contains(&Effect::LayerHidden {
        layer: layers[1].clone()
    }));
}

const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn make_test_pptx(path: &Path) {
    let mut file = std::fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(&mut file);
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

    let pres_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
    <p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                    xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
                    xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
        <p:sldSz cx="9144000" cy="5143500"/>
        <p:sldIdLst>
            <p:sldId id="256" r:id="rId1"/>
        </p:sldIdLst>
    </p:presentation>"#;
    zip.start_file("ppt/presentation.xml", options).unwrap();
    zip.write_all(pres_xml.as_bytes()).unwrap();

    let pres_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
    <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
        <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
    </Relationships>"#;
    zip.start_file("ppt/_rels/presentation.xml.rels", options)
        .unwrap();
    zip.write_all(pres_rels.as_bytes()).unwrap();

    let slide_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
    <p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
           xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
           xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
        <p:cSld>
            <p:spTree>
                <p:sp>
                    <p:nvSpPr>
                        <p:cNvPr id="2" name="Title 1"/>
                        <p:nvPr><p:ph type="title"/></p:nvPr>
                    </p:nvSpPr>
                    <p:spPr>
                        <a:xfrm><a:off x="100000" y="100000"/><a:ext cx="2000000" cy="500000"/></a:xfrm>
                        <a:prstGeom prst="rect"/>
                    </p:spPr>
                    <p:txBody><a:bodyPr/><a:p><a:r><a:t>Imported Slide Title</a:t></a:r></a:p></p:txBody>
                </p:sp>
                <p:pic>
                    <p:nvPicPr>
                        <p:cNvPr id="3" name="Photo" descr="A photo"/>
                        <p:cNvPicPr/><p:nvPr/>
                    </p:nvPicPr>
                    <p:blipFill><a:blip r:embed="rIdPic"/></p:blipFill>
                    <p:spPr><a:xfrm><a:off x="100000" y="700000"/><a:ext cx="1000000" cy="1000000"/></a:xfrm></p:spPr>
                </p:pic>
            </p:spTree>
        </p:cSld>
    </p:sld>"#;
    zip.start_file("ppt/slides/slide1.xml", options).unwrap();
    zip.write_all(slide_xml.as_bytes()).unwrap();

    let slide_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
    <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
        <Relationship Id="rIdPic" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/>
    </Relationships>"#;
    zip.start_file("ppt/slides/_rels/slide1.xml.rels", options)
        .unwrap();
    zip.write_all(slide_rels.as_bytes()).unwrap();

    zip.start_file("ppt/media/image1.png", options).unwrap();
    zip.write_all(TINY_PNG).unwrap();

    zip.finish().unwrap();
}

#[test]
fn simulate_inserted_results_slide_passes_fails_retries_and_reviews() {
    use coursecraft_course::Value;

    let dir = scratch_dir("test-cli-results-slide");
    let script = dir.join("results.script.json");
    std::fs::write(
        &script,
        r#"[{"command":"results.insert","params":{"after":"s-quiz"}}]"#,
    )
    .expect("write script");
    let out = dir.join("course.json");
    let code = run(Cli {
        cmd: Cmd::Run {
            course: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../examples/hello-course/course.json"),
            script,
            out: out.clone(),
        },
    })
    .expect("run results.insert script");
    assert_eq!(code, ExitCode::SUCCESS);

    let course = Course::from_json(&std::fs::read_to_string(&out).expect("read course"))
        .expect("parse course");
    let results = course
        .slides()
        .find(|slide| slide.id.starts_with("results"))
        .expect("inserted results slide");
    let results_id = results.id.clone();
    let button = |layer: &str, label: &str| -> String {
        results
            .layer(layer)
            .and_then(|layer| layer.objects.iter().find(|object| object.name == label))
            .map(|object| object.id.clone())
            .expect("results button")
    };
    let finish = button("passed", "Finish");
    let retry = button("failed", "Retry quiz");
    let review = button("failed", "Review quiz");

    let to_quiz = || -> Vec<Input> {
        vec![
            Input::Start,
            Input::Tick { ms: 1000 },
            Input::Click {
                object: "btn-start".into(),
            },
            Input::Click {
                object: "tab1".into(),
            },
            Input::Click {
                object: "tab2".into(),
            },
            Input::Click {
                object: "tab3".into(),
            },
            Input::Click {
                object: "btn-next".into(),
            },
        ]
    };
    let play = |inputs: Vec<Input>| -> (Player, Vec<Effect>) {
        let mut player = Player::new(&course).expect("player");
        let mut effects = Vec::new();
        for input in inputs {
            effects.extend(player.handle(&input));
        }
        (player, effects)
    };

    // Right answer: the Passed layer shows and Finish exits.
    let mut right = to_quiz();
    right.push(Input::SelectChoice { choice: "b".into() });
    right.push(Input::Click {
        object: "btn-submit".into(),
    });
    right.push(Input::Click {
        object: "btn-continue-ok".into(),
    });
    let (mut player, effects) = play(right);
    assert!(
        effects.contains(&Effect::SlideEntered {
            slide: results_id.clone()
        }),
        "right path effects: {effects:?}"
    );
    assert!(effects.contains(&Effect::LayerShown {
        layer: "passed".into()
    }));
    let finished = player.handle(&Input::Click { object: finish });
    assert!(finished.contains(&Effect::Exit));

    // Wrong answer: the Failed layer shows, Retry returns to the question.
    let mut wrong = to_quiz();
    wrong.push(Input::SelectChoice { choice: "a".into() });
    wrong.push(Input::Click {
        object: "btn-submit".into(),
    });
    wrong.push(Input::Click {
        object: "btn-try-again".into(),
    });
    wrong.push(Input::Next);
    let (mut player, effects) = play(wrong.clone());
    assert!(effects.contains(&Effect::SlideEntered {
        slide: results_id.clone()
    }));
    assert!(effects.contains(&Effect::LayerShown {
        layer: "failed".into()
    }));
    let retried = player.handle(&Input::Click { object: retry });
    assert!(retried.contains(&Effect::SlideEntered {
        slide: "s-quiz".into()
    }));
    assert_eq!(player.value("Quiz.Attempts"), Some(Value::Number(1.0)));

    // Review from the Failed layer walks the answered question.
    let (mut player, effects) = play(wrong);
    assert!(effects.contains(&Effect::LayerShown {
        layer: "failed".into()
    }));
    let reviewing = player.handle(&Input::Click { object: review });
    assert!(reviewing.contains(&Effect::ReviewChanged { reviewing: true }));
}

#[test]
fn test_cli_import_pptx_to_ccraft() {
    let dir = scratch_dir("test-cli-import-ccraft");
    let pptx_path = dir.join("presentation.pptx");
    let ccraft_out = dir.join("deck.ccraft");

    make_test_pptx(&pptx_path);

    let code = run(Cli {
        cmd: Cmd::ImportPptx {
            deck: pptx_path,
            out: ccraft_out.clone(),
        },
    })
    .expect("CLI import-pptx to ccraft should succeed");
    assert_eq!(code, ExitCode::SUCCESS);

    assert!(ccraft_out.exists());
    let bytes = std::fs::read(&ccraft_out).expect("read ccraft");
    let project = open_project(&bytes).expect("open project");

    assert_eq!(project.course.title, "presentation");
    assert_eq!(
        project.course.scenes[0].slides[0].title,
        "Imported Slide Title"
    );
    assert_eq!(project.media.len(), 1);
    assert_eq!(project.media[0].0, "image1.png");
}

#[test]
fn test_cli_import_pptx_to_folder() {
    let dir = scratch_dir("test-cli-import-folder");
    let pptx_path = dir.join("deck.pptx");
    let folder_out = dir.join("output_folder");

    make_test_pptx(&pptx_path);

    let code = run(Cli {
        cmd: Cmd::ImportPptx {
            deck: pptx_path,
            out: folder_out.clone(),
        },
    })
    .expect("CLI import-pptx to folder should succeed");
    assert_eq!(code, ExitCode::SUCCESS);

    let course_json_path = folder_out.join("course.json");
    assert!(course_json_path.exists());
    let course_text = std::fs::read_to_string(&course_json_path).expect("read course.json");
    let course = Course::from_json(&course_text).expect("parse course");

    assert_eq!(course.title, "deck");
    assert_eq!(course.scenes[0].slides[0].title, "Imported Slide Title");

    let media_file = folder_out.join("media").join("image1.png");
    assert!(media_file.exists());
    let img_bytes = std::fs::read(media_file).expect("read media file");
    assert_eq!(img_bytes, TINY_PNG);
}

#[test]
fn test_cli_editor_no_running_server() {
    let dir = scratch_dir("test-cli-editor-none");
    let code = run(Cli {
        cmd: Cmd::Editor {
            method: "session.info".into(),
            params: "{}".into(),
            config_dir: Some(dir),
        },
    })
    .expect("should exit with code");
    assert_eq!(code, ExitCode::FAILURE);
}

#[test]
fn test_cli_editor_round_trip() {
    let dir = scratch_dir("test-cli-editor-server");
    let server = coursecraft_control::ControlServer::start(Some(&dir)).expect("start server");

    let handle = std::thread::spawn(move || {
        let code = run(Cli {
            cmd: Cmd::Editor {
                method: "session.info".into(),
                params: "{}".into(),
                config_dir: Some(dir),
            },
        })
        .expect("run editor cmd");
        assert_eq!(code, ExitCode::SUCCESS);
    });

    let mut host = coursecraft_control::HeadlessHost::new(
        coursecraft_engine::Session::blank("CLI Editor Test"),
        None,
    );

    let mut polled = 0;
    while polled < 1 {
        polled += server.poll(&mut host);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    handle.join().expect("cli thread finished");
}

#[test]
fn test_cli_render_hello_course_slide() {
    let scratch = scratch_dir("test-cli-render");
    let out_png = scratch.join("intro.png");
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course/course.json");

    let start = std::time::Instant::now();
    let code = run(Cli {
        cmd: Cmd::Render {
            course: course_path,
            slide: "s-intro".to_string(),
            width: 1280,
            mode: "authoring".to_string(),
            layer: Vec::new(),
            at_ms: None,
            out: out_png.clone(),
        },
    })
    .expect("run render cmd");
    let elapsed = start.elapsed();
    println!("hello-course s-intro rendered in {:?}", elapsed);

    assert_eq!(code, ExitCode::SUCCESS);
    assert!(out_png.exists());
    let bytes = std::fs::read(&out_png).expect("read rendered png");
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
}

#[test]
fn test_cli_showcase_validates_clean() {
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase/course.json");
    let code = run(Cli {
        cmd: Cmd::Validate {
            course: course_path.clone(),
            json: false,
        },
    })
    .expect("run validate cmd");
    assert_eq!(code, ExitCode::SUCCESS);

    let text = std::fs::read_to_string(&course_path).expect("read showcase course.json");
    let course = Course::from_json(&text).expect("parse showcase course");
    let issues = course.validate();
    assert!(issues.is_empty(), "showcase validation issues: {issues:?}");
}

#[test]
fn test_cli_showcase_simulate_pass() {
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase/course.json");
    let inputs_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase/pass.inputs.json");

    let code = run(Cli {
        cmd: Cmd::Simulate {
            course: course_path.clone(),
            inputs: inputs_path.clone(),
            seed: 0,
            strict: false,
        },
    })
    .expect("run simulate cmd");
    assert_eq!(code, ExitCode::SUCCESS);

    let course_text = std::fs::read_to_string(&course_path).expect("read course");
    let course = Course::from_json(&course_text).expect("parse course");
    let inputs_text = std::fs::read_to_string(&inputs_path).expect("read inputs");
    let inputs: Vec<Input> = serde_json::from_str(&inputs_text).expect("parse inputs");

    let mut player = Player::new(&course).expect("create player");
    let mut effects = Vec::new();
    for input in &inputs {
        effects.extend(player.handle(input));
    }

    assert!(
        effects.contains(&Effect::Score {
            raw: 80,
            max: 80,
            percent: 100,
            status: CompletionStatus::Passed,
        }),
        "expected Score effect with 100% and Passed"
    );
    assert!(
        effects.contains(&Effect::Completion {
            status: CompletionStatus::Passed,
        }),
        "expected Completion effect with Passed"
    );
}

#[test]
fn test_cli_showcase_simulate_fail() {
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase/course.json");
    let inputs_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase/fail.inputs.json");

    let code = run(Cli {
        cmd: Cmd::Simulate {
            course: course_path.clone(),
            inputs: inputs_path.clone(),
            seed: 0,
            strict: false,
        },
    })
    .expect("run simulate cmd");
    assert_eq!(code, ExitCode::SUCCESS);

    let course_text = std::fs::read_to_string(&course_path).expect("read course");
    let course = Course::from_json(&course_text).expect("parse course");
    let inputs_text = std::fs::read_to_string(&inputs_path).expect("read inputs");
    let inputs: Vec<Input> = serde_json::from_str(&inputs_text).expect("parse inputs");

    let mut player = Player::new(&course).expect("create player");
    let mut effects = Vec::new();
    for input in &inputs {
        effects.extend(player.handle(input));
    }

    assert!(
        effects.contains(&Effect::Score {
            raw: 0,
            max: 80,
            percent: 0,
            status: CompletionStatus::Failed,
        }),
        "expected Score effect with 0% and Failed"
    );
    assert!(
        effects.contains(&Effect::Completion {
            status: CompletionStatus::Failed,
        }),
        "expected Completion effect with Failed"
    );
}

#[test]
fn simulate_seed_changes_the_picks_and_is_repeatable() {
    fn question_slide(id: &str) -> serde_json::Value {
        serde_json::json!({
            "id": id,
            "title": id,
            "question": {
                "kind": "multiple_choice",
                "prompt": "Pick one",
                "choices": [
                    { "id": "a", "text": "A" },
                    { "id": "b", "text": "B", "correct": true }
                ],
                "attempts": 1
            },
            "triggers": [{
                "action": { "action": "submit_question" },
                "when": { "event": "submit" }
            }]
        })
    }
    let bank_slides: Vec<serde_json::Value> =
        (1..=5).map(|i| question_slide(&format!("bq{i}"))).collect();
    let course_json = serde_json::json!({
        "schema_version": 1,
        "id": "draw-seed",
        "title": "Draw Seed",
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [
            { "id": "s-intro", "title": "Intro" },
            { "id": "s-draw", "title": "Draw", "draw": { "bank": "bank1", "count": 2 } },
            { "id": "s-end", "title": "End" }
        ]}],
        "banks": [{ "id": "bank1", "title": "Bank One", "slides": bank_slides }]
    });
    let scratch = scratch_dir("test-cli-simulate-seed");
    let course_path = scratch.join("course.json");
    let inputs_path = scratch.join("inputs.json");
    std::fs::write(&course_path, course_json.to_string()).expect("write course");
    std::fs::write(&inputs_path, r#"[{"input": "start"}]"#).expect("write inputs");

    for seed in [1u32, 1, 2] {
        let code = run(Cli {
            cmd: Cmd::Simulate {
                course: course_path.clone(),
                inputs: inputs_path.clone(),
                seed,
                strict: false,
            },
        })
        .expect("run simulate cmd");
        assert_eq!(code, ExitCode::SUCCESS, "seed {seed}");
    }

    let course = Course::from_json(&course_json.to_string()).expect("valid course");
    let picks = |seed: u32| {
        let player = Player::with_draw_seed(&course, seed).expect("player");
        player
            .play_order()
            .iter()
            .map(|slide| slide.id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(picks(1), picks(1), "the same seed is repeatable");
    // Default seed 0 is what a seedless simulate uses.
    assert_eq!(picks(0), picks(0));
    let mut differs = false;
    for seed in 0..20u32 {
        if picks(seed) != picks(1) {
            differs = true;
            break;
        }
    }
    assert!(differs, "some seed in 0..20 picks differently than seed 1");
}

#[test]
fn test_cli_showcase_publish_includes_media_and_manifest() {
    let scratch = scratch_dir("test-cli-publish-showcase");
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase/course.json");
    let player_dir = scratch.join("fake-player");
    std::fs::create_dir_all(&player_dir).expect("create fake player dir");
    std::fs::write(
        player_dir.join("index.html"),
        "<!doctype html><html></html>",
    )
    .expect("write fake index.html");

    let out_dir = scratch.join("package");
    let zip_out = scratch.join("showcase.zip");

    let code = run(Cli {
        cmd: Cmd::Publish {
            course: course_path,
            player: Some(player_dir),
            out: Some(zip_out.clone()),
            out_dir: Some(out_dir.clone()),
            standard: StandardArg::Scorm12,
            language: None,
            each_language: false,
        },
    })
    .expect("run publish cmd");
    assert_eq!(code, ExitCode::SUCCESS);

    assert!(out_dir.join("media/banner.png").exists());
    assert!(out_dir.join("media/floorplan.png").exists());
    assert!(out_dir.join("media/chime.wav").exists());
    assert!(out_dir.join("media/intro.mp4").exists());
    assert!(out_dir.join("imsmanifest.xml").exists());

    let manifest_xml =
        std::fs::read_to_string(out_dir.join("imsmanifest.xml")).expect("read manifest");
    assert!(manifest_xml.contains("media/banner.png"));
    assert!(manifest_xml.contains("media/floorplan.png"));
    assert!(manifest_xml.contains("media/chime.wav"));
    assert!(manifest_xml.contains("media/intro.mp4"));

    assert!(zip_out.exists());
}

#[test]
fn m109_s5_cli_publish_of_unencodable_cut_video_names_clip_slide_and_fix() {
    let scratch = scratch_dir("test-cli-publish-cut-video");
    let player_dir = scratch.join("fake-player");
    std::fs::create_dir_all(&player_dir).expect("player dir");
    std::fs::write(
        player_dir.join("index.html"),
        "<!doctype html><html></html>",
    )
    .expect("index");
    // A course whose only clip has cuts but cannot be decoded.
    let mut value: serde_json::Value =
        serde_json::from_str(HELLO_JSON).expect("hello course parses");
    let slide = value
        .pointer_mut("/scenes/0/slides/0")
        .expect("first slide");
    slide
        .pointer_mut("/objects")
        .expect("objects")
        .as_array_mut()
        .expect("objects array")
        .push(serde_json::json!({
            "id": "m109cutvideo",
            "kind": {
                "type": "video",
                "src": "clip.mp4",
                "cuts": [{ "start_ms": 1000, "end_ms": 2000 }]
            },
            "frame": { "x": 0, "y": 0, "w": 100, "h": 100 }
        }));
    let course_dir = scratch.join("course");
    let media_dir = course_dir.join("media");
    std::fs::create_dir_all(&media_dir).expect("media dir");
    std::fs::write(media_dir.join("clip.mp4"), b"not a real video").expect("clip");
    let course_path = course_dir.join("course.json");
    std::fs::write(&course_path, serde_json::to_string(&value).expect("json")).expect("course");

    let zip_out = scratch.join("cut.zip");
    let err = run(Cli {
        cmd: Cmd::Publish {
            course: course_path,
            player: Some(player_dir),
            out: Some(zip_out.clone()),
            out_dir: None,
            standard: StandardArg::Scorm12,
            language: None,
            each_language: false,
        },
    })
    .expect_err("publish stops instead of shipping the original clip");
    assert!(err.contains("clip.mp4"), "{err}");
    assert!(err.contains("slide 1"), "{err}");
    assert!(err.contains("Remove the cuts from that clip"), "{err}");
    assert!(!zip_out.exists(), "no package is written");
}

#[test]
fn test_cli_publish_lti_has_marker_and_no_manifest() {
    let scratch = scratch_dir("test-cli-publish-lti");
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase/course.json");
    let player_dir = scratch.join("fake-player");
    std::fs::create_dir_all(&player_dir).expect("create fake player dir");
    std::fs::write(
        player_dir.join("index.html"),
        "<!doctype html><html></html>",
    )
    .expect("write fake index.html");

    let out_dir = scratch.join("package");
    let zip_out = scratch.join("showcase-lti.zip");

    let code = run(Cli {
        cmd: Cmd::Publish {
            course: course_path,
            player: Some(player_dir),
            out: Some(zip_out.clone()),
            out_dir: Some(out_dir.clone()),
            standard: StandardArg::Lti,
            language: None,
            each_language: false,
        },
    })
    .expect("run publish lti");
    assert_eq!(code, ExitCode::SUCCESS);

    let marker = std::fs::read_to_string(out_dir.join("coursecraft-package.json"))
        .expect("read package marker");
    // The folder marker also records the files written, so a later publish
    // there prunes only what an earlier one recorded; the zip's marker
    // stays exactly `{"standard":"lti"}`.
    let marker_json: serde_json::Value = serde_json::from_str(&marker).expect("marker json");
    assert_eq!(marker_json["standard"], "lti");
    let recorded: Vec<&str> = marker_json["files"]
        .as_array()
        .expect("recorded files")
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert!(
        recorded.contains(&"coursecraft-package.json"),
        "{recorded:?}"
    );
    assert!(recorded.contains(&"index.html"), "{recorded:?}");
    assert!(
        !out_dir.join("imsmanifest.xml").exists(),
        "LTI packages have no imsmanifest.xml"
    );
    assert!(out_dir.join("media/banner.png").exists());
    assert!(out_dir.join("media/chime.wav").exists());
    assert!(zip_out.exists());
}

#[test]
fn test_cli_publish_web_has_marker_and_no_manifest() {
    let scratch = scratch_dir("test-cli-publish-web");
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase/course.json");
    let player_dir = scratch.join("fake-player");
    std::fs::create_dir_all(&player_dir).expect("create fake player dir");
    std::fs::write(
        player_dir.join("index.html"),
        "<!doctype html><html></html>",
    )
    .expect("write fake index.html");

    let out_dir = scratch.join("package");
    let zip_out = scratch.join("showcase-web.zip");

    let cli = <Cli as clap::Parser>::try_parse_from([
        "coursecraft-cli",
        "publish",
        course_path.to_str().expect("utf8 course path"),
        "--player",
        player_dir.to_str().expect("utf8 player dir"),
        "-o",
        zip_out.to_str().expect("utf8 zip path"),
        "--out-dir",
        out_dir.to_str().expect("utf8 out dir"),
        "--standard",
        "web",
    ])
    .expect("parse --standard web");

    let code = run(cli).expect("run publish web");
    assert_eq!(code, ExitCode::SUCCESS);

    let marker = std::fs::read_to_string(out_dir.join("coursecraft-package.json"))
        .expect("read package marker");
    // See the LTI test: the folder marker records the written files beside
    // the standard; the zip's marker stays exactly `{"standard":"web"}`.
    let marker_json: serde_json::Value = serde_json::from_str(&marker).expect("marker json");
    assert_eq!(marker_json["standard"], "web");
    let recorded: Vec<&str> = marker_json["files"]
        .as_array()
        .expect("recorded files")
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert!(
        recorded.contains(&"coursecraft-package.json"),
        "{recorded:?}"
    );
    assert!(recorded.contains(&"index.html"), "{recorded:?}");
    assert!(
        !out_dir.join("imsmanifest.xml").exists(),
        "Web packages have no imsmanifest.xml"
    );
    assert!(out_dir.join("index.html").exists());
    assert!(out_dir.join("media/banner.png").exists());
    assert!(out_dir.join("media/chime.wav").exists());
    assert!(zip_out.exists());
}

#[test]
fn m105_s4_cli_publish_review_writes_one_self_contained_page() {
    let scratch = scratch_dir("test-cli-publish-review");
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course/course.json");
    let player_dir = scratch.join("fake-player");
    std::fs::create_dir_all(player_dir.join("snippets/eframe-test")).expect("create player dirs");
    std::fs::write(
        player_dir.join("index.html"),
        "<!DOCTYPE html><html><head><title>Player</title><link rel=\"preload\" href=\"course.json\"></head><body><canvas id=\"coursecraft_canvas\"></canvas><script type=\"module\">import init from './app.js';</script></body></html>",
    )
    .expect("write fake index.html");
    std::fs::write(
        player_dir.join("app.js"),
        "import { start } from './snippets/eframe-test/inline0.js';\nasync function __wbg_init(m) { return m; }\nconst u = new URL('app_bg.wasm', import.meta.url);\nexport { __wbg_init as default };\n",
    )
    .expect("write fake player script");
    std::fs::write(
        player_dir.join("snippets/eframe-test/inline0.js"),
        "export function start() {}\n",
    )
    .expect("write fake snippet");
    std::fs::write(player_dir.join("app_bg.wasm"), b"\0asm fake review wasm")
        .expect("write fake wasm");
    std::fs::write(
        player_dir.join("loading_guard.js"),
        "window.__guard = true;\n",
    )
    .expect("write fake loading guard");

    let out_dir = scratch.join("review");
    let cli = <Cli as clap::Parser>::try_parse_from([
        "coursecraft-cli",
        "publish",
        course_path.to_str().expect("utf8 course path"),
        "--player",
        player_dir.to_str().expect("utf8 player dir"),
        "--out-dir",
        out_dir.to_str().expect("utf8 out dir"),
        "--standard",
        "review",
    ])
    .expect("parse --standard review");

    let code = run(cli).expect("run publish review");
    assert_eq!(code, ExitCode::SUCCESS);

    assert!(out_dir.join("review.html").is_file());
    assert!(out_dir.join("README.txt").is_file());
    assert!(!out_dir.join("imsmanifest.xml").exists());
    assert!(!out_dir.join("coursecraft-package.json").exists());
    assert!(!out_dir.join("course.json").exists());
    let html = std::fs::read_to_string(out_dir.join("review.html")).expect("read review.html");
    assert!(!html.contains("<script src"), "not self-contained:\n{html}");
    assert!(
        !html.contains("type=\"module\""),
        "module script remains:\n{html}"
    );
    assert!(html.contains("content=\"review\""), "{html}");
    assert!(html.contains("window.__coursecraftReview"), "{html}");
}

#[test]
fn hunt0190_b_lms_publish_after_review_leaves_review_copy_in_package_folder() {
    let scratch = scratch_dir("hunt0190-b-review-leak");
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/review-round/course.json");
    let player_dir = scratch.join("fake-player");
    std::fs::create_dir_all(player_dir.join("snippets/eframe-test")).expect("create player dirs");
    std::fs::write(
        player_dir.join("index.html"),
        "<!DOCTYPE html><html><head><title>Player</title><link rel=\"preload\" href=\"course.json\"></head><body><canvas id=\"coursecraft_canvas\"></canvas><script type=\"module\">import init from './app.js';</script></body></html>",
    )
    .expect("index");
    std::fs::write(
        player_dir.join("app.js"),
        "import { start } from './snippets/eframe-test/inline0.js';\nasync function __wbg_init(m) { return m; }\nconst u = new URL('app_bg.wasm', import.meta.url);\nexport { __wbg_init as default };\n",
    )
    .expect("app.js");
    std::fs::write(
        player_dir.join("snippets/eframe-test/inline0.js"),
        "export function start() {}\n",
    )
    .expect("snippet");
    std::fs::write(player_dir.join("app_bg.wasm"), b"\0asm fake review wasm").expect("wasm");
    std::fs::write(
        player_dir.join("loading_guard.js"),
        "window.__guard = true;\n",
    )
    .expect("guard");
    let out_dir = scratch.join("out");
    let publish = |standard: &str| {
        let cli = <Cli as clap::Parser>::try_parse_from([
            "coursecraft-cli",
            "publish",
            course_path.to_str().expect("course path"),
            "--player",
            player_dir.to_str().expect("player path"),
            "--out-dir",
            out_dir.to_str().expect("out path"),
            "--standard",
            standard,
        ])
        .expect("parse publish");
        assert_eq!(
            run(cli).expect("run publish"),
            std::process::ExitCode::SUCCESS
        );
    };
    publish("review");
    assert!(out_dir.join("review.html").is_file());
    publish("scorm12");
    assert!(out_dir.join("imsmanifest.xml").is_file());
    let leftovers: Vec<String> = std::fs::read_dir(&out_dir)
        .expect("read out dir")
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    assert!(
        !leftovers
            .iter()
            .any(|name| name == "review.html" || name == "README.txt"),
        "LMS publish into a folder holding an earlier review copy leaves the review copy beside the package: {leftovers:?}"
    );
    for entry in std::fs::read_dir(&out_dir).expect("read out dir") {
        let path = entry.expect("entry").path();
        if path.is_file()
            && let Ok(bytes) = std::fs::read(&path)
            && String::from_utf8_lossy(&bytes).contains("Check the title wording on this slide")
        {
            panic!(
                "review comments leaked into the LMS package folder in {}",
                path.display()
            );
        }
    }
}

/// A fake player good for both a package build and a review bundle.
fn m105_b1_fake_player(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir.join("snippets/eframe-test")).expect("player dirs");
    std::fs::write(
        dir.join("index.html"),
        "<!DOCTYPE html><html><head><title>Player</title><link rel=\"preload\" href=\"course.json\"></head><body><canvas id=\"coursecraft_canvas\"></canvas><script type=\"module\">import init from './app.js';</script></body></html>",
    )
    .expect("index");
    std::fs::write(
        dir.join("app.js"),
        "import { start } from './snippets/eframe-test/inline0.js';\nasync function __wbg_init(m) { return m; }\nconst u = new URL('app_bg.wasm', import.meta.url);\nexport { __wbg_init as default };\n",
    )
    .expect("app.js");
    std::fs::write(
        dir.join("snippets/eframe-test/inline0.js"),
        "export function start() {}\n",
    )
    .expect("snippet");
    std::fs::write(dir.join("app_bg.wasm"), b"\0asm fake review wasm").expect("wasm");
    std::fs::write(dir.join("loading_guard.js"), "window.__guard = true;\n").expect("guard");
    dir.to_path_buf()
}

fn m105_b1_publish_cli(
    course: &Path,
    player: &Path,
    out_dir: &Path,
    standard: StandardArg,
) -> Result<ExitCode, String> {
    run(Cli {
        cmd: Cmd::Publish {
            course: course.to_path_buf(),
            player: Some(player.to_path_buf()),
            out: None,
            out_dir: Some(out_dir.to_path_buf()),
            standard,
            language: None,
            each_language: false,
        },
    })
}

#[test]
fn m105_b1_publish_into_course_folder_with_index_html_is_refused() {
    for (label, standard) in [("review", StandardArg::Review), ("web", StandardArg::Web)] {
        let scratch = scratch_dir(&format!("m105-b1-into-course-{label}"));
        let course_dir = scratch.join("course");
        std::fs::create_dir_all(course_dir.join("media")).expect("course media dir");
        let course_path = course_dir.join("course.json");
        std::fs::write(&course_path, HELLO_JSON).expect("course");
        std::fs::write(course_dir.join("index.html"), "my own page").expect("index");
        std::fs::write(course_dir.join("notes.txt"), "keep me").expect("notes");
        std::fs::write(course_dir.join("media/pic.png"), b"pic").expect("media");
        let player = m105_b1_fake_player(&scratch.join("fake-player"));

        let result = m105_b1_publish_cli(&course_path, &player, &course_dir, standard);
        let message = result.expect_err(&format!(
            "{label} publish into the course folder must be refused"
        ));
        assert!(
            message.contains("course folder"),
            "{label} refusal must say why: {message}"
        );
        assert_eq!(
            std::fs::read(&course_path).expect("course after"),
            HELLO_JSON.as_bytes(),
            "{label} publish must not touch course.json"
        );
        assert_eq!(
            std::fs::read_to_string(course_dir.join("index.html")).expect("index after"),
            "my own page"
        );
        assert_eq!(
            std::fs::read_to_string(course_dir.join("notes.txt")).expect("notes after"),
            "keep me"
        );
        assert!(course_dir.join("media/pic.png").is_file());
        assert!(!course_dir.join("review.html").exists());
        assert!(!course_dir.join("coursecraft-review.json").exists());
    }
}

#[test]
fn m105_b1_review_publish_into_old_package_folder_prunes_the_package() {
    let scratch = scratch_dir("m105-b1-review-over-package");
    let course_path = scratch.join("course.json");
    std::fs::write(&course_path, HELLO_JSON).expect("course");
    let player = m105_b1_fake_player(&scratch.join("fake-player"));
    let out_dir = scratch.join("out");

    let code = m105_b1_publish_cli(&course_path, &player, &out_dir, StandardArg::Web).expect("web");
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(out_dir.join("coursecraft-package.json").is_file());

    let code =
        m105_b1_publish_cli(&course_path, &player, &out_dir, StandardArg::Review).expect("review");
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(out_dir.join("review.html").is_file());
    assert!(out_dir.join("coursecraft-review.json").is_file());
    assert!(!out_dir.join("index.html").exists());
    assert!(!out_dir.join("course.json").exists());
    assert!(!out_dir.join("coursecraft-package.json").exists());
}

#[test]
fn m105_b1_legacy_review_folder_is_pruned_by_an_lms_publish() {
    let scratch = scratch_dir("m105-b1-legacy-review");
    let course_path = scratch.join("course.json");
    std::fs::write(&course_path, HELLO_JSON).expect("course");
    let player = scratch.join("fake-player");
    std::fs::create_dir_all(&player).expect("player dir");
    std::fs::write(player.join("index.html"), "<!doctype html><html></html>").expect("index");
    let out_dir = scratch.join("out");
    std::fs::create_dir_all(out_dir.join("media")).expect("review media");
    std::fs::write(out_dir.join("review.html"), "secret comments").expect("review html");
    std::fs::write(
        out_dir.join("README.txt"),
        "CourseCraft review copy\n=======================\n",
    )
    .expect("review readme");
    std::fs::write(out_dir.join("media/big.bin"), b"big").expect("review media file");

    let code =
        m105_b1_publish_cli(&course_path, &player, &out_dir, StandardArg::Scorm12).expect("scorm");
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(out_dir.join("imsmanifest.xml").is_file());
    // The review copy itself is gone (its comments must never ride along in
    // a learner package), but a legacy folder recorded no file list, so its
    // other files are left alone: only hashed player builds are pruned.
    assert!(!out_dir.join("review.html").exists());
    assert!(!out_dir.join("README.txt").exists());
    assert!(out_dir.join("media/big.bin").is_file());
}

#[test]
fn m105_b1_third_party_manifest_folder_without_course_json_is_not_pruned() {
    let scratch = scratch_dir("m105-b1-third-party-manifest");
    let course_path = scratch.join("course.json");
    std::fs::write(&course_path, HELLO_JSON).expect("course");
    let player = m105_b1_fake_player(&scratch.join("fake-player"));
    let out_dir = scratch.join("out");
    std::fs::create_dir_all(&out_dir).expect("out dir");
    std::fs::write(out_dir.join("imsmanifest.xml"), "<manifest/>").expect("third-party manifest");
    std::fs::write(out_dir.join("keep.txt"), "do not delete").expect("user file");

    let code =
        m105_b1_publish_cli(&course_path, &player, &out_dir, StandardArg::Review).expect("review");
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(
        std::fs::read_to_string(out_dir.join("keep.txt")).expect("keep.txt must remain"),
        "do not delete"
    );
}

#[test]
fn rel0190_f1_republish_into_nonempty_folder_keeps_unrelated_files() {
    let scratch = scratch_dir("rel0190-f1-shared-folder");
    let course_path = scratch.join("course.json");
    std::fs::write(&course_path, HELLO_JSON).expect("course");
    let player = m105_b1_fake_player(&scratch.join("fake-player"));
    let out_dir = scratch.join("shared");
    std::fs::create_dir_all(out_dir.join("subdir")).expect("subdir");
    std::fs::write(out_dir.join("important-notes.txt"), "notes").expect("notes");
    std::fs::write(out_dir.join("subdir/photo.jpg"), b"photo").expect("photo");

    for standard in [
        StandardArg::Review,
        StandardArg::Review,
        StandardArg::Web,
        StandardArg::Web,
    ] {
        let code = m105_b1_publish_cli(&course_path, &player, &out_dir, standard)
            .expect("republish into shared folder");
        assert_eq!(code, ExitCode::SUCCESS);
    }
    assert_eq!(
        std::fs::read_to_string(out_dir.join("important-notes.txt")).expect("notes after"),
        "notes",
        "an unrelated file in the publish folder must survive a republish"
    );
    assert_eq!(
        std::fs::read(out_dir.join("subdir/photo.jpg")).expect("photo after"),
        b"photo".to_vec(),
        "an unrelated subfolder file must survive a republish"
    );
}

#[test]
fn rel0190_f1_publish_into_project_media_folder_is_refused() {
    let scratch = scratch_dir("rel0190-f1-project-media");
    let proj = scratch.join("proj");
    std::fs::create_dir_all(proj.join("media")).expect("media dir");
    let course_path = proj.join("course.json");
    std::fs::write(&course_path, HELLO_JSON).expect("course");
    std::fs::write(proj.join("media/hero.png"), b"hero").expect("hero");
    let player = m105_b1_fake_player(&scratch.join("fake-player"));

    let result = m105_b1_publish_cli(
        &course_path,
        &player,
        &proj.join("media"),
        StandardArg::Review,
    );
    assert!(
        result.is_err(),
        "publishing into the project's media folder must be refused"
    );
    assert_eq!(
        std::fs::read(proj.join("media/hero.png")).expect("hero after"),
        b"hero".to_vec(),
        "the project's own media must not be deleted or overwritten"
    );
}

#[test]
fn rel0190_f1_missing_intermediate_dotdot_output_is_refused() {
    let scratch = scratch_dir("rel0190-f1-missing-dotdot");
    let course_dir = scratch.join("proj");
    std::fs::create_dir_all(&course_dir).expect("course dir");
    let course_path = course_dir.join("course.json");
    std::fs::write(&course_path, HELLO_JSON).expect("course");
    let player = m105_b1_fake_player(&scratch.join("fake-player"));
    let before = std::fs::read(&course_path).expect("course before");

    // Folder output through a not-yet-existing intermediate folder.
    let result = m105_b1_publish_cli(
        &course_path,
        &player,
        &course_dir.join("nonexistent/.."),
        StandardArg::Web,
    );
    assert!(
        result.is_err(),
        "publish into `nonexistent/..` (the course folder) must be refused"
    );
    assert_eq!(std::fs::read(&course_path).expect("course after"), before);

    // Comments export to a file through a missing intermediate folder.
    let csv_out = course_dir.join("nonexistent/../course.json");
    let result = crate::run_comments_export(course_path.clone(), csv_out);
    assert!(
        result.is_err(),
        "comments export through `nonexistent/..` must be refused"
    );
    assert_eq!(
        std::fs::read(&course_path).expect("course after export"),
        before,
        "course.json must stay byte-identical"
    );
}

#[cfg(unix)]
#[test]
fn rel0190_f1_publish_never_writes_through_links_in_the_output_folder() {
    // (a) A symlinked destination file.
    let scratch = scratch_dir("rel0190-f1-symlink-file");
    let course_path = scratch.join("course.json");
    std::fs::write(&course_path, HELLO_JSON).expect("course");
    let player = m105_b1_fake_player(&scratch.join("fake-player"));
    let out_dir = scratch.join("out");
    std::fs::create_dir_all(&out_dir).expect("out dir");
    std::os::unix::fs::symlink(&course_path, out_dir.join("review.html")).expect("symlink review");
    let before = std::fs::read(&course_path).expect("course before");
    let result = m105_b1_publish_cli(&course_path, &player, &out_dir, StandardArg::Review);
    assert!(
        result.is_err(),
        "publishing through a symlinked review.html must be refused"
    );
    assert_eq!(std::fs::read(&course_path).expect("course after"), before);

    // (b) A hardlinked destination file.
    let scratch = scratch_dir("rel0190-f1-hardlink-file");
    let course_path = scratch.join("course.json");
    std::fs::write(&course_path, HELLO_JSON).expect("course");
    let player = m105_b1_fake_player(&scratch.join("fake-player"));
    let out_dir = scratch.join("out");
    std::fs::create_dir_all(&out_dir).expect("out dir");
    std::fs::hard_link(&course_path, out_dir.join("review.html")).expect("hard link review");
    let before = std::fs::read(&course_path).expect("course before");
    let result = m105_b1_publish_cli(&course_path, &player, &out_dir, StandardArg::Review);
    assert!(
        result.is_err(),
        "publishing over a hard link to the course must be refused"
    );
    assert_eq!(std::fs::read(&course_path).expect("course after"), before);

    // (c) A symlinked media folder inside the output folder.
    let scratch = scratch_dir("rel0190-f1-symlink-media");
    let showcase = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase");
    let course_path = showcase.join("course.json");
    let player = m105_b1_fake_player(&scratch.join("fake-player"));
    let out_dir = scratch.join("out");
    std::fs::create_dir_all(&out_dir).expect("out dir");
    std::os::unix::fs::symlink(showcase.join("media"), out_dir.join("media"))
        .expect("symlink media");
    let banner = showcase.join("media/banner.png");
    let before = std::fs::read(&banner).expect("banner before");
    let result = m105_b1_publish_cli(&course_path, &player, &out_dir, StandardArg::Web);
    assert!(
        result.is_err(),
        "publishing through a symlinked media folder must be refused"
    );
    assert_eq!(std::fs::read(&banner).expect("banner after"), before);
}

#[test]
fn rel0190_f1_legacy_review_readme_with_crlf_is_recognised() {
    let scratch = scratch_dir("rel0190-f1-crlf-readme");
    let readme = scratch.join("README.txt");
    std::fs::write(
        &readme,
        b"CourseCraft review copy\r\n=======================\r\n",
    )
    .expect("crlf readme");
    assert!(
        crate::is_legacy_review_readme(&readme),
        "a CRLF review README must still be recognised as a review copy note"
    );
}

#[test]
fn rel0190_f1_legacy_folder_prunes_only_hashed_player_files() {
    let scratch = scratch_dir("rel0190-f1-legacy-folder");
    let course_path = scratch.join("course.json");
    std::fs::write(&course_path, HELLO_JSON).expect("course");
    let player = m105_b1_fake_player(&scratch.join("fake-player"));
    let out_dir = scratch.join("out");
    std::fs::create_dir_all(&out_dir).expect("out dir");
    // An old (0.18-style) marker with no recorded file list.
    std::fs::write(
        out_dir.join("coursecraft-package.json"),
        r#"{"standard":"web"}"#,
    )
    .expect("old marker");
    std::fs::write(
        out_dir.join("coursecraft-player-deadbeefcafebabe.js"),
        "old js",
    )
    .expect("old hashed js");
    std::fs::write(
        out_dir.join("coursecraft-player-deadbeefcafebabe_bg.wasm"),
        "old wasm",
    )
    .expect("old hashed wasm");
    std::fs::write(out_dir.join("keep.txt"), "keep me").expect("keep");
    std::fs::write(out_dir.join("index.html"), "old page").expect("old index");

    let code = m105_b1_publish_cli(&course_path, &player, &out_dir, StandardArg::Web)
        .expect("republish into legacy folder");
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(
        !out_dir
            .join("coursecraft-player-deadbeefcafebabe.js")
            .exists(),
        "the old hashed player script is stale and unmistakably ours, so it goes"
    );
    assert!(
        !out_dir
            .join("coursecraft-player-deadbeefcafebabe_bg.wasm")
            .exists(),
        "the old hashed player wasm is stale and unmistakably ours, so it goes"
    );
    assert_eq!(
        std::fs::read_to_string(out_dir.join("keep.txt")).expect("keep after"),
        "keep me",
        "without a recorded list nothing else in a legacy folder may be deleted"
    );
}

#[test]
fn rel0190_f1_learner_publish_removes_review_html_even_when_marker_omits_it() {
    let scratch = scratch_dir("rel0190-f1-review-omitted-from-marker");
    let course_path = scratch.join("course.json");
    std::fs::write(&course_path, HELLO_JSON).expect("course");
    let player = m105_b1_fake_player(&scratch.join("fake-player"));
    let out_dir = scratch.join("out");
    std::fs::create_dir_all(&out_dir).expect("out dir");
    std::fs::write(out_dir.join("review.html"), "secret review comments").expect("review html");
    std::fs::write(
        out_dir.join(coursecraft_publish::REVIEW_MARKER),
        r#"{"standard":"review","files":["coursecraft-review.json"]}"#,
    )
    .expect("review marker");

    let code = m105_b1_publish_cli(&course_path, &player, &out_dir, StandardArg::Web).expect("web");
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(
        std::fs::symlink_metadata(out_dir.join("review.html")).is_err(),
        "review.html must not survive in a learner package folder when the review marker omits it"
    );
    assert!(out_dir.join("coursecraft-package.json").is_file());
    assert!(out_dir.join("index.html").is_file());
}

#[cfg(unix)]
#[test]
fn rel0190_f1_learner_publish_refuses_symlinked_review_html_in_review_folder() {
    let scratch = scratch_dir("rel0190-f1-symlinked-review-html");
    let course_path = scratch.join("course.json");
    std::fs::write(&course_path, HELLO_JSON).expect("course");
    let player = m105_b1_fake_player(&scratch.join("fake-player"));
    let target = scratch.join("external-review.html");
    std::fs::write(&target, "secret review comments").expect("external review");
    let out_dir = scratch.join("out");
    std::fs::create_dir_all(&out_dir).expect("out dir");
    std::fs::write(
        out_dir.join(coursecraft_publish::REVIEW_MARKER),
        r#"{"standard":"review","files":["coursecraft-review.json","review.html"]}"#,
    )
    .expect("review marker");
    std::os::unix::fs::symlink(&target, out_dir.join("review.html")).expect("symlink review");

    let result = m105_b1_publish_cli(&course_path, &player, &out_dir, StandardArg::Web);
    assert!(
        result.is_err(),
        "learner publish must refuse when an old review.html symlink cannot be removed"
    );
    assert!(
        !out_dir.join("index.html").exists(),
        "no learner package files may be written beside a remaining review.html"
    );
    assert!(
        !out_dir.join("coursecraft-package.json").exists(),
        "no learner package marker may be written beside a remaining review.html"
    );
    assert_eq!(
        std::fs::read_to_string(&target).expect("target untouched"),
        "secret review comments"
    );
}

struct LocalMediaSource {
    dir: PathBuf,
}

impl MediaSource for LocalMediaSource {
    fn get(&self, src: &str) -> MediaFetch {
        match std::fs::read(self.dir.join(src)) {
            Ok(bytes) => MediaFetch::Ready(bytes.into()),
            Err(_) => MediaFetch::Missing,
        }
    }
}

#[test]
fn test_showcase_render_smoke_test() {
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase/course.json");
    let course_text = std::fs::read_to_string(&course_path).expect("read showcase course");
    let course = Course::from_json(&course_text).expect("parse course");
    let media = LocalMediaSource {
        dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase/media"),
    };

    let opts = RenderOptions {
        width: 1280,
        mode: RenderMode::Authoring,
        layers: Vec::new(),
        at_ms: None,
    };

    let slides: Vec<_> = course.slides().collect();
    assert!(!slides.is_empty(), "showcase should have slides");
    for slide in &slides {
        let img = render_slide_rgba(&course, &slide.id, &opts, &media)
            .unwrap_or_else(|e| panic!("rendering slide {:?} failed: {e}", slide.id));
        assert!(img.width > 0, "slide {:?} width > 0", slide.id);
        assert!(img.height > 0, "slide {:?} height > 0", slide.id);
        assert_eq!(
            img.pixels.len(),
            (img.width * img.height * 4) as usize,
            "slide {:?} rgba pixel buffer length",
            slide.id
        );
    }
}

const A11Y_CLEAN: &str = r#"{
  "schema_version": 1,
  "id": "clean",
  "title": "A clean course",
  "scenes": [{
    "id": "scene",
    "title": "Scene",
    "slides": [{ "id": "slide", "title": "A titled slide" }]
  }]
}"#;

const A11Y_BAD: &str = r#"{
  "schema_version": 1,
  "id": "bad",
  "title": "",
  "scenes": [{
    "id": "scene",
    "title": "Scene",
    "slides": [{
      "id": "slide",
      "title": "A titled slide",
      "objects": [{
        "id": "photo",
        "kind": { "type": "image", "src": "photo.png" },
        "frame": { "x": 0, "y": 0, "w": 200, "h": 200 }
      }]
    }]
  }]
}"#;

#[test]
fn cli_a11y_check_exit_codes_and_json_flag() {
    let dir = scratch_dir("test-cli-a11y");
    let clean = dir.join("clean.json");
    std::fs::write(&clean, A11Y_CLEAN).unwrap();
    let bad = dir.join("bad.json");
    std::fs::write(&bad, A11Y_BAD).unwrap();

    for json in [false, true] {
        let code = run(Cli {
            cmd: Cmd::A11yCheck {
                course: clean.clone(),
                json,
            },
        })
        .expect("clean course loads");
        assert_eq!(code, ExitCode::SUCCESS);

        let code = run(Cli {
            cmd: Cmd::A11yCheck {
                course: bad.clone(),
                json,
            },
        })
        .expect("bad course loads");
        assert_eq!(code, ExitCode::FAILURE);
    }

    assert!(
        run(Cli {
            cmd: Cmd::A11yCheck {
                course: dir.join("missing.json"),
                json: false,
            },
        })
        .is_err(),
        "a missing file is a load failure, not an audit error"
    );
}

#[test]
fn cli_a11y_check_accepts_a_ccraft_archive() {
    let dir = scratch_dir("test-cli-a11y-ccraft");
    let course = Course::from_json(A11Y_BAD).unwrap();
    let bytes = save_project::<&[u8]>(&course, &[]).expect("save project");
    let path = dir.join("bad.ccraft");
    std::fs::write(&path, bytes).unwrap();

    let code = run(Cli {
        cmd: Cmd::A11yCheck {
            course: path,
            json: true,
        },
    })
    .expect("ccraft loads");
    assert_eq!(code, ExitCode::FAILURE);
}

#[test]
fn cli_a11y_check_respects_checks_json_in_folder_and_bare_course_json() {
    let dir = scratch_dir("test-cli-a11y-checks-json");
    let folder = dir.join("proj.ccraft-folder");
    let mut course = Course::from_json(
        r#"{"schema_version":1,"id":"c","title":"Course","scenes":[{"id":"sc","title":"S","slides":[{"id":"s1","title":"One","objects":[{"id":"img1","kind":{"type":"image","src":"a.png","alt":""},"frame":{"x":10,"y":10,"w":100,"h":100}}]}]}]}"#,
    )
    .expect("course");
    let finding = course
        .audit()
        .findings
        .into_iter()
        .find(|f| f.check == "alt-text")
        .expect("alt-text finding");
    course
        .accepted_checks
        .push(coursecraft_course::accepted_check_for(&course, &finding));

    let mut record = coursecraft_format::FolderRecord::new();
    coursecraft_format::save_project_folder::<&[u8]>(&folder, &course, &[], &mut record)
        .expect("save folder");
    assert!(folder.join(coursecraft_course::CHECKS_FILE).is_file());

    let folder_code = run(Cli {
        cmd: Cmd::A11yCheck {
            course: folder.clone(),
            json: true,
        },
    })
    .expect("folder audit runs");
    assert_eq!(
        folder_code,
        ExitCode::SUCCESS,
        "accepted error in folder checks.json must not fail a11y-check"
    );

    let json_path = folder.join("course.json");
    let json_code = run(Cli {
        cmd: Cmd::A11yCheck {
            course: json_path.clone(),
            json: true,
        },
    })
    .expect("bare course.json audit runs");
    assert_eq!(
        json_code,
        ExitCode::SUCCESS,
        "accepted error in sibling checks.json must not fail a11y-check"
    );

    let loaded = crate::load_project_any(&json_path).expect("load_project_any bare course.json");
    assert_eq!(
        loaded.course.accepted_checks.len(),
        1,
        "load_project_any must read sibling checks.json for bare course.json"
    );
}

#[test]
fn cli_a11y_json_and_text_are_honest() {
    let course = Course::from_json(A11Y_BAD).unwrap();
    let report = course.audit();

    let json = crate::audit_json(&report).expect("serialise report");
    let value: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
    assert!(value["findings"].as_array().is_some_and(|a| !a.is_empty()));
    assert_eq!(value["manual_checks"].as_array().map(Vec::len), Some(7));

    let text = crate::audit_text(&course, &report);
    assert!(text.contains("Automated checks only. These still need a person:"));
    assert!(text.contains("WCAG 2.4.2"));
    assert!(text.contains("fix:"));
    let lower = text.to_ascii_lowercase();
    assert!(!lower.contains("compliant"));
    assert!(!lower.contains("passes wcag"));
    assert!(!lower.contains("accessible course"));
}

fn hello_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course/course.json")
}

fn translated_hello_xliff() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file original="course.json" datatype="plaintext" source-language="en" target-language="fr">
    <body>
      <trans-unit id="course/title" xml:space="preserve"><source>Workplace Safety Basics</source><target>Les bases de la sécurité au travail</target></trans-unit>
      <trans-unit id="slide/s-intro/title" xml:space="preserve"><source>Welcome</source><target>Bienvenue</target></trans-unit>
      <trans-unit id="slide/s-intro/object/btn-start/label" xml:space="preserve"><source>Start</source><target>Commencer</target></trans-unit>
    </body>
  </file>
</xliff>"#
}

#[test]
fn cli_export_xliff_writes_ids_and_leaves_the_input_untouched() {
    let dir = scratch_dir("cli-export-xliff");
    let course = hello_path();
    let before = std::fs::read_to_string(&course).expect("read input");
    let out = dir.join("hello.xlf");
    let code = run(Cli {
        cmd: Cmd::ExportXliff {
            course: course.clone(),
            target_language: "fr".to_owned(),
            format: "xliff".to_owned(),
            out: out.clone(),
        },
    })
    .expect("export xliff");
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(
        std::fs::read_to_string(&course).expect("read input after"),
        before,
        "input must not change"
    );
    let text = std::fs::read_to_string(&out).expect("read xlf");
    assert!(text.contains(r#"<trans-unit id="course/title""#));
    assert!(text.contains(r#"<trans-unit id="slide/s-intro/object/btn-start/label""#));
    assert!(text.contains(r#"target-language="fr""#));
}

#[test]
fn cli_import_xliff_writes_a_copy_and_preserves_the_language() {
    let dir = scratch_dir("cli-import-xliff");
    let course = hello_path();
    let before = std::fs::read_to_string(&course).expect("read input");
    let xliff = dir.join("fr.xlf");
    std::fs::write(&xliff, translated_hello_xliff()).expect("write xlf");
    let out = dir.join("translated.json");
    let code = run(Cli {
        cmd: Cmd::ImportXliff {
            course: course.clone(),
            xliff,
            language: None,
            out: out.clone(),
        },
    })
    .expect("import xliff");
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(
        std::fs::read_to_string(&course).expect("read input after"),
        before,
        "input must not change"
    );
    let translated = Course::from_json(&std::fs::read_to_string(&out).expect("read output"))
        .expect("valid translated course");
    let original = Course::from_json(&before).expect("valid source course");
    assert_eq!(translated.language, original.language);
    assert_eq!(translated.title, "Les bases de la sécurité au travail");
    assert_eq!(
        translated
            .slide("s-intro")
            .map(|slide| slide.title.as_str()),
        Some("Bienvenue")
    );
    assert_eq!(
        translated
            .slide("s-intro")
            .and_then(|slide| slide.objects.iter().find(|o| o.id == "btn-start"))
            .and_then(|object| match &object.kind {
                coursecraft_course::ObjectKind::Button { label, .. } => Some(label.as_str()),
                _ => None,
            }),
        Some("Commencer")
    );
}

#[test]
fn cli_import_xliff_exits_one_when_a_source_changed() {
    let dir = scratch_dir("cli-import-xliff-stale");
    let course = hello_path();
    let xliff = dir.join("stale.xlf");
    std::fs::write(
        &xliff,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file original="course.json" datatype="plaintext" source-language="en" target-language="fr">
    <body>
      <trans-unit id="course/title"><source>Old title</source><target>Vieux titre</target></trans-unit>
    </body>
  </file>
</xliff>"#,
    )
    .expect("write xlf");
    let out = dir.join("translated.json");
    let code = run(Cli {
        cmd: Cmd::ImportXliff {
            course,
            xliff,
            language: None,
            out,
        },
    })
    .expect("import runs");
    assert_eq!(code, ExitCode::from(1));
}

#[test]
fn cli_import_xliff_error_names_the_unit() {
    let dir = scratch_dir("cli-import-xliff-bad-unit");
    let mut session = coursecraft_engine::Session::blank("Fill in");
    session
        .execute(
            "question.set",
            &serde_json::json!({
                "slide": "slide1",
                "question": { "kind": "fill_in", "prompt": "Q?", "choices": [], "accepted": ["a"] }
            }),
        )
        .expect("set question");
    let course_path = dir.join("course.json");
    std::fs::write(&course_path, session.course.to_json().expect("json")).expect("write course");
    let targets = std::collections::BTreeMap::from([(
        "slide/slide1/question/accepted/0".to_owned(),
        "a".repeat(600),
    )]);
    let xml =
        coursecraft_format::xliff::fill_xliff(&session.course, "fr", &targets).expect("xliff");
    let xliff = dir.join("bad.xlf");
    std::fs::write(&xliff, xml).expect("write xlf");
    let out = dir.join("translated.json");
    let err = run(Cli {
        cmd: Cmd::ImportXliff {
            course: course_path,
            xliff,
            language: None,
            out: out.clone(),
        },
    })
    .expect_err("an invalid translation fails");
    assert!(
        err.contains("(unit slide/slide1/question/accepted/0)"),
        "{err}"
    );
    assert!(!out.exists());
}

#[test]
fn cli_import_xliff_keeps_media_in_a_ccraft() {
    let dir = scratch_dir("cli-import-xliff-ccraft");
    let course = Course::from_json(HELLO_JSON).expect("valid course");
    let media = vec![("pic.png".to_owned(), vec![1u8, 2, 3, 4])];
    let ccraft_bytes = save_project(&course, &media).expect("save project");
    let input = dir.join("input.ccraft");
    std::fs::write(&input, &ccraft_bytes).expect("write ccraft");
    let xliff = dir.join("fr.xlf");
    std::fs::write(&xliff, translated_hello_xliff()).expect("write xlf");
    let out = dir.join("output.ccraft");
    let code = run(Cli {
        cmd: Cmd::ImportXliff {
            course: input.clone(),
            xliff,
            language: None,
            out: out.clone(),
        },
    })
    .expect("import ccraft");
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(std::fs::read(&input).expect("input bytes"), ccraft_bytes);
    let project = open_project(&std::fs::read(&out).expect("read output")).expect("open output");
    assert_eq!(project.course.title, "Les bases de la sécurité au travail");
    assert_eq!(project.media, media);
}

fn pseudo(text: &str) -> String {
    format!("[xx]{text}[/xx]")
}

#[test]
fn pseudo_translated_showcase_simulates_the_same_way() {
    let course = Course::from_json(SHOWCASE_JSON).expect("valid showcase");
    let xml = coursecraft_format::xliff::export_xliff(&course, "fr").expect("export");
    let mut doc = coursecraft_format::xliff::parse_xliff(xml.as_bytes()).expect("parse");
    for unit in &mut doc.units {
        unit.target = Some(coursecraft_format::xliff::ParsedText {
            segments: unit
                .source
                .segments
                .iter()
                .map(|segment| coursecraft_format::xliff::TextSegment {
                    text: pseudo(&segment.text),
                    run: segment.run,
                })
                .collect(),
        });
    }
    let (translated, report) = coursecraft_format::xliff::apply_xliff(&course, &doc);
    assert_eq!(report.applied, doc.units.len());
    assert!(
        translated
            .validate()
            .iter()
            .all(|issue| issue.severity != coursecraft_course::Severity::Error)
    );

    let accepted = translated
        .slides()
        .find_map(|slide| {
            slide
                .question
                .as_ref()
                .filter(|q| q.kind == coursecraft_course::QuestionKind::FillIn)
                .and_then(|q| q.accepted.first())
                .cloned()
        })
        .expect("showcase has a fill-in answer");
    let inputs: Vec<Input> = serde_json::from_str(SHOWCASE_INPUTS).expect("inputs");
    let mut translated_inputs = inputs.clone();
    for input in &mut translated_inputs {
        if let Input::TextEntered { text } = input {
            *text = accepted.clone();
        }
    }

    let effects = |model: &Course, inputs: &[Input]| -> Vec<Effect> {
        let mut player = Player::new(model).expect("valid player");
        let mut out = Vec::new();
        for input in inputs {
            out.extend(player.handle(input));
        }
        out
    };
    let before = effects(&course, &inputs);
    let after = effects(&translated, &translated_inputs);
    let normalise = |list: Vec<Effect>| -> Vec<Effect> {
        list.into_iter()
            .map(|effect| match effect {
                Effect::TextEntryChanged { .. } => Effect::TextEntryChanged {
                    text: String::new(),
                },
                other => other,
            })
            .collect()
    };
    assert_eq!(normalise(before), normalise(after));
}

#[test]
fn a_filled_hello_course_simulates_the_same_way() {
    let course = Course::from_json(HELLO_JSON).expect("valid hello-course");
    let units = coursecraft_format::xliff::translation_units(&course, "fr");
    let targets: std::collections::BTreeMap<String, String> = units
        .into_iter()
        .map(|unit| (unit.id, format!("[fr] {}", unit.source)))
        .collect();
    let xml = coursecraft_format::xliff::fill_xliff(&course, "fr", &targets).expect("fill");
    let doc = coursecraft_format::xliff::parse_xliff(xml.as_bytes()).expect("parse filled");
    let (translated, report) = coursecraft_format::xliff::apply_xliff(&course, &doc);
    assert_eq!(report.applied, targets.len());
    assert!(report.source_changed.is_empty());

    let inputs: Vec<Input> = serde_json::from_str(HELLO_INPUTS).expect("inputs");
    let effects = |model: &Course| -> Vec<Effect> {
        let mut player = Player::new(model).expect("valid player");
        let mut out = Vec::new();
        for input in &inputs {
            out.extend(player.handle(input));
        }
        out
    };
    let before = effects(&course);
    let after = effects(&translated);
    let normalise = |list: Vec<Effect>| -> Vec<Effect> {
        list.into_iter()
            .map(|effect| match effect {
                Effect::TextEntryChanged { .. } => Effect::TextEntryChanged {
                    text: String::new(),
                },
                other => other,
            })
            .collect()
    };
    assert_eq!(normalise(before), normalise(after));
}

/// `docs/cli.md` is what agents read, so every engine command must be listed there.
#[test]
fn cli_guide_lists_every_engine_command() {
    let guide = include_str!("../../../docs/cli.md");
    let missing: Vec<&str> = coursecraft_engine::registry()
        .iter()
        .map(|c| c.id)
        .filter(|id| {
            !guide
                .lines()
                .any(|l| l.split_whitespace().next() == Some(*id))
        })
        .collect();
    assert!(missing.is_empty(), "add to docs/cli.md: {missing:?}");
}

#[test]
fn simulate_accepts_the_new_interaction_inputs_and_reports_their_effects() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "new-inputs",
            "title": "New inputs",
            "variables": [
                { "name": "key_hits", "value": 0.0 },
                { "name": "drops", "value": 0.0 }
            ],
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "objects": [
                        { "id": "card", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                          "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 },
                          "drag": { "targets": ["bin"] } },
                        { "id": "bin", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                          "frame": { "x": 200.0, "y": 0.0, "w": 80.0, "h": 80.0 } }
                    ],
                    "triggers": [
                        { "action": { "action": "set_variable", "variable": "key_hits", "value": 1 },
                          "when": { "event": "key_pressed", "key": "a" } },
                        { "action": { "action": "set_variable", "variable": "drops", "value": 1 },
                          "when": { "event": "dropped_on", "object": "card", "target": "bin" } }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");
    let inputs: Vec<Input> = serde_json::from_str(
        r#"[
            { "input": "start" },
            { "input": "focus_changed", "object": null },
            { "input": "key_pressed", "key": "a" },
            { "input": "object_dropped", "object": "card", "x": 210.0, "y": 10.0 }
        ]"#,
    )
    .expect("the new inputs parse");
    let mut player = Player::new(&course).expect("player");
    let mut effects = Vec::new();
    for input in &inputs {
        effects.extend(player.handle(input));
    }
    assert_eq!(
        player.variable("key_hits"),
        Some(&coursecraft_course::Value::Number(1.0))
    );
    assert_eq!(
        player.variable("drops"),
        Some(&coursecraft_course::Value::Number(1.0))
    );
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::ObjectDropped { object, target }
            if object == "card" && target == "bin"
    )));
}

#[test]
fn simulate_drives_timers_with_clock_ticks_and_prints_their_effects() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "timer-simulate",
            "title": "Timer simulate",
            "variables": [{ "name": "ended", "value": 0.0 }],
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 60000,
                    "objects": [
                        { "id": "t1", "kind": { "type": "timer", "duration_ms": 3000 },
                          "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 60.0 } }
                    ],
                    "triggers": [
                        { "action": { "action": "set_variable", "variable": "ended", "value": 1 },
                          "when": { "event": "timer_ends", "timer": "t1" } }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");
    // The same inputs a `simulate` script drives: start, then clock ticks.
    let inputs: Vec<Input> = serde_json::from_str(
        r#"[
            { "input": "start" },
            { "input": "tick", "ms": 1000 },
            { "input": "tick", "ms": 1000 },
            { "input": "tick", "ms": 2000 }
        ]"#,
    )
    .expect("tick inputs parse");
    let mut player = Player::new(&course).expect("player");
    let mut effects = Vec::new();
    for input in &inputs {
        effects.extend(player.handle(input));
    }
    // `simulate` prints these effects as JSON like any other effect.
    let printed = serde_json::to_value(&effects).expect("effects serialise");
    let names: Vec<&str> = printed
        .as_array()
        .expect("effects array")
        .iter()
        .filter_map(|effect| effect["effect"].as_str())
        .collect();
    assert!(names.contains(&"timer_started"), "{printed}");
    assert!(names.contains(&"timer_ended"), "{printed}");
    assert_eq!(
        player.variable("ended"),
        Some(&coursecraft_course::Value::Number(1.0))
    );
    assert_eq!(player.timer_remaining_ms("t1"), Some(0));
}

#[test]
fn simulate_an_inserted_question_cue_pauses_shows_the_layer_and_resumes() {
    let mut session = coursecraft_engine::Session::blank("Cue question");
    let video = session
        .execute(
            "object.add",
            &serde_json::json!({
                "slide": "slide1",
                "kind": { "type": "video", "src": "clip.mp4", "autoplay": true },
                "frame": { "x": 40.0, "y": 40.0, "w": 480.0, "h": 270.0 }
            }),
        )
        .expect("object.add")["id"]
        .as_str()
        .expect("video id")
        .to_owned();
    let result = session
        .execute(
            "video.add_question_cue",
            &serde_json::json!({ "slide": "slide1", "object": video, "at_ms": 1000 }),
        )
        .expect("video.add_question_cue");
    let cue = result["cue"].as_str().expect("cue").to_owned();
    let layer = result["layer"].as_str().expect("layer").to_owned();
    let continue_id = result["continue"].as_str().expect("continue").to_owned();

    let mut player = Player::new(&session.course).expect("player");
    let start = player.handle(&Input::Start);
    assert!(start.iter().any(|effect| matches!(
        effect,
        Effect::Media {
            object,
            op: coursecraft_logic::MediaOp::Play
        } if object == &video
    )));

    let at_cue = player.handle(&Input::MediaTime {
        object: video.clone(),
        at_ms: 1000.0,
        duration_ms: None,
        since_ms: None,
    });
    assert!(at_cue.iter().any(|effect| matches!(
        effect,
        Effect::CueReached { object, cue: c } if object == &video && c == &cue
    )));
    assert!(at_cue.iter().any(|effect| matches!(
        effect,
        Effect::Media {
            object,
            op: coursecraft_logic::MediaOp::Pause
        } if object == &video
    )));
    assert!(at_cue.iter().any(|effect| matches!(
        effect,
        Effect::LayerShown { layer: l } if l == &layer
    )));
    assert_eq!(player.state().visible_layers, vec![layer.clone()]);

    let resumed = player.handle(&Input::Click {
        object: continue_id,
    });
    assert!(
        resumed
            .iter()
            .any(|effect| matches!(effect, Effect::LayerHidden { layer: l } if l == &layer))
    );
    assert!(resumed.iter().any(|effect| matches!(
        effect,
        Effect::Media {
            object,
            op: coursecraft_logic::MediaOp::Play
        } if object == &video
    )));
    assert!(player.state().visible_layers.is_empty());
    assert!(player.is_media_playing(&video));
}

#[test]
fn export_mp4_parses_its_arguments() {
    use clap::Parser as _;

    let cli = Cli::parse_from([
        "coursecraft-cli",
        "export-mp4",
        "examples/hello-course",
        "-o",
        "out.mp4",
        "--width",
        "1920",
        "--fps",
        "24",
    ]);
    match cli.cmd {
        Cmd::ExportMp4 {
            course,
            out,
            width,
            fps,
            captions,
            replace_captions,
        } => {
            assert_eq!(captions, crate::CaptionArg::None);
            assert!(!replace_captions);
            assert_eq!(course, PathBuf::from("examples/hello-course"));
            assert_eq!(out, PathBuf::from("out.mp4"));
            assert_eq!(width, 1920);
            assert_eq!(fps, 24);
        }
        _ => panic!("expected export-mp4"),
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn export_mp4_writes_a_video_and_prints_a_report() {
    let dir = scratch_dir("test-cli-export-mp4");
    let out = dir.join("hello.mp4");
    let course = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course");
    let (code, json) =
        crate::run_export_mp4(course, out.clone(), 640, 10, Default::default(), false)
            .expect("run export-mp4");
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(out.exists(), "the video is written");

    let json = json.expect("a report on success");
    let report: serde_json::Value = serde_json::from_str(&json).expect("valid report JSON");
    assert!(report["duration_ms"].is_u64(), "{report}");
    assert!(report["frames"].is_u64(), "{report}");
    assert!(report["skipped_questions"].is_array(), "{report}");
    assert!(report["branch_slides"].is_array(), "{report}");
    assert!(report["warnings"].is_array(), "{report}");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn export_mp4_bad_output_directory_exits_two() {
    let dir = scratch_dir("test-cli-export-mp4-bad-out");
    let blocker = dir.join("blocked");
    std::fs::write(&blocker, b"not a directory").expect("write blocker");
    let out = blocker.join("out.mp4");
    let course = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course");
    assert!(
        crate::run_export_mp4(course, out, 640, 10, Default::default(), false).is_err(),
        "bad output directory I/O failure should return Err (exit code 2)"
    );
}

#[test]
fn export_docx_writes_a_zip_file() {
    let dir = scratch_dir("test-cli-export-docx");
    let out = dir.join("hello.docx");
    let course = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course");
    let code = crate::run_export_docx(
        course,
        out.clone(),
        crate::review_options(false, false, false, 800, Default::default()),
    )
    .expect("run export-docx");
    assert_eq!(code, ExitCode::SUCCESS);
    let bytes = std::fs::read(&out).expect("read the exported Word document");
    assert!(bytes.starts_with(b"PK"), "the file starts with PK");
}

#[test]
fn export_pdf_writes_a_pdf_file() {
    let dir = scratch_dir("test-cli-export-pdf");
    let out = dir.join("hello.pdf");
    let course = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course");
    let code = crate::run_export_pdf(
        course,
        out.clone(),
        crate::review_options(false, false, false, 800, Default::default()),
    )
    .expect("run export-pdf");
    assert_eq!(code, ExitCode::SUCCESS);
    let bytes = std::fs::read(&out).expect("read the exported PDF");
    assert!(bytes.starts_with(b"%PDF"), "the file starts with %PDF");
}

// ---------------------------------------------------------------- diff

fn diff_code(a: &Path, b: &Path, json: bool) -> Result<ExitCode, String> {
    run(Cli {
        cmd: Cmd::Diff {
            a: a.to_path_buf(),
            b: b.to_path_buf(),
            json,
        },
    })
}

#[test]
fn diff_exit_codes_are_0_same_1_different_2_error() {
    let dir = scratch_dir("test-cli-diff");
    let a = dir.join("a.json");
    let b = dir.join("b.json");
    std::fs::write(&a, HELLO_JSON).expect("write a");
    std::fs::write(&b, HELLO_JSON.replace("Workplace Safety Basics", "Safety")).expect("write b");

    assert_eq!(diff_code(&a, &a, false), Ok(ExitCode::SUCCESS));
    assert_eq!(diff_code(&a, &b, false), Ok(ExitCode::FAILURE));
    assert!(diff_code(&a, &dir.join("missing.json"), false).is_err());
    let (same, differs) = crate::diff_output(&a, &a, false).expect("diff");
    assert_eq!((same.as_str(), differs), ("No differences.", false));

    let (text, differs) = crate::diff_output(&a, &b, false).expect("diff");
    assert!(differs);
    assert!(
        text.contains("Slide \"Welcome\": text of \"title\" changed from \"Workplace Safety Basics\" to \"Safety\""),
        "{text}"
    );
}

#[test]
fn diff_json_parses_and_a_newer_course_is_refused_plainly() {
    let dir = scratch_dir("test-cli-diff-json");
    let a = dir.join("a.json");
    let b = dir.join("b.json");
    std::fs::write(&a, HELLO_JSON).expect("write a");
    std::fs::write(&b, HELLO_JSON.replace("Welcome", "Hello")).expect("write b");
    let (text, differs) = crate::diff_output(&a, &b, true).expect("diff");
    assert!(differs);
    let parsed: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(parsed[0]["kind"], "renamed");
    let (empty, differs) = crate::diff_output(&a, &a, true).expect("diff");
    assert!(!differs);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&empty).expect("json"),
        serde_json::json!([])
    );

    let newer = dir.join("newer.json");
    std::fs::write(
        &newer,
        HELLO_JSON.replace("\"schema_version\": 1", "\"schema_version\": 7"),
    )
    .expect("write newer");
    let error = crate::diff_output(&a, &newer, false).expect_err("newer refused");
    assert!(error.contains("newer CourseCraft"), "{error}");
}

#[test]
fn diff_compares_media_in_ccraft_and_folders() {
    let dir = scratch_dir("test-cli-diff-media");
    let course = Course::from_json(HELLO_JSON).expect("hello");
    let one = dir.join("one.ccraft");
    let two = dir.join("two.ccraft");
    std::fs::write(
        &one,
        save_project(
            &course,
            &[("a.png".into(), vec![1]), ("b.png".into(), vec![2])],
        )
        .expect("save"),
    )
    .expect("write");
    std::fs::write(
        &two,
        save_project(
            &course,
            &[("b.png".into(), vec![3]), ("c.png".into(), vec![4])],
        )
        .expect("save"),
    )
    .expect("write");
    let (text, differs) = crate::diff_output(&one, &two, false).expect("diff");
    assert!(differs);
    assert!(text.contains("media file \"a.png\" removed"), "{text}");
    assert!(
        text.contains("media file \"b.png\" has different content"),
        "{text}"
    );
    assert!(text.contains("media file \"c.png\" added"), "{text}");

    let folder = dir.join("folder");
    std::fs::create_dir_all(folder.join("media")).expect("mkdir");
    std::fs::write(folder.join("course.json"), HELLO_JSON).expect("write");
    std::fs::write(folder.join("media/b.png"), [2]).expect("write");
    std::fs::write(folder.join("media/a.png"), [1]).expect("write");
    let (text, differs) = crate::diff_output(&one, &folder, false).expect("diff");
    assert!(!differs, "{text}");
}

// ---------------------------------------------------------------- folders

fn sample_media() -> Vec<(String, Vec<u8>)> {
    vec![
        ("img/a.png".to_owned(), vec![0x89, b'P', b'N', b'G', 1, 2]),
        ("fonts/f.ttf".to_owned(), b"font".to_vec()),
    ]
}

fn read_tree(dir: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, base: &Path, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).expect("read dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                walk(&path, base, out);
            } else {
                let rel = path.strip_prefix(base).expect("prefix");
                out.insert(
                    rel.to_string_lossy().replace('\\', "/"),
                    std::fs::read(&path).expect("read"),
                );
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

#[test]
fn unpack_then_pack_then_unpack_is_byte_identical() {
    let dir = scratch_dir("test-cli-pack");
    let course = Course::from_json(HELLO_JSON).expect("hello");
    let original = dir.join("a.ccraft");
    std::fs::write(
        &original,
        save_project(&course, &sample_media()).expect("save"),
    )
    .expect("write");

    let first = dir.join("first.ccraft-folder");
    let code = run(Cli {
        cmd: Cmd::Unpack {
            archive: original,
            out: first.clone(),
        },
    })
    .expect("unpack");
    assert_eq!(code, ExitCode::SUCCESS);
    let packed = dir.join("b.ccraft");
    let _ = run(Cli {
        cmd: Cmd::Pack {
            folder: first.clone(),
            out: packed.clone(),
        },
    })
    .expect("pack");
    let second = dir.join("second.ccraft-folder");
    let _ = run(Cli {
        cmd: Cmd::Unpack {
            archive: packed,
            out: second.clone(),
        },
    })
    .expect("unpack again");

    let tree = read_tree(&first);
    assert_eq!(tree, read_tree(&second));
    let names: Vec<&str> = tree.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        ["course.json", "media/fonts/f.ttf", "media/img/a.png"]
    );
    assert_eq!(tree["media/img/a.png"], sample_media()[0].1);
    assert_eq!(
        tree["course.json"],
        format!("{}\n", course.to_json().expect("json")).into_bytes()
    );
}

#[test]
fn unpack_refuses_a_folder_that_has_files_in_it() {
    let dir = scratch_dir("test-cli-unpack-busy");
    let course = Course::from_json(HELLO_JSON).expect("hello");
    let archive = dir.join("a.ccraft");
    std::fs::write(&archive, save_project::<&[u8]>(&course, &[]).expect("save")).expect("write");
    let out = dir.join("busy");
    std::fs::create_dir_all(&out).expect("mkdir");
    std::fs::write(out.join("mine.txt"), "keep").expect("write");
    let error = run(Cli {
        cmd: Cmd::Unpack {
            archive,
            out: out.clone(),
        },
    })
    .expect_err("refused");
    assert!(error.contains("must not exist or must be empty"), "{error}");
    assert!(out.join("mine.txt").is_file());
}

#[test]
fn every_command_accepts_a_project_folder() {
    let dir = scratch_dir("test-cli-folder-everywhere");
    let course = Course::from_json(HELLO_JSON).expect("hello");
    let folder = dir.join("p.ccraft-folder");
    coursecraft_format::save_project_folder(
        &folder,
        &course,
        &sample_media(),
        &mut coursecraft_format::FolderRecord::new(),
    )
    .expect("save folder");

    assert_eq!(
        run(Cli {
            cmd: Cmd::Validate {
                course: folder.clone(),
                json: false,
            }
        }),
        Ok(ExitCode::SUCCESS)
    );
    assert!(
        run(Cli {
            cmd: Cmd::A11yCheck {
                course: folder.clone(),
                json: true
            }
        })
        .is_ok()
    );
    let single = dir.join("single.json");
    std::fs::write(&single, HELLO_JSON).expect("write");
    assert_eq!(diff_code(&folder, &single, false), Ok(ExitCode::SUCCESS));
    let (text, _) = crate::diff_output(&folder, &single, false).expect("diff");
    assert_eq!(text, "No differences.");

    let loaded = crate::load_project_any(&folder).expect("load folder");
    assert_eq!(loaded.media.len(), 2);
    assert_eq!(loaded.course, course);
}

#[test]
fn import_questions_adds_a_bank_from_the_template() {
    let dir = scratch_dir("import_questions");
    let course = dir.join("course.json");
    std::fs::write(&course, HELLO_JSON).unwrap();
    let out = dir.join("out.json");
    let csv = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/questions.csv");
    let cli = Cli {
        cmd: Cmd::ImportQuestions {
            course,
            csv,
            out: out.clone(),
            bank: Some("Imported".to_owned()),
        },
    };
    let _ = run(cli).expect("import");
    let imported = Course::from_json(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let bank = imported
        .banks
        .iter()
        .find(|b| b.title == "Imported")
        .unwrap();
    assert_eq!(bank.slides.len(), 4);
}

#[test]
fn healthy_habits_pass_inputs_visit_every_slide_and_score_full_marks() {
    let course = Course::from_json(include_str!("../../../examples/healthy-habits/course.json"))
        .expect("valid Healthy Habits course");
    let inputs: Vec<Input> = serde_json::from_str(include_str!(
        "../../../examples/healthy-habits/pass.inputs.json"
    ))
    .expect("inputs");
    let mut player = Player::new(&course).expect("valid player");
    let mut effects = Vec::new();
    for input in &inputs {
        effects.extend(player.handle(input));
    }
    let warnings: Vec<&Effect> = effects
        .iter()
        .filter(|e| matches!(e, Effect::Warning { .. }))
        .collect();
    assert!(warnings.is_empty(), "{warnings:?}");
    let entered: std::collections::HashSet<&str> = effects
        .iter()
        .filter_map(|e| match e {
            Effect::SlideEntered { slide } => Some(slide.as_str()),
            _ => None,
        })
        .collect();
    let lightbox_only = ["bonus"];
    for slide in course.slides() {
        // A draw slide is replaced by a question from its bank.
        if !lightbox_only.contains(&slide.id.as_str()) && slide.draw.is_none() {
            assert!(
                entered.contains(slide.id.as_str()),
                "never entered {}",
                slide.id
            );
        }
    }
    assert!(
        entered.iter().any(|id| id.starts_with("bank_q")),
        "the random draw should enter a bank question"
    );
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::Score { percent, .. } if *percent == 100)),
        "expected a 100% score"
    );
}

#[test]
fn test_cli_simulate_strict_fails_on_warning() {
    let scratch = scratch_dir("test-cli-simulate-strict");
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course/course.json");
    let inputs_path = scratch.join("warn.inputs.json");
    std::fs::write(
        &inputs_path,
        r#"[{"input": "start"}, {"input": "click", "object": "no_such_object"}]"#,
    )
    .expect("write inputs");

    let non_strict = run(Cli {
        cmd: Cmd::Simulate {
            course: course_path.clone(),
            inputs: inputs_path.clone(),
            seed: 0,
            strict: false,
        },
    })
    .expect("simulate without strict");
    assert_eq!(non_strict, ExitCode::SUCCESS);

    let strict = run(Cli {
        cmd: Cmd::Simulate {
            course: course_path,
            inputs: inputs_path,
            seed: 0,
            strict: true,
        },
    })
    .expect("simulate with strict");
    assert_eq!(strict, ExitCode::FAILURE);
}

#[test]
fn test_cli_validate_explains_non_course_files() {
    let scratch = scratch_dir("test-cli-validate-hints");

    let script_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/hello-course/build.script.json");
    let script_err = run(Cli {
        cmd: Cmd::Validate {
            course: script_path,
            json: false,
        },
    })
    .expect_err("build script should fail validate");
    assert_eq!(
        script_err,
        "This looks like a build script, not a course. Use `coursecraft-cli run`."
    );

    let inputs_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/hello-course/pass.inputs.json");
    let inputs_err = run(Cli {
        cmd: Cmd::Validate {
            course: inputs_path,
            json: false,
        },
    })
    .expect_err("inputs json should fail validate");
    assert_eq!(
        inputs_err,
        "This looks like a simulate inputs file, not a course. Use `coursecraft-cli simulate`."
    );

    let csv_path = scratch.join("questions.csv");
    std::fs::write(&csv_path, "question,a,b\n1+1?,2,3\n").expect("write csv");
    let csv_err = run(Cli {
        cmd: Cmd::Validate {
            course: csv_path,
            json: false,
        },
    })
    .expect_err("csv should fail validate");
    assert_eq!(
        csv_err,
        "This looks like a CSV file, not a course. Use `coursecraft-cli import-questions`."
    );
}

#[test]
fn test_cli_publish_missing_player_mentions_build_player() {
    let scratch = scratch_dir("test-cli-publish-no-player");
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course/course.json");
    let out_zip = scratch.join("out.zip");

    let res = run(Cli {
        cmd: Cmd::Publish {
            course: course_path,
            player: None,
            out: Some(out_zip),
            out_dir: None,
            standard: StandardArg::Scorm12,
            language: None,
            each_language: false,
        },
    });
    if !crate::is_valid_player_dir(Path::new("target/player-dist")) {
        let err = res.expect_err("publish without player-dist should fail");
        assert!(
            err.contains("cargo xtask build-player"),
            "unexpected error: {err}"
        );
    } else {
        assert!(res.is_ok());
    }
}

#[test]
fn test_resolve_player_dir_ignores_incomplete_player_dist() {
    let scratch = scratch_dir("test-resolve-player-incomplete");
    let broken = scratch.join("target/player-dist");
    std::fs::create_dir_all(&broken).expect("mkdir");
    std::fs::write(broken.join("course.json"), "{}").expect("write course.json");

    let err = crate::resolve_player_dir_in(None, &scratch, None)
        .expect_err("incomplete target/player-dist must be skipped");
    assert!(
        err.contains("cargo xtask build-player"),
        "unexpected error: {err}"
    );
    assert!(
        err.contains("--player"),
        "error should mention --player: {err}"
    );
}

// ---------------------------------------------------------------- bug hunt (M24, second pass)

fn write_inputs(name: &str, body: &str) -> PathBuf {
    let scratch = scratch_dir(name);
    let path = scratch.join("inputs.json");
    std::fs::write(&path, body).expect("write inputs");
    path
}

#[test]
fn simulate_strict_clean_hello_run_exits_zero() {
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course/course.json");
    let inputs_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/hello-course/pass.inputs.json");
    let code = run(Cli {
        cmd: Cmd::Simulate {
            course: course_path,
            inputs: inputs_path,
            seed: 0,
            strict: true,
        },
    })
    .expect("strict simulate");
    assert_eq!(code, ExitCode::SUCCESS, "a clean run passes --strict");
}

#[test]
fn simulate_strict_click_on_an_object_not_on_screen_fails() {
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course/course.json");
    // about-panel lives on the "about" layer, which is hidden until btn-about is clicked.
    let inputs_path = write_inputs(
        "test-cli-strict-hidden",
        r#"[{"input": "start"}, {"input": "click", "object": "about-panel"}]"#,
    );
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_simulate(&course_path, &inputs_path, 0, true, &mut out, &mut err)
        .expect("strict simulate");
    assert_eq!(
        code,
        ExitCode::FAILURE,
        "a warning in --strict exits non-zero"
    );
    let stderr = String::from_utf8(err).expect("utf8 stderr");
    assert!(
        stderr.starts_with("simulate --strict: 1 runtime warning(s); first: "),
        "expected plain-text summary on stderr, got: {stderr:?}"
    );
    assert!(
        stderr.contains("about-panel"),
        "expected first warning message in stderr, got: {stderr:?}"
    );
}

#[test]
fn m31_18_simulate_last_visited_after_bank_redraw_does_not_loop() {
    let bank_slides: Vec<serde_json::Value> = (1..=6)
        .map(|i| {
            serde_json::json!({
                "id": format!("bq{i}"),
                "title": format!("BQ{i}"),
                "question": {
                    "kind": "multiple_choice",
                    "prompt": "Pick one",
                    "choices": [
                        { "id": "a", "text": "A" },
                        { "id": "b", "text": "B", "correct": true }
                    ],
                    "attempts": 1
                },
                "objects": [{
                    "id": "btn-back",
                    "kind": { "type": "button", "label": "Back" },
                    "frame": { "x": 0.0, "y": 100.0, "w": 80.0, "h": 40.0 }
                }],
                "triggers": [{
                    "action": { "action": "jump_to_slide", "target": "last_visited" },
                    "when": { "event": "click", "object": "btn-back" }
                }]
            })
        })
        .collect();
    let course_json = serde_json::json!({
        "schema_version": 1,
        "id": "m31-18-last-visited",
        "title": "M31-18 Last Visited",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [
                {
                    "id": "s-intro",
                    "title": "Intro",
                    "objects": [{
                        "id": "btn-back",
                        "kind": { "type": "button", "label": "Back" },
                        "frame": { "x": 0.0, "y": 100.0, "w": 80.0, "h": 40.0 }
                    }],
                    "triggers": [{
                        "action": { "action": "jump_to_slide", "target": "last_visited" },
                        "when": { "event": "click", "object": "btn-back" }
                    }]
                },
                { "id": "s-draw", "title": "Draw", "draw": { "bank": "bank1", "count": 2 } },
                {
                    "id": "s-results",
                    "title": "Results",
                    "objects": [
                        {
                            "id": "btn-retry",
                            "kind": { "type": "button", "label": "Retry" },
                            "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 40.0 }
                        },
                        {
                            "id": "btn-back",
                            "kind": { "type": "button", "label": "Back" },
                            "frame": { "x": 0.0, "y": 100.0, "w": 80.0, "h": 40.0 }
                        }
                    ],
                    "triggers": [
                        {
                            "action": { "action": "retry_quiz" },
                            "when": { "event": "click", "object": "btn-retry" }
                        },
                        {
                            "action": { "action": "jump_to_slide", "target": "last_visited" },
                            "when": { "event": "click", "object": "btn-back" }
                        }
                    ]
                }
            ]
        }],
        "banks": [{ "id": "bank1", "title": "Bank One", "slides": bank_slides }]
    });
    let inputs_json = serde_json::json!([
        { "input": "start" },
        { "input": "next" },
        { "input": "next" },
        { "input": "next" },
        { "input": "click", "object": "btn-retry" },
        { "input": "click", "object": "btn-back" },
        { "input": "click", "object": "btn-back" },
        { "input": "click", "object": "btn-back" },
        { "input": "click", "object": "btn-back" }
    ]);

    let scratch = scratch_dir("test-cli-m31-18-last-visited");
    let course_path = scratch.join("course.json");
    let inputs_path = scratch.join("inputs.json");
    std::fs::write(&course_path, course_json.to_string()).expect("write course");
    std::fs::write(&inputs_path, inputs_json.to_string()).expect("write inputs");

    let mut out = Vec::new();
    let mut err = Vec::new();
    let code =
        run_simulate(&course_path, &inputs_path, 1, true, &mut out, &mut err).expect("simulate");
    assert_eq!(
        code,
        ExitCode::SUCCESS,
        "stderr: {}",
        String::from_utf8_lossy(&err)
    );

    let stdout = String::from_utf8(out).expect("utf8 stdout");
    let entered: Vec<String> = stdout
        .lines()
        .filter_map(|line| {
            let v: serde_json::Value = serde_json::from_str(line).ok()?;
            if v.get("effect")?.as_str()? == "slide_entered" {
                v.get("slide")?.as_str().map(str::to_owned)
            } else {
                None
            }
        })
        .collect();
    // Final btn-back on s-intro (index 0) must NOT emit another slide_entered: "s-intro".
    assert_eq!(entered.first().map(String::as_str), Some("s-intro"));
    assert_eq!(entered.last().map(String::as_str), Some("s-intro"));
    assert_eq!(
        entered.iter().filter(|s| s.as_str() == "s-intro").count(),
        2,
        "expected s-intro entered only at start and once on LastVisited, got {entered:?}"
    );
}

/// U-10 (`M34-13`): `validate` skips OS font scanning on Inter-only courses and
/// still reports the exact missing-font warning for an unembedded non-Inter font.
#[test]
fn u10_cli_validate_skips_font_scan_for_inter_and_warns_for_unknown_system_font() {
    let hello_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course/course.json");
    let hello_course = load(&hello_path).expect("hello course loads");
    assert!(
        !needs_system_font_scan(&hello_course),
        "hello-course uses only Inter and must not trigger OS font scanning"
    );
    let mut hello_out = Vec::new();
    let code = run_validate(&hello_path, &mut hello_out).expect("validate hello-course");
    assert_eq!(code, ExitCode::SUCCESS);
    let hello_stdout = String::from_utf8(hello_out).expect("utf8 output");
    assert!(
        !hello_stdout.contains("warning: /fonts"),
        "Inter-only hello-course must emit no font warnings: {hello_stdout}"
    );

    let custom_json = serde_json::json!({
        "schema_version": 1,
        "id": "u10-unknown-font",
        "title": "U-10 Unknown Font",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc0",
            "title": "Scene 0",
            "slides": [{
                "id": "s0",
                "title": "Slide 0",
                "objects": [{
                    "id": "t0",
                    "kind": {
                        "type": "text",
                        "text": "Hello in a missing font",
                        "style": { "font": "NonExistentTestFont", "size": 32 }
                    },
                    "frame": { "x": 80, "y": 80, "w": 600, "h": 120 }
                }]
            }]
        }]
    });
    let scratch = scratch_dir("test-cli-u10-unknown-font");
    let custom_path = scratch.join("course.json");
    std::fs::write(&custom_path, custom_json.to_string()).expect("write course");
    let custom_course = load(&custom_path).expect("custom course loads");
    assert!(
        needs_system_font_scan(&custom_course),
        "course referencing unembedded NonExistentTestFont must trigger OS font scan"
    );

    let mut custom_out = Vec::new();
    let code = run_validate(&custom_path, &mut custom_out).expect("validate custom course");
    assert_eq!(code, ExitCode::SUCCESS);
    let custom_stdout = String::from_utf8(custom_out).expect("utf8 output");
    assert!(
        custom_stdout
            .contains("warning: /fonts — Learners without NonExistentTestFont will see Inter."),
        "validate must report the exact font warning, got: {custom_stdout}"
    );
    let expected_warnings = custom_course.validate().len() + 1;
    assert!(
        custom_stdout.contains(&format!("0 error(s), {expected_warnings} warning(s)")),
        "warning count must include the font warning, got: {custom_stdout}"
    );
}

/// Write a tiny course embedding the repo's Lato file under `media/fonts/`,
/// so the shared font-scan media can be checked without any font installed
/// on the test machine (M106 s6).
fn m106_s6_course_with_embedded_lato(sub: &str, text: &str) -> (PathBuf, PathBuf, Course) {
    let dir = scratch_dir(sub);
    let lato_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/open-fonts/fonts/lato/regular.ttf");
    let lato = std::fs::read(&lato_path).expect("repo Lato test font reads");
    let fonts_dir = dir.join("media/fonts");
    std::fs::create_dir_all(&fonts_dir).expect("font folder");
    std::fs::write(fonts_dir.join("lato.ttf"), &lato).expect("write embedded font");
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m106-s6",
        "title": "M106 s6",
        "tracking": { "slides_viewed": { "mode": "all" } },
        "slide_size": { "w": 1280, "h": 720 },
        "fonts": [{ "family": "Lato", "style": "regular", "src": "fonts/lato.ttf" }],
        "scenes": [{
            "id": "sc0",
            "title": "Scene 0",
            "slides": [{
                "id": "s0",
                "title": "Slide 0",
                "objects": [{
                    "id": "t0",
                    "kind": {
                        "type": "text",
                        "text": text,
                        "style": { "font": "Lato", "size": 32 }
                    },
                    "frame": { "x": 80, "y": 80, "w": 600, "h": 120 }
                }]
            }]
        }]
    });
    let path = dir.join("course.json");
    std::fs::write(&path, json.to_string()).expect("write course");
    let course = load(&path).expect("course loads");
    (dir, path, course)
}

#[test]
fn m106_s6_validate_scan_uses_embedded_covering_font() {
    // The course's own Lato draws ƀƃ, so the shared scan media (validate
    // and publish alike) needs no installed-font scan and validate emits
    // no `/fonts` fallback warning (M106 s6, M17/L2).
    let (dir, path, course) = m106_s6_course_with_embedded_lato("test-cli-m106-s6-scan", "ƀƃ");

    let shared = collect_font_scan_media(&course, None, &dir);
    assert!(
        shared
            .iter()
            .any(|(name, bytes)| name == "fonts/lato.ttf" && !bytes.is_empty()),
        "shared media carries the course's own font file: {:?}",
        shared.iter().map(|(name, _)| name).collect::<Vec<_>>()
    );
    assert!(
        !needs_system_font_scan_with_media(&course, &shared),
        "embedded Lato draws the text, so no installed-font scan is needed"
    );
    // The old validate collection (SVGs only, no font files) would have
    // scanned and named an installed fallback for these characters.
    let svg_only = collect_svg_media(&course, None, &dir);
    assert!(needs_system_font_scan_with_media(&course, &svg_only));

    let mut out = Vec::new();
    let code = run_validate(&path, &mut out).expect("validate course");
    assert_eq!(code, ExitCode::SUCCESS);
    let stdout = String::from_utf8(out).expect("utf8 output");
    assert!(
        stdout.contains("0 error(s), 0 warning(s)") && !stdout.contains("U+018"),
        "{stdout}"
    );
    let (_, path, _) =
        m106_s6_course_with_embedded_lato("test-cli-m106-s6-missing", "ƀƃ\u{10ffff}");
    let mut out = Vec::new();
    assert_eq!(run_validate(&path, &mut out).unwrap(), ExitCode::SUCCESS);
    let stdout = String::from_utf8(out).unwrap();
    assert!(stdout.contains("0 error(s), 1 warning(s)"), "{stdout}");
    assert!(
        stdout.contains("warning: /slides/s0/objects/t0"),
        "{stdout}"
    );
    assert_eq!(stdout.matches("U+10FFFF").count(), 1);
    assert!(!stdout.contains("U+018"), "{stdout}");
}

#[test]
fn cold_and_warm_publish_find_face_401() {
    use crate::{CliFontProvider, located_glyph_warnings};
    use coursecraft_ui_egui::coursecraft_media::{system_fonts::SystemFontIndex, text_metrics};
    let (dir, _, mut course) = m106_s6_course_with_embedded_lato("test-cli-m106-cold", "ƀ");
    course.fonts.clear();
    if let coursecraft_course::ObjectKind::Text { style, .. } =
        &mut course.scenes[0].slides[0].objects[0].kind
    {
        style.font = "Inter".into();
    }
    let fonts = dir.join("media/fonts");
    let first = fonts.join("inter.ttf");
    std::fs::write(&first, text_metrics::INTER_REGULAR).unwrap();
    for i in 1..400 {
        let path = fonts.join(format!("inter-{i}.ttf"));
        if !path.exists() {
            std::fs::hard_link(&first, path).unwrap();
        }
    }
    let index = coursecraft_render::IndexFontProvider(std::sync::Arc::new(
        SystemFontIndex::from_folders(&[fonts]),
    ));
    let publish =
        || coursecraft_publish::auto_embed_fonts(&course, Some(&CliFontProvider(&index.0)));
    let cold = publish();
    assert!(located_glyph_warnings(&course, &[], Some(&index)).is_empty());
    let warm = publish();
    assert_eq!(cold.fallback_files.len(), 1);
    assert_eq!(cold.fallback_files[0].0.family, "Lato");
    assert_eq!(cold.fallback_files, warm.fallback_files);
    assert_eq!(cold.warnings, warm.warnings);
    assert!(!cold.warnings.iter().any(|w| w.contains("U+0180")));
}

#[test]
fn m106_s6_validate_and_publish_name_the_same_fallback() {
    use coursecraft_course::FontStyle;
    use coursecraft_publish::{
        PublishCoveringFont, PublishCoveringLookup, PublishFontLookup, PublishFontProvider,
    };

    // A fake installed-font provider: Arial covers the Latin-Extended
    // characters, Geeza Pro covers Arabic (the hunter probe's split).
    struct SplitProvider {
        bytes: std::sync::Arc<[u8]>,
    }
    impl PublishFontProvider for SplitProvider {
        fn lookup_font(&self, _family: &str, _style: FontStyle) -> PublishFontLookup {
            PublishFontLookup::Missing
        }
        fn lookup_covering(&self, ch: char, _prefer: Option<&str>) -> PublishCoveringLookup {
            let family = if ch == 'ƀ' || ch == 'ƃ' {
                "Arial"
            } else {
                "Geeza Pro"
            };
            PublishCoveringLookup::Found(PublishCoveringFont {
                family: family.into(),
                style: FontStyle::Regular,
                weight: None,
                bytes: std::sync::Arc::clone(&self.bytes),
                extension: "ttf",
                face_index: 0,
            })
        }
    }

    let (dir, _path, course) =
        m106_s6_course_with_embedded_lato("test-cli-m106-s6-agree", "ƀ مرحبا");
    let lato_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/open-fonts/fonts/lato/regular.ttf");
    let provider = SplitProvider {
        bytes: std::sync::Arc::from(std::fs::read(&lato_path).expect("repo Lato test font reads")),
    };

    // Both sides scan the one shared collection.
    let shared = collect_font_scan_media(&course, None, &dir);
    let located = crate::located_glyph_warnings(&course, &shared, None);
    assert_eq!(located.iter().map(|u| u.ch).collect::<String>(), "مرحبا");
    let publish_side =
        coursecraft_publish::auto_embed_fonts_with_media(&course, &shared, Some(&provider));
    // The same Arabic remainder goes to the provider at publish time.
    assert!(
        publish_side
            .warnings
            .iter()
            .any(|w| { w.contains("Geeza Pro") && w.contains("embedded whole") })
    );
    assert!(!publish_side.warnings.iter().any(|w| w.contains("Arial")));
    assert_eq!(publish_side.fallback_files.len(), 1);
    assert_eq!(publish_side.fallback_files[0].0.family, "Geeza Pro");

    // Without the course's font files the scan disagrees (the old
    // validate behaviour): ƀ also goes to a fallback, named Arial here.
    // Changed expectation (M106 s9, M12): Arial's bytes are Lato, which
    // maps ƀ, so that fallback subsets silently; only the Geeza Pro
    // (Arabic) group warns, because Lato maps none of it and subsetting
    // fails, embedding the whole face.
    let svg_only = collect_svg_media(&course, None, &dir);
    let old_validate_side =
        coursecraft_publish::auto_embed_fonts_with_media(&course, &svg_only, Some(&provider));
    assert!(
        !old_validate_side
            .warnings
            .iter()
            .any(|w| w.contains("Arial")),
        "the Arial fallback subsets silently: {:?}",
        old_validate_side.warnings
    );
    let arial = old_validate_side
        .fallback_files
        .iter()
        .find(|(face, _)| face.family == "Arial")
        .expect("the font-file-free scan still embeds the Arial fallback");
    assert!(
        arial.1.len() < provider.bytes.len(),
        "the Arial fallback is a subset, not the whole face"
    );
}

#[test]
fn tr_14_cli_tracking_run_validate_simulate_and_diff() {
    let dir = scratch_dir("test-cli-tr-14-tracking");
    let orig_path = dir.join("orig.json");
    std::fs::write(&orig_path, HELLO_JSON).expect("write orig");

    // 1. Run script with course.set_tracking (slides_viewed + missing quiz slide).
    let warn_script = dir.join("warn.script.json");
    std::fs::write(
        &warn_script,
        r#"[{"command":"course.set_tracking","params":{"slides_viewed":{"mode":"at_least","count":2},"quiz":{"slide":"missing_results"}}}]"#,
    )
    .expect("write warn script");
    let warn_out_course = dir.join("warn.json");
    let code = run(Cli {
        cmd: Cmd::Run {
            course: orig_path.clone(),
            script: warn_script,
            out: warn_out_course.clone(),
        },
    })
    .expect("run course.set_tracking script");
    assert_eq!(code, ExitCode::SUCCESS);

    // 2. Validate checks warnings for the missing quiz slide.
    let mut val_out = Vec::new();
    let val_code = run_validate(&warn_out_course, &mut val_out).expect("validate updated course");
    assert_eq!(val_code, ExitCode::SUCCESS);
    let val_stdout = String::from_utf8(val_out).expect("utf8 validate output");
    assert!(
        val_stdout.contains("missing_results"),
        "expected missing_results warning in validate output: {val_stdout}"
    );

    // 3. Diff reports the tracking change.
    let (diff_text, differs) =
        crate::diff_output(&orig_path, &warn_out_course, false).expect("diff");
    assert!(differs);
    assert!(
        diff_text.contains("tracking"),
        "expected tracking in diff output: {diff_text}"
    );

    // 4. Simulate verifies slides-viewed completion on a 2-slide course.
    let two_slide = serde_json::json!({
        "schema_version": 1,
        "id": "tr14-slides",
        "title": "TR14 Slides",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                { "id": "s1", "title": "Slide 1" },
                { "id": "s2", "title": "Slide 2" }
            ]
        }]
    });
    let two_path = dir.join("two.json");
    std::fs::write(&two_path, two_slide.to_string()).expect("write two-slide course");
    let slides_script = dir.join("slides.script.json");
    std::fs::write(
        &slides_script,
        r#"[{"command":"course.set_tracking","params":{"slides_viewed":{"mode":"all"}}}]"#,
    )
    .expect("write slides script");
    let slides_out = dir.join("slides_out.json");
    let code = run(Cli {
        cmd: Cmd::Run {
            course: two_path,
            script: slides_script,
            out: slides_out.clone(),
        },
    })
    .expect("run slides tracking script");
    assert_eq!(code, ExitCode::SUCCESS);

    let inputs_path = dir.join("inputs.json");
    std::fs::write(&inputs_path, r#"[{"input":"start"},{"input":"next"}]"#).expect("write inputs");
    let mut sim_out = Vec::new();
    let mut sim_err = Vec::new();
    let sim_code = run_simulate(
        &slides_out,
        &inputs_path,
        0,
        false,
        &mut sim_out,
        &mut sim_err,
    )
    .expect("simulate slides tracking");
    assert_eq!(sim_code, ExitCode::SUCCESS);
    let sim_stdout = String::from_utf8(sim_out).expect("utf8 simulate output");
    assert!(
        sim_stdout.contains("\"completion\"") && sim_stdout.contains("\"completed\""),
        "expected Completion/Completed in simulate output: {sim_stdout}"
    );

    // 5. Simulate verifies quiz-result tracking completion effects (no submit_results trigger).
    let quiz_course = serde_json::json!({
        "schema_version": 1,
        "id": "tr14-quiz",
        "title": "TR14 Quiz",
        "quiz": { "passing_percent": 80 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "q1",
                "title": "Question 1",
                "objects": [
                    {
                        "id": "btn-submit",
                        "kind": { "type": "button", "label": "Submit" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 120.0, "h": 40.0 }
                    }
                ],
                "question": {
                    "kind": "multiple_choice",
                    "prompt": "Pick right",
                    "choices": [
                        { "id": "a", "text": "Wrong" },
                        { "id": "b", "text": "Right", "correct": true }
                    ],
                    "points": 10,
                    "attempts": 1
                },
                "triggers": [
                    {
                        "action": { "action": "submit_question" },
                        "when": { "event": "click", "object": "btn-submit" }
                    }
                ]
            }]
        }]
    });
    let quiz_path = dir.join("quiz.json");
    std::fs::write(&quiz_path, quiz_course.to_string()).expect("write quiz course");
    let quiz_script = dir.join("quiz.script.json");
    std::fs::write(
        &quiz_script,
        r#"[{"command":"course.set_tracking","params":{"quiz":{}}}]"#,
    )
    .expect("write quiz script");
    let quiz_out = dir.join("quiz_out.json");
    let code = run(Cli {
        cmd: Cmd::Run {
            course: quiz_path,
            script: quiz_script,
            out: quiz_out.clone(),
        },
    })
    .expect("run quiz tracking script");
    assert_eq!(code, ExitCode::SUCCESS);

    let pass_inputs = dir.join("quiz_pass.inputs.json");
    std::fs::write(
        &pass_inputs,
        r#"[{"input":"start"},{"input":"select_choice","choice":"b"},{"input":"click","object":"btn-submit"}]"#,
    )
    .expect("write quiz pass inputs");
    let mut quiz_sim_out = Vec::new();
    let mut quiz_sim_err = Vec::new();
    let quiz_sim_code = run_simulate(
        &quiz_out,
        &pass_inputs,
        0,
        false,
        &mut quiz_sim_out,
        &mut quiz_sim_err,
    )
    .expect("simulate quiz tracking pass");
    assert_eq!(quiz_sim_code, ExitCode::SUCCESS);
    let quiz_sim_stdout = String::from_utf8(quiz_sim_out).expect("utf8 quiz simulate output");
    assert!(
        quiz_sim_stdout.contains("\"score\"")
            && quiz_sim_stdout.contains("\"percent\":100")
            && quiz_sim_stdout.contains("\"completion\"")
            && quiz_sim_stdout.contains("\"passed\""),
        "expected Score(100) + Completion(Passed) in quiz simulate output: {quiz_sim_stdout}"
    );

    let fail_inputs = dir.join("quiz_fail.inputs.json");
    std::fs::write(
        &fail_inputs,
        r#"[{"input":"start"},{"input":"select_choice","choice":"a"},{"input":"click","object":"btn-submit"}]"#,
    )
    .expect("write quiz fail inputs");
    let mut quiz_fail_out = Vec::new();
    let mut quiz_fail_err = Vec::new();
    let quiz_fail_code = run_simulate(
        &quiz_out,
        &fail_inputs,
        0,
        false,
        &mut quiz_fail_out,
        &mut quiz_fail_err,
    )
    .expect("simulate quiz tracking fail");
    assert_eq!(quiz_fail_code, ExitCode::SUCCESS);
    let quiz_fail_stdout = String::from_utf8(quiz_fail_out).expect("utf8 quiz fail output");
    assert!(
        quiz_fail_stdout.contains("\"score\"")
            && quiz_fail_stdout.contains("\"percent\":0")
            && quiz_fail_stdout.contains("\"completion\"")
            && quiz_fail_stdout.contains("\"failed\""),
        "expected Score(0) + Completion(Failed) in quiz fail simulate output: {quiz_fail_stdout}"
    );
}

#[test]
fn m51_s7_cli_prove_exit_codes_and_docs_cli_md() {
    let hello =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course/course.json");
    let mut out = Vec::new();
    let code = run_prove(&hello, None, 10, false, &mut out).expect("prove hello-course");
    assert_eq!(code, ExitCode::SUCCESS);
    let summary = String::from_utf8(out).expect("utf8 summary");
    assert!(summary.contains("Pass works"), "summary: {summary}");

    // Stuck course exits 1
    let dir = scratch_dir("m51_s7_stuck");
    let stuck_path = dir.join("course.json");
    let stuck: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "stuck-cli",
        "title": "Stuck",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "show_nav": false },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [
                { "id": "s1", "title": "Dead End" },
                { "id": "s2", "title": "Results" }
            ]
        }]
    }))
    .expect("parse stuck");
    std::fs::write(
        &stuck_path,
        serde_json::to_string_pretty(&stuck).expect("serialize stuck"),
    )
    .expect("write stuck");

    let mut stuck_out = Vec::new();
    let stuck_code = run_prove(&stuck_path, None, 10, true, &mut stuck_out).expect("prove stuck");
    assert_eq!(stuck_code, ExitCode::FAILURE);
    let stuck_json: serde_json::Value =
        serde_json::from_slice(&stuck_out).expect("parse stuck json");
    assert_eq!(stuck_json["passed"], false);

    let docs_cli = include_str!("../../../docs/cli.md");
    assert!(docs_cli.contains("prove <course>"));
    assert!(docs_cli.contains("course.prove"));
    assert!(docs_cli.contains("`prove`"));
}

#[test]
fn m51_s7_simulate_output_deterministic_on_hello_course() {
    let course =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course/course.json");
    let inputs = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/hello-course/pass.inputs.json");

    let mut out1 = Vec::new();
    let mut err1 = Vec::new();
    let code1 = run_simulate(&course, &inputs, 0, false, &mut out1, &mut err1).expect("sim 1");
    assert_eq!(code1, ExitCode::SUCCESS);

    let mut out2 = Vec::new();
    let mut err2 = Vec::new();
    let code2 = run_simulate(&course, &inputs, 0, false, &mut out2, &mut err2).expect("sim 2");
    assert_eq!(code2, ExitCode::SUCCESS);

    assert_eq!(out1, out2, "simulate output must be byte-identical");
    let text = String::from_utf8(out1).expect("utf8 sim");
    assert!(text.contains("\"slide_entered\""));
    assert!(text.contains("\"score\""));
}

#[test]
fn m53_b45_diff_detects_removed_last_media_and_skips_junk_files() {
    let dir = scratch_dir("test-m53-b45-diff");
    let course = Course::from_json(HELLO_JSON).expect("hello");
    let one = dir.join("one.ccraft");
    std::fs::write(
        &one,
        save_project(&course, &[("a.png".into(), vec![1, 2, 3])]).expect("save"),
    )
    .expect("write one");

    let empty_folder = dir.join("empty.ccraft-folder");
    std::fs::create_dir_all(&empty_folder).expect("mkdir empty folder");
    std::fs::write(empty_folder.join("course.json"), HELLO_JSON).expect("write course");
    let (text, differs) = crate::diff_output(&one, &empty_folder, false).expect("diff");
    assert!(differs, "removing last media file must be reported");
    assert!(text.contains("media file \"a.png\" removed"), "{text}");

    let junk_folder = dir.join("junk.ccraft-folder");
    std::fs::create_dir_all(junk_folder.join("media")).expect("mkdir media");
    std::fs::write(junk_folder.join("course.json"), HELLO_JSON).expect("write course");
    std::fs::write(junk_folder.join("media/a.png"), [1, 2, 3]).expect("write a.png");
    std::fs::write(junk_folder.join("media/.DS_Store"), b"junk").expect("write ds_store");
    std::fs::write(junk_folder.join("media/tmp.ccraft-tmp"), b"tmp").expect("write tmp");
    let (text, differs) = crate::diff_output(&one, &junk_folder, false).expect("diff");
    assert!(!differs, "junk files must be ignored: {text}");
}

#[test]
fn m53_b45_manifest_lists_media_and_omits_mastery_for_slides_viewed() {
    let dir = scratch_dir("test-m53-b45-manifest");
    let folder = dir.join("course.ccraft-folder");
    std::fs::create_dir_all(folder.join("media/web/widget")).expect("mkdir media/web/widget");
    std::fs::write(folder.join("media/pic.png"), b"png").expect("write pic");
    std::fs::write(folder.join("media/web/widget/index.html"), b"<html></html>")
        .expect("write web");

    let mut course_json: serde_json::Value =
        serde_json::from_str(HELLO_JSON).expect("parse hello json");
    let web_kind = serde_json::to_value(coursecraft_course::ObjectKind::Web {
        source: coursecraft_course::WebSource::Folder {
            path: "web/widget".into(),
            entry: "index.html".into(),
        },
        trusted: false,
        single_file: false,
    })
    .expect("web kind");
    course_json["scenes"][0]["slides"][0]["objects"]
        .as_array_mut()
        .expect("objects")
        .extend([
            serde_json::json!({
                "id": "img-1",
                "kind": { "type": "image", "src": "pic.png" },
                "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
            }),
            serde_json::json!({
                "id": "web-1",
                "kind": web_kind,
                "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
            }),
        ]);
    course_json["quiz"] = serde_json::json!({ "passing_percent": 80 });
    course_json["tracking"] = serde_json::to_value(coursecraft_course::TrackingSettings {
        slides_viewed: Some(coursecraft_course::SlidesViewedTracking::All),
        quiz: None,
        ..Default::default()
    })
    .expect("tracking");
    std::fs::write(
        folder.join("course.json"),
        serde_json::to_string_pretty(&course_json).expect("serialize"),
    )
    .expect("write course.json");

    let xml = crate::build_manifest_xml(&folder).expect("build manifest");
    assert!(xml.contains("media/pic.png"), "{xml}");
    assert!(xml.contains("media/web/widget/index.html"), "{xml}");
    assert!(
        !xml.contains("adlcp:masteryscore"),
        "slides_viewed without quiz tracking must omit masteryscore: {xml}"
    );

    course_json["tracking"] = serde_json::to_value(coursecraft_course::TrackingSettings {
        slides_viewed: None,
        quiz: Some(coursecraft_course::QuizTracking::default()),
        ..Default::default()
    })
    .expect("tracking");
    std::fs::write(
        folder.join("course.json"),
        serde_json::to_string_pretty(&course_json).expect("serialize"),
    )
    .expect("write course.json");
    let xml_with_quiz = crate::build_manifest_xml(&folder).expect("build manifest with quiz");
    assert!(
        xml_with_quiz.contains("<adlcp:masteryscore>80</adlcp:masteryscore>"),
        "{xml_with_quiz}"
    );
}

#[cfg(unix)]
#[test]
fn m53_b45_disk_cli_media_blocks_symlink_escape() {
    use coursecraft_render::{MediaFetch, MediaSource};

    let dir = scratch_dir("test-m53-b45-symlink");
    let outside = dir.join("outside");
    let media = dir.join("media");
    std::fs::create_dir_all(&outside).expect("mkdir outside");
    std::fs::create_dir_all(&media).expect("mkdir media");
    let secret = outside.join("secret.png");
    std::fs::write(&secret, b"SECRET").expect("write secret");
    std::os::unix::fs::symlink(&secret, media.join("escape.png")).expect("symlink");
    std::fs::write(media.join("inside.png"), b"INSIDE").expect("write inside");

    let source = crate::DiskCliMedia(media);
    assert!(matches!(source.get("escape.png"), MediaFetch::Missing));
    assert!(matches!(
        source.get("inside.png"),
        MediaFetch::Ready(bytes) if bytes.as_ref() == b"INSIDE"
    ));
}

/// The browser keeps a file only when it has the size the worker lists.
#[test]
fn an_offline_folder_holds_every_file_as_its_worker_lists_it() {
    let scratch = scratch_dir("test-offline-folder");
    let example =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course/course.json");
    let mut course: serde_json::Value =
        serde_json::from_slice(&std::fs::read(example).expect("read")).expect("JSON");
    course["editor"]["last_publish"] =
        serde_json::json!({ "standard": "scorm12", "offline": true });
    let course_path = scratch.join("course.json");
    std::fs::write(&course_path, course.to_string()).expect("write course");
    let player_dir = scratch.join("fake-player");
    std::fs::create_dir_all(&player_dir).expect("create fake player dir");
    std::fs::write(
        player_dir.join("index.html"),
        "<!doctype html><html><head></head></html>",
    )
    .expect("write fake index.html");
    let out_dir = scratch.join("package");
    let code = run(Cli {
        cmd: Cmd::Publish {
            course: course_path,
            player: Some(player_dir),
            out: None,
            out_dir: Some(out_dir.clone()),
            standard: StandardArg::Web,
            language: None,
            each_language: false,
        },
    })
    .expect("run publish");
    assert_eq!(code, ExitCode::SUCCESS);
    let worker = std::fs::read_to_string(out_dir.join("coursecraft-offline.js")).expect("worker");
    let (_, rest) = worker.split_once("const FILES = ").expect("list");
    let sizes: std::collections::BTreeMap<String, u64> =
        serde_json::from_str(rest.split_once(";\n").expect("end of list").0).expect("JSON");
    assert!(sizes.contains_key("course.json"));
    for (path, size) in sizes {
        let found = std::fs::metadata(out_dir.join(&path)).expect(&path).len();
        assert_eq!(found, size, "{path}");
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
fn m54_i11_publish_out_dir_removes_stale_files_across_standard_switch() {
    let scratch = scratch_dir("test-m54-i11-stale-out-dir");
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase/course.json");
    let player_dir = scratch.join("fake-player");
    std::fs::create_dir_all(&player_dir).expect("create fake player dir");
    std::fs::write(
        player_dir.join("index.html"),
        "<!doctype html><html></html>",
    )
    .expect("write fake index.html");

    let out_dir = scratch.join("package");
    let publish_with = |standard: StandardArg, target_dir: &Path| {
        let code = run(Cli {
            cmd: Cmd::Publish {
                course: course_path.clone(),
                player: Some(player_dir.clone()),
                out: None,
                out_dir: Some(target_dir.to_path_buf()),
                standard,
                language: None,
                each_language: false,
            },
        })
        .expect("run publish");
        assert_eq!(code, ExitCode::SUCCESS);
    };

    // 1) SCORM 1.2 -> imsmanifest.xml present. A folder publish always
    // writes its marker with the recorded file list (the zip still omits
    // it for 1.2), so the next publish prunes only recorded paths.
    publish_with(StandardArg::Scorm12, &out_dir);
    assert!(out_dir.join("imsmanifest.xml").is_file());
    assert!(out_dir.join("coursecraft-package.json").is_file());

    // Seed a stale nested file in a subdirectory and (on Unix) a symlink to an external folder.
    let stale_subdir = out_dir.join("old-assets");
    std::fs::create_dir_all(&stale_subdir).expect("mkdir stale_subdir");
    std::fs::write(stale_subdir.join("stale.wasm"), b"old wasm").expect("write stale.wasm");
    #[cfg(unix)]
    let outside_precious = {
        let outside = scratch.join("outside-target");
        std::fs::create_dir_all(&outside).expect("mkdir outside");
        let precious = outside.join("precious.txt");
        std::fs::write(&precious, b"do not delete").expect("write precious");
        std::os::unix::fs::symlink(&outside, out_dir.join("linked-dir"))
            .expect("create symlink inside out_dir");
        precious
    };

    // 2) Switch to Web -> coursecraft-package.json present, stale files & empty subdirs removed
    publish_with(StandardArg::Web, &out_dir);
    assert!(out_dir.join("coursecraft-package.json").is_file());
    assert!(
        !out_dir.join("imsmanifest.xml").exists(),
        "stale imsmanifest.xml should be removed when switching to web"
    );
    // The seeded stale file was never recorded by a publish, so it must
    // survive even though its (now empty of recorded files) folder is ours.
    assert!(
        stale_subdir.join("stale.wasm").is_file(),
        "an unrecorded file must never be pruned, whatever folder it sits in"
    );
    #[cfg(unix)]
    assert!(
        outside_precious.is_file(),
        "prune must never follow symlinks outside out_dir"
    );

    // 3) Switch back to SCORM 1.2 -> imsmanifest.xml back. The folder marker
    // stays (it records the new publish's files for 1.2 too) and now names
    // scorm12; only the zip omits it.
    publish_with(StandardArg::Scorm12, &out_dir);
    assert!(out_dir.join("imsmanifest.xml").is_file());
    let marker = std::fs::read_to_string(out_dir.join("coursecraft-package.json"))
        .expect("folder marker after scorm12 republish");
    let marker_json: serde_json::Value = serde_json::from_str(&marker).expect("marker json");
    assert_eq!(marker_json["standard"], "scorm12");

    // 4) Unrelated directory without a previous CourseCraft package marker is NOT wiped
    let unrelated = scratch.join("unrelated");
    std::fs::create_dir_all(&unrelated).expect("mkdir unrelated");
    std::fs::write(unrelated.join("keep.txt"), b"keep me").expect("write keep.txt");
    publish_with(StandardArg::Web, &unrelated);
    assert!(unrelated.join("keep.txt").is_file());
    assert!(unrelated.join("coursecraft-package.json").is_file());
}

#[test]
fn m54_i11_publish_zip_writes_atomically_without_leaving_temp_files() {
    let scratch = scratch_dir("test-m54-i11-atomic-zip");
    let course_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase/course.json");
    let player_dir = scratch.join("fake-player");
    std::fs::create_dir_all(&player_dir).expect("create fake player dir");
    std::fs::write(
        player_dir.join("index.html"),
        "<!doctype html><html></html>",
    )
    .expect("write fake index.html");

    let zip_out = scratch.join("out.zip");
    std::fs::write(&zip_out, b"corrupt-previous-zip").expect("seed existing zip");

    let code = run(Cli {
        cmd: Cmd::Publish {
            course: course_path,
            player: Some(player_dir),
            out: Some(zip_out.clone()),
            out_dir: None,
            standard: StandardArg::Web,
            language: None,
            each_language: false,
        },
    })
    .expect("run publish zip");
    assert_eq!(code, ExitCode::SUCCESS);

    let archive_bytes = std::fs::read(&zip_out).expect("read zip");
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(archive_bytes.clone())).expect("open valid zip");
    assert!(archive.by_name("coursecraft-package.json").is_ok());
    assert!(archive.by_name("index.html").is_ok());

    // A mid-write zip failure (after writing an initial entry) must preserve the
    // previous valid archive intact and remove the sibling temp file.
    let bad_files = vec![
        coursecraft_publish::PackageFile {
            path: "ok.txt".to_owned(),
            bytes: std::sync::Arc::from(b"written first".as_slice()),
        },
        coursecraft_publish::PackageFile {
            path: "a".repeat(70_000),
            bytes: std::sync::Arc::from(b"fails zip 16-bit name limit".as_slice()),
        },
    ];
    assert!(
        crate::write_zip_atomic(&zip_out, &bad_files).is_err(),
        "overlong zip entry name should fail mid-write"
    );
    assert_eq!(
        std::fs::read(&zip_out).expect("read preserved zip"),
        archive_bytes,
        "failed zip publish must not truncate or corrupt the existing archive"
    );

    let leftovers: Vec<_> = std::fs::read_dir(&scratch)
        .expect("read scratch")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
        .collect();
    assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");
}

#[test]
fn m54_i15_run_script_accepts_id_alias_for_command() {
    let dir = scratch_dir("m54-i15-run-id-alias");
    let course_path = dir.join("course.json");
    let script_path = dir.join("script.json");
    let out_path = dir.join("out.json");
    let session = coursecraft_engine::Session::blank("Script Alias");
    std::fs::write(
        &course_path,
        session.course.to_json().expect("serialize course"),
    )
    .expect("write course");
    std::fs::write(
        &script_path,
        r#"[{"id": "course.set_title", "params": {"title": "Updated Title"}}]"#,
    )
    .expect("write script");

    let code = crate::main_with_args([
        "coursecraft-cli".into(),
        "run".into(),
        course_path.into_os_string(),
        script_path.into_os_string(),
        "-o".into(),
        out_path.clone().into_os_string(),
    ]);
    assert_eq!(code, ExitCode::SUCCESS);
    let updated = coursecraft_course::Course::from_json(
        &std::fs::read_to_string(&out_path).expect("read out.json"),
    )
    .expect("parse out.json");
    assert_eq!(updated.title, "Updated Title");
}

#[test]
fn m54_i16_snapshot_editor_blank_and_welcome_work_without_course_path() {
    let dir = scratch_dir("m54-i16-snapshot-blank-welcome");
    let blank_png = dir.join("blank.png");
    let welcome_png = dir.join("welcome.png");

    let blank_code = crate::main_with_args([
        "coursecraft-cli".into(),
        "snapshot-editor".into(),
        "--blank".into(),
        "--size".into(),
        "640x400".into(),
        "--scale".into(),
        "1.0".into(),
        "-o".into(),
        blank_png.clone().into_os_string(),
    ]);
    assert_eq!(blank_code, ExitCode::SUCCESS);
    let blank_bytes = std::fs::read(&blank_png).expect("read blank.png");
    assert!(blank_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

    let welcome_code = crate::main_with_args([
        "coursecraft-cli".into(),
        "snapshot-editor".into(),
        "--welcome".into(),
        "--size".into(),
        "640x400".into(),
        "--scale".into(),
        "1.0".into(),
        "-o".into(),
        welcome_png.clone().into_os_string(),
    ]);
    assert_eq!(welcome_code, ExitCode::SUCCESS);
    let welcome_bytes = std::fs::read(&welcome_png).expect("read welcome.png");
    assert!(welcome_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
}

#[test]
fn m54_i16_bad_cli_flags_return_exit_code_2() {
    let dir = scratch_dir("m54-i16-bad-flags");
    let course = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course");
    let out_png = dir.join("out.png");

    let render_code = crate::main_with_args([
        "coursecraft-cli".into(),
        "render".into(),
        course.into_os_string(),
        "--slide".into(),
        "s1".into(),
        "--mode".into(),
        "bogus".into(),
        "-o".into(),
        out_png.clone().into_os_string(),
    ]);
    assert_eq!(render_code, ExitCode::from(2));

    let theme_code = crate::main_with_args([
        "coursecraft-cli".into(),
        "snapshot-editor".into(),
        "--blank".into(),
        "--theme".into(),
        "bogus".into(),
        "-o".into(),
        out_png.into_os_string(),
    ]);
    assert_eq!(theme_code, ExitCode::from(2));

    let editor_bad_json_code = crate::main_with_args([
        "coursecraft-cli".into(),
        "editor".into(),
        "session.info".into(),
        "{not-json".into(),
        "--config-dir".into(),
        dir.into_os_string(),
    ]);
    assert_eq!(editor_bad_json_code, ExitCode::from(2));
}

#[test]
fn import_story_refuses_a_damaged_project_and_writes_nothing() {
    let dir = scratch_dir("import-story-damaged");
    let project = dir.join("demo.story");
    let out = dir.join("demo.ccraft");
    std::fs::write(&project, b"PK not really a project").expect("write project");
    let code = crate::main_with_args([
        "coursecraft-cli".into(),
        "import-story".into(),
        project.into_os_string(),
        "-o".into(),
        out.clone().into_os_string(),
    ]);
    assert_ne!(code, ExitCode::SUCCESS);
    assert!(!out.exists(), "nothing is written");
}

fn publish_hello_scorm(dir: &Path) -> PathBuf {
    let course = dir.join("hello.json");
    std::fs::write(&course, HELLO_JSON).expect("write course");
    let player = dir.join("player");
    std::fs::create_dir_all(&player).expect("player dir");
    std::fs::write(player.join("index.html"), "<!doctype html><html></html>")
        .expect("write fake index.html");
    let zip_out = dir.join("hello.zip");
    let code = crate::main_with_args([
        "coursecraft-cli".into(),
        "publish".into(),
        course.into_os_string(),
        "--player".into(),
        player.into_os_string(),
        "-o".into(),
        zip_out.clone().into_os_string(),
        "--standard".into(),
        "scorm2004".into(),
    ]);
    assert_eq!(code, ExitCode::SUCCESS);
    zip_out
}

#[test]
fn import_scorm_writes_a_project_and_lists_notes() {
    let dir = scratch_dir("import-scorm-ok");
    let package = publish_hello_scorm(&dir);
    let out = dir.join("hello.ccraft");
    let cli = <Cli as clap::Parser>::try_parse_from([
        "coursecraft-cli",
        "import-scorm",
        package.to_str().expect("utf8"),
        "-o",
        out.to_str().expect("utf8"),
    ])
    .expect("parse import-scorm");
    let code = run(cli).expect("import-scorm succeeds");
    assert_eq!(code, ExitCode::SUCCESS);
    let bytes = std::fs::read(&out).expect("read ccraft");
    let project = open_project(&bytes).expect("open project");
    let hello = Course::from_json(HELLO_JSON).expect("hello course");
    assert_eq!(project.course.title, hello.title);
    assert!(!project.course.scenes.is_empty());

    // The text the command prints: the summary line comes first.
    let out2 = dir.join("again.ccraft");
    let summary = crate::import_scorm_to(&package, &out2).expect("summary");
    assert!(summary.starts_with("Restored: "), "{summary}");
    assert!(summary.contains("slide(s)"), "{summary}");
}

#[test]
fn import_scorm_of_a_hand_built_hello_package_is_restored() {
    let mut writer = coursecraft_pptx::zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = coursecraft_pptx::zip::write::SimpleFileOptions::default();
    for (name, data) in [
        (
            "imsmanifest.xml",
            "<manifest><schemaversion>1.2</schemaversion></manifest>",
        ),
        ("course.json", HELLO_JSON),
    ] {
        writer.start_file(name, options).expect("start file");
        writer.write_all(data.as_bytes()).expect("write file");
    }
    let bytes = writer.finish().expect("finish zip").into_inner();
    let imported = coursecraft_scorm_import::import_scorm(&bytes, "T").expect("import");
    assert_eq!(
        imported.report.kind,
        coursecraft_scorm_import::ImportKind::Restored
    );
    assert_eq!(
        imported.course.title,
        Course::from_json(HELLO_JSON).expect("hello").title
    );
}

#[test]
fn import_scorm_of_a_non_package_fails_cleanly() {
    let dir = scratch_dir("import-scorm-bad");
    let package = dir.join("plain.zip");
    let out = dir.join("plain.ccraft");
    std::fs::write(
        &package,
        coursecraft_pptx::zip::ZipWriter::new(std::io::Cursor::new(Vec::new()))
            .finish()
            .expect("empty zip")
            .into_inner(),
    )
    .expect("write zip");
    let cli = <Cli as clap::Parser>::try_parse_from([
        "coursecraft-cli",
        "import-scorm",
        package.to_str().expect("utf8"),
        "-o",
        out.to_str().expect("utf8"),
    ])
    .expect("parse import-scorm");
    let err = run(cli).expect_err("not a package");
    assert!(err.contains("plain.zip"), "{err}");
    assert!(err.contains("imsmanifest.xml"), "{err}");
    assert!(!out.exists(), "nothing is written");
}

/// A one-slide `.story` whose only text is in `font`.
fn story_using_font(font: &str) -> Vec<u8> {
    let text = format!(
        r#"<Document><Content><Block><Span Text="Hi"><Style FontFamily="{font}" FontSize="20" /></Span></Block></Content></Document>"#
    )
    .replace('&', "&amp;")
    .replace('<', "&lt;")
    .replace('>', "&gt;")
    .replace('"', "&quot;");
    let story = r#"<?xml version="1.0" encoding="utf-8"?><story id="p"><varLst /><mediaLst><mediaLst /></mediaLst>
<sceneLst><scene g="s1" name="Intro"><sldIdLst><sldId>RslideA</sldId></sldIdLst></scene></sceneLst>
<propLst><prop id="15"><sz w="1280" h="720" /></prop></propLst></story>"#;
    let slide = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><sld g="22222222-0000-0000-0000-000000000001" name="One"><shapeLst>
<textBox g="t1" name="Title"><loc l="100" t="50" r="600" b="150" /><text>{text}</text></textBox>
</shapeLst></sld>"#
    );
    let parts: [(&str, Vec<u8>); 5] = [
        ("story/story.xml", story.as_bytes().to_vec()),
        (
            "_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="main" Target="/story/story.xml" Id="R1" /></Relationships>"#.to_vec(),
        ),
        (
            "story/_rels/story.xml.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="slide" Target="/story/slides/slide.xml" Id="RslideA" /></Relationships>"#.to_vec(),
        ),
        ("story/slides/slide.xml", slide.into_bytes()),
        (
            "[Content_Types].xml",
            b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\" />"
                .to_vec(),
        ),
    ];
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut out);
        for (name, bytes) in parts {
            w.start_file(name, zip::write::SimpleFileOptions::default())
                .expect("zip entry");
            w.write_all(&bytes).expect("zip write");
        }
        w.finish().expect("zip finish");
    }
    out.into_inner()
}

#[test]
fn import_story_prints_the_fonts_lines() {
    let dir = scratch_dir("import-story-fonts");
    let project = dir.join("fonts.story");
    std::fs::write(&project, story_using_font("Calibri")).expect("write project");
    let out = dir.join("fonts.ccraft");
    let text = crate::import_story_to(&project, &out, &|_| false).expect("import");
    assert!(
        text.contains("Fonts: Calibri stands in as Carlito (open-licence fonts, added under the names the file uses)."),
        "{text}"
    );
    let bytes = std::fs::read(&out).expect("read ccraft");
    let saved = open_project(&bytes).expect("open project");
    assert_eq!(
        saved
            .course
            .fonts
            .iter()
            .filter(|f| f.family == "Calibri")
            .count(),
        4
    );
    assert!(
        saved
            .media
            .iter()
            .any(|(path, _)| path == "fonts/calibri/OFL.txt"),
        "{:?}",
        saved.media.iter().map(|(p, _)| p).collect::<Vec<_>>()
    );
}

/// M76: import, save through the control host, reopen, publish: the open font's licence
/// survives the save and ships beside its faces.
#[test]
fn open_font_licence_survives_save_and_publish() {
    use coursecraft_control::ControlHost as _;
    let dir = scratch_dir("open-font-licence-save");
    let project = dir.join("fonts.story");
    std::fs::write(&project, story_using_font("Calibri")).expect("write project");
    let imported = dir.join("imported.ccraft");
    crate::import_story_to(&project, &imported, &|_| false).expect("import");

    let mut host = coursecraft_control::HeadlessHost::open_path(&imported).expect("open");
    let saved = dir.join("saved.ccraft");
    host.save(Some(&saved)).expect("save");
    let reopened = open_project(&std::fs::read(&saved).expect("read")).expect("reopen");
    assert!(
        reopened
            .media
            .iter()
            .any(|(p, _)| p == "fonts/calibri/OFL.txt"),
        "{:?}",
        reopened.media.iter().map(|(p, _)| p).collect::<Vec<_>>()
    );

    let player = dir.join("player");
    std::fs::create_dir_all(&player).expect("player dir");
    std::fs::write(player.join("index.html"), "<!doctype html><html></html>").expect("index");
    let zip_out = dir.join("pkg.zip");
    let code = crate::main_with_args([
        "coursecraft-cli".into(),
        "publish".into(),
        saved.into_os_string(),
        "--player".into(),
        player.into_os_string(),
        "-o".into(),
        zip_out.clone().into_os_string(),
    ]);
    assert_eq!(code, ExitCode::SUCCESS);
    let archive = zip::ZipArchive::new(std::io::Cursor::new(std::fs::read(&zip_out).expect("zip")))
        .expect("open zip");
    assert!(
        archive
            .index_for_name("media/fonts/calibri/OFL.txt")
            .is_some()
    );
}

#[test]
fn cli_report_writes_markdown_and_json_and_exits_on_fix_items() {
    let dir = scratch_dir("test-cli-report");
    let clean = dir.join("clean.json");
    std::fs::write(&clean, A11Y_CLEAN).unwrap();
    let bad = dir.join("bad.json");
    std::fs::write(&bad, A11Y_BAD).unwrap();

    let args = |out: &std::path::Path, json: bool| crate::ReportArgs {
        standard: None,
        seeds: 1,
        no_test: false,
        by_slide: false,
        json,
        out: Some(out.to_path_buf()),
    };
    let mut sink = Vec::new();

    let md = dir.join("clean.md");
    let code = crate::run_report(&clean, &args(&md, false), &mut sink).expect("clean report");
    assert_eq!(code, ExitCode::SUCCESS);
    let text = std::fs::read_to_string(&md).unwrap();
    assert!(text.starts_with("# Course report: "), "{text}");
    assert!(text.contains("## Fix before publishing (0)"), "{text}");
    assert!(text.contains("Test course: "), "{text}");

    let json = dir.join("bad.report.json");
    let code = crate::run_report(&bad, &args(&json, true), &mut sink).expect("bad report");
    assert_eq!(code, ExitCode::FAILURE);
    let value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&json).unwrap()).unwrap();
    assert!(value["counts"]["fix_before_publishing"].as_u64().unwrap() > 0);
    assert_eq!(value["findings"][0]["bucket"], "fix_before_publishing");
    let summary = String::from_utf8(sink).unwrap();
    assert!(summary.contains("to fix before publishing"), "{summary}");

    let mut stdout = Vec::new();
    let no_test = crate::ReportArgs {
        no_test: true,
        by_slide: true,
        out: None,
        ..args(&md, false)
    };
    let code = crate::run_report(&clean, &no_test, &mut stdout).expect("no-test report");
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(
        String::from_utf8(stdout)
            .unwrap()
            .contains("Test course: not run")
    );
}

/// M79-3: CLI SCORM import checks file metadata size against the cap before reading.
#[test]
fn m79_import_scorm_refuses_file_over_size_cap_before_read() {
    let dir = scratch_dir("m79-import-scorm-cap");
    let pkg = dir.join("oversized.zip");
    std::fs::write(&pkg, vec![b'x'; 64]).expect("write oversized dummy file");
    let out = dir.join("out.ccraft");
    let err = crate::import_scorm_to_with_cap(&pkg, &out, 32).expect_err("over cap should fail");
    assert!(
        err.contains("too large"),
        "expected size-cap error before zip parsing, got: {err}"
    );
    assert!(
        !err.contains("not a readable zip"),
        "file should not be read/parsed as zip when over cap: {err}"
    );
}

#[test]
fn m43_s3_cli_player_export_and_import_round_trip() {
    let dir = scratch_dir("m43-s3-player-preset");
    let src_course = dir.join("source.ccraft");
    let dst_course = dir.join("target.ccraft");
    let preset_file = dir.join("brand.ccplayer.json");
    let out_course = dir.join("updated.ccraft");

    let mut a = coursecraft_engine::Session::blank("Source");
    a.execute(
        "course.set_player",
        &serde_json::json!({ "layout": "sidebar", "show_speed": false }),
    )
    .unwrap();
    a.execute(
        "course.set_theme",
        &serde_json::json!({ "bar": "#123456", "bar_text": "#ABCDEF", "player_mode": "light" }),
    )
    .unwrap();
    a.execute(
        "course.set_strings",
        &serde_json::json!({ "strings": { "nextSlide": "Go" } }),
    )
    .unwrap();
    let empty_media: Vec<(String, Vec<u8>)> = Vec::new();
    crate::write_ccraft_archive(&src_course, &a.course, &empty_media).unwrap();

    let b = coursecraft_engine::Session::blank("Target");
    crate::write_ccraft_archive(&dst_course, &b.course, &empty_media).unwrap();

    let export_code = crate::main_with_args([
        "coursecraft-cli".into(),
        "player".into(),
        "export".into(),
        src_course.into_os_string(),
        "-o".into(),
        preset_file.clone().into_os_string(),
    ]);
    assert_eq!(export_code, ExitCode::SUCCESS);
    assert!(preset_file.is_file());

    let import_code = crate::main_with_args([
        "coursecraft-cli".into(),
        "player".into(),
        "import".into(),
        dst_course.into_os_string(),
        preset_file.into_os_string(),
        "-o".into(),
        out_course.clone().into_os_string(),
    ]);
    assert_eq!(import_code, ExitCode::SUCCESS);

    let loaded = crate::open_ccraft_file(&out_course).unwrap();
    assert_eq!(loaded.course.title, "Target");
    assert_eq!(loaded.course.player, a.course.player);
    assert_eq!(loaded.course.theme.player, a.course.theme.player);
    assert_eq!(loaded.course.strings, a.course.strings);
}

/// Scoring by choice, driven through `simulate`: each choice's own points (negative
/// ones too) add up, clamp at 0 and cap at the question's worth.
#[test]
fn simulate_scores_by_choice_with_negative_points_and_max() {
    let course_json = serde_json::json!({
        "schema_version": 1,
        "id": "by-choice",
        "title": "By choice",
        "tracking": { "quiz": {} },
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
            "id": "q",
            "title": "Q",
            "question": {
                "kind": "multiple_response",
                "prompt": "Pick",
                "choices": [
                    { "id": "a", "text": "A", "correct": true, "points": 4 },
                    { "id": "b", "text": "B", "correct": true, "points": 3 },
                    { "id": "c", "text": "C", "correct": false, "points": -2 },
                    { "id": "d", "text": "D", "correct": false }
                ],
                "scoring": "per_answer",
                "points": 99,
                "attempts": 1
            },
            "triggers": [{
                "action": { "action": "submit_question" },
                "when": { "event": "submit" }
            }]
        }]}]
    });
    let dir = scratch_dir("test-cli-scoring-by-choice");
    let course_path = dir.join("course.json");
    std::fs::write(&course_path, course_json.to_string()).expect("write course");
    let simulate = |picks: &[&str]| -> String {
        let mut inputs = vec![serde_json::json!({ "input": "start" })];
        for pick in picks {
            inputs.push(serde_json::json!({ "input": "select_choice", "choice": pick }));
        }
        inputs.push(serde_json::json!({ "input": "submit" }));
        let inputs_path = dir.join("inputs.json");
        std::fs::write(&inputs_path, serde_json::Value::Array(inputs).to_string())
            .expect("write inputs");
        let mut out = Vec::new();
        let mut err = Vec::new();
        let _ = run_simulate(&course_path, &inputs_path, 0, false, &mut out, &mut err)
            .expect("simulate");
        String::from_utf8(out).expect("utf8")
    };
    // Both right answers: 4 + 3 of a possible 7 (the question's own 99 is not used).
    let all = simulate(&["a", "b"]);
    assert!(
        all.contains("\"raw\":7") && all.contains("\"max\":7"),
        "{all}"
    );
    // One right answer and the negative one: 4 - 2 = 2.
    let mixed = simulate(&["a", "c"]);
    assert!(
        mixed.contains("\"raw\":2") && mixed.contains("\"max\":7"),
        "{mixed}"
    );
    // Only the negative one: clamped at 0.
    let neg = simulate(&["c"]);
    assert!(
        neg.contains("\"raw\":0") && neg.contains("\"max\":7"),
        "{neg}"
    );
}

/// The form view's "Go to" on a feedback layer is a `jump_to_slide` trigger on the layer that
/// fires when the layer's timeline ends: the course moves on after the feedback.
#[test]
fn simulate_feedback_layer_go_to_jumps_when_the_layer_ends() {
    let course_json = serde_json::json!({
        "schema_version": 1,
        "id": "go-to",
        "title": "Go to",
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [
            {
                "id": "q",
                "title": "Q",
                "question": {
                    "kind": "multiple_choice",
                    "prompt": "Pick",
                    "choices": [
                        { "id": "a", "text": "A", "correct": true },
                        { "id": "b", "text": "B" }
                    ],
                    "correct_layer": "ok",
                    "attempts": 1
                },
                "layers": [{
                    "id": "ok",
                    "name": "Correct",
                    "duration_ms": 2000,
                    "triggers": [{
                        "action": { "action": "jump_to_slide", "target": { "id": "end" } },
                        "when": { "event": "timeline_ends", "layer": "ok" }
                    }]
                }],
                "triggers": [{
                    "action": { "action": "submit_question" },
                    "when": { "event": "submit" }
                }]
            },
            { "id": "end", "title": "End" }
        ]}]
    });
    let dir = scratch_dir("test-cli-feedback-go-to");
    let course_path = dir.join("course.json");
    std::fs::write(&course_path, course_json.to_string()).expect("write course");
    let inputs_path = dir.join("inputs.json");
    std::fs::write(
        &inputs_path,
        r#"[{"input":"start"},{"input":"select_choice","choice":"a"},{"input":"submit"},{"input":"tick","ms":500},{"input":"tick","ms":2000}]"#,
    )
    .expect("write inputs");
    let mut out = Vec::new();
    let mut err = Vec::new();
    let _ =
        run_simulate(&course_path, &inputs_path, 0, false, &mut out, &mut err).expect("simulate");
    let out = String::from_utf8(out).expect("utf8");
    assert!(
        out.contains("{\"effect\":\"slide_entered\",\"slide\":\"end\"}"),
        "{out}"
    );
}

/// Feedback by choice with attempts left: a wrong answer shows the Try again
/// layer first; the wrong choice's own layer shows on the final attempt.
#[test]
fn simulate_by_choice_wrong_with_attempts_left_shows_try_again_first() {
    let course_json = serde_json::json!({
        "schema_version": 1,
        "id": "by-choice-try-again",
        "title": "By choice try again",
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
            "id": "q",
            "title": "Q",
            "question": {
                "kind": "multiple_choice",
                "prompt": "Pick",
                "choices": [
                    { "id": "a", "text": "A", "correct": true, "feedback_layer": "ok" },
                    { "id": "b", "text": "B", "feedback_layer": "nope" }
                ],
                "correct_layer": "ok",
                "incorrect_layer": "nope",
                "try_again_layer": "again",
                "attempts": 2
            },
            "layers": [
                { "id": "ok", "name": "Correct", "duration_ms": 5000 },
                { "id": "nope", "name": "Incorrect", "duration_ms": 5000 },
                {
                    "id": "again",
                    "name": "Try Again",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "btn-again",
                        "kind": { "type": "button", "label": "Try again" },
                        "frame": { "x": 100, "y": 400, "w": 160, "h": 44 }
                    }],
                    "triggers": [{
                        "action": { "action": "hide_layer" },
                        "when": { "event": "click", "object": "btn-again" }
                    }]
                }
            ],
            "triggers": [{
                "action": { "action": "submit_question" },
                "when": { "event": "submit" }
            }]
        }]}]
    });
    let dir = scratch_dir("test-cli-by-choice-try-again");
    let course_path = dir.join("course.json");
    std::fs::write(&course_path, course_json.to_string()).expect("write course");
    let inputs_path = dir.join("inputs.json");
    std::fs::write(
        &inputs_path,
        r#"[{"input":"start"},{"input":"select_choice","choice":"b"},{"input":"submit"},{"input":"click","object":"btn-again"},{"input":"select_choice","choice":"b"},{"input":"submit"}]"#,
    )
    .expect("write inputs");
    let mut out = Vec::new();
    let mut err = Vec::new();
    let _ =
        run_simulate(&course_path, &inputs_path, 0, false, &mut out, &mut err).expect("simulate");
    let out = String::from_utf8(out).expect("utf8");
    let again_at = out.find("\"layer\":\"again\"").expect("try again shown");
    let nope_at = out.find("\"layer\":\"nope\"").expect("choice layer shown");
    assert!(
        again_at < nope_at,
        "try again first, choice layer on final attempt: {out}"
    );
}

#[test]
fn m89_t2_import_scorm_treats_an_uppercase_ccraft_extension_as_a_project_file() {
    let dir = scratch_dir("m89-t2-import-upper");
    let package = publish_hello_scorm(&dir);
    let out = dir.join("HELLO.CCRAFT");
    crate::import_scorm_to(&package, &out).expect("import");
    assert!(
        out.is_file(),
        "a .CCRAFT output is one archive, not a folder"
    );
    open_project(&std::fs::read(&out).expect("read")).expect("opens as a project");
}

#[test]
fn m89_t2_import_scorm_replaces_an_existing_project_atomically() {
    let dir = scratch_dir("m89-t2-import-atomic");
    let package = publish_hello_scorm(&dir);
    let out = dir.join("hello.ccraft");
    std::fs::write(&out, b"old contents").expect("seed");
    crate::import_scorm_to(&package, &out).expect("import");
    open_project(&std::fs::read(&out).expect("read")).expect("replaced by a real project");
    let leftovers: Vec<String> = std::fs::read_dir(&dir)
        .expect("dir")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".tmp"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "no temp files left behind: {leftovers:?}"
    );
}

#[test]
fn m89_t2_import_scorm_into_a_folder_writes_course_json_and_media() {
    let dir = scratch_dir("m89-t2-import-folder");
    let package = publish_hello_scorm(&dir);
    let out = dir.join("project-folder");
    crate::import_scorm_to(&package, &out).expect("import");
    assert!(out.join("course.json").is_file());
    let text = std::fs::read_to_string(out.join("course.json")).expect("read");
    Course::from_json(&text).expect("valid course.json");
}

#[test]
fn m93_t4_cli_run_patch_state_frame_and_commands_lists_patch_state() {
    assert!(
        coursecraft_engine::registry()
            .iter()
            .any(|cmd| cmd.id == "object.patch_state"),
        "commands registry must include object.patch_state"
    );

    let dir = scratch_dir("m93-t4-cli-patch-state-frame");
    let script = dir.join("script.json");
    std::fs::write(
        &script,
        r#"[
            {"command":"object.add","params":{"slide":"s-intro","id":"btn-frame","kind":{"type":"button","label":"Go"},"frame":{"x":40,"y":40,"w":120,"h":40}}},
            {"command":"object.add_state","params":{"slide":"s-intro","object":"btn-frame","state":{"name":"expanded"}}},
            {"command":"object.patch_state","params":{"slide":"s-intro","object":"btn-frame","name":"expanded","patch":{"frame":{"x":60,"y":50,"w":240,"h":90}}}}
        ]"#,
    )
    .expect("write script");
    let out = dir.join("course.json");
    let code = run(Cli {
        cmd: Cmd::Run {
            course: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../examples/hello-course/course.json"),
            script,
            out: out.clone(),
        },
    })
    .expect("run object.patch_state frame script");
    assert_eq!(code, ExitCode::SUCCESS);

    let course = Course::from_json(&std::fs::read_to_string(&out).expect("read course"))
        .expect("parse course");
    let (obj, _) = course
        .slide("s-intro")
        .expect("slide")
        .object("btn-frame")
        .expect("btn-frame");
    assert_eq!(
        obj.states[0].frame,
        Some(coursecraft_course::Rect {
            x: 60.0,
            y: 50.0,
            w: 240.0,
            h: 90.0,
        })
    );
}

#[test]
fn m104_s5_caption_only_fallback_in_folder_and_archive() {
    let dir = scratch_dir("m104-caption");
    let player = dir.join("player");
    std::fs::create_dir_all(&player).unwrap();
    std::fs::write(player.join("index.html"), "<html></html>").unwrap();
    let mut course = Course::from_json(HELLO_JSON).unwrap();
    let slide = &mut course.scenes[0].slides[0];
    let mut audio = slide.objects[0].clone();
    audio.id = "voice".into();
    audio.kind = serde_json::from_value(serde_json::json!({
        "type":"audio", "src":"voice.wav", "captions":"voice.vtt"
    }))
    .unwrap();
    slide.objects.push(audio);
    let media = [
        (
            "voice.wav".to_owned(),
            include_bytes!("../../../examples/showcase/media/chime.wav").to_vec(),
        ),
        (
            "voice.vtt".to_owned(),
            "WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nƀ\n"
                .as_bytes()
                .to_vec(),
        ),
    ];
    let loose = dir.join("course.json");
    std::fs::write(&loose, course.to_json().unwrap()).unwrap();
    std::fs::create_dir_all(dir.join("media")).unwrap();
    for (name, bytes) in &media {
        std::fs::write(dir.join("media").join(name), bytes).unwrap();
    }
    let archive = dir.join("course.ccraft");
    std::fs::write(&archive, save_project(&course, &media).unwrap()).unwrap();
    let index = coursecraft_media::system_fonts::SystemFontIndex::from_folders(&[PathBuf::from(
        env!("CARGO_MANIFEST_DIR"),
    )
    .join("../../crates/open-fonts/fonts/lato")]);
    for (i, path) in [loose, archive].into_iter().enumerate() {
        let out = dir.join(format!("package-{i}"));
        let _ = crate::run_publish(
            path,
            Some(player.clone()),
            None,
            Some(out.clone()),
            StandardArg::Scorm12,
            Some(&index),
        )
        .unwrap();
        let packaged =
            Course::from_json(&std::fs::read_to_string(out.join("course.json")).unwrap()).unwrap();
        let face = packaged.fonts.iter().find(|f| f.fallback).unwrap();
        let bytes = std::fs::read(out.join("media").join(&face.src)).unwrap();
        // Changed expectation (M106 s9, M12): skera subsets keep GPOS/GSUB,
        // so the caption fallback is subset to the used characters (ƀ)
        // instead of embedding the whole Lato face.
        assert_eq!(
            coursecraft_media::font_covers_chars(&bytes, 0, &['ƀ']),
            [true]
        );
        let lato_len = std::fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../crates/open-fonts/fonts/lato/regular.ttf"),
        )
        .unwrap()
        .len();
        assert!(
            bytes.len() < lato_len,
            "caption fallback is subset ({} bytes vs whole {lato_len})",
            bytes.len()
        );
    }
}

#[test]
fn m100_s17c_cli_validate_warns_for_missing_svg_font_in_folder_and_ccraft() {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("parse hello-course");
    course.fonts.clear();
    let slide = &mut course.scenes[0].slides[0];
    let mut pic = slide.objects[0].clone();
    pic.id = "svg-pic".to_owned();
    pic.kind = coursecraft_course::ObjectKind::Image {
        zoomable: false,
        adjust: None,
        reflection: None,
        soft_edge: None,
        effect_3d: None,
        frame: None,
        crop: None,
        src: "diagram.svg".to_owned(),
        alt: "Diagram".to_owned(),
        outline: None,
        shape: None,
        compression: None,
    };
    slide.objects.push(pic);

    let svg_bytes = br##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="60"><text x="4" y="40" font-family="NonexistentSvgFontM100" font-size="24" fill="#000">Hi</text></svg>"##;

    // 1. Validate a project folder directly (not the course.json path).
    let dir = scratch_dir("m100-s17c-validate-svg-folder");
    let project_dir = dir.join("my-course");
    std::fs::create_dir_all(project_dir.join("media")).expect("mkdir media");
    std::fs::write(
        project_dir.join("course.json"),
        course.to_json().expect("serialize course"),
    )
    .expect("write course.json");
    std::fs::write(project_dir.join("media/diagram.svg"), svg_bytes).expect("write diagram.svg");

    let mut folder_out = Vec::new();
    let folder_code = run_validate(&project_dir, &mut folder_out).expect("validate folder");
    assert_eq!(folder_code, ExitCode::SUCCESS);
    let folder_text = String::from_utf8(folder_out).expect("utf8");
    assert!(
        folder_text
            .contains("warning: /fonts — Learners without NonexistentSvgFontM100 will see Inter."),
        "folder validate must warn for missing SVG font: {folder_text}"
    );

    // 2. Validate a .ccraft archive containing the SVG.
    let ccraft_path = dir.join("my-course.ccraft");
    let archive_bytes = save_project(&course, &[("diagram.svg".to_owned(), svg_bytes.as_slice())])
        .expect("save ccraft");
    std::fs::write(&ccraft_path, archive_bytes).expect("write ccraft");

    let mut ccraft_out = Vec::new();
    let ccraft_code = run_validate(&ccraft_path, &mut ccraft_out).expect("validate ccraft");
    assert_eq!(ccraft_code, ExitCode::SUCCESS);
    let ccraft_text = String::from_utf8(ccraft_out).expect("utf8");
    assert!(
        ccraft_text
            .contains("warning: /fonts — Learners without NonexistentSvgFontM100 will see Inter."),
        ".ccraft validate must warn for missing SVG font: {ccraft_text}"
    );
}

#[test]
fn m101_t1b_cli_transcribe_list_models_and_missing_model_error() {
    use crate::{TranscribeArgs, transcribe_list_output};
    let run_transcribe = |args| crate::run_transcribe(args, crate::transcribe_input);

    let dir = scratch_dir("m101-t1b-transcribe");
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let models_dir = dir.join("models");

    // Parsing the CLI shape works (the variant is wired into dispatch).
    let cli = <Cli as clap::Parser>::try_parse_from([
        "coursecraft-cli",
        "transcribe",
        "--list-models",
        "--json",
        "--models-dir",
        models_dir.to_str().expect("utf8 path"),
    ])
    .expect("parse transcribe --list-models");
    assert!(matches!(
        cli.cmd,
        Cmd::Transcribe {
            list_models: true,
            ..
        }
    ));

    // JSON listing names every registry model, none installed in an empty dir.
    let json_text = transcribe_list_output(&models_dir, true).expect("list json");
    let rows: serde_json::Value = serde_json::from_str(&json_text).expect("json parses");
    let rows = rows.as_array().expect("array");
    assert_eq!(rows.len(), 9);
    assert!(
        rows.iter()
            .all(|r| r["installed"] == serde_json::json!(false))
    );
    let ids: Vec<&str> = rows.iter().filter_map(|r| r["id"].as_str()).collect();
    assert!(ids.contains(&"whisper-small-en"));
    assert!(ids.contains(&"wav2vec2-base-960h"));
    assert!(ids.contains(&"cohere-transcribe-2"));

    // The plain table lists them too.
    let table = transcribe_list_output(&models_dir, false).expect("list table");
    assert!(table.contains("whisper-tiny-en"));
    assert!(table.contains("not downloaded"));

    // Transcribing with a model that is not downloaded is a clean error.
    let wav_path = dir.join("narration.wav");
    std::fs::write(&wav_path, b"RIFF....WAVEfmt ").expect("write dummy wav");
    let result = run_transcribe(TranscribeArgs {
        input: Some(wav_path.clone()),
        list_models: false,
        media: None,
        model: Some("whisper-tiny-en".to_owned()),
        models_dir: Some(models_dir.clone()),
        script: None,
        out: None,
        vtt: None,
        json: false,
        device: crate::bench_speech::BenchDevice::Auto,
    });
    let message = result.expect_err("missing model must fail");
    assert!(
        message.contains("not downloaded"),
        "expected a clean not-downloaded error, got: {message}"
    );

    // Passing --script against an empty models_dir reports wav2vec2-base-960h missing,
    // not the default whisper-small-en transcriber.
    let script_path = dir.join("script.txt");
    std::fs::write(&script_path, "Hello world").expect("write script");
    let script_err = run_transcribe(TranscribeArgs {
        input: Some(wav_path.clone()),
        list_models: false,
        media: None,
        model: None,
        models_dir: Some(models_dir.clone()),
        script: Some(script_path),
        out: None,
        vtt: None,
        json: false,
        device: crate::bench_speech::BenchDevice::Auto,
    })
    .expect_err("missing aligner for --script must fail");
    assert!(
        script_err.contains("wav2vec2-base-960h"),
        "expected --script error to name wav2vec2-base-960h, got: {script_err}"
    );
    assert!(
        !script_err.contains("whisper-small-en"),
        "--script error should not ask for whisper-small-en: {script_err}"
    );

    // Passing --model wav2vec2-base-960h without --script is rejected cleanly.
    let aligner_only_err = run_transcribe(TranscribeArgs {
        input: Some(wav_path),
        list_models: false,
        media: None,
        model: Some("wav2vec2-base-960h".to_owned()),
        models_dir: Some(models_dir),
        script: None,
        out: None,
        vtt: None,
        json: false,
        device: crate::bench_speech::BenchDevice::Auto,
    })
    .expect_err("aligner model without --script must fail");
    assert!(
        aligner_only_err.contains("--script") && aligner_only_err.contains("word-timing helper"),
        "expected clear aligner-only rejection, got: {aligner_only_err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m101_t1b_cli_transcribe_ccraft_sidecar_replaces_existing() {
    use crate::{upsert_archive_media, write_ccraft_archive};

    let dir = scratch_dir("m101-t1b-ccraft-sidecar");
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let ccraft_path = dir.join("course.ccraft");
    let course = Course::from_json(HELLO_JSON).expect("parse hello");
    let sidecar_key = format!(
        "narration.wav{}",
        coursecraft_course::TRANSCRIPT_SIDECAR_SUFFIX
    );
    let initial_media = vec![
        ("narration.wav".to_owned(), b"RIFF....WAVEfmt ".to_vec()),
        (sidecar_key.clone(), br#"{"old":true}"#.to_vec()),
    ];
    write_ccraft_archive(&ccraft_path, &course, &initial_media).expect("write initial ccraft");

    let mut reopened = open_project(&std::fs::read(&ccraft_path).expect("read ccraft"))
        .expect("open initial ccraft");
    let updated_json = br#"{"updated":true}"#.to_vec();
    upsert_archive_media(
        &mut reopened.media,
        sidecar_key.clone(),
        updated_json.clone(),
    );
    write_ccraft_archive(&ccraft_path, &reopened.course, &reopened.media)
        .expect("re-write ccraft without DuplicateEntry");

    let final_proj = open_project(&std::fs::read(&ccraft_path).expect("read updated ccraft"))
        .expect("open updated ccraft");
    let sidecars: Vec<&[u8]> = final_proj
        .media
        .iter()
        .filter(|(name, _)| name == &sidecar_key)
        .map(|(_, bytes)| bytes.as_slice())
        .collect();
    assert_eq!(sidecars, vec![updated_json.as_slice()]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m101_final_cli_models_follow_config_location() {
    let root = scratch_dir("m101-final-config");
    std::fs::create_dir_all(&root).unwrap();
    let exe = root.join("coursecraft-cli");
    let normal = root.join("normal");
    let spec = coursecraft_transcribe::registry::model_spec(
        coursecraft_transcribe::ModelId::WhisperTinyEn,
    )
    .unwrap();
    for portable in [false, true] {
        if portable {
            std::fs::write(root.join(coursecraft_control::PORTABLE_MARKER), "").unwrap();
        }
        let config = coursecraft_control::resolve_config_location(Some(&exe), Some(normal.clone()));
        let models = crate::transcribe_models_from_config(config);
        let expected = if portable {
            root.join(coursecraft_control::PORTABLE_DATA_DIR)
                .join("models")
        } else {
            normal.join("models")
        };
        assert_eq!(models, expected);
        let install = models.join(spec.id.as_str());
        std::fs::create_dir_all(&install).unwrap();
        for file in spec.files {
            let f = std::fs::File::create(install.join(file.path)).unwrap();
            f.set_len(file.size).unwrap();
        }
        std::fs::write(
            install.join("installed.json"),
            serde_json::json!({"revision":spec.revision}).to_string(),
        )
        .unwrap();
        let listed: serde_json::Value =
            serde_json::from_str(&crate::transcribe_list_output(&models, true).unwrap()).unwrap();
        let row = listed
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == spec.id.as_str())
            .unwrap();
        assert_eq!(row["installed"], true);
    }
    assert_eq!(
        crate::default_transcribe_models_dir(Some(root.clone())),
        root
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn m101_final_cli_store_refuses_unreadable_transcripts_and_unsafe_implicit_paths() {
    let root = scratch_dir("m101-final-sidecar");
    let media_dir = root.join("media");
    std::fs::create_dir_all(&media_dir).unwrap();
    let folder_json = root.join("course.json");
    let archive_path = root.join("test.ccraft");
    let key = "audio.wav.transcript.json";
    let mut t = coursecraft_course::Transcript {
        schema_version: 1,
        model: "test".to_owned(),
        aligner: None,
        language: "en".to_owned(),
        duration_ms: 200,
        words: vec![coursecraft_course::TranscriptWord {
            text: "<word> & literal".to_owned(),
            start_ms: 1,
            end_ms: 1,
            confidence: None,
        }],
    };
    let valid = coursecraft_course::to_transcript_json(&t).unwrap();
    let vtt = crate::transcribe_vtt(&t).unwrap();
    let cues = coursecraft_media::parse_webvtt(vtt.as_bytes()).unwrap();
    assert_eq!(cues[0].text, "<word> & literal");
    assert_eq!((cues[0].start_ms, cues[0].end_ms), (1, 2));
    let sidecar = media_dir.join(key);
    std::fs::write(&sidecar, &valid).unwrap();
    let course = coursecraft_engine::Session::blank("Test").course;
    let media = vec![(key.to_owned(), valid.clone())];
    crate::write_ccraft_archive(&archive_path, &course, &media).unwrap();
    let prior_archive = std::fs::read(&archive_path).unwrap();
    let args = crate::TranscribeArgs {
        input: None,
        list_models: false,
        media: Some("audio.wav".to_owned()),
        model: None,
        models_dir: None,
        script: None,
        out: None,
        vtt: None,
        json: false,
        device: crate::bench_speech::BenchDevice::Auto,
    };
    t.words = vec![
        coursecraft_course::TranscriptWord {
            text: "x".repeat(128),
            start_ms: 0,
            end_ms: 1,
            confidence: None
        };
        30_000
    ];
    assert!(
        crate::store_transcript(&args, &root, None, Some(&folder_json), sidecar.clone(), &t)
            .is_err()
    );
    assert_eq!(std::fs::read(&sidecar).unwrap(), valid);
    assert!(
        crate::store_transcript(
            &args,
            &archive_path,
            Some((course, media, "audio.wav".to_owned())),
            None,
            archive_path.clone(),
            &t
        )
        .is_err()
    );
    assert_eq!(std::fs::read(&archive_path).unwrap(), prior_archive);
    #[cfg(unix)]
    {
        let sentinel = root.join("sentinel");
        std::fs::write(&sentinel, b"untouched").unwrap();
        std::fs::remove_file(&sidecar).unwrap();
        std::os::unix::fs::symlink(&sentinel, &sidecar).unwrap();
        assert!(crate::write_project_transcript(&folder_json, "audio.wav", &valid).is_err());
        assert_eq!(std::fs::read(&sentinel).unwrap(), b"untouched");
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn hunt0170_a_cli_transcribe_vtt_accepts_long_valid_word() {
    // A word of 100 chars is accepted by the transcript reader/writer
    // (MAX_WORD_CHARS is 128) and can come from a script, yet --vtt refuses
    // the whole cue because it exceeds the 84-char grouping target.
    let transcript = coursecraft_course::Transcript {
        schema_version: 1,
        model: "wav2vec2-base-960h".to_owned(),
        aligner: Some("wav2vec2-base-960h".to_owned()),
        language: "en".to_owned(),
        duration_ms: 500,
        words: vec![coursecraft_course::TranscriptWord {
            text: "a".repeat(100),
            start_ms: 0,
            end_ms: 400,
            confidence: None,
        }],
    };
    let vtt = crate::transcribe_vtt(&transcript);
    assert!(
        vtt.is_ok(),
        "valid transcript word should still produce WebVTT captions: {vtt:?}"
    );
    let mut long = transcript;
    long.duration_ms = 8000;
    long.words[0].end_ms = 8000;
    let vtt = crate::transcribe_vtt(&long).unwrap();
    let cues = coursecraft_media::parse_webvtt(vtt.as_bytes()).unwrap();
    assert_eq!(cues.first().unwrap().start_ms, 0);
    assert_eq!(cues.last().unwrap().end_ms, 8000);
    assert!(
        cues.iter()
            .all(|c| c.end_ms - c.start_ms <= 6000 && c.text.len() <= 84)
    );
    assert_eq!(
        cues.iter().map(|c| c.text.as_str()).collect::<String>(),
        long.words[0].text
    );

    let dir = scratch_dir("vtt-error");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("transcript.json");
    let args = crate::TranscribeArgs {
        input: None,
        list_models: false,
        media: None,
        model: None,
        models_dir: None,
        script: None,
        out: Some(out.clone()),
        vtt: Some(dir.clone()),
        json: false,
        device: crate::bench_speech::BenchDevice::Auto,
    };
    let error = crate::run_transcribe(args, |_, _| {
        Ok(crate::Transcription {
            input: dir.join("sample.wav"),
            archive: None,
            folder_course_json: None,
            default_out: out.clone(),
            transcript: long.clone(),
        })
    })
    .unwrap_err();
    assert!(error.contains(&dir.display().to_string()));
    assert_eq!(
        std::fs::read(out).unwrap(),
        coursecraft_course::to_transcript_json(&long).unwrap()
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn hunt0191_f_folder_publish_long_media_file_name_fails_on_temp_suffix() {
    // A 249-byte media file name is legal in a course and publishes fine to a
    // zip, but the folder writer's sibling temp name adds
    // `.<name>.tmp-<pid>-<seq>`, pushing the name over the filesystem's
    // NAME_MAX (255 bytes) and failing the folder publish.
    let scratch = scratch_dir("hunt0191-f-long-name");
    let out = scratch.join("out");
    let source = scratch.join("course.json");
    std::fs::write(&source, HELLO_JSON).expect("course");
    let long_name = format!("{}.png", "a".repeat(245));
    let files = vec![coursecraft_publish::PackageFile {
        path: format!("media/{long_name}"),
        bytes: std::sync::Arc::from(b"png".as_slice()),
    }];
    let result = crate::write_publish_folder(&out, &source, StandardArg::Web, &files);
    assert!(
        result.is_ok(),
        "a 249-byte media name must publish to a folder: {result:?}"
    );
    assert_eq!(
        std::fs::read(out.join("media").join(&long_name)).expect("published media"),
        b"png"
    );
}

#[test]
fn hunt0191_f_legacy_folder_prune_deletes_author_file_with_player_prefix() {
    // A folder with an old marker (no recorded file list) only prunes files
    // "unmistakably" written by a CourseCraft player build: an exact
    // generated name (a 16-digit hexadecimal hash) whose published script
    // and wasm pair are both present. An author's own script whose name
    // merely starts with the player prefix is not a generated name.
    let scratch = scratch_dir("hunt0191-f-player-prefix");
    let course_path = scratch.join("course.json");
    std::fs::write(&course_path, HELLO_JSON).expect("course");
    let player = m105_b1_fake_player(&scratch.join("fake-player"));
    let out_dir = scratch.join("out");
    std::fs::create_dir_all(&out_dir).expect("out dir");
    std::fs::write(
        out_dir.join("coursecraft-package.json"),
        r#"{"standard":"web"}"#,
    )
    .expect("old marker");
    let author_file = out_dir.join("coursecraft-player-notes.js");
    std::fs::write(&author_file, "// my own notes").expect("author file");

    let code = m105_b1_publish_cli(&course_path, &player, &out_dir, StandardArg::Web).expect("web");
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(
        std::fs::read_to_string(&author_file).expect("author file must survive"),
        "// my own notes"
    );
}

#[test]
fn m108_b1_unpaired_hashed_player_file_survives_legacy_prune() {
    // A lone file with a generated-looking player name is kept: only the
    // recognised script-and-wasm pair sharing one hash may be pruned from
    // a legacy folder, and when the pair cannot be recognised the file
    // stays.
    let scratch = scratch_dir("m108-b1-unpaired-player");
    let course_path = scratch.join("course.json");
    std::fs::write(&course_path, HELLO_JSON).expect("course");
    let player = m105_b1_fake_player(&scratch.join("fake-player"));
    let out_dir = scratch.join("out");
    std::fs::create_dir_all(&out_dir).expect("out dir");
    std::fs::write(
        out_dir.join("coursecraft-package.json"),
        r#"{"standard":"web"}"#,
    )
    .expect("old marker");
    let lone = out_dir.join("coursecraft-player-deadbeefcafebabe.js");
    std::fs::write(&lone, "// lone").expect("lone file");

    let code = m105_b1_publish_cli(&course_path, &player, &out_dir, StandardArg::Web).expect("web");
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(
        std::fs::read_to_string(&lone).expect("lone file must survive"),
        "// lone"
    );
}

#[test]
fn m108_b1_sibling_temp_name_fits_name_max_for_long_names() {
    // The temporary name beside a destination must fit the 255-byte file
    // name limit for any legal destination name, including one already at
    // the limit and one whose last multi-byte character crosses it.
    for target_name in [
        format!("{}.png", "a".repeat(251)),
        format!("{}é.png", "b".repeat(248)),
    ] {
        let target = Path::new("media").join(&target_name);
        let tmp = crate::sibling_temp_path(&target, "file");
        let tmp_name = tmp.file_name().expect("temp name").to_string_lossy();
        assert!(
            tmp_name.len() <= 255,
            "temp name {} bytes must fit the limit: {tmp_name}",
            tmp_name.len()
        );
        assert!(tmp_name.contains(".tmp-"), "temp name keeps its marker");
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m109_s5_native_transcoder_encodes_cut_video_when_default_cache_dir_is_none() {
    let dir = scratch_dir("m109-s5-no-cache-dir");
    // Export a tiny 2-second MP4 from a blank course.
    let mut source_course = coursecraft_engine::Session::blank("Tiny").course;
    source_course.slide_size = coursecraft_course::Size { w: 64, h: 48 };
    source_course.scenes[0].slides[0].duration_ms = 2000;
    let source_path = dir.join("tiny.json");
    std::fs::write(
        &source_path,
        source_course.to_json().expect("serialize tiny course"),
    )
    .expect("write tiny course");
    let mp4_path = dir.join("clip.mp4");
    let (code, _) = crate::run_export_mp4(
        source_path,
        mp4_path.clone(),
        64,
        10,
        Default::default(),
        false,
    )
    .expect("export tiny mp4");
    assert_eq!(code, ExitCode::SUCCESS);
    let mp4_bytes: std::sync::Arc<[u8]> =
        std::sync::Arc::from(std::fs::read(&mp4_path).expect("read mp4"));

    // Resolve the native transcoder with `None` (as when HOME/XDG_CACHE_HOME
    // is unset) and encode a cut video job: it must use the temp fallback
    // and produce an encoded MP4 instead of failing with "this publisher
    // cannot encode video".
    let transcoder = crate::native_transcoder(None);
    assert_eq!(
        transcoder.cache_dir(),
        std::env::temp_dir().join("coursecraft-transcode")
    );
    let quality = coursecraft_course::PublishSettings::default().effective_output();
    let job = coursecraft_publish::TranscodeJob {
        src: "clip.mp4",
        role: coursecraft_course::MediaRole::Video,
        bytes: &mp4_bytes,
        quality: &quality,
        slide_long_side: 64,
        progress: &|_| {},
        cancel: &|| false,
        kept_parts: &[(0, Some(1000))],
        slide_label: "slide 1",
    };
    let encoded = coursecraft_publish::MediaTranscoder::transcode(&transcoder, &job)
        .expect("cut video encodes without default cache dir")
        .expect("cut render returns encoded bytes");
    assert_eq!(encoded.ext, "mp4");
    assert!(!encoded.bytes.is_empty());
}

#[test]
fn check_package_exits_1_and_prints_the_findings_as_text_or_json() {
    let dir = scratch_dir("test-check-package");
    let zip = dir.join("not-a-package.zip");
    std::fs::write(&zip, b"not a zip").expect("write");

    let mut out = Vec::new();
    let code = crate::run_check_package(&zip, false, &mut out).expect("run");
    assert_eq!(code, ExitCode::FAILURE);
    let text = String::from_utf8(out).expect("utf8");
    assert!(text.starts_with("not ready"), "{text}");
    assert!(text.contains("PKG-NOT-ZIP"), "{text}");

    let mut out = Vec::new();
    let code = crate::run_check_package(&zip, true, &mut out).expect("run json");
    assert_eq!(code, ExitCode::FAILURE);
    let report: serde_json::Value = serde_json::from_slice(&out).expect("json");
    assert_eq!(report["ready"], false);
    assert_eq!(report["findings"][0]["rule"], "PKG-NOT-ZIP");

    let docs_cli = include_str!("../../../docs/cli.md");
    assert!(docs_cli.contains("check-package <zip>"));
    assert!(docs_cli.contains("`package_check`"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn export_mp4_replaces_a_caption_file_only_with_the_flag() {
    use clap::Parser as _;

    let cli = Cli::parse_from([
        "coursecraft-cli",
        "export-mp4",
        "course.json",
        "-o",
        "out.mp4",
        "--captions",
        "file",
        "--replace-captions",
    ]);
    assert!(matches!(
        cli.cmd,
        Cmd::ExportMp4 {
            captions: crate::CaptionArg::File,
            replace_captions: true,
            ..
        }
    ));

    let dir = scratch_dir("test-cli-export-mp4-replace");
    let out = dir.join("clip.mp4");
    let srt = dir.join("clip.srt");
    std::fs::write(&srt, "mine").expect("write the older captions");
    let course = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello-course");

    let refused = crate::run_export_mp4(
        course.clone(),
        out.clone(),
        320,
        5,
        crate::CaptionArg::File,
        false,
    )
    .expect_err("the older file stops the export");
    assert!(refused.contains("--replace-captions"), "{refused}");
    assert!(!out.exists(), "nothing was rendered");
    assert_eq!(std::fs::read_to_string(&srt).expect("read"), "mine");

    // The example has no captioned clip, so the report says the file is stale.
    let (code, json) =
        crate::run_export_mp4(course, out.clone(), 320, 5, crate::CaptionArg::File, true)
            .expect("run export-mp4");
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(out.exists());
    let json = json.expect("a report on success");
    assert!(
        json.contains("older clip.srt is still beside the video"),
        "{json}"
    );
    assert_eq!(std::fs::read_to_string(&srt).expect("read"), "mine");
}

#[test]
fn export_captions_and_review_blocks_are_read_from_the_command_line() {
    use clap::Parser as _;

    let video = Cli::parse_from([
        "coursecraft-cli",
        "export-mp4",
        "course.json",
        "-o",
        "out.mp4",
        "--captions",
        "burned",
    ]);
    assert!(matches!(
        video.cmd,
        Cmd::ExportMp4 {
            captions: crate::CaptionArg::Burned,
            replace_captions: false,
            ..
        }
    ));

    let dir = scratch_dir("test-cli-export-review-blocks");
    let out = dir.join("review.docx");
    let course = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase");
    let args: [&std::ffi::OsStr; 9] = [
        "coursecraft-cli".as_ref(),
        "export-docx".as_ref(),
        course.as_os_str(),
        "-o".as_ref(),
        out.as_os_str(),
        "--triggers".as_ref(),
        "--answers".as_ref(),
        "--alt-text".as_ref(),
        "--narration".as_ref(),
    ];
    let cli = Cli::parse_from(args);
    assert_eq!(run(cli).expect("run export-docx"), ExitCode::SUCCESS);
    let bytes = std::fs::read(&out).expect("read the Word document");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a zip");
    let mut xml = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("word/document.xml").expect("document"),
        &mut xml,
    )
    .expect("read the document text");
    for title in ["Triggers", "Answers"] {
        assert!(xml.contains(title), "{title} block is in the document");
    }
}

#[test]
fn export_docx_takes_no_captions_from_a_language_with_only_captions() {
    let dir = scratch_dir("test-cli-export-docx-captions-only");
    let project = dir.join("project");
    std::fs::create_dir_all(project.join("media")).expect("media folder");
    let clip = |id: &str, captions: Option<&str>| {
        let mut kind = serde_json::json!({ "type": "audio", "src": "voice.mp3" });
        if let Some(captions) = captions {
            kind["captions"] = captions.into();
        }
        serde_json::json!({ "id": id, "frame": { "x": 0, "y": 0, "w": 40, "h": 40 }, "kind": kind })
    };
    let course = serde_json::json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "c",
        "title": "Course",
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
            "id": "s1", "title": "One",
            "objects": [clip("spoken", Some("en.vtt")), clip("silent", None)],
        }] }],
        "languages": [{
            "tag": "fr",
            "off": ["slides", "media", "player"],
            "media": { "slide/s1/object/silent/captions": { "src": "fr.vtt" } },
        }],
    });
    std::fs::write(project.join("course.json"), course.to_string()).expect("course");
    std::fs::write(project.join("media/voice.mp3"), b"sound").expect("sound");
    for (name, words) in [("en.vtt", "Spoken words"), ("fr.vtt", "Bonjour")] {
        let vtt = format!("WEBVTT\n\n00:00.000 --> 00:01.000\n{words}\n");
        std::fs::write(project.join("media").join(name), vtt).expect("captions");
    }
    let out = dir.join("course.docx");
    let mut options = crate::review_options(false, false, false, 800, Default::default());
    options.include_narration = true;
    let code = crate::run_export_docx(project, out.clone(), options).expect("run export-docx");
    assert_eq!(code, ExitCode::SUCCESS);
    let bytes = std::fs::read(&out).expect("read the document");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a zip");
    let mut xml = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("word/document.xml").expect("document"),
        &mut xml,
    )
    .expect("read the document text");
    assert!(xml.contains("Spoken words"), "{xml}");
    assert!(!xml.contains("Bonjour"), "{xml}");
}
