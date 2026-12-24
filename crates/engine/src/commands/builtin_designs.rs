//! Built-in slide designs: layouts with decoration, drawn from the course theme in
//! proportion to the slide. A command that names `builtin:<key>` adds the layout to the
//! course when it is first used (see `docs/spec/course-model.md`, Built-in designs).

use coursecraft_course::{
    Color, Course, Object, ObjectKind, PlaceholderKind, Rect, ShapeKind, Size, Slide, TextInsets,
    TextStyle, ThemeColorSlot, VAlign, contrast_ratio, parse_color,
};
use serde_json::{Value as Json, json};

use super::slide::{blank_master, placeholder_object};
use super::{bad, fresh_id};
use crate::{EngineError, Result, Session};

/// What a design is for, as the gallery groups it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    Titles,
    Content,
    Columns,
    Pictures,
}

impl Group {
    const fn label(self) -> &'static str {
        match self {
            Self::Titles => "Titles",
            Self::Content => "Content",
            Self::Columns => "Columns",
            Self::Pictures => "Pictures",
        }
    }
}

/// One built-in design. `key` is stable: it is part of the layout id in saved courses, and
/// must not end in `-<digits>` (that ending marks a numbered copy).
pub(super) struct BuiltinDesign {
    pub(super) key: &'static str,
    /// English; the editor passes it through `tl!`.
    pub(super) title: &'static str,
    group: Group,
    build: fn(&Canvas<'_>) -> Vec<Object>,
}

pub(super) const DESIGNS: [BuiltinDesign; 4] = [
    BuiltinDesign {
        key: "cover-block",
        title: "Cover block",
        group: Group::Titles,
        build: cover_block,
    },
    BuiltinDesign {
        key: "margin-title",
        title: "Side title",
        group: Group::Content,
        build: margin_title,
    },
    BuiltinDesign {
        key: "two-cards",
        title: "Two cards",
        group: Group::Columns,
        build: two_cards,
    },
    BuiltinDesign {
        key: "picture-edge",
        title: "Picture edge",
        group: Group::Pictures,
        build: picture_edge,
    },
];

/// The prefix a command's `design` or `layout` uses for a built-in design.
pub(super) const PREFIX: &str = "builtin:";

/// The design `name` asks for: `None` when it is not a `builtin:` name.
pub(super) fn requested(cmd: &str, name: &str) -> Result<Option<&'static BuiltinDesign>> {
    let Some(key) = name.strip_prefix(PREFIX) else {
        return Ok(None);
    };
    DESIGNS
        .iter()
        .find(|d| d.key == key)
        .map(Some)
        .ok_or_else(|| {
            let known: Vec<&str> = DESIGNS.iter().map(|d| d.key).collect();
            if key.is_empty() {
                bad(cmd, "`builtin:` needs a design key")
            } else {
                EngineError::NotFound(format!(
                    "no built-in design {key:?} (there are: {})",
                    known.join(", ")
                ))
            }
        })
}

