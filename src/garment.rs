//! The soldier's uniform material, hair, ghillie strips and swinging webbing.
//! The skinned body in `skin.rs` wears the uniform.
use super::*;
use bevy::image::{
    ImageAddressMode::Repeat, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor,
};

/// Profile of the head or vest scene sharing this joint.
#[derive(Component)]
pub(super) struct Outfit(pub usize);

#[derive(Resource)]
pub(super) struct Wardrobe {
    legs: Handle<Mesh>,
    leg_guides: Vec<strand::Guide>,
    leg_bind: Handle<bevy::mesh::skinning::SkinnedMeshInverseBindposes>,
    trousers: Handle<StandardMaterial>,
    hood: Handle<Mesh>,
    hood_guides: Vec<strand::Guide>,
    cape_guides: Vec<strand::Guide>,
    hood_shell: Handle<Mesh>,
    cape: Handle<Mesh>,
    /// The woven cape the cape strips are tied onto, skinned like them to
    /// the chest, the seat and the two halves of the hem.
    cape_shell: Handle<Mesh>,
    cape_bind: Handle<bevy::mesh::skinning::SkinnedMeshInverseBindposes>,
    strap: Handle<Mesh>,
    whip: Handle<Mesh>,
    whip_bind: Handle<bevy::mesh::skinning::SkinnedMeshInverseBindposes>,
    /// The whip's spring and the mount that holds it on the radio.
    gooseneck: Handle<Mesh>,
    mount: Handle<Mesh>,
    black: Handle<StandardMaterial>,
    brown: StandardMaterial,
    /// Jute strips that sway one by one, shared only to warm the pipeline.
    strips: Handle<Strips>,
    pub(super) uniforms: Vec<Handle<StandardMaterial>>,
    cloth: Handle<StandardMaterial>,
    knit: Handle<StandardMaterial>,
    pub(super) necks: Vec<Handle<StandardMaterial>>,
    collared: Vec<Handle<StandardMaterial>>,
}

/// The painted eye openings on the veteran's face texture, in UV: centre and
/// half size of each.
#[cfg(test)]
const VETERAN_EYES: [(Vec2, Vec2); 2] = [
    (vec2(0.4282, 0.2807), vec2(0.0303, 0.0080)),
    (vec2(0.5758, 0.2807), vec2(0.0303, 0.0080)),
];

/// Skin shading shared by the scanned faces and the neck below them.
fn skin_shading(mat: &mut StandardMaterial) {
    // Approximate thin-tissue backlighting without a screen-space blur.
    mat.diffuse_transmission = 0.12;
    mat.perceptual_roughness = 0.63;
    mat.reflectance = 0.32;
}

impl FromWorld for Wardrobe {
    fn from_world(world: &mut World) -> Self {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let hood_strips = hood_strips();
        let cape_strips = cape_strips();
        let leg_strips = strand_legs::strips();
        let legs = meshes.add(strand_legs::mesh(&leg_strips));
        let hood = meshes.add(strip_mesh(&hood_strips));
        let hood_shell = meshes.add(hood_shell());
        let cape = meshes.add(skin_cape(strip_mesh(&cape_strips)));
        let cape_shell = meshes.add(skin_cape(cape_shell()));
        let strap = meshes.add(Cuboid::new(0.027, 0.156, 0.005));
        let whip = meshes.add(spring_chain::whip_mesh());
        let gooseneck = meshes.add(lathe(&gooseneck_rings(), 10));
        let mount = meshes.add(Cylinder::new(0.019, 0.042));
        let leg_bind = world
            .resource_mut::<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>()
            .add(strand_legs::bind());
        let whip_bind = world
            .resource_mut::<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>()
            .add(spring_chain::whip_bind());
        let cape_bind = world
            .resource_mut::<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>()
            .add(bevy::mesh::skinning::SkinnedMeshInverseBindposes::from(
                vec![Mat4::from_translation(-crate::skeleton::PELVIS); CAPE_BONES],
            ));
        let black = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::srgb(0.03, 0.03, 0.028),
                perceptual_roughness: 0.55,
                ..default()
            });
        // A light olive knit: under the chin it is in his shade, and a
        // darker one read there as a black band.
        let knit = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::srgb(0.59, 0.57, 0.42),
                cull_mode: None,
                double_sided: true,
                perceptual_roughness: 0.97,
                ..default()
            });
        let yarn = world.resource_mut::<Assets<Image>>().add(jute_yarn());
        let mut ribbon = strip_material();
        ribbon.base.base_color_texture = Some(yarn);
        ribbon.base.base_color_channel = bevy::mesh::UvChannel::Uv1;
        let strips = world.resource_mut::<Assets<Strips>>().add(ribbon);
        let (normal, orm) = relief(
            &mut world.resource_mut::<Assets<Image>>(),
            include_bytes!("../assets/kit/twill-normal.png"),
            include_bytes!("../assets/kit/twill-orm.png"),
        );
        let net = world.resource_mut::<Assets<Image>>().add(jute_net());
        let brown = StandardMaterial {
            base_color_texture: Some(net),
            normal_map_texture: Some(normal.clone()),
            occlusion_texture: Some(orm.clone()),
            cull_mode: None,
            double_sided: true,
            perceptual_roughness: 0.9,
            ..default()
        };
        let assets = world.resource::<AssetServer>();
        let profiles = world.resource::<Profiles>();
        let [r, g, b] = profiles.all[0].kit.ripstop_srgb;
        let cloth = StandardMaterial {
            base_color: Color::srgb(r, g, b),
            base_color_texture: Some(
                assets
                    .load_builder()
                    .with_settings(|s: &mut ImageLoaderSettings| {
                        s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                            address_mode_u: Repeat,
                            address_mode_v: Repeat,
                            ..default()
                        });
                    })
                    .load("kit/field-ripstop.png"),
            ),
            normal_map_texture: Some(normal),
            occlusion_texture: Some(orm.clone()),
            metallic_roughness_texture: Some(orm),
            perceptual_roughness: 0.96,
            ..default()
        };
        let burlap = world
            .resource_mut::<Assets<Image>>()
            .add(strand_legs::burlap());
        let trousers = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color_texture: Some(burlap),
                uv_transform: bevy::math::Affine2::from_scale(Vec2::splat(0.25)),
                ..cloth.clone()
            });
        let mut uniforms = Vec::new();
        let mut necks = Vec::new();
        let mut collared = Vec::new();
        world.resource_scope(|world, mut materials: Mut<Assets<StandardMaterial>>| {
            let profiles = &world.resource::<Profiles>().all;
            for (i, p) in profiles.iter().enumerate() {
                let rgb = p.kit.ripstop_srgb;
                let [r, g, b] = rgb;
                let uniform = match profiles[..i].iter().position(|q| q.kit.ripstop_srgb == rgb) {
                    Some(j) => Handle::clone(&uniforms[j]),
                    None => materials.add(StandardMaterial {
                        base_color: Color::srgb(r, g, b),
                        ..cloth.clone()
                    }),
                };
                uniforms.push(uniform);
                let [r, g, b] = p.head.neck_linear;
                let mut neck = StandardMaterial {
                    base_color: Color::linear_rgb(r, g, b),
                    ..default()
                };
                skin_shading(&mut neck);
                let neck = materials.add(neck);
                if p.kit.knit_collar {
                    collared.push(neck.clone());
                }
                necks.push(neck);
            }
        });
        let cloth = uniforms[0].clone();
        Self {
            legs,
            leg_guides: strand::guides(&leg_strips, false),
            leg_bind,
            trousers,
            hood,
            hood_guides: strand::guides(&hood_strips, false),
            cape_guides: strand::guides(&cape_strips, true),
            hood_shell,
            cape,
            cape_shell,
            cape_bind,
            strap,
            whip,
            whip_bind,
            gooseneck,
            mount,
            black,
            brown,
            strips,
            uniforms,
            collared,
            cloth,
            knit,
            necks,
        }
    }
}

pub(super) fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Strips>::default());
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            STRIP_SHADER.id(),
            Shader::from_wesl(include_str!("ghillie.wesl"), "ghillie.wesl"),
        )
        .expect("static shader UUID");
    app.add_systems(
        PostUpdate,
        strand::simulate.after(bevy::transform::TransformSystems::Propagate),
    );
    app.init_resource::<Wardrobe>().add_systems(
        Update,
        (
            detail,
            strand_legs::dress.after(super::skin::pose),
            spring_chain::swing.after(super::skin::pose),
            skin,
            collar_neck,
            pose_cape.after(super::skin::pose),
        ),
    );
}

const STRIP_SHADER: Handle<Shader> =
    bevy::asset::uuid_handle!("3d0c6b52-8f4e-4a1d-b7e9-5c2a91f04d63");

#[path = "strand.rs"]
mod strand;
#[path = "strand_legs.rs"]
mod strand_legs;

// Two world-space offsets per ribbon. Keep each binding within 16 KiB,
// including the previous pose for the motion-vector prepass.
const CONTROLS: usize = 1024;
#[derive(Asset, TypePath, bevy::render::render_resource::AsBindGroup, Clone)]
pub(super) struct StripSway {
    #[uniform(100)]
    current: [Vec4; CONTROLS],
    #[uniform(101)]
    previous: [Vec4; CONTROLS],
    // Posed knots for the two frames share a third 16 KiB binding.
    #[uniform(102)]
    knots: [Vec4; CONTROLS],
}

impl bevy::pbr::MaterialExtension for StripSway {
    fn vertex_shader() -> bevy::shader::ShaderRef {
        STRIP_SHADER.into()
    }
    fn prepass_vertex_shader() -> bevy::shader::ShaderRef {
        STRIP_SHADER.into()
    }
}

pub(super) type Strips = bevy::pbr::ExtendedMaterial<StandardMaterial, StripSway>;

fn strip_material() -> Strips {
    bevy::pbr::ExtendedMaterial {
        base: StandardMaterial {
            cull_mode: None,
            double_sided: true,
            perceptual_roughness: 0.9,
            ..default()
        },
        extension: StripSway {
            current: [Vec4::ZERO; CONTROLS],
            previous: [Vec4::ZERO; CONTROLS],
            knots: [Vec4::ZERO; CONTROLS],
        },
    }
}

fn ghillie_range() -> bevy::camera::visibility::VisibilityRange {
    bevy::camera::visibility::VisibilityRange {
        end_margin: 23.0..25.0,
        ..uniform_range()
    }
}

// A close opponent adds the dithered variant of each uniform material.
impl Wardrobe {
    pub(super) fn prewarm(&self, camera: &mut ChildSpawnerCommands) {
        camera.spawn((
            scene::warmup(self.strap.clone(), self.cloth.clone()),
            uniform_range(),
        ));
        camera.spawn((
            scene::warmup(self.hood.clone(), self.strips.clone()),
            uniform_range(),
        ));
    }
}

impl Wardrobe {
    fn drape(
        &self,
        commands: &mut Commands,
        strips: &mut Assets<Strips>,
        parent: Entity,
        body: Entity,
        mesh: &Handle<Mesh>,
        skin: Option<bevy::mesh::skinning::SkinnedMesh>,
    ) {
        // A shell has its own woven material, but takes the same contact
        // field as its ribbons, including the previous frame for TAA.
        let shell = if *mesh == self.cape {
            Some(&self.cape_shell)
        } else if *mesh == self.hood {
            Some(&self.hood_shell)
        } else {
            None
        };
        let backing = shell.map(|shell| {
            let material = strips.add(Strips {
                base: self.brown.clone(),
                extension: strip_material().extension,
            });
            let mut woven = commands.spawn((
                ChildOf(parent),
                Mesh3d(shell.clone()),
                MeshMaterial3d(material.clone()),
                ghillie_range(),
            ));
            if let Some(skin) = &skin {
                woven.insert((
                    skin.clone(),
                    bevy::camera::visibility::NoAutoAabb,
                    skinned_bounds(),
                ));
            }
            material
        });
        // Each drape owns its spring buffers but shares the same yarn.
        let ribbon = strips.get(&self.strips).unwrap().clone();
        let mut hung = commands.spawn((
            ChildOf(parent),
            strand::Drape::new(body, backing),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(strips.add(ribbon)),
            ghillie_range(),
        ));
        if let Some(skin) = skin {
            hung.insert((skin, bevy::camera::visibility::NoAutoAabb, skinned_bounds()));
        }
    }
}

/// Skinned parts draw wherever their bones take them, so give them bounds
/// that hold the whole soldier in any pose.
fn skinned_bounds() -> bevy::camera::primitives::Aabb {
    bevy::camera::primitives::Aabb::from_min_max(Vec3::splat(-2.), Vec3::splat(2.))
}

fn uniform_range() -> bevy::camera::visibility::VisibilityRange {
    bevy::camera::visibility::VisibilityRange {
        start_margin: 0.0..0.0,
        end_margin: 8.0..10.0,
        use_aabb: false,
    }
}

pub(super) fn relief(
    images: &mut Assets<Image>,
    normal: &[u8],
    orm: &[u8],
) -> (Handle<Image>, Handle<Image>) {
    let mut add = |bytes: &[u8]| {
        let map = image::load_from_memory(bytes)
            .expect("bundled kit map")
            .into_rgba8();
        images.add(surfaces::make_linear_map_image(
            &map,
            map.width(),
            map.height(),
            Repeat,
            Repeat,
        ))
    };
    (add(normal), add(orm))
}

/// A small generator so every machine builds the same strips.
struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16_777_216.
    }

    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.next()
    }

    /// An index into `weights`, chosen in proportion to them.
    fn weighted(&mut self, weights: &[f32]) -> usize {
        let mut left = self.next() * weights.iter().sum::<f32>();
        for (i, w) in weights.iter().enumerate() {
            left -= w;
            if left < 0. {
                return i;
            }
        }
        weights.len() - 1
    }
}

/// Dyed and weathered jute, linear colour: greens, browns and dry straw.
const JUTE: [[f32; 3]; 8] = [
    [0.105, 0.116, 0.049],
    [0.055, 0.077, 0.032],
    [0.072, 0.1, 0.034],
    [0.16, 0.145, 0.075],
    [0.086, 0.081, 0.04],
    [0.112, 0.073, 0.036],
    [0.185, 0.182, 0.108],
    [0.29, 0.245, 0.118],
];
/// How often each jute colour is dyed: mostly green, a little straw.
const JUTE_SHARE: [f32; 8] = [3., 2.5, 2., 2., 1.6, 1.3, 1.1, 0.7];

/// What a strip lies on as it falls.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Lie {
    /// It hangs free.
    Free,
    /// A short knot in one thigh or calf bone’s local frame.
    Leg(usize),
    /// It lies along the observer's hood, then the shoulders, standing off
    /// by its reach, and never across the face opening.
    Hood,
    /// A diagonal overlapping flap, stitched down at its upper edge.
    Pleat,
    /// It falls over the radio pack rather than through it.
    Pack,
    /// It lies along the woven cape, down over the seat and thighs.
    Cape,
}

/// One strip of jute or burlap. It is tied on at `root`, reaches out along
/// `out`, lifts, then falls under its own weight.
#[derive(Clone, Copy, Debug)]
struct Strip {
    root: Vec3,
    out: Vec3,
    reach: f32,
    lift: f32,
    fall: f32,
    drift: f32,
    /// How far it kinks to the side and back along its length.
    bend: f32,
    width: f32,
    twist: f32,
    /// It lies on top of the hood and folds about the vertical.
    flat: bool,
    lie: Lie,
    /// The `JUTE` dye and how light this strip is against it.
    jute: usize,
    value: f32,
}

impl Strip {
    fn side(&self) -> Vec3 {
        vec3(self.out.z, 0., -self.out.x).normalize_or(Vec3::X)
    }

    /// Its middle, `t` from the root (0) to the tip (1).
    fn at(&self, t: f32) -> Vec3 {
        let kink = self.bend * t * (std::f32::consts::PI * (1.45 * t + self.twist)).sin();
        let free = self.root
            + self.out * (self.reach * (2. * t - t * t))
            + self.side() * (self.drift * t + kink)
            + Vec3::Y * (4. * self.lift * t * (1. - t) - self.fall * t * t);
        match self.lie {
            Lie::Free | Lie::Leg(_) => free,
            Lie::Hood | Lie::Pleat => {
                let y = free.y;
                let around = free.x.atan2(free.z - HOOD_AXIS_Z);
                // Strands keep about a centimetre back from the rim.
                // Short tufts stop above the glasses. Let them hang over
                // the brow instead of turning along its horizontal rim.
                let opening = if self.root.y - self.fall > 0.697 {
                    0.
                } else {
                    face_opening(y)
                };
                let gap = std::f32::consts::PI - opening - 0.11;
                // Keep a cheek knot on its sewn side of the opening. A
                // crossing at the atan2 seam would stretch a single edge
                // across the face. Let it curl back along the binding.
                let around = if self.root.z < HOOD_AXIS_Z && self.root.x * free.x < 0. {
                    gap.copysign(self.root.x)
                } else {
                    around.clamp(-gap, gap)
                };
                let off = self.reach * t * (2. - t);
                hood_at(y, around) + vec3(around.sin(), 0., around.cos()) * off
            }
            Lie::Cape => {
                let around = cape_around(free.x, free.y);
                let off = self.reach * t * (2. - t);
                cape_at(free.y, around) + cape_normal(around) * off
            }
            Lie::Pack => {
                // Over the pack the woven cape lies on it; stay on top.
                let cape = cape_depth(free.x, free.y).map_or(0., |z| z + 0.006);
                let back = (pack_back(free.y) + 0.012).max(cape);
                // Round the side of the pack instead of stepping across
                // its corner in the middle of a ribbon.
                let side = ((free.x.abs() - 0.16) / 0.065).clamp(0., 1.);
                // At the lower pack lip, turn the fringe in with the
                // backing. A vertical drop here leaves a second tail.
                if on_dome(self.root) && free.y < 0.20 {
                    let net = cape_at(free.y, cape_around(free.x, free.y));
                    let tuck = ((0.20 - free.y) / 0.025).clamp(0., 1.);
                    let depth = free.z.clamp(net.z + 0.006, net.z + 0.024);
                    return free.with_z(free.z.max(back).lerp(depth, tuck));
                }
                if free.z > 0. && free.z < back {
                    free.with_z(back + (free.z - back) * side * side * (3. - 2. * side))
                } else {
                    free
                }
            }
        }
    }
}

/// How far in front of the neck pivot the observer's hood is centred.
const HOOD_AXIS_Z: f32 = -0.03;
/// The hood, head frame, by height: how far its surface stands from the
/// axis to each side, to the back and to the front. It sits about 2 cm off
/// the skull, comes in under the ears and spreads onto the shoulders;
/// below the skirt the strands lie over the shoulders and the radio pack.
const HOOD_PROFILE: [[f32; 4]; 17] = [
    [0.20, 0.2, 0.33, 0.19],
    [0.32, 0.25, 0.33, 0.19],
    [0.38, 0.24, 0.27, 0.18],
    [0.42, 0.215, 0.21, 0.175],
    [0.46, 0.17, 0.155, 0.16],
    [0.5, 0.12, 0.11, 0.14],
    [0.54, 0.095, 0.095, 0.13],
    [0.58, 0.105, 0.108, 0.135],
    [0.62, 0.115, 0.118, 0.14],
    [0.66, 0.117, 0.122, 0.145],
    [0.7, 0.113, 0.118, 0.15],
    [0.74, 0.103, 0.108, 0.135],
    [0.77, 0.088, 0.093, 0.11],
    [0.795, 0.068, 0.072, 0.082],
    [0.812, 0.047, 0.05, 0.055],
    [0.824, 0.024, 0.026, 0.028],
    [0.83, 0., 0., 0.],
];
const HOOD_TOP: f32 = 0.83;

