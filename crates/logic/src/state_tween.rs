//! Smooth state changes (M87 S3): the blend between an object's looks when its state changes.
//!
//! An object whose `state_transition_ms` is above 0 does not jump to the look of its new state,
//! hover or press. It eases there. The blend lives here, as pure maths on a caller-supplied
//! clock, so every host (the web player, the desktop player, the editor's preview) blends alike
//! and tests can drive it with simulated time. The renderer owns one [`StateTweens`] per view and
//! feeds it the look it has resolved for each object every frame; this type decides what to
//! draw.

use std::collections::HashMap;

/// The look of an object that a state change blends: its frame, size factor, turn, opacity and
/// solid fill. Everything else switches at once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StateLook {
    /// Resolved frame in slide coordinates.
    pub frame: coursecraft_course::Rect,
    /// Size factor about the object's centre (1 = unchanged).
    pub scale: f32,
    /// Clockwise degrees, `0..360`.
    pub rotation: f32,
    /// Opacity in `0..=1`.
    pub opacity: f32,
    /// Solid fill as straight-alpha RGBA, or `None` when the object has none (a picture, a
    /// gradient fill, text). A look without a fill on either side does not blend it.
    pub fill: Option<[u8; 4]>,
}

impl StateLook {
    /// The look `t` of the way from `self` to `to` (`t` in `0..=1`, already eased).
    ///
    /// Rotation takes the shortest way round, so 350 degrees to 10 turns 20 degrees. A fill
    /// blends only when both looks have one; otherwise it is `to`'s.
    #[must_use]
    pub fn lerp(&self, to: &Self, t: f32) -> Self {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let t64 = f64::from(t);
        let mix_coord = |a: f32, b: f32, fallback: f32| -> f32 {
            let a = if a.is_finite() {
                f64::from(a)
            } else if b.is_finite() {
                return b;
            } else {
                return fallback;
            };
            let b_f32 = b;
            let b = if b_f32.is_finite() {
                f64::from(b_f32)
            } else {
                return fallback;
            };
            let v = (a + (b - a) * t64) as f32;
            if v.is_finite() { v } else { b_f32 }
        };
        let min_size = coursecraft_course::MIN_STATE_FRAME_SIZE;
        let delta = (to.rotation - self.rotation + 540.0).rem_euclid(360.0) - 180.0;
        let fill = match (self.fill, to.fill) {
            (Some(a), Some(b)) => {
                let mut out = [0u8; 4];
                for (slot, (x, y)) in out.iter_mut().zip(a.into_iter().zip(b)) {
                    *slot = mix(f32::from(x), f32::from(y)).round().clamp(0.0, 255.0) as u8;
                }
                Some(out)
            }
            _ => to.fill,
        };
        Self {
            frame: coursecraft_course::Rect {
                x: mix_coord(self.frame.x, to.frame.x, 0.0),
                y: mix_coord(self.frame.y, to.frame.y, 0.0),
                w: mix_coord(self.frame.w, to.frame.w, min_size).max(min_size),
                h: mix_coord(self.frame.h, to.frame.h, min_size).max(min_size),
            },
            scale: mix(self.scale, to.scale),
            rotation: (self.rotation + delta * t).rem_euclid(360.0),
            opacity: mix(self.opacity, to.opacity).clamp(0.0, 1.0),
            fill,
        }
    }
}

/// Ease-out cubic: fast at first, settling at the end. `t` outside `0..=1` is clamped.
#[must_use]
pub fn ease_out_cubic(t: f32) -> f32 {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
}

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    from: StateLook,
    to: StateLook,
    start_ms: f64,
    duration_ms: u32,
    /// Asked for since the last [`StateTweens::sweep`].
    seen: bool,
}

impl Entry {
    fn factor(&self, now_ms: f64) -> f32 {
        if self.duration_ms == 0 || !now_ms.is_finite() {
            return 1.0;
        }
        let elapsed = (now_ms - self.start_ms).max(0.0);
        let t = (elapsed / f64::from(self.duration_ms)).clamp(0.0, 1.0);
        ease_out_cubic(t as f32)
    }

    fn look(&self, now_ms: f64) -> StateLook {
        self.from.lerp(&self.to, self.factor(now_ms))
    }

    fn running(&self, now_ms: f64) -> bool {
        self.from != self.to
            && self.duration_ms > 0
            && now_ms.is_finite()
            && now_ms - self.start_ms < f64::from(self.duration_ms)
    }
}

