//! Toggleable night vision goggles with indoor/outdoor auto-gating and
//! muzzle-flash glare.
//!
//! Renders strictly above the 3D `WorldImage` (`GlobalZIndex(-100)`) and below
//! all HUD/reticle layers (`GlobalZIndex(0)`), so the HUD and reticle always
//! remain sharp and readable.

use super::*;

pub const NORMAL_EV100: f32 = 13.25;
pub const NORMAL_INDOOR_EV100: f32 = 12.55;
pub const NORMAL_AMBIENT_COLOR: u32 = 0xc7dafa;

const NVG_INDOOR_EV100: f32 = 11.40;
const NVG_OUTDOOR_EV100: f32 = 12.95;
const NVG_AMBIENT_BRIGHTNESS: f32 = 10200.;
const NVG_AMBIENT_COLOR: u32 = 0x8ef2a4;
const NVG_WORLD_TINT: Color = Color::srgb(0.42, 1.0, 0.56);

#[derive(Component)]
pub struct WorldViewport;

#[derive(Component)]
pub struct GlareOverlay;

#[derive(Component)]
pub struct NvgBadge;

/// The goggle housing: two overlapping tubes that narrow the visible field.
#[derive(Component)]
pub struct TubeMask;

const MASK_HEIGHT: u32 = 270;

fn ramp(from: f32, to: f32, x: f32) -> f32 {
    let u = ((x - from) / (to - from)).clamp(0., 1.);
    u * u * (3. - 2. * u)
}

/// Housing opacity for each pixel of a `width` x `height` view, row by row.
/// The tubes stay round on any aspect ratio and darken towards their rims.
fn tube_mask(width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as f32, height as f32);
    let scale = h.min(w / 1.78);
    let radius = 0.5 * scale;
    let tubes = [-0.36, 0.36].map(|x| vec2(w / 2. + x * scale, h / 2.));
    let mut alpha = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
            let dark = tubes
                .iter()
                .map(|c| {
                    let d = p.distance(*c) / radius;
                    0.4 * ramp(0.6, 1., d) + 0.6 * ramp(0.95, 1., d)
                })
                .fold(1f32, f32::min);
            alpha.push((dark * 255.).round() as u8);
        }
    }
    alpha
}

fn tube_image(width: u32, height: u32) -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        tube_mask(width, height)
            .into_iter()
            .flat_map(|a| [0, 0, 0, a])
            .collect(),
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

/// Redraw the housing when the window's aspect ratio changes.
pub fn fit_tubes(
    window: Single<&Window>,
    nvg: Res<NightVision>,
    mut images: ResMut<Assets<Image>>,
    mut mask: Single<&mut ImageNode, With<TubeMask>>,
) {
    let size = window.size();
    if !nvg.enabled || size.min_element() < 1. {
        return;
    }
    let width = (MASK_HEIGHT as f32 * size.x / size.y).round().max(1.) as u32;
    let current = images.get(&mask.image).map(|i| i.width());
    if current != Some(width) {
        mask.image = images.add(tube_image(width, MASK_HEIGHT));
    }
}

#[derive(Resource, Debug, Clone)]
pub struct NightVision {
    pub enabled: bool,
    pub adapted_light: f32,
    pub normal_light: f32,
    pub glare: f32,
}

impl Default for NightVision {
    fn default() -> Self {
        Self {
            enabled: false,
            adapted_light: 1.0,
            normal_light: 1.0,
            glare: 0.0,
        }
    }
}

impl NightVision {
    pub fn toggle(&mut self, current_scene_light: f32) {
        self.enabled = !self.enabled;
        if self.enabled {
            // Brief startup bloom when switching the tube on in bright light.
            self.adapted_light = (current_scene_light * 0.45).clamp(0.15, 0.65);
            self.glare = (current_scene_light * 0.35).clamp(0.08, 0.40);
        } else {
            self.glare = 0.;
        }
    }

    pub fn step(&mut self, dt: f32, scene_light: f32, flash_intensity: f32) {
        let dt = dt.max(0.);
        // Smooth human eye adaptation across portico/doorway transitions (~0.55 s).
        let eye_rate = 1. - (-dt / 0.55).exp();
        self.normal_light += (scene_light - self.normal_light) * eye_rate;

        if !self.enabled {
            self.adapted_light = scene_light;
            self.glare = 0.;
            return;
        }
        // Cut gain faster than we build it. Keep the flash response immediate,
        // but reserve strong daylight bloom for a sudden, large change in light.
        let excess = (scene_light - self.adapted_light).max(0.);
        let seconds = if excess > 0. { 0.32 } else { 0.65 };
        let adapt_rate = 1. - (-dt / seconds).exp();
        self.adapted_light += (scene_light - self.adapted_light) * adapt_rate;

        let decay = (-dt / 0.28).exp();
        self.glare = (self.glare * decay)
            .max(excess * excess * 0.72)
            .max(flash_intensity * 0.65)
            .clamp(0., 0.85);
    }

