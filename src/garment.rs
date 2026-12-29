//! Two-bone cloth driven directly by the same joints as the hit volumes.
//! The Blender export places the origin at the bend, along +Y for arms
//! and -Y for legs. The existing kit pieces keep the hard pads and boots.
use super::*;
use bevy::image::{
    ImageAddressMode::Repeat, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor,
};
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};

/// The bareheaded model includes its own scalp and nape.
#[derive(Component)]
pub(super) struct Bareheaded;

#[derive(Component)]
pub(super) struct Ghillie;

#[derive(Component)]
pub(super) struct Garment {
    pub joints: [Entity; 2],
    pub leg: bool,
    pub veteran: bool,
}

struct Cut {
    near: Handle<Mesh>,
    far: Handle<Mesh>,
    bind: Handle<SkinnedMeshInverseBindposes>,
}

#[derive(Resource)]
pub(super) struct Wardrobe {
    hair: Handle<Mesh>,
    strips: Handle<Mesh>,
    strap: Handle<Mesh>,
    brown: Handle<StandardMaterial>,
    sleeve: Cut,
    trouser: Cut,
    faded: Handle<StandardMaterial>,
    cloth: Handle<StandardMaterial>,
}

const ARM_BIND: [f32; 2] = [0.34 * 0.47, -0.34 * 0.53];
const LEG_BIND: [f32; 2] = [-0.4, 0.];

impl FromWorld for Wardrobe {
    fn from_world(world: &mut World) -> Self {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let hair = meshes.add(hair_cards());
        let strips = meshes.add(ghillie_strips());
        let strap = meshes.add(Cuboid::new(0.027, 0.156, 0.005));
        let brown = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                cull_mode: None,
                double_sided: true,
                perceptual_roughness: 0.9,
                ..default()
            });
        let (normal, orm) = relief(
            &mut world.resource_mut::<Assets<Image>>(),
            include_bytes!("../assets/kit/twill-normal.png"),
            include_bytes!("../assets/kit/twill-orm.png"),
        );
        let assets = world.resource::<AssetServer>();
        let cut = |near: &'static str, far: &'static str, offsets: [f32; 2]| {
            let mesh = |path: &'static str| {
                assets.load(
                    GltfAssetLabel::Primitive {
                        mesh: 0,
                        primitive: 0,
                    }
                    .from_asset(path),
                )
            };
            let matrices = offsets.map(|y| Mat4::from_translation(Vec3::Y * y));
            (mesh(near), mesh(far), matrices)
        };
        // segment() puts the pivot 53% along a 34 cm arm segment.
        let arms = cut("kit/jacket-near.glb", "kit/jacket-far.glb", ARM_BIND);
        // Limb::between puts the pivot at the start of each leg segment.
        let legs = cut("kit/trouser-near.glb", "kit/trouser-far.glb", LEG_BIND);
        let cloth = StandardMaterial {
            base_color: Color::srgb(0.86, 0.86, 0.84),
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
        let faded = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::srgb(0.99, 0.77, 0.66),
                ..cloth.clone()
            });
        let cloth = world.resource_mut::<Assets<StandardMaterial>>().add(cloth);
        let mut binds = world.resource_mut::<Assets<SkinnedMeshInverseBindposes>>();
        let mut make = |(near, far, matrices): (_, _, [Mat4; 2])| Cut {
            near,
            far,
            bind: binds.add(matrices.to_vec()),
        };
        Self {
            hair,
            strips,
            strap,
            brown,
            sleeve: make(arms),
            trouser: make(legs),
            faded,
            cloth,
        }
    }
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Wardrobe>()
        .add_systems(Update, (dress, detail, swing, skin));
}

// A close opponent adds the dithered variant of each uniform material.
impl Wardrobe {
    pub(super) fn prewarm(&self, camera: &mut ChildSpawnerCommands) {
        for (mesh, material) in [(&self.hair, &self.brown), (&self.strap, &self.cloth)] {
            camera.spawn((
                scene::warmup(mesh.clone(), material.clone()),
                uniform_range(),
            ));
        }
    }
}

fn uniform_range() -> bevy::camera::visibility::VisibilityRange {
    bevy::camera::visibility::VisibilityRange {
        start_margin: 0.0..0.0,
        end_margin: 8.0..10.0,
        use_aabb: false,
    }
}

fn far_lod(distance_squared: f32, was_far: bool) -> bool {
    distance_squared > 18. * 18. || was_far && distance_squared >= 15. * 15.
}

