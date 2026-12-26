//! The live preview at the right of the Player window: the learner's own player
//! ([`PlayerFrame`], the one the published course uses) with the current slide
//! inside, drawn at the size of a real window and scaled to the space there is.
//!
//! It only shows: nothing in it can be clicked or focused, and no media plays.

use coursecraft_course::{Course, NextRequirement, PlayerLayout};
use coursecraft_logic::{Input, PlayPlan, Player, PlayerState};
use coursecraft_playback::MediaKind;
use coursecraft_render::{
    CaptionFrame, DrawerTab, MediaCache, MediaSource, PlayerFrame, SlideView,
};
use egui::emath::TSTransform;
use egui::{Rect, Sense, Ui, UiBuilder, Vec2, vec2};

/// What part of the player the preview shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewPane {
    /// The slide with the player bar.
    #[default]
    Slide,
    /// The drawer (or the side menu) open at a tab.
    Drawer(DrawerTab),
    /// The slide with a sample caption over it.
    Captions,
    /// The Play button shown before the course starts.
    StartScreen,
}

impl PreviewPane {
    /// The panes `course` can show, in order. A drawer tab the player would leave out is
    /// left out here too.
    #[must_use]
    pub fn available(course: &Course) -> Vec<Self> {
        let mut panes = vec![Self::Slide];
        if course.player.show_bar && course.player.show_menu {
            panes.extend(
                coursecraft_render::available_tabs(course)
                    .into_iter()
                    .map(Self::Drawer),
            );
        }
        panes.push(Self::Captions);
        panes.push(Self::StartScreen);
        panes
    }

    /// The pane's name in the row above the preview.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Slide => crate::tl!("Slide"),
            Self::Drawer(DrawerTab::Menu) => crate::tl!("Menu"),
            Self::Drawer(DrawerTab::Resources) => crate::tl!("Resources"),
            Self::Drawer(DrawerTab::Glossary) => crate::tl!("Glossary"),
            Self::Drawer(DrawerTab::Transcript) => crate::tl!("Transcript"),
            Self::Captions => crate::tl!("Captions"),
            Self::StartScreen => crate::tl!("Start screen"),
        }
    }
}

/// What the preview was last built from; anything else rebuilds it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Key {
    version: u64,
    slide: String,
}

/// A player stopped on one slide.
struct Playing {
    course: Course,
    state: PlayerState,
    plan: PlayPlan,
}

/// The preview's player, kept between frames and rebuilt when the settings change.
#[derive(Default)]
pub struct PlayerPreview {
    key: Option<Key>,
    pane: Option<PreviewPane>,
    playing: Option<Playing>,
    view: SlideView,
    frame: PlayerFrame,
    /// Where the player was drawn last frame, in window points.
    #[cfg(test)]
    pub(crate) last_rect: Option<Rect>,
}

/// Width of the player's side menu.
const SIDE_MENU_WIDTH: f32 = 320.0;

/// The window the player is drawn for before scaling: wide enough for the side menu,
/// with room for the bar under a slide of the course's own shape.
fn logical_size(course: &Course) -> Vec2 {
    let width = if course.player.layout == PlayerLayout::Sidebar {
        1120.0
    } else {
        860.0
    };
    let stage = if course.player.layout == PlayerLayout::Sidebar {
        width - SIDE_MENU_WIDTH
    } else {
        width
    };
    let (w, h) = (course.slide_size.w as f32, course.slide_size.h as f32);
    let ratio = if w > 0.0 && h > 0.0 && (h / w).is_finite() {
        h / w
    } else {
        9.0 / 16.0
    };
    vec2(width, (stage * ratio + 64.0).clamp(490.0, 900.0))
}

