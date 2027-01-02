//! Home Assistant, over an MQTT broker: what is in the charger, and how good the batteries are. It makes the entities by itself
//! (MQTT discovery). Only an addition: nothing here depends on it.
use crate::broker::{Broker, Config, KEEP_ALIVE, Problem};
use crate::outlook::{Known, for_phone, forecast, hint};
use crate::pages::Health;
use crate::work::{Shared, heard_state, inside, now, refresh};
use battery_core::charger::{SLOTS, State};
use battery_core::store::Session;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::{Duration, Instant};

const DISCOVERY: &str = "homeassistant";
const NAME: &str = "battery-manager";
/// Numbers that only run are sent this often. Home Assistant keeps everything it gets in its database.
const QUIET: Duration = Duration::from_secs(60);
/// A time that is only estimated moves all the time.
const ROUND: f64 = 300.0;

type Messages = BTreeMap<String, Value>;

pub fn status(id: &str) -> String {
    format!("{NAME}/{id}/status")
}

fn time(t: f64) -> Value {
    let t = (t / ROUND).round() * ROUND;
    chrono::DateTime::from_timestamp(t as i64, 0).map_or(Value::Null, |t| json!(t.to_rfc3339()))
}

/// What the entities are, one message for each.
fn entities(id: &str) -> Messages {
    let device = json!({
        "identifiers": [format!("{NAME}-{id}")],
        "name": "Battery charger",
        "manufacturer": "Voltcraft",
        "model": "Charge Manager 2016",
        "sw_version": env!("CARGO_PKG_VERSION"),
    });
    let origin = json!({ "name": "Battery manager", "sw": env!("CARGO_PKG_VERSION"), "url": env!("CARGO_PKG_REPOSITORY") });
    let mut all = Messages::new();
    let mut add = |kind: &str, key: &str, topic: &str, more: Value| {
        let mut v = json!({
            "unique_id": format!("{NAME}-{id}-{key}"),
            "state_topic": format!("{NAME}/{id}/{topic}"),
            "availability_topic": status(id),
            "device": device,
            "origin": origin,
        });
        v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        all.insert(format!("{DISCOVERY}/{kind}/{NAME}/{id}-{key}/config"), v);
    };
    for s in SLOTS {
        let topic = format!("slot/{s}");
        let attributes = format!("{NAME}/{id}/{topic}");
        let what = json!({ "name": format!("Slot {s}"), "icon": "mdi:battery", "value_template": "{{ value_json.word }}", "json_attributes_topic": attributes });
        add("sensor", &format!("slot_{}", s.to_lowercase()), &topic, what);
    }
    let attributes = format!("{NAME}/{id}/charger");
    add(
        "sensor",
        "state",
        "charger",
        json!({ "name": "State", "icon": "mdi:battery-charging", "value_template": "{{ value_json.state }}", "json_attributes_topic": attributes }),
    );
    add(
        "sensor",
        "ready",
        "charger",
        json!({ "name": "Ready at", "device_class": "timestamp", "value_template": "{{ value_json.ready }}" }),
    );
    add(
        "binary_sensor",
        "problem",
        "charger",
        json!({ "name": "Problem", "device_class": "problem", "value_template": "{{ 'ON' if value_json.problem else 'OFF' }}" }),
    );
    for (key, name, icon) in [
        ("batteries", "Batteries", "mdi:battery-check"),
        ("weak", "Weak", "mdi:battery-50"),
        ("worn", "Worn out", "mdi:battery-alert"),
        ("measure", "To measure", "mdi:battery-unknown"),
    ] {
        let value = format!("{{{{ value_json.{key} }}}}");
        add("sensor", key, "fleet", json!({ "name": name, "icon": icon, "state_class": "measurement", "value_template": value }));
    }
    all
}

