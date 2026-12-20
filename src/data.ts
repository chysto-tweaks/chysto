// What the interface lists in a fixed order. Every label is in locales/*.json.

import type { Category } from "./api";

/** The tabs of the settings page, by tweak category. */
export const TABS: Category[] = ["junk", "privacy", "ui", "perf", "expert"];

/** The id of the user's own selection, next to the catalog's presets. */
export const CUSTOM_PRESET = "custom";