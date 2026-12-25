"""What happened to which battery: SQLite, and the logic that turns packets into sessions (battery in .. battery out)."""
import sqlite3
import threading

from cm2016 import CHOSEN, SLOTS

SCHEMA = """
CREATE TABLE IF NOT EXISTS model(id INTEGER PRIMARY KEY, vendor TEXT NOT NULL, name TEXT NOT NULL DEFAULT '', size TEXT NOT NULL,
  tech TEXT NOT NULL, rated INTEGER NOT NULL, UNIQUE(vendor, name, size, tech, rated));
CREATE TABLE IF NOT EXISTS battery(no INTEGER PRIMARY KEY, model INTEGER NOT NULL REFERENCES model(id), bought TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '', retired INTEGER NOT NULL DEFAULT 0, fresh INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS session(id INTEGER PRIMARY KEY, slot TEXT NOT NULL, battery INTEGER REFERENCES battery(no), started REAL NOT NULL,
  seen REAL NOT NULL, ended REAL, chemistry TEXT, program TEXT, mode TEXT, minutes INTEGER, charged REAL NOT NULL DEFAULT 0,
  discharged REAL NOT NULL DEFAULT 0, capacity REAL, error INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS sample(session INTEGER NOT NULL REFERENCES session(id), t REAL NOT NULL, v REAL, a REAL, charged REAL,
  discharged REAL, mode TEXT);
CREATE TABLE IF NOT EXISTS scan(id INTEGER PRIMARY KEY, time REAL NOT NULL, batteries TEXT NOT NULL, problem TEXT);
CREATE INDEX IF NOT EXISTS sample_session ON sample(session, t);
"""
SIZES = ["AA", "AAA", "C", "D", "9V"]
TECHS = ["NiMH", "NiMH LSD", "NiCd", "NiZn", "Li-ion"]      # LSD: low self-discharge, sold as "ready to use"
EVERY = 5            # seconds between samples at most ...
AT_LEAST = 60        # ... and at least one this often, also when nothing changes
RETRY = 600          # a scan that doesn't fit yet is tried again for this long: the charger may only just have woken up
LATE = 90            # the charger can notice a battery this much later than the phone
BACK = 60            # a finished battery that is put back within this time, to choose another program ...
SIMILAR = 0.05       # ... has about the voltage it had before
RESUME = 600         # the program was off for less than this: probably the same battery


