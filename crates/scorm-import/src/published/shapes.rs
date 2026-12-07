//! Vector shapes of a published package. A shape's drawing is a small SVG node tree in
//! `paths.js` (`pr {l, i}` points at it). A plain drawing (paths with one solid paint, an
//! optional drop shadow and text references) becomes a `path` or `shape` object; anything else
//! is written out as an SVG file.
//!
//! Path data accepts the whole SVG command set (`M L H V C S Q T A Z`, absolute and relative);
//! quadratic curves and arcs become cubic segments. Every count is bounded.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;

use serde_json::{Map, Value, json};

use super::limits::{MAX_PATH_POINTS, MAX_SHAPE_PATHS};

/// Deepest node tree read.
const MAX_DEPTH: usize = 32;
/// Most nodes read from one drawing.
const MAX_NODES: usize = 10_000;
/// Largest coordinate kept, in pixels.
const MAX_COORD: f64 = 1.0e6;
/// Longest SVG file written for one shape, in bytes.
const MAX_SVG_BYTES: usize = 4 * 1024 * 1024;
/// Longest path data read, in bytes.
const MAX_PATH_D_BYTES: usize = 256 * 1024;
/// Most commands read from one path's data, dropped one-point contours included.
const MAX_PATH_COMMANDS: usize = 50_000;
/// Longest attribute value written to an SVG file, in bytes.
const MAX_ATTR_BYTES: usize = 256 * 1024;
/// Most SVG bytes written for vector shapes in one import; past it, shapes are left out.
pub(crate) const MAX_SVG_WORK: usize = 256 * 1024 * 1024;

/// What one import already worked out per drawing (`pr {l, i}`), so many shapes that point at
/// the same drawing cost one reading, and how many SVG bytes were written.
#[derive(Debug, Default)]
pub(crate) struct ShapeCache {
    plain: HashMap<(String, u64), Option<Rc<Plain>>>,
    ellipse: HashMap<(String, u64), bool>,
    /// SVG file key (drawing and view) → the kept `src`.
    svg: HashMap<String, Option<String>>,
    /// Kept package files by key (`file:<path>`, `svg:<asset url>`) → their `src`, so a file
    /// many objects or states show is read and sanitized once per import.
    pub(crate) assets: HashMap<String, Option<String>>,
    /// SVG bytes written or sanitized so far.
    pub(crate) work: usize,
    /// Whether the report already says the SVG budget was reached.
    pub(crate) over_noted: bool,
}

/// The cache key of a `pr {l, i}` pointer.
pub(crate) fn pr_key(pr: Option<&Value>) -> Option<(String, u64)> {
    let pr = pr?;
    Some((pr.get("l")?.as_str()?.to_owned(), pr.get("i")?.as_u64()?))
}

impl ShapeCache {
    /// [`plain`] of the drawing `node` that `pr` points at, worked out once per import.
    pub(crate) fn plain(&mut self, pr: Option<&Value>, node: &Value) -> Option<Rc<Plain>> {
        let Some(key) = pr_key(pr) else {
            return plain(node).map(Rc::new);
        };
        self.plain
            .entry(key)
            .or_insert_with(|| plain(node).map(Rc::new))
            .clone()
    }

    /// [`is_ellipse`] of the drawing `node` that `pr` points at, worked out once per import.
    pub(crate) fn ellipse(&mut self, pr: Option<&Value>, node: &Value) -> bool {
        let Some(key) = pr_key(pr) else {
            return is_ellipse(node);
        };
        *self.ellipse.entry(key).or_insert_with(|| is_ellipse(node))
    }

    /// The `src` already kept for the SVG file `key`, if it was made.
    pub(crate) fn svg_src(&self, key: &str) -> Option<&Option<String>> {
        self.svg.get(key)
    }

    pub(crate) fn remember_svg(&mut self, key: String, src: Option<String>) {
        self.svg.insert(key, src);
    }
}

/// A short stable hash (FNV-1a, 64 bits) of `text`, for file names.
pub(crate) fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The drawing `pr {l, i}` points at in `paths.js` (`paths.<l>["commandset-<i>"]`).
pub(crate) fn node<'p>(paths: Option<&'p Value>, pr: Option<&Value>) -> Option<&'p Value> {
    let pr = pr?;
    let lib = pr.get("l")?.as_str()?;
    if !matches!(lib, "Lib" | "common") {
        return None;
    }
    let i = pr.get("i")?.as_u64()?;
    paths?.get(lib)?.get(format!("commandset-{i}"))
}

/// One contour as a chain of cubic Bézier segments: the first point, then for each segment two
/// control points and its end, in drawing pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Contour {
    pub(crate) points: Vec<(f64, f64)>,
    pub(crate) closed: bool,
}

/// Parse SVG path data into contours of cubic segments. `None` when the data is malformed, a
/// number is not finite or too large, a contour has more than `MAX_PATH_POINTS` points, or there
/// are more than `MAX_SHAPE_PATHS` contours. Contours of one point are dropped.
pub(crate) fn parse_path(d: &str) -> Option<Vec<Contour>> {
    if d.len() > MAX_PATH_D_BYTES {
        return None;
    }
    let mut commands = 0usize;
    let mut p = PathParser {
        s: d.as_bytes(),
        at: 0,
    };
    let mut st = PathState::default();
    let mut cmd: Option<u8> = None;
    loop {
        p.skip_sep();
        let Some(&c) = p.s.get(p.at) else { break };
        commands += 1;
        if commands > MAX_PATH_COMMANDS {
            return None;
        }
        if c.is_ascii_alphabetic() {
            p.at += 1;
            cmd = Some(c);
            if matches!(c, b'Z' | b'z') {
                st.close()?;
                continue;
            }
        }
        // Path data starts with a move.
        let c = cmd?;
        if !st.moved && !matches!(c, b'M' | b'm') {
            return None;
        }
        cmd = Some(st.draw(&mut p, c)?);
        if st
            .cur
            .as_ref()
            .is_some_and(|k| k.points.len() > MAX_PATH_POINTS)
        {
            return None;
        }
    }
    if let Some(k) = st.cur.take() {
        push_contour(&mut st.out, k)?;
    }
    Some(st.out)
}

/// Where a path parse stands.
#[derive(Default)]
struct PathState {
    out: Vec<Contour>,
    cur: Option<Contour>,
    /// The current point and the start of the contour.
    at: (f64, f64),
    start: (f64, f64),
    /// The last cubic and quadratic control points, for `S` and `T`.
    last_c: Option<(f64, f64)>,
    last_q: Option<(f64, f64)>,
    moved: bool,
}

