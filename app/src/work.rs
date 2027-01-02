//! The recorder and its connection to the window.
//!
//! `battery-manager --record` runs without a window: charger, common folder and phone, each in its own thread, so that
//! neither a sleeping network drive nor a phone that is not there can hold up the rest. There is only one per user.
//! The window works on the same database. What is not in there, the charger's last packet for example, the recorder writes
//! into `live.json` every second.
use crate::draw::{self, Dates};
use crate::outlook::{Known, for_phone, past, too_much};
use crate::phone;
use battery_core::charger::{SLOTS, State, parse};
use battery_core::port::{Cable, Port};
use battery_core::store::{Later, Result, Session, Store};
use battery_core::{diary, find, pair};
use eframe::egui;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

#[derive(Default)]
pub struct Live {
    pub state: Option<State>,
    /// When the charger was heard last; from the database after a start.
    pub at: Option<f64>,
    pub cable: Option<Cable>,
    /// The last exchange with the common folder: when, or what went wrong.
    pub folder: Option<std::result::Result<f64, String>>,
    pub phone: Phone,
    /// The MQTT broker: when it was there last, or what is wrong. None: nothing is sent.
    pub broker: Option<std::result::Result<f64, String>>,
    /// slot -> battery that is probably back in it
    pub guess: HashMap<String, String>,
    /// Since when the recorder runs, and its last sign of life.
    pub recorder: Option<(f64, f64)>,
}

impl Live {
    pub fn recording(&self) -> bool {
        self.recorder.is_some_and(|(_, t)| now() - t < 5.0)
    }

    fn to_json(&self) -> Value {
        let cable = match &self.cable {
            None => Value::Null,
            Some(Cable::None) => json!("none"),
            Some(Cable::NoDriver) => json!("no driver"),
            Some(Cable::Connected) => json!("connected"),
            Some(Cable::Refused(why)) => json!({ "refused": why }),
        };
        let done = |x: &Option<std::result::Result<f64, String>>| match x {
            None => Value::Null,
            Some(Ok(t)) => json!(t),
            Some(Err(e)) => json!(e),
        };
        json!({"packet": self.state.as_ref().map(|s| s.raw.clone()), "at": self.at, "cable": cable, "folder": done(&self.folder), "broker": done(&self.broker), "paired": self.phone.paired, "connected": self.phone.connected,
            "phone": self.phone.seen, "app": self.phone.version.map(|v| v.to_string()), "guess": self.guess, "recorder": self.recorder})
    }

    fn from_json(v: &Value) -> Live {
        let bytes = |v: &Value| v.as_array().map(|a| a.iter().filter_map(|b| b.as_u64().map(|b| b as u8)).collect::<Vec<u8>>());
        let done = |v: &Value| v.as_f64().map(Ok).or_else(|| v.as_str().map(|e| Err(e.into())));
        Live {
            state: bytes(&v["packet"]).and_then(|p| parse(&p)),
            at: v["at"].as_f64(),
            cable: match &v["cable"] {
                Value::String(s) if s == "connected" => Some(Cable::Connected),
                Value::String(s) if s == "no driver" => Some(Cable::NoDriver),
                Value::String(_) => Some(Cable::None),
                Value::Object(o) => Some(Cable::Refused(o.get("refused").and_then(Value::as_str).unwrap_or_default().into())),
                _ => None,
            },
            folder: done(&v["folder"]),
            broker: done(&v["broker"]),
            phone: Phone {
                paired: v["paired"] == true,
                connected: v["connected"] == true,
                offer: None,
                seen: v["phone"][0].as_str().zip(v["phone"][1].as_f64()).map(|(n, t)| (n.into(), t)),
                version: v["app"].as_str().and_then(pair::Version::from_text),
            },
            guess: v["guess"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.into()))).collect(),
            recorder: v["recorder"][0].as_f64().zip(v["recorder"][1].as_f64()),
        }
    }
}

#[derive(Default, Clone)]
pub struct Phone {
    pub paired: bool,
    pub connected: bool,
    /// The key on offer, while the QR code is shown.
    pub offer: Option<pair::Key>,
    /// Name, and when it was here last.
    pub seen: Option<(String, f64)>,
    /// The version of its app.
    pub version: Option<pair::Version>,
}

pub struct Shared {
    store: Mutex<Store>,
    live: Mutex<Live>,
    /// Goes up with every change the lists have to show.
    changed: AtomicU64,
    /// None in the demo.
    dir: Option<PathBuf>,
    ctx: egui::Context,
}