class Store:
    def __init__(self, path):
        self.lock = threading.RLock()
        self.db = sqlite3.connect(path, check_same_thread=False)
        self.db.row_factory = sqlite3.Row
        old = [r["name"] for r in self.db.execute("PRAGMA table_info(battery)")]
        if old and "model" not in old:       # the first version had no battery types
            if self.db.execute("SELECT 1 FROM battery").fetchone():
                raise SystemExit("This database is from the first version and has batteries in it; it can't be converted.")
            self.db.execute("DROP TABLE battery")
        elif old and "fresh" not in old:     # brand new when it was added; 0: it has a past that nobody recorded
            self.db.execute("ALTER TABLE battery ADD COLUMN fresh INTEGER NOT NULL DEFAULT 0")
        self.db.executescript(SCHEMA)
        self.db.commit()
        self.open = {}           # slot -> session row as a dict
        self.last = {}           # slot -> last stored sample
        self.guess = {}          # slot -> number of the battery that is probably back
        self.refused = {}        # slot -> session that ended with the charger's ERR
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

    def remembered(self):
        """The charger's last known state from the database, in the form of cm2016.parse(), and when that was."""
        r = self.rows("SELECT * FROM session ORDER BY seen DESC LIMIT 1")
        if not r:
            return None, 0
        slots = []
        for slot in SLOTS:
            cur = self.open.get(slot)
            v = self.rows("SELECT v FROM sample WHERE session=? ORDER BY t DESC LIMIT 1", cur["id"]) if cur else None
            slots.append({"slot": slot, "in": bool(cur), "running": bool(cur) and cur["mode"] not in ("Ready", "Error"),
                          "program": cur and cur["program"] or "Idle", "mode": cur and cur["mode"] or "Idle", "minutes": cur and cur["minutes"] or 0,
                          "v": v[0]["v"] if v else 0, "a": 0, "charged": cur["charged"] if cur else 0, "discharged": cur["discharged"] if cur else 0})
        return {"firmware": "", "chemistry": r[0]["chemistry"], "hot": False, "slots": slots}, r[0]["seen"]

    def packet(self, t, state):
        with self.lock:
            before = set(self.open)
            for s in state["slots"]:
                self._slot(t, s, state["chemistry"])
            if set(self.open) - before:
                for scan in self.rows("SELECT * FROM scan WHERE problem IS NOT NULL AND time > ?", t - RETRY):
                    self._match(scan)
            self.db.commit()

    def _slot(self, t, s, chemistry):
        slot, cur = s["slot"], self.open.get(s["slot"])
        error = "Error" in (s["mode"], s["program"])
        if not error:
            self.refused.pop(slot, None)
        elif cur:
            self.refused[slot] = cur["id"]
        if cur and (not s["in"] or self._other(t, s, cur)):
            self.db.execute("UPDATE session SET ended=? WHERE id=?", (cur["seen"], cur["id"]))
            del self.open[slot]
            self.last.pop(slot, None)
            self.guess.pop(slot, None)
            cur = None
        if not s["in"]:
            return
        if not cur:
            id = self.db.execute("INSERT INTO session(slot, started, seen, chemistry) VALUES(?,?,?,?)",
                                 (slot, t, t, "NiMH" if slot in "AB" else chemistry)).lastrowid
            self._still(t, s)
            cur = self.open[slot] = dict(self.db.execute("SELECT * FROM session WHERE id=?", (id,)).fetchone())
        if s["program"] in CHOSEN:
            cur["program"] = s["program"]
        # A discharge that ran to its end after a full charge measured the capacity: Cycle and Alive charge first.
        # Discharge and Check (discharge, then charge) only say what was left in the battery.
        if cur["mode"] == "Discharging" and s["mode"] not in ("Discharging", "Error") and cur["program"] in ("Cycle", "Alive"):
            cur["capacity"] = max(cur["discharged"], s["discharged"])
        cur["error"] = int(cur["error"] or error)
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

    def _still(self, t, s):
        """The charger only offers its programs for a battery that is put in. So a full one is often taken out and put back to
        start another program. Two full batteries look the same, so this is only a question for the person, never an answer."""
        r = self.rows("SELECT * FROM session WHERE slot=? AND ended IS NOT NULL ORDER BY ended DESC LIMIT 1", s["slot"])
        if r and r[0]["battery"] and r[0]["mode"] == "Ready" and t - r[0]["ended"] <= BACK:
            v = self.rows("SELECT v FROM sample WHERE session=? ORDER BY t DESC LIMIT 1", r[0]["id"])
            if v and abs(v[0]["v"] - s["v"]) <= SIMILAR:
                self.guess[s["slot"]] = r[0]["battery"]

    @staticmethod
    def _other(t, s, cur):
        """Is this another battery than before? One that was finished doesn't start again by itself, and after a pause in the
        packets the charger's own clock tells: it only goes forward."""
        if s["running"] and cur["mode"] in ("Ready", "Error") and s["mode"] not in ("Ready", "Error"):
            return True
        if t - cur["seen"] < 15:
            return False
        return s["minutes"] < (cur["minutes"] or 0) or (t - cur["seen"] > RESUME and s["minutes"] == 0)

    def assign(self, session, no):
        with self.lock:
            if no is not None and not self.rows("SELECT 1 FROM battery WHERE no=?", no):
                raise ValueError("no such battery")
            for cur in self.open.values():
                if cur["id"] == session:
                    cur["battery"] = no
                elif no is not None and cur["battery"] == no:      # it can't be in two slots: the last word counts
                    cur["battery"] = None
                    self.run("UPDATE session SET battery=NULL WHERE id=?", cur["id"])
            self.run("UPDATE session SET battery=? WHERE id=?", no, session)

    def scan(self, id, time, batteries):
        """What the phone saw in the charger, from left to right. The same scan may come twice."""
        with self.lock:
            if not batteries or len(set(batteries)) != len(batteries):
                raise ValueError("batteries")
            if not self.rows("SELECT 1 FROM scan WHERE id=?", id):
                self.run("INSERT INTO scan VALUES(?,?,?,'')", id, time, " ".join(map(str, batteries)))
                self._match(self.rows("SELECT * FROM scan WHERE id=?", id)[0])

    def _match(self, scan):
        """The phone knows the order, the charger knows the slots: with the same count on both sides it is clear who is where."""
        numbers = [int(n) for n in scan["batteries"].split()]
        there = {}
        for x in self.rows("SELECT id, slot FROM session WHERE started <= ? AND (ended IS NULL OR ended >= ?) ORDER BY started", scan["time"] + LATE, scan["time"]):
            there.setdefault(x["slot"], x["id"])      # the first: the one that was in, not one that came just after
        size = {b["no"]: b["size"] for b in self.rows("SELECT b.no, m.size FROM battery b JOIN model m ON m.id=b.model")}
        new = [str(n) for n in numbers if n not in size]
        # 9 V blocks only fit into A and B, everything else only into 1 to 4
        blocks = [n for n in numbers if size.get(n) == "9V"]
        round_ones = [n for n in numbers if size.get(n) != "9V"]
        slots, block_slots = sorted(x for x in there if x not in "AB"), sorted(x for x in there if x in "AB")
        if new:
            problem = "%s %s not in the list yet" % (" and ".join(new), "is" if len(new) == 1 else "are")
        elif len(there) != len(numbers):
            problem = "the charger had %d batteries, the scan %d" % (len(there), len(numbers))
        elif len(blocks) != len(block_slots):
            problem = "the charger had %d 9 V blocks, the scan %d" % (len(block_slots), len(blocks))
        else:
            problem = None
            for slot, no in zip(slots + block_slots, round_ones + blocks):
                self.assign(there[slot], no)
        self.run("UPDATE scan SET problem=? WHERE id=?", problem, scan["id"])

    def last_scan(self):
        """The newest scan, if it still needs a human."""
        r = self.rows("SELECT * FROM scan ORDER BY time DESC, id DESC LIMIT 1")
        return r[0] if r and r[0]["problem"] else None

    def models(self):
        return self.rows("SELECT m.*, count(b.no) batteries FROM model m LEFT JOIN battery b ON b.model=m.id "
                         "GROUP BY m.id ORDER BY m.vendor COLLATE NOCASE, m.name COLLATE NOCASE, m.size, m.rated")

    def save_model(self, id, vendor, name, size, tech, rated):
        if not vendor or size not in SIZES or tech not in TECHS or not rated:
            raise ValueError("model")
        with self.lock:
            same = self.rows("SELECT id FROM model WHERE vendor=? AND name=? AND size=? AND tech=? AND rated=?", vendor, name, size, tech, rated)
            if id is None:
                return same[0]["id"] if same else self.run("INSERT INTO model(vendor, name, size, tech, rated) VALUES(?,?,?,?,?)",
                                                           vendor, name, size, tech, rated).lastrowid
            if same and same[0]["id"] != id:
                raise ValueError("this type exists already")
            if not self.run("UPDATE model SET vendor=?, name=?, size=?, tech=?, rated=? WHERE id=?", vendor, name, size, tech, rated, id).rowcount:
                raise ValueError("no such type")
            return id

    def add(self, model, count, first=None, bought="", note="", fresh=False):
        """New batteries of one type, numbered one after the other. All of them or none."""
        with self.lock:
            if not self.rows("SELECT 1 FROM model WHERE id=?", model):
                raise ValueError("no such type")
            first = first or self.next_number()
            new = list(range(first, first + count))
            if new[-1] > 9999 or self.rows("SELECT no FROM battery WHERE no BETWEEN ? AND ?", first, new[-1]):
                raise ValueError("number taken")
            for no in new:
                self.db.execute("INSERT INTO battery(no, model, bought, note, fresh) VALUES(?,?,?,?,?)", (no, model, bought, note, int(fresh)))
            self.db.commit()
            return new

    def next_number(self):
        return self.rows("SELECT coalesce(max(no), 0) + 1 n FROM battery")[0]["n"]

    def save_battery(self, no, model, bought, note, retired, fresh):
        with self.lock:
            if not self.rows("SELECT 1 FROM model WHERE id=?", model) or not self.run(
                    "UPDATE battery SET model=?, bought=?, note=?, retired=?, fresh=? WHERE no=?", model, bought, note, retired, fresh, no).rowcount:
                raise ValueError("no such battery or type")

    def renumber(self, old, new):
        with self.lock:
            if not 0 < new <= 9999 or self.rows("SELECT 1 FROM battery WHERE no=?", new):
                raise ValueError("number taken")
            self.db.execute("UPDATE battery SET no=? WHERE no=?", (new, old))
            self.db.execute("UPDATE session SET battery=? WHERE battery=?", (new, old))
            self.db.commit()
            for cur in self.open.values():
                if cur["battery"] == old:
                    cur["battery"] = new

    def delete(self, table, id):
        """For mistakes only: a battery with a history is retired instead, a type in use stays."""
        used = {"battery": "SELECT 1 FROM session WHERE battery=?", "model": "SELECT 1 FROM battery WHERE model=?"}[table]
        with self.lock:
            if self.rows(used, id):
                raise ValueError("in use")
            self.run("DELETE FROM %s WHERE %s=?" % (table, "no" if table == "battery" else "id"), id)

    def warning(self, slot, no, chemistry):
        """What is wrong with this battery in this slot: [is it dangerous, text], or None."""
        b = no and self.rows("SELECT m.* FROM battery b JOIN model m ON m.id=b.model WHERE b.no=?", no)
        if not b:
            return None
        tech, nine = b[0]["tech"], slot in "AB"
        if tech == "Li-ion":
            return [True, "Take it out! Li-ion must not be charged here, only over its own USB port or charger."]
        if (b[0]["size"] == "9V") != nine:
            return [False, "A %s battery doesn't fit into this slot. Is the number right?" % b[0]["size"]]
        if tech == "NiZn" and (nine or chemistry != "NiZn"):
            return [False, "This is a NiZn battery, but the charger is set to NiMH: it won't get full."]
        if tech != "NiZn" and not nine and chemistry == "NiZn":
            return [True, "Take it out! The charger is set to NiZn, the voltage is too high for this battery."]
        return None

    def batteries(self):
        return self.rows("""SELECT b.*, m.vendor, m.name, m.size, m.tech, m.rated, count(s.id) sessions, max(s.seen) last,
            (SELECT capacity FROM session WHERE battery=b.no AND capacity IS NOT NULL ORDER BY started DESC LIMIT 1) capacity,
            (SELECT started FROM session WHERE battery=b.no AND capacity IS NOT NULL ORDER BY started DESC LIMIT 1) measured
            FROM battery b JOIN model m ON m.id=b.model LEFT JOIN session s ON s.battery=b.no GROUP BY b.no ORDER BY b.retired, b.no""")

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
