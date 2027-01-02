//! Rifle model selection. The M16A4, M4A1 and Mk12 each have distinct
//! GLBs. The M24 SWS and M82A1
//! (#199) use models built here from simple solids:
//!
//! - The M24 is a bolt action in an olive composite stock. It has a slim
//!   receiver with a bolt handle on the right, a bare barrel and a 10× scope
//!   in two rings.
//! - The M82A1 is a heavy slab-sided rifle. It has a perforated barrel jacket,
//!   a wide muzzle brake, a straight box magazine, a carry handle, a folded
//!   bipod and a larger scope on a rail.
//!
//! Each soldier carries every look, and only the one for the equipped rifle
//! shows: in first person, on the player's shadow and on every remote
//! soldier.
use super::*;
use crate::sim::{GRENADIER_RIFLE_LABEL, RifleVariant, UnitRole};
use bevy::mesh::{Indices, PrimitiveTopology};
use std::f32::consts::FRAC_PI_2;

/// Which model a rifle shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// The charcoal M16A4 with its raised carry handle.
    Charcoal,
    /// The Grenadier’s M16A4 with a carbon launcher.
    Carbon,
    /// The coyote-tan M4A1 with its reflex sight.
    Coyote,
    /// The Mk12 with its midnight steel finish and long optic.
    Midnight,
    /// The M24 SWS.
    Bolt,
    /// The M82A1.
    Heavy,
    /// The suppressed M4A1 with its SOPMOD kit.
    Sopmod,
    /// The M18 in green camouflage.
    Pistol,
}

impl Look {
    pub const SNIPERS: [Look; 2] = [Look::Bolt, Look::Heavy];

    pub fn equipped(player: &Player) -> Self {
        if player.slot == WeaponSlot::Pistol {
            Self::Pistol
        } else if player.role == UnitRole::Grenadier && !player.rocketeer() {
            Self::Carbon
        } else {
            Self::of(player.rifle)
        }
    }

    pub fn of(rifle: RifleVariant) -> Self {
        match rifle {
            RifleVariant::SniperBolt => Self::Bolt,
            RifleVariant::SniperHeavy => Self::Heavy,
            RifleVariant::Service => Self::Charcoal,
            RifleVariant::Carbine => Self::Coyote,
            RifleVariant::Marksman => Self::Midnight,
            RifleVariant::Suppressed => Self::Sopmod,
            RifleVariant::Pistol => Self::Pistol,
        }
    }

    /// The look for the weapon a scoreboard row names, as in `M24 SWS`.
    pub fn of_label(label: &str) -> Self {
        if label == GRENADIER_RIFLE_LABEL {
            Self::Carbon
        } else {
            RifleVariant::parse(label).map_or(Self::Charcoal, Self::of)
        }
    }

    pub(super) fn rifle(self) -> RifleVariant {
        match self {
            Self::Charcoal | Self::Carbon => RifleVariant::Service,
            Self::Coyote => RifleVariant::Carbine,
            Self::Midnight => RifleVariant::Marksman,
            Self::Bolt => RifleVariant::SniperBolt,
            Self::Heavy => RifleVariant::SniperHeavy,
            Self::Sopmod => RifleVariant::Suppressed,
            Self::Pistol => RifleVariant::Pistol,
        }
    }
}

/// Whose rifle a model belongs to, which decides the look it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The player: their first-person rifle and their shadow.
    Local,
    /// A remote soldier, by id.
    Remote(u64),
    /// A range dummy, always with the service rifle.
    Fixed,
}

/// One look of a soldier's rifle, shown while it matches their weapon.
#[derive(Component, Clone, Copy, Debug)]
#[require(Visibility)]
pub struct RifleLook {
    pub look: Look,
    pub owner: Owner,
}

