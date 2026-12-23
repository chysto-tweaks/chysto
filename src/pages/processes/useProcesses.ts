// What is running, read again every two seconds while the page is open.

import { useCallback, useEffect, useRef, useState } from "react";
import type { Api, Processes } from "../../api";

const EVERY = 2000;

export function useProcesses(api: Api) {
  const [found, setFound] = useState<Processes | null>(null);
  const [error, setError] = useState<unknown>(null);
  const asking = useRef(false);

  const refresh = useCallback(async () => {
    // A slow answer must not pile up questions behind it.
    if (asking.current) return;
    asking.current = true;
    try {
      setFound(await api.processes());
      setError(null);
    } catch (e) {
      setError(e);
    } finally {
      asking.current = false;
    }
  }, [api]);

  useEffect(() => {
    void refresh();
    const timer = setInterval(() => {
      if (!document.hidden) void refresh();
    }, EVERY);
    return () => clearInterval(timer);
  }, [refresh]);

  return { found, error, refresh };
}