/// The hood's surface at height `y`, `around` the axis from the back (0)
/// to either side (±π/2) and the front (±π).
fn hood_at(y: f32, around: f32) -> Vec3 {
    let y = y.clamp(HOOD_PROFILE[0][0], HOOD_TOP);
    let i = HOOD_PROFILE
        .windows(2)
        .position(|w| y <= w[1][0])
        .unwrap_or(HOOD_PROFILE.len() - 2);
    let [a, b] = [HOOD_PROFILE[i], HOOD_PROFILE[i + 1]];
    let k = (y - a[0]) / (b[0] - a[0]);
    let [_, side, back, front] = [0, 1, 2, 3].map(|j| a[j] + (b[j] - a[j]) * k);
    let (s, c) = around.sin_cos();
    vec3(
        side * s,
        y,
        HOOD_AXIS_Z + c * if c > 0. { back } else { front },
    )
}

/// Half the angle the face opening spans about the front at height `y`: an
/// oval from the chin to the brow, its rim 1-2 cm outside the glasses.
fn face_opening(y: f32) -> f32 {
    let u = (y - 0.615) / 0.1;
    0.86 * (1. - u.powi(4)).max(0.).sqrt().sqrt()
}

/// Cut the firing side back below the cheek. A closed bib stretches
/// one column of net across the stock as its neighbours part around it.
/// Tuck behind the ear, then widen again at the collar.
fn stock_opening(y: f32) -> f32 {
    1.87 * ((0.69 - y) / 0.106).clamp(0., 1.) - 0.85 * ((0.55 - y) / 0.088).clamp(0., 1.)
}

/// How far the radio pack and vest stand behind the spine, chest frame.
fn pack_back(y: f32) -> f32 {
    const BACK: [[f32; 2]; 8] = [
        [0.12, 0.115],
        [0.17, 0.2],
        [0.2, 0.26],
        [0.36, 0.267],
        [0.4, 0.237],
        [0.44, 0.206],
        [0.48, 0.181],
        [0.52, 0.12],
    ];
    let y = y.clamp(BACK[0][0], BACK[7][0]);
    let i = BACK.windows(2).position(|w| y <= w[1][0]).unwrap_or(6);
    let [a, b] = [BACK[i], BACK[i + 1]];
    a[1] + (b[1] - a[1]) * (y - a[0]) / (b[0] - a[0])
}

/// The cape, chest frame (origin on the hip axis), by height: how far it
/// stands behind the spine down the middle, how far it reaches to each
/// side and how far back it is there. It lies on the radio pack, curves
/// in about 13 cm beneath it onto the seat and hangs 3-5 cm off the seat
/// and the backs of the thighs, wrapping round to their outer sides.
const CAPE_PROFILE: [[f32; 4]; 10] = [
    [-0.32, 0.091, 0.217, -0.006],
    [-0.20, 0.094, 0.205, -0.005],
    [-0.10, 0.108, 0.195, 0.006],
    [-0.02, 0.126, 0.19, 0.],
    [0.04, 0.143, 0.188, 0.015],
    [0.10, 0.174, 0.19, 0.045],
    [0.16, 0.236, 0.196, 0.065],
    [0.20, 0.275, 0.205, 0.09],
    [0.36, 0.28, 0.215, 0.11],
    [0.46, 0.216, 0.205, 0.08],
];
/// How far round from the spine the cape reaches to either side, radians.
const CAPE_AROUND: f32 = 1.35;
/// The cape's bones: the chest joint, the seat, then the left and right
/// halves of the hem.
const CAPE_BONES: usize = 4;

fn cape_row(y: f32) -> [f32; 4] {
    let y = y.clamp(CAPE_PROFILE[0][0], CAPE_PROFILE[CAPE_PROFILE.len() - 1][0]);
    let i = CAPE_PROFILE
        .windows(2)
        .position(|w| y <= w[1][0])
        .unwrap_or(CAPE_PROFILE.len() - 2);
    let [a, b] = [CAPE_PROFILE[i], CAPE_PROFILE[i + 1]];
    let k = (y - a[0]) / (b[0] - a[0]);
    std::array::from_fn(|j| a[j] + (b[j] - a[j]) * k)
}

/// The cape's surface at height `y`, `around` from the spine (0) to the
/// outer side of either thigh (±`CAPE_AROUND`).
fn cape_at(y: f32, around: f32) -> Vec3 {
    let [y, back, half, side] = cape_row(y);
    let around = around.clamp(-CAPE_AROUND, CAPE_AROUND);
    let (s, c) = around.sin_cos();
    // Flat across the back of the pack, rounder over the seat.
    let flat = 0.8 - 0.45 * ((y - 0.08) / 0.08).clamp(0., 1.);
    vec3(half * s, y, side + (back - side) * c.max(0.).powf(flat))
}

/// How far round from the spine a point at `x` across the cape lies.
fn cape_around(x: f32, y: f32) -> f32 {
    let half = cape_row(y)[2];
    (x / half)
        .clamp(-1., 1.)
        .asin()
        .clamp(-CAPE_AROUND, CAPE_AROUND)
}

fn cape_normal(around: f32) -> Vec3 {
    vec3(around.sin(), 0., around.cos().max(0.2)).normalize()
}

/// How far behind the spine the cape is at `x` across and `y` up, where
/// it covers that point.
fn cape_depth(x: f32, y: f32) -> Option<f32> {
    let half = cape_row(y)[2] * CAPE_AROUND.sin();
    (x.abs() < half && y > cape_hem(0.) && y < cape_top(0.))
        .then(|| cape_at(y, cape_around(x, y)).z)
}

/// The cape's upper edge: over the pack's shoulders at the spine, lower
/// at the sides so it passes under the arms.
fn cape_top(around: f32) -> f32 {
    0.44 - 0.2 * (around / CAPE_AROUND).powi(2)
}

/// Raise the middle between the two thigh panels. Stagger the outer
/// scallops so that the trailing edge breaks up in profile.
fn cape_hem(around: f32) -> f32 {
    // Keep the notch wide enough to clear the recovering knee even
    // when the two hem bones shear past one another.
    let middle = (1. - (around / 0.79).powi(2)).max(0.);
    -0.29
        + 0.16 * (around / CAPE_AROUND).powi(2)
        + 0.039 * middle
        + 0.035 * (around * 7.).sin() * (1. - middle)
}

/// How much each cape bone carries a point, chest frame: the chest over
/// the pack, the seat from the belt down, and each half of the hem below
/// the seat, blended across the middle.
fn cape_weights(p: Vec3) -> [f32; CAPE_BONES] {
    let smooth = |t: f32| {
        let t = t.clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    let chest = smooth((p.y - 0.04) / 0.12);
    let hem = (1. - chest) * smooth((-0.02 - p.y) / 0.16);
    let seat = 1. - chest - hem;
    let left = smooth((0.07 - p.x) / 0.14);
    [chest, seat, hem * left, hem * (1. - left)]
}

/// Moves a chest-frame cape mesh into the soldier frame of its bind pose
/// and weights it to the cape bones.
fn skin_cape(mut mesh: Mesh) -> Mesh {
    use bevy::mesh::VertexAttributeValues::{Float32x3, Float32x4, Uint16x4};
    let Some(Float32x3(positions)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) else {
        panic!("cape meshes have positions");
    };
    let weights: Vec<[f32; 4]> = positions
        .iter_mut()
        .map(|p| {
            let at = Vec3::from(*p);
            *p = (at + crate::skeleton::PELVIS).to_array();
            cape_weights(at)
        })
        .collect();
    let joints = vec![[0u16, 1, 2, 3]; weights.len()];
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, Uint16x4(joints));
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, Float32x4(weights));
    mesh
}

/// The woven burlap base of the cape: over the radio pack from under the
/// hood's skirt, in under the pack and down over the seat and the backs of
/// the thighs. Overlapping folds 2-4 cm wide run down it, bunching where
/// it turns in under the pack. Chest frame.
fn cape_shell() -> Mesh {
    const AROUND: usize = 110;
    const ROWS: usize = 56;
    let mut positions = vec![];
    let mut colors = vec![];
    let mut uv = vec![];
    let mut indices = vec![];
    for row in 0..=ROWS {
        let v = row as f32 / ROWS as f32;
        for col in 0..=AROUND {
            let u = col as f32 / AROUND as f32;
            let around = (2. * u - 1.) * CAPE_AROUND;
            let h = |k: usize| ((col * k + 7) * 2_654_435_761 % 1000) as f32 / 1000.;
            // A frayed hem with tongues of 1-4 cm.
            let fray = if h(13) > 0.7 {
                0.03 * h(17)
            } else {
                0.008 * h(5)
            };
            let bottom = cape_hem(around)
                - (fray + 0.012 * (around * 9. + 0.7).sin().max(0.))
                    * (0.12 + around.abs()).min(1.);
            let top = cape_top(around);
            let y = bottom + (top - bottom) * v;
            // Folds 2-4 cm wide and of uneven depth, each lapping over the
            // next like shingles. Over the pack they are pulled down and
            // in from its shoulders; below it they hang straight and
            // wander a little.
            let arc = around * cape_row(y)[2];
            let over = ((y - 0.12) / 0.1).clamp(0., 1.);
            let slant = arc - arc.signum() * over * (0.44 - y) * 0.7;
            let wander = slant / 0.03
                + 0.55 * (slant * 13. + y * 6.).sin()
                + 0.35 * (slant * 29. - y * 4.).sin()
                + 0.8 * y;
            let (k, f) = (wander.floor(), wander.fract());
            let depth = 0.002 + 0.005 * ((k * 12.9898).sin() * 43_758.547).fract().abs();
            let tau = std::f32::consts::TAU;
            let lap = depth * ((f * tau).sin() + 0.35 * (f * 2. * tau).sin());
            // The cloth gathers where it turns in under the pack.
            let under = (1. - ((y - 0.13) / 0.05).abs()).max(0.);
            let gather = 0.005 * under * (y * 120. + around * 3.).sin();
            // Free of the pack, the cloth hangs in deeper, softer folds.
            let hang = ((0.1 - y) / 0.2).clamp(0., 1.);
            let sway = 0.006 * hang * (arc * 24. + 0.4 * (y * 9.).sin()).sin();
            let fold = lap + gather + sway;
            let p = cape_at(y, around) + cape_normal(around) * (fold + 0.002);
            positions.push(p.to_array());
            // The bias shifts where the net gathers into folds.
            uv.push([arc * 9. + 1.8 * fold, y * 9. + 0.036 * wander.sin()]);
            let patch = (p.x * 23.).sin() * (p.y * 19. + p.z * 13.).cos() * 0.5 + 0.5;
            // Darker in the folds' hollows, with the weave's coarse slubs.
            let slub = ((p.x * 211.).sin() * (p.y * 157.).sin() * 0.5 + 0.5).powi(3);
            let grain = 0.5 + 0.4 * slub + fold * 30.;
            let dye = JUTE[1]
                .iter()
                .zip(JUTE[4])
                .map(|(a, b)| a + (b - a) * patch)
                .collect::<Vec<_>>();
            // Abrasion at the bottom of the pack picks out the high
            // threads even in shade. Keep the recesses dark.
            let rub = under * (0.16 + 0.56 * slub + 35. * fold.max(0.));
            let value = 0.68 + 0.26 * grain + hang * (0.25 + 0.32 * grain) + rub;
            colors.push([dye[0] * value, dye[1] * value, dye[2] * value, 1.]);
        }
    }
    let width = AROUND as u32 + 1;
    for row in 0..ROWS as u32 {
        for col in 0..AROUND as u32 {
            let a = row * width + col;
            let b = a + width;
            indices.extend([a, a + 1, b, b, a + 1, b + 1]);
        }
    }
    let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(bevy::mesh::Indices::U32(indices))
        .with_computed_area_weighted_normals();
    mesh.generate_tangents().expect("cape has woven UVs");
    mesh
}

/// How far below its line the hood's hem hangs at column `col`: mostly
/// 1-2 cm, with a longer tongue every few columns.
fn hem(col: usize) -> f32 {
    let h = |k: usize| ((col * k + 11) * 2_654_435_761 % 1000) as f32 / 1000.;
    0.01 + 0.012 * h(7) + if h(13) > 0.65 { 0.05 * h(17) } else { 0. }
}

/// Long warp fibres and uneven cross threads on a 32 x 64 mm swatch.
/// Keep the fine grain in the mip chain so it softens at range.
fn jute_yarn() -> Image {
    let mut rng = Lcg(574);
    // Groups of several warp threads catch the light together. Leave
    // dark seams between them that survive the first few mip levels.
    let mut warp = [0.; 64];
    let mut left = &mut warp[..];
    while !left.is_empty() {
        let n = (rng.range(3., 9.) as usize).min(left.len());
        let shade = rng.range(0.76, 1.1);
        for (i, fibre) in left[..n].iter_mut().enumerate() {
            *fibre = match i {
                0 => 0.17,
                1 => 0.60,
                _ => shade * rng.range(0.78, 1.18),
            };
        }
        left = &mut left[n..];
    }
    let texels = image::RgbaImage::from_fn(64, 128, |x, y| {
        let weft = if (y + 3 * (x / 3 % 2)) % 6 == 0 {
            0.65
        } else {
            1.
        };
        // The plies wander about a millimetre either side of the warp.
        let wave = std::f32::consts::TAU * y as f32 / 128.;
        let lay = std::f32::consts::TAU * x as f32 / 64.;
        let offset = 1.6 * (wave + lay).sin() + 0.8 * (3. * wave - 2. * lay).cos();
        let thread = (x as i32 + offset.round() as i32).rem_euclid(64);
        let nap = warp[thread as usize] * weft * rng.range(0.78, 1.22);
        let c = (255. * nap) as u8;
        image::Rgba([c, c, c, 255])
    });
    surfaces::make_linear_map_image(&texels, 64, 128, Repeat, Repeat)
}

/// Coarse interlaced jute over the twill backing. Keep the gaps dark
/// and opaque so the soldier's head never shows through the net. One
/// repeat spans roughly 11 cm on the cape and 15 cm on the hood.
fn jute_net() -> Image {
    const SIZE: u32 = 256;
    let mut rng = Lcg(573);
    // Hand-tied knots pull both diagonals off line. Interpolate the
    // tension across cell boundaries and wrap at the swatch edges.
    // Z varies the thickness where a ply has worked loose.
    let knots: [[Vec3; 16]; 16] = std::array::from_fn(|_| {
        std::array::from_fn(|_| vec3(rng.range(-0.48, 0.48), rng.range(-0.48, 0.48), rng.next()))
    });
    let texels = image::RgbaImage::from_fn(SIZE, SIZE, |x, y| {
        let u = x as f32 / SIZE as f32;
        let v = y as f32 / SIZE as f32;
        let (i, j) = ((u * 16.) as usize, (v * 16.) as usize);
        let row = |k: usize| knots[k % 16][i].lerp(knots[k % 16][(i + 1) % 16], (u * 16.).fract());
        let pull = row(j).lerp(row(j + 1), (v * 16.).fract());
        let yarn = |along: f32, across: f32, wear: f32| {
            let d = across - across.round();
            let ridge = (1. - d.abs() / (0.13 + 0.23 * wear)).max(0.);
            let twist = (std::f32::consts::TAU * (along * 38. + d + wear)).sin();
            ridge.sqrt() * (0.35 + 0.56 * wear + 0.18 * twist)
        };
        let warp = yarn(v, (u + v) * 12. + pull.x, pull.z);
        let weft = yarn(u, (v - u) * 12. + pull.y, 1. - pull.z);
        let value = (0.30 + warp.max(weft) + 0.2 * warp.min(weft)) * rng.range(0.79, 1.18);
        let c = (255. * value) as u8;
        image::Rgba([c, c, c, 255])
    });
    surfaces::make_linear_map_image(&texels, SIZE, SIZE, Repeat, Repeat)
}

/// The observer's woven hood under the strips: smooth, fitted, with an oval
/// face opening, and dyed in broad patches. Head frame.
fn hood_shell() -> Mesh {
    const AROUND: usize = 112;
    const ROWS: usize = 56;
    // The skirt reaches lower down the back than at the sides and front.
    const NECK: f32 = 0.46;
    const SKIRT_ROWS: usize = 4;
    let mut positions = vec![];
    let mut colors = vec![];
    let mut uv = vec![];
    let mut indices = vec![];
    // Sew a separate panel across the top. Wrapping six repeats of
    // the side cloth into a single point pinched the weave into spokes.
    const CROWN: usize = ROWS - 4;
    let sides = (0..=CROWN).map(|row| (row, false));
    let top = (CROWN..=ROWS).map(|row| (row, true));
    for (row, cap) in sides.chain(top) {
        let start = positions.len() as u32;
        let pole = row == ROWS;
        for col in 0..=if pole { 0 } else { AROUND } {
            let u = col as f32 / AROUND as f32;
            let nominal = (2. * u - 1.) * std::f32::consts::PI;
            let y = if row < SKIRT_ROWS {
                // A hem frayed into tongues of 1-7 cm rather than a cut.
                let bottom = 0.43 - 0.05 * nominal.cos().max(0.) - hem((col / 2) % 56)
                    + 0.022 * (-nominal.cos()).max(0.) * (nominal * 7. + 0.5).sin();
                bottom + (NECK - bottom) * row as f32 / SKIRT_ROWS as f32
            } else {
                let v = (row - SKIRT_ROWS) as f32 / (ROWS - SKIRT_ROWS) as f32;
                NECK + (HOOD_TOP - NECK) * v
            };
            let notch = if u > 0.5 { stock_opening(y) } else { 0. };
            // Ease the cut into its rim. Spreading the brow opening over
            // the entire row pulled a hard horizontal crease above the ear.
            let opening = face_opening(y).max(notch);
            let from_front = std::f32::consts::PI - nominal.abs();
            let ease = (1. - from_front / (opening + 0.65)).max(0.);
            let around = nominal - opening.copysign(nominal) * ease;
            // Bias-cut fabric gathers obliquely at the temple. Fade
            // out at the pole so the crown stays closed.
            let bias = around * 11. + 53. * y + 1.7 * (around * 4. - y * 24.).sin();
            let gather = ((0.56 - y) / 0.12).clamp(0., 1.);
            // Where the skirt lies over the upper chest, in front of the
            // shoulders, it creases in shallow folds about 4 cm apart.
            let chest = ((0.53 - y) / 0.05).clamp(0., 1.) * (-around.cos()).max(0.).sqrt();
            // Broad bias folds between the upper arm and chest fringe.
            // Three to four vertices span a ridge at the neckline.
            let crease = 0.009 * chest * (around * 31. + y * 42. + bias.sin()).sin();
            let fold = (0.009 * gather * (around * 13. + y * 22.).sin()
                + 0.0045 * bias.sin()
                + 0.003 * (around * 16. - y * 38.).sin())
                * ((HOOD_TOP - y) / 0.05).clamp(0., 1.)
                + crease;
            let p = hood_at(y, around) + vec3(around.sin(), 0., around.cos()) * fold;
            positions.push(p.to_array());
            uv.push(if cap {
                [p.x * 7., p.z * 7.]
            } else {
                let warp = around * (3. / std::f32::consts::PI);
                [warp + 1.8 * fold, (y - NECK) * 6. + 0.025 * bias.sin()]
            });
            // Broad dyed patches over a dark weave.
            let patch = (p.x * 31.).sin() * (p.y * 23. + p.z * 17.).cos() * 0.5 + 0.5;
            // The weave's grain, and darker in the folds' hollows.
            let grain = ((col * 7 + row * 13) % 5) as f32 / 5. + fold * 40.;
            let dye = JUTE[1]
                .iter()
                .zip(JUTE[4])
                .map(|(a, b)| a + (b - a) * patch)
                .collect::<Vec<_>>();
            let value = 0.78 + 0.26 * grain + chest * (grain - 0.5) * 0.16 + crease * 14.;
            colors.push([dye[0] * value, dye[1] * value, dye[2] * value, 1.]);
        }
        if row == 0 || (cap && row == CROWN) {
            continue;
        }
        for col in 0..AROUND as u32 {
            let a = start - (AROUND as u32 + 1) + col;
            if pole {
                indices.extend([a, a + 1, start]);
            } else {
                let b = start + col;
                indices.extend([a, a + 1, b, b, a + 1, b + 1]);
            }
        }
    }
    let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(bevy::mesh::Indices::U32(indices))
        .with_computed_area_weighted_normals();
    mesh.generate_tangents().expect("hood has woven UVs");
    mesh
}

