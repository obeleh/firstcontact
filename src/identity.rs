//! Short-lived, one-use lobby proof. No account session or email enters the game.
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::{
    collections::HashMap,
    time::{SystemTime, UNIX_EPOCH},
};

/// Validates a player nickname using the same rules as the lobby (`lobby/accounts.py`):
/// 3–20 ASCII letters/digits/`_`/`-`, starting with alphanumeric, never `P<digits>`.
pub fn valid_nickname(name: &str) -> bool {
    let bytes = name.as_bytes();
    if !(3..=20).contains(&bytes.len())
        || !bytes[0].is_ascii_alphanumeric()
        || !bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return false;
    }
    if matches!(bytes[0], b'P' | b'p') && bytes[1..].iter().all(u8::is_ascii_digit) {
        return false;
    }
    true
}

#[cfg(feature = "client")]
fn nickname_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("APPDATA").map(std::path::PathBuf::from)
        })
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config"))
        })?;
    Some(base.join("first-contact").join("nickname.txt"))
}

#[cfg(feature = "client")]
pub fn load_saved_nickname() -> Option<String> {
    let path = nickname_path()?;
    let raw = std::fs::read_to_string(path).ok()?;
    let name = raw.trim();
    valid_nickname(name).then(|| name.to_owned())
}

#[cfg(feature = "client")]
pub fn save_nickname(name: &str) {
    if !valid_nickname(name) {
        return;
    }
    let Some(path) = nickname_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, name);
}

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

    pub fn configured(&self) -> bool {
        self.key.is_some()
    }

    /// Returns the verified name and whether the lobby granted server admin rights.
    pub fn redeem(&mut self, ticket: &str) -> Option<(String, bool)> {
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
        let admin = match fields.next() {
            None => false,
            Some("admin") => true,
            Some(_) => return None,
        };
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
        Some((name.to_owned(), admin))
    }
}

#[cfg(test)]
impl Tickets {
    pub fn with_key(key: &str) -> Self {
        Self {
            key: Some(key.into()),
            ..Default::default()
        }
    }

    /// A join ticket for `name`, signed the way the lobby signs it.
    pub fn issue(&self, name: &str, nonce: &str, admin: bool) -> String {
        let expires = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 90;
        let suffix = if admin { ".admin" } else { "" };
        let payload = format!("fc1.{name}.{expires}.{nonce}{suffix}");
        let mut mac =
            Hmac::<Sha256>::new_from_slice(self.key.as_ref().unwrap().as_bytes()).unwrap();
        mac.update(payload.as_bytes());
        format!("{payload}.{:x}", mac.finalize().into_bytes())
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
    let sign = |payload: String| {
        let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).unwrap();
        mac.update(payload.as_bytes());
        format!("{}.{:x}", payload, mac.finalize().into_bytes())
    };
    let issue = |expires: u64| {
        sign(format!(
            "fc1.Finch.{expires}.0123456789abcdef0123456789abcdef"
        ))
    };
    let valid = issue(now + 90);
    assert!(tickets.redeem(&issue(now - 1)).is_none());
    assert!(tickets.redeem(&valid.replace("Finch", "Swift")).is_none());
    assert_eq!(tickets.redeem(&valid), Some(("Finch".into(), false)));
    assert!(tickets.redeem(&valid).is_none());
    let nonce = "fedcba9876543210fedcba9876543210";
    let admin = sign(format!("fc1.Finch.{}.{nonce}.admin", now + 90));
    let owner = sign(format!("fc1.Finch.{}.{nonce}.owner", now + 90));
    assert!(tickets.redeem(&owner).is_none());
    assert_eq!(tickets.redeem(&admin), Some(("Finch".into(), true)));

    assert!(valid_nickname("Sjuul"));
    assert!(valid_nickname("Ghost_01"));
    assert!(!valid_nickname("P2"));
    assert!(!valid_nickname("p123"));
    assert!(!valid_nickname("ab"));
    assert!(!valid_nickname("bad name"));
}
