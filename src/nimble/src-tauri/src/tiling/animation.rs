use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::Deserialize;

use super::tree::{Rect, WindowId};

pub const MAX_DURATION_MS: u32 = 500;
pub const DEFAULT_DURATION_MS: u32 = 180;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Easing {
    #[default]
    EaseOut,
    EaseInOut,
    Linear,
}

impl Easing {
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

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct AnimationConfig {
    pub retile: bool,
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
    pub fn length(&self) -> Duration {
        Duration::from_millis(u64::from(self.duration.min(MAX_DURATION_MS)))
    }

    pub fn enabled(&self) -> bool {
        self.retile && self.duration > 0
    }
}

fn lerp(from: i32, to: i32, progress: f64) -> i32 {
    (f64::from(from) + (f64::from(to) - f64::from(from)) * progress).round() as i32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tween {
    from: Rect,
    to: Rect,
    start: Instant,
    generation: u64,
    jump: bool,
    finishing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Write(Rect),
    Finish(Rect),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub id: WindowId,
    pub generation: u64,
    pub action: Action,
}

#[derive(Debug, Default)]
pub struct Animator {
    tweens: BTreeMap<WindowId, Tween>,
    generations: u64,
}

impl Animator {
    pub fn is_empty(&self) -> bool {
        self.tweens.is_empty()
    }

    pub fn is_gliding(&self, id: WindowId) -> bool {
        self.tweens.contains_key(&id)
    }

    pub fn target(&self, id: WindowId) -> Option<Rect> {
        self.tweens.get(&id).map(|tween| tween.to)
    }

    pub fn current(&self, id: WindowId, generation: u64) -> bool {
        self.tweens
            .get(&id)
            .is_some_and(|tween| tween.generation == generation)
    }

    pub fn stop(&mut self, id: WindowId) {
        self.tweens.remove(&id);
    }

    pub fn complete(&mut self, id: WindowId, generation: u64) -> bool {
        let current = self.current(id, generation);
        if current {
            self.tweens.remove(&id);
        }
        current
    }

    pub fn jump(&mut self, id: WindowId, generation: u64) {
        if let Some(tween) = self.tweens.get_mut(&id)
            && tween.generation == generation
        {
            tween.jump = true;
        }
    }

    pub fn frame_at(&self, id: WindowId, config: &AnimationConfig, now: Instant) -> Option<Rect> {
        self.tweens
            .get(&id)
            .map(|tween| Self::interpolate(tween, config, now).0)
    }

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
