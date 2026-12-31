//! Diagnostics for FPS investigations, built only with `fps-profile`.
//!
//! `FC_PROBE` takes a comma-separated list of switches. Each removes one cost,
//! so a profile run with and without it shows what that cost is:
//! - `noshadow`: the sun casts no shadows;
//! - `novolume`: the sun lights no volumetric fog;
//! - `nosmaa`: the world camera has no SMAA;
//! - `hidepath:<text>`: meshes whose asset path contains the text are hidden;
//! - `noshadowpath:<text>`: those meshes stay visible but cast no shadow;
//! - `hideangle:<radians>`: meshes that look smaller than this angle from
//!   the camera are hidden, and shown again once they look larger.
//!
//! Meshes swapped for a simplified level keep the path of the model they
//! were loaded from.
//!
//! `FC_MESH_CENSUS=<path>` writes what the world camera and each sun cascade
//! draw halfway through each `FC_SHOT` pose: meshes, triangles, distinct
//! meshes, how many meshes fall in each angular size, and the asset files
//! with the most triangles.
use super::super::auto_lod::AutoLod;
use super::super::dev_shot::Shots;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{CascadesVisibleEntities, VisibleEntities};
use bevy::light::{NotShadowCaster, VolumetricLight};
use bevy::prelude::*;
use std::any::TypeId;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::PathBuf;

/// Upper edges of the angular size buckets, in radians.
const ANGLES: [f32; 5] = [0.005, 0.01, 0.02, 0.05, 0.1];
/// Asset files listed per view.
const TOP: usize = 15;

#[derive(Resource, Default, Debug, PartialEq)]
struct Probes {
    no_shadow: bool,
    no_volume: bool,
    no_smaa: bool,
    hide: Vec<String>,
    no_shadow_paths: Vec<String>,
    hide_angle: Option<f32>,
}

impl Probes {
    fn parse(spec: &str) -> Result<Self, String> {
        let mut probes = Self::default();
        for item in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let text = |prefix: &str| {
                item.strip_prefix(prefix)
                    .filter(|t| !t.is_empty())
                    .map(str::to_owned)
            };
            match item {
                "noshadow" => probes.no_shadow = true,
                "novolume" => probes.no_volume = true,
                "nosmaa" => probes.no_smaa = true,
                _ if item.starts_with("hidepath:") => probes
                    .hide
                    .push(text("hidepath:").ok_or("hidepath: needs text")?),
                _ if item.starts_with("noshadowpath:") => probes
                    .no_shadow_paths
                    .push(text("noshadowpath:").ok_or("noshadowpath: needs text")?),
                _ if item.starts_with("hideangle:") => {
                    let angle = item["hideangle:".len()..]
                        .parse::<f32>()
                        .ok()
                        .filter(|a| *a > 0.)
                        .ok_or("hideangle: needs a positive angle in radians")?;
                    probes.hide_angle = Some(angle);
                }
                _ => return Err(format!("unknown probe {item:?}")),
            }
        }
        Ok(probes)
    }

    fn paths(&self) -> bool {
        !self.hide.is_empty() || !self.no_shadow_paths.is_empty()
    }
}

#[derive(Resource)]
struct Census {
    path: PathBuf,
    last_pose: Option<usize>,
    out: String,
}

pub(super) fn install(app: &mut App) {
    if let Ok(spec) = std::env::var("FC_PROBE") {
        let probes = Probes::parse(&spec).unwrap_or_else(|e| panic!("FC_PROBE: {e}"));
        let paths = probes.paths();
        let angle = probes.hide_angle.is_some();
        app.insert_resource(probes).add_systems(
            Last,
            (
                lights,
                hide_paths.run_if(move || paths),
                hide_small.run_if(move || angle),
            )
                .chain(),
        );
    }
    if let Some(path) = std::env::var_os("FC_MESH_CENSUS") {
        app.insert_resource(Census {
            path: path.into(),
            last_pose: None,
            out: String::new(),
        })
        .add_systems(Last, census);
    }
}

fn lights(
    probes: Res<Probes>,
    mut commands: Commands,
    mut suns: Query<(Entity, &mut DirectionalLight, Has<VolumetricLight>)>,
    smaa: Query<Entity, (With<Camera3d>, With<bevy::anti_alias::smaa::Smaa>)>,
) {
    for (entity, mut sun, volume) in &mut suns {
        if probes.no_shadow && sun.shadow_maps_enabled {
            sun.shadow_maps_enabled = false;
        }
        if probes.no_volume && volume {
            commands.entity(entity).remove::<VolumetricLight>();
        }
    }
    if probes.no_smaa {
        for camera in &smaa {
            commands
                .entity(camera)
                .remove::<bevy::anti_alias::smaa::Smaa>();
        }
    }
}

