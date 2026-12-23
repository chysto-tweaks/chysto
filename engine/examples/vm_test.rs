//! Applies the catalog to a real Windows, for the tests in a virtual machine.
//!
//! This is the only program that makes the engine write to a real system, so it
//! refuses to start unless both are true: Windows runs as a Hyper-V guest, and
//! the working folder holds the mark file `TEST-VM` put there by whoever made
//! the machine. Everything it prints is JSON.
//!
//!     vm_test <folder> snapshot             every target of the catalog and what it holds
//!     vm_test <folder> apply <set|all|ids>  turns tweaks on one by one, each in its own journal session
//!     vm_test <folder> revert               undoes every session of the journal
//!     vm_test <folder> tools                startup items, DNS and what cleanup would free (reads only)
//!     vm_test <folder> startup <hive> <list> <name> <on|off>
//!     vm_test <folder> dns <automatic|cloudflare|quad9|adguard> [encrypted]
//!     vm_test <folder> health               battery, disks, problem devices (reads only)
//!     vm_test <folder> programs             the programs Settings lists (reads only)
//!     vm_test <folder> uninstall <root> <key> runs a program's own uninstaller
//!     vm_test <folder> defender             what Microsoft Defender reports (reads only)
//!     vm_test <folder> clean <spot,spot,...> deletes for good: no journal
//!     vm_test <folder> processes            what is running, by program (reads only)
//!     vm_test <folder> holders <file>       who has a file open (reads only)
//!     vm_test <folder> end <close|force> <pid,pid,...> asks to close, or ends
//!     vm_test <folder> explorer             restarts Explorer
//!
//! `apply` takes a set id (`gamer`), `all`, or tweak ids separated by commas.

use std::collections::BTreeMap;
use std::path::PathBuf;

use chysto_engine::app::App;
use chysto_engine::backend::SystemBackend;
use chysto_engine::catalog::Catalog;
use chysto_engine::cleanup::Cleaner;
use chysto_engine::engine::{apply, detect, plan, revert_all, unavailable};
use chysto_engine::journal::Journal;
use chysto_engine::model::{Tweak, TweakState};
use chysto_engine::processes::{self, Watcher};
use chysto_engine::windows::{inside_hyper_v_guest, WindowsBackend, WindowsCleaner};
use serde_json::{json, Value as Json};

const MARK: &str = "TEST-VM";

fn state(tweak: &Tweak, backend: &impl SystemBackend) -> Json {
    match detect(tweak, backend) {
        Ok(TweakState::On) => json!("on"),
        Ok(TweakState::Off) => json!("off"),
        Ok(TweakState::Partial) => json!("partial"),
        Err(error) => json!({ "error": error.to_string() }),
    }
}