/// The look an owner's rifle shows. `local` is the player's kit and
/// `weapon` names a remote soldier's weapon from the scoreboard.
pub fn wanted<'a>(owner: Owner, local: Look, weapon: impl Fn(u64) -> Option<&'a str>) -> Look {
    match owner {
        Owner::Local => local,
        Owner::Remote(id) => weapon(id).map_or(Look::Charcoal, Look::of_label),
        Owner::Fixed => Look::Charcoal,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Block(Vec3),
    IndexMark(f32),
    /// A cylinder along the rifle's length (-Z), unless turned.
    Tube {
        radius: f32,
        length: f32,
    },
    Ball(f32),
    OliveStock,
    BronzePanel(Vec3),
    ConvexLens(f32),
    ScopeRing {
        outer: f32,
        inner: f32,
        length: f32,
        knurled: bool,
    },
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tone {
    /// Blued or parkerized steel.
    Metal,
    /// The M24's olive composite stock.
    Stock,
    /// The M82A1’s weathered bronze receiver.
    Body,
    /// Scopes and their rings.
    Optic,
    /// Diamond-cut grip on the M24's focus collar.
    Knurl,
    /// Exposed edges of the M82A1’s optic rings and rail.
    OpticTrim,
    /// Recoil pads, grips and dark openings.
    Rubber,
    /// The M82A1’s coated optic glass.
    Lens,
    /// The blue-green glass of the M24.
    OliveLens,
}

/// One solid of a model, in the first-person rifle frame: the muzzle is at
/// [`crate::sim::MUZZLE`], the bore runs along -Z and +X is the right side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub shape: Shape,
    pub at: Vec3,
    /// Turn applied after a tube is laid along the barrel.
    pub turn: Quat,
    pub tone: Tone,
}

impl Part {
    fn pose(&self) -> Transform {
        // Bevy's cylinders stand along +Y. The other shapes use the rifle frame.
        let lay = match self.shape {
            Shape::Tube { .. } => Quat::from_rotation_x(FRAC_PI_2),
            _ => Quat::IDENTITY,
        };
        Transform::from_translation(self.at).with_rotation(self.turn * lay)
    }
}

fn block(size: [f32; 3], at: [f32; 3], tone: Tone) -> Part {
    Part {
        shape: Shape::Block(Vec3::from(size)),
        at: Vec3::from(at),
        turn: Quat::IDENTITY,
        tone,
    }
}

fn tube(radius: f32, length: f32, at: [f32; 3], tone: Tone) -> Part {
    Part {
        shape: Shape::Tube { radius, length },
        at: Vec3::from(at),
        turn: Quat::IDENTITY,
        tone,
    }
}

/// A tube pointing sideways (+X) instead of along the barrel.
fn across(radius: f32, length: f32, at: [f32; 3], tone: Tone) -> Part {
    Part {
        turn: Quat::from_rotation_y(FRAC_PI_2),
        ..tube(radius, length, at, tone)
    }
}

/// A tube pointing up (+Y) instead of along the barrel.
fn upright(radius: f32, length: f32, at: [f32; 3], tone: Tone) -> Part {
    Part {
        turn: Quat::from_rotation_x(FRAC_PI_2),
        ..tube(radius, length, at, tone)
    }
}

// Short and long witness marks around the ocular collar. Batch with the
// existing trim so the extra relief costs no additional draw calls.
fn focus_marks(parts: &mut Vec<Part>, y: f32, radius: f32, z: f32) {
    for index in 0..36 {
        let angle = std::f32::consts::TAU * index as f32 / 36.;
        let rotation = Quat::from_rotation_z(angle);
        let length = if index % 3 == 0 { 0.005 } else { 0.0025 };
        let mark = Part {
            shape: Shape::IndexMark(length),
            at: vec3(0., y, z - length * 0.5) + rotation * Vec3::Y * radius,
            turn: rotation,
            tone: Tone::OpticTrim,
        };
        parts.push(mark);
    }
}

fn bronze_scope() -> Vec<Part> {
    use Tone::*;
    let y = 0.012;
    let ring = |outer, inner, length, z, knurled| Part {
        at: vec3(0., y, z),
        ..scope_ring(outer, inner, length, z, knurled)
    };
    let mut parts = vec![
        tube(0.016, 0.29, [0., y, -0.398], Optic),
        tube(0.024, 0.058, [0., y, -0.555], Optic),
        tube(0.021, 0.044, [0., y, -0.259], Optic),
        ring(0.028, 0.022, 0.033, -0.59, true),
        Part {
            tone: Knurl,
            ..ring(0.027, 0.020, 0.031, -0.238, true)
        },
        Part {
            tone: Metal,
            ..ring(0.026, 0.020, 0.004, -0.256, false)
        },
        ring(0.023, 0.020, 0.011, -0.263, false),
        Part {
            tone: OpticTrim,
            ..ring(0.025, 0.020, 0.007, -0.219, false)
        },
        // Smooth light trap inside the textured eyepiece.
        Part {
            tone: Rubber,
            ..ring(0.0202, 0.0184, 0.008, -0.222, false)
        },
        lens(0.0225, [0., y, -0.596], Lens),
        lens(0.0205, [0., y, -0.224], Lens),
        upright(0.011, 0.025, [0., y + 0.018, -0.395], Optic),
        upright(0.013, 0.006, [0., y + 0.032, -0.395], Metal),
        across(0.0105, 0.024, [0.019, y, -0.395], Optic),
        across(0.012, 0.006, [0.03, y, -0.395], Metal),
    ];
    parts.push(Part {
        tone: Metal,
        ..ring(0.0245, 0.0198, 0.002, -0.215, false)
    });
    parts.push(ring(0.024, 0.020, 0.009, -0.265, false));
    parts.push(Part {
        tone: Rubber,
        ..ring(0.022, 0.0185, 0.0015, -0.214, false)
    });
    focus_marks(&mut parts, y, 0.0251, -0.216);
    focus_marks(&mut parts, y, 0.0241, -0.262);
    parts.push(Part {
        at: vec3(0., y + 0.031, -0.395),
        turn: Quat::from_rotation_x(-FRAC_PI_2),
        ..scope_ring(0.014, 0.012, 0.007, 0., true)
    });
    // Graduation on the elevation drum, perpendicular to the focus scale.
    let drum = Quat::from_rotation_x(-FRAC_PI_2);
    let start = parts.len();
    focus_marks(&mut parts, 0., 0.0111, 0.);
    for mark in &mut parts[start..] {
        mark.at = vec3(0., y + 0.027, -0.395) + drum * mark.at;
        mark.turn = drum * mark.turn;
    }
    for z in [-0.33, -0.47] {
        parts.push(block([0.030, 0.036, 0.017], [0., y - 0.021, z], Optic));
        parts.push(ring(0.020, 0.016, 0.016, z, false));
        for x in [-0.018, 0.018] {
            parts.push(block([0.009, 0.007, 0.018], [x, y, z], OpticTrim));
            for dz in [-0.004, 0.004] {
                parts.push(upright(0.0025, 0.002, [x, y + 0.004, z + dz], Metal));
            }
        }
    }
    parts
}

fn lens(radius: f32, at: [f32; 3], tone: Tone) -> Part {
    Part {
        shape: Shape::ConvexLens(radius),
        at: Vec3::from_array(at),
        turn: Quat::IDENTITY,
        tone,
    }
}

fn scope_ring(outer: f32, inner: f32, length: f32, z: f32, knurled: bool) -> Part {
    Part {
        shape: Shape::ScopeRing {
            outer,
            inner,
            length,
            knurled,
        },
        at: vec3(0., -0.012, z),
        turn: Quat::IDENTITY,
        tone: Tone::Optic,
    }
}

fn olive_scope() -> Vec<Part> {
    use Tone::*;
    let y = -0.012;
    let mut parts = vec![
        tube(0.0135, 0.275, [0., y, -0.402], Optic),
        tube(0.019, 0.063, [0., y, -0.55], Optic),
        tube(0.017, 0.040, [0., y, -0.264], Optic),
        scope_ring(0.0195, 0.0168, 0.006, -0.277, false),
        tube(0.022, 0.028, [0., y, -0.255], Knurl),
        scope_ring(0.0225, 0.0168, 0.004, -0.269, false),
        scope_ring(0.0226, 0.0168, 0.004, -0.241, false),
        // The rim projects in front of the glass on both ends.
        scope_ring(0.023, 0.018, 0.031, -0.582, true),
        scope_ring(0.0215, 0.0167, 0.018, -0.2315, false),
        scope_ring(0.020, 0.0158, 0.002, -0.222, false),
        // A stepped, blackened seat leaves the curved glass visible from
        // the oblique low-ready view without bringing it out past the rim.
        Part {
            tone: Rubber,
            ..scope_ring(0.0175, 0.0151, 0.006, -0.230, false)
        },
        lens(0.0185, [0., y, -0.589], OliveLens),
        lens(0.0162, [0., y, -0.231], OliveLens),
        upright(0.0105, 0.018, [0., y + 0.016, -0.389], Optic),
        upright(0.0111, 0.002, [0., y + 0.019, -0.389], Metal),
        upright(0.0113, 0.008, [0., y + 0.026, -0.389], Optic),
        Part {
            at: vec3(0., y + 0.026, -0.389),
            turn: Quat::from_rotation_x(-FRAC_PI_2),
            ..scope_ring(0.012, 0.011, 0.006, 0., true)
        },
        upright(0.0098, 0.001, [0., y + 0.030, -0.389], Metal),
        across(0.0095, 0.014, [0.016, y, -0.389], Optic),
        across(0.0105, 0.005, [0.024, y, -0.389], Metal),
    ];
    parts.push(Part {
        tone: Metal,
        ..scope_ring(0.0218, 0.0167, 0.0015, -0.224, false)
    });
    focus_marks(&mut parts, y, 0.02155, -0.226);
    for z in [-0.329, -0.458] {
        // A stepped foot on the receiver, a narrower saddle and the two
        // projecting clamp ears. Leave daylight between the two mounts.
        parts.push(block([0.035, 0.006, 0.030], [0., y - 0.043, z], Metal));
        parts.push(block([0.029, 0.006, 0.025], [0., y - 0.038, z], Optic));
        parts.push(block([0.020, 0.023, 0.016], [0., y - 0.025, z], Optic));
        parts.push(scope_ring(0.018, 0.013, 0.018, z, false));
        for side in [-1., 1.] {
            parts.push(across(0.004, 0.005, [side * 0.015, y - 0.036, z], Metal));
            parts.push(across(0.002, 0.001, [side * 0.0175, y - 0.036, z], Rubber));
            for offset in [-0.0027, 0.0027] {
                parts.push(block(
                    [0.008, 0.0048, 0.015],
                    [side * 0.018, y + offset, z],
                    Optic,
                ));
            }
            for offset in [-0.0037, 0.0037] {
                parts.push(upright(
                    0.0026,
                    0.002,
                    [side * 0.019, y + 0.0054, z + offset],
                    Metal,
                ));
                parts.push(upright(
                    0.0013,
                    0.0006,
                    [side * 0.019, y + 0.0063, z + offset],
                    Rubber,
                ));
            }
        }
    }
    parts
}

/// Where the M24's bolt turns and slides: on the bore axis, under the
/// handle (#539).
pub const BOLT_PIVOT: Vec3 = vec3(0., -0.07, -0.31);
/// The bolt knob's centre, relative to [`BOLT_PIVOT`] with the bolt closed.
pub const BOLT_KNOB: Vec3 = vec3(0.062, -0.004, 0.);

/// The parts that move when the bolt is worked, around [`BOLT_PIVOT`]: the
/// handle and its knob on the right. Only the M24 has any.
pub fn bolt(look: Look) -> Vec<Part> {
    match look {
        Look::Bolt => vec![
            across(0.0045, 0.05, [0.035, 0., 0.], Tone::Metal),
            Part {
                shape: Shape::Ball(0.009),
                at: BOLT_KNOB,
                turn: Quat::IDENTITY,
                tone: Tone::Metal,
            },
        ],
        _ => vec![],
    }
}

/// The bolt's pose `t` of the way through its cycle after a shot (0 at the
/// shot, 1 chambered): the handle's lift in radians and its slide back in
/// metres. The stroke back ends at 30% and the stroke home at 58%, with the
/// two bolt sounds.
pub fn bolt_stroke(t: f32) -> (f32, f32) {
    let ease = |a: f32, b: f32| {
        let x = ((t - a) / (b - a)).clamp(0., 1.);
        x * x * (3. - 2. * x)
    };
    let lift = 1.05 * (ease(0.06, 0.17) - ease(0.6, 0.7));
    let slide = 0.085 * (ease(0.18, 0.3) - ease(0.45, 0.58));
    (lift, slide)
}

/// Where the M24's bolt knob is `t` of the way through its cycle, in the
/// rifle's space, as [`work_bolts`] poses it.
pub fn bolt_knob(t: f32) -> Vec3 {
    let (lift, slide) = bolt_stroke(t);
    BOLT_PIVOT + Vec3::Z * slide + Quat::from_rotation_z(lift) * BOLT_KNOB
}

/// Marks the moving bolt of a rifle look, posed by [`work_bolts`].
#[derive(Component, Clone, Copy, Debug)]
pub struct BoltHandle {
    pub owner: Owner,
}

/// Remote handles follow the same rate-limited stroke as their glove.
pub fn work_bolts(
    p: Res<Player>,
    fixed: Res<Time<Fixed>>,
    remotes: Query<&kit::Remote>,
    mut bolts: Query<(&BoltHandle, &mut Transform)>,
) {
    let t = cycle(&p, fixed.overstep_fraction()).unwrap_or(1.);
    let (lift, slide) = bolt_stroke(t);
    for (bolt, mut pose) in &mut bolts {
        let (lift, slide) = match bolt.owner {
            Owner::Local => (lift, slide),
            Owner::Remote(id) => remotes
                .iter()
                .find(|r| r.id() == id)
                .map_or((0., 0.), |r| bolt_stroke(r.bolt())),
            Owner::Fixed => (0., 0.),
        };
        pose.translation = BOLT_PIVOT + Vec3::Z * slide;
        pose.rotation = Quat::from_rotation_z(lift);
    }
}

/// How far through its bolt cycle the player's rifle is, from 0 at the shot
/// to 1, or `None` when no bolt is being worked.
pub fn cycle(p: &Player, fraction: f32) -> Option<f32> {
    let specs = p.arm().specs();
    (specs.bolt_action && p.cooldown > 0.)
        .then(|| (1. - (p.cooldown - fraction * crate::sim::DT) / specs.cooldown).clamp(0., 1.))
}

/// The solids a look is built from, with its bolt closed. The modular looks
/// use glTF scenes.
#[cfg(test)]
fn parts(look: Look) -> Vec<Part> {
    let mut parts = frame(look);
    parts.extend(magazine(look).into_iter().map(|mut part| {
        part.at += crate::injury::MAG;
        part
    }));
    parts.extend(bolt(look).into_iter().map(|part| Part {
        at: part.at + BOLT_PIVOT,
        ..part
    }));
    parts
}

// A recessed dark bore behind the raised metal lip.
fn muzzle_crown(outer: f32, bore: f32, length: f32, z: f32) -> Part {
    Part {
        at: vec3(0., -0.075, z),
        tone: Tone::Metal,
        ..scope_ring(outer, bore, length, z, false)
    }
}

/// The flashlight's body and clamp, by finish, with its glass at `lens`.
pub fn flashlight(lens: Vec3) -> Vec<(Tone, Mesh)> {
    use Tone::*;
    let at = |x: f32, y: f32, z: f32| [lens.x + x, lens.y + y, lens.z + z];
    let ring = |outer, inner, length, z: f32, knurled, tone| Part {
        at: lens + vec3(0., 0., z),
        tone,
        ..scope_ring(outer, inner, length, 0., knurled)
    };
    let mut parts = vec![
        // The bezel stands proud of the glass; its rim is crenellated.
        ring(0.0165, 0.0128, 0.016, 0.004, false, Optic),
        tube(0.0155, 0.018, at(0., 0., 0.020), Metal),
        ring(0.0166, 0.0140, 0.014, 0.036, true, Knurl),
        tube(0.0128, 0.066, at(0., 0., 0.072), Metal),
        tube(0.0142, 0.012, at(0., 0., 0.110), Metal),
        // The rubber switch at the tail and the cable to the pressure pad.
        tube(0.0088, 0.008, at(0., 0., 0.119), Rubber),
        block([0.004, 0.006, 0.050], at(-0.0135, 0.011, 0.082), Rubber),
        // A clamp from the handguard round the body, held by two bolts.
        block([0.022, 0.010, 0.030], at(-0.017, -0.006, 0.070), Metal),
        block([0.006, 0.030, 0.030], at(-0.027, -0.008, 0.070), Metal),
        ring(0.0158, 0.0126, 0.012, 0.070, false, OpticTrim),
    ];
    for z in [0.061, 0.079] {
        parts.push(upright(0.0028, 0.004, at(-0.018, 0.0005, z), OpticTrim));
        parts.push(upright(0.0015, 0.001, at(-0.018, 0.0028, z), Rubber));
    }
    for i in 0..6 {
        let turn = i as f32 * std::f32::consts::FRAC_PI_3;
        parts.push(block(
            [0.0045, 0.0045, 0.004],
            at(0.0147 * turn.cos(), 0.0147 * turn.sin(), -0.005),
            Optic,
        ));
    }
    batch(parts)
}

/// The removable box magazine in magazine-seat coordinates.
fn magazine(look: Look) -> Vec<Part> {
    if look == Look::Heavy {
        // Relative to the same magazine seat as the animated glove.
        vec![block(
            [0.036, 0.095, 0.07],
            [0., -0.054, 0.004],
            Tone::Metal,
        )]
    } else {
        Vec::new()
    }
}

fn frame(look: Look) -> Vec<Part> {
    use Tone::*;
    match look {
        Look::Charcoal
        | Look::Carbon
        | Look::Coyote
        | Look::Midnight
        | Look::Sopmod
        | Look::Pistol => vec![],
        Look::Bolt => {
            let mut parts = vec![
                Part {
                    shape: Shape::OliveStock,
                    at: Vec3::ZERO,
                    turn: Quat::IDENTITY,
                    tone: Stock,
                },
                block([0.042, 0.099, 0.018], [0., -0.112, -0.051], Rubber),
                // Trigger guard and floorplate under the action.
                block([0.02, 0.012, 0.08], [0., -0.13, -0.37], Metal),
                // Round receiver, bolt shroud and the free-floated barrel.
                tube(0.017, 0.21, [0., -0.07, -0.385], Metal),
                tube(0.012, 0.03, [0., -0.07, -0.27], Metal),
                tube(0.011, 0.304, [0., -0.075, -0.622], Metal),
                tube(0.005, 0.001, [0., -0.075, -0.774], Rubber),
                muzzle_crown(0.0125, 0.004, 0.012, -0.774),
            ];
            // The cheek pad rises just above the comb, with a folded edge.
            parts.push(block([0.039, 0.009, 0.099], [0., -0.041, -0.173], Rubber));
            for side in [-1., 1.] {
                parts.push(tube(0.002, 0.094, [side * 0.018, -0.038, -0.173], Metal));
                for z in [-0.344, -0.446] {
                    parts.push(across(0.0045, 0.004, [side * 0.018, -0.071, z], Metal));
                    parts.push(across(0.002, 0.001, [side * 0.020, -0.071, z], Rubber));
                }
            }
            parts.extend(olive_scope());
            parts
        }
        Look::Heavy => {
            let mut parts = vec![
                // Slab upper receiver, perforated jacket and lower receiver.
                bronze_panel([0.05, 0.062, 0.4], [0., -0.062, -0.4]),
                // Jacket folded around a visible barrel with three open vents.
                bronze_panel([0.044, 0.015, 0.1], [0., -0.0525, -0.65]),
                bronze_panel([0.044, 0.019, 0.1], [0., -0.0855, -0.65]),
                tube(0.012, 0.104, [0., -0.075, -0.65], Optic),
                tube(0.017, 0.008, [0., -0.075, -0.704], Metal),
                bronze_panel([0.046, 0.05, 0.24], [0., -0.115, -0.33]),
                // Buttstock, recoil pad and cheek rest.
                bronze_panel([0.046, 0.09, 0.14], [0., -0.085, -0.13]),
                block([0.05, 0.105, 0.03], [0., -0.085, -0.045], Rubber),
                block([0.04, 0.018, 0.1], [0., -0.032, -0.14], Rubber),
                // Pistol grip, trigger guard and magazine well.
                Part {
                    turn: Quat::from_rotation_x(0.25),
                    ..block([0.03, 0.075, 0.038], [0., -0.165, -0.27], Rubber)
                },
                block([0.012, 0.03, 0.06], [0., -0.15, -0.32], Metal),
                // Barrel and the wide two-port muzzle brake.
                tube(0.013, 0.057, [0., -0.075, -0.718], Metal),
                tube(0.016, 0.012, [0., -0.075, -0.740], Optic),
                // Bridge the three baffles above and below, leaving the side ports open.
                block([0.060, 0.006, 0.049], [0., -0.060, -0.770], Metal),
                block([0.060, 0.006, 0.049], [0., -0.090, -0.770], Metal),
                block([0.058, 0.026, 0.007], [0., -0.075, -0.748], Optic),
                Part {
                    turn: Quat::from_rotation_x(0.28),
                    ..block([0.058, 0.028, 0.006], [0., -0.075, -0.769], Optic)
                },
                block([0.058, 0.026, 0.006], [0., -0.075, -0.791], Optic),
                tube(0.007, 0.001, [0., -0.075, -0.794], Rubber),
                muzzle_crown(0.011, 0.0065, 0.005, -0.796),
                // Carry handle over the jacket.
                block([0.012, 0.03, 0.012], [0., -0.03, -0.64], Metal),
                block([0.012, 0.03, 0.012], [0., -0.03, -0.7], Metal),
                block([0.012, 0.01, 0.072], [0., -0.012, -0.67], Metal),
                // Bipod yoke and legs, folded forward under the barrel.
                block([0.06, 0.015, 0.02], [0., -0.1, -0.6], Metal),
                tube(0.006, 0.18, [-0.022, -0.1, -0.69], Metal),
                tube(0.006, 0.18, [0.022, -0.1, -0.69], Metal),
                // Scope rail.
                block([0.019, 0.004, 0.34], [0., -0.029, -0.4], Rubber),
            ];
            for (z, width) in [
                (-0.608, 0.016),
                (-0.6375, 0.007),
                (-0.6625, 0.007),
                (-0.692, 0.016),
            ] {
                parts.push(bronze_panel([0.044, 0.016, width], [0., -0.068, z]));
            }
            for side in [-1., 1.] {
                // Folded bipod feet, locking collars and pivot pins.
                let x = side * 0.022;
                parts.push(tube(0.009, 0.021, [x, -0.1, -0.772], Rubber));
                parts.push(tube(0.008, 0.007, [x, -0.1, -0.755], OpticTrim));
                parts.push(across(0.006, 0.005, [side * 0.031, -0.1, -0.6], Optic));
                parts.push(across(0.003, 0.002, [side * 0.034, -0.1, -0.6], Metal));
            }
            for z in [-0.64, -0.7] {
                parts.push(across(0.0035, 0.014, [0., -0.022, z], OpticTrim));
            }
            for i in 0..25 {
                let z = -0.24 - i as f32 * 0.013;
                parts.push(block([0.025, 0.004, 0.008], [0., -0.022, z], OpticTrim));
            }
            // The dark rail sits on a continuous dovetail. Retain the
            // recess between the mount and the bronze folded sheet.
            parts.push(block([0.026, 0.005, 0.346], [0., -0.026, -0.4], Metal));
            for side in [-1., 1.] {
                parts.push(block(
                    [0.002, 0.006, 0.315],
                    [side * 0.025, -0.048, -0.385],
                    OpticTrim,
                ));
                parts.push(bronze_panel(
                    [0.004, 0.009, 0.306],
                    [side * 0.025, -0.054, -0.385],
                ));
                for z in [-0.218, -0.284, -0.406, -0.552] {
                    parts.push(across(0.005, 0.003, [side * 0.025, -0.071, z], Metal));
                    parts.push(across(0.0026, 0.002, [side * 0.026, -0.071, z], Rubber));
                }
                parts.push(block(
                    [0.003, 0.025, 0.067],
                    [side * 0.025, -0.061, -0.179],
                    Rubber,
                ));
            }
            parts.push(block([0.044, 0.005, 0.015], [0., -0.031, -0.21], Metal));
            for x in [-0.015, 0.015] {
                parts.push(upright(0.0042, 0.0015, [x, -0.028, -0.21], OpticTrim));
                parts.push(upright(0.0024, 0.001, [x, -0.0275, -0.21], Rubber));
            }
            for z in [-0.26, -0.38, -0.50] {
                parts.push(upright(0.004, 0.001, [0., -0.0198, z], Rubber));
                parts.push(upright(0.0025, 0.001, [0., -0.0195, z], Metal));
            }
            // Clamp and fasteners break up the flat cheek rest at low ready.
            parts.push(block([0.044, 0.009, 0.019], [0., -0.032, -0.177], Metal));
            for side in [-1., 1.] {
                parts.push(block(
                    [0.004, 0.028, 0.018],
                    [side * 0.022, -0.045, -0.177],
                    Optic,
                ));
                parts.push(across(
                    0.004,
                    0.003,
                    [side * 0.024, -0.045, -0.177],
                    OpticTrim,
                ));
                parts.push(across(0.002, 0.001, [side * 0.026, -0.045, -0.177], Rubber));
            }
            parts.extend(bronze_scope());
            parts
        }
    }
}

pub fn material(tone: Tone) -> StandardMaterial {
    let (rgb, metallic, roughness) = match tone {
        Tone::Metal => (0x343437, 0.38, 0.64),
        Tone::Stock => (0x676742, 0., 0.78),
        Tone::Body => (0x865933, 0.30, 0.66),
        Tone::Optic => (0x27272a, 0.30, 0.62),
        Tone::Knurl => (0x20201f, 0.22, 0.70),
        Tone::OpticTrim => (0x534b40, 0.44, 0.64),
        Tone::Rubber => (0x111111, 0., 0.95),
        Tone::Lens => (0x081b20, 0., 0.12),
        Tone::OliveLens => (0x08171f, 0., 0.12),
    };
    StandardMaterial {
        base_color: scene::color(rgb),
        metallic,
        perceptual_roughness: roughness,
        reflectance: match tone {
            Tone::OliveLens => 0.36,
            Tone::Lens => 0.34,
            _ => 0.29,
        },
        specular_tint: match tone {
            Tone::OliveLens => scene::color(0x9fe5ec),
            Tone::Lens => scene::color(0x86cbd1),
            _ => Color::WHITE,
        },
        ..default()
    }
}

/// Stock cross sections, from forend to shoulder. Each section gives z,
/// half-width, top and bottom in the existing rifle rig.
const OLIVE_STOCK: [[f32; 4]; 20] = [
    [-0.673, 0.015, -0.083, -0.111],
    [-0.662, 0.021, -0.078, -0.119],
    [-0.592, 0.024, -0.075, -0.121],
    [-0.499, 0.025, -0.075, -0.128],
    [-0.410, 0.026, -0.065, -0.131],
    [-0.356, 0.022, -0.066, -0.136],
    [-0.303, 0.017, -0.068, -0.174],
    [-0.283, 0.018, -0.067, -0.174],
    [-0.266, 0.018, -0.064, -0.163],
    [-0.249, 0.017, -0.057, -0.145],
    [-0.235, 0.019, -0.048, -0.136],
    [-0.221, 0.022, -0.043, -0.134],
    [-0.203, 0.024, -0.040, -0.136],
    [-0.181, 0.025, -0.039, -0.141],
    [-0.156, 0.026, -0.040, -0.147],
    [-0.130, 0.026, -0.042, -0.153],
    [-0.104, 0.025, -0.046, -0.158],
    [-0.082, 0.023, -0.051, -0.161],
    [-0.066, 0.022, -0.057, -0.161],
    [-0.056, 0.022, -0.062, -0.161],
];

/// Connects closed cross sections of the stock and scope rings.
fn join_rings(indices: &mut Vec<u32>, first: u32, second: u32, sides: u32) {
    for i in 0..sides {
        let j = (i + 1) % sides;
        indices.extend([
            first + i,
            first + j,
            second + j,
            first + i,
            second + j,
            second + i,
        ]);
    }
}

fn grain(tone: Tone) -> Image {
    use bevy::image::ImageAddressMode::Repeat;
    const SIZE: u32 = 128;
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    let mut seed = 41_u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 29) as u8
    };
    let brushed = !matches!(tone, Tone::Stock | Tone::Rubber | Tone::Body | Tone::Knurl);
    for y in 0..SIZE {
        // The surface pass derives normals and roughness too. Keep this
        // narrow so a glancing reflection still follows the metal curve.
        let line = if brushed { 222 + noise() / 4 } else { 210 };
        for x in 0..SIZE {
            let value = match tone {
                // Cross two repeating sets of diagonals. The cylinder UVs
                // wrap the pattern around the collar without a seam.
                Tone::Knurl => {
                    let ridge = |d: u32| (d % 16).abs_diff(8) as u8;
                    182 + 7 * ridge(x + y).min(ridge(x + SIZE - y)) + noise()
                }
                Tone::Body => {
                    // Periodic variation across the coating. Short broken
                    // scratches follow the long axis of the stamped panels.
                    let u = std::f32::consts::TAU * x as f32 / SIZE as f32;
                    let v = std::f32::consts::TAU * y as f32 / SIZE as f32;
                    let patina = 12. * (u + 2. * v).sin()
                        + 8. * (4. * u - 5. * v).cos()
                        + 5. * (7. * u + 11. * v).sin();
                    let scuff = (y * 37 + x / 11) % 97 < 2 && noise() > 2;
                    if scuff {
                        250
                    } else {
                        (177. + patina) as u8 + 5 * noise()
                    }
                }
                Tone::Stock => 192 + 3 * noise() + 2 * noise(),
                _ if brushed => line + noise() / 2,
                _ => line + noise(),
            };
            pixels.extend([value, value, value, 255]);
        }
    }
    surfaces::make_linear_map_image(&pixels, SIZE, SIZE, Repeat, Repeat)
}

