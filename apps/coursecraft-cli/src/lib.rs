//! `coursecraft-cli`: the headless front door. Everything here goes through the
//! same crates the editor uses, so agents and CI see exactly what learners get.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use coursecraft_course::{AuditReport, AuditSeverity, Course, Issue, ObjectKind, Severity};
use coursecraft_engine::{Session, registry};
use coursecraft_format::translation::{TranslationFormat, export_translation, parse_translation};
use coursecraft_logic::{Effect, Input, Player};
use coursecraft_publish::{
    CachedTranscoder, MediaTranscoder, PackageFile, PackageInput, PackageStandard, PublishPhase,
    PublishProgress, ReviewOptions, build_package_standard_with_folders, build_review_files,
    default_cache_dir, zip_package_to_with_progress,
};
use coursecraft_scorm::Standard;
use coursecraft_xapi::Flavor;
use serde::Deserialize;

mod batch;
#[cfg(test)]
mod batch_tests;
pub(crate) mod bench_speech;
#[cfg(test)]
mod bench_speech_tests;
mod languages;
#[cfg(test)]
mod m104_s9_tests;
#[cfg(test)]
mod m105_s10_tests;
#[cfg(test)]
mod m109_s10_tests;
#[cfg(test)]
mod m110_b2_tests;
#[cfg(test)]
mod m110_s10_tests;
#[cfg(test)]
mod m110_s6_tests;
#[cfg(test)]
mod m112_s10_tests;
#[cfg(test)]
mod render_layer_tests;
#[cfg(test)]
mod tests;
mod themes;

/// Package standard accepted by `--standard`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
enum StandardArg {
    #[default]
    Scorm12,
    Scorm2004,
    Cmi5,
    Xapi,
    Lti,
    Web,
    /// A self-contained review copy (`review.html`), not an LMS package.
    Review,
    /// A Common Cartridge (`.imscc`): pages and quizzes the LMS holds itself.
    Cartridge,
}

impl StandardArg {
    /// The LMS/web package standard, or `None` for `Review`, which is built
    /// by [`build_review_files`] instead of the package builder.
    fn as_package_standard(self) -> Option<PackageStandard> {
        match self {
            StandardArg::Scorm12 => Some(PackageStandard::Scorm(Standard::Scorm12)),
            StandardArg::Scorm2004 => Some(PackageStandard::Scorm(Standard::Scorm2004)),
            StandardArg::Cmi5 => Some(PackageStandard::Xapi(Flavor::Cmi5)),
            StandardArg::Xapi => Some(PackageStandard::Xapi(Flavor::Xapi)),
            StandardArg::Lti => Some(PackageStandard::Lti),
            StandardArg::Web => Some(PackageStandard::Web),
            StandardArg::Review => None,
            StandardArg::Cartridge => Some(PackageStandard::Cartridge),
        }
    }

    /// The id a folder publish writes into its marker file.
    fn marker_id(self) -> &'static str {
        match self {
            StandardArg::Scorm12 => "scorm12",
            StandardArg::Scorm2004 => "scorm2004",
            StandardArg::Cmi5 => "cmi5",
            StandardArg::Xapi => "xapi",
            StandardArg::Lti => "lti",
            StandardArg::Web => "web",
            StandardArg::Review => "review",
            StandardArg::Cartridge => "cartridge",
        }
    }

    /// The marker file a folder publish writes its recorded file list into.
    fn marker_name(self) -> &'static str {
        if self == StandardArg::Review {
            coursecraft_publish::REVIEW_MARKER
        } else {
            coursecraft_publish::PACKAGE_MARKER
        }
    }
}

