//! Rifle model selection. The M16A4 and Mk12 have distinct GLBs, while the
//! M4A1 uses the original modular GLB. The M24 SWS and M82A1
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
use crate::sim::RifleVariant;
use std::f32::consts::FRAC_PI_2;

/// Which model a rifle shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// The charcoal M16A4 with its raised carry handle.
    Charcoal,
    /// The Mk12 with its midnight steel finish and long optic.
    Midnight,
    /// The original carbine model.
    Standard,
    /// The M24 SWS.
    Bolt,
    /// The M82A1.
    Heavy,
}

impl Look {
    pub const SNIPERS: [Look; 2] = [Look::Bolt, Look::Heavy];

    pub fn of(rifle: RifleVariant) -> Self {
        match rifle {
            RifleVariant::SniperBolt => Self::Bolt,
            RifleVariant::SniperHeavy => Self::Heavy,
            RifleVariant::Service => Self::Charcoal,
            RifleVariant::Carbine => Self::Standard,
            RifleVariant::Marksman => Self::Midnight,
        }
    }

    /// The look for the weapon a scoreboard row names, as in `M24 SWS`.
    pub fn of_label(label: &str) -> Self {
        RifleVariant::parse(label).map_or(Self::Charcoal, Self::of)
    }

    fn rifle(self) -> RifleVariant {
        match self {
            Self::Charcoal => RifleVariant::Service,
            Self::Standard => RifleVariant::Carbine,
            Self::Midnight => RifleVariant::Marksman,
            Self::Bolt => RifleVariant::SniperBolt,
            Self::Heavy => RifleVariant::SniperHeavy,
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

/// The look an owner's rifle shows. `local` is the player's rifle and
/// `weapon` names a remote soldier's weapon from the scoreboard.
pub fn wanted<'a>(
    owner: Owner,
    local: RifleVariant,
    weapon: impl Fn(u64) -> Option<&'a str>,
) -> Look {
    match owner {
        Owner::Local => Look::of(local),
        Owner::Remote(id) => weapon(id).map_or(Look::Charcoal, Look::of_label),
        Owner::Fixed => Look::Charcoal,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Block(Vec3),
    /// A cylinder along the rifle's length (-Z), unless turned.
    Tube {
        radius: f32,
        length: f32,
    },
    Ball(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Blued or parkerized steel.
    Metal,
    /// The M24's olive composite stock.
    Stock,
    /// The M82A1's dark grey receiver.
    Body,
    /// Scopes and their rings.
    Optic,
    /// Recoil pads, grips and dark openings.
    Rubber,
    /// The front of a scope.
    Lens,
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

/// A scope on the sight line: tube, objective and ocular bells, turrets,
/// rings and the lens. `y` is the tube's axis height and `scale` its size.
fn scope(y: f32, scale: f32, rings: [f32; 2]) -> Vec<Part> {
    use Tone::*;
    let s = scale;
    let mut parts = vec![
        tube(0.0135 * s, 0.27, [0., y, -0.39], Optic),
        tube(0.022 * s, 0.075, [0., y, -0.56], Optic),
        tube(0.0195 * s, 0.002, [0., y, -0.598], Lens),
        tube(0.018 * s, 0.05, [0., y, -0.245], Optic),
        upright(0.0095 * s, 0.026 * s, [0., y + 0.02 * s, -0.39], Optic),
        across(0.0095 * s, 0.026 * s, [0.02 * s, y, -0.39], Optic),
    ];
    for z in rings {
        parts.push(block([0.026, 0.03, 0.016], [0., y - 0.022, z], Optic));
    }
    parts
}

/// The solids a look is built from. The modular looks use glTF scenes.
pub fn parts(look: Look) -> Vec<Part> {
    use Tone::*;
    match look {
        Look::Charcoal | Look::Midnight | Look::Standard => vec![],
        Look::Bolt => {
            let mut parts = vec![
                // Composite stock: butt, cheek, wrist, action bed and forend.
                block([0.044, 0.105, 0.2], [0., -0.112, -0.16], Stock),
                block([0.046, 0.11, 0.02], [0., -0.112, -0.05], Rubber),
                block([0.04, 0.022, 0.14], [0., -0.05, -0.17], Stock),
                block([0.038, 0.075, 0.08], [0., -0.11, -0.29], Stock),
                block([0.036, 0.05, 0.05], [0., -0.155, -0.282], Stock),
                block([0.05, 0.05, 0.16], [0., -0.1, -0.4], Stock),
                block([0.048, 0.045, 0.2], [0., -0.098, -0.57], Stock),
                // Trigger guard and floorplate under the action.
                block([0.02, 0.012, 0.08], [0., -0.13, -0.37], Metal),
                // Round receiver, bolt shroud and the free-floated barrel.
                tube(0.017, 0.21, [0., -0.07, -0.385], Metal),
                tube(0.012, 0.03, [0., -0.07, -0.27], Metal),
                tube(0.011, 0.31, [0., -0.075, -0.625], Metal),
                tube(0.0125, 0.012, [0., -0.075, -0.774], Metal),
                // Bolt handle and knob on the right.
                across(0.0045, 0.05, [0.035, -0.07, -0.31], Metal),
                Part {
                    shape: Shape::Ball(0.009),
                    at: vec3(0.062, -0.074, -0.31),
                    turn: Quat::IDENTITY,
                    tone: Metal,
                },
            ];
            parts.extend(scope(-0.012, 1., [-0.33, -0.45]));
            parts
        }
        Look::Heavy => {
            let mut parts = vec![
                // Slab upper receiver, perforated jacket and lower receiver.
                block([0.05, 0.062, 0.4], [0., -0.062, -0.4], Body),
                block([0.044, 0.05, 0.1], [0., -0.07, -0.65], Body),
                block([0.046, 0.05, 0.24], [0., -0.115, -0.33], Body),
                // Buttstock, recoil pad and cheek rest.
                block([0.046, 0.09, 0.14], [0., -0.085, -0.13], Body),
                block([0.05, 0.105, 0.03], [0., -0.085, -0.045], Rubber),
                block([0.04, 0.018, 0.1], [0., -0.032, -0.14], Rubber),
                // Pistol grip, trigger guard and the straight box magazine.
                Part {
                    turn: Quat::from_rotation_x(0.25),
                    ..block([0.03, 0.075, 0.038], [0., -0.165, -0.27], Rubber)
                },
                block([0.012, 0.03, 0.06], [0., -0.15, -0.32], Metal),
                block([0.036, 0.095, 0.07], [0., -0.175, -0.4], Body),
                // Barrel and the wide two-port muzzle brake.
                tube(0.013, 0.05, [0., -0.075, -0.72], Metal),
                block([0.058, 0.034, 0.05], [0., -0.075, -0.77], Metal),
                block([0.06, 0.02, 0.008], [0., -0.075, -0.762], Rubber),
                block([0.06, 0.02, 0.008], [0., -0.075, -0.778], Rubber),
                // Carry handle over the jacket.
                block([0.012, 0.03, 0.012], [0., -0.03, -0.64], Metal),
                block([0.012, 0.03, 0.012], [0., -0.03, -0.7], Metal),
                block([0.012, 0.01, 0.072], [0., -0.012, -0.67], Metal),
                // Bipod yoke and legs, folded forward under the barrel.
                block([0.06, 0.015, 0.02], [0., -0.1, -0.6], Metal),
                tube(0.006, 0.18, [-0.022, -0.1, -0.69], Metal),
                tube(0.006, 0.18, [0.022, -0.1, -0.69], Metal),
                // Scope rail.
                block([0.024, 0.012, 0.34], [0., -0.026, -0.4], Metal),
            ];
            // Jacket perforations, through both sides.
            for z in [-0.625, -0.65, -0.675] {
                parts.push(block([0.046, 0.016, 0.018], [0., -0.068, z], Rubber));
            }
            parts.extend(scope(0.012, 1.2, [-0.33, -0.47]));
            parts
        }
    }
}

fn material(tone: Tone) -> StandardMaterial {
    let (rgb, metallic, roughness) = match tone {
        Tone::Metal => (0x26292c, 0.6, 0.45),
        Tone::Stock => (0x4a4f3a, 0., 0.8),
        Tone::Body => (0x2b2d2f, 0.3, 0.6),
        Tone::Optic => (0x151617, 0.4, 0.35),
        Tone::Rubber => (0x111111, 0., 0.95),
        Tone::Lens => (0x1b2a3a, 0.2, 0.1),
    };
    StandardMaterial {
        base_color: scene::color(rgb),
        metallic,
        perceptual_roughness: roughness,
        ..default()
    }
}

fn mesh(shape: Shape) -> Mesh {
    match shape {
        Shape::Block(size) => Cuboid::from_size(size).into(),
        Shape::Tube { radius, length } => Cylinder::new(radius, length).into(),
        Shape::Ball(radius) => Sphere::new(radius).into(),
    }
}

/// The solids of one look, ready to spawn.
type Solids = Vec<(Handle<Mesh>, Handle<StandardMaterial>, Transform)>;

/// The meshes and materials of every sniper look, made once.
#[derive(Resource)]
pub struct RifleModels {
    looks: Vec<(Look, Solids)>,
}

impl FromWorld for RifleModels {
    fn from_world(world: &mut World) -> Self {
        let mut tones = vec![];
        let mut looks = vec![];
        world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
            let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
            for look in Look::SNIPERS {
                let parts = parts(look)
                    .into_iter()
                    .map(|part| {
                        let material = match tones.iter().find(|(t, _)| *t == part.tone) {
                            Some((_, handle)) => Handle::clone(handle),
                            None => {
                                let handle = materials.add(material(part.tone));
                                tones.push((part.tone, handle.clone()));
                                handle
                            }
                        };
                        // Bevy's cylinders stand along +Y; lay tubes along Z.
                        let lay = match part.shape {
                            Shape::Tube { .. } => Quat::from_rotation_x(FRAC_PI_2),
                            _ => Quat::IDENTITY,
                        };
                        let pose =
                            Transform::from_translation(part.at).with_rotation(part.turn * lay);
                        (meshes.add(mesh(part.shape)), material, pose)
                    })
                    .collect();
                looks.push((look, parts));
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
            for (look, parts) in &models.looks {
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
                    for (mesh, material, pose) in parts {
                        model.spawn((
                            Mesh3d(mesh.clone()),
                            MeshMaterial3d(material.clone()),
                            *pose,
                        ));
                    }
                });
            }
        });
    }
}

/// Shows each soldier's rifle in the look of the weapon they carry.
pub fn show(
    link: Option<Res<net::Client>>,
    p: Res<Player>,
    mut looks: Query<(&RifleLook, &mut Visibility)>,
) {
    let scores = link.as_ref().map_or(&[][..], |l| l.scores());
    let weapon = |id| {
        scores
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.weapon.as_str())
    };
    for (rifle, mut visibility) in &mut looks {
        visibility.set_if_neq(if wanted(rifle.owner, p.rifle, weapon) == rifle.look {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::MUZZLE;

    /// The extent of a look's solids, ignoring their turns.
    fn bounds(look: Look) -> (Vec3, Vec3) {
        parts(look).iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), part| {
                let half = match part.shape {
                    Shape::Block(size) => size / 2.,
                    Shape::Tube { radius, length } => part.turn * vec3(radius, radius, length / 2.),
                    Shape::Ball(radius) => Vec3::splat(radius),
                }
                .abs();
                (lo.min(part.at - half), hi.max(part.at + half))
            },
        )
    }

    #[test]
    fn each_rifle_shows_its_own_look_on_its_own_soldier() {
        assert_eq!(Look::of(RifleVariant::SniperBolt), Look::Bolt);
        assert_eq!(Look::of(RifleVariant::SniperHeavy), Look::Heavy);
        assert_eq!(Look::of(RifleVariant::Service), Look::Charcoal);
        assert_eq!(Look::of(RifleVariant::Carbine), Look::Standard);
        assert_eq!(Look::of(RifleVariant::Marksman), Look::Midnight);
        for look in [
            Look::Charcoal,
            Look::Midnight,
            Look::Standard,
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
            _ => None,
        };
        let local = RifleVariant::SniperBolt;
        assert_eq!(wanted(Owner::Local, local, board), Look::Bolt);
        assert_eq!(wanted(Owner::Remote(4), local, board), Look::Heavy);
        assert_eq!(wanted(Owner::Remote(7), local, board), Look::Bolt);
        assert_eq!(wanted(Owner::Remote(9), local, board), Look::Standard);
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
                parts(look).iter().any(|p| p.tone == Tone::Lens),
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
                .map(|p| match p.shape {
                    Shape::Block(size) => size.x,
                    Shape::Tube { radius, .. } => 2. * radius,
                    Shape::Ball(radius) => 2. * radius,
                })
                .fold(0., f32::max)
        };
        assert!(muzzle_width(Look::Heavy) > 2. * muzzle_width(Look::Bolt));
        assert!(heavy_hi.y > bolt_hi.y, "the M82A1's scope is larger");
        assert!(
            parts(Look::Standard).is_empty(),
            "the GLB is the standard rifle"
        );
    }

    #[test]
    fn a_soldier_shows_one_rifle_and_it_follows_the_kit() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_resource::<Player>()
            .init_resource::<RifleModels>()
            .add_systems(Update, (attach, show).chain());
        let mut holder = |owner, stretch| {
            app.world_mut()
                .spawn(RifleSlot { owner, stretch })
                .with_children(|slot| {
                    for look in [Look::Charcoal, Look::Midnight, Look::Standard] {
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
            (RifleVariant::Carbine, Look::Standard),
            (RifleVariant::Marksman, Look::Midnight),
            (RifleVariant::Service, Look::Charcoal),
        ] {
            app.world_mut().resource_mut::<Player>().rifle = rifle;
            app.update();
            assert_eq!(shown(&mut app, mine), [look], "{rifle:?}");
            assert_eq!(shown(&mut app, dummy), [Look::Charcoal]);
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
            assert_eq!(children.len(), parts(rifle.look).len());
            built += 1;
        }
        assert_eq!(built, 4, "two sniper looks in each of two slots");
    }
}
