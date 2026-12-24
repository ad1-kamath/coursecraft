//! Visual and geometric QA suite for every [`ShapeKind`] in CourseCraft.
//!
//! Both tests are `#[ignore]` so they do not run in normal CI:
//! ```sh
//! cargo test -p coursecraft-render -j 4 shape_qa -- --ignored --nocapture
//! ```

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use coursecraft_course::{
    Align, Autofit, Color, Course, DashStyle, LineJoin, Object, ObjectKind, Outline,
    Rect as ModelRect, RevisitMode, ShapeKind, ShapeText, Slide, TextStyle, Timing, VAlign,
    adjust_spec, shape_allows_text, shape_info, shape_label,
};

use crate::media::{MediaFetch, MediaSource};
use crate::offscreen::{RenderMode, RenderOptions, encode_png, render_slide_rgba};
use crate::shape_fill::even_odd_area;
use crate::shape_geometry::{Pt, shape_contours_adjusted, shape_text_rect};

const OUT_DIR: &str = "/Users/aditya/Documents/Claude Projects/ScormCraft/target/shape-qa";
const PNG_DIR: &str = "/Users/aditya/Documents/Claude Projects/ScormCraft/target/shape-qa/png";

const SWEEP_SIZES: [(f32, f32); 6] = [
    (200.0, 160.0),
    (100.0, 100.0),
    (60.0, 180.0),
    (300.0, 80.0),
    (24.0, 24.0),
    (1000.0, 40.0),
];

fn tail_may_escape(kind: ShapeKind) -> bool {
    matches!(
        kind,
        ShapeKind::CalloutRectangle
            | ShapeKind::CalloutRounded
            | ShapeKind::CalloutOval
            | ShapeKind::CalloutLine
            | ShapeKind::CalloutLineBent
            | ShapeKind::CalloutLineDoubleBent
    )
}

fn adjust_cases(kind: ShapeKind) -> Vec<(String, Vec<f32>)> {
    let spec = adjust_spec(kind);
    let mut cases = vec![("default".to_owned(), Vec::new())];
    let n = spec.count();
    for i in 0..n {
        let mut at_min = spec.defaults.to_vec();
        at_min[i] = spec.min[i];
        cases.push((format!("adj{i}=min({})", spec.min[i]), at_min));

        let mut at_max = spec.defaults.to_vec();
        at_max[i] = spec.max[i];
        cases.push((format!("adj{i}=max({})", spec.max[i]), at_max));
    }
    if n > 1 {
        cases.push(("all=min".to_owned(), spec.min.to_vec()));
        cases.push(("all=max".to_owned(), spec.max.to_vec()));
    }
    cases
}