/// The blend of every object that is changing look, keyed by object id.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct StateTweens {
    entries: HashMap<String, Entry>,
}

impl StateTweens {
    /// An empty set: nothing is blending.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Forget every blend, for example when the slide changes: the next look an object shows
    /// is its look at once, not a blend from the previous slide's.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Drop the blends of objects that were not asked for since the last sweep (an object that
    /// left the slide, or is hidden): when it shows again its look appears at once. Call once
    /// per frame after composing.
    pub fn sweep(&mut self) {
        self.entries
            .retain(|_, entry| std::mem::take(&mut entry.seen));
    }

    /// Keep only the blends of the objects in `live`.
    pub fn retain_objects(&mut self, mut live: impl FnMut(&str) -> bool) {
        self.entries.retain(|id, _| live(id));
    }

    /// The look to draw for `object` at `now_ms`, given the `target` look its state resolves to
    /// and its `duration_ms` (clamped by the caller; 0 draws `target` at once).
    ///
    /// The first time an object is seen it shows `target` with no blend. When `target` differs
    /// from the last one, a blend starts from the look being drawn right now (so an object
    /// interrupted half way, such as a hover that ends early, goes on from where it is and
    /// does not jump back to the old state), with `duration_ms` and the ease-out cubic curve.
    /// Triggers are unaffected: they fire when the state changes, not when the blend ends.
    pub fn blend(
        &mut self,
        object: &str,
        target: StateLook,
        duration_ms: u32,
        now_ms: f64,
    ) -> StateLook {
        if duration_ms == 0 {
            self.entries.remove(object);
            return target;
        }
        match self.entries.get_mut(object) {
            None => {
                self.entries.insert(
                    object.to_owned(),
                    Entry {
                        from: target,
                        to: target,
                        start_ms: now_ms,
                        duration_ms,
                        seen: true,
                    },
                );
                target
            }
            Some(entry) => {
                entry.seen = true;
                if entry.to != target {
                    let current = entry.look(now_ms);
                    *entry = Entry {
                        from: current,
                        to: target,
                        start_ms: now_ms,
                        duration_ms,
                        seen: true,
                    };
                }
                entry.look(now_ms)
            }
        }
    }

    /// The share of the way (`0..=1`, eased) `object`'s blend has gone at `now_ms`, or `None`
    /// when it is not blending.
    #[must_use]
    pub fn progress(&self, object: &str, now_ms: f64) -> Option<f32> {
        let entry = self.entries.get(object)?;
        entry.running(now_ms).then(|| entry.factor(now_ms))
    }

