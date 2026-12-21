import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowCounterClockwise,
  ArrowSquareOut,
  ArrowsClockwise,
  Briefcase,
  Broom,
  Check,
  ClockCounterClockwise,
  DownloadSimple,
  GameController,
  Heart,
  Laptop,
  MagnifyingGlass,
  Play,
  ShieldCheck,
  SlidersHorizontal,
  SquaresFour,
  Star,
  UploadSimple,
  Usb,
  UserCircle,
  Wrench,
  Warning,
  X,
  Heartbeat,
} from "@phosphor-icons/react";
import {
  connect,
  type Api,
  type Category,
  type InstallReport,
  type LoadedProfile,
  type Preview,
  type Progress,
  type Reversibility,
  type Session,
  type Snapshot,
  type Usage,
  type Step,
  type Target,
  type Tweak,
  type Upgrade,
  type UpdateInfo,
  type UsbOptions,
  type Value,
  type Wanted,
} from "./api";
import Tools from "./Tools";
import Health from "./Health";
import { version } from "../package.json";
import { CUSTOM_PRESET, TABS } from "./data";
import {
  I18nProvider,
  initialLang,
  makeI18n,
  rememberLang,
  useI18n,
  type I18n,
  type Lang,
} from "./i18n";
import {
  AppIcon,
  Mark,
  Modal,
  RevBadge,
  SkewButton,
  Toast,
  Toggle,
  WindowButtons,
} from "./ui";

type Page = "settings" | "apps" | "profiles" | "tools" | "health" | "journal";

type AppStatus = "waiting" | Progress["status"];

/** One run of the installer, kept on screen until the user closes it. */
interface InstallRun {
  ids: string[];
  status: Record<string, AppStatus>;
  messages: Record<string, string>;
  done: boolean;
}

const PAGES: Page[] = ["settings", "apps", "profiles", "tools", "health", "journal"];
/** Shown in place of a page's name when the window is too narrow for all five. */
const PAGE_ICONS: Record<Page, typeof Wrench> = {
  settings: SlidersHorizontal,
  apps: SquaresFour,
  profiles: UserCircle,
  tools: Wrench,
  health: Heartbeat,
  journal: ClockCounterClockwise,
};
const LANGS: { id: Lang; label: string }[] = [
  { id: "uk", label: "Укр" },
  { id: "en", label: "Eng" },
];

/**
 * A set's own banner, by set id: any picture dropped into src/assets/presets
 * (gamer.png, work.webp, custom.jpg, ...). A set without one shows its glyph.
 */
const PRESET_ART = Object.fromEntries(
  Object.entries(
    import.meta.glob<string>("./assets/presets/*.{png,webp,jpg}", {
      eager: true,
      query: "?url",
      import: "default",
    }),
  ).map(([path, url]) => [
    path.slice(path.lastIndexOf("/") + 1).replace(/\.\w+$/, ""),
    url,
  ]),
);
const PRESET_GLYPH: Record<string, typeof Broom> = {
  minimal: Broom,
  work: Briefcase,
  gamer: GameController,
  lowend: Laptop,
  [CUSTOM_PRESET]: SlidersHorizontal,
};

/** The "update everything" dialog, from asking winget to its last words. */
type UpdateRun =
  | { phase: "loading" }
  | { phase: "list"; items: Upgrade[] }
  | { phase: "running"; count: number; line: string }
  | { phase: "done"; message: string }
  | { phase: "failed"; error: unknown };

function groupBy<T>(items: T[], key: (item: T) => string) {
  const groups = new Map<string, T[]>();
  for (const item of items)
    groups.set(key(item), [...(groups.get(key(item)) ?? []), item]);
  return [...groups];
}

/** The power plans every Windows knows by id. */
const POWER_PLANS: Record<
  string,
  "plan.balanced" | "plan.high" | "plan.saver"
> = {
  "381b4222-f694-41f0-9685-ff5bb260df2e": "plan.balanced",
  "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c": "plan.high",
  "a1841308-3541-4fab-bc81-f71556f20b4a": "plan.saver",
};

function targetText(t: I18n["t"], target: Target) {
  if (target === "power_plan") return t("target.powerPlan");
  if ("registry" in target) {
    const { hive, key, name } = target.registry;
    return `${hive}\\${key}\\${name || t("target.default")}`;
  }
  if ("registry_key" in target)
    return t("target.key", {
      path: `${target.registry_key.hive}\\${target.registry_key.key}`,
    });
  if ("service" in target)
    return t("target.service", { name: target.service.name });
  if ("task" in target) return t("target.task", { name: target.task.path });
  if ("program" in target)
    return t("target.program", { name: target.program.id });
  if ("startup" in target)
    return t("target.startup", { name: target.startup.name });
  if ("dns" in target)
    return t("target.dns", { family: target.dns.family === "v4" ? "IPv4" : "IPv6" });
  if ("doh" in target) return t("target.doh", { server: target.doh.server });
  return t(target.appx.image ? "target.appxImage" : "target.appx", {
    name: target.appx.package,
  });
}

function valueText(t: I18n["t"], value: Value) {
  if ("reg" in value) {
    if (value.reg === null) return t("value.none");
    return "dword" in value.reg
      ? String(value.reg.dword)
      : `"${value.reg.string}"`;
  }
  if ("key" in value) return value.key ? t("value.exists") : t("value.none");
  if ("service" in value)
    return value.service === null
      ? t("value.none")
      : t(`start.${value.service}`);
  if ("task" in value)
    return value.task === null
      ? t("value.none")
      : t(value.task ? "value.enabled" : "value.disabled");
  if ("power_plan" in value)
    return value.power_plan in POWER_PLANS
      ? t(POWER_PLANS[value.power_plan])
      : value.power_plan;
  if ("program" in value)
    return value.program ? t("value.installed") : t("value.removed");
  if ("startup" in value)
    return t(value.startup ? "value.enabled" : "value.disabled");
  if ("dns" in value)
    return value.dns === null ? t("value.dhcp") : value.dns.join(", ");
  if ("doh" in value)
    return value.doh === null
      ? t("value.none")
      : t(value.doh.auto_upgrade ? "value.encrypted" : "value.notEncrypted");
  return value.appx ? t("value.installed") : t("value.removed");
}

/** The end state of every program, taken from the installer's report. */
function finalStatus(
  report: InstallReport,
): Pick<InstallRun, "status" | "messages"> {
  const status: Record<string, AppStatus> = {};
  const messages: Record<string, string> = {};
  for (const id of report.installed) status[id] = "installed";
  for (const id of report.already_installed) status[id] = "already_installed";
  for (const { id, message } of report.failed) {
    status[id] = "failed";
    messages[id] = message;
  }
  return { status, messages };
}

/**
 * `onInstall` is given when this copy runs without being installed, `onElevate`
 * when it can start again as administrator to leave trial mode.
 */