/// The asset path a mesh was loaded from, through any simplified level.
fn asset_path(server: &AssetServer, mesh: &Mesh3d, lod: Option<&AutoLod>) -> Option<String> {
    let id = lod.map_or(mesh.0.id(), |lod| lod.base().id());
    server.get_path(id).map(|path| path.to_string())
}

// Scene code shows and hides some meshes itself, so look again whenever a
// mesh or its visibility changes.
fn hide_paths(
    probes: Res<Probes>,
    server: Res<AssetServer>,
    mut commands: Commands,
    mut meshes: Query<
        (
            Entity,
            &Mesh3d,
            Option<&AutoLod>,
            &mut Visibility,
            Has<NotShadowCaster>,
        ),
        Or<(Changed<Mesh3d>, Changed<Visibility>)>,
    >,
) {
    for (entity, mesh, lod, mut visibility, no_shadow) in &mut meshes {
        let Some(path) = asset_path(&server, mesh, lod) else {
            continue;
        };
        if probes.hide.iter().any(|p| path.contains(p.as_str())) {
            visibility.set_if_neq(Visibility::Hidden);
        }
        if !no_shadow
            && probes
                .no_shadow_paths
                .iter()
                .any(|p| path.contains(p.as_str()))
        {
            commands.entity(entity).insert(NotShadowCaster);
        }
    }
}

/// Diameter of a mesh's bounds in world units, and their centre.
fn extent(aabb: &Aabb, transform: &GlobalTransform) -> (f32, Vec3) {
    let (scale, _, _) = transform.to_scale_rotation_translation();
    let diameter = 2. * (Vec3::from(aabb.half_extents) * scale.abs()).length();
    (diameter, transform.transform_point(Vec3::from(aabb.center)))
}

fn hide_small(
    probes: Res<Probes>,
    eye: Query<&GlobalTransform, With<Camera3d>>,
    mut meshes: Query<(Entity, &Aabb, &GlobalTransform, &mut Visibility), With<Mesh3d>>,
    mut hidden: Local<HashSet<Entity>>,
) {
    let (Some(limit), Ok(eye)) = (probes.hide_angle, eye.single()) else {
        return;
    };
    let eye = eye.translation();
    for (entity, aabb, transform, mut visibility) in &mut meshes {
        let (diameter, centre) = extent(aabb, transform);
        let small = diameter < limit * centre.distance(eye);
        // Leave meshes the scene shows or hides on purpose alone.
        if small && *visibility == Visibility::Inherited {
            *visibility = Visibility::Hidden;
            hidden.insert(entity);
        } else if !small && hidden.remove(&entity) {
            *visibility = Visibility::Inherited;
        }
    }
}

#[derive(Default)]
struct Tally {
    meshes: usize,
    triangles: usize,
    distinct: HashSet<AssetId<Mesh>>,
    angles: [[usize; 2]; ANGLES.len() + 1],
    files: HashMap<String, [usize; 2]>,
}

impl Tally {
    fn add(&mut self, mesh: AssetId<Mesh>, triangles: usize, angle: Option<f32>, file: String) {
        self.meshes += 1;
        self.triangles += triangles;
        self.distinct.insert(mesh);
        if let Some(angle) = angle {
            let bucket = ANGLES
                .iter()
                .position(|&edge| angle < edge)
                .unwrap_or(ANGLES.len());
            self.angles[bucket][0] += 1;
            self.angles[bucket][1] += triangles;
        }
        let row = self.files.entry(file).or_default();
        row[0] += 1;
        row[1] += triangles;
    }

    fn write(self, title: &str, out: &mut String) {
        let _ = writeln!(
            out,
            "== {title}: {} meshes, {} triangles, {} distinct meshes",
            self.meshes,
            self.triangles,
            self.distinct.len()
        );
        let edges: Vec<String> = ANGLES.iter().map(|a| format!("<{a}")).collect();
        let _ = writeln!(
            out,
            "  angular size  {} >={}",
            edges.join(" "),
            ANGLES[ANGLES.len() - 1]
        );
        let column = |i: usize| {
            self.angles
                .iter()
                .map(|b| b[i].to_string())
                .collect::<Vec<_>>()
        };
        let _ = writeln!(out, "  meshes        {}", column(0).join(" "));
        let _ = writeln!(out, "  triangles     {}", column(1).join(" "));
        let mut files: Vec<_> = self.files.into_iter().collect();
        files.sort_by(|a, b| b.1[1].cmp(&a.1[1]).then_with(|| a.0.cmp(&b.0)));
        let _ = writeln!(out, "  {:>10} {:>7}  asset", "triangles", "meshes");
        for (file, [meshes, triangles]) in files.into_iter().take(TOP) {
            let _ = writeln!(out, "  {triangles:>10} {meshes:>7}  {file}");
        }
    }
}

fn triangles(mesh: &Mesh) -> usize {
    match mesh.try_indices_option() {
        Ok(Some(indices)) => indices.len() / 3,
        Ok(None) => mesh.count_vertices() / 3,
        Err(_) => 0,
    }
}

