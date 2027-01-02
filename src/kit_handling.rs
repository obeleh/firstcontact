//! Draw-time weapon changes. Keep the action on its authored path even
//! when the next snapshot has already cleared the simulation timer.
use super::{AimSpring, ArmJoint, Figure, actions, binoculars, bolt_hand};
use crate::{
    injury,
    net::{HandAction, Pose},
    sim, skeleton,
};
use bevy::prelude::*;
use fc_sim::character_profile::{Gait, Movement};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub(super) enum Item {
    #[default]
    Rifle,
    Glasses,
    Grenade,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Magazine,
    Draw,
    Stow,
}

/// Fractional simulation ticks on the playback timeline. A reversal
/// starts from the accepted phase, never from a preview that was too fast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ActionClock {
    action: Action,
    start_tick: f64,
    from: f32,
}

impl ActionClock {
    fn phase(self, tick: f64) -> f32 {
        let elapsed = (tick - self.start_tick).max(0.) as f32 * sim::DT;
        let duration = match self.action {
            Action::Magazine => sim::RELOAD_SECONDS,
            // About 65 cm from the fore-end to the hanging palm.
            Action::Draw => 0.82,
            Action::Stow => -0.82,
        };
        (self.from + elapsed / duration).clamp(0., 1.)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub(super) struct Handling {
    pub pitch: Option<Pitch>,
    pub item: Item,
    pub draw: f32,
    pub clock: Option<ActionClock>,
    pub sights: f32,
    pub lift: f32,
    pub charge: f32,
    pub through: f32,
    pub bolt: f32,
    pub release: f32,
    pub reload: f32,
}

/// Keep the arm spring and the trunk on the same draw clock. The
/// underlying mouse input and the simulated ray stay instantaneous.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Pitch {
    pub look: f32,
    pub rate: f32,
}

impl Pitch {
    pub fn new(look: f32, rate: f32) -> Self {
        Self {
            look: look.clamp(-1.1, 1.1),
            rate: rate.clamp(-1., 1.),
        }
    }
}

impl Handling {
    pub fn new(p: &Pose) -> Self {
        // An observer can first see a player in the middle of an action.
        let request = Request::remote(p);
        Self {
            item: request.item,
            draw: f32::from(request.item != Item::Rifle),
            charge: request.charge,
            through: match p.action {
                HandAction::Throw(t) => t,
                _ => 0.,
            },
            bolt: request.bolt,
            lift: f32::from(p.glasses && p.aiming),
            reload: if p.rifle_reload() > 0. {
                injury::reload_progress(p.reload)
            } else {
                0.
            },
            ..default()
        }
    }

    /// The rendered arms cover about 17 cm on the way to the eye,
    /// most of it in the middle of the eased raise. Give them enough
    /// time to traverse that arc independently of camera zoom.
    pub fn aim(self, target: f32, dt: f32) -> f32 {
        let step = 2.8 * dt.min(1. / 30.);
        self.sights + (target - self.sights).clamp(-step, step)
    }

    pub fn at_rifle(self) -> bool {
        self.draw == 0. && self.reload == 0. && self.bolt == 0.
    }

    /// The launcher takes both hands immediately and skips advance_at().
    /// A suspended grenade would otherwise reappear when it is lowered.
    pub fn stow_grenade(&mut self) {
        if self.item == Item::Grenade {
            self.item = Item::Rifle;
            self.draw = 0.;
            self.charge = 0.;
            self.through = 0.;
        }
    }

    /// Use the same drawn stroke for the local shadow and the observer.
    /// On cancellation keep the item until the glove reaches the carrier.
    pub fn held<T>(self, previous: Option<T>, selected: Option<T>) -> Option<T> {
        if self.item != Item::Grenade || self.draw < 0.6 || self.through >= actions::THROW_RELEASE {
            None
        } else if self.through > 0. {
            previous.or(selected)
        } else {
            selected.or(previous)
        }
    }

    // Only one path changes at a time. On reversal, walk back from the
    // last drawn sample, including when a second switch cancels the first.
    pub fn advance_at(
        &mut self,
        request: Request,
        tick: f64,
        dt: f32,
        sample: impl Fn(Self) -> Figure,
    ) -> Figure {
        let previous = *self.pitch.get_or_insert(request.pitch);
        let start = *self;
        let dt = dt.min(1. / 30.);
        let mut goal = self.next(request, tick, dt);
        // A large mouse delta must not monopolize the action clock.
        // Propose one short arc, then measure how much fits this frame.
        let step = 3.5 * dt;
        goal.pitch = Some(Pitch {
            look: previous.look + (request.pitch.look - previous.look).clamp(-step, step),
            rate: request.pitch.rate,
        });
        if start == goal {
            return sample(start);
        }
        let from = sample(start);
        let mut t = 1.;
        // Limit the clock, not the wrists. Clipping either hand separately
        // would pull it off a turning receiver or a rising binocular barrel.
        for iteration in 0..16 {
            let at = start.between(goal, t);
            let f = sample(at);
            let mut cost = seconds(&from, &f, start.through, at.through);
            if start.reload != at.reload || start.lift != at.lift || start.draw != at.draw {
                cost = cost.max(super::contact::finger_seconds(&from, start, &f, at));
            }
            if cost <= dt + 1e-5 {
                *self = at;
                return f;
            }
            // A propped elbow can be almost tangent to the floor.
            // Back off geometrically if the linear estimate stalls.
            t *= ((dt / cost) * 0.98).min(if iteration < 3 { 1. } else { 0.5 });
        }
        from
    }

    fn between(self, mut goal: Self, t: f32) -> Self {
        if t == 1. {
            return goal;
        }
        if let (Some(a), Some(b)) = (self.pitch, goal.pitch) {
            goal.pitch = Some(Pitch {
                look: a.look.lerp(b.look, t),
                rate: a.rate.lerp(b.rate, t),
            });
        }
        // An endpoint preview can still be rejected by the reach budget.
        goal.clock = goal.clock.or(self.clock);
        goal.draw = self.draw.lerp(goal.draw, t);
        goal.sights = self.sights.lerp(goal.sights, t);
        goal.lift = self.lift.lerp(goal.lift, t);
        goal.charge = self.charge.lerp(goal.charge, t);
        goal.through = self.through.lerp(goal.through, t);
        goal.bolt = self.bolt.lerp(goal.bolt, t);
        goal.release = self.release.lerp(goal.release, t);
        goal.reload = self.reload.lerp(goal.reload, t);
        goal
    }

    fn draw_toward(&mut self, drawing: bool, tick: f64, dt: f32) {
        if self.item != Item::Glasses {
            self.draw += (f32::from(drawing) - self.draw).clamp(-2. * dt, 2. * dt);
            return;
        }
        let action = if drawing { Action::Draw } else { Action::Stow };
        let clock = self
            .clock
            .filter(|c| c.action == action)
            .unwrap_or(ActionClock {
                action,
                start_tick: tick - (dt / sim::DT) as f64,
                from: self.draw,
            });
        let target = clock.phase(tick);
        self.draw += (target - self.draw).clamp(-2. * dt, 2. * dt);
        self.clock = (self.draw != f32::from(drawing)).then_some(clock);
    }

