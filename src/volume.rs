//! Master volume from the Audio settings (#89). New sounds start at the level
//! through Bevy's `GlobalVolume`; sounds that are already playing are rescaled
//! when it changes, or muted at 0%. Directional voices pan inside their own
//! decoder, so scaling a sink never changes which side a sound comes from.

use super::settings::Settings;
use bevy::audio::{AudioSink, AudioSinkPlayback, GlobalVolume, Volume};
use bevy::prelude::*;

#[derive(Resource)]
pub(super) struct MasterVolume {
    level: f32,
    audible: f32,
}

impl Default for MasterVolume {
    fn default() -> Self {
        Self {
            level: 1.,
            audible: 1.,
        }
    }
}

#[derive(Debug, PartialEq)]
enum Change {
    Mute,
    Scale(f32),
}

impl MasterVolume {
    /// Starts at the saved `level` (#598), so the first sounds play at it.
    /// At 0% the last audible level is full volume, for when it rises again.
    pub fn at(level: f32) -> Self {
        let level = level.clamp(0., 1.);
        Self {
            level,
            audible: if level == 0. { 1. } else { level },
        }
    }

    pub fn level(&self) -> f32 {
        self.level
    }

    /// The last level above zero. Systems that set a sink's volume every frame
    /// multiply by this; at 0% the sinks are muted and keep that volume for
    /// when the sound comes back.
    pub fn audible(&self) -> f32 {
        self.audible
    }

    fn set(&mut self, level: f32) -> Option<Change> {
        let level = level.clamp(0., 1.);
        if level == self.level {
            return None;
        }
        self.level = level;
        if level == 0. {
            return Some(Change::Mute);
        }
        let scale = level / self.audible;
        self.audible = level;
        Some(Change::Scale(scale))
    }
}

fn apply(
    settings: Res<Settings>,
    mut master: ResMut<MasterVolume>,
    mut global: ResMut<GlobalVolume>,
    mut sinks: Query<Mut<AudioSink>>,
) {
    let change = master.set(settings.volume());
    if change.is_some() {
        global.volume = Volume::Linear(master.level);
    }
    for mut sink in &mut sinks {
        match change {
            Some(Change::Mute) => sink.mute(),
            Some(Change::Scale(scale)) => {
                let volume = sink.volume().to_linear() * scale;
                sink.set_volume(Volume::Linear(volume));
                sink.unmute();
            }
            // Sounds that start while muted stay muted until the level rises.
            None if master.level == 0. && sink.is_added() && !sink.is_muted() => sink.mute(),
            None => {}
        }
    }
}

pub(super) fn install(app: &mut App) {
    // `Last` sees sinks that Bevy created this frame and runs after the
    // systems that set ambience and crawl volumes.
    app.init_resource::<MasterVolume>().add_systems(Last, apply);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_rescale_playing_sounds_and_mute_keeps_the_last_audible_level() {
        let mut master = MasterVolume::default();
        assert_eq!(master.set(1.), None);
        assert_eq!(master.set(0.5), Some(Change::Scale(0.5)));
        assert_eq!(master.audible(), 0.5);
        assert_eq!(master.set(0.), Some(Change::Mute));
        assert_eq!(master.audible(), 0.5);
        assert_eq!(master.set(-1.), None);
        assert_eq!(master.set(1.), Some(Change::Scale(2.)));
        assert_eq!(master.set(7.), None);
        assert_eq!(master.audible(), 1.);
    }

    #[test]
    fn the_mixer_starts_at_the_saved_level() {
        for (saved, level, audible) in
            [(0., 0., 1.), (0.35, 0.35, 0.35), (1., 1., 1.), (3., 1., 1.)]
        {
            let mut master = MasterVolume::at(saved);
            assert_eq!(
                (master.level(), master.audible()),
                (level, audible),
                "{saved}"
            );
            assert_eq!(master.set(saved), None, "the first frame changes nothing");
        }
        let mut muted = MasterVolume::at(0.);
        assert_eq!(muted.set(0.5), Some(Change::Scale(0.5)));
    }
}
