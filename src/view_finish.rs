//! Shared rifle finishes. Only the first-person kit receives directional
//! ambient light and reflections from the player's camera.
use super::*;
use crate::net::RifleFinish;
use bevy::gltf::GltfMaterialName;
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        render_resource::{AsBindGroup, Buffer, ShaderType, StorageBuffer, encase},
        renderer::{RenderDevice, RenderQueue},
    },
    shader::ShaderRef,
};
use rifle_models::{Owner, Tone};
use std::collections::HashMap;

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ViewSurface {
    Gear,
    Rifle(Owner),
}

#[derive(ShaderType, Clone, Copy, Default)]
struct Treatment {
    local: u32,
    hand_shadow: f32,
    wear: f32,
    paint: f32,
    /// Covers a texture that holds the colour itself: linear RGB and how much.
    cover: Vec4,
}

const SHADER: Handle<Shader> = bevy::asset::uuid_handle!("e1a70d42-dfa8-4525-ae29-c45be59cb100");

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Finish {
    #[texture(100)]
    #[sampler(101)]
    sky: Handle<Image>,
    #[storage(102, read_only, buffer)]
    light: Buffer,
    #[uniform(103)]
    treatment: Treatment,
}

impl MaterialExtension for Finish {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

type ViewMaterial = ExtendedMaterial<StandardMaterial, Finish>;

/// One small buffer shared by all finishes. Directions are in world space
/// (+X, -X, +Y, -Y, +Z, -Z), as are the two glove contact points.
#[derive(ShaderType, Clone, Copy, Default)]
struct Surroundings {
    faces: [Vec4; 6],
    thumb: Vec3,
    palm: Vec3,
    /// The flat ambient light, which enhanced lighting clears for the camera.
    ambient: Vec3,
}

#[derive(Resource, Default)]
struct Probe {
    buffer: StorageBuffer<Surroundings>,
    target: [Vec4; 6],
    next_sample: f32,
}

pub(super) fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<ViewMaterial>::default())
        .init_resource::<Probe>()
        .add_systems(
            PostUpdate,
            (sample_light, apply_finish, select_finish)
                .chain()
                .after(TransformSystems::Propagate),
        );
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wesl(include_str!("view_finish.wesl"), "view_finish.wesl"),
        )
        .expect("static shader UUID");
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .add_systems(ExtractSchedule, extract_light)
            .add_systems(Render, upload_light.in_set(RenderSystems::PrepareResources));
    }
}

/// This frame's light, copied into the render world for [`upload_light`].
#[derive(Resource)]
struct LightUpload {
    buffer: Buffer,
    light: Surroundings,
}

fn extract_light(mut commands: Commands, probe: Extract<Res<Probe>>) {
    if let Some(buffer) = probe.buffer.buffer() {
        commands.insert_resource(LightUpload {
            buffer: buffer.clone(),
            light: *probe.buffer.get(),
        });
    }
}

/// Write the light from the render thread, in order with its own submits.
/// A queue write from the main world waits for the render thread to release
/// the queue, so it held each game update until the previous frame had been
/// presented (#574).
fn upload_light(upload: Option<Res<LightUpload>>, queue: Res<RenderQueue>) {
    let Some(upload) = upload else {
        return;
    };
    let mut bytes = encase::StorageBuffer::new(Vec::<u8>::new());
    if bytes.write(&upload.light).is_ok() {
        queue.write_buffer(&upload.buffer, 0, bytes.as_ref());
    }
}

/// RGB is the local bounce colour. Alpha is the portion of the sky
/// visible in that direction. Reuse the map's spatial index, including
/// the terrain and collision mesh of imported maps.
fn surroundings(map: &Range, eye: Vec3) -> [Vec4; 6] {
    [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ]
    .map(|axis| {
        let (u, v) = axis.any_orthonormal_pair();
        let mut light = Vec4::ZERO;
        for offset in [Vec3::ZERO, u, -u, v, -v] {
            let dir = (axis + offset * 0.65).normalize();
            light += if let Some(hit) = map.ray(eye, dir, 14.) {
                let rgb = map.0.get(hit.surface).map_or(0x736750, |s| s.color);
                let tint = scene::color(rgb).to_linear().to_vec3();
                (Vec3::splat(0.13) + tint * 0.8).extend(0.)
            } else if dir.y < -0.1 {
                vec4(0.25, 0.22, 0.18, 0.)
            } else {
                vec4(0.90, 0.96, 1., 1.)
            };
        }
        light / 5.
    })
}