/// `course` reduced to what the preview shows: `slide` at rest with every object in
/// place, and only the names and notes of the others. Nothing is left that could move the
/// player to another slide or make the course unplayable.
fn still_course(course: &Course, slide: &str, with_objects: bool) -> Course {
    let mut still = course.clone();
    still.start_slide = Some(slide.to_owned());
    still.tracking = Default::default();
    still.background_audio = None;
    still.player.next_requires = NextRequirement::Nothing;
    for other in still.scenes.iter_mut().flat_map(|s| s.slides.iter_mut()) {
        other.transition = None;
        other.triggers.clear();
        // The window sets the course's player: a slide's own setting would hide it.
        other.player = None;
        other.draw = None;
        if other.id == slide && with_objects {
            // A question names its feedback layers: they stay, empty and never shown.
            for layer in &mut other.layers {
                layer.objects.clear();
                layer.triggers.clear();
                layer.groups.clear();
                layer.cue_points.clear();
                layer.hidden_base_objects.clear();
            }
            continue;
        }
        other.layers.clear();
        other.objects.clear();
        other.groups.clear();
        other.cue_points.clear();
        other.question = None;
        other.master = None;
        other.cursor = None;
    }
    if still.masters_need_play() {
        still = still.for_play().into_owned();
    }
    if let Some(slide) = still
        .scenes
        .iter_mut()
        .flat_map(|s| s.slides.iter_mut())
        .find(|s| s.id == slide)
    {
        slide.triggers.clear();
        for object in &mut slide.objects {
            object.timing = Default::default();
            object.entrance = None;
            object.exit = None;
            object.emphasis.clear();
            object.motion_paths.clear();
        }
    }
    still
}

fn start(course: Course) -> Option<Playing> {
    let (state, plan) = {
        let mut player = Player::with_draw_seed(&course, 1).ok()?;
        // The effects (sound, LMS calls) are dropped: the preview only shows.
        let _ = player.handle(&Input::Start);
        let plan = player.play_plan();
        (player.into_state(), plan)
    };
    Some(Playing {
        course,
        state,
        plan,
    })
}

