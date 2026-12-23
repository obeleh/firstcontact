"""Public directory and Linux game-pod heartbeat companion."""
import hmac
import json
import os
import re
from pathlib import Path
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Lock, Thread
from urllib.request import Request, urlopen

GAME_VERSION = re.compile(r"(?:0|[1-9][0-9]{0,9})(?:[.](?:0|[1-9][0-9]{0,9})){2}")
TTL = 45
# Seats a server has when its heartbeat does not say, as servers before 20 seats.
DEFAULT_CAPACITY = 4
MAX_CAPACITY = 64
lock = Lock()
active = {}
# Private heartbeat metadata must never be serialized into /v1/servers.
permissions = {}


def admin_servers(email, uploads=True):
    if not email or (uploads and not os.getenv("FC_PACKAGES")):
        return {}
    with lock:
        return {address: level for address, (level, admins) in permissions.items()
                if address in active and active[address][0] > time.monotonic() and email.casefold() in admins}



downloads = {}
WEB = Path(__file__).parent / "web"
FILES = {
    "/": ("index.html", "text/html"),
    "/verify-email": ("index.html", "text/html"),
    "/web/style.css": ("style.css", "text/css"),
    "/web/lobby.js": ("lobby.js", "text/javascript"),
    "/web/range.jpg": ("range.jpg", "image/jpeg"),
}


def release_files(revision, release):
    tag = "preview-" + revision
    if release.get("tag_name") != tag or release.get("draft", True):
        return {}
    uploaded = {a["name"] for a in release["assets"] if a.get("state") == "uploaded" and a.get("size", 0) > 0}
    base = f"https://github.com/obeleh/firstcontact/releases/download/{tag}"
    return {
        platform: f"{base}/first-contact-{platform}.zip"
        for platform in ("macos-arm64", "macos-x64", "windows-x64")
        if f"first-contact-{platform}.zip" in uploaded
    }


def check_releases():
    # Keep GitHub off the browser and heartbeat paths. Rate-limit checks globally.
    checked = {}
    while True:
        with lock:
            revisions = {s["revision"] for expiry, s in active.values() if expiry > time.monotonic() and s["revision"]}
        for stale in set(checked) - revisions:
            checked.pop(stale)
            with lock:
                downloads.pop(stale, None)
        if not revisions:
            time.sleep(3)
            continue
        revision = min(revisions, key=lambda rev: checked.get(rev, 0))
        checked[revision] = time.monotonic()
        try:
            url = f"https://api.github.com/repos/obeleh/firstcontact/releases/tags/preview-{revision}"
            with urlopen(Request(url, headers={"User-Agent": "firstcontact-directory"}), timeout=8) as response:
                files = release_files(revision, json.load(response))
            with lock:
                downloads[revision] = files
        except (OSError, ValueError, KeyError) as error:
            if getattr(error, "code", None) == 404:
                with lock:
                    downloads.pop(revision, None)
            else:
                print("Release lookup failed", type(error).__name__, flush=True)
        time.sleep(90)


class LobbyHTTPServer(ThreadingHTTPServer):
    daemon_threads = True
    allow_reuse_address = True
    request_queue_size = 64


request_count = 0


def render_metrics():
    now = time.monotonic()
    with lock:
        live = [entry for expiry, entry in active.values() if expiry > now]
        total_requests = request_count
    servers_active = len(live)
    players_total = sum(entry.get("players", 0) for entry in live)
    idle_db = 0
    try:
        import accounts
        idle_db = accounts.pool.idle_count
    except Exception:
        pass
    lines = [
        "# HELP firstcontact_lobby_servers_active Currently announced live game servers",
        "# TYPE firstcontact_lobby_servers_active gauge",
        f"firstcontact_lobby_servers_active {servers_active}",
        "# HELP firstcontact_lobby_players_total Total players across live game servers",
        "# TYPE firstcontact_lobby_players_total gauge",
        f"firstcontact_lobby_players_total {players_total}",
        "# HELP firstcontact_lobby_requests_total Total HTTP GET requests served by the lobby",
        "# TYPE firstcontact_lobby_requests_total counter",
        f"firstcontact_lobby_requests_total {total_requests}",
        "# HELP firstcontact_lobby_db_pool_idle Idle PostgreSQL connections in the lobby pool",
        "# TYPE firstcontact_lobby_db_pool_idle gauge",
        f"firstcontact_lobby_db_pool_idle {idle_db}",
        "",
    ]
    return "\n".join(lines).encode("utf-8")


