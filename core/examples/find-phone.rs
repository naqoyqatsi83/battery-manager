//! cargo run --example find-phone [address]   Looks for the phone app in the local network and says hello.
use battery_core::find;
use std::time::Instant;

fn main() -> std::io::Result<()> {
    let start = Instant::now();
    let phones = match std::env::args().nth(1) {
        Some(a) => find::ask(&[a.parse().expect("an IPv4 address")], 4)?,
        None => {
            for (ip, len) in find::networks()? {
                println!("network around {ip}/{len}");
            }
            find::search()?
        }
    };
    println!("{} answered, {:.1} s", phones.len(), start.elapsed().as_secs_f32());
    for p in phones {
        println!("{p}: {}", find::hello(p, "Battery manager on the PC").unwrap_or_else(|e| format!("answers, but no connection: {e}")));
    }
    Ok(())
}