fn contour_bbox(pts: &[Pt]) -> (f32, f32, f32, f32) {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for &(x, y) in pts {
        if x.is_finite() && y.is_finite() {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    (min_x, min_y, max_x, max_y)
}

fn orient(a: Pt, b: Pt, c: Pt) -> f64 {
    let (ax, ay) = (f64::from(a.0), f64::from(a.1));
    let (bx, by) = (f64::from(b.0), f64::from(b.1));
    let (cx, cy) = (f64::from(c.0), f64::from(c.1));
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}

fn segments_properly_intersect(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    let o1 = orient(a, b, c);
    let o2 = orient(a, b, d);
    let o3 = orient(c, d, a);
    let o4 = orient(c, d, b);
    let eps = 1e-6;
    ((o1 > eps && o2 < -eps) || (o1 < -eps && o2 > eps))
        && ((o3 > eps && o4 < -eps) || (o3 < -eps && o4 > eps))
}

fn find_self_intersections(pts: &[Pt]) -> Vec<(usize, usize)> {
    let n = pts.len();
    if n < 4 {
        return Vec::new();
    }
    let mut hits = Vec::new();
    // Skip very dense contours? 256 pts is fine (<= 32k pairs).
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        for j in (i + 2)..n {
            if i == 0 && j + 1 == n {
                continue;
            }
            let c = pts[j];
            let d = pts[(j + 1) % n];
            if segments_properly_intersect(a, b, c, d) {
                hits.push((i, j));
                if hits.len() >= 3 {
                    return hits;
                }
            }
        }
    }
    hits
}

/// Detect consecutive runs of >= 3 points pinned onto the exact frame border.
/// This catches curves/circles flattened by `clean_contour` clamping to [0, w] x [0, h].
#[allow(clippy::type_complexity)]
fn find_boundary_clamped_runs(pts: &[Pt], w: f32, h: f32) -> Vec<(&'static str, usize, f32)> {
    let n = pts.len();
    if n < 6 {
        return Vec::new();
    }
    let edges: [(&'static str, Box<dyn Fn(Pt) -> bool>); 4] = [
        ("top(y=0)", Box::new(|p: Pt| p.1.abs() < 1e-4)),
        ("bottom(y=h)", Box::new(move |p: Pt| (p.1 - h).abs() < 1e-4)),
        ("left(x=0)", Box::new(|p: Pt| p.0.abs() < 1e-4)),
        ("right(x=w)", Box::new(move |p: Pt| (p.0 - w).abs() < 1e-4)),
    ];
    let mut found = Vec::new();
    for (name, pred) in &edges {
        // Walk circularly twice (starting from a point NOT on the edge if possible).
        let Some(start) = (0..n).position(|i| !pred(pts[i])) else {
            found.push((*name, n, 0.0));
            continue;
        };
        let mut run_len = 0usize;
        let mut run_start = 0usize;
        for step in 0..=n {
            let idx = (start + step) % n;
            if pred(pts[idx]) {
                if run_len == 0 {
                    run_start = idx;
                }
                run_len += 1;
            } else {
                if run_len >= 3 {
                    // Measure chord span of the flat run.
                    let first = pts[run_start];
                    let last = pts[(run_start + run_len - 1) % n];
                    let span = ((last.0 - first.0).powi(2) + (last.1 - first.1).powi(2)).sqrt();
                    found.push((*name, run_len, span));
                }
                run_len = 0;
            }
        }
    }
    found
}

/// Returns true if a contour looks like a full closed circle/ellipse sampled at many points
/// (distance from bbox center normalized by rx, ry stays very close to 1.0).
fn looks_elliptical(pts: &[Pt]) -> Option<(f32, f32, f32)> {
    if pts.len() < 24 {
        return None;
    }
    let (min_x, min_y, max_x, max_y) = contour_bbox(pts);
    let rx = (max_x - min_x) * 0.5;
    let ry = (max_y - min_y) * 0.5;
    if rx <= 1e-3 || ry <= 1e-3 {
        return None;
    }
    let cx = (min_x + max_x) * 0.5;
    let cy = (min_y + max_y) * 0.5;
    let mut max_err = 0.0_f32;
    for &(x, y) in pts {
        let nx = (x - cx) / rx;
        let ny = (y - cy) / ry;
        let r = (nx * nx + ny * ny).sqrt();
        max_err = max_err.max((r - 1.0).abs());
    }
    if max_err < 0.03 {
        Some((rx * 2.0, ry * 2.0, max_err))
    } else {
        None
    }
}

/// Even-odd point-in-polygon test against all contours.
fn point_in_contours(contours: &[Vec<Pt>], px: f32, py: f32) -> bool {
    let mut inside = false;
    for contour in contours {
        let n = contour.len();
        if n < 3 {
            continue;
        }
        let mut j = n - 1;
        for i in 0..n {
            let (xi, yi) = contour[i];
            let (xj, yj) = contour[j];
            if ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi) + xi) {
                inside = !inside;
            }
            j = i;
        }
    }
    inside
}

/// Check if a contour's bounding box is close to `frame_w x frame_h` or if it's a circle
/// clipped asymmetrically (e.g., max distance differs by > 2% from min on the frame edge).
fn is_flattening_circle(pts: &[Pt], w: f32, h: f32) -> Option<String> {
    let n = pts.len();
    if n < 20 {
        return None;
    }
    let (min_x, min_y, max_x, max_y) = contour_bbox(pts);
    let bw = max_x - min_x;
    let bh = max_y - min_y;
    if bw <= 1e-3 || bh <= 1e-3 {
        return None;
    }
    // Check if the majority of points lie on an ellipse/circle EXCEPT one edge is flat.
    let runs = find_boundary_clamped_runs(pts, w, h);
    if !runs.is_empty() {
        let (edge, count, span) = runs[0];
        if count >= 3 && span > 0.5 {
            return Some(format!(
                "boundary_flat {edge} ({count} pts, span={span:.2}px, bbox={bw:.1}x{bh:.1})"
            ));
        }
    }
    None
}

