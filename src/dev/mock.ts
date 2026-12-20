// A stand-in for the engine, for previewing the interface in a browser.
// It runs on snapshot.json, which the engine generates from the real catalog
// (an engine test fails when that file is out of date). It only flips states:
// planning, journal values and rollback rules live in the Rust engine.
// Programs are never installed and profiles never reach a file here.

import type { Action, Api, Change, InstallReport, LoadedProfile, Preview, Session, Snapshot, Target, Value, Wanted } from "../api";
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

export function mockApi(): Api {
  const snap = structuredClone(raw) as unknown as Snapshot;
  let lastId = 0;
  const present = new Set(["7zip.7zip", "git.git", "valve.steam"]);
  let saved: { name: string; tweaks: string[]; apps: string[] } | null = null;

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
      saved = { name, tweaks, apps };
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
      };
    },
    openSupport: async () => {
      window.open("https://ko-fi.com/olehvoloshyn", "_blank", "noopener");
    },
    openLink: async (uri) => {
      const listed = snap.guides.some((g) => g.step.some((s) => s.link?.uri === uri));
      if (!listed) throw new Error(`${uri} is not a link from a guide`);
    },
  };
}
