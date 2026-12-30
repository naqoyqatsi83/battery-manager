//! The batteries and their charges for the phone, only to read. It takes no messages longer than 8 KB.
use crate::draw::{BLUE, health};
use crate::due::words;
use crate::outlook::{Known, look, name};
use crate::pages::{count, end, label, percent, tech};
use battery_core::charger::{SLOTS, State, settings};
use battery_core::store::{Battery, Session};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

/// Room for the answer; the rest of the 8 KB is for what stands around it.
const ROOM: usize = 7000;

fn short(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect()
}

/// As many as there is room for.
fn fitting(all: impl Iterator<Item = Value>, room: usize) -> Vec<Value> {
    let mut used = 0;
    all.take_while(|x| {
        used += x.to_string().len() + 1;
        used <= room
    })
    .collect()
}

/// Where the batteries are that are in a charger: the text and its color. `state`: only if the charger is heard now.
pub fn places(
    state: Option<&State>,
    open: &BTreeMap<String, Session>,
    elsewhere: &[Session],
    known: &Known,
) -> HashMap<String, (String, &'static str)> {
    let was = |s: &Session| (format!("was in slot {}, {}", s.slot, known.dates.when(s.seen)), "");
    let mut all: HashMap<_, _> = elsewhere.iter().filter_map(|s| Some((s.battery.clone()?, was(s)))).collect();
    for s in SLOTS.iter().filter_map(|n| open.get(*n)) {
        let Some(id) = &s.battery else { continue };
        let one = state.map_or_else(
            || was(s),
            |x| {
                let symbol = x.slots.iter().find(|l| l.name == s.slot).and_then(|l| l.symbol);
                let (_, color, _, word) = look(s, known.batteries.get(id), known.capacities.get(id).copied(), symbol);
                (format!("slot {}, {word}", s.slot), name(color))
            },
        );
        all.insert(id.clone(), one);
    }
    all
}

/// The health in percent, with its color and what it holds.
fn state_of(b: &Battery, held: Option<f64>) -> Value {
    match held {
        _ if b.model.tech == "Li-ion" => json!({ "health": "not for this charger", "color": "red" }),
        Some(c) => {
            let part = c / b.model.rated as f64;
            json!({ "health": percent(part), "color": name(health(part).0), "holds": format!("{c:.0} mAh") })
        }
        None => json!({}),
    }
}

