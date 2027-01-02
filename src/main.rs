#[cfg(feature = "client")]
use fc_client::{client, update};
use fc_server::{map_art, net};
use fc_sim::sim;
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn startup_map(
    mode: Option<&str>,
    map_slug: &str,
) -> std::io::Result<(sim::Level, Option<Vec<u8>>)> {
    // Solo and bot practice share this path. Install the exact layout before
    // building a world or starting the local server (#753).
    if mode.is_none() {
        let level = sim::maps::select_bundled(map_slug).map_err(|e| {
            std::io::Error::new(e.kind(), format!("cannot load map '{map_slug}': {e}. Run `first-contact --update-assets` to restore bundled maps."))
        })?;
        return Ok((level, None));
    }
    let level = sim::maps::level_for_slug(map_slug);
    if mode != Some("--server") {
        // Joining clients resolve the map during the server handshake.
        return Ok((level, None));
    }
    let scene = match sim::maps::load_slug(map_slug, map_art::read_scene) {
        Ok((_, _, _, scene)) => scene,
        // Never swap in another uploaded package. Say which map runs instead (#181).
        Err(e) => {
            let fallback = sim::maps::id(level);
            eprintln!(
                "cannot start map '{map_slug}': {e}. Starting the bundled {fallback} map instead."
            );
            level.revision().map_err(|e| {
                std::io::Error::other(format!(
                    "cannot load {level:?} map: {e}. Check assets/maps/{fallback}.map.json."
                ))
            })?;
            None
        }
    };
    Ok((level, scene))
}

#[test]
fn offline_practice_and_server_load_named_maps_in_the_shared_slot() {
    for slug in ["kestrel-pass", "the-country", "waldau", "oasis"] {
        let (level, _) = startup_map(None, slug).unwrap();
        assert_eq!(sim::maps::active_slug(level), slug);
        let path = format!("assets/maps/{slug}.map.json");
        assert_eq!(sim::maps::path(level), std::path::Path::new(&path));
        assert_eq!(sim::maps::load(level).unwrap().5.name, slug);
    }
    let error = startup_map(None, "missing-map").unwrap_err();
    assert!(error.to_string().contains("missing-map"));
    assert_eq!(sim::maps::active_slug(sim::Level::Castle), "oasis");

    for slug in ["kestrel-pass", "the-country"] {
        assert!(sim::maps::bundled_maps().contains(slug));
        let (level, scene) = startup_map(Some("--server"), slug).unwrap();
        assert_eq!(sim::maps::active_slug(level), slug);
        assert!(
            scene.is_some(),
            "{slug} must serve its scene to joining clients"
        );
    }
}

#[cfg(feature = "designer")]
mod headless_design;

