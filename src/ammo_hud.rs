//! Dedicated combat HUD ammunition readout.
//!
//! Positioned above the bottom-right vitals panel so it stays visible while
//! moving, aiming and firing, independent of the bottom-left range status line
//! and without colliding with it on smaller windows.

use super::*;

#[derive(Component)]
pub struct AmmoPanel;
#[derive(Component)]
pub struct AmmoCount;
#[derive(Component)]
pub struct AmmoCapacity;
#[derive(Component)]
pub struct AmmoStatus;
#[derive(Component)]
pub struct AmmoBarFill;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AmmoTone {
    Normal,
    Low,
    Empty,
    Reloading,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LayoutMetrics {
    pub right: f32,
    pub bottom: f32,
    pub min_width: f32,
    pub pad_x: f32,
    pub pad_y: f32,
    pub count_size: f32,
    pub cap_size: f32,
    pub status_size: f32,
    pub bar_height: f32,
}

impl LayoutMetrics {
    pub fn for_window(width: f32, height: f32) -> Self {
        if width < 900. || height < 600. {
            Self {
                right: 12.,
                bottom: 150.,
                min_width: 118.,
                pad_x: 9.,
                pad_y: 6.,
                count_size: 24.,
                cap_size: 14.,
                status_size: 11.,
                bar_height: 3.,
            }
        } else {
            Self {
                right: 16.,
                bottom: 154.,
                min_width: 140.,
                pad_x: 12.,
                pad_y: 8.,
                count_size: 30.,
                cap_size: 16.,
                status_size: 12.,
                bar_height: 3.,
            }
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct AmmoPresentation {
    pub tone: AmmoTone,
    pub count_text: String,
    pub capacity_text: String,
    pub status_text: String,
    pub bar_fraction: f32,
}

pub fn low_threshold(capacity: u8) -> u8 {
    if capacity <= 1 {
        0
    } else {
        (capacity / 4).max(1)
    }
}

impl AmmoPresentation {
    pub fn from_state(
        readout: AmmoReadout,
        semi: bool,
        reload_progress: f32,
        reload_key: &str,
    ) -> Self {
        let tone = if readout.reloading {
            AmmoTone::Reloading
        } else if readout.capacity == 0 || readout.in_magazine == 0 {
            AmmoTone::Empty
        } else if readout.in_magazine <= low_threshold(readout.capacity) {
            AmmoTone::Low
        } else {
            AmmoTone::Normal
        };

        let count_text = if readout.capacity >= 10 {
            format!("{:02}", readout.in_magazine)
        } else {
            format!("{}", readout.in_magazine)
        };

        let capacity_text = match readout.reserve {
            Some(reserve) => format!("/ {}  |  {reserve}", readout.capacity),
            None => format!("/ {}", readout.capacity),
        };

        let fire_mode = match readout.held {
            WeaponSlot::Rifle if semi => "SEMI",
            WeaponSlot::Rifle => "AUTO",
            held => held.label(),
        };
        let status_text = match tone {
            AmmoTone::Reloading => "RELOADING".to_owned(),
            AmmoTone::Empty => {
                if readout.reserve == Some(0) {
                    "NO AMMO".to_owned()
                } else {
                    format!("EMPTY  /  {reload_key}")
                }
            }
            AmmoTone::Low => format!("LOW  /  {fire_mode}"),
            AmmoTone::Normal => fire_mode.to_owned(),
        };

        let bar_fraction = if readout.reloading {
            reload_progress.clamp(0., 1.)
        } else if readout.capacity == 0 {
            0.
        } else {
            (f32::from(readout.in_magazine) / f32::from(readout.capacity)).clamp(0., 1.)
        };

        Self {
            tone,
            count_text,
            capacity_text,
            status_text,
            bar_fraction,
        }
    }
}

fn palette(tone: AmmoTone) -> (Color, Color, Color, Color, Color) {
    match tone {
        AmmoTone::Normal => (
            scene::color(hud_style::TEXT_PRIMARY),
            scene::color(hud_style::TEXT_SECONDARY),
            scene::color(hud_style::TEXT_SECONDARY),
            scene::color(hud_style::ACCENT_NORMAL),
            hud_style::BORDER_NORMAL,
        ),
        AmmoTone::Low => (
            scene::color(hud_style::WARN_AMBER),
            scene::color(0xc9a36b),
            scene::color(hud_style::WARN_AMBER),
            scene::color(hud_style::WARN_AMBER),
            hud_style::BORDER_WARN,
        ),
        AmmoTone::Empty => (
            scene::color(hud_style::ALERT_RED),
            scene::color(0xc47b74),
            scene::color(0xff786b),
            scene::color(hud_style::ALERT_RED),
            hud_style::BORDER_ALERT,
        ),
        AmmoTone::Reloading => (
            scene::color(hud_style::TEXT_SECONDARY),
            scene::color(hud_style::TEXT_MUTED),
            scene::color(0xffc966),
            scene::color(0xffc966),
            hud_style::BORDER_WARN,
        ),
    }
}

pub fn spawn(commands: &mut Commands) {
    let layout = LayoutMetrics::for_window(1280., 720.);
    let (count_col, cap_col, status_col, bar_col, border_col) = palette(AmmoTone::Normal);
    commands
        .spawn((
            AmmoPanel,
            Node {
                position_type: PositionType::Absolute,
                right: px(layout.right),
                bottom: px(layout.bottom),
                min_width: px(layout.min_width),
                padding: UiRect::axes(px(layout.pad_x), px(layout.pad_y)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: px(4),
                ..default()
            },
            BackgroundColor(hud_style::PANEL_BG),
            hud_style::panel_outline(border_col),
            bevy::ui::FocusPolicy::Pass,
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    align_items: AlignItems::Baseline,
                    column_gap: px(6),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        AmmoCount,
                        Text::new(format!("{:02}", MAGAZINE_CAPACITY)),
                        TextFont {
                            font_size: layout.count_size,
                            ..default()
                        },
                        TextColor(count_col),
                    ));
                    row.spawn((
                        AmmoCapacity,
                        Text::new(format!("/ {}", MAGAZINE_CAPACITY)),
                        TextFont {
                            font_size: layout.cap_size,
                            ..default()
                        },
                        TextColor(cap_col),
                    ));
                });
            panel
                .spawn((
                    Node {
                        width: percent(100.),
                        height: px(layout.bar_height),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(1., 1., 1., 0.10)),
                ))
                .with_children(|track| {
                    track.spawn((
                        AmmoBarFill,
                        Node {
                            width: percent(100.),
                            height: percent(100.),
                            ..default()
                        },
                        BackgroundColor(bar_col),
                    ));
                });
            panel.spawn((
                AmmoStatus,
                Text::new("AUTO"),
                TextFont {
                    font_size: layout.status_size,
                    ..default()
                },
                TextColor(status_col),
            ));
        });
}

#[derive(PartialEq)]
pub struct CacheKey {
    readout: AmmoReadout,
    semi: bool,
    reload_step: u16,
    reload_key: String,
    compact: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn update(
    p: Res<Player>,
    c: Res<Controls>,
    prefs: Res<settings::Settings>,
    fixed: Res<Time<Fixed>>,
    window: Single<&Window>,
    mut panel: Single<(&mut Node, &mut Outline), (With<AmmoPanel>, Without<AmmoBarFill>)>,
    mut count: Single<
        (&mut Text, &mut TextFont, &mut TextColor),
        (With<AmmoCount>, Without<AmmoCapacity>, Without<AmmoStatus>),
    >,
    mut capacity: Single<
        (&mut Text, &mut TextFont, &mut TextColor),
        (With<AmmoCapacity>, Without<AmmoCount>, Without<AmmoStatus>),
    >,
    mut status: Single<
        (&mut Text, &mut TextFont, &mut TextColor),
        (With<AmmoStatus>, Without<AmmoCount>, Without<AmmoCapacity>),
    >,
    mut bar: Single<(&mut Node, &mut BackgroundColor), (With<AmmoBarFill>, Without<AmmoPanel>)>,
    mut last: Local<Option<CacheKey>>,
) {
    let readout = p.ammo_readout();
    let reload_progress = if readout.reloading {
        if c.reload_view.elapsed.is_some() {
            c.reload_view.progress(fixed.overstep_fraction())
        } else {
            (1. - p.reload / RELOAD_SECONDS).clamp(0., 1.)
        }
    } else {
        0.
    };
    let reload_key = prefs.label(KeyCode::KeyR).to_owned();
    let compact = window.width() < 900. || window.height() < 600.;
    let key = CacheKey {
        readout,
        semi: c.semi,
        reload_step: (reload_progress * 200.).round() as u16,
        reload_key: reload_key.clone(),
        compact,
    };
    if last.as_ref() == Some(&key) {
        return;
    }
    *last = Some(key);

    let layout = LayoutMetrics::for_window(window.width(), window.height());
    let view = AmmoPresentation::from_state(readout, c.semi, reload_progress, &reload_key);
    let (count_col, cap_col, status_col, bar_col, border_col) = palette(view.tone);

    panel.0.right = px(layout.right);
    panel.0.bottom = px(layout.bottom);
    panel.0.min_width = px(layout.min_width);
    panel.0.padding = UiRect::axes(px(layout.pad_x), px(layout.pad_y));
    panel.1.color = border_col;

    count.0 .0 = view.count_text;
    count.1.font_size = layout.count_size;
    count.2 .0 = count_col;

    capacity.0 .0 = view.capacity_text;
    capacity.1.font_size = layout.cap_size;
    capacity.2 .0 = cap_col;

    status.0 .0 = view.status_text;
    status.1.font_size = layout.status_size;
    status.2 .0 = status_col;

    bar.0.width = percent(view.bar_fraction * 100.);
    bar.1 .0 = bar_col;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ammo_readout_tracks_firing_low_empty_reload_and_respawn() {
        let map = Range::layout();
        let mut p = Player::default();
        assert_eq!(p.ammo_readout().in_magazine, MAGAZINE_CAPACITY);
        assert_eq!(p.ammo_readout().capacity, MAGAZINE_CAPACITY);

        let full = AmmoPresentation::from_state(p.ammo_readout(), false, 0., "R");
        assert_eq!(full.tone, AmmoTone::Normal);
        assert_eq!(full.count_text, "20");
        assert_eq!(full.capacity_text, "/ 20");
        assert_eq!(full.status_text, "AUTO");
        assert!((full.bar_fraction - 1.).abs() < 1e-5);

        // Fire down to low ammo (5 rounds left on a 20-round mag).
        for _ in 0..15 {
            p.cooldown = 0.;
            assert!(p.tick(&map, true, false, net::DT).is_some());
        }
        let low = AmmoPresentation::from_state(p.ammo_readout(), true, 0., "R");
        assert_eq!(low.tone, AmmoTone::Low);
        assert_eq!(low.count_text, "05");
        assert_eq!(low.status_text, "LOW  /  SEMI");
        assert!((low.bar_fraction - 0.25).abs() < 1e-5);

        // Fire remaining rounds until empty.
        for _ in 0..5 {
            p.cooldown = 0.;
            assert!(p.tick(&map, true, false, net::DT).is_some());
        }
        let empty = AmmoPresentation::from_state(p.ammo_readout(), false, 0., "G");
        assert_eq!(empty.tone, AmmoTone::Empty);
        assert_eq!(empty.count_text, "00");
        assert_eq!(empty.status_text, "EMPTY  /  G");
        assert_eq!(empty.bar_fraction, 0.);

        // Begin reload and verify reloading state + progress bar.
        p.tick(&map, false, true, net::DT);
        let reloading = AmmoPresentation::from_state(p.ammo_readout(), false, 0.5, "G");
        assert_eq!(reloading.tone, AmmoTone::Reloading);
        assert_eq!(reloading.status_text, "RELOADING");
        assert!((reloading.bar_fraction - 0.5).abs() < 1e-5);

        // Respawn restores full magazine and clears reload state.
        let respawned = Level::Range.spawn(0);
        let fresh = AmmoPresentation::from_state(respawned.ammo_readout(), false, 0., "R");
        assert_eq!(fresh.tone, AmmoTone::Normal);
        assert_eq!(fresh.count_text, "20");
        assert_eq!(fresh.bar_fraction, 1.);
    }

    #[test]
    fn ammo_readout_adapts_to_weapon_capacity_and_reserve() {
        // Sniper rifle with 5-round mag and reserve ammo.
        let sniper = AmmoPresentation::from_state(
            AmmoReadout {
                in_magazine: 5,
                capacity: 5,
                reserve: Some(25),
                reloading: false,
                held: WeaponSlot::Rifle,
            },
            true,
            0.,
            "R",
        );
        assert_eq!(sniper.tone, AmmoTone::Normal);
        assert_eq!(sniper.count_text, "5");
        assert_eq!(sniper.capacity_text, "/ 5  |  25");

        // Single-shot launcher: 1/1 is normal, not low.
        let launcher_loaded = AmmoPresentation::from_state(
            AmmoReadout {
                in_magazine: 1,
                capacity: 1,
                reserve: Some(3),
                reloading: false,
                held: WeaponSlot::Rifle,
            },
            true,
            0.,
            "R",
        );
        assert_eq!(launcher_loaded.tone, AmmoTone::Normal);

        // Completely dry weapon with zero reserve shows NO AMMO.
        let dry = AmmoPresentation::from_state(
            AmmoReadout {
                in_magazine: 0,
                capacity: 5,
                reserve: Some(0),
                reloading: false,
                held: WeaponSlot::Rifle,
            },
            true,
            0.,
            "R",
        );
        assert_eq!(dry.tone, AmmoTone::Empty);
        assert_eq!(dry.status_text, "NO AMMO");
    }

    #[test]
    fn small_window_layout_stays_compact_and_clears_vitals() {
        let small = LayoutMetrics::for_window(800., 480.);
        let standard = LayoutMetrics::for_window(1920., 1080.);
        assert!(small.count_size < standard.count_size);
        assert!(small.min_width < standard.min_width);
        // Vitals panel is anchored at bottom: 16 with a 112px body map + 16px padding (top = 144px).
        assert!(small.bottom > 144.);
        assert!(standard.bottom > 144.);
    }

    #[test]
    fn ecs_system_updates_panel_on_fire_reload_respawn_and_resize() {
        let mut app = App::new();
        app.insert_resource(Player::default())
            .insert_resource(Controls::default())
            .insert_resource(settings::Settings::default())
            .insert_resource(Time::<Fixed>::from_hz(64.))
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn(Window {
                    resolution: (1280, 720).into(),
                    ..default()
                });
                spawn(&mut commands);
            })
            .add_systems(Update, update);

