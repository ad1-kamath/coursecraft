//! Publish › For review: one self-contained `review.html` that opens from
//! `file://` with no other files beside it.
//!
//! The web player normally fetches `course.json` and every `media/…` file,
//! and loads its wasm through an ES module script, all of which browsers
//! refuse from a `file://` page. A review copy therefore carries everything
//! in the one HTML file: the player script bundled as a classic (non-module)
//! inline script, the wasm as base64 handed to the player's own init as
//! bytes, the course JSON (comments included, so earlier rounds show) and
//! every media file as a data URL. A small inline script answers the
//! player's `fetch` calls for the course and media from that embedded data.
//!
//! Media whose bytes would take the inlined total over the cap (50 MB by
//! default) is left out of the file and written beside it under `media/`
//! instead, and recorded in the embedded data so the review page can ask
//! the reviewer to choose that folder.
//!
//! Nothing here is an LMS package: a review build is only ever
//! `review.html`, a `coursecraft-review.json` marker, a `README.txt` for the
//! reviewer, and (only when needed) the `media/` files that did not fit.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::progress::Tracker;
use crate::{PackageFile, PackageInput, PackageStandard, PublishError, WebFolderFiles};

/// Default cap on the total raw bytes of media inlined into `review.html`.
pub const DEFAULT_REVIEW_INLINE_CAP_BYTES: u64 = 50 * 1024 * 1024;

/// Options for [`build_review_files`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReviewOptions {
    /// Total raw media bytes to inline before the rest goes to `media/`.
    pub inline_cap_bytes: u64,
}

impl Default for ReviewOptions {
    fn default() -> Self {
        Self {
            inline_cap_bytes: DEFAULT_REVIEW_INLINE_CAP_BYTES,
        }
    }
}

/// The files of a review copy, plus the size accounting behind them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewBuild {
    /// `review.html`, its [`crate::REVIEW_MARKER`] and `README.txt`, plus any
    /// `media/…` files that did not fit, sorted by path.
    pub files: Vec<PackageFile>,
    /// Media `src`s (relative to `media/`) embedded in `review.html`.
    pub inlined_media: Vec<String>,
    /// Media `src`s written beside `review.html` under `media/` instead.
    pub external_media: Vec<String>,
    /// Sum of the raw bytes of [`Self::inlined_media`].
    pub inlined_bytes: u64,
}

fn review_error(message: impl Into<String>) -> PublishError {
    PublishError::Review(message.into())
}

/// Build a review copy in memory from the same inputs as a package.
///
/// Media is re-encoded exactly as for a Web package; the difference is the
/// shape of the output and that the embedded course keeps its comments. An
/// external LRS (endpoint and key included) is always stripped.
///
/// # Errors
/// Returns [`PublishError`] for the same reasons as
/// [`build_package_standard`](crate::build_package_standard), and when the
/// player files cannot be bundled into one page (no wasm, more than one
/// player script, an import the bundle cannot resolve, or a launch page
/// without a `</head>`).
pub fn build_review_files(
    input: &PackageInput<'_>,
    web_folder: &WebFolderFiles<'_>,
    options: &ReviewOptions,
) -> Result<ReviewBuild, PublishError> {
    let tracker = Tracker::new(input.progress, input.cancel);
    build_with_tracker(input, web_folder, options, &tracker, false)
}

