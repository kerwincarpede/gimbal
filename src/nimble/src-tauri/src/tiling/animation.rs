//! Optional retile animation: the settings, the easing curves and a
//! retargetable interpolation of window frames.
//!
//! Everything here is platform-neutral. The macOS desktop feeds it the
//! frames it wants and writes the frames it returns; the final frame of
//! every tween is exactly the target, so animation never changes the layout.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::Deserialize;

use super::tree::{Rect, WindowId};

/// The longest animation, in milliseconds.
pub const MAX_DURATION_MS: u32 = 500;
/// The default animation length, in milliseconds.
pub const DEFAULT_DURATION_MS: u32 = 180;

/// How a window's speed changes over an animation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Easing {
    /// Fast at first, settling gently.
    #[default]
    EaseOut,
    /// Gentle at both ends.
    EaseInOut,
    /// A constant speed.
    Linear,
}

impl Easing {
    /// Progress `t` (0 to 1) mapped through the curve; 0 gives 0 and 1 gives 1.
    pub fn apply(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseOut => 1.0 - (1.0 - t).powi(3),
            Self::EaseInOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
        }
    }
}

/// The `[animation]` table of tiling.toml.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct AnimationConfig {
    /// Whether retiling glides windows to their tiles. Off by default.
    pub retile: bool,
    /// Milliseconds, 0 to 500.
    #[schemars(range(min = 0, max = 500))]
    pub duration: u32,
    pub easing: Easing,
}

impl Default for AnimationConfig {
    fn default() -> Self {
        Self {
            retile: false,
            duration: DEFAULT_DURATION_MS,
            easing: Easing::EaseOut,
        }
    }
}

impl AnimationConfig {
    /// The animation length, kept within 0 to 500 ms.
    pub fn length(&self) -> Duration {
        Duration::from_millis(u64::from(self.duration.min(MAX_DURATION_MS)))
    }

    /// Whether retiling should glide at all.
    pub fn enabled(&self) -> bool {
        self.retile && self.duration > 0
    }
}

fn lerp(from: i32, to: i32, progress: f64) -> i32 {
    (f64::from(from) + (f64::from(to) - f64::from(from)) * progress).round() as i32
}

/// One window moving between two frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tween {
    from: Rect,
    to: Rect,
    start: Instant,
    /// Which retarget made this tween, so a write meant for an older one is
    /// never made once a newer one has replaced it.
    generation: u64,
    /// The app could not keep up: land on the target at the next step.
    jump: bool,
    /// The exact final placement has been handed out.
    finishing: bool,
}

/// What to write for one window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// An in-between frame, written lightly.
    Write(Rect),
    /// The exact placement an instant retile would make. The window stays
    /// gliding until [`Animator::complete`] reports it written.
    Finish(Rect),
}

/// One write the caller should make, if its tween is still current.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub id: WindowId,
    pub generation: u64,
    pub action: Action,
}

/// The windows in flight and where each is headed: every decision about a
/// glide, apart from the writes themselves.
#[derive(Debug, Default)]
pub struct Animator {
    tweens: BTreeMap<WindowId, Tween>,
    generations: u64,
}

impl Animator {
    pub fn is_empty(&self) -> bool {
        self.tweens.is_empty()
    }

    /// Whether a window is gliding: from its first frame until its exact
    /// final placement has been written. Such a window has not reached its
    /// tile, wherever a read finds it.
    pub fn is_gliding(&self, id: WindowId) -> bool {
        self.tweens.contains_key(&id)
    }

    /// Where a window is headed, when it is moving.
    pub fn target(&self, id: WindowId) -> Option<Rect> {
        self.tweens.get(&id).map(|tween| tween.to)
    }

    /// Whether `generation` is still the window's tween: the check every
    /// write makes, under the caller's guard, before it writes.
    pub fn current(&self, id: WindowId, generation: u64) -> bool {
        self.tweens
            .get(&id)
            .is_some_and(|tween| tween.generation == generation)
    }

