import { useCallback, useEffect, useMemo, useState } from "react";
import {
  getSessionInfo,
  isTauri,
  nwActivateCdp,
  nwActivateLive,
  nwConnect,
  nwGetVariables,
  nwSetVariable,
  pickDirectory,
  purgeHooks,
  webDetect,
  webFindSaves,
  webReadSaveJson,
  webScout,
  webSetVar,
  type NwConnectResultDto,
  type WebDetectDto,
  type WebSaveHitDto,
  type WebVarDto,
} from "../../../native/bridge";
import { localizeBackendError, localizeBackendMessage } from "../../../i18n/backend";
import { useI18n } from "../../../i18n/I18nProvider";
import { Btn, field } from "../ui";

type Mode = "live" | "saves";
type ConnMode = "cdp" | "hook" | null;
/** idle → needs_cdp → needs_bridge → connected */
type Phase = "idle" | "needs_cdp" | "needs_bridge" | "connected";

function emptyUi() {
  return {
    detect: null as WebDetectDto | null,
    root: null as string | null,
    exe: null as string | null,
    targetTitle: null as string | null,
    pid: null as number | null,
    port: null as number | null,
    connMode: null as ConnMode,
    vars: [] as WebVarDto[],
    engine: "—",
    filter: "",
    drafts: {} as Record<string, string>,
    mode: "live" as Mode,
    saves: [] as WebSaveHitDto[],
    savePath: null as string | null,
    saveRows: [] as { key: string; value: string }[],
    manualPick: false,
    phase: "idle" as Phase,
  };
}

