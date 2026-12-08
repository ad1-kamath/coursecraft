//! The course skeleton of a published Storyline package (M84): scenes in play order, slide ids,
//! the slide size, course variables and the pass mark.
//!
//! [`Build`] is the context every mapping step shares. Slides and layers are made in
//! [`super::slides`]; objects, triggers and questions plug in through the hook functions of
//! [`super::objects`], [`super::triggers`] and [`super::questions`].

use std::collections::{BTreeMap, HashMap, HashSet};

use coursecraft_course::{Size, ValueKind};
use craft_html::{Lexer, Token, unescape};
use serde_json::{Value, json};

use super::limits::{Budgets, Caps, MAX_IMPORT_CONDITION_NODES, MAX_IMPORT_EXPANDED_ACTIONS};
use super::{Published, questions};
use crate::build::{Ctx, finish, manifest_language, manifest_mastery};
use crate::manifest::Manifest;
use crate::package::{Package, resolve};
use crate::report::Note;
use crate::{Imported, Limits, ScormImportError, ScormVersion};

/// Longest slide or scene title kept, in characters.
pub(crate) const MAX_TITLE_CHARS: usize = 200;
/// Most course variables read.
const MAX_VARIABLES: usize = 5_000;
/// Longest text variable value kept, in characters.
const MAX_TEXT_VALUE_CHARS: usize = 10_000;
/// Largest slide side the course accepts.
const MAX_SLIDE_SIDE: f64 = 8192.0;

/// The rebuild of a Storyline package from its data files. `Err` carries the notes the
/// fallback (the M80 notice slide) starts with: `carried`, what reading the data found, and why
/// the rebuild did not happen, when it was tried.
pub(crate) fn import(
    pkg: &mut Package,
    manifest: &Manifest,
    limits: &Limits,
    title: &str,
    version: Option<ScormVersion>,
    carried: &[Note],
) -> Result<Imported, Vec<Note>> {
    let mut notes = carried.to_vec();
    let caps = Caps {
        slides: limits.max_slides,
        ..Caps::default()
    };
    let Some(published) = super::read_with(pkg, &mut notes, &caps) else {
        return Err(notes);
    };
    let mut cx = Ctx::new(pkg, manifest, limits, notes.clone());
    let why = match rebuild(&mut cx, &published, title, manifest) {
        Ok(doc) => match finish(cx, &doc, version) {
            Ok(pending) => return Ok(pending.into_imported(pkg)),
            Err(e) => format!(
                "The course rebuilt from the published data could not be used ({}), so the package was not rebuilt.",
                brief(&e)
            ),
        },
        Err(why) => why,
    };
    notes.push(Note {
        slide: None,
        detail: why,
    });
    Err(notes)
}

/// `n` with a comma between groups of three digits.
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Most validation problems named in the fallback note.
const MAX_PROBLEMS_SHOWN: usize = 5;

#[cfg(test)]
#[test]
fn notes_name_few_problems_and_group_digits() {
    assert_eq!(grouped(500_000), "500,000");
    assert_eq!(grouped(5_000_000), "5,000,000");
    assert_eq!(grouped(12), "12");
    let many = ScormImportError::Invalid((1..=8).map(|n| format!("p{n}")).collect());
    assert_eq!(
        brief(&many),
        "The imported course is not valid: p1; p2; p3; p4; p5; and 3 more"
    );
    let few = ScormImportError::Invalid(vec!["p1".into()]);
    assert_eq!(brief(&few), few.to_string());
}

/// `e` for a note: a validation failure names its first few problems and counts the rest.
fn brief(e: &ScormImportError) -> String {
    match e {
        ScormImportError::Invalid(problems) if problems.len() > MAX_PROBLEMS_SHOWN => {
            let shown = problems.get(..MAX_PROBLEMS_SHOWN).unwrap_or_default();
            format!(
                "The imported course is not valid: {}; and {} more",
                shown.join("; "),
                problems.len() - MAX_PROBLEMS_SHOWN
            )
        }
        other => other.to_string(),
    }
}