#[derive(Parser)]
#[command(name = "coursecraft-cli", version, about = "Headless CourseCraft")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Print the guide for AI agents: setup, every command, and how to work.
    Guide,
    /// Create a blank course.
    New {
        out: PathBuf,
        #[arg(long, default_value = "Untitled course")]
        title: String,
    },
    /// Check a course; exits 1 on errors. Clips with removed parts are
    /// noted with the parts they lose, in file time. A `.cctheme` theme pack is
    /// checked as a pack.
    Validate {
        course: PathBuf,
        /// Print the problems as one JSON object.
        #[arg(long)]
        json: bool,
    },
    /// Check that a published zip is ready for an LMS: the standard is found by
    /// itself, then the manifest, launch page, files and paths; exits 1 when not.
    CheckPackage {
        zip: PathBuf,
        /// Print the report as one JSON object.
        #[arg(long)]
        json: bool,
    },
    /// Automatically test pass, fail, resume and LMS reporting for a course; exits 1 on failure.
    Prove {
        course: PathBuf,
        #[arg(long, value_enum)]
        standard: Option<StandardArg>,
        #[arg(long, default_value_t = 10)]
        seeds: u32,
        #[arg(long)]
        json: bool,
    },
    /// Course report: every publish check and the Test course results, sorted
    /// into Fix before publishing, Check in Preview and Nothing to do; exits 1
    /// when anything must be fixed before publishing. Clips with removed
    /// parts get their own section.
    Report {
        /// Path to course.json, a project folder or a .ccraft archive.
        course: PathBuf,
        /// Check for this target (some checks depend on it). Defaults to the
        /// last publish target, else SCORM 1.2.
        #[arg(long, value_enum)]
        standard: Option<StandardArg>,
        /// Question bank draws for Test course.
        #[arg(long, default_value_t = 10)]
        seeds: u32,
        /// Skip Test course (Course Autopilot) and report the static checks only.
        #[arg(long)]
        no_test: bool,
        /// Group the report by slide instead of by issue.
        #[arg(long)]
        by_slide: bool,
        /// Print JSON instead of Markdown.
        #[arg(long)]
        json: bool,
        /// Write the report to this file instead of standard output.
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Check a course for accessibility problems; exits 1 on errors.
    #[command(name = "a11y-check")]
    A11yCheck {
        /// Path to course.json or .ccraft archive.
        course: PathBuf,
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Say in plain words what differs between two courses; exits 1 when they differ.
    Diff {
        /// The earlier course: a course.json, a folder or a .ccraft archive.
        a: PathBuf,
        /// The later course.
        b: PathBuf,
        /// Print the changes as a JSON array.
        #[arg(long)]
        json: bool,
    },
    /// Unpack a .ccraft into a project folder (for git).
    Unpack {
        /// The .ccraft archive to unpack.
        archive: PathBuf,
        /// The folder to create; it must not exist or must be empty.
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Pack a project folder into a .ccraft archive.
    Pack {
        /// A project folder holding course.json.
        folder: PathBuf,
        /// The .ccraft file to write.
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Play a course headlessly: feed inputs (JSON array) and print effects as JSON lines.
    /// `media_time` inputs are in file time: a report inside a removed part
    /// seeks to that part's end and cues inside it do not fire.
    Simulate {
        course: PathBuf,
        inputs: PathBuf,
        /// Draw seed for question banks (default 0).
        #[arg(long, default_value_t = 0)]
        seed: u32,
        /// Exit non-zero if any runtime warning is reported.
        #[arg(long)]
        strict: bool,
    },
    /// Apply a script of engine commands: JSON array of {"command": id, "params": {...}}.
    ///
    /// Cutting media works here as in the editor, in file time. To remove
    /// ten seconds (10000..20000 ms) from the video `video1` on slide
    /// `slide1` and put two seconds back (14000..16000 ms), leaving two
    /// removed parts, the script is:
    ///
    /// [{"command": "media.cut", "params": {"slide": "slide1", "object": "video1", "start_ms": 10000, "end_ms": 20000}}, {"command": "media.restore", "params": {"slide": "slide1", "object": "video1", "start_ms": 14000, "end_ms": 16000}}]
    ///
    /// Then `coursecraft-cli publish <out> -o lesson.zip` renders a new
    /// file holding only the kept parts. The same commands work through
    /// `batch` and the MCP `command_run`/`command_batch` tools.
    Run {
        course: PathBuf,
        script: PathBuf,
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Add quiz questions from a CSV file to a question bank.
    #[command(name = "import-questions")]
    ImportQuestions {
        course: PathBuf,
        /// The CSV file (see examples/questions.csv).
        csv: PathBuf,
        #[arg(short, long)]
        out: PathBuf,
        /// Bank to add to (made if missing). Default: a new bank.
        #[arg(long)]
        bank: Option<String>,
    },
    /// Run one engine script on many courses and print a table of results.
    Batch {
        /// The script, in the same format as `run`.
        script: PathBuf,
        /// Courses: `.ccraft` files, project folders or `course.json`.
        courses: Vec<PathBuf>,
        /// Also take every course directly inside this folder.
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Save each changed course over itself, safely.
        #[arg(long)]
        in_place: bool,
        /// Write each course to this folder instead.
        #[arg(long)]
        out_dir: Option<PathBuf>,
        /// Also build a package per course.
        #[arg(long, value_enum)]
        publish: Option<StandardArg>,
        /// Where `--publish` writes the packages.
        #[arg(long)]
        publish_dir: Option<PathBuf>,
        /// The built player files `--publish` needs.
        #[arg(long)]
        player: Option<PathBuf>,
        /// Swap a media file's bytes: `<path-in-course>=<file>`. Repeatable.
        #[arg(long = "replace-media")]
        replace_media: Vec<String>,
        /// Write nothing; show what would change.
        #[arg(long)]
        dry_run: bool,
    },
    /// Review comments stored in a course: list them or export them as CSV.
    Comments {
        #[command(subcommand)]
        action: CommentsCmd,
    },
    /// Merge reviewers' feedback CSV files into a course's comments and
    /// print the merge summary; exits 1 when any rows were rejected. Without
    /// `-o` the course is updated in place.
    #[command(name = "import-feedback")]
    ImportFeedback {
        /// Path to course.json, a project folder or a .ccraft archive.
        course: PathBuf,
        /// Reviewer export files (CSV). At most 100 files and 32 MiB in all.
        #[arg(required = true, num_args = 1..)]
        csvs: Vec<PathBuf>,
        /// Write the updated course here instead of updating the input.
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// List the slide designs, and for each slide which fit and why the others do not.
    Designs {
        course: PathBuf,
        /// Only this slide. Repeatable.
        #[arg(long = "slide")]
        slides: Vec<String>,
        /// Print one JSON object.
        #[arg(long)]
        json: bool,
    },
    /// Change the design of one or more slides, keeping their content.
    #[command(name = "set-design")]
    SetDesign {
        course: PathBuf,
        /// The slide to change. Repeatable.
        #[arg(long = "slide", required = true)]
        slides: Vec<String>,
        /// `builtin:<key>` or a layout id (see `designs`).
        #[arg(long)]
        design: String,
        /// Change even when the design has no place for some content, which stays put.
        #[arg(long)]
        keep_leftovers: bool,
        #[arg(short, long)]
        out: PathBuf,
        /// Print the result as one JSON object.
        #[arg(long)]
        json: bool,
    },
    /// List the built-in theme packs.
    Packs {
        /// Print one JSON object.
        #[arg(long)]
        json: bool,
    },
    /// Apply a theme pack to a course: its colours, fonts, slide designs and templates.
    #[command(name = "apply-pack")]
    ApplyPack {
        course: PathBuf,
        /// A `.cctheme` file or `builtin:<key>` (see `packs`).
        pack: String,
        /// One of the pack's colour variants.
        #[arg(long)]
        variant: Option<String>,
        /// Take the pack's colours and fonts only, not its designs or templates.
        #[arg(long)]
        colors_only: bool,
        /// Leave out the pack's slide templates.
        #[arg(long)]
        no_templates: bool,
        /// Say what would change and write nothing.
        #[arg(long)]
        preview: bool,
        /// Print the report as one JSON object.
        #[arg(long)]
        json: bool,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Save the course's look as a theme pack file.
    #[command(name = "save-pack")]
    SavePack {
        course: PathBuf,
        /// The `.cctheme` file to write. A pack already there keeps its id.
        #[arg(short, long)]
        out: PathBuf,
        /// The pack's name (default: the course title).
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        author: Option<String>,
        #[arg(long)]
        licence: Option<String>,
        /// Print the result as one JSON object.
        #[arg(long)]
        json: bool,
    },
    /// List engine commands.
    Commands,
    /// Print the SCORM 1.2 imsmanifest.xml for a course.
    Manifest { course: PathBuf },
    /// Publish a course to a SCORM, cmi5, xAPI or LTI package.
    Publish {
        course: PathBuf,
        /// Built player folder (defaults to `target/player-dist` if present).
        #[arg(long)]
        player: Option<PathBuf>,
        #[arg(short, long)]
        out: Option<PathBuf>,
        #[arg(long)]
        out_dir: Option<PathBuf>,
        /// Standard to publish for.
        #[arg(long, value_enum, default_value = "scorm12")]
        standard: StandardArg,
        /// Publish one language of the course alone, the main one or a further
        /// one. Without it, a course in several languages goes into one
        /// package, and learners choose.
        #[arg(long, conflicts_with = "each_language")]
        language: Option<String>,
        /// Publish one package per language: the language's tag goes into the
        /// zip's name, and names a folder in `--out-dir`.
        #[arg(long)]
        each_language: bool,
    },
    /// Write a copy of a course in one of its languages, to check, render,
    /// test or export it as a course in one language.
    #[command(name = "one-language")]
    OneLanguage {
        /// Path to course.json or .ccraft archive.
        course: PathBuf,
        /// The language: the main one or a further one.
        #[arg(long)]
        language: String,
        /// Output course.json, .ccraft or directory (never the input).
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Import a Storyline (.story) project into a .ccraft project or a folder
    /// (experimental: partial support).
    #[command(name = "import-story")]
    ImportStory {
        project: PathBuf,
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Import a SCORM 1.2 or 2004 package (.zip) into a .ccraft project or a folder.
    #[command(name = "import-scorm")]
    ImportScorm {
        package: PathBuf,
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Import a PowerPoint (.pptx) presentation.
    #[command(name = "import-pptx")]
    ImportPptx {
        deck: PathBuf,
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Export a course to an MP4 video.
    #[command(name = "export-mp4")]
    ExportMp4 {
        /// Path to course.json or .ccraft archive.
        course: PathBuf,
        /// Output .mp4 path.
        #[arg(short, long)]
        out: PathBuf,
        /// Video width in pixels (default 1280).
        #[arg(long, default_value_t = 1280)]
        width: u32,
        /// Frames per second (default 30).
        #[arg(long, default_value_t = 30)]
        fps: u32,
        /// Captions: none, an .srt file beside the video, or in the picture.
        #[arg(long, value_enum, default_value_t = CaptionArg::None)]
        captions: CaptionArg,
        /// With `--captions file`: replace an .srt file that is already there.
        #[arg(long)]
        replace_captions: bool,
    },
    /// Export a PDF for review: one page per slide, with notes and text.
    #[command(name = "export-pdf")]
    ExportPdf {
        /// Path to course.json or .ccraft archive.
        course: PathBuf,
        /// Output .pdf path.
        #[arg(short, long)]
        out: PathBuf,
        /// Add a page for every slide layer.
        #[arg(long)]
        layers: bool,
        /// Leave out the slide notes.
        #[arg(long)]
        no_notes: bool,
        /// Leave out the slide text.
        #[arg(long)]
        no_text: bool,
        /// Picture width in pixels (default 1600, clamp 320..=2400).
        #[arg(long, default_value_t = 1600)]
        width: u32,
        #[command(flatten)]
        extras: ReviewExtras,
    },
    /// Export a Word document for review: one page per slide, with notes and text.
    #[command(name = "export-docx")]
    ExportDocx {
        /// Path to course.json or .ccraft archive.
        course: PathBuf,
        /// Output .docx path.
        #[arg(short, long)]
        out: PathBuf,
        /// Add a page for every slide layer.
        #[arg(long)]
        layers: bool,
        /// Leave out the slide notes.
        #[arg(long)]
        no_notes: bool,
        /// Leave out the slide text.
        #[arg(long)]
        no_text: bool,
        /// Picture width in pixels (default 1600, clamp 320..=2400).
        #[arg(long, default_value_t = 1600)]
        width: u32,
        #[command(flatten)]
        extras: ReviewExtras,
    },
    /// Export every learner-visible string for translation.
    #[command(name = "export-xliff")]
    ExportXliff {
        /// Path to course.json or .ccraft archive.
        course: PathBuf,
        /// BCP 47 language tag to translate into.
        #[arg(long)]
        target_language: String,
        /// File format: XLIFF 1.2, XLIFF 2.0 or CSV.
        #[arg(long, default_value = "xliff", value_parser = ["xliff", "xliff2", "csv"])]
        format: String,
        /// Output file path.
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Apply an XLIFF 1.2, XLIFF 2.0 or CSV translation, writing a translated copy.
    #[command(name = "import-xliff")]
    ImportXliff {
        /// Path to course.json or .ccraft archive.
        course: PathBuf,
        /// Input translation file.
        xliff: PathBuf,
        /// Further language of the course the file goes into. Without it, the
        /// file's own target language, when the course has it.
        #[arg(long)]
        language: Option<String>,
        /// Output course.json, .ccraft or directory (never the input).
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Render a slide to PNG without a window.
    Render {
        /// Path to course.json or .ccraft archive.
        course: PathBuf,
        /// Slide identifier to render.
        #[arg(long)]
        slide: String,
        /// Image width in pixels (default 1280, clamp 16..=4096).
        #[arg(long, default_value = "1280")]
        width: u32,
        /// Rendering mode: authoring or player (default authoring).
        #[arg(long, default_value = "authoring")]
        mode: String,
        /// Specific layers to compose on top.
        #[arg(long = "layer")]
        layer: Vec<String>,
        /// Timestamp in milliseconds to tick to (player mode only).
        #[arg(long)]
        at_ms: Option<u32>,
        /// Output PNG path.
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Call a method on a running editor through the control channel.
    Editor {
        /// JSON-RPC method name, e.g. commands.list, command.run, course.get.
        method: String,
        /// Method parameters as a JSON string.
        #[arg(default_value = "{}")]
        params: String,
        /// Override path to application config directory containing control.json.
        #[arg(long)]
        config_dir: Option<PathBuf>,
    },
    /// Snapshot the editor UI to a PNG file.
    #[command(name = "snapshot-editor")]
    SnapshotEditor {
        /// Path to course.json or .ccraft archive.
        #[arg(required_unless_present_any = ["list_windows", "blank", "welcome"])]
        course: Option<PathBuf>,
        /// Theme mode: dark or light (default dark).
        #[arg(long, default_value = "dark")]
        theme: String,
        /// Size in points, formatted as WxH (default 1440x900).
        #[arg(long, default_value = "1440x900")]
        size: String,
        /// Scale factor (pixels per point, default 2.0).
        #[arg(long, default_value = "2.0")]
        scale: f32,
        /// Selected slide ID.
        #[arg(long)]
        slide: Option<String>,
        /// Selected object ID.
        #[arg(long)]
        object: Option<String>,
        /// Inspector tab: format, animate, or slide.
        #[arg(long)]
        inspector: Option<String>,
        /// Bottom panel tab: timeline, states, triggers, variables, or question.
        #[arg(long)]
        bottom: Option<String>,
        /// Render welcome screen instead of editor panels.
        #[arg(long)]
        welcome: bool,
        /// Open the keyboard shortcuts dialog.
        #[arg(long)]
        shortcuts: bool,
        /// Display a specific coach mark step (1, 2, or 3).
        #[arg(long)]
        coach: Option<u8>,
        /// Open the in-editor learner preview window.
        #[arg(long)]
        preview: bool,
        /// Show AI Settings on the Agents tab.
        #[arg(long)]
        connect_agent: bool,
        /// Snapshot a blank course.
        #[arg(long)]
        blank: bool,
        /// Open one editor window or dialog by name (see --list-windows).
        #[arg(long)]
        window: Option<String>,
        /// Language of the interface, as its code: hi, ar, pt-br (default English).
        #[arg(long)]
        language: Option<String>,
        /// Print the names --window accepts and exit.
        #[arg(long)]
        list_windows: bool,
        /// Output PNG path.
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Snapshot the learner player UI to a PNG file.
    #[command(name = "snapshot-player")]
    SnapshotPlayer {
        /// Path to course.json or .ccraft archive.
        course: PathBuf,
        /// Slide ID to open (default: the course start slide).
        #[arg(long)]
        slide: Option<String>,
        /// Size in points, formatted as WxH (default 1280x720).
        #[arg(long, default_value = "1280x720")]
        size: String,
        /// Scale factor (pixels per point, default 2.0).
        #[arg(long, default_value = "2.0")]
        scale: f32,
        /// Player state: playing, paused, hidden, drawer, ended, loading, or start.
        #[arg(long, default_value = "playing")]
        state: String,
        /// Output PNG path.
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Export or import a portable `.ccplayer.json` player preset.
    Player {
        #[command(subcommand)]
        action: PlayerCmd,
    },
    /// Transcribe audio or video to word times (offline models, desktop only).
    Transcribe {
        /// Audio/video file, or a project (.ccraft, project folder, course.json) with --media.
        input: Option<PathBuf>,
        /// List the transcription models and whether each is downloaded.
        #[arg(long)]
        list_models: bool,
        /// Media path inside the project (for example `narration.wav`).
        #[arg(long)]
        media: Option<String>,
        /// Model slug, such as `whisper-small-en` (default `whisper-small-en`).
        #[arg(long)]
        model: Option<String>,
        /// Folder holding downloaded models.
        #[arg(long)]
        models_dir: Option<PathBuf>,
        /// Text file with an exact script to align instead of transcribing.
        #[arg(long)]
        script: Option<PathBuf>,
        /// Transcript JSON output path (default: beside the media file).
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Also write WebVTT captions to this path.
        #[arg(long)]
        vtt: Option<PathBuf>,
        /// Print JSON instead of plain text.
        #[arg(long)]
        json: bool,
        /// Compute device: cpu, metal, or auto (default). Auto uses Metal on
        /// macOS when it works, unless the saved "Use CPU for speech models"
        /// preference says otherwise.
        #[arg(long, value_enum, default_value = "auto")]
        device: bench_speech::BenchDevice,
    },
    /// Measure the local speech models (load, run time, memory, accuracy).
    #[command(name = "bench-speech")]
    BenchSpeech {
        /// Model to measure: whisper-tiny-en, whisper-base-en,
        /// whisper-small-en, parakeet, cohere-nano, cohere-full, aligner,
        /// kokoro, or all (default).
        #[arg(long, default_value = "all")]
        model: String,
        /// Folder holding the downloaded models (default `~/Models/coursecraft`).
        #[arg(long)]
        models_dir: Option<PathBuf>,
        /// Folder holding the sample narrations (default `<models-dir>/samples`).
        #[arg(long)]
        samples: Option<PathBuf>,
        /// Compute device: cpu, metal, or auto (default).
        #[arg(long, value_enum, default_value = "auto")]
        device: bench_speech::BenchDevice,
        /// Measured runs per sample after one warm-up (default 3).
        #[arg(long, default_value_t = 3)]
        repeats: u32,
        /// Chunk overlap in seconds to measure transcribers with
        /// (default 0: each model's measured registry overlap).
        #[arg(long, default_value_t = 0)]
        overlap_secs: u32,
        /// Also write the full report as JSON to this file.
        #[arg(long)]
        json: Option<PathBuf>,
        /// Reference Kokoro WAV to compare new audio against.
        #[arg(long)]
        reference: Option<PathBuf>,
        /// Also write the Kokoro audio to this WAV file.
        #[arg(long)]
        wav_out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum CommentsCmd {
    /// List a course's review comments, optionally only those with one status.
    List {
        /// Path to course.json, a project folder or a .ccraft archive.
        course: PathBuf,
        /// Only list comments with this status: `open`, `fixed`, or `won't fix`.
        #[arg(long)]
        status: Option<String>,
        /// Print JSON instead of plain text.
        #[arg(long)]
        json: bool,
    },
    /// Export a course's review comments as a review CSV file.
    Export {
        /// Path to course.json, a project folder or a .ccraft archive.
        course: PathBuf,
        /// Output CSV path.
        #[arg(short, long)]
        out: PathBuf,
    },
}

#[derive(Subcommand)]
enum PlayerCmd {
    /// Export a course's player settings, chrome theme and labels to a `.ccplayer.json` preset.
    Export {
        /// Path to course.json, a project folder or a .ccraft archive.
        course: PathBuf,
        /// Output `.ccplayer.json` file path.
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Import a `.ccplayer.json` preset into a course.
    Import {
        /// Path to course.json, a project folder or a .ccraft archive.
        course: PathBuf,
        /// Path to `.ccplayer.json` preset file.
        file: PathBuf,
        /// Output course path (.ccraft, course.json, or project folder).
        #[arg(short, long)]
        out: PathBuf,
    },
}

#[derive(Deserialize)]
struct Step {
    #[serde(alias = "id")]
    command: String,
    #[serde(default)]
    params: serde_json::Value,
}

type Res<T> = Result<T, String>;

struct DiskCliMedia(PathBuf);
impl coursecraft_render::MediaSource for DiskCliMedia {
    fn get(&self, src: &str) -> coursecraft_render::MediaFetch {
        if !coursecraft_format::is_safe_relative_path(src) {
            return coursecraft_render::MediaFetch::Missing;
        }
        match read_media_file(&self.0, src) {
            Some(bytes) => coursecraft_render::MediaFetch::Ready(bytes.into()),
            None => coursecraft_render::MediaFetch::Missing,
        }
    }
}

struct InMemoryCliMedia(std::collections::HashMap<String, std::sync::Arc<[u8]>>);
impl coursecraft_render::MediaSource for InMemoryCliMedia {
    fn get(&self, src: &str) -> coursecraft_render::MediaFetch {
        self.0.get(src).cloned().map_or(
            coursecraft_render::MediaFetch::Missing,
            coursecraft_render::MediaFetch::Ready,
        )
    }
}

/// Whether `p` names a `.ccraft` archive (any letter case).
fn is_ccraft_path(p: &Path) -> bool {
    coursecraft_format::is_ccraft_path(p)
}

/// Resolve `p` for a same-file check even when it does not exist yet.
///
/// The path is made absolute, then walked component by component: each
/// existing prefix is canonicalized (so links in it resolve to their real
/// target before a following `..` pops), and a prefix that does not exist
/// yet is kept lexically, where a following `..` simply pops it. That sees
/// through `<dir>/nonexistent/../course.json` even though neither the whole
/// path nor its parent can be canonicalized.
pub(crate) fn resolve_for_compare(p: &Path) -> PathBuf {
    coursecraft_publish::resolve_for_compare(p)
}

/// Refuse an output path that is the input course, or the `course.json` inside
/// an input project folder. The comparison uses file identity as well as
/// paths, so a hard link to the course counts too. Commands that promise "a
/// copy" use this.
fn refuse_input_as_output(input: &Path, out: &Path) -> Res<()> {
    if coursecraft_publish::output_conflicts_with_course(input, out) {
        return Err(format!(
            "{}: the output must not be the input course; choose another path",
            out.display()
        ));
    }
    Ok(())
}

/// Refuse publish outputs that would overwrite the source course: a zip file
/// that is the course, or a folder that is the course's folder or holds the
/// source `course.json` anywhere inside it. Checked before anything is
/// written or pruned, for every standard.
pub(crate) fn refuse_publish_outputs(
    course: &Path,
    out: Option<&Path>,
    out_dir: Option<&Path>,
) -> Res<()> {
    if let Some(zip) = out {
        refuse_input_as_output(course, zip)?;
    }
    if let Some(dir) = out_dir
        && (coursecraft_publish::output_folder_contains_course(course, dir)
            || coursecraft_publish::output_conflicts_with_course(course, dir))
    {
        return Err(format!(
            "{}: publishing into the course folder would overwrite the course; \
             choose another folder",
            dir.display()
        ));
    }
    Ok(())
}

fn read(p: &Path) -> Res<String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

/// Load a course from a `course.json`, a project folder or a `.ccraft`. Every
/// command that takes a `<course>` goes through here.
fn load(p: &Path) -> Res<Course> {
    load_course_any(p)
}

/// The `course.json` a path names: the file itself, or the one inside a folder.
fn course_file(p: &Path) -> PathBuf {
    if p.is_dir() {
        p.join("course.json")
    } else {
        p.to_path_buf()
    }
}

/// Open a `.ccraft` archive by streaming from disk through a 256 KiB buffer.
pub(crate) fn open_ccraft_file(p: &Path) -> Res<coursecraft_format::Project> {
    coursecraft_format::open_ccraft_file_io(p).map_err(|e| format!("{}: {e}", p.display()))
}

/// Load `course.json`, a folder that contains it, or a `.ccraft` archive.
fn load_course_any(p: &Path) -> Res<Course> {
    if coursecraft_format::is_theme_pack_path(p) {
        return Err(format!(
            "{}: {}",
            p.display(),
            coursecraft_format::FormatError::ThemePack
        ));
    }
    if is_ccraft_path(p) {
        return Ok(open_ccraft_file(p)?.course);
    }
    let target = if p.is_dir() {
        p.join("course.json")
    } else {
        p.to_path_buf()
    };
    let text =
        std::fs::read_to_string(&target).map_err(|e| format!("{}: {e}", target.display()))?;
    let mut course = Course::from_json(&text).map_err(|e| format!("{}: {e}", target.display()))?;
    course.accepted_checks = coursecraft_format::read_sibling_checks(&target);
    Ok(course)
}

const MAX_MEDIA_FILES: usize = 100_000;
const MAX_MEDIA_DEPTH: usize = 32;

/// Hash every regular file under `dir`, keyed by its path relative to `root`
/// with `/` separators. Symbolic links are skipped.
fn hash_media_dir(
    root: &Path,
    dir: &Path,
    depth: usize,
    out: &mut coursecraft_course::MediaHashes,
) -> Res<()> {
    if depth > MAX_MEDIA_DEPTH {
        return Ok(());
    }
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        if entry
            .file_name()
            .to_str()
            .is_some_and(|name| name == ".DS_Store" || name.ends_with(".ccraft-tmp"))
        {
            continue;
        }
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if kind.is_dir() {
            hash_media_dir(root, &path, depth + 1, out)?;
        } else if kind.is_file() && out.len() < MAX_MEDIA_FILES {
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            out.insert(rel, coursecraft_format::fnv1a64(&bytes));
        }
    }
    Ok(())
}

/// A course and, when its media can be found, the hash of each media file:
/// a `.ccraft`'s `media/` entries, or the `media/` folder beside `course.json`.
fn load_with_media(p: &Path) -> Res<(Course, Option<coursecraft_course::MediaHashes>)> {
    let is_ccraft = p
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ccraft"));
    if is_ccraft {
        let project = open_ccraft_file(p)?;
        let hashes = project
            .media
            .iter()
            .map(|(path, bytes)| (path.clone(), coursecraft_format::fnv1a64(bytes)))
            .collect();
        return Ok((project.course, Some(hashes)));
    }
    let course = load_course_any(p)?;
    let folder = if p.is_dir() {
        p.to_path_buf()
    } else {
        p.parent().map_or_else(PathBuf::new, Path::to_path_buf)
    };
    let media_dir = folder.join("media");
    if !media_dir.is_dir() {
        return Ok((
            course,
            p.is_dir().then(coursecraft_course::MediaHashes::new),
        ));
    }
    let mut hashes = coursecraft_course::MediaHashes::new();
    hash_media_dir(&media_dir, &media_dir, 0, &mut hashes)?;
    Ok((course, Some(hashes)))
}

/// `unpack <a.ccraft> -o <dir>`: the folder holds exactly what the zip held.
fn run_unpack(archive: &Path, out: &Path) -> Res<ExitCode> {
    refuse_input_as_output(archive, out)?;
    let project = open_ccraft_file(archive)?;
    let occupied = std::fs::read_dir(out).is_ok_and(|mut entries| entries.next().is_some());
    if occupied || (out.exists() && !out.is_dir()) {
        return Err(format!(
            "{}: the output folder must not exist or must be empty",
            out.display()
        ));
    }
    let mut record = coursecraft_format::FolderRecord::new();
    let report =
        coursecraft_format::save_project_folder(out, &project.course, &project.media, &mut record)
            .map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "Unpacked {} files into {}",
        report.written.len(),
        out.display()
    );
    Ok(ExitCode::SUCCESS)
}

/// `pack <dir> -o <a.ccraft>`: read the folder as the app does, write the zip.
fn run_pack(folder: &Path, out: &Path) -> Res<ExitCode> {
    refuse_input_as_output(folder, out)?;
    if !folder.is_dir() {
        return Err(format!("{}: not a project folder", folder.display()));
    }
    let opened = coursecraft_format::open_project_folder(folder)
        .map_err(|e| format!("{}: {e}", folder.display()))?;
    write_ccraft_archive(out, &opened.project.course, &opened.project.media)?;
    println!(
        "Packed {} files into {}",
        opened.project.media.len() + 1,
        out.display()
    );
    Ok(ExitCode::SUCCESS)
}

/// The text `diff` prints and whether the courses differ.
fn diff_output(a: &Path, b: &Path, json: bool) -> Res<(String, bool)> {
    let (course_a, media_a) = load_with_media(a)?;
    let (course_b, media_b) = load_with_media(b)?;
    let media = media_a.as_ref().zip(media_b.as_ref());
    let changes = coursecraft_course::diff_with_media(&course_a, &course_b, media);
    let text = if json {
        serde_json::to_string_pretty(&changes).map_err(|e| e.to_string())?
    } else if changes.is_empty() {
        "No differences.".to_owned()
    } else {
        changes
            .iter()
            .map(coursecraft_course::Change::sentence)
            .collect::<Vec<_>>()
            .join("\n")
    };
    Ok((text, !changes.is_empty()))
}

/// `diff <a> <b>`: exit 0 when the same, 1 when different, 2 on error.
fn run_diff(a: &Path, b: &Path, json: bool) -> Res<ExitCode> {
    let (text, differs) = diff_output(a, b, json)?;
    println!("{text}");
    Ok(if differs {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn audit_exit_code(report: &AuditReport) -> ExitCode {
    if report
        .findings
        .iter()
        .any(|f| f.severity == AuditSeverity::Error)
    {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn audit_json(report: &AuditReport) -> Res<String> {
    serde_json::to_string_pretty(report).map_err(|e| e.to_string())
}

fn audit_text(course: &Course, report: &AuditReport) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let mut current: Option<Option<&str>> = None;
    for finding in &report.findings {
        let slide = finding.slide.as_deref();
        if current != Some(slide) {
            current = Some(slide);
            match slide {
                Some(id) => {
                    let title = course.slide(id).map_or("", |s| s.title.as_str());
                    let _ = writeln!(out, "\nSlide: {title} ({id})");
                }
                None => {
                    let _ = writeln!(out, "\nCourse:");
                }
            }
        }
        let severity = match finding.severity {
            AuditSeverity::Error => "error",
            AuditSeverity::Warning => "warning",
            AuditSeverity::Note => "note",
        };
        let object = finding
            .object
            .as_deref()
            .map_or_else(String::new, |id| format!(" object {id:?}"));
        let _ = writeln!(out, "  {severity:<7} {}{object}", finding.criterion);
        let _ = writeln!(out, "    {}", finding.message);
        let _ = writeln!(out, "    fix: {}", finding.fix);
    }

    if report.findings.is_empty() {
        out.push_str("\nNo automated findings.\n");
    }
    let errors = report
        .findings
        .iter()
        .filter(|f| f.severity == AuditSeverity::Error)
        .count();
    let warnings = report
        .findings
        .iter()
        .filter(|f| f.severity == AuditSeverity::Warning)
        .count();
    let notes = report
        .findings
        .iter()
        .filter(|f| f.severity == AuditSeverity::Note)
        .count();
    let _ = writeln!(
        out,
        "\n{errors} error(s), {warnings} warning(s), {notes} note(s)"
    );
    out.push_str("\nAutomated checks only. These still need a person:\n");
    for check in report.manual_checks {
        let _ = writeln!(out, "- {check}");
    }
    out
}

fn run_a11y_check(course: PathBuf, json: bool) -> Res<ExitCode> {
    let loaded = load_course_any(&course)?;
    let report = loaded.audit();
    if json {
        println!("{}", audit_json(&report)?);
    } else {
        print!("{}", audit_text(&loaded, &report));
    }
    Ok(audit_exit_code(&report))
}

fn write(p: &Path, course: &Course) -> Res<()> {
    if coursecraft_format::is_theme_pack_path(p) {
        return Err(format!(
            "{}: {}",
            p.display(),
            coursecraft_format::FormatError::ThemePackName
        ));
    }
    let json = course.to_json().map_err(|e| e.to_string())?;
    std::fs::write(p, json + "\n").map_err(|e| format!("{}: {e}", p.display()))
}

fn json_line<T: serde::Serialize>(v: &T) -> Res<()> {
    println!("{}", serde_json::to_string(v).map_err(|e| e.to_string())?);
    Ok(())
}

/// Real file lengths (in file-time milliseconds) for every clip with
/// removed parts, probed once per file per run through the publish
/// helper; a zero or unreadable length counts as unknown.
pub(crate) type FileLengths = std::collections::HashMap<String, Option<u64>>;

fn cut_srcs(course: &Course) -> std::collections::BTreeMap<String, bool> {
    let mut srcs: std::collections::BTreeMap<String, bool> = std::collections::BTreeMap::new();
    let slides = course
        .slides()
        .chain(course.masters.iter())
        .chain(course.banks.iter().flat_map(|bank| bank.slides.iter()));
    for slide in slides {
        let objects = slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()));
        for object in objects {
            let (src, video, cuts) = match &object.kind {
                ObjectKind::Audio { src, cuts, .. } => (src, false, cuts),
                ObjectKind::Video { src, cuts, .. } => (src, true, cuts),
                _ => continue,
            };
            if !cuts.is_empty() {
                srcs.entry(src.clone()).or_insert(video);
            }
        }
    }
    srcs
}

pub(crate) fn file_lengths(
    course: &Course,
    bytes: &dyn Fn(&str) -> Option<std::sync::Arc<[u8]>>,
) -> FileLengths {
    cut_srcs(course)
        .into_iter()
        .map(|(src, video)| {
            let length =
                bytes(&src).and_then(|b| coursecraft_publish::probe_media_ms(&src, &b, video));
            (src, length)
        })
        .collect()
}

/// The media bytes of `src` for summaries: the archive's copy, else the
/// file in the project's `media/` folder, else beside `course.json`.
fn disk_media_bytes(
    archive_media: Option<&MediaMap>,
    course_dir: &Path,
) -> impl Fn(&str) -> Option<std::sync::Arc<[u8]>> {
    let media_dir = course_dir.join("media");
    move |src: &str| match archive_media {
        Some(map) => map.get(src).cloned(),
        None => read_media_file(&media_dir, src)
            .or_else(|| read_media_file(course_dir, src))
            .map(std::sync::Arc::from),
    }
}

fn file_lengths_for_path(course_path: &Path, course: &Course) -> FileLengths {
    let course_file_path = course_file(course_path);
    let course_dir = course_file_path.parent().unwrap_or_else(|| Path::new("."));
    let course_dir = if course_dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        course_dir
    };
    if is_ccraft_path(&course_file_path)
        && let Ok(project) = open_ccraft_file(&course_file_path)
    {
        let map: MediaMap = project
            .media
            .into_iter()
            .map(|(name, bytes)| (name, std::sync::Arc::from(bytes)))
            .collect();
        return file_lengths(course, &disk_media_bytes(Some(&map), course_dir));
    }
    file_lengths(course, &disk_media_bytes(None, course_dir))
}

/// Find the audio/video object a `media.*` command names, with its src.
fn find_clip_src(course: &Course, slide_id: &str, object_id: &str) -> Option<(String, bool)> {
    let slides = course
        .slides()
        .chain(course.masters.iter())
        .chain(course.banks.iter().flat_map(|bank| bank.slides.iter()));
    for slide in slides {
        if slide.id != slide_id {
            continue;
        }
        let objects = slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()));
        for object in objects {
            if object.id != object_id {
                continue;
            }
            return match &object.kind {
                ObjectKind::Audio { src, .. } => Some((src.clone(), false)),
                ObjectKind::Video { src, .. } => Some((src.clone(), true)),
                _ => None,
            };
        }
    }
    None
}

/// Fill `file_duration_ms` for a `media.*` step from the real file when
/// the caller left it out (each file probed once per run). A caller who
/// gave a length keeps theirs.
pub(crate) fn fill_file_duration_ms(
    params: &mut serde_json::Value,
    command: &str,
    course: &Course,
    bytes: &dyn Fn(&str) -> Option<std::sync::Arc<[u8]>>,
    cache: &mut FileLengths,
) {
    if !command.starts_with("media.") {
        return;
    }
    let Some(map) = params.as_object_mut() else {
        return;
    };
    if map.get("file_duration_ms").is_some_and(|v| !v.is_null()) {
        return;
    }
    let located = if command == "media.fit_to_file" {
        map.get("src")
            .and_then(serde_json::Value::as_str)
            .map(|src| (src.to_owned(), false))
    } else {
        let slide = map.get("slide").and_then(serde_json::Value::as_str);
        let object = map.get("object").and_then(serde_json::Value::as_str);
        match (slide, object) {
            (Some(slide), Some(object)) => find_clip_src(course, slide, object),
            _ => None,
        }
    };
    let Some((src, video)) = located else {
        return;
    };
    let length = match cache.get(&src) {
        Some(cached) => *cached,
        None => {
            let probed = bytes(&src).and_then(|b| {
                coursecraft_publish::probe_media_ms_any(&src, &b).or_else(|| {
                    // Probe by the object's kind too: a header the generic
                    // probe misses may still read by kind.
                    coursecraft_publish::probe_media_ms(&src, &b, video)
                })
            });
            cache.insert(src.clone(), probed);
            probed
        }
    };
    if let Some(file_ms) = length
        && let Some(map) = params.as_object_mut()
    {
        map.insert(
            "file_duration_ms".to_owned(),
            serde_json::Value::Number(file_ms.into()),
        );
    }
}

pub(crate) fn run_simulate(
    course: &Path,
    inputs: &Path,
    seed: u32,
    strict: bool,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
) -> Res<ExitCode> {
    let c = load(course)?;
    let inputs: Vec<Input> =
        serde_json::from_str(&read(inputs)?).map_err(|e| format!("inputs: {e}"))?;
    let lengths = file_lengths_for_path(course, &c);
    let summaries = coursecraft_engine::course_report::media_cut_summaries(&c, &lengths);
    if !summaries.is_empty() {
        for summary in &summaries {
            if let Some(error) = &summary.error {
                let _ = writeln!(err, "simulate: error: {} — {}", summary.path, error);
            }
            if let Some(warning) = &summary.warning {
                let _ = writeln!(err, "simulate: warning: {} — {}", summary.path, warning);
            }
            let _ = writeln!(err, "simulate: {}", summary.line());
        }
        let _ = writeln!(
            err,
            "simulate: `media_time` inputs are in file time; a report inside a removed part seeks to that part's end and cues inside it do not fire"
        );
    }
    let c = c.for_play();
    let mut p = Player::with_draw_seed(&c, seed).map_err(|errs| {
        errs.iter()
            .map(|i| format!("{}: {}", i.path, i.message))
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let mut warning_count: usize = 0;
    let mut first_warning: Option<String> = None;
    for input in &inputs {
        for effect in p.handle(input) {
            if let Effect::Warning { ref message } = effect {
                warning_count += 1;
                if first_warning.is_none() {
                    first_warning = Some(message.clone());
                }
            }
            let line = serde_json::to_string(&effect).map_err(|e| e.to_string())?;
            writeln!(out, "{line}").map_err(|e| e.to_string())?;
        }
    }
    if strict && let Some(first) = first_warning {
        writeln!(
            err,
            "simulate --strict: {warning_count} runtime warning(s); first: {first}"
        )
        .map_err(|e| e.to_string())?;
        Ok(ExitCode::FAILURE)
    } else {
        Ok(ExitCode::SUCCESS)
    }
}

fn collect_player_files(dir: &Path) -> Res<Vec<PackageFile>> {
    if !dir.is_dir() {
        return Err(format!("player directory not found: {}", dir.display()));
    }
    let mut files = Vec::new();
    collect_files_recursive(dir, dir, &mut files)?;
    Ok(files)
}

fn collect_files_recursive(base: &Path, current: &Path, out: &mut Vec<PackageFile>) -> Res<()> {
    let entries = std::fs::read_dir(current).map_err(|e| format!("{}: {e}", current.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", current.display()))?;
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let file_type = entry
            .file_type()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if file_type.is_symlink() {
            eprintln!("warning: skipping symlink {}", path.display());
        } else if file_type.is_dir() {
            collect_files_recursive(base, &path, out)?;
        } else if file_type.is_file() {
            let rel = path
                .strip_prefix(base)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let mut parts = Vec::new();
            for comp in rel.components() {
                if let std::path::Component::Normal(os_str) = comp {
                    let s = os_str
                        .to_str()
                        .ok_or_else(|| format!("non-utf8 path: {}", path.display()))?;
                    parts.push(s);
                }
            }
            let rel_str = parts.join("/");
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            out.push(PackageFile {
                path: rel_str,
                bytes: std::sync::Arc::from(bytes),
            });
        }
    }
    Ok(())
}

fn run_render(
    course: PathBuf,
    slide: String,
    width: u32,
    mode: String,
    layer: Vec<String>,
    at_ms: Option<u32>,
    out: PathBuf,
) -> Res<ExitCode> {
    refuse_input_as_output(&course, &out)?;
    let render_mode = match mode.to_ascii_lowercase().as_str() {
        "authoring" => coursecraft_render::RenderMode::Authoring,
        "player" => coursecraft_render::RenderMode::Player,
        other => {
            return Err(format!(
                "unknown mode '{other}'; expected 'authoring' or 'player'"
            ));
        }
    };

    let is_ccraft = course
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ccraft"));

    let (course_model, media_source): (Course, Box<dyn coursecraft_render::MediaSource>) =
        if is_ccraft {
            let proj = open_ccraft_file(&course)?;
            let mut map = std::collections::HashMap::new();
            for (name, data) in proj.media {
                map.insert(name, std::sync::Arc::from(data));
            }
            (proj.course, Box::new(InMemoryCliMedia(map)))
        } else {
            let target = if course.is_dir() {
                course.join("course.json")
            } else {
                course.clone()
            };
            let text = std::fs::read_to_string(&target)
                .map_err(|e| format!("{}: {e}", target.display()))?;
            let c = Course::from_json(&text).map_err(|e| format!("{}: {e}", target.display()))?;
            let parent = target.parent().unwrap_or_else(|| Path::new("."));
            (c, Box::new(DiskCliMedia(parent.join("media"))))
        };

    let opts = coursecraft_render::RenderOptions {
        width,
        mode: render_mode,
        layers: layer,
        at_ms,
    };

    let img = coursecraft_render::render_slide_rgba_with_provider(
        &course_model,
        &slide,
        &opts,
        media_source.as_ref(),
        desktop_font_provider(),
    )
    .map_err(|e| format!("render error: {e}"))?;

    let png_bytes =
        coursecraft_render::encode_png(&img).map_err(|e| format!("encode png error: {e}"))?;

    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }

    std::fs::write(&out, png_bytes).map_err(|e| format!("{}: {e}", out.display()))?;

    println!(
        "Rendered slide '{}' ({}x{}) to {}",
        slide,
        img.width,
        img.height,
        out.display()
    );
    Ok(ExitCode::SUCCESS)
}

type CliMediaEntry = (String, std::sync::Arc<[u8]>);

fn parse_size(s: &str) -> Res<(u32, u32)> {
    let parts: Vec<&str> = s.split(['x', 'X']).collect();
    if parts.len() != 2 {
        return Err(format!("invalid size '{s}'; expected WxH (e.g. 1440x900)"));
    }
    let w: u32 = parts[0]
        .trim()
        .parse()
        .map_err(|_| format!("invalid width in '{s}'"))?;
    let h: u32 = parts[1]
        .trim()
        .parse()
        .map_err(|_| format!("invalid height in '{s}'"))?;
    if w == 0 || h == 0 {
        return Err(format!("size dimensions must be positive, got {w}x{h}"));
    }
    Ok((w, h))
}

fn load_media_from_dir(dir: &Path) -> Vec<CliMediaEntry> {
    let mut media = Vec::new();
    if !dir.is_dir() {
        return media;
    }
    let max_bytes = coursecraft_format::Limits::default().max_entry_bytes;
    // Each entry is a folder and its path inside `dir`, with `/` separators so
    // keys match the names a `.ccraft` uses on every platform.
    let mut stack = vec![(dir.to_path_buf(), String::new(), 0usize)];
    while let Some((current, prefix, depth)) = stack.pop() {
        if depth > MAX_MEDIA_DEPTH {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            // `file_type` does not follow links: a link, and so a link loop, is skipped.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            if kind.is_dir() {
                stack.push((entry.path(), rel, depth + 1));
            } else if kind.is_file()
                && media.len() < MAX_MEDIA_FILES
                && coursecraft_format::is_safe_relative_path(&rel)
                && entry.metadata().is_ok_and(|m| m.len() <= max_bytes)
                && let Ok(bytes) = std::fs::read(entry.path())
            {
                media.push((rel, std::sync::Arc::from(bytes.as_slice())));
            }
        }
    }
    media.sort_by(|a, b| a.0.cmp(&b.0));
    media
}

/// Whether `snapshot-editor --language` knows this code.
fn snapshot_language_known(code: &str) -> bool {
    let code = coursecraft_ui_egui::i18n::normalize(code);
    code == "en" || coursecraft_ui_egui::i18n::OFFERED.contains(&code.as_str())
}

#[allow(clippy::too_many_arguments)]
fn run_snapshot_editor(
    course: Option<PathBuf>,
    theme: String,
    size: String,
    scale: f32,
    slide: Option<String>,
    object: Option<String>,
    inspector: Option<String>,
    bottom: Option<String>,
    welcome: bool,
    shortcuts: bool,
    coach: Option<u8>,
    preview: bool,
    connect_agent: bool,
    blank: bool,
    window: Option<String>,
    language: Option<String>,
    list_windows: bool,
    out: Option<PathBuf>,
) -> Res<ExitCode> {
    if list_windows {
        for name in coursecraft_ui_egui::window_names() {
            println!("{name}");
        }
        return Ok(ExitCode::SUCCESS);
    }
    let Some(out) = out else {
        return Err("snapshot-editor needs -o <png> (or --list-windows)".to_owned());
    };
    if let Some(course_path) = course.as_deref() {
        refuse_input_as_output(course_path, &out)?;
    }
    if let Some(code) = language.as_deref()
        && !snapshot_language_known(code)
    {
        return Err(format!(
            "unknown language '{code}'; expected en or one of: {}",
            coursecraft_ui_egui::i18n::OFFERED.join(", ")
        ));
    }
    if let Some(name) = window.as_deref()
        && coursecraft_ui_egui::window_spec(name).is_none()
    {
        let names: Vec<&str> = coursecraft_ui_egui::window_names().collect();
        return Err(format!(
            "unknown window '{name}'; expected one of: {}",
            names.join(", ")
        ));
    }
    let theme_mode = match theme.to_ascii_lowercase().as_str() {
        "dark" => coursecraft_render::ThemeMode::Dark,
        "light" => coursecraft_render::ThemeMode::Light,
        other => {
            return Err(format!(
                "unknown theme '{other}'; expected 'dark' or 'light'"
            ));
        }
    };

    let (width, height) = parse_size(&size)?;

    let (course_model, media): (Course, Vec<CliMediaEntry>) = if blank {
        (
            coursecraft_engine::Session::blank("Untitled course").course,
            Vec::new(),
        )
    } else if let Some(course) = course {
        let is_ccraft = course
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("ccraft"));
        if is_ccraft {
            let proj = open_ccraft_file(&course)?;
            let media_vec = proj
                .media
                .into_iter()
                .map(|(n, d)| (n, std::sync::Arc::from(d)))
                .collect();
            (proj.course, media_vec)
        } else {
            let target = if course.is_dir() {
                course.join("course.json")
            } else {
                course.clone()
            };
            let text = std::fs::read_to_string(&target)
                .map_err(|e| format!("{}: {e}", target.display()))?;
            let mut c =
                Course::from_json(&text).map_err(|e| format!("{}: {e}", target.display()))?;
            c.accepted_checks = coursecraft_format::read_sibling_checks(&target);
            let parent = target.parent().unwrap_or_else(|| Path::new("."));
            let media_vec = load_media_from_dir(&parent.join("media"));
            (c, media_vec)
        }
    } else if welcome {
        (
            coursecraft_engine::Session::blank("Untitled course").course,
            Vec::new(),
        )
    } else {
        return Err("snapshot-editor needs a course (or --blank / --welcome)".to_owned());
    };

    let properties_tab = match inspector.as_deref() {
        Some("object" | "format") => Some(coursecraft_ui_egui::PropertiesTab::Object),
        Some("animations" | "animate") => Some(coursecraft_ui_egui::PropertiesTab::Animations),
        Some("slide") => Some(coursecraft_ui_egui::PropertiesTab::Slide),
        Some(other) => {
            return Err(format!(
                "unknown inspector tab '{other}'; expected object, animations, or slide"
            ));
        }
        None => None,
    };

    let bottom_tab = match bottom.as_deref() {
        Some("timeline") => Some(coursecraft_ui_egui::BottomTab::Timeline),
        Some("states") => Some(coursecraft_ui_egui::BottomTab::States),
        Some("triggers") => Some(coursecraft_ui_egui::BottomTab::Triggers),
        Some("variables") => Some(coursecraft_ui_egui::BottomTab::Variables),
        Some("question") => Some(coursecraft_ui_egui::BottomTab::Question),
        Some(other) => {
            return Err(format!(
                "unknown bottom tab '{other}'; expected timeline, states, triggers, variables, or question"
            ));
        }
        None => None,
    };

    let select = coursecraft_ui_egui::SnapshotSelect {
        slide,
        object,
        properties_tab,
        bottom_tab,
        course_settings: false,
        theme_dialog: false,
        welcome,
        shortcuts,
        coach_mark: coach,
        preview,
        connect_agent,
        window,
        language,
    };

    let img = coursecraft_ui_egui::snapshot_editor_with_provider(
        course_model,
        media,
        theme_mode,
        (width, height),
        scale,
        select,
        desktop_font_provider(),
    )
    .map_err(|e| format!("snapshot error: {e}"))?;

    let png_bytes =
        coursecraft_render::encode_png(&img).map_err(|e| format!("encode png error: {e}"))?;

    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }

    std::fs::write(&out, png_bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "Snapshotted editor ({}x{}) to {}",
        img.width,
        img.height,
        out.display()
    );
    Ok(ExitCode::SUCCESS)
}

fn run_snapshot_player(
    course: PathBuf,
    slide: Option<String>,
    size: String,
    scale: f32,
    state: String,
    out: PathBuf,
) -> Res<ExitCode> {
    refuse_input_as_output(&course, &out)?;
    let select = match state.to_ascii_lowercase().as_str() {
        "playing" => coursecraft_render::PlayerSnapshotSelect::Playing,
        "paused" => coursecraft_render::PlayerSnapshotSelect::Paused,
        "hidden" => coursecraft_render::PlayerSnapshotSelect::Hidden,
        "drawer" => coursecraft_render::PlayerSnapshotSelect::Drawer,
        "ended" => coursecraft_render::PlayerSnapshotSelect::Ended,
        "loading" => coursecraft_render::PlayerSnapshotSelect::Loading,
        "start" => coursecraft_render::PlayerSnapshotSelect::Start,
        other => {
            return Err(format!(
                "unknown player state '{other}'; expected playing, paused, hidden, drawer, ended, loading, or start"
            ));
        }
    };
    let (width, height) = parse_size(&size)?;
    let is_ccraft = course
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ccraft"));

    let (course_model, media): (Course, Box<dyn coursecraft_render::MediaSource>) = if is_ccraft {
        let project = open_ccraft_file(&course)?;
        let media_map = project
            .media
            .into_iter()
            .map(|(name, data)| (name, std::sync::Arc::from(data)))
            .collect();
        (project.course, Box::new(InMemoryCliMedia(media_map)))
    } else {
        let target = if course.is_dir() {
            course.join("course.json")
        } else {
            course.clone()
        };
        let text =
            std::fs::read_to_string(&target).map_err(|e| format!("{}: {e}", target.display()))?;
        let model = Course::from_json(&text).map_err(|e| format!("{}: {e}", target.display()))?;
        let parent = target.parent().unwrap_or_else(|| Path::new("."));
        (model, Box::new(DiskCliMedia(parent.join("media"))))
    };

    let img = coursecraft_render::snapshot_player_with_provider(
        course_model,
        slide.as_deref(),
        media.as_ref(),
        (width, height),
        scale,
        select,
        desktop_font_provider(),
    )
    .map_err(|e| format!("snapshot error: {e}"))?;

    let png_bytes =
        coursecraft_render::encode_png(&img).map_err(|e| format!("encode png error: {e}"))?;
    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&out, png_bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "Snapshotted player ({}x{}) to {}",
        img.width,
        img.height,
        out.display()
    );
    Ok(ExitCode::SUCCESS)
}

/// Read every file under `media/<path>/`, keeping paths relative to `media/`.
/// Links are skipped, the folder must be inside `media/`, and the web-folder
/// file and size caps apply. A refusal is reported on stderr.
fn collect_web_folder_files(
    media_dir: &Path,
    path: &str,
) -> Option<Vec<(String, std::sync::Arc<[u8]>)>> {
    if !media_dir.join(path.trim_end_matches('/')).is_dir() {
        return None;
    }
    match coursecraft_format::read_media_folder(
        media_dir,
        path,
        coursecraft_course::WEB_MAX_FILES,
        coursecraft_course::WEB_MAX_BYTES,
    ) {
        Ok(files) => Some(
            files
                .into_iter()
                .map(|(name, bytes)| (name, std::sync::Arc::from(bytes)))
                .collect(),
        ),
        Err(error) => {
            eprintln!("warning: web folder {path}: {error}");
            None
        }
    }
}

/// Read `media_dir/src` when it is a regular file that lives inside
/// `media_dir` (a link that leaves it is refused) and is within the size limit.
fn read_media_file(media_dir: &Path, src: &str) -> Option<Vec<u8>> {
    let root = std::fs::canonicalize(media_dir).ok()?;
    let file = std::fs::canonicalize(media_dir.join(src)).ok()?;
    if !file.starts_with(&root) {
        return None;
    }
    let meta = std::fs::metadata(&file).ok()?;
    if !meta.is_file() || meta.len() > coursecraft_format::Limits::default().max_entry_bytes {
        return None;
    }
    std::fs::read(&file).ok()
}

fn is_valid_player_dir(dir: &Path) -> bool {
    if !dir.is_dir() || !dir.join("index.html").is_file() {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("wasm")
    })
}

fn resolve_player_dir(player: Option<PathBuf>) -> Res<PathBuf> {
    resolve_player_dir_in(
        player,
        Path::new("."),
        std::env::current_exe().ok().as_deref(),
    )
}

fn resolve_player_dir_in(player: Option<PathBuf>, cwd: &Path, exe: Option<&Path>) -> Res<PathBuf> {
    if let Some(p) = player {
        return Ok(p);
    }
    let cwd_candidate = cwd.join("target/player-dist");
    if is_valid_player_dir(&cwd_candidate) {
        return Ok(cwd_candidate);
    }
    if let Some(exe_dir) = exe.and_then(Path::parent) {
        let candidates = [
            exe_dir.join("target/player-dist"),
            exe_dir.join("player-dist"),
            exe_dir
                .parent()
                .map(|p| p.join("player-dist"))
                .unwrap_or_default(),
            exe_dir
                .parent()
                .and_then(|p| p.parent())
                .map(|p| p.join("target/player-dist"))
                .unwrap_or_default(),
        ];
        for candidate in candidates {
            if !candidate.as_os_str().is_empty() && is_valid_player_dir(&candidate) {
                return Ok(candidate);
            }
        }
    }
    Err(
        "missing --player <folder> and no built player found at target/player-dist; build it with `cargo xtask build-player`"
            .to_string(),
    )
}

fn build_manifest_xml(course: &Path) -> Res<String> {
    use coursecraft_course::{
        MediaOwner, MediaRole, MediaScope, SlideContainer, visit_course_media,
    };

    let course_path = course_file(course);
    let (c, archive_media): (Course, Option<MediaMap>) = if is_ccraft_path(&course_path) {
        let project = open_ccraft_file(&course_path)?;
        let map = project
            .media
            .into_iter()
            .map(|(name, bytes)| (name, std::sync::Arc::from(bytes)))
            .collect();
        (project.course, Some(map))
    } else {
        (load(&course_path)?, None)
    };

    let course_dir = course_path.parent().unwrap_or_else(|| Path::new("."));
    let course_dir = if course_dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        course_dir
    };
    let media_dir = course_dir.join("media");

    let mut files = vec!["course.json".to_string()];
    visit_course_media(&c, MediaScope::Publishable, &mut |r| {
        if matches!(
            r.owner,
            MediaOwner::Object {
                container: SlideContainer::Master,
                layer: Some(_),
                ..
            }
        ) {
            return;
        }
        if r.role == MediaRole::WebFolder {
            if !coursecraft_format::is_safe_relative_path(r.src) {
                return;
            }
            let folder_files = match &archive_media {
                Some(map) => {
                    let prefix = format!("{}/", r.src.trim_end_matches('/'));
                    let mut entries: Vec<(String, std::sync::Arc<[u8]>)> = map
                        .iter()
                        .filter(|(name, _)| name.starts_with(&prefix))
                        .map(|(name, bytes)| (name.clone(), std::sync::Arc::clone(bytes)))
                        .collect();
                    entries.sort_by(|a, b| a.0.cmp(&b.0));
                    (!entries.is_empty()).then_some(entries)
                }
                None => collect_web_folder_files(&media_dir, r.src),
            };
            if let Some(entries) = folder_files {
                for (name, _) in entries {
                    files.push(format!("media/{name}"));
                }
            }
            return;
        }
        if r.src.is_empty()
            && matches!(
                r.role,
                MediaRole::VideoPoster
                    | MediaRole::PictureFill
                    | MediaRole::StateImage
                    | MediaRole::StateExtraImage
            )
        {
            return;
        }
        if r.src.starts_with("http://") || r.src.starts_with("https://") {
            return;
        }
        if coursecraft_format::is_safe_relative_path(r.src) {
            files.push(format!("media/{}", r.src));
        }
    });
    files.sort();
    files.dedup();

    let lms_status = c
        .editor
        .last_publish
        .as_ref()
        .map_or(coursecraft_course::LmsStatus::Auto, |p| p.lms_status);
    let mastery_score = c.scorm12_mastery_score(lms_status);

    let spec = coursecraft_scorm::ManifestSpec {
        identifier: format!("coursecraft.{}", c.id),
        title: c.title.clone(),
        launch: "index.html".into(),
        files,
        mastery_score,
    };
    coursecraft_scorm::manifest_scorm12(&spec).map_err(|e| e.to_string())
}

fn run_publish(
    course: PathBuf,
    player: Option<PathBuf>,
    out: Option<PathBuf>,
    out_dir: Option<PathBuf>,
    standard: StandardArg,
    index: Option<&coursecraft_media::system_fonts::SystemFontIndex>,
) -> Res<ExitCode> {
    run_publish_in(None, course, player, out, out_dir, standard, index)
}

/// [`run_publish`] of one language of the course alone, when one is given.
fn run_publish_in(
    language: Option<&str>,
    course: PathBuf,
    player: Option<PathBuf>,
    out: Option<PathBuf>,
    out_dir: Option<PathBuf>,
    standard: StandardArg,
    index: Option<&coursecraft_media::system_fonts::SystemFontIndex>,
) -> Res<ExitCode> {
    if out.is_none() && out_dir.is_none() {
        return Err("at least one of -o/--out or --out-dir is required".to_string());
    }
    // Refuse before building, writing or pruning anything: neither output may
    // land on the source course, for any standard.
    refuse_publish_outputs(&course, out.as_deref(), out_dir.as_deref())?;

    let player = if standard == StandardArg::Cartridge {
        None
    } else {
        Some(resolve_player_dir(player)?)
    };
    let course = course_file(&course);
    // A `.ccraft` carries its own media; the folder beside it is not its media.
    let (c, archive_media): (Course, Option<MediaMap>) = if is_ccraft_path(&course) {
        let project = open_ccraft_file(&course)?;
        let map = project
            .media
            .into_iter()
            .map(|(name, bytes)| (name, std::sync::Arc::from(bytes)))
            .collect();
        (project.course, Some(map))
    } else {
        (load(&course)?, None)
    };

    let issues = c.validate();
    let errors = issues
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .count();
    if errors > 0 {
        for i in &issues {
            if i.severity == Severity::Error {
                eprintln!("error: {} — {}", i.path, i.message);
            }
        }
        return Err(format!(
            "cannot publish: course has {errors} validation error(s)"
        ));
    }

    languages::check(&c, language)?;
    let c = match language {
        Some(tag) => languages::in_language(&c, tag)?,
        None => c,
    };

    let player_files = match &player {
        Some(dir) => collect_player_files(dir)?,
        None => Vec::new(),
    };

    let course_dir = course.parent().unwrap_or_else(|| Path::new("."));
    let course_dir = if course_dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        course_dir
    };
    // A removed part that removes nothing in the real file does not stop
    // the publish: publish strips it and ships the clip as it is, and
    // the author hears about it here, naming the clip.
    {
        let lengths = file_lengths(&c, &disk_media_bytes(archive_media.as_ref(), course_dir));
        for summary in coursecraft_engine::course_report::media_cut_summaries(&c, &lengths) {
            if let Some(warning) = &summary.warning {
                eprintln!("warning: {} ({}) — {warning}", summary.src, summary.path);
            }
        }
    }

    // Cartridges ship no fonts (the LMS uses its own), so skip system font scanning.
    let (published_course, embedded_files, embedded_families, font_warnings) =
        if standard != StandardArg::Cartridge {
            // The shared font-scan media: SVGs, captions and the course's own
            // font files (the same collection validate scans, M106 s6).
            let publish_media = collect_font_scan_media(&c, archive_media.as_ref(), course_dir);
            if needs_system_font_scan_with_media(&c, &publish_media) {
                let font_index =
                    index.unwrap_or_else(|| &coursecraft_render::IndexFontProvider::desktop().0);
                let auto = coursecraft_publish::auto_embed_fonts_with_media(
                    &c,
                    &publish_media,
                    Some(&CliFontProvider(font_index)),
                );
                let mut files = auto.embedded_files;
                files.extend(auto.fallback_files);
                (auto.course, files, auto.embedded_families, auto.warnings)
            } else {
                (c, Vec::new(), Vec::new(), Vec::new())
            }
        } else {
            (c, Vec::new(), Vec::new(), Vec::new())
        };
    let published_course_text = published_course
        .to_json_compact()
        .map_err(|e| e.to_string())?;
    if standard == StandardArg::Cartridge {
        if published_course.several_languages() {
            eprintln!(
                "warning: a cartridge holds one language; this one has the course's own. Use --language for another."
            );
        }
        for note in coursecraft_publish::cartridge_notes(&published_course) {
            eprintln!("warning: {note}");
        }
    }

    // `src` is relative to the project's `media/` folder (docs/spec/course-model.md);
    // `build_package_standard_with_folders` checks it is a safe relative path before asking for it.
    let embedded_map: std::collections::HashMap<String, std::sync::Arc<[u8]>> = embedded_files
        .into_iter()
        .map(|(face, bytes)| (face.src, std::sync::Arc::from(bytes)))
        .collect();
    let media_resolver = |src: &str| {
        embedded_map
            .get(src)
            .cloned()
            .or_else(|| match &archive_media {
                Some(map) => map.get(src).cloned(),
                None => read_media_file(&course_dir.join("media"), src).map(std::sync::Arc::from),
            })
    };
    let web_folders = |path: &str| match &archive_media {
        Some(map) => {
            let prefix = format!("{}/", path.trim_end_matches('/'));
            let mut files: Vec<(String, std::sync::Arc<[u8]>)> = map
                .iter()
                .filter(|(name, _)| name.starts_with(&prefix))
                .map(|(name, bytes)| (name.clone(), std::sync::Arc::clone(bytes)))
                .collect();
            files.sort_by(|a, b| a.0.cmp(&b.0));
            (!files.is_empty()).then_some(files)
        }
        None => collect_web_folder_files(&course_dir.join("media"), path),
    };

    // Media is re-encoded at the course's output quality, video included, through the user
    // cache (falling back to the temp dir when no user cache env var is set), so publishing an
    // unchanged course again re-encodes nothing and cut videos always encode.
    let cached = native_transcoder(default_cache_dir());
    let progress = progress_printer();
    let pkg_input = PackageInput {
        course: &published_course,
        course_json: &published_course_text,
        player_files: &player_files,
        media: &media_resolver,
        transcoder: Some(&cached as &dyn MediaTranscoder),
        progress: Some(&progress),
        cancel: None,
    };

    let mut review_external_media: Vec<String> = Vec::new();
    let files = if standard == StandardArg::Review {
        let build = build_review_files(&pkg_input, &web_folders, &ReviewOptions::default())
            .map_err(|e| format!("publish error: {e}"))?;
        review_external_media = build.external_media;
        build.files
    } else {
        let Some(package_standard) = standard.as_package_standard() else {
            return Err("review is not a package standard".to_string());
        };
        build_package_standard_with_folders(&pkg_input, package_standard, &web_folders)
            .map_err(|e| format!("publish error: {e}"))?
    };

    if !embedded_families.is_empty() {
        println!("embedded fonts: {}", embedded_families.join(", "));
    }
    for w in &font_warnings {
        eprintln!("warning: {w}");
    }

    if !review_external_media.is_empty() {
        if out_dir.is_some() {
            println!(
                "review media beside review.html: {}",
                review_external_media.join(", ")
            );
        } else if out.is_some() {
            println!(
                "review media in the zip file: {}",
                review_external_media.join(", ")
            );
        }
    }

    if let Some(dir) = &out_dir {
        write_publish_folder(dir, &course, standard, &files)?;
    }

    let zip_len = if let Some(zip_path) = &out {
        write_zip_atomic_with(zip_path, &files, &progress)?
    } else {
        0
    };

    if out.is_some() {
        println!("published {} file(s), {} bytes zip", files.len(), zip_len);
    } else if let Some(dir) = &out_dir {
        println!("published {} file(s) to {}", files.len(), dir.display());
    }
    Ok(ExitCode::SUCCESS)
}

pub(crate) fn native_transcoder(cache_dir: Option<PathBuf>) -> CachedTranscoder {
    CachedTranscoder::new(
        cache_dir.unwrap_or_else(|| std::env::temp_dir().join("coursecraft-transcode")),
    )
}

type MediaMap = std::collections::HashMap<String, std::sync::Arc<[u8]>>;

/// Publish progress on stderr: one updating line on a terminal, else one line per file.
fn progress_printer() -> impl Fn(&PublishProgress) {
    use std::io::{IsTerminal as _, Write as _};
    let tty = std::io::stderr().is_terminal();
    let last: std::cell::RefCell<Option<(PublishPhase, Option<String>, bool)>> =
        std::cell::RefCell::new(None);
    move |p: &PublishProgress| {
        let phase = match p.phase {
            PublishPhase::Collecting => "reading",
            PublishPhase::Transcoding => {
                if p.cached {
                    "reused"
                } else {
                    "encoding"
                }
            }
            PublishPhase::Writing => "zipping",
            PublishPhase::Done => "done",
        };
        let percent = (p.fraction * 100.0).round();
        let current = p.current.as_deref().unwrap_or("");
        let mut err = std::io::stderr().lock();
        if tty {
            let line = format!(
                "{phase} {percent:>3}% {}/{} {current}",
                p.done_files, p.total_files
            );
            let line: String = line.chars().take(100).collect();
            let _ = write!(err, "\r{line:<100}");
            if p.phase == PublishPhase::Done {
                let _ = writeln!(err);
            }
            let _ = err.flush();
        } else {
            let key = (p.phase, p.current.clone(), p.cached);
            let mut last = last.borrow_mut();
            if last.as_ref() == Some(&key) || (p.current.is_none() && p.phase != PublishPhase::Done)
            {
                return;
            }
            *last = Some(key);
            let _ = writeln!(
                err,
                "{phase} {percent:>3}% {}/{} {current}",
                p.done_files, p.total_files
            );
        }
    }
}

struct LoadedProject {
    course: Course,
    media: Vec<(String, Vec<u8>)>,
}

fn load_project_any(p: &Path) -> Res<LoadedProject> {
    // `open_any_project` says that a theme pack is not a course.
    if coursecraft_format::is_theme_pack_path(p) || is_ccraft_path(p) || p.is_dir() {
        let opened =
            coursecraft_format::open_any_project(p).map_err(|e| format!("{}: {e}", p.display()))?;
        return Ok(LoadedProject {
            course: opened.course,
            media: opened.media,
        });
    }
    let target = p.to_path_buf();
    let text =
        std::fs::read_to_string(&target).map_err(|e| format!("{}: {e}", target.display()))?;
    let mut course = Course::from_json(&text).map_err(|e| format!("{}: {e}", target.display()))?;
    course.accepted_checks = coursecraft_format::read_sibling_checks(&target);
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let media = load_media_from_dir(&parent.join("media"))
        .into_iter()
        .map(|(name, bytes)| (name, bytes.to_vec()))
        .collect();
    Ok(LoadedProject { course, media })
}

/// Synchronous media for an export; like `.ccraft`, it never reads the disk twice.
#[cfg(not(target_arch = "wasm32"))]
struct CliExportMedia(std::collections::HashMap<String, std::sync::Arc<[u8]>>);

#[cfg(not(target_arch = "wasm32"))]
impl coursecraft_export::ExportMedia for CliExportMedia {
    fn bytes(&self, src: &str) -> Option<std::sync::Arc<[u8]>> {
        self.0.get(src).cloned()
    }
}

/// The `--captions` choice of `export-mp4`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum CaptionArg {
    /// No captions.
    #[default]
    None,
    /// A .srt file beside the video.
    File,
    /// Drawn into the picture.
    Burned,
}

/// Run `export-mp4` and return its exit code and, on success, the report JSON.
#[cfg(not(target_arch = "wasm32"))]
fn run_export_mp4(
    course: PathBuf,
    out: PathBuf,
    width: u32,
    fps: u32,
    captions: CaptionArg,
    replace_captions: bool,
) -> Res<(ExitCode, Option<String>)> {
    refuse_input_as_output(&course, &out)?;
    if captions == CaptionArg::File {
        refuse_input_as_output(&course, &out.with_extension("srt"))?;
        // Before rendering: a video can take a long time.
        if !replace_captions && let Some(path) = coursecraft_export::existing_caption_file(&out) {
            return Err(format!(
                "{}: the caption file already exists; move it, or pass --replace-captions",
                path.display()
            ));
        }
    }
    let mut loaded = load_project_any(&course)?;
    languages::for_file(&mut loaded.course);
    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }

    let media = CliExportMedia(
        loaded
            .media
            .into_iter()
            .map(|(name, bytes)| (name, std::sync::Arc::from(bytes)))
            .collect(),
    );
    let options = coursecraft_export::Mp4Options {
        width,
        fps,
        captions: match captions {
            CaptionArg::None => coursecraft_export::CaptionMode::None,
            CaptionArg::File => coursecraft_export::CaptionMode::File,
            CaptionArg::Burned => coursecraft_export::CaptionMode::Burned,
        },
        replace_captions,
        ..Default::default()
    };
    let mut shown = None;
    let mut progress = |p: &coursecraft_export::ExportProgress| {
        if shown != Some(p.slide_index) {
            shown = Some(p.slide_index);
            let total = p.slide_total.max(1);
            let index = p.slide_index.saturating_add(1).min(total);
            eprintln!("slide {index}/{total}");
        }
        true
    };

    match coursecraft_export::export_mp4(&loaded.course, &media, &out, &options, &mut progress) {
        Ok(report) => {
            let json = serde_json::json!({
                "duration_ms": report.duration_ms,
                "frames": report.frames,
                "skipped_questions": report.skipped_questions,
                "branch_slides": report.branch_slides,
                "warnings": report.warnings,
                "caption_file": report.caption_file.as_deref().map(|p| p.display().to_string()),
            });
            let json = serde_json::to_string(&json).map_err(|e| e.to_string())?;
            Ok((ExitCode::SUCCESS, Some(json)))
        }
        Err(error) => {
            eprintln!("error: {error}");
            Ok((ExitCode::FAILURE, None))
        }
    }
}

/// The browser has no encoder.
#[cfg(target_arch = "wasm32")]
fn run_export_mp4(
    _course: PathBuf,
    _out: PathBuf,
    _width: u32,
    _fps: u32,
    _captions: CaptionArg,
    _replace_captions: bool,
) -> Res<(ExitCode, Option<String>)> {
    eprintln!("MP4 export needs the desktop app or CLI; the browser has no encoder.");
    Ok((ExitCode::FAILURE, None))
}

/// The optional blocks of the review documents, off unless asked for.
#[derive(Debug, Clone, Copy, Default, clap::Args)]
pub struct ReviewExtras {
    /// List each slide's triggers as sentences.
    #[arg(long)]
    triggers: bool,
    /// List question answers, which are right, and the feedback.
    #[arg(long)]
    answers: bool,
    /// List alternative texts.
    #[arg(long)]
    alt_text: bool,
    /// List what audio and video say, from captions or transcript.
    #[arg(long)]
    narration: bool,
}

fn review_options(
    layers: bool,
    no_notes: bool,
    no_text: bool,
    width: u32,
    extras: ReviewExtras,
) -> coursecraft_export::ReviewOptions {
    coursecraft_export::ReviewOptions {
        include_notes: !no_notes,
        include_text: !no_text,
        include_layers: layers,
        include_banks: true,
        image_width: width,
        include_triggers: extras.triggers,
        include_answers: extras.answers,
        include_alt_text: extras.alt_text,
        include_narration: extras.narration,
    }
}

/// Run `export-pdf` and return its exit code.
fn run_export_pdf(
    course: PathBuf,
    out: PathBuf,
    options: coursecraft_export::ReviewOptions,
) -> Res<ExitCode> {
    refuse_input_as_output(&course, &out)?;
    let mut loaded = load_project_any(&course)?;
    languages::for_file(&mut loaded.course);
    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }

    let media = InMemoryCliMedia(
        loaded
            .media
            .into_iter()
            .map(|(name, bytes)| (name, std::sync::Arc::from(bytes)))
            .collect(),
    );
    match coursecraft_export::export_pdf(&loaded.course, &media, &options) {
        Ok(bytes) => {
            std::fs::write(&out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
            println!("wrote {} ({} bytes)", out.display(), bytes.len());
            Ok(ExitCode::SUCCESS)
        }
        Err(error) => {
            eprintln!("error: {error}");
            Ok(ExitCode::FAILURE)
        }
    }
}

/// Run `export-docx` and return its exit code.
fn run_export_docx(
    course: PathBuf,
    out: PathBuf,
    options: coursecraft_export::ReviewOptions,
) -> Res<ExitCode> {
    refuse_input_as_output(&course, &out)?;
    let mut loaded = load_project_any(&course)?;
    languages::for_file(&mut loaded.course);
    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }

    let media = InMemoryCliMedia(
        loaded
            .media
            .into_iter()
            .map(|(name, bytes)| (name, std::sync::Arc::from(bytes)))
            .collect(),
    );
    match coursecraft_export::export_docx(&loaded.course, &media, &options) {
        Ok(bytes) => {
            std::fs::write(&out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
            println!("wrote {} ({} bytes)", out.display(), bytes.len());
            Ok(ExitCode::SUCCESS)
        }
        Err(error) => {
            eprintln!("error: {error}");
            Ok(ExitCode::FAILURE)
        }
    }
}

static TEMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn sibling_temp_path(target: &Path, fallback: &str) -> PathBuf {
    let name = target
        .file_name()
        .map_or_else(|| fallback.into(), |n| n.to_string_lossy().into_owned());
    let seq = TEMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let suffix = format!(".tmp-{}-{seq}", std::process::id());
    // A legal destination name can be as long as the file system's limit
    // (255 bytes), leaving no room for the suffix, so trim the copied name
    // to whatever fits. The pid and sequence still make the name unique.
    let budget = 255usize.saturating_sub(suffix.len() + 1);
    let mut end = budget.min(name.len());
    while end > 0 && !name.is_char_boundary(end) {
        end -= 1;
    }
    target.with_file_name(format!(".{}{suffix}", &name[..end]))
}

/// Whether `dir` holds an older review copy written by CourseCraft: its own
/// marker, or (for review copies published before the marker existed) a
/// `review.html` beside the review `README.txt`.
fn is_review_dir(dir: &Path) -> bool {
    if dir.join(coursecraft_publish::REVIEW_MARKER).is_file() {
        return true;
    }
    if std::fs::symlink_metadata(dir.join("review.html")).is_err() {
        return false;
    }
    is_legacy_review_readme(&dir.join("README.txt"))
}

/// The first line of a review note, read only up to its end so a hostile or
/// huge README cannot make publish scan the whole file.
fn is_legacy_review_readme(path: &Path) -> bool {
    use std::io::Read as _;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut first: Vec<u8> = Vec::new();
    let mut buf = [0u8; 64];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if let Some(at) = buf[..n].iter().position(|&b| b == b'\n') {
                    first.extend_from_slice(&buf[..at]);
                    break;
                }
                first.extend_from_slice(&buf[..n]);
                if first.len() > 128 {
                    break;
                }
            }
            Err(_) => return false,
        }
    }
    let first = first.strip_suffix(b"\r").unwrap_or(&first);
    matches!(std::str::from_utf8(first), Ok("CourseCraft review copy"))
}

/// Largest marker file whose recorded file list is trusted at all, and the
/// most paths it may record; anything bigger is treated as a legacy marker
/// with no list (prune almost nothing) rather than scanned whole.
const MAX_MARKER_BYTES: u64 = 16 * 1024 * 1024;
const MAX_RECORDED_FILES: usize = 200_000;

/// Whether a path recorded in a marker is a plain relative path inside the
/// publish folder: no absolute prefix, no `..` or `.` components, no
/// backslashes. Recorded lists are untrusted input (anyone can plant a
/// marker), so anything else is ignored rather than followed.
fn is_safe_recorded_path(rel: &str) -> bool {
    if rel.is_empty() || rel.len() > 4096 || rel.contains('\\') || rel.contains('\0') {
        return false;
    }
    let path = Path::new(rel);
    !path.is_absolute()
        && path
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}

/// The file list a marker in `dir` recorded, when it carries one: this
/// publish's own markers record every relative path they wrote, in the
/// marker's `files` field, beside the `standard` the player reads. A marker
/// without the field (written before lists existed), a linked marker, or an
/// oversized one yields `None`.
fn recorded_files_from_marker(
    dir: &Path,
    marker: &str,
) -> Option<std::collections::HashSet<String>> {
    let path = dir.join(marker);
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_MARKER_BYTES {
        return None;
    }
    let text = std::fs::read_to_string(&path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let files = value.get("files")?.as_array()?;
    if files.len() > MAX_RECORDED_FILES {
        return None;
    }
    let mut recorded = std::collections::HashSet::new();
    for entry in files {
        if let Some(rel) = entry.as_str()
            && is_safe_recorded_path(rel)
        {
            recorded.insert(rel.to_owned());
        }
    }
    Some(recorded)
}

/// The folder marker's bytes: the standard the player and any LMS read,
/// plus the relative paths this publish wrote, so a later publish into the
/// same folder removes only what an earlier publish recorded. The paths are
/// package-relative, never absolute, so they leak nothing about the
/// author's machine. Zip output is built separately and never carries this
/// list, so a learner package is byte-for-byte what it was.
fn folder_marker_bytes(
    standard_id: &str,
    recorded: &std::collections::BTreeSet<String>,
) -> Vec<u8> {
    let value = serde_json::json!({ "standard": standard_id, "files": recorded });
    serde_json::to_vec(&value)
        .unwrap_or_else(|_| format!("{{\"standard\":{standard_id:?}}}").into_bytes())
}

/// The build hash in `name` when it is exactly a player build file this
/// app generates: `coursecraft-player-<16 hex digits>.js` or
/// `coursecraft-player-<16 hex digits>_bg.wasm`. Anything else — including
/// an author's own file that merely starts with the player prefix — is not
/// a generated name and is never pruned by a legacy folder.
fn hashed_player_hash(name: &str) -> Option<&str> {
    let rest = name.strip_prefix("coursecraft-player-")?;
    let hash = rest
        .strip_suffix("_bg.wasm")
        .or_else(|| rest.strip_suffix(".js"))?;
    if hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hash)
    } else {
        None
    }
}

/// Remove one regular file inside `dir` by its recorded relative path,
/// refusing to follow any link or leave the folder. A path that is missing,
/// linked, or not a plain file is left alone. Folder ancestors left empty
/// by the removal are removed too, never `dir` itself.
fn remove_recorded_path(dir: &Path, rel: &str) -> Res<()> {
    let mut current = dir.to_path_buf();
    for part in rel.split('/') {
        current.push(part);
        if current.is_symlink() {
            return Ok(());
        }
    }
    let Ok(meta) = std::fs::symlink_metadata(&current) else {
        return Ok(());
    };
    if !meta.is_file() {
        return Ok(());
    }
    // Belt and braces: the real parent folder must stay inside `dir`.
    if let (Ok(real_dir), Some(parent)) = (
        std::fs::canonicalize(dir),
        current.parent().map(std::fs::canonicalize),
    ) && let Ok(real_parent) = parent
        && !real_parent.starts_with(&real_dir)
    {
        return Ok(());
    }
    std::fs::remove_file(&current).map_err(|e| format!("{}: {e}", current.display()))?;
    let mut ancestor = current.parent().map(Path::to_path_buf);
    while let Some(folder) = ancestor
        && folder != dir
        && folder.starts_with(dir)
    {
        let empty = std::fs::read_dir(&folder).is_ok_and(|mut entries| entries.next().is_none());
        if !empty {
            break;
        }
        if std::fs::remove_dir(&folder).is_err() {
            break;
        }
        ancestor = folder.parent().map(Path::to_path_buf);
    }
    Ok(())
}

/// Remove a legacy review copy's own files (its page, note and marker) from
/// `dir`. Review comments must never remain in a learner package folder, so
/// an old `review.html` with a CourseCraft review marker (or the legacy
/// review note) goes even when no file list was recorded; nothing else in
/// `keep` (the new publish's own paths) is touched, and no link is followed.
fn remove_legacy_review_files(dir: &Path, keep: &std::collections::HashSet<String>) -> Res<()> {
    for name in ["review.html", coursecraft_publish::REVIEW_MARKER] {
        if keep.contains(name) {
            continue;
        }
        let path = dir.join(name);
        if path.is_symlink() {
            continue;
        }
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
            std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    if !keep.contains("README.txt") && is_legacy_review_readme(&dir.join("README.txt")) {
        let path = dir.join("README.txt");
        if !path.is_symlink() {
            std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// Pruning for a folder whose earlier publish recorded no file list (a
/// folder written before lists existed): delete nothing except hashed
/// player build files, which are unmistakably ours, and the review copy's
/// own files above. Everything else — the author's own files beside an old
/// publish — stays.
fn prune_legacy_publish_files(dir: &Path, keep: &std::collections::HashSet<String>) -> Res<()> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        found.push((
            entry.file_name().to_string_lossy().into_owned(),
            entry.path(),
        ));
    }
    // Only a recognised published pair is pruned: the script and the wasm
    // build sharing one 16-digit hash. A lone file with a generated-looking
    // name may be the author's own, so when the pair is not there, keep it.
    let mut paired: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for (name, _) in &found {
        if let Some(hash) = hashed_player_hash(name) {
            let partner = if name.ends_with("_bg.wasm") {
                format!("coursecraft-player-{hash}.js")
            } else {
                format!("coursecraft-player-{hash}_bg.wasm")
            };
            if found.iter().any(|(n, _)| n == &partner) {
                paired.insert(hash);
            }
        }
    }
    for (name, path) in &found {
        if keep.contains(name) {
            continue;
        }
        let Some(hash) = hashed_player_hash(name) else {
            continue;
        };
        if !paired.contains(hash) || path.is_symlink() {
            continue;
        }
        if std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
            std::fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// Refuse a publish destination inside `dir` that would write through a
/// link, or onto the source course itself: every existing component of
/// `rel`, and `rel` itself, must not be a link, and the destination must
/// not share the course file's identity (a hard link) or resolve to it.
fn check_publish_dest(dir: &Path, rel: &str, source: &Path) -> Res<()> {
    if !is_safe_recorded_path(rel) {
        return Err(format!(
            "{rel}: refusing to write outside the publish folder"
        ));
    }
    let dest = dir.join(rel);
    if coursecraft_publish::same_file_identity(&dest, source)
        || resolve_for_compare(&dest) == resolve_for_compare(source)
    {
        return Err(format!(
            "{}: refusing to overwrite the course file being published",
            dest.display()
        ));
    }
    let mut current = dir.to_path_buf();
    let parts: Vec<&str> = rel.split('/').collect();
    for (index, part) in parts.iter().enumerate() {
        current.push(part);
        match std::fs::symlink_metadata(&current) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(format!(
                        "{}: refusing to write through a link",
                        current.display()
                    ));
                }
                if index + 1 < parts.len() && !meta.is_dir() {
                    return Err(format!(
                        "{}: refusing to write through a file",
                        current.display()
                    ));
                }
                if index + 1 == parts.len() && meta.is_dir() {
                    return Err(format!(
                        "{}: a folder is in the way of this file",
                        current.display()
                    ));
                }
            }
            Err(_) => break,
        }
    }
    Ok(())
}

/// Write one published file into `dir` at `rel`, beside-and-rename through a
/// sibling temp file, after re-checking that neither the destination nor
/// any folder component inside `dir` is a link. Renaming replaces a linked
/// or hardlinked name itself rather than writing through it to its target.
fn write_publish_file(dir: &Path, rel: &str, bytes: &[u8], source: &Path) -> Res<()> {
    use std::io::Write as _;
    check_publish_dest(dir, rel, source)?;
    let dest = dir.join(rel);
    // Create missing parent folders one by one, re-checking each step, so a
    // linked folder component is refused rather than created through.
    let mut current = dir.to_path_buf();
    let parts: Vec<&str> = rel.split('/').collect();
    for part in parts.iter().take(parts.len().saturating_sub(1)) {
        current.push(part);
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(format!(
                    "{}: refusing to write through a link",
                    current.display()
                ));
            }
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                return Err(format!("{}: a file blocks this folder", current.display()));
            }
            Err(_) => {
                std::fs::create_dir(&current).map_err(|e| format!("{}: {e}", current.display()))?;
            }
        }
    }
    let tmp = sibling_temp_path(&dest, "file");
    let result = (|| -> Res<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| format!("{}: {e}", tmp.display()))?;
        file.write_all(bytes)
            .map_err(|e| format!("{}: {e}", tmp.display()))?;
        file.sync_all()
            .map_err(|e| format!("{}: {e}", tmp.display()))?;
        drop(file);
        check_publish_dest(dir, rel, source)?;
        std::fs::rename(&tmp, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Write a folder publish into `dir` without ever deleting or overwriting
/// the author's own files:
///
/// - every destination is checked before anything is pruned or written
///   (no writes through links, nothing onto the source course), and the
///   input-as-output refusal is re-run once `dir` exists, so a path through
///   folders that did not exist yet cannot slip past it;
/// - pruning removes only paths an earlier publish recorded in its marker
///   (confined to `dir`, links never followed) that this publish does not
///   write again, plus a legacy review copy's own files, so review comments
///   never remain in a learner package folder;
/// - a folder from before markers recorded lists loses nothing except
///   hashed player build files and that review copy;
/// - the new marker (written last) records exactly the paths written.
fn write_publish_folder(
    dir: &Path,
    source: &Path,
    standard: StandardArg,
    files: &[PackageFile],
) -> Res<()> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    refuse_publish_outputs(source, None, Some(dir))?;
    let marker_name = standard.marker_name();
    let mut recorded: std::collections::BTreeSet<String> =
        files.iter().map(|f| f.path.clone()).collect();
    recorded.insert(marker_name.to_owned());
    let keep: std::collections::HashSet<String> = recorded.iter().cloned().collect();
    for rel in &recorded {
        check_publish_dest(dir, rel, source)?;
    }
    let was_review = is_review_dir(dir);
    let review_html = dir.join("review.html");
    if standard != StandardArg::Review
        && was_review
        && !keep.contains("review.html")
        && std::fs::symlink_metadata(&review_html)
            .is_ok_and(|meta| meta.file_type().is_symlink() || !meta.is_file())
    {
        return Err(format!(
            "{}: refusing to publish a learner package beside a review.html that cannot be removed",
            review_html.display()
        ));
    }
    let mut recorded_old: Option<std::collections::HashSet<String>> = None;
    for marker in [
        coursecraft_publish::REVIEW_MARKER,
        coursecraft_publish::PACKAGE_MARKER,
    ] {
        if let Some(list) = recorded_files_from_marker(dir, marker) {
            recorded_old
                .get_or_insert_with(std::collections::HashSet::new)
                .extend(list);
        }
    }
    match &recorded_old {
        Some(old) => {
            let mut stale: Vec<String> =
                old.iter().filter(|p| !keep.contains(*p)).cloned().collect();
            stale.sort();
            for rel in stale {
                remove_recorded_path(dir, &rel)?;
            }
        }
        None => prune_legacy_publish_files(dir, &keep)?,
    }
    if standard != StandardArg::Review && was_review {
        remove_legacy_review_files(dir, &keep)?;
        if !keep.contains("review.html") && std::fs::symlink_metadata(&review_html).is_ok() {
            return Err(format!(
                "{}: refusing to publish a learner package beside a review.html that could not be removed",
                review_html.display()
            ));
        }
    }
    for file in files {
        if file.path == marker_name {
            continue;
        }
        write_publish_file(dir, &file.path, &file.bytes, source)?;
    }
    let marker_bytes = folder_marker_bytes(standard.marker_id(), &recorded);
    write_publish_file(dir, marker_name, &marker_bytes, source)
}

/// Write a published package zip atomically through a sibling temp file,
/// syncing to disk before renaming over `target`.
pub(crate) fn write_zip_atomic(target: &Path, files: &[PackageFile]) -> Res<u64> {
    write_zip_atomic_with(target, files, &|_| {})
}

/// [`write_zip_atomic`] reporting progress.
pub(crate) fn write_zip_atomic_with(
    target: &Path,
    files: &[PackageFile],
    progress: &dyn Fn(&PublishProgress),
) -> Res<u64> {
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let tmp = sibling_temp_path(target, "package.zip");
    let result = (|| -> Res<u64> {
        let len = {
            let file =
                std::fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
            let mut writer = std::io::BufWriter::with_capacity(256 * 1024, file);
            zip_package_to_with_progress(files, &mut writer, progress, &|| false)
                .map_err(|e| format!("zip error: {e}"))?;
            std::io::Write::flush(&mut writer).map_err(|e| format!("{}: {e}", tmp.display()))?;
            let file = writer
                .into_inner()
                .map_err(|e| format!("{}: {}", tmp.display(), e.error()))?;
            file.sync_all()
                .map_err(|e| format!("{}: {e}", tmp.display()))?;
            file.metadata().map_or(0, |m| m.len())
        };
        std::fs::rename(&tmp, target).map_err(|e| format!("{}: {e}", target.display()))?;
        Ok(len)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Stream a `.ccraft` archive to a sibling temp file, sync and verify that it
/// opens again, then rename it into place.
pub(crate) fn write_ccraft_archive<B: AsRef<[u8]>>(
    out: &Path,
    course: &Course,
    media: &[(String, B)],
) -> Res<()> {
    coursecraft_format::save_ccraft_atomic(out, course, media).map_err(|e| match e {
        coursecraft_format::SaveCcraftError::Io(io) => format!("{}: {io}", out.display()),
        coursecraft_format::SaveCcraftError::Save(fe) => format!("save project error: {fe}"),
        coursecraft_format::SaveCcraftError::Verify(fe) => {
            format!("the saved file could not be opened again ({fe})")
        }
    })
}

/// Write `course.json` text and, when the course has media, the media into the
/// `media/` folder beside it, as a bare `course.json` expects. A file that
/// already holds the same bytes is left alone; a link is never written through.
fn write_course_json_file<B: AsRef<[u8]>>(
    out: &Path,
    course: &Course,
    media: &[(String, B)],
) -> Res<()> {
    coursecraft_format::write_course_json_atomic(out, course, media).map_err(|e| match e {
        coursecraft_format::FormatError::UnsafePath(msg) => {
            if msg.ends_with(": refusing to write through a link") {
                msg
            } else {
                format!("media name {msg:?} is not a safe path")
            }
        }
        coursecraft_format::FormatError::Zip(msg) => format!("{}: {msg}", out.display()),
        other => format!("{}: {other}", out.display()),
    })
}

/// Write a course to `.ccraft`, `.json` (with its media beside it) or a project
/// folder, by the extension of `out`.
fn write_course_output<B: AsRef<[u8]> + Sync>(
    out: &Path,
    course: &Course,
    media: &[(String, B)],
) -> Res<()> {
    let is_json = out
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if is_ccraft_path(out) {
        return write_ccraft_archive(out, course, media);
    }
    if is_json {
        return write_course_json_file(out, course, media);
    }
    let mut record = coursecraft_format::FolderRecord::new();
    coursecraft_format::save_project_folder(out, course, media, &mut record)
        .map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(())
}

fn run_export_xliff(
    course: PathBuf,
    target_language: String,
    format: &str,
    out: PathBuf,
) -> Res<ExitCode> {
    let format = TranslationFormat::from_id(format).unwrap_or_default();
    refuse_input_as_output(&course, &out)?;
    let loaded = load_project_any(&course)?;
    let text = export_translation(&loaded.course, &target_language, format)
        .map_err(|e| format!("export translation error: {e}"))?;
    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&out, text).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("Exported translation to {}", out.display());
    Ok(ExitCode::SUCCESS)
}

fn print_import_report(report: &coursecraft_format::xliff::ImportReport) {
    println!("Applied {} unit(s).", report.applied);
    for (name, ids) in [
        ("missing target", &report.missing_target),
        ("source changed", &report.source_changed),
        ("unknown id", &report.unknown_ids),
        ("placeholder mismatch", &report.placeholder_mismatch),
        ("too long", &report.too_long),
        ("unsupported script", &report.unsupported_script),
    ] {
        if !ids.is_empty() {
            println!("{name}: {}", ids.join(", "));
        }
    }
}

fn run_import_xliff(
    course: PathBuf,
    xliff: PathBuf,
    language: Option<&str>,
    out: PathBuf,
) -> Res<ExitCode> {
    refuse_input_as_output(&course, &out)?;
    let loaded = load_project_any(&course)?;
    let bytes = std::fs::read(&xliff).map_err(|e| format!("{}: {e}", xliff.display()))?;
    let doc = parse_translation(&bytes).map_err(|e| format!("{}: {e}", xliff.display()))?;
    let target = coursecraft_format::languages::import_target(&loaded.course, language, &doc)
        .map_err(|e| e.to_string())?;
    let (translated, report) = if let Some(tag) = &target {
        let mut course = loaded.course.clone();
        let report = coursecraft_format::languages::import_language(&mut course, tag, &doc)
            .map_err(|e| e.to_string())?;
        (course, report)
    } else {
        coursecraft_format::xliff::apply_xliff(&loaded.course, &doc)
    };
    if let Some(issue) = translated
        .validate()
        .into_iter()
        .find(|i| i.severity == Severity::Error)
    {
        let place = coursecraft_format::xliff::unit_id_for_issue_path(&translated, &issue.path)
            .map_or_else(|| issue.path.clone(), |unit| format!("unit {unit}"));
        return Err(format!(
            "translated course is invalid: {} ({place})",
            issue.message
        ));
    }
    write_course_output(&out, &translated, &loaded.media)?;
    if let Some(tag) = &target {
        println!("Language: {tag}. The main language stays as it was.");
    }
    print_import_report(&report);
    let skipped = !report.source_changed.is_empty()
        || !report.placeholder_mismatch.is_empty()
        || !report.too_long.is_empty();
    Ok(if skipped {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn run_import_questions(
    course: PathBuf,
    csv: &Path,
    out: PathBuf,
    bank: Option<String>,
) -> Res<ExitCode> {
    refuse_input_as_output(&course, &out)?;
    let loaded = load_project_any(&course)?;
    let bytes = std::fs::read(csv).map_err(|e| format!("{}: {e}", csv.display()))?;
    let text = String::from_utf8(bytes)
        .map_err(|e| format!("{}: not valid UTF-8 ({e})", csv.display()))?;
    let mut session = Session::new(loaded.course);
    let mut params = serde_json::json!({ "csv": text });
    if let (Some(name), Some(map)) = (bank, params.as_object_mut()) {
        map.insert("bank".to_owned(), serde_json::Value::String(name));
    }
    let done = session
        .execute("bank.import_csv", &params)
        .map_err(|e| e.to_string())?;
    write_course_output(&out, &session.course, &loaded.media)?;
    println!(
        "Imported {} question(s) into bank {}",
        done["imported"].as_u64().unwrap_or(0),
        done["bank"].as_str().unwrap_or("?")
    );
    Ok(ExitCode::SUCCESS)
}

/// A status filter from `--status`: `open`, `fixed`, or `won't fix` (the
/// usual spellings count, as they do in the CSV reader).
fn parse_comment_status_filter(text: &str) -> Res<coursecraft_course::CommentStatus> {
    if text.trim().is_empty() {
        return Err("status must not be empty; expected open, fixed, or won't fix".to_owned());
    }
    coursecraft_course::CommentStatus::parse(text)
        .ok_or_else(|| format!("unknown status '{text}'; expected open, fixed, or won't fix"))
}

/// The `slide` display label for a comment, as the review CSV writes it:
/// `Slide 3: Title` in play order, the slide title or id for a slide outside
/// play order, and empty when the slide was deleted.
fn comment_slide_label(course: &Course, slide_id: &str) -> String {
    if let Some(index) = course.slide_index(slide_id) {
        let title = course
            .slides()
            .nth(index)
            .map_or("", |slide| slide.title.as_str());
        let name = if title.trim().is_empty() {
            slide_id
        } else {
            title.trim()
        };
        return format!("Slide {}: {}", index.saturating_add(1), name);
    }
    course.slide(slide_id).map_or_else(String::new, |slide| {
        if slide.title.trim().is_empty() {
            slide.id.clone()
        } else {
            slide.title.trim().to_owned()
        }
    })
}

/// One comment as JSON, with every field present (the stored form omits
/// defaults such as an open status) plus its slide label and deleted flag.
fn comment_list_json(course: &Course, comment: &coursecraft_course::Comment) -> serde_json::Value {
    serde_json::json!({
        "id": comment.id,
        "reply_to": comment.reply_to,
        "slide_id": comment.slide_id,
        "slide": comment_slide_label(course, &comment.slide_id),
        "slide_deleted": course.comment_slide_deleted(comment),
        "layer_id": comment.layer_id,
        "x": comment.x,
        "y": comment.y,
        "time_ms": comment.time_ms,
        "reviewer": comment.reviewer,
        "date": comment.date,
        "text": comment.text,
        "status": comment.status.as_str(),
        "round": comment.round,
        "course_id": comment.source_course_id,
        "course_version": comment.source_course_version,
    })
}

/// The comments `comments list` shows: every comment, or only those with the
/// filtered status.
fn listed_comments(
    course: &Course,
    status: Option<coursecraft_course::CommentStatus>,
) -> Vec<&coursecraft_course::Comment> {
    course
        .comments
        .iter()
        .filter(|comment| status.is_none_or(|want| comment.status == want))
        .collect()
}

fn comments_list_text(
    course: &Course,
    status: Option<coursecraft_course::CommentStatus>,
) -> String {
    use std::fmt::Write as _;

    let shown = listed_comments(course, status);
    if shown.is_empty() {
        return "No comments.".to_owned();
    }
    let mut out = String::new();
    for comment in shown {
        let slide = if course.comment_slide_deleted(comment) {
            "Slide deleted".to_owned()
        } else {
            comment_slide_label(course, &comment.slide_id)
        };
        let who = if comment.reviewer.trim().is_empty() {
            String::new()
        } else {
            format!("{}: ", comment.reviewer)
        };
        let reply = comment
            .reply_to
            .as_deref()
            .map_or_else(String::new, |parent| format!(" (reply to {parent})"));
        let text: String = comment
            .text
            .chars()
            .map(|c| {
                if matches!(c, '\n' | '\r' | '\t') {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let _ = writeln!(
            out,
            "{} [{}] {} — {who}{text}{reply}",
            comment.id,
            comment.status.as_str(),
            slide
        );
    }
    out.trim_end().to_owned()
}

fn run_comments_list(course: PathBuf, status: Option<String>, json: bool) -> Res<ExitCode> {
    let loaded = load(&course)?;
    let filter = match &status {
        Some(text) => Some(parse_comment_status_filter(text)?),
        None => None,
    };
    if json {
        let shown = listed_comments(&loaded, filter);
        let value = serde_json::json!({
            "count": shown.len(),
            "comments": shown
                .iter()
                .map(|comment| comment_list_json(&loaded, comment))
                .collect::<Vec<_>>(),
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?
        );
    } else {
        println!("{}", comments_list_text(&loaded, filter));
    }
    Ok(ExitCode::SUCCESS)
}

fn run_comments_export(course: PathBuf, out: PathBuf) -> Res<ExitCode> {
    refuse_input_as_output(&course, &out)?;
    let loaded = load(&course)?;
    let mut session = Session::new(loaded);
    let done = session
        .execute("comments.export_csv", &serde_json::json!({}))
        .map_err(|e| e.to_string())?;
    let csv = done["csv"].as_str().unwrap_or_default();
    let count = done["count"].as_u64().unwrap_or(0);
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&out, csv).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("Exported {count} comment(s) to {}", out.display());
    Ok(ExitCode::SUCCESS)
}

#[test]
fn comments_export_protects_project_and_aliases() -> Res<()> {
    let dir = std::env::temp_dir().join(format!("cc-export-{}", std::process::id()));
    let file = dir.join("course.json");
    let bytes = include_bytes!("../../../examples/hello-course/course.json");
    std::fs::create_dir_all(dir.join("sub")).map_err(|e| e.to_string())?;
    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    for input in [&file, &dir] {
        for output in [file.clone(), dir.join("sub/../course.json")] {
            assert!(run_comments_export(input.clone(), output).is_err());
            assert_eq!(std::fs::read(&file).map_err(|e| e.to_string())?, bytes);
        }
    }
    std::fs::remove_dir_all(dir).map_err(|e| e.to_string())
}

/// The import summary as plain text. Rejected rows name the file they came
/// from; a whole-file failure (row 0) names only the file.
fn import_feedback_summary(result: &serde_json::Value, csvs: &[PathBuf]) -> String {
    use std::fmt::Write as _;

    let count = |key: &str| {
        result
            .get(key)
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0)
    };
    let mut out = String::new();
    let _ = writeln!(out, "New comments: {}", count("new"));
    let _ = writeln!(out, "Changed comments: {}", count("changed"));
    let _ = writeln!(out, "Replies: {}", count("replies"));
    let _ = writeln!(out, "Duplicates skipped: {}", count("unchanged"));
    let _ = writeln!(out, "On deleted slides: {}", count("slide_deleted"));
    let _ = writeln!(out, "From another course: {}", count("other_course"));
    let _ = writeln!(out, "From an older version: {}", count("older_version"));
    let _ = writeln!(out, "Rejected rows: {}", count("rejected_count"));
    if let Some(rows) = result.get("rejected").and_then(serde_json::Value::as_array) {
        for row in rows {
            let file = row
                .get("file")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            let name = usize::try_from(file)
                .ok()
                .and_then(|i| csvs.get(i))
                .map_or_else(
                    || format!("file {}", file.saturating_add(1)),
                    |p| p.display().to_string(),
                );
            let message = row
                .get("message")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            match row
                .get("row")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0)
            {
                0 => {
                    let _ = writeln!(out, "{name}: {message}");
                }
                line => {
                    let _ = writeln!(out, "{name}, row {line}: {message}");
                }
            }
        }
    }
    out.trim_end().to_owned()
}

/// `import-feedback` without printing: returns the exit code (1 when rows
/// were rejected) and the summary text.
fn run_import_feedback_inner(
    course: PathBuf,
    csvs: &[PathBuf],
    out: Option<PathBuf>,
) -> Res<(ExitCode, String)> {
    if csvs.len() > 100 {
        return Err(format!(
            "too many CSV files: at most 100, found {}",
            csvs.len()
        ));
    }
    if let Some(target) = &out {
        refuse_input_as_output(&course, target)?;
    }
    let loaded = load_project_any(&course)?;
    let mut texts = Vec::with_capacity(csvs.len());
    let mut total = 0usize;
    for path in csvs {
        let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let text = coursecraft_format::review_csv::read_feedback_text(
            file,
            coursecraft_format::review_csv::MAX_REVIEW_CSV_BYTES.saturating_sub(total),
        )
        .map_err(|e| format!("{}: {e}", path.display()))?;
        total = total
            .checked_add(text.len())
            .ok_or_else(|| "feedback CSV files are too large in all".to_owned())?;
        if total > coursecraft_format::review_csv::MAX_REVIEW_CSV_BYTES {
            return Err(format!(
                "feedback CSV files are too large in all (at most {} bytes)",
                coursecraft_format::review_csv::MAX_REVIEW_CSV_BYTES
            ));
        }
        texts.push(text);
    }
    let mut session = Session::new(loaded.course);
    let result = session
        .execute("comments.import_csv", &serde_json::json!({ "csvs": texts }))
        .map_err(|e| e.to_string())?;
    let media = &loaded.media;
    match &out {
        Some(target) => write_course_output(target, &session.course, media)?,
        None => write_course_output(&course, &session.course, media)?,
    }
    let rejected = result
        .get("rejected_count")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let code = if rejected > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    };
    Ok((code, import_feedback_summary(&result, csvs)))
}

fn run_import_feedback(course: PathBuf, csvs: Vec<PathBuf>, out: Option<PathBuf>) -> Res<ExitCode> {
    let (code, summary) = run_import_feedback_inner(course, &csvs, out)?;
    println!("{summary}");
    Ok(code)
}

fn run_player_export(course: PathBuf, out: PathBuf) -> Res<ExitCode> {
    refuse_input_as_output(&course, &out)?;
    let loaded = load_project_any(&course)?;
    let mut session = Session::new(loaded.course);
    let preset = session
        .execute("course.export_player", &serde_json::json!({}))
        .map_err(|e| e.to_string())?;
    let pretty = serde_json::to_string_pretty(&preset)
        .map_err(|e| format!("serialize player preset: {e}"))?;
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&out, format!("{pretty}\n")).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("Exported player preset to {}", out.display());
    Ok(ExitCode::SUCCESS)
}

fn run_player_import(course: PathBuf, file: PathBuf, out: PathBuf) -> Res<ExitCode> {
    refuse_input_as_output(&course, &out)?;
    let loaded = load_project_any(&course)?;
    let meta = std::fs::metadata(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    if meta.len() > coursecraft_course::MAX_PLAYER_PRESET_BYTES as u64 {
        return Err(format!(
            "{}: player preset exceeds {} bytes",
            file.display(),
            coursecraft_course::MAX_PLAYER_PRESET_BYTES
        ));
    }
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    if text.len() > coursecraft_course::MAX_PLAYER_PRESET_BYTES {
        return Err(format!(
            "{}: player preset exceeds {} bytes",
            file.display(),
            coursecraft_course::MAX_PLAYER_PRESET_BYTES
        ));
    }
    let available_media: Vec<&str> = loaded.media.iter().map(|(k, _)| k.as_str()).collect();
    let mut session = Session::new(loaded.course);
    let done = session
        .execute(
            "course.import_player",
            &serde_json::json!({
                "json": text,
                "available_media": available_media,
            }),
        )
        .map_err(|e| e.to_string())?;
    write_course_output(&out, &session.course, &loaded.media)?;
    let applied: Vec<&str> = done["applied"]
        .as_array()
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    let skipped: Vec<&str> = done["skipped"]
        .as_array()
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    println!("Applied player settings: {}", applied.join(", "));
    if !skipped.is_empty() {
        println!("Skipped: {}", skipped.join("; "));
    }
    let addresses: Vec<&str> = done["addresses"]
        .as_array()
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    if !addresses.is_empty() {
        println!("Its buttons open: {}", addresses.join(", "));
    }
    Ok(ExitCode::SUCCESS)
}

/// Collect publishable SVGs and caption tracks before deciding whether to scan fonts.
pub(crate) fn collect_svg_media(
    course: &Course,
    archive_media: Option<&std::collections::HashMap<String, std::sync::Arc<[u8]>>>,
    course_dir: &Path,
) -> Vec<(String, std::sync::Arc<[u8]>)> {
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut out = Vec::new();
    coursecraft_course::visit_course_media(
        course,
        coursecraft_course::MediaScope::Publishable,
        &mut |r| {
            let src = r.src.trim();
            let is_svg = src
                .as_bytes()
                .get(src.len().saturating_sub(4)..)
                .is_some_and(|t| t.eq_ignore_ascii_case(b".svg"))
                || src
                    .as_bytes()
                    .get(src.len().saturating_sub(5)..)
                    .is_some_and(|t| t.eq_ignore_ascii_case(b".svgz"));
            let caption = matches!(r.role, coursecraft_course::MediaRole::Caption);
            if !(is_svg || caption) || !seen.insert(src.to_owned()) {
                return;
            }
            let bytes = match archive_media {
                Some(map) => map.get(src).or_else(|| map.get(r.src)).cloned(),
                None => read_media_file(&course_dir.join("media"), src).map(std::sync::Arc::from),
            };
            if let Some(bytes) = bytes {
                out.push((src.to_owned(), bytes));
            }
        },
    );
    out
}

/// The media the fallback-font scan sees: publishable SVGs and caption
/// tracks, plus every font file the course itself embeds, read from the
/// project or the archive. This is the one collection `validate`,
/// `publish` and `render` share (M106 s6): the scan subtracts characters
/// the course's own font bytes already draw, so leaving the font files
/// out made validate name a different fallback font (and reason) from
/// the one publish embeds.
pub(crate) fn collect_font_scan_media(
    course: &Course,
    archive_media: Option<&std::collections::HashMap<String, std::sync::Arc<[u8]>>>,
    course_dir: &Path,
) -> Vec<(String, std::sync::Arc<[u8]>)> {
    let mut media = collect_svg_media(course, archive_media, course_dir);
    for face in &course.fonts {
        if media.iter().any(|(name, _)| name == &face.src) {
            continue;
        }
        let bytes = match archive_media {
            Some(map) => map.get(&face.src).cloned(),
            None => read_media_file(&course_dir.join("media"), &face.src).map(std::sync::Arc::from),
        };
        if let Some(bytes) = bytes {
            media.push((face.src.clone(), bytes));
        }
    }
    media
}

/// True when `course` (or its SVG pictures in `media`) references at least one
/// non-Inter font face that is not already embedded in `course.fonts`.
pub(crate) fn needs_system_font_scan_with_media(
    course: &Course,
    media: &[(String, std::sync::Arc<[u8]>)],
) -> bool {
    coursecraft_publish::collect_used_font_weights_with_media(course, media)
        .into_iter()
        .any(|(family, weight, italic)| {
            !course.fonts.iter().any(|f| {
                f.family.trim().eq_ignore_ascii_case(family.trim())
                    && f.weight_value() == weight
                    && f.style.is_italic() == italic
            })
        })
        || coursecraft_publish::course_needs_fallback_fonts(course, media)
}

#[cfg(test)]
pub(crate) fn needs_system_font_scan(course: &Course) -> bool {
    needs_system_font_scan_with_media(course, &[])
}

pub(crate) struct CliFontProvider<'a>(
    pub(crate) &'a coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontIndex,
);

impl coursecraft_publish::PublishFontProvider for CliFontProvider<'_> {
    fn lookup_font(
        &self,
        family: &str,
        style: coursecraft_course::FontStyle,
    ) -> coursecraft_publish::PublishFontLookup {
        use coursecraft_course::FontStyle;
        use coursecraft_ui_egui::coursecraft_media::FontFileStyle;
        let media_style = match style {
            FontStyle::Regular => FontFileStyle::Regular,
            FontStyle::Bold => FontFileStyle::Bold,
            FontStyle::Italic => FontFileStyle::Italic,
            FontStyle::BoldItalic => FontFileStyle::BoldItalic,
        };
        let Some((_, face)) = self.0.resolve_face(family, media_style) else {
            return coursecraft_publish::PublishFontLookup::Missing;
        };
        found_face(self.0, face)
    }

    fn lookup_font_weighted(
        &self,
        family: &str,
        weight: u16,
        italic: bool,
    ) -> coursecraft_publish::PublishFontLookup {
        let Some((_, face)) = self.0.resolve_weighted(family, weight, italic) else {
            return coursecraft_publish::PublishFontLookup::Missing;
        };
        found_face(self.0, face)
    }

    fn lookup_covering(
        &self,
        ch: char,
        prefer: Option<&str>,
    ) -> coursecraft_publish::PublishCoveringLookup {
        let Some((family, face)) = self.0.covering_face(ch, prefer) else {
            return coursecraft_publish::PublishCoveringLookup::Missing;
        };
        found_covering_face(self.0, family, face)
    }

    fn lookup_covering_weighted(
        &self,
        ch: char,
        prefer: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> coursecraft_publish::PublishCoveringLookup {
        let Some((family, face)) = self.0.covering_face_styled(ch, prefer, weight, italic) else {
            return coursecraft_publish::PublishCoveringLookup::Missing;
        };
        found_covering_face(self.0, family, face)
    }

    fn lookup_covering_all(
        &self,
        chars: &[char],
        prefer: Option<&str>,
    ) -> coursecraft_publish::PublishCoveringLookup {
        // One face for the whole run when there is one (M104 s10), ranked
        // by the shared coverage rules: well-known script font, regular
        // weight, ahead of UI-only and ultra-thin faces.
        let Some((family, face)) = self.0.face_covering_chars(chars, prefer, 400) else {
            return coursecraft_publish::PublishCoveringLookup::Missing;
        };
        found_covering_face(self.0, family, face)
    }

    fn lookup_covering_all_weighted(
        &self,
        chars: &[char],
        prefer: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> coursecraft_publish::PublishCoveringLookup {
        self.lookup_covering_all_weighted_for_lang(chars, prefer, None, weight, italic)
    }

    fn lookup_covering_all_weighted_for_lang(
        &self,
        chars: &[char],
        prefer: Option<&str>,
        lang: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> coursecraft_publish::PublishCoveringLookup {
        let Some((family, face)) = self
            .0
            .face_covering_chars_styled_with_lang(chars, prefer, lang, weight, italic)
        else {
            return coursecraft_publish::PublishCoveringLookup::Missing;
        };
        found_covering_face(self.0, family, face)
    }
}

/// The publish covering lookup result for one installed face.
fn found_covering_face(
    index: &coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontIndex,
    family: &coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontFamily,
    face: &coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontFace,
) -> coursecraft_publish::PublishCoveringLookup {
    use coursecraft_course::FontStyle;
    use coursecraft_ui_egui::coursecraft_media::FontFileStyle;
    if face.embedding_restricted {
        return coursecraft_publish::PublishCoveringLookup::Restricted {
            family: family.name.clone(),
        };
    }
    let Some(bytes) = index.load_face_bytes(face) else {
        return coursecraft_publish::PublishCoveringLookup::Unreadable {
            family: family.name.clone(),
        };
    };
    let style = match face.style {
        FontFileStyle::Regular => FontStyle::Regular,
        FontFileStyle::Bold => FontStyle::Bold,
        FontFileStyle::Italic => FontStyle::Italic,
        FontFileStyle::BoldItalic => FontStyle::BoldItalic,
    };
    let extension = if bytes.starts_with(b"OTTO") {
        "otf"
    } else if bytes.starts_with(b"ttcf") {
        "ttc"
    } else {
        "ttf"
    };
    coursecraft_publish::PublishCoveringLookup::Found(coursecraft_publish::PublishCoveringFont {
        family: family.name.clone(),
        style,
        weight: Some(face.weight),
        bytes,
        extension,
        face_index: face.face_index,
    })
}

/// The desktop installed-font provider the publish command already uses,
/// for the picture commands (`render`, `snapshot-player`, `snapshot-editor`)
/// so agents see the text the author sees (M104 s10). Absent on wasm.
#[cfg(not(target_arch = "wasm32"))]
fn desktop_font_provider() -> Option<std::sync::Arc<dyn coursecraft_render::SystemFontProvider>> {
    Some(std::sync::Arc::new(
        coursecraft_render::IndexFontProvider::desktop().clone(),
    ))
}

#[cfg(target_arch = "wasm32")]
fn desktop_font_provider() -> Option<std::sync::Arc<dyn coursecraft_render::SystemFontProvider>> {
    None
}

/// The publish lookup result for one installed face.
fn found_face(
    index: &coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontIndex,
    face: &coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontFace,
) -> coursecraft_publish::PublishFontLookup {
    use coursecraft_course::FontStyle;
    use coursecraft_ui_egui::coursecraft_media::FontFileStyle;
    if face.embedding_restricted {
        return coursecraft_publish::PublishFontLookup::Restricted;
    }
    let Some(bytes) = index.load_face_bytes(face) else {
        return coursecraft_publish::PublishFontLookup::Unreadable;
    };
    let actual_style = match face.style {
        FontFileStyle::Regular => FontStyle::Regular,
        FontFileStyle::Bold => FontStyle::Bold,
        FontFileStyle::Italic => FontStyle::Italic,
        FontFileStyle::BoldItalic => FontStyle::BoldItalic,
    };
    let extension = if bytes.starts_with(b"OTTO") {
        "otf"
    } else if bytes.starts_with(b"ttcf") {
        "ttc"
    } else {
        "ttf"
    };
    coursecraft_publish::PublishFontLookup::Found {
        style: actual_style,
        weight: Some(face.weight),
        bytes: bytes.to_vec(),
        extension,
    }
}

/// Write an imported course and its media as a `.ccraft` file (any letter case) or a
/// project folder, through the same atomic writers every other command uses: a temp
/// file beside the target, synced and checked, then renamed into place.
fn write_imported(
    course: &coursecraft_course::Course,
    media: &[(String, Vec<u8>)],
    out: &Path,
) -> Res<()> {
    write_course_output(out, course, media)
}

fn run_import_story(project: PathBuf, out: PathBuf) -> Res<ExitCode> {
    refuse_input_as_output(&project, &out)?;
    let font_index =
        coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontIndex::scan_default();
    let text = import_story_to(&project, &out, &|name| font_index.has_family(name))?;
    println!("{text}");
    Ok(ExitCode::SUCCESS)
}

/// Import a `.story` project into `out`, adding open-licence stand-ins for the fonts it
/// uses that are not `is_installed`; returns the text for the author: the experimental
/// note, each note, then the summary with its Fonts lines.
fn import_story_to(project: &Path, out: &Path, is_installed: &dyn Fn(&str) -> bool) -> Res<String> {
    if !coursecraft_story::IMPORT_ENABLED {
        return Err(coursecraft_story::IMPORT_UNAVAILABLE.to_owned());
    }
    let bytes = std::fs::read(project).map_err(|e| format!("{}: {e}", project.display()))?;
    let title = project
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported course");
    let mut imported = coursecraft_story::import_story(&bytes, title)
        .map_err(|e| format!("{}: {e}", project.display()))?;
    imported.report.fonts = Some(coursecraft_open_fonts::attach(
        &mut imported.course,
        &mut imported.media,
        is_installed,
    ));
    write_imported(&imported.course, &imported.media, out)?;
    let mut lines = vec![coursecraft_story::EXPERIMENTAL_NOTE.to_owned()];
    lines.extend(imported.report.notes.iter().map(ToString::to_string));
    lines.push(imported.report.summary_text());
    Ok(lines.join("\n"))
}

/// Import a SCORM package into `out`; returns the report text for the author.
fn import_scorm_to(package: &Path, out: &Path) -> Res<String> {
    import_scorm_to_with_cap(
        package,
        out,
        coursecraft_scorm_import::Limits::default().max_total_bytes,
    )
}

fn import_scorm_to_with_cap(package: &Path, out: &Path, max_bytes: u64) -> Res<String> {
    let meta = std::fs::metadata(package).map_err(|e| format!("{}: {e}", package.display()))?;
    if meta.len() > max_bytes {
        let mib = max_bytes / (1024 * 1024);
        let limit_desc = if mib > 0 {
            format!("{mib} MiB")
        } else {
            format!("{max_bytes} bytes")
        };
        return Err(format!(
            "{}: file is too large to import ({} bytes, limit {limit_desc}).",
            package.display(),
            meta.len(),
        ));
    }
    let bytes = std::fs::read(package).map_err(|e| format!("{}: {e}", package.display()))?;
    let title = package
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported course");
    let imported = coursecraft_scorm_import::import_scorm(&bytes, title)
        .map_err(|e| format!("{}: {e}", package.display()))?;
    write_imported(&imported.course, &imported.media, out)?;
    Ok(imported.report.summary_text())
}

fn run_import_scorm(package: PathBuf, out: PathBuf) -> Res<ExitCode> {
    refuse_input_as_output(&package, &out)?;
    println!("{}", import_scorm_to(&package, &out)?);
    Ok(ExitCode::SUCCESS)
}

fn run_import_pptx(deck: PathBuf, out: PathBuf) -> Res<ExitCode> {
    refuse_input_as_output(&deck, &out)?;
    let bytes = std::fs::read(&deck).map_err(|e| format!("{}: {e}", deck.display()))?;
    let title = deck
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported course");
    let mut imported = coursecraft_pptx::import_pptx(&bytes, title)
        .map_err(|e| format!("{}: {e}", deck.display()))?;
    let font_index =
        coursecraft_ui_egui::coursecraft_media::system_fonts::SystemFontIndex::scan_default();
    imported
        .report
        .filter_installed_fonts(|name| font_index.has_family(name));
    let added =
        coursecraft_open_fonts::attach(&mut imported.course, &mut imported.media, &|name| {
            font_index.has_family(name)
        });
    imported.report.apply_open_fonts(&added);
    if !imported.report.missing_fonts.is_empty() || !added.is_empty() {
        eprintln!("{}", imported.report.summary_window_text());
    }

    write_course_output(&out, &imported.course, &imported.media)?;

    for item in &imported.report.items {
        println!("Slide {}: {}", item.slide, item.note);
    }
    let skipped_count = imported.report.items.len();
    println!(
        "{} slides, {} items skipped",
        imported.report.slides, skipped_count
    );

    Ok(ExitCode::SUCCESS)
}

fn explain_non_course_file(path: &Path) -> Option<&'static str> {
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("csv"))
    {
        return Some(
            "This looks like a CSV file, not a course. Use `coursecraft-cli import-questions`.",
        );
    }
    let text = std::fs::read_to_string(path).ok()?;
    if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(&text)
        && !arr.is_empty()
    {
        if serde_json::from_str::<Vec<Step>>(&text).is_ok() {
            return Some(
                "This looks like a build script, not a course. Use `coursecraft-cli run`.",
            );
        }
        if serde_json::from_str::<Vec<Input>>(&text).is_ok() {
            return Some(
                "This looks like a simulate inputs file, not a course. Use `coursecraft-cli simulate`.",
            );
        }
    }
    None
}

fn run_editor(method: String, params: String, config_dir: Option<PathBuf>) -> Res<ExitCode> {
    let params_val: serde_json::Value =
        serde_json::from_str(&params).map_err(|e| format!("invalid JSON params: {e}"))?;

    let config_dir = config_dir
        .or_else(coursecraft_control::default_config_dir)
        .ok_or_else(|| "cannot determine config directory".to_string())?;

    let mut client = match coursecraft_control::ControlClient::connect_from_config(&config_dir) {
        Ok(c) => c,
        Err(
            coursecraft_control::ClientError::Discovery(_)
            | coursecraft_control::ClientError::Io(_),
        ) => {
            eprintln!(
                "no running editor: open the CourseCraft desktop app and check Help > Allow automation. \
                 Headless commands such as validate and run work without it."
            );
            return Ok(ExitCode::FAILURE);
        }
        Err(e) => {
            eprintln!("error: {e}");
            return Ok(ExitCode::FAILURE);
        }
    };

    match client.call(&method, params_val) {
        Ok(res) => {
            let pretty = serde_json::to_string_pretty(&res)
                .map_err(|e| format!("failed to serialize result: {e}"))?;
            println!("{pretty}");
            Ok(ExitCode::SUCCESS)
        }
        Err(e) => {
            eprintln!("{e}");
            Ok(ExitCode::FAILURE)
        }
    }
}

fn run_prove(
    course_path: &Path,
    standard: Option<StandardArg>,
    seeds: u32,
    json: bool,
    out: &mut impl std::io::Write,
) -> Res<ExitCode> {
    use coursecraft_engine::autopilot::{AutopilotOptions, prove_course};

    let course = load(course_path)?;
    let resolved_standard = test_standard(&course, standard);
    let opts = AutopilotOptions {
        standard: resolved_standard,
        seeds,
        ..AutopilotOptions::default()
    };
    let report = prove_course(&course, opts)?;
    if json {
        let mut val = serde_json::to_value(&report).map_err(|e| format!("json: {e}"))?;
        if let Some(obj) = val.as_object_mut() {
            obj.insert(
                "plain_summary".to_owned(),
                serde_json::Value::String(report.plain_summary()),
            );
        }
        let line = serde_json::to_string(&val).map_err(|e| format!("json: {e}"))?;
        let _ = writeln!(out, "{line}");
    } else {
        let _ = writeln!(out, "{}", report.plain_summary());
        for stuck in &report.stuck_slides {
            let _ = writeln!(
                out,
                "stuck [{}]: {} ({}) — {}",
                stuck.learner, stuck.slide_title, stuck.slide_id, stuck.reason
            );
        }
        for v in &report.lms_violations {
            let _ = writeln!(
                out,
                "lms [{} {}]: {} — {}",
                v.standard, v.rule, v.element, v.message
            );
        }
        for note in &report.manual_tests {
            let loc = note
                .slide_title
                .as_deref()
                .or(note.slide_id.as_deref())
                .unwrap_or("course");
            let _ = writeln!(out, "manual test ({loc}): {}", note.reason);
        }
    }
    Ok(if report.passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// The LMS standard Test course and the course report check for: the one
/// asked for, else the course's last publish target, else SCORM 1.2.
fn test_standard(
    course: &coursecraft_course::Course,
    standard: Option<StandardArg>,
) -> coursecraft_engine::pretend_lms::LmsTestStandard {
    use coursecraft_engine::pretend_lms::LmsTestStandard;
    match standard {
        Some(StandardArg::Scorm12) => LmsTestStandard::Scorm12,
        Some(StandardArg::Scorm2004) => LmsTestStandard::Scorm2004,
        Some(StandardArg::Cmi5) => LmsTestStandard::Cmi5,
        Some(StandardArg::Xapi) => LmsTestStandard::Xapi,
        Some(
            StandardArg::Lti | StandardArg::Web | StandardArg::Review | StandardArg::Cartridge,
        ) => LmsTestStandard::Scorm12,
        None => course
            .editor
            .last_publish
            .as_ref()
            .map(|p| LmsTestStandard::from_publish_stem(&p.standard))
            .unwrap_or_default(),
    }
}

/// Options of the `report` command.
struct ReportArgs {
    standard: Option<StandardArg>,
    seeds: u32,
    no_test: bool,
    by_slide: bool,
    json: bool,
    out: Option<PathBuf>,
}

fn run_report(
    course_path: &Path,
    args: &ReportArgs,
    stdout: &mut impl std::io::Write,
) -> Res<ExitCode> {
    use coursecraft_engine::autopilot::{AutopilotOptions, prove_course};
    use coursecraft_engine::course_report::{ReportView, course_report_with_file_lengths};

    if let Some(out_path) = &args.out {
        refuse_input_as_output(course_path, out_path)?;
    }
    let course = load(course_path)?;
    let target = test_standard(&course, args.standard);
    let test = if args.no_test {
        None
    } else {
        let opts = AutopilotOptions {
            standard: target,
            seeds: args.seeds,
            ..AutopilotOptions::default()
        };
        Some(prove_course(&course, opts))
    };
    let lengths = file_lengths_for_path(course_path, &course);
    let report = match &test {
        Some(Err(reason)) => course_report_with_file_lengths(&course, target, None, &lengths)
            .with_test_error(reason.clone()),
        Some(Ok(run)) => course_report_with_file_lengths(&course, target, Some(run), &lengths),
        None => course_report_with_file_lengths(&course, target, None, &lengths),
    };
    let text = if args.json {
        let mut line = serde_json::to_string_pretty(&report).map_err(|e| format!("json: {e}"))?;
        line.push('\n');
        line
    } else {
        report.to_markdown(if args.by_slide {
            ReportView::BySlide
        } else {
            ReportView::ByIssue
        })
    };
    match &args.out {
        Some(path) => {
            std::fs::write(path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
            let _ = writeln!(
                stdout,
                "{}: {} to fix before publishing, {} to check in Preview, {} with nothing to do",
                path.display(),
                report.counts.fix_before_publishing,
                report.counts.check_in_preview,
                report.counts.nothing_to_do
            );
        }
        None => {
            let _ = write!(stdout, "{text}");
        }
    }
    Ok(if report.ready_to_publish() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

#[test]
#[allow(clippy::unwrap_used)]
fn m104_s4_validation_uses_installed_faces() {
    struct Fake;
    impl coursecraft_render::SystemFontProvider for Fake {
        fn load_face(
            &self,
            _: &str,
            _: coursecraft_course::FontStyle,
        ) -> Option<(
            coursecraft_course::FontStyle,
            coursecraft_render::SystemFontData,
        )> {
            None
        }

        fn covers_char(&self, ch: char, _: Option<&str>) -> bool {
            ch == 'ƀ'
        }
    }
    let mut course =
        Course::from_json(include_str!("../../../examples/hello-course/course.json")).unwrap();
    course.title = "ƀƃ".into();
    let mut out = Vec::new();
    let warnings = located_glyph_warnings(&course, &[], Some(&Fake));
    assert_eq!(write_glyph_warnings(&warnings, &mut out), 1);
    let output = String::from_utf8(out).unwrap();
    assert!(
        output.contains("U+0183") && !output.contains("U+0180"),
        "{output}"
    );
}

fn located_glyph_warnings(
    course: &Course,
    media: &[(String, std::sync::Arc<[u8]>)],
    provider: Option<&dyn coursecraft_render::SystemFontProvider>,
) -> Vec<coursecraft_render::UndrawableChar> {
    let mut seen = std::collections::HashSet::new();
    let mut installed = std::collections::HashMap::new();
    let mut warnings = Vec::new();
    coursecraft_publish::visit_missing_glyphs(course, media, |loc, ch| {
        if !*installed
            .entry(ch)
            .or_insert_with(|| provider.is_some_and(|p| p.covers_char(ch, None)))
            && seen.insert((loc.slide.clone(), loc.object.clone(), ch))
        {
            warnings.push(coursecraft_render::UndrawableChar {
                slide: loc.slide.clone(),
                object: loc.object.clone(),
                ch,
            });
        }
    });
    warnings
}

fn glyph_issues(glyph_warnings: &[coursecraft_render::UndrawableChar]) -> Vec<Issue> {
    glyph_warnings
        .iter()
        .map(|u| {
            let place = match (&u.slide, &u.object) {
                (Some(s), Some(o)) => format!("/slides/{s}/objects/{o}"),
                (Some(s), None) => format!("/slides/{s}"),
                (None, Some(o)) if o.starts_with("strings/") => format!("/{o}"),
                _ => "/title".to_owned(),
            };
            issue(
                Severity::Warning,
                place,
                format!(
                    "no bundled font can draw U+{:04X} ({}); it shows as an empty box unless the font is embedded",
                    u.ch as u32, u.ch
                ),
            )
        })
        .collect()
}

#[cfg(test)]
fn write_glyph_warnings(
    glyph_warnings: &[coursecraft_render::UndrawableChar],
    out: &mut impl std::io::Write,
) -> usize {
    let issues = glyph_issues(glyph_warnings);
    for i in &issues {
        let _ = writeln!(out, "warning: {} — {}", i.path, i.message);
    }
    issues.len()
}

fn issue(severity: Severity, path: impl Into<String>, message: impl Into<String>) -> Issue {
    Issue {
        severity,
        path: path.into(),
        message: message.into(),
        font: None,
        objects: Vec::new(),
    }
}

/// Print `issues` one per line with a count; fails when one is an error.
fn print_issues(issues: &[Issue], out: &mut impl std::io::Write) -> ExitCode {
    for i in issues {
        let tag = match i.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        };
        let _ = writeln!(out, "{tag}: {} — {}", i.path, i.message);
    }
    let count = |severity| issues.iter().filter(|i| i.severity == severity).count();
    let errors = count(Severity::Error);
    let _ = writeln!(
        out,
        "{errors} error(s), {} warning(s)",
        count(Severity::Warning)
    );
    exit_for(issues)
}

fn exit_for(issues: &[Issue]) -> ExitCode {
    if issues.iter().any(|i| i.severity == Severity::Error) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn run_check_package(zip: &Path, json: bool, out: &mut impl std::io::Write) -> Res<ExitCode> {
    let report = coursecraft_control::check_package_file(zip);
    if json {
        let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
        let _ = writeln!(out, "{text}");
    } else {
        let _ = write!(out, "{}", report.to_text());
    }
    Ok(if report.ready {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn run_validate(course: &Path, out: &mut impl std::io::Write) -> Res<ExitCode> {
    Ok(print_issues(&validate_issues(course)?, out))
}

fn run_validate_json(course: &Path, out: &mut impl std::io::Write) -> Res<ExitCode> {
    let issues = validate_issues(course)?;
    let count = |severity| issues.iter().filter(|i| i.severity == severity).count();
    let report = serde_json::json!({
        "issues": issues,
        "errors": count(Severity::Error),
        "warnings": count(Severity::Warning),
    });
    let _ = writeln!(out, "{report}");
    Ok(exit_for(&issues))
}

/// The problems of a theme pack.
fn theme_pack_issues(path: &Path) -> Res<Vec<Issue>> {
    let limit = coursecraft_format::PACK_LIMITS.max_total_bytes;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| {
            std::io::Read::read_to_end(
                &mut std::io::Read::take(file, limit.saturating_add(1)),
                &mut bytes,
            )
        })
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() as u64 > limit {
        return Err(format!("{}: the theme pack is too big", path.display()));
    }
    let pack = coursecraft_format::read_theme_pack(&bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(coursecraft_format::check_theme_pack(&pack))
}

fn validate_issues(course: &Path) -> Res<Vec<Issue>> {
    if coursecraft_format::is_theme_pack_path(course) {
        return theme_pack_issues(course);
    }
    let course_path = course_file(course);
    let (c, archive_media): (Course, Option<MediaMap>) = if is_ccraft_path(&course_path) {
        match open_ccraft_file(&course_path) {
            Ok(project) => {
                let map = project
                    .media
                    .into_iter()
                    .map(|(name, bytes)| (name, std::sync::Arc::from(bytes)))
                    .collect();
                (project.course, Some(map))
            }
            Err(err) => {
                if let Some(hint) = explain_non_course_file(course) {
                    return Err(hint.to_string());
                }
                return Err(err);
            }
        }
    } else {
        match load(&course_path) {
            Ok(c) => (c, None),
            Err(err) => {
                if let Some(hint) = explain_non_course_file(course) {
                    return Err(hint.to_string());
                }
                return Err(err);
            }
        }
    };
    let mut issues = c.validate();
    let course_dir = course_path.parent().unwrap_or_else(|| Path::new("."));
    let course_dir = if course_dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        course_dir
    };
    // Against the real file lengths: removing the whole clip, or leaving
    // less than the minimum, is an error; a cut wholly past the end
    // warns that it removes nothing. The note itself is a fact to print.
    let lengths = file_lengths(&c, &disk_media_bytes(archive_media.as_ref(), course_dir));
    let summaries = coursecraft_engine::course_report::media_cut_summaries(&c, &lengths);
    for summary in &summaries {
        if let Some(error) = &summary.error {
            issues.push(issue(Severity::Error, &summary.path, error));
        }
        if let Some(warning) = &summary.warning {
            issues.push(issue(Severity::Warning, &summary.path, warning));
        }
        issues.push(issue(Severity::Note, &summary.path, summary.line()));
    }
    // The same shared media publish scans (M106 s6), so validate names
    // the same fallback font and reason publish would embed.
    let scan_media = collect_font_scan_media(&c, archive_media.as_ref(), course_dir);
    let provider = needs_system_font_scan_with_media(&c, &scan_media)
        .then(coursecraft_render::IndexFontProvider::desktop);
    // Characters the glyph warnings below already report (with their
    // place in the course) are not repeated as `/fonts` warnings.
    let located = located_glyph_warnings(
        &c,
        &scan_media,
        provider.map(|p| p as &dyn coursecraft_render::SystemFontProvider),
    );
    let glyph_chars: std::collections::HashSet<char> = located.iter().map(|u| u.ch).collect();
    let font_warnings: Vec<String> = if let Some(index) = provider {
        let font_index = &index.0;
        let auto = coursecraft_publish::auto_embed_fonts_with_media(
            &c,
            &scan_media,
            Some(&CliFontProvider(font_index)),
        );
        auto.warning_details
            .iter()
            .filter_map(|warning| match warning {
                coursecraft_publish::FontWarning::Licences => None,
                coursecraft_publish::FontWarning::Uncovered { ch, .. }
                    if glyph_chars.contains(ch) =>
                {
                    None
                }
                other => Some(other.to_string()),
            })
            .collect()
    } else {
        Vec::new()
    };
    issues.extend(
        font_warnings
            .into_iter()
            .map(|w| issue(Severity::Warning, "/fonts", w)),
    );
    issues.extend(glyph_issues(&located));
    let provider = provider.map(|p| p as &dyn coursecraft_render::SystemFontProvider);
    let more = languages::issues(&c, &scan_media, provider, &issues);
    issues.extend(more);
    Ok(issues)
}

type TranscribeArchive = (Course, Vec<(String, Vec<u8>)>, String);

struct TranscribeArgs {
    input: Option<PathBuf>,
    list_models: bool,
    media: Option<String>,
    model: Option<String>,
    models_dir: Option<PathBuf>,
    script: Option<PathBuf>,
    out: Option<PathBuf>,
    vtt: Option<PathBuf>,
    json: bool,
    device: bench_speech::BenchDevice,
}

/// Whether `transcribe` lets the speech models try Metal: an explicit
/// `--device cpu` never does, `--device metal` asks to, and `auto` asks
/// unless the saved "Use CPU for speech models" preference says no.
pub(crate) fn transcribe_use_metal(
    device: bench_speech::BenchDevice,
    saved_force_cpu: bool,
) -> bool {
    match device {
        bench_speech::BenchDevice::Cpu => false,
        bench_speech::BenchDevice::Metal => true,
        bench_speech::BenchDevice::Auto => !saved_force_cpu,
    }
}

/// The saved "Use CPU for speech models" preference (`speech_force_cpu` in
/// the app's `prefs.json` beside the other settings), read without loading
/// the whole preferences file: a missing file or a missing or unreadable
/// field reads as off, the default.
pub(crate) fn saved_speech_force_cpu() -> bool {
    match coursecraft_control::config_location().dir {
        Some(dir) => saved_speech_force_cpu_in(&dir),
        None => false,
    }
}

fn saved_speech_force_cpu_in(config_dir: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(config_dir.join("prefs.json")) else {
        return false;
    };
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|value| {
            value
                .get("speech_force_cpu")
                .and_then(serde_json::Value::as_bool)
        })
        .unwrap_or(false)
}

fn default_transcribe_models_dir(given: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = given {
        return dir;
    }
    transcribe_models_from_config(coursecraft_control::config_location())
}

fn transcribe_models_from_config(config: coursecraft_control::ConfigLocation) -> PathBuf {
    config.dir.map_or_else(
        || PathBuf::from(".coursecraft-models"),
        |dir| dir.join("models"),
    )
}

/// The model list as JSON (with `--json`) or a plain table.
fn transcribe_list_output(models_dir: &Path, json: bool) -> Res<String> {
    use coursecraft_transcribe::registry;
    if json {
        let installed = |id: registry::ModelId| {
            registry::model_spec(id).is_some_and(|spec| {
                coursecraft_transcribe::download::is_installed(models_dir, spec)
            })
        };
        let rows: Vec<serde_json::Value> = registry::MODELS
            .iter()
            .map(|spec| {
                serde_json::json!({
                    "id": spec.id.as_str(),
                    "display_name": spec.display_name,
                    "family": spec.family.as_str(),
                    "role": spec.role.as_str(),
                    "repo": spec.repo,
                    "revision": spec.revision,
                    "licence": spec.licence,
                    "credit": spec.credit,
                    "download_bytes": spec.total_bytes(),
                    "combined_download_bytes": registry::combined_download_bytes(spec.id, &installed),
                    "installed": installed(spec.id),
                })
            })
            .collect();
        return serde_json::to_string_pretty(&rows).map_err(|e| e.to_string());
    }
    let mut out = format!(
        "{:<24} {:<40} {:>14}  {}\n",
        "model", "name", "download", "status"
    );
    for spec in registry::MODELS {
        let status = if coursecraft_transcribe::download::is_installed(models_dir, spec) {
            "installed"
        } else {
            "not downloaded"
        };
        out.push_str(&format!(
            "{:<24} {:<40} {:>14}  {}\n",
            spec.id.as_str(),
            spec.display_name,
            spec.total_bytes(),
            status
        ));
    }
    Ok(out)
}

fn transcribe_vtt(transcript: &coursecraft_course::Transcript) -> Res<String> {
    let groups = coursecraft_course::words_to_webvtt_cues(&transcript.words, 84, 6000);
    // The 84-character grouping target is not a hard limit: a single valid
    // word may be up to 128 characters. Split text that runs over the
    // target into consecutive cues instead of refusing the whole transcript.
    let groups = split_long_cue_groups(groups, 84);
    let cues = coursecraft_media::transcript_cues(groups, 84, 6000)?;
    Ok(coursecraft_media::to_webvtt(&cues))
}

/// Divide oversized words into bounded pieces with equal shares of the time.
fn split_long_cue_groups(
    groups: Vec<(u64, u64, String)>,
    max_chars: usize,
) -> Vec<(u64, u64, String)> {
    let mut adjusted = Vec::with_capacity(groups.len());
    for (start, end, text) in groups {
        let start = start.min(u64::MAX - 1);
        let end = end.max(start + 1);
        let needed = usize::try_from((end - start).div_ceil(6000)).unwrap_or(usize::MAX);
        let width = (text.chars().count() / needed).max(1);
        let pieces = split_cue_text(&text, max_chars.min(width));
        let count = pieces.len();
        for (i, piece) in pieces.into_iter().enumerate() {
            let from = share_of_span(start, end, i, count);
            let to =
                share_of_span(start, end, i + 1, count).clamp(from + 1, from.saturating_add(6000));
            adjusted.push((from, to, piece));
        }
    }
    adjusted
}

fn share_of_span(start: u64, end: u64, consumed: usize, total: usize) -> u64 {
    if total == 0 {
        return start;
    }
    let duration = u128::from(end.saturating_sub(start));
    let offset = (duration * u128::from(consumed as u64) / u128::from(total as u64)) as u64;
    start.saturating_add(offset)
}

fn split_cue_text(text: &str, max_chars: usize) -> Vec<String> {
    if max_chars == 0 || text.chars().count() <= max_chars {
        return vec![text.to_owned()];
    }
    let mut pieces = Vec::new();
    let mut rest = text;
    while rest.chars().count() > max_chars {
        let boundary = rest
            .char_indices()
            .nth(max_chars)
            .map_or(rest.len(), |(index, _)| index);
        let head = rest.get(..boundary).unwrap_or_default();
        // Prefer breaking at the last space in reach over cutting a word.
        let break_at = head
            .char_indices()
            .rfind(|(_, ch)| ch.is_whitespace())
            .map(|(index, ch)| (index, index + ch.len_utf8()));
        match break_at {
            Some((space_start, space_end)) if space_start > 0 => {
                pieces.push(rest.get(..space_start).unwrap_or_default().to_owned());
                rest = rest.get(space_end..).unwrap_or_default();
            }
            _ => {
                pieces.push(head.to_owned());
                rest = rest.get(boundary..).unwrap_or_default();
            }
        }
    }
    if !rest.is_empty() || pieces.is_empty() {
        pieces.push(rest.to_owned());
    }
    pieces
}

fn transcribe_sidecar_path(p: &Path) -> PathBuf {
    let mut name = p.as_os_str().to_os_string();
    name.push(coursecraft_course::TRANSCRIPT_SIDECAR_SUFFIX);
    PathBuf::from(name)
}

fn transcribe_is_project(p: &Path) -> bool {
    p.is_dir()
        || is_ccraft_path(p)
        || p.file_name().is_some_and(|n| n == "course.json")
        || p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ccraft-folder"))
}

fn upsert_archive_media(media_vec: &mut Vec<(String, Vec<u8>)>, key: String, bytes: Vec<u8>) {
    media_vec.retain(|(name, _)| name != &key);
    media_vec.push((key, bytes));
}

/// The implicit project output must remain inside its media directory. Refuse
/// symlinks and special files before the atomic sibling replacement.
fn write_project_transcript(course_json: &Path, src: &str, bytes: &[u8]) -> Res<()> {
    let key = coursecraft_course::transcript_sidecar_src(src)
        .ok_or_else(|| "Unsafe transcript path".to_owned())?;
    if !coursecraft_format::is_safe_relative_path(&key) {
        return Err("Unsafe transcript path".to_owned());
    }
    let mut dest = course_json
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("media");
    if !dest
        .symlink_metadata()
        .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
    {
        return Err("Unsafe media directory".to_owned());
    }
    let mut segments = key.split('/').peekable();
    while let Some(segment) = segments.next() {
        dest.push(segment);
        match dest.symlink_metadata() {
            Ok(m)
                if (segments.peek().is_some() && m.is_dir())
                    || (segments.peek().is_none() && m.is_file()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && segments.peek().is_none() => {}
            _ => return Err(format!("{}: unsafe transcript path", dest.display())),
        }
    }
    coursecraft_format::write_file_atomic(&dest, bytes)
        .map_err(|e| format!("{}: {e}", dest.display()))
}

fn store_transcript(
    args: &TranscribeArgs,
    input: &Path,
    archive: Option<TranscribeArchive>,
    folder_course_json: Option<&Path>,
    default_out: PathBuf,
    transcript: &coursecraft_course::Transcript,
) -> Res<(String, Vec<u8>)> {
    let json_bytes =
        coursecraft_course::to_transcript_json(transcript).map_err(|e| e.to_string())?;
    let wrote = if let Some((course, mut media_vec, src_key)) = archive
        && args.out.is_none()
    {
        let key = coursecraft_course::transcript_sidecar_src(&src_key)
            .ok_or_else(|| "Unsafe transcript path".to_owned())?;
        upsert_archive_media(&mut media_vec, key, json_bytes.clone());
        write_ccraft_archive(input, &course, &media_vec)?;
        format!("{src_key} (inside {})", input.display())
    } else {
        let out_path = args.out.clone().unwrap_or(default_out);
        if args.out.is_none()
            && let (Some(course_json), Some(src)) = (folder_course_json, &args.media)
        {
            write_project_transcript(course_json, src, &json_bytes)?;
        } else {
            coursecraft_format::write_file_atomic(&out_path, &json_bytes)
                .map_err(|e| format!("{}: {e}", out_path.display()))?;
        }
        out_path.display().to_string()
    };
    Ok((wrote, json_bytes))
}

fn read_transcribe_input(path: &Path, cap: u64) -> Res<Vec<u8>> {
    use std::io::Read;
    let metadata = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !metadata.is_file() || metadata.len() > cap {
        return Err(format!(
            "{}: the input is not a regular file within the size limit",
            path.display()
        ));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(cap.saturating_add(1)).read_to_end(&mut bytes))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() as u64 > cap {
        return Err(format!(
            "{}: the input exceeds the size limit",
            path.display()
        ));
    }
    Ok(bytes)
}

struct Transcription {
    input: PathBuf,
    archive: Option<TranscribeArchive>,
    folder_course_json: Option<PathBuf>,
    default_out: PathBuf,
    transcript: coursecraft_course::Transcript,
}

fn transcribe_input(args: &TranscribeArgs, models_dir: &Path) -> Res<Transcription> {
    use coursecraft_transcribe::registry;
    let Some(input) = args.input.clone() else {
        return Err("transcribe needs an input file (or --list-models)".to_owned());
    };
    let script_hint = match &args.script {
        Some(path) => {
            let script_bytes =
                read_transcribe_input(path, coursecraft_course::MAX_TRANSCRIPT_BYTES as u64)?;
            let text =
                String::from_utf8(script_bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            let text = text.trim().to_owned();
            if text.is_empty() {
                return Err("The script is empty.".to_owned());
            }
            Some(text)
        }
        None => None,
    };

    let aligner_spec = registry::model_spec(registry::ModelId::Wav2vec2Base960h);
    let chosen_transcriber = if script_hint.is_some() {
        let Some(spec) = aligner_spec else {
            return Err("Word-timing helper model is missing from the registry.".to_owned());
        };
        if !coursecraft_transcribe::download::is_installed(models_dir, spec) {
            return Err(format!(
                "The {} ({}) is not downloaded in {}. Download it in CourseCraft under Preferences, Transcription, then try again.",
                spec.display_name,
                spec.id.as_str(),
                models_dir.display()
            ));
        }
        None
    } else {
        let slug = args
            .model
            .clone()
            .unwrap_or_else(|| "whisper-small-en".to_owned());
        let Some(id) = registry::ModelId::from_slug(&slug) else {
            let known: Vec<&str> = registry::MODELS.iter().map(|s| s.id.as_str()).collect();
            return Err(format!(
                "unknown model {slug:?}; known models: {}",
                known.join(", ")
            ));
        };
        let Some(spec) = registry::model_spec(id) else {
            return Err(format!("unknown model {slug:?}"));
        };
        if spec.role != registry::ModelRole::Transcriber {
            return Err(format!(
                "{} ({}) is a word-timing helper, not a transcription model. Pass --script <file> to align a script, or choose a transcription model.",
                spec.display_name,
                id.as_str()
            ));
        }
        if !coursecraft_transcribe::download::is_installed(models_dir, spec) {
            return Err(format!(
                "The {} model ({}) is not downloaded in {}. Download it in CourseCraft under Preferences, Transcription, then try again.",
                spec.display_name,
                id.as_str(),
                models_dir.display()
            ));
        }
        if id.is_whisper()
            && !aligner_spec.is_some_and(|helper| {
                coursecraft_transcribe::download::is_installed(models_dir, helper)
            })
        {
            return Err("Whisper needs the word-timing helper. Download it in CourseCraft under Preferences, Transcription.".to_owned());
        }
        Some((id, spec))
    };

    // Resolve the media bytes and where the transcript goes.
    let mut archive: Option<TranscribeArchive> = None;
    let mut folder_course_json = None;
    let (bytes, ext_hint, default_out): (Vec<u8>, Option<String>, PathBuf) =
        if let Some(src) = &args.media {
            if !transcribe_is_project(&input) {
                return Err(
                    "--media needs a project (.ccraft, a project folder or course.json)".to_owned(),
                );
            }
            if !coursecraft_format::is_safe_relative_path(src) {
                return Err(format!("media path {src:?} is not a safe relative path"));
            }
            let ext = Path::new(src)
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_owned);
            if is_ccraft_path(&input) {
                let project = open_ccraft_file(&input)?;
                let entry = project
                    .media
                    .iter()
                    .find(|(name, _)| name == src)
                    .ok_or_else(|| format!("{src} is not in {}", input.display()))?;
                let media_bytes = entry.1.clone();
                archive = Some((project.course, project.media, src.clone()));
                (media_bytes, ext, input.clone())
            } else {
                let root = if input.is_dir() {
                    input.clone()
                } else {
                    input
                        .parent()
                        .map_or_else(|| Path::new(".").to_path_buf(), Path::to_path_buf)
                };
                folder_course_json = Some(root.join("course.json"));
                let media_dir = root.join("media");
                let media_bytes = read_media_file(&media_dir, src).ok_or_else(|| {
                    format!("{}: media file not found", media_dir.join(src).display())
                })?;
                let out = transcribe_sidecar_path(&media_dir.join(src));
                (media_bytes, ext, out)
            }
        } else {
            if transcribe_is_project(&input) {
                return Err("--media <src> is required when transcribing a project".to_owned());
            }
            if !input.is_file() {
                return Err(format!("{}: no such file", input.display()));
            }
            let media_bytes = read_transcribe_input(&input, coursecraft_format::MAX_ENTRY_BYTES)?;
            let ext = input
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_owned);
            (media_bytes, ext, transcribe_sidecar_path(&input))
        };

    let use_metal = transcribe_use_metal(args.device, saved_speech_force_cpu());
    let (transcriber, aligner) = if let Some((id, spec)) = chosen_transcriber {
        let model_dir =
            coursecraft_transcribe::download::ModelPaths::for_spec(models_dir, spec).install;
        let transcriber = coursecraft_transcribe::load_transcriber(id, &model_dir, use_metal)
            .map_err(|e| e.to_string())?;
        let aligner = if id.is_whisper() {
            let helper = aligner_spec.ok_or_else(|| {
                "Word-timing helper model is missing from the registry.".to_owned()
            })?;
            let dir =
                coursecraft_transcribe::download::ModelPaths::for_spec(models_dir, helper).install;
            Some(coursecraft_transcribe::load_aligner(&dir, use_metal).map_err(|e| e.to_string())?)
        } else {
            None
        };
        (Some(transcriber), aligner)
    } else {
        let Some(spec) = aligner_spec else {
            return Err("Word-timing helper model is missing from the registry.".to_owned());
        };
        let dir = coursecraft_transcribe::download::ModelPaths::for_spec(models_dir, spec).install;
        let aligner =
            coursecraft_transcribe::load_aligner(&dir, use_metal).map_err(|e| e.to_string())?;
        (None, Some(aligner))
    };
    let options = coursecraft_transcribe::TranscribeOptions {
        language: Some("en".to_owned()),
        script_hint,
        chunk_secs: 30,
        // Zero: each model's measured registry overlap (step b2).
        overlap_secs: 0,
        use_metal,
    };
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let json = args.json;
    let mut progress = |done: usize, total: usize| {
        if !json && total > 0 {
            eprintln!("transcribing: {done}/{total} chunks");
        }
    };
    let transcript = coursecraft_transcribe::transcribe_audio_bytes(
        &bytes,
        ext_hint.as_deref(),
        transcriber.as_deref(),
        aligner.as_deref(),
        &options,
        &cancel,
        &mut progress,
    )
    .map_err(|e| e.to_string())?;
    Ok(Transcription {
        input,
        archive,
        folder_course_json,
        default_out,
        transcript,
    })
}

fn run_transcribe(
    args: TranscribeArgs,
    infer: impl FnOnce(&TranscribeArgs, &Path) -> Res<Transcription>,
) -> Res<ExitCode> {
    let models_dir = default_transcribe_models_dir(args.models_dir.clone());
    if args.list_models {
        print!("{}", transcribe_list_output(&models_dir, args.json)?);
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(input) = args.input.as_deref() {
        if let Some(out_path) = args.out.as_deref() {
            refuse_input_as_output(input, out_path)?;
        }
        if let Some(vtt_path) = args.vtt.as_deref() {
            refuse_input_as_output(input, vtt_path)?;
        }
    }
    let result = infer(&args, &models_dir)?;
    // Persist the transcript before attempting optional caption output.
    let (wrote, json_bytes) = store_transcript(
        &args,
        &result.input,
        result.archive,
        result.folder_course_json.as_deref(),
        result.default_out,
        &result.transcript,
    )?;
    let vtt = args
        .vtt
        .as_ref()
        .map(|_| transcribe_vtt(&result.transcript));
    let mut vtt_error: Option<String> = None;
    if let (Some(vtt_path), Some(vtt_result)) = (&args.vtt, vtt) {
        match vtt_result {
            Ok(vtt) => {
                if let Err(e) = coursecraft_format::write_file_atomic(vtt_path, vtt.as_bytes()) {
                    vtt_error = Some(format!("{}: {e}", vtt_path.display()));
                }
            }
            Err(e) => vtt_error = Some(e),
        }
    }
    if args.json {
        println!(
            "{}",
            String::from_utf8(json_bytes).map_err(|e| e.to_string())?
        );
    } else {
        println!("Wrote transcript to {wrote}");
    }
    match vtt_error {
        Some(e) => Err(e),
        None => Ok(ExitCode::SUCCESS),
    }
}

fn run(cli: Cli) -> Res<ExitCode> {
    match cli.cmd {
        Cmd::New { out, title } => {
            let course = Session::new_course(&title).course;
            if is_ccraft_path(&out) {
                write_ccraft_archive(&out, &course, &Vec::<(String, Vec<u8>)>::new())?;
            } else {
                write(&out, &course)?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::CheckPackage { zip, json } => {
            run_check_package(&zip, json, &mut std::io::stdout().lock())
        }
        Cmd::Validate { course, json } => {
            let mut out = std::io::stdout().lock();
            if json {
                run_validate_json(&course, &mut out)
            } else {
                run_validate(&course, &mut out)
            }
        }
        Cmd::Prove {
            course,
            standard,
            seeds,
            json,
        } => {
            let mut out = std::io::stdout().lock();
            run_prove(&course, standard, seeds, json, &mut out)
        }
        Cmd::Report {
            course,
            standard,
            seeds,
            no_test,
            by_slide,
            json,
            out,
        } => {
            let args = ReportArgs {
                standard,
                seeds,
                no_test,
                by_slide,
                json,
                out,
            };
            let mut stdout = std::io::stdout().lock();
            run_report(&course, &args, &mut stdout)
        }
        Cmd::A11yCheck { course, json } => run_a11y_check(course, json),
        Cmd::Diff { a, b, json } => run_diff(&a, &b, json),
        Cmd::Unpack { archive, out } => run_unpack(&archive, &out),
        Cmd::Pack { folder, out } => run_pack(&folder, &out),
        Cmd::Simulate {
            course,
            inputs,
            seed,
            strict,
        } => {
            let mut out = std::io::stdout().lock();
            let mut err = std::io::stderr().lock();
            run_simulate(&course, &inputs, seed, strict, &mut out, &mut err)
        }
        Cmd::Run {
            course,
            script,
            out,
        } => {
            // No input-as-output refusal here: `run` may write back over its
            // own course (the recipe does `-o course.json`), and it writes
            // atomically, so a hard link beside the course is not truncated.
            let loaded = load_project_any(&course)?;
            let mut s = Session::new(loaded.course);
            let steps: Vec<Step> =
                serde_json::from_str(&read(&script)?).map_err(|e| format!("script: {e}"))?;
            let mut media = loaded.media;
            let mut length_cache: FileLengths = std::collections::HashMap::new();
            for (i, step) in steps.iter().enumerate() {
                let mut params = step.params.clone();
                {
                    let bytes = |src: &str| {
                        media
                            .iter()
                            .find(|(name, _)| name == src)
                            .map(|(_, b)| std::sync::Arc::from(b.as_slice()))
                    };
                    fill_file_duration_ms(
                        &mut params,
                        &step.command,
                        &s.course,
                        &bytes,
                        &mut length_cache,
                    );
                }
                let result = themes::run_command(&mut s, &mut media, &step.command, params)
                    .map_err(|e| format!("step {i} ({}): {e}", step.command))?;
                json_line(
                    &serde_json::json!({ "step": i, "command": step.command, "result": result }),
                )?;
            }
            if is_ccraft_path(&out) {
                write_ccraft_archive(&out, &s.course, &media)?;
            } else {
                write_course_json_file(&out, &s.course, &media)?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Batch {
            script,
            courses,
            dir,
            in_place,
            out_dir,
            publish,
            publish_dir,
            player,
            replace_media,
            dry_run,
        } => batch::run_batch(&batch::BatchArgs {
            script,
            courses,
            dir,
            in_place,
            out_dir,
            publish,
            publish_dir,
            player,
            replace_media,
            dry_run,
        }),
        Cmd::Designs {
            course,
            slides,
            json,
        } => themes::run_designs(&course, &slides, json, &mut std::io::stdout().lock()),
        Cmd::SetDesign {
            course,
            slides,
            design,
            keep_leftovers,
            out,
            json,
        } => themes::run_set_design(
            &course,
            &slides,
            &design,
            keep_leftovers,
            &out,
            json,
            &mut std::io::stdout().lock(),
        ),
        Cmd::Packs { json } => themes::run_packs(json, &mut std::io::stdout().lock()),
        Cmd::ApplyPack {
            course,
            pack,
            variant,
            colors_only,
            no_templates,
            preview,
            json,
            out,
        } => themes::run_apply_pack(
            &themes::ApplyPack {
                course,
                pack,
                variant,
                colors_only,
                no_templates,
                preview,
                json,
                out,
            },
            &mut std::io::stdout().lock(),
        ),
        Cmd::SavePack {
            course,
            out,
            name,
            author,
            licence,
            json,
        } => themes::run_save_pack(
            &course,
            &out,
            &coursecraft_control::PackWords {
                name,
                author,
                licence,
                description: None,
            },
            json,
            &mut std::io::stdout().lock(),
        ),
        Cmd::ImportQuestions {
            course,
            csv,
            out,
            bank,
        } => run_import_questions(course, &csv, out, bank),
        Cmd::Comments { action } => match action {
            CommentsCmd::List {
                course,
                status,
                json,
            } => run_comments_list(course, status, json),
            CommentsCmd::Export { course, out } => run_comments_export(course, out),
        },
        Cmd::ImportFeedback { course, csvs, out } => run_import_feedback(course, csvs, out),
        Cmd::Commands => {
            for c in registry() {
                let menu = if c.menu.is_empty() { "-" } else { c.menu };
                println!(
                    "{:<20} {:<24} {:<10} {}",
                    c.id,
                    menu,
                    c.shortcut.unwrap_or("-"),
                    c.params
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Manifest { course } => {
            print!("{}", build_manifest_xml(&course)?);
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Publish {
            course,
            player,
            out,
            out_dir,
            standard,
            language,
            each_language,
        } => languages::publish(
            &languages::Publish {
                course,
                player,
                out,
                out_dir,
                standard,
            },
            language.as_deref(),
            each_language,
        ),
        Cmd::OneLanguage {
            course,
            language,
            out,
        } => languages::one_language(&course, &language, &out),
        Cmd::ImportPptx { deck, out } => run_import_pptx(deck, out),
        Cmd::ImportStory { project, out } => run_import_story(project, out),
        Cmd::ImportScorm { package, out } => run_import_scorm(package, out),
        Cmd::ExportMp4 {
            course,
            out,
            width,
            fps,
            captions,
            replace_captions,
        } => {
            let (code, report) =
                run_export_mp4(course, out, width, fps, captions, replace_captions)?;
            if let Some(report) = report {
                println!("{report}");
            }
            Ok(code)
        }
        Cmd::ExportPdf {
            course,
            out,
            layers,
            no_notes,
            no_text,
            width,
            extras,
        } => run_export_pdf(
            course,
            out,
            review_options(layers, no_notes, no_text, width, extras),
        ),
        Cmd::ExportDocx {
            course,
            out,
            layers,
            no_notes,
            no_text,
            width,
            extras,
        } => run_export_docx(
            course,
            out,
            review_options(layers, no_notes, no_text, width, extras),
        ),
        Cmd::ExportXliff {
            course,
            target_language,
            format,
            out,
        } => run_export_xliff(course, target_language, &format, out),
        Cmd::ImportXliff {
            course,
            xliff,
            language,
            out,
        } => run_import_xliff(course, xliff, language.as_deref(), out),
        Cmd::Render {
            course,
            slide,
            width,
            mode,
            layer,
            at_ms,
            out,
        } => run_render(course, slide, width, mode, layer, at_ms, out),
        Cmd::Guide => {
            print!("{}", include_str!("../../../docs/cli.md"));
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Editor {
            method,
            params,
            config_dir,
        } => run_editor(method, params, config_dir),
        Cmd::SnapshotEditor {
            course,
            theme,
            size,
            scale,
            slide,
            object,
            inspector,
            bottom,
            welcome,
            shortcuts,
            coach,
            preview,
            connect_agent,
            blank,
            window,
            language,
            list_windows,
            out,
        } => run_snapshot_editor(
            course,
            theme,
            size,
            scale,
            slide,
            object,
            inspector,
            bottom,
            welcome,
            shortcuts,
            coach,
            preview,
            connect_agent,
            blank,
            window,
            language,
            list_windows,
            out,
        ),
        Cmd::SnapshotPlayer {
            course,
            slide,
            size,
            scale,
            state,
            out,
        } => run_snapshot_player(course, slide, size, scale, state, out),
        Cmd::Player { action } => match action {
            PlayerCmd::Export { course, out } => run_player_export(course, out),
            PlayerCmd::Import { course, file, out } => run_player_import(course, file, out),
        },
        Cmd::Transcribe {
            input,
            list_models,
            media,
            model,
            models_dir,
            script,
            out,
            vtt,
            json,
            device,
        } => run_transcribe(
            TranscribeArgs {
                input,
                list_models,
                media,
                model,
                models_dir,
                script,
                out,
                vtt,
                json,
                device,
            },
            transcribe_input,
        ),
        Cmd::BenchSpeech {
            model,
            models_dir,
            samples,
            device,
            repeats,
            overlap_secs,
            json,
            reference,
            wav_out,
        } => bench_speech::run_bench_speech(&bench_speech::BenchSpeechArgs {
            model,
            models_dir,
            samples,
            device,
            repeats,
            overlap_secs,
            json,
            reference,
            wav_out,
        }),
    }
}

/// Parse `args` (the first is the program name) and run the command, on a
/// thread with a full-sized stack (see
/// [`coursecraft_control::run_on_command_stack`]).
pub fn main_with_args(args: impl IntoIterator<Item = std::ffi::OsString>) -> ExitCode {
    let args: Vec<std::ffi::OsString> = args.into_iter().collect();
    match coursecraft_control::run_on_command_stack(move || parse_and_run(args)) {
        Ok(code) => code,
        // The panic message is already on stderr.
        Err(coursecraft_control::StackRunError::Panic(_)) => ExitCode::from(101),
        Err(coursecraft_control::StackRunError::Spawn(e)) => {
            eprintln!("error: the command could not start: {e}");
            ExitCode::from(2)
        }
    }
}

fn parse_and_run(args: Vec<std::ffi::OsString>) -> ExitCode {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            let _ = e.print();
            return match e.kind() {
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion => {
                    ExitCode::SUCCESS
                }
                _ => ExitCode::from(2),
            };
        }
    };
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}
