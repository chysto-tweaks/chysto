// The interface's two languages. Texts live in locales/*.json under the same
// keys; a text with "|" holds plural forms, chosen by the number passed as `n`.

import { createContext, useContext } from "react";
import type { Localized } from "./api";
import en from "./locales/en.json";
import uk from "./locales/uk.json";

export type Lang = "uk" | "en";
export type Key = keyof typeof uk;
type Params = Record<string, string | number>;

// Typed against the Ukrainian file, so a key missing in English fails the build.
const TABLES: Record<Lang, Record<Key, string>> = { uk, en };
const LOCALES: Record<Lang, string> = { uk: "uk-UA", en: "en-GB" };
const STORED = "chysto.lang";

/** Which plural form a number takes: one / few / many in Ukrainian, one / other in English. */
function pluralIndex(lang: Lang, n: number) {
  if (lang === "en") return n === 1 ? 0 : 1;
  const d = n % 10;
  const h = n % 100;
  return d === 1 && h !== 11 ? 0 : d >= 2 && d <= 4 && (h < 12 || h > 14) ? 1 : 2;
}

function fill(lang: Lang, text: string, params?: Params) {
  if (text.includes("|") && typeof params?.n === "number") {
    const forms = text.split("|");
    text = forms[Math.min(pluralIndex(lang, params.n), forms.length - 1)];
  }
  return params ? text.replace(/\{(\w+)\}/g, (whole, name) => (name in params ? String(params[name]) : whole)) : text;
}

export interface I18n {
  lang: Lang;
  t(key: Key, params?: Params): string;
  /** A text under a key built at run time, or `null` when there is no such key. */
  maybe(key: string, params?: Params): string | null;
  /** The catalog's own text in the current language. */
  loc(text: Localized): string;
  /** What went wrong, from an error a command threw. */
  why(error: unknown): string;
  date(seconds: number): string;
  time(seconds: number): string;
}

export function makeI18n(lang: Lang): I18n {
  const table = TABLES[lang] as Record<string, string | undefined>;
  const maybe = (key: string, params?: Params) => {
    const text = table[key];
    return text === undefined ? null : fill(lang, text, params);
  };
  return {
    lang,
    t: (key, params) => fill(lang, TABLES[lang][key], params),
    maybe,
    loc: (text) => text[lang],
    why: (error) => {
      // The engine sends a code to translate and a detail that needs no translation.
      if (typeof error === "object" && error !== null && "code" in error) {
        const { code, detail } = error as { code: unknown; detail?: unknown };
        const known = maybe(`error.${String(code)}`, { detail: String(detail ?? "") });
        if (known !== null) return known;
        return String(detail || code);
      }
      return error instanceof Error ? error.message : String(error);
    },
    date: (seconds) => new Date(seconds * 1000).toLocaleDateString(LOCALES[lang]),
    time: (seconds) =>
      new Date(seconds * 1000).toLocaleTimeString(LOCALES[lang], { hour: "2-digit", minute: "2-digit" }),
  };
}

/** The saved choice, or Ukrainian when it is among the languages set up in Windows, or English. */
export function initialLang(): Lang {
  const saved = window.localStorage.getItem(STORED);
  if (saved === "uk" || saved === "en") return saved;
  const preferred = navigator.languages.length > 0 ? navigator.languages : [navigator.language];
  return preferred.some((tag) => tag.toLowerCase().startsWith("uk")) ? "uk" : "en";
}

export function rememberLang(lang: Lang) {
  window.localStorage.setItem(STORED, lang);
  document.documentElement.lang = lang;
}

const I18nContext = createContext<I18n>(makeI18n("uk"));
export const I18nProvider = I18nContext.Provider;
export const useI18n = () => useContext(I18nContext);
