//! Opt-in updates only. Never fetch during normal gameplay.
use std::{env, fs, io, path::Path, process::Command};

const REPO: &str = "https://github.com/obeleh/firstcontact";
const API: &str = "https://api.github.com/repos/obeleh/firstcontact/releases";

fn run(command: &mut Command) -> io::Result<String> {
    let out = command.output()?;
    if !out.status.success() {
        return Err(io::Error::other(format!(
            "{} failed ({})",
            command.get_program().to_string_lossy(),
            out.status
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub(crate) fn curl() -> Command {
    #[cfg(windows)]
    let mut c =
        Command::new(Path::new(&env::var_os("SystemRoot").unwrap()).join("System32/curl.exe"));
    #[cfg(not(windows))]
    let mut c = Command::new("/usr/bin/curl");
    c.args([
        "-q",
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=https",
        "--max-time",
        "300",
        "--user-agent",
        "first-contact-updater",
    ]);
    c
}

fn preview(releases: &serde_json::Value) -> io::Result<(&str, &serde_json::Value)> {
    releases
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|r| {
            let sha = r["tag_name"].as_str()?.strip_prefix("preview-")?;
            (r["draft"] == false && sha.len() == 40 && sha.bytes().all(|c| c.is_ascii_hexdigit()))
                .then_some((sha, r))
        })
        .ok_or_else(|| io::Error::other("no published preview found"))
}

fn assets(root: &Path, stage: &Path, sha: &str) -> io::Result<()> {
    let cache = root.join(".first-contact-git");
    if !cache.exists() {
        run(Command::new("git").args(["init", "--bare"]).arg(&cache))?;
    }
    let git = || {
        let mut git = Command::new("git");
        git.arg("--git-dir")
            .arg(&cache)
            .arg("-c")
            .arg("core.autocrlf=false")
            .env("GIT_TERMINAL_PROMPT", "0");
        git
    };
    run(git().args(["fetch", "--no-tags", "--depth=1", REPO, sha]))?;
    if run(git().args(["rev-parse", "FETCH_HEAD"]))?.trim() != sha {
        return Err(io::Error::other("unexpected asset revision"));
    }
    run(git().arg("--work-tree").arg(stage).args([
        "restore",
        "--source",
        sha,
        "--worktree",
        "--",
        "assets",
    ]))?;
    Ok(())
}

fn archive(stage: &Path, sha: &str, release: &serde_json::Value) -> io::Result<()> {
    let target = match (env::consts::OS, env::consts::ARCH) {
        ("macos", "aarch64") => "macos-arm64",
        ("macos", "x86_64") => "macos-x64",
        ("windows", "x86_64") => "windows-x64",
        _ => return Err(io::Error::other("no preview for this platform")),
    };
    let name = format!("first-contact-{target}.zip");
    let digest = release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| a["name"] == name)
        .and_then(|a| a["digest"].as_str())
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| io::Error::other("missing release checksum"))?;
    run(curl().current_dir(stage).args([
        "-o",
        "preview.zip",
        &format!("{REPO}/releases/download/preview-{sha}/{name}"),
    ]))?;
    #[cfg(windows)]
    let system = Path::new(&env::var_os("SystemRoot").unwrap()).join("System32");
    #[cfg(windows)]
    let hash = run(
        Command::new(system.join("WindowsPowerShell/v1.0/powershell.exe"))
            .current_dir(stage)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "(Get-FileHash -Algorithm SHA256 preview.zip).Hash",
            ]),
    )?;
    #[cfg(not(windows))]
    let hash =
        run(Command::new("/usr/bin/shasum")
            .current_dir(stage)
            .args(["-a", "256", "preview.zip"]))?;
    if !hash
        .split_whitespace()
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case(digest))
    {
        return Err(io::Error::other("preview checksum mismatch"));
    }
    #[cfg(windows)]
    run(Command::new(system.join("tar.exe"))
        .current_dir(stage)
        .args(["-xf", "preview.zip"]))?;
    #[cfg(not(windows))]
    run(Command::new("/usr/bin/ditto")
        .current_dir(stage)
        .args(["-x", "-k", "preview.zip", "."]))?;
    Ok(())
}

