// The Tools page: startup items, DNS, disk cleanup and CHYSTO itself.
// Startup and DNS switches go through the journal like tweaks; cleanup is the
// one thing CHYSTO does that cannot be undone, and it says so.

import { useEffect, useState } from "react";
import {
  ArrowsClockwise,
  Broom,
  CalendarCheck,
  Eye,
  Globe,
  Info,
  LockKey,
  MagnifyingGlass,
  RocketLaunch,
  Trash,
  Warning,
} from "@phosphor-icons/react";
import type {
  About,
  Api,
  Cleaned,
  DnsChoice,
  DnsView,
  Found,
  InstalledProgram,
  Session,
  Spot,
  StartupItem,
} from "./api";
import { useI18n, type I18n } from "./i18n";
import { Modal, SkewButton, Toggle } from "./ui";

const CHOICES: DnsChoice[] = ["automatic", "cloudflare", "quad9", "adguard"];
const DNS_SHOWN: Record<DnsChoice, string> = {
  automatic: "DHCP",
  cloudflare: "1.1.1.1 · 1.0.0.1",
  quad9: "9.9.9.9 · 149.112.112.112",
  adguard: "94.140.14.14 · 94.140.15.15",
};
const SPOTS: Spot[] = [
  "temp",
  "update_cache",
  "delivery_optimization",
  "thumbnails",
  "crash_reports",
  "recycle_bin",
  "windows_old",
];
/** Places a person may still want something back from are not picked by default. */
const UNPICKED: Spot[] = ["recycle_bin", "windows_old"];

export function size(t: I18n["t"], bytes: number) {
  const gb = bytes / 1024 ** 3;
  if (gb >= 1) return t("size.gb", { n: gb.toFixed(gb >= 10 ? 0 : 1) });
  return t("size.mb", { n: Math.round(bytes / 1024 ** 2) });
}

export default function Tools({
  api,
  trial,
  say,
  onJournal,
}: {
  api: Api;
  trial: boolean;
  say: (text: string) => void;
  onJournal: (journal: Session[]) => void;
}) {
  return (
    <section className="scroll-area flex-1 px-8 py-7">
      <ToolsHeading />
      <div className="tools-grid grid gap-3">
        <Startup api={api} say={say} onJournal={onJournal} />
        <div className="flex flex-col gap-3">
          <Dns api={api} say={say} onJournal={onJournal} />
          <AboutPanel api={api} trial={trial} say={say} />
        </div>
        <Cleanup api={api} trial={trial} say={say} />
        <Programs api={api} trial={trial} say={say} />
      </div>
    </section>
  );
}

function ToolsHeading() {
  const { t } = useI18n();
  return (
    <>
      <h1 className="display mb-2 text-[26px]">{t("tools.title")}</h1>
      <p className="mb-6 max-w-[680px] text-[13px] leading-relaxed text-mute">
        {t("tools.intro")}
      </p>
    </>
  );
}

function Panel({
  icon: Icon,
  title,
  sub,
  children,
  wide = false,
  aside,
}: {
  icon: typeof Broom;
  title: string;
  sub?: string;
  children: React.ReactNode;
  wide?: boolean;
  aside?: React.ReactNode;
}) {
  return (
    <div className={`bg-panel p-5 ${wide ? "tools-wide" : ""}`}>
      <div className="mb-4 flex items-start gap-3">
        <Icon size={24} className="mt-0.5 shrink-0 text-lime" />
        <div className="min-w-0 flex-1">
          <h2 className="display text-[17px]">{title}</h2>
          {sub && <p className="mt-0.5 text-[13px] text-mute">{sub}</p>}
        </div>
        {aside}
      </div>
      {children}
    </div>
  );
}

