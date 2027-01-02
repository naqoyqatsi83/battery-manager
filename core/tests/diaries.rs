//! Several computers with one common folder.
use battery_core::charger::{parse, pretend::Values, pretend::packet};
use battery_core::diary::{exchange, join};
use battery_core::store::{Battery, Model, Store};
use std::fs;
use std::path::{Path, PathBuf};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let f = std::env::temp_dir().join(format!("battery-diary-{}-{name}", std::process::id()));
        fs::create_dir_all(&f).unwrap();
        join(&f).unwrap();
        Folder(f)
    }
    fn diary(&self, s: &Store, n: u32) -> PathBuf {
        self.0.join(format!("diary-{}-{n:04}.jsonl", s.device()))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn new() -> Store {
    Store::in_memory().unwrap()
}

fn model() -> Model {
    Model { id: String::new(), vendor: "Acme".into(), name: "Ready".into(), size: "AA".into(), tech: "NiMH".into(), rated: 2000 }
}

fn add(s: &mut Store, no: i64) -> Battery {
    let m = s.save_model(&model()).unwrap();
    s.add(&m, 1, no, false, "", "", "").unwrap().remove(0)
}

fn say(s: &mut Store, t: f64, slots: &[Values]) {
    s.packet(t, &parse(&packet(slots)).unwrap()).unwrap();
}

/// One finished charge in slot 1.
fn charge(s: &mut Store, t: f64) -> String {
    for i in 0..20 {
        say(
            s,
            t + f64::from(i) * 60.0,
            &[("1", true, "Charge", "Charging", i as u16, 1.3 + f64::from(i) / 100.0, 0.5, f64::from(i) * 8.5, 0.0)],
        );
    }
    say(s, t + 1200.0, &[("1", false, "Charge", "Ready", 20, 1.44, 0.0, 170.0, 0.0)]);
    let id = s.open_sessions()["1"].id.clone();
    say(s, t + 1300.0, &[]);
    id
}

/// A 9 V block in slot A, and a round battery next to it.
fn block(s: &mut Store, t: f64) -> [String; 2] {
    let one = |i: u16, mode, a, c, d| {
        let round = ("1", true, "Cycle", "Charging", i, 1.35, 0.5, f64::from(i) * 8.0, 0.0);
        vec![("A", mode != "Ready", "Cycle", mode, i, 9.2, a, c, d), round]
    };
    for i in 0..10u16 {
        say(s, t + f64::from(i) * 60.0, &one(i, "Charging", 0.0225, f64::from(i) * 0.375, 0.0));
    }
    say(s, t + 600.0, &one(10, "Discharging", 0.02, 3.5, 150.0));
    say(s, t + 660.0, &one(11, "Charging", 0.0225, 0.5, 190.0));
    say(s, t + 720.0, &one(12, "Ready", 0.0, 210.0, 190.0));
    let id = ["A", "1"].map(|x| s.open_sessions()[x].id.clone());
    say(s, t + 800.0, &[]);
    id
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn block_is_right(s: &Store, [nine, round]: &[String; 2]) {
    let all = s.sessions(None).unwrap();
    let one = |id: &String| all.iter().find(|x| x.id == *id).unwrap();
    assert!(close(one(nine).charged, 210.0) && close(one(nine).discharged, 190.0) && close(one(nine).capacity.unwrap(), 190.0), "{all:?}");
    let x = s.samples(nine).unwrap();
    assert!(close(x[0].a, 0.0225) && close(x[4].charged, 1.5) && close(x.last().unwrap().discharged, 190.0) && close(x[0].v, 9.2), "{x:?}");
    // nothing happens to the others
    assert!(close(one(round).charged, 96.0) && close(s.samples(round).unwrap()[3].a, 0.5));
}

#[test]
fn blocks_recorded_ten_times_too_high() {
    let f = Folder::new("block");
    let file = f.0.join("history.db");
    let mut a = Store::open(&file).unwrap();
    let ids = block(&mut a, 1000.0);
    block_is_right(&a, &ids);
    exchange(&mut a, &f.0).unwrap();
    let diary = f.diary(&a, 1);
    drop(a);
    // as version 0.7.0 has stored it
    let db = rusqlite::Connection::open(&file).unwrap();
    db.execute("UPDATE session SET charged=charged*10, discharged=discharged*10, capacity=capacity*10 WHERE slot='A'", []).unwrap();
    db.execute("UPDATE sample SET a=a*10, charged=charged*10, discharged=discharged*10 WHERE session=?", [&ids[0]]).unwrap();
    drop(db);
    // corrected once, and not again
    for _ in 0..3 {
        block_is_right(&Store::open(&file).unwrap(), &ids);
    }
    // The other computer got the new version in the middle of the charge, and the old one here took over both parts. Between
    // them, and at the end, are points without a current.
    let db = rusqlite::Connection::open(&file).unwrap();
    let part = "UPDATE sample SET a=a*10, charged=charged*10, discharged=discharged*10 WHERE session=? AND t<1300";
    assert!(db.execute(part, [&ids[0]]).unwrap() > 3);
    drop(db);
    for _ in 0..3 {
        block_is_right(&Store::open(&file).unwrap(), &ids);
    }
    // what a new version has written arrives as it is
    let mut b = new();
    exchange(&mut b, &f.0).unwrap();
    block_is_right(&b, &ids);
    // and what an old one has written gets right on the way
    let old: Vec<String> = fs::read_to_string(&diary)
        .unwrap()
        .lines()
        .map(|l| {
            let mut e: serde_json::Value = serde_json::from_str(l).unwrap();
            let ten = |x: &mut serde_json::Value| {
                if let Some(n) = x.as_f64() {
                    *x = (n * 10.0).into();
                }
            };
            if e.as_object_mut().unwrap().remove("block").is_some() {
                for r in e["samples"].as_array_mut().into_iter().flatten() {
                    [2, 3, 4].into_iter().for_each(|i| ten(&mut r[i]));
                }
                if e["session"].is_object() {
                    ["charged", "discharged", "capacity"].into_iter().for_each(|k| ten(&mut e["session"][k]));
                }
            }
            e.to_string() + "\n"
        })
        .collect();
    fs::write(&diary, old.concat()).unwrap();
    let mut c = new();
    exchange(&mut c, &f.0).unwrap();
    block_is_right(&c, &ids);
}

/// Two rounds, one computer after the other.
fn both(a: &mut Store, b: &mut Store, f: &Path) {
    for _ in 0..2 {
        exchange(a, f).unwrap();
        exchange(b, f).unwrap();
    }
}

fn same(a: &Store, b: &Store) {
    assert_eq!(a.models().unwrap(), b.models().unwrap());
    assert_eq!(a.batteries().unwrap(), b.batteries().unwrap());
    assert_eq!(a.sessions(None).unwrap(), b.sessions(None).unwrap());
}

#[test]
fn everything_arrives_on_both_sides() {
    let f = Folder::new("both");
    let (mut a, mut b) = (new(), new());
    let one = add(&mut a, 1);
    let s = charge(&mut a, 1000.0);
    a.assign(&s, Some(&one.id)).unwrap();
    add(&mut b, 2);
    charge(&mut b, 9000.0);
    both(&mut a, &mut b, &f.0);
    same(&a, &b);
    assert_eq!((b.batteries().unwrap().len(), b.models().unwrap().len(), b.sessions(Some(&one.id)).unwrap().len()), (2, 1, 1));
    let (x, y) = (a.samples(&s).unwrap(), b.samples(&s).unwrap());
    assert_eq!((x.len(), y.len(), x.last().unwrap().charged, y.last().unwrap().charged), (21, 21, 170.0, 170.0));
    let again = exchange(&mut a, &f.0).unwrap();
    assert_eq!((again.read, again.written), (0, 0));
    // a new computer learns everything from the folder
    let mut c = new();
    exchange(&mut c, &f.0).unwrap();
    same(&a, &c);
}

#[test]
fn different_fields_changed_on_both_sides_are_both_kept() {
    let f = Folder::new("fields");
    let (mut a, mut b) = (new(), new());
    let mut x = add(&mut a, 1);
    both(&mut a, &mut b, &f.0);
    let mut y = x.clone();
    x.note = "torch".into();
    y.retired = true;
    a.save_battery(&x).unwrap();
    b.save_battery(&y).unwrap();
    both(&mut a, &mut b, &f.0);
    same(&a, &b);
    let r = &a.batteries().unwrap()[0];
    assert_eq!((&*r.note, r.retired), ("torch", true));
}

#[test]
fn correction_on_the_other_computer_wins() {
    let f = Folder::new("correction");
    let (mut a, mut b) = (new(), new());
    let (one, two) = (add(&mut a, 1), add(&mut a, 2));
    let s = charge(&mut a, 1000.0);
    a.assign(&s, Some(&one.id)).unwrap();
    both(&mut a, &mut b, &f.0);
    b.assign(&s, Some(&two.id)).unwrap();
    both(&mut a, &mut b, &f.0);
    same(&a, &b);
    assert_eq!(a.sessions(None).unwrap()[0].battery, Some(two.id));
    b.remove_session(&s, true).unwrap();
    both(&mut a, &mut b, &f.0);
    same(&a, &b);
    assert_eq!((a.sessions(None).unwrap().len(), a.removed().unwrap().len()), (0, 1));
}

#[test]
fn same_number_twice_is_a_question() {
    let f = Folder::new("number");
    let (mut a, mut b) = (new(), new());
    add(&mut a, 7);
    let mut mine = add(&mut b, 7);
    both(&mut a, &mut b, &f.0);
    assert_eq!((a.conflicts().unwrap().len(), b.conflicts().unwrap().len()), (1, 1));
    mine.no = 8;
    b.save_battery(&mine).unwrap();
    both(&mut a, &mut b, &f.0);
    same(&a, &b);
    assert_eq!(a.conflicts().unwrap(), []);
}

#[test]
fn half_a_line_waits_and_garbage_is_skipped() {
    let f = Folder::new("half");
    let (mut a, mut b) = (new(), new());
    add(&mut a, 1);
    exchange(&mut a, &f.0).unwrap();
    let file = f.diary(&a, 1);
    let whole = fs::read(&file).unwrap();
    for cut in 0..whole.len() {
        // as if the sync program was still copying
        fs::write(&file, &whole[..cut]).unwrap();
        assert_eq!(exchange(&mut b, &f.0).unwrap().damaged, 0);
    }
    fs::write(&file, &whole).unwrap();
    exchange(&mut b, &f.0).unwrap();
    same(&a, &b);
    let lines = [&whole[..], b"not json\n{\"v\":1}\n[1]\n"].concat();
    fs::write(&file, lines).unwrap();
    assert_eq!(exchange(&mut b, &f.0).unwrap().damaged, 3);
    same(&a, &b);
}

#[test]
fn newer_format_waits() {
    let f = Folder::new("newer");
    let mut b = new();
    let file = f.0.join("diary-00112233aabbccdd-0001.jsonl");
    fs::write(&file, "{\"v\":2,\"t\":5,\"set\":\"battery\",\"id\":\"x\",\"data\":{\"no\":1}}\n").unwrap();
    for _ in 0..2 {
        let e = exchange(&mut b, &f.0).unwrap();
        assert_eq!((e.newer, e.read), (1, 0));
    }
}

#[test]
fn network_drive_that_is_not_there() {
    let f = Folder::new("gone");
    let mut a = new();
    add(&mut a, 1);
    let empty = f.0.join("empty");
    fs::create_dir(&empty).unwrap();
    assert!(exchange(&mut a, &empty).is_err());
    assert_eq!(fs::read_dir(&empty).unwrap().count(), 0);
    // nothing was lost: with the folder back, everything is written
    assert_eq!(exchange(&mut a, &f.0).unwrap().written, 2);
}

#[test]
fn own_files_lost_or_broken_are_written_again() {
    let f = Folder::new("lost");
    let (mut a, mut b) = (new(), new());
    add(&mut a, 1);
    charge(&mut a, 1000.0);
    exchange(&mut a, &f.0).unwrap();
    let file = f.diary(&a, 1);
    let whole = fs::read(&file).unwrap();
    fs::write(&file, &whole[..whole.len() / 2]).unwrap();
    exchange(&mut b, &f.0).unwrap();
    exchange(&mut a, &f.0).unwrap();
    assert_eq!(fs::read(&file).unwrap(), whole);
    fs::remove_file(&file).unwrap();
    add(&mut a, 2);
    both(&mut a, &mut b, &f.0);
    same(&a, &b);
    // left behind by a crash in the middle of writing
    let good = fs::read(&file).unwrap();
    fs::write(&file, [&good[..], b"{\"half"].concat()).unwrap();
    add(&mut a, 3);
    both(&mut a, &mut b, &f.0);
    same(&a, &b);
}

#[test]
fn long_diaries_are_several_files() {
    let f = Folder::new("long");
    let (mut a, mut b) = (new(), new());
    let m = a.save_model(&model()).unwrap();
    let mut x = a.add(&m, 1, 1, false, "", "", "").unwrap().remove(0);
    for i in 0..4000 {
        x.note = format!("{i} {}", "long ".repeat(80));
        a.save_battery(&x).unwrap();
        if i % 1000 == 0 {
            exchange(&mut a, &f.0).unwrap();
        }
    }
    both(&mut a, &mut b, &f.0);
    same(&a, &b);
    let first = fs::read(f.diary(&a, 1)).unwrap();
    assert!((1_000_000..1_001_000).contains(&first.len()) && f.diary(&a, 2).exists() && !f.diary(&a, 3).exists());
    // written again they are cut at the same places
    fs::remove_file(f.diary(&a, 1)).unwrap();
    exchange(&mut a, &f.0).unwrap();
    assert_eq!(fs::read(f.diary(&a, 1)).unwrap(), first);
}

#[test]
fn any_order_gives_the_same() {
    // three computers, changes everywhere, and folders that are reachable only now and then
    let f = Folder::new("order");
    let mut all = [new(), new(), new()];
    let mut dice = 7u32;
    let mut roll = |n: u32| {
        dice = dice.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (dice >> 16) % n
    };
    for step in 0..400 {
        let s = &mut all[roll(3) as usize];
        match roll(4) {
            0 => drop(exchange(s, &f.0).unwrap()),
            1 => {
                let no = s.next_number().unwrap();
                add(s, no);
            }
            2 => {
                let mut b = s.batteries().unwrap();
                if !b.is_empty() {
                    let mut x = b.swap_remove(roll(b.len() as u32) as usize);
                    x.note = format!("step {step}");
                    x.retired = roll(2) == 1;
                    s.save_battery(&x).unwrap();
                }
            }
            _ => drop(charge(s, f64::from(step) * 5000.0)),
        }
    }
    for _ in 0..2 {
        for s in &mut all {
            exchange(s, &f.0).unwrap();
        }
    }
    same(&all[0], &all[1]);
    same(&all[1], &all[2]);
    assert!(all[0].batteries().unwrap().len() > 20);
}

// ---- one computer with two systems ----

/// Two systems that hear the same charger, one after the other.
struct Two {
    f: Folder,
    all: [Store; 2],
}

impl Two {
    fn new(name: &str) -> Two {
        let mut t = Two { f: Folder::new(name), all: [new(), new()] };
        for s in &mut t.all {
            s.set("folder", "somewhere").unwrap();
            s.set_charger(Some("0001"));
        }
        t
    }
    /// `from` to `to` in minutes, a packet every ten seconds.
    fn hear(&mut self, who: usize, from: u16, to: u16, row: impl Fn(u16) -> Values) {
        for i in u32::from(from) * 6..u32::from(to) * 6 {
            say(&mut self.all[who], 100_000.0 + f64::from(i) * 10.0, &[row((i / 6) as u16)]);
        }
    }
    fn exchange(&mut self) {
        for _ in 0..2 {
            for s in &mut self.all {
                exchange(s, &self.f.0).unwrap();
            }
        }
    }
    fn battery(&mut self, who: usize, no: i64) -> String {
        let id = add(&mut self.all[who], no).id;
        let session = self.all[who].open_sessions()["1"].id.clone();
        self.all[who].assign(&session, Some(&id)).unwrap();
        id
    }
}

/// A cycle: an hour of charging, five of discharging, and two of charging.
fn cycle(m: u16) -> Values {
    let x = f64::from(m);
    match m {
        0..60 => ("1", true, "Cycle", "Charging", m, 1.4, 0.5, x * 8.0, 0.0),
        60..360 => ("1", true, "Cycle", "Discharging", m, 1.2, 0.3, 480.0, (x - 60.0) * 5.0),
        360..480 => ("1", true, "Cycle", "Charging", m, 1.4, 0.8, (x - 360.0) * 13.0, 1500.0),
        _ => ("1", false, "Cycle", "Ready", 480, 1.45, 0.0, 1560.0, 1500.0),
    }
}

#[test]
fn a_charge_goes_on_in_the_other_system() {
    // when the first system stops, the second one starts, and the first one is there again
    for (off, on, back) in [(30, 33, 200), (100, 104, 300), (350, 365, 400), (100, 500, 600), (400, 404, 500), (40, 370, 470)] {
        let mut t = Two::new(&format!("there-{off}-{on}"));
        t.hear(0, 0, 1, cycle);
        let b = t.battery(0, 7);
        t.hear(0, 1, off, cycle);
        t.exchange();
        t.hear(1, on, back, cycle);
        assert_eq!(t.all[1].open_sessions()["1"].battery.as_ref(), Some(&b), "{off} {on}");
        // the phone knows the charge by the same name, so it isn't told twice
        let first = t.all[0].open_sessions()["1"].id.clone();
        let named: Vec<_> = [t.all[1].steps().unwrap(), t.all[1].finished().unwrap()].concat();
        assert!(named.iter().all(|x| x.0.split(':').next() == Some(&*first)), "{named:?}");
        t.exchange();
        t.hear(0, back + 3, 500.max(back + 10), cycle);
        say(&mut t.all[0], 200_000.0, &[]);
        t.exchange();
        same(&t.all[0], &t.all[1]);
        let s = t.all[1].sessions(None).unwrap();
        assert_eq!(s.len(), 1, "{off} {on} {back}: {s:?}");
        let s = &s[0];
        assert_eq!((s.started, s.capacity, s.charged, s.battery.as_ref()), (100_000.0, Some(1500.0), 1560.0, Some(&b)), "{off} {on}");
        assert!(s.ended.is_some() && s.mode == "Ready");
        // the curve has all parts, whichever system shows it
        let x = t.all[1].samples(&s.id).unwrap();
        assert!(x.first().unwrap().t == 100_000.0 && x.last().unwrap().charged == 1560.0 && x.is_sorted_by(|a, b| a.t <= b.t));
        assert_eq!(t.all[1].capacities().unwrap()[&b], 1500.0);
        t.all[1].remove_session(&s.id, true).unwrap();
        assert_eq!((t.all[1].sessions(None).unwrap().len(), t.all[1].removed().unwrap().len()), (0, 1));
    }
}

#[test]
fn another_battery_in_the_meantime() {
    let mut t = Two::new("meantime");
    let first = |m: u16| {
        if m < 30 {
            ("1", true, "Charge", "Charging", m, 1.4, 0.5, f64::from(m) * 8.0, 0.0)
        } else {
            ("1", false, "Charge", "Ready", 30, 1.5, 0.0, 240.0, 0.0)
        }
    };
    t.hear(0, 0, 1, first);
    let b = t.battery(0, 7);
    t.hear(0, 1, 40, first);
    t.exchange();
    // the first system is off when a cycle begins in the same slot, and only sees its end
    let second = |m: u16| cycle(m - 100);
    t.hear(1, 100, 600, second);
    assert_eq!(t.all[1].open_sessions()["1"].battery, None);
    // not even known from the folder yet
    t.hear(0, 610, 620, second);
    t.exchange();
    for s in &t.all {
        let of = s.sessions(Some(&b)).unwrap();
        assert_eq!((of.len(), of[0].charged, of[0].minutes, of[0].capacity), (1, 240.0, 30, None));
        assert!(of[0].ended.is_some(), "it isn't in any more");
    }
}

#[test]
fn two_chargers_are_not_mixed_up() {
    let mut t = Two::new("chargers");
    t.all[1].set_charger(Some("0002"));
    t.hear(0, 0, 50, cycle);
    t.exchange();
    t.hear(1, 51, 60, cycle);
    t.hear(0, 50, 60, cycle);
    t.exchange();
    let s = t.all[0].sessions(None).unwrap();
    assert_eq!((s.len(), s.iter().filter(|s| s.ended.is_none()).count()), (2, 2));
}

#[test]
fn what_is_in_the_charger_of_another_computer() {
    let mut t = Two::new("elsewhere");
    t.hear(0, 0, 50, cycle);
    t.exchange();
    let there = |t: &Two, who: usize, since: f64| t.all[who].elsewhere(since).unwrap().len();
    assert_eq!((there(&t, 0, 0.0), there(&t, 1, 0.0)), (0, 1));
    // too long ago
    assert_eq!(there(&t, 1, 100_000.0 + 51.0 * 60.0), 0);
    // the same charger, heard here later with only another slot in use: the battery is out
    let other = |m: u16| ("3", true, "Charge", "Charging", m, 1.4, 0.5, 5.0, 0.0);
    t.hear(1, 55, 56, other);
    assert_eq!(there(&t, 1, 0.0), 0);
    // another charger says nothing about the first one
    let mut t = Two::new("elsewhere-2");
    t.all[1].set_charger(Some("0002"));
    t.hear(0, 0, 50, cycle);
    t.exchange();
    t.hear(1, 55, 56, other);
    assert_eq!(there(&t, 1, 0.0), 1);
    // empty, but still another charger
    say(&mut t.all[1], 103_900.0, &[]);
    assert_eq!(there(&t, 1, 0.0), 1);
    // out, and noticed
    say(&mut t.all[0], 104_000.0, &[]);
    t.exchange();
    assert_eq!(there(&t, 1, 0.0), 0);
}

/// What the first computer learns from the second one: when, and "slot battery" for each slot that isn't empty.
fn later(s: &Store) -> Option<(f64, Vec<String>)> {
    let (t, slots) = s.later().unwrap()?;
    Some((t, slots.values().map(|s| format!("{} {}", s.slot, s.battery.as_deref().unwrap_or("?"))).collect()))
}

#[test]
fn the_other_system_has_heard_the_charger_later() {
    let mut t = Two::new("later");
    t.hear(0, 0, 50, cycle);
    let first = t.battery(0, 7);
    t.exchange();
    assert_eq!((later(&t.all[0]), later(&t.all[1])), (None, None), "the second one never had a charger");
    // another battery in another slot: the first one is out, although this computer never saw it go
    let other = |m: u16| ("3", true, "Charge", "Charging", m - 60, 1.4, 0.5, f64::from(m), 0.0);
    t.hear(1, 60, 70, other);
    t.exchange();
    let (at, inside) = later(&t.all[0]).unwrap();
    assert!(at > 100_000.0 + 60.0 * 60.0 && inside == ["3 ?"], "{at} {inside:?}");
    assert_eq!(t.all[0].open_sessions()["1"].battery.as_ref(), Some(&first), "only what is shown changes");
    assert_eq!(later(&t.all[1]), None);
    // taken out there
    say(&mut t.all[1], 106_000.0, &[]);
    t.exchange();
    assert_eq!(later(&t.all[0]).unwrap().1, [""; 0]);
    // heard here again: this computer knows best
    t.hear(0, 120, 121, |m| cycle(m - 120));
    assert_eq!(later(&t.all[0]), None);
    // and an empty charger counts as heard, too
    let mut t = Two::new("later-empty");
    t.hear(0, 0, 50, cycle);
    t.exchange();
    t.hear(1, 60, 70, other);
    t.exchange();
    say(&mut t.all[0], 106_000.0, &[]);
    assert_eq!(later(&t.all[0]), None);
}

#[test]
fn a_charge_that_went_on_there_is_still_the_same() {
    let mut t = Two::new("later-on");
    t.hear(0, 0, 50, cycle);
    let b = t.battery(0, 7);
    t.exchange();
    t.hear(1, 53, 200, cycle);
    t.exchange();
    let (_, slots) = t.all[0].later().unwrap().unwrap();
    let (here, there) = (&t.all[0].open_sessions()["1"], &slots["1"]);
    assert_eq!((slots.len(), there.battery.as_ref(), there.started), (1, Some(&b), here.started));
    assert!(there.minutes > here.minutes);
}

#[test]
fn another_charger_says_nothing_about_this_one() {
    let mut t = Two::new("later-two");
    t.all[1].set_charger(Some("0002"));
    t.hear(0, 0, 50, cycle);
    t.hear(1, 60, 70, cycle);
    t.exchange();
    assert_eq!((later(&t.all[0]), later(&t.all[1])), (None, None));
}

#[test]
fn an_empty_charger_is_not_forgotten() {
    let mut t = Two::new("empty");
    t.hear(0, 0, 50, cycle);
    t.exchange();
    assert_eq!((t.all[1].last_heard().unwrap(), t.all[1].elsewhere(0.0).unwrap().len()), (None, 1));
    // the batteries were taken out while the computer was started with its other system
    say(&mut t.all[1], 104_000.0, &[]);
    say(&mut t.all[1], 104_010.0, &[]);
    assert_eq!((t.all[1].last_heard().unwrap(), t.all[1].elsewhere(0.0).unwrap().len()), (Some(104_000.0), 0));
    say(&mut t.all[1], 104_040.0, &[]);
    assert_eq!(t.all[1].last_heard().unwrap(), Some(104_040.0));
    // something is in again: that is newer
    t.hear(1, 80, 81, |m| cycle(m - 80));
    assert_eq!(t.all[1].last_heard().unwrap(), Some(104_850.0));
    say(&mut t.all[1], 104_860.0, &[]);
    assert_eq!(t.all[1].last_heard().unwrap(), Some(104_860.0));
}

#[test]
fn the_temperature_comes_along() {
    let mut t = Two::new("temperature");
    for i in 0..20u16 {
        let mut p = packet(&[cycle(i)]);
        // the second system's cable, or another charger, may not know it
        p[13..15].copy_from_slice(&(if i < 10 { 500 + i } else { 0 }).to_be_bytes());
        t.all[0].packet(100_000.0 + f64::from(i) * 60.0, &parse(&p).unwrap()).unwrap();
    }
    say(&mut t.all[0], 101_300.0, &[]);
    t.exchange();
    let of = |s: &Store| {
        let id = s.sessions(None).unwrap()[0].id.clone();
        s.samples(&id).unwrap().iter().map(|x| x.temperature).collect::<Vec<_>>()
    };
    let want: Vec<_> = (0..20).map(|i| (i < 10).then_some(500 + i)).collect();
    assert_eq!((of(&t.all[0]), of(&t.all[1])), (want.clone(), want));
}

#[test]
fn a_diary_from_a_version_without_temperature() {
    let mut t = Two::new("no-temperature");
    let from = "0123456789abcdef";
    let lines = [
        r#"{"v":1,"id":"aa","from":1000.0,"samples":[[0.0,1.3,0.5,0.0,0.0,"Charging"],[60.0,1.4,0.5,8.0,0.0,"Charging"]]}"#,
        r#"{"v":1,"id":"aa","session":{"slot":"1","started":1000.0,"seen":1060.0,"ended":1060.0,"chemistry":"NiMH","program":"Charge","mode":"Charging","minutes":1,"charged":8.0,"discharged":0.0,"capacity":null,"error":false}}"#,
    ];
    fs::write(t.f.0.join(format!("diary-{from}-0001.jsonl")), lines.join("\n") + "\n").unwrap();
    t.exchange();
    let x = t.all[0].samples("aa").unwrap();
    assert_eq!((x.len(), x[1].charged, x[1].temperature), (2, 8.0, None));
}

#[test]
fn folder_or_right_time_come_later() {
    let mut t = Two::new("later");
    t.hear(0, 0, 40, cycle);
    // the first minutes without the folder
    t.hear(1, 43, 45, cycle);
    assert_eq!(t.all[1].sessions(None).unwrap().len(), 1);
    t.exchange();
    t.hear(1, 45, 46, cycle);
    let s = t.all[1].sessions(None).unwrap();
    assert_eq!((s.len(), s[0].started), (1, 100_000.0));
    // an hour behind, until the time is set
    let mut t = Two::new("zone");
    t.hear(0, 0, 40, cycle);
    t.exchange();
    for i in 0..6 {
        say(&mut t.all[1], 100_000.0 + 43.0 * 60.0 - 3600.0 + f64::from(i) * 10.0, &[cycle(43)]);
    }
    assert_eq!(t.all[1].sessions(None).unwrap().len(), 2);
    t.hear(1, 44, 46, cycle);
    assert_eq!(t.all[1].sessions(None).unwrap().len(), 1);
}

#[test]
fn points_from_before_the_right_time_are_left_out() {
    // behind by less than the first part's length, and by more
    for behind in [1200.0, 7200.0] {
        let mut t = Two::new(&format!("behind-{behind}"));
        t.hear(0, 0, 40, cycle);
        t.exchange();
        for i in 0..6 {
            say(&mut t.all[1], 100_000.0 + 43.0 * 60.0 - behind + f64::from(i) * 10.0, &[cycle(43)]);
        }
        t.hear(1, 44, 50, cycle);
        t.exchange();
        for s in &t.all {
            let all = s.sessions(None).unwrap();
            assert_eq!(all.len(), 1);
            let x = s.samples(&all[0].id).unwrap();
            assert_eq!(x[0].t, 100_000.0);
            assert!(x.is_sorted_by(|a, b| a.t <= b.t && a.charged <= b.charged), "{behind}: {x:?}");
            assert_eq!(x.last().unwrap().charged, 49.0 * 8.0);
        }
    }
    // the first system's clock was two minutes ahead: nothing gets lost
    let mut t = Two::new("ahead");
    for i in 0..240 {
        say(&mut t.all[0], 100_120.0 + f64::from(i) * 10.0, &[cycle((i / 6) as u16)]);
    }
    t.exchange();
    t.hear(1, 40, 42, cycle);
    t.exchange();
    let all = t.all[1].sessions(None).unwrap();
    assert_eq!(all.len(), 1);
    assert!(t.all[1].samples(&all[0].id).unwrap().iter().any(|x| x.charged == 41.0 * 8.0));
}
