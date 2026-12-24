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

/// A WAV of `seconds` seconds (44.1 kHz stereo 16-bit), for probing.
fn wav_bytes(seconds: u32) -> Vec<u8> {
    let rate: u32 = 44_100;
    let frames = rate as usize * seconds as usize;
    let mut data = Vec::with_capacity(frames * 4);
    for i in 0..frames {
        let t = i as f32 / rate as f32;
        let s = ((t * 440.0 * std::f32::consts::TAU).sin() * 12_000.0) as i16;
        data.extend_from_slice(&s.to_le_bytes());
        data.extend_from_slice(&s.to_le_bytes());
    }
    let mut wav = Vec::with_capacity(44 + data.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&(rate * 4).to_le_bytes());
    wav.extend_from_slice(&4u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
    wav.extend_from_slice(&data);
    wav
}

/// One audio clip (`voice.wav`) in a project folder with a real media file.
fn write_audio_project(dir: &Path, name: &str, seconds: u32, cuts_json: &str) -> PathBuf {
    let folder = dir.join(name);
    std::fs::create_dir_all(folder.join("media")).expect("media dir");
    std::fs::write(folder.join("media").join("voice.wav"), wav_bytes(seconds)).expect("wav");
    let text = format!(
        r##"{{"schema_version":1,"id":"audio-course","title":"Audio course","scenes":[{{"id":"sc1","title":"Scene 1","slides":[{{"id":"slide1","title":"Listen","duration_ms":600000,"objects":[{{"id":"audio1","kind":{{"type":"audio","src":"voice.wav","cuts":{cuts_json}}},"frame":{{"x":80,"y":120,"w":640,"h":360}}}}]}}]}}]}}"##
    );
    std::fs::write(folder.join("course.json"), format!("{text}\n")).expect("course");
    folder
}

/// B6: `run` fills in the real file length for `media.*` when the caller
/// leaves `file_duration_ms` out, so a cut of the whole 2 s clip (or one
/// leaving a 64 ms tail) is refused instead of stored.
#[test]
fn m109_b6_run_fills_file_duration_and_refuses_cut_of_whole_clip() {
    let dir = scratch_dir("m109-b6-run-fill");
    let folder = write_audio_project(&dir, "proj", 2, "[]");
    for (label, params) in [
        (
            "whole",
            r#"{"slide":"slide1","object":"audio1","start_ms":0,"end_ms":5000}"#,
        ),
        (
            "tail",
            r#"{"slide":"slide1","object":"audio1","start_ms":0,"end_ms":1936}"#,
        ),
    ] {
        let script = dir.join(format!("{label}.json"));
        std::fs::write(
            &script,
            format!(r#"[{{"command":"media.cut","params":{params}}}]"#),
        )
        .expect("script");
        let out = dir.join(format!("{label}-out.json"));
        let result = run(Cli {
            cmd: Cmd::Run {
                course: folder.clone(),
                script,
                out: out.clone(),
            },
        });
        assert!(
            result.is_err(),
            "{label} must be refused once the real length is known"
        );
        assert!(!out.exists(), "{label} must not write a course");
    }
}

/// B6/F1: `validate` probes the real file: a cut past the end warns that
/// it removes nothing, and removing the whole clip is an error.
#[test]
fn m109_b6_validate_uses_real_file_length_for_cuts() {
    let dir = scratch_dir("m109-b6-validate-length");
    let past = write_audio_project(&dir, "past", 2, r#"[{"start_ms":9000,"end_ms":10000}]"#);
    let mut out: Vec<u8> = Vec::new();
    let code = run_validate(&past, &mut out).expect("validate past-end cut");
    let text = String::from_utf8(out).expect("validate output");
    assert_eq!(code, ExitCode::SUCCESS, "{text}");
    assert!(text.contains("warning:"), "{text}");
    assert!(text.contains("removes nothing"), "{text}");
    assert!(!text.contains("Publishing renders only"), "{text}");

    let whole = write_audio_project(&dir, "whole", 2, r#"[{"start_ms":0,"end_ms":5000}]"#);
    let mut out: Vec<u8> = Vec::new();
    let code = run_validate(&whole, &mut out).expect("validate whole-clip cut");
    let text = String::from_utf8(out).expect("validate output");
    assert_eq!(code, ExitCode::FAILURE, "{text}");
    assert!(text.contains("error:"), "{text}");

    // Mixed valid [500, 1000) + past-end [9000, 10000) on a 2 s WAV:
    // validate must still warn about [9000, 10000) removing nothing.
    let mixed = write_audio_project(
        &dir,
        "mixed",
        2,
        r#"[{"start_ms":500,"end_ms":1000},{"start_ms":9000,"end_ms":10000}]"#,
    );
    let mut out: Vec<u8> = Vec::new();
    let code = run_validate(&mixed, &mut out).expect("validate mixed cuts");
    let text = String::from_utf8(out).expect("validate mixed output");
    assert_eq!(code, ExitCode::SUCCESS, "{text}");
    assert!(text.contains("warning:"), "{text}");
    assert!(text.contains("[9000, 10000)"), "{text}");
    assert!(text.contains("removes nothing"), "{text}");

    // A cut that stops 10 ms short of the real end still publishes, so
    // the leftover is a warning and nothing says publishing will fail.
    let sliver = write_audio_project(&dir, "sliver", 2, r#"[{"start_ms":500,"end_ms":1990}]"#);
    let mut out: Vec<u8> = Vec::new();
    let code = run_validate(&sliver, &mut out).expect("validate sliver");
    let text = String::from_utf8(out).expect("validate sliver output");
    assert_eq!(code, ExitCode::SUCCESS, "{text}");
    assert!(text.contains("only 10 ms is kept from 1990 ms"), "{text}");
    assert!(!text.contains("Publishing will fail"), "{text}");

    // Report Markdown on whole-clip cut [0, 5000) on a 2 s WAV: shows the
    // error (and Fix before publishing >= 1) and never promises to render.
    let mut out: Vec<u8> = Vec::new();
    let args = ReportArgs {
        standard: None,
        seeds: 1,
        no_test: true,
        by_slide: false,
        json: false,
        out: None,
    };
    let _ = run_report(&whole, &args, &mut out).expect("report whole-clip cut");
    let text = String::from_utf8(out).expect("report md output");
    assert!(text.contains("## Fix before publishing (1)"), "{text}");
    assert!(
        text.contains("leave nothing of the clip to keep"),
        "report Markdown must show the cut error: {text}"
    );
    assert!(
        !text.contains("Publishing renders only"),
        "report Markdown must not promise a render that publish refuses: {text}"
    );
}

/// B6/F4: cut notes for a master or question-bank clip carry the object's
/// real path and say master / question bank, in validate and report JSON.
#[test]
fn m109_b6_master_and_bank_notes_use_real_paths() {
    let dir = scratch_dir("m109-b6-real-paths");
    let course_path = dir.join("course.json");
    let text = r##"{"schema_version":1,"id":"paths-course","title":"Paths course","masters":[{"id":"m1","title":"Brand Master","duration_ms":30000,"objects":[{"id":"mvid","kind":{"type":"video","src":"master.mp4","trim":{"start_ms":0,"end_ms":20000},"cuts":[{"start_ms":4000,"end_ms":8000}]},"frame":{"x":0,"y":0,"w":640,"h":360}}]}],"banks":[{"id":"b1","title":"Questions","slides":[{"id":"q1","title":"Q1","objects":[{"id":"bvid","kind":{"type":"video","src":"bank.mp4","trim":{"start_ms":0,"end_ms":20000},"cuts":[{"start_ms":2000,"end_ms":5000}]},"frame":{"x":0,"y":0,"w":640,"h":360}}]}]}],"scenes":[{"id":"sc1","title":"Scene 1","slides":[{"id":"slide1","title":"Slide 1","duration_ms":10000,"master":"m1","objects":[]}]}]}"##;
    std::fs::write(&course_path, format!("{text}\n")).expect("write course");

    let mut out: Vec<u8> = Vec::new();
    let _ = run_validate(&course_path, &mut out).expect("validate");
    let text = String::from_utf8(out).expect("validate output");
    assert!(text.contains("/masters/0/objects/0"), "{text}");
    assert!(text.contains("/banks/0/slides/0/objects/0"), "{text}");
    assert!(text.contains("on master"), "{text}");
    assert!(text.contains("question bank"), "{text}");
    assert!(!text.contains("/slides/m1/objects/mvid"), "{text}");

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
    assert!(
        media_cuts
            .iter()
            .any(|c| c["path"] == "/masters/0/objects/0" && c["container"] == "master"),
        "{media_cuts:?}"
    );
    assert!(
        media_cuts
            .iter()
            .any(|c| c["path"] == "/banks/0/slides/0/objects/0" && c["container"] == "bank"),
        "{media_cuts:?}"
    );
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
