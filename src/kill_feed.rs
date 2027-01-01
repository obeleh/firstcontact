//! Kill feed at the top right, above the chat panel. Each row reads killer,
//! weapon, modifiers, victim; a death without a killer shows the victim and
//! its cause. Rows that involve the local player are highlighted and stay longer.

use super::{hud_style, match_hud, scene};
use crate::net::{self, Cause, Fighter, Kill};
use bevy::prelude::*;
use std::time::Instant;

/// Rows shown at once. Older rows leave first.
pub const ROWS: usize = 5;
/// Seconds a row stays at full opacity before it fades.
pub const SHOWN: f32 = 5.;
/// Extra seconds for a row that involves the local player.
pub const OWN_EXTRA: f32 = 1.5;
const FADE: f32 = 0.6;
const ROW_BG: Color = Color::srgba(0.015, 0.025, 0.02, 0.45);
const OWN_BG: Color = Color::srgba(0.06, 0.12, 0.09, 0.72);
const CHIP_BG: Color = Color::srgba(1., 1., 1., 0.14);

#[derive(Component)]
pub(super) struct Feed;

/// One row, keyed by when its kill arrived.
#[derive(Component)]
pub(super) struct Row {
    at: Instant,
    life: f32,
    own: bool,
}

/// A coloured part of a row at full opacity; the fade scales its alpha.
#[derive(Component)]
pub(super) struct Tint {
    row: Entity,
    color: Color,
}

pub(super) fn root() -> impl Bundle {
    (
        Feed,
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            row_gap: px(3),
            ..default()
        },
        bevy::ui::FocusPolicy::Pass,
    )
}

pub fn involves(kill: &Kill, me: u64) -> bool {
    kill.victim.id == me || kill.killer.as_ref().is_some_and(|k| k.id == me)
}

/// Seconds before a row starts to fade.
pub fn lifetime(kill: &Kill, me: u64) -> f32 {
    SHOWN + if involves(kill, me) { OWN_EXTRA } else { 0. }
}

pub fn opacity(age: f32, life: f32) -> f32 {
    ((life + FADE - age) / FADE).clamp(0., 1.)
}

/// The kills still on screen, oldest first, at most `ROWS`.
pub fn visible(kills: &[(Instant, Kill)], me: u64, now: Instant) -> Vec<&(Instant, Kill)> {
    let live: Vec<_> = kills
        .iter()
        .filter(|(at, kill)| {
            opacity(now.duration_since(*at).as_secs_f32(), lifetime(kill, me)) > 0.
        })
        .collect();
    live[live.len().saturating_sub(ROWS)..].to_vec()
}

/// Monochrome white kill-feed icons tinted and faded with their row (#134).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Rifle,
    Suppressed,
    Sniper,
    Pistol,
    Headshot,
    Wallbang,
    Grenade,
    Rocket,
    Smoke,
    Sensor,
    Fall,
    TeamSwitch,
    Suicide,
    /// A hot killstreak on the scoreboard (#284).
    Flame,
}

impl Icon {
    #[cfg(test)]
    pub const ALL: [Icon; 14] = [
        Icon::Rifle,
        Icon::Suppressed,
        Icon::Sniper,
        Icon::Pistol,
        Icon::Headshot,
        Icon::Wallbang,
        Icon::Grenade,
        Icon::Rocket,
        Icon::Smoke,
        Icon::Sensor,
        Icon::Fall,
        Icon::TeamSwitch,
        Icon::Suicide,
        Icon::Flame,
    ];

    /// Logical pixel size `(width, height)` in the HUD row.
    pub fn hud_size(self) -> (f32, f32) {
        match self {
            Icon::Rifle | Icon::Suppressed | Icon::Sniper | Icon::Rocket => (30., 14.),
            Icon::Pistol => (20., 14.),
            Icon::Flame => (10., 14.),
            _ => (15., 15.),
        }
    }

    /// Texture pixel dimensions `(width, height)` at 2x resolution for crisp scaling.
    pub fn tex_size(self) -> (u32, u32) {
        match self {
            Icon::Rifle | Icon::Suppressed | Icon::Sniper | Icon::Rocket => (60, 28),
            Icon::Pistol => (40, 28),
            Icon::Flame => (20, 28),
            _ => (30, 30),
        }
    }
}

