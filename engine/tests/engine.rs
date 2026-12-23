//! The engine on a fake system: every tweak of the real catalog goes on and
//! comes back off, and the failure paths leave nothing half-done.

use std::path::Path;

use chysto_engine::app::App;
use chysto_engine::apps::{install_all, parse_export, FakePackages, Progress};
use chysto_engine::backend::{FakeBackend, Mode, Overlay, SystemBackend};
use chysto_engine::catalog::Catalog;
use chysto_engine::engine::{apply, detect, plan, revert_all, revert_session};
use chysto_engine::hardware::{is_discrete, is_virtual, recommend, short_cpu, short_gpu, Gpu, Hardware, Reason};
use chysto_engine::journal::Journal;
use chysto_engine::model::{Edition, Hive, Protection, RegValue, RestorePoint, StartType, Target, TweakState, Unavailable, Usage, Value};
use chysto_engine::profile::Profile;
use chysto_engine::Error;

fn real_catalog() -> Catalog {
    Catalog::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../catalog")).expect("catalog loads")
}

fn reg(name: &str) -> Target {
    Target::Registry { hive: Hive::Hkcu, key: "Software\\Test".to_string(), name: name.to_string() }
}

fn dword(value: u32) -> Value {
    Value::Reg(Some(RegValue::Dword(value)))
}

/// Two registry tweaks and one service tweak, small enough to reason about.
fn small_catalog() -> Catalog {
    let tweaks = r#"
        [[tweak]]
        id = "pair"
        category = "ui"
        group = "test"
        risk = "safe"
        reversibility = "reversible"
        title = { uk = "Пара", en = "Pair" }
        description = { uk = "Два значення.", en = "Two values." }
        [[tweak.action]]
        type = "registry"
        hive = "HKCU"
        key = 'Software\Test'
        name = "First"
        on = { dword = 0 }
        off = { dword = 1 }
        [[tweak.action]]
        type = "registry"
        hive = "HKCU"
        key = 'Software\Test'
        name = "Second"
        on = { dword = 0 }

        [[tweak]]
        id = "service"
        category = "perf"
        group = "test"
        risk = "advanced"
        reversibility = "reversible"
        reboot = true
        title = { uk = "Служба", en = "Service" }
        description = { uk = "Вимикає службу.", en = "Disables a service." }
        [[tweak.action]]
        type = "service"
        name = "Svc"
        on = "disabled"
        off = "automatic"

        [[tweak]]
        id = "new-only"
        category = "privacy"
        group = "test"
        risk = "safe"
        reversibility = "reversible"
        min_build = 99999
        title = { uk = "Нове", en = "New" }
        description = { uk = "Лише для нових збірок.", en = "New builds only." }
        [[tweak.action]]
        type = "registry"
        hive = "HKCU"
        key = 'Software\Test'
        name = "Third"
        on = { dword = 1 }
    "#;
    Catalog::from_toml(&[tweaks], &[]).expect("small catalog parses")
}

#[test]
fn real_catalog_has_no_lint_problems() {
    let catalog = real_catalog();
    assert!(catalog.tweaks.len() >= 80, "expected the full catalog, got {}", catalog.tweaks.len());
    assert_eq!(catalog.presets.len(), 4);
    assert_eq!(catalog.lint(), Vec::<String>::new());
}

#[test]
fn every_real_tweak_goes_on_and_rolls_back_exactly() {
    let catalog = real_catalog();
    for tweak in &catalog.tweaks {
        let pristine = FakeBackend::with_defaults(&catalog);
        let mut backend = pristine.clone();
        let mut journal = Journal::default();
        assert_eq!(detect(tweak, &backend).unwrap(), TweakState::Off, "{} starts off", tweak.id);

        let plan = plan(&catalog, &backend, &journal, &[(tweak.id.as_str(), true)]).unwrap();
        let outcome = apply(&plan, &mut backend, &mut journal).unwrap();
        assert_eq!(outcome.failure, None, "{} applies", tweak.id);
        assert_eq!(detect(tweak, &backend).unwrap(), TweakState::On, "{} is on after apply", tweak.id);

        let reverted = revert_session(outcome.session.unwrap(), &mut backend, &mut journal).unwrap();
        assert!(reverted.skipped.is_empty());
        assert_eq!(backend.state, pristine.state, "{} rolls back to the starting state", tweak.id);
    }
}

#[test]
fn every_real_preset_applies_and_rolls_back_exactly() {
    let catalog = real_catalog();
    for preset in &catalog.presets {
        let pristine = FakeBackend::with_defaults(&catalog);
        let mut backend = pristine.clone();
        let mut journal = Journal::default();
        let wanted: Vec<(&str, bool)> = preset.tweaks.iter().map(|id| (id.as_str(), true)).collect();

        let plan = plan(&catalog, &backend, &journal, &wanted).unwrap();
        assert_eq!(plan.steps.len(), preset.tweaks.len(), "preset {}", preset.id);
        let summary = plan.summary(&catalog);
        assert_eq!(summary.irreversible, 0, "preset {}", preset.id);
        if preset.reversible_only {
            assert_eq!(summary.reinstallable, 0, "preset {}", preset.id);
        }
        assert_eq!(apply(&plan, &mut backend, &mut journal).unwrap().failure, None);
        for id in &preset.tweaks {
            assert_eq!(detect(catalog.get(id).unwrap(), &backend).unwrap(), TweakState::On, "{id}");
        }

        revert_all(&mut backend, &mut journal).unwrap();
        assert_eq!(backend.state, pristine.state, "preset {} rolls back", preset.id);
    }
}

#[test]
fn planning_changes_nothing() {
    let catalog = small_catalog();
    let backend = FakeBackend::with_defaults(&catalog);
    let before = backend.clone();
    let plan = plan(&catalog, &backend, &Journal::default(), &[("pair", true), ("service", true)]).unwrap();
    assert_eq!(plan.steps.len(), 2);
    assert_eq!(plan.summary(&catalog).changes, 3);
    assert!(plan.summary(&catalog).reboot);
    assert_eq!(backend.state, before.state);
}

#[test]
fn targets_already_on_are_left_out_of_the_plan() {
    let catalog = small_catalog();
    let mut backend = FakeBackend::with_defaults(&catalog);
    backend.set(reg("First"), dword(0));
    assert_eq!(detect(catalog.get("pair").unwrap(), &backend).unwrap(), TweakState::Partial);

    let plan = plan(&catalog, &backend, &Journal::default(), &[("pair", true)]).unwrap();
    assert_eq!(plan.steps[0].changes.len(), 1);
    assert_eq!(plan.steps[0].changes[0].target, reg("Second"));

    let mut journal = Journal::default();
    apply(&plan, &mut backend, &mut journal).unwrap();
    let again = chysto_engine::engine::plan(&catalog, &backend, &journal, &[("pair", true)]).unwrap();
    assert!(again.steps.is_empty(), "a tweak that is on needs no writes");
}

#[test]
fn turning_off_puts_back_what_was_there_before() {
    let catalog = small_catalog();
    let mut backend = FakeBackend::with_defaults(&catalog);
    backend.set(reg("First"), dword(7));
    let mut journal = Journal::default();

    let on = plan(&catalog, &backend, &journal, &[("pair", true)]).unwrap();
    apply(&on, &mut backend, &mut journal).unwrap();
    let off = plan(&catalog, &backend, &journal, &[("pair", false)]).unwrap();
    apply(&off, &mut backend, &mut journal).unwrap();

    assert_eq!(backend.read(&reg("First")).unwrap(), dword(7), "the user's own value comes back, not the default");
    assert_eq!(backend.read(&reg("Second")).unwrap(), Value::Reg(None));
    assert_eq!(journal.sessions.len(), 2);
}

#[test]
fn turning_off_without_a_journal_uses_the_windows_default() {
    let catalog = small_catalog();
    let mut backend = FakeBackend::with_defaults(&catalog);
    backend.set(reg("First"), dword(0));
    backend.set(reg("Second"), dword(0));
    let mut journal = Journal::default();

    let off = plan(&catalog, &backend, &journal, &[("pair", false)]).unwrap();
    apply(&off, &mut backend, &mut journal).unwrap();
    assert_eq!(backend.read(&reg("First")).unwrap(), dword(1));
    assert_eq!(backend.read(&reg("Second")).unwrap(), Value::Reg(None));
}

#[test]
fn rollback_leaves_alone_what_something_else_changed() {
    let catalog = small_catalog();
    let mut backend = FakeBackend::with_defaults(&catalog);
    let mut journal = Journal::default();
    let plan = plan(&catalog, &backend, &journal, &[("pair", true)]).unwrap();
    let session = apply(&plan, &mut backend, &mut journal).unwrap().session.unwrap();

    backend.set(reg("Second"), dword(5));
    let reverted = revert_session(session, &mut backend, &mut journal).unwrap();
    assert_eq!(reverted.restored, 1);
    assert_eq!(reverted.skipped, vec![reg("Second")]);
    assert_eq!(backend.read(&reg("Second")).unwrap(), dword(5));
    assert_eq!(backend.read(&reg("First")).unwrap(), dword(1));

    let again = revert_session(session, &mut backend, &mut journal).unwrap();
    assert_eq!(again.restored, 0, "a session rolls back only once");
}

#[test]
fn rollback_carries_on_past_what_it_cannot_put_back() {
    let catalog = small_catalog();
    let mut backend = FakeBackend::with_defaults(&catalog);
    let mut journal = Journal::default();
    let plan = plan(&catalog, &backend, &journal, &[("pair", true)]).unwrap();
    let session = apply(&plan, &mut backend, &mut journal).unwrap().session.unwrap();

    backend.fail_on.insert(reg("Second"));
    let reverted = revert_session(session, &mut backend, &mut journal).unwrap();
    assert_eq!(reverted.restored, 1, "the other write still goes back");
    assert_eq!(reverted.failed.len(), 1);
    assert_eq!(reverted.failed[0].target, reg("Second"));
    assert!(!journal.sessions[0].reverted, "the session stays open for another try");

    backend.fail_on.clear();
    let again = revert_session(session, &mut backend, &mut journal).unwrap();
    assert_eq!((again.restored, again.failed.len()), (1, 0));
    assert!(journal.sessions[0].reverted);
}

