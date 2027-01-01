//! Sends retained messages to an MQTT broker: only what is needed for that, MQTT 3.1.1 with QoS 0, and nothing is ever received.
//! Off until somebody enters a broker in the settings.
use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, RootCertStore, SignatureScheme, StreamOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(10);
/// The broker tells everybody that this program is gone when it hears nothing for one and a half times this.
pub const KEEP_ALIVE: u16 = 60;

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub tls: bool,
    pub user: String,
    pub password: String,
    /// The fingerprint of a certificate that somebody has trusted here. Empty: only those that every browser accepts.
    pub pin: String,
}

impl Config {
    /// None: there is none, so nothing is sent.
    pub fn load(file: &Path) -> Option<Config> {
        let v: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
        let text = |name: &str| v[name].as_str().unwrap_or_default().to_string();
        let c = Config {
            host: text("host"),
            port: v["port"].as_u64()?.try_into().ok()?,
            tls: v["tls"] != false,
            user: text("user"),
            password: text("password"),
            pin: text("pin"),
        };
        (!c.host.is_empty()).then_some(c)
    }

    /// Readable only by the user: the password is in there. Not in the database, that is copied for a backup now and then.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        let v =
            json!({ "host": self.host, "port": self.port, "tls": self.tls, "user": self.user, "password": self.password, "pin": self.pin });
        crate::work::write_secret(file, v.to_string().as_bytes())
    }
}

#[derive(Debug)]
pub enum Problem {
    /// Nobody vouches for this certificate. Its fingerprint, to ask whether it is the right one.
    Unknown(String),
    Other(String),
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Problem::Unknown(_) => write!(f, "the broker has another certificate than before"),
            Problem::Other(why) => f.write_str(why),
        }
    }
}

impl From<io::Error> for Problem {
    fn from(e: io::Error) -> Problem {
        Problem::Other(match e.kind() {
            io::ErrorKind::ConnectionRefused => "nobody listens at this address and port".into(),
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => "no answer".into(),
            io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset => "the broker has hung up".into(),
            _ => e.to_string(),
        })
    }
}

/// "AB:CD:...", as other programs show it.
fn fingerprint(cert: &[u8]) -> String {
    Sha256::digest(cert).iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
}

/// Accepts what every browser accepts, or exactly the certificate that was trusted here.
#[derive(Debug)]
struct Trust {
    usual: Arc<WebPkiServerVerifier>,
    pin: String,
    seen: Mutex<Option<String>>,
}

impl ServerCertVerifier for Trust {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        others: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let own = fingerprint(cert);
        if !self.pin.is_empty() {
            // with a pin nothing else counts, also no other one with a good name
            if own == self.pin {
                return Ok(ServerCertVerified::assertion());
            }
        } else if self.usual.verify_server_cert(cert, others, name, ocsp, now).is_ok() {
            return Ok(ServerCertVerified::assertion());
        }
        *self.seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(own);
        Err(rustls::Error::General("unknown certificate".into()))
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.usual.verify_tls12_signature(message, cert, dss)
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.usual.verify_tls13_signature(message, cert, dss)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.usual.supported_verify_schemes()
    }
}

trait Wire: Read + Write + Send {}
impl<T: Read + Write + Send> Wire for T {}

pub struct Broker {
    wire: Box<dyn Wire>,
}

fn text(s: &str) -> Vec<u8> {
    [&(s.len() as u16).to_be_bytes(), s.as_bytes()].concat()
}

fn packet(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    let mut n = body.len();
    loop {
        out.push((n % 128) as u8 | if n > 127 { 128 } else { 0 });
        n /= 128;
        if n == 0 {
            break;
        }
    }
    out.extend_from_slice(body);
    out
}

