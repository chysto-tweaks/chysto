/** The window's tabs. */
export type Tab = "settings" | "apps" | "profiles" | "tools" | "health" | "journal";

/** Everything the window can show: the tabs, and the processes behind the live gauge. */
export type Page = Tab | "processes";

/** The parts of the Processes page. */
export type ProcessTab = "apps" | "hung" | "leftover" | "system";

/** The tabs in the order the header shows them. */
export const PAGES: Tab[] = ["settings", "apps", "profiles", "tools", "health", "journal"];
