//! Batteries, sessions and scans, on one computer. Most cases happened like this on the first real days.
use battery_core::charger::{parse, pretend::Values, pretend::packet};
use battery_core::store::{Battery, Model, Store, warning};

struct Charger {
    s: Store,
    t: f64,
}

fn charging(slot: &'static str) -> Values {
    let (v, a) = if slot >= "A" { (9.1, 0.0225) } else { (1.3, 0.5) };
    (slot, true, "Charge", "Charging", 0, v, a, 0.0, 0.0)
}

impl Charger {
    fn new() -> Charger {
        Charger { s: Store::in_memory().unwrap(), t: 1000.0 }
    }
    fn say(&mut self, seconds: usize, slots: &[Values]) {
        for _ in 0..seconds {
            self.s.packet(self.t, &parse(&packet(slots)).unwrap()).unwrap();
            self.t += 1.0;
        }
    }
    fn batteries(&mut self, n: i64) -> Vec<Battery> {
        let m = self.s.save_model(&model("AA", "NiMH", 2000)).unwrap();
        self.s.add(&m, n, 1, true, "", "", "").unwrap()
    }
    /// slot -> number
    fn there(&self) -> Vec<(String, Option<i64>)> {
        let all = self.s.batteries().unwrap();
        let no = |id: &str| all.iter().find(|b| b.id == id).unwrap().no;
        self.s.open_sessions().values().map(|s| (s.slot.clone(), s.battery.as_deref().map(no))).collect()
    }
    fn guess(&self, slot: &str) -> Option<i64> {
        let id = self.s.guess(slot)?;
        Some(self.s.batteries().unwrap().iter().find(|b| b.id == id).unwrap().no)
    }
}

fn model(size: &str, tech: &str, rated: i64) -> Model {
    Model { id: String::new(), vendor: "Acme".into(), name: "Ready".into(), size: size.into(), tech: tech.into(), rated }
}

fn slots(x: &[(&str, Option<i64>)]) -> Vec<(String, Option<i64>)> {
    x.iter().map(|(s, n)| (s.to_string(), *n)).collect()
}

#[test]
fn in_full_and_out() {
    let mut c = Charger::new();
    // for half a minute the charger says that nothing is running yet
    c.say(30, &[("1", false, "Charge", "Charging", 0, 1.163, 0.5, 0.0, 0.0)]);
    c.say(30, &[("1", true, "Charge", "Charging", 56, 1.466, 0.512, 1418.69, 0.0)]);
    c.say(60, &[("1", false, "Charge", "Ready", 56, 1.443, 0.0, 1427.23, 0.0)]);
    let s = c.s.sessions(None).unwrap();
    assert_eq!((s.len(), &*s[0].mode, s[0].ended, s[0].charged, s[0].started), (1, "Ready", None, 1427.23, 1000.0));
    c.say(3, &[]);
    assert_eq!(c.s.sessions(None).unwrap()[0].ended, Some(1119.0));
}

#[test]
fn trickle_is_not_another_battery() {
    let mut c = Charger::new();
    c.say(5, &[("1", true, "Charge", "Charging", 56, 1.466, 0.512, 1418.69, 0.0)]);
    c.say(5, &[("1", false, "Charge", "Ready", 56, 1.443, 0.0, 1427.23, 0.0)]);
    c.t += 7200.0;
    c.say(60, &[("1", true, "Trickle", "Charging", 56, 1.40, 0.05, 1427.23, 0.0)]);
    let s = c.s.sessions(None).unwrap();
    assert_eq!((s.len(), s[0].program.as_deref(), &*s[0].mode, s[0].charged, s[0].ended), (1, Some("Charge"), "Ready", 1427.23, None));
}

#[test]
fn next_battery_in_the_slot_of_a_full_one() {
    let mut c = Charger::new();
    c.say(3, &[("1", false, "Charge", "Ready", 56, 1.443, 0.0, 1427.23, 0.0)]);
    c.say(3, &[charging("1")]);
    assert_eq!(c.s.sessions(None).unwrap().iter().map(|s| &*s.mode).collect::<Vec<_>>(), ["Charging", "Ready"]);
}

