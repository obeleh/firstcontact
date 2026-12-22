"""First Contact accounts. PostgreSQL transactions own link redemption and sessions."""
import hashlib
import json
import os
import secrets
import smtplib
import ssl
from email.message import EmailMessage
from http.cookies import SimpleCookie, CookieError
from threading import BoundedSemaphore, Thread
from urllib.parse import unquote, urlsplit

import psycopg
from argon2 import PasswordHasher
from argon2.exceptions import VerifyMismatchError
from email_validator import validate_email

ORIGIN = "https://firstcontact.kubemaster.com"
COOKIE = "__Host-firstcontact"
passwords = PasswordHasher(time_cost=3, memory_cost=32768, parallelism=1)
dummy = passwords.hash(secrets.token_hex(32))
workers = BoundedSemaphore(4)


def db():
    return psycopg.connect(connect_timeout=4, options="-c statement_timeout=5000")


def setup():
    with db() as conn:
        conn.execute("""
            CREATE TABLE IF NOT EXISTS players(
                email text PRIMARY KEY, password_hash text NOT NULL,
                verified_at timestamptz NOT NULL DEFAULT now());
            CREATE TABLE IF NOT EXISTS signups(
                digest bytea PRIMARY KEY, email text UNIQUE NOT NULL,
                created timestamptz NOT NULL DEFAULT now());
            CREATE TABLE IF NOT EXISTS sessions(
                digest bytea PRIMARY KEY, email text NOT NULL REFERENCES players(email) ON DELETE CASCADE,
                created timestamptz NOT NULL DEFAULT now());
            CREATE TABLE IF NOT EXISTS attempts(
                bucket bytea PRIMARY KEY, started timestamptz NOT NULL, hits integer NOT NULL);
        """)


def digest(value):
    return hashlib.sha256(value.encode()).digest()


def allowed(conn, key, limit, seconds):
    return conn.execute("""
        INSERT INTO attempts VALUES (%s,now(),1)
        ON CONFLICT (bucket) DO UPDATE SET
          hits=CASE WHEN attempts.started < now()-make_interval(secs=>%s) THEN 1 ELSE attempts.hits+1 END,
          started=CASE WHEN attempts.started < now()-make_interval(secs=>%s) THEN now() ELSE attempts.started END
        RETURNING hits <= %s
    """, (digest(key), seconds, seconds, limit)).fetchone()[0]


def send(email, token):
    try:
        smtp = urlsplit(os.environ["SIGNUP_SMTP_URL"])
        if smtp.scheme != "smtps" or not smtp.username or not smtp.password:
            raise ValueError("Invalid mail configuration")
        message = EmailMessage()
        message["From"] = "First Contact <" + os.environ["SIGNUP_EMAIL_FROM"] + ">"
        message["To"] = email
        message["Subject"] = "Verify your First Contact email"
        message.set_content(
            "Open this link to choose a password for First Contact. It expires in 30 minutes.\n\n"
            f"{ORIGIN}/verify-email#{token}\n\nIf you did not request this, ignore this email."
        )
        with smtplib.SMTP_SSL(smtp.hostname, smtp.port or 465, timeout=10,
                              context=ssl.create_default_context()) as mail:
            mail.login(unquote(smtp.username), unquote(smtp.password))
            mail.send_message(message)
    except Exception as error:
        print("Verification delivery failed", type(error).__name__, flush=True)
        with db() as conn:
            conn.execute("DELETE FROM signups WHERE digest=%s", (digest(token),))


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


def handle(request):
    if not workers.acquire(blocking=False):
        return respond(request, 429, {"error": "Please try again later."})
    try:
        route(request)
    except (ValueError, KeyError, TypeError, CookieError, RecursionError):
        respond(request, 400, {"error": "Check your email address and form fields."})
    except psycopg.Error as error:
        print("Account storage failed", type(error).__name__, flush=True)
        respond(request, 503, {"error": "Account service temporarily unavailable."})
    finally:
        workers.release()


