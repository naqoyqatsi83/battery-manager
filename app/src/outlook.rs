//! What the batteries in the charger do and what comes next, in the same words for the window and for the phone.
use crate::draw::{self, BLUE, Dates, GREEN, ORANGE, RED};
use crate::due::Due;
use battery_core::charger::{SLOTS, Slot, State, settings, too_fast};
use battery_core::store::{Battery, Later, Session, Store, Warning, name_in_slot, warning};
use eframe::egui::Color32;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

/// A NiMH battery takes about an eighth more than it gives back.
const LOSS: f64 = 1.12;
/// From one battery symbol to the next.
const STEP: f64 = 0.2;

/// How much of the label a battery holds that was never measured. Compared on 19 complete discharges of used batteries: with
/// the whole label the time was 1.7 hours too late on average, with this it is wrong by about 0.8, in both directions. Not
/// better: the measured capacities of the others, or only of the same type. The voltage helped only with one very worn one.
const USUAL: f64 = 0.8;

/// What a battery that was never measured holds probably. If more than that is out already, up to the label.
fn likely(label: f64, out: f64) -> f64 {
    if out < label * USUAL { label * USUAL } else { label }
}

/// The counted level, kept within the step the charger shows.
fn estimate(counted: f64, symbol: Option<f64>) -> f64 {
    symbol.map_or(counted, |s| counted.clamp(s - STEP / 2.0, s + STEP / 2.0))
}

/// Charging with more than the battery should get.
pub fn hurried(b: &Battery, live: &Slot) -> bool {
    live.mode == "Charging" && too_fast(&b.model.size, &b.model.tech, b.model.rated, live.amps)
}

/// Why that isn't good, and what is better.
pub fn gentler(b: &Battery) -> String {
    let gentle = settings(&b.model.size, &b.model.tech, b.model.rated).0.unwrap_or(500);
    format!("Fast charging, may shorten the life. Gentler: ADJ-CHA {gentle} mA.")
}

/// A battery that was full long ago but doesn't notice makes heat of all that still goes in. In 18 recorded charges from empty
/// to full the battery took 1.07 to 1.22 times what it held, and a very worn one 1.6 times.
const TOO_MUCH: f64 = 1.3;
/// If it was never measured only the label is known: with much current earlier, because that makes much heat. One that got to
/// 57 degrees C with 1 A took 1.06 times its label.
const OVER_LABEL: (f64, f64) = (1.0, 1.2);
const MUCH_CURRENT: f64 = 0.8;

/// Why this battery should be full already, although the charger still charges it; none if that isn't so.
/// `known`: from an earlier measurement. Only a hint: nobody measures the batteries, and the charger can't be stopped from here.
fn should_be_full(s: &Session, b: Option<&Battery>, known: Option<f64>, amps: f64) -> Option<String> {
    let b = b.filter(|b| s.mode == "Charging" && b.model.size != "9V" && b.model.tech != "Li-ion")?;
    match s.capacity.or(known) {
        Some(held) => (s.charged > held * TOO_MUCH).then(|| format!("has taken {:.0} mAh, but it holds only {held:.0}", s.charged)),
        None => {
            let label = b.model.rated as f64;
            let most = label * if amps >= MUCH_CURRENT { OVER_LABEL.0 } else { OVER_LABEL.1 };
            (s.charged > most).then(|| format!("has taken {:.0} mAh, more than the {label:.0} on its label", s.charged))
        }
    }
}

/// So much current into a finished battery is a new charge, and no topping up. The charger does that by itself when a battery
/// that stayed in isn't full any more, and doesn't count it. Seen once in 39 finished charges: 1 A for 40 minutes, seven hours
/// after the end. That battery was down to 1.22 V, the ones next to it still had 1.41 V.
const AGAIN: f64 = 0.3;

fn charged_again(s: &Session, b: &Battery, amps: f64) -> bool {
    // after DISCHARGE it is finished, too, but empty
    let full = s.mode == "Ready" && s.program.as_deref() != Some("Discharge");
    full && amps >= AGAIN && b.model.size != "9V" && b.model.tech != "Li-ion"
}