#[test]
fn capacity_is_the_last_full_discharge() {
    let mut c = Charger::new();
    for (d, before) in [(1500.0, None), (1650.0, Some(1500.0))] {
        c.say(20, &[("2", true, "Alive", "Charging", 100, 1.4, 0.5, 1900.0, 0.0)]);
        assert_eq!(c.s.sessions(None).unwrap()[0].capacity, before);
        c.say(20, &[("2", true, "Alive", "Discharging", 200, 1.1, 0.5, 1900.0, d)]);
    }
    c.say(20, &[("2", true, "Alive", "Charging", 300, 1.4, 0.5, 10.0, 0.0)]);
    assert_eq!(c.s.sessions(None).unwrap()[0].capacity, Some(1650.0));
}

#[test]
fn current_of_a_measurement() {
    let mut c = Charger::new();
    for m in 0..=120u16 {
        c.say(1, &[("2", true, "Cycle", "Discharging", m, 1.2, 0.5, 0.0, f64::from(m) * 500.0 / 60.0)]);
        c.t += 59.0;
    }
    let id = c.s.open_sessions()["2"].id.clone();
    assert!((c.s.measured_with(&id).unwrap().unwrap() - 0.5).abs() < 0.001);
    c.say(1, &[]);
    c.say(1, &[charging("2")]);
    let id = c.s.open_sessions()["2"].id.clone();
    assert_eq!(c.s.measured_with(&id).unwrap(), None);
}

#[test]
fn plain_discharge_and_pulling_it_out_measure_nothing() {
    let mut c = Charger::new();
    let row = |slot, program| (slot, true, program, "Discharging", 10, 1.1, 0.5, 0.0, 400.0);
    c.say(20, &[row("1", "Discharge"), row("2", "Cycle"), row("3", "Check")]);
    c.say(5, &[("1", false, "Discharge", "Ready", 11, 1.0, 0.0, 0.0, 420.0), ("3", true, "Check", "Charging", 11, 1.1, 0.5, 1.0, 420.0)]);
    assert!(c.s.sessions(None).unwrap().iter().all(|s| s.capacity.is_none()));
}

#[test]
fn same_battery_after_a_pause_and_another_one() {
    let mut c = Charger::new();
    for (minutes, sessions) in [(30, 1), (35, 1), (2, 2)] {
        c.say(5, &[("1", true, "Charge", "Charging", minutes, 1.4, 0.5, 200.0, 0.0)]);
        assert_eq!(c.s.sessions(None).unwrap().len(), sessions);
        c.t += 300.0;
    }
}

#[test]
fn refused() {
    let mut c = Charger::new();
    c.say(5, &[charging("1")]);
    c.say(1, &[("1", false, "Error", "Error", 0, 1.5, 0.0, 0.0, 0.0)]);
    assert!(c.s.sessions(None).unwrap()[0].error);
}

#[test]
fn asks_when_nobody_knows_the_battery() {
    let mut c = Charger::new();
    c.batteries(3);
    c.say(20, &[charging("1")]);
    c.say(30, &[charging("1"), charging("2")]);
    // still being filled
    assert_eq!(c.s.question(c.t), None);
    c.say(20, &[charging("1"), charging("2")]);
    let (key, slots) = c.s.question(c.t).unwrap();
    assert_eq!(slots, ["1", "2"]);
    c.s.scan(11, c.t, &[1, 2]).unwrap();
    assert_eq!(c.s.question(c.t), None);
    // only taking one out is no question, a pushed neighbour is one
    c.say(60, &[charging("1")]);
    assert_eq!(c.s.question(c.t), None);
    c.say(2, &[]);
    c.say(60, &[charging("1")]);
    let (other, slots) = c.s.question(c.t).unwrap();
    assert!(slots == ["1"] && other != key);
}