        app.update();
        let read_ui = |world: &mut World| {
            let count = world
                .query_filtered::<(&Text, &TextFont), With<AmmoCount>>()
                .single(world)
                .unwrap();
            let count_text = count.0 .0.clone();
            let count_size = count.1.font_size;
            let status = world
                .query_filtered::<&Text, With<AmmoStatus>>()
                .single(world)
                .unwrap()
                .0
                .clone();
            let bar_w = world
                .query_filtered::<&Node, With<AmmoBarFill>>()
                .single(world)
                .unwrap()
                .width;
            (count_text, count_size, status, bar_w)
        };

        assert_eq!(
            read_ui(app.world_mut()),
            ("20".into(), 30., "AUTO".into(), percent(100.))
        );

        // Low ammo + semi-auto.
        app.world_mut().resource_mut::<Player>().ammo = 4;
        app.world_mut().resource_mut::<Controls>().semi = true;
        app.update();
        assert_eq!(
            read_ui(app.world_mut()),
            ("04".into(), 30., "LOW  /  SEMI".into(), percent(20.))
        );

        // Empty.
        app.world_mut().resource_mut::<Player>().ammo = 0;
        app.update();
        assert_eq!(
            read_ui(app.world_mut()),
            ("00".into(), 30., "EMPTY  /  R".into(), percent(0.))
        );

        // Reloading halfway.
        app.world_mut().resource_mut::<Player>().reload = RELOAD_SECONDS * 0.5;
        app.update();
        assert_eq!(
            read_ui(app.world_mut()),
            ("00".into(), 30., "RELOADING".into(), percent(50.))
        );

        // Respawn restores full magazine and compact window shrinks font size.
        *app.world_mut().resource_mut::<Player>() = Level::Range.spawn(0);
        app.world_mut().resource_mut::<Controls>().semi = false;
        app.world_mut()
            .query::<&mut Window>()
            .single_mut(app.world_mut())
            .unwrap()
            .resolution = (800, 480).into();
        app.update();
        assert_eq!(
            read_ui(app.world_mut()),
            ("20".into(), 24., "AUTO".into(), percent(100.))
        );
    }
}