class Directory(BaseHTTPRequestHandler):
    def end_headers(self):
        self.send_header("Strict-Transport-Security", "max-age=31536000")
        self.send_header("Referrer-Policy", "no-referrer")
        super().end_headers()

    def setup(self):
        super().setup()
        self.connection.settimeout(5)

    def log_message(self, fmt, *args):
        # Keep authorization and request details out of logs.
        pass

    def do_GET(self):
        global request_count
        with lock:
            request_count += 1
        if self.path in ("/v1/me", "/v1/clans", "/v1/fixtures", "/v1/ladder") or self.path.startswith("/feedback/"):
            return accounts.handle(self, registry, admin_servers)
        path = self.path.partition("?")[0]
        if path == "/healthz":
            data = b'{"status":"ok"}'
            mime = "application/json"
        elif path == "/metrics":
            data = render_metrics()
            mime = "text/plain; version=0.0.4; charset=utf-8"
        elif path in FILES:
            name, mime = FILES[path]
            data = (WEB / name).read_bytes()
        elif path == "/v1/servers":
            with lock:
                servers = [
                    dict(entry, downloads=downloads.get(entry["revision"], {}))
                    for expiry, entry in active.values() if expiry > time.monotonic()
                ]
            data = json.dumps({"servers": servers}).encode()
            mime = "application/json"
        else:
            return self.send_error(404)
        self.send_response(200)
        self.send_header("Content-Type", mime + "; charset=utf-8")
        self.send_header("Content-Security-Policy", "default-src 'self'; frame-ancestors 'none'; base-uri 'none'; object-src 'none'")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        if self.path in ("/v1/map-package", "/v1/feedback", "/v1/feedback-code", "/v1/signup", "/v1/login", "/v1/verify", "/v1/logout", "/v1/nickname", "/v1/join", "/v1/clan", "/v1/fixture"):
            return accounts.handle(self, registry, admin_servers)
        if self.path != "/v1/announce":
            return self.send_error(404)
        auth = self.headers.get("Authorization", "").encode()
        for server in registry:
            if hmac.compare_digest(auth, ("Bearer " + server["token"]).encode()):
                break
        else:
            return self.send_error(401)
        length = self.headers.get("Content-Length")
        if self.headers.get("Transfer-Encoding") or length not in ("1", "2"):
            return self.send_error(400)
        capacity = self.headers.get("X-Game-Capacity", str(DEFAULT_CAPACITY))
        if not re.fullmatch("[1-9][0-9]?", capacity) or int(capacity) > MAX_CAPACITY:
            return self.send_error(400)
        count = self.rfile.read(int(length))
        if not re.fullmatch(rb"0|[1-9][0-9]?", count) or int(count) > int(capacity):
            return self.send_error(400)
        revision = self.headers.get("X-Game-Revision")
        if revision is not None and not re.fullmatch("[0-9a-f]{40}", revision):
            return self.send_error(400)
        version = self.headers.get("X-Game-Version")
        if version is not None and not GAME_VERSION.fullmatch(version):
            return self.send_error(400)
        name = server["name"]
        if self.headers.get("X-Game-Map") == "embassy" and name == "First Contact Range":
            name = "First Contact Embassy - Deathmatch"
        entry = dict(nicknames=self.headers.get("X-Player-Names") == "1", revision=revision, version=version, name=name, address=server["address"], players=int(count), capacity=int(capacity))
        level = self.headers.get("X-Game-Map", "range")
        admins = {v.strip().casefold() for v in self.headers.get("X-Map-Admins", "").split(",")
                  if "@" in v and level in ("range", "embassy", "castle")}
        with lock:
            permissions[entry["address"]] = (level, admins)
            active[entry["address"]] = (time.monotonic() + TTL, entry)
        self.send_response(204)
        self.end_headers()


def game_version_headers():
    path = os.getenv("FC_VERSION_FILE")
    if path:
        try:
            version = Path(path).read_text(encoding="ascii").strip()
            if GAME_VERSION.fullmatch(version):
                return {"X-Game-Version": version}
        except (OSError, UnicodeError):
            pass
    return {}


def server_capacity(path):
    """The seat count the game server published, or the old default."""
    try:
        capacity = int(Path(path).read_text(encoding="ascii")) if path else DEFAULT_CAPACITY
    except (OSError, ValueError):
        return DEFAULT_CAPACITY
    return capacity if 1 <= capacity <= MAX_CAPACITY else DEFAULT_CAPACITY


def announce():
    # The companion shares the game pod's network namespace. Never occupy a player slot.
    bots = int(os.environ.get("BOT_COUNT", "0"))
    # The game server rewrites this file when an admin adds or removes bots.
    bot_file = os.getenv("BOT_COUNT_FILE")
    # The game server writes its seat count here when it starts.
    capacity_file = os.getenv("CAPACITY_FILE")
    url = os.environ["LOBBY_URL"]
    headers = {"Authorization": "Bearer " + os.environ["ANNOUNCE_TOKEN"]}
    if admins := os.getenv("FC_MAP_ADMINS"):
        headers["X-Map-Admins"] = admins
    if os.environ.get("GAME_MAP") in ("embassy", "castle"):
        headers["X-Game-Map"] = os.environ["GAME_MAP"]
    if os.environ.get("PLAYER_NAMES") == "1":
        headers["X-Player-Names"] = "1"
    if revision := os.environ.get("GAME_REVISION"):
        headers["X-Game-Revision"] = revision
    while True:
        try:
            with open("/proc/net/tcp") as table:
                sockets = [row.split() for row in list(table)[1:]]
            states = [row[3] for row in sockets if row[1].endswith(":129A")]  # TCP 4762
            if "0A" in states:
                try:
                    bots = int(Path(bot_file).read_text(encoding="ascii")) if bot_file else bots
                except (OSError, ValueError):
                    pass
                capacity = server_capacity(capacity_file)
                count = str(min(states.count("01") + bots, capacity)).encode()
                seats = {"X-Game-Capacity": str(capacity)}
                with urlopen(Request(url, count, headers | seats | game_version_headers()), timeout=5) as response:
                    if response.status != 204:
                        print("Unexpected heartbeat status", response.status, flush=True)
        except OSError as error:
            print("Heartbeat failed", type(error).__name__, flush=True)
        time.sleep(10)


if __name__ == "__main__":
    if sys.argv[1:] == ["announce"]:
        announce()
    else:
        import accounts
        accounts.setup()
        registry = json.loads(os.environ["REGISTRY"])
        if not registry or any(len(server["token"]) < 32 for server in registry):
            raise ValueError("Configure a strong token per server")
        Thread(target=check_releases, daemon=True).start()
        LobbyHTTPServer(("0.0.0.0", 8080), Directory).serve_forever()
