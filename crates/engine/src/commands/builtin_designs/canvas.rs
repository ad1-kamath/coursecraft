//! What a design builder draws on: a slide in reference units (its short side 720) with the
//! theme's colours and fonts. [`Canvas::finish`] mirrors and scales the result to the real
//! slide, so places that do not overlap here do not overlap at any size.

use coursecraft_course::{
    Color, Course, Object, ObjectKind, Paragraph, PlaceholderKind, Rect, Rgba, ShapeKind, Size,
    TextInsets, TextStyle, ThemeColorSlot, VAlign, contrast_ratio, parse_color,
};
use serde_json::{Value as Json, json};

use crate::commands::slide::placeholder_object;

pub(super) struct Canvas<'a> {
    course: &'a Course,
    /// The slide in reference units.
    pub(super) w: f32,
    pub(super) h: f32,
    /// Slide pixels per reference unit.
    scale: f32,
    page: (f32, f32),
    /// Stacked arrangements: the slide is at least as tall as it is wide.
    pub(super) tall: bool,
    /// The margin around the page.
    pub(super) m: f32,
    pub(super) background: Color,
    pub(super) background_2: Color,
    pub(super) text: Color,
    pub(super) accent: Color,
    pub(super) accent_2: Color,
    pub(super) accent_3: Color,
}

/// A solid colour to draw on and the text colour that goes on it.
#[derive(Clone)]
pub(super) struct Panel {
    pub(super) fill: Color,
    pub(super) text: Color,
}

/// One text place.
pub(super) struct Words<'a> {
    id: &'a str,
    name: &'a str,
    kind: PlaceholderKind,
    frame: Rect,
    size: f32,
    color: Color,
    valign: VAlign,
    centre: bool,
    heading: bool,
    /// Bold or not where the theme names no weight; `None` follows `heading`.
    bold: Option<bool>,
    fill: Option<(Color, TextInsets)>,
    line_spacing: f32,
}

impl<'a> Words<'a> {
    pub(super) fn bottom(mut self) -> Self {
        self.valign = VAlign::Bottom;
        self
    }
    pub(super) fn middle(mut self) -> Self {
        self.valign = VAlign::Middle;
        self
    }
    pub(super) fn centred(mut self) -> Self {
        self.centre = true;
        self
    }
    /// The heading font in a place that is not the title.
    pub(super) fn heading(mut self) -> Self {
        self.heading = true;
        self
    }
    /// Bold or regular whichever font the place uses; a theme that names a weight keeps it.
    pub(super) fn bold(mut self, bold: bool) -> Self {
        self.bold = Some(bold);
        self
    }
    /// A solid field drawn by the text box itself, with `(left, top, right, bottom)` padding.
    pub(super) fn filled(mut self, fill: &Color, pad: (f32, f32, f32, f32)) -> Self {
        let (left, top, right, bottom) = pad;
        self.fill = Some((
            fill.clone(),
            TextInsets {
                left,
                top,
                right,
                bottom,
            },
        ));
        self
    }
    pub(super) fn spaced(mut self, line_spacing: f32) -> Self {
        self.line_spacing = line_spacing;
        self
    }
}

impl<'a> Canvas<'a> {
    pub(super) fn new(course: &'a Course) -> Self {
        let Size { w, h } = course.slide_size;
        let page = (w.max(1) as f32, h.max(1) as f32);
        let scale = page.0.min(page.1) / 720.0;
        let (w, h) = (page.0 / scale, page.1 / scale);
        let theme = &course.theme;
        let slot = |s: ThemeColorSlot| theme.effective_slot(s);
        Self {
            course,
            w,
            h,
            scale,
            page,
            tall: h >= w,
            m: 72.0,
            background: slot(ThemeColorSlot::Background),
            background_2: slot(ThemeColorSlot::Background2),
            text: slot(ThemeColorSlot::Text),
            accent: slot(ThemeColorSlot::Accent),
            accent_2: slot(ThemeColorSlot::Accent2),
            accent_3: slot(ThemeColorSlot::Accent3),
        }
    }

    // -------- colours

