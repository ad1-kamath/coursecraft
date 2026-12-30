//! `cargo xtask <task>`. Tasks: `layers` (enforce the crate layering), `wasm`
//! (L0–L5 and the player build for `wasm32-unknown-unknown`), `ci`
//! (fmt + clippy + test + layers + wasm), `dep-src` (copy the sources of key
//! dependencies into `target/dep-src/` for reading, e.g. by coding agents that
//! may only read inside the workspace), `build-player` (build the release web
//! player into `target/player-dist/` for the desktop editor to embed),
//! `package-example` (build the web player with trunk, publish
//! `examples/hello-course` into the mock LMS at `target/mock-lms/` and to
//! `target/hello-course.zip`; also publishes the showcase as SCORM 2004 to
//! `target/mock-lms/scorm2004/` and `target/showcase-2004.zip`), `perf` (run
//! the ignored timing tests in release and write `target/perf/report.md`),
//! `bench` (run the four M90 release benchmarks one at a time) and
//! `mock-ai` (a local OpenAI-compatible endpoint for trying AI features offline),
//! `story-schema` (census of `.story` samples), `published-schema` (census of packages
//! published from Storyline), `story-catalog` (sync or
//! `--check` the `.story` field catalog) and `story-model` (generate or `--check` the
//! typed `.story` model, or `--verify` it against a sample folder) and `story-import`
//! (snapshot the import of a sample folder, or compare it with a snapshot),
//! `story-fidelity` (compare imported slides with pictures of the published originals),
//! `story-inspect` (unpack a `.story` for study, or list what changed between two saves),
//! `lms-conformance` (play the examples against scorm-again, lrsql, Moodle and
//! ILIAS in Docker; see docs/testing/lms-conformance.md)
//! and `icons` (regenerate the bundled Material icon data, see `icons.rs`).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

mod i18n_import;
mod i18n_texts;
mod icons;
mod lms_conformance;
mod mock_ai;
mod mock_lrs;
mod story_catalog;
mod story_fidelity;
mod story_import;
mod story_inspect;
mod story_model;

use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, ExitCode};

use serde_json::Value;

/// Layer of every workspace library crate (name without `coursecraft-`).
/// A crate may only depend on crates in strictly lower layers; a standalone
/// crate may depend on no workspace crate at all.
const LAYERS: &[(&str, u8, bool)] = &[
    // (name, layer, standalone)
    ("scorm", 0, true),
    ("spell", 0, true),
    ("icons", 0, true),
    ("xapi", 0, true),
    ("codecs", 0, true),
    ("course", 1, false),
    ("strict-lms", 1, false),
    ("video", 1, true),
    ("logic", 2, false),
    ("media", 2, true),
    ("playback", 2, false),
    ("open-fonts", 2, false),
    ("render", 3, false),
    ("ai", 3, false),
    ("format", 3, false),
    ("pptx", 3, false),
    ("story", 3, false),
    ("scorm-import", 3, false),
    ("lms", 4, false),
    ("lti", 4, true),
    ("publish", 4, false),
    ("export", 4, false),
    ("engine", 5, false),
    ("ui-egui", 6, false),
    ("control", 6, false),
    ("kokoro", 6, true),
    ("transcribe", 6, false),
];

/// Binaries and tooling are exempt.
const EXEMPT: &[&str] = &[
    "coursecraft",
    "coursecraft-cli",
    "coursecraft-lti-server",
    "coursecraft-mcp",
    "coursecraft-player",
    "coursecraft-strict-lms-wasm",
    "xtask",
];

fn layer_of(pkg: &str) -> Option<(u8, bool)> {
    let short = pkg.strip_prefix("coursecraft-")?;
    LAYERS
        .iter()
        .find(|(n, ..)| *n == short)
        .map(|(_, l, s)| (*l, *s))
}

