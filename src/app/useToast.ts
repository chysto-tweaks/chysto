import { useRef, useState } from "react";

/** A short message at the bottom of the window; a new one replaces the last. */
export function useToast() {
  const [toast, setToast] = useState<string | null>(null);
  const timer = useRef<number | undefined>(undefined);

  const say = (text: string) => {
    window.clearTimeout(timer.current);
    setToast(text);
    timer.current = window.setTimeout(() => setToast(null), 3200);
  };

  return { toast, say };
}
