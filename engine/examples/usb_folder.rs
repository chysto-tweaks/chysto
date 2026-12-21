//! Writes what "Clean install drive" puts on a USB stick into a folder, for
//! the install test in a virtual machine. Writes files only, never Windows.
//!
//!     usb_folder <folder> <exe> <user> <preset> [--apps]
//!
//! The password is read from the CHYSTO_USB_PASSWORD environment variable, so
//! it never shows in a command line.

use std::path::PathBuf;

use chysto_engine::catalog::Catalog;
use chysto_engine::profile::Profile;
use chysto_engine::unattend::{self, Options, Region};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, exe, user, preset, rest @ ..] = args.as_slice() else {
        return Err("usage: usb_folder <folder> <exe> <user> <preset> [--apps]".into());
    };
    let catalog = Catalog::embedded()?;
    let set = catalog.presets.iter().find(|set| &set.id == preset).ok_or("no such preset")?;
    let profile = Profile::new(&catalog, &format!("{preset} (test)"), &set.tweaks, &[])?.to_json()?;
    let options = Options {
        region: Region::Ukraine,
        user: user.clone(),
        password: std::env::var("CHYSTO_USB_PASSWORD").unwrap_or_default(),
        apps: rest.iter().any(|arg| arg == "--apps"),
    };
    match unattend::write(&PathBuf::from(folder), &options, &profile, &PathBuf::from(exe), true)? {
        Ok(()) => println!("written to {folder}"),
        Err(refusal) => return Err(format!("refused: {refusal:?}").into()),
    }
    Ok(())
}