/// Follow the jacket/neck seam from make-skinned-soldier.py, including
/// its dip at the throat. Only a narrow rib of undershirt shows above it.
fn collar_top(z: f32) -> f32 {
    1.406 + 0.247 * z + 0.017
}
/// How far the knit stands off the skin.
const COLLAR_LOFT: f32 = 0.007;
/// Over how far from the jacket seam the knit comes out from under it, and
/// how far out from the neck's axis the seam must be: over the shoulders
/// and the chest, not round the neck itself.
const SEAM_TUCK: f32 = 0.025;
const SEAM_OUT: f32 = 0.08;

/// Where the neck meets the jacket: the points of the neck's open edges
/// below the collar line (a closed neck has none).
fn jacket_seam(positions: &[[f32; 3]], indices: &bevy::mesh::Indices) -> Vec<Vec3> {
    let mut edges = std::collections::HashMap::<(usize, usize), u32>::new();
    let all: Vec<_> = indices.iter().collect();
    for t in all.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    edges
        .into_iter()
        .filter(|&(_, n)| n == 1)
        .flat_map(|((a, b), _)| [a, b])
        .map(|i| Vec3::from(positions[i]))
        .filter(|p| p.y < collar_top(p.z) - 0.005 && p.xz().length() > SEAM_OUT)
        .collect()
}

/// The collar as a shell over the lower skinned neck: the same vertices and
/// joint weights lifted off the skin and cut parallel to the jacket opening, so it
/// deforms with the neck.
fn collar_from(neck: &Mesh) -> Option<Mesh> {
    use bevy::mesh::{Indices, VertexAttributeValues::Float32x3};
    let (Some(Float32x3(positions)), Some(Float32x3(normals)), Some(indices)) = (
        neck.attribute(Mesh::ATTRIBUTE_POSITION),
        neck.attribute(Mesh::ATTRIBUTE_NORMAL),
        neck.indices(),
    ) else {
        return None;
    };
    let rim = |i: usize| positions[i][1] >= collar_top(positions[i][2]) - 0.001;
    let seam = jacket_seam(positions, indices);
    let mut lifted = Vec::with_capacity(positions.len());
    let mut lining = Vec::with_capacity(positions.len());
    let mut colors = Vec::with_capacity(positions.len() * 2);
    for (i, (&p, &n)) in positions.iter().zip(normals).enumerate() {
        let p = Vec3::from(p);
        let n = Vec3::from(n);
        // Over the shoulders and chest, where the neck meets the jacket, the knit goes
        // in under it, in its shade, instead of standing off in a flat
        // patch whose edge cuts through the cloth.
        let near = seam
            .iter()
            .map(|s| s.distance(p))
            .fold(f32::INFINITY, f32::min);
        let tuck = (near / SEAM_TUCK).clamp(0., 1.);
        let tuck = tuck * tuck * (3. - 2. * tuck);
        // Roll the binding over the top of the knit, then turn it
        // down inside the neck. The inner edge shares the outer rim's
        // skin weights so the return stays closed during a head turn.
        let loft = if rim(i) {
            COLLAR_LOFT + 0.004
        } else {
            COLLAR_LOFT * (0.15 + 0.85 * tuck)
        };
        // The jacket seam zigzags out onto the shoulders in single
        // triangles. Turn the knit down into the shirt over the last
        // 15 mm instead of carrying the edge out to those points.
        let shoulder = (p.xz() - Vec2::new(0., -0.040)).length();
        let inset = ((shoulder - 0.070) / 0.015).clamp(0., 1.);
        let under = inset * (1. - tuck);
        let outer = p + n * loft - Vec3::Y * (0.008 * under);
        let height = collar_top(outer.z);
        let top = if rim(i) { height } else { outer.y.min(height) };
        lifted.push(outer.with_y(top).to_array());
        let inner = p - n * 0.001;
        lining.push(inner.with_y(collar_top(inner.z) - 0.004).to_array());
        let shade = if rim(i) { 1.18 } else { 0.78 + 0.2 * tuck };
        colors.push([shade, shade, shade, 1.]);
    }
    let count = positions.len() as u32;
    let mut kept = Vec::new();
    let all: Vec<_> = indices.iter().collect();
    for t in all.as_chunks::<3>().0 {
        if t.iter().all(|&i| rim(i)) {
            continue;
        }
        kept.extend(t.iter().map(|&i| i as u32));
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if rim(a) && rim(b) {
                let (a, b) = (a as u32, b as u32);
                kept.extend([b, a, a + count, a + count, b + count, b]);
            }
        }
    }
    let mut collar = neck.clone();
    collar.merge(neck).ok()?;
    lifted.extend(lining);
    colors.resize(lifted.len(), [0.55, 0.55, 0.55, 1.]);
    collar.insert_attribute(Mesh::ATTRIBUTE_POSITION, lifted);
    collar.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    collar.insert_indices(Indices::U32(kept));
    collar.compute_smooth_normals();
    Some(collar)
}

/// How far the collar's rolled edge stands out from the knit, and how far
/// down it turns.
const ROLL_OUT: f32 = 0.010;
const ROLL_DOWN: f32 = 0.011;

/// The collar's upper edge rolled outwards all round the neck: from the
/// knit's top out ROLL_OUT and back down ROLL_DOWN onto the knit, with a
/// shaded seam where it meets it. The same neck vertices and joint weights
/// as `collar_from`, so it turns with the neck; at the sides it runs on
/// round over the shoulders instead of the knit ending on them in a flat
/// patch.
fn collar_roll_from(neck: &Mesh) -> Option<Mesh> {
    use bevy::mesh::{Indices, VertexAttributeValues::Float32x3};
    let (Some(Float32x3(positions)), Some(Float32x3(normals)), Some(indices)) = (
        neck.attribute(Mesh::ATTRIBUTE_POSITION),
        neck.attribute(Mesh::ATTRIBUTE_NORMAL),
        neck.indices(),
    ) else {
        return None;
    };
    let rim = |i: usize| positions[i][1] >= collar_top(positions[i][2]) - 0.001;
    let count = positions.len();
    let mut rings = vec![[0.; 3]; count * 3];
    let mut colors = vec![[0.9, 0.9, 0.9, 1.]; count * 3];
    let mut out = vec![Vec3::X; count];
    for (i, (&p, &n)) in positions.iter().zip(normals).enumerate() {
        let p = Vec3::from(p);
        let n = Vec3::from(n);
        let across = n
            .with_y(0.)
            .normalize_or(p.with_y(0.).normalize_or(Vec3::Z));
        out[i] = across;
        let top = p + n * (COLLAR_LOFT + 0.004);
        let top = top.with_y(collar_top(top.z));
        rings[i] = top.to_array();
        rings[i + count] = (top + across * ROLL_OUT - Vec3::Y * 0.4 * ROLL_DOWN).to_array();
        rings[i + 2 * count] = (top + across * 0.2 * ROLL_OUT - Vec3::Y * ROLL_DOWN).to_array();
        colors[i] = [1.18, 1.18, 1.18, 1.];
        colors[i + 2 * count] = [0.75, 0.75, 0.75, 1.];
    }
    let mut kept: Vec<u32> = Vec::new();
    let all: Vec<_> = indices.iter().collect();
    for t in all.as_chunks::<3>().0 {
        if t.iter().all(|&i| rim(i)) {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            // A seam's coincident twins make no edge.
            if !(rim(a) && rim(b)) || Vec3::from(rings[a]).distance(Vec3::from(rings[b])) < 1e-5 {
                continue;
            }
            for ring in 0..2 {
                let (a0, b0) = (a + ring * count, b + ring * count);
                let (a1, b1) = (a0 + count, b0 + count);
                let [pa, pb, pc] = [a0, b0, a1].map(|i| Vec3::from(rings[i]));
                let facing = (pb - pa).cross(pc - pa).dot(out[a] + out[b]);
                let quad = if facing > 0. {
                    [a0, b0, a1, a1, b0, b1]
                } else {
                    [b0, a0, a1, b0, a1, b1]
                };
                kept.extend(quad.map(|i| i as u32));
            }
        }
    }
    if kept.is_empty() {
        return None;
    }
    let mut roll = neck.clone();
    roll.merge(neck).ok()?;
    roll.merge(neck).ok()?;
    roll.insert_attribute(Mesh::ATTRIBUTE_POSITION, rings);
    roll.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    roll.insert_indices(Indices::U32(kept));
    roll.compute_smooth_normals();
    Some(roll)
}

/// Gives the veteran's bare neck a knit collar that follows it, so no more
/// than the neck itself shows above the open field shirt.
#[allow(clippy::type_complexity)]
fn collar_neck(
    mut commands: Commands,
    necks: Query<
        (
            &Mesh3d,
            &bevy::mesh::skinning::SkinnedMesh,
            &MeshMaterial3d<StandardMaterial>,
            &ChildOf,
            &Transform,
        ),
        Changed<MeshMaterial3d<StandardMaterial>>,
    >,
    kit: Res<Wardrobe>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut made: Local<std::collections::HashMap<AssetId<Mesh>, Vec<Handle<Mesh>>>>,
) {
    for (mesh, skin, material, parent, place) in &necks {
        if !kit.collared.contains(&material.0) {
            continue;
        }
        let pieces = if let Some(done) = made.get(&mesh.id()) {
            done.clone()
        } else {
            let Some(neck) = meshes.get(mesh.id()) else {
                continue;
            };
            let Some(collar) = collar_from(neck) else {
                continue;
            };
            let roll = collar_roll_from(neck);
            let mut pieces = vec![meshes.add(collar)];
            pieces.extend(roll.map(|roll| meshes.add(roll)));
            made.insert(mesh.id(), pieces.clone());
            pieces
        };
        for piece in pieces {
            commands.spawn((
                ChildOf(parent.parent()),
                Mesh3d(piece),
                MeshMaterial3d(kit.knit.clone()),
                skin.clone(),
                *place,
                bevy::camera::visibility::NoAutoAabb,
                bevy::camera::primitives::Aabb::from_min_max(Vec3::splat(-2.), Vec3::splat(2.)),
            ));
        }
    }
}

/// A tuft of strips tied on together: one dye with a few strays, one
/// length class with some spread.
struct Tuft {
    jute: usize,
    length: f32,
}

impl Tuft {
    fn new(rng: &mut Lcg) -> Self {
        // Mostly medium, some short stubs and some long trailing strips.
        let lengths = [0.4, 0.7, 1., 1., 1.3, 1.8, 2.4];
        Self {
            jute: rng.weighted(&JUTE_SHARE),
            length: lengths[(rng.next() * lengths.len() as f32) as usize],
        }
    }

    fn jute(&self, rng: &mut Lcg) -> usize {
        if rng.next() < 0.72 {
            self.jute
        } else {
            rng.weighted(&JUTE_SHARE)
        }
    }
}