fn olive_stock_mesh() -> Mesh {
    const SIDES: u32 = 32;
    let mut vertices = Vec::new();
    let mut colors = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();
    for (n, &[z, width, top, bottom]) in OLIVE_STOCK.iter().enumerate() {
        let center = (top + bottom) * 0.5;
        let height = (top - bottom) * 0.5;
        // Keep the square fore-end in the palm. Round the crown behind
        // the wrist and blend it back into the flat recoil pad.
        let cheek = ((z + 0.28) / 0.06).clamp(0., 1.) * ((-z - 0.056) / 0.05).clamp(0., 1.);
        // Duplicate the underside seam so the grain wraps around the stock.
        for i in 0..=SIDES {
            let around = i as f32 / SIDES as f32;
            let (sin, cos) = (std::f32::consts::TAU * around - FRAC_PI_2).sin_cos();
            let power = 0.5 + 0.46 * cheek * sin.max(0.);
            let rounded = |v: f32| v.abs().powf(power).copysign(v);
            vertices.push([width * rounded(cos), center + height * rounded(sin), z]);
            uvs.push([z * 24., around * 5.]);
            let shade = 0.90 + sin * 0.10;
            colors.push([shade, shade, shade, 1.]);
            if n > 0 && i < SIDES {
                let b = n as u32 * (SIDES + 1) + i;
                let a = b - (SIDES + 1);
                indices.extend([a, a + 1, b + 1, a, b + 1, b]);
            }
        }
    }
    let last = (OLIVE_STOCK.len() as u32 - 1) * (SIDES + 1);
    for i in 1..SIDES - 1 {
        indices.extend([0, i + 1, i, last, last + i, last + i + 1]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
        .with_computed_area_weighted_normals()
}

fn scope_ring_mesh(outer: f32, inner: f32, length: f32, knurled: bool) -> Mesh {
    let sides: u32 = if knurled { 144 } else { 48 };
    let half = length * 0.5;
    let bevel = ((outer - inner) * 0.30).min(length * 0.12);
    let cross_section = [
        (outer - bevel, -half),
        (outer, -half + bevel),
        (outer, half - bevel),
        (outer - bevel, half),
        (inner + bevel, half),
        (inner, half - bevel),
        (inner, -half + bevel),
        (inner + bevel, -half),
    ];
    let mut vertices = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    for (n, (radius, z)) in cross_section.into_iter().enumerate() {
        for i in 0..sides {
            let (sin, cos) = (std::f32::consts::TAU * i as f32 / sides as f32).sin_cos();
            let groove = knurled && matches!(n, 1 | 2) && i % 2 == 0;
            let radius = if groove {
                radius - bevel * 0.38
            } else {
                radius
            };
            vertices.push([radius * cos, radius * sin, z]);
            let shade = if groove {
                0.65
            } else if matches!(n, 0 | 3 | 4) {
                1.45
            } else if matches!(n, 5 | 6) {
                0.46
            } else {
                0.84
            };
            colors.push([shade, shade, shade, 1.]);
        }
        join_rings(
            &mut indices,
            n as u32 * sides,
            ((n as u32 + 1) % 8) * sides,
            sides,
        );
    }
    Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
        // The small bevel faces fall below the angle-weighted normal
        // threshold in metres. Area weights also keep the rim faces flat.
        .with_computed_area_weighted_normals()
}

fn bronze_panel(size: [f32; 3], at: [f32; 3]) -> Part {
    Part {
        shape: Shape::BronzePanel(Vec3::from_array(size)),
        ..block(size, at, Tone::Body)
    }
}

/// Keep the rubbed finish on the bevel and just beside it. The small
/// mount blocks use a narrower bevel than the bronze receiver.
fn panel_mesh(size: Vec3, bronze: bool) -> Mesh {
    const SIDES: u32 = 16;
    let half = size * 0.5;
    let bevel = (size.min_element() * 0.13).min(if bronze { 0.003 } else { 0.001 });
    let span = half.z - bevel;
    let mut vertices = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    let sections = [
        (-half.z, bevel),
        (-span, 0.),
        (-span * 0.76, 0.),
        (-span * 0.49, 0.),
        (-span * 0.15, 0.),
        (span * 0.24, 0.),
        (span * 0.56, 0.),
        (span * 0.83, 0.),
        (span, 0.),
        (half.z, bevel),
    ];
    for (row, (z, inset)) in sections.into_iter().enumerate() {
        let x = half.x - inset;
        let y = half.y - inset;
        let edge = bevel * 1.65;
        for (i, [x, y]) in [
            [-x + bevel, -y],
            [-x + edge, -y],
            [x - edge, -y],
            [x - bevel, -y],
            [x, -y + bevel],
            [x, -y + edge],
            [x, y - edge],
            [x, y - bevel],
            [x - bevel, y],
            [x - edge, y],
            [-x + edge, y],
            [-x + bevel, y],
            [-x, y - bevel],
            [-x, y - edge],
            [-x, -y + edge],
            [-x, -y + bevel],
        ]
        .into_iter()
        .enumerate()
        {
            vertices.push([x, y, z]);
            let exposed = matches!(i % 4, 0 | 3) || inset > 0.;
            let mottling = ((row * 17 + i * 7) % 13) as f32 * 0.013;
            let shade = if exposed { 0.91 } else { 0.67 } + mottling;
            colors.push(if bronze {
                let warmth = if exposed { 0.98 } else { 0.83 };
                let shade = if exposed { shade * 1.26 } else { shade };
                [shade, shade * 0.96, shade * warmth, 1.]
            } else {
                [shade, shade, shade, 1.]
            });
        }
        if row > 0 {
            join_rings(
                &mut indices,
                (row as u32 - 1) * SIDES,
                row as u32 * SIDES,
                SIDES,
            );
        }
    }
    let last = (sections.len() as u32 - 1) * SIDES;
    for i in 1..SIDES - 1 {
        indices.extend([0, i + 1, i, last, last + i, last + i + 1]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
        .with_computed_area_weighted_normals()
}

fn mesh(shape: Shape) -> Mesh {
    let mut mesh = match shape {
        Shape::Block(size) => panel_mesh(size, false),
        Shape::IndexMark(length) => {
            let mut mark = Mesh::from(Cuboid::new(0.0008, 0.00036, length));
            mark.insert_attribute(
                Mesh::ATTRIBUTE_COLOR,
                vec![[3.4f32, 3.2, 2.9, 1.]; mark.count_vertices()],
            );
            mark
        }
        Shape::Tube { radius, length } => {
            Cylinder::new(radius, length).mesh().resolution(48).build()
        }
        Shape::Ball(radius) => Sphere::new(radius).mesh().uv(24, 12),
        Shape::OliveStock => olive_stock_mesh(),
        Shape::BronzePanel(size) => panel_mesh(size, true),
        Shape::ConvexLens(radius) => {
            return Sphere::new(radius)
                .mesh()
                .uv(48, 24)
                .scaled_by(vec3(1., 1., 0.245));
        }
        Shape::ScopeRing {
            outer,
            inner,
            length,
            knurled,
        } => scope_ring_mesh(outer, inner, length, knurled),
    };
    if let Shape::Tube { radius, length } = shape {
        // Keep the grain at the same scale along long tubes and small knobs.
        let turns = (std::f32::consts::TAU * radius * 32.).round().max(1.);
        if let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
        {
            for [u, v] in uvs {
                *u *= turns;
                *v *= (length * 32.).max(1.);
            }
        }
    } else if !mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0) {
        // Oblique projection keeps the small-scale grain continuous over
        // the bevels, including the end faces perpendicular to the bore.
        let uvs = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap()
            .iter()
            .map(|&[x, y, z]| [(z + 0.43 * x) * 24., (y + 0.71 * x) * 24.])
            .collect::<Vec<_>>();
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    }
    mesh.with_generated_tangents()
        .expect("textured rifle parts have indexed triangles and UVs")
}

/// The scope, its fasteners and the stock are rigid. Bake their poses
/// into one mesh per material once, shared by every copy of the rifle.
fn assembled(look: Look) -> Vec<(Tone, Mesh)> {
    batch(frame(look))
}

fn batch(parts: Vec<Part>) -> Vec<(Tone, Mesh)> {
    let mut groups: Vec<(Tone, Mesh)> = Vec::new();
    for part in parts {
        let mut piece = mesh(part.shape).transformed_by(part.pose());
        // A plain cylinder and a bevel with edge wear can share a material.
        // Mesh::merge needs matching attributes on both sides.
        if !piece.contains_attribute(Mesh::ATTRIBUTE_COLOR) {
            piece.insert_attribute(
                Mesh::ATTRIBUTE_COLOR,
                vec![[1_f32; 4]; piece.count_vertices()],
            );
        }
        if let Some((_, group)) = groups.iter_mut().find(|(tone, _)| *tone == part.tone) {
            group.merge(&piece).expect("rifle parts are triangle lists");
        } else {
            groups.push((part.tone, piece));
        }
    }
    groups
}

type Solids = Vec<(Tone, Handle<Mesh>, Handle<StandardMaterial>)>;

/// The meshes and materials of every sniper look, made once.
#[derive(Resource)]
pub struct RifleModels {
    /// Each look's rigid solids, moving bolt and removable magazine.
    looks: Vec<(Look, Solids, Solids, Solids)>,
}

impl FromWorld for RifleModels {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        let (normal, orm) = garment::relief(
            &mut images,
            include_bytes!("../assets/kit/brushed-normal.png"),
            include_bytes!("../assets/kit/brushed-orm.png"),
        );
        let bronze = images.add(grain(Tone::Body));
        let composite = images.add(grain(Tone::Rubber));
        let metal = images.add(grain(Tone::Metal));
        let stock = images.add(grain(Tone::Stock));
        let knurl = images.add(grain(Tone::Knurl));
        let mut tones = vec![];
        let mut looks = vec![];
        world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
            let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
            for look in Look::SNIPERS {
                let mut solids = |groups: Vec<(Tone, Mesh)>| -> Solids {
                    groups
                        .into_iter()
                        .map(|(tone, mesh)| {
                            let material = match tones.iter().find(|(t, _)| *t == tone) {
                                Some((_, handle)) => Handle::clone(handle),
                                None => {
                                    let mut finish = material(tone);
                                    finish.base_color_texture = match tone {
                                        Tone::OliveLens | Tone::Lens => None,
                                        Tone::Stock => Some(stock.clone()),
                                        Tone::Knurl => Some(knurl.clone()),
                                        Tone::Rubber => Some(composite.clone()),
                                        Tone::Body => Some(bronze.clone()),
                                        _ => Some(metal.clone()),
                                    };
                                    if matches!(
                                        tone,
                                        Tone::Metal | Tone::Optic | Tone::OpticTrim | Tone::Body
                                    ) {
                                        finish.normal_map_texture = Some(normal.clone());
                                        finish.occlusion_texture = Some(orm.clone());
                                        finish.metallic_roughness_texture = Some(orm.clone());
                                    }
                                    let handle = materials.add(finish);
                                    tones.push((tone, handle.clone()));
                                    handle
                                }
                            };
                            (tone, meshes.add(mesh), material)
                        })
                        .collect()
                };
                let rigid = solids(assembled(look));
                let moving = solids(batch(bolt(look)));
                looks.push((look, rigid, moving, solids(batch(magazine(look)))));
            }
        });
        Self { looks }
    }
}