/// Something is wrong with the charge of this battery, and it may get hot: what, and what to do.
pub fn hint(s: &Session, b: Option<&Battery>, known: Option<f64>, amps: f64) -> Option<(String, &'static str)> {
    if b.is_some_and(|b| charged_again(s, b, amps)) {
        let why = format!("was full and is charged again with {amps:.1} A: it loses its charge quickly");
        return Some((why, "Feel it, and take it out if it is hot."));
    }
    Some((should_be_full(s, b, known, amps)?, "It should be full: feel it, and take it out if it is hot."))
}

/// The hints for the phone, one for every charge: "<charge>:<which>", and the text.
pub fn too_much(state: &State, store: &Store, known: &Known) -> Vec<(String, String)> {
    let one = |l: &Slot| {
        let s = store.open_sessions().get(l.name)?;
        let b = s.battery.as_ref().and_then(|id| known.batteries.get(id));
        let (why, then) = hint(s, b, b.and_then(|b| known.capacities.get(&b.id).copied()), l.amps)?;
        // CYCLE charges twice, ALIVE perhaps more often
        let charge = s.capacity.map_or("first".into(), |c| format!("in{c:.0}"));
        let which = if s.mode == "Ready" { "again".into() } else { charge };
        Some((format!("{}:{which}", store.root(&s.id).ok()?), format!("{} {why}. {then}", name_in_slot(b, s))))
    };
    state.slots.iter().filter_map(one).collect()
}

/// What comes next for this battery, and about when. Its capacity is known at best from the last measurement, and how
/// much was left in it is not known at all: a battery that was not empty is ready earlier.
pub fn outlook(s: &Session, b: Option<&Battery>, known: Option<f64>, amps: f64, symbol: Option<f64>) -> (String, Color32) {
    let (text, color, _) = forecast(s, b, known, amps, symbol);
    (text, color)
}

/// The same, and the time that is in the words, if there is one: of the end of this charge or discharge.
pub fn forecast(s: &Session, b: Option<&Battery>, known: Option<f64>, amps: f64, symbol: Option<f64>) -> (String, Color32, Option<f64>) {
    let mut when = None;
    let capacity = s.capacity.or(known).or(b.map(|b| b.model.rated as f64));
    let measuring = matches!(s.program.as_deref(), Some("Cycle" | "Alive"));
    let mut at = |mah: f64| {
        when = (amps > 0.01).then(|| crate::work::now() + (mah / 1000.0 / amps).max(0.0) * 3600.0);
        when.map(draw::clock)
    };
    let (text, color) = match &*s.mode {
        "Ready" => match s.capacity {
            Some(c) => match b.map(|b| b.model.rated) {
                Some(r) => (format!("ready, holds {c:.0} of {r} mAh, {}", crate::pages::percent(c / r as f64)), GREEN),
                None => (format!("ready, holds {c:.0} mAh"), GREEN),
            },
            None if s.program.as_deref() == Some("Discharge") => (format!("discharged, {:.0} mAh were left in it", s.discharged), ORANGE),
            None => ("ready".into(), GREEN),
        },
        "Error" => ("refused, take it out!".into(), RED),
        "Charging" if should_be_full(s, b, known, amps).is_some() => ("should be full. Is it hot?".into(), ORANGE),
        "Charging" if s.program.as_deref() == Some("Alive") && s.capacity.is_some() => {
            (format!("measured {:.0} mAh, charging", s.capacity.unwrap_or_default()), BLUE)
        }
        "Charging" if measuring && s.capacity.is_none() => ("charging, then it is measured".into(), BLUE),
        "Charging" => {
            // not more than what is missing by the charger's estimate
            let missing = 1.0 - symbol.map_or(0.0, |x| (x - STEP / 2.0).max(0.0));
            let left = capacity.map(|c| (c * LOSS - s.charged).min(c * LOSS * missing));
            match left.filter(|l| *l > 0.0).and_then(&mut at) {
                // after a full discharge the start is known
                Some(t) if s.capacity.is_some() => (format!("measured {:.0} mAh, full about {t}", s.capacity.unwrap_or_default()), BLUE),
                Some(t) => (format!("full about {t}, or earlier"), BLUE),
                None if left.is_some_and(|l| l <= 0.0) => ("almost full".into(), BLUE),
                None => ("charging".into(), BLUE),
            }
        }
        "Discharging" => {
            let then = if s.program.as_deref() == Some("Discharge") { "" } else { ", then it is charged" };
            let measured = s.capacity.or(known);
            let capacity = measured.or(b.map(|b| likely(b.model.rated as f64, s.discharged)));
            match capacity.map(|c| c - s.discharged).filter(|l| *l > 0.0).and_then(&mut at) {
                Some(t) if measured.is_none() => (format!("maybe empty at {t}{}", then.replace("it is ", "")), ORANGE),
                Some(t) => (format!("empty about {t}{then}"), ORANGE),
                None if capacity.is_none() => (format!("discharging{then}"), ORANGE),
                None => (format!("almost empty{then}"), ORANGE),
            }
        }
        _ => ("waiting".into(), Color32::GRAY),
    };
    (text, color, when)
}

