use super::mesh_edit::{self, MeshAddress};
use super::*;
use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::render::occlusion_culling::OcclusionCulling;
pub fn color(rgb: u32) -> Color {
    Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub const SHADOW_MAP_SIZE: usize = 4096;
pub const SHADOW_DEPTH_BIAS: f32 = 0.015;
pub const SHADOW_NORMAL_BIAS: f32 = 0.85;
pub const TEXTURE_ANISOTROPY: u16 = 8;
pub const WORLD_MSAA: Msaa = Msaa::Sample4;

/// How the world camera smooths edges (#171). MSAA 4× is the default.
/// Temporal anti-aliasing also calms shimmering on foliage, railings and
/// distant masonry in motion, at the cost of some blur and possible
/// ghosting. It is opt-in through `anti_aliasing = taa` in settings.cfg, so
/// both can be compared on the same machine.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum AntiAliasing {
    #[default]
    Msaa,
    Taa,
}
impl AntiAliasing {
    pub fn parse(name: &str) -> Option<Self> {
        [Self::Msaa, Self::Taa]
            .into_iter()
            .find(|aa| name.eq_ignore_ascii_case(aa.label()))
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Msaa => "msaa",
            Self::Taa => "taa",
        }
    }
}

/// Puts the chosen [`AntiAliasing`] on the world camera. TAA needs MSAA off
/// and brings camera jitter and depth and motion-vector prepasses, which
/// switching back removes so the view stops jittering.
pub(super) fn apply_anti_aliasing(
    aa: Res<AntiAliasing>,
    cameras: Query<(Entity, Has<TemporalAntiAliasing>), With<Camera3d>>,
    mut commands: Commands,
) {
    use bevy::core_pipeline::prepass::MotionVectorPrepass;
    use bevy::render::camera::{MipBias, TemporalJitter};
    for (camera, has_taa) in &cameras {
        match *aa {
            AntiAliasing::Taa if !has_taa => {
                commands
                    .entity(camera)
                    .insert((Msaa::Off, TemporalAntiAliasing::default()));
            }
            AntiAliasing::Msaa if has_taa => {
                commands
                    .entity(camera)
                    .remove::<(
                        TemporalAntiAliasing,
                        TemporalJitter,
                        MipBias,
                        DepthPrepass,
                        MotionVectorPrepass,
                    )>()
                    .insert(WORLD_MSAA);
            }
            _ => {}
        }
    }
}

/// Whether the world camera skips scenery hidden behind walls and terrain
/// (#169), from `occlusion_culling = true` in settings.cfg. Off by default
/// while Bevy marks its occlusion culling experimental.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct HiddenScenery {
    pub cull: bool,
}

fn direct_output() -> bool {
    !std::env::var("FC_STOCK_RENDERER").is_ok_and(|v| v == "1")
}

/// Keep GPU instancing but issue the draws directly on Apple silicon.
/// A camera-only override misses the six independent views of each point
/// light shadow. Limit the mode after Bevy has detected GPU capabilities.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(super) fn configure_draws(app: &mut App, hidden: HiddenScenery) {
    use bevy::render::{
        RenderApp, RenderStartup,
        batching::gpu_preprocessing::{GpuPreprocessingMode, GpuPreprocessingSupport},
        init_gpu_resource,
    };
    // Occlusion culling uses the GPU-generated indirect draw counts.
    if hidden.cull || !direct_output() {
        return;
    }
    app.sub_app_mut(RenderApp).add_systems(
        RenderStartup,
        (|mut support: ResMut<GpuPreprocessingSupport>| {
            support.max_supported_mode = support.min(GpuPreprocessingMode::PreprocessingOnly);
        })
        .after(init_gpu_resource::<GpuPreprocessingSupport>),
    );
}

/// Puts Bevy's GPU occlusion culling on the world camera when
/// [`HiddenScenery`] asks for it. Meshes that last frame's depth proves
/// hidden are skipped, and any that turn out visible are still drawn in the
/// same frame, so peeking round a corner does not pop. Culling needs a depth
/// prepass, which TAA also uses: this runs after [`apply_anti_aliasing`] and
/// puts the prepass back if switching to MSAA removed it. Shadow views and
/// collision are unaffected.
pub(super) fn apply_occlusion_culling(
    hidden: Res<HiddenScenery>,
    cameras: Query<(Entity, Has<OcclusionCulling>, Has<DepthPrepass>), With<Camera3d>>,
    mut commands: Commands,
) {
    if !hidden.cull {
        return;
    }
    for (camera, culling, depth) in &cameras {
        if !(culling && depth) {
            commands
                .entity(camera)
                .insert((DepthPrepass, OcclusionCulling));
        }
    }
}

/// Only High draws the full atlas. The lighter presets keep the same shadow
/// range with half the resolution, so every preset shows the same shadows.
pub(super) fn shadow_map_size(detail: Detail) -> usize {
    if detail == Detail::High {
        SHADOW_MAP_SIZE
    } else {
        SHADOW_MAP_SIZE / 2
    }
}

#[derive(Default)]
pub(super) struct ShadowBudget {
    reduced: bool,
    seconds: f32,
}

impl ShadowBudget {
    // Bevy's PCSS light size controls the blocker search and penumbra width.
    // A wider search produces visible grain on sunlit walls with MSAA.
    // Keep the cheaper fixed filter whenever we reduce shadow resolution.
    fn sun_soft_shadow_size(&self, detail: Detail, pcss: bool) -> Option<f32> {
        (pcss && !self.reduced && shadow_map_size(detail) == SHADOW_MAP_SIZE).then_some(3.0)
    }

    fn update(&mut self, target: Option<u16>, dt: f32) {
        let Some(fps) = target else {
            *self = Self::default();
            return;
        };
        // Ignore loading pauses. Require sustained pressure and much longer
        // headroom before reallocating the directional shadow array.
        let ratio = dt * f32::from(fps);
        if dt > 0.2 {
            return;
        }
        let pressure = if self.reduced {
            ratio < 0.80
        } else {
            ratio > 1.10
        };
        self.seconds = (self.seconds + if pressure { dt } else { -dt * 2. }).max(0.);
        if self.seconds >= if self.reduced { 8. } else { 2. } {
            self.reduced = !self.reduced;
            self.seconds = 0.;
        }
    }
}

fn shadow_filter(detail: Detail) -> bevy::light::ShadowFilteringMethod {
    if detail == Detail::High {
        default()
    } else {
        bevy::light::ShadowFilteringMethod::Gaussian3x3
    }
}

pub(super) fn shadow_quality(
    detail: Res<Detail>,
    settings: Res<super::settings::Settings>,
    (time, cap): (Res<Time<Real>>, Res<super::frame_cap::FrameCap>),
    mut budget: Local<ShadowBudget>,
    mut lights: Query<(&mut bevy::light::CascadeShadowConfig, &mut DirectionalLight)>,
    mut map: ResMut<bevy::light::DirectionalLightShadowMap>,
    mut filters: Query<&mut bevy::light::ShadowFilteringMethod, With<Camera3d>>,
) {
    if detail.is_changed() {
        for mut filter in &mut filters {
            filter.set_if_neq(shadow_filter(*detail));
        }
    }
    let target = if *detail == Detail::High {
        None
    } else {
        settings.dynamic().fps
    };
    let was_reduced = budget.reduced;
    budget.update(
        target,
        (time.delta_secs() - cap.waited.as_secs_f32()).max(0.),
    );
    // The budget shortens the range and keeps the map's resolution, so the
    // contact shadows never drop to a 1024 px map.
    let size = shadow_map_size(*detail);
    if map.size != size {
        map.size = size;
    }
    let soft_shadow_size = budget.sun_soft_shadow_size(*detail, settings.pcss);
    for (mut config, mut sun) in &mut lights {
        if sun.soft_shadow_size != soft_shadow_size {
            sun.soft_shadow_size = soft_shadow_size;
        }
        if detail.is_changed() || budget.reduced != was_reduced || config.is_added() {
            *config = cascade_config(*detail, budget.reduced);
        }
    }
}

#[test]
fn shadow_budget_ignores_hitches_and_requires_sustained_headroom() {
    let mut budget = ShadowBudget::default();
    assert_eq!(budget.sun_soft_shadow_size(Detail::High, false), None);
    assert!(budget.sun_soft_shadow_size(Detail::High, true).is_some());
    assert_eq!(budget.sun_soft_shadow_size(Detail::Balanced, true), None);
    assert_eq!(budget.sun_soft_shadow_size(Detail::Performance, true), None);
    budget.update(Some(60), 3.);
    assert!(!budget.reduced);
    for _ in 0..90 {
        budget.update(Some(60), 0.025);
    }
    assert!(budget.reduced);
    assert_eq!(budget.sun_soft_shadow_size(Detail::High, true), None);
    for _ in 0..200 {
        budget.update(Some(60), 0.01);
    }
    assert!(budget.reduced);
    for _ in 0..650 {
        budget.update(Some(60), 0.01);
    }
    assert!(!budget.reduced);
    assert!(budget.sun_soft_shadow_size(Detail::High, true).is_some());
    assert_eq!(
        cascade_config(Detail::High, true).bounds[0],
        cascade_config(Detail::High, false).bounds[0]
    );
}
/// Meshes under this entity cast no shadow: low ground foliage, whose
/// alpha-tested shadows cost every cascade a pass but barely show.
#[derive(Component)]
pub struct CastsNoShadow;

/// Static planting with bounded wind motion, suitable for terrain occlusion.
#[derive(Component)]
pub(super) struct TerrainPlant;

/// All the meshes of a tree share one shadow decision, including its
/// trunk and wind-blown branches and either of its two model tiers.
#[derive(Component)]
pub(super) struct TreeCaster(pub Entity);

pub(super) fn mark_scenery_meshes(
    mut commands: Commands,
    added: Query<Entity, Added<Mesh3d>>,
    parents: Query<&ChildOf>,
    shadowless: Query<(), With<CastsNoShadow>>,
    trees: Query<(), With<TreeLod>>,
    models: Query<(), With<wall_visibility::ModelVisibility>>,
) {
    for entity in &added {
        for ancestor in parents.iter_ancestors(entity) {
            if models.contains(ancestor) {
                commands
                    .entity(entity)
                    .insert(wall_visibility::ModelVisibility::default());
            }
            if shadowless.contains(ancestor) {
                commands
                    .entity(entity)
                    .insert((bevy::light::NotShadowCaster, TerrainPlant));
                break;
            }
            if trees.contains(ancestor) {
                commands.entity(entity).insert(TreeCaster(ancestor));
                break;
            }
        }
    }
}

/// Texture scroll, in U per second, for a converted map's flowing water.
/// GR1 lays river and waterfall textures with U falling downstream (#148).
fn flow_speed(material: &str) -> Option<f32> {
    let name = material.to_ascii_lowercase();
    if name.contains("waterfall") && !name.contains("foam") && !name.contains("spray") {
        Some(0.6)
    } else if name.contains("river") && !name.contains("riverside") {
        Some(0.2)
    } else {
        None
    }
}

/// A map mesh whose water texture scrolls at this speed.
#[derive(Component)]
pub struct Flowing(f32);

pub(super) fn find_flowing_water(
    mut commands: Commands,
    added: Query<(Entity, &bevy::gltf::GltfMaterialName), Added<bevy::gltf::GltfMaterialName>>,
) {
    for (entity, name) in &added {
        if let Some(speed) = flow_speed(name) {
            commands.entity(entity).insert(Flowing(speed));
        }
    }
}

/// The fir's dead-branch cards hang loose beside its bare lower trunk, so they
/// read as slivers floating in the air; the tree is drawn without them.
const LOOSE_TREE_PARTS: [&str; 1] = ["fir_tree_01_dead_branches"];

pub(super) fn hide_loose_tree_parts(
    mut commands: Commands,
    added: Query<(Entity, &bevy::gltf::GltfMaterialName), Added<bevy::gltf::GltfMaterialName>>,
) {
    for (entity, name) in &added {
        if LOOSE_TREE_PARTS.contains(&name.0.as_str()) {
            commands.entity(entity).insert(Visibility::Hidden);
        }
    }
}

/// The materials of the Embassy's street kerbs and pavements, lent to the
/// models that continue them.
#[derive(Resource)]
pub(super) struct StreetStone(Vec<(&'static str, Handle<StandardMaterial>)>);

/// Their colours in the map's palette, by the name the models use.
const STREET_STONE: [(u32, &str); 3] = [
    (0x909090, "Street Kerb"),
    (0xbfa987, "Street Paving"),
    (0x986451, "Street Bricks"),
];

/// The dropped kerb, the corner at the tunnel and the station square wear the
/// very stone of the street around them (scripts/make-embassy-street-stone.py).
pub(super) fn share_street_stone(
    mut commands: Commands,
    street: Option<Res<StreetStone>>,
    added: Query<
        (Entity, &bevy::gltf::GltfMaterialName, &Mesh3d),
        Added<bevy::gltf::GltfMaterialName>,
    >,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(street) = street else {
        return;
    };
    for (entity, name, mesh) in &added {
        let Some((_, stone)) = street.0.iter().find(|(n, _)| *n == name.0) else {
            continue;
        };
        // The stone's depth map needs tangents.
        if let Some(mut mesh) = meshes.get_mut(&mesh.0)
            && !mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT)
            && let Err(e) = mesh.generate_tangents()
        {
            warn!("street stone without relief: {e}");
        }
        commands
            .entity(entity)
            .insert(MeshMaterial3d(stone.clone()));
    }
}

pub(super) fn flow_water(
    time: Res<Time>,
    water: Query<(&Flowing, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (flow, material) in &water {
        if let Some(mut material) = materials.get_mut(&material.0) {
            material.uv_transform.translation.x = (time.elapsed_secs() * flow.0).fract();
        }
    }
}

/// The systems that place the world camera each frame: the player's view,
/// then the menu flythrough, killcam, spectator or replay view that may
/// replace it. Shadows and detail chosen from the camera must wait for all
/// of them, or on some frames they follow the player's eye while the picture
/// comes from the other view, and trees and hedges swap models back and forth.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct PlaceCamera;

/// Picks tree tiers and hedge meshes from the view the frame is drawn from.
pub(super) fn add_view_detail(app: &mut App) {
    app.add_systems(Update, (tree_lods, mesh_details).after(PlaceCamera));
}

/// Camera distances where a fir or pine switches to the distant model, and
/// where a shadowless impostor replaces that model (#139).
pub const NEAR_TREE: f32 = 32.;
pub const SHADOWED_TREE: f32 = 50.;
const TREE_HYSTERESIS: f32 = 2.;

/// The two mesh tiers and a shadowless octahedral impostor. Backdrop
/// trees have only the second mesh tier, even when approached in the editor.
#[derive(Component)]
pub struct TreeLod {
    levels: [Option<Entity>; 3],
    shown: usize,
    frame: Option<usize>,
    /// Beyond the standard impostor range a large tree keeps its 3D model
    /// but, like the impostor it replaces, casts no shadow (#968).
    pub(super) shadowless: bool,
}

fn spawn_tree_lods<'a>(
    commands: &'a mut ChildSpawnerCommands,
    pose: Transform,
    near: Option<&Handle<WorldAsset>>,
    distant: &Handle<WorldAsset>,
) -> EntityCommands<'a> {
    let mut tree = commands.spawn((pose, Visibility::default()));
    let mut levels = [None; 3];
    tree.with_children(|models| {
        levels[0] = near.map(|asset| models.spawn(WorldAssetRoot(asset.clone())).id());
        let mut mid = models.spawn(WorldAssetRoot(distant.clone()));
        if near.is_some() {
            mid.insert(Visibility::Hidden);
        } else {
            mid.insert(CastsNoShadow);
        }
        levels[1] = Some(mid.id());
        levels[2] = Some(
            models
                .spawn((
                    Transform::default(),
                    Visibility::Hidden,
                    bevy::light::NotShadowCaster,
                ))
                .id(),
        );
    });
    tree.insert(TreeLod {
        levels,
        shown: usize::from(near.is_none()),
        frame: None,
        shadowless: false,
    });
    tree
}

// Full sphere, Y up. The lower hemisphere folds over the four edges
// of the equatorial diamond. Quantize to the nearest texel centre.
const GRID: usize = 16;
fn fir_frame(direction: Vec3) -> usize {
    let p = direction / direction.abs().element_sum().max(f32::EPSILON);
    let mut uv = vec2(p.x, p.z);
    if p.y < 0. {
        uv = (Vec2::ONE - vec2(p.z.abs(), p.x.abs())) * uv.signum();
    }
    let tile = ((uv + Vec2::ONE) * (GRID as f32 * 0.5))
        .as_uvec2()
        .min(UVec2::splat(GRID as u32 - 1));
    tile.y as usize * GRID + tile.x as usize
}

fn fir_view(frame: usize) -> Vec3 {
    let uv = (vec2((frame % GRID) as f32, (frame / GRID) as f32) + 0.5) * (2. / GRID as f32) - 1.;
    let y = 1. - uv.abs().element_sum();
    let xz = if y < 0. {
        (Vec2::ONE - vec2(uv.y.abs(), uv.x.abs())) * uv.signum()
    } else {
        uv
    };
    vec3(xz.x, y, xz.y).normalize()
}

pub(super) struct FirAtlas {
    material: Handle<StandardMaterial>,
    cards: Vec<Handle<Mesh>>,
}

impl FirAtlas {
    fn new(
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        images: &mut Assets<Image>,
    ) -> Self {
        let atlas = image::load_from_memory(include_bytes!("../assets/kit/fir-octa.png"))
            .expect("bundled fir atlas");
        let texture = images.add(Image::from_dynamic(atlas, true, default()));
        let material = materials.add(StandardMaterial {
            base_color_texture: Some(texture),
            alpha_mode: AlphaMode::Mask(0.18),
            perceptual_roughness: 0.95,
            ..default()
        });
        let cards = (0..GRID * GRID)
            .map(|frame| {
                let mut card = Mesh::from(Rectangle::new(10., 20.));
                let offset = vec2((frame % GRID) as f32, (frame / GRID) as f32);
                if let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) =
                    card.attribute_mut(Mesh::ATTRIBUTE_UV_0)
                {
                    for uv in uvs {
                        *uv = ((Vec2::from(*uv) + offset) / GRID as f32).to_array();
                    }
                }
                // Keep the canopy lit from above regardless of viewing azimuth.
                let view = fir_view(frame);
                let normal = [0., view.xz().length(), view.y];
                card.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![normal; 4]);
                meshes.add(card)
            })
            .collect();
        Self { material, cards }
    }
}

/// `size` is the tree's scale: a larger tree holds its 3D model longer
/// before the flat impostor, as far as it looks nearer (#968). The near
/// model keeps its fixed range, which bounds the cost of full detail.
fn tree_level(distance: f32, shown: usize, size: f32) -> usize {
    let bounds = [NEAR_TREE, SHADOWED_TREE * size.max(1.)];
    let mut level = shown;
    while level > 0 && distance < bounds[level - 1] - TREE_HYSTERESIS {
        level -= 1;
    }
    while level < 2 && distance > bounds[level] + TREE_HYSTERESIS {
        level += 1;
    }
    level
}

#[allow(clippy::too_many_arguments)]
pub(super) fn tree_lods(
    camera: Single<(&Transform, &Projection), With<Camera3d>>,
    mut trees: Query<(&Transform, &mut TreeLod)>,
    mut visibility: Query<&mut Visibility>,
    mut commands: Commands,
    mut atlas: Local<Option<FirAtlas>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let eye = camera.0.translation;
    // A scope or binoculars choose the tier for the apparent distance (#972).
    let scale = distance_scale(camera.1);
    for (pose, mut tree) in &mut trees {
        let distance = eye.distance(pose.translation) * scale;
        let level = tree_level(distance, tree.shown, pose.scale.max_element())
            .max(usize::from(tree.levels[0].is_none()));
        let shadowless = level == 1 && distance > SHADOWED_TREE;
        if tree.shadowless != shadowless {
            tree.shadowless = shadowless;
        }
        if level == 2 {
            let center = Vec3::Y * 9.5;
            let local_eye = (pose.rotation.inverse() * (eye - pose.translation)) / pose.scale;
            let frame = fir_frame(local_eye - center);
            if tree.frame != Some(frame) {
                let atlas = atlas
                    .get_or_insert_with(|| FirAtlas::new(&mut meshes, &mut materials, &mut images));
                let mut card = commands.entity(tree.levels[2].unwrap());
                // A frame change only replaces the geometry. Keep the canopy
                // extension installed when the camera moves around the tree.
                if tree.frame.is_none() {
                    card.insert((MeshMaterial3d(atlas.material.clone()), foliage::Canopy));
                }
                card.insert((
                    Mesh3d(atlas.cards[frame].clone()),
                    Transform::from_translation(center).looking_to(-fir_view(frame), Vec3::Y),
                ));
                tree.frame = Some(frame);
            }
        }
        if level == tree.shown {
            continue;
        }
        for (index, &model) in tree.levels.iter().enumerate() {
            if let Some(model) = model
                && let Ok(mut shown) = visibility.get_mut(model)
            {
                shown.set_if_neq(if index == level {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        }
        tree.shown = level;
    }
}

fn cascade_config(detail: Detail, reduced: bool) -> bevy::light::CascadeShadowConfig {
    bevy::light::CascadeShadowConfigBuilder {
        num_cascades: if reduced || detail != Detail::High {
            3
        } else {
            4
        },
        minimum_distance: 0.1,
        first_cascade_far_bound: 8.5,
        maximum_distance: if reduced { 90. } else { 140. },
        overlap_proportion: 0.25,
    }
    .build()
}
#[derive(Component)]
pub struct Rifle;
#[derive(Component)]
pub struct Reticle;

#[derive(Component)]
pub struct Flash;
#[derive(Component)]
pub struct Moving;
/// The leaf of the map's door with this index, drawn where it stands (#270).
#[derive(Component)]
pub struct DoorLeaf(pub usize);
/// Each pane switches between immutable finishes shared by its tint (#366).
#[derive(Component)]
pub struct WindowPane {
    pub index: usize,
    whole: Handle<StandardMaterial>,
    cracked: Handle<StandardMaterial>,
}

impl WindowPane {
    pub(super) fn appearance(
        &self,
        state: sim::glass::State,
    ) -> (super::glazing::Glazing, Visibility) {
        let glass = if state == sim::glass::State::Cracked {
            &self.cracked
        } else {
            &self.whole
        };
        let visible = if state.broken() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        (super::glazing::Glazing(glass.clone()), visible)
    }
}

/// Specular reflectance of ground, grass and converted map scenery (#809).
/// Bevy's default of 0.5 gives f0 = 0.04, but a grazing reflectance of 1
/// (f90 = saturate(49.5·f0)). Rough ground then still turns white when the
/// player looks toward the sun. At 0.2 the grazing term is about 0.32, so
/// sunlit grass and soil stay matte.
pub const MATTE_REFLECTANCE: f32 = 0.2;

/// Bevy's grazing Fresnel term f90 for a dielectric `reflectance`:
/// f0 = 0.16·r² and f90 = saturate(49.5·f0) (pbr_lighting.wgsl).
#[cfg(test)]
fn grazing_fresnel(reflectance: f32) -> f32 {
    (49.5 * 0.16 * reflectance * reflectance).min(1.)
}

/// A solid that is ground cover rather than a built surface.
fn is_ground(name: &str) -> bool {
    matches!(name, "grass" | "lawn" | "ground" | "bank" | "terrain")
}

/// Marks the converted map's own scene (a `visual_scene` GLB). Its art
/// has only diffuse colour, so every rough, opaque dielectric in it gets
/// the matte reflectance.
#[derive(Component)]
pub struct ConvertedScenery;

/// Root of a named, removable object in the map's own GLB.
#[derive(Component)]
pub(super) struct SceneObjectNode(pub(super) String);

fn object_visibility(removed: bool) -> Visibility {
    if removed {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    }
}

fn bind_scene_objects(
    ready: On<bevy::world_serialization::WorldInstanceReady>,
    children: Query<&Children>,
    names: Query<&Name>,
    map: Res<Range>,
    mut commands: Commands,
) {
    for entity in children.iter_descendants(ready.entity) {
        let Ok(name) = names.get(entity) else {
            continue;
        };
        if let Some(object) = map.5.scene_objects.get(name.as_str()) {
            commands.entity(entity).insert((
                SceneObjectNode(name.as_str().to_owned()),
                object_visibility(object.removed),
            ));
        }
    }
}

/// The primary Country creek ripple in creek.wesl has k = 2.3 and
/// angular frequency 1.6 * sqrt(k). Its phase moves downstream along +Z.
const COUNTRY_CURRENT: f32 = 1.6 / 1.5165751;
const WATERWHEEL_BUCKETS: f64 = 20.;

#[derive(Component)]
pub(super) struct Waterwheel {
    pub(super) pivot: Vec3,
    pub(super) radius: f32,
}

impl Waterwheel {
    fn turns(&self, seconds: f64) -> f64 {
        // A loaded wheel moves more slowly at the rim than the water feeding it.
        seconds * f64::from(COUNTRY_CURRENT * 0.75 / self.radius) / std::f64::consts::TAU
    }

    pub(super) fn bucket(&self, seconds: f64) -> u64 {
        (self.turns(seconds) * WATERWHEEL_BUCKETS + 0.5).floor() as u64
    }

    fn pose(&self, seconds: f64) -> Transform {
        let angle = (self.turns(seconds).fract() * std::f64::consts::TAU) as f32;
        // The creek pushes the bottom blades downstream along +Z.
        let rotation = Quat::from_rotation_x(-angle);
        // The GLB batches use world coordinates. Rotate the node around the
        // centre of both rims without translating the installed shaft.
        Transform::from_translation(self.pivot - rotation * self.pivot).with_rotation(rotation)
    }
}

fn bind_waterwheel(
    ready: On<bevy::world_serialization::WorldInstanceReady>,
    children: Query<&Children>,
    names: Query<&Name>,
    materials: Query<&bevy::gltf::GltfMaterialName>,
    bounds: Query<&bevy::camera::primitives::Aabb>,
    mut commands: Commands,
) {
    // Only animate the grouped wheel in scenes with a river.
    if !children.iter_descendants(ready.entity).any(|entity| {
        materials
            .get(entity)
            .is_ok_and(|mat| mat.0 == "Country River")
    }) {
        return;
    }
    let Some(wheel) = children.iter_descendants(ready.entity).find(|&entity| {
        names
            .get(entity)
            .is_ok_and(|name| name.as_str() == "waterwheel")
    }) else {
        return;
    };
    let (min, max) = children
        .iter_descendants(wheel)
        .filter_map(|entity| bounds.get(entity).ok())
        .fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(min, max), part| (min.min(part.min().into()), max.max(part.max().into())),
        );
    let radius = (max.y - min.y) * 0.5;
    if radius.is_finite() && radius > 0.25 {
        commands.entity(wheel).insert(Waterwheel {
            pivot: (min + max) * 0.5,
            radius,
        });
    }
}

pub(super) fn turn_waterwheels(time: Res<Time>, mut wheels: Query<(&Waterwheel, &mut Transform)>) {
    for (wheel, mut pose) in &mut wheels {
        *pose = wheel.pose(time.elapsed_secs_f64());
    }
}

#[test]
fn undershot_wheel_follows_the_country_current_around_its_axle() {
    let wheel = Waterwheel {
        pivot: vec3(1.9, 1.9, 54.),
        radius: 1.84,
    };
    let pose = wheel.pose(1.);
    assert!(pose.transform_point(wheel.pivot).distance(wheel.pivot) < 1e-4);
    let rim_bottom = wheel.pivot - Vec3::Y * wheel.radius;
    assert!(pose.transform_point(rim_bottom).z > rim_bottom.z);
    assert_eq!(wheel.bucket(0.), 0);
    assert!(wheel.bucket(1.) >= 1);
}

/// Makes the materials of converted map scenery matte as their meshes
/// appear. Drops any roughness map that was derived from the colour texture:
/// the converter writes none, and a derived map would make the flat
/// parts glossier again.
pub(super) fn matte_converted_scenery(
    added: Query<
        (Entity, &MeshMaterial3d<StandardMaterial>),
        Added<MeshMaterial3d<StandardMaterial>>,
    >,
    parents: Query<&ChildOf>,
    roots: Query<(), With<ConvertedScenery>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if roots.is_empty() {
        return;
    }
    for (entity, material) in &added {
        if !parents.iter_ancestors(entity).any(|a| roots.contains(a)) {
            continue;
        }
        if materials.get(&material.0).is_some_and(needs_matte) {
            let mut material = materials.get_mut(&material.0).expect("checked above");
            make_matte(&mut material);
        }
    }
}

fn needs_matte(material: &StandardMaterial) -> bool {
    material.metallic < 0.1
        && material.perceptual_roughness >= 0.7
        && !matches!(material.alpha_mode, AlphaMode::Blend | AlphaMode::Add)
        && (material.reflectance > MATTE_REFLECTANCE
            || material.metallic_roughness_texture.is_some())
}

fn make_matte(material: &mut StandardMaterial) {
    material.reflectance = MATTE_REFLECTANCE;
    material.metallic_roughness_texture = None;
}

/// How a whole pane of `rgb` looks: clear enough to spot a soldier behind
/// it, with a glossy surface that catches the sky. A cracked pane clouds.
pub fn glass_material(rgb: u32, cracked: bool) -> StandardMaterial {
    let tint = color(rgb).to_srgba();
    let (lift, alpha) = if cracked { (0.35, 0.55) } else { (0., 0.22) };
    StandardMaterial {
        base_color: Color::srgba(
            tint.red + (1. - tint.red) * lift,
            tint.green + (1. - tint.green) * lift,
            tint.blue + (1. - tint.blue) * lift,
            alpha,
        ),
        perceptual_roughness: if cracked { 0.4 } else { 0.05 },
        reflectance: 0.6,
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        ..default()
    }
}

#[derive(Component)]
pub enum Concealment {
    Plants,
    Markers,
}

pub fn concealment(controls: Res<Controls>, mut query: Query<(&Concealment, &mut Visibility)>) {
    for (group, mut visible) in &mut query {
        let show = controls.reveal == matches!(group, Concealment::Markers);
        visible.set_if_neq(if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

// Keep UI, crosshair and menus at window resolution. Limit only the
// 3D framebuffer, whose shading cost otherwise scales with Retina pixels.
#[derive(Resource)]
pub(super) struct WorldImage(pub(super) Handle<Image>);

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Detail {
    /// The fewest effects that still show every player the same cover.
    Performance,
    /// Classic lighting with the effects that cost little; the default.
    #[default]
    Balanced,
    /// Every effect, HDR lighting included.
    High,
}
impl Detail {
    pub const ALL: [Self; 3] = [Self::Performance, Self::Balanced, Self::High];

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|preset| name.eq_ignore_ascii_case(preset.label()))
    }

    /// Reads a `graphics` value saved before Balanced existed, when the
    /// presets were Performance, High and Native.
    pub fn parse_legacy(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "performance" => Some(Self::Performance),
            "high" => Some(Self::Balanced),
            "native" => Some(Self::High),
            _ => None,
        }
    }

    pub fn cycle(&mut self) {
        *self = match self {
            Self::Performance => Self::Balanced,
            Self::Balanced => Self::High,
            Self::High => Self::Performance,
        };
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Performance => "Performance",
            Self::Balanced => "Balanced",
            Self::High => "High",
        }
    }
}
/// The world image for a window: the preset's resolution, then `scale` of
/// that on each side for dynamic resolution (#168).
fn world_size(size: UVec2, detail: Detail, scale: f32) -> UVec2 {
    let size = size.max(UVec2::ONE).as_vec2();
    let budget = match detail {
        Detail::High => f32::INFINITY,
        Detail::Balanced => 4_608_000.,
        Detail::Performance => 2_304_000.,
    };
    let ratio = (budget / (size.x * size.y)).sqrt().min(1.) * scale.clamp(0.05, 1.);
    (size * ratio).round().as_uvec2().max(UVec2::ONE)
}

pub(super) fn world_texture(size: UVec2) -> Image {
    use bevy::render::render_resource::TextureFormat;
    Image::new_target_texture(
        size.x,
        size.y,
        TextureFormat::Rgba8Unorm,
        Some(TextureFormat::Rgba8UnormSrgb),
    )
}

pub(super) fn resize_world(
    window: Single<&Window>,
    target: Res<WorldImage>,
    detail: Res<Detail>,
    dynamic: Res<dynamic_res::DynamicRes>,
    mut images: ResMut<Assets<Image>>,
    #[cfg(target_os = "macos")] camera: Single<Entity, With<Camera3d>>,
    #[cfg(target_os = "macos")] mut commands: Commands,
    #[cfg(target_os = "macos")] mut was_performance: Local<Option<bool>>,
) {
    #[cfg(target_os = "macos")]
    {
        let performance = *detail == Detail::Performance;
        if was_performance
            .replace(performance)
            .is_some_and(|was| was != performance)
        {
            // The direct MSAA resolve can corrupt geometry on Metal when a
            // live preset switch changes the world's render path.
            commands
                .entity(*camera)
                .remove::<bevy::core_pipeline::direct_output::DirectOutput>();
        }
    }
    let size = world_size(window.physical_size(), *detail, dynamic.scale);
    if images.get(&target.0).is_some_and(|im| im.size() != size) {
        *images.get_mut(&target.0).unwrap() = world_texture(size);
    }
}

#[derive(Component)]
pub(super) struct HitArc(usize, f32);

fn bearing(source: Vec3, yaw: f32) -> f32 {
    let relative = Quat::from_rotation_y(-yaw) * source;
    relative.x.atan2(-relative.z)
}

pub(super) fn hit_arcs(
    player: Res<Player>,
    controls: Res<Controls>,
    watch: Res<super::watch::Watch>,
    mut arcs: Query<(
        &HitArc,
        &mut UiTransform,
        &mut BackgroundColor,
        &mut Visibility,
    )>,
) {
    for (segment, mut transform, mut color, mut visible) in &mut arcs {
        let Some((source, at)) = controls.incoming[segment.0]
            .filter(|(_, t)| watch.loose.is_none() && controls.elapsed - t < 1.1)
        else {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        };
        let strength = ((1.1 - (controls.elapsed - at)) / 0.78).clamp(0., 1.);
        let angle = bearing(source, player.yaw) + segment.1 * 0.48;
        let (sin, cos) = angle.sin_cos();
        transform.translation = bevy::ui::Val2 {
            x: px(sin * 94.),
            y: px(-cos * 94.),
        };
        transform.rotation = Rot2::radians(angle);
        let taper = 1. - 0.84 * segment.1.abs();
        transform.scale = vec2(1., taper);
        color.0 = Color::srgba(1., 0.12, 0.055, strength * (0.6 + 0.4 * taper));
        visible.set_if_neq(Visibility::Inherited);
    }
}

#[test]
fn hit_direction_tracks_view_rotation() {
    use std::f32::consts::{FRAC_PI_2, PI};
    assert_eq!(bearing(Vec3::NEG_Z, 0.), 0.);
    assert_eq!(bearing(Vec3::X, 0.), FRAC_PI_2);
    assert_eq!(bearing(Vec3::NEG_X, 0.), -FRAC_PI_2);
    assert!((bearing(Vec3::Z, 0.).abs() - PI).abs() < 0.00001);
    assert!((bearing(Vec3::NEG_Z, FRAC_PI_2) - FRAC_PI_2).abs() < 0.0001);
}

pub fn setup(
    window: Single<&Window>,
    detail: Res<Detail>,
    settings: Res<settings::Settings>,
    (wardrobe, assets): (Res<garment::Wardrobe>, Res<AssetServer>),
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Diagnostics sit centred along the bottom edge.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: px(hud_style::MARGIN),
                left: px(0),
                right: px(0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            bevy::ui::FocusPolicy::Pass,
        ))
        .with_child((
            Fps,
            Text::new("— FPS"),
            TextFont {
                font_size: FontSize::Px(13.),
                ..default()
            },
            TextColor(color(hud_style::TEXT_SECONDARY)),
            children![
                (TextSpan::default(), TextFont::from_font_size(13.)),
                (
                    TextSpan::default(),
                    TextFont::from_font_size(13.),
                    TextColor(color(hud_style::TEXT_SECONDARY))
                ),
            ],
            Node {
                padding: UiRect::axes(px(10), px(5)),
                ..default()
            },
            BackgroundColor(hud_style::PANEL_BG_SUBTLE),
            hud_style::panel_outline(hud_style::BORDER_NORMAL),
            bevy::ui::FocusPolicy::Pass,
        ));
    let sky = sky::build_sky_image(&mut images);
    commands.insert_resource(SkyTexture {
        fallback: sky.clone(),
        active: sky,
    });
    for slot in 0..3 {
        for i in -8..=8 {
            commands.spawn((
                HitArc(slot, i as f32 / 8.),
                Visibility::Hidden,
                bevy::ui::FocusPolicy::Pass,
                BackgroundColor(Color::NONE),
                Node {
                    position_type: PositionType::Absolute,
                    left: percent(50),
                    top: percent(50),
                    width: px(6.4),
                    height: px(8.),
                    margin: UiRect {
                        left: px(-3.2),
                        top: px(-4.),
                        ..default()
                    },
                    ..default()
                },
            ));
        }
    }
    let target = images.add(world_texture(world_size(
        window.physical_size(),
        *detail,
        1.,
    )));
    commands.insert_resource(WorldImage(target.clone()));
    // These cameras own separate targets. Keep the stock path available for
    // comparison and let Bevy fall back when a pass needs intermediate data.
    use bevy::core_pipeline::direct_output::DirectOutput;
    let direct = direct_output();
    let mut ui = commands.spawn((
        Camera2d,
        IsDefaultUiCamera,
        bevy::ui::picking_backend::UiPickingCamera,
        Msaa::Off,
    ));
    if direct {
        ui.insert(DirectOutput);
    }
    commands.spawn((
        night_vision::WorldViewport,
        ImageNode::new(target.clone()),
        GlobalZIndex(-100),
        bevy::ui::FocusPolicy::Pass,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
    ));
    let flash_assets = muzzle_flash::init_assets(&mut meshes, &mut materials, &mut images);
    commands.insert_resource(flash_assets.clone());
    let wounds = wounds::init_assets(&mut meshes, &mut materials, &mut images);
    let mut camera = commands.spawn((
        Camera3d::default(),
        bevy::light::VolumetricFog {
            ambient_intensity: 0.,
            step_count: 32,
            ..default()
        },
        Camera {
            order: -1,
            ..default()
        },
        bevy::camera::RenderTarget::Image(target.into()),
        // The world renders to an image, so Bevy would otherwise pick the
        // HUD's window camera as the origin for point and spot shadow LODs.
        bevy::camera::ShadowLodOrigin,
        shadow_filter(*detail),
        WORLD_MSAA,
        bevy::camera::Exposure { ev100: 13.25 },
        Transform::default(),
        DistanceFog {
            color: color(0xc7d2d7),
            falloff: FogFalloff::Linear {
                start: 55.,
                end: 380.,
            },
            ..default()
        },
    ));
    if direct {
        camera.insert(DirectOutput);
    }
    camera.with_children(|cam| {
        muzzle_flash::prewarm(cam, &flash_assets);
        if cfg!(target_os = "macos") {
            // Both depth biases of the wound decals need a Metal pipeline.
            cam.spawn(warmup(
                wounds.quad.clone(),
                wounds.fabric_materials[0].clone(),
            ));
            cam.spawn(warmup(
                wounds.soak_quad.clone(),
                wounds.soak_materials[0].clone(),
            ));
            impacts::prewarm(cam, &mut meshes, &mut materials);
            wardrobe.prewarm(cam);
            cam.spawn(warm_flash_shadows());
        }
        cam.spawn((Rifle, Transform::default(), Visibility::default()))
            .with_children(|gun| {
                kit::view(gun, &assets);
                muzzle_flash::spawn_local(gun, &flash_assets);
            });
        cam.spawn((
            binoculars::ViewGlasses,
            Transform::default(),
            Visibility::Hidden,
        ))
        .with_children(|pair| binoculars::model(pair, &assets, true));
        rocket_launcher::model(cam, &assets, rocket_launcher::Holder::View);
    });
    commands.insert_resource(wounds);
    commands
        .spawn((
            cascade_config(*detail, false),
            bevy::light::VolumetricLight,
            DirectionalLight {
                illuminance: 76500.,
                color: color(0xffefd9),
                shadow_maps_enabled: true,
                // Only drawn while the camera has `ContactShadows`.
                contact_shadows_enabled: true,
                soft_shadow_size: ShadowBudget::default()
                    .sun_soft_shadow_size(*detail, settings.pcss),
                shadow_depth_bias: SHADOW_DEPTH_BIAS,
                shadow_normal_bias: SHADOW_NORMAL_BIAS,
                ..default()
            },
            Transform::from_xyz(8., 6., 3.).looking_at(Vec3::ZERO, Vec3::Y),
        ))
        .insert_if(
            // `far_shadow::fit` sizes the region once the scenery loads.
            // With fewer cascades the last one would also hold near shadows.
            bevy::light::FixedFarCascade::new(Vec3::ZERO, 1., super::far_shadow::refresh_frames()),
            || super::far_shadow::enabled() && cascade_config(*detail, false).bounds.len() >= 3,
        );
    commands
        .spawn((
            kit::LocalShadowBody::default(),
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|body| kit::soldier(body, &assets, None, rifle_models::Owner::Local, 0));
    // The location stays below the minimap even with diagnostics hidden.
    let column = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(hud_style::MARGIN),
                bottom: px(hud_style::MARGIN),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: px(8),
                ..default()
            },
            bevy::ui::FocusPolicy::Pass,
        ))
        .with_children(|column| {
            minimap::spawn(column, &mut images);
            column.spawn((
                callout::Location,
                Text::default(),
                TextFont::from_font_size(18.),
                TextColor(Color::WHITE),
                TextShadow::default(),
                Node {
                    display: Display::None,
                    ..default()
                },
            ));
        })
        .id();
    commands
        .spawn((
            DiagnosticsPanel,
            Node {
                display: Display::None,
                padding: UiRect::axes(px(hud_style::PAD_X), px(hud_style::PAD_Y)),
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                ..default()
            },
            BackgroundColor(hud_style::PANEL_BG_SUBTLE),
            hud_style::panel_outline(hud_style::BORDER_NORMAL),
            bevy::ui::FocusPolicy::Pass,
            ChildOf(column),
        ))
        .with_children(|panel| {
            panel.spawn((
                DiagnosticTitle,
                Text::default(),
                TextFont {
                    font_size: FontSize::Px(18.),
                    ..default()
                },
                TextColor(color(hud_style::TEXT_PRIMARY)),
            ));
            panel.spawn(hud_style::accent_bar(color(hud_style::ACCENT_NORMAL)));
            panel.spawn((
                Hud,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(12.),
                    ..default()
                },
                TextColor(color(hud_style::TEXT_SECONDARY)),
            ));
        });
    commands
        .spawn((
            DownPromptPanel,
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                left: percent(50.),
                bottom: percent(28.),
                margin: UiRect::left(px(-150)),
                width: px(300),
                padding: UiRect::axes(px(hud_style::PAD_X), px(10)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(6),
                ..default()
            },
            BackgroundColor(hud_style::PANEL_BG),
            hud_style::panel_outline(hud_style::BORDER_ALERT),
            bevy::ui::FocusPolicy::Pass,
        ))
        .with_children(|card| {
            card.spawn(hud_style::accent_bar(color(hud_style::ALERT_RED)));
            card.spawn((
                DownPrompt,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(20.),
                    ..default()
                },
                TextColor(color(hud_style::TEXT_PRIMARY)),
                TextLayout::justify(Justify::Center),
            ));
        });
    commands.spawn((
        DoorPrompt,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(15.),
            ..default()
        },
        TextColor(color(hud_style::TEXT_PRIMARY)),
        TextLayout::justify(Justify::Center),
        Node {
            position_type: PositionType::Absolute,
            display: Display::None,
            left: percent(50.),
            top: percent(56.),
            margin: UiRect::left(px(-120)),
            width: px(240),
            justify_content: JustifyContent::Center,
            ..default()
        },
        bevy::ui::FocusPolicy::Pass,
    ));
    vitals::spawn(&mut commands, &mut images);
    ammo_hud::spawn(&mut commands);
    night_vision::spawn(&mut commands);
    scope::spawn(&mut commands);
    binoculars::spawn(&mut commands);
    rocket_launcher::spawn(&mut commands);
    commands
        .spawn((
            Reticle,
            BackgroundColor(Color::WHITE),
            Node {
                position_type: PositionType::Absolute,
                left: percent(50),
                top: percent(50),
                width: px(3),
                height: px(3),
                margin: UiRect {
                    left: px(-1.5),
                    top: px(-1.5),
                    ..default()
                },
                ..default()
            },
        ))
        .with_children(|dot| {
            launcher_ladder(dot);
            for axis in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
                let size = Vec2::splat(1.5) + axis.abs() * 5.;
                dot.spawn((
                    RecoilMark(axis),
                    BackgroundColor(Color::srgba(1., 1., 0.96, 0.9)),
                    Node {
                        position_type: PositionType::Absolute,
                        width: px(size.x),
                        height: px(size.y),
                        ..default()
                    },
                    Outline {
                        width: px(1),
                        offset: px(0),
                        color: Color::srgba(0., 0., 0., 0.55),
                    },
                ));
            }
        });
}

