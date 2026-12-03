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
}

/// What an animation tick asks to be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub id: WindowId,
    pub frame: Rect,
    /// The last frame of this window's animation: exactly its target.
    pub done: bool,
}

/// The windows in flight and where each is headed.
#[derive(Debug, Default)]
pub struct Animator {
    tweens: BTreeMap<WindowId, Tween>,
}

impl Animator {
    pub fn is_empty(&self) -> bool {
        self.tweens.is_empty()
    }

    /// Where a window is headed, when it is moving.
    pub fn target(&self, id: WindowId) -> Option<Rect> {
        self.tweens.get(&id).map(|tween| tween.to)
    }

    /// Stops animating a window, such as one the user took hold of.
    pub fn cancel(&mut self, id: WindowId) {
        self.tweens.remove(&id);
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
    pub fn retarget(
        &mut self,
        id: WindowId,
        current: Rect,
        to: Rect,
        config: &AnimationConfig,
        now: Instant,
    ) {
        let from = self.frame_at(id, config, now).unwrap_or(current);
        if from == to {
            self.tweens.remove(&id);
        } else {
            self.tweens.insert(
                id,
                Tween {
                    from,
                    to,
                    start: now,
                },
            );
        }
    }

    fn interpolate(tween: &Tween, config: &AnimationConfig, now: Instant) -> (Rect, bool) {
        let length = config.length();
        let elapsed = now.saturating_duration_since(tween.start);
        if length.is_zero() || elapsed >= length {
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

    /// The frames to write at `now`. Windows that arrive are dropped.
    pub fn tick(&mut self, config: &AnimationConfig, now: Instant) -> Vec<Frame> {
        let frames: Vec<Frame> = self
            .tweens
            .iter()
            .map(|(id, tween)| {
                let (frame, done) = Self::interpolate(tween, config, now);
                Frame {
                    id: *id,
                    frame,
                    done,
                }
            })
            .collect();
        for frame in frames.iter().filter(|frame| frame.done) {
            self.tweens.remove(&frame.id);
        }
        frames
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
    fn a_tween_glides_and_lands_on_the_target() {
        let config = config(Easing::Linear);
        let start = Instant::now();
        let mut animator = Animator::default();
        animator.retarget(
            1,
            rect(0, 0, 100, 100),
            rect(100, 50, 200, 100),
            &config,
            start,
        );
        assert_eq!(animator.target(1), Some(rect(100, 50, 200, 100)));
        let mid = animator.tick(&config, start + Duration::from_millis(50));
        assert_eq!(
            mid,
            vec![Frame {
                id: 1,
                frame: rect(50, 25, 150, 100),
                done: false
            }]
        );
        assert!(!animator.is_empty());
        let end = animator.tick(&config, start + Duration::from_millis(100));
        assert_eq!(
            end,
            vec![Frame {
                id: 1,
                frame: rect(100, 50, 200, 100),
                done: true
            }]
        );
        assert!(animator.is_empty());
        assert!(animator.tick(&config, start).is_empty());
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
        let later = start + Duration::from_millis(50);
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
        let end = animator.tick(&config, later + Duration::from_millis(100));
        assert_eq!(end[0].frame, rect(0, 100, 100, 100));
        assert!(end[0].done);
    }

    #[test]
    fn a_window_already_on_target_does_not_animate() {
        let config = config(Easing::EaseOut);
        let now = Instant::now();
        let mut animator = Animator::default();
        let frame = rect(1, 2, 3, 4);
        animator.retarget(1, frame, frame, &config, now);
        assert!(animator.is_empty());
        animator.retarget(1, rect(0, 0, 3, 4), frame, &config, now);
        animator.cancel(1);
        assert!(animator.is_empty());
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
        let frames = animator.tick(&config, now);
        assert_eq!(frames[0].frame, rect(5, 5, 9, 9));
        assert!(frames[0].done);
    }
}
