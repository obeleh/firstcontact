"""Integration check against an isolated PostgreSQL instance. Never opens SMTP."""
import base64
import io
from PIL import Image
import http.client
import zipfile
import json
import os
import queue
import secrets
import threading
import tempfile
from pathlib import Path
import unittest
from unittest.mock import patch

import accounts
import service


class Accounts(unittest.TestCase):
    def test_registration(self):
        accounts.setup()
        delivery = queue.Queue()
        service.accounts = accounts
        service.registry = [dict(name="Test", address="example.com:4762", token=secrets.token_hex(32))]
        server = service.ThreadingHTTPServer(("127.0.0.1", 0), service.Directory)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)

        def call(path, body=None, cookie="", origin=accounts.ORIGIN, site=None):
            conn = http.client.HTTPConnection(*server.server_address, timeout=5)
            conn.request("GET" if body is None else "POST", "/v1/" + path,
                         None if body is None else json.dumps(body),
                         {"Content-Type": "application/json", "Cookie": cookie, "Origin": origin,
                          **({"Sec-Fetch-Site": site} if site else {})})
            res = conn.getresponse()
            result = res.status, json.loads(res.read() or b"{}"), res.getheader("Set-Cookie", "")
            conn.close()
            return result

        address = secrets.token_hex(8) + "@example.com"
        password = secrets.token_urlsafe(24)
        with patch.dict(os.environ, SIGNUP_SMTP_URL="unused", SIGNUP_EMAIL_FROM="unused"), \
                patch.object(accounts, "send", lambda email, token: delivery.put(token)):
            self.assertEqual(call("signup", {"email": address}, origin="https://invalid.example")[0], 403)
            for site in (None, "cross-site", "same-site"):
                self.assertEqual(call("signup", {"email": address}, origin="null", site=site)[0], 403)
            self.assertEqual(call("signup", {"email": address}, origin="null", site="same-origin")[0], 202)
            token = delivery.get(timeout=3)
            self.assertEqual(call("login", {"email": address, "password": password})[0], 401)
            verify = {"token": token, "password": password}
            status, body, cookie = call("verify", verify)
            self.assertEqual((status, body), (200, {"email": address, "nickname": None}))
            self.assertTrue(all(attr in cookie for attr in ("Secure", "HttpOnly", "SameSite=Lax")))
            self.assertEqual(call("verify", verify)[0], 400)
            session = cookie.split(";")[0]
            self.assertEqual(call("me", cookie=session)[1]["email"], address)
            self.assertEqual(call("feedback-code", {})[0], 401)
            with patch.dict(os.environ, FC_GITHUB_ISSUES_TOKEN=""):
                self.assertEqual(call("feedback-code", {}, session)[0], 503)
            with patch.dict(os.environ, FC_GITHUB_ISSUES_TOKEN="test-only"), \
                    patch("feedback.HTTPSConnection") as github:
                code = call("feedback-code", {}, session)[1]["code"]
                self.assertRegex(code, r"^[a-hj-km-np-z2-9]{8}$")
                self.assertEqual(call("feedback-code", {}, session, "https://invalid.example")[0], 403)
                image = io.BytesIO()
                Image.new("RGB", (240, 150)).save(image, "JPEG")
                data = dict(code=code, map="Range", version="0.3.0", note="Fix @example wall",
                            jpeg=base64.b64encode(image.getvalue()).decode())
                expired = call("feedback-code", {}, session)[1]["code"]
                with accounts.db() as conn:
                    remaining = conn.execute("SELECT expires - now() FROM feedback_codes WHERE digest=%s", (accounts.digest(code),)).fetchone()[0]
                    self.assertAlmostEqual(remaining.total_seconds(), 86400, delta=60)
                    conn.execute("UPDATE feedback_codes SET expires=now() WHERE digest=%s", (accounts.digest(expired),))
                self.assertEqual(call("feedback", dict(data, code=expired))[0], 403)
                github.assert_not_called()
                response = github.return_value.getresponse.return_value
                response.status = 201
                response.read.return_value = b'{"number":42}'
                self.assertEqual(call("feedback", data)[:2], (201, {"number": 42}))
                self.assertEqual(call("feedback", data)[0], 403)
                github.return_value.request.assert_called_once()
                method, endpoint, payload, _ = github.return_value.request.call_args.args
                self.assertEqual((method, endpoint), ("POST", "/repos/obeleh/firstcontact/issues"))
                self.assertNotIn(address, payload)
                self.assertNotIn(code, payload)
                self.assertNotIn("@example", payload)
                path = json.loads(payload)["body"].split(accounts.ORIGIN)[1].rstrip(")")
                conn = http.client.HTTPConnection(*server.server_address, timeout=5)
                conn.request("GET", path)
                result = conn.getresponse()
                self.assertEqual(result.status, 200)
                self.assertEqual(Image.open(io.BytesIO(result.read())).size, (240, 150))
                conn.close()
            with tempfile.TemporaryDirectory() as root, patch.dict(os.environ, FC_PACKAGES=root):
                host = service.registry[0]["address"]
                def post(path, body, **headers):
                    conn = http.client.HTTPConnection(*server.server_address, timeout=5)
                    conn.request("POST", "/v1/" + path, body, headers)
                    response = conn.getresponse()
                    response.read()
                    conn.close()
                    return response.status

                def heartbeat(admins, level="embassy"):
                    return post("announce", b"0", Authorization="Bearer " + service.registry[0]["token"],
                                **{"X-Map-Admins": admins, "X-Game-Map": level})

                def upload(extra="assets/texture.png", target=host, origin=accounts.ORIGIN):
                    archive = io.BytesIO()
                    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
                        z.writestr("assets/maps/embassy.map.json", json.dumps(dict(
                            schema=2, id="embassy", solids=[], scenery=[], spawns=[dict(pos=[i, 0], yaw=0) for i in range(4)])))
                        z.writestr(extra, b"example")
                    return post("map-package", archive.getvalue(), Cookie=session, Origin=origin,
                                **{"X-Game-Server": target, "Content-Type": "application/zip"})

                self.assertEqual(heartbeat("other@example.com"), 204)
                self.assertEqual(upload(), 403)
                self.assertEqual(heartbeat("other@example.com," + address.upper()), 204)
                self.assertEqual(call("me", cookie=session)[1]["mapAdmin"], {host: "embassy"})
                self.assertNotIn(address.lower(), json.dumps(call("servers")[1]).lower())
                self.assertEqual(upload(target="another.example:4762"), 403)
                self.assertEqual(upload(origin="https://invalid.example"), 403)
                self.assertEqual(upload(), 201)
                selected, = Path(root).glob("*/embassy/current")
                before = selected.resolve()
                self.assertEqual((selected / "assets/texture.png").read_bytes(), b"example")
                for bad in ("assets/../escape.png", "/assets/file.png", "assets/file.exe"):
                    self.assertEqual(upload(bad), 400)
                    self.assertEqual(selected.resolve(), before)
                def raw_upload(level, **extra):
                    payload = dict(schema=2, id=level, solids=[], scenery=[], spawns=[dict(pos=[i, 0], yaw=0) for i in range(4)], **extra)
                    return post("map-package", json.dumps(payload).encode(), Cookie=session,
                                Origin=accounts.ORIGIN, **{"X-Game-Server": host, "Content-Type": "application/json"})

                self.assertEqual(heartbeat(address, "castle"), 204)
                self.assertEqual(raw_upload("embassy"), 400)
                self.assertEqual(raw_upload("castle", visual_scene="maps/missing.glb"), 400)
                self.assertEqual(raw_upload("castle", stations=[{}]), 400)
                self.assertEqual(raw_upload("castle"), 201)
                selected, = Path(root).glob("*/castle/current/assets/maps/castle.map.json")
                self.assertEqual(json.loads(selected.read_bytes())["id"], "castle")
                self.assertEqual(heartbeat(""), 204)
                self.assertEqual(raw_upload("castle"), 403)
                self.assertEqual(upload(), 403)
            nickname = "Test_" + secrets.token_hex(4)
            self.assertEqual(call("nickname", {"nickname": nickname})[0], 401)
            self.assertEqual(call("nickname", {"nickname": "P123"}, session)[0], 400)
            self.assertEqual(call("nickname", {"nickname": nickname}, session)[0], 200)
            self.assertEqual(call("me", cookie=session)[1]["nickname"], nickname)
            with accounts.db() as conn:
                with self.assertRaises(accounts.psycopg.errors.UniqueViolation):
                    conn.execute("INSERT INTO players(email,password_hash,nickname) VALUES (%s,'unused',%s)",
                                 ("other"+address, nickname.lower()))
                conn.rollback()
            status, joined, _ = call("join", {"address":"example.com:4762"}, session)
            self.assertEqual((status, joined["ticket"].count(".")), (200, 4))
            self.assertEqual(heartbeat(address), 204)
            payload = call("join", {"address":"example.com:4762"}, session)[1]["ticket"].rsplit(".", 1)[0]
            self.assertTrue(payload.endswith(".admin"))
            self.assertEqual(heartbeat(""), 204)
            self.assertEqual(call("logout", {}, session)[0], 204)
            self.assertIsNone(call("me", cookie=session)[1]["email"])
            self.assertEqual(call("login", {"email": address, "password": password})[0], 200)
            self.assertEqual(call("signup", {"email": address})[0], 202)
            self.assertTrue(delivery.empty())

    def test_clans(self):
        accounts.setup()
        service.accounts = accounts
        service.registry = []
        server = service.ThreadingHTTPServer(("127.0.0.1", 0), service.Directory)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)

        def call(path, body=None, cookie=""):
            conn = http.client.HTTPConnection(*server.server_address, timeout=5)
            conn.request("GET" if body is None else "POST", "/v1/" + path,
                         None if body is None else json.dumps(body),
                         {"Content-Type": "application/json", "Cookie": cookie, "Origin": accounts.ORIGIN})
            res = conn.getresponse()
            result = res.status, json.loads(res.read() or b"{}")
            conn.close()
            return result

        def player(nickname=True):
            email, token = secrets.token_hex(8) + "@example.com", secrets.token_urlsafe(32)
            name = "C_" + secrets.token_hex(6) if nickname else None
            with accounts.db() as conn:
                conn.execute("INSERT INTO players(email,password_hash,nickname) VALUES (%s,'unused',%s)", (email, name))
                conn.execute("INSERT INTO sessions(digest,email) VALUES (%s,%s)", (accounts.digest(token), email))
            return name, accounts.COOKIE + "=" + token

        def clan(cookie, action, **fields):
            return call("clan", dict(action=action, **fields), cookie)

        def roster(tag):
            entry, = [c for c in call("clans")[1]["clans"] if c["tag"] == tag]
            return [(m["nickname"], m["role"], m["canSchedule"]) for m in entry["members"]]

        (lead, a), (second, b), (third, c) = player(), player(), player()
        tag = secrets.token_hex(2).upper()
        name = "Clan " + tag
        self.assertEqual(clan("", "create", name=name, tag=tag)[0], 401)
        self.assertEqual(clan(player(nickname=False)[1], "create", name=name, tag=tag)[0], 400)
        self.assertEqual(clan(a, "create", name="x", tag=tag)[0], 400)
        status, body = clan(a, "create", name=name, tag=tag.lower())
        self.assertEqual((status, body["clan"]), (200, {"name": name, "tag": tag, "role": "leader", "canSchedule": True}))
        self.assertEqual(clan(b, "create", name=name.upper(), tag=secrets.token_hex(2))[0], 409)
        self.assertEqual(clan(b, "create", name="Other " + tag, tag=tag.lower())[0], 409)
        self.assertEqual(clan(a, "create", name="Other " + tag, tag=secrets.token_hex(2))[0], 409)

        # Only leaders and officers invite. An invitation is joined only once accepted.
        self.assertEqual(clan(b, "invite", nickname=third)[0], 409)
        self.assertEqual(clan(a, "invite", nickname="Missing_" + tag)[0], 404)
        self.assertEqual(clan(a, "invite", nickname=second.lower())[0], 200)
        self.assertEqual(call("me", cookie=b)[1]["clanInvites"], [{"name": name, "tag": tag}])
        self.assertEqual(roster(tag), [(lead, "leader", True)])
        self.assertEqual(clan(b, "accept", tag=tag)[0], 200)
        me = call("me", cookie=b)[1]
        self.assertEqual((me["clan"]["role"], me["clan"]["canSchedule"], me["clanInvites"]), ("member", False, []))
        self.assertEqual(clan(b, "accept", tag=tag)[0], 404)
        self.assertEqual(clan(b, "invite", nickname=third)[0], 403)
        self.assertEqual(clan(b, "promote", nickname=lead)[0], 403)
        self.assertEqual(clan(b, "remove", nickname=lead)[0], 403)

        # The leader appoints officers, who may invite and schedule but not outrank.
        self.assertEqual(clan(a, "promote", nickname=second)[0], 200)
        self.assertEqual(clan(b, "invite", nickname=third)[0], 200)
        self.assertEqual(clan(c, "decline", tag=tag)[0], 200)
        self.assertEqual(clan(c, "accept", tag=tag)[0], 404)
        self.assertEqual(clan(b, "invite", nickname=third)[0], 200)
        self.assertEqual(clan(c, "accept", tag=tag)[0], 200)
        self.assertEqual(roster(tag), [(lead, "leader", True), (second, "officer", True), (third, "member", False)])
        self.assertNotIn("@", json.dumps(call("clans")[1]))
        self.assertEqual(clan(b, "remove", nickname=lead)[0], 403)
        self.assertEqual(clan(b, "demote", nickname=third)[0], 403)
        self.assertEqual(clan(b, "remove", nickname=third)[0], 200)
        self.assertIsNone(call("me", cookie=c)[1]["clan"])

        # Leadership must pass on before the leader leaves; the last member disbands the clan.
        self.assertEqual(clan(a, "leave")[0], 409)
        self.assertEqual(clan(a, "transfer", nickname=second)[0], 200)
        self.assertEqual(roster(tag), [(second, "leader", True), (lead, "officer", True)])
        self.assertEqual(clan(a, "leave")[0], 200)
        self.assertEqual(clan(a, "leave")[0], 409)
        self.assertEqual(clan(b, "invite", nickname=lead)[0], 200)
        with accounts.db() as conn:
            conn.execute("UPDATE clan_invites SET created=now()-interval '8 days'")
        self.assertEqual(call("me", cookie=a)[1]["clanInvites"], [])
        self.assertEqual(clan(a, "accept", tag=tag)[0], 404)
        self.assertEqual(clan(b, "leave")[0], 200)
        self.assertNotIn(tag, [c["tag"] for c in call("clans")[1]["clans"]])
        self.assertEqual(clan(a, "create", name=name, tag=tag)[0], 200)

    def test_compiled_version_heartbeat(self):
        token = secrets.token_hex(32)
        server = service.ThreadingHTTPServer(("127.0.0.1", 0), service.Directory)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        registry = [dict(address="example.com:4762", name="Test", token=token)]

        def announce(headers):
            conn = http.client.HTTPConnection(*server.server_address, timeout=5)
            conn.request("POST", "/v1/announce", b"0", {"Authorization": "Bearer " + token,
                         "X-Game-Revision": "a"*40, **headers})
            response = conn.getresponse()
            response.read()
            conn.close()
            return response.status

        with tempfile.TemporaryDirectory() as tmp, patch.object(service, "registry", registry, create=True), \
                patch.object(service, "active", {}), patch.dict(os.environ, FC_VERSION_FILE=tmp+"/version"):
            path = Path(tmp, "version")
            for value in (None, "0.2.0", "1.0.1", "invalid"):
                if value:
                    path.write_text(value)
                self.assertEqual(announce(service.game_version_headers()), 204)
                entry = service.active["example.com:4762"][1]
                self.assertEqual(entry["version"], None if value == "invalid" else value)
                self.assertEqual(entry["revision"], "a"*40)
            self.assertEqual(announce({"X-Game-Version": "bad"}), 400)

    def test_exact_release(self):
        revision = "a"*40
        release = {"tag_name": "preview-"+revision, "draft": False,
                   "assets": [{"name": "first-contact-windows-x64.zip", "size": 1, "state": "uploaded"}]}
        self.assertEqual(list(service.release_files(revision, release)), ["windows-x64"])
        self.assertFalse(service.release_files("b"*40, release))


if __name__ == "__main__":
    unittest.main()
