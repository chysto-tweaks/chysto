//! Reads this computer's startup items and DNS servers, as the Tools page
//! shows them. Changes nothing.
//!
//!     cargo run --example tools

use chysto_engine::app::App;
use chysto_engine::cleanup::Cleaner;
use chysto_engine::catalog::Catalog;
use chysto_engine::journal::Journal;
use chysto_engine::windows::{WindowsBackend, WindowsCleaner};

fn main() -> Result<(), chysto_engine::Error> {
    let app = App { catalog: Catalog::embedded()?, backend: WindowsBackend::default(), journal: Journal::default(), trial: true, hardware: None };
    println!("Startup:");
    for view in app.startup()? {
        let state = if view.enabled { "runs   " } else { "stopped" };
        println!("  {state} {:?}/{:?} {}  ({})", view.item.hive, view.item.list, view.item.name, view.item.command);
    }
    println!("DNS:");
    for view in app.dns()? {
        println!("  {} ({}): {:?}, choice {:?}", view.interface.name, view.interface.description, view.servers, view.choice);
    }
    println!("Cleanup (sizes only):");
    for found in WindowsCleaner.scan() {
        println!("  {:?}: {} MB in {} files", found.spot, found.bytes / 1_048_576, found.files);
    }
    Ok(())
}