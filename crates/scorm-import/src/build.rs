//! Conversion of a package that CourseCraft did not publish: the manifest outline becomes
//! scenes, each resource becomes slides, and the media they use is collected.

use std::collections::{HashMap, HashSet};

use coursecraft_course::{Course, Severity, Size, is_safe_media_path};
use craft_sniff::Family;
use serde_json::{Value, json};

use crate::html::{Page, PageCache};
use crate::manifest::{Item, Manifest, Resource};
use crate::package::Package;
use crate::qti;
use crate::report::{ImportKind, ImportReport, Note};
use crate::slides::{self, audio_object, picture_object, video_object};
use crate::{Imported, Limits, ScormImportError, ScormVersion};

/// What a resource's launch file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Launch {
    /// An HTML page.
    Html,
    /// QTI questions: the resource type says so, or the launch file is XML.
    Qti,
    /// A picture, by its bytes.
    Picture,
    /// A sound, by its bytes.
    Audio,
    /// A video, by its bytes.
    Video,
    /// Anything else (Flash, PDF, unknown).
    Other,
}

/// Stored bytes for an output media or web file: either still in `Package` (moved out on
/// finalisation) or already owned (API-injected HTML or generated launch pages).
enum MediaBytes {
    Package(String),
    Owned(Vec<u8>),
}

/// The media the course refers to, keyed as the course names it (relative to `media/`).
/// Everything kept, media and web folder files alike, is charged to one output budget
/// (`Limits::max_total_bytes`).
pub(crate) struct MediaSink {
    files: Vec<(String, MediaBytes)>,
    by_package_path: HashMap<String, String>,
    used: HashSet<String>,
    /// Bytes kept so far.
    bytes: u64,
    /// Most bytes all kept files may hold.
    budget: u64,
    /// Whether the report already says the budget was reached.
    pub(crate) over_noted: bool,
}

impl MediaSink {
    pub(crate) fn new(budget: u64) -> MediaSink {
        MediaSink {
            files: Vec::new(),
            by_package_path: HashMap::new(),
            used: HashSet::new(),
            bytes: 0,
            budget,
            over_noted: false,
        }
    }

    /// Bytes still free in the output budget.
    pub(crate) fn room(&self) -> u64 {
        self.budget.saturating_sub(self.bytes)
    }

    /// Keep `package_path` as media and return the course `src` for it. The key follows the
    /// package path, made safe and unique; adding the same package path twice gives the same
    /// `src`. `None` when the file does not fit in the output budget.
    pub(crate) fn add(&mut self, package_path: &str, size: u64) -> Option<String> {
        if let Some(key) = self.by_package_path.get(package_path) {
            return Some(key.clone());
        }
        if size > self.room() {
            return None;
        }
        self.bytes += size;
        let key = self.unique_key(package_path);
        self.by_package_path
            .insert(package_path.to_owned(), key.clone());
        self.files
            .push((key.clone(), MediaBytes::Package(package_path.to_owned())));
        Some(key)
    }

    /// Keep a file of an interactive page under `web/<folder>/<path>`. The caller checked the
    /// folder against [`MediaSink::room`] first, so the file is charged and kept.
    pub(crate) fn add_web_file(&mut self, folder: &str, path: &str, bytes: Vec<u8>) {
        let key = format!("web/{folder}/{path}");
        if self.used.insert(key.clone()) {
            self.bytes = self.bytes.saturating_add(bytes.len() as u64);
            self.files.push((key, MediaBytes::Owned(bytes)));
        }
    }

    /// Keep a package file of an interactive page under `web/<folder>/<path>` without copying.
    pub(crate) fn add_web_package_file(&mut self, folder: &str, path: &str, size: u64) {
        let key = format!("web/{folder}/{path}");
        if self.used.insert(key.clone()) {
            self.bytes = self.bytes.saturating_add(size);
            self.files.push((key, MediaBytes::Package(path.to_owned())));
        }
    }

