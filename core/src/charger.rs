//! The Voltcraft CM 2016's packets: once a second, 127 bytes, 19200 baud 8N1. It only talks, it takes no commands.
//!
//! Layout (first documented at <https://sarnau.info/charge-master-2016-serial-protocol/>): "CM2016 ", 10 bytes about the
//! charger, 6 slots of 18 bytes, 2 bytes checksum of an unknown kind. The checksum can't be verified, so `parse` refuses
//! packets whose values make no sense.

pub const SIZE: usize = 127;
const MAGIC: &[u8] = b"CM2016 ";
/// A and B are for 9 V blocks.
pub const SLOTS: [&str; 6] = ["1", "2", "3", "4", "A", "B"];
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
    pub fn finished(&self) -> bool {
        matches!(self.mode, "Ready" | "Error")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub firmware: (u8, u8),
    pub chemistry: &'static str,
    pub hot: bool,
    pub slots: Vec<Slot>,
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
                mode: MODES.get(d[2] as usize)?,
                minutes: short(4).into(),
                volts: f64::from(millivolts) / 1000.0,
                amps: f64::from(milliamps.unsigned_abs()) / 1000.0,
                charged: f64::from(charged) / 100.0,
                discharged: f64::from(discharged) / 100.0,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(State { firmware: (p[7], p[8]), chemistry: if p[9] == 1 { "NiZn" } else { "NiMH" }, hot: p[10] != 0, slots })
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
                d[8..10].copy_from_slice(&((s.6 * 1000.0).round() as i16).to_le_bytes());
                d[10..14].copy_from_slice(&((s.7 * 100.0).round() as i32).to_le_bytes());
                d[14..18].copy_from_slice(&((s.8 * 100.0).round() as i32).to_le_bytes());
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
    fn full_battery_is_still_in() {
        let s = parse(&packet(&[("1", false, "Charge", "Ready", 56, 1.443, 0.0, 1427.23, 0.0)])).unwrap();
        assert_eq!((s.slots[0].occupied, s.slots[0].running), (true, false));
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