pub(super) fn build_with_tracker(
    input: &PackageInput<'_>,
    web_folder: &WebFolderFiles<'_>,
    options: &ReviewOptions,
    tracker: &Tracker<'_>,
    zip_follows: bool,
) -> Result<ReviewBuild, PublishError> {
    let package = crate::build_package_entries(
        input,
        PackageStandard::Web,
        web_folder,
        tracker,
        zip_follows,
        true,
    )?;
    tracker.check()?;

    let find = |path: &str| package.iter().find(|f| f.path == path);
    let index =
        find("index.html").ok_or_else(|| review_error("player files have no index.html"))?;
    let course_file =
        find("course.json").ok_or_else(|| review_error("package has no course.json"))?;
    let course_json = std::str::from_utf8(&course_file.bytes)
        .map_err(|_| review_error("course.json is not valid UTF-8"))?;

    // The player script and its wasm: exactly one of each in a trunk build.
    let wasm_files: Vec<&PackageFile> = package
        .iter()
        .filter(|f| !f.path.starts_with("media/") && f.path.to_ascii_lowercase().ends_with(".wasm"))
        .collect();
    let [wasm] = wasm_files.as_slice() else {
        return Err(review_error(format!(
            "review publish needs exactly one player wasm file, found {}",
            wasm_files.len()
        )));
    };
    let main_js: Vec<&PackageFile> = package
        .iter()
        .filter(|f| {
            f.path.to_ascii_lowercase().ends_with(".js")
                && !f.path.starts_with("media/")
                && f.path != "loading_guard.js"
                && !f.path.starts_with("snippets/")
        })
        .collect();
    let [main_js] = main_js.as_slice() else {
        return Err(review_error(format!(
            "review publish needs exactly one player script, found {}",
            main_js.len()
        )));
    };
    let mut snippets: Vec<(&str, &str)> = Vec::new();
    for file in &package {
        if file.path.starts_with("snippets/") && file.path.to_ascii_lowercase().ends_with(".js") {
            snippets.push((
                file.path.as_str(),
                std::str::from_utf8(&file.bytes).map_err(|_| {
                    review_error(format!("player snippet {} is not UTF-8", file.path))
                })?,
            ));
        }
    }
    snippets.sort_by_key(|(path, _)| *path);
    let loading_guard = find("loading_guard.js")
        .map(|f| {
            std::str::from_utf8(&f.bytes)
                .map_err(|_| review_error("loading_guard.js is not UTF-8".to_owned()))
        })
        .transpose()?;
    let main_js_text = std::str::from_utf8(&main_js.bytes)
        .map_err(|_| review_error("player script is not UTF-8"))?;
    let bundle = bundle_player_js(main_js_text, &snippets)?;

    let mut media_map: BTreeMap<String, String> = BTreeMap::new();
    let mut inlined_media: Vec<String> = Vec::new();
    let mut external_media: Vec<String> = Vec::new();
    let mut external_files: Vec<PackageFile> = Vec::new();
    let mut inlined_bytes: u64 = 0;
    let mut media_files: Vec<&PackageFile> = package
        .iter()
        .filter(|f| f.path.starts_with("media/"))
        .collect();
    media_files.sort_by(|a, b| a.path.cmp(&b.path));
    for file in media_files {
        let src = file.path.strip_prefix("media/").unwrap_or(&file.path);
        tracker.check()?;
        let fits = inlined_bytes
            .checked_add(file.bytes.len() as u64)
            .is_some_and(|total| total <= options.inline_cap_bytes);
        if fits {
            inlined_bytes = inlined_bytes.saturating_add(file.bytes.len() as u64);
            media_map.insert(src.to_owned(), data_url(src, &file.bytes));
            inlined_media.push(src.to_owned());
        } else {
            external_media.push(src.to_owned());
            external_files.push(file.clone());
        }
    }

    let shell = std::str::from_utf8(&index.bytes)
        .map_err(|_| review_error("player index.html is not UTF-8"))?;
    let html = assemble_review_html(&ReviewPage {
        shell,
        course_title: input.course.title.as_str(),
        course_json,
        media_map: &media_map,
        external_media: &external_media,
        loading_guard,
        bundle: &bundle,
        wasm_bytes: &wasm.bytes,
    })?;

    let mut files = external_files;
    files.push(PackageFile {
        path: crate::REVIEW_MARKER.to_string(),
        bytes: Arc::from(b"{\"standard\":\"review\"}".as_slice()),
    });
    files.push(PackageFile {
        path: "README.txt".to_string(),
        bytes: Arc::from(review_readme(&input.course.title, &external_media).into_bytes()),
    });
    files.push(PackageFile {
        path: "review.html".to_string(),
        bytes: Arc::from(html.into_bytes()),
    });
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(ReviewBuild {
        files,
        inlined_media,
        external_media,
        inlined_bytes,
    })
}

