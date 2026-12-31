"""First Contact accounts. PostgreSQL transactions own link redemption and sessions."""
import hashlib
import hmac
import re
import time
import json
import os
import secrets
import smtplib
import ssl
from email.message import EmailMessage
from http.cookies import SimpleCookie, CookieError
from threading import BoundedSemaphore, Thread
from urllib.parse import unquote, urlsplit

import clans
import db_pool
import feedback
import fixtures
import ladder
import migrate
import packages
import psycopg
from argon2 import PasswordHasher
from argon2.exceptions import VerifyMismatchError
from email_validator import validate_email

ORIGIN = "https://firstcontact.kubemaster.com"
COOKIE = "__Host-firstcontact"
passwords = PasswordHasher(time_cost=3, memory_cost=32768, parallelism=1)
dummy = passwords.hash(secrets.token_hex(32))
workers = BoundedSemaphore(4)

pool = db_pool.ConnectionPool(
    lambda: psycopg.connect(connect_timeout=4, options="-c statement_timeout=5000"),
    max_size=int(os.environ.get("FC_DB_POOL_SIZE", "8")),
)


def db():
    return pool.connection()


def setup():
    with db() as conn:
        migrate.apply_migrations(conn)
        conn.execute(feedback.SCHEMA)
        conn.execute(clans.SCHEMA)
        conn.execute(fixtures.SCHEMA)


def digest(value):
    return hashlib.sha256(value.encode()).digest()


# Code requests per account. Reports have their own hourly cap, in feedback.py (#550).
FEEDBACK_CODES_PER_HOUR = 25


def allowed(conn, key, limit, seconds):
    return conn.execute("""
        INSERT INTO attempts VALUES (%s,now(),1)
        ON CONFLICT (bucket) DO UPDATE SET
          hits=CASE WHEN attempts.started < now()-make_interval(secs=>%s) THEN 1 ELSE attempts.hits+1 END,
          started=CASE WHEN attempts.started < now()-make_interval(secs=>%s) THEN now() ELSE attempts.started END
        RETURNING hits <= %s
    """, (digest(key), seconds, seconds, limit)).fetchone()[0]


def mail(messages):
    smtp = urlsplit(os.environ["SIGNUP_SMTP_URL"])
    if smtp.scheme != "smtps" or not smtp.username or not smtp.password:
        raise ValueError("Invalid mail configuration")
    with smtplib.SMTP_SSL(smtp.hostname, smtp.port or 465, timeout=10,
                          context=ssl.create_default_context()) as connection:
        connection.login(unquote(smtp.username), unquote(smtp.password))
        for message in messages:
            message["From"] = "First Contact <" + os.environ["SIGNUP_EMAIL_FROM"] + ">"
            connection.send_message(message)


def invite(messages):
    try:
        mail(messages)
    except Exception as error:
        print("Calendar invitation delivery failed", type(error).__name__, flush=True)


def send(email, token, reset=False):
    try:
        message = EmailMessage()
        message["To"] = email
        page = "reset-password" if reset else "verify-email"
        message["Subject"] = "Reset your First Contact password" if reset else "Verify your First Contact email"
        message.set_content(
            "Open this link to choose a new password for First Contact. It expires in 30 minutes.\n\n"
            f"{ORIGIN}/{page}#{token}\n\nIf you did not request this, ignore this email."
        )
        mail([message])
    except Exception as error:
        print("Account email delivery failed", type(error).__name__, flush=True)
        with db() as conn:
            query = "DELETE FROM password_resets WHERE digest=%s" if reset else "DELETE FROM signups WHERE digest=%s"
            conn.execute(query, (digest(token),))


def respond(request, code, body=None, cookie=None):
    data = b"" if body is None else json.dumps(body).encode()
    request.send_response(code)
    request.send_header("Content-Type", "application/json")
    request.send_header("Cache-Control", "no-store")
    if cookie is not None:
        age = 604800 if cookie else 0
        request.send_header("Set-Cookie", f"{COOKIE}={cookie}; Secure; HttpOnly; SameSite=Lax; Path=/; Max-Age={age}")
    request.send_header("Content-Length", str(len(data)))
    request.end_headers()
    request.wfile.write(data)


def handle(request, registry, admin_servers, staged_for=lambda servers: {}):
    if not workers.acquire(blocking=False):
        return respond(request, 429, {"error": "Please try again later."})
    try:
        if request.path == "/v1/feedback":
            return feedback.submit(request, db, respond, ORIGIN)
        if match := re.fullmatch(r"/feedback/([0-9a-f]{32})[.]jpg", request.path):
            return feedback.serve(request, db, match[1])
        if request.path == "/v1/clans" and request.command == "GET":
            with db() as conn:
                return respond(request, 200, {"clans": clans.listing(conn)})
        if request.path == "/v1/fixtures" and request.command == "GET":
            with db() as conn:
                return respond(request, 200, {"fixtures": fixtures.listing(conn)})
        if request.path == "/v1/ladder" and request.command == "GET":
            with db() as conn:
                return respond(request, 200, {"ladder": ladder.table(conn), "initial": ladder.INITIAL, "k": ladder.K})
        route(request, registry, admin_servers, staged_for)
    except (ValueError, KeyError, TypeError, CookieError, RecursionError):
        respond(request, 400, {"error": "Check your email address and form fields."})
    except psycopg.Error as error:
        print("Account storage failed", type(error).__name__, flush=True)
        respond(request, 503, {"error": "Account service temporarily unavailable."})
    finally:
        workers.release()