function Startup({
  api,
  say,
  onJournal,
}: {
  api: Api;
  say: (text: string) => void;
  onJournal: (journal: Session[]) => void;
}) {
  const { t, why } = useI18n();
  const [items, setItems] = useState<StartupItem[] | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const load = () =>
    api.startupItems().then(
      (found) => {
        setItems(found);
        setError(null);
      },
      (e) => setError(e),
    );
  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api]);

  const key = (item: StartupItem) => `${item.hive}/${item.list}/${item.name}`;
  const flip = async (item: StartupItem, enabled: boolean) => {
    setBusy(key(item));
    try {
      const recorded = await api.setStartup(item, enabled);
      onJournal(recorded.journal);
      await load();
      say(t(enabled ? "startup.onToast" : "startup.offToast", { name: shortName(item.name) }));
    } catch (e) {
      say(t("startup.failed", { error: why(e) }));
    } finally {
      setBusy(null);
    }
  };

  const running = items?.filter((i) => i.enabled).length ?? 0;
  return (
    <Panel
      icon={RocketLaunch}
      title={t("startup.title")}
      sub={
        items
          ? t("startup.count", { on: running, n: items.length })
          : error
            ? t("startup.loadFailed", { error: why(error) })
            : t("common.loading")
      }
    >
      <p className="mb-3 text-[12px] leading-relaxed text-mute">{t("startup.note")}</p>
      {items?.length === 0 && (
        <p className="text-[13px] text-mute">{t("startup.empty")}</p>
      )}
      <ul>
        {items?.map((item) => (
          <li
            key={key(item)}
            className="flex items-center gap-4 border-t border-line py-2.5"
          >
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2 text-[14px] font-medium">
                <span className={`truncate ${item.enabled ? "" : "text-mute"}`}>
                  {shortName(item.name)}
                </span>
                {item.hive === "HKLM" && (
                  <span className="shrink-0 rounded-[3px] border border-line px-1.5 py-px text-[11px] font-normal text-mute">
                    {t("startup.allUsers")}
                  </span>
                )}
                {item.list === "folder" && (
                  <span className="shrink-0 rounded-[3px] border border-line px-1.5 py-px text-[11px] font-normal text-mute">
                    {t("startup.folder")}
                  </span>
                )}
              </div>
              <div className="truncate text-[12px] text-mute" title={item.command}>
                {item.command}
              </div>
            </div>
            <Toggle
              on={item.enabled}
              onChange={(next) => void flip(item, next)}
              disabled={busy !== null}
              label={t("startup.toggle", { name: shortName(item.name) })}
            />
          </li>
        ))}
      </ul>
    </Panel>
  );
}

/** A shortcut shows without its `.lnk`. */
function shortName(name: string) {
  return name.replace(/\.lnk$/i, "");
}