/// The short note a reviewer gets beside `review.html`.
fn review_readme(course_title: &str, external_media: &[String]) -> String {
    let mut out = String::new();
    out.push_str("CourseCraft review copy\n");
    out.push_str("=======================\n\n");
    out.push_str(&format!("Course: {course_title}\n\n"));
    out.push_str(
        "Open review.html in a web browser (double-click it). The CourseCraft app \
         is not needed, and no connection is needed.\n",
    );
    out.push_str(
        "Add your comments in the player and export them as a CSV file, then send \
         the CSV back to whoever sent you this review copy.\n",
    );
    if external_media.is_empty() {
        out.push_str("\nEverything for this course is inside review.html.\n");
    } else {
        out.push_str("\nSome large media did not fit inside review.html and is in the media folder beside it.\n");
        out.push_str("Keep the media folder next to review.html, with the same name. Inside it:\n");
        for src in external_media {
            out.push_str(&format!("  media/{src}\n"));
        }
        out.push_str(
            "\nIf a picture or video is missing when you play the course, choose the \
             folder that holds review.html when the review page asks for the course folder.\n",
        );
    }
    out
}

/// `data:<mime>;base64,…` for one media file, by its extension.
fn data_url(src: &str, bytes: &[u8]) -> String {
    format!("data:{};base64,{}", mime_for(src), base64_encode(bytes))
}

fn mime_for(src: &str) -> &'static str {
    // The real extension ends the file name: drop any `?`/`#` suffix and
    // trailing spaces first (`tone.wav?draft`, `clip.mp4#1`), then match
    // case-insensitively. Unknown extensions get no type at all, so the
    // browser sniffs the bytes instead of refusing an octet-stream.
    let clean = src.split(['?', '#']).next().unwrap_or(src).trim_end();
    let ext = clean.rsplit_once('.').map_or("", |(_, e)| e);
    if ext.is_empty() || ext.len() > 8 || ext.contains('/') {
        return "";
    }
    match ext.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "m4v" => "video/mp4",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/opus",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "flac" => "audio/flac",
        "vtt" => "text/vtt",
        "json" => "application/json",
        "lottie" => "application/json",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "pdf" => "application/pdf",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "html" | "htm" => "text/html",
        "txt" => "text/plain",
        _ => "",
    }
}

