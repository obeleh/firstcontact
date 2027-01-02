//! Killcam (#252): after a rifle or grenade kill, the camera replays the
//! last twelve seconds from the killer's eyes (#872), with their crosshair, name,
//! weapon and the hits that brought you down, and their health and rounds
//! left as the replay runs (#341), which the bottom-right health and ammo
//! HUD show too (#414). A fall, a team switch or your own grenade has
//! no killer to watch, so those deaths keep the plain death view.
//!
//! Through the killer's eyes the first-person rifle and hands are theirs
//! (#561): the gun they carried, raised or aimed as they were, through the
//! scope when they looked through it, with their recoil and reload.
use super::rifle_models::Look;
use super::{Controls, Sound, WeaponSlot, hud_style, muzzle_flash, scene};
use crate::injury::Health;
use crate::net::{self, Cause, DT, Kill, Pose};
use crate::playback::Recording;
use crate::sim::{Player, Range, RifleVariant};
use bevy::prelude::*;

/// Seconds of the death view before the replay starts.
pub const DELAY: f32 = 1.5;
/// Maximum pre-roll and actual movement after death.
pub const LEAD: f32 = net::KILL_LEAD as f32 * DT;
pub const TAIL: f32 = net::KILL_TAIL as f32 * DT;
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
    launcher: Option<(u64, crate::sim::GrenadeBlast)>,
    /// The launcher threw a rocket, not a 40mm round.
    rocket: bool,
    /// The rifle the killer last fired in the replay, which sets the
    /// magazine size the ammo HUD shows (#414). `None` when they fired none.
    rifle: Option<RifleVariant>,
    /// Server tick of the first replayed frame.
    start: u64,
    duration: u64,
    /// Ticks replayed so far.
    ticks: u64,
    /// The killer's gun as the first-person view draws it.
    look: Look,
    /// How far down the sights the killer is, eased toward their recorded
    /// aim as the server raises them.
    ads: f32,
    /// Seconds of the killer's last shot's kick left, as [`Player::flash`].
    flash: f32,
    /// The killer as the first-person rifle shows them at the replayed
    /// tick; `None` once they are down.
    held: Option<Player>,
}

impl Killcam {
    /// This death's replay has played, been skipped or has nothing to show.
    pub fn finished(&self) -> bool {
        self.done
    }

    /// The killer's gun and the killer holding it while the replay looks
    /// through their eyes, for the first-person rifle, hands, scope and
    /// muzzle flash (#561). `None` outside a replay or once they are down,
    /// so the live view keeps the player's own kit.
    pub fn view_weapon(&self) -> Option<(Look, &Player)> {
        let replay = self.replay.as_ref()?;
        let held = replay.held.as_ref()?;
        Some((in_hand(replay.look, held), held))
    }

    /// Whether the replay looks through the killer's scope.
    pub fn scoped(&self) -> bool {
        self.view_weapon()
            .is_some_and(|(_, killer)| super::scope::through_optic(killer))
    }
}

/// Moves the sights `dt` seconds toward `aiming`, as fast as the server
/// raises them for a steady soldier carrying `rifle`.
pub fn ease_sights(ads: f32, aiming: bool, rifle: RifleVariant, dt: f32) -> f32 {
    let step = dt * 6. * rifle.specs().ads_speed;
    if aiming {
        (ads + step).min(1.)
    } else {
        (ads - step).max(0.)
    }
}

/// The soldier in `pose` holding `look` with the sights `ads` of the way
/// up, as the first-person rifle draws them.
pub fn holding(pose: &Pose, look: Look, ads: f32) -> Player {
    let mut player = soldier(pose);
    player.rifle = look.rifle();
    player.ads = ads;
    player.reload = pose.reload;
    player.speed = pose.speed;
    player.stride = pose.stride;
    player.torch = pose.torch;
    player
}

/// Ticks of recording read before the replay so the sights start where
/// the killer held them, raised or partway up.
const SIGHTS_LEAD_IN: u64 = 64;

