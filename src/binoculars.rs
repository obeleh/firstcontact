//! Tactical binoculars (#680): every soldier carries them. Aim looks
//! through two round lenses with a stepped zoom, a rangefinder reads the
//! distance to whatever sits under the centre, and the trigger marks that
//! spot for the team. Marks show in the world and on the minimap.
//!
//! Sits with the scope picture above the night-vision housing and below
//! the HUD, so readouts stay legible through the lenses.

use super::*;

#[derive(Component)]
pub struct BinocularMask;

#[derive(Component)]
pub struct Readout;

/// Binocular state the client keeps: the zoom step, the marks shown to
/// this player and, offline, the player's own mark.
#[derive(Resource, Default)]
pub struct Binoculars {
    /// Index into [`sim::BINOCULAR_ZOOMS`].
    pub zoom: usize,
    /// The player's and their team's marks: from the server online, the
    /// local mark offline.
    pub marks: Vec<Vec3>,
    /// Offline, the player's own mark and when it was placed.
    pub offline: Option<(Vec3, f32)>,
}

impl Binoculars {
    pub fn magnification(&self) -> f32 {
        sim::BINOCULAR_ZOOMS[self.zoom.min(sim::BINOCULAR_ZOOMS.len() - 1)]
    }

    /// Wheel up zooms in, wheel down out, stopping at either end.
    pub fn step(&mut self, step: i8) {
        let top = sim::BINOCULAR_ZOOMS.len() - 1;
        self.zoom = if step < 0 {
            (self.zoom + 1).min(top)
        } else {
            self.zoom.saturating_sub(1)
        };
    }

    /// Offline marks expire on the same clock as the server's.
    pub fn place_offline(&mut self, at: Vec3, now: f32) {
        self.offline = Some((at, now));
    }

    fn offline_marks(&mut self, now: f32) -> Vec<Vec3> {
        self.offline = self
            .offline
            .filter(|&(_, set)| now - set < sim::MARK_SECONDS);
        self.offline.map(|(at, _)| at).into_iter().collect()
    }
}

/// The field of view through binoculars `magnification` times as strong
/// as the bare eye's `base`, blended in as they come up (`raised` 0 to 1).
pub fn fov(base: f32, magnification: f32, raised: f32) -> f32 {
    let narrow = 2. * ((base / 2.).tan() / magnification).atan();
    base + (narrow - base) * raised.clamp(0., 1.)
}

const MASK_HEIGHT: u32 = 360;

/// Opacity for each pixel of a `width` x `height` view, row by row: dark
/// outside two overlapping round lenses, with a thin crosshair and range
/// ticks in the middle.
fn binocular_mask(width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as f32, height as f32);
    let centre = vec2(w / 2., h / 2.);
    let radius = 0.45 * h;
    let apart = 0.34 * h;
    let mut alpha = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let p = vec2(x as f32 + 0.5, y as f32 + 0.5) - centre;
            let d = (p - vec2(-apart, 0.))
                .length()
                .min((p - vec2(apart, 0.)).length())
                / radius;
            let rim = ((d - 0.93) / 0.07).clamp(0., 1.);
            let thin = 0.0016 * h;
            let cross = (p.y.abs() < thin && p.x.abs() < 0.12 * h)
                || (p.x.abs() < thin && p.y.abs() < 0.12 * h && p.y.abs() > 0.02 * h);
            // Range ticks under the centre, one every 3% of the height.
            let ticks = p.y > 0.04 * h
                && p.y < 0.16 * h
                && (p.y / (0.03 * h)).fract() < 0.1
                && p.x.abs() < 0.015 * h;
            let line = if cross || ticks { 0.85 } else { 0. };
            alpha.push((rim.max(line) * 255.).round() as u8);
        }
    }
    alpha
}

fn mask_image(width: u32, height: u32) -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        binocular_mask(width, height)
            .into_iter()
            .flat_map(|a| [0, 0, 0, a])
            .collect(),
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

pub fn spawn(commands: &mut Commands) {
    commands.spawn((
        BinocularMask,
        ImageNode::default(),
        GlobalZIndex(-30),
        bevy::ui::FocusPolicy::Pass,
        Node {
            position_type: PositionType::Absolute,
            display: Display::None,
            width: percent(100.),
            height: percent(100.),
            ..default()
        },
    ));
    commands.spawn((
        Readout,
        Text::default(),
        TextFont::from_font_size(16.),
        TextColor(scene::color(hud_style::WARN_AMBER)),
        TextShadow::default(),
        GlobalZIndex(-20),
        bevy::ui::FocusPolicy::Pass,
        Node {
            position_type: PositionType::Absolute,
            display: Display::None,
            left: percent(50.),
            top: percent(66.),
            width: px(240),
            margin: UiRect::left(px(-120)),
            justify_content: JustifyContent::Center,
            ..default()
        },
        TextLayout::new_with_justify(Justify::Center),
    ));
}

/// The rangefinder's line: the zoom step and the distance to the spot under
/// the centre, or dashes when the line of sight ends in open sky.
pub fn readout(magnification: f32, range: Option<f32>) -> String {
    match range {
        Some(metres) => format!("{magnification:.0}x   RANGE {metres:.0} m"),
        None => format!("{magnification:.0}x   RANGE ---"),
    }
}