/// The course document rebuilt from `published`, or why it could not be.
fn rebuild(
    cx: &mut Ctx<'_>,
    published: &Published,
    title: &str,
    manifest: &Manifest,
) -> Result<Value, String> {
    let content: Vec<&Value> = published
        .data
        .get("scenes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|s| s.is_object() && s.get("isMessageScene").and_then(Value::as_bool) != Some(true))
        .collect();
    let size = first_size(&content, published).unwrap_or_default();
    cx.size = size;
    let mut b = Build::new(cx, published, size);
    // Variables and the quiz first, so every slide hook sees `b.vars` and `b.quiz_slides`.
    let (variables, quiz) = b.prepare(manifest_mastery(manifest));
    let plan = b.plan(&content);
    let planned: Vec<(usize, &Value)> = plan.iter().map(|(n, s, _)| (*n, *s)).collect();
    questions::plan_banks(&mut b, &planned);
    let mut scenes: Vec<Value> = Vec::new();
    for (number, scene, records) in plan {
        let mut slides: Vec<Value> = Vec::new();
        for record in records {
            if let Some(slide) = b.slide(scene, record) {
                slides.push(slide);
            }
        }
        let draws = questions::scene_draws(&mut b, number);
        questions::place_draws(&mut b, &mut slides, draws);
        if !slides.is_empty() {
            scenes.push(json!({
                "id": format!("scene-{}", scenes.len() + 1),
                "title": scene_title(scene, number),
                "slides": slides,
            }));
        }
    }
    if scenes.is_empty() {
        return Err(
            "The course data file (data.js) has no slides to rebuild, so the package was not rebuilt."
                .to_owned(),
        );
    }
    let banks = questions::banks(&mut b);
    questions::settle_draws(&mut b, &mut scenes);
    let mut quiz = quiz;
    questions::finish(&mut b, &mut quiz);
    let mut variables = variables;
    if !b.if_vars.is_empty() {
        let n = b.if_vars.len();
        variables.extend(
            b.if_vars
                .iter()
                .map(|v| json!({ "name": v, "value": false })),
        );
        b.note(format!(
            "{n} if/else triggers change what they test, so each saves its answer first in a \
             generated variable (Import_If_…)."
        ));
    }
    b.course_notes();
    let built = b.built;

    let mut doc = json!({
        "schema_version": 1,
        "id": "scorm-import",
        "title": title,
        "slide_size": { "w": size.w, "h": size.h },
        "scenes": scenes,
    });
    if !variables.is_empty() {
        doc["variables"] = Value::Array(variables);
    }
    if let Some(quiz) = quiz {
        doc["quiz"] = quiz;
    }
    if !banks.is_empty() {
        doc["banks"] = Value::Array(banks);
    }
    if let Some(lang) = manifest_language(manifest) {
        doc["language"] = Value::from(lang);
    }
    let scene_count = doc["scenes"].as_array().map_or(0, Vec::len);
    cx.notes.insert(
        0,
        Note {
            slide: None,
            detail: format!(
                "Rebuilt from a package published from Storyline: {built} slides in {scene_count} scenes. \
                 Check the course: the player, its menus and anything listed below were not rebuilt."
            ),
        },
    );
    Ok(doc)
}

/// A course variable made from a published one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Var {
    /// The course variable's name.
    pub(crate) name: String,
    /// Its type.
    pub(crate) kind: ValueKind,
}