function Dns({
  api,
  say,
  onJournal,
}: {
  api: Api;
  say: (text: string) => void;
  onJournal: (journal: Session[]) => void;
}) {
  const { t, why } = useI18n();
  const [views, setViews] = useState<DnsView[] | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);

  const load = () =>
    api.dnsState().then(
      (found) => {
        setViews(found);
        setError(null);
      },
      (e) => setError(e),
    );
  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api]);

  // Every adapter gets the same servers, so one shared choice is shown.
  const choices = new Set(views?.map((v) => v.choice));
  const current = choices.size === 1 ? [...choices][0] : null;
  const encrypted = !!views?.length && views.every((v) => v.encrypted);
  const canEncrypt = current !== null && current !== "automatic";

  const choose = async (choice: DnsChoice) => {
    if (choice === current) return;
    setBusy(true);
    try {
      // A new provider keeps the encryption as it was.
      const recorded = await api.setDns(choice, choice !== "automatic" && encrypted);
      onJournal(recorded.journal);
      await load();
      say(t("dns.done", { name: t(`dns.${choice}`) }));
    } catch (e) {
      say(t("dns.failed", { error: why(e) }));
    } finally {
      setBusy(false);
    }
  };

  const encrypt = async (on: boolean) => {
    if (!current) return;
    setBusy(true);
    try {
      const recorded = await api.setDns(current, on);
      onJournal(recorded.journal);
      await load();
      say(t(on ? "dns.encryptOn" : "dns.encryptOff"));
    } catch (e) {
      say(t("dns.failed", { error: why(e) }));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Panel
      icon={Globe}
      title={t("dns.title")}
      sub={
        views
          ? views.length === 0
            ? t("dns.noAdapters")
            : views.map((v) => v.interface.name).join(" · ")
          : error
            ? t("dns.loadFailed", { error: why(error) })
            : t("common.loading")
      }
    >
      <p className="mb-3 text-[12px] leading-relaxed text-mute">{t("dns.note")}</p>
      <div className="grid grid-cols-2 gap-2">
        {CHOICES.map((choice) => {
          const active = current === choice;
          return (
            <button
              key={choice}
              type="button"
              disabled={busy || !views || views.length === 0}
              onClick={() => void choose(choice)}
              aria-pressed={active}
              className={`skew px-4 py-2.5 text-left transition-colors disabled:cursor-not-allowed disabled:opacity-50 ${
                active ? "bg-lime text-onlime" : "bg-raised hover:bg-[#2a2a2a]"
              }`}
            >
              <span className="unskew block">
                <span className="display block text-[14px]">{t(`dns.${choice}`)}</span>
                <span className={`block text-[11px] ${active ? "opacity-70" : "text-mute"}`}>
                  {choice === "adguard" ? t("dns.adguardNote") : DNS_SHOWN[choice]}
                </span>
              </span>
            </button>
          );
        })}
      </div>
      <div className="mt-3 flex items-start gap-4 border-t border-line pt-3">
        <LockKey size={20} className={`mt-0.5 shrink-0 ${encrypted ? "text-lime" : "text-mute"}`} />
        <div className="min-w-0 flex-1">
          <div className="text-[14px] font-medium">{t("dns.encrypt")}</div>
          <div className="text-[12px] leading-relaxed text-mute">
            {t(canEncrypt ? "dns.encryptNote" : "dns.encryptNeedsChoice")}
          </div>
        </div>
        <Toggle
          on={encrypted}
          disabled={busy || !canEncrypt}
          onChange={(on) => void encrypt(on)}
          label={t("dns.encrypt")}
        />
      </div>
      {views && current === null && views.length > 0 && (
        <p className="mt-3 text-[12px] text-warn">
          {t("dns.custom", {
            list: views
              .flatMap((v) => v.servers.flatMap(([, s]) => s ?? []))
              .join(", "),
          })}
        </p>
      )}
    </Panel>
  );
}