fn main() -> std::io::Result<()> {
    #[cfg(feature = "client")]
    fc_client::set_version(VERSION);
    let mut args: Vec<_> = std::env::args().skip(1).collect();
    #[cfg(feature = "designer")]
    if let [mode, address] = args.as_slice()
        && mode == "--design-headless"
    {
        return headless_design::run(address);
    }
    if args.len() == 1 && matches!(args[0].as_str(), "--version" | "-V") {
        println!("First Contact {VERSION}");
        return Ok(());
    }
    #[cfg(feature = "client")]
    if args.first().map(String::as_str) == Some("--bake-light") {
        return client::bake_map(&args[1..]);
    }
    #[cfg(feature = "client")]
    if args.first().map(String::as_str) == Some("--load-test") {
        return fc_server::load_test::main(&args[1..]);
    }
    #[cfg(feature = "client")]
    if args.first().map(String::as_str) == Some("--hit-audit") {
        return fc_server::hit_audit::main(&args[1..]);
    }
    #[cfg(feature = "client")]
    let latency = latency_arg(&mut args)?;
    let skills = bot_skills(&mut args)?;
    let game_mode = team_mode(&mut args)?;
    #[cfg(feature = "client")]
    let chose_map = args.iter().any(|v| v == "--map");
    let map_slug = if let Some(i) = args.iter().position(|v| v == "--map") {
        let slug = match args.get(i + 1).map(|s| s.trim().to_ascii_lowercase()) {
            Some(s) if sim::maps::valid_slug(&s) => s,
            _ => {
                return Err(std::io::Error::other(
                    "expected --map <slug> (e.g. range, embassy, waldau, oasis)",
                ));
            }
        };
        args.drain(i..=i + 1);
        if !args.is_empty() && args[0] != "--server" {
            return Err(std::io::Error::other(
                "only offline and server modes select a map",
            ));
        }
        slug
    } else {
        "range".to_owned()
    };
    if !skills.is_empty() && !args.is_empty() && args[0] != "--server" {
        return Err(std::io::Error::other("bots are configured by the host"));
    }
    if game_mode != net::GameMode::Deathmatch
        && args.first().map(String::as_str) != Some("--server")
        && skills.is_empty()
    {
        return Err(std::io::Error::other(
            "--mode team/elimination needs --server, or --bots for a practice match",
        ));
    }
    let mut args = args.into_iter();
    let mode = args.next();
    let address = args.next().unwrap_or_else(|| "127.0.0.1:4762".into());
    let (level, scene) = startup_map(mode.as_deref(), &map_slug)?;
    match mode.as_deref() {
        #[cfg(all(feature = "client", windows))]
        Some("--enable-web-join") => enable_join(),
        #[cfg(feature = "client")]
        Some("--join-url") if args.next().is_none() => {
            match client::browser::from_url(&address) {
                Ok(session) => client::run(Some(session), false, 0, level, false),
                Err(_) => client::run(None, true, 0, level, false),
            }
            Ok(())
        }
        #[cfg(feature = "client")]
        Some("--update" | "--update-assets") => {
            update::update(mode.as_deref() == Some("--update-assets"))
        }
        Some("--server") => {
            println!("First Contact {VERSION}");
            net::game_log::enable_server();
            if let Some(path) = std::env::var_os("FC_VERSION_FILE") {
                std::fs::write(path, VERSION)?;
            }
            let rotation = match std::env::var("FC_MAP_ROTATION") {
                Ok(value) => net::map_rotation(&value).map_err(std::io::Error::other)?,
                Err(_) => vec![],
            };
            let mut art = map_art::preload(std::path::Path::new("assets"));
            art.push(scene);
            net::serve_with_art(
                std::net::TcpListener::bind(&address)?,
                level,
                &skills,
                game_mode,
                art,
                &rotation,
            )
        }
        #[cfg(feature = "client")]
        Some("--demo") => client::play_demo(std::path::Path::new(&address)),
        #[cfg(feature = "client")]
        // Started by the menu to run a game the player hosts.
        Some("--host") => net::hosting::main(),
        #[cfg(feature = "client")]
        Some("--connect") => {
            client::run(
                Some(net::Client::join_held(&address, latency, None, |_| {})?),
                false,
                latency,
                level,
                false,
            );
            Ok(())
        }
        #[cfg(feature = "client")]
        None if !skills.is_empty() => {
            let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
            let local = listener.local_addr()?.to_string();
            // Practice uses the same scene handshake as a dedicated server,
            // even when the joining client already has the GLB cached.
            let assets = std::path::Path::new("assets");
            let scene = sim::maps::visual_scene(level)?
                .map(|name| map_art::read_scene(assets, &name))
                .transpose()?;
            std::thread::spawn(move || {
                let mut art = map_art::preload(assets);
                art.push(scene);
                if let Err(e) = net::serve_with_art(listener, level, &skills, game_mode, art, &[]) {
                    eprintln!("Practice server stopped: {e}");
                }
            });
            client::practice(net::Client::with_latency(&local, 0)?, level);
            Ok(())
        }
        #[cfg(feature = "client")]
        None | Some("--lobby") => {
            // A plain launch opens the main menu; --map goes straight in (#339).
            let menu = mode.is_none() && !chose_map;
            client::run(None, mode.is_some(), latency, level, menu);
            Ok(())
        }
        _ => Err(std::io::Error::other(
            "usage: first-contact [--server|--connect] [host:port]",
        )),
    }
}

