//! Toggleable night vision goggles with indoor/outdoor auto-gating and
//! muzzle-flash glare.
//!
//! Renders strictly above the 3D `WorldImage` (`GlobalZIndex(-100)`) and below
//! all HUD/reticle layers (`GlobalZIndex(0)`), so the HUD and reticle always
//! remain sharp and readable.

use super::*;

pub const NORMAL_EV100: f32 = 13.25;
pub const NORMAL_INDOOR_EV100: f32 = 12.55;
// Ambient light also colours grazing reflections on paint and rubber.
// Match the old daylight luminance without adding blue to every material.
pub const NORMAL_AMBIENT_COLOR: u32 = 0xd9d9d9;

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

/// The tube's flare at a full, face-on muzzle flash: a brief wash that leaves
/// the target and cover readable (#541).
const FLARE_PEAK: f32 = 0.5;
/// How fast a flare fades, in seconds: gone well before the next round of
/// automatic fire.
const FLARE_SECONDS: f32 = 0.08;
/// How much the tube cuts its flare gain for each recent flash it has seen,
/// so sustained fire never builds into a washout.
const FIRE_FATIGUE: f32 = 0.6;
/// How long the tube remembers gunfire, in seconds.
const FIRE_MEMORY: f32 = 0.7;

fn ramp(from: f32, to: f32, x: f32) -> f32 {
    let u = ((x - from) / (to - from)).clamp(0., 1.);
    u * u * (3. - 2. * u)
}

/// Transmission at a point relative to the centre, in viewport units.
/// Use exactly the same aperture for the overlay and remote flash metering.
pub(super) fn tube_transmission(offset: Vec2, size: Vec2) -> f32 {
    let scale = size.y.min(size.x / 1.78);
    let nearest = vec2(0.36 * scale, 0.);
    let d = offset.abs().distance(nearest) / (0.5 * scale);
    1. - (0.4 * ramp(0.6, 1., d) + 0.6 * ramp(0.95, 1., d))
}

/// Housing opacity for each pixel of a `width` x `height` view, row by row.
/// The tubes stay round on any aspect ratio and darken towards their rims.
fn tube_mask(width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as f32, height as f32);
    let size = vec2(w, h);
    let mut alpha = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
            let dark = 1. - tube_transmission(p - size * 0.5, size);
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
    /// The bloom from a sudden step into bright light.
    pub glare: f32,
    /// The brief flare from the muzzle flashes the tube sees (#541).
    pub flare: f32,
    /// Recent gunfire the tube has seen, in flashes. Its flare gain backs
    /// off as this rises.
    pub fire_load: f32,
}