function Cleanup({
  api,
  trial,
  say,
}: {
  api: Api;
  trial: boolean;
  say: (text: string) => void;
}) {
  const { t, why } = useI18n();
  const [found, setFound] = useState<Found[] | null>(null);
  const [scanning, setScanning] = useState(false);
  const [picked, setPicked] = useState<Set<Spot>>(
    () => new Set(SPOTS.filter((s) => !UNPICKED.includes(s))),
  );
  const [confirm, setConfirm] = useState(false);
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<Cleaned[] | null>(null);
  const [weekly, setWeekly] = useState<boolean | null>(null);

  useEffect(() => {
    api.about().then((about) => setWeekly(about.cleanup_weekly), () => {});
  }, [api]);

  const setWeeklyOn = async (on: boolean) => {
    try {
      await api.setCleanupWeekly(on);
      setWeekly(on);
      say(t(on ? "cleanup.weeklyOn" : "cleanup.weeklyOff"));
    } catch (e) {
      say(t("cleanup.weeklyFailed", { error: why(e) }));
    }
  };

  const scan = async () => {
    setScanning(true);
    try {
      setFound(await api.cleanupScan());
    } catch (e) {
      say(t("cleanup.scanFailed", { error: why(e) }));
    } finally {
      setScanning(false);
    }
  };

  const shown = SPOTS.flatMap((spot) => found?.filter((f) => f.spot === spot) ?? []);
  const chosen = shown.filter((f) => picked.has(f.spot) && f.bytes > 0);
  const total = chosen.reduce((n, f) => n + f.bytes, 0);

  const run = async () => {
    setConfirm(false);
    setRunning(true);
    try {
      const cleaned = await api.cleanupRun(chosen.map((f) => f.spot));
      setResult(cleaned);
      const freed = cleaned.reduce((n, c) => n + c.freed, 0);
      say(t("cleanup.done", { size: size(t, freed) }));
      setFound(await api.cleanupScan());
    } catch (e) {
      say(t("cleanup.failed", { error: why(e) }));
    } finally {
      setRunning(false);
    }
  };

  const toggle = (spot: Spot) =>
    setPicked((prev) => {
      const next = new Set(prev);
      if (next.has(spot)) next.delete(spot);
      else next.add(spot);
      return next;
    });

  return (
    <Panel
      icon={Broom}
      title={t("cleanup.title")}
      sub={t("cleanup.sub")}
      wide
      aside={
        <SkewButton tone="ghost" onClick={() => void scan()} disabled={scanning || running}>
          <ArrowsClockwise size={15} weight="bold" className={scanning ? "animate-spin" : ""} />{" "}
          {found ? t("cleanup.rescan") : t("cleanup.scan")}
        </SkewButton>
      }
    >
      {!found ? (
        <p className="text-[13px] text-mute">
          {scanning ? t("cleanup.scanning") : t("cleanup.intro")}
        </p>
      ) : (
        <>
          <ul className="grid gap-x-8 md:grid-cols-2">
            {shown.map((f) => {
              const empty = f.bytes === 0;
              const done = result?.find((r) => r.spot === f.spot);
              return (
                <li key={f.spot} className="flex items-center gap-3 border-t border-line py-2.5">
                  <input
                    type="checkbox"
                    checked={picked.has(f.spot) && !empty}
                    disabled={empty || running}
                    onChange={() => toggle(f.spot)}
                    aria-label={t(`spot.${f.spot}`)}
                    className="h-4 w-4 accent-[#C6F432]"
                  />
                  <div className="min-w-0 flex-1">
                    <div className={`text-[14px] font-medium ${empty ? "text-mute" : ""}`}>
                      {t(`spot.${f.spot}`)}
                    </div>
                    <div className="text-[12px] text-mute">
                      {done?.error
                        ? t("cleanup.spotFailed", { error: done.error })
                        : done && done.skipped > 0
                          ? t("cleanup.skipped", { n: done.skipped })
                          : t(`spot.${f.spot}.note`)}
                    </div>
                  </div>
                  <span className={`display text-[15px] ${empty ? "text-mute" : "text-fg"}`}>
                    {empty ? "—" : size(t, f.bytes)}
                  </span>
                </li>
              );
            })}
          </ul>
          <div className="mt-4 flex items-center gap-5 border-t border-line pt-4">
            <div className="text-[13px] text-mute">
              {trial ? (
                <span className="flex items-center gap-2 text-warn">
                  <Warning size={16} weight="fill" /> {t("cleanup.trial")}
                </span>
              ) : (
                t("cleanup.forGood")
              )}
            </div>
            <div className="ml-auto px-2">
              <SkewButton
                onClick={() => setConfirm(true)}
                disabled={trial || running || total === 0}
              >
                <Broom size={16} weight="bold" />{" "}
                {running ? t("cleanup.running") : t("cleanup.run", { size: size(t, total) })}
              </SkewButton>
            </div>
          </div>
        </>
      )}
      <div className="mt-4 flex items-start gap-4 border-t border-line pt-4">
        <CalendarCheck size={20} className={`mt-0.5 shrink-0 ${weekly ? "text-lime" : "text-mute"}`} />
        <div className="min-w-0 flex-1">
          <div className="text-[14px] font-medium">{t("cleanup.weekly")}</div>
          <div className="text-[12px] leading-relaxed text-mute">
            {t(trial ? "cleanup.weeklyTrial" : "cleanup.weeklyNote")}
          </div>
        </div>
        <Toggle
          on={weekly ?? false}
          disabled={weekly === null || trial}
          onChange={(on) => void setWeeklyOn(on)}
          label={t("cleanup.weekly")}
        />
      </div>
      <Modal
        open={confirm}
        danger
        title={t("cleanup.confirmTitle")}
        onClose={() => setConfirm(false)}
        footer={
          <>
            <button
              type="button"
              onClick={() => setConfirm(false)}
              className="text-[13px] text-mute hover:text-fg"
            >
              {t("common.cancel")}
            </button>
            <SkewButton tone="danger" onClick={() => void run()}>
              {t("cleanup.confirm", { size: size(t, total) })}
            </SkewButton>
          </>
        }
      >
        <p className="text-[14px] leading-relaxed">{t("cleanup.confirmText")}</p>
        <ul className="mt-4 text-[13px] text-mute">
          {chosen.map((f) => (
            <li key={f.spot} className="flex justify-between border-t border-line py-2">
              <span>{t(`spot.${f.spot}`)}</span>
              <span className="text-fg">{size(t, f.bytes)}</span>
            </li>
          ))}
        </ul>
        {chosen.some((f) => f.spot === "windows_old") && (
          <p className="mt-4 flex gap-2 text-[13px] text-danger">
            <Warning size={18} weight="fill" className="shrink-0" />
            {t("cleanup.windowsOldWarning")}
          </p>
        )}
      </Modal>
    </Panel>
  );
}

