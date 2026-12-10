// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The motion level of the window: normal, reduced or none, the system's Reduce Motion, and the `--speed` factor in one global.
//! Mac twin: `Motion/Motion.swift` (`KitMotionResolver`). Reduced never removes a change: every spring becomes a 0.18 s crossfade,
//! nothing slides or scales. Windows and Linux read their own setting (P15).

use castle_tokens::{MotionLevel, Timing};
use gpui::{App, Global};
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether continuous motion (the working mark's breath) may run right now; kept beside the global so a plain function can read it.
static CONTINUOUS_MOTION: AtomicBool = AtomicBool::new(true);

/// True while the window's motion level allows continuous motion (normal only).
pub fn continuous_motion_allowed() -> bool {
    CONTINUOUS_MOTION.load(Ordering::Relaxed)
}

/// The resolved motion of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// The level the app or the gallery chose.
    pub level: MotionLevel,
    /// The system's Reduce Motion (can only lower the level).
    pub system_reduce_motion: bool,
    /// 1, 0.5 or 0.25 (any value above 0 and up to 4).
    pub speed: f32,
}

impl Global for Motion {}

impl Default for Motion {
    fn default() -> Self {
        Self {
            level: MotionLevel::Normal,
            system_reduce_motion: false,
            speed: 1.0,
        }
    }
}

impl Motion {
    /// Makes this the window's motion: sets the global, and stops or starts continuous motion.
    pub fn install(self, cx: &mut App) {
        CONTINUOUS_MOTION.store(self.runs_continuous_motion(), Ordering::Relaxed);
        cx.set_global(self);
    }

    /// The level that applies here.
    pub fn effective(&self) -> MotionLevel {
        self.level.effective(self.system_reduce_motion)
    }

    /// Start up: `CASTLE_MOTION=normal|reduced|none` forces the level, `CASTLE_REDUCE_MOTION=1|0` the system flag, else the system is read.
    pub fn system(speed: f32) -> Self {
        let level = std::env::var("CASTLE_MOTION")
            .ok()
            .and_then(|v| MotionLevel::parse(&v))
            .unwrap_or(MotionLevel::Normal);
        Self {
            level,
            system_reduce_motion: system_reduce_motion(),
            speed,
        }
    }

    /// How a number moves toward a new target here.
    pub fn mode(&self) -> MotionMode {
        match self.effective() {
            MotionLevel::Normal => MotionMode::Spring,
            MotionLevel::Reduced => MotionMode::Crossfade(Timing::REDUCED_CROSSFADE),
            MotionLevel::None => MotionMode::Snap,
        }
    }

    /// The duration of a plain fade here (`fadeDuration`).
    pub fn fade_duration(&self, normal: f32) -> f32 {
        self.effective().fade_duration(normal, self.speed)
    }

    /// A state-driven scale here (1 unless motion is normal).
    pub fn scale(&self, value: f32) -> f32 {
        self.effective().scale(value)
    }

    /// Whether continuous motion (the working mark's breath) runs.
    pub fn runs_continuous_motion(&self) -> bool {
        self.effective().runs_continuous_motion()
    }
}

/// How an [`crate::Animated`] number travels: on its spring, on an ease-in-out of a fixed time, or with no travel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MotionMode {
    Spring,
    /// An ease-in-out over this many seconds (`reducedCrossfade`).
    Crossfade(f32),
    Snap,
}

/// The motion of the window now; a default (normal, speed 1) when none is set yet.
pub fn motion(cx: &App) -> Motion {
    cx.try_global::<Motion>().copied().unwrap_or_default()
}

/// Whether the system asks for reduced motion (macOS Reduce Motion, Windows animations off, the portal's `reduced-motion` on Linux),
/// as the platform layer last reported it; `CASTLE_REDUCE_MOTION=1|0` forces it.
pub fn system_reduce_motion() -> bool {
    if let Ok(v) = std::env::var("CASTLE_REDUCE_MOTION") {
        return v == "1";
    }
    SYSTEM_REDUCE_MOTION.load(std::sync::atomic::Ordering::Relaxed)
}

static SYSTEM_REDUCE_MOTION: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static SYSTEM_HIGH_CONTRAST: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The platform layer (`desk_platform`) tells the kit what the system says; the kit itself reads no operating-system setting.
pub fn set_system_reduce_motion(on: bool) {
    SYSTEM_REDUCE_MOTION.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The platform layer reports Increase Contrast (macOS), high contrast (Windows) or the portal's `contrast` (Linux) here.
pub fn set_system_high_contrast(on: bool) {
    SYSTEM_HIGH_CONTRAST.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the system's high contrast is on (Increase Contrast on macOS, high contrast on Windows, the portal's `contrast` on
/// Linux): whatever the platform layer last reported.
pub fn system_high_contrast() -> bool {
    SYSTEM_HIGH_CONTRAST.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_follow_the_effective_level() {
        let m = Motion::default();
        assert_eq!(m.mode(), MotionMode::Spring);
        assert_eq!(
            Motion {
                system_reduce_motion: true,
                ..m
            }
            .mode(),
            MotionMode::Crossfade(0.18)
        );
        assert_eq!(
            Motion {
                level: MotionLevel::None,
                ..m
            }
            .mode(),
            MotionMode::Snap
        );
        assert_eq!(
            Motion {
                system_reduce_motion: true,
                level: MotionLevel::None,
                ..m
            }
            .mode(),
            MotionMode::Snap
        );
    }

    #[test]
    fn reduced_holds_scale_and_stops_continuous_motion() {
        let m = Motion {
            level: MotionLevel::Reduced,
            ..Motion::default()
        };
        assert_eq!(m.scale(0.96), 1.0);
        assert!(!m.runs_continuous_motion());
        assert!(Motion::default().runs_continuous_motion());
        assert!((m.fade_duration(0.12) - 0.18).abs() < 1e-6);
    }
}
