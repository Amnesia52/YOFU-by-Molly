import { FolderOpen, RefreshCw, Search, ShieldAlert, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type Ref } from "react";
import { makeProcessTarget, type Game } from "../../engine/games";
import { localizeBackendError, localizeBackendMessage } from "../../i18n/backend";
import { useI18n } from "../../i18n/I18nProvider";
import { getFileIcon, listProcesses } from "../../native/bridge";
import { Btn, IconBtn, field, glass } from "./ui";

interface Props {
  files: Game[];
  initialSelected: string | null;
  connecting: boolean;
  onClose: () => void;
  onBrowse: () => void;
  onConnect: (g: Game) => void;
}

type FilterMode = "windows" | "all";

export default function ProcessPicker({ files, initialSelected, connecting, onClose, onBrowse, onConnect }: Props) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState<string | null>(initialSelected);
  const [live, setLive] = useState<Game[]>([]);
  const [loadingLive, setLoadingLive] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState<FilterMode>("windows");
  const selectedRef = useRef<HTMLButtonElement>(null);

  const refreshLive = async () => {
    setLoadingLive(true);
    setError(null);
    try {
      const procs = await listProcesses();
      const byPid = new Map<number, Game>();
      for (const p of procs) {
        if (byPid.has(p.pid)) continue;
        byPid.set(
          p.pid,
          makeProcessTarget({
            pid: p.pid,
            name: p.name,
            memoryMb: p.memoryMb,
            path: p.path,
            title: p.title,
          }),
        );
      }
      const list = [...byPid.values()];
      setLive(list);
      if (list.length === 0) setError(t("picker.emptyAdmin"));

      // иконки подгружаем фоном (сначала процессы с окнами)
      void (async () => {
        const withIcons = [...list];
        const prefer = withIcons.filter((g) => g.title).concat(withIcons.filter((g) => !g.title));
        for (const g of prefer.slice(0, 80)) {
          if (!g.path) continue;
          const icon = await getFileIcon(g.path);
          if (!icon) continue;
          g.icon = icon;
          setLive((prev) => prev.map((x) => (x.id === g.id ? { ...x, icon } : x)));
        }
      })();
    } catch (e) {
      setLive([]);
      setError(localizeBackendError(t, e, "picker.emptyAdmin"));
    } finally {
      setLoadingLive(false);
    }
  };

  useEffect(() => {
    void refreshLive();
  }, []);

  useEffect(() => {
    selectedRef.current?.scrollIntoView({ block: "nearest" });
  }, [selected]);

  const processes = useMemo(() => {
    const q = query.trim().toLowerCase();
    return live.filter((g) => {
      if (filter === "windows" && !g.title) return false;
      if (!q) return true;
      return (
        g.name.toLowerCase().includes(q) ||
        g.exe.toLowerCase().includes(q) ||
        (g.path?.toLowerCase().includes(q) ?? false) ||
        (g.title?.toLowerCase().includes(q) ?? false) ||
        String(g.pid).includes(q)
      );
    });
  }, [live, query, filter]);

  const fileList = useMemo(() => {
    const q = query.trim().toLowerCase();
    const unique = new Map<string, Game>();
    for (const g of files) {
      const key = g.path || g.id;
      if (!unique.has(key)) unique.set(key, g);
    }
    return [...unique.values()].filter((g) => {
      if (!q) return true;
      return g.name.toLowerCase().includes(q) || g.exe.toLowerCase().includes(q) || (g.path?.toLowerCase().includes(q) ?? false);
    });
  }, [files, query]);

  const catalog = useMemo(() => [...processes, ...fileList], [processes, fileList]);
  const current = catalog.find((g) => g.id === selected) ?? null;

  return (
    <div
      className="fixed inset-0 z-[60] grid place-items-center bg-[#02010c]/60 p-4 backdrop-blur-[3px]"
      style={{ animation: "fade-in 0.25s both" }}
      onMouseDown={(e) => e.target === e.currentTarget && !connecting && onClose()}
    >
      <div
        className={`${glass} flex max-h-[84vh] w-[min(680px,94vw)] flex-col overflow-hidden rounded-2xl`}
        style={{ animation: "modal-in 0.35s cubic-bezier(.2,.8,.2,1) both" }}
      >
        <div className="flex items-center justify-between border-b border-white/[0.06] px-5 py-4">
          <div>
            <h2 className="font-mincho text-[18px] text-[#fdf3ff]" style={{ letterSpacing: "0.2em" }}>
              {t("picker.title")}
            </h2>
            <p className="mt-1 text-[11px] font-light text-[#cfc4ff]/55" style={{ letterSpacing: "0.14em" }}>
              {t("picker.counts", { procs: processes.length, files: fileList.length })}
            </p>
          </div>
          <div className="flex items-center gap-1">
            <IconBtn onClick={() => void refreshLive()} disabled={connecting || loadingLive} title={t("picker.refresh")}>
              <RefreshCw size={15} className={loadingLive ? "animate-spin" : undefined} />
            </IconBtn>
            <IconBtn onClick={onClose} disabled={connecting} title={t("picker.close")}>
              <X size={17} />
            </IconBtn>
          </div>
        </div>

        {connecting && current ? (
          <div className="flex flex-col items-center gap-5 px-8 py-14">
            <div
              className="grid h-16 w-16 place-items-center rounded-full text-[22px] font-medium text-[#0a0824]"
              style={{ background: current.accent, boxShadow: `0 0 40px ${current.accent}99`, animation: "pulse-dot 1.4s ease-in-out infinite" }}
            >
              {current.name[0]}
            </div>
            <p className="text-[16px] text-[#fbf5ff]" style={{ letterSpacing: "0.1em" }}>
              {current.name}
            </p>
            <p className="max-w-[420px] truncate text-center text-[11px] font-light text-[#cfc4ff]/55">{current.path || current.exe}</p>
            <p className="text-[12px] font-light text-[#d9ceff]/70" style={{ letterSpacing: "0.18em" }}>
              {current.kind === "process" ? t("picker.connectingOrb") : t("picker.readingFile")}
            </p>
          </div>
        ) : (
          <>
            <div className="flex flex-wrap items-center gap-2 px-5 pt-4">
              <div className="relative min-w-[200px] flex-1">
                <Search size={15} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-white/30" />
                <input
                  autoFocus
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder={t("picker.search")}
                  className={`${field} w-full pl-9`}
                />
              </div>
              <div className="flex rounded-xl bg-black/25 p-1">
                {(
                  [
                    ["windows", t("picker.withWindow")],
                    ["all", t("picker.all")],
                  ] as const
                ).map(([id, label]) => (
                  <button
                    key={id}
                    type="button"
                    onClick={() => setFilter(id)}
                    className={`cursor-pointer rounded-lg px-3 py-1.5 text-[11px] transition ${
                      filter === id ? "bg-[#ff5fae]/25 text-white" : "text-[#cfc4ff]/60 hover:text-white"
                    }`}
                  >
                    {label}
                  </button>
                ))}
              </div>
            </div>

            <div className="scroll-thin mt-3 min-h-[160px] flex-1 overflow-y-auto overscroll-contain px-3 pb-2 [scrollbar-gutter:stable]">
              {error && <p className="px-2 py-3 text-center text-[12px] text-[#ff9aa6]/90">{localizeBackendMessage(t, error)}</p>}
              {!error && processes.length === 0 && fileList.length === 0 && (
                <p className="py-10 text-center text-[13px] font-light text-[#cfc4ff]/50">
                  {loadingLive ? t("picker.loading") : t("picker.none")}
                </p>
              )}

              {processes.length > 0 && (
                <p className="px-2 pb-1 pt-2 text-[10px] font-light uppercase text-[#cfc4ff]/40" style={{ letterSpacing: "0.28em" }}>
                  {t("picker.windows")}
                </p>
              )}
              {processes.map((g) => (
                <ProcessRow
                  key={g.id}
                  g={g}
                  active={g.id === selected}
                  rowRef={g.id === selected ? selectedRef : undefined}
                  onSelect={() => setSelected(g.id)}
                  onConnect={() => onConnect(g)}
                />
              ))}

              {fileList.length > 0 && (
                <p className="px-2 pb-1 pt-3 text-[10px] font-light uppercase text-[#cfc4ff]/40" style={{ letterSpacing: "0.28em" }}>
                  {t("picker.files")}
                </p>
              )}
              {fileList.map((g) => (
                <ProcessRow
                  key={g.id}
                  g={g}
                  active={g.id === selected}
                  rowRef={g.id === selected ? selectedRef : undefined}
                  onSelect={() => setSelected(g.id)}
                  onConnect={() => onConnect(g)}
                />
              ))}
            </div>

            <div className="flex items-center gap-2 border-t border-white/[0.06] px-3.5 py-2 text-[11px] font-light text-[#cfc4ff]/50" style={{ letterSpacing: "0.08em" }}>
              <ShieldAlert size={13} className="shrink-0 text-[#ffb347]/80" />
              {t("picker.hint")}
            </div>

            <div className="flex items-center justify-between gap-3 border-t border-white/[0.06] px-5 py-3.5">
              <Btn icon={<FolderOpen size={15} />} onClick={onBrowse}>
                {t("picker.openFile")}
              </Btn>
              <div className="flex gap-2.5">
                <Btn onClick={onClose}>{t("picker.cancel")}</Btn>
                <Btn variant="primary" disabled={!current} onClick={() => current && onConnect(current)}>
                  {t("picker.connect")}
                </Btn>
              </div>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

function ProcessRow({
  g,
  active,
  rowRef,
  onSelect,
  onConnect,
}: {
  g: Game;
  active: boolean;
  rowRef?: Ref<HTMLButtonElement>;
  onSelect: () => void;
  onConnect: () => void;
}) {
  const { t } = useI18n();
  return (
    <button
      ref={rowRef}
      type="button"
      onClick={onSelect}
      onDoubleClick={onConnect}
      className={`group flex w-full items-center gap-3 rounded-xl border px-3 py-2.5 text-left transition ${
        active ? "cursor-pointer border-[#ff9bd0]/40 bg-[#ff6fb5]/10" : "cursor-pointer border-transparent hover:bg-white/[0.05]"
      }`}
    >
      <div
        className="grid h-10 w-10 shrink-0 place-items-center overflow-hidden rounded-xl text-[15px] font-medium text-[#0a0824]"
        style={{ background: g.icon ? "rgba(255,255,255,0.06)" : g.accent, boxShadow: active ? `0 0 20px ${g.accent}88` : "none" }}
      >
        {g.icon ? <img src={g.icon} alt="" className="h-8 w-8 object-contain" draggable={false} /> : g.name[0]}
      </div>
      <div className="min-w-0 flex-1">
        <p className="truncate text-[14px] text-[#fbf5ff]" style={{ letterSpacing: "0.06em" }}>
          {g.name}
        </p>
        <p className="mt-0.5 truncate font-mono text-[10px] text-[#cfc4ff]/45">{g.path || g.exe}</p>
        <p className="mt-0.5 flex flex-wrap items-center gap-2 text-[10px] font-light text-[#cfc4ff]/55" style={{ letterSpacing: "0.08em" }}>
          <span className="rounded bg-white/10 px-1.5 py-px uppercase">{g.kind === "process" ? t("picker.kindProcess") : t("picker.kindFile")}</span>
          <span>{g.exe}</span>
          {g.pid != null && <span>PID {g.pid}</span>}
        </p>
      </div>
      <div className="shrink-0 text-right text-[11px] font-light text-[#cfc4ff]/60">
        <p className="flex items-center justify-end gap-1.5">
          <span className={`h-1.5 w-1.5 rounded-full ${g.title ? "bg-[#6bffb0]" : "bg-[#7d73b8]"}`} />
          {g.mem}
        </p>
      </div>
    </button>
  );
}
