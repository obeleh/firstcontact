//! Killcam (#252): after a rifle or grenade kill, the camera replays the
//! last five seconds from the killer's eyes, with their crosshair, name,
//! weapon and the hits that brought you down, and their health and rounds
//! left as the replay runs (#341), which the bottom-right health and ammo
//! HUD show too (#414). A fall, a team switch or your own grenade has
//! no killer to watch, so those deaths keep the plain death view.
use super::{Controls, Sound, hud_style, muzzle_flash, rifle_report, scene};
use crate::injury::Health;
use crate::net::{self, Cause, DT, Kill, Pose};
use crate::playback::Recording;
use crate::sim::{Player, Range, RifleVariant};
use bevy::prelude::*;

/// Seconds of the death view before the replay starts.
pub const DELAY: f32 = 1.5;
/// Seconds replayed up to the fatal tick, and after it.
pub const LEAD: f32 = 5.;
pub const TAIL: f32 = 0.5;
/// Seconds to wait past [`DELAY`] for the kill report before giving up.
const KILL_WAIT: f32 = 1.;

#[derive(Resource, Default)]
pub struct Killcam {
    /// Seconds since the player went down, until the replay starts.
    down: Option<f32>,
    pub replay: Option<Replay>,
    /// This death's replay has played, been skipped or has nothing to show.
    done: bool,
}

pub struct Replay {
    pub killer: u64,
    pub name: String,
    pub weapon: String,
    pub hits: u32,
    pub damage: u32,
    /// The rifle the killer last fired in the replay, which sets the
    /// magazine size the ammo HUD shows (#414). `None` when they fired none.
    rifle: Option<RifleVariant>,
    /// Server tick of the first replayed frame.
    start: u64,
    /// Ticks replayed so far.
    ticks: u64,
}

impl Killcam {
    /// This death's replay has played, been skipped or has nothing to show.
    pub fn finished(&self) -> bool {
        self.done
    }
}

impl Replay {
    pub fn length() -> u64 {
        ((LEAD + TAIL) / DT).round() as u64
    }
    pub fn progress(&self) -> f32 {
        self.ticks as f32 / Self::length() as f32
    }
    /// The replayed server tick, `fraction` of the way to the next one.
    pub fn tick(&self, fraction: f32) -> f64 {
        (self.start + self.ticks) as f64 + f64::from(fraction)
    }
}

/// The replay of `kill`, when someone else made it.
pub fn replay(kill: &Kill, me: u64, recording: &Recording) -> Option<Replay> {
    let killer = kill.killer.as_ref().filter(|k| k.id != me)?;
    let weapon = match &kill.cause {
        Cause::Rifle { weapon, .. } => weapon.clone(),
        Cause::Grenade => "Grenade".to_owned(),
        Cause::Fall | Cause::TeamSwitch | Cause::Suicide => return None,
    };
    let death = recording.death(me)?;
    let start = death.saturating_sub((LEAD / DT).round() as u64);
    let (mut hits, mut damage) = (0, 0);
    let mut rifle = None;
    for e in recording.events(start, death) {
        if e.shooter == killer.id {
            rifle = Some(e.rifle);
        }
        if e.landed
            && e.victim == Some(me)
            && e.shooter == killer.id
            && let Some(strike) = e.shot.strike
        {
            hits += 1;
            damage += u32::from(strike.damage);
        }
    }
    Some(Replay {
        killer: killer.id,
        name: killer.name.clone(),
        weapon,
        hits,
        damage,
        rifle,
        start,
        ticks: 0,
    })
}

/// A soldier as a player, for their eyes and as the listener.
pub fn soldier(pose: &Pose) -> Player {
    Player {
        feet: pose.feet,
        yaw: pose.yaw,
        pitch: pose.pitch,
        height: pose.height,
        lean: pose.lean,
        ..default()
    }
}