/// Whether `id` marks the layout of design `key`: `design-<key>` or `design-<key>-<n>`.
fn is_design_id(id: &str, key: &str) -> bool {
    let Some(rest) = id
        .strip_prefix("design-")
        .and_then(|rest| rest.strip_prefix(key))
    else {
        return false;
    };
    rest.is_empty()
        || rest
            .strip_prefix('-')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The top-level master a design goes under for a slide naming `master`: that master, or
/// the parent of the layout it names; else the course's first top-level master.
pub(super) fn top_master(course: &Course, master: Option<&str>) -> Option<String> {
    master
        .and_then(|id| course.master(id))
        .and_then(|m| match course.layout_parent(m) {
            Some(parent) => Some(parent.id.clone()),
            None => m.master.is_none().then(|| m.id.clone()),
        })
        .or_else(|| {
            course
                .masters
                .iter()
                .find(|m| m.master.is_none())
                .map(|m| m.id.clone())
        })
}

/// The layout id of `design` under the top-level master for `master`, adding the layout
/// (and a master, when the course has none) if it is missing. An existing one is returned
/// untouched, however the author has edited it.
pub(super) fn ensure(course: &mut Course, design: &BuiltinDesign, master: Option<&str>) -> String {
    let parent = top_master(course, master).unwrap_or_else(|| {
        let id = fresh_id("master", course.taken_slide_ids());
        course
            .masters
            .push(blank_master(id.clone(), "Master 1".to_owned(), None));
        id
    });
    if let Some(found) = course
        .layouts_of(&parent)
        .find(|l| is_design_id(&l.id, design.key))
    {
        return found.id.clone();
    }
    let base = format!("design-{}", design.key);
    let id = {
        let taken: std::collections::BTreeSet<&str> = course.taken_slide_ids().collect();
        std::iter::once(base.clone())
            .chain((2u64..).map(|n| format!("{base}-{n}")))
            .find(|id| !taken.contains(id.as_str()))
            .unwrap_or_else(|| base.clone())
    };
    let layout = build_layout(course, design, id.clone(), parent.clone());
    let at = course
        .masters
        .iter()
        .rposition(|m| m.id == parent || m.master.as_deref() == Some(parent.as_str()))
        .map_or(course.masters.len(), |i| i.saturating_add(1));
    course.masters.insert(at.min(course.masters.len()), layout);
    id
}

/// The layout slide of `design` for `course`, under master `parent`.
fn build_layout(course: &Course, design: &BuiltinDesign, id: String, parent: String) -> Slide {
    let canvas = Canvas::new(course);
    let mut layout = blank_master(id, design.title.to_owned(), Some(parent));
    // Set on the layout so that a coloured parent master cannot hide the text.
    layout.background = Some(canvas.background.clone());
    layout.objects = (design.build)(&canvas);
    layout
}

/// `design.list`: every built-in design, with how many places of each kind it has.
pub(super) fn design_list(s: &mut Session, _p: &Json) -> Result<Json> {
    let out: Vec<Json> = DESIGNS
        .iter()
        .map(|design| {
            let layout = build_layout(
                &s.course,
                design,
                format!("design-{}", design.key),
                String::new(),
            );
            let count = |kind: PlaceholderKind| {
                layout
                    .objects
                    .iter()
                    .filter(|o| o.placeholder == Some(kind))
                    .count()
            };
            let places: serde_json::Map<String, Json> = PlaceholderKind::ALL
                .into_iter()
                .map(|kind| (kind.id().to_owned(), json!(count(kind))))
                .collect();
            json!({
                "key": design.key,
                "design": format!("{PREFIX}{}", design.key),
                "title": design.title,
                "group": design.group.label(),
                "places": places,
            })
        })
        .collect();
    Ok(json!({ "designs": out }))
}

// ---------------------------------------------------------------- the canvas

/// What a builder draws on: the slide's size and the theme it takes colours and fonts from.
struct Canvas<'a> {
    course: &'a Course,
    w: f32,
    h: f32,
    /// Scales margins and type from a 720 short side.
    k: f32,
    tall: bool,
    background: Color,
    background_2: Color,
    text: Color,
    accent: Color,
    accent_2: Color,
}

/// A solid colour to draw on and the text colour that goes on it.
struct Panel {
    fill: Color,
    text: Color,
}

impl<'a> Canvas<'a> {
    fn new(course: &'a Course) -> Self {
        let Size { w, h } = course.slide_size;
        let (w, h) = (w.max(1) as f32, h.max(1) as f32);
        let theme = &course.theme;
        let slot = |s: ThemeColorSlot| theme.effective_slot(s);
        Self {
            course,
            w,
            h,
            k: (w.min(h) / 720.0).clamp(0.05, 20.0),
            tall: h > w,
            background: slot(ThemeColorSlot::Background),
            background_2: slot(ThemeColorSlot::Background2),
            text: slot(ThemeColorSlot::Text),
            accent: slot(ThemeColorSlot::Accent),
            accent_2: slot(ThemeColorSlot::Accent2),
        }
    }

    /// A length of the 720 reference, scaled to this slide.
    fn px(&self, v: f32) -> f32 {
        v * self.k
    }

    fn margin(&self) -> f32 {
        self.px(72.0).min(self.w * 0.1).min(self.h * 0.1)
    }

    /// How readable `text` is on `fill`, drawn over the slide background.
    fn ratio(&self, text: &Color, fill: &Color) -> f64 {
        let (Some(text), Some(fill), Some(under)) = (
            parse_color(text),
            parse_color(fill),
            parse_color(&self.background),
        ) else {
            return 0.0;
        };
        let fill = fill.over(under);
        contrast_ratio(text.over(fill), fill)
    }

    /// The theme's text or background colour, whichever reads better on `fill`.
    fn text_on(&self, fill: &Color) -> Color {
        if self.ratio(&self.background, fill) > self.ratio(&self.text, fill) {
            self.background.clone()
        } else {
            self.text.clone()
        }
    }

