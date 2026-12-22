"""Persistent clans. Membership belongs to the account, never to a match side."""
import re

import psycopg

SCHEMA = """
    CREATE TABLE IF NOT EXISTS clans(
        id bigserial PRIMARY KEY, name text NOT NULL, tag text NOT NULL,
        created timestamptz NOT NULL DEFAULT now());
    CREATE UNIQUE INDEX IF NOT EXISTS clan_names ON clans(lower(name));
    CREATE UNIQUE INDEX IF NOT EXISTS clan_tags ON clans(lower(tag));
    CREATE TABLE IF NOT EXISTS clan_members(
        email text PRIMARY KEY REFERENCES players(email) ON DELETE CASCADE,
        clan bigint NOT NULL REFERENCES clans(id) ON DELETE CASCADE,
        role text NOT NULL CHECK (role IN ('leader','officer','member')),
        joined timestamptz NOT NULL DEFAULT now());
    CREATE UNIQUE INDEX IF NOT EXISTS clan_leaders ON clan_members(clan) WHERE role='leader';
    CREATE TABLE IF NOT EXISTS clan_invites(
        clan bigint NOT NULL REFERENCES clans(id) ON DELETE CASCADE,
        email text NOT NULL REFERENCES players(email) ON DELETE CASCADE,
        created timestamptz NOT NULL DEFAULT now(),
        PRIMARY KEY (clan, email));
"""
LIMIT = 32
RANK = {"member": 0, "officer": 1, "leader": 2}
NAME = re.compile(r"[A-Za-z0-9](?:[A-Za-z0-9 _-]{1,22})[A-Za-z0-9]")
TAG = re.compile(r"[A-Za-z0-9]{2,5}")


def can_schedule(role):
    return RANK[role] >= RANK["officer"]


def listing(conn):
    clans = {}
    for clan, name, tag, nickname, role in conn.execute("""
        SELECT c.id, c.name, c.tag, p.nickname, m.role FROM clans c
        JOIN clan_members m ON m.clan=c.id JOIN players p USING(email)
        ORDER BY lower(c.name), CASE m.role WHEN 'leader' THEN 0 WHEN 'officer' THEN 1 ELSE 2 END, m.joined
    """):
        entry = clans.setdefault(clan, {"name": name, "tag": tag, "members": []})
        entry["members"].append({"nickname": nickname, "role": role, "canSchedule": can_schedule(role)})
    return list(clans.values())


def mine(conn, email):
    row = conn.execute("""
        SELECT c.name, c.tag, m.role FROM clan_members m JOIN clans c ON c.id=m.clan WHERE m.email=%s
    """, (email,)).fetchone()
    invites = conn.execute("""
        SELECT c.name, c.tag FROM clan_invites i JOIN clans c ON c.id=i.clan
        WHERE i.email=%s AND i.created > now()-interval '7 days' ORDER BY i.created
    """, (email,)).fetchall()
    return {"clan": row and {"name": row[0], "tag": row[1], "role": row[2], "canSchedule": can_schedule(row[2])},
            "clanInvites": [{"name": name, "tag": tag} for name, tag in invites]}


