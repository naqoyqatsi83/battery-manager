//! Pairing and the encrypted talk with the phone.
//!
//! The computer shows a QR code with a random key, the phone scans it. From then on both prove with every connection that
//! they know the key, and everything between them is encrypted: the Noise protocol, pattern NNpsk0, by the `snow` crate.
use crate::find::PORT;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

const PATTERN: &str = "Noise_NNpsk0_25519_ChaChaPoly_SHA256";
const PROLOGUE: &[u8] = b"battery-manager 1";
const BIGGEST: usize = 65535;

#[derive(Clone, PartialEq, Eq)]
pub struct Key([u8; 32]);

// so that the key can't end up in a log by accident
impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(..)")
    }
}

impl Key {
    pub fn random() -> io::Result<Key> {
        let mut k = [0u8; 32];
        getrandom::fill(&mut k)?;
        Ok(Key(k))
    }

    pub fn from_text(s: &str) -> Option<Key> {
        data_encoding::BASE64URL_NOPAD.decode(s.as_bytes()).ok()?.try_into().ok().map(Key)
    }

    pub fn to_text(&self) -> String {
        data_encoding::BASE64URL_NOPAD.encode(&self.0)
    }

    /// What the QR code says.
    pub fn invitation(&self) -> String {
        format!("BMP1.{}", self.to_text())
    }
}

/// An encrypted connection to the phone.
pub struct Talk {
    stream: TcpStream,
    noise: snow::TransportState,
    /// The phone's name, as it calls itself.
    pub phone: String,
}

fn bad(e: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}

fn send(s: &mut TcpStream, frame: &[u8]) -> io::Result<()> {
    let mut out = (frame.len() as u16).to_be_bytes().to_vec();
    out.extend_from_slice(frame);
    s.write_all(&out)
}

fn receive(s: &mut TcpStream) -> io::Result<Vec<u8>> {
    let mut len = [0u8; 2];
    s.read_exact(&mut len)?;
    let mut frame = vec![0u8; u16::from_be_bytes(len) as usize];
    s.read_exact(&mut frame)?;
    Ok(frame)
}

impl Talk {
    /// Connects and checks that the phone knows the key. Another phone, or one that isn't paired yet, hangs up: an error.
    pub fn start(phone: Ipv4Addr, port: u16, key: &Key, own_name: &str) -> io::Result<Talk> {
        let mut stream = TcpStream::connect_timeout(&SocketAddr::from((phone, port)), Duration::from_secs(3))?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        stream.set_nodelay(true)?;
        let mut noise = snow::Builder::new(PATTERN.parse().map_err(bad)?)
            .prologue(PROLOGUE)
            .and_then(|b| b.psk(0, &key.0))
            .and_then(|b| b.build_initiator())
            .map_err(bad)?;
        let mut buf = vec![0u8; BIGGEST];
        let n = noise.write_message(own_name.as_bytes(), &mut buf).map_err(bad)?;
        send(&mut stream, &buf[..n])?;
        let answer = receive(&mut stream)?;
        let n = noise.read_message(&answer, &mut buf).map_err(bad)?;
        let phone = String::from_utf8_lossy(&buf[..n]).chars().filter(|c| !c.is_control()).take(40).collect();
        let mut talk = Talk { stream, noise: noise.into_transport_mode().map_err(bad)?, phone };
        // only this proves to the phone that it isn't hearing a recording
        talk.send("ready")?;
        match talk.receive()?.as_str() {
            "ready" => Ok(talk),
            _ => Err(bad("unexpected answer")),
        }
    }

    pub fn send(&mut self, text: &str) -> io::Result<()> {
        let mut buf = vec![0u8; BIGGEST];
        let n = self.noise.write_message(text.as_bytes(), &mut buf).map_err(bad)?;
        send(&mut self.stream, &buf[..n])
    }

