import { Binary, ChevronLeft, Power, Star, ScanSearch, X } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { Game } from "../../engine/games";
import type { ScanState, ValueType } from "../../engine/memory";
import { useLiveMap } from "../../hooks/useLiveMap";
import { useSettings, type useFavorites } from "../../hooks/useStore";
import { useI18n } from "../../i18n/I18nProvider";
import {
  detectEngine,
  isTauri,
  type EngineDetectDto,
} from "../../native/bridge";
import AddFavoriteDialog from "./AddFavoriteDialog";
import FavoritesTab from "./FavoritesTab";
import GameHud from "./GameHud";
import MemoryTab from "./MemoryTab";
import ScanTab from "./ScanTab";
import HubHome, { type HubModule } from "./modules/HubHome";
import RenpyPanel from "./modules/RenpyPanel";
import RpgMakerPanel from "./modules/RpgMakerPanel";
import SettingsPanel from "./modules/SettingsPanel";
import UnityPanel from "./modules/UnityPanel";
import WebJsonPanel from "./modules/WebJsonPanel";
import { Btn, IconBtn, glass } from "./ui";

interface Props {
  game: Game;
  scan: ScanState;
  setScan: (s: ScanState | ((prev: ScanState) => ScanState)) => void;
  fav: ReturnType<typeof useFavorites>;
  origin: { x: number; y: number };
  onClose: () => void;
  onDisconnect: () => void;
  notify: (t: string) => void;
  embedded?: boolean;
}

type YofuTab = "scan" | "memory" | "fav";
type View = "hub" | HubModule;

function isHubModule(v: string): v is HubModule {
  return ["yofu", "renpy", "rpgmaker", "webjson", "unity", "settings"].includes(v);
}