#[derive(Default)]
struct KindFindings {
    empty: Vec<String>,
    tiny_contour: Vec<String>,
    non_finite: Vec<String>,
    outside_default: Vec<String>,
    outside_adj: Vec<String>,
    zero_area: Vec<String>,
    self_intersect: Vec<String>,
    boundary_flat: Vec<String>,
    non_square_circle: Vec<String>,
    text_rect_issue: Vec<String>,
}

impl KindFindings {
    fn total_issues(&self) -> usize {
        self.empty.len()
            + self.tiny_contour.len()
            + self.non_finite.len()
            + self.outside_default.len()
            + self.outside_adj.len()
            + self.zero_area.len()
            + self.self_intersect.len()
            + self.boundary_flat.len()
            + self.non_square_circle.len()
            + self.text_rect_issue.len()
    }
}

#[test]
#[ignore]
#[allow(clippy::cognitive_complexity)]
fn shape_qa_geometry_sweep() {
    fs::create_dir_all(OUT_DIR).expect("create shape-qa dir");

    let mut report = String::new();
    let _ = writeln!(report, "CourseCraft Shape Geometry QA Sweep");
    let _ = writeln!(report, "===================================");
    let _ = writeln!(report, "Shapes checked: {}", ShapeKind::ALL.len());
    let _ = writeln!(
        report,
        "Sizes: 200x160, 100x100, 60x180, 300x80, 24x24, 1000x40"
    );
    let _ = writeln!(
        report,
        "Adjustments: default, each adj[i] at min/max, all min/all max (if >1 adj)"
    );
    let _ = writeln!(report, "Outside tolerance: 0.01 px\n");

    let mut all_findings: BTreeMap<String, KindFindings> = BTreeMap::new();
    let mut kinds_with_issues = 0usize;

    // Shapes where non-square ellipses in non-square frames are expected by design
    // (because they fill the frame `w x h`).
    let frame_stretched_ellipse = |kind: ShapeKind| {
        matches!(
            kind,
            ShapeKind::Ellipse
                | ShapeKind::Donut
                | ShapeKind::Pie
                | ShapeKind::Chord
                | ShapeKind::BlockArc
                | ShapeKind::Arc
                | ShapeKind::NoSymbol
                | ShapeKind::FlowConnector
                | ShapeKind::FlowSummingJunction
                | ShapeKind::FlowOr
                | ShapeKind::Target
                | ShapeKind::Clock
                | ShapeKind::CheckCircle
                | ShapeKind::CrossCircle
                | ShapeKind::InfoCircle
                | ShapeKind::QuestionCircle
                | ShapeKind::PlayCircle
                | ShapeKind::PauseCircle
                | ShapeKind::StarBadge
                | ShapeKind::CalloutOval
                | ShapeKind::Gear
                | ShapeKind::Magnifier
                | ShapeKind::LocationPin
                | ShapeKind::Person
                | ShapeKind::Lock
                | ShapeKind::Key
                | ShapeKind::FlowMagneticDisk
                | ShapeKind::FlowDirectAccess
                | ShapeKind::FlowSequentialAccess
                | ShapeKind::Can
                | ShapeKind::ScrollVertical
                | ShapeKind::ScrollHorizontal
                | ShapeKind::Smiley
                | ShapeKind::Moon
                | ShapeKind::Sun
                | ShapeKind::Heart
        )
    };

    for &kind in ShapeKind::ALL {
        let mut f = KindFindings::default();
        let allow_tail = tail_may_escape(kind);
        let adj_list = adjust_cases(kind);

        for &(w, h) in &SWEEP_SIZES {
            // Check shape_text_rect on default adjustments
            let allows_text = shape_allows_text(kind);
            let (tx, ty, tw, th) = shape_text_rect(kind, w, h, &[]);
            if !allows_text {
                if tw > 0.0 || th > 0.0 {
                    f.text_rect_issue
                        .push(format!("{w}x{h}: non-empty text rect on Line shape"));
                }
            } else {
                if tw <= 0.0 || th <= 0.0 || !tx.is_finite() || !ty.is_finite() {
                    f.text_rect_issue.push(format!(
                        "{w}x{h}: empty/invalid text rect ({tx},{ty},{tw},{th})"
                    ));
                } else if tx < -0.01 || ty < -0.01 || tx + tw > w + 0.01 || ty + th > h + 0.01 {
                    f.text_rect_issue.push(format!(
                        "{w}x{h}: text rect ({tx:.1},{ty:.1},{tw:.1},{th:.1}) outside frame"
                    ));
                }
            }

            for (adj_name, adj_vals) in &adj_list {
                let is_default = adj_name == "default";
                let contours = shape_contours_adjusted(kind, w, h, adj_vals);
                if contours.is_empty() {
                    f.empty.push(format!("{w}x{h} [{adj_name}]"));
                    continue;
                }

                // Check text rect center is inside default contour (only on 200x160 & 100x100)
                if is_default
                    && allows_text
                    && tw > 0.0
                    && th > 0.0
                    && ((w == 200.0 && h == 160.0) || (w == 100.0 && h == 100.0))
                {
                    let cx = tx + tw * 0.5;
                    let cy = ty + th * 0.5;
                    let corners = [
                        (tx + 2.0, ty + 2.0),
                        (tx + tw - 2.0, ty + 2.0),
                        (tx + tw - 2.0, ty + th - 2.0),
                        (tx + 2.0, ty + th - 2.0),
                    ];
                    let center_in = point_in_contours(&contours, cx, cy);
                    let corners_out: Vec<usize> = corners
                        .iter()
                        .enumerate()
                        .filter(|&(_, &(px, py))| !point_in_contours(&contours, px, py))
                        .map(|(i, _)| i)
                        .collect();
                    if !center_in || !corners_out.is_empty() {
                        f.text_rect_issue.push(format!(
                            "{w}x{h}: text_rect({tx:.1},{ty:.1},{tw:.1},{th:.1}) center_in={center_in} corners_out={corners_out:?}"
                        ));
                    }
                }

                let area = even_odd_area(&contours);
                if !area.is_finite() || area <= 0.0 {
                    f.zero_area
                        .push(format!("{w}x{h} [{adj_name}] area={area}"));
                }

                let mut out_min_x = 0.0_f32;
                let mut out_min_y = 0.0_f32;
                let mut out_max_x = 0.0_f32;
                let mut out_max_y = 0.0_f32;
                let mut out_count = 0usize;

                for (ci, contour) in contours.iter().enumerate() {
                    if contour.len() < 3 {
                        f.tiny_contour
                            .push(format!("{w}x{h} [{adj_name}] c{ci} len={}", contour.len()));
                    }
                    for &(x, y) in contour {
                        if !x.is_finite() || !y.is_finite() {
                            f.non_finite
                                .push(format!("{w}x{h} [{adj_name}] c{ci} ({x},{y})"));
                            continue;
                        }
                        if x < -0.01 || y < -0.01 || x > w + 0.01 || y > h + 0.01 {
                            out_count += 1;
                            out_min_x = out_min_x.min(x);
                            out_min_y = out_min_y.min(y);
                            out_max_x = out_max_x.max(x - w);
                            out_max_y = out_max_y.max(y - h);
                        }
                    }

                    // Self-intersections
                    let self_hits = find_self_intersections(contour);
                    if !self_hits.is_empty() {
                        f.self_intersect.push(format!(
                            "{w}x{h} [{adj_name}] c{ci} ({} pts) hits={self_hits:?}",
                            contour.len()
                        ));
                    }

                    // Boundary-clamped flat runs (catches #60/#61-style flattening)
                    if let Some(msg) = is_flattening_circle(contour, w, h) {
                        f.boundary_flat
                            .push(format!("{w}x{h} [{adj_name}] c{ci}: {msg}"));
                    }

                    // Check elliptical contours that shouldn't be squished
                    if let Some((ew, eh, err)) = looks_elliptical(contour) {
                        let ratio = (ew.max(eh)) / (ew.min(eh)).max(1e-3);
                        let is_square_frame = (w - h).abs() < 1e-3;
                        if is_square_frame && ratio > 1.05 {
                            f.non_square_circle.push(format!(
                                "{w}x{h} [{adj_name}] c{ci}: {ew:.1}x{eh:.1} ratio={ratio:.2} (err={err:.3}) on square frame"
                            ));
                        } else if !is_square_frame && !frame_stretched_ellipse(kind) && ratio > 1.05
                        {
                            f.non_square_circle.push(format!(
                                "{w}x{h} [{adj_name}] c{ci}: {ew:.1}x{eh:.1} ratio={ratio:.2} (err={err:.3}) on non-square frame"
                            ));
                        }
                    }
                }

                if out_count > 0 {
                    let tag = if allow_tail {
                        "tail_allowed"
                    } else {
                        "BUG_OUTSIDE"
                    };
                    let msg = format!(
                        "{w}x{h} [{adj_name}] {tag}: {out_count} pts out (dx=[{out_min_x:.2}, +{out_max_x:.2}], dy=[{out_min_y:.2}, +{out_max_y:.2}])"
                    );
                    if is_default && !allow_tail {
                        f.outside_default.push(msg);
                    } else if is_default && allow_tail {
                        f.outside_adj.push(msg);
                    } else if !allow_tail {
                        f.outside_default.push(msg);
                    } else {
                        f.outside_adj.push(msg);
                    }
                }
            }
        }

        if f.total_issues() > 0 {
            kinds_with_issues += 1;
        }
        all_findings.insert(format!("{kind:?}"), f);
    }

    // Summary table
    let _ = writeln!(
        report,
        "Shapes with any finding: {} / {}\n",
        kinds_with_issues,
        ShapeKind::ALL.len()
    );
    let _ = writeln!(
        report,
        "{:<26} {:<24} {:<18} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5}",
        "ShapeKind",
        "Label",
        "Category",
        "Emp",
        "Tiny",
        "NaN",
        "Out!",
        "Tail",
        "Area",
        "Xsec",
        "Flat",
        "Text"
    );
    let _ = writeln!(report, "{}", "-".repeat(130));

    for &kind in ShapeKind::ALL {
        let key = format!("{kind:?}");
        let f = &all_findings[&key];
        let info = shape_info(kind);
        let cat = info.map_or("?", |i| i.category.label());
        let label = shape_label(kind);
        let _ = writeln!(
            report,
            "{:<26} {:<24} {:<18} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5}",
            key,
            label,
            cat,
            f.empty.len(),
            f.tiny_contour.len(),
            f.non_finite.len(),
            f.outside_default.len(),
            f.outside_adj.len(),
            f.zero_area.len(),
            f.self_intersect.len(),
            f.boundary_flat.len(),
            f.text_rect_issue.len(),
        );
    }

    let _ = writeln!(report, "\n\nDETAILED FINDINGS\n=================\n");
    for &kind in ShapeKind::ALL {
        let key = format!("{kind:?}");
        let f = &all_findings[&key];
        if f.total_issues() == 0 {
            continue;
        }
        let info = shape_info(kind);
        let cat = info.map_or("?", |i| i.category.label());
        let _ = writeln!(report, "## {key} — \"{}\" ({cat})", shape_label(kind));
        let dump = |buf: &mut String, title: &str, items: &[String]| {
            if items.is_empty() {
                return;
            }
            let _ = writeln!(buf, "  [{title}] ({})", items.len());
            for item in items.iter().take(24) {
                let _ = writeln!(buf, "    - {item}");
            }
            if items.len() > 24 {
                let _ = writeln!(buf, "    - ... ({} more)", items.len() - 24);
            }
        };
        dump(&mut report, "EMPTY", &f.empty);
        dump(&mut report, "TINY_CONTOUR", &f.tiny_contour);
        dump(&mut report, "NON_FINITE", &f.non_finite);
        dump(&mut report, "OUTSIDE_FRAME", &f.outside_default);
        dump(&mut report, "CALLOUT_TAIL_OUTSIDE", &f.outside_adj);
        dump(&mut report, "ZERO_AREA", &f.zero_area);
        dump(&mut report, "SELF_INTERSECT", &f.self_intersect);
        dump(&mut report, "BOUNDARY_FLAT", &f.boundary_flat);
        dump(&mut report, "NON_SQUARE_CIRCLE", &f.non_square_circle);
        dump(&mut report, "TEXT_RECT", &f.text_rect_issue);
        let _ = writeln!(report);
    }

    let out_path = Path::new(OUT_DIR).join("geometry.txt");
    fs::write(&out_path, &report).expect("write geometry.txt");
    println!("Wrote {} ({} bytes)", out_path.display(), report.len());
    println!(
        "Shapes with findings: {kinds_with_issues} / {}",
        ShapeKind::ALL.len()
    );
}

