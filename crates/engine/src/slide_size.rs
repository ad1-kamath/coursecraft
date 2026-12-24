//! Changing the slide size, with or without scaling the content.

use coursecraft_course::{
    Course, FillStyle, Glow, IconBackground, LineHeight, MAX_CELL_MARGIN, MAX_GLOW_SIZE,
    MAX_OBJECT_FRAME_SIZE, MAX_OUTLINE_WIDTH, MAX_PARAGRAPH_SPACING, MAX_SCROLL_CONTENT_HEIGHT,
    MAX_SHADOW_BLUR, MAX_SHADOW_OFFSET, MAX_TEXT_SIZE, Object, ObjectKind, Outline,
    PARAGRAPH_MARGIN_MAX, Paragraph, Rect, Shadow, ShapeText, Size, Slide, StateDef, StateExtra,
    StateExtraKind, TextInsets, TextRun, TextStyle, clamp_letter_spacing,
};

/// Smallest and largest slide sides the command accepts, in pixels.
pub const MIN_SIDE: u32 = 100;
pub const MAX_W: u32 = 7680;
pub const MAX_H: u32 = 4320;
const MAX_COORD: f32 = 100_000.0;

/// A value this close to a whole number snaps to it, so clean resizes stay crisp.
const SNAP: f32 = 1e-4;

/// How a content-aware resize maps old coordinates to new ones.
///
/// The factor and offsets are kept in `f64` and cast back to `f32` only when a
/// value is stored, so repeated resizes do not drift.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResizeMap {
    factor: f64,
    dx: f64,
    dy: f64,
}

/// How `set_slide_size` handles existing slide content when dimensions change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeMode {
    /// Uniformly fit the old canvas inside the new size, adding margins if the aspect changes.
    Scale,
    /// Uniformly fill the new size edge-to-edge; edges may extend past the slide.
    Fill,
    /// Change only `course.slide_size`, leaving all objects, guides, and styles untouched.
    Keep,
}

impl ResizeMap {
    /// The map from an `old_w` x `old_h` slide to a `new_w` x `new_h` slide.
    #[must_use]
    pub fn new(old_w: u32, old_h: u32, new_w: u32, new_h: u32, mode: ResizeMode) -> Self {
        let ow = f64::from(old_w.max(1));
        let oh = f64::from(old_h.max(1));
        let nw = f64::from(new_w);
        let nh = f64::from(new_h);
        let factor = match mode {
            ResizeMode::Scale => (nw / ow).min(nh / oh),
            ResizeMode::Fill => (nw / ow).max(nh / oh),
            ResizeMode::Keep => {
                return Self {
                    factor: 1.0,
                    dx: 0.0,
                    dy: 0.0,
                };
            }
        };
        if !factor.is_finite() || factor <= 0.0 {
            return Self {
                factor: 1.0,
                dx: 0.0,
                dy: 0.0,
            };
        }
        Self {
            factor,
            dx: (nw - ow * factor) / 2.0,
            dy: (nh - oh * factor) / 2.0,
        }
    }

    /// The uniform scale factor.
    #[must_use]
    pub fn factor(self) -> f32 {
        self.factor as f32
    }

    /// The horizontal offset added after scaling, in new-slide pixels.
    #[must_use]
    pub fn dx(self) -> f32 {
        self.dx as f32
    }

    /// The vertical offset added after scaling, in new-slide pixels.
    #[must_use]
    pub fn dy(self) -> f32 {
        self.dy as f32
    }

    /// Whether the map moves or resizes anything.
    #[must_use]
    pub fn is_identity(self) -> bool {
        self.factor == 1.0 && self.dx == 0.0 && self.dy == 0.0
    }

    fn len(self, v: f32) -> f32 {
        if v.is_finite() {
            (f64::from(v) * self.factor) as f32
        } else {
            v
        }
    }

    fn x(self, v: f32) -> f32 {
        if v.is_finite() {
            (f64::from(v) * self.factor + self.dx) as f32
        } else {
            v
        }
    }

    fn y(self, v: f32) -> f32 {
        if v.is_finite() {
            (f64::from(v) * self.factor + self.dy) as f32
        } else {
            v
        }
    }

