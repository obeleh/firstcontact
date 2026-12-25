//! Optional dynamic resolution (#168). With a target frame rate set in the
//! Graphics settings, the world image shrinks below the preset's resolution
//! while frames run over budget, down to a minimum scale, and grows back
//! once they run well under it. The HUD, menus and reticle are drawn on the
//! window itself and keep their full resolution.
//!
//! The scale moves in 5% steps, at most one every [`SETTLE`] seconds, and
//! between its two thresholds it holds still, so it does not hunt. A frame
//! rate held down by the CPU does not improve when the world gets smaller.
//! The controller judges every step down: if the frames did not get faster,
//! it restores the scale and does not try again for [`CPU_HOLD`] seconds.
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// Target frame rates the settings offer; `None` turns scaling off.
pub const TARGETS: [Option<u16>; 5] = [None, Some(60), Some(90), Some(120), Some(144)];
/// Minimum scales the settings offer, in percent of the preset's resolution.
pub const FLOORS: [u8; 4] = [50, 60, 70, 85];
/// One step of the scale.
const STEP: f32 = 0.05;
/// Seconds of frames to measure after a change before acting again.
pub const SETTLE: f32 = 0.75;
/// Seconds to leave the scale alone after a step down did not help.
pub const CPU_HOLD: f32 = 10.;
/// Frames above this share of the budget are over it.
const OVER: f32 = 1.08;
/// Frames below this share of the budget leave room to grow.
const UNDER: f32 = 0.85;
/// A step down must make frames at least this much faster to count.
const HELPED: f32 = 0.97;

/// The player's dynamic resolution settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Dynamic {
    /// The frame rate to hold, or `None` for a fixed resolution.
    pub fps: Option<u16>,
    /// The smallest scale, in percent of the preset's resolution.
    pub floor: u8,
}

impl Default for Dynamic {
    fn default() -> Self {
        Self {
            fps: None,
            floor: 70,
        }
    }
}

impl Dynamic {
    /// Kept within what the settings offer.
    pub fn validated(self) -> Self {
        Self {
            fps: self.fps.filter(|fps| TARGETS.contains(&Some(*fps))),
            floor: if FLOORS.contains(&self.floor) {
                self.floor
            } else {
                Self::default().floor
            },
        }
    }

    pub fn next_target(&mut self) {
        let at = TARGETS.iter().position(|t| *t == self.fps).unwrap_or(0);
        self.fps = TARGETS[(at + 1) % TARGETS.len()];
    }

    pub fn next_floor(&mut self) {
        let at = FLOORS.iter().position(|f| *f == self.floor).unwrap_or(0);
        self.floor = FLOORS[(at + 1) % FLOORS.len()];
    }

    pub fn target_label(self) -> String {
        self.fps.map_or("Off".into(), |fps| format!("{fps} FPS"))
    }

    pub fn floor_label(self) -> String {
        format!("{}%", self.floor)
    }

    /// `off` or the frame rate, as `settings.cfg` writes it.
    pub fn target_token(self) -> String {
        self.fps.map_or("off".into(), |fps| fps.to_string())
    }

    pub fn parse_target(token: &str) -> Option<Option<u16>> {
        if token.eq_ignore_ascii_case("off") {
            return Some(None);
        }
        let fps = token.parse().ok()?;
        TARGETS.contains(&Some(fps)).then_some(Some(fps))
    }
}

/// The world's current scale and what the controller has measured.
#[derive(Resource, Debug)]
pub struct DynamicRes {
    /// Linear scale of the preset's world resolution, from the floor to 1.
    pub scale: f32,
    /// Mean frame time since the last change, and the frames it covers.
    measured: (f32, u32),
    /// Seconds measured since the last change.
    since: f32,
    /// The mean frame time and scale before an unjudged step down.
    probe: Option<(f32, f32)>,
    /// Seconds left before another step down may be tried.
    hold: f32,
}

impl Default for DynamicRes {
    fn default() -> Self {
        Self {
            scale: 1.,
            measured: (0., 0),
            since: 0.,
            probe: None,
            hold: 0.,
        }
    }
}