fn check_layers() -> Result<(), Vec<String>> {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .map_err(|e| vec![format!("cargo metadata: {e}")])?;
    let meta: Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| vec![format!("cargo metadata json: {e}")])?;
    let Some(packages) = meta["packages"].as_array() else {
        return Err(vec!["cargo metadata: no packages".into()]);
    };
    let mut problems = Vec::new();
    for pkg in packages {
        let name = pkg["name"].as_str().unwrap_or_default();
        if EXEMPT.contains(&name) {
            continue;
        }
        let Some((layer, standalone)) = layer_of(name) else {
            problems.push(format!(
                "{name}: not registered in xtask/src/main.rs LAYERS"
            ));
            continue;
        };
        for dep in pkg["dependencies"].as_array().into_iter().flatten() {
            let dep_name = dep["name"].as_str().unwrap_or_default();
            if dep["kind"].as_str() == Some("dev") || !dep_name.starts_with("coursecraft-") {
                continue;
            }
            if standalone {
                problems.push(format!(
                    "{name} (standalone) depends on workspace crate {dep_name}"
                ));
                continue;
            }
            match layer_of(dep_name) {
                Some((dl, _)) if dl < layer => {}
                Some((dl, _)) => problems.push(format!(
                    "{name} (L{layer}) depends on {dep_name} (L{dl}): only lower layers allowed"
                )),
                None => problems.push(format!(
                    "{name} depends on unregistered or exempt crate {dep_name}"
                )),
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

fn cargo(args: &[&str]) -> bool {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    println!("$ cargo {}", args.join(" "));
    Command::new(cargo)
        .args(args)
        .status()
        .is_ok_and(|s| s.success())
}

/// Crates that must keep building for the browser.
const WASM_CRATES: &[&str] = &[
    "coursecraft-scorm",
    "coursecraft-icons",
    "coursecraft-codecs",
    "coursecraft-strict-lms",
    "coursecraft-course",
    "coursecraft-logic",
    "coursecraft-media",
    "coursecraft-playback",
    "coursecraft-open-fonts",
    "coursecraft-render",
    "coursecraft-ai",
    "coursecraft-format",
    "coursecraft-pptx",
    "coursecraft-story",
    "coursecraft-scorm-import",
    "coursecraft-lms",
    "coursecraft-publish",
    "coursecraft-export",
    "coursecraft-engine",
    "coursecraft-ui-egui",
    "coursecraft-player",
    "coursecraft",
];

fn check_wasm() -> bool {
    let mut args = vec!["check", "--target", "wasm32-unknown-unknown"];
    for c in WASM_CRATES {
        args.extend(["-p", c]);
    }
    cargo(&args)
}

fn target_installed(target: &str) -> bool {
    let rustup = std::env::var("RUSTUP").unwrap_or_else(|_| "rustup".into());
    Command::new(&rustup)
        .args(["target", "list", "--installed"])
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).contains(target))
        .unwrap_or(false)
}

/// Lint the web player on `wasm32-unknown-unknown`, where the native
/// clippy pass cannot see its code. Skipped (with a note, not a failure)
/// when the target is not installed, so a machine without the wasm
/// toolchain can still run `ci`.
fn lint_player_wasm(skipped: &mut Vec<String>) -> bool {
    if !target_installed("wasm32-unknown-unknown") {
        println!("ci: skipping wasm32 clippy for coursecraft-player (target not installed)");
        skipped.push("wasm32 clippy for coursecraft-player (target not installed)".to_owned());
        return true;
    }
    cargo(&[
        "clippy",
        "-p",
        "coursecraft-player",
        "--target",
        "wasm32-unknown-unknown",
        "--",
        "-D",
        "warnings",
    ])
}

const WINDOWS_CLIPPY_TARGET: &str = "x86_64-pc-windows-gnu";
const LINUX_CLIPPY_TARGET: &str = "x86_64-unknown-linux-gnu";

/// Crates linted for `x86_64-pc-windows-gnu`: every workspace crate that can
/// be checked for that target from a Mac or Linux without a Windows C
/// toolchain. Probed crate by crate before this list was written; crates
/// whose Windows-only code the native pass on a Mac or Linux runner cannot
/// see (the desktop app, the CLI, the MCP server, playback, transcription)
/// are all here.
const WINDOWS_CLIPPY_CRATES: &[&str] = &[
    "coursecraft-scorm",
    "coursecraft-spell",
    "coursecraft-icons",
    "coursecraft-xapi",
    "coursecraft-codecs",
    "coursecraft-course",
    "coursecraft-strict-lms",
    "coursecraft-video",
    "coursecraft-logic",
    "coursecraft-media",
    "coursecraft-playback",
    "coursecraft-open-fonts",
    "coursecraft-render",
    "coursecraft-ai",
    "coursecraft-format",
    "coursecraft-pptx",
    "coursecraft-story",
    "coursecraft-scorm-import",
    "coursecraft-lms",
    "coursecraft-lti",
    "coursecraft-publish",
    "coursecraft-export",
    "coursecraft-engine",
    "coursecraft-ui-egui",
    "coursecraft-control",
    "coursecraft-kokoro",
    "coursecraft-transcribe",
    "coursecraft-cli",
    "coursecraft-mcp",
    "coursecraft",
    "coursecraft-lti-server",
    "xtask",
];

/// Workspace crates left out of the Windows pass, with the reason. Read by
/// the tests (which hold the two lists to the full workspace) rather than at
/// runtime, so it is kept as documentation next to the linted list.
#[allow(dead_code)]
const WINDOWS_CLIPPY_EXCLUDED: &[(&str, &str)] = &[
    (
        "coursecraft-player",
        "web player, only built for wasm32 (linted above)",
    ),
    (
        "coursecraft-strict-lms-wasm",
        "wasm-bindgen bundle, only built for wasm32",
    ),
];

/// Crates linted for `x86_64-unknown-linux-gnu` from a non-Linux machine:
/// the crates that check without Linux system libraries or a Linux C
/// compiler. Probed crate by crate before this list was written.
const LINUX_CLIPPY_CRATES: &[&str] = &[
    "coursecraft-scorm",
    "coursecraft-spell",
    "coursecraft-icons",
    "coursecraft-xapi",
    "coursecraft-codecs",
    "coursecraft-course",
    "coursecraft-strict-lms",
    "coursecraft-video",
    "coursecraft-logic",
    "coursecraft-media",
    "coursecraft-open-fonts",
    "coursecraft-ai",
    "coursecraft-format",
    "coursecraft-pptx",
    "coursecraft-story",
    "coursecraft-scorm-import",
    "coursecraft-lms",
    "coursecraft-publish",
    "coursecraft-engine",
    "coursecraft-kokoro",
];

/// Workspace crates left out of the Linux pass, with the reason. Read by the
/// tests rather than at runtime, like `WINDOWS_CLIPPY_EXCLUDED`.
#[allow(dead_code)]
const LINUX_CLIPPY_EXCLUDED: &[(&str, &str)] = &[
    (
        "coursecraft-playback",
        "needs the Linux ALSA library (cpal, via pkg-config)",
    ),
    (
        "coursecraft-render",
        "needs the Linux ALSA library (cpal, via pkg-config)",
    ),
    (
        "coursecraft-export",
        "needs the Linux ALSA library (cpal, via pkg-config)",
    ),
    (
        "coursecraft-ui-egui",
        "needs the Linux ALSA library (cpal, via pkg-config)",
    ),
    (
        "coursecraft-control",
        "needs the Linux ALSA library (cpal, via pkg-config)",
    ),
    (
        "coursecraft-cli",
        "needs the Linux ALSA library (cpal, via pkg-config)",
    ),
    (
        "coursecraft-mcp",
        "needs the Linux ALSA library (cpal, via pkg-config)",
    ),
    (
        "coursecraft",
        "needs a Linux C compiler and the Linux ALSA library",
    ),
    ("coursecraft-lti", "needs a Linux C compiler (ring)"),
    ("coursecraft-lti-server", "needs a Linux C compiler (ring)"),
    (
        "coursecraft-transcribe",
        "needs a Linux C compiler (whisper)",
    ),
    ("xtask", "needs a Linux C compiler (ring)"),
    (
        "coursecraft-player",
        "web player, only built for wasm32 (linted above)",
    ),
    (
        "coursecraft-strict-lms-wasm",
        "wasm-bindgen bundle, only built for wasm32",
    ),
];

/// Whether the host running `ci` is already that platform, so the native
/// pass above has seen the same `cfg` code and a second pass would only
/// repeat it.
fn host_is_platform(target: &str) -> bool {
    match target {
        WINDOWS_CLIPPY_TARGET => cfg!(target_os = "windows"),
        LINUX_CLIPPY_TARGET => cfg!(all(target_os = "linux", target_arch = "x86_64")),
        _ => false,
    }
}

/// Lint `crates` for `target` with `-D warnings`. Skipped (with one plain
/// line, not a failure) when the target is not installed or the host is
/// already that platform; the skip is recorded for the summary at the end
/// of `ci`, so a green run never hides what was not checked.
fn lint_cross(target: &str, crates: &[&str], skipped: &mut Vec<String>) -> bool {
    if host_is_platform(target) {
        println!(
            "ci: skipping {target} clippy (already covered by the native pass on this platform)"
        );
        skipped.push(format!(
            "{target} clippy (already covered by the native pass on this platform)"
        ));
        return true;
    }
    if !target_installed(target) {
        println!("ci: skipping {target} clippy (target not installed)");
        skipped.push(format!("{target} clippy (target not installed)"));
        return true;
    }
    let mut args = vec!["clippy"];
    for c in crates {
        args.extend(["-p", c]);
    }
    args.extend(["--target", target, "--", "-D", "warnings"]);
    cargo(&args)
}

fn format_skipped_platform_passes(skipped: &[String]) -> String {
    if skipped.is_empty() {
        "ci: platform passes skipped: none".to_owned()
    } else {
        format!("ci: platform passes skipped: {}", skipped.join(", "))
    }
}

fn print_skipped_platform_passes(skipped: &[String]) {
    println!("{}", format_skipped_platform_passes(skipped));
}

/// Dependencies copied whole by `dep-src`.
const DEP_SRC_CRATES: &[&str] = &[
    "image",
    "rodio",
    "cpal",
    "egui",
    "epaint",
    "eframe",
    "emath",
    "ecolor",
    "egui-wgpu",
    "egui-winit",
    "zip",
    "quick-xml",
    "js-sys",
    "wasm-bindgen",
    "wasm-bindgen-futures",
    "ehttp",
    "rfd",
    "craft-media",
    "craft-video",
    "craft-audio",
    "skrifa",
    "read-fonts",
    "resvg",
    "usvg",
    "tiny-skia",
    "velato",
    "kurbo",
    "peniko",
];

/// Single `web-sys` binding files copied by `dep-src` (the crate is huge).
const DEP_SRC_WEB_SYS: &[&str] = &[
    "gen_Window.rs",
    "gen_Document.rs",
    "gen_Performance.rs",
    "gen_EventTarget.rs",
    "gen_PageTransitionEvent.rs",
    "gen_console.rs",
    "gen_Location.rs",
    "gen_Element.rs",
    "gen_HtmlElement.rs",
    "gen_HtmlInputElement.rs",
    "gen_HtmlSelectElement.rs",
    "gen_HtmlOptionElement.rs",
    "gen_HtmlButtonElement.rs",
    "gen_HtmlImageElement.rs",
    "gen_Node.rs",
    "gen_Event.rs",
    "gen_FocusEvent.rs",
    "gen_KeyboardEvent.rs",
    "gen_CssStyleDeclaration.rs",
];

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn dep_src() -> Result<(), String> {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--format-version", "1"])
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    let meta: Value =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("cargo metadata json: {e}"))?;
    let target_dir = meta["target_directory"]
        .as_str()
        .ok_or("cargo metadata: no target_directory")?;
    let dest = Path::new(target_dir).join("dep-src");
    for pkg in meta["packages"].as_array().into_iter().flatten() {
        let (Some(name), Some(version), Some(manifest)) = (
            pkg["name"].as_str(),
            pkg["version"].as_str(),
            pkg["manifest_path"].as_str(),
        ) else {
            continue;
        };
        let Some(root) = Path::new(manifest).parent() else {
            continue;
        };
        let to = dest.join(format!("{name}-{version}"));
        if DEP_SRC_CRATES.contains(&name) {
            copy_dir(root, &to).map_err(|e| format!("{name}: {e}"))?;
            println!("dep-src: {name}-{version}");
        } else if name == "web-sys" {
            let features = to.join("src/features");
            std::fs::create_dir_all(&features).map_err(|e| format!("web-sys: {e}"))?;
            for file in DEP_SRC_WEB_SYS {
                std::fs::copy(root.join("src/features").join(file), features.join(file))
                    .map_err(|e| format!("web-sys {file}: {e}"))?;
            }
            println!("dep-src: {name}-{version} (selected bindings)");
        }
    }
    Ok(())
}

