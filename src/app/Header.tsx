// The window's top bar: the mark, the tabs, the languages and "Support".

import {
  ClockCounterClockwise,
  Heart,
  Heartbeat,
  SlidersHorizontal,
  SquaresFour,
  UserCircle,
  Wrench,
} from "@phosphor-icons/react";
import { useI18n, type Lang } from "../i18n";
import { Mark, WindowButtons } from "../ui";
import { useApp } from "./AppContext";
import { PAGES, type Page } from "./page";

/** Shown in place of a page's name when the window is too narrow for all of them. */
const PAGE_ICONS: Record<Page, typeof Wrench> = {
  settings: SlidersHorizontal,
  apps: SquaresFour,
  profiles: UserCircle,
  tools: Wrench,
  health: Heartbeat,
  journal: ClockCounterClockwise,
};

const LANGS: { id: Lang; label: string }[] = [
  { id: "uk", label: "Укр" },
  { id: "en", label: "Eng" },
];

export default function Header() {
  const { t, why } = useI18n();
  const { api, snap, page, setPage, lang, setLang, say, apps } = useApp();
  return (
    <header
      data-tauri-drag-region
      className={`header relative flex h-16 shrink-0 items-center gap-8 pl-8 ${api.mode === "browser" ? "pr-8" : "pr-[164px]"}`}
    >
      <div
        data-tauri-drag-region
        className="flex items-center gap-2.5 text-lime"
      >
        <Mark className="pointer-events-none h-8 w-8" />
        <span
          data-tauri-drag-region
          className="header-wide display text-[22px] text-fg"
        >
          Chysto
        </span>
      </div>
      <nav
        className="flex items-center gap-1.5"
        aria-label={t("nav.label")}
      >
        {PAGES.map((id) => {
          const Icon = PAGE_ICONS[id];
          return (
          <button
            key={id}
            type="button"
            onClick={() => setPage(id)}
            aria-current={page === id ? "page" : undefined}
            aria-label={t(`page.${id}`)}
            title={t(`page.${id}`)}
            className={`nav-tab skew h-9 px-4 transition-colors ${
              page === id
                ? "bg-lime text-onlime"
                : "text-mute hover:text-fg"
            }`}
          >
            <span className="unskew display flex items-center text-[15px]">
              <Icon size={19} weight="bold" className="nav-icon" />
              <span className="nav-label">{t(`page.${id}`)}</span>
              {id === "journal" && snap.journal.length > 0 && (
                <span className="ml-1.5 opacity-60">
                  {snap.journal.length}
                </span>
              )}
              {id === "apps" && apps.apps.size > 0 && (
                <span className="ml-1.5 opacity-60">{apps.apps.size}</span>
              )}
            </span>
          </button>
          );
        })}
      </nav>
      <div className="ml-auto flex items-center gap-5">
        <div
          className="flex items-center gap-1"
          role="group"
          aria-label={t("lang.label")}
        >
          {LANGS.map((l) => (
            <button
              key={l.id}
              type="button"
              onClick={() => setLang(l.id)}
              aria-pressed={lang === l.id}
              className={`display h-9 px-1.5 text-[12px] transition-colors ${
                lang === l.id ? "text-lime" : "text-mute hover:text-fg"
              }`}
            >
              {l.label}
            </button>
          ))}
        </div>
        <button
          type="button"
          onClick={() => api.openSupport().catch((error) => say(why(error)))}
          className="skew h-9 border border-lime/50 px-4 text-lime transition-colors hover:bg-lime hover:text-onlime"
        >
          <span className="unskew display inline-flex items-center gap-2 text-[13px]">
            <Heart size={16} weight="fill" /> <span className="header-wide">{t("support.button")}</span>
          </span>
        </button>
      </div>
      {api.mode !== "browser" && <WindowButtons />}
    </header>
  );
}