impl Replay {
    // Live damage resolves immediately. Work backwards from the fatal
    // tick so the recorded ballistic arc ends where the victim fell.
    fn launcher_effects(
        &self,
        tick: u64,
        eye: Vec3,
        c: &mut Controls,
        grenades: &mut super::frag::Grenades,
    ) {
        grenades.live.clear();
        grenades.smoking.clear();
        let Some((death, blast)) = self.launcher else {
            return;
        };
        let duration = (blast.flight_seconds / DT).round().max(1.) as u64;
        let start = death.saturating_sub(duration).max(self.start + 1);
        if self.rocket {
            // It flies itself from its launch, as in live play.
            let owner = self.killer;
            let cue = if tick == death {
                super::net::GrenadeCue::RocketHit {
                    owner,
                    at: blast.impact,
                    armed: blast.armed,
                }
            } else if tick == start {
                let launch = super::rocket_launcher::recalled(&blast);
                super::net::GrenadeCue::Rocket { owner, launch }
            } else {
                return;
            };
            super::rocket_launcher::sounds(c, eye, cue);
            if tick == death && blast.armed {
                grenades.blasts.push(blast.impact);
            }
            return;
        }
        if tick == death {
            grenades.blasts.push(blast.impact);
            c.sounds
                .push(super::blast_sound(blast.impact, eye, c.elapsed));
        } else if (start..death).contains(&tick) {
            if tick == start {
                let launch = Sound::distant("launcher-fire.ogg", c.elapsed, 0., 0.9);
                c.sounds.push(launch);
            }
            let t = (tick - start) as f32 / (death - start) as f32;
            let lift = 0.5 * crate::sim::GL_GRAVITY * blast.flight_seconds.powi(2) * t * (1. - t);
            grenades
                .live
                .push(blast.muzzle.lerp(blast.impact, t) + Vec3::Y * lift);
        }
    }

    pub fn length(&self) -> u64 {
        self.duration
    }
    pub fn progress(&self) -> f32 {
        self.ticks as f32 / self.length() as f32
    }
    /// The replayed server tick, `fraction` of the way to the next one.
    pub fn tick(&self, fraction: f32) -> f64 {
        (self.start + self.ticks) as f64 + f64::from(fraction)
    }

    /// The living killer in `poses` holding their gun as the replay has
    /// them: sights, kick, recoil and reload.
    fn holding(&self, poses: &[Pose]) -> Option<Player> {
        let pose = poses
            .iter()
            .find(|p| p.id == self.killer && p.alive() && !p.rocket)?;
        let mut player = holding(pose, self.look, self.ads);
        player.flash = self.flash;
        player.recoil = pose.recoil;
        Some(player)
    }

    /// Steps the killer's sights and kick on one tick, to `poses`, firing
    /// when `fired`.
    fn step(&mut self, poses: &[Pose], fired: bool) {
        let aiming = poses
            .iter()
            .find(|p| p.id == self.killer)
            .is_some_and(|p| p.aiming);
        self.ads = ease_sights(self.ads, aiming, self.look.rifle(), DT);
        self.flash = if fired {
            FLASH
        } else {
            (self.flash - DT).max(0.)
        };
        self.held = self.holding(poses);
    }
}

/// Seconds a shot kicks the first-person rifle back, as in live play.
const FLASH: f32 = 0.07;

/// The weapon named for `kill`, or `None` when nobody else made it.
pub fn weapon(kill: &Kill) -> Option<&str> {
    kill.killer.as_ref().filter(|k| k.id != kill.victim.id)?;
    match &kill.cause {
        Cause::Rifle { weapon, .. } => Some(weapon),
        Cause::Grenade => Some("Grenade"),
        Cause::Rocket => Some("Rocket launcher"),
        Cause::Fall | Cause::TeamSwitch | Cause::Suicide => None,
    }
}

