//! Public range chat. Sender IDs come from the TCP connection on the server.
use std::time::{Duration, Instant};

pub const LIMIT: usize = 120;

pub fn printable(c: char) -> bool {
    !c.is_control()
        && !matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}')
}

#[derive(Default)]
pub struct Throttle(Option<Instant>);

impl Throttle {
    pub fn accept(&mut self, text: &str, now: Instant) -> bool {
        if text.trim().is_empty()
            || text.chars().count() > LIMIT
            || !text.chars().all(printable)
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

#[cfg(feature = "client")]
#[derive(Default)]
pub struct Log(std::collections::VecDeque<(Instant, String)>);

#[cfg(feature = "client")]
impl Log {
    pub fn push(&mut self, sender: String, text: String) {
        self.notice(format!("{sender}  {text}"));
    }
    pub fn notice(&mut self, line: String) {
        if self.0.len() == 5 {
            self.0.pop_front();
        }
        self.0.push_back((Instant::now(), line));
    }
    pub fn lines(&self, open: bool) -> impl Iterator<Item = &str> {
        self.0
            .iter()
            .filter(move |(t, _)| open || t.elapsed() < Duration::from_secs(12))
            .map(|(_, text)| text.as_str())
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
        assert_eq!(
            link.messages(true).collect::<Vec<_>>(),
            ["P1  hello", "P2  hi"]
        );
        assert!(link.udp());
    }
}