impl PathState {
    /// `Z`: close the contour with a line to its start.
    fn close(&mut self) -> Option<()> {
        if let Some(mut k) = self.cur.take() {
            if self.at != self.start {
                line_to(&mut k, self.at, self.start);
            }
            k.closed = true;
            push_contour(&mut self.out, k)?;
        }
        self.at = self.start;
        self.last_c = None;
        self.last_q = None;
        Some(())
    }

    /// One drawing command `c` with its numbers; gives the command that repeats when more
    /// numbers follow (a move's extra pairs are lines).
    fn draw(&mut self, p: &mut PathParser<'_>, c: u8) -> Option<u8> {
        let rel = c.is_ascii_lowercase();
        let (x, y) = self.at;
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        let pair = |p: &mut PathParser<'_>| Some((p.num()? + ox, p.num()? + oy));
        let up = c.to_ascii_uppercase();
        // A drawing command right after `Z` starts a new contour at the start point.
        if up != b'M' && self.cur.is_none() {
            self.cur = Some(Contour {
                points: vec![(x, y)],
                closed: false,
            });
        }
        let (mut last_c, mut last_q) = (None, None);
        let mut next = c;
        let end = match up {
            b'M' => {
                let e = pair(p)?;
                if let Some(k) = self.cur.take() {
                    push_contour(&mut self.out, k)?;
                }
                self.moved = true;
                self.start = e;
                self.cur = Some(Contour {
                    points: vec![e],
                    closed: false,
                });
                next = if rel { b'l' } else { b'L' };
                e
            }
            b'L' | b'H' | b'V' => {
                let e = match up {
                    b'L' => pair(p)?,
                    b'H' => (p.num()? + ox, y),
                    _ => (x, p.num()? + oy),
                };
                line_to(self.cur.as_mut()?, (x, y), e);
                e
            }
            b'C' | b'S' => {
                let c1 = if up == b'C' {
                    pair(p)?
                } else {
                    self.last_c
                        .map_or((x, y), |(cx, cy)| (2.0 * x - cx, 2.0 * y - cy))
                };
                let c2 = pair(p)?;
                let e = pair(p)?;
                self.cur.as_mut()?.points.extend([c1, c2, e]);
                last_c = Some(c2);
                e
            }
            b'Q' | b'T' => {
                let q = if up == b'Q' {
                    pair(p)?
                } else {
                    self.last_q
                        .map_or((x, y), |(qx, qy)| (2.0 * x - qx, 2.0 * y - qy))
                };
                let e = pair(p)?;
                quad_to(self.cur.as_mut()?, (x, y), q, e);
                last_q = Some(q);
                e
            }
            b'A' => {
                let radii = (p.num()?, p.num()?);
                let rot = p.num()?;
                let flags = (p.flag()?, p.flag()?);
                let e = pair(p)?;
                arc_to(self.cur.as_mut()?, (x, y), radii, rot, flags, e);
                e
            }
            _ => return None,
        };
        if !(end.0.is_finite() && end.1.is_finite())
            || end.0.abs() > MAX_COORD
            || end.1.abs() > MAX_COORD
        {
            return None;
        }
        self.at = end;
        self.last_c = last_c;
        self.last_q = last_q;
        Some(next)
    }
}

fn push_contour(out: &mut Vec<Contour>, k: Contour) -> Option<()> {
    if k.points.len() < 2 {
        return Some(());
    }
    if k.points.len() > MAX_PATH_POINTS || out.len() >= MAX_SHAPE_PATHS {
        return None;
    }
    out.push(k);
    Some(())
}

/// A straight segment: its ends repeated as the controls.
fn line_to(k: &mut Contour, from: (f64, f64), to: (f64, f64)) {
    k.points.extend([from, to, to]);
}

fn quad_to(k: &mut Contour, p0: (f64, f64), q: (f64, f64), p: (f64, f64)) {
    let c1 = (
        p0.0 + 2.0 / 3.0 * (q.0 - p0.0),
        p0.1 + 2.0 / 3.0 * (q.1 - p0.1),
    );
    let c2 = (p.0 + 2.0 / 3.0 * (q.0 - p.0), p.1 + 2.0 / 3.0 * (q.1 - p.1));
    k.points.extend([c1, c2, p]);
}

/// An elliptical arc as at most four cubic segments (SVG implementation notes, F.6).
fn arc_to(
    k: &mut Contour,
    p0: (f64, f64),
    (rx, ry): (f64, f64),
    rot_deg: f64,
    (large, sweep): (bool, bool),
    p1: (f64, f64),
) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if p0 == p1 {
        return;
    }
    if rx < 1e-9 || ry < 1e-9 || !rx.is_finite() || !ry.is_finite() || !rot_deg.is_finite() {
        line_to(k, p0, p1);
        return;
    }
    let phi = rot_deg.to_radians();
    let (sin, cos) = phi.sin_cos();
    let dx = (p0.0 - p1.0) / 2.0;
    let dy = (p0.1 - p1.1) / 2.0;
    let x1 = cos * dx + sin * dy;
    let y1 = -sin * dx + cos * dy;
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut coef = if den > 0.0 {
        (num / den).max(0.0).sqrt()
    } else {
        0.0
    };
    if large == sweep {
        coef = -coef;
    }
    let cx1 = coef * rx * y1 / ry;
    let cy1 = -coef * ry * x1 / rx;
    let cx = cos * cx1 - sin * cy1 + (p0.0 + p1.0) / 2.0;
    let cy = sin * cx1 + cos * cy1 + (p0.1 + p1.1) / 2.0;
    let angle = |ux: f64, uy: f64, vx: f64, vy: f64| {
        let a = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
        if a.is_finite() { a } else { 0.0 }
    };
    let t1 = angle(1.0, 0.0, (x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut dt = angle(
        (x1 - cx1) / rx,
        (y1 - cy1) / ry,
        (-x1 - cx1) / rx,
        (-y1 - cy1) / ry,
    );
    let tau = std::f64::consts::TAU;
    if !sweep && dt > 0.0 {
        dt -= tau;
    } else if sweep && dt < 0.0 {
        dt += tau;
    }
    let segments = (dt.abs() / (tau / 4.0)).ceil().clamp(1.0, 4.0) as usize;
    let step = dt / segments as f64;
    let alpha = 4.0 / 3.0 * (step / 4.0).tan();
    let point = |t: f64| {
        let (st, ct) = t.sin_cos();
        (
            cx + rx * ct * cos - ry * st * sin,
            cy + rx * ct * sin + ry * st * cos,
        )
    };
    let deriv = |t: f64| {
        let (st, ct) = t.sin_cos();
        (
            -rx * st * cos - ry * ct * sin,
            -rx * st * sin + ry * ct * cos,
        )
    };
    let mut t = t1;
    let mut from = p0;
    for i in 0..segments {
        let t2 = t + step;
        let to = if i + 1 == segments { p1 } else { point(t2) };
        let (d1x, d1y) = deriv(t);
        let (d2x, d2y) = deriv(t2);
        let c1 = (from.0 + alpha * d1x, from.1 + alpha * d1y);
        let c2 = (to.0 - alpha * d2x, to.1 - alpha * d2y);
        k.points.extend([c1, c2, to]);
        from = to;
        t = t2;
    }
}

struct PathParser<'a> {
    s: &'a [u8],
    at: usize,
}

