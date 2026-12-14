import { useEffect, useMemo, useState } from "react";
import type { ValueType } from "../engine/memory";
import { readValues, type LiveValueDto } from "../native/bridge";

export type LiveMap = Record<string, LiveValueDto>;

/** Периодически читает реальные значения по списку адресов. */
export function useLiveMap(items: { addr: string; type: ValueType }[], enabled: boolean) {
  const [map, setMap] = useState<LiveMap>({});
  const key = useMemo(
    () =>
      items
        .map((i) => `${i.addr}:${i.type}`)
        .sort()
        .join("|"),
    [items],
  );

  useEffect(() => {
    if (!enabled || items.length === 0) {
      setMap({});
      return;
    }
    let cancelled = false;
    const tick = async () => {
      try {
        const rows = await readValues(items);
        if (cancelled) return;
        const next: LiveMap = {};
        for (const r of rows) next[r.addr] = r;
        setMap(next);
      } catch {
        /* сессия могла отвалиться */
      }
    };
    void tick();
    const id = window.setInterval(() => void tick(), 500);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
    // items intentionally via key
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [enabled, key]);

  return map;
}
