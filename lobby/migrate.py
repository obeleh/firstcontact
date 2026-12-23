"""Numbered SQL migration runner for the lobby PostgreSQL schema (#132)."""
from pathlib import Path
import re

MIGRATIONS_DIR = Path(__file__).parent / "migrations"
FILE_RE = re.compile(r"^(\d+)_([a-z0-9_]+)\.sql$")

TRACKING_SCHEMA = """
CREATE TABLE IF NOT EXISTS schema_migrations(
    version integer PRIMARY KEY,
    name text NOT NULL,
    applied_at timestamptz NOT NULL DEFAULT now()
);
"""


def discover(directory=MIGRATIONS_DIR):
    found = []
    if not directory.is_dir():
        return found
    for path in sorted(directory.iterdir()):
        match = FILE_RE.match(path.name)
        if path.is_file() and match:
            found.append((int(match.group(1)), match.group(2), path))
    found.sort(key=lambda item: item[0])
    return found


def apply_migrations(conn, directory=MIGRATIONS_DIR):
    """Apply any unapplied numbered `.sql` migrations in ascending order."""
    conn.execute(TRACKING_SCHEMA)
    applied = {
        row[0] for row in conn.execute("SELECT version FROM schema_migrations").fetchall()
    }
    newly_applied = []
    for version, name, path in discover(directory):
        if version in applied:
            continue
        sql = path.read_text(encoding="utf-8")
        conn.execute(sql)
        conn.execute(
            "INSERT INTO schema_migrations(version, name) VALUES (%s, %s)",
            (version, name),
        )
        newly_applied.append(version)
    return newly_applied