    /// How readable `text` is on `fill`, drawn over the slide background (which sits over white).
    pub(super) fn ratio(&self, text: &Color, fill: &Color) -> f64 {
        const WHITE: Rgba = Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        };
        let (Some(text), Some(fill), Some(under)) = (
            parse_color(text),
            parse_color(fill),
            parse_color(&self.background),
        ) else {
            return 0.0;
        };
        let fill = fill.over(under.over(WHITE));
        contrast_ratio(text.over(fill), fill)
    }

    /// The theme's colour in `slot`.
    pub(super) fn slot(&self, slot: ThemeColorSlot) -> Color {
        self.course.theme.effective_slot(slot)
    }

    /// The theme's text or background colour, whichever reads better on `fill`.
    pub(super) fn text_on(&self, fill: &Color) -> Color {
        if self.ratio(&self.background, fill) > self.ratio(&self.text, fill) {
            self.background.clone()
        } else {
            self.text.clone()
        }
    }

    /// The quiet field: the second background and its text colour.
    pub(super) fn quiet(&self) -> Panel {
        Panel {
            fill: self.background_2.clone(),
            text: self.text_on(&self.background_2),
        }
    }

    /// The strongest colour of the theme that carries readable text: the accent, then its
    /// link colour (usually a deeper shade of it), then the other accents; else the second
    /// background.
    pub(super) fn strong(&self) -> Panel {
        use ThemeColorSlot as S;
        let theme = &self.course.theme;
        let fill = [
            S::Accent,
            S::Link,
            S::Accent2,
            S::Accent3,
            S::Accent4,
            S::Accent5,
            S::Accent6,
        ]
        .into_iter()
        .map(|slot| theme.effective_slot(slot))
        .find(|fill| self.ratio(&self.text_on(fill), fill) >= 4.5)
        .unwrap_or_else(|| self.background_2.clone());
        let text = self.text_on(&fill);
        Panel { fill, text }
    }

    /// A second field colour that stands apart from `field`.
    pub(super) fn second(&self, field: &Color) -> Color {
        if *field == self.background_2 {
            self.accent.clone()
        } else {
            self.background_2.clone()
        }
    }

    // -------- shapes

    pub(super) fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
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
    pub(super) fn span(&self, left: f32, top: f32, right: f32, bottom: f32) -> Rect {
        self.rect(left, top, right - left, bottom - top)
    }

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

    pub(super) fn block(&self, id: &str, name: &str, fill: &Color, frame: Rect) -> Object {
        self.shape(id, name, ShapeKind::Rectangle, Vec::new(), fill, frame)
    }

    /// A filled shape. `adjust` are the shape's own handles.
    pub(super) fn shape(
        &self,
        id: &str,
        name: &str,
        shape: ShapeKind,
        adjust: Vec<f32>,
        fill: &Color,
        frame: Rect,
    ) -> Object {
        self.decoration(
            id,
            name,
            ObjectKind::Shape {
                shape,
                fill: fill.clone(),
                fill_style: None,
                outline: None,
                text: None,
                adjust,
                reflection: None,
                soft_edge: None,
                effect_3d: None,
            },
            frame,
        )
    }

    /// A filled outline through `points` (fractions of `frame`).
    pub(super) fn path(
        &self,
        id: &str,
        name: &str,
        fill: &Color,
        frame: Rect,
        points: &[(f32, f32)],
    ) -> Option<Object> {
        let points: Vec<Json> = points
            .iter()
            .map(|&(x, y)| json!({ "x": x.clamp(0.0, 1.0), "y": y.clamp(0.0, 1.0) }))
            .collect();
        let path = serde_json::from_value(json!({
            "points": points,
            "closed": true,
            "fill": fill,
            "outline": { "color": fill, "width": 0.0 }
        }))
        .ok()?;
        Some(self.decoration(id, name, ObjectKind::Path { path }, frame))
    }

    /// A quarter of a disc filling `frame`, square corner at `corner` (0 or 1 for left or
    /// right, 0 or 1 for top or bottom).
    pub(super) fn quarter(
        &self,
        id: &str,
        name: &str,
        fill: &Color,
        frame: Rect,
        corner: (f32, f32),
    ) -> Option<Object> {
        const STEPS: u8 = 48;
        let (cx, cy) = corner;
        let mut points = vec![(cx, cy)];
        points.extend((0..=STEPS).map(|i| {
            let angle = f32::from(i) / f32::from(STEPS) * std::f32::consts::FRAC_PI_2;
            let (s, c) = angle.sin_cos();
            // From the corner along one axis round to the other.
            let x = if cx < 0.5 { c } else { 1.0 - c };
            let y = if cy < 0.5 { s } else { 1.0 - s };
            (x, y)
        }));
        self.path(id, name, fill, frame, &points)
    }

    // -------- places

    pub(super) fn picture(&self, id: &str, name: &str, frame: Rect) -> Object {
        let mut object =
            placeholder_object(self.course, PlaceholderKind::Picture, frame, id.to_owned());
        object.name = name.to_owned();
        object
    }

    pub(super) fn words(
        &self,
        id: &'a str,
        name: &'a str,
        kind: PlaceholderKind,
        frame: Rect,
        size: f32,
        color: &Color,
    ) -> Words<'a> {
        Words {
            id,
            name,
            kind,
            frame,
            size,
            color: color.clone(),
            valign: VAlign::Top,
            centre: false,
            heading: kind == PlaceholderKind::Title,
            bold: None,
            fill: None,
            line_spacing: 1.0,
        }
    }

    /// The title, in the heading font.
    pub(super) fn title(&self, frame: Rect, size: f32, color: &Color) -> Words<'a> {
        self.words("title", "Title", PlaceholderKind::Title, frame, size, color)
    }

    /// A text place in the theme's heading font (titles) or body font.
    pub(super) fn text_place(&self, spec: Words<'_>) -> Object {
        let theme = &self.course.theme;
        let (font, weight) = if spec.heading {
            (theme.heading_font_or_body(), theme.heading_font_weight)
        } else {
            (theme.font.as_str(), theme.font_weight)
        };
        let mut object = placeholder_object(self.course, spec.kind, spec.frame, spec.id.to_owned());
        object.name = spec.name.to_owned();
        if let ObjectKind::Text {
            style,
            autofit,
            fill,
            paragraphs,
            ..
        } = &mut object.kind
        {
            *style = TextStyle {
                font: font.to_owned(),
                weight,
                bold: spec.bold.unwrap_or(spec.heading) && weight.is_none(),
                size: spec.size,
                color: spec.color,
                valign: spec.valign,
                align: if spec.centre {
                    coursecraft_course::Align::Center
                } else {
                    coursecraft_course::Align::Left
                },
                insets: Some(TextInsets::default()),
                ..TextStyle::default()
            };
            *autofit = coursecraft_course::Autofit::Shrink;
            if let Some((color, pad)) = spec.fill {
                *fill = Some(color);
                style.insets = Some(pad);
            }
            if (spec.line_spacing - 1.0).abs() > f32::EPSILON {
                *paragraphs = vec![Paragraph {
                    line_spacing: spec.line_spacing,
                    ..Paragraph::default()
                }];
            }
        }
        object
    }

    // -------- the finished page

    /// Mirror for a right-to-left course, then scale to the slide.
    pub(super) fn finish(&self, objects: &mut [Object], mirrored: bool) {
        let s = self.scale;
        for object in objects {
            let mut f = object.frame;
            if mirrored {
                f.x = (self.w - f.x - f.w).max(0.0);
                if let ObjectKind::Path { path } = &mut object.kind {
                    for p in &mut path.points {
                        p.x = 1.0 - p.x;
                    }
                }
                if let ObjectKind::Text { style, .. } = &mut object.kind
                    && let Some(insets) = style.insets.as_mut()
                {
                    std::mem::swap(&mut insets.left, &mut insets.right);
                }
            }
            let x = f.x * s;
            let y = f.y * s;
            object.frame = Rect {
                x,
                y,
                w: (f.w * s).min(self.page.0 - x).max(f32::MIN_POSITIVE),
                h: (f.h * s).min(self.page.1 - y).max(f32::MIN_POSITIVE),
            };
            if let ObjectKind::Text { style, .. } = &mut object.kind {
                style.size = (style.size * s).clamp(1.0, coursecraft_course::MAX_TEXT_SIZE);
                if let Some(i) = style.insets.as_mut() {
                    for v in [&mut i.left, &mut i.top, &mut i.right, &mut i.bottom] {
                        *v = (*v * s).clamp(0.0, 100_000.0);
                    }
                }
            }
        }
    }
}