/// A result of CYCLE or ALIVE.
pub struct Measured {
    session: String,
    time: f64,
    pub mah: f64,
}

/// The last two results of every battery, the newest first: one of them can be from the charge that is still running.
pub type Past = HashMap<String, Vec<Measured>>;

/// `sessions`: the newest first.
pub fn past(sessions: &[Session]) -> Past {
    let mut all = Past::new();
    for s in sessions {
        if let (Some(b), Some(mah)) = (&s.battery, s.capacity) {
            let one = all.entry(b.clone()).or_default();
            if one.len() < 2 {
                one.push(Measured { session: s.id.clone(), time: s.started, mah });
            }
        }
    }
    all
}

/// What it held before this charge, and on which day.
pub fn before(s: &Session, past: &Past, dates: Dates) -> Option<String> {
    let m = past.get(s.battery.as_ref()?)?.iter().find(|m| m.session != s.id)?;
    Some(format!("held {:.0} mAh, {}", m.mah, dates.day(m.time)))
}

/// How full to draw it, its color, which way it moves, and the word for it. The charger's own estimate counts, in its
/// coarse steps; what went in or out makes the steps between. Without it only that is known, and a battery that was half
/// full when it was put in looks too empty. Unless it is known that it was empty.
pub fn look(s: &Session, b: Option<&Battery>, known: Option<f64>, symbol: Option<f64>) -> (f32, Color32, f32, String) {
    let label = b.map(|b| b.model.rated as f64);
    let capacity = known.or(label).unwrap_or(2000.0);
    let level = |counted: f64| estimate(counted, symbol).clamp(0.05, 0.97) as f32;
    match &*s.mode {
        "Ready" if s.program.as_deref() == Some("Discharge") => (0.06, ORANGE, 0.0, "empty".into()),
        "Ready" => (1.0, GREEN, 0.0, "full".into()),
        "Discharging" => (level(1.0 - s.discharged / capacity), ORANGE, -1.0, "discharging".into()),
        "Error" => (0.0, RED, 0.0, "refused".into()),
        "Charging" => {
            let counted = s.charged / (known.or(label.map(|l| l * USUAL)).unwrap_or(2000.0) * LOSS);
            // it began empty, or was just discharged: then counting knows better than the charger's coarse steps
            let level = if s.empty || s.capacity.is_some() { counted.clamp(0.05, 0.97) as f32 } else { level(counted) };
            (level, BLUE, 1.0, "charging".into())
        }
        _ => (0.05, BLUE, 0.0, "waiting".into()),
    }
}

/// The phone has its own colors, for a light and a dark background.
pub fn name(color: Color32) -> &'static str {
    match color {
        GREEN => "green",
        ORANGE => "orange",
        RED => "red",
        _ => "blue",
    }
}

/// What the phone needs to know about the batteries, read again only when something has changed.
#[derive(Default)]
pub struct Known {
    pub version: u64,
    pub batteries: HashMap<String, Battery>,
    pub capacities: HashMap<String, f64>,
    pub past: Past,
    pub due: Due,
    pub dates: Dates,
    /// What another computer knows better about the charger.
    pub later: Option<Later>,
}

/// The phone takes no messages longer than 8 KB, and has no room for long texts anyway.
fn short(text: &str) -> String {
    text.chars().take(60).collect()
}

