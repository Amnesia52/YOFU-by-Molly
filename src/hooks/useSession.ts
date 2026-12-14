import { useCallback, useState } from "react";
import type { Game } from "../engine/games";
import {
  attachFile,
  attachProcess,
  disconnectAndCleanup,
  isTauri,
} from "../native/bridge";

/** Реальное подключение к процессу или файлу через Rust. */
export function useSession() {
  const [game, setGame] = useState<Game | null>(null);
  const [busy, setBusy] = useState(false);

  const connect = useCallback(async (g: Game) => {
    if (!isTauri) {
      throw new Error("YOFU desktop работает только как .exe (tauri). Запустите: npm run tauri dev");
    }
    setBusy(true);
    try {
      if (g.kind === "process") {
        if (g.pid == null) throw new Error("Нет PID процесса");
        await attachProcess(g.pid, g.exe);
      } else {
        if (!g.path) throw new Error("Нет пути к файлу");
        await attachFile(g.path, g.name);
      }
      setGame(g);
    } finally {
      setBusy(false);
    }
  }, []);

  /** Сразу убрать «подключено», до attach нового pid. */
  const beginSwitch = useCallback(() => {
    setGame(null);
  }, []);

  /** «Отключиться»: полный UI-сброс; файлы хуков оставляем (preserveHook=true по умолчанию). */
  const disconnect = useCallback(async (preserveHook = true) => {
    setBusy(true);
    try {
      await disconnectAndCleanup(preserveHook);
      setGame(null);
    } finally {
      setBusy(false);
    }
  }, []);

  /** Игра закрыта сама: UI → ожидание, без удаления файлов. */
  const awaitConnect = useCallback(() => {
    setGame(null);
  }, []);

  /** После планового рестарта Connect — обновить PID, не сбрасывая игру. */
  const rebindPid = useCallback((pid: number, path?: string | null) => {
    setGame((g) => {
      if (!g || g.kind !== "process") return g;
      return {
        ...g,
        pid,
        path: path ?? g.path,
      };
    });
  }, []);

  return { game, busy, connect, disconnect, awaitConnect, rebindPid, beginSwitch };
}