/// A thread that panicked left the data as it was; going on is better than a dead window.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    pub fn store(&self) -> MutexGuard<'_, Store> {
        lock(&self.store)
    }
    pub fn live(&self) -> MutexGuard<'_, Live> {
        lock(&self.live)
    }
    /// Not the demo.
    pub fn kept(&self) -> bool {
        self.dir.is_some()
    }
    pub fn version(&self) -> u64 {
        self.changed.load(Ordering::Relaxed)
    }
    pub fn touch(&self) {
        self.changed.fetch_add(1, Ordering::Relaxed);
        self.ctx.request_repaint();
    }

    fn key_file(&self) -> Option<PathBuf> {
        Some(self.dir.as_ref()?.join("phone.key"))
    }

    /// Where the broker and its password are kept. None in the demo.
    pub fn broker_file(&self) -> Option<PathBuf> {
        Some(self.dir.as_ref()?.join("mqtt.json"))
    }

    fn hear(&self, state: State, at: f64) {
        let new = {
            let mut s = self.store();
            let ids = |s: &Store| s.open_sessions().values().map(|x| (x.id.clone(), x.mode.clone(), x.battery.clone())).collect::<Vec<_>>();
            let before = ids(&s);
            if let Err(e) = s.packet(at, &state) {
                eprintln!("not recorded: {e}");
            }
            before != ids(&s)
        };
        let mut l = self.live();
        (l.state, l.at) = (Some(state), Some(at));
        drop(l);
        if new { self.touch() } else { self.ctx.request_repaint() }
    }
}