/// The camera through the killer's eyes or, once they are down, circling
/// where they fell.
pub fn view(map: &Range, poses: &[Pose], killer: u64, orbit: f32) -> Option<Transform> {
    let pose = poses.iter().find(|p| p.id == killer)?;
    if pose.alive() {
        let eyes = soldier(pose);
        return Some(
            Transform::from_translation(eyes.eye()).with_rotation(eyes.view_rotation(Vec2::ZERO)),
        );
    }
    let centre = pose.feet + Vec3::Y * 0.4;
    let pivot = pose.feet + Vec3::Y * 1.4;
    let arm = Quat::from_rotation_y(orbit) * vec3(0., 0.2, 3.2);
    // Stay on the near side of walls.
    let reach = map
        .ray(pivot, arm.normalize(), arm.length())
        .map_or(arm.length(), |h| (pivot.distance(h.point) - 0.2).max(0.3));
    Some(Transform::from_translation(pivot + arm.normalize() * reach).looking_at(centre, Vec3::Y))
}

/// The crosshair marks the killer's aim while the camera is in their eyes,
/// its marks opened by their recoil and stance (#415); circling where they
/// fell shows none.
pub fn crosshair(poses: &[Pose], killer: u64) -> Option<scene::Aim> {
    let pose = poses.iter().find(|p| p.id == killer && p.alive())?;
    // Only a sprint passes 3.8 m/s, so a pose's pace alone tells a run.
    let stance = Player {
        height: pose.height,
        speed: pose.speed,
        jog: true,
        ..default()
    }
    .stance_recoil();
    Some(scene::Aim {
        recoil: pose.recoil,
        stance,
    })
}

/// Starts, advances and ends the replay, and plays its shots as the killer
/// heard them.
pub fn update(
    link: Option<Res<net::Client>>,
    p: Res<Player>,
    map: Res<Range>,
    mut killcam: ResMut<Killcam>,
    mut c: ResMut<Controls>,
    mut flashes: ResMut<muzzle_flash::MuzzleFlashes>,
) {
    let link = link.filter(|l| l.error.is_none());
    let Some(link) = link.filter(|_| p.health.hp == 0) else {
        *killcam = default();
        c.listener = None;
        return;
    };
    if killcam.done {
        return;
    }
    let Some(replay) = &mut killcam.replay else {
        let down = killcam.down.get_or_insert(0.);
        *down += DT;
        if *down < DELAY {
            return;
        }
        let since = *down + KILL_WAIT;
        let kill = link
            .kills()
            .iter()
            .rev()
            .find(|(at, k)| k.victim.id == link.id && at.elapsed().as_secs_f32() < since);
        match kill {
            Some((_, kill)) => {
                killcam.replay = replay(kill, link.id, &link.recording);
                killcam.done = killcam.replay.is_none();
            }
            None => killcam.done = *down >= DELAY + KILL_WAIT,
        }
        return;
    };
    replay.ticks += 1;
    let tick = replay.start + replay.ticks;
    let poses = link.recording.at(tick as f64);
    let Some(killer) = poses.iter().find(|p| p.id == replay.killer) else {
        c.listener = None;
        return;
    };
    let listener = soldier(killer);
    let now = c.elapsed;
    for e in link.recording.events(tick - 1, tick).filter(|e| !e.landed) {
        if e.shooter == replay.killer {
            flashes.trigger_local();
            c.sounds
                .push(Sound::distant(rifle_report(e.rifle, map.3), now, 0., 1.));
        } else {
            flashes.trigger_remote(e.shooter);
            let mut report = Sound::distant(
                rifle_report(e.rifle, map.3),
                now,
                listener.eye().distance(e.shot.eye),
                0.8,
            );
            report.source = Some(e.shot.eye);
            c.sounds.push(report);
        }
    }
    c.listener = Some(listener);
    if replay.ticks >= Replay::length() {
        killcam.replay = None;
        killcam.done = true;
        c.listener = None;
    }
}

/// Puts the camera on the replay, after the normal view has been set, with
/// the crosshair on the killer's aim. Once the replay ends the normal view
/// hides the crosshair again.
#[allow(clippy::too_many_arguments)]
pub fn camera(
    link: Option<Res<net::Client>>,
    killcam: Res<Killcam>,
    map: Res<Range>,
    fixed: Res<Time<Fixed>>,
    time: Res<Time>,
    mut camera: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
    mut reticle: Single<(&mut Visibility, &mut BackgroundColor), With<scene::Reticle>>,
    mut aim: ResMut<scene::ReplayAim>,
) {
    let (Some(link), Some(replay)) = (link, &killcam.replay) else {
        // Back in your own eyes, the crosshair follows your own aim.
        if aim.0.is_some() {
            aim.0 = None;
        }
        return;
    };
    let poses = link.recording.at(replay.tick(fixed.overstep_fraction()));
    let killer_aim = crosshair(&poses, replay.killer);
    if killer_aim.is_some() {
        reticle.0.set_if_neq(Visibility::Inherited);
        reticle.1.0 = Color::WHITE;
    }
    if aim.0 != killer_aim {
        aim.0 = killer_aim;
    }
    let orbit = time.elapsed_secs() * 0.4;
    let Some(view) = view(&map, &poses, replay.killer, orbit) else {
        return;
    };
    *camera.0 = view;
    if let Projection::Perspective(lens) = &mut *camera.1 {
        lens.fov = 1.05;
    }
}

