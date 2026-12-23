//! Client-side map cache (#34).
//!
//! `find` resolves a map the server announced during the handshake
//! without a network round trip. It first checks the shipped file in
//! `assets/maps/` and then a per-user cache keyed by revision digest.
//! Both candidates must hash to the announced SHA256 before parsing,
//! and the parsed `MapFile` must pass `MapFile::validate` for the
//! requested level. A cached file whose on-disk hash drifts from the
//! announced revision is treated as missing so the caller will request
//! a fresh copy from the server.
//!
//! `accept` takes bytes freshly received from the server, verifies the
//! hash and the parse, and — only once validated — writes them into the
//! user cache. The write is atomic (temp file + rename), capped at
//! 8 MiB, bounded to one entry per level, and silently falls back to an
//! in-memory result if the cache directory is not writable. The shipped
//! files under `assets/maps/` are never touched.

use crate::sim::{
    Level,
    maps::{self, MapFile},
};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Downloaded or on-disk map payloads larger than this are refused
/// before any parsing or hashing is attempted.
use super::map_join::MAX_BYTES;

pub(super) fn find(level: Level, revision: [u8; 32]) -> io::Result<Option<MapFile>> {
    find_in(&maps::path(level), cache_dir().as_deref(), level, revision)
}

pub(super) fn accept(level: Level, revision: [u8; 32], bytes: &[u8]) -> io::Result<MapFile> {
    accept_in(cache_dir().as_deref(), level, revision, bytes)
}

fn find_in(
    bundled: &Path,
    cache: Option<&Path>,
    level: Level,
    revision: [u8; 32],
) -> io::Result<Option<MapFile>> {
    if let Some(file) = read_candidate(bundled, level, revision) {
        return Ok(Some(file));
    }
    if let Some(dir) = cache {
        let path = cache_file_path(dir, level, revision);
        if let Some(file) = read_candidate(&path, level, revision) {
            return Ok(Some(file));
        }
    }
    Ok(None)
}

fn accept_in(
    cache: Option<&Path>,
    level: Level,
    revision: [u8; 32],
    bytes: &[u8],
) -> io::Result<MapFile> {
    let file = parse_verified(level, revision, bytes)?;
    if let Some(dir) = cache {
        // A failure to persist the cache is never fatal — the caller
        // still gets the in-memory `MapFile` and the download can
        // repeat next time.
        let _ = write_cached(dir, level, revision, bytes);
    }
    Ok(file)
}

// A missing, unreadable, oversized, stale or corrupt candidate must
// never abort the join — the caller can still download from the server,
// which is the authority. Strict revision and validation checks live in
// `parse_verified` and continue to apply to any bytes we do accept.
fn read_candidate(path: &Path, level: Level, revision: [u8; 32]) -> Option<MapFile> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES as u64 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    parse_verified(level, revision, &bytes).ok()
}

fn parse_verified(level: Level, revision: [u8; 32], bytes: &[u8]) -> io::Result<MapFile> {
    if bytes.len() > MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("map exceeds {MAX_BYTES}-byte limit"),
        ));
    }
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let actual: [u8; 32] = hasher.finalize().into();
    if actual != revision {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "map bytes do not match announced revision",
        ));
    }
    let file: MapFile = serde_json::from_slice(bytes)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("map parse: {e}")))?;
    file.validate(level)?;
    Ok(file)
}