fn shared(dir: Option<PathBuf>, ctx: egui::Context) -> Result<Arc<Shared>> {
    let store = match &dir {
        Some(d) => {
            std::fs::create_dir_all(d)?;
            // the phone's key is in there
            #[cfg(unix)]
            std::fs::set_permissions(d, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
            Store::open(&d.join("history.db"))?
        }
        None => Store::in_memory()?,
    };
    let live = Live { at: store.last_heard()?, ..Live::default() };
    Ok(Arc::new(Shared { store: Mutex::new(store), live: Mutex::new(live), changed: AtomicU64::new(1), dir, ctx }))
}

#[cfg(test)]
pub fn for_tests(dir: &Path) -> Arc<Shared> {
    shared(Some(dir.into()), egui::Context::default()).unwrap()
}

fn run(s: &Arc<Shared>, f: fn(&Shared)) {
    let s = s.clone();
    std::thread::spawn(move || f(&s));
}

/// The window's side. Without a folder: the demo, everything in one program and in memory.
pub fn start(dir: Option<PathBuf>, ctx: egui::Context) -> Result<Arc<Shared>> {
    let s = shared(dir, ctx)?;
    if s.dir.is_some() {
        run(&s, watch);
    } else {
        s.live().recorder = Some((now(), f64::MAX));
        s.live().phone.paired = true;
        crate::demo::fill(&s)?;
        run(&s, crate::demo::run);
    }
    Ok(s)
}

/// The recorder. Doesn't return, except when there is one already.
pub fn record(dir: PathBuf) -> Result<()> {
    std::fs::create_dir_all(&dir)?;
    let lock = File::options().create(true).truncate(false).write(true).open(dir.join("recorder.lock"))?;
    if lock.try_lock().is_err() {
        println!("the recorder is running already");
        return Ok(());
    }
    let s = shared(Some(dir.clone()), egui::Context::default())?;
    s.live().phone.paired = load_key(&s).is_some();
    run(&s, listen);
    run(&s, folder);
    run(&s, phone);
    run(&s, pairing);
    run(&s, crate::newer::watch);
    run(&s, crate::home::watch);
    let (since, file, mut others) = (now(), dir.join("live.json"), 0);
    println!("recording");
    loop {
        {
            let mut store = s.store();
            let v = store.others()?;
            if v != others {
                // the window has changed something
                store.refresh()?;
                others = v;
                s.touch();
            }
            let guess = SLOTS.iter().filter_map(|n| Some((n.to_string(), store.guess(n)?.to_string()))).collect();
            drop(store);
            let mut l = s.live();
            (l.guess, l.recorder) = (guess, Some((since, now())));
            let text = l.to_json().to_string();
            drop(l);
            let new = dir.join("live.new");
            if let Err(e) = std::fs::write(&new, text).and_then(|_| std::fs::rename(&new, &file)) {
                eprintln!("the window can't be told: {e}");
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Follows the recorder, and starts one if there is none.
fn watch(s: &Shared) {
    let dir = s.dir.as_ref().expect("not in the demo");
    let (mut state, mut started, mut others) = (String::new(), None::<Instant>, 0);
    loop {
        if let Some(v) = std::fs::read(dir.join("live.json")).ok().and_then(|t| serde_json::from_slice(&t).ok()) {
            let mut new = Live::from_json(&v);
            new.phone.offer = offer(s);
            *s.live() = new;
        }
        if !s.live().recording() && started.is_none_or(|t| t.elapsed() > Duration::from_secs(15)) {
            started = Some(Instant::now());
            if let Err(e) = crate::service::start() {
                eprintln!("the recorder doesn't start: {e}");
            }
        }
        let new = {
            let mut store = s.store();
            let v = store.others().unwrap_or(0);
            if v != others {
                others = v;
                let _ = store.reload();
            }
            store.state().unwrap_or_default()
        };
        if new != state {
            state = new;
            s.touch();
        }
        s.ctx.request_repaint();
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// The key in the QR code, as long as it is shown. The window puts it into the database, the recorder looks for a phone that
/// has scanned it.
const OFFER: &str = "offer";
const OFFER_SECONDS: f64 = 300.0;

fn offer(s: &Shared) -> Option<pair::Key> {
    let text = s.store().setting(OFFER).ok()??;
    let (key, until) = text.split_once(' ')?;
    (until.parse::<f64>().ok()? > now()).then(|| pair::Key::from_text(key)).flatten()
}

impl Shared {
    /// None ends the pairing.
    pub fn set_offer(&self, key: Option<pair::Key>) -> Result<()> {
        let text = key.as_ref().map(|k| format!("{} {}", k.to_text(), now() + OFFER_SECONDS)).unwrap_or_default();
        self.store().set(OFFER, &text)?;
        self.live().phone.offer = key;
        Ok(())
    }
}

fn listen(s: &Shared) {
    // what the computer's other system has recorded comes first, if the folder can be reached
    for _ in 0..60 {
        if s.live().folder.is_some() || !s.store().setting("folder").is_ok_and(|f| f.is_some_and(|f| !f.is_empty())) {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let mut port = Port::default();
    let mut symbols = HashMap::new();
    loop {
        for state in port.listen() {
            s.store().set_charger(port.serial.as_deref());
            // a new find: these lines show whether it really goes from empty to full
            for x in &state.slots {
                if symbols.insert(x.name, x.symbol) != Some(x.symbol) && x.occupied {
                    println!(
                        "slot {}: symbol {:?}, {}, {:.3} V, {:.0} mAh in, {:.0} out",
                        x.name, x.symbol, x.mode, x.volts, x.charged, x.discharged
                    );
                }
            }
            s.hear(state, now());
        }
        let mut l = s.live();
        if l.cable.as_ref() != Some(&port.cable) {
            l.cable = Some(port.cable.clone());
            drop(l);
            s.ctx.request_repaint();
        }
    }
}

/// For the demo.
pub fn pretend(s: &Shared, state: State, at: f64) {
    // only at the start: the tests pull it out
    s.live().cable.get_or_insert(Cable::Connected);
    s.hear(state, at);
}

fn folder(s: &Shared) {
    let dir = s.dir.as_ref().expect("not in the demo");
    let (mut last, mut chosen, mut version) = (None::<Instant>, None, 0);
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let folder = s.store().setting("folder").ok().flatten().filter(|f| !f.is_empty());
        let due = last.is_none_or(|t| t.elapsed() > Duration::from_secs(60))
            || folder != chosen
            || (s.version() != version && last.is_some_and(|t| t.elapsed() > Duration::from_secs(5)));
        if !due {
            continue;
        }
        (last, chosen, version) = (Some(Instant::now()), folder.clone(), s.version());
        let Some(folder) = folder else {
            s.live().folder = None;
            continue;
        };
        crate::service::connect(&folder);
        // an own connection: a slow network drive must not keep the charger waiting
        let done = Store::open(&dir.join("history.db")).and_then(|mut own| diary::exchange(&mut own, Path::new(&folder)));
        let news = done.as_ref().is_ok_and(|d| d.read > 0);
        s.live().folder = Some(done.map(|_| now()).map_err(|e| e.to_string()));
        if news {
            let _ = s.store().refresh();
            s.touch();
            version = s.version();
        }
        s.ctx.request_repaint();
    }
}

fn load_key(s: &Shared) -> Option<pair::Key> {
    pair::Key::from_text(std::fs::read_to_string(s.key_file()?).ok()?.trim())
}

fn save_key(s: &Shared, key: &pair::Key) -> std::io::Result<()> {
    let Some(file) = s.key_file() else { return Ok(()) };
    write_secret(&file, key.to_text().as_bytes())
}

/// All or nothing, and readable only by the user.
pub fn write_secret(file: &Path, text: &[u8]) -> std::io::Result<()> {
    let new = file.with_extension("new");
    let _ = std::fs::remove_file(&new);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    std::io::Write::write_all(&mut o.open(&new)?, text)?;
    std::fs::rename(new, file)
}

/// Seconds until the phone is tried again. One that answers but can't be talked to, for example because the pairing was removed
/// there, is woken for some seconds by every try: so after each failure it gets twice as long, up to five minutes.
fn pause(failed: u32) -> u64 {
    (15 << failed.min(5)).min(300)
}

/// Looks for the phone and stays connected to it. A phone that is asleep is woken by every question, so there are few of
/// them: its last address now and then, the whole network seldom.
fn phone(s: &Shared) {
    let mut searched = None::<Instant>;
    let mut failed = 0;
    loop {
        if let Some(key) = load_key(s) {
            let mut here = address(s).map_or_else(Vec::new, |a| find::ask(&[a], 1).unwrap_or_default());
            if here.is_empty() && searched.is_none_or(|t| t.elapsed() >= Duration::from_secs(300)) {
                here = find::search().unwrap_or_default();
                searched = Some(Instant::now());
            }
            // one that isn't there at all is no failure: it is found soon after it comes back
            failed = if here.is_empty() { 0 } else { failed + 1 };
            for p in here {
                let Ok(t) = pair::talk(p, &key, NAME) else { continue };
                failed = 0;
                let _ = s.store().set("phone_address", &p.to_string());
                println!("the phone is there");
                let end = hold(s, t, &key);
                s.live().phone.connected = false;
                println!("the phone is gone: {}", end.err().map_or("another one was paired".into(), |e| e.to_string()));
            }
        }
        // a newly paired phone doesn't wait
        let key = load_key(s);
        for _ in 0..pause(failed) {
            std::thread::sleep(Duration::from_secs(1));
            if load_key(s) != key {
                (searched, failed) = (None, 0);
                break;
            }
        }
    }
}

/// The phone tells its computers apart by this. Not by the computer's own name: nobody was asked whether it may leave.
const NAME: &str = if cfg!(windows) {
    "Battery manager on Windows"
} else if cfg!(target_os = "macos") {
    "Battery manager on macOS"
} else {
    "Battery manager on Linux"
};

fn address(s: &Shared) -> Option<Ipv4Addr> {
    s.store().setting("phone_address").ok()??.parse().ok()
}

/// While the QR code is shown: tries its key on every phone in the network. The phone paired so far stays connected until
/// another one has really scanned the code.
fn pairing(s: &Shared) {
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let Some(key) = offer(s) else { continue };
        // the one that is connected has not scanned it, or it wouldn't be connected any more
        let connected = address(s).filter(|_| s.live().phone.connected);
        let mut here = find::search().unwrap_or_default();
        here.retain(|p| Some(*p) != connected);
        for p in here {
            // only a try: `phone` makes the lasting connection
            if pair::talk(p, &key, NAME).is_err() {
                continue;
            }
            if let Err(e) = save_key(s, &key).map_err(Into::into).and_then(|_| s.store().set("phone_address", &p.to_string())) {
                eprintln!("the pairing can't be saved: {e}");
                continue;
            }
            println!("a phone was paired");
            let _ = s.set_offer(None);
            s.live().phone.paired = true;
            break;
        }
    }
}

const SIGN_OF_LIFE: Duration = Duration::from_secs(300);
/// Batteries that finish within this time are told together.
const TOGETHER: Duration = Duration::from_secs(60);

/// Tells about every finished battery, or every step, once in a connection. The phone knows what it was told in the ones before.
#[derive(Default)]
struct Finished {
    told: Vec<String>,
    since: Option<Instant>,
}

impl Finished {
    /// The message, when it is time for it: at once if nothing else is working, there is nothing to wait for.
    fn news(&mut self, word: &str, all: &[(String, String)], last: bool, now: Instant) -> Option<String> {
        let new: Vec<_> = all.iter().filter(|x| !self.told.contains(&x.0)).collect();
        if new.is_empty() {
            self.since = None;
            return None;
        }
        if now - *self.since.get_or_insert(now) < TOGETHER && !last {
            return None;
        }
        let text = new.iter().map(|(id, text)| format!("{id} {text}")).collect::<Vec<_>>().join("\n");
        self.told = all.iter().map(|x| x.0.clone()).collect();
        self.since = None;
        Some(format!("{word} {text}"))
    }
}

/// While the app is open on the phone it shows the charger. So often it gets the news.
const LOOK: Duration = Duration::from_secs(2);

/// An app that hasn't told its version by then is from before that.
const ANSWER: Duration = Duration::from_secs(30);

/// The charger for the phone.
fn in_charger(s: &Shared, known: &mut Known) -> String {
    let (ago, state) = heard_state(s);
    let store = s.store();
    refresh(s, &store, known);
    let (ago, open) = inside(ago, &store, known.later.as_ref());
    format!("charger {}", for_phone(ago, state.as_ref(), open, known))
}

/// What another computer knows about the charger, if it has heard it after this one did.
pub fn newer(later: Option<&Later>, at: Option<f64>) -> Option<&Later> {
    later.filter(|l| at.is_none_or(|at| l.0 > at))
}

/// What is in the charger, and how many seconds ago anybody heard it. `ago`: when this computer did.
pub fn inside<'a>(ago: Option<f64>, store: &'a Store, later: Option<&'a Later>) -> (Option<f64>, &'a BTreeMap<String, Session>) {
    let now = now();
    match newer(later, ago.map(|a| now - a)) {
        Some((t, slots)) => (Some(now - t), slots),
        None => (ago, store.open_sessions()),
    }
}

/// Seconds since the charger was heard, and what it said if that was just now.
pub fn heard_state(s: &Shared) -> (Option<f64>, Option<State>) {
    let l = s.live();
    let ago = l.at.map(|t| now() - t);
    (ago, l.state.clone().filter(|_| ago.is_some_and(|a| a < 6.0)))
}

pub fn refresh(s: &Shared, store: &Store, known: &mut Known) {
    // first the version: what changes while this reads is read again the next time
    let version = s.version();
    if known.version != version
        && let (Ok(b), Ok(sessions), Ok(dates), Ok(again), Ok(later)) =
            (store.batteries(), store.sessions(None), store.setting("dates"), store.setting("again"), store.later())
    {
        let past = past(&sessions);
        *known = Known {
            version,
            batteries: b.into_iter().map(|b| (b.id.clone(), b)).collect(),
            capacities: past.iter().map(|(id, all)| (id.clone(), all[0].mah)).collect(),
            past,
            due: crate::due::Due::new(again.as_deref(), &sessions),
            dates: Dates::named(&dates.unwrap_or_default()),
            later,
        };
    }
}

/// The phone asks for the list of batteries, from this place on.
fn list(s: &Shared, from: &str, known: &mut Known) -> String {
    let (ago, state) = heard_state(s);
    let store = s.store();
    refresh(s, &store, known);
    let (_, open) = inside(ago, &store, known.later.as_ref());
    let places = phone::places(state.as_ref(), open, &store.elsewhere(now() - 86400.0).unwrap_or_default(), known);
    format!("list {}", phone::list(from.parse().unwrap_or(0), known, &places))
}

/// The phone asks for one battery and its charges.
fn battery(s: &Shared, id: &str, known: &mut Known) -> String {
    let store = s.store();
    refresh(s, &store, known);
    let one = known.batteries.get(id).and_then(|b| {
        let sessions = store.sessions(Some(id)).ok()?;
        let with = sessions.iter().find(|s| s.capacity.is_some()).and_then(|s| store.measured_with(&s.id).ok()?);
        Some(phone::battery(b, &sessions, with, known, now()))
    });
    format!("battery {}", one.unwrap_or(json!({})))
}

/// The phone says what some batteries are used in: "<id>,<id>,... <text>", without a text in nothing any more. The only thing it can
/// change. The answer is "ok", or what is wrong.
fn place(s: &Shared, what: &str) -> String {
    let (ids, text) = what.split_once(' ').unwrap_or((what, ""));
    let ids: std::collections::BTreeSet<&str> = ids.split(',').filter(|i| !i.is_empty()).collect();
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    let done = {
        let mut store = s.store();
        let all = store.batteries().unwrap_or_default();
        if ids.is_empty() || ids.iter().any(|i| all.iter().all(|b| b.id != *i)) {
            Err("The computer doesn't know this battery any more.".to_string())
        } else {
            store.use_in(&ids.iter().map(|i| i.to_string()).collect::<Vec<_>>(), &text).map_err(|e| format!("Not saved: {e}"))
        }
    };
    if done.is_ok() {
        s.touch();
        println!("used in, from the phone: {} batteries", ids.len());
    }
    format!("placed {}", done.err().unwrap_or("ok".into()))
}

/// The phone asks for the curves of what is in a slot, or of an old charge by its id: "<slot>", or "<slot> <from> <to>" for a
/// part of them, in seconds.
fn curve(s: &Shared, what: &str) -> String {
    let mut words = what.split(' ');
    let slot = words.next().unwrap_or_default();
    let numbers: Vec<f64> = words.filter_map(|w| w.parse().ok()).filter(|x: &f64| x.is_finite()).collect();
    let view = if let [from, to] = numbers[..] { Some((from, to)) } else { None };
    let store = s.store();
    let one = store.open_sessions().get(slot).cloned().or_else(|| store.sessions(None).ok()?.into_iter().find(|x| x.id == slot));
    let all = one.and_then(|x| Some((store.samples(&x.id).ok()?, x)));
    format!("curve {slot} {}", all.map_or(json!({}), |(samples, x)| draw::for_phone(&x, &samples, view, now())))
}

/// As long as the connection lasts: collects scans, asks for one when nobody knows what is in the charger, and tells when all
/// is ready. The phone shows every question only once, by its key. While somebody looks at the app, it gets the charger too.
fn hold(s: &Shared, mut t: pair::Talk, key: &pair::Key) -> std::io::Result<()> {
    let (mut heard, mut spoken) = (Instant::now(), Instant::now());
    let (mut asked, mut told) = (None, None);
    let (mut finished, mut stepped, mut filled) = (Finished::default(), Finished::default(), Finished::default());
    let mut collected = false;
    let mut newest = None;
    // when the charger was sent last, while the phone wants it
    let (mut looking, mut known) = (None::<Option<Instant>>, Known::default());
    // before anything else: this way the app knows a program that is older than this
    t.send(&format!("version {}", pair::Version::own()))?;
    let (asked_version, mut answered) = (Instant::now(), false);
    loop {
        if load_key(s).as_ref() != Some(key) {
            return Ok(());
        }
        let (ask, ready, done, steps) = {
            let store = s.store();
            (
                store.question(now()),
                store.all_ready().ok().flatten(),
                store.finished().unwrap_or_default(),
                store.steps().unwrap_or_default(),
            )
        };
        if ask != asked {
            t.send(&ask.as_ref().map_or("clear".into(), |(key, slots)| format!("ask {key} {}", slots.join(" "))))?;
            (asked, spoken) = (ask, Instant::now());
        }
        // without a charger the scans are for another computer. They wait on the phone
        let charger = s.live().cable == Some(Cable::Connected);
        if charger && !collected {
            t.send("notes")?;
            spoken = Instant::now();
        }
        collected = charger;
        // the phone decides whether somebody wants to know about the steps
        let full = heard_state(s).1.map_or(Vec::new(), |state| {
            let store = s.store();
            refresh(s, &store, &mut known);
            too_much(&state, &store, &known)
        });
        let news = [
            finished.news("done", &done, ready.is_some(), Instant::now()),
            stepped.news("step", &steps, false, Instant::now()),
            // a minute later it is still true, and not only a number that jumped
            filled.news("full", &full, false, Instant::now()),
        ];
        for text in news.iter().flatten() {
            t.send(text)?;
            spoken = Instant::now();
        }
        // also one that this program already is: the app can be older. An app from before doesn't know the word, and ignores it
        let release = crate::newer::known(&s.store());
        if release != newest {
            if let Some(r) = release {
                t.send(&format!("newest {}", crate::newer::text(r)))?;
                spoken = Instant::now();
            }
            newest = release;
        }
        if ready != told {
            if let Some((key, text)) = &ready {
                t.send(&format!("ready {key} {text}"))?;
                spoken = Instant::now();
            }
            told = ready;
        }
        if let Some(sent) = &mut looking
            && sent.is_none_or(|t| t.elapsed() >= LOOK)
        {
            // no sign of life: the phone doesn't answer to this
            t.send(&in_charger(s, &mut known))?;
            *sent = Some(Instant::now());
        }
        if spoken.elapsed() > SIGN_OF_LIFE {
            t.send("ping")?;
            spoken = Instant::now();
        }
        if heard.elapsed() > SIGN_OF_LIFE * 2 + Duration::from_secs(30) {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        if !answered && asked_version.elapsed() > ANSWER {
            answered = true;
            s.live().phone.version = Some(pair::Version::OLD);
        }
        {
            let mut l = s.live();
            (l.phone.connected, l.phone.seen) = (true, Some((t.phone.clone(), now() - heard.elapsed().as_secs_f64())));
        }
        let Some(m) = t.poll(Duration::from_secs(1))? else { continue };
        heard = Instant::now();
        if let Some(v) = m.strip_prefix("version ") {
            answered = true;
            // nonsense is no reason to complain
            s.live().phone.version = pair::Version::from_text(v);
        } else if m == "new" {
            collected = false;
        } else if m == "look" {
            looking = Some(None);
        } else if m == "enough" {
            looking = None;
        } else if let Some(what) = m.strip_prefix("curve ") {
            t.send(&curve(s, what))?;
        } else if let Some(from) = m.strip_prefix("list ") {
            t.send(&list(s, from, &mut known))?;
        } else if let Some(what) = m.strip_prefix("place ") {
            t.send(&place(s, what))?;
        } else if let Some(id) = m.strip_prefix("battery ") {
            t.send(&battery(s, id, &mut known))?;
        } else if let Some(all) = pair::scans(&m).filter(|a| !a.is_empty()) {
            for x in &all {
                let numbers: Vec<i64> = x.batteries.iter().map(|&n| n.into()).collect();
                // one that makes no sense is dropped: it won't get better by asking again
                match s.store().scan(x.id as i64, x.time as f64, &numbers) {
                    Ok(()) => println!("scan: {numbers:?}"),
                    Err(e) => eprintln!("scan {}: {e}", x.id),
                }
            }
            s.touch();
            t.send(&pair::got(&all))?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use battery_core::charger::pretend::packet;
    use battery_core::store::Model;
    use std::io::{Read, Write};

    #[test]
    fn a_phone_that_refuses_is_left_alone() {
        assert_eq!([0, 1, 2, 3, 4, 5, 6, u32::MAX].map(pause), [15, 30, 60, 120, 240, 300, 300, 300]);
    }

    #[test]
    fn finished_batteries_are_told_together_and_once() {
        let one = |id: &str| (id.to_string(), format!("Battery {id} is ready"));
        let (mut f, t) = (Finished::default(), Instant::now());
        let at = |s| t + Duration::from_secs(s);
        assert_eq!(f.news("done", &[], false, t), None);
        assert_eq!(f.news("done", &[one("1")], false, t), None);
        assert_eq!(f.news("done", &[one("1"), one("2")], false, at(30)), None);
        assert_eq!(f.news("done", &[one("1"), one("2")], false, at(61)), Some("done 1 Battery 1 is ready\n2 Battery 2 is ready".into()));
        assert_eq!(f.news("done", &[one("1"), one("2")], false, at(300)), None);
        // the last one doesn't wait
        assert_eq!(f.news("done", &[one("2"), one("3")], true, at(400)), Some("done 3 Battery 3 is ready".into()));
        assert_eq!(f.news("done", &[one("2"), one("3")], true, at(500)), None);
        // a step that is over within the minute isn't told
        let mut f = Finished::default();
        assert_eq!(f.news("step", &[one("1:out0")], false, t), None);
        assert_eq!(f.news("step", &[], false, at(30)), None);
        assert_eq!(f.news("step", &[one("1:in717")], false, at(70)), None);
        assert_eq!(f.news("step", &[one("1:in717")], false, at(131)), Some("step 1:in717 Battery 1:in717 is ready".into()));
    }

    /// The other end of `pair::Talk`, with what it needs from the protocol.
    struct Pretend(std::net::TcpStream, snow::TransportState);

    impl Pretend {
        fn read(c: &mut std::net::TcpStream) -> std::io::Result<Vec<u8>> {
            let mut len = [0; 2];
            c.read_exact(&mut len)?;
            let mut all = vec![0; u16::from_be_bytes(len).into()];
            c.read_exact(&mut all)?;
            Ok(all)
        }
        fn write(c: &mut std::net::TcpStream, x: &[u8]) {
            c.write_all(&[&(x.len() as u16).to_be_bytes(), x].concat()).unwrap();
        }
        fn accept(l: &std::net::TcpListener, key: &pair::Key) -> Pretend {
            let mut c = l.accept().unwrap().0;
            c.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
            let psk: [u8; 32] = data_encoding::BASE64URL_NOPAD.decode(key.to_text().as_bytes()).unwrap().try_into().unwrap();
            let b = snow::Builder::new("Noise_NNpsk0_25519_ChaChaPoly_SHA256".parse().unwrap());
            let mut noise = b.prologue(b"battery-manager 1").unwrap().psk(0, &psk).unwrap().build_responder().unwrap();
            let mut buf = vec![0; 65535];
            noise.read_message(&Self::read(&mut c).unwrap(), &mut buf).unwrap();
            let n = noise.write_message(b"Phone", &mut buf).unwrap();
            Self::write(&mut c, &buf[..n]);
            let mut p = Pretend(c, noise.into_transport_mode().unwrap());
            assert_eq!(p.hear().unwrap(), "ready");
            p.say("ready");
            p
        }
        fn hear(&mut self) -> std::io::Result<String> {
            let (all, mut buf) = (Self::read(&mut self.0)?, vec![0; 65535]);
            let n = self.1.read_message(&all, &mut buf).unwrap();
            Ok(String::from_utf8(buf[..n].to_vec()).unwrap())
        }
        fn say(&mut self, text: &str) {
            let mut buf = vec![0; 65535];
            let n = self.1.write_message(text.as_bytes(), &mut buf).unwrap();
            Self::write(&mut self.0, &buf[..n]);
        }
    }

    #[test]
    fn the_phone_sees_the_charger_only_while_it_looks() {
        let dir = std::env::temp_dir().join(format!("battery-manager-look-{}", std::process::id()));
        let s = shared(Some(dir.clone()), egui::Context::default()).unwrap();
        let key = pair::Key::random().unwrap();
        save_key(&s, &key).unwrap();
        s.hear(parse(&packet(&[("2", true, "Cycle", "Discharging", 60, 1.2, 0.25, 0.0, 250.0)])).unwrap(), now());
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let other = s.clone();
        let computer = std::thread::spawn(move || {
            let t = pair::Talk::start(Ipv4Addr::LOCALHOST, port, &key, NAME).unwrap();
            hold(&other, t, &key)
        });
        let key = pair::Key::from_text(&std::fs::read_to_string(dir.join("phone.key")).unwrap()).unwrap();
        let mut p = Pretend::accept(&l, &key);
        // the versions come first
        assert_eq!(p.hear().unwrap(), format!("version {}", pair::Version::own()));
        p.say("version 7 0.6.1-test.3");
        // nobody has asked for it
        while let Ok(m) = p.hear() {
            assert!(!m.starts_with("charger "), "{m}");
        }
        assert_eq!(s.live().phone.version, pair::Version::from_text("7 0.6.1"));
        p.say("look");
        let mut seen = Vec::new();
        while seen.len() < 2 {
            let m = p.hear().unwrap();
            seen.extend(m.strip_prefix("charger ").map(|x| serde_json::from_str::<Value>(x).unwrap()));
        }
        assert_eq!((&seen[0]["slots"][1]["mah"], &seen[0]["slots"][1]["word"]), (&json!(250.0), &json!("discharging")));
        assert_eq!(seen[1]["slots"][0], json!({"slot": "1"}));
        // its curves, or a part of them. Nothing in a slot is no curve, and nonsense doesn't end the connection
        let mut curve = |what: &str| {
            p.say(&format!("curve {what}"));
            loop {
                let m = p.hear().unwrap();
                if let Some(x) = m.strip_prefix("curve ") {
                    let (slot, x) = x.split_once(' ').unwrap();
                    return (slot.to_string(), serde_json::from_str::<Value>(x).unwrap());
                }
            }
        };
        let (slot, all) = curve("2");
        assert_eq!((&*slot, &all["out"], &all["v"], &all["flow"]), ("2", &json!([250]), &json!([1200]), &json!("o")));
        assert_eq!((&all["view"], &curve("2 0 60").1["view"]), (&Value::Null, &json!([0.0, 60.0])));
        assert_eq!([curve("1").1, curve("x y z").1], [json!({}), json!({})]);
        // an old one by its id, the batteries, and one of them
        let id = s.store().open_sessions()["2"].id.clone();
        assert_eq!(curve(&id).1["out"], json!([250]));
        let mut ask = |text: &str| {
            p.say(text);
            let word = text.split(' ').next().unwrap();
            loop {
                if let Some(x) = p.hear().unwrap().strip_prefix(word) {
                    return serde_json::from_str::<Value>(x).unwrap();
                }
            }
        };
        assert_eq!(ask("list 0")["all"], json!([]));
        {
            let mut store = s.store();
            let model =
                Model { id: String::new(), vendor: "Acme".into(), name: "".into(), size: "AA".into(), tech: "NiMH".into(), rated: 1000 };
            let model = store.save_model(&model).unwrap();
            let one = store.add(&model, 1, 7, false, "", "torch", "").unwrap().remove(0);
            store.assign(&id, Some(&one.id)).unwrap();
        }
        s.touch();
        let all = ask("list 0");
        let one = &all["all"][0];
        assert_eq!((&one["no"], &one["place"]), (&json!(7), &json!("torch")));
        assert!(one["in"].as_str().unwrap().contains("slot 2"), "{one}");
        let one = ask(&format!("battery {}", one["id"].as_str().unwrap()));
        assert_eq!((&one["no"], &one["charges"][0]["id"]), (&json!(7), &json!(id)));
        assert_eq!((ask("battery x"), ask("list x")["from"].clone()), (json!({}), json!(0)));
        // the only thing the phone may change, and only for batteries that are there
        let id = one["id"].as_str().unwrap().to_string();
        let mut place = |what: String| {
            p.say(&format!("place {what}"));
            loop {
                if let Some(x) = p.hear().unwrap().strip_prefix("placed ") {
                    let now = s.store().batteries().unwrap()[0].place.clone();
                    return (x.to_string(), now);
                }
            }
        };
        let ok = |now: &str| ("ok".to_string(), now.to_string());
        assert_eq!(place(format!("{id}  Christmas\n lights ")), ok("Christmas lights"));
        assert_eq!(place(format!("{id},{id} {}", "\u{1f384}".repeat(200))), ok(&"\u{1f384}".repeat(80)));
        for wrong in ["x torch".to_string(), format!("{id},x torch"), " torch".into(), "".into()] {
            let (why, now) = place(wrong);
            assert!(why.contains("doesn't know") && now.starts_with('\u{1f384}'), "{why}");
        }
        assert_eq!(place(id), ok(""));
        // one more may be on its way already
        p.say("enough");
        std::thread::sleep(Duration::from_millis(1500));
        let mut late = 0;
        while let Ok(m) = p.hear() {
            late += usize::from(m.starts_with("charger "));
        }
        assert!(late <= 1, "{late}");
        drop(p);
        assert!(computer.join().unwrap().is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The demo as a computer for the app in an emulator, for the pictures in the README: see tools/phone-pictures.sh.
    /// PHONE is the port that leads to the app, and the key in the app.
    #[test]
    #[ignore = "only for pictures"]
    fn a_computer_for_the_emulator() {
        let Ok(phone) = std::env::var("PHONE") else { return };
        let (port, key) = phone.split_once(' ').unwrap();
        let key = pair::Key::from_text(key).unwrap();
        let dir = std::env::temp_dir().join(format!("battery-manager-pictures-{}", std::process::id()));
        let s = shared(Some(dir.clone()), egui::Context::default()).unwrap();
        save_key(&s, &key).unwrap();
        crate::demo::fill(&s).unwrap();
        run(&s, crate::demo::run);
        // the app may still be starting; when it is closed, this is over
        let t = (0..60).find_map(|_| {
            std::thread::sleep(Duration::from_millis(500));
            pair::Talk::start(Ipv4Addr::LOCALHOST, port.parse().unwrap(), &key, NAME).ok()
        });
        let end = t.map(|t| hold(&s, t, &key));
        let _ = std::fs::remove_dir_all(dir);
        assert!(end.is_some(), "the app doesn't answer");
    }

    #[test]
    fn live_goes_through_the_file() {
        let state = parse(&packet(&[("2", true, "Cycle", "Discharging", 60, 1.2, 0.25, 0.0, 250.0)]));
        let phone =
            Phone { paired: true, connected: true, offer: None, seen: Some(("Phone".into(), 5.5)), version: Some(pair::Version::own()) };
        let guess = HashMap::from([("3".to_string(), "abc".to_string())]);
        for (cable, folder) in [
            (Some(Cable::Connected), Some(Ok(7.5))),
            (Some(Cable::Refused("no".into())), Some(Err("gone".to_string()))),
            (Some(Cable::None), None),
            (Some(Cable::NoDriver), None),
            (None, None),
        ] {
            let l = Live {
                state: state.clone(),
                at: Some(3.5),
                cable: cable.clone(),
                folder: folder.clone(),
                phone: phone.clone(),
                broker: folder.clone(),
                guess: guess.clone(),
                recorder: Some((1.0, now())),
            };
            let m = Live::from_json(&serde_json::from_str(&l.to_json().to_string()).unwrap());
            assert_eq!(m.phone.version, phone.version);
            assert_eq!(
                (m.state, m.at, m.cable, m.folder, m.phone.paired && m.phone.connected, m.phone.seen, m.guess, m.recorder.map(|r| r.0)),
                (state.clone(), l.at, cable, folder, true, phone.seen.clone(), guess.clone(), Some(1.0))
            );
        }
        let nothing = Live::from_json(&json!({}));
        assert!(nothing.state.is_none() && !nothing.recording());
    }
}
