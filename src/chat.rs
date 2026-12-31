//! Public range chat. Sender IDs come from the TCP connection on the server.
use std::time::{Duration, Instant};

pub const LIMIT: usize = 120;

pub fn printable(c: char) -> bool {
    !c.is_control()
        && !matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}')
}

pub fn valid(text: &str) -> bool {
    !text.trim().is_empty() && text.chars().count() <= LIMIT && text.chars().all(printable)
}

#[derive(Default)]
pub struct Throttle(Option<Instant>);

impl Throttle {
    pub fn accept(&mut self, text: &str, now: Instant) -> bool {
        if !valid(text)
            || self
                .0
                .is_some_and(|last| now.duration_since(last) < Duration::from_secs(1))
        {
            return false;
        }
        self.0 = Some(now);
        true
    }
}

/// Lines kept for scrolling back.
#[cfg(feature = "client")]
const HISTORY: usize = 50;
/// Recent lines shown over the game while chat is closed.
#[cfg(feature = "client")]
const RECENT: usize = 5;
/// Lines shown at once while chat is open.
#[cfg(feature = "client")]
pub const PAGE: usize = 10;

/// A player's message, or a server notice when `sender` is empty.
#[cfg(feature = "client")]
pub struct Line {
    pub sender: Option<String>,
    pub text: String,
}

#[cfg(feature = "client")]
#[derive(Default)]
pub struct Log {
    lines: std::collections::VecDeque<(Instant, Line)>,
    /// How many lines the open view sits above the newest one.
    scroll: usize,
    /// The time in the demo being played, which lines fade by.
    pub clock: Option<Instant>,
}

#[cfg(feature = "client")]
impl Log {
    fn now(&self) -> Instant {
        self.clock.unwrap_or_else(Instant::now)
    }
    pub fn push(&mut self, sender: String, text: String) {
        self.add(Some(sender), text);
    }
    pub fn notice(&mut self, line: String) {
        self.add(None, line);
    }
    fn add(&mut self, sender: Option<String>, text: String) {
        if self.lines.len() == HISTORY {
            self.lines.pop_front();
        }
        self.lines.push_back((self.now(), Line { sender, text }));
        // Keep a scrolled-back view on the same lines.
        if self.scroll > 0 {
            self.scroll = (self.scroll + 1).min(self.max_scroll());
        }
    }
    fn max_scroll(&self) -> usize {
        self.lines.len().saturating_sub(PAGE)
    }
    /// Move the open view `by` lines towards older (positive) or newer messages.
    pub fn scroll(&mut self, by: isize) {
        self.scroll = self.scroll.saturating_add_signed(by).min(self.max_scroll());
    }
    /// The number of lines between the open view and the newest message.
    pub fn scrolled(&self) -> usize {
        self.scroll
    }
    /// A page of history while chat is open, else the last few fresh lines.
    pub fn lines(&self, open: bool) -> impl Iterator<Item = &Line> {
        let len = self.lines.len();
        let (end, count) = if open {
            (len - self.scroll, PAGE)
        } else {
            (len, RECENT)
        };
        let now = self.now();
        self.lines
            .range(end.saturating_sub(count)..end)
            .filter(move |(t, _)| {
                open || now.saturating_duration_since(*t) < Duration::from_secs(12)
            })
            .map(|(_, line)| line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chat_limits_and_controls() {
        let mut gate = Throttle::default();
        let now = Instant::now();
        for bad in [" ", "hello\nP2", "a\u{202e}b", &"a".repeat(LIMIT + 1)] {
            assert!(!gate.accept(bad, now));
        }
        assert!(gate.accept(&"é".repeat(LIMIT), now));
        assert!(!gate.accept("spam", now));
        assert!(gate.accept("again", now + Duration::from_secs(1)));
    }

    #[cfg(feature = "client")]
    #[test]
    fn history_scrolls_and_keeps_notices_apart() {
        let mut log = Log::default();
        for i in 0..60 {
            log.push("Finch".into(), format!("m{i}"));
        }
        log.notice("Finch killed Bot 1.".into());
        let text = |log: &Log, open| log.lines(open).map(|l| l.text.clone()).collect::<Vec<_>>();
        assert_eq!(
            text(&log, false),
            ["m56", "m57", "m58", "m59", "Finch killed Bot 1."]
        );
        let open = text(&log, true);
        assert_eq!((open.len(), open[0].as_str()), (PAGE, "m51"));
        assert!(log.lines(true).last().unwrap().sender.is_none());
        log.scroll(1000);
        assert_eq!(log.scrolled(), HISTORY - PAGE);
        assert_eq!(text(&log, true)[0], "m11");
        // A new message does not move a scrolled-back view.
        log.scroll(-35);
        let before = text(&log, true);
        log.push("Swift".into(), "new".into());
        assert_eq!(text(&log, true), before);
        log.scroll(-1000);
        assert_eq!(text(&log, true).last().unwrap(), "new");
    }
}

#[cfg(all(test, feature = "client"))]
#[test]
#[ignore = "requires a fresh local range at RANGE_TEST_ADDR"]
fn chat_two_clients() {
    use crate::{
        net::{Client, Input},
        sim::{Player, Range},
    };
    let address = std::env::var("RANGE_TEST_ADDR").unwrap();
    let mut peers = [0, 1].map(|_| {
        (
            Client::connect(&address).unwrap(),
            Player::default(),
            Range::layout(),
        )
    });
    for tick in 0..110 {
        if tick == 32 {
            peers[0].0.say("hello".into());
            peers[0].0.say("spam".into());
        }
        if tick == 54 {
            peers[1].0.say("hi".into());
        }
        for (link, player, map) in &mut peers {
            link.update(Input::default(), player, map).unwrap();
        }
        std::thread::sleep(std::time::Duration::from_secs_f32(crate::net::DT));
    }
    for (link, _, _) in peers {
        let lines: Vec<_> = link
            .messages(true)
            .map(|l| format!("{}  {}", l.sender.as_deref().unwrap_or(""), l.text))
            .collect();
        assert_eq!(lines, ["P1  hello", "P2  hi"]);
        assert!(link.udp());
    }
}
