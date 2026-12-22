import { useEffect, useState } from "react";
import { connect, type Api, type Snapshot, type Usage } from "../api";

/**
 * The link to the engine and what it knows: the system's state, and what the
 * computer is using right now, asked every few seconds.
 */
export function useSnapshot() {
  const [api, setApi] = useState<Api | null>(null);
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [usage, setUsage] = useState<Usage | null>(null);
  const [fatal, setFatal] = useState<unknown>(null);

  useEffect(() => {
    connect()
      .then(async (connected) => {
        setApi(connected);
        setSnap(await connected.snapshot());
      })
      .catch((error) => setFatal(error));
  }, []);

  // The live gauge. It also learns when a run got its measurement after a restart.
  useEffect(() => {
    if (!api) return;
    let stopped = false;
    const ask = () =>
      api.usage().then(
        async (gauge) => {
          if (stopped) return;
          setUsage(gauge.usage);
          if (gauge.settled) setSnap(await api.snapshot());
        },
        () => {},
      );
    void ask();
    const timer = setInterval(ask, 5000);
    return () => {
      stopped = true;
      clearInterval(timer);
    };
  }, [api]);

  return { api, snap, setSnap, usage, fatal };
}