/// Everyone's replayed poses, for drawing the soldiers, and the one to hide
/// because the camera is inside them.
pub fn poses(link: &net::Client, killcam: &Killcam, fraction: f32) -> Option<(Vec<Pose>, u64)> {
    let replay = killcam.replay.as_ref()?;
    Some((link.recording.at(replay.tick(fraction)), replay.killer))
}

/// The killer as the bottom-right HUD shows them at the replayed moment
/// (#414): their health, and the rounds and reload of the rifle they
/// fired. `None` outside a replay. A killer who fired no rifle in the
/// replay keeps the player's own rifle, so only their health shows.
pub fn killer(
    link: &net::Client,
    killcam: &Killcam,
    own: &Player,
    fraction: f32,
) -> Option<Player> {
    killer_at(&link.recording, killcam.replay.as_ref()?, own, fraction)
}

fn killer_at(
    recording: &Recording,
    replay: &Replay,
    own: &Player,
    fraction: f32,
) -> Option<Player> {
    let poses = recording.at(replay.tick(fraction));
    let pose = poses.iter().find(|p| p.id == replay.killer)?;
    Some(shown(pose, replay.rifle, own))
}

/// The soldier in `pose` as the bottom-right HUD shows them: their recorded
/// health, and their rounds and reload when `rifle` is known. Without it
/// the HUD keeps `own` rifle and magazine.
pub fn shown(pose: &Pose, rifle: Option<RifleVariant>, own: &Player) -> Player {
    let mut shown = Player {
        health: Health {
            hp: pose.hp,
            ..default()
        },
        ..soldier(pose)
    };
    match rifle {
        Some(rifle) => {
            shown.rifle = rifle;
            shown.ammo = pose.ammo;
            shown.reload = pose.reload;
        }
        None => {
            shown.rifle = own.rifle;
            shown.ammo = own.ammo;
        }
    }
    shown
}

#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Caption;
#[derive(Component)]
pub struct Bar;
/// The killer's health and rounds left at the replayed moment (#341).
#[derive(Component)]
pub struct Status;

/// The killer's health and rounds left as `pose` shows them.
pub fn status(pose: &Pose) -> String {
    format!("{} HP   {} AMMO", pose.hp, pose.ammo)
}

pub fn setup(mut commands: Commands) {
    let color = scene::color;
    commands
        .spawn((
            Panel,
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                left: percent(50.),
                top: px(56),
                margin: UiRect::left(px(-200)),
                width: px(400),
                padding: UiRect::axes(px(hud_style::PAD_X), px(10)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(6),
                ..default()
            },
            BackgroundColor(hud_style::PANEL_BG),
            hud_style::panel_outline(hud_style::BORDER_ALERT),
            bevy::ui::FocusPolicy::Pass,
        ))
        .with_children(|card| {
            card.spawn(hud_style::accent_bar(color(hud_style::ALERT_RED)));
            card.spawn((
                Text::new("KILLCAM"),
                TextFont {
                    font_size: 24.,
                    ..default()
                },
                TextColor(color(hud_style::ALERT_RED)),
            ));
            card.spawn((
                Caption,
                Text::new(""),
                TextFont {
                    font_size: 16.,
                    ..default()
                },
                TextColor(color(hud_style::TEXT_PRIMARY)),
                TextLayout::new_with_justify(Justify::Center),
            ));
            card.spawn((
                Status,
                Text::new(""),
                TextFont {
                    font_size: 14.,
                    ..default()
                },
                TextColor(color(hud_style::ACCENT_NORMAL)),
            ));
            card.spawn((
                Node {
                    width: percent(100.),
                    height: px(4),
                    ..default()
                },
                BackgroundColor(Color::srgba(1., 1., 1., 0.12)),
            ))
            .with_child((
                Bar,
                Node {
                    width: percent(0.),
                    height: percent(100.),
                    ..default()
                },
                BackgroundColor(color(hud_style::ALERT_RED)),
            ));
            card.spawn((
                Text::new("SPACE or ESC to skip"),
                TextFont {
                    font_size: 13.,
                    ..default()
                },
                TextColor(color(hud_style::TEXT_MUTED)),
            ));
        });
}