/// The charger as the window shows it, for the phone. `ago`: seconds since the charger was heard. Not the time: the phone's
/// clock can be a different one. Without `state` nobody hears the charger now, and this is what is known from before.
pub fn for_phone(ago: Option<f64>, state: Option<&State>, open: &BTreeMap<String, Session>, known: &Known) -> Value {
    let chemistry = state.map_or("NiMH", |s| s.chemistry);
    let slot = |name: &&'static str| {
        let Some(s) = open.get(*name) else { return json!({ "slot": name }) };
        let live = state.and_then(|x| x.slots.iter().find(|l| l.name == *name));
        let b = s.battery.as_ref().and_then(|id| known.batteries.get(id));
        let (measured, symbol) = (b.and_then(|b| known.capacities.get(&b.id).copied()), live.and_then(|l| l.symbol));
        let (level, color, _, word) = look(s, b, measured, symbol);
        let (next, _) = outlook(s, b, measured, live.map_or(0.0, |l| l.amps), symbol);
        let label = b.map(|b| {
            let due = known.due.missed(s, b, crate::work::now()).then(|| "CYCLE is due".to_string());
            let before = due.or_else(|| before(s, &known.past, known.dates)).map(|t| format!("; {t}")).unwrap_or_default();
            format!("{} mAh on the label{before}", b.model.rated)
        });
        let warn = b.and_then(|b| warning(name, b, chemistry)).or_else(|| {
            let (why, then) = hint(s, b, measured, live?.amps)?;
            Some(Warning { dangerous: false, text: format!("It {why}. {then}") })
        });
        let fast = b.zip(live).filter(|(b, l)| hurried(b, l)).map(|(b, _)| b);
        json!({
            "slot": name,
            // the battery and the charge, to ask for more about them
            "id": b.map(|b| &b.id),
            "charge": s.id,
            "no": b.map(|b| b.no),
            "name": b.map(|b| short(&crate::pages::label(b))),
            "size": b.map(|b| &b.model.size),
            "place": b.map(|b| short(&b.place)).filter(|p| !p.is_empty()),
            "label": label,
            "level": (level * 100.0).round(),
            "color": self::name(color),
            "word": if live.is_some_and(Slot::trickle) { "full, being topped up".into() } else { word },
            "next": next,
            // a result, not a forecast: still true when nobody hears the charger any more
            "done": s.mode == "Ready",
            "program": s.program,
            "mah": (if s.mode == "Discharging" { s.discharged } else { s.charged }).round(),
            "time": draw::duration(s.minutes),
            "volts": live.map(|l| format!("{:.2}", l.volts)),
            "amps": live.map(|l| format!("{:.*}", draw::digits(battery_core::charger::block(&s.slot)), l.amps)),
            "fast": fast.is_some(),
            "tip": fast.map(gentler),
            "warn": warn.as_ref().map(|w| &w.text),
            "danger": warn.is_some_and(|w| w.dangerous) || s.mode == "Error",
        })
    };
    json!({ "ago": ago.map(|a| a.max(0.0).round()), "fresh": state.is_some(), "slots": SLOTS.iter().map(slot).collect::<Vec<_>>() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use battery_core::charger::{parse, pretend::packet};
    use battery_core::store::{Model, Store};

    #[test]
    fn charger_knows_better() {
        // 4604 on 2026-12-25: almost full when it was put in, 137 of 2900 mAh later
        assert!((estimate(0.05, Some(0.8)) - 0.7).abs() < 1e-9);
        assert!((estimate(0.99, Some(0.8)) - 0.9).abs() < 1e-9);
        assert_eq!((estimate(0.83, Some(0.8)), estimate(0.3, None)), (0.83, 0.3));
    }

    #[test]
    fn the_same_charge_looks_the_same() {
        let mut s = Store::in_memory().unwrap();
        let model =
            Model { id: String::new(), vendor: "Acme".into(), name: "".into(), size: "AA".into(), tech: "NiMH".into(), rated: 2600 };
        let model = s.save_model(&model).unwrap();
        s.add(&model, 1, 1, false, "", "", "").unwrap();
        let b = s.batteries().unwrap().remove(0);
        // two empty ones, and one that nobody knows
        let packet = |minutes, volts: [f64; 3], mah| {
            let slot = |i: usize| (["1", "2", "3"][i], true, "Cycle", "Charging", minutes, volts[i], 1.0, mah, 0.0);
            parse(&packet(&[slot(0), slot(1), slot(2)])).unwrap()
        };
        s.packet(1000.0, &packet(0, [0.004, 0.444, 1.2], 0.0)).unwrap();
        s.packet(1005.0, &packet(0, [1.3; 3], 1600.0)).unwrap();
        let level = |slot: &str, symbol| look(&s.open_sessions()[slot], Some(&b), None, Some(symbol)).0;
        assert_eq!(level("1", 0.8), level("2", 0.6));
        assert!((level("1", 0.8) - 0.687).abs() < 0.001);
        assert!((level("3", 0.2) - 0.3).abs() < 0.001);
        // after a new start of the program, too
        let mut again: Vec<_> = s.sessions(None).unwrap().into_iter().map(|x| (x.slot, x.empty)).collect();
        again.sort();
        assert_eq!(again, [("1".into(), true), ("2".into(), true), ("3".into(), false)]);
    }

    #[test]
    fn a_battery_that_should_be_full() {
        let mut s = Store::in_memory().unwrap();
        let model =
            Model { id: String::new(), vendor: "Acme".into(), name: "".into(), size: "AA".into(), tech: "NiMH".into(), rated: 2600 };
        let model = s.save_model(&model).unwrap();
        s.add(&model, 1, 7, false, "", "", "").unwrap();
        let b = s.batteries().unwrap().remove(0);
        let mut one = |mode, charged, out| {
            let state = parse(&packet(&[("3", true, "Cycle", mode, 60, 1.4, 1.0, charged, out)])).unwrap();
            s.packet(1000.0 + charged + 10.0 * out, &state).unwrap();
            s.open_sessions()["3"].clone()
        };
        let full = |s: &Session, known, amps| should_be_full(s, Some(&b), known, amps).is_some();
        // never measured: it depends on the current
        let charge = one("Charging", 2590.0, 0.0);
        assert!(!full(&charge, None, 1.0) && full(&charge, Some(1990.0), 0.5) && !full(&charge, Some(2100.0), 1.0));
        let charge = one("Charging", 2610.0, 0.0);
        assert!(full(&charge, None, 1.0) && !full(&charge, None, 0.5));
        // nobody knows which one it is, or no charge
        assert_eq!(should_be_full(&charge, None, None, 1.0), None);
        assert!(!full(&Session { mode: "Discharging".into(), ..charge.clone() }, Some(500.0), 1.0));
        // what was measured just now counts more than what was known before
        let again = Session { capacity: Some(1267.0), charged: 1640.0, ..charge };
        assert!(!full(&again, Some(900.0), 1.0));
        let again = Session { charged: 1650.0, ..again };
        assert_eq!(should_be_full(&again, Some(&b), None, 1.0).unwrap(), "has taken 1650 mAh, but it holds only 1267");
        assert_eq!(outlook(&again, Some(&b), None, 1.0, Some(0.6)), ("should be full. Is it hot?".into(), ORANGE));
        // the phone: once for every charge
        let id = s.open_sessions()["3"].id.clone();
        s.assign(&id, Some(&b.id)).unwrap();
        let known = Known { batteries: HashMap::from([(b.id.clone(), b.clone())]), ..Known::default() };
        let state = parse(&packet(&[("3", true, "Cycle", "Charging", 60, 1.4, 1.0, 2610.0, 0.0)])).unwrap();
        let all = too_much(&state, &s, &known);
        let text = "Battery 7 in slot 3 has taken 2610 mAh, more than the 2600 on its label. It should be full: feel it, and take it out if it is hot.";
        assert_eq!(all, [(format!("{id}:first"), text.to_string())]);
        let v = for_phone(Some(0.0), Some(&state), s.open_sessions(), &known);
        assert_eq!((&v["slots"][2]["next"], &v["slots"][2]["danger"]), (&json!("should be full. Is it hot?"), &json!(false)));
        assert!(v["slots"][2]["warn"].as_str().unwrap().starts_with("It has taken 2610 mAh, "));
        // nobody hears the charger: no news about it
        assert_eq!(for_phone(Some(500.0), None, s.open_sessions(), &known)["slots"][2]["warn"], Value::Null);
    }

    #[test]
    fn a_finished_battery_that_is_charged_again() {
        let mut s = Store::in_memory().unwrap();
        let model =
            Model { id: String::new(), vendor: "Acme".into(), name: "".into(), size: "AA".into(), tech: "NiMH".into(), rated: 2600 };
        let model = s.save_model(&model).unwrap();
        s.add(&model, 1, 7, false, "", "", "").unwrap();
        let b = s.batteries().unwrap().remove(0);
        let one =
            |mode, program, amps| parse(&packet(&[("3", mode == "Charging", program, mode, 456, 1.4, amps, 1843.0, 1150.0)])).unwrap();
        s.packet(1000.0, &one("Charging", "Cycle", 1.0)).unwrap();
        let id = s.open_sessions()["3"].id.clone();
        s.assign(&id, Some(&b.id)).unwrap();
        let known = Known { batteries: HashMap::from([(b.id.clone(), b.clone())]), ..Known::default() };
        // finished, topped up a little, and hours later with the full current
        for (t, amps, n) in [(1060.0, 0.0, 0), (1120.0, 0.05, 0), (26_000.0, 1.03, 1)] {
            let state = one("Ready", "Trickle", amps);
            s.packet(t, &state).unwrap();
            assert_eq!(too_much(&state, &s, &known).len(), n, "{amps} A");
        }
        assert_eq!(s.open_sessions()["3"].id, id, "still the same charge");
        let state = one("Ready", "Trickle", 1.03);
        let text = "was full and is charged again with 1.0 A: it loses its charge quickly. Feel it, and take it out if it is hot.";
        assert_eq!(too_much(&state, &s, &known), [(format!("{id}:again"), format!("Battery 7 in slot 3 {text}"))]);
        assert_eq!(for_phone(Some(0.0), Some(&state), s.open_sessions(), &known)["slots"][2]["warn"], json!(format!("It {text}")));
        // empty on purpose, refused, unknown, or for the other slots
        let now = s.open_sessions()["3"].clone();
        let hints = |s: &Session, b: Option<&Battery>| hint(s, b, None, 1.0).is_some();
        assert!(hints(&now, Some(&b)) && !hints(&now, None));
        assert!(!hints(&Session { program: Some("Discharge".into()), ..now.clone() }, Some(&b)));
        assert!(!hints(&Session { mode: "Error".into(), ..now.clone() }, Some(&b)));
        let block = Battery { model: Model { size: "9V".into(), ..b.model.clone() }, ..b.clone() };
        assert!(!hints(&now, Some(&block)));
    }

    #[test]
    fn without_a_measurement_it_is_a_guess() {
        assert_eq!([0.0, 700.0, 800.0, 950.0].map(|out| likely(1000.0, out)), [800.0, 800.0, 1000.0, 1000.0]);
        let mut s = Store::in_memory().unwrap();
        let model =
            Model { id: String::new(), vendor: "Acme".into(), name: "".into(), size: "AA".into(), tech: "NiMH".into(), rated: 1000 };
        let model = s.save_model(&model).unwrap();
        s.add(&model, 1, 1, false, "", "", "").unwrap();
        let b = s.batteries().unwrap().remove(0);
        let mut says = |out, b, known| {
            let packet = packet(&[("1", true, "Cycle", "Discharging", 60, 1.25, 0.2, 100.0, out)]);
            s.packet(1000.0 + out, &parse(&packet).unwrap()).unwrap();
            outlook(&s.open_sessions()["1"], b, known, 0.2, None).0
        };
        let guess = says(100.0, Some(&b), None);
        assert!(guess.starts_with("maybe empty at ") && guess.ends_with(", then charged"), "{guess}");
        assert!(says(100.0, Some(&b), Some(800.0)).starts_with("empty about "));
        assert_eq!(says(100.0, None, None), "discharging, then it is charged");
        assert_eq!(says(1010.0, Some(&b), None), "almost empty, then it is charged");
    }

    #[test]
    fn the_phone_gets_what_the_window_shows() {
        let mut s = Store::in_memory().unwrap();
        let long = "\u{1f50b}".repeat(500);
        let model =
            Model { id: String::new(), vendor: "Acme".into(), name: long.clone(), size: "AAA".into(), tech: "NiMH".into(), rated: 950 };
        let model = s.save_model(&model).unwrap();
        s.add(&model, 6, 1, false, "", &long, "").unwrap();
        let state = |slots: &[_]| parse(&packet(slots)).unwrap();
        let one = |slot, mode, out| (slot, true, "Cycle", mode, 60, 1.25, 0.2, 100.0, out);
        let now = state(&[one("1", "Discharging", 50.0), one("2", "Charging", 0.0)]);
        s.packet(1000.0, &now).unwrap();
        let first = s.open_sessions()["1"].id.clone();
        let battery = s.batteries().unwrap().into_iter().find(|b| b.no == 1).unwrap();
        s.assign(&first, Some(&battery.id)).unwrap();
        let known = |s: &Store| Known {
            version: 1,
            batteries: s.batteries().unwrap().into_iter().map(|b| (b.id.clone(), b)).collect(),
            capacities: HashMap::from([(battery.id.clone(), 250.0)]),
            past: HashMap::from([(
                battery.id.clone(),
                // the first one is from the running charge
                [(&*first, 200.0), ("old", 700.0)].map(|(s, mah)| Measured { session: s.into(), time: 0.0, mah }).into(),
            )]),
            due: Due::default(),
            dates: Dates::Iso,
            later: None,
        };
        let v = for_phone(Some(1.2), Some(&now), s.open_sessions(), &known(&s));
        assert_eq!((&v["ago"], &v["fresh"], v["slots"].as_array().unwrap().len()), (&json!(1.0), &json!(true), 6));
        let (a, b) = (&v["slots"][0], &v["slots"][1]);
        assert_eq!((&a["slot"], &a["no"], &a["word"], &a["color"]), (&json!("1"), &json!(1), &json!("discharging"), &json!("orange")));
        assert_eq!((&a["mah"], &a["volts"], &a["time"], &a["program"]), (&json!(50.0), &json!("1.25"), &json!("1:00 h"), &json!("Cycle")));
        assert!(a["next"].as_str().unwrap().starts_with("empty about "));
        assert_eq!(a["label"], json!(format!("950 mAh on the label; held 700 mAh, {}", Dates::Iso.day(0.0))));
        assert_eq!((&a["size"], &b["size"]), (&json!("AAA"), &Value::Null));
        assert_eq!((&a["id"], &a["charge"], &a["tip"]), (&json!(battery.id), &json!(first), &Value::Null));
        // 1 A is much for such a small one
        let hot = state(&[("1", true, "Cycle", "Charging", 60, 1.25, 1.0, 100.0, 50.0)]);
        let hot = for_phone(
            Some(1.2),
            Some(&hot),
            &{
                let mut open = s.open_sessions().clone();
                open.get_mut("1").unwrap().mode = "Charging".into();
                open
            },
            &known(&s),
        );
        assert_eq!(hot["slots"][0]["fast"], json!(true));
        assert!(hot["slots"][0]["tip"].as_str().unwrap().contains("Gentler: ADJ-CHA "));
        // nobody knows which battery this is
        assert_eq!(b["id"], Value::Null);
        assert_eq!(b["label"], Value::Null);
        assert_eq!((&b["no"], &b["mah"], &b["color"]), (&Value::Null, &json!(100.0), &json!("blue")));
        assert_eq!(v["slots"][3], json!({"slot": "4"}));
        // the charger is gone: no voltage any more, the rest stays
        let old = for_phone(Some(500.0), None, s.open_sessions(), &known(&s));
        assert_eq!((&old["fresh"], &old["slots"][0]["volts"], &old["slots"][0]["mah"]), (&json!(false), &Value::Null, &json!(50.0)));
        assert_eq!(old["slots"][0]["done"], json!(false));
        // what was measured stays true, unlike the time when it is ready
        let mut open = s.open_sessions().clone();
        let ready = open.get_mut("1").unwrap();
        (ready.mode, ready.capacity) = ("Ready".into(), Some(606.0));
        let old = for_phone(Some(500.0), None, &open, &known(&s));
        assert_eq!((&old["slots"][0]["done"], &old["slots"][0]["next"]), (&json!(true), &json!("ready, holds 606 of 950 mAh, 63 %")));
        assert_eq!(for_phone(None, None, &BTreeMap::new(), &Known::default())["ago"], Value::Null);
        // all slots with the longest texts still fit into a message
        let all = state(&["1", "2", "3", "4", "A", "B"].map(|n| one(n, "Discharging", 50.0)));
        s.packet(1001.0, &all).unwrap();
        for (i, b) in s.batteries().unwrap().iter().enumerate() {
            let id = s.open_sessions()[SLOTS[i]].id.clone();
            s.assign(&id, Some(&b.id)).unwrap();
        }
        let text = for_phone(Some(0.0), Some(&all), s.open_sessions(), &known(&s)).to_string();
        assert!(text.len() < 8000, "{}", text.len());
    }
}