// ============================================================================
// Offscreen PNG contact sheet rendering
// ============================================================================

struct NoMedia;
impl MediaSource for NoMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

fn empty_object(id: &str, name: &str, kind: ObjectKind, frame: ModelRect) -> Object {
    Object {
        former_group: None,
        place: None,
        button_set: None,
        id: id.to_owned(),
        name: name.to_owned(),
        kind,
        frame,
        stretch: false,
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".to_owned(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
    }
}

fn make_outline(hex: &str, width: f32) -> Outline {
    Outline {
        color: Color(hex.to_owned()),
        width,
        dash: DashStyle::Solid,
        dash_pattern: None,
        join: LineJoin::Miter,
        miter_limit: None,
    }
}

fn make_label(id: &str, text: &str, frame: ModelRect) -> Object {
    empty_object(
        id,
        text,
        ObjectKind::Text {
            fill: None,
            text: text.to_owned(),
            style: TextStyle {
                size: 10.5,
                color: Color("#0F172A".to_owned()),
                align: Align::Center,
                valign: VAlign::Top,
                ..TextStyle::default()
            },
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: Autofit::None,
            text_style: None,
            outline: None,
            point_text: false,
        },
        frame,
    )
}

fn make_frame_border(id: &str, frame: ModelRect) -> Object {
    empty_object(
        id,
        id,
        ObjectKind::Shape {
            shape: ShapeKind::Rectangle,
            fill: Color("#00000000".to_owned()),
            fill_style: None,
            outline: Some(make_outline("#E11D48", 1.0)),
            text: None,
            adjust: Vec::new(),
            reflection: None,
            soft_edge: None,
            effect_3d: None,
        },
        frame,
    )
}

