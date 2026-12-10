// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! A spring that moves one number toward a target and keeps its speed when the target changes mid-flight.
//! Plain maths, no GPUI. The Mac springs are given as a perceived duration and a bounce (`KitSpring`); here they become a
//! stiffness and a damping the way SwiftUI turns them: `stiffness = (2π / duration)²`, `damping = 4π (1 - bounce) / duration`
//! (mass 1). Bounce 0 is critically damped (no overshoot).

use crate::reduce_motion::MotionMode;
use castle_tokens::Spring;
use gpui::SpringConfig;

/// One animated number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Animated {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    stiffness: f32,
    damping: f32,
    mode: MotionMode,
    /// Crossfade only: where the ease started and how far along it is (seconds).
    ease_from: f32,
    ease_t: f32,
}

/// The largest step the maths takes at once; a long frame is cut into several of these so a slow frame never overshoots.
const MAX_STEP: f32 = 1.0 / 240.0;

impl Animated {
    /// At rest at `value`, moving with `spring` from now on.
    pub fn new(value: f32, spring: Spring) -> Self {
        let (stiffness, damping) = coefficients(spring.duration(), spring.bounce());
        Self {
            value,
            velocity: 0.0,
            target: value,
            stiffness,
            damping,
            mode: MotionMode::Spring,
            ease_from: value,
            ease_t: 0.0,
        }
    }

    /// Changes the spring (the value and its speed stay).
    pub fn set_spring(&mut self, spring: Spring) {
        (self.stiffness, self.damping) = coefficients(spring.duration(), spring.bounce());
    }

    /// How the number travels from now on: on its spring (normal), an ease-in-out crossfade (reduced), or by jumping (none).
    /// A change of mode mid-flight keeps the value.
    pub fn set_mode(&mut self, mode: MotionMode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.ease_from = self.value;
        self.ease_t = 0.0;
        if mode == MotionMode::Snap {
            self.snap(self.target);
        }
    }

    /// Moves the target. The speed stays, so a retarget mid-flight turns smoothly instead of restarting.
    pub fn retarget(&mut self, target: f32) {
        self.target = target;
        self.ease_from = self.value;
        self.ease_t = 0.0;
        if self.mode == MotionMode::Snap {
            self.snap(target);
        }
    }

    /// Jumps to `value` with no motion.
    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    /// Whether it has arrived and stopped (inside a hundredth of a point and a tenth of a point per second).
    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < 0.01 && self.velocity.abs() < 0.1
    }

    /// Advances by `dt` seconds. Settled springs land exactly on the target.
    pub fn step(&mut self, dt: f32) {
        match self.mode {
            MotionMode::Snap => {
                self.snap(self.target);
                return;
            }
            MotionMode::Crossfade(seconds) => {
                if self.is_settled() {
                    self.snap(self.target);
                    return;
                }
                self.ease_t += dt.clamp(0.0, 0.25);
                let x = (self.ease_t / seconds.max(0.01)).clamp(0.0, 1.0);
                let eased = x * x * (3.0 - 2.0 * x);
                self.value = self.ease_from + (self.target - self.ease_from) * eased;
                self.velocity = 0.0;
                if x >= 1.0 {
                    self.snap(self.target);
                }
                return;
            }
            MotionMode::Spring => {}
        }
        let mut left = dt.clamp(0.0, 0.25);
        while left > 0.0 {
            let h = left.min(MAX_STEP);
            // Semi-implicit Euler: stable for these stiffnesses at 1/240 s.
            let accel = self.stiffness * (self.target - self.value) - self.damping * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
            left -= h;
        }
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
        }
    }
}

/// The same spring as a GPUI `SpringConfig`, for the elements that GPUI animates itself by id (`with_spring`: the disclosure
/// chevron, rows that fade in). `speed` is the `--speed` slow-down (0.25 makes it four times slower). It uses the very same
/// stiffness and damping as [`Animated`], so both move alike.
pub fn spring_config(spring: Spring, speed: f32) -> SpringConfig {
    let (stiffness, damping) = coefficients(spring.scaled_duration(speed), spring.bounce());
    SpringConfig::new(stiffness, damping, 1.0)
}