def route(request, registry, admin_servers, staged_for=lambda servers: {}):
    path = request.path
    cookie = SimpleCookie(request.headers.get("Cookie", "")).get(COOKIE)
    session = digest(cookie.value) if cookie else None
    if path in ("/v1/me", "/v1/map-package"):
        row = None
        clan = {"clan": None, "clanInvites": []}
        if session:
            with db() as conn:
                row = conn.execute("SELECT email,nickname FROM sessions JOIN players USING(email) WHERE digest=%s AND created>now()-interval '7 days'",
                                   (session,)).fetchone()
                if row and path == "/v1/me":
                    clan = clans.mine(conn, row[0])
        allowed_maps = admin_servers(row[0] if row else None)
        if path == "/v1/me":
            return respond(request, 200, {"email": row[0] if row else None,
                                          "nickname": row[1] if row else None,
                                          "mapAdmin": allowed_maps,
                                          "mapPackages": staged_for(allowed_maps), **clan})
    # Some browsers redact Origin under a no-referrer policy. Only accept that
    # case when browser-controlled Fetch Metadata confirms the exact same origin.
    origin = request.headers.get("Origin")
    site = request.headers.get("Sec-Fetch-Site")
    if (origin != ORIGIN and not (origin in (None, "null") and site == "same-origin")) or site not in (None, "same-origin"):
        return respond(request, 403, {"error": "Open https://firstcontact.kubemaster.com/ directly in your browser and retry. We could not verify the request came from this page."})
    if path == "/v1/map-package":
        address = request.headers.get("X-Game-Server")
        if address not in allowed_maps:
            return respond(request, 403, {"error": "Server administrator access required."})
        server = next(s for s in registry if s["address"] == address)
        return packages.upload(request, server, allowed_maps[address], respond)
    if request.headers.get_content_type() != "application/json":
        return respond(request, 415, {"error": "Reload the lobby and try again."})
    length = int(request.headers.get("Content-Length", "0"))
    if request.headers.get("Transfer-Encoding") or not 1 <= length <= 4096:
        return respond(request, 400, {"error": "Invalid request."})
    data = json.loads(request.rfile.read(length))
    if not isinstance(data, dict) or not all(isinstance(v, str) for v in data.values()):
        raise ValueError
    if path in ("/v1/nickname", "/v1/join", "/v1/feedback-code", "/v1/clan", "/v1/fixture"):
        with db() as conn:
            row = conn.execute("""
                -- Lock the player before the session, matching password reset.
                SELECT email,nickname FROM players JOIN sessions USING(email)
                WHERE digest=%s AND created>now()-interval '7 days' FOR UPDATE OF players, sessions
            """, (session,)).fetchone()
            if not row:
                return respond(request, 401, {"error": "Sign in again to continue."})
            email, name = row
            status, outbox = 200, []
            if path == "/v1/feedback-code":
                if not os.getenv(feedback.TOKEN):
                    return respond(request, 503, {"error": "Feedback posting is disabled."})
                if not allowed(conn, "feedback:"+email, FEEDBACK_CODES_PER_HOUR, 3600):
                    return respond(request, 429, {"error": f"{FEEDBACK_CODES_PER_HOUR} feedback codes per hour. Try later."})
                code = feedback.issue_code(conn, email)
                # Store the code before the player can paste it (#550).
                conn.commit()
                return respond(request, 200, {"code": code})
            if path == "/v1/clan":
                status, result = clans.act(conn, email, name, data, allowed)
            elif path == "/v1/fixture":
                status, result, outbox = fixtures.act(conn, email, data, allowed)
            elif path == "/v1/nickname":
                name = data["nickname"].strip()
                if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{2,19}", name) or re.fullmatch(r"[Pp][0-9]+", name):
                    return respond(request, 400, {"error": "Use 3–20 letters, digits, underscores or hyphens. Guest IDs like P123 are reserved."})
                try:
                    conn.execute("UPDATE players SET nickname=%s WHERE email=%s", (name,email))
                except psycopg.errors.UniqueViolation:
                    conn.rollback()
                    return respond(request, 409, {"error": "That nickname is taken."})
                result = {"email": email, "nickname": name}
            else:
                server = next((s for s in registry if s["address"] == data["address"]), None)
                if not server or not name:
                    return respond(request, 400, {"error": "Choose a nickname and refresh the server list."})
                if not allowed(conn, "join:"+email, 24, 60):
                    return respond(request, 429, {"error": "Wait a minute before joining again."})
                payload = f"fc1.{name}.{int(time.time())+90}.{secrets.token_hex(16)}"
                # The server's announced admins may manage its bots in game.
                if server["address"] in admin_servers(email, uploads=False):
                    payload += ".admin"
                signature = hmac.new(server["token"].encode(), payload.encode(), "sha256").hexdigest()
                result = {"ticket": payload+"."+signature}
        # Invitations leave only after the fixture change is committed.
        if outbox:
            Thread(target=invite, args=(outbox,), daemon=True).start()
        return respond(request, status, result)
    if path == "/v1/logout":
        with db() as conn:
            conn.execute("DELETE FROM sessions WHERE digest=%s", (session,))
        return respond(request, 204, cookie="")
    if path in ("/v1/signup", "/v1/login", "/v1/forgot"):
        email = validate_email(data["email"], check_deliverability=False, allow_smtputf8=False).ascii_email.lower()
    # Traefik appends the immediate client at the right edge of X-Forwarded-For.
    ip = request.headers.get("X-Forwarded-For", request.client_address[0]).split(",")[-1].strip()
    with db() as conn:
        conn.execute("DELETE FROM attempts WHERE started < now()-interval '1 hour'")
        if not allowed(conn, "ip:"+ip, 24, 300):
            return respond(request, 429, {"error": "Too many attempts. Try later."})
        if path == "/v1/login" and not allowed(conn, "login:"+email, 10, 300):
            return respond(request, 429, {"error": "Too many attempts. Try later."})
    if path in ("/v1/signup", "/v1/forgot"):
        reset = path == "/v1/forgot"
        if not os.getenv("SIGNUP_SMTP_URL") or not os.getenv("SIGNUP_EMAIL_FROM"):
            return respond(request, 503, {"error": "Account email is temporarily unavailable."})
        token = secrets.token_urlsafe(32)
        with db() as conn:
            conn.execute("DELETE FROM signups WHERE created < now()-interval '30 minutes'")
            conn.execute("DELETE FROM password_resets WHERE created < now()-interval '30 minutes'")
            reserved = None
            if allowed(conn, ("reset:" if reset else "mail:")+email, 3, 3600) and allowed(conn, "mail-total", 60, 3600):
                if reset:
                    reserved = conn.execute("""
                        INSERT INTO password_resets(digest,email)
                        SELECT %s,email FROM players WHERE email=%s
                        ON CONFLICT(email) DO UPDATE SET digest=excluded.digest, created=now()
                        WHERE password_resets.created < now()-interval '2 minutes' RETURNING 1
                    """, (digest(token), email)).fetchone()
                else:
                    reserved = conn.execute("""
                        INSERT INTO signups(digest,email)
                        SELECT %s,%s WHERE NOT EXISTS (SELECT 1 FROM players WHERE email=%s)
                        ON CONFLICT(email) DO UPDATE SET digest=excluded.digest, created=now()
                        WHERE signups.created < now()-interval '2 minutes' RETURNING 1
                    """, (digest(token), email, email)).fetchone()
        if reserved:
            Thread(target=send, args=(email, token, reset), daemon=True).start()
        return respond(request, 202, {})
    password = data["password"]
    if not 12 <= len(password) <= 128:
        return respond(request, 400, {"error": "Use 12 to 128 characters."})
    if path == "/v1/reset":
        with db() as conn:
            row = conn.execute("""
                DELETE FROM password_resets WHERE digest=%s AND created > now()-interval '30 minutes'
                RETURNING email
            """, (digest(data["token"]),)).fetchone()
            if not row:
                return respond(request, 400, {"error": "Reset link invalid or expired. Request a new link."})
            email = row[0]
            conn.execute("UPDATE players SET password_hash=%s WHERE email=%s", (passwords.hash(password), email))
            conn.execute("DELETE FROM sessions WHERE email=%s", (email,))
            conn.execute("DELETE FROM attempts WHERE bucket=%s", (digest("login:"+email),))
        return respond(request, 204, cookie="")
    with db() as conn:
        if path == "/v1/verify":
            row = conn.execute("""
                DELETE FROM signups WHERE digest=%s AND created > now()-interval '30 minutes'
                RETURNING email
            """, (digest(data["token"]),)).fetchone()
            if not row:
                return respond(request, 400, {"error": "Verification link invalid or expired."})
            email = row[0]
            conn.execute("INSERT INTO players(email,password_hash) VALUES (%s,%s)", (email, passwords.hash(password)))
        else:
            # Hold through session creation so a concurrent reset revokes this login too.
            row = conn.execute("SELECT password_hash FROM players WHERE email=%s FOR SHARE", (email,)).fetchone()
            try:
                passwords.verify(row[0] if row else dummy, password)
                if not row:
                    raise VerifyMismatchError
            except VerifyMismatchError:
                return respond(request, 401, {"error": "Incorrect email or password."})
        nickname = conn.execute("SELECT nickname FROM players WHERE email=%s", (email,)).fetchone()[0]
        token = secrets.token_urlsafe(32)
        conn.execute("DELETE FROM sessions WHERE digest=%s OR created < now()-interval '7 days'", (session,))
        conn.execute("INSERT INTO sessions(digest,email) VALUES(%s,%s)", (digest(token), email))
    respond(request, 200, {"email": email, "nickname": nickname}, token)