    /// The remaining-time sample gives us the start even if we joined
    /// mid-reload. Never release ahead of the timer. Re-anchor on a
    /// seek or a correction larger than a simulation tick.
    fn magazine_phase(&mut self, tick: f64, remaining: f32) -> f32 {
        let phase = injury::reload_progress(remaining);
        let clock = self
            .clock
            .filter(|c| {
                c.action == Action::Magazine
                    && (c.phase(tick) - phase).abs() * sim::RELOAD_SECONDS <= sim::DT
            })
            .unwrap_or(ActionClock {
                action: Action::Magazine,
                start_tick: tick - (phase * sim::RELOAD_SECONDS / sim::DT) as f64,
                from: 0.,
            });
        self.clock = Some(clock);
        clock.phase(tick).min(phase).max(self.reload)
    }

    fn next(mut self, r: Request, tick: f64, dt: f32) -> Self {
        let approach = |a: f32, b: f32, rate: f32| a + (b - a).clamp(-dt * rate, dt * rate);
        if self.sights > 0. && (r.item != Item::Rifle || r.reload > 0. || r.bolt > 0.) {
            self.sights = self.aim(0., dt);
            return self;
        }
        if self.draw > 0. {
            let keep = self.item == r.item;
            if self.item == Item::Glasses && self.draw == 1. && (self.lift > 0. || keep) {
                self.lift = binoculars::travel(self.lift, if keep { r.aim } else { 0. }, dt);
            } else if self.item == Item::Grenade
                && self.draw == 1.
                && (keep || self.charge > 0. || self.through > 0.)
            {
                if r.released || self.through > 0. {
                    self.through = (self.through + dt).min(1.);
                } else {
                    self.charge = approach(self.charge, if keep { r.charge } else { 0. }, 1.);
                }
            } else {
                self.draw_toward(keep, tick, dt);
            }
            return self;
        }
        if self.bolt > 0. || (r.bolt > 0. && r.item == Item::Rifle && self.reload == 0.) {
            if r.item != Item::Rifle || r.bolt == 0. || self.release > 0. {
                self.release = approach(self.release, 1., 4.);
            } else {
                self.bolt = approach(self.bolt, r.bolt, 1.);
            }
            return self;
        }
        let switching = r.item != Item::Rifle;
        if self.reload > 0. || (r.reload > 0. && !switching) {
            // Before release the old magazine can be pushed straight back.
            // After release park the replacement in the pouch or finish
            // seating it if it has already cleared the lip.
            let goal = if r.reload > 0. && !switching {
                self.magazine_phase(tick, r.reload)
            } else if self.reload < actions::DROP {
                0.
            } else if switching && self.reload < actions::CLEAR {
                actions::TAKE
            } else {
                1.
            };
            if !switching || self.reload != goal {
                self.reload = approach(self.reload, goal, 1.35);
                return self;
            }
        }
        self.item = r.item;
        if switching {
            self.draw_toward(true, tick, dt);
        } else {
            self.sights = self.aim(r.aim, dt);
        }
        self
    }

    pub fn finish(&mut self) {
        if self.bolt == 1. || self.release == 1. {
            self.bolt = 0.;
            self.release = 0.;
        }
        if self.reload == 0. || self.reload == 1. {
            if self.clock.is_some_and(|c| c.action == Action::Magazine) {
                self.clock = None;
            }
            self.reload = 0.;
        }
        if self.through == 1. {
            self.through = 0.;
            self.charge = 0.;
        }
    }

    pub fn pose(
        self,
        p: &Pose,
        gait: Gait,
        lag: &AimSpring,
        held: f32,
        habit: Option<(f32, injury::IdleProfile, Movement, f32)>,
    ) -> Figure {
        let mut input = *p;
        let mut lag = *lag;
        if let Some(pitch) = self.pitch {
            input.pitch = pitch.look;
            lag.rate.y = pitch.rate;
        }
        let p = &input;
        let ads = self.sights;
        let mut rifle = *p;
        rifle.glasses = false;
        // Preserve the planted poles across the first reload sample.
        // The free-arm solve otherwise unplants both elbows at once.
        let prone_reload = self.reload > 0. && injury::Rig::new(p.height, p.lean, 0.).prone > 0.5;
        rifle.reload = if self.reload == 0. || prone_reload {
            0.
        } else {
            (1. - self.reload) * sim::RELOAD_SECONDS
        };
        let speed = p.speed.length();
        let mut f = fc_server::rewind::body_with_gait(&rifle, ads, gait).figure;
        if let Some((phase, idle, style, pace)) = habit {
            f.habit_with(
                phase,
                (1. - ads) * (1. - speed / 2.) * (1. - self.draw),
                idle,
            );
            f.tactical(Quat::from_rotation_y(-p.yaw) * p.speed, ads, style, pace);
        }
        lag.pose_with_idle(&mut f, held, habit.map(|(_, idle, ..)| (idle, speed)));
        if prone_reload {
            actions::prone_reload(&mut f, self.reload);
        }
        if self.bolt > 0. {
            bolt(&mut f, self.bolt, self.release);
        }
        if self.draw == 0. {
            return f;
        }
        let other = if self.item == Item::Glasses {
            let mut other = binoculars::remote(p, self.lift, gait);
            super::follow_elevation(&mut other, [1.; 2], false);
            other
        } else {
            let mut other = fc_server::rewind::body_with_gait(
                &Pose {
                    reload: 0.,
                    ..rifle
                },
                0.,
                gait,
            )
            .figure;
            let cooldown = if self.through > 0. {
                sim::FRAG_COOLDOWN_SECONDS - self.through
            } else {
                0.
            };
            actions::toss(
                &mut other,
                if self.through == 1. { 0. } else { self.charge },
                cooldown,
            );
            other
        };
        exchange(f, other, self.draw)
    }
}

#[derive(Default, Clone, Copy)]
pub(super) struct Request {
    pub pitch: Pitch,
    pub item: Item,
    pub aim: f32,
    pub reload: f32,
    pub bolt: f32,
    pub charge: f32,
    pub released: bool,
}

impl Request {
    pub fn remote(p: &Pose) -> Self {
        let mut r = Self {
            item: if p.glasses {
                Item::Glasses
            } else {
                Item::Rifle
            },
            aim: f32::from(p.aiming),
            reload: p.rifle_reload(),
            ..default()
        };
        match p.action {
            HandAction::Bolt(t) => r.bolt = t,
            HandAction::Frag(t) | HandAction::Smoke(t) => {
                r.item = Item::Grenade;
                r.charge = t;
            }
            HandAction::Throw(_) => {
                // Both quick throws and the last grenade can have the rifle
                // selected at release. Let the same arm path follow through.
                r.item = Item::Grenade;
                r.released = true;
            }
            HandAction::None => {}
        }
        r
    }
}

fn seconds(a: &Figure, b: &Figure, before: f32, after: f32) -> f32 {
    let reaching = b.prone > 0.5 && (a.reload < 1. || b.reload < 1.);
    let a = a.drivers();
    let b = b.drivers();
    let mut time = 0f32;
    if before != after {
        // Three hinges sum to 3.65 radians per unit of curl. Opening
        // by up to 0.7 adds 2.56 radians to the wrist's rotation.
        let opening = (actions::opening(after) - actions::opening(before)).abs();
        time = (a.hands[1].angle_between(b.hands[1]) + 2.6 * opening) / 6.4;
    }
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let frame = |d: &skeleton::Drivers| {
            let wrist = skeleton::wrist(side, d.held[i], d.hands[i]);
            let upper = (d.elbows[i] - d.shoulders[i]).normalize();
            let lower = (wrist - d.elbows[i]).normalize();
            let hinge = upper.cross(lower).normalize_or(Vec3::X);
            let turn = Quat::from_mat3(&Mat3::from_cols(upper, hinge.cross(upper), hinge));
            let bend = upper.angle_between(lower);
            (wrist, turn, bend, turn * Quat::from_rotation_z(bend))
        };
        let (w, u, t, l) = frame(&a);
        let (x, v, s, m) = frame(&b);
        // Measure the throw from the moving shoulder. The clavicle
        // raises the whole arm and should not delay the release.
        let shift = if before != after {
            let local = |d: &skeleton::Drivers| {
                d.chest.rotation.inverse() * (d.shoulders[i] - d.chest.translation)
            };
            b.chest.rotation * (local(&b) - local(&a))
        } else {
            Vec3::ZERO
        };
        let distance = (w + shift)
            .distance(x)
            .max((a.held[i] + shift).distance(b.held[i]))
            .max((a.elbows[i] + shift).distance(b.elbows[i]));
        let rotation = u
            .angle_between(v)
            .max(l.angle_between(m))
            .max((s - t).abs())
            .max(a.hands[i].angle_between(b.hands[i]))
            .max((l.inverse() * a.hands[i]).angle_between(m.inverse() * b.hands[i]));
        // The prone glove crosses the full forearm span in the
        // TAKE..SEAT interval. Keep the angular budget on both arms.
        let speed = if reaching && i == 0 { 1.5 } else { 0.8 };
        time = time.max(distance / speed).max(rotation / 6.);
    }
    time
}