fn make_shape(
    id: &str,
    kind: ShapeKind,
    frame: ModelRect,
    outline_width: f32,
    text: Option<&str>,
    adjust: Vec<f32>,
) -> Object {
    let shape_text = text.map(|t| ShapeText {
        text: t.to_owned(),
        style: TextStyle {
            size: 13.0,
            color: Color("#0F172A".to_owned()),
            align: Align::Center,
            valign: VAlign::Middle,
            ..TextStyle::default()
        },
        runs: Vec::new(),
        paragraphs: Vec::new(),
        autofit: Autofit::None,
    });
    empty_object(
        id,
        shape_label(kind),
        ObjectKind::Shape {
            shape: kind,
            fill: Color("#D6E4F7".to_owned()),
            fill_style: None,
            outline: Some(make_outline("#1E293B", outline_width)),
            text: shape_text,
            adjust,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
        },
        frame,
    )
}

struct SheetSpec<'a> {
    prefix: &'a str,
    title: &'a str,
    cols: usize,
    rows: usize,
    shape_w: f32,
    shape_h: f32,
    pad_x: f32,
    pad_top: f32,
    label_h: f32,
    outline_w: f32,
    text: Option<&'a str>,
    items: Vec<(ShapeKind, String, Vec<f32>)>,
}