impl Broker {
    /// `will`: what the broker tells everybody when this program is gone, topic and message.
    pub fn connect(c: &Config, id: &str, will: (&str, &str)) -> Result<Broker, Problem> {
        let mut last = Problem::Other("this address isn't known".into());
        let all = (c.host.as_str(), c.port).to_socket_addrs().map_err(|_| Problem::Other("this address isn't known".into()))?;
        let mut tcp = None;
        for a in all {
            match TcpStream::connect_timeout(&a, WAIT) {
                Ok(t) => {
                    tcp = Some(t);
                    break;
                }
                Err(e) => last = e.into(),
            }
        }
        let Some(tcp) = tcp else { return Err(last) };
        tcp.set_read_timeout(Some(WAIT))?;
        tcp.set_write_timeout(Some(WAIT))?;
        let _ = tcp.set_nodelay(true);
        let mut b = Broker { wire: if c.tls { Box::new(secure(c, tcp)?) } else { Box::new(tcp) } };
        // clean session, will retained; then the name and the password if there are some
        let mut flags = 0b0010_0110;
        let mut body = [text(id), text(will.0), text(will.1)].concat();
        if !c.user.is_empty() {
            flags |= 0b1000_0000;
            body.extend(text(&c.user));
            if !c.password.is_empty() {
                flags |= 0b0100_0000;
                body.extend(text(&c.password));
            }
        }
        let head = [&text("MQTT")[..], &[4, flags], &KEEP_ALIVE.to_be_bytes()].concat();
        b.wire.write_all(&packet(0x10, &[head, body].concat()))?;
        b.wire.flush()?;
        let mut answer = [0; 4];
        b.wire.read_exact(&mut answer)?;
        match answer {
            [0x20, 2, _, 0] => Ok(b),
            [0x20, 2, _, 4 | 5] => Err(Problem::Other("the broker refuses this user or password".into())),
            _ => Err(Problem::Other("this is no MQTT broker, or it refuses this program".into())),
        }
    }

    /// The broker keeps it for those that come later. An empty message deletes it there.
    pub fn publish(&mut self, topic: &str, message: &str) -> Result<(), Problem> {
        self.wire.write_all(&packet(0x31, &[&text(topic), message.as_bytes()].concat()))?;
        Ok(self.wire.flush()?)
    }

    /// Is it still there? Also keeps the connection open.
    pub fn ping(&mut self) -> Result<(), Problem> {
        self.wire.write_all(&[0xC0, 0])?;
        self.wire.flush()?;
        let mut answer = [0; 2];
        self.wire.read_exact(&mut answer)?;
        if answer == [0xD0, 0] { Ok(()) } else { Err(Problem::Other("nonsense from the broker".into())) }
    }

    /// Without the will: this is no accident.
    pub fn leave(mut self) {
        let _ = self.wire.write_all(&[0xE0, 0]).and_then(|_| self.wire.flush());
    }
}

