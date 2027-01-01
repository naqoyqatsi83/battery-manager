//! `battery-manager --demo`: a pretend charger and made-up batteries, nothing is saved.
use crate::work::{Shared, now, pretend};
use battery_core::charger::{parse, pretend::Values, pretend::packet};
use battery_core::store::{Model, Result};
use std::time::Duration;

fn model(vendor: &str, name: &str, size: &str, tech: &str, rated: i64) -> Model {
    Model { id: String::new(), vendor: vendor.into(), name: name.into(), size: size.into(), tech: tech.into(), rated }
}

/// A discharge curve of a NiMH battery, `x` from 0 (full) to 1 (empty).
fn falling(x: f64) -> f64 {
    1.18 + 0.27 * (-x * 7.0).exp() - 0.08 * x - 0.2 * ((x - 1.0) * 18.0).exp()
}

fn rising(x: f64) -> f64 {
    1.38 - 0.25 * (-x * 12.0).exp() + 0.1 * x + 0.05 * ((x - 1.0) * 10.0).exp()
}

pub fn fill(s: &Shared) -> Result<()> {
    let mut st = s.store();
    let acme = st.save_model(&model("Acme", "Ready", "AA", "NiMH LSD", 2000))?;
    let volt = st.save_model(&model("Voltina", "Power", "AA", "NiMH", 2600))?;
    let small = st.save_model(&model("Acme", "Ready", "AAA", "NiMH LSD", 800))?;
    let block = st.save_model(&model("Voltina", "Block", "9V", "NiMH", 200))?;
    st.add(&acme, 4, 1, true, "2025-03", "", "")?;
    st.add(&volt, 3, 5, false, "", "torch", "bought second-hand, one of them was once left in a wet torch over the winter")?;
    st.add(&small, 4, 8, false, "", "remote control", "")?;
    st.add(&block, 1, 12, false, "", "smoke detector", "")?;
    // some cycles in the past year, each a bit weaker
    let start = now() - 330.0 * 86400.0;
    for (month, factor) in [1.0, 0.99, 0.97, 0.96, 0.93, 0.91].iter().enumerate() {
        let t0 = start + month as f64 * 55.0 * 86400.0;
        let slots = [("1", 1usize, 1930.0), ("2", 2, 1890.0), ("3", 5, 1700.0), ("4", 6, 2230.0)];
        for step in 0..=120u32 {
            let x = f64::from(step) / 120.0;
            let row = |&(slot, _, cap): &(&'static str, usize, f64)| -> Values {
                let cap = cap * factor;
                let minutes = (x * 600.0) as u16;
                if step == 0 {
                    (slot, true, "Cycle", "Charging", 0, 1.45, 1.0, 0.0, 0.0)
                } else if x < 0.7 {
                    (slot, true, "Cycle", "Discharging", minutes, falling(x / 0.7), 0.25, 0.0, cap * x / 0.7)
                } else if x < 1.0 {
                    let y = (x - 0.7) / 0.3;
                    (slot, true, "Cycle", "Charging", minutes, rising(y), 1.0, cap * 1.12 * y, cap)
                } else {
                    (slot, false, "Cycle", "Ready", minutes, 1.45, 0.0, cap * 1.12, cap)
                }
            };
            st.packet(t0 + x * 36000.0, &parse(&packet(&slots.iter().map(row).collect::<Vec<_>>())).expect("sane"))?;
            if step == 0 {
                let numbers = slots.map(|(_, no, _)| no as i64);
                st.scan(month as i64 + 1, t0, &numbers)?;
            }
        }
        st.packet(t0 + 40000.0, &parse(&packet(&[])).expect("sane"))?;
    }
    Ok(())
}

pub fn run(s: &Shared) {
    let start = now();
    // the last hour in advance, so that there is something to see
    let mut ahead = 3600.0;
    let mut scanned = false;
    loop {
        let x = |total: f64| ((now() - start + 3600.0 - ahead) / total).min(1.0);
        let minutes = ((now() - start + 3600.0 - ahead) / 60.0) as u16;
        // the times fit the currents: 2150 mAh with 1.03 A take 7515 seconds
        let slots = [
            ("1", true, "Charge", "Charging", minutes, rising(x(7515.0)), 1.03, 2150.0 * x(7515.0), 0.0),
            ("2", true, "Cycle", "Discharging", minutes, falling(x(15120.0)), 0.45, 0.0, 1890.0 * x(15120.0)),
            if x(3500.0) < 1.0 {
                ("3", true, "Charge", "Charging", minutes, rising(x(3500.0)), 1.54, 1460.0 * x(3500.0), 0.0)
            } else {
                ("3", false, "Charge", "Ready", 58, 1.44, 0.0, 1460.0, 0.0)
            },
            ("A", true, "Charge", "Charging", minutes, 9.3 + 0.6 * x(21600.0), 0.03, 180.0 * x(21600.0), 0.0),
        ];
        pretend(s, parse(&packet(&slots)).expect("sane"), now() - ahead);
        if !scanned {
            scanned = true;
            let _ = s.store().scan(100, now() - ahead, &[3, 1, 6, 12]);
            s.touch();
        }
        if ahead > 0.0 { ahead = (ahead - 30.0).max(0.0) } else { std::thread::sleep(Duration::from_secs(1)) }
    }
}
