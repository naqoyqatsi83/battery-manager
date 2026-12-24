//! The computer's side of the phone connection, until there is a window for it:
//!   cargo run -p battery-core --example phone -- pair       shows a QR code for the app to scan, and waits for the phone
//!   cargo run -p battery-core --example phone               finds the paired phone and says hello
//!   ... -- at <address>                                     the same, without the search
//! The key is kept in ~/.local/share/battery-manager/phone.key (or PHONE_KEY=<file>), readable only by you.
use battery_core::{find, pair};
use std::io::{self, Write};
use std::net::Ipv4Addr;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const NAME: &str = "Battery manager on the PC";

fn key_file() -> PathBuf {
    std::env::var_os("PHONE_KEY").map_or_else(
        || PathBuf::from(std::env::var_os("HOME").expect("HOME")).join(".local/share/battery-manager/phone.key"),
        PathBuf::from,
    )
}

fn save(key: &pair::Key) -> io::Result<()> {
    let file = key_file();
    std::fs::create_dir_all(file.parent().expect("a folder"))?;
    let new = file.with_extension("new");
    let _ = std::fs::remove_file(&new);
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?.write_all(key.to_text().as_bytes())?;
    std::fs::rename(new, file)
}

/// Black on white, whatever the terminal's colors are; two rows in one line.
fn show(text: &str) {
    let qr = qrcode::QrCode::new(text).expect("short enough");
    let (w, c) = (qr.width() as i32, qr.to_colors());
    let dark = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < w && c[(y * w + x) as usize] == qrcode::Color::Dark;
    for y in (-4..w + 4).step_by(2) {
        let row: String = (-4..w + 4)
            .map(|x| match (dark(x, y), dark(x, y + 1)) {
                (true, true) => '\u{2588}',
                (true, false) => '\u{2580}',
                (false, true) => '\u{2584}',
                _ => ' ',
            })
            .collect();
        println!("\x1b[38;2;0;0;0;48;2;255;255;255m{row}\x1b[0m");
    }
}

fn phones(at: Option<Ipv4Addr>) -> io::Result<Vec<Ipv4Addr>> {
    at.map_or_else(find::search, |a| find::ask(&[a], 3))
}

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let at = args.iter().position(|a| a == "at").map(|i| args[i + 1].parse().expect("an IPv4 address"));
    if args.first().is_some_and(|a| a == "pair") {
        let key = pair::Key::random()?;
        show(&key.invitation());
        println!("Open the app on the phone, tap \"Pair with a computer\" and scan this. Waiting for two minutes ...");
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(120) {
            for p in phones(at)? {
                if let Ok(t) = pair::talk(p, &key, NAME) {
                    save(&key)?;
                    println!("Paired with {} ({p}).", t.phone);
                    return Ok(());
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        println!("No phone scanned it. Nothing was changed.");
        std::process::exit(1);
    }
    let key = std::fs::read_to_string(key_file()).ok().and_then(|s| pair::Key::from_text(s.trim()));
    let Some(key) = key else {
        println!("No phone is paired yet: start this with \"pair\".");
        std::process::exit(1);
    };
    let start = Instant::now();
    let all = phones(at)?;
    println!("{} answered, {:.1} s", all.len(), start.elapsed().as_secs_f32());
    for p in all {
        match pair::talk(p, &key, NAME) {
            Ok(mut t) => {
                println!("{p}: {}, paired and encrypted", t.phone);
                // only a look: they stay on the phone
                match t.scans() {
                    Ok(s) => s.iter().for_each(|s| println!("  scan at {}: {:?}", s.time, s.batteries)),
                    Err(e) => println!("  no scans: {e}"),
                }
            }
            Err(e) => println!("{p}: not the paired phone ({e})"),
        }
    }
    Ok(())
}
