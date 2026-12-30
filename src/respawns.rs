//! How often players come back during a round or match, as an admin sets it
//! with F5 or `/respawns`. Everyone starts afresh when the next one goes live.
use super::{GameMode, Team};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Respawns a new limit starts with.
pub const DEFAULT: u8 = 4;
/// Most respawns a limit allows.
pub const MAX: u8 = 99;
pub const USAGE: &str =
    "Usage: /respawns unlimited | none | individual [1-99] | team [1-99] (4 if left out)";

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Respawns {
    /// As the mode has it: no limit, except that Elimination and Search &
    /// Destroy give one life a round.
    #[default]
    Unlimited,
    /// One life.
    None,
    /// So many for each player.
    Individual(u8),
    /// So many for each team to share.
    Team(u8),
}

impl Respawns {
    pub const ALL: [Self; 4] = [
        Self::Unlimited,
        Self::None,
        Self::Individual(DEFAULT),
        Self::Team(DEFAULT),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Unlimited => "Unlimited",
            Self::None => "None",
            Self::Individual(_) => "Individual",
            Self::Team(_) => "Team",
        }
    }

    /// The number an admin may change.
    pub fn count(self) -> Option<u8> {
        match self {
            Self::Individual(n) | Self::Team(n) => Some(n),
            Self::Unlimited | Self::None => None,
        }
    }

    pub fn with_count(self, n: u8) -> Self {
        let n = n.clamp(1, MAX);
        match self {
            Self::Individual(_) => Self::Individual(n),
            Self::Team(_) => Self::Team(n),
            other => other,
        }
    }

    pub fn same_kind(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    /// Whether `mode` can be played this way: deathmatch has no teams, and a
    /// round of Elimination or Search & Destroy ends when a side is down.
    pub fn fits(self, mode: GameMode) -> bool {
        self.in_mode(mode).same_kind(self)
    }

    /// The rule as `mode` plays it, for one set before the mode changed.
    pub fn in_mode(self, mode: GameMode) -> Self {
        match (self, mode) {
            (Self::Unlimited, GameMode::Elimination | GameMode::SearchAndDestroy) => Self::None,
            (Self::Team(n), GameMode::Deathmatch) => Self::Individual(n),
            (rule, _) => rule,
        }
    }

    /// What the server command after `/respawns` asks for.
    pub fn parse<'a>(mut words: impl Iterator<Item = &'a str>) -> Option<Self> {
        let kind = words.next()?.to_ascii_lowercase();
        let count = words.next();
        if words.next().is_some() {
            return None;
        }
        let limit = || match count {
            None => Some(DEFAULT),
            Some(word) => word.parse().ok().filter(|n| (1..=MAX).contains(n)),
        };
        match kind.as_str() {
            "unlimited" if count.is_none() => Some(Self::Unlimited),
            "none" if count.is_none() => Some(Self::None),
            "individual" => limit().map(Self::Individual),
            "team" => limit().map(Self::Team),
            _ => None,
        }
    }

    /// The command that asks for this rule.
    pub fn command(self) -> String {
        let kind = self.label().to_ascii_lowercase();
        self.count().map_or_else(
            || format!("/respawns {kind}"),
            |n| format!("/respawns {kind} {n}"),
        )
    }

    /// The rule in words, after "set respawns to".
    pub fn describe(self) -> String {
        match self {
            Self::Unlimited => "unlimited".into(),
            Self::None => "none, so everyone has one life".into(),
            Self::Individual(n) => format!("{n} for each player"),
            Self::Team(n) => format!("{n} for each team to share"),
        }
    }
}

/// Respawns used since the round or match went live.
#[derive(Default)]
pub(super) struct Used {
    players: HashMap<u64, u32>,
    teams: [u32; 2],
}

impl Used {
    /// How many times player `id` may still come back, `None` for no limit.
    pub fn left(&self, rule: Respawns, id: u64, team: Option<Team>) -> Option<u8> {
        let own = self.players.get(&id).copied().unwrap_or(0);
        let left = |n: u8, used: u32| Some(u32::from(n).saturating_sub(used) as u8);
        match (rule, team) {
            (Respawns::Unlimited, _) => None,
            (Respawns::None, _) => Some(0),
            (Respawns::Team(n), Some(team)) => left(n, self.teams[team.index()]),
            (Respawns::Individual(n) | Respawns::Team(n), _) => left(n, own),
        }
    }

    pub fn spend(&mut self, id: u64, team: Option<Team>) {
        *self.players.entry(id).or_default() += 1;
        if let Some(team) = team {
            self.teams[team.index()] += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_round_trip_and_bad_ones_are_refused() {
        let parse = |text: &str| Respawns::parse(text.split_whitespace().skip(1));
        for rule in Respawns::ALL
            .into_iter()
            .chain([Respawns::Individual(1), Respawns::Team(MAX)])
        {
            assert_eq!(parse(&rule.command()), Some(rule));
        }
        assert_eq!(parse("/respawns team"), Some(Respawns::Team(4)));
        for bad in ["", "none 3", "individual 0", "team 100", "team 4 5", "some"] {
            assert_eq!(parse(&format!("/respawns {bad}")), None, "{bad}");
        }
    }

    #[test]
    fn a_rule_follows_what_the_mode_can_play() {
        use GameMode::*;
        for mode in [Elimination, SearchAndDestroy] {
            assert_eq!(Respawns::Unlimited.in_mode(mode), Respawns::None);
            assert!(!Respawns::Unlimited.fits(mode));
            assert!(Respawns::Team(2).fits(mode));
        }
        assert_eq!(
            Respawns::Team(7).in_mode(Deathmatch),
            Respawns::Individual(7)
        );
        for mode in [Deathmatch, Team, Capture] {
            assert_eq!(Respawns::Unlimited.in_mode(mode), Respawns::Unlimited);
        }
    }

    #[test]
    fn players_and_teams_run_out_separately() {
        let mut used = Used::default();
        let (gold, blue) = (Some(Team::Gold), Some(Team::Blue));
        used.spend(1, gold);
        used.spend(1, gold);
        used.spend(2, gold);
        let each = Respawns::Individual(2);
        assert_eq!(used.left(each, 1, gold), Some(0));
        assert_eq!(used.left(each, 2, gold), Some(1));
        let shared = Respawns::Team(4);
        assert_eq!(used.left(shared, 1, gold), Some(1));
        assert_eq!(used.left(shared, 9, gold), Some(1), "one pool a team");
        assert_eq!(used.left(shared, 3, blue), Some(4));
        assert_eq!(used.left(Respawns::Team(1), 1, gold), Some(0));
        assert_eq!(used.left(Respawns::None, 3, blue), Some(0));
        assert_eq!(used.left(Respawns::Unlimited, 1, gold), None);
    }
}