impl PathParser<'_> {
    fn skip_sep(&mut self) {
        while let Some(&c) = self.s.get(self.at) {
            if c.is_ascii_whitespace() || c == b',' {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    /// One number: sign, digits, a fraction and an exponent (`1.5.5` reads as `1.5`, `.5`).
    fn num(&mut self) -> Option<f64> {
        self.skip_sep();
        let start = self.at;
        let s = self.s;
        let mut i = self.at;
        if matches!(s.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let mut digits = 0usize;
        while s.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
            digits += 1;
        }
        if s.get(i) == Some(&b'.') {
            i += 1;
            while s.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
                digits += 1;
            }
        }
        if digits == 0 {
            return None;
        }
        if matches!(s.get(i), Some(b'e' | b'E')) {
            let mut j = i + 1;
            if matches!(s.get(j), Some(b'+' | b'-')) {
                j += 1;
            }
            let exp_start = j;
            while s.get(j).is_some_and(u8::is_ascii_digit) {
                j += 1;
            }
            if j > exp_start {
                i = j;
            }
        }
        self.at = i;
        let text = std::str::from_utf8(s.get(start..i)?).ok()?;
        let v: f64 = text.parse().ok()?;
        (v.is_finite() && v.abs() <= MAX_COORD).then_some(v)
    }

    /// An arc flag: `0` or `1`, which may be packed without a separator.
    fn flag(&mut self) -> Option<bool> {
        self.skip_sep();
        let c = *self.s.get(self.at)?;
        self.at += 1;
        match c {
            b'0' => Some(false),
            b'1' => Some(true),
            _ => None,
        }
    }
}

/// A plain drawing: contours with one paint, an optional drop shadow, and whether it shows the
/// object's text.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Plain {
    pub(crate) contours: Vec<Contour>,
    /// Fill colour (`#RRGGBB` or `#RRGGBBAA`), `None` for no fill.
    pub(crate) fill: Option<String>,
    /// Outline colour and width in pixels.
    pub(crate) outline: Option<(String, f64)>,
    /// The drop shadow as the model's `shadow` object.
    pub(crate) shadow: Option<Value>,
}

impl Plain {
    /// Whether the drawing paints anything: a fill or an outline that is not transparent.
    pub(crate) fn visible(&self) -> bool {
        let opaque = |c: &str| !(c.len() == 9 && c.ends_with("00"));
        !self.contours.is_empty()
            && (self.fill.as_deref().is_some_and(opaque)
                || self
                    .outline
                    .as_ref()
                    .is_some_and(|(c, w)| *w > 0.0 && opaque(c)))
    }

    /// The axis-aligned rectangle the drawing is, when it is one closed four-corner contour:
    /// `(x, y, w, h)` in drawing pixels.
    pub(crate) fn rectangle(&self) -> Option<(f64, f64, f64, f64)> {
        let [k] = self.contours.as_slice() else {
            return None;
        };
        if !k.closed {
            return None;
        }
        let (x0, y0, x1, y1) = bounds(&self.contours)?;
        let near = |a: f64, b: f64| (a - b).abs() < 0.01;
        let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        let all_corners = k
            .points
            .iter()
            .all(|&(x, y)| corners.iter().any(|&(cx, cy)| near(x, cx) && near(y, cy)));
        let each_used = corners
            .iter()
            .all(|&(cx, cy)| k.points.iter().any(|&(x, y)| near(x, cx) && near(y, cy)));
        (all_corners && each_used && x1 - x0 > 0.0 && y1 - y0 > 0.0).then_some((
            x0,
            y0,
            x1 - x0,
            y1 - y0,
        ))
    }
}

/// The bounding box `(x0, y0, x1, y1)` of every point, control points included.
pub(crate) fn bounds(contours: &[Contour]) -> Option<(f64, f64, f64, f64)> {
    let mut it = contours.iter().flat_map(|k| k.points.iter());
    let &(fx, fy) = it.next()?;
    Some(it.fold((fx, fy, fx, fy), |(a, b, c, d), &(x, y)| {
        (a.min(x), b.min(y), c.max(x), d.max(y))
    }))
}

/// Paint read from one `path` node.
#[derive(Clone, Debug, PartialEq)]
struct Paint {
    fill: Option<String>,
    outline: Option<(String, f64)>,
}

/// The plain reading of a drawing, or `None` when it needs an SVG file: gradients, pictures,
/// clips, text nodes, lines, transforms, or paths with different paints.
pub(crate) fn plain(node: &Value) -> Option<Plain> {
    let mut walk = PlainWalk::default();
    walk.visit(node, 0)?;
    let paint = walk.paint.unwrap_or(Paint {
        fill: None,
        outline: None,
    });
    let shadow = match (walk.shadow_use, walk.flood) {
        (Some((angle, distance)), Some((color, std_dev))) => {
            let (s, c) = angle.to_radians().sin_cos();
            let round = |v: f64| (v * 10.0).round() / 10.0;
            Some(json!({
                "color": color,
                "offset_x": round((distance * c).clamp(-200.0, 200.0)),
                "offset_y": round((distance * s).clamp(-200.0, 200.0)),
                "blur": round((std_dev * 2.0).clamp(0.0, 100.0)),
            }))
        }
        _ => None,
    };
    Some(Plain {
        contours: walk.contours,
        fill: paint.fill,
        outline: paint.outline,
        shadow,
    })
}