/// The replay of `kill`, when someone else made it. `carried` is the
/// weapon the scoreboard lists for the killer, which shows in their hands
/// when a grenade made the kill.
pub fn replay(
    kill: &Kill,
    me: u64,
    recording: &Recording,
    carried: Option<&str>,
) -> Option<Replay> {
    let killer = kill.killer.as_ref().filter(|k| k.id != me)?;
    let (weapon, gun) = match &kill.cause {
        // The pistol shows from the pose; behind it is the rifle carried.
        Cause::Rifle { weapon, .. } if weapon == RifleVariant::Pistol.specs().label => {
            (weapon.clone(), carried)
        }
        Cause::Rifle { weapon, .. } => (weapon.clone(), Some(weapon.as_str())),
        Cause::Grenade => ("Grenade".to_owned(), carried),
        Cause::Rocket => ("Rocket launcher".to_owned(), carried),
        Cause::Fall | Cause::TeamSwitch | Cause::Suicide => return None,
    };
    let death = recording.death(me)?;
    let start = death
        .saturating_sub((LEAD / DT).round() as u64)
        .max(recording.oldest());
    let (mut hits, mut damage) = (0, 0);
    let mut rifle = None;
    for e in recording.events(start, death) {
        if e.shooter == killer.id && e.rifle != RifleVariant::Pistol {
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
    let look = gun.map_or_else(|| rifle.map_or(Look::Charcoal, Look::of), Look::of_label);
    // Ease the sights over the recording before the replay, so a killer
    // already aimed starts aimed. The oldest frame counts as settled.
    let mut ads = None;
    for tick in start.saturating_sub(SIGHTS_LEAD_IN)..=start {
        if let Some(pose) = recording.at(tick as f64).iter().find(|p| p.id == killer.id) {
            let settled = if pose.aiming { 1. } else { 0. };
            ads = Some(ads.map_or(settled, |a| ease_sights(a, pose.aiming, look.rifle(), DT)));
        }
    }
    let rocket = kill.cause == Cause::Rocket;
    let launcher = if rocket || kill.cause == Cause::Grenade {
        recording.launcher_at(death).map(|blast| (death, blast))
    } else {
        None
    };
    let mut replay = Replay {
        launcher,
        killer: killer.id,
        name: killer.name.clone(),
        rocket,
        weapon: if launcher.is_some() && !rocket {
            "40mm launcher".into()
        } else {
            weapon
        },
        hits,
        damage,
        rifle,
        start,
        ticks: 0,
        duration: death - start + (TAIL / DT) as u64,
        look,
        ads: ads.unwrap_or(0.),
        flash: 0.,
        held: None,
    };
    replay.held = replay.holding(&recording.at(start as f64));
    Some(replay)
}

/// A soldier as a player, for their eyes and as the listener.
pub fn soldier(pose: &Pose) -> Player {
    Player {
        feet: pose.feet,
        yaw: pose.yaw,
        pitch: pose.pitch,
        height: pose.height,
        lean: pose.lean,
        slot: if pose.pistol {
            WeaponSlot::Pistol
        } else {
            WeaponSlot::Rifle
        },
        ..default()
    }
}

/// `look`, or the pistol while `player` has it drawn.
pub fn in_hand(look: Look, player: &Player) -> Look {
    if player.slot == WeaponSlot::Pistol {
        Look::Pistol
    } else {
        look
    }
}

/// The camera through the killer's eyes or, once they are down, circling
/// where they fell.
pub fn view(map: &Range, poses: &[Pose], killer: u64, orbit: f32) -> Option<Transform> {
    let pose = poses.iter().find(|p| p.id == killer)?;
    if pose.alive() {
        // The recorded recoil throws the view up as it threw the killer's.
        let eyes = Player {
            recoil: pose.recoil,
            ..soldier(pose)
        };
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
    let mut aim = scene::Aim::of(&Player {
        height: pose.height,
        jumped: pose.jumped,
        speed: pose.speed,
        jog: true,
        ..default()
    });
    aim.recoil = pose.recoil;
    Some(aim)
}

/// Starts, advances and ends the replay, and plays its shots as the killer
/// heard them.
#[allow(clippy::too_many_arguments)]
pub fn update(
    link: Option<Res<net::Client>>,
    p: Res<Player>,
    map: Res<Range>,
    mut killcam: ResMut<Killcam>,
    mut c: ResMut<Controls>,
    mut flashes: ResMut<muzzle_flash::MuzzleFlashes>,
    mut grenades: ResMut<super::frag::Grenades>,
    demo: Option<Res<super::demo_view::DemoView>>,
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
    if demo.is_some_and(|demo| !demo.killcam()) {
        // The death view plays on, and spectating starts after it.
        if killcam.replay.take().is_some() {
            c.listener = None;
            killcam.done = true;
        }
        let down = killcam.down.get_or_insert(0.);
        *down += DT;
        killcam.done |= *down >= DELAY;
        return;
    }
    let Some(replay) = &mut killcam.replay else {
        let down = killcam.down.get_or_insert(0.);
        *down += DT;
        if *down < DELAY {
            return;
        }
        let since = *down + KILL_WAIT;
        let kill = link.kills().iter().rev().find(|(at, k)| {
            let age = link.clock().saturating_duration_since(*at);
            k.victim.id == link.id && age.as_secs_f32() < since
        });
        match kill {
            Some((_, kill)) => {
                let carried = kill.killer.as_ref().and_then(|k| {
                    let row = link.scores().iter().find(|s| s.id == k.id)?;
                    Some(row.weapon.as_str())
                });
                killcam.replay = replay(kill, link.id, &link.recording, carried);
                killcam.done = killcam.replay.is_none();
            }
            None => killcam.done = *down >= DELAY + KILL_WAIT,
        }
        return;
    };
    replay.ticks += 1;
    if replay.ticks > replay.length() {
        killcam.replay = None;
        killcam.done = true;
        c.listener = None;
        return;
    }
    let tick = replay.start + replay.ticks;
    let poses = link.recording.at(tick as f64);
    let Some(killer) = poses.iter().find(|p| p.id == replay.killer) else {
        grenades.live.clear();
        grenades.smoking.clear();
        c.listener = None;
        return;
    };
    let listener = soldier(killer);
    let now = c.elapsed;
    let fired = link
        .recording
        .events(tick - 1, tick)
        .any(|e| !e.landed && e.shooter == replay.killer);
    replay.step(&poses, fired);
    replay.launcher_effects(tick, listener.eye(), &mut c, &mut grenades);
    for e in link.recording.events(tick - 1, tick).filter(|e| !e.landed) {
        if e.shooter == replay.killer {
            flashes.trigger_local(e.rifle);
            c.sounds.push(Sound::report(e.rifle, map.3, now, 0., 1.));
        } else {
            flashes.trigger_remote(e.shooter, e.rifle);
            let mut report = Sound::report(
                e.rifle,
                map.3,
                now,
                listener.eye().distance(e.shot.eye),
                0.8,
            );
            report.source = Some(e.shot.eye);
            c.sounds.push(report);
        }
    }
    c.listener = Some(listener);
}

/// Puts the camera on the replay, after the normal view has been set, with
/// the crosshair on the killer's aim and their rifle in hand (#561). Once
/// the replay ends the normal view takes the camera, rifle and crosshair
/// back.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn camera(
    link: Option<Res<net::Client>>,
    killcam: Res<Killcam>,
    map: Res<Range>,
    fixed: Res<Time<Fixed>>,
    time: Res<Time>,
    mut camera: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
    mut rifle: Single<&mut Transform, (With<scene::Rifle>, Without<Camera3d>)>,
    mut rig: Query<
        (&mut Visibility, Has<scene::Reticle>),
        Or<(With<scene::Rifle>, With<scene::Reticle>)>,
    >,
    mut dot: Single<&mut BackgroundColor, With<scene::Reticle>>,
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
    let weapon = killcam.view_weapon();
    // Through a scope its mask replaces the rifle and crosshair.
    let scoped = killcam.scoped();
    for (mut visibility, is_reticle) in &mut rig {
        let shown = if is_reticle {
            killer_aim.is_some()
        } else {
            weapon.is_some()
        };
        visibility.set_if_neq(if shown && !scoped {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    if killer_aim.is_some() {
        dot.0 = Color::WHITE;
    }
    if aim.0 != killer_aim {
        aim.0 = killer_aim;
    }
    if let Some((_, killer)) = weapon {
        super::position_rifle(
            &mut rifle,
            killer,
            killer.weapon_offset(),
            killer.rifle_reload_progress(),
            None,
        );
    }
    let orbit = time.elapsed_secs() * 0.4;
    let Some(view) = view(&map, &poses, replay.killer, orbit) else {
        return;
    };
    *camera.0 = view;
    // The lens zooms as the killer aims, as theirs did.
    let zoom = weapon.map_or(0., |(_, killer)| killer.rifle.specs().ads_zoom * killer.ads);
    if let Projection::Perspective(lens) = &mut *camera.1 {
        lens.fov = 1.05 - zoom;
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

/// The banner's place, which in the replay viewer is below its panel.
const TOP: f32 = 56.;
const BELOW_REPLAY: f32 = 144.;

#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Caption;
#[derive(Component)]
pub struct Bar;
/// The killer's health and rounds left at the replayed moment (#341).
#[derive(Component)]
pub struct Status;

/// The keys that skip it, which do something else during playback.
#[derive(Component)]
pub struct SkipHint;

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
                top: px(TOP),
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
                    font_size: FontSize::Px(24.),
                    ..default()
                },
                TextColor(color(hud_style::ALERT_RED)),
            ));
            card.spawn((
                Caption,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(16.),
                    ..default()
                },
                TextColor(color(hud_style::TEXT_PRIMARY)),
                TextLayout::justify(Justify::Center),
            ));
            card.spawn((
                Status,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(14.),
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
                SkipHint,
                Node::default(),
                Text::new("SPACE or ESC to skip"),
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(color(hud_style::TEXT_MUTED)),
            ));
        });
}

