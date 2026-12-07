//! Schema census of published packages: walk the decoded data files and record every kind of
//! object, the fields each carries, the kind of each value, numeric ranges and, for enum-like
//! fields, the values themselves.
//!
//! It is the measuring tool behind `docs/formats/storyline-published/`:
//! `cargo xtask published-schema <folder>` runs it over a local sample folder. Samples never
//! enter the repository, so the output is built to be safe to commit:
//!
//! - no file names, titles, text, ids, addresses or media;
//! - a value is printed only when it is a short token, its field has few distinct values and it
//!   was seen in at least `min_files` packages; fields that hold names, text, ids, paths or
//!   addresses never print values;
//! - a field name is printed only when it looks like format vocabulary; an object whose keys do
//!   not (a map keyed by ids, say) is folded into one `*` field.
//!
//! Like the importer, it reads hostile input under bounded sizes and does no filesystem access:
//! the caller passes the bytes in. Only the data files are read, never the player.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::limits::Caps;
use super::{CONTENT_DIR, DATA_DIR, decode, decode_file, text_of};
use crate::Limits;
use crate::package::Package;

/// Distinct values tracked per field before it counts as open.
const MAX_VALUES: usize = 48;
/// Longest value that can count as a token.
const MAX_TOKEN_LEN: usize = 40;
/// Longest key (field name or kind) that can count as vocabulary.
const MAX_KEY_LEN: usize = 40;
/// An object with this many keys is a map, not a record.
const MAP_KEYS: usize = 60;
/// A string token prints only when seen in at least this many packages.
const MIN_TOKEN_PACKAGES: u32 = 2;
/// A name that looks like a generated id prints only when seen in at least this many packages.
const MIN_ID_LIKE_NAME_PACKAGES: u32 = 2;
/// Fields whose objects are keyed by names the package or its author chose (action groups,
/// string tables): their keys are never printed.
const KEYED_FIELDS: [&str; 4] = ["actionGroups", "string_table", "slideMap", "colorGroups"];
/// Deepest nesting walked.
const MAX_DEPTH: usize = 100;
/// Most distinct node kinds kept; more fold into `#overflow`.
const MAX_NODES: usize = 4_000;
/// Longest node key kept.
const MAX_NODE_KEY: usize = 160;

/// The kind of one value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Null,
    Bool,
    Int,
    Float,
    Empty,
    Token,
    Color,
    Id,
    Path,
    Markup,
    Text,
    Object,
    Array,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool => "bool",
            Self::Int => "int",
            Self::Float => "float",
            Self::Empty => "string-empty",
            Self::Token => "string-token",
            Self::Color => "string-color",
            Self::Id => "string-id",
            Self::Path => "string-path",
            Self::Markup => "string-markup",
            Self::Text => "string-text",
            Self::Object => "object",
            Self::Array => "array",
        }
    }

    /// Kinds whose values may be listed (subject to the privacy rules).
    fn listable(self) -> bool {
        matches!(
            self,
            Self::Null | Self::Bool | Self::Int | Self::Float | Self::Empty | Self::Token
        )
    }
}

/// Does `v` hold something that points at one object: a segment of eight or more letters and
/// digits with at least one of each, as generated ids are.
fn id_like(v: &str) -> bool {
    v.split(|c: char| !c.is_ascii_alphanumeric()).any(|seg| {
        seg.len() >= 8
            && seg.bytes().any(|b| b.is_ascii_digit())
            && seg.bytes().any(|b| b.is_ascii_alphabetic())
    })
}

fn classify_str(raw: &str) -> Kind {
    let v = raw.trim();
    if v.is_empty() {
        return Kind::Empty;
    }
    if v.starts_with('<') {
        return Kind::Markup;
    }
    if let Some(hex) = v.strip_prefix('#')
        && matches!(hex.len(), 3 | 4 | 6 | 8)
        && hex.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Kind::Color;
    }
    if id_like(v) {
        return Kind::Id;
    }
    if v.contains(['/', '\\']) {
        return Kind::Path;
    }
    let token = |c: char| c.is_ascii_alphanumeric() || "_.,+-:#()$".contains(c);
    if v.len() <= MAX_TOKEN_LEN && v.chars().all(token) {
        return Kind::Token;
    }
    Kind::Text
}

