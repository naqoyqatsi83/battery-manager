//! The Voltcraft CM 2016's packets: once a second, 127 bytes, 19200 baud 8N1. It only talks, it takes no commands.
//!
//! Layout (first documented at <https://sarnau.info/charge-master-2016-serial-protocol/>): "CM2016 ", 10 bytes about the
//! charger, 6 slots of 18 bytes, 2 bytes checksum of an unknown kind. The checksum can't be verified, so `parse` refuses
//! packets whose values make no sense.

pub const SIZE: usize = 127;
const MAGIC: &[u8] = b"CM2016 ";
/// A and B are for 9 V blocks.
pub const SLOTS: [&str; 6] = ["1", "2", "3", "4", "A", "B"];

/// Is this a slot for 9 V blocks? There the charger counts current and amounts ten times finer. Seen on 2026-12-30: 225 while a
/// block was charged, and the manual says 22.5 mA.
pub fn block(slot: &str) -> bool {
    slot >= "A"
}

fn finer(slot: &str) -> f64 {
    if block(slot) { 10.0 } else { 1.0 }
}
const PROGRAMS: [&str; 11] =
    ["Idle", "Charge", "Discharge", "Check", "Cycle", "Alive", "Setting up", "Trickle", "Waiting", "Error", "Ready"];
/// What a person can pick; the other programs are states.
pub const CHOSEN: [&str; 5] = ["Charge", "Discharge", "Check", "Cycle", "Alive"];
const MODES: [&str; 7] = ["Idle", "Charging", "Discharging", "Ready", "Ready", "Waiting", "Error"];

#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub name: &'static str,
    /// A battery is in.
    pub occupied: bool,
    /// A program is running. Not the case when the battery is full, refused, or only just put in.
    pub running: bool,
    pub program: &'static str,
    pub mode: &'static str,
    /// The battery symbol on the charger's display: how full it thinks the battery is, from 0 to 1 in steps of 0.2. In no
    /// description of the protocol; found on 2026-12-25 by comparing the byte with the display. 2 to 7 are the display's own
    /// signs for a battery from empty to full (0 and 1 must be the arrows), 32 is a blank.
    pub symbol: Option<f64>,
    pub minutes: i64,
    pub volts: f64,
    pub amps: f64,
    /// mAh, as `discharged`.
    pub charged: f64,
    pub discharged: f64,
}

