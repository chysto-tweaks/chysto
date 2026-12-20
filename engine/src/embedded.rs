//! The catalog compiled into the program, so the portable exe needs no files
//! next to it. A test checks this list against the catalog folder.

use crate::catalog::Catalog;
use crate::Error;

/// In the order the interface shows them.
const TWEAKS: &[&str] = &[
    include_str!("../../catalog/tweaks/junk.toml"),
    include_str!("../../catalog/tweaks/privacy.toml"),
    include_str!("../../catalog/tweaks/ui.toml"),
    include_str!("../../catalog/tweaks/perf.toml"),
    include_str!("../../catalog/tweaks/expert.toml"),
];

const PRESETS: &[&str] = &[
    include_str!("../../catalog/presets/minimal.toml"),
    include_str!("../../catalog/presets/work.toml"),
    include_str!("../../catalog/presets/gamer.toml"),
    include_str!("../../catalog/presets/lowend.toml"),
];

const APPS: &str = include_str!("../../catalog/apps.toml");
const GUIDES: &str = include_str!("../../catalog/guides.toml");

impl Catalog {
    pub fn embedded() -> Result<Self, Error> {
        Self::from_toml(TWEAKS, PRESETS)?.with_apps(APPS)?.with_guides(GUIDES)
    }
}