#[test]
fn says_when_all_is_ready() {
    let mut c = Charger::new();
    c.batteries(2);
    let ready = ("1", false, "Charge", "Ready", 60, 1.44, 0.0, 1400.0, 0.0);
    c.say(3, &[charging("1"), ("2", true, "Cycle", "Discharging", 60, 1.0, 0.2, 0.0, 1900.0)]);
    c.s.scan(11, c.t, &[1, 2]).unwrap();
    c.say(3, &[ready, ("2", true, "Cycle", "Charging", 90, 1.4, 1.0, 100.0, 1900.0)]);
    assert_eq!(c.s.all_ready().unwrap(), None);
    let finished = |c: &Charger| c.s.finished().unwrap().into_iter().map(|x| x.1).collect::<Vec<_>>();
    assert_eq!(finished(&c), ["Battery 1 in slot 1 is ready"]);
    c.say(3, &[ready, ("2", false, "Cycle", "Ready", 200, 1.4, 0.0, 2100.0, 1900.0)]);
    assert_eq!(c.s.all_ready().unwrap().unwrap().1, "1, 2 holds 1900 mAh");
    assert_eq!(finished(&c), ["Battery 1 in slot 1 is ready", "Battery 2 in slot 2 holds 1900 mAh"]);
    c.say(3, &[]);
    assert_eq!(c.s.all_ready().unwrap(), None);
    assert!(finished(&c).is_empty());
}

#[test]
fn every_step_of_a_program() {
    let mut c = Charger::new();
    let b = c.batteries(1);
    let steps = |c: &Charger| c.s.steps().unwrap();
    let texts = |c: &Charger| steps(c).into_iter().map(|x| x.1).collect::<Vec<_>>();
    c.say(3, &[("1", true, "Cycle", "Charging", 1, 1.4, 1.0, 100.0, 0.0), ("2", true, "Check", "Discharging", 1, 1.2, 0.3, 0.0, 50.0)]);
    let one = c.s.open_sessions()["1"].id.clone();
    c.s.assign(&one, Some(&b[0].id)).unwrap();
    // the first step is no news, and neither is a simple charge
    c.say(1, &[("1", true, "Cycle", "Charging", 1, 1.4, 1.0, 100.0, 0.0), ("3", true, "Charge", "Charging", 1, 1.4, 1.0, 100.0, 0.0)]);
    assert!(steps(&c).is_empty(), "{:?}", steps(&c));
    c.say(3, &[("1", true, "Cycle", "Discharging", 90, 1.2, 0.3, 900.0, 5.0), ("2", true, "Check", "Discharging", 1, 1.2, 0.3, 0.0, 50.0)]);
    let first = steps(&c)[0].0.clone();
    assert_eq!(texts(&c), ["Battery 1 in slot 1 is charged, now it is being discharged"]);
    c.say(
        3,
        &[("1", true, "Cycle", "Discharging", 95, 1.2, 0.3, 900.0, 700.0), ("2", true, "Check", "Charging", 60, 1.4, 1.0, 3.0, 312.0)],
    );
    assert_eq!(steps(&c)[0].0, first, "still the same step");
    assert_eq!(texts(&c)[1], "The battery in slot 2 had 312 mAh left, now it is being charged");
    c.say(3, &[("1", true, "Cycle", "Charging", 200, 1.4, 1.0, 10.0, 717.0)]);
    let rated = c.s.batteries().unwrap()[0].model.rated;
    assert_eq!(texts(&c), [format!("Battery 1 in slot 1 holds 717 of {rated} mAh, now it is being charged again")]);
    // the same charge, another step
    let second = steps(&c)[0].0.clone();
    assert!(second != first && second.split(':').next() == first.split(':').next());
    c.say(3, &[("1", false, "Cycle", "Ready", 300, 1.4, 0.0, 800.0, 717.0)]);
    assert!(steps(&c).is_empty());
    assert_eq!(c.s.finished().unwrap()[0].0, first.split(':').next().unwrap());
}