/// What one slide's build tracks: its number, its ids and what it left out.
#[derive(Debug, Default)]
pub(crate) struct SlideCx {
    /// The slide's 1-based number in the course, for notes.
    pub(crate) number: usize,
    /// Published object, group and layer id → course id, on this slide.
    pub(crate) ids: HashMap<String, String>,
    /// Course ids taken on this slide (objects, groups and layers share one namespace).
    used: HashSet<String>,
    /// Counts of items left out, by what they are; one note each when the slide ends.
    left_out: BTreeMap<&'static str, usize>,
    /// Published objects read on this slide so far, nested ones included (see
    /// `limits::MAX_OBJECTS_PER_SLIDE`).
    pub(crate) objects: usize,
    /// Object kinds the rebuild does not read, with how many were left out; one note each when
    /// the slide ends. At most [`MAX_UNKNOWN_KINDS`] names are kept.
    pub(crate) unknown_kinds: BTreeMap<String, usize>,
    /// The groups read on this slide (`objgroup`, `stategroup`, `shufflegroup`).
    pub(crate) groups: Vec<GroupCx>,
    /// Course id of an object → the course id of its text, when the text became a separate
    /// object on top of it (a vector shape written out as an SVG picture).
    pub(crate) companions: HashMap<String, String>,
    /// Course id of an object or group → the dotted published path of the object it was made
    /// from (`<group>.<child>`, or the bare id at the top of a layer). A companion text and a
    /// scroll frame map to the object they belong to.
    pub(crate) sources: HashMap<String, String>,
    /// Object references that some trigger of the slide shows (`show` outside timeline ticks),
    /// whole and as their last dotted part ([`super::timeline::trigger_shown`]).
    pub(crate) trigger_shown: HashSet<String>,
    /// Group records (`Slide.groups` / `Layer.groups`) of the layer just built; the slide
    /// builder takes them after each layer.
    pub(crate) group_records: Vec<Value>,
    /// What the trigger build of the slide knows and records ([`super::triggers`]).
    pub(crate) trig: super::triggers::TriggerCx,
}

/// Most distinct unknown object kinds named per slide.
pub(crate) const MAX_UNKNOWN_KINDS: usize = 10;

/// A published group read on a slide. CourseCraft groups do not nest, so every object under the
/// outermost group carries that group's id; inner groups are recorded here only.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct GroupCx {
    /// The group's course id (claimed in [`SlideCx::ids`] under its published id).
    pub(crate) id: String,
    /// The published kind: `objgroup`, `stategroup` or `shufflegroup`.
    pub(crate) kind: String,
    /// Course ids of the direct members: objects and inner groups, bottom to top.
    pub(crate) members: Vec<String>,
    /// The course group id the members carry in `group`: this group's own id when it is
    /// outermost, else the outermost group's. `None` when the group has fewer than two objects
    /// in all, so no `group` is set.
    pub(crate) course_group: Option<String>,
}

impl SlideCx {
    pub(crate) fn new(number: usize) -> SlideCx {
        SlideCx {
            number,
            ..SlideCx::default()
        }
    }

    /// A course id for the item with the published id `published`: that id when it is a valid
    /// course id not yet taken on this slide, else `fallback`, made unique with `-2`, `-3`, ….
    /// The published id is mapped to it in [`SlideCx::ids`].
    pub(crate) fn claim(&mut self, published: Option<&str>, fallback: &str) -> String {
        let id = match published {
            Some(p) if valid_id(p) && !self.used.contains(p) => p.to_owned(),
            _ => {
                let base = if valid_id(fallback) { fallback } else { "item" };
                let mut id = base.to_owned();
                let mut n = 1u32;
                while self.used.contains(&id) {
                    n = n.saturating_add(1);
                    id = format!("{base}-{n}");
                }
                id
            }
        };
        self.used.insert(id.clone());
        if let Some(p) = published {
            self.ids.entry(p.to_owned()).or_insert_with(|| id.clone());
        }
        id
    }

    /// Count `n` items of kind `what` (for example "objects of an unknown kind") as left out.
    pub(crate) fn left_out(&mut self, what: &'static str, n: usize) {
        if n > 0 {
            *self.left_out.entry(what).or_default() += n;
        }
    }
}

