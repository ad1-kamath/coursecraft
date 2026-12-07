//! Objects of one published layer (M78 Task 4): kinds, places, text, pictures, shapes, groups,
//! scroll areas and media. Timeline, states and animations are applied by
//! [`super::timeline::apply`] before the final check.
//!
//! Positions inside a group or scroll area are relative to it, so the walk adds the parents'
//! offsets. CourseCraft groups do not nest: every object under an outermost group carries its id
//! ([`GroupCx`] records the inner ones). Every published object, nested ones included, counts
//! against [`MAX_OBJECTS_PER_SLIDE`].

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::course::{Build, GroupCx, MAX_UNKNOWN_KINDS, SlideCx};
use super::limits::MAX_OBJECTS_PER_SLIDE;
use super::shapes::{self, Plain};
use super::text::{self, RichText};
use super::timeline;

/// Deepest nesting of groups and scroll areas read.
const MAX_NESTING: usize = 32;
/// Largest position or size kept, in pixels.
const MAX_POS: f64 = 100_000.0;
/// Longest object name kept, in characters.
const MAX_NAME_CHARS: usize = 200;
/// Longest picture alternative text kept, in characters.
const MAX_ALT_CHARS: usize = 2_000;
/// Longest scroll area content, in pixels (the model's limit).
const MAX_CONTENT_HEIGHT: f64 = 20_000.0;
/// Most audio clips read from one layer.
const MAX_AUDIO: usize = 1_000;
/// Longest unknown kind name quoted in a note.
const MAX_KIND_CHARS: usize = 40;

/// The course objects of one published layer (`slidelayer`), bottom to top.
///
/// Called once per layer, base layer first, after every layer id of the slide is claimed in
/// `b.at`. Objects claim their ids with `b.at.claim` (a child of a group is also mapped under
/// its dotted path `<group id>.<object id>`), keep media with `b.keep_asset`, count what they
/// leave out with `b.at.left_out`, and stop at [`MAX_OBJECTS_PER_SLIDE`].
pub(crate) fn layer_objects(b: &mut Build<'_, '_>, layer: &Value) -> Vec<Value> {
    let walk = Walk {
        layer,
        shown: shown_ids(layer),
    };
    let groups_from = b.at.groups.len();
    let mut out = Vec::new();
    let list = layer
        .get("objects")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    walk.list(b, list, &Place::default(), &mut out);
    let audio = layer
        .get("audiolib")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    for (i, entry) in audio.iter().enumerate() {
        if i >= MAX_AUDIO || b.at.objects >= MAX_OBJECTS_PER_SLIDE {
            b.at.left_out("objects past the limit of 4,000 per slide", audio.len() - i);
            break;
        }
        b.at.objects += 1;
        if let Some(o) = b.audio_object(entry, layer) {
            out.push(o);
        }
    }
    single_member_groups(b, groups_from, &mut out);
    timeline::apply(b, layer, &mut out, groups_from);
    let dropped = prune(&mut out, |o| {
        serde_json::from_value::<coursecraft_course::Object>(o.clone()).is_ok()
    });
    b.at.left_out("objects that could not be converted", dropped.len());
    forget(&mut b.at, &dropped);
    // A group record needs a member on the layer.
    b.at.group_records.retain(|r| {
        let id = r.get("id").and_then(Value::as_str);
        out.iter()
            .any(|o| id.is_some() && o.get("group").and_then(Value::as_str) == id)
    });
    out
}

/// Drop the objects `keep` refuses; give their ids. Objects that scrolled in a dropped panel
/// become free.
fn prune(out: &mut Vec<Value>, keep: impl Fn(&Value) -> bool) -> HashSet<String> {
    let mut dropped = HashSet::new();
    out.retain(|o| {
        let ok = keep(o);
        if !ok && let Some(id) = o.get("id").and_then(Value::as_str) {
            dropped.insert(id.to_owned());
        }
        ok
    });
    if !dropped.is_empty() {
        for o in out.iter_mut() {
            if let Value::Object(m) = o
                && m.get("panel")
                    .and_then(Value::as_str)
                    .is_some_and(|p| dropped.contains(p))
            {
                m.remove("panel");
            }
        }
    }
    dropped
}

