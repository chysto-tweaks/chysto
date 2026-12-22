// Apps: the catalog to pick from, grouped by category, installed through winget.

import { ArrowsClockwise, Check, MagnifyingGlass } from "@phosphor-icons/react";
import type { AppEntry } from "../../api";
import { useApp } from "../../app/AppContext";
import { useI18n } from "../../i18n";
import { groupBy } from "../../lib/format";
import { AppIcon } from "../../ui";

export default function AppsPage() {
  const i18n = useI18n();
  const { t, why } = i18n;
  const { snap, apps } = useApp();
  const { appQuery, setAppQuery, installedError } = apps;

  const q = appQuery.trim().toLowerCase();
  const shownApps = q
    ? snap.apps.filter((a) =>
        `${a.name} ${a.note.uk} ${a.note.en} ${a.id}`
          .toLowerCase()
          .includes(q),
      )
    : snap.apps;

  return (
    <section className="scroll-area flex-1 px-8 py-7">
      <div className="mb-2 flex items-center gap-4">
        <h1 className="display text-[26px]">{t("apps.title")}</h1>
        <button
          type="button"
          onClick={apps.openUpdates}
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
              {items.map((a) => (
                <AppTile key={a.id} app={a} />
              ))}
            </div>
          </div>
        ),
      )}
    </section>
  );
}

function AppTile({ app: a }: { app: AppEntry }) {
  const { t, loc } = useI18n();
  const { apps } = useApp();
  const here = apps.isInstalled(a.id);
  const on = apps.apps.has(a.id);
  return (
    <button
      type="button"
      onClick={() => apps.toggleApp(a.id)}
      disabled={here || apps.installing}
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
}