/// The rebuild's shared state.
pub(crate) struct Build<'a, 'p> {
    /// The conversion context: package, limits, media and notes.
    pub(crate) cx: &'a mut Ctx<'p>,
    /// The decoded data files.
    pub(crate) published: &'a Published,
    /// The course slide size.
    pub(crate) size: Size,
    /// Published slide id (bare) → course slide id, for every scene slide that is built. Filled
    /// before any slide is built, so references to later slides resolve.
    pub(crate) slide_ids: HashMap<String, String>,
    /// Published variable name → the course variable made from it.
    pub(crate) vars: HashMap<String, Var>,
    /// Bare ids of the slides the quiz refers to (`quizzes[].sliderefs`).
    pub(crate) quiz_slides: Vec<String>,
    /// The slide being built.
    pub(crate) at: SlideCx,
    /// Slides built so far.
    pub(crate) built: usize,
    /// `assetLib` id → index in `assetLib`.
    assets: HashMap<String, usize>,
    /// Slides whose size differs from the course's.
    pub(crate) size_mismatches: usize,
    /// Transition names with no CourseCraft equivalent (at most ten), with how many slides use
    /// each.
    pub(crate) unknown_transitions: BTreeMap<String, usize>,
    /// Slides with a transition CourseCraft does not have, all names counted.
    pub(crate) unknown_transition_slides: usize,
    /// Vector drawings already read in this import, and the SVG budget.
    pub(crate) shape_cache: super::shapes::ShapeCache,
    /// Generated true/false variables that save an `if_action`'s answer
    /// (`super::triggers`), declared in the course.
    pub(crate) if_vars: Vec<String>,
    /// Candidate names given out for those variables so far.
    if_seq: usize,
    /// The course names of the author variables, so generated names never take one.
    var_names: HashSet<String>,
    /// What is left of the import-wide trigger budgets.
    pub(crate) budgets: Budgets,
    /// The published id of the slide being built.
    pub(crate) at_slide: Option<String>,
    /// The slide file of the slide being built.
    pub(crate) at_file: Option<&'a Value>,
    /// What the question rebuild made ([`super::questions`]).
    pub(crate) questions: super::questions::Stats,
    /// The question banks and draws, planned before slides are built.
    pub(crate) bank_plan: super::questions::BankPlan,
}

impl<'a, 'p> Build<'a, 'p> {
    pub(crate) fn new(cx: &'a mut Ctx<'p>, published: &'a Published, size: Size) -> Self {
        let mut assets = HashMap::new();
        if let Some(lib) = published.data.get("assetLib").and_then(Value::as_array) {
            for (i, asset) in lib.iter().enumerate() {
                if let Some(key) = asset.get("id").and_then(id_key) {
                    assets.entry(key).or_insert(i);
                }
            }
        }
        Build {
            cx,
            published,
            size,
            slide_ids: HashMap::new(),
            vars: HashMap::new(),
            quiz_slides: Vec::new(),
            at: SlideCx::default(),
            built: 0,
            assets,
            size_mismatches: 0,
            unknown_transitions: BTreeMap::new(),
            unknown_transition_slides: 0,
            shape_cache: super::shapes::ShapeCache::default(),
            if_vars: Vec::new(),
            if_seq: 0,
            var_names: HashSet::new(),
            budgets: Budgets::start(),
            at_slide: None,
            at_file: None,
            questions: super::questions::Stats::default(),
            bank_plan: super::questions::BankPlan::default(),
        }
    }

    /// Read the course variables and the quiz into [`Build::vars`] and [`Build::quiz_slides`],
    /// before any slide is built. Gives the course `variables` and `quiz` values.
    pub(crate) fn prepare(&mut self, mastery: Option<f64>) -> (Vec<Value>, Option<Value>) {
        let variables = self.variables();
        self.var_names = self.vars.values().map(|v| v.name.clone()).collect();
        let quiz = self.quiz(mastery);
        (variables, quiz)
    }

    /// A fresh name for a variable that saves an `if_action`'s answer: `Import_If_<n>`, never an
    /// author variable's name. It is declared only once [`Build::keep_if_var`] keeps it.
    pub(crate) fn next_if_var(&mut self) -> String {
        loop {
            self.if_seq += 1;
            let name = format!("Import_If_{}", self.if_seq);
            if !self.var_names.contains(&name) {
                return name;
            }
        }
    }

    /// Declare the variable `name` from [`Build::next_if_var`] in the course.
    pub(crate) fn keep_if_var(&mut self, name: &str) {
        if !self.if_vars.iter().any(|v| v == name) {
            self.if_vars.push(name.to_owned());
        }
    }

    /// A note about the slide being built.
    pub(crate) fn slide_note(&mut self, detail: String) {
        let at = self.at.number;
        self.cx.note(Some(at), detail);
    }

    /// A note about the whole course.
    pub(crate) fn note(&mut self, detail: String) {
        self.cx.note(None, detail);
    }