export default function App({
  onInstall,
  onElevate,
  journalProblem,
}: {
  onInstall?: () => void;
  onElevate?: () => Promise<void>;
  journalProblem?: string | null;
}) {
  const [lang, setLang] = useState<Lang>(initialLang);
  const i18n = useMemo(() => makeI18n(lang), [lang]);
  const { t, loc, why } = i18n;
  const [api, setApi] = useState<Api | null>(null);
  const [snap, setSnap] = useState<Snapshot | null>(null);
  /** What the computer is using right now, asked every few seconds. */
  const [usage, setUsage] = useState<Usage | null>(null);
  const [fatal, setFatal] = useState<unknown>(null);
  const [page, setPage] = useState<Page>("settings");
  const [tab, setTab] = useState<Category>("junk");
  const [query, setQuery] = useState("");
  const [preset, setPreset] = useState<string>(CUSTOM_PRESET);
  /** What the user asked for, where it differs from what the system has now. */
  const [choice, setChoice] = useState(() => new Map<string, boolean>());
  const [preview, setPreview] = useState<Preview | null>(null);
  const [review, setReview] = useState(false);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState<Tweak | null>(null);
  /** Programs picked for installation, by winget id. */
  const [apps, setApps] = useState(() => new Set<string>());
  /** Lowercase winget ids of what is installed. `null` until winget has answered. */
  const [installed, setInstalled] = useState<Set<string> | null>(null);
  const [installedError, setInstalledError] = useState<unknown>(null);
  const [appQuery, setAppQuery] = useState("");
  const [installConfirm, setInstallConfirm] = useState(false);
  const [install, setInstall] = useState<InstallRun | null>(null);
  const [updates, setUpdates] = useState<UpdateRun | null>(null);
  const [profileName, setProfileName] = useState(() =>
    makeI18n(initialLang()).t("profiles.defaultName"),
  );
  const [loaded, setLoaded] = useState<LoadedProfile | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const toastTimer = useRef<number | undefined>(undefined);
  /** A newer CHYSTO on GitHub, until the user closes the bar. */
  const [newer, setNewer] = useState<UpdateInfo | null>(null);
  /** Why the last try to update failed: it stays in the banner until the next try. */
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [updating, setUpdating] = useState(false);
  /** The watch's bar, until applied again or closed. */
  const [driftClosed, setDriftClosed] = useState(false);
  const [usb, setUsb] = useState<UsbOptions | null>(null);
  const [usbBusy, setUsbBusy] = useState(false);
  /** The folder that already holds an answer file, while asking to replace it. */
  const [usbReplace, setUsbReplace] = useState<string | null>(null);

  useEffect(() => rememberLang(lang), [lang]);

  const say = (text: string) => {
    window.clearTimeout(toastTimer.current);
    setToast(text);
    toastTimer.current = window.setTimeout(() => setToast(null), 3200);
  };

  // Winget takes about a second, so the rest of the window does not wait for it.
  const refreshInstalled = (from: Api) =>
    from
      .installedApps()
      .then((ids) => {
        setInstalled(new Set(ids));
        setInstalledError(null);
      })
      .catch((error) => setInstalledError(error));

  useEffect(() => {
    connect()
      .then(async (connected) => {
        setApi(connected);
        setSnap(await connected.snapshot());
        void refreshInstalled(connected);
        connected.checkUpdate().then(setNewer, () => {});
      })
      .catch((error) => setFatal(error));
  }, []);

  // The live gauge. It also learns when a run got its measurement after a restart.
  useEffect(() => {
    if (!api) return;
    let stopped = false;
    const ask = () =>
      api.usage().then(
        async (gauge) => {
          if (stopped) return;
          setUsage(gauge.usage);
          if (gauge.settled) setSnap(await api.snapshot());
        },
        () => {},
      );
    void ask();
    const timer = setInterval(ask, 5000);
    return () => {
      stopped = true;
      clearInterval(timer);
    };
  }, [api]);

  const tweaks = snap?.tweaks ?? [];
  const byId = useMemo(() => new Map(tweaks.map((x) => [x.id, x])), [tweaks]);

  /** The choices that still need a write, in catalog order. */
  const wanted = useMemo<Wanted>(
    () =>
      tweaks.flatMap((x): Wanted => {
        const on = choice.get(x.id);
        if (on === undefined || (on ? x.state === "on" : x.state === "off"))
          return [];
        return [[x.id, on]];
      }),
    [tweaks, choice],
  );
  const wantedIds = useMemo(() => new Set(wanted.map(([id]) => id)), [wanted]);

  // The dry run: ask the engine for the exact writes behind the current choices.
  useEffect(() => {
    if (!api || wanted.length === 0) {
      setPreview(null);
      return;
    }
    let stale = false;
    api
      .preview(wanted)
      .then((result) => !stale && setPreview(result))
      .catch((error) => !stale && say(t("plan.failed", { error: why(error) })));
    return () => {
      stale = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api, wanted]);

  const isOn = (x: Tweak) => choice.get(x.id) ?? x.state === "on";

  const setTweak = (x: Tweak, on: boolean) => {
    setChoice((prev) => {
      const next = new Map(prev);
      // Choosing what the system already has is no choice at all.
      if (on ? x.state === "on" : x.state === "off") next.delete(x.id);
      else next.set(x.id, on);
      return next;
    });
    setPreset(CUSTOM_PRESET);
  };

  const requestTweak = (x: Tweak, on: boolean) => {
    if (on && x.risk === "danger") setConfirm(x);
    else setTweak(x, on);
  };

  // A preset turns its tweaks on and leaves everything else as the system has it.
  const choosePreset = (id: string) => {
    setPreset(id);
    const found = snap?.presets.find((p) => p.id === id);
    if (found)
      setChoice(
        new Map(
          found.tweaks
            .filter((x) => byId.get(x)?.supported)
            .map((x) => [x, true]),
        ),
      );
  };

  const reset = () => {
    setChoice(new Map());
    setPreset(CUSTOM_PRESET);
  };

  const titleOf = (id: string) => {
    const found = byId.get(id);
    if (found) return loc(found.title);
    // Switches made on the Tools page share the journal with tweaks.
    if (id.startsWith("startup:"))
      return t("journal.startupEntry", { name: id.slice(8).replace(/\.lnk$/i, "") });
    if (id === "dns") return t("journal.dnsEntry");
    return id;
  };
  /** A journal entry as one line: a startup switch says which way it went. */
  const entryTitle = (entry: Step) =>
    entry.tweak.startsWith("startup:")
      ? t(entry.on ? "journal.startupOff" : "journal.startupOn", { name: entry.tweak.slice(8).replace(/\.lnk$/i, "") })
      : titleOf(entry.tweak);

  // The watch: put back what Windows turned back, as one more run in the journal.
  const reapply = async () => {
    if (!api || !snap) return;
    setBusy(true);
    try {
      const result = await api.apply(snap.drifted.map((id): [string, boolean] => [id, true]));
      setSnap(result.snapshot);
      say(
        result.outcome.failure
          ? t("apply.stopped", { title: titleOf(result.outcome.failure.tweak), message: result.outcome.failure.message, n: result.outcome.applied.length })
          : t("drift.done", { n: result.outcome.applied.length }),
      );
    } catch (error) {
      say(t("apply.failed", { error: why(error) }));
    } finally {
      setBusy(false);
    }
  };

  const installUpdate = async () => {
    if (!api) return;
    setUpdating(true);
    setUpdateError(null);
    try {
      await api.installUpdate();
    } catch (error) {
      setUpdateError(t("update.failed", { error: why(error) }));
    } finally {
      setUpdating(false);
    }
  };

  // The clean-install drive carries the same profile "Save profile" would write.
  const makeUsb = async (folder: string | null, replace: boolean) => {
    if (!api || !snap || !usb) return;
    setUsbBusy(true);
    setUsbReplace(null);
    const name = profileName.trim() || t("profiles.defaultName");
    const tweakIds = tweaks.filter(isOn).map((x) => x.id);
    const appIds = snap.apps.filter((a) => apps.has(a.id) || isInstalled(a.id)).map((a) => a.id);
    try {
      const path = await api.makeUsb(name, tweakIds, appIds, usb, folder, replace);
      if (path) {
        setUsb(null);
        say(t("usb.done", { path }));
      }
    } catch (error) {
      const code = typeof error === "object" && error && "code" in error ? String((error as { code: unknown }).code) : "";
      if (code === "usb_exists") setUsbReplace(String((error as { detail?: unknown }).detail ?? ""));
      else say(t("usb.failed", { error: why(error) }));
    } finally {
      setUsbBusy(false);
    }
  };

  const apply = async () => {
    if (!api || !snap) return;
    setBusy(true);
    try {
      const result = await api.apply(wanted);
      setSnap(result.snapshot);
      const { failure, applied } = result.outcome;
      if (failure) {
        say(
          t("apply.stopped", {
            title: titleOf(failure.tweak),
            message: failure.message,
            n: applied.length,
          }),
        );
      } else {
        reset();
        setReview(false);
        if (snap.trial) say(t("apply.trialDone", { n: applied.length }));
        else
          say(t(preview?.summary.reboot ? "apply.doneReboot" : "apply.done"));
      }
    } catch (error) {
      say(t("apply.failed", { error: why(error) }));
    } finally {
      setBusy(false);
    }
  };

  const revert = async (session: Session) => {
    if (!api) return;
    try {
      const result = await api.revert(session.id);
      setSnap(result.snapshot);
      reset();
      const { restored, skipped, failed } = result.reverted;
      say(
        failed.length
          ? t("journal.revertPartly", { n: restored, failed: failed.length, error: failed[0].message })
          : skipped.length
            ? t("journal.revertSkipped", { n: restored, skipped: skipped.length })
            : t("journal.revertDone", { n: restored }),
      );
    } catch (error) {
      say(t("journal.revertFailed", { error: why(error) }));
    }
  };

  const toggleApp = (id: string) =>
    setApps((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const isInstalled = (id: string) => installed?.has(id.toLowerCase()) ?? false;

  const startInstall = async () => {
    if (!api || !snap) return;
    const ids = snap.apps.filter((a) => apps.has(a.id)).map((a) => a.id);
    setInstallConfirm(false);
    setInstall({
      ids,
      status: Object.fromEntries(ids.map((id) => [id, "waiting"])),
      messages: {},
      done: false,
    });
    try {
      const report = await api.installApps(ids, (p) =>
        setInstall((prev) =>
          prev && !prev.done
            ? {
                ...prev,
                status: { ...prev.status, [p.id]: p.status },
                messages:
                  p.status === "failed"
                    ? { ...prev.messages, [p.id]: p.message }
                    : prev.messages,
              }
            : prev,
        ),
      );
      // The report is the final word: a progress message may still be on its way.
      setInstall({ ids, ...finalStatus(report), done: true });
      // What failed stays picked, so it can be tried again.
      setApps(new Set(report.failed.map((f) => f.id)));
      void refreshInstalled(api);
    } catch (error) {
      setInstall(null);
      say(t("install.failed", { error: why(error) }));
    }
  };

  const saveProfile = async () => {
    if (!api || !snap) return;
    const name = profileName.trim() || t("profiles.defaultName");
    const tweakIds = tweaks.filter(isOn).map((x) => x.id);
    const appIds = snap.apps
      .filter((a) => apps.has(a.id) || isInstalled(a.id))
      .map((a) => a.id);
    try {
      const path = await api.saveProfile(name, tweakIds, appIds);
      if (path) say(t("profiles.savedToast", { path }));
    } catch (error) {
      say(t("profiles.saveFailed", { error: why(error) }));
    }
  };

  const openProfile = async () => {
    if (!api) return;
    try {
      const profile = await api.openProfile();
      if (profile) setLoaded(profile);
    } catch (error) {
      say(t("profiles.openFailed", { error: why(error) }));
    }
  };

  // Puts a profile's settings and programs into the selection: nothing is
  // applied or installed yet. Its DNS and startup items are set at once,
  // through the journal, since they have no switches on the settings page.
  const takeProfile = (profile: LoadedProfile) => {
    if (api && (profile.dns || profile.startup_off.length > 0)) {
      api.applyProfileExtras(profile.dns, profile.startup_off).then(
        (recorded) => {
          setSnap((now) => now && { ...now, journal: recorded.journal });
          if (recorded.outcome.session !== null) say(t("profiles.extrasApplied"));
        },
        (error) => say(t("profiles.extrasFailed", { error: why(error) })),
      );
    }
    setChoice(new Map(profile.tweaks.map((id) => [id, true])));
    const missing = profile.apps.filter((id) => !isInstalled(id));
    setApps(new Set(missing));
    setPreset(CUSTOM_PRESET);
    setLoaded(null);
    setPage("settings");
    say(
      missing.length > 0
        ? t("profiles.takenApps", {
            name: profile.name,
            apps: t("profiles.appsWaiting", { n: missing.length }),
          })
        : t("profiles.taken", { name: profile.name }),
    );
  };

  // Search looks through both languages, so "defender" finds it in either one.
  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    return q
      ? tweaks.filter((x) =>
          (x.title.uk + x.title.en + x.description.uk + x.description.en)
            .toLowerCase()
            .includes(q),
        )
      : tweaks.filter((x) => x.category === tab);
  }, [tweaks, query, tab]);

  // Walkthroughs live in the expert tab and can be found by search like tweaks.
  const shownGuides = useMemo(() => {
    const guides = snap?.guides ?? [];
    const q = query.trim().toLowerCase();
    if (!q) return tab === "expert" ? guides : [];
    return guides.filter((g) =>
      [g.title, g.summary, ...g.step.map((s) => s.text)]
        .map((text) => text.uk + text.en)
        .join("")
        .toLowerCase()
        .includes(q),
    );
  }, [snap, query, tab]);

  if (fatal) {
    return (
      <div
        data-tauri-drag-region
        className="relative flex h-full flex-col items-center justify-center gap-4 px-8 text-center"
      >
        {"__TAURI_INTERNALS__" in window && <WindowButtons />}
        <Mark className="pointer-events-none h-16 w-16 text-danger" />
        <p className="max-w-[520px] text-[14px] text-mute">{why(fatal)}</p>
      </div>
    );
  }
  if (!api || !snap) {
    return (
      <div
        data-tauri-drag-region
        className="relative flex h-full flex-col items-center justify-center gap-4"
      >
        {"__TAURI_INTERNALS__" in window && <WindowButtons />}
        <Mark className="pointer-events-none h-16 w-16 animate-pulse text-lime" />
        <p className="pointer-events-none text-[14px] text-mute">
          {t("app.loading")}
        </p>
      </div>
    );
  }

  const steps = preview?.plan.steps ?? [];
  const summary = preview?.summary;
  const turnOn = steps.filter((s) => s.on);
  const turnOff = steps.filter((s) => !s.on);
  const skipped = preview?.plan.skipped ?? [];
  const onCount = tweaks.filter((x) => x.state === "on").length;
  const activePreset = snap.presets.find((p) => p.id === preset);
  const modeLabel = t(
    api.mode === "browser"
      ? "mode.browser"
      : snap.trial
        ? "mode.trial"
        : "mode.windows",
  );
  const recommended =
    snap.recommended &&
    snap.presets.find((p) => p.id === snap.recommended!.preset);
  const gpu = snap.hardware?.gpus[0];
  const hardwareParts = snap.hardware
    ? [
        snap.hardware.cpu,
        gpu &&
          (gpu.memory_gb
            ? t("hw.gpuMemory", { name: gpu.name, n: gpu.memory_gb })
            : gpu.name),
        snap.hardware.ram_gb > 0 && t("hw.ram", { n: snap.hardware.ram_gb }),
        snap.hardware.laptop && t("hw.laptop"),
      ].filter((part): part is string => Boolean(part))
    : [];
  const openLink = (uri: string) => {
    if (api.mode === "browser") say(t("guides.demo"));
    else
      api
        .openLink(uri)
        .catch((error) => say(t("guides.openFailed", { error: why(error) })));
  };
  const appName = (id: string) =>
    snap.apps.find((a) => a.id === id)?.name ?? id;
  const picked = snap.apps.filter((a) => apps.has(a.id));
  const installedHere = snap.apps.filter((a) => isInstalled(a.id)).length;
  const savedAppList = snap.apps.filter(
    (a) => apps.has(a.id) || isInstalled(a.id),
  );
  const savedApps = savedAppList.length;
  const savedAppNames = savedAppList.map((a) => a.name);
  const shownApps = (() => {
    const q = appQuery.trim().toLowerCase();
    return q
      ? snap.apps.filter((a) =>
          `${a.name} ${a.note.uk} ${a.note.en} ${a.id}`
            .toLowerCase()
            .includes(q),
        )
      : snap.apps;
  })();
  const installing = install !== null && !install.done;

  const openUpdates = () => {
    if (!api) return;
    setUpdates({ phase: "loading" });
    api.appUpdates().then(
      (items) => setUpdates((now) => (now?.phase === "loading" ? { phase: "list", items } : now)),
      (error) => setUpdates((now) => (now?.phase === "loading" ? { phase: "failed", error } : now)),
    );
  };
  const runUpdates = (items: Upgrade[]) => {
    if (!api) return;
    setUpdates({ phase: "running", count: items.length, line: "" });
    api
      .updateApps((line) => setUpdates((now) => (now?.phase === "running" ? { ...now, line } : now)))
      .then(
        (message) => setUpdates({ phase: "done", message }),
        (error) => setUpdates({ phase: "failed", error }),
      )
      .finally(() => void refreshInstalled(api));
  };
  const updatingApps = updates?.phase === "running";
  const onApps = page === "apps";

  const status = onApps
    ? picked.length === 0
      ? {
          title: t("status.noApps"),
          sub: installed
            ? t("status.installedCount", {
                here: installedHere,
                total: snap.apps.length,
              })
            : installedError
              ? t("status.listFailed")
              : t("status.listLoading"),
        }
      : {
          title: t("status.readyInstall"),
          sub: `${t("profiles.apps", { n: picked.length })} · ${t("status.viaWinget")}`,
        }
    : wanted.length === 0
      ? {
          title: t("status.noChanges"),
          sub: t("status.onOf", { on: onCount, n: tweaks.length }),
        }
      : {
          title: t("status.readyApply"),
          sub: [
            t("preset.count", { n: steps.length }),
            summary && t("status.systemWrites", { n: summary.changes }),
            summary?.reinstallable &&
              t("status.reinstall", { n: summary.reinstallable }),
            summary?.irreversible &&
              t("status.noRollback", { n: summary.irreversible }),
          ]
            .filter(Boolean)
            .join(" · "),
        };

  return (
    <I18nProvider value={i18n}>
      <div className="flex h-full flex-col">
        <header
          data-tauri-drag-region
          className={`header relative flex h-16 shrink-0 items-center gap-8 pl-8 ${api.mode === "browser" ? "pr-8" : "pr-[164px]"}`}
        >
          <div
            data-tauri-drag-region
            className="flex items-center gap-2.5 text-lime"
          >
            <Mark className="pointer-events-none h-8 w-8" />
            <span
              data-tauri-drag-region
              className="header-wide display text-[22px] text-fg"
            >
              Chysto
            </span>
          </div>
          <nav
            className="flex items-center gap-1.5"
            aria-label={t("nav.label")}
          >
            {PAGES.map((id) => {
              const Icon = PAGE_ICONS[id];
              return (
              <button
                key={id}
                type="button"
                onClick={() => setPage(id)}
                aria-current={page === id ? "page" : undefined}
                aria-label={t(`page.${id}`)}
                title={t(`page.${id}`)}
                className={`nav-tab skew h-9 px-4 transition-colors ${
                  page === id
                    ? "bg-lime text-onlime"
                    : "text-mute hover:text-fg"
                }`}
              >
                <span className="unskew display flex items-center text-[15px]">
                  <Icon size={19} weight="bold" className="nav-icon" />
                  <span className="nav-label">{t(`page.${id}`)}</span>
                  {id === "journal" && snap.journal.length > 0 && (
                    <span className="ml-1.5 opacity-60">
                      {snap.journal.length}
                    </span>
                  )}
                  {id === "apps" && apps.size > 0 && (
                    <span className="ml-1.5 opacity-60">{apps.size}</span>
                  )}
                </span>
              </button>
              );
            })}
          </nav>
          <div className="ml-auto flex items-center gap-5">
            <div
              className="flex items-center gap-1"
              role="group"
              aria-label={t("lang.label")}
            >
              {LANGS.map((l) => (
                <button
                  key={l.id}
                  type="button"
                  onClick={() => setLang(l.id)}
                  aria-pressed={lang === l.id}
                  className={`display h-9 px-1.5 text-[12px] transition-colors ${
                    lang === l.id ? "text-lime" : "text-mute hover:text-fg"
                  }`}
                >
                  {l.label}
                </button>
              ))}
            </div>
            <button
              type="button"
              onClick={() => api?.openSupport().catch((error) => say(why(error)))}
              className="skew h-9 border border-lime/50 px-4 text-lime transition-colors hover:bg-lime hover:text-onlime"
            >
              <span className="unskew display inline-flex items-center gap-2 text-[13px]">
                <Heart size={16} weight="fill" /> <span className="header-wide">{t("support.button")}</span>
              </span>
            </button>
          </div>
          {api.mode !== "browser" && <WindowButtons />}
        </header>

        {newer && (
          <div className="flex shrink-0 items-center gap-4 bg-lime px-8 py-2.5 text-onlime">
            <ArrowsClockwise size={18} weight="bold" />
            <span className="display text-[14px]">{t("update.available", { version: newer.version })}</span>
            {updateError ? (
              <span className="flex min-w-0 flex-1 items-center gap-2 text-[13px] font-medium" role="alert" title={updateError}>
                <Warning size={16} weight="fill" className="shrink-0" />
                <span className="truncate">{updateError}</span>
              </span>
            ) : newer.notes && (
              <span className="min-w-0 flex-1 truncate text-[13px] opacity-75" title={newer.notes}>
                {newer.notes.split("\n").find((line) => line.trim() && !line.startsWith("#"))}
              </span>
            )}
            <button
              type="button"
              onClick={() => void installUpdate()}
              disabled={updating}
              className="skew ml-auto h-8 bg-ink px-4 text-fg transition hover:brightness-125 disabled:opacity-50"
            >
              <span className="unskew display inline-flex text-[13px]">
                {t(updating ? "update.working" : "update.install")}
              </span>
            </button>
            <button type="button" aria-label={t("common.close")} onClick={() => { setNewer(null); setUpdateError(null); }} className="opacity-70 hover:opacity-100">
              <X size={18} weight="bold" />
            </button>
          </div>
        )}
        {snap.drifted.length > 0 && !driftClosed && (
          <div className="flex shrink-0 items-center gap-4 border-b border-warn/40 bg-warn/10 px-8 py-2.5">
            <Warning size={18} weight="fill" className="shrink-0 text-warn" />
            <span className="min-w-0 flex-1 truncate text-[13px]">
              <span className="font-medium text-warn">{t("drift.title", { n: snap.drifted.length })}</span>{" "}
              <span className="text-mute">{snap.drifted.map(titleOf).join(", ")}</span>
            </span>
            <SkewButton onClick={() => void reapply()} disabled={busy}>
              {t("drift.apply")}
            </SkewButton>
            <button type="button" aria-label={t("common.close")} onClick={() => setDriftClosed(true)} className="text-mute hover:text-fg">
              <X size={18} weight="bold" />
            </button>
          </div>
        )}

        {page === "settings" && (
          <div className="flex h-12 shrink-0 items-center gap-7 border-b border-line px-8">
            {TABS.map((id) => {
              const active = !query && tab === id;
              const tone =
                id === "expert"
                  ? "border-danger text-danger"
                  : "border-lime text-fg";
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => {
                    setTab(id);
                    setQuery("");
                  }}
                  className={`h-12 border-b-2 text-[14px] font-medium transition-colors ${
                    active ? tone : "border-transparent text-mute hover:text-fg"
                  }`}
                >
                  {t(`tab.${id}`)}
                  <span className="ml-1.5 text-[12px] font-normal opacity-50">
                    {tweaks.filter((x) => x.category === id).length}
                  </span>
                </button>
              );
            })}
            <label className="field skew ml-auto h-8 w-64 px-3">
              <span className="unskew flex h-full items-center gap-2">
                <MagnifyingGlass size={16} />
                <input
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder={t("search.tweaks")}
                  className="w-full bg-transparent text-[13px] text-fg placeholder:text-mute"
                />
              </span>
            </label>
          </div>
        )}
        {page !== "settings" && <div className="h-px shrink-0 bg-line" />}

        <main className="flex min-h-0 flex-1">
          {page === "settings" && (
            <>
              <section className="scroll-area flex-1 px-8 py-7">
                {query ? (
                  <h1 className="display mb-6 text-[26px]">
                    {t("search.found", {
                      n: shown.length + shownGuides.length,
                    })}
                  </h1>
                ) : tab === "expert" ? (
                  <div className="mb-7 flex gap-4 border border-danger/40 bg-danger/5 p-5">
                    <Warning
                      size={28}
                      className="shrink-0 text-danger"
                      weight="fill"
                    />
                    <div>
                      <h1 className="display text-[22px] text-danger">
                        {t("expert.title")}
                      </h1>
                      <p className="mt-1 max-w-[640px] text-[13px] leading-relaxed text-mute">
                        {t("expert.body")}
                      </p>
                    </div>
                  </div>
                ) : (
                  <>
                    <div className="mb-5 flex flex-wrap items-center gap-x-4 gap-y-2">
                      <h1 className="display text-[26px]">{t("sets.title")}</h1>
                      <div className="flex gap-1.5">
                        <span className="bg-panel px-2.5 py-1 text-[12px] text-mute">
                          {t("sets.build", {
                            edition: t(`edition.${snap.edition}`),
                            build: snap.build,
                          })}
                        </span>
                        <span className="bg-panel px-2.5 py-1 text-[12px] text-mute">
                          {t("sets.onCount", {
                            on: onCount,
                            total: tweaks.length,
                          })}
                        </span>
                      </div>
                    </div>
                    {hardwareParts.length > 0 && (
                      <p className="mb-5 text-[13px] leading-relaxed text-mute">
                        <span className="text-fg">{t("hw.label")}</span>{" "}
                        {hardwareParts.join(" · ")}.
                        {recommended && (
                          <>
                            {" "}
                            {t("hw.recommend")}{" "}
                            <span className="text-lime">
                              {t("common.quote", {
                                text: loc(recommended.title),
                              })}
                            </span>
                            : {t(`reason.${snap.recommended!.reason}`)}.
                          </>
                        )}
                      </p>
                    )}
                    <div className="mb-8 grid grid-cols-5 gap-2 px-2">
                      {[
                        ...snap.presets.map((p) => ({
                          id: p.id,
                          label: loc(p.title),
                          count: p.tweaks.length,
                        })),
                        {
                          id: CUSTOM_PRESET,
                          label: t("preset.custom"),
                          count: null,
                        },
                      ].map((p) => {
                        const active = preset === p.id;
                        const art = PRESET_ART[p.id];
                        const Glyph = PRESET_GLYPH[p.id];
                        // A card with its own banner keeps the picture readable when
                        // chosen: a lime frame instead of a lime fill.
                        const filled = active && !art;
                        return (
                          <button
                            key={p.id}
                            type="button"
                            onClick={() => choosePreset(p.id)}
                            aria-pressed={active}
                            className={`group skew relative h-[88px] overflow-hidden text-left transition-colors min-[1500px]:h-[104px] ${
                              filled
                                ? "bg-lime text-onlime"
                                : art
                                  ? "bg-panel text-fg"
                                  : "bg-panel text-fg hover:bg-raised"
                            }`}
                          >
                            {art ? (
                              <>
                                <span className="unskew absolute -inset-x-4 inset-y-0">
                                  <img
                                    src={art}
                                    alt=""
                                    draggable={false}
                                    className={`preset-art absolute right-0 top-1/2 h-[118%] w-auto max-w-none -translate-y-1/2 transition-opacity ${
                                      active
                                        ? "opacity-100"
                                        : "opacity-70 group-hover:opacity-100"
                                    }`}
                                  />
                                </span>
                                {active && (
                                  <span className="absolute inset-0 border-2 border-lime" />
                                )}
                              </>
                            ) : Glyph ? (
                              <Glyph
                                weight="duotone"
                                className={`unskew absolute -right-1 top-1/2 h-[78px] w-[78px] -translate-y-1/2 ${
                                  active ? "opacity-30" : "opacity-[0.12]"
                                }`}
                              />
                            ) : (
                              <Mark
                                className={`absolute -right-1 top-1/2 h-[92px] w-[92px] -translate-y-1/2 ${
                                  active ? "opacity-15" : "opacity-[0.06]"
                                }`}
                              />
                            )}
                            <span className="unskew relative block px-5">
                              <span
                                className={`display block text-[17px] leading-tight min-[1500px]:text-[19px] ${art && active ? "text-lime" : ""}`}
                              >
                                {p.label}
                              </span>
                              {p.count !== null && (
                                <span
                                  className={`flex items-center gap-1 whitespace-nowrap text-[11px] font-medium ${
                                    filled
                                      ? "opacity-70"
                                      : art
                                        ? "text-fg/70"
                                        : "text-mute"
                                  }`}
                                >
                                  {recommended?.id === p.id && (
                                    <span
                                      title={t("preset.recommended")}
                                      className={filled ? "" : "text-lime"}
                                    >
                                      <Star
                                        size={12}
                                        weight="fill"
                                        aria-label={t("preset.recommended")}
                                      />
                                    </span>
                                  )}
                                  {t("preset.count", { n: p.count })}
                                </span>
                              )}
                            </span>
                          </button>
                        );
                      })}
                    </div>
                  </>
                )}

                {shown.length === 0 && shownGuides.length === 0 && (
                  <p className="text-mute">{t("search.empty")}</p>
                )}
                {groupBy(shown, (x) => {
                  const group = i18n.maybe(`group.${x.group}`) ?? x.group;
                  return query ? `${t(`tab.${x.category}`)} · ${group}` : group;
                }).map(([group, items]) => (
                  <div key={group} className="mb-7">
                    <h2 className="display mb-1 text-[13px] text-mute">
                      {group}
                    </h2>
                    <div className="columns-grid">
                      {items.map((x) => {
                        const on = isOn(x);
                        return (
                          <div
                            key={x.id}
                            className="flex items-center gap-5 border-b border-line py-3"
                          >
                            <div className="min-w-0 flex-1">
                              <div className="flex flex-wrap items-center gap-2">
                                <span className="text-[15px] font-medium">
                                  {loc(x.title)}
                                </span>
                                {wantedIds.has(x.id) && (
                                  <span
                                    className="h-1.5 w-1.5 rounded-full bg-lime"
                                    title={t("tweak.changed")}
                                  />
                                )}
                                <RevBadge rev={x.reversibility} />
                                {x.risk === "advanced" && (
                                  <Chip title={t("tweak.carefulHint")}>
                                    {t("tweak.careful")}
                                  </Chip>
                                )}
                                {x.state === "partial" && (
                                  <Chip title={t("tweak.partialHint")}>
                                    {t("tweak.partial")}
                                  </Chip>
                                )}
                                {x.reboot && (
                                  <span
                                    className="flex items-center gap-1 text-[11px] text-mute"
                                    title={t("tweak.rebootHint")}
                                  >
                                    <ArrowsClockwise size={13} />{" "}
                                    {t("tweak.reboot")}
                                  </span>
                                )}
                              </div>
                              <p className="mt-0.5 text-[13px] text-mute">
                                {x.error
                                  ? t("tweak.readError", { error: x.error })
                                  : x.supported
                                    ? loc(x.description)
                                    : `${t(`tweak.unavailable.${x.unavailable ?? "build"}`)} ${loc(x.description)}`}
                              </p>
                            </div>
                            <Toggle
                              on={on}
                              onChange={(next) => requestTweak(x, next)}
                              label={loc(x.title)}
                              danger={x.risk === "danger"}
                              disabled={!x.supported || x.error !== null}
                            />
                          </div>
                        );
                      })}
                    </div>
                  </div>
                ))}

                {shownGuides.length > 0 && (
                  <div className="mb-7">
                    <h2 className="display mb-3 text-[13px] text-mute">
                      {t("guides.title")}
                    </h2>
                    <div className="columns-grid items-start gap-y-3">
                      {shownGuides.map((g) => (
                        <article key={g.id} className="bg-panel p-5">
                          <div className="flex flex-wrap items-center gap-2">
                            <h3 className="text-[15px] font-medium">
                              {loc(g.title)}
                            </h3>
                            <Chip title={t("guides.manualHint")}>
                              {t("guides.manual")}
                            </Chip>
                          </div>
                          <p className="mt-1 max-w-[720px] text-[13px] leading-relaxed text-mute">
                            {loc(g.summary)}
                          </p>
                          <ol className="mt-4 space-y-3">
                            {g.step.map((s, i) => (
                              <li key={i} className="flex gap-3">
                                <span className="display w-5 shrink-0 text-[15px] text-lime">
                                  {i + 1}
                                </span>
                                <div className="min-w-0">
                                  <p className="max-w-[680px] text-[13px] leading-relaxed">
                                    {loc(s.text)}
                                  </p>
                                  {s.link && (
                                    <button
                                      type="button"
                                      onClick={() => openLink(s.link!.uri)}
                                      className="mt-1.5 inline-flex items-center gap-1.5 text-[13px] font-medium text-lime hover:underline"
                                    >
                                      <ArrowSquareOut size={15} />{" "}
                                      {loc(s.link.label)}
                                    </button>
                                  )}
                                </div>
                              </li>
                            ))}
                          </ol>
                        </article>
                      ))}
                    </div>
                  </div>
                )}
              </section>

              <aside className="scroll-area w-[364px] shrink-0 border-l border-line px-6 py-7">
                {usage && (
                  <div className="mb-3 bg-panel px-5 py-4">
                    <div className="flex items-baseline justify-between">
                      <h2 className="display flex items-center gap-2 text-[13px] text-mute">
                        <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-lime" />
                        {t("live.title")}
                      </h2>
                      <span className="text-[12px] text-mute">
                        {t("live.processes", { n: usage.processes })}
                      </span>
                    </div>
                    <Bar label={t("live.ram")} used={usage.ram_mb} total={usage.ram_total_mb} unit={t("live.gb")} of={t("live.of")} />
                    <Bar label={t("live.disk")} used={usage.disk_mb} total={usage.disk_total_mb} unit={t("live.gb")} of={t("live.of")} />
                  </div>
                )}
                <div className="bg-panel p-5">
                  <h2 className="display text-[19px]">
                    {activePreset
                      ? loc(activePreset.title)
                      : t("preset.custom")}
                  </h2>
                  <p className="mt-1.5 text-[13px] leading-relaxed text-mute">
                    {activePreset
                      ? loc(activePreset.description)
                      : t("preset.customDesc")}
                  </p>
                </div>

                <div className="mt-3 bg-panel p-5">
                  <h2 className="display mb-3 text-[13px] text-mute">
                    {t("side.title")}
                  </h2>
                  <Metric
                    label={t("side.on")}
                    value={String(turnOn.length)}
                    good={turnOn.length > 0}
                  />
                  <Metric
                    label={t("side.off")}
                    value={String(turnOff.length)}
                  />
                  <Metric
                    label={t("side.writes")}
                    value={String(summary?.changes ?? 0)}
                  />
                  <Metric
                    label={t("side.reboot")}
                    value={t(
                      summary?.reboot ? "side.rebootYes" : "side.rebootNo",
                    )}
                  />
                  <div className="mt-4 space-y-1.5 border-t border-line pt-4 text-[13px]">
                    <RevLine
                      tone="bg-lime"
                      label={t("rev.reversible")}
                      n={summary?.reversible ?? 0}
                    />
                    <RevLine
                      tone="bg-warn"
                      label={t("rev.reinstallable")}
                      n={summary?.reinstallable ?? 0}
                    />
                    <RevLine
                      tone="bg-danger"
                      label={t("rev.irreversible")}
                      n={summary?.irreversible ?? 0}
                    />
                  </div>
                  {snap.trial && (
                    <p className="mt-4 text-[11px] leading-relaxed text-mute">
                      {journalProblem
                        ? t("side.journalProblem", { error: journalProblem })
                        : t("side.trial")}
                    </p>
                  )}
                  {snap.trial && onElevate && !journalProblem && (
                    <button
                      type="button"
                      onClick={() => onElevate().catch((error) => say(why(error)))}
                      className="mt-3 flex items-center gap-2 text-[12px] font-semibold text-accent hover:underline"
                    >
                      <ShieldCheck size={15} weight="bold" /> {t("side.enable")}
                    </button>
                  )}
                </div>

                <div className="sticky bottom-[-28px] -mx-6 mt-2 flex items-center gap-5 bg-ink px-8 py-4">
                  <SkewButton
                    tone="ghost"
                    disabled={steps.length === 0}
                    onClick={() => setReview(true)}
                  >
                    {t("side.show")}{" "}
                    <span className="text-lime">({steps.length})</span>
                  </SkewButton>
                  <button
                    type="button"
                    disabled={choice.size === 0}
                    onClick={reset}
                    className="text-[13px] text-mute hover:text-fg disabled:opacity-40 disabled:hover:text-mute"
                  >
                    {t("side.reset")}
                  </button>
                </div>
              </aside>
            </>
          )}

          {page === "apps" && (
            <section className="scroll-area flex-1 px-8 py-7">
              <div className="mb-2 flex items-center gap-4">
                <h1 className="display text-[26px]">{t("apps.title")}</h1>
                <button
                  type="button"
                  onClick={openUpdates}
                  className="ml-auto flex items-center gap-1.5 text-[13px] text-mute transition-colors hover:text-lime"
                >
                  <ArrowsClockwise size={15} /> {t("updates.button")}
                </button>
                <label className="field skew h-8 w-64 px-3">
                  <span className="unskew flex h-full items-center gap-2">
                    <MagnifyingGlass size={16} />
                    <input
                      value={appQuery}
                      onChange={(e) => setAppQuery(e.target.value)}
                      placeholder={t("apps.search")}
                      className="w-full bg-transparent text-[13px] text-fg placeholder:text-mute"
                    />
                  </span>
                </label>
              </div>
              <p className="mb-6 max-w-[680px] text-[13px] leading-relaxed text-mute">
                {t("apps.intro")}
                {installedError !== null && (
                  <span className="text-warn">
                    {" "}
                    {t("apps.listFailed", { error: why(installedError) })}
                  </span>
                )}
              </p>
              {shownApps.length === 0 && (
                <p className="text-mute">{t("search.empty")}</p>
              )}
              {groupBy(shownApps, (a) => a.category).map(
                ([category, items]) => (
                  <div key={category} className="mb-7">
                    <h2 className="display mb-2 text-[13px] text-mute">
                      {t(`cat.${items[0].category}`)}
                    </h2>
                    {!appQuery && i18n.maybe(`catnote.${category}`) && (
                      <p className="mb-3 max-w-[680px] text-[13px] leading-relaxed text-mute">
                        {i18n.maybe(`catnote.${category}`)}
                      </p>
                    )}
                    <div className="grid grid-cols-4 gap-2">
                      {items.map((a) => {
                        const here = isInstalled(a.id);
                        const on = apps.has(a.id);
                        return (
                          <button
                            key={a.id}
                            type="button"
                            onClick={() => toggleApp(a.id)}
                            disabled={here || installing}
                            aria-pressed={on}
                            title={a.id}
                            className={`flex items-center gap-3 border p-3 text-left transition-colors disabled:cursor-default ${
                              on
                                ? "border-lime bg-lime/10"
                                : here
                                  ? "border-transparent bg-panel/50"
                                  : "border-transparent bg-panel hover:bg-raised"
                            }`}
                          >
                            <span className="relative flex h-10 w-10 shrink-0 items-center justify-center bg-raised">
                              <span
                                className={`flex ${here ? "opacity-70" : ""}`}
                              >
                                <AppIcon id={a.id} name={a.name} />
                              </span>
                              {(on || here) && (
                                <span
                                  className={`absolute -bottom-1 -right-1 flex h-4 w-4 items-center justify-center ${
                                    on
                                      ? "bg-lime text-onlime"
                                      : "bg-ink text-lime"
                                  }`}
                                >
                                  <Check size={11} weight="bold" />
                                </span>
                              )}
                            </span>
                            <span
                              className={`min-w-0 ${here ? "opacity-60" : ""}`}
                            >
                              <span className="block truncate text-[14px] font-medium">
                                {a.name}
                              </span>
                              <span className="block truncate text-[12px] text-mute">
                                {here ? t("apps.installed") : loc(a.note)}
                              </span>
                            </span>
                          </button>
                        );
                      })}
                    </div>
                  </div>
                ),
              )}
            </section>
          )}
          {page === "profiles" && (
            <section className="scroll-area flex-1 px-8 py-7">
              <h1 className="display mb-2 text-[26px]">
                {t("profiles.title")}
              </h1>
              <p className="mb-6 max-w-[640px] text-[13px] leading-relaxed text-mute">
                {t("profiles.intro")}
              </p>
              <div className="mb-3 grid max-w-[760px] grid-cols-2 gap-3">
                <div className="bg-panel p-5">
                  <h2 className="display flex items-center gap-2.5 text-[16px]">
                    <DownloadSimple size={22} className="text-lime" />{" "}
                    {t("profiles.save")}
                  </h2>
                  <p className="mt-1.5 text-[13px] text-mute">
                    {t("profiles.tweaks", { n: tweaks.filter(isOn).length })} ·{" "}
                    {t("profiles.apps", { n: savedApps })}{" "}
                    {t("profiles.appsNote")}
                  </p>
                  {savedApps > 0 && (
                    <p className="mt-1 line-clamp-2 text-[12px] text-mute" title={savedAppNames.join(", ")}>
                      {savedAppNames.join(", ")}
                    </p>
                  )}
                  <p className="mt-1 text-[12px] text-mute">{t("profiles.extrasNote")}</p>
                  <label className="field field-ink mt-4 flex h-9 items-center px-3">
                    <input
                      value={profileName}
                      onChange={(e) => setProfileName(e.target.value)}
                      maxLength={60}
                      aria-label={t("profiles.name")}
                      className="w-full bg-transparent text-[14px] text-fg"
                    />
                  </label>
                  <div className="mt-4 px-2">
                    <SkewButton onClick={saveProfile}>
                      {t("profiles.saveButton")}
                    </SkewButton>
                  </div>
                </div>
                <div className="bg-panel p-5">
                  <h2 className="display flex items-center gap-2.5 text-[16px]">
                    <UploadSimple size={22} className="text-lime" />{" "}
                    {t("profiles.open")}
                  </h2>
                  <p className="mt-1.5 text-[13px] leading-relaxed text-mute">
                    {t("profiles.openIntro")}
                  </p>
                  <div className="mt-4 px-2">
                    <SkewButton tone="ghost" onClick={openProfile}>
                      {t("profiles.pick")}
                    </SkewButton>
                  </div>
                </div>
              </div>
              <div className="mb-8 flex max-w-[760px] items-center gap-5 bg-panel p-5">
                <Usb size={26} className="shrink-0 text-lime" />
                <div className="min-w-0 flex-1">
                  <h2 className="display text-[16px]">{t("usb.title")}</h2>
                  <p className="mt-1 text-[13px] leading-relaxed text-mute">{t("usb.intro")}</p>
                </div>
                <div className="px-2">
                  <SkewButton
                    tone="ghost"
                    onClick={() => setUsb({ region: lang === "uk" ? "ukraine" : "united_states", user: "", password: "", apps: true })}
                  >
                    {t("usb.open")}
                  </SkewButton>
                </div>
              </div>

              {loaded && (
                <div className="max-w-[760px] border border-lime/40 p-5">
                  <h2 className="display text-[19px]">
                    {loaded.name || t("profiles.unnamed")}
                  </h2>
                  <p className="mt-1 text-[13px] text-mute">
                    {t("profiles.saved", { date: i18n.date(loaded.created) })} ·{" "}
                    {t("profiles.tweaks", { n: loaded.tweaks.length })} ·{" "}
                    {t("profiles.apps", { n: loaded.apps.length })}
                  </p>
                  {loaded.apps.length > 0 && (
                    <p className="mt-3 text-[13px] text-mute">
                      <span className="text-fg">{t("profiles.appsLabel")}</span>{" "}
                      {loaded.apps.map(appName).join(", ")}
                    </p>
                  )}
                  {loaded.dns && (
                    <p className="mt-3 text-[13px] text-mute">
                      {t(loaded.dns.encrypted ? "profiles.dnsEncrypted" : "profiles.dns", {
                        name: t(`dns.${loaded.dns.choice}`),
                      })}
                    </p>
                  )}
                  {loaded.startup_off.length > 0 && (
                    <p className="mt-3 text-[13px] text-mute">
                      {t("profiles.startupOff", {
                        list: loaded.startup_off.map((name) => name.replace(/\.lnk$/i, "")).join(", "),
                      })}
                    </p>
                  )}
                  {loaded.danger.length > 0 && (
                    <p className="mt-3 flex gap-2 text-[13px] text-danger">
                      <Warning size={18} weight="fill" className="shrink-0" />
                      <span>
                        {t("profiles.danger", {
                          list: loaded.danger.map(titleOf).join(", "),
                        })}
                      </span>
                    </p>
                  )}
                  {loaded.unsupported.length > 0 && (
                    <p className="mt-3 text-[13px] text-mute">
                      {t("profiles.unsupported", {
                        list: loaded.unsupported.map(titleOf).join(", "),
                      })}
                    </p>
                  )}
                  {loaded.unknown_tweaks.length + loaded.unknown_apps.length >
                    0 && (
                    <p className="mt-3 text-[13px] text-mute">
                      {t("profiles.unknown", {
                        list: [
                          ...loaded.unknown_tweaks,
                          ...loaded.unknown_apps,
                        ].join(", "),
                      })}
                    </p>
                  )}
                  <div className="mt-5 flex items-center gap-5 px-2">
                    <SkewButton onClick={() => takeProfile(loaded)}>
                      {t("profiles.take")}
                    </SkewButton>
                    <button
                      type="button"
                      onClick={() => setLoaded(null)}
                      className="text-[13px] text-mute hover:text-fg"
                    >
                      {t("common.cancel")}
                    </button>
                  </div>
                </div>
              )}
            </section>
          )}
          {page === "tools" && (
            <Tools
              api={api}
              trial={snap.trial}
              say={say}
              onJournal={(journal) => setSnap((now) => now && { ...now, journal })}
            />
          )}
          {page === "health" && <Health api={api} />}
          {page === "journal" && (
            <section className="scroll-area flex-1 px-8 py-7">
              <h1 className="display mb-6 text-[26px]">{t("journal.title")}</h1>
              {snap.journal.length === 0 ? (
                <div className="flex max-w-[520px] items-center gap-6 text-mute">
                  <Mark className="h-20 w-20 shrink-0 opacity-15" />
                  <p className="text-[14px] leading-relaxed">
                    {t("journal.empty")}
                  </p>
                </div>
              ) : (
                snap.journal.map((s) => {
                  // Switches from the Tools page are counted apart from settings.
                  const tools = s.entries.filter((e) => !byId.has(e.tweak));
                  const on = s.entries.filter((e) => e.on && byId.has(e.tweak));
                  const off = s.entries.filter((e) => !e.on && byId.has(e.tweak));
                  const writes = s.entries.reduce(
                    (n, e) => n + e.changes.length,
                    0,
                  );
                  // After a restart the numbers say more than right after the writes.
                  const measured = s.usage_settled ?? s.usage_after;
                  const before = s.usage_before;
                  return (
                    <div
                      key={s.id}
                      className="flex max-w-[820px] items-center gap-5 border-b border-line py-4"
                    >
                      <span className="display w-16 text-[19px] text-mute">
                        {i18n.time(s.time)}
                      </span>
                      <div className="min-w-0 flex-1">
                        <div className="text-[15px] font-medium">
                          {[
                            on.length && t("journal.on", { n: on.length }),
                            off.length && t("journal.off", { n: off.length }),
                            tools.length && t("journal.tools", { n: tools.length }),
                            t("journal.writes", { n: writes }),
                            s.restore_point === "created" &&
                              t("journal.restorePoint"),
                            s.restore_point !== null &&
                              typeof s.restore_point === "object" &&
                              t("journal.noRestorePoint"),
                          ]
                            .filter(Boolean)
                            .join(" · ")}
                        </div>
                        <div className="truncate text-[13px] text-mute">
                          {s.entries.map(entryTitle).join(", ")}
                        </div>
                        {before && measured && (
                          <div className="mt-1 text-[12px] text-mute" title={t("journal.usageNote")}>
                            <span className="text-fg">
                              {t("journal.usage", {
                                p: signed(measured.processes - before.processes),
                                r: signed(measured.ram_mb - before.ram_mb),
                                d: signed(measured.disk_mb - before.disk_mb),
                              })}
                            </span>{" "}
                            · {t(s.usage_settled ? "journal.usageSettled" : "journal.usageAfter")}
                          </div>
                        )}
                      </div>
                      {s.reverted ? (
                        <span className="text-[13px] text-mute">
                          {t("journal.reverted")}
                        </span>
                      ) : (
                        <SkewButton tone="ghost" onClick={() => revert(s)}>
                          <ArrowCounterClockwise size={15} weight="bold" />{" "}
                          {t("journal.revert")}
                        </SkewButton>
                      )}
                    </div>
                  );
                })
              )}
            </section>
          )}
        </main>

        <footer className="flex h-[84px] shrink-0 items-center gap-8 border-t border-line px-8">
          <div className="bg-panel px-4 py-2.5">
            <div className="display text-[13px]">v{version}</div>
            <div className="text-[12px] text-mute">
              {modeLabel}
              {onInstall && (
                <>
                  {" · "}
                  <button
                    type="button"
                    onClick={onInstall}
                    className="text-lime hover:underline"
                  >
                    {t("app.install")}
                  </button>
                </>
              )}
            </div>
          </div>
          <div className="min-w-0 flex-1">
            <div className="display text-[16px]">{status.title}</div>
            <div className="truncate text-[13px] text-mute">{status.sub}</div>
          </div>
          <div className="pr-3">
            {onApps ? (
              <SkewButton
                size="lg"
                disabled={picked.length === 0 || installing}
                onClick={() => setInstallConfirm(true)}
              >
                <DownloadSimple size={20} weight="bold" /> {t("action.install")}
              </SkewButton>
            ) : (
              <SkewButton
                size="lg"
                disabled={steps.length === 0}
                onClick={() => setReview(true)}
              >
                <Play size={20} weight="fill" /> {t("action.apply")}
              </SkewButton>
            )}
          </div>
        </footer>

        <Modal
          open={review}
          title={t("review.title")}
          onClose={() => !busy && setReview(false)}
          footer={
            <>
              <button
                type="button"
                onClick={() => setReview(false)}
                className="text-[13px] text-mute hover:text-fg"
              >
                {t("common.cancel")}
              </button>
              <SkewButton disabled={busy || steps.length === 0} onClick={apply}>
                <Play size={15} weight="fill" />{" "}
                {busy
                  ? t("review.applying")
                  : t("review.apply", { n: steps.length })}
              </SkewButton>
            </>
          }
        >
          <div className="space-y-5">
            <p className="text-[13px] leading-relaxed text-mute">
              {t("review.intro")}
            </p>
            <StepList
              title={t("side.on")}
              steps={turnOn}
              titleOf={titleOf}
              revOf={(id) => byId.get(id)?.reversibility}
            />
            <StepList title={t("side.off")} steps={turnOff} titleOf={titleOf} />
            {skipped.length > 0 && (
              <p className="text-[13px] text-mute">
                {t("review.skipped", { list: skipped.map(titleOf).join(", ") })}
              </p>
            )}
            {(summary?.irreversible ?? 0) > 0 && (
              <p className="flex gap-2 border border-danger/40 bg-danger/5 p-3 text-[13px] text-danger">
                <Warning size={18} weight="fill" className="shrink-0" />
                {t("review.irreversible", { n: summary?.irreversible ?? 0 })}
              </p>
            )}
            {snap.trial ? (
              <p className="border border-line p-3 text-[13px] text-mute">
                {t("review.trial")}
              </p>
            ) : (
              api.mode === "engine" && (
                <p className="border border-accent/40 p-3 text-[13px] text-fg">
                  {t("review.real")}
                </p>
              )
            )}
            <p
              className={`text-[13px] ${snap.protection === "off" ? "text-warn" : "text-mute"}`}
            >
              {t(snap.trial ? "review.restoreTrial" : "review.restore")}{" "}
              {snap.protection !== "unknown" &&
                t(`review.protection.${snap.protection}`)}
            </p>
          </div>
        </Modal>

        <Modal
          open={confirm !== null}
          danger
          title={t("confirm.title")}
          onClose={() => setConfirm(null)}
          footer={
            <>
              <button
                type="button"
                onClick={() => setConfirm(null)}
                className="text-[13px] text-mute hover:text-fg"
              >
                {t("common.cancel")}
              </button>
              <SkewButton
                tone="danger"
                onClick={() => {
                  if (confirm) setTweak(confirm, true);
                  setConfirm(null);
                }}
              >
                {t("confirm.yes")}
              </SkewButton>
            </>
          }
        >
          {confirm && (
            <>
              <div className="mb-1 flex items-center gap-2">
                <span className="text-[16px] font-semibold">
                  {loc(confirm.title)}
                </span>
                <RevBadge rev={confirm.reversibility} />
              </div>
              <p className="text-[13px] leading-relaxed text-mute">
                {loc(confirm.description)}
              </p>
            </>
          )}
        </Modal>

        <Modal
          open={installConfirm}
          title={t("install.confirmTitle")}
          onClose={() => setInstallConfirm(false)}
          footer={
            <>
              <button
                type="button"
                onClick={() => setInstallConfirm(false)}
                className="text-[13px] text-mute hover:text-fg"
              >
                {t("common.cancel")}
              </button>
              <SkewButton onClick={startInstall}>
                <DownloadSimple size={15} weight="bold" />{" "}
                {t("install.count", { n: picked.length })}
              </SkewButton>
            </>
          }
        >
          <div className="space-y-4">
            <div className="flex flex-wrap gap-1.5">
              {picked.map((a) => (
                <span key={a.id} className="bg-raised px-2.5 py-1 text-[13px]">
                  {a.name}
                </span>
              ))}
            </div>
            <p className="text-[13px] leading-relaxed text-mute">
              {t("install.terms")}
            </p>
            {snap.trial && (
              <p className="flex gap-2 border border-warn/40 p-3 text-[13px] text-warn">
                <Warning size={18} weight="fill" className="shrink-0" />
                {t("install.real")}
              </p>
            )}
          </div>
        </Modal>

        <Modal
          open={updates !== null}
          title={t("updates.title")}
          onClose={() => !updatingApps && setUpdates(null)}
          footer={
            updates?.phase === "list" && updates.items.length > 0 ? (
              <>
                <button type="button" onClick={() => setUpdates(null)} className="text-[13px] text-mute hover:text-fg">
                  {t("common.cancel")}
                </button>
                <SkewButton onClick={() => runUpdates(updates.items)}>
                  <ArrowsClockwise size={15} weight="bold" /> {t("updates.run", { n: updates.items.length })}
                </SkewButton>
              </>
            ) : (
              <SkewButton tone="ghost" disabled={updatingApps} onClick={() => setUpdates(null)}>
                {t(updatingApps ? "install.wait" : "common.close")}
              </SkewButton>
            )
          }
        >
          {updates?.phase === "loading" && <p className="text-[14px] text-mute">{t("updates.loading")}</p>}
          {updates?.phase === "list" &&
            (updates.items.length === 0 ? (
              <p className="text-[14px]">{t("updates.none")}</p>
            ) : (
              <div className="space-y-4">
                <ul>
                  {updates.items.map((u) => (
                    <li key={u.id} className="flex items-baseline gap-4 border-b border-line py-2 text-[13px]">
                      <span className="min-w-0 flex-1 truncate" title={u.id}>
                        {u.name}
                      </span>
                      <span className="shrink-0 whitespace-nowrap text-mute">
                        {u.from} <span className="text-lime">→</span> <span className="text-fg">{u.to}</span>
                      </span>
                    </li>
                  ))}
                </ul>
                <p className="text-[13px] leading-relaxed text-mute">{t("updates.terms")}</p>
              </div>
            ))}
          {updates?.phase === "running" && (
            <div className="space-y-3">
              <p className="text-[14px]">{t("updates.running", { n: updates.count })}</p>
              <p className="min-h-[20px] break-words text-[13px] text-mute">{updates.line}</p>
            </div>
          )}
          {updates?.phase === "done" && (
            <div className="space-y-3">
              <p className="text-[14px] text-lime">{t("updates.done")}</p>
              {updates.message && <p className="break-words text-[13px] text-mute">{updates.message}</p>}
            </div>
          )}
          {updates?.phase === "failed" && <p className="text-[14px] text-danger">{t("updates.failed", { error: why(updates.error) })}</p>}
        </Modal>

        <Modal
          open={install !== null}
          title={t(installing ? "install.running" : "install.finished")}
          onClose={() => !installing && setInstall(null)}
          footer={
            <SkewButton
              tone="ghost"
              disabled={installing}
              onClick={() => setInstall(null)}
            >
              {t(installing ? "install.wait" : "common.close")}
            </SkewButton>
          }
        >
          {install && (
            <div className="space-y-4">
              <ul>
                {install.ids.map((id) => {
                  const state = install.status[id];
                  return (
                    <li
                      key={id}
                      className="border-b border-line py-2 last:border-0"
                    >
                      <div className="flex items-center gap-3 text-[14px]">
                        <span className="flex-1">{appName(id)}</span>
                        <span
                          className={`flex items-center gap-1.5 text-[12px] ${
                            state === "failed"
                              ? "text-danger"
                              : state === "waiting"
                                ? "text-mute"
                                : "text-lime"
                          }`}
                        >
                          {state === "started" && (
                            <ArrowsClockwise
                              size={14}
                              className="animate-spin"
                            />
                          )}
                          {(state === "installed" ||
                            state === "already_installed") && (
                            <Check size={14} weight="bold" />
                          )}
                          {state === "failed" && (
                            <Warning size={14} weight="fill" />
                          )}
                          {t(`appStatus.${state}`)}
                        </span>
                      </div>
                      {install.messages[id] && (
                        <p className="mt-1 break-words text-[12px] text-mute">
                          {install.messages[id]}
                        </p>
                      )}
                    </li>
                  );
                })}
              </ul>
              <p className="text-[13px] leading-relaxed text-mute">
                {t(
                  installing
                    ? "install.keepOpen"
                    : Object.values(install.status).includes("failed")
                      ? "install.someFailed"
                      : "install.allDone",
                )}
              </p>
            </div>
          )}
        </Modal>

        <Modal
          open={usb !== null}
          title={t("usb.title")}
          onClose={() => !usbBusy && setUsb(null)}
          footer={
            <>
              <button type="button" onClick={() => setUsb(null)} disabled={usbBusy} className="text-[13px] text-mute hover:text-fg">
                {t("common.cancel")}
              </button>
              <SkewButton onClick={() => void makeUsb(null, false)} disabled={usbBusy || !usb?.user.trim()}>
                <Usb size={16} weight="bold" /> {t(usbBusy ? "usb.writing" : "usb.write")}
              </SkewButton>
            </>
          }
        >
          {usb && (
            <div className="text-[13px]">
              <ol className="mb-5 list-decimal space-y-1.5 pl-5 leading-relaxed text-mute">
                <li>{t("usb.step1")}</li>
                <li>{t("usb.step2")}</li>
                <li>{t("usb.step3")}</li>
              </ol>
              <p className="mb-4 text-mute">
                {t("usb.carries", { tweaks: tweaks.filter(isOn).length, apps: savedApps })}
              </p>
              <div className="mb-4 grid grid-cols-2 gap-2" role="radiogroup" aria-label={t("usb.region")}>
                {(["ukraine", "united_states"] as const).map((region) => (
                  <button
                    key={region}
                    type="button"
                    role="radio"
                    aria-checked={usb.region === region}
                    onClick={() => setUsb({ ...usb, region })}
                    className={`skew h-10 px-4 transition-colors ${usb.region === region ? "bg-lime text-onlime" : "bg-raised hover:bg-[#2a2a2a]"}`}
                  >
                    <span className="unskew display block text-[13px]">{t(`usb.region.${region}`)}</span>
                  </button>
                ))}
              </div>
              <label className="mb-1 block text-mute">{t("usb.user")}</label>
              <label className="field field-ink mb-4 flex h-9 items-center px-3">
                <input
                  value={usb.user}
                  onChange={(e) => setUsb({ ...usb, user: e.target.value })}
                  maxLength={20}
                  aria-label={t("usb.user")}
                  className="w-full bg-transparent text-[14px] text-fg"
                />
              </label>
              <label className="mb-1 block text-mute">{t("usb.password")}</label>
              <label className="field field-ink flex h-9 items-center px-3">
                <input
                  type="password"
                  value={usb.password}
                  onChange={(e) => setUsb({ ...usb, password: e.target.value })}
                  aria-label={t("usb.password")}
                  autoComplete="new-password"
                  className="w-full bg-transparent text-[14px] text-fg"
                />
              </label>
              <p className="mt-2 flex gap-2 text-[12px] text-warn">
                <Warning size={16} weight="fill" className="shrink-0" /> {t("usb.passwordNote")}
              </p>
              <label className="mt-4 flex items-center gap-3">
                <input
                  type="checkbox"
                  checked={usb.apps}
                  onChange={(e) => setUsb({ ...usb, apps: e.target.checked })}
                  className="h-4 w-4 accent-[#C6F432]"
                />
                <span>{t("usb.apps")}</span>
              </label>
            </div>
          )}
        </Modal>
        <Modal
          open={usbReplace !== null}
          title={t("usb.replaceTitle")}
          onClose={() => setUsbReplace(null)}
          footer={
            <>
              <button type="button" onClick={() => setUsbReplace(null)} className="text-[13px] text-mute hover:text-fg">
                {t("common.cancel")}
              </button>
              <SkewButton onClick={() => void makeUsb(usbReplace, true)}>{t("usb.replace")}</SkewButton>
            </>
          }
        >
          <p className="text-[14px] leading-relaxed">{t("usb.replaceText", { path: usbReplace ?? "" })}</p>
        </Modal>
        <Toast text={toast} />
      </div>
    </I18nProvider>
  );
}