#[test]
fn the_second_charge_of_a_cycle_begins_at_zero() {
    let mut c = Charger::new();
    c.say(3, &[("1", true, "Cycle", "Charging", 160, 1.4, 1.0, 2761.0, 0.0)]);
    c.say(3, &[("1", true, "Cycle", "Discharging", 400, 0.9, 0.3, 2761.0, 1738.0)]);
    let one = |c: &Charger| c.s.open_sessions()["1"].clone();
    assert_eq!(one(&c).charged, 2761.0);
    // for about two minutes the charger says 0
    c.say(3, &[("1", true, "Cycle", "Charging", 401, 0.9, 1.0, 0.0, 1738.0)]);
    assert_eq!((one(&c).charged, one(&c).capacity), (0.0, Some(1738.0)));
    // taken out now, it still was a whole charge
    assert!(one(&c).counts(2600));
    c.say(3, &[("1", true, "Cycle", "Charging", 403, 1.2, 1.0, 17.0, 1738.0)]);
    assert_eq!(one(&c).charged, 17.0);
}

#[test]
fn scan_fills_the_slots_in_order() {
    let mut c = Charger::new();
    let b = c.batteries(5);
    c.say(3, &[charging("1"), charging("3"), charging("4")]);
    c.s.scan(11, c.t, &[5, 2, 3]).unwrap();
    assert_eq!(c.there(), slots(&[("1", Some(5)), ("3", Some(2)), ("4", Some(3))]));
    // corrected by hand; the phone sends the old scan again: nothing happens
    let one = c.s.open_sessions()["1"].id.clone();
    c.s.assign(&one, Some(&b[0].id)).unwrap();
    c.s.scan(11, c.t, &[5, 2, 3]).unwrap();
    assert_eq!(c.there()[0].1, Some(1));
    // a new scan corrects a wrong one, also when they only swap places
    c.s.scan(12, c.t, &[3, 2, 1]).unwrap();
    assert_eq!(c.there(), slots(&[("1", Some(3)), ("3", Some(2)), ("4", Some(1))]));
}

#[test]
fn scan_that_does_not_fit_changes_nothing() {
    let mut c = Charger::new();
    c.batteries(3);
    c.say(3, &[charging("1"), charging("2")]);
    c.s.scan(11, c.t, &[1, 2, 3]).unwrap();
    assert_eq!(c.s.open_scan().unwrap().unwrap().3, "the charger had 2 batteries, the scan 3");
    c.s.scan(12, c.t, &[1, 77]).unwrap();
    assert_eq!(c.s.open_scan().unwrap().unwrap().3, "77 is not in the list yet");
    assert_eq!(c.there(), slots(&[("1", None), ("2", None)]));
}

#[test]
fn scan_before_the_charger_noticed_and_after_the_battery_is_gone() {
    let mut c = Charger::new();
    c.batteries(2);
    c.say(3, &[charging("1")]);
    c.s.scan(11, c.t, &[1, 2]).unwrap();
    c.t += 30.0;
    c.say(3, &[charging("1"), charging("2")]);
    assert_eq!((c.there(), c.s.open_scan().unwrap()), (slots(&[("1", Some(1)), ("2", Some(2))]), None));

    let mut c = Charger::new();
    c.batteries(2);
    c.say(3, &[charging("1")]);
    let at = c.t - 1.0;
    c.t += 60.0;
    c.say(3, &[]);
    c.say(3, &[charging("1")]);
    c.s.scan(11, at, &[2]).unwrap();
    assert_eq!(c.s.sessions(None).unwrap().iter().map(|s| s.battery.is_some()).collect::<Vec<_>>(), [false, true]);
}

#[test]
fn scan_with_a_9_volt_block() {
    let mut c = Charger::new();
    c.batteries(2);
    let m = c.s.save_model(&model("9V", "NiMH", 200)).unwrap();
    c.s.add(&m, 1, 3, false, "", "", "").unwrap();
    c.say(3, &[charging("2"), charging("3"), charging("A")]);
    c.s.scan(11, c.t, &[3, 2, 1]).unwrap();
    assert_eq!(c.there(), slots(&[("2", Some(2)), ("3", Some(1)), ("A", Some(3))]));
}

