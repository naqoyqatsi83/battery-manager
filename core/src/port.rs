//! The charger's USB cable: a serial port by a Silicon Labs CP2104. Only listens, never writes.
use crate::charger::{Splitter, State};
use serialport::{SerialPort, SerialPortType};
use std::io::Read;
use std::time::Duration;

const VENDOR: u16 = 0x10c4;
const PRODUCT: u16 = 0xea60;

/// Ports that could be the charger. Other devices use the same chip, only the packets tell.
fn candidates() -> Vec<(String, Option<String>)> {
    let mut all: Vec<_> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| match p.port_type {
            SerialPortType::UsbPort(u) if u.vid == VENDOR && u.pid == PRODUCT => Some((p.port_name, u.serial_number)),
            _ => None,
        })
        // on a Mac every port has two names
        .filter(|(n, _)| !n.starts_with("/dev/tty."))
        .collect();
    all.sort();
    all
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cable {
    /// No such device on the USB.
    None,
    /// It is there, but Windows has no driver for it.
    NoDriver,
    /// It is there, but the system doesn't let us read it.
    Refused(String),
    Connected,
}

pub struct Port {
    /// With the serial number.
    open: Vec<(Option<String>, Box<dyn SerialPort>, Splitter)>,
    pub cable: Cable,
    /// The serial number of the cable the last packets came from.
    pub serial: Option<String>,
}

impl Default for Port {
    fn default() -> Self {
        Port { open: Vec::new(), cable: Cable::None, serial: None }
    }
}

impl Port {
    /// Waits up to half a second for packets. Call it again and again: it also finds a cable that is plugged in later.
    pub fn listen(&mut self) -> Vec<State> {
        if self.open.is_empty() {
            self.connect();
            if self.open.is_empty() {
                std::thread::sleep(Duration::from_millis(500));
                return Vec::new();
            }
        }
        let mut out = Vec::new();
        let mut buf = [0u8; 1024];
        self.open.retain_mut(|(_, port, cut)| match port.read(&mut buf) {
            Ok(0) => false,
            Ok(n) => {
                out.extend(cut.feed(&buf[..n]));
                true
            }
            Err(e) => matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted),
        });
        // with several devices the first one that talks like the charger is it. Two chargers would write over each other
        if self.open.len() > 1
            && let Some(i) = self.open.iter().position(|p| p.2.found)
        {
            let it = self.open.swap_remove(i);
            self.open = vec![it];
        }
        self.serial = self.open.iter().find(|p| p.2.found).and_then(|p| p.0.clone());
        out
    }

    fn connect(&mut self) {
        self.cable = Cable::None;
        for (name, serial) in candidates() {
            match serialport::new(&name, 19200).timeout(Duration::from_millis(500)).open() {
                Ok(p) => {
                    self.open.push((serial, p, Splitter::default()));
                    self.cable = Cable::Connected;
                }
                Err(e) if self.cable == Cable::None => self.cable = Cable::Refused(format!("{name}: {}", e.description)),
                Err(_) => {}
            }
        }
        if self.cable == Cable::None && crate::driver::missing() {
            self.cable = Cable::NoDriver;
        }
    }
}