/// Field names whose values are never printed: they hold what people typed, ids that point at
/// one object, or where things live.
fn private_field(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    if n == "*" || n == "id" || n.ends_with("id") || n.ends_with("ids") {
        return true;
    }
    [
        "name",
        "title",
        "alt",
        "text",
        "author",
        "user",
        "path",
        "url",
        "uri",
        "file",
        "pwd",
        "pass",
        "email",
        "mail",
        "server",
        "login",
        "host",
        "desc",
        "note",
        "caption",
        "label",
        "tooltip",
        "value",
        "str",
        "font",
        "family",
        "lang",
        "key",
        "secret",
        "token",
        "auth",
        "account",
        "tenant",
        "actor",
        "endpoint",
        "cred",
        "sign",
        "content",
        "data",
        "ref",
        "link",
        "var",
        "msg",
        "message",
        "html",
        "code",
        "script",
        "src",
        "href",
        "version",
        "course",
        "project",
        "scene",
        "slide",
        "layer",
        "obj",
        "state",
        "asset",
        "image",
        "answer",
        "option",
        "face",
        "choice",
        "lms",
        "prompt",
        "statement",
        "display",
        "hint",
        "feedback",
        "detail",
        "placeholder",
        "term",
        "heading",
        "subject",
        "comment",
    ]
    .iter()
    .any(|p| n.contains(p))
}

/// A name that could be a generated id: 9 or more letters and digits mixing upper and lower case
/// (ids with a digit are caught by [`id_like`]; an all-letter id has no digit to give it away).
fn id_shaped(seg: &str) -> bool {
    seg.len() >= 9
        && seg.bytes().all(|b| b.is_ascii_alphanumeric())
        && seg.bytes().any(|b| b.is_ascii_uppercase())
        && seg.bytes().any(|b| b.is_ascii_lowercase())
}

/// Does any run of letters and digits in `name` look like an id? Splits on every other
/// character, as [`id_like`] does.
fn has_id_shaped_segment(name: &str) -> bool {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .any(id_shaped)
}

/// May a field name or node key seen in `files` packages print? A name that looks like an id
/// needs to be seen in more than one package: format vocabulary repeats, an id does not.
fn name_listed(name: &str, files: u32) -> bool {
    files >= MIN_ID_LIKE_NAME_PACKAGES || !has_id_shaped_segment(name)
}

/// A key (field name or object kind) that looks like format vocabulary: letters first, then
/// letters, digits and a few separators, not an id.
fn vocabulary_key(k: &str) -> bool {
    k.len() <= MAX_KEY_LEN
        && k.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '$')
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-$.:".contains(c))
        && !id_like(k)
}

/// Most distinct numbers a field may have and still list them: more is a measurement, not an
/// enum.
const MAX_NUMBER_VALUES: usize = 16;

/// Can a value of this kind print at all? Tokens must start like an identifier: a token that
/// starts with a digit is a generated reference, not vocabulary.
fn printable(kind: Kind, v: &str, distinct: usize) -> bool {
    match kind {
        Kind::Int | Kind::Float => distinct <= MAX_NUMBER_VALUES,
        Kind::Token => v.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '$'),
        k => k.listable(),
    }
}

/// A rare value may print only if it is a number, a boolean, null or a short identifier.
fn vocabulary(kind: Kind, v: &str) -> bool {
    match kind {
        Kind::Null | Kind::Bool | Kind::Int | Kind::Float | Kind::Empty => true,
        Kind::Token => {
            v.len() <= 32
                && v.starts_with(|c: char| c.is_ascii_alphabetic())
                && v.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        }
        _ => false,
    }
}

/// One package's count is bumped once however often it repeats a thing.
#[derive(Debug, Default, Clone)]
struct Seen {
    count: u64,
    files: u32,
    last_file: Option<u32>,
}

impl Seen {
    fn hit(&mut self, file: u32) {
        self.count = self.count.saturating_add(1);
        if self.last_file != Some(file) {
            self.last_file = Some(file);
            self.files = self.files.saturating_add(1);
        }
    }
}

#[derive(Debug, Default, Clone)]
struct ValueStats {
    seen: Seen,
}