impl DynamicRes {
    /// Whether the last step down was judged useless and scaling waits.
    pub fn cpu_bound(&self) -> bool {
        self.hold > 0.
    }

    fn change(&mut self, scale: f32) {
        self.scale = (scale / STEP).round() * STEP;
        self.measured = (0., 0);
        self.since = 0.;
    }

    /// Takes one frame's time in seconds and returns the scale to draw at.
    pub fn step(&mut self, setting: Dynamic, frame: f32) -> f32 {
        self.step_worked(setting, frame, frame)
    }

    /// As [`Self::step`], for a frame of which only `work` seconds were
    /// spent working: the rest waited for the frame cap (#615). The clock
    /// runs on the whole frame and the budget is judged on the work.
    pub fn step_worked(&mut self, setting: Dynamic, frame: f32, work: f32) -> f32 {
        let work = work.clamp(0., frame);
        let Some(fps) = setting.fps.filter(|_| frame.is_finite() && frame > 0.) else {
            if setting.fps.is_none() {
                *self = default();
            }
            return self.scale;
        };
        let floor = f32::from(setting.floor) / 100.;
        if self.scale < floor - 1e-4 || self.scale > 1. {
            self.change(self.scale.clamp(floor, 1.));
        }
        self.hold = (self.hold - frame).max(0.);
        let (sum, count) = self.measured;
        self.measured = (sum + work, count + 1);
        self.since += frame;
        if self.since < SETTLE {
            return self.scale;
        }
        let mean = self.measured.0 / self.measured.1 as f32;
        let budget = 1. / f32::from(fps);
        // The probe is taken either way: a step down is judged once.
        if let Some((before, scale)) = self.probe.take()
            && mean > before * HELPED
        {
            // Smaller frames were not faster: the GPU is not the limit.
            self.hold = CPU_HOLD;
            self.change(scale);
            return self.scale;
        }
        if mean > budget * OVER && self.scale > floor + 1e-4 && !self.cpu_bound() {
            self.probe = Some((mean, self.scale));
            self.change((self.scale - STEP).max(floor));
        } else if mean < budget * UNDER && self.scale < 1. {
            self.change((self.scale + STEP).min(1.));
        } else {
            self.measured = (0., 0);
            self.since = 0.;
        }
        self.scale
    }
}

