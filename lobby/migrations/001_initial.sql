-- Baseline First Contact lobby schema (idempotent for existing deployments).
-- Account tables only: feedback.py, clans.py and fixtures.py own their tables.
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
