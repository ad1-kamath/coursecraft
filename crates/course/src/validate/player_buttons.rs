//! Triggers on the player's own buttons, and slides the learner cannot go on from.

use super::triggers::check_condition;
use super::{Ctx, slide_has_forward_trigger};
use crate::{Course, Event, NavMode, PlayerButton, Slide};

/// Warn about a trigger on a button this slide does not show. A master's triggers
/// run on slides with settings of their own, and a bank question takes those of its
/// draw slide, so neither is judged here.
pub(super) fn check_player_button_event(
    course: &Course,
    cx: &mut Ctx<'_>,
    slide: &Slide,
    button: PlayerButton,
) {
    if cx.skip_warnings
        || course.master(&slide.id).is_some()
        || course.bank_slide(&slide.id).is_some()
    {
        return;
    }
    let settings = course.player_for(slide);
    let shown = match button {
        // Submit gives way to Previous and Next once the question is answered.
        PlayerButton::Next | PlayerButton::Previous => {
            settings.nav_available() || (course.bar_submits(slide) && course.player.show_nav)
        }
        PlayerButton::Submit => course.bar_submits(slide) && !slide.has_own_submit(),
        PlayerButton::Menu => settings.menu_available(),
    };
    if !shown {
        cx.warn(format!(
            "the player does not show its {} button on this slide; the trigger never fires",
            button.name()
        ));
    }
}

/// The conditions that lock Next and Previous on `slide`.
pub(super) fn check_lock_conditions(course: &Course, cx: &mut Ctx<'_>, slide: &Slide) {
    let Some(player) = &slide.player else {
        return;
    };
    cx.with_field("player", |cx| {
        for (field, condition) in [
            ("next_when", &player.next_when),
            ("previous_when", &player.previous_when),
        ] {
            if let Some(condition) = condition {
                cx.with_field(field, |cx| check_condition(course, cx, slide, condition, 1));
            }
        }
    });
}

/// Why the learner cannot go on from `slide`, with the field to look at. The last
/// slide is not judged here.
pub(crate) fn dead_end(course: &Course, slide: &Slide) -> Option<(&'static str, String)> {
    if slide.goes_on_by_itself() || slide_has_forward_trigger(course, slide) {
        return None;
    }
    let name = if slide.title.is_empty() {
        slide.id.as_str()
    } else {
        slide.title.as_str()
    };
    let settings = course.player_for(slide);
    if !settings.show_bar {
        return Some((
            "player/show_bar",
            format!(
                "Slide \u{201C}{name}\u{201D} has the player bar turned off and no Next, Jump, or Exit trigger to move forward."
            ),
        ));
    }
    // One of the author's own buttons can take the learner on.
    if course
        .player
        .buttons
        .iter()
        .any(|button| button.leads_on(&slide.id))
    {
        return None;
    }
    let menu_leads_on = menu_leads_on(course, slide);
    // Submit gives way to Next once the question is answered.
    let next_comes = course.bar_submits(slide) && course.player.show_nav;
    if !settings.show_nav && !menu_leads_on && !next_comes {
        return Some((
            "player/show_nav",
            format!(
                "Slide \u{201C}{name}\u{201D} does not show Previous and Next, and no trigger on it moves forward."
            ),
        ));
    }
    (!menu_leads_on && next_is_replaced(course, slide)).then(|| {
        (
            "triggers",
            format!(
                "Slide \u{201C}{name}\u{201D} replaces what the player's Next button does, and no trigger on it moves forward."
            ),
        )
    })
}

/// Whether the learner can open any other slide from the menu on `slide`. A menu tree
/// must show an entry for another slide that is open to all and not hidden from
/// navigation.
pub(crate) fn menu_leads_on(course: &Course, slide: &Slide) -> bool {
    let settings = course.player_for(slide);
    if !settings.menu_available() {
        return false;
    }
    let Some(menu) = course.menu_tree() else {
        return settings.navigation == NavMode::Free;
    };
    let hidden = course.slides_hidden_from_navigation();
    menu.visible().any(|entry| {
        entry
            .slide
            .as_deref()
            .is_some_and(|id| id != slide.id && !hidden.contains(id))
            && entry.access_in(&settings) == NavMode::Free
    })
}

/// Whether a trigger that always runs takes the place of Next.
fn next_is_replaced(course: &Course, slide: &Slide) -> bool {
    slide
        .triggers
        .iter()
        .chain(course.kept_master_triggers(slide))
        .any(|t| {
            !t.disabled
                && t.condition.is_none()
                && t.when
                    == Event::PlayerButtonPressed {
                        button: PlayerButton::Next,
                        replace: true,
                    }
        })
}