    /// Ends the window's glide because something else placed it exactly.
    pub fn stop(&mut self, id: WindowId) {
        self.tweens.remove(&id);
    }

    /// Ends a glide that has written its exact final frame. Does nothing,
    /// and says so, when a newer tween has replaced it.
    pub fn complete(&mut self, id: WindowId, generation: u64) -> bool {
        let current = self.current(id, generation);
        if current {
            self.tweens.remove(&id);
        }
        current
    }

    /// An app too slow to follow lands on its tile at the next step.
    pub fn jump(&mut self, id: WindowId, generation: u64) {
        if let Some(tween) = self.tweens.get_mut(&id)
            && tween.generation == generation
        {
            tween.jump = true;
        }
    }

    /// Where a window is at `now`, when it is moving.
    pub fn frame_at(&self, id: WindowId, config: &AnimationConfig, now: Instant) -> Option<Rect> {
        self.tweens
            .get(&id)
            .map(|tween| Self::interpolate(tween, config, now).0)
    }

    /// Sends a window to `to` from where it is now: from its in-flight frame
    /// when it is moving, else from `current`. A new target restarts the
    /// clock, so a window never jumps when the layout changes mid-flight.
    /// Returns the new tween's generation, or `None` when the window is
    /// already there and needs no glide.
    pub fn retarget(
        &mut self,
        id: WindowId,
        current: Rect,
        to: Rect,
        config: &AnimationConfig,
        now: Instant,
    ) -> Option<u64> {
        let from = self.frame_at(id, config, now).unwrap_or(current);
        if from == to {
            self.tweens.remove(&id);
            return None;
        }
        self.generations += 1;
        let generation = self.generations;
        self.tweens.insert(
            id,
            Tween {
                from,
                to,
                start: now,
                generation,
                jump: false,
                finishing: false,
            },
        );
        Some(generation)
    }

    fn interpolate(tween: &Tween, config: &AnimationConfig, now: Instant) -> (Rect, bool) {
        let length = config.length();
        let elapsed = now.saturating_duration_since(tween.start);
        if tween.jump || length.is_zero() || elapsed >= length {
            return (tween.to, true);
        }
        let progress = config
            .easing
            .apply(elapsed.as_secs_f64() / length.as_secs_f64());
        let frame = Rect {
            x: lerp(tween.from.x, tween.to.x, progress),
            y: lerp(tween.from.y, tween.to.y, progress),
            width: lerp(tween.from.width, tween.to.width, progress),
            height: lerp(tween.from.height, tween.to.height, progress),
        };
        (frame, false)
    }