#[derive(Default)]
struct PlainWalk {
    contours: Vec<Contour>,
    paint: Option<Paint>,
    nodes: usize,
    /// `data-angle` and `data-distance` of the shadow's `use`.
    shadow_use: Option<(f64, f64)>,
    /// Flood colour (with its opacity) and blur of the shadow filter.
    flood: Option<(String, f64)>,
}

impl PlainWalk {
    fn visit(&mut self, node: &Value, depth: usize) -> Option<()> {
        self.nodes += 1;
        if depth > MAX_DEPTH || self.nodes > MAX_NODES {
            return None;
        }
        if !identity_transform(node.get("transform")) {
            return None;
        }
        // Group or path opacity is not a plain paint.
        if node.get("opacity").is_some_and(|o| o.as_f64() != Some(1.0)) {
            return None;
        }
        match node.get("nodeType")?.as_str()? {
            "g" => {
                if node.get("filter").is_some() || node.get("clip-path").is_some() {
                    return None;
                }
                for child in children(node) {
                    self.visit(child, depth + 1)?;
                }
            }
            "path" => {
                if node.get("filter").is_some() || node.get("clip-path").is_some() {
                    return None;
                }
                let paint = path_paint(node)?;
                match &self.paint {
                    Some(p) if *p != paint => return None,
                    _ => self.paint = Some(paint),
                }
                let d = node.get("d")?.as_str()?;
                let mut contours = parse_path(d)?;
                if self.contours.len() + contours.len() > MAX_SHAPE_PATHS {
                    return None;
                }
                self.contours.append(&mut contours);
            }
            "use" => {
                if node.get("data-reference-type").and_then(Value::as_str) == Some("text") {
                    return Some(());
                }
                // The drop shadow: the drawing again, through the shadow filter.
                node.get("filter")?;
                node.get("xlink:href")?;
                if node.get("data-adornment-type").and_then(Value::as_str) != Some("drop-shadow") {
                    return None;
                }
                let n = |k: &str| {
                    node.get(k)
                        .and_then(Value::as_f64)
                        .filter(|v| v.is_finite())
                };
                self.shadow_use = Some((n("data-angle").unwrap_or(45.0), n("data-distance")?));
            }
            "defs" => {
                for child in children(node) {
                    self.shadow_filter(child)?;
                }
            }
            _ => return None,
        }
        Some(())
    }

    /// A drop-shadow `filter`: flood, blur and composite only.
    fn shadow_filter(&mut self, node: &Value) -> Option<()> {
        if node.get("nodeType")?.as_str()? != "filter" {
            return None;
        }
        let mut color = None;
        let mut blur = 0.0;
        for fe in children(node) {
            match fe.get("nodeType")?.as_str()? {
                "feFlood" => {
                    let opacity = fe.get("flood-opacity").and_then(Value::as_f64);
                    color = color_with(fe.get("flood-color")?.as_str()?, opacity);
                }
                "feGaussianBlur" => {
                    blur = match fe.get("stdDeviation")? {
                        Value::Array(a) => a.first().and_then(Value::as_f64),
                        v => v.as_f64(),
                    }
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                }
                "feComposite" | "feOffset" => {}
                _ => return None,
            }
        }
        self.flood = Some((color?, blur));
        Some(())
    }
}

/// The child nodes of `node` (objects only).
fn children(node: &Value) -> impl Iterator<Item = &Value> {
    node.get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|c| c.is_object())
}

/// Whether a `transform` list is absent or draws nothing differently.
fn identity_transform(t: Option<&Value>) -> bool {
    let Some(t) = t else { return true };
    let Some(list) = t.as_array() else {
        return false;
    };
    list.iter().all(|step| {
        let args: Vec<f64> = step
            .get("args")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_f64)
            .collect();
        match step.get("type").and_then(Value::as_str) {
            Some("rotate" | "translate") => args.iter().all(|a| *a == 0.0),
            Some("scale") => args.iter().all(|a| *a == 1.0),
            _ => false,
        }
    })
}

/// The paint of a `path` node: a solid fill and/or a solid outline. `None` for gradient or
/// pattern paint (`url(#…)`) and unreadable colours.
fn path_paint(node: &Value) -> Option<Paint> {
    let opacity = |k: &str| node.get(k).and_then(Value::as_f64);
    let fill = match node.get("fill").and_then(Value::as_str) {
        None | Some("none") => None,
        Some(c) => Some(color_with(c, opacity("fill-opacity"))?),
    };
    let outline = match node.get("stroke").and_then(Value::as_str) {
        None | Some("none") => None,
        Some(c) => {
            let width = node
                .get("stroke-width")
                .and_then(Value::as_f64)
                .filter(|w| w.is_finite())
                .unwrap_or(1.0)
                .clamp(0.0, 50.0);
            Some((color_with(c, opacity("stroke-opacity"))?, width))
        }
    };
    Some(Paint { fill, outline })
}

/// `#rgb` or `#rrggbb` as `#RRGGBB`, with `opacity` (0 to 1) as an alpha byte when below 1.
pub(crate) fn color_with(c: &str, opacity: Option<f64>) -> Option<String> {
    let hex = c.trim().strip_prefix('#')?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut rgb = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => hex.to_owned(),
        _ => return None,
    };
    rgb.make_ascii_uppercase();
    let a = opacity
        .filter(|o| o.is_finite())
        .unwrap_or(1.0)
        .clamp(0.0, 1.0);
    if a < 1.0 {
        let byte = (a * 255.0).round() as u8;
        Some(format!("#{rgb}{byte:02X}"))
    } else {
        Some(format!("#{rgb}"))
    }
}

/// The fill of a plain drawing, for a state that changes only the fill (M78 Task 5).
#[allow(dead_code)] // Used by the states (M78 Task 5).
pub(crate) fn plain_fill(node: &Value) -> Option<String> {
    plain(node)?.fill
}