/// Publish one course for one standard into `out_dir`, optionally zipping it.
fn publish_course(
    dist: &Path,
    course: &str,
    standard: &str,
    out_dir: &Path,
    zip: Option<&Path>,
) -> Result<(), String> {
    if out_dir.exists() {
        std::fs::remove_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    }
    std::fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let dist_arg = dist.to_string_lossy().into_owned();
    let out_arg = out_dir.to_string_lossy().into_owned();
    let mut args: Vec<String> = vec![
        "run".into(),
        "-q".into(),
        "-p".into(),
        "coursecraft-cli".into(),
        "--".into(),
        "publish".into(),
        "--standard".into(),
        standard.into(),
        course.into(),
        "--player".into(),
        dist_arg,
        "--out-dir".into(),
        out_arg,
    ];
    if let Some(zip) = zip {
        args.push("-o".into());
        args.push(zip.to_string_lossy().into_owned());
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    if !cargo(&refs) {
        return Err(format!(
            "coursecraft-cli publish failed for {course} ({standard})"
        ));
    }
    Ok(())
}

/// Publish one course into `<mock_dir>/package`, write `zip_rel`, and copy the mock LMS page.
fn publish_mock_lms_course(
    root: &Path,
    dist: &Path,
    course: &str,
    standard: &str,
    mock_dir: &Path,
    zip_rel: &str,
    label: &str,
) -> Result<(), String> {
    std::fs::create_dir_all(mock_dir).map_err(|e| format!("{}: {e}", mock_dir.display()))?;
    let package = mock_dir.join("package");
    let zip = root.join(zip_rel);
    publish_course(dist, course, standard, &package, Some(&zip))?;
    std::fs::copy(
        root.join("xtask/mock-lms/index.html"),
        mock_dir.join("index.html"),
    )
    .map_err(|e| format!("{label}: {e}"))?;
    Ok(())
}

/// Delete the demo `course.json` copied by `index.html` for local `trunk serve`
/// so it is not embedded in desktop builds or published zips.
fn remove_bundled_demo_course(dist: &Path) -> Result<(), String> {
    let demo_course = dist.join("course.json");
    match std::fs::remove_file(&demo_course) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("{}: {err}", demo_course.display())),
    }
}

/// Canonical `wasm-opt` flags configured on `apps/coursecraft-player/index.html`
/// via `data-wasm-opt="z"` and `data-wasm-opt-params`. Trunk runs `wasm-opt`
/// before hashing the `.wasm` filename and computing its SRI digest in `index.html`.
const WASM_OPT_FLAGS: &[&str] = &[
    "-Oz",
    "--enable-bulk-memory",
    "--enable-nontrapping-float-to-int",
    "--enable-sign-ext",
    "--enable-mutable-globals",
];

#[derive(Debug, Clone, PartialEq, Eq)]
struct WasmOptReport {
    file_name: String,
    raw_before: u64,
    raw_after: u64,
    gzip_before: Option<u64>,
    gzip_after: Option<u64>,
}

fn format_byte_delta(before: u64, after: u64) -> String {
    let before_mib = before as f64 / (1024.0 * 1024.0);
    let after_mib = after as f64 / (1024.0 * 1024.0);
    let delta = i128::from(after) - i128::from(before);
    let pct = if before == 0 {
        0.0
    } else {
        (delta as f64 / before as f64) * 100.0
    };
    format!(
        "{before} B ({before_mib:.2} MiB) -> {after} B ({after_mib:.2} MiB) ({delta:+} B, {pct:+.1}%)"
    )
}

fn format_wasm_opt_report(report: &WasmOptReport) -> String {
    let raw = format_byte_delta(report.raw_before, report.raw_after);
    let gzip = match (report.gzip_before, report.gzip_after) {
        (Some(before), Some(after)) => format_byte_delta(before, after),
        _ => "n/a".to_owned(),
    };
    format!("wasm-opt {}: raw {raw}; gzip {gzip}", report.file_name)
}

