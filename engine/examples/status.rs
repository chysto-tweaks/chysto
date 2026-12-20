//! Reads this computer and prints the state of every tweak in the catalog,
//! then the dry-run plan of one preset. Changes nothing.
//!
//!     cargo run --example status -- ../catalog gamer

use std::path::PathBuf;

use chysto_engine::backend::SystemBackend;
use chysto_engine::catalog::Catalog;
use chysto_engine::engine::{detect, plan};
use chysto_engine::journal::Journal;
use chysto_engine::model::TweakState;
use chysto_engine::windows::WindowsBackend;

fn main() -> Result<(), chysto_engine::Error> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().unwrap_or_else(|| "../catalog".to_string()));
    let preset = args.next().unwrap_or_else(|| "minimal".to_string());

    let catalog = Catalog::load_dir(&dir)?;
    let backend = WindowsBackend::default();
    println!("Windows build {}, {} tweaks in the catalog\n", backend.windows_build(), catalog.tweaks.len());

    for tweak in &catalog.tweaks {
        let state = match detect(tweak, &backend)? {
            TweakState::On => "on     ",
            TweakState::Off => "off    ",
            TweakState::Partial => "partial",
        };
        println!("{state}  {:<28} {}", tweak.id, tweak.title.en);
    }

    let Some(preset) = catalog.presets.iter().find(|p| p.id == preset) else {
        println!("\nNo preset named {preset}.");
        return Ok(());
    };
    let wanted: Vec<(&str, bool)> = preset.tweaks.iter().map(|id| (id.as_str(), true)).collect();
    let plan = plan(&catalog, &backend, &Journal::default(), &wanted)?;
    let summary = plan.summary(&catalog);
    println!("\nPreset \"{}\" would make {} changes in {} tweaks:", preset.id, summary.changes, plan.steps.len());
    for step in &plan.steps {
        for change in &step.changes {
            println!("  {:<28} {}: {:?} -> {:?}", step.tweak, change.target, change.before, change.after);
        }
    }
    if !plan.skipped.is_empty() {
        println!("Not available on this PC or Windows build: {}", plan.skipped.join(", "));
    }
    Ok(())
}
