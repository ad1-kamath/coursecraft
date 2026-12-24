//! M109 s10: cutting media through `run` and `batch`, and the notes
//! `validate`, `report` and `simulate` print for clips with cuts.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::CommandFactory as _;
use coursecraft_course::Course;

use crate::{Cli, Cmd, ReportArgs, run, run_report, run_simulate, run_validate};

fn scratch_dir(sub: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/agy-scratch")
        .join(sub);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// One slide with one video clip; `cuts` and `trim_end` are spliced in
/// as raw JSON so tests can pass hostile values.
fn write_cut_course(path: &Path, cuts_json: &str, trim_end_ms: u64) {
    let text = format!(
        r##"{{"schema_version":1,"id":"cut-course","title":"Cut course","scenes":[{{"id":"sc1","title":"Scene 1","slides":[{{"id":"slide1","title":"Watch","duration_ms":600000,"objects":[{{"id":"video1","kind":{{"type":"video","src":"clip.mp4","autoplay":true,"trim":{{"start_ms":0,"end_ms":{trim_end_ms}}},"cuts":{cuts_json}}},"frame":{{"x":80,"y":120,"w":640,"h":360}}}}]}}]}}]}}"##
    );
    std::fs::write(path, format!("{text}\n")).expect("write course");
}

fn cuts_of(path: &Path) -> Vec<(u64, u64)> {
    let text = std::fs::read_to_string(path).expect("read course");
    let course = Course::from_json(&text).expect("parse course");
    let slide = course.slides().next().expect("slide");
    let object = slide.object("video1").expect("video").0;
    match &object.kind {
        coursecraft_course::ObjectKind::Video { cuts, .. } => {
            cuts.iter().map(|cut| (cut.start_ms, cut.end_ms)).collect()
        }
        other => panic!("expected video, got {other:?}"),
    }
}

const CUT_AND_RESTORE: &str = r#"[
  {"command": "media.cut", "params": {"slide": "slide1", "object": "video1", "start_ms": 10000, "end_ms": 20000}},
  {"command": "media.restore", "params": {"slide": "slide1", "object": "video1", "start_ms": 14000, "end_ms": 16000}}
]"#;

/// The help example from `docs/cli.md`: cut ten seconds, put two back,
/// leaving [10000, 14000) and [16000, 20000) removed.
#[test]
fn m109_s10_run_cuts_ten_seconds_and_puts_two_back() {
    let dir = scratch_dir("m109-s10-run");
    let course_path = dir.join("course.json");
    write_cut_course(&course_path, "[]", 30_000);
    let script = dir.join("cut.json");
    std::fs::write(&script, CUT_AND_RESTORE).expect("write script");
    let out = dir.join("cut-course.json");

    let code = run(Cli {
        cmd: Cmd::Run {
            course: course_path,
            script,
            out: out.clone(),
        },
    })
    .expect("run cut script");
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(cuts_of(&out), vec![(10_000, 14_000), (16_000, 20_000)]);
}

