// The journal: every run, newest first, each with its rollback.

import { ArrowCounterClockwise } from "@phosphor-icons/react";
import type { Session } from "../../api";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { signed } from "../../lib/format";
import { Mark, SkewButton } from "../../ui";

export default function JournalPage() {
  const { t } = useI18n();
  const { snap } = useApp();
  return (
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
        snap.journal.map((s) => <SessionRow key={s.id} session={s} />)
      )}
    </section>
  );
}

function SessionRow({ session: s }: { session: Session }) {
  const i18n = useI18n();
  const { t } = i18n;
  const { titles, sel } = useApp();
  const { byId } = titles;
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
    <div className="flex max-w-[820px] items-center gap-5 border-b border-line py-4">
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
          {s.entries.map(titles.entryTitle).join(", ")}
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
        <SkewButton tone="ghost" onClick={() => sel.revert(s)}>
          <ArrowCounterClockwise size={15} weight="bold" />{" "}
          {t("journal.revert")}
        </SkewButton>
      )}
    </div>
  );
}