/// Where a soldier holds their rifle. [`attach`] fills it with every sniper
/// look, hidden. A third-person rifle is not scaled to its barrel, so
/// `stretch` scales each look to its own; the first-person node already is.
#[derive(Component, Clone, Copy, Debug)]
#[require(Transform, Visibility)]
pub struct RifleSlot {
    pub owner: Owner,
    pub stretch: bool,
}

pub fn attach(
    mut commands: Commands,
    slots: Query<(Entity, &RifleSlot), Added<RifleSlot>>,
    models: Res<RifleModels>,
) {
    for (slot, RifleSlot { owner, stretch }) in &slots {
        commands.entity(slot).with_children(|gun| {
            for (look, parts, bolt, mag) in &models.looks {
                let length = if *stretch {
                    look.rifle().specs().barrel_scale
                } else {
                    1.
                };
                gun.spawn((
                    RifleLook {
                        look: *look,
                        owner: *owner,
                    },
                    Transform::from_scale(vec3(1., 1., length)),
                    Visibility::Hidden,
                ))
                .with_children(|model| {
                    let solid = |(tone, mesh, material): &(Tone, Handle<Mesh>, _)| {
                        (
                            *tone,
                            Mesh3d(mesh.clone()),
                            MeshMaterial3d(Handle::clone(material)),
                        )
                    };
                    for part in parts {
                        model.spawn(solid(part));
                    }
                    if !mag.is_empty() {
                        let mut seat = model.spawn((
                            Transform::from_translation(crate::injury::MAG),
                            Visibility::Inherited,
                        ));
                        if *owner == Owner::Local && !*stretch {
                            seat.insert(kit::ViewPart::Magazine);
                        }
                        seat.with_children(|parent| {
                            for part in mag {
                                parent.spawn(solid(part));
                            }
                        });
                    }
                    if !bolt.is_empty() {
                        model
                            .spawn((
                                BoltHandle { owner: *owner },
                                Transform::from_translation(BOLT_PIVOT),
                                Visibility::Inherited,
                            ))
                            .with_children(|handle| {
                                for part in bolt {
                                    handle.spawn(solid(part));
                                }
                            });
                    }
                });
            }
        });
    }
}

