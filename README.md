# CHYSTO

**A clean Windows on day one.** CHYSTO removes the junk that ships with Windows 11, turns off tracking and ads, installs your apps in one go, and keeps it all in a profile file that moves with you to the next installation.

[Українською](README.uk.md) · [Website](https://chysto-tweaks.voloshyn.space)

![The CHYSTO window](docs/screenshot-en.png)

## Status: preview

Version 0.1.0 is a preview, and it is honest about what it does:

| Part | State |
| --- | --- |
| Reading the state of Windows | Works. Every setting shows what the system has right now. |
| Settings (109 of them) | Work when CHYSTO runs as administrator: it writes the registry values, services, scheduled tasks and apps, keeps a journal in `%ProgramData%\Chysto` and rolls back from it. Without the rights it stays in **trial mode**: the same flow, but the writes stay in memory. |
| Installing apps (112 in the catalog) | Works, through `winget`. |
| Profiles (`.chysto` files) | Work: save, open, move to another PC. |
| Tools: startup, DNS, disk cleanup | Work. Startup and DNS changes go through the journal; cleanup is the one action with no rollback, and it says so. |
| Watch, updates, command line, clean-install drive | Work. See below. |

103 of the settings are marked `verified = true`: each was applied, survived a restart and was rolled back on a clean Windows 11 26H2 in a virtual machine, on Home, Pro and Enterprise ([how](docs/TESTING.md)). The rest could not be tested: those apps are not in the current Windows images, or a VM has no High performance plan, or Windows deletes the app for good.

## What it does

- **Presets.** Minimal, For work, Gamer, Low-end laptop. CHYSTO reads your hardware and suggests one.
- **Junk.** Removes built-in apps (Copilot, Clipchamp, News, Solitaire and others), ads and tips in Start, Settings and on the lock screen.
- **Privacy.** Telemetry, advertising ID, activity history, Recall, Bing in Start search.
- **Interface.** Classic context menu, taskbar, File Explorer, dark theme.
- **Performance.** Game recording, visual effects, background services.
- **Expert.** Update deferral and other settings that weaken protection. They are never part of a preset and each one asks for confirmation.
- **Apps.** Pick from 112 programs and install them all at once through winget. "Update all" lists every program winget can update and updates them in one go. The open-source Craft suite (WordCraft, PhotoCraft and the rest) has a section of its own.
- **Profiles.** One `.chysto` file holds your settings and app list. A profile from someone else never turns on danger settings and never installs anything outside the catalog.
- **Journal.** Every run is recorded with the values before and after, and can be rolled back.
- **Watch.** Big Windows updates like to turn settings back. Each time CHYSTO opens it checks the journal against the system and offers to apply what came back. Turn on "Watch at sign-in" and a task does the same quietly after every sign-in, opening CHYSTO only when something was turned back.
- **Startup.** Every program that starts with Windows, switched on and off the way Task Manager does it: nothing is deleted, and every switch is in the journal.
- **DNS.** Automatic, Cloudflare, Quad9 or AdGuard (blocks ads) for every connected adapter in one click, rolled back from the journal.
- **Disk cleanup.** Temporary files, the Windows Update and Delivery Optimization caches, thumbnails, crash reports, the Recycle Bin and Windows.old, each with its size and its own checkbox. Files changed in the last day and files in use are left alone. This is the one thing CHYSTO cannot undo, and the button says so.
- **Clean-install drive.** Adds an answer file and your profile to a Windows 11 install USB: Windows installs with a local account and no Microsoft account screens, and CHYSTO applies the profile at the first sign-in. It never touches disk partitions.
- **Updates.** CHYSTO checks GitHub for a new version at start. An installed copy downloads it, checks its SHA-256 and replaces itself; a portable copy opens the download page. The check can be turned off.

Every setting says in plain words what it changes and how it can be undone: an exact rollback, a reinstall, or no way back.

![The Tools tab: startup programs, DNS, disk cleanup](docs/screenshot-tools-en.png)

## What it will never do

- Activate Windows, bypass licences or help with piracy.
- Bypass Tamper Protection or switch off Microsoft Defender behind your back. Defender and Edge removal are step-by-step guides that open the right page of Windows; you do the steps.
- Send anything about you anywhere. No accounts, no telemetry, no ads. The one request CHYSTO makes on its own is the update check, which asks GitHub for the latest release and can be turned off in Tools.

## Download

**[Download the latest CHYSTO](https://github.com/chysto-tweaks/chysto/releases/latest/download/CHYSTO-portable.exe)** · [all releases](https://github.com/chysto-tweaks/chysto/releases)

Each release has the same exe under two names: `CHYSTO-portable.exe`, which the link above always points to, and `CHYSTO-vX.Y.Z-portable.exe` with the version in the name. Next to each lies its SHA-256 checksum.

The one file is its own installer: on the first run it offers to install for your account (no administrator rights, removal through the Windows apps list) or to run without installing. To change Windows the app then asks for administrator rights; say no and it opens in trial mode, which shows everything and writes nothing. Windows 11 only; WebView2, which the window is drawn with, is already part of it.

## Command line

The same exe works from a console run as administrator, for scripts and fresh installs:

```text
chysto apply <profile.chysto> [--apps] [--quiet]   apply a profile; --apps also installs its programs
chysto revert <id|last>                            roll back a run from the journal
chysto status                                      Windows build, settings on, journal
chysto list                                        every setting with its id and state
```

It follows the same rules as the window: danger settings in a profile are never turned on, and every run goes into the journal. Exit codes: 0 success, 1 failure, 2 needs administrator rights. CHYSTO is a window program, so a shell does not wait for it on its own: in PowerShell pipe it (`chysto status | Out-Host`), in cmd use `start /wait chysto status`. What `apply` and `revert` print is also kept in `%ProgramData%\Chysto\cli.log`.

## Build from source

You need Windows 11, a current LTS release of [Node.js](https://nodejs.org) and [Rust](https://rustup.rs) stable.

```powershell
npm install
npm run tauri dev                    # the app, with live reload
npm run tauri build -- --no-bundle   # src-tauri\target\release\chysto.exe
```

Checks:

```powershell
cargo test --manifest-path engine/Cargo.toml
cargo clippy --manifest-path engine/Cargo.toml --all-targets
npx tsc --noEmit
```

`npm run dev` alone opens a browser preview on made-up data. It is only for working on the interface.

## How it is built

```
catalog/          settings, presets, apps and guides as TOML: data, not code
engine/           Rust: reads the system, plans, applies, journals, rolls back
src-tauri/        the window: Tauri 2 commands on top of the engine
src/              the interface: React, TypeScript, Tailwind
src/locales/      interface texts, Ukrainian and English
brand/            logo, icon and preset art
```

The engine never talks to Windows directly. It goes through one trait, so the same code runs against a fake system in tests, against an in-memory overlay in trial mode, and against the real registry.

### A setting is a few lines of TOML

```toml
[[tweak]]
id = "game-dvr-off"
category = "perf"
group = "gaming"
risk = "safe"                 # safe | advanced | danger
reversibility = "reversible"  # reversible | reinstallable | irreversible
title = { uk = "Вимкнути фоновий запис ігор", en = "Turn off background game recording" }
description = { uk = "…", en = "…" }
action = [
    { type = "registry", hive = "HKCU", key = 'System\GameConfigStore', name = "GameDVR_Enabled", on = { dword = 0 }, off = { dword = 1 } },
]
```

`cargo test` lints the whole catalog: both languages present, no danger or expert setting in a preset, only exactly reversible settings in Minimal and For work, guide links only to pages of Windows.

## Contributing

Bug reports about a setting are the most useful thing right now: the Windows build, what you expected and what happened. For a new setting, add it to `catalog/tweaks/` with texts in both languages and say how you tested it.

## Support

CHYSTO is free and has no ads or telemetry. If it saved you time, you can support the work on [Ko-fi](https://ko-fi.com/olehvoloshyn).

## Licence

Copyright © 2026 the CHYSTO contributors.

CHYSTO is free software under the GNU General Public License, version 3 or (at your option) any later version. The full text is in [LICENSE](LICENSE). The program comes with no warranty.

Program icons on the Apps page come from [SVG Logos](https://github.com/gilbarbara/logos) (CC0), [selfh.st/icons](https://selfh.st/icons/) (CC BY 4.0), [Simple Icons](https://simpleicons.org) (CC0) and [Devicon](https://devicon.dev) (MIT), and from the programs' own sites and repositories ([list](brand/app-icons/SOURCES.md)). The logos are trademarks of their owners and are shown only to identify the programs.
