// Everything installed, any of it removable by its own uninstaller.

import { useEffect, useState } from "react";
import { MagnifyingGlass, Trash, Warning } from "@phosphor-icons/react";
import type { InstalledProgram } from "../../api";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { size } from "../../lib/format";
import { Modal, SkewButton } from "../../ui";
import Panel from "./Panel";

export default function ProgramsPanel() {
  const { t, why } = useI18n();
  const { api, say, snap } = useApp();
  const trial = snap.trial;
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
