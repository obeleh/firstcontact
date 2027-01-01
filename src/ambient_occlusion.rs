//! Screen-space ambient occlusion (#172). With the Graphics setting on, or on
//! Auto in the Balanced and High presets, the world camera darkens the ambient light where surfaces meet: under
//! boots, round planter bases and vehicles, and in wall junctions. Direct
//! sunlight and its shadow maps are unchanged.
//!
//! Bevy's SSAO needs depth and normal prepasses and does not work with MSAA,
//! so turning it on also swaps the world's 4x MSAA for SMAA. With temporal
//! anti-aliasing chosen (#171), MSAA is already off and TAA smooths both the
//! edges and the occlusion noise, so no SMAA is added. Turning occlusion off
//! removes what it added and leaves what TAA needs, so the default renderer
//! costs nothing extra.
//!
//! With `FC_CONTACT_SHADOWS=1` the same depth prepass also feeds short
//! contact shadows from the sun on the High and Native presets: each sunlit
//! pixel marches a short ray towards the sun through the depth buffer. They
//! sharpen fluting and rustication on stonework, but the engine jitters the
//! march every frame, and SMAA leaves that as grain on the first-person rifle
//! and glove. They stay opt-in until the grain is resolved.
use super::scene::{AntiAliasing, Detail, HiddenScenery, WORLD_MSAA};
use super::settings::Occlusion;
use bevy::anti_alias::smaa::{Smaa, SmaaPreset};
use bevy::core_pipeline::prepass::{DepthPrepass, NormalPrepass};
use bevy::pbr::{
    ContactShadows, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel,
};
use bevy::prelude::*;

/// Estimated thickness of objects in metres. Thin enough that a rail or a
/// rifle barrel does not throw a dark halo on the wall far behind it.
const THICKNESS: f32 = 0.2;

/// The occlusion for a preset; `None` while the setting is off. The lighter
/// presets compute it at low quality and half resolution.
fn occlusion(choice: Occlusion, detail: Detail) -> Option<ScreenSpaceAmbientOcclusion> {
    let lighter =
        detail == Detail::Performance || (choice == Occlusion::Auto && detail == Detail::Balanced);
    choice
        .enabled(detail)
        .then_some(ScreenSpaceAmbientOcclusion {
            quality_level: if lighter {
                ScreenSpaceAmbientOcclusionQualityLevel::Low
            } else {
                ScreenSpaceAmbientOcclusionQualityLevel::Medium
            },
            constant_object_thickness: THICKNESS,
            half_resolution: lighter,
            ..default()
        })
}

/// Contact shadows for a preset whose occlusion is on, when asked for. The
/// Performance preset keeps its frame time for the shadow maps alone.
fn contact(detail: Detail, wanted: bool) -> Option<ContactShadows> {
    (wanted && detail != Detail::Performance).then_some(ContactShadows {
        linear_steps: 12,
        // Thin enough that a rail does not shade the ground far behind it.
        thickness: 0.15,
        // Boot soles, bench feet and kerbs; the shadow maps do the rest.
        length: 0.35,
    })
}

/// Edge anti-aliasing that replaces MSAA while occlusion is on; none when
/// TAA already smooths the edges.
pub fn smaa(detail: Detail, aa: AntiAliasing) -> Option<Smaa> {
    (aa == AntiAliasing::Msaa).then_some(Smaa {
        preset: match detail {
            Detail::Performance => SmaaPreset::Medium,
            Detail::Balanced | Detail::High => SmaaPreset::High,
        },
    })
}

/// The world camera's anti-aliasing and occlusion.
type WorldCamera = (
    Entity,
    &'static mut Msaa,
    Option<&'static ScreenSpaceAmbientOcclusion>,
    Option<&'static Smaa>,
    Has<DepthPrepass>,
    Has<NormalPrepass>,
    Has<ContactShadows>,
);