#[derive(Debug, Default, Clone)]
struct FieldStats {
    seen: Seen,
    kinds: BTreeMap<Kind, u64>,
    min: Option<f64>,
    max: Option<f64>,
    values: BTreeMap<String, (Kind, ValueStats)>,
    /// More distinct values than [`MAX_VALUES`], or a value that is not listable.
    open: bool,
}

impl FieldStats {
    fn note_number(&mut self, n: f64) {
        if n.is_finite() {
            self.min = Some(self.min.map_or(n, |m| m.min(n)));
            self.max = Some(self.max.map_or(n, |m| m.max(n)));
        }
    }

    /// One scalar value, as text.
    fn add(&mut self, kind: Kind, text: &str, file: u32) {
        self.seen.hit(file);
        *self.kinds.entry(kind).or_default() += 1;
        if matches!(kind, Kind::Int | Kind::Float | Kind::Token)
            && let Ok(n) = text.trim().parse::<f64>()
        {
            self.note_number(n);
        }
        if self.open {
            return;
        }
        if !kind.listable() {
            self.open = true;
            self.values.clear();
            return;
        }
        if !self.values.contains_key(text) && self.values.len() >= MAX_VALUES {
            self.open = true;
            self.values.clear();
            return;
        }
        self.values
            .entry(text.to_string())
            .or_insert_with(|| (kind, ValueStats::default()))
            .1
            .seen
            .hit(file);
    }

    /// A container value (object or array): only its kind is recorded.
    fn add_container(&mut self, kind: Kind, file: u32) {
        self.seen.hit(file);
        *self.kinds.entry(kind).or_default() += 1;
    }
}

/// Where a walk is: the root it started from and the package it reads.
#[derive(Clone, Copy)]
struct Origin<'a> {
    root: &'a str,
    file: u32,
}

#[derive(Debug, Default, Clone)]
struct NodeStats {
    seen: Seen,
    /// File kind of the root the object was found in (`#root.slide`, …).
    roots: BTreeMap<String, u64>,
    parents: BTreeMap<String, u64>,
    fields: BTreeMap<String, FieldStats>,
}

/// The census over every published package added so far.
#[derive(Debug, Default, Clone)]
pub struct Census {
    files: u32,
    skipped: u32,
    data_files: u64,
    file_errors: u64,
    nodes: BTreeMap<String, NodeStats>,
}

impl Census {
    /// An empty census.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Packages counted.
    #[must_use]
    pub fn files(&self) -> u32 {
        self.files
    }

    /// Zips skipped because they are not published packages.
    #[must_use]
    pub fn skipped(&self) -> u32 {
        self.skipped
    }

    /// Distinct object kinds seen.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Add one package. A zip without `html5/data/js/data.js` is skipped (not an error); bytes
    /// that are not a readable zip, or break the package limits, are an `Err` carrying no names.
    pub fn add_package(&mut self, zip_bytes: &[u8]) -> Result<(), String> {
        let pkg = Package::open(zip_bytes, &Limits::default()).map_err(|e| e.to_string())?;
        if pkg.find(&format!("{DATA_DIR}data.js")).is_none() {
            self.skipped = self.skipped.saturating_add(1);
            return Ok(());
        }
        let file = self.files;
        self.files = self.files.saturating_add(1);
        let caps = Caps::default();
        for name in pkg.paths() {
            let lower = name.to_ascii_lowercase();
            let Some(bytes) = pkg.get(name) else { continue };
            let single = |dir: &str| {
                lower
                    .strip_prefix(dir)
                    .filter(|f| f.ends_with(".js") && !f.contains('/'))
                    .map(str::to_string)
            };
            if let Some(stem) = single(DATA_DIR) {
                let (expect, cap) = match stem.as_str() {
                    "data.js" => ("data", caps.data),
                    "frame.js" => ("frame", caps.slide),
                    "paths.js" => ("paths", caps.paths),
                    _ => ("slide", caps.slide),
                };
                self.data_files = self.data_files.saturating_add(1);
                match decode_file(bytes, cap, expect) {
                    Some((kind, value)) => {
                        let root = format!("#root.{kind}");
                        self.walk_root(&value, &root, file);
                    }
                    None => self.file_errors = self.file_errors.saturating_add(1),
                }
            } else if let Some(stem) = single(CONTENT_DIR)
                && stem.ends_with("_captions.js")
            {
                self.data_files = self.data_files.saturating_add(1);
                match text_of(bytes, caps.slide).and_then(decode::provide_captions) {
                    Some((_, value)) => self.walk_root(&value, "#root.captions", file),
                    None => self.file_errors = self.file_errors.saturating_add(1),
                }
            }
        }
        Ok(())
    }

