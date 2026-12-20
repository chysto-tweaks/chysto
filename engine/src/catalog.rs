//! Loading the declarative catalog and checking it for mistakes.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::model::{Action, AppEntry, Category, Guide, Preset, Reversibility, Risk, Tweak};
use crate::Error;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TweakFile {
    #[serde(default, rename = "tweak")]
    tweaks: Vec<Tweak>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AppFile {
    #[serde(default, rename = "app")]
    apps: Vec<AppEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GuideFile {
    #[serde(default, rename = "guide")]
    guides: Vec<Guide>,
}

/// The only kinds of address a guide may open: pages of Windows itself.
const LINK_SCHEMES: &[&str] = &["ms-settings:", "windowsdefender:"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    pub tweaks: Vec<Tweak>,
    pub presets: Vec<Preset>,
    /// Programs that can be installed, in display order.
    pub apps: Vec<AppEntry>,
    /// Walkthroughs shown in the expert section.
    pub guides: Vec<Guide>,
}

impl Catalog {
    /// Parses tweak files (each a list of `[[tweak]]`) and preset files (one preset each).
    pub fn from_toml(tweak_files: &[&str], preset_files: &[&str]) -> Result<Self, Error> {
        let mut catalog = Catalog::default();
        for source in tweak_files {
            catalog.tweaks.extend(toml::from_str::<TweakFile>(source)?.tweaks);
        }
        for source in preset_files {
            catalog.presets.push(toml::from_str::<Preset>(source)?);
        }
        Ok(catalog)
    }

    /// Adds the programs of an apps file (a list of `[[app]]`).
    pub fn with_apps(mut self, source: &str) -> Result<Self, Error> {
        self.apps.extend(toml::from_str::<AppFile>(source)?.apps);
        Ok(self)
    }

    /// Adds the walkthroughs of a guides file (a list of `[[guide]]`).
    pub fn with_guides(mut self, source: &str) -> Result<Self, Error> {
        self.guides.extend(toml::from_str::<GuideFile>(source)?.guides);
        Ok(self)
    }

    /// Whether some guide step links to exactly this address. Nothing else may be opened.
    pub fn has_link(&self, uri: &str) -> bool {
        self.guides.iter().flat_map(|guide| &guide.steps).filter_map(|step| step.link.as_ref()).any(|link| link.uri == uri)
    }

    /// Reads `<dir>/tweaks/*.toml` and `<dir>/presets/*.toml` in file-name order,
    /// then `<dir>/apps.toml` and `<dir>/guides.toml`.
    pub fn load_dir(dir: &Path) -> Result<Self, Error> {
        let read_all = |sub: &str| -> Result<Vec<String>, Error> {
            let mut paths: Vec<PathBuf> = fs::read_dir(dir.join(sub))?
                .filter_map(|entry| entry.ok().map(|e| e.path()))
                .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
                .collect();
            paths.sort();
            paths.iter().map(|path| Ok(fs::read_to_string(path)?)).collect()
        };
        let tweaks = read_all("tweaks")?;
        let presets = read_all("presets")?;
        let tweaks: Vec<&str> = tweaks.iter().map(String::as_str).collect();
        let presets: Vec<&str> = presets.iter().map(String::as_str).collect();
        Self::from_toml(&tweaks, &presets)?
            .with_apps(&fs::read_to_string(dir.join("apps.toml"))?)?
            .with_guides(&fs::read_to_string(dir.join("guides.toml"))?)
    }

    pub fn get(&self, id: &str) -> Option<&Tweak> {
        self.tweaks.iter().find(|tweak| tweak.id == id)
    }

    /// Finds a program by its winget id. Winget ids ignore letter case.
    pub fn app(&self, id: &str) -> Option<&AppEntry> {
        self.apps.iter().find(|app| app.id.eq_ignore_ascii_case(id))
    }

    /// Returns every problem found. An empty list means the catalog is sound.
    pub fn lint(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut ids = HashSet::new();
        let mut owners = HashMap::new();

        for tweak in &self.tweaks {
            let id = &tweak.id;
            if id.is_empty() || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
                problems.push(format!("{id}: id must be lowercase letters, digits and dashes"));
            }
            if !ids.insert(id.as_str()) {
                problems.push(format!("{id}: duplicate id"));
            }
            for (field, text) in [
                ("title.uk", &tweak.title.uk),
                ("title.en", &tweak.title.en),
                ("description.uk", &tweak.description.uk),
                ("description.en", &tweak.description.en),
            ] {
                if text.trim().is_empty() {
                    problems.push(format!("{id}: {field} is empty"));
                }
            }
            if tweak.group.trim().is_empty() {
                problems.push(format!("{id}: group is empty"));
            }
            if tweak.actions.is_empty() {
                problems.push(format!("{id}: has no actions"));
            }
            if tweak.reversibility == Reversibility::Irreversible && tweak.risk != Risk::Danger {
                problems.push(format!("{id}: irreversible tweaks must have risk = \"danger\""));
            }
            let removes_package = tweak.actions.iter().any(|a| matches!(a, Action::Appx { .. } | Action::Program { .. }));
            if removes_package && tweak.reversibility == Reversibility::Reversible {
                problems.push(format!("{id}: removes a package, so it cannot be \"reversible\""));
            }
            if let (Some(min), Some(max)) = (tweak.min_build, tweak.max_build) {
                if min > max {
                    problems.push(format!("{id}: min_build is above max_build"));
                }
            }
            for (index, action) in tweak.actions.iter().enumerate() {
                let target = action.target();
                match action {
                    Action::RegistryKey { hive, key } => {
                        let inside = format!("{}\\", key.to_lowercase());
                        let written_earlier = tweak.actions[..index].iter().any(|earlier| match earlier {
                            Action::Registry { hive: h, key: k, .. } | Action::RegistryKey { hive: h, key: k } => {
                                h == hive && format!("{}\\", k.to_lowercase()).starts_with(&inside)
                            }
                            _ => false,
                        });
                        if written_earlier {
                            problems.push(format!("{id}: {target} must be listed before what is written inside it"));
                        }
                    }
                    Action::Task { path } => {
                        if !path.starts_with('\\') || path.ends_with('\\') || path.contains(['"', '/']) {
                            problems.push(format!("{id}: {path} is not a full task path"));
                        }
                    }
                    Action::Program { id: winget, key } => {
                        let plain = |text: &str| {
                            !text.is_empty()
                                && text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_' | ' '))
                        };
                        if !winget.contains('.') || !plain(winget) || !plain(key) {
                            problems.push(format!("{id}: {winget} / {key} is not a winget id and an uninstall entry"));
                        }
                    }
                    Action::PowerPlan { on, off } => {
                        for plan in [on, off] {
                            let guid = plan.len() == 36
                                && plan.chars().all(|c| c == '-' || c.is_ascii_digit() || matches!(c, 'a'..='f'));
                            if !guid {
                                problems.push(format!("{id}: {plan} is not a power plan id in lowercase"));
                            }
                        }
                    }
                    _ => {}
                }
                if action.on_value() == action.off_value() {
                    problems.push(format!("{id}: on and off are the same for {target}"));
                }
                if let Some(other) = owners.insert(target.clone(), id.as_str()) {
                    problems.push(format!("{id}: {target} is already written by {other}"));
                }
            }
        }

        let mut preset_ids = HashSet::new();
        for preset in &self.presets {
            let pid = &preset.id;
            if !preset_ids.insert(pid.as_str()) {
                problems.push(format!("preset {pid}: duplicate id"));
            }
            for id in &preset.tweaks {
                let Some(tweak) = self.get(id) else {
                    problems.push(format!("preset {pid}: unknown tweak {id}"));
                    continue;
                };
                if tweak.risk == Risk::Danger {
                    problems.push(format!("preset {pid}: {id} is a danger tweak and cannot be in a preset"));
                } else if tweak.category == Category::Expert {
                    problems.push(format!("preset {pid}: {id} is an expert tweak and cannot be in a preset"));
                }
                if preset.reversible_only && tweak.reversibility != Reversibility::Reversible {
                    problems.push(format!("preset {pid}: {id} is not exactly reversible"));
                }
            }
        }

        for guide in &self.guides {
            let id = &guide.id;
            if id.is_empty() || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
                problems.push(format!("guide {id}: id must be lowercase letters, digits and dashes"));
            }
            if !ids.insert(id.as_str()) {
                problems.push(format!("guide {id}: duplicate id"));
            }
            if guide.steps.is_empty() {
                problems.push(format!("guide {id}: has no steps"));
            }
            let mut texts = vec![&guide.title, &guide.summary];
            texts.extend(guide.steps.iter().map(|step| &step.text));
            texts.extend(guide.steps.iter().filter_map(|step| step.link.as_ref()).map(|link| &link.label));
            if guide.group.trim().is_empty() || texts.iter().any(|text| text.uk.trim().is_empty() || text.en.trim().is_empty()) {
                problems.push(format!("guide {id}: a text is empty"));
            }
            for link in guide.steps.iter().filter_map(|step| step.link.as_ref()) {
                let uri = &link.uri;
                let plain = uri.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '/' | '-'));
                if !plain || !LINK_SCHEMES.iter().any(|scheme| uri.starts_with(scheme)) {
                    problems.push(format!("guide {id}: {uri} is not a page of Windows"));
                }
            }
        }

        let mut app_ids = HashSet::new();
        for app in &self.apps {
            let id = &app.id;
            let well_formed = id.contains('.')
                && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_'));
            if !well_formed {
                problems.push(format!("app {id}: not a winget package id"));
            }
            if !app_ids.insert(id.to_ascii_lowercase()) {
                problems.push(format!("app {id}: duplicate id"));
            }
            for (field, text) in [("name", &app.name), ("note.uk", &app.note.uk), ("note.en", &app.note.en)] {
                if text.trim().is_empty() {
                    problems.push(format!("app {id}: {field} is empty"));
                }
            }
        }
        problems
    }
}
