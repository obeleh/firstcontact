"""Unit tests for lobby connection pooling, SQL migrations, and metrics/healthz (#132, #127)."""
import json
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from urllib.request import urlopen

sys.path.insert(0, str(Path(__file__).parent))

import db_pool
import migrate
import service


class FakeCursor:
    def __init__(self, rows):
        self._rows = rows

    def fetchall(self):
        return list(self._rows)


class FakeConn:
    def __init__(self):
        self.closed = False
        self.commits = 0
        self.rollbacks = 0
        self.executed = []
        self.applied = []

    def execute(self, sql, params=None):
        self.executed.append((sql.strip(), params))
        if "SELECT version FROM schema_migrations" in sql:
            return FakeCursor([(v,) for v in self.applied])
        if "INSERT INTO schema_migrations" in sql and params:
            self.applied.append(params[0])
        return FakeCursor([])

    def commit(self):
        self.commits += 1

    def rollback(self):
        self.rollbacks += 1

    def close(self):
        self.closed = True


class HardeningTests(unittest.TestCase):
    def test_connection_pool_reuses_commits_rolls_back_and_discards_closed(self):
        created = []

        def factory():
            c = FakeConn()
            created.append(c)
            return c

        pool = db_pool.ConnectionPool(factory, max_size=2)

        with pool.connection() as c1:
            self.assertIs(c1, created[0])
        self.assertEqual(created[0].commits, 1)
        self.assertEqual(pool.idle_count, 1)

        # Second checkout reuses the pooled connection rather than opening a new one.
        with pool.connection() as c2:
            self.assertIs(c2, created[0])
        self.assertEqual(pool.created, 1)
        self.assertEqual(pool.reused, 1)

        # Exception triggers rollback and discards the connection.
        with self.assertRaises(RuntimeError):
            with pool.connection() as c3:
                self.assertIs(c3, created[0])
                raise RuntimeError("boom")
        self.assertEqual(created[0].rollbacks, 1)
        self.assertTrue(created[0].closed)
        self.assertEqual(pool.idle_count, 0)

        # Next checkout creates a fresh connection cleanly.
        with pool.connection() as c4:
            self.assertIs(c4, created[1])
        self.assertEqual(pool.created, 2)
        pool.close_all()
        self.assertEqual(pool.idle_count, 0)

    def test_migrations_apply_in_order_and_are_idempotent(self):
        with tempfile.TemporaryDirectory() as td:
            d = Path(td)
            (d / "002_second.sql").write_text("CREATE TABLE two(id int);")
            (d / "001_first.sql").write_text("CREATE TABLE one(id int);")
            (d / "notes.txt").write_text("ignored")
            conn = FakeConn()

            first_run = migrate.apply_migrations(conn, directory=d)
            self.assertEqual(first_run, [1, 2])
            second_run = migrate.apply_migrations(conn, directory=d)
            self.assertEqual(second_run, [])

        # Built-in migrations directory has 001_initial.sql.
        versions = [v for v, _, _ in migrate.discover()]
        self.assertIn(1, versions)

    def test_healthz_and_prometheus_metrics_endpoints(self):
        server = service.LobbyHTTPServer(("127.0.0.1", 0), service.Directory)
        port = server.server_address[1]
        t = threading.Thread(target=server.serve_forever, daemon=True)
        t.start()
        try:
            with urlopen(f"http://127.0.0.1:{port}/healthz", timeout=3) as r:
                self.assertEqual(r.status, 200)
                self.assertEqual(json.loads(r.read()), {"status": "ok"})
            with urlopen(f"http://127.0.0.1:{port}/metrics", timeout=3) as r:
                self.assertEqual(r.status, 200)
                body = r.read().decode("utf-8")
                self.assertIn("firstcontact_lobby_servers_active", body)
                self.assertIn("firstcontact_lobby_players_total", body)
                self.assertIn("firstcontact_lobby_requests_total", body)
                self.assertIn("firstcontact_lobby_db_pool_idle", body)
        finally:
            server.shutdown()
            server.server_close()


if __name__ == "__main__":
    unittest.main()
