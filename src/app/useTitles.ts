import { useMemo } from "react";
import type { Step, Tweak } from "../api";
import type { I18n } from "../i18n";
import { shortName } from "../lib/format";

/** Tweaks by id, and the name a journal or a dialog shows for an id. */
export function useTitles(tweaks: Tweak[], { t, loc }: I18n) {
  const byId = useMemo(() => new Map(tweaks.map((x) => [x.id, x])), [tweaks]);

  const titleOf = (id: string) => {
    const found = byId.get(id);
    if (found) return loc(found.title);
    // Switches made on the Tools page share the journal with tweaks.
    if (id.startsWith("startup:"))
      return t("journal.startupEntry", { name: shortName(id.slice(8)) });
    if (id === "dns") return t("journal.dnsEntry");
    return id;
  };

  /** A journal entry as one line: a startup switch says which way it went. */
  const entryTitle = (entry: Step) =>
    entry.tweak.startsWith("startup:")
      ? t(entry.on ? "journal.startupOff" : "journal.startupOn", { name: shortName(entry.tweak.slice(8)) })
      : titleOf(entry.tweak);

  return { byId, titleOf, entryTitle };
}

export type Titles = ReturnType<typeof useTitles>;
