//! The column a slide becomes on a phone held upright (`docs/spec/triggers.md`, "Phone
//! layout"). `coursecraft_course::phone_plan` says what goes where; this measures the text,
//! moves the composed items to their places, and takes positions in the column back to the
//! slide. Drawing, hit testing, the focus ring, the access tree, media and text fields all
//! work from the moved items, so none of them knows about the column.
//!
//! Places are in slide units from the window's top left corner, so what does not scroll keeps
//! still and what scrolls moves.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use coursecraft_course::{
    Autofit, Color, PhoneBlock, PhoneBlockKind, PhoneMetrics, PhonePlaced, Question, Size,
    TextStyle, Theme, VAlign, place_blocks,
};
use coursecraft_logic::{Input, Player};
use egui::{Context, Pos2, Rect, Vec2, pos2, vec2};

use crate::compose::{
    AnimLook, DrawItem, GroupAnim, Hit, ItemOwner, Visual, WHOLE_SOURCE, resting_item,
    resting_question_items, sequence_button_rects, word_bank_runs_right_to_left,
};
use crate::phone_order::Plans;
use crate::text_layout::text_box_layout;

/// The size of answers and of a prompt without a size of their own.
const ANSWER_SIZE: f32 = 22.0;
const PROMPT_SIZE: f32 = 28.0;
/// Where the text of an answer starts in its row, after the circle or box.
const ANSWER_TEXT_X: f32 = 44.0;
/// Room kept free between a text and the top and bottom of its row.
const ROW_PAD: f32 = 8.0;
/// The lines of a word bank, as they are composed for the slide.
const WORD_LINE: f32 = 48.0;
const WORD_SPACE: f32 = 8.0;

/// How far the column and the topmost sheet are scrolled, in slide units.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PhoneScroll {
    pub column: f32,
    pub sheet: f32,
}

/// How the items of an object take their place.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Look {
    /// The text wraps again in the new frame.
    Text,
    /// The frame takes the new size, and what is in it keeps its own.
    Stretch,
    /// Everything is drawn larger or smaller by this factor.
    Scaled(f32),
}

/// Where a part of the slide went.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    from: Rect,
    to: Rect,
    look: Look,
    /// Whether it is on a sheet over the column.
    sheet: bool,
}

impl Place {
    fn factor(&self) -> Vec2 {
        let ratio = |to: f32, from: f32| {
            if from > 0.0 && to.is_finite() {
                (to / from).clamp(1.0e-4, 1.0e4)
            } else {
                1.0
            }
        };
        match self.look {
            Look::Scaled(scale) => Vec2::splat(scale),
            Look::Text | Look::Stretch => vec2(
                ratio(self.to.width(), self.from.width()),
                ratio(self.to.height(), self.from.height()),
            ),
        }
    }

    fn point(&self, p: Pos2) -> Pos2 {
        self.to.min + (p - self.from.min) * self.factor()
    }

    fn back(&self, p: Pos2) -> Pos2 {
        self.from.min + (p - self.to.min) / self.factor()
    }

    fn rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.point(r.min), self.point(r.max))
    }
}

/// Where one of the question's items goes in the question's block.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Row {
    rect: Rect,
    /// Room kept free at the right of an answer's text.
    inset: Option<f32>,
}

/// The slide laid out as a column for one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct PhoneStage {
    /// The visible window in slide units, whole numbers.
    size: Size,
    metrics: PhoneMetrics,
    scroll: PhoneScroll,
    /// How far each can be scrolled.
    limit: PhoneScroll,
    /// The layer whose sheet is on top.
    sheet: Option<String>,
    /// Whether the column keeps still because of a sheet.
    modal: bool,
    places: HashMap<String, Place>,
    /// Reserved strip for a bound fill-in's right-answer line, keyed by its input object id.
    bound_answer: Option<(String, Rect)>,
    question: Option<(Rect, Vec<Row>)>,
    background: HashSet<String>,
    /// Those of the background that the learner can use.
    usable: HashSet<String>,
    master_background: HashSet<String>,
    /// Master objects drawn behind blocks.
    grounds: Vec<(String, Rect)>,
    /// Objects parked beside the slide: kept out of the window, for a screen reader.
    beside: HashSet<String>,
    plans: Plans,
}

fn to_egui(r: coursecraft_course::Rect) -> Rect {
    Rect::from_min_size(pos2(r.x, r.y), vec2(r.w, r.h))
}