fn format_wasm_size_line(name: &str, raw_bytes: u64, gzip_bytes: Option<u64>) -> String {
    let raw_mib = raw_bytes as f64 / (1024.0 * 1024.0);
    let gzip_part = match gzip_bytes {
        Some(bytes) => format!("{bytes} B ({:.2} MiB)", bytes as f64 / (1024.0 * 1024.0)),
        None => "n/a".to_owned(),
    };
    format!("{name}: raw {raw_bytes} B ({raw_mib:.2} MiB); gzip {gzip_part}")
}

/// Verify `apps/coursecraft-player/index.html` lets Trunk run `wasm-opt -Oz` with
/// every `--enable-*` flag in `WASM_OPT_FLAGS` (preserving Trunk's SRI digest).
fn verify_player_index_wasm_opt(index_html: &str) -> Result<(), String> {
    let link = index_html
        .split("<link")
        .skip(1)
        .filter_map(|part| part.split_once('>').map(|(attrs, _)| attrs))
        .find(|attrs| attrs.contains("data-trunk") && attrs.contains("rel=\"rust\""))
        .ok_or("apps/coursecraft-player/index.html is missing the Trunk rust <link>")?;
    if link.contains("data-wasm-opt=\"0\"") {
        return Err(
            "apps/coursecraft-player/index.html disables wasm-opt (data-wasm-opt=\"0\")".into(),
        );
    }
    if !link.contains("data-wasm-opt=\"z\"") {
        return Err(
            "apps/coursecraft-player/index.html must set data-wasm-opt=\"z\" on the Trunk rust <link>"
                .into(),
        );
    }
    let params_prefix = "data-wasm-opt-params=\"";
    let after_prefix = link
        .split_once(params_prefix)
        .map(|(_, rest)| rest)
        .ok_or("apps/coursecraft-player/index.html is missing data-wasm-opt-params")?;
    let params = after_prefix
        .split_once('"')
        .map(|(value, _)| value)
        .ok_or("apps/coursecraft-player/index.html has unterminated data-wasm-opt-params")?;
    let tokens: Vec<&str> = params.split_whitespace().collect();
    for flag in WASM_OPT_FLAGS
        .iter()
        .copied()
        .filter(|f| f.starts_with("--"))
    {
        if !tokens.contains(&flag) {
            return Err(format!(
                "apps/coursecraft-player/index.html data-wasm-opt-params is missing {flag}"
            ));
        }
    }
    Ok(())
}

/// Build the release web player into `target/player-dist` for the desktop editor to embed.
fn build_player() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("xtask has no parent directory")?;
    let player_dir = root.join("apps/coursecraft-player");
    let index_path = player_dir.join("index.html");
    let index_html = std::fs::read_to_string(&index_path)
        .map_err(|e| format!("{}: {e}", index_path.display()))?;
    verify_player_index_wasm_opt(&index_html)?;

    let dist = root.join("target/player-dist");
    if dist.exists() {
        std::fs::remove_dir_all(&dist).map_err(|e| format!("{}: {e}", dist.display()))?;
    }
    println!("$ trunk build --release --dist {}", dist.display());
    let built = Command::new("trunk")
        .args(["build", "--release", "--dist"])
        .arg(&dist)
        .current_dir(&player_dir)
        .status()
        .map_err(|e| format!("trunk: {e} (install with `cargo install trunk`)"))?;
    if !built.success() {
        return Err("trunk build failed".into());
    }
    remove_bundled_demo_course(&dist)?;
    if let Some((file_name, raw_after, gzip_after)) = measure_wasm_size(&dist) {
        // What this same build handed to wasm-opt.
        let before =
            measure_wasm_file(&root.join("target/wasm-bindgen/release/coursecraft-player_bg.wasm"));
        if let Some((raw_before, gzip_before)) = before {
            let report = WasmOptReport {
                file_name,
                raw_before,
                raw_after,
                gzip_before,
                gzip_after,
            };
            println!("build-player: {}", format_wasm_opt_report(&report));
        } else {
            println!(
                "build-player: {}",
                format_wasm_size_line(&file_name, raw_after, gzip_after)
            );
        }
    }
    println!("build-player: player written to {}", dist.display());
    Ok(())
}

/// Build `xtask/strict-lms-wasm` into `target/mock-lms/strict-lms-wasm/` using `wasm-bindgen`.
fn build_strict_lms_wasm(root: &Path, mock: &Path) -> Result<(), String> {
    if !cargo(&[
        "build",
        "--release",
        "-p",
        "coursecraft-strict-lms-wasm",
        "--target",
        "wasm32-unknown-unknown",
    ]) {
        return Err("cargo build failed for coursecraft-strict-lms-wasm".into());
    }
    // Cargo writes to CARGO_TARGET_DIR when it is set, not to `<root>/target`.
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("target"));
    let wasm_in =
        target_dir.join("wasm32-unknown-unknown/release/coursecraft_strict_lms_wasm.wasm");
    let out_dir = mock.join("strict-lms-wasm");
    if out_dir.exists() {
        std::fs::remove_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    }
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let out_arg = out_dir.to_string_lossy().into_owned();
    let wasm_arg = wasm_in.to_string_lossy().into_owned();
    println!("$ wasm-bindgen --target web --no-typescript --out-dir {out_arg} {wasm_arg}");
    let bound = Command::new("wasm-bindgen")
        .args([
            "--target",
            "web",
            "--no-typescript",
            "--out-dir",
            &out_arg,
            &wasm_arg,
        ])
        .status()
        .map_err(|e| format!("wasm-bindgen: {e}"))?;
    if !bound.success() {
        return Err("wasm-bindgen failed for coursecraft-strict-lms-wasm".into());
    }
    Ok(())
}