export default function Panel({
  game,
  scan,
  setScan,
  fav,
  origin,
  onClose,
  onDisconnect,
  notify,
  embedded = false,
}: Props) {
  const { t } = useI18n();
  const { settings, update: updateSettings } = useSettings();
  const [view, setView] = useState<View>("hub");
  const [tab, setTab] = useState<YofuTab>("scan");
  const [pending, setPending] = useState<{ addr: string; type: ValueType } | null>(null);
  const [memoryAddr, setMemoryAddr] = useState<string | null>(null);
  const [liveNonce, setLiveNonce] = useState(0);
  const [detect, setDetect] = useState<EngineDetectDto | null>(null);
  const autoApplied = useRef<string | null>(null);
  const ref = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    if (embedded) {
      el.style.transformOrigin = "100% 100%";
      return;
    }
    const r = el.getBoundingClientRect();
    el.style.transformOrigin = `${origin.x - r.left}px ${origin.y - r.top}px`;
    if (origin.x > r.width * 0.5) el.style.transformOrigin = "100% 100%";
  }, [origin, embedded]);

  useEffect(() => {
    if (!isTauri) return;
    let cancelled = false;
    const key = `${game.pid ?? ""}:${game.path ?? game.exe}`;
    (async () => {
      try {
        const d = await detectEngine(game.pid, game.path ?? null);
        if (cancelled) return;
        setDetect(d);
        if (
          settings.autoDetectEngine &&
          autoApplied.current !== key &&
          isHubModule(d.hubModule) &&
          d.hubModule !== "settings"
        ) {
          autoApplied.current = key;
          setView(d.hubModule);
          notify(`${d.label} → ${d.tool}`);
        }
      } catch {
        /* ignore */
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [game.pid, game.path, game.exe, settings.autoDetectEngine, notify]);

  const watch = useMemo(() => {
    const map = new Map<string, ValueType>();
    for (const h of scan.hits) map.set(h.addr, scan.type);
    for (const f of fav.list) map.set(f.addr, f.type);
    if (pending) map.set(pending.addr, pending.type);
    return [...map.entries()].map(([addr, type]) => ({ addr, type }));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [scan.hits, scan.type, fav.list, pending, liveNonce]);

  const live = useLiveMap(watch, view === "yofu");
  const bumpLive = () => setLiveNonce((n) => n + 1);

  const openMemory = (addr: string) => {
    setMemoryAddr(addr);
    setTab("memory");
    setView("yofu");
  };

  const yofuTabs: { id: YofuTab; label: string; icon: React.ReactNode; badge?: number }[] = [
    { id: "scan", label: t("panel.tab.scan"), icon: <ScanSearch size={15} /> },
    { id: "memory", label: t("panel.tab.memory"), icon: <Binary size={15} /> },
    { id: "fav", label: t("panel.tab.fav"), icon: <Star size={15} />, badge: fav.list.length },
  ];

  const shell = embedded
    ? "yofu-studio relative flex h-full w-full flex-col overflow-hidden bg-[#121316]"
    : `${glass} yofu-studio relative flex h-[min(700px,88vh)] w-[min(1080px,96vw)] flex-col overflow-hidden rounded-xl`;

  const title =
    view === "hub"
      ? t("panel.hub")
      : view === "yofu"
        ? "YOFU"
        : view === "renpy"
          ? "Ren'Py"
          : view === "rpgmaker"
            ? "RPG Maker"
            : view === "webjson"
              ? "Web / JSON"
              : view === "settings"
                ? t("panel.settings")
                : "Unity";

  const body = (
    <div ref={ref} className={shell} style={{ animation: "panel-in 0.45s cubic-bezier(.2,.85,.25,1) both" }}>
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-3 border-b border-white/[0.08] px-4 py-2.5 sm:px-5">
        <div className="flex min-w-0 flex-1 flex-wrap items-center gap-3">
          <div className="flex min-w-0 items-center gap-3">
            {view !== "hub" && (
              <IconBtn onClick={() => setView("hub")} title={t("panel.back")}>
                <ChevronLeft size={17} />
              </IconBtn>
            )}
            <div
              className="grid h-9 w-9 shrink-0 place-items-center rounded-lg text-[14px] font-semibold text-[#121316]"
              style={{ background: game.accent }}
            >
              {game.name[0]}
            </div>
            <div className="min-w-0">
              <p className="truncate text-[14px] font-medium tracking-[-0.01em] text-[#E8EAED]">
                {game.name}
                <span className="ml-2 text-[11px] font-normal text-[#9AA0A6]">· {title}</span>
              </p>
              <p className="flex items-center gap-1.5 text-[10px] uppercase tracking-[0.16em] text-[#9AA0A6]">
                <span className="h-1.5 w-1.5 rounded-full bg-[#6bffb0]" style={{ animation: "pulse-dot 2s infinite" }} />
                <span className="font-mono normal-case tracking-normal">
                  {game.kind === "process" ? `Live · PID ${game.pid}` : t("panel.fileLive")}
                  {detect ? ` · ${detect.engine}` : ""}
                </span>
              </p>
            </div>
          </div>

          {view === "yofu" && (
            <nav className="flex items-center gap-1 rounded-lg border border-white/[0.08] bg-[#16181D] p-1">
              {yofuTabs.map((t) => (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => setTab(t.id)}
                  className={`flex cursor-pointer items-center gap-1.5 rounded-md px-2.5 py-1.5 text-[12px] transition sm:gap-2 sm:px-3 ${
                    tab === t.id
                      ? "bg-[#A78BFA]/20 text-[#E8EAED]"
                      : "text-[#9AA0A6] hover:text-white"
                  }`}
                >
                  {t.icon}
                  <span className="hidden sm:inline">{t.label}</span>
                  {t.badge ? (
                    <span className="rounded bg-[#A78BFA]/20 px-1.5 font-mono text-[10px] text-[#A78BFA]">{t.badge}</span>
                  ) : null}
                </button>
              ))}
            </nav>
          )}
        </div>

        <div className="flex shrink-0 items-center gap-2">
          <Btn variant="danger" size="sm" icon={<Power size={13} />} onClick={onDisconnect}>
            <span className="hidden sm:inline">{t("panel.disconnect")}</span>
          </Btn>
          <IconBtn onClick={onClose} title={t("panel.collapse")}>
            <X size={17} />
          </IconBtn>
        </div>
      </div>

      <div className="flex min-h-0 flex-1 bg-[#121316]/40">
        {view === "yofu" && <GameHud game={game} hitCount={scan.count} favCount={fav.list.length} />}
        <section className="flex min-w-0 flex-1 flex-col">
          {view === "hub" && (
            <HubHome
              onOpen={(id) => setView(id)}
              detect={detect}
              autoDetect={settings.autoDetectEngine}
            />
          )}
          {view === "yofu" && tab === "scan" && (
            <ScanTab
              scan={scan}
              setScan={setScan}
              live={live}
              isFav={fav.has}
              onStar={(addr, type) => setPending({ addr, type })}
              onBrowseMemory={openMemory}
              onToast={notify}
              bumpLive={bumpLive}
            />
          )}
          {view === "yofu" && tab === "memory" && (
            <MemoryTab
              initialAddr={memoryAddr}
              onAddFavorite={(addr, type) => setPending({ addr, type })}
              onToast={notify}
            />
          )}
          {view === "yofu" && tab === "fav" && (
            <FavoritesTab
              items={fav.list}
              live={live}
              onRename={fav.rename}
              onRemove={fav.remove}
              onToast={notify}
              bumpLive={bumpLive}
              onBrowseMemory={openMemory}
            />
          )}
          {view === "renpy" && <RenpyPanel notify={notify} />}
          {view === "rpgmaker" && <RpgMakerPanel notify={notify} />}
          {view === "webjson" && <WebJsonPanel notify={notify} />}
          {view === "unity" && <UnityPanel notify={notify} />}
          {view === "settings" && (
            <SettingsPanel settings={settings} onChange={updateSettings} notify={notify} />
          )}
        </section>
      </div>

      <div className="flex shrink-0 items-center justify-between gap-2 border-t border-white/[0.08] px-4 py-2 text-[10px] uppercase tracking-[0.18em] text-[#9AA0A6] sm:px-5">
        <span className="truncate">{view === "hub" ? t("panel.tools") : title}</span>
        <span className="hidden font-mono normal-case tracking-normal sm:inline">
          {detect ? detect.tool : view === "yofu" ? t("panel.exactNext") : t("panel.studio")}
        </span>
        <span className="font-mono normal-case tracking-normal">★ {fav.list.length}</span>
      </div>

      {pending && (
        <AddFavoriteDialog
          game={game}
          addr={pending.addr}
          type={pending.type}
          live={live[pending.addr]}
          onCancel={() => setPending(null)}
          onSave={(label) => {
            fav.add(label, pending.addr, pending.type);
            setPending(null);
            notify(t("panel.added", { label: label.trim() || t("panel.untitled") }));
            setView("yofu");
            setTab("fav");
          }}
        />
      )}
    </div>
  );

  if (embedded) {
    return <div className="yofu-studio h-full w-full overflow-hidden">{body}</div>;
  }

  return (
    <div
      className="fixed inset-0 z-40 grid place-items-center p-4"
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
    >
      {body}
    </div>
  );
}