impl PhoneStage {
    /// Lay out the slide the player is on in a window of `size` slide units.
    #[must_use]
    pub(crate) fn lay_out(
        ctx: &Context,
        player: &Player<'_>,
        plans: &mut Plans,
        size: Size,
        metrics: PhoneMetrics,
        scroll: PhoneScroll,
    ) -> Option<Self> {
        let slide = player.current_slide()?;
        let planned = plans.get(player)?;
        let plan = &planned.plan;
        let theme = &player.course().theme;
        let mut rows: Vec<Row> = Vec::new();
        let mut measure = |block: &PhoneBlock, width: f32| match block.kind {
            PhoneBlockKind::Question => {
                let items: Vec<DrawItem> = resting_question_items(player)
                    .into_iter()
                    .filter(|item| item.owner == ItemOwner::Question)
                    .collect();
                let (made, height) = QuestionFlow::new(ctx, theme, &metrics, width)
                    .run(&items, slide.question.as_ref());
                rows = made;
                height
            }
            _ => block
                .objects
                .first()
                .and_then(|id| slide.object(id))
                .and_then(|(object, _)| resting_item(player, object))
                .and_then(|mut item| {
                    flow_text(&mut item.visual, &metrics);
                    text_height(ctx, &item.visual, width)
                })
                .unwrap_or(block.frame.h),
        };

        let window = vec2(size.w as f32, size.h as f32);
        let mut stage = Self {
            size,
            metrics,
            scroll: PhoneScroll::default(),
            limit: PhoneScroll::default(),
            sheet: plan.sheets.last().map(|sheet| sheet.layer.clone()),
            modal: plan.sheets.iter().any(|sheet| sheet.modal),
            places: HashMap::new(),
            bound_answer: None,
            question: None,
            background: plan.background.iter().cloned().collect(),
            usable: plan.usable.iter().cloned().collect(),
            master_background: plan.master_background.iter().cloned().collect(),
            grounds: Vec::new(),
            beside: planned.order.beside.clone(),
            plans: plans.clone(),
        };
        let at = |y: f32| (metrics.margin, y, metrics.column());
        let limit = |end: f32| (end + metrics.margin - window.y).max(0.0);

        let resting_q = resting_question_items(player);
        let bound_input = bound_fill_in_correct_answer(player, slide);

        let (mut placed, mut end) =
            place_blocks(&plan.blocks, at(metrics.margin), &metrics, &mut measure);
        let mut bound_column_strip = bound_input.as_ref().and_then(|(id, text)| {
            reserve_bound_answer(ctx, theme, &metrics, &mut placed, &mut end, id, text)
        });

        let has_question_block = plan
            .blocks
            .iter()
            .any(|b| b.kind == PhoneBlockKind::Question)
            || plan
                .sheets
                .iter()
                .any(|s| s.blocks.iter().any(|b| b.kind == PhoneBlockKind::Question));
        let mut trailing_question: Option<(Rect, Vec<Row>)> = None;
        if !has_question_block {
            let own_items: Vec<DrawItem> = resting_q
                .into_iter()
                .filter(|item| item.owner == ItemOwner::Question)
                .collect();
            if !own_items.is_empty() {
                let (made, height) = QuestionFlow::new(ctx, theme, &metrics, metrics.column())
                    .run(&own_items, slide.question.as_ref());
                let top = if placed.is_empty() {
                    metrics.margin
                } else {
                    end + metrics.gap
                };
                trailing_question = Some((
                    Rect::from_min_size(pos2(metrics.margin, top), vec2(metrics.column(), height)),
                    made,
                ));
                end = top + height;
            }
        }

        stage.limit.column = limit(end);
        stage.scroll.column = clamped(scroll.column, stage.limit.column);
        for block in &placed {
            stage.put(block, -stage.scroll.column, false);
            if let Some(ground) = &block.block.ground {
                let frame = to_egui(block.frame).translate(vec2(0.0, -stage.scroll.column));
                let band = Rect::from_x_y_ranges(
                    0.0..=window.x,
                    frame.top() - metrics.gap * 0.5..=frame.bottom() + metrics.gap * 0.5,
                );
                stage.grounds.push((ground.clone(), band));
            }
        }
        if let Some((id, strip)) = bound_column_strip.take() {
            stage.bound_answer = Some((id, strip.translate(vec2(0.0, -stage.scroll.column))));
        }
        let trailing_rows = if let Some((frame, made)) = trailing_question {
            stage.question = Some((frame.translate(vec2(0.0, -stage.scroll.column)), Vec::new()));
            Some(made)
        } else {
            None
        };

        let last = plan.sheets.len().saturating_sub(1);
        for (i, sheet) in plan.sheets.iter().enumerate() {
            stage.background.extend(sheet.background.iter().cloned());
            let (mut placed, mut end) =
                place_blocks(&sheet.blocks, at(0.0), &metrics, &mut measure);
            let bound_sheet_strip = bound_input.as_ref().and_then(|(id, text)| {
                reserve_bound_answer(ctx, theme, &metrics, &mut placed, &mut end, id, text)
            });
            let free = window.y - 2.0 * metrics.margin - end;
            let top = if free >= 0.0 {
                metrics.margin + free * 0.5
            } else if i == last {
                stage.limit.sheet = -free;
                stage.scroll.sheet = clamped(scroll.sheet, stage.limit.sheet);
                metrics.margin - stage.scroll.sheet
            } else {
                metrics.margin
            };
            for block in &placed {
                stage.put(block, top, true);
            }
            if let Some((id, strip)) = bound_sheet_strip {
                stage.bound_answer = Some((id, strip.translate(vec2(0.0, top))));
            }
        }
        // The question's rows are measured from the corner of its block.
        if let Some(made) = trailing_rows {
            rows = made;
        }
        if let Some((frame, slots)) = &mut stage.question {
            for row in &mut rows {
                row.rect = row.rect.translate(frame.min.to_vec2());
            }
            *slots = rows;
        }
        Some(stage)
    }