impl PlayerPreview {
    /// Draw `course`'s player with `slide` in it, as large as fits in `size`. `version`
    /// changes whenever `course` does.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        size: Vec2,
        course: &Course,
        version: u64,
        slide: &str,
        pane: PreviewPane,
        media: (&mut MediaCache, &dyn MediaSource),
    ) {
        let (outer, _) = ui.allocate_exact_size(size, Sense::hover());
        if !outer.is_finite() || outer.width() < 8.0 || outer.height() < 8.0 {
            return;
        }
        let key = Key {
            version,
            slide: slide.to_owned(),
        };
        if self.key.as_ref() != Some(&key) {
            self.key = Some(key);
            self.playing = start(still_course(course, slide, true))
                .or_else(|| start(still_course(course, slide, false)));
            self.view = SlideView::new();
            self.pane = None;
        }
        if self.pane != Some(pane) {
            self.pane = Some(pane);
            self.frame = PlayerFrame::new();
            if let PreviewPane::Drawer(tab) = pane {
                self.frame.open_drawer_at(tab);
            }
        }
        let p = coursecraft_render::palette(ui.ctx());
        let Some(playing) = &self.playing else {
            ui.painter().text(
                outer.center(),
                egui::Align2::CENTER_CENTER,
                crate::tl!("The preview shows once the course has a slide it can play."),
                egui::FontId::proportional(coursecraft_render::SIZE_SMALL),
                p.text_secondary,
            );
            return;
        };
        let Ok(player) =
            Player::resume_trusted(&playing.course, playing.state.clone(), &playing.plan)
        else {
            return;
        };

        let logical = logical_size(course);
        let scale = (outer.width() / logical.x)
            .min(outer.height() / logical.y)
            .clamp(0.05, 1.25);
        let drawn = Rect::from_min_size(
            egui::pos2(
                outer.center().x - logical.x * scale * 0.5,
                outer.top().max(outer.center().y - logical.y * scale * 0.5),
            ),
            logical * scale,
        );
        ui.painter().rect_stroke(
            drawn,
            0.0,
            egui::Stroke::new(1.0, p.border),
            egui::StrokeKind::Outside,
        );
        #[cfg(test)]
        {
            self.last_rect = Some(drawn);
        }

        // Drawn at its real size on its own layer, which egui then scales into place.
        let layer = egui::LayerId::new(
            ui.layer_id().order,
            ui.scope_id().with("player_preview_layer"),
        );
        let to_window = TSTransform::from_translation(drawn.min.to_vec2())
            * TSTransform::from_scaling(scale)
            * TSTransform::from_translation(-drawn.min.to_vec2());
        let ctx = ui.ctx().clone();
        ctx.set_sublayer(ui.layer_id(), layer);
        ctx.set_transform_layer(layer, to_window);
        let logical_rect = Rect::from_min_size(drawn.min, logical);
        let clip = to_window.inverse() * ui.clip_rect().intersect(drawn);
        crate::content_region::mark_content_region(&ctx, layer, logical_rect);
        let mut player_ui = ui.new_child(
            UiBuilder::new()
                .layer_id(layer)
                .max_rect(logical_rect)
                .disabled()
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        player_ui.set_clip_rect(clip.intersect(logical_rect));
        player_ui.spacing_mut().item_spacing = Vec2::ZERO;
        // Disabled above, so Tab and screen readers skip it, but drawn in full colour: that
        // already faded the painter, so give it the opacity of the window back.
        player_ui.visuals_mut().disabled_alpha = 1.0;
        player_ui.set_opacity(ui.opacity());

        self.frame.reduced_motion = true;
        self.frame.can_speed = true;
        self.frame.can_fullscreen = true;
        self.frame.can_restart = true;
        self.frame.awaiting_start = pane == PreviewPane::StartScreen;
        self.frame.captions_on = pane == PreviewPane::Captions;
        self.frame
            .set_caption_frame(self.frame.captions_on.then(|| CaptionFrame {
                object: String::new(),
                text: crate::tl!("Sample closed caption text").to_owned(),
                kind: MediaKind::Audio,
                rect: None,
                dom: false,
            }));

        // The player reads keys and the pointer straight from the input: it must not see
        // what the author types in the window beside it.
        let saved = ctx.input(Clone::clone);
        ctx.input_mut(|i| {
            i.events.clear();
            i.keys_down.clear();
            i.pointer = Default::default();
            i.modifiers = Default::default();
        });
        let _ = self
            .frame
            .show(&mut player_ui, &player, &mut self.view, Some(media));
        ctx.input_mut(|i| *i = saved);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_still_slide_has_no_triggers_and_the_others_keep_only_their_names() {
        let mut course: Course =
            Course::from_json(include_str!("../../../examples/showcase/course.json")).unwrap();
        course.player.next_requires = NextRequirement::TimelineEnds;
        for slide in course.slides().map(|s| s.id.clone()).collect::<Vec<_>>() {
            let still = still_course(&course, &slide, true);
            assert_eq!(still.slides().count(), course.slides().count());
            let shown = still.slide(&slide).unwrap();
            assert!(shown.triggers.is_empty() && shown.player.is_none());
            for other in still.slides().filter(|s| s.id != slide) {
                assert!(other.objects.is_empty());
                assert_eq!(other.title, course.slide(&other.id).unwrap().title);
            }
            assert!(
                start(still.clone()).is_some(),
                "slide {slide} of a playable course must preview: {:?}",
                Player::with_draw_seed(&still, 1).err()
            );
        }
    }

    #[test]
    fn panes_follow_the_course() {
        let mut course = coursecraft_engine::Session::new_course("t").course;
        assert_eq!(
            PreviewPane::available(&course),
            [
                PreviewPane::Slide,
                PreviewPane::Drawer(DrawerTab::Menu),
                PreviewPane::Captions,
                PreviewPane::StartScreen,
            ]
        );
        course.player.show_transcript = true;
        assert!(
            PreviewPane::available(&course).contains(&PreviewPane::Drawer(DrawerTab::Transcript))
        );
        course.player.show_menu = false;
        assert_eq!(
            PreviewPane::available(&course),
            [
                PreviewPane::Slide,
                PreviewPane::Captions,
                PreviewPane::StartScreen
            ]
        );
    }
}