/// Clustered strips tied over the observer's hood (#570). They lie along
/// it, longest down the back, and frame the face opening with a short
/// fringe over the brow that stops above the glasses. Head frame.
fn hood_strips() -> Vec<Strip> {
    use std::f32::consts::PI;
    let mut rng = Lcg(570);
    let mut strips = vec![];
    for k in 0..38 {
        let tuft = Tuft::new(&mut rng);
        // The first few cover the brow above the face opening.
        let (high, centre) = if k < 6 {
            (rng.range(0.75, 0.97), PI - rng.range(-0.75, 0.75))
        } else {
            (rng.next().powf(0.8), rng.range(-PI, PI))
        };
        let centre = if centre > PI {
            centre - 2. * PI
        } else {
            centre
        };
        let count = 4 + (rng.next() * 4.) as usize;
        // Tufts beside the face fan out and end at staggered heights, so
        // neighbouring strands never run together like long hair.
        let cheek = k >= 6 && (1.0..2.9).contains(&centre.abs());
        let mut last_end: Option<f32> = None;
        for i in 0..count {
            let y = (0.47 + 0.33 * high + rng.range(-0.025, 0.025)).min(0.81);
            let gap = PI - face_opening(y) - 0.06;
            let around = (centre + rng.range(-0.18, 0.18)).clamp(-gap, gap);
            let root = hood_at(y, around);
            let normal = vec3(around.sin(), 0., around.cos());
            let side = vec3(normal.z, 0., -normal.x);
            let back = around.cos().max(0.);
            // Over the brow, a fringe that ends above the glasses.
            let brow = PI - around.abs() < 0.95 && y > 0.7;
            // From the skull they end at the nape, so the hood shows the
            // neck's taper below the ears; lower down they spread over the
            // collar and shoulders.
            let longest = if brow {
                (y - 0.705).max(0.01)
            } else if y > 0.6 {
                (y - 0.56).max(0.02) + 0.2 * (1. - back)
            } else {
                y - 0.34
            };
            let out =
                (normal + side * rng.range(-0.3, 0.3) + Vec3::Y * rng.range(-0.1, 0.2)).normalize();
            let reach = 0.014 + 0.022 * rng.next();
            let lift = 0.004 + 0.012 * rng.next().powi(3);
            let mut fall = (0.2 * (0.55 + 0.7 * back) * tuft.length * rng.range(0.48, 1.28))
                .min(longest * rng.range(0.7, 1.));
            let mut drift = rng.range(-0.074, 0.074);
            if cheek {
                // About 17 degrees between neighbours, ends 3-5 cm apart.
                let fan = (i as f32 - (count - 1) as f32 / 2.) * 0.3 + drift * 0.5;
                drift = fall * fan.tan();
                if let Some(above) = last_end
                    && (y - fall - above).abs() < 0.03
                {
                    let shorter = y - above - 0.035 - 0.015 * (i % 2) as f32;
                    fall = if shorter > 0.03 {
                        shorter
                    } else {
                        (y - above + 0.035).min(longest)
                    };
                }
                last_end = Some(y - fall);
            }
            // Bind the jaw fringe back under the ear. Long tangential
            // sweeps otherwise project over the stock when the head turns.
            if cheek {
                let sweep = 0.016 + 0.53 * fall;
                drift = drift.clamp(-sweep, sweep);
            }
            let bend = rng.range(0., 0.012);
            let width = 0.003 + rng.next().powi(2) * 0.009;
            let twist = rng.next() - 0.5;
            let jute = tuft.jute(&mut rng);
            // Keep the straw edging off the cheek. Fan the longest pale
            // ends back towards the ear instead of tracing the face rim.
            if cheek && around < -1. && jute >= 6 && drift < 0. && y > 0.56 {
                // Bias the lower fan away from the brow tufts. The rim
                // clamp otherwise draws both along the same curve.
                if drift < -0.065 {
                    drift *= 0.36;
                    fall = (fall - 0.036).max(0.04);
                } else if y < 0.67 && fall > 0.08 {
                    drift += fall * 0.12;
                    fall -= 0.036;
                }
            }
            strips.push(Strip {
                root,
                out,
                reach,
                lift,
                fall,
                drift,
                bend,
                width,
                twist,
                flat: false,
                lie: Lie::Hood,
                jute,
                value: rng.range(0.78, 1.22),
            });
        }
    }
    // Tufts over the temples and cheeks, and hanging from the hem over the
    // chest: 3-8 cm, so neither shows a bare stretch of the woven shell.
    for (count, low, high, from, to, hang) in [
        (7, 0.6, 0.74, 1.45, 2.2, 0.04),
        (8, 0.44, 0.5, 2.0, PI, 0.08),
    ] {
        for _ in 0..count {
            let tuft = Tuft::new(&mut rng);
            let sign = if rng.next() < 0.5 { -1. } else { 1. };
            let centre = sign * rng.range(from, to);
            let y0 = rng.range(low, high);
            let strands = 3 + (rng.next() * 3.) as usize;
            for i in 0..strands {
                let y = y0 + rng.range(-0.015, 0.015);
                let gap = PI - face_opening(y) - 0.08;
                let around = (centre + rng.range(-0.15, 0.15)).clamp(-gap, gap);
                let normal = vec3(around.sin(), 0., around.cos());
                let side = vec3(normal.z, 0., -normal.x);
                let out = (normal + side * rng.range(-0.3, 0.3)).normalize();
                let reach = rng.range(0.018, 0.045);
                let fall = hang * tuft.length.sqrt() * rng.range(0.5, 1.1);
                let drift = rng.range(-0.04, 0.04);
                // Fan the strands of a tuft about 17 degrees apart, and end
                // every other one 3.5 cm lower.
                let fan = (i as f32 - (strands - 1) as f32 / 2.) * 0.3 + drift;
                let end = (y0 - fall).max(0.415) - 0.035 * (i % 2) as f32;
                let fall = (y - end).max(0.02);
                strips.push(Strip {
                    root: hood_at(y, around),
                    out,
                    reach,
                    lift: 0.004,
                    fall,
                    drift: fall * fan.tan(),
                    bend: rng.range(0., 0.01),
                    width: 0.003 + rng.next().powi(2) * 0.009,
                    twist: rng.next() - 0.5,
                    flat: false,
                    lie: Lie::Hood,
                    jute: tuft.jute(&mut rng),
                    value: rng.range(0.78, 1.22),
                });
            }
        }
    }
    // Bias-cut bundles between the knots. Fan neighbouring ends in
    // different directions and tear the broad ends into finer fibres.
    for (row, height) in [0.51, 0.60, 0.675, 0.75, 0.796].into_iter().enumerate() {
        let n = if row == 0 { 24 } else { 12 };
        for j in 0..n {
            let a = ((j as f32 + rng.range(0.25, 0.75)) / n as f32 - 0.5)
                * if row == 0 { 2. * PI } else { 4.3 };
            // Lay the highest folded bands closer together across the
            // exposed back of the hood. The brow has its own tufts.
            let crown = row >= 2;
            let a = match row {
                2 => a * 0.75,
                3 => a * 0.61 + 0.08,
                4 => a * 0.55 - 0.08,
                _ => a,
            };
            let y = height + rng.range(-0.014, 0.014);
            let bias = if (row + j) % 2 == 0 { 1. } else { -1. };
            strips.push(Strip {
                root: hood_at(y, a),
                out: vec3(a.sin(), 0., a.cos()),
                reach: rng.range(0.013, 0.025),
                lift: 0.,
                fall: if crown {
                    // Lay the folds over the join below, clear of the collar.
                    rng.range(0.099, 0.148)
                } else {
                    rng.range(0.061, 0.151) + if row == 0 && j % 2 == 0 { 0.032 } else { 0. }
                },
                drift: bias * rng.range(0.041, 0.075),
                bend: rng.range(0.004, 0.012),
                width: if crown {
                    rng.range(0.007, 0.010)
                } else {
                    rng.range(0.004, 0.007)
                },
                twist: bias * rng.range(0.14, 0.36),
                flat: false,
                lie: Lie::Pleat,
                jute: rng.weighted(&JUTE_SHARE[..6]),
                value: if crown {
                    rng.range(0.88, 1.14)
                } else {
                    rng.range(0.68, 0.96)
                },
            });
        }
    }
    // Tufts over the crown, some standing a little and splaying, so the top
    // of the head has a broken outline that blends into the sides rather
    // than a flat cap or a separate topknot.
    for k in 0..19 {
        let tuft = Tuft::new(&mut rng);
        let upright = rng.next() < 0.45;
        // Crowd the staggered ring towards the temples. The brow
        // and back already have their own rows of overlapping ties.
        let centre = (k as f32 + rng.range(-0.25, 0.25)) * (2. * PI / 19.);
        let centre = centre + 0.21 * (centre.sin() + (2. * centre).sin());
        let height = rng.range(0.775, 0.808);
        for j in 0..3 + (rng.next() * 4.) as usize {
            let angle = centre + rng.range(-0.24, 0.24);
            // Stagger the top two rings around the folded crown seam.
            let y = match j {
                0 => 0.822 + 0.005 * (angle * 5.).sin(),
                2 => 0.815 + 0.006 * (angle * 7.).cos(),
                _ => height,
            };
            let (s, c) = angle.sin_cos();
            let out = vec3(s, 0., c);
            // Mix short broken ends and longer yarn in each knot.
            // Carry the latter down the temples but stop above the
            // glasses on the front of the hood.
            let standing = upright && j % 2 == 1;
            let stop = 0.60 + 0.11 * ((-c - 0.34) / 0.25).clamp(0., 1.);
            let mut strip = Strip {
                root: hood_at(y, angle) - out * 0.004,
                out,
                reach: rng.range(0.018, if standing { 0.043 } else { 0.030 }) * tuft.length.sqrt(),
                lift: if standing {
                    rng.range(0.02, 0.03)
                } else {
                    rng.range(0.004, 0.012)
                },
                fall: if standing {
                    rng.range(0., 0.02)
                } else {
                    let length = if j == 0 { 1.15 } else { tuft.length.sqrt() };
                    (rng.range(0.10, 0.18) * length).min(y - stop)
                },
                drift: rng.range(-0.045, 0.045) * if j == 0 { 0.3 } else { 1. },
                bend: 0.006 * (angle * 7.).sin(),
                width: if standing { 0.002 } else { 0.003 } + rng.next().powi(2) * 0.005,
                twist: rng.next() - 0.5,
                flat: true,
                lie: if standing { Lie::Free } else { Lie::Hood },
                jute: tuft.jute(&mut rng),
                value: rng.range(0.8, 1.25),
            };
            // Carry one tie in each tuft across the crown from the
            // opposite panel. An arc over the seam breaks the radial
            // parting without pulling the high knots into a topknot.
            if j == 0 {
                let bias = strip.twist * 1.65;
                let start = 0.818 + 0.004 * (angle * 5.).sin();
                strip.root = hood_at(start, angle + PI + bias);
                strip.lie = Lie::Free;
                strip.lift = 0.032 + 0.004 * bias;
                strip.reach = 0.14 + 0.017 * (-c).max(0.);
                strip.fall = (strip.fall * 0.78).min(start - stop);
            }
            strips.push(strip);
        }
    }
    // Above the firing hand, keep long hanging ends off the receiver.
    for strip in &mut strips {
        // Move firing-side knots onto the new binding. Carry the
        // direction with each knot so the ends still fan out freely.
        if strip.root.x > 0. && (0.54..0.69).contains(&strip.root.y) {
            let at = strip.root.x.atan2(strip.root.z - HOOD_AXIS_Z);
            let edge = PI - stock_opening(strip.root.y) - 0.11;
            if at > edge {
                let sewn = edge - 0.27 * (at - edge);
                strip.root = hood_at(strip.root.y, sewn);
                strip.out = Quat::from_rotation_y(sewn - at) * strip.out;
            }
        }
        let tip = strip.at(1.);
        if strip.root.x > 0. && strip.root.z < -0.07 && strip.root.y < 0.58 {
            // Keep the bib between the cheek and the stock short enough
            // to fold back without projecting along the barrel.
            strip.reach *= 0.65;
            strip.drift *= 0.65;
            strip.fall = strip.fall.min((strip.root.y - 0.415).max(0.022));
        }
        if tip.z < -0.10 && strip.root.y > 0.54 && strip.jute >= 6 {
            // Reserve the brightest straw for the outer silhouette.
            strip.value *= 0.68;
        }
        if tip.x > 0. && tip.z < -0.14 && tip.y < 0.395 {
            strip.fall = (strip.fall - 0.045).max(0.018);
        }
        // Turn fine ends towards the firing shoulder. Short tufts at the
        // chin cannot be trimmed again without losing their entire fall.
        let end = strip.at(1.);
        if (0.03..0.15).contains(&end.x) && end.z < -0.19 && end.y < 0.43 && strip.width < 0.006 {
            strip.drift -= 0.024;
        }
    }
    strips
}

/// Whether a knot is on the middle or lower back of the radio pack, where
/// the cape's folded groups are tied. Chest frame.
fn on_dome(root: Vec3) -> bool {
    root.x.abs() < 0.19 && root.y < 0.4
}

/// The observer's cape: tufts and burlap patches tied to a net over the
/// shoulders and the upper back, thinning to a ragged hem. Chest frame.
fn cape_strips() -> Vec<Strip> {
    let mut rng = Lcg(571);
    let mut strips = vec![];
    // Where a knot sits on the net: `angle` round from the spine (+Z) to
    // each shoulder (±π/2) and on to its front, `depth` down from the
    // shoulder line.
    // Below the shoulder line the net lies over the radio pack, which
    // stands 27 cm off the spine.
    let knot = |angle: f32, depth: f32| {
        let (s, c) = angle.sin_cos();
        let y = 0.505 + 0.03 * s * s - depth;
        let back = (0.192 + 0.3 * depth).max(pack_back(y) + 0.015);
        // Tuck the shoulder knots into the sleeve cap. Their free
        // ends can still lift as the upper arm moves underneath.
        let shoulder = ((s.abs() - 0.78) / 0.22).clamp(0., 1.);
        let root = vec3(s * (0.22 + 0.04 * s * s + 0.2 * depth), y, c * back)
            - vec3(s * 0.026, 0.036, 0.023) * shoulder;
        (root, vec3(s, 0., c * 0.8).normalize())
    };
    // The hem: deepest down the spine, short over the shoulders, uneven,
    // and no lower than the bottom of the pack the net is tied over.
    let hem = |angle: f32| {
        let back = angle.cos().max(0.);
        0.09 + 0.2 * back.powf(1.5) + 0.035 * (angle * 5.3).sin() + 0.025 * (angle * 11.7).cos()
    };
    for k in 0..46 {
        let tuft = Tuft::new(&mut rng);
        // The first few sit over the top of the radio pack; of the rest,
        // over a third gather on the shoulders.
        let (centre, deep) = if k < 4 {
            (-0.3 + 0.2 * k as f32, 0.3 + 0.12 * (k % 2) as f32)
        } else if rng.next() < 0.38 {
            (rng.range(1.2, 1.85).copysign(rng.next() - 0.5), rng.next())
        } else {
            (rng.range(-1.9, 1.9), rng.next())
        };
        for strand in 0..4 + (rng.next() * 5.) as usize {
            let angle = (centre + rng.range(-0.17, 0.17)).clamp(-1.95, 1.95);
            let depth = (deep + rng.range(-0.12, 0.12)).clamp(0., 1.) * hem(angle);
            let (root, normal) = knot(angle, depth);
            let side = vec3(normal.z, 0., -normal.x);
            // Over the shoulders the strips are short so the arms move freely.
            let shoulder = angle.sin().abs();
            // Down the back a tuft hangs together over the pack.
            let splay = 0.2 + 0.3 * shoulder;
            // Free ends staggered from 8 to 25 cm, kinked, lying over the
            // pack rather than standing off it. On the middle of the pack
            // the folded groups below take their place.
            let strip = Strip {
                root,
                out: (normal + side * rng.range(-splay, splay)).normalize(),
                reach: rng.range(0.008, 0.022),
                lift: 0.003 + 0.012 * rng.next().powi(3) * (1. - shoulder),
                fall: (0.065 * (1. - 0.25 * shoulder) * tuft.length * rng.range(0.7, 1.3))
                    .clamp(0.06, 0.24),
                drift: rng.range(-0.037, 0.037),
                bend: rng.range(0.003, 0.011),
                width: 0.003 + rng.next().powi(2) * 0.011,
                twist: (rng.next() - 0.5) * (1. + 0.42 * shoulder),
                flat: false,
                lie: Lie::Pack,
                jute: tuft.jute(&mut rng),
                value: rng.range(0.78, 1.22),
            };
            // Six strands a tuft at most, within the strip budget.
            if strand < 6 && !on_dome(root) {
                strips.push(strip);
            }
        }
    }
    // Below the pack the strips are tied onto the cape in staggered rows
    // down to mid-thigh. They lie along it and hang past the hem by a few
    // centimetres at most rather than fanning out behind.
    for (count, y_lo, y_hi) in [(12, 0.1, 0.19), (15, -0.02, 0.1), (15, -0.15, -0.02)] {
        for j in 0..count {
            let tuft = Tuft::new(&mut rng);
            let u = (j as f32 + rng.range(0.15, 0.85)) / count as f32;
            let centre = (2. * u - 1.) * (CAPE_AROUND - 0.08);
            let y0 = rng.range(y_lo, y_hi);
            for strand in 0..3 + (rng.next() * 2.) as usize {
                let angle = (centre + rng.range(-0.1, 0.1)).clamp(-1.3, 1.3);
                // Longer tufts hang a few centimetres past the hem.
                let fray = rng.range(0., 0.02) + 0.03 * (tuft.length - 1.).max(0.);
                let split = (1. - (angle / 0.72).powi(2)).max(0.);
                let hem = cape_hem(angle) - fray * (1. - split);
                let y = (y0 + rng.range(-0.025, 0.025)).clamp(hem + 0.045, cape_top(angle) - 0.03);
                // Lap one broad fold in each upper tuft under the pack
                // fringe. Follow the net around the lip into the hollow
                // instead of hanging vertically off the pack.
                let lap = y_lo > 0. && strand == 0 && angle.abs() < 0.86;
                let y = if lap {
                    0.18 + 0.014 * (j as f32 * 2.4).sin()
                } else {
                    y
                };
                let (s, c) = angle.sin_cos();
                let fall = (rng.range(0.1, 0.2) * tuft.length.sqrt())
                    .max(0.06)
                    .min(y - hem);
                // Pull alternating folds off the lower panel. On
                // the curved sides, shorten the normal offset so the
                // cloth remains within 25 mm of the woven backing.
                let outer = y < 0. && strand % 2 == 0;
                let strip = Strip {
                    root: cape_at(y, angle),
                    out: vec3(s, 0., c).normalize(),
                    reach: if lap {
                        rng.range(0.016, 0.020) * c
                    } else if outer {
                        rng.range(0.018, 0.022) * c.max(0.52)
                    } else {
                        rng.range(0.004, 0.012)
                    },
                    lift: 0.002,
                    fall: if lap {
                        y - 0.07 + 0.015 * (j as f32 * 4.).cos()
                    } else if outer {
                        let stagger = 0.043 + 0.013 * (angle * 17.).sin();
                        (fall - stagger).max(0.052).min(fall)
                    } else {
                        fall
                    },
                    // Let the inner tips fall to either side of the notch.
                    drift: rng.range(-0.02, 0.02) + angle.signum() * split * (0.1 * fall),
                    bend: rng.range(0.003, 0.009),
                    width: if lap {
                        rng.range(0.012, 0.018)
                    } else {
                        0.005 + rng.next().powi(2) * 0.011
                    },
                    twist: rng.next() - 0.5,
                    flat: false,
                    lie: Lie::Cape,
                    jute: tuft.jute(&mut rng),
                    value: rng.range(0.74, 1.16) * if lap { 1.25 } else { 1. },
                };
                // Move one end per dense lower tuft to the trousers.
                // Keep the knots and dye sequence on the rest of the cape.
                if strand != 0 || y_lo > 0. || centre.abs() > 1. {
                    strips.push(strip);
                }
            }
        }
    }
    // Burlap patches sewn onto the lower cape.
    for _ in 0..4 {
        let angle = rng.range(-1.2, 1.2);
        let y = rng.range(-0.16, 0.14);
        let (s, c) = angle.sin_cos();
        strips.push(Strip {
            root: cape_at(y, angle),
            out: vec3(s, 0., c).normalize(),
            reach: rng.range(0.004, 0.01),
            lift: 0.002,
            fall: rng.range(0.04, 0.08),
            drift: rng.range(-0.018, 0.018),
            bend: 0.,
            width: rng.range(0.011, 0.019),
            twist: rng.range(-0.04, 0.12),
            flat: false,
            lie: Lie::Cape,
            jute: rng.weighted(&JUTE_SHARE),
            value: rng.range(0.68, 1.0),
        });
    }
    // Over the middle and lower pack, irregular groups of folded strips
    // 8 to 15 cm long, tied in staggered rows so each overlaps the row
    // below and no smooth stretch of cape shows between them.
    let mut rng = Lcg(572);
    for row in 0..3 {
        let count = 7 + row % 2;
        for j in 0..count {
            let tuft = Tuft::new(&mut rng);
            let u = (j as f32 + rng.range(0.2, 0.8)) / count as f32;
            let centre = (2. * u - 1.) * 0.95;
            // The last row laps over the transition to the hanging net.
            let overlap = if row == 2 {
                0.023 + 0.012 * (j as f32 * 2.4).sin()
            } else {
                0.
            };
            let y0 = 0.36 - 0.055 * row as f32 + rng.range(-0.01, 0.01) - overlap;
            for _ in 0..2 + (rng.next() * 3.) as usize {
                let angle = centre + rng.range(-0.09, 0.09);
                let y = y0 + rng.range(-0.012, 0.012);
                let (s, c) = angle.sin_cos();
                let root = cape_at(y, angle);
                strips.push(Strip {
                    root: root.with_z(root.z.max(pack_back(y) + 0.012)),
                    out: vec3(s, 0., c).normalize(),
                    reach: rng.range(0.004, 0.01),
                    lift: 0.002,
                    // Allow for the slant of the net under the pack.
                    fall: rng.range(0.08, if row == 2 { 0.099 } else { 0.140 }),
                    drift: rng.range(-0.025, 0.025),
                    bend: rng.range(0.003, 0.01),
                    width: 0.007 + rng.next().powi(2) * 0.011,
                    twist: rng.next() - 0.5,
                    flat: false,
                    lie: Lie::Pack,
                    jute: tuft.jute(&mut rng),
                    value: rng.range(0.74, 1.16),
                });
            }
        }
    }
    strips
}