const LAUNCHER_RANGES: [u16; 5] = [50, 75, 100, 125, 150];

#[derive(Component)]
pub(super) enum LadderMark {
    Tick(f32),
    Label(f32),
    TooClose,
}

fn launcher_ladder(dot: &mut ChildSpawnerCommands) {
    let hidden = Node {
        position_type: PositionType::Absolute,
        display: Display::None,
        ..default()
    };
    for metres in LAUNCHER_RANGES {
        let Some(angle) = launcher_elevation(metres as f32) else {
            continue;
        };
        let width = if metres % 50 == 0 { 32. } else { 16. };
        dot.spawn((
            LadderMark::Tick(angle),
            Node {
                left: px(1.5 - width / 2.),
                width: px(width),
                height: px(1.5),
                ..hidden.clone()
            },
            BackgroundColor(Color::srgba(1., 0.96, 0.8, 0.9)),
            Outline {
                width: px(1.),
                offset: px(0.),
                color: Color::srgba(0., 0., 0., 0.6),
            },
        ));
        dot.spawn((
            LadderMark::Label(angle),
            Node {
                left: px(23.),
                ..hidden.clone()
            },
            Text::new(format!("{metres}m")),
            TextFont::from_font_size(13.),
            TextColor(Color::srgb(1., 0.96, 0.8)),
            TextShadow::default(),
        ));
    }
    dot.spawn((
        LadderMark::TooClose,
        Node {
            left: px(-51.),
            width: px(106.),
            top: px(-38.),
            ..hidden
        },
        Text::new(format!("DUD  < {GRENADE_ARM_DIST}m")),
        TextFont::from_font_size(16.),
        TextColor(Color::srgb(1., 0.48, 0.19)),
        TextShadow::default(),
    ));
}

#[test]
fn launcher_marks_land_at_eye_height_on_the_labelled_target() {
    for metres in LAUNCHER_RANGES {
        let distance = metres as f32;
        let mut map = Range::default();
        let mut p = Player::default();
        p.select_role(UnitRole::Grenadier);
        p.slot = WeaponSlot::Launcher;
        p.pitch = launcher_elevation(distance).unwrap();
        let target = p.eye() + Vec3::NEG_Z * distance;
        map.block("wall", target + Vec3::NEG_Z * 0.1, vec3(10., 10., 0.2), 0);
        assert!(!p.launcher_too_close(&map));
        let blast = p.fire_grenade(&map).unwrap();
        assert!(
            blast.armed && blast.impact.distance(target) < 0.01,
            "{metres}m: {:?}",
            blast.impact
        );
    }
    assert!(launcher_elevation(200.).is_none());
}

#[derive(Component)]
pub struct RecoilMark(Vec2);

/// What opens the crosshair's marks: the recoil throwing the aim, in
/// radians, movement spread and the stance's recoil factor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    pub recoil: f32,
    pub stance: f32,
    pub spread: f32,
}

impl Aim {
    pub fn of(p: &Player) -> Self {
        Self {
            recoil: p.recoil.hypot(p.kick),
            stance: p.stance_recoil(),
            spread: p.movement_spread(),
        }
    }
}

/// The aim the crosshair follows instead of your own, while the killcam
/// looks through the killer's eyes (#415).
#[derive(Resource, Default)]
pub struct ReplayAim(pub Option<Aim>);

fn recoil_radius(aim: Aim, height: f32, fov: f32) -> f32 {
    // Project the recoverable angular offset onto the HUD. The dot remains the aim point.
    // At rest the gap previews how hard the stance lets the next shot kick.
    3. + 6. * aim.stance + 0.5 * height * (aim.recoil + aim.spread).tan() / (0.5 * fov).tan()
}

pub fn reticle(
    p: Res<Player>,
    (replay, watch): (Res<ReplayAim>, Res<super::watch::Watch>),
    window: Single<&Window>,
    lens: Single<&Projection, With<Camera3d>>,
    (controls, map): (Res<Controls>, Res<Range>),
    mut marks: Query<(&RecoilMark, &mut Node)>,
    mut ladder: Query<(&LadderMark, &mut Node), Without<RecoilMark>>,
) {
    let Projection::Perspective(lens) = &**lens else {
        return;
    };
    let aim = watch
        .shown()
        .and_then(|(poses, id)| super::killcam::crosshair(poses, id?))
        .or(replay.0)
        .unwrap_or_else(|| Aim::of(&p));
    let launcher = p.slot == WeaponSlot::Launcher && replay.0.is_none() && watch.shown().is_none();
    let focal = 0.5 * window.height() / (0.5 * lens.fov).tan();
    for (mark, mut node) in &mut ladder {
        let visible = launcher
            && match *mark {
                LadderMark::TooClose => p.launcher_too_close(&map),
                LadderMark::Tick(angle) => {
                    node.reborrow()
                        .map_unchanged(|n| &mut n.top)
                        .set_if_neq(px(0.75 + focal * angle.tan()));
                    true
                }
                LadderMark::Label(angle) => {
                    node.reborrow()
                        .map_unchanged(|n| &mut n.top)
                        .set_if_neq(px(focal * angle.tan() - 6.));
                    controls.aim.active
                }
            };
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    let radius = recoil_radius(aim, window.height(), lens.fov);
    for (mark, mut node) in &mut marks {
        // Keep the horizontal spread indicators clear of the range ladder.
        let display = if launcher && mark.0.y != 0. {
            Display::None
        } else {
            Display::Flex
        };
        let corner = Vec2::splat(0.75) + mark.0 * radius - mark.0.abs() * 2.5;
        // Mutable access alone invalidates Bevy's cached layout.
        if (node.display, node.left, node.top) != (display, px(corner.x), px(corner.y)) {
            node.display = display;
            node.left = px(corner.x);
            node.top = px(corner.y);
        }
    }
}

#[test]
fn recoil_marks_recover_and_follow_zoom() {
    let mut p = Player::default();
    let map = Range::layout();
    let r = |p: &Player| recoil_radius(Aim::of(p), 720., 1.05);
    let resting = r(&p);
    p.tick(&map, true, false, net::DT);
    let peak = r(&p);
    assert!(peak > resting && recoil_radius(Aim::of(&p), 720., 0.54) > peak);
    for _ in 0..64 {
        p.tick(&map, false, false, net::DT);
    }
    assert!((r(&p) - resting).abs() < 0.01);
}

#[test]
fn the_resting_reticle_tightens_braced_and_widens_on_the_run() {
    let r = |height: f32, jog: bool, pace: f32| {
        let p = Player {
            height,
            jog,
            speed: Vec3::Z * pace,
            ..default()
        };
        recoil_radius(Aim::of(&p), 720., 1.05)
    };
    let (prone, kneel, stand, run) = (
        r(0.68, false, 0.),
        r(1.25, false, 0.),
        r(1.75, false, 0.),
        r(1.75, true, 6.),
    );
    assert!(
        prone < kneel && kneel < stand && stand < run,
        "{prone} {kneel} {stand} {run}"
    );
    assert_eq!(r(1.75, true, 0.), stand, "holding sprint without running");
    let jump = Player {
        jumped: true,
        ..default()
    };
    assert!(recoil_radius(Aim::of(&jump), 720., 1.05) > run);
    assert!(run > stand * 2.);
    // A ladder opens the marks wider than a run (#517).
    let climbing = Player {
        climbing: true,
        ..default()
    };
    assert!(recoil_radius(Aim::of(&climbing), 720., 1.05) > run);
}

#[derive(Component)]
pub(super) struct DiagnosticsPanel;

pub(super) fn show_diagnostics(controls: &Controls, link: Option<&net::Client>) -> bool {
    // Connection failures and join progress must remain visible to everyone.
    link.is_some_and(|l| {
        l.error.is_some()
            || l.id == 0
            || l.join_progress().is_some()
            || (l.admin() && controls.diagnostics)
            || (l.can_inspect() && controls.debug)
    })
}

pub(super) fn diagnostics(
    controls: Res<Controls>,
    link: Option<Res<net::Client>>,
    mut panel: Single<&mut Node, With<DiagnosticsPanel>>,
) {
    let visible = show_diagnostics(&controls, link.as_deref());
    let display = if visible {
        Display::Flex
    } else {
        Display::None
    };
    if panel.display != display {
        panel.display = display;
    }
}

#[derive(Component)]
pub struct Fps;

/// Frame rate and ping as shown, each the mean of its last three samples
/// and redrawn at most four times a second so the digits stay readable.
#[derive(Resource, Default)]
pub struct Readouts {
    frames: net::Last3,
    since: f32,
    pub fps: u32,
    pub ping_ms: Option<u32>,
}

impl Readouts {
    /// Ping and frame rate for the HUD.
    pub fn line(&self) -> String {
        match self.ping_ms {
            Some(ms) => format!("Ping {ms} ms   FPS {}", self.fps),
            None => format!("FPS {}", self.fps),
        }
    }
}

/// Frames per second over the last three frames, from their durations.
fn frame_rate(frames: &net::Last3) -> u32 {
    frames
        .mean()
        .filter(|&seconds| seconds > 0.)
        .map_or(0, |seconds| (1. / seconds).round() as u32)
}

/// Seconds the preset name stays in the frame readout after F3 (#503).
const PRESET_SHOWN: f32 = 10.;

/// The bottom-centre readout: frame rate and ping (#503), and for a moment
/// after F3 the graphics preset it picked.
fn fps_label(fps: u32, ping_ms: Option<u32>, preset: Option<&str>) -> [String; 3] {
    [
        format!("{fps} FPS"),
        ping_ms
            .map(|ms| format!("  /  {ms} ms"))
            .unwrap_or_default(),
        preset
            .map(|name| format!("  /  F3 {name}"))
            .unwrap_or_default(),
    ]
}

#[allow(clippy::too_many_arguments)]
pub fn fps(
    detail: Res<Detail>,
    mut preset_until: Local<f32>,
    dynamic: Res<dynamic_res::DynamicRes>,
    time: Res<Time<Real>>,
    link: Option<Res<net::Client>>,
    mut readouts: ResMut<Readouts>,
    label: Single<Entity, With<Fps>>,
    mut writer: TextUiWriter,
) {
    if detail.is_changed() && !detail.is_added() {
        *preset_until = time.elapsed_secs() + PRESET_SHOWN;
        readouts.since = f32::INFINITY;
    }
    readouts.frames.push(time.delta_secs());
    readouts.since += time.delta_secs();
    if readouts.since < 0.25 {
        return;
    }
    readouts.since = 0.;
    readouts.fps = frame_rate(&readouts.frames);
    readouts.ping_ms = link
        .and_then(|link| link.ping_ms())
        .map(|ms| ms.round() as u32);
    let preset = (time.elapsed_secs() < *preset_until).then(|| detail.label());
    let [rate, ping, mut detail_label] = fps_label(readouts.fps, readouts.ping_ms, preset);
    if preset.is_some() && dynamic.scale < 1. {
        detail_label += &format!(" {:.0}%", dynamic.scale * 100.);
    }
    // Clear the span on disconnect. Only the ping takes the latency tint.
    *writer.text(*label, 0) = rate;
    *writer.text(*label, 1) = ping;
    *writer.text(*label, 2) = detail_label;
    if let Some(ms) = readouts.ping_ms {
        writer.color(*label, 1).0 = hud_style::ping_color(ms);
    }
}

#[test]
fn readouts_average_the_last_three_samples() {
    let mut window = net::Last3::default();
    assert_eq!(window.mean(), None);
    window.push(30.);
    assert_eq!(window.mean(), Some(30.), "one sample");
    window.push(60.);
    assert_eq!(window.mean(), Some(45.), "two samples");
    window.push(90.);
    assert_eq!(window.mean(), Some(60.), "a full window");
    window.push(120.);
    assert_eq!(window.mean(), Some(90.), "the oldest drops out");

    let mut frames = net::Last3::default();
    assert_eq!(frame_rate(&frames), 0);
    frames.push(1. / 50.);
    assert_eq!(frame_rate(&frames), 50, "one frame");
    frames.push(1. / 100.);
    assert_eq!(
        frame_rate(&frames),
        67,
        "two frames: 2 over their summed time"
    );
    frames.push(1. / 100.);
    assert_eq!(frame_rate(&frames), 75, "three frames");
    frames.push(1. / 100.);
    assert_eq!(frame_rate(&frames), 100, "the slow frame drops out");

    let mut readouts = Readouts {
        fps: 75,
        ..default()
    };
    assert_eq!(readouts.line(), "FPS 75");
    readouts.ping_ms = Some(42);
    assert_eq!(readouts.line(), "Ping 42 ms   FPS 75");
}

#[test]
fn the_frame_readout_shows_ping_and_the_preset_only_after_f3() {
    assert_eq!(fps_label(60, None, None).concat(), "60 FPS");
    assert_eq!(fps_label(60, Some(42), None).concat(), "60 FPS  /  42 ms");
    assert_eq!(
        fps_label(60, Some(42), Some("High")).concat(),
        "60 FPS  /  42 ms  /  F3 High"
    );
}

/// Bevy compiles Metal pipelines synchronously. Request the Embassy
/// mural, double-sided relief and fading lawn variants before a camera
/// turn can cause the first draw (#732).
fn warm_embassy(
    camera: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    // Only the vertex layout and material features select a pipeline.
    // Use the built-in white image, so no map textures are loaded twice.
    let panel = Mesh::from(Rectangle::new(0.01, 0.01));
    let relief = StandardMaterial {
        normal_map_texture: Some(Handle::default()),
        ..default()
    };
    let mural = panel
        .clone()
        .with_generated_tangents()
        .expect("a rectangle has indexed triangles and UVs");
    camera.spawn(warmup(meshes.add(mural), materials.add(relief.clone())));

    let two_sided = StandardMaterial {
        double_sided: true,
        cull_mode: None,
        ..relief
    };
    camera.spawn(warmup(meshes.add(panel.clone()), materials.add(two_sided)));

    let blades = panel.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.; 4]; 4]);
    let grass = materials.add(StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    });
    camera.spawn((warmup(meshes.add(blades), grass), meadow::fade()));
}

#[derive(Component)]
pub(super) struct Warmup(u8);

/// A point light requires six shadow views. Let Metal compile their mesh
/// variants while loading. Reach beyond the muzzle so nearby scenery and
/// players contribute, but emit no light and retire it with the samples.
fn warm_flash_shadows() -> impl Bundle {
    (
        Warmup(8),
        PointLight {
            intensity: 0.,
            range: 28.,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(0., 0., -1.),
    )
}

/// The sample stays behind the camera. It must reach the render queue
/// without casting a shadow or putting a pixel on screen.
pub(super) fn warmup<M: bevy::pbr::Material>(
    mesh: Handle<Mesh>,
    material: Handle<M>,
) -> impl Bundle {
    (
        Warmup(8),
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::from_xyz(0., 0., 4.),
        bevy::camera::visibility::NoFrustumCulling,
        bevy::light::NotShadowCaster,
    )
}

pub(super) fn finish_warmup(mut commands: Commands, mut samples: Query<(Entity, &mut Warmup)>) {
    for (entity, mut frames) in &mut samples {
        frames.0 -= 1;
        if frames.0 == 0 {
            commands.entity(entity).despawn();
        }
    }
}

#[derive(Component)]
pub struct Scenery(pub(super) Level, pub(super) Option<[u8; 32]>);

#[derive(Resource)]
pub struct SkyTexture {
    fallback: Handle<Image>,
    pub active: Handle<Image>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn scenery(
    mut commands: Commands,
    camera: Query<Entity, With<Camera3d>>,
    current: Query<(Entity, &Scenery)>,
    mut details: Query<(Entity, &mut DetailLayer, &ChildOf)>,
    solids: Query<Entity, With<SolidLayer>>,
    (growth, parts, marks): (
        Query<(Entity, &Growth)>,
        Query<(Entity, &super::surface_pick::DetailIndex, &Mesh3d)>,
        Query<Entity, With<super::decals::SurfaceMark>>,
    ),
    mut objects: Query<(&SceneObjectNode, &mut Visibility)>,
    mut visibility: Query<&mut super::wall_visibility::Cells>,
    map: Res<Range>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    assets: Res<AssetServer>,
    mut sky_tex: ResMut<SkyTexture>,
    capture: Option<Res<super::level_editor::design::Capture>>,
) {
    let map = capture
        .as_deref()
        .and_then(|c| c.rendered())
        .unwrap_or(&map);
    for (entity, level) in &current {
        if level.0 == map.3 && level.1 == map.4 {
            return;
        }
        use crate::sim::maps::VisualChange;
        if level.0 == map.3
            && let Some((from, change)) = &map.5.live_edit
            && *from == level.1
            && let Ok((layer, mut base, parent)) = details.single_mut()
            && let Ok(geometry) = solids.single()
            && parent.parent() == entity
        {
            match change {
                VisualChange::Parts { solids, dirty } => {
                    if *solids {
                        commands
                            .entity(geometry)
                            .despawn_children()
                            .with_children(|c| {
                                spawn_solids(
                                    c,
                                    map,
                                    &mut meshes,
                                    &mut materials,
                                    &mut images,
                                    &assets,
                                )
                            });
                    }
                    let mut retained = std::collections::HashMap::new();
                    for (id, index, mesh) in &parts {
                        if dirty.binary_search(&index.0).is_ok() {
                            commands.entity(id).despawn();
                        } else if !map.5.decals.is_empty() {
                            retained.insert(index.0, mesh.0.clone());
                        }
                    }
                    for id in &marks {
                        commands.entity(id).despawn();
                    }
                    commands.entity(layer).with_children(|children| {
                        spawn_details(
                            children,
                            &mut meshes,
                            &mut materials,
                            &mut images,
                            &assets,
                            map,
                            None,
                            Some((dirty, &retained)),
                        );
                    });
                }
                VisualChange::Assembly | VisualChange::Details => {
                    if matches!(change, VisualChange::Assembly) {
                        commands
                            .entity(geometry)
                            .despawn_children()
                            .with_children(|children| {
                                spawn_solids(
                                    children,
                                    map,
                                    &mut meshes,
                                    &mut materials,
                                    &mut images,
                                    &assets,
                                );
                            });
                        if let Some(seed) = &mut base.0 {
                            seed.refresh_walls(&map.0);
                        }
                    }
                    commands
                        .entity(layer)
                        .despawn_children()
                        .with_children(|children| {
                            spawn_details(
                                children,
                                &mut meshes,
                                &mut materials,
                                &mut images,
                                &assets,
                                map,
                                base.0.clone(),
                                None,
                            );
                        });
                }
                VisualChange::Growth(ids) => {
                    for (id, index) in &growth {
                        if ids.binary_search(&index.0).is_ok() {
                            commands.entity(id).despawn();
                        }
                    }
                    commands.entity(entity).with_children(|children| {
                        spawn_growth(
                            children,
                            map,
                            &mut meshes,
                            &mut materials,
                            &mut images,
                            &assets,
                            Some(ids),
                        );
                    });
                }
                VisualChange::SceneObjects => {
                    for (node, mut visibility) in &mut objects {
                        if let Some(object) = map.5.scene_objects.get(&node.0) {
                            *visibility = object_visibility(object.removed);
                        }
                    }
                }
                VisualChange::Solids => {
                    commands
                        .entity(geometry)
                        .despawn_children()
                        .with_children(|children| {
                            spawn_solids(
                                children,
                                map,
                                &mut meshes,
                                &mut materials,
                                &mut images,
                                &assets,
                            );
                        });
                    if let Some(seed) = &mut base.0 {
                        seed.refresh_walls(&map.0);
                    }
                    for mut cells in &mut visibility {
                        cells.refresh_walls(&map.0);
                        cells.index_rooms();
                    }
                }
            }
            commands.entity(entity).insert(Scenery(map.3, map.4));
            return;
        }
        commands.entity(entity).despawn();
    }
    if let Ok(view) = camera.single() {
        let mut grade = bevy::render::view::ColorGrading::default();
        if map.5.name == "embassy" {
            grade.global.temperature = 0.006;
            grade.midtones.contrast = 1.18;
            grade.midtones.saturation = 0.92;
            grade.highlights.saturation = 0.87;
        }
        commands.entity(view).insert(grade);
    }
    if cfg!(target_os = "macos")
        && map.3 == Level::Embassy
        && let Ok(camera) = camera.single()
    {
        commands.entity(camera).with_children(|cam| {
            warm_embassy(cam, &mut meshes, &mut materials);
        });
    }
    // The map's lighting, fog and the admin's presets: `atmosphere::apply` (#491).
    let sky_path = crate::map_art::path("sky.jpg");
    sky_tex.active = if sky_path == "sky.jpg" {
        sky_tex.fallback.clone()
    } else {
        assets.load(sky_path)
    };
    commands
        .spawn((
            Scenery(map.3, map.4),
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|root| {
            spawn_map(
                root,
                map,
                &mut meshes,
                &mut materials,
                &mut images,
                &assets,
                &sky_tex.active,
            );
        });
}

fn spawn_map(
    commands: &mut ChildSpawnerCommands,
    map: &Range,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    assets: &AssetServer,
    sky_tex: &Handle<Image>,
) {
    commands.spawn((
        // UV spheres use +Z for the north pole.
        Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
        Mesh3d(meshes.add(Sphere::new(700.).mesh().uv(96, 48))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(sky_tex.clone()),
            unlit: true,
            fog_enabled: false,
            cull_mode: Some(bevy::render::render_resource::Face::Front),
            ..default()
        })),
        bevy::light::NotShadowCaster,
        bevy::light::NotShadowReceiver,
        super::atmosphere::SkyDome(sky_tex.clone()),
    ));
    // Stars and the moon start dark; the atmosphere lights them at night.
    let night = |texture: Option<Handle<Image>>| StandardMaterial {
        base_color: Color::BLACK,
        base_color_texture: texture,
        unlit: true,
        fog_enabled: false,
        alpha_mode: AlphaMode::Add,
        ..default()
    };
    commands.spawn((
        Mesh3d(meshes.add(super::atmosphere::star_mesh())),
        MeshMaterial3d(materials.add(night(Some(super::atmosphere::star_image(images))))),
        Transform::default(),
        bevy::light::NotShadowCaster,
        bevy::light::NotShadowReceiver,
        super::atmosphere::Stars,
    ));
    commands.spawn((
        Mesh3d(meshes.add(Rectangle::new(144., 144.))),
        MeshMaterial3d(materials.add(night(Some(super::atmosphere::moon_image(images))))),
        Transform::from_xyz(0., 600., 0.),
        bevy::light::NotShadowCaster,
        bevy::light::NotShadowReceiver,
        super::atmosphere::Moon,
    ));
    commands.spawn((
        Mesh3d(meshes.add(Rectangle::new(490., 490.))),
        MeshMaterial3d(materials.add(night(Some(super::atmosphere::sunlight_image(images))))),
        Transform::default(),
        Visibility::Hidden,
        bevy::light::NotShadowCaster,
        bevy::light::NotShadowReceiver,
        super::atmosphere::LowSun,
    ));
    spawn_doors(commands, map, meshes, materials, assets);
    spawn_panes(commands, map, meshes, materials);
    spawn_growth(commands, map, meshes, materials, images, assets, None);
    commands
        .spawn((SolidLayer, Transform::default(), Visibility::default()))
        .with_children(|children| {
            spawn_solids(children, map, meshes, materials, images, assets);
        });
    spawn_map_visuals(commands, meshes, materials, images, assets, map);
}

#[derive(Component)]
pub(super) struct SolidLayer;
#[derive(Component)]
pub(super) struct Growth(usize);

fn spawn_growth(
    commands: &mut ChildSpawnerCommands,
    map: &Range,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    assets: &AssetServer,
    changed: Option<&[usize]>,
) {
    let camo_net_assets = map.1.iter().any(|(n, _)| *n == "camo_net").then(|| {
        let net_mesh = meshes.add(build_camo_net_mesh());
        let net_mat = materials.add(StandardMaterial {
            base_color: color(0x4b5836),
            perceptual_roughness: 0.92,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            double_sided: false,
            ..default()
        });
        let pole_mesh = meshes.add(Cylinder::new(0.035, 2.3));
        let pole_mat = materials.add(StandardMaterial {
            base_color: color(0x3f4338),
            perceptual_roughness: 0.78,
            metallic: 0.25,
            ..default()
        });
        (net_mesh, net_mat, pole_mesh, pole_mat)
    });
    let birch_assets = map
        .1
        .iter()
        .any(|(n, _)| matches!(*n, "birch" | "birch_leaves"))
        .then(|| {
            use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
            let bark_img = Image::new(
                Extent3d {
                    width: 128,
                    height: 128,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                build_birch_bark_pixels(128),
                TextureFormat::Rgba8UnormSrgb,
                default(),
            );
            let leaf_img = Image::new(
                Extent3d {
                    width: 128,
                    height: 128,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                build_birch_leaf_pixels(128),
                TextureFormat::Rgba8UnormSrgb,
                default(),
            );
            let (trunk_mesh, canopy_mesh) = build_birch_meshes();
            let trunk_mat = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: Some(images.add(bark_img)),
                perceptual_roughness: 0.90,
                ..default()
            });
            let canopy_mat = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: Some(images.add(leaf_img)),
                alpha_mode: AlphaMode::Mask(0.28),
                perceptual_roughness: 0.88,
                cull_mode: None,
                double_sided: false,
                ..default()
            });
            (
                meshes.add(trunk_mesh),
                trunk_mat,
                meshes.add(canopy_mesh),
                canopy_mat,
            )
        });
    // Town lindens (#942): the broadleaf frame with a stout furrowed bole
    // and a full crown, sharing the birch leaf texture.
    let linden_assets = map.1.iter().any(|(n, _)| *n == "linden").then(|| {
        use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
        let mut image = |pixels| {
            images.add(Image::new(
                Extent3d {
                    width: 128,
                    height: 128,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                pixels,
                TextureFormat::Rgba8UnormSrgb,
                default(),
            ))
        };
        let bark = image(build_linden_bark_pixels(128));
        let leaves = image(build_birch_leaf_pixels(128));
        let (trunk_mesh, canopy_mesh) = build_broadleaf_meshes(true);
        let trunk_mat = materials.add(StandardMaterial {
            base_color_texture: Some(bark),
            perceptual_roughness: 0.95,
            ..default()
        });
        let canopy_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.86, 0.95, 0.78),
            base_color_texture: Some(leaves),
            alpha_mode: AlphaMode::Mask(0.28),
            perceptual_roughness: 0.88,
            cull_mode: None,
            ..default()
        });
        (
            meshes.add(trunk_mesh),
            trunk_mat,
            meshes.add(canopy_mesh),
            canopy_mat,
        )
    });
    let shrub = assets.load(GltfAssetLabel::Scene(0).from_asset(crate::map_art::path("shrub.glb")));
    let hedge =
        assets.load(GltfAssetLabel::Scene(0).from_asset(crate::map_art::path("shrub_03.glb")));
    let ground_cover =
        assets.load(GltfAssetLabel::Scene(0).from_asset(crate::map_art::path("shrub_04.glb")));
    let fern =
        assets.load(GltfAssetLabel::Scene(0).from_asset(crate::map_art::path("fern_02.glb")));
    let distant = assets.load(GltfAssetLabel::Scene(1).from_asset(crate::map_art::path("fir.glb")));
    let fir = assets.load(GltfAssetLabel::Scene(0).from_asset(crate::map_art::path("fir.glb")));
    let grass = assets.load(GltfAssetLabel::Scene(0).from_asset(crate::map_art::path("grass.glb")));
    let rock = assets.load(GltfAssetLabel::Scene(0).from_asset(crate::map_art::path("rock.glb")));
    for (i, (name, pose)) in map.1.iter().enumerate() {
        if matches!(*name, "car" | "bus" | "tank")
            || changed.is_some_and(|ids| ids.binary_search(&i).is_err())
        {
            continue;
        }
        // A second, differently oriented whorl shares the original mesh and
        // foliage materials. Never instance another trunk or its collider.
        if *name == "fir_boughs" {
            let path = crate::map_art::path("fir.glb");
            for (primitive, index) in [(0, 0), (2, 2), (4, 2)] {
                let mut bough = commands.spawn((
                    Mesh3d(assets.load(
                        GltfAssetLabel::Primitive { mesh: 0, primitive }.from_asset(path.clone()),
                    )),
                    MeshMaterial3d::<StandardMaterial>(
                        assets.load(gltf_standard_material(path.clone(), index)),
                    ),
                    *pose,
                    Growth(i),
                ));
                if index == 2 {
                    bough.insert(foliage::Canopy);
                }
            }
            continue;
        }
        if *name == "birch_leaves" {
            if let Some((_, _, mesh, material)) = &birch_assets {
                commands.spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    foliage::Canopy,
                    *pose,
                    Growth(i),
                ));
            }
            continue;
        }
        if matches!(*name, "birch" | "linden") {
            let tree_assets = if *name == "linden" {
                &linden_assets
            } else {
                &birch_assets
            };
            if let Some((trunk_mesh, trunk_mat, canopy_mesh, canopy_mat)) = tree_assets {
                let mut tree = commands.spawn((
                    *pose,
                    Visibility::default(),
                    super::foliage::WindSway::new(*pose, 0.011),
                ));
                tree.with_children(|b| {
                    b.spawn((
                        Mesh3d(trunk_mesh.clone()),
                        MeshMaterial3d(trunk_mat.clone()),
                        Transform::default(),
                    ));
                    b.spawn((
                        Mesh3d(canopy_mesh.clone()),
                        MeshMaterial3d(canopy_mat.clone()),
                        foliage::Canopy,
                        Transform::default(),
                    ));
                });
            }
            continue;
        }
        if *name == "camo_net" {
            if let Some((net_mesh, net_mat, pole_mesh, pole_mat)) = &camo_net_assets {
                commands
                    .spawn((*pose, Visibility::default(), Concealment::Plants))
                    .with_children(|net| {
                        net.spawn((
                            Mesh3d(net_mesh.clone()),
                            MeshMaterial3d(net_mat.clone()),
                            Transform::from_xyz(0., 2.25, 0.),
                        ));
                        for (px, pz) in [(-2.1, -2.1), (2.1, -2.1), (-2.1, 2.1), (2.1, 2.1)] {
                            net.spawn((
                                Mesh3d(pole_mesh.clone()),
                                MeshMaterial3d(pole_mat.clone()),
                                Transform::from_xyz(px, 1.15, pz),
                            ));
                        }
                    });
            }
            continue;
        }
        let (asset, scale_mul) = match *name {
            "fir" if pose.translation.z < -108. => (&distant, Vec3::ONE),
            "fir" => (&fir, Vec3::ONE),
            "pine" => (&fir, vec3(1.15, 1.25, 1.15)),
            "shrub" => (&shrub, Vec3::ONE),
            "bush" => (&hedge, vec3(1.95, 2.05, 1.95)),
            "hedge" => (&hedge, vec3(1.55, 1.15, 0.95)),
            "fern" => (&fern, Vec3::ONE),
            "ground_cover" => (&ground_cover, vec3(1.35, 0.45, 1.35)),
            "tall_grass" => (&grass, vec3(1.1, 1.65, 1.1)),
            "rock" => (&rock, Vec3::ONE),
            "grass" => (&grass, Vec3::ONE),
            _ => unreachable!(),
        };
        let mut adjusted = *pose;
        adjusted.scale *= scale_mul;
        let mut plant = if matches!(*name, "fir" | "pine") {
            spawn_tree_lods(
                commands,
                adjusted,
                (asset == &fir).then_some(&fir),
                &distant,
            )
        } else {
            commands.spawn((WorldAssetRoot(asset.clone()), adjusted))
        };
        plant.insert(Growth(i));
        if map.3 == Level::Embassy {
            plant.insert(wall_visibility::ModelVisibility::default());
        }
        if matches!(*name, "grass" | "tall_grass" | "fern" | "ground_cover") {
            plant.insert(CastsNoShadow);
        }
        let motion = match *name {
            "fir" if map.3 == Level::Embassy => Some(0.011),
            "fir" => Some(0.006),
            "pine" => Some(0.007),
            "shrub" => Some(0.010),
            "bush" => Some(0.009),
            "hedge" => Some(0.006),
            "ground_cover" => Some(0.018),
            "fern" => Some(0.032),
            "grass" => Some(0.045),
            "tall_grass" => Some(0.055),
            _ => None,
        };
        if let Some(strength) = motion {
            plant.insert(super::foliage::WindSway::new(adjusted, strength));
        }
        if map.3 == Level::Range
            && pose.translation.x < 0.
            && matches!(
                *name,
                "grass" | "tall_grass" | "shrub" | "bush" | "hedge" | "fern" | "ground_cover"
            )
        {
            plant.insert(Concealment::Plants);
        }
    }
}

