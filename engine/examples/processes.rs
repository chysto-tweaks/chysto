//! Prints what is running, the way the Processes page shows it. Reads only.
//!
//!     cargo run --release --example processes [seconds]

use std::time::{Duration, Instant};

use chysto_engine::processes::{icon, look, Kind, Watcher};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let seconds: u64 = std::env::args().nth(1).map_or(Ok(6), |text| text.parse())?;
    let mut watcher = Watcher::default();
    let until = Instant::now() + Duration::from_secs(seconds);
    let mut took = Vec::new();
    let found = loop {
        let start = Instant::now();
        let found = look(&mut watcher, &[])?;
        took.push(start.elapsed().as_millis());
        if Instant::now() >= until {
            break found;
        }
        std::thread::sleep(Duration::from_secs(2));
    };
    println!("{} processes, {} lines, cpu {:?}, looks took {took:?} ms", found.count, found.groups.len(), found.cpu_pct.map(f64::round));
    for kind in [Kind::App, Kind::Explorer, Kind::System] {
        println!("\n{kind:?}");
        for group in found.groups.iter().filter(|g| g.kind == kind).take(25) {
            let picture = group.path.as_deref().and_then(icon).map_or(0, |i| i.len());
            println!(
                "  {:>7.1} MB {:>5.1}%  x{:<3} {:<28} {} [{}] window={} icon={picture}",
                group.ram as f64 / 1048576.0,
                group.cpu_pct.unwrap_or(0.0),
                group.processes.len(),
                group.exe,
                group.name,
                group.publisher.as_deref().unwrap_or("-"),
                group.windowed,
            );
        }
    }
    for (what, pick) in [("hung", true), ("left over", false)] {
        println!("\n{what}:");
        for group in &found.groups {
            for p in group.processes.iter().filter(|p| if pick { p.hung } else { p.leftover }) {
                println!("  {} (process {})", group.exe, p.id.pid);
            }
        }
    }
    Ok(())
}
