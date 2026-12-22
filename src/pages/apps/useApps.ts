import { useEffect, useState } from "react";
import type { Api, InstallReport, Progress, Snapshot, Upgrade } from "../../api";
import type { I18n } from "../../i18n";

export type AppStatus = "waiting" | Progress["status"];

/** One run of the installer, kept on screen until the user closes it. */
export interface InstallRun {
  ids: string[];
  status: Record<string, AppStatus>;
  messages: Record<string, string>;
  done: boolean;
}

/** The "update everything" dialog, from asking winget to its last words. */
export type UpdateRun =
  | { phase: "loading" }
  | { phase: "list"; items: Upgrade[] }
  | { phase: "running"; count: number; line: string }
  | { phase: "done"; message: string }
  | { phase: "failed"; error: unknown };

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

interface Deps {
  api: Api | null;
  snap: Snapshot | null;
  say: (text: string) => void;
  i18n: I18n;
}

/** Programs picked for installation, what winget says is installed, and the runs that install or update them. */
export function useApps({ api, snap, say, i18n }: Deps) {
  const { t, why } = i18n;
  /** Programs picked for installation, by winget id. */
  const [apps, setApps] = useState(() => new Set<string>());
  /** Lowercase winget ids of what is installed. `null` until winget has answered. */
  const [installed, setInstalled] = useState<Set<string> | null>(null);
  const [installedError, setInstalledError] = useState<unknown>(null);
  const [appQuery, setAppQuery] = useState("");
  const [installConfirm, setInstallConfirm] = useState(false);
  const [install, setInstall] = useState<InstallRun | null>(null);
  const [updates, setUpdates] = useState<UpdateRun | null>(null);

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
    if (api) void refreshInstalled(api);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api]);

  const all = snap?.apps ?? [];
  const isInstalled = (id: string) => installed?.has(id.toLowerCase()) ?? false;

  const toggleApp = (id: string) =>
    setApps((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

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

  /** What a profile saved now would list: picked or already here. */
  const saved = all.filter((a) => apps.has(a.id) || isInstalled(a.id));

  return {
    apps,
    setApps,
    toggleApp,
    installed,
    installedError,
    isInstalled,
    appQuery,
    setAppQuery,
    installConfirm,
    setInstallConfirm,
    install,
    setInstall,
    installing: install !== null && !install.done,
    startInstall,
    updates,
    setUpdates,
    updatingApps: updates?.phase === "running",
    openUpdates,
    runUpdates,
    picked: all.filter((a) => apps.has(a.id)),
    installedHere: all.filter((a) => isInstalled(a.id)).length,
    saved,
    appName: (id: string) => all.find((a) => a.id === id)?.name ?? id,
  };
}

export type Apps = ReturnType<typeof useApps>;