impl Default for NightVision {
    fn default() -> Self {
        Self {
            enabled: false,
            adapted_light: 1.0,
            normal_light: 1.0,
            glare: 0.0,
            flare: 0.0,
            fire_load: 0.0,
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
        self.flare = 0.;
        self.fire_load = 0.;
    }

    /// Advances the tube by `dt` in `scene_light`, with `flash` the strength
    /// of the muzzle flashes in view, from
    /// [`muzzle_flash::MuzzleFlashes::glare`].
    pub fn step(&mut self, dt: f32, scene_light: f32, flash: f32) {
        let dt = dt.max(0.);
        // Smooth human eye adaptation across portico/doorway transitions (~0.55 s).
        let eye_rate = 1. - (-dt / 0.55).exp();
        self.normal_light += (scene_light - self.normal_light) * eye_rate;

        if !self.enabled {
            self.adapted_light = scene_light;
            self.glare = 0.;
            self.flare = 0.;
            self.fire_load = 0.;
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
            .clamp(0., 0.85);

        // A flash flares the tube only briefly, and the tube cuts its gain
        // under sustained fire, so a burst reads as a flicker, not a wash.
        let flash = flash.clamp(0., 1.);
        let gain = 1. / (1. + FIRE_FATIGUE * self.fire_load);
        self.flare = (self.flare * (-dt / FLARE_SECONDS).exp()).max(flash * FLARE_PEAK * gain);
        self.fire_load =
            self.fire_load * (-dt / FIRE_MEMORY).exp() + flash * dt / muzzle_flash::FLASH_DURATION;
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
        let in_c = scene::color(0xe1e1e1).to_srgba();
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
        (0.025 + self.glare * 0.62 + self.flare * 0.45).clamp(0., 0.62)
    }
}

/// How much brighter than the room night vision shows a person, as a share
/// of its ambient light: enough to pick them out of the gloom, too little to
/// glow (#541).
const PERSON_LIFT: f32 = 0.35;

/// A finish's own emissive colour, emissive texture and exposure weight.
type Emission = (LinearRgba, Option<Handle<Image>>, f32);

/// The finishes of everyone's soldiers, which night vision lifts a little
/// above their surroundings, as warm bodies read through real goggles.
#[derive(Resource, Default)]
pub struct PersonFinishes {
    /// Each finish with its own emissive colour, texture and exposure
    /// weight, to restore.
    originals: std::collections::HashMap<AssetId<StandardMaterial>, Emission>,
    lit: bool,
}

impl PersonFinishes {
    fn light(&self, id: AssetId<StandardMaterial>, material: &mut StandardMaterial) {
        let Some((emissive, texture, weight)) = self.originals.get(&id) else {
            return;
        };
        if self.lit {
            // Through the camera's exposure, like the room's own light, so
            // the lift stays a share of it however the goggles adapt.
            let base = material.base_color.to_linear();
            material.emissive = *emissive + base * (NVG_AMBIENT_BRIGHTNESS * PERSON_LIFT);
            material.emissive_texture = material.base_color_texture.clone();
            material.emissive_exposure_weight = 1.;
        } else {
            material.emissive = *emissive;
            material.emissive_texture = texture.clone();
            material.emissive_exposure_weight = *weight;
        }
    }
}

/// Collects the finishes of soldiers as they load and lifts them while the
/// goggles are on (#541).
#[allow(clippy::type_complexity)]
pub fn lift_people(
    nvg: Res<NightVision>,
    mut finishes: ResMut<PersonFinishes>,
    added: Query<
        (Entity, &MeshMaterial3d<StandardMaterial>),
        (
            Added<MeshMaterial3d<StandardMaterial>>,
            Without<kit::TeamBand>,
        ),
    >,
    parents: Query<&ChildOf>,
    people: Query<(), Or<(With<kit::Remote>, With<kit::Dummy>)>>,
    rifles: Query<(), With<rifle_models::RifleLook>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (entity, material) in &added {
        let id = material.id();
        // The rifle finishes are shared with the first-person rifle.
        let person = parents.iter_ancestors(entity).any(|p| people.contains(p));
        let rifle = parents.iter_ancestors(entity).any(|p| rifles.contains(p));
        if finishes.originals.contains_key(&id) || !person || rifle {
            continue;
        }
        let Some(mut finish) = materials.get_mut(id) else {
            continue;
        };
        if finish.unlit {
            continue;
        }
        finishes.originals.insert(
            id,
            (
                finish.emissive,
                finish.emissive_texture.clone(),
                finish.emissive_exposure_weight,
            ),
        );
        finishes.light(id, &mut finish);
    }
    if finishes.lit != nvg.enabled {
        finishes.lit = nvg.enabled;
        let ids: Vec<_> = finishes.originals.keys().copied().collect();
        for id in ids {
            if let Some(mut finish) = materials.get_mut(id) {
                finishes.light(id, &mut finish);
            }
        }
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
            font_size: FontSize::Px(12.),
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
    viewport: Single<&mut ImageNode, With<WorldViewport>>,
    mut overlay: Single<
        (&mut Node, &mut BackgroundColor),
        (With<GlareOverlay>, Without<NvgBadge>, Without<TubeMask>),
    >,
    badge: Single<&mut Node, (With<NvgBadge>, Without<GlareOverlay>, Without<TubeMask>)>,
    tubes: Single<&mut Node, (With<TubeMask>, Without<GlareOverlay>, Without<NvgBadge>)>,
) {
    let scene_light = scene_brightness(&map, p.eye());
    let flash = if p.health.hp == 0 { 0. } else { flashes.glare };
    nvg.step(time.delta_secs(), scene_light, flash);

    // Keep the existing layout until the goggles actually change state.
    let display = if nvg.enabled {
        Display::Flex
    } else {
        Display::None
    };
    for node in [overlay.0.reborrow(), badge.into_inner(), tubes.into_inner()] {
        node.map_unchanged(|n| &mut n.display).set_if_neq(display);
    }
    let tint = if nvg.enabled {
        NVG_WORLD_TINT
    } else {
        Color::WHITE
    };
    viewport
        .into_inner()
        .map_unchanged(|image| &mut image.color)
        .set_if_neq(tint);
    exposure.ev100 = nvg.exposure_ev100();
    if nvg.enabled {
        ambient.brightness = NVG_AMBIENT_BRIGHTNESS;
        ambient.color = scene::color(NVG_AMBIENT_COLOR);
        overlay.1.set_if_neq(BackgroundColor(Color::srgba(
            0.62,
            1.0,
            0.70,
            nvg.overlay_alpha(),
        )));
    } else {
        // The map's ambient light with the admin's time and weather (#491),
        // lifted by a storm's lightning.
        let base_ambient = sky.now.ambient_brightness + 9000. * sky.flash;
        let (brightness, color) = nvg.normal_ambient(base_ambient);
        let [r, g, b] = sky.now.ambient_tint;
        let c = color.to_srgba();
        ambient.brightness = brightness;
        ambient.color = Color::srgb(c.red * r, c.green * g, c.blue * b);
        overlay.1.set_if_neq(BackgroundColor(Color::NONE));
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

        // A muzzle flash briefly flares the tube and then decays back down.
        nvg.step(1. / 60., 0.2, 1.0);
        assert!(nvg.flare > 0.4 && nvg.glare < 0.08);
        for _ in 0..90 {
            nvg.step(1. / 60., 0.2, 0.);
        }
        assert!(nvg.flare < 0.01);
    }

    /// The goggles' overlay through `seconds` of fire every `interval`, a
    /// frame at a time, with the shooter's flash as the muzzle-flash module
    /// reports it.
    fn overlay_under_fire(interval: f32, seconds: f32) -> Vec<f32> {
        let dt = 1. / 60.;
        let mut nvg = NightVision::default();
        nvg.toggle(0.18);
        for _ in 0..120 {
            nvg.step(dt, 0.18, 0.);
        }
        let mut flash = muzzle_flash::FlashTimer::default();
        let mut next = 0.;
        let mut alphas = vec![];
        for frame in 0..(seconds / dt) as usize {
            let now = frame as f32 * dt;
            if now >= next {
                flash.trigger();
                next += interval;
            }
            nvg.step(dt, 0.18, flash.intensity() * 0.8);
            flash.step(dt);
            alphas.push(nvg.overlay_alpha());
        }
        alphas
    }

    #[test]
    fn a_shot_flares_the_goggles_briefly_and_a_burst_never_washes_them_out() {
        let rest = {
            let mut nvg = NightVision::default();
            nvg.toggle(0.18);
            for _ in 0..120 {
                nvg.step(1. / 60., 0.18, 0.);
            }
            nvg.overlay_alpha()
        };
        // One sniper round: a noticeable flare that leaves the view readable
        // and is gone within a third of a second.
        let single = overlay_under_fire(10., 1.);
        let peak = single.iter().copied().fold(0., f32::max);
        assert!(peak > rest + 0.12 && peak < 0.3, "flare {peak} over {rest}");
        assert!(single[20] < rest + 0.01, "faded: {}", single[20]);

        // A three-second burst at 640 rounds a minute: after the first round
        // the tube backs off, so the wash neither builds nor pulses hard.
        let burst = overlay_under_fire(60. / 640., 3.);
        let last = &burst[120..];
        let high = last.iter().copied().fold(0., f32::max);
        let low = last.iter().copied().fold(1., f32::min);
        assert!(
            high < peak * 0.6,
            "sustained fire washes out: {high} vs {peak}"
        );
        assert!(high - low < 0.06, "brightness swings {low}..{high}");
    }

    #[test]
    fn night_vision_lifts_people_a_little_and_only_while_it_is_on() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .init_resource::<NightVision>()
            .init_resource::<PersonFinishes>()
            .add_systems(Update, lift_people);
        let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
        let cloth = materials.add(StandardMaterial {
            base_color: Color::srgb(0.5, 0.52, 0.45),
            ..default()
        });
        let wall = materials.add(StandardMaterial {
            base_color: Color::srgb(0.5, 0.52, 0.45),
            ..default()
        });
        app.world_mut()
            .spawn(kit::Dummy::new(0))
            .with_children(|body| {
                body.spawn((Mesh3d::default(), MeshMaterial3d(cloth.clone())));
            });
        app.world_mut()
            .spawn((Mesh3d::default(), MeshMaterial3d(wall.clone())));
        let glow = |app: &App, handle: &Handle<StandardMaterial>| {
            let m = app
                .world()
                .resource::<Assets<StandardMaterial>>()
                .get(handle)
                .unwrap();
            m.emissive.to_vec3().max_element() / NVG_AMBIENT_BRIGHTNESS
        };
        app.update();
        assert_eq!((glow(&app, &cloth), glow(&app, &wall)), (0., 0.));
        app.world_mut().resource_mut::<NightVision>().enabled = true;
        app.update();
        let lift = glow(&app, &cloth);
        // A fifth of the ambient light, put through the camera's exposure.
        assert!(lift > 0.02 && lift < 0.1, "a subtle lift: {lift}");
        let weight = |app: &App| {
            let materials = app.world().resource::<Assets<StandardMaterial>>();
            materials.get(&cloth).unwrap().emissive_exposure_weight
        };
        assert_eq!(weight(&app), 1.);
        assert_eq!(glow(&app, &wall), 0., "the room keeps its light");
        app.world_mut().resource_mut::<NightVision>().enabled = false;
        app.update();
        assert_eq!(glow(&app, &cloth), 0., "normal vision is unchanged");
        assert_eq!(weight(&app), 0.);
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

        // A second frame with unchanged goggles must leave the layout clean.
        app.world_mut().clear_trackers();
        app.update();
        let world = app.world_mut();
        assert_eq!(
            world
                .query_filtered::<Entity, Changed<Node>>()
                .iter(world)
                .count(),
            0
        );
        assert_eq!(
            world
                .query_filtered::<Entity, (With<WorldViewport>, Changed<ImageNode>)>()
                .iter(world)
                .count(),
            0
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
