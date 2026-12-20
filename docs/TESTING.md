# Testing on a real Windows

The engine's own tests run against a fake system (`cargo test --manifest-path engine/Cargo.toml`).
Whether a tweak really changes Windows, survives a restart and comes back on a
rollback is checked in a virtual machine, never on the PC you work on.

## The runner

`engine/examples/vm_test.rs` is the only program that makes the engine write to
a real system. It refuses unless Windows runs as a Hyper-V guest **and** its
working folder holds a file named `TEST-VM`.

    vm_test <folder> snapshot             every target of the catalog and what it holds
    vm_test <folder> apply <set|all|ids>  turns tweaks on one by one, each in its own journal session
    vm_test <folder> revert               undoes every session of the journal

## The machine

A Hyper-V generation 2 VM named `chysto-test` (4 cores, 6 GB, TPM and Secure Boot on),
installed from the Windows 11 Enterprise Evaluation ISO of the Microsoft Evaluation Center,
with a local administrator that signs in automatically. Two checkpoints:

- `clean`: right after the first sign-in.
- `ready`: after a restart, with winget updated (`winget upgrade --id Microsoft.AppInstaller`).
  The winget of a new Windows (1.6) cannot reach the Microsoft Store source, which the
  rollback of removed apps needs.

Take `ready` only once Windows has settled: a baseline taken during the first
minutes differs from the same system after a restart, because Windows is still
writing its own defaults.

## A run

    pwsh scripts/vm-test.ps1 -Account <file with the VM password> [-What all|<set>|<ids>]

The script restores `ready`, reads the baseline, applies, restarts Windows from
inside (a hard reset loses registry writes that were not flushed yet), reads
again, rolls back, reads again and compares with the baseline. What the runner
printed is kept in `vm-runs/`. A tweak that held after the restart and whose
targets all came back is marked `verified = true` in the catalog.

## Results, 2026-12-20, Windows 11 Enterprise Evaluation 26H2 (build 26300)

- 103 of 109 tweaks applied, each read back as on, all still on after a restart.
- 5 had nothing to do: this image does not ship Copilot, Microsoft 365 Copilot, Maps,
  Movies & TV or Family. `power-plan-high` is unavailable: a VM offers only Balanced.
- Rollback restored 137 of 139 writes; registry values, keys, services, tasks and
  OneDrive came back exactly, and 15 removed apps were installed again from the Store.
- Not restored: Teams and Solitaire. Windows deletes their files and winget does not
  find them in the Store, so those two say so in their descriptions.
- With System Protection on, the restore point was created; with it off (the default
  of this image) the engine reports why and carries on.

## The app itself, same day

The release exe was started on the VM's desktop as administrator and driven
through UI Automation:

- first run: the setup screen installed CHYSTO for the user (files, shortcuts,
  the entry in the apps list) and started the installed copy;
- the "For work" preset: 36 settings, 53 writes in one journal session, saved to
  `%ProgramData%\Chysto\journal.json` (only administrators can change it);
- the app was closed and started again, read the journal from disk, and
  "Roll back" in the Journal put every one of the 149 targets back.

A second run applied the "Gamer" preset through the window (52 settings, 76
writes, app removals included). The journal got the usage before and after, and
three minutes after the next restart the measurement "after Windows restarted".

## What the presets change

Measured on the same VM: restore, restart, wait 150 s, median of three probes,
apply, restart, wait, probe again.

| Preset | Processes | Memory in use | Disk |
| --- | --- | --- | --- |
| Minimal | 127 → 130 | −91 MB | −102 MB |
| For work | 127 → 127 | −147 MB | −104 MB |
| Gamer | 127 → 125 | −154 MB | −228 MB |
| Low-end laptop | 127 → 123 | +651 MB | −219 MB |

Processes and memory move by this much on their own between two restarts (the
last row shows it), so these are not promises. That is why the app shows the
user's own numbers instead: a live gauge, and in the journal the difference
between the moment before a run and after it.

Not covered: Windows Home and Pro, the effect a tweak has on what you see, the
Windows prompt for administrator rights (the test started the app elevated).