/// Forget the course ids `dropped` in the slide's maps, group records and companions, so later
/// steps never name a missing object.
fn forget(at: &mut SlideCx, dropped: &HashSet<String>) {
    if dropped.is_empty() {
        return;
    }
    at.ids.retain(|_, id| !dropped.contains(id));
    for g in &mut at.groups {
        g.members.retain(|m| !dropped.contains(m));
    }
    at.companions
        .retain(|owner, text| !dropped.contains(owner) && !dropped.contains(text));
}

/// What the walk of one layer shares.
struct Walk<'l> {
    layer: &'l Value,
    /// Object references (`objRef.value`) that a timeline tick of the layer shows, whole and as
    /// their last dotted part.
    shown: HashSet<String>,
}

/// Where a list of objects sits.
#[derive(Clone, Debug, Default)]
struct Place {
    /// The offset of the list's `(0, 0)` on the slide.
    dx: f64,
    dy: f64,
    /// The course group its objects join (the outermost group's).
    group: Option<String>,
    /// The scroll panel its objects scroll in.
    panel: Option<String>,
    /// Dotted published ids of the groups above, `""` at the top.
    path: String,
    depth: usize,
}

/// A published object's box on the slide: `(x, y, w, h)`.
type Frame = (f64, f64, f64, f64);