fn spawn_solids(
    commands: &mut ChildSpawnerCommands,
    map: &Range,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    assets: &AssetServer,
) {
    let cube = meshes.add(Cuboid::default());
    let disc = meshes.add(Cylinder::new(0.5, 1.));
    let mut palette = std::collections::HashMap::new();
    use bevy::image::{
        ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor,
    };
    let mut varied = super::variation::Palette::default();
    let rule_for = |file: &str| {
        map.5
            .texture_variations
            .iter()
            .find(|r| texture_asset_path(&r.texture) == file)
    };
    let mut street = Vec::new();
    for &(rgb, file) in crate::map_art::PALETTE {
        if !map.0.iter().any(|solid| solid.color == rgb)
            && !matches!(
                (map.3, rgb),
                (Level::Embassy, 0xffffff) | (Level::Range, 0x92846a | 0x796c56)
            )
        {
            continue;
        }
        // Preserve installed map art and the finish on other maps.
        let mut path = crate::map_art::path(file);
        if map.5.name == "embassy"
            && path == "clay_plaster.jpg"
            && matches!(rgb, 0xcbb591 | 0x8f7d5e)
        {
            path = "embassy-lime.jpg".into();
        }
        // Trowelled render with visible marks for the plastered shops and
        // warehouses (scripts/make-stucco-texture.py).
        let stucco = map.5.name == "embassy" && matches!(rgb, 0xd6b997 | 0xc39f7c);
        if stucco {
            path = "embassy-stucco.png".into();
        }
        let bundled = path == file || stucco;
        let stochastic_tiling = anti_tile(&path);
        let texture = assets
            .load_builder()
            .with_settings(|settings: &mut ImageLoaderSettings| {
                settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    anisotropy_clamp: TEXTURE_ANISOTROPY,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(path);
        let size = match rgb {
            0x8f4a35 => vec2(28., 10.),
            0x2b2d2a => vec2(90., 16.),
            0xbfa987 => vec2(100., 100.),
            0x986451 | 0x958c76 => vec2(11., 9.),
            0x584d40 => vec2(70., 16.),
            0x675949 | 0x63452f => vec2(5., 5.),
            0x74734b => vec2(160., 170.),
            0x92846a => vec2(16., 108.),
            0x796c56 => vec2(3., 19.),
            _ => vec2(9., 12.),
        };
        let material = materials.add(StandardMaterial {
            stochastic_tiling,
            base_color_texture: Some(texture.clone()),
            base_color: match rgb {
                0x2b2d2a => color(0xbcc0c5),
                0xd6b997 if stucco => color(0xd2b08c),
                0xc39f7c if stucco => color(0xc98c68),
                0xc39f7c => color(0xe4b48c),
                0xbfa987 => color(0xe4ddcf),
                0x5e3523 => color(0xc9bab1),
                0x3f2c1e => color(0x825c48),
                0x8f7d5e if map.5.name == "embassy" => color(0xbfc4b4),
                0xcbb591 if map.5.name == "embassy" => color(0xdee6df),
                0xcbb591 | 0xa99a7b | 0x8f7d5e => Color::linear_rgb(1.25, 1.18, 1.04),
                _ => Color::WHITE,
            },
            uv_transform: if map.3 == Level::Embassy {
                default()
            } else {
                bevy::math::Affine2::from_scale(size / 5.)
            },
            perceptual_roughness: match rgb {
                0xffffff => 0.38,                                  // Embassy hall marble
                0x42484a => 0.54,                                  // Painted metal shutters
                0x2b2d2a => 0.78,                                  // Asphalt road sheen
                0x8f4a35 | 0x986451 | 0x5e3523 | 0xb06a4e => 0.88, // Masonry & brick
                _ => 0.92,
            },
            metallic: if rgb == 0x42484a { 0.35 } else { 0.0 },
            reflectance: if map.0.iter().any(|s| s.color == rgb && is_ground(s.name)) {
                MATTE_REFLECTANCE
            } else {
                0.5
            },
            ..default()
        });
        if map.3 == Level::Embassy
            && let Some((_, name)) = STREET_STONE.iter().find(|(c, _)| *c == rgb)
        {
            street.push((*name, material.clone()));
        }
        if rgb == crate::map_art::PALE_STONE {
            commands
                .commands_mut()
                .insert_resource(super::pale_stone::PaleStone {
                    source: texture,
                    material: material.clone(),
                });
        }
        // Other maps stretch palette textures per colour, so only Embassy
        // has one world period per material. Installed art and the lime
        // finish have no depth map of their own.
        if map.3 == Level::Embassy && bundled {
            let name = map.0.iter().find(|s| s.color == rgb).map_or("", |s| s.name);
            super::parallax::register(
                commands.commands_mut(),
                material.id(),
                if stucco { "embassy-stucco.png" } else { file },
                embassy_texture_period(rgb, name),
            );
        }
        palette.insert(rgb, material);
    }
    let textured: std::collections::HashSet<_> = palette.keys().copied().collect();
    let mut fallback_palette: std::collections::HashMap<
        (&'static str, u32, bool),
        Handle<StandardMaterial>,
    > = std::collections::HashMap::new();
    if map.3 != Level::Range {
        for s in &map.0 {
            if s.name == "trunk" || s.collision_only || textured.contains(&s.color) {
                continue;
            }
            let striped = striped_lawn(map, s);
            fallback_palette
                .entry((s.name, s.color, striped))
                .or_insert_with(|| {
                    // Embassy's upper panes are painted on the wall. A glossy
                    // untextured pane reflects the sky like glass, where the
                    // tiled fallback reads as stone.
                    if map.3 == Level::Embassy && s.name == "glass" {
                        return materials.add(StandardMaterial {
                            base_color: color(s.color).darker(0.08),
                            perceptual_roughness: 0.08,
                            reflectance: 0.6,
                            ..default()
                        });
                    }
                    let (mut tex_path, _period, roughness) = fallback_surface(s.name);
                    // The railway bank wears the same turf, left to grow.
                    let verge = map.3 == Level::Embassy && s.name == "bank";
                    if striped || verge {
                        tex_path = "embassy-lawn.jpg";
                    }
                    let own = own_brick(s.color).filter(|_| map.3 == Level::Embassy);
                    if let Some((path, _)) = own {
                        tex_path = path;
                    }
                    let texture = load_repeating_texture(assets, tex_path);
                    let material = materials.add(StandardMaterial {
                        base_color_texture: Some(texture),
                        stochastic_tiling: anti_tile(tex_path),
                        // The turf is painted in its own green.
                        base_color: if striped || own.is_some() {
                            Color::WHITE
                        } else if verge {
                            Color::srgb(0.86, 0.88, 0.74)
                        } else if s.color == STATION_BRICK {
                            Color::srgb(0.66, 0.55, 0.53)
                        } else {
                            soft_surface_tint(s.color)
                        },
                        // Blades scatter the light: turf has no sheen.
                        perceptual_roughness: if striped { 1. } else { roughness },
                        metallic: if matches!(
                            s.name,
                            "metal" | "rail" | "rail support" | "moving plate"
                        ) {
                            0.45
                        } else {
                            0.
                        },
                        reflectance: if striped {
                            0.08
                        } else if is_ground(s.name) {
                            MATTE_REFLECTANCE
                        } else {
                            0.5
                        },
                        ..default()
                    });
                    if map.3 == Level::Embassy {
                        let period = if striped {
                            super::embassy_light::TURF
                        } else {
                            embassy_texture_period(s.color, s.name)
                        };
                        super::parallax::register(
                            commands.commands_mut(),
                            material.id(),
                            tex_path,
                            period,
                        );
                    }
                    material
                });
        }
    }
    // The distillery's roof ballast also lies on the flat roofs by the square.
    if let Some(ballast) = fallback_palette.get(&("gravel", 0xb4b0a8, false)) {
        street.push(("Roof Gravel", ballast.clone()));
    }
    commands.commands_mut().insert_resource(StreetStone(street));
    let wheel_mesh = map
        .1
        .iter()
        .any(|(n, _)| matches!(*n, "car" | "bus" | "tank"))
        .then(|| {
            let m = meshes.add(Cylinder::new(0.36, 0.28));
            let mat = materials.add(StandardMaterial {
                base_color: color(0x1f2120),
                perceptual_roughness: 0.92,
                ..default()
            });
            (m, mat)
        });
    let mut tiles = std::collections::HashMap::new();
    for (&index, tile) in &map.5.surface_tiles {
        if map.0[index].disabled {
            continue;
        }
        let s = &map.0[index];
        let Ok(img) = crate::sim::maps::surface_tile(tile) else {
            continue;
        };
        use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
        let mut texture = Image::new(
            Extent3d {
                width: img.width(),
                height: img.height(),
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            img.into_raw(),
            TextureFormat::Rgba8UnormSrgb,
            default(),
        );
        texture.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            ..ImageSamplerDescriptor::linear()
        });
        let mat = materials.add(StandardMaterial {
            base_color_texture: Some(images.add(texture)),
            perceptual_roughness: 0.87,
            ..default()
        });
        commands.spawn((
            Mesh3d(meshes.add(tiled_box(s.size / 2.))),
            MeshMaterial3d(mat),
            s.pose.with_scale(s.size),
        ));
    }
    let mut part = |mesh: &Handle<Mesh>, pose: Transform, rgb: u32| {
        let mat = palette.entry(rgb).or_insert_with(|| {
            materials.add(StandardMaterial {
                base_color: color(rgb),
                metallic: if matches!(rgb, 0x252928 | 0x333532 | 0x464845 | 0x30342f | 0x232423) {
                    0.65
                } else {
                    0.
                },
                emissive: if rgb == 0xffaa43 {
                    LinearRgba::rgb(65000., 26000., 3600.)
                } else {
                    LinearRgba::BLACK
                },
                perceptual_roughness: if rgb == 0x464845 { 0.41 } else { 0.78 },
                ..default()
            })
        });
        (Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), pose)
    };
    let at = |p, size| Transform::from_translation(p).with_scale(size);
    for (name, pose) in &map.1 {
        if matches!(*name, "car" | "bus" | "tank") {
            let boxes = crate::sim::maps::vehicle_cover_boxes(name);
            for &(local_pos, local_size, rgb) in boxes {
                let world_pos =
                    pose.translation + pose.rotation * (Vec3::from_array(local_pos) * pose.scale);
                let world_size = Vec3::from_array(local_size) * pose.scale.abs();
                commands.spawn(part(
                    &cube,
                    Transform {
                        translation: world_pos,
                        rotation: pose.rotation,
                        scale: world_size,
                    },
                    rgb,
                ));
            }
            if let Some((w_mesh, w_mat)) = &wheel_mesh {
                let wheel_offsets: &[(f32, f32)] = match *name {
                    "car" => &[(-0.92, -1.3), (0.92, -1.3), (-0.92, 1.3), (0.92, 1.3)],
                    "bus" => &[(-1.26, -3.4), (1.26, -3.4), (-1.26, 3.4), (1.26, 3.4)],
                    "tank" => &[
                        (-1.72, -2.4),
                        (1.72, -2.4),
                        (-1.72, -0.8),
                        (1.72, -0.8),
                        (-1.72, 0.8),
                        (1.72, 0.8),
                        (-1.72, 2.4),
                        (1.72, 2.4),
                    ],
                    _ => &[],
                };
                for &(wx, wz) in wheel_offsets {
                    let pos = pose.translation + pose.rotation * (vec3(wx, 0.36, wz) * pose.scale);
                    commands.spawn((
                        Mesh3d(w_mesh.clone()),
                        MeshMaterial3d(w_mat.clone()),
                        Transform {
                            translation: pos,
                            rotation: pose.rotation
                                * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                            scale: pose.scale,
                        },
                    ));
                }
            }
            continue;
        }
    }
    if map.3 != Level::Range && map.3 != Level::Embassy {
        // Merge static fallback-textured solids by semantic surface type into one
        // batched mesh per material (~6-10 draw calls instead of thousands).
        let mut buckets: std::collections::BTreeMap<&'static str, Vec<&crate::sim::Solid>> =
            std::collections::BTreeMap::new();
        for (index, s) in map.0.iter().enumerate() {
            if map.5.surface_tiles.contains_key(&index)
                || s.name == "trunk"
                || s.collision_only
                || s.name == "moving plate"
                || s.name == "board"
            {
                continue;
            }
            buckets.entry(s.name).or_default().push(s);
        }
        for (name, group) in buckets {
            let (tex_path, period, roughness) = fallback_surface(name);
            let mesh = meshes.add(build_batched_surface_mesh(&group, period, map));
            let mat = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                stochastic_tiling: anti_tile(tex_path),
                base_color_texture: Some(load_repeating_texture(assets, tex_path)),
                perceptual_roughness: roughness,
                metallic: if matches!(name, "metal" | "rail" | "rail support" | "moving plate") {
                    0.45
                } else {
                    0.
                },
                reflectance: if is_ground(name) {
                    MATTE_REFLECTANCE
                } else {
                    0.5
                },
                ..default()
            });
            super::parallax::register(commands.commands_mut(), mat.id(), tex_path, period);
            let entity = commands.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(mat.clone()),
                Transform::default(),
            ));
            if let Some(rule) = rule_for(tex_path) {
                varied.add(entity.id(), mat, rule);
            }
        }
        varied.finish(commands.commands_mut(), materials);
        return;
    }
    // Bound generated geometry even for densely overlapping downloaded walls.
    let mut mesh_budget = 1_200_000;
    let layout = map
        .5
        .baked_light
        .as_ref()
        .map(|_| super::indirect::Layout::new(map));
    for (index, s) in map.0.iter().enumerate() {
        if map.5.surface_tiles.contains_key(&index) || s.name == "trunk" || s.collision_only {
            continue;
        }
        let clipped;
        let shape = if mesh_budget > 0
            && map.5.name == "embassy"
            && s.name == "lawn"
            && s.size.x > 0.1
            && s.size.z > 0.1
            && s.size.y < 0.015
            && s.pose.rotation == Quat::IDENTITY
        {
            let lawn =
                super::embassy_light::floor(s.size, Vec3::ONE, s.pose.translation, map, true);
            mesh_budget -= lawn.count_vertices() as i64;
            clipped = meshes.add(lawn);
            &clipped
        } else if map.3 == Level::Embassy {
            let period = embassy_texture_period(s.color, s.name);
            if mesh_budget > 0
                && let Some(mesh) = trim_shared_faces(s, &map.0[..index], period)
            {
                mesh_budget -= mesh.count_vertices() as i64;
                if mesh.count_vertices() == 0 {
                    continue;
                }
                clipped = meshes.add(mesh);
                &clipped
            } else {
                tiles
                    .entry((s.size.to_array().map(f32::to_bits), f32::to_bits(period)))
                    .or_insert_with(|| meshes.add(tiled_box(s.size / period)))
            }
        } else if map.3 != Level::Range {
            let period = fallback_surface(s.name).1;
            tiles
                .entry((s.size.to_array().map(f32::to_bits), f32::to_bits(period)))
                .or_insert_with(|| meshes.add(tiled_box(s.size / period)))
        } else {
            &cube
        };
        let striped = striped_lawn(map, s);
        let key = (s.name, s.color, striped);
        let (mesh, mat, pose, rule) = if let Some(mat) = fallback_palette.get(&key) {
            let rule = if s.name == "glass" {
                None
            } else if striped {
                rule_for("embassy-lawn.jpg")
            } else {
                rule_for(fallback_surface(s.name).0)
            };
            (
                Mesh3d(shape.clone()),
                MeshMaterial3d(mat.clone()),
                s.pose.with_scale(s.size),
                rule,
            )
        } else {
            let (mesh, mat, pose) = part(shape, s.pose.with_scale(s.size), s.color);
            let rule = map.5.texture_variations.iter().find(|r| {
                crate::map_art::PALETTE.contains(&(s.color, texture_asset_path(&r.texture)))
            });
            (mesh, mat, pose, rule)
        };
        let receiver = layout.as_ref().and_then(|l| l.wall(index));
        if receiver.is_some() {
            super::indirect::Layout::unwrap_wall(&mut meshes.get_mut(&mesh.0).unwrap());
        }
        let mut entity = commands.spawn((mesh, pose));
        if let Some(receiver) = receiver {
            entity.insert(receiver);
        }
        if let Some(rule) = rule {
            varied.add(entity.id(), mat.0, rule);
        } else {
            entity.insert(mat);
        }
        if s.name == "moving plate" {
            entity.insert(Moving);
        }

        if s.name == "board" {
            for (i, d) in [0.83, 0.65, 0.51, 0.28, 0.12].into_iter().enumerate() {
                let center = s.pose.translation + Vec3::Z * (0.052 + i as f32 * 0.002);
                commands.spawn(part(
                    &disc,
                    at(center, vec3(d, 0.002, d))
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                    [0x272d2c, 0xeee7d2, 0x272d2c, 0xd84e25, 0xffdb94][i],
                ));
            }
        }
    }
    if map.3 != Level::Range {
        varied.finish(commands.commands_mut(), materials);
        return;
    }
    let mut labels = Vec::new();
    for (i, &[x, z]) in map.5.stations.iter().enumerate() {
        let root = crate::injury::station([x, z]);
        labels.push((x, -z, Some(Vec2::new(x, z).length().round())));
        commands
            .spawn((root, kit::Dummy::new(i), Visibility::default()))
            .with_children(|body| kit::soldier(body, assets, None, rifle_models::Owner::Fixed, i));
    }
    // Seven-segment range markers. Hide the soldier labels until reveal.
    for (x, d, station) in map
        .0
        .iter()
        .filter(|solid| solid.name == "board")
        .map(|solid| {
            let p = solid.pose.translation;
            (p.x, (-p.z).round(), None)
        })
        .chain(labels)
    {
        let number = station.unwrap_or(d);
        let scale = station.map_or(1., |m| (m / 17.).max(1.));
        let y = 2.44 + (scale - 1.) * 0.45;
        let marker = station.is_some();
        let label = format!("{}", number as u32);
        for (i, digit) in label.bytes().enumerate() {
            let mask = [63, 6, 91, 79, 102, 109, 125, 7, 127, 111][(digit - b'0') as usize];
            for (j, (u, v)) in [
                (0., 1.),
                (0.5, 0.5),
                (0.5, -0.5),
                (0., -1.),
                (-0.5, -0.5),
                (-0.5, 0.5),
                (0., 0.),
            ]
            .into_iter()
            .enumerate()
            {
                if mask & (1 << j) == 0 {
                    continue;
                }
                let w = if j % 3 == 0 {
                    vec3(0.108, 0.022, 0.01)
                } else {
                    vec3(0.022, 0.108, 0.01)
                };
                let center = x + (i as f32 - (label.len() - 1) as f32 * 0.5) * 0.18 * scale;
                let mut sign = commands.spawn(part(
                    &cube,
                    at(
                        vec3(center + u * 0.11 * scale, y + v * 0.11 * scale, -d + 0.01),
                        w * scale,
                    ),
                    0xffcf63,
                ));
                if marker {
                    sign.insert((Concealment::Markers, Visibility::Hidden));
                }
            }
        }
        let mut sign = commands.spawn(part(
            &cube,
            at(
                vec3(x, y, -d - 0.02),
                vec3(0.69 * scale, 0.36 * scale, 0.04),
            ),
            0x252928,
        ));
        if marker {
            sign.insert((Concealment::Markers, Visibility::Hidden));
        }
    }
    varied.finish(commands.commands_mut(), materials);
}

/// Spheres at least this wide (m) get the fine mesh: a hand-span lamp globe
/// seen from below already shows the coarse mesh's facets.
const SMOOTH_SPHERE: f32 = 0.15;

/// Smaller spheres keep their near mesh out to this many of their own widths.
const SMALL_SPHERE_DETAIL_WIDTHS: f32 = 300.;

// Crop the three stacked gallery prints inside their borders to avoid bleed.
fn painting_uv(row: f32) -> bevy::math::Affine2 {
    bevy::math::Affine2::from_scale_angle_translation(
        Vec2::new(0.675, -0.321),
        0.,
        Vec2::new(0.1625, row / 3. + 0.325),
    )
}

pub(super) fn texture_asset_path(tex: &crate::sim::maps::Texture) -> &'static str {
    use crate::sim::maps::Texture;
    match tex {
        Texture::Soil => "fc-ground.jpg",
        Texture::Marble => "marble_tiles.jpg",
        Texture::Paving => "concrete_pavement_02.jpg",
        Texture::Track => "fc-track.jpg",
        Texture::Asphalt => "asphalt_02.jpg",
        Texture::Cobblestone => "cobblestone_square.jpg",
        Texture::Brick => "brick.jpg",
        Texture::RedBrick => "red_brick_03.jpg",
        Texture::Sandstone => "old_sandstone_02.jpg",
        Texture::Concrete => "cracked_concrete_wall.jpg",
        Texture::Granite => "temple-granite.jpg",
        Texture::Plaster => "clay_plaster.jpg",
        Texture::Wood => "wood.jpg",
        Texture::Planks => "wood_plank_wall.jpg",
        Texture::RoofTile => "grey_roof_tiles.jpg",
        Texture::MetalShutter => "painted_metal_shutter.jpg",
        Texture::Pool => "caustics.jpg",
        Texture::Damask => "damask.jpg",
        Texture::Sand => "sand.jpg",
        // Bundled locally, generated by scripts/make-bamboo-textures.py (#767).
        Texture::Bamboo => "bamboo.png",
        Texture::BambooLeaf => "bamboo-leaf.png",
        Texture::CherrySpray => "cherry-spray.png",
        Texture::CherryTrail => "cherry-trail.png",
        Texture::Geranium => "geranium.png",
        Texture::ReedBed => "reed-bed.png",
        Texture::PalmFrond => "date-leaf.png",
        Texture::Limewash => "limewash.png",
        Texture::Casement => "casement.png",
        Texture::Shopfront => "shopfront.png",
        Texture::LogEnds => "log-ends.png",
        Texture::Rubble => "rubble.png",
        Texture::Hills | Texture::Canal | Texture::Alps => "gallery.jpg",
    }
}

/// Draws each door leaf as a wooden box, or a plainly painted one;
/// [`DoorLeaf`] keeps it where the door stands.
fn spawn_doors(
    commands: &mut ChildSpawnerCommands,
    map: &Range,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    assets: &AssetServer,
) {
    if map.doors().is_empty() {
        return;
    }
    let (path, period, roughness) = crate::map_art::fallback_surface("wood");
    let texture = load_repeating_texture(assets, path);
    let cube = meshes.add(Cuboid::default());
    // The hinges move independently, but the joinery on both faces and
    // across doors can use the same grain and finishes.
    let mut wood = std::collections::HashMap::new();
    let mut grain = |size: Vec3| {
        wood.entry(size.to_array().map(f32::to_bits))
            .or_insert_with(|| meshes.add(tiled_box(size / period)))
            .clone()
    };
    let mut finishes = Vec::new();
    for (i, door) in map.doors().iter().enumerate() {
        let leaf = &map.0[door.solid];
        if let Some(path) = door.style.and_then(super::door_art::model) {
            let scene = GltfAssetLabel::Scene(0).from_asset(crate::map_art::path(path));
            commands.spawn((
                DoorLeaf(i),
                leaf.pose,
                Visibility::default(),
                WorldAssetRoot(assets.load(scene)),
            ));
            continue;
        }
        let mut finish = |f: super::door_art::Finish| {
            use super::door_art::Finish;
            let paint = matches!(f, Finish::Paint(_)).then_some((leaf.color, door.painted));
            let key = (f, paint);
            if let Some((_, handle)) = finishes.iter().find(|(k, _)| *k == key) {
                return Handle::clone(handle);
            }
            let handle = materials.add(match f {
                Finish::Paint(k) => StandardMaterial {
                    // Shaded joinery: lighter fields, darker stiles.
                    base_color: (color(leaf.color).to_linear() * k).with_alpha(1.).into(),
                    base_color_texture: (!door.painted).then(|| texture.clone()),
                    perceptual_roughness: if door.painted { 0.55 } else { roughness },
                    ..default()
                },
                Finish::Glass => StandardMaterial {
                    base_color: color(0x1f2a30),
                    perceptual_roughness: 0.08,
                    metallic: 0.2,
                    reflectance: 0.6,
                    ..default()
                },
                Finish::Iron => StandardMaterial {
                    base_color: color(0x1c1c1e),
                    perceptual_roughness: 0.6,
                    metallic: 0.7,
                    ..default()
                },
                Finish::Brass => StandardMaterial {
                    base_color: color(0xb08d3c),
                    perceptual_roughness: 0.3,
                    metallic: 1.,
                    ..default()
                },
            });
            if matches!(paint, Some((_, false))) {
                super::parallax::register(commands.commands_mut(), handle.id(), path, period);
            }
            finishes.push((key, handle.clone()));
            handle
        };
        let slab = finish(super::door_art::Finish::Paint(1.));
        let parts: Vec<_> = door
            .style
            .map(|style| super::door_art::parts(style, leaf.size))
            .unwrap_or_default()
            .into_iter()
            .map(|p| {
                let pose = Transform::from_translation(p.centre)
                    .with_rotation(Quat::from_rotation_z(p.tilt))
                    .with_scale(p.size);
                let wooden = !door.painted && matches!(p.finish, super::door_art::Finish::Paint(_));
                let material = finish(p.finish);
                // Bare wood carries the grain's relief, which needs tangents.
                let mesh = if wooden { grain(p.size) } else { cube.clone() };
                (mesh, material, pose)
            })
            .collect();
        // The leaf stands unscaled so the parts keep their shape; the slab
        // is scaled to the leaf's size underneath them.
        commands
            .spawn((DoorLeaf(i), leaf.pose, Visibility::default()))
            .with_children(|leaf_parts| {
                leaf_parts.spawn((
                    Mesh3d(grain(leaf.size)),
                    MeshMaterial3d(slab),
                    Transform::from_scale(leaf.size),
                ));
                for (mesh, material, pose) in parts {
                    leaf_parts.spawn((Mesh3d(mesh), MeshMaterial3d(material), pose));
                }
            });
    }
}

/// Each window pane hides independently when broken.
fn spawn_panes(
    commands: &mut ChildSpawnerCommands,
    map: &Range,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    if map.panes().is_empty() {
        return;
    }
    let cube = meshes.add(Cuboid::default());
    let mut tints = std::collections::HashMap::new();
    for (i, pane) in map.panes().iter().enumerate() {
        let (whole, cracked) = tints.entry(pane.color).or_insert_with(|| {
            (
                materials.add(glass_material(pane.color, false)),
                materials.add(glass_material(pane.color, true)),
            )
        });
        let window = WindowPane {
            index: i,
            whole: whole.clone(),
            cracked: cracked.clone(),
        };
        commands.spawn((
            window.appearance(pane.state),
            window,
            Mesh3d(cube.clone()),
            pane.pose.with_scale(pane.size),
            // Glass lets the daylight into the room behind it.
            bevy::light::NotShadowCaster,
        ));
    }
}

/// Visual rails, rungs and brackets. The climb volume is independent of the fittings.
fn ladder_parts(ladder: &crate::sim::maps::Ladder) -> Vec<(Transform, u32)> {
    let out = Vec3::new(ladder.normal.x, 0., ladder.normal.y);
    let right = Vec3::Y.cross(out).normalize_or(Vec3::Z);
    let rot = Quat::from_rotation_y(out.x.atan2(out.z));
    let part = |translation, scale, rgb| {
        let pose = Transform {
            translation,
            rotation: rot,
            scale,
        };
        (pose, rgb)
    };
    let mut parts = Vec::new();
    let (half_width, bottom, top, rail_color, rung_color) = if ladder.vehicle {
        (0.22, 0.39, ladder.height + 0.09, 0x171b20, 0x282e34)
    } else {
        (0.26, 0., ladder.height + 0.85, 0x30342f, 0x464845)
    };
    let gauge = if ladder.vehicle { 0.034 } else { 0.045 };
    for side in [-half_width, half_width] {
        let foot = ladder.base + right * side;
        parts.push(part(
            foot + Vec3::Y * ((bottom + top) * 0.5),
            vec3(gauge, top - bottom, gauge),
            rail_color,
        ));
        for frac in [0.15, 0.50, 0.85] {
            let mount = foot + Vec3::Y * (bottom + (ladder.height - bottom) * frac);
            parts.push(part(mount - out * 0.16, vec3(0.04, 0.04, 0.32), 0x252928));
            if ladder.vehicle {
                parts.push(part(mount, vec3(0.05, 0.073, 0.048), 0x101419));
                parts.push(part(
                    mount + out * 0.026,
                    vec3(0.017, 0.017, 0.008),
                    0x848786,
                ));
            }
        }
        if !ladder.vehicle {
            // Above the roof the rail bends over the edge and down onto the
            // deck, so it does not stand free past the eaves.
            let over = 0.55;
            parts.push(part(
                foot + Vec3::Y * top - out * (over * 0.5),
                vec3(gauge, gauge, over),
                rail_color,
            ));
            parts.push(part(
                foot - out * over + Vec3::Y * ((ladder.height + top) * 0.5),
                vec3(gauge, top - ladder.height, gauge),
                rail_color,
            ));
        }
    }
    let spacing = if ladder.vehicle { 0.26 } else { 0.32 };
    let first = if ladder.vehicle {
        bottom + 0.06
    } else {
        spacing
    };
    let count = ((ladder.height - first) / spacing).floor() as usize + 1;
    for r in 0..count {
        let rung = ladder.base + Vec3::Y * (first + r as f32 * spacing);
        parts.push(part(rung, vec3(2. * half_width, 0.032, 0.032), rung_color));
    }
    parts
}

/// Apparent distance at the normal field of view. A scope brings fine
/// detail back without changing which objects hide a player.
pub(super) fn distance_scale(projection: &Projection) -> f32 {
    match projection {
        Projection::Perspective(lens) => (lens.fov * 0.5).tan() / (1.05_f32 * 0.5).tan(),
        _ => 1.,
    }
}

#[derive(Component)]
pub(super) struct MeshDetail {
    pub(super) near: Handle<Mesh>,
    pub(super) far: Handle<Mesh>,
    pub(super) switch_distance: f32,
}

impl MeshDetail {
    // Move 20% closer before restoring detail to avoid flicker at the boundary.
    fn distant(&self, distance_squared: f32, was_far: bool) -> bool {
        let threshold = if was_far { 0.8 } else { 1. };
        distance_squared > (threshold * self.switch_distance).powi(2)
    }

    fn at_distance<'a>(
        &'a self,
        d2: f32,
        current: &Handle<Mesh>,
        privet: Option<&'a DistantPrivet>,
    ) -> &'a Handle<Mesh> {
        if let Some(plant) = privet {
            // At 1440p a 1.65 m shrub is around 90 px tall at the first
            // transition and 50 px at the second. Hold each tier on approach.
            let near = 22. * if current == &self.near { 1. } else { 0.8 };
            let far = 40. * if current == &plant.mesh { 0.86 } else { 1. };
            if d2 > (plant.scale * far).powi(2) {
                &plant.mesh
            } else if d2 > (plant.scale * near).powi(2) {
                &self.far
            } else {
                &self.near
            }
        } else if self.distant(d2, current != &self.near) {
            &self.far
        } else {
            &self.near
        }
    }
}