    fn walk_root(&mut self, value: &Value, root: &str, file: u32) {
        match value {
            Value::Object(o) => self.walk_object(o, root, None, false, Origin { root, file }, 0),
            // A root that is not an object has no fields to record.
            _ => {
                let node = self.node(root);
                node.seen.hit(file);
            }
        }
    }

    fn node(&mut self, key: &str) -> &mut NodeStats {
        let key = if self.nodes.contains_key(key) {
            key
        } else if self.nodes.len() >= MAX_NODES || key.len() > MAX_NODE_KEY {
            "#overflow"
        } else {
            key
        };
        self.nodes.entry(key.to_string()).or_default()
    }

    fn walk_object(
        &mut self,
        obj: &Map<String, Value>,
        key: &str,
        parent: Option<&str>,
        keyed: bool,
        at: Origin<'_>,
        depth: usize,
    ) {
        if depth > MAX_DEPTH {
            return;
        }
        let map = keyed || obj.len() >= MAP_KEYS || obj.keys().any(|k| !vocabulary_key(k));
        {
            let node = self.node(key);
            node.seen.hit(at.file);
            *node.roots.entry(at.root.to_string()).or_default() += 1;
            if let Some(p) = parent {
                *node.parents.entry(p.to_string()).or_default() += 1;
            }
        }
        for (k, v) in obj {
            let field = if map { "*" } else { k.as_str() };
            self.field_value(key, field, v, at, depth);
        }
    }

    /// One value of `field` on the node `key`.
    fn field_value(&mut self, key: &str, field: &str, v: &Value, at: Origin<'_>, depth: usize) {
        match v {
            Value::Object(o) => {
                self.node(key)
                    .fields
                    .entry(field.to_string())
                    .or_default()
                    .add_container(Kind::Object, at.file);
                let child = child_key(o, key, field);
                let keyed = KEYED_FIELDS.contains(&field);
                self.walk_object(o, &child, Some(key), keyed, at, depth + 1);
            }
            Value::Array(items) => {
                self.node(key)
                    .fields
                    .entry(field.to_string())
                    .or_default()
                    .add_container(Kind::Array, at.file);
                if depth < MAX_DEPTH {
                    for item in items {
                        self.field_value(key, field, item, at, depth + 1);
                    }
                }
            }
            scalar => {
                let (kind, text) = scalar_text(scalar);
                self.node(key)
                    .fields
                    .entry(field.to_string())
                    .or_default()
                    .add(kind, &text, at.file);
            }
        }
    }

    /// `counts` without the keys of nodes that are not listed.
    fn visible(&self, counts: &BTreeMap<String, u64>) -> BTreeMap<String, u64> {
        counts
            .iter()
            .filter(|(k, _)| {
                self.nodes.get(k.as_str()).map_or_else(
                    || !has_id_shaped_segment(k) && !id_like(k),
                    |n| name_listed(k, n.seen.files),
                )
            })
            .map(|(k, v)| (k.clone(), *v))
            .collect()
    }

    /// How many node kinds and fields are left out because their names look like ids.
    fn unlisted(&self) -> usize {
        self.nodes
            .iter()
            .map(|(k, n)| {
                if name_listed(k, n.seen.files) {
                    n.fields
                        .iter()
                        .filter(|(f, s)| !name_listed(f, s.seen.files))
                        .count()
                } else {
                    1
                }
            })
            .sum()
    }