/// Each strip as folded, tapering sections, lighter at the tip,
/// shaded smooth across its fold and along its length.
fn strip_mesh(strips: &[Strip]) -> Mesh {
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut along = Vec::new();
    let mut yarn = Vec::new();
    let mut roll = Vec::new();
    let mut indices = Vec::new();
    for (i, strip) in strips.iter().enumerate() {
        // The strip's own phase for the sway shader.
        let phase = (i as f32 * 0.618_034).fract();
        let side = strip.side();
        let fold = if strip.flat { Vec3::Y } else { strip.out };
        // Open the fold earlier on the exposed jute. Each half still
        // rides the same sewn knot and the same two spring controls.
        let panel = strip.lie == Lie::Pleat;
        let shoulder = strip.lie == Lie::Pack && strip.root.x.abs() > 0.19;
        let crown =
            strip.flat || (matches!(strip.lie, Lie::Hood | Lie::Pleat) && strip.root.y > 0.67);
        let rear =
            (strip.lie == Lie::Pack && !shoulder) || (strip.lie == Lie::Cape && strip.bend != 0.);
        // Preserve the width of short trouser ties and sewn patches
        // at range. Their plies only part across the final third.
        let short =
            matches!(strip.lie, Lie::Leg(_)) || (strip.lie == Lie::Cape && strip.bend == 0.);
        let tear = if short {
            3 + (phase * 2.) as usize
        } else {
            1 + (phase * 2.4) as usize
        };
        let ragged = shoulder || matches!(strip.lie, Lie::Leg(_) | Lie::Cape | Lie::Hood);
        let root = strip.at(0.);
        let curl = side * (0.34 + 0.16 * phase);
        let section = |t: f32, w: f32| {
            // Average over a few centimetres of the path to turn
            // smoothly over the edge of the pack. Preserve both ends.
            let span = t.min(1. - t).min(0.18);
            let rib = strip
                .at(t)
                .lerp(strip.at(t - span).midpoint(strip.at(t + span)), 0.48);
            // Reverse the twist partway down the bundle. Rotate the
            // edge about the rib so the strip never widens as it rolls.
            let lay = std::f32::consts::TAU * (phase + t * (0.8 + strip.twist.abs()));
            let turn = strip.twist * (2.4 * t - 1.2) + 0.39 * lay.sin();
            let (s, c) = turn.sin_cos();
            let edge = (side * c + fold * s) * (strip.width * w);
            let slant = if rear {
                // Tear one side back along the fold, without dropping
                // the other below the backing into the stride.
                let cut = strip.fall * (0.055 + 0.19 * strip.twist.abs());
                Vec3::Y * cut.copysign(strip.twist) * t.powi(3)
            } else if panel {
                Vec3::Y * (strip.twist * 0.036 * t)
            } else if ragged {
                // Unequal tails on a diagonal tear. Keep the low edge
                // clear of cuffs on the shorter trouser strips.
                let cut = strip.fall.min(0.1) * (0.04 + 0.12 * phase);
                Vec3::Y * cut.copysign(strip.twist) * t.powi(3)
            } else {
                Vec3::ZERO
            };
            let rib = if rear { rib + slant.abs() } else { rib };
            [
                rib - edge - slant,
                rib + fold * (strip.width * w * 0.42),
                rib + edge + slant,
            ]
        };
        let tip = if rear {
            0.28 + 0.5 * phase
        } else if crown {
            0.22 + 0.52 * strip.twist.abs()
        } else if ragged {
            0.36 + 0.44 * phase
        } else {
            0.34 + 0.12 * phase
        };
        // Sun-bleached fibres stand out against the lower net.
        let fade = match strip.lie {
            Lie::Cape => ((0.18 - strip.root.y) / 0.2).clamp(0., 1.) * (0.2 + 0.65 * phase),
            // Preserve a broken straw edge down each outside seam.
            Lie::Leg(_) if strip.jute >= 6 => 0.6 * (-strip.out.z).max(0.),
            _ => 0.,
        };
        let [r, g, b] = JUTE[strip.jute].map(|c| c * strip.value * (1. + fade));
        for (s, (t, w)) in [
            (0., if panel { 0.82 } else { 0.35 }),
            (0.25, 0.95),
            (0.5, 1.),
            (0.68, 0.92),
            (0.82, 0.82),
            (0.93, 0.72),
            (1., tip),
        ]
        .into_iter()
        .enumerate()
        {
            // Compensate for the weave's average albedo. Keep the
            // tucked root darker than the worn tip.
            let value = (0.62 + 0.38 * t) * 1.34;
            let reach = strip.at(t).distance(root) * if panel { 0.9 } else { 1. };
            let [left, mid, right] = section(t, w);
            let fork = s >= tear;
            let prev_fork = s > tear;
            let base = positions.len() as u32;
            let mut add = |v: Vec3, shade: f32, tilt: f32| {
                roll.push(curl * tilt);
                // The raised plies take the same wear as the backing
                // where they turn in under the lower edge of the pack.
                let rub = if rear {
                    (1. - ((v.y - 0.13) / 0.09).abs()).max(0.) * (0.16 + 0.85 * phase)
                } else {
                    0.
                };
                let value = value * shade * (1. + rub * shade);
                positions.push(v.to_array());
                colors.push([r * value, g * value, b * value, 1.]);
                // Leave a quarter unit clear at either end so compressed UVs
                // cannot round a knot into the neighbouring strip.
                along.push([i as f32 + 0.25 + 0.5 * t, reach]);
                let across = (v - mid).dot(side);
                yarn.push([phase + across / 0.032, phase + reach / 0.064]);
            };
            add(left, 0.74, -1.);
            if fork {
                let split = 0.15 + (0.19 + 0.32 * phase) * t;
                add(mid.lerp(left, split), 1.08, 1.);
                add(mid.lerp(right, split), 0.92, -1.);
            } else {
                add(mid, 1.12, 0.);
            }
            add(right, 0.86, 1.);
            if s > 0 {
                let last = base - 3 - u32::from(prev_fork);
                for k in 0..2 {
                    let a = last + k * (1 + u32::from(prev_fork));
                    let b = base + k * (1 + u32::from(fork));
                    indices.extend([a, b, a + 1, a + 1, b, b + 1]);
                }
            }
        }
    }
    let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, along)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, yarn)
        .with_inserted_indices(bevy::mesh::Indices::U32(indices))
        // A short strip has millimetre-wide triangles. Bevy's angle
        // weighting discards tiny corners, leaving black, unlit folds.
        .with_computed_area_weighted_normals();
    // Round each ply separately across the split. Keep the curve
    // continuous along the strip without adding another row of faces.
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(normals)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
    else {
        unreachable!()
    };
    for (normal, offset) in normals.iter_mut().zip(roll) {
        *normal = (Vec3::from(*normal) + offset)
            .normalize_or_zero()
            .to_array();
    }
    mesh
}

/// How tall the ribbed spring between the radio mount and the whip stands.
const GOOSENECK: f32 = 0.04;
// Let the socket bite into the top left reinforcement of the pack.
const SOCKET: Vec3 = vec3(-0.094, 0.428, 0.175);

/// The ribbed spring that holds the whip on its mount, from its foot up:
/// each ring's centre and radius.
fn gooseneck_rings() -> Vec<(Vec3, f32)> {
    (0..=14)
        .map(|i| {
            let u = i as f32 / 14.;
            let rib = if i % 2 == 0 { 0.0011 } else { 0. };
            (Vec3::Y * GOOSENECK * u, 0.011 - 0.004 * u + rib)
        })
        .collect()
}

/// The whip from the top of the spring: a ferrule, then a taper that bends
/// back under its own weight, most over the last third.
fn whip_rings() -> Vec<(Vec3, f32)> {
    const LENGTH: f32 = 0.42;
    let mut rings = vec![(Vec3::ZERO, 0.0052), (Vec3::Y * 0.012, 0.0052)];
    rings.extend((1..=28).map(|i| {
        let u = i as f32 / 28.;
        let centre = vec3(0., LENGTH * u, 0.055 * u.powf(2.6));
        (centre, 0.0042 - 0.0026 * u)
    }));
    rings
}

/// A tube through `rings`, each ring square to the line between its
/// neighbours, closed at the top.
fn lathe(rings: &[(Vec3, f32)], sides: usize) -> Mesh {
    let mut positions = vec![];
    let mut indices = vec![];
    for (i, &(centre, radius)) in rings.iter().enumerate() {
        let before = rings[i.saturating_sub(1)].0;
        let after = rings[(i + 1).min(rings.len() - 1)].0;
        let along = (after - before).normalize_or(Vec3::Y);
        let turn = Quat::from_rotation_arc(Vec3::Y, along);
        for k in 0..sides {
            let a = k as f32 * std::f32::consts::TAU / sides as f32;
            positions.push((centre + turn * vec3(a.cos(), 0., -a.sin()) * radius).to_array());
        }
        if i > 0 {
            let (last, next) = (((i - 1) * sides) as u32, (i * sides) as u32);
            for k in 0..sides as u32 {
                let j = (k + 1) % sides as u32;
                indices.extend([last + k, last + j, next + k, next + k, last + j, next + j]);
            }
        }
    }
    let tip = positions.len() as u32;
    positions.push(rings[rings.len() - 1].0.to_array());
    let top = tip - sides as u32;
    for k in 0..sides as u32 {
        indices.extend([top + k, top + (k + 1) % sides as u32, tip]);
    }
    Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_indices(bevy::mesh::Indices::U32(indices))
        .with_computed_smooth_normals()
}

#[path = "spring_chain.rs"]
mod spring_chain;
use spring_chain::Hang;

/// A damped hinge. The attached mass may be offset from vertical, so a
/// landing also exerts torque on a stationary upright soldier.
#[derive(Component, Clone, Copy)]
struct Dangle {
    impact: Vec2,
    /// How far one m/s² tilts it, radians.
    gain: f32,
    /// How far it can tilt either way, radians.
    reach: f32,
    /// Spring stiffness and damping, per second squared and per second.
    stiffness: f32,
    damping: f32,
    /// How far a full breeze tilts it, radians.
    breeze: f32,
    /// 1 when it stands up from its pivot, -1 when it hangs.
    up: f32,
    drag: f32,
    state: Swing,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Swing {
    last: Option<(Vec3, Vec3)>,
    clock: strand::Clock,
    impulse: Vec2,
    /// Tilt about the local X then Z axis, and its rate.
    angle: Vec2,
    speed: Vec2,
}

impl Dangle {
    const fn new(
        gain: f32,
        reach: f32,
        stiffness: f32,
        damping: f32,
        breeze: f32,
        up: f32,
    ) -> Self {
        Self {
            impact: Vec2::ZERO,
            gain,
            reach,
            stiffness,
            damping,
            breeze,
            up,
            drag: 0.,
            state: Swing {
                last: None,
                clock: strand::Clock(0.),
                impulse: Vec2::ZERO,
                angle: Vec2::ZERO,
                speed: Vec2::ZERO,
            },
        }
    }

    /// Sustained drag per m/s, separate from the inertial kick at takeoff.
    const fn with_drag(mut self, drag: f32) -> Self {
        self.drag = drag;
        self
    }

    const fn with_impact(mut self, pitch: f32, roll: f32) -> Self {
        self.impact = vec2(pitch, roll);
        self
    }

    fn step(&mut self, at: Vec3, turn: Quat, wind: Vec3, dt: f32) {
        use strand::STEP;
        let s = &mut self.state;
        let velocity = match s.last {
            Some((old, previous)) if old.distance_squared(at) < 0.25 => {
                let v = (at - old) / dt;
                let kick = turn.inverse() * (previous - v);
                s.impulse += (vec2(kick.z, -kick.x) * self.up + self.impact * kick.y)
                    * (self.gain * self.stiffness);
                v
            }
            _ => {
                *s = Swing::default();
                Vec3::ZERO
            }
        };
        s.last = Some((at, velocity));
        let ticks = s.clock.ticks(dt);
        if ticks == 0 {
            return;
        }
        let push = turn.inverse() * (wind * self.breeze - velocity.with_y(0.) * self.drag);
        let target = (vec2(push.z, -push.x) * self.up).clamp_length_max(self.reach);
        // Share the measured velocity change over the fixed steps. Keep the
        // impulse across render frames shorter than a single physics tick.
        let kick = std::mem::take(&mut s.impulse)
            .clamp_length_max(self.reach * self.stiffness.sqrt())
            / ticks as f32;
        for _ in 0..ticks {
            s.speed += kick + ((target - s.angle) * self.stiffness - s.speed * self.damping) * STEP;
            s.angle = (s.angle + s.speed * STEP).clamp_length_max(self.reach);
        }
    }

