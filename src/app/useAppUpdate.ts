import { useEffect, useState } from "react";
import type { Api, UpdateInfo } from "../api";
import type { I18n } from "../i18n";

/** A newer CHYSTO on GitHub, and installing it. */
export function useAppUpdate(api: Api | null, { t, why }: I18n) {
  /** Shown until the user closes the bar. */
  const [newer, setNewer] = useState<UpdateInfo | null>(null);
  /** Why the last try failed: it stays in the bar until the next try. */
  const [error, setError] = useState<string | null>(null);
  const [updating, setUpdating] = useState(false);

  useEffect(() => {
    api?.checkUpdate().then(setNewer, () => {});
  }, [api]);

  const install = async () => {
    if (!api) return;
    setUpdating(true);
    setError(null);
    try {
      await api.installUpdate();
    } catch (e) {
      setError(t("update.failed", { error: why(e) }));
    } finally {
      setUpdating(false);
    }
  };

  const close = () => {
    setNewer(null);
    setError(null);
  };

  return { newer, error, updating, install, close };
}

export type AppUpdate = ReturnType<typeof useAppUpdate>;
