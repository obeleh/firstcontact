"""One-time verified submissions. Only the lobby has GitHub credentials."""
import base64
import hashlib
import io
import json
import os
import re
import secrets
from http.client import HTTPSConnection, HTTPException

from PIL import Image

SCHEMA = """
CREATE TABLE IF NOT EXISTS feedback_codes(
    digest bytea PRIMARY KEY, expires timestamptz NOT NULL);
CREATE TABLE IF NOT EXISTS feedback_images(
    id text PRIMARY KEY, jpeg bytea NOT NULL, created timestamptz NOT NULL DEFAULT now());
"""
TOKEN = "FC_GITHUB_ISSUES_TOKEN"


def issue_code(conn):
    code = "".join(secrets.choice("abcdefghjkmnpqrstuvwxyz23456789") for _ in range(8))
    conn.execute("DELETE FROM feedback_codes WHERE expires < now()")
    conn.execute("INSERT INTO feedback_codes VALUES (%s,now()+interval '24 hours')",
                 (hashlib.sha256(code.encode()).digest(),))
    return code


def create_issue(note, level, version, url):
    # Quote player input so markdown, mentions and task lists remain plain text.
    note = note.replace("@", "@\u200b").replace(chr(96), "'")
    body = {"title": "[Feedback] " + note[:100],
            "body": f"- [ ] Review player feedback for {level} · v{version}\n\n"
                    + "    " + note + f"\n\n![Annotated gameplay screenshot]({url})"}
    github = HTTPSConnection("api.github.com", timeout=12)
    try:
        github.request("POST", "/repos/obeleh/firstcontact/issues", json.dumps(body), {
            "Authorization": "Bearer " + os.environ[TOKEN], "User-Agent": "First-Contact-Lobby",
            "Content-Type": "application/json", "Accept": "application/vnd.github+json"})
        response = github.getresponse()
        if response.status != 201:
            return None
        return int(json.load(response)["number"])
    finally:
        github.close()


def submit(request, db, reply, origin):
    if not os.getenv(TOKEN):
        return reply(request, 503, {"error": "Feedback posting is disabled."})
    length = int(request.headers.get("Content-Length", "0"))
    if (request.headers.get_content_type() != "application/json" or request.headers.get("Transfer-Encoding")
            or not 1 <= length <= 4 * 1024**2):
        return reply(request, 400, {"error": "Invalid report size."})
    data = json.loads(request.rfile.read(length))
    code, level, version, note = (data[key] for key in ("code", "map", "version", "note"))
    if not (re.fullmatch("[a-z2-9]{8}", code) and re.fullmatch("[A-Za-z0-9_-]{1,48}", level)
            and re.fullmatch(r"[0-9]{1,10}(?:\.[0-9]{1,10}){2}", version)
            and isinstance(note, str) and 1 <= len(note) <= 240 and note.isprintable() and note.strip()):
        return reply(request, 400, {"error": "Invalid feedback."})
    with db() as conn:
        if not conn.execute("DELETE FROM feedback_codes WHERE digest=%s AND expires>now() RETURNING 1",
                            (hashlib.sha256(code.encode()).digest(),)).fetchone():
            return reply(request, 403, {"error": "Request a fresh feedback code."})
        # Decode and re-encode only JPEG pixels. Never serve arbitrary uploads or EXIF.
        try:
            raw = base64.b64decode(data["jpeg"], validate=True)
            with Image.open(io.BytesIO(raw), formats=["JPEG"]) as image:
                if image.width > 1920 or image.height > 1440:
                    raise ValueError
                clean = io.BytesIO()
                image.convert("RGB").save(clean, "JPEG", quality=90)
        except (OSError, ValueError, Image.DecompressionBombError):
            return reply(request, 400, {"error": "Invalid screenshot."})
        # Leave space for accounts and sessions in the shared database.
        if conn.execute("SELECT pg_total_relation_size('feedback_images')").fetchone()[0] >= 512 * 1024**2:
            return reply(request, 507, {"error": "Feedback storage is full. Save the image locally."})
        key = secrets.token_hex(16)
        conn.execute("INSERT INTO feedback_images(id,jpeg) VALUES (%s,%s)", (key, clean.getvalue()))
    try:
        number = create_issue(note, level, version, f"{origin}/feedback/{key}.jpg")
    except (OSError, HTTPException, ValueError, KeyError):
        return reply(request, 502, {"error": "Check GitHub before retrying."})
    if not number:
        with db() as conn:
            conn.execute("DELETE FROM feedback_images WHERE id=%s", (key,))
        return reply(request, 502, {"error": "GitHub rejected the issue."})
    return reply(request, 201, {"number": number})


def serve(request, db, key):
    with db() as conn:
        row = conn.execute("SELECT jpeg FROM feedback_images WHERE id=%s", (key,)).fetchone()
    if not row:
        return request.send_error(404)
    request.send_response(200)
    request.send_header("Content-Type", "image/jpeg")
    request.send_header("Content-Length", str(len(row[0])))
    request.send_header("X-Content-Type-Options", "nosniff")
    request.end_headers()
    request.wfile.write(row[0])