/// Shows the lenses and the rangefinder while the player looks through the
/// binoculars, and gathers the marks to draw.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update(
    p: Res<Player>,
    map: Res<Range>,
    link: Option<Res<net::Client>>,
    watch: Res<super::watch::Watch>,
    killcam: Res<super::killcam::Killcam>,
    c: Res<Controls>,
    window: Single<&Window>,
    mut state: ResMut<Binoculars>,
    mut images: ResMut<Assets<Image>>,
    mut mask: Single<(&mut ImageNode, &mut Node), (With<BinocularMask>, Without<Readout>)>,
    mut text: Single<(&mut Text, &mut Node), (With<Readout>, Without<BinocularMask>)>,
) {
    state.marks = match link.as_deref() {
        Some(link) => link.marks.clone(),
        None => state.offline_marks(c.elapsed),
    };
    let replaying = watch.open || killcam.replay.is_some();
    let up = !replaying && p.health.hp > 0 && p.binoculars_up();
    let display = if up { Display::Flex } else { Display::None };
    mask.1.display = display;
    text.1.display = display;
    if !up {
        return;
    }
    let size = window.size();
    if size.min_element() >= 1. {
        let width = (MASK_HEIGHT as f32 * size.x / size.y).round().max(1.) as u32;
        if images.get(&mask.0.image).map(|i| i.width()) != Some(width) {
            mask.0.image = images.add(mask_image(width, MASK_HEIGHT));
        }
    }
    let range = p.binocular_target(&map).map(|at| p.eye().distance(at));
    text.0.0 = readout(state.magnification(), range);
}

/// Draws each mark as an amber post with a diamond on top, so the team can
/// find it across the map.
pub fn draw_marks(state: Res<Binoculars>, mut gizmos: Gizmos) {
    let amber = scene::color(hud_style::WARN_AMBER);
    for &at in &state.marks {
        let top = at + Vec3::Y * 2.5;
        gizmos.line(at, top, amber);
        let r = 0.35;
        let corners = [
            top + Vec3::Y * r,
            top + Vec3::X * r,
            top - Vec3::Y * r,
            top - Vec3::X * r,
            top + Vec3::Y * r,
        ];
        gizmos.linestrip(corners, amber);
        gizmos.sphere(at, 0.12, amber);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_steps_narrow_the_view_by_their_magnification() {
        let base = 1.05;
        assert_eq!(fov(base, 8., 0.), base, "lowered, the view is unchanged");
        for mag in sim::BINOCULAR_ZOOMS {
            let narrow = fov(base, mag, 1.);
            let ratio = (base / 2.).tan() / (narrow / 2.).tan();
            assert!((ratio - mag).abs() < 1e-3, "{mag}x gave {ratio}");
        }
        let halfway = fov(base, 8., 0.5);
        assert!(halfway < base && halfway > fov(base, 8., 1.));
    }

    #[test]
    fn the_wheel_steps_through_the_zooms_and_stops_at_either_end() {
        let mut b = Binoculars::default();
        assert_eq!(b.magnification(), 4.);
        b.step(-1);
        assert_eq!(b.magnification(), 8.);
        b.step(-1);
        b.step(-1);
        assert_eq!(b.magnification(), 12., "stops at the strongest");
        b.step(1);
        b.step(1);
        b.step(1);
        assert_eq!(b.magnification(), 4., "stops at the weakest");
    }

    #[test]
    fn an_offline_mark_expires_with_the_server_clock() {
        let mut b = Binoculars::default();
        b.place_offline(Vec3::ONE, 10.);
        assert_eq!(b.offline_marks(10. + sim::MARK_SECONDS - 0.1), [Vec3::ONE]);
        b.place_offline(Vec3::X, 20.);
        assert_eq!(b.offline_marks(21.), [Vec3::X], "a new mark replaces it");
        assert!(b.offline_marks(20. + sim::MARK_SECONDS).is_empty());
    }

    #[test]
    fn the_rangefinder_reads_metres_or_dashes_for_open_sky() {
        assert_eq!(readout(8., Some(245.4)), "8x   RANGE 245 m");
        assert_eq!(readout(12., None), "12x   RANGE ---");
    }

    #[test]
    fn two_lenses_are_clear_beside_the_centre_and_dark_outside() {
        let (w, h) = (640u32, 360u32);
        let mask = binocular_mask(w, h);
        let at = |x: u32, y: u32| mask[(y * w + x) as usize];
        let (cx, cy) = (w / 2, h / 2);
        assert_eq!(at(cx + 30, cy - 30), 0, "clear in the middle");
        assert_eq!(at(cx - 200, cy - 40), 0, "the left lens is clear");
        assert_eq!(at(cx + 200, cy - 40), 0, "the right lens is clear");
        assert_eq!(at(5, 5), 255, "dark in the corner");
        assert_eq!(at(cx, 2), 255, "dark above, where the lenses meet");
        assert!(at(cx + 20, cy) > 200, "a crosshair crosses the centre");
        assert_eq!(at(cx + 1, cy + 1), 0, "the crosshair is thin");
    }
}