    /// Finalise all kept files, moving single-use package entries out of `pkg` without copying.
    pub(crate) fn into_files(self, pkg: &mut Package) -> Vec<(String, Vec<u8>)> {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for (_, item) in &self.files {
            if let MediaBytes::Package(p) = item {
                *counts.entry(p.clone()).or_insert(0) += 1;
            }
        }
        let mut out = Vec::with_capacity(self.files.len());
        for (key, item) in self.files {
            let bytes = match item {
                MediaBytes::Owned(b) => Some(b),
                MediaBytes::Package(p) => {
                    let last = match counts.get_mut(&p) {
                        Some(n) => {
                            *n = n.saturating_sub(1);
                            *n == 0
                        }
                        None => true,
                    };
                    if last {
                        pkg.take(&p)
                    } else {
                        pkg.get(&p).map(<[u8]>::to_vec)
                    }
                }
            };
            if let Some(b) = bytes {
                out.push((key, b));
            }
        }
        out
    }

    fn unique_key(&mut self, package_path: &str) -> String {
        let mut key = safe_key(package_path);
        if self.used.contains(&key) {
            let (stem, ext) = match key.rfind('.') {
                Some(i) if !key[i..].contains('/') => (key[..i].to_owned(), key[i..].to_owned()),
                _ => (key.clone(), String::new()),
            };
            let mut n = 2u32;
            loop {
                let candidate = format!("{stem}-{n}{ext}");
                if !self.used.contains(&candidate) {
                    key = candidate;
                    break;
                }
                n += 1;
            }
        }
        self.used.insert(key.clone());
        key
    }
}

/// A package path turned into a safe media key. Media never lives under `web/`.
fn safe_key(path: &str) -> String {
    let parts: Vec<String> = path
        .split('/')
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .map(|s| {
            s.chars()
                .map(|c| {
                    if c.is_control() || matches!(c, '\\' | ':' | '"' | '?' | '#') {
                        '_'
                    } else {
                        c
                    }
                })
                .collect()
        })
        .collect();
    let mut key = parts.join("/");
    if key.is_empty() {
        key = "file".into();
    }
    if key.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("web/")) {
        key = format!("files/{key}");
    }
    if is_safe_media_path(&key) {
        key
    } else {
        "file".into()
    }
}

/// Everything the conversion shares while it walks the outline.
pub(crate) struct Ctx<'a> {
    pub(crate) pkg: &'a Package,
    pub(crate) manifest: &'a Manifest,
    pub(crate) limits: &'a Limits,
    pub(crate) size: Size,
    pub(crate) media: MediaSink,
    pub(crate) notes: Vec<Note>,
    /// Parsed HTML pages and the bytes converted so far, against `Limits::max_html_bytes`.
    pub(crate) pages: PageCache,
    /// The web folders made for interactive pages.
    pub(crate) web: crate::web::WebState,
    pub(crate) slides_made: usize,
    /// Whether any question slide was produced; the pass mark needs one.
    pub(crate) has_questions: bool,
    /// QTI files read and parse budget left in this import.
    pub(crate) qti: qti::QtiState,
    /// Whether the package is Storyline output, found on the first HTML launch.
    storyline: Option<bool>,
    /// Whether the one Storyline slide was made.
    storyline_done: bool,
}

impl<'a> Ctx<'a> {
    /// A fresh conversion of `pkg`, starting with the notes `carried`.
    pub(crate) fn new(
        pkg: &'a Package,
        manifest: &'a Manifest,
        limits: &'a Limits,
        carried: Vec<Note>,
    ) -> Ctx<'a> {
        Ctx {
            pkg,
            manifest,
            limits,
            size: Size::default(),
            media: MediaSink::new(limits.max_total_bytes),
            notes: carried,
            pages: PageCache::default(),
            web: crate::web::WebState::default(),
            slides_made: 0,
            has_questions: false,
            qti: qti::QtiState::with_xml_limits(
                limits.max_html_bytes,
                limits.max_xml_bytes,
                limits.max_xml_nodes,
            ),
            storyline: None,
            storyline_done: false,
        }
    }
}

