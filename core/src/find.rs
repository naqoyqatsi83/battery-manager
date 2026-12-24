//! Finds the phone in the local network. The computer asks every address, the phone only answers: a firewall sees the
//! answer to a question of its own computer and lets it in, so nobody needs an exception.
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::time::{Duration, Instant};

pub const PORT: u16 = 48160;
const ASK: &[u8; 4] = b"BMQ1";
const ANSWER: &[u8; 4] = b"BMA1";
/// The biggest network that is searched. Bigger ones are cut to the part around the own address.
const WIDEST: u8 = 22;

/// Questions to addresses where nobody lives wait in the socket's send buffer for seconds. One socket holds about 200 of
/// them and then drops the rest, so the addresses are shared out between sockets.
const PER_SOCKET: usize = 100;

/// Own addresses with the length of their network, private ones only. The network that leads to the internet comes first:
/// the others are mostly virtual ones (containers, virtual machines).
pub fn networks() -> io::Result<Vec<(Ipv4Addr, u8)>> {
    let mut all: Vec<_> = if_addrs::get_if_addrs()?
        .into_iter()
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(a) if a.ip.is_private() => Some((a.ip, a.netmask.to_bits().count_ones() as u8)),
            _ => None,
        })
        .filter(|&(_, len)| len <= 30)
        .collect();
    all.sort();
    all.dedup();
    // connecting a UDP socket sends nothing, it only picks the way out
    let way_out = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|s| s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).and(s.local_addr()));
    if let Ok(SocketAddr::V4(own)) = way_out {
        all.sort_by_key(|(ip, _)| ip != own.ip());
    }
    Ok(all)
}

/// Every other address in the network.
pub fn neighbours(own: Ipv4Addr, len: u8) -> Vec<Ipv4Addr> {
    let size = 1u32 << (32 - len.clamp(WIDEST, 30));
    let first = own.to_bits() & !(size - 1);
    (first + 1..first + size - 1).map(Ipv4Addr::from_bits).filter(|&a| a != own).collect()
}

/// Searches one network after the other, until somebody answers.
pub fn search() -> io::Result<Vec<Ipv4Addr>> {
    for (own, len) in networks()? {
        let found = ask(&neighbours(own, len), 3)?;
        if !found.is_empty() {
            return Ok(found);
        }
    }
    Ok(Vec::new())
}

/// Asks all of them up to `rounds` times (a sleeping Wi-Fi radio can miss the first one). Stops after the first round with an answer.
pub fn ask(targets: &[Ipv4Addr], rounds: u32) -> io::Result<Vec<Ipv4Addr>> {
    let mut question = [0u8; 20];
    question[..4].copy_from_slice(ASK);
    getrandom::fill(&mut question[4..]).map_err(io::Error::other)?;
    let mut parts = Vec::new();
    for part in targets.chunks(PER_SOCKET) {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.set_nonblocking(true)?;
        parts.push((socket, part));
    }
    let mut found = Vec::new();
    let mut listen = |socket: &UdpSocket| {
        let mut buf = [0u8; 64];
        // up to 64 at once; errors are "nothing there" or, on Windows, a refusal from an address without the app
        for _ in 0..64 {
            match socket.recv_from(&mut buf) {
                Ok((20, SocketAddr::V4(from)))
                    if from.port() == PORT && buf[..4] == *ANSWER && buf[4..20] == question[4..] && targets.contains(from.ip()) =>
                {
                    if !found.contains(from.ip()) {
                        found.push(*from.ip());
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                _ => {}
            }
        }
        !found.is_empty()
    };
    for _ in 0..rounds {
        for (socket, part) in &parts {
            for &t in *part {
                let _ = socket.send_to(&question, (t, PORT));
                listen(socket);
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        let end = Instant::now() + Duration::from_millis(600);
        let mut answered = false;
        while Instant::now() < end {
            for (socket, _) in &parts {
                answered |= listen(socket);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if answered {
            break;
        }
    }
    Ok(found)
}

/// Says hello and returns the phone's name.
pub fn hello(phone: Ipv4Addr, own_name: &str) -> io::Result<String> {
    let mut s = TcpStream::connect_timeout(&SocketAddr::new(IpAddr::V4(phone), PORT), Duration::from_secs(3))?;
    s.set_read_timeout(Some(Duration::from_secs(3)))?;
    s.write_all(format!("BM1 {own_name}\n").as_bytes())?;
    let mut line = String::new();
    BufReader::new(s.take(100)).read_line(&mut line)?;
    match line.strip_prefix("BM1 ").and_then(|l| l.strip_suffix('\n')) {
        Some(name) => Ok(name.chars().filter(|c| (' '..='~').contains(c)).collect()),
        None => Err(io::Error::new(io::ErrorKind::InvalidData, "not the battery app")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_of_a_home_network() {
        let n = neighbours(Ipv4Addr::new(192, 168, 7, 20), 24);
        assert_eq!((n.len(), n[0], n[252]), (253, Ipv4Addr::new(192, 168, 7, 1), Ipv4Addr::new(192, 168, 7, 254)));
        assert!(!n.contains(&Ipv4Addr::new(192, 168, 7, 20)));
    }

    #[test]
    fn a_huge_network_is_cut() {
        let n = neighbours(Ipv4Addr::new(10, 1, 6, 9), 8);
        assert_eq!((n.len(), n[0]), (1021, Ipv4Addr::new(10, 1, 4, 1)));
    }

    #[test]
    fn nobody_there() {
        assert!(ask(&[Ipv4Addr::new(127, 0, 0, 77)], 1).unwrap().is_empty());
    }
}