#[test]
fn full_battery_put_back() {
    let ready = ("3", false, "Charge", "Ready", 81, 1.5, 0.0, 692.0, 0.0);
    for (wait, volts, before, expected) in [
        (18, 1.495, ready, Some(2)),
        (80, 1.495, ready, None),
        (18, 1.2, ready, None),
        (18, 1.495, ("3", true, "Charge", "Charging", 81, 1.5, 0.5, 692.0, 0.0), None),
    ] {
        let mut c = Charger::new();
        let b = c.batteries(2);
        c.say(3, &[("3", true, "Charge", "Charging", 80, 1.517, 0.5, 690.0, 0.0)]);
        let id = c.s.open_sessions()["3"].id.clone();
        c.s.assign(&id, Some(&b[1].id)).unwrap();
        c.say(3, &[before]);
        c.say(wait, &[]);
        c.say(3, &[("3", true, "Cycle", "Charging", 0, volts, 1.0, 0.0, 0.0)]);
        assert_eq!((c.guess("3"), c.there()[0].1), (expected, None), "after {wait} s with {volts} V");
        c.say(3, &[]);
        assert_eq!(c.guess("3"), None);
    }
}

#[test]
fn test_charge_can_be_put_aside() {
    let mut c = Charger::new();
    let b = c.batteries(1);
    c.say(3, &[("1", true, "Charge", "Charging", 1, 1.3, 0.5, 8.6, 0.0)]);
    c.s.scan(11, c.t, &[1]).unwrap();
    let id = c.s.open_sessions()["1"].id.clone();
    assert!(c.s.remove_session(&id, true).is_err());
    c.say(3, &[]);
    let s = c.s.sessions(Some(&b[0].id)).unwrap().remove(0);
    assert_eq!((&*s.mode, s.capacity, s.counts(2000)), ("Charging", None, false));
    c.s.remove_session(&id, true).unwrap();
    assert_eq!((c.s.sessions(None).unwrap().len(), c.s.removed().unwrap().len()), (0, 1));
    c.s.remove_session(&id, false).unwrap();
    assert_eq!((c.s.sessions(Some(&b[0].id)).unwrap(), c.s.removed().unwrap().len()), (vec![s], 0));
}

#[test]
fn numbers_types_and_mistakes() {
    let mut c = Charger::new();
    let m = c.s.save_model(&model("AA", "NiMH LSD", 2000)).unwrap();
    assert_eq!(c.s.save_model(&model("AA", "NiMH LSD", 2000)).unwrap(), m);
    assert!(c.s.save_model(&model("AA", "Alkaline", 2000)).is_err());
    let mut b = c.s.add(&m, 2, 4601, false, " ", "", "").unwrap();
    assert!(c.s.add(&m, 3, 4600, false, "", "", "").is_err());
    assert_eq!(c.s.batteries().unwrap().len(), 2);
    c.say(3, &[charging("1")]);
    let id = c.s.open_sessions()["1"].id.clone();
    c.s.assign(&id, Some(&b[0].id)).unwrap();
    b[0].no = 4602;
    assert!(c.s.save_battery(&b[0]).is_err());
    b[0].no = 1;
    c.s.save_battery(&b[0]).unwrap();
    assert_eq!((c.there()[0].1, c.s.sessions(Some(&b[0].id)).unwrap().len(), c.s.next_number().unwrap()), (Some(1), 1, 4603));
    assert!(c.s.delete_battery(&b[0].id).is_err() && c.s.delete_model(&m).is_err());
    c.s.delete_battery(&b[1].id).unwrap();
    assert_eq!(c.s.batteries().unwrap().len(), 1);
}