impl Ctx<'_> {
    pub(crate) fn note(&mut self, slide: Option<usize>, detail: String) {
        self.notes.push(Note { slide, detail });
    }

    /// Keep `bytes` as media; when the output budget is spent, note it once and give `None`.
    pub(crate) fn keep_media(&mut self, package_path: &str, bytes: &[u8]) -> Option<String> {
        let key = self.media.add(package_path, bytes.len() as u64);
        if key.is_none() && !self.media.over_noted {
            self.media.over_noted = true;
            let mib = self.limits.max_total_bytes / (1024 * 1024);
            self.note(
                None,
                format!(
                    "The media kept reached the import limit of {mib} MiB, so the rest was left out."
                ),
            );
        }
        key
    }

    /// The slides of one resource, under the item title `title`. Never empty, except for the
    /// later HTML launches of a Storyline package.
    pub(crate) fn resource_slides(&mut self, title: &str, res: &Resource) -> Vec<Value> {
        // Every slide of the resource carries the title, so a hostile one is cut first.
        let title = &cut_title(title);
        let at = self.slides_made + 1;
        let size = self.size;
        if res.kind.contains("qti") {
            return self.qti_slides(title, res);
        }
        let Some(href) = res.href.as_deref() else {
            return vec![slides::title_slide(size, title)];
        };
        let Some(name) = self.pkg.find(href).map(str::to_owned) else {
            self.note(
                Some(at),
                format!(
                    "The file {href} is missing from the package, so only a title slide was made."
                ),
            );
            return vec![slides::title_slide(size, title)];
        };
        let Some(bytes) = self.pkg.get(&name) else {
            return vec![slides::title_slide(size, title)];
        };
        match classify(&name, bytes) {
            Launch::Html => {
                if let Some(found) = self.storyline_slides(title) {
                    return found;
                }
                self.html_slides(title, res, &name)
            }
            Launch::Qti => self.qti_slides(title, res),
            Launch::Picture => match self.keep_media(&name, bytes) {
                Some(src) => vec![slides::slide(
                    title,
                    vec![picture_object(size, &src, title)],
                )],
                None => vec![slides::title_slide(size, title)],
            },
            Launch::Audio => match self.keep_media(&name, bytes) {
                Some(src) => vec![slides::slide(title, vec![audio_object(size, &src)])],
                None => vec![slides::title_slide(size, title)],
            },
            Launch::Video => match self.keep_media(&name, bytes) {
                Some(src) => vec![slides::slide(title, vec![video_object(size, &src)])],
                None => vec![slides::title_slide(size, title)],
            },
            Launch::Other => {
                if self.keep_media(&name, bytes).is_none() {
                    return vec![slides::title_slide(size, title)];
                }
                self.note(
                    Some(at),
                    format!(
                        "{name} is not a format CourseCraft can show; the file was kept as media."
                    ),
                );
                vec![slides::message_slide(
                    size,
                    title,
                    &format!(
                        "The file {name} cannot be shown here. It was kept in the course media."
                    ),
                )]
            }
        }
    }

    /// Slides from a static or interactive HTML launch page (`launch` is its stored name).
    fn html_slides(&mut self, title: &str, res: &Resource, launch: &str) -> Vec<Value> {
        // A resource already played from a web folder needs no second reading of its page.
        if self.web.knows(&res.id) {
            return self.interactive_slides(title, res);
        }
        let Some(page) = self.page(launch) else {
            return vec![slides::title_slide(self.size, title)];
        };
        match &*page {
            Page::Static(pieces) => self.static_slides(title, launch, pieces),
            Page::Interactive(_) => self.interactive_slides(title, res),
        }
    }

    /// One question slide per QTI item of the resource. A file that is not QTI, or yields no
    /// question, is kept as media and shown as a message, as any file CourseCraft cannot show.
    fn qti_slides(&mut self, title: &str, res: &Resource) -> Vec<Value> {
        let at = self.slides_made + 1;
        let size = self.size;
        let found = res
            .href
            .as_deref()
            .and_then(|h| self.pkg.find(h))
            .map(str::to_owned);
        let Some(name) = found else {
            self.note(
                Some(at),
                "The question file is missing from the package, so only a title slide was made."
                    .to_owned(),
            );
            return vec![slides::title_slide(size, title)];
        };
        let (items, notes) = qti::read(self.pkg, &name, &mut self.qti);
        for detail in notes {
            self.note(Some(at), detail);
        }
        let mut made = Vec::new();
        for item in &items {
            match qti::question_slide(item, title, size) {
                Ok(slide) => made.push(slide),
                Err(e) => self.note(Some(at), format!("A question was left out: {e}")),
            }
        }
        if made.is_empty() {
            let pkg = self.pkg;
            if let Some(bytes) = pkg.get(&name)
                && self.keep_media(&name, bytes).is_none()
            {
                return vec![slides::title_slide(size, title)];
            }
            self.note(
                Some(at),
                format!("{name} has no question CourseCraft can show; the file was kept as media."),
            );
            return vec![slides::message_slide(
                size,
                title,
                &format!("The file {name} cannot be shown here. It was kept in the course media."),
            )];
        }
        self.has_questions = true;
        made
    }

    /// Slides for a package published from Storyline, or `None` when it is not one. The first
    /// HTML launch gets the one slide; later ones get `Some` of no slides.
    fn storyline_slides(&mut self, title: &str) -> Option<Vec<Value>> {
        let pkg = self.pkg;
        if !*self
            .storyline
            .get_or_insert_with(|| crate::storyline::is_storyline_output(pkg))
        {
            return None;
        }
        if self.storyline_done {
            return Some(Vec::new());
        }
        self.storyline_done = true;
        Some(crate::storyline::storyline_slides(self, title))
    }
}