/// The silhouette for a rifle's label, if it has one.
pub fn weapon_icon(label: &str) -> Option<Icon> {
    match label {
        "M16A4" | "M4A1" | "MK12" => Some(Icon::Rifle),
        "M4A1 SOPMOD" => Some(Icon::Suppressed),
        "M24 SWS" | "M82A1" => Some(Icon::Sniper),
        "M18" => Some(Icon::Pistol),
        _ => None,
    }
}

/// Maps a `Cause` to its primary icon (or fallback weapon text) and modifier icons (#134).
pub fn row_icons(cause: &Cause) -> (Option<Icon>, Option<&str>, Vec<Icon>) {
    match cause {
        Cause::Rifle {
            weapon,
            headshot,
            wallbang,
        } => {
            let primary = weapon_icon(weapon);
            let mut mods = Vec::new();
            if *wallbang {
                mods.push(Icon::Wallbang);
            }
            if *headshot {
                mods.push(Icon::Headshot);
            }
            let fallback = primary.is_none().then_some(weapon.as_str());
            (primary, fallback, mods)
        }
        Cause::Grenade => (Some(Icon::Grenade), None, vec![]),
        Cause::Rocket => (Some(Icon::Rocket), None, vec![]),
        Cause::Fall => (Some(Icon::Fall), None, vec![]),
        Cause::TeamSwitch => (Some(Icon::TeamSwitch), None, vec![]),
        Cause::Suicide => (Some(Icon::Suicide), None, vec![]),
    }
}