    /// The `assetLib` entry whose `id` is `id` (a number or a string).
    pub(crate) fn asset(&self, id: &Value) -> Option<&'a Value> {
        let published: &'a Published = self.published;
        let i = *self.assets.get(&id_key(id)?)?;
        published.data.get("assetLib")?.as_array()?.get(i)
    }

    /// Keep the file of the `assetLib` entry `id` as media and give its course `src`. `None`
    /// when the entry or its file is missing, the file is script or player code, or the media
    /// budget is spent.
    pub(crate) fn keep_asset(&mut self, id: &Value) -> Option<String> {
        let url = self.asset(id)?.get("url")?.as_str()?;
        let path = resolve("index.html", url)?;
        let lower = path.to_ascii_lowercase();
        if lower.starts_with("html5/")
            || lower.starts_with("lms/")
            || [".js", ".html", ".htm", ".css"]
                .iter()
                .any(|e| lower.ends_with(e))
        {
            return None;
        }
        let key = format!("file:{path}");
        if let Some(known) = self.shape_cache.assets.get(&key) {
            return known.clone();
        }
        let src = self.keep_file(&path, &lower);
        self.shape_cache.assets.insert(key, src.clone());
        src
    }

    /// [`Build::keep_asset`] of the package file `path` (not cached).
    fn keep_file(&mut self, path: &str, lower: &str) -> Option<String> {
        let pkg = self.cx.pkg;
        let name = pkg.find(path)?;
        let bytes = pkg.get(name)?;
        if lower.ends_with(".svg") || lower.ends_with(".svgz") {
            if !self.charge_svg(bytes.len()) {
                return None;
            }
            // SVG markup from the package is rewritten through the allowlist, never kept as is.
            let clean = std::str::from_utf8(bytes)
                .ok()
                .and_then(super::shapes::sanitize_svg)?;
            return self.cx.keep_owned("package-svg", name, clean.into_bytes());
        }
        self.cx.keep_media(name, bytes)
    }

    /// The scenes to build, each with its 1-based number among content scenes and the slide
    /// records that get a slide. Course slide ids are given here, within the slide and scene
    /// limits; records that are not slides, or repeat an id, are left out.
    fn plan<'v>(&mut self, scenes: &[&'v Value]) -> Vec<(usize, &'v Value, Vec<&'v Value>)> {
        let limits = self.cx.limits;
        let mut out: Vec<(usize, &'v Value, Vec<&'v Value>)> = Vec::new();
        let mut count = 0usize;
        let mut seen: HashSet<&str> = HashSet::new();
        let mut bad = 0usize;
        let mut capped = false;
        for (i, scene) in scenes.iter().enumerate() {
            if out.len() >= limits.max_scenes {
                self.note(format!(
                    "Only the first {} scenes were imported.",
                    limits.max_scenes
                ));
                break;
            }
            let mut records: Vec<&'v Value> = Vec::new();
            let scene: &'v Value = scene;
            for record in scene
                .get("slides")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(id) = record
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|id| !id.is_empty())
                else {
                    bad += 1;
                    continue;
                };
                if !seen.insert(id) {
                    bad += 1;
                    continue;
                }
                if count >= limits.max_slides {
                    capped = true;
                    break;
                }
                count += 1;
                self.slide_ids
                    .insert(id.to_owned(), format!("slide-{count}"));
                records.push(record);
            }
            out.push((i + 1, scene, records));
            if capped {
                self.note(format!(
                    "Only the first {} slides were imported.",
                    limits.max_slides
                ));
                break;
            }
        }
        if bad > 0 {
            self.note(format!(
                "{bad} slide records in the course data could not be read and were left out."
            ));
        }
        out
    }

    /// Start building the slide numbered `number`.
    pub(crate) fn begin_slide(&mut self, number: usize) {
        self.at = SlideCx::new(number);
    }

    /// End the slide being built: one note per kind of item it left out.
    pub(crate) fn end_slide(&mut self) {
        let left_out = std::mem::take(&mut self.at.left_out);
        for (what, n) in left_out {
            self.slide_note(format!("Left out: {n} {what}."));
        }
        let unknown = std::mem::take(&mut self.at.unknown_kinds);
        for (kind, n) in unknown {
            self.slide_note(format!(
                "Left out: {n} objects of a kind CourseCraft does not read ({kind})."
            ));
        }
    }

    /// `variables[]` as course variables. Generated, private and player variables are skipped.
    fn variables(&mut self) -> Vec<Value> {
        let data = &self.published.data;
        let player: HashSet<&str> = data
            .get("playervars")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.get("name").and_then(Value::as_str))
            .collect();
        let mut used = HashSet::new();
        let mut out = Vec::new();
        let mut bad = 0usize;
        for v in data
            .get("variables")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(MAX_VARIABLES)
        {
            let Some(name) = v.get("name").and_then(Value::as_str) else {
                bad += 1;
                continue;
            };
            if name.starts_with(['_', '#']) || player.contains(name) || is_generated(name) {
                continue;
            }
            let value = v.get("value").unwrap_or(&Value::Null);
            let (value, kind) = match v.get("type").and_then(Value::as_str) {
                Some("boolean") => (json!(as_bool(value)), ValueKind::Bool),
                Some("number") => (json!(as_number(value)), ValueKind::Number),
                Some("string") => (json!(as_text(value)), ValueKind::Text),
                _ => {
                    bad += 1;
                    continue;
                }
            };
            let course_name = sanitize_name(name, &mut used);
            self.vars.insert(
                name.to_owned(),
                Var {
                    name: course_name.clone(),
                    kind,
                },
            );
            out.push(json!({ "name": course_name, "value": value }));
        }
        if bad > 0 {
            self.note(format!(
                "{bad} variables could not be read and were left out."
            ));
        }
        out
    }

    /// The pass mark: the first quiz's `passPercent`, else `fallback` (the manifest's). Also
    /// records the quiz slides.
    fn quiz(&mut self, fallback: Option<f64>) -> Option<Value> {
        let quizzes: Vec<&Value> = self
            .published
            .data
            .get("quizzes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .collect();
        for q in &quizzes {
            for r in q
                .get("sliderefs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(id) = r.get("id").and_then(Value::as_str).and_then(bare_slide_id) {
                    self.quiz_slides.push(id.to_owned());
                }
            }
        }
        let marks: Vec<f64> = quizzes
            .iter()
            .filter_map(|q| q.get("passPercent").and_then(Value::as_f64))
            .filter(|p| p.is_finite())
            .collect();
        if marks.iter().any(|m| Some(m) != marks.first()) {
            self.note(
                "The package has quizzes with different pass marks; the course keeps the first one."
                    .to_owned(),
            );
        }
        let mark = marks.first().copied().or(fallback)?;
        Some(json!({ "passing_percent": mark.round().clamp(0.0, 100.0) as u8 }))
    }

    /// Notes that concern the whole course, once every slide is built.
    fn course_notes(&mut self) {
        if self.budgets.spent {
            self.note(format!(
                "The triggers passed the import's limit of {} expanded actions or {} condition \
                 nodes; the triggers past it were left out.",
                grouped(MAX_IMPORT_EXPANDED_ACTIONS),
                grouped(MAX_IMPORT_CONDITION_NODES)
            ));
        }
        if self.size_mismatches > 0 {
            let (w, h) = (self.size.w, self.size.h);
            let n = self.size_mismatches;
            self.note(format!(
                "{n} slides are not {w}×{h} like the first slide; their content keeps its own positions."
            ));
        }
        if !self.unknown_transitions.is_empty() {
            let n = self.unknown_transition_slides;
            let names: Vec<&str> = self
                .unknown_transitions
                .keys()
                .map(String::as_str)
                .collect();
            self.note(format!(
                "{n} slides use a transition CourseCraft does not have ({}), so they have none.",
                names.join(", ")
            ));
        }
        let pkg = self.cx.pkg;
        if pkg.paths().any(|p| {
            let p = p.to_ascii_lowercase();
            p == "story_content/user.js"
        }) {
            self.note(
                "The package has JavaScript triggers (story_content/user.js); they were not run or imported."
                    .to_owned(),
            );
        }
    }
}