// Follow the existing M24 knob, including the scale of the receiver.
fn bolt(f: &mut Figure, t: f32, release: f32) {
    let length = sim::RifleVariant::SniperBolt.specs().barrel_scale;
    let offset = f.hands[1] - injury::RIFLE - f.raise;
    let grip = Transform::from_translation(offset.with_z(offset.z / length));
    let hand = bolt_hand(grip, t);
    let mut delta = hand.translation - grip.translation;
    delta.z *= length;
    f.hands[1] += delta * (1. - release);
    f.rolls[1] = hand.rotation.slerp(Quat::IDENTITY, release) * f.rolls[1];
    limit_roll(f, 1);
}

/// Roll the glove about the forearm without moving its grip socket.
/// Re-solve the wrist because its pivot is behind the palm.
pub(super) fn limit_roll(f: &mut Figure, i: usize) {
    let side = [-1., 1.][i];
    let pole = f.elbows[i];
    for _ in 0..4 {
        let turn = f.hand_rotations()[i];
        let w = skeleton::wrist(side, f.hands[i], turn);
        let elbow = skeleton::elbow(f.shoulders[i], w, pole);
        f.elbows[i] = elbow;
        let upper = (elbow - f.shoulders[i]).normalize();
        let lower = (w - elbow).normalize();
        let twist =
            super::collapse::limits::forearm_twist(side, upper, lower, turn).unwrap_or_default();
        let roll = twist.clamp(-1.27, 1.27) - twist;
        if roll.abs() < 0.001 {
            break;
        }
        f.rolls[i] = Quat::from_axis_angle(lower, roll) * f.rolls[i];
    }
}

pub(super) const OPTICS_GRASP: f32 = 0.44;

// Both endpoints are sampled on today's body. Move the receiver to its
// sling across the front of the jacket and let the support arm unfold.
fn exchange(a: Figure, b: Figure, t: f32) -> Figure {
    let mut f = b;
    let start = a.drivers();
    let end = b.drivers();
    let gun = a.arms * ArmJoint::Rifle.pose(&a) * Transform::from_translation(injury::RIFLE);
    let stow = b.chest
        * Transform::from_xyz(0.148, 0.287, -0.215).with_rotation(Quat::from_euler(
            EulerRot::YXZ,
            1.31,
            -0.92,
            0.,
        ));
    // Pass the rifle to the left of the optics. The two paths need
    // the most separation as the bells clear the pouch, about a third
    // of the way through the stroke. Reverse the same arc on stow.
    let pass = if b.hold.is_some() {
        6.75 * t * (1. - t).powi(2)
    } else {
        0.
    };
    let rot = gun.rotation.slerp(stow.rotation, t);
    f.arms = Transform::from_translation(
        gun.translation.lerp(stow.translation, t) - rot * injury::RIFLE
            + vec3(-0.070, 0., -0.024) * pass,
    )
    .with_rotation(rot);
    f.raise = Vec3::ZERO;
    f.reload = 1.;
    let origin = f.arms.translation;
    let local = |v: Vec3| rot.inverse() * (v - origin);
    f.chest.translation = a.chest.translation.lerp(b.chest.translation, t);
    f.chest.rotation = a.chest.rotation.slerp(b.chest.rotation, t);
    let turns = f.hand_rotations();
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let turn = rot.inverse() * start.hands[i].slerp(end.hands[i], t);
        f.rolls[i] = turn * turns[i].inverse() * f.rolls[i];
        f.shoulders[i] = local(start.shoulders[i].lerp(end.shoulders[i], t));
        let clear = if i == 1 {
            Vec3::X * (0.070 * pass)
        } else {
            Vec3::ZERO
        };
        f.hands[i] = local(start.held[i].lerp(end.held[i], t) + clear);
        let wrist = skeleton::wrist(side, f.hands[i], turn);
        f.elbows[i] = skeleton::elbow(
            f.shoulders[i],
            wrist,
            local(start.elbows[i].lerp(end.elbows[i], t)),
        );
        if b.hold.is_none() || t >= 1. {
            continue;
        }
        if i == 1 {
            // The outside arc moves the palm towards the thumb. Keep
            // the barrel fixed and give at the carrying elbow instead.
            super::align_wrist(&mut f, i);
            continue;
        }
        // During an interrupted reload the free palm travels from
        // the pouch to rest. Turn it about the wrist rather than moving
        // a nearly straight elbow. In prone also ease out of flexion.
        let fore = (wrist - f.elbows[i]).normalize_or_zero();
        let thumb = turn * super::wrist_thumb(i);
        let deviation = fore.dot(thumb).clamp(-1., 1.).asin();
        let limit = 24_f32.to_radians();
        let axis = fore.cross(thumb).normalize_or(Vec3::X);
        let mut free = Quat::from_axis_angle(axis, deviation - deviation.clamp(-limit, limit));
        let hand = free * turn * skeleton::forearm(side);
        let bend = hand.angle_between(fore);
        let flex = 69_f32.to_radians();
        if bend > flex {
            free =
                Quat::from_axis_angle(hand.cross(fore).normalize_or(Vec3::X), bend - flex) * free;
        }
        f.rolls[i] = free * f.rolls[i];
        f.hands[i] = wrist + free * (f.hands[i] - wrist);
    }
    if let Some(h) = &mut f.hold {
        // Lock the barrel in the turning palm, not the sling frame.
        // On reversal, keep the same grasp until the cups are inside
        // the carrier. The hand can then open to reacquire the rifle.
        let pair = b.arms * h.pair;
        let palm = rot.inverse() * start.hands[1].slerp(end.hands[1], t);
        let turn = palm * end.hands[1].inverse() * pair.rotation;
        let socket = pair.rotation.inverse() * (end.held[1] - pair.translation);
        let pocket = local(f.chest.transform_point(vec3(0.175, 0.30, -0.065)));
        let lift = ((t - 0.10) / (OPTICS_GRASP - 0.10)).clamp(0., 1.);
        h.pair = Transform::from_translation(
            pocket.lerp(f.hands[1] - turn * socket, lift * lift * (3. - 2. * lift)),
        )
        .with_rotation(turn);
    }
    f
}