/// Keeps the world camera's occlusion and anti-aliasing in step with the
/// applied setting, preset and anti-aliasing. Runs after
/// `scene::apply_anti_aliasing`, which removes the depth prepass when TAA
/// is switched off, and after `scene::apply_occlusion_culling`. Turning
/// occlusion off keeps the depth prepass that TAA or occlusion culling
/// (#169) still needs.
pub(super) fn apply(
    mut commands: Commands,
    settings: Res<super::settings::Settings>,
    detail: Res<Detail>,
    aa: Res<AntiAliasing>,
    hidden: Res<HiddenScenery>,
    camera: Single<WorldCamera, With<Camera3d>>,
) {
    let (entity, mut msaa, current, current_smaa, depth, normal, touching) = camera.into_inner();
    let taa = *aa == AntiAliasing::Taa;
    match occlusion(settings.ambient_occlusion(), *detail) {
        Some(wanted) => {
            let mut camera = commands.entity(entity);
            if current != Some(&wanted) {
                camera.insert(wanted);
            }
            if !(depth && normal) {
                camera.insert((DepthPrepass, NormalPrepass));
            }
            let wanted = std::env::var("FC_CONTACT_SHADOWS").as_deref() == Ok("1");
            match contact(*detail, wanted) {
                Some(shadows) if !touching => {
                    camera.insert(shadows);
                }
                None if touching => {
                    camera.remove::<ContactShadows>();
                }
                _ => {}
            }
            match smaa(*detail, *aa) {
                Some(edges) if current_smaa.map(|s| s.preset) != Some(edges.preset) => {
                    camera.insert(edges);
                }
                None if current_smaa.is_some() => {
                    camera.remove::<Smaa>();
                }
                _ => {}
            }
            if *msaa != Msaa::Off {
                *msaa = Msaa::Off;
            }
        }
        None if current.is_some() => {
            let mut camera = commands.entity(entity);
            camera.remove::<(
                ScreenSpaceAmbientOcclusion,
                NormalPrepass,
                Smaa,
                ContactShadows,
            )>();
            if !taa {
                // TAA keeps MSAA off and its own depth prepass.
                *msaa = WORLD_MSAA;
                if !hidden.cull {
                    camera.remove::<DepthPrepass>();
                }
            }
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occlusion_follows_the_setting_and_preset_and_off_restores_msaa() {
        assert!(occlusion(Occlusion::Off, Detail::High).is_none());
        let high = occlusion(Occlusion::On, Detail::High).unwrap();
        let low = occlusion(Occlusion::On, Detail::Performance).unwrap();
        let auto = occlusion(Occlusion::Auto, Detail::High).unwrap();
        let balanced = occlusion(Occlusion::Auto, Detail::Balanced).unwrap();
        assert_eq!(auto.quality_level, high.quality_level);
        assert_eq!(balanced.quality_level, low.quality_level);
        assert!(balanced.half_resolution);
        assert!(occlusion(Occlusion::Auto, Detail::Performance).is_none());
        assert_eq!(
            high.quality_level,
            ScreenSpaceAmbientOcclusionQualityLevel::Medium
        );
        assert_eq!(
            low.quality_level,
            ScreenSpaceAmbientOcclusionQualityLevel::Low
        );
        assert!(low.half_resolution && !high.half_resolution);
        assert!(!auto.half_resolution);

        let mut app = App::new();
        let mut settings = super::super::settings::Settings::fresh();
        settings.set_ambient_occlusion(Occlusion::Off);
        app.insert_resource(settings)
            .insert_resource(Detail::High)
            .insert_resource(AntiAliasing::Msaa)
            .insert_resource(HiddenScenery::default())
            .add_systems(Update, apply);
        let camera = app
            .world_mut()
            .spawn((Camera3d::default(), WORLD_MSAA))
            .id();
        app.update();
        let world = app.world();
        assert_eq!(*world.get::<Msaa>(camera).unwrap(), Msaa::Sample4);
        assert!(
            world.get::<DepthPrepass>(camera).is_none(),
            "off costs nothing"
        );

        app.world_mut()
            .resource_mut::<super::super::settings::Settings>()
            .set_ambient_occlusion(Occlusion::On);
        app.update();
        let world = app.world();
        assert_eq!(*world.get::<Msaa>(camera).unwrap(), Msaa::Off);
        assert!(world.get::<ScreenSpaceAmbientOcclusion>(camera).is_some());
        assert!(world.get::<DepthPrepass>(camera).is_some());
        assert!(world.get::<NormalPrepass>(camera).is_some());
        assert!(world.get::<Smaa>(camera).unwrap().preset == SmaaPreset::High);

        *app.world_mut().resource_mut::<Detail>() = Detail::Performance;
        app.update();
        let world = app.world();
        assert_eq!(
            world
                .get::<ScreenSpaceAmbientOcclusion>(camera)
                .unwrap()
                .quality_level,
            ScreenSpaceAmbientOcclusionQualityLevel::Low
        );
        assert!(world.get::<Smaa>(camera).unwrap().preset == SmaaPreset::Medium);

        app.world_mut()
            .resource_mut::<super::super::settings::Settings>()
            .set_ambient_occlusion(Occlusion::Off);
        app.update();
        let world = app.world();
        assert_eq!(*world.get::<Msaa>(camera).unwrap(), Msaa::Sample4);
        assert!(world.get::<ScreenSpaceAmbientOcclusion>(camera).is_none());
        assert!(world.get::<DepthPrepass>(camera).is_none());
        assert!(world.get::<NormalPrepass>(camera).is_none());
        assert!(world.get::<Smaa>(camera).is_none());
    }

    #[test]
    fn auto_occlusion_is_on_in_balanced_and_high_and_off_in_performance() {
        let mut app = App::new();
        app.insert_resource(super::super::settings::Settings::fresh())
            .insert_resource(Detail::High)
            .insert_resource(AntiAliasing::Msaa)
            .insert_resource(HiddenScenery::default())
            .add_systems(Update, apply);
        let camera = app
            .world_mut()
            .spawn((Camera3d::default(), WORLD_MSAA))
            .id();
        app.update();
        let world = app.world();
        assert!(world.get::<ScreenSpaceAmbientOcclusion>(camera).is_some());
        assert!(world.get::<Smaa>(camera).unwrap().preset == SmaaPreset::High);
        assert_eq!(*world.get::<Msaa>(camera).unwrap(), Msaa::Off);
        assert!(world.get::<ContactShadows>(camera).is_none(), "opt-in");

        *app.world_mut().resource_mut::<Detail>() = Detail::Performance;
        app.update();
        let world = app.world();
        assert!(world.get::<ScreenSpaceAmbientOcclusion>(camera).is_none());
        assert!(world.get::<Smaa>(camera).is_none());
        assert_eq!(*world.get::<Msaa>(camera).unwrap(), WORLD_MSAA);

        *app.world_mut().resource_mut::<Detail>() = Detail::Balanced;
        app.update();
        assert!(
            app.world()
                .get::<ScreenSpaceAmbientOcclusion>(camera)
                .is_some()
        );
    }

    #[test]
    fn contact_shadows_are_opt_in_and_never_on_performance() {
        assert!(contact(Detail::High, false).is_none());
        assert!(contact(Detail::High, true).is_some());
        assert!(contact(Detail::Native, true).is_some());
        assert!(contact(Detail::Performance, true).is_none());
    }

    #[test]
    fn with_taa_occlusion_adds_no_smaa_and_off_keeps_what_taa_needs() {
        let mut app = App::new();
        let mut settings = super::super::settings::Settings::fresh();
        settings.set_ambient_occlusion(Occlusion::On);
        app.insert_resource(settings)
            .insert_resource(Detail::High)
            .insert_resource(AntiAliasing::Taa)
            .insert_resource(HiddenScenery::default())
            .add_systems(Update, apply);
        // As `scene::apply_anti_aliasing` leaves a TAA camera.
        let camera = app
            .world_mut()
            .spawn((Camera3d::default(), Msaa::Off, DepthPrepass))
            .id();
        app.update();
        let world = app.world();
        assert!(world.get::<ScreenSpaceAmbientOcclusion>(camera).is_some());
        assert!(world.get::<NormalPrepass>(camera).is_some());
        assert!(world.get::<Smaa>(camera).is_none(), "TAA smooths the edges");

        app.world_mut()
            .resource_mut::<super::super::settings::Settings>()
            .set_ambient_occlusion(Occlusion::Off);
        app.update();
        let world = app.world();
        assert!(world.get::<ScreenSpaceAmbientOcclusion>(camera).is_none());
        assert!(world.get::<NormalPrepass>(camera).is_none());
        assert!(world.get::<DepthPrepass>(camera).is_some(), "TAA needs it");
        assert_eq!(*world.get::<Msaa>(camera).unwrap(), Msaa::Off);

        // Switching TAA off while occlusion is on: the occlusion restores the
        // depth prepass that `apply_anti_aliasing` removes.
        app.world_mut()
            .resource_mut::<super::super::settings::Settings>()
            .set_ambient_occlusion(Occlusion::On);
        *app.world_mut().resource_mut::<AntiAliasing>() = AntiAliasing::Msaa;
        app.world_mut().entity_mut(camera).remove::<DepthPrepass>();
        app.update();
        let world = app.world();
        assert!(world.get::<DepthPrepass>(camera).is_some());
        assert!(world.get::<Smaa>(camera).is_some());
        assert_eq!(*world.get::<Msaa>(camera).unwrap(), Msaa::Off);
    }

    #[test]
    fn turning_occlusion_off_keeps_the_depth_prepass_occlusion_culling_needs() {
        let mut app = App::new();
        let mut settings = super::super::settings::Settings::fresh();
        settings.set_ambient_occlusion(Occlusion::On);
        app.insert_resource(settings)
            .insert_resource(Detail::High)
            .insert_resource(AntiAliasing::Msaa)
            .insert_resource(HiddenScenery { cull: true })
            .add_systems(Update, apply);
        let camera = app
            .world_mut()
            .spawn((Camera3d::default(), WORLD_MSAA))
            .id();
        app.update();
        app.world_mut()
            .resource_mut::<super::super::settings::Settings>()
            .set_ambient_occlusion(Occlusion::Off);
        app.update();
        let world = app.world();
        assert!(world.get::<ScreenSpaceAmbientOcclusion>(camera).is_none());
        assert!(world.get::<NormalPrepass>(camera).is_none());
        assert!(
            world.get::<DepthPrepass>(camera).is_some(),
            "culling needs it"
        );
        assert_eq!(*world.get::<Msaa>(camera).unwrap(), WORLD_MSAA);
    }
}