    fn rotation(&self) -> Quat {
        Quat::from_rotation_x(self.state.angle.x) * Quat::from_rotation_z(self.state.angle.y)
    }
}

/// The thigh is widest about 3 cm forward of the leg axis. Keep the
/// buckle on that broad part of the trousers, clear of the rear edge.
fn pocket_fit(side: f32) -> (Transform, Vec3) {
    let pivot = vec3(side * 0.114, -0.1, 0.);
    let at = Transform::from_xyz(side * 0.064, -0.1, -0.032).with_scale(vec3(0.35, 1., 0.48));
    (at, pivot)
}

/// Hang the pouch and its clasp from the top edge of the webbing.
pub(super) fn hang_pocket(commands: &mut Commands, thigh: Entity, pocket: Entity, side: f32) {
    let (at, pivot) = pocket_fit(side);
    let hinge = commands
        .spawn((
            ChildOf(thigh),
            spring_chain::pouch(side),
            Hang::Pocket(side),
            at,
            Visibility::default(),
        ))
        .id();
    commands
        .entity(pocket)
        .insert((ChildOf(hinge), Transform::from_translation(-pivot)));
}

/// One of the cape's bones, a sibling of the kit joints in the soldier
/// frame.
#[derive(Component)]
enum CapeBone {
    /// The seat: the chest frame turned by the stride's pelvis swing, as
    /// the skinned hips are.
    Seat,
    /// One half of the hem: the seat swung about the hip axis with its
    /// thigh, `swing` radians about X, with a spring for the cloth's sway.
    Hem {
        side: f32,
        swing: f32,
        dangle: Dangle,
    },
}

impl CapeBone {
    fn hem(side: f32) -> Self {
        Self::Hem {
            side,
            swing: 0.,
            dangle: CAPE_HEM,
        }
    }
}

/// The cape's cloth is heavier than its strips: drag and gusts tilt its
/// hem a few degrees.
const CAPE_HEM: Dangle = Dangle::new(0.005, 0.14, 142., 15., 0.035, -1.)
    .with_drag(0.023)
    .with_impact(0.65, 0.);

/// How far the hem swings about the hip axis, radians about X (negative
/// is back), for a thigh along `thigh` in the seat frame. Left alone it
/// hangs plumb, `hang`. A thigh swinging back behind that carries the
/// cloth with it; one swinging forward leaves it behind, following 60% of
/// the way.
fn hem_reach(thigh: Vec3, hang: f32) -> f32 {
    use crate::skeleton::{BONES, LOWERLEG01_L, UPPERLEG01_L};
    let rest = BONES[LOWERLEG01_L].head - BONES[UPPERLEG01_L].head;
    let turn = pitch(thigh) - pitch(rest);
    if turn < hang {
        turn.max(-0.9)
    } else {
        hang + (0.6 * (turn - hang)).min(0.5)
    }
}

/// How far `down` leans forward of the frame's -Y, radians about X.
fn pitch(down: Vec3) -> f32 {
    -down.z.atan2(-down.y)
}

/// The swing about X that hangs the hem plumb under a seat turned by
/// `seat`. Lying down, the cape lies along the legs instead.
fn plumb(seat: Quat) -> f32 {
    let upright = (((seat * Vec3::Y).y - 0.5) / 0.3).clamp(0., 1.);
    pitch(seat.inverse() * Vec3::NEG_Y).clamp(-0.6, 0.6) * upright
}

/// The hem's swing a step of `dt` later. A thigh swinging back pushes the
/// hem at once; after it swings forward the cloth trails by about 0.1 s.
fn follow(swing: f32, reach: f32, dt: f32) -> f32 {
    let lag = if reach < swing { 0.025 } else { 0.1 };
    swing + (reach - swing) * (1. - (-dt / lag).exp())
}

/// Poses each ghillie cape's seat and hem bones from its soldier's kit
/// joints, after the skinned body is posed from the same joints.
fn pose_cape(
    time: Res<Time>,
    mut bones: Query<(&mut CapeBone, &ChildOf, &mut Transform), Without<kit::Joint>>,
    bodies: Query<(&Children, &Transform), Without<CapeBone>>,
    joints: Query<(&kit::Joint, &Transform)>,
) {
    let dt = time.delta_secs().min(0.05);
    let t = time.elapsed_secs();
    for (mut bone, parent, mut at) in &mut bones {
        let Ok((children, body)) = bodies.get(parent.parent()) else {
            continue;
        };
        let (mut chest, mut pelvis) = (None, Quat::IDENTITY);
        let mut legs = [[None::<Vec3>; 2]; 2];
        for (joint, place) in joints.iter_many(children).flatten() {
            match *joint {
                kit::Joint::Chest => chest = Some(*place),
                kit::Joint::Pelvis => pelvis = place.rotation,
                kit::Joint::Thigh(s) => legs[usize::from(s > 0.)][0] = Some(place.translation),
                kit::Joint::Shin(s) => legs[usize::from(s > 0.)][1] = Some(place.translation),
                _ => {}
            }
        }
        let Some(chest) = chest else { continue };
        let seat =
            Transform::from_translation(chest.translation).with_rotation(pelvis * chest.rotation);
        match &mut *bone {
            CapeBone::Seat => *at = seat,
            CapeBone::Hem {
                side,
                swing,
                dangle,
            } => {
                let hang = plumb(seat.rotation);
                let reach = match legs[usize::from(*side > 0.)] {
                    [Some(hip), Some(knee)] => {
                        hem_reach(seat.rotation.inverse() * (knee - hip), hang)
                    }
                    _ => hang,
                };
                let world = body.mul_transform(seat);
                let pivot = world.transform_point(Vec3::X * (*side * 0.11));
                // Keep both hem pivots continuous across camera cuts. Only
                // the individual free spans sleep at a distance.
                if dt > 0. {
                    *swing = follow(*swing, reach, dt);
                    dangle.step(pivot, world.rotation, breeze(t, pivot), dt);
                }
                // Each smock panel rests on its own thigh. A recovering leg
                // can lift it immediately, but the cloth trails on release.
                let angle = dangle.state.angle;
                let pitch = (*swing + angle.x).min(reach + 0.025);
                *at = seat.with_rotation(
                    seat.rotation
                        * Quat::from_rotation_x(pitch)
                        * Quat::from_rotation_z(angle.y.clamp(-0.045, 0.045)),
                );
            }
        }
    }
}

fn detail(
    mut commands: Commands,
    joints: Query<(Entity, &kit::Joint, &Outfit, &ChildOf), Added<kit::Joint>>,
    profiles: Res<Profiles>,
    kit: Res<Wardrobe>,
    mut strips: ResMut<Assets<Strips>>,
) {
    for (parent, joint, outfit, soldier) in &joints {
        let gear = &profiles.all[outfit.0].kit;
        let range = uniform_range();
        match joint {
            kit::Joint::Head => {
                if gear.ghillie.hood {
                    // The woven hood fits the head; the strips over it stir.
                    kit.drape(
                        &mut commands,
                        &mut strips,
                        parent,
                        soldier.parent(),
                        &kit.hood,
                        None,
                    );
                }
            }
            kit::Joint::Chest => {
                if gear.ghillie.cape {
                    // The cape hangs from the chest and pack, follows the
                    // seat, and each half of its hem follows a thigh.
                    let body = soldier.parent();
                    let mut bone = |bone: CapeBone| {
                        commands
                            .spawn((
                                ChildOf(body),
                                bone,
                                Transform::from_translation(crate::skeleton::PELVIS),
                            ))
                            .id()
                    };
                    let seat = bone(CapeBone::Seat);
                    let [left, right] = [-1., 1.].map(|side| bone(CapeBone::hem(side)));
                    let skin = bevy::mesh::skinning::SkinnedMesh {
                        inverse_bindposes: kit.cape_bind.clone(),
                        joints: vec![parent, seat, left, right],
                    };
                    kit.drape(
                        &mut commands,
                        &mut strips,
                        parent,
                        soldier.parent(),
                        &kit.cape,
                        Some(skin),
                    );
                }
                if gear.radio_whip {
                    spring_chain::radio(&mut commands, parent, &kit);
                }
                if !gear.strap {
                    continue;
                }
                commands
                    .spawn((
                        ChildOf(parent),
                        spring_chain::STRAP,
                        Hang::Strap,
                        Transform::from_xyz(0.146, 0.225, -0.177),
                        Visibility::default(),
                    ))
                    .with_child((
                        Mesh3d(kit.strap.clone()),
                        MeshMaterial3d(kit.cloth.clone()),
                        Transform::from_xyz(0., -0.078, 0.),
                        range,
                    ));
            }
            _ => {}
        }
    }
}

/// A steady breeze across the map with gusts that roll through it.
fn breeze(seconds: f32, at: Vec3) -> Vec3 {
    let roll = seconds * 1.3 - (at.x + at.z) * 0.15;
    let gust = 0.55 + 0.3 * roll.sin() * (seconds * 0.37).sin() + 0.15 * (roll * 3.1).sin();
    vec3(0.92, 0., 0.39) * gust
}

fn skin(
    profiles: Res<Profiles>,
    faces: Query<(&Name, &Children), Added<Name>>,
    handles: Query<&MeshMaterial3d<StandardMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (name, children) in &faces {
        let Some(profile) = profiles.all.iter().find(|p| p.head.face == name.as_str()) else {
            continue;
        };
        for e in children {
            if let Ok(handle) = handles.get(*e)
                && let Some(mut mat) = materials.get_mut(&handle.0)
            {
                skin_shading(&mut mat);
                if profile.head.double_sided {
                    // Opening the eyes on the scan folded about 400 thin
                    // triangles along the lids. Culled, they open holes onto
                    // the skin behind, a jagged flap across each eye. Drawn,
                    // they shade with the smoothed lid normals.
                    mat.cull_mode = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod dangle_tests {
    use super::*;

    fn settle(d: &mut Dangle, path: impl Fn(f32) -> Vec3, wind: Vec3, seconds: f32) -> Vec<Vec2> {
        let dt = 1. / 120.;
        (0..(seconds / dt) as usize)
            .map(|i| {
                d.step(path(i as f32 * dt), Quat::IDENTITY, wind, dt);
                d.state.angle
            })
            .collect()
    }

    #[test]
    fn thigh_clasps_stay_on_the_widest_part_of_the_trousers() {
        for (side, name) in [(-1., "thigh-left"), (1., "thigh-right")] {
            let model = gltf::Gltf::open(format!("assets/kit/{name}.glb")).unwrap();
            let clasp = model
                .nodes()
                .find(|n| n.name().is_some_and(|s| s.ends_with("_232528")))
                .unwrap();
            let part = clasp.mesh().unwrap().primitives().next().unwrap();
            let (at, pivot) = pocket_fit(side);
            for p in part
                .reader(|_| model.blob.as_deref())
                .read_positions()
                .unwrap()
            {
                let v = at.transform_point(Vec3::from(p) - pivot);
                // Across the upper thigh the outer seam is 67 mm
                // from the joint, falling away behind the leg axis.
                assert!(
                    (0.064..0.072).contains(&(side * v.x)) && (-0.06..0.).contains(&v.z),
                    "{name} {v}"
                );
            }
        }
    }

    #[test]
    fn the_whip_stands_on_a_ribbed_spring_and_bends_back_towards_its_tip() {
        let rings = whip_rings();
        let tip = rings[rings.len() - 1];
        // Some 5 cm back at the tip, and most of the bend in the last third.
        assert!((0.04..0.07).contains(&tip.0.z), "tip {}", tip.0);
        let bend = |from: usize, to: usize| {
            let dir = |i: usize| (rings[i + 1].0 - rings[i].0).normalize();
            dir(from).angle_between(dir(to))
        };
        let n = rings.len() - 2;
        assert!(bend(n * 2 / 3, n) > 2. * bend(1, n / 3), "bend");
        assert!(tip.1 < 0.5 * rings[2].1, "taper");
        // The spring's ribs stand proud of its core.
        let spring = gooseneck_rings();
        assert!(spring[0].1 - spring[1].1 > 0.0008);
        assert_eq!(spring[spring.len() - 1].0.y, GOOSENECK);
    }

    #[test]
    fn a_whip_swings_back_when_the_soldier_starts_then_settles() {
        let mut whip = spring_chain::BASE;
        // Standing, then speeding up forward (-Z) to 5 m/s over 0.6 s.
        let run = |t: f32| {
            let t = (t - 0.5).max(0.);
            let ramp = t.min(0.6);
            Vec3::NEG_Z * (5. / 1.2 * ramp * ramp + 5. * (t - ramp))
        };
        let angles = settle(&mut whip, run, Vec3::ZERO, 4.);
        let start = &angles[60..180];
        // Pushed forward, the tip lags behind: it tilts back (+X turn).
        assert!(start.iter().any(|a| a.x > 0.1), "{:?}", &start[..8]);
        assert!(angles.last().unwrap().length() < 0.02);
    }

    #[test]
    fn wind_leans_it_downwind_and_nothing_moves_in_still_air() {
        let mut strips = Dangle::new(0.004, 0.035, 60., 8., 0.03, -1.);
        let still = settle(&mut strips, |_| Vec3::ZERO, Vec3::ZERO, 2.);
        assert!(still.iter().all(|a| *a == Vec2::ZERO));
        let blown = settle(&mut strips, |_| Vec3::ZERO, Vec3::X, 3.);
        // Wind along +X turns it about Z towards +X: a positive Z turn
        // carries a hanging tip (below the pivot) towards +X.
        let a = *blown.last().unwrap();
        assert!(a.y > 0.02 && a.y <= 0.035 * 1.5, "{a}");
    }

    #[test]
    fn a_teleport_does_not_kick_it() {
        let mut whip = spring_chain::BASE;
        let jump = |t: f32| {
            if t < 1. {
                Vec3::ZERO
            } else {
                vec3(30., 0., 0.)
            }
        };
        assert!(
            settle(&mut whip, jump, Vec3::ZERO, 2.)
                .iter()
                .all(|a| a.length() < 1e-6)
        );
    }
}

#[cfg(test)]
mod ghillie_tests {
    use super::*;

    fn length(strip: &Strip) -> f32 {
        (0..12)
            .map(|i| {
                strip
                    .at((i + 1) as f32 / 12.)
                    .distance(strip.at(i as f32 / 12.))
            })
            .sum()
    }

    #[test]
    fn the_brow_cut_does_not_drag_the_weave_across_the_temple() {
        let mesh = hood_shell();
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!()
        };
        // The 7 mm rows used to slide sideways by several centimetres
        // above the ear where the face opening closes.
        let mut longest = 0_f32;
        let faces: Vec<_> = mesh.indices().unwrap().iter().collect();
        for tri in faces.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(p[tri[i]]));
            let centre = (a + b + c) / 3.;
            if (0.69..0.74).contains(&centre.y) && (centre.z - HOOD_AXIS_Z).abs() < 0.045 {
                longest = longest
                    .max(a.distance(b))
                    .max(b.distance(c))
                    .max(c.distance(a));
            }
        }
        assert!((0.007..0.018).contains(&longest), "temple edge {longest} m");
    }

    #[test]
    fn the_highest_ties_cross_the_crown_instead_of_radiating_from_it() {
        let across = hood_strips()
            .into_iter()
            .filter(|s| {
                let root = s.at(0.);
                let tip = s.at(0.68);
                let centre = Vec3::Z * HOOD_AXIS_Z;
                root.y > 0.81
                    && (root - centre).xz().dot((tip - centre).xz()) < 0.
                    && s.at(0.25).y > HOOD_TOP
            })
            .count();
        assert!(across >= 8, "{across} ties crossing over the top seam");
    }

    #[test]
    fn the_crown_keeps_the_scale_of_the_weave_over_the_top() {
        use bevy::mesh::VertexAttributeValues;
        let shell = hood_shell();
        let Some(VertexAttributeValues::Float32x3(p)) = shell.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!()
        };
        let Some(VertexAttributeValues::Float32x2(uv)) = shell.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!()
        };
        // One repeat per 14-17 cm, allowing for the slope of the cloth.
        let mut edges = 0;
        let faces: Vec<_> = shell.indices().unwrap().iter().collect();
        for tri in faces.as_chunks::<3>().0 {
            if tri.iter().any(|&i| p[i][1] > HOOD_TOP - 0.001) {
                for k in 0..3 {
                    let (a, b) = (tri[k], tri[(k + 1) % 3]);
                    let span = Vec3::from(p[a]).distance(Vec3::from(p[b]));
                    let repeats = Vec2::from(uv[a]).distance(Vec2::from(uv[b]));
                    assert!((5.5..7.5).contains(&(repeats / span)));
                    edges += 1;
                }
            }
        }
        assert!(edges > 0);
    }

    #[test]
    fn folds_overlap_at_the_temples_and_stagger_under_the_chin() {
        let hood = hood_strips();
        let folds: Vec<_> = hood.iter().filter(|s| s.lie == Lie::Pleat).collect();
        for sign in [-1., 1.] {
            let temple = folds
                .iter()
                .filter(|s| s.root.x * sign > 0.06 && s.root.y > 0.63);
            let mut deep = 0;
            for strip in temple {
                let p = strip.at(0.85);
                let a = p.x.atan2(p.z - HOOD_AXIS_Z);
                if p.distance(hood_at(p.y, a)) > 0.019 && strip.drift.abs() > 0.04 {
                    deep += 1;
                }
            }
            assert!(deep >= 2, "{deep} raised diagonal folds on side {sign}");
        }
        let bib: Vec<_> = folds
            .iter()
            .filter(|s| s.root.z < -0.10 && s.root.y < 0.54)
            .map(|s| s.at(1.).y)
            .collect();
        assert!(bib.len() >= 3);
        let stagger =
            bib.iter().copied().fold(0., f32::max) - bib.iter().copied().fold(1., f32::min);
        assert!(stagger > 0.03, "{bib:?}");
        assert!(hood_at(0.71, std::f32::consts::PI - face_opening(0.71)).x > 0.05);
    }

    #[test]
    fn pack_reaches_the_lower_carrier_and_supports_the_antenna() {
        let glb = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        for name in ["Comms and webbing0", "Veteran 18"] {
            let part = glb
                .nodes()
                .find(|n| n.name() == Some(name))
                .unwrap()
                .mesh()
                .unwrap()
                .primitives()
                .next()
                .unwrap();
            let read = part.reader(|_| glb.blob.as_deref());
            let vertices: Vec<_> = read.read_positions().unwrap().map(Vec3::from).collect();
            let positions = read
                .read_indices()
                .unwrap()
                .into_u32()
                .map(|i| vertices[i as usize]);
            for side in [-1., 1.] {
                // Both lower corners over the carrier at Z = 13 cm.
                assert!(
                    positions.clone().any(|p| p.x * side > 0.065
                        && p.y < 0.222
                        && (0.117..0.149).contains(&p.z))
                );
            }
            assert!(positions.clone().any(|p| p.distance(SOCKET) < 0.025));
            let handle = positions
                .filter(|p| p.x.abs() < 0.05 && p.z > 0.16)
                .map(|p| p.y)
                .fold(0., f32::max);
            assert!(handle > 0.45, "{name} handle tops out at {handle}");
        }
    }

    #[test]
    fn the_strips_vary_in_length_and_dye() {
        let strips: Vec<_> = hood_strips()
            .into_iter()
            .chain(cape_strips())
            .chain(strand_legs::strips())
            .collect();
        // The hanging strips: stubs, medium strips and long trailing ones,
        // not one curtain of similar lengths.
        let hanging: Vec<f32> = strips.iter().filter(|s| !s.flat).map(length).collect();
        let mean = hanging.iter().sum::<f32>() / hanging.len() as f32;
        let deviation =
            (hanging.iter().map(|l| (l - mean).powi(2)).sum::<f32>() / hanging.len() as f32).sqrt();
        assert!(deviation > 0.33 * mean, "{deviation} about {mean}");
        let longest = hanging.iter().copied().fold(0., f32::max);
        let shortest = hanging.iter().copied().fold(f32::MAX, f32::min);
        assert!(longest > 6. * shortest, "{shortest} to {longest}");
        let mut dyes: Vec<usize> = strips.iter().map(|s| s.jute).collect();
        dyes.sort();
        dyes.dedup();
        assert_eq!(dyes.len(), JUTE.len(), "every dye, straw included");
        // With 16 soldiers, budget fewer than 900 strips per soldier.
        assert!(strips.len() < 900, "{}", strips.len());
    }

    #[test]
    fn the_hood_has_woven_backing_and_narrow_split_bundles() {
        let shell = hood_shell();
        assert!(shell.contains_attribute(Mesh::ATTRIBUTE_TANGENT));
        let hood = hood_strips();
        let bundles: Vec<_> = hood.into_iter().filter(|s| s.lie == Lie::Pleat).collect();
        assert!(bundles.len() > 40);
        for pair in bundles.windows(2) {
            assert!(pair[0].width * 2. < 0.03);
            if (pair[0].root.y - pair[1].root.y).abs() < 0.025 {
                assert!(pair[0].drift * pair[1].drift < 0.);
            }
        }
        let mesh = strip_mesh(&bundles);
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) =
            mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!()
        };
        // At least 10 cm of freely moving cloth on the long bundles.
        assert!(uv.iter().filter(|u| u[1] > 0.1).count() > 50);
    }

    #[test]
    fn the_crown_separates_into_fibres_and_the_pack_has_uneven_tails() {
        use bevy::mesh::VertexAttributeValues;
        // Check the drawn edges. A centreline alone cannot distinguish
        // a long split from a notch cut into the last few millimetres.
        let rings = |strips: Vec<Strip>, t: f32| {
            let mesh = strip_mesh(&strips);
            let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!()
            };
            let Some(VertexAttributeValues::Float32x3(p)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!()
            };
            let mut rows = vec![Vec::new(); strips.len()];
            for (u, p) in uv.iter().zip(p) {
                let i = u[0] as usize;
                if u[0] == i as f32 + 0.25 + 0.5 * t {
                    rows[i].push(Vec3::from(*p));
                }
            }
            strips.into_iter().zip(rows)
        };
        let open = rings(hood_strips(), 0.68)
            .filter(|(s, p)| s.flat && p.len() == 4 && p[1].distance(p[2]) > 0.001)
            .count();
        assert!(open >= 60, "{open} open crown tufts");
        let uneven = rings(cape_strips(), 1.)
            .filter(|(s, p)| {
                s.lie == Lie::Pack && on_dome(s.root) && (p[0].y - p.last().unwrap().y).abs() > 0.01
            })
            .count();
        assert!(
            uneven >= 48,
            "{uneven} pack ties with a centimetre of stagger"
        );
    }

    #[test]
    fn shoulder_and_hem_ties_open_into_rounded_plies() {
        use bevy::mesh::VertexAttributeValues::{Float32x2, Float32x3};
        let cape = cape_strips();
        let mesh = strip_mesh(&cape);
        let (Some(Float32x2(uv)), Some(Float32x3(vertices)), Some(Float32x3(normals))) = (
            mesh.attribute(Mesh::ATTRIBUTE_UV_0),
            mesh.attribute(Mesh::ATTRIBUTE_POSITION),
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
        ) else {
            panic!("missing strip attributes")
        };
        let mut rows = vec![vec![]; cape.len()];
        for (i, &[u, _]) in uv.iter().enumerate() {
            // At half length, a pair of separate plies should already
            // have distinct edges and roll the highlight across each.
            if u.fract() == 0.5 {
                rows[u as usize].push(i);
            }
        }
        let mut counts = [(0, 0); 2];
        for (strip, row) in cape.iter().zip(rows) {
            let group = match strip.lie {
                Lie::Pack if strip.root.x.abs() > 0.19 => 0,
                Lie::Cape if strip.root.y < 0. => 1,
                _ => continue,
            };
            let (total, open) = &mut counts[group];
            *total += 1;
            let rounded = |a, b| Vec3::from(normals[a]).dot(Vec3::from(normals[b])) < 0.94;
            if let &[a, b, c, d] = row.as_slice()
                && Vec3::from(vertices[b]).distance(Vec3::from(vertices[c])) > 0.001
                && rounded(a, b)
                && rounded(c, d)
            {
                *open += 1;
            }
        }
        for (total, open) in counts {
            assert!(open * 3 > total * 2, "{open} open, rounded ties of {total}");
        }
    }

    #[test]
    fn the_crown_breaks_up_and_the_hem_is_ragged() {
        let hood = hood_strips();
        let standing = hood
            .iter()
            .filter(|s| s.flat && s.at(0.5).y > s.root.y + 0.015)
            .count();
        assert!(standing >= 12, "{standing} strips stand up from the crown");
        // But none stands clear as a second tier over the hood.
        let top = hood
            .iter()
            .flat_map(|s| [0.25, 0.5, 0.75].map(|t| s.at(t).y))
            .fold(f32::MIN, f32::max);
        assert!(top < 0.845, "the crown tops out at {top}");
        // Strips off the back of the skull end at the nape, so the hood
        // narrows below the ears rather than falling like long hair.
        for s in hood
            .iter()
            .filter(|s| s.root.y > 0.62 && s.root.z > 0.05 && s.root.x.abs() < 0.06)
        {
            assert!(
                s.at(1.).y > 0.5,
                "a strip from {} falls to {}",
                s.root,
                s.at(1.)
            );
        }
        // The hood's own hem frays into tongues rather than a straight cut.
        let tongues: Vec<f32> = (0..56).map(hem).collect();
        let longest = tongues.iter().copied().fold(0., f32::max);
        assert!(longest > 0.04 && tongues.iter().filter(|&&h| h > 0.03).count() >= 8);
        // The lowest tip in each of eight slices round the back of the cape.
        let cape = cape_strips();
        let hem: Vec<f32> = (0..8)
            .map(|slice| {
                cape.iter()
                    .filter(|s| {
                        let a = s.root.x.atan2(s.root.z);
                        ((a + 1.6) / 0.4) as usize == slice
                    })
                    .map(|s| s.at(1.).y)
                    .fold(f32::MAX, f32::min)
            })
            .collect();
        let mean = hem.iter().sum::<f32>() / 8.;
        let spread = (hem.iter().map(|y| (y - mean).powi(2)).sum::<f32>() / 8.).sqrt();
        assert!(spread > 0.03, "{hem:?}");
    }

    #[test]
    fn the_hood_fits_the_head_and_keeps_the_glasses_clear() {
        use std::f32::consts::FRAC_PI_2;
        // It comes in under the ears and spreads again onto the shoulders.
        let side = |y: f32| hood_at(y, FRAC_PI_2).x;
        assert!(
            side(0.54) < side(0.64) - 0.02,
            "{} {}",
            side(0.54),
            side(0.64)
        );
        assert!(side(0.42) > side(0.64) + 0.08, "{}", side(0.42));
        // No strand crosses the glasses, whose lenses reach up to about
        // 0.675; the brow fringe stops 1-2 cm above them.
        for strip in hood_strips() {
            for i in 0..=16 {
                let p = strip.at(i as f32 / 16.);
                let over_glasses = p.x.abs() < 0.08 && (0.6..0.69).contains(&p.y) && p.z < -0.1;
                assert!(!over_glasses, "a strand at {p} crosses the glasses");
            }
        }
    }

    #[test]
    fn the_bottom_row_turns_in_under_the_pack_with_the_backing() {
        let mut count = 0;
        for strip in cape_strips()
            .iter()
            .filter(|s| s.lie == Lie::Pack && on_dome(s.root))
        {
            for t in [0.68, 0.84, 1.] {
                let p = strip.at(t);
                if p.y < 0.18 {
                    let net = cape_at(p.y, cape_around(p.x, p.y));
                    assert!((p.z - net.z).abs() < 0.036, "{p} off {net}");
                    count += 1;
                }
            }
        }
        assert!(count > 20);
    }

    #[test]
    fn the_cape_strips_lie_over_the_pack_and_stagger_their_ends() {
        let cape = cape_strips();
        // The tied strips kink as they hang; the sewn burlap patches do not.
        let hanging: Vec<f32> = cape
            .iter()
            .filter(|s| s.bend > 0. && s.root.y > 0.14 && s.lie != Lie::Cape)
            .map(length)
            .collect();
        let longest = hanging.iter().copied().fold(0., f32::max);
        let shortest = hanging.iter().copied().fold(f32::MAX, f32::min);
        assert!(longest < 0.28 && shortest > 0.05, "{shortest} to {longest}");
        for strip in &cape {
            for i in 0..=8 {
                let p = strip.at(i as f32 / 8.);
                if p.x.abs() < 0.16 && (0.2..0.48).contains(&p.y) {
                    assert!(p.z > pack_back(p.y), "a strip runs into the pack at {p}");
                }
            }
        }
    }

    #[test]
    fn strands_beside_the_face_fan_out_rather_than_hang_together_like_hair() {
        let hood = hood_strips();
        let cheek = |s: &Strip| {
            let around = s.root.x.atan2(s.root.z - HOOD_AXIS_Z).abs();
            s.lie == Lie::Hood && (1.2..2.6).contains(&around) && s.root.y < 0.7
        };
        // Fan neighbouring strands 10-20 degrees with free ends 3-5 cm apart in height.
        let [mut pairs, mut fanned, mut staggered] = [0; 3];
        for pair in hood.windows(2).filter(|p| cheek(&p[0]) && cheek(&p[1])) {
            let [a, b] = [&pair[0], &pair[1]];
            if a.root.distance(b.root) > 0.05 || length(a).min(length(b)) < 0.08 {
                continue;
            }
            pairs += 1;
            let sweep = |s: &Strip| (s.at(0.6) - s.at(0.1)).normalize();
            fanned += (sweep(a).angle_between(sweep(b)) > 0.17) as usize;
            staggered += ((a.at(1.).y - b.at(1.).y).abs() > 0.03) as usize;
        }
        assert!(pairs >= 10, "{pairs}");
        assert!(fanned * 100 >= pairs * 85, "{fanned} of {pairs} fan out");
        assert!(
            staggered * 100 >= pairs * 80,
            "{staggered} of {pairs} staggered"
        );
    }

    #[test]
    fn folded_strips_break_up_the_cape_over_the_middle_and_lower_pack() {
        let cape = cape_strips();
        let strips: Vec<Vec3> = cape
            .iter()
            .flat_map(|s| (0..=12).map(|i| s.at(i as f32 / 12.)))
            .collect();
        // Across the back of the pack, from its middle to below its
        // bottom, no bare stretch of cape is wider than about 6 cm: every
        // point has a strip within 3 cm of it.
        let mut widest = (0_f32, Vec3::ZERO);
        for j in 0..=18 {
            let y = 0.2 + 0.01 * j as f32;
            for i in -15..=15 {
                let x = 0.01 * i as f32;
                let at = cape_at(y, cape_around(x, y));
                let near = strips
                    .iter()
                    .map(|p| p.distance(at))
                    .fold(f32::MAX, f32::min);
                if near > widest.0 {
                    widest = (near, at);
                }
            }
        }
        assert!(
            widest.0 < 0.03,
            "bare cape {} m round {}",
            widest.0,
            widest.1
        );
        // The strips tied over it are 8 to 15 cm long, in groups.
        let over: Vec<f32> = cape
            .iter()
            .filter(|s| s.lie == Lie::Pack && on_dome(s.root))
            .map(length)
            .collect();
        assert!(over.len() > 60, "{}", over.len());
        assert!(over.iter().all(|l| (0.075..0.16).contains(l)), "{over:?}");
    }

    #[test]
    fn the_cape_hangs_past_the_seat() {
        let cape = cape_strips();
        // The chest frame's origin is the hip joint; the seat ends about
        // 10 cm below it.
        let lowest = cape
            .iter()
            .map(|s| s.at(1.))
            .filter(|p| p.x.abs() < 0.12 && p.z > 0.)
            .fold(f32::MAX, |low, p| low.min(p.y));
        assert!(lowest < -0.22, "the back of the cape ends at {lowest}");
        assert!(
            cape_hem(0.) < -0.25,
            "the cape itself ends at {}",
            cape_hem(0.)
        );
    }

    /// Every chest-frame position of the cape shell.
    fn shell_points() -> Vec<Vec3> {
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(at)) =
            cape_shell().attribute(Mesh::ATTRIBUTE_POSITION).cloned()
        else {
            panic!()
        };
        at.into_iter().map(Vec3::from).collect()
    }

    #[test]
    fn the_cape_strips_lie_on_the_cape_not_fanned_out_behind_it() {
        let strips: Vec<_> = cape_strips()
            .into_iter()
            .filter(|s| s.lie == Lie::Cape)
            .collect();
        assert!(strips.len() > 100, "{}", strips.len());
        for strip in &strips {
            for t in [0.5, 1.] {
                let p = strip.at(t);
                let on = cape_at(p.y, cape_around(p.x, p.y));
                assert!(
                    p.distance(on) < 0.025,
                    "a strip at {p} stands off the cape at {on}"
                );
            }
            let (root, tip) = (strip.root, strip.at(1.));
            assert!(
                tip.z - root.z < 0.03 && (tip.x - root.x).abs() < 0.05,
                "a strip fans out from {root} to {tip}"
            );
        }
        // The hanging strips cover the cape from the pack to the hem.
        for y in [0.15, 0.05, -0.05, -0.15] {
            let count = strips
                .iter()
                .filter(|s| (s.root.y - y).abs() < 0.06)
                .count();
            assert!(count >= 20, "{count} strips at {y}");
        }
    }

    /// The backs of the skinned trousers at rest, chest frame: the
    /// furthest-back point within 1.5 cm of `x` and `y`.
    fn trousers_back(x: f32, y: f32) -> f32 {
        let kit = gltf::Gltf::open("assets/kit/soldier.glb").unwrap();
        let blob = kit.blob.as_deref();
        let mut back = f32::MIN;
        for node in kit.nodes().filter(|n| n.name() == Some("trousers")) {
            for part in node.mesh().unwrap().primitives() {
                let reader = part.reader(|_| blob);
                for p in reader.read_positions().unwrap().map(Vec3::from) {
                    let p = p - crate::skeleton::PELVIS;
                    if (p.x - x).abs() < 0.015 && (p.y - y).abs() < 0.015 {
                        back = back.max(p.z);
                    }
                }
            }
        }
        assert!(back > f32::MIN, "no trousers at {x}, {y}");
        back
    }

    #[test]
    fn the_cape_curves_in_under_the_pack_and_hangs_close_over_the_seat() {
        // About 12 cm in over the first 20 cm below the pack.
        let under_pack = cape_at(0.18, 0.).z;
        assert!(under_pack > pack_back(0.18));
        let inward = under_pack - cape_at(-0.02, 0.).z;
        assert!((0.1..0.16).contains(&inward), "curves in {inward}");
        // Then 2-6 cm off the seat and the backs of the thighs, with no
        // daylight between the cloth and the legs at rest.
        // Between the thighs the cloth bridges the crotch.
        for (y, across) in [(-0.02, 0.05), (-0.1, 0.05), (-0.2, 0.1), (-0.27, 0.1)] {
            for x in [-0.15, -0.1, -across, across, 0.1, 0.15] {
                let gap = cape_at(y, cape_around(x, y)).z - trousers_back(x, y);
                assert!((0.015..0.06).contains(&gap), "{gap} m off at {x}, {y}");
            }
        }
    }

    /// The cape shell skinned with its hem halves swung `swing` (left,
    /// right) about the hip axis under an upright seat.
    fn swung_shell(swing: [f32; 2]) -> Vec<Vec3> {
        shell_points()
            .into_iter()
            .map(|p| {
                let w = cape_weights(p);
                let hem = swing.map(|a| Quat::from_rotation_x(a) * p);
                p * (w[0] + w[1]) + hem[0] * w[2] + hem[1] * w[3]
            })
            .collect()
    }

    /// How far outside a thigh of 6.8 cm radius turned `turn` about the
    /// hip axis from rest (negative is back) the point `p` is, seen from
    /// the side.
    fn off_thigh(p: Vec3, turn: f32) -> f32 {
        use crate::skeleton::{BONES, LOWERLEG01_L, UPPERLEG01_L};
        let rest = BONES[LOWERLEG01_L].head - BONES[UPPERLEG01_L].head;
        let dir = (Quat::from_rotation_x(turn) * rest).with_x(0.).normalize();
        let side = p.with_x(0.);
        (side - dir * side.dot(dir)).length() - 0.068
    }

    #[test]
    fn the_hem_follows_a_running_thigh_without_a_gap_or_the_leg_poking_through() {
        // A running stride: one thigh about 25 degrees behind its rest,
        // the other 35 degrees in front of it.
        let (back, front) = (-0.44, 0.61);
        let left = hem_reach(Quat::from_rotation_x(back) * vec3(-0.04, -0.4, -0.03), 0.);
        let right = hem_reach(Quat::from_rotation_x(front) * vec3(0.04, -0.4, -0.03), 0.);
        assert!((left - back).abs() < 0.02, "{left}");
        assert!(right > 0.25 && right < front, "{right}");
        let shell = swung_shell([left, right]);
        let over = |p: &&Vec3, side: f32| (p.x - side * 0.12).abs() < 0.03 && p.y < -0.12;
        // The thigh swung back stays under the cloth.
        let inside = shell
            .iter()
            .filter(|p| over(p, -1.))
            .map(|p| off_thigh(*p, back))
            .fold(f32::MAX, f32::min);
        assert!(
            inside > -0.01,
            "the thigh pokes {inside} m through the cape"
        );
        // The cloth behind the thigh swung forward stays within 10 cm.
        let gap = shell
            .iter()
            .filter(|p| over(p, 1.) && p.y > -0.24)
            .map(|p| off_thigh(*p, front))
            .fold(f32::MIN, f32::max);
        assert!(gap < 0.1, "{gap} m of daylight behind the thigh");
        // At rest it lies within 5 cm of the thighs.
        let rest = swung_shell([0., 0.]);
        let gap = rest
            .iter()
            .filter(|p| over(p, 1.) && p.y > -0.24)
            .map(|p| off_thigh(*p, 0.))
            .fold(f32::MIN, f32::max);
        assert!(gap < 0.05, "{gap} m off the thigh at rest");
    }

    #[test]
    fn the_hem_trails_a_thigh_swinging_forward_by_a_tenth_of_a_second() {
        for hz in [30, 60, 144] {
            let dt = 1. / hz as f32;
            let settle = |reach: f32| {
                let mut swing = 0.;
                let mut steps = 0;
                while (swing / reach) < 0.63 {
                    swing = follow(swing, reach, dt);
                    steps += 1;
                }
                steps as f32 * dt
            };
            let forward = settle(0.3);
            assert!((0.08..0.13).contains(&forward), "{hz} Hz: {forward}");
            let pushed = settle(-0.3);
            assert!(pushed < 0.05, "{hz} Hz: {pushed}");
        }
    }

    #[test]
    fn the_cape_hangs_plumb_from_a_leaning_seat_and_lies_along_the_legs_prone() {
        // Leaning 20 degrees forward, the cloth swings forward to hang
        // straight down rather than sticking out behind.
        let lean = Quat::from_rotation_x(-0.35);
        assert!((plumb(lean) - 0.35).abs() < 0.01, "{}", plumb(lean));
        assert_eq!(plumb(Quat::from_rotation_x(-1.5)), 0.);
        // The skinned cape: the chest over the pack, the seat across the
        // belt, each half of the hem down each thigh.
        let w = cape_weights(vec3(0., 0.3, 0.27));
        assert_eq!(w, [1., 0., 0., 0.]);
        let w = cape_weights(vec3(-0.12, -0.25, 0.09));
        assert!(w[2] > 0.95, "{w:?}");
        let w = cape_weights(vec3(0., -0.25, 0.09));
        assert!((w[2] - w[3]).abs() < 0.01, "{w:?}");
        for p in shell_points() {
            let sum: f32 = cape_weights(p).iter().sum();
            assert!((sum - 1.).abs() < 1e-5);
        }
    }

    #[test]
    fn the_cape_covers_both_shoulders_and_the_upper_back() {
        let cape = cape_strips();
        let near = |at: Vec3| cape.iter().filter(|s| s.root.distance(at) < 0.08).count();
        for (name, at) in [
            ("left shoulder", vec3(-0.25, 0.52, 0.)),
            ("right shoulder", vec3(0.25, 0.52, 0.)),
            // Over the radio pack, not inside it.
            ("upper back", vec3(0., 0.4, 0.29)),
        ] {
            assert!(near(at) >= 10, "{name}: {}", near(at));
        }
    }
}

