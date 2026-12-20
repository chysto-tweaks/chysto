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

Two more VMs built the same way test the other editions: `chysto-home` (Windows 11
Home) and `chysto-pro` (Windows 11 Pro), both from the multi-edition ISO of
microsoft.com/software-download/windows11, not activated. Their App Installer is
new enough already, `ready` only follows a restart. Run them with `-VmName`.

Take `ready` only once Windows has settled: a baseline taken during the first
minutes differs from the same system after a restart, because Windows is still
writing its own defaults.

## A run

    pwsh scripts/vm-test.ps1 -Account <file with the VM password> [-VmName chysto-test|chysto-home|chysto-pro] [-What all|<set>|<ids>]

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

## Results, 2026-12-20, Windows 11 Home and Pro (build 26300)

| | Home | Pro |
| --- | --- | --- |
| Applied, still on after a restart | 102 | 104 |
| Nothing to do (app not in the image) | 3 | 4 |
| Unavailable on this edition or VM | 4 | 1 |
| Came back exactly on rollback | 100 | 102 |

- Not in either image: Copilot, Maps, Movies & TV; Family only ships with Home.
  Microsoft 365 Copilot ships with both and was removed and put back on both, so
  `remove-office-hub` and `remove-family` are now verified as well.
- On Home the engine reports as unavailable, and writes nothing for, the OneDrive
  sync policy and the two update deferrals, which Home ignores; on Pro all three
  applied, held and came back. `power-plan-high` is unavailable in every VM.
- Not restored, as on Enterprise: Teams and Solitaire.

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

## The prompt for administrator rights, same day

The release exe was started on the VM's desktop without rights, as an
administrator account with the default UAC settings would start it:

- setup asked for nothing and installed for the user;
- the installed copy asked for administrator rights at once (Windows showed
  "unknown publisher": the exe is not signed);
- "No": the app opened in trial mode;
- "Yes": the app ran elevated, with writing on.

On the VM's 1024×768 screen this also showed the window taller than the space
above the taskbar; it now opens no larger than the screen's work area.

Not covered: the effect a tweak has on what you see, a
standard (non-administrator) account, where Windows asks for an
administrator's password instead of "Yes".