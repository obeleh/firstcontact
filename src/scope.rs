//! Rifle scope picture: a round field of view with a fine crosshair and
//! heavy outer posts, shown while a scoped rifle is aimed through its scope,
//! and a breath bar while breath is held.
//!
//! Sits above the night-vision housing (`GlobalZIndex(-40)`) and below the
//! HUD (`GlobalZIndex(0)`), so readouts stay legible through the scope.

use super::*;

#[derive(Component)]
pub struct ScopeMask;

#[derive(Component)]
pub struct BreathBar;

#[derive(Component)]
pub struct BreathFill;

const MASK_HEIGHT: u32 = 360;

/// Opacity for each pixel of a `width` x `height` view, row by row: dark
/// outside the round lens, a thin crosshair inside it, and posts that
/// thicken towards the rim.
fn scope_mask(width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as f32, height as f32);
    let centre = vec2(w / 2., h / 2.);
    let radius = 0.47 * h;
    let mut alpha = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let p = vec2(x as f32 + 0.5, y as f32 + 0.5) - centre;
            let d = p.length() / radius;
            // A soft rim, as the eye sits a little off the exit pupil.
            let rim = ((d - 0.94) / 0.06).clamp(0., 1.);
            let (along, across) = if p.x.abs() < p.y.abs() {
                (p.y.abs(), p.x.abs())
            } else {
                (p.x.abs(), p.y.abs())
            };
            let half_width = if along > 0.55 * radius {
                0.012 * h
            } else {
                0.0016 * h
            };
            let line = if across < half_width { 0.92 } else { 0. };
            alpha.push((rim.max(line) * 255.).round() as u8);
        }
    }
    alpha
}

fn scope_image(width: u32, height: u32) -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        scope_mask(width, height)
            .into_iter()
            .flat_map(|a| [0, 0, 0, a])
            .collect(),
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

pub fn spawn(commands: &mut Commands) {
    commands.spawn((
        ScopeMask,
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
    commands
        .spawn((
            BreathBar,
            GlobalZIndex(-20),
            bevy::ui::FocusPolicy::Pass,
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                left: percent(50.),
                bottom: percent(12.),
                width: px(120),
                height: px(4),
                margin: UiRect::left(px(-60)),
                ..default()
            },
            BackgroundColor(Color::srgba(1., 1., 1., 0.18)),
        ))
        .with_child((
            BreathFill,
            Node {
                width: percent(100.),
                height: percent(100.),
                ..default()
            },
            BackgroundColor(scene::color(hud_style::ACCENT_NORMAL)),
        ));
}

/// The MK12 has an optic but keeps its own spread and movement rules. It
/// sways and steadies on a held breath like the sniper rifles, if less (#614).
pub(super) fn through_optic(p: &Player) -> bool {
    p.scoped()
        || (p.slot == WeaponSlot::Rifle && p.rifle == RifleVariant::Marksman && p.ads > SCOPE_ADS)
}

/// Shows the scope while aimed through it, redrawn when the window's aspect
/// ratio changes, and the breath left while breath is held or recovering.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update(
    p: Res<Player>,
    watch: Res<super::watch::Watch>,
    killcam: Res<super::killcam::Killcam>,
    window: Single<&Window>,
    mut images: ResMut<Assets<Image>>,
    mut mask: Single<(&mut ImageNode, &mut Node), (With<ScopeMask>, Without<BreathBar>)>,
    mut bar: Single<&mut Node, (With<BreathBar>, Without<ScopeMask>, Without<BreathFill>)>,
    mut fill: Single<&mut Node, (With<BreathFill>, Without<ScopeMask>, Without<BreathBar>)>,
) {
    // A replay shows the scope while the watched soldier aims through it,
    // and the killcam while the killer does (#561).
    let replaying = watch.replaying() || killcam.replay.is_some();
    let scoped = if watch.open {
        watch.scoped()
    } else if killcam.replay.is_some() {
        killcam.scoped()
    } else {
        !replaying && p.health.hp > 0 && through_optic(&p)
    };
    let display = if scoped { Display::Flex } else { Display::None };
    mask.1.display = display;
    let size = window.size();
    if scoped && size.min_element() >= 1. {
        let width = (MASK_HEIGHT as f32 * size.x / size.y).round().max(1.) as u32;
        if images.get(&mask.0.image).map(|i| i.width()) != Some(width) {
            mask.0.image = images.add(scope_image(width, MASK_HEIGHT));
        }
    }
    let looking = scoped || (p.health.hp > 0 && p.rocket_sight_up());
    let breathing =
        !replaying && looking && p.optic_up() && (p.steady || p.breath < BREATH_SECONDS);
    bar.display = if breathing {
        Display::Flex
    } else {
        Display::None
    };
    fill.width = percent(100. * p.breath / BREATH_SECONDS);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mk12_uses_the_scope_picture_without_sniper_handling() {
        use RifleVariant::*;
        for rifle in [Service, Carbine, Marksman, SniperBolt, SniperHeavy] {
            let mut player = Player { rifle, ..default() };
            player.ads = SCOPE_ADS;
            assert!(!through_optic(&player));
            player.ads = 1.;
            assert_eq!(
                through_optic(&player),
                matches!(rifle, Marksman | SniperBolt | SniperHeavy)
            );
            assert_eq!(player.scoped(), matches!(rifle, SniperBolt | SniperHeavy));
            player.slot = WeaponSlot::Frag;
            assert!(!through_optic(&player));
        }
    }

    #[test]
    fn the_lens_is_clear_round_and_crossed_by_thin_lines_and_heavy_posts() {
        let (w, h) = (640u32, 360u32);
        let mask = scope_mask(w, h);
        let at = |x: u32, y: u32| mask[(y * w + x) as usize];
        let (cx, cy) = (w / 2, h / 2);
        assert_eq!(at(cx + 20, cy + 20), 0, "clear between the lines");
        assert_eq!(at(5, 5), 255, "dark outside the lens");
        assert_eq!(at(cx + 140, cy - 60), 0, "clear near the rim");
        assert_eq!(
            at(cx + 130, cy + 130),
            255,
            "the lens is round, not a square"
        );
        for offset in 0..=6 {
            for x in [cx - 1 - offset, cx + offset] {
                assert!(at(x, cy) > 200 && at(x, cy - 1) > 200);
            }
            for y in [cy - 1 - offset, cy + offset] {
                assert!(at(cx, y) > 200 && at(cx - 1, y) > 200);
            }
        }
        assert_eq!(at(cx + 1, cy + 1), 0, "no thick dot at the intersection");
        assert!(at(cx + 40, cy) > 200, "a fine line crosses the lens");
        assert!(at(cx + 40, cy + 2) == 0, "the inner line is thin");
        assert!(at(cx + 120, cy + 3) > 200, "posts thicken near the rim");
    }
}
