"""Public directory and Linux game-pod heartbeat companion."""
import hmac
import json
import os
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Lock
from urllib.request import Request, urlopen

TTL = 45
lock = Lock()
active = {}


class Directory(BaseHTTPRequestHandler):
    def setup(self):
        super().setup()
        self.connection.settimeout(5)

    def log_message(self, fmt, *args):
        # Keep authorization and request details out of logs.
        pass

    def do_GET(self):
        if self.path not in ("/", "/v1/servers"):
            return self.send_error(404)
        with lock:
            servers = [entry for expiry, entry in active.values() if expiry > time.monotonic()]
        data = json.dumps({"servers": servers}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        if self.path != "/v1/announce":
            return self.send_error(404)
        auth = self.headers.get("Authorization", "").encode()
        for server in registry:
            if hmac.compare_digest(auth, ("Bearer " + server["token"]).encode()):
                break
        else:
            return self.send_error(401)
        if self.headers.get("Transfer-Encoding") or self.headers.get("Content-Length") not in ("1",):
            return self.send_error(400)
        count = self.rfile.read(1)
        if count not in (b"0", b"1", b"2", b"3", b"4"):
            return self.send_error(400)
        entry = dict(name=server["name"], address=server["address"], players=int(count), capacity=4)
        with lock:
            active[entry["address"]] = (time.monotonic() + TTL, entry)
        self.send_response(204)
        self.end_headers()


def announce():
    # The companion shares the game pod's network namespace. Never occupy a player slot.
    url = os.environ["LOBBY_URL"]
    headers = {"Authorization": "Bearer " + os.environ["ANNOUNCE_TOKEN"]}
    while True:
        try:
            with open("/proc/net/tcp") as table:
                sockets = [row.split() for row in list(table)[1:]]
            states = [row[3] for row in sockets if row[1].endswith(":129A")]  # TCP 4762
            if "0A" in states:
                with urlopen(Request(url, str(min(states.count("01"), 4)).encode(), headers), timeout=5) as response:
                    if response.status != 204:
                        print("Unexpected heartbeat status", response.status, flush=True)
        except OSError as error:
            print("Heartbeat failed", type(error).__name__, flush=True)
        time.sleep(10)


if __name__ == "__main__":
    if sys.argv[1:] == ["announce"]:
        announce()
    else:
        registry = json.loads(os.environ["REGISTRY"])
        if not registry or any(len(server["token"]) < 32 for server in registry):
            raise ValueError("Configure a strong token per server")
        ThreadingHTTPServer(("0.0.0.0", 8080), Directory).serve_forever()
