-- Baseline First Contact lobby schema (idempotent for existing deployments).
CREATE TABLE IF NOT EXISTS players(
    email text PRIMARY KEY,
    password_hash text NOT NULL,
    verified_at timestamptz NOT NULL DEFAULT now()
);
ALTER TABLE players ADD COLUMN IF NOT EXISTS nickname text;
CREATE UNIQUE INDEX IF NOT EXISTS player_nicknames ON players(lower(nickname));

CREATE TABLE IF NOT EXISTS signups(
    digest bytea PRIMARY KEY,
    email text UNIQUE NOT NULL,
    created timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS sessions(
    digest bytea PRIMARY KEY,
    email text NOT NULL REFERENCES players(email) ON DELETE CASCADE,
    created timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS attempts(
    bucket bytea PRIMARY KEY,
    started timestamptz NOT NULL,
    hits integer NOT NULL
);

CREATE TABLE IF NOT EXISTS feedback_codes(
    digest bytea PRIMARY KEY,
    email text NOT NULL,
    created timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS feedback_images(
    id text PRIMARY KEY,
    data bytea NOT NULL,
    created timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS clans(
    tag text PRIMARY KEY,
    name text NOT NULL UNIQUE,
    founder text NOT NULL REFERENCES players(email) ON DELETE CASCADE,
    created timestamptz NOT NULL DEFAULT now(),
    elo integer NOT NULL DEFAULT 1000
);

CREATE TABLE IF NOT EXISTS clan_members(
    email text PRIMARY KEY REFERENCES players(email) ON DELETE CASCADE,
    tag text NOT NULL REFERENCES clans(tag) ON DELETE CASCADE,
    role text NOT NULL,
    joined timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS clan_invites(
    id text PRIMARY KEY,
    tag text NOT NULL REFERENCES clans(tag) ON DELETE CASCADE,
    email text NOT NULL REFERENCES players(email) ON DELETE CASCADE,
    invited_by text NOT NULL REFERENCES players(email) ON DELETE CASCADE,
    created timestamptz NOT NULL DEFAULT now(),
    UNIQUE(tag, email)
);

CREATE TABLE IF NOT EXISTS fixtures(
    id text PRIMARY KEY,
    challenger text NOT NULL REFERENCES clans(tag) ON DELETE CASCADE,
    opponent text NOT NULL REFERENCES clans(tag) ON DELETE CASCADE,
    starts_at timestamptz NOT NULL,
    map text NOT NULL,
    status text NOT NULL DEFAULT 'proposed',
    winner text REFERENCES clans(tag) ON DELETE SET NULL,
    created timestamptz NOT NULL DEFAULT now()
);