#[test]
fn a_failed_write_undoes_that_tweak_and_stops() {
    let catalog = small_catalog();
    let mut backend = FakeBackend::with_defaults(&catalog);
    backend.fail_on.insert(reg("Second"));
    let mut journal = Journal::default();

    let plan = plan(&catalog, &backend, &journal, &[("service", true), ("pair", true), ("new-only", true)]).unwrap();
    let outcome = apply(&plan, &mut backend, &mut journal).unwrap();

    let failure = outcome.failure.expect("the second tweak fails");
    assert_eq!(failure.tweak, "pair");
    assert_eq!(failure.target, reg("Second"));
    assert_eq!(outcome.applied, vec!["service".to_string()]);
    assert_eq!(backend.read(&reg("First")).unwrap(), dword(1), "the half-applied tweak is undone");
    assert_eq!(detect(catalog.get("service").unwrap(), &backend).unwrap(), TweakState::On);

    let session = &journal.sessions[0];
    assert_eq!(session.entries.len(), 1, "only the tweak that was applied is in the journal");
    assert_eq!(session.entries[0].tweak, "service");
}

#[test]
fn a_run_where_nothing_was_applied_leaves_no_session() {
    let catalog = small_catalog();
    let mut backend = FakeBackend::with_defaults(&catalog);
    backend.fail_on.insert(reg("First"));
    let mut journal = Journal::default();
    let plan = plan(&catalog, &backend, &journal, &[("pair", true)]).unwrap();
    let outcome = apply(&plan, &mut backend, &mut journal).unwrap();
    assert!(outcome.failure.is_some());
    assert_eq!(outcome.session, None);
    assert!(journal.sessions.is_empty());
}

#[test]
fn a_stale_plan_is_refused() {
    let catalog = small_catalog();
    let mut backend = FakeBackend::with_defaults(&catalog);
    let mut journal = Journal::default();
    let plan = plan(&catalog, &backend, &journal, &[("pair", true)]).unwrap();
    backend.set(reg("First"), dword(9));

    let outcome = apply(&plan, &mut backend, &mut journal).unwrap();
    assert!(outcome.failure.unwrap().message.contains("changed after the plan"));
    assert_eq!(backend.read(&reg("First")).unwrap(), dword(9), "the newer value is not overwritten");
}

#[test]
fn tweaks_for_another_windows_build_are_skipped() {
    let catalog = small_catalog();
    let backend = FakeBackend::with_defaults(&catalog);
    let plan = plan(&catalog, &backend, &Journal::default(), &[("new-only", true)]).unwrap();
    assert!(plan.steps.is_empty());
    assert_eq!(plan.skipped, vec!["new-only".to_string()]);
}

#[test]
fn a_missing_service_needs_no_writes() {
    let catalog = small_catalog();
    let mut backend = FakeBackend::with_defaults(&catalog);
    backend.state.remove(&Target::Service { name: "Svc".to_string() });
    let journal = Journal::default();

    assert_eq!(detect(catalog.get("service").unwrap(), &backend).unwrap(), TweakState::On);
    assert!(plan(&catalog, &backend, &journal, &[("service", true)]).unwrap().steps.is_empty());
    assert!(plan(&catalog, &backend, &journal, &[("service", false)]).unwrap().steps.is_empty());
}

#[test]
fn unknown_ids_are_errors() {
    let catalog = small_catalog();
    let mut backend = FakeBackend::with_defaults(&catalog);
    let mut journal = Journal::default();
    assert!(matches!(plan(&catalog, &backend, &journal, &[("nope", true)]), Err(Error::UnknownTweak(_))));
    assert!(matches!(revert_session(42, &mut backend, &mut journal), Err(Error::UnknownSession(42))));
}

#[test]
fn the_journal_survives_a_restart() {
    let dir = std::env::temp_dir().join(format!("chysto-journal-test-{}", std::process::id()));
    let path = dir.join("journal.json");
    let _ = std::fs::remove_dir_all(&dir);

    let catalog = small_catalog();
    let pristine = FakeBackend::with_defaults(&catalog);
    let mut backend = pristine.clone();
    let mut journal = Journal::open(&path).unwrap();
    let plan = plan(&catalog, &backend, &journal, &[("pair", true), ("service", true)]).unwrap();
    let session = apply(&plan, &mut backend, &mut journal).unwrap().session.unwrap();
    drop(journal);

    let mut reopened = Journal::open(&path).unwrap();
    assert_eq!(reopened.sessions.len(), 1);
    assert_eq!(reopened.sessions[0].entries.len(), 2);
    revert_session(session, &mut backend, &mut reopened).unwrap();
    assert_eq!(backend.state, pristine.state);
    assert!(Journal::open(&path).unwrap().sessions[0].reverted, "the rollback is saved too");

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn service_values_use_the_documented_spelling() {
    let catalog = small_catalog();
    let backend = FakeBackend::with_defaults(&catalog);
    let target = Target::Service { name: "Svc".to_string() };
    assert_eq!(backend.read(&target).unwrap(), Value::Service(Some(StartType::Automatic)));
}

#[test]
fn lint_catches_catalog_mistakes() {
    let tweaks = r#"
        [[tweak]]
        id = "Bad Id"
        category = "junk"
        group = "test"
        risk = "safe"
        reversibility = "irreversible"
        title = { uk = "", en = "Bad" }
        description = { uk = "Опис.", en = "Text." }
        [[tweak.action]]
        type = "registry"
        hive = "HKCU"
        key = 'Software\Test'
        name = "Shared"
        on = { dword = 1 }
        off = { dword = 1 }

        [[tweak]]
        id = "package"
        category = "junk"
        group = "test"
        risk = "safe"
        reversibility = "reversible"
        title = { uk = "Пакет", en = "Package" }
        description = { uk = "Опис.", en = "Text." }
        [[tweak.action]]
        type = "appx"
        package = "Some.App"
        [[tweak.action]]
        type = "registry"
        hive = "HKCU"
        key = 'Software\Test'
        name = "Shared"
        on = { dword = 0 }

        [[tweak]]
        id = "store-app"
        category = "junk"
        group = "test"
        risk = "safe"
        reversibility = "reinstallable"
        title = { uk = "Застосунок", en = "App" }
        description = { uk = "Опис.", en = "Text." }
        [[tweak.action]]
        type = "appx"
        package = "Other.App"

        [[tweak]]
        id = "risky"
        category = "expert"
        group = "test"
        risk = "danger"
        reversibility = "reversible"
        min_build = 30000
        max_build = 20000
        title = { uk = "Ризик", en = "Risky" }
        description = { uk = "Опис.", en = "Text." }
    "#;
    let preset = r#"
        id = "broken"
        title = { uk = "Зламаний", en = "Broken" }
        description = { uk = "Опис.", en = "Text." }
        reversible_only = true
        tweaks = ["risky", "store-app", "missing"]
    "#;
    let problems = Catalog::from_toml(&[tweaks], &[preset]).unwrap().lint().join("\n");
    for expected in [
        "Bad Id: id must be lowercase",
        "Bad Id: title.uk is empty",
        "Bad Id: irreversible tweaks must have risk",
        "Bad Id: on and off are the same",
        "package: removes a package",
        "is already written by Bad Id",
        "risky: has no actions",
        "risky: min_build is above max_build",
        "preset broken: risky is a danger tweak",
        "preset broken: store-app is not exactly reversible",
        "preset broken: unknown tweak missing",
    ] {
        assert!(problems.contains(expected), "lint should report \"{expected}\"; it reported:\n{problems}");
    }
}

#[test]
fn unknown_fields_in_the_catalog_are_rejected() {
    let typo = r#"
        [[tweak]]
        id = "typo"
        category = "ui"
        group = "test"
        risk = "safe"
        reversibility = "reversible"
        rebot = true
        title = { uk = "Одруківка", en = "Typo" }
        description = { uk = "Опис.", en = "Text." }
    "#;
    assert!(matches!(Catalog::from_toml(&[typo], &[]), Err(Error::Toml(_))));
}

#[test]
fn the_embedded_catalog_matches_the_catalog_folder() {
    let embedded = Catalog::embedded().expect("embedded catalog parses");
    let folder = real_catalog();
    assert_eq!(embedded.tweaks.len(), folder.tweaks.len(), "a tweak file is missing from embedded.rs");
    assert_eq!(embedded.presets.len(), folder.presets.len(), "a preset file is missing from embedded.rs");
    for tweak in &folder.tweaks {
        assert_eq!(embedded.get(&tweak.id), Some(tweak));
    }
    for preset in &folder.presets {
        assert!(embedded.presets.contains(preset), "preset {}", preset.id);
    }
}

#[test]
fn the_browser_preview_snapshot_is_current() {
    let catalog = Catalog::embedded().unwrap();
    let backend = FakeBackend::with_defaults(&catalog);
    let app = App { catalog, backend, journal: Journal::default(), trial: true, hardware: Some(Hardware::example()) };
    let fresh = serde_json::to_value(app.snapshot()).unwrap();

    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/dev/snapshot.json");
    let saved = std::fs::read_to_string(&path).expect("src/dev/snapshot.json exists");
    let saved: serde_json::Value = serde_json::from_str(saved.trim_start_matches('\u{feff}')).expect("snapshot is JSON");
    assert_eq!(saved, fresh, "run: cargo run --example dev_snapshot > ../src/dev/snapshot.json");
}

#[test]
fn trial_mode_never_writes_to_the_system_underneath() {
    let catalog = small_catalog();
    let base = FakeBackend::with_defaults(&catalog);
    let untouched = base.clone();
    let mut app = App { catalog, backend: Overlay::new(base), journal: Journal::default(), trial: true, hardware: None };

    let wanted = vec![("pair".to_string(), true), ("service".to_string(), true)];
    let preview = app.preview(&wanted).unwrap();
    assert_eq!(preview.summary.changes, 3);
    assert_eq!(preview.summary.reversible, 2);

    let applied = app.apply(&wanted).unwrap();
    assert_eq!(applied.outcome.applied, vec!["pair".to_string(), "service".to_string()]);
    let state = |snapshot: &chysto_engine::app::Snapshot, id: &str| {
        snapshot.tweaks.iter().find(|view| view.tweak.id == id).unwrap().state
    };
    assert_eq!(state(&applied.snapshot, "pair"), TweakState::On);
    assert_eq!(applied.snapshot.journal.len(), 1);
    assert_eq!(app.backend.base, untouched, "the real system is untouched in trial mode");

    let rolled_back = app.revert(applied.outcome.session.unwrap()).unwrap();
    assert_eq!(rolled_back.reverted.restored, 3);
    assert_eq!(state(&rolled_back.snapshot, "pair"), TweakState::Off);
    assert!(rolled_back.snapshot.journal[0].reverted);
    assert_eq!(app.backend.base, untouched);
}

#[test]
fn the_snapshot_marks_tweaks_this_build_does_not_support() {
    let catalog = small_catalog();
    let backend = FakeBackend::with_defaults(&catalog);
    let app = App { catalog, backend, journal: Journal::default(), trial: true, hardware: None };
    let snapshot = app.snapshot();
    let view = |id: &str| snapshot.tweaks.iter().find(|view| view.tweak.id == id).unwrap();
    assert!(view("pair").supported);
    assert!(!view("new-only").supported);

    let json = serde_json::to_value(&snapshot).unwrap();
    assert_eq!(json["tweaks"][0]["id"], "pair", "tweak fields sit next to the state");
    assert_eq!(json["tweaks"][0]["state"], "off");
    assert_eq!(json["tweaks"][0]["action"][0]["type"], "registry");
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|id| id.to_string()).collect()
}