    /// Whether any object is still blending at `now_ms`; the host keeps repainting while true.
    #[must_use]
    pub fn is_active(&self, now_ms: f64) -> bool {
        self.entries.values().any(|entry| entry.running(now_ms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(scale: f32, rotation: f32, opacity: f32, fill: Option<[u8; 4]>) -> StateLook {
        StateLook {
            frame: coursecraft_course::Rect {
                x: 100.0,
                y: 200.0,
                w: 160.0,
                h: 48.0,
            },
            scale,
            rotation,
            opacity,
            fill,
        }
    }

    fn rest() -> StateLook {
        look(1.0, 0.0, 1.0, Some([0, 0, 0, 255]))
    }

    fn hover() -> StateLook {
        look(2.0, 90.0, 0.5, Some([200, 100, 0, 255]))
    }

    #[test]
    fn ease_out_cubic_runs_fast_then_settles() {
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert!((ease_out_cubic(0.5) - 0.875).abs() < 1e-6);
        assert_eq!(ease_out_cubic(-3.0), 0.0);
        assert_eq!(ease_out_cubic(9.0), 1.0);
        assert_eq!(ease_out_cubic(f32::NAN), 1.0);
    }

    #[test]
    fn first_sighting_and_zero_duration_do_not_blend() {
        let mut t = StateTweens::new();
        assert_eq!(t.blend("a", rest(), 200, 1000.0), rest());
        assert!(!t.is_active(1000.0));
        // Zero duration: a change shows at once.
        assert_eq!(t.blend("b", rest(), 0, 0.0), rest());
        assert_eq!(t.blend("b", hover(), 0, 10.0), hover());
        assert!(!t.is_active(10.0));
    }

    #[test]
    fn blend_factor_at_start_middle_and_end() {
        let mut t = StateTweens::new();
        t.blend("a", rest(), 200, 0.0);
        // The state changes at 1000 ms: the first frame still shows the old look.
        assert_eq!(t.blend("a", hover(), 200, 1000.0), rest());
        assert!(t.is_active(1000.0));
        assert_eq!(t.progress("a", 1000.0), Some(0.0));
        // Half way in time is 87.5 % of the way by the curve.
        let mid = t.blend("a", hover(), 200, 1100.0);
        assert!((mid.scale - 1.875).abs() < 1e-4);
        assert!((mid.opacity - 0.5625).abs() < 1e-4);
        assert!((mid.rotation - 78.75).abs() < 1e-3);
        assert_eq!(mid.fill, Some([175, 88, 0, 255]));
        assert!(t.is_active(1100.0));
        // At the end the look is the target and nothing is running.
        assert_eq!(t.blend("a", hover(), 200, 1200.0), hover());
        assert!(!t.is_active(1200.0));
        assert_eq!(t.progress("a", 1200.0), None);
        assert_eq!(t.blend("a", hover(), 200, 5000.0), hover());
    }

    #[test]
    fn an_interrupted_blend_goes_on_from_where_it_is() {
        let mut t = StateTweens::new();
        t.blend("a", rest(), 200, 0.0);
        t.blend("a", hover(), 200, 1000.0);
        let before = t.blend("a", hover(), 200, 1050.0);
        // The hover ends at 1050: the next look starts from `before`, with no jump.
        let after = t.blend("a", rest(), 200, 1050.0);
        assert_eq!(after, before);
        // And it then eases to rest, not through the old state.
        let later = t.blend("a", rest(), 200, 1250.0);
        assert_eq!(later, rest());
        let part = t.blend("a", hover(), 200, 1300.0);
        assert_eq!(part, rest());
        let mid = t.blend("a", hover(), 200, 1350.0);
        assert!(mid.scale > 1.0 && mid.scale < 2.0);
    }

    #[test]
    fn rotation_takes_the_shortest_way() {
        let a = look(1.0, 350.0, 1.0, None);
        let b = look(1.0, 10.0, 1.0, None);
        let mid = a.lerp(&b, 0.5);
        assert!((mid.rotation - 0.0).abs() < 1e-3 || (mid.rotation - 360.0).abs() < 1e-3);
        let quarter = a.lerp(&b, 0.25);
        assert!((quarter.rotation - 355.0).abs() < 1e-3);
        let back = b.lerp(&a, 0.25);
        assert!((back.rotation - 5.0).abs() < 1e-3);
        assert_eq!(a.lerp(&b, 1.0).rotation, 10.0);
        assert_eq!(a.lerp(&b, 0.0).rotation, 350.0);
    }

    #[test]
    fn a_fill_blends_only_when_both_looks_have_one() {
        let with = look(1.0, 0.0, 1.0, Some([0, 0, 0, 255]));
        let without = look(1.0, 0.0, 1.0, None);
        assert_eq!(with.lerp(&without, 0.5).fill, None);
        assert_eq!(
            without.lerp(&with, 0.5).fill,
            Some([0, 0, 0, 255]),
            "a fill that appears switches at once"
        );
    }

    #[test]
    fn sweep_drops_objects_not_asked_for_this_frame() {
        let mut t = StateTweens::new();
        t.blend("a", rest(), 200, 0.0);
        t.blend("b", rest(), 200, 0.0);
        t.sweep();
        // Only "a" is asked for in the next frame.
        t.blend("a", hover(), 200, 10.0);
        t.sweep();
        // "b" left and comes back with a different look: it shows at once.
        assert_eq!(t.blend("b", hover(), 200, 20.0), hover());
        assert!(t.progress("a", 20.0).is_some());
    }

    #[test]
    fn clear_and_retain_drop_blends_and_hostile_clocks_are_safe() {
        let mut t = StateTweens::new();
        t.blend("a", rest(), 200, 0.0);
        t.blend("a", hover(), 200, 10.0);
        t.blend("b", rest(), 200, 0.0);
        t.blend("b", hover(), 200, 10.0);
        t.retain_objects(|id| id == "a");
        assert_eq!(t.progress("b", 10.0), None);
        assert!(t.progress("a", 10.0).is_some());
        t.clear();
        assert!(!t.is_active(10.0));
        // After a clear the next look shows at once.
        assert_eq!(t.blend("a", hover(), 200, 20.0), hover());
        // A clock that runs backwards or is not a number never panics or jumps.
        t.blend("a", rest(), 200, 30.0);
        let _ = t.blend("a", hover(), 200, f64::NAN);
        let _ = t.blend("a", rest(), 200, -50.0);
        let _ = t.is_active(f64::INFINITY);
        let _ = t.progress("a", f64::NAN);
    }

    #[test]
    fn m93_t4_state_tween_blends_frame_and_interrupts_smoothly() {
        let mut t = StateTweens::new();
        let from = StateLook {
            frame: coursecraft_course::Rect {
                x: 100.0,
                y: 200.0,
                w: 160.0,
                h: 48.0,
            },
            scale: 1.0,
            rotation: 0.0,
            opacity: 1.0,
            fill: None,
        };
        let to = StateLook {
            frame: coursecraft_course::Rect {
                x: 300.0,
                y: 120.0,
                w: 320.0,
                h: 96.0,
            },
            scale: 1.0,
            rotation: 0.0,
            opacity: 1.0,
            fill: None,
        };
        assert_eq!(t.blend("obj", from, 200, 0.0), from);
        assert_eq!(t.blend("obj", to, 200, 1000.0), from);
        // At 1100 ms (50% time), ease_out_cubic(0.5) == 0.875.
        let mid = t.blend("obj", to, 200, 1100.0);
        assert!((mid.frame.x - 275.0).abs() < 1e-3);
        assert!((mid.frame.y - 130.0).abs() < 1e-3);
        assert!((mid.frame.w - 300.0).abs() < 1e-3);
        assert!((mid.frame.h - 90.0).abs() < 1e-3);
        // Interrupt mid-blend back to `from`: no jump, and eases cleanly to `from`.
        let interrupted = t.blend("obj", from, 200, 1100.0);
        assert_eq!(interrupted, mid);
        let done = t.blend("obj", from, 200, 1300.0);
        assert_eq!(done, from);
    }

    #[test]
    fn m93_t4_state_look_lerp_handles_hostile_frame_values() {
        let min_size = coursecraft_course::MIN_STATE_FRAME_SIZE;
        let hostile_nan = StateLook {
            frame: coursecraft_course::Rect {
                x: f32::NAN,
                y: f32::INFINITY,
                w: f32::NEG_INFINITY,
                h: f32::NAN,
            },
            scale: 1.0,
            rotation: 0.0,
            opacity: 1.0,
            fill: None,
        };
        let valid = rest();

        for t in [0.0_f32, 0.5, 1.0] {
            let from_nan = hostile_nan.lerp(&valid, t);
            assert!(from_nan.frame.x.is_finite());
            assert!(from_nan.frame.y.is_finite());
            assert!(from_nan.frame.w.is_finite() && from_nan.frame.w >= min_size);
            assert!(from_nan.frame.h.is_finite() && from_nan.frame.h >= min_size);

            let to_nan = valid.lerp(&hostile_nan, t);
            assert!(to_nan.frame.x.is_finite());
            assert!(to_nan.frame.y.is_finite());
            assert!(to_nan.frame.w.is_finite() && to_nan.frame.w >= min_size);
            assert!(to_nan.frame.h.is_finite() && to_nan.frame.h >= min_size);
        }

        // Extreme opposite finite values where f32 subtraction overflows to INFINITY.
        let low = StateLook {
            frame: coursecraft_course::Rect {
                x: -3.4e38,
                y: -3.4e38,
                w: 10.0,
                h: 10.0,
            },
            ..valid
        };
        let high = StateLook {
            frame: coursecraft_course::Rect {
                x: 3.4e38,
                y: 3.4e38,
                w: 3.4e38,
                h: 3.4e38,
            },
            ..valid
        };
        for t in [0.0_f32, 0.5, 1.0] {
            let out = low.lerp(&high, t);
            assert!(out.frame.x.is_finite(), "x not finite at t={t}");
            assert!(out.frame.y.is_finite(), "y not finite at t={t}");
            assert!(
                out.frame.w.is_finite() && out.frame.w >= min_size,
                "w invalid at t={t}: {}",
                out.frame.w
            );
            assert!(
                out.frame.h.is_finite() && out.frame.h >= min_size,
                "h invalid at t={t}: {}",
                out.frame.h
            );
        }
        assert_eq!(low.lerp(&high, 0.0).frame.x, -3.4e38);
        assert!(low.lerp(&high, 0.5).frame.x.abs() < 1e32);
        assert_eq!(low.lerp(&high, 1.0).frame.x, 3.4e38);
    }
}