/// `title` cut to [`crate::manifest::MAX_TITLE_CHARS`] characters, with `…` when it was cut.
fn cut_title(title: &str) -> String {
    let max = crate::manifest::MAX_TITLE_CHARS;
    match title.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", title.get(..at).unwrap_or("")),
        None => title.to_owned(),
    }
}

/// What the launch file is: pictures, sound and video by their bytes, HTML and XML by name.
pub(crate) fn classify(name: &str, bytes: &[u8]) -> Launch {
    if let Some(kind) = craft_sniff::identify(bytes) {
        match kind.family() {
            Family::Image => return Launch::Picture,
            Family::Audio => return Launch::Audio,
            Family::Video => return Launch::Video,
            _ => {}
        }
    }
    let ext = name
        .rsplit('.')
        .next()
        .filter(|_| name.contains('.'))
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("html" | "htm" | "xhtml") => Launch::Html,
        Some("xml") => Launch::Qti,
        _ => Launch::Other,
    }
}

/// One slide-making step of the outline.
struct Node {
    title: String,
    resource: Option<String>,
}

/// The outline as scenes, each with the nodes that make its slides, and the first pass mark.
fn plan(manifest: &Manifest, course_title: &str) -> (Vec<(String, Vec<Node>)>, Option<f64>) {
    let mut scenes: Vec<(String, Vec<Node>)> = Vec::new();
    let mut flat: Vec<Node> = Vec::new();
    let mut mastery = manifest.mastery_percent;
    for top in &manifest.items {
        if top.children.is_empty() {
            mastery = mastery.or(top.mastery_percent);
            flat.push(node(top));
            continue;
        }
        if !flat.is_empty() {
            scenes.push((course_title.to_owned(), std::mem::take(&mut flat)));
        }
        let mut nodes = Vec::new();
        // Pre-order walk on an explicit stack: nesting depth is input-derived.
        let mut stack: Vec<&Item> = vec![top];
        while let Some(item) = stack.pop() {
            mastery = mastery.or(item.mastery_percent);
            if item.resource.is_some() || item.children.is_empty() {
                nodes.push(node(item));
            }
            stack.extend(item.children.iter().rev());
        }
        let name = if top.title.is_empty() {
            "Section".to_owned()
        } else {
            top.title.clone()
        };
        scenes.push((name, nodes));
    }
    if !flat.is_empty() {
        scenes.push((course_title.to_owned(), flat));
    }
    (scenes, mastery)
}

fn node(item: &Item) -> Node {
    Node {
        title: if item.title.is_empty() {
            "Untitled".to_owned()
        } else {
            item.title.clone()
        },
        resource: item.resource.clone(),
    }
}

