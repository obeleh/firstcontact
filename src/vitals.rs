//! Rear-view body map. Screen left corresponds to the player's left.
use super::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use injury::{Health, Region};

#[derive(Component)]
pub struct BodyMap;
#[derive(Component)]
pub struct Readout;

const WIDTH: u32 = 144;
const HEIGHT: u32 = 288;

// Half-silhouette contours, mirrored for paired limbs. Each row describes
// the inner and outer edge at a height measured down from the crown.
fn region(x: f32, y: f32) -> Option<Region> {
    use Region::*;
    let x = x.abs();
    let inside = |rows: &[(f32, f32, f32)]| {
        rows.windows(2).any(|p| {
            let [(a, l, r), (b, m, n)] = [p[0], p[1]];
            if y < a || y >= b {
                return false;
            }
            let t = (y - a) / (b - a);
            x >= l.lerp(m, t) && x <= r.lerp(n, t)
        })
    };
    if inside(&[
        (2., 0., 3.),
        (4., 0., 6.),
        (8., 0., 7.),
        (14., 0., 6.5),
        (19., 0., 4.),
        (21., 0., 4.),
    ]) {
        return Some(Head);
    }
    if inside(&[
        (22., 0., 5.),
        (26., 0., 14.),
        (36., 0., 13.),
        (44., 0., 10.5),
    ]) {
        return Some(Chest);
    }
    if inside(&[(45., 0., 10.5), (51., 0., 10.), (58., 0., 11.5)]) {
        return Some(Abdomen);
    }
    if inside(&[(59., 0., 12.), (66., 0., 13.), (71., 0., 12.)]) {
        return Some(Pelvis);
    }
    if inside(&[
        (26., 15., 16.),
        (29., 15., 20.),
        (36., 14.5, 21.),
        (48., 17., 22.),
    ]) {
        return Some(UpperArm);
    }
    if inside(&[
        (49., 17., 22.5),
        (55., 17., 24.),
        (68., 21., 25.),
        (71., 20., 26.),
        (76., 22., 27.),
        (79., 24., 26.),
    ]) {
        return Some(Forearm);
    }
    if inside(&[
        (72., 1., 12.5),
        (81., 2., 13.),
        (92., 4., 13.5),
        (102., 6., 13.),
    ]) {
        return Some(Thigh);
    }
    if inside(&[
        (103., 6., 13.),
        (111., 6., 15.),
        (119., 8., 15.),
        (133., 10., 14.),
        (139., 9., 18.),
        (142., 9., 17.),
    ]) {
        return Some(Shin);
    }
    None
}

fn tint(h: Health, part: Region, right: bool) -> [u8; 4] {
    if h.wounds & part.bit(right) != 0 {
        return [255, 32, 28, 255];
    }
    let loss = 1. - f32::from(h.hp) / 100.;
    [
        211. + 24. * loss,
        235. - 174. * loss,
        222. - 177. * loss,
        255.,
    ]
    .map(|v| v as u8)
}

fn pixels(h: Health) -> Vec<u8> {
    let mut data = vec![0; (WIDTH * HEIGHT * 4) as usize];
    for (i, pixel) in data.chunks_exact_mut(4).enumerate() {
        let x = (i as u32 % WIDTH) as f32 * 0.5 - 35.75;
        let y = (i as u32 / WIDTH) as f32 * 0.5 + 0.25;
        if let Some(part) = region(x, y) {
            pixel.copy_from_slice(&tint(h, part, x > 0.));
        }
    }
    data
}

pub fn spawn(commands: &mut Commands, images: &mut Assets<Image>) {
    let image = images.add(Image::new(
        Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels(default()),
        TextureFormat::Rgba8UnormSrgb,
        default(),
    ));
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(16),
                bottom: px(16),
                align_items: AlignItems::Center,
                padding: UiRect::all(px(8)),
                column_gap: px(6),
                ..default()
            },
            BackgroundColor(Color::srgba(0.025, 0.04, 0.035, 0.83)),
            bevy::ui::FocusPolicy::Pass,
        ))
        .with_children(|panel| {
            panel.spawn((
                BodyMap,
                ImageNode::new(image),
                Node {
                    width: px(56),
                    height: px(112),
                    ..default()
                },
            ));
            panel.spawn((
                Readout,
                Text::new("100 HP"),
                TextFont {
                    font_size: 15.,
                    ..default()
                },
                TextColor(scene::color(0xd3ebde)),
            ));
        });
}

pub fn update(
    p: Res<Player>,
    body: Single<&ImageNode, With<BodyMap>>,
    mut text: Single<(&mut Text, &mut TextColor), With<Readout>>,
    mut images: ResMut<Assets<Image>>,
    mut last: Local<Option<(u8, u16, Option<Region>)>>,
) {
    let h = p.health;
    let key = Some((h.hp, h.wounds, h.last));
    if *last == key {
        return;
    }
    let Some(image) = images.get_mut(&body.image) else {
        return;
    };
    *last = key;
    image.data = Some(pixels(h));
    let (label, color) = &mut *text;
    color.0 = scene::color(if h.hp == 100 { 0xd3ebde } else { 0xffb49a });
    label.0 = format!("{} HP", h.hp);
    if let Some(part) = h.last {
        label.0.push_str(&format!("\n{} hit", part.label()));
    }
    if h.hp == 0 {
        label.0.push_str("\nDOWN");
        return;
    }
    if h.legs > 0 {
        label.0.push_str("\nSlow walk\nNo sprint or jump");
    }
    if h.arms > 0 {
        label.0.push_str("\nUnsteady aim");
    }
}

#[test]
fn wounds_stack_by_side_and_clear_on_respawn() {
    let mut h = Health::default();
    let healthy = tint(h, Region::Chest, false);
    h.wound(Region::Forearm, true);
    h.wound(Region::Shin, false);
    assert_eq!(tint(h, Region::Forearm, true), [255, 32, 28, 255]);
    assert_eq!(tint(h, Region::Shin, false), [255, 32, 28, 255]);
    assert_ne!(tint(h, Region::Shin, true), tint(h, Region::Shin, false));
    assert!(tint(h, Region::Chest, false)[1] < healthy[1]);
    assert_eq!(tint(Health::default(), Region::Shin, false), healthy);
}