#[test]
fn the_real_app_catalog_is_sound() {
    let catalog = real_catalog();
    assert!(catalog.apps.len() >= 80, "only {} programs", catalog.apps.len());
    assert!(catalog.app("mozilla.firefox").is_some(), "winget ids ignore letter case");
}

#[test]
fn lint_catches_app_mistakes() {
    let catalog = Catalog::default()
        .with_apps(
            r#"
            [[app]]
            id = "Mozilla.Firefox"
            name = "Firefox"
            category = "browsers"
            note = { uk = "Браузер", en = "Browser" }
            [[app]]
            id = "mozilla.firefox"
            name = ""
            category = "browsers"
            note = { uk = "Браузер", en = "Browser" }
            [[app]]
            id = "no dots; rm -rf"
            name = "Bad"
            category = "tools"
            note = { uk = "Щось", en = "" }
            "#,
        )
        .unwrap();
    let problems = catalog.lint();
    for expected in ["mozilla.firefox: duplicate id", "mozilla.firefox: name is empty", "not a winget package id", "note.en is empty"] {
        assert!(problems.iter().any(|p| p.contains(expected)), "missing {expected:?} in {problems:?}");
    }
    assert_eq!(problems.len(), 4, "{problems:?}");
    assert!(Catalog::default().with_apps("[[app]]\nid = \"A.B\"\nname = \"A\"\ncategory = \"toys\"\nnote = { uk = \"а\", en = \"a\" }").is_err());
}

#[test]
fn installing_skips_what_is_there_and_carries_on_after_a_failure() {
    let catalog = real_catalog();
    let mut packages = FakePackages::default();
    packages.present.insert("7zip.7zip".to_string());
    packages.broken.insert("Valve.Steam".to_string());
    let mut seen = Vec::new();

    let wanted = ids(&["7zip.7zip", "valve.steam", "Mozilla.Firefox", "Mozilla.Firefox"]);
    let report = install_all(&catalog, &mut packages, &wanted, |p| seen.push(p.clone())).unwrap();

    assert_eq!(report.already_installed, ids(&["7zip.7zip"]));
    assert_eq!(report.installed, ids(&["Mozilla.Firefox"]));
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].id, "Valve.Steam");
    // The catalog's spelling is what reaches the package manager, once per program.
    assert_eq!(packages.calls, ids(&["Valve.Steam", "Mozilla.Firefox"]));
    assert_eq!(seen.len(), 5);
    assert_eq!(seen[0], Progress::AlreadyInstalled { id: "7zip.7zip".to_string() });
    assert_eq!(seen[1], Progress::Started { id: "Valve.Steam".to_string() });
    assert!(matches!(&seen[2], Progress::Failed { id, .. } if id == "Valve.Steam"));
    assert_eq!(seen[4], Progress::Installed { id: "Mozilla.Firefox".to_string() });
    let json = serde_json::to_value(&seen[1]).unwrap();
    assert_eq!(json, serde_json::json!({ "status": "started", "id": "Valve.Steam" }));
}

#[test]
fn a_program_outside_the_catalog_is_never_installed() {
    let catalog = real_catalog();
    let mut packages = FakePackages::default();
    let wanted = ids(&["Mozilla.Firefox", "Evil.Package"]);
    let result = install_all(&catalog, &mut packages, &wanted, |_| {});
    assert!(matches!(result, Err(Error::UnknownApp(id)) if id == "Evil.Package"));
    assert!(packages.calls.is_empty(), "nothing may start when one id is unknown");
}

#[test]
fn installing_still_works_when_the_installed_list_cannot_be_read() {
    let catalog = real_catalog();
    let mut packages = FakePackages { blind: true, ..FakePackages::default() };
    let report = install_all(&catalog, &mut packages, &ids(&["Git.Git"]), |_| {}).unwrap();
    assert_eq!(report.installed, ids(&["Git.Git"]));
}

#[test]
fn the_winget_export_file_is_understood() {
    let export = "\u{feff}{\n \"$schema\": \"https://aka.ms/winget-packages.schema.2.0.json\",\n \"CreationDate\": \"2026-12-19T22:29:19.802-00:00\",\n \"Sources\": [ { \"Packages\": [ { \"PackageIdentifier\": \"7zip.7zip\" }, { \"PackageIdentifier\": \"Git.Git\", \"Version\": \"2.52.0\" } ],\n \"SourceDetails\": { \"Name\": \"winget\" } } ],\n \"WinGetVersion\": \"1.30.320\" }";
    let installed = parse_export(export).unwrap();
    assert_eq!(installed.len(), 2);
    assert!(installed.contains("git.git"), "ids are kept in lowercase");
    assert!(parse_export("{}").unwrap().is_empty());
    assert!(matches!(parse_export("not json"), Err(Error::Winget(_))));
}

#[test]
fn a_profile_survives_the_trip_through_a_file() {
    let catalog = real_catalog();
    let tweaks = ids(&["show-file-extensions", "start-suggestions"]);
    let profile = Profile::new(&catalog, "  Мій ПК ", &tweaks, &ids(&["valve.steam", "7zip.7zip"])).unwrap();
    assert_eq!(profile.name, "Мій ПК");
    // Catalog order and catalog spelling, whatever order the ids came in.
    assert_eq!(profile.tweaks, ids(&["start-suggestions", "show-file-extensions"]));
    assert_eq!(profile.apps, ids(&["Valve.Steam", "7zip.7zip"]));

    let text = profile.to_json().unwrap();
    assert_eq!(Profile::from_json(&text).unwrap(), profile);
    let loaded = Profile::from_json(&text).unwrap().resolve(&catalog, 26100, Edition::Pro);
    assert_eq!(loaded.tweaks, profile.tweaks);
    assert_eq!(loaded.apps, profile.apps);
    assert!(loaded.danger.is_empty() && loaded.unknown_tweaks.is_empty() && loaded.unknown_apps.is_empty());

    assert!(matches!(Profile::new(&catalog, "x", &ids(&["no-such-tweak"]), &[]), Err(Error::UnknownTweak(_))));
    assert!(matches!(Profile::new(&catalog, "x", &[], &ids(&["Evil.Package"])), Err(Error::UnknownApp(_))));
}

#[test]
fn a_profile_from_someone_else_cannot_do_harm() {
    let catalog = real_catalog();
    let text = r#"{ "format": "chysto-profile", "version": 1, "name": "Подарунок", "created": 1,
        "tweaks": ["smartscreen-off", "start-suggestions", "start-suggestions", "from-the-future", "recall"],
        "apps": ["Evil.Package", "git.git"], "extra": true }"#;
    // Build 22631 is older than the one Recall arrived with.
    let loaded = Profile::from_json(text).unwrap().resolve(&catalog, 22631, Edition::Pro);
    assert_eq!(loaded.tweaks, ids(&["start-suggestions"]));
    assert_eq!(loaded.danger, ids(&["smartscreen-off"]), "danger tweaks are listed, never selected");
    assert_eq!(loaded.unsupported, ids(&["recall"]));
    assert_eq!(loaded.unknown_tweaks, ids(&["from-the-future"]));
    assert_eq!(loaded.apps, ids(&["Git.Git"]));
    assert_eq!(loaded.unknown_apps, ids(&["Evil.Package"]));
}

#[test]
fn files_that_are_not_profiles_are_refused() {
    for text in ["", "hello", "[]", r#"{ "format": "something-else", "version": 1, "name": "", "created": 0, "tweaks": [], "apps": [] }"#] {
        assert!(matches!(Profile::from_json(text), Err(Error::Profile(_))), "{text:?} was accepted");
    }
    let newer = r#"{ "format": "chysto-profile", "version": 2, "name": "", "created": 0, "tweaks": [], "apps": [] }"#;
    let error = Profile::from_json(newer).unwrap_err().to_string();
    assert!(error.contains("newer"), "{error}");
    let huge = format!("{{ \"format\": \"{}\" }}", "x".repeat(2 * 1024 * 1024));
    assert!(Profile::from_json(&huge).unwrap_err().to_string().contains("too large"));
}

#[test]
fn hardware_names_are_shortened_for_display() {
    assert_eq!(short_cpu("AMD Ryzen 7 7800X3D 8-Core Processor           "), "AMD Ryzen 7 7800X3D");
    assert_eq!(short_cpu("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz"), "Intel Core i7-9700K");
    assert_eq!(short_cpu("AMD Ryzen 7 7840HS w/ Radeon 780M Graphics"), "AMD Ryzen 7 7840HS");
    assert_eq!(short_cpu("AMD Ryzen 5 5600H with Radeon Graphics"), "AMD Ryzen 5 5600H");
    assert_eq!(short_gpu("NVIDIA GeForce RTX 5070 Laptop GPU"), "GeForce RTX 5070 Laptop");
    assert_eq!(short_gpu("Intel(R) UHD Graphics 770"), "Intel UHD Graphics 770");
    assert_eq!(short_gpu("AMD Radeon(TM) 610M"), "AMD Radeon 610M");
}

#[test]
fn a_graphics_card_is_told_from_integrated_graphics() {
    for card in ["NVIDIA GeForce RTX 5070 Laptop GPU", "AMD Radeon RX 7800 XT", "Intel(R) Arc(TM) A770 Graphics", "Intel(R) Arc(TM) B580 Graphics", "NVIDIA Quadro P2000"] {
        assert!(is_discrete(card), "{card} is a graphics card");
    }
    for integrated in ["AMD Radeon(TM) 610M", "AMD Radeon(TM) Graphics", "Intel(R) UHD Graphics 770", "Intel(R) Iris(R) Xe Graphics", "Intel(R) Arc(TM) Graphics"] {
        assert!(!is_discrete(integrated), "{integrated} is integrated");
    }
    for software in ["Microsoft Basic Display Adapter", "Parsec Virtual Display Adapter", "Microsoft Remote Display Adapter"] {
        assert!(is_virtual(software), "{software} is not hardware");
    }
    assert!(!is_virtual("NVIDIA GeForce RTX 5070 Laptop GPU") && !is_virtual("AMD Radeon(TM) 610M"));
}

