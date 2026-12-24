//! cargo run --example find-phone [address]   Looks for the phone app in the local network and says hello.
use battery_core::find;
use std::time::Instant;

fn main() -> std::io::Result<()> {
    let start = Instant::now();
    let targets = match std::env::args().nth(1) {
        Some(a) => vec![a.parse().expect("an IPv4 address")],
        None => {
            let nets = find::networks()?;
            for (ip, len) in &nets {
                println!("searching around {ip}/{len}");
            }
            nets.iter().flat_map(|&(ip, len)| find::neighbours(ip, len)).collect()
        }
    };
    let phones = find::ask(&targets, 4)?;
    println!("asked {} addresses, {} answered, {:.1} s", targets.len(), phones.len(), start.elapsed().as_secs_f32());
    for p in phones {
        println!("{p}: {}", find::hello(p, "Battery manager on the PC").unwrap_or_else(|e| format!("answers, but no connection: {e}")));
    }
    Ok(())
}