    pub fn indoor_factor(&self) -> f32 {
        ((1.0 - self.normal_light) / 0.82).clamp(0.0, 1.0)
    }

    /// Target camera EV100: lower EV100 amplifies dark interiors while
    /// preserving highlight detail outdoors.
    pub fn exposure_ev100(&self) -> f32 {
        if !self.enabled {
            let indoor = self.indoor_factor();
            return NORMAL_EV100 - (NORMAL_EV100 - NORMAL_INDOOR_EV100) * indoor;
        }
        let t = self.adapted_light.clamp(0., 1.);
        NVG_INDOOR_EV100 + (NVG_OUTDOOR_EV100 - NVG_INDOOR_EV100) * t - self.glare * 0.32
    }

    pub fn normal_ambient(&self, base_brightness: f32) -> (f32, Color) {
        let indoor = self.indoor_factor();
        // Exposure also lifts the room. Keep the indirect fill low enough
        // to retain contrast between a soldier and a wall behind them.
        let brightness = base_brightness * (1.0 + 0.28 * indoor);
        let out_c = scene::color(NORMAL_AMBIENT_COLOR).to_srgba();
        let in_c = scene::color(0xdce2e8).to_srgba();
        let color = Color::srgb(
            out_c.red + (in_c.red - out_c.red) * indoor,
            out_c.green + (in_c.green - out_c.green) * indoor,
            out_c.blue + (in_c.blue - out_c.blue) * indoor,
        );
        (brightness, color)
    }

    pub fn overlay_alpha(&self) -> f32 {
        if !self.enabled {
            return 0.;
        }
        (0.025 + self.glare * 0.62).clamp(0., 0.62)
    }
}

/// Estimate ambient sky exposure at `eye`: returns ~0.18 under a solid ceiling
/// (dark interior) and 1.0 under open sky (bright outdoors).
pub fn scene_brightness(map: &Range, eye: Vec3) -> f32 {
    // Sample the sky above and the daylight entering from the sides. Stagger
    // the two rings so the probes cross a straight roof edge one at a time.
    // Keep them in world space so turning in place never changes the meter.
    let mut open = 0;
    for mut dir in [vec3(0.16, 1., 0.43), vec3(1.14, 1., 0.72)] {
        dir = dir.normalize();
        for _ in 0..4 {
            if map.ray(eye, dir, 18.).is_none() {
                open += 1;
            }
            dir = vec3(-dir.z, dir.y, dir.x);
        }
    }
    0.18 + 0.82 * (open as f32 / 8.)
}