    /// The census as JSON: every object kind with its counts, roots, parents and fields (kinds,
    /// numeric range and printable values).
    #[must_use]
    pub fn to_json(&self, min_files: usize) -> String {
        let min_files = u32::try_from(min_files.max(1)).unwrap_or(u32::MAX);
        let mut nodes = Map::new();
        for (name, n) in &self.nodes {
            if !name_listed(name, n.seen.files) {
                continue;
            }
            let mut fields = Map::new();
            for (f, s) in n
                .fields
                .iter()
                .filter(|(f, s)| name_listed(f, s.seen.files))
            {
                fields.insert(f.clone(), field_json(f, s, min_files));
            }
            nodes.insert(
                name.clone(),
                json!({
                    "count": n.seen.count,
                    "files": n.seen.files,
                    "roots": counts(&n.roots),
                    "parents": counts(&self.visible(&n.parents)),
                    "fields": fields,
                }),
            );
        }
        let out = json!({
            "packages": self.files,
            "skipped_zips": self.skipped,
            "data_files": self.data_files,
            "data_file_errors": self.file_errors,
            "names_not_listed": self.unlisted(),
            "min_files_for_values": min_files,
            "nodes": nodes,
        });
        serde_json::to_string_pretty(&out).unwrap_or_default() + "\n"
    }

    /// The census as a Markdown catalog, one section per object kind.
    #[must_use]
    pub fn to_markdown(&self, min_files: usize) -> String {
        let min_files = u32::try_from(min_files.max(1)).unwrap_or(u32::MAX);
        let mut out = String::new();
        out.push_str("# Published-package schema census\n\n");
        out.push_str(&format!(
            "Generated by `cargo xtask published-schema` from a local sample folder; do not edit \
             by hand. Counts say how often a thing was seen and in how many packages. Objects are \
             keyed by their `kind` (`#root.<file kind>` for the top of each data file, `#svg` for \
             SVG node trees, `<parent>.<field>` for objects without a kind, `*` for a field that \
             stands for a map keyed by ids). Values are listed only for short tokens seen in at \
             least {min_files} packages, on fields that do not hold names, text, ids, paths or \
             addresses; on enum-shaped fields (common values cover 90 % of uses) rarer values \
             are listed too, with their package count. `open` means the field has too many \
             distinct values to list. A field's seen count against its object's count shows \
             which fields each kind carries.\n\n"
        ));
        out.push_str(&format!(
            "Packages: {} ({} zips skipped). Data files: {} ({} not read). Object kinds: {}.\n",
            self.files,
            self.skipped,
            self.data_files,
            self.file_errors,
            self.nodes.len()
        ));
        out.push_str(&format!(
            "Names not listed (look like ids, seen in one package): {}.\n",
            self.unlisted()
        ));
        for (name, n) in &self.nodes {
            if !name_listed(name, n.seen.files) {
                continue;
            }
            out.push_str(&format!(
                "\n## `{name}`\n\nSeen {} times in {} packages. Roots: {}.\n",
                n.seen.count,
                n.seen.files,
                list(&n.roots, 8)
            ));
            if !n.parents.is_empty() {
                out.push_str(&format!(
                    "Parents: {}.\n",
                    list(&self.visible(&n.parents), 12)
                ));
            }
            if n.fields.is_empty() {
                continue;
            }
            out.push_str("\n| Field | Seen | Kinds | Values |\n|---|---|---|---|\n");
            for (f, s) in n
                .fields
                .iter()
                .filter(|(f, s)| name_listed(f, s.seen.files))
            {
                let shown = shown_values(f, s, min_files);
                out.push_str(&format!(
                    "| `{f}` | {} ({} pkg.) | {} | {} |\n",
                    s.seen.count,
                    s.seen.files,
                    kinds(s),
                    values_cell(s, &shown)
                ));
            }
        }
        out
    }
}

/// The key of the node an object value becomes.
fn child_key(o: &Map<String, Value>, parent: &str, field: &str) -> String {
    if o.get("nodeType").is_some_and(Value::is_string) {
        return "#svg".to_string();
    }
    match o.get("kind") {
        Some(Value::String(k)) if vocabulary_key(k) => k.clone(),
        Some(Value::String(_)) => "#other".to_string(),
        _ => format!("{parent}.{field}"),
    }
}

/// A scalar's kind and the text it is tracked by.
fn scalar_text(v: &Value) -> (Kind, String) {
    match v {
        Value::Null => (Kind::Null, "null".to_string()),
        Value::Bool(b) => (Kind::Bool, b.to_string()),
        Value::Number(n) => {
            let kind = if n.is_i64() || n.is_u64() {
                Kind::Int
            } else {
                Kind::Float
            };
            (kind, n.to_string())
        }
        Value::String(s) => (classify_str(s), s.trim().to_string()),
        // Containers never reach here.
        Value::Object(_) => (Kind::Object, String::new()),
        Value::Array(_) => (Kind::Array, String::new()),
    }
}