fn secure(c: &Config, mut tcp: TcpStream) -> Result<StreamOwned<ClientConnection, TcpStream>, Problem> {
    let other = |e: &dyn std::fmt::Display| Problem::Other(format!("no encrypted connection: {e}"));
    // see newer.rs
    #[allow(deprecated)]
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let roots = Arc::new(RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() });
    let usual = WebPkiServerVerifier::builder_with_provider(roots, crypto.clone()).build().map_err(|e| other(&e))?;
    let trust = Arc::new(Trust { usual, pin: c.pin.clone(), seen: Mutex::default() });
    let config = ClientConfig::builder_with_provider(crypto)
        .with_safe_default_protocol_versions()
        .map_err(|e| other(&e))?
        .dangerous()
        .with_custom_certificate_verifier(trust.clone())
        .with_no_client_auth();
    let name = ServerName::try_from(c.host.clone()).map_err(|e| other(&e))?;
    let mut tls = ClientConnection::new(Arc::new(config), name).map_err(|e| other(&e))?;
    while tls.is_handshaking() {
        if let Err(e) = tls.complete_io(&mut tcp) {
            let seen = trust.seen.lock().unwrap_or_else(|e| e.into_inner()).take();
            return Err(seen.map_or_else(|| other(&e), Problem::Unknown));
        }
    }
    Ok(StreamOwned::new(tls, tcp))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::net::TcpListener;

    /// Reads one packet: its first byte and the rest.
    pub fn read(s: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
        let mut one = [0; 1];
        s.read_exact(&mut one)?;
        let (kind, mut n, mut by) = (one[0], 0usize, 1);
        loop {
            s.read_exact(&mut one)?;
            n += usize::from(one[0] & 127) * by;
            by *= 128;
            if one[0] < 128 {
                break;
            }
        }
        let mut body = vec![0; n];
        s.read_exact(&mut body)?;
        Ok((kind, body))
    }

    pub fn message((kind, body): (u8, Vec<u8>)) -> (String, String) {
        assert_eq!(kind, 0x31);
        let n = usize::from(u16::from_be_bytes([body[0], body[1]]));
        (String::from_utf8(body[2..2 + n].to_vec()).unwrap(), String::from_utf8(body[2 + n..].to_vec()).unwrap())
    }

    pub fn here(l: &TcpListener) -> Config {
        Config {
            host: "127.0.0.1".into(),
            port: l.local_addr().unwrap().port(),
            user: "u".into(),
            password: "secret".into(),
            ..Config::default()
        }
    }

    #[test]
    fn talks_to_a_broker() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let c = here(&l);
        let broker = std::thread::spawn(move || {
            let mut s = l.accept().unwrap().0;
            let hello = read(&mut s).unwrap();
            s.write_all(&[0x20, 2, 0, 0]).unwrap();
            let first = message(read(&mut s).unwrap());
            assert_eq!(read(&mut s).unwrap(), (0xC0, vec![]));
            s.write_all(&[0xD0, 0]).unwrap();
            assert_eq!(read(&mut s).unwrap(), (0xE0, vec![]));
            (hello, first)
        });
        let mut b = Broker::connect(&c, "me", ("x/status", "offline")).unwrap();
        let long = "\u{20ac}".repeat(7000);
        b.publish("x/y", &long).unwrap();
        b.ping().unwrap();
        b.leave();
        let (hello, first) = broker.join().unwrap();
        assert_eq!(hello, (0x10, b"\0\x04MQTT\x04\xe6\0\x3c\0\x02me\0\x08x/status\0\x07offline\0\x01u\0\x06secret".to_vec()));
        assert_eq!(first, ("x/y".into(), long));
    }

    #[test]
    fn says_what_is_wrong() {
        for (answer, why) in [(&[0x20u8, 2, 0, 5][..], "user or password"), (b"HTTP/1.1 400", "no MQTT broker"), (b"", "hung up")] {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            let c = here(&l);
            let t = std::thread::spawn(move || {
                let mut s = l.accept().unwrap().0;
                read(&mut s).unwrap();
                s.write_all(answer).unwrap();
            });
            let e = Broker::connect(&c, "me", ("s", "off")).err().unwrap().to_string();
            assert!(e.contains(why), "{e}");
            t.join().unwrap();
        }
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let c = here(&l);
        drop(l);
        assert!(Broker::connect(&c, "me", ("s", "off")).err().unwrap().to_string().contains("nobody listens"));
    }

    #[test]
    fn the_password_is_only_for_the_user() {
        let file = std::env::temp_dir().join(format!("battery-manager-mqtt-{}.json", std::process::id()));
        assert!(Config::load(&file).is_none());
        let c = Config { host: "h".into(), port: 8883, tls: true, user: "u".into(), password: "\"p\\".into(), pin: "AB".into() };
        c.save(&file).unwrap();
        assert!(Config::load(&file).as_ref() == Some(&c));
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&file).unwrap().permissions()) & 0o777, 0o600);
        std::fs::remove_file(&file).unwrap();
    }

    /// A broker with TLS: BROKER="host port" cargo test -p battery-manager a_real_broker -- --ignored --nocapture
    /// It only looks at the certificate and is refused then, because it has no user.
    #[test]
    #[ignore = "needs a broker"]
    fn a_real_broker() {
        let Ok(at) = std::env::var("BROKER") else { return };
        let (host, port) = at.split_once(' ').unwrap();
        let mut c = Config { host: host.into(), port: port.parse().unwrap(), tls: true, ..Config::default() };
        let Err(Problem::Unknown(pin)) = Broker::connect(&c, "test", ("s", "off")) else { panic!("its certificate should be unknown") };
        println!("{pin}");
        c.pin = pin;
        println!("with the pin: {}", Broker::connect(&c, "test", ("s", "off")).err().unwrap());
        c.pin = c.pin.replace('A', "B");
        assert!(matches!(Broker::connect(&c, "test", ("s", "off")), Err(Problem::Unknown(_))));
    }
}