#[test]
fn m109_s10_run_refuses_hostile_cut_times() {
    let dir = scratch_dir("m109-s10-run-hostile");
    let course_path = dir.join("course.json");
    write_cut_course(&course_path, "[]", 30_000);
    for (label, params) in [
        (
            "max",
            r#"{"slide":"slide1","object":"video1","start_ms":0,"end_ms":18446744073709551615}"#,
        ),
        (
            "past-end",
            r#"{"slide":"slide1","object":"video1","start_ms":29000,"end_ms":31000,"file_duration_ms":30000}"#,
        ),
        (
            "reversed",
            r#"{"slide":"slide1","object":"video1","start_ms":20000,"end_ms":10000}"#,
        ),
    ] {
        let script = dir.join(format!("{label}.json"));
        std::fs::write(
            &script,
            format!(r#"[{{"command":"media.cut","params":{params}}}]"#),
        )
        .expect("write script");
        let out = dir.join(format!("{label}-out.json"));
        let result = run(Cli {
            cmd: Cmd::Run {
                course: course_path.clone(),
                script,
                out: out.clone(),
            },
        });
        assert!(result.is_err(), "{label} must be refused");
        assert!(!out.exists(), "{label} must not write a course");
    }
}

#[test]
fn m109_s10_batch_applies_the_cut_script() {
    let dir = scratch_dir("m109-s10-batch");
    let course_path = dir.join("course.json");
    write_cut_course(&course_path, "[]", 30_000);
    let script = dir.join("cut.json");
    std::fs::write(&script, CUT_AND_RESTORE).expect("write script");
    let out_dir = dir.join("out");

    let code = run(Cli {
        cmd: Cmd::Batch {
            script,
            courses: vec![course_path],
            dir: None,
            in_place: false,
            out_dir: Some(out_dir.clone()),
            publish: None,
            publish_dir: None,
            player: None,
            replace_media: Vec::new(),
            dry_run: false,
        },
    })
    .expect("run batch");
    assert_eq!(code, ExitCode::SUCCESS);
    // A `course.json` input keeps its folder's name under `--out-dir`.
    assert_eq!(
        cuts_of(&out_dir.join("m109-s10-batch").join("course.json")),
        vec![(10_000, 14_000), (16_000, 20_000)]
    );
}

#[test]
fn m109_s10_validate_report_and_simulate_note_cut_clips() {
    let dir = scratch_dir("m109-s10-notes");
    let course_path = dir.join("course.json");
    write_cut_course(
        &course_path,
        r#"[{"start_ms":10000,"end_ms":14000},{"start_ms":16000,"end_ms":20000}]"#,
        30_000,
    );

    // validate: a note (not a warning) naming the parts and the kept length.
    let mut out: Vec<u8> = Vec::new();
    let _ = run_validate(&course_path, &mut out).expect("validate");
    let text = String::from_utf8(out).expect("validate output");
    assert!(text.contains("note:"), "{text}");
    assert!(text.contains("[10000, 14000)"), "{text}");
    assert!(text.contains("[16000, 20000)"), "{text}");
    assert!(text.contains("22000 ms in clip time"), "{text}");

    // report (Markdown): its own section.
    let mut out: Vec<u8> = Vec::new();
    let args = ReportArgs {
        standard: None,
        seeds: 1,
        no_test: true,
        by_slide: false,
        json: false,
        out: None,
    };
    let _ = run_report(&course_path, &args, &mut out).expect("report");
    let text = String::from_utf8(out).expect("report output");
    assert!(text.contains("Clips with removed parts"), "{text}");
    assert!(text.contains("[10000, 14000)"), "{text}");

    // report (JSON): a media_cuts field with the same facts.
    let mut out: Vec<u8> = Vec::new();
    let args = ReportArgs {
        json: true,
        ..ReportArgs {
            standard: None,
            seeds: 1,
            no_test: true,
            by_slide: false,
            json: true,
            out: None,
        }
    };
    let _ = run_report(&course_path, &args, &mut out).expect("report json");
    let text = String::from_utf8(out).expect("report json output");
    let value: serde_json::Value = serde_json::from_str(&text).expect("report json");
    let media_cuts = value["media_cuts"].as_array().expect("media_cuts");
    assert_eq!(media_cuts.len(), 1);
    assert_eq!(media_cuts[0]["object"], "video1");
    assert_eq!(media_cuts[0]["removed_ms"], 8000);
    assert_eq!(media_cuts[0]["clip_length_ms"], 22000);
    assert_eq!(media_cuts[0]["removed_parts"][1]["start_ms"], 16000);

    // simulate: the note goes to stderr, and a media_time report inside
    // the first removed part seeks to its end (14000, file time).
    let inputs = dir.join("pass.inputs.json");
    std::fs::write(
        &inputs,
        r#"[{"input":"start"},{"input":"media_time","object":"video1","at_ms":12000}]"#,
    )
    .expect("write inputs");
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let code = run_simulate(&course_path, &inputs, 0, false, &mut out, &mut err).expect("simulate");
    assert_eq!(code, ExitCode::SUCCESS);
    let err = String::from_utf8(err).expect("simulate stderr");
    assert!(err.contains("removed part"), "{err}");
    assert!(err.contains("media_time"), "{err}");
    let out = String::from_utf8(out).expect("simulate stdout");
    assert!(out.contains("14000"), "{out}");
}

#[test]
fn m109_s10_summaries_tolerate_hostile_cuts() {
    let dir = scratch_dir("m109-s10-hostile-summaries");
    let course_path = dir.join("course.json");
    // Overlapping, reversed-by-clamp and past-the-file cuts: validation
    // reports them, and the summary must still answer without panicking.
    write_cut_course(
        &course_path,
        r#"[{"start_ms":0,"end_ms":18446744073709551615},{"start_ms":5000,"end_ms":1000},{"start_ms":29000,"end_ms":31000}]"#,
        30_000,
    );
    let mut out: Vec<u8> = Vec::new();
    let _ = run_validate(&course_path, &mut out).expect("validate hostile cuts");
    let text = String::from_utf8(out).expect("output");
    assert!(text.contains("removed part"), "{text}");
}

#[test]
fn m109_s10_run_help_shows_the_cut_example() {
    let cmd = Cli::command();
    let run_cmd = cmd
        .get_subcommands()
        .find(|sub| sub.get_name() == "run")
        .expect("run subcommand");
    let help = run_cmd.clone().render_long_help().to_string();
    assert!(help.contains("media.cut"), "{help}");
    assert!(help.contains("media.restore"), "{help}");
    assert!(help.contains("14000"), "{help}");
    assert!(help.contains("publish"), "{help}");
}

#[test]
fn m109_s10_master_cut_clips_reported_by_validate_report_and_simulate() {
    let dir = scratch_dir("m109-s10-master-notes");
    let course_path = dir.join("course.json");
    let text = r##"{"schema_version":1,"id":"master-cut-course","title":"Master cut course","masters":[{"id":"m1","title":"Brand Master","duration_ms":30000,"objects":[{"id":"mvid","kind":{"type":"video","src":"master.mp4","autoplay":false,"trim":{"start_ms":0,"end_ms":20000},"cuts":[{"start_ms":4000,"end_ms":8000}]},"frame":{"x":0,"y":0,"w":640,"h":360}},{"id":"maud","kind":{"type":"audio","src":"master.wav","trim":{"start_ms":0,"end_ms":10000},"cuts":[{"start_ms":2000,"end_ms":5000}]},"frame":{"x":0,"y":0,"w":48,"h":48}}]}],"scenes":[{"id":"sc1","title":"Scene 1","slides":[{"id":"slide1","title":"Slide 1","duration_ms":10000,"master":"m1","objects":[]}]}]}"##;
    std::fs::write(&course_path, format!("{text}\n")).expect("write master course");

    // validate reports both cut clips on the master.
    let mut out: Vec<u8> = Vec::new();
    let _ = run_validate(&course_path, &mut out).expect("validate");
    let text = String::from_utf8(out).expect("validate output");
    assert!(text.contains("master.mp4"), "{text}");
    assert!(text.contains("[4000, 8000)"), "{text}");
    assert!(text.contains("master.wav"), "{text}");
    assert!(text.contains("[2000, 5000)"), "{text}");

    // report (Markdown) lists both master clips.
    let mut out: Vec<u8> = Vec::new();
    let args = ReportArgs {
        standard: None,
        seeds: 1,
        no_test: true,
        by_slide: false,
        json: false,
        out: None,
    };
    let _ = run_report(&course_path, &args, &mut out).expect("report md");
    let text = String::from_utf8(out).expect("report md output");
    assert!(text.contains("Clips with removed parts"), "{text}");
    assert!(text.contains("mvid"), "{text}");
    assert!(text.contains("maud"), "{text}");

    // report (JSON) includes both master clips in media_cuts.
    let mut out: Vec<u8> = Vec::new();
    let args = ReportArgs {
        standard: None,
        seeds: 1,
        no_test: true,
        by_slide: false,
        json: true,
        out: None,
    };
    let _ = run_report(&course_path, &args, &mut out).expect("report json");
    let text = String::from_utf8(out).expect("report json output");
    let value: serde_json::Value = serde_json::from_str(&text).expect("json");
    let media_cuts = value["media_cuts"].as_array().expect("media_cuts");
    assert_eq!(media_cuts.len(), 2, "{media_cuts:?}");
    assert!(media_cuts.iter().any(|c| c["object"] == "mvid"));
    assert!(media_cuts.iter().any(|c| c["object"] == "maud"));

    // simulate notes both master clips on stderr.
    let inputs = dir.join("inputs.json");
    std::fs::write(&inputs, r#"[{"input":"start"}]"#).expect("write inputs");
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let code = run_simulate(&course_path, &inputs, 0, false, &mut out, &mut err).expect("simulate");
    assert_eq!(code, ExitCode::SUCCESS);
    let err = String::from_utf8(err).expect("simulate stderr");
    assert!(err.contains("master.mp4"), "{err}");
    assert!(err.contains("master.wav"), "{err}");
}
