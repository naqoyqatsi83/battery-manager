//! What happened to which battery: SQLite, and the logic that turns packets into sessions (battery in .. battery out).
//!
//! Everything people can change (types, batteries, which battery a session belongs to) is kept as single facts, each with
//! the time and the computer of its last change. Two computers that exchange their events in any order end up with the same
//! facts: the later change wins, separately for every field.
use crate::charger::{CHOSEN, Slot, State, block};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;

/// Of the diary's format.
pub const VERSION: i64 = 1;
pub const SIZES: [&str; 5] = ["AA", "AAA", "C", "D", "9V"];
/// LSD: low self-discharge, sold as "ready to use".
pub const TECHS: [&str; 5] = ["NiMH", "NiMH LSD", "NiCd", "NiZn", "Li-ion"];

/// Seconds between samples at most, and at least one this often, also when nothing changes.
const EVERY: f64 = 5.0;
/// No 9 V block gets as much current as this, in A: more was read with the wrong scale.
const COARSE: f64 = 0.1;
const AT_LEAST: f64 = 60.0;
/// Nothing heard for longer than this: somebody could have changed the battery.
const PAUSE: f64 = 15.0;
/// How often a running charge is written into the diary, for another system on the same computer that may have to go on.
const TELL: f64 = 300.0;
/// A finished battery that is put back within this time, to choose another program, has about the voltage it had before.
const BACK: f64 = 60.0;
const SIMILAR: f64 = 0.05;
/// A scan that doesn't fit yet is tried again for this long: the charger may only just have woken up.
const RETRY: f64 = 600.0;
/// So long a new battery may be without a name before somebody is asked: time to put in the others, or to scan unasked.
const PATIENCE: f64 = 40.0;
/// The charger can notice a battery this much later than the phone.
const LATE: f64 = 90.0;

