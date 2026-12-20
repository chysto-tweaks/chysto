//! Asks winget which programs of the catalog are installed on this computer.
//! Reads only; installs nothing.
//!
//!     cargo run --example apps

use chysto_engine::apps::PackageManager;
use chysto_engine::catalog::Catalog;
use chysto_engine::winget::Winget;

fn main() -> Result<(), chysto_engine::Error> {
    let catalog = Catalog::embedded()?;
    let started = std::time::Instant::now();
    let installed = Winget.installed()?;
    let here: Vec<&str> =
        catalog.apps.iter().filter(|app| installed.contains(&app.id.to_ascii_lowercase())).map(|app| app.name.as_str()).collect();
    println!("winget lists {} packages ({:.1} s)", installed.len(), started.elapsed().as_secs_f32());
    println!("{} of {} catalog programs are installed: {}", here.len(), catalog.apps.len(), here.join(", "));
    Ok(())
}