    /// The writes to make at `now`. When the user presses the mouse button
    /// (`pressed`), every glide finishes at once: each window gets its exact
    /// final frame, so none is ever left part way for a drag, a drop or a
    /// click to find.
    pub fn tick(&mut self, config: &AnimationConfig, now: Instant, pressed: bool) -> Vec<Step> {
        let mut steps = Vec::new();
        for (id, tween) in &mut self.tweens {
            if tween.finishing {
                continue;
            }
            let (frame, done) = Self::interpolate(tween, config, now);
            let done = done || pressed;
            tween.finishing = done;
            steps.push(Step {
                id: *id,
                generation: tween.generation,
                action: if done {
                    Action::Finish(tween.to)
                } else {
                    Action::Write(frame)
                },
            });
        }
        steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn config(easing: Easing) -> AnimationConfig {
        AnimationConfig {
            retile: true,
            duration: 100,
            easing,
        }
    }

    fn ms(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn every_curve_starts_at_zero_and_ends_at_one() {
        for easing in [Easing::EaseOut, Easing::EaseInOut, Easing::Linear] {
            assert_eq!(easing.apply(0.0), 0.0);
            assert_eq!(easing.apply(1.0), 1.0);
            assert_eq!(easing.apply(-3.0), 0.0);
            assert_eq!(easing.apply(7.0), 1.0);
        }
        assert_eq!(Easing::Linear.apply(0.25), 0.25);
        assert!(Easing::EaseOut.apply(0.5) > 0.5);
        assert!(Easing::EaseInOut.apply(0.25) < 0.25);
        assert!((Easing::EaseInOut.apply(0.5) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn config_defaults_and_bounds() {
        let config = AnimationConfig::default();
        assert!(!config.retile);
        assert!(!config.enabled());
        assert_eq!(config.duration, 180);
        assert_eq!(config.easing, Easing::EaseOut);
        let parsed: AnimationConfig = serde_json::from_value(serde_json::json!({
            "retile": true, "duration": 9000, "easing": "ease-in-out"
        }))
        .unwrap();
        assert!(parsed.enabled());
        assert_eq!(parsed.length(), Duration::from_millis(500));
        assert_eq!(parsed.easing, Easing::EaseInOut);
        let none: AnimationConfig =
            serde_json::from_value(serde_json::json!({"retile": true, "duration": 0})).unwrap();
        assert!(!none.enabled());
    }

    #[test]
    fn a_tween_glides_then_finishes_exactly_and_stays_gliding_until_complete() {
        let config = config(Easing::Linear);
        let start = Instant::now();
        let mut animator = Animator::default();
        let generation = animator
            .retarget(
                1,
                rect(0, 0, 100, 100),
                rect(100, 50, 200, 100),
                &config,
                start,
            )
            .unwrap();
        assert!(animator.is_gliding(1));
        assert_eq!(animator.target(1), Some(rect(100, 50, 200, 100)));
        let mid = animator.tick(&config, ms(start, 50), false);
        assert_eq!(
            mid,
            vec![Step {
                id: 1,
                generation,
                action: Action::Write(rect(50, 25, 150, 100)),
            }]
        );
        let end = animator.tick(&config, ms(start, 100), false);
        assert_eq!(
            end,
            vec![Step {
                id: 1,
                generation,
                action: Action::Finish(rect(100, 50, 200, 100)),
            }]
        );
        // Still gliding until the exact placement is written, and never
        // handed out twice.
        assert!(animator.is_gliding(1));
        assert!(animator.tick(&config, ms(start, 200), false).is_empty());
        assert!(animator.complete(1, generation));
        assert!(!animator.is_gliding(1));
        assert!(animator.is_empty());
    }

    #[test]
    fn retargeting_starts_from_the_frame_in_flight() {
        let config = config(Easing::Linear);
        let start = Instant::now();
        let mut animator = Animator::default();
        animator.retarget(
            1,
            rect(0, 0, 100, 100),
            rect(100, 0, 100, 100),
            &config,
            start,
        );
        let later = ms(start, 50);
        animator.retarget(
            1,
            rect(999, 999, 1, 1),
            rect(0, 100, 100, 100),
            &config,
            later,
        );
        // No jump: the new tween begins where the old one had got to.
        assert_eq!(
            animator.frame_at(1, &config, later),
            Some(rect(50, 0, 100, 100))
        );
        let end = animator.tick(&config, ms(later, 100), false);
        assert_eq!(end[0].action, Action::Finish(rect(0, 100, 100, 100)));
    }

    #[test]
    fn an_old_generation_never_writes_or_ends_a_newer_tween() {
        let config = config(Easing::Linear);
        let start = Instant::now();
        let mut animator = Animator::default();
        let old = animator
            .retarget(1, rect(0, 0, 10, 10), rect(100, 0, 10, 10), &config, start)
            .unwrap();
        let steps = animator.tick(&config, ms(start, 100), false);
        assert_eq!(steps[0].generation, old);
        // A retarget lands while the old final placement is being written.
        let new = animator
            .retarget(
                1,
                rect(100, 0, 10, 10),
                rect(0, 50, 10, 10),
                &config,
                ms(start, 110),
            )
            .unwrap();
        assert_ne!(old, new);
        assert!(!animator.current(1, old));
        assert!(!animator.complete(1, old));
        animator.jump(1, old);
        assert!(animator.is_gliding(1));
        assert_eq!(animator.target(1), Some(rect(0, 50, 10, 10)));
        let next = animator.tick(&config, ms(start, 120), false);
        assert!(matches!(next[0].action, Action::Write(_)));
        assert!(animator.current(1, new));
    }

    #[test]
    fn a_window_already_on_target_does_not_glide() {
        let config = config(Easing::EaseOut);
        let now = Instant::now();
        let mut animator = Animator::default();
        let frame = rect(1, 2, 3, 4);
        assert_eq!(animator.retarget(1, frame, frame, &config, now), None);
        assert!(animator.is_empty());
        animator.retarget(1, rect(0, 0, 3, 4), frame, &config, now);
        // An exact placement elsewhere ends it.
        animator.stop(1);
        assert!(!animator.is_gliding(1));
        assert_eq!(animator.target(1), None);
    }

    #[test]
    fn a_zero_length_lands_at_once() {
        let config = AnimationConfig {
            retile: true,
            duration: 0,
            easing: Easing::Linear,
        };
        let now = Instant::now();
        let mut animator = Animator::default();
        animator.retarget(1, rect(0, 0, 1, 1), rect(5, 5, 9, 9), &config, now);
        let steps = animator.tick(&config, now, false);
        assert_eq!(steps[0].action, Action::Finish(rect(5, 5, 9, 9)));
    }

    #[test]
    fn a_slow_window_jumps_to_its_exact_frame_next() {
        let config = config(Easing::Linear);
        let start = Instant::now();
        let mut animator = Animator::default();
        let generation = animator
            .retarget(1, rect(0, 0, 10, 10), rect(90, 0, 10, 10), &config, start)
            .unwrap();
        animator.jump(1, generation);
        let steps = animator.tick(&config, ms(start, 10), false);
        assert_eq!(steps[0].action, Action::Finish(rect(90, 0, 10, 10)));
    }

    #[test]
    fn a_press_finishes_every_glide_on_its_exact_frame() {
        let config = config(Easing::Linear);
        let start = Instant::now();
        let mut animator = Animator::default();
        let one = animator
            .retarget(1, rect(0, 0, 10, 10), rect(90, 0, 10, 10), &config, start)
            .unwrap();
        let two = animator
            .retarget(2, rect(0, 0, 10, 10), rect(0, 90, 20, 10), &config, start)
            .unwrap();
        let steps = animator.tick(&config, ms(start, 20), true);
        assert_eq!(
            steps,
            vec![
                Step {
                    id: 1,
                    generation: one,
                    action: Action::Finish(rect(90, 0, 10, 10))
                },
                Step {
                    id: 2,
                    generation: two,
                    action: Action::Finish(rect(0, 90, 20, 10))
                },
            ]
        );
        // Each finishes once, and stays gliding until written.
        assert!(animator.tick(&config, ms(start, 30), true).is_empty());
        assert!(animator.is_gliding(1));
        assert!(animator.complete(1, one));
        assert!(animator.complete(2, two));
        assert!(animator.is_empty());
    }

    #[test]
    fn a_window_with_no_press_keeps_gliding() {
        let config = config(Easing::Linear);
        let start = Instant::now();
        let mut animator = Animator::default();
        let generation = animator
            .retarget(1, rect(0, 0, 10, 10), rect(100, 0, 10, 10), &config, start)
            .unwrap();
        for step in 1..=9 {
            let steps = animator.tick(&config, ms(start, step * 10), false);
            assert_eq!(steps.len(), 1);
            assert!(matches!(steps[0].action, Action::Write(_)));
            assert!(animator.current(1, generation));
        }
        assert!(animator.is_gliding(1));
    }
}