function Programs({
  api,
  trial,
  say,
}: {
  api: Api;
  trial: boolean;
  say: (text: string) => void;
}) {
  const { t, why } = useI18n();
  const [list, setList] = useState<InstalledProgram[] | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [query, setQuery] = useState("");
  const [confirm, setConfirm] = useState<InstalledProgram | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);

  const load = () =>
    api.installedPrograms().then(
      (found) => {
        setList(found);
        setError(null);
      },
      (e) => setError(e),
    );
  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api]);

  const remove = async (program: InstalledProgram) => {
    setConfirm(null);
    setRemoving(program.key);
    try {
      await api.uninstallProgram(program);
      say(t("programs.removed", { name: program.name }));
    } catch (e) {
      say(t("programs.failed", { name: program.name, error: why(e) }));
    } finally {
      setRemoving(null);
      void load();
    }
  };

  const needle = query.trim().toLowerCase();
  const shown = (list ?? []).filter(
    (p) => !needle || p.name.toLowerCase().includes(needle) || (p.publisher ?? "").toLowerCase().includes(needle),
  );
  return (
    <Panel
      icon={Trash}
      title={t("programs.title")}
      sub={
        list
          ? t("programs.count", { n: list.length })
          : error
            ? t("programs.loadFailed", { error: why(error) })
            : t("common.loading")
      }
      wide
      aside={
        <label className="field skew h-8 w-56 px-3">
          <span className="unskew flex h-full items-center gap-2">
            <MagnifyingGlass size={15} />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t("programs.search")}
              className="w-full bg-transparent text-[13px] text-fg placeholder:text-mute"
            />
          </span>
        </label>
      }
    >
      <p className="mb-3 text-[12px] leading-relaxed text-mute">
        {trial ? (
          <span className="flex items-center gap-2 text-warn">
            <Warning size={16} weight="fill" /> {t("programs.trial")}
          </span>
        ) : (
          t("programs.note")
        )}
      </p>
      <ul className="scroll-area grid max-h-[460px] gap-x-8 pr-2 md:grid-cols-2">
        {shown.map((program) => (
          <li key={`${program.root}/${program.key}`} className="flex items-center gap-3 border-t border-line py-2.5">
            <div className="min-w-0 flex-1">
              <div className="truncate text-[14px] font-medium" title={program.name}>
                {program.name}
              </div>
              <div className="truncate text-[12px] text-mute">
                {[program.publisher, program.version, program.size_kb ? size(t, program.size_kb * 1024) : null]
                  .filter(Boolean)
                  .join(" · ")}
              </div>
            </div>
            <button
              type="button"
              onClick={() => setConfirm(program)}
              disabled={trial || removing !== null}
              className="shrink-0 px-2 text-[13px] text-mute transition-colors hover:text-danger disabled:cursor-not-allowed disabled:opacity-40 disabled:hover:text-mute"
            >
              {removing === program.key ? t("programs.removing") : t("programs.remove")}
            </button>
          </li>
        ))}
      </ul>
      {list && shown.length === 0 && <p className="text-[13px] text-mute">{t("search.empty")}</p>}
      <Modal
        open={confirm !== null}
        danger
        title={t("programs.confirmTitle", { name: confirm?.name ?? "" })}
        onClose={() => setConfirm(null)}
        footer={
          <>
            <button type="button" onClick={() => setConfirm(null)} className="text-[13px] text-mute hover:text-fg">
              {t("common.cancel")}
            </button>
            <SkewButton tone="danger" onClick={() => confirm && void remove(confirm)}>
              {t("programs.confirm")}
            </SkewButton>
          </>
        }
      >
        <p className="text-[14px] leading-relaxed">{t("programs.confirmText")}</p>
      </Modal>
    </Panel>
  );
}