/// The kind JSON of a plain drawing placed in `frame` (slide pixels); `origin` is where the
/// drawing's `(0, 0)` sits on the slide. A rectangle becomes a `shape`, anything else a
/// `path`. `None` when there is nothing to draw.
pub(crate) fn plain_kind(p: &Plain, frame: (f64, f64, f64, f64), origin: (f64, f64)) -> Value {
    let mut m = Map::new();
    if p.rectangle().is_some() {
        m.insert("type".into(), json!("shape"));
        m.insert("shape".into(), json!("rectangle"));
        m.insert(
            "fill".into(),
            json!(p.fill.clone().unwrap_or_else(|| "#00000000".to_owned())),
        );
        if let Some((c, w)) = &p.outline
            && *w > 0.0
        {
            m.insert("outline".into(), json!({ "color": c, "width": round2(*w) }));
        }
        return Value::Object(m);
    }
    let (fx, fy, fw, fh) = frame;
    let fit = |k: &Contour| -> Vec<Value> {
        k.points
            .iter()
            .map(|&(x, y)| {
                let nx = if fw > 0.0 {
                    (x + origin.0 - fx) / fw
                } else {
                    0.0
                };
                let ny = if fh > 0.0 {
                    (y + origin.1 - fy) / fh
                } else {
                    0.0
                };
                json!({ "x": round4(nx.clamp(0.0, 1.0)), "y": round4(ny.clamp(0.0, 1.0)) })
            })
            .collect()
    };
    m.insert("type".into(), json!("path"));
    m.insert("style".into(), json!("bezier"));
    let mut iter = p.contours.iter();
    if let Some(first) = iter.next() {
        m.insert("points".into(), Value::Array(fit(first)));
        if first.closed || p.fill.is_some() {
            m.insert("closed".into(), json!(true));
            if let Some(f) = &p.fill {
                m.insert("fill".into(), json!(f));
            }
        }
    }
    let subpaths: Vec<Value> = iter
        .map(|k| {
            let mut s = Map::new();
            s.insert("points".into(), Value::Array(fit(k)));
            if k.closed {
                s.insert("closed".into(), json!(true));
            }
            Value::Object(s)
        })
        .collect();
    if !subpaths.is_empty() {
        m.insert("subpaths".into(), Value::Array(subpaths));
    }
    let outline = match &p.outline {
        Some((c, w)) => json!({ "color": c, "width": round2(*w) }),
        None => json!({ "color": "#00000000", "width": 0.0 }),
    };
    m.insert("outline".into(), outline);
    Value::Object(m)
}

/// Whether a drawing is an ellipse: one closed contour of four curves whose ends touch the
/// middles of its bounding box. Used for picture masks.
pub(crate) fn is_ellipse(node: &Value) -> bool {
    let mut found: Option<Contour> = None;
    let mut stack = vec![(node, 0usize)];
    let mut seen = 0usize;
    while let Some((n, depth)) = stack.pop() {
        seen += 1;
        if seen > MAX_NODES || depth > MAX_DEPTH {
            return false;
        }
        if n.get("nodeType").and_then(Value::as_str) == Some("path") {
            let Some(mut ks) = n.get("d").and_then(Value::as_str).and_then(parse_path) else {
                return false;
            };
            if found.is_some() || ks.len() != 1 {
                return false;
            }
            found = ks.pop();
        }
        stack.extend(children(n).map(|c| (c, depth + 1)));
    }
    let Some(k) = found else { return false };
    if !k.closed || k.points.len() != 13 {
        return false;
    }
    let Some((x0, y0, x1, y1)) = bounds(std::slice::from_ref(&k)) else {
        return false;
    };
    let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let tol = ((x1 - x0).max(y1 - y0) * 0.02).max(0.5);
    let ends = [k.points[0], k.points[3], k.points[6], k.points[9]];
    let mids = [(mx, y0), (x1, my), (mx, y1), (x0, my)];
    mids.iter().all(|&(a, b)| {
        ends.iter()
            .any(|&(x, y)| (x - a).abs() < tol && (y - b).abs() < tol)
    })
}

/// The drawing as an SVG document showing the box `view` (`x, y, w, h` in drawing pixels).
/// Text references are left out (the text becomes its own object), and so are pictures
/// (`image` nodes, which point at state pictures). `None` when the tree is too deep or large.
pub(crate) fn svg_document(node: &Value, view: (f64, f64, f64, f64)) -> Option<String> {
    let (x, y, w, h) = view;
    let mut out = String::new();
    let _ = write!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
         width=\"{}\" height=\"{}\" viewBox=\"{} {} {} {}\">",
        num(w),
        num(h),
        num(x),
        num(y),
        num(w),
        num(h)
    );
    let mut count = 0usize;
    write_node(&mut out, node, 0, &mut count)?;
    out.push_str("</svg>");
    (out.len() <= MAX_SVG_BYTES).then_some(out)
}

/// SVG elements written out; anything else is skipped with its children.
const SVG_ELEMENTS: &[&str] = &[
    "g",
    "path",
    "text",
    "tspan",
    "use",
    "defs",
    "linearGradient",
    "radialGradient",
    "stop",
    "filter",
    "feFlood",
    "feGaussianBlur",
    "feComposite",
    "feOffset",
    "feMerge",
    "feMergeNode",
    "feBlend",
    "line",
    "rect",
    "circle",
    "ellipse",
    "polygon",
    "polyline",
    "pattern",
    "clipPath",
    "mask",
    "style",
];

fn write_node(out: &mut String, node: &Value, depth: usize, count: &mut usize) -> Option<()> {
    *count += 1;
    if depth > MAX_DEPTH || *count > MAX_NODES || out.len() > MAX_SVG_BYTES {
        return None;
    }
    let Some(name) = node.get("nodeType").and_then(Value::as_str) else {
        return Some(());
    };
    if !SVG_ELEMENTS.contains(&name)
        || (name == "use"
            && node.get("data-reference-type").and_then(Value::as_str) == Some("text"))
    {
        return Some(());
    }
    // A style sheet only when every rule stays inside the drawing.
    if name == "style"
        && node
            .get("children")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .any(|c| !c.as_str().is_some_and(safe_value))
    {
        return Some(());
    }
    out.push('<');
    out.push_str(name);
    if let Some(attrs) = node.as_object() {
        for (key, value) in attrs {
            if matches!(key.as_str(), "nodeType" | "children" | "className")
                || key.starts_with("data-")
                || key.to_ascii_lowercase().starts_with("on")
                || !valid_attr_name(key)
            {
                continue;
            }
            // Only references inside the drawing; never a file or an address.
            if key.ends_with("href") && !value.as_str().is_some_and(|v| v.starts_with('#')) {
                continue;
            }
            let text = match (key.as_str(), value) {
                ("transform" | "gradientTransform" | "patternTransform", Value::Array(list)) => {
                    transform_text(list)
                }
                ("style", Value::Object(m)) => style_text(m),
                ("font-family", Value::String(s)) => super::text::clean_font(s),
                (_, Value::String(s)) => s.clone(),
                (_, Value::Number(n)) => n.to_string(),
                (_, Value::Bool(b)) => b.to_string(),
                (_, Value::Array(a)) => a
                    .iter()
                    .filter_map(Value::as_f64)
                    .map(num)
                    .collect::<Vec<_>>()
                    .join(" "),
                _ => continue,
            };
            if text.len() > MAX_ATTR_BYTES || !safe_value(&text) {
                continue;
            }
            let _ = write!(out, " {key}=\"{}\"", escape(&text));
        }
    }
    out.push('>');
    for child in node
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        match child {
            Value::String(s) => out.push_str(&escape(s)),
            Value::Object(_) => write_node(out, child, depth + 1, count)?,
            _ => {}
        }
    }
    let _ = write!(out, "</{name}>");
    Some(())
}

