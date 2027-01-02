//! Hosts a game the way the menu does: through the game's own program.
#![cfg(feature = "client")]
use fc_server::net::hosting::{self, Access, Hosted, Hosting, Rules};
use fc_server::net::{GameMode, Input};
use std::{path::Path, time::Duration};

fn game(map: &str) -> Hosting {
    Hosting {
        name: "Hosted by a test".into(),
        port: 0,
        map: map.into(),
        mode: GameMode::Team,
        max_players: 4,
        access: Access::Invite(hosting::new_code().unwrap()),
        rules: Rules {
            bots: 2,
            ..Rules::default()
        },
    }
}

#[test]
fn a_hosted_game_runs_until_its_host_drops_it() {
    let program = Path::new(env!("CARGO_BIN_EXE_first-contact"));
    let hosting = game("range");
    let Access::Invite(code) = hosting.access.clone() else {
        panic!("an invite-only game");
    };
    let mut hosted = Hosted::start_with(program, hosting).unwrap();
    let address = hosted.address();
    let mut client = hosting::join_own(&address, hosted.secret(), |_| {}).unwrap();
    // The host waits out of the world until the game has built the map.
    client.spawn().unwrap();
    let (mut map, mut player) = client.world();
    for _ in 0..64 * 8 {
        client
            .update(Input::default(), &mut player, &mut map)
            .unwrap();
        // The scoreboard and match state arrive in separate replies.
        if client.admin() && client.scores().len() == 3 && client.game().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    assert!(client.admin(), "the host runs the match");
    assert_eq!(client.scores().len(), 3, "the host and two bots");
    assert_eq!(client.game().unwrap().mode, GameMode::Team);
    assert_eq!(hosted.stopped(), None);
    // Another test may take the freed port, so look for this very game.
    let found = || hosting::find(Some(&code)).unwrap().len();
    assert_ne!(found(), 0);
    drop(hosted);
    assert_eq!(found(), 0, "it is gone");

    // A server that cannot start says why.
    let mut hosted = Hosted::start_with(program, game("no-such-map")).unwrap();
    let why = (0..200).find_map(|_| {
        std::thread::sleep(Duration::from_millis(50));
        hosted.stopped()
    });
    let why = why.expect("it stops");
    assert!(why.contains("no-such-map"), "{why}");
}