export default function WebJsonPanel({ notify }: { notify: (t: string) => void }) {
  const { t } = useI18n();
  const [detect, setDetect] = useState<WebDetectDto | null>(null);
  const [root, setRoot] = useState<string | null>(null);
  const [exe, setExe] = useState<string | null>(null);
  const [targetTitle, setTargetTitle] = useState<string | null>(null);
  const [pid, setPid] = useState<number | null>(null);
  const [port, setPort] = useState<number | null>(null);
  const [connMode, setConnMode] = useState<ConnMode>(null);
  const [vars, setVars] = useState<WebVarDto[]>([]);
  const [engine, setEngine] = useState("—");
  const [filter, setFilter] = useState("");
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const [mode, setMode] = useState<Mode>("live");
  const [saves, setSaves] = useState<WebSaveHitDto[]>([]);
  const [savePath, setSavePath] = useState<string | null>(null);
  const [saveRows, setSaveRows] = useState<{ key: string; value: string }[]>([]);
  const [manualPick, setManualPick] = useState(false);
  const [phase, setPhase] = useState<Phase>("idle");

  /** Абсолютно чистое начальное состояние панели. */
  const resetToInitialState = useCallback(() => {
    const e = emptyUi();
    setDetect(e.detect);
    setRoot(e.root);
    setExe(e.exe);
    setTargetTitle(e.targetTitle);
    setPid(e.pid);
    setPort(e.port);
    setConnMode(e.connMode);
    setVars(e.vars);
    setEngine(e.engine);
    setFilter(e.filter);
    setDrafts(e.drafts);
    setMode(e.mode);
    setSaves(e.saves);
    setSavePath(e.savePath);
    setSaveRows(e.saveRows);
    setManualPick(e.manualPick);
    setPhase(e.phase);
  }, []);

  const refreshDetect = useCallback(
    async (pathOverride?: string | null, asManual = false, pidOverride?: number | null) => {
      if (!isTauri) return;
      setBusy(true);
      try {
        const info = await getSessionInfo();
        const hintPid =
          pidOverride !== undefined ? pidOverride : asManual || manualPick ? info?.pid : null;
        const hintPath = pathOverride ?? (asManual || manualPick ? root : null) ?? null;
        const d = await webDetect(hintPid, hintPath);
        setDetect(d);
        if (d.cdpPort) setPort(d.cdpPort);
        const primary = d.candidates?.[0];
        if (pathOverride) {
          setRoot(pathOverride);
          setManualPick(true);
        } else if (!manualPick && d.root) {
          setRoot(d.root);
        }
        if (primary?.exe) setExe(primary.exe);
        if (primary?.title) setTargetTitle(primary.title);
        if (primary?.pid != null) setPid(primary.pid);
        else if ((asManual || manualPick) && info?.pid) setPid(info.pid);
        if (phase === "needs_bridge" || phase === "needs_cdp") setPhase("idle");
        notify(localizeBackendMessage(t, d.message));
      } catch (e) {
        notify(localizeBackendError(t, e, "web.connectFail"));
      } finally {
        setBusy(false);
      }
    },
    [notify, root, manualPick, phase],
  );

  useEffect(() => {
    void refreshDetect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!isTauri) return;
    const unsubs: Array<() => void> = [];
    void import("@tauri-apps/api/event").then(({ listen }) => {
      void listen("yofu://session-cleanup", () => {
        resetToInitialState();
      }).then((fn) => unsubs.push(fn));
      void listen("yofu://awaiting-connect", () => {
        setPhase("idle");
        setConnMode(null);
        setVars([]);
        setDrafts({});
        setEngine("—");
        setPid(null);
      }).then((fn) => unsubs.push(fn));
    });
    return () => unsubs.forEach((u) => u());
  }, [resetToInitialState]);

  const filtered = useMemo(() => {
    const q = filter.trim().toLowerCase();
    if (!q) return vars;
    return vars.filter(
      (v) => v.name.toLowerCase().includes(q) || String(v.value).toLowerCase().includes(q),
    );
  }, [vars, filter]);

  const browse = async () => {
    const dir = await pickDirectory();
    if (!dir) return;
    setRoot(dir);
    setManualPick(true);
    await refreshDetect(dir, true);
  };

  const loadVars = async (via: ConnMode, cdpPort?: number | null) => {
    // всегда свежая загрузка — старый список обнуляем до запроса
    setVars([]);
    setDrafts({});
    if (via === "hook") {
      const list = await nwGetVariables();
      const mapped: WebVarDto[] = list.map((v) => ({
        name: v.path,
        value: v.value,
        kind: v.type,
        engine: "hook",
      }));
      setVars(mapped);
      setEngine(mapped[0]?.engine ?? "hook");
      const next: Record<string, string> = {};
      for (const v of mapped) next[v.name] = formatVal(v.value);
      setDrafts(next);
      setMode("live");
      return mapped.length;
    }
    const list = await webScout(cdpPort ?? port);
    setVars(list);
    setEngine(list[0]?.engine ?? "empty");
    const next: Record<string, string> = {};
    for (const v of list) next[v.name] = formatVal(v.value);
    setDrafts(next);
    setMode("live");
    return list.length;
  };

  const applyConnected = async (r: NwConnectResultDto) => {
    setPort(r.port);
    setConnMode(r.mode === "hook" ? "hook" : "cdp");
    if (r.pid != null) setPid(r.pid);
    if (r.exe) setExe(r.exe);
    if (r.workdir) setRoot(r.workdir);
    if (r.title) setTargetTitle(r.title);
    setPhase("connected");
    setDetect((d) =>
      d
        ? {
            ...d,
            cdpAlive: r.mode === "cdp",
            cdpPort: r.mode === "cdp" ? r.port : d.cdpPort,
            message: r.message,
            root: r.workdir ?? d.root,
          }
        : {
            found: true,
            root: r.workdir,
            kind: r.mode,
            message: r.message,
            cdpAlive: r.mode === "cdp",
            cdpPort: r.mode === "cdp" ? r.port : null,
            candidates: [],
          },
    );
    const n = await loadVars(r.mode === "hook" ? "hook" : "cdp", r.port);
    const msg = localizeBackendMessage(t, r.message);
    notify(r.title ? t("web.varsToastTitle", { msg, n, title: r.title }) : t("web.varsToast", { msg, n }));
  };

  const rememberTarget = (r: NwConnectResultDto, opts?: { bindPort?: boolean }) => {
    if (r.exe) setExe(r.exe);
    if (r.workdir) setRoot(r.workdir);
    if (r.pid != null) setPid(r.pid);
    // freePort с needs_cdp_restart не сохраняем — иначе Connect стучится в мёртвый порт
    if (opts?.bindPort !== false && r.port) setPort(r.port);
  };

  /** Connect: живой CDP → bind. Рестарт только если CDP молчит. */
  const connect = async () => {
    if (busy) return;
    setBusy(true);
    try {
      setVars([]);
      setDrafts({});
      setEngine("—");

      const info = await getSessionInfo();
      const exePath = root ?? exe ?? info?.path ?? null;
      const targetPid = pid ?? info?.pid ?? null;
      // Только реально живой CDP-порт (не 19222 и не freePort с баннера рестарта)
      const known =
        connMode === "cdp" && port && port !== 19222
          ? port
          : detect?.cdpAlive && detect.cdpPort && detect.cdpPort !== 19222
            ? detect.cdpPort
            : null;
      setConnMode(null);
      const r = await nwConnect(targetPid, exePath, false, known);

      if (r.mode === "needs_cdp_restart") {
        rememberTarget(r, { bindPort: false });
        setPhase("needs_cdp");
        setConnMode(null);
        notify(localizeBackendMessage(t, r.message));
        return;
      }
      if (r.mode === "needs_bridge") {
        rememberTarget(r, { bindPort: false });
        setPhase("needs_bridge");
        setConnMode(null);
        notify(localizeBackendMessage(t, r.message));
        return;
      }
      // CDP HTTP есть, но webSocketDebuggerUrl ещё нет — мост не предлагаем
      if (r.mode === "cdp_incomplete" || !r.ok) {
        rememberTarget(r);
        setPhase("idle");
        setConnMode(null);
        notify(localizeBackendMessage(t, r.message) || t("web.connectFail"));
        return;
      }
      await applyConnected(r);
    } catch (e) {
      setPhase("idle");
      setConnMode(null);
      notify(localizeBackendError(t, e, "web.connectFail"));
    } finally {
      setBusy(false);
    }
  };

  /** Шаг 2 — включить CDP (package.json) и перезапустить. */
  const enableCdpAndRestart = async () => {
    if (busy) return;
    setBusy(true);
    try {
      setVars([]);
      setDrafts({});
      const info = await getSessionInfo();
      const exePath = root ?? exe ?? info?.path ?? null;
      const r = await nwActivateCdp(pid ?? info?.pid, exePath, false);
      if (r.mode === "needs_bridge") {
        rememberTarget(r);
        setPhase("needs_bridge");
        notify(localizeBackendMessage(t, r.message));
        return;
      }
      if (r.mode === "cdp_incomplete" || !r.ok) {
        rememberTarget(r);
        setPhase("idle");
        notify(localizeBackendMessage(t, r.message) || t("web.cdpFail"));
        return;
      }
      await applyConnected(r);
    } catch (e) {
      notify(localizeBackendError(t, e, "web.cdpFail"));
    } finally {
      setBusy(false);
    }
  };

  /** Шаг 3 — JS-мост только если CDP не сработал. */
  const installBridgeAndRestart = async () => {
    if (busy) return;
    setBusy(true);
    try {
      setVars([]);
      setDrafts({});
      const info = await getSessionInfo();
      const exePath = root ?? exe ?? info?.path ?? null;
      const r = await nwActivateLive(pid ?? info?.pid, exePath, false);
      if (!r.ok) {
        notify(localizeBackendMessage(t, r.message) || t("web.bridgeFail"));
        return;
      }
      await applyConnected(r);
    } catch (e) {
      notify(localizeBackendError(t, e, "web.bridgeFail"));
    } finally {
      setBusy(false);
    }
  };

  /** Снять хуки = ResetToInitialState + удаление файлов. */
  const clearHooks = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const r = await purgeHooks();
      resetToInitialState();
      notify(r?.message ? localizeBackendMessage(t, r.message) : t("web.hooksCleared"));
      await refreshDetect();
    } catch (e) {
      notify(localizeBackendError(t, e, "web.connectFail"));
    } finally {
      setBusy(false);
    }
  };

  const scout = async () => {
    if (busy || phase !== "connected") return;
    setBusy(true);
    try {
      const via: ConnMode = connMode ?? (port === 19222 ? "hook" : "cdp");
      const n = await loadVars(via, port);
      notify(t("web.scoutToast", { n, via: via ?? "?" }));
    } catch (e) {
      setVars([]);
      notify(localizeBackendError(t, e, "web.connectFail"));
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
      const via: ConnMode = connMode ?? (port === 19222 ? "hook" : "cdp");
      const updated =
        via === "hook"
          ? await nwSetVariable(name, parsed).then((v) => ({
              name: v.path,
              value: v.value,
              kind: v.type,
              engine: "hook",
            }))
          : await webSetVar(name, parsed, port);
      setVars((list) => list.map((v) => (v.name === name ? updated : v)));
      setDrafts((d) => ({ ...d, [name]: formatVal(updated.value) }));
      notify(`✓ ${name} = ${formatVal(updated.value)}`);
    } catch (e) {
      notify(localizeBackendError(t, e, "web.connectFail"));
    } finally {
      setBusy(false);
    }
  };

  const loadSaves = async () => {
    if (busy) return;
    if (!root && !pid) {
      notify(t("web.needRoot"));
      return;
    }
    setBusy(true);
    try {
      const info = await getSessionInfo();
      const list = await webFindSaves(root, pid ?? info?.pid);
      setSaves(list);
      setMode("saves");
      notify(list.length ? t("web.savesN", { n: list.length }) : t("web.noSaves"));
    } catch (e) {
      notify(localizeBackendError(t, e, "web.connectFail"));
    } finally {
      setBusy(false);
    }
  };

  const openSave = async (p: string) => {
    setBusy(true);
    try {
      const raw = await webReadSaveJson(p);
      setSavePath(p);
      setSaveRows(flattenJson(raw));
      setMode("saves");
      notify(t("web.opened", { name: p.split(/[/\\]/).pop() ?? p }));
    } catch (e) {
      notify(localizeBackendError(t, e, "web.connectFail"));
    } finally {
      setBusy(false);
    }
  };

  const selectCandidate = (c: WebDetectDto["candidates"][number]) => {
    resetToInitialState();
    setRoot(c.root);
    setExe(c.exe);
    setTargetTitle(c.title);
    setPid(c.pid);
    setManualPick(true);
    void refreshDetect(c.root, true, c.pid);
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden p-5">
      <p className="text-[10px] uppercase text-[#ffb7da]/75" style={{ letterSpacing: "0.3em" }}>
        Web / JSON Inspector
      </p>
      <h2 className="mt-1 text-[20px] text-[#fbf5ff]">{t("web.title")}</h2>
      <p className="mt-2 max-w-2xl text-[13px] font-light leading-relaxed text-[#cfc4ff]/55">{t("web.blurb")}</p>

      <div className="mt-4 rounded-xl border border-white/[0.08] bg-black/25 px-4 py-3 text-[12px] text-[#e4dcff]/80">
        {detect ? (
          <>
            <p>{localizeBackendMessage(t, detect.message)}</p>
            {targetTitle && <p className="mt-1 text-[12px] text-[#ffd7ec]/70">{targetTitle}</p>}
            {root && <p className="mt-1 truncate font-mono text-[11px] text-[#cfc4ff]/45">{root}</p>}
            <p className="mt-2 text-[11px] text-[#cfc4ff]/50">
              {t("web.statusLine", {
                phase,
                link: connMode ? `${connMode}:${port}` : detect.cdpAlive ? `cdp:${detect.cdpPort}` : t("web.none"),
                engine,
              })}
            </p>
          </>
        ) : (
          <p>{t("web.pick")}</p>
        )}
      </div>

      {phase === "needs_cdp" && (
        <div className="mt-3 rounded-xl border border-[#7dd3fc]/35 bg-[#7dd3fc]/10 px-4 py-3">
          <p className="text-[13px] text-[#e0f2fe]">
            {t("web.cdpBanner")}
          </p>
          <div className="mt-3 flex flex-wrap gap-2">
            <Btn variant="primary" disabled={busy} onClick={() => void enableCdpAndRestart()}>
              {t("web.enableCdp")}
            </Btn>
            <Btn variant="ghost" disabled={busy} onClick={() => setPhase("idle")}>
              {t("web.cancel")}
            </Btn>
          </div>
        </div>
      )}

      {phase === "needs_bridge" && (
        <div className="mt-3 rounded-xl border border-[#ff5fae]/35 bg-[#ff5fae]/10 px-4 py-3">
          <p className="text-[13px] text-[#ffd7ec]">
            {t("web.bridgeBanner")}
          </p>
          <div className="mt-3 flex flex-wrap gap-2">
            <Btn variant="primary" disabled={busy} onClick={() => void installBridgeAndRestart()}>
              {t("web.installBridge")}
            </Btn>
            <Btn variant="ghost" disabled={busy} onClick={() => setPhase("idle")}>
              {t("web.cancel")}
            </Btn>
          </div>
        </div>
      )}

      {detect && detect.candidates?.length > 0 && (
        <div className="scroll-thin mt-3 max-h-28 overflow-y-auto rounded-xl border border-white/[0.07] bg-black/20">
          {detect.candidates.map((c) => {
            const active = root === c.root;
            return (
              <button
                key={c.root}
                type="button"
                onClick={() => selectCandidate(c)}
                className={`flex w-full flex-col gap-0.5 border-b border-white/[0.04] px-3 py-2 text-left transition hover:bg-white/[0.05] ${
                  active ? "bg-[#ff5fae]/10" : ""
                }`}
              >
                <span className="truncate text-[12px] text-[#fbf5ff]">
                  {c.title || c.kind}
                  {c.pid != null ? ` · PID ${c.pid}` : ""}
                </span>
                <span className="truncate font-mono text-[10px] text-[#cfc4ff]/40">
                  {c.signals.join(" · ")} — {c.root}
                </span>
              </button>
            );
          })}
        </div>
      )}

      <div className="mt-4 flex flex-wrap items-center gap-2">
        <Btn variant="ghost" disabled={busy} onClick={() => void refreshDetect()}>
          {t("web.find")}
        </Btn>
        <Btn variant="ghost" disabled={busy} onClick={() => void browse()}>
          {t("web.folder")}
        </Btn>
        <Btn variant="primary" disabled={busy} onClick={() => void connect()}>
          {t("web.connect")}
        </Btn>
        <Btn variant="ghost" disabled={busy || phase !== "connected"} onClick={() => void scout()}>
          {t("web.scout")}
        </Btn>
        <Btn variant="ghost" disabled={busy} onClick={() => void loadSaves()}>
          {t("web.saves")}
        </Btn>
        <Btn variant="ghost" disabled={busy} onClick={() => void clearHooks()}>
          {t("web.clearHooks")}
        </Btn>
        <input
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          placeholder={t("web.filter")}
          className={`${field} min-w-[140px] flex-1`}
        />
      </div>

      <div className="mt-3 flex gap-2 text-[11px] uppercase text-[#cfc4ff]/45" style={{ letterSpacing: "0.16em" }}>
        <button
          type="button"
          className={mode === "live" ? "text-[#ffd7ec]" : "hover:text-white"}
          onClick={() => setMode("live")}
        >
          {t("web.live")}
        </button>
        <span>·</span>
        <button
          type="button"
          className={mode === "saves" ? "text-[#ffd7ec]" : "hover:text-white"}
          onClick={() => setMode("saves")}
        >
          {t("web.savesTab")}
        </button>
      </div>

      <div className="scroll-thin mt-3 min-h-0 flex-1 overflow-y-auto rounded-xl border border-white/[0.07] bg-black/25">
        {mode === "live" ? (
          <>
            {filtered.length === 0 ? (
              <p className="p-8 text-center text-[13px] text-[#cfc4ff]/45">
                {phase === "needs_cdp"
                  ? t("web.needCdp")
                  : phase === "needs_bridge"
                    ? t("web.needBridge")
                    : t("web.flow")}
              </p>
            ) : (
              <div
                className="grid grid-cols-[1.2fr_1fr_72px] gap-2 border-b border-white/[0.06] px-3 py-2 text-[10px] uppercase text-[#cfc4ff]/40"
                style={{ letterSpacing: "0.2em" }}
              >
                <span>{t("web.name")}</span>
                <span>{t("web.value")}</span>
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
                  <p className="text-[10px] uppercase text-[#cfc4ff]/35">
                    {v.kind} · {v.engine}
                  </p>
                </div>
                <input
                  value={drafts[v.name] ?? ""}
                  onChange={(e) => setDrafts((d) => ({ ...d, [v.name]: e.target.value }))}
                  onKeyDown={(e) => e.key === "Enter" && void apply(v.name)}
                  className={`${field} h-8 w-full font-mono text-[12px]`}
                />
                <Btn size="sm" disabled={busy} onClick={() => void apply(v.name)}>
                  {t("web.set")}
                </Btn>
              </div>
            ))}
          </>
        ) : (
          <>
            {saves.length > 0 && (
              <div className="border-b border-white/[0.06] p-2">
                {saves.map((s) => (
                  <button
                    key={s.path}
                    type="button"
                    onClick={() => void openSave(s.path)}
                    className={`mb-1 block w-full truncate rounded-lg px-2 py-1.5 text-left text-[12px] hover:bg-white/[0.06] ${
                      savePath === s.path ? "bg-[#ff5fae]/10 text-[#ffd7ec]" : "text-[#e4dcff]/80"
                    }`}
                  >
                    {s.label}{" "}
                    <span className="text-[10px] text-[#cfc4ff]/40">({Math.round(s.bytes / 1024)} KB)</span>
                  </button>
                ))}
              </div>
            )}
            {saveRows.length === 0 ? (
              <p className="p-8 text-center text-[13px] text-[#cfc4ff]/45">
                {t("web.savesHint")}
              </p>
            ) : (
              saveRows.map((row) => (
                <div
                  key={row.key}
                  className="grid grid-cols-[1.2fr_1fr] gap-2 border-b border-white/[0.04] px-3 py-1.5 font-mono text-[12px]"
                >
                  <span className="truncate text-[#d9ceff]/85">{row.key}</span>
                  <span className="truncate text-[#e4dcff]/70">{row.value}</span>
                </div>
              ))
            )}
          </>
        )}
      </div>
    </div>
  );
}

