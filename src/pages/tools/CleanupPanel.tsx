// Disk cleanup: what can go, how big it is, and a weekly run. Nothing here
// can be undone, so it asks first.

import { useEffect, useState } from "react";
import { ArrowsClockwise, Broom, CalendarCheck, Warning } from "@phosphor-icons/react";
import type { Cleaned, Found, Spot } from "../../api";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { size } from "../../lib/format";
import { Modal, SkewButton, Toggle } from "../../ui";
import Panel from "./Panel";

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

export default function CleanupPanel() {
  const { t, why } = useI18n();
  const { api, say, snap } = useApp();
  const trial = snap.trial;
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