    /// The same window and scrolling with what the slide shows now.
    #[must_use]
    pub fn again(&self, ctx: &Context, player: &Player<'_>) -> Option<Self> {
        let mut plans = self.plans.clone();
        Self::lay_out(
            ctx,
            player,
            &mut plans,
            self.size,
            self.metrics,
            self.scroll,
        )
    }

    fn put(&mut self, placed: &PhonePlaced<'_>, down: f32, sheet: bool) {
        let to = to_egui(placed.frame).translate(vec2(0.0, down));
        let block = placed.block;
        let look = match block.kind {
            PhoneBlockKind::Question => {
                self.question = Some((to, Vec::new()));
                return;
            }
            PhoneBlockKind::Text => Look::Text,
            PhoneBlockKind::Card => Look::Stretch,
            PhoneBlockKind::Control if to.width() < block.frame.w * placed.scale - 0.01 => {
                Look::Stretch
            }
            PhoneBlockKind::Control | PhoneBlockKind::Whole(_) => Look::Scaled(placed.scale),
        };
        for id in &block.objects {
            self.places.insert(
                id.clone(),
                Place {
                    from: to_egui(block.frame),
                    to,
                    look,
                    sheet,
                },
            );
        }
    }

    /// The window in slide units.
    #[must_use]
    pub const fn size(&self) -> Size {
        self.size
    }

    /// The layer whose sheet stands over the column, the topmost of several.
    #[must_use]
    pub fn sheet(&self) -> Option<&str> {
        self.sheet.as_deref()
    }

    /// The scrolling this was laid out with, kept to what there is to scroll.
    #[must_use]
    pub const fn scroll(&self) -> PhoneScroll {
        self.scroll
    }

    /// The scrolling after moving on by `by` slide units: the sheet as long as it can, else the
    /// column, unless the sheet keeps it still.
    #[must_use]
    pub fn scrolled(&self, by: f32) -> PhoneScroll {
        let mut scroll = self.scroll;
        if self.sheet.is_some() {
            scroll.sheet = clamped(scroll.sheet + by, self.limit.sheet);
        }
        let sheet_moved = (scroll.sheet - self.scroll.sheet).abs() > 0.0;
        if !self.modal && !sheet_moved {
            scroll.column = clamped(scroll.column + by, self.limit.column);
        }
        scroll
    }

    /// The scrolling that brings `rect`, a place in the window, into view. `object` is what
    /// stands there, if it is an object.
    #[must_use]
    pub fn showing(&self, rect: Rect, object: Option<&str>) -> PhoneScroll {
        let mut scroll = self.scroll;
        if !rect.is_finite() || object.is_some_and(|id| self.background.contains(id)) {
            return scroll;
        }
        let pad = self.metrics.gap;
        let height = self.size.h as f32;
        let by = if rect.height() + 2.0 * pad > height || rect.top() < pad {
            rect.top() - pad
        } else if rect.bottom() > height - pad {
            rect.bottom() - (height - pad)
        } else {
            0.0
        };
        let sheet = object
            .and_then(|id| self.places.get(id))
            .is_some_and(|place| place.sheet);
        if sheet {
            scroll.sheet = clamped(scroll.sheet + by, self.limit.sheet);
        } else {
            scroll.column = clamped(scroll.column + by, self.limit.column);
        }
        scroll
    }