fn render_sheet_group(spec: &SheetSpec<'_>) {
    let per_sheet = spec.cols * spec.rows;
    let cell_w = spec.shape_w + spec.pad_x * 2.0;
    let cell_h = spec.pad_top + spec.shape_h + spec.label_h + 10.0;
    let margin = 16.0_f32;
    let header_h = 30.0_f32;
    let slide_w = (margin * 2.0 + spec.cols as f32 * cell_w).ceil();
    let slide_h = (header_h + margin + spec.rows as f32 * cell_h).ceil();
    assert!(
        slide_w <= 2000.0 && slide_h <= 2000.0,
        "sheet {} too large: {slide_w}x{slide_h}",
        spec.prefix
    );

    let total_sheets = spec.items.len().div_ceil(per_sheet);
    for (sheet_idx, chunk) in spec.items.chunks(per_sheet).enumerate() {
        let mut objects = Vec::new();
        objects.push(empty_object(
            "hdr",
            "Header",
            ObjectKind::Text {
                fill: None,
                text: format!(
                    "{} — sheet {}/{} ({} shapes, frame {}x{}, outline {}px)",
                    spec.title,
                    sheet_idx + 1,
                    total_sheets,
                    chunk.len(),
                    spec.shape_w as u32,
                    spec.shape_h as u32,
                    spec.outline_w
                ),
                style: TextStyle {
                    size: 14.0,
                    color: Color("#0F172A".to_owned()),
                    align: Align::Left,
                    valign: VAlign::Middle,
                    bold: true,
                    ..TextStyle::default()
                },
                runs: Vec::new(),
                paragraphs: Vec::new(),
                autofit: Autofit::None,
                text_style: None,
                outline: None,
                point_text: false,
            },
            ModelRect {
                x: margin,
                y: 4.0,
                w: slide_w - margin * 2.0,
                h: 24.0,
            },
        ));

        for (i, (kind, label, adjust)) in chunk.iter().enumerate() {
            let col = i % spec.cols;
            let row = i / spec.cols;
            let cx = margin + col as f32 * cell_w;
            let cy = header_h + row as f32 * cell_h;
            let frame = ModelRect {
                x: cx + spec.pad_x,
                y: cy + spec.pad_top,
                w: spec.shape_w,
                h: spec.shape_h,
            };
            objects.push(make_shape(
                &format!("s{i}"),
                *kind,
                frame,
                spec.outline_w,
                spec.text,
                adjust.clone(),
            ));
            // Red frame box drawn AFTER the shape so clipping/overhang against frame is obvious.
            objects.push(make_frame_border(&format!("b{i}"), frame));
            objects.push(make_label(
                &format!("l{i}"),
                label,
                ModelRect {
                    x: cx + 2.0,
                    y: cy + spec.pad_top + spec.shape_h + 6.0,
                    w: cell_w - 4.0,
                    h: spec.label_h,
                },
            ));
        }

        let mut course = Course::from_json(&format!(
            r##"{{
                "schema_version": 1,
                "id": "shape-qa",
                "title": "Shape QA",
                "slide_size": {{ "w": {}, "h": {} }},
                "scenes": [{{
                    "id": "sc1",
                    "title": "QA",
                    "slides": []
                }}]
            }}"##,
            slide_w as u32, slide_h as u32
        ))
        .expect("base course");

        let slide_id = format!("{}_{:02}", spec.prefix, sheet_idx + 1);
        course.scenes[0].slides.push(Slide {
            hide_from_menu: false,
            hide_master_graphics: false,
            hidden_placeholders: Vec::new(),
            preserve: false,
            cursor: None,
            title_from_slide: None,
            id: slide_id.clone(),
            uid: String::new(),
            title: slide_id.clone(),
            duration_ms: 1000,
            background: Some(Color("#FFFFFF".to_owned())),
            background_fill: None,
            objects,
            layers: Vec::new(),
            triggers: Vec::new(),
            question: None,
            draw: None,
            transition: None,
            notes: String::new(),
            master: None,
            revisit: RevisitMode::Auto,
            player: None,
            cue_points: Vec::new(),
            groups: Vec::new(),
            pack: String::new(),
        });

        let opts = RenderOptions {
            width: slide_w as u32,
            mode: RenderMode::Authoring,
            layers: Vec::new(),
            at_ms: None,
        };
        let img = render_slide_rgba(&course, &slide_id, &opts, &NoMedia).expect("render slide");
        let png = encode_png(&img).expect("encode png");
        let path = Path::new(PNG_DIR).join(format!("{slide_id}.png"));
        fs::write(&path, &png).expect("write png");
        println!(
            "Wrote {} ({}x{}, {} bytes)",
            path.display(),
            img.width,
            img.height,
            png.len()
        );
    }
}