/// Every target the catalog touches and what it holds now, under a stable name.
fn snapshot(catalog: &Catalog, backend: &impl SystemBackend) -> Json {
    let mut targets = BTreeMap::new();
    for action in catalog.tweaks.iter().flat_map(|tweak| &tweak.actions) {
        let target = action.target();
        let held = match backend.read(&target) {
            Ok(value) => json!(value),
            Err(error) => json!({ "error": error.to_string() }),
        };
        targets.insert(target.to_string(), held);
    }
    let tweaks: BTreeMap<_, _> = catalog.tweaks.iter().map(|tweak| (tweak.id.clone(), state(tweak, backend))).collect();
    json!({ "build": backend.windows_build(), "edition": backend.edition(), "protection": backend.protection(),
            "targets": targets, "tweaks": tweaks })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().ok_or("usage: vm_test <folder> snapshot | apply <what> | revert")?);
    let command = args.next().unwrap_or_default();
    let catalog = Catalog::embedded()?;

    if command == "snapshot" {
        println!("{}", serde_json::to_string_pretty(&snapshot(&catalog, &WindowsBackend::default()))?);
        return Ok(());
    }
    if command == "tools" {
        let app = App { catalog, backend: WindowsBackend::default(), journal: Journal::default(), trial: true, hardware: None };
        let shown = json!({
            "startup": app.startup().map_err(|e| e.to_string())?,
            "dns": app.dns().map_err(|e| e.to_string())?,
            "cleanup": WindowsCleaner.scan(),
        });
        println!("{}", serde_json::to_string_pretty(&shown)?);
        return Ok(());
    }

    if command == "health" {
        println!("{}", serde_json::to_string_pretty(&chysto_engine::windows::health().map_err(|e| e.to_string())?)?);
        return Ok(());
    }
    if command == "programs" {
        println!("{}", serde_json::to_string_pretty(&chysto_engine::windows::installed_programs())?);
        return Ok(());
    }
    if command == "processes" {
        // Two looks, as the window takes them: load and silence show only then.
        let mut watcher = Watcher::default();
        processes::look(&mut watcher, &[]).map_err(|e| e.to_string())?;
        std::thread::sleep(std::time::Duration::from_secs(2));
        println!("{}", serde_json::to_string(&processes::look(&mut watcher, &[]).map_err(|e| e.to_string())?)?);
        return Ok(());
    }
    if command == "holders" {
        let file = PathBuf::from(args.next().ok_or("holders needs a file")?);
        println!("{}", serde_json::to_string(&processes::holders(&file).map_err(|e| e.to_string())?)?);
        return Ok(());
    }
    if command == "defender" {
        println!("{}", serde_json::to_string_pretty(&chysto_engine::windows::defender_state())?);
        return Ok(());
    }

    if !inside_hyper_v_guest() || !folder.join(MARK).is_file() {
        return Err("refused: this is not the test virtual machine, nothing was changed".into());
    }
    let mut backend = WindowsBackend::writable();
    let mut journal = Journal::open(&folder.join("journal.json"))?;

    match command.as_str() {
        "apply" => {
            let what = args.next().ok_or("apply needs a set id, `all`, or tweak ids")?;
            let ids: Vec<String> = if what == "all" {
                catalog.tweaks.iter().map(|tweak| tweak.id.clone()).collect()
            } else if let Some(set) = catalog.presets.iter().find(|set| set.id == what) {
                set.tweaks.clone()
            } else {
                what.split(',').map(str::to_string).collect()
            };
            let mut results = Vec::new();
            for id in &ids {
                let Some(tweak) = catalog.get(id) else {
                    results.push(json!({ "tweak": id, "result": "unknown" }));
                    continue;
                };
                if let Some(why) = unavailable(tweak, &backend) {
                    results.push(json!({ "tweak": id, "result": "unavailable", "why": why }));
                    continue;
                }
                let before = state(tweak, &backend);
                let made = plan(&catalog, &backend, &journal, &[(id.as_str(), true)])
                    .and_then(|plan| apply(&plan, &mut backend, &mut journal).map(|outcome| (plan, outcome)));
                results.push(match made {
                    Err(error) => json!({ "tweak": id, "result": "error", "message": error.to_string(), "before": before }),
                    Ok((plan, outcome)) => {
                        let writes: usize = plan.steps.iter().map(|step| step.changes.len()).sum();
                        let result = match (&outcome.failure, writes) {
                            (Some(_), _) => "failed",
                            (None, 0) => "nothing_to_do",
                            (None, _) => "applied",
                        };
                        json!({ "tweak": id, "result": result, "writes": writes, "failure": outcome.failure,
                                "restore_point": outcome.restore_point, "before": before, "after": state(tweak, &backend) })
                    }
                });
            }
            println!("{}", serde_json::to_string_pretty(&results)?);
        }
        "revert" => {
            let reverted = revert_all(&mut backend, &mut journal);
            println!(
                "{}",
                serde_json::to_string_pretty(&match reverted {
                    Ok(reverted) => json!({ "restored": reverted.restored,
                        "skipped": reverted.skipped.iter().map(ToString::to_string).collect::<Vec<_>>(),
                        "failed": reverted.failed.iter().map(|f| json!({ "target": f.target.to_string(), "message": f.message })).collect::<Vec<_>>() }),
                    Err(error) => json!({ "error": error.to_string() }),
                })?
            );
        }
        "startup" | "dns" => {
            let mut app = App { catalog, backend, journal, trial: false, hardware: None };
            let recorded = if command == "startup" {
                let mut word = || args.next().ok_or("startup needs <hive> <list> <name> <on|off>");
                let hive = serde_json::from_value(json!(word()?))?;
                let list = serde_json::from_value(json!(word()?))?;
                let name = word()?;
                let enabled = word()? == "on";
                app.set_startup(hive, list, &name, enabled)
            } else {
                let choice = serde_json::from_value(json!(args.next().ok_or("dns needs a choice")?))?;
                app.set_dns(choice, args.next().as_deref() == Some("encrypted"))
            };
            println!(
                "{}",
                serde_json::to_string_pretty(&match recorded {
                    Ok(recorded) => json!({ "outcome": recorded.outcome }),
                    Err(error) => json!({ "error": error.to_string() }),
                })?
            );
        }
        "clean" => {
            let spots: Vec<_> = args
                .next()
                .ok_or("clean needs spots")?
                .split(',')
                .map(|spot| serde_json::from_value(json!(spot)))
                .collect::<Result<_, _>>()?;
            println!("{}", serde_json::to_string_pretty(&WindowsCleaner.clean(&spots))?);
        }
        "uninstall" => {
            let root = serde_json::from_value(json!(args.next().ok_or("uninstall needs <root> <key>")?))?;
            let key = args.next().ok_or("uninstall needs <root> <key>")?;
            let result = chysto_engine::windows::uninstall_program(root, &key);
            println!("{}", json!({ "ok": result.is_ok(), "error": result.err().map(|e| e.to_string()) }));
        }
        "end" => {
            // end <close|force> <pid>[,<pid>...]: the start times are read here, as the window has them from its list.
            let force = args.next().as_deref() == Some("force");
            let pids: Vec<u32> = args.next().ok_or("end needs pids")?.split(',').map(str::parse).collect::<Result<_, _>>()?;
            let found = processes::look(&mut Watcher::default(), &[]).map_err(|e| e.to_string())?;
            let ids: Vec<_> =
                found.groups.iter().flat_map(|g| &g.processes).map(|p| p.id).filter(|id| pids.contains(&id.pid)).collect();
            println!("{}", serde_json::to_string(&processes::end(&ids, force).map_err(|e| e.to_string())?)?);
        }
        "explorer" => {
            let result = processes::restart_explorer();
            println!("{}", json!({ "restarted": result.as_ref().ok(), "error": result.err().map(|e| e.to_string()) }));
        }
        other => return Err(format!("unknown command {other:?}").into()),
    }
    Ok(())
}