fn coefficients(duration: f32, bounce: f32) -> (f32, f32) {
    let w = std::f32::consts::TAU / duration.max(0.01);
    (w * w, 2.0 * w * (1.0 - bounce))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(a: &mut Animated, seconds: f32) {
        let frames = (seconds * 60.0) as usize;
        for _ in 0..frames {
            a.step(1.0 / 60.0);
        }
    }

    #[test]
    fn critically_damped_spring_arrives_without_overshoot() {
        let mut a = Animated::new(0.0, Spring::Settle);
        a.retarget(100.0);
        let mut max = 0.0f32;
        for _ in 0..120 {
            a.step(1.0 / 60.0);
            max = max.max(a.value);
        }
        assert!(max <= 100.0 + 1e-3, "no overshoot, got {max}");
        assert!(a.is_settled());
        assert_eq!(a.value, 100.0);
    }

    #[test]
    fn reduced_crossfades_in_a_fixed_time_and_none_jumps() {
        let mut a = Animated::new(0.0, Spring::Lively);
        a.set_mode(MotionMode::Crossfade(0.18));
        a.retarget(100.0);
        let mut max = 0.0f32;
        for _ in 0..6 {
            a.step(1.0 / 60.0);
            max = max.max(a.value);
        }
        assert!(max <= 100.0, "an ease never overshoots, even for lively");
        assert!(
            a.value > 40.0 && a.value < 100.0,
            "0.1 s in, still on the way: {}",
            a.value
        );
        for _ in 0..6 {
            a.step(1.0 / 60.0);
        }
        assert_eq!(a.value, 100.0, "arrived after 0.18 s");
        a.set_mode(MotionMode::Snap);
        a.retarget(5.0);
        assert_eq!(a.value, 5.0);
    }

    #[test]
    fn lively_does_not_overshoot() {
        let mut a = Animated::new(0.0, Spring::Lively);
        a.retarget(100.0);
        let mut max = 0.0f32;
        for _ in 0..120 {
            a.step(1.0 / 60.0);
            max = max.max(a.value);
        }
        assert!(max <= 100.01, "Castle springs do not overshoot, got {max}");
        assert!(a.is_settled());
    }

    #[test]
    fn retarget_keeps_speed() {
        let mut a = Animated::new(0.0, Spring::Lively);
        a.retarget(100.0);
        run(&mut a, 0.08);
        let v = a.velocity;
        assert!(v > 100.0);
        a.retarget(200.0);
        assert_eq!(a.velocity, v, "the speed carries over");
        a.step(1.0 / 60.0);
        assert!(
            a.velocity > v * 0.9,
            "still moving fast right after the retarget"
        );
    }

    #[test]
    fn same_result_for_any_frame_rate() {
        let (mut a, mut b) = (
            Animated::new(0.0, Spring::Lively),
            Animated::new(0.0, Spring::Lively),
        );
        a.retarget(50.0);
        b.retarget(50.0);
        for _ in 0..30 {
            a.step(1.0 / 60.0);
        }
        for _ in 0..60 {
            b.step(1.0 / 120.0);
        }
        assert!((a.value - b.value).abs() < 0.2);
    }

    #[test]
    fn a_zero_bounce_spring_is_critically_damped() {
        let (_, ratio) = spring_config(Spring::Snappy, 1.0).canonical();
        assert!((ratio - 1.0).abs() < 1e-4, "ratio {ratio}");
    }

    #[test]
    fn lively_is_critically_damped_and_slow_speed_slows_it() {
        let (_, ratio) = spring_config(Spring::Lively, 1.0).canonical();
        assert!((ratio - 1.0).abs() < 1e-4, "Castle has no bounce");
        let fast = spring_config(Spring::Smooth, 1.0).canonical().0;
        let slow = spring_config(Spring::Smooth, 0.25).canonical().0;
        assert!((fast / slow - 4.0).abs() < 1e-3);
    }
}
