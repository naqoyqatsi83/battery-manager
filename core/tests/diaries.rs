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