fn write_cached(dir: &Path, level: Level, revision: [u8; 32], bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let final_path = cache_file_path(dir, level, revision);
    write_atomic(&final_path, bytes)?;
    prune_level(dir, level, &final_path);
    Ok(())
}
pub(super) fn write_atomic(final_path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = tmp_path(final_path);
    let mut output = fs::File::create_new(&tmp)?;
    let result = std::io::Write::write_all(&mut output, bytes);
    drop(output);
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = fs::rename(&tmp, &final_path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

fn prune_level(dir: &Path, level: Level, keep: &Path) {
    let prefix = format!("{}-", maps::id(level));
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path == keep {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name
            .strip_prefix(&prefix)
            .and_then(|n| n.strip_suffix(".map.json"))
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            let _ = fs::remove_file(&path);
        }
    }
}

fn cache_file_path(dir: &Path, level: Level, revision: [u8; 32]) -> PathBuf {
    dir.join(format!("{}-{}.map.json", maps::id(level), hex(&revision)))
}

fn tmp_path(final_path: &Path) -> PathBuf {
    let mut nonce = [0u8; 8];
    // Entropy failure here is tolerable: we still produce a path and
    // the rename step will replace any colliding file anyway.
    let _ = getrandom::fill(&mut nonce);
    let mut name = final_path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| std::ffi::OsString::from("map"));
    name.push(format!(".tmp-{}-{}", std::process::id(), hex(&nonce)));
    final_path.with_file_name(name)
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// The environment variable that overrides the cache folder.
pub const OVERRIDE: &str = "FIRST_CONTACT_MAP_CACHE";

/// The folder the player chose in F1 Settings (#197), if any.
static CHOSEN: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Where the cache folder in use comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// [`OVERRIDE`] is set; it takes precedence over the player's choice.
    Override,
    /// The player chose it in F1 Settings.
    Chosen,
    /// The platform's per-user cache folder.
    Default,
}

/// Uses `dir` for downloads from now on; `None` restores the default.
/// Files already in the old folder are left where they are.
pub fn choose(dir: Option<PathBuf>) {
    *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()) = dir;
}

/// The cache folder in use and where it comes from.
pub fn location() -> Option<(PathBuf, Source)> {
    let chosen = CHOSEN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    resolve(std::env::var_os(OVERRIDE), chosen, default_dir())
}

fn resolve(
    over: Option<std::ffi::OsString>,
    chosen: Option<PathBuf>,
    default: Option<PathBuf>,
) -> Option<(PathBuf, Source)> {
    over.map(|p| (PathBuf::from(p), Source::Override))
        .or_else(|| chosen.map(|p| (p, Source::Chosen)))
        .or_else(|| default.map(|p| (p, Source::Default)))
}

pub(super) fn cache_dir() -> Option<PathBuf> {
    location().map(|(p, _)| p)
}

/// Creates `dir` if it is missing and proves that a file can be written
/// there. Existing files are not touched.
pub fn prepare(dir: &Path) -> io::Result<()> {
    if !dir.is_absolute() {
        return Err(io::Error::other("enter a full path"));
    }
    fs::create_dir_all(dir)?;
    let probe = tmp_path(&dir.join(".write-test"));
    fs::write(&probe, b"")?;
    fs::remove_file(&probe)
}