/// Whether an attribute value or style sheet points only inside the drawing: no script
/// address, and every `url(…)` a `#fragment`.
fn safe_value(v: &str) -> bool {
    // `escape` drops control characters when it writes, which would join `u\u{1}rl(` into
    // `url(`; a value holding one is refused, so the check sees exactly what is written.
    if v.chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\r'))
    {
        return false;
    }
    let lower: String = v
        .to_ascii_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    // A backslash can spell any CSS name (`u\72l(`), and `@` starts an at-rule (`@import`);
    // neither appears in the drawings we read, so both refuse the value.
    const REFUSED: &[&str] = &[
        "\\",
        "@",
        "javascript:",
        "expression(",
        "image(",
        "image-set(",
        "src(",
        "element(",
        "cross-fade(",
    ];
    if REFUSED.iter().any(|r| lower.contains(r)) {
        return false;
    }
    lower.match_indices("url(").all(|(i, _)| {
        lower
            .get(i + 4..)
            .is_some_and(|r| r.trim_start_matches(['\'', '"']).starts_with('#'))
    })
}

/// An SVG asset from the package (`globalProvideSvgData`), rewritten through the same element
/// and attribute allowlist as the shapes: no scripts, event handlers, foreign objects,
/// animations or outside references. `None` when it is not an `svg` document or is too large.
pub(crate) fn sanitize_svg(text: &str) -> Option<String> {
    if text.len() > MAX_SVG_BYTES {
        return None;
    }
    let root = craft_xml::Options {
        names: craft_xml::Names::Local,
        ns_decls: false,
        doctype: craft_xml::Doctype::Reject,
        ..craft_xml::Options::default()
    }
    .parse(text.as_bytes())
    .ok()?;
    if root.local() != "svg" {
        return None;
    }
    let mut out = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"",
    );
    for (k, v) in &root.attrs {
        if matches!(
            k.as_str(),
            "viewBox" | "width" | "height" | "preserveAspectRatio" | "x" | "y"
        ) && safe_value(v)
        {
            let _ = write!(out, " {k}=\"{}\"", escape(v));
        }
    }
    out.push('>');
    let mut count = 0usize;
    for child in &root.children {
        match child {
            craft_xml::Node::El(e) => write_node(&mut out, &xml_to_node(e, 0)?, 1, &mut count)?,
            craft_xml::Node::Text(t) | craft_xml::Node::CData(t) => out.push_str(&escape(t)),
            _ => {}
        }
    }
    out.push_str("</svg>");
    (out.len() <= MAX_SVG_BYTES).then_some(out)
}

/// An XML element as the node shape of `paths.js` (`nodeType`, attributes, `children`).
fn xml_to_node(e: &craft_xml::El, depth: usize) -> Option<Value> {
    if depth > MAX_DEPTH {
        return None;
    }
    let mut m = Map::new();
    for (k, v) in &e.attrs {
        // `xlink:href` reads as `href`.
        m.insert(k.clone(), json!(v));
    }
    m.insert("nodeType".into(), json!(e.local()));
    let mut children = Vec::new();
    for c in &e.children {
        match c {
            craft_xml::Node::El(c) => children.push(xml_to_node(c, depth + 1)?),
            craft_xml::Node::Text(t) | craft_xml::Node::CData(t) => children.push(json!(t)),
            _ => {}
        }
    }
    m.insert("children".into(), Value::Array(children));
    Some(Value::Object(m))
}

fn valid_attr_name(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && key.len() <= 64
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | ':' | '_'))
}