/// Rasterize a crisp white monochrome RGBA8 kill-feed icon (#134).
pub fn rasterize_icon(icon: Icon) -> Vec<u8> {
    let (w, h) = icon.tex_size();
    let mut data = vec![0u8; (w * h * 4) as usize];
    let set = |data: &mut [u8], x: i32, y: i32| {
        if x >= 0 && x < w as i32 && y >= 0 && y < h as i32 {
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            data[i] = 255;
            data[i + 1] = 255;
            data[i + 2] = 255;
            data[i + 3] = 255;
        }
    };
    let rect = |data: &mut [u8], x0: i32, y0: i32, x1: i32, y1: i32| {
        for y in y0..=y1 {
            for x in x0..=x1 {
                set(data, x, y);
            }
        }
    };
    let circle = |data: &mut [u8], cx: f32, cy: f32, r: f32, filled: bool| {
        let r2 = r * r;
        let inner2 = (r - 2.2).max(0.0).powi(2);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let d2 = (x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2);
                if d2 <= r2 && (filled || d2 >= inner2) {
                    set(data, x, y);
                }
            }
        }
    };

    match icon {
        Icon::Rifle => {
            rect(&mut data, 3, 12, 13, 17);
            rect(&mut data, 3, 11, 7, 19);
            rect(&mut data, 14, 10, 31, 16);
            rect(&mut data, 18, 7, 29, 9);
            rect(&mut data, 32, 11, 45, 15);
            rect(&mut data, 46, 12, 56, 14);
            rect(&mut data, 48, 8, 50, 12);
            rect(&mut data, 18, 17, 21, 22);
            rect(&mut data, 27, 17, 31, 24);
        }
        Icon::Suppressed => {
            // A short carbine: slim stock, carry handle, magazine and
            // foregrip, then the suppressor, thicker than the barrel.
            rect(&mut data, 1, 10, 4, 18);
            rect(&mut data, 5, 11, 11, 13);
            rect(&mut data, 12, 10, 25, 15);
            rect(&mut data, 14, 5, 23, 6);
            rect(&mut data, 14, 7, 15, 9);
            rect(&mut data, 22, 7, 23, 9);
            rect(&mut data, 13, 16, 16, 21);
            rect(&mut data, 21, 16, 25, 23);
            rect(&mut data, 26, 10, 36, 14);
            rect(&mut data, 31, 15, 33, 21);
            rect(&mut data, 36, 6, 37, 9);
            rect(&mut data, 37, 12, 41, 13);
            rect(&mut data, 42, 9, 58, 16);
        }
        Icon::Sniper => {
            rect(&mut data, 2, 13, 14, 18);
            rect(&mut data, 2, 12, 6, 20);
            rect(&mut data, 15, 12, 33, 16);
            rect(&mut data, 18, 6, 34, 9);
            rect(&mut data, 22, 9, 24, 12);
            rect(&mut data, 30, 9, 32, 12);
            rect(&mut data, 34, 13, 55, 15);
            rect(&mut data, 55, 12, 58, 16);
            rect(&mut data, 40, 16, 42, 23);
            rect(&mut data, 25, 17, 29, 21);
        }
        Icon::Pistol => {
            // Sights, slide and frame, then the trigger guard and a raked grip.
            rect(&mut data, 5, 3, 7, 4);
            rect(&mut data, 33, 3, 34, 4);
            rect(&mut data, 4, 5, 36, 10);
            rect(&mut data, 3, 12, 31, 14);
            rect(&mut data, 15, 20, 22, 21);
            rect(&mut data, 22, 15, 23, 21);
            rect(&mut data, 17, 15, 18, 17);
            for y in 15..=26 {
                let back = 6 - (y - 15) / 3;
                rect(&mut data, back, y, back + 8, y);
            }
        }
        Icon::Headshot => {
            circle(&mut data, 15.0, 15.0, 10.5, false);
            circle(&mut data, 15.0, 15.0, 4.2, true);
            rect(&mut data, 14, 1, 15, 7);
            rect(&mut data, 14, 22, 15, 28);
            rect(&mut data, 1, 14, 7, 15);
            rect(&mut data, 22, 14, 28, 15);
        }
        Icon::Wallbang => {
            rect(&mut data, 13, 4, 17, 25);
            rect(&mut data, 3, 13, 11, 16);
            rect(&mut data, 19, 13, 24, 16);
            rect(&mut data, 24, 11, 26, 18);
            rect(&mut data, 26, 13, 28, 16);
        }
        Icon::Grenade => {
            circle(&mut data, 15.0, 18.0, 8.2, true);
            rect(&mut data, 12, 6, 17, 10);
            rect(&mut data, 18, 6, 22, 13);
            circle(&mut data, 10.0, 8.0, 2.8, false);
        }
        Icon::Rocket => {
            // In flight to the right: a pointed nose behind a gap, swept
            // tail fins and the motor's trail.
            for y in 0..h as i32 {
                for x in 0..w as i32 {
                    let (px, off) = (x as f32 + 0.5, (y as f32 + 0.5 - 14.).abs());
                    let half = match px {
                        18.0..42.0 => 4.,
                        44.0..58.0 => 5. * (1. - ((px - 44.) / 14.).powi(2)),
                        _ => 0.,
                    };
                    // Each fin leans back from the body to its tip.
                    let fin = (4. ..12.).contains(&off)
                        && (15. - (off - 4.) * 0.3..27. - (off - 4.) * 1.3).contains(&px);
                    if off < half || fin {
                        set(&mut data, x, y);
                    }
                }
            }
            rect(&mut data, 14, 12, 17, 15);
            rect(&mut data, 2, 13, 11, 14);
            rect(&mut data, 5, 9, 10, 10);
            rect(&mut data, 5, 17, 10, 18);
        }
        Icon::Smoke => {
            rect(&mut data, 10, 12, 20, 27);
            rect(&mut data, 12, 8, 18, 11);
            circle(&mut data, 17., 6., 3., true);
            circle(&mut data, 22., 4., 3., true);
        }
        Icon::Sensor => {
            circle(&mut data, 15., 15., 12., false);
            circle(&mut data, 15., 15., 6., false);
            rect(&mut data, 14, 2, 16, 16);
        }
        Icon::Fall => {
            rect(&mut data, 13, 4, 16, 18);
            rect(&mut data, 9, 14, 20, 16);
            rect(&mut data, 11, 17, 18, 19);
            rect(&mut data, 13, 20, 16, 21);
            rect(&mut data, 4, 24, 25, 26);
        }
        Icon::TeamSwitch => {
            rect(&mut data, 6, 9, 21, 11);
            rect(&mut data, 19, 6, 21, 14);
            rect(&mut data, 22, 8, 24, 12);
            rect(&mut data, 8, 18, 23, 20);
            rect(&mut data, 8, 15, 10, 23);
            rect(&mut data, 5, 17, 7, 21);
        }
        Icon::Flame => {
            // A teardrop: round base, tapering to a tip bent to one side,
            // with a hollow core so it reads as a flame at 10x14.
            for y in 0..h as i32 {
                for x in 0..w as i32 {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let base = (px - 10.).powi(2) + (py - 19.).powi(2) <= 7.5f32.powi(2);
                    let rise = (19. - py) / 17.;
                    let tip = (0. ..1.).contains(&rise) && {
                        let centre = 10. + 3. * rise * rise;
                        (px - centre).abs() <= 7.5 * (1. - rise)
                    };
                    let core = (px - 10.).powi(2) + (py - 21.).powi(2) <= 3.2f32.powi(2);
                    if (base || tip) && !core {
                        set(&mut data, x, y);
                    }
                }
            }
        }
        Icon::Suicide => {
            circle(&mut data, 15.0, 12.5, 8.5, true);
            rect(&mut data, 10, 19, 19, 25);
            for (ex, ey) in [(11, 12), (18, 12)] {
                for y in (ey - 1)..=(ey + 2) {
                    for x in (ex - 1)..=(ex + 1) {
                        let i = ((y as u32 * w + x as u32) * 4) as usize;
                        data[i + 3] = 0;
                    }
                }
            }
        }
    }
    data
}

