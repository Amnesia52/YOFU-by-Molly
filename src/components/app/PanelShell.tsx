import { useCallback, useEffect, useState } from "react";
import { emptyScan, type ScanState } from "../../engine/memory";
import type { Game } from "../../engine/games";
import { useFavorites } from "../../hooks/useStore";
import { useI18n } from "../../i18n/I18nProvider";
import {
  collapsePanelToOrb,
  getSessionInfo,
  hidePanelWindow,
  isTauri,
  showMain,
  type SessionInfo,
} from "../../native/bridge";
import Panel from "./Panel";

function gameFromSession(info: SessionInfo): Game {
  return {
    id: info.path ?? `session-${info.name}`,
    name: info.name,
    exe: info.name,
    kind: info.kind === "file" ? "file" : "process",
    pid: info.pid ?? null,
    path: info.path ?? undefined,
    accent: "#ff4fa3",
    mem: info.memLabel,
  };
}

/** Отдельное окно панели, привязанное к Orb (не внутри main). */
export default function PanelShell() {
  const { t } = useI18n();
  const [game, setGame] = useState<Game | null>(null);
  const [scan, setScan] = useState<ScanState>(emptyScan);
  const [toast, setToast] = useState<{ id: number; text: string } | null>(null);
  const [ready, setReady] = useState(false);
  const fav = useFavorites(game?.exe ?? null);

  const notify = useCallback((text: string) => setToast({ id: Date.now(), text }), []);

  useEffect(() => {
    if (!toast) return;
    const t = window.setTimeout(() => setToast(null), 2400);
    return () => window.clearTimeout(t);
  }, [toast]);

  const refresh = useCallback(async () => {
    if (!isTauri) return;
    try {
      const info = await getSessionInfo();
      if (info?.attached) {
        setGame(gameFromSession(info));
      } else {
        setGame(null);
      }
    } catch {
      setGame(null);
    }
  }, []);

  useEffect(() => {
    void refresh().finally(() => setReady(true));
    const unsubs: Array<() => void> = [];
    void import("@tauri-apps/api/event").then(({ listen }) => {
      void listen("yofu://panel-open", () => {
        void refresh();
        setReady(true);
      }).then((fn) => unsubs.push(fn));
      void listen("yofu://awaiting-connect", () => {
        void hidePanelWindow();
        void showMain();
      }).then((fn) => unsubs.push(fn));
      void listen("yofu://process-rebound", () => {
        // после рестарта — только ORB (панель свёрнута)
        void collapsePanelToOrb();
        void refresh();
      }).then((fn) => unsubs.push(fn));
    });
    return () => unsubs.forEach((u) => u());
  }, [refresh]);

  const onClose = async () => {
    try {
      await collapsePanelToOrb();
    } catch {
      /* ignore */
    }
  };

  const onDisconnect = async () => {
    const { disconnectAndCleanup, hideOrbWindow, enterStudioMode } = await import("../../native/bridge");
    try {
      // из панели не знаем recents — по умолчанию сохраняем хук (мгновенный reconnect)
      await disconnectAndCleanup(true);
      await hideOrbWindow();
      await hidePanelWindow();
      await enterStudioMode();
      await showMain();
    } catch {
      /* ignore */
    }
  };

  if (!ready) {
    return <div className="yofu-studio grid h-screen place-items-center bg-[#121316] text-[#9AA0A6]">{t("shell.loading")}</div>;
  }

  if (!game) {
    return (
      <div className="yofu-studio grid h-screen place-items-center bg-[#121316] p-8 text-center">
        <div>
          <p className="text-[13px] text-[#E8EAED]">{t("shell.noSession")}</p>
          <button
            type="button"
            className="mt-4 rounded-lg border border-white/[0.08] px-4 py-2 text-[12px] text-[#A78BFA]"
            onClick={() => void showMain().then(() => hidePanelWindow())}
          >
            {t("shell.open")}
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="yofu-studio relative h-screen w-screen overflow-hidden bg-[#121316]">
      <Panel
        key={`${game.kind}:${game.pid ?? ""}:${game.path ?? game.id}`}
        game={game}
        scan={scan}
        setScan={setScan}
        fav={fav}
        origin={{ x: window.innerWidth - 24, y: window.innerHeight - 24 }}
        onClose={() => void onClose()}
        onDisconnect={() => void onDisconnect()}
        notify={notify}
        embedded
      />
      {toast && (
        <div
          key={toast.id}
          className="pointer-events-none fixed left-1/2 top-1/2 z-[80] -translate-x-1/2 -translate-y-1/2 rounded-lg border border-white/[0.08] bg-[#1E2028]/95 px-5 py-2 text-center text-[12px] text-[#E8EAED]"
          style={{ animation: "toast-in 0.35s both" }}
        >
          {toast.text}
        </div>
      )}
    </div>
  );
}
