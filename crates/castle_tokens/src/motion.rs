//! Motion. SwiftUI's animation in the Swift app is `.easeOut(duration: 0.15)` for a toast (`Page.swift:81`), a 1.1 s loop for the
//! indeterminate meter and the turning status arc (`Components.swift:72`, `:411`), and the press look (`Components.swift:107`).
//! Everything else the system animates. The Rust kit needs a few more durations (menus, sheets, hover fades); those are Rust-side,
//! chosen short and without bounce to feel like the system's.

/// A named animation: a duration in seconds and a bounce (0 = none; Colima Desk has no bounce anywhere).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spring {
    /// Hover in and out, press: 0.15 (`Page.swift:81` `easeOut(0.15)`).
    Snappy,
    /// Panels, a disclosure chevron: Rust-side 0.2.
    Smooth,
    /// The chosen segment sliding: Rust-side 0.2 (Swift: system).
    Lively,
    /// Page changes and crossfades: Rust-side 0.25.
    Gentle,
    /// List reflow: Rust-side 0.18.
    Settle,
    /// How a floating thing leaves, opacity only: Rust-side 0.09.
    Exit,
    /// How a floating thing comes in (menu, popover, toast, sheet): Rust-side 0.12.
    FloatingIn,
}

impl Spring {
    pub const ALL: [Spring; 7] = [
        Spring::Snappy,
        Spring::Smooth,
        Spring::Lively,
        Spring::Gentle,
        Spring::Settle,
        Spring::Exit,
        Spring::FloatingIn,
    ];

    pub const fn duration(self) -> f32 {
        match self {
            Spring::Snappy => 0.15,
            Spring::Smooth => 0.20,
            Spring::Lively => 0.20,
            Spring::Gentle => 0.25,
            Spring::Settle => 0.18,
            Spring::Exit => 0.09,
            Spring::FloatingIn => Timing::FLOATING_IN,
        }
    }

    /// Colima Desk never bounces.
    pub const fn bounce(self) -> f32 {
        0.0
    }

    /// How long to wait before taking away what this spring has faded out (twice the spring).
    pub const fn hold_after(self) -> f32 {
        self.duration() * 2.0
    }

    pub const fn swift_name(self) -> &'static str {
        match self {
            Spring::Snappy => "easeOut(0.15)",
            Spring::Smooth => "(system)",
            Spring::Lively => "(system)",
            Spring::Gentle => "(system)",
            Spring::Settle => "(system)",
            Spring::Exit => "(system)",
            Spring::FloatingIn => "(system)",
        }
    }

    /// Duration scaled for slow review (`--speed 0.5` doubles every duration).
    pub fn scaled_duration(self, speed: f32) -> f32 {
        self.duration() / speed.max(0.01)
    }
}

/// How much the app moves. The system's Reduce Motion (`accessibilityReduceMotion`, `Components.swift:395`) only ever lowers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MotionLevel {
    Normal,
    /// Every animation becomes a short crossfade; nothing slides or scales; the turning arc stands still.
    Reduced,
    /// No animation at all.
    None,
}

impl MotionLevel {
    pub const ALL: [MotionLevel; 3] =
        [MotionLevel::Normal, MotionLevel::Reduced, MotionLevel::None];

    pub fn effective(self, system_reduce_motion: bool) -> MotionLevel {
        if system_reduce_motion {
            self.max(MotionLevel::Reduced)
        } else {
            self
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            MotionLevel::Normal => "normal",
            MotionLevel::Reduced => "reduced",
            MotionLevel::None => "none",
        }
    }

    pub fn parse(text: &str) -> Option<MotionLevel> {
        MotionLevel::ALL.into_iter().find(|l| l.name() == text)
    }

    /// A state-driven scale (a press): the value at normal motion, 1 when reduced or off.
    pub fn scale(self, value: f32) -> f32 {
        if self == MotionLevel::Normal {
            value
        } else {
            1.0
        }
    }

    pub fn fade_duration(self, normal: f32, speed: f32) -> f32 {
        let speed = speed.max(0.01);
        match self {
            MotionLevel::Normal => normal / speed,
            MotionLevel::Reduced => Timing::REDUCED_CROSSFADE / speed,
            MotionLevel::None => 0.0,
        }
    }

    /// Continuous motion (the turning arc, the sliding meter) runs only at normal.
    pub fn runs_continuous_motion(self) -> bool {
        self == MotionLevel::Normal
    }
}

/// Motion values that are not springs, in seconds unless noted.
pub struct Timing;

impl Timing {
    /// `easeOut(duration: 0.15)` (`Page.swift:81`).
    pub const EASE_OUT: f32 = 0.15;
    /// The loop of the indeterminate meter and the turning arc (`Components.swift:72`, `:411`).
    pub const LOOP: f32 = 1.1;
    pub const REDUCED_CROSSFADE: f32 = 0.18;
    /// Rust-side: the system's tooltip shows after about a second.
    pub const TOOLTIP_DELAY: f32 = 1.0;
    pub const TOOLTIP_FADE: f32 = 0.12;
    /// One slow breath of a working mark: Rust-side.
    pub const WORKING_PULSE: f32 = 2.8;
    pub const FLOATING_IN: f32 = 0.12;
    pub const BODY_FADE: f32 = 0.08;
    /// The scale an `appear` transition starts from: Rust-side.
    pub const APPEAR_SCALE: f32 = 0.96;
    pub const FLOATING_APPEAR_SCALE: f32 = 0.96;
    /// How long a toast stays: Rust-side (Swift: a caller sets it; copy confirmation is three seconds, `docs/design-system.md`).
    pub const TOAST: f32 = 3.0;
    pub const POINTER_REPEAT: f32 = 1.0 / 60.0;
    pub const FOLLOW_SHARE: f32 = 0.85;
}