    /// The strongest colour of the theme that carries readable text: the accent, then its
    /// link colour (usually a deeper shade of it), then the other accents; else the second
    /// background.
    fn strong_panel(&self) -> Panel {
        use ThemeColorSlot as S;
        let theme = &self.course.theme;
        let candidates = [
            S::Accent,
            S::Link,
            S::Accent2,
            S::Accent3,
            S::Accent4,
            S::Accent5,
            S::Accent6,
        ];
        let fill = candidates
            .into_iter()
            .map(|slot| theme.effective_slot(slot))
            .find(|fill| self.ratio(&self.text_on(fill), fill) >= 4.5)
            .unwrap_or_else(|| self.background_2.clone());
        let text = self.text_on(&fill);
        Panel { fill, text }
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let x = x.clamp(0.0, (self.w - 1.0).max(0.0));
        let y = y.clamp(0.0, (self.h - 1.0).max(0.0));
        Rect {
            x,
            y,
            w: w.min(self.w - x).max(1.0),
            h: h.min(self.h - y).max(1.0),
        }
    }

    /// The rectangle with these edges.
    fn span(&self, left: f32, top: f32, right: f32, bottom: f32) -> Rect {
        self.rect(left, top, right - left, bottom - top)
    }

    // -------- places

    fn place(&self, id: &str, name: &str, kind: PlaceholderKind, frame: Rect) -> Object {
        let mut object = placeholder_object(self.course, kind, frame, id.to_owned());
        object.name = name.to_owned();
        object
    }

    /// A text place in the theme's heading font (titles) or body font.
    fn text_place(&self, spec: TextSpec<'_>) -> Object {
        let theme = &self.course.theme;
        let heading = spec.kind == PlaceholderKind::Title;
        let (font, weight) = if heading {
            (theme.heading_font_or_body(), theme.heading_font_weight)
        } else {
            (theme.font.as_str(), theme.font_weight)
        };
        let mut object = self.place(spec.id, spec.name, spec.kind, spec.frame);
        if let ObjectKind::Text { style, autofit, .. } = &mut object.kind {
            *style = TextStyle {
                font: font.to_owned(),
                weight,
                bold: heading && weight.is_none(),
                size: (spec.size * self.k).clamp(1.0, 1000.0),
                color: spec.color,
                valign: spec.valign,
                insets: Some(TextInsets::default()),
                ..TextStyle::default()
            };
            *autofit = coursecraft_course::Autofit::Shrink;
        }
        object
    }

    // -------- decoration

    fn decoration(&self, id: &str, name: &str, kind: ObjectKind, frame: Rect) -> Object {
        Object {
            placeholder: None,
            name: name.to_owned(),
            kind,
            locked: true,
            decorative: true,
            ..placeholder_object(self.course, PlaceholderKind::Text, frame, id.to_owned())
        }
    }

    fn block(&self, id: &str, name: &str, fill: &Color, frame: Rect) -> Object {
        self.decoration(
            id,
            name,
            ObjectKind::Shape {
                shape: ShapeKind::Rectangle,
                fill: fill.clone(),
                fill_style: None,
                outline: None,
                text: None,
                adjust: Vec::new(),
                reflection: None,
                soft_edge: None,
                effect_3d: None,
            },
            frame,
        )
    }

    /// A quarter of a disc filling `frame`, square corner at `corner` (0 or 1 for left or
    /// right, 0 or 1 for top or bottom).
    fn quarter(
        &self,
        id: &str,
        name: &str,
        fill: &Color,
        frame: Rect,
        corner: (f32, f32),
    ) -> Option<Object> {
        const STEPS: u8 = 48;
        let (cx, cy) = corner;
        let mut points = vec![json!({ "x": cx, "y": cy })];
        points.extend((0..=STEPS).map(|i| {
            let angle = f32::from(i) / f32::from(STEPS) * std::f32::consts::FRAC_PI_2;
            let (s, c) = angle.sin_cos();
            // From the corner along one axis round to the other.
            let x = if cx < 0.5 { c } else { 1.0 - c };
            let y = if cy < 0.5 { s } else { 1.0 - s };
            json!({ "x": x.clamp(0.0, 1.0), "y": y.clamp(0.0, 1.0) })
        }));
        let path = serde_json::from_value(json!({
            "points": points,
            "closed": true,
            "fill": fill,
            "outline": { "color": fill, "width": 0.0 }
        }))
        .ok()?;
        Some(self.decoration(id, name, ObjectKind::Path { path }, frame))
    }
}

struct TextSpec<'a> {
    id: &'a str,
    name: &'a str,
    kind: PlaceholderKind,
    frame: Rect,
    /// Size on the 720 reference.
    size: f32,
    color: Color,
    valign: VAlign,
}

// ---------------------------------------------------------------- the designs