/// The platform's per-user cache folder for maps and their assets.
pub fn default_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")?;
        let mut p = PathBuf::from(home);
        p.push("Library/Caches/first-contact/maps");
        Some(p)
    }
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA"))?;
        let mut p = PathBuf::from(base);
        p.push("first-contact");
        p.push("maps");
        Some(p)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME") {
            let mut p = PathBuf::from(xdg);
            p.push("first-contact/maps");
            return Some(p);
        }
        let home = std::env::var_os("HOME")?;
        let mut p = PathBuf::from(home);
        p.push(".cache/first-contact/maps");
        Some(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::maps::to_bytes;

    struct TmpDir(PathBuf);

    impl TmpDir {
        fn new(tag: &str) -> Self {
            let mut p = std::env::temp_dir();
            let mut nonce = [0u8; 8];
            let _ = getrandom::fill(&mut nonce);
            p.push(format!(
                "first-contact-map-cache-{tag}-{}-{}",
                std::process::id(),
                hex(&nonce)
            ));
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
        fn join(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TmpDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample(level: Level) -> (MapFile, Vec<u8>, [u8; 32]) {
        let file = crate::sim::maps::fixture(level);
        let bytes = to_bytes(&file);
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        let revision: [u8; 32] = hasher.finalize().into();
        (file, bytes, revision)
    }

    #[test]
    fn accept_writes_and_find_reads_from_cache() {
        let dir = TmpDir::new("accept");
        let missing = dir.join("nonexistent.map.json");
        let (expected, bytes, revision) = sample(Level::Range);

        let got = accept_in(Some(dir.path()), Level::Range, revision, &bytes).unwrap();
        assert_eq!(got, expected);

        let cached = cache_file_path(dir.path(), Level::Range, revision);
        assert!(cached.exists(), "cached file should exist");
        assert_eq!(fs::read(&cached).unwrap(), bytes);

        let found = find_in(&missing, Some(dir.path()), Level::Range, revision)
            .unwrap()
            .expect("cached entry should be found");
        assert_eq!(found, expected);
    }

    #[test]
    fn find_reads_bundled_before_cache() {
        let dir = TmpDir::new("bundled");
        let bundled = dir.join("bundled.map.json");
        let (expected, bytes, revision) = sample(Level::Range);
        fs::write(&bundled, &bytes).unwrap();

        let found = find_in(&bundled, Some(dir.path()), Level::Range, revision)
            .unwrap()
            .expect("bundled file should resolve");
        assert_eq!(found, expected);
        assert!(
            !cache_file_path(dir.path(), Level::Range, revision).exists(),
            "find must never write to the cache",
        );
    }

    #[test]
    fn find_returns_none_when_missing_everywhere() {
        let dir = TmpDir::new("missing");
        let missing = dir.join("nonexistent.map.json");
        let (_, _, revision) = sample(Level::Range);
        assert!(
            find_in(&missing, Some(dir.path()), Level::Range, revision)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn find_ignores_stale_cache_without_removing_it() {
        let dir = TmpDir::new("stale");
        let missing = dir.join("nonexistent.map.json");
        let (_, _, revision) = sample(Level::Range);
        let path = cache_file_path(dir.path(), Level::Range, revision);
        fs::write(&path, b"not a map").unwrap();

        assert!(
            find_in(&missing, Some(dir.path()), Level::Range, revision)
                .unwrap()
                .is_none()
        );
        // The stale file is not whitelisted for removal from a read
        // path; `accept` is the one that rewrites the cache.
        assert!(path.exists());
    }

    #[test]
    fn accept_rejects_wrong_revision() {
        let dir = TmpDir::new("wrong-rev");
        let (_, bytes, _) = sample(Level::Range);
        let bogus = [0u8; 32];
        let err = accept_in(Some(dir.path()), Level::Range, bogus, &bytes).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(
            fs::read_dir(dir.path()).unwrap().next().is_none(),
            "nothing should be written for a mismatched revision",
        );
    }

    #[test]
    fn accept_rejects_wrong_level() {
        let dir = TmpDir::new("wrong-level");
        let (_, bytes, revision) = sample(Level::Range);
        // Right bytes, wrong level: validate() must catch the id mismatch.
        let err = accept_in(Some(dir.path()), Level::Embassy, revision, &bytes).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn accept_rejects_oversize_payload() {
        let dir = TmpDir::new("oversize");
        let big = vec![0u8; MAX_BYTES + 1];
        let mut hasher = Sha256::new();
        hasher.update(&big);
        let revision: [u8; 32] = hasher.finalize().into();
        let err = accept_in(Some(dir.path()), Level::Range, revision, &big).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn accept_returns_parsed_file_when_cache_is_unwritable() {
        let (expected, bytes, revision) = sample(Level::Range);
        // Point the cache at a path that cannot be created as a
        // directory: existing regular file.
        let dir = TmpDir::new("unwritable");
        let blocker = dir.join("blocker");
        fs::write(&blocker, b"nope").unwrap();
        let got = accept_in(Some(&blocker), Level::Range, revision, &bytes).unwrap();
        assert_eq!(got, expected);
        // Blocker file is untouched.
        assert_eq!(fs::read(&blocker).unwrap(), b"nope");
    }

    #[test]
    fn accept_bounds_cache_to_one_revision_per_level() {
        let dir = TmpDir::new("bound");
        let (_, bytes, revision) = sample(Level::Range);

        // Pretend an older revision is sitting in the cache.
        let stale = cache_file_path(dir.path(), Level::Range, [0x11; 32]);
        fs::write(&stale, b"stale bytes").unwrap();
        let custom = dir.join("range-custom.map.json");
        fs::write(&custom, b"local edit").unwrap();
        // And an entry for another level — this must survive.
        let other = cache_file_path(dir.path(), Level::Embassy, [0x22; 32]);
        fs::write(&other, b"embassy bytes").unwrap();

        accept_in(Some(dir.path()), Level::Range, revision, &bytes).unwrap();

        assert!(
            !stale.exists(),
            "older revision for same level should be pruned"
        );
        assert!(custom.exists());
        assert!(other.exists(), "other levels must not be pruned");
        let kept = cache_file_path(dir.path(), Level::Range, revision);
        assert!(kept.exists());
    }

    // A bundled map that the local user cannot read (permissions,
    // partial installation, I/O glitch) must never abort the join — the
    // server copy is authoritative. Unix-only because we rely on mode
    // bits to produce the error without elevated privileges.
    #[cfg(unix)]
    #[test]
    fn find_treats_unreadable_bundled_as_missing() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TmpDir::new("unreadable-bundled");
        let bundled = dir.join("bundled.map.json");
        let (_, bytes, revision) = sample(Level::Range);
        fs::write(&bundled, &bytes).unwrap();
        fs::set_permissions(&bundled, fs::Permissions::from_mode(0o000)).unwrap();
        // Skip gracefully if the test harness runs with privileges that
        // ignore the mode bits (e.g. root in CI).
        if fs::read(&bundled).is_ok() {
            fs::set_permissions(&bundled, fs::Permissions::from_mode(0o644)).unwrap();
            return;
        }
        let missing_cache = dir.join("no-such-cache");
        let found = find_in(&bundled, Some(&missing_cache), Level::Range, revision).unwrap();
        fs::set_permissions(&bundled, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(found.is_none(), "unreadable bundled file must soft-fail");
    }

    // An unreadable cache entry sitting beside a missing bundle must
    // also fall through to download, not propagate the I/O error.
    #[cfg(unix)]
    #[test]
    fn find_treats_unreadable_cache_as_missing() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TmpDir::new("unreadable-cache");
        let missing_bundle = dir.join("nonexistent.map.json");
        let (_, bytes, revision) = sample(Level::Range);
        let cached = cache_file_path(dir.path(), Level::Range, revision);
        fs::write(&cached, &bytes).unwrap();
        fs::set_permissions(&cached, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&cached).is_ok() {
            fs::set_permissions(&cached, fs::Permissions::from_mode(0o644)).unwrap();
            return;
        }
        let found = find_in(&missing_bundle, Some(dir.path()), Level::Range, revision).unwrap();
        fs::set_permissions(&cached, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(found.is_none(), "unreadable cache file must soft-fail");
    }

    #[test]
    fn find_ignores_bundled_file_above_size_limit() {
        let dir = TmpDir::new("huge-bundled");
        let bundled = dir.join("huge.map.json");
        let (_, _, revision) = sample(Level::Range);
        fs::write(&bundled, vec![0u8; MAX_BYTES + 1]).unwrap();
        assert!(
            find_in(&bundled, Some(dir.path()), Level::Range, revision)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn the_override_beats_the_choice_and_the_choice_beats_the_default() {
        let (over, chosen, default) = (
            Some("/env".into()),
            Some(PathBuf::from("/chosen")),
            Some(PathBuf::from("/default")),
        );
        let at = |o, c, d| resolve(o, c, d).map(|(p, s)| (p.to_string_lossy().into_owned(), s));
        assert_eq!(
            at(over.clone(), chosen.clone(), default.clone()),
            Some(("/env".into(), Source::Override))
        );
        assert_eq!(
            at(None, chosen, default.clone()),
            Some(("/chosen".into(), Source::Chosen))
        );
        assert_eq!(
            at(None, None, default),
            Some(("/default".into(), Source::Default))
        );
        assert_eq!(at(None, None, None), None);
    }

    #[test]
    fn prepare_creates_the_folder_and_keeps_existing_files() {
        let tmp = TmpDir::new("prepare");
        let dir = tmp.join("nested/cache");
        prepare(&dir).unwrap();
        assert!(dir.is_dir());
        fs::write(dir.join("kept.map.json"), b"map").unwrap();
        prepare(&dir).unwrap();
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["kept.map.json"]);
        assert!(prepare(Path::new("relative/cache")).is_err());
        // A file where the folder should be cannot become the cache.
        let file = tmp.join("file");
        fs::write(&file, b"").unwrap();
        assert!(prepare(&file).is_err());
    }
}
