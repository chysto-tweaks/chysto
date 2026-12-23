// What is running on this computer, by program. A program with a window is
// asked to close; anything ended by force is confirmed first, because what was
// not saved in it is lost. Parts of Windows are only shown.

import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowLeft, FileMagnifyingGlass, MagnifyingGlass, Warning } from "@phosphor-icons/react";
import type { FileHolders, ProcessGroup, ProcessId, ProcessView } from "../../api";
import { useApp } from "../../app/AppContext";
import type { ProcessTab } from "../../app/page";
import { useI18n } from "../../i18n";
import { gb, shortName } from "../../lib/format";
import { Modal, SkewButton } from "../../ui";
import HoldersModal from "./HoldersModal";
import { GroupRow, LoneRow, ProcessHeads } from "./ProcessRow";
import { useProcesses } from "./useProcesses";

const TABS: ProcessTab[] = ["apps", "hung", "leftover", "system"];

/** What waits for a "yes" before it is ended by force. */
interface Asked {
  ids: ProcessId[];
  name: string;
  /** It was asked to close and is still there. */
  stayed: boolean;
}

export default function ProcessesPage() {
  const { t, why } = useI18n();
  const { api, snap, usage, say, setPage, setJournal, processTab: tab, setProcessTab: setTab } = useApp();
  const { found, error, refresh } = useProcesses(api);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<"ram" | "cpu">("ram");
  const [busy, setBusy] = useState(false);
  const [asked, setAsked] = useState<Asked | null>(null);
  const [restart, setRestart] = useState(false);
  const [file, setFile] = useState<FileHolders | null>(null);
  const locked = snap.trial || busy;

  const groups = found?.groups ?? [];
  const lone = (pick: (p: ProcessView) => boolean) =>
    groups
      .filter((g) => g.kind === "app")
      .flatMap((group) => group.processes.filter(pick).map((process) => ({ group, process })));
  const hung = lone((p) => p.hung);
  const leftover = lone((p) => p.leftover);

  // Rows keep their places while the pointer is over them: a list that moves
  // under the hand ends the wrong program.
  const order = useRef<string[]>([]);
  const held = useRef(false);
  const shown = useMemo(() => {
    const needle = query.trim().toLowerCase();
    const rows = groups
      .filter((g) => (g.kind === "app") === (tab === "apps"))
      .filter((g) => !needle || [g.name, g.exe, g.publisher ?? ""].some((text) => text.toLowerCase().includes(needle)));
    const by = (g: ProcessGroup) => (sort === "ram" ? g.ram : (g.cpu_pct ?? 0));
    rows.sort((a, b) => by(b) - by(a) || b.ram - a.ram);
    if (held.current) {
      const place = new Map(order.current.map((id, i) => [id, i]));
      rows.sort((a, b) => (place.get(a.id) ?? Infinity) - (place.get(b.id) ?? Infinity) || 0);
    }
    order.current = rows.map((g) => g.id);
    return rows;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [found, query, sort, tab]);

  const end = async (ids: ProcessId[], name: string, force: boolean) => {
    setAsked(null);
    setBusy(true);
    try {
      const { left } = await api.endProcesses(
        ids.map(({ pid, started }) => ({ pid, started })),
        force,
      );
      const running = left.filter((p) => p.reason === "running");
      const refused = left.find((p) => p.reason !== "running");
      if (refused) say(t(`proc.left.${refused.reason}`, { name: refused.name }));
      else if (running.length === 0) say(t("proc.ended", { name }));
      else if (force) say(t("proc.left.running", { name }));
      else setAsked({ ids: running, name, stayed: true });
      if (left.length === 0)
        setFile((f) => f && { ...f, holders: f.holders.filter((h) => !ids.some((id) => id.pid === h.pid)) });
    } catch (e) {
      say(t("proc.failed", { name, error: why(e) }));
    } finally {
      setBusy(false);
      void refresh();
    }
  };

  /** A program with a window is asked to close; the rest needs a "yes" first. */
  const endOf = (group: ProcessGroup, processes: ProcessView[]) => {
    const all = processes.length === group.processes.length;
    if (all && group.windowed && !processes.some((p) => p.hung)) void end(processes, group.name, false);
    else setAsked({ ids: processes, name: group.name, stayed: false });
  };

  // A large program may need longer to close than CHYSTO waits: once it is
  // gone, the question whether to end it by force goes too.
  useEffect(() => {
    if (!asked?.stayed || !found) return;
    const there = new Set(found.groups.flatMap((g) => g.processes.map((p) => `${p.pid}/${p.started}`)));
    if (asked.ids.some((id) => there.has(`${id.pid}/${id.started}`))) return;
    setAsked(null);
    say(t("proc.ended", { name: asked.name }));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [found, asked]);

  const noStartup = async (group: ProcessGroup) => {
    if (!group.startup) return;
    const { name } = group.startup;
    try {
      const recorded = await api.setStartup(group.startup, false);
      setJournal(recorded.journal);
      say(t("startup.offToast", { name: shortName(name) }));
    } catch (e) {
      say(t("startup.failed", { error: why(e) }));
    } finally {
      void refresh();
    }
  };

  const restartExplorer = async () => {
    setRestart(false);
    setBusy(true);
    try {
      await api.restartExplorer();
      say(t("proc.restarted"));
    } catch (e) {
      say(t("proc.restartFailed", { error: why(e) }));
    } finally {
      setBusy(false);
      void refresh();
    }
  };

  const pickFile = async () => {
    try {
      const answer = await api.fileHolders();
      if (answer) setFile(answer);
    } catch (e) {
      say(t("holders.failed", { error: why(e) }));
    }
  };

  const badge: Partial<Record<ProcessTab, number>> = { hung: hung.length, leftover: leftover.length };
  const programs = groups.filter((g) => g.kind === "app").length;
  const list = tab === "hung" ? hung : leftover;

  return (
    <section className="flex min-w-0 flex-1 flex-col px-8 pt-7">
      <div className="mb-5 flex items-center gap-4">
        <button
          type="button"
          onClick={() => setPage("settings")}
          aria-label={t("proc.back")}
          title={t("proc.back")}
          className="text-mute transition-colors hover:text-lime"
        >
          <ArrowLeft size={22} weight="bold" />
        </button>
        <h1 className="display text-[26px]">{t("proc.title")}</h1>
        <div className="ml-auto flex items-center gap-4 pr-2">
          <label className="field skew h-10 w-56 px-3">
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
          <SkewButton tone="ghost" onClick={() => void pickFile()}>
            <FileMagnifyingGlass size={16} weight="bold" /> {t("holders.button")}
          </SkewButton>
        </div>
      </div>

      <div className="mb-5 grid grid-cols-3 gap-3">
        <Tile
          label={t("live.ram")}
          value={usage ? gb(usage.ram_mb) : "–"}
          rest={usage ? `${t("live.of")} ${gb(usage.ram_total_mb)} ${t("live.gb")}` : undefined}
          share={usage && usage.ram_total_mb > 0 ? usage.ram_mb / usage.ram_total_mb : 0}
        />
        <Tile
          label={t("proc.cpuTile")}
          value={found?.cpu_pct == null ? "–" : `${Math.round(found.cpu_pct)}%`}
          share={(found?.cpu_pct ?? 0) / 100}
        />
        <div className="bg-panel px-5 py-4">
          <div className="text-[13px] text-mute">{t("proc.countTile")}</div>
          <div className="display mt-1 text-[19px]">{found ? found.count : "–"}</div>
          <div className="mt-1 text-[12px] text-mute">{found && t("proc.programs", { n: programs })}</div>
        </div>
      </div>

      <div className="mb-3 flex items-center gap-1.5" role="group" aria-label={t("proc.title")}>
        {TABS.map((id) => (
          <button
            key={id}
            type="button"
            onClick={() => setTab(id)}
            aria-pressed={tab === id}
            className={`skew h-8 px-4 transition-colors ${tab === id ? "bg-lime text-onlime" : "text-mute hover:text-fg"}`}
          >
            <span className="unskew display flex items-center text-[13px]">
              {t(`proc.tab.${id}`)}
              {!!badge[id] && <span className="ml-1.5 opacity-60">{badge[id]}</span>}
            </span>
          </button>
        ))}
        {tab === "hung" && hung.length > 1 && (
          <div className="ml-auto pr-2">
            <SkewButton
              tone="danger"
              disabled={locked}
              onClick={() =>
                setAsked({
                  ids: hung.map((h) => h.process),
                  name: [...new Set(hung.map((h) => h.group.name))].join(", "),
                  stayed: false,
                })
              }
            >
              {t("proc.endAll")}
            </SkewButton>
          </div>
        )}
      </div>

      <p className="mb-4 max-w-[760px] text-[12px] leading-relaxed text-mute">
        {t(`proc.note.${tab}`)}
        {snap.trial && (
          <span className="mt-1 flex items-center gap-2 text-warn">
            <Warning size={16} weight="fill" /> {t("proc.trial")}
          </span>
        )}
      </p>

      {error !== null && <p className="mb-3 text-[13px] text-warn">{t("proc.loadFailed", { error: why(error) })}</p>}
      {!found && error === null && <p className="text-[13px] text-mute">{t("common.loading")}</p>}

      {found && (
        <>
          <ProcessHeads sort={sort} setSort={setSort} />
          <ul
            className="scroll-area min-h-0 flex-1 pb-6 [scrollbar-gutter:stable]"
            onPointerEnter={() => (held.current = true)}
            onPointerLeave={() => (held.current = false)}
          >
            {tab === "apps" || tab === "system"
              ? shown.map((group) => (
                  <GroupRow
                    key={group.id}
                    group={group}
                    locked={locked}
                    onEnd={(processes) => endOf(group, processes)}
                    onRestart={() => setRestart(true)}
                    onNoStartup={() => void noStartup(group)}
                  />
                ))
              : list.map(({ group, process }) => (
                  <LoneRow
                    key={`${process.pid}/${process.started}`}
                    group={group}
                    process={process}
                    locked={locked}
                    onEnd={() => setAsked({ ids: [process], name: group.name, stayed: false })}
                  />
                ))}
            {(tab === "apps" || tab === "system" ? shown : list).length === 0 && (
              <li className="border-t border-line py-4 text-[13px] text-mute">
                {tab === "hung"
                  ? t("proc.noHung")
                  : tab === "leftover"
                    ? found.leftovers_in > 0
                      ? t("proc.watching", { n: found.leftovers_in })
                      : t("proc.noLeftover")
                    : t("search.empty")}
              </li>
            )}
          </ul>
        </>
      )}

      <HoldersModal
        file={asked ? null : file}
        locked={locked}
        onEnd={(holder) => setAsked({ ids: [holder], name: holder.name, stayed: false })}
        onAgain={() => void pickFile()}
        onClose={() => setFile(null)}
      />
      <Modal
        open={asked !== null}
        danger
        title={t(asked?.stayed ? "proc.stayedTitle" : "proc.askTitle", { name: short(asked?.name ?? "") })}
        onClose={() => setAsked(null)}
        footer={
          <>
            <button type="button" onClick={() => setAsked(null)} className="text-[13px] text-mute hover:text-fg">
              {t("common.cancel")}
            </button>
            <SkewButton tone="danger" onClick={() => asked && void end(asked.ids, asked.name, true)}>
              {t("proc.force")}
            </SkewButton>
          </>
        }
      >
        <p className="text-[14px] leading-relaxed">
          {asked && t(asked.stayed ? "proc.stayedText" : "proc.askText", { name: asked.name })}
        </p>
        {asked && asked.ids.length > 1 && (
          <p className="mt-3 text-[13px] text-mute">{t("proc.askCount", { n: asked.ids.length })}</p>
        )}
      </Modal>
      <Modal
        open={restart}
        title={t("proc.restartTitle")}
        onClose={() => setRestart(false)}
        footer={
          <>
            <button type="button" onClick={() => setRestart(false)} className="text-[13px] text-mute hover:text-fg">
              {t("common.cancel")}
            </button>
            <SkewButton onClick={() => void restartExplorer()}>{t("proc.restart")}</SkewButton>
          </>
        }
      >
        <p className="text-[14px] leading-relaxed">{t("proc.restartText")}</p>
      </Modal>
    </section>
  );
}

/** A dialog's title holds one line: many names are cut. */
const short = (name: string) => (name.length > 34 ? `${name.slice(0, 33).trimEnd()}…` : name);

function Tile({ label, value, rest, share }: { label: string; value: string; rest?: string; share: number }) {
  const hot = share > 0.9;
  return (
    <div className="bg-panel px-5 py-4">
      <div className="text-[13px] text-mute">{label}</div>
      <div className="mt-1 text-[13px] text-mute">
        <span className={`display text-[19px] ${hot ? "text-warn" : "text-lime"}`}>{value}</span> {rest}
      </div>
      <div className={`mt-2 h-1.5 rounded-full ${hot ? "bg-warn/20" : "bg-lime/15"}`}>
        <div
          className={`h-full rounded-full transition-[width] duration-700 ${hot ? "bg-warn" : "bg-lime"}`}
          style={{ width: `${Math.min(1, share) * 100}%` }}
        />
      </div>
    </div>
  );
}
