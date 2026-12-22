import { useEffect, useMemo, useState, type Dispatch, type SetStateAction } from "react";
import type { Api, Preview, Session, Snapshot, Tweak, Wanted } from "../api";
import { CUSTOM_PRESET } from "../data";
import type { I18n } from "../i18n";
import type { Titles } from "./useTitles";

interface Deps {
  api: Api | null;
  snap: Snapshot | null;
  setSnap: Dispatch<SetStateAction<Snapshot | null>>;
  say: (text: string) => void;
  i18n: I18n;
  titles: Titles;
}

/**
 * The settings the user picked, the engine's dry run of them, and the runs
 * that write them, roll them back or put back what Windows turned back.
 */
export function useSelection({ api, snap, setSnap, say, i18n, titles }: Deps) {
  const { t, why } = i18n;
  const { byId, titleOf } = titles;
  const [preset, setPreset] = useState<string>(CUSTOM_PRESET);
  /** What the user asked for, where it differs from what the system has now. */
  const [choice, setChoice] = useState(() => new Map<string, boolean>());
  const [preview, setPreview] = useState<Preview | null>(null);
  /** The review dialog is open. */
  const [review, setReview] = useState(false);
  const [busy, setBusy] = useState(false);
  /** A danger setting waiting for the user's yes. */
  const [confirm, setConfirm] = useState<Tweak | null>(null);

  const tweaks = useMemo(() => snap?.tweaks ?? [], [snap]);

  /** The choices that still need a write, in catalog order. */
  const wanted = useMemo<Wanted>(
    () =>
      tweaks.flatMap((x): Wanted => {
        const on = choice.get(x.id);
        if (on === undefined || (on ? x.state === "on" : x.state === "off"))
          return [];
        return [[x.id, on]];
      }),
    [tweaks, choice],
  );
  const wantedIds = useMemo(() => new Set(wanted.map(([id]) => id)), [wanted]);

  // The dry run: ask the engine for the exact writes behind the current choices.
  useEffect(() => {
    if (!api || wanted.length === 0) {
      setPreview(null);
      return;
    }
    let stale = false;
    api
      .preview(wanted)
      .then((result) => !stale && setPreview(result))
      .catch((error) => !stale && say(t("plan.failed", { error: why(error) })));
    return () => {
      stale = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api, wanted]);

  const isOn = (x: Tweak) => choice.get(x.id) ?? x.state === "on";

  const setTweak = (x: Tweak, on: boolean) => {
    setChoice((prev) => {
      const next = new Map(prev);
      // Choosing what the system already has is no choice at all.
      if (on ? x.state === "on" : x.state === "off") next.delete(x.id);
      else next.set(x.id, on);
      return next;
    });
    setPreset(CUSTOM_PRESET);
  };

  const requestTweak = (x: Tweak, on: boolean) => {
    if (on && x.risk === "danger") setConfirm(x);
    else setTweak(x, on);
  };

  // A preset turns its tweaks on and leaves everything else as the system has it.
  const choosePreset = (id: string) => {
    setPreset(id);
    const found = snap?.presets.find((p) => p.id === id);
    if (found)
      setChoice(
        new Map(
          found.tweaks
            .filter((x) => byId.get(x)?.supported)
            .map((x) => [x, true]),
        ),
      );
  };

  const reset = () => {
    setChoice(new Map());
    setPreset(CUSTOM_PRESET);
  };

  const apply = async () => {
    if (!api || !snap) return;
    setBusy(true);
    try {
      const result = await api.apply(wanted);
      setSnap(result.snapshot);
      const { failure, applied } = result.outcome;
      if (failure) {
        say(
          t("apply.stopped", {
            title: titleOf(failure.tweak),
            message: failure.message,
            n: applied.length,
          }),
        );
      } else {
        reset();
        setReview(false);
        if (snap.trial) say(t("apply.trialDone", { n: applied.length }));
        else
          say(t(preview?.summary.reboot ? "apply.doneReboot" : "apply.done"));
      }
    } catch (error) {
      say(t("apply.failed", { error: why(error) }));
    } finally {
      setBusy(false);
    }
  };

  const revert = async (session: Session) => {
    if (!api) return;
    try {
      const result = await api.revert(session.id);
      setSnap(result.snapshot);
      reset();
      const { restored, skipped, failed } = result.reverted;
      say(
        failed.length
          ? t("journal.revertPartly", { n: restored, failed: failed.length, error: failed[0].message })
          : skipped.length
            ? t("journal.revertSkipped", { n: restored, skipped: skipped.length })
            : t("journal.revertDone", { n: restored }),
      );
    } catch (error) {
      say(t("journal.revertFailed", { error: why(error) }));
    }
  };

  // The watch: put back what Windows turned back, as one more run in the journal.
  const reapply = async () => {
    if (!api || !snap) return;
    setBusy(true);
    try {
      const result = await api.apply(snap.drifted.map((id): [string, boolean] => [id, true]));
      setSnap(result.snapshot);
      say(
        result.outcome.failure
          ? t("apply.stopped", { title: titleOf(result.outcome.failure.tweak), message: result.outcome.failure.message, n: result.outcome.applied.length })
          : t("drift.done", { n: result.outcome.applied.length }),
      );
    } catch (error) {
      say(t("apply.failed", { error: why(error) }));
    } finally {
      setBusy(false);
    }
  };

  const steps = preview?.plan.steps ?? [];
  return {
    preset,
    setPreset,
    choice,
    setChoice,
    preview,
    review,
    setReview,
    busy,
    confirm,
    setConfirm,
    wanted,
    wantedIds,
    isOn,
    setTweak,
    requestTweak,
    choosePreset,
    reset,
    apply,
    revert,
    reapply,
    steps,
    summary: preview?.summary,
    turnOn: steps.filter((s) => s.on),
    turnOff: steps.filter((s) => !s.on),
    skipped: preview?.plan.skipped ?? [],
  };
}

export type Selection = ReturnType<typeof useSelection>;
