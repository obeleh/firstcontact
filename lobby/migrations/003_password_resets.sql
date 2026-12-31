CREATE TABLE password_resets(
    digest bytea PRIMARY KEY,
    email text UNIQUE NOT NULL REFERENCES players(email) ON DELETE CASCADE,
    created timestamptz NOT NULL DEFAULT now()
);