fn install(root: &Path, stage: &Path, backup: &Path, files: &[&str]) -> io::Result<()> {
    if !stage.join("assets/fir.glb").is_file()
        || !stage.join("assets/CREDITS.md").is_file()
        || files
            .iter()
            .any(|name| !stage.join(name).exists() || !root.join(name).exists())
    {
        return Err(io::Error::other("incomplete preview or installation"));
    }
    fs::create_dir(backup)?;
    for (i, name) in files.iter().enumerate() {
        let dest = root.join(name);
        let old = backup.join(name);
        if let Err(error) =
            fs::rename(&dest, &old).and_then(|_| fs::rename(stage.join(name), &dest))
        {
            if old.exists() {
                fs::rename(old, dest)?;
            }
            for prior in files[..i].iter().rev() {
                fs::rename(root.join(prior), stage.join(prior))?;
                fs::rename(backup.join(prior), root.join(prior))?;
            }
            return Err(error);
        }
    }
    Ok(())
}

/// Launch Services sends `firstcontact://` links to any registered copy of the
/// launcher, and all copies have the same bundle version. A backup copy can take
/// the links and start the old game, so backups stop being apps.
#[cfg(target_os = "macos")]
fn retire_old_launchers(root: &Path) -> io::Result<()> {
    const LSREGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";
    for entry in fs::read_dir(root)? {
        let dir = entry?.path();
        let app = dir.join("First Contact.app");
        let backup = dir
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("backup-"));
        if backup && app.is_dir() {
            let _ = Command::new(LSREGISTER).arg("-u").arg(&app).output();
            fs::rename(&app, dir.join("First Contact.app.disabled"))?;
        }
    }
    run(Command::new(LSREGISTER)
        .arg("-f")
        .arg(root.join("First Contact.app")))?;
    Ok(())
}

pub fn update(only_assets: bool) -> io::Result<()> {
    let exe = env::current_exe()?;
    let root = exe.parent().unwrap();
    if !root.join("assets/CREDITS.md").is_file() || root.join("Cargo.toml").exists() {
        return Err(io::Error::other(
            "run updates from an extracted game preview",
        ));
    }
    let releases = serde_json::from_str(&run(curl().arg(API))?)?;
    let (sha, release) = preview(&releases)?;
    let stage = root.join(".update-in-progress");
    let backup = root.join(format!(
        "backup-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    ));
    fs::create_dir(&stage)?;
    let result = (|| {
        let mut files = vec!["assets"];
        if only_assets {
            assets(root, &stage, sha)?;
        } else {
            archive(&stage, sha, release)?;
            files.push("README.md");
            #[cfg(target_os = "macos")]
            if root.join("First Contact.app").exists() {
                files.push("First Contact.app");
            }
            files.push(if cfg!(windows) {
                "first-contact.exe"
            } else {
                "first-contact"
            });
        }
        install(root, &stage, &backup, &files)?;
        #[cfg(target_os = "macos")]
        if root.join("First Contact.app").exists()
            && let Err(error) = retire_old_launchers(root)
        {
            eprintln!("warning: join links may open an old build: {error}");
        }
        println!(
            "Installed preview {sha}. Previous files in {}",
            backup.display()
        );
        Ok(())
    })();
    if result.is_ok() || !backup.exists() {
        fs::remove_dir_all(stage)?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignore_drafts_and_non_commit_tags() {
        let sha = "a".repeat(40);
        let releases = serde_json::json!([{"tag_name":"preview-../../bad","draft":false},{"tag_name":format!("preview-{sha}"),"draft":true},{"tag_name":format!("preview-{sha}"),"draft":false}]);
        assert_eq!(preview(&releases).unwrap().0, sha);
        assert!(preview(&serde_json::json!([])).is_err());
    }
}