/// The coarse hedge that casts the shadow of a close one. Seen only by
/// lights, it has a ninth of the triangles of the plant it stands in for.
#[derive(Component)]
pub(super) struct HedgeShadow;

#[derive(Component)]
pub(super) struct DistantPrivet {
    mesh: Handle<Mesh>,
    scale: f32,
    full: Handle<foliage::Hedge>,
    single_pass: Handle<foliage::FarHedge>,
}

type DetailMesh = (
    Entity,
    &'static Transform,
    &'static MeshDetail,
    &'static mut Mesh3d,
    Option<&'static DistantPrivet>,
    Has<MeshMaterial3d<foliage::FarHedge>>,
    Option<&'static Children>,
    Has<bevy::light::NotShadowCaster>,
);

pub(super) fn mesh_details(
    meshes: Res<Assets<Mesh>>,
    preset: Res<Detail>,
    (aa, hidden, settings): (
        Res<AntiAliasing>,
        Res<HiddenScenery>,
        Res<settings::Settings>,
    ),
    camera: Single<(&Transform, &Projection), With<Camera3d>>,
    mut parts: Query<DetailMesh>,
    mut shadows: Query<&mut Visibility, With<HedgeShadow>>,
    mut commands: Commands,
) {
    let scale = distance_scale(camera.1).powi(2);
    // Temporal AA and GPU occlusion need the complete depth prepass.
    let single_pass = *preset != Detail::High
        && *aa == AntiAliasing::Msaa
        && !hidden.cull
        && settings.ambient_occlusion() == settings::Occlusion::Auto;
    for (entity, pose, detail, mut mesh, plant, single, children, no_shadow) in &mut parts {
        let d2 = pose.translation.distance_squared(camera.0.translation) * scale;
        let wanted = detail.at_distance(d2, &mesh.0, plant.filter(|_| *preset != Detail::High));
        if &mesh.0 != wanted && meshes.contains(wanted) {
            mesh.0 = wanted.clone();
        }
        let near = mesh.0 == detail.near && meshes.contains(&detail.far);
        for child in children.into_iter().flatten() {
            if let Ok(mut shown) = shadows.get_mut(*child) {
                let want = if near {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
                shown.set_if_neq(want);
                if near != no_shadow {
                    if near {
                        commands.entity(entity).insert(bevy::light::NotShadowCaster);
                    } else {
                        commands
                            .entity(entity)
                            .remove::<bevy::light::NotShadowCaster>();
                    }
                }
            }
        }
        if let Some(plant) = plant {
            let use_single = single_pass && mesh.0 != detail.near;
            if use_single && !single {
                commands
                    .entity(entity)
                    .remove::<MeshMaterial3d<foliage::Hedge>>()
                    .insert(MeshMaterial3d(plant.single_pass.clone()));
            } else if !use_single && single {
                commands
                    .entity(entity)
                    .remove::<MeshMaterial3d<foliage::FarHedge>>()
                    .insert(MeshMaterial3d(plant.full.clone()));
            }
        }
    }
}

// Keep the twig roots on the sway pivot. Rotate the lateral fans in the
// plane of the spray because its source box is only a centimetre deep.
fn bamboo_spray() -> Mesh {
    let twig = Mesh::from(Rectangle::new(1., 1.));
    let mut spray = twig.clone();
    for side in [-1., 1.] {
        let root = Vec3::Y * 0.5;
        let rotation = Quat::from_rotation_z(side * 0.92);
        let half = 0.37;
        let offset = root - rotation * Vec3::Y * half;
        let transform = Transform::from_translation(offset + Vec3::Z * side * 0.3)
            .with_rotation(rotation)
            .with_scale(Vec3::splat(2. * half));
        spray
            .merge(&twig.clone().transformed_by(transform))
            .expect("same twig layout");
    }
    spray
}

// Local X runs from crown to tip. Fold the two rows of leaflets
// around their rib and increase the droop toward the tip.
fn palm_frond() -> Mesh {
    let mut mesh = Plane3d::default()
        .mesh()
        .size(1., 1.)
        .subdivisions(7)
        .build();
    let mut uv = Vec::new();
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for p in positions {
            let [x, _, z] = *p;
            let u = x + 0.5;
            uv.push([u, z + 0.5]);
            *p = [x, -z, 0.65 * u * (1. - u) - 0.36 * z.abs()];
        }
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.compute_smooth_normals();
    mesh
}

// Intersect the sprays through the branch, with a third sloping plane
// visible from below. Unlike a textured box this has no stretched edge faces.
fn plant_cluster(trailing: bool) -> Mesh {
    // Bow each spray out from its stem so it retains volume edge-on.
    let mut card = Plane3d::default()
        .mesh()
        .size(1., 1.)
        .subdivisions(3)
        .build();
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
        card.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for p in positions {
            let [x, _, z] = *p;
            let bend = if trailing {
                0.35 * (z + 0.5).powi(2) - 0.55 * x * x
            } else {
                0.63 * (x * x + z * z) - 0.07
            };
            *p = [x, -z, bend];
        }
    }
    let mut mesh = card.clone();
    for rotation in [
        Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
        if trailing {
            Quat::from_rotation_y(0.78)
        } else {
            Quat::from_rotation_x(1.12)
        },
    ] {
        mesh.merge(
            &card
                .clone()
                .transformed_by(Transform::from_rotation(rotation)),
        )
        .expect("identical rectangle layouts");
    }
    // Light one rounded canopy rather than three differently lit rectangles.
    // The foliage pass keeps this shading on the back of each cutout too.
    let normals: Vec<_> = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap()
        .iter()
        .map(|&[x, y, z]| Vec3::new(x, 0.75 + y, z).normalize().to_array())
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh
}

// Bake depth at load time. Vertex colours stay anchored to the bank while
// Flowing moves the caustic texture and its normals over the surface.
fn pool_surface(
    prop: &crate::sim::maps::Decoration,
    terrain: &crate::sim::maps::TerrainMesh,
) -> Mesh {
    let size = Vec3::from_array(prop.size);
    let center = Vec3::from_array(prop.pos);
    let rot = Quat::from_array(prop.rot);
    let repeats = prop.texture_repeats.unwrap_or([1.; 3]);
    let mut surface = Plane3d::default()
        .mesh()
        .size(1., 1.)
        .subdivisions(95)
        .build()
        .translated_by(Vec3::Y * 0.5);
    let mut colors = Vec::new();
    let mut uv = Vec::new();
    for &p in surface
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap()
    {
        let world = center + rot * (size * Vec3::from_array(p));
        let depth = terrain
            .sample(world.x, world.z)
            .map_or(1., |(h, _)| world.y - h);
        let shallow = (1. - depth.max(0.) / 1.08).clamp(0., 1.);
        let edge = (-depth.abs() * 32.).exp();
        colors.push([
            0.18 + 2.45 * shallow + edge,
            0.36 + 2.45 * shallow + edge,
            0.55 + 1.12 * shallow + edge,
            1.,
        ]);
        uv.push([(p[0] + 0.5) * repeats[0], (p[2] + 0.5) * repeats[2]]);
    }
    surface.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    surface.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    surface
}

/// Bake soft contact shade into existing terrain vertices once at map load.
/// Only the strongest occluder counts, even at overlapping wall corners.
fn ground_contacts(terrain: &crate::sim::maps::TerrainMesh, map: &Range) -> Vec<f32> {
    let mut gain = vec![1.0_f32; terrain.heights.len()];
    let origin = Vec2::from_array(terrain.origin);
    let cell = terrain.cell_size;
    // Bound the total raster work for downloaded maps with overlapping solids.
    let mut remaining = 1_000_000;
    for s in &map.0 {
        // Invisible perimeter barriers surround open sand and quay slabs.
        if s.collision_only && s.name == "wall" && s.size.y >= 40. {
            continue;
        }
        if !matches!(
            s.name,
            "wall" | "stone" | "trunk" | "metal" | "wood" | "brick"
        ) || s.size.y < 0.28
        {
            continue;
        }
        let pos = s.pose.translation;
        let half = s.size.xz() * 0.5;
        let reach = half.length() + 1.8;
        let inverse = s.pose.rotation.inverse();
        let lo = ((pos.xz() - origin - reach) / cell).ceil().max(Vec2::ZERO);
        let hi = ((pos.xz() - origin + reach) / cell).floor();
        if hi.min_element() < 0. {
            continue;
        }
        for r in lo.y as usize..=(hi.y as usize).min(terrain.rows - 1) {
            for c in lo.x as usize..=(hi.x as usize).min(terrain.cols - 1) {
                if remaining == 0 {
                    return gain;
                }
                remaining -= 1;
                let idx = r * terrain.cols + c;
                let y = terrain.heights[idx];
                let gap = (pos.y - y).abs() - s.size.y * 0.5;
                if gap > 0.35 {
                    continue;
                }
                let delta = origin + vec2(c as f32, r as f32) * cell - pos.xz();
                let local = (inverse * vec3(delta.x, 0., delta.y)).xz();
                let dist = (local.abs() - half).max(Vec2::ZERO).length();
                let weight = (1. - dist / 1.8).max(0.) * (1. - gap.max(0.) / 0.35);
                gain[idx] = gain[idx].min(1. - 0.72 * weight * weight);
            }
        }
    }
    gain
}

fn spawn_map_visuals(
    commands: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    assets: &AssetServer,
    map: &Range,
) {
    let visuals = &map.5;
    use crate::sim::maps::{Model, Texture};
    let cube = meshes.add(Cuboid::default());
    let mut cells = (map.3 == Level::Embassy).then(|| super::wall_visibility::Cells::new(&map.0));
    if let Some(scene_path) = &visuals.visual_scene {
        let mut scene = commands.spawn((
            WorldAssetRoot(
                assets.load(GltfAssetLabel::Scene(0).from_asset(crate::map_art::path(scene_path))),
            ),
            Transform::default(),
            ConvertedScenery,
            super::surface_pick::Imported(None),
        ));
        mesh_edit::attach(&mut scene, &visuals.design.mesh_edits, None);
        scene.observe(super::surface_pick::bind);
        if !visuals.scene_objects.is_empty() {
            scene.observe(bind_scene_objects);
        }
        if visuals.name == "the-country" {
            scene.observe(bind_waterwheel);
        }
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) && visuals.terrain.is_some() {
            scene.observe(super::scenery_tiles::partition);
        }
    }
    if let Some(terrain) = &visuals.terrain {
        let tex_path = texture_asset_path(&terrain.texture);
        let mut mesh = build_terrain_mesh(terrain);
        if visuals.baked_light.is_some() {
            super::indirect::Layout::new(map).ground(&mut mesh, terrain);
        }
        if visuals.name == "waldau" && terrain.texture == Texture::Soil {
            // Warp the six-metre grass repeat at two incommensurate scales.
            // Broad dry patches keep rows of identical tufts from reading at range.
            let mut uv = Vec::new();
            let mut tint = Vec::new();
            for &[x, y, z] in mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
            {
                let a = (x * 0.193 + z * 0.14 + (z * 0.45).sin()).sin();
                let b = (z * 0.27 - x * 0.11 + (x * 0.37).cos()).cos();
                uv.push([
                    (x + b * 0.69) / terrain.uv_scale,
                    (z + a * 0.82) / terrain.uv_scale,
                ]);
                let dry = 0.5 + 0.25 * (a + b);
                let shade = 0.86 + 0.14 * (x * 0.71 + z * 0.58 + y).sin();
                tint.push([
                    shade * (0.62 + 0.58 * dry),
                    shade * (0.91 + 0.15 * dry),
                    shade * (0.85 - 0.18 * dry),
                    1.,
                ]);
            }
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, tint);
        }
        if visuals.name == "temple" && terrain.texture == Texture::Soil {
            // Patchy moss in the garden. Anchor colour variation in metres so
            // the damp hollows stay in place across texture repeats.
            let normals: Vec<[f32; 3]> = mesh
                .attribute(Mesh::ATTRIBUTE_NORMAL)
                .unwrap()
                .as_float3()
                .unwrap()
                .to_vec();
            let tint: Vec<_> = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
                .iter()
                .zip(normals)
                .map(|(&[x, y, z], n)| {
                    let fleck =
                        (x * 0.79 + (z * 0.54).sin()).cos() * (z * 1.14 + (x * 0.4).cos()).sin();
                    let patch = (x * 0.25 + z * 0.12 + fleck).sin() * (z * 0.42 - x * 0.09).cos();
                    // Wet, darker banks where the ground drops to the stream.
                    let damp = ((0.3 - y) * 1.6).clamp(0., 1.);
                    // Broad drifts of drier, browner turf and darker damp
                    // moss over tens of metres break the carpet at range.
                    let drift = (x * 0.047 + (z * 0.031).sin() * 2.1).sin()
                        * (z * 0.053 - (x * 0.029).cos() * 1.7).cos();
                    let dry = drift.max(0.);
                    let lush = (-drift).max(0.);
                    let light =
                        (1.0 + 0.37 * fleck + 0.43 * patch - 0.38 * damp) * (1. - 0.16 * lush);
                    // Cool the moss away from the ochre carpet it read as:
                    // living moss is green, browning only in the dry drifts.
                    let mut rgb = [
                        light * (0.86 + 0.14 * patch + 0.2 * dry),
                        light * (1.02 - 0.04 * dry),
                        light * (0.84 - 0.16 * patch - 0.1 * dry),
                    ];
                    // Beyond the garden the slopes climb into dark conifer
                    // forest, with grey rock on the steep faces and spurs.
                    let outside = ((x.abs().max(z.abs()) - 80.) / 25.).clamp(0., 1.);
                    let forest = outside * ((y - 6.) / 14.).clamp(0., 1.);
                    let steep = 0.8 * ((0.93 - n[1]) / 0.2).clamp(0., 1.) * outside;
                    // Bedding planes and lichen streaks break the faces.
                    let strata = 0.7
                        + 0.26 * (y * 0.9 + (x * 0.07).sin() * 2.3 + (z * 0.06).cos() * 1.9).sin()
                        + 0.12 * fleck;
                    // Trodden earth along the old paths, its edges frayed.
                    let worn = terrain_wear(terrain, x, z) * (0.8 + 0.2 * fleck);
                    // Fallen petals drift under each cherry, thickest on the
                    // lee side and broken into clumps by the fleck.
                    let petal = visuals
                        .petals
                        .iter()
                        .map(|f| {
                            let d = Vec2::new(x - f.pos[0], z - f.pos[2] + 0.6).length()
                                / (f.radius * 1.35);
                            (1. - d * d).max(0.)
                        })
                        .fold(0f32, f32::max)
                        * (0.55 + 0.45 * fleck).clamp(0., 1.)
                        * (1. - worn);
                    // Trodden paths are grey-brown earth: the moss texture is
                    // yellow-green, so the path keeps its blue and loses
                    // green (an orange tint over the grain read as planks).
                    for (c, (f, r, e)) in rgb.iter_mut().zip([
                        (0.42, 0.46, 0.9),
                        (0.5, 0.43, 0.66),
                        (0.46, 0.5, 0.95),
                    ]) {
                        *c *= 1. + forest * (f - 1.);
                        *c = *c * (1. - steep) + r * strata * steep;
                        *c *= 1. + worn * (e - 1.);
                    }
                    for (c, p) in rgb.iter_mut().zip([1.55, 1.1, 1.3]) {
                        *c *= 1. + 0.5 * petal * (p - 1.);
                    }
                    [rgb[0], rgb[1], rgb[2], 1.]
                })
                .collect();
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, tint);
            // Warp the moss repeat at two incommensurate scales, so the
            // same clumps do not line up in rows across the open garden.
            let uv: Vec<_> = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
                .iter()
                .map(|&[x, _, z]| {
                    let a = (x * 0.173 + z * 0.12 + (z * 0.41).sin()).sin();
                    let b = (z * 0.23 - x * 0.13 + (x * 0.33).cos()).cos();
                    [
                        (x + b * 0.9) / terrain.uv_scale,
                        (z + a * 1.1) / terrain.uv_scale,
                    ]
                })
                .collect();
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        }
        if visuals.name == "oasis" && terrain.texture == Texture::Sand {
            // Wind sorts bright quartz onto exposed ridges. Darken damp
            // sand near the water, leaving actual shadows to the sun pass.
            let tint: Vec<_> = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
                .iter()
                .map(|&[x, y, z]| {
                    let ridge = (y / 2.4).clamp(0., 1.);
                    let drift = (x * 0.31 + z * 0.18 + (z * 0.8).cos()).sin();
                    let wet = ((0.25 - y) * 2.8).clamp(0., 1.);
                    let gain = (1.86 + ridge * 2.35 + drift * 0.27) * (1. - 0.77 * wet);
                    [gain * 0.93, gain * 1.25, gain * 1.86, 1.]
                })
                .collect();
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, tint);
        }
        if matches!(visuals.name.as_str(), "temple" | "waldau" | "oasis")
            && let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
        {
            for (rgba, shade) in colors.iter_mut().zip(ground_contacts(terrain, map)) {
                for channel in &mut rgba[..3] {
                    *channel *= shade;
                }
            }
        }
        // Detail follows the terrain under changing moonlight, without
        // floating geometry or any extra collision on the dune slopes.
        // Tangents also carry the parallax depth map of soil and track.
        let tangents = mesh.generate_tangents().is_ok();
        let normal_map_texture = (terrain.texture == crate::sim::maps::Texture::Sand && tangents)
            .then(|| load_tiled_image(assets, "dune-normal.png", false));
        let mat = materials.add(StandardMaterial {
            normal_map_texture,
            base_color: color(terrain.color),
            stochastic_tiling: anti_tile(tex_path),
            base_color_texture: Some(load_repeating_texture(assets, tex_path)),
            perceptual_roughness: 0.94,
            reflectance: MATTE_REFLECTANCE,
            ..default()
        });
        // The terrain UVs repeat once per `uv_scale` metres.
        if tangents {
            super::parallax::register(
                commands.commands_mut(),
                mat.id(),
                tex_path,
                terrain.uv_scale,
            );
        }
        let ground = commands
            .spawn((
                super::scenery_tiles::Ground,
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(mat.clone()),
                Transform::default(),
            ))
            .id();
        if visuals.baked_light.is_some() {
            commands
                .commands_mut()
                .entity(ground)
                .insert(super::indirect::Receiver(Rect::new(0., 0., 1., 1.)));
        }
        if let Some(rule) = visuals
            .texture_variations
            .iter()
            .find(|v| v.texture == terrain.texture)
        {
            let mut varied = super::variation::Palette::default();
            varied.add(ground, mat, rule);
            varied.finish(commands.commands_mut(), materials);
        }
    }
    let mut steel = std::collections::HashMap::new();
    for ladder in &visuals.ladders {
        for (pose, rgb) in ladder_parts(ladder) {
            let mat = steel.entry(rgb).or_insert_with(|| {
                materials.add(StandardMaterial {
                    base_color: color(rgb),
                    metallic: 0.65,
                    perceptual_roughness: if rgb == 0x464845 { 0.41 } else { 0.78 },
                    ..default()
                })
            });
            commands.spawn((Mesh3d(cube.clone()), MeshMaterial3d(mat.clone()), pose));
        }
    }
    let mut privet = None;
    for (index, model) in visuals.models.iter().enumerate() {
        let asset = model.name.file();
        let scene = usize::from(model.name == Model::DistantFir);
        let wind = match model.name {
            Model::Shrub02 | Model::Shrub03 | Model::Shrub04 | Model::Shrub => Some(0.010),
            Model::Fern02 | Model::Grass => Some(0.045),
            Model::DistantFir | Model::Fir => Some(0.006),
            _ => None,
        };
        let pose = Transform::from_translation(Vec3::from_array(model.pos))
            .with_rotation(Quat::from_array(model.rot))
            .with_scale(Vec3::from_array(model.scale));
        let mut entity = commands.spawn(pose);
        if model.name != Model::Privet {
            mesh_edit::attach(&mut entity, &visuals.design.mesh_edits, Some(index));
            entity
                .insert(super::surface_pick::Imported(Some(index)))
                .observe(super::surface_pick::bind);
        }
        if cells.is_some() {
            entity.insert(wall_visibility::ModelVisibility::default());
        }
        // Large assemblies span several cells. Let Bevy cull their
        // individual meshes rather than hiding them by their pivot.
        if matches!(
            model.name,
            Model::Privet
                | Model::GarageCar
                | Model::Sedan
                | Model::Taxi
                | Model::Bus
                | Model::Van
                | Model::BistroTable
                | Model::Bookcase
        ) && let Some(cells) = &mut cells
        {
            cells.add(
                &mut entity,
                pose.translation,
                2.5 * pose.scale.abs().max_element(),
            );
        }
        if model.name == Model::Privet {
            // The bundled privet is a single vertex-coloured primitive. Share
            // the meshes and the original material across all hedge plants.
            let (near, far, distant, material) = privet.get_or_insert_with(|| {
                let mesh = |path| {
                    assets.load::<Mesh>(
                        GltfAssetLabel::Primitive {
                            mesh: 0,
                            primitive: 0,
                        }
                        .from_asset(path),
                    )
                };
                (
                    mesh(asset),
                    mesh("privet-far.glb"),
                    Some((
                        mesh("privet-distant.glb"),
                        assets.add(foliage::far_hedge_material()),
                    )),
                    assets.add(super::foliage::hedge_material()),
                )
            });
            let address = MeshAddress::imported(Some(index), 0);
            let edit = visuals
                .design
                .mesh_edits
                .iter()
                .find(|e| e.target == address.0);
            entity.insert(address);
            let scale = pose.scale.abs().max_element();
            if edit.is_none()
                && let Some((mesh, single_pass)) = distant
            {
                entity.insert(DistantPrivet {
                    mesh: mesh.clone(),
                    scale,
                    full: material.clone(),
                    single_pass: single_pass.clone(),
                });
            }
            entity.insert((Mesh3d(near.clone()), TerrainPlant));
            if let Some(edit) = edit {
                // The hedge shader treats UVs as grass animation data. Give
                // authored UVs a standard material and sway the whole plant.
                entity.insert((
                    MeshMaterial3d(materials.add(super::foliage::hedge_material().base)),
                    super::foliage::WindSway::new(pose, 0.010),
                    mesh_edit::Pending(edit.clone()),
                ));
            } else {
                entity.insert(MeshMaterial3d(material.clone()));
                entity.with_child((
                    HedgeShadow,
                    Mesh3d(far.clone()),
                    MeshMaterial3d(material.clone()),
                    super::flashlight::own_body(),
                    Visibility::Hidden,
                ));
                entity.insert(MeshDetail {
                    near: near.clone(),
                    far: far.clone(),
                    // Switch when a 1.65 m plant spans about 60 px at 1440p.
                    switch_distance: scale * 35.,
                });
            }
        } else {
            if let Some(strength) = wind {
                entity.insert(super::foliage::WindSway::new(pose, strength));
            }
            entity.insert(WorldAssetRoot(assets.load(
                GltfAssetLabel::Scene(scene).from_asset(crate::map_art::path(asset)),
            )));
        }
        if matches!(
            model.name,
            Model::DistantFir
                | Model::Fir
                | Model::Fern02
                | Model::Grass
                | Model::Shrub04
                | Model::City
        ) {
            entity.insert(CastsNoShadow);
        }
        if model.concealment {
            entity.insert(Concealment::Plants);
        }
    }
    // Model group indices remain stable when only the decoration batches change.
    commands
        .spawn((
            DetailLayer(cells.clone()),
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|layer| {
            spawn_details(layer, meshes, materials, images, assets, map, cells, None);
        });
    super::rustle::spawn_petals(commands, &cube, materials, &visuals.petals);
    if let Some(terrain) = &visuals.terrain {
        super::rustle::spawn_fallen_petals(commands, meshes, materials, &visuals.petals, |x, z| {
            let (y, normal) = terrain.sample(x, z)?;
            Some((y, normal, terrain_wear(terrain, x, z)))
        });
    }
    for flag in &visuals.flags {
        super::flag::spawn(commands, meshes, materials, assets, flag);
    }
    for fountain in &visuals.fountains {
        super::fountain::spawn(commands, meshes, materials, fountain);
        super::plume::spawn(
            commands,
            meshes,
            materials,
            Vec3::from_array(fountain.surface),
            &fountain.plumes,
        );
    }
    for (i, gate) in visuals.security_gates.iter().enumerate() {
        super::security_gate::spawn(commands, meshes, materials, i, gate);
    }
    for mural in &visuals.murals {
        super::mural::spawn(commands, meshes, materials, assets, mural);
    }
    for sign in &visuals.signs {
        super::sign::spawn(commands, meshes, materials, assets, sign);
    }
    for light in &visuals.lights {
        let [r, g, b] = light.color;
        commands.spawn((
            super::lamps::MapLamp { range: light.range },
            PointLight {
                color: Color::srgb(r, g, b),
                intensity: light.intensity,
                range: light.range,
                radius: light.radius,
                ..default()
            },
            Transform::from_translation(Vec3::from_array(light.pos)),
        ));
    }
}

#[derive(Component)]
pub(super) struct DetailLayer(Option<super::wall_visibility::Cells>);

type RefreshParts<'a> = (
    &'a [usize],
    &'a std::collections::HashMap<usize, Handle<Mesh>>,
);

