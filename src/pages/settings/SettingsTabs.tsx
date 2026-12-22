// The settings sections and the search, under the header.

import { MagnifyingGlass } from "@phosphor-icons/react";
import type { Category } from "../../api";
import { useApp } from "../../app/AppContext";
import { TABS } from "../../data";
import { useI18n } from "../../i18n";

export interface SettingsView {
  tab: Category;
  setTab: (tab: Category) => void;
  query: string;
  setQuery: (query: string) => void;
}

export default function SettingsTabs({ tab, setTab, query, setQuery }: SettingsView) {
  const { t } = useI18n();
  const tweaks = useApp().snap.tweaks;
  return (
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
  );
}