    /// The scrolling that brings the first of `objects` that is in the column into view.
    /// `None` when none is, or when all stand on a sheet.
    #[must_use]
    pub fn showing_objects<'o>(
        &self,
        objects: impl Iterator<Item = &'o str>,
    ) -> Option<PhoneScroll> {
        let rect = objects
            .filter_map(|id| self.places.get(id))
            .filter(|place| !place.sheet)
            .map(|place| place.to)
            .reduce(|a, b| if b.top() < a.top() { b } else { a })?;
        Some(self.showing(rect, None))
    }

    /// Where a rect of the slide that belongs to `object` stands in the window.
    #[must_use]
    pub fn drawn_rect(&self, object: &str, rect: Rect) -> Option<Rect> {
        self.places.get(object).map(|place| place.rect(rect))
    }

    /// Where a point of the slide that belongs to `object` stands in the window.
    #[must_use]
    pub fn drawn_pos(&self, object: &str, pos: Pos2) -> Option<Pos2> {
        self.places.get(object).map(|place| place.point(pos))
    }

    /// Where the slide's hotspot picture shows what is at `rect` on the slide.
    #[must_use]
    pub fn hotspot_rect(&self, player: &Player<'_>, rect: Rect) -> Option<Rect> {
        self.drawn_rect(hotspot_image(player)?, rect)
    }

    /// How much larger `object` is drawn than on the slide, top to bottom.
    #[must_use]
    pub fn scale_of(&self, object: &str) -> f32 {
        match self.places.get(object).map(|place| place.look) {
            Some(Look::Scaled(scale)) if scale > 0.0 => scale,
            _ => 1.0,
        }
    }

    /// The block `object` is in: how far it can be dragged.
    #[must_use]
    pub fn block_of(&self, object: &str) -> Option<Rect> {
        self.places.get(object).map(|place| place.to)
    }

    /// Whether the block of `object` has a block above it and one below it in the
    /// column as laid out. `None` when `object` is not in the column.
    #[must_use]
    pub fn block_neighbors(&self, object: &str) -> Option<(bool, bool)> {
        fn find(blocks: &[PhoneBlock], object: &str) -> Option<(bool, bool)> {
            for (index, block) in blocks.iter().enumerate() {
                if block.objects.iter().any(|id| id == object) {
                    return Some((index > 0, index + 1 < blocks.len()));
                }
            }
            for block in blocks {
                if let Some(found) = find(&block.inner, object) {
                    return Some(found);
                }
            }
            None
        }
        let planned = self.plans.latest()?;
        if let Some(found) = find(&planned.plan.blocks, object) {
            return Some(found);
        }
        planned
            .plan
            .sheets
            .iter()
            .find_map(|sheet| find(&sheet.blocks, object))
    }

    /// Where the master's object stands whose node in the access tree has `key`.
    pub(crate) fn master_rect(&self, key: &str) -> Option<Rect> {
        let is = |id: &str| key.strip_suffix(id).is_some_and(|rest| rest.ends_with(':'));
        if self.master_background.iter().any(|id| is(id)) {
            return Some(crate::phone_view::window_rect(self.size));
        }
        self.grounds
            .iter()
            .find(|(id, _)| is(id))
            .map(|(_, band)| *band)
    }

    /// Put the positions of `input`, which the pointer took from the column, back on the slide.
    pub fn to_slide(&self, player: &Player<'_>, input: &mut Input) {
        let image = hotspot_image(player);
        let (object, x, y) = match input {
            Input::HotspotClicked { x, y } => (image, x, y),
            Input::ObjectDropped { object, x, y } => (Some(object.as_str()), x, y),
            Input::DragDropped { item, x, y, .. } => (Some(item.as_str()), x, y),
            _ => return,
        };
        if let Some(place) = object.and_then(|id| self.places.get(id)) {
            let at = place.back(pos2(*x, *y));
            (*x, *y) = (at.x, at.y);
        }
    }

    /// Move `items`, composed for the slide, to their places in the window. What takes no
    /// place is not drawn.
    pub fn reflow(&self, ctx: &Context, items: &mut Vec<DrawItem>) {
        let window = Rect::from_min_size(Pos2::ZERO, vec2(self.size.w as f32, self.size.h as f32));
        let mut under: Vec<DrawItem> = Vec::new();
        let mut masters: HashMap<String, DrawItem> = HashMap::new();
        let mut over: Vec<DrawItem> = Vec::with_capacity(items.len());
        let mut groups = Groups::default();
        let mut row = 0;
        for mut item in std::mem::take(items) {
            match &item.owner {
                ItemOwner::Background => {
                    cover(&mut item, window);
                    under.push(item);
                }
                ItemOwner::Master(id) if self.master_background.contains(id) => {
                    cover(&mut item, window);
                    under.push(item);
                }
                ItemOwner::Master(id) => {
                    if !item.is_state_extra {
                        masters.entry(id.clone()).or_insert(item);
                    }
                }
                ItemOwner::Object(id) if self.background.contains(id) => {
                    if !item.is_state_extra {
                        // One that can be used is used anywhere beside the blocks.
                        let hit = if self.usable.contains(id) {
                            item.hit.clone()
                        } else {
                            Hit::None
                        };
                        cover(&mut item, window);
                        item.hit = hit;
                        over.push(item);
                    }
                }
                ItemOwner::Object(id) => {
                    if let Some(place) = self.places.get(id).copied() {
                        self.place(ctx, &mut item, place, &mut groups);
                        over.push(item);
                    } else if self.beside.contains(id) {
                        // Left of the window: not seen, and still read.
                        let corner = pos2(-item.rect.width() - window.width(), 0.0);
                        item.rect = Rect::from_min_size(corner, item.rect.size());
                        item.group_anim = None;
                        over.push(item);
                    }
                }
                ItemOwner::Question => {
                    if let Some((frame, rows)) = &self.question
                        && let Some(slot) = rows.get(row)
                    {
                        self.place_answer(&mut item, *slot);
                        if let Some(group) = &item.group_anim {
                            item.group_anim = Some(groups.moved(group, *frame, Vec2::splat(1.0)));
                        }
                        over.push(item);
                    }
                    row += 1;
                }
                ItemOwner::None => {
                    item.rect = window;
                    over.push(item);
                }
            }
        }
        for (id, band) in &self.grounds {
            if let Some(ground) = masters.get(id) {
                let mut ground = ground.clone();
                cover(&mut ground, *band);
                under.push(ground);
            }
        }
        under.append(&mut over);
        *items = under;
    }

    fn place(&self, ctx: &Context, item: &mut DrawItem, place: Place, groups: &mut Groups) {
        if matches!(item.visual, Visual::CorrectAnswer { .. })
            && let Some((id, strip)) = &self.bound_answer
            && matches!(&item.owner, ItemOwner::Object(owner) if owner == id)
        {
            item.rect = *strip;
            item.clip_rect = None;
            item.group_anim = None;
            item.anim.scale = (1.0, 1.0);
            return;
        }
        let factor = place.factor();
        let center = place.point(item.rect.center());
        let mut size = item.rect.size() * factor;
        match place.look {
            Look::Scaled(scale) => match &mut item.visual {
                // A finger must still hit them.
                Visual::Marker { .. } | Visual::HotspotMarker => size = item.rect.size(),
                Visual::RegionOutline { .. } => {}
                Visual::ScrollPanel { thumb, .. } => {
                    *thumb = thumb.map(|thumb| place.rect(thumb));
                }
                _ => {
                    item.anim.scale.0 *= scale;
                    item.anim.scale.1 *= scale;
                }
            },
            Look::Text | Look::Stretch => {
                if item.is_state_extra || matches!(item.visual, Visual::CorrectAnswer { .. }) {
                    size = item.rect.size();
                    size.x = size.x.min(place.to.width());
                } else if place.look == Look::Text {
                    flow_text(&mut item.visual, &self.metrics);
                }
            }
        }
        item.rect = Rect::from_center_size(center, size);
        item.clip_rect = item.clip_rect.map(|clip| place.rect(clip));
        if let Some(mask) = &mut item.anim.mask {
            mask.frame = Rect::from_center_size(
                place.point(mask.frame.center()),
                mask.frame.size() * factor,
            );
        }
        if let Some(group) = &item.group_anim {
            item.group_anim = Some(groups.moved(group, place.rect(group.frame), factor));
        }
        if place.look == Look::Text {
            crate::text_layout::fill_item_links(ctx, std::slice::from_mut(item));
        }
    }

    fn place_answer(&self, item: &mut DrawItem, row: Row) {
        item.rect = row.rect;
        let metrics = &self.metrics;
        match &mut item.visual {
            Visual::Prompt { style, .. } => {
                readable(style, true, metrics);
            }
            Visual::ChoiceRow {
                answer_style,
                picture_inset,
                ..
            } => {
                readable(answer_style, false, metrics);
                if let Some(inset) = row.inset {
                    *picture_inset = inset;
                }
            }
            Visual::FillIn { answer_style, .. }
            | Visual::SequenceRow { answer_style, .. }
            | Visual::WordBankText { answer_style, .. }
            | Visual::WordBankBlank { answer_style, .. }
            | Visual::WordBankWord { answer_style, .. }
            | Visual::MatchRow { answer_style, .. } => {
                readable(answer_style, false, metrics);
            }
            _ => {}
        }
    }
}