function Chip({
  children,
  title,
}: {
  children: React.ReactNode;
  title: string;
}) {
  return (
    <span
      className="rounded-[3px] border border-line px-1.5 py-px text-[11px] font-medium text-mute"
      title={title}
    >
      {children}
    </span>
  );
}

/** Megabytes as gigabytes with one decimal. */
const gb = (mb: number) => (mb / 1024).toFixed(1);

/** A difference with its sign: a true minus, a plus, or a bare zero. */
const signed = (n: number) => (n < 0 ? `−${-n}` : n > 0 ? `+${n}` : "0");

/** One resource as "used of total" over a thin bar. */
function Bar({ label, used, total, unit, of }: { label: string; used: number; total: number; unit: string; of: string }) {
  const share = total > 0 ? Math.min(1, used / total) : 0;
  const hot = share > 0.9;
  return (
    <div className="mt-3">
      <div className="flex items-baseline justify-between text-[13px]">
        <span className="font-semibold">{label}</span>
        <span className="text-mute">
          <span className={`display text-[14px] ${hot ? "text-warn" : "text-lime"}`}>{gb(used)}</span>
          {total > 0 && ` ${of} ${gb(total)}`} {unit}
        </span>
      </div>
      <div className={`relative mt-2 h-1.5 rounded-full ${hot ? "bg-warn/20" : "bg-lime/15"}`}>
        <div
          className={`h-full rounded-full transition-[width] duration-700 ${hot ? "bg-warn" : "bg-lime"}`}
          style={{ width: `${share * 100}%` }}
        />
        {/* The tick that marks where the value stands. */}
        <div
          className={`absolute top-1/2 h-3.5 w-[3px] -translate-x-1/2 -translate-y-1/2 rounded-full ring-2 ring-panel transition-[left] duration-700 ${hot ? "bg-warn" : "bg-lime"}`}
          style={{ left: `${share * 100}%` }}
        />
      </div>
    </div>
  );
}