/// The size of a slide record or slide file, when it is a usable slide size.
pub(crate) fn size_of(v: &Value) -> Option<Size> {
    let side = |k: &str| {
        v.get(k)
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite() && (1.0..=MAX_SLIDE_SIDE).contains(n))
            .map(|n| n.round() as u32)
    };
    Some(Size {
        w: side("width")?,
        h: side("height")?,
    })
}

/// The size of the first slide that has one: its record's, else its file's.
fn first_size(scenes: &[&Value], published: &Published) -> Option<Size> {
    scenes
        .iter()
        .flat_map(|s| {
            s.get("slides")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        })
        .find_map(|r| {
            size_of(r).or_else(|| {
                let id = r.get("id")?.as_str()?;
                size_of(published.slides.get(id)?)
            })
        })
}

/// A scene's title: its `lmsId` unless that looks like `Scene<n>`, else "Scene n".
fn scene_title(scene: &Value, number: usize) -> String {
    let lms = scene
        .get("lmsId")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let generated = lms
        .strip_prefix("Scene")
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    if lms.is_empty() || generated {
        format!("Scene {number}")
    } else {
        lms.chars().take(MAX_TITLE_CHARS).collect()
    }
}

/// The plain text of an HTML fragment: tags removed, character references decoded, white space
/// collapsed, cut to [`MAX_TITLE_CHARS`] characters.
pub(crate) fn plain_title(html: &str) -> String {
    let mut text = String::new();
    for token in Lexer::new(html) {
        match token {
            Token::Text(t) => text.push_str(&unescape(t)),
            Token::Start(tag) if matches!(tag.name.as_str(), "br" | "p" | "div" | "li") => {
                text.push(' ');
            }
            Token::End(name) if matches!(name.as_str(), "p" | "div" | "li") => text.push(' '),
            _ => {}
        }
        if text.len() > MAX_TITLE_CHARS * 8 {
            break;
        }
    }
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_TITLE_CHARS)
        .collect()
}

