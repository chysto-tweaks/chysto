import { useEffect, useMemo, useState } from "react";
import App from "./app/App";
import Setup from "./Setup";
import { setupApi, type SetupState, type Stage } from "./install";

/** Picks the screen: setup on the first run, removal when asked, otherwise the app. */
export default function Root() {
  const api = useMemo(setupApi, []);
  const [state, setState] = useState<SetupState | null>(null);
  const [stage, setStage] = useState<Stage>("app");
  const [ready, setReady] = useState(api === null);

  useEffect(() => {
    if (!api) return;
    api.state().then(
      (found) => {
        setState(found);
        setStage(found.stage);
        setReady(true);
      },
      // The app itself must open even if the setup side does not answer.
      () => setReady(true),
    );
  }, [api]);

  if (!ready) return null;
  if (api && state && stage !== "app") {
    return (
      <Setup
        api={api}
        state={state}
        stage={stage}
        onSkip={() => {
          setState({ ...state, portable: true });
          setStage("app");
        }}
      />
    );
  }
  const install = api && state?.portable ? () => void api.show("setup").then(() => setStage("setup"), () => {}) : undefined;
  // The development preview has no Windows to ask for rights.
  const elevate = api && "__TAURI_INTERNALS__" in window ? api.elevate : undefined;
  return <App onInstall={install} onElevate={elevate} journalProblem={state?.journal_problem ?? null} />;
}