/// What they say now. `state`: only if the charger is heard.
fn values(id: &str, ago: Option<f64>, state: Option<&State>, open: &BTreeMap<String, Session>, known: &Known, now: f64) -> Messages {
    let mut all = Messages::new();
    let (mut problems, mut times, mut unsure) = (Vec::new(), Vec::new(), false);
    let phone = for_phone(ago, state, open, known);
    for mut slot in phone["slots"].as_array().cloned().unwrap_or_default() {
        let name = slot["slot"].as_str().unwrap_or_default().to_string();
        let v = slot.as_object_mut().expect("made as one");
        v.insert("live".into(), json!(state.is_some()));
        if let Some(s) = open.get(&name) {
            let live = state.and_then(|x| x.slots.iter().find(|l| l.name == name));
            let b = s.battery.as_ref().and_then(|id| known.batteries.get(id));
            let measured = b.and_then(|b| known.capacities.get(&b.id).copied());
            let (symbol, amps) = (live.and_then(|l| l.symbol), live.map_or(0.0, |l| l.amps));
            let (_, _, at) = forecast(s, b, measured, amps, symbol);
            let working = live.is_some() && !matches!(&*s.mode, "Ready" | "Error");
            // the charge after the discharge isn't known yet, so it isn't the end
            let last = s.mode == "Charging" && (s.capacity.is_some() || !matches!(s.program.as_deref(), Some("Cycle" | "Alive")));
            if working {
                match at.filter(|_| last) {
                    Some(t) => times.push(t),
                    None => unsure = true,
                }
            }
            v.insert("until".into(), at.filter(|_| working).map_or(Value::Null, time));
            // for a curve: the flat part of a battery is only in the third digit
            v.insert("voltage".into(), json!(live.map(|l| (l.volts * 1000.0).round() / 1000.0)));
            v.insert("rated".into(), json!(b.map(|b| b.model.rated)));
            v.insert("capacity".into(), json!(s.capacity.map(f64::round)));
            let who = b.map_or(format!("The battery in slot {name}"), |b| format!("Battery {}", b.no));
            if s.mode == "Error" {
                problems.push(format!("{who} is refused. Take it out"));
            } else if let Some((why, then)) = live.and_then(|l| hint(s, b, measured, l.amps)) {
                problems.push(format!("{who} {why}. {then}"));
            } else if let Some(w) = v["warn"].as_str() {
                problems.push(format!("{who}: {w}"));
            }
        } else {
            v.insert("word".into(), json!("empty"));
        }
        all.insert(format!("{NAME}/{id}/slot/{name}"), slot);
    }
    let working = open.values().any(|s| !matches!(&*s.mode, "Ready" | "Error"));
    let word = match (open.is_empty(), state.is_some(), working) {
        (true, ..) => "empty",
        // it sleeps a minute after everything is finished
        (_, _, false) => "ready",
        (_, true, true) => "working",
        (_, false, true) => "not heard",
    };
    let ready = if unsure { None } else { times.iter().copied().reduce(f64::max) };
    let here: Vec<_> = known.batteries.values().filter(|b| !b.retired).collect();
    let count = |h: Health| here.iter().filter(|b| Health::of(b, &known.capacities) == Some(h)).count();
    let due = here.iter().filter(|b| known.due.now(b, now)).count();
    let fleet = json!({ "batteries": here.len(), "weak": count(Health::Weak), "worn": count(Health::Worn), "measure": count(Health::Unknown) + due });
    // also here: a card finds everything about the charger in one place
    all.insert(
        format!("{NAME}/{id}/charger"),
        json!({ "state": word, "ready": ready.map_or(Value::Null, time), "problem": (!problems.is_empty()).then(|| problems.join("\n")), "fleet": fleet }),
    );
    all.insert(format!("{NAME}/{id}/fleet"), fleet);
    all
}

/// Without what runs by itself: if the rest is the same, it can wait.
fn slow(v: &Value) -> Value {
    let mut v = v.clone();
    if let Some(o) = v.as_object_mut() {
        for name in ["level", "mah", "time", "volts", "voltage", "amps", "next", "until", "ready"] {
            o.remove(name);
        }
    }
    v
}

/// Who tells it: the charger and not the computer, so that it stays the same one with another system on the computer.
fn id(s: &Shared) -> Option<String> {
    Some(s.store().charger()?.chars().take(8).collect())
}