def route(request):
    path = request.path
    cookie = SimpleCookie(request.headers.get("Cookie", "")).get(COOKIE)
    session = digest(cookie.value) if cookie else None
    if path == "/v1/me":
        row = None
        if session:
            with db() as conn:
                row = conn.execute("SELECT email FROM sessions WHERE digest=%s AND created>now()-interval '7 days'",
                                   (session,)).fetchone()
        return respond(request, 200, {"email": row[0] if row else None})
    # Some browsers redact Origin under a no-referrer policy. Only accept that
    # case when browser-controlled Fetch Metadata confirms the exact same origin.
    origin = request.headers.get("Origin")
    site = request.headers.get("Sec-Fetch-Site")
    if (origin != ORIGIN and not (origin in (None, "null") and site == "same-origin")) or site not in (None, "same-origin"):
        return respond(request, 403, {"error": "Open https://firstcontact.kubemaster.com/ directly in your browser and retry. We could not verify the request came from this page."})
    if request.headers.get_content_type() != "application/json":
        return respond(request, 415, {"error": "Reload the lobby and try again."})
    length = int(request.headers.get("Content-Length", "0"))
    if request.headers.get("Transfer-Encoding") or not 1 <= length <= 4096:
        return respond(request, 400, {"error": "Invalid request."})
    data = json.loads(request.rfile.read(length))
    if not isinstance(data, dict) or not all(isinstance(v, str) for v in data.values()):
        raise ValueError
    if path == "/v1/logout":
        with db() as conn:
            conn.execute("DELETE FROM sessions WHERE digest=%s", (session,))
        return respond(request, 204, cookie="")
    if path in ("/v1/signup", "/v1/login"):
        email = validate_email(data["email"], check_deliverability=False, allow_smtputf8=False).ascii_email.lower()
    # Traefik appends the immediate client at the right edge of X-Forwarded-For.
    ip = request.headers.get("X-Forwarded-For", request.client_address[0]).split(",")[-1].strip()
    with db() as conn:
        conn.execute("DELETE FROM attempts WHERE started < now()-interval '1 hour'")
        if not allowed(conn, "ip:"+ip, 24, 300):
            return respond(request, 429, {"error": "Too many attempts. Try later."})
        if path == "/v1/login" and not allowed(conn, "login:"+email, 10, 300):
            return respond(request, 429, {"error": "Too many attempts. Try later."})
    if path == "/v1/signup":
        if not os.getenv("SIGNUP_SMTP_URL") or not os.getenv("SIGNUP_EMAIL_FROM"):
            return respond(request, 503, {"error": "Email registration is not available yet."})
        token = secrets.token_urlsafe(32)
        with db() as conn:
            conn.execute("DELETE FROM signups WHERE created < now()-interval '30 minutes'")
            reserved = None
            if allowed(conn, "mail:"+email, 3, 3600) and allowed(conn, "mail-total", 60, 3600):
                reserved = conn.execute("""
                    INSERT INTO signups(digest,email)
                    SELECT %s,%s WHERE NOT EXISTS (SELECT 1 FROM players WHERE email=%s)
                    ON CONFLICT(email) DO UPDATE SET digest=excluded.digest, created=now()
                    WHERE signups.created < now()-interval '2 minutes' RETURNING 1
                """, (digest(token), email, email)).fetchone()
        if reserved:
            Thread(target=send, args=(email, token), daemon=True).start()
        return respond(request, 202, {})
    password = data["password"]
    if not 12 <= len(password) <= 128:
        return respond(request, 400, {"error": "Use 12 to 128 characters."})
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
            row = conn.execute("SELECT password_hash FROM players WHERE email=%s", (email,)).fetchone()
            try:
                passwords.verify(row[0] if row else dummy, password)
                if not row:
                    raise VerifyMismatchError
            except VerifyMismatchError:
                return respond(request, 401, {"error": "Incorrect email or password."})
        token = secrets.token_urlsafe(32)
        conn.execute("DELETE FROM sessions WHERE digest=%s OR created < now()-interval '7 days'", (session,))
        conn.execute("INSERT INTO sessions(digest,email) VALUES(%s,%s)", (digest(token), email))
    respond(request, 200, {"email": email}, token)