pub fn spawn(commands: &mut Commands) {
    // Between the glare wash and the HUD, so readouts stay clear of the housing.
    commands.spawn((
        TubeMask,
        ImageNode::default(),
        GlobalZIndex(-40),
        bevy::ui::FocusPolicy::Pass,
        Node {
            position_type: PositionType::Absolute,
            display: Display::None,
            width: percent(100.),
            height: percent(100.),
            ..default()
        },
    ));
    // Fullscreen glare/phosphor wash strictly between WorldViewport (-100) and HUD (0).
    commands.spawn((
        GlareOverlay,
        GlobalZIndex(-50),
        bevy::ui::FocusPolicy::Pass,
        Node {
            position_type: PositionType::Absolute,
            display: Display::None,
            width: percent(100.),
            height: percent(100.),
            ..default()
        },
        BackgroundColor(Color::NONE),
    ));
    commands.spawn((
        NvgBadge,
        Text::new("NVG"),
        TextFont {
            font_size: 12.,
            ..default()
        },
        TextColor(scene::color(0x88ff9e)),
        Node {
            position_type: PositionType::Absolute,
            display: Display::None,
            top: px(14),
            left: px(hud_style::MARGIN),
            padding: UiRect::axes(px(10), px(4)),
            ..default()
        },
        BackgroundColor(hud_style::PANEL_BG),
        hud_style::panel_outline(Color::srgba(0.45, 1.0, 0.56, 0.55)),
        bevy::ui::FocusPolicy::Pass,
    ));
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update(
    time: Res<Time>,
    map: Res<Range>,
    p: Res<Player>,
    sky: Res<super::atmosphere::Sky>,
    flashes: Res<muzzle_flash::MuzzleFlashes>,
    mut nvg: ResMut<NightVision>,
    mut exposure: Single<&mut bevy::camera::Exposure, With<Camera3d>>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut viewport: Single<&mut ImageNode, With<WorldViewport>>,
    mut overlay: Single<
        (&mut Node, &mut BackgroundColor),
        (With<GlareOverlay>, Without<NvgBadge>, Without<TubeMask>),
    >,
    mut badge: Single<&mut Node, (With<NvgBadge>, Without<GlareOverlay>, Without<TubeMask>)>,
    mut tubes: Single<&mut Node, (With<TubeMask>, Without<GlareOverlay>, Without<NvgBadge>)>,
) {
    let scene_light = scene_brightness(&map, p.eye());
    let local_flash = if p.health.hp == 0 {
        0.
    } else {
        flashes.local.intensity()
    };
    let remote_flash = flashes
        .remotes
        .values()
        .map(muzzle_flash::FlashTimer::intensity)
        .fold(0.0f32, f32::max);
    let flash_intensity = local_flash.max(remote_flash * 0.75);

    nvg.step(time.delta_secs(), scene_light, flash_intensity);

    exposure.ev100 = nvg.exposure_ev100();
    if nvg.enabled {
        ambient.brightness = NVG_AMBIENT_BRIGHTNESS;
        ambient.color = scene::color(NVG_AMBIENT_COLOR);
        viewport.color = NVG_WORLD_TINT;
        overlay.0.display = Display::Flex;
        overlay.1.0 = Color::srgba(0.62, 1.0, 0.70, nvg.overlay_alpha());
        badge.display = Display::Flex;
        tubes.display = Display::Flex;
    } else {
        // The map's ambient light with the admin's time and weather (#491),
        // lifted by a storm's lightning.
        let base_ambient = sky.now.ambient_brightness + 9000. * sky.flash;
        let (brightness, color) = nvg.normal_ambient(base_ambient);
        let [r, g, b] = sky.now.ambient_tint;
        let c = color.to_srgba();
        ambient.brightness = brightness;
        ambient.color = Color::srgb(c.red * r, c.green * g, c.blue * b);
        viewport.color = Color::WHITE;
        overlay.0.display = Display::None;
        overlay.1.0 = Color::NONE;
        badge.display = Display::None;
        tubes.display = Display::None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_amplifies_low_light_and_restores_exact_normal_vision_when_off() {
        let mut nvg = NightVision::default();
        assert_eq!(nvg.exposure_ev100(), NORMAL_EV100);
        assert_eq!(nvg.overlay_alpha(), 0.);

        nvg.toggle(0.2);
        assert!(nvg.enabled);
        for _ in 0..60 {
            nvg.step(1. / 60., 0.2, 0.);
        }
        // Lower EV100 means brighter amplification in dark areas.
        assert!(nvg.exposure_ev100() < NORMAL_EV100 - 1.5);
        assert!(nvg.overlay_alpha() > 0.);

        // Switching off restores normal adapted exposure (no NVG amplification) and clears overlay.
        nvg.toggle(0.2);
        assert!(!nvg.enabled);
        assert!(
            (NORMAL_INDOOR_EV100..=NORMAL_EV100).contains(&nvg.exposure_ev100()),
            "expected normal adapted EV100, got {}",
            nvg.exposure_ev100()
        );
        assert_eq!(nvg.overlay_alpha(), 0.);
    }

    #[test]
    fn indoor_to_outdoor_transition_and_muzzle_flash_briefly_bloom_then_recover() {
        let mut nvg = NightVision::default();
        nvg.toggle(0.18);
        // Settle inside a dark interior.
        for _ in 0..120 {
            nvg.step(1. / 60., 0.18, 0.);
        }
        let settled_indoor_glare = nvg.glare;
        let settled_indoor_ev = nvg.exposure_ev100();
        assert!(settled_indoor_glare < 0.05);

        // Step suddenly into bright outdoor sunlight -> brief bloom spike.
        nvg.step(1. / 60., 1.0, 0.);
        let sun_bloom = nvg.glare;
        assert!(
            sun_bloom > 0.45,
            "expected bright outdoor bloom, got {sun_bloom}"
        );

        // Auto-gating adapts over ~2 seconds: glare drops and EV100 rises for outdoors.
        for _ in 0..180 {
            nvg.step(1. / 60., 1.0, 0.);
        }
        assert!(nvg.glare < 0.08);
        assert!(nvg.exposure_ev100() > settled_indoor_ev + 0.8);

        // A muzzle flash briefly spikes glare and then decays back down.
        nvg.step(1. / 60., 0.2, 1.0);
        assert!(nvg.glare > 0.55);
        for _ in 0..90 {
            nvg.step(1. / 60., 0.2, 0.);
        }
        assert!(nvg.glare < 0.08);
    }

    #[test]
    fn scene_brightness_distinguishes_embassy_interior_from_open_sky() {
        let map = Level::Embassy.build();
        let outdoor = scene_brightness(&map, vec3(0., 1.6, 0.));
        // Inside the west covered passage and Embassy hall (roofed interiors).
        let passage = scene_brightness(&map, vec3(-35., 1.6, -25.));
        let hall = scene_brightness(&map, vec3(0., 1.6, -25.));
        assert!(
            outdoor > passage + 0.5,
            "expected outdoor ({outdoor}) > passage ({passage})"
        );
        assert!(
            outdoor > hall + 0.5,
            "expected outdoor ({outdoor}) > hall ({hall})"
        );
    }

    #[test]
    fn crossing_the_embassy_portico_keeps_the_gate_visible_through_the_goggles() {
        let map = Level::Embassy.build();
        // Sprint through the west gap between the columns and back. The
        // old meter lost three of its five hits on the same frame.
        for hz in [30_i32, 64] {
            let mut nvg = NightVision {
                enabled: true,
                ..default()
            };
            let dt = 1. / hz as f32;
            let mut lowest_ev = nvg.exposure_ev100();
            for frame in 0..6 * hz {
                let z = -24. + (frame - 3 * hz).abs() as f32 * dt * 6.;
                let light = scene_brightness(&map, vec3(-3.18, 1.55, z));
                let ev = nvg.exposure_ev100();
                let opacity = nvg.overlay_alpha();
                nvg.step(dt, light, 0.);
                assert!(
                    (nvg.exposure_ev100() - ev).abs() < 0.05
                        && (nvg.overlay_alpha() - opacity).abs() < 0.035,
                    "abrupt change at z={z} and {hz} Hz, {ev} EV to {}, opacity {opacity} to {}",
                    nvg.exposure_ev100(),
                    nvg.overlay_alpha(),
                );
                lowest_ev = lowest_ev.min(nvg.exposure_ev100());
            }
            assert!(nvg.exposure_ev100() > lowest_ev + 0.8);
        }
    }

    #[test]
    fn ecs_update_toggles_camera_ambient_viewport_and_restores_normal_vision() {
        let mut app = App::new();
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f32(1. / 60.));
        app.insert_resource(time)
            .insert_resource(Level::Embassy.build())
            .insert_resource(Player {
                feet: vec3(0., 0., -25.),
                ..default()
            })
            .insert_resource(muzzle_flash::MuzzleFlashes::default())
            .init_resource::<super::super::atmosphere::Sky>()
            .init_resource::<Assets<Image>>()
            .insert_resource(NightVision::default())
            .insert_resource(GlobalAmbientLight {
                brightness: crate::weather::AMBIENT_BRIGHTNESS,
                color: scene::color(NORMAL_AMBIENT_COLOR),
                ..default()
            })
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn((
                    Camera3d::default(),
                    bevy::camera::Exposure {
                        ev100: NORMAL_EV100,
                    },
                ));
                commands.spawn((WorldViewport, ImageNode::default()));
                spawn(&mut commands);
            })
            .add_systems(Update, update);

        // The atmosphere system sets the sky from the map; do it here.
        let map_sky = crate::weather::Atmosphere::of_map(
            app.world().resource::<Range>().5.environment.as_ref(),
        );
        app.world_mut()
            .resource_mut::<super::super::atmosphere::Sky>()
            .now = map_sky;

        // Initially OFF -> normal vision.
        app.update();
        let normal_ambient = app
            .world()
            .resource::<Range>()
            .5
            .environment
            .as_ref()
            .and_then(|environment| environment.ambient_brightness)
            .expect("Embassy configures its normal ambient light");
        let check_normal_lighting = |app: &mut App| {
            let bright = app.world().resource::<GlobalAmbientLight>().brightness;
            assert!(
                (normal_ambient..=normal_ambient * 1.40).contains(&bright),
                "normal indoor ambient should stay balanced: {bright}"
            );
            let ev = app
                .world_mut()
                .query_filtered::<&bevy::camera::Exposure, With<Camera3d>>()
                .single(app.world())
                .unwrap()
                .ev100;
            assert!(
                (NORMAL_INDOOR_EV100..=NORMAL_EV100).contains(&ev),
                "normal EV100 should stay in indoor..outdoor range: {ev}"
            );
        };
        check_normal_lighting(&mut app);
        assert_eq!(
            app.world_mut()
                .query_filtered::<&Node, With<GlareOverlay>>()
                .single(app.world())
                .unwrap()
                .display,
            Display::None
        );

        // Toggle ON indoors -> amplified EV100, phosphor viewport tint, overlay & badge visible.
        app.world_mut().resource_mut::<NightVision>().toggle(0.18);
        app.update();
        assert!(
            app.world_mut()
                .query_filtered::<&bevy::camera::Exposure, With<Camera3d>>()
                .single(app.world())
                .unwrap()
                .ev100
                < NORMAL_EV100 - 1.0
        );
        assert_eq!(
            app.world_mut()
                .query_filtered::<&ImageNode, With<WorldViewport>>()
                .single(app.world())
                .unwrap()
                .color,
            NVG_WORLD_TINT
        );
        assert_eq!(
            app.world_mut()
                .query_filtered::<&Node, With<NvgBadge>>()
                .single(app.world())
                .unwrap()
                .display,
            Display::Flex
        );

        let tubes = |app: &mut App| {
            app.world_mut()
                .query_filtered::<&Node, With<TubeMask>>()
                .single(app.world())
                .unwrap()
                .display
        };
        assert_eq!(tubes(&mut app), Display::Flex);

        // Toggle OFF -> normal adapted vision restored.
        app.world_mut().resource_mut::<NightVision>().toggle(0.18);
        app.update();
        check_normal_lighting(&mut app);
        assert_eq!(
            app.world_mut()
                .query_filtered::<&ImageNode, With<WorldViewport>>()
                .single(app.world())
                .unwrap()
                .color,
            Color::WHITE
        );
        assert_eq!(
            app.world_mut()
                .query_filtered::<&Node, With<GlareOverlay>>()
                .single(app.world())
                .unwrap()
                .display,
            Display::None
        );
        assert_eq!(tubes(&mut app), Display::None);
    }

    #[test]
    fn indoor_outdoor_eye_adaptation_balances_embassy_hall_smoothly_without_jumps() {
        let mut nvg = NightVision::default();
        assert_eq!(nvg.exposure_ev100(), NORMAL_EV100);
        assert_eq!(nvg.normal_ambient(8000.).0, 8000.);

        // Walk from bright courtyard (1.0) into Embassy hall (0.18) at 60 Hz.
        let mut prev_ev = nvg.exposure_ev100();
        for _ in 0..120 {
            nvg.step(1. / 60., 0.18, 0.);
            let ev = nvg.exposure_ev100();
            assert!(
                (ev - prev_ev).abs() < 0.05,
                "abrupt EV jump entering hall: {prev_ev} -> {ev}"
            );
            prev_ev = ev;
        }
        assert!(
            nvg.exposure_ev100() < NORMAL_EV100 - 0.65,
            "hall should brighten smoothly: {}",
            nvg.exposure_ev100()
        );
        assert!(
            nvg.normal_ambient(8000.).0 > 10_000.,
            "indirect ambient bounce should lift indoors: {}",
            nvg.normal_ambient(8000.).0
        );

        // Walk back out through the portico into bright courtyard (1.0).
        for _ in 0..150 {
            nvg.step(1. / 60., 1.0, 0.);
            let ev = nvg.exposure_ev100();
            assert!(
                (ev - prev_ev).abs() < 0.05,
                "abrupt EV jump exiting hall: {prev_ev} -> {ev}"
            );
            prev_ev = ev;
        }
        assert!(
            (nvg.exposure_ev100() - NORMAL_EV100).abs() < 0.08,
            "courtyard exposure should restore cleanly: {}",
            nvg.exposure_ev100()
        );
    }

    #[test]
    fn goggle_tubes_frame_the_centre_and_black_out_the_edges() {
        for (width, height) in [(480, 270), (360, 270), (640, 270)] {
            let mask = tube_mask(width, height);
            let at = |x: u32, y: u32| mask[(y * width + x) as usize];
            let (cx, cy) = (width / 2, height / 2);
            let scale = (height as f32).min(width as f32 / 1.78);
            let tube = (0.36 * scale) as u32;
            // Clear through both tubes, barely shaded where they overlap.
            assert_eq!((at(cx - tube, cy), at(cx + tube, cy)), (0, 0));
            assert!(at(cx, cy) < 40, "{}", at(cx, cy));
            // The housing covers the corners and the notch above the bridge.
            assert_eq!(
                (at(0, 0), at(width - 1, height - 1), at(cx, 2)),
                (255, 255, 255)
            );
            // Rims darken before the housing starts.
            let rim = at(cx + tube + (0.45 * scale) as u32, cy);
            assert!(rim > 40 && rim < 255, "{rim}");
        }
    }
}