/// The `(input_object_id, text)` of a reviewed bound fill-in's right-answer line, when shown.
fn bound_fill_in_correct_answer(
    player: &Player<'_>,
    slide: &coursecraft_course::Slide,
) -> Option<(String, String)> {
    if !player.is_reviewing() || !player.review_shows_correct() {
        return None;
    }
    let question = slide.question.as_ref()?;
    if question.kind != coursecraft_course::QuestionKind::FillIn {
        return None;
    }
    let input_id = question.input_object.as_deref()?;
    if !player
        .state()
        .answers
        .get(&slide.id)
        .is_some_and(|answer| !answer.correct)
    {
        return None;
    }
    let accepted = question.accepted.first()?;
    let text = coursecraft_course::fill(
        player.course().chrome_string("correctAnswer"),
        &[("answer", &player.display_text(accepted))],
    );
    Some((input_id.to_owned(), text))
}

/// Reserve room right below `input_id`'s block for a bound fill-in's right-answer line,
/// shifting everything below it down and growing any enclosing card.
fn reserve_bound_answer(
    ctx: &Context,
    theme: &Theme,
    metrics: &PhoneMetrics,
    placed: &mut [PhonePlaced<'_>],
    end: &mut f32,
    input_id: &str,
    text: &str,
) -> Option<(String, Rect)> {
    let idx = placed
        .iter()
        .position(|p| p.block.objects.iter().any(|id| id == input_id))?;
    let control = placed[idx].frame;
    let control_bottom = control.y + control.h;
    let mut strip_x = metrics.margin;
    let mut strip_w = metrics.column();
    for p in placed.iter().take(idx) {
        if p.block.kind == PhoneBlockKind::Card
            && p.frame.y <= control.y + 0.1
            && p.frame.y + p.frame.h >= control_bottom - 0.1
        {
            let pad = metrics.gap.min(p.frame.w * 0.25);
            strip_x = p.frame.x + pad;
            strip_w = (p.frame.w - 2.0 * pad).max(1.0);
        }
    }
    let flow = QuestionFlow::new(ctx, theme, metrics, strip_w);
    let style = TextStyle {
        size: ANSWER_SIZE * 0.85,
        ..theme_style(false)
    };
    let text_h = flow.text(text, Some(&style), false, strip_w - 12.0);
    let strip_h = (text_h + 4.0).max(1.0);
    let gap = 4.0;
    let extra = gap + strip_h;
    let strip = Rect::from_min_size(pos2(strip_x, control_bottom + gap), vec2(strip_w, strip_h));

    for (i, p) in placed.iter_mut().enumerate() {
        if i == idx {
            continue;
        }
        if p.block.kind == PhoneBlockKind::Card
            && p.frame.y <= control.y + 0.1
            && p.frame.y + p.frame.h >= control_bottom - 0.1
        {
            p.frame.h += extra;
        } else if p.frame.y >= control_bottom - 0.1 {
            p.frame.y += extra;
        }
    }
    *end += extra;
    Some((input_id.to_owned(), strip))
}

/// The picture the slide's hotspot question is about.
fn hotspot_image<'a>(player: &'a Player<'_>) -> Option<&'a str> {
    player
        .current_slide()?
        .question
        .as_ref()?
        .hotspot_image
        .as_deref()
}

fn clamped(value: f32, limit: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, limit.max(0.0))
    } else {
        0.0
    }
}