/// All batteries from this place in the list on, as many as fit. `next`: ask for the ones from there on, too.
pub fn list(from: usize, known: &Known, places: &HashMap<String, (String, &'static str)>) -> Value {
    let mut all: Vec<&Battery> = known.batteries.values().collect();
    all.sort_by_key(|b| (b.retired, b.no, &b.id));
    let now = crate::work::now();
    let one = |b: &&Battery| {
        let mut v = json!({
            "id": b.id,
            "no": b.no,
            "name": short(&label(b)),
            "vendor": short(&b.model.vendor),
            "size": b.model.size,
            "tech": tech(&b.model.tech),
            "rated": b.model.rated,
            "place": short(&b.place),
            "note": short(&b.note),
            "retired": b.retired,
        });
        let map = v.as_object_mut().unwrap();
        map.extend(state_of(b, known.capacities.get(&b.id).copied()).as_object().unwrap().clone());
        // the phone counts on from there: its clock can be another one, and a program from before doesn't say it
        if let Some(days) = known.due.left(b, now) {
            map.insert("left".into(), json!(days));
        }
        if let Some((text, color)) = places.get(&b.id) {
            map.extend([("in".to_string(), json!(text)), ("ink".to_string(), json!(color))]);
        }
        v
    };
    let some = fitting(all.iter().skip(from).map(one), ROOM);
    let next = from.saturating_add(some.len());
    json!({ "from": from, "next": (!some.is_empty() && next < all.len()).then_some(next), "all": some })
}

/// One battery: what the window shows on its page. `sessions`: its own, the newest first. `with`: the current it was
/// measured with.
pub fn battery(b: &Battery, sessions: &[Session], with: Option<f64>, known: &Known, now: f64) -> Value {
    let dates = known.dates;
    let mut life: Vec<[i64; 2]> =
        sessions.iter().filter_map(|s| Some([(now - s.started).round() as i64, s.capacity?.round() as i64])).take(60).collect();
    life.reverse();
    let mut facts = Vec::new();
    let mut fact = |name: &str, text: String| {
        if !text.is_empty() {
            facts.push([name.to_string(), short(&text)]);
        }
    };
    let newest = sessions.iter().find_map(|s| Some((s.started, s.capacity?)));
    fact("Type", format!("{}, {} mAh, {}", b.model.size, b.model.rated, tech(&b.model.tech)));
    if let Some((t, _)) = newest {
        fact(
            "Measured",
            format!(
                "{}{}",
                dates.when(t),
                with.map(|a| format!(", with {}", crate::draw::amps(a, b.model.size == "9V"))).unwrap_or_default()
            ),
        );
    }
    let into: f64 = sessions.iter().map(|s| s.charged).sum();
    let charges = count(b, sessions.iter().filter(|s| s.counts(b.model.rated)).count());
    fact("Charges", format!("{charges}, {:.1} Ah altogether", into / 1000.0));
    fact("When added", if b.fresh { "brand new" } else { "used before" }.into());
    if b.model.size != "9V" && b.model.tech != "Li-ion" {
        let ma = |x: Option<i64>| x.map_or("automatic".into(), |x| format!("{x} mA"));
        let (charge, discharge) = settings(&b.model.size, &b.model.tech, b.model.rated);
        fact("For CYCLE", format!("ADJ-CHA {}, ADJ-DIS {}", ma(charge), ma(discharge)));
    }
    if let Some(d) = known.due.left(b, now) {
        fact("Next CYCLE", if d > 0 { words(d) } else { format!("due, {}", words(d)) });
    }
    fact("Bought", b.bought.clone());
    fact("Used in", b.place.clone());
    fact("Note", b.note.clone());
    let mut v = json!({
        "id": b.id,
        "no": b.no,
        "name": short(&label(b)),
        "retired": b.retired,
        "rated": b.model.rated,
        // how many seconds ago, and what it held; the oldest first
        "life": life,
        "word": newest.map(|(_, c)| health(c / b.model.rated as f64).1),
        "facts": facts,
    });
    v.as_object_mut().unwrap().extend(state_of(b, newest.map(|x| x.1)).as_object().unwrap().clone());
    let charge = |s: &Session| {
        let (word, color) = end(s);
        let mah = |name: &str, x: f64| (x > 0.0).then(|| format!("{name} {x:.0} mAh"));
        let numbers = [mah("in", s.charged), mah("out", s.discharged)].into_iter().flatten().collect::<Vec<_>>().join(", ");
        json!({
            "id": s.id,
            "when": dates.when(s.started),
            "program": s.program,
            "slot": s.slot,
            "time": crate::draw::duration(s.minutes),
            "numbers": numbers,
            "held": s.capacity.map(|c| format!("{c:.0} mAh")),
            "end": word,
            "color": color.map_or("", |c| if c == BLUE { "blue" } else { name(c) }),
        })
    };
    let some = fitting(sessions.iter().map(charge), ROOM - v.to_string().len());
    v["more"] = json!(sessions.len() - some.len());
    v["charges"] = json!(some);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use battery_core::store::{Model, Store};

    #[test]
    fn a_long_list_comes_in_parts() {
        let mut s = Store::in_memory().unwrap();
        let long = "\u{1f50b}\"".repeat(200);
        let model =
            Model { id: String::new(), vendor: "Acme".into(), name: long.clone(), size: "AA".into(), tech: "NiMH".into(), rated: 1000 };
        let model = s.save_model(&model).unwrap();
        s.add(&model, 100, 1, false, "", &long, &long).unwrap();
        let all = s.batteries().unwrap();
        let mut due = crate::due::Due::new(None, &[]);
        due.set(&all[0].id, crate::work::now() - 100.5 * 86400.0);
        let known = Known {
            due,
            capacities: HashMap::from([(all[0].id.clone(), 799.0)]),
            batteries: all.iter().map(|b| (b.id.clone(), b.clone())).collect(),
            ..Known::default()
        };
        let places = HashMap::from([(all[1].id.clone(), ("slot 1, charging".to_string(), "blue"))]);
        let (mut from, mut seen) = (0, Vec::new());
        loop {
            let v = list(from, &known, &places);
            assert!(v.to_string().len() < 8000);
            seen.extend(v["all"].as_array().unwrap().clone());
            let Some(next) = v["next"].as_u64() else { break };
            assert!(next as usize > from);
            from = next as usize;
        }
        assert_eq!(seen.iter().map(|x| x["no"].as_i64().unwrap()).collect::<Vec<_>>(), (1..=100).collect::<Vec<_>>());
        assert_eq!((&seen[0]["health"], &seen[0]["color"], &seen[0]["holds"]), (&json!("79 %"), &json!("orange"), &json!("799 mAh")));
        assert_eq!((&seen[1]["in"], &seen[1]["ink"], &seen[1]["health"]), (&json!("slot 1, charging"), &json!("blue"), &Value::Null));
        // how many days are left; nothing for the one that was never measured
        assert_eq!((&seen[0]["left"], &seen[1]["left"]), (&json!(265), &Value::Null));
        // nonsense, and nothing
        assert_eq!(list(usize::MAX, &known, &places)["next"], Value::Null);
        assert_eq!(list(0, &Known::default(), &places), json!({ "from": 0, "next": null, "all": [] }));
        // one of them, with more charges than fit
        let one = |i: usize| Session {
            id: format!("{i:016}"),
            device: String::new(),
            slot: "1".into(),
            battery: Some(all[0].id.clone()),
            started: 1e9 - i as f64 * 1e5,
            seen: 1e9,
            ended: Some(1e9),
            chemistry: "NiMH".into(),
            program: Some("Cycle".into()),
            mode: "Ready".into(),
            minutes: 215,
            charged: 1000.0,
            discharged: 700.0,
            capacity: (i > 0).then_some(700.0),
            error: false,
            empty: false,
        };
        let sessions: Vec<Session> = (0..300).map(one).collect();
        let v = battery(&all[0], &sessions, Some(0.25), &known, 1e9);
        assert!(v.to_string().len() < 8000);
        assert_eq!((&v["health"], &v["word"], &v["holds"]), (&json!("70 %"), &json!("weak"), &json!("700 mAh")));
        let charges = v["charges"].as_array().unwrap();
        assert_eq!((&v["life"][59], v["life"].as_array().unwrap().len()), (&json!([100_000, 700]), 60));
        assert!(charges.len() > 20 && charges.len() as u64 + v["more"].as_u64().unwrap() == 300);
        assert_eq!((&charges[0]["held"], &charges[1]["held"]), (&Value::Null, &json!("700 mAh")));
        assert_eq!((&charges[0]["numbers"], &charges[0]["end"]), (&json!("in 1000 mAh, out 700 mAh"), &json!("finished")));
        assert!(v["facts"].to_string().contains("300+, 300.0 Ah altogether"));
        // never charged
        let v = battery(&all[1], &[], None, &known, 1e9);
        assert_eq!((&v["health"], &v["charges"], &v["more"]), (&Value::Null, &json!([]), &json!(0)));
    }
}