/// Shows the banner while the replay runs and skips it on Space or Esc.
#[allow(clippy::type_complexity)]
pub fn hud(
    keys: Res<ButtonInput<KeyCode>>,
    mut killcam: ResMut<Killcam>,
    mut c: ResMut<Controls>,
    mut panel: Single<&mut Node, (With<Panel>, Without<Bar>)>,
    mut caption: Single<&mut Text, (With<Caption>, Without<Status>)>,
    mut bar: Single<&mut Node, (With<Bar>, Without<Panel>)>,
    mut prompt: Single<&mut Node, (With<super::DownPromptPanel>, Without<Panel>, Without<Bar>)>,
) {
    if killcam.replay.is_some() && keys.any_just_pressed([KeyCode::Space, KeyCode::Escape]) {
        killcam.replay = None;
        killcam.done = true;
        c.listener = None;
    }
    c.killcam = killcam.replay.is_some();
    let Some(replay) = &killcam.replay else {
        panel.display = Display::None;
        return;
    };
    panel.display = Display::Flex;
    prompt.display = Display::None;
    let hits = match replay.hits {
        0 => String::new(),
        1 => format!("   1 hit - {} damage", replay.damage),
        n => format!("   {n} hits - {} damage", replay.damage),
    };
    caption.0 = format!("{}   {}{hits}", replay.name, replay.weapon);
    bar.width = percent(100. * replay.progress());
}