/// Group animations moved to their place. Items that share one keep sharing it.
#[derive(Default)]
struct Groups(Vec<(Arc<GroupAnim>, Arc<GroupAnim>)>);

impl Groups {
    fn moved(&mut self, group: &Arc<GroupAnim>, frame: Rect, factor: Vec2) -> Arc<GroupAnim> {
        if let Some((_, moved)) = self.0.iter().find(|(from, _)| Arc::ptr_eq(from, group)) {
            return moved.clone();
        }
        let mut moved = GroupAnim::clone(group);
        moved.frame = frame;
        moved.sample.offset.0 *= factor.x;
        moved.sample.offset.1 *= factor.y;
        let moved = Arc::new(moved);
        self.0.push((group.clone(), moved.clone()));
        moved
    }
}

/// Fill `frame` with a background. A picture keeps its proportions and loses its edges.
fn cover(item: &mut DrawItem, frame: Rect) {
    if let Visual::Image { crop, .. } = &mut item.visual
        && item.rect.is_positive()
        && frame.is_positive()
    {
        let whole = crop.unwrap_or(WHOLE_SOURCE);
        let wider = item.rect.aspect_ratio() / frame.aspect_ratio();
        let keep = if wider > 1.0 {
            vec2(1.0 / wider, 1.0)
        } else {
            vec2(1.0, wider)
        };
        if keep.is_finite() {
            *crop = Some(Rect::from_center_size(whole.center(), whole.size() * keep));
        }
    }
    item.rect = frame;
    item.stretch = true;
    item.hit = Hit::None;
    item.clip_rect = None;
    item.group_anim = None;
    item.anim = AnimLook {
        tint: item.anim.tint,
        ..AnimLook::IDENTITY
    };
}

/// Make a text box show its text at a readable size, in one column that wraps.
fn flow_text(visual: &mut Visual, metrics: &PhoneMetrics) {
    if let Visual::Text {
        runs,
        autofit,
        wrap,
        columns,
        scroll,
        ..
    } = visual
    {
        for run in runs {
            run.size = metrics.text_size(run.size);
        }
        *autofit = Autofit::None;
        *wrap = true;
        *columns = 1;
        *scroll = None;
    }
}

/// How tall a text box of this `width` must be for its whole text.
fn text_height(ctx: &Context, visual: &Visual, width: f32) -> Option<f32> {
    let Visual::Text {
        runs,
        paragraphs,
        align,
        insets,
        direction,
        ..
    } = visual
    else {
        return None;
    };
    // Tall enough that the insets are never cut, as they are in a small box.
    let area = Rect::from_min_size(
        Pos2::ZERO,
        vec2(width, coursecraft_course::MAX_TEXT_SCROLL_HEIGHT),
    );
    let (text_rect, layout_rect, _) = text_box_layout(area, 1.0, *insets, *direction)?;
    let laid = crate::stacked_text::layout_directed(
        ctx,
        layout_rect,
        1.0,
        runs,
        paragraphs,
        *align,
        VAlign::Top,
        Autofit::None,
        true,
        (1, 0.0),
        *direction,
    );
    // A line laid out at the window's scale may be a little taller than measured.
    Some(laid.height + area.height() - text_rect.height() + 2.0)
}

