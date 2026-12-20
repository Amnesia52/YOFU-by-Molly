import { CircleDot, FolderOpen, Gamepad2, Heart, Layers2, Power, Send, Star } from "lucide-react";
import type { Game } from "../../engine/games";
import { useI18n } from "../../i18n/I18nProvider";
import { isTauri, openExternalUrl } from "../../native/bridge";
import { Btn } from "./ui";

const LINKS = {
  telegram: "https://t.me/+hwkd4qWTIbxlM2Yy",
  vk: "https://vk.ru/club237640241",
  donate: "https://boosty.to/yofu",
} as const;

function openLink(url: string) {
  void openExternalUrl(url).catch(() => undefined);
}

interface Props {
  game: Game | null;
  recents: Game[];
  favCount: number;
  menuOpen: boolean;
  overlay: boolean;
  toast?: { id: number; text: string } | null;
  onPick: () => void;
  onBrowse: () => void;
  onMenu: () => void;
  onDisconnect: () => void;
  onQuick: (g: Game) => void;
  onOverlay: () => void;
}

export default function Dock({
  game,
  recents,
  favCount,
  menuOpen,
  overlay,
  toast = null,
  onPick,
  onBrowse,
  onMenu,
  onDisconnect,
  onQuick,
  onOverlay,
}: Props) {
  const { t } = useI18n();
  return (
    <div
      className="pointer-events-auto mt-[3.4vh] flex flex-col items-center gap-[1.8vh]"
      style={{ animation: "rise-in 0.9s 0.15s both" }}
    >
      {game ? (
        <>
          <div
            className="flex items-center gap-4 rounded-xl border border-white/10 bg-black/80 px-5 py-2.5"
            style={{ borderColor: `${game.accent}44` }}
          >
            <div
              className="grid h-10 w-10 place-items-center rounded-full text-[15px] font-medium text-[#0a0824]"
              style={{ background: game.accent, boxShadow: `0 0 24px ${game.accent}88` }}
            >
              {game.name[0]}
            </div>
            <div className="text-left">
              <p className="text-[15px] font-normal text-[#fbf5ff]" style={{ letterSpacing: "0.08em" }}>
                {game.name}
              </p>
              <p className="flex items-center gap-2 text-[11px] font-light text-[#cfc4ff]/65" style={{ letterSpacing: "0.12em" }}>
                <span className="h-1.5 w-1.5 rounded-full bg-[#6bffb0] shadow-[0_0_8px_1px_rgba(107,255,176,0.8)]" />
                {game.kind === "process" ? `PID ${game.pid}` : t("dock.file")} · {game.exe}
                <Star size={11} className="ml-1 text-[#ffd04d]" /> {favCount}
              </p>
              {game.path && (
                <p className="mt-0.5 max-w-[360px] truncate font-mono text-[10px] text-[#cfc4ff]/40" title={game.path}>
                  {game.path}
                </p>
              )}
            </div>
          </div>
          <div className="flex items-center gap-3">
            <Btn variant="primary" size="lg" icon={<CircleDot size={18} />} onClick={onMenu}>
              {menuOpen ? t("dock.menuOpen") : t("dock.openMenu")}
            </Btn>
            {isTauri && (
              <Btn size="lg" icon={<Layers2 size={17} />} onClick={onOverlay}>
                {overlay ? t("dock.studio") : t("dock.overlay")}
              </Btn>
            )}
            <Btn variant="danger" size="lg" icon={<Power size={17} />} onClick={onDisconnect}>
              {t("dock.disconnect")}
            </Btn>
          </div>
        </>
      ) : (
        <>
          <div className="flex items-center gap-3">
            <Btn variant="primary" size="lg" icon={<Gamepad2 size={19} />} onClick={onPick}>
              {t("dock.pickProcess")}
            </Btn>
            <Btn size="lg" icon={<FolderOpen size={18} />} onClick={onBrowse}>
              {t("dock.openFile")}
            </Btn>
          </div>
          {recents.length > 0 && (
            <div className="flex flex-wrap items-center justify-center gap-2">
              <span className="mr-1 text-[10px] font-light uppercase text-[#b9aef0]/55" style={{ letterSpacing: "0.3em" }}>
                {t("dock.recents")}
              </span>
              {recents.map((g) => (
                <button
                  key={g.id}
                  onClick={() => onQuick(g)}
                  className="flex cursor-pointer items-center gap-2 rounded-full border border-white/10 bg-white/[0.04] px-3 py-1 text-[12px] font-light text-[#e4dcff]/85 backdrop-blur-sm transition hover:border-[#ff9bd0]/45 hover:bg-white/10"
                  style={{ letterSpacing: "0.08em" }}
                >
                  <span className="h-1.5 w-1.5 rounded-full" style={{ background: g.accent }} />
                  {g.name}
                </button>
              ))}
            </div>
          )}
          <p
            className="text-[11px] font-light text-[#b9aef0]/55"
            style={{ letterSpacing: "0.12em" }}
          >
            {t("dock.creators")}
          </p>
        </>
      )}

      <div className="mt-1 flex items-center gap-2">
        <button
          type="button"
          onClick={() => openLink(LINKS.telegram)}
          className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-full border border-white/10 bg-white/[0.04] px-3 text-[11px] font-light text-[#e4dcff]/80 transition hover:border-[#2AABEE]/45 hover:bg-white/[0.08] hover:text-white"
          title="Telegram"
        >
          <Send size={12} />
          Telegram
        </button>
        <button
          type="button"
          onClick={() => openLink(LINKS.vk)}
          className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-full border border-white/10 bg-white/[0.04] px-3 text-[11px] font-light text-[#e4dcff]/80 transition hover:border-[#4A76A8]/50 hover:bg-white/[0.08] hover:text-white"
          title="VK"
        >
          VK
        </button>
        <button
          type="button"
          onClick={() => openLink(LINKS.donate)}
          className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-full border border-[#ff9bd0]/35 bg-[#ff9bd0]/10 px-3 text-[11px] font-light text-[#ffd0e8] transition hover:border-[#ff9bd0]/55 hover:bg-[#ff9bd0]/18 hover:text-white"
          title={t("dock.support")}
        >
          <Heart size={12} />
          {t("dock.support")}
        </button>
      </div>

      <div className="flex min-h-[2.4rem] items-start justify-center">
        {toast && (
          <div
            key={toast.id}
            className="pointer-events-none rounded-lg border border-white/15 bg-black/90 px-5 py-2.5 text-center text-[12px] font-light text-[#f0f0f0]"
            style={{
              letterSpacing: "0.1em",
              animation: "dock-toast-in 0.35s cubic-bezier(.2,.8,.2,1) both",
            }}
          >
            {toast.text}
          </div>
        )}
      </div>
    </div>
  );
}
