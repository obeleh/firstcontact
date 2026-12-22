"""Clan fixtures. Agreed times reach every member as one calendar event per fixture."""
import os
import secrets
from datetime import datetime, timedelta, timezone
from email.message import EmailMessage

import clans
import ladder

SCHEMA = """
    CREATE TABLE IF NOT EXISTS fixtures(
        id bigserial PRIMARY KEY, uid text UNIQUE NOT NULL,
        home bigint NOT NULL REFERENCES clans(id) ON DELETE CASCADE,
        away bigint NOT NULL REFERENCES clans(id) ON DELETE CASCADE CHECK (away <> home),
        status text NOT NULL CHECK (status IN ('proposed','agreed','declined','cancelled')),
        starts timestamptz, pending timestamptz, pending_by bigint,
        sequence integer NOT NULL DEFAULT 0,
        home_score integer, away_score integer, reported_by bigint,
        confirmed boolean NOT NULL DEFAULT false,
        created timestamptz NOT NULL DEFAULT now());
    ALTER TABLE fixtures ADD COLUMN IF NOT EXISTS ranked boolean NOT NULL DEFAULT true;
    ALTER TABLE fixtures ADD COLUMN IF NOT EXISTS disputed boolean NOT NULL DEFAULT false;
    ALTER TABLE fixtures ADD COLUMN IF NOT EXISTS reported_at timestamptz;
    ALTER TABLE fixtures ADD COLUMN IF NOT EXISTS confirmed_at timestamptz;
    ALTER TABLE fixtures ADD COLUMN IF NOT EXISTS forfeit_by bigint;
"""
HORIZON = timedelta(days=90)
LENGTH = timedelta(hours=1)
COLUMNS = f"""f.id, f.status, f.starts, f.pending, f.home_score, f.away_score, {ladder.COUNTED},
    h.name, h.tag, a.name, a.tag, p.tag, r.tag, f.ranked, f.disputed, x.tag"""
JOINS = """fixtures f JOIN clans h ON h.id=f.home JOIN clans a ON a.id=f.away
    LEFT JOIN clans p ON p.id=f.pending_by LEFT JOIN clans r ON r.id=f.reported_by
    LEFT JOIN clans x ON x.id=f.forfeit_by"""


def stamp(value):
    return value and value.astimezone(timezone.utc).isoformat().replace("+00:00", "Z")


def listing(conn):
    rows = conn.execute(f"""
        SELECT {COLUMNS} FROM {JOINS}
        WHERE coalesce(f.starts, f.pending, f.created) > now()-interval '30 days'
          OR (f.status='agreed' AND NOT {ladder.COUNTED})
        ORDER BY coalesce(f.starts, f.pending, f.created) LIMIT 200
    """).fetchall()
    changes = ladder.replay(conn)[2]
    return [{"id": row[0], "status": row[1], "starts": stamp(row[2]), "proposed": stamp(row[3]),
             "home": {"name": row[7], "tag": row[8]}, "away": {"name": row[9], "tag": row[10]},
             "proposedBy": row[11], "ranked": row[13],
             "result": None if row[4] is None and row[15] is None else {
                 "home": row[4], "away": row[5], "confirmed": row[6], "reportedBy": row[12],
                 "disputed": row[14], "forfeitBy": row[15], "ratingChange": changes.get(row[0])}}
            for row in rows]


def parse_time(value):
    when = datetime.fromisoformat(value)
    if when.tzinfo is None:
        raise ValueError
    when = when.astimezone(timezone.utc).replace(second=0, microsecond=0)
    now = datetime.now(timezone.utc)
    return when if now < when <= now + HORIZON else None


def fold(line):
    """RFC 5545 limits content lines to 75 octets. Every field here is ASCII."""
    return "\r\n ".join(line[i:i+74] for i in range(0, len(line), 74)) if len(line) > 75 else line