impl Walk<'_> {
    /// Build `list` into `out`; give the course ids of its direct items (objects and groups).
    fn list(
        &self,
        b: &mut Build<'_, '_>,
        list: &[Value],
        place: &Place,
        out: &mut Vec<Value>,
    ) -> Vec<String> {
        let mut members = Vec::new();
        for o in list.iter().filter(|o| o.is_object()) {
            if b.at.objects >= MAX_OBJECTS_PER_SLIDE {
                b.at.left_out(
                    "objects past the limit of 4,000 per slide",
                    count_tree(o, 0),
                );
                continue;
            }
            b.at.objects += 1;
            let kind = o.get("kind").and_then(Value::as_str).unwrap_or("");
            let start = out.len();
            match kind {
                "vectorshape" => self.vector(b, o, place, out),
                "svgimage" => self.svg_image(b, o, place, out),
                "video" => self.video(b, o, place, out),
                "audio" => {
                    if let Some(a) = b.audio_object(o, self.layer) {
                        out.push(a);
                    }
                }
                "objgroup" | "stategroup" | "shufflegroup" => {
                    if let Some(id) = self.group(b, o, kind, place, out) {
                        members.push(id);
                    }
                    continue;
                }
                "scrollarea" => {
                    members.extend(self.scroll_area(b, o, place, out));
                    continue;
                }
                "table" => b.at.left_out("tables", 1),
                "button" => b.at.left_out("player prompt buttons", 1),
                other => unknown_kind(b, other),
            }
            members.extend(
                out[start..]
                    .iter()
                    .filter_map(|v| v.get("id").and_then(Value::as_str).map(str::to_owned)),
            );
        }
        members
    }

    /// Whether `o` is a helper: zero width or height, and no timeline tick shows it.
    fn helper(&self, o: &Value, place: &Place) -> bool {
        let side = |k: &str| o.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
        let zero =
            side("width").is_none_or(|w| w <= 0.0) || side("height").is_none_or(|h| h <= 0.0);
        if !zero {
            return false;
        }
        let Some(id) = published_id(o) else {
            return true;
        };
        let dotted = format!("{}.{id}", place.path);
        !(self.shown.contains(id) || self.shown.contains(&dotted))
    }

    /// A `vectorshape`: a picture, a text box, a plain shape or a drawing written out as SVG.
    fn vector(&self, b: &mut Build<'_, '_>, o: &Value, place: &Place, out: &mut Vec<Value>) {
        if self.helper(o, place) {
            return;
        }
        let frame = geometry(o, place);
        let data = o.get("data");
        let vector = data.and_then(|d| d.get("vectorData"));
        let name = vector
            .and_then(|v| v.get("altText"))
            .and_then(Value::as_str)
            .and_then(usable_name);
        let entry = text::own_entry(o);
        let rich = entry
            .and_then(|e| text::rich(e, b.published.paths.as_ref(), &b.vars))
            .filter(|t| !t.is_blank());
        let description = text::hidden_text(o);
        let html5 = data.and_then(|d| d.get("html5data")).and_then(local_box);
        let node = shapes::node(b.published.paths.as_ref(), vector.and_then(|v| v.get("pr")));

        // A picture (`imagelib`): the first entry is the normal state's.
        if let Some(img) = o
            .get("imagelib")
            .and_then(Value::as_array)
            .and_then(|l| l.iter().find(|i| i.is_object()))
        {
            let Some(src) = img.get("assetId").and_then(|a| b.keep_asset(a)) else {
                b.at.left_out("pictures whose file is missing", 1);
                if let (Some(t), Some(e)) = (&rich, entry) {
                    let id = b.at.claim(published_id(o), "text");
                    out.push(text_object(b, o, place, &id, name.as_deref(), t, e, frame));
                }
                return;
            };
            let alt = [img.get("altText"), vector.and_then(|v| v.get("altText"))]
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .find_map(usable_alt)
                .unwrap_or_default();
            let mut kind = json!({ "type": "image", "src": src, "alt": alt });
            let pr = vector.and_then(|v| v.get("pr"));
            if node.is_some_and(|n| b.shape_cache.ellipse(pr, n)) {
                kind["shape"] = json!("ellipse");
            }
            let pic = match html5 {
                Some((hx, hy, hw, hh)) if hw > 0.0 && hh > 0.0 => {
                    (frame.0 + hx, frame.1 + hy, hw, hh)
                }
                _ => frame,
            };
            let id = b.at.claim(published_id(o), "image");
            let mut obj = envelope(b, o, place, &id, name.as_deref(), kind, pic);
            put_description(&mut obj, description);
            out.push(Value::Object(obj));
            self.companion(b, o, place, &id, rich.as_ref(), entry, frame, out);
            return;
        }

        let Some(node) = node else {
            match (&rich, entry) {
                (Some(t), Some(e)) => {
                    let id = b.at.claim(published_id(o), "text");
                    let mut obj = text_object(b, o, place, &id, name.as_deref(), t, e, frame);
                    put_description_value(&mut obj, description);
                    out.push(obj);
                }
                _ => b.at.left_out("shapes whose drawing is missing", 1),
            }
            return;
        };
        let plain = b.shape_cache.plain(vector.and_then(|v| v.get("pr")), node);
        match plain {
            Some(p) if p.visible() || (rich.is_none() && !p.contours.is_empty()) => {
                let id = b.at.claim(published_id(o), "shape");
                let (kind, drawn) = plain_object(&p, frame, rich.as_ref().zip(entry));
                let mut obj = envelope(b, o, place, &id, name.as_deref(), kind, drawn);
                if let Some(s) = p.shadow.clone().filter(|_| p.visible()) {
                    obj.insert("shadow".into(), s);
                }
                put_description(&mut obj, description);
                out.push(Value::Object(obj));
            }
            // Nothing drawn: the text alone, if any.
            Some(_) => {
                if let (Some(t), Some(e)) = (&rich, entry) {
                    let id = b.at.claim(published_id(o), "text");
                    let mut obj = text_object(b, o, place, &id, name.as_deref(), t, e, frame);
                    put_description_value(&mut obj, description);
                    out.push(obj);
                }
            }
            None => {
                let pr = vector.and_then(|v| v.get("pr"));
                let Some((kind, drawn)) =
                    svg_picture(b, node, pr, frame, html5, description.clone())
                else {
                    b.at.left_out("vector shapes that could not be drawn", 1);
                    return;
                };
                let id = b.at.claim(published_id(o), "shape");
                let mut obj = envelope(b, o, place, &id, name.as_deref(), kind, drawn);
                put_description(&mut obj, description);
                out.push(Value::Object(obj));
                self.companion(b, o, place, &id, rich.as_ref(), entry, frame, out);
            }
        }
    }

    /// The text of a picture or SVG drawing as its own text object on top.
    #[allow(clippy::too_many_arguments)]
    fn companion(
        &self,
        b: &mut Build<'_, '_>,
        o: &Value,
        place: &Place,
        owner: &str,
        rich: Option<&RichText>,
        entry: Option<&Value>,
        frame: Frame,
        out: &mut Vec<Value>,
    ) {
        let (Some(t), Some(e)) = (rich, entry) else {
            return;
        };
        let id = b.at.claim(None, &format!("{owner}-text"));
        let mut obj = text_object(b, o, place, &id, None, t, e, frame);
        // The text turns and fades with its drawing; only the name stays on the drawing.
        if let Value::Object(m) = &mut obj {
            m.remove("name");
        }
        b.at.companions.insert(owner.to_owned(), id);
        out.push(obj);
    }

    /// An `svgimage`: a picture whose file is an SVG asset.
    fn svg_image(&self, b: &mut Build<'_, '_>, o: &Value, place: &Place, out: &mut Vec<Value>) {
        if self.helper(o, place) {
            return;
        }
        let img = o.get("data").and_then(|d| d.get("imagedata"));
        let asset = img.and_then(|i| i.get("assetId"));
        let jssvg = asset
            .and_then(|a| b.asset(a))
            .and_then(|a| a.get("jsType"))
            .and_then(Value::as_str)
            == Some("jssvg");
        let src = match asset {
            Some(a) if jssvg => b.svg_asset(a),
            Some(a) => b.keep_asset(a),
            None => None,
        };
        if src.is_none() && jssvg {
            return;
        }
        let Some(src) = src else {
            b.at.left_out("pictures whose file is missing", 1);
            return;
        };
        let alt = img
            .and_then(|i| i.get("altText"))
            .and_then(Value::as_str)
            .and_then(usable_alt)
            .unwrap_or_default();
        let id = b.at.claim(published_id(o), "image");
        let kind = json!({ "type": "image", "src": src, "alt": alt });
        let obj = envelope(b, o, place, &id, None, kind, geometry(o, place));
        out.push(Value::Object(obj));
    }

    /// A `video`.
    fn video(&self, b: &mut Build<'_, '_>, o: &Value, place: &Place, out: &mut Vec<Value>) {
        if self.helper(o, place) {
            return;
        }
        let Some(kind) = b.video_kind(o) else {
            b.at.left_out("videos whose file is missing", 1);
            return;
        };
        let id = b.at.claim(published_id(o), "video");
        let name = o
            .get("data")
            .and_then(|d| d.get("videodata"))
            .and_then(|v| v.get("altText"))
            .and_then(Value::as_str)
            .and_then(usable_name);
        let obj = envelope(b, o, place, &id, name.as_deref(), kind, geometry(o, place));
        out.push(Value::Object(obj));
    }

    /// A group: its objects join the outermost group. Gives the group's course id.
    fn group(
        &self,
        b: &mut Build<'_, '_>,
        o: &Value,
        kind: &str,
        place: &Place,
        out: &mut Vec<Value>,
    ) -> Option<String> {
        let children = o
            .get("objects")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        if place.depth >= MAX_NESTING {
            let n: usize = children.iter().map(|c| count_tree(c, 0)).sum();
            b.at.left_out("objects nested too deep", n);
            return None;
        }
        let pid = published_id(o);
        let id = b.at.claim(pid, "group");
        register_path(b, place, pid, &id);
        if pid.is_some() {
            b.at.sources.insert(id.clone(), dotted(&place.path, pid));
        }
        if kind == "shufflegroup" && o.get("shuffle").and_then(Value::as_bool) == Some(true) {
            b.at.left_out(
                "random orders of answer choices (the choices keep their order)",
                1,
            );
        }
        let (x, y, _, _) = geometry(o, place);
        let inner = Place {
            dx: x,
            dy: y,
            group: place.group.clone().or_else(|| Some(id.clone())),
            panel: place.panel.clone(),
            path: dotted(&place.path, pid),
            depth: place.depth + 1,
        };
        let members = self.list(b, children, &inner, out);
        b.at.groups.push(GroupCx {
            id: id.clone(),
            kind: kind.to_owned(),
            members,
            course_group: inner.group,
        });
        Some(id)
    }

    /// A `scrollarea`: its frame drawing, the scrolling panel, then its objects inside it.
    fn scroll_area(
        &self,
        b: &mut Build<'_, '_>,
        o: &Value,
        place: &Place,
        out: &mut Vec<Value>,
    ) -> Vec<String> {
        let children = o
            .get("objects")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let pid = published_id(o);
        let (x, y, w, h) = geometry(o, place);
        if place.depth >= MAX_NESTING {
            let n: usize = children.iter().map(|c| count_tree(c, 0)).sum();
            b.at.left_out("objects nested too deep", n);
            return Vec::new();
        }
        let mut members = Vec::new();
        let mut inner = Place {
            dx: x,
            dy: y,
            group: place.group.clone(),
            panel: place.panel.clone(),
            path: dotted(&place.path, pid),
            depth: place.depth + 1,
        };
        if place.panel.is_some() {
            // A panel cannot sit in a panel: the objects scroll in the outer one.
            b.at.left_out("scroll areas inside scroll areas", 1);
            members.extend(self.list(b, children, &inner, out));
            return members;
        }
        let id = b.at.claim(pid, "panel");
        register_path(b, place, pid, &id);
        // The frame Storyline draws around the area.
        let bg = o.get("background").and_then(|g| g.get("vectorData"));
        if let Some(node) = shapes::node(b.published.paths.as_ref(), bg.and_then(|v| v.get("pr"))) {
            let drawn = match b.shape_cache.plain(bg.and_then(|v| v.get("pr")), node) {
                Some(p) if p.visible() => Some(plain_object(&p, (x, y, w, h), None)),
                Some(_) => None,
                None => svg_picture(
                    b,
                    node,
                    bg.and_then(|v| v.get("pr")),
                    (x, y, w, h),
                    None,
                    None,
                ),
            };
            if let Some((kind, frame)) = drawn {
                let fid = b.at.claim(None, &format!("{id}-frame"));
                let obj = envelope(b, o, place, &fid, None, kind, frame);
                members.push(fid);
                out.push(Value::Object(obj));
            }
        }
        let content = o
            .get("contentheight")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite())
            .unwrap_or(h);
        let h = h.min(MAX_CONTENT_HEIGHT);
        let content = content.max(h).min(MAX_CONTENT_HEIGHT).round();
        let kind = json!({ "type": "scroll_panel", "content_height": content });
        let obj = envelope(b, o, place, &id, None, kind, (x, y, w, h));
        out.push(Value::Object(obj));
        members.push(id.clone());
        inner.panel = Some(id);
        members.extend(self.list(b, children, &inner, out));
        members
    }
}