// A released magazine no longer inherits the owner's translation, turn,
// breathing, or reload clock. Convert back only for the existing mesh parent.
#[derive(Default)]
pub(super) struct Magazine {
    released: Option<Drop>,
    previous: f32,
}

struct Drop {
    origin: Transform,
    velocity: Vec3,
    elapsed: f32,
    landing: f32,
    normal: Vec3,
}

impl Drop {
    // All three shells use a feed-lip pivot, 54 mm across the ribs.
    const CENTRE: Vec3 = vec3(0., -0.075, -0.011);
    const HALF: Vec3 = vec3(0.027, 0.102, 0.045);
    const G: f32 = 9.81;
    const SETTLE: f32 = 0.21;

    fn spin(&self, t: f32) -> Quat {
        self.origin.rotation * Quat::from_rotation_x(-2.6 * t)
    }

    fn extent(&self, rotation: Quat) -> f32 {
        (rotation.inverse() * self.normal).abs().dot(Self::HALF)
    }

    fn release(
        origin: Transform,
        velocity: Vec3,
        elapsed: f32,
        floor: f32,
        map: &sim::Range,
    ) -> Self {
        let centre = origin.transform_point(Self::CENTRE);
        // Sample at the predicted footprint, including lateral travel.
        let flight = |speed: f32, g: f32, gap: f32| {
            (speed + (speed * speed + 2. * g * gap.max(0.)).sqrt()) / g
        };
        let time = flight(velocity.y, Self::G, centre.y - floor);
        let above = centre + velocity.with_y(0.) * time + Vec3::Y * 0.2;
        let (ground, normal) = map
            .ray(above, Vec3::NEG_Y, 4.)
            .filter(|hit| hit.normal.y > 0.5)
            .map_or((above.with_y(floor), Vec3::Y), |hit| {
                (hit.point, hit.normal)
            });
        let mut drop = Self {
            origin,
            velocity,
            elapsed,
            landing: 0.,
            normal,
        };
        // Refine the time of first corner contact as the shell tumbles.
        let height = (centre - ground).dot(normal);
        let speed = velocity.dot(normal);
        let g = Self::G * normal.y;
        for _ in 0..4 {
            let gap = height - drop.extent(drop.spin(drop.landing));
            drop.landing = flight(speed, g, gap);
        }
        let impact = drop.centre(drop.landing);
        drop.origin.translation +=
            normal * (drop.extent(drop.spin(drop.landing)) - (impact - ground).dot(normal));
        drop
    }

    fn centre(&self, t: f32) -> Vec3 {
        self.origin.transform_point(Self::CENTRE) + self.velocity * t
            - Vec3::Y * (0.5 * Self::G * t * t)
    }

    fn world(&self) -> (Vec3, Quat) {
        let t = self.elapsed.min(self.landing);
        let mut centre = self.centre(t);
        let mut spin = self.spin(t);
        let after = self.elapsed - t;
        if after > 0. {
            let n = self.normal;
            let hit = self.velocity - Vec3::Y * (Self::G * t);
            // Dirt absorbs most of the normal impulse. The contacting
            // edge rolls over to the nearer broad face during the bounce.
            let up = -hit.dot(n) * 0.15;
            let bounce = (up * after - 0.5 * Self::G * n.y * after * after).max(0.);
            let side = spin * Vec3::X;
            let flat = Quat::from_rotation_arc(side * n.dot(side).signum(), n) * spin;
            let t = (after / Self::SETTLE).min(1.);
            let roll = t * (2. - t);
            let turn = spin.slerp(flat, roll);
            let slide = hit - n * hit.dot(n);
            centre += slide * (0.5 * Self::SETTLE * roll)
                + n * (self.extent(turn) - self.extent(spin) + bounce);
            spin = turn;
        }
        (centre - spin * Self::CENTRE, spin)
    }
}

impl Magazine {
    pub fn props(
        &mut self,
        root: Transform,
        f: &Figure,
        h: Handling,
        dt: f32,
        map: &sim::Range,
    ) -> super::Props {
        super::Props {
            spent: self.update(root, f, h.reload, dt, map),
            draw: h.draw,
            pouched: (actions::DROP..=actions::TAKE).contains(&h.reload),
        }
    }

