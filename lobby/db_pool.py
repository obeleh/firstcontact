"""Lightweight thread-safe PostgreSQL connection pool for the lobby service (#132)."""
from contextlib import contextmanager
from queue import Empty, Full, LifoQueue
from threading import Lock


class ConnectionPool:
    """Bounded LIFO pool of reusable DB-API / psycopg connections.

    Avoids opening a fresh TLS PostgreSQL connection on every HTTP request while
    staying zero-dependency and safe under concurrent ThreadingHTTPServer workers.
    """

    def __init__(self, factory, max_size=8):
        if max_size < 1:
            raise ValueError("max_size must be >= 1")
        self._factory = factory
        self._max_size = max_size
        self._idle = LifoQueue(maxsize=max_size)
        self._lock = Lock()
        self.created = 0
        self.reused = 0
        self.discarded = 0

    def _alive(self, conn):
        return conn is not None and not getattr(conn, "closed", False)

    def acquire(self):
        while True:
            try:
                conn = self._idle.get_nowait()
            except Empty:
                break
            if self._alive(conn):
                with self._lock:
                    self.reused += 1
                return conn
            with self._lock:
                self.discarded += 1
        conn = self._factory()
        with self._lock:
            self.created += 1
        return conn

    def release(self, conn, failed=False):
        if failed or not self._alive(conn):
            try:
                conn.close()
            except Exception:
                pass
            with self._lock:
                self.discarded += 1
            return
        try:
            self._idle.put_nowait(conn)
        except Full:
            try:
                conn.close()
            except Exception:
                pass
            with self._lock:
                self.discarded += 1

    @contextmanager
    def connection(self):
        conn = self.acquire()
        failed = False
        try:
            yield conn
            conn.commit()
        except Exception:
            failed = True
            try:
                conn.rollback()
            except Exception:
                pass
            raise
        finally:
            self.release(conn, failed=failed)

    @property
    def idle_count(self):
        return self._idle.qsize()

    def close_all(self):
        while True:
            try:
                conn = self._idle.get_nowait()
            except Empty:
                return
            try:
                conn.close()
            except Exception:
                pass