    /// Where a slide-level frame lands after the resize, with the same math and
    /// limits `set_slide_size` uses.
    #[must_use]
    pub fn project_frame(self, f: Rect) -> Rect {
        if self.is_identity() {
            return f;
        }
        Rect {
            x: clamp_coord(self.x(f.x)),
            y: clamp_coord(self.y(f.y)),
            w: clamp_len(self.len(f.w), 1.0, MAX_OBJECT_FRAME_SIZE),
            h: clamp_len(self.len(f.h), 1.0, MAX_OBJECT_FRAME_SIZE),
        }
    }
}

/// A value within [`SNAP`] of a whole number becomes that number.
fn snap(v: f32) -> f32 {
    let r = v.round();
    if (v - r).abs() < SNAP { r } else { v }
}

fn clamp_coord(v: f32) -> f32 {
    if v.is_finite() {
        snap(v).clamp(-MAX_COORD, MAX_COORD)
    } else {
        0.0
    }
}

fn clamp_len(v: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() {
        snap(v).clamp(min, max)
    } else {
        min
    }
}

type Map = ResizeMap;

fn scale_inset(v: f32, m: Map) -> f32 {
    clamp_len(m.len(v), 0.0, MAX_COORD)
}

fn scale_cell_margins(margins: &mut TextInsets, m: Map) {
    for side in [
        &mut margins.left,
        &mut margins.top,
        &mut margins.right,
        &mut margins.bottom,
    ] {
        *side = clamp_len(m.len(*side), 0.0, MAX_CELL_MARGIN);
    }
}

fn scale_text_style(style: &mut TextStyle, m: Map) {
    style.size = clamp_len(m.len(style.size), 1.0, MAX_TEXT_SIZE);
    style.letter_spacing = clamp_letter_spacing(m.len(style.letter_spacing));
    if let Some(insets) = style.insets.as_mut() {
        insets.left = scale_inset(insets.left, m);
        insets.top = scale_inset(insets.top, m);
        insets.right = scale_inset(insets.right, m);
        insets.bottom = scale_inset(insets.bottom, m);
    }
}

fn scale_runs(runs: &mut [TextRun], m: Map) {
    for run in runs {
        if let Some(size) = run.size {
            run.size = Some(clamp_len(m.len(size), 1.0, MAX_TEXT_SIZE));
        }
        if let Some(spacing) = run.letter_spacing {
            run.letter_spacing = Some(clamp_letter_spacing(m.len(spacing)));
        }
    }
}

fn scale_outline(outline: &mut Outline, m: Map) {
    outline.width = clamp_len(m.len(outline.width), 0.0, MAX_OUTLINE_WIDTH);
}

/// A tiled picture fill repeats at its natural size times `tile_scale`, so the
/// scale follows the content when the slide size changes.
fn scale_fill_style(fill: Option<&mut FillStyle>, m: Map) {
    if let Some(FillStyle::Picture {
        mode: coursecraft_course::PictureFillMode::Tile,
        tile_scale,
        ..
    }) = fill
    {
        for side in tile_scale.iter_mut() {
            let scaled = m.len(*side);
            *side = if scaled.is_finite() && scaled > 0.0 {
                scaled.clamp(0.01, 100.0)
            } else {
                1.0
            };
        }
    }
}

fn scale_line_height(px: f32, m: Map) -> f32 {
    clamp_len(m.len(px), 1.0, LineHeight::MAX)
}

fn scale_paragraph(paragraph: &mut Paragraph, m: Map) {
    paragraph.space_before = clamp_len(m.len(paragraph.space_before), 0.0, MAX_PARAGRAPH_SPACING);
    paragraph.space_after = clamp_len(m.len(paragraph.space_after), 0.0, MAX_PARAGRAPH_SPACING);
    if let Some(bullet_size) = paragraph.bullet_size {
        paragraph.bullet_size = Some(clamp_len(m.len(bullet_size), 1.0, MAX_TEXT_SIZE));
    }
    if let Some(margin) = paragraph.margin_left {
        paragraph.margin_left = Some(clamp_len(m.len(margin), 0.0, PARAGRAPH_MARGIN_MAX));
    }
    if let Some(indent) = paragraph.indent {
        paragraph.indent = Some(clamp_len(
            m.len(indent),
            -PARAGRAPH_MARGIN_MAX,
            PARAGRAPH_MARGIN_MAX,
        ));
    }
    paragraph.line_height = match paragraph.line_height {
        Some(LineHeight::Exactly(px)) => Some(LineHeight::Exactly(scale_line_height(px, m))),
        Some(LineHeight::AtLeast(px)) => Some(LineHeight::AtLeast(scale_line_height(px, m))),
        None => None,
    };
}