/// Convert the package into a course.
pub(crate) fn build(
    pkg: &mut Package,
    manifest: &Manifest,
    limits: &Limits,
    fallback_title: &str,
    version: Option<ScormVersion>,
    carried: Vec<Note>,
) -> Result<Imported, ScormImportError> {
    let title = course_title(manifest, fallback_title);
    let mut carried = carried;
    if crate::storyline::is_storyline_output(pkg) {
        match crate::published::import(pkg, manifest, limits, &title, version, &carried) {
            Ok(imported) => return Ok(imported),
            Err(notes) => carried = notes,
        }
    }
    let size = Size::default();
    let mut ctx = Ctx::new(pkg, manifest, limits, carried);
    ctx.notes.extend(manifest.notes.iter().map(|n| Note {
        slide: None,
        detail: n.clone(),
    }));

    let (planned, mastery) = plan(manifest, &title);
    let mut scenes: Vec<Value> = Vec::new();
    let mut capped = false;
    'scenes: for (scene_title, nodes) in planned {
        if scenes.len() >= limits.max_scenes {
            ctx.note(
                None,
                format!("Only the first {} scenes were imported.", limits.max_scenes),
            );
            break;
        }
        let mut scene_slides: Vec<Value> = Vec::new();
        for n in nodes {
            if ctx.slides_made >= limits.max_slides {
                capped = true;
                break;
            }
            let made = match n.resource.as_deref().and_then(|id| manifest.resource(id)) {
                Some(res) => ctx.resource_slides(&n.title, res),
                None => vec![slides::title_slide(size, &n.title)],
            };
            for mut slide in made {
                if ctx.slides_made >= limits.max_slides {
                    capped = true;
                    break;
                }
                ctx.slides_made += 1;
                slide["id"] = Value::from(format!("slide-{}", ctx.slides_made));
                scene_slides.push(slide);
            }
            if capped {
                break;
            }
        }
        if !scene_slides.is_empty() {
            scenes.push(json!({
                "id": format!("scene-{}", scenes.len() + 1),
                "title": scene_title,
                "slides": scene_slides,
            }));
        }
        if capped {
            ctx.note(
                None,
                format!("Only the first {} slides were imported.", limits.max_slides),
            );
            break 'scenes;
        }
    }
    if scenes.is_empty() {
        return Err(ScormImportError::Empty);
    }

    let mut doc = json!({
        "schema_version": 1,
        "id": "scorm-import",
        "title": title,
        "slide_size": { "w": size.w, "h": size.h },
        "scenes": scenes,
    });
    if let Some(lang) = manifest_language(manifest) {
        doc["language"] = Value::from(lang);
    }
    match mastery {
        Some(p) if ctx.has_questions => {
            doc["quiz"] = json!({ "passing_percent": p.round().clamp(0.0, 100.0) as u8 });
        }
        Some(p) => ctx.note(
            None,
            format!("The package sets a pass mark of {}%, but no questions were imported, so the pass mark was not used.",
                p.round()
            ),
        ),
        None => {}
    }
    finish(ctx, &doc, version)
}

/// The course title: the manifest's, else its metadata's, else `fallback_title`.
fn course_title(manifest: &Manifest, fallback_title: &str) -> String {
    manifest
        .title
        .clone()
        .or_else(|| manifest.metadata_title.clone())
        .or_else(|| Some(fallback_title.trim().to_owned()).filter(|t| !t.is_empty()))
        .unwrap_or_else(|| "Untitled course".to_owned())
}

/// The manifest's language when it is a valid tag.
pub(crate) fn manifest_language(manifest: &Manifest) -> Option<&str> {
    manifest
        .language
        .as_deref()
        .map(str::trim)
        .filter(|l| coursecraft_course::is_language_tag_valid(l))
}

/// The manifest's first pass mark, from the organization or an item.
pub(crate) fn manifest_mastery(manifest: &Manifest) -> Option<f64> {
    plan(manifest, "").1
}

/// Read `doc` as a course, check it, and hand it over with the media and notes of `ctx`.
pub(crate) fn finish(
    ctx: Ctx<'_>,
    doc: &Value,
    version: Option<ScormVersion>,
) -> Result<Imported, ScormImportError> {
    let course = Course::from_json(&doc.to_string())
        .map_err(|e| ScormImportError::Invalid(vec![e.to_string()]))?;
    let problems: Vec<String> = course
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect();
    if !problems.is_empty() {
        return Err(ScormImportError::Invalid(problems));
    }
    let Ctx { media, notes, .. } = ctx;
    let media = media.into_files(pkg);
    let report = ImportReport {
        kind: ImportKind::Converted,
        scorm_version: version,
        slides: course.slides().count(),
        scenes: course.scenes.len(),
        media: media.len(),
        notes,
    };
    Ok(Imported {
        course,
        media,
        report,
    })
}