function AboutPanel({
  api,
  trial,
  say,
}: {
  api: Api;
  trial: boolean;
  say: (text: string) => void;
}) {
  const { t, why } = useI18n();
  const [about, setAbout] = useState<About | null>(null);

  useEffect(() => {
    api.about().then(setAbout, () => {});
  }, [api]);

  const setUpdates = async (on: boolean) => {
    try {
      await api.setCheckUpdates(on);
      setAbout((a) => a && { ...a, check_updates: on });
    } catch (e) {
      say(why(e));
    }
  };
  const setWatch = async (on: boolean) => {
    try {
      await api.setWatchAtLogon(on);
      setAbout((a) => a && { ...a, watch_at_logon: on });
      say(t(on ? "about.watchOn" : "about.watchOff"));
    } catch (e) {
      say(t("about.watchFailed", { error: why(e) }));
    }
  };

  return (
    <Panel
      icon={Info}
      title={t("about.title")}
      sub={about ? t("about.version", { version: about.version }) : t("common.loading")}
    >
      <div className="flex items-start gap-4 border-t border-line py-3">
        <ArrowsClockwise size={20} className="mt-0.5 shrink-0 text-mute" />
        <div className="min-w-0 flex-1">
          <div className="text-[14px] font-medium">{t("about.updates")}</div>
          <div className="text-[12px] leading-relaxed text-mute">
            {t(about?.managed ? "about.updatesManaged" : about?.installed === false ? "about.updatesPortable" : "about.updatesNote")}
          </div>
        </div>
        <Toggle
          on={about?.check_updates ?? false}
          disabled={!about}
          onChange={(on) => void setUpdates(on)}
          label={t("about.updates")}
        />
      </div>
      <div className="flex items-start gap-4 border-t border-line py-3">
        <Eye size={20} className="mt-0.5 shrink-0 text-mute" />
        <div className="min-w-0 flex-1">
          <div className="text-[14px] font-medium">{t("about.watch")}</div>
          <div className="text-[12px] leading-relaxed text-mute">
            {t(trial ? "about.watchTrial" : "about.watchNote")}
          </div>
        </div>
        <Toggle
          on={about?.watch_at_logon ?? false}
          disabled={!about || trial}
          onChange={(on) => void setWatch(on)}
          label={t("about.watch")}
        />
      </div>
    </Panel>
  );
}
