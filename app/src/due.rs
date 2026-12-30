//! When a battery should be measured again: a measured capacity gets old, and with many batteries nobody remembers which one is next.
use battery_core::store::{Battery, Session};
use std::collections::HashMap;

/// How long a measurement counts: the name in the settings, what it is called, and the days.
pub const CHOICES: [(&str, &str, Option<i64>); 4] =
    [("6", "6 months", Some(183)), ("12", "1 year", Some(365)), ("24", "2 years", Some(730)), ("never", "never", None)];

const DAY: f64 = 86400.0;

#[derive(Default)]
pub struct Due {
    /// None: never again.
    after: Option<i64>,
    /// When the newest capacity of a battery was measured.
    measured: HashMap<String, f64>,
}

/// The choice with this name, a year if there is none.
pub fn choice(name: Option<&str>) -> usize {
    CHOICES.iter().position(|c| Some(c.0) == name).unwrap_or(1)
}

impl Due {
    /// `sessions`: the newest first.
    pub fn new(setting: Option<&str>, sessions: &[Session]) -> Due {
        let measured = sessions.iter().rev().filter(|s| s.capacity.is_some()).filter_map(|s| Some((s.battery.clone()?, s.started)));
        Due { after: CHOICES[choice(setting)].2, measured: measured.collect() }
    }
    pub fn on(&self) -> bool {
        self.after.is_some()
    }
    /// So many days are left; 0 or less: it is due, for so many days. None: it was never measured, can't be, or doesn't have to be.
    pub fn left(&self, b: &Battery, now: f64) -> Option<i64> {
        if b.retired || b.model.tech == "Li-ion" {
            return None;
        }
        let rest = self.measured.get(&b.id)? + self.after? as f64 * DAY - now;
        // a day that has begun is still left, and a day over is only one when it is over
        Some((rest / DAY).ceil() as i64)
    }
    pub fn now(&self, b: &Battery, now: f64) -> bool {
        self.left(b, now).is_some_and(|d| d <= 0)
    }
    /// It is due, but this charge doesn't measure it: now it is in the hand anyway.
    pub fn missed(&self, s: &Session, b: &Battery, now: f64) -> bool {
        !matches!(s.program.as_deref(), Some("Cycle" | "Alive")) && self.now(b, now)
    }
    /// How old the measurement is, in words.
    pub fn age(&self, b: &Battery, now: f64) -> Option<String> {
        let months = ((now - self.measured.get(&b.id)?) / DAY / 30.44).round() as i64;
        Some(if months < 24 { format!("{months} months") } else { format!("{} years", months / 12) })
    }
    #[cfg(test)]
    pub fn set(&mut self, id: &str, t: f64) {
        self.measured.insert(id.into(), t);
    }
}

/// When the next CYCLE is, or was.
pub fn words(left: i64) -> String {
    let days = |n: i64| if n == 1 { "1 day".into() } else { format!("{n} days") };
    match left {
        1.. => format!("in {}", days(left)),
        0 => "today".into(),
        _ => format!("{} ago", days(-left)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use battery_core::store::Model;

    #[test]
    fn days_that_are_left() {
        let model =
            |tech: &str| Model { id: "m".into(), vendor: "".into(), name: "".into(), size: "AA".into(), tech: tech.into(), rated: 2000 };
        let battery = |id: &str, tech: &str, retired| {
            let (bought, place, note) = Default::default();
            Battery { id: id.into(), no: 1, model: model(tech), fresh: false, bought, place, note, retired }
        };
        let (a, now) = (battery("a", "NiMH", false), 1_800_000_000.0);
        let mut due = Due::new(None, &[]);
        assert!(due.on() && due.left(&a, now).is_none(), "never measured");
        for (days, left, text) in [
            (0.0, 365, "in 365 days"),
            (0.5, 365, "in 365 days"),
            (363.5, 2, "in 2 days"),
            (364.5, 1, "in 1 day"),
            (365.0, 0, "today"),
            (365.9, 0, "today"),
            (366.0, -1, "1 day ago"),
            (400.0, -35, "35 days ago"),
        ] {
            due.set("a", now - days * DAY);
            assert_eq!(due.left(&a, now), Some(left), "after {days} days");
            assert_eq!(words(left), text);
            assert_eq!(due.now(&a, now), days >= 365.0);
        }
        assert_eq!(due.age(&a, now).as_deref(), Some("13 months"));
        // nobody has to measure these
        due.set("b", 0.0);
        assert!(!due.now(&battery("b", "NiMH", true), now) && !due.now(&battery("b", "Li-ion", false), now));
        // the setting
        for (name, days) in [("6", Some(183)), ("24", Some(730)), ("never", None), ("nonsense", Some(365))] {
            assert_eq!(Due::new(Some(name), &[]).after, days);
        }
    }
}