#[allow(clippy::too_many_arguments)]
fn sample_light(
    map: Res<Range>,
    ambient: Res<GlobalAmbientLight>,
    time: Res<Time>,
    camera: Single<&GlobalTransform, With<Camera3d>>,
    parts: Query<(&kit::ViewPart, &GlobalTransform, Option<&Visibility>)>,
    mut probe: ResMut<Probe>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let probe = &mut *probe;
    // The light field varies much more slowly than the rifle. Only the
    // reflection direction and hand pose have to track every rendered frame.
    if time.elapsed_secs() >= probe.next_sample {
        probe.target = surroundings(&map, camera.translation());
        probe.next_sample = time.elapsed_secs() + 0.10;
    }
    let blend = if probe.buffer.buffer().is_none() {
        1.
    } else {
        1. - (-time.delta_secs() * 10.).exp()
    };
    let light = probe.buffer.get_mut();
    light.ambient = ambient.color.to_linear().to_vec3() * ambient.brightness;
    for (face, target) in light.faces.iter_mut().zip(probe.target) {
        *face = face.lerp(target, blend);
    }
    // The pistol has gloves of its own; only one pair shows.
    if let Some((_, hand, _)) = parts.iter().find(|(part, _, shown)| {
        matches!(part, kit::ViewPart::Hand) && *shown != Some(&Visibility::Hidden)
    }) {
        light.thumb = hand.transform_point(vec3(-0.044, 0.026, -0.035));
        light.palm = hand.transform_point(vec3(-0.025, -0.032, 0.));
    }
    // Create the buffer once, from data. With no buffer yet `write_buffer`
    // takes that path and does not touch the queue. The render world writes
    // every later frame (`upload_light`).
    if probe.buffer.buffer().is_none() {
        probe.buffer.write_buffer(&device, &queue);
    }
}

/// Protect glass, rubber, apertures, markings and small hardware. Unknown
/// surfaces retain their authored material, even when the rifle is painted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Coat {
    Receiver,
    Metal,
    Polymer,
    Optic,
    Magazine,
}

fn coating(tone: Option<&Tone>, name: Option<&str>) -> Option<Coat> {
    use Coat::*;
    if let Some(tone) = tone {
        return match tone {
            Tone::Body => Some(Receiver),
            Tone::Stock => Some(Polymer),
            Tone::Metal => Some(Metal),
            Tone::Optic => Some(Optic),
            _ => None,
        };
    }
    Some(match name? {
        "Baked receiver"
        | "Hard anodized receiver"
        | "Satin charcoal bridge"
        | "Satin charcoal carry handle"
        | "Midnight steel receiver"
        | "Fore-end hard coat"
        | "rifle_232528" => Receiver,
        "Baked metal"
        | "Blued upper and windage wheels"
        | "Blued upper and sight drums"
        | "Milled rail and action"
        | "Graphite mounting saddles"
        | "rifle_484d4e" => Metal,
        "Baked polymer"
        | "Pebbled grip and stock"
        | "Moulded fore-end"
        | "Polymer grip and butt"
        | "Ribbed carbon launcher exterior"
        | "rifle_272821"
        | "rifle_34362c"
        | "rifle_43442e" => Polymer,
        "Blued optic housing" | "Saddle and split clamps" | "Coyote tan reflex hood" => Optic,
        "Baked magazine" | "Folded shell" | "Pressed ribs" => Magazine,
        _ => return None,
    })
}

/// The suppressed M4A1 and the M18 keep their colours, even the pistol's
/// camouflage, in the texture (`COAT` in `scripts/weapon_kit.py`).
fn baked(name: Option<&str>) -> bool {
    name.is_some_and(|name| name.starts_with("Baked "))
}

