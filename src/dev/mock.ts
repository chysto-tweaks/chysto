// A stand-in for the engine, for previewing the interface in a browser.
// It runs on snapshot.json, which the engine generates from the real catalog
// (an engine test fails when that file is out of date). It only flips states:
// planning, journal values and rollback rules live in the Rust engine.
// Programs are never installed and profiles never reach a file here.

import type { Action, Api, Change, DnsChoice, ProfileDns, Found, InstallReport, LoadedProfile, Place, Preview, ProcessGroup, ProcessKind, Recorded, Session, Snapshot, StartupItem, Target, Value, Wanted } from "../api";
import raw from "./snapshot.json";

function target(a: Action): Target {
  if (a.type === "registry") return { registry: { hive: a.hive, key: a.key, name: a.name } };
  if (a.type === "service") return { service: { name: a.name } };
  if (a.type === "registry_key") return { registry_key: { hive: a.hive, key: a.key } };
  if (a.type === "task") return { task: { path: a.path } };
  if (a.type === "power_plan") return "power_plan";
  if (a.type === "program") return { program: { id: a.id, key: a.key } };
  return { appx: { package: a.package, image: a.image } };
}

function value(a: Action, on: boolean): Value {
  if (a.type === "registry") return { reg: on ? a.on : a.off };
  if (a.type === "service") return { service: on ? a.on : a.off };
  if (a.type === "registry_key") return { key: on };
  if (a.type === "task") return { task: !on };
  if (a.type === "power_plan") return { power_plan: on ? a.on : a.off };
  if (a.type === "program") return { program: !on };
  return { appx: !on };
}

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** Fails in the preview on purpose, so the failed state can be looked at. */
const ALWAYS_FAILS = "Docker.DockerDesktop";

/** A made-up set of running programs: one hung, two left over, some of Windows. */
function demoProcesses(now: number): ProcessGroup[] {
  let pid = 4000;
  const group = (
    name: string,
    exe: string,
    publisher: string | null,
    /** Megabytes of each process. */
    ram: number[],
    more: { kind?: ProcessKind; cpu?: number; startup?: string; windowed?: boolean; hung?: boolean; leftover?: boolean } = {},
  ): ProcessGroup => ({
    id: exe,
    name,
    exe,
    path: `C:\\Program Files\\${name}\\${exe}`,
    publisher,
    kind: more.kind ?? "app",
    windowed: more.windowed ?? true,
    ram: 0,
    cpu_pct: 0,
    startup: more.startup ? { hive: "HKCU", list: "run", name: more.startup, command: "", enabled: true } : null,
    processes: ram.map((mb, i) => ({
      pid: (pid += 4),
      started: now - 3_600_000 * (3 + i),
      ram: mb * 1024 ** 2,
      cpu_pct: i === 0 ? (more.cpu ?? 0) : 0,
      hung: i === 0 && !!more.hung,
      leftover: !!more.leftover,
    })),
  });
  return [
    group("Google Chrome", "chrome.exe", "Google LLC", [420, 310, 240, 180, 95, 60, 41, 22], { cpu: 3 }),
    group("Cursor", "Cursor.exe", "Anysphere", [510, 380, 220, 90], { cpu: 1 }),
    group("Photo Editor", "photoeditor.exe", "Demo Software", [620], { hung: true }),
    group("Discord", "Discord.exe", "Discord Inc.", [210, 120, 48, 30], { startup: "Discord" }),
    group("Steam", "steam.exe", "Valve Corporation", [142, 96], { startup: "Steam", windowed: false }),
    group("Telegram Desktop", "Telegram.exe", "Telegram FZ-LLC", [186]),
    group("Notepad", "notepad.exe", "Microsoft Corporation", [38]),
    group("Node.js JavaScript Runtime", "node.exe", "OpenJS Foundation", [96], { leftover: true, windowed: false }),
    group("Console Window Host", "conhost.exe", "Microsoft Corporation", [7], { leftover: true, windowed: false }),
    group("Desktop Window Manager", "dwm.exe", "Microsoft Corporation", [312], { kind: "system", cpu: 2 }),
    group("Windows Explorer", "explorer.exe", "Microsoft Corporation", [177], { kind: "explorer" }),
    group("Host Process for Windows Services", "svchost.exe", "Microsoft Corporation", [120, 64, 40, 31, 18, 12], { kind: "system" }),
  ];
}