/// A plain drawing as a `shape` (a rectangle) or `path` kind, with its text inside, and the
/// frame it is drawn in. The frame holds both the object's box and the drawing.
fn plain_object(p: &Plain, frame: Frame, text: Option<(&RichText, &Value)>) -> (Value, Frame) {
    let (x, y, w, h) = frame;
    let drawn = match p.rectangle() {
        Some((rx, ry, rw, rh)) => (x + rx, y + ry, rw, rh),
        None => match shapes::bounds(&p.contours) {
            Some((x0, y0, x1, y1)) => {
                let (l, t) = ((x + x0).min(x), (y + y0).min(y));
                let (r, bt) = ((x + x1).max(x + w), (y + y1).max(y + h));
                (l, t, r - l, bt - t)
            }
            None => frame,
        },
    };
    let mut kind = shapes::plain_kind(p, drawn, (x, y));
    if let Some((t, entry)) = text {
        let fields = t.fields(entry, drawn.2, drawn.3, (x - drawn.0, y - drawn.1));
        kind["text"] = Value::Object(fields);
    }
    (kind, drawn)
}

/// A drawing written out as an SVG file: the image kind and its frame (the object's box joined
/// with the drawing's bounds `html5`, both relative to the object).
pub(crate) fn svg_picture(
    b: &mut Build<'_, '_>,
    node: &Value,
    pr: Option<&Value>,
    frame: Frame,
    html5: Option<Frame>,
    alt: Option<String>,
) -> Option<(Value, Frame)> {
    let (x, y, w, h) = frame;
    let (mut l, mut t, mut r, mut bt) = (0.0f64, 0.0f64, w, h);
    if let Some((hx, hy, hw, hh)) = html5.filter(|v| v.2 > 0.0 && v.3 > 0.0) {
        l = l.min(hx);
        t = t.min(hy);
        r = r.max(hx + hw);
        bt = bt.max(hy + hh);
    }
    let (vw, vh) = (r - l, bt - t);
    if vw <= 0.0 || vh <= 0.0 {
        return None;
    }
    // One file per drawing and view: everything that changes the output is in the key.
    let key = shapes::pr_key(pr).map(|(lib, i)| format!("{lib}-{i}-{l:.3}-{t:.3}-{vw:.3}-{vh:.3}"));
    let src = match key.as_deref().and_then(|k| b.shape_cache.svg_src(k)) {
        Some(known) => known.clone(),
        None => {
            let src = new_svg(b, node, pr, (l, t, vw, vh));
            if let Some(k) = key {
                b.shape_cache.remember_svg(k, src.clone());
            }
            src
        }
    }?;
    let kind = json!({ "type": "image", "src": src, "alt": alt.unwrap_or_default() });
    Some((kind, (x + l, y + t, vw, vh)))
}