#[cfg(feature = "client")]
fn latency_arg(args: &mut Vec<String>) -> std::io::Result<u64> {
    let Some(index) = args.iter().position(|a| a == "--latency-ms") else {
        return Ok(0);
    };
    let invalid = || std::io::Error::other("use --connect HOST:PORT --latency-ms 0..1000");
    let ms = args
        .get(index + 1)
        .and_then(|v| v.parse().ok())
        .filter(|v: &u64| *v <= 1000)
        .ok_or_else(invalid)?;
    args.drain(index..=index + 1);
    if !matches!(
        args.first().map(String::as_str),
        Some("--connect" | "--lobby")
    ) || args.len() > 2
    {
        return Err(invalid());
    }
    Ok(ms)
}
#[cfg(all(test, feature = "client"))]
#[test]
fn latency_is_opt_in() {
    let mut args = vec!["--connect".into(), "localhost:4762".into()];
    assert_eq!(latency_arg(&mut args).unwrap(), 0);
    args.extend(["--latency-ms".into(), "60".into()]);
    assert_eq!(latency_arg(&mut args).unwrap(), 60);
    assert_eq!(args.len(), 2);
    args.push("--latency-ms".into());
    assert!(latency_arg(&mut args).is_err());
}

#[cfg(all(feature = "client", windows))]
fn enable_join() -> std::io::Result<()> {
    use std::{env, path::Path, process::Command};
    let reg = Path::new(&env::var_os("SystemRoot").unwrap()).join("System32/reg.exe");
    let key = r"HKCU\Software\Classes\firstcontact";
    let launch = format!(r#""{}" --join-url "%1""#, env::current_exe()?.display());
    for (path, name, value) in [
        (key.to_owned(), None, "URL:First Contact"),
        (key.to_owned(), Some("URL Protocol"), ""),
        (format!(r"{key}\shell\open\command"), None, launch.as_str()),
    ] {
        let mut command = Command::new(&reg);
        command.args(["add", &path]);
        if let Some(name) = name {
            command.args(["/v", name]);
        } else {
            command.arg("/ve");
        }
        if !command
            .args(["/t", "REG_SZ", "/d", value, "/f"])
            .status()?
            .success()
        {
            return Err(std::io::Error::other(
                "Could not register First Contact links",
            ));
        }
    }
    Ok(())
}

/// `--mode team` runs Team Deathmatch, `--mode elimination` runs round-based
/// Team vs Team Elimination, and `--mode deathmatch` is the default.
fn team_mode(args: &mut Vec<String>) -> std::io::Result<net::GameMode> {
    let Some(i) = args.iter().position(|v| v == "--mode") else {
        return Ok(net::GameMode::Deathmatch);
    };
    let mode = match args.get(i + 1).map(String::as_str) {
        Some("team") => net::GameMode::Team,
        Some("elimination") => net::GameMode::Elimination,
        Some("capture") => net::GameMode::Capture,
        Some("snd") | Some("search") => net::GameMode::SearchAndDestroy,
        Some("deathmatch") => net::GameMode::Deathmatch,
        _ => {
            return Err(std::io::Error::other(
                "expected --mode team, --mode elimination, --mode capture, --mode snd, or --mode deathmatch",
            ));
        }
    };
    args.drain(i..=i + 1);
    Ok(mode)
}
fn bot_skills(args: &mut Vec<String>) -> std::io::Result<Vec<u8>> {
    let Some(i) = args.iter().position(|v| v == "--bots") else {
        return Ok(vec![]);
    };
    let invalid = || {
        std::io::Error::other(format!(
            "use --bots with one to {} skills from 1 to 5, e.g. --bots 2,4",
            net::MAX_PLAYERS - 1
        ))
    };
    let skills = args
        .get(i + 1)
        .ok_or_else(invalid)?
        .split(',')
        .map(|v| {
            v.parse::<u8>()
                .ok()
                .filter(|v| (1..=5).contains(v))
                .ok_or_else(invalid)
        })
        .collect::<std::io::Result<Vec<_>>>()?;
    // Bots never take the last seat.
    if skills.len() >= net::MAX_PLAYERS {
        return Err(invalid());
    }
    args.drain(i..=i + 1);
    Ok(skills)
}
#[test]
fn bot_slots_leave_room_for_a_player() {
    let seats = |n| vec!["3"; n].join(",");
    for spec in ["0", "6", "2,", "", &seats(net::MAX_PLAYERS)] {
        assert!(bot_skills(&mut vec!["--bots".into(), spec.into()]).is_err());
    }
    assert_eq!(
        bot_skills(&mut vec!["--bots".into(), "1,3,5".into()]).unwrap(),
        [1, 3, 5]
    );
    let full = bot_skills(&mut vec!["--bots".into(), seats(net::MAX_PLAYERS - 1)]).unwrap();
    assert_eq!(full.len(), net::MAX_PLAYERS - 1);
}
