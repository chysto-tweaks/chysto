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

## Tools, watch and command line, 2026-12-21, Enterprise 26300

`vm_test` also drives the tools: `tools` reads startup items, DNS and the
cleanup sizes; `startup`, `dns` and `clean` write. The run went from the
`ready` checkpoint, with the release exe copied in as `CHYSTO-portable.exe`.

- **Startup.** A test item in HKCU Run that opens Notepad. Switched off: the
  StartupApproved value became `03` and a time; after a restart Notepad did not
  start. Rolled back from the journal: after the next restart it started again.
- **DNS.** Cloudflare: `Resolve-DnsName` and `nslookup` went through 1.1.1.1;
  rolled back to the address DHCP gives. The first run also set Cloudflare's
  IPv6 servers on a network with no IPv6, and `nslookup` asked an address it
  could not reach. IPv6 servers are now set only when the adapter holds a
  global IPv6 address (2000::/3).
- **Cleanup.** 298 MB of temporary files freed, nothing skipped. A file written
  three days back was deleted; one written that minute was kept.
- **Command line.** `help`, `status`, `apply` (6 settings on, the danger one in
  the profile left off), `revert last` (11 changes put back; a second call says
  "Nothing to roll back." with exit 1), a missing file (exit 1), `--quiet`.
  Run plainly from PowerShell, a window program is not waited for and its exit
  code is lost; piped (`| Out-Host`) or with `start /wait` it works. The help and
  the README say so.
- **Watch at sign-in.** The task registered as CHYSTO registers it. A restart
  with nothing turned back: the task ran, ended with 0, no window. File
  extensions turned back by hand, then a restart: the window opened with "Windows
  turned 1 setting back: Show file extensions". The first run of this showed
  the first-run setup screen from a copy that had never been opened; `--watch`
  now always opens the app.

Not covered here: a real update of the app from GitHub (the download, the hash
check and the swap are covered by `cargo test` in `src-tauri`, over `file://`).

## Clean-install drive, 2026-12-21, Windows 11 Pro 26300

The drive's contents were written by CHYSTO itself (`autounattend.xml`,
`chysto\CHYSTO-portable.exe`, `chysto\profile.chysto` with the Minimal preset)
and given to a new VM as a DVD; Windows was laid on its disk from the ISO.

- No account screens: a local `tester` account, an administrator, no Microsoft
  account. Region uk-UA, Ukrainian and English keyboards.
- Windows signed in on its own and ran `CHYSTO-portable.exe apply ... --quiet`
  from the drive. The answer file Windows keeps in `Panther` has the password
  removed, and none is left in the registry.
- Windows adds one to `LogonCount`, so the first build of the file signed in
  on its own once more after the first restart. The answer file now sets the
  count to 0 at the first sign-in, as Microsoft's page on `LogonCount` says.
- The first try stopped after 14 settings: Windows was still writing settings
  of its own right after the first sign-in and changed one under CHYSTO. The
  command line now plans what is left again and tries up to three times;
  everything went on in the second try (journal runs 1 and 2).
- What `apply` and `revert` say is kept in `%ProgramData%\Chysto\cli.log`,
  since at the first sign-in there is no console to read.

## Tools and watch on Home and Pro, 2026-12-21

The same run as on Enterprise (startup with two restarts, DNS, cleanup, the
command line, the watch at sign-in) on `chysto-home` and `chysto-pro`: every
step gave the same result. Cleanup also freed the Delivery Optimization cache
(435 MB on both).

## A standard account, 2026-12-21

A local account `plain` without administrator rights, signed in on the VM's
desktop.

- The first build asked Windows for rights there too. Windows asks a standard
  account for an administrator's password; with the password of `tester` the
  app ran as `tester`. Its window did not even open (WebView2 could not make
  its folder in that profile), and had it opened, settings "for the current
  user" would have gone to `tester`, not to `plain`.
- Now a standard account gets no prompt: the app opens in trial mode at once,
  and the button that turns writing on says to sign in as an administrator.