/// Write the drawing `node` as an SVG file showing `view`, within the import's SVG budget. The
/// file name holds a hash of the text, so different views never share a file.
fn new_svg(b: &mut Build<'_, '_>, node: &Value, pr: Option<&Value>, view: Frame) -> Option<String> {
    if b.shape_cache.work >= shapes::MAX_SVG_WORK {
        if !b.shape_cache.over_noted {
            b.shape_cache.over_noted = true;
            b.note(
                "The vector shapes written as pictures reached the import limit, so the rest were left out."
                    .to_owned(),
            );
        }
        return None;
    }
    let svg = shapes::svg_document(node, view)?;
    b.shape_cache.work = b.shape_cache.work.saturating_add(svg.len());
    let (lib, i) = shapes::pr_key(pr).unwrap_or_else(|| ("x".to_owned(), 0));
    let lib: String = lib
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(16)
        .collect();
    let name = format!("shapes/{lib}-{i}-{:016x}.svg", shapes::hash(&svg));
    b.keep_svg(&name, &svg)
}

/// A text object for `t` (from the `textdata` `entry`) in the object's box `frame`.
#[allow(clippy::too_many_arguments)]
fn text_object(
    b: &mut Build<'_, '_>,
    o: &Value,
    place: &Place,
    id: &str,
    name: Option<&str>,
    t: &RichText,
    entry: &Value,
    frame: Frame,
) -> Value {
    let mut kind = t.fields(entry, frame.2, frame.3, (0.0, 0.0));
    kind.insert("type".into(), json!("text"));
    Value::Object(envelope(b, o, place, id, name, Value::Object(kind), frame))
}

