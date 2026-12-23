// A running program's own icon, asked for once per program file.

import { useEffect, useState } from "react";
import { useApp } from "../../app/AppContext";

const known = new Map<string, string | null>();

export default function ProcessIcon({ path, name }: { path: string | null; name: string }) {
  const { api } = useApp();
  const [icon, setIcon] = useState<string | null>((path && known.get(path)) || null);

  useEffect(() => {
    if (!path || known.has(path)) {
      setIcon((path && known.get(path)) || null);
      return;
    }
    let stopped = false;
    api.processIcon(path).then(
      (found) => {
        known.set(path, found);
        if (!stopped) setIcon(found);
      },
      () => {},
    );
    return () => {
      stopped = true;
    };
  }, [api, path]);

  return (
    <span className="flex h-8 w-8 shrink-0 items-center justify-center">
      {icon ? (
        <img src={icon} alt="" className="h-7 w-7 object-contain" draggable={false} />
      ) : (
        <span className="display text-[16px] text-mute">{name[0]}</span>
      )}
    </span>
  );
}