/// Give a text of the question a readable size, and say how much larger it became.
fn readable(style: &mut Option<TextStyle>, heading: bool, metrics: &PhoneMetrics) -> f32 {
    let default = if heading { PROMPT_SIZE } else { ANSWER_SIZE };
    let size = style
        .as_ref()
        .map(|style| style.size)
        .filter(|size| size.is_finite() && *size > 0.0)
        .unwrap_or(default);
    let wanted = metrics.text_size(size);
    if (wanted - size).abs() < 0.01 {
        return 1.0;
    }
    style.get_or_insert_with(|| theme_style(heading)).size = wanted;
    wanted / size
}

/// A style that leaves the font and the colour to the theme.
fn theme_style(heading: bool) -> TextStyle {
    TextStyle {
        font: String::new(),
        color: Color(String::new()),
        bold: heading,
        ..TextStyle::default()
    }
}

/// Puts the question's prompt and answers under each other.
struct QuestionFlow<'a> {
    ctx: &'a Context,
    theme: &'a Theme,
    metrics: &'a PhoneMetrics,
    width: f32,
    y: f32,
    rows: Vec<Row>,
    /// The last answer's row, for what belongs to it.
    row: Rect,
    /// Whether that answer's picture stands beside its text.
    beside: bool,
    words: Option<Words>,
    /// The word bank's sentence runs from the right: its words are set from the left, as
    /// they are composed, and each is then turned about the column.
    right_to_left: bool,
}

/// Where the next word of a word bank goes.
struct Words {
    x: f32,
    y: f32,
    /// The last word's frame on the slide.
    last: Rect,
    /// Where the longest line ends on the slide.
    right: f32,
    in_bank: bool,
}

impl<'a> QuestionFlow<'a> {
    fn new(ctx: &'a Context, theme: &'a Theme, metrics: &'a PhoneMetrics, width: f32) -> Self {
        Self {
            ctx,
            theme,
            metrics,
            width,
            y: 0.0,
            rows: Vec::new(),
            row: Rect::ZERO,
            beside: false,
            words: None,
            right_to_left: false,
        }
    }

    /// The place of every item of `question`, and the height of them all.
    fn run(mut self, items: &[DrawItem], question: Option<&Question>) -> (Vec<Row>, f32) {
        self.right_to_left =
            question.is_some_and(|question| word_bank_runs_right_to_left(items, question));
        let right = items
            .iter()
            .filter(|item| {
                matches!(
                    item.visual,
                    Visual::WordBankText { .. } | Visual::WordBankBlank { .. }
                )
            })
            .map(|item| item.rect.right())
            .fold(0.0, f32::max);
        for (i, item) in items.iter().enumerate() {
            let row = self.item(item, items.get(i + 1), right);
            self.rows.push(row);
        }
        let height = (self.y - self.metrics.gap).max(1.0);
        (self.rows, height)
    }

    /// The height of `text` in `width`, at the size it is shown.
    fn text(&self, text: &str, style: Option<&TextStyle>, heading: bool, width: f32) -> f32 {
        let mut style = style.cloned();
        readable(&mut style, heading, self.metrics);
        let font = crate::font::question_label_font(
            self.ctx,
            Some(self.theme),
            style.as_ref(),
            heading,
            1.0,
        );
        let mut job = egui::text::LayoutJob::simple(
            text.to_owned(),
            font,
            egui::Color32::WHITE,
            width.max(1.0),
        );
        crate::text_layout::apply_text_language(self.ctx, &mut job);
        self.ctx.fonts_mut(|fonts| fonts.layout_job(job)).size().y
    }

    /// Take a row of `height` under the last one.
    fn take(&mut self, height: f32) -> Rect {
        let rect = Rect::from_min_size(pos2(0.0, self.y), vec2(self.width, height.max(1.0)));
        self.y = rect.bottom() + self.metrics.gap;
        self.row = rect;
        rect
    }

    fn answer(&mut self, text: f32) -> Rect {
        self.take((text + 2.0 * ROW_PAD).max(self.metrics.min_answer))
    }