fn scale_paragraphs(paragraphs: &mut [Paragraph], m: Map) {
    for paragraph in paragraphs {
        scale_paragraph(paragraph, m);
    }
}

fn scale_shape_text(text: &mut ShapeText, m: Map) {
    scale_text_style(&mut text.style, m);
    scale_runs(&mut text.runs, m);
    scale_paragraphs(&mut text.paragraphs, m);
}

fn scale_shadow(shadow: &mut Shadow, m: Map) {
    shadow.offset_x = clamp_len(
        m.len(shadow.offset_x),
        -MAX_SHADOW_OFFSET,
        MAX_SHADOW_OFFSET,
    );
    shadow.offset_y = clamp_len(
        m.len(shadow.offset_y),
        -MAX_SHADOW_OFFSET,
        MAX_SHADOW_OFFSET,
    );
    shadow.blur = clamp_len(m.len(shadow.blur), 0.0, MAX_SHADOW_BLUR);
}

fn scale_glow(glow: &mut Glow, m: Map) {
    glow.size = clamp_len(m.len(glow.size), 0.0, MAX_GLOW_SIZE);
}

fn scale_state_extra(extra: &mut StateExtra, m: Map) {
    // Parent-relative coordinates scale by `m.len` without slide centring offsets.
    extra.frame.x = clamp_coord(m.len(extra.frame.x));
    extra.frame.y = clamp_coord(m.len(extra.frame.y));
    extra.frame.w = clamp_len(m.len(extra.frame.w), 1.0, MAX_OBJECT_FRAME_SIZE);
    extra.frame.h = clamp_len(m.len(extra.frame.h), 1.0, MAX_OBJECT_FRAME_SIZE);
    if let Some(shadow) = extra.shadow.as_mut() {
        scale_shadow(shadow, m);
    }
    if let Some(glow) = extra.glow.as_mut() {
        scale_glow(glow, m);
    }
    match &mut extra.kind {
        StateExtraKind::Shape {
            outline,
            text,
            fill_style,
            ..
        } => {
            scale_fill_style(fill_style.as_mut(), m);
            if let Some(outline) = outline {
                scale_outline(outline, m);
            }
            if let Some(text) = text {
                scale_shape_text(text, m);
            }
        }
        StateExtraKind::Image { outline, .. } => {
            if let Some(outline) = outline {
                scale_outline(outline, m);
            }
        }
        StateExtraKind::Text {
            style,
            runs,
            paragraphs,
            outline,
            ..
        } => {
            scale_text_style(style, m);
            scale_runs(runs, m);
            scale_paragraphs(paragraphs, m);
            if let Some(outline) = outline {
                scale_outline(outline, m);
            }
        }
        StateExtraKind::Path { path } => {
            scale_fill_style(path.fill_style.as_mut(), m);
            scale_outline(&mut path.outline, m);
            if let Some(text) = path.text.as_mut() {
                scale_shape_text(text, m);
            }
        }
    }
}

fn scale_state(state: &mut StateDef, m: Map) {
    if let Some(outline) = state.outline.as_mut() {
        scale_outline(outline, m);
    }
    if let Some(style) = state.text_style.as_mut() {
        scale_text_style(style, m);
    }
    if let Some(runs) = state.runs.as_mut() {
        scale_runs(runs, m);
    }
    if let Some(paragraphs) = state.paragraphs.as_mut() {
        scale_paragraphs(paragraphs, m);
    }
    if let Some(shadow) = state.shadow.as_mut() {
        scale_shadow(shadow, m);
    }
    if let Some(glow) = state.glow.as_mut() {
        scale_glow(glow, m);
    }
    scale_fill_style(state.fill_style.as_mut(), m);
    for extra in &mut state.extras {
        scale_state_extra(extra, m);
    }
}