#[derive(Default)]
pub(super) struct IconCache {
    handles: std::collections::HashMap<Icon, Handle<Image>>,
}

impl IconCache {
    pub(super) fn get(&mut self, icon: Icon, images: &mut Assets<Image>) -> Handle<Image> {
        self.handles
            .entry(icon)
            .or_insert_with(|| {
                use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
                let (w, h) = icon.tex_size();
                images.add(Image::new(
                    Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                    TextureDimension::D2,
                    rasterize_icon(icon),
                    TextureFormat::Rgba8UnormSrgb,
                    default(),
                ))
            })
            .clone()
    }
}

fn name_color(fighter: &Fighter, me: u64) -> Color {
    match fighter.team {
        Some(team) => match_hud::team_color(team),
        None if fighter.id == me => scene::color(hud_style::ACCENT_NORMAL),
        None => scene::color(hud_style::TEXT_PRIMARY),
    }
}

fn spawn_row(
    feed: &mut ChildSpawnerCommands,
    at: Instant,
    kill: &Kill,
    me: u64,
    icons: &mut IconCache,
    images: &mut Assets<Image>,
) {
    let own = involves(kill, me);
    let mut row = feed.spawn((
        Row {
            at,
            life: lifetime(kill, me),
            own,
        },
        Node {
            align_items: AlignItems::Center,
            column_gap: px(6),
            padding: UiRect::axes(px(8), px(3)),
            ..default()
        },
        BackgroundColor(if own { OWN_BG } else { ROW_BG }),
        bevy::ui::FocusPolicy::Pass,
    ));
    let id = row.id();
    if own {
        row.insert(hud_style::panel_outline(scene::color(
            hud_style::ACCENT_NORMAL,
        )));
    }
    let font = |size: f32| TextFont {
        font_size: FontSize::Px(size),
        ..default()
    };
    let (primary_icon, fallback_text, mod_icons) = row_icons(&kill.cause);
    let modifier = scene::color(hud_style::WARN_AMBER);
    row.with_children(|row| {
        let name = |row: &mut ChildSpawnerCommands, fighter: &Fighter| {
            let color = name_color(fighter, me);
            row.spawn((
                Text::new(fighter.name.clone()),
                font(13.),
                TextColor(color),
                Tint { row: id, color },
            ));
        };
        let chip = |row: &mut ChildSpawnerCommands, text: &str, color: Color| {
            row.spawn((
                Node {
                    padding: UiRect::axes(px(5), px(1)),
                    ..default()
                },
                BackgroundColor(CHIP_BG),
                Tint {
                    row: id,
                    color: CHIP_BG,
                },
            ))
            .with_child((
                Text::new(text),
                font(11.),
                TextColor(color),
                Tint { row: id, color },
            ));
        };
        let mut glyph = |row: &mut ChildSpawnerCommands, icon: Icon, color: Color| {
            let (w, h) = icon.hud_size();
            let handle = icons.get(icon, images);
            row.spawn((
                Node {
                    width: px(w),
                    height: px(h),
                    ..default()
                },
                ImageNode::new(handle).with_color(color),
                Tint { row: id, color },
            ));
        };
        if let Some(killer) = &kill.killer {
            name(row, killer);
        }
        if let Some(icon) = primary_icon {
            glyph(row, icon, Color::WHITE);
        } else if let Some(text) = fallback_text {
            chip(row, text, Color::WHITE);
        }
        for icon in mod_icons {
            glyph(row, icon, modifier);
        }
        name(row, &kill.victim);
    });
}