    fn item(&mut self, item: &DrawItem, next: Option<&DrawItem>, right: f32) -> Row {
        let plain = |rect: Rect| Row { rect, inset: None };
        match &item.visual {
            Visual::Prompt { text, style } => {
                let insets = style.as_ref().and_then(|s| s.insets).unwrap_or_default();
                let inset = |v: f32| {
                    if v.is_finite() {
                        v.clamp(0.0, 200.0)
                    } else {
                        0.0
                    }
                };
                let width = self.width - inset(insets.left) - inset(insets.right);
                let height = self.text(text, style.as_ref(), true, width);
                plain(self.take(height + inset(insets.top) + inset(insets.bottom)))
            }
            Visual::ChoiceRow {
                text,
                answer_style,
                mark,
                picture_inset,
                ..
            } => {
                let picture = next
                    .filter(|next| matches!(next.visual, Visual::Image { .. }))
                    .map_or(0.0, |next| self.picture_side(next.rect));
                let beside = picture > 0.0 && *picture_inset > 0.0;
                self.beside = beside;
                let mut height = 0.0;
                let mut inset = 0.0;
                // The mark grows with the row, and leaves the text less room.
                for _ in 0..2 {
                    let mark = if mark.is_some() {
                        12.0 + 0.6 * f32::max(height, self.metrics.min_answer)
                    } else {
                        0.0
                    };
                    inset = mark + if beside { picture + 4.0 } else { 0.0 };
                    let width = self.width - ANSWER_TEXT_X - inset;
                    let text = self.text(text, answer_style.as_ref(), false, width);
                    height = (text + 2.0 * ROW_PAD)
                        .max(picture + 8.0)
                        .max(self.metrics.min_answer);
                }
                Row {
                    rect: self.take(height),
                    inset: Some(inset),
                }
            }
            // The picture of the answer above it.
            Visual::Image { .. } => {
                let side = self.picture_side(item.rect);
                let inset = self.rows.last().and_then(|row| row.inset).unwrap_or(0.0);
                let x = if self.beside {
                    self.width - inset
                } else {
                    ANSWER_TEXT_X
                };
                plain(Rect::from_min_size(
                    pos2(x, self.row.center().y - side * 0.5),
                    Vec2::splat(side),
                ))
            }
            Visual::CorrectAnswer { text } => {
                let style = TextStyle {
                    size: ANSWER_SIZE * 0.85,
                    ..theme_style(false)
                };
                let height = self.text(text, Some(&style), false, self.width - 12.0);
                if self.y > 0.0 {
                    self.y = (self.y - self.metrics.gap).max(0.0);
                }
                plain(self.take(height + 4.0))
            }
            Visual::FillIn { multiline, .. } => {
                let height = if *multiline { item.rect.height() } else { 0.0 };
                plain(self.take(height.max(self.metrics.min_answer)))
            }
            Visual::SequenceRow {
                text, answer_style, ..
            } => {
                let width = self.width - 12.0 - 72.0;
                let height = self.text(text, answer_style.as_ref(), false, width);
                plain(self.answer(height))
            }
            Visual::SequenceButton { up, .. } => {
                let (above, below) = sequence_button_rects(self.row);
                plain(if *up { above } else { below })
            }
            Visual::MatchRow {
                left, answer_style, ..
            } => {
                let width = self.width * 0.54 - 24.0;
                let height = self.text(left, answer_style.as_ref(), false, width);
                plain(self.answer(height))
            }
            Visual::WordBankText { answer_style, .. }
            | Visual::WordBankBlank { answer_style, .. } => {
                plain(self.word(item.rect, answer_style.as_ref(), right, false))
            }
            Visual::WordBankWord { answer_style, .. } => {
                plain(self.word(item.rect, answer_style.as_ref(), right, true))
            }
            _ => plain(self.take(item.rect.height())),
        }
    }

    fn picture_side(&self, rect: Rect) -> f32 {
        rect.width()
            .max(self.metrics.min_answer)
            .min(self.width * 0.35)
    }

    /// The place of a word, a blank or a word of the bank that is `from` on the slide.
    fn word(&mut self, from: Rect, style: Option<&TextStyle>, right: f32, bank: bool) -> Rect {
        let larger = readable(&mut style.cloned(), false, self.metrics);
        let size = vec2(
            (from.width() * larger).min(self.width),
            from.height() * larger,
        );
        let line = WORD_LINE * larger;
        let words = self.words.get_or_insert(Words {
            x: 0.0,
            y: self.y,
            last: from,
            right,
            in_bank: bank,
        });
        if bank && !words.in_bank {
            // The bank starts under the sentence.
            words.in_bank = true;
            words.x = 0.0;
            words.y += line + 16.0;
            words.last = from;
        }
        let same_line = (from.top() - words.last.top()).abs() < 1.0;
        let gap = if bank {
            self.metrics.gap
        } else if same_line {
            (from.left() - words.last.right()).max(0.0)
        } else {
            WORD_SPACE
        };
        // The author ended the line where the next word would still have fitted.
        let ended = !bank
            && !same_line
            && words.last.right() + WORD_SPACE + from.width() < words.right - 1.0;
        let x = if words.x > 0.0 { words.x + gap } else { 0.0 };
        let rect = if ended || (words.x > 0.0 && x + size.x > self.width) {
            words.y += if bank { size.y + gap } else { line };
            Rect::from_min_size(pos2(0.0, words.y), size)
        } else {
            Rect::from_min_size(pos2(x, words.y), size)
        };
        words.x = rect.right();
        words.last = from;
        let rect = if self.right_to_left {
            rect.translate(vec2(self.width - rect.left() - rect.right(), 0.0))
        } else {
            rect
        };
        self.y = rect.bottom() + self.metrics.gap;
        self.row = rect;
        rect
    }
}

#[cfg(test)]
#[path = "phone_tests.rs"]
mod tests;