    pub fn receive(&mut self) -> io::Result<String> {
        let frame = receive(&mut self.stream)?;
        let mut buf = vec![0u8; BIGGEST];
        let n = self.noise.read_message(&frame, &mut buf).map_err(bad)?;
        String::from_utf8(buf[..n].to_vec()).map_err(bad)
    }
}

/// The batteries in the charger at one moment, as the phone's camera saw them.
#[derive(Debug, PartialEq, Eq)]
pub struct Scan {
    pub id: u64,
    /// Unix time.
    pub time: i64,
    /// Battery numbers from left to right. Empty slots are not in here: only the charger knows them.
    pub batteries: Vec<u16>,
}

fn scan(line: &str) -> Option<Scan> {
    let mut w = line.split(' ');
    let (id, time) = (w.next()?.parse().ok()?, w.next()?.parse().ok()?);
    let batteries: Vec<u16> = w.map(str::parse).collect::<Result<_, _>>().ok()?;
    (!batteries.is_empty()).then_some(Scan { id, time, batteries })
}

impl Talk {
    /// The scans that wait on the phone. They stay there until `got`.
    pub fn scans(&mut self) -> io::Result<Vec<Scan>> {
        self.send("notes")?;
        let answer = self.receive()?;
        let mut lines = answer.lines();
        if lines.next() != Some("notes") {
            return Err(bad("unexpected answer"));
        }
        lines.map(|l| scan(l).ok_or_else(|| bad("a scan I can't read"))).collect()
    }

    /// Tells the phone that these are safely stored here.
    pub fn got(&mut self, scans: &[Scan]) -> io::Result<()> {
        if scans.is_empty() {
            return Ok(());
        }
        self.send(&scans.iter().fold("got".to_string(), |s, x| format!("{s} {}", x.id)))?;
        self.receive().map(|_| ())
    }
}

pub fn talk(phone: Ipv4Addr, key: &Key, own_name: &str) -> io::Result<Talk> {
    Talk::start(phone, PORT, key, own_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A phone in a few lines, with snow on its side too. The Kotlin side is checked against this one by tests/pretend.sh.
    fn phone(key: Key) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut noise =
                snow::Builder::new(PATTERN.parse().unwrap()).prologue(PROLOGUE).unwrap().psk(0, &key.0).unwrap().build_responder().unwrap();
            let mut buf = vec![0u8; BIGGEST];
            let Ok(_) = noise.read_message(&receive(&mut s).unwrap(), &mut buf) else { return };
            let n = noise.write_message(b"Test\x07 phone", &mut buf).unwrap();
            send(&mut s, &buf[..n]).unwrap();
            let mut t = Talk { stream: s, noise: noise.into_transport_mode().unwrap(), phone: String::new() };
            while let Ok(text) = t.receive() {
                t.send(&text).unwrap();
            }
        });
        port
    }

    #[test]
    fn same_key() {
        let key = Key::random().unwrap();
        let mut t = Talk::start(Ipv4Addr::LOCALHOST, phone(key.clone()), &key, "PC").unwrap();
        assert_eq!(t.phone, "Test phone");
        t.send("slot 1: \u{e1}").unwrap();
        assert_eq!(t.receive().unwrap(), "slot 1: \u{e1}");
    }

    #[test]
    fn scans_as_text() {
        assert_eq!(scan("10001 1000 4602 4603"), Some(Scan { id: 10001, time: 1000, batteries: vec![4602, 4603] }));
        for wrong in ["", "1", "1 2", "1 2 x", "1 2 99999"] {
            assert_eq!(scan(wrong), None);
        }
    }

    #[test]
    fn other_key() {
        assert!(Talk::start(Ipv4Addr::LOCALHOST, phone(Key::random().unwrap()), &Key::random().unwrap(), "PC").is_err());
    }

    #[test]
    fn key_as_text() {
        let key = Key::random().unwrap();
        assert_eq!(Key::from_text(&key.to_text()), Some(key.clone()));
        assert_eq!(Key::from_text("short"), None);
        assert_eq!(format!("{key:?}"), "Key(..)");
        assert_eq!(key.invitation().len(), 48);
    }
}
