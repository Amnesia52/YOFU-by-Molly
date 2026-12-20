import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { flushSync } from "react-dom";
import Phrases from "./components/Phrases";
import Title from "./components/Title";
import Dock from "./components/app/Dock";
import LangSwitch from "./components/app/LangSwitch";
import Orb from "./components/app/Orb";
import Panel from "./components/app/Panel";
import ProcessPicker from "./components/app/ProcessPicker";
import TitleBar from "./components/app/TitleBar";
import { localizeBackendError } from "./i18n/backend";
import { useI18n } from "./i18n/I18nProvider";
import { makeFileTarget, type Game } from "./engine/games";
import { emptyScan, type ScanState } from "./engine/memory";
import { useSession } from "./hooks/useSession";
import { useCustomGames, useFavorites, useRecents } from "./hooks/useStore";
import {
  collapsePanelToOrb,
  enterStudioMode,
  exitApp,
  fileMeta,
  getProcessWindowRect,
  hideOrbWindow,
  hidePanelWindow,
  isTauri,
  pickFile,
  setAlwaysOnTop,
  showOrbOnGame,
  showPanelNearOrb,
} from "./native/bridge";

type Stage = "splash" | "leaving" | "app";

export default function App() {
  const { t } = useI18n();
  const root = useRef<HTMLDivElement>(null);

  const [stage, setStage] = useState<Stage>("splash");
  const session = useSession();
  const fav = useFavorites(session.game?.exe ?? null);
  const custom = useCustomGames();
  const recents = useRecents();

  const [scan, setScan] = useState<ScanState>(emptyScan);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [pickerSel, setPickerSel] = useState<string | null>(null);
  const [panelOpen, setPanelOpen] = useState(false);
  const [origin, setOrigin] = useState({ x: 0, y: 0 });
  const [toast, setToast] = useState<{ id: number; text: string } | null>(null);
  const [overlay, setOverlay] = useState(false);
  const connectLock = useRef(false);

  const fileTargets = useMemo(() => custom.games.filter((g) => g.kind === "file"), [custom.games]);
  const recentGames = useMemo(
    () =>
      recents.exes
        .map((e) => custom.games.find((g) => g.exe === e))
        .filter((g): g is Game => !!g),
    [recents.exes, custom.games],
  );

  const notify = useCallback((text: string) => setToast({ id: Date.now(), text }), []);
  useEffect(() => {
    if (!toast) return;
    const t = window.setTimeout(() => setToast(null), 2600);
    return () => window.clearTimeout(t);
  }, [toast]);

  const enter = useCallback(() => {
    if (stage !== "splash") return;
    setStage("leaving");
    window.setTimeout(() => setStage("app"), 900);
  }, [stage]);

  useEffect(() => {
    if (stage !== "splash") return;
    const onKey = (e: KeyboardEvent) => {
      if (e.metaKey || e.ctrlKey || e.altKey || e.key === "Tab" || e.key.startsWith("F")) return;
      enter();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [stage, enter]);

  const connect = async (g: Game) => {
    // Блокируем параллельный Connect (клик + авто-CDP) — иначе два showOrbOnGame.
    if (connectLock.current) return;
    connectLock.current = true;
    // Новое окно не должно наследовать прошлое подключение.
    session.beginSwitch();
    setScan(emptyScan);
    setPanelOpen(false);
    setOverlay(false);
    setOrigin({ x: 0, y: 0 });
    setPickerSel(null);
    try {
      await hidePanelWindow();
      await hideOrbWindow();
    } catch {
      /* панели могло не быть */
    }
    try {
      await session.connect(g);
      if (g.kind === "file") custom.add(g);
      recents.push(g.exe);
      setScan(emptyScan);
      setPickerOpen(false);
      setOrigin({ x: window.innerWidth - 72, y: window.innerHeight * 0.55 });

      if (g.kind === "process" && g.pid != null) {
        setPanelOpen(false);
        // Сначала убираем in-app <Orb /> из DOM, потом native HWND + hide(main).
        flushSync(() => setOverlay(true));
        try {
          await showOrbOnGame(g.pid, g.accent);
          notify(t("notify.orbOnGamePanel"));
        } catch (e) {
          setOverlay(false);
          notify(
            t("notify.orbFailed", {
              error: e instanceof Error ? localizeBackendError(t, e, "notify.noGameWindow") : t("notify.noGameWindow"),
            }),
          );
        }
      } else {
        setOverlay(false);
        try {
          await hideOrbWindow();
          await hidePanelWindow();
        } catch {
          /* ignore */
        }
        setPanelOpen(true);
        notify(t("notify.connectedFile", { name: g.name }));
      }
    } catch (e) {
      notify(localizeBackendError(t, e, "notify.connectFail"));
    } finally {
      connectLock.current = false;
    }
  };

  /** Отключить = ResetToInitialState (файлы хуков оставляем; снятие — отдельная кнопка). */
  const disconnect = async () => {
    await session.disconnect(true);
    setPanelOpen(false);
    setPickerOpen(false);
    setScan(emptyScan);
    setOverlay(false);
    setOrigin({ x: 0, y: 0 });
    try {
      await hidePanelWindow();
      await hideOrbWindow();
      await enterStudioMode();
      await setAlwaysOnTop(false);
    } catch {
      /* ignore */
    }
    notify(t("notify.disconnected"));
  };

  const openPicker = (sel: string | null = null) => {
    setPickerSel(sel);
    setPickerOpen(true);
  };

  const browseFile = async () => {
    if (!isTauri) {
      notify(t("notify.needDesktop"));
      return;
    }
    const path = await pickFile();
    if (!path) return;
    try {
      const meta = await fileMeta(path);
      const g = makeFileTarget(meta.name, meta.size, meta.path);
      custom.add(g);
      notify(t("notify.fileAdded", { exe: g.exe }));
      openPicker(g.id);
    } catch (e) {
      notify(localizeBackendError(t, e, "notify.fileFail"));
    }
  };

  const toggleOverlay = async () => {
    const g = session.game;
    try {
      if (!overlay) {
        if (g?.kind === "process" && g.pid != null) {
          flushSync(() => setOverlay(true));
          await showOrbOnGame(g.pid, g.accent);
          notify(t("notify.orbOnGame"));
        } else {
          flushSync(() => setOverlay(true));
          await setAlwaysOnTop(true);
          notify(t("notify.alwaysOnTop"));
        }
      } else {
        setOverlay(false);
        await hideOrbWindow();
        await enterStudioMode();
        await setAlwaysOnTop(false);
        notify(t("notify.normalMode"));
      }
    } catch (e) {
      notify(localizeBackendError(t, e, "notify.windowModeFail"));
    }
  };

  useEffect(() => {
    if (!isTauri) return;
    const unsubs: Array<() => void> = [];
    void import("@tauri-apps/api/event").then(({ listen }) => {
      void listen("yofu://open-panel", () => {
        if (session.game?.kind === "process") {
          void showPanelNearOrb();
        } else {
          setOrigin({ x: window.innerWidth - 72, y: window.innerHeight * 0.55 });
          setPanelOpen(true);
        }
      }).then((fn) => unsubs.push(fn));
      void listen("yofu://awaiting-connect", () => {
        // игра закрыта: UI → ожидание, без CleanupSession / без удаления bak
        setPanelOpen(false);
        setOverlay(false);
        setScan(emptyScan);
        session.awaitConnect();
        void hidePanelWindow().catch(() => undefined);
        void hideOrbWindow().catch(() => undefined);
        void enterStudioMode().catch(() => undefined);
        notify(t("notify.awaiting"));
      }).then((fn) => unsubs.push(fn));
      void listen("yofu://session-cleanup", () => {
        // полный UI-сброс (как при первом запуске экрана выбора)
        setScan(emptyScan);
        setPanelOpen(false);
        setPickerOpen(false);
        setOverlay(false);
        setOrigin({ x: 0, y: 0 });
        session.awaitConnect();
        void hidePanelWindow().catch(() => undefined);
        void hideOrbWindow().catch(() => undefined);
        void enterStudioMode().catch(() => undefined);
      }).then((fn) => unsubs.push(fn));
      void listen<{ pid: number; exe?: string; menuOpen?: boolean }>("yofu://process-rebound", (ev) => {
        const pid = ev.payload?.pid;
        if (pid == null) return;
        session.rebindPid(pid, ev.payload?.exe ?? null);
        // сброс меню: после рестарта только свёрнутый ORB
        setPanelOpen(false);
        void (async () => {
          try {
            await collapsePanelToOrb();
            const accent = session.game?.accent ?? "#ff4fa3";
            if (overlay) {
              await showOrbOnGame(pid, accent);
            }
            try {
              const rect = await getProcessWindowRect(pid);
              setOrigin({
                x: rect.x + Math.max(40, rect.width - 72),
                y: rect.y + Math.max(40, rect.height - 72),
              });
            } catch {
              /* окно ещё не готово — ORB native сам пересчитает RECT */
            }
          } catch {
            /* ignore */
          }
          notify(t("notify.gameRestarted", { pid }));
        })();
      }).then((fn) => unsubs.push(fn));
    });
    return () => unsubs.forEach((u) => u());
  }, [session.game?.kind, session.game?.accent, session.awaitConnect, session.rebindPid, overlay, notify, t]);

  const quitApp = async () => {
    try {
      await session.disconnect();
    } catch {
      /* ignore */
    }
    setPanelOpen(false);
    setPickerOpen(false);
    setScan(emptyScan);
    setOverlay(false);
    try {
      await hidePanelWindow();
      await hideOrbWindow();
    } catch {
      /* ignore */
    }
    await exitApp();
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      if (pickerOpen) return;
      setPanelOpen(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [pickerOpen]);

  useEffect(() => {
    if (stage !== "app") return;
    void enterStudioMode().catch(() => undefined);
  }, [stage]);

  const isApp = stage === "app";

  return (
    <main
      ref={root}
      onClick={stage === "splash" ? enter : undefined}
      className={`relative h-screen w-screen select-none overflow-hidden bg-black font-sans ${
        stage === "splash" ? "cursor-pointer" : ""
      }`}
    >
      <Title>
        {isApp ? (
          <Dock
            game={session.game}
            recents={recentGames}
            favCount={fav.list.length}
            menuOpen={panelOpen}
            overlay={overlay}
            toast={toast}
            onPick={() => openPicker(null)}
            onBrowse={() => void browseFile()}
            onMenu={() => {
              if (session.game?.kind === "process") {
                void showPanelNearOrb();
                return;
              }
              setOrigin({ x: window.innerWidth - 72, y: window.innerHeight * 0.55 });
              setPanelOpen(true);
            }}
            onDisconnect={() => void disconnect()}
            onQuick={(g) => void connect(g)}
            onOverlay={() => void toggleOverlay()}
          />
        ) : (
          <div
            style={{
              opacity: stage === "leaving" ? 0 : 1,
              filter: stage === "leaving" ? "blur(8px)" : "none",
              transition: "opacity 0.8s ease-in, filter 0.8s ease-in",
            }}
            className="flex flex-col items-center"
          >
            <Phrases />
          </div>
        )}
      </Title>

      {isApp && (
        <TitleBar
          game={session.game}
          overlay={overlay}
          onClose={() => void quitApp()}
          onOverlay={() => void toggleOverlay()}
        />
      )}

      {isApp && panelOpen && (
        <div
          className="absolute inset-0 z-30 bg-[#02010c]/55 backdrop-blur-[2px]"
          style={{ animation: "fade-in 0.3s both" }}
          onClick={() => setPanelOpen(false)}
        />
      )}

      {isApp && session.game && panelOpen && (
        <Panel
          key={`${session.game.kind}:${session.game.pid ?? ""}:${session.game.path ?? session.game.id}`}
          game={session.game}
          scan={scan}
          setScan={setScan}
          fav={fav}
          origin={origin}
          onClose={() => setPanelOpen(false)}
          onDisconnect={() => void disconnect()}
          notify={notify}
        />
      )}

      {isApp && session.game && (session.game.kind !== "process" || !overlay) && (
        <Orb
          key={session.game.id}
          open={panelOpen}
          accent={session.game.accent}
          onToggle={(c) => {
            setOrigin(c);
            setPanelOpen((v) => !v);
          }}
        />
      )}

      {isApp && pickerOpen && (
        <ProcessPicker
          files={fileTargets}
          initialSelected={pickerSel}
          connecting={session.busy}
          onClose={() => setPickerOpen(false)}
          onBrowse={() => void browseFile()}
          onConnect={(g) => void connect(g)}
        />
      )}

      {isApp && (
        <div className="absolute bottom-4 left-4 z-50">
          <LangSwitch />
        </div>
      )}

      <div
        className="pointer-events-none absolute inset-0 bg-[#02020c]"
        style={{ animation: "boot 2.2s 0.1s ease-out forwards" }}
      />
    </main>
  );
}