export function mockApi(): Api {
  const snap = structuredClone(raw) as unknown as Snapshot;
  let lastId = 0;
  const present = new Set(["7zip.7zip", "git.git", "valve.steam"]);
  let saved: { name: string; tweaks: string[]; apps: string[]; dns: ProfileDns | null; startup_off: string[] } | null = null;
  // The browser preview shows more when asked: the banners with ?update and ?drift,
  // a run with administrator rights with ?rights, a page with ?place=processes.
  const ask = new URLSearchParams(window.location.search);
  if (ask.has("drift")) snap.drifted = snap.tweaks.filter((t) => t.risk === "safe").slice(0, 3).map((t) => t.id);
  const startup: StartupItem[] = [
    { hive: "HKCU", list: "run", name: "Steam", command: '"C:\\Program Files (x86)\\Steam\\steam.exe" -silent', enabled: true },
    { hive: "HKCU", list: "run", name: "Discord", command: "C:\\Users\\demo\\AppData\\Local\\Discord\\Update.exe --processStart Discord.exe", enabled: true },
    { hive: "HKCU", list: "run", name: "OneDrive", command: '"C:\\Users\\demo\\AppData\\Local\\Microsoft\\OneDrive\\OneDrive.exe" /background', enabled: false },
    { hive: "HKLM", list: "run", name: "RtkAudUService", command: "C:\\Windows\\System32\\RtkAudUService64.exe -background", enabled: true },
    { hive: "HKLM", list: "run32", name: "Adobe Updater", command: "C:\\Program Files (x86)\\Common Files\\Adobe\\ARM\\AdobeARM.exe", enabled: true },
    { hive: "HKCU", list: "folder", name: "Ollama.lnk", command: "C:\\Users\\demo\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Startup\\Ollama.lnk", enabled: true },
  ];
  if (ask.has("rights")) snap.trial = false;
  const opened = Date.now();
  let processes = demoProcesses(opened);
  let tray = false;
  let dns: DnsChoice = "automatic";
  let encrypted = false;
  const DNS_SERVERS: Record<DnsChoice, string[] | null> = {
    automatic: null,
    cloudflare: ["1.1.1.1", "1.0.0.1"],
    quad9: ["9.9.9.9", "149.112.112.112"],
    adguard: ["94.140.14.14", "94.140.15.15"],
  };
  let found: Found[] = [
    { spot: "temp", bytes: 3_214_000_000, files: 18412 },
    { spot: "update_cache", bytes: 1_048_000_000, files: 37 },
    { spot: "delivery_optimization", bytes: 1_975_000_000, files: 0 },
    { spot: "thumbnails", bytes: 152_000_000, files: 15 },
    { spot: "crash_reports", bytes: 372_000_000, files: 13 },
    { spot: "recycle_bin", bytes: 845_000_000, files: 41 },
  ];
  /** Puts a switch from the Tools page into the demo journal. */
  const record = (tweak: string, on: boolean, changes: Change[]): Recorded => {
    const session = ++lastId;
    snap.journal.unshift({ id: session, time: Math.floor(Date.now() / 1000), reverted: false, restore_point: "trial", entries: [{ tweak, on, changes }] });
    return { outcome: { session, restore_point: "trial", applied: [tweak], failure: null }, journal: structuredClone(snap.journal) };
  };

  const plan = (wanted: Wanted): Preview => {
    const result: Preview = {
      plan: { steps: [], skipped: [] },
      summary: { changes: 0, reversible: 0, reinstallable: 0, irreversible: 0, reboot: false },
    };
    for (const [id, on] of wanted) {
      const tweak = snap.tweaks.find((t) => t.id === id);
      if (!tweak) throw new Error(`unknown tweak ${id}`);
      if (on && !tweak.supported) {
        result.plan.skipped.push(id);
        continue;
      }
      if ((tweak.state === "on") === on) continue;
      const actions = on ? tweak.action : [...tweak.action].reverse();
      const changes: Change[] = actions.map((a) => ({
        target: target(a),
        before: value(a, !on),
        after: value(a, on),
      }));
      result.plan.steps.push({ tweak: id, on, changes });
      result.summary.changes += changes.length;
      result.summary.reboot ||= tweak.reboot;
      if (on) result.summary[tweak.reversibility] += 1;
    }
    return result;
  };

  const setState = (id: string, on: boolean) => {
    const tweak = snap.tweaks.find((t) => t.id === id);
    if (tweak) tweak.state = on ? "on" : "off";
  };

  return {
    mode: "browser",
    snapshot: async () => structuredClone(snap),
    preview: async (wanted) => plan(wanted),
    apply: async (wanted) => {
      const { steps } = plan(wanted).plan;
      let session: number | null = null;
      if (steps.length > 0) {
        session = ++lastId;
        for (const step of steps) setState(step.tweak, step.on);
        // The demo invents a measurement so the journal shows what a real run looks like.
        const before = { processes: 187, ram_mb: 9480, disk_mb: 184300, ram_total_mb: 16384, disk_total_mb: 487000 };
        const after = { processes: 187 - Math.min(9, steps.length), ram_mb: 9480 - 14 * steps.length, disk_mb: 184300 - 9 * steps.length, ram_total_mb: 16384, disk_total_mb: 487000 };
        const entry: Session = { id: session, time: Math.floor(Date.now() / 1000), reverted: false, restore_point: "trial", usage_before: before, usage_after: after, entries: steps };
        snap.journal.unshift(entry);
      }
      return {
        outcome: { session, restore_point: "trial", applied: steps.map((s) => s.tweak), failure: null },
        snapshot: structuredClone(snap),
      };
    },
    revert: async (id) => {
      const session = snap.journal.find((s) => s.id === id);
      if (!session) throw new Error(`unknown journal session ${id}`);
      let restored = 0;
      if (!session.reverted) {
        for (const entry of session.entries) {
          setState(entry.tweak, !entry.on);
          for (const change of entry.changes) {
            if (typeof change.target === "object" && "startup" in change.target && "startup" in change.before) {
              const { name } = change.target.startup;
              const item = startup.find((s) => s.name === name);
              if (item) item.enabled = change.before.startup;
            }
            if ("dns" in change.before) {
              const servers = JSON.stringify(change.before.dns);
              dns = (Object.keys(DNS_SERVERS) as DnsChoice[]).find((c) => JSON.stringify(DNS_SERVERS[c]) === servers) ?? "automatic";
            }
          }
          restored += entry.changes.length;
        }
        session.reverted = true;
      }
      return { reverted: { restored, skipped: [], failed: [] }, snapshot: structuredClone(snap) };
    },
    usage: async () => ({ usage: { processes: 184 + Math.round(Math.random() * 6), ram_mb: 9400 + Math.round(Math.random() * 160), disk_mb: 184300, ram_total_mb: 16384, disk_total_mb: 487000 }, settled: false }),
    installedApps: async () => {
      await wait(400);
      return [...present];
    },
    installApps: async (ids, onProgress) => {
      const report: InstallReport = { installed: [], already_installed: [], failed: [] };
      for (const id of ids) {
        if (present.has(id.toLowerCase())) {
          onProgress({ status: "already_installed", id });
          report.already_installed.push(id);
          continue;
        }
        onProgress({ status: "started", id });
        await wait(700);
        if (id === ALWAYS_FAILS) {
          const message = "демо: цей пакет завжди падає, щоб показати помилку";
          onProgress({ status: "failed", id, message });
          report.failed.push({ id, message });
          continue;
        }
        present.add(id.toLowerCase());
        onProgress({ status: "installed", id });
        report.installed.push(id);
      }
      return report;
    },
    appUpdates: async () => {
      await wait(900);
      return [
        { name: "7-Zip 26.02 (x64)", id: "7zip.7zip", from: "26.02", to: "26.06" },
        { name: "Git", id: "Git.Git", from: "2.55.0.3", to: "2.56.1.2" },
        { name: "WinLibs (POSIX threads, UCRT runtime)", id: "BrechtSanders.WinLibs.POSIX.UCRT", from: "16.1.0-14.0.0-r3", to: "16.2.0-14.0.0-r3" },
      ];
    },
    updateApps: async (onLine) => {
      for (const line of ["(1/3) Found 7-Zip [7zip.7zip]", "(2/3) Found Git [Git.Git]", "(3/3) Found WinLibs [BrechtSanders.WinLibs.POSIX.UCRT]"]) {
        onLine(line);
        await wait(900);
      }
      return "демо: нічого не оновлено, це лише показ";
    },
    saveProfile: async (name, tweaks, apps) => {
      saved = {
        name,
        tweaks,
        apps,
        dns: dns === "automatic" ? null : { choice: dns, encrypted },
        startup_off: startup.filter((s) => !s.enabled).map((s) => s.name),
      };
      return `демо: «${name}» лишився в пам'яті сторінки`;
    },
    openProfile: async (): Promise<LoadedProfile> => {
      const danger = (id: string) => snap.tweaks.find((t) => t.id === id)?.risk === "danger";
      const profile = saved ?? {
        name: "Демо-профіль",
        tweaks: [...snap.tweaks.filter((t) => t.risk === "safe").slice(0, 6).map((t) => t.id), "smartscreen-off"],
        apps: ["Mozilla.Firefox", "VideoLAN.VLC"],
      };
      return {
        name: profile.name,
        created: Math.floor(Date.now() / 1000),
        tweaks: profile.tweaks.filter((id) => !danger(id)),
        danger: profile.tweaks.filter(danger),
        unsupported: [],
        unknown_tweaks: saved ? [] : ["from-a-newer-version"],
        apps: profile.apps,
        unknown_apps: saved ? [] : ["Some.Unknown"],
        dns: saved ? saved.dns : { choice: "cloudflare", encrypted: true },
        startup_off: saved ? saved.startup_off : ["OneDrive"],
      };
    },
    openSupport: async () => {
      window.open("https://ko-fi.com/olehvoloshyn", "_blank", "noopener");
    },
    openLink: async (uri) => {
      const listed = snap.guides.some((g) => g.step.some((s) => s.link?.uri === uri));
      if (!listed) throw new Error(`${uri} is not a link from a guide`);
    },
    startupItems: async () => {
      await wait(300);
      return structuredClone(startup);
    },
    setStartup: async (item, enabled) => {
      const found = startup.find((s) => s.name === item.name && s.hive === item.hive && s.list === item.list);
      if (!found) throw new Error(`there is no startup item ${item.name}`);
      const target: Target = { startup: { hive: item.hive, list: item.list, name: item.name } };
      const recorded = record(`startup:${item.name}`, !enabled, [{ target, before: { startup: found.enabled }, after: { startup: enabled } }]);
      found.enabled = enabled;
      return recorded;
    },
    dnsState: async () => {
      await wait(300);
      const servers = DNS_SERVERS[dns];
      return [
        {
          interface: { id: "{demo}", name: "Ethernet", description: "Realtek PCIe GbE Family Controller", families: ["v4"] },
          servers: [["v4", servers]],
          choice: dns,
          encrypted: dns !== "automatic" && encrypted,
        },
      ];
    },
    setDns: async (choice, encrypt) => {
      const target: Target = { dns: { interface: "{demo}", family: "v4" } };
      const recorded = record("dns", choice !== "automatic", [{ target, before: { dns: DNS_SERVERS[dns] }, after: { dns: DNS_SERVERS[choice] } }]);
      dns = choice;
      encrypted = encrypt;
      return recorded;
    },
    applyProfileExtras: async (profileDns, startupOff) => {
      const changes: Change[] = [];
      if (profileDns) {
        changes.push({ target: { dns: { interface: "{demo}", family: "v4" } }, before: { dns: DNS_SERVERS[dns] }, after: { dns: DNS_SERVERS[profileDns.choice] } });
        dns = profileDns.choice;
        encrypted = profileDns.encrypted;
      }
      for (const item of startup.filter((s) => s.enabled && startupOff.includes(s.name))) {
        changes.push({ target: { startup: { hive: item.hive, list: item.list, name: item.name } }, before: { startup: true }, after: { startup: false } });
        item.enabled = false;
      }
      return record("profile", true, changes);
    },
    pcHealth: async () => {
      await wait(600);
      return {
        battery: { name: "BYD L24B4PC0", design_mwh: 80000, full_mwh: 69120, cycles: 214, health_pct: 86 },
        disks: [
          { name: "KIOXIA-EXCERIA PLUS G3 SSD", kind: "ssd", bus: "NVMe", size_gb: 1863, health: "healthy", wear_pct: 4, temperature_c: 38, hours: 3120 },
          { name: "ST1000DM010-2EP102", kind: "hdd", bus: "SATA", size_gb: 931, health: "warning", wear_pct: null, temperature_c: 41, hours: 28400 },
        ],
        devices: [{ name: "PCI Data Acquisition and Signal Processing Controller", class: "", code: 28, no_driver: true }],
      };
    },
    installedPrograms: async () => {
      await wait(300);
      return [
        { root: "machine", key: "7-Zip", name: "7-Zip 26.02 (x64)", publisher: "Igor Pavlov", version: "26.02", size_kb: 5767 },
        { root: "machine", key: "{AVAST-VPN}", name: "Avast VPN", publisher: "Avast Software", version: "26.12", size_kb: 286720 },
        { root: "user", key: "Discord", name: "Discord", publisher: "Discord Inc.", version: "1.0.9200", size_kb: 412000 },
        { root: "machine", key: "Steam", name: "Steam", publisher: "Valve Corporation", version: "2.10.91.91", size_kb: null },
        { root: "machine32", key: "{WINRAR}", name: "WinRAR 7.12 (32-bit)", publisher: "win.rar GmbH", version: "7.12.0", size_kb: 7310 },
      ];
    },
    uninstallProgram: async () => {
      throw { code: "trial_only", detail: "" };
    },
    defenderState: async () => {
      await wait(300);
      return { tamper_protection: true, real_time: true };
    },
    cleanupScan: async () => {
      await wait(800);
      return structuredClone(found);
    },
    cleanupRun: async () => {
      throw { code: "trial_only", detail: "" };
    },
    makeUsb: async (_name, _tweaks, _apps, options, folder) => {
      await wait(500);
      if (!options.user.trim()) throw { code: "usb_bad_user", detail: "" };
      return folder ?? "E:\\";
    },
    about: async () => ({ version: "0.2.2", installed: true, managed: false, check_updates: true, watch_at_logon: false, cleanup_weekly: false, tray, tray_at_logon: false }),
    setCheckUpdates: async () => {},
    setWatchAtLogon: async () => {
      throw { code: "trial_only", detail: "" };
    },
    setCleanupWeekly: async () => {
      throw { code: "trial_only", detail: "" };
    },
    setTray: async (on) => {
      tray = on;
    },
    setTrayAtLogon: async () => {
      if (snap.trial) throw { code: "trial_only", detail: "" };
    },
    setLang: async () => {},
    openingPlace: async () => ask.get("place") as Place | null,
    onPlace: async () => () => {},
    processes: async () => {
      await wait(60);
      const waited = Math.floor((Date.now() - opened) / 1000);
      const groups = processes.map((group) => {
        const list = group.processes.map((p) => ({
          ...p,
          ram: Math.round(p.ram * (0.98 + Math.random() * 0.04)),
          cpu_pct: p.hung || p.leftover ? 0 : Math.max(0, (p.cpu_pct ?? 0) + (Math.random() - 0.5)),
          leftover: p.leftover && waited >= 8,
        }));
        return {
          ...group,
          startup: startup.find((s) => s.name === group.startup?.name) ?? null,
          processes: list,
          ram: list.reduce((sum, p) => sum + p.ram, 0),
          cpu_pct: list.reduce((sum, p) => sum + p.cpu_pct, 0),
        };
      });
      return structuredClone({
        groups,
        count: groups.reduce((n, g) => n + g.processes.length, 0),
        cpu_pct: 9 + Math.random() * 6,
        leftovers_in: Math.max(0, 8 - waited),
      });
    },
    endProcesses: async (ids, force) => {
      if (snap.trial) throw { code: "trial_only", detail: "" };
      await wait(force ? 200 : 900);
      // Notepad stands for a program that asks about unsaved changes, Cursor for one that is slow to close.
      const stays = processes.filter((g) => !force && (g.exe === "notepad.exe" || g.exe === "Cursor.exe")).flatMap((g) => g.processes);
      const left = ids.filter((id) => stays.some((p) => p.pid === id.pid));
      const slow = processes.find((g) => g.exe === "Cursor.exe");
      if (slow && left.some((id) => slow.processes.some((p) => p.pid === id.pid)))
        setTimeout(() => (processes = processes.filter((g) => g.exe !== slow.exe)), 1500);
      const gone = new Set(ids.filter((id) => !left.includes(id)).map((id) => id.pid));
      processes = processes
        .map((g) => ({ ...g, processes: g.processes.filter((p) => !gone.has(p.pid)) }))
        .filter((g) => g.processes.length > 0);
      return { ended: gone.size, left: left.map((id) => ({ ...id, name: slow?.processes.some((p) => p.pid === id.pid) ? "Cursor" : "Notepad", reason: "running" as const })) };
    },
    processIcon: async () => null,
    fileHolders: async () => {
      await wait(200);
      const holder = processes.find((g) => g.exe === "photoeditor.exe");
      return {
        path: "C:\\Users\\demo\\Pictures\\відпустка.psd",
        holders: (holder?.processes ?? []).map((p) => ({ pid: p.pid, started: p.started, name: holder?.name ?? "", kind: "app" })),
      };
    },
    restartExplorer: async () => {
      if (snap.trial) throw { code: "trial_only", detail: "" };
      await wait(900);
    },
    checkUpdate: async () =>
      ask.has("update") ? { version: "0.3.0", notes: "Демо: нова версія з виправленнями." } : null,
    installUpdate: async () => {
      throw { code: "update_demo", detail: "" };
    },
  };
}
