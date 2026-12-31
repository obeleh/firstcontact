# Server admins

A player gets admin rights on a game server in one of two ways:

- **Lobby account.** The server's private admin list contains the player's email address. The player signs in on the website and joins from there.
- **Admin password.** The player presses **F5** and enters the password, or runs `/login <password>`.

Admin rights unlock **Server Controls** (F5), where an admin can control the match, add and remove bots, switch maps, set the time of day, sun direction and weather, kick players and change the password.

Run `/noclip` in chat or `noclip` in the console to toggle the same inspection flight as F5. Use `/noclip on` or `/noclip off` to set it explicitly. Flight hides you from players and disables shooting.

The **Clock** under **Time of Day** moves the sun in 30-minute steps: `<<` goes earlier and `>>` later, on past midnight. Click the time between them to type one, or run `/time 14:30`. The change reaches every player, with matching light, shadows and sky. Quick clicks add up and are sent about once a second. **Default** returns to the map's own light, as does switching maps.

**Sun Direction** below the clock turns the sun, or the moon at night, to any side from 1 to 360 degrees: on the minimap, 90 is right, 180 down, 270 left and 360 up. The time of day still sets its height. `<<` and `>>` turn it 10 degrees; click the number to type one, or run `/sun 90`. **Auto** (`/sun auto`), or switching maps, puts it back where the time of day has it.

**HOST GAME** in the main menu has the respawn limit and the sun direction too, and the server starts with them. Offline, on the shooting range, both are in the F5 range tools and apply at once; **Reset Range** gives every respawn back.

Either way, the server keeps the grant for that connection only. Respawns, new rounds and map switches keep it. It ends when the player disconnects, joins another server or presses **Sign Out** (`/logout`). A new connection starts without it.

## Admin access through a lobby account

The game server holds a comma-separated list of email addresses in the `FC_MAP_ADMINS` environment variable. Its heartbeat passes the list to the lobby every 10 seconds. When a signed-in player whose email is on the list clicks **Join**, the lobby adds an admin grant to the join ticket. The lobby signs that ticket with the server's key. It is valid for 90 seconds and can be used once.

The server trusts only that signed grant:

- A nickname never grants rights, even if it matches an admin's nickname or email.
- A guest who joins with a nickname alone, outside the website, must use the password.

A player who joins with the grant sees a notice that their lobby account is an admin on this server. Server Controls also states where the access comes from and does not ask for a password. A guest sees a hint in the password prompt explaining how to skip it.

### Keeping the list private

The list lives in the `map-admins` key of the `range-key` Secret in the `firstcontact` namespace. Do not put it in the deployment manifests or anywhere else in Git. The heartbeat sends it to the lobby only in a request header, and the lobby never includes it in the public server list.

### Updating the list

1. Edit the `map-admins` key of the `range-key` Secret with the full new list, for example `alice@example.com,bob@example.com`. Use your usual secret tooling, and keep the value out of shell history and logs.
2. Restart the game server so it reads the new value. The server reads `FC_MAP_ADMINS` only at start:

   ```sh
   kubectl -n firstcontact rollout restart deployment/firstcontact
   ```

3. Within about 10 seconds, the next heartbeat gives the lobby the new list.

The change takes effect on each player's next join from the website:

- A removed address no longer receives the grant.
- An admin who is already connected keeps their grant until they disconnect. To revoke it at once, kick them from Server Controls.

## Uploading a map

A lobby-account admin can upload a layout (`<map>.map.json`) or a ZIP package from the server's card on the website. The lobby checks the file's format and stages it. It replaces any earlier upload for that map. The upload takes effect on the next restart; the current match is unchanged.

Within about 20 seconds the game server runs its own checks on the staged package, the same checks it runs before it activates a map. The checks cover the layout's limits, the collision world, standing room at every spawn, the minimap and the referenced GLB. The upload panel then shows one of two results:

- **Server check passed.** The package becomes active on the next restart.
- **Server rejected.** The message names the failing rule, for example `spawn 2 at (34.3, -42.4) is blocked by solid 5901 'wall' …`. Upload a fixed package. Until you do, a restart runs the bundled map instead.

To activate a new upload of the **current map**, run `/map reload` as a server admin. This restarts the round for everyone in the current mode and reconnects players. You can run it outside edit mode. Save wanted edits first because the reload clears unsaved edits and undo history. If the uploaded map fails validation, the current map keeps running.

The server card shows the map the server is actually running: its name, whether it is `uploaded` or `bundled`, and its revision. That revision is the SHA-256 the lobby reported when you uploaded. `/map <name>` refuses a rejected package and keeps the current map.

## Admin password

- **Initial password.** The password starts as `FC_ADMIN_PASSWORD`, or `admin` if that is not set.
- **Changing it.** An admin can change it from Server Controls or with `/password <new>`. The server saves a SHA-256 hash of the new password to `FC_ADMIN_PASSWORD_FILE` (default `admin-password.sha256`), so it survives a restart.
- **Wrong guesses.** After five wrong passwords, the server stops checking `/login` on that connection. The player must reconnect to try again.

A local server with no lobby key (`FC_JOIN_KEY`) makes every player who connects from the same machine an admin.