impl Coat {
    /// Reuse the authored grain, edge highlights, normals and occlusion. Change
    /// the substrate under them and let the shader break up the surface.
    fn apply(
        self,
        choice: RifleFinish,
        baked: bool,
        base: &mut StandardMaterial,
        treatment: &mut Treatment,
    ) {
        use Coat::*;
        let (rgb, blend, roughness) = match choice {
            RifleFinish::Factory => return,
            RifleFinish::Service => {
                let (tint, wear) = match self {
                    Receiver => (0x786f5c, 0.9),
                    Metal => (0x686866, 0.72),
                    Magazine => (0x96948b, 1.),
                    Polymer => (0x444638, 0.20),
                    Optic => (0x4c4941, 0.55),
                };
                treatment.wear = wear;
                (tint, 0.78, base.perceptual_roughness + 0.025)
            }
            RifleFinish::Field => {
                let (tint, coverage) = match self {
                    Receiver => (0xc1ac82, 1.),
                    Metal => (0x8c805e, 0.65),
                    Polymer => (0xb4a374, 1.),
                    Optic => (0x948560, 0.83),
                    Magazine => (0xaa946b, 0.92),
                };
                treatment.paint = coverage;
                base.metallic *= 1. - coverage * 0.90;
                (tint, coverage, base.perceptual_roughness.max(0.65))
            }
        };
        if baked {
            // Tinting would leave the old pattern under the new paint.
            let rgb = scene::color(rgb).to_linear().to_vec3();
            treatment.cover = rgb.extend(blend);
            return;
        }
        base.base_color = base
            .base_color
            .to_linear()
            .mix(&scene::color(rgb).to_linear(), blend)
            .into();
        base.perceptual_roughness = roughness;
    }
}

type Variants = [Handle<ViewMaterial>; 3];
type MaterialCache = HashMap<(AssetId<StandardMaterial>, bool, bool), Variants>;

/// All copies of a part share the same three handles, including the copies
/// waiting for a kit swap. A player changing finish only swaps a handle.
#[derive(Component)]
struct RifleSurface {
    owner: Owner,
    variants: Variants,
}

#[allow(clippy::type_complexity)]
fn apply_finish(
    mut commands: Commands,
    sky: Res<scene::SkyTexture>,
    probe: Res<Probe>,
    surfaces: Query<(
        Entity,
        &ViewSurface,
        &MeshMaterial3d<StandardMaterial>,
        Option<&Tone>,
        Option<&GltfMaterialName>,
    )>,
    originals: Res<Assets<StandardMaterial>>,
    mut materials: ResMut<Assets<ViewMaterial>>,
    mut cache: Local<MaterialCache>,
) {
    let Some(buffer) = probe.buffer.buffer() else {
        return;
    };
    if sky.is_changed() {
        for (_, material) in materials.iter_mut() {
            material.extension.sky = sky.active.clone();
        }
    }
    for (entity, surface, original, tone, name) in &surfaces {
        let Some(base) = originals.get(&original.0) else {
            continue;
        };
        let weapon = matches!(surface, ViewSurface::Rifle(_));
        let local = !matches!(surface, ViewSurface::Rifle(Owner::Remote(_)));
        let name = name.map(|n| n.0.as_str());
        let coat = coating(tone, name).filter(|_| weapon);
        let mut mesh = commands.entity(entity);
        mesh.remove::<ViewSurface>();
        if base.unlit || (!local && coat.is_none()) {
            // Keep flash cards and unpainted remote parts on the stock path.
            continue;
        }
        let variants = cache
            .entry((original.id(), weapon, local))
            .or_insert_with(|| {
                let mut make = |choice| {
                    let mut base = base.clone();
                    let mut treatment = Treatment {
                        local: u32::from(local),
                        hand_shadow: if weapon && local { 1. } else { 0. },
                        ..default()
                    };
                    if let Some(coat) = coat {
                        coat.apply(choice, baked(name), &mut base, &mut treatment);
                    }
                    materials.add(ExtendedMaterial {
                        base,
                        extension: Finish {
                            sky: sky.active.clone(),
                            light: buffer.clone(),
                            treatment,
                        },
                    })
                };
                if coat.is_some() {
                    RifleFinish::ALL.map(make)
                } else {
                    let original = make(RifleFinish::Factory);
                    std::array::from_fn(|_| original.clone())
                }
            });
        mesh.remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(variants[0].clone()));
        if let ViewSurface::Rifle(owner) = *surface
            && coat.is_some()
        {
            mesh.insert(RifleSurface {
                owner,
                variants: variants.clone(),
            });
        }
    }
}