function Metric({
  label,
  value,
  good = false,
}: {
  label: string;
  value: string;
  good?: boolean;
}) {
  return (
    <div className="flex items-baseline justify-between py-1.5 text-[13px]">
      <span className="text-mute">{label}</span>
      <span className={`display text-[15px] ${good ? "text-lime" : ""}`}>
        {value}
      </span>
    </div>
  );
}

function RevLine({
  tone,
  label,
  n,
}: {
  tone: string;
  label: string;
  n: number;
}) {
  return (
    <div className={`flex items-center gap-2 ${n ? "" : "opacity-40"}`}>
      <span className={`h-2 w-2 ${tone}`} />
      <span className="flex-1 text-mute">{label}</span>
      <span className="font-medium">{n}</span>
    </div>
  );
}

function StepList({
  title,
  steps,
  titleOf,
  revOf,
}: {
  title: string;
  steps: Step[];
  titleOf: (id: string) => string;
  revOf?: (id: string) => Reversibility | undefined;
}) {
  const { t } = useI18n();
  if (steps.length === 0) return null;
  return (
    <div>
      <h3 className="display mb-1.5 text-[13px] text-mute">
        {title} <span className="text-lime">({steps.length})</span>
      </h3>
      <ul>
        {steps.map((step) => {
          const rev = revOf?.(step.tweak);
          return (
            <li key={step.tweak} className="border-b border-line last:border-0">
              <details>
                <summary className="flex cursor-pointer items-center gap-2 py-1.5 text-[14px] marker:content-none hover:text-lime">
                  <span className="flex-1">{titleOf(step.tweak)}</span>
                  {rev && <RevBadge rev={rev} />}
                  <span className="text-[12px] text-mute">
                    {t("journal.writes", { n: step.changes.length })}
                  </span>
                </summary>
                <ul className="mb-2 space-y-1.5 bg-ink p-3 font-mono text-[11px] leading-relaxed">
                  {step.changes.map((change) => (
                    <li key={targetText(t, change.target)}>
                      <span className="break-all text-mute">
                        {targetText(t, change.target)}
                      </span>
                      <br />
                      {valueText(t, change.before)}{" "}
                      <span className="text-lime">→</span>{" "}
                      {valueText(t, change.after)}
                    </li>
                  ))}
                </ul>
              </details>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
