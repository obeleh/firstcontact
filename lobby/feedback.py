"""Verified submissions. Only the lobby has GitHub credentials.

A feedback code is issued to a signed-in account and stays valid for 24 hours
until its first use. The first submission that presents it starts a one-hour
authorization (#550): every later report in that hour reuses the same code.
Each account may publish REPORTS_PER_HOUR reports in any rolling hour, counted
separately from code issuance. Failed submissions give their slot back.
"""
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
ALTER TABLE feedback_codes ADD COLUMN IF NOT EXISTS account text;
ALTER TABLE feedback_codes ADD COLUMN IF NOT EXISTS validated timestamptz;
CREATE TABLE IF NOT EXISTS feedback_reports(
    id text PRIMARY KEY, account text NOT NULL, created timestamptz NOT NULL DEFAULT now());
CREATE INDEX IF NOT EXISTS feedback_reports_recent ON feedback_reports(account, created);
"""
REPORTS_PER_HOUR = 25
TOKEN = "FC_GITHUB_ISSUES_TOKEN"


def issue_code(conn, account):
    code = "".join(secrets.choice("abcdefghjkmnpqrstuvwxyz23456789") for _ in range(8))
    conn.execute("DELETE FROM feedback_codes WHERE expires < now()")
    conn.execute("DELETE FROM feedback_reports WHERE created < now()-interval '1 hour'")
    conn.execute("INSERT INTO feedback_codes(digest,expires,account) VALUES (%s,now()+interval '24 hours',%s)",
                 (hashlib.sha256(code.encode()).digest(), account))
    return code


def authorize(conn, code):
    """The account a valid code speaks for, starting its hour on first use."""
    row = conn.execute("""
        UPDATE feedback_codes SET validated=COALESCE(validated, now()),
          expires=CASE WHEN validated IS NULL THEN now()+interval '1 hour' ELSE expires END
        WHERE digest=%s AND expires>now()
        RETURNING COALESCE(account, encode(digest, 'hex'))
    """, (hashlib.sha256(code.encode()).digest(),)).fetchone()
    return row and row[0]


def reserve(conn, account):
    """Hold one of the account's report slots, or return the seconds to wait."""
    conn.execute("SELECT pg_advisory_xact_lock(hashtext(%s))", ("feedback:" + account,))
    count, wait = conn.execute("""
        SELECT count(*), ceil(extract(epoch FROM min(created)+interval '1 hour'-now()))
        FROM feedback_reports WHERE account=%s AND created>now()-interval '1 hour'
    """, (account,)).fetchone()
    if count >= REPORTS_PER_HOUR:
        return None, max(int(wait), 1)
    slot = secrets.token_hex(16)
    conn.execute("INSERT INTO feedback_reports(id,account) VALUES (%s,%s)", (slot, account))
    return slot, 0


# An FC_SHOT pose: feet x,y,z in metres, then yaw and pitch in degrees (#784).
POSE = r"-?[0-9]{1,6}(?:\.[0-9]{1,3})?(?:,-?[0-9]{1,6}(?:\.[0-9]{1,3})?){4}"


def issue(note, level, version, url, where=None):
    """The GitHub issue for a report: where it was taken, the note quoted as
    plain text, and the annotated screenshot."""
    # Quote player input so markdown, mentions and task lists remain plain text.
    note = note.replace("@", "@\u200b").replace(chr(96), "'")
    place = f"\n\nTaken on **{level}** at `FC_SHOT={where}` (feet x,y,z, yaw, pitch)" if where else ""
    return {"title": "[Feedback] " + note[:100],
            "body": f"- [ ] Review player feedback for {level} · v{version}{place}\n\n"
                    + "    " + note + f"\n\n![Annotated gameplay screenshot]({url})"}


def create_issue(note, level, version, url, where=None):
    body = issue(note, level, version, url, where)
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
    # Older clients send no pose.
    where = data.get("where")
    if not (re.fullmatch("[a-z2-9]{8}", code) and re.fullmatch("[A-Za-z0-9_-]{1,48}", level)
            and (where is None or isinstance(where, str) and re.fullmatch(POSE, where))
            and re.fullmatch(r"[0-9]{1,10}(?:\.[0-9]{1,10}){2}", version)
            and isinstance(note, str) and 1 <= len(note) <= 240 and note.isprintable() and note.strip()):
        return reply(request, 400, {"error": "Invalid feedback."})
    with db() as conn:
        account = authorize(conn, code)
        if not account:
            return reply(request, 403, {"error": "Request a fresh feedback code.", "reauth": True})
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
        slot, wait = reserve(conn, account)
        if not slot:
            minutes = -(-wait // 60)
            return reply(request, 429, {"error": f"{REPORTS_PER_HOUR} reports per hour. Try again in "
                                                 f"{minutes} minute{'s' * (minutes != 1)}.",
                                        "retry": wait})
        key = secrets.token_hex(16)
        conn.execute("INSERT INTO feedback_images(id,jpeg) VALUES (%s,%s)", (key, clean.getvalue()))

    def release():
        with db() as conn:
            conn.execute("DELETE FROM feedback_images WHERE id=%s", (key,))
            conn.execute("DELETE FROM feedback_reports WHERE id=%s", (slot,))
    try:
        number = create_issue(note, level, version, f"{origin}/feedback/{key}.jpg", where)
    except (OSError, HTTPException, ValueError, KeyError):
        # The issue may exist, so keep the slot and image it would use.
        return reply(request, 502, {"error": "Check GitHub before retrying."})
    if not number:
        release()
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