/// Follows the killer's recorded health and rounds through the replay.
pub fn status_line(
    killcam: Res<Killcam>,
    link: Option<Res<net::Client>>,
    fixed: Res<Time<Fixed>>,
    mut line: Single<&mut Text, (With<Status>, Without<Caption>)>,
) {
    let killer = killcam
        .replay
        .as_ref()
        .zip(link.as_deref())
        .and_then(|(replay, link)| {
            let poses = link.recording.at(replay.tick(fixed.overstep_fraction()));
            poses.into_iter().find(|pose| pose.id == replay.killer)
        });
    let text = killer.as_ref().map(status).unwrap_or_default();
    if line.0 != text {
        line.0 = text;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury::{Region, Strike};
    use crate::net::{Event, Fighter};

    fn pose(id: u64, alive: bool, x: f32) -> Pose {
        Pose {
            stride: 0.,
            speed: Vec3::ZERO,
            hp: if alive { 100 } else { 0 },
            id,
            feet: vec3(x, 0., 0.),
            height: 1.75,
            yaw: 0.,
            pitch: 0.2,
            lean: 0.,
            jumped: false,
            shuffle: false,
            reload: 0.,
            ammo: 0,
            recoil: 0.,
            aiming: false,
        }
    }

    fn hit(tick: u64, shooter: u64, damage: u8, remaining: u8) -> Event {
        Event {
            victim: Some(1),
            tick,
            id: tick,
            shooter,
            seq: 0,
            shot: crate::sim::Shot {
                strike: Some(Strike {
                    region: Region::Chest,
                    damage,
                    remaining,
                    count: 1,
                }),
                tracer: false,
                eye: Vec3::ZERO,
                aim: Vec3::ZERO,
                end: Vec3::ZERO,
                muzzle: Vec3::ZERO,
                hit: None,
                entry: None,
            },
            landed: true,
            rewind: Default::default(),
            rifle: crate::sim::RifleVariant::Service,
        }
    }

    /// Player 1 dies at tick 1000 to player 2, who walked along X.
    fn recording() -> Recording {
        let mut r = Recording::default();
        for tick in 600..1100 {
            let poses = vec![
                pose(1, tick < 1000, 0.),
                pose(2, true, (tick - 600) as f32 * 0.01),
            ];
            r.push(tick, poses);
        }
        r.event(hit(400, 2, 90, 10));
        r.event(hit(990, 2, 40, 60));
        r.event(hit(995, 3, 5, 55));
        r.event(hit(1000, 2, 70, 0));
        r
    }

    fn kill(killer: u64, cause: Cause) -> Kill {
        let fighter = |id| Fighter {
            id,
            name: format!("Soldier {id}"),
            team: None,
        };
        Kill {
            killer: Some(fighter(killer)),
            cause,
            victim: fighter(1),
        }
    }

    #[test]
    fn a_rifle_kill_replays_the_last_five_seconds_and_counts_the_killers_hits() {
        let rifle = Cause::Rifle {
            weapon: "M16A4".into(),
            headshot: false,
            wallbang: false,
        };
        let replay = replay(&kill(2, rifle), 1, &recording()).unwrap();
        assert_eq!((replay.killer, replay.name.as_str()), (2, "Soldier 2"));
        assert_eq!(replay.weapon, "M16A4");
        // The hit before the window and the other shooter's hit don't count.
        assert_eq!((replay.hits, replay.damage), (2, 110));
        assert_eq!(replay.tick(0.), 1000. - 320.);
        assert_eq!(Replay::length(), 352);
        let grenade = replay_of(Cause::Grenade).unwrap();
        assert_eq!(grenade.weapon, "Grenade");
    }

    #[test]
    fn the_panel_follows_the_killers_health_and_rounds_through_the_replay() {
        let mut recorded = Recording::default();
        for tick in 600..1100u64 {
            let mut killer = pose(2, true, 0.);
            killer.hp = if tick < 900 { 100 } else { 64 };
            // Five shots in the last half second before the kill.
            killer.ammo = 30 - (tick.saturating_sub(950) / 10).min(5) as u8;
            recorded.push(tick, vec![pose(1, tick < 1000, 5.), killer]);
        }
        let rifle = Cause::Rifle {
            weapon: "M16A4".into(),
            headshot: false,
            wallbang: false,
        };
        let replay = replay(&kill(2, rifle), 1, &recorded).unwrap();
        let shown = |tick: f64| {
            let poses = recorded.at(tick);
            poses.iter().find(|p| p.id == 2).map(status)
        };
        assert_eq!(
            shown(replay.tick(0.)).as_deref(),
            Some("100 HP   30 AMMO"),
            "as the replay starts"
        );
        assert_eq!(
            shown(1000.).as_deref(),
            Some("64 HP   25 AMMO"),
            "at the kill"
        );
    }

    #[test]
    fn the_hud_shows_the_killers_health_and_magazine_through_the_replay() {
        use crate::sim::RifleVariant::{Marksman, Service};
        let mut recorded = Recording::default();
        for tick in 600..1100u64 {
            let mut killer = pose(2, true, 0.);
            killer.hp = if tick < 900 { 100 } else { 64 };
            killer.ammo = if tick < 950 { 20 } else { 17 };
            killer.reload = if tick == 700 { 1.5 } else { 0. };
            recorded.push(tick, vec![pose(1, tick < 1000, 5.), killer]);
        }
        let mut shot = hit(990, 2, 40, 60);
        shot.rifle = Marksman;
        recorded.event(shot);
        let rifle = Cause::Rifle {
            weapon: "Mk12".into(),
            headshot: false,
            wallbang: false,
        };
        let mut replay = replay(&kill(2, rifle.clone()), 1, &recorded).unwrap();
        let own = Player {
            health: Health { hp: 0, ..default() },
            rifle: Service,
            ammo: 3,
            ..default()
        };

        let start = killer_at(&recorded, &replay, &own, 0.).unwrap();
        assert_eq!(
            start.health.hp, 100,
            "the killer's health, not the player's 0"
        );
        let readout = start.ammo_readout();
        assert_eq!(readout.in_magazine, 20);
        assert_eq!(
            readout.capacity,
            Marksman.specs().capacity,
            "the killer's rifle"
        );

        replay.ticks = 1000 - replay.start;
        let at_kill = killer_at(&recorded, &replay, &own, 0.).unwrap();
        assert_eq!(at_kill.health.hp, 64);
        assert_eq!(at_kill.ammo_readout().in_magazine, 17);

        replay.ticks = 700 - replay.start;
        let reloading = killer_at(&recorded, &replay, &own, 0.).unwrap();
        assert!(
            reloading.ammo_readout().reloading,
            "the killer's reload shows"
        );

        // A killer who fired no rifle in the window shows their health only.
        let mut quiet = Recording::default();
        for tick in 600..1100u64 {
            quiet.push(tick, vec![pose(1, tick < 1000, 5.), pose(2, true, 0.)]);
        }
        let replay = super::replay(&kill(2, rifle), 1, &quiet).unwrap();
        let shown = killer_at(&quiet, &replay, &own, 0.).unwrap();
        assert_eq!(shown.health.hp, 100);
        let readout = shown.ammo_readout();
        assert_eq!(
            (readout.in_magazine, readout.capacity),
            (3, Service.specs().capacity)
        );
    }

    fn replay_of(cause: Cause) -> Option<Replay> {
        replay(&kill(2, cause), 1, &recording())
    }

    #[test]
    fn deaths_without_another_killer_have_no_replay() {
        assert!(replay_of(Cause::Fall).is_none());
        assert!(replay_of(Cause::Suicide).is_none());
        assert!(replay_of(Cause::TeamSwitch).is_none());
        assert!(replay(&kill(1, Cause::Grenade), 1, &recording()).is_none());
        // Nothing recorded the death: a replay would show the wrong moment.
        assert!(replay(&kill(2, Cause::Grenade), 1, &Recording::default()).is_none());
    }

    #[test]
    fn the_camera_follows_the_killers_eyes_then_circles_where_they_fell() {
        let map = Range::layout();
        let r = recording();
        let poses = r.at(800.5);
        let killer = poses.iter().find(|p| p.id == 2).unwrap();
        assert!(
            (killer.feet.x - 2.005).abs() < 1e-4,
            "blended: {}",
            killer.feet
        );
        let eyes = view(&map, &poses, 2, 0.).unwrap();
        assert_eq!(eyes.translation, soldier(killer).eye());
        let look = eyes.rotation * Vec3::NEG_Z;
        assert!(
            (look.y - 0.2f32.sin()).abs() < 1e-4,
            "pitch reaches the view: {look}"
        );
        let fallen = [pose(2, false, 3.)];
        let orbit = view(&map, &fallen, 2, 1.).unwrap();
        assert!(orbit.translation.distance(fallen[0].feet) > 2.);
        let towards = (fallen[0].feet - orbit.translation).normalize();
        assert!((orbit.rotation * Vec3::NEG_Z).dot(towards) > 0.95);
        assert!(view(&map, &poses, 9, 0.).is_none());
    }

    #[test]
    fn the_crosshair_shows_only_through_the_living_killers_eyes() {
        let r = recording();
        assert!(crosshair(&r.at(800.), 2).is_some(), "the killer's aim");
        assert!(
            crosshair(&[pose(2, false, 3.)], 2).is_none(),
            "no aim once down"
        );
        assert!(
            crosshair(&r.at(800.), 9).is_none(),
            "no killer in the recording"
        );
    }

    #[test]
    fn the_replayed_crosshair_opens_with_the_killers_recoil_and_stance() {
        let standing = crosshair(&[pose(2, true, 0.)], 2).unwrap();
        let firing = crosshair(
            &[Pose {
                recoil: 0.06,
                ..pose(2, true, 0.)
            }],
            2,
        )
        .unwrap();
        assert_eq!(firing.recoil, 0.06, "the recorded recoil reaches the marks");
        assert_eq!(firing.stance, standing.stance);
        let prone = crosshair(
            &[Pose {
                height: crate::sim::PRONE_HEIGHT,
                ..pose(2, true, 0.)
            }],
            2,
        )
        .unwrap();
        assert!(prone.stance < standing.stance, "a braced killer kicks less");
        let sprinting = crosshair(
            &[Pose {
                speed: vec3(6., 0., 0.),
                ..pose(2, true, 0.)
            }],
            2,
        )
        .unwrap();
        assert!(
            sprinting.stance > standing.stance,
            "a sprinting killer kicks more"
        );
        // The live player's aim, from the same rules, matches a still pose.
        assert_eq!(standing, scene::Aim::of(&Player::default()));
    }
}