#[cfg(test)]
mod face_tests {
    use super::*;

    /// A scanned head in `kit/torso.glb` by node name: its first primitive
    /// and its decoded colour texture in linear light.
    fn head(name: &str, check: impl Fn(gltf::Primitive, &[u8], &image::Rgb32FImage)) {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let blob = kit.blob.as_deref().unwrap();
        let node = kit.nodes().find(|n| n.name() == Some(name)).unwrap();
        let part = node.mesh().unwrap().primitives().next().unwrap();
        let texture = part
            .material()
            .pbr_metallic_roughness()
            .base_color_texture()
            .unwrap()
            .texture();
        let gltf::image::Source::View { view, .. } = texture.source().source() else {
            panic!("embedded face texture");
        };
        let bytes = &blob[view.offset()..view.offset() + view.length()];
        let mut color = image::load_from_memory(bytes).unwrap().into_rgb32f();
        for c in color.pixels_mut().flat_map(|p| p.0.iter_mut()) {
            *c = Color::srgb(*c, 0., 0.).to_linear().red;
        }
        check(part, blob, &color);
    }

    fn sample(color: &image::Rgb32FImage, [u, v]: [f32; 2]) -> Vec3 {
        let (w, h) = color.dimensions();
        let x = ((u.rem_euclid(1.) * w as f32) as u32).min(w - 1);
        let y = ((v.rem_euclid(1.) * h as f32) as u32).min(h - 1);
        Vec3::from_array(color.get_pixel(x, y).0)
    }

    #[test]
    fn the_helmeted_soldiers_nape_is_clipped_short_with_a_hairline() {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let blob = kit.blob.as_deref().unwrap();
        let node = kit.nodes().find(|n| n.name() == Some("face1")).unwrap();
        let part = node.mesh().unwrap().primitives().next().unwrap();
        let texture = part
            .material()
            .pbr_metallic_roughness()
            .base_color_texture()
            .unwrap();
        let gltf::image::Source::View { view, .. } = texture.texture().source().source() else {
            panic!("embedded texture");
        };
        let bytes = &blob[view.offset()..view.offset() + view.length()];
        let picture = image::load_from_memory(bytes).unwrap().into_rgb8();
        let reader = part.reader(|_| Some(blob));
        let at: Vec<Vec3> = reader.read_positions().unwrap().map(Vec3::from).collect();
        let uv: Vec<[f32; 2]> = reader.read_tex_coords(0).unwrap().into_f32().collect();
        // Mean brightness of the skin round the back of the neck in a band.
        let band = |low: f32, high: f32| {
            let (sum, count) = at
                .iter()
                .zip(&uv)
                .filter(|(p, _)| p.z > 0.03 && (low..high).contains(&p.y))
                .map(|(_, [u, v])| {
                    let (w, h) = picture.dimensions();
                    let px = picture.get_pixel(
                        ((u * w as f32) as u32).min(w - 1),
                        ((v * h as f32) as u32).min(h - 1),
                    );
                    px.0.iter().map(|c| f32::from(*c)).sum::<f32>() / 3.
                })
                .fold((0., 0), |(s, n), b| (s + b, n + 1));
            sum / count as f32
        };
        // Dark, short hair up under the rim (about 0.66 m); bare skin from
        // about 3 cm below it.
        let (hair, neck) = (band(0.645, 0.68), band(0.58, 0.615));
        assert!(hair < 0.5 * neck, "hair {hair}, neck {neck}");
    }

    #[test]
    fn the_neck_carries_on_each_scans_skin_tone_below_the_jaw() {
        for profile in Profiles::default().all {
            let (name, neck) = (profile.head.face.as_str(), profile.head.neck_linear);
            head(name, |part, blob, color| {
                let reader = part.reader(|_| Some(blob));
                let uvs: Vec<_> = reader.read_tex_coords(0).unwrap().into_f32().collect();
                let tints: Vec<_> = reader.read_colors(0).unwrap().into_rgb_f32().collect();
                let (mut sum, mut n) = (Vec3::ZERO, 0.);
                for (i, [_, y, _]) in reader.read_positions().unwrap().enumerate() {
                    // The scan's cut under the jaw, in metres in the head's frame.
                    if y < 0.51 {
                        sum += sample(color, uvs[i]) * Vec3::from_array(tints[i]);
                        n += 1.;
                    }
                }
                let cut = sum / n;
                let neck = Vec3::from_array(neck);
                // Within a tenth in brightness and in hue.
                assert!(
                    (neck.element_sum() / cut.element_sum() - 1.).abs() < 0.1,
                    "{name}: neck {neck}, scan {cut}"
                );
                let hue = |c: Vec3| c / c.element_sum();
                assert!(
                    hue(neck).distance(hue(cut)) < 0.03,
                    "{name}: neck {neck}, scan {cut}"
                );
            });
        }
    }

    #[test]
    fn the_veterans_painted_eye_openings_are_lid_skin_for_the_shut_lid() {
        // The eyeballs show the open eye; the openings painted on the scan
        // only show in the seam of a shut lid (scripts/repaint-lid-margins.py).
        head("Veteran head", |_, _, color| {
            for (centre, half) in VETERAN_EYES {
                let lid = sample(color, centre.to_array());
                let above = sample(color, (centre - vec2(0., 2.5 * half.y)).to_array());
                assert!(
                    lid.element_sum() > 0.6 * above.element_sum(),
                    "{lid} vs {above}"
                );
                let hue = |c: Vec3| c / c.element_sum();
                assert!(hue(lid).distance(hue(above)) < 0.05, "{lid} vs {above}");
            }
        });
    }

    #[test]
    fn the_veterans_lids_shade_as_one_smooth_surface_across_the_scans_seams() {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let node = kit
            .nodes()
            .find(|n| n.name() == Some("Veteran head"))
            .unwrap();
        let part = node.mesh().unwrap().primitives().next().unwrap();
        let reader = part.reader(|_| kit.blob.as_deref());
        let normals: Vec<Vec3> = reader.read_normals().unwrap().map(Vec3::from).collect();
        let mut copies = std::collections::HashMap::<[i32; 3], Vec3>::new();
        for (i, at) in reader.read_positions().unwrap().map(Vec3::from).enumerate() {
            let n = normals[i];
            // Copies of a vertex split along a UV seam share its normal.
            let key = (at / 2e-5).round().as_ivec3().to_array();
            // Two sides of a fold meet there too, facing away from each other.
            if let Some(other) = copies.insert(key, n).filter(|other| other.dot(n) > 0.) {
                assert!(
                    other.angle_between(n) < 0.02,
                    "seam at {at}: {other} and {n}"
                );
            }
        }
    }