#[allow(clippy::type_complexity)]
pub(super) fn update(
    mut commands: Commands,
    // A recording being watched supplies its own kills (#417).
    (link, watch, mut epoch): (
        Option<Res<net::Client>>,
        Res<super::watch::Watch>,
        Local<Option<Instant>>,
    ),
    feed: Single<(Entity, &mut Node), With<Feed>>,
    mut rows: Query<(Entity, &Row, &mut BackgroundColor, Option<&mut Outline>)>,
    mut tints: Query<
        (
            &Tint,
            Option<&mut TextColor>,
            Option<&mut BackgroundColor>,
            Option<&mut ImageNode>,
        ),
        Without<Row>,
    >,
    mut icons: Local<IconCache>,
    mut images: ResMut<Assets<Image>>,
) {
    let (root, mut node) = feed.into_inner();
    // A recording being watched shows its own kills on its own clock, so
    // rows fade with playback and hold still while it is paused (#417).
    let epoch = *epoch.get_or_insert_with(Instant::now);
    let at =
        |tick: u64| epoch + std::time::Duration::from_secs_f64(tick as f64 * f64::from(net::DT));
    let (kills, me, now) = match (watch.feed(), &link) {
        (Some(played), _) => (
            std::borrow::Cow::Owned(
                played
                    .kills
                    .iter()
                    .map(|(t, k)| (at(*t), k.clone()))
                    .collect(),
            ),
            played.me,
            at(played.tick),
        ),
        (None, Some(link)) => (
            std::borrow::Cow::Borrowed(link.kills()),
            link.id,
            Instant::now(),
        ),
        (None, None) => {
            node.display = Display::None;
            return;
        }
    };
    node.display = Display::Flex;
    let shown = visible(&kills, me, now);
    let current: Vec<_> = rows.iter().map(|(_, row, ..)| row.at).collect();
    if current.iter().ne(shown.iter().map(|(at, _)| at)) {
        for (entity, ..) in &rows {
            commands.entity(entity).despawn();
        }
        commands.entity(root).with_children(|feed| {
            for (at, kill) in &shown {
                spawn_row(feed, *at, kill, me, &mut icons, &mut images);
            }
        });
        return;
    }
    let fade = |row: &Row| opacity(now.duration_since(row.at).as_secs_f32(), row.life);
    let faded = |color: Color, alpha: f32| color.with_alpha(color.alpha() * alpha);
    for (_, row, mut background, outline) in &mut rows {
        let alpha = fade(row);
        background.0 = faded(if row.own { OWN_BG } else { ROW_BG }, alpha);
        if let Some(mut outline) = outline {
            outline.color = faded(scene::color(hud_style::ACCENT_NORMAL), alpha);
        }
    }
    for (tint, mut text, mut background, mut image) in &mut tints {
        let Ok((_, row, ..)) = rows.get(tint.row) else {
            continue;
        };
        let color = faded(tint.color, fade(row));
        let image = image.as_deref_mut();
        apply_tint(color, text.as_deref_mut(), image, background.as_deref_mut());
    }
}