def invitations(conn, fixture, method):
    """One message per member of both clans, so no member sees another's address."""
    uid, home, away, starts, sequence, home_name, home_tag, away_name, away_tag = conn.execute("""
        SELECT f.uid, f.home, f.away, f.starts, f.sequence, h.name, h.tag, a.name, a.tag
        FROM fixtures f JOIN clans h ON h.id=f.home JOIN clans a ON a.id=f.away WHERE f.id=%s
    """, (fixture,)).fetchone()
    members = [row[0] for row in conn.execute(
        "SELECT email FROM clan_members WHERE clan IN (%s,%s) ORDER BY email", (home, away))]
    title = f"First Contact: {home_name} [{home_tag}] vs {away_name} [{away_tag}]"
    utc = "%Y%m%dT%H%M%SZ"
    organizer = os.getenv("SIGNUP_EMAIL_FROM", "lobby@firstcontact.kubemaster.com")
    messages = []
    for email in members:
        event = "\r\n".join(fold(line) for line in [
            "BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//First Contact//Clan fixtures//EN", "METHOD:" + method,
            "BEGIN:VEVENT", f"UID:{uid}@firstcontact.kubemaster.com", f"SEQUENCE:{sequence}",
            "DTSTAMP:" + datetime.now(timezone.utc).strftime(utc),
            "DTSTART:" + starts.astimezone(timezone.utc).strftime(utc),
            "DTEND:" + (starts + LENGTH).astimezone(timezone.utc).strftime(utc),
            "SUMMARY:" + title, "LOCATION:https://firstcontact.kubemaster.com/",
            "STATUS:" + ("CANCELLED" if method == "CANCEL" else "CONFIRMED"),
            f"ORGANIZER;CN=First Contact:mailto:{organizer}",
            f"ATTENDEE;ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION:mailto:{email}",
            "END:VEVENT", "END:VCALENDAR", ""])
        message = EmailMessage()
        message["To"] = email
        message["Subject"] = ("Cancelled: " if method == "CANCEL" else "Updated: " if sequence else "") + title
        message.set_content(
            ("This clan match was cancelled." if method == "CANCEL" else
             "Your clan match is agreed. The attached invitation adds it to your calendar.") +
            "\n\nSee all fixtures at https://firstcontact.kubemaster.com/\n")
        message.add_attachment(event, subtype="calendar", params={"method": method}, filename="invite.ics")
        messages.append(message)
    return messages