- Rights from another account (run as administrator with `tester`'s password)
  show a message in both languages and close the app before anything is
  written: no journal, no files in `tester`'s profile. The command line refuses
  in the same case.

## Self-update, 2026-12-21, Enterprise 26300

The published v0.1.0 exe, against a stand-in for GitHub inside the VM: the
hosts file sends `api.github.com` and `github.com` to a local HTTPS server
whose certificate only the VM trusts. It serves a release `v0.1.1` built from
the same commit with the version raised.

- Installed the way a user does it: double-click, Install, "Yes" on the
  administrator prompt.
- On start v0.1.0 asked for the latest release and showed "Version 0.1.1 is
  out" with the release notes.
- With a wrong `.sha256` it downloaded both files, refused ("the checksum did
  not match, the file was deleted"), deleted the download and stayed 0.1.0.
- With the right one it replaced `CHYSTO.exe`, started the new copy (one more
  administrator prompt), and the new copy tidied up: no `CHYSTO.old.exe`, no
  update folder, the apps list says 0.1.1, and the banner is gone.
- The refusal is a toast that lasts about three seconds.

## v0.2 features, 2026-12-21, Enterprise 26300

One profile with the 11 context-menu settings, `dns = { choice = "quad9", encrypted = true }` and `startup_off = ["OneDrive"]`, applied with `CHYSTO.exe apply` from a fresh `ready` snapshot.

- **Profile extras.** The 11 settings went into journal run 1, DNS and startup into run 2. `revert last` put back the 6 changes of run 2; `revert 1` put back the 11 values of run 1. Both exit 0.
- **Encrypted DNS.** Before: the built-in Quad9 entries had AutoUpgrade and fallback off, the adapter took DNS from DHCP. After: the adapter used 9.9.9.9 and 149.112.112.112, both entries had AutoUpgrade and fallback on, and after a lookup there was an established TCP connection to 149.112.112.112:443, so lookups went over HTTPS. After the rollback the entries and the adapter were as before.
- **Startup.** OneDrive was off after the apply and on again after the rollback.
- **Context menu.** The 11 values were written to `Shell Extensions\Blocked` and all removed by the rollback. Whether each item leaves the menu was not checked on screen: the Evaluation image has neither Copilot nor Clipchamp, and the menu did not open in the screenshot. Checked on screen later, see "Context menu on screen" below.
- **`clean --scheduled`** freed 523 MB (temporary files, Delivery Optimization, thumbnails) and left the Recycle Bin and Windows.old alone; `cli.log` has the run.
- **Weekly task.** The script from `logon.rs` registered `\CHYSTO\Cleanup`: Sunday 12:00, `CHYSTO.exe clean --scheduled`, highest rights, runs when missed. Started by hand, it ran and finished with 0; deleting it left nothing behind.
- **Removing a program.** A test entry under the user's Uninstall key was listed and removed by its own uninstall command; a second try, and a key that is not listed, were refused with "there is no program to remove". The uninstaller's console stays hidden.
- **PC health** in a VM: Hyper-V's virtual battery and virtual disk, no problem devices. On the host it read the real battery (22 cycles), two NVMe SSDs with their wear and temperature.

## The MSI package, 2026-12-21, Enterprise 26300

`CHYSTO_0.2.0_x64_en-US.msi`, built locally with `npm run tauri build -- --bundles msi` (WiX Toolset 3.14), on a fresh `ready` snapshot.

- `msiexec /i chysto.msi /qn` finished with 0: `chysto.exe` in `C:\Program Files\CHYSTO`, a shortcut in the Start menu for all users, "CHYSTO 0.2.0 by CHYSTO" in Installed apps.
- Started from there, CHYSTO opened straight into the app with writing on: no offer to install for one account, no copy in `%LOCALAPPDATA%\Programs`, no per-user uninstall entry.
- With both tasks registered the way the app registers them (`\CHYSTO\Watch`, `\CHYSTO\Cleanup`), `msiexec /x chysto.msi /qn` finished with 0 and left nothing: no folder, no Installed apps entry, no shortcut, no scheduled task, no `HKLM\Software\CHYSTO`. The tasks are removed by two custom actions in `src-tauri/windows/fragments/tasks.wxs`, which skip upgrades.
- An upgrade from one MSI version to the next: see "MSI upgrade" below.

## Context menu on screen, 2026-12-22, Pro 26300

A script right-clicked a picture, a video, a text file, an exe and a folder in Explorer and read every item of the short menu and of the full one ("Show more options"): before, after applying all 11 settings and a restart, and after the rollback and another restart. Photos was updated from the Store first (the version in the image has no menu item yet), and Copilot was installed from the Store.

- **The first pass found two settings that did nothing.** "Ask Copilot" now also comes from the Microsoft 365 Copilot app, under another id; the setting blocks both. Explorer ignores the Blocked list for "Include in library", so the setting now hides the handler with the user's own copy of its key.
- **After the fix all 11 items are gone** from both menus, and all 11 come back after the rollback. The one exception is the item of the Copilot app itself: during the restart Windows replaced the Store version of Copilot with a desktop one that adds no item.
- **A side effect Windows adds.** Blocking Notepad's item also hides "Open in Terminal" in the full menu of folders; the short menu keeps it. The other settings tried one by one (Share, Give access, Restore previous versions) do not do this. The setting's description says so.
- The key made for "Include in library" is deleted by the rollback.

## MSI upgrade, 2026-12-22, Pro 26300

The published `CHYSTO-v0.2.0-x64.msi`, then a package built from the same code with the version raised to 0.2.1, both with `/qn`.

- The upgrade finished with 0: `chysto.exe` 0.2.1, one "CHYSTO 0.2.1" in Installed apps, one shortcut. Both scheduled tasks and the journal stayed.
- The same with CHYSTO open during the upgrade: it finished with 0, and the window kept running.
- Installing 0.2.0 over 0.2.1 goes back to 0.2.0.
- Removing the upgraded package left no folder, entry, shortcut, task or `HKLM\Software\CHYSTO`. The journal in `ProgramData` stays.

## v0.2 features on Home and Pro, 2026-12-22, 26300

The published 0.2.1 exe on a fresh `ready` snapshot of each edition. The results were the same on both.

- **Profile with the 11 context-menu settings, encrypted Quad9 and OneDrive off at startup:** applied with exit 0; the DNS answer came over a TCP connection to 149.112.112.112:443. Rolling back both runs put back 6 and 13 changes, and DNS, startup and the registry were as before.
- **`clean --scheduled`** freed about 580 MB.
- **Weekly cleanup, from the app's own switch:** after installing CHYSTO in the VM the switch made `\CHYSTO\Cleanup` with the installed exe and the highest rights; started by hand it finished with 0; the switch off removed the task.
- **PC health** read the virtual battery and disk.
- **Removing a program** worked for a test entry. Microsoft Edge was in the list too, although Windows marks it `NoRemove`: its uninstaller ran for three minutes and removed nothing. Such programs are no longer listed.
- **The MSI** installed and removed silently with exit 0.

## Expert security settings and the Edge region trick, 2026-12-23, Enterprise 26300

Four new expert settings and a would-be Edge remover, on a fresh `ready` snapshot (Tamper Protection on).

- **UAC off (`EnableLUA`=0)** and **Spectre/Meltdown mitigations off (`FeatureSettingsOverride`=3, mask 3):** the exact registry values were written and then removed by the rollback, back to the clean state (`EnableLUA`=1, the override absent). Both take effect after a restart.
- **Defender cloud protection off:** the Spynet policy values were written, and Defender honoured them even with Tamper Protection on — `Get-MpPreference` showed `MAPSReporting` 2→0 and `SubmitSamplesConsent` 1→2. The rollback put both back.
- **Defender real-time off was dropped.** The Group Policy `DisableRealtimeMonitoring` was written, but Defender ignored it: real-time protection stayed on. Microsoft deprecated and removed that policy, so it does nothing on current builds even with Tamper Protection off. The supported route stays the guide's "turn off real-time protection" button and installing another antivirus.
- **Edge region trick did not work.** Setting the device region to an EEA country (GeoId 94) and running Edge's own registered uninstaller left Edge in place (`NoRemove`=1 was not lifted live); the region was restored (244→244). Only `--force-uninstall`, which breaks WebView2 apps and is undone by updates, removes Edge outside the EEA, so CHYSTO keeps the walkthrough instead.
- All four settings' rollback restored the registry exactly (6 writes, 0 failed).

## Processes and the tray, 2026-12-23, Enterprise, Pro and Home 26300

A 0.3.0 build with the debugging port of its web view open, so that a script could press the window's own switches and read its answers. The machines ran with 3 GB of memory. The same results on all three editions:

- **Closing.** A program with a window closed when asked. One that refuses to close was reported as still running after 3 seconds, and ended by force. A program with a blocked window was the only one flagged as not responding, and was ended.
- **What is protected.** Ending winlogon, dwm, lsass, services, csrss and explorer by force, from an elevated run: all refused, all still running.
- **Who has a file open.** The program holding a file was named; a free file gave an empty list.
- **Restarting Explorer** through the Restart Manager: a new process, without administrator rights although CHYSTO has them, and the tray icon came back.
- **The tray.** Closing the window ended all six web view processes; CHYSTO alone took 6 MB of private memory. A second start without rights showed the window of the running copy in about 2 seconds, with no administrator prompt.
- **The journal.** With CHYSTO in the tray, `CHYSTO.exe apply` from a console wrote run 1; the window then wrote run 2. Both are in the file.

On Enterprise only:

- **Left over.** A hidden process whose launcher had closed appeared in the list once it was 10 minutes old and had been watched for a minute, and nothing else did.
- **At sign-in.** Start in the tray and the watch both on, a setting turned back by hand, then a restart: one copy, no window at first, no prompt; the watch then opened that copy's window with "Windows turned 1 setting back".
- **The icon** turned yellow with 95% of the memory in use for over a minute; its menu opened and a left click opened the window.
- **Installing** from a copy in the tray, and over an installed copy in the tray, worked. The first try left the sign-in tasks pointing at the downloaded file; installing now moves all three to the installed copy.
- **Removing** with a copy in the tray left no folder, task or entry in the apps list.
- **The MSI**, removed with `/qn` while CHYSTO sat in the tray: files, folder and tasks were gone, but the running copy stayed. A copy in the tray now closes when its own file is gone; the second try took 6 seconds.
- **Leaving trial mode** started a copy with rights and closed the first one. In trial mode ending a process is refused.

Not covered here: updating while CHYSTO sits in the tray; see the next section.

## The 0.3.0 release files, 2026-12-23, Enterprise 26300

The exe and the MSI of the draft release, before it was published. The stand-in for GitHub from "Self-update" above handed out the draft's files; the buttons were pressed through UI Automation.

- **0.2.2 updates itself to 0.3.0.** Installed through its own setup screen, 0.2.2 showed "Version 0.3.0 is out". Update downloaded the file, checked its hash, replaced the program and started it. The apps list says 0.3.0; no `CHYSTO.old.exe` and no update folder stayed behind.
- **A copy in the tray updates itself.** The same exe, announced as 0.3.1: opened from the tray, it updated, one copy was left, and closing its window sent it to the tray again.
- **The MSI** over 0.2.2 finished with 0, with one entry in Installed apps. Removed with `/qn` while CHYSTO sat in the tray, it finished with 0, the copy closed within 9 seconds and the folder was gone.

Not covered: upgrading the MSI while CHYSTO sits in the tray. If the upgrade takes longer than a few seconds the copy in the tray closes, because its file is gone.

## The guarded sign-in copy, 2026-12-23, Enterprise 26300

CHYSTO 0.3.1 moves what the sign-in tasks run into `%ProgramData%\Chysto`, a folder only administrators can change. Driven through the window's debugging port, on a clean `ready` snapshot.

- **The task runs the guarded copy.** With the tray turned on from a per-user copy, `\CHYSTO\Tray` runs `C:\ProgramData\Chysto\CHYSTO.exe --tray` at the highest rights, and the guarded copy was there. `icacls` showed the folder with inheritance removed and only SYSTEM (F), Administrators (F) and Users (RX) — no write for an ordinary account.
- **A non-administrator cannot tamper.** A process running as the signed-in user but without administrator rights was refused ("Access denied") both when overwriting the guarded exe and when planting a `version.dll` next to it; the guarded copy was unchanged. Starting the task launched the ProgramData copy.
- **An older task is migrated.** A task made the way 0.3.0 made it, running the user-writable exe, was moved onto the guarded copy the first time 0.3.1 ran with administrator rights.
- **Uninstall** removed the guarded copy and the tasks and kept the journal.
- **The MSI** copy's task points at `C:\Program Files\CHYSTO\chysto.exe` and makes no guarded copy; removing the MSI left no files or tasks.