/// Fades one tinted part of a row: a label's text, an icon's image or a
/// chip's background. Every UI node has a background, so an icon's stays
/// clear and only its image takes the colour (#142).
fn apply_tint(
    color: Color,
    text: Option<&mut TextColor>,
    image: Option<&mut ImageNode>,
    background: Option<&mut BackgroundColor>,
) {
    if let Some(text) = text {
        text.0 = color;
    } else if let Some(image) = image {
        image.color = color;
    } else if let Some(background) = background {
        background.0 = color;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::Team;
    use std::time::Duration;

    fn fighter(id: u64) -> Fighter {
        Fighter {
            id,
            name: format!("P{id}"),
            team: Some(Team::Gold),
        }
    }

    fn kill(killer: Option<u64>, victim: u64) -> Kill {
        Kill {
            killer: killer.map(fighter),
            cause: Cause::Fall,
            victim: fighter(victim),
        }
    }

    #[test]
    fn rows_fade_after_their_time_and_own_rows_stay_longer() {
        let start = Instant::now();
        let kills = vec![(start, kill(Some(2), 3)), (start, kill(Some(1), 2))];
        let at = |s: f32| start + Duration::from_secs_f32(s);
        assert_eq!(visible(&kills, 1, at(4.)).len(), 2);
        assert!(opacity(SHOWN + 0.3, SHOWN) < 1.);
        let late = visible(&kills, 1, at(SHOWN + 1.));
        assert_eq!(late.len(), 1);
        assert_eq!(late[0].1.killer.as_ref().map(|k| k.id), Some(1));
        assert!(visible(&kills, 1, at(SHOWN + OWN_EXTRA + 1.)).is_empty());
    }

    #[test]
    fn feed_caps_rows_and_keeps_the_newest() {
        let now = Instant::now();
        let kills: Vec<_> = (0..8).map(|i| (now, kill(Some(10 + i), 20 + i))).collect();
        let shown = visible(&kills, 1, now);
        assert_eq!(shown.len(), ROWS);
        assert_eq!(shown[0].1.victim.id, 23);
        assert_eq!(shown[ROWS - 1].1.victim.id, 27);
    }

    #[test]
    fn fading_an_icon_tints_its_image_and_keeps_its_background_clear() {
        let tint = Color::srgba(1., 0.8, 0.2, 0.5);
        let mut image = ImageNode::default();
        let mut background = BackgroundColor::default();
        apply_tint(tint, None, Some(&mut image), Some(&mut background));
        assert_eq!(image.color, tint);
        assert_eq!(background.0, BackgroundColor::default().0);

        let mut chip = BackgroundColor::default();
        apply_tint(tint, None, None, Some(&mut chip));
        assert_eq!(chip.0, tint);

        let mut label = TextColor::default();
        let mut label_background = BackgroundColor::default();
        apply_tint(tint, Some(&mut label), None, Some(&mut label_background));
        assert_eq!(label.0, tint);
        assert_eq!(label_background.0, BackgroundColor::default().0);
    }

    #[test]
    fn icons_cover_every_cause_modifier_and_rasterize_white_monochrome() {
        let hs_wb = Cause::Rifle {
            weapon: "M16A4".into(),
            headshot: true,
            wallbang: true,
        };
        assert_eq!(
            row_icons(&hs_wb),
            (
                Some(Icon::Rifle),
                None,
                vec![Icon::Wallbang, Icon::Headshot]
            )
        );
        let sniper = Cause::Rifle {
            weapon: "M24 SWS".into(),
            headshot: true,
            wallbang: false,
        };
        assert_eq!(
            row_icons(&sniper),
            (Some(Icon::Sniper), None, vec![Icon::Headshot])
        );
        let socom = Cause::Rifle {
            weapon: crate::sim::RifleVariant::Suppressed.specs().label.into(),
            headshot: false,
            wallbang: false,
        };
        assert_eq!(row_icons(&socom), (Some(Icon::Suppressed), None, vec![]));
        let pistol = Cause::Rifle {
            weapon: crate::sim::RifleVariant::Pistol.specs().label.into(),
            headshot: true,
            wallbang: false,
        };
        assert_eq!(
            row_icons(&pistol),
            (Some(Icon::Pistol), None, vec![Icon::Headshot])
        );
        let custom = Cause::Rifle {
            weapon: "MP5".into(),
            headshot: false,
            wallbang: false,
        };
        assert_eq!(row_icons(&custom), (None, Some("MP5"), vec![]));
        assert_eq!(
            row_icons(&Cause::Grenade),
            (Some(Icon::Grenade), None, vec![])
        );
        assert_eq!(
            row_icons(&Cause::Rocket),
            (Some(Icon::Rocket), None, vec![])
        );
        assert_eq!(row_icons(&Cause::Fall), (Some(Icon::Fall), None, vec![]));
        assert_eq!(
            row_icons(&Cause::TeamSwitch),
            (Some(Icon::TeamSwitch), None, vec![])
        );
        assert_eq!(
            row_icons(&Cause::Suicide),
            (Some(Icon::Suicide), None, vec![])
        );

        for icon in Icon::ALL {
            let (w, h) = icon.tex_size();
            let px = rasterize_icon(icon);
            assert_eq!(px.len(), (w * h * 4) as usize);
            let lit = px.chunks_exact(4).filter(|c| c[3] == 255).count();
            assert!(lit > 20, "icon {icon:?} should have visible pixels");
            assert_eq!(
                px[3], 0,
                "icon {icon:?} top-left corner should be transparent"
            );
        }
    }
}
