//! Shared measurements and motion parameters. Simulation and rewind use
//! the build's fixed fit, never an editable client file.
use crate::reference::{self, Body};
use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub schema: u32,
    pub sources: Vec<String>,
    pub body: Body,
    pub head: Head,
    pub kit: Kit,
    pub gait: Gait,
    pub turn: Turn,
    pub idle: Idle,
    pub movement: Movement,
    pub face_driver: FaceDriver,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Head {
    pub scene: usize,
    pub face: String,
    pub mouth: String,
    pub eyes: [String; 2],
    pub shapes: ShapeSet,
    pub double_sided: bool,
    pub neck_linear: [f32; 3],
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ShapeSet {
    Arkit52,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kit {
    pub vest_scene: usize,
    pub carrier: String,
    pub ripstop_srgb: [f32; 3],
    pub knit_collar: bool,
    pub radio_whip: bool,
    pub strap: bool,
    pub ghillie: Ghillie,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ghillie {
    pub hood: bool,
    pub cape: bool,
    pub legs: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Gait {
    pub pelvis_roll_rad: f32,
    pub shift_m: f32,
    pub mid_stance_m: f32,
    pub shoulder_turn_rad: f32,
    pub forward_vault_m: f32,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Turn {
    pub step_s: f32,
    pub lift_m: f32,
    pub trigger_rad: f32,
    pub anticipate_s: f32,
    pub reach_rad: f32,
    pub outside_arc: f32,
    pub inside_arc: f32,
    pub pelvis_lag: f32,
    pub shift_m: f32,
}

/// A base and a span, not two endpoints. Keep the original f32 arithmetic.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Range(pub f32, pub f32);

impl Range {
    pub fn sample(self, u: f32) -> f32 {
        self.0 + self.1 * u
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Idle {
    pub load: Range,
    pub sink_m: f32,
    pub yaw_rad: f32,
    pub shift_period_s: Range,
    pub shift_depth_m: Range,
    pub breath_hz: Range,
    pub sink_bias_m: f32,
    pub scan_rate: f32,
    /// Total low-ready depression at rest, before lean and breathing.
    pub muzzle_rad: Range,
}

/// Presentation only. Never change root speed, gait phase or the rewind fit.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Movement {
    pub tactical_drop_m: f32,
    /// Additional forward reach of the free boot during swing.
    pub stride_reach_m: f32,
    pub tactical_dip_rad: f32,
    pub brake_rate: f32,
    /// Time constant of the drop in exertion after a sprint.
    pub recovery_s: f32,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FaceDriver {
    pub rest_pitch_rad: f32,
    pub lid_pitch_rad: f32,
    pub lid_drift: f32,
    pub blink_gap_s: Range,
    pub fixation_scale: f32,
    pub breath_hz: f32,
    pub jaw_open: f32,
    pub brow_outer: f32,
    pub brow_inner: f32,
    pub brow_down: f32,
    pub squint: f32,
    pub cheek: f32,
    pub mouth_roll: f32,
    pub press: f32,
}

impl FaceDriver {
    /// Time on the soldier's fixation clock. Blinks and other facial cues
    /// stay on real time when a profile holds a target for longer.
    pub fn fixation_time(&self, seconds: f32) -> f32 {
        seconds / self.fixation_scale
    }
}

pub fn standard() -> &'static Profile {
    static STANDARD: OnceLock<Profile> = OnceLock::new();
    STANDARD.get_or_init(|| {
        Profile::parse(include_str!("../assets/characters/rifleman.json"))
            .expect("invalid bundled rifleman profile")
    })
}

impl Profile {
    pub fn parse(json: &str) -> Result<Self, String> {
        let p: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if p.schema != reference::SCHEMA {
            return Err(format!("unsupported character schema {}", p.schema));
        }
        if p.sources.is_empty() || p.sources.iter().any(|s| s.trim().is_empty()) {
            return Err("expected motion source names".into());
        }
        let b = p.body;
        if !(0.5..=2.5).contains(&b.height_m)
            || [b.leg_length_m, b.hip_width_m, b.shoulder_width_m]
                .iter()
                .any(|&v| v <= 0. || v >= b.height_m)
        {
            return Err("invalid standing body measurements".into());
        }
        let g = p.gait;
        let t = p.turn;
        let i = p.idle;
        let m = p.movement;
        let f = p.face_driver;
        for (name, value, min, max) in [
            ("pelvis_roll_rad", g.pelvis_roll_rad, 0., 0.07),
            (
                "shift_m + mid_stance_m",
                g.shift_m + g.mid_stance_m,
                0.,
                0.025,
            ),
            ("shift_m", g.shift_m, 0., 0.025),
            ("mid_stance_m", g.mid_stance_m, 0., 0.025),
            ("shoulder_turn_rad", g.shoulder_turn_rad, 0., 0.25),
            ("forward_vault_m", g.forward_vault_m, 0., 0.03),
            ("step_s", t.step_s, 0.2, 2.),
            ("lift_m", t.lift_m, 0.001, 0.10),
            ("trigger_rad", t.trigger_rad, 0.01, 1.1),
            ("anticipate_s", t.anticipate_s, 0., 1.),
            ("reach_rad", t.reach_rad, t.trigger_rad, 1.61),
            ("turn.shift_m", t.shift_m, 0., 0.12),
            ("sink_m", i.sink_m, 0., 0.05),
            ("yaw_rad", i.yaw_rad, 0., 0.3),
            ("sink_bias_m", i.sink_bias_m, -0.01, 0.02),
            ("scan_rate", i.scan_rate, 0.5, 1.6),
            ("fixation_scale", f.fixation_scale, 0.6, 1.6),
            ("tactical_drop_m", m.tactical_drop_m, 0., 0.035),
            ("stride_reach_m", m.stride_reach_m, -0.025, 0.025),
            ("tactical_dip_rad", m.tactical_dip_rad, 0.035, 0.18),
            ("brake_rate", m.brake_rate, 0.75, 1.4),
            ("recovery_s", m.recovery_s, 2., 6.),
            ("rest_pitch_rad", f.rest_pitch_rad, -0.4, 0.3),
            ("lid_pitch_rad", f.lid_pitch_rad, 0.01, 1.),
            ("face_driver.breath_hz", f.breath_hz, 0.01, 2.),
        ] {
            if !(min..=max).contains(&value) {
                return Err(format!("{name} must be in {min}..={max}"));
            }
        }
        for (name, r, min, max) in [
            ("load", i.load, 0., 1.),
            ("shift_period_s", i.shift_period_s, 0.1, 120.),
            ("shift_depth_m", i.shift_depth_m, 0., 0.03),
            ("breath_hz", i.breath_hz, 0.01, 2.),
            ("muzzle_rad", i.muzzle_rad, 0.05, 0.42),
            ("blink_gap_s", f.blink_gap_s, 0.2, 60.),
        ] {
            if r.0 < min || r.1 < 0. || r.sample(1.) > max {
                return Err(format!("invalid {name} [base, span]"));
            }
        }
        if [
            t.outside_arc,
            t.inside_arc,
            t.pelvis_lag,
            f.lid_drift,
            f.jaw_open,
            f.brow_outer,
            f.brow_inner,
            f.brow_down,
            f.squint,
            f.cheek,
            f.mouth_roll,
            f.press,
        ]
        .iter()
        .chain(&p.head.neck_linear)
        .chain(&p.kit.ripstop_srgb)
        .any(|v| !(0.0..=1.0).contains(v))
        {
            return Err("colour, turn fraction or face weight outside 0..=1".into());
        }
        Ok(p)
    }
}