def act(conn, email, data, allowed):
    """Apply one fixture action for a clan scheduler. Returns (status, body, messages)."""
    member = clans.mine(conn, email)["clan"]
    if not member or not member["canSchedule"]:
        return 403, {"error": "Only clan leaders and officers can schedule matches."}, []
    mine = conn.execute("SELECT clan FROM clan_members WHERE email=%s", (email,)).fetchone()[0]
    action = data["action"]
    if action == "propose":
        opponent = conn.execute("SELECT id FROM clans WHERE lower(tag)=lower(%s)", (data["opponent"].strip(),)).fetchone()
        if not opponent or opponent[0] == mine:
            return 404, {"error": "Choose another clan by its tag."}, []
        when = parse_time(data["starts"])
        if not when:
            return 400, {"error": "Choose a start time within the next 90 days."}, []
        if not allowed(conn, "fixture:"+email, 20, 3600):
            return 429, {"error": "Twenty proposals per hour. Try later."}, []
        conn.execute("""
            INSERT INTO fixtures(uid,home,away,status,pending,pending_by,ranked)
            VALUES (%s,%s,%s,'proposed',%s,%s,%s)
        """, (secrets.token_hex(16), mine, opponent[0], when, mine, data.get("friendly") != "1"))
        return 200, {"fixtures": listing(conn)}, []
    row = conn.execute(f"""
        SELECT f.id, f.status, f.starts, f.pending, f.pending_by, f.reported_by, {ladder.COUNTED},
          f.home_score, f.away_score FROM fixtures f
        WHERE f.id=%s AND %s IN (f.home, f.away) FOR UPDATE
    """, (int(data["id"]), mine)).fetchone()
    if not row:
        return 404, {"error": "That fixture does not involve your clan."}, []
    fixture, status, starts, pending, pending_by, reported_by, confirmed, *reported = row
    messages = []
    if status not in ("proposed", "agreed"):
        return 409, {"error": "That fixture is closed."}, []
    if action in ("accept", "decline"):
        if not pending or pending_by == mine:
            return 409, {"error": "Wait for the other clan to answer."}, []
        if action == "accept":
            if pending <= datetime.now(timezone.utc):
                return 409, {"error": "That time has passed. Propose a new one."}, []
            conn.execute("""
                UPDATE fixtures SET starts=pending, pending=NULL, pending_by=NULL, status='agreed',
                  sequence=sequence+(starts IS NOT NULL)::int WHERE id=%s
            """, (fixture,))
            messages = invitations(conn, fixture, "REQUEST")
        else:
            conn.execute("""
                UPDATE fixtures SET pending=NULL, pending_by=NULL,
                  status=CASE WHEN starts IS NULL THEN 'declined' ELSE status END WHERE id=%s
            """, (fixture,))
    elif action == "reschedule":
        when = parse_time(data["starts"])
        if not when:
            return 400, {"error": "Choose a start time within the next 90 days."}, []
        if reported_by:
            return 409, {"error": "A result was already reported."}, []
        conn.execute("UPDATE fixtures SET pending=%s, pending_by=%s WHERE id=%s", (when, mine, fixture))
    elif action == "cancel":
        if confirmed or reported_by:
            return 409, {"error": "A result was already reported."}, []
        conn.execute("""
            UPDATE fixtures SET status='cancelled', pending=NULL, pending_by=NULL,
              sequence=sequence+(starts IS NOT NULL)::int WHERE id=%s
        """, (fixture,))
        if starts:
            messages = invitations(conn, fixture, "CANCEL")
    elif action == "report":
        if status != "agreed" or starts > datetime.now(timezone.utc):
            return 409, {"error": "Report the score after the agreed start time."}, []
        if confirmed:
            return 409, {"error": "The result is already confirmed."}, []
        scores = int(data["home"]), int(data["away"])
        if not all(0 <= score <= 999 for score in scores):
            return 400, {"error": "Scores must be 0 to 999."}, []
        if reported_by and reported_by != mine and list(scores) == reported:
            conn.execute("UPDATE fixtures SET confirmed=true, confirmed_at=now(), disputed=false WHERE id=%s", (fixture,))
        else:
            # A different score from the other clan disputes the report until one side confirms.
            conn.execute("""
                UPDATE fixtures SET home_score=%s, away_score=%s, reported_by=%s, reported_at=now(),
                  disputed=disputed OR (reported_by IS NOT NULL AND reported_by<>%s),
                  pending=NULL, pending_by=NULL WHERE id=%s
            """, (*scores, mine, mine, fixture))
    elif action == "confirm":
        if confirmed or not reported_by or reported_by == mine:
            return 409, {"error": "Only the other clan can confirm a reported score."}, []
        conn.execute("UPDATE fixtures SET confirmed=true, confirmed_at=now(), disputed=false WHERE id=%s", (fixture,))
    elif action == "forfeit":
        if status != "agreed" or confirmed:
            return 409, {"error": "Only an agreed match without a counted result can be forfeited."}, []
        conn.execute("""
            UPDATE fixtures SET forfeit_by=%s, confirmed=true, confirmed_at=now(), disputed=false,
              home_score=NULL, away_score=NULL, reported_by=NULL, pending=NULL, pending_by=NULL WHERE id=%s
        """, (mine, fixture))
    else:
        return 400, {"error": "Unknown fixture action."}, []
    return 200, {"fixtures": listing(conn)}, messages