fn scale_object(o: &mut Object, m: Map) {
    let mut frame = m.project_frame(o.frame);
    if matches!(o.kind, ObjectKind::ScrollPanel { .. }) {
        // A scroll panel's content may not be shorter than its frame, and the
        // content is capped, so the frame is capped too.
        frame.h = frame.h.min(MAX_SCROLL_CONTENT_HEIGHT);
    }
    // Project state frames once, using the final (possibly capped) Normal frame.
    o.set_frame_moving_states(frame);
    let frame_h = frame.h;
    if let Some(shadow) = o.shadow.as_mut() {
        scale_shadow(shadow, m);
    }
    if let Some(glow) = o.glow.as_mut() {
        scale_glow(glow, m);
    }
    for path in &mut o.motion_paths {
        // Curve controls live in the same space as the anchors, so they move alike.
        let relative = path.relative;
        let project = |point: &mut coursecraft_course::Point| {
            if relative {
                point.x = clamp_coord(m.len(point.x));
                point.y = clamp_coord(m.len(point.y));
            } else {
                point.x = clamp_coord(m.x(point.x));
                point.y = clamp_coord(m.y(point.y));
            }
        };
        path.points.iter_mut().for_each(project);
        path.controls
            .iter_mut()
            .flatten()
            .flat_map(|pair| pair.iter_mut())
            .for_each(project);
    }
    for state in &mut o.states {
        scale_state(state, m);
    }
    match &mut o.kind {
        ObjectKind::Text {
            style,
            runs,
            paragraphs,
            outline,
            ..
        } => {
            scale_text_style(style, m);
            scale_runs(runs, m);
            scale_paragraphs(paragraphs, m);
            if let Some(outline) = outline {
                scale_outline(outline, m);
            }
        }
        ObjectKind::Button {
            fill_style, style, ..
        } => {
            scale_fill_style(fill_style.as_mut(), m);
            if let Some(style) = style {
                scale_text_style(style, m);
            }
        }
        ObjectKind::Shape {
            outline,
            text,
            fill_style,
            ..
        } => {
            scale_fill_style(fill_style.as_mut(), m);
            if let Some(outline) = outline {
                scale_outline(outline, m);
            }
            if let Some(text) = text {
                scale_shape_text(text, m);
            }
        }
        ObjectKind::Image {
            outline: Some(outline),
            ..
        } => {
            scale_outline(outline, m);
        }
        ObjectKind::Path { path } => {
            scale_fill_style(path.fill_style.as_mut(), m);
            scale_outline(&mut path.outline, m);
            if let Some(text) = path.text.as_mut() {
                scale_shape_text(text, m);
            }
        }
        ObjectKind::Timer { style, .. } => {
            scale_text_style(style, m);
        }
        ObjectKind::Marker {
            runs,
            paragraphs,
            label_width,
            ..
        } => {
            scale_runs(runs, m);
            scale_paragraphs(paragraphs, m);
            if let Some(width) = label_width {
                *width = coursecraft_course::safe_clamp(
                    m.len(*width),
                    coursecraft_course::MIN_MARKER_LABEL_WIDTH,
                    coursecraft_course::MAX_MARKER_LABEL_WIDTH,
                );
            }
        }
        ObjectKind::Icon {
            outline,
            background,
            ..
        } => {
            if let Some(outline) = outline {
                scale_outline(outline, m);
            }
            if let Some(IconBackground {
                outline: Some(outline),
                ..
            }) = background
            {
                scale_outline(outline, m);
            }
        }
        ObjectKind::Table { rows, borders, .. } => {
            for row in rows {
                for cell in &mut row.cells {
                    scale_text_style(&mut cell.style, m);
                    scale_runs(&mut cell.runs, m);
                    scale_paragraphs(&mut cell.paragraphs, m);
                    for edge in [
                        &mut cell.borders.top,
                        &mut cell.borders.right,
                        &mut cell.borders.bottom,
                        &mut cell.borders.left,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        scale_outline(edge, m);
                    }
                    if let Some(margins) = cell.margins.as_mut() {
                        scale_cell_margins(margins, m);
                    }
                }
            }
            if let Some(outline) = borders.outer.as_mut() {
                scale_outline(outline, m);
            }
            if let Some(outline) = borders.inner.as_mut() {
                scale_outline(outline, m);
            }
        }
        ObjectKind::ScrollPanel { content_height, .. } => {
            *content_height =
                clamp_len(m.len(*content_height), 0.0, MAX_SCROLL_CONTENT_HEIGHT).max(frame_h);
        }
        _ => {}
    }
}