    /// The nearest hit along a ray into `triangles`, if any.
    fn hit(triangles: &[[Vec3; 3]], from: Vec3, dir: Vec3) -> Option<f32> {
        triangles
            .iter()
            .filter_map(|[a, b, c]| {
                let (e1, e2) = (*b - *a, *c - *a);
                let p = dir.cross(e2);
                let det = e1.dot(p);
                if det.abs() < 1e-12 {
                    return None;
                }
                let t = from - *a;
                let u = t.dot(p) / det;
                let q = t.cross(e1);
                let v = dir.dot(q) / det;
                let d = e2.dot(q) / det;
                (u >= 0. && v >= 0. && u + v <= 1. && d > 0.).then_some(d)
            })
            .min_by(f32::total_cmp)
    }

    #[test]
    fn the_veterans_eyeballs_show_through_his_lids_until_he_blinks() {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let blob = kit.blob.as_deref();
        let node = |name: &str| kit.nodes().find(|n| n.name() == Some(name)).unwrap();
        let triangles = |node: gltf::Node, blink: f32| {
            let part = node.mesh().unwrap().primitives().next().unwrap();
            let reader = part.reader(|_| blob);
            let offset = Vec3::from(node.transform().decomposed().0);
            let mut at: Vec<Vec3> = reader.read_positions().unwrap().map(Vec3::from).collect();
            if blink > 0. {
                let (shut, _, _) = reader.read_morph_targets().next().unwrap();
                for (p, d) in at.iter_mut().zip(shut.unwrap()) {
                    *p += blink * Vec3::from(d);
                }
            }
            let index: Vec<u32> = reader.read_indices().unwrap().into_u32().collect();
            index
                .chunks(3)
                .map(|t| [0, 1, 2].map(|k| at[t[k] as usize] + offset))
                .collect::<Vec<_>>()
        };
        let head = triangles(node("Veteran head"), 0.);
        let shut = triangles(node("Veteran head"), 1.);
        for side in ["L", "R"] {
            let eye = node(&format!("Veteran eye {side}"));
            let centre = Vec3::from(eye.transform().decomposed().0);
            let ball = triangles(eye, 0.);
            // An eye of about 24 mm, either side of the nose at eye height.
            let radius = ball
                .iter()
                .flatten()
                .map(|p| p.distance(centre))
                .fold(f32::INFINITY, f32::min);
            assert!(
                (0.0115..0.0135).contains(&radius),
                "{side}: radius {radius}"
            );
            assert!((0.025..0.04).contains(&centre.x.abs()) && (0.64..0.66).contains(&centre.y));
            // Trace the lower arc because a central ray can miss exposed sclera.
            for x in [-0.004, 0., 0.004] {
                for step in 0..=8 {
                    let from = centre + vec3(x, -0.0065 + 0.00025 * step as f32, -0.1);
                    assert!(
                        hit(&shut, from, Vec3::Z).unwrap() < hit(&ball, from, Vec3::Z).unwrap(),
                        "{side}: gap at {from}"
                    );
                }
            }
            // Rays from in front onto the iris below the upper lid: the ball
            // is nearest while the eye is open; the lid covers all of it shut.
            for dx in [-0.0025, 0., 0.0025] {
                for dy in [-0.0015, 0., 0.0005] {
                    let from = centre + vec3(dx, dy, -0.1);
                    let on_ball = hit(&ball, from, Vec3::Z).unwrap();
                    let lid = hit(&head, from, Vec3::Z).unwrap_or(f32::INFINITY);
                    assert!(
                        on_ball < lid,
                        "{side} open at {dx},{dy}: ball {on_ball}, lid {lid}"
                    );
                    let lid = hit(&shut, from, Vec3::Z).unwrap_or(f32::INFINITY);
                    assert!(
                        lid < on_ball,
                        "{side} shut at {dx},{dy}: ball {on_ball}, lid {lid}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_wince_keeps_the_closure_seam_in_front_of_the_cornea() {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let node = |name: &str| kit.nodes().find(|n| n.name() == Some(name)).unwrap();
        // The wince the game draws: `pain` at a full flinch, the lids shut
        // so the other lid shapes have given way.
        let head = super::super::skin::arkit_tests::Head::load("Veteran head");
        let mut points = head.at.clone();
        for (name, w) in [
            ("eyeBlinkLeft", 1.),
            ("eyeBlinkRight", 1.),
            ("cheekSquintLeft", 0.5),
            ("cheekSquintRight", 0.5),
            ("browDownLeft", 0.8),
            ("browDownRight", 0.8),
            ("browInnerUp", 0.3),
            ("noseSneerLeft", 0.5),
            ("noseSneerRight", 0.5),
        ] {
            for (p, d) in points.iter_mut().zip(head.shape(name)) {
                *p += w * *d;
            }
        }
        let skin: Vec<_> = head
            .index
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| [0, 1, 2].map(|i| points[t[i]]))
            .collect();
        for eye in ["Veteran eye L", "Veteran eye R"] {
            let centre = Vec3::from(node(eye).transform().decomposed().0);
            for x in [-0.005_f32, 0., 0.005] {
                let depth = |y| 0.1 - hit(&skin, centre + vec3(x, y, -0.1), Vec3::Z).unwrap();
                // The seam: the deepest point of the groove, within 1.5 mm
                // of where the lids meet (scripts/level-veteran-eyes.py
                // moved the subject's left eye's up to 1 mm).
                let expected = -0.0023 + 0.0021 * (x / 0.012).powi(2);
                let seam = (-15..=15)
                    .map(|i| expected + i as f32 * 0.0001)
                    .min_by(|a, b| depth(*a).total_cmp(&depth(*b)))
                    .unwrap();
                let groove = depth(seam);
                let margin = depth(seam + 0.0016);
                let radius = vec3(x, seam, groove).length();
                // A shut lid stands 0.4 to 3.5 mm off the 12 mm ball.
                assert!((0.0124..0.0155).contains(&radius), "{eye}: {radius}");
                assert!(margin - groove > 0.00055, "{eye}: {margin} {groove}");
            }
        }
    }

    #[test]
    fn the_veterans_upper_lids_arch_over_his_irises_and_blink_without_his_brows() {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let blob = kit.blob.as_deref();
        let node = |name: &str| kit.nodes().find(|n| n.name() == Some(name)).unwrap();
        let head = node("Veteran head");
        let part = head.mesh().unwrap().primitives().next().unwrap();
        let reader = part.reader(|_| blob);
        let at: Vec<Vec3> = reader.read_positions().unwrap().map(Vec3::from).collect();
        let (blink, _, _) = reader.read_morph_targets().next().unwrap();
        let blink: Vec<Vec3> = blink.unwrap().map(Vec3::from).collect();
        let index: Vec<u32> = reader.read_indices().unwrap().into_u32().collect();
        let skin: Vec<[Vec3; 3]> = index
            .chunks(3)
            .map(|t| [0, 1, 2].map(|k| at[t[k] as usize]))
            .collect();
        for side in ["L", "R"] {
            let eye = node(&format!("Veteran eye {side}"));
            let centre = Vec3::from(eye.transform().decomposed().0);
            let outward = centre.x.signum();
            // How high the upper lid opens over the ball, a column at a time:
            // the lowest ray from the front that the lid skin stops short of
            // the ball's surface.
            let opening = |across: f32| {
                // Start at the equator. The lifted lower margin can
                // cover the bottom 4 mm of the outer column.
                let mut dy = 0.;
                while dy < 0.012 {
                    let from = centre + vec3(outward * across, dy, -0.1);
                    let front = (0.012f32.powi(2) - across.powi(2) - dy.powi(2))
                        .max(0.)
                        .sqrt();
                    let ball = 0.1 - front;
                    if hit(&skin, from, Vec3::Z).is_some_and(|lid| lid < ball - 0.0002) {
                        return dy;
                    }
                    dy += 0.00025;
                }
                dy
            };
            let (middle, outer) = (opening(0.), opening(0.0065));
            // Over the outer third the lid stays clear of the eye's centre
            // line instead of drooping down to it, and arches up to the
            // middle.
            assert!(
                outer > 0.0017 && middle > outer && middle > 0.003,
                "{side}: middle {middle}, outer {outer}"
            );
            // The brows, whose hair starts about 9 mm over the opening,
            // hardly move.
            let brow = at
                .iter()
                .zip(&blink)
                .filter(|(p, _)| (p.x - centre.x).abs() < 0.012 && p.z < centre.z)
                .filter(|(p, _)| p.y > centre.y + 0.0095)
                .map(|(_, d)| d.length())
                .fold(0., f32::max);
            assert!(brow < 0.002, "{side}: the blink moves the brow {brow} m");
        }
    }

    #[test]
    fn pain_compresses_the_lips_and_pulls_one_corner_into_the_cheek() {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let head = kit
            .nodes()
            .find(|n| n.name() == Some("Veteran head"))
            .unwrap();
        let part = head.mesh().unwrap().primitives().next().unwrap();
        let read = part.reader(|_| kit.blob.as_deref());
        let (pain, _, _) = read.read_morph_targets().nth(1).unwrap();
        let points: Vec<_> = read.read_positions().unwrap().zip(pain.unwrap()).collect();
        let travel = |x: f32, y: f32| {
            let sample: Vec<_> = points
                .iter()
                .filter(|(p, _)| {
                    (p[0] - x).abs() < 0.006 && (p[1] - y).abs() < 0.004 && p[2] < -0.115
                })
                .collect();
            assert!(!sample.is_empty());
            sample.iter().map(|(_, d)| d[1]).sum::<f32>() / sample.len() as f32
        };
        let squeeze = travel(0., 0.585) - travel(0., 0.599);
        let asymmetry = travel(0.024, 0.592) - travel(-0.024, 0.592);
        assert!(
            squeeze > 0.002 && asymmetry > 0.009,
            "{squeeze} {asymmetry}"
        );
    }

    #[test]
    fn the_veterans_lips_sit_just_behind_the_line_from_nose_tip_to_chin() {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let head = kit
            .nodes()
            .find(|n| n.name() == Some("Veteran head"))
            .unwrap();
        let part = head.mesh().unwrap().primitives().next().unwrap();
        let read = part.reader(|_| kit.blob.as_deref());
        let points: Vec<Vec3> = read.read_positions().unwrap().map(Vec3::from).collect();
        let forward = |y: f32| {
            points
                .iter()
                .filter(|p| p.x.abs() < 0.008 && (p.y - y).abs() < 0.005 && p.z < 0.)
                .map(|p| -p.z)
                .fold(0_f32, f32::max)
        };
        let brow = forward(0.680);
        let nose = forward(0.625);
        let upper_lip = forward(0.598);
        let lower_lip = forward(0.584);
        let chin = forward(0.558);
        // The nose tip stands well ahead of the brow, and the lips and chin
        // step back from the upper lip down.
        assert!(nose - brow > 0.017, "nose {nose}, brow {brow}");
        assert!(
            upper_lip > lower_lip && lower_lip > chin,
            "upper {upper_lip}, lower {lower_lip}, chin {chin}"
        );
        // Ricketts' E-line runs from the nose tip to the chin. An adult's
        // upper lip sits about 4 mm behind it and the lower lip about 2 mm,
        // give or take 2 mm. The scan's lips are 6 and 5 mm behind it; the
        // recessed ones were 11 and 8 mm behind and read as pinched.
        let behind = |y: f32, lip: f32| nose + (chin - nose) * (0.625 - y) / (0.625 - 0.558) - lip;
        let (upper, lower) = (behind(0.598, upper_lip), behind(0.584, lower_lip));
        assert!(
            (0.002..0.008).contains(&upper) && (0.001..0.007).contains(&lower),
            "behind the E-line: upper lip {upper}, lower lip {lower}"
        );
    }

    #[test]
    fn the_veterans_crop_thins_down_onto_his_scalp_without_a_ledge() {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let blob = kit.blob.as_deref();
        let read = |name: &str| {
            let node = kit.nodes().find(|n| n.name() == Some(name)).unwrap();
            let part = node.mesh().unwrap().primitives().next().unwrap();
            let reader = part.reader(|_| blob);
            let at: Vec<Vec3> = reader.read_positions().unwrap().map(Vec3::from).collect();
            let normals: Vec<Vec3> = reader.read_normals().unwrap().map(Vec3::from).collect();
            let index: Vec<usize> = reader
                .read_indices()
                .unwrap()
                .into_u32()
                .map(|i| i as usize)
                .collect();
            (at, normals, index)
        };
        let (crop, _, index) = read("Veteran crop and field receiver");
        let (scalp, skin_normals, _) = read("Veteran head");
        // The shell is the crop's largest connected piece; the rest are
        // strand cards on it.
        let mut root: Vec<usize> = (0..crop.len()).collect();
        fn find(root: &mut [usize], mut i: usize) -> usize {
            while root[i] != i {
                root[i] = root[root[i]];
                i = root[i];
            }
            i
        }
        for t in index.chunks(3) {
            for k in 1..3 {
                let (a, b) = (find(&mut root, t[0]), find(&mut root, t[k]));
                root[a] = b;
            }
        }
        let mut size = std::collections::HashMap::<usize, usize>::new();
        for i in 0..crop.len() {
            *size.entry(find(&mut root, i)).or_default() += 1;
        }
        let shell = *size.iter().max_by_key(|(_, n)| **n).unwrap().0;
        // Its edge: edges of only one triangle, welded by position.
        let key = |i: usize| (crop[i] / 1e-5).round().as_ivec3().to_array();
        let mut edges = std::collections::HashMap::<_, (usize, usize)>::new();
        for t in index.chunks(3).filter(|t| find(&mut root, t[0]) == shell) {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let pair = if key(a) < key(b) {
                    (key(a), key(b))
                } else {
                    (key(b), key(a))
                };
                edges.entry(pair).or_insert((0, a)).0 += 1;
            }
        }
        let rim: Vec<Vec3> = edges
            .values()
            .filter(|(n, _)| *n == 1)
            .map(|(_, a)| crop[*a])
            .collect();
        assert!(rim.len() > 50, "{} edge vertices", rim.len());
        // How far the shell stands off the scalp 6-15 mm in from its edge.
        let heights: Vec<f32> = (0..crop.len())
            .filter(|i| find(&mut root, *i) == shell)
            .map(|i| crop[i])
            .filter(|p| {
                let from_edge = rim
                    .iter()
                    .map(|r| p.distance(*r))
                    .fold(f32::INFINITY, f32::min);
                (0.006..0.015).contains(&from_edge)
            })
            .map(|p| {
                let (q, n) = scalp
                    .iter()
                    .zip(&skin_normals)
                    .min_by(|a, b| p.distance(*a.0).total_cmp(&p.distance(*b.0)))
                    .unwrap();
                (p - *q).dot(*n)
            })
            .collect();
        let mean = heights.iter().sum::<f32>() / heights.len() as f32;
        // The hair thins towards its edge rather than ending in a ledge.
        assert!(
            mean < 0.002,
            "the crop stands {mean} m off his scalp near its edge"
        );
    }

    #[test]
    fn the_veterans_crop_has_no_near_white_strands() {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let node = kit
            .nodes()
            .find(|n| n.name() == Some("Veteran crop and field receiver"))
            .unwrap();
        let crop = node.mesh().unwrap().primitives().next().unwrap();
        let reader = crop.reader(|_| kit.blob.as_deref());
        let tints: Vec<_> = reader.read_colors(0).unwrap().into_rgb_f32().collect();
        // Near-white strand cards sparkled against the shell's grey.
        let brightest = tints
            .iter()
            .map(|c| c[0].max(c[1]).max(c[2]))
            .fold(0., f32::max);
        assert!(brightest < 0.7, "strand tint {brightest}");
    }
}

#[cfg(test)]
mod collar_tests {
    use super::*;

    #[test]
    fn the_veterans_collar_covers_the_neck_base_and_follows_the_jacket_opening_below_the_chin() {
        use bevy::mesh::VertexAttributeValues::Float32x3;
        // A neck-like tube from the shoulders up past the collar line.
        let neck = Mesh::from(Cylinder::new(0.065, 0.2).mesh().resolution(24).segments(10))
            .translated_by(Vec3::Y * 1.46);
        let collar = collar_from(&neck).unwrap();
        let Some(Float32x3(skin)) = neck.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!()
        };
        let Some(Float32x3(knit)) = collar.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!()
        };
        let Some(Float32x3(normals)) = neck.attribute(Mesh::ATTRIBUTE_NORMAL) else {
            panic!()
        };
        let used: Vec<usize> = collar.indices().unwrap().iter().collect();
        assert!(!used.is_empty());
        let mut lowest_skin_covered = false;
        for &i in &used {
            let k = Vec3::from(knit[i]);
            if i >= skin.len() {
                let outer = Vec3::from(knit[i - skin.len()]);
                assert!(outer.xz().distance(k.xz()) > 0.009 && k.y < outer.y);
                continue;
            }
            let s = Vec3::from(skin[i]);
            assert!(k.y <= collar_top(k.z) + 1e-5, "{k}");
            // The knit stands off the side of the neck.
            if s.y < collar_top(s.z) - 0.01 && normals[i][1].abs() < 0.5 {
                assert!(k.xz().length() > s.xz().length() + 0.005);
            }
            lowest_skin_covered |= s.y < 1.37;
        }
        assert!(lowest_skin_covered);
        let returns = used.iter().filter(|&&i| i >= skin.len()).count();
        assert!(returns >= 24 * 3, "missing inside edge: {returns}");
        for sign in [-1., 1.] {
            let width = used
                .iter()
                .map(|&i| Vec3::from(knit[i]))
                .filter(|p| p.z * sign > 0.06)
                .map(|p| p.y - (1.406 + 0.247 * p.z))
                .fold(0., f32::max);
            assert!(
                (0.012..0.02).contains(&width),
                "knit at {sign} is {width} m wide"
            );
        }
        // Nothing of the neck above the collar line is clad.
        assert!(
            used.iter()
                .all(|&i| skin[i % skin.len()][1] < collar_top(skin[i % skin.len()][2]) + 0.03)
        );
    }

    #[test]
    fn the_veterans_collar_edge_rolls_out_all_round_his_neck() {
        use bevy::mesh::VertexAttributeValues::Float32x3;
        use std::f32::consts::{PI, TAU};
        let neck = Mesh::from(Cylinder::new(0.065, 0.2).mesh().resolution(24).segments(10))
            .translated_by(Vec3::Y * 1.46);
        let roll = collar_roll_from(&neck).unwrap();
        let Some(Float32x3(points)) = roll.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!()
        };
        let used: Vec<usize> = roll.indices().unwrap().iter().collect();
        // Every way round, the roll stands out 8-12 mm past the knit.
        let mut reach = [0f32; 12];
        for &i in &used {
            let p = Vec3::from(points[i]);
            let sector = ((p.x.atan2(p.z) + PI) / TAU * 12.) as usize % 12;
            reach[sector] = reach[sector].max(p.xz().length() - 0.065 - COLLAR_LOFT - 0.004);
            assert!(p.y <= collar_top(p.z) + 1e-5);
        }
        assert!(
            reach.iter().all(|r| (0.008..0.012).contains(r)),
            "{reach:?}"
        );
        // Its faces look out and up or out and down, never into the neck.
        for t in used.as_chunks::<3>().0 {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(points[i]));
            let face = (b - a).cross(c - a);
            assert!(face.dot(a.with_y(0.)) > 0., "{a} {b} {c}");
        }
    }
}