/// Build the release web player, publish hello-course and showcase into the mock LMS.
fn package_example() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("xtask has no parent directory")?;
    let player_dir = root.join("apps/coursecraft-player");
    println!("$ trunk build --release (in apps/coursecraft-player)");
    let built = Command::new("trunk")
        .args(["build", "--release"])
        .current_dir(&player_dir)
        .status()
        .map_err(|e| format!("trunk: {e} (install with `cargo install trunk`)"))?;
    if !built.success() {
        return Err("trunk build failed".into());
    }
    let mock = root.join("target/mock-lms");
    std::fs::create_dir_all(&mock).map_err(|e| format!("{}: {e}", mock.display()))?;
    build_strict_lms_wasm(root, &mock)?;
    let dist = player_dir.join("dist");
    publish_mock_lms_course(
        root,
        &dist,
        "examples/hello-course/course.json",
        "scorm12",
        &mock,
        "target/hello-course.zip",
        "mock LMS page",
    )?;
    publish_mock_lms_course(
        root,
        &dist,
        "examples/showcase/course.json",
        "scorm12",
        &mock.join("showcase"),
        "target/showcase.zip",
        "mock LMS showcase page",
    )?;
    publish_mock_lms_course(
        root,
        &dist,
        "examples/showcase/course.json",
        "scorm2004",
        &mock.join("scorm2004"),
        "target/showcase-2004.zip",
        "mock LMS SCORM 2004 page",
    )?;

    let mock_lrs = root.join("target/mock-lrs");
    std::fs::create_dir_all(&mock_lrs).map_err(|e| format!("{}: {e}", mock_lrs.display()))?;
    std::fs::copy(
        root.join("xtask/mock-lrs/index.html"),
        mock_lrs.join("index.html"),
    )
    .map_err(|e| format!("mock LRS page: {e}"))?;

    for flavor in ["cmi5", "xapi"] {
        let showcase = mock_lrs.join(flavor).join("showcase");
        let zip = root.join(format!("target/showcase-{flavor}.zip"));
        publish_course(
            &dist,
            "examples/showcase/course.json",
            flavor,
            &showcase,
            Some(&zip),
        )?;
        let hello = mock_lrs.join(flavor).join("hello");
        publish_course(
            &dist,
            "examples/hello-course/course.json",
            flavor,
            &hello,
            None,
        )?;
        let reference = mock_lrs.join(flavor).join("reference");
        let reference_zip = root.join(format!("target/reference-course-{flavor}.zip"));
        publish_course(
            &dist,
            "examples/reference-course/course.json",
            flavor,
            &reference,
            Some(&reference_zip),
        )?;
    }

    publish_mock_lms_course(
        root,
        &dist,
        "examples/reference-course/course.json",
        "scorm12",
        &mock.join("reference"),
        "target/reference-course.zip",
        "mock LMS reference page",
    )?;
    publish_mock_lms_course(
        root,
        &dist,
        "examples/reference-course/course.json",
        "scorm2004",
        &mock.join("reference-2004"),
        "target/reference-course-2004.zip",
        "mock LMS SCORM 2004 reference page",
    )?;

    println!(
        "package-example: open target/mock-lms/index.html, /showcase/index.html or /scorm2004/index.html over http (launch config `mock-lms`); xAPI packages are under target/mock-lrs (launch config `mock-lrs`)"
    );
    Ok(())
}

fn parse_port(args: impl Iterator<Item = String>) -> Result<u16, String> {
    parse_port_with_default(args, 8091)
}

fn parse_port_with_default(
    args: impl Iterator<Item = String>,
    default: u16,
) -> Result<u16, String> {
    let mut port = default;
    let mut args = args;
    while let Some(arg) = args.next() {
        if arg == "--port" {
            let Some(value) = args.next() else {
                return Err("--port needs a value".into());
            };
            port = value
                .parse::<u16>()
                .map_err(|_| format!("invalid port {value:?}"))?;
        } else {
            return Err(format!("unknown argument {arg:?}"));
        }
    }
    Ok(port)
}

/// Turn TSV rows from the timing suites into the markdown report. Pure so it
/// can be unit tested without a release run; the caller supplies the date, OS
/// and CPU count for the header. A zero or negative budget means "not
/// budgeted" and is never marked over.
fn results_to_markdown(tsv: &str, date: &str, os: &str, cpus: usize) -> String {
    let mut out = String::new();
    out.push_str("# CourseCraft performance report\n\n");
    let _ = writeln!(out, "Date: {date}");
    let _ = writeln!(out, "OS: {os}");
    let _ = writeln!(out, "CPUs: {cpus}");
    out.push_str("\n| Suite | Stage | Median | p95 | Budget | Status |\n");
    out.push_str("|---|---|---|---|---|---|\n");
    for line in tsv.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let mut fields = line.splitn(6, '\t');
        let (Some(suite), Some(stage), Some(median), Some(p95), Some(budget)) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            continue;
        };
        let note = fields.next().unwrap_or("");
        let median = median.parse::<f64>().unwrap_or(0.0);
        let p95 = p95.parse::<f64>().unwrap_or(0.0);
        let budget = budget.parse::<f64>().unwrap_or(0.0);
        let status = if budget > 0.0 && p95 > budget {
            "over"
        } else {
            "ok"
        };
        let stage_cell = if note.is_empty() {
            stage.to_owned()
        } else {
            format!("{stage} ({note})")
        };
        let _ = writeln!(
            out,
            "| {suite} | {stage_cell} | {median:.1} ms | {p95:.1} ms | {budget} ms | {status} |"
        );
    }
    out
}

/// The four M90 release benchmark suites (`crate`, `test_name`).
const M90_BENCH_SUITES: &[(&str, &str)] = &[
    ("coursecraft-export", "m90_t1_bench_mp4_export_video_slide"),
    (
        "coursecraft-control",
        "m90_t1_bench_large_project_open_save",
    ),
    ("coursecraft-logic", "m90_t1_bench_intersection_50_objects"),
    ("coursecraft-ui-egui", "m90_t1_bench_200_slide_edit_latency"),
];

/// Run the four M90 release benchmarks one at a time.
fn bench() -> Result<(), String> {
    for &(pkg, test) in M90_BENCH_SUITES {
        let ok = cargo(&[
            "test",
            "--release",
            "-p",
            pkg,
            test,
            "--",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ]);
        if !ok {
            return Err(format!("benchmark {pkg}::{test} failed"));
        }
    }
    Ok(())
}

/// Run every ignored timing test in release, then summarise their TSV rows.
/// Exits non-zero only when a test fails, never because a stage is over budget.
fn perf() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("xtask has no parent directory")?;
    let dir = root.join("target/perf");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tsv = dir.join("results.tsv");
    let report = dir.join("report.md");
    let _ = std::fs::remove_file(&tsv);

    let ran_ui = cargo(&[
        "test",
        "--release",
        "-p",
        "coursecraft-ui-egui",
        "perf_tests",
        "--",
        "--ignored",
        "--nocapture",
        "--test-threads=1",
    ]);
    let ran_cli = cargo(&[
        "test",
        "--release",
        "-p",
        "coursecraft-cli",
        "--test",
        "big_course",
        "--",
        "--ignored",
        "--nocapture",
        "--test-threads=1",
    ]);
    if !ran_ui || !ran_cli {
        return Err("a timing test failed".into());
    }

    let raw = std::fs::read_to_string(&tsv).map_err(|e| {
        format!(
            "{}: {e} (did the timing tests write any results?)",
            tsv.display()
        )
    })?;
    let date = std::process::Command::new("date")
        .args(["-u", "+%Y-%m-%d"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".into());
    let os = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    let cpus = std::thread::available_parallelism().map_or(0, |n| n.get());
    let mut markdown = results_to_markdown(&raw, &date, &os, cpus);
    markdown.push_str(&format_wasm_size_section(&root.join("target/player-dist")));
    std::fs::write(&report, markdown).map_err(|e| format!("{}: {e}", report.display()))?;
    println!("perf: report written to {}", report.display());
    Ok(())
}

fn find_player_wasm(dist: &Path) -> Option<std::path::PathBuf> {
    let entries = std::fs::read_dir(dist).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with("_bg.wasm"))
        {
            return Some(path);
        }
    }
    None
}