/// `_player.<scene>.<slide>`, `_parent.<slide>` or a bare id, as the bare slide id.
pub(crate) fn bare_slide_id(reference: &str) -> Option<&str> {
    reference.rsplit('.').next().filter(|s| !s.is_empty())
}

/// Whether `id` is a valid course id: 1 to 128 characters of `[A-Za-z0-9_-]`.
pub(crate) fn valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// An `assetLib` id (a number or a string) as a map key.
fn id_key(v: &Value) -> Option<String> {
    match v {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

/// Length of the ids Storyline generates for slides, quizzes and modes.
const GENERATED_ID_LEN: usize = 11;

/// Whether `name` is one of the variable families Storyline generates (format notes,
/// `fields.md` › Variables).
pub(crate) fn is_generated(name: &str) -> bool {
    let id = |s: &str| s.len() == GENERATED_ID_LEN && s.chars().all(|c| c.is_ascii_alphanumeric());
    name == "QuizAdvanceModeWarningShown"
        || name
            .strip_suffix("_RetryModeInteractionIncompleteOnLoad")
            .is_some_and(id)
        || [
            "TimelineCompleted_",
            "ReviewMode_",
            "RetryMode_",
            "CurrentQuiz_",
            "LastSlideViewed_",
        ]
        .iter()
        .any(|p| name.strip_prefix(p).is_some_and(id))
}

pub(crate) fn as_bool(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::String(s) => matches!(s.trim(), "true" | "True" | "TRUE" | "1"),
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        _ => false,
    }
}

pub(crate) fn as_number(v: &Value) -> f64 {
    let n = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => None,
    };
    n.filter(|f| f.is_finite()).unwrap_or(0.0)
}

pub(crate) fn as_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.chars().take(MAX_TEXT_VALUE_CHARS).collect(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

/// A course variable name for `name`: `[A-Za-z0-9_-]` only, at most 120 characters, never a
/// built-in's name, unique in `used`. Adapted from `coursecraft-story`'s
/// `import::project::sanitize_name` (same workspace and licence).
fn sanitize_name(name: &str, used: &mut HashSet<String>) -> String {
    let mut base: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(120)
        .collect();
    if base.is_empty() || coursecraft_course::builtin_variable_kind(&base).is_some() {
        base = format!("var_{base}");
    }
    let mut name = base.clone();
    let mut n = 1u32;
    while !used.insert(name.clone()) {
        n = n.saturating_add(1);
        name = format!("{base}_{n}");
    }
    name
}
