//! The frame rate cap the player picks in Settings → Graphics (#615). The window
//! presents without vsync, so an uncapped game draws as fast as it can.
//! With a cap set, the end of every frame waits until that frame's slot is
//! over. The wait sleeps through most of the slot and spins the last
//! stretch, because a sleep can overshoot by a millisecond or more.
//!
//! The wait is not work. Dynamic resolution (#168) subtracts it from the
//! frame time it measures, so a cap below its target does not look like
//! load and does not shrink the world.
use bevy::prelude::*;
use std::time::{Duration, Instant};

/// The caps the settings offer; `None` is Unlimited.
pub const CAPS: [Option<u16>; 8] = [
    None,
    Some(30),
    Some(60),
    Some(100),
    Some(120),
    Some(144),
    Some(165),
    Some(240),
];
/// The last stretch of a wait that spins instead of sleeping.
const SPIN: Duration = Duration::from_micros(1500);

/// Kept within what the settings offer; anything else is Unlimited.
pub fn validated(cap: Option<u16>) -> Option<u16> {
    cap.filter(|fps| CAPS.contains(&Some(*fps)))
}

pub fn label(cap: Option<u16>) -> String {
    cap.map_or("Unlimited".into(), |fps| fps.to_string())
}

/// `unlimited` or the frame rate, as `settings.cfg` writes it.
pub fn token(cap: Option<u16>) -> String {
    cap.map_or("unlimited".into(), |fps| fps.to_string())
}

/// Reads a `settings.cfg` value; `None` when it is not a cap on offer.
pub fn parse(token: &str) -> Option<Option<u16>> {
    if ["unlimited", "off", "0"]
        .iter()
        .any(|t| token.eq_ignore_ascii_case(t))
    {
        return Some(None);
    }
    let fps = token.parse().ok()?;
    CAPS.contains(&Some(fps)).then_some(Some(fps))
}

/// The limiter's schedule and how long the last frame waited.
#[derive(Resource, Default, Debug)]
pub struct FrameCap {
    /// When the last capped frame was allowed to end.
    deadline: Option<Instant>,
    /// How long the last frame waited for its slot.
    pub waited: Duration,
}

impl FrameCap {
    /// When the frame that ends at `now` may end, or `None` uncapped.
    /// Each slot follows the last one, so the rate holds on average. A
    /// frame that runs more than a slot late starts a new schedule: the
    /// frames after it do not rush to catch up.
    pub fn deadline(&mut self, cap: Option<u16>, now: Instant) -> Option<Instant> {
        let Some(fps) = cap.filter(|fps| *fps > 0) else {
            self.deadline = None;
            return None;
        };
        let slot = Duration::from_secs_f64(1. / f64::from(fps));
        let next = self
            .deadline
            .map(|last| last + slot)
            .filter(|next| *next + slot >= now)
            .unwrap_or(now);
        self.deadline = Some(next);
        Some(next)
    }
}

fn wait_until(deadline: Instant) {
    loop {
        let now = Instant::now();
        let Some(left) = deadline
            .checked_duration_since(now)
            .filter(|d| !d.is_zero())
        else {
            return;
        };
        if left > SPIN {
            std::thread::sleep(left - SPIN);
        } else {
            std::hint::spin_loop();
        }
    }
}

/// Ends the frame no sooner than the applied cap allows.
pub(super) fn limit(settings: Res<super::settings::Settings>, mut cap: ResMut<FrameCap>) {
    let start = Instant::now();
    cap.waited = Duration::ZERO;
    if let Some(deadline) = cap.deadline(settings.max_fps(), start) {
        wait_until(deadline);
        cap.waited = start.elapsed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_follow_each_other_and_a_long_frame_starts_over() {
        let mut cap = FrameCap::default();
        let t0 = Instant::now();
        let slot = Duration::from_secs_f64(1. / 60.);
        assert_eq!(cap.deadline(Some(60), t0), Some(t0));
        assert_eq!(cap.deadline(Some(60), t0), Some(t0 + slot));
        // A little late: the next slot still follows, to keep the rate.
        let late = t0 + slot * 2 + Duration::from_millis(3);
        assert_eq!(cap.deadline(Some(60), late), Some(t0 + slot * 2));
        // A hitch of several slots does not leave frames rushing after it.
        let hitch = t0 + Duration::from_millis(500);
        assert_eq!(cap.deadline(Some(60), hitch), Some(hitch));
        assert_eq!(cap.deadline(None, hitch), None);
        assert_eq!(
            cap.deadline(Some(30), hitch),
            Some(hitch),
            "a new cap starts its own schedule"
        );
    }

    #[test]
    fn the_cap_paces_frames_and_records_the_wait() {
        let mut app = App::new();
        let mut settings = super::super::settings::Settings::fresh();
        settings.set_max_fps(Some(60));
        app.insert_resource(settings)
            .init_resource::<FrameCap>()
            .add_systems(Last, limit);
        app.update();
        let start = Instant::now();
        for _ in 0..12 {
            app.update();
        }
        let took = start.elapsed();
        assert!(
            took >= Duration::from_secs_f64(11.5 / 60.),
            "12 frames at 60 FPS took {took:?}"
        );
        assert!(took < Duration::from_secs(2), "{took:?}");
        assert!(
            app.world().resource::<FrameCap>().waited > Duration::from_millis(5),
            "an idle frame waits most of its slot"
        );

        app.world_mut()
            .resource_mut::<super::super::settings::Settings>()
            .set_max_fps(None);
        app.update();
        assert_eq!(app.world().resource::<FrameCap>().waited, Duration::ZERO);
    }

    #[test]
    fn settings_cfg_values_parse_to_caps_on_offer() {
        assert_eq!(parse("Unlimited"), Some(None));
        assert_eq!(parse("off"), Some(None));
        assert_eq!(parse("144"), Some(Some(144)));
        assert_eq!(parse("100"), Some(Some(100)));
        assert_eq!(parse("fast"), None);
        for cap in CAPS {
            assert_eq!(parse(&token(cap)), Some(cap));
        }
        assert_eq!(validated(Some(75)), None);
        assert_eq!(validated(Some(165)), Some(165));
        assert_eq!(label(None), "Unlimited");
        assert_eq!(label(Some(240)), "240");
    }
}