#[test]
#[ignore]
fn shape_qa_render_contact_sheets() {
    fs::create_dir_all(PNG_DIR).expect("create png dir");

    let all_items: Vec<(ShapeKind, String, Vec<f32>)> = ShapeKind::ALL
        .iter()
        .map(|&k| (k, shape_label(k).to_owned(), Vec::new()))
        .collect();

    let text_items: Vec<(ShapeKind, String, Vec<f32>)> = ShapeKind::ALL
        .iter()
        .copied()
        .filter(|&k| shape_allows_text(k))
        .map(|k| (k, shape_label(k).to_owned(), Vec::new()))
        .collect();

    // 1:1 (8x6 = 48/sheet -> 4 sheets, ~1600x1270)
    render_sheet_group(&SheetSpec {
        prefix: "1x1",
        title: "1:1 Aspect (2px outline)",
        cols: 8,
        rows: 6,
        shape_w: 140.0,
        shape_h: 140.0,
        pad_x: 28.0,
        pad_top: 14.0,
        label_h: 32.0,
        outline_w: 2.0,
        text: None,
        items: all_items.clone(),
    });

    // 2:1 (7x7 = 49/sheet -> 4 sheets, ~1680x1150)
    render_sheet_group(&SheetSpec {
        prefix: "2x1",
        title: "2:1 Aspect (2px outline)",
        cols: 7,
        rows: 7,
        shape_w: 180.0,
        shape_h: 90.0,
        pad_x: 26.0,
        pad_top: 14.0,
        label_h: 30.0,
        outline_w: 2.0,
        text: None,
        items: all_items.clone(),
    });

    // 1:2 (10x5 = 50/sheet -> 4 sheets, ~1400x1150)
    render_sheet_group(&SheetSpec {
        prefix: "1x2",
        title: "1:2 Aspect (2px outline)",
        cols: 10,
        rows: 5,
        shape_w: 76.0,
        shape_h: 152.0,
        pad_x: 30.0,
        pad_top: 14.0,
        label_h: 36.0,
        outline_w: 2.0,
        text: None,
        items: all_items.clone(),
    });

    // 8px outline at 1:1 (8x6 = 48/sheet -> 4 sheets, ~1600x1270)
    render_sheet_group(&SheetSpec {
        prefix: "outline8",
        title: "1:1 Aspect (8px outline)",
        cols: 8,
        rows: 6,
        shape_w: 140.0,
        shape_h: 140.0,
        pad_x: 28.0,
        pad_top: 14.0,
        label_h: 32.0,
        outline_w: 8.0,
        text: None,
        items: all_items.clone(),
    });

    // Text in shapes (only text-capable shapes, 160x120, 8x6 -> 4 sheets)
    render_sheet_group(&SheetSpec {
        prefix: "text",
        title: "Text Inside Shapes",
        cols: 8,
        rows: 6,
        shape_w: 160.0,
        shape_h: 120.0,
        pad_x: 20.0,
        pad_top: 12.0,
        label_h: 30.0,
        outline_w: 2.0,
        text: Some("Sample Text"),
        items: text_items,
    });

    // Extreme adjustments for all adjustable shapes (min and max)
    let mut adj_items = Vec::new();
    for &k in ShapeKind::ALL {
        let spec = adjust_spec(k);
        if spec.count() == 0 {
            continue;
        }
        // Skip callout tail extremes that shoot 2-3 frames away? No, show min/max clamped nicely
        // or show all so we can inspect them honestly!
        adj_items.push((k, format!("{} [min]", shape_label(k)), spec.min.to_vec()));
        adj_items.push((k, format!("{} [max]", shape_label(k)), spec.max.to_vec()));
    }
    render_sheet_group(&SheetSpec {
        prefix: "adj",
        title: "Adjustable Shapes Min/Max",
        cols: 8,
        rows: 6,
        shape_w: 130.0,
        shape_h: 100.0,
        pad_x: 34.0,
        pad_top: 22.0,
        label_h: 34.0,
        outline_w: 2.0,
        text: None,
        items: adj_items,
    });
}
