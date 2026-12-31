//! Plain-text lines for the system console (#287). The client prints every
//! kill, chat message, server notice and match change it receives to
//! stdout, and a dedicated server (`--server`) prints what it sends, so a
//! match can be followed, kept or searched after the HUD is gone.
//!
//! Each event is one line: a UTC time, a fixed tag, then the text, as in
//! `[21:04:07Z] KILL   Ana (GOLD) [M16A4, HEADSHOT] Bo (BLUE)`. There are no
//! colour codes, and control characters in player text become spaces, so a
//! chat message cannot forge another line.
use super::{Cause, Fighter, Kill, Match, Phase, Site};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Whether this process is a dedicated server that logs what it sends.
static SERVER: AtomicBool = AtomicBool::new(false);

/// Make this process log server-side events: chat, kills and match changes.
pub fn enable_server() {
    SERVER.store(true, Ordering::Relaxed);
}

pub(super) fn server() -> bool {
    SERVER.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Kill,
    Chat,
    Server,
    Match,
}

impl Tag {
    fn text(self) -> &'static str {
        match self {
            Tag::Kill => "KILL",
            Tag::Chat => "CHAT",
            Tag::Server => "SERVER",
            Tag::Match => "MATCH",
        }
    }
}

/// `HH:MM:SSZ` in UTC.
fn stamp(now: SystemTime) -> String {
    let secs = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) % 86_400;
    format!("{:02}:{:02}:{:02}Z", secs / 3600, secs / 60 % 60, secs % 60)
}

/// One console line. Player text is flattened to a single line.
pub fn line(now: SystemTime, tag: Tag, text: &str) -> String {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    format!("[{}] {:<6} {}", stamp(now), tag.text(), text.trim_end())
}

/// Print one event to stdout now.
pub fn emit(tag: Tag, text: &str) {
    let line = line(SystemTime::now(), tag, text);
    #[cfg(test)]
    EMITTED.with(|lines| lines.borrow_mut().push(line.clone()));
    println!("{line}");
}