/// A title page: a solid panel carrying the title low down, and a picture beside it (above
/// it on a tall slide). Empty, the picture area shows two quarter discs.
fn cover_block(c: &Canvas<'_>) -> Vec<Object> {
    let panel = c.strong_panel();
    let m = c.margin();
    let (panel_box, picture) = if c.tall {
        let split = c.h * 0.5;
        (c.span(0.0, split, c.w, c.h), c.span(0.0, 0.0, c.w, split))
    } else {
        let split = c.w * 0.58;
        (c.span(0.0, 0.0, split, c.h), c.span(split, 0.0, c.w, c.h))
    };
    let subtitle_top = c.h - m - c.px(72.0);
    let title_bottom = subtitle_top - c.px(24.0);
    let title_top = (title_bottom - c.px(280.0)).max(panel_box.y + m * 0.5);
    let right = panel_box.x + panel_box.w - m;

    let mut out = vec![c.block("deco-panel", "Accent panel", &panel.fill, panel_box)];
    // A panel that fell back to the quiet background keeps a mark of the accent.
    if panel.fill == c.background_2 {
        out.push(c.block(
            "deco-edge",
            "Edge mark",
            &c.accent,
            c.rect(panel_box.x, panel_box.y, c.px(16.0), panel_box.h),
        ));
    }
    // The geometry: a large disc quarter growing from the panel's edge across the picture
    // area, and a small one in the far corner over a third of it.
    let quiet = c.background_2.clone();
    let (big, big_corner, small, small_corner) = if c.tall {
        let d = picture.h;
        let big = c.rect(0.0, picture.y + picture.h - d, d, d);
        let s = picture.h / 3.0;
        (big, (0.0, 1.0), c.rect(c.w - s, 0.0, s, s), (1.0, 0.0))
    } else {
        // Wide as the area, so the arc ends exactly on the slide's edge.
        let d = picture.w.min(c.h);
        let big = c.rect(picture.x, c.h - d, d, d);
        let s = picture.w.min(c.h / 3.0);
        (big, (0.0, 1.0), c.rect(c.w - s, 0.0, s, s), (1.0, 0.0))
    };
    out.extend(c.quarter(
        "deco-large",
        "Large quarter circle",
        &quiet,
        big,
        big_corner,
    ));
    let spot = if panel.fill == c.background_2 {
        c.accent.clone()
    } else {
        panel.fill.clone()
    };
    out.extend(c.quarter(
        "deco-small",
        "Small quarter circle",
        &spot,
        small,
        small_corner,
    ));

    out.push(c.text_place(TextSpec {
        id: "title",
        name: "Title",
        kind: PlaceholderKind::Title,
        frame: c.span(panel_box.x + m, title_top, right, title_bottom),
        size: 60.0,
        color: panel.text.clone(),
        valign: VAlign::Bottom,
    }));
    out.push(c.text_place(TextSpec {
        id: "subtitle",
        name: "Subtitle",
        kind: PlaceholderKind::Text,
        frame: c.span(panel_box.x + m, subtitle_top, right, c.h - m),
        size: 24.0,
        color: panel.text,
        valign: VAlign::Top,
    }));
    out.push(c.place("picture", "Picture", PlaceholderKind::Picture, picture));
    out
}

/// The title in a column of its own beside the content, anchored by a mark at the edge. A
/// tall slide stacks them.
fn margin_title(c: &Canvas<'_>) -> Vec<Object> {
    let m = c.margin();
    let (title, content) = if c.tall {
        let split = m + c.px(128.0).min(c.h * 0.16);
        (
            c.span(m, m, c.w - m, split),
            c.span(m, split + c.px(40.0), c.w - m, c.h - m),
        )
    } else {
        let split = c.w * 0.4;
        (
            c.span(m, m, split - m * 0.75, c.h - m),
            // Dropped a little, so both first lines sit on one baseline.
            c.span(split, m + c.px(10.0), c.w - m, c.h - m),
        )
    };
    vec![
        c.block(
            "deco-anchor",
            "Accent mark",
            &c.accent,
            c.rect(0.0, m + c.px(4.0), c.px(16.0), c.px(36.0)),
        ),
        c.text_place(TextSpec {
            id: "title",
            name: "Title",
            kind: PlaceholderKind::Title,
            frame: title,
            size: 36.0,
            color: c.text.clone(),
            valign: VAlign::Top,
        }),
        c.text_place(TextSpec {
            id: "content",
            name: "Content",
            kind: PlaceholderKind::Content,
            frame: content,
            size: 24.0,
            color: c.text.clone(),
            valign: VAlign::Top,
        }),
    ]
}