def act(conn, email, nickname, data, allowed):
    """Apply one clan action. The caller holds the actor's player row lock. Returns (status, body)."""
    if not nickname:
        return 400, {"error": "Choose a nickname before joining a clan."}
    action = data["action"]
    member = conn.execute("SELECT clan, role FROM clan_members WHERE email=%s", (email,)).fetchone()
    if action == "create":
        name, tag = " ".join(data["name"].split()), data["tag"].strip()
        if not NAME.fullmatch(name) or not TAG.fullmatch(tag):
            return 400, {"error": "Use a 3–24 character name and a 2–5 letter or digit tag."}
        if member:
            return 409, {"error": "Leave your current clan first."}
        if not allowed(conn, "clan:"+email, 3, 86400):
            return 429, {"error": "Three new clans per day. Try later."}
        try:
            clan = conn.execute("INSERT INTO clans(name,tag) VALUES (%s,%s) RETURNING id",
                                (name, tag.upper())).fetchone()[0]
        except psycopg.errors.UniqueViolation:
            conn.rollback()
            return 409, {"error": "That clan name or tag is taken."}
        conn.execute("INSERT INTO clan_members(email,clan,role) VALUES (%s,%s,'leader')", (email, clan))
        conn.execute("DELETE FROM clan_invites WHERE email=%s", (email,))
        return 200, mine(conn, email)
    if action in ("accept", "decline"):
        row = conn.execute("""
            SELECT i.clan FROM clan_invites i JOIN clans c ON c.id=i.clan
            WHERE i.email=%s AND lower(c.tag)=lower(%s) AND i.created > now()-interval '7 days'
            FOR UPDATE OF c
        """, (email, data["tag"])).fetchone()
        if not row:
            return 404, {"error": "That invitation has expired or was withdrawn."}
        if action == "accept":
            if member:
                return 409, {"error": "Leave your current clan first."}
            if conn.execute("SELECT count(*) FROM clan_members WHERE clan=%s", row).fetchone()[0] >= LIMIT:
                return 409, {"error": f"That clan already has {LIMIT} members."}
            conn.execute("INSERT INTO clan_members(email,clan,role) VALUES (%s,%s,'member')", (email, row[0]))
            conn.execute("DELETE FROM clan_invites WHERE email=%s", (email,))
        else:
            conn.execute("DELETE FROM clan_invites WHERE email=%s AND clan=%s", (email, row[0]))
        return 200, mine(conn, email)
    if not member:
        return 409, {"error": "You are not in a clan."}
    clan = member[0]
    # Every roster change locks the clan row, so rank checks see a stable roster.
    conn.execute("SELECT 1 FROM clans WHERE id=%s FOR UPDATE", (clan,))
    member = conn.execute("SELECT role FROM clan_members WHERE email=%s AND clan=%s", (email, clan)).fetchone()
    if not member:
        return 409, {"error": "You are no longer in that clan."}
    role = member[0]
    if action == "leave":
        others = conn.execute("SELECT count(*) FROM clan_members WHERE clan=%s AND email<>%s", (clan, email)).fetchone()[0]
        if role == "leader" and others:
            return 409, {"error": "Make another member leader before you leave."}
        if others:
            conn.execute("DELETE FROM clan_members WHERE email=%s", (email,))
        else:
            conn.execute("DELETE FROM clans WHERE id=%s", (clan,))
        return 200, mine(conn, email)
    if action not in ("invite", "remove", "promote", "demote", "transfer"):
        return 400, {"error": "Unknown clan action."}
    target = conn.execute("SELECT email FROM players WHERE lower(nickname)=lower(%s)", (data["nickname"].strip(),)).fetchone()
    if not target or target[0] == email:
        return 404, {"error": "No other player has that nickname."}
    target = target[0]
    if action == "invite":
        if not can_schedule(role):
            return 403, {"error": "Only the leader and officers can invite players."}
        if not allowed(conn, "invite:"+email, 30, 3600):
            return 429, {"error": "Thirty invitations per hour. Try later."}
        if conn.execute("SELECT 1 FROM clan_members WHERE email=%s", (target,)).fetchone():
            return 409, {"error": "That player is already in a clan."}
        conn.execute("""
            INSERT INTO clan_invites(clan,email) VALUES (%s,%s)
            ON CONFLICT (clan,email) DO UPDATE SET created=now()
        """, (clan, target))
        return 200, mine(conn, email)
    other = conn.execute("SELECT role FROM clan_members WHERE email=%s AND clan=%s", (target, clan)).fetchone()
    if not other:
        return 404, {"error": "That player is not in your clan."}
    other = other[0]
    if action == "remove":
        if RANK[role] <= RANK[other] or not can_schedule(role):
            return 403, {"error": "You can only remove members ranked below you."}
        conn.execute("DELETE FROM clan_members WHERE email=%s", (target,))
    elif role != "leader":
        return 403, {"error": "Only the leader can change ranks."}
    elif action == "transfer":
        conn.execute("UPDATE clan_members SET role='officer' WHERE email=%s", (email,))
        conn.execute("UPDATE clan_members SET role='leader' WHERE email=%s", (target,))
    else:
        conn.execute("UPDATE clan_members SET role=%s WHERE email=%s",
                     ("officer" if action == "promote" else "member", target))
    return 200, mine(conn, email)