const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(*chunk.first().unwrap_or(&0));
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(BASE64_ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(BASE64_ALPHABET[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            BASE64_ALPHABET[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            BASE64_ALPHABET[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// A JavaScript string literal for `text`, safe to embed in a `<script>`:
/// JSON quoting, with `<` escaped so course text can never close the script
/// (a `</script>` inside a comment or a file name stays inert text).
fn js_string(text: &str) -> String {
    serde_json::to_string(text)
        .unwrap_or_else(|_| "\"\"".to_owned())
        .replace('<', "\\u003c")
}

fn escape_script_close(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut pos = 0usize;
    while let Some(rel) = lower.get(pos..).and_then(|rest| rest.find("</script")) {
        let at = pos + rel;
        out.push_str(&text[pos..at]);
        out.push_str("<\\/script");
        pos = at + "</script".len();
    }
    out.push_str(&text[pos..]);
    out
}

fn html_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// The launch page with every `<link>` and `<script>` element removed (the
/// review page carries its own inline copies), its title set to the course
/// title, and its standard meta naming `review`.
fn review_shell(shell: &str, course_title: &str) -> Result<String, PublishError> {
    let lower = shell.to_ascii_lowercase();
    let mut out = String::with_capacity(shell.len());
    let mut pos = 0usize;
    loop {
        let next_script = lower.get(pos..).and_then(|r| r.find("<script"));
        let next_link = lower.get(pos..).and_then(|r| r.find("<link"));
        let (rel, is_script) = match (next_script, next_link) {
            (Some(a), Some(b)) => {
                if a <= b {
                    (a, true)
                } else {
                    (b, false)
                }
            }
            (Some(a), None) => (a, true),
            (None, Some(b)) => (b, false),
            (None, None) => break,
        };
        let at = pos + rel;
        out.push_str(&shell[pos..at]);
        if is_script {
            let close = lower
                .get(at..)
                .and_then(|r| r.find("</script"))
                .map(|r| at + r)
                .ok_or_else(|| review_error("player index.html has an unclosed script"))?;
            let gt = lower
                .get(close..)
                .and_then(|r| r.find('>'))
                .map(|r| close + r + 1)
                .ok_or_else(|| review_error("player index.html has an unclosed script"))?;
            pos = gt;
        } else {
            let gt = lower
                .get(at..)
                .and_then(|r| r.find('>'))
                .map(|r| at + r + 1)
                .ok_or_else(|| review_error("player index.html has an unclosed link"))?;
            pos = gt;
        }
    }
    out.push_str(&shell[pos..]);

    // Title: the course title, escaped.
    let lower = out.to_ascii_lowercase();
    let head_close = lower
        .find("</head>")
        .ok_or_else(|| review_error("player index.html has no </head>"))?;
    let mut titled = String::with_capacity(out.len() + course_title.len());
    if let Some(title_at) = lower.find("<title")
        && let Some(gt_rel) = out.get(title_at..).and_then(|r| r.find('>'))
    {
        let inner_start = title_at + gt_rel + 1;
        if let Some(end_rel) = lower.get(inner_start..).and_then(|r| r.find("</title")) {
            let inner_end = inner_start + end_rel;
            titled.push_str(&out[..inner_start]);
            titled.push_str(&html_escape(course_title));
            titled.push_str(&out[inner_end..]);
            return Ok(set_review_meta(titled));
        }
    }
    titled.push_str(&out[..head_close]);
    titled.push_str(&format!("<title>{}</title>\n", html_escape(course_title)));
    titled.push_str(&out[head_close..]);
    Ok(set_review_meta(titled))
}

/// The shell's standard meta, rewritten to `review` (or inserted before
/// `</head>` when the launch page carries none).
fn set_review_meta(mut html: String) -> String {
    // Install before any shell content. Only review pages carry this policy.
    let lower = html.to_ascii_lowercase();
    if let Some(at) = lower
        .find("<head")
        .and_then(|start| lower[start..].find('>').map(|end| start + end + 1))
        .or_else(|| lower.find("</head>"))
    {
        // 'unsafe-eval' lets the player's Run JavaScript helper build its
        // wrapper function, exactly as a web package allows it; nothing
        // here permits a network load (default-src stays 'none').
        html.insert_str(at, r#"<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval' 'wasm-unsafe-eval' blob: data:; style-src 'unsafe-inline' data: blob:; img-src data: blob:; media-src data: blob:; font-src data: blob:; connect-src blob: data:; frame-src blob:; base-uri 'none'; form-action 'none'">"#);
    }
    let lower = html.to_ascii_lowercase();
    if let Some(meta_at) = lower.find(coursecraft_xapi::STANDARD_META_NAME) {
        let search_from = (meta_at + coursecraft_xapi::STANDARD_META_NAME.len()).min(html.len());
        if let Some(content_at) = lower.get(search_from..).and_then(|r| r.find("content=\"")) {
            let value_start = search_from + content_at + "content=\"".len();
            if let Some(end_rel) = html.get(value_start..).and_then(|r| r.find('"')) {
                let value_end = value_start + end_rel;
                html.replace_range(value_start..value_end, "review");
                return html;
            }
        }
        return html;
    }
    let lower = html.to_ascii_lowercase();
    if let Some(head_close) = lower.find("</head>") {
        let tag = format!(
            "<meta name=\"{}\" content=\"review\">\n",
            coursecraft_xapi::STANDARD_META_NAME
        );
        html.insert_str(head_close, &tag);
    }
    html
}

/// Names a snippet module exports (`export function name`, `export const
/// name`, `export { local as name }`), in file order.
fn snippet_exports(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let push = |name: &str, exported: bool, names: &mut Vec<String>| {
        let name = name.trim();
        if exported && !name.is_empty() && !names.iter().any(|n| n == name) {
            names.push(name.to_owned());
        }
    };
    for line in text.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("export ") else {
            continue;
        };
        if let Some(list) = rest.strip_prefix('{') {
            let list = list.trim_end_matches(['}', ';']);
            for item in list.split(',') {
                let item = item.trim();
                if item.is_empty() {
                    continue;
                }
                let exported = item
                    .rsplit_once(" as ")
                    .map_or(item, |(_, exported)| exported);
                push(exported, true, &mut names);
            }
            continue;
        }
        for keyword in [
            "async function ",
            "function ",
            "const ",
            "let ",
            "var ",
            "class ",
        ] {
            if let Some(after) = rest.strip_prefix(keyword) {
                let name = after
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '$')
                    .next()
                    .unwrap_or("");
                push(name, true, &mut names);
                break;
            }
        }
    }
    names
}

/// A snippet with its `export` keywords gone, ready to sit at the top of a
/// classic script where its declarations are plain globals of the bundle.
fn snippet_without_exports(text: &str, path: &str) -> Result<String, PublishError> {
    let mut out = String::with_capacity(text.len());
    let mut in_export_list = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if in_export_list {
            if line.contains(';') {
                in_export_list = false;
            }
            continue;
        }
        if trimmed.starts_with("export {") {
            if !line.contains(';') {
                in_export_list = true;
            }
            continue;
        }
        if trimmed.starts_with("export default") {
            return Err(review_error(format!(
                "player snippet {path} has a default export, which a review copy cannot bundle"
            )));
        }
        if let Some(rest) = trimmed.strip_prefix("export ") {
            let indent_len = line.len() - trimmed.len();
            out.push_str(&line[..indent_len]);
            out.push_str(rest);
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    Ok(out)
}

/// The import specifier of one `import … from "…"` line, without `./`.
fn import_specifier(line: &str) -> Option<String> {
    let quote_at = line.find(['"', '\''])?;
    let quote = *line.as_bytes().get(quote_at)?;
    let rest = line.get(quote_at + 1..)?;
    let end = rest.find(char::from(quote))?;
    let spec = &rest[..end];
    Some(spec.strip_prefix("./").unwrap_or(spec).to_owned())
}

/// Bundle the player's module script and its snippets into one classic
/// script: snippets first (exports stripped), namespace imports rebuilt as
/// plain objects, named imports satisfied by the snippet declarations, and
/// the module's export list turned into assignments on
/// `window.__coursecraftBindings`. Anything the bundle cannot resolve is an
/// error rather than a page that silently fails to start.
fn bundle_player_js(main_js: &str, snippets: &[(&str, &str)]) -> Result<String, PublishError> {
    let exports_by_path: BTreeMap<&str, Vec<String>> = snippets
        .iter()
        .map(|(path, text)| (*path, snippet_exports(text)))
        .collect();

    let mut out = String::with_capacity(main_js.len() + 1024);
    for (path, text) in snippets {
        out.push_str(&format!("/* coursecraft snippet: {path} */\n"));
        out.push_str(&snippet_without_exports(text, path)?);
    }

    let mut pending_export_list: Option<String> = None;
    for line in main_js.lines() {
        let trimmed = line.trim();

        if let Some(list) = pending_export_list.as_mut() {
            list.push(' ');
            list.push_str(trimmed.trim_end_matches(';'));
            if trimmed.contains(';') {
                emit_binding_assignments(list, &mut out)?;
                pending_export_list = None;
            }
            continue;
        }

        if trimmed.starts_with("import ") || trimmed == "import" {
            let Some(specifier) = import_specifier(trimmed) else {
                return Err(review_error("player script has an import it cannot bundle"));
            };
            let Some(exports) = exports_by_path.get(specifier.as_str()) else {
                return Err(review_error(format!(
                    "player script imports {specifier} which is not among the player files"
                )));
            };
            if let Some(ns) = namespace_import_name(trimmed) {
                out.push_str(&format!("const {ns} = {{ {} }};\n", exports.join(", ")));
            } else if trimmed.contains('{')
                || trimmed.starts_with("import \"")
                || trimmed.starts_with("import '")
            {
                // Named (and side-effect) imports: the snippet declarations
                // are already in scope above.
            } else {
                return Err(review_error(format!(
                    "player script import from {specifier} cannot be bundled in a review copy"
                )));
            }
            continue;
        }

        if trimmed.starts_with("export {") {
            let whole = trimmed.to_owned();
            if whole.contains(';') {
                let list = whole
                    .strip_prefix("export ")
                    .unwrap_or(&whole)
                    .trim_start_matches('{')
                    .trim_end_matches(['}', ';'])
                    .to_owned();
                emit_binding_assignments(&list, &mut out)?;
            } else {
                pending_export_list = Some(
                    whole
                        .strip_prefix("export ")
                        .unwrap_or(&whole)
                        .trim_start_matches('{')
                        .to_owned(),
                );
            }
            continue;
        }
        if trimmed.starts_with("export default") {
            return Err(review_error(
                "player script has a default export, which a review copy cannot bundle",
            ));
        }
        let mut fixed = line.replace("import.meta.url", "location.href");
        if fixed.contains("import.meta") {
            return Err(review_error(
                "player script uses import.meta, which a review copy cannot bundle",
            ));
        }
        if let Some(rest) = trimmed.strip_prefix("export ") {
            // `export function name …` and friends: keep the declaration.
            fixed = format!("{}{rest}", &line[..line.len() - trimmed.len()]);
        }
        out.push_str(&fixed);
        out.push('\n');
    }
    if pending_export_list.is_some() {
        return Err(review_error("player script has an unclosed export list"));
    }
    Ok(escape_script_close(&out))
}

/// `window.__coursecraftBindings["name"] = local;` for each `local as name`
/// (or plain `local`) in an export list.
fn emit_binding_assignments(list: &str, out: &mut String) -> Result<(), PublishError> {
    for item in list.split(',') {
        let item = item.trim().trim_end_matches(['}', ';']).trim();
        if item.is_empty() {
            continue;
        }
        let (local, exported) = match item.rsplit_once(" as ") {
            Some((local, exported)) => (local.trim(), exported.trim()),
            None => (item, item),
        };
        out.push_str(&format!(
            "window.__coursecraftBindings[{}] = {local};\n",
            js_string(exported)
        ));
    }
    Ok(())
}

/// The local name of a namespace import (`import * as name from …`).
fn namespace_import_name(line: &str) -> Option<String> {
    let rest = line.strip_prefix("import ")?;
    let rest = rest.strip_prefix("* as ")?;
    let name = rest
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '$')
        .next()?;
    (!name.is_empty()).then(|| name.to_owned())
}

/// Everything [`assemble_review_html`] needs from the build.
struct ReviewPage<'a> {
    shell: &'a str,
    course_title: &'a str,
    course_json: &'a str,
    media_map: &'a BTreeMap<String, String>,
    external_media: &'a [String],
    loading_guard: Option<&'a str>,
    bundle: &'a str,
    wasm_bytes: &'a [u8],
}

fn assemble_review_html(page: &ReviewPage<'_>) -> Result<String, PublishError> {
    let ReviewPage {
        shell,
        course_title,
        course_json,
        media_map,
        external_media,
        loading_guard,
        bundle,
        wasm_bytes,
    } = page;
    let mut scripts = String::new();
    if let Some(guard) = loading_guard {
        scripts.push_str("<script>\n");
        scripts.push_str(&escape_script_close(guard));
        scripts.push_str("\n</script>\n");
    }

    // Embedded data, then the fetch answers the player expects from a server.
    scripts.push_str("<script>\n");
    scripts.push_str("window.__coursecraftReview = {\n");
    scripts.push_str(&format!("  \"courseJson\": {},\n", js_string(course_json)));
    scripts.push_str("  \"media\": {");
    for (index, (src, data)) in media_map.iter().enumerate() {
        if index > 0 {
            scripts.push_str(", ");
        }
        scripts.push_str(&format!("{}: {}", js_string(src), js_string(data)));
    }
    scripts.push_str("},\n");
    // Object URLs for media the reviewer picks from the course folder; the
    // player fills it in and the fetch answers below serve from it.
    scripts.push_str("  \"folderMedia\": {},\n");
    scripts.push_str("  \"externalMedia\": [");
    for (index, src) in external_media.iter().enumerate() {
        if index > 0 {
            scripts.push_str(", ");
        }
        scripts.push_str(&js_string(src));
    }
    scripts.push_str("]\n");
    scripts.push_str("};\n");
    scripts.push_str(REVIEW_FETCH_SCRIPT);
    scripts.push_str("\n</script>\n");

    scripts.push_str("<script>\nwindow.__coursecraftBindings = {};\n");
    scripts.push_str(bundle);
    scripts.push_str("\n</script>\n");

    scripts.push_str("<script>\n");
    scripts.push_str(&format!(
        "window.__coursecraftReviewWasm = {};\n",
        js_string(&base64_encode(wasm_bytes))
    ));
    scripts.push_str(REVIEW_BOOTSTRAP_SCRIPT);
    scripts.push_str("\n</script>\n");

    let clean_shell = review_shell(shell, course_title)?;
    let lower = clean_shell.to_ascii_lowercase();
    Ok(match lower.find("</body>") {
        Some(at) => {
            let mut html = String::with_capacity(clean_shell.len() + scripts.len());
            html.push_str(&clean_shell[..at]);
            html.push_str(&scripts);
            html.push_str(&clean_shell[at..]);
            html
        }
        None => format!("{clean_shell}{scripts}"),
    })
}

/// Answers the player's fetches for `course.json` and `media/…` from the
/// embedded data. Unmatched requests fail locally.
const REVIEW_FETCH_SCRIPT: &str = r#"(function () {
  var review = window.__coursecraftReview;
  var originalFetch = window.fetch.bind(window);
  function decodePath(text) {
    try { return decodeURIComponent(text); } catch (e) { return text; }
  }
  function relativePath(raw) {
    var url;
    try { url = new URL(raw, document.baseURI); } catch (e) { return null; }
    if (url.protocol !== location.protocol || url.host !== location.host) { return null; }
    var path = decodePath(location.pathname);
    var dir = path.slice(0, path.lastIndexOf("/") + 1);
    var decoded = decodePath(url.pathname);
    if (decoded.indexOf(dir) !== 0) { return null; }
    return decoded.slice(dir.length);
  }
  function dataUrlBytes(dataUrl) {
    var comma = dataUrl.indexOf(",");
    var text = comma >= 0 ? dataUrl.slice(comma + 1) : dataUrl;
    var binary = atob(text);
    var bytes = new Uint8Array(binary.length);
    for (var i = 0; i < binary.length; i++) { bytes[i] = binary.charCodeAt(i); }
    return bytes;
  }
  function mediaKey(path) {
    return path.startsWith("media/") ? decodePath(path.slice(6)) : null;
  }
  var blobs = new Map();
  review.resolve = function (path) {
    var key = mediaKey(path);
    if (!key) return null;
    // Callers pass a percent-encoded URL path, decoded above. If that key
    // is not held, fall back to the path as given: a media file whose raw
    // name itself contains a percent sequence may have been passed
    // unencoded, and its raw name is then the key.
    var rawKey = path.slice(6);
    if (typeof review.media[key] !== "string" && typeof review.folderMedia[key] !== "string") key = rawKey;
    var picked = review.folderMedia[key];
    if (typeof picked === "string" && picked.startsWith("blob:")) return picked;
    var data = review.media[key];
    if (typeof data !== "string") return null;
    if (!blobs.has(key)) {
      var type = data.slice(5, data.indexOf(";"));
      blobs.set(key, URL.createObjectURL(new Blob([dataUrlBytes(data)], {type: type})));
    }
    return blobs.get(key);
  };

  // A sandboxed srcdoc has no local directory. Resolve static references
  // against the package path before attaching any authored markup. The
  // frame's srcdoc is set exactly once, after the content is ready (a
  // browser ignores a second srcdoc assignment once navigation starts),
  // and the offline label appears only when the content is really missing.
  review.mount = async function (frame, path, fallback) {
    var label = document.createElement("p");
    label.textContent = fallback;
    var entry = review.resolve(path);
    if (!entry) { frame.srcdoc = label.outerHTML; return; }
    function dependency(base, ref) {
      try {
        var url = new URL(ref, new URL(base, "https://package.invalid/"));
        if (url.origin === "https://package.invalid" && url.pathname.startsWith("/media/")) {
          return url.pathname.slice(1);
        }
      } catch (_) {}
      return "";
    }
    function local(base, ref) {
      var key = mediaKey(dependency(base, ref));
      return key && (review.media[key] || review.folderMedia[key]) || "";
    }
    // A sandboxed srcdoc frame has an opaque origin and, in some browsers,
    // cannot load blob URLs owned by this file:// page. Folder sub-assets
    // are therefore handed to the frame as data URLs (within a size cap;
    // larger ones keep the blob URL, which works where data URLs are
    // impractical). Inline media already is a data URL and passes through.
    var inlineCap = 16 * 1024 * 1024;
    function blobToDataUrl(blob) {
      return new Promise(function (resolvePromise, rejectPromise) {
        var reader = new FileReader();
        reader.onload = function () { resolvePromise(reader.result); };
        reader.onerror = function () { rejectPromise(reader.error); };
        reader.readAsDataURL(blob);
      });
    }
    async function srcdocUrl(target) {
      if (!target.startsWith("blob:")) return target;
      try {
        var blob = await (await originalFetch(target)).blob();
        if (blob.size > inlineCap) return target;
        var data = await blobToDataUrl(blob);
        return typeof data === "string" ? data : target;
      } catch (_) { return target; }
    }
    async function css(base, text) {
      var refs = [];
      text.replace(/url\(\s*['"]?([^'")]+)['"]?\s*\)/gi, function (all, ref) { refs.push(ref); });
      var targets = {};
      for (var oneRef of refs) {
        var found = local(base, oneRef);
        if (found && !(oneRef in targets)) targets[oneRef] = await srcdocUrl(found);
      }
      return text.replace(/url\(\s*['"]?([^'")]+)['"]?\s*\)/gi, function (all, ref) {
        var target = targets[ref];
        return target ? 'url("' + target + '")' : all;
      });
    }
    try {
      var template = document.createElement("template");
      template.innerHTML = await (await originalFetch(entry)).text();
      for (var el of template.content.querySelectorAll("[src], [href], [poster], style")) {
        if (el.tagName === "STYLE") el.textContent = await css(path, el.textContent);
        for (var attr of ["src", "href", "poster"]) {
          var ref = el.getAttribute(attr);
          if (!ref || ref.startsWith('#') || ref.startsWith("data:")) continue;
          var target = local(path, ref);
          if (target && el.tagName === "LINK" && el.rel === "stylesheet") {
            var style = document.createElement("style");
            var sheet = dependency(path, ref);
            var text = await (await originalFetch(review.resolve(sheet))).text();
            style.textContent = await css(sheet, text);
            el.replaceWith(style);
          } else if (target) {
            el.setAttribute(attr, await srcdocUrl(target));
          } else {
            el.removeAttribute(attr);
          }
        }
      }
      frame.srcdoc = template.innerHTML;
    } catch (_) { frame.srcdoc = label.outerHTML; }
  };
  window.fetch = function (input, init) {
    var raw = null;
    if (typeof input === "string") { raw = input; }
    else if (input && typeof input.url === "string") { raw = input.url; }
    if (raw !== null) {
      // A blob or data URL is already local (the page CSP allows both), so
      // it goes to the real fetch instead of the offline rejection below.
      if (raw.startsWith("blob:") || raw.startsWith("data:")) {
        return originalFetch(input, init);
      }
      var rel = relativePath(raw);
      if (rel === "course.json") {
        return Promise.resolve(new Response(review.courseJson, {
          status: 200,
          headers: { "Content-Type": "application/json" }
        }));
      }
      if (rel && rel.indexOf("media/") === 0) {
        var key = rel.slice(6);
        var folderUrl = review.folderMedia && review.folderMedia[key];
        if (typeof folderUrl === "string" && folderUrl.startsWith("blob:")) {
          return originalFetch(folderUrl);
        }
        var dataUrl = review.media[key];
        if (typeof dataUrl === "string") {
          return Promise.resolve(new Response(dataUrlBytes(dataUrl), {
            status: 200,
            headers: { "Content-Type": "application/octet-stream" }
          }));
        }
      }
    }
    return Promise.reject(new TypeError("Offline review"));
  };
})();"#;

/// Instantiates the embedded wasm from bytes through the player's own init
/// (the same call the trunk launch page makes in a module script), then
/// announces the start the way trunk does.
const REVIEW_BOOTSTRAP_SCRIPT: &str = r#"(function () {
  function fail(message) {
    var overlay = document.getElementById("coursecraft_loading");
    if (overlay) {
      overlay.className = "cc-failed";
      overlay.setAttribute("role", "alert");
    }
    var text = document.getElementById("coursecraft_loading_text");
    if (text) { text.textContent = message; }
  }
  var bindings = window.__coursecraftBindings || {};
  var init = bindings.default;
  if (typeof init !== "function") {
    fail("Something went wrong while loading the course. Reload the page to try again.");
    return;
  }
  var wasmText = window.__coursecraftReviewWasm;
  window.__coursecraftReviewWasm = undefined;
  var binary = atob(wasmText);
  var bytes = new Uint8Array(binary.length);
  for (var i = 0; i < binary.length; i++) { bytes[i] = binary.charCodeAt(i); }
  init({ module_or_path: bytes }).then(function (wasm) {
    window.wasmBindings = bindings;
    dispatchEvent(new CustomEvent("TrunkApplicationStarted", { detail: { wasm: wasm } }));
  }).catch(function () {
    fail("Something went wrong while loading the course. Reload the page to try again.");
  });
})();"#;

#[cfg(test)]
#[path = "review_tests.rs"]
mod review_tests;