/// Shows the banner while the replay runs and skips it on Space or Esc.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn hud(
    keys: Res<ButtonInput<KeyCode>>,
    mut killcam: ResMut<Killcam>,
    mut c: ResMut<Controls>,
    mut panel: Single<&mut Node, (With<Panel>, Without<Bar>)>,
    mut caption: Single<&mut Text, (With<Caption>, Without<Status>)>,
    mut bar: Single<&mut Node, (With<Bar>, Without<Panel>)>,
    mut prompt: Single<&mut Node, (With<super::DownPromptPanel>, Without<Panel>, Without<Bar>)>,
    mut hint: Single<
        &mut Node,
        (
            With<SkipHint>,
            Without<super::DownPromptPanel>,
            Without<Panel>,
            Without<Bar>,
        ),
    >,
    (watch, demo): (Res<super::watch::Watch>, Res<super::demo_view::DemoView>),
) {
    let display = if watch.open || demo.open {
        Display::None
    } else {
        Display::Flex
    };
    hint.reborrow()
        .map_unchanged(|n| &mut n.display)
        .set_if_neq(display);
    if killcam.replay.is_some() && keys.any_just_pressed([KeyCode::Space, KeyCode::Escape]) {
        killcam.replay = None;
        killcam.done = true;
        c.listener = None;
    }
    c.killcam = killcam.replay.is_some();
    if let Some(cam) = watch.killcam_shown() {
        panel.display = Display::Flex;
        panel.top = px(BELOW_REPLAY);
        caption.0 = format!("{}   {}", cam.name, cam.weapon);
        bar.width = percent(100. * cam.progress);
        return;
    }
    let Some(replay) = &killcam.replay else {
        panel.display = Display::None;
        return;
    };
    panel.display = Display::Flex;
    panel.top = px(TOP);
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
    watch: Res<super::watch::Watch>,
    mut line: Single<&mut Text, (With<Status>, Without<Caption>)>,
) {
    let killer = killcam
        .replay
        .as_ref()
        .zip(link.as_deref())
        .and_then(|(replay, link)| {
            let poses = link.recording.at(replay.tick(fixed.overstep_fraction()));
            poses.into_iter().find(|pose| pose.id == replay.killer)
        })
        .or_else(|| watch.killer().cloned());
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
            glasses: false,
            torch: false,
            rocket: false,
            limp: crate::injury::Limp::None,
            action: Default::default(),
            pistol: false,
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
        for tick in 100..1161 {
            let poses = vec![
                pose(1, tick < 1000, 0.),
                pose(2, true, (tick as f32 - 600.) * 0.01),
            ];
            r.push(tick, poses);
        }
        r.event(hit(200, 2, 90, 10));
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
    fn launcher_kill_replays_one_report_an_arc_and_one_blast_on_death() {
        let mut history = recording();
        let muzzle = vec3(0., 1.5, 0.);
        let impact = vec3(0., 0., -21.);
        let blast = crate::sim::GrenadeBlast {
            muzzle,
            impact,
            flight_seconds: 0.5,
            armed: true,
            distance: 21.,
        };
        history.fatal_launcher = Some((1000, blast));
        let replay = super::replay(&kill(2, Cause::Grenade), 1, &history, None).unwrap();
        assert_eq!(replay.weapon, "40mm launcher");
        let mut controls = Controls::default();
        let mut effects = super::super::frag::Grenades::default();
        let first = 1000 - (blast.flight_seconds / DT).round() as u64;
        for tick in first - 1..=1001 {
            replay.launcher_effects(tick, muzzle, &mut controls, &mut effects);
            assert_eq!(
                effects.live.len(),
                usize::from((first..1000).contains(&tick))
            );
            if tick == first {
                assert_eq!(effects.live, [muzzle]);
            }
            if tick == first.midpoint(1000) {
                assert!(effects.live[0].y > muzzle.lerp(impact, 0.5).y);
            }
            if tick < 1000 {
                assert!(effects.blasts.is_empty());
            }
        }
        assert_eq!(effects.blasts, [impact]);
        assert_eq!(controls.sounds.len(), 2);
        assert!(controls.sounds[0].source.is_none());
        assert_eq!(controls.sounds[1].source, Some(impact));
        history.fatal_launcher = Some((999, blast));
        assert!(
            super::replay(&kill(2, Cause::Grenade), 1, &history, None)
                .unwrap()
                .launcher
                .is_none()
        );
    }

    #[test]
    fn a_rifle_kill_replays_the_last_twelve_seconds_and_counts_the_killers_hits() {
        let rifle = Cause::Rifle {
            weapon: "M16A4".into(),
            headshot: false,
            wallbang: false,
        };
        let replay = replay(&kill(2, rifle), 1, &recording(), None).unwrap();
        assert_eq!((replay.killer, replay.name.as_str()), (2, "Soldier 2"));
        assert_eq!(replay.weapon, "M16A4");
        // The hit before the window and the other shooter's hit don't count.
        assert_eq!((replay.hits, replay.damage), (2, 110));
        assert_eq!(replay.tick(0.), 1000. - 768.);
        assert_eq!(replay.length(), 928);
        let grenade = replay_of(Cause::Grenade).unwrap();
        assert_eq!(grenade.weapon, "Grenade");
    }

    #[test]
    fn the_panel_follows_the_killers_health_and_rounds_through_the_replay() {
        let mut recorded = Recording::default();
        for tick in 100..1161u64 {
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
        let replay = replay(&kill(2, rifle), 1, &recorded, None).unwrap();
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
        for tick in 100..1161u64 {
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
        let mut replay = replay(&kill(2, rifle.clone()), 1, &recorded, None).unwrap();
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
        for tick in 100..1161u64 {
            quiet.push(tick, vec![pose(1, tick < 1000, 5.), pose(2, true, 0.)]);
        }
        let replay = super::replay(&kill(2, rifle), 1, &quiet, None).unwrap();
        let shown = killer_at(&quiet, &replay, &own, 0.).unwrap();
        assert_eq!(shown.health.hp, 100);
        let readout = shown.ammo_readout();
        assert_eq!(
            (readout.in_magazine, readout.capacity),
            (3, Service.specs().capacity)
        );
    }

    /// The killer, player 2, aims from `aim_from` on and is shot down at
    /// `down`; player 1 dies at tick 1000.
    fn aimed(aim_from: u64, down: u64) -> Recording {
        let mut r = Recording::default();
        for tick in 100..1161u64 {
            let mut killer = pose(2, tick < down, 0.);
            killer.aiming = tick >= aim_from;
            r.push(tick, vec![pose(1, tick < 1000, 5.), killer]);
        }
        r
    }

    fn sniped(recording: &Recording) -> Killcam {
        let cause = Cause::Rifle {
            weapon: RifleVariant::SniperBolt.specs().label.into(),
            headshot: false,
            wallbang: false,
        };
        // The victim carried a service rifle; the killcam ignores it.
        let replay = replay(&kill(2, cause), 1, recording, Some("M16A4"));
        Killcam {
            replay,
            ..default()
        }
    }

    /// Plays `killcam` on to `tick`, as [`update`] does.
    fn play_to(killcam: &mut Killcam, recording: &Recording, tick: u64, fired: &[u64]) {
        let replay = killcam.replay.as_mut().unwrap();
        while replay.start + replay.ticks < tick {
            replay.ticks += 1;
            let at = replay.start + replay.ticks;
            replay.step(&recording.at(at as f64), fired.contains(&at));
        }
    }

    #[test]
    fn the_killcam_holds_the_killers_gun_from_the_first_frame() {
        let killcam = sniped(&aimed(2000, 2000));
        let (look, killer) = killcam.view_weapon().expect("the killer's rifle in hand");
        assert_eq!(
            look,
            Look::Bolt,
            "the killer's sniper, not the victim's rifle"
        );
        assert_eq!(killer.rifle, RifleVariant::SniperBolt);
        assert_eq!(killer.ads, 0., "hip fire");
        assert!(!killcam.scoped());

        // A grenade kill shows the rifle the scoreboard lists for the killer.
        let grenade = replay(
            &kill(2, Cause::Grenade),
            1,
            &recording(),
            Some(RifleVariant::Carbine.specs().label),
        )
        .unwrap();
        assert_eq!(grenade.look, Look::Coyote);
        // Without one, the rifle they fired in the window.
        let unlisted = replay(&kill(2, Cause::Grenade), 1, &recording(), None).unwrap();
        assert_eq!(unlisted.look, Look::Charcoal);

        // Skipped or played out, the live view keeps the player's own kit.
        assert!(Killcam::default().view_weapon().is_none());
    }

    #[test]
    fn a_killer_already_aimed_starts_through_the_scope() {
        let recording = aimed(0, 2000);
        let killcam = sniped(&recording);
        let killer = killcam.view_weapon().unwrap().1;
        assert_eq!(killer.ads, 1., "aimed before the replay began");
        assert!(killcam.scoped(), "the scope shows from the first frame");

        // Raising the sights just before the replay starts them partway up.
        let start = sniped(&recording).replay.unwrap().start;
        let raising = sniped(&aimed(start - 3, 2000));
        let partway = raising.view_weapon().unwrap().1.ads;
        assert!(partway > 0. && partway < 1., "mid-transition: {partway}");
    }

    #[test]
    fn the_killers_sights_kick_and_fall_replay_as_recorded() {
        let recording = aimed(900, 1060);
        let mut killcam = sniped(&recording);
        assert_eq!(killcam.view_weapon().unwrap().1.ads, 0.);

        // They aim in over a few ticks, as the server raises the sights.
        play_to(&mut killcam, &recording, 901, &[]);
        let first = killcam.view_weapon().unwrap().1.ads;
        assert!(first > 0. && first < 1., "easing in: {first}");
        play_to(&mut killcam, &recording, 960, &[]);
        assert!(killcam.scoped(), "through the scope once aimed");

        // The fatal shot kicks the rifle back, then it settles.
        play_to(&mut killcam, &recording, 1000, &[1000]);
        let kicked = killcam.view_weapon().unwrap().1;
        assert_eq!(kicked.flash, FLASH);
        assert!(kicked.weapon_offset().z > 0., "pushed back by the shot");
        play_to(&mut killcam, &recording, 1010, &[1000]);
        assert_eq!(killcam.view_weapon().unwrap().1.flash, 0.);

        // Once the killer is down the camera circles them with no rifle.
        play_to(&mut killcam, &recording, 1061, &[1000]);
        assert!(killcam.view_weapon().is_none());
        assert!(!killcam.scoped());
    }

    fn replay_of(cause: Cause) -> Option<Replay> {
        replay(&kill(2, cause), 1, &recording(), None)
    }

    #[test]
    fn full_replay_keeps_history_through_two_and_a_half_seconds_after_death() {
        assert_eq!(TAIL, 2.5);
        // The replay starts as late as the kill report allows, while the
        // recording keeps taking live snapshots and trimming old ones.
        let death = 5000u64;
        let late = ((DELAY + KILL_WAIT) / DT).round() as u64;
        let mut recording = Recording::default();
        let x = |tick: u64| tick as f32 * 0.01;
        let push = |recording: &mut Recording, tick: u64| {
            recording.push(
                tick,
                vec![pose(1, tick < death, 0.), pose(2, true, x(tick))],
            );
        };
        for tick in 0..=death + late {
            push(&mut recording, tick);
        }
        let rifle = Cause::Rifle {
            weapon: "M16A4".into(),
            headshot: false,
            wallbang: false,
        };
        let replay = replay(&kill(2, rifle), 1, &recording, None).unwrap();
        let start = replay.tick(0.) as u64;
        assert_eq!(start, death - 768);
        for step in 0..=replay.length() {
            let tick = start + step;
            let killer = recording.at(tick as f64)[1];
            assert!(
                (killer.feet.x - x(tick)).abs() < 1e-3,
                "tick {tick} trimmed before it was replayed"
            );
            push(&mut recording, death + late + step + 1);
        }
    }

    #[test]
    fn deaths_without_another_killer_have_no_replay() {
        assert!(replay_of(Cause::Fall).is_none());
        assert!(replay_of(Cause::Suicide).is_none());
        assert!(replay_of(Cause::TeamSwitch).is_none());
        assert!(replay(&kill(1, Cause::Grenade), 1, &recording(), None).is_none());
        // Nothing recorded the death: a replay would show the wrong moment.
        assert!(replay(&kill(2, Cause::Grenade), 1, &Recording::default(), None).is_none());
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