/// A title over two equal cards, side by side (one above the other on a tall slide).
fn two_cards(c: &Canvas<'_>) -> Vec<Object> {
    let m = c.margin();
    let gap = c.px(32.0).min(c.w * 0.04).min(c.h * 0.04);
    let top = m + c.px(112.0).min(c.h * 0.18);
    let cards = if c.tall {
        let h = (c.h - m - top - gap) * 0.5;
        [
            c.rect(m, top, c.w - 2.0 * m, h),
            c.rect(m, top + h + gap, c.w - 2.0 * m, h),
        ]
    } else {
        let w = (c.w - 2.0 * m - gap) * 0.5;
        [
            c.rect(m, top, w, c.h - m - top),
            c.rect(m + w + gap, top, w, c.h - m - top),
        ]
    };
    let fill = c.background_2.clone();
    let color = c.text_on(&fill);
    let inner = c.px(40.0);
    let mut out = vec![c.text_place(TextSpec {
        id: "title",
        name: "Title",
        kind: PlaceholderKind::Title,
        frame: c.span(m, m, c.w - m, top - c.px(32.0).min(c.h * 0.03)),
        size: 36.0,
        color: c.text.clone(),
        valign: VAlign::Top,
    })];
    let parts = [
        (
            "deco-card",
            "Card",
            "deco-bar",
            "Card bar",
            "content",
            "Left content",
            &c.accent,
        ),
        (
            "deco-card-2",
            "Card 2",
            "deco-bar-2",
            "Card bar 2",
            "content2",
            "Right content",
            &c.accent_2,
        ),
    ];
    for (card, (card_id, card_name, bar_id, bar_name, place_id, place_name, bar)) in
        cards.into_iter().zip(parts)
    {
        out.push(c.block(card_id, card_name, &fill, card));
        out.push(c.block(
            bar_id,
            bar_name,
            bar,
            c.rect(card.x + inner, card.y, c.px(64.0), c.px(8.0)),
        ));
        out.push(c.text_place(TextSpec {
            id: place_id,
            name: place_name,
            kind: PlaceholderKind::Content,
            frame: c.span(
                card.x + inner,
                card.y + inner + c.px(8.0),
                card.x + card.w - inner,
                card.y + card.h - inner,
            ),
            size: 24.0,
            color: color.clone(),
            valign: VAlign::Top,
        }));
    }
    out
}

/// A picture to the edges on one side (the top on a tall slide), the title sitting on the
/// text beside it. Empty, the picture area shows a quiet field, an accent block and a
/// quarter disc.
fn picture_edge(c: &Canvas<'_>) -> Vec<Object> {
    let m = c.margin();
    let (picture, left, right, line, top, bottom) = if c.tall {
        let split = c.h * 0.46;
        let line = split + (c.h - split) * 0.42;
        (
            c.span(0.0, 0.0, c.w, split),
            m,
            c.w - m,
            line,
            split + m * 0.5,
            c.h - m,
        )
    } else {
        let split = c.w * 0.54;
        (
            c.span(split, 0.0, c.w, c.h),
            m,
            split - m,
            c.h * 0.46,
            m,
            c.h - m,
        )
    };
    let block_w = picture.w / 3.0;
    let block_h = picture.h / 3.0;
    let disc = (picture.w * 2.0 / 3.0).min(picture.h * 2.0 / 3.0);
    let mut out = vec![
        c.block("deco-field", "Picture field", &c.background_2, picture),
        c.block(
            "deco-block",
            "Accent block",
            &c.accent,
            c.rect(picture.x, picture.y + picture.h - block_h, block_w, block_h),
        ),
    ];
    out.extend(c.quarter(
        "deco-arc",
        "Quarter circle",
        &c.background,
        c.rect(picture.x + picture.w - disc, picture.y, disc, disc),
        (1.0, 0.0),
    ));
    out.push(c.text_place(TextSpec {
        id: "title",
        name: "Title",
        kind: PlaceholderKind::Title,
        frame: c.span(left, top, right, line - c.px(16.0)),
        size: 44.0,
        color: c.text.clone(),
        valign: VAlign::Bottom,
    }));
    out.push(c.text_place(TextSpec {
        id: "content",
        name: "Text",
        kind: PlaceholderKind::Text,
        frame: c.span(left, line + c.px(16.0), right, bottom),
        size: 24.0,
        color: c.text.clone(),
        valign: VAlign::Top,
    }));
    out.push(c.place("picture", "Picture", PlaceholderKind::Picture, picture));
    out
}