/// The asset file a mesh came from, else the nearest named ancestor, else
/// the generated mesh itself, so its instances group together.
fn file(
    entity: Entity,
    mesh: AssetId<Mesh>,
    path: Option<String>,
    names: &Query<&Name>,
    parents: &Query<&ChildOf>,
) -> String {
    if let Some(path) = path {
        return path.split('#').next().unwrap_or_default().to_owned();
    }
    let mut at = entity;
    loop {
        if let Ok(name) = names.get(at) {
            return format!("name:{name}");
        }
        match parents.get(at) {
            Ok(parent) => at = parent.parent(),
            Err(_) => {
                return format!("generated {mesh}")
                    .replace("AssetId<bevy_mesh::mesh::Mesh>", "mesh");
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn census(
    mut census: ResMut<Census>,
    shots: Option<Res<Shots>>,
    cameras: Query<(Entity, &GlobalTransform, &VisibleEntities), With<Camera3d>>,
    suns: Query<&CascadesVisibleEntities>,
    meshes: Query<(&Mesh3d, Option<&AutoLod>, Option<&Aabb>, &GlobalTransform)>,
    assets: Res<Assets<Mesh>>,
    server: Res<AssetServer>,
    names: Query<&Name>,
    parents: Query<&ChildOf>,
) {
    let Some(shots) = shots else {
        return;
    };
    let (Some(pose), frame, settle) = shots.progress() else {
        return;
    };
    if frame != settle / 2 || census.last_pose == Some(pose) {
        return;
    }
    census.last_pose = Some(pose);
    let mut out = std::mem::take(&mut census.out);
    for (camera, eye, visible) in &cameras {
        let eye = eye.translation();
        let tally = |list: &[Entity]| {
            let mut tally = Tally::default();
            for &entity in list {
                let Ok((mesh, lod, aabb, transform)) = meshes.get(entity) else {
                    continue;
                };
                let count = assets.get(&mesh.0).map_or(0, triangles);
                let angle = aabb.map(|aabb| {
                    let (diameter, centre) = extent(aabb, transform);
                    diameter / centre.distance(eye).max(0.01)
                });
                let path = asset_path(&server, mesh, lod);
                let id = mesh.0.id();
                tally.add(id, count, angle, file(entity, id, path, &names, &parents));
            }
            tally
        };
        tally(visible.get(TypeId::of::<Mesh3d>()))
            .write(&format!("pose {pose} camera {camera}"), &mut out);
        for sun in &suns {
            for (i, cascade) in sun.entities.get(&camera).into_iter().flatten().enumerate() {
                tally(&cascade.entities).write(&format!("pose {pose} cascade {i}"), &mut out);
            }
        }
    }
    if let Err(e) = std::fs::write(&census.path, &out) {
        eprintln!(
            "Cannot write the mesh census {}: {e}",
            census.path.display()
        );
    }
    census.out = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probes_parse_every_switch_and_reject_unknown_or_empty_ones() {
        let probes =
            Probes::parse("noshadow, novolume,nosmaa,hidepath:fir,hidepath:privet,noshadowpath:kit/,hideangle:0.01")
                .unwrap();
        assert_eq!(
            probes,
            Probes {
                no_shadow: true,
                no_volume: true,
                no_smaa: true,
                hide: vec!["fir".into(), "privet".into()],
                no_shadow_paths: vec!["kit/".into()],
                hide_angle: Some(0.01),
            }
        );
        assert!(probes.paths());
        assert_eq!(Probes::parse("").unwrap(), Probes::default());
        assert!(!Probes::default().paths());
        assert!(Probes::parse("noshadows").is_err());
        assert!(Probes::parse("hidepath:").is_err());
        assert!(Probes::parse("hideangle:-1").is_err());
        assert!(Probes::parse("ang0.01").is_err());
    }

    #[test]
    fn the_tally_buckets_angular_sizes_and_ranks_files_by_triangles() {
        let mut tally = Tally::default();
        let (a, b) = (AssetId::<Mesh>::default(), AssetId::<Mesh>::invalid());
        tally.add(a, 80, Some(0.004), "berry.glb".into());
        tally.add(a, 80, Some(0.004), "berry.glb".into());
        tally.add(b, 1000, Some(0.5), "house.glb".into());
        tally.add(b, 10, None, "name:sign".into());
        let mut out = String::new();
        tally.write("pose 3 camera", &mut out);
        assert!(
            out.starts_with("== pose 3 camera: 4 meshes, 1170 triangles, 2 distinct meshes\n"),
            "{out}"
        );
        assert!(out.contains("  meshes        2 0 0 0 0 1\n"), "{out}");
        assert!(out.contains("  triangles     160 0 0 0 0 1000\n"), "{out}");
        let house = out.find("house.glb").unwrap();
        assert!(house < out.find("berry.glb").unwrap(), "{out}");
    }
}