function formatVal(v: unknown): string {
  if (typeof v === "string") return v;
  if (typeof v === "number" || typeof v === "boolean") return String(v);
  try {
    return JSON.stringify(v);
  } catch {
    return String(v);
  }
}

function parseVal(raw: string, kind?: string): unknown {
  const t = (kind ?? "").toLowerCase();
  if (t.includes("bool")) return raw === "true" || raw === "1";
  if (t.includes("num") || t.includes("int") || t.includes("float")) {
    const n = Number(raw);
    return Number.isFinite(n) ? n : raw;
  }
  if (raw === "true" || raw === "false") return raw === "true";
  if (/^-?\d+(\.\d+)?$/.test(raw.trim())) return Number(raw);
  return raw;
}

function flattenJson(raw: unknown, prefix = ""): { key: string; value: string }[] {
  const out: { key: string; value: string }[] = [];
  const walk = (v: unknown, p: string) => {
    if (v && typeof v === "object" && !Array.isArray(v)) {
      for (const [k, x] of Object.entries(v as Record<string, unknown>)) {
        walk(x, p ? `${p}.${k}` : k);
      }
      return;
    }
    if (Array.isArray(v)) {
      v.slice(0, 40).forEach((x, i) => walk(x, `${p}[${i}]`));
      return;
    }
    out.push({ key: p || "(root)", value: formatVal(v) });
  };
  walk(raw, prefix);
  return out.slice(0, 800);
}
