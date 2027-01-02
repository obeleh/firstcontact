# Hosting a server

First Contact has two ways to host a game:

- **HOST GAME** in the main menu runs a server inside your game for your local network. See [Host from the game](#host-from-the-game).
- The **dedicated server** is a Linux container that runs without a player. Use it for a server that stays up. See [Run a dedicated server](#run-a-dedicated-server).

Both run the same match rules, admin controls and chat commands, which this page describes.

## Host from the game

Choose **HOST GAME** in the main menu. Set the server's name, map, mode, player limit and match settings, and make it public, password-protected or invite-only with a join code. Friends find it under **JOIN GAME**, or press **C** there and type the code. The server runs until you stop it or close the game. Hosting over the internet is not available yet.

## Run a dedicated server

Run the multi-arch (`amd64` / `arm64`) Linux container on TCP + UDP port `4762`:

```sh
docker run --rm -p 4762:4762 -p 4762:4762/udp \
  ghcr.io/obeleh/firstcontact:latest 0.0.0.0:4762 --map embassy --mode team
```

- **Maps**: the image ships `range`, `embassy`, `the-country`, `temple`, `waldau`, `oasis` and `kestrel-pass`. Map packages uploaded through the lobby are added from the `FC_PACKAGES` volume (a PVC in the cluster); see [Uploading a map](server-admins.md#uploading-a-map). The `castle` map is in the repository but not in the image or the game downloads.
- **Modes**: `--mode deathmatch` (default), `--mode team`, `--mode elimination`, `--mode capture`, `--mode snd` (Search & Destroy; `--mode search` also works).
- **Console log**: the game prints every kill, chat message, server notice and match change to the terminal it was started from, one line each, such as `[21:04:07Z] KILL   Ana (GOLD) [M16A4, HEADSHOT] Bo (BLUE)`. Tags are `KILL`, `CHAT`, `SERVER` and `MATCH`; times are UTC. A dedicated `--server` prints the same for its whole match, so `grep` or a log file keeps the match history.
- **Map downloads**: clients automatically download missing or updated maps and bundled/scene `.glb` art over TCP before spawning (verified by SHA-256, cached locally). Settings › STORAGE shows the cache folder; players can open it, choose another folder, or restore the platform default. `FIRST_CONTACT_MAP_CACHE=<dir>` overrides the choice. Joins and map switches load in the background and show their stage (checking the cache, downloading with percent, verifying, loading); a failed switch retries twice before offering a rejoin.

## Admin access

Press **F5** (or run `/login <password>` in chat/console). The default password is `admin` unless `FC_ADMIN_PASSWORD` is set; change it immediately via F5 or `/password <new>` (stored hashed in `admin-password.sha256`). Players on a server's private lobby admin list skip the password when they join from the website. [Server admins](server-admins.md) explains both kinds of access, the time of day, the sun and map uploads.

The **Diagnostics** tab in F5 collects the tools for testing. Admins can change sprint, walk and shuffle speeds, jumping height, the height from which falls hurt, frag and smoke grenade throwing distance, frag damage and killzone radius, and smoke radius and burn time with `<<` and `>>`, or click a value to type it. These apply to everyone at once, bots included, last across map switches and return to normal when the server restarts; `/tune reset` or **Reset to Defaults** does it sooner. **Infinite Ammo** (`/ammo on`) and **Heal Player** (`/heal`) affect only the admin who uses them. **Red Bullet Impacts** changes only your own view.

## Match settings

- **Map and mode together**: pick a map, a mode or both under **Maps & Mode** and press **Apply Map & Mode** to change them in one restart, or use `/map <name> <mode>`.
- **Map rotation**: set `FC_MAP_ROTATION` to a comma-separated list of maps, for example `embassy,range,temple`. In the team modes the server moves to the next map in the list when the match results have shown. Admins can use `/map next` to move on at once. Connected players follow the server to the new map without rejoining. Without the variable the map changes only when an admin uses `/map`. Name only maps the server has: a rotation with a missing map stops the server at startup.
- **Respawns** can be limited by an admin with F5 → Match or `/respawns`. **None** gives everyone one life, **Individual** gives each player a number of respawns and **Team** gives each team a number to share (1–99, 4 to start with). **Unlimited** is the default, except that Elimination and Search & Destroy always have a limit and start with None. Without a respawn left you wait for the next round or match: with a team you watch your teammates, in Deathmatch you keep your last view. A team that is down with no respawns left loses at once; in Deathmatch the last one standing wins.
- **Freeze time** holds every player at spawn for the first seconds of each round in the team modes: they can look around, aim, reload and switch weapons, but not move or fire. Set `FC_FREEZE` to 0–30 seconds (default 10, 0 turns it off). Admins can use F5 or `/freeze <seconds>` to change it from the next round.
- **Spawn protection**: every spawn and respawn is immune to damage for 3 seconds, or until the player fires, throws or plants/defuses. Set `FC_SPAWN_PROTECTION` to other seconds (`0` turns it off, at most 30).
- **Switching teams**: a player cannot leave their team with fewer humans than the one they join. When a bot plays on the full team, it takes the player's old place instead, so both teams keep their size. Switching during a live round still costs a life.
- **Bots** (`/bot add [1-5]`) plan walking routes over any map's ground, through doorways and up stairs and ramps, to the enemies they lost and to patrol spawns; see [Bot navigation](bots.md).

## What players see

- **Teammate names (IFF)** are set by the server for everyone. **Line of sight** (the default) labels visible teammates. **Names** also shows teammates through walls and smoke. **Reticle** labels only a visible teammate under the crosshair. **Off** hides labels. Admins can use F5 or `/iff los|names|reticle|off`. Before December 2026, `names` meant what Line of sight means now, so a server that set `FC_IFF=names` then should set `FC_IFF=los` to keep the same behaviour. The old `friendly` setting still selects Reticle.
- **Enemies on the minimap** are set by the server for everyone, bots included. Admins tick any mix of three ways to spot them: **Line of Sight** shows enemies you or a teammate see, **Noise** those you or a teammate hear, and **Sensor** those your side's motion sensors pick up. All three are on by default; **All ON** and **All OFF** set them together. Use the Match tab in F5, or `/minimap all|off` or any of `los`, `noise` and `sensor`, such as `/minimap los+noise`.

## Common commands

Type these in chat or the console. `/help` lists them all.

| Command | What it does |
| --- | --- |
| `/map <name>`, `/map <name> <mode>`, `/map next` | Switch map, map and mode, or move to the next map in the rotation |
| `/match <start\|restart\|end>` | Control the match |
| `/bot add [1-5]`, `/bot remove [id\|name\|all]` | Add or remove bots |
| `/team <gold\|blue\|auto>` | Join a team (`red` also selects gold) |
| `/role <rifleman\|sniper\|medic\|grenadier> [rifle [finish]]` | Choose a kit, as in the **K** kit menu |
| `/finish <factory\|service\|field>` | Choose a rifle finish |
| `/name <name>` (alias `/nick`) | Change your name |
| `/kick <id\|name>` | Kick a player (admin) |
| `/status`, `/help` | Show the server state and the command list |

[Kits and weapons](playing.md#kits-and-weapons) describes the rifle finishes, the rocket launcher, the suppressed M4A1 and the M18 pistol.