#[cfg(test)]
thread_local! {
    /// Lines this thread printed, for tests.
    pub static EMITTED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn fighter(f: &Fighter) -> String {
    match f.team {
        Some(team) => format!("{} ({})", f.name, team.name()),
        None => f.name.clone(),
    }
}

/// A kill feed row: killer, cause in brackets, victim. A death without a
/// killer, or by the victim's own hand, names only the victim.
pub fn kill(kill: &Kill) -> String {
    let cause = match &kill.cause {
        Cause::Rifle {
            weapon,
            headshot,
            wallbang,
        } => {
            let mut parts = vec![weapon.as_str()];
            if *headshot {
                parts.push("HEADSHOT");
            }
            if *wallbang {
                parts.push("WALLBANG");
            }
            parts.join(", ")
        }
        Cause::Grenade => "40MM".into(),
        Cause::Rocket => "ROCKET".into(),
        Cause::Fall => "FALL".into(),
        Cause::TeamSwitch => "SWITCHED TEAM".into(),
        Cause::Suicide => "SUICIDE".into(),
    };
    let victim = fighter(&kill.victim);
    match &kill.killer {
        Some(killer) if killer.id != kill.victim.id => {
            format!("{} [{cause}] {victim}", fighter(killer))
        }
        _ => format!("[{cause}] {victim}"),
    }
}

/// A chat line as the sender wrote it.
pub fn chat(sender: &str, text: &str) -> String {
    format!("{sender}: {text}")
}

/// The part of a match state worth a line: the seconds left change every
/// second and are left out.
pub type Headline = (Phase, super::GameMode, [i32; 2], Site);

pub fn headline(state: &Match) -> Headline {
    (state.phase, state.mode, state.score, state.site)
}

/// The line for a match state, or `None` when only the clock moved since
/// `last`.
pub fn match_change(last: Option<Headline>, state: &Match) -> Option<String> {
    if last == Some(headline(state)) {
        return None;
    }
    let mode = state.mode.label();
    let [gold, blue] = state.score;
    let score = format!("GOLD {gold} : {blue} BLUE");
    let event = match state.site {
        Site::Open => None,
        Site::Planted => Some("bomb planted".to_string()),
        Site::Defused => Some("bomb defused".to_string()),
        Site::Destroyed => Some("bomb destroyed".to_string()),
        Site::Captured(team) => Some(format!("{} captured the zone", team.name())),
    };
    Some(match (state.phase, event) {
        (Phase::Warmup, _) => format!("{mode}: warmup"),
        // A round that ended at the objective: say how before the next one.
        (Phase::Countdown, Some(event)) => {
            format!(
                "{mode}: {event}, {score}; next round in {} s",
                state.seconds
            )
        }
        (Phase::Countdown, None) => format!("{mode}: starts in {} s", state.seconds),
        (Phase::Live, Some(event)) => format!("{mode}: {event}, {score}"),
        (Phase::Live, None) => format!("{mode}: live, {score}"),
        (Phase::Over(Some(team)), _) => format!("{mode}: over, {} wins, {score}", team.name()),
        (Phase::Over(None), _) => format!("{mode}: over, a draw, {score}"),
    })
}

#[cfg(test)]
mod tests {
    use super::super::{GameMode, Team};
    use super::*;
    use std::time::Duration;

    fn soldier(id: u64, name: &str, team: Option<Team>) -> Fighter {
        Fighter {
            id,
            name: name.into(),
            team,
        }
    }

    #[test]
    fn a_line_has_a_utc_time_a_fixed_tag_and_no_line_breaks() {
        let at = UNIX_EPOCH + Duration::from_secs(3 * 86_400 + 21 * 3600 + 4 * 60 + 7);
        assert_eq!(
            line(at, Tag::Chat, "Ana: hi\nthere\x1b[31m"),
            "[21:04:07Z] CHAT   Ana: hi there [31m"
        );
        assert_eq!(line(at, Tag::Server, "x"), "[21:04:07Z] SERVER x");
    }

    #[test]
    fn kills_name_killer_cause_and_victim() {
        let ana = soldier(1, "Ana", Some(Team::Gold));
        let bo = soldier(2, "Bo", Some(Team::Blue));
        let shot = Kill {
            killer: Some(ana.clone()),
            cause: Cause::Rifle {
                weapon: "M16A4".into(),
                headshot: true,
                wallbang: true,
            },
            victim: bo.clone(),
        };
        assert_eq!(
            kill(&shot),
            "Ana (GOLD) [M16A4, HEADSHOT, WALLBANG] Bo (BLUE)"
        );
        let own_grenade = Kill {
            killer: Some(bo.clone()),
            cause: Cause::Grenade,
            victim: bo.clone(),
        };
        assert_eq!(kill(&own_grenade), "[40MM] Bo (BLUE)");
        let fall = Kill {
            killer: None,
            cause: Cause::Fall,
            victim: soldier(3, "Cy", None),
        };
        assert_eq!(kill(&fall), "[FALL] Cy");
    }

    #[test]
    fn match_lines_follow_phase_and_score_but_not_the_clock() {
        let mut state = Match {
            phase: Phase::Live,
            seconds: 600,
            score: [3, 1],
            limit: 30,
            mode: GameMode::Team,
            ..Default::default()
        };
        let first = match_change(None, &state);
        assert_eq!(
            first.as_deref(),
            Some("Team Deathmatch: live, GOLD 3 : 1 BLUE")
        );
        let last = Some(headline(&state));
        state.seconds = 599;
        assert_eq!(match_change(last, &state), None);
        state.score = [4, 1];
        assert!(match_change(last, &state).is_some());
        state.phase = Phase::Over(Some(Team::Gold));
        assert_eq!(
            match_change(last, &state).as_deref(),
            Some("Team Deathmatch: over, GOLD wins, GOLD 4 : 1 BLUE")
        );
        state.phase = Phase::Countdown;
        state.seconds = 15;
        assert_eq!(
            match_change(None, &state).as_deref(),
            Some("Team Deathmatch: starts in 15 s")
        );
    }

    #[test]
    fn objective_events_get_a_match_line_of_their_own() {
        let mut state = Match {
            phase: Phase::Live,
            score: [1, 0],
            mode: GameMode::SearchAndDestroy,
            ..Default::default()
        };
        let live = Some(headline(&state));
        state.site = Site::Planted;
        let planted = match_change(live, &state).unwrap();
        assert!(
            planted.ends_with(": bomb planted, GOLD 1 : 0 BLUE"),
            "{planted}"
        );
        // The round ends on the defuse's tick, so the line comes with the
        // countdown to the next round.
        state.site = Site::Defused;
        state.phase = Phase::Countdown;
        state.score = [1, 1];
        state.seconds = 5;
        let defused = match_change(Some(headline(&state)), &state);
        assert_eq!(defused, None, "nothing new");
        let defused = match_change(live, &state).unwrap();
        assert!(
            defused.ends_with(": bomb defused, GOLD 1 : 1 BLUE; next round in 5 s"),
            "{defused}"
        );
        state.mode = GameMode::Capture;
        state.site = Site::Captured(Team::Blue);
        let captured = match_change(live, &state).unwrap();
        assert!(
            captured.contains(": BLUE captured the zone, GOLD 1 : 1 BLUE"),
            "{captured}"
        );
    }
}
