//! cargo run -p battery-core --example history -- <database> [import <old python database>] [folder <common folder>]
//! Shows the history of a database; before that, takes over an old one or exchanges the diaries.
use battery_core::{diary, store::Store};
use std::path::Path;

fn main() -> battery_core::store::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut s = Store::open(Path::new(args.first().ok_or("which database?")?))?;
    for x in args[1..].chunks(2) {
        match x {
            [a, file] if a == "import" => println!("{} sessions taken over", s.import_python(Path::new(file))?),
            [a, folder] if a == "folder" => {
                diary::join(Path::new(folder))?;
                println!("{:?}", diary::exchange(&mut s, Path::new(folder))?);
            }
            _ => return Err("import <file> or folder <path>".into()),
        }
    }
    let capacity = s.capacities()?;
    for b in s.batteries()? {
        let c = capacity.get(&b.id).map_or("not measured".into(), |c| format!("{c:.0} mAh, {:.0} %", 100.0 * c / b.model.rated as f64));
        println!("{:>5}  {} {}, {}, {} mAh: {c}", b.no, b.model.vendor, b.model.name, b.model.size, b.model.rated);
        for x in s.sessions(Some(&b.id))? {
            let n = s.samples(&x.id)?.len();
            println!(
                "       {:.0} slot {} {} {}: in {:.0}, out {:.0}, {} min, {n} samples",
                x.started,
                x.slot,
                x.program.unwrap_or_default(),
                x.mode,
                x.charged,
                x.discharged,
                x.minutes
            );
        }
    }
    println!("{} sessions altogether", s.sessions(None)?.len());
    Ok(())
}