fn counts(map: &BTreeMap<String, u64>) -> Value {
    Value::Object(map.iter().map(|(k, v)| (k.clone(), json!(v))).collect())
}

fn list(map: &BTreeMap<String, u64>, max: usize) -> String {
    let mut v: Vec<(&String, &u64)> = map.iter().collect();
    v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let mut parts: Vec<String> = v
        .iter()
        .take(max)
        .map(|(k, n)| format!("`{}` {n}", k.replace('`', "")))
        .collect();
    if v.len() > max {
        parts.push(format!("… {} more", v.len() - max));
    }
    parts.join(", ")
}

type Shown<'a> = Vec<(&'a String, &'a ValueStats, bool)>;

/// Values that may be printed, in order of frequency, and whether each is rare (seen in fewer
/// than `min_files` packages). Rare values print only on enum-shaped fields: ones where the
/// common values cover at least 90 % of occurrences, so the rare ones are more of the same
/// vocabulary.
fn shown_values<'a>(field: &str, f: &'a FieldStats, min_files: u32) -> Shown<'a> {
    if f.open || private_field(field) {
        return Vec::new();
    }
    let common: u64 = f
        .values
        .values()
        .filter(|(_, s)| s.seen.files >= min_files)
        .map(|(_, s)| s.seen.count)
        .sum();
    let enum_shaped = common.saturating_mul(10) >= f.seen.count.saturating_mul(9);
    let distinct = f.values.len();
    let mut v: Shown<'a> = f
        .values
        .iter()
        .map(|(k, (kind, s))| (k, kind, s, s.seen.files < min_files))
        .filter(|(v, kind, s, rare)| {
            !id_like(v)
                && printable(**kind, v, distinct)
                // A word one author typed, or an id with no digit, shows up in one package only.
                && (**kind != Kind::Token || s.seen.files >= MIN_TOKEN_PACKAGES)
                && (!rare || (enum_shaped && vocabulary(**kind, v)))
        })
        .map(|(k, _, s, rare)| (k, s, rare))
        .collect();
    v.sort_by(|a, b| b.1.seen.count.cmp(&a.1.seen.count).then(a.0.cmp(b.0)));
    v
}

fn kinds(f: &FieldStats) -> String {
    let k: Vec<&str> = f.kinds.keys().map(|k| k.label()).collect();
    let mut s = k.join(", ");
    if let (Some(lo), Some(hi)) = (f.min, f.max) {
        s.push_str(&format!(" [{lo} … {hi}]"));
    }
    s
}

fn values_cell(f: &FieldStats, shown: &Shown<'_>) -> String {
    if f.open {
        return "open".to_string();
    }
    let hidden = f.values.len().saturating_sub(shown.len());
    let mut parts: Vec<String> = shown
        .iter()
        .map(|(v, s, rare)| {
            let v = if v.is_empty() { "\"\"" } else { v.as_str() };
            let v = v.replace('|', "\\|");
            if *rare {
                format!("`{v}` {} ({} pkg.)", s.seen.count, s.seen.files)
            } else {
                format!("`{v}` {}", s.seen.count)
            }
        })
        .collect();
    if hidden > 0 {
        parts.push(format!("{hidden} not listed"));
    }
    parts.join(", ")
}

