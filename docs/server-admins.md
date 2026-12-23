# Server admins

A player gets admin rights on a game server in one of two ways:

- **Lobby account.** The server's private admin list contains the player's email address. The player signs in on the website and joins from there.
- **Admin password.** The player presses **F5** and enters the password, or runs `/login <password>`.

Admin rights unlock **Server Controls** (F5), where an admin can control the match, add and remove bots, switch maps, kick players and change the password.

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

## Admin password

- **Initial password.** The password starts as `FC_ADMIN_PASSWORD`, or `admin` if that is not set.
- **Changing it.** An admin can change it from Server Controls or with `/password <new>`. The server saves a SHA-256 hash of the new password to `FC_ADMIN_PASSWORD_FILE` (default `admin-password.sha256`), so it survives a restart.
- **Wrong guesses.** After five wrong passwords, the server stops checking `/login` on that connection. The player must reconnect to try again.

A local server with no lobby key (`FC_JOIN_KEY`) makes every player who connects from the same machine an admin.