/// Shows each soldier's rifle in the look of the weapon they carry.
#[allow(clippy::type_complexity)]
pub fn show(
    watch: Option<Res<watch::Watch>>,
    killcam: Option<Res<super::killcam::Killcam>>,
    link: Option<Res<net::Client>>,
    p: Res<Player>,
    (held, launchers, pistols): (
        Option<Res<super::binoculars::Held>>,
        Option<Res<super::rocket_launcher::Held>>,
        Option<Res<super::pistol::Held>>,
    ),
    mut looks: Query<(&RifleLook, &mut Visibility)>,
    mut lamps: Query<(&super::flashlight::Lamp, &mut Visibility), Without<RifleLook>>,
) {
    let replay = watch.as_deref().and_then(watch::Watch::recorded_scores);
    let scores = replay.unwrap_or_else(|| link.as_ref().map_or(&[][..], |l| l.scores()));
    let weapon = |id| {
        if link.is_none() && replay.is_none() {
            return trace::sequence::parade_rifle();
        }
        scores
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.weapon.as_str())
    };
    // The killcam draws the killer's gun, whatever the player carried (#561).
    let killer = killcam
        .as_deref()
        .and_then(super::killcam::Killcam::view_weapon)
        .map(|(look, _)| look);
    let local = watch
        .as_deref()
        .and_then(watch::Watch::view_weapon)
        .map(|(look, _)| look)
        .or(killer)
        .unwrap_or_else(|| Look::equipped(&p));
    // The local shadow has no first-person rifle parent to hide when the
    // player stows the rifle. Apply the same rule to both models.
    let drawn = |owner| {
        replay.is_some()
            || killer.is_some()
            || match owner {
                Owner::Local => rifle_in_hand(p.slot),
                // Binoculars or a launcher in hand put the rifle away (#723).
                Owner::Remote(id) => {
                    held.as_ref().is_none_or(|h| h.get(id).is_none())
                        && launchers.as_ref().is_none_or(|h| h.get(id).is_none())
                }
                Owner::Fixed => true,
            }
    };
    let shown = |visible| {
        if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    let look = |owner| match owner {
        Owner::Remote(id) if pistols.as_ref().is_some_and(|h| h.0.contains(&id)) => Look::Pistol,
        _ => wanted(owner, local, weapon),
    };
    for (rifle, mut visibility) in &mut looks {
        let visible = drawn(rifle.owner) && look(rifle.owner) == rifle.look;
        visibility.set_if_neq(shown(visible));
    }
    for (lamp, mut visibility) in &mut lamps {
        let fits = super::flashlight::fits(look(lamp.0));
        visibility.set_if_neq(shown(fits && drawn(lamp.0)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::MUZZLE;

    fn part_bounds(part: &Part) -> (Vec3, Vec3) {
        use bevy::mesh::VertexAttributeValues::Float32x3;
        let model = mesh(part.shape);
        let Some(Float32x3(vertices)) = model.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!("rifle mesh requires positions");
        };
        let pose = part.pose();
        vertices.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), &position| {
                let position = pose.transform_point(position.into());
                (lo.min(position), hi.max(position))
            },
        )
    }

    fn bounds(look: Look) -> (Vec3, Vec3) {
        parts(look).iter().map(part_bounds).fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), (part_lo, part_hi)| (lo.min(part_lo), hi.max(part_hi)),
        )
    }

    #[test]
    fn each_rifle_shows_its_own_look_on_its_own_soldier() {
        assert_eq!(Look::of(RifleVariant::SniperBolt), Look::Bolt);
        assert_eq!(Look::of(RifleVariant::SniperHeavy), Look::Heavy);
        assert_eq!(Look::of(RifleVariant::Service), Look::Charcoal);
        assert_eq!(Look::of(RifleVariant::Carbine), Look::Coyote);
        assert_eq!(Look::of(RifleVariant::Marksman), Look::Midnight);
        for look in [
            Look::Charcoal,
            Look::Coyote,
            Look::Midnight,
            Look::Bolt,
            Look::Heavy,
        ] {
            let label = look.rifle().specs().label;
            assert_eq!(Look::of_label(label), look, "the board's {label}");
        }
        assert_eq!(Look::of_label("Frag"), Look::Charcoal);

        let board = |id| match id {
            4 => Some("M82A1"),
            7 => Some("M24 SWS"),
            9 => Some("M4A1"),
            10 => Some(GRENADIER_RIFLE_LABEL),
            _ => None,
        };
        let local = Look::Bolt;
        assert_eq!(wanted(Owner::Local, local, board), Look::Bolt);
        assert_eq!(wanted(Owner::Remote(4), local, board), Look::Heavy);
        assert_eq!(wanted(Owner::Remote(7), local, board), Look::Bolt);
        assert_eq!(wanted(Owner::Remote(9), local, board), Look::Coyote);
        assert_eq!(wanted(Owner::Remote(10), local, board), Look::Carbon);
        assert_eq!(
            wanted(Owner::Remote(5), local, board),
            Look::Charcoal,
            "a soldier off the board"
        );
        assert_eq!(
            wanted(Owner::Fixed, local, board),
            Look::Charcoal,
            "range dummies keep the service rifle"
        );
    }

    #[test]
    fn batching_preserves_the_vertices_and_triangles_of_each_finish() {
        for look in Look::SNIPERS {
            for (tone, batch) in assembled(look) {
                let mut vertices = Vec::new();
                let mut indices = 0;
                for part in frame(look).iter().filter(|part| part.tone == tone) {
                    let piece = mesh(part.shape);
                    let positions = piece
                        .attribute(Mesh::ATTRIBUTE_POSITION)
                        .unwrap()
                        .as_float3()
                        .unwrap();
                    vertices.extend(
                        positions
                            .iter()
                            .map(|&p| part.pose().transform_point(p.into())),
                    );
                    indices += piece.indices().unwrap().len();
                }
                // Bevy accepts unequal attribute lengths when merging. A missing
                // color channel would silently truncate the rendered mesh.
                for (attribute, values) in batch.attributes() {
                    assert_eq!(
                        values.len(),
                        vertices.len(),
                        "{look:?} {tone:?} {attribute:?}"
                    );
                }
                assert_eq!(batch.indices().unwrap().len(), indices);
                let positions = batch
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                for (point, &actual) in vertices.iter().zip(positions) {
                    assert!(point.abs_diff_eq(actual.into(), 1e-6), "{look:?} {tone:?}");
                }
            }
        }
    }

    #[test]
    fn the_sniper_rifles_have_scopes_and_their_own_silhouettes() {
        let (bolt_lo, bolt_hi) = bounds(Look::Bolt);
        let (heavy_lo, heavy_hi) = bounds(Look::Heavy);
        for (look, lo, hi) in [
            (Look::Bolt, bolt_lo, bolt_hi),
            (Look::Heavy, heavy_lo, heavy_hi),
        ] {
            // The muzzle ends where shots and flashes start, and the butt
            // reaches the shoulder like the service rifle's.
            assert!(
                (lo.z - MUZZLE.z).abs() < 0.02,
                "{look:?} muzzle at {}",
                lo.z
            );
            assert!(hi.z > -0.05, "{look:?} butt at {}", hi.z);
            let optic = parts(look)
                .into_iter()
                .filter(|p| p.tone == Tone::Optic)
                .map(|p| p.at.y)
                .fold(f32::MIN, f32::max);
            assert!(
                optic > MUZZLE.y + 0.05,
                "{look:?} has a scope over the bore"
            );
            assert!(
                parts(look)
                    .iter()
                    .any(|p| matches!(p.tone, Tone::Lens | Tone::OliveLens)),
                "{look:?} scope has a lens"
            );
        }
        // Only the M24 has a bolt handle standing out on the right.
        assert!(bolt_hi.x > 0.06, "M24 bolt knob at {}", bolt_hi.x);
        assert!(heavy_hi.x < 0.04, "M82A1 is slab-sided: {}", heavy_hi.x);
        // The M82A1 is the heavier rifle: deeper, with a box magazine below,
        // a wider muzzle brake and a bigger scope.
        assert!(
            heavy_lo.y < bolt_lo.y - 0.03,
            "{} vs {}",
            heavy_lo.y,
            bolt_lo.y
        );
        let muzzle_width = |look| {
            parts(look)
                .iter()
                .filter(|p| p.at.z < -0.75)
                .map(part_bounds)
                .map(|(lo, hi)| hi.x - lo.x)
                .fold(0., f32::max)
        };
        assert!(muzzle_width(Look::Heavy) > 2. * muzzle_width(Look::Bolt));
        assert!(heavy_hi.y > bolt_hi.y, "the M82A1's scope is larger");
        assert!(parts(Look::Midnight).is_empty(), "the Mk12 uses a GLB");
    }

    #[test]
    fn a_soldier_shows_one_rifle_and_it_follows_the_kit() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .init_resource::<Player>()
            .init_resource::<RifleModels>()
            .add_systems(Update, (attach, show).chain());
        let mut holder = |owner, stretch| {
            app.world_mut()
                .spawn(RifleSlot { owner, stretch })
                .with_children(|slot| {
                    for look in [
                        Look::Charcoal,
                        Look::Carbon,
                        Look::Coyote,
                        Look::Midnight,
                        Look::Sopmod,
                        Look::Pistol,
                    ] {
                        slot.spawn(RifleLook { look, owner });
                    }
                })
                .id()
        };
        let mine = holder(Owner::Local, false);
        let dummy = holder(Owner::Fixed, true);
        let shown = |app: &mut App, slot| {
            let world = app.world_mut();
            let mut query = world.query::<(&RifleLook, Option<&Visibility>, &ChildOf)>();
            query
                .iter(world)
                .filter(|(_, v, parent)| {
                    parent.parent() == slot && v.is_none_or(|v| *v != Visibility::Hidden)
                })
                .map(|(r, _, _)| r.look)
                .collect::<Vec<_>>()
        };
        for (rifle, look) in [
            (RifleVariant::SniperBolt, Look::Bolt),
            (RifleVariant::SniperHeavy, Look::Heavy),
            (RifleVariant::Carbine, Look::Coyote),
            (RifleVariant::Marksman, Look::Midnight),
            (RifleVariant::Suppressed, Look::Sopmod),
            (RifleVariant::Service, Look::Charcoal),
        ] {
            let mut player = app.world_mut().resource_mut::<Player>();
            player.rifle = rifle;
            player.slot = WeaponSlot::Rifle;
            app.update();
            assert_eq!(shown(&mut app, mine), [look], "{rifle:?}");
            app.world_mut().resource_mut::<Player>().slot = WeaponSlot::Pistol;
            app.update();
            assert_eq!(shown(&mut app, mine), [Look::Pistol], "{rifle:?}");
            for slot in [
                WeaponSlot::Frag,
                WeaponSlot::Smoke,
                WeaponSlot::Sensor,
                WeaponSlot::Binoculars,
            ] {
                app.world_mut().resource_mut::<Player>().slot = slot;
                app.update();
                assert!(shown(&mut app, mine).is_empty(), "{slot:?} with {rifle:?}");
                assert_eq!(shown(&mut app, dummy), [Look::Charcoal]);
            }
        }
        app.world_mut().resource_mut::<Player>().role = UnitRole::Grenadier;
        for slot in [
            crate::sim::WeaponSlot::Rifle,
            crate::sim::WeaponSlot::Launcher,
        ] {
            app.world_mut().resource_mut::<Player>().slot = slot;
            app.update();
            assert_eq!(shown(&mut app, mine), [Look::Carbon]);
        }

        // Each sniper look is built once per slot, and a third-person one is
        // stretched to its rifle's barrel.
        let world = app.world_mut();
        let mut query = world.query::<(&RifleLook, &Transform, &Children, &ChildOf)>();
        let mut built = 0;
        for (rifle, transform, children, parent) in query.iter(world) {
            let stretch = if parent.parent() == dummy {
                rifle.look.rifle().specs().barrel_scale
            } else {
                1.
            };
            assert_eq!(transform.scale.z, stretch, "{rifle:?}");
            let finishes: std::collections::HashSet<_> =
                frame(rifle.look).iter().map(|part| part.tone).collect();
            let bolts = usize::from(!bolt(rifle.look).is_empty());
            assert_eq!(
                children.len(),
                finishes.len() + bolts + usize::from(rifle.look == Look::Heavy)
            );
            built += 1;
        }
        assert_eq!(built, 4, "two sniper looks in each of two slots");
    }

    #[test]
    fn the_m24_works_its_bolt_between_shots_in_its_own_hands_only() {
        // Closed at the shot and once chambered; the handle lifts before the
        // bolt slides and comes down only after it is home.
        assert_eq!(bolt_stroke(0.), (0., 0.));
        assert_eq!(bolt_stroke(1.), (0., 0.));
        let (lift, slide) = bolt_stroke(0.17);
        assert!(lift > 1. && slide == 0., "lifted, not yet drawn");
        let (lift, slide) = bolt_stroke(0.35);
        assert!(lift > 1. && slide > 0.08, "drawn back by the first stroke");
        let (lift, slide) = bolt_stroke(0.6);
        assert!(lift > 1. && slide == 0., "home by the second stroke");

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .init_resource::<Player>()
            .init_resource::<RifleModels>()
            .add_systems(Update, (attach, show, work_bolts).chain());
        for owner in [Owner::Local, Owner::Fixed] {
            app.world_mut().spawn(RifleSlot {
                owner,
                stretch: false,
            });
        }
        let bolts = |app: &mut App| {
            let world = app.world_mut();
            let mut query = world.query::<(&BoltHandle, &Transform, &Children)>();
            query
                .iter(world)
                .map(|(bolt, pose, children)| (bolt.owner, *pose, children.len()))
                .collect::<Vec<_>>()
        };
        let mut player = app.world_mut().resource_mut::<Player>();
        player.rifle = RifleVariant::SniperBolt;
        player.slot = crate::sim::WeaponSlot::Rifle;
        player.cooldown = 0.65 * RifleVariant::SniperBolt.specs().cooldown;
        app.update();
        let posed = bolts(&mut app);
        assert_eq!(posed.len(), 2, "only the M24 look has a moving bolt");
        for (owner, pose, solids) in &posed {
            assert_eq!(*solids, 1, "handle and knob share the bolt's metal");
            if *owner == Owner::Local {
                assert!((pose.translation.z - BOLT_PIVOT.z - 0.085).abs() < 0.005);
                assert!(pose.rotation.angle_between(Quat::IDENTITY) > 1.);
            } else {
                assert_eq!(pose.translation, BOLT_PIVOT, "a range dummy never fires");
            }
        }
        app.world_mut().resource_mut::<Player>().cooldown = 0.;
        app.update();
        for (_, pose, _) in bolts(&mut app) {
            assert_eq!(
                (pose.translation, pose.rotation),
                (BOLT_PIVOT, Quat::IDENTITY)
            );
        }
        // A semi-automatic rifle cycles itself.
        let mut player = app.world_mut().resource_mut::<Player>();
        player.rifle = RifleVariant::SniperHeavy;
        player.cooldown = 0.5 * RifleVariant::SniperHeavy.specs().cooldown;
        assert_eq!(cycle(&player, 0.), None);
    }
}
