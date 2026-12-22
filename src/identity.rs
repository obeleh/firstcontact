//! Short-lived, one-use lobby proof. No account session or email enters the game.
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::{
    collections::HashMap,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Default)]
pub(super) struct Tickets {
    key: Option<String>,
    used: HashMap<String, u64>,
}

impl Tickets {
    pub fn from_env() -> Self {
        Self {
            key: std::env::var("FC_JOIN_KEY").ok().filter(|s| s.len() >= 32),
            ..Default::default()
        }
    }

    pub fn redeem(&mut self, ticket: &str) -> Option<String> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
        let (payload, signature) = ticket.rsplit_once('.')?;
        if signature.len() != 64 || !signature.is_ascii() {
            return None;
        }
        let mut bytes = [0u8; 32];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = u8::from_str_radix(&signature[i * 2..i * 2 + 2], 16).ok()?;
        }
        let mut mac = Hmac::<Sha256>::new_from_slice(self.key.as_ref()?.as_bytes()).ok()?;
        mac.update(payload.as_bytes());
        mac.verify_slice(&bytes).ok()?;
        let mut fields = payload.split('.');
        if fields.next()? != "fc1" {
            return None;
        }
        let name = fields.next()?;
        let expires = fields.next()?.parse::<u64>().ok()?;
        let nonce = fields.next()?;
        if !(3..=20).contains(&name.len())
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            || fields.next().is_some()
            || nonce.len() != 32
            || expires <= now
            || expires > now + 100
        {
            return None;
        }
        self.used.retain(|_, expiry| *expiry > now);
        if self.used.len() >= 4096 || self.used.insert(nonce.to_owned(), expires).is_some() {
            return None;
        }
        Some(name.to_owned())
    }
}

#[test]
fn accepts_only_fresh_signed_names_once() {
    let key = "test-only";
    let mut tickets = Tickets {
        key: Some(key.into()),
        ..Default::default()
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let issue = |expires: u64| {
        let payload = format!("fc1.Finch.{expires}.0123456789abcdef0123456789abcdef");
        let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).unwrap();
        mac.update(payload.as_bytes());
        format!("{}.{:x}", payload, mac.finalize().into_bytes())
    };
    let valid = issue(now + 90);
    assert!(tickets.redeem(&issue(now - 1)).is_none());
    assert!(tickets.redeem(&valid.replace("Finch", "Swift")).is_none());
    assert_eq!(tickets.redeem(&valid).as_deref(), Some("Finch"));
    assert!(tickets.redeem(&valid).is_none());
}