fn dress(
    mut commands: Commands,
    wardrobe: Res<Wardrobe>,
    meshes: Res<Assets<Mesh>>,
    camera: Single<(&GlobalTransform, &Projection), With<Camera3d>>,
    mut pieces: Query<(Entity, &Garment, &GlobalTransform, Option<&mut Mesh3d>)>,
    children: Query<&Children>,
    names: Query<&Name>,
) {
    let scale = scene::distance_scale(camera.1).powi(2);
    for (entity, piece, at, mesh) in &mut pieces {
        let cut = if piece.leg {
            &wardrobe.trouser
        } else {
            &wardrobe.sleeve
        };
        let distance = at.translation().distance_squared(camera.0.translation()) * scale;
        if let Some(mut mesh) = mesh {
            let target = if far_lod(distance, mesh.0 == cut.far) {
                &cut.far
            } else {
                &cut.near
            };
            if mesh.0 != *target && meshes.contains(target) {
                mesh.0 = target.clone();
            }
            continue;
        }
        // Keep the original rigid cloth until both the skin and the kit have streamed.
        if !meshes.contains(&cut.near) {
            continue;
        }
        let panels = piece.joints.map(|bone| {
            children
                .iter_descendants(bone)
                .find(|&e| names.get(e).is_ok_and(|name| name.ends_with("_camo")))
        });
        let [Some(a), Some(b)] = panels else { continue };
        for panel in [a, b] {
            commands.entity(panel).insert(Visibility::Hidden);
        }
        commands.entity(entity).insert((
            Mesh3d(if far_lod(distance, false) && meshes.contains(&cut.far) {
                cut.far.clone()
            } else {
                cut.near.clone()
            }),
            MeshMaterial3d(if piece.veteran {
                wardrobe.faded.clone()
            } else {
                wardrobe.cloth.clone()
            }),
            SkinnedMesh {
                inverse_bindposes: cut.bind.clone(),
                joints: piece.joints.to_vec(),
            },
            // The bind pose box is centred on the elbow or knee. Cover the
            // complete animated reach relative to the body, even when prone.
            bevy::camera::visibility::NoAutoAabb,
            bevy::camera::primitives::Aabb::from_min_max(Vec3::splat(-2.), Vec3::splat(2.)),
        ));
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

/// Curled, folded strips over the observer's draped hood (#570). The roots
/// sit inside the hood, leaving the face and the rifle sight line clear.
fn ghillie_strips() -> Mesh {
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut seed = 570u32;
    let mut sample = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16_777_216.
    };
    let palette = [
        [0.105, 0.116, 0.049],
        [0.16, 0.145, 0.075],
        [0.055, 0.077, 0.032],
        [0.185, 0.182, 0.108],
        [0.086, 0.081, 0.04],
    ];
    for i in 0..560 {
        // Stagger the roots around the taper from the nape to the crown.
        let crown = i >= 400;
        let h = if crown { 1. } else { sample() };
        let angle = (sample() - 0.5) * if crown { std::f32::consts::TAU } else { 4.85 };
        let (s, c) = angle.sin_cos();
        let out = vec3(s, 0., c);
        let side = vec3(c, 0., -s);
        let radius = if crown {
            sample() * 0.075
        } else {
            0.173 - 0.038 * h - 0.059 * h.powi(9)
        };
        let root = out * radius + Vec3::Y * (0.50 + 0.32 * h);
        let reach =
            0.032 + 0.026 * sample() + 0.046 * h.powi(8) - if crown { 0.38 * radius } else { 0. };
        let lift = if crown {
            0.014 + 0.016 * sample()
        } else {
            0.012
        };
        let fall = if crown {
            0.006 + 0.036 * sample()
        } else {
            0.064 + sample() * 0.068
        };
        let drift = (sample() - 0.5) * 0.105;
        let width = 0.004 + sample().powi(2) * 0.013;
        let twist = sample() - 0.5;
        let [r, g, b] = palette[(sample() * palette.len() as f32) as usize];
        let section = |t: f32, w: f32| {
            let rib = root
                + out * (reach * (2. * t - t * t))
                + side * (drift * t)
                + Vec3::Y * (4. * lift * t * (1. - t) - fall * t * t);
            let fold = if crown { Vec3::Y } else { out };
            let edge = (side + fold * (twist * (3. * t - 1.5))) * (width * w);
            [rib - edge, rib + fold * (width * w * 0.42), rib + edge]
        };
        let mut last = section(0., 0.35);
        for (t, w) in [(0.36, 1.), (0.7, 0.8), (1., 0.09)] {
            let next = section(t, w);
            for k in 0..2 {
                for vertex in [
                    last[k],
                    next[k],
                    last[k + 1],
                    last[k + 1],
                    next[k],
                    next[k + 1],
                ] {
                    positions.push(vertex.to_array());
                    let value = 0.62 + 0.38 * t;
                    colors.push([r * value, g * value, b * value, 1.]);
                }
            }
            last = next;
        }
    }
    Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_computed_flat_normals()
}

// Layer overlapping, tapered locks along the nape under the helmet rim.
fn hair_cards() -> Mesh {
    let mut positions = vec![];
    let mut colors = vec![];
    for i in 0..80 {
        let a = (i % 40) as f32 * 0.067 - 1.31;
        let layer = (i / 40) as f32;
        let root = vec3(
            0.097 * a.sin(),
            0.694 + layer * 0.015,
            0.091 * a.cos() - 0.009,
        );
        let half = vec3(a.cos(), 0., -a.sin()) * 0.009;
        let end = vec3(
            root.x * 0.84,
            0.55 + 0.041 * a.abs() + 0.035 * layer + 0.002 * ((i * 13) % 11) as f32,
            root.z * 0.86,
        );
        let mid = root.lerp(end, 0.49) + vec3(a.sin(), 0., a.cos()) * (0.006 + layer * 0.004);
        let shade = 0.018 + 0.004 * ((17 * i) % 7) as f32;
        for v in [
            root - half,
            mid - half,
            root + half,
            root + half,
            mid - half,
            mid + half,
            mid - half,
            end + half * 0.4,
            mid + half,
        ] {
            positions.push(v.to_array());
            colors.push([shade, shade * 0.72, shade * 0.49, 1.]);
        }
    }
    Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_computed_flat_normals()
}

#[derive(Component, Default)]
struct Webbing {
    last: Option<Vec3>,
    angle: f32,
    speed: f32,
}

type NewUniformJoint = (Added<kit::Joint>, Without<Bareheaded>);

fn detail(
    mut commands: Commands,
    joints: Query<(Entity, &kit::Joint, Has<Ghillie>), NewUniformJoint>,
    kit: Res<Wardrobe>,
) {
    for (parent, joint, ghillie) in &joints {
        let range = uniform_range();
        match joint {
            kit::Joint::Head => {
                if ghillie {
                    commands.spawn((
                        ChildOf(parent),
                        Mesh3d(kit.strips.clone()),
                        MeshMaterial3d(kit.brown.clone()),
                        range.clone(),
                    ));
                }
                commands.spawn((
                    ChildOf(parent),
                    Mesh3d(kit.hair.clone()),
                    MeshMaterial3d(kit.brown.clone()),
                    range,
                ));
            }
            kit::Joint::Chest => {
                commands
                    .spawn((
                        ChildOf(parent),
                        Webbing::default(),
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

fn swing(
    time: Res<Time>,
    camera: Single<&GlobalTransform, With<Camera3d>>,
    mut straps: Query<(&mut Webbing, &mut Transform, &GlobalTransform)>,
) {
    let dt = time.delta_secs().min(0.05);
    if dt <= 0. {
        return;
    }
    for (mut state, mut local, world) in &mut straps {
        let now = world.translation();
        // The strap mesh already fades out at ten metres. Drop accumulated
        // motion outside that range so a return cannot kick the strap.
        if now.distance_squared(camera.translation()) > 10. * 10. {
            if state.last.is_some() {
                *state = Webbing::default();
                local.rotation = Quat::IDENTITY;
            }
            continue;
        }
        let Some(old) = state.last.replace(now) else {
            continue;
        };
        let delta = now - old;
        let target = if delta.length_squared() < 0.25 {
            (delta.dot(*world.right()) / dt * 0.08).clamp(-0.4, 0.4)
        } else {
            0.
        };
        state.speed += ((target - state.angle) * 120. - state.speed * 14.) * dt;
        state.angle += state.speed * dt;
        local.rotation = Quat::from_rotation_z(-state.angle);
    }
}

fn skin(
    faces: Query<(&Name, &Children), Added<Name>>,
    handles: Query<&MeshMaterial3d<StandardMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (name, children) in &faces {
        if name.as_str() != "face1" {
            continue;
        }
        for e in children {
            if let Ok(handle) = handles.get(*e)
                && let Some(mut mat) = materials.get_mut(&handle.0)
            {
                // Approximate thin-tissue backlighting without a screen-space blur.
                mat.diffuse_transmission = 0.12;
                mat.perceptual_roughness = 0.63;
                mat.reflectance = 0.32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cloth_keeps_its_detail_between_thresholds() {
        let mut far = false;
        for (metres, expected) in [(19., true), (16., true), (14., false), (17., false)] {
            far = far_lod(metres * metres, far);
            assert_eq!(far, expected);
        }
    }
}