impl Slot {
    pub fn refused(&self) -> bool {
        self.mode == "Error" || self.program == "Error"
    }
    /// Full, and topped up right now.
    pub fn trickle(&self) -> bool {
        self.program == "Trickle"
    }
    pub fn finished(&self) -> bool {
        matches!(self.mode, "Ready" | "Error")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub firmware: (u8, u8),
    pub chemistry: &'static str,
    pub hot: bool,
    /// One number for the whole charger, not in degrees: probably the raw value of its sensor. It seems that higher is warmer.
    pub temperature: Option<i64>,
    pub slots: Vec<Slot>,
    /// The packet itself, to pass it on.
    pub raw: Vec<u8>,
}

/// One packet, or None if it is not a sane one.
pub fn parse(p: &[u8]) -> Option<State> {
    if p.len() != SIZE || !p.starts_with(MAGIC) || p[9] > 1 {
        return None;
    }
    let slots = SLOTS
        .iter()
        .zip(p[17..125].as_chunks::<18>().0)
        .map(|(&name, d)| {
            let short = |i: usize| u16::from_le_bytes([d[i], d[i + 1]]);
            let long = |i: usize| i32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]);
            let (millivolts, milliamps, charged, discharged) = (short(6), short(8) as i16, long(10), long(14));
            let sane = d[0] <= 1
                && millivolts <= 15000
                && milliamps.unsigned_abs() <= 3000
                && (0..5_000_000).contains(&charged)
                && (0..5_000_000).contains(&discharged);
            sane.then_some(Slot {
                name,
                occupied: d[0] == 1 || d[1] != 0,
                running: d[0] == 1,
                program: PROGRAMS.get(d[1] as usize)?,
                // the charger tops up a full battery from time to time; its numbers stay those of the finished program
                mode: if PROGRAMS.get(d[1] as usize) == Some(&"Trickle") { "Ready" } else { MODES.get(d[2] as usize)? },
                symbol: (2..=7).contains(&d[3]).then(|| f64::from(d[3] - 2) / 5.0),
                minutes: short(4).into(),
                volts: f64::from(millivolts) / 1000.0,
                amps: f64::from(milliamps.unsigned_abs()) / 1000.0 / finer(name),
                charged: f64::from(charged) / 100.0 / finer(name),
                discharged: f64::from(discharged) / 100.0 / finer(name),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    // high byte first, unlike the slots. Before it the same at the start, after it a counter
    let temperature = Some(i64::from(u16::from_be_bytes([p[13], p[14]]))).filter(|t| *t > 0);
    let chemistry = if p[9] == 1 { "NiZn" } else { "NiMH" };
    Some(State { firmware: (p[7], p[8]), chemistry, hot: p[10] != 0, temperature, slots, raw: p.to_vec() })
}

/// The settings the manual recommends, in mA: ADJ-CHA for charging (half the capacity, or the next lower step) and ADJ-DIS
/// for discharging (a fifth, or the nearest step). None where the charger chooses by itself.
pub fn settings(size: &str, tech: &str, rated: i64) -> (Option<i64>, Option<i64>) {
    if size == "9V" {
        return (None, None);
    }
    let nizn = tech == "NiZn";
    let steps: &[i64] = if nizn { &[200, 400, 600] } else { &[150, 300, 450, 600] };
    let discharge = steps.iter().copied().min_by_key(|s| (s * 5 - rated).abs());
    let charge = [2000, 1500, 1000, 500].into_iter().find(|s| s * 2 <= rated).unwrap_or(500);
    ((!nizn).then_some(charge), discharge)
}

/// Is this more than the manual recommends for any battery (1 C, a full charge in an hour)? With ADJ-CHA on AUTO the charger
/// goes up to 2 A, whatever is written on the battery: it can't read it.
pub fn too_fast(size: &str, tech: &str, rated: i64, amps: f64) -> bool {
    size != "9V" && tech != "NiZn" && amps * 1000.0 > rated as f64 * 1.05
}

/// Cuts the byte stream into packets.
#[derive(Default)]
pub struct Splitter {
    buf: Vec<u8>,
    /// There was at least one good packet.
    pub found: bool,
}

impl Splitter {
    pub fn feed(&mut self, data: &[u8]) -> Vec<State> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            let Some(i) = self.buf.windows(MAGIC.len()).position(|w| w == MAGIC) else {
                let keep = self.buf.len().min(MAGIC.len() - 1);
                self.buf.drain(..self.buf.len() - keep);
                return out;
            };
            self.buf.drain(..i);
            if self.buf.len() < SIZE {
                return out;
            }
            match parse(&self.buf[..SIZE]) {
                Some(s) => {
                    out.push(s);
                    self.found = true;
                    self.buf.drain(..SIZE);
                }
                None => drop(self.buf.drain(..1)), // damaged: look for the next start
            }
        }
    }
}

/// Packets for tests and the demo.
pub mod pretend {
    use super::*;

    /// (slot, running, program, mode, minutes, V, A, charged, discharged)
    pub type Values = (&'static str, bool, &'static str, &'static str, u16, f64, f64, f64, f64);

    pub fn packet(slots: &[Values]) -> Vec<u8> {
        let mut p = MAGIC.to_vec();
        p.extend([1, 3, 0, 0, 2, 3, 2, 2, 0, 0]);
        for name in SLOTS {
            let mut d = [0u8; 18];
            d[3] = 32;
            if let Some(s) = slots.iter().find(|s| s.0 == name) {
                d[0] = s.1.into();
                d[1] = PROGRAMS.iter().position(|x| *x == s.2).expect("a program") as u8;
                d[2] = MODES.iter().position(|x| *x == s.3).expect("a mode") as u8;
                d[4..6].copy_from_slice(&s.4.to_le_bytes());
                d[6..8].copy_from_slice(&((s.5 * 1000.0).round() as u16).to_le_bytes());
                d[8..10].copy_from_slice(&((s.6 * 1000.0 * finer(name)).round() as i16).to_le_bytes());
                d[10..14].copy_from_slice(&((s.7 * 100.0 * finer(name)).round() as i32).to_le_bytes());
                d[14..18].copy_from_slice(&((s.8 * 100.0 * finer(name)).round() as i32).to_le_bytes());
            }
            p.extend(d);
        }
        p.extend([0x12, 0x34]);
        p
    }
}

#[cfg(test)]
mod tests {
    use super::{pretend::packet, *};