/// Feeds each frame's time to the controller. The time the frame cap
/// (#615) spent waiting is not work, so it is left out.
pub(super) fn update(
    time: Res<Time<Real>>,
    settings: Res<super::settings::Settings>,
    cap: Res<super::frame_cap::FrameCap>,
    mut dynamic: ResMut<DynamicRes>,
) {
    let frame = time.delta_secs();
    dynamic.step_worked(settings.dynamic(), frame, frame - cap.waited.as_secs_f32());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `seconds` of frames whose time `cost` gives for each scale.
    fn run(res: &mut DynamicRes, setting: Dynamic, seconds: f32, cost: impl Fn(f32) -> f32) {
        let mut clock = 0.;
        while clock < seconds {
            let frame = cost(res.scale);
            res.step(setting, frame);
            clock += frame;
        }
    }

    const AT_60: Dynamic = Dynamic {
        fps: Some(60),
        floor: 50,
    };

    /// A GPU-bound frame: its time follows the pixels drawn.
    fn gpu(full: f32) -> impl Fn(f32) -> f32 {
        move |scale| 0.002 + full * scale * scale
    }

    #[test]
    fn a_gpu_bound_world_shrinks_to_the_budget_and_then_holds_still() {
        let mut res = DynamicRes::default();
        // 28 ms at full size: 60 FPS needs 0.75 of each side.
        run(&mut res, AT_60, 20., gpu(0.026));
        let settled = res.scale;
        let budget = 1. / 60.;
        assert!(gpu(0.026)(settled) <= budget * OVER, "scale {settled}");
        assert!((0.5..1.).contains(&settled), "{settled}");
        assert!(!res.cpu_bound());
        // No hunting: a further minute changes nothing.
        let mut seen = vec![];
        let mut clock = 0.;
        while clock < 60. {
            let frame = gpu(0.026)(res.scale);
            seen.push(res.step(AT_60, frame));
            clock += frame;
        }
        assert!(seen.iter().all(|s| *s == settled), "it moved off {settled}");

        // When the load lifts it grows back to full size.
        run(&mut res, AT_60, 20., gpu(0.008));
        assert_eq!(res.scale, 1.);
    }

    #[test]
    fn frames_waiting_for_a_lower_frame_cap_keep_the_full_resolution() {
        // A 60 FPS cap (#615) under a 120 FPS target: 5 ms of work, the rest
        // of each 16.7 ms frame waiting for its slot.
        let setting = Dynamic {
            fps: Some(120),
            floor: 50,
        };
        let mut res = DynamicRes::default();
        let mut clock = 0.;
        while clock < 20. {
            res.step_worked(setting, 1. / 60., 0.005);
            clock += 1. / 60.;
        }
        assert_eq!(res.scale, 1., "the wait is not load");
        assert!(!res.cpu_bound(), "it never tried a smaller world");
        // Measured as whole frames, the same pace reads as over budget: the
        // controller shrinks the world, sees no gain and calls it CPU-bound.
        run(&mut res, setting, 2., |_| 1. / 60.);
        assert!(res.cpu_bound());
    }

    #[test]
    fn it_never_goes_below_the_floor_and_off_restores_full_size() {
        let mut res = DynamicRes::default();
        let setting = Dynamic {
            fps: Some(144),
            floor: 70,
        };
        run(&mut res, setting, 30., gpu(0.05));
        assert!((res.scale - 0.7).abs() < 1e-4, "{}", res.scale);
        // Every scale is a whole number of steps.
        assert!(((res.scale / STEP) - (res.scale / STEP).round()).abs() < 1e-4);
        res.step(Dynamic::default(), 0.05);
        assert_eq!(res.scale, 1., "turning it off draws at full size");
    }

    #[test]
    fn a_cpu_bound_frame_rate_keeps_the_full_resolution() {
        let mut res = DynamicRes::default();
        // 30 ms whatever the size: shrinking cannot help.
        run(&mut res, AT_60, 3., |_| 0.03);
        assert!(res.cpu_bound(), "the useless step down was noticed");
        assert_eq!(res.scale, 1., "and undone");
        // It waits before trying again rather than hunting.
        let mut lowest = 1f32;
        let mut clock = 0.;
        while clock < CPU_HOLD - 2. * SETTLE {
            lowest = lowest.min(res.step(AT_60, 0.03));
            clock += 0.03;
        }
        assert_eq!(lowest, 1.);
        // Over a long CPU-bound stretch it spends nearly all its time at
        // full size, with one brief probe per hold.
        let mut full = 0.;
        let mut clock = 0.;
        while clock < 120. {
            if res.step(AT_60, 0.03) == 1. {
                full += 0.03;
            }
            clock += 0.03;
        }
        assert!(full / clock > 0.9, "{}", full / clock);
    }

    #[test]
    fn settings_cycle_and_reject_values_they_do_not_offer() {
        let mut d = Dynamic::default();
        assert_eq!(
            (d.target_label(), d.floor_label()),
            ("Off".into(), "70%".into())
        );
        d.next_target();
        assert_eq!(d.fps, Some(60));
        for _ in 0..4 {
            d.next_target();
        }
        assert_eq!(d.fps, None, "the cycle wraps to off");
        d.next_floor();
        assert_eq!(d.floor, 85);
        d.next_floor();
        assert_eq!(d.floor, 50);
        assert_eq!(Dynamic::parse_target("OFF"), Some(None));
        assert_eq!(Dynamic::parse_target("120"), Some(Some(120)));
        assert_eq!(Dynamic::parse_target("75"), None);
        let odd = Dynamic {
            fps: Some(75),
            floor: 3,
        };
        assert_eq!(odd.validated(), Dynamic::default());
        let json: Dynamic = serde_json::from_str(r#"{"fps":90}"#).unwrap();
        assert_eq!(
            json,
            Dynamic {
                fps: Some(90),
                floor: 70
            }
        );
    }
}
