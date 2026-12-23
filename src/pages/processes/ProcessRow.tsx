// One program with everything it runs, or a single process in the lists of
// hung and left over ones.

import { useState } from "react";
import { CaretDown, CaretRight } from "@phosphor-icons/react";
import type { ProcessGroup, ProcessView } from "../../api";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { shortName, size } from "../../lib/format";
import ProcessIcon from "./ProcessIcon";

const COLUMNS = "grid grid-cols-[minmax(0,1fr)_64px_88px_156px] items-center gap-3";

const percent = (share: number | null) => (share === null ? "–" : `${Math.round(share)}%`);

export function ProcessHeads({ sort, setSort }: { sort: "ram" | "cpu"; setSort: (sort: "ram" | "cpu") => void }) {
  const { t } = useI18n();
  const head = (id: "ram" | "cpu") => (
    <button
      type="button"
      onClick={() => setSort(id)}
      aria-pressed={sort === id}
      className={`text-right text-[12px] transition-colors ${sort === id ? "font-semibold text-lime" : "text-mute hover:text-fg"}`}
    >
      {t(`proc.${id}`)}
    </button>
  );
  return (
    <div className={`${COLUMNS} pb-2 pr-5`}>
      <span className="text-[12px] text-mute">{t("proc.program")}</span>
      {head("cpu")}
      {head("ram")}
      <span />
    </div>
  );
}

/** Fills with red under the pointer when it closes something, with lime when it does not. */
export function RowButton({
  label,
  onClick,
  disabled,
  tone = "danger",
}: {
  label: string;
  onClick: () => void;
  disabled: boolean;
  tone?: "danger" | "lime";
}) {
  const { t } = useI18n();
  const { snap } = useApp();
  const hover =
    tone === "danger"
      ? "enabled:hover:border-danger enabled:hover:bg-danger enabled:hover:text-ink"
      : "enabled:hover:border-lime enabled:hover:bg-lime enabled:hover:text-onlime";
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      title={snap.trial ? t("proc.trial") : undefined}
      className={`skew h-8 shrink-0 border border-line px-4 text-fg transition-colors disabled:cursor-not-allowed disabled:opacity-35 ${hover}`}
    >
      <span className="unskew inline-block whitespace-nowrap text-[13px] font-medium">{label}</span>
    </button>
  );
}

/** A program: one line for all its processes, which open under it. */
export function GroupRow({
  group,
  locked,
  onEnd,
  onRestart,
  onNoStartup,
}: {
  group: ProcessGroup;
  /** Nothing can be ended now: trial mode, or something is being ended already. */
  locked: boolean;
  onEnd: (processes: ProcessView[]) => void;
  onRestart: () => void;
  onNoStartup: () => void;
}) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const many = group.processes.length > 1;
  const hung = group.processes.some((p) => p.hung);
  const Caret = open ? CaretDown : CaretRight;
  const about = [
    many ? t("proc.count", { n: group.processes.length }) : group.name === group.exe ? null : group.exe,
    group.publisher,
  ].filter(Boolean);
  return (
    <li className="border-t border-line">
      <div className={`${COLUMNS} py-2.5 pr-2`}>
        <div className="flex min-w-0 items-center gap-2.5">
          <button
            type="button"
            onClick={() => setOpen(!open)}
            disabled={!many}
            aria-expanded={many ? open : undefined}
            aria-label={t(open ? "proc.fold" : "proc.unfold", { name: group.name })}
            className={`shrink-0 text-mute hover:text-fg ${many ? "" : "invisible"}`}
          >
            <Caret size={13} weight="bold" />
          </button>
          <ProcessIcon path={group.path} name={group.name} />
          <div className="min-w-0">
            <div className="truncate text-[14px] font-medium" title={group.path ?? group.exe}>
              {group.name}
            </div>
            <div className="flex min-w-0 items-center gap-1.5 text-[12px] text-mute">
              {hung ? (
                <span className="text-warn">{t("proc.notAnswering")}</span>
              ) : (
                <span className="truncate">{about.join(" · ")}</span>
              )}
              {group.startup?.enabled && (
                <button
                  type="button"
                  onClick={onNoStartup}
                  title={t("proc.noStartupHint", { name: shortName(group.startup.name) })}
                  className="shrink-0 rounded-[3px] border border-line px-1.5 text-[11px] transition-colors hover:border-lime/50 hover:text-lime"
                >
                  {t("proc.noStartup")}
                </button>
              )}
            </div>
          </div>
        </div>
        <span className={`text-right text-[13px] ${(group.cpu_pct ?? 0) >= 25 ? "text-warn" : "text-mute"}`}>
          {percent(group.cpu_pct)}
        </span>
        <span className="display text-right text-[13px]">{size(t, group.ram)}</span>
        <div className="flex justify-end">
          {group.kind === "app" ? (
            <RowButton
              label={t(group.windowed && !hung ? "proc.close" : "proc.end")}
              onClick={() => onEnd(group.processes)}
              disabled={locked}
            />
          ) : group.kind === "explorer" ? (
            <RowButton label={t("proc.restart")} onClick={onRestart} disabled={locked} tone="lime" />
          ) : (
            <span className="px-2 text-[12px] text-mute/70" title={t("proc.protectedHint")}>
              {t("proc.protected")}
            </span>
          )}
        </div>
      </div>
      {open && many && (
        <ul className="mb-2 ml-[54px]">
          {group.processes.map((p) => (
            <li key={`${p.pid}/${p.started}`} className={`${COLUMNS} py-1 pr-2 text-[12px] text-mute`}>
              <span className={p.hung ? "text-warn" : ""}>
                {t("proc.pid", { pid: p.pid })}
                {p.hung && ` · ${t("proc.notAnswering")}`}
              </span>
              <span className="text-right">{percent(p.cpu_pct)}</span>
              <span className="text-right">{size(t, p.ram)}</span>
              <span className="flex justify-end">
                {group.kind === "app" && (
                  <RowButton label={t("proc.end")} onClick={() => onEnd([p])} disabled={locked} />
                )}
              </span>
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}

/** One process that is hung or looks left over. */
export function LoneRow({
  group,
  process,
  locked,
  onEnd,
}: {
  group: ProcessGroup;
  process: ProcessView;
  locked: boolean;
  onEnd: () => void;
}) {
  const { t, date, time } = useI18n();
  const since = process.started / 1000;
  return (
    <li className={`${COLUMNS} border-t border-line py-2.5 pr-2`}>
      <div className="flex min-w-0 items-center gap-2.5">
        <ProcessIcon path={group.path} name={group.name} />
        <div className="min-w-0">
          <div className="truncate text-[14px] font-medium" title={group.path ?? group.exe}>
            {group.name}
          </div>
          <div className="truncate text-[12px] text-mute">
            {group.exe} · {t("proc.pid", { pid: process.pid })} · {t("proc.since", { date: date(since), time: time(since) })}
          </div>
        </div>
      </div>
      <span className="text-right text-[13px] text-mute">{percent(process.cpu_pct)}</span>
      <span className="display text-right text-[13px]">{size(t, process.ram)}</span>
      <div className="flex justify-end">
        <RowButton label={t("proc.end")} onClick={onEnd} disabled={locked} />
      </div>
    </li>
  );
}
