//! Skin response on the two scanned soldier heads. Share the maps and
//! materials across soldiers, with only the wrinkle weights per instance.
use super::{skin, surfaces};
use bevy::{
    image::ImageAddressMode::{self, ClampToEdge, Repeat},
    mesh::{MeshTag, morph::MorphWeights},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use std::collections::HashMap;

const SHADER: Handle<Shader> = bevy::asset::uuid_handle!("372160b6-6b13-45b7-84c0-22ce8ff21337");

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Dermis {
    #[texture(100)]
    #[sampler(101)]
    regions: Handle<Image>,
    #[texture(102)]
    #[sampler(103)]
    pores: Handle<Image>,
}

impl MaterialExtension for Dermis {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

type Skin = ExtendedMaterial<StandardMaterial, Dermis>;

pub(super) fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Skin>::default())
        .add_systems(PostUpdate, (fit, animate));
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wesl(
                include_str!("../assets/shaders/face_material.wesl"),
                "face_material.wesl",
            ),
        )
        .expect("static shader UUID");
}

// Original procedural maps. Feathered ovals exclude the hair and brows,
// curved Gaussian troughs follow the scanned folds. The periodic pore tile
// uses 615 jittered dimples with raised rims (NumPy PCG64 seed 1080111).
const VETERAN: &[u8] = include_bytes!("../assets/kit/dermis-veteran.png");
const FACE1: &[u8] = include_bytes!("../assets/kit/dermis-face1.png");
const PORES: &[u8] = include_bytes!("../assets/kit/dermis-pores.png");

fn linear_map(bytes: &[u8], mode: ImageAddressMode) -> Image {
    let map = image::load_from_memory(bytes)
        .expect("bundled skin map")
        .into_rgba8();
    surfaces::make_linear_map_image(&map, map.width(), map.height(), mode, mode)
}

#[derive(Default)]
struct Cache {
    pores: Option<Handle<Image>>,
    materials: HashMap<AssetId<StandardMaterial>, Handle<Skin>>,
}

// After garment::skin configures the scans and the first-person body
// switches to shadow-only rendering. Leave the neck and mouth alone.
fn fit(
    mut commands: Commands,
    faces: Query<(&Name, &Children, &MorphWeights), Added<skin::Face>>,
    meshes: Query<&MeshMaterial3d<StandardMaterial>>,
    sources: Res<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<Skin>>,
    mut cache: Local<Cache>,
) {
    let Cache {
        pores,
        materials: handles,
    } = &mut *cache;
    for (name, children, weights) in &faces {
        let map = match name.as_str() {
            "Veteran head" => VETERAN,
            "face1" => FACE1,
            _ => continue,
        };
        for mesh in children.iter() {
            let Ok(source) = meshes.get(mesh) else {
                continue;
            };
            let Some(base) = sources.get(&source.0) else {
                continue;
            };
            let handle = handles.entry(source.id()).or_insert_with(|| {
                materials.add(ExtendedMaterial {
                    base: base.clone(),
                    extension: Dermis {
                        regions: images.add(linear_map(map, ClampToEdge)),
                        pores: pores
                            .get_or_insert_with(|| images.add(linear_map(PORES, Repeat)))
                            .clone(),
                    },
                })
            });
            commands
                .entity(mesh)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert((MeshMaterial3d(handle.clone()), wrinkles(weights.weights())));
        }
    }
}

fn animate(
    faces: Query<&MorphWeights, Changed<MorphWeights>>,
    mut meshes: Query<(&ChildOf, &mut MeshTag), With<MeshMaterial3d<Skin>>>,
) {
    for (parent, mut tag) in &mut meshes {
        if let Ok(weights) = faces.get(parent.parent()) {
            tag.set_if_neq(wrinkles(weights.weights()));
        }
    }
}

// One half-word per side. The final ARKit channels follow any legacy
// correctives. Read them after the driver's cheek lift, lid blending and LOD.
fn wrinkles(weights: &[f32]) -> MeshTag {
    use skin::ARKIT;
    let Some(first) = weights.len().checked_sub(ARKIT.len()) else {
        return MeshTag::new(0);
    };
    let get = |name| weights[first + ARKIT.iter().position(|&s| s == name).unwrap()].clamp(0., 1.);
    let inner = get("browInnerUp");
    let side = |outer, squint, cheek, smile| {
        let lift = 0.55 * inner + 0.45 * get(outer);
        let fold = get(smile);
        let corner = get(squint).max(get(cheek)).max(0.85 * fold);
        let pack = |x: f32, scale: f32| (x * scale).round() as u32;
        pack(lift, 31.) | (pack(corner, 63.) << 5) | (pack(fold, 31.) << 11)
    };
    let right = side(
        "browOuterUpRight",
        "eyeSquintRight",
        "cheekSquintRight",
        "mouthSmileRight",
    );
    let left = side(
        "browOuterUpLeft",
        "eyeSquintLeft",
        "cheekSquintLeft",
        "mouthSmileLeft",
    );
    MeshTag::new(right | (left << 16))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_are_independent_and_release_with_their_drivers() {
        let tag = |name, strength| {
            let mut weights = [0.; skin::ARKIT.len() + 1];
            weights[0] = 1.; // A legacy corrective doesn't drive the skin.
            weights[1 + skin::ARKIT.iter().position(|&s| s == name).unwrap()] = strength;
            wrinkles(&weights).value
        };
        let smile = tag("mouthSmileLeft", 1.);
        assert_eq!(smile & 0xffff, 0);
        assert_eq!(smile >> 27, 31);
        assert!((smile >> 21) & 63 > 0);
        assert_eq!(tag("mouthSmileLeft", 2.), smile);
        assert_eq!(tag("mouthSmileLeft", 0.5) >> 27, 16);
        assert_eq!(tag("mouthSmileLeft", 0.), 0);
        assert_eq!(tag("eyeSquintRight", 1.), 63 << 5);
        assert_eq!(tag("cheekSquintLeft", 1.), 63 << 21);
        assert_eq!(tag("browOuterUpRight", 1.), 14);
        assert_eq!(tag("browInnerUp", 1.), 17 | (17 << 16));
        assert_eq!(tag("jawOpen", 1.), 0);
        assert_eq!(wrinkles(&[1.; 3]).value, 0);
    }

    #[test]
    fn both_maps_isolate_skin_and_leave_hair_and_neck_untouched() {
        for bytes in [VETERAN, FACE1] {
            let map = image::load_from_memory(bytes).unwrap().into_rgba8();
            let at = |x: u32, y: u32| map.get_pixel((x - 192) * 4 / 3, (y - 72) * 4 / 3).0;
            assert_eq!(map.dimensions(), (512, 512));
            for i in 0..512 {
                for (u, v) in [(0, i), (511, i), (i, 0), (i, 511)] {
                    assert_eq!(map.get_pixel(u, v)[0], 0);
                }
            }
            assert!(at(384, 151)[1] > 120 && at(384, 270)[1] > 180);
            assert!(at(384, 361)[1] > 160);
            assert!(at(303, 264)[0] > 230 && at(303, 264)[1] < 30);
            assert!(at(324, 196)[0] < 20 && at(373, 329)[0] < 20);
        }
    }
}
