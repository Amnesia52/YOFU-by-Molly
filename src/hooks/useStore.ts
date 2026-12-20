import { useCallback, useEffect, useState } from "react";
import type { ValueType } from "../engine/memory";
import type { Game } from "../engine/games";
import { tNow } from "../i18n/messages";
import {
  isTauri,
  loadFavorites as nativeLoadFav,
  loadJson,
  saveFavorites as nativeSaveFav,
  saveJson,
  type NativeFavorite,
} from "../native/bridge";

function loadLocal<T>(key: string, fallback: T): T {
  try {
    const raw = window.localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}

function saveLocal(key: string, value: unknown) {
  try {
    window.localStorage.setItem(key, JSON.stringify(value));
  } catch {
    /* ignore */
  }
}

export interface Favorite {
  id: string;
  label: string;
  addr: string;
  type: ValueType;
  createdAt: number;
  filePath?: string;
}

function toNative(list: Favorite[]): NativeFavorite[] {
  return list.map((f) => ({
    id: f.id,
    label: f.label,
    addr: f.addr,
    type: f.type,
    createdAt: f.createdAt,
    filePath: f.filePath ?? null,
  }));
}

function parseType(t: string): ValueType {
  const allowed: ValueType[] = ["byte", "int16", "int", "int64", "float", "double"];
  return (allowed.includes(t as ValueType) ? t : "int") as ValueType;
}

function fromNative(list: NativeFavorite[]): Favorite[] {
  return list.map((f) => ({
    id: f.id,
    label: f.label,
    addr: String(f.addr),
    type: parseType(f.type),
    createdAt: Number(f.createdAt),
    filePath: f.filePath ?? undefined,
  }));
}

export function useFavorites(exe: string | null) {
  const key = exe ? `yofu:fav:${exe}` : null;
  const [list, setList] = useState<Favorite[]>([]);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      if (!key) {
        setList([]);
        return;
      }
      if (isTauri) {
        try {
          const remote = await nativeLoadFav(key);
          if (!cancelled) setList(fromNative(remote ?? []));
          return;
        } catch {
          /* fallback */
        }
      }
      if (!cancelled) setList(loadLocal<Favorite[]>(key, []));
    })();
    return () => {
      cancelled = true;
    };
  }, [key]);

  const commit = useCallback(
    (next: Favorite[]) => {
      setList(next);
      if (!key) return;
      saveLocal(key, next);
      if (isTauri) void nativeSaveFav(key, toNative(next));
    },
    [key],
  );

  const add = useCallback(
    (label: string, addr: string, type: ValueType) => {
      const item: Favorite = {
        id: `${addr}-${Date.now()}`,
        label: label.trim() || tNow("fav.untitled"),
        addr,
        type,
        createdAt: Date.now(),
      };
      commit([item, ...list.filter((f) => f.addr !== addr)]);
    },
    [commit, list],
  );

  const rename = useCallback(
    (id: string, label: string) => commit(list.map((f) => (f.id === id ? { ...f, label } : f))),
    [commit, list],
  );

  const remove = useCallback((id: string) => commit(list.filter((f) => f.id !== id)), [commit, list]);

  return { list, add, rename, remove, has: (addr: string) => list.some((f) => f.addr === addr) };
}

export function useCustomGames() {
  const [games, setGames] = useState<Game[]>(() => loadLocal<Game[]>("yofu:custom", []));

  useEffect(() => {
    if (!isTauri) return;
    let cancelled = false;
    (async () => {
      try {
        const remote = await loadJson<Game[]>("yofu-custom");
        if (!cancelled && Array.isArray(remote) && remote.length) {
          setGames(remote.filter((g) => g.kind === "file" || g.kind === "process"));
        }
      } catch {
        /* keep local */
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  const add = useCallback((g: Game) => {
    setGames((prev) => {
      const next = [g, ...prev.filter((x) => x.id !== g.id)].slice(0, 40);
      saveLocal("yofu:custom", next);
      if (isTauri) void saveJson("yofu-custom", next);
      return next;
    });
  }, []);
  return { games, add };
}

export function useRecents() {
  const [exes, setExes] = useState<string[]>(() => loadLocal<string[]>("yofu:recent", []));

  useEffect(() => {
    if (!isTauri) return;
    let cancelled = false;
    (async () => {
      try {
        const remote = await loadJson<string[]>("yofu-recent");
        if (!cancelled && Array.isArray(remote)) setExes(remote);
      } catch {
        /* keep */
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  const push = useCallback((exe: string) => {
    setExes((prev) => {
      const next = [exe, ...prev.filter((x) => x !== exe)].slice(0, 4);
      saveLocal("yofu:recent", next);
      if (isTauri) void saveJson("yofu-recent", next);
      return next;
    });
  }, []);
  return { exes, push };
}

export interface YofuSettings {
  /** Автовыбор инструмента по движку при подключении */
  autoDetectEngine: boolean;
}

const DEFAULT_SETTINGS: YofuSettings = {
  autoDetectEngine: true,
};

export function useSettings() {
  const [settings, setSettings] = useState<YofuSettings>(() =>
    loadLocal<YofuSettings>("yofu:settings", DEFAULT_SETTINGS),
  );

  useEffect(() => {
    if (!isTauri) return;
    let cancelled = false;
    (async () => {
      try {
        const remote = await loadJson<YofuSettings>("yofu-settings");
        if (!cancelled && remote && typeof remote.autoDetectEngine === "boolean") {
          setSettings({ ...DEFAULT_SETTINGS, ...remote });
        }
      } catch {
        /* keep */
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  const update = useCallback((patch: Partial<YofuSettings>) => {
    setSettings((prev) => {
      const next = { ...prev, ...patch };
      saveLocal("yofu:settings", next);
      if (isTauri) void saveJson("yofu-settings", next);
      return next;
    });
  }, []);

  return { settings, update };
}