    #[test]
    fn one_packet() {
        let s = parse(&packet(&[("1", true, "Charge", "Charging", 1, 1.293, 0.514, 8.58, 0.0)])).unwrap();
        let one = &s.slots[0];
        assert_eq!((one.occupied, one.program, one.volts, one.amps, one.charged), (true, "Charge", 1.293, 0.514, 8.58));
        assert!(!s.slots[1].occupied);
    }

    #[test]
    fn a_block_has_a_finer_scale() {
        // the numbers of a real one after nine minutes; the same in slot 1 would be ten times as much
        let mut p =
            packet(&[("A", true, "Cycle", "Charging", 9, 9.289, 0.0, 0.0, 0.0), ("1", true, "Cycle", "Charging", 9, 1.4, 0.0, 0.0, 0.0)]);
        for at in [17, 17 + 4 * 18] {
            p[at + 8..at + 10].copy_from_slice(&225i16.to_le_bytes());
            p[at + 10..at + 14].copy_from_slice(&3276i32.to_le_bytes());
        }
        let s = parse(&p).unwrap();
        assert_eq!((s.slots[4].volts, s.slots[4].amps, s.slots[4].charged), (9.289, 0.0225, 3.276));
        assert_eq!((s.slots[0].amps, s.slots[0].charged), (0.225, 32.76));
    }

    #[test]
    fn battery_symbol() {
        let mut p = packet(&[("1", true, "Charge", "Charging", 16, 1.528, 0.514, 137.31, 0.0)]);
        for (byte, level) in [(32, None), (0, None), (2, Some(0.0)), (6, Some(0.8)), (7, Some(1.0)), (8, None)] {
            p[17 + 3] = byte;
            assert_eq!(parse(&p).unwrap().slots[0].symbol, level);
        }
    }

    #[test]
    fn full_battery_is_still_in() {
        let s = parse(&packet(&[("1", false, "Charge", "Ready", 56, 1.443, 0.0, 1427.23, 0.0)])).unwrap();
        assert_eq!((s.slots[0].occupied, s.slots[0].running), (true, false));
    }

    #[test]
    fn settings_as_in_the_manual() {
        assert_eq!(settings("AA", "NiMH", 1000), (Some(500), Some(150)));
        assert_eq!(settings("AA", "NiMH", 2700), (Some(1000), Some(600)));
        assert_eq!(settings("AAA", "NiMH", 800), (Some(500), Some(150)));
        assert_eq!(settings("AA", "NiZn", 1600), (None, Some(400)));
        assert_eq!(settings("9V", "NiMH", 200), (None, None));
        // the first real charge on AUTO: 1350 mAh with 2.05 A, 2600 mAh with 1.03 A
        assert!(too_fast("AA", "NiMH", 1350, 2.052) && !too_fast("AA", "NiMH", 2600, 1.028) && !too_fast("AA", "NiMH", 1350, 1.028));
    }

    #[test]
    fn stream_with_noise_and_a_damaged_packet() {
        let good = packet(&[]);
        let mut bad = good.clone();
        bad[36] = 200;
        let stream = [b"xx", &good[50..], &good, &bad, &good].concat();
        for step in [1, 7, 127, 1000] {
            let mut cut = Splitter::default();
            assert_eq!(stream.chunks(step).flat_map(|c| cut.feed(c)).count(), 2, "{step} bytes at a time");
        }
    }
}