#[allow(clippy::too_many_arguments)]
fn spawn_details(
    commands: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    assets: &AssetServer,
    map: &Range,
    mut cells: Option<super::wall_visibility::Cells>,
    refresh: Option<RefreshParts>,
) {
    let visuals = &map.5;
    // Limit dense meshes even when a downloaded map declares extra sheets.
    let mut water_sheets = 0;
    let mut roofs = std::collections::HashMap::new();
    let mut frond = None;
    let mut ridge = None;
    let mut bamboo = None;
    let mut culms = super::bamboo::Culms::default();
    let mut bloom = None;
    let mut trail = None;
    let mut flowers = None;
    let mut planters = [None, None];
    use crate::sim::maps::Shape;

    let cube = meshes.add(Cuboid::default());
    let cylinder = meshes.add(super::instances::tinted(Mesh::from(Cylinder::new(
        0.5, 1.0,
    ))));
    let smooth = meshes.add(Sphere::new(0.5).mesh().uv(32, 20));
    let sphere = meshes.add(Sphere::new(0.5).mesh().uv(14, 10));
    let mut cone = None;
    let mut wedge = None;
    let mut rounded = None;
    let mut staved = None;
    let far_cylinder = meshes.add(super::instances::tinted(
        Cylinder::new(0.5, 1.).mesh().resolution(10).build(),
    ));
    let far_sphere = meshes.add(Sphere::new(0.5).mesh().uv(8, 6));
    let mut tiled = std::collections::HashMap::new();
    let mut instances = super::instances::Instances::default();
    let mut projected = None;
    // Textured cylinders (bamboo culms, #767) repeat their texture along the
    // length, at both levels of detail, so distant stalks keep their nodes.
    let mut tiled_cylinders = std::collections::HashMap::new();
    let mut palette = Vec::new();
    use crate::sim::maps::Texture;
    let mut hall_done = false;
    if visuals.name == "embassy" {
        // The distillery's hall, whose copper and steel mirror its roof lights.
        commands.spawn(super::indirect::room_probe(
            vec3(-32.6, 0., -47.6),
            vec3(-23.4, 8.6, -27.4),
        ));
    }
    let mut groups = super::facade_batches::Batches::default();
    let mut varied = super::variation::Palette::default();
    let mut receivers = std::collections::HashMap::new();
    for decal in &visuals.decals {
        if let crate::sim::maps::DecalTarget::Decoration(index) = decal.target {
            receivers.insert(
                index,
                refresh.and_then(|(_, kept)| kept.get(&index).cloned()),
            );
        }
    }
    for (index, prop) in visuals.decorations.iter().enumerate() {
        if refresh.is_some_and(|(dirty, _)| dirty.binary_search(&index).is_err())
            || visuals.design.removed.decorations.contains(&index)
        {
            continue;
        }
        let address = MeshAddress::detail(index, 0);
        let edit = visuals
            .design
            .mesh_edits
            .iter()
            .find(|e| e.target == address.0);
        let receiver = receivers.get_mut(&index);
        let rule = prop.material.texture.as_ref().and_then(|texture| {
            visuals
                .texture_variations
                .iter()
                .find(|r| r.texture == *texture)
        });
        // Swaying growth needs an entity of its own (#758).
        if edit.is_none()
            && rule.is_none()
            && receiver.is_none()
            && cells.is_some()
            && prop.sway.is_none()
            && groups.collect(prop)
        {
            continue;
        }
        let m = &prop.material;
        let geranium = visuals.name == "waldau"
            && m.texture == Some(Texture::Geranium)
            && prop.shape == Shape::Box
            && prop.sway.is_none();
        let lake = visuals.name == "waldau" && m.texture == Some(Texture::Pool);
        let pantile = m.texture == Some(Texture::RoofTile) && visuals.name == "waldau";
        let cedar = visuals.name == "temple"
            && prop.shape == Shape::Cylinder
            && m.texture == Some(Texture::Wood);
        // Match only the original floor finish. A designer's recolour,
        // custom UV scale or uploaded replacement must take precedence.
        let hall = !hall_done
            && prop.shape == Shape::Box
            && visuals.name == "embassy"
            && m.texture == Some(Texture::Marble)
            && prop.size[1] < 0.015
            && prop.size[0] > 10.
            && prop.size[2] > 10.
            && m.color == 0xf5dfc3
            && prop.texture_repeats == Some([6.4, 0.01, 5.4])
            && m.roughness == 0.235
            && m.metallic == 0.
            && m.emissive.is_none()
            && crate::map_art::path("marble_tiles.jpg") == "marble_tiles.jpg"
            && prop.rot == [0., 0., 0., 1.]
            && m.opacity.is_none()
            && prop.sway.is_none();
        let material = if hall {
            hall_done = true;
            commands.spawn(super::embassy_light::probe(
                map,
                Vec3::from_array(prop.pos),
                Vec3::from_array(prop.size),
                images,
            ));
            materials.add(super::embassy_light::stone(images))
        } else if let Some((_, handle)) = palette.iter().find(|(key, _)| *key == (m, geranium)) {
            Handle::clone(handle)
        } else {
            // The temple brook keeps only the ripple normals: its albedo
            // speckle read as grey gravel noise on the surface.
            let brook = visuals.name == "temple" && m.texture == Some(Texture::Pool);
            let texture = if cedar {
                Some("cedar-post.png")
            } else if brook || lake || geranium {
                None
            } else if pantile {
                Some("pantile.png")
            } else {
                m.texture.as_ref().map(texture_asset_path)
            };
            let handle = materials.add(StandardMaterial {
                base_color: color(m.color).with_alpha(m.opacity.unwrap_or(1.)),
                double_sided: geranium,
                cull_mode: (!geranium).then_some(bevy::render::render_resource::Face::Back),
                alpha_mode: if !geranium
                    && matches!(
                        m.texture,
                        Some(
                            Texture::BambooLeaf
                                | Texture::CherrySpray
                                | Texture::CherryTrail
                                | Texture::Geranium
                                | Texture::ReedBed
                                | Texture::PalmFrond
                        )
                    ) {
                    // Cut-out leaf cards: the foliage pass tunes the cutoff,
                    // draws both faces and keeps coverage in the mips.
                    AlphaMode::Mask(0.5)
                } else if m.opacity.is_some_and(|a| a < 1.) {
                    AlphaMode::Blend
                } else {
                    AlphaMode::Opaque
                },
                stochastic_tiling: m.opacity.is_none() && texture.is_some_and(anti_tile),
                base_color_texture: texture.map(|path| load_repeating_texture(assets, path)),
                normal_map_texture: if pantile {
                    Some(load_tiled_image(assets, "pantile-normal.png", false))
                } else if m.texture == Some(Texture::LogEnds) {
                    Some(load_tiled_image(assets, "log-ends-normal.png", false))
                } else if m.texture == Some(Texture::Rubble) {
                    Some(load_tiled_image(assets, "rubble-normal.png", false))
                } else {
                    (m.texture == Some(Texture::Pool) && !lake)
                        .then(|| load_tiled_image(assets, "pool-normal.png", false))
                },
                uv_transform: match m.texture {
                    Some(Texture::Hills) => painting_uv(0.),
                    Some(Texture::Canal) => painting_uv(1.),
                    Some(Texture::Alps) => painting_uv(2.),
                    _ => default(),
                },
                // The brook's shader draws its own reflections; the sun's
                // specular lobe on its ripples read as grey static.
                reflectance: if brook {
                    0.0
                } else if visuals.name == "oasis" && m.texture == Some(Texture::Pool) {
                    0.28
                } else if matches!(m.texture, Some(Texture::Soil | Texture::Sand)) {
                    MATTE_REFLECTANCE
                } else {
                    0.5
                },
                perceptual_roughness: m.roughness,
                metallic: m.metallic,
                emissive: m
                    .emissive
                    .map_or(LinearRgba::BLACK, |[r, g, b]| LinearRgba::rgb(r, g, b)),
                ..default()
            });
            palette.push(((m, geranium), handle.clone()));
            handle
        };
        let relief_texture = m
            .texture
            .as_ref()
            .map(texture_asset_path)
            .filter(|&t| super::parallax::has_relief(t) && !hall && !pantile && !cedar);
        if let Some(texture) = relief_texture {
            super::parallax::register(
                commands.commands_mut(),
                material.id(),
                texture,
                // The temple's dressed stone carries its own shape; the
                // concrete scan's full pitting read as orange peel on it.
                if visuals.name == "temple" && m.texture == Some(Texture::Concrete) {
                    prop_texture_period(prop) * 6.
                } else {
                    prop_texture_period(prop)
                },
            );
        }
        if geranium {
            let (near, far) = flowers.get_or_insert_with(|| {
                (
                    meshes.add(super::geranium::mesh(true)),
                    meshes.add(super::geranium::mesh(false)),
                )
            });
            let pose = super::geranium::pose(prop);
            let mut entity =
                commands.spawn((address, super::surface_pick::DetailIndex(index), pose));
            if let Some(edit) = edit {
                let mesh = mesh_edit::geometry(meshes, near, edit, false);
                let material = mesh_edit::finish(materials, images, assets, &material, edit, true);
                entity.insert((Mesh3d(mesh), MeshMaterial3d(material)));
            } else {
                entity.insert((
                    Mesh3d(near.clone()),
                    MeshMaterial3d(material),
                    MeshDetail {
                        near: near.clone(),
                        far: far.clone(),
                        switch_distance: 32. * pose.scale.y,
                    },
                ));
            }
            if let Some(cells) = &mut cells {
                cells.add(&mut entity, pose.translation, pose.scale.length());
            }
            continue;
        }
        if edit.is_none()
            && rule.is_none()
            && receiver.is_none()
            && cells.is_some()
            && prop.sway.is_none()
            && groups.surface(prop, &material)
        {
            continue;
        }
        // Transparent and cut-out surfaces may sample UVs in depth-only passes.
        // Leave those and bespoke geometry on their original material path.
        let rule = rule.filter(|_| {
            !hall
                && prop.shape != Shape::Culm
                && m.texture != Some(Texture::Pool)
                && matches!(
                    materials.get(&material).unwrap().alpha_mode,
                    AlphaMode::Opaque
                )
        });
        // Bake UV repeats into shared meshes for the custom fragment pipeline.
        let opaque = rule.is_none()
            && m.texture.is_some()
            && m.texture != Some(Texture::Pool)
            && matches!(
                materials.get(&material).unwrap().alpha_mode,
                AlphaMode::Opaque
            );
        let size = Vec3::from_array(prop.size).abs();
        let mut placement = None;
        let mut distant = None;
        let mut foliage = None;
        let mut reflection = false;
        let dune = visuals.name == "oasis"
            && m.texture == Some(Texture::Sand)
            && prop.size[0] > 30.
            && prop.size[2] > 20.;
        let mesh = match prop.shape {
            Shape::Box if hall => {
                let size = Vec3::from_array(prop.size);
                meshes.add(super::embassy_light::floor(
                    size,
                    size / 4.8,
                    Vec3::from_array(prop.pos),
                    map,
                    false,
                ))
            }
            Shape::Box if m.texture == Some(Texture::BambooLeaf) => bamboo
                .get_or_insert_with(|| meshes.add(bamboo_spray()))
                .clone(),
            Shape::Box if m.texture == Some(Texture::PalmFrond) => frond
                .get_or_insert_with(|| meshes.add(palm_frond()))
                .clone(),
            Shape::Box if m.texture == Some(Texture::CherrySpray) => bloom
                .get_or_insert_with(|| meshes.add(plant_cluster(false)))
                .clone(),
            Shape::Box if matches!(m.texture, Some(Texture::CherryTrail | Texture::ReedBed)) => {
                trail
                    .get_or_insert_with(|| meshes.add(plant_cluster(true)))
                    .clone()
            }
            Shape::Box if m.texture == Some(Texture::Geranium) => {
                let side = prop.size[2] > prop.size[0];
                planters[usize::from(side)]
                    .get_or_insert_with(|| {
                        let pane = Mesh::from(Rectangle::new(1., 1.));
                        meshes.add(if side {
                            pane.transformed_by(Transform::from_rotation(Quat::from_rotation_y(
                                std::f32::consts::FRAC_PI_2,
                            )))
                        } else {
                            pane
                        })
                    })
                    .clone()
            }
            Shape::Box if pantile => {
                let r = prop.texture_repeats.unwrap_or([1.; 3]);
                let rot = Quat::from_array(prop.rot);
                // Across a hip, courses still run perpendicular to drainage.
                let (x, z) = ((rot * Vec3::X).y, (rot * Vec3::Z).y);
                let across = x.abs() > z.abs();
                let uphill = if across { x } else { z } > 0.;
                let r = if opaque {
                    placement = Some(Vec3::from_array(r).extend(if across { 1. } else { 0. }));
                    [1.; 3]
                } else {
                    r
                };
                roofs
                    .entry((r.map(f32::to_bits), across, uphill))
                    .or_insert_with(|| {
                        let mut tile = tiled_box(Vec3::from_array(r));
                        if let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) =
                            tile.attribute_mut(Mesh::ATTRIBUTE_UV_0)
                        {
                            for point in uv {
                                if across {
                                    point.swap(0, 1);
                                }
                                if uphill {
                                    point[1] = -point[1];
                                }
                            }
                        }
                        tile.generate_tangents().expect("projected roof has UVs");
                        meshes.add(super::instances::tinted(tile))
                    })
                    .clone()
            }
            Shape::Box if m.texture == Some(Texture::Pool) => {
                // The normal map scrolls with the existing caustics.
                let mut water = match &visuals.terrain {
                    Some(t)
                        if matches!(visuals.name.as_str(), "oasis" | "temple")
                            && prop.size[1] < 0.05
                            && water_sheets < 2 =>
                    {
                        water_sheets += 1;
                        reflection = water_sheets == 1;
                        pool_surface(prop, t)
                    }
                    _ => tiled_box(Vec3::from_array(prop.texture_repeats.unwrap_or([1.; 3]))),
                };
                water.generate_tangents().expect("projected box has UVs");
                meshes.add(water)
            }
            Shape::Box
                if visuals.name == "temple"
                    && matches!(
                        m.texture,
                        Some(Texture::Concrete | Texture::Granite | Texture::Limewash)
                    ) =>
            {
                let plaster = m.texture == Some(Texture::Limewash);
                let r = prop.texture_repeats.unwrap_or([1.; 3]);
                let size = Vec3::from_array(prop.size).abs();
                tiled
                    .entry([
                        r[0].to_bits(),
                        r[1].to_bits() ^ size.x.to_bits().rotate_left(7),
                        r[2].to_bits()
                            ^ size.y.to_bits().rotate_left(13)
                            ^ size.z.to_bits().rotate_left(19),
                    ])
                    .or_insert_with(|| {
                        meshes.add(dressed_stone(size, Vec3::from_array(r), plaster))
                    })
                    .clone()
            }
            Shape::Box => prop.texture_repeats.map_or_else(
                || cube.clone(),
                |r| {
                    if opaque {
                        placement = Some(Vec3::from_array(r).extend(0.));
                        return projected
                            .get_or_insert_with(|| {
                                meshes.add(super::instances::tinted(tiled_box(Vec3::ONE)))
                            })
                            .clone();
                    }
                    tiled
                        .entry(r.map(f32::to_bits))
                        .or_insert_with(|| meshes.add(tiled_box(Vec3::from_array(r))))
                        .clone()
                },
            ),
            Shape::Cone => cone
                .get_or_insert_with(|| meshes.add(Cone::new(0.5, 1.0)))
                .clone(),
            Shape::Wedge => wedge
                .get_or_insert_with(|| {
                    meshes.add(
                        Extrusion::new(
                            Triangle2d::new(vec2(-0.5, -0.5), vec2(0.5, -0.5), vec2(-0.5, 0.5)),
                            1.0,
                        )
                        .mesh()
                        .build(),
                    )
                })
                .clone(),
            Shape::Half { source, face } => meshes.add(half_mesh(source, face)),
            // A planked rounded cylinder is a cask: its boards run along
            // the axis as staves instead of round it as hoops.
            Shape::RoundedCylinder if m.texture == Some(Texture::Planks) => staved
                .get_or_insert_with(|| {
                    let mut cask = rounded_cylinder();
                    if let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) =
                        cask.attribute_mut(Mesh::ATTRIBUTE_UV_0)
                    {
                        for point in uv.iter_mut() {
                            *point = [point[1], point[0] * 1.4];
                        }
                    }
                    meshes.add(cask)
                })
                .clone(),
            Shape::RoundedCylinder => rounded
                .get_or_insert_with(|| meshes.add(rounded_cylinder()))
                .clone(),
            Shape::Cylinder => {
                let repeats = if let Some(r) = prop.texture_repeats
                    && opaque
                {
                    placement = Some(Vec3::from_array(r).extend(2.));
                    None
                } else {
                    prop.texture_repeats
                };
                let (near, far) = cylinder_levels(
                    repeats,
                    (&cylinder, &far_cylinder),
                    &mut tiled_cylinders,
                    meshes,
                );
                distant = Some((far, size.x.max(size.z) * 100.));
                near
            }
            Shape::Sphere if dune => ridge
                .get_or_insert_with(|| meshes.add(dune_crest()))
                .clone(),
            Shape::Sphere if Vec3::from_array(prop.size).max_element() >= SMOOTH_SPHERE => {
                distant = Some((far_sphere.clone(), size.max_element() * 100.));
                smooth.clone()
            }
            Shape::Sphere => {
                // Florets and berries hold their mesh longer: at 100 widths a
                // flower head is still close enough to show the coarse facets.
                distant = Some((
                    far_sphere.clone(),
                    size.max_element() * SMALL_SPHERE_DETAIL_WIDTHS,
                ));
                sphere.clone()
            }
            Shape::Culm => {
                let plant = super::bamboo::Culm::new(prop);
                let (near, far, leaves) = culms.meshes(plant.variant, meshes, &mut instances);
                placement = Some(plant.placement());
                distant = Some((far, size.x * 100.));
                foliage = Some((plant, leaves));
                near
            }
        };
        let foliage = foliage.map(|(plant, leaves)| {
            let bounds = mesh_edit::plant_bounds(
                plant.stalk_bounds(),
                plant.placement().y,
                meshes,
                &mesh,
                edit,
            );
            (plant, leaves, bounds)
        });
        let (mesh, material) = if let Some(edit) = edit {
            distant = None;
            (
                mesh_edit::geometry(meshes, &mesh, edit, false),
                mesh_edit::finish(
                    materials,
                    images,
                    assets,
                    &material,
                    edit,
                    placement.is_none(),
                ),
            )
        } else {
            (mesh, material)
        };
        if let Some(slot) = receiver {
            *slot = Some(mesh.clone());
            // The projected triangles must match the receiver at every distance.
            distant = None;
        }
        // Shared shapes gain tangents once, the first time a relief
        // texture lands on them.
        if relief_texture.is_some()
            && meshes
                .get(&mesh)
                .is_some_and(|shape| !shape.contains_attribute(Mesh::ATTRIBUTE_TANGENT))
            && let Some(mut shape) = meshes.get_mut(&mesh)
        {
            let _ = shape.generate_tangents();
        }
        let detail = distant.map(|(far, switch_distance)| MeshDetail {
            near: mesh.clone(),
            far,
            switch_distance,
        });
        let mut entity = commands.spawn((
            super::surface_pick::DetailIndex(index),
            address,
            Mesh3d(mesh),
            Transform::from_translation(Vec3::from_array(prop.pos))
                .with_rotation(Quat::from_array(prop.rot))
                .with_scale(Vec3::from_array(prop.mesh_scale())),
        ));
        if let Some(rule) = rule {
            varied.add(entity.id(), material, rule);
        } else if let Some(value) = placement {
            let tinted = edit
                .and_then(|e| e.color)
                .map(|color| crate::sim::maps::DecorationMaterial { color, ..m.clone() });
            instances.add(
                &mut entity,
                material,
                value,
                Some(tinted.as_ref().unwrap_or(m)),
            );
        } else {
            entity.insert(MeshMaterial3d(material));
        }
        if let Some((plant, leaves, bounds)) = foliage {
            use bevy::camera::visibility::NoAutoAabb;
            entity.insert((bounds, NoAutoAabb));
            // The leaves ride on the culm, so they sway with it.
            let leaf = culms.leaf(materials);
            let address = MeshAddress::detail(index, 1);
            let edit = visuals
                .design
                .mesh_edits
                .iter()
                .find(|e| e.target == address.0);
            let bounds = mesh_edit::plant_bounds(
                plant.leaf_bounds(),
                plant.placement().w,
                meshes,
                &leaves,
                edit,
            );
            let (leaves, leaf) = if let Some(edit) = edit {
                (
                    mesh_edit::geometry(meshes, &leaves, edit, true),
                    mesh_edit::finish(materials, images, assets, &leaf, edit, false),
                )
            } else {
                (leaves, leaf)
            };
            entity.with_children(|children| {
                let mut spray = children.spawn((address, Mesh3d(leaves), bounds, NoAutoAabb));
                instances.add(&mut spray, leaf, plant.placement().with_z(0.), None);
            });
        }
        if let Some(cells) = &mut cells {
            cells.add(&mut entity, Vec3::from_array(prop.pos), size.length() * 0.5);
        }
        if let Some(detail) = detail {
            entity.insert(detail);
        }
        if reflection || lake {
            entity.insert(super::lagoon::Lagoon::new(
                &visuals.lights,
                Vec3::from_array(prop.pos),
                &visuals.name,
            ));
        } else if m.texture == Some(Texture::Pool) {
            entity.insert(Flowing(0.06));
        }
        if let Some(sway) = prop.sway {
            entity.insert(super::rustle::Rustle::new(prop, sway));
        }
    }
    super::decals::spawn(commands, meshes, materials, images, map, assets, &receivers);
    varied.finish(commands.commands_mut(), materials);
    instances.finish(commands.commands_mut(), materials);
    if let Some(cells) = &mut cells {
        groups.spawn(
            commands,
            meshes,
            materials,
            cells,
            visuals.name == "embassy",
        );
    }
    if let Some(mut cells) = cells {
        cells.index_rooms();
        commands.spawn(cells);
    }
}
/// The terrain's foot wear (0 to 1) at the sample nearest world `(x, z)`.
fn terrain_wear(terrain: &crate::sim::maps::TerrainMesh, x: f32, z: f32) -> f32 {
    if terrain.wear.len() != terrain.cols * terrain.rows {
        return 0.;
    }
    let c = ((x - terrain.origin[0]) / terrain.cell_size).round();
    let r = ((z - terrain.origin[1]) / terrain.cell_size).round();
    let c = (c.max(0.) as usize).min(terrain.cols - 1);
    let r = (r.max(0.) as usize).min(terrain.rows - 1);
    f32::from(terrain.wear[r * terrain.cols + c]) / 255.
}

// Random translations would break mortar courses, planks and authored UVs.
fn anti_tile(path: &str) -> bool {
    matches!(
        path,
        "fc-ground.jpg"
            | "fc-track.jpg"
            | "gravel.png"
            | "asphalt_02.jpg"
            | "sand.jpg"
            | "clay_plaster.jpg"
            | "embassy-lime.jpg"
            | "embassy-lawn.jpg"
            | "embassy-stucco.png"
    ) && std::env::var("FC_ANTI_TILING").as_deref() != Ok("0")
}

pub(super) fn load_repeating_texture(assets: &AssetServer, path: &'static str) -> Handle<Image> {
    load_tiled_image(assets, path, true)
}

fn load_tiled_image(assets: &AssetServer, path: &'static str, srgb: bool) -> Handle<Image> {
    use bevy::image::{
        ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor,
    };
    assets
        .load_builder()
        .with_settings(move |settings: &mut ImageLoaderSettings| {
            settings.is_srgb = srgb;
            settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                anisotropy_clamp: TEXTURE_ANISOTROPY,
                ..ImageSamplerDescriptor::linear()
            });
        })
        .load(crate::map_art::path(path))
}

/// World-space metres covered by one repeat of an Embassy solid's texture.
/// World metres per texture repeat on a decoration: its size over its
/// repeats, on the axis with the longest repeat, so relief errs shallow.
fn prop_texture_period(prop: &crate::sim::maps::Decoration) -> f32 {
    let repeats = prop.texture_repeats.unwrap_or([1.; 3]);
    (0..3)
        .filter(|&i| repeats[i] > 0.05)
        .map(|i| prop.size[i].abs() / repeats[i])
        .fold(0., f32::max)
}

fn embassy_texture_period(color: u32, name: &str) -> f32 {
    match color {
        0x8f4a35 | 0x5e3523 | 0x986451 | 0x958c76 => 1.8,
        // large_red_bricks.jpg has 12 courses, so about 8 cm per course: the
        // height of a real brick plus its mortar joint.
        0xb06a4e => 1.,
        // old_sandstone_02.jpg has five courses of blocks about 1 m long.
        crate::map_art::PALE_STONE => 2.,
        // The terrace parapets are seen from arm's length: smaller blocks.
        0xa99a7b => 1.6,
        0x999890 => 2.4,
        0x909090 => 3.2,
        0x74734b => 5.,
        0x2b2d2a => 6.,
        0xbfa987 => 3.,
        // embassy-stucco.png: trowel sweeps about half a metre across.
        0xd6b997 | 0xc39f7c => 3.,
        JOES_BRICK | FIRE_BRICK => own_brick(color).unwrap().1,
        // The terrace fronts tint large_red_bricks.jpg too; at its generic
        // period the courses come out twice the height of the brick beside.
        _ if name == "facade" => 1.,
        // Turf on the railway bank.
        _ if name == "bank" => super::embassy_light::TURF,
        _ => fallback_surface(name).1,
    }
}

/// Linear diffuse reflectance for indirect rays and local reflection probes.
pub(super) fn surface_albedo(map: &Range, s: &Solid) -> Vec3 {
    if striped_lawn(map, s) {
        // The rendered turf replaces the map tint. Average embassy-lawn.jpg
        // after decoding sRGB so the bright green map marker cannot light walls.
        vec3(0.1013, 0.1746, 0.0334)
    } else {
        color(s.color).to_linear().to_vec3()
    }
}

/// The Embassy's mown lawns; its playground keeps the plain grass.
fn striped_lawn(map: &Range, s: &Solid) -> bool {
    map.3 == Level::Embassy
        && s.name == "lawn"
        && super::embassy_light::striped(s.pose.translation.z)
}

/// Lift dark fallback tints gently toward neutral white so tiled PBR textures
/// keep surface detail readable instead of crushing into flat dark slabs.
pub(super) fn soft_surface_tint(rgb: u32) -> Color {
    let c = color(rgb).to_srgba();
    Color::srgb(
        0.55 + 0.45 * c.red,
        0.55 + 0.45 * c.green,
        0.55 + 0.45 * c.blue,
    )
}

use crate::map_art::fallback_surface;

/// Merge many static solids of the same semantic surface into a single world-space
/// mesh with world-scale tiling UVs and per-solid vertex-color tinting.
fn build_batched_surface_mesh(solids: &[&crate::sim::Solid], period: f32, map: &Range) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    // Unit cube faces: (normal, 4 corners in CCW order, u-axis, v-axis)
    const FACES: [(Vec3, [Vec3; 4], Vec3, Vec3); 6] = [
        (
            Vec3::Y,
            [
                vec3(-0.5, 0.5, -0.5),
                vec3(-0.5, 0.5, 0.5),
                vec3(0.5, 0.5, 0.5),
                vec3(0.5, 0.5, -0.5),
            ],
            Vec3::X,
            Vec3::Z,
        ),
        (
            Vec3::NEG_Y,
            [
                vec3(-0.5, -0.5, 0.5),
                vec3(-0.5, -0.5, -0.5),
                vec3(0.5, -0.5, -0.5),
                vec3(0.5, -0.5, 0.5),
            ],
            Vec3::X,
            Vec3::Z,
        ),
        (
            Vec3::Z,
            [
                vec3(-0.5, -0.5, 0.5),
                vec3(0.5, -0.5, 0.5),
                vec3(0.5, 0.5, 0.5),
                vec3(-0.5, 0.5, 0.5),
            ],
            Vec3::X,
            Vec3::Y,
        ),
        (
            Vec3::NEG_Z,
            [
                vec3(0.5, -0.5, -0.5),
                vec3(-0.5, -0.5, -0.5),
                vec3(-0.5, 0.5, -0.5),
                vec3(0.5, 0.5, -0.5),
            ],
            Vec3::X,
            Vec3::Y,
        ),
        (
            Vec3::X,
            [
                vec3(0.5, -0.5, 0.5),
                vec3(0.5, -0.5, -0.5),
                vec3(0.5, 0.5, -0.5),
                vec3(0.5, 0.5, 0.5),
            ],
            Vec3::Z,
            Vec3::Y,
        ),
        (
            Vec3::NEG_X,
            [
                vec3(-0.5, -0.5, -0.5),
                vec3(-0.5, -0.5, 0.5),
                vec3(-0.5, 0.5, 0.5),
                vec3(-0.5, 0.5, -0.5),
            ],
            Vec3::Z,
            Vec3::Y,
        ),
    ];

    let vcap = solids.len() * 24;
    let icap = solids.len() * 36;
    let mut positions = Vec::with_capacity(vcap);
    let mut normals = Vec::with_capacity(vcap);
    let mut uvs = Vec::with_capacity(vcap);
    let mut colors = Vec::with_capacity(vcap);
    let mut indices = Vec::with_capacity(icap);

    // Bound the extra vertices and footprint passes even on custom maps.
    let mut streets = 10;
    for s in solids {
        let tint = soft_surface_tint(s.color).to_linear();
        let inv_period = 1. / period.max(0.25);
        // Subtle deterministic per-solid tonal variation so adjacent blocks read as distinct masonry.
        let hash = (s.pose.translation.x * 0.37
            + s.pose.translation.z * 0.61
            + s.pose.translation.y * 0.23)
            .sin();
        let block_var = 1.0 + 0.06 * hash;
        for (local_n, corners, u_axis, v_axis) in FACES {
            let base = positions.len() as u32;
            let world_n = (s.pose.rotation * local_n).normalize_or(local_n);
            let face_shade = if world_n.y > 0.7 {
                1.04
            } else if world_n.y < -0.7 {
                0.72
            } else {
                0.96
            };
            // The broad cobbled terraces are each a single face. Sample the
            // building footprints at metre intervals, keeping the whole
            // street in its existing material batch and its exact bounds.
            if local_n == Vec3::Y
                && s.name == "cobble"
                && map.5.name == "waldau"
                && streets > 0
                && s.pose.rotation == Quat::IDENTITY
                && s.size.xz().min_element() >= 5.
                && s.size.xz().max_element() <= 180.
                && s.size.xz().fract() == Vec2::ZERO
            {
                streets -= 1;
                let origin = s.pose.translation + corners[0] * s.size;
                let cols = s.size.x as usize + 1;
                let rows = s.size.z as usize + 1;
                let street = crate::sim::maps::TerrainMesh {
                    origin: origin.xz().to_array(),
                    cell_size: 1.,
                    rows,
                    cols,
                    heights: vec![origin.y; cols * rows],
                    texture: crate::sim::maps::Texture::Cobblestone,
                    color: s.color,
                    uv_scale: period,
                    wear: Vec::new(),
                };
                for (idx, contact) in ground_contacts(&street, map).into_iter().enumerate() {
                    let c = idx % cols;
                    let r = idx / cols;
                    let point = origin + vec3(c as f32, 0., r as f32);
                    let patina = (point.x * 0.49 + (point.z * 0.73).sin()).cos()
                        * (point.z * 0.83 + point.x * 0.21).sin();
                    // Broad patches tens of metres across where the setts
                    // were relaid from another quarry or worn by traffic:
                    // warmer and lighter, or cooler and darker.
                    let relaid = (point.x * 0.071 + 1.3).sin() * (point.z * 0.053).cos()
                        + 0.6 * ((point.x + point.z) * 0.031 + 0.4).sin();
                    let shade = contact * (0.86 + patina * 0.15 + relaid * 0.07);
                    let warm = 0.035 * relaid;
                    // Moss and silt in the joints along the walls' feet.
                    let moss = ((1. - contact) / 0.3).clamp(0., 1.);
                    positions.push(point.to_array());
                    normals.push(Vec3::Y.to_array());
                    uvs.push((point.xz() * inv_period).to_array());
                    colors.push([
                        shade * tint.red * (1. + warm) * (1. - 0.1 * moss),
                        shade * tint.green * (1. + 0.04 * moss),
                        shade * tint.blue * (1. - warm) * (1. - 0.14 * moss),
                        1.,
                    ]);
                    if c + 1 < cols && r + 1 < rows {
                        let a = base + idx as u32;
                        let b = a + cols as u32;
                        indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
                    }
                }
                continue;
            }
            for c in corners {
                let scaled = c * s.size;
                let world_p = s.pose.translation + s.pose.rotation * scaled;
                // Ground-contact AO darkening on the lower edge of vertical walls.
                let contact_ao = if world_n.y.abs() < 0.5 && c.y < 0.0 {
                    0.78
                } else {
                    1.0
                };
                let weather = wall_weathering(world_p);
                let shade = face_shade * contact_ao * block_var;
                positions.push(world_p.to_array());
                normals.push(world_n.to_array());
                uvs.push([
                    (scaled.dot(u_axis) + s.pose.translation.dot(u_axis)) * inv_period,
                    (scaled.dot(v_axis) + s.pose.translation.dot(v_axis)) * inv_period,
                ]);
                colors.push([
                    (tint.red * weather[0] * shade).clamp(0., 1.2),
                    (tint.green * weather[1] * shade).clamp(0., 1.2),
                    (tint.blue * weather[2] * shade).clamp(0., 1.2),
                    1.0,
                ]);
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh.generate_tangents()
        .expect("batched faces have positions, normals and UVs");
    mesh
}

/// A scalloped windward face and shorter slip face for the distant sand
/// banks. Only the decorative horizon uses this shared unit mesh.
fn dune_crest() -> Mesh {
    use crate::sim::maps::{TerrainMesh, Texture};
    const SIDE: usize = 41;
    let mut heights = Vec::with_capacity(SIDE * SIDE);
    let mut tint = Vec::with_capacity(SIDE * SIDE);
    for r in 0..SIDE {
        for c in 0..SIDE {
            let x = c as f32 / 40. - 0.5;
            let z = r as f32 / 40. - 0.5;
            let crest = 0.075 * (x * 9.).sin() + 0.026 * (x * 18.).cos();
            let flank = z - crest;
            let slope = if flank > 0. { 1.65 } else { 1.05 };
            let top = 0.465 + 0.035 * (x * 13.).sin() - 2.85 * x * x;
            heights.push(top - slope * flank.abs() - 0.54 * z * z);
            let shine = 0.58 + 1.42 * (-flank.abs() * 17.).exp();
            tint.push([shine * 0.88, shine * 1.14, shine * 1.52, 1.]);
        }
    }
    let mut mesh = build_terrain_mesh(&TerrainMesh {
        origin: [-0.5, -0.5],
        cell_size: 0.025,
        cols: SIDE,
        rows: SIDE,
        heights,
        texture: Texture::Sand,
        color: 0xffffff,
        uv_scale: 0.09,
        wear: Vec::new(),
    });
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, tint);
    mesh
}

/// Build a smooth, continuous heightfield terrain mesh with averaged vertex
/// normals and world-scale tiling UVs.
fn build_terrain_mesh(terrain: &crate::sim::maps::TerrainMesh) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    let cols = terrain.cols;
    let rows = terrain.rows;
    let n = cols * rows;
    let mut positions = Vec::with_capacity(n);
    let mut uvs = Vec::with_capacity(n);
    let mut normals = vec![Vec3::ZERO; n];

    for r in 0..rows {
        for c in 0..cols {
            let x = terrain.origin[0] + c as f32 * terrain.cell_size;
            let z = terrain.origin[1] + r as f32 * terrain.cell_size;
            let y = terrain.heights[r * cols + c];
            positions.push([x, y, z]);
            uvs.push([x / terrain.uv_scale, z / terrain.uv_scale]);
        }
    }

    let mut indices = Vec::with_capacity((cols - 1) * (rows - 1) * 6);
    for r in 0..(rows - 1) {
        for c in 0..(cols - 1) {
            let i00 = r * cols + c;
            let i10 = i00 + 1;
            let i01 = i00 + cols;
            let i11 = i01 + 1;
            for [a, b, d] in [[i00, i01, i10], [i10, i01, i11]] {
                indices.extend_from_slice(&[a as u32, b as u32, d as u32]);
                let pa = Vec3::from_array(positions[a]);
                let pb = Vec3::from_array(positions[b]);
                let pd = Vec3::from_array(positions[d]);
                let fn_vec = (pb - pa).cross(pd - pa);
                normals[a] += fn_vec;
                normals[b] += fn_vec;
                normals[d] += fn_vec;
            }
        }
    }

    let norm_arr: Vec<[f32; 3]> = normals
        .into_iter()
        .map(|v| v.normalize_or(Vec3::Y).to_array())
        .collect();

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, norm_arr);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

// Project each face in metres, keeping masonry courses horizontal on all walls.
type MeshLevels = (Handle<Mesh>, Handle<Mesh>);

