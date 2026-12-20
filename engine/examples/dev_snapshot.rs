//! Prints the catalog as the interface sees it on a fresh fake system.
//! The browser preview of the interface runs on this file instead of the engine.
//!
//!     cargo run --example dev_snapshot > ../src/dev/snapshot.json

use chysto_engine::app::App;
use chysto_engine::backend::FakeBackend;
use chysto_engine::catalog::Catalog;
use chysto_engine::hardware::Hardware;
use chysto_engine::journal::Journal;

fn main() -> Result<(), chysto_engine::Error> {
    let catalog = Catalog::embedded()?;
    let backend = FakeBackend::with_defaults(&catalog);
    let app = App { catalog, backend, journal: Journal::default(), trial: true, hardware: Some(Hardware::example()) };
    println!("{}", serde_json::to_string_pretty(&app.snapshot())?);
    Ok(())
}
