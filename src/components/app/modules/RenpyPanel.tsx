import { useCallback, useEffect, useMemo, useState } from "react";
import {
  getSessionInfo,
  isTauri,
  pickDirectory,
  renpyDetect,
  renpyInjectBridge,
  renpyListVars,
  renpySetVar,
  type RenpyDetectDto,
  type RenpyVarDto,
} from "../../../native/bridge";
import { Btn, field } from "../ui";

/** Этап 1: bridge → renpy.store по TCP. */
export default function RenpyPanel({ notify }: { notify: (t: string) => void }) {
  const [detect, setDetect] = useState<RenpyDetectDto | null>(null);
  const [vars, setVars] = useState<RenpyVarDto[]>([]);
  const [filter, setFilter] = useState("");
  const [busy, setBusy] = useState(false);
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [pickedRoot, setPickedRoot] = useState<string | null>(null);

  const refreshDetect = useCallback(async (pathOverride?: string | null) => {
    if (!isTauri) return;
    setBusy(true);
    try {
      const info = await getSessionInfo();
      const pathHint = pathOverride ?? pickedRoot ?? info?.path ?? null;
      const d = await renpyDetect(info?.pid, pathHint);
      setDetect(d);
      if (d.found && d.root) setPickedRoot(d.root);
      notify(d.message);
    } catch (e) {
      notify(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }, [notify, pickedRoot]);

  const refreshVars = useCallback(async () => {
    if (!isTauri) return;
    setBusy(true);
    try {
      const list = await renpyListVars();
      setVars(list);
      const next: Record<string, string> = {};
      for (const v of list) next[v.name] = formatVal(v.value);
      setDrafts(next);
      notify(`Переменных: ${list.length}`);
    } catch (e) {
      setVars([]);
      notify(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }, [notify]);

  useEffect(() => {
    void refreshDetect();
    // только при входе в панель
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!isTauri) return;
    const unsubs: Array<() => void> = [];
    void import("@tauri-apps/api/event").then(({ listen }) => {
      void listen("yofu://session-cleanup", () => {
        setVars([]);
        setDrafts({});
        setFilter("");
      }).then((fn) => unsubs.push(fn));
      void listen("yofu://awaiting-connect", () => {
        setVars([]);
        setDrafts({});
      }).then((fn) => unsubs.push(fn));
    });
    return () => unsubs.forEach((u) => u());
  }, []);

  const filtered = useMemo(() => {
    const q = filter.trim().toLowerCase();
    if (!q) return vars;
    return vars.filter(
      (v) => v.name.toLowerCase().includes(q) || String(v.value).toLowerCase().includes(q),
    );
  }, [vars, filter]);

  const browseFolder = async () => {
    const dir = await pickDirectory();
    if (!dir) return;
    setPickedRoot(dir);
    await refreshDetect(dir);
  };

  const inject = async () => {
    setBusy(true);
    try {
      const info = await getSessionInfo();
      const d = await renpyInjectBridge(info?.pid, pickedRoot ?? detect?.root ?? info?.path);
      setDetect(d);
      if (d.root) setPickedRoot(d.root);
      notify(d.message);
    } catch (e) {
      notify(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const apply = async (name: string) => {
    const raw = drafts[name];
    if (raw == null) return;
    const parsed = parseVal(raw, vars.find((v) => v.name === name)?.kind);
    setBusy(true);
    try {
      const updated = await renpySetVar(name, parsed);
      setVars((list) => list.map((v) => (v.name === name ? updated : v)));
      setDrafts((d) => ({ ...d, [name]: formatVal(updated.value) }));
      notify(`✓ ${name} = ${formatVal(updated.value)}`);
    } catch (e) {
      notify(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const selectCandidate = (root: string) => {
    setDetect(null);
    setVars([]);
    setDrafts({});
    setFilter("");
    setPickedRoot(root);
    void refreshDetect(root);
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden p-5">
      <p className="text-[10px] uppercase text-[#ffb7da]/75" style={{ letterSpacing: "0.3em" }}>
        Этап 1 · Ren&apos;Py bridge
      </p>
      <h2 className="mt-1 text-[20px] text-[#fbf5ff]">renpy.store по именам</h2>
      <p className="mt-2 max-w-2xl text-[13px] font-light leading-relaxed text-[#cfc4ff]/55">
        Сканирует запущенные процессы на папки <code className="text-[#ffd7ec]/80">game/</code> +{" "}
        <code className="text-[#ffd7ec]/80">renpy/</code> / <code className="text-[#ffd7ec]/80">lib/</code> /{" "}
        <code className="text-[#ffd7ec]/80">.rpa</code>. Можно указать папку игры вручную.
      </p>

      <div className="mt-4 rounded-xl border border-white/[0.08] bg-black/25 px-4 py-3 text-[12px] text-[#e4dcff]/80">
        {detect ? (
          <>
            <p>{detect.message}</p>
            {(pickedRoot || detect.root) && (
              <p className="mt-1 truncate font-mono text-[11px] text-[#cfc4ff]/45">
                {pickedRoot ?? detect.root}
              </p>
            )}
            <p className="mt-2 text-[11px] text-[#cfc4ff]/50">
              bridge: {detect.bridgeInstalled ? "файл есть" : "нет"} · socket:{" "}
              {detect.bridgeAlive ? "живой" : "нет ответа"}
              {detect.checked?.length ? ` · проверено путей: ${detect.checked.length}` : ""}
            </p>
          </>
        ) : (
          <p>Проверка…</p>
        )}
      </div>

      {detect && detect.candidates?.length > 0 && (
        <div className="scroll-thin mt-3 max-h-28 overflow-y-auto rounded-xl border border-white/[0.07] bg-black/20">
          {detect.candidates.map((c) => {
            const active = (pickedRoot ?? detect.root) === c.root;
            return (
              <button
                key={c.root}
                type="button"
                onClick={() => selectCandidate(c.root)}
                className={`flex w-full flex-col gap-0.5 border-b border-white/[0.04] px-3 py-2 text-left transition hover:bg-white/[0.05] ${
                  active ? "bg-[#ff5fae]/10" : ""
                }`}
              >
                <span className="truncate text-[12px] text-[#fbf5ff]">
                  {c.title || c.exe || "Ren'Py game"}
                  {c.pid != null ? ` · PID ${c.pid}` : ""}
                </span>
                <span className="truncate font-mono text-[10px] text-[#cfc4ff]/40">{c.root}</span>
              </button>
            );
          })}
        </div>
      )}

      <div className="mt-4 flex flex-wrap gap-2">
        <Btn variant="ghost" disabled={busy} onClick={() => void refreshDetect()}>
          Найти Ren&apos;Py
        </Btn>
        <Btn variant="ghost" disabled={busy} onClick={() => void browseFolder()}>
          Папка игры…
        </Btn>
        <Btn variant="primary" disabled={busy || !(pickedRoot || detect?.found)} onClick={() => void inject()}>
          Установить bridge
        </Btn>
        <Btn variant="ghost" disabled={busy} onClick={() => void refreshVars()}>
          Загрузить переменные
        </Btn>
        <input
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          placeholder="Фильтр имён…"
          className={`${field} min-w-[160px] flex-1`}
        />
      </div>

      <div className="scroll-thin mt-4 min-h-0 flex-1 overflow-y-auto rounded-xl border border-white/[0.07] bg-black/25">
        {filtered.length === 0 ? (
          <p className="p-8 text-center text-[13px] text-[#cfc4ff]/45">
            {detect?.bridgeAlive
              ? "Нет переменных или фильтр пуст — нажмите «Загрузить»"
              : "Запустите игру → Найти / Папка игры → inject → полный рестарт → Загрузить"}
          </p>
        ) : (
          <div
            className="grid grid-cols-[1.2fr_1fr_72px] gap-2 border-b border-white/[0.06] px-3 py-2 text-[10px] uppercase text-[#cfc4ff]/40"
            style={{ letterSpacing: "0.2em" }}
          >
            <span>Имя</span>
            <span>Значение</span>
            <span />
          </div>
        )}
        {filtered.map((v) => (
          <div
            key={v.name}
            className="grid grid-cols-[1.2fr_1fr_72px] items-center gap-2 border-b border-white/[0.04] px-3 py-1.5"
          >
            <div className="min-w-0">
              <p className="truncate font-mono text-[12px] text-[#d9ceff]/85">{v.name}</p>
              <p className="text-[10px] uppercase text-[#cfc4ff]/35">{v.kind}</p>
            </div>
            <input
              value={drafts[v.name] ?? ""}
              onChange={(e) => setDrafts((d) => ({ ...d, [v.name]: e.target.value }))}
              onKeyDown={(e) => e.key === "Enter" && void apply(v.name)}
              className={`${field} h-8 w-full font-mono text-[12px]`}
            />
            <Btn size="sm" disabled={busy} onClick={() => void apply(v.name)}>
              Set
            </Btn>
          </div>
        ))}
      </div>
    </div>
  );
}

function formatVal(v: unknown): string {
  if (v === null || v === undefined) return "null";
  if (typeof v === "string") return v;
  return String(v);
}

function parseVal(raw: string, kind?: string): unknown {
  const t = raw.trim();
  if (t === "null") return null;
  if (t === "true") return true;
  if (t === "false") return false;
  if (kind === "str") return raw;
  if (kind === "int" || /^-?\d+$/.test(t)) return parseInt(t, 10);
  if (kind === "float" || /^-?\d+\.\d+$/.test(t)) return parseFloat(t);
  if ((t.startsWith('"') && t.endsWith('"')) || (t.startsWith("'") && t.endsWith("'"))) {
    return t.slice(1, -1);
  }
  const n = Number(t);
  if (Number.isFinite(n) && t !== "") return n;
  return raw;
}