#[test]
fn the_recommended_preset_follows_memory_first_then_the_graphics_card() {
    let card = Gpu { name: "GeForce RTX 4070".to_string(), memory_gb: Some(12), discrete: true };
    let integrated = Gpu { name: "Intel UHD Graphics".to_string(), memory_gb: None, discrete: false };
    let pc = |ram_gb, gpus: &[&Gpu]| Hardware { cpu: String::new(), ram_gb, gpus: gpus.iter().map(|g| (*g).clone()).collect(), laptop: false };

    let low = recommend(&pc(8, &[&card]));
    assert_eq!((low.preset.as_str(), low.reason), ("lowend", Reason::LowMemory), "8 GB wins over a graphics card");
    let gamer = recommend(&pc(16, &[&integrated, &card]));
    assert_eq!((gamer.preset.as_str(), gamer.reason), ("gamer", Reason::DiscreteGpu));
    let work = recommend(&pc(16, &[&integrated]));
    assert_eq!((work.preset.as_str(), work.reason), ("work", Reason::General));

    // Every preset the rule can name exists in the real catalog.
    let catalog = real_catalog();
    for pick in [low, gamer, work] {
        assert!(catalog.presets.iter().any(|preset| preset.id == pick.preset), "no preset {}", pick.preset);
    }
}

#[test]
fn the_snapshot_carries_hardware_and_a_recommendation_the_catalog_has() {
    let catalog = real_catalog();
    let backend = FakeBackend::with_defaults(&catalog);
    let app = App { catalog, backend, journal: Journal::default(), trial: true, hardware: Some(Hardware::example()) };
    let snapshot = app.snapshot();
    assert_eq!(snapshot.recommended.as_ref().map(|pick| pick.preset.as_str()), Some("gamer"));
    let json = serde_json::to_value(&snapshot).unwrap();
    assert_eq!(json["recommended"]["reason"], "discrete_gpu");
    assert_eq!(json["hardware"]["gpus"][0]["memory_gb"], 12);

    // A catalog without that preset gets no recommendation, and unknown hardware gets none either.
    let small = small_catalog();
    let backend = FakeBackend::with_defaults(&small);
    let app = App { catalog: small, backend, journal: Journal::default(), trial: true, hardware: Some(Hardware::example()) };
    assert!(app.snapshot().recommended.is_none());
    let catalog = real_catalog();
    let backend = FakeBackend::with_defaults(&catalog);
    let app = App { catalog, backend, journal: Journal::default(), trial: true, hardware: None };
    assert!(app.snapshot().recommended.is_none() && app.snapshot().hardware.is_none());
}

#[test]
fn guides_open_only_the_pages_of_windows_they_list() {
    let catalog = real_catalog();
    assert_eq!(catalog.guides.len(), 2);
    assert!(catalog.has_link("windowsdefender://threatsettings"));
    assert!(catalog.has_link("ms-settings:appsfeatures"));
    for other in ["ms-settings:windowsupdate", "https://example.com", "calc.exe", ""] {
        assert!(!catalog.has_link(other), "{other:?} is not in any guide");
    }
}

#[test]
fn lint_catches_guide_mistakes_and_expert_tweaks_in_presets() {
    let guides = r#"
        [[guide]]
        id = "Bad Id"
        group = "security"
        title = { uk = "Назва", en = "" }
        summary = { uk = "Чому", en = "Why" }
        [[guide.step]]
        text = { uk = "Крок", en = "Step" }
        link = { label = { uk = "Відкрити", en = "Open" }, uri = "https://example.com/tool.exe" }
        [[guide.step]]
        text = { uk = "Крок", en = "Step" }
        link = { label = { uk = "Відкрити", en = "Open" }, uri = "ms-settings:x & calc" }

        [[guide]]
        id = "empty"
        group = "security"
        title = { uk = "Назва", en = "Title" }
        summary = { uk = "Чому", en = "Why" }
        step = []
    "#;
    let problems = Catalog::default().with_guides(guides).unwrap().lint();
    for expected in ["Bad Id: id must be", "Bad Id: a text is empty", "https://example.com/tool.exe is not a page of Windows", "ms-settings:x & calc is not a page of Windows", "empty: has no steps"] {
        assert!(problems.iter().any(|p| p.contains(expected)), "missing {expected:?} in {problems:?}");
    }
    assert_eq!(problems.len(), 5, "{problems:?}");

    // An expert tweak that is not marked as danger still stays out of presets.
    let mut catalog = real_catalog();
    assert_eq!(catalog.get("defer-feature-updates").map(|t| t.risk), Some(chysto_engine::model::Risk::Advanced));
    catalog.presets[0].tweaks.push("defer-feature-updates".to_string());
    let problems = catalog.lint();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("is an expert tweak and cannot be in a preset"), "{problems:?}");
}

#[test]
fn every_error_has_a_code_an_interface_can_translate() {
    use chysto_engine::{Error, ProfileProblem};
    let newer = r#"{"format":"chysto-profile","version":99,"name":"x","created":0,"tweaks":[],"apps":[]}"#;
    let cases = [
        (Profile::from_json("hello").unwrap_err(), "profile_invalid", ""),
        (Profile::from_json(newer).unwrap_err(), "profile_newer", ""),
        (Error::Profile(ProfileProblem::TooLarge), "profile_too_large", ""),
        (Error::UnknownTweak("nope".to_string()), "unknown_tweak", "nope"),
        (Error::UnknownApp("Evil.Package".to_string()), "unknown_app", "Evil.Package"),
        (Error::UnknownSession(7), "unknown_session", "7"),
        (Error::Winget("no network (0x8A150044)".to_string()), "winget", "no network (0x8A150044)"),
        (Error::Backend("cannot write x".to_string()), "backend", "cannot write x"),
    ];
    for (error, code, detail) in cases {
        assert_eq!((error.code(), error.detail().as_str()), (code, detail), "{error}");
    }
    // The English text stays readable for logs and the command line.
    assert_eq!(Profile::from_json("hello").unwrap_err().to_string(), "profile: this is not a CHYSTO profile");
}