fn measure_wasm_file(path: &Path) -> Option<(u64, Option<u64>)> {
    let raw_bytes = std::fs::metadata(path).ok()?.len();
    let gzip_bytes = Command::new("gzip")
        .arg("-c")
        .arg(path)
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| out.stdout.len() as u64);
    Some((raw_bytes, gzip_bytes))
}

fn measure_wasm_size(dist: &Path) -> Option<(String, u64, Option<u64>)> {
    let path = find_player_wasm(dist)?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    let (raw_bytes, gzip_bytes) = measure_wasm_file(&path)?;
    Some((name, raw_bytes, gzip_bytes))
}

fn format_wasm_size_section(dist: &Path) -> String {
    let mut out = String::from("\n## Web player wasm size\n\n");
    let Some((name, raw_bytes, gzip_bytes)) = measure_wasm_size(dist) else {
        out.push_str("Not built (run `cargo xtask build-player`).\n");
        return out;
    };
    let raw_mib = raw_bytes as f64 / (1024.0 * 1024.0);
    let gzip_cell = match gzip_bytes {
        Some(bytes) => format!("{bytes} B ({:.2} MiB)", bytes as f64 / (1024.0 * 1024.0)),
        None => "n/a".to_owned(),
    };
    let _ = writeln!(out, "- File: `{name}`");
    let _ = writeln!(out, "- Raw: {raw_bytes} B ({raw_mib:.2} MiB)");
    let _ = writeln!(out, "- Gzip: {gzip_cell}");
    out
}

/// Every `.story` file under `folder`, sorted.
fn story_files(folder: std::path::PathBuf) -> Result<Vec<std::path::PathBuf>, String> {
    let mut files = Vec::new();
    let mut pending = vec![folder];
    while let Some(dir) = pending.pop() {
        let entries = std::fs::read_dir(&dir).map_err(|e| format!("cannot read folder: {e}"))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("story"))
            {
                files.push(path);
            }
        }
    }
    files.sort();
    if files.is_empty() {
        return Err("no .story files in the folder".into());
    }
    Ok(files)
}

/// `cargo xtask story-schema <folder> [-o <dir>] [--min-files <n>]`: census every
/// `.story` under a local sample folder and write `census.md` and `census.json`
/// (default `docs/formats/story/schema/`). Sample names are never printed or written.
fn story_schema(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let mut folder: Option<std::path::PathBuf> = None;
    let mut out = std::path::PathBuf::from("docs/formats/story/schema");
    let mut min_files: u32 = 1;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-o" | "--out" => out = args.next().ok_or("-o needs a folder")?.into(),
            "--min-files" => {
                min_files = args
                    .next()
                    .and_then(|n| n.parse().ok())
                    .filter(|n| *n >= 1)
                    .ok_or("--min-files needs a number of at least 1")?;
            }
            _ if folder.is_none() => folder = Some(arg.into()),
            other => return Err(format!("unexpected argument {other}")),
        }
    }
    let folder =
        folder.ok_or("usage: cargo xtask story-schema <folder> [-o <dir>] [--min-files <n>]")?;
    let files = story_files(folder)?;
    let mut census = coursecraft_story::census::Census::new();
    for (i, path) in files.iter().enumerate() {
        match std::fs::read(path) {
            Ok(bytes) => census.add_story(&bytes),
            Err(e) => eprintln!("story-schema: project {} unreadable: {e}", i + 1),
        }
        println!("story-schema: {}/{} projects", i + 1, files.len());
    }
    std::fs::create_dir_all(&out).map_err(|e| format!("cannot create output folder: {e}"))?;
    let json =
        serde_json::to_string_pretty(&census.to_json(min_files)).map_err(|e| e.to_string())?;
    std::fs::write(out.join("census.json"), json + "\n").map_err(|e| e.to_string())?;
    std::fs::write(out.join("census.md"), census.to_markdown(min_files))
        .map_err(|e| e.to_string())?;
    println!(
        "story-schema: {} elements from {} projects written to {}",
        census.element_count(),
        census.files(),
        out.display()
    );
    Ok(())
}

/// Every `.zip` under `folder`, sorted.
fn zip_files(folder: std::path::PathBuf) -> Result<Vec<std::path::PathBuf>, String> {
    let mut files = Vec::new();
    let mut pending = vec![folder];
    while let Some(dir) = pending.pop() {
        let entries = std::fs::read_dir(&dir).map_err(|e| format!("cannot read folder: {e}"))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
            {
                files.push(path);
            }
        }
    }
    files.sort();
    if files.is_empty() {
        return Err("no .zip files in the folder".into());
    }
    Ok(files)
}