// Clip a convex unit mesh through its centre. Duplicate the rim vertices
// for a flat cap, preserving the original normals and UVs on the curved side.
fn half_mesh(source: crate::sim::maps::Primitive, face: crate::sim::maps::FaceAxis) -> Mesh {
    use crate::sim::maps::{FaceAxis::*, Primitive};
    use bevy::mesh::{PrimitiveTopology, VertexAttributeValues};
    let mesh: Mesh = match source {
        Primitive::Sphere => Sphere::new(0.5).mesh().uv(24, 16),
        Primitive::Cylinder => Cylinder::new(0.5, 1.).into(),
        Primitive::RoundedCylinder => rounded_cylinder(),
    };
    let axis = match face {
        PositiveX => Vec3::X,
        NegativeX => Vec3::NEG_X,
        PositiveY => Vec3::Y,
        NegativeY => Vec3::NEG_Y,
        PositiveZ => Vec3::Z,
        NegativeZ => Vec3::NEG_Z,
    };
    let xyz = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap();
    let ns = mesh
        .attribute(Mesh::ATTRIBUTE_NORMAL)
        .unwrap()
        .as_float3()
        .unwrap();
    let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
        unreachable!()
    };
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uv = Vec::new();
    let mut emit = |p: Vec3, n: Vec3, t: Vec2| {
        positions.push(p.to_array());
        normals.push(n.to_array());
        uv.push(t.to_array());
    };
    let tangent = axis.any_orthonormal_vector();
    let bitangent = axis.cross(tangent);
    let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
    for tri in indices.as_chunks::<3>().0 {
        let mut polygon = Vec::with_capacity(4);
        for k in 0..3 {
            let i = tri[k];
            let j = tri[(k + 1) % 3];
            let a = Vec3::from(xyz[i]);
            let b = Vec3::from(xyz[j]);
            let (da, db) = (a.dot(axis), b.dot(axis));
            let n = Vec3::from(ns[i]);
            let t = Vec2::from(uvs[i]);
            if da <= 1e-6 {
                polygon.push((if da.abs() < 1e-6 { a - axis * da } else { a }, n, t));
            }
            if da * db < 0. && da.abs() > 1e-6 && db.abs() > 1e-6 {
                let w = da / (da - db);
                polygon.push((
                    a.lerp(b, w),
                    n.lerp(ns[j].into(), w).normalize_or_zero(),
                    t.lerp(uvs[j].into(), w),
                ));
            }
        }
        if polygon.len() < 3 {
            continue;
        }
        for k in 2..polygon.len() {
            for (p, n, t) in [polygon[0], polygon[k - 1], polygon[k]] {
                emit(p, n, t);
            }
        }
        for k in 0..polygon.len() {
            let a = polygon[k].0;
            let b = polygon[(k + 1) % polygon.len()].0;
            if a.dot(axis).abs() < 1e-6 && b.dot(axis).abs() < 1e-6 && b.cross(a).dot(axis) > 1e-9 {
                for p in [Vec3::ZERO, b, a] {
                    emit(
                        p,
                        axis,
                        vec2(p.dot(tangent), p.dot(bitangent)) + Vec2::splat(0.5),
                    );
                }
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
}

#[test]
fn flat_cuts_keep_the_opposite_curve_and_close_the_face() {
    use crate::sim::maps::{FaceAxis::*, Primitive};
    for source in [
        Primitive::Sphere,
        Primitive::Cylinder,
        Primitive::RoundedCylinder,
    ] {
        for (face, axis) in [
            (PositiveX, Vec3::X),
            (NegativeY, Vec3::NEG_Y),
            (PositiveZ, Vec3::Z),
        ] {
            let mesh = half_mesh(source, face);
            let points = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            let depth = |p: &[f32; 3]| Vec3::from(*p).dot(axis);
            assert!(points.iter().all(|p| depth(p) <= 1e-5));
            assert!(points.iter().any(|p| depth(p) < -0.49));
            let mut area = 0.;
            for tri in points
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|tri| tri.iter().all(|p| depth(p).abs() < 1e-5))
            {
                let a = Vec3::from(tri[0]);
                let b = Vec3::from(tri[1]);
                let c = Vec3::from(tri[2]);
                area += (b - a).cross(c - a).dot(axis) * 0.5;
            }
            assert!((0.75..=1.01).contains(&area), "{source:?} {face:?} {area}");
        }
    }
}

/// Revolve a rounded shoulder inside the same unit bounds as a cylinder.
fn rounded_cylinder() -> Mesh {
    use bevy::mesh::{Indices, PrimitiveTopology};
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uv = Vec::new();
    let mut triangles = Vec::new();
    const N: u32 = 64;
    let mut profile = vec![(0., -0.5, 0., -1.)];
    for side in [-1.0_f32, 1.] {
        for step in 0..=5 {
            let t = if side < 0. { 5 - step } else { step };
            let (s, c) = (t as f32 * std::f32::consts::FRAC_PI_2 / 5.).sin_cos();
            profile.push((0.4 + 0.1 * c, side * (0.4 + 0.1 * s), c, side * s));
        }
    }
    profile.push((0., 0.5, 0., 1.));
    for (row, &(radius, y, nr, ny)) in profile.iter().enumerate() {
        for j in 0..=N {
            let u = j as f32 / N as f32;
            let (s, c) = (u * std::f32::consts::TAU).sin_cos();
            positions.push([radius * c, y, radius * s]);
            normals.push([nr * c, ny, nr * s]);
            uv.push([u, 1. - row as f32 / (profile.len() - 1) as f32]);
            if row > 0 && j < N {
                let b = row as u32 * (N + 1) + j;
                let a = b - N - 1;
                if row > 1 {
                    triangles.extend([a, b, a + 1]);
                }
                if row + 1 < profile.len() {
                    triangles.extend([a + 1, b, b + 1]);
                }
            }
        }
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.insert_indices(Indices::U32(triangles));
    mesh
}

/// The near and far cylinder meshes for a decoration, tiled when it repeats
/// a texture.
fn cylinder_levels(
    repeats: Option<[f32; 3]>,
    (near, far): (&Handle<Mesh>, &Handle<Mesh>),
    cache: &mut std::collections::HashMap<[u32; 3], MeshLevels>,
    meshes: &mut Assets<Mesh>,
) -> MeshLevels {
    let Some(r) = repeats else {
        return (near.clone(), far.clone());
    };
    cache
        .entry(r.map(f32::to_bits))
        .or_insert_with(|| {
            let r = Vec2::new(r[0], r[1]);
            (
                meshes.add(tiled_cylinder(Cylinder::new(0.5, 1.).mesh().build(), r)),
                meshes.add(tiled_cylinder(
                    Cylinder::new(0.5, 1.).mesh().resolution(10).build(),
                    r,
                )),
            )
        })
        .clone()
}

/// Scales a cylinder's UVs: `repeats.x` times round it and `repeats.y`
/// times along its height.
pub(super) fn tiled_cylinder(mut mesh: Mesh, repeats: Vec2) -> Mesh {
    if let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
    {
        for [u, v] in uv.iter_mut() {
            *u *= repeats.x;
            *v *= repeats.y;
        }
    }
    mesh
}

/// A dressed stone block of `size` metres for a unit-cube transform: worn,
/// rounded arrises, chipped edges and a slightly uneven face, with darker
/// grime in the arrises and on the lower edge. Faces are mapped like
/// [`tiled_box`] so the texture scale is unchanged.
///
/// A `plaster` wall instead keeps crisp arrises and a fine grid, so rain
/// stains can run down from its coping and damp can rise at its foot.
fn dressed_stone(size: Vec3, repeats: Vec3, plaster: bool) -> Mesh {
    use bevy::mesh::{Indices, PrimitiveTopology};
    let h = size * 0.5;
    let r = (if plaster { 0.015f32 } else { 0.022 }).min(h.min_element() * 0.45);
    let step = if plaster { 0.1 } else { 0.3 };
    let hash = |p: Vec3| {
        let q = (p * 37.).floor();
        let n = (q.x * 127.1 + q.y * 311.7 + q.z * 74.7).sin() * 43758.547;
        n - n.floor()
    };
    // Lines along one face axis: the rounding at each end, then about
    // every 0.3 m for the uneven face.
    let offset = Vec3::new(
        hash(size * 1.7),
        hash(size * 2.3 + 1.),
        hash(size * 3.1 + 2.),
    ) * 7.;
    // A block reads as coursed rubble of smaller stones: a false bed joint
    // splits a deep block into two rows, and false joints across the long
    // axis, staggered between the rows, split each row into stones about
    // 0.8 m long. Each stone sits a little proud or shy and pillows out.
    let long = if size.x >= size.z { 0 } else { 2 };
    const GROOVE: f32 = 0.035;
    let rough = !plaster && size.y >= 0.25;
    let bed: Option<f32> = (rough && size.y >= 0.42)
        .then(|| -h.y + size.y * (0.4 + 0.2 * hash(offset * 0.9 + Vec3::splat(4.1))));
    let row_cuts = |row: usize| -> Vec<f32> {
        if !rough {
            return Vec::new();
        }
        let n = (size[long] / 0.55).round().max(1.) as usize;
        let shift = if row == 1 { 0.5 } else { 0. };
        (0..=n)
            .filter_map(|k| {
                let f = (k as f32 + shift) / n as f32;
                let jitter =
                    (hash(offset + Vec3::new(k as f32 * 0.37, row as f32 * 0.91, 0.)) - 0.5) * 0.35
                        / n as f32;
                let t = -h[long] + size[long] * (f + jitter);
                (t > -h[long] + 0.18 && t < h[long] - 0.18).then_some(t)
            })
            .collect()
    };
    let cuts = [
        row_cuts(0),
        if bed.is_some() {
            row_cuts(1)
        } else {
            Vec::new()
        },
    ];
    let lines = |half: f32, ax: usize| {
        let inner = half - r;
        let n = ((2. * inner) / step).ceil().max(1.) as usize;
        let mut v = vec![-half];
        v.extend((0..=n).map(|k| -inner + 2. * inner * k as f32 / n as f32));
        let mut add = |c: f32| {
            v.extend(
                [c - GROOVE, c, c + GROOVE]
                    .into_iter()
                    .filter(|t| t.abs() < inner),
            )
        };
        if ax == long {
            cuts.iter().flatten().for_each(|&c| add(c));
        }
        if ax == 1
            && let Some(c) = bed
        {
            add(c);
        }
        v.push(half);
        v.sort_by(f32::total_cmp);
        v.dedup_by(|x, y| (*x - *y).abs() < 0.004);
        v
    };
    // The false stone a point lies in: its id, its local -1..1 coordinates
    // along the block and up the row, their half extents, and the depth
    // and slope (along, up) of any joint the point sits in.
    let stone = |t: f32, y: f32| {
        let row = bed.map_or(0, |c| (y >= c) as usize);
        let (ylo, yhi) = match (bed, row) {
            (Some(c), 0) => (-h.y, c),
            (Some(c), _) => (c, h.y),
            _ => (-h.y, h.y),
        };
        let cs = &cuts[row];
        let k = cs.iter().filter(|&&c| t >= c).count();
        let lo = if k == 0 { -h[long] } else { cs[k - 1] };
        let hi = cs.get(k).copied().unwrap_or(h[long]);
        let local = 2. * (t - lo) / (hi - lo).max(1e-3) - 1.;
        let ty = 2. * (y - ylo) / (yhi - ylo).max(1e-3) - 1.;
        let near = cs
            .iter()
            .map(|c| t - c)
            .fold(f32::MAX, |a, x| if x.abs() < a.abs() { x } else { a });
        let gl = (1. - near.abs() / GROOVE).max(0.);
        let ny = bed.map_or(f32::MAX, |c| y - c);
        let gy = (1. - ny.abs() / GROOVE).max(0.);
        let id = k + 31 * row;
        (
            id,
            local,
            ty,
            (hi - lo) * 0.5,
            (yhi - ylo) * 0.5,
            gl,
            near.signum(),
            gy,
            ny.signum(),
        )
    };
    let (mut pos, mut nor, mut uv, mut col, mut idx) = (
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::<u32>::new(),
    );
    for axis in 0..3 {
        for sign in [-1f32, 1.] {
            let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
            let (la, lb) = (lines(h[a], a), lines(h[b], b));
            let base = pos.len() as u32;
            for &tb in &lb {
                for &ta in &la {
                    let mut p = Vec3::ZERO;
                    p[axis] = sign * h[axis];
                    p[a] = ta;
                    p[b] = tb;
                    // The bed stays square, so a block sits flat on the
                    // ground or the course below instead of on a rounded lip.
                    let mut face = Vec3::ZERO;
                    face[axis] = sign;
                    let c = p.clamp(Vec3::new(-h.x + r, -h.y, -h.z + r), h - r);
                    let n = (p - c).try_normalize().unwrap_or(face);
                    let edge = 1. - n[axis].abs();
                    // Chips bite into the arrises; the face itself only
                    // undulates by millimetres.
                    // Where two arrises meet the corner has broken away.
                    let corner = if !plaster && (p - c).length() > 0. {
                        let off = (p.abs() - (h - r)).max(Vec3::ZERO);
                        (off.x > 0.) as u8 + (off.y > 0.) as u8 + (off.z > 0.) as u8
                    } else {
                        0
                    };
                    let bite = if edge > 0.01 && !plaster {
                        0.035 * hash(p).powi(2)
                            + if corner >= 2 {
                                0.05 * hash(p * 0.7 + 3.)
                            } else {
                                0.
                            }
                    } else {
                        0.
                    };
                    let rise = if plaster {
                        0.006 * (hash(p * 0.31 + 5.) - 0.5)
                    } else {
                        // A broad undulation of the dressed face over the
                        // tooling's millimetre grain.
                        // Smooth, so no facet tilts into its own shadow.
                        let w = p + offset;
                        0.012 * (w.x * 3.7 + w.z * 2.3).sin() * (w.y * 3.1 - w.x * 1.9).sin()
                    };
                    // Pillow each false stone and sink its joints; tilt the
                    // normal by the same slopes so the light finds them.
                    let (k, tl, ty, half_l, half_y, gl, sl, gy, sy) = stone(p[long], p.y);
                    let groove = gl.max(gy);
                    let mut push = Vec3::ZERO;
                    let mut tilt = Vec3::ZERO;
                    if rough && !(axis == 1 && sign < 0.) && edge < 0.5 {
                        let id = offset + Vec3::splat(k as f32 + 0.5);
                        let amp =
                            0.01 * half_l.min(half_y * 1.5).min(0.5) / 0.5 * (0.6 + 0.8 * hash(id));
                        let proud = 0.025 * (hash(id * 1.9 + 0.3) - 0.5);
                        // Along the block and across the face: up the row on
                        // the sides, across the block on the top.
                        let (o, to, half_o) = if axis == 1 {
                            let o = if long == 0 { 2 } else { 0 };
                            (o, (p[o] / h[o]).clamp(-1., 1.), h[o])
                        } else {
                            (1, ty.clamp(-1., 1.), half_y)
                        };
                        let (tl, ta) = if axis == long {
                            (0., to)
                        } else {
                            (tl.clamp(-1., 1.), to)
                        };
                        let pil = amp * (1. - tl * tl) * (1. - ta * ta);
                        let mut dl = if axis == long {
                            0.
                        } else {
                            -2. * tl * amp * (1. - ta * ta) / half_l
                        };
                        let mut dn = -2. * ta * amp * (1. - tl * tl) / half_o;
                        if axis != long {
                            dl += sl * 0.03 / GROOVE * (gl > 0.) as u8 as f32;
                        }
                        if o == 1 {
                            dn += sy * 0.03 / GROOVE * (gy > 0.) as u8 as f32;
                        }
                        push[axis] = sign * (pil + proud * (1. - groove) - 0.03 * groove);
                        if axis != long {
                            tilt[long] = dl;
                        }
                        tilt[o] = dn;
                    }
                    let n = if tilt == Vec3::ZERO {
                        n
                    } else {
                        (n - tilt * (1. - edge)).normalize()
                    };
                    let q = c + n * (r - bite + rise) + push;
                    pos.push((q / size).to_array());
                    nor.push((n * size).normalize().to_array());
                    // Each block cut from its own part of the quarry face: an
                    // offset from its size, so neighbours do not repeat a blotch.
                    let v = (p / size + Vec3::splat(0.5)) * repeats + offset;
                    let n0 = {
                        let mut f = Vec3::ZERO;
                        f[axis] = sign;
                        f
                    };
                    uv.push(if n0.y != 0. {
                        [v.x, v.z]
                    } else if n0.x != 0. {
                        [-n0.x * v.z, -v.y]
                    } else {
                        [n0.z * v.x, -v.y]
                    });
                    let low = 1. - ((p.y + h.y) / 0.18).clamp(0., 1.);
                    // A smooth drift of tone across the face: a per-vertex
                    // random value, blended over the triangles, printed
                    // hard-edged polygons on the stone.
                    let w = p + offset;
                    let drift = (w.x * 2.1 + w.y * 1.3).sin() * (w.z * 1.7 - w.y * 0.9).sin();
                    let mut shade = (1. - 0.22 * edge - 0.18 * low) * (1.0 + 0.06 * drift);
                    if rough {
                        // Each false stone its own shade; dirt packed in the joints.
                        shade *= (0.78
                            + 0.4 * hash(offset * 1.3 + Vec3::splat(k as f32 * 0.71 + 0.2)))
                            * (1. - 0.6 * groove);
                    }
                    if plaster {
                        // Rain stains from the coping, one per 10 cm strip,
                        // each running its own way down; damp at the foot;
                        // broad patches where the render was renewed.
                        let across = if axis == 0 { p.z } else { p.x };
                        let strip = hash(Vec3::new((across / 0.1).floor() * 0.027, 3.1, sign));
                        let run = 0.25 + 1.6 * strip * strip;
                        let below = (h.y - p.y) / run;
                        let stain = if axis == 1 {
                            0.
                        } else {
                            strip.powf(1.5) * (1. - below).clamp(0., 1.)
                        };
                        let damp = 1. - ((p.y + h.y) / 0.6).clamp(0., 1.);
                        let patch = hash(Vec3::new(
                            (across / 0.9).floor() * 0.05,
                            (p.y / 0.7).floor() * 0.05,
                            sign,
                        ));
                        shade = (1. - 0.68 * stain)
                            * (1. - 0.5 * damp * damp)
                            * (0.8 + 0.32 * patch)
                            * (1. - 0.12 * edge);
                        // Runs and damp carry dirt and algae: browner and
                        // greener than the bare render.
                        let dirt = (stain + damp).min(1.);
                        col.push([
                            shade * (1. - 0.04 * dirt),
                            shade,
                            shade * (1. - 0.16 * dirt),
                            1.,
                        ]);
                        continue;
                    }
                    if rough {
                        // Moss and lichen where rain sits: patchy on the
                        // upward faces and in the joints, and greening the
                        // damp foot.
                        let up = n.y.max(0.);
                        let patch = ((w.x * 1.3 + (w.z * 0.9).sin() * 1.7).sin()
                            * (w.z * 1.1 - (w.x * 0.7).cos()).cos()
                            * 0.5
                            + 0.5)
                            .powf(1.5);
                        let moss =
                            (up * up * (0.35 + 0.65 * patch) + 0.5 * groove * patch + 0.6 * low)
                                .min(0.9);
                        let tint = [0.74, 0.9, 0.52];
                        col.push([
                            shade * (1. - moss * (1. - tint[0])),
                            shade * (1. - moss * (1. - tint[1])),
                            shade * (1. - moss * (1. - tint[2])),
                            1.,
                        ]);
                        continue;
                    }
                    col.push([shade, shade, shade, 1.]);
                }
            }
            let w = la.len() as u32;
            for j in 0..lb.len() as u32 - 1 {
                for i in 0..w - 1 {
                    let (p0, p1, p2, p3) = (
                        base + j * w + i,
                        base + j * w + i + 1,
                        base + (j + 1) * w + i,
                        base + (j + 1) * w + i + 1,
                    );
                    // Wind each face outward.
                    if sign > 0. {
                        idx.extend([p0, p1, p3, p0, p3, p2]);
                    } else {
                        idx.extend([p0, p3, p1, p0, p2, p3]);
                    }
                }
            }
        }
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx));
    mesh.generate_tangents()
        .expect("a dressed stone has positions, normals and UVs");
    mesh
}

pub(super) fn tiled_box(repeats: Vec3) -> Mesh {
    project_uv(Mesh::from(Cuboid::default()), repeats, Vec3::ZERO)
}
fn project_uv(mut mesh: Mesh, repeats: Vec3, origin: Vec3) -> Mesh {
    let positions = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap();
    let normals = mesh
        .attribute(Mesh::ATTRIBUTE_NORMAL)
        .unwrap()
        .as_float3()
        .unwrap();
    let uv: Vec<[f32; 2]> = positions
        .iter()
        .zip(normals)
        .map(|(p, n)| {
            let v = (Vec3::from_array(*p) + Vec3::splat(0.5)) * repeats + origin;
            if n[1] != 0. {
                [v.x, v.z]
            } else if n[0] != 0. {
                [-n[0] * v.z, -v.y]
            } else {
                [n[2] * v.x, -v.y]
            }
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    // Normal and parallax maps need tangents; without them Bevy skips both.
    mesh.generate_tangents()
        .expect("a projected triangle list has positions, normals and UVs");
    mesh
}

/// The Embassy's school. Its walls are many boxes round the windows, so a
/// plain projection restarted the photo at each one and showed its bright
/// and dark courses again every metre.
const SCHOOL_BRICK: u32 = 0xb8452c;
/// The darker brick of the station across the plaza, built up the same way.
const STATION_BRICK: u32 = 0x7b5248;
/// Salmon and yellow brick of Joe's Garage, and the red brick of the fire
/// station (scripts/make-embassy-bricks.py).
const JOES_BRICK: u32 = 0xad8c6d;
const FIRE_BRICK: u32 = 0xa06a59;

/// The Embassy's walls with a brick texture of their own, and the world
/// metres it covers.
fn own_brick(color: u32) -> Option<(&'static str, f32)> {
    match color {
        JOES_BRICK => Some(("embassy-joes-brick.jpg", 3.)),
        FIRE_BRICK => Some(("embassy-fire-brick.jpg", 2.8)),
        _ => None,
    }
}

/// Lay the existing Flemish bond in short runs, cutting through mortar
/// instead of through the faces of the bricks. Keep the grid in world
/// space so a wall split by a window still has continuous courses.
fn brick_courses(pieces: &[Rect], axis: usize) -> Option<Vec<(Rect, Vec2)>> {
    // The X faces of a box use YZ coordinates. Lay both wall directions
    // out as (horizontal distance, elevation), then restore the face axes.
    let orient = |p: Vec2| if axis == 0 { p.yx() } else { p };
    let mut runs = Vec::new();
    for piece in pieces {
        let lo = orient(piece.min);
        let hi = orient(piece.max);
        for row in (lo.y * 12.).floor() as i32..(hi.y * 12.).ceil() as i32 {
            // Two stretchers and two headers per run. Stagger the
            // vertical joints by half a stretcher-header pair.
            let shift = (row & 1) as f32 / 6.;
            let first = ((lo.x - shift) * 1.5).floor() as i32;
            let end = ((hi.x - shift) * 1.5).ceil() as i32;
            if runs.len() + (end - first) as usize > 8192 {
                return None;
            }
            for column in first..end {
                let corner = |c: i32, r: i32| vec2(c as f32 / 1.5 + shift, r as f32 / 12.);
                let origin = corner(column, row);
                let a = origin.max(lo);
                let b = corner(column + 1, row + 1).min(hi);
                if (b - a).min_element() < 0.000001 {
                    continue;
                }

                // Three starting joints in each of twelve courses in
                // large_red_bricks.jpg. The first bed is 26 px into 2048.
                let mut seed =
                    (column as u32).wrapping_mul(73856093) ^ (row as u32).wrapping_mul(19349663);
                seed = (seed ^ (seed >> 16)).wrapping_mul(0x7feb352d);
                let source = (seed ^ (seed >> 15)) % 36;
                let course = source / 3;
                let joint = if course.is_multiple_of(2) {
                    1. / 6.
                } else {
                    12. / 2048.
                };
                let x = (source % 3) as f32 / 3. + joint;
                let y = (course + 1) as f32 / 12. + 26. / 2048.;
                let uv_offset = vec2(x - origin.x, y + origin.y);
                runs.push((
                    Rect {
                        min: orient(a),
                        max: orient(b),
                    },
                    uv_offset,
                ));
            }
        }
    }
    Some(runs)
}

// Give the first solid ownership of a shared plane. Subtract just the
// overlapping rectangle from later faces, leaving collision geometry intact.
fn trim_shared_faces(
    s: &crate::sim::Solid,
    earlier: &[crate::sim::Solid],
    period: f32,
) -> Option<Mesh> {
    if s.pose.rotation != Quat::IDENTITY {
        return None;
    }
    let mut planes: [Vec<Rect>; 6] = default();
    let min = s.pose.translation - s.size * 0.5;
    let max = min + s.size;
    for b in earlier {
        if b.pose.rotation != Quat::IDENTITY {
            continue;
        }
        let lo = b.pose.translation - b.size * 0.5;
        let hi = lo + b.size;
        if min.cmpge(hi).any() || max.cmple(lo).any() {
            continue;
        }
        for axis in 0..3 {
            let u = (axis + 1) % 3;
            let v = (axis + 2) % 3;
            let rect = Rect::new(lo[u], lo[v], hi[u], hi[v]);
            if (min[axis] - lo[axis]).abs() < 0.0001 {
                planes[axis * 2].push(rect);
            }
            if (max[axis] - hi[axis]).abs() < 0.0001 {
                planes[axis * 2 + 1].push(rect);
            }
        }
    }
    let masonry = matches!(
        s.color,
        0x909090
            | 0x986451
            | 0x958c76
            | 0x8f4a35
            | 0x5e3523
            | 0xd6b997
            | 0xc39f7c
            | 0xa99a7b
            | 0xcbb591
            | 0xb06a4e
            | SCHOOL_BRICK
            | STATION_BRICK
            | JOES_BRICK
            | FIRE_BRICK
            | crate::map_art::PALE_STONE
    );
    let ground = matches!(s.color, 0x999890 | 0x74734b | 0xbfa987);
    if !ground && !masonry && planes.iter().all(Vec::is_empty) {
        return None;
    }
    let mut vertices = Vec::new();
    let mut normals = Vec::new();
    let brick = matches!(s.color, 0xb06a4e | SCHOOL_BRICK | STATION_BRICK);
    let mut brick_uvs = Vec::new();
    for (face, cuts) in planes.into_iter().enumerate() {
        let axis = face / 2;
        let u = (axis + 1) % 3;
        let v = (axis + 2) % 3;
        let mut pieces = vec![Rect::new(min[u], min[v], max[u], max[v])];
        for cut in cuts {
            let mut out = Vec::new();
            for r in pieces {
                let a = r.min.max(cut.min);
                let b = r.max.min(cut.max);
                if a.cmpge(b).any() {
                    out.push(r);
                    continue;
                }
                for (lo, hi) in [
                    (r.min, vec2(a.x, r.max.y)),
                    (vec2(b.x, r.min.y), r.max),
                    (vec2(a.x, r.min.y), vec2(b.x, a.y)),
                    (vec2(a.x, b.y), vec2(b.x, r.max.y)),
                ] {
                    if (hi - lo).min_element() > 0.00001 {
                        out.push(Rect { min: lo, max: hi });
                    }
                }
            }
            if out.len() > 256 {
                return None;
            }
            pieces = out;
        }
        let positive = face % 2 == 1;
        let mut normal = Vec3::ZERO;
        normal[axis] = if positive { 1. } else { -1. };
        // Use a coarser grid for broad changes in soil and paving tone.
        // Generate once at load time, without extra textures or draw passes.
        let mut courses = Vec::new();
        if brick && axis != 1 {
            let runs = brick_courses(&pieces, axis)?;
            (pieces, courses) = runs.into_iter().unzip();
        } else if (masonry && axis != 1) || (ground && axis == 1 && positive) {
            let mut cells = Vec::new();
            for r in pieces {
                let count = (r.size() / if ground { 2. } else { 0.58 })
                    .ceil()
                    .max(Vec2::ONE)
                    .as_uvec2();
                if cells.len() + count.x as usize * count.y as usize > 8192 {
                    return None;
                }
                let step = r.size() / count.as_vec2();
                for i in 0..count.x {
                    for j in 0..count.y {
                        let lo = r.min + step * vec2(i as f32, j as f32);
                        cells.push(Rect {
                            min: lo,
                            max: lo + step,
                        });
                    }
                }
            }
            pieces = cells;
        }
        for (index, r) in pieces.into_iter().enumerate() {
            let order = if positive {
                [0, 1, 3, 0, 3, 2]
            } else {
                [0, 3, 1, 0, 2, 3]
            };
            for i in order {
                let mut p = normal * 0.5;
                p[u] = ((if i & 1 == 0 { r.min.x } else { r.max.x }) - min[u]) / s.size[u] - 0.5;
                p[v] = ((if i & 2 == 0 { r.min.y } else { r.max.y }) - min[v]) / s.size[v] - 0.5;
                if brick {
                    let world = s.pose.translation + p * s.size;
                    let uv = if axis == 1 {
                        world.xz()
                    } else {
                        vec2(world[2 - axis], -world.y) + courses[index]
                    };
                    brick_uvs.push(uv.to_array());
                }
                vertices.push(p.to_array());
                normals.push(normal.to_array());
            }
        }
    }
    let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default());
    if masonry || ground {
        let colors: Vec<_> = vertices
            .iter()
            .map(|p| {
                let world = s.pose.translation + Vec3::from_array(*p) * s.size;
                if ground {
                    let variation = wall_weathering(world * 0.38 + Vec3::Y * 4.);
                    let shade = 0.45 + variation[1] * 0.51;
                    [shade, shade, 0.35 + variation[2] * 0.60, 1.]
                } else {
                    wall_weathering(world)
                }
            })
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vertices);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    if brick {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, brick_uvs);
        mesh.generate_tangents()
            .expect("brick faces have positions, normals and UVs");
        Some(mesh)
    } else {
        Some(project_uv(mesh, s.size / period, min / period))
    }
}

#[test]
fn shared_faces_preserve_uncovered_area() {
    let mut map = Range::default();
    map.block("wall", Vec3::X, Vec3::splat(2.), 0);
    map.block("wall", Vec3::ZERO, Vec3::splat(2.), 0);
    let mesh = trim_shared_faces(&map.0[1], &map.0[..1], 1.).unwrap();
    let points = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap();
    let area: f32 = points
        .chunks_exact(3)
        .map(|t| {
            let a = Vec3::from_array(t[0]);
            (Vec3::from_array(t[1]) - a)
                .cross(Vec3::from_array(t[2]) - a)
                .length()
                / 2.
        })
        .sum();
    // Two end caps plus four half-faces, in unit cube coordinates.
    assert!((area - 4.).abs() < 0.0001);
}

#[test]
fn retina_modes_preserve_aspect_and_small_windows() {
    let size = uvec2(3456, 2234);
    assert_eq!(world_size(size, Detail::High, 1.), size);
    for mode in [Detail::Balanced, Detail::Performance] {
        let small = uvec2(1280, 720);
        assert_eq!(world_size(small, mode, 1.), small);
        let reduced = world_size(size, mode, 1.);
        assert!((reduced.x as f32 / reduced.y as f32 - 3456. / 2234.).abs() < 0.001);
    }
    assert!(world_size(size, Detail::Balanced, 1.).x > world_size(size, Detail::Performance, 1.).x);
}

#[test]
fn dynamic_resolution_scales_each_preset_on_both_sides() {
    let size = uvec2(2560, 1410);
    for mode in Detail::ALL {
        let full = world_size(size, mode, 1.).as_vec2();
        let scaled = world_size(size, mode, 0.7).as_vec2();
        assert!((scaled.x / full.x - 0.7).abs() < 0.002, "{mode:?} {scaled}");
        assert!((scaled.y / full.y - 0.7).abs() < 0.002, "{mode:?} {scaled}");
    }
    assert!(
        world_size(size, Detail::High, 0.).min_element() > 0,
        "never empty"
    );
}

#[test]
fn brick_courses_continue_across_openings_without_repeating_the_photo() {
    // Cutting the wall into two solids must not restart the pattern.
    // The old projection used the same texel again every metre.
    for axis in [0, 2] {
        let front = |left, right| {
            let face = if axis == 0 {
                Rect::new(-1., left, 2., right)
            } else {
                Rect::new(left, -1., right, 2.)
            };
            brick_courses(&[face], axis).unwrap()
        };
        let whole = front(-3., 3.);
        let mut split = front(-3., -0.75);
        split.extend(front(-0.75, 3.));
        let area: f32 = split.iter().map(|(r, _)| r.size().element_product()).sum();
        assert!((area - 18.).abs() < 0.001);
        let sample = |pieces: &[(Rect, Vec2)], x, y| {
            let p = if axis == 0 { vec2(y, x) } else { vec2(x, y) };
            let (_, offset) = pieces.iter().find(|(r, _)| r.contains(p)).unwrap();
            (vec2(x, -y) + *offset).rem_euclid(Vec2::ONE)
        };
        let mut sources = std::collections::BTreeSet::new();
        for j in -1..2 {
            for i in -3..3 {
                let (x, y) = (i as f32 + 0.07, j as f32 + 0.04);
                let uv = sample(&whole, x, y);
                assert_eq!(uv, sample(&split, x, y));
                sources.insert((uv * 100.).round().as_ivec2().to_array());
            }
        }
        assert!(sources.len() >= 8);
    }
}

#[test]
fn embassy_main_building_walls_are_pale_stone_blocks_at_real_course_size() {
    let map: crate::sim::maps::MapFile =
        serde_json::from_str(include_str!("../assets/maps/embassy.map.json")).unwrap();
    // Include the short walls above doors and below windows (#634, #735).
    let walls: Vec<_> = map
        .solids
        .iter()
        .filter(|s| {
            let ([x, y, z], [w, h, d]) = (s.pos, s.size);
            // The building is centred on x = 7.
            let x = x - 7.;
            !s.collision_only
                && x.abs() <= 13.5
                && (-40.5..=-17.5).contains(&z)
                && (h >= 1.5 || (y < 6.2 && w.min(d) == 0.4))
                && w.min(d) <= 0.6
                && (x.abs() >= 12.9 || z <= -39.9 || z >= -18.1)
        })
        .collect();
    assert!(walls.len() >= 69, "{}", walls.len());
    for s in walls {
        let texture = crate::map_art::PALETTE
            .iter()
            .find(|&&(rgb, _)| rgb == s.color)
            .map(|&(_, file)| file);
        // White old stone blocks, like other government buildings (#773).
        assert_eq!(s.color, crate::map_art::PALE_STONE, "{s:?}");
        assert_eq!(texture, Some("old_sandstone_02.jpg"), "{s:?}");
        // Five courses per repeat; dressed ashlar courses are 30 to 50 cm.
        let course = embassy_texture_period(s.color, &s.name) / 5.;
        assert!((0.3..=0.5).contains(&course), "{course}");
    }
}

#[test]
fn fallback_surfaces_use_bundled_tiling_textures_and_terrain_mesh_is_smooth() {
    for name in [
        "ground", "bank", "brick", "stone", "wall", "wood", "metal", "asphalt", "roof", "glass",
        "platform", "step",
    ] {
        let (path, period, roughness) = fallback_surface(name);
        assert!(
            std::path::Path::new("assets").join(path).exists(),
            "missing bundled fallback texture assets/{path} for solid '{name}'"
        );
        assert!(period > 0.5 && period <= 10.0);
        assert!((0.1..=1.0).contains(&roughness));
    }

    // Sloped original terrain grid: verify smooth unit normals and world-scale UVs.
    let terrain = crate::sim::maps::TerrainMesh {
        origin: [-6., -6.],
        cell_size: 4.0,
        cols: 4,
        rows: 4,
        heights: (0..16).map(|i| (i / 4) as f32 * 0.5).collect(),
        texture: crate::sim::maps::Texture::Soil,
        color: 0xffffff,
        uv_scale: 4.0,
        wear: Vec::new(),
    };
    let mesh = build_terrain_mesh(&terrain);
    assert_eq!(mesh.count_vertices(), 16);
    let normals = mesh
        .attribute(Mesh::ATTRIBUTE_NORMAL)
        .unwrap()
        .as_float3()
        .unwrap();
    for n in normals {
        let v = Vec3::from_array(*n);
        assert!((v.length() - 1.0).abs() < 1e-4);
        assert!(
            v.y > 0.9,
            "sloped terrain normal should point mostly upward: {v}"
        );
    }
}

// Mix broad exposure changes, narrow rain streaks and a damp base in
// world space. Adjacent walls share the pattern across mesh boundaries.
fn wall_weathering(p: Vec3) -> [f32; 4] {
    let noise = |q: Vec3| {
        let i = q.floor();
        let f = q - i;
        let t = f * f * (Vec3::splat(3.) - f * 2.);
        let hash = |v: Vec3| {
            let mut x = (v.x as i32 as u32).wrapping_mul(73856093)
                ^ (v.y as i32 as u32).wrapping_mul(19349663)
                ^ (v.z as i32 as u32).wrapping_mul(83492791);
            x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
            (x ^ (x >> 15)) as f32 / u32::MAX as f32
        };
        let row = |v| hash(v).lerp(hash(v + Vec3::X), t.x);
        let plane = |v| row(v).lerp(row(v + Vec3::Y), t.y);
        plane(i).lerp(plane(i + Vec3::Z), t.z)
    };
    let patch = noise(p * vec3(0.23, 0.42, 0.23));
    let rain = noise(p * vec3(1.38, 0.24, 1.38));
    let damp = (1. - p.y.max(0.) / (0.45 + rain * 1.7)).max(0.);
    let shade = 0.56 + 0.58 * patch + 0.3 * rain - 0.31 * damp;
    [
        shade * (1. - 0.15 * damp),
        shade,
        shade * (1.09 - 0.16 * patch),
        1.,
    ]
}

/// Procedural `128x128` RGBA8 silver-birch bark texture with papery ivory grain,
/// horizontal charcoal lenticel streaks, and dark fissured root bark at the base.
/// Furrowed grey-brown linden bark (#942): long interlacing ridges with
/// dark fissures between them, and green moss low on one side.
fn build_linden_bark_pixels(size: u32) -> Vec<u8> {
    let mut data = vec![0u8; (size * size * 4) as usize];
    let hash = |x: u32, y: u32, salt: u32| -> f32 {
        let mut h = x
            .wrapping_mul(374_761_393)
            .wrapping_add(y.wrapping_mul(668_265_263))
            .wrapping_add(salt.wrapping_mul(1_274_126_177));
        h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
        ((h ^ (h >> 16)) & 0xff) as f32 / 255.0
    };
    for py in 0..size {
        let v = py as f32 / size as f32;
        for px in 0..size {
            let u = px as f32 / size as f32;
            let tau = std::f32::consts::TAU;
            // Ridges wander and merge along the bole, broken into plates by
            // cross-checks; whole cycles round it keep the tube's seam hidden.
            let wander = (v * 7.0 + (u * tau * 2.0).sin()).sin() * 0.45
                + (v * 19.0 + u * tau).sin() * 0.2
                + 0.25 * hash(px / 8, py / 16, 4);
            let ridge = ((u * 8.0 + wander) * tau).sin() * 0.5 + 0.5;
            let check = ((v * 40.0 + 3.0 * hash(px / 10, 0, 6)) * tau)
                .sin()
                .max(0.0)
                .powf(8.0);
            let fissure = ((1.0 - ridge).powf(2.5) + 0.5 * check * ridge).min(1.0);
            let grain = hash(px, py, 2) * 0.1 - 0.05 + 0.06 * (hash(px / 3, py / 6, 3) - 0.5);
            let mut rgb = Vec3::new(0.35, 0.31, 0.27) * (0.8 + 0.35 * ridge) + Vec3::splat(grain);
            rgb = rgb.lerp(Vec3::new(0.12, 0.10, 0.09), fissure * 0.85);
            let moss =
                ((v - 0.7) / 0.3).clamp(0.0, 1.0) * ((u * tau).sin() * 0.5 + 0.5) * (1.0 - fissure);
            rgb = rgb.lerp(Vec3::new(0.27, 0.34, 0.16), moss * 0.6);
            let idx = ((py * size + px) * 4) as usize;
            data[idx] = (rgb.x.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 1] = (rgb.y.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 2] = (rgb.z.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 3] = 255;
        }
    }
    data
}

fn build_birch_bark_pixels(size: u32) -> Vec<u8> {
    let mut data = vec![0u8; (size * size * 4) as usize];
    let hash = |x: u32, y: u32, salt: u32| -> f32 {
        let mut h = x
            .wrapping_mul(374_761_393)
            .wrapping_add(y.wrapping_mul(668_265_263))
            .wrapping_add(salt.wrapping_mul(1_274_126_177));
        h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
        ((h ^ (h >> 16)) & 0xff) as f32 / 255.0
    };
    for py in 0..size {
        let v = py as f32 / size as f32; // 0 = crown, 1 = root base
        let band_row = py / 3;
        let row_seed = hash(band_row, 7, 1);
        for px in 0..size {
            let u = px as f32 / size as f32;
            let grain = hash(px, py, 2) * 0.08 - 0.04;
            let mut rgb = Vec3::new(0.84, 0.81, 0.75) + Vec3::splat(grain);

            // Horizontal dark lenticel dashes characteristic of silver birch bark.
            if row_seed > 0.56 {
                let seg_start = hash(band_row, 11, 3);
                let seg_len = 0.08 + 0.22 * hash(band_row, 19, 4);
                let d = (u - seg_start).rem_euclid(1.0);
                if d < seg_len && (py % 3) != 2 {
                    let edge = ((d / seg_len) * std::f32::consts::PI).sin();
                    let dark = (0.55 + 0.35 * edge).clamp(0.0, 0.9);
                    rgb = rgb.lerp(Vec3::new(0.17, 0.15, 0.13), dark);
                }
            }

            // Dark fissured bark near the lower base (bottom 18% of trunk).
            if v > 0.80 {
                let t = ((v - 0.80) / 0.20).clamp(0.0, 1.0);
                let fissure = (u * 26.0 + hash(px / 2, py / 4, 5) * 2.0).sin() * 0.5 + 0.5;
                let blend = (t * (0.65 + 0.35 * fissure)).clamp(0.0, 0.95);
                rgb = rgb.lerp(Vec3::new(0.16, 0.14, 0.12), blend);
            }

            let idx = ((py * size + px) * 4) as usize;
            data[idx] = (rgb.x.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 1] = (rgb.y.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 2] = (rgb.z.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 3] = 255;
        }
    }
    data
}

/// Procedural `128x128` RGBA8 alpha-masked deciduous birch-leaf sprig texture:
/// slender brown twig + 18 individual pointed diamond-ovate birch leaves.
fn build_birch_leaf_pixels(size: u32) -> Vec<u8> {
    let mut data = vec![0u8; (size * size * 4) as usize];
    // Leaf cluster definitions: (cx, cy, angle_rad, length, width, shade_idx)
    let leaves: &[(f32, f32, f32, f32, f32, u8)] = &[
        // Main stem pairs (bottom to top, y=0.88 -> 0.14)
        (0.36, 0.78, -0.78, 0.21, 0.11, 0),
        (0.64, 0.76, 0.72, 0.21, 0.11, 1),
        (0.28, 0.64, -0.95, 0.23, 0.12, 2),
        (0.72, 0.62, 0.88, 0.23, 0.12, 0),
        (0.38, 0.56, -0.42, 0.20, 0.10, 3),
        (0.62, 0.54, 0.45, 0.20, 0.10, 1),
        (0.24, 0.46, -1.05, 0.22, 0.11, 1),
        (0.76, 0.45, 1.02, 0.22, 0.11, 2),
        (0.38, 0.38, -0.58, 0.21, 0.11, 0),
        (0.63, 0.37, 0.55, 0.21, 0.11, 3),
        (0.29, 0.28, -0.82, 0.19, 0.10, 2),
        (0.71, 0.28, 0.80, 0.19, 0.10, 1),
        (0.43, 0.22, -0.35, 0.18, 0.095, 3),
        (0.58, 0.22, 0.32, 0.18, 0.095, 0),
        (0.50, 0.13, 0.04, 0.19, 0.095, 3),
        // Secondary side-shoot leaves for natural irregular silhouette
        (0.18, 0.56, -1.35, 0.17, 0.09, 0),
        (0.82, 0.54, 1.32, 0.17, 0.09, 2),
        (0.50, 0.45, -0.15, 0.18, 0.095, 1),
    ];

    for py in 0..size {
        let v = (py as f32 + 0.5) / size as f32;
        for px in 0..size {
            let u = (px as f32 + 0.5) / size as f32;
            let mut rgb = Vec3::ZERO;
            let mut alpha = 0.0f32;

            // Central slender woody twig from (0.50, 0.96) up to (0.50, 0.18).
            let stem_x = 0.50 + 0.02 * ((v - 0.5) * 6.0).sin();
            if (0.18..=0.96).contains(&v) && (u - stem_x).abs() < 0.014 {
                rgb = Vec3::new(0.28, 0.22, 0.15);
                alpha = 1.0;
            }

            for &(cx, cy, ang, len, wid, shade) in leaves {
                let dx = u - cx;
                let dy = -(v - cy); // +y = toward leaf tip
                let ca = ang.cos();
                let sa = ang.sin();
                // Rotate into leaf-local frame (lx = across, ly = along stem->tip)
                let lx = dx * ca + dy * sa;
                let ly = -dx * sa + dy * ca;
                let t = (ly / len) + 0.5; // 0 = base, 1 = tip
                if (0.0..=1.0).contains(&t) {
                    // Birch ovate-diamond profile (widest around t = 0.35, sharp tip at t = 1)
                    let base_w = if t < 0.35 {
                        (t / 0.35).sqrt()
                    } else {
                        ((1.0 - t) / 0.65).powf(0.85)
                    };
                    let serration = 1.0 + 0.07 * (t * 28.0).sin();
                    let half_w = wid * 0.5 * base_w * serration;
                    let dist_x = lx.abs();
                    if dist_x <= half_w {
                        let base_col = match shade {
                            0 => Vec3::new(0.27, 0.37, 0.14),
                            1 => Vec3::new(0.34, 0.44, 0.18),
                            2 => Vec3::new(0.22, 0.31, 0.12),
                            _ => Vec3::new(0.41, 0.50, 0.21),
                        };
                        // Subtle midrib vein + tip highlight
                        let vein = (1.0 - (dist_x / (wid * 0.08)).clamp(0.0, 1.0)) * 0.08;
                        let tip_lit = t * 0.06;
                        rgb =
                            base_col + Vec3::new(vein + tip_lit, vein + tip_lit * 1.1, vein * 0.5);
                        alpha = 1.0;
                    }
                }
            }

            let idx = ((py * size + px) * 4) as usize;
            data[idx] = (rgb.x.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 1] = (rgb.y.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 2] = (rgb.z.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }
    data
}

/// Build a realistic tapered silver-birch trunk + branching boughs mesh and an
/// airy alpha-masked deciduous leaf-card canopy mesh (zero sphere primitives).
fn build_birch_meshes() -> (Mesh, Mesh) {
    build_broadleaf_meshes(false)
}

/// A birch, or (#942) a town linden: the same frame with a stout, dark bole,
/// boughs that fork into twigs, and a full rounded crown of leaf sprays.
fn build_broadleaf_meshes(linden: bool) -> (Mesh, Mesh) {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    let mut t_pos: Vec<[f32; 3]> = Vec::new();
    let mut t_nrm: Vec<[f32; 3]> = Vec::new();
    let mut t_uv: Vec<[f32; 2]> = Vec::new();
    let mut t_idx: Vec<u32> = Vec::new();

    let mut push_tube = |pts: &[(Vec3, f32)], sides: usize, v_scale: f32| {
        let base_v = t_pos.len() as u32;
        for (ri, &(center, radius)) in pts.iter().enumerate() {
            let tangent = if ri + 1 < pts.len() {
                (pts[ri + 1].0 - center).normalize_or(Vec3::Y)
            } else {
                (center - pts[ri - 1].0).normalize_or(Vec3::Y)
            };
            let ref_up = if tangent.y.abs() > 0.92 {
                Vec3::X
            } else {
                Vec3::Y
            };
            let right = tangent.cross(ref_up).normalize_or(Vec3::X);
            let fwd = right.cross(tangent).normalize_or(Vec3::Z);
            let v = (1.0 - ri as f32 / (pts.len() - 1).max(1) as f32) * v_scale;
            for si in 0..=sides {
                let u = si as f32 / sides as f32;
                let ang = u * std::f32::consts::TAU;
                let dir = (right * ang.cos() + fwd * ang.sin()).normalize_or(Vec3::X);
                t_pos.push((center + dir * radius).to_array());
                t_nrm.push(dir.to_array());
                t_uv.push([u, v]);
            }
        }
        let ring = (sides + 1) as u32;
        for ri in 0..(pts.len() - 1) as u32 {
            for si in 0..sides as u32 {
                let a = base_v + ri * ring + si;
                let b = a + 1;
                let c = a + ring;
                let d = c + 1;
                t_idx.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
    };

    // Gently curved, tapered 6.6 m silver-birch main trunk.
    let girth = if linden { 1.8 } else { 1.0 };
    let trunk_pts = [
        (vec3(0.00, 0.0, 0.00), 0.145 * girth),
        (vec3(0.02, 1.3, -0.01), 0.125 * girth),
        (vec3(0.05, 2.7, 0.02), 0.105 * girth),
        (vec3(0.02, 4.1, 0.05), 0.078 * girth),
        (vec3(-0.02, 5.4, 0.02), 0.050 * girth),
        (vec3(0.00, 6.6, 0.00), 0.022 * girth),
    ];
    push_tube(&trunk_pts, if linden { 10 } else { 8 }, 1.0);

    // 8 ascending primary boughs radiating around the upper trunk.
    let mut leaf_anchors: Vec<(Vec3, Vec3)> = Vec::new();
    for bi in 0..8usize {
        let frac = bi as f32 / 7.0;
        let y0 = 2.65 + frac * 2.85;
        let ang = bi as f32 * 2.39996 + 0.35; // golden angle
        let out = vec3(ang.cos(), 0.0, ang.sin());
        let reach = (1.85 - 0.85 * frac) * (0.88 + 0.24 * ((bi as f32 * 1.9).sin() * 0.5 + 0.5));
        let rise = 1.10 + 0.45 * frac;
        let p0 = vec3(0.0, y0, 0.0);
        let p1 = p0 + out * (reach * 0.52) + Vec3::Y * (rise * 0.58);
        let p2 = p0 + out * reach + Vec3::Y * rise;
        let r0 = 0.048 * (1.0 - 0.45 * frac) * girth;
        push_tube(&[(p0, r0), (p1, r0 * 0.62), (p2, r0 * 0.25)], 5, 0.65);
        if linden {
            // Each linden bough forks: two twigs carry the sprays out and
            // up to the crown's rounded edge, so no bare stub shows.
            let side = vec3(-out.z, 0.0, out.x);
            for (k, turn) in [-1.0f32, 1.0].into_iter().enumerate() {
                let dir =
                    (out + side * (0.75 * turn) + Vec3::Y * (0.35 + 0.2 * k as f32)).normalize();
                let len = reach * (0.55 + 0.1 * k as f32);
                let q1 = p1 + dir * (len * 0.55);
                let q2 = p1 + dir * len + Vec3::Y * 0.25;
                push_tube(&[(p1, r0 * 0.5), (q1, r0 * 0.32), (q2, r0 * 0.12)], 4, 0.5);
                for t in [0.55f32, 0.8, 1.0] {
                    let pt = p1
                        .lerp(q1, (t * 1.8).min(1.0))
                        .lerp(q2, ((t - 0.55) / 0.45).clamp(0.0, 1.0));
                    leaf_anchors.push((pt, dir));
                }
            }
        }

        // Place leaf-card anchors along mid & outer bough and two side sub-twigs.
        for s in [0.42f32, 0.65, 0.84, 1.0] {
            let pt = p0
                .lerp(p1, (s * 1.4).min(1.0))
                .lerp(p2, ((s - 0.3) / 0.7).clamp(0.0, 1.0));
            leaf_anchors.push((pt, out));
            let side = vec3(-out.z, 0.0, out.x);
            leaf_anchors.push((
                pt + side * (0.38 * (1.1 - 0.4 * frac)) + Vec3::Y * 0.14,
                (out + side * 0.5).normalize(),
            ));
            leaf_anchors.push((
                pt - side * (0.38 * (1.1 - 0.4 * frac)) - Vec3::Y * 0.10,
                (out - side * 0.5).normalize(),
            ));
        }
    }
    // Crown leader clusters at the top of the birch.
    for ci in 0..10usize {
        let ang = ci as f32 * 2.39996;
        let r = 0.25 + 0.45 * ((ci as f32 * 1.3).sin() * 0.5 + 0.5);
        let y = 5.6 + (ci as f32 / 9.0) * 1.45;
        let out = vec3(ang.cos(), 0.2, ang.sin()).normalize();
        leaf_anchors.push((vec3(out.x * r, y, out.z * r), out));
    }

    if linden {
        // Fill the crown out to a rounded dome so it reads as one mass of
        // leaves from below, not separate tufts round a bare leader.
        for ci in 0..90usize {
            let t = (ci as f32 + 0.5) / 90.0;
            let ang = ci as f32 * 2.39996;
            let up = 1.0 - 1.6 * t; // from the crown top down past the equator
            let ring = (1.0 - up * up).max(0.0).sqrt();
            let jitter = 0.85 + 0.15 * ((ci as f32 * 3.7).sin() * 0.5 + 0.5);
            let out = vec3(ang.cos() * ring, up.max(-0.4), ang.sin() * ring).normalize();
            let at = vec3(out.x * 2.15, up * 1.9, out.z * 2.15) * jitter + Vec3::Y * 5.0;
            leaf_anchors.push((at, out));
        }
    }

    // Build crossed alpha-masked leaf-sprig cards at every anchor.
    let mut c_pos: Vec<[f32; 3]> = Vec::new();
    let mut c_nrm: Vec<[f32; 3]> = Vec::new();
    let mut c_uv: Vec<[f32; 2]> = Vec::new();
    let mut c_idx: Vec<u32> = Vec::new();

    for (ai, &(anchor, out)) in leaf_anchors.iter().enumerate() {
        let seed = ai as f32 * 1.61803;
        let size =
            (0.62 + 0.26 * ((seed * 3.1).sin() * 0.5 + 0.5)) * if linden { 1.25 } else { 1.0 };
        let half_w = size * 0.44;
        let yaw_j = (seed * 2.7).sin() * 0.7;
        let rot_y = Quat::from_rotation_y(yaw_j);
        let fwd =
            (rot_y * vec3(out.x, -0.18 + 0.35 * (seed * 1.9).cos(), out.z)).normalize_or(Vec3::X);
        let right0 = Vec3::Y.cross(fwd).normalize_or(Vec3::X);
        let up0 = fwd.cross(right0).normalize_or(Vec3::Y);
        let n = vec3(out.x * 0.35, 0.90, out.z * 0.35).normalize();

        for (ci, tilt) in [0.45f32, -0.45f32].into_iter().enumerate() {
            let side = (right0 * tilt.cos() + up0 * tilt.sin()).normalize();
            let stem = anchor - fwd * (size * 0.22);
            let tip = anchor + fwd * (size * 0.78);
            let base = c_pos.len() as u32;
            c_pos.push((stem - side * half_w).to_array());
            c_pos.push((stem + side * half_w).to_array());
            c_pos.push((tip + side * half_w).to_array());
            c_pos.push((tip - side * half_w).to_array());
            c_nrm.extend_from_slice(&[n.to_array(); 4]);
            let (u0, u1) = if ci == 0 { (0.0, 1.0) } else { (1.0, 0.0) };
            c_uv.extend_from_slice(&[[u0, 1.0], [u1, 1.0], [u1, 0.0], [u0, 0.0]]);
            c_idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    let mut trunk = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    trunk.insert_attribute(Mesh::ATTRIBUTE_POSITION, t_pos);
    trunk.insert_attribute(Mesh::ATTRIBUTE_NORMAL, t_nrm);
    trunk.insert_attribute(Mesh::ATTRIBUTE_UV_0, t_uv);
    trunk.insert_indices(Indices::U32(t_idx));

    let mut canopy = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    canopy.insert_attribute(Mesh::ATTRIBUTE_POSITION, c_pos);
    canopy.insert_attribute(Mesh::ATTRIBUTE_NORMAL, c_nrm);
    canopy.insert_attribute(Mesh::ATTRIBUTE_UV_0, c_uv);
    canopy.insert_indices(Indices::U32(c_idx));

    (trunk, canopy)
}

/// Sagged 4.4 m x 4.4 m woodland camouflage net canopy with per-vertex
/// disruptive camo pattern and semi-open mesh alpha (Issue #20).
fn build_camo_net_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let n = 6usize;
    let half = 2.2f32;
    let mut positions = Vec::with_capacity((n + 1) * (n + 1));
    let mut normals = Vec::with_capacity((n + 1) * (n + 1));
    let mut uvs = Vec::with_capacity((n + 1) * (n + 1));
    let mut colors = Vec::with_capacity((n + 1) * (n + 1));
    for iz in 0..=n {
        let vz = iz as f32 / n as f32;
        let z = -half + vz * (2.0 * half);
        for ix in 0..=n {
            let ux = ix as f32 / n as f32;
            let x = -half + ux * (2.0 * half);
            // Natural catenary sag away from the four corner poles.
            let sag = -0.32 * (ux * std::f32::consts::PI).sin() * (vz * std::f32::consts::PI).sin();
            positions.push([x, sag, z]);
            normals.push([0., 1., 0.]);
            uvs.push([ux * 3., vz * 3.]);
            let patch = ((ix * 7 + iz * 13) % 4) as u8;
            let col = match patch {
                0 => [0.24, 0.30, 0.16, 0.84], // dark woodland green
                1 => [0.34, 0.38, 0.21, 0.78], // olive drab
                2 => [0.38, 0.32, 0.20, 0.82], // dry bark brown
                _ => [0.46, 0.43, 0.28, 0.74], // khaki/tan mesh gap
            };
            colors.push(col);
        }
    }
    let mut indices = Vec::with_capacity(n * n * 6);
    for iz in 0..n {
        for ix in 0..n {
            let a = (iz * (n + 1) + ix) as u32;
            let b = a + 1;
            let c = a + (n + 1) as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

#[test]
fn river_and_waterfall_textures_flow_but_banks_and_spray_stay_still() {
    assert_eq!(flow_speed("mp01_waterfall_lighter.rsb"), Some(0.6));
    assert_eq!(flow_speed("mp01_waterfall_thinner.rsb"), Some(0.6));
    assert_eq!(flow_speed("mp01_river2.rsb"), Some(0.2));
    assert_eq!(flow_speed("MP01_RIVER_NOBLEND.rsb"), Some(0.2));
    for still in [
        "mp01_riverside.rsb",
        "mp01_waterfall_foam01.rsb",
        "waterfall_spray01.rsb",
        "mp01_rocks_dirty.rsb",
    ] {
        assert_eq!(flow_speed(still), None, "{still}");
    }
}

#[test]
fn octahedral_fir_views_round_trip_across_both_hemispheres() {
    for frame in 0..GRID * GRID {
        let view = fir_view(frame);
        assert_eq!(fir_frame(view * 70.), frame);
    }
    for axis in [
        Vec3::X,
        Vec3::Y,
        Vec3::Z,
        Vec3::NEG_X,
        Vec3::NEG_Y,
        Vec3::NEG_Z,
    ] {
        assert!(fir_view(fir_frame(axis)).dot(axis) > 0.99);
    }
}

#[test]
fn trees_switch_impostor_views_without_changing_distance_tier() {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<Image>>()
        .add_systems(Update, tree_lods);
    let world = app.world_mut();
    let camera = world
        .spawn((Camera3d::default(), Transform::from_xyz(0., 10., 80.)))
        .id();
    let mut tree = Entity::PLACEHOLDER;
    world.commands().spawn_empty().with_children(|children| {
        tree = spawn_tree_lods(
            children,
            Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
            Some(&default()),
            &default(),
        )
        .id();
    });
    world.flush();
    app.update();
    let lod = app.world().get::<TreeLod>(tree).unwrap();
    let far = lod.levels[2].unwrap();
    assert_eq!(lod.shown, 2);
    assert!(fir_view(lod.frame.unwrap()).dot(Vec3::NEG_X) > 0.98);
    let card = app.world().get::<Mesh3d>(far).unwrap().clone();
    assert_eq!(
        app.world()
            .resource::<Assets<Mesh>>()
            .get(&card.0)
            .unwrap()
            .count_vertices(),
        4
    );
    assert!(
        app.world()
            .get::<bevy::light::NotShadowCaster>(far)
            .is_some()
    );
    app.world_mut()
        .get_mut::<Transform>(camera)
        .unwrap()
        .translation = vec3(0., 80., 5.);
    app.update();
    assert_ne!(app.world().get::<Mesh3d>(far).unwrap().0, card.0);
    app.world_mut()
        .get_mut::<Transform>(camera)
        .unwrap()
        .translation = Vec3::Z * 20.;
    app.update();
    assert_eq!(
        app.world().get::<Visibility>(far),
        Some(&Visibility::Hidden)
    );
    assert_eq!(app.world().get::<TreeLod>(tree).unwrap().shown, 0);
}

#[test]
fn trees_behind_the_menu_keep_the_tier_of_the_flythrough_view() {
    use super::main_menu::{MainMenu, backdrop};
    // The player's view is placed first and the menu flythrough replaces it.
    fn player_view(p: Res<Player>, mut camera: Single<&mut Transform, With<Camera3d>>) {
        **camera = Transform::from_translation(p.eye());
    }
    // Registered before and after the camera, so that the schedule's order
    // rather than the order of registration decides which view it sees.
    for detail_first in [true, false] {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Detail>()
            .init_resource::<AntiAliasing>()
            .insert_resource(HiddenScenery { cull: false })
            .init_resource::<settings::Settings>()
            .init_resource::<Time>()
            .insert_resource(MainMenu { open: true })
            .insert_resource(Player::default())
            .insert_resource(Range::default());
        if detail_first {
            add_view_detail(&mut app);
        }
        app.add_systems(Update, (player_view, backdrop).chain().in_set(PlaceCamera));
        if !detail_first {
            add_view_detail(&mut app);
        }
        let world = app.world_mut();
        world.spawn((
            Camera3d::default(),
            bevy::render::view::ColorGrading::default(),
            Transform::default(),
            Projection::Perspective(PerspectiveProjection {
                fov: 1.05,
                ..default()
            }),
        ));
        // 45 m from the player, a standard fir shows its distant model;
        // from the flythrough, 24 m behind and above him, it is an impostor.
        let mut tree = Entity::PLACEHOLDER;
        world.commands().spawn_empty().with_children(|children| {
            tree = spawn_tree_lods(
                children,
                Transform::from_xyz(0., 0., -45.),
                Some(&default()),
                &default(),
            )
            .id();
        });
        world.flush();
        for frame in 0..8 {
            app.update();
            let lod = app.world().get::<TreeLod>(tree).unwrap();
            assert_eq!(
                lod.shown, 2,
                "frame {frame} (detail first: {detail_first}) follows the player's eye"
            );
            assert_eq!(
                app.world().get::<Visibility>(lod.levels[2].unwrap()),
                Some(&Visibility::Inherited)
            );
        }
    }
}

#[test]
fn a_large_tree_stays_three_dimensional_as_far_as_it_looks_near() {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<Image>>()
        .add_systems(Update, tree_lods);
    let world = app.world_mut();
    // 58 m away, as on Castle: a standard fir would be an impostor here.
    world.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: 1.05,
            ..default()
        }),
        Transform::from_xyz(0., 2., 58.),
    ));
    let (mut big, mut small) = (Entity::PLACEHOLDER, Entity::PLACEHOLDER);
    world.commands().spawn_empty().with_children(|children| {
        big = spawn_tree_lods(
            children,
            Transform::from_scale(Vec3::splat(2.56)),
            Some(&default()),
            &default(),
        )
        .id();
        small = spawn_tree_lods(
            children,
            Transform::from_scale(Vec3::splat(0.4)),
            Some(&default()),
            &default(),
        )
        .id();
    });
    world.flush();
    app.update();
    // The 2.56× tree looks about 23 m away. It keeps a 3D model instead of a
    // flat card, but not the costly near model beyond that model's range.
    assert_eq!(app.world().get::<TreeLod>(big).unwrap().shown, 1);
    // Like the impostor it replaces there, it casts no shadow.
    assert!(app.world().get::<TreeLod>(big).unwrap().shadowless);
    // A smaller tree keeps the standard switch distances, not earlier ones.
    assert_eq!(app.world().get::<TreeLod>(small).unwrap().shown, 2);
}

#[test]
fn optics_restore_the_tree_tier_for_the_apparent_distance() {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<Image>>()
        .add_systems(Update, tree_lods);
    let world = app.world_mut();
    // 120 m away: an impostor at the normal field of view.
    let camera = world
        .spawn((Camera3d::default(), Transform::from_xyz(0., 2., 120.)))
        .id();
    let mut tree = Entity::PLACEHOLDER;
    world.commands().spawn_empty().with_children(|children| {
        tree = spawn_tree_lods(children, Transform::default(), Some(&default()), &default()).id();
    });
    world.flush();
    let zoom = |app: &mut App, fov: f32| {
        *app.world_mut().get_mut::<Projection>(camera).unwrap() =
            Projection::Perspective(PerspectiveProjection { fov, ..default() });
        app.update();
        app.world().get::<TreeLod>(tree).unwrap().shown
    };
    assert_eq!(zoom(&mut app, 1.05), 2);
    // About 4.5×: the tree looks 27 m away and gets the near model back.
    let scope = 2. * ((1.05_f32 * 0.5).tan() / 4.5).atan();
    assert_eq!(zoom(&mut app, scope), 0);
    let levels = app.world().get::<TreeLod>(tree).unwrap().levels;
    assert_eq!(
        app.world().get::<Visibility>(levels[0].unwrap()),
        Some(&Visibility::Inherited)
    );
    // Lowering the optic returns the impostor.
    assert_eq!(zoom(&mut app, 1.05), 2);
}

#[test]
fn trees_switch_models_by_distance_without_flickering_at_a_boundary() {
    assert_eq!(tree_level(5., 0, 1.), 0);
    assert_eq!(tree_level(40., 0, 1.), 1);
    assert_eq!(tree_level(90., 0, 1.), 2, "a far spawn skips straight out");
    assert_eq!(tree_level(NEAR_TREE + 1., 0, 1.), 0, "inside the margin");
    assert_eq!(tree_level(NEAR_TREE - 1., 1, 1.), 1, "inside the margin");
    assert_eq!(tree_level(SHADOWED_TREE - 1., 2, 1.), 2);
    assert_eq!(tree_level(10., 2, 1.), 0);
}

#[test]
fn every_preset_keeps_the_full_shadow_range() {
    for preset in Detail::ALL {
        let config = cascade_config(preset, false);
        let cascades = if preset == Detail::High { 4 } else { 3 };
        assert_eq!(config.bounds.len(), cascades, "{preset:?}");
        assert!((config.bounds.last().unwrap() - 140.).abs() < 0.01);
        let reduced = cascade_config(preset, true);
        assert!((reduced.bounds.last().unwrap() - 90.).abs() < 0.01);
    }
    assert_eq!(shadow_map_size(Detail::High), SHADOW_MAP_SIZE);
    assert_eq!(shadow_map_size(Detail::Balanced), SHADOW_MAP_SIZE / 2);
    assert_eq!(shadow_map_size(Detail::Performance), SHADOW_MAP_SIZE / 2);
}

#[test]
fn shadow_cascades_and_contact_bias_ground_near_boots_and_reduce_distant_popping() {
    let cfg = cascade_config(Detail::High, false);
    assert_eq!(cfg.bounds.len(), 4);
    assert!(
        cfg.bounds[0] <= 9.0,
        "near cascade should stay tight for boots/props: {:?}",
        cfg.bounds
    );
    assert!(
        cfg.bounds[3] >= 125.0,
        "far cascade should cover Range/Embassy trees: {:?}",
        cfg.bounds
    );
    assert!(
        cfg.overlap_proportion >= 0.25,
        "overlap should prevent cascade popping"
    );
    const { assert!(SHADOW_MAP_SIZE >= 4096) };
    const {
        assert!(
            SHADOW_NORMAL_BIAS < 1.2,
            "normal bias should stay tight to prevent peter-panning boots"
        )
    };
    assert_eq!(WORLD_MSAA, Msaa::Sample4);
    const { assert!(TEXTURE_ANISOTROPY >= 8) };
}

/// The `StandardMaterial` Bevy builds for a glTF material. A bare material
/// label loads the format-neutral `GltfMaterial` instead.
pub(crate) fn gltf_standard_material(
    path: impl Into<bevy::asset::AssetPath<'static>>,
    index: usize,
) -> bevy::asset::AssetPath<'static> {
    let label = GltfAssetLabel::Material {
        index,
        is_scale_inverted: false,
    };
    path.into().with_label(format!("{label}/std"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embassy_lawn_bounces_the_texture_instead_of_the_green_map_marker() {
        let map = Level::Embassy.build();
        let lawn = map.0.iter().find(|s| striped_lawn(&map, s)).unwrap();
        let reflected = surface_albedo(&map, lawn);
        assert!(reflected.y > reflected.x && reflected.y < 2. * reflected.x);
        let wall = map.0.iter().find(|s| s.name == "stone").unwrap();
        assert_eq!(
            surface_albedo(&map, wall),
            color(wall.color).to_linear().to_vec3()
        );
    }

    /// A town linden (#942) has a stout bole and a full, rounded crown: many
    /// more leaf sprays than a birch, reaching out to a wide dome.
    #[test]
    fn lindens_carry_a_full_crown_on_a_stout_bole() {
        let points = |mesh: &Mesh| -> Vec<Vec3> {
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
                .iter()
                .map(|&p| Vec3::from_array(p))
                .collect()
        };
        let (birch_trunk, birch_crown) = build_broadleaf_meshes(false);
        let (linden_trunk, linden_crown) = build_broadleaf_meshes(true);
        let (birch, linden) = (points(&birch_crown), points(&linden_crown));
        assert!(
            linden.len() > 2 * birch.len(),
            "{} vs {}",
            linden.len(),
            birch.len()
        );
        let spread = |p: &[Vec3]| p.iter().map(|v| v.xz().length()).fold(0f32, f32::max);
        assert!(
            spread(&linden) > 2.2,
            "crown only {} m wide",
            spread(&linden)
        );
        // Leaves high and low on every side: no quarter of the crown is bare.
        for q in 0..4 {
            let side = linden
                .iter()
                .filter(|v| {
                    v.y > 4.
                        && ((v.z.atan2(v.x) / std::f32::consts::FRAC_PI_2).floor() as i32)
                            .rem_euclid(4)
                            == q
                })
                .count();
            assert!(
                side > linden.len() / 8,
                "quarter {q} has {side} leaf corners"
            );
        }
        let foot = |p: &[Vec3]| {
            p.iter()
                .filter(|v| v.y < 0.01)
                .map(|v| v.xz().length())
                .fold(0f32, f32::max)
        };
        let (birch_foot, linden_foot) = (foot(&points(&birch_trunk)), foot(&points(&linden_trunk)));
        assert!(
            linden_foot > 1.5 * birch_foot,
            "bole {linden_foot} vs {birch_foot}"
        );
    }

    /// Bamboo culms repeat their internode along the stalk (#767), near and
    /// far, so the nodes neither stretch nor vanish with distance.
    #[test]
    fn textured_cylinders_repeat_along_their_length_at_both_levels_of_detail() {
        let mut meshes = Assets::<Mesh>::default();
        let plain = (
            meshes.add(Cylinder::new(0.5, 1.)),
            meshes.add(Cylinder::new(0.5, 1.).mesh().resolution(10)),
        );
        let mut cache = std::collections::HashMap::new();
        let v_range = |meshes: &Assets<Mesh>, handle: &Handle<Mesh>| {
            let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) =
                meshes.get(handle).unwrap().attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!("cylinder UVs");
            };
            let (lo, hi) = uv.iter().fold((f32::MAX, f32::MIN), |(lo, hi), [_, v]| {
                (lo.min(*v), hi.max(*v))
            });
            hi - lo
        };
        let culm = cylinder_levels(
            Some([1., 24., 1.]),
            (&plain.0, &plain.1),
            &mut cache,
            &mut meshes,
        );
        assert!((v_range(&meshes, &culm.0) - 24.).abs() < 1e-3);
        assert!((v_range(&meshes, &culm.1) - 24.).abs() < 1e-3);
        // Stalks with the same repeats share meshes; untextured ones keep
        // the plain cylinder.
        let again = cylinder_levels(
            Some([1., 24., 1.]),
            (&plain.0, &plain.1),
            &mut cache,
            &mut meshes,
        );
        assert_eq!(again, culm);
        let untextured = cylinder_levels(None, (&plain.0, &plain.1), &mut cache, &mut meshes);
        assert_eq!(untextured, plain);
        assert!(v_range(&meshes, &plain.0) <= 1.);
    }

    #[test]
    fn loading_a_second_scene_keeps_fir_mips_and_surface_detail() {
        use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
        let mut world = World::new();
        world.init_resource::<foliage::ProcessedFoliage>();
        world.init_resource::<texture_stream::Stream>();
        world.init_resource::<surfaces::SurfaceMaps>();
        world.init_resource::<Messages<AssetEvent<Image>>>();
        world.init_resource::<Messages<AssetEvent<StandardMaterial>>>();
        world.insert_resource(SkyTexture {
            fallback: default(),
            active: default(),
        });

        let image = Image::new_fill(
            Extent3d {
                width: 64,
                height: 64,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &[32, 96, 38, 255],
            TextureFormat::Rgba8UnormSrgb,
            default(),
        );
        let images = Assets::<Image>::default();
        let texture = images.reserve_handle();
        let needles = StandardMaterial {
            base_color_texture: Some(texture.clone()),
            alpha_mode: AlphaMode::Mask(0.5),
            ..default()
        };
        let cloth = StandardMaterial {
            perceptual_roughness: 0.9,
            ..default()
        };
        let mats = Assets::<StandardMaterial>::default();
        let canopy = mats.reserve_handle();
        let kit = mats.reserve_handle();
        world.insert_resource(images);
        world.insert_resource(mats);
        let mut schedule = Schedule::default();
        schedule.add_systems((foliage::enhance_foliage, surfaces::enhance_surfaces).chain());
        // Loading two scenes from the same GLB can replace all three assets
        // under the original handles, one frame after the first load.
        // The third event replaces only the image.
        for load in 1..=3 {
            world
                .resource_mut::<Assets<Image>>()
                .insert(texture.id(), image.clone())
                .unwrap();
            world.write_message(AssetEvent::LoadedWithDependencies { id: texture.id() });
            if load != 3 {
                for (handle, mat) in [(&canopy, &needles), (&kit, &cloth)] {
                    world
                        .resource_mut::<Assets<StandardMaterial>>()
                        .insert(handle.id(), mat.clone())
                        .unwrap();
                    world.write_message(AssetEvent::LoadedWithDependencies { id: handle.id() });
                    world.write_message(AssetEvent::Modified { id: handle.id() });
                }
            }
            schedule.run(&mut world);
            let filtered = world.resource::<Assets<Image>>().get(&texture).unwrap();
            assert_eq!(
                filtered.texture_descriptor.mip_level_count, 7,
                "load {load}"
            );
            let materials = world.resource::<Assets<StandardMaterial>>();
            assert_eq!(
                materials.get(&canopy).unwrap().alpha_mode,
                AlphaMode::Mask(0.18)
            );
            assert!(materials.get(&kit).unwrap().normal_map_texture.is_some());
        }

        world.clear_trackers();
        world.write_message(AssetEvent::Modified { id: texture.id() });
        world.write_message(AssetEvent::Modified { id: canopy.id() });
        schedule.run(&mut world);
        assert!(!world.is_resource_changed::<Assets<Image>>());
        assert!(!world.is_resource_changed::<Assets<StandardMaterial>>());
    }

    #[test]
    fn embassy_models_have_their_bundled_scenes_and_bakery_stock() {
        use crate::sim::maps::{Model, fixture};
        let scene = fixture(Level::Embassy);
        let mut files = std::collections::BTreeSet::new();
        for model in &scene.models {
            let path = model.name.file();
            if !path.starts_with("embassy-") || !files.insert(path) {
                continue;
            }
            let glb = gltf::Gltf::open(format!("assets/{path}")).unwrap();
            let nodes = glb.scenes().next().unwrap().nodes();
            assert!(
                nodes.clone().next().is_some() && glb.blob.is_some(),
                "{path}"
            );
            // The original trim repeated an entire side of both piers.
            // Compare positions, since each copy had its own vertex indices.
            // Keep opposite windings, used for two-sided petals and cloth.
            for mesh in glb.meshes() {
                let mut faces = std::collections::HashSet::new();
                for part in mesh.primitives() {
                    let reader = part.reader(|_| glb.blob.as_deref());
                    let points: Vec<_> = reader
                        .read_positions()
                        .unwrap()
                        .map(|p| p.map(f32::to_bits))
                        .collect();
                    let indices: Vec<_> = reader.read_indices().unwrap().into_u32().collect();
                    let (faces_of_part, remainder) = indices.as_chunks::<3>();
                    assert!(remainder.is_empty());
                    for tri in faces_of_part {
                        let [a, b, c] = tri.map(|i| points[i as usize]);
                        let key = [a, b, c].min([b, c, a]).min([c, a, b]);
                        assert!(
                            faces.insert(key),
                            "duplicate face in {path}, mesh {}",
                            mesh.index()
                        );
                    }
                }
            }
            if model.name == Model::BreadDisplay {
                // Seventeen loaves in the window; the bakery model stocks the
                // shop. The scores are part of each mesh.
                let mut trays = [0; 3];
                for node in nodes {
                    let [x, y, z] = node.transform().decomposed().0;
                    let pos = Vec3::from_array(model.pos) + Vec3::new(x, y, z);
                    if (8.5..8.8).contains(&pos.z) {
                        let row = ((pos.y - 1.) / 0.365).round() as usize;
                        trays[row] += 1;
                    }
                }
                assert_eq!(trays, [6, 7, 4]);
            }
        }
        assert!(files.contains(Model::BreadDisplay.file()));
    }

    /// The city has no collision, so none of it may stand where players walk.
    #[test]
    fn embassy_city_stands_clear_of_the_playable_map() {
        use crate::sim::maps::{Model, fixture};
        let map = fixture(Level::Embassy);
        let city = map.models.iter().find(|m| m.name == Model::City).unwrap();
        assert_eq!((city.pos, city.scale), ([0.; 3], [1.; 3]));
        let glb = gltf::Gltf::open(format!("assets/{}", Model::City.file())).unwrap();
        for part in glb.meshes().flat_map(|mesh| mesh.primitives()) {
            let reader = part.reader(|_| glb.blob.as_deref());
            for [x, _, z] in reader.read_positions().unwrap() {
                assert!(
                    x.abs() > 54.9 || !(-69.9..46.9).contains(&z),
                    "the city reaches into the map at ({x}, {z})"
                );
            }
        }
    }

    /// Each turned noughts-and-crosses block is drawn where its collision box
    /// is, at the same angle, and fills it (#813).
    #[test]
    fn temple_cherry_wood_roots_each_tree_in_the_ground_under_its_trunk() {
        use crate::sim::maps::{MapFile, Model};
        let bytes = std::fs::read("assets/maps/temple.map.json").unwrap();
        let map: MapFile = serde_json::from_slice(&bytes).unwrap();
        let glb = gltf::Gltf::open(format!("assets/{}", Model::CherryWood.file())).unwrap();
        let (mut trees, mut logs) = (0, 0);
        for node in glb.scenes().next().unwrap().nodes() {
            // Fallen logs share the bark: one tapered tube lying on the moss.
            let log = node.name().is_some_and(|n| n.starts_with("Log"));
            if log {
                logs += 1;
            } else {
                trees += 1;
            }
            let (t, _, _) = node.transform().decomposed();
            let foot = Vec3::from_array(t);
            // Every rooted tree still has its bullet-stopping trunk box.
            assert!(
                map.solids.iter().any(|s| s.name == "trunk"
                    && Vec2::new(s.pos[0] - foot.x, s.pos[2] - foot.z).length() < 0.05),
                "no trunk at {foot}"
            );
            let mut lo = Vec3::MAX;
            let mut hi = Vec3::MIN;
            let mut vertices = 0;
            let (mut outwards, mut inwards) = (0., 0.);
            for part in node.mesh().unwrap().primitives() {
                // The bark's detail map ships inside the model.
                let bark = part
                    .material()
                    .pbr_metallic_roughness()
                    .base_color_texture()
                    .expect("bark detail map");
                assert!(matches!(
                    bark.texture().source().source(),
                    gltf::image::Source::View { .. }
                ));
                assert!(!part.material().double_sided());
                let reader = part.reader(|_| glb.blob.as_deref());
                assert!(reader.read_colors(0).is_some(), "vertex-coloured bark");
                let points: Vec<Vec3> = reader
                    .read_positions()
                    .unwrap()
                    .map(Vec3::from_array)
                    .collect();
                for &p in &points {
                    lo = lo.min(p);
                    hi = hi.max(p);
                    vertices += 1;
                }
                // The faces wind outwards, along their normals: inward
                // faces are culled and the bark shows its lit inside. Only
                // small creases on the inside of tight bends fold over.
                let normals: Vec<Vec3> = reader
                    .read_normals()
                    .unwrap()
                    .map(Vec3::from_array)
                    .collect();
                let indices: Vec<u32> = reader.read_indices().unwrap().into_u32().collect();
                for face in indices.chunks(3) {
                    let [a, b, c] = [0, 1, 2].map(|i| face[i] as usize);
                    let wound = (points[b] - points[a]).cross(points[c] - points[a]);
                    let normal = normals[a] + normals[b] + normals[c];
                    if wound.dot(normal) < 0. {
                        inwards += wound.length();
                    } else {
                        outwards += wound.length();
                    }
                }
            }
            assert!(inwards < 0.05 * outwards, "{foot}: the bark winds inwards");
            if log {
                // Low enough to vault, and a smooth tube along its length.
                assert!(
                    hi.y < 0.9 && lo.y > -0.3,
                    "{foot}: log from {} to {}",
                    lo.y,
                    hi.y
                );
                assert!(
                    hi.x - lo.x > 3. || hi.z - lo.z > 3.,
                    "{foot}: a log, not a stump"
                );
                assert!(vertices > 150, "{foot}: {vertices} vertices");
                continue;
            }
            // Rooted below the moss, so no seam shows at the foot, and as tall
            // as the trunk and its spreading limbs.
            assert!(lo.y < -0.2, "{foot}: foot at {}", lo.y);
            assert!(hi.y > 2.5, "{foot}: crown at {}", hi.y);
            // A smooth, many-sided tube rather than a handful of boxes.
            assert!(vertices > 800, "{foot}: {vertices} vertices");
        }
        assert_eq!(trees, 16);
        assert!(logs >= 10, "{logs} logs");
    }

    #[test]
    fn embassy_noughts_and_crosses_blocks_are_drawn_where_they_collide() {
        use crate::sim::maps::{Model, fixture};
        let map = fixture(Level::Embassy);
        let model = map
            .models
            .iter()
            .find(|m| m.name == Model::Playground)
            .unwrap();
        let base = Transform::from_translation(Vec3::from_array(model.pos))
            .with_rotation(Quat::from_array(model.rot));
        let glb = gltf::Gltf::open(format!("assets/{}", Model::Playground.file())).unwrap();
        let mut blocks = 0;
        for node in glb.scenes().next().unwrap().nodes() {
            if !node.name().unwrap_or_default().contains(" block ") {
                continue;
            }
            blocks += 1;
            let (t, r, _) = node.transform().decomposed();
            let pose = base
                * Transform::from_translation(Vec3::from_array(t))
                    .with_rotation(Quat::from_array(r));
            let solid = map
                .solids
                .iter()
                .find(|s| {
                    // The middle column shares its centre with the axle.
                    Vec3::from_array(s.pos).distance(pose.translation) < 0.01 && s.size[1] > 0.3
                })
                .expect("a collision box at each block");
            let turn = Quat::from_array(solid.rot);
            assert!(turn.dot(pose.rotation).abs() > 0.9999, "{:?}", node.name());
            let half = Vec3::from_array(solid.size) * 0.5;
            let mut lo = Vec3::MAX;
            let mut hi = Vec3::MIN;
            for part in node.mesh().unwrap().primitives() {
                let reader = part.reader(|_| glb.blob.as_deref());
                for p in reader.read_positions().unwrap() {
                    let world = pose.transform_point(Vec3::from_array(p));
                    let local = turn.inverse() * (world - pose.translation);
                    lo = lo.min(local);
                    hi = hi.max(local);
                }
            }
            // The raised marks stand a little proud of the body's faces.
            let slack = Vec3::new(0.02, 0.002, 0.002);
            assert!(hi.cmple(half + slack).all() && lo.cmpge(-half - slack).all());
            assert!((hi - lo - 2. * half).abs().max_element() < 0.02 + 0.02);
        }
        assert_eq!(blocks, 9, "nine blocks on the board");
    }

    #[test]
    fn distant_curves_hold_their_level_until_zoomed_in() {
        let detail = MeshDetail {
            near: default(),
            far: default(),
            switch_distance: 20.,
        };
        assert!(detail.distant(21. * 21., false));
        assert!(detail.distant(18. * 18., true));
        assert!(!detail.distant(18. * 18., false));
        let scope = Projection::Perspective(PerspectiveProjection {
            fov: 0.35,
            ..default()
        });
        assert!(!detail.distant((21. * distance_scale(&scope)).powi(2), true));
    }

    #[test]
    fn distant_privet_restores_fine_leaves_in_a_scope_and_on_preset_change() {
        let meshes = Assets::<Mesh>::default();
        let detail = MeshDetail {
            near: meshes.reserve_handle(),
            far: meshes.reserve_handle(),
            switch_distance: 35.,
        };
        let plant = DistantPrivet {
            mesh: meshes.reserve_handle(),
            scale: 1.,
            full: default(),
            single_pass: default(),
        };
        let level = |distance: f32, current: &Handle<Mesh>| {
            detail.at_distance(distance.powi(2), current, Some(&plant))
        };
        assert_eq!(level(25., &detail.near), &detail.far);
        assert_eq!(level(45., &detail.far), &plant.mesh);
        assert_eq!(level(39., &plant.mesh), &plant.mesh);
        assert_eq!(level(32., &plant.mesh), &detail.far);
        let scope = Projection::Perspective(PerspectiveProjection {
            fov: 0.3,
            ..default()
        });
        assert_eq!(
            level(45. * distance_scale(&scope), &plant.mesh),
            &detail.near
        );
        assert_eq!(
            detail.at_distance(45. * 45., &plant.mesh, None),
            &detail.far
        );
    }

    #[test]
    fn distant_privet_restores_the_prepass_for_zoom_taa_and_occlusion() {
        let mut app = App::new();
        let mut meshes = Assets::<Mesh>::default();
        let detail = MeshDetail {
            near: meshes.add(Cuboid::default()),
            far: meshes.add(Cuboid::default()),
            switch_distance: 35.,
        };
        let plant = DistantPrivet {
            mesh: meshes.add(Cuboid::default()),
            scale: 1.,
            full: default(),
            single_pass: default(),
        };
        app.insert_resource(meshes)
            .insert_resource(Detail::Balanced)
            .insert_resource(settings::Settings::fresh())
            .init_resource::<AntiAliasing>()
            .init_resource::<HiddenScenery>()
            .add_systems(Update, mesh_details);
        let camera = app.world_mut().spawn(Camera3d::default()).id();
        let shrub = app
            .world_mut()
            .spawn((
                Mesh3d(detail.near.clone()),
                MeshMaterial3d(plant.full.clone()),
                Transform::from_xyz(0., 0., -45.),
                plant,
                detail,
            ))
            .id();
        let check = |app: &mut App, single_pass| {
            app.update();
            let entity = app.world().entity(shrub);
            assert_eq!(
                entity.contains::<MeshMaterial3d<foliage::FarHedge>>(),
                single_pass
            );
            assert_ne!(
                entity.contains::<MeshMaterial3d<foliage::Hedge>>(),
                single_pass
            );
        };
        check(&mut app, true);
        app.world_mut()
            .entity_mut(camera)
            .insert(Projection::Perspective(PerspectiveProjection {
                fov: 0.3,
                ..default()
            }));
        check(&mut app, false);
        app.world_mut()
            .entity_mut(camera)
            .insert(Projection::default());
        check(&mut app, true);
        app.insert_resource(AntiAliasing::Taa);
        check(&mut app, false);
        app.insert_resource(AntiAliasing::Msaa);
        check(&mut app, true);
        app.insert_resource(HiddenScenery { cull: true });
        check(&mut app, false);
        app.insert_resource(HiddenScenery { cull: false });
        app.insert_resource(Detail::High);
        check(&mut app, false);
    }

    #[test]
    fn warmup_meshes_stay_behind_the_camera_and_no_light_or_draws_remain() {
        use bevy::camera::visibility::{NoFrustumCulling, VisibilityRange};
        use bevy::ecs::system::RunSystemOnce;
        use bevy::light::NotShadowCaster;

        let mut world = World::new();
        let mut meshes = Assets::default();
        let mut materials = Assets::default();
        let camera = world
            .commands()
            .spawn(Camera3d::default())
            .with_children(|cam| {
                warm_embassy(cam, &mut meshes, &mut materials);
                cam.spawn(warm_flash_shadows());
            })
            .id();
        world.flush();
        let samples = world.get::<Children>(camera).unwrap();
        assert_eq!(samples.len(), 4);
        let mut lights = 0;
        for id in samples.iter() {
            let sample = world.entity(id);
            if let Some(light) = sample.get::<PointLight>() {
                assert_eq!(light.intensity, 0.);
                assert!(light.shadow_maps_enabled);
                lights += 1;
                continue;
            }
            assert!(sample.contains::<NoFrustumCulling>());
            assert!(sample.contains::<NotShadowCaster>());
            assert!(sample.get::<Transform>().unwrap().translation.z > 0.);
            let mesh = meshes.get(&sample.get::<Mesh3d>().unwrap().0).unwrap();
            let material = materials
                .get(&sample.get::<MeshMaterial3d<StandardMaterial>>().unwrap().0)
                .unwrap();
            if sample.contains::<VisibilityRange>() {
                assert!(mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR));
                assert_eq!(material.alpha_mode, AlphaMode::Blend);
            } else {
                assert!(material.normal_map_texture.is_some());
                assert_eq!(
                    mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT),
                    material.cull_mode.is_some()
                );
            }
        }
        assert_eq!(lights, 1);
        for _ in 0..8 {
            world.run_system_once(finish_warmup).unwrap();
        }
        assert!(world.get::<Children>(camera).is_none());
    }

    #[test]
    fn taa_replaces_msaa_on_the_world_camera_and_switching_back_stops_the_jitter() {
        use bevy::core_pipeline::prepass::MotionVectorPrepass;
        use bevy::ecs::system::RunSystemOnce;
        use bevy::render::camera::TemporalJitter;
        let mut world = World::new();
        let camera = world.spawn((Camera3d::default(), WORLD_MSAA)).id();
        world.insert_resource(AntiAliasing::Msaa);
        world.run_system_once(apply_anti_aliasing).unwrap();
        assert_eq!(world.get::<Msaa>(camera), Some(&WORLD_MSAA));
        assert!(world.get::<TemporalAntiAliasing>(camera).is_none());

        world.insert_resource(AntiAliasing::Taa);
        world.run_system_once(apply_anti_aliasing).unwrap();
        assert_eq!(world.get::<Msaa>(camera), Some(&Msaa::Off));
        assert!(world.get::<TemporalAntiAliasing>(camera).is_some());
        assert!(world.get::<TemporalJitter>(camera).is_some());
        assert!(world.get::<MotionVectorPrepass>(camera).is_some());

        world.insert_resource(AntiAliasing::Msaa);
        world.run_system_once(apply_anti_aliasing).unwrap();
        assert_eq!(world.get::<Msaa>(camera), Some(&WORLD_MSAA));
        assert!(world.get::<TemporalAntiAliasing>(camera).is_none());
        assert!(world.get::<TemporalJitter>(camera).is_none());
        assert!(world.get::<MotionVectorPrepass>(camera).is_none());
    }

    #[test]
    fn occlusion_culling_is_opt_in_and_keeps_its_depth_prepass_when_taa_is_switched_off() {
        use bevy::ecs::schedule::Schedule;
        let mut world = World::new();
        let camera = world.spawn((Camera3d::default(), WORLD_MSAA)).id();
        let mut frame = Schedule::default();
        frame.add_systems((apply_anti_aliasing, apply_occlusion_culling).chain());
        world.insert_resource(AntiAliasing::Msaa);
        world.insert_resource(HiddenScenery::default());
        frame.run(&mut world);
        assert!(world.get::<OcclusionCulling>(camera).is_none());
        assert!(world.get::<DepthPrepass>(camera).is_none());

        world.insert_resource(HiddenScenery { cull: true });
        frame.run(&mut world);
        assert!(world.get::<OcclusionCulling>(camera).is_some());
        assert!(world.get::<DepthPrepass>(camera).is_some());
        assert_eq!(world.get::<Msaa>(camera), Some(&WORLD_MSAA));

        // Leaving TAA strips the shared depth prepass; culling restores it.
        world.insert_resource(AntiAliasing::Taa);
        frame.run(&mut world);
        world.insert_resource(AntiAliasing::Msaa);
        frame.run(&mut world);
        assert!(world.get::<TemporalAntiAliasing>(camera).is_none());
        assert!(world.get::<OcclusionCulling>(camera).is_some());
        assert!(world.get::<DepthPrepass>(camera).is_some());
    }

    fn check_embassy_ladders(map: &Range, world: &mut World) {
        // spawn_map returned before its ladder loop on every map but Range,
        // so Embassy's ladder could be climbed but was never drawn (#193).
        let expected: Vec<Transform> = map
            .5
            .ladders
            .iter()
            .flat_map(ladder_parts)
            .map(|(t, _)| t)
            .collect();
        assert!(!expected.is_empty());
        let drawn: Vec<Transform> = world.query::<&Transform>().iter(world).copied().collect();
        for part in &expected {
            assert!(drawn.contains(part), "ladder part {part:?} is not drawn");
        }
    }

    #[test]
    fn embassy_ladder_is_drawn_clear_of_the_wall_where_it_is_climbed() {
        // The Embassy ladder could be climbed but was never drawn (#193).
        let map = Level::Embassy.build();
        let ladder = map
            .5
            .ladders
            .iter()
            .find(|ladder| ladder.height > 7.)
            .expect("Embassy rooftop ladder");
        let parts = ladder_parts(ladder);
        let rungs = (ladder.height / 0.32).floor() as usize;
        assert_eq!(parts.len(), 2 + rungs + 6 + 4);
        let out = Vec3::new(ladder.normal.x, 0., ladder.normal.y);
        let right = Vec3::Y.cross(out);

        // The rails run from the ground past the top step-off.
        let rails: Vec<_> = parts
            .iter()
            .filter(|(pose, rgb)| *rgb == 0x30342f && pose.scale.y > ladder.height)
            .collect();
        assert_eq!(rails.len(), 2);
        for (pose, _) in &rails {
            assert!(pose.translation.y - pose.scale.y * 0.5 <= ladder.base.y + 0.01);
            assert!(pose.translation.y + pose.scale.y * 0.5 >= ladder.base.y + ladder.height);
        }
        // A player is on the ladder exactly between the drawn rails.
        let climb = ladder.base + out * 0.3 + Vec3::Y * 0.1;
        assert!(map.active_ladder(climb).is_some());
        let sides: Vec<f32> = rails
            .iter()
            .map(|(pose, _)| (pose.translation - climb).dot(right))
            .collect();
        assert!(sides[0] * sides[1] < 0., "rails on both sides: {sides:?}");

        // Rails and rungs stand in front of the facade, not inside it.
        for (pose, rgb) in &parts {
            if *rgb == 0x252928 {
                continue; // Brackets reach back to the wall.
            }
            if pose.translation.y - pose.scale.y * 0.5 >= ladder.base.y + ladder.height - 0.01 {
                continue; // The rail returns over the roof edge.
            }
            let gap = map
                .ray(pose.translation, -out, 2.)
                .map(|hit| hit.point.distance(pose.translation))
                .expect("the ladder stands against a wall");
            assert!(gap >= 0.3, "part {pose:?} sits {gap} m from the wall");
        }
    }

    /// A world with the map spawned the way the client does.
    fn spawned(map: &Range) -> World {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<super::super::instances::Instanced>()
            .init_asset::<super::super::variation::Varied>()
            .init_asset::<bevy::render::storage::ShaderBuffer>()
            .init_asset::<super::super::foliage::Hedge>()
            .init_asset::<super::super::foliage::FarHedge>()
            .init_asset::<Image>()
            .init_asset::<WorldAsset>()
            .init_asset::<bevy::gltf::Gltf>();
        let world = app.world_mut();
        world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
            world.resource_scope(|world, mut materials: Mut<Assets<StandardMaterial>>| {
                world.resource_scope(|world, mut images: Mut<Assets<Image>>| {
                    let assets = world.resource::<AssetServer>().clone();
                    let sky = images.add(Image::default());
                    let mut commands = world.commands();
                    commands
                        .spawn(Transform::default())
                        .with_children(|parent| {
                            spawn_map(
                                parent,
                                map,
                                &mut meshes,
                                &mut materials,
                                &mut images,
                                &assets,
                                &sky,
                            );
                        });
                });
            });
        });
        world.flush();
        std::mem::take(world)
    }

    #[test]
    fn texture_variation_preview_binds_the_embassy_brick_shader_without_changing_live_materials() {
        use super::super::variation::Varied;
        use crate::net::editing::{EditorSession, preview};
        let level = Level::Embassy;
        let file = crate::sim::maps::fixture(level);
        let map = file.to_range(level).unwrap();
        let session = EditorSession::from_map_file(level, Default::default(), file).unwrap();
        let patch = serde_json::from_value(serde_json::json!({
            "operation":{"kind":"texture_variation","rule":{"texture":"red_brick","stochastic":true}}
        })).unwrap();
        let draft = preview(
            &session,
            &map,
            &Player::default(),
            Vec3::Y,
            Vec3::NEG_Z,
            usize::MAX,
            &patch,
        )
        .unwrap();
        assert_eq!(map.5.texture_variations, session.file.texture_variations);
        let world = spawned(&draft);
        let materials = world.resource::<Assets<Varied>>();
        let brick = materials
            .iter()
            .map(|(_, m)| &m.base)
            .find(|m| {
                m.base_color_texture
                    .as_ref()
                    .and_then(|image| image.path())
                    .is_some_and(|path| path.path().ends_with("red_brick_03.jpg"))
            })
            .expect("variation bound to the Embassy red brick palette");
        assert_eq!(
            brick.stochastic_tiling,
            std::env::var("FC_ANTI_TILING").as_deref() != Ok("0")
        );
    }

    #[test]
    fn texture_variations_keep_repeats_and_share_a_finish() {
        use super::super::variation::Varied;
        use crate::sim::maps::{Decoration, DecorationMaterial, Shape, Texture, TextureVariation};
        let mut map = Range::default();
        map.5.texture_variations.push(TextureVariation {
            bricks: [4, 8],
            brick_color: 0.2,
            ..TextureVariation::new(Texture::Brick)
        });
        for x in [0., 4.] {
            map.5.decorations.push(Decoration {
                shape: Shape::Box,
                material: DecorationMaterial {
                    texture: Some(Texture::Brick),
                    color: 0xffffff,
                    roughness: 0.7,
                    metallic: 0.,
                    opacity: None,
                    emissive: None,
                },
                pos: [x, 1., 0.],
                rot: Quat::IDENTITY.to_array(),
                size: [4., 2., 0.2],
                texture_repeats: Some([3., 2., 1.]),
                sway: None,
            });
        }
        let mut world = spawned(&map);
        let walls: Vec<_> = world
            .query::<(
                &Mesh3d,
                &MeshMaterial3d<Varied>,
                &super::super::instances::Source,
            )>()
            .iter(&world)
            .map(|(mesh, mat, _)| (mesh.id(), mat.id()))
            .collect();
        assert_eq!(walls.len(), 2);
        assert_eq!(walls[0], walls[1]);
        let mesh = world.resource::<Assets<Mesh>>().get(walls[0].0).unwrap();
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) =
            mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("missing projected UVs")
        };
        assert!(uv.iter().flatten().any(|u| *u == 3.));
    }

    #[test]
    fn tiled_beams_share_geometry_and_keep_their_grain_and_tint() {
        use crate::sim::maps::{Decoration, DecorationMaterial, Shape, Texture};
        use bevy::{mesh::MeshTag, render::storage::ShaderBuffer};
        let mut map = Range::default();
        for (x, length, repeats, color) in [
            (0., 2., 1., 0xff0000),
            (1., 6., 3., 0x00ff00),
            (2., 6., 1., 0x0000ff),
        ] {
            map.5.decorations.push(Decoration {
                shape: Shape::Box,
                material: DecorationMaterial {
                    texture: Some(Texture::Wood),
                    color,
                    roughness: 0.7,
                    metallic: 0.,
                    opacity: None,
                    emissive: None,
                },
                pos: [x, 1., 0.],
                rot: Quat::IDENTITY.to_array(),
                size: [0.2, 0.2, length],
                texture_repeats: Some([0.1, 0.1, repeats]),
                sway: None,
            });
        }
        let mut world = spawned(&map);
        let mut beams: Vec<_> = world
            .query::<(
                &Transform,
                &Mesh3d,
                &MeshMaterial3d<instances::Instanced>,
                &MeshTag,
            )>()
            .iter(&world)
            .collect();
        beams.sort_by_key(|(pose, ..)| pose.translation.x as usize);
        assert_eq!(beams.len(), 3);
        let (_, mesh, material, _) = beams[0];
        assert!(beams.iter().all(|(_, m, ..)| *m == mesh));
        assert_eq!(beams[1].2.id(), material.id());
        assert_ne!(
            beams[2].2.id(),
            material.id(),
            "different metres per repeat need distinct relief scales"
        );
        let surface = world
            .resource::<Assets<instances::Instanced>>()
            .get(material.id())
            .unwrap();
        let data = world
            .resource::<Assets<ShaderBuffer>>()
            .get(&surface.extension.data)
            .unwrap()
            .cast_slice::<Vec4>()
            .unwrap();
        for ((pose, _, _, tag), prop) in beams.into_iter().zip(&map.5.decorations) {
            assert_eq!(pose.scale.to_array(), prop.size);
            assert_eq!(
                data[tag.value as usize].truncate().to_array(),
                prop.texture_repeats.unwrap()
            );
            assert_eq!(
                data[tag.value as usize + 1].to_array(),
                color(prop.material.color).to_linear().to_f32_array()
            );
        }
    }

    #[test]
    fn cracking_one_window_does_not_cloud_another_with_the_same_tint() {
        use crate::sim::{glass::State, maps::WindowData};
        let mut map = Range::default();
        for x in [0., 2.] {
            map.add_window(&WindowData {
                pos: [x, 1., 0.],
                rot: Quat::IDENTITY.to_array(),
                size: [1., 1., 0.02],
                color: 0x476677,
                health: 2,
                retention: 0.8,
            });
        }
        let mut world = spawned(&map);
        world.insert_resource(map);
        world.init_resource::<Player>();
        world.init_resource::<Controls>();
        let update = world.register_system(super::super::panes);
        let mut query = world.query::<(&WindowPane, &super::super::glazing::Glazing)>();
        let mut glass = |world: &mut World| {
            world.run_system(update).unwrap();
            let mut ids = [AssetId::default(); 2];
            for (pane, material) in query.iter(world) {
                ids[pane.index] = material.0.id();
            }
            ids
        };
        let [left, right] = glass(&mut world);
        assert_eq!(left, right);
        world.resource_mut::<Range>().5.panes[0].state = State::Cracked;
        let [cracked, other] = glass(&mut world);
        assert_ne!(cracked, left);
        assert_eq!(other, right);
        world.resource_mut::<Range>().5.panes[0].state = State::Whole;
        assert_eq!(glass(&mut world), [left, right]);
    }

    fn colour_file(material: &StandardMaterial) -> Option<String> {
        let path = material.base_color_texture.as_ref()?.path()?;
        Some(path.path().file_name()?.to_str()?.to_owned())
    }

    fn bundled_maps() -> Vec<(String, Range)> {
        let mut maps: Vec<(String, Range)> = [Level::Range, Level::Embassy]
            .into_iter()
            .map(|level| (format!("{level:?}"), level.build()))
            .collect();
        for slug in ["waldau", "oasis", "temple"] {
            let bytes = std::fs::read(format!("assets/maps/{slug}.map.json")).unwrap();
            let file: crate::sim::maps::MapFile = serde_json::from_slice(&bytes).unwrap();
            maps.push((slug.into(), file.to_range(Level::Castle).unwrap()));
        }
        maps
    }

    /// Every tiled surface a bundled map draws either has a depth map or
    /// is listed as flat, and each material with a depth map is handed to
    /// the parallax pass with the world period of its texture.
    #[test]
    fn every_relief_surface_on_the_bundled_maps_gets_its_depth_map() {
        // Build each scene once for all checks. The maps are independent.
        std::thread::scope(|scope| {
            for (name, map) in bundled_maps() {
                scope.spawn(move || check_scene(&name, &map));
            }
        });
    }

    fn check_scene(name: &str, map: &Range) {
        use super::super::parallax::{Surfaces, covered, has_relief};
        // Cut-outs, decals, sky and water are not tiled relief surfaces.
        let decor = [
            "sky.jpg",
            "caustics.jpg",
            "damask.jpg",
            "gallery.jpg",
            "bamboo.png",
            "bamboo-leaf.png",
            "cherry-spray.png",
            "cherry-trail.png",
            "geranium.png",
            "reed-bed.png",
            "date-leaf.png",
            "limewash.png",
            "casement.png",
            "shopfront.png",
            "rubble.png",
            "pantile.png",
        ];
        let mut missing = std::collections::BTreeSet::new();
        let mut world = spawned(map);
        if map.3 == Level::Embassy {
            check_embassy_ladders(map, &mut world);
        }
        if name == "temple" {
            // Stalks retain separate sway pivots and leaf children, while
            // both levels of detail are shared across heights and diameters.
            let mut stalks = world.query_filtered::<(&MeshDetail, &Children),
                (With<rustle::Rustle>, With<instances::Source>)>();
            let plants = map
                .5
                .decorations
                .iter()
                .filter(|p| p.shape == sim::maps::Shape::Culm)
                .count();
            assert_eq!(stalks.iter(&world).count(), plants);
            let variants: std::collections::HashSet<_> = stalks
                .iter(&world)
                .map(|(detail, leaves)| {
                    let leaf = world.get::<Mesh3d>(leaves[0]).unwrap();
                    (detail.near.id(), detail.far.id(), leaf.0.id())
                })
                .collect();
            assert_eq!(variants.len(), 6);
        }
        check_ground(name, &mut world);
        if name == "waldau" {
            // Neither the caustics nor the pool normal should tile the lake (#940).
            let lake = world
                .query_filtered::<&MeshMaterial3d<StandardMaterial>, With<super::super::lagoon::Lagoon>>()
                .single(&world)
                .expect("one continuous lake and river surface");
            let material = world
                .resource::<Assets<StandardMaterial>>()
                .get(&lake.0)
                .unwrap();
            assert!(material.base_color_texture.is_none());
            assert!(material.normal_map_texture.is_none());
        }
        let drawn: Vec<_> = world
            .query::<(&Mesh3d, instances::Surface)>()
            .iter(&world)
            .map(|(mesh, mat)| (mesh.0.clone(), instances::surface(mat).clone()))
            .collect();
        let registered = &world.resource::<Surfaces>().0;
        let materials = world.resource::<Assets<StandardMaterial>>();
        let meshes = world.resource::<Assets<Mesh>>();
        for (mesh, handle) in drawn {
            let Some(file) = materials.get(&handle).and_then(colour_file) else {
                continue;
            };
            if !(covered(&file) || decor.contains(&file.as_str())) {
                missing.insert(format!("{name}: {file} is neither relief nor flat"));
            }
            // Range stretches its few textures per solid, and installed
            // map art has no world period.
            if map.3 == Level::Range || !has_relief(&file) {
                continue;
            }
            let tangents = meshes
                .get(&mesh)
                .is_some_and(|m| m.contains_attribute(Mesh::ATTRIBUTE_TANGENT));
            match registered.get(&handle.id()) {
                None if tangents => {
                    missing.insert(format!("{name}: {file} has no parallax entry"));
                }
                None => {
                    missing.insert(format!("{name}: {file} mesh has no tangents"));
                }
                Some(&(texture, period)) => {
                    assert_eq!(texture, file, "{name}");
                    assert!(period > 0., "{name}: {file} {period}");
                    if !tangents {
                        missing.insert(format!("{name}: {file} registered without tangents"));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "{missing:#?}");
    }

    /// Bevy's default reflectance gives rough ground a full white grazing
    /// reflection, so a sunlit slope glowed when the player faced the sun
    /// (#809). Soil, lawn, ground, bank and sand now use the matte
    /// reflectance on every bundled map, while walls keep the default.
    fn check_ground(name: &str, world: &mut World) {
        assert_eq!(grazing_fresnel(0.5), 1.);
        assert!(grazing_fresnel(MATTE_REFLECTANCE) < 0.35);
        let blades = super::super::meadow::blade_material(Handle::default());
        assert!(grazing_fresnel(blades.reflectance) < 0.35);
        assert!(blades.perceptual_roughness >= 0.9);

        use crate::sim::maps::Texture;
        let ground = [
            texture_asset_path(&Texture::Soil),
            texture_asset_path(&Texture::Sand),
        ];
        let mut query = world.query::<instances::Surface>();
        let materials = world.resource::<Assets<StandardMaterial>>();
        let drawn: Vec<_> = query
            .iter(world)
            .filter_map(|m| materials.get(instances::surface(m)))
            .collect();
        let on_ground: Vec<_> = drawn
            .iter()
            .filter(|m| colour_file(m).is_some_and(|f| ground.contains(&f.as_str())))
            .collect();
        assert!(!on_ground.is_empty(), "{name} draws no ground");
        for m in on_ground {
            assert!(
                grazing_fresnel(m.reflectance) < 0.35,
                "{name}: ground {:?} still has reflectance {}",
                colour_file(m),
                m.reflectance
            );
            // Embassy planter soil is authored at 0.72 roughness.
            assert!(m.perceptual_roughness >= 0.7, "{name}: glossy ground");
        }
        assert!(
            drawn.iter().any(|m| m.reflectance == 0.5),
            "{name}: built surfaces lost their default reflectance"
        );
    }

    #[test]
    fn country_waterwheel_binds_to_the_imported_rims_and_river() {
        use bevy::camera::primitives::Aabb;
        use bevy::gltf::GltfMaterialName;
        use bevy::world_serialization::WorldSerializationPlugin;
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let file: crate::sim::maps::MapFile = serde_json::from_slice(
            &std::fs::read(assets.join("maps/the-country.map.json")).unwrap(),
        )
        .unwrap();
        let glb = gltf::Gltf::open(assets.join(file.visual_scene.as_ref().unwrap())).unwrap();
        let scene = glb.scenes().next().unwrap();
        let wheel = scene
            .nodes()
            .find(|node| node.name() == Some("waterwheel"))
            .unwrap();
        let river = scene
            .nodes()
            .filter_map(|node| node.mesh())
            .flat_map(|mesh| mesh.primitives())
            .find_map(|primitive| {
                primitive
                    .material()
                    .name()
                    .filter(|name| *name == "Country River")
            })
            .unwrap();
        let mut source = World::new();
        source.spawn(GltfMaterialName(river.into()));
        let wheel_entity = source.spawn(Name::new("waterwheel")).id();
        for primitive in wheel.mesh().unwrap().primitives() {
            let b = primitive.bounding_box();
            source.spawn((
                Aabb::from_min_max(Vec3::from_array(b.min), Vec3::from_array(b.max)),
                ChildOf(wheel_entity),
            ));
        }

        // Instantiate the exact authored bounds in the same scene spawner
        // used by imported maps. The observer sees the cloned components.
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            WorldSerializationPlugin,
        ))
        .register_type::<Name>()
        .register_type::<Aabb>()
        .register_type::<GltfMaterialName>()
        .register_type::<ChildOf>()
        .register_type::<Children>();
        let world = app.world_mut();
        let asset = world
            .resource_mut::<Assets<WorldAsset>>()
            .add(WorldAsset::new(source));
        world.spawn(WorldAssetRoot(asset)).observe(bind_waterwheel);
        app.update();
        let world = app.world_mut();
        let wheel = world.query::<&Waterwheel>().single(world).unwrap();
        assert!((wheel.radius - 1.84).abs() < 0.02);
        assert!(file.solids.iter().any(|solid| {
            solid.collision_only
                && solid.name == "wood"
                && Vec3::from_array(solid.pos).distance(wheel.pivot) < 0.02
        }));
    }

    #[test]
    fn country_log_piles_each_have_a_rendered_node_and_collision_box() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let file: crate::sim::maps::MapFile = serde_json::from_slice(
            &std::fs::read(assets.join("maps/the-country.map.json")).unwrap(),
        )
        .unwrap();
        assert!(!file.scene_objects.is_empty());
        file.validate(Level::Castle).unwrap();
        let glb = gltf::Gltf::open(assets.join(file.visual_scene.as_ref().unwrap())).unwrap();
        let scene = glb.scenes().next().unwrap();
        for (id, object) in file.scene_objects {
            assert!(id.starts_with("woodpile-"));
            assert!(!object.removed);
            assert_eq!(file.solids[object.solid].name, "wood");
            let mut matching = scene.nodes().filter(|n| n.name() == Some(id.as_str()));
            let node = matching.next().expect("a root node for each pile");
            assert!(matching.next().is_none());
            let mesh = node.mesh().unwrap();
            let materials: Vec<_> = mesh
                .primitives()
                .filter_map(|p| p.material().name())
                .collect();
            assert!(materials.contains(&"board"), "{id} needs sides and stakes");
            assert!(materials.contains(&"end"), "{id} needs cut faces");
        }
    }

    #[test]
    fn scene_object_visibility_updates_in_place_and_applies_to_late_nodes() {
        use crate::sim::maps::{SceneObject, VisualChange};
        use bevy::ecs::system::RunSystemOnce;
        use bevy::world_serialization::{WorldInstanceReady, WorldInstanceSpawner};
        let id = "woodpile-100";
        let mut map = Level::Range.build();
        map.5.scene_objects.insert(
            id.into(),
            SceneObject {
                solid: 0,
                label: "Log pile".into(),
                removed: false,
            },
        );
        let mut world = spawned(&map);
        let root = world
            .query_filtered::<Entity, With<SolidLayer>>()
            .single(&world)
            .unwrap();
        let map_root = world.get::<ChildOf>(root).unwrap().parent();
        world.entity_mut(map_root).insert(Scenery(map.3, map.4));
        let scene = world
            .spawn(ChildOf(map_root))
            .observe(bind_scene_objects)
            .id();
        let object = world.spawn((Name::new(id), ChildOf(scene))).id();
        let neighbour = world.spawn((Name::new("other"), ChildOf(scene))).id();
        let ready = || WorldInstanceReady {
            entity: scene,
            instance_id: WorldInstanceSpawner::default().spawn(Handle::<WorldAsset>::default()),
        };
        world.insert_resource(SkyTexture {
            active: Handle::default(),
            fallback: Handle::default(),
        });
        world.insert_resource(map);
        world.trigger(ready());
        world.flush();
        assert_eq!(
            world.get::<Visibility>(object),
            Some(&Visibility::Inherited)
        );
        for removed in [true, false, true] {
            let mut map = world.resource_mut::<Range>();
            let prior = map.4;
            map.4 = Some([u8::from(removed); 32]);
            map.5.scene_objects.get_mut(id).unwrap().removed = removed;
            map.5.live_edit = Some((prior, VisualChange::SceneObjects));
            world.run_system_once(scenery).unwrap();
            assert_eq!(
                world.get::<Visibility>(object),
                Some(&object_visibility(removed))
            );
            assert!(world.entities().contains(neighbour));
        }
        let late = world.spawn((Name::new(id), ChildOf(scene))).id();
        world.trigger(ready());
        world.flush();
        assert_eq!(world.get::<Visibility>(late), Some(&Visibility::Hidden));
    }

    /// Converted maps draw their whole scene from one GLB with only diffuse
    /// colour (#809). Its rough surfaces become matte, and a roughness map
    /// derived from their colour is dropped. Metal, glass and models outside
    /// the converted scene keep their finish.
    #[test]
    fn converted_scenery_is_matte_but_other_models_keep_their_finish() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        let mut materials = Assets::<StandardMaterial>::default();
        let derived = Handle::<Image>::default();
        let grass = materials.add(StandardMaterial {
            perceptual_roughness: 0.9,
            metallic_roughness_texture: Some(derived.clone()),
            ..default()
        });
        let iron = materials.add(StandardMaterial {
            perceptual_roughness: 0.9,
            metallic: 0.8,
            ..default()
        });
        let pane = materials.add(StandardMaterial {
            perceptual_roughness: 0.9,
            alpha_mode: AlphaMode::Blend,
            ..default()
        });
        let rifle = materials.add(StandardMaterial {
            perceptual_roughness: 0.9,
            metallic_roughness_texture: Some(derived),
            ..default()
        });
        world.insert_resource(materials);
        let root = world.spawn(ConvertedScenery).id();
        let node = world.spawn(ChildOf(root)).id();
        for material in [&grass, &iron, &pane] {
            world.spawn((ChildOf(node), MeshMaterial3d(material.clone())));
        }
        world.spawn(MeshMaterial3d(rifle.clone()));
        world.run_system_once(matte_converted_scenery).unwrap();

        let materials = world.resource::<Assets<StandardMaterial>>();
        let grass = materials.get(&grass).unwrap();
        assert_eq!(grass.reflectance, MATTE_REFLECTANCE);
        assert!(grass.metallic_roughness_texture.is_none());
        for kept in [&iron, &pane, &rifle] {
            assert_eq!(materials.get(kept).unwrap().reflectance, 0.5);
        }
        assert!(
            materials
                .get(&rifle)
                .unwrap()
                .metallic_roughness_texture
                .is_some()
        );
    }
}
