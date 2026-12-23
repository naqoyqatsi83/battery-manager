"""What happened to which battery: SQLite, and the logic that turns packets into sessions (battery in .. battery out)."""
import sqlite3
import threading

from cm2016 import CHOSEN

SCHEMA = """
CREATE TABLE IF NOT EXISTS battery(no INTEGER PRIMARY KEY, type TEXT NOT NULL DEFAULT 'AA', rated INTEGER, name TEXT NOT NULL DEFAULT '',
  retired INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS session(id INTEGER PRIMARY KEY, slot TEXT NOT NULL, battery INTEGER REFERENCES battery(no), started REAL NOT NULL,
  seen REAL NOT NULL, ended REAL, chemistry TEXT, program TEXT, mode TEXT, minutes INTEGER, charged REAL NOT NULL DEFAULT 0,
  discharged REAL NOT NULL DEFAULT 0, capacity REAL, error INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS sample(session INTEGER NOT NULL REFERENCES session(id), t REAL NOT NULL, v REAL, a REAL, charged REAL,
  discharged REAL, mode TEXT);
CREATE INDEX IF NOT EXISTS sample_session ON sample(session, t);
"""
EVERY = 5            # seconds between samples at most ...
AT_LEAST = 60        # ... and at least one this often, also when nothing changes
RESUME = 600         # the program was off for less than this: probably the same battery


class Store:
    def __init__(self, path):
        self.lock = threading.RLock()
        self.db = sqlite3.connect(path, check_same_thread=False)
        self.db.row_factory = sqlite3.Row
        self.db.executescript(SCHEMA)
        self.db.commit()
        self.open = {}           # slot -> session row as a dict
        self.last = {}           # slot -> last stored sample
        for r in self.rows("SELECT * FROM session WHERE ended IS NULL"):
            self.open[r["slot"]] = r

    def rows(self, sql, *args):
        with self.lock:
            return [dict(r) for r in self.db.execute(sql, args)]

    def run(self, sql, *args):
        with self.lock:
            c = self.db.execute(sql, args)
            self.db.commit()
            return c

    def packet(self, t, state):
        with self.lock:
            for s in state["slots"]:
                self._slot(t, s, state["chemistry"])
            self.db.commit()

    def _slot(self, t, s, chemistry):
        slot, cur = s["slot"], self.open.get(s["slot"])
        if cur and (not s["in"] or self._other(t, s, cur)):
            self.db.execute("UPDATE session SET ended=? WHERE id=?", (cur["seen"], cur["id"]))
            del self.open[slot]
            self.last.pop(slot, None)
            cur = None
        if not s["in"]:
            return
        if not cur:
            id = self.db.execute("INSERT INTO session(slot, started, seen, chemistry) VALUES(?,?,?,?)",
                                 (slot, t, t, "NiMH" if slot in "AB" else chemistry)).lastrowid
            cur = self.open[slot] = dict(self.db.execute("SELECT * FROM session WHERE id=?", (id,)).fetchone())
        if s["program"] in CHOSEN:
            cur["program"] = s["program"]
        # A discharge that ran to its end after a full charge measured the capacity: Cycle and Alive charge first.
        # Discharge and Check (discharge, then charge) only say what was left in the battery.
        if cur["mode"] == "Discharging" and s["mode"] not in ("Discharging", "Error") and cur["program"] in ("Cycle", "Alive"):
            cur["capacity"] = max(cur["discharged"], s["discharged"])
        cur["error"] = int(cur["error"] or s["mode"] == "Error" or s["program"] == "Error")
        # the charger clears both numbers when a new cycle starts; keep the last real ones
        for k in ("charged", "discharged"):
            if s[k] > 0:
                cur[k] = s[k]
        cur.update(seen=t, mode=s["mode"], minutes=s["minutes"])
        self.db.execute("UPDATE session SET seen=:seen, program=:program, mode=:mode, minutes=:minutes, charged=:charged, "
                        "discharged=:discharged, capacity=:capacity, error=:error WHERE id=:id", cur)
        new = (s["v"], s["a"], s["charged"], s["discharged"], s["mode"])
        old = self.last.get(slot)
        if old is None or (new != old[1] and t - old[0] >= EVERY) or new[4] != old[1][4] or t - old[0] >= AT_LEAST:
            self.db.execute("INSERT INTO sample VALUES(?,?,?,?,?,?,?)", (cur["id"], t, *new))
            self.last[slot] = (t, new)

    @staticmethod
    def _other(t, s, cur):
        """After a pause in the packets: is this still the same battery? The charger's own clock only goes forward."""
        if t - cur["seen"] < 15:
            return False
        return s["minutes"] < (cur["minutes"] or 0) or (t - cur["seen"] > RESUME and s["minutes"] == 0)

    def assign(self, session, no):
        with self.lock:
            if no is not None and not self.rows("SELECT 1 FROM battery WHERE no=?", no):
                self.run("INSERT INTO battery(no) VALUES(?)", no)
            self.run("UPDATE session SET battery=? WHERE id=?", no, session)
            for cur in self.open.values():
                if cur["id"] == session:
                    cur["battery"] = no

    def batteries(self):
        return self.rows("""SELECT b.*, count(s.id) sessions, max(s.seen) last,
            (SELECT capacity FROM session WHERE battery=b.no AND capacity IS NOT NULL ORDER BY started DESC LIMIT 1) capacity,
            (SELECT started FROM session WHERE battery=b.no AND capacity IS NOT NULL ORDER BY started DESC LIMIT 1) measured
            FROM battery b LEFT JOIN session s ON s.battery=b.no GROUP BY b.no ORDER BY b.retired, b.no""")

    def sessions(self, battery=None):
        where, args = ("WHERE battery=?", (battery,)) if battery is not None else ("", ())
        return self.rows("SELECT * FROM session %s ORDER BY started DESC LIMIT 300" % where, *args)

    def session(self, id, most=1500):
        s = self.rows("SELECT * FROM session WHERE id=?", id)
        if not s:
            return None
        x = self.rows("SELECT t, v, a, charged, discharged, mode FROM sample WHERE session=? ORDER BY t", id)
        step = max(1, len(x) // most) if most else 1
        s[0]["samples"] = [y for i, y in enumerate(x) if i % step == 0 or i == len(x) - 1]
        return s[0]