/// One tweak of each newer kind: a task, a key with a value inside it, a power plan.
fn newer_catalog() -> Catalog {
    let tweaks = r#"
        [[tweak]]
        id = "task"
        category = "privacy"
        group = "test"
        risk = "safe"
        reversibility = "reversible"
        title = { uk = "Завдання", en = "Task" }
        description = { uk = "Одне завдання.", en = "One task." }
        action = [{ type = "task", path = '\Vendor\Collector' }]

        [[tweak]]
        id = "menu"
        category = "ui"
        group = "test"
        risk = "safe"
        reversibility = "reversible"
        title = { uk = "Меню", en = "Menu" }
        description = { uk = "Ключ і значення в ньому.", en = "A key and a value inside it." }
        action = [
            { type = "registry_key", hive = "HKCU", key = 'Software\Test\Menu' },
            { type = "registry", hive = "HKCU", key = 'Software\Test\Menu', name = "", on = { string = "" } },
        ]

        [[tweak]]
        id = "plan"
        category = "perf"
        group = "test"
        risk = "advanced"
        reversibility = "reversible"
        title = { uk = "План", en = "Plan" }
        description = { uk = "План живлення.", en = "A power plan." }
        action = [{ type = "power_plan", on = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c" }]
    "#;
    Catalog::from_toml(&[tweaks], &[]).expect("catalog parses")
}

const HIGH_PLAN: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";

#[test]
fn the_newer_catalog_has_no_lint_problems() {
    assert_eq!(newer_catalog().lint(), Vec::<String>::new());
}

#[test]
fn a_task_is_disabled_and_enabled_again_and_a_missing_one_needs_no_writes() {
    let catalog = newer_catalog();
    let task = Target::Task { path: "\\Vendor\\Collector".to_string() };
    let mut backend = FakeBackend::with_defaults(&catalog);
    let mut journal = Journal::default();
    assert_eq!(backend.read(&task).unwrap(), Value::Task(Some(true)));

    let steps = plan(&catalog, &backend, &journal, &[("task", true)]).unwrap();
    apply(&steps, &mut backend, &mut journal).unwrap();
    assert_eq!(backend.read(&task).unwrap(), Value::Task(Some(false)));
    let steps = plan(&catalog, &backend, &journal, &[("task", false)]).unwrap();
    apply(&steps, &mut backend, &mut journal).unwrap();
    assert_eq!(backend.read(&task).unwrap(), Value::Task(Some(true)));

    backend.state.remove(&task);
    assert_eq!(backend.read(&task).unwrap(), Value::Task(None));
    assert_eq!(detect(catalog.get("task").unwrap(), &backend).unwrap(), TweakState::On);
    assert!(plan(&catalog, &backend, &journal, &[("task", true)]).unwrap().steps.is_empty());
    assert!(plan(&catalog, &backend, &journal, &[("task", false)]).unwrap().steps.is_empty());
}

#[test]
fn a_key_is_made_before_its_value_and_removed_after_it() {
    let catalog = newer_catalog();
    let key = Target::RegistryKey { hive: Hive::Hkcu, key: "Software\\Test\\Menu".to_string() };
    let mut backend = FakeBackend::with_defaults(&catalog);
    let start = backend.state.clone();
    let mut journal = Journal::default();

    let on = plan(&catalog, &backend, &journal, &[("menu", true)]).unwrap();
    assert_eq!(on.steps[0].changes.len(), 2);
    assert_eq!(on.steps[0].changes[0].target, key);
    assert_eq!(on.steps[0].changes[0].after, Value::Key(true));
    apply(&on, &mut backend, &mut journal).unwrap();
    assert_eq!(detect(catalog.get("menu").unwrap(), &backend).unwrap(), TweakState::On);

    // With no journal to go by, the value still goes before the key.
    let off = plan(&catalog, &backend, &Journal::default(), &[("menu", false)]).unwrap();
    assert_eq!(off.steps[0].changes.len(), 2);
    assert_eq!(off.steps[0].changes[1].target, key);
    assert_eq!(off.steps[0].changes[1].after, Value::Key(false));

    revert_all(&mut backend, &mut journal).unwrap();
    assert_eq!(backend.state, start);
}

#[test]
fn a_power_plan_the_computer_lacks_is_skipped_and_marked() {
    let catalog = newer_catalog();
    let mut backend = FakeBackend::with_defaults(&catalog);
    let mut journal = Journal::default();

    let steps = plan(&catalog, &backend, &journal, &[("plan", true)]).unwrap();
    apply(&steps, &mut backend, &mut journal).unwrap();
    assert_eq!(backend.read(&Target::PowerPlan).unwrap(), Value::PowerPlan(HIGH_PLAN.to_string()));
    revert_all(&mut backend, &mut journal).unwrap();
    assert_eq!(backend.read(&Target::PowerPlan).unwrap(), Value::PowerPlan("381b4222-f694-41f0-9685-ff5bb260df2e".to_string()));

    backend.not_offered.insert(Value::PowerPlan(HIGH_PLAN.to_string()));
    let steps = plan(&catalog, &backend, &journal, &[("plan", true), ("task", true)]).unwrap();
    assert_eq!(steps.skipped, vec!["plan".to_string()]);
    assert_eq!(steps.steps.len(), 1);

    let app = App { catalog, backend, journal, trial: true, hardware: None };
    let snapshot = app.snapshot();
    let supported = |id: &str| snapshot.tweaks.iter().find(|view| view.tweak.id == id).unwrap().supported;
    assert!(!supported("plan"));
    assert!(supported("task"));
}

#[test]
fn newer_targets_and_values_use_the_documented_spelling() {
    use serde_json::{json, to_value};
    let key = Target::RegistryKey { hive: Hive::Hkcu, key: "Software\\Test".to_string() };
    assert_eq!(to_value(&key).unwrap(), json!({ "registry_key": { "hive": "HKCU", "key": "Software\\Test" } }));
    assert_eq!(to_value(Target::Task { path: "\\A\\B".to_string() }).unwrap(), json!({ "task": { "path": "\\A\\B" } }));
    assert_eq!(to_value(Target::PowerPlan).unwrap(), json!("power_plan"));
    assert_eq!(
        to_value(Target::Appx { package: "X".to_string(), image: true, store: None }).unwrap(),
        json!({ "appx": { "package": "X", "image": true } })
    );
    assert_eq!(to_value(Value::Key(true)).unwrap(), json!({ "key": true }));
    assert_eq!(to_value(Value::Task(Some(false))).unwrap(), json!({ "task": false }));
    assert_eq!(to_value(Value::Task(None)).unwrap(), json!({ "task": null }));
    assert_eq!(to_value(Value::PowerPlan(HIGH_PLAN.to_string())).unwrap(), json!({ "power_plan": HIGH_PLAN }));

    // A journal written before `image` existed still loads.
    let old: Target = serde_json::from_value(json!({ "appx": { "package": "X" } })).unwrap();
    assert_eq!(old, Target::Appx { package: "X".to_string(), image: false, store: None });
    // The Store id travels with the target, so a rollback knows where the app comes from.
    assert_eq!(
        to_value(Target::Appx { package: "X".to_string(), image: false, store: Some("9ABC".to_string()) }).unwrap(),
        json!({ "appx": { "package": "X", "image": false, "store": "9ABC" } })
    );
}

#[test]
fn lint_catches_mistakes_in_the_newer_actions() {
    let tweaks = r#"
        [[tweak]]
        id = "wrong"
        category = "ui"
        group = "test"
        risk = "safe"
        reversibility = "reversible"
        title = { uk = "Хибний", en = "Wrong" }
        description = { uk = "Усе не так.", en = "All wrong." }
        action = [
            { type = "registry", hive = "HKCU", key = 'Software\Test\Menu\Inner', name = "", on = { string = "" } },
            { type = "registry_key", hive = "HKCU", key = 'Software\Test\Menu' },
            { type = "task", path = 'Vendor\Collector' },
            { type = "power_plan", on = "High performance" },
        ]
    "#;
    let problems = Catalog::from_toml(&[tweaks], &[]).unwrap().lint();
    assert!(problems.iter().any(|p| p.contains("must be listed before")), "{problems:?}");
    assert!(problems.iter().any(|p| p.contains("not a full task path")), "{problems:?}");
    assert!(problems.iter().any(|p| p.contains("not a power plan id")), "{problems:?}");
}

#[cfg(windows)]
#[test]
fn a_task_counts_as_disabled_only_when_its_settings_say_so() {
    use chysto_engine::windows::task_enabled_in_xml;
    let disabled = "<Task><Triggers><TimeTrigger><Enabled>true</Enabled></TimeTrigger></Triggers>\
        <Settings><Enabled>false</Enabled></Settings></Task>";
    let by_default = "<Task><Triggers><TimeTrigger><Enabled>false</Enabled></TimeTrigger></Triggers>\
        <Settings><Hidden>true</Hidden></Settings></Task>";
    assert!(!task_enabled_in_xml(disabled));
    assert!(task_enabled_in_xml(by_default));
    assert!(task_enabled_in_xml("<Task><Settings><Enabled>true</Enabled></Settings></Task>"));
}

/// A policy only some editions honour, and a program with its own uninstaller.
fn edition_catalog() -> Catalog {
    let tweaks = r#"
        [[tweak]]
        id = "defer"
        category = "expert"
        group = "test"
        risk = "advanced"
        reversibility = "reversible"
        editions = ["pro", "enterprise", "education"]
        title = { uk = "Відкласти", en = "Defer" }
        description = { uk = "Лише для старших видань.", en = "Higher editions only." }
        action = [{ type = "registry", hive = "HKLM", key = 'SOFTWARE\Policies\Test', name = "Defer", on = { dword = 1 } }]

        [[tweak]]
        id = "sync"
        category = "junk"
        group = "test"
        risk = "advanced"
        reversibility = "reinstallable"
        title = { uk = "Синхронізація", en = "Sync" }
        description = { uk = "Програма.", en = "A program." }
        action = [{ type = "program", id = "Vendor.Sync", key = "SyncSetup.exe" }]
    "#;
    Catalog::from_toml(&[tweaks], &[]).expect("catalog parses")
}

#[test]
fn editions_are_told_apart_by_their_registry_id() {
    for (id, edition) in [
        ("Core", Edition::Home),
        ("CoreSingleLanguage", Edition::Home),
        ("Professional", Edition::Pro),
        ("ProfessionalWorkstation", Edition::Pro),
        ("Enterprise", Edition::Enterprise),
        ("EnterpriseS", Edition::Enterprise),
        ("IoTEnterprise", Edition::Enterprise),
        ("Education", Edition::Education),
        ("ServerStandard", Edition::Other),
    ] {
        assert_eq!(Edition::from_id(id), edition, "{id}");
    }
}

#[test]
fn a_tweak_this_edition_ignores_is_skipped_and_says_why() {
    let catalog = edition_catalog();
    assert_eq!(catalog.lint(), Vec::<String>::new());
    let mut backend = FakeBackend::with_defaults(&catalog);
    backend.edition = Edition::Home;
    let journal = Journal::default();

    let steps = plan(&catalog, &backend, &journal, &[("defer", true), ("sync", true)]).unwrap();
    assert_eq!(steps.skipped, vec!["defer".to_string()]);
    assert_eq!(steps.steps.len(), 1);

    let mut app = App { catalog, backend, journal, trial: false, hardware: None };
    let snapshot = app.snapshot();
    assert_eq!(snapshot.edition, Edition::Home);
    let view = |id: &str| snapshot.tweaks.iter().find(|view| view.tweak.id == id).unwrap();
    assert_eq!(view("defer").unavailable, Some(Unavailable::Edition));
    assert!(!view("defer").supported);
    assert_eq!(view("sync").unavailable, None);

    app.backend.edition = Edition::Pro;
    assert!(app.snapshot().tweaks.iter().all(|view| view.supported));
}

#[test]
fn a_program_is_removed_and_installed_again() {
    let catalog = edition_catalog();
    let program = Target::Program { id: "Vendor.Sync".to_string(), key: "SyncSetup.exe".to_string() };
    let mut backend = FakeBackend::with_defaults(&catalog);
    let mut journal = Journal::default();
    assert_eq!(backend.read(&program).unwrap(), Value::Program(true));

    let steps = plan(&catalog, &backend, &journal, &[("sync", true)]).unwrap();
    apply(&steps, &mut backend, &mut journal).unwrap();
    assert_eq!(backend.read(&program).unwrap(), Value::Program(false));
    revert_all(&mut backend, &mut journal).unwrap();
    assert_eq!(backend.read(&program).unwrap(), Value::Program(true));
}

#[test]
fn a_restore_point_is_asked_for_once_before_the_first_write() {
    let catalog = small_catalog();
    let mut backend = FakeBackend::with_defaults(&catalog);
    let mut journal = Journal::default();

    // Nothing to write: nothing to protect.
    let empty = plan(&catalog, &backend, &journal, &[]).unwrap();
    assert_eq!(apply(&empty, &mut backend, &mut journal).unwrap().restore_point, None);
    assert_eq!(backend.restore_points, 0);

    let steps = plan(&catalog, &backend, &journal, &[("pair", true), ("service", true)]).unwrap();
    let outcome = apply(&steps, &mut backend, &mut journal).unwrap();
    assert_eq!(backend.restore_points, 1);
    assert_eq!(outcome.restore_point, Some(RestorePoint::Created));
    assert_eq!(journal.sessions[0].restore_point, Some(RestorePoint::Created));

    // With System Protection off the run still goes ahead, and the journal says so.
    backend.protection = Protection::Off;
    let steps = plan(&catalog, &backend, &journal, &[("pair", false)]).unwrap();
    let outcome = apply(&steps, &mut backend, &mut journal).unwrap();
    assert!(matches!(outcome.restore_point, Some(RestorePoint::Failed(_))));
    assert_eq!(outcome.applied, vec!["pair".to_string()]);
}

#[test]
fn trial_mode_makes_no_restore_point() {
    let catalog = small_catalog();
    let base = FakeBackend::with_defaults(&catalog);
    let mut app = App { catalog, backend: Overlay::new(base), journal: Journal::default(), trial: true, hardware: None };
    let applied = app.apply(&[("pair".to_string(), true)]).unwrap();
    assert_eq!(applied.outcome.restore_point, Some(RestorePoint::Trial));
    assert_eq!(app.backend.base.restore_points, 0);
}

#[test]
fn editions_programs_and_restore_points_use_the_documented_spelling() {
    use serde_json::{json, to_value};
    let program = Target::Program { id: "Vendor.Sync".to_string(), key: "SyncSetup.exe".to_string() };
    assert_eq!(to_value(&program).unwrap(), json!({ "program": { "id": "Vendor.Sync", "key": "SyncSetup.exe" } }));
    assert_eq!(to_value(Value::Program(false)).unwrap(), json!({ "program": false }));
    assert_eq!(to_value(Edition::Home).unwrap(), json!("home"));
    assert_eq!(to_value(Unavailable::Edition).unwrap(), json!("edition"));
    assert_eq!(to_value(Protection::Off).unwrap(), json!("off"));
    assert_eq!(to_value(RestorePoint::Trial).unwrap(), json!("trial"));
    assert_eq!(to_value(RestorePoint::Failed("no".to_string())).unwrap(), json!({ "failed": "no" }));

    // A journal written before restore points existed still loads.
    let old = json!({ "next_id": 1, "sessions": [{ "id": 1, "time": 0, "reverted": false, "entries": [] }] });
    let journal: Journal = serde_json::from_value(old).unwrap();
    assert_eq!(journal.sessions[0].restore_point, None);
}

#[test]
fn a_profile_leaves_out_what_this_edition_of_windows_ignores() {
    let catalog = real_catalog();
    let profile = Profile::new(&catalog, "x", &ids(&["defer-feature-updates", "start-suggestions"]), &[]).unwrap();
    let on_pro = profile.resolve(&catalog, 26100, Edition::Pro);
    assert_eq!(on_pro.tweaks.len(), 2);
    assert!(on_pro.unsupported.is_empty());
    let on_home = profile.resolve(&catalog, 26100, Edition::Home);
    assert_eq!(on_home.tweaks, ids(&["start-suggestions"]));
    assert_eq!(on_home.unsupported, ids(&["defer-feature-updates"]));
}

#[test]
fn the_table_of_updates_is_read_from_the_right_end_of_each_row() {
    use chysto_engine::apps::{parse_upgrades, Upgrade};
    // A spinner before the table, a name with spaces and brackets, a summary after it.
    let output = "\r - \r \\ \r   \rName                                   Id                                Version           Available\r\n\
        ------------------------------------------------------------------------------------------------------\r\n\
        7-Zip 26.02 (x64)                      7zip.7zip                         26.02             26.06\r\n\
        WinLibs (POSIX threads, UCRT runtime)  BrechtSanders.WinLibs.POSIX.UCRT  16.1.0-14.0.0-r3  16.2.0-14.0.0-r3\r\n\
        Some broken row\r\n\
        \r\n\
        2 upgrades available.\r\n\
        Name   Id        Version  Available\r\n\
        ---------------------------------------\r\n\
        Pinned Pinned.App 1.0     2.0\r\n";
    let found = parse_upgrades(output, "winget");
    let row = |name: &str, id: &str, from: &str, to: &str| Upgrade { name: name.into(), id: id.into(), from: from.into(), to: to.into() };
    assert_eq!(
        found,
        vec![
            row("7-Zip 26.02 (x64)", "7zip.7zip", "26.02", "26.06"),
            row("WinLibs (POSIX threads, UCRT runtime)", "BrechtSanders.WinLibs.POSIX.UCRT", "16.1.0-14.0.0-r3", "16.2.0-14.0.0-r3"),
        ],
        "only the first table counts: what follows it needs to be asked for by name"
    );

    // With several sources there is one more column, which is not a version.
    let with_source = "Name  Id         Version  Available  Source\n--------------------------------------------\nGit   Git.Git    2.55.0   2.56.1     winget\n";
    assert_eq!(parse_upgrades(with_source, "winget"), vec![row("Git", "Git.Git", "2.55.0", "2.56.1")]);
    // Nothing to update: a sentence and no table.
    assert!(parse_upgrades("No installed package found matching input criteria.\n", "winget").is_empty());
}

#[test]
fn only_the_real_mode_reaches_the_system() {
    let catalog = small_catalog();
    let mut real = Mode::Real(FakeBackend::with_defaults(&catalog));
    real.write(&reg("First"), &dword(7)).unwrap();
    let Mode::Real(system) = &real else { unreachable!() };
    assert_eq!(system.read(&reg("First")).unwrap(), dword(7));
    assert_eq!(real.restore_point(), RestorePoint::Created);

    let mut trial = Mode::Trial(Overlay::new(FakeBackend::with_defaults(&catalog)));
    let before = trial.read(&reg("First")).unwrap();
    trial.write(&reg("First"), &dword(7)).unwrap();
    assert_eq!(trial.read(&reg("First")).unwrap(), dword(7), "the trial run sees its own write");
    let Mode::Trial(overlay) = &trial else { unreachable!() };
    assert_eq!(overlay.base.read(&reg("First")).unwrap(), before, "but the system does not");
    assert_eq!(trial.restore_point(), RestorePoint::Trial);
}

#[test]
fn a_real_run_is_measured_before_after_and_once_more_after_a_restart() {
    let catalog = small_catalog();
    let id = catalog.tweaks[0].id.clone();
    let at = |processes| Some(Usage { processes, ram_mb: 4000, disk_mb: 30000, ram_total_mb: 8000, disk_total_mb: 60000 });
    let mut base = FakeBackend::with_defaults(&catalog);
    base.usage = at(120);
    let mut app = App { catalog, backend: base, journal: Journal::default(), trial: false, hardware: None };

    app.apply(&[(id.clone(), true)]).unwrap();
    let session = app.journal.sessions[0].clone();
    assert_eq!((session.usage_before, session.usage_after, session.usage_settled), (at(120), at(120), None));

    app.backend.usage = at(110);
    let later = session.time + 1000;
    assert!(!app.settle_usage(later, 2000).unwrap(), "Windows was not restarted since the run");
    assert!(!app.settle_usage(later, 60).unwrap(), "Windows has only just started");
    assert!(app.settle_usage(later, 500).unwrap());
    assert_eq!(app.journal.sessions[0].usage_settled, at(110));
    assert!(!app.settle_usage(later, 600).unwrap(), "measured once");

    let mut trial = App { trial: true, journal: Journal::default(), ..app };
    trial.apply(&[(id, false)]).unwrap();
    assert_eq!(trial.journal.sessions[0].usage_before, None, "a trial run is not measured");
}

// ---- Tools: startup items, DNS, the watch ----

mod tools {
    use super::*;
    use chysto_engine::dns::DnsChoice;
    use chysto_engine::model::{DohServer, Family, NetInterface, StartupItem, StartupList};
    use chysto_engine::profile::ProfileDns;

    fn app_with_tools() -> App<FakeBackend> {
        let catalog = small_catalog();
        let mut backend = FakeBackend::with_defaults(&catalog);
        backend.startup = vec![
            StartupItem { hive: Hive::Hkcu, list: StartupList::Run, name: "Steam".into(), command: "steam.exe -silent".into() },
            StartupItem { hive: Hive::Hklm, list: StartupList::Folder, name: "Tool.lnk".into(), command: "Tool.lnk".into() },
        ];
        backend.interfaces = vec![NetInterface {
            id: "{GUID-1}".into(),
            name: "Ethernet".into(),
            description: "Test adapter".into(),
            families: vec![Family::V4, Family::V6],
        }];
        App { catalog, backend, journal: Journal::default(), trial: true, hardware: None }
    }

    #[test]
    fn a_startup_item_is_switched_off_through_the_journal_and_comes_back() {
        let mut app = app_with_tools();
        assert!(app.startup().unwrap().iter().all(|view| view.enabled));

        let recorded = app.set_startup(Hive::Hkcu, StartupList::Run, "Steam", false).unwrap();
        let session = recorded.outcome.session.expect("the switch is journaled");
        assert_eq!(recorded.journal[0].entries[0].tweak, "startup:Steam");
        let views = app.startup().unwrap();
        assert!(!views.iter().find(|v| v.item.name == "Steam").unwrap().enabled);
        assert!(views.iter().find(|v| v.item.name == "Tool.lnk").unwrap().enabled);

        // Switching to the state it is already in writes nothing.
        assert_eq!(app.set_startup(Hive::Hkcu, StartupList::Run, "Steam", false).unwrap().outcome.session, None);

        app.revert(session).unwrap();
        assert!(app.startup().unwrap().iter().all(|view| view.enabled));
    }

    #[test]
    fn only_a_startup_item_the_system_lists_can_be_switched() {
        let mut app = app_with_tools();
        assert!(app.set_startup(Hive::Hkcu, StartupList::Run, "Made up", false).is_err());
        // Same name, wrong list.
        assert!(app.set_startup(Hive::Hklm, StartupList::Run, "Steam", false).is_err());
        assert!(app.journal.sessions.is_empty());
    }

    #[test]
    fn dns_is_set_for_both_families_as_one_run_and_rolls_back_to_automatic() {
        let mut app = app_with_tools();
        assert_eq!(app.dns().unwrap()[0].choice, Some(DnsChoice::Automatic));

        let recorded = app.set_dns(DnsChoice::Cloudflare, false).unwrap();
        let session = recorded.outcome.session.unwrap();
        assert_eq!(recorded.journal[0].entries.len(), 1);
        assert_eq!(recorded.journal[0].entries[0].changes.len(), 2);
        let view = &app.dns().unwrap()[0];
        assert_eq!(view.choice, Some(DnsChoice::Cloudflare));
        assert_eq!(view.servers[0].1.as_deref(), Some(&["1.1.1.1".to_string(), "1.0.0.1".to_string()][..]));

        // Moving on to another provider is a second run; undoing it goes back to Cloudflare.
        let second = app.set_dns(DnsChoice::Quad9, false).unwrap().outcome.session.unwrap();
        app.revert(second).unwrap();
        assert_eq!(app.dns().unwrap()[0].choice, Some(DnsChoice::Cloudflare));
        app.revert(session).unwrap();
        assert_eq!(app.dns().unwrap()[0].choice, Some(DnsChoice::Automatic));
    }

    #[test]
    fn servers_set_by_hand_to_something_else_are_no_offered_choice() {
        let mut app = app_with_tools();
        let target = Target::Dns { interface: "{GUID-1}".into(), family: Family::V4 };
        app.backend.state.insert(target, Value::Dns(Some(vec!["192.168.1.1".into()])));
        assert_eq!(app.dns().unwrap()[0].choice, None);
        // Choosing Automatic puts back what the network hands out, and can be undone to the hand-set server.
        let session = app.set_dns(DnsChoice::Automatic, false).unwrap().outcome.session.unwrap();
        assert_eq!(app.dns().unwrap()[0].choice, Some(DnsChoice::Automatic));
        app.revert(session).unwrap();
        assert_eq!(app.dns().unwrap()[0].servers[0].1, Some(vec!["192.168.1.1".to_string()]));
    }

    #[test]
    fn encrypted_dns_adds_entries_for_every_server_and_rolls_back_to_none() {
        let mut app = app_with_tools();
        let recorded = app.set_dns(DnsChoice::Adguard, true).unwrap();
        let session = recorded.outcome.session.unwrap();
        // Four DNS over HTTPS entries and two families of servers, in one run.
        assert_eq!(recorded.journal[0].entries[0].changes.len(), 6);
        let view = &app.dns().unwrap()[0];
        assert_eq!(view.choice, Some(DnsChoice::Adguard));
        assert!(view.encrypted);
        let entry = app.backend.read(&Target::Doh { server: "94.140.14.14".into() }).unwrap();
        assert_eq!(
            entry,
            Value::Doh(Some(DohServer {
                template: "https://dns.adguard-dns.com/dns-query".into(),
                auto_upgrade: true,
                fallback: true
            }))
        );

        app.revert(session).unwrap();
        assert_eq!(app.backend.read(&Target::Doh { server: "94.140.14.14".into() }).unwrap(), Value::Doh(None));
        assert!(!app.dns().unwrap()[0].encrypted);
    }

    #[test]
    fn a_built_in_entry_is_upgraded_and_put_back_as_it_was() {
        let mut app = app_with_tools();
        // Windows ships entries for Cloudflare that it does not upgrade by itself.
        for server in DnsChoice::Cloudflare.addresses() {
            let entry = DohServer { template: "https://cloudflare-dns.com/dns-query".into(), auto_upgrade: false, fallback: false };
            app.backend.state.insert(Target::Doh { server }, Value::Doh(Some(entry)));
        }
        let plain = app.set_dns(DnsChoice::Cloudflare, false).unwrap();
        assert_eq!(plain.journal[0].entries[0].changes.len(), 2, "without encryption only the servers change");
        assert!(!app.dns().unwrap()[0].encrypted);

        let session = app.set_dns(DnsChoice::Cloudflare, true).unwrap().outcome.session.unwrap();
        assert!(app.dns().unwrap()[0].encrypted);
        app.revert(session).unwrap();
        let back = app.backend.read(&Target::Doh { server: "1.1.1.1".into() }).unwrap();
        assert!(matches!(back, Value::Doh(Some(DohServer { auto_upgrade: false, .. }))));
        assert_eq!(app.dns().unwrap()[0].choice, Some(DnsChoice::Cloudflare));
    }

    #[test]
    fn a_profile_carries_dns_and_startup_and_applies_them_as_one_run() {
        let mut source = app_with_tools();
        source.set_dns(DnsChoice::Quad9, true).unwrap();
        source.set_startup(Hive::Hkcu, StartupList::Run, "Steam", false).unwrap();
        let profile = source.profile("home", &[], &[]).unwrap();
        assert_eq!(profile.dns, Some(ProfileDns { choice: DnsChoice::Quad9, encrypted: true }));
        assert_eq!(profile.startup_off, vec!["Steam".to_string()]);

        let mut target = app_with_tools();
        let mut loaded = target.load_profile(&profile.to_json().unwrap()).unwrap();
        loaded.startup_off.push("Not on this computer".into());
        let recorded = target.apply_profile_extras(loaded.dns, &loaded.startup_off).unwrap();
        assert!(recorded.outcome.session.is_some());
        assert_eq!(target.journal.sessions.len(), 1, "one run for DNS and startup together");
        assert_eq!(target.dns().unwrap()[0].choice, Some(DnsChoice::Quad9));
        assert!(target.dns().unwrap()[0].encrypted);
        assert!(!target.startup().unwrap().iter().find(|v| v.item.name == "Steam").unwrap().enabled);
    }

    #[test]
    fn a_profile_of_version_0_1_has_no_dns_or_startup_and_saves_without_them() {
        let app = app_with_tools();
        let old = r#"{"format":"chysto-profile","version":1,"name":"old","created":1,"tweaks":[],"apps":[]}"#;
        let loaded = app.load_profile(old).unwrap();
        assert_eq!(loaded.dns, None);
        assert!(loaded.startup_off.is_empty());
        // A profile without them is written as CHYSTO 0.1 wrote it, so 0.1 still reads it.
        let json = app.profile("plain", &[], &[]).unwrap().to_json().unwrap();
        assert!(!json.contains("dns") && !json.contains("startup_off"));
    }
    #[test]
    fn the_watch_finds_a_tweak_windows_turned_back_and_not_one_rolled_back() {
        let mut app = app_with_tools();
        let wanted = vec![("pair".to_string(), true)];
        let applied = app.apply(&wanted).unwrap();
        assert!(applied.snapshot.drifted.is_empty());

        // Windows puts one value back behind CHYSTO's back.
        app.backend.write(&reg("First"), &dword(1)).unwrap();
        assert_eq!(app.snapshot().drifted, vec!["pair".to_string()]);

        // Applying again clears it.
        app.apply(&wanted).unwrap();
        assert!(app.snapshot().drifted.is_empty());

        // A tweak the user rolled back is not expected to be on.
        let ids: Vec<u64> = app.journal.sessions.iter().map(|s| s.id).collect();
        for id in ids.into_iter().rev() {
            app.revert(id).unwrap();
        }
        assert!(app.snapshot().drifted.is_empty());
    }

    #[test]
    fn the_watch_ignores_a_tweak_turned_off_later() {
        let mut app = app_with_tools();
        app.apply(&[("pair".to_string(), true)]).unwrap();
        app.apply(&[("pair".to_string(), false)]).unwrap();
        assert!(app.snapshot().drifted.is_empty());
    }
}
mod cleanup {
    use chysto_engine::cleanup::{Cleaner, FolderCleaner, Spot};
    use std::fs;

    #[test]
    fn cleanup_measures_and_empties_folders_and_keeps_what_it_was_not_asked_for() {
        let root = std::env::temp_dir().join(format!("chysto-cleanup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (temp, thumbs) = (root.join("temp"), root.join("explorer"));
        fs::create_dir_all(temp.join("deep")).unwrap();
        fs::create_dir_all(&thumbs).unwrap();
        fs::write(temp.join("a.tmp"), [0u8; 100]).unwrap();
        fs::write(temp.join("deep").join("b.tmp"), [0u8; 50]).unwrap();
        fs::write(thumbs.join("thumbcache_256.db"), [0u8; 30]).unwrap();
        fs::write(thumbs.join("iconcache_16.db"), [0u8; 7]).unwrap();

        let mut cleaner = FolderCleaner {
            places: vec![
                (Spot::Temp, vec![(temp.clone(), None)]),
                (Spot::Thumbnails, vec![(thumbs.clone(), Some("thumbcache_"))]),
            ],
            min_age: std::time::Duration::ZERO,
        };
        let found = cleaner.scan();
        assert_eq!((found[0].bytes, found[0].files), (150, 2));
        assert_eq!((found[1].bytes, found[1].files), (30, 1));

        let cleaned = cleaner.clean(&[Spot::Thumbnails]);
        assert_eq!(cleaned.len(), 1);
        assert_eq!(cleaned[0].freed, 30);
        assert!(!thumbs.join("thumbcache_256.db").exists());
        assert!(thumbs.join("iconcache_16.db").exists(), "only files with the given start are taken");
        assert!(temp.join("a.tmp").exists(), "a spot not asked for is left alone");

        let cleaned = cleaner.clean(&[Spot::Temp]);
        assert_eq!((cleaned[0].freed, cleaned[0].skipped), (150, 0));
        assert!(temp.exists(), "the folder itself stays");
        assert_eq!(fs::read_dir(&temp).unwrap().count(), 0);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn cleanup_never_follows_a_link_out_of_the_folder() {
        let root = std::env::temp_dir().join(format!("chysto-cleanup-link-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (temp, precious) = (root.join("temp"), root.join("precious"));
        fs::create_dir_all(&temp).unwrap();
        fs::create_dir_all(&precious).unwrap();
        fs::write(precious.join("keep.txt"), b"mine").unwrap();
        // A junction needs no special rights, unlike a symbolic link.
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(temp.join("link"))
            .arg(&precious)
            .output()
            .unwrap();
        assert!(made.status.success());

        let mut cleaner = FolderCleaner { places: vec![(Spot::Temp, vec![(temp.clone(), None)])], min_age: std::time::Duration::ZERO };
        assert_eq!(cleaner.scan()[0].bytes, 0);
        cleaner.clean(&[Spot::Temp]);
        assert!(precious.join("keep.txt").exists());
        let _ = fs::remove_dir(temp.join("link"));
        fs::remove_dir_all(&root).unwrap();
    }
}
#[test]
fn cleanup_leaves_files_changed_today() {
    use chysto_engine::cleanup::{Cleaner, FolderCleaner, Spot, MIN_AGE};
    let root = std::env::temp_dir().join(format!("chysto-cleanup-fresh-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("installer.tmp"), [0u8; 10]).unwrap();
    let mut cleaner = FolderCleaner { places: vec![(Spot::Temp, vec![(root.clone(), None)])], min_age: MIN_AGE };
    assert_eq!(cleaner.scan()[0].bytes, 0);
    cleaner.clean(&[Spot::Temp]);
    assert!(root.join("installer.tmp").exists());
    std::fs::remove_dir_all(&root).unwrap();
}
mod unattend {
    use chysto_engine::unattend::{answer_file, check_user, first_logon_command, write, Options, Refusal, Region};
    use std::fs;

    fn options(user: &str, password: &str) -> Options {
        Options { region: Region::Ukraine, user: user.into(), password: password.into(), apps: true }
    }

    /// Whether PowerShell's XML reader accepts the text.
    fn parses(xml: &str) -> bool {
        let file = std::env::temp_dir().join(format!("chysto-unattend-{}.xml", std::process::id()));
        fs::write(&file, xml).unwrap();
        let output = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", "[xml](Get-Content -Raw -LiteralPath $env:F) | Out-Null"])
            .env("F", &file)
            .output()
            .unwrap();
        let _ = fs::remove_file(&file);
        output.status.success()
    }

    #[test]
    fn the_answer_file_makes_a_local_account_and_never_touches_disks() {
        let xml = answer_file(&options("Олег", "p<&>\"'")).unwrap();
        assert!(parses(&xml), "{xml}");
        for needed in ["pass=\"windowsPE\"", "pass=\"oobeSystem\"", "<HideOnlineAccountScreens>true", "<Name>Олег</Name>", "<LogonCount>1</LogonCount>", "uk-UA"] {
            assert!(xml.contains(needed), "missing {needed}");
        }
        assert!(xml.contains("p&lt;&amp;&gt;&quot;&apos;"), "the password is escaped");
        // Windows adds one to LogonCount; the count goes to 0 before CHYSTO runs.
        let stop = xml.find("/v AutoLogonCount /t REG_DWORD /d 0 /f").expect("the count is set to 0");
        assert!(stop < xml.find("CHYSTO-portable.exe apply").unwrap());
        for never in ["DiskConfiguration", "ProductKey", "<Key>", "WillWipeDisk"] {
            assert!(!xml.contains(never), "{never} must not be there");
        }
    }

    #[test]
    fn the_first_sign_in_runs_chysto_from_the_drive_quietly() {
        assert!(first_logon_command(true).contains("chysto\\CHYSTO-portable.exe apply %d:\\chysto\\profile.chysto --apps --quiet"));
        assert!(!first_logon_command(false).contains("--apps"));
    }

    #[test]
    fn account_names_windows_refuses_are_refused_here() {
        assert_eq!(check_user("Oleh"), Ok(()));
        assert_eq!(check_user(""), Err(Refusal::BadUser));
        assert_eq!(check_user("a/b"), Err(Refusal::BadUser));
        assert_eq!(check_user("..."), Err(Refusal::BadUser));
        assert_eq!(check_user("abcdefghijklmnopqrstu"), Err(Refusal::BadUser));
        assert_eq!(check_user("Administrator"), Err(Refusal::ReservedUser));
        assert_eq!(answer_file(&options("guest", "")), Err(Refusal::ReservedUser));
    }

    #[test]
    fn writing_the_drive_asks_before_replacing_an_answer_file() {
        let root = std::env::temp_dir().join(format!("chysto-usb-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let exe = root.join("source.exe");
        fs::write(&exe, b"exe").unwrap();
        write(&root, &options("Oleh", ""), "{}", &exe, false).unwrap().unwrap();
        assert!(root.join("autounattend.xml").exists());
        assert_eq!(fs::read(root.join("chysto").join("CHYSTO-portable.exe")).unwrap(), b"exe");
        assert_eq!(fs::read_to_string(root.join("chysto").join("profile.chysto")).unwrap(), "{}");
        assert_eq!(write(&root, &options("Oleh", ""), "{}", &exe, false).unwrap(), Err(Refusal::Exists));
        write(&root, &options("Oleh", ""), "{}", &exe, true).unwrap().unwrap();
        fs::remove_dir_all(&root).unwrap();
    }
}
// ---- Installed programs ----

mod programs {
    use chysto_engine::programs::{listed, uninstall_command, Entry, Root};

    fn entry(key: &str, values: &[(&str, &str)]) -> Entry {
        Entry { key: key.into(), values: values.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() }
    }

    #[test]
    fn only_programs_a_person_would_remove_are_listed() {
        let entries = vec![
            (Root::Machine, entry("7-Zip", &[("DisplayName", "7-Zip 26.02"), ("UninstallString", "\"C:\\7z\\Uninstall.exe\""), ("EstimatedSize", "5767")])),
            (Root::Machine, entry("{KB1}", &[("DisplayName", "Security Update"), ("UninstallString", "x"), ("ReleaseType", "Security Update")])),
            (Root::Machine, entry("part", &[("DisplayName", "Runtime part"), ("UninstallString", "x"), ("SystemComponent", "1")])),
            (Root::Machine32, entry("Microsoft Edge", &[("DisplayName", "Microsoft Edge"), ("UninstallString", "x"), ("NoRemove", "1")])),
            (Root::Machine, entry("child", &[("DisplayName", "Plugin"), ("UninstallString", "x"), ("ParentKeyName", "Office")])),
            (Root::User, entry("noname", &[("UninstallString", "x")])),
            (Root::User, entry("nocommand", &[("DisplayName", "Nothing to run")])),
            (Root::User, entry("Chysto", &[("DisplayName", "CHYSTO"), ("UninstallString", "x")])),
            (Root::Machine32, entry("{GUID}", &[("DisplayName", "7-Zip 26.02"), ("UninstallString", "MsiExec.exe /I{GUID}")])),
            (Root::User, entry("app", &[("DisplayName", "app lowercase"), ("QuietUninstallString", "x /S")])),
        ];
        let names: Vec<String> = listed(entries).into_iter().map(|p| p.name).collect();
        assert_eq!(names, vec!["7-Zip 26.02".to_string(), "app lowercase".to_string()]);
    }

    #[test]
    fn the_quiet_command_wins_and_msi_repair_becomes_removal() {
        let quiet = entry("a", &[("UninstallString", "u.exe"), ("QuietUninstallString", "u.exe /S")]);
        assert_eq!(uninstall_command(&quiet).as_deref(), Some("u.exe /S"));
        let msi = entry("b", &[("UninstallString", "MsiExec.exe /I{1234-5678}")]);
        assert_eq!(uninstall_command(&msi).as_deref(), Some("MsiExec.exe /X{1234-5678}"));
        assert_eq!(uninstall_command(&entry("c", &[])), None);
    }
}
// ---- PC health ----

mod health {
    use chysto_engine::health::{parse, DiskHealth, DiskKind};

    #[test]
    fn the_script_output_is_tidied() {
        let json = r#"{"battery":{"name":"BYD L24B4PC0","design":80000,"full":64000,"cycles":22},
            "disks":[{"name":"KIOXIA SSD","media":"SSD","bus":"NVMe","size":2000398934016,"health":"Healthy","wear":3,"temperature":33,"hours":null},
                     {"name":"Old","media":"Unspecified","bus":"SATA","size":500107862016,"health":"Warning","wear":null,"temperature":0,"hours":41000}],
            "devices":[{"name":"High precision event timer","class":"System","code":22},
                       {"name":"Unknown device","class":null,"code":28},
                       {"name":"Camera","class":"Camera","code":10}]}"#;
        let health = parse(json).unwrap();
        let battery = health.battery.unwrap();
        assert_eq!(battery.health_pct, 80);
        assert_eq!(battery.cycles, Some(22));
        assert_eq!(health.disks[0].kind, DiskKind::Ssd);
        assert_eq!(health.disks[0].size_gb, 1863);
        assert_eq!(health.disks[0].wear_pct, Some(3));
        assert_eq!(health.disks[1].health, DiskHealth::Warning);
        assert_eq!(health.disks[1].temperature_c, None, "0 °C means the sensor did not answer");
        // A switched-off device is not a problem; one without a driver comes first.
        let names: Vec<&str> = health.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, vec!["Unknown device", "Camera"]);
        assert!(health.devices[0].no_driver);
    }

    #[test]
    fn a_desktop_has_no_battery_and_a_new_battery_is_not_above_100() {
        let desktop = parse(r#"{"battery":null,"disks":[],"devices":[]}"#).unwrap();
        assert_eq!(desktop.battery, None);
        let new = parse(r#"{"battery":{"name":"X","design":80000,"full":82790,"cycles":0},"disks":[],"devices":[]}"#).unwrap();
        assert_eq!(new.battery.as_ref().unwrap().health_pct, 100);
        assert_eq!(new.battery.unwrap().cycles, None);
    }
}
#[test]
fn a_copy_in_the_tray_does_not_lose_what_the_command_line_wrote_meanwhile() {
    let catalog = small_catalog();
    let folder = std::env::temp_dir().join(format!("chysto-refresh-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let path = folder.join("journal.json");
    let mut backend = FakeBackend::with_defaults(&catalog);
    let turn_on = |id: &str, backend: &mut FakeBackend, journal: &mut Journal| {
        let steps = plan(&catalog, backend, journal, &[(id, true)]).unwrap();
        apply(&steps, backend, journal).unwrap().session.unwrap()
    };
    let ids: Vec<&str> = catalog.tweaks.iter().filter(|t| t.min_build.is_none()).map(|t| t.id.as_str()).take(2).collect();

    // The window is opened first, then the command line writes a run of its own.
    let mut window = Journal::open(&path).unwrap();
    let mut command_line = Journal::open(&path).unwrap();
    let first = turn_on(ids[0], &mut backend, &mut command_line);

    window.refresh();
    let second = turn_on(ids[1], &mut backend, &mut window);
    assert_ne!(first, second);
    let saved = Journal::open(&path).unwrap();
    assert_eq!(saved.sessions.iter().map(|s| s.id).collect::<Vec<_>>(), [first, second]);

    // A roll back done elsewhere is seen too, though it adds no run.
    let mut command_line = saved;
    revert_session(first, &mut backend, &mut command_line).unwrap();
    window.refresh();
    assert!(window.sessions[0].reverted);

    // A broken file does not wipe what is in memory, and a journal of trial mode has no file.
    std::fs::write(&path, "not a journal").unwrap();
    window.refresh();
    assert_eq!(window.sessions.len(), 2);
    let mut trial = Journal::default();
    trial.refresh();
    assert_eq!(trial, Journal::default());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn measuring_after_a_restart_keeps_what_the_command_line_wrote() {
    let folder = std::env::temp_dir().join(format!("chysto-settle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let path = folder.join("journal.json");
    let open = || {
        let catalog = small_catalog();
        let mut backend = FakeBackend::with_defaults(&catalog);
        backend.usage = Some(Usage { processes: 120, ram_mb: 4000, disk_mb: 30000, ram_total_mb: 8000, disk_total_mb: 60000 });
        App { catalog, backend, journal: Journal::open(&path).unwrap(), trial: false, hardware: None }
    };
    let mut window = open();
    let first = window.catalog.tweaks[0].id.clone();
    window.apply(&[(first, true)]).unwrap();
    let mut command_line = open();
    let second = command_line.catalog.tweaks[1].id.clone();
    command_line.apply(&[(second, true)]).unwrap();

    // The window still holds the journal with one run when it measures.
    assert_eq!(window.journal.sessions.len(), 1);
    let later = window.journal.sessions[0].time + 1000;
    assert!(window.settle_usage(later, 500).unwrap());
    let saved = Journal::open(&path).unwrap();
    assert_eq!(saved.sessions.len(), 2);
    assert!(saved.sessions.iter().all(|session| session.usage_settled.is_some()));
    std::fs::remove_dir_all(&folder).unwrap();
}