fn field_json(field: &str, f: &FieldStats, min_files: u32) -> Value {
    let shown = shown_values(field, f, min_files);
    let mut o = json!({
        "count": f.seen.count,
        "files": f.seen.files,
        "kinds": Value::Object(f.kinds.iter().map(|(k, n)| (k.label().to_string(), json!(n))).collect()),
    });
    if let (Some(lo), Some(hi)) = (f.min, f.max) {
        o["min"] = json!(lo);
        o["max"] = json!(hi);
    }
    if f.open {
        o["open"] = json!(true);
    } else {
        let mut values = Map::new();
        for (v, s, _) in &shown {
            values.insert(
                (*v).clone(),
                json!({ "count": s.seen.count, "files": s.seen.files }),
            );
        }
        o["values"] = Value::Object(values);
        let hidden = f.values.len().saturating_sub(shown.len());
        if hidden > 0 {
            o["values_not_listed"] = json!(hidden);
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::{Census, Kind, classify_str, id_like, private_field, vocabulary_key};
    use crate::tests::zip;

    fn enc(kind: &str, json: &str) -> Vec<u8> {
        format!(
            "window.globalProvideData('{kind}', '{}');",
            json.replace('\\', "\\\\").replace('\'', "\\'")
        )
        .into_bytes()
    }

    fn package(slide: &str) -> Vec<u8> {
        zip(&[
            (
                "html5/data/js/data.js",
                &enc("data", r#"{"scenes":[],"title":"Secret title"}"#),
            ),
            ("html5/data/js/5kNFm3h9uun.js", &enc("slide", slide)),
            ("html5/lib/scripts/player.js", b"SECRETPLAYER"),
        ])
    }

    #[test]
    fn values_are_classified_by_kind() {
        assert_eq!(classify_str(""), Kind::Empty);
        assert_eq!(classify_str("onrelease"), Kind::Token);
        assert_eq!(classify_str("#FFAA00"), Kind::Color);
        assert_eq!(classify_str("5kNFm3h9uun"), Kind::Id);
        assert_eq!(classify_str("txt__default_5kNFm3h9uun"), Kind::Id);
        assert_eq!(classify_str("story_content/x.png"), Kind::Path);
        assert_eq!(classify_str("<p>x</p>"), Kind::Markup);
        assert_eq!(classify_str("Hello there"), Kind::Text);
        assert!(!id_like("ActGrpOnSubmit"));
        assert!(!id_like("Scene1"));
    }

    #[test]
    fn names_ids_and_text_stay_private() {
        for f in ["title", "lmsId", "linkId", "id", "altText", "*", "vartext"] {
            assert!(private_field(f), "{f}");
        }
        for f in ["kind", "type", "status", "width", "justification"] {
            assert!(!private_field(f), "{f}");
        }
        assert!(vocabulary_key("slideLayers"));
        assert!(!vocabulary_key("5kNFm3h9uun"));
        assert!(!vocabulary_key("My Title"));
    }

    #[test]
    fn a_package_is_counted_and_other_zips_are_skipped() {
        let mut c = Census::new();
        assert!(c.add_package(b"not a zip").is_err());
        c.add_package(&zip(&[("a.txt", b"x")])).unwrap();
        assert_eq!((c.files(), c.skipped()), (0, 1));
        c.add_package(&package(r#"{"title":"x"}"#)).unwrap();
        assert_eq!(c.files(), 1);
        let md = c.to_markdown(1);
        assert!(md.contains("## `#root.slide`"), "{md}");
        assert!(md.contains("## `#root.data`"), "{md}");
    }

    #[test]
    fn enum_values_need_packages_and_content_never_prints() {
        let mut c = Census::new();
        let slide = |kind: &str| {
            format!(
                r#"{{"title":"Private words","objects":[{{"kind":"{kind}","accType":"text","name":"Same","width":12}},{{"kind":"button","accType":"text","name":"Same"}}]}}"#
            )
        };
        for kind in ["vectorshape", "vectorshape", "vectorshape"] {
            c.add_package(&package(&slide(kind))).unwrap();
        }
        c.add_package(&package(&slide("onlyhere"))).unwrap();
        let md = c.to_markdown(3);
        let json = c.to_json(3);
        assert!(md.contains("## `vectorshape`"), "{md}");
        assert!(md.contains("`text` 4"), "{md}");
        // A kind seen in one package is a section (it is vocabulary) but no value is a secret.
        for all in [&md, &json] {
            assert!(!all.contains("Private words"), "{all}");
            assert!(!all.contains("Secret title"), "{all}");
            assert!(!all.contains("Same"), "{all}");
            assert!(!all.contains("5kNFm3h9uun"), "{all}");
            assert!(!all.contains("SECRETPLAYER"), "{all}");
        }
        // The slide's `objects` array of kind-tagged objects links to the kind nodes.
        assert!(json.contains("\"#root.slide\""), "{json}");
    }

    #[test]
    fn all_letter_ids_and_single_words_never_print() {
        let mut c = Census::new();
        // Two packages; ids differ, vocabulary repeats. The ids have no digit, so only their
        // shape and the one-package rule keep them out.
        for (id, word) in [("QwErTyUiOpA", "Banana"), ("ZxCvBnMaSdF", "Cherry")] {
            let slide = format!(
                r#"{{"holder":{{"{id}":{{"kind":"{id}","tag":"{id}","mood":"{word}","answer":"{word}","type":"shared"}}}},"other":{{"type":"shared"}}}}"#
            );
            c.add_package(&package(&slide)).unwrap();
        }
        let all = c.to_markdown(1) + &c.to_json(1);
        for secret in ["QwErTyUiOpA", "ZxCvBnMaSdF", "Banana", "Cherry"] {
            assert!(!all.contains(secret), "{secret}: {all}");
        }
        // Shared vocabulary still prints.
        assert!(all.contains("`shared`"), "{all}");
        assert!(super::id_shaped("QwErTyUiOpA"));
        assert!(!super::id_shaped("slide"));
        for f in [
            "answer", "option", "face", "lmstext", "choiceid", "label", "caption",
        ] {
            assert!(private_field(f), "{f}");
        }
    }

    #[test]
    fn unknown_parents_and_odd_separators_do_not_leak() {
        use std::collections::BTreeMap;
        let mut c = Census::new();
        // A parent key that is not a node (the node table overflowed) and carries an id.
        let mut parents = BTreeMap::new();
        parents.insert("QwErTyUiOpA.field".to_string(), 1);
        parents.insert("5kNFm3h9uun".to_string(), 1);
        parents.insert("vectorshape".to_string(), 1);
        let shown = c.visible(&parents);
        assert_eq!(shown.keys().collect::<Vec<_>>(), ["vectorshape"]);
        // Separators other than `.` do not hide an id-shaped run.
        for name in [
            "foo_5kNFm3h9uunX",
            "a-AbCdEfGhIjK",
            "x:QwErTyUiOpAz",
            "#root.QwErTyUiOpAzB",
        ] {
            assert!(!super::name_listed(name, 1), "{name}");
            assert!(super::name_listed(name, 2), "{name}");
        }
        assert!(super::name_listed("slide", 1));
        assert!(super::name_listed("#root.slide", 1));
        // End to end: such a field name stays out of both outputs.
        for id in ["AbCdEfGhIjK", "ZxCvBnMaSdF"] {
            c.add_package(&package(&format!(r#"{{"a-{id}":1,"b_{id}x":2}}"#)))
                .unwrap();
        }
        let all = c.to_markdown(1) + &c.to_json(1);
        assert!(
            !all.contains("AbCdEfGhIjK") && !all.contains("ZxCvBnMaSdF"),
            "{all}"
        );
    }

    #[test]
    fn id_keyed_maps_fold_into_one_field() {
        let mut c = Census::new();
        c.add_package(&package(
            r#"{"map":{"5kNFm3h9uun":{"kind":"a"},"6defRt9XQEP":{"kind":"a"}},"nodes":[{"nodeType":"g","children":[{"nodeType":"path"}]}]}"#,
        ))
        .unwrap();
        let all = c.to_markdown(1) + &c.to_json(1);
        assert!(!all.contains("5kNFm3h9uun"), "{all}");
        assert!(!all.contains("6defRt9XQEP"), "{all}");
        assert!(all.contains("`*`"), "{all}");
        assert!(all.contains("## `#svg`"), "{all}");
    }

    #[test]
    fn hostile_depth_and_widths_are_bounded() {
        let mut c = Census::new();
        let deep = format!("{}1{}", r#"{"a":"#.repeat(90), "}".repeat(90));
        c.add_package(&package(&deep)).unwrap();
        let wide: String = (0..200)
            .map(|i| format!("\"k{i}\":{i}"))
            .collect::<Vec<_>>()
            .join(",");
        c.add_package(&package(&format!("{{{wide}}}"))).unwrap();
        assert!(c.node_count() > 1);
        // 200 keys make a map: one folded field, not 200.
        assert!(!c.to_markdown(1).contains("`k150`"));
    }
}