/// The fields every object has: id, name, kind, frame, rotation, opacity, group and panel.
fn envelope(
    b: &mut Build<'_, '_>,
    o: &Value,
    place: &Place,
    id: &str,
    name: Option<&str>,
    kind: Value,
    (x, y, w, h): Frame,
) -> Map<String, Value> {
    register_path(b, place, published_id(o), id);
    if let Some(pid) = published_id(o) {
        b.at.sources
            .insert(id.to_owned(), dotted(&place.path, Some(pid)));
    }
    let r1 = |v: f64| (v * 10.0).round() / 10.0;
    let mut m = Map::new();
    m.insert("id".into(), json!(id));
    if let Some(n) = name.filter(|n| !n.is_empty()) {
        m.insert("name".into(), json!(n));
    }
    m.insert("kind".into(), kind);
    m.insert(
        "frame".into(),
        json!({ "x": r1(x), "y": r1(y), "w": r1(w.max(0.0)), "h": r1(h.max(0.0)) }),
    );
    if let Some(r) = o
        .get("rotation")
        .and_then(Value::as_f64)
        .filter(|r| r.is_finite())
    {
        let r = r1(r.rem_euclid(360.0));
        if r > 0.0 && r < 360.0 {
            m.insert("rotation".into(), json!(r));
        }
    }
    if let Some(a) = o
        .get("alpha")
        .and_then(Value::as_f64)
        .filter(|a| a.is_finite() && *a < 100.0)
    {
        m.insert(
            "opacity".into(),
            json!((a.max(0.0) / 100.0 * 1000.0).round() / 1000.0),
        );
    }
    if let Some(g) = &place.group {
        m.insert("group".into(), json!(g));
    }
    if let Some(p) = &place.panel {
        m.insert("panel".into(), json!(p));
    }
    m
}

