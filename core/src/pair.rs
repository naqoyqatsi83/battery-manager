//! Pairing and the encrypted talk with the phone.
//!
//! The computer shows a QR code with a random key, the phone scans it. From then on both prove with every connection that
//! they know the key, and everything between them is encrypted: the Noise protocol, pattern NNpsk0, by the `snow` crate.
use crate::find::PORT;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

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

/// Goes up when one side says something new that the other one has to understand. The same number is in the app's Version.kt.
pub const WORDS: u32 = 3;

/// What the program and the app tell each other at the start of a connection, "<words> <release>", so that both notice when
/// one of them is older. The numbers are compared, not the text: 0.10.0 is newer than 0.9.0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub release: [u32; 3],
    words: u32,
}

impl Version {
    /// One from before they told it.
    pub const OLD: Version = Version { release: [0; 3], words: 0 };

    pub fn own() -> Version {
        Version::from_text(&format!("{WORDS} {}", env!("CARGO_PKG_VERSION"))).expect("a version")
    }

    /// None if it makes no sense. A build between two releases, "0.6.1-test.250", counts like the release before it.
    pub fn from_text(s: &str) -> Option<Version> {
        let (words, release) = s.trim().split_once(' ')?;
        let release: Vec<u32> = release.split('-').next()?.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
        Some(Version { release: release.try_into().ok()?, words: words.parse().ok()? })
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [a, b, c] = self.release;
        write!(f, "{} {a}.{b}.{c}", self.words)
    }
}

/// An encrypted connection to the phone.
pub struct Talk {
    stream: TcpStream,
    noise: snow::TransportState,
    /// Received, but not yet a whole message.
    buf: Vec<u8>,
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
        let mut talk = Talk { stream, noise: noise.into_transport_mode().map_err(bad)?, buf: Vec::new(), phone };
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
        self.poll(Duration::from_secs(5))?.ok_or_else(|| io::ErrorKind::TimedOut.into())
    }

    /// The next message, if one comes within this time. An error: the connection is gone.
    pub fn poll(&mut self, wait: Duration) -> io::Result<Option<String>> {
        let end = Instant::now() + wait;
        loop {
            if let Some(len) = self.buf.first_chunk::<2>().map(|l| 2 + u16::from_be_bytes(*l) as usize)
                && self.buf.len() >= len
            {
                let mut text = vec![0u8; BIGGEST];
                let n = self.noise.read_message(&self.buf[2..len], &mut text).map_err(bad)?;
                self.buf.drain(..len);
                text.truncate(n);
                return String::from_utf8(text).map(Some).map_err(bad);
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            self.stream.set_read_timeout(Some(left.max(Duration::from_millis(1))))?;
            let mut part = [0u8; 4096];
            match self.stream.read(&mut part) {
                Ok(0) => return Err(io::ErrorKind::ConnectionAborted.into()),
                Ok(n) => self.buf.extend_from_slice(&part[..n]),
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => {}
                Err(e) => return Err(e),
            }
        }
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

/// The answer to "notes". Lines that make no sense are left out: asking again wouldn't make them better.
pub fn scans(answer: &str) -> Option<Vec<Scan>> {
    let mut lines = answer.lines();
    (lines.next() == Some("notes")).then(|| lines.filter_map(scan).collect())
}

/// The command that clears them from the phone.
pub fn got(scans: &[Scan]) -> String {
    scans.iter().fold("got".to_string(), |s, x| format!("{s} {}", x.id))
}

impl Talk {
    /// The scans that wait on the phone. They stay there until `got`.
    pub fn scans(&mut self) -> io::Result<Vec<Scan>> {
        self.send("notes")?;
        let answer = self.receive()?;
        scans(&answer).ok_or_else(|| bad("unexpected answer"))
    }

    /// Tells the phone that these are safely stored here.
    pub fn got(&mut self, scans: &[Scan]) -> io::Result<()> {
        if scans.is_empty() {
            return Ok(());
        }
        self.send(&got(scans))?;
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
            let mut t = Talk { stream: s, noise: noise.into_transport_mode().unwrap(), buf: Vec::new(), phone: String::new() };
            while let Ok(text) = t.receive() {
                t.send(&text).unwrap();
                if text == "twice" {
                    t.send("new").unwrap();
                }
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
        // the phone may also speak first
        t.send("twice").unwrap();
        let wait = Duration::from_millis(200);
        assert_eq!([t.poll(wait).unwrap(), t.poll(wait).unwrap(), t.poll(wait).unwrap()], [Some("twice".into()), Some("new".into()), None]);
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
    fn older_and_newer() {
        let v = |s| Version::from_text(s).unwrap();
        assert_eq!(v("1 0.6.1"), v("1 0.6.1-test.250"));
        assert!(v("1 0.10.0") > v("1 0.9.0") && v("1 0.6.1") < v("2 0.6.1") && v("1 1.0.0") > v("2 0.9.9"));
        assert!(Version::OLD < Version::own());
        assert_eq!(v(&Version::own().to_string()), Version::own());
        for s in ["", "1", "0.6.1", "1 0.6", "x 0.6.1", "1 0.6.x", "1 0.-6.1", "1 0.6.1 more"] {
            assert_eq!(Version::from_text(s), None, "{s}");
        }
        // the app has the same number
        let app = concat!(env!("CARGO_MANIFEST_DIR"), "/../android/app/src/main/java/app/batterymanager/Version.kt");
        assert!(std::fs::read_to_string(app).unwrap().lines().any(|l| l.trim() == format!("const val WORDS = {WORDS}")));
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