fn transform_text(list: &[Value]) -> String {
    list.iter()
        .filter_map(|step| {
            let kind = step.get("type")?.as_str()?;
            if !matches!(
                kind,
                "rotate" | "scale" | "translate" | "matrix" | "skewX" | "skewY"
            ) {
                return None;
            }
            let args: Vec<String> = step
                .get("args")?
                .as_array()?
                .iter()
                .filter_map(Value::as_f64)
                .filter(|v| v.is_finite())
                .map(num)
                .collect();
            Some(format!("{kind}({})", args.join(" ")))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn style_text(m: &Map<String, Value>) -> String {
    m.iter()
        .filter_map(|(k, v)| {
            let value = match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => return None,
            };
            if !k.chars().all(|c| c.is_ascii_alphabetic()) || value.contains([';', '<', '>']) {
                return None;
            }
            let mut css = String::new();
            for c in k.chars() {
                if c.is_ascii_uppercase() {
                    css.push('-');
                    css.push(c.to_ascii_lowercase());
                } else {
                    css.push(c);
                }
            }
            Some(format!("{css}:{value}"))
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// XML text and attribute escaping.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if c.is_control() && !matches!(c, '\n' | '\t') => {}
            c => out.push(c),
        }
    }
    out
}

fn num(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    if r == r.trunc() && r.abs() < 1e15 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn absolute_and_relative_commands_give_the_same_contour() {
        let abs = parse_path("M10,10 L20,10 H30 V20 C30,25 25,30 20,30 S10,25 10,20 Z").unwrap();
        let rel = parse_path("m10 10l10 0h10v10c0 5-5 10-10 10s-10-5-10-10z").unwrap();
        assert_eq!(abs.len(), 1);
        assert_eq!(abs, rel);
        let k = &abs[0];
        assert!(k.closed);
        // M, then L, H, V, C, S and the closing line: 6 segments of 3 points.
        assert_eq!(k.points.len(), 1 + 3 * 6);
        // A line repeats its ends as controls.
        assert_eq!(&k.points[1..4], &[(10.0, 10.0), (20.0, 10.0), (20.0, 10.0)]);
        // S reflects the previous control point.
        assert_eq!(k.points[13], (15.0, 30.0));
    }

    #[test]
    fn quadratic_curves_and_arcs_become_cubics() {
        let q = parse_path("M0 0 Q10 10 20 0 T40 0").unwrap();
        assert_eq!(q[0].points.len(), 7);
        let (c1x, c1y) = q[0].points[1];
        assert!((c1x - 6.6667).abs() < 0.001 && (c1y - 6.6667).abs() < 0.001);
        // T reflects the quadratic control (10,10) to (30,-10).
        let (c3x, c3y) = q[0].points[4];
        assert!((c3x - 26.6667).abs() < 0.001 && (c3y + 6.6667).abs() < 0.001);
        // A half circle of radius 10, flags packed without separators.
        let a = parse_path("M0 10a10 10 0 0110 -10").unwrap();
        let k = &a[0];
        assert_eq!(*k.points.last().unwrap(), (10.0, 0.0));
        assert!(k.points.len() >= 4);
        // A zero radius is a straight line.
        let l = parse_path("M0 0 A0 5 0 0 1 10 0").unwrap();
        assert_eq!(
            l[0].points,
            vec![(0.0, 0.0), (0.0, 0.0), (10.0, 0.0), (10.0, 0.0)]
        );
    }

    #[test]
    fn numbers_take_exponents_signs_and_packed_fractions() {
        let k = parse_path("M1E1,-1.5e-1L.5.5-2-2z").unwrap();
        let p = &k[0].points;
        assert_eq!(p[0], (10.0, -0.15));
        assert_eq!(p[3], (0.5, 0.5));
        assert_eq!(p[6], (-2.0, -2.0));
    }

    #[test]
    fn malformed_and_huge_paths_are_refused() {
        assert!(parse_path("L10 10").is_none());
        assert!(parse_path("M0 0 L10").is_none());
        assert!(parse_path("M0 0 X10 10").is_none());
        assert!(parse_path("M0 0 L1e400 0").is_none());
        let long = format!("M0 0{}", " L1 1".repeat(MAX_PATH_POINTS));
        assert!(parse_path(&long).is_none());
        let many = "M0 0 L1 1 ".repeat(MAX_SHAPE_PATHS + 1);
        assert!(parse_path(&many).is_none());
        // One-point contours are dropped.
        assert_eq!(parse_path("M0 0 M5 5 L6 6").unwrap().len(), 1);
    }

    #[test]
    fn plain_drawings_read_paint_holes_and_shadow() {
        let node = json!({ "nodeType": "g", "children": [
            { "nodeType": "defs", "children": [{ "nodeType": "filter", "children": [
                { "nodeType": "feFlood", "flood-color": "#000000", "flood-opacity": 0.5 },
                { "nodeType": "feGaussianBlur", "stdDeviation": [2, 2] },
                { "nodeType": "feComposite" } ] }] },
            { "nodeType": "use", "xlink:href": "#w", "filter": "url(#f)",
              "data-adornment-type": "drop-shadow", "data-angle": 90, "data-distance": 4 },
            { "nodeType": "g", "children": [
                { "nodeType": "path", "d": "M0,0L10,0 10,10 0,10z M2,2L8,2 8,8z",
                  "fill": "#ff0000", "fill-opacity": 1, "stroke": "#00f", "stroke-width": 2 },
                { "nodeType": "use", "data-reference-type": "text", "data-reference-id": "01" } ] } ] });
        let p = plain(&node).unwrap();
        assert_eq!(p.contours.len(), 2);
        assert_eq!(p.fill.as_deref(), Some("#FF0000"));
        assert_eq!(p.outline, Some(("#0000FF".to_owned(), 2.0)));
        let s = p.shadow.unwrap();
        assert_eq!(s["color"], "#00000080");
        assert_eq!(s["offset_x"], 0.0);
        assert_eq!(s["offset_y"], 4.0);
        assert_eq!(s["blur"], 4.0);
    }

    #[test]
    fn gradients_pictures_and_mixed_paints_are_not_plain() {
        let grad = json!({ "nodeType": "g", "children": [
            { "nodeType": "path", "d": "M0 0L1 1", "fill": "url(#g)" }] });
        assert!(plain(&grad).is_none());
        let picture = json!({ "nodeType": "g", "children": [{ "nodeType": "image" }] });
        assert!(plain(&picture).is_none());
        let mixed = json!({ "nodeType": "g", "children": [
            { "nodeType": "path", "d": "M0 0L1 1", "fill": "#000000" },
            { "nodeType": "path", "d": "M0 0L1 1", "fill": "#FFFFFF" }] });
        assert!(plain(&mixed).is_none());
        let turned = json!({ "nodeType": "path", "d": "M0 0L1 1", "fill": "#000000",
            "transform": [{ "type": "rotate", "args": [30] }] });
        assert!(plain(&turned).is_none());
    }

    #[test]
    fn rectangles_and_ellipses_are_recognised() {
        let rect =
            plain(&json!({ "nodeType": "path", "d": "M0,0L10,0 10,5 0,5z", "fill": "#000" }))
                .unwrap();
        assert_eq!(rect.rectangle(), Some((0.0, 0.0, 10.0, 5.0)));
        let cut =
            plain(&json!({ "nodeType": "path", "d": "M2,0L10,0 10,5 0,5 0,2z", "fill": "#000" }))
                .unwrap();
        assert_eq!(cut.rectangle(), None);
        let k = 0.5523 * 5.0;
        let d = format!(
            "M5,0C{a},0 10,{b} 10,5C10,{a2} {a},10 5,10C{c},10 0,{a2} 0,5C0,{b} {c},0 5,0z",
            a = 5.0 + k,
            b = 5.0 - k,
            a2 = 5.0 + k,
            c = 5.0 - k
        );
        assert!(is_ellipse(
            &json!({ "nodeType": "g", "children": [{ "nodeType": "path", "d": d }] })
        ));
        assert!(!is_ellipse(
            &json!({ "nodeType": "path", "d": "M0,0L10,0 10,5 0,5z" })
        ));
    }

    #[test]
    fn svg_documents_skip_text_references_and_escape_values() {
        let node = json!({ "nodeType": "g", "className": "eventable", "children": [
            { "nodeType": "linearGradient", "id": "g", "gradientTransform": [{ "type": "rotate", "args": [90] }],
              "children": [{ "nodeType": "stop", "offset": "0", "stop-color": "#fff" }] },
            { "nodeType": "path", "d": "M0 0L1 1", "fill": "url(#g)", "data-x": "1", "onload": "x",
              "class": "a\"<" },
            { "nodeType": "use", "xlink:href": "https://example.invalid/x.svg#a" },
            { "nodeType": "use", "data-reference-type": "text", "data-reference-id": "01" },
            { "nodeType": "script", "children": ["alert(1)"] },
            { "nodeType": "text", "font-family": "Name Charset0_vABC", "children": [
                { "nodeType": "tspan", "x": "1 2", "y": 3, "children": ["a<b"] }] } ] });
        let svg = svg_document(&node, (0.0, 0.0, 10.0, 20.0)).unwrap();
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(svg.contains("viewBox=\"0 0 10 20\""));
        assert!(svg.contains("gradientTransform=\"rotate(90)\""));
        assert!(svg.contains("class=\"a&quot;&lt;\""));
        assert!(!svg.contains("onload"));
        assert!(!svg.contains("example.invalid"));
        assert!(!svg.contains("data-x"));
        assert_eq!(svg.matches("<use").count(), 1);
        assert!(!svg.contains("script"));
        assert!(svg.contains("font-family=\"Name\""));
        assert!(svg.contains(">a&lt;b</tspan>"));
    }

    #[test]
    fn svg_assets_are_rewritten_through_the_allowlist() {
        let asset = r##"<svg:svg xmlns:svg="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 10 10" onload="alert(1)">
            <svg:script>alert(2)</svg:script>
            <svg:defs><svg:style>.a { fill: #f00 }</svg:style><svg:style>@import url(https://x.invalid/a.css);</svg:style></svg:defs>
            <svg:g class="a" onclick="alert(3)"><svg:path d="M0 0L1 1" fill="url(#g)" stroke="url(https://x.invalid/p)"/></svg:g>
            <svg:use xlink:href="https://x.invalid/x.svg#a"/><svg:use xlink:href="#ok"/>
            <svg:foreignObject><div>hi</div></svg:foreignObject>
            <svg:animate attributeName="href" to="javascript:alert(4)"/><svg:set attributeName="x" to="1"/>
            <svg:image href="javascript:alert(5)"/>
            <svg:a href="javascript:alert(6)"><svg:path d="M0 0"/></svg:a>
        </svg:svg>"##;
        let out = sanitize_svg(asset).unwrap();
        assert!(out.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(out.contains("viewBox=\"0 0 10 10\""));
        for gone in [
            "script",
            "alert",
            "onload",
            "onclick",
            "foreignObject",
            "animate",
            "<set",
            "x.invalid",
            "@import",
            "<image",
            "<a ",
        ] {
            assert!(!out.contains(gone), "{gone} in {out}");
        }
        assert!(out.contains(".a { fill: #f00 }"));
        assert!(out.contains("fill=\"url(#g)\""));
        assert!(out.contains("href=\"#ok\""));
        assert!(sanitize_svg("<html><script/></html>").is_none());
        assert!(sanitize_svg("<!DOCTYPE svg [<!ENTITY a \"b\">]><svg>&a;</svg>").is_none());
        assert!(sanitize_svg("not xml at all").is_none());
    }

    /// CSS that reaches outside the drawing, spelled the ways a plain `url(` check misses.
    const BYPASSES: &[&str] = &[
        r"fill: u\72l(https://x.invalid/a)",
        r#"@\69mport "https://x.invalid/a.css""#,
        r#"@import "https://x.invalid/a.css""#,
        r#"fill: image-set("https://x.invalid/a.png" 1x)"#,
        r#"fill: -webkit-image-set("https://x.invalid/a.png" 1x)"#,
        r#"fill: image("https://x.invalid/a.png")"#,
        r#"fill: src("https://x.invalid/a.png")"#,
        "fill: URL( 'https://x.invalid/a' )",
        "fill: u\u{1}rl(https://x.invalid/a)",
        "fill: image-s\u{0}et(\"https://x.invalid/a.png\" 1x)",
        "fill: ja\u{1}vascript:alert(1)",
        "fill: u\u{7f}rl(https://x.invalid/a)",
        "fill: u\u{85}rl(https://x.invalid/a)",
    ];

    #[test]
    fn css_escapes_and_image_functions_are_refused_in_assets() {
        let mut read_with_control = 0;
        for bad in BYPASSES {
            let asset = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg"><style>.a {{ {bad} }}</style><path d="M0 0L1 1" style="{bad}" fill="{bad}"/></svg>"#,
                bad = bad.replace('"', "&quot;")
            );
            // A control character may already make the XML unreadable: refused as a whole.
            let Some(out) = sanitize_svg(&asset) else {
                assert!(bad.chars().any(char::is_control), "{bad}");
                continue;
            };
            if bad.chars().any(char::is_control) {
                read_with_control += 1;
            }
            assert!(!out.contains("x.invalid"), "{bad}: {out}");
            assert!(!out.contains("javascript"), "{bad}: {out}");
            assert!(!out.contains("<style"), "{bad}: {out}");
        }
        // U+0085 is a legal XML character: the asset is read and the value refused by the check.
        assert!(read_with_control >= 1);
    }

    #[test]
    fn css_escapes_and_image_functions_are_refused_in_drawings() {
        for bad in BYPASSES {
            let node = json!({ "nodeType": "g", "children": [
                { "nodeType": "style", "children": [format!(".a {{ {bad} }}")] },
                { "nodeType": "path", "d": "M0 0L1 1", "fill": bad, "stroke": bad,
                  "style": { "fill": bad } } ] });
            let svg = svg_document(&node, (0.0, 0.0, 1.0, 1.0)).unwrap();
            assert!(!svg.contains("x.invalid"), "{bad}: {svg}");
            assert!(!svg.contains("javascript"), "{bad}: {svg}");
        }
    }

    #[test]
    fn long_or_busy_path_data_is_refused() {
        let long = format!("M0 0 L{}", "1".repeat(MAX_PATH_D_BYTES));
        assert!(parse_path(&long).is_none());
        // One-point contours are dropped but still count as work.
        let busy = "M0 0".repeat(MAX_PATH_COMMANDS + 1);
        assert!(parse_path(&busy).is_none());
        let node = json!({ "nodeType": "path", "d": "M0 0L1 1", "fill": "#000", "opacity": 0.5 });
        assert!(plain(&node).is_none());
    }

    #[test]
    fn long_attribute_values_are_not_written() {
        let node =
            json!({ "nodeType": "path", "d": "M0 0L1 1", "class": "a".repeat(MAX_ATTR_BYTES + 1) });
        let svg = svg_document(&node, (0.0, 0.0, 1.0, 1.0)).unwrap();
        assert!(!svg.contains("class="));
    }
}