fn scale_slide(slide: &mut Slide, m: Map) {
    scale_fill_style(slide.background_fill.as_mut(), m);
    for object in &mut slide.objects {
        scale_object(object, m);
    }
    for layer in &mut slide.layers {
        for object in &mut layer.objects {
            scale_object(object, m);
        }
    }
    if let Some(question) = slide.question.as_mut() {
        if let Some(frame) = question.frame.as_mut() {
            *frame = m.project_frame(*frame);
        }
        for frame in [
            &mut question.prompt_frame,
            &mut question.layout_prompt_frame,
            &mut question.answers_frame,
        ]
        .into_iter()
        .flatten()
        {
            *frame = m.project_frame(*frame);
        }
        for choice in &mut question.choices {
            if let Some(frame) = choice.frame.as_mut() {
                *frame = m.project_frame(*frame);
            }
        }
        for region in &mut question.regions {
            let r = m.project_frame(Rect {
                x: region.x,
                y: region.y,
                w: region.w,
                h: region.h,
            });
            (region.x, region.y, region.w, region.h) = (r.x, r.y, r.w, r.h);
        }
    }
}

/// Check the requested size against the bounds.
pub(crate) fn size_in_bounds(w: u32, h: u32) -> bool {
    (MIN_SIDE..=MAX_W).contains(&w) && (MIN_SIDE..=MAX_H).contains(&h)
}

/// Scale every slide, guide and named style of `course` by `m`.
fn scale_course(course: &mut Course, m: ResizeMap) {
    for scene in &mut course.scenes {
        for slide in &mut scene.slides {
            scale_slide(slide, m);
        }
    }
    for slide in course
        .masters
        .iter_mut()
        .chain(course.templates.iter_mut())
        .chain(course.feedback_layouts.iter_mut())
    {
        scale_slide(slide, m);
    }
    for bank in &mut course.banks {
        for slide in &mut bank.slides {
            scale_slide(slide, m);
        }
    }
    // Comment pins keep their spot by geometry only: their stored slide
    // pixels scale and centre with the slide; comment text never changes.
    for comment in &mut course.comments {
        if let Some(x) = comment.x
            && x.is_finite()
        {
            let scaled = (x * m.factor + m.dx).clamp(-f64::from(MAX_COORD), f64::from(MAX_COORD));
            comment.x = Some(f64::from(clamp_coord(scaled as f32)));
        }
        if let Some(y) = comment.y
            && y.is_finite()
        {
            let scaled = (y * m.factor + m.dy).clamp(-f64::from(MAX_COORD), f64::from(MAX_COORD));
            comment.y = Some(f64::from(clamp_coord(scaled as f32)));
        }
    }
    for guide in &mut course.editor.guides {
        guide.at = clamp_coord(if guide.vertical {
            m.x(guide.at)
        } else {
            m.y(guide.at)
        });
    }
    for named in &mut course.text_styles {
        scale_text_style(&mut named.style, m);
        if let Some(paragraph) = named.paragraphs.as_mut() {
            scale_paragraph(paragraph, m);
        }
    }
}

/// Change the slide size according to `mode`. Returns false when nothing changed.
pub(crate) fn set_slide_size(course: &mut Course, w: u32, h: u32, mode: ResizeMode) -> bool {
    let old = course.slide_size;
    if old.w == w && old.h == h {
        return false;
    }
    if mode != ResizeMode::Keep && old.w > 0 && old.h > 0 {
        // Scaling a pack's design with the rest of the course is not an edit of it.
        let before = crate::pack_masters(course);
        scale_course(course, ResizeMap::new(old.w, old.h, w, h, mode));
        crate::restamp_clean(&before, course);
    }
    course.slide_size = Size { w, h };
    true
}