    pub fn update(
        &mut self,
        root: Transform,
        f: &Figure,
        phase: f32,
        dt: f32,
        map: &sim::Range,
    ) -> Option<Transform> {
        if self.previous < actions::DROP && (actions::DROP..actions::TAKE).contains(&phase) {
            let origin = root * (f.arms * actions::pulled(f, actions::DROP));
            let velocity = root.rotation * f.arms.rotation * vec3(-0.15, 0., -0.18) - Vec3::Y;
            // The threshold usually falls between two drawn poses. Start
            // gravity there, without pausing the empty for a whole frame.
            let elapsed = dt * (phase - actions::DROP) / (phase - self.previous);
            self.released = Some(Drop::release(
                origin,
                velocity,
                elapsed,
                root.translation.y,
                map,
            ));
        } else if let Some(drop) = &mut self.released {
            drop.elapsed = (drop.elapsed + dt).min(drop.landing + 0.5);
        }
        self.previous = phase;
        // Keep the most recent empty on the ground until the next ejection.
        let (point, spin) = self.released.as_ref()?.world();
        let at = root.rotation.inverse() * (point - root.translation) / root.scale;
        Some(
            Transform::from_translation(f.arms.rotation.inverse() * (at - f.arms.translation))
                .with_rotation(((root.rotation * f.arms.rotation).inverse() * spin).normalize()),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::super::collapse;
    use super::*;
    use skeleton::{
        LOWERARM01_L, LOWERARM01_R, UPPERARM01_L, UPPERARM01_R, WRIST_L, WRIST_R, solve,
    };

    fn pose(stage: Handling) -> Figure {
        pose_at_height(stage, sim::Player::default().height)
    }

    fn pose_at_height(stage: Handling, height: f32) -> Figure {
        let p = Pose::of(
            1,
            &sim::Player {
                height,
                ..default()
            },
        );
        let seed = 1.854;
        stage.pose(
            &p,
            fc_sim::character_profile::standard().gait,
            &AimSpring::default(),
            0.,
            Some((
                seed,
                injury::IdleProfile::of(seed),
                fc_sim::character_profile::standard().movement,
                0.,
            )),
        )
    }

    #[test]
    fn both_objectives_clear_the_rear_sight_during_a_reversed_draw() {
        let mut clearance = f32::INFINITY;
        for reload in [0., actions::TAKE] {
            for step in 1..=100 {
                let f = pose(Handling {
                    item: Item::Glasses,
                    draw: step as f32 / 100.,
                    reload,
                    ..default()
                });
                let pair = f.hold.unwrap().pair;
                // The windage drum spans 66 mm across the receiver.
                // Bound it with a row of 12 mm radius spheres and
                // include the rolled lip of each 63 mm objective.
                for i in -5..=5 {
                    let drum = injury::RIFLE + vec3(0.0065 * i as f32, -0.018, -0.293);
                    let p = pair.rotation.inverse() * (drum - pair.translation);
                    let dz = p.z - p.z.clamp(-0.146, -0.024);
                    let dr = vec2(p.x.abs() - 0.034, p.y).length();
                    clearance = clearance.min(dr.hypot(dz) - 0.012 - 0.0315);
                }
            }
        }
        println!("Rear sight to optics {:.1} mm", clearance * 1000.);
        assert!(clearance > 0.);
    }

    #[test]
    fn clavicles_follow_unbraced_arms() {
        use skeleton::{BONES, CLAVICLE_L, CLAVICLE_R, PELVIS};
        let measure = |stage, i: usize| {
            let f = pose(stage);
            let d = f.drivers();
            let chest = super::super::Joint::Chest.pose(&f);
            let q = chest.rotation.inverse();
            let anchor = BONES[[CLAVICLE_L, CLAVICLE_R][i]].head - PELVIS;
            let reach = q * (d.shoulders[i] - chest.translation) - anchor;
            let arm = q * (d.elbows[i] - d.shoulders[i]);
            (
                arm.angle_between(Vec3::NEG_Y).to_degrees(),
                reach.normalize().y.asin().to_degrees(),
            )
        };
        let glasses = Handling {
            item: Item::Glasses,
            draw: 1.,
            ..default()
        };
        let grenade = Handling {
            item: Item::Grenade,
            draw: 1.,
            ..default()
        };
        for (name, i, start, end) in [
            (
                "throw",
                1,
                grenade,
                Handling {
                    charge: 1.,
                    through: actions::THROW_RELEASE,
                    ..grenade
                },
            ),
            (
                "left barrel",
                0,
                glasses,
                Handling {
                    lift: 1.,
                    ..glasses
                },
            ),
            (
                "right barrel",
                1,
                glasses,
                Handling {
                    lift: 1.,
                    ..glasses
                },
            ),
            (
                "pouch",
                0,
                Handling {
                    reload: actions::TAKE,
                    ..default()
                },
                Handling {
                    reload: actions::SEAT,
                    ..default()
                },
            ),
        ] {
            let a = measure(start, i);
            let b = measure(end, i);
            let gain = (b.1 - a.1) / (b.0 - a.0);
            println!("{name} arm/clavicle {a:.2?} to {b:.2?}, gain {gain:.3}");
            assert!((0.16..=0.26).contains(&gain), "{name}: {gain}");
        }
    }

    #[test]
    fn prone_reload_draws_carries_and_seats_on_the_reload_clock() {
        for hz in [30, 60, 120] {
            let dt = 1. / hz as f32;
            let mut handling = Handling::default();
            let player = sim::Player {
                height: 0.5,
                ..default()
            };
            let p = Pose::of(1, &player);
            let phases = [actions::DROP, actions::TAKE, actions::SEAT, 1.];
            let mut events = [None; 4];
            let mut peak = [0_f32; 4];
            let mut previous = None;
            let mut gap = 0_f32;
            for frame in 0..=2 * hz {
                let t = frame as f32 * dt;
                let request = Request {
                    reload: (sim::RELOAD_SECONDS - t).max(0.),
                    ..default()
                };
                let f = handling.advance_at(request, (t / sim::DT) as f64, dt, |at| {
                    at.pose(
                        &p,
                        fc_sim::character_profile::standard().gait,
                        &AimSpring::default(),
                        0.,
                        None,
                    )
                });
                let phase = handling.reload;
                let d = f.drivers();
                let b = solve(&d);
                let palm = d.held[0];
                let mag = f.arms * actions::magazine(&f);
                if (actions::TAKE..actions::SEAT).contains(&phase) {
                    let socket = mag.transform_point(actions::CUP);
                    gap = gap.max(socket.distance(palm));
                }
                for (event, at) in events.iter_mut().zip(phases) {
                    if phase >= at && event.is_none() {
                        *event = Some(t);
                    }
                }
                let joints = [UPPERARM01_L, LOWERARM01_L, WRIST_L];
                let [a, e, w] = joints.map(|j| b[j].translation);
                let upper = (e - a).normalize();
                let fore = (w - e).normalize();
                let turn = b[WRIST_L].rotation;
                let thumb = turn * super::super::wrist_thumb(0);
                let twist = collapse::limits::forearm_twist(-1., upper, fore, turn).unwrap();
                let bend = upper.angle_between(fore);
                let dev = fore.dot(thumb).asin();
                for (i, v) in [bend, twist, dev].into_iter().enumerate() {
                    peak[i] = peak[i].max(v.abs().to_degrees());
                }
                let now = joints.map(|j| b[j].rotation);
                if let Some(old) = previous.replace(now) {
                    for (a, b) in old.into_iter().zip(now) {
                        peak[3] = peak[3].max(a.angle_between(b).to_degrees() / dt);
                    }
                }
                handling.finish();
            }
            println!(
                "{hz} Hz prone event times {events:?}, elbow/twist/deviation/rate {peak:.2?}, palm slip {:.2} mm",
                1000. * gap
            );
            assert!(handling.at_rifle() && gap < 0.001);
            for (event, at) in events.into_iter().zip(phases) {
                let delay = event.unwrap() - at * sim::RELOAD_SECONDS;
                assert!((-1e-4..=dt + 0.001).contains(&delay), "{at}: {delay}");
            }
            for (angle, limit) in peak.into_iter().zip([145., 80., 25., 400.]) {
                assert!(angle <= limit);
            }
        }
    }

    #[test]
    fn fast_pitch_and_raise_share_the_same_reach_budget() {
        for height in [1.75, 1.25, 0.68] {
            for hz in [30, 60, 120] {
                let mut stage = Handling::default();
                let mut lag = AimSpring::default();
                let dt = 1. / hz as f32;
                let mut previous = None;
                let mut peak = 0f32;
                for frame in 0..hz * 6 {
                    let t = frame as f32 * dt;
                    // Repeated fast sweeps, a reversal mid-raise, then
                    // a full mouse flick in a single input sample.
                    let pitch = if t < 2. {
                        (t * 3.2).sin()
                    } else if t < 3. {
                        1.47
                    } else if t < 4.5 {
                        -1.47
                    } else {
                        0.
                    };
                    lag.advance(0., pitch, dt);
                    let request = Request {
                        pitch: Pitch::new(pitch, lag.rate.y),
                        aim: f32::from((0.2..3.5).contains(&t)),
                        ..default()
                    };
                    let p = Pose::of(
                        1,
                        &sim::Player {
                            pitch,
                            height,
                            ..default()
                        },
                    );
                    let f = stage.advance_at(request, (t / sim::DT) as f64, dt, |at| {
                        at.pose(
                            &p,
                            fc_sim::character_profile::standard().gait,
                            &lag,
                            0.,
                            None,
                        )
                    });
                    let d = f.drivers();
                    let b = solve(&d);
                    let points = [
                        d.held[0],
                        d.held[1],
                        b[WRIST_L].translation,
                        b[WRIST_R].translation,
                        b[LOWERARM01_L].translation,
                        b[LOWERARM01_R].translation,
                    ];
                    if let Some(last) = previous {
                        for (a, z) in points.into_iter().zip(last) {
                            peak = peak.max(a.distance(z));
                        }
                    }
                    previous = Some(points);
                    if frame == hz * 2 {
                        assert!(stage.sights > 0.99, "{stage:?}");
                    }
                    if frame == hz * 6 - 1 {
                        assert!(
                            stage.pitch.unwrap().look.abs() < 0.001 && stage.sights < 0.001,
                            "{stage:?}"
                        );
                    }
                }
                println!("{height} m, {hz} Hz, peak {} mm", peak * 1000.);
                assert!(peak <= 0.90 * dt);
            }
        }
    }

    #[test]
    fn charge_pulls_the_ring_and_releases_above_the_shoulder() {
        use skeleton::*;
        let mut h = Handling::default();
        let dt = 1. / 30.;
        let mut last = Vec3::ZERO;
        let mut pulls = 0;
        let mut release = None;
        let mut wind = 0.;
        let mut follow = false;
        for i in 0..205 {
            let request = Request {
                item: if (8..129).contains(&i) {
                    Item::Grenade
                } else {
                    Item::Rifle
                },
                charge: ((i as f32 - 44.) / 30.).clamp(0., 1.),
                released: (99..129).contains(&i),
                ..default()
            };
            let before = h.through;
            let f = h.advance_at(request, i as f64 * (dt / sim::DT) as f64, dt, pose);
            let mut d = f.drivers();
            super::super::contact::grenade_grip(&mut d, h.draw, h.through);
            let b = solve(&d);
            let wrist = b[WRIST_R].translation;
            let elbow = b[LOWERARM01_R].translation;
            let shoulder = b[UPPERARM01_R].translation;
            let flex = (elbow - shoulder).angle_between(wrist - elbow).to_degrees();
            let chest = f.chest.rotation.to_euler(EulerRot::YXZ).0.to_degrees();
            let pull = actions::pull(h.charge, h.through);
            if h.draw == 1. && h.through == 0. && pull < 1. {
                let grip = f.arms * super::super::ArmJoint::GripHand.pose(&f);
                let ring = grip.transform_point(super::super::frag::ring_in_glove(pull));
                let hook = b[FINGER2_2_L]
                    .translation
                    .lerp(b[FINGER2_3_L].translation, 0.6);
                assert!(
                    ring.distance(hook) < 0.005,
                    "missed by {} m",
                    ring.distance(hook)
                );
                // Both held fuses put the spoon on the negative Z side
                // of the grip. Allow for the wider smoke spoon (32 mm)
                // plus the gloved pad (10 mm) over the body of the fuse.
                let origin = grip.transform_point(super::super::frag::ring_in_glove(0.));
                let outward = grip.rotation * Vec3::NEG_Z;
                for j in [FINGER3_3_L, FINGER4_3_L, FINGER5_3_L] {
                    let tip = b[j].transform_point(BONES[j].tail - BONES[j].head);
                    for at in [b[j - 1].translation, b[j].translation, tip] {
                        let clearance = (at - origin).dot(outward);
                        assert!(clearance > 0.042, "frame {i} bone {j}: {clearance}");
                    }
                }
                pulls += usize::from(pull > 0.);
            }
            if i == 98 {
                assert_eq!(h.charge, 1.);
                assert_eq!(pull, 1.);
                wind = chest;
            }
            if before < actions::THROW_RELEASE && h.through >= actions::THROW_RELEASE {
                println!(
                    "Release at {i}, flex {flex:.2} deg, chest turn {:.2} deg, wrist rise {:.3} m/s",
                    chest - wind,
                    (wrist.y - last.y) / dt
                );
                release = Some(i);
                assert!(flex < 25. && chest - wind > 25.);
                assert!(wrist.y > shoulder.y + 0.15 && wrist.y >= last.y);
                assert!(wrist.z < last.z);
            }
            if (0.54..0.64).contains(&h.through) && wrist.x < shoulder.x && wrist.y < shoulder.y {
                follow = true;
            }
            last = wrist;
            h.finish();
        }
        assert!(pulls >= 4 && follow && h.at_rifle());
        assert_eq!(release, Some(125));
    }

    #[test]
    fn grenade_leaves_the_opening_hand_at_forward_reach() {
        use skeleton::*;
        for fps in [30, 60, 120] {
            for charge in [0., 0.1, 1.] {
                let mut h = Handling {
                    item: Item::Grenade,
                    draw: 1.,
                    charge,
                    ..default()
                };
                let dt = 1. / fps as f32;
                let mut previous = None;
                let mut peak = [0f32; 2];
                let mut held = Some(true);
                let request = Request {
                    item: Item::Grenade,
                    released: true,
                    ..default()
                };
                for frame in 0..fps * 4 {
                    let f = h.advance_at(request, frame as f64 * (dt / sim::DT) as f64, dt, pose);
                    held = h.held(held, (frame < fps).then_some(false));
                    assert_eq!(held, (h.through < 0.34).then_some(true));
                    let mut d = f.drivers();
                    super::super::contact::grenade_grip(&mut d, h.draw, h.through);
                    if h.through >= 0.18 {
                        assert_eq!(actions::pull(h.charge, h.through), 1.);
                    }
                    if (0.34..=0.59).contains(&h.through) {
                        assert!(d.fingers[1].iter().all(|v| *v < 0.4), "{:?}", d.fingers[1]);
                    }
                    let b = solve(&d);
                    let current = [b, local(&b)];
                    if let Some(last) = previous.replace(current) {
                        for i in 0..2 {
                            for j in (FINGER1_1_R..=FINGER5_3_R).chain(FINGER1_1_L..=FINGER5_3_L) {
                                let delta =
                                    current[i][j].rotation.angle_between(last[i][j].rotation);
                                peak[i] = peak[i].max(delta.to_degrees() / dt);
                            }
                        }
                    }
                    if h.through == 1. {
                        break;
                    }
                }
                println!("{fps} Hz, charge {charge}, peak world / parent {peak:?}");
                assert_eq!(h.through, 1.);
                assert!(peak.into_iter().all(|speed| speed <= 400.));
            }
        }
    }

    #[test]
    fn remote_actions_start_mid_stroke_and_recover_after_a_quick_throw() {
        let mut p = Pose::of(1, &sim::Player::default());
        p.action = HandAction::Bolt(0.35);
        assert_eq!(Handling::new(&p).bolt, 0.35);
        p.action = HandAction::Smoke(0.65);
        let smoke = Handling::new(&p);
        assert_eq!(smoke.item, Item::Grenade);
        assert_eq!((smoke.draw, smoke.charge), (1., 0.65));
        p.action = HandAction::Throw(0.3);
        let mut interrupted = Handling::new(&p);
        assert_eq!(interrupted.through, 0.3);
        interrupted.stow_grenade();
        assert!(interrupted.at_rifle());
        assert_eq!(interrupted.through, 0.);
        assert_eq!(interrupted.held(Some(true), None), None);
        for fps in [30, 60, 120] {
            let mut h = Handling::default();
            let dt = 1. / fps as f32;
            let mut through = 0f32;
            for i in 0..5 * fps {
                p.action = if i < fps {
                    HandAction::Throw(i as f32 * dt)
                } else {
                    HandAction::None
                };
                h.advance_at(
                    Request::remote(&p),
                    i as f64 * (dt / sim::DT) as f64,
                    dt,
                    pose,
                );
                through = through.max(h.through);
                h.finish();
            }
            assert!(through > 0.9, "{fps} fps stopped at {through}");
            assert!(h.at_rifle());
        }
    }

    #[test]
    fn support_wrist_settles_after_an_interrupted_reload() {
        let mut map = sim::Range::default();
        map.block("floor", vec3(0., -0.1, 0.), vec3(40., 0.2, 40.), 0);
        let dt = 1. / 30.;
        let mut h = Handling::default();
        let mut history = collapse::History::default();
        // Cancel extraction for the glasses, switch back and take the
        // hit while the support hand is returning to the magazine.
        for i in 0..62 {
            let request = Request {
                item: if (19..44).contains(&i) {
                    Item::Glasses
                } else {
                    Item::Rifle
                },
                reload: if i < 19 {
                    sim::RELOAD_SECONDS - (i + 1) as f32 * dt
                } else {
                    0.
                },
                ..default()
            };
            let f = h.advance_at(request, i as f64 * (dt / sim::DT) as f64, dt, pose);
            history.sample(&f, 0., dt);
            h.finish();
        }
        let mut fall = collapse::Collapse::with_impact(
            Some(injury::Region::Chest),
            Some(Vec3::Z),
            Vec3::ZERO,
            0.,
            3,
        )
        .interrupt(&mut history, h, None);
        let mut d = pose(h).drivers();
        let mut peak = 0_f32;
        for frame in 0..90 {
            let previous = d.hands[0];
            fall.advance(&map, Transform::IDENTITY, dt);
            fall.release_hands(&mut d);
            if frame >= 18 {
                assert!(d.fingers[0][1..].iter().all(|&curl| curl < 0.15));
            }
            if frame > 0 {
                peak = peak.max(previous.angle_between(d.hands[0]).to_degrees() / dt);
            }
        }
        println!("Interrupted reload landing, world wrist {peak:.2} deg/s");
        assert!(peak <= 400.);
    }

    #[test]
    fn wrists_stay_in_range_as_the_optics_pass_the_rifle() {
        for height in [1.75, 1.25, 0.5] {
            for reload in [0., actions::TAKE] {
                for step in 1..=100 {
                    let f = pose_at_height(
                        Handling {
                            item: Item::Glasses,
                            draw: step as f32 / 100.,
                            reload,
                            ..default()
                        },
                        height,
                    );
                    let b = super::super::contact::solve_grip(&f.drivers());
                    for (i, (elbow, wrist)) in [(LOWERARM01_L, WRIST_L), (LOWERARM01_R, WRIST_R)]
                        .into_iter()
                        .enumerate()
                    {
                        let fore = (b[wrist].translation - b[elbow].translation).normalize();
                        let rotation = b[wrist].rotation;
                        let dev = fore
                            .dot(rotation * super::super::wrist_thumb(i))
                            .asin()
                            .abs()
                            .to_degrees();
                        let bend = fore
                            .angle_between(rotation * skeleton::forearm([-1., 1.][i]))
                            .to_degrees();
                        assert!(
                            dev <= 25. && bend <= 70.,
                            "{height} m reload {reload} draw {step}% hand {i}: {dev}°, {bend}°"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn free_wrist_stays_in_range_through_a_complete_interrupted_exchange() {
        use skeleton::{LOWERARM01_L, WRIST_L};
        let dt = 1. / 30.;
        // The same switch can land before or after release, depending
        // on how far the sights have to come down before extraction.
        for sights in [0., 0.39, 1.] {
            let mut h = Handling {
                sights,
                ..default()
            };
            let mut peak = 0_f32;
            for i in 0..180 {
                let item = if (19..79).contains(&i) {
                    Item::Glasses
                } else {
                    Item::Rifle
                };
                let request = Request {
                    item,
                    reload: if i < 19 {
                        sim::RELOAD_SECONDS - (i + 1) as f32 * dt
                    } else {
                        0.
                    },
                    ..default()
                };
                let f = h.advance_at(request, i as f64 * (dt / sim::DT) as f64, dt, pose);
                if i == 78 {
                    assert_eq!(h.draw, 1.);
                }
                if f.hold.is_some() {
                    let bones = super::super::contact::solve_grip(&f.drivers());
                    let hand = bones[WRIST_L];
                    let fore = (hand.translation - bones[LOWERARM01_L].translation).normalize();
                    let dev = fore
                        .dot(hand.rotation * super::super::wrist_thumb(0))
                        .asin()
                        .to_degrees();
                    peak = peak.max(dev.abs());
                }
                h.finish();
            }
            println!("Interrupted exchange from {sights} peak left deviation {peak:.3} degrees");
            assert!(peak <= 25. && h.at_rifle(), "{peak}, {h:?}");
        }
    }

    #[test]
    fn magazine_clock_recovers_the_start_and_waits_for_release() {
        let start = 1234.;
        let mut h = Handling::default();
        for elapsed in [0.20_f32, 0.24, 0.28] {
            let tick = start + (elapsed / sim::DT) as f64;
            let remaining = sim::RELOAD_SECONDS - elapsed;
            let target = h.magazine_phase(tick, remaining);
            assert!((target * sim::RELOAD_SECONDS - elapsed).abs() < 1e-5);
            assert!((h.clock.unwrap().start_tick - start).abs() < 1e-5);
        }
        let held = (1. - actions::DROP) * sim::RELOAD_SECONDS + 0.005;
        let tick = start + (actions::DROP * sim::RELOAD_SECONDS / sim::DT) as f64;
        assert!(h.magazine_phase(tick, held) < actions::DROP);
        assert!(h.magazine_phase(tick + 1., held - sim::DT) >= actions::DROP);
    }

    #[test]
    fn transfer_uses_one_tick_origin_even_when_reversed() {
        let start = 180_000.;
        let mut endpoints = Vec::new();
        for hz in [30, 60, 120] {
            let dt = 1. / hz as f32;
            let tick = |i: i32| start + i as f64 / (hz as f64 * sim::DT as f64);
            let mut stage = Handling::default();
            let glasses = Request {
                item: Item::Glasses,
                ..default()
            };
            for i in 1..=hz / 2 {
                let previous = stage.draw;
                let f = stage.advance_at(glasses, tick(i), dt, pose);
                let clock = stage.clock.unwrap();
                assert_eq!(clock.action, Action::Draw);
                assert!((clock.start_tick - start).abs() < 1e-5);
                assert!(stage.draw > previous && stage.draw <= clock.phase(tick(i)) + 1e-5);
                let pair = f.arms * f.hold.unwrap().pair;
                if i == hz / 2 {
                    endpoints.push(pair.translation);
                }
            }
            let at = stage.draw;
            for i in hz / 2 + 1..=2 * hz {
                let previous = stage.draw;
                let f = stage.advance_at(Request::default(), tick(i), dt, pose);
                if stage.at_rifle() {
                    assert!(f.hold.is_none());
                    break;
                }
                let clock = stage.clock.unwrap();
                assert_eq!(clock.action, Action::Stow);
                assert_eq!(clock.from, at);
                assert!(stage.draw < previous);
            }
            assert!(stage.at_rifle());
        }
        for point in &endpoints[1..] {
            let delta = endpoints[0].distance(*point);
            println!("Transfer at 0.5 s differs by {delta:.5} m");
            assert!(delta < 0.005);
        }
    }

    #[test]
    fn cancelled_actions_keep_their_reach_and_bend_continuous() {
        let glasses = Request {
            item: Item::Glasses,
            ..default()
        };
        let raised = Request { aim: 1., ..glasses };
        let rifle = Request::default();
        for t in [0.09, 0.28, 0.42, 0.54, 0.83] {
            let optics = Handling {
                item: Item::Glasses,
                draw: 1.,
                ..default()
            };
            for (name, mut stage, request) in [
                (
                    "reload",
                    Handling {
                        reload: t,
                        ..default()
                    },
                    glasses,
                ),
                (
                    "bolt",
                    Handling {
                        bolt: t,
                        ..default()
                    },
                    glasses,
                ),
                (
                    "aim",
                    Handling {
                        sights: t,
                        ..default()
                    },
                    glasses,
                ),
                ("raise", Handling { lift: t, ..optics }, rifle),
                (
                    "lower",
                    Handling {
                        lift: 1. - t,
                        ..optics
                    },
                    raised,
                ),
                (
                    "throw",
                    Handling {
                        item: Item::Grenade,
                        draw: 1.,
                        charge: t,
                        ..default()
                    },
                    rifle,
                ),
                (
                    "recovery",
                    Handling {
                        item: Item::Grenade,
                        draw: 1.,
                        charge: 1.,
                        through: t,
                        ..default()
                    },
                    rifle,
                ),
                ("switch", Handling { draw: t, ..optics }, rifle),
            ] {
                let mut last = pose(stage).drivers();
                let mut prev = solve(&last);
                let mut peak = 0f32;
                let mut step = 0f32;
                for frame in 0..210 {
                    let dt = 1. / 30.;
                    let f = stage.advance_at(
                        if frame < 90 { request } else { rifle },
                        frame as f64 * (dt / sim::DT) as f64,
                        dt,
                        pose,
                    );
                    stage.finish();
                    collapse::tests::check_action(&f);
                    let d = f.drivers();
                    let b = solve(&d);
                    for (i, [u, e, w]) in [
                        [UPPERARM01_L, LOWERARM01_L, WRIST_L],
                        [UPPERARM01_R, LOWERARM01_R, WRIST_R],
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        step = step
                            .max(d.held[i].distance(last.held[i]))
                            .max(b[w].translation.distance(prev[w].translation));
                        let bend = |bones: &[Transform]| {
                            (bones[e].translation - bones[u].translation)
                                .angle_between(bones[w].translation - bones[e].translation)
                        };
                        let flex = bend(&b);
                        assert!(flex.to_degrees() <= 145.);
                        peak = peak.max((flex - bend(&prev)).abs().to_degrees() / dt);
                        for j in [u, e, w] {
                            peak = peak.max(
                                b[j].rotation.angle_between(prev[j].rotation).to_degrees() / dt,
                            );
                        }
                    }
                    assert!(
                        step <= 0.03 && peak <= 400.,
                        "{name} {t} frame {frame}: {step} m, {peak} deg/s"
                    );
                    last = d;
                    prev = b;
                    if frame == 89 {
                        assert_eq!(
                            stage.draw,
                            f32::from(request.item == Item::Glasses),
                            "{name} {stage:?}"
                        );
                        assert_eq!(stage.lift, request.aim);
                    }
                    if frame >= 90 && stage.at_rifle() {
                        break;
                    }
                }
                assert!(stage.at_rifle(), "{name} {stage:?}");
                println!("{name} cut {t:.2}: {:.2} mm, {peak:.1} deg/s", step * 1000.);
            }
        }
    }

    #[test]
    fn cleared_empty_keeps_falling_when_reload_freezes_and_the_rifle_moves() {
        let map = sim::Range::default();
        let mut magazine = Magazine::default();
        let dt = 1. / 30.;
        // Last two samples of extraction before an interruption. At 120 mm
        // of pull the empty is clear even though the hand is still cupped.
        let mut h = Handling {
            reload: 0.313,
            ..default()
        };
        let root = Transform::IDENTITY;
        let before = pose(h);
        assert!(magazine.props(root, &before, h, dt, &map).spent.is_none());
        h.reload = 0.3366;
        let f = pose(h);
        let release = magazine.props(root, &f, h, dt, &map);
        assert!(release.pouched);
        let mut last = f.arms * release.spent.unwrap();
        let grip = before.arms * actions::magazine(&before);
        assert!(last.translation.distance(grip.translation) < 0.04);
        let mut depth = 0.;
        for frame in 1..=6 {
            let root = Transform::from_xyz(0.1 * frame as f32, 0.3, 0.)
                .with_rotation(Quat::from_rotation_y(0.25 * frame as f32));
            let collapsed = pose(Handling::default());
            let props = magazine.props(root, &collapsed, h, dt, &map);
            assert!(props.pouched);
            let world = root * (collapsed.arms * props.spent.unwrap());
            let step = last.translation.y - world.translation.y;
            assert!(step > depth && step < 0.11, "{frame}: {step}");
            depth = step;
            last = world;
        }
    }

    #[test]
    fn magazine_bounces_then_lies_on_a_broad_face_in_both_stances() {
        let gait = fc_sim::character_profile::standard().gait;
        let lag = AimSpring::default();
        let mut map = sim::Range::default();
        map.block("bank", Vec3::ZERO, vec3(8., 0.2, 8.), 0);
        map.solids_mut()[0].pose.rotation = Quat::from_rotation_z(0.10);
        let normal = map.solids_mut()[0].pose.rotation * Vec3::Y;
        for height in [1.75, 0.5] {
            for hz in [30, 60, 120] {
                let dt = 1. / hz as f32;
                let root = Transform::from_xyz(0., 0.101, 0.);
                let mut h = Handling::default();
                let mut mag = Magazine::default();
                let p = Pose::of(
                    1,
                    &sim::Player {
                        height,
                        ..default()
                    },
                );
                let mut rebound = 0_f32;
                let mut end = None;
                for i in 0..3 * hz {
                    let t = i as f32 * dt;
                    let request = Request {
                        reload: (sim::RELOAD_SECONDS - t).max(0.),
                        ..default()
                    };
                    let f = h.advance_at(request, i as f64 * (dt / sim::DT) as f64, dt, |stage| {
                        stage.pose(&p, gait, &lag, 0., None)
                    });
                    h.finish();
                    let props = mag.props(root, &f, h, dt, &map);
                    let Some(spent) = props.spent else { continue };
                    let pose = root * (f.arms * spent);
                    let drop = mag.released.as_ref().unwrap();
                    let clearance = normal.dot(pose.transform_point(Drop::CENTRE))
                        - 0.1
                        - drop.extent(pose.rotation);
                    assert!(clearance >= -0.0001, "{height} {hz} {t}: {clearance}");
                    if drop.elapsed > drop.landing {
                        rebound = rebound.max(clearance);
                    }
                    if t > 2. {
                        assert!(normal.dot(pose.rotation * Vec3::X).abs() > 0.99999);
                        assert!(clearance.abs() < 0.0001);
                        let last = end.get_or_insert(pose);
                        assert!(last.translation.distance(pose.translation) < 0.0001);
                        assert!(last.rotation.angle_between(pose.rotation) < 0.002);
                    }
                }
                assert!(
                    end.is_some() && (0.0001..0.045).contains(&rebound),
                    "{height} m {hz} Hz: {rebound}"
                );
            }
        }
    }

    #[test]
    fn dropped_magazine_keeps_world_trajectory_through_a_moving_switch() {
        let map = sim::Range::default();
        let mut a = Magazine::default();
        let mut b = Magazine::default();
        let mut stage = Handling {
            reload: actions::DROP,
            ..default()
        };
        let mut start = None;
        for i in 0..35 {
            let t = i as f32 / 30.;
            let f = pose(stage);
            let root =
                Transform::from_xyz(2. * t, 0., 0.).with_rotation(Quat::from_rotation_y(3. * t));
            let fixed = a
                .update(Transform::IDENTITY, &f, stage.reload, 1. / 30., &map)
                .unwrap();
            let moved = b.update(root, &f, stage.reload, 1. / 30., &map).unwrap();
            let world = f.arms * fixed;
            let other = root * (f.arms * moved);
            assert!(world.translation.distance(other.translation) < 0.0001);
            assert!(world.rotation.angle_between(other.rotation) < 0.002);
            let y = *start.get_or_insert(world.translation.y);
            if i == 0 {
                assert!(
                    world
                        .translation
                        .distance((f.arms * actions::pulled(&f, actions::DROP)).translation)
                        < 0.0001
                );
            } else if i == 6 {
                assert!(world.translation.y < y - 0.25);
            } else if i == 34 {
                assert!((0. ..0.08).contains(&world.translation.y));
            }
            stage.advance_at(
                Request {
                    item: Item::Glasses,
                    ..default()
                },
                (t / sim::DT) as f64,
                1. / 30.,
                pose,
            );
        }
    }
}
