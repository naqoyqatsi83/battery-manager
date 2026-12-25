//! Everything that happens behind the window: the charger, the common folder and the phone, each in its own thread, so that
//! neither a sleeping network drive nor a phone that is not there can hold up the rest.
use battery_core::charger::State;
use battery_core::port::{Cable, Port};
use battery_core::store::{Result, Store};
use battery_core::{diary, find, pair};
use eframe::egui;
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
}

#[derive(Default, Clone)]
pub struct Phone {
    pub paired: bool,
    /// The key on offer, while the QR code is shown.
    pub offer: Option<pair::Key>,
    /// Name, and when it was here last.
    pub seen: Option<(String, f64)>,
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

pub fn start(dir: Option<PathBuf>, ctx: egui::Context) -> Result<Arc<Shared>> {
    let store = match &dir {
        Some(d) => {
            std::fs::create_dir_all(d)?;
            Store::open(&d.join("history.db"))?
        }
        None => Store::in_memory()?,
    };
    let live = Live { at: store.last_heard()?, ..Live::default() };
    let shared = Arc::new(Shared { store: Mutex::new(store), live: Mutex::new(live), changed: AtomicU64::new(1), dir, ctx });
    let run = |f: fn(&Shared)| {
        let s = shared.clone();
        std::thread::spawn(move || f(&s));
    };
    if shared.dir.is_some() {
        shared.live().phone.paired = load_key(&shared).is_some();
        run(listen);
        run(folder);
        run(phone);
    } else {
        crate::demo::fill(&shared)?;
        run(crate::demo::run);
    }
    Ok(shared)
}

fn listen(s: &Shared) {
    let mut port = Port::default();
    loop {
        for state in port.listen() {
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
    s.live().cable = Some(Cable::Connected);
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
    let new = file.with_extension("new");
    let _ = std::fs::remove_file(&new);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    std::io::Write::write_all(&mut o.open(&new)?, key.to_text().as_bytes())?;
    std::fs::rename(new, file)
}

/// The phone only answers while its app is open. Its last address is asked often, the whole network seldom, except while the
/// QR code is shown.
fn phone(s: &Shared) {
    let (mut last, mut searched) = (None::<Ipv4Addr>, None::<Instant>);
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let offer = s.live().phone.offer.clone();
        let Some(key) = offer.clone().or_else(|| load_key(s)) else { continue };
        let mut here = last.map_or_else(Vec::new, |a| find::ask(&[a], 1).unwrap_or_default());
        let wait = Duration::from_secs(if offer.is_some() {
            0
        } else if last.is_some() {
            300
        } else {
            30
        });
        if here.is_empty() && searched.is_none_or(|t| t.elapsed() >= wait) {
            here = find::search().unwrap_or_default();
            searched = Some(Instant::now());
        }
        for p in here {
            let Ok(mut t) = pair::talk(p, &key, "Battery manager on the computer") else { continue };
            last = Some(p);
            if offer.is_some() {
                if let Err(e) = save_key(s, &key) {
                    eprintln!("the key can't be saved: {e}");
                    continue;
                }
                let mut l = s.live();
                (l.phone.offer, l.phone.paired) = (None, true);
            }
            s.live().phone.seen = Some((t.phone.clone(), now()));
            let done = t.scans().and_then(|all| {
                for x in &all {
                    let numbers: Vec<i64> = x.batteries.iter().map(|&n| n.into()).collect();
                    // one that makes no sense is dropped: it won't get better by asking again
                    if let Err(e) = s.store().scan(x.id as i64, x.time as f64, &numbers) {
                        eprintln!("scan {}: {e}", x.id);
                    }
                }
                t.got(&all).map(|_| all.len())
            });
            if matches!(done, Ok(n) if n > 0) { s.touch() } else { s.ctx.request_repaint() }
        }
    }
}
