//! Batteries that fit together. In a device with several of them the weakest one is empty first, and the others can damage it.
use battery_core::store::Battery;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

/// How far the weakest one may be below the strongest one.
pub const GOOD: f64 = 0.10;
pub const FAIR: f64 = 0.15;
/// More would only be a long list.
const MOST: usize = 6;

/// What somebody needs.
pub struct Want {
    pub size: String,
    pub count: usize,
    /// Also those that are used in something already.
    pub used: bool,
}

/// Batteries that go together, the strongest first.
#[derive(Debug, PartialEq)]
pub struct Set {
    pub ids: Vec<String>,
    /// What the weakest and the strongest one hold, in mAh: that counts in a device, not the percent of the label.
    pub low: f64,
    pub high: f64,
    pub same_type: bool,
}

impl Set {
    pub fn apart(&self) -> f64 {
        1.0 - self.low / self.high
    }

    /// Small differences say nothing: they are smaller than those between two measurements.
    fn rank(&self) -> i64 {
        (self.apart() / 0.05).ceil() as i64 + i64::from(!self.same_type)
    }
}

/// Why a battery of this size isn't suggested.
#[derive(Debug, Default, PartialEq)]
pub struct Left {
    pub free: usize,
    pub used: usize,
    pub unknown: usize,
}

/// Can it be measured, and is it still there?
fn possible(b: &Battery, size: &str) -> bool {
    !b.retired && b.model.size == size && b.model.tech != "Li-ion"
}

/// The voltage has to be the same. NiMH with a low self-discharge is still NiMH.
fn chemistry(b: &Battery) -> &str {
    b.model.tech.split(' ').next().unwrap_or_default()
}

pub fn left(all: &[Battery], capacities: &HashMap<String, f64>, size: &str) -> Left {
    let mut n = Left::default();
    for b in all.iter().filter(|b| possible(b, size)) {
        if !capacities.contains_key(&b.id) {
            n.unknown += 1;
        } else if b.place.trim().is_empty() {
            n.free += 1;
        } else {
            n.used += 1;
        }
    }
    n
}

/// The best first, and no battery twice. If nothing fits, only the one that is the least bad.
pub fn find(all: &[Battery], capacities: &HashMap<String, f64>, want: &Want) -> Vec<Set> {
    if want.count < 2 {
        return Vec::new();
    }
    let mut some: Vec<(&Battery, f64)> = all
        .iter()
        .filter(|b| possible(b, &want.size) && (want.used || b.place.trim().is_empty()))
        .filter_map(|b| Some((b, *capacities.get(&b.id)?)).filter(|x| x.1 > 0.0))
        .collect();
    some.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.no.cmp(&b.0.no)));
    // the best ones are always next to each other: among all of one chemistry, and among those of one type
    let mut groups = HashMap::<(bool, &str), Vec<(&Battery, f64)>>::new();
    for x in &some {
        groups.entry((false, chemistry(x.0))).or_default().push(*x);
        groups.entry((true, &x.0.model.id)).or_default().push(*x);
    }
    let mut sets: Vec<Set> = groups
        .values()
        .flat_map(|g| g.windows(want.count))
        .map(|w| Set {
            ids: w.iter().map(|x| x.0.id.clone()).collect(),
            low: w[w.len() - 1].1,
            high: w[0].1,
            same_type: w.iter().all(|x| x.0.model.id == w[0].0.model.id),
        })
        .collect();
    // of those that fit as well, the strongest; the ids only so that it is always the same order
    sets.sort_by(|a, b| {
        let key = |s: &Set| (s.apart() > FAIR, s.rank(), Reverse(s.low.round() as i64));
        key(a).cmp(&key(b)).then(a.apart().total_cmp(&b.apart())).then_with(|| a.ids.cmp(&b.ids))
    });
    let (mut taken, mut best) = (HashSet::new(), Vec::<Set>::new());
    for s in sets {
        if best.len() == MOST || s.apart() > FAIR && !best.is_empty() {
            break;
        }
        if s.ids.iter().all(|id| !taken.contains(id)) {
            taken.extend(s.ids.iter().cloned());
            best.push(s);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use battery_core::store::Model;

    fn battery(no: i64, kind: &str, tech: &str, rated: i64) -> Battery {
        let model = Model { id: kind.into(), vendor: kind.into(), name: String::new(), size: "AA".into(), tech: tech.into(), rated };
        let (bought, place, note) = Default::default();
        Battery { id: format!("b{no:02}"), no, model, fresh: false, bought, place, note, retired: false }
    }

    fn numbers(sets: &[Set]) -> Vec<Vec<i64>> {
        sets.iter().map(|s| s.ids.iter().map(|id| id[1..].parse().expect("a number")).collect()).collect()
    }

    fn want(count: usize) -> Want {
        Want { size: "AA".into(), count, used: false }
    }

    #[test]
    fn what_they_hold_counts_and_not_the_percent() {
        // 89 % and 87 % of the label, but far apart
        let all = [battery(1, "small", "NiMH", 1350), battery(2, "middle", "NiMH", 2100), battery(3, "big", "NiMH", 2600)];
        let held = HashMap::from([("b01".into(), 1200.0), ("b02".into(), 1830.0), ("b03".into(), 1800.0)]);
        let sets = find(&all, &held, &want(2));
        assert_eq!(numbers(&sets), [[2, 3]]);
        assert!(!sets[0].same_type && sets[0].apart() < 0.02);
        // three only with the small one: it is said how bad that is
        let sets = find(&all, &held, &want(3));
        assert!(sets.len() == 1 && sets[0].apart() > 0.3);
        assert!(find(&all, &held, &want(4)).is_empty() && find(&all, &held, &want(1)).is_empty());
    }

    #[test]
    fn the_same_type_first_then_the_strongest() {
        let mut all: Vec<Battery> = (1..=6).map(|no| battery(no, "one", "NiMH", 2000)).collect();
        all.push(battery(7, "other", "NiMH LSD", 2000));
        let held = [1900.0, 1880.0, 1500.0, 1490.0, 1000.0, 700.0, 1885.0];
        let held: HashMap<String, f64> = all.iter().zip(held).map(|(b, c)| (b.id.clone(), c)).collect();
        // 7 lies between 1 and 2, but is another type; 5 and 6 don't fit
        assert_eq!(numbers(&find(&all, &held, &want(2))), [[1, 2], [3, 4]]);
        assert_eq!(numbers(&find(&all, &held, &want(3))), [[1, 7, 2]]);
    }

    #[test]
    fn who_is_left_out() {
        let mut all: Vec<Battery> = (1..=7).map(|no| battery(no, "one", "NiMH", 2000)).collect();
        all[1].retired = true;
        all[2].place = "torch".into();
        all[3].model = battery(4, "zinc", "NiZn", 2000).model;
        all[4].model = battery(5, "lithium", "Li-ion", 2000).model;
        all[5].model.size = "AAA".into();
        let mut held: HashMap<String, f64> = all.iter().map(|b| (b.id.clone(), 1800.0)).collect();
        held.remove("b07");
        // 1 and 4 hold the same, but don't have the same voltage
        assert!(find(&all, &held, &want(2)).is_empty());
        assert_eq!(numbers(&find(&all, &held, &Want { used: true, ..want(2) })), [[1, 3]]);
        assert_eq!(left(&all, &held, "AA"), Left { free: 2, used: 1, unknown: 1 });
    }
}