fn select_finish(
    menu: Res<kit_menu::KitMenu>,
    link: Option<Res<net::Client>>,
    mut meshes: Query<(&RifleSurface, &mut MeshMaterial3d<ViewMaterial>)>,
) {
    let local = menu.finish(link.as_deref());
    let scores = link.as_ref().map_or(&[][..], |link| link.scores());
    for (surface, mut material) in &mut meshes {
        let choice = match surface.owner {
            Owner::Local => local,
            Owner::Remote(id) => scores
                .iter()
                .find(|row| row.id == id)
                .map_or_else(RifleFinish::default, |row| row.finish),
            Owner::Fixed => RifleFinish::Factory,
        };
        let picked = &surface.variants[choice as usize];
        if &material.0 != picked {
            material.0 = picked.clone();
        }
    }
}

#[test]
fn all_modular_rifles_and_magazines_have_paintable_surfaces_without_coating_the_glass() {
    for (name, required) in [
        ("rifle-charcoal", Coat::Receiver),
        ("rifle-carbon", Coat::Receiver),
        ("rifle-midnight", Coat::Receiver),
        ("rifle-coyote", Coat::Receiver),
        ("magazine-charcoal", Coat::Magazine),
        ("magazine-coyote", Coat::Magazine),
        ("magazine-midnight", Coat::Magazine),
        ("rifle-sopmod", Coat::Receiver),
        ("rifle-sopmod", Coat::Metal),
        ("rifle-sopmod", Coat::Polymer),
        ("magazine-sopmod", Coat::Magazine),
        ("pistol-m18", Coat::Receiver),
        ("pistol-m18", Coat::Polymer),
        ("magazine-m18", Coat::Magazine),
    ] {
        let model = gltf::Gltf::open(format!("assets/kit/{name}.glb")).unwrap();
        assert!(
            model
                .materials()
                .any(|m| coating(None, m.name()) == Some(required)),
            "{name}"
        );
    }
    for protected in [
        "Blue optical coating",
        "Coated reflex glass",
        "Front sight index",
        "Butt pad rubber",
        "Oxidized recess",
        // Sights, rubber, steel and markings of the baked weapons.
        "rifle-sopmod",
        "pistol-m18",
        "magazine-m18",
    ] {
        assert_eq!(coating(None, Some(protected)), None);
    }
    for tone in [Tone::Lens, Tone::OliveLens, Tone::Rubber] {
        assert_eq!(coating(Some(&tone), None), None);
    }
    for (index, finish) in RifleFinish::ALL.into_iter().enumerate() {
        assert_eq!(finish as usize, index);
        let mut base = StandardMaterial {
            base_color: scene::color(0x424548),
            metallic: 0.6,
            ..default()
        };
        let original = base.clone();
        let mut treatment = Treatment::default();
        Coat::Receiver.apply(finish, false, &mut base, &mut treatment);
        assert_eq!(
            base.base_color == original.base_color,
            finish == RifleFinish::Factory
        );
        assert_eq!(treatment.paint > 0., finish == RifleFinish::Field);
        assert_eq!(treatment.wear > 0., finish == RifleFinish::Service);
        assert_eq!(
            base.metallic < original.metallic,
            finish == RifleFinish::Field
        );
        // A baked weapon is covered, so its own colours do not shine through.
        let (mut base, mut treatment) = (original.clone(), Treatment::default());
        Coat::Receiver.apply(finish, true, &mut base, &mut treatment);
        assert_eq!(base.base_color, original.base_color);
        assert_eq!(treatment.cover.w > 0.7, finish != RifleFinish::Factory);
    }
}

#[test]
fn a_nearby_wall_replaces_the_sky_only_on_its_side() {
    let mut map = Range::layout();
    let eye = vec3(0., 100., 0.);
    let open = surroundings(&map, eye);
    map.block("wall", eye + Vec3::X * 2., vec3(0.2, 4., 4.), 0xb54b31);
    let sheltered = surroundings(&map, eye);
    assert!(open[0].w > 0.5);
    assert_eq!(sheltered[0].w, 0.);
    assert!(sheltered[0].x > sheltered[0].z);
    assert_eq!(sheltered[1..], open[1..]);
    assert_eq!(sheltered[2].w, 1.);
    assert_eq!(sheltered[3].w, 0.);
}