#[test]
fn warnings() {
    let b = |size, tech| Battery {
        id: String::new(),
        no: 1,
        model: model(size, tech, 1000),
        bought: String::new(),
        place: String::new(),
        note: String::new(),
        fresh: false,
        retired: false,
    };
    let w = |slot, size, tech, chemistry| warning(slot, &b(size, tech), chemistry).map(|w| w.dangerous);
    assert_eq!(w("1", "AA", "NiMH", "NiMH"), None);
    assert_eq!(w("1", "AA", "NiZn", "NiZn"), None);
    assert_eq!(w("1", "AA", "Li-ion", "NiMH"), Some(true));
    assert_eq!(w("1", "AA", "NiMH", "NiZn"), Some(true));
    assert_eq!(w("1", "AA", "NiZn", "NiMH"), Some(false));
    assert_eq!(w("A", "AA", "NiMH", "NiMH"), Some(false));
    assert_eq!(w("A", "9V", "NiMH", "NiZn"), None);
}

#[test]
fn program_starts_again() {
    let dir = std::env::temp_dir().join(format!("battery-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.db");
    let discharging = ("3", true, "Cycle", "Discharging", 500, 1.0, 0.2, 0.0, 2100.0);
    let mut c = Charger { s: Store::open(&file).unwrap(), t: 1000.0 };
    c.say(3, &[discharging]);
    let device = c.s.device().to_string();
    drop(c);
    let mut c = Charger { s: Store::open(&file).unwrap(), t: 1005.0 };
    c.say(3, &[("3", true, "Cycle", "Charging", 501, 0.9, 1.0, 0.0, 2159.45)]);
    let s = c.s.sessions(None).unwrap();
    assert_eq!((s.len(), s[0].capacity, c.s.device()), (1, Some(2159.45), &*device));
    // Windows doesn't delete open files
    drop(c);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_pause_and_a_finished_battery() {
    let ready = |minutes, charged| ("1", false, "Charge", "Ready", minutes, 1.45, 0.0, charged, 0.0);
    // what was in before, what is in after five hours, and the number of charges
    for (before, after, n) in [
        (ready(34, 291.0), ready(34, 291.0), 1),
        (ready(34, 291.0), ready(60, 800.0), 2),
        (ready(34, 291.0), ready(34, 250.0), 2),
        (("1", true, "Charge", "Charging", 30, 1.4, 0.5, 250.0, 0.0), ready(34, 291.0), 1),
        (("1", true, "Charge", "Charging", 30, 1.4, 0.5, 250.0, 0.0), ready(34, 200.0), 2),
        // put in later than the old one: its clock is too low
        (("1", true, "Charge", "Charging", 30, 1.4, 0.5, 250.0, 0.0), ("1", true, "Charge", "Charging", 120, 1.4, 0.5, 900.0, 0.0), 2),
        (("1", true, "Charge", "Charging", 30, 1.4, 0.5, 250.0, 0.0), ("1", true, "Cycle", "Charging", 330, 1.4, 0.5, 900.0, 0.0), 2),
        (("1", true, "Charge", "Charging", 30, 1.4, 0.5, 250.0, 0.0), ("1", true, "Charge", "Charging", 330, 1.4, 0.5, 900.0, 0.0), 1),
    ] {
        let mut c = Charger::new();
        c.say(3, &[before]);
        c.t += 5.0 * 3600.0;
        c.say(3, &[after]);
        let s = c.s.sessions(None).unwrap();
        assert_eq!(s.len(), n, "{before:?} {after:?}");
        assert_eq!(s.last().unwrap().charged, if n == 2 { before.7 } else { after.7 });
    }
}

#[test]
fn nobody_there_at_the_end_of_the_discharge() {
    let mut c = Charger::new();
    c.say(3, &[("1", true, "Cycle", "Discharging", 100, 1.2, 0.3, 480.0, 700.0)]);
    c.t += 4.0 * 3600.0;
    // the charger has lost the number: nothing is better than 700
    c.say(3, &[("1", true, "Cycle", "Charging", 340, 1.4, 0.5, 100.0, 0.0)]);
    assert!(c.s.sessions(None).unwrap().iter().all(|s| s.capacity.is_none()));
    // or it still has it, also for a computer that has seen nothing before
    let mut c = Charger::new();
    c.say(3, &[("1", true, "Cycle", "Charging", 340, 1.4, 0.5, 100.0, 1500.0)]);
    assert_eq!(c.s.sessions(None).unwrap()[0].capacity, Some(1500.0));
}