/// As long as the connection lasts, or until the settings are other ones.
fn hold(s: &Shared, file: &Path, c: &Config, id: &str) -> Result<(), Problem> {
    let client = format!("{NAME}-{}", s.store().device().chars().take(8).collect::<String>());
    let mut b = Broker::connect(c, &client, (&status(id), "offline"))?;
    for (topic, v) in entities(id) {
        b.publish(&topic, &v.to_string())?;
    }
    b.publish(&status(id), "online")?;
    let mut sent: HashMap<String, (Value, Instant)> = HashMap::new();
    let (mut known, mut pinged) = (Known::default(), Instant::now());
    loop {
        let wanted = Config::load(file);
        if wanted.as_ref() != Some(c) {
            if wanted.is_none() {
                forget(&mut b, id)?;
            }
            b.publish(&status(id), "offline")?;
            b.leave();
            return Ok(());
        }
        let (ago, state) = heard_state(s);
        let all = {
            let store = s.store();
            refresh(s, &store, &mut known);
            let (ago, open) = inside(ago, &store, known.later.as_ref());
            values(id, ago, state.as_ref(), open, &known, now())
        };
        for (topic, v) in all {
            let due = sent.get(&topic).is_none_or(|(old, t)| slow(old) != slow(&v) || (*old != v && t.elapsed() >= QUIET));
            if due {
                b.publish(&topic, &v.to_string())?;
                sent.insert(topic, (v, Instant::now()));
            }
        }
        if pinged.elapsed() >= Duration::from_secs(u64::from(KEEP_ALIVE) / 2) {
            b.ping()?;
            pinged = Instant::now();
        }
        s.live().broker = Some(Ok(now()));
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Switched off: the entities go away.
fn forget(b: &mut Broker, id: &str) -> Result<(), Problem> {
    for topic in entities(id).into_keys() {
        b.publish(&topic, "")?;
    }
    for topic in SLOTS.iter().map(|s| format!("slot/{s}")).chain(["charger".into(), "fleet".into()]) {
        b.publish(&format!("{NAME}/{id}/{topic}"), "")?;
    }
    Ok(())
}

/// For the recorder.
pub fn watch(s: &Shared) {
    let Some(file) = s.broker_file() else { return };
    let mut failed = 0u32;
    loop {
        let Some(c) = Config::load(&file) else {
            s.live().broker = None;
            failed = 0;
            std::thread::sleep(Duration::from_secs(1));
            continue;
        };
        // a computer that never had a charger has nothing to say
        let Some(id) = id(s) else {
            s.live().broker = Some(Err("no charger is connected".into()));
            std::thread::sleep(Duration::from_secs(2));
            continue;
        };
        match hold(s, &file, &c, &id) {
            Ok(()) => failed = 0,
            Err(e) => {
                // it was connected for a while: then a try soon is worth it
                failed = if matches!(s.live().broker, Some(Ok(_))) { 0 } else { failed + 1 };
                s.live().broker = Some(Err(e.to_string()));
                // new settings count at once
                for _ in 0..(5u64 << failed.min(6)).min(300) {
                    if Config::load(&file).as_ref() != Some(&c) {
                        failed = 0;
                        break;
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::broker::tests::{here, message, read};
    use battery_core::charger::{parse, pretend::packet};
    use battery_core::store::{Model, Store};
    use std::io::Write;

    fn store() -> Store {
        let mut s = Store::in_memory().unwrap();
        let model =
            Model { id: String::new(), vendor: "Acme".into(), name: "Ready".into(), size: "AA".into(), tech: "NiMH".into(), rated: 2000 };
        let model = s.save_model(&model).unwrap();
        s.add(&model, 3, 1, false, "", "torch", "").unwrap();
        s
    }

    fn known(s: &Store, capacity: f64) -> Known {
        let all = s.batteries().unwrap();
        Known {
            capacities: HashMap::from([(all[0].id.clone(), capacity)]),
            batteries: all.into_iter().map(|b| (b.id.clone(), b)).collect(),
            ..Known::default()
        }
    }

    #[test]
    fn what_home_assistant_gets() {
        let mut s = store();
        let t = now();
        let at = |s: &mut Store, mode: &'static str, charged: f64| {
            let state = parse(&packet(&[("1", mode != "Ready", "Charge", mode, 60, 1.4, 1.0, charged, 0.0)])).unwrap();
            s.packet(t, &state).unwrap();
            state
        };
        let state = at(&mut s, "Charging", 500.0);
        let (session, b) = (s.open_sessions()["1"].id.clone(), s.batteries().unwrap()[0].clone());
        s.assign(&session, Some(&b.id)).unwrap();
        let v = values("c", Some(1.0), Some(&state), s.open_sessions(), &known(&s, 1400.0), t);
        let one = &v["battery-manager/c/slot/1"];
        assert_eq!(
            (&one["word"], &one["no"], &one["size"], &one["rated"], &one["live"]),
            (&json!("charging"), &json!(1), &json!("AA"), &json!(2000), &json!(true))
        );
        assert_eq!((&one["volts"], &one["voltage"]), (&json!("1.40"), &json!(1.4)));
        // alone in the charger: it is ready when this one is
        let all = &v["battery-manager/c/charger"];
        assert!(all["ready"].as_str().unwrap().ends_with("+00:00") && all["ready"] == one["until"], "{all}");
        assert_eq!((&all["state"], &all["problem"]), (&json!("working"), &Value::Null));
        assert_eq!(v["battery-manager/c/slot/2"]["word"], json!("empty"));
        assert_eq!(v["battery-manager/c/fleet"], json!({"batteries": 3, "weak": 1, "worn": 0, "measure": 2}));
        assert_eq!(all["fleet"], v["battery-manager/c/fleet"]);
        // far too much went in
        let state = at(&mut s, "Charging", 2500.0);
        let v = values("c", Some(1.0), Some(&state), s.open_sessions(), &known(&s, 1400.0), t);
        assert!(v["battery-manager/c/charger"]["problem"].as_str().unwrap().starts_with("Battery 1 has taken 2500 mAh"));
        // nobody hears the charger: no time any more, and it says so
        let v = values("c", Some(900.0), None, s.open_sessions(), &known(&s, 1400.0), t);
        let (one, all) = (&v["battery-manager/c/slot/1"], &v["battery-manager/c/charger"]);
        assert_eq!(
            (&one["live"], &one["until"], &all["state"], &all["ready"]),
            (&json!(false), &Value::Null, &json!("not heard"), &Value::Null)
        );
        at(&mut s, "Ready", 1500.0);
        let v = values("c", Some(900.0), None, s.open_sessions(), &known(&s, 1400.0), t);
        assert_eq!(v["battery-manager/c/charger"]["state"], json!("ready"));
        let v = values("c", None, None, &BTreeMap::new(), &Known::default(), t);
        assert_eq!(v["battery-manager/c/charger"]["state"], json!("empty"));
    }

    #[test]
    fn only_what_matters_is_sent_at_once() {
        let (a, b) = (json!({"word": "charging", "mah": 1, "volts": "1.40"}), json!({"word": "charging", "mah": 9, "volts": "1.41"}));
        assert_eq!(slow(&a), slow(&b));
        assert_ne!(slow(&a), slow(&json!({"word": "full", "mah": 1, "volts": "1.40"})));
    }

    #[test]
    fn every_entity_has_its_own_name_and_something_to_show() {
        let all = entities("c");
        let ids: std::collections::HashSet<_> = all.values().map(|v| v["unique_id"].as_str().unwrap()).collect();
        assert_eq!((all.len(), ids.len()), (13, 13));
        let sent = values("c", None, None, &BTreeMap::new(), &Known::default(), 0.0);
        for (topic, v) in &all {
            assert!(topic.starts_with("homeassistant/") && topic.contains("/battery-manager/c-") && topic.ends_with("/config"), "{topic}");
            assert!(sent.contains_key(v["state_topic"].as_str().unwrap()), "{topic}");
            assert_eq!(v["availability_topic"], json!("battery-manager/c/status"));
        }
    }

    /// From switching on to switching off.
    #[test]
    fn the_whole_way_to_a_broker() {
        let dir = std::env::temp_dir().join(format!("battery-manager-home-{}", std::process::id()));
        let s = crate::work::for_tests(&dir);
        s.store().set_charger(Some("serial"));
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (c, file) = (here(&l), s.broker_file().unwrap());
        c.save(&file).unwrap();
        let me = id(&s).unwrap();
        let (other, to, name) = (s.clone(), c.clone(), me.clone());
        let computer = std::thread::spawn(move || hold(&other, &other.broker_file().unwrap(), &to, &name).map_err(|e| e.to_string()));
        let mut b = l.accept().unwrap().0;
        b.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        read(&mut b).unwrap();
        b.write_all(&[0x20, 2, 0, 0]).unwrap();
        // 13 entities, that it is there, six slots, the charger and the batteries
        let mut kept: BTreeMap<String, String> = (0..22).map(|_| message(read(&mut b).unwrap())).collect();
        assert_eq!((kept.len(), &*kept[&status(&me)]), (22, "online"));
        std::fs::remove_file(&file).unwrap();
        loop {
            match read(&mut b).unwrap() {
                (0xE0, _) => break,
                p => {
                    let (topic, text) = message(p);
                    kept.insert(topic, text);
                }
            }
        }
        // nothing is left there but that it is gone
        kept.retain(|_, v| !v.is_empty());
        assert_eq!(kept, BTreeMap::from([(status(&me), "offline".to_string())]));
        assert_eq!(computer.join().unwrap(), Ok(()));
        let _ = std::fs::remove_dir_all(dir);
    }
}