/// `heat`: the charger's temperature at a sample. Not a column there: older versions could not write samples any more.
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS setting(name TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS fact(kind TEXT, id TEXT, field TEXT, value TEXT NOT NULL, t INTEGER NOT NULL, device TEXT NOT NULL,
  PRIMARY KEY(kind, id, field)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS session(id TEXT PRIMARY KEY, device TEXT NOT NULL, slot TEXT NOT NULL, started REAL NOT NULL, seen REAL NOT NULL,
  ended REAL, chemistry TEXT NOT NULL, program TEXT, mode TEXT NOT NULL, minutes INTEGER NOT NULL, charged REAL NOT NULL,
  discharged REAL NOT NULL, capacity REAL, error INTEGER NOT NULL, told REAL);
CREATE TABLE IF NOT EXISTS sample(session TEXT NOT NULL, t REAL NOT NULL, v REAL NOT NULL, a REAL NOT NULL, charged REAL NOT NULL,
  discharged REAL NOT NULL, mode TEXT NOT NULL, PRIMARY KEY(session, t)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS heat(session TEXT NOT NULL, t REAL NOT NULL, value INTEGER NOT NULL, PRIMARY KEY(session, t)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS scan(id INTEGER PRIMARY KEY, time REAL NOT NULL, batteries TEXT NOT NULL, problem TEXT);
CREATE TABLE IF NOT EXISTS own(seq INTEGER PRIMARY KEY, line TEXT NOT NULL, file INTEGER);
CREATE TABLE IF NOT EXISTS own_file(n INTEGER PRIMARY KEY, size INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS other_file(name TEXT PRIMARY KEY, until INTEGER NOT NULL);
";

/// When another computer has heard this charger, and what is in its slots since.
pub type Later = (f64, BTreeMap<String, Session>);

/// A type of battery. Described once, shared by all batteries of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub id: String,
    pub vendor: String,
    pub name: String,
    pub size: String,
    pub tech: String,
    pub rated: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    /// Never changes. The number does, with a new sticker.
    pub id: String,
    pub no: i64,
    pub model: Model,
    pub bought: String,
    /// What it is used in: "torch", "kids' camera".
    pub place: String,
    pub note: String,
    /// Brand new when it was added. Otherwise it has a past that nobody recorded: that can explain a low capacity, and the
    /// number of charges is only "at least".
    pub fresh: bool,
    pub retired: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub id: String,
    pub device: String,
    pub slot: String,
    /// Id of the battery.
    pub battery: Option<String>,
    pub started: f64,
    pub seen: f64,
    pub ended: Option<f64>,
    pub chemistry: String,
    pub program: Option<String>,
    pub mode: String,
    pub minutes: i64,
    pub charged: f64,
    pub discharged: f64,
    /// Only from a full discharge after a full charge.
    pub capacity: Option<f64>,
    pub error: bool,
    /// The battery was empty when its charge began, so all that is in it was counted. Seen in the curve, not stored.
    pub empty: bool,
}

/// Below this a round battery is empty: the charger's own limit. It measures without current first, and only about once a
/// minute, so an empty one is below it in the first minutes of its charge.
pub const EMPTY: f64 = 0.9;
pub const FIRST: f64 = 300.0;

impl Session {
    /// Was this a charge that wears a battery with this capacity? A minute for a test, or topping up a full one, is not.
    pub fn counts(&self, rated: i64) -> bool {
        // what was measured was charged before, also if the battery was taken out right after that
        self.charged >= rated as f64 * 0.1 || self.capacity.is_some()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub t: f64,
    pub v: f64,
    pub a: f64,
    pub charged: f64,
    pub discharged: f64,
    pub mode: String,
    /// Of the whole charger, see `State::temperature`.
    pub temperature: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub dangerous: bool,
    pub text: String,
}

pub struct Store {
    db: Connection,
    device: String,
    open: BTreeMap<String, Session>,
    last: HashMap<String, Sample>,
    /// slot -> battery that is probably back. A question for the person, never an answer: two full batteries look the same.
    guess: HashMap<String, String>,
    /// Which charger is connected: two of them can share one history.
    charger: Option<String>,
    /// slot -> when its running charge was last written into the diary.
    told: HashMap<String, f64>,
    /// slot -> when it was last compared with the charges of other computers.
    compared: HashMap<String, f64>,
    /// When it was last written down that the charger is empty.
    empty: Option<f64>,
}

fn random_id() -> Result<String> {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b)?;
    Ok(hex(&b))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// The same content gives the same id on every computer.
fn id_of(parts: &[&str]) -> String {
    hex(&Sha256::digest(parts.join("\u{1f}"))[..8])
}

fn session(r: &Row) -> rusqlite::Result<Session> {
    Ok(Session {
        id: r.get("id")?,
        device: r.get("device")?,
        slot: r.get("slot")?,
        battery: r.get::<_, Option<String>>("battery")?.and_then(|v| serde_json::from_str(&v).ok()),
        started: r.get("started")?,
        seen: r.get("seen")?,
        ended: r.get("ended")?,
        chemistry: r.get("chemistry")?,
        program: r.get("program")?,
        mode: r.get("mode")?,
        minutes: r.get("minutes")?,
        charged: r.get("charged")?,
        discharged: r.get("discharged")?,
        capacity: r.get("capacity")?,
        error: r.get("error")?,
        empty: r.get("empty")?,
    })
}

/// With the same numbers as `EMPTY` and `FIRST`.
const SESSIONS: &str = "SELECT s.*, f.value battery, EXISTS(SELECT 1 FROM sample x WHERE x.session=s.id AND x.t<s.started+300
     AND x.v<0.9 AND x.mode='Charging') empty
     FROM session s LEFT JOIN fact f ON f.kind='session' AND f.id=s.id AND f.field='battery'";

const SAMPLES: &str = "SELECT x.*, h.value temperature FROM sample x LEFT JOIN heat h ON h.session=x.session AND h.t=x.t";

fn sample(r: &Row) -> rusqlite::Result<Sample> {
    Ok(Sample {
        t: r.get("t")?,
        v: r.get("v")?,
        a: r.get("a")?,
        charged: r.get("charged")?,
        discharged: r.get("discharged")?,
        mode: r.get("mode")?,
        temperature: r.get("temperature")?,
    })
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        Store::with(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Store> {
        Store::with(Connection::open_in_memory()?)
    }

    fn with(db: Connection) -> Result<Store> {
        db.busy_timeout(std::time::Duration::from_secs(10))?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")?;
        db.execute_batch(SCHEMA)?;
        let device: Option<String> = db.query_row("SELECT value FROM setting WHERE name='device'", [], |r| r.get(0)).optional()?;
        let device = match device {
            Some(d) => d,
            None => {
                let d = random_id()?;
                db.execute("INSERT INTO setting VALUES('device', ?)", [&d])?;
                d
            }
        };
        let mut s = Store {
            db,
            device,
            open: BTreeMap::new(),
            last: HashMap::new(),
            guess: HashMap::new(),
            charger: None,
            told: HashMap::new(),
            compared: HashMap::new(),
            empty: None,
        };
        if !s.coarse()?.is_empty() {
            s.together(|s| s.correct_blocks())?;
        }
        s.reload()?;
        Ok(s)
    }

    /// Charges of 9 V blocks that were recorded by a version up to 0.7.0: it took their current and amounts for ten times as
    /// much. The charger gives a block at most 32 mA, so they can't be mistaken for right ones.
    fn coarse(&self) -> Result<Vec<String>> {
        let sql = "SELECT id FROM session s WHERE slot>='A' AND EXISTS (SELECT 1 FROM sample WHERE session=s.id AND a>?)";
        self.query(sql, [COARSE], |r| r.get(0))
    }

    fn correct_blocks(&mut self) -> Result<()> {
        for id in self.coarse()? {
            // Not all of a charge has to be wrong: another computer could have been updated in the middle of it, and an old version
            // here took over its records as they were. A point without a current is like the one before it.
            let points: Vec<(f64, f64)> =
                self.query("SELECT t, a FROM sample WHERE session=? ORDER BY t", [&id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            let mut wrong = points.iter().find(|p| p.1 > 0.0).is_some_and(|p| p.1 > COARSE);
            for (t, a) in points {
                if a > 0.0 {
                    wrong = a > COARSE;
                }
                if wrong {
                    self.db.execute(
                        "UPDATE sample SET a=a/10, charged=charged/10, discharged=discharged/10 WHERE session=? AND t=?",
                        params![id, t],
                    )?;
                }
            }
            // its own numbers came with the last point
            if wrong {
                let sql = "UPDATE session SET charged=charged/10, discharged=discharged/10, capacity=capacity/10 WHERE id=?";
                self.db.execute(sql, [&id])?;
            }
        }
        Ok(())
    }

    /// For a program that only watches while another one records.
    pub fn reload(&mut self) -> Result<()> {
        let open = self.query(&format!("{SESSIONS} WHERE s.ended IS NULL AND s.device=?"), [&self.device], session)?;
        self.open = open.into_iter().map(|x| (x.slot.clone(), x)).collect();
        Ok(())
    }

    /// Changes when another connection has written something.
    pub fn others(&self) -> Result<i64> {
        Ok(self.db.query_row("PRAGMA data_version", [], |r| r.get(0))?)
    }

    /// Changes when a list has to show something new. The second hand of a running charge is not in it.
    pub fn state(&self) -> Result<String> {
        let open: Vec<_> = self.open.values().map(|s| (&s.id, &s.mode, &s.battery, s.capacity)).collect();
        let rest: String = self.db.query_row(
            "SELECT (SELECT count(*) || '.' || count(ended) FROM session) || '/' || (SELECT count(*) || '.' || count(problem) FROM scan) || '/' ||
             (SELECT count(*) || '.' || coalesce(sum(t % 1000003), 0) FROM fact)",
            [],
            |r| r.get(0),
        )?;
        Ok(format!("{open:?} {rest} {:?} {:?}", self.setting("folder")?, self.setting("newest")?))
    }

    /// This computer's id. Random, says nothing about it.
    pub fn device(&self) -> &str {
        &self.device
    }

    pub fn setting(&self, name: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT value FROM setting WHERE name=?", [name], |r| r.get(0)).optional()?)
    }

    pub fn set(&self, name: &str, value: &str) -> Result<()> {
        self.db.execute("INSERT INTO setting VALUES(?1, ?2) ON CONFLICT DO UPDATE SET value=?2", [name, value])?;
        Ok(())
    }

    fn query<T>(&self, sql: &str, p: impl rusqlite::Params, f: impl FnMut(&Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
        Ok(self.db.prepare_cached(sql)?.query_map(p, f)?.collect::<rusqlite::Result<_>>()?)
    }

    /// All or nothing.
    fn together<T>(&mut self, f: impl FnOnce(&mut Store) -> Result<T>) -> Result<T> {
        // the outermost one takes the right to write at once: two connections that both start by reading would block each other
        let outer = self.db.is_autocommit();
        self.db.execute_batch(if outer { "BEGIN IMMEDIATE" } else { "SAVEPOINT together" })?;
        let r = f(self);
        self.db.execute_batch(match (r.is_ok(), outer) {
            (true, true) => "COMMIT",
            (false, true) => "ROLLBACK",
            (true, false) => "RELEASE together",
            (false, false) => "ROLLBACK TO together; RELEASE together",
        })?;
        r
    }

    // ---- facts and events ----

    /// Time of a new event: now, but always later than everything known. So a wrong clock can't make a correction lose
    /// against the mistake it corrects.
    fn tick(&self) -> Result<i64> {
        let last: i64 = self.setting("clock")?.and_then(|s| s.parse().ok()).unwrap_or(0);
        let t = now_ms().max(last + 1);
        self.set("clock", &t.to_string())?;
        Ok(t)
    }

    fn fact(&self, kind: &str, id: &str, field: &str, value: &Value, t: i64, device: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO fact VALUES(?,?,?,?,?,?) ON CONFLICT DO UPDATE SET value=excluded.value, t=excluded.t, device=excluded.device
             WHERE excluded.t > t OR (excluded.t = t AND excluded.device > device)",
            params![kind, id, field, value.to_string(), t, device],
        )?;
        Ok(())
    }

    fn note(&self, event: &Value) -> Result<()> {
        self.db.execute("INSERT INTO own(line) VALUES(?)", [event.to_string()])?;
        Ok(())
    }

    /// Changes only the fields that are different, here and in the diary.
    fn put(&self, kind: &str, id: &str, data: Value) -> Result<()> {
        let old = self.facts(kind, Some(id))?.remove(id).unwrap_or_default();
        let new: Map<String, Value> =
            data.as_object().into_iter().flatten().filter(|(k, v)| old.get(*k) != Some(v)).map(|(k, v)| (k.clone(), v.clone())).collect();
        if new.is_empty() { Ok(()) } else { self.put_at(self.tick()?, kind, id, &new) }
    }

    fn put_at(&self, t: i64, kind: &str, id: &str, data: &Map<String, Value>) -> Result<()> {
        for (field, value) in data {
            self.fact(kind, id, field, value, t, &self.device)?;
        }
        self.note(&json!({"v": VERSION, "t": t, "set": kind, "id": id, "data": data}))
    }

    fn facts(&self, kind: &str, id: Option<&str>) -> Result<BTreeMap<String, Map<String, Value>>> {
        let mut all: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
        for (id, field, value) in
            self.query("SELECT id, field, value FROM fact WHERE kind=?1 AND (?2 IS NULL OR id=?2)", params![kind, id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
            })?
        {
            all.entry(id).or_default().insert(field, serde_json::from_str(&value)?);
        }
        Ok(all)
    }

    /// Takes in what another computer wrote. Returns how many events were good and how many made no sense.
    pub(crate) fn apply_all(&mut self, device: &str, events: &[Value], file: &str, until: u64) -> Result<(usize, usize)> {
        self.together(|s| {
            let good = events.iter().map(|e| s.apply(device, e)).collect::<Result<Vec<_>>>()?.into_iter().filter(|g| *g).count();
            s.db.execute("INSERT INTO other_file VALUES(?1, ?2) ON CONFLICT DO UPDATE SET until=?2", params![file, until as i64])?;
            s.refresh()?;
            Ok((good, events.len() - good))
        })
    }

    /// After another connection to the same database has changed something, such as the exchange of the diaries.
    pub fn refresh(&mut self) -> Result<()> {
        let sql = "SELECT value FROM fact WHERE kind='session' AND id=? AND field='battery'";
        for cur in self.open.values_mut() {
            let b: Option<String> = self.db.query_row(sql, [&cur.id], |r| r.get(0)).optional()?;
            cur.battery = b.and_then(|b| serde_json::from_str(&b).ok());
        }
        self.compared.clear();
        Ok(())
    }

    /// Order and repetition make no difference.
    fn apply(&self, device: &str, e: &Value) -> Result<bool> {
        let Some(id) = e["id"].as_str() else { return Ok(false) };
        if let (Some(kind), Some(data), Some(t)) = (e["set"].as_str(), e["data"].as_object(), e["t"].as_i64()) {
            for (field, value) in data {
                self.fact(kind, id, field, value, t, device)?;
            }
            let clock: i64 = self.setting("clock")?.and_then(|s| s.parse().ok()).unwrap_or(0);
            if t > clock {
                self.set("clock", &t.to_string())?;
            }
            return Ok(true);
        }
        if let Some(x) = e["session"].as_object() {
            let text = |k: &str| x.get(k).and_then(Value::as_str);
            let number = |k: &str| x.get(k).and_then(Value::as_f64);
            let (Some(slot), Some(chemistry), Some(mode), Some(started), Some(seen), Some(charged), Some(discharged)) =
                (text("slot"), text("chemistry"), text("mode"), number("started"), number("seen"), number("charged"), number("discharged"))
            else {
                return Ok(false);
            };
            // see `coarse`: newer versions say that they know it
            let part = if block(slot) && e["block"] != true { 0.1 } else { 1.0 };
            self.db.execute(
                "INSERT INTO session VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,NULL) ON CONFLICT DO UPDATE SET seen=?5, ended=?6,
                 program=?8, mode=?9, minutes=?10, charged=?11, discharged=?12, capacity=?13, error=?14
                 WHERE device=?2 AND (?5 > seen OR (?5 = seen AND ended IS NULL))",
                params![
                    id,
                    device,
                    slot,
                    started,
                    seen,
                    number("ended"),
                    chemistry,
                    text("program"),
                    mode,
                    x.get("minutes").and_then(Value::as_i64).unwrap_or(0),
                    charged * part,
                    discharged * part,
                    number("capacity").map(|c| c * part),
                    x.get("error").and_then(Value::as_bool).unwrap_or(false)
                ],
            )?;
            return Ok(true);
        }
        if let (Some(rows), Some(from)) = (e["samples"].as_array(), e["from"].as_f64()) {
            // the slot isn't told here, but no round battery has more than 2 V
            let part = if e["block"] != true && rows.iter().any(|r| r[1].as_f64().is_some_and(|v| v > 4.0)) { 0.1 } else { 1.0 };
            for r in rows {
                let n = |i: usize| r[i].as_f64();
                let (Some(dt), Some(v), Some(a), Some(c), Some(d), Some(mode)) = (n(0), n(1), n(2), n(3), n(4), r[5].as_str()) else {
                    return Ok(false);
                };
                self.db.execute(
                    "INSERT OR IGNORE INTO sample VALUES(?,?,?,?,?,?,?)",
                    params![id, from + dt, v, a * part, c * part, d * part, mode],
                )?;
                self.heat(id, from + dt, r[6].as_i64())?;
            }
            return Ok(true);
        }
        Ok(false)
    }

    fn heat(&self, session: &str, t: f64, value: Option<i64>) -> Result<()> {
        if let Some(x) = value {
            self.db.execute("INSERT OR IGNORE INTO heat VALUES(?,?,?)", params![session, t, x])?;
        }
        Ok(())
    }

    /// Writes a session into the diary: when it is finished, and again when the battery is out.
    fn tell(&self, id: &str) -> Result<()> {
        let sql = format!("{SESSIONS} WHERE s.id=?");
        let s = self.db.query_row(&sql, [id], session)?;
        let told: f64 = self.db.query_row("SELECT coalesce(told, -1) FROM session WHERE id=?", [id], |r| r.get(0))?;
        // only what is new, and only where something but the ever wobbling current has changed
        let mut rows = Vec::new();
        let mut last: Option<Sample> = None;
        for x in self.query(&format!("{SAMPLES} WHERE x.session=? AND x.t>? ORDER BY x.t"), params![id, told], sample)? {
            if last
                .as_ref()
                .is_none_or(|l| (l.v, l.charged, l.discharged, &l.mode) != (x.v, x.charged, x.discharged, &x.mode) || x.t - l.t > 600.0)
            {
                let mut row = vec![json!(((x.t - s.started) * 10.0).round() / 10.0), json!(x.v), json!(x.a)];
                row.extend([json!(x.charged), json!(x.discharged), json!(x.mode)]);
                // at the end: versions that don't know it don't look there
                row.extend(x.temperature.map(|t| json!(t)));
                rows.push(Value::Array(row));
                last = Some(x);
            }
        }
        if !rows.is_empty() {
            let mut event = json!({"v": VERSION, "id": id, "from": s.started, "samples": rows});
            if block(&s.slot) {
                event["block"] = true.into();
            }
            self.note(&event)?;
        }
        let mut event = json!({"v": VERSION, "id": id, "session": {"slot": s.slot, "started": s.started, "seen": s.seen, "ended": s.ended,
            "chemistry": s.chemistry, "program": s.program, "mode": s.mode, "minutes": s.minutes, "charged": s.charged,
            "discharged": s.discharged, "capacity": s.capacity, "error": s.error}});
        if block(&s.slot) {
            event["block"] = true.into();
        }
        self.note(&event)?;
        self.db.execute("UPDATE session SET told=? WHERE id=?", params![s.seen, id])?;
        Ok(())
    }

    // ---- for the diary's files ----

    pub(crate) fn own_files(&self) -> Result<Vec<(i64, u64)>> {
        self.query("SELECT n, size FROM own_file ORDER BY n", [], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)))
    }

    pub(crate) fn forget_files_from(&mut self, n: i64) -> Result<()> {
        self.together(|s| {
            s.db.execute("UPDATE own SET file=NULL WHERE file>=?", [n])?;
            s.db.execute("DELETE FROM own_file WHERE n>=?", [n])?;
            Ok(())
        })
    }

    /// The next lines, until they fill `space`; and the number of the last one.
    pub(crate) fn unwritten(&self, space: u64) -> Result<(i64, Vec<String>)> {
        let (mut last, mut size, mut lines) = (0, 0, Vec::new());
        let mut q = self.db.prepare_cached("SELECT seq, line FROM own WHERE file IS NULL ORDER BY seq")?;
        let mut rows = q.query([])?;
        while size < space {
            let Some(r) = rows.next()? else { break };
            last = r.get(0)?;
            let line: String = r.get(1)?;
            size += line.len() as u64 + 1;
            lines.push(line);
        }
        Ok((last, lines))
    }

    pub(crate) fn written(&mut self, n: i64, size: u64, last: i64) -> Result<()> {
        self.together(|s| {
            s.db.execute("UPDATE own SET file=? WHERE file IS NULL AND seq<=?", [n, last])?;
            s.db.execute("INSERT INTO own_file VALUES(?1, ?2) ON CONFLICT DO UPDATE SET size=?2", params![n, size as i64])?;
            Ok(())
        })
    }

    pub(crate) fn read_until(&self, file: &str) -> Result<u64> {
        Ok(self.db.query_row("SELECT until FROM other_file WHERE name=?", [file], |r| r.get::<_, i64>(0)).optional()?.unwrap_or(0) as u64)
    }

    // ---- types and batteries ----

    pub fn models(&self) -> Result<Vec<Model>> {
        let mut all: Vec<Model> = self
            .facts("model", None)?
            .into_iter()
            .filter(|(_, m)| m.get("deleted") != Some(&Value::Bool(true)))
            .filter_map(|(id, m)| {
                let text = |k: &str| m.get(k)?.as_str().map(String::from);
                Some(Model {
                    id,
                    vendor: text("vendor")?,
                    name: text("name")?,
                    size: text("size")?,
                    tech: text("tech")?,
                    rated: m.get("rated")?.as_i64()?,
                })
            })
            .collect();
        all.sort_by_key(|m| (m.vendor.to_lowercase(), m.name.to_lowercase(), m.size.clone(), m.rated));
        Ok(all)
    }

    /// Without the id of `m` this is a new type, or the same one if it exists already. Returns the id.
    pub fn save_model(&mut self, m: &Model) -> Result<String> {
        let clean = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let (vendor, name) = (clean(&m.vendor), clean(&m.name));
        if vendor.is_empty() || !SIZES.contains(&&*m.size) || !TECHS.contains(&&*m.tech) || !(1..=20000).contains(&m.rated) {
            return Err("vendor, size, technology and capacity are needed".into());
        }
        let all = self.models()?;
        let same = all.iter().find(|x| (&x.vendor, &x.name, &x.size, &x.tech, x.rated) == (&vendor, &name, &m.size, &m.tech, m.rated));
        let id = match (same, m.id.is_empty()) {
            (Some(x), true) => return Ok(x.id.clone()),
            (Some(x), false) if x.id != m.id => return Err("this type exists already".into()),
            (_, false) if all.iter().all(|x| x.id != m.id) => return Err("no such type".into()),
            (_, false) => m.id.clone(),
            (None, true) => {
                let id = id_of(&["model", &vendor, &name, &m.size, &m.tech, &m.rated.to_string()]);
                // taken by a type that started like this one and was changed since
                if all.iter().any(|x| x.id == id) { random_id()? } else { id }
            }
        };
        let data = json!({"vendor": vendor, "name": name, "size": m.size, "tech": m.tech, "rated": m.rated, "deleted": false});
        self.together(|s| s.put("model", &id, data))?;
        Ok(id)
    }

    pub fn batteries(&self) -> Result<Vec<Battery>> {
        let models: HashMap<String, Model> = self.models()?.into_iter().map(|m| (m.id.clone(), m)).collect();
        let mut all: Vec<Battery> = self
            .facts("battery", None)?
            .into_iter()
            .filter(|(_, b)| b.get("deleted") != Some(&Value::Bool(true)))
            .filter_map(|(id, b)| {
                let text = |k: &str| b.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
                Some(Battery {
                    id,
                    no: b.get("no")?.as_i64()?,
                    model: models.get(b.get("model")?.as_str()?)?.clone(),
                    bought: text("bought"),
                    place: text("place"),
                    note: text("note"),
                    fresh: b.get("fresh") == Some(&Value::Bool(true)),
                    retired: b.get("retired") == Some(&Value::Bool(true)),
                })
            })
            .collect();
        all.sort_by_key(|b| (b.retired, b.no, b.id.clone()));
        Ok(all)
    }

    /// Two computers gave the same number to different batteries before they heard of each other. The person has to choose.
    pub fn conflicts(&self) -> Result<Vec<(Battery, Battery)>> {
        let all = self.batteries()?;
        Ok(all.iter().enumerate().flat_map(|(i, a)| all[i + 1..].iter().filter(|b| b.no == a.no).map(|b| (a.clone(), b.clone()))).collect())
    }

    pub fn next_number(&self) -> Result<i64> {
        Ok(self.batteries()?.iter().map(|b| b.no).max().unwrap_or(0) + 1)
    }

    /// New batteries of one type, numbered one after the other. All of them or none.
    #[allow(clippy::too_many_arguments)] // one for every field of the form
    pub fn add(&mut self, model: &str, count: i64, first: i64, fresh: bool, bought: &str, place: &str, note: &str) -> Result<Vec<Battery>> {
        if self.models()?.iter().all(|m| m.id != model) {
            return Err("no such type".into());
        }
        let numbers = first..first + count;
        if first < 1 || count < 1 || first + count > 10000 || self.batteries()?.iter().any(|b| numbers.contains(&b.no)) {
            return Err("a number is taken or not possible".into());
        }
        let ids = self.together(|s| {
            let mut ids = Vec::new();
            for no in numbers {
                let id = random_id()?;
                s.put(
                    "battery",
                    &id,
                    json!({"no": no, "model": model, "bought": bought, "place": place, "note": note, "fresh": fresh, "retired": false}),
                )?;
                ids.push(id);
            }
            Ok(ids)
        })?;
        Ok(self.batteries()?.into_iter().filter(|b| ids.contains(&b.id)).collect())
    }

    pub fn save_battery(&mut self, b: &Battery) -> Result<()> {
        let all = self.batteries()?;
        let old = all.iter().find(|x| x.id == b.id).ok_or("no such battery")?;
        if b.no != old.no && (!(1..=9999).contains(&b.no) || all.iter().any(|x| x.no == b.no)) {
            return Err("this number is taken or not possible".into());
        }
        if self.models()?.iter().all(|m| m.id != b.model.id) {
            return Err("no such type".into());
        }
        let data = json!({"no": b.no, "model": b.model.id, "bought": b.bought, "place": b.place, "note": b.note, "fresh": b.fresh, "retired": b.retired});
        self.together(|s| s.put("battery", &b.id, data))
    }

    /// Several batteries go into the same thing: all of them, or none if one doesn't exist. Nothing else of them changes.
    pub fn use_in(&mut self, ids: &[String], place: &str) -> Result<()> {
        let all = self.batteries()?;
        if ids.iter().any(|id| all.iter().all(|b| b.id != *id)) {
            return Err("no such battery".into());
        }
        self.together(|s| ids.iter().try_for_each(|id| s.put("battery", id, json!({ "place": place }))))
    }

    /// For mistakes only: a battery with a history is retired instead.
    pub fn delete_battery(&mut self, id: &str) -> Result<()> {
        if !self.sessions(Some(id))?.is_empty() {
            return Err("this battery has a history".into());
        }
        self.together(|s| s.put("battery", id, json!({"deleted": true})))
    }

    pub fn delete_model(&mut self, id: &str) -> Result<()> {
        if self.batteries()?.iter().any(|b| b.model.id == id) {
            return Err("there are batteries of this type".into());
        }
        self.together(|s| s.put("model", id, json!({"deleted": true})))
    }

    // ---- sessions ----

    /// Newest first.
    pub fn sessions(&self, battery: Option<&str>) -> Result<Vec<Session>> {
        let all = self.whole()?.into_iter().filter(|(s, removed)| !removed && (battery.is_none() || s.battery.as_deref() == battery));
        Ok(all.map(|x| x.0).collect())
    }

    /// The ones that were put aside.
    pub fn removed(&self) -> Result<Vec<Session>> {
        Ok(self.whole()?.into_iter().filter(|x| x.1).map(|x| x.0).collect())
    }

    /// All charges, and whether they were put aside. One that was recorded by several computers in turn is one charge.
    fn whole(&self) -> Result<Vec<(Session, bool)>> {
        let facts = self.facts("session", None)?;
        let text = |id: &str, field: &str| facts.get(id).and_then(|f| f.get(field)).and_then(Value::as_str);
        let mut parts: BTreeMap<String, Vec<Session>> = BTreeMap::new();
        for s in self.query(&format!("{SESSIONS} ORDER BY s.started, s.id"), [], session)? {
            parts.entry(first(&s.id, |id| text(id, "after").map(String::from))).or_default().push(s);
        }
        let mut all = Vec::new();
        for (root, parts) in parts {
            // the one that knows most: what this computer records now, or else the last one that heard the charger
            let mine = |s: &Session| {
                self.open.get(&s.slot).is_some_and(|o| o.id == s.id) && !parts.iter().any(|x| text(&x.id, "after") == Some(&s.id))
            };
            let mut whole =
                parts.iter().max_by(|a, b| (mine(a), a.seen).partial_cmp(&(mine(b), b.seen)).expect("times")).expect("one").clone();
            for x in parts.iter().rev() {
                if x.id == root {
                    // not simply the earliest: the clock can be wrong after a start
                    whole.started = x.started;
                }
                whole.error |= x.error;
                whole.program = whole.program.or_else(|| x.program.clone());
                whole.capacity = whole.capacity.or(x.capacity);
                whole.battery = whole.battery.or_else(|| x.battery.clone());
                if whole.charged == 0.0 {
                    whole.charged = x.charged;
                }
                if whole.discharged == 0.0 {
                    whole.discharged = x.discharged;
                }
            }
            all.push(whole);
        }
        // a computer that is off doesn't notice that the battery was taken out, but the next one in the same slot tells
        let mut newest: HashMap<(&str, String), f64> = HashMap::new();
        for s in &all {
            if let Some(c) = text(&s.id, "charger") {
                let t = newest.entry((c, s.slot.clone())).or_insert(s.started);
                *t = t.max(s.started);
            }
        }
        for s in all.iter_mut().filter(|s| s.ended.is_none()) {
            if text(&s.id, "charger").and_then(|c| newest.get(&(c, s.slot.clone()))).is_some_and(|t| *t > s.seen) {
                s.ended = Some(s.seen);
            }
        }
        all.sort_by(|a, b| b.started.total_cmp(&a.started).then_with(|| a.slot.cmp(&b.slot)));
        let removed = |s: &Session| facts.get(&s.id).is_some_and(|f| f.get("removed") == Some(&Value::Bool(true)));
        Ok(all.into_iter().map(|s| (removed(&s), s)).map(|(r, s)| (s, r)).collect())
    }

    /// The session itself, and the parts of the same charge that other computers have recorded, each with the one before it.
    fn parts(&self, id: &str) -> Result<Vec<(String, Option<String>)>> {
        let after: HashMap<String, String> = self
            .query("SELECT id, value FROM fact WHERE kind='session' AND field='after'", [], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?
            .into_iter()
            .filter_map(|(id, v)| Some((id, serde_json::from_str(&v).ok()?)))
            .collect();
        let one = first(id, |x| after.get(x).cloned());
        let mut all: Vec<(String, Option<String>)> = after
            .iter()
            .filter(|(x, _)| **x != one && first(x, |x| after.get(x).cloned()) == one)
            .map(|(x, before)| (x.clone(), Some(before.clone())))
            .collect();
        all.push((one, None));
        Ok(all)
    }

    /// Takes a session out of the history, a test for example, or puts it back. Not while the battery is still in.
    pub fn remove_session(&mut self, id: &str, removed: bool) -> Result<()> {
        if self.open.values().any(|s| s.id == id) {
            return Err("this battery is still in the charger".into());
        }
        self.together(|s| s.put("session", id, json!({"removed": removed})))
    }

    /// The curve, from all parts of the charge.
    pub fn samples(&self, session: &str) -> Result<Vec<Sample>> {
        let mut parts = Vec::new();
        for (id, before) in self.parts(session)? {
            parts.push((id.clone(), before, self.query(&format!("{SAMPLES} WHERE x.session=? ORDER BY x.t"), [id], sample)?));
        }
        let last: HashMap<String, f64> = parts.iter().filter_map(|(id, _, x)| Some((id.clone(), x.last()?.t))).collect();
        let mut all = Vec::new();
        for (id, before, mut one) in parts {
            // The clock can be behind for a moment after a start. What was heard then would be somewhere before the part that
            // it follows. If all of it is, the other computer's clock was wrong, and leaving out everything helps nobody.
            if let Some(end) = before.and_then(|b| last.get(&b))
                && last.get(&id).is_some_and(|t| t >= end)
            {
                one.retain(|x| x.t >= *end);
            }
            all.extend(one);
        }
        all.sort_by(|a, b| a.t.total_cmp(&b.t));
        Ok(all)
    }

    /// The average current, in A, a capacity was measured with. A higher one gets less out of the same battery, so only
    /// measurements with a similar current can be compared.
    pub fn measured_with(&self, session: &str) -> Result<Option<f64>> {
        let all: Vec<Sample> = self.samples(session)?.into_iter().filter(|x| x.mode == "Discharging").collect();
        let (Some(from), Some(to)) = (all.first(), all.last()) else { return Ok(None) };
        let out = all.iter().map(|x| x.discharged).fold(0.0, f64::max);
        Ok((to.t - from.t > 600.0 && out > 0.0).then(|| out / 1000.0 / ((to.t - from.t) / 3600.0)))
    }

    /// The newest measured capacity of every battery.
    pub fn capacities(&self) -> Result<HashMap<String, f64>> {
        Ok(self.sessions(None)?.into_iter().rev().filter_map(|s| Some((s.battery?, s.capacity?))).collect())
    }

    /// What is in the slots of this computer's charger.
    pub fn open_sessions(&self) -> &BTreeMap<String, Session> {
        &self.open
    }

    /// The last time the charger was heard on this computer.
    pub fn last_heard(&self) -> Result<Option<f64>> {
        let sql = "SELECT max(t) FROM (SELECT max(seen) AS t FROM session WHERE device=?1
             UNION ALL SELECT max(CAST(value AS REAL)) FROM setting WHERE name LIKE 'empty %')";
        Ok(self.db.query_row(sql, [&self.device], |r| r.get(0))?)
    }

    /// What was in the chargers of other computers, heard after `since`. Not when this computer has heard the same charger
    /// later: then it knows better.
    pub fn elsewhere(&self, since: f64) -> Result<Vec<Session>> {
        let sql = "SELECT s.id FROM session s LEFT JOIN fact c ON c.kind='session' AND c.id=s.id AND c.field='charger'
             WHERE s.device<>?1 AND s.ended IS NULL AND s.seen>?2 AND NOT EXISTS (
             SELECT 1 FROM session m JOIN fact d ON d.kind='session' AND d.id=m.id AND d.field='charger' AND d.value=c.value
             WHERE m.device=?1 AND m.seen>s.seen) AND NOT EXISTS (
             SELECT 1 FROM setting e WHERE e.name='empty ' || trim(c.value, '\"') AND CAST(e.value AS REAL)>s.seen)";
        let ids: HashSet<String> = self.query(sql, params![self.device, since], |r| r.get(0))?.into_iter().collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self.sessions(None)?.into_iter().filter(|s| s.ended.is_none() && ids.contains(&s.id)).collect())
    }

    /// What another computer, or the other system of this one, has heard from this charger after this computer did: when that
    /// was, and what is in the slots since. None: nobody knows better than this computer.
    pub fn later(&self) -> Result<Option<Later>> {
        let here = "SELECT charger, max(t) FROM (
             SELECT trim(c.value, '\"') AS charger, s.seen AS t FROM session s
             JOIN fact c ON c.kind='session' AND c.id=s.id AND c.field='charger' WHERE s.device=?1
             UNION ALL SELECT substr(name, 7), CAST(value AS REAL) FROM setting WHERE name LIKE 'empty %')";
        let (charger, mine): (Option<String>, Option<f64>) = self.db.query_row(here, [&self.device], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let (Some(charger), Some(mine)) = (charger.map(|c| json!(c).to_string()), mine) else { return Ok(None) };
        let of = "FROM session s JOIN fact c ON c.kind='session' AND c.id=s.id AND c.field='charger' AND c.value=?1";
        let newest = format!("SELECT s.device, s.seen {of} WHERE s.device<>?2 AND s.seen>?3 ORDER BY s.seen DESC LIMIT 1");
        let newest = self.db.query_row(&newest, params![charger, self.device, mine], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        let Some((device, t)): Option<(String, f64)> = newest else { return Ok(None) };
        let inside = self.query(&format!("SELECT s.id {of} WHERE s.device=?2 AND s.ended IS NULL"), [&charger, &device], |r| r.get(0))?;
        let inside: HashSet<String> = inside.into_iter().collect();
        let mut slots: BTreeMap<String, Session> = BTreeMap::new();
        for s in self.sessions(None)?.into_iter().filter(|s| s.ended.is_none() && inside.contains(&s.id)) {
            if slots.get(&s.slot).is_none_or(|x| x.seen < s.seen) {
                slots.insert(s.slot.clone(), s);
            }
        }
        Ok(Some((t, slots)))
    }

    /// "Is it still battery ...?"
    pub fn guess(&self, slot: &str) -> Option<&str> {
        let g = self.guess.get(slot)?;
        let free = self.open.get(slot)?.battery.is_none() && self.open.values().all(|s| s.battery.as_ref() != Some(g));
        free.then_some(g)
    }

    /// Which charger the next packets come from; its cable's serial number. Two chargers can share one history, and without
    /// this nobody could tell their slots apart.
    pub fn set_charger(&mut self, serial: Option<&str>) {
        self.charger = serial.map(|s| id_of(&["charger", &s.trim().to_uppercase()]));
    }

    pub fn packet(&mut self, t: f64, state: &State) -> Result<()> {
        self.together(|s| {
            let before: HashSet<String> = s.open.values().map(|x| x.id.clone()).collect();
            for slot in &state.slots {
                s.slot(t, slot, state)?;
            }
            s.nothing_in(t, state)?;
            if s.open.values().any(|x| !before.contains(&x.id)) {
                for (id, time, batteries) in
                    s.query("SELECT id, time, batteries FROM scan WHERE problem IS NOT NULL AND time > ?", [t - RETRY], scan_row)?
                {
                    s.match_scan(id, time, &batteries)?;
                }
            }
            Ok(())
        })
    }

    /// Which charger that is: the same on every computer. None: no one was connected yet.
    pub fn charger(&self) -> Option<&str> {
        self.charger.as_deref()
    }

    /// An empty charger leaves no session. Without a note nobody would know after a start that it was heard, and the
    /// batteries that another computer has seen in it before would still seem to be in.
    fn nothing_in(&mut self, t: f64, state: &State) -> Result<()> {
        if state.slots.iter().any(|x| x.occupied) {
            self.empty = None;
        } else if self.empty.is_none_or(|e| (t - e).abs() >= 30.0) {
            self.set(&format!("empty {}", self.charger.as_deref().unwrap_or("-")), &t.to_string())?;
            self.empty = Some(t);
        }
        Ok(())
    }

    fn slot(&mut self, t: f64, s: &Slot, state: &State) -> Result<()> {
        let gone = match self.open.get(s.name) {
            Some(cur) => !s.occupied || other(t, s, cur) || (paused(t, cur) && !hardly_later(s, cur) && self.went_on(cur)?),
            None => false,
        };
        if gone {
            let cur = self.open.remove(s.name).expect("just seen");
            self.last.remove(s.name);
            self.guess.remove(s.name);
            self.told.remove(s.name);
            self.compared.remove(s.name);
            self.db.execute("UPDATE session SET ended=seen WHERE id=?", [&cur.id])?;
            self.tell(&cur.id)?;
        }
        if !s.occupied {
            return Ok(());
        }
        if !self.open.contains_key(s.name) {
            self.still(t, s)?;
            let new = Session {
                id: random_id()?,
                device: self.device.clone(),
                slot: s.name.into(),
                battery: None,
                started: t,
                seen: t,
                ended: None,
                chemistry: if s.name < "A" { state.chemistry } else { "NiMH" }.into(),
                program: None,
                mode: s.mode.into(),
                minutes: s.minutes,
                charged: 0.0,
                discharged: 0.0,
                capacity: None,
                error: false,
                empty: false,
            };
            self.db.execute(
                "INSERT INTO session VALUES(?,?,?,?,?,NULL,?,NULL,?,?,0,0,NULL,0,NULL)",
                params![new.id, new.device, new.slot, t, t, new.chemistry, new.mode, new.minutes],
            )?;
            if let Some(c) = &self.charger {
                self.put("session", &new.id, json!({"charger": c}))?;
            }
            self.open.insert(s.name.into(), new);
        }
        self.go_on(t, s)?;
        let cur = self.open.get_mut(s.name).expect("just made");
        let was_finished = matches!(&*cur.mode, "Ready" | "Error") && cur.seen > cur.started;
        if CHOSEN.contains(&s.program) {
            cur.program = Some(s.program.into());
        }
        // A discharge that ran to its end after a full charge measured the capacity: Cycle and Alive charge first.
        // Discharge and Check (discharge, then charge) only say what was left in the battery.
        // The charger still shows the number while it charges again, so it isn't lost when nobody was there at the end.
        if matches!(s.mode, "Charging" | "Ready") && matches!(cur.program.as_deref(), Some("Cycle" | "Alive")) {
            if cur.mode == "Discharging" {
                // after a pause the own number is too old
                let own = if paused(t, cur) { 0.0 } else { cur.discharged };
                cur.capacity = Some(own.max(s.discharged)).filter(|c| *c > 0.0).or(cur.capacity);
            } else if cur.capacity.is_none() && s.discharged > 0.0 {
                cur.capacity = Some(s.discharged);
            }
        }
        cur.error |= s.refused();
        cur.empty |= s.mode == "Charging" && s.volts < EMPTY && t - cur.started < FIRST;
        // the second charge of a cycle: the charger needs two minutes to count something, and the old number isn't true any more
        if s.mode == "Charging" && cur.mode == "Discharging" {
            cur.charged = 0.0;
        }
        // the charger clears both numbers when a new cycle starts; keep the last real ones
        if s.charged > 0.0 {
            cur.charged = s.charged;
        }
        if s.discharged > 0.0 {
            cur.discharged = s.discharged;
        }
        (cur.seen, cur.mode, cur.minutes) = (t, s.mode.into(), s.minutes);
        self.db.execute(
            "UPDATE session SET seen=?, program=?, mode=?, minutes=?, charged=?, discharged=?, capacity=?, error=? WHERE id=?",
            params![t, cur.program, cur.mode, cur.minutes, cur.charged, cur.discharged, cur.capacity, cur.error, cur.id],
        )?;
        let id = cur.id.clone();
        let new = Sample {
            t,
            v: s.volts,
            a: s.amps,
            charged: s.charged,
            discharged: s.discharged,
            mode: s.mode.into(),
            temperature: state.temperature,
        };
        let keep = self.last.get(s.name).is_none_or(|old| {
            old.mode != new.mode
                || t - old.t >= AT_LEAST
                || (t - old.t >= EVERY && (old.v, old.a, old.charged, old.discharged) != (new.v, new.a, new.charged, new.discharged))
        });
        if keep {
            self.db.execute(
                "INSERT OR IGNORE INTO sample VALUES(?,?,?,?,?,?,?)",
                params![id, t, new.v, new.a, new.charged, new.discharged, new.mode],
            )?;
            self.heat(&id, t, new.temperature)?;
            self.last.insert(s.name.into(), new);
        }
        if s.finished() {
            if !was_finished {
                self.tell(&id)?;
            }
        } else if (t - *self.told.entry(s.name.into()).or_insert(t - TELL + 30.0)).abs() >= TELL {
            self.told.insert(s.name.into(), t);
            if self.setting("folder")?.is_some_and(|f| !f.is_empty()) {
                self.tell(&id)?;
            }
        }
        Ok(())
    }

    /// Has another computer heard the same charger since, with something in this slot? Then this session is over.
    fn went_on(&self, cur: &Session) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM fact WHERE kind='session' AND field='after' AND value=?1) OR EXISTS (
             SELECT 1 FROM session s JOIN fact c ON c.kind='session' AND c.id=s.id AND c.field='charger'
             WHERE s.device<>?2 AND s.slot=?3 AND s.started>?4 AND c.value=?5)";
        let (id, charger) = (json!(cur.id).to_string(), self.charger.as_ref().map(|c| json!(c).to_string()));
        Ok(self.db.query_row(sql, params![id, self.device, cur.slot, cur.seen, charger], |r| r.get(0))?)
    }

    /// A computer with two systems was started again with the other one: this charge may be the one that it has recorded so
    /// far. Its diary, or the right time, can arrive a little later than the first packets.
    fn go_on(&mut self, t: f64, s: &Slot) -> Result<()> {
        let Some(charger) = self.charger.as_ref().map(|c| json!(c).to_string()) else { return Ok(()) };
        let cur = self.open.get(s.name).expect("just made");
        if self.compared.get(s.name).is_some_and(|c| (t - c).abs() < 30.0) {
            return Ok(());
        }
        let (id, battery) = (cur.id.clone(), cur.battery.clone());
        self.compared.insert(s.name.into(), t);
        // only the newest one of this slot: whatever came before is over
        let sql = format!(
            "{SESSIONS} JOIN fact c ON c.kind='session' AND c.id=s.id AND c.field='charger' AND c.value=?1
             WHERE s.slot=?2 AND s.id<>?3 ORDER BY s.seen DESC LIMIT 1"
        );
        let Some(old) = self.db.query_row(&sql, params![charger, s.name, id], session).optional()? else { return Ok(()) };
        let linked = |id: &str| -> Result<bool> {
            let sql = "SELECT EXISTS (SELECT 1 FROM fact WHERE kind='session' AND field='after' AND (id=?1 OR value=?2))";
            Ok(self.db.query_row(sql, [id, &json!(id).to_string()], |r| r.get(0))?)
        };
        let taken = "SELECT EXISTS (SELECT 1 FROM fact WHERE kind='session' AND field='after' AND value=?)";
        if old.device == self.device
            || old.ended.is_some()
            || linked(&id)?
            || self.db.query_row(taken, [json!(old.id).to_string()], |r| r.get(0))?
            || (battery.is_some() && old.battery.is_some() && battery != old.battery)
            || !same(t, s, &old)
        {
            return Ok(());
        }
        self.put("session", &id, json!({"after": old.id}))?;
        let free = self.open.values().all(|x| x.battery != old.battery);
        if battery.is_none() && old.battery.is_some() && free {
            self.belongs(&id, old.battery.as_deref())?;
        }
        let cur = self.open.get_mut(s.name).expect("just made");
        cur.program = cur.program.take().or(old.program);
        Ok(())
    }

    /// The charger only offers its programs for a battery that is put in. So a full one is often taken out and put back to
    /// start another program.
    fn still(&mut self, t: f64, s: &Slot) -> Result<()> {
        let sql = format!("{SESSIONS} WHERE s.slot=? AND s.device=? AND s.ended IS NOT NULL ORDER BY s.ended DESC LIMIT 1");
        let Some(old) = self.db.query_row(&sql, [s.name, &self.device], session).optional()? else { return Ok(()) };
        if let (Some(b), "Ready", Some(ended)) = (old.battery, &*old.mode, old.ended)
            && t - ended <= BACK
        {
            let v: Option<f64> =
                self.db.query_row("SELECT v FROM sample WHERE session=? ORDER BY t DESC LIMIT 1", [&old.id], |r| r.get(0)).optional()?;
            if v.is_some_and(|v| (v - s.volts).abs() <= SIMILAR) {
                self.guess.insert(s.name.into(), b);
            }
        }
        Ok(())
    }

    /// Says which battery a session belongs to; None: unknown.
    pub fn assign(&mut self, session: &str, battery: Option<&str>) -> Result<()> {
        if let Some(b) = battery
            && self.batteries()?.iter().all(|x| x.id != b)
        {
            return Err("no such battery".into());
        }
        self.together(|s| {
            // it can't be in two slots: the last word counts
            let twice: Vec<String> = s
                .open
                .values()
                .filter(|x| x.id != session && battery.is_some() && x.battery.as_deref() == battery)
                .map(|x| x.id.clone())
                .collect();
            for id in twice {
                s.belongs(&id, None)?;
            }
            s.belongs(session, battery)
        })
    }

    fn belongs(&mut self, session: &str, battery: Option<&str>) -> Result<()> {
        self.put("session", session, json!({"battery": battery}))?;
        if let Some(cur) = self.open.values_mut().find(|x| x.id == session) {
            cur.battery = battery.map(String::from);
        }
        Ok(())
    }

    /// What the phone saw in the charger, slot 1 first. The same scan may come twice.
    pub fn scan(&mut self, id: i64, time: f64, batteries: &[i64]) -> Result<()> {
        if batteries.is_empty() || batteries.iter().collect::<HashSet<_>>().len() != batteries.len() {
            return Err("not a scan".into());
        }
        let text = batteries.iter().map(i64::to_string).collect::<Vec<_>>().join(" ");
        self.together(|s| {
            if s.db.execute("INSERT OR IGNORE INTO scan VALUES(?,?,?,'')", params![id, time, text])? == 1 {
                s.match_scan(id, time, &text)?;
            }
            Ok(())
        })
    }

    /// The phone knows the order, the charger knows the slots: with the same count on both sides it is clear who is where.
    fn match_scan(&mut self, id: i64, time: f64, batteries: &str) -> Result<()> {
        let numbers: Vec<i64> = batteries.split(' ').filter_map(|n| n.parse().ok()).collect();
        let sql = "SELECT slot, id FROM session WHERE device=? AND started<=? AND (ended IS NULL OR ended>=?) ORDER BY started DESC";
        // the first one of a slot stays: it was in at that time, a later one came just after
        let there: BTreeMap<String, String> =
            self.query(sql, params![self.device, time + LATE, time], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
        let known: HashMap<i64, Battery> = self.batteries()?.into_iter().rev().map(|b| (b.no, b)).collect();
        let new: Vec<String> = numbers.iter().filter(|n| !known.contains_key(n)).map(i64::to_string).collect();
        // 9 V blocks only fit into A and B, everything else only into 1 to 4
        let block = |n: &i64| known.get(n).is_some_and(|b| b.model.size == "9V");
        let (blocks, round): (Vec<i64>, Vec<i64>) = numbers.iter().partition(|n| block(n));
        let block_slots = there.keys().filter(|s| s.as_str() >= "A").count();
        let problem = if !new.is_empty() {
            Some(format!("{} {} not in the list yet", new.join(" and "), if new.len() == 1 { "is" } else { "are" }))
        } else if there.len() != numbers.len() {
            Some(format!("the charger had {} batteries, the scan {}", there.len(), numbers.len()))
        } else if blocks.len() != block_slots {
            Some(format!("the charger had {block_slots} 9 V blocks, the scan {}", blocks.len()))
        } else {
            for (session, no) in there.values().zip(round.iter().chain(&blocks)) {
                self.assign(session, Some(&known[no].id))?;
            }
            None
        };
        self.db.execute("UPDATE scan SET problem=? WHERE id=?", params![problem, id])?;
        Ok(())
    }

    /// The newest scan, if it still needs a person: its id, time, numbers and what is wrong.
    pub fn open_scan(&self) -> Result<Option<(i64, f64, String, String)>> {
        let sql = "SELECT id, time, batteries, problem FROM scan ORDER BY time DESC, id DESC LIMIT 1";
        let r = self.db.query_row(sql, [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, Option<String>>(3)?))).optional()?;
        Ok(r.and_then(|(id, time, batteries, problem)| Some((id, time, batteries, problem?))))
    }

    /// The slots with batteries nobody knows, once nothing has changed for a while: time to ask for a scan. With a key that is
    /// different for every new question.
    pub fn question(&self, now: f64) -> Option<(String, Vec<String>)> {
        let unknown: Vec<&Session> = self.open.values().filter(|s| s.battery.is_none() && s.mode != "Error").collect();
        let newest = unknown.iter().map(|s| s.started).fold(0.0, f64::max);
        if unknown.is_empty() || now - newest < PATIENCE {
            return None;
        }
        let ids: Vec<&str> = unknown.iter().map(|s| &*s.id).collect();
        Some((id_of(&ids), unknown.iter().map(|s| s.slot.clone()).collect()))
    }

    /// Everything in the charger is finished: a key, and what to say.
    pub fn all_ready(&self) -> Result<Option<(String, String)>> {
        if self.open.is_empty() || self.open.values().any(|s| !matches!(&*s.mode, "Ready" | "Error")) {
            return Ok(None);
        }
        let batteries = self.batteries()?;
        let one = |s: &Session| {
            let name =
                batteries.iter().find(|b| Some(&b.id) == s.battery.as_ref()).map_or(format!("slot {}", s.slot), |b| b.no.to_string());
            match (&*s.mode, s.capacity, s.program.as_deref()) {
                ("Error", _, _) => format!("{name} was refused"),
                (_, Some(c), _) => format!("{name} holds {c:.0} mAh"),
                (_, _, Some("Discharge")) => format!("{name} is empty"),
                _ => name,
            }
        };
        let ids: Vec<&str> = self.open.values().map(|s| &*s.id).collect();
        Ok(Some((id_of(&ids), self.open.values().map(one).collect::<Vec<_>>().join(", "))))
    }

    /// The batteries in the charger that are finished or were refused: the id of the charge, and what to say.
    pub fn finished(&self) -> Result<Vec<(String, String)>> {
        let done: Vec<&Session> = self.open.values().filter(|s| matches!(&*s.mode, "Ready" | "Error")).collect();
        if done.is_empty() {
            return Ok(Vec::new());
        }
        let batteries = self.batteries()?;
        let one = |s: &&Session| {
            let what = match (&*s.mode, s.capacity, s.program.as_deref()) {
                ("Error", _, _) => "was refused".into(),
                (_, Some(c), _) => format!("holds {c:.0} mAh"),
                (_, _, Some("Discharge")) => "is empty".into(),
                _ => "is ready".into(),
            };
            Ok((self.root(&s.id)?, format!("{} {what}", called(&batteries, s).0)))
        };
        done.iter().map(one).collect()
    }

    /// The batteries whose program has got to its next step but isn't finished: "<charge>:<step>", and what to say.
    pub fn steps(&self) -> Result<Vec<(String, String)>> {
        // the capacity is part of the step: ALIVE can discharge more than once
        let step = |s: &Session, rated: Option<i64>| {
            let round = s.capacity.unwrap_or(0.0).round();
            match (&*s.mode, s.program.as_deref()?, s.capacity) {
                ("Discharging", "Cycle" | "Alive", _) => {
                    Some((format!("out{round}"), "is charged, now it is being discharged".to_string()))
                }
                ("Charging", "Cycle" | "Alive", Some(c)) => {
                    let of = rated.map(|r| format!(" of {r}")).unwrap_or_default();
                    Some((format!("in{round}"), format!("holds {c:.0}{of} mAh, now it is being charged again")))
                }
                ("Charging", "Check", _) if s.discharged > 0.0 => {
                    Some(("in".into(), format!("had {:.0} mAh left, now it is being charged", s.discharged)))
                }
                _ => None,
            }
        };
        if self.open.values().all(|s| step(s, None).is_none()) {
            return Ok(Vec::new());
        }
        let batteries = self.batteries()?;
        let mut all = Vec::new();
        for s in self.open.values() {
            let (name, rated) = called(&batteries, s);
            if let Some((key, text)) = step(s, rated) {
                all.push((format!("{}:{key}", self.root(&s.id)?), format!("{name} {text}")));
            }
        }
        Ok(all)
    }

    /// The charge that this session belongs to: the same for both systems of a computer that was restarted.
    pub fn root(&self, id: &str) -> Result<String> {
        Ok(self.parts(id)?.pop().map_or(id.into(), |p| p.0))
    }

    pub fn dismiss_scan(&self, id: i64) -> Result<()> {
        self.db.execute("UPDATE scan SET problem=NULL WHERE id=?", [id])?;
        Ok(())
    }

    /// Takes over the database of the Python version, only reading it. Doing it again, or on two computers, changes nothing.
    pub fn import_python(&mut self, path: &Path) -> Result<usize> {
        let old = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        // added on 2026-12-25; before that nobody asked
        let fresh = old.prepare("SELECT fresh FROM battery").map_or("0", |_| "b.fresh");
        let mut q = old.prepare(&format!("SELECT b.no, m.vendor, m.name, m.size, m.tech, m.rated, b.bought, b.note, b.retired, {fresh} FROM battery b JOIN model m ON m.id=b.model"))?;
        let batteries = q
            .query_map([], |r| {
                let m = Model { id: String::new(), vendor: r.get(1)?, name: r.get(2)?, size: r.get(3)?, tech: r.get(4)?, rated: r.get(5)? };
                Ok((r.get::<_, i64>(0)?, m, r.get::<_, String>(6)?, r.get::<_, String>(7)?, r.get::<_, bool>(8)?, r.get::<_, bool>(9)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let battery_id = |no: i64| id_of(&["python", "battery", &no.to_string()]);
        // at the beginning of time: whatever was changed since, on any computer, is newer
        let put = |s: &Store, kind: &str, id: &str, data: Value| s.put_at(1, kind, id, data.as_object().expect("an object"));
        self.together(|s| {
            let have: HashSet<String> = s.facts("battery", None)?.into_keys().collect();
            for (no, m, bought, note, retired, fresh) in batteries.iter().filter(|b| !have.contains(&battery_id(b.0))) {
                let model = id_of(&["model", &m.vendor, &m.name, &m.size, &m.tech, &m.rated.to_string()]);
                let data = json!({"vendor": m.vendor, "name": m.name, "size": m.size, "tech": m.tech, "rated": m.rated, "deleted": false});
                put(s, "model", &model, data)?;
                put(
                    s,
                    "battery",
                    &battery_id(*no),
                    json!({"no": no, "model": model, "bought": bought, "note": note, "fresh": fresh, "retired": retired}),
                )?;
            }
            let mut q = old.prepare("SELECT * FROM session ORDER BY id")?;
            let mut rows = q.query([])?;
            let mut count = 0;
            while let Some(r) = rows.next()? {
                let (number, slot, started, seen): (i64, String, f64, f64) =
                    (r.get("id")?, r.get("slot")?, r.get("started")?, r.get("seen")?);
                let id = id_of(&["python", "session", &slot, &started.to_string()]);
                let new = s.db.execute(
                    "INSERT OR IGNORE INTO session VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,NULL)",
                    params![
                        id,
                        s.device,
                        slot,
                        started,
                        seen,
                        r.get::<_, Option<f64>>("ended")?.unwrap_or(seen),
                        r.get::<_, Option<String>>("chemistry")?.unwrap_or_default(),
                        r.get::<_, Option<String>>("program")?,
                        r.get::<_, Option<String>>("mode")?.unwrap_or_default(),
                        r.get::<_, Option<i64>>("minutes")?.unwrap_or(0),
                        r.get::<_, f64>("charged")?,
                        r.get::<_, f64>("discharged")?,
                        r.get::<_, Option<f64>>("capacity")?,
                        r.get::<_, bool>("error")?
                    ],
                )?;
                if new == 0 {
                    continue;
                }
                let mut q = old.prepare_cached("SELECT *, NULL temperature FROM sample WHERE session=? ORDER BY t")?;
                for x in q.query_map([number], sample)? {
                    let x = x?;
                    s.db.execute(
                        "INSERT OR IGNORE INTO sample VALUES(?,?,?,?,?,?,?)",
                        params![id, x.t, x.v, x.a, x.charged, x.discharged, x.mode],
                    )?;
                }
                if let Some(no) = r.get::<_, Option<i64>>("battery")? {
                    put(s, "session", &id, json!({"battery": battery_id(no)}))?;
                }
                // it had the same mistake with 9 V blocks
                s.correct_blocks()?;
                s.tell(&id)?;
                count += 1;
            }
            Ok(count)
        })
    }
}

fn scan_row(r: &Row) -> rusqlite::Result<(i64, f64, String)> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
}

/// The first part of a charge.
fn first(id: &str, before: impl Fn(&str) -> Option<String>) -> String {
    let mut id = id.to_string();
    // nobody restarts more often during one charge; only damaged data could go round in a circle
    for _ in 0..100 {
        match before(&id) {
            Some(b) => id = b,
            None => break,
        }
    }
    id
}

/// Nobody has listened for a while, or the clock was set.
fn paused(t: f64, cur: &Session) -> bool {
    !(-5.0..PAUSE).contains(&(t - cur.seen))
}

/// Is this another battery than before? One that was finished doesn't start again by itself.
fn other(t: f64, s: &Slot, cur: &Session) -> bool {
    (s.running && matches!(&*cur.mode, "Ready" | "Error") && !s.finished()) || (paused(t, cur) && !same(t, s, cur))
}

/// Next to nothing has happened in the charger since: only the computer's clock was set, or the program started again.
fn hardly_later(s: &Slot, cur: &Session) -> bool {
    let little = |a: f64, b: f64| (-1.0..60.0).contains(&(a - b));
    s.mode == cur.mode
        && cur.minutes >= 2
        && (0..=1).contains(&(s.minutes - cur.minutes))
        && little(s.charged, cur.charged)
        && little(s.discharged, cur.discharged)
}

/// Can this be the same charge, after nobody has listened for a while? If in doubt it isn't: two halves are better than one
/// battery's numbers in another one's history. What the charger does (seen in real charges on 2026-12-25): its clock starts
/// when the battery is put in, keeps to the real time within a minute in eleven hours, and stands still from the end on, like
/// both amounts. Each amount also stands still while the other one runs.
fn same(t: f64, s: &Slot, cur: &Session) -> bool {
    let equal = |a: f64, b: f64| (a - b).abs() <= 1.0;
    let ahead = s.minutes - cur.minutes;
    if matches!(&*cur.mode, "Ready" | "Error") {
        return s.finished() && ahead.abs() <= 1 && equal(s.charged, cur.charged) && equal(s.discharged, cur.discharged);
    }
    if ahead < 0 || (CHOSEN.contains(&s.program) && cur.program.as_deref().is_some_and(|p| p != s.program)) {
        return false;
    }
    let (charged, discharged) = (s.charged - cur.charged, s.discharged - cur.discharged);
    // these don't need the computer's clock. It can be wrong for a while after a start: two systems on one computer often
    // disagree about the time zone it is in
    if s.mode == cur.mode && charged >= -1.0 && discharged >= -1.0 {
        let other_stands = match s.mode {
            "Discharging" => cur.charged > 1.0 && equal(s.charged, cur.charged),
            _ => cur.discharged > 1.0 && equal(s.discharged, cur.discharged),
        };
        if hardly_later(s, cur) || other_stands {
            return true;
        }
    }
    let pause = (t - cur.seen) / 60.0;
    let (expected, slack) = (cur.minutes as f64 + pause, 3.0 + pause.max(0.0) / 100.0);
    if !s.finished() {
        return (s.minutes as f64 - expected).abs() <= slack;
    }
    // it has finished in the meantime
    let fits = match (&*cur.mode, cur.program.as_deref()) {
        ("Discharging", _) => discharged >= -1.0,
        (_, Some("Charge")) => charged >= -1.0,
        (_, Some("Cycle")) if cur.discharged > 1.0 => charged >= -1.0 && equal(s.discharged, cur.discharged),
        _ => true,
    };
    fits && s.minutes as f64 <= expected + slack
}

/// How a message calls the battery of this session, and the capacity on its label.
fn called(batteries: &[Battery], s: &Session) -> (String, Option<i64>) {
    let b = batteries.iter().find(|b| Some(&b.id) == s.battery.as_ref());
    (name_in_slot(b, s), b.map(|b| b.model.rated))
}

/// The app looks for these words at the beginning of a message.
pub fn name_in_slot(b: Option<&Battery>, s: &Session) -> String {
    b.map_or_else(|| format!("The battery in slot {}", s.slot), |b| format!("Battery {} in slot {}", b.no, s.slot))
}

/// What is wrong with this battery in this slot.
pub fn warning(slot: &str, b: &Battery, chemistry: &str) -> Option<Warning> {
    let (tech, nine) = (&*b.model.tech, slot >= "A");
    let w = |dangerous, text: &str| Some(Warning { dangerous, text: text.into() });
    if tech == "Li-ion" {
        w(true, "Take it out! Li-ion must not be charged here, only over its own USB port or charger.")
    } else if (b.model.size == "9V") != nine {
        w(false, &format!("A {} battery doesn't fit into this slot. Is the number right?", b.model.size))
    } else if tech == "NiZn" && (nine || chemistry != "NiZn") {
        w(false, "This is a NiZn battery, but the charger is set to NiMH: it won't get full.")
    } else if tech != "NiZn" && !nine && chemistry == "NiZn" {
        w(true, "Take it out! The charger is set to NiZn, the voltage is too high for this battery.")
    } else {
        None
    }
}