fn put_description(obj: &mut Map<String, Value>, description: Option<String>) {
    if let Some(d) = description {
        obj.insert("description".into(), json!(d));
    }
}

fn put_description_value(obj: &mut Value, description: Option<String>) {
    if let Value::Object(m) = obj {
        put_description(m, description);
    }
}

/// Map the dotted path `<group>.<object>` of a nested object to its course id too.
fn register_path(b: &mut Build<'_, '_>, place: &Place, pid: Option<&str>, id: &str) {
    if let Some(pid) = pid
        && !place.path.is_empty()
    {
        b.at.ids
            .entry(format!("{}.{pid}", place.path))
            .or_insert_with(|| id.to_owned());
    }
}

fn dotted(path: &str, pid: Option<&str>) -> String {
    match (path.is_empty(), pid) {
        (_, None) => path.to_owned(),
        (true, Some(p)) => p.to_owned(),
        (false, Some(p)) => format!("{path}.{p}"),
    }
}

/// The published id of an object, when it has one.
fn published_id(o: &Value) -> Option<&str> {
    o.get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// The object's box on the slide.
fn geometry(o: &Value, place: &Place) -> Frame {
    let n = |k: &str| {
        o.get(k)
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    };
    (
        (place.dx + n("xPos")).clamp(-MAX_POS, MAX_POS),
        (place.dy + n("yPos")).clamp(-MAX_POS, MAX_POS),
        n("width").clamp(0.0, MAX_POS),
        n("height").clamp(0.0, MAX_POS),
    )
}

/// A `{xPos, yPos, width, height}` box relative to its object.
pub(crate) fn local_box(v: &Value) -> Option<Frame> {
    let n = |k: &str| {
        v.get(k)
            .and_then(Value::as_f64)
            .filter(|x| x.is_finite() && x.abs() <= MAX_POS)
    };
    Some((
        n("xPos")?,
        n("yPos")?,
        n("width")?.max(0.0),
        n("height")?.max(0.0),
    ))
}

/// Object references a timeline tick of `layer` shows, whole and as their last dotted part.
fn shown_ids(layer: &Value) -> HashSet<String> {
    let mut out = HashSet::new();
    for e in layer
        .get("timeline")
        .and_then(|t| t.get("events"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|e| e.get("kind").and_then(Value::as_str) == Some("ontimelinetick"))
    {
        for a in e
            .get("actions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|a| a.get("kind").and_then(Value::as_str) == Some("show"))
        {
            if let Some(v) = a
                .get("objRef")
                .and_then(|r| r.get("value"))
                .and_then(Value::as_str)
            {
                if let Some(last) = v.rsplit('.').next() {
                    out.insert(last.to_owned());
                }
                out.insert(v.to_owned());
            }
        }
    }
    out
}

/// How many objects `o` holds, itself included (bounded nesting).
fn count_tree(o: &Value, depth: usize) -> usize {
    if depth > MAX_NESTING {
        return 1;
    }
    1 + o
        .get("objects")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|c| count_tree(c, depth + 1))
        .sum::<usize>()
}

fn unknown_kind(b: &mut Build<'_, '_>, kind: &str) {
    let mut name: String = kind
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(MAX_KIND_CHARS)
        .collect();
    if name.is_empty() {
        name = "no kind".to_owned();
    }
    let kinds = &mut b.at.unknown_kinds;
    if !kinds.contains_key(&name) && kinds.len() >= MAX_UNKNOWN_KINDS {
        name = "other kinds".to_owned();
    }
    *kinds.entry(name).or_default() += 1;
}

/// Remove `group` from objects whose group has fewer than two objects on this layer; their
/// records no longer name a course group.
fn single_member_groups(b: &mut Build<'_, '_>, from: usize, out: &mut [Value]) {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for o in out.iter() {
        if let Some(g) = o.get("group").and_then(Value::as_str) {
            *counts.entry(g.to_owned()).or_default() += 1;
        }
    }
    let lone: HashSet<String> = counts
        .into_iter()
        .filter(|(_, n)| *n < 2)
        .map(|(g, _)| g)
        .collect();
    if lone.is_empty() {
        return;
    }
    for o in out.iter_mut() {
        if let Value::Object(m) = o
            && m.get("group")
                .and_then(Value::as_str)
                .is_some_and(|g| lone.contains(g))
        {
            m.remove("group");
        }
    }
    for g in b.at.groups.iter_mut().skip(from) {
        if g.course_group.as_ref().is_some_and(|c| lone.contains(c)) {
            g.course_group = None;
        }
    }
}

/// An object name: trimmed, not a file path, cut to [`MAX_NAME_CHARS`].
fn usable_name(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty() && !looks_like_path(s)).then(|| {
        s.chars()
            .filter(|c| !c.is_control())
            .take(MAX_NAME_CHARS)
            .collect()
    })
}

/// Picture alternative text: not a file path or a bare picture file name.
fn usable_alt(s: &str) -> Option<String> {
    let s = s.trim();
    let lower = s.to_ascii_lowercase();
    let file_name = !s.contains(char::is_whitespace)
        && [
            ".png", ".jpg", ".jpeg", ".gif", ".svg", ".bmp", ".webp", ".emf", ".wmf", ".mp4",
        ]
        .iter()
        .any(|e| lower.ends_with(e));
    (!s.is_empty() && !looks_like_path(s) && !file_name).then(|| {
        s.chars()
            .filter(|c| !c.is_control())
            .take(MAX_ALT_CHARS)
            .collect()
    })
}

/// Text that is only a file path. Paths name a machine and its user, so they are dropped.
/// Adapted from `coursecraft-story`'s `import::objects::looks_like_path`.
fn looks_like_path(s: &str) -> bool {
    let mut chars = s.chars();
    let drive = matches!(
        (chars.next(), chars.next(), chars.next()),
        (Some(d), Some(':'), Some('\\' | '/')) if d.is_ascii_alphabetic()
    );
    drive || s.starts_with(['/', '\\', '~']) || s.starts_with("file:")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn dropped_objects_leave_no_references_behind() {
        let mut at = SlideCx::new(1);
        let panel = at.claim(Some("p"), "panel");
        let child = at.claim(Some("c"), "shape");
        let pic = at.claim(Some("i"), "image");
        let text = at.claim(None, "i-text");
        at.ids.insert("g.p".to_owned(), panel.clone());
        at.companions.insert(pic.clone(), text.clone());
        at.groups.push(GroupCx {
            id: "g".to_owned(),
            kind: "objgroup".to_owned(),
            members: vec![panel.clone(), child.clone()],
            course_group: Some("g".to_owned()),
        });
        let mut out = vec![
            json!({ "id": panel, "kind": { "type": "scroll_panel" } }),
            json!({ "id": child, "panel": "p" }),
            json!({ "id": pic }),
            json!({ "id": text }),
        ];
        let dropped = prune(&mut out, |o| o["id"] != "p" && o["id"] != "i-text");
        forget(&mut at, &dropped);
        assert_eq!(out.len(), 2);
        assert!(out[0].get("panel").is_none());
        assert!(at.ids.values().all(|v| v != "p" && v != "i-text"));
        assert_eq!(at.groups[0].members, vec!["c".to_owned()]);
        assert!(at.companions.is_empty());
    }
}
