// The column on the right of Settings: the live gauge, the chosen preset and
// what applying it would change.

import { CaretRight, ShieldCheck } from "@phosphor-icons/react";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { gb } from "../../lib/format";
import { SkewButton } from "../../ui";

export default function SidePanel() {
  const { t, loc, why } = useI18n();
  const { snap, usage, sel, say, setPage, setProcessTab, onElevate, journalProblem } = useApp();
  const { steps, summary, turnOn, turnOff } = sel;
  const activePreset = snap.presets.find((p) => p.id === sel.preset);
  return (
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
          <button
            type="button"
            onClick={() => {
              setProcessTab("apps");
              setPage("processes");
            }}
            className="mt-4 flex w-full items-center justify-between border-t border-line pt-3 text-[13px] font-semibold text-mute transition-colors hover:text-lime"
          >
            {t("live.details")} <CaretRight size={14} weight="bold" />
          </button>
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
          onClick={() => sel.setReview(true)}
        >
          {t("side.show")}{" "}
          <span className="text-lime">({steps.length})</span>
        </SkewButton>
        <button
          type="button"
          disabled={sel.choice.size === 0}
          onClick={sel.reset}
          className="text-[13px] text-mute hover:text-fg disabled:opacity-40 disabled:hover:text-mute"
        >
          {t("side.reset")}
        </button>
      </div>
    </aside>
  );
}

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