/// `cargo xtask published-schema <folder> [-o <dir>] [--min-files <n>]`: census every package
/// published from Storyline under a local sample folder (zips without
/// `html5/data/js/data.js` are skipped) and write `census.md` and `census.json` (default
/// `docs/formats/storyline-published/schema/`). Sample names are never printed or written.
fn published_schema(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let mut folder: Option<std::path::PathBuf> = None;
    let mut out = std::path::PathBuf::from("docs/formats/storyline-published/schema");
    let mut min_files: usize = 1;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-o" | "--out" => out = args.next().ok_or("-o needs a folder")?.into(),
            "--min-files" => {
                min_files = args
                    .next()
                    .and_then(|n| n.parse().ok())
                    .filter(|n| *n >= 1)
                    .ok_or("--min-files needs a number of at least 1")?;
            }
            _ if folder.is_none() => folder = Some(arg.into()),
            other => return Err(format!("unexpected argument {other}")),
        }
    }
    let folder = folder
        .ok_or("usage: cargo xtask published-schema <folder> [-o <dir>] [--min-files <n>]")?;
    let files = zip_files(folder)?;
    let mut census = coursecraft_scorm_import::published_census::Census::new();
    for (i, path) in files.iter().enumerate() {
        match std::fs::read(path) {
            Ok(bytes) => {
                if let Err(e) = census.add_package(&bytes) {
                    eprintln!("published-schema: zip {} not read: {e}", i + 1);
                }
            }
            Err(e) => eprintln!("published-schema: zip {} unreadable: {e}", i + 1),
        }
        println!("published-schema: {}/{} zips", i + 1, files.len());
    }
    std::fs::create_dir_all(&out).map_err(|e| format!("cannot create output folder: {e}"))?;
    std::fs::write(out.join("census.json"), census.to_json(min_files))
        .map_err(|e| e.to_string())?;
    std::fs::write(out.join("census.md"), census.to_markdown(min_files))
        .map_err(|e| e.to_string())?;
    println!(
        "published-schema: {} object kinds from {} packages ({} zips skipped) written to {}",
        census.node_count(),
        census.files(),
        census.skipped(),
        out.display()
    );
    Ok(())
}

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_default();
    let layers = || match check_layers() {
        Ok(()) => {
            println!("layers: ok");
            true
        }
        Err(problems) => {
            for p in problems {
                eprintln!("layers: {p}");
            }
            false
        }
    };
    let ok = match task.as_str() {
        "layers" => layers(),
        "wasm" => check_wasm(),
        "dep-src" => dep_src().map_err(|e| eprintln!("dep-src: {e}")).is_ok(),
        "build-player" => build_player()
            .map_err(|e| eprintln!("build-player: {e}"))
            .is_ok(),
        "package-example" => package_example()
            .map_err(|e| eprintln!("package-example: {e}"))
            .is_ok(),
        "story-schema" => story_schema(std::env::args().skip(2))
            .map_err(|e| eprintln!("story-schema: {e}"))
            .is_ok(),
        "published-schema" => published_schema(std::env::args().skip(2))
            .map_err(|e| eprintln!("published-schema: {e}"))
            .is_ok(),
        "story-import" => story_import::run(std::env::args().skip(2))
            .map_err(|e| eprintln!("story-import: {e}"))
            .is_ok(),
        "story-fidelity" => story_fidelity::run(std::env::args().skip(2))
            .map_err(|e| eprintln!("story-fidelity: {e}"))
            .is_ok(),
        "story-inspect" => story_inspect::run(std::env::args().skip(2))
            .map_err(|e| eprintln!("story-inspect: {e}"))
            .is_ok(),
        "story-model" => story_model::run(std::env::args().skip(2))
            .map_err(|e| eprintln!("story-model: {e}"))
            .is_ok(),
        "story-catalog" => story_catalog::run(std::env::args().skip(2))
            .map_err(|e| eprintln!("story-catalog: {e}"))
            .is_ok(),
        "perf" => perf().map_err(|e| eprintln!("perf: {e}")).is_ok(),
        "bench" => bench().map_err(|e| eprintln!("bench: {e}")).is_ok(),
        "lms-conformance" => lms_conformance::run(std::env::args().skip(2))
            .map_err(|e| eprintln!("lms-conformance: {e}"))
            .is_ok(),
        "mock-lrs" => match parse_port(std::env::args().skip(2)) {
            Ok(port) => mock_lrs::run(port)
                .map_err(|e| eprintln!("mock-lrs: {e}"))
                .is_ok(),
            Err(err) => {
                eprintln!("mock-lrs: {err}");
                false
            }
        },
        "mock-ai" => match parse_port_with_default(std::env::args().skip(2), 8099) {
            Ok(port) => mock_ai::run(port)
                .map_err(|e| eprintln!("mock-ai: {e}"))
                .is_ok(),
            Err(err) => {
                eprintln!("mock-ai: {err}");
                false
            }
        },
        "i18n-texts" => {
            let rest: Vec<String> = std::env::args().skip(2).collect();
            i18n_texts::run(&rest).map_err(|e| eprintln!("{e}")).is_ok()
        }
        "i18n-import" => {
            let rest: Vec<String> = std::env::args().skip(2).collect();
            i18n_import::run(&rest)
                .map_err(|e| eprintln!("{e}"))
                .is_ok()
        }
        "icons" => match std::env::args().nth(2) {
            Some(checkout) => {
                let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .parent()
                    .unwrap_or(Path::new("."));
                icons::generate(Path::new(&checkout), workspace)
                    .map(|summary| print!("{summary}"))
                    .map_err(|e| eprintln!("icons: {e}"))
                    .is_ok()
            }
            None => {
                eprintln!("usage: cargo xtask icons <material-design-icons checkout>");
                false
            }
        },
        "ci" => {
            let mut skipped: Vec<String> = Vec::new();
            let ok = cargo(&["fmt", "--all", "--check"])
                && cargo(&[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--",
                    "-D",
                    "warnings",
                ])
                && cargo(&["test", "--workspace"])
                && layers()
                && story_catalog::run(["--check".to_string()].into_iter())
                    .map_err(|e| eprintln!("story-catalog: {e}"))
                    .is_ok()
                && story_model::run(["--check".to_string()].into_iter())
                    .map_err(|e| eprintln!("story-model: {e}"))
                    .is_ok()
                && check_wasm()
                && lint_player_wasm(&mut skipped)
                && lint_cross(WINDOWS_CLIPPY_TARGET, WINDOWS_CLIPPY_CRATES, &mut skipped)
                && lint_cross(LINUX_CLIPPY_TARGET, LINUX_CLIPPY_CRATES, &mut skipped);
            print_skipped_platform_passes(&skipped);
            ok
        }
        _ => {
            eprintln!(
                "usage: cargo xtask <layers|wasm|ci|icons|dep-src|build-player|package-example|perf|bench|mock-lrs|mock-ai|story-schema|published-schema|story-catalog|story-model|story-import|story-fidelity|story-inspect>"
            );
            false
        }
    };
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod perf_tests {
    use super::results_to_markdown;

    #[test]
    fn tsv_becomes_a_report_with_over_budget_rows_marked() {
        let tsv = "editor\tidle\t12.3\t13.1\t16\t\n\
                   editor\tslow\t40.0\t55.0\t33\t\n\
                   big-course\topen\t1200.0\t1200.0\t5000\trss 130 MB\n";
        let md = results_to_markdown(tsv, "2026-11-19", "macos x86_64", 8);
        assert!(md.contains("# CourseCraft performance report"));
        assert!(md.contains("Date: 2026-11-19"));
        assert!(md.contains("OS: macos x86_64"));
        assert!(md.contains("CPUs: 8"));
        assert!(md.contains("| editor | idle | 12.3 ms | 13.1 ms | 16 ms | ok |"));
        assert!(md.contains("| editor | slow | 40.0 ms | 55.0 ms | 33 ms | over |"));
        assert!(md.contains("open (rss 130 MB)"));
    }

    #[test]
    fn a_zero_budget_is_never_over() {
        let md = results_to_markdown(
            "big-course\tgenerate\t100.0\t150.0\t0\tmedia 500 MB\n",
            "d",
            "os",
            1,
        );
        assert!(md.contains("generate (media 500 MB) | 100.0 ms | 150.0 ms | 0 ms | ok |"));
    }

    #[test]
    fn dist_cleanup_removes_course_json_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!(
            "coursecraft-xtask-dist-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        std::fs::write(dir.join("index.html"), "<html></html>").expect("write index.html");
        std::fs::write(dir.join("player.js"), "console.log(1);").expect("write player.js");
        std::fs::write(dir.join("player_bg.wasm"), b"wasm").expect("write wasm");
        std::fs::write(dir.join("course.json"), "{}").expect("write course.json");

        super::remove_bundled_demo_course(&dir).expect("cleanup succeeds");
        assert!(!dir.join("course.json").exists());
        assert!(dir.join("index.html").exists());
        assert!(dir.join("player.js").exists());
        assert!(dir.join("player_bg.wasm").exists());

        // Idempotent when course.json is already absent.
        super::remove_bundled_demo_course(&dir).expect("second cleanup succeeds");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wasm_size_section_reports_raw_and_gzip_bytes() {
        let dir = std::env::temp_dir().join(format!(
            "coursecraft-xtask-wasm-size-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let wasm_bytes = vec![0x41u8; 4096];
        std::fs::write(dir.join("coursecraft-player_bg.wasm"), &wasm_bytes).expect("write wasm");

        let section = super::format_wasm_size_section(&dir);
        assert!(section.contains("## Web player wasm size"));
        assert!(section.contains("coursecraft-player_bg.wasm"));
        assert!(section.contains("Raw: 4096 B"));
        assert!(section.contains("Gzip:"));

        let _ = std::fs::remove_dir_all(&dir);
        let missing = super::format_wasm_size_section(&dir);
        assert!(missing.contains("Not built"));
    }

    #[test]
    fn m90_t1_bench_command_lists_all_four_suites() {
        assert_eq!(super::M90_BENCH_SUITES.len(), 4);
        assert!(
            super::M90_BENCH_SUITES
                .contains(&("coursecraft-export", "m90_t1_bench_mp4_export_video_slide"))
        );
        assert!(super::M90_BENCH_SUITES.contains(&(
            "coursecraft-control",
            "m90_t1_bench_large_project_open_save"
        )));
        assert!(
            super::M90_BENCH_SUITES
                .contains(&("coursecraft-logic", "m90_t1_bench_intersection_50_objects"))
        );
        assert!(
            super::M90_BENCH_SUITES
                .contains(&("coursecraft-ui-egui", "m90_t1_bench_200_slide_edit_latency"))
        );
    }

    #[test]
    fn m90_t2_wasm_opt_flags_and_report_formatting() {
        for flag in [
            "-Oz",
            "--enable-bulk-memory",
            "--enable-nontrapping-float-to-int",
            "--enable-sign-ext",
            "--enable-mutable-globals",
        ] {
            assert!(
                super::WASM_OPT_FLAGS.contains(&flag),
                "missing wasm-opt flag: {flag}"
            );
        }

        let index_html = include_str!("../../apps/coursecraft-player/index.html");
        assert!(
            !index_html.contains("data-wasm-opt=\"0\""),
            "player index.html must not disable Trunk wasm-opt"
        );
        super::verify_player_index_wasm_opt(index_html)
            .expect("player index.html must configure Trunk wasm-opt -Oz and feature flags");
        assert!(
            super::verify_player_index_wasm_opt(
                "<link data-trunk rel=\"rust\" href=\"Cargo.toml\" data-wasm-opt=\"0\">"
            )
            .is_err()
        );
        assert!(
            super::verify_player_index_wasm_opt(
                "<link data-trunk rel=\"rust\" href=\"Cargo.toml\" data-wasm-opt=\"z\" data-wasm-opt-params=\"--enable-bulk-memory\">"
            )
            .is_err()
        );

        let shrunk = super::format_wasm_opt_report(&super::WasmOptReport {
            file_name: "player_bg.wasm".to_owned(),
            raw_before: 10 * 1024 * 1024,
            raw_after: 8 * 1024 * 1024,
            gzip_before: Some(4 * 1024 * 1024),
            gzip_after: Some(3 * 1024 * 1024),
        });
        assert!(shrunk.contains("player_bg.wasm"));
        assert!(shrunk.contains("-2097152 B"));
        assert!(shrunk.contains("-20.0%"));

        let grew = super::format_wasm_opt_report(&super::WasmOptReport {
            file_name: "grew_bg.wasm".to_owned(),
            raw_before: 100,
            raw_after: 120,
            gzip_before: None,
            gzip_after: None,
        });
        assert!(grew.contains("+20 B"));
        assert!(grew.contains("gzip n/a"));

        let zero = super::format_wasm_opt_report(&super::WasmOptReport {
            file_name: "zero_bg.wasm".to_owned(),
            raw_before: 0,
            raw_after: 0,
            gzip_before: Some(0),
            gzip_after: Some(0),
        });
        assert!(zero.contains("+0 B, +0.0%"));

        let line = super::format_wasm_size_line("player_bg.wasm", 1024 * 1024, Some(512 * 1024));
        assert!(line.contains("player_bg.wasm"));
        assert!(line.contains("1.00 MiB"));
        assert!(line.contains("0.50 MiB"));
    }

    #[test]
    fn m108_s2_windows_clippy_list_covers_the_platform_crates() {
        for name in [
            "coursecraft-cli",
            "coursecraft-mcp",
            "coursecraft-playback",
            "coursecraft-transcribe",
            "coursecraft",
        ] {
            assert!(
                super::WINDOWS_CLIPPY_CRATES.contains(&name),
                "windows pass must include {name}"
            );
        }
        for (name, reason) in super::WINDOWS_CLIPPY_EXCLUDED {
            assert!(
                !reason.is_empty(),
                "{name} needs a reason for being left out"
            );
            assert!(
                !super::WINDOWS_CLIPPY_CRATES.contains(name),
                "{name} is both linted and left out"
            );
        }
        assert_eq!(
            super::WINDOWS_CLIPPY_CRATES.len() + super::WINDOWS_CLIPPY_EXCLUDED.len(),
            34,
            "every workspace crate is either linted for Windows or left out with a reason"
        );
    }

    #[test]
    fn m108_s2_linux_clippy_list_stays_with_what_cross_checks() {
        for name in [
            "coursecraft-logic",
            "coursecraft-engine",
            "coursecraft-publish",
        ] {
            assert!(
                super::LINUX_CLIPPY_CRATES.contains(&name),
                "linux pass must include {name}"
            );
        }
        for name in [
            "coursecraft-playback",
            "coursecraft-transcribe",
            "coursecraft-lti",
            "coursecraft",
            "coursecraft-cli",
        ] {
            assert!(
                !super::LINUX_CLIPPY_CRATES.contains(&name),
                "{name} needs Linux system libraries or a C compiler; it must stay out"
            );
        }
        for (name, reason) in super::LINUX_CLIPPY_EXCLUDED {
            assert!(
                !reason.is_empty(),
                "{name} needs a reason for being left out"
            );
            assert!(
                !super::LINUX_CLIPPY_CRATES.contains(name),
                "{name} is both linted and left out"
            );
        }
        assert_eq!(
            super::LINUX_CLIPPY_CRATES.len() + super::LINUX_CLIPPY_EXCLUDED.len(),
            34,
            "every workspace crate is either linted for Linux or left out with a reason"
        );
    }

    #[test]
    fn m108_s2_skipped_platform_passes_summary_names_every_skip() {
        assert_eq!(
            super::format_skipped_platform_passes(&[]),
            "ci: platform passes skipped: none"
        );
        let skipped = vec![
            "wasm32 clippy for coursecraft-player (target not installed)".to_owned(),
            "x86_64-pc-windows-gnu clippy (target not installed)".to_owned(),
        ];
        assert_eq!(
            super::format_skipped_platform_passes(&skipped),
            "ci: platform passes skipped: wasm32 clippy for coursecraft-player (target not installed), x86_64-pc-windows-gnu clippy (target not installed)"
        );
    }
}
