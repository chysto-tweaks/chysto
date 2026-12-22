// How each preset card looks: its own banner, or a glyph when it has none.

import {
  Briefcase,
  Broom,
  GameController,
  Laptop,
  SlidersHorizontal,
} from "@phosphor-icons/react";
import { CUSTOM_PRESET } from "../data";

/**
 * A set's own banner, by set id: any picture dropped into src/assets/presets
 * (gamer.png, work.webp, custom.jpg, ...). A set without one shows its glyph.
 */
export const PRESET_ART = Object.fromEntries(
  Object.entries(
    import.meta.glob<string>("../assets/presets/*.{png,webp,jpg}", {
      eager: true,
      query: "?url",
      import: "default",
    }),
  ).map(([path, url]) => [
    path.slice(path.lastIndexOf("/") + 1).replace(/\.\w+$/, ""),
    url,
  ]),
);

export const PRESET_GLYPH: Record<string, typeof Broom> = {
  minimal: Broom,
  work: Briefcase,
  gamer: GameController,
  lowend: Laptop,
  [CUSTOM_PRESET]: SlidersHorizontal,
};
