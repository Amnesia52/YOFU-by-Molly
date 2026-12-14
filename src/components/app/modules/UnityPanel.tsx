import { useCallback, useEffect, useMemo, useState } from "react";
import {
  getSessionInfo,
  isTauri,
  pickDirectory,
  unityMonoAttach,
  unityMonoBridgeStatus,
  unityMonoDetach,
  unityMonoInspect,
  unityMonoReadField,
  unityMonoResolveField,
  unityMonoSearch,
  unityMonoWriteField,
  type UnityDetectDto,
  type UnityFieldDto,
  type UnityResolvedField,
} from "../../../native/bridge";
import { Btn, field } from "../ui";

/** Этап 1–2: Mono.Cecil parse + внешний Mono memory bridge. */
export default function UnityPanel({ notify }: { notify: (t: string) => void }) {
  const [detect, setDetect] = useState<UnityDetectDto | null>(null);
  const [fields, setFields] = useState<UnityFieldDto[]>([]);
  const [classCount, setClassCount] = useState(0);
  const [fieldCount, setFieldCount] = useState(0);
  const [filter, setFilter] = useState("");
  const [busy, setBusy] = useState(false);
  const [pickedRoot, setPickedRoot] = useState<string | null>(null);
  const [attached, setAttached] = useState(false);
  const [selected, setSelected] = useState<UnityFieldDto | null>(null);
  const [resolved, setResolved] = useState<UnityResolvedField | null>(null);
  const [liveValue, setLiveValue] = useState<string>("");
  const [draft, setDraft] = useState("");

  const refreshBridge = useCallback(async () => {
    try {
      const st = await unityMonoBridgeStatus();
      setAttached(Boolean(st.attached));
    } catch {
      setAttached(false);
    }
  }, []);

  const runInspect = useCallback(
    async (pathOverride?: string | null, query?: string) => {
      if (!isTauri) return;
      setBusy(true);
      try {
        const info = await getSessionInfo();
        const pathHint = pathOverride ?? pickedRoot ?? info?.path ?? null;
        const r = await unityMonoInspect(info?.pid, pathHint, query ?? filter);
        setDetect(r.detect);
        if (r.detect.exeDirectory) setPickedRoot(r.detect.exeDirectory);
        setClassCount(r.classCount);
        setFieldCount(r.fieldCount);
        setFields(r.fields.length ? r.fields : r.classes.flatMap((c) => c.fields));
        notify(r.detect.message);
      } catch (e) {
        setDetect(null);
        setFields([]);
        notify(e instanceof Error ? e.message : String(e));
      } finally {
        setBusy(false);
      }
    },
    [filter, notify, pickedRoot],
  );

  const runSearch = useCallback(async () => {
    if (!isTauri) return;
    setBusy(true);
    try {
      const list = await unityMonoSearch(detect?.assemblyPath, filter);
      setFields(list);
      notify(`Найдено полей: ${list.length}`);
    } catch (e) {
      notify(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }, [detect?.assemblyPath, filter, notify]);

  const attach = useCallback(async () => {
    if (!isTauri) return;
    setBusy(true);
    try {
      const info = await getSessionInfo();
      const pid = info?.pid;
      if (!pid) {
        notify("Сначала Attach к процессу игры (сканер / процесс)");
        return;
      }
      const msg = await unityMonoAttach(pid);
      setAttached(true);
      notify(msg);
    } catch (e) {
      setAttached(false);
      notify(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
      void refreshBridge();
    }
  }, [notify, refreshBridge]);

  const detach = useCallback(async () => {
    try {
      await unityMonoDetach();
      setAttached(false);
      setResolved(null);
      notify("Mono bridge отключён");
    } catch (e) {
      notify(e instanceof Error ? e.message : String(e));
    }
  }, [notify]);

  const resolveAndRead = useCallback(
    async (f: UnityFieldDto) => {
      if (!attached) {
        notify("Сначала Attach Mono bridge к процессу");
        return;
      }
      setBusy(true);
      setSelected(f);
      try {
        const r = await unityMonoResolveField({
          namespace: f.namespace,
          className: f.className,
          fieldName: f.fieldName,
          fieldType: f.fieldType,
          isStatic: f.isStatic,
        });
        setResolved(r);
        const v = await unityMonoReadField(r);
        const text = formatLive(v.value);
        setLiveValue(text);
        setDraft(text);
        notify(`${v.message} @ 0x${Number(r.address).toString(16)}`);
      } catch (e) {
        setResolved(null);
        setLiveValue("");
        notify(e instanceof Error ? e.message : String(e));
      } finally {
        setBusy(false);
      }
    },
    [attached, notify],
  );

  const writeLive = useCallback(async () => {
    if (!resolved) return;
    setBusy(true);
    try {
      const parsed = parseDraft(resolved.fieldType, draft);
      const v = await unityMonoWriteField(resolved, parsed);
      const text = formatLive(v.value);
      setLiveValue(text);
      setDraft(text);
      notify(`Записано: ${v.message}`);
    } catch (e) {
      notify(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }, [draft, notify, resolved]);

  useEffect(() => {
    void runInspect(null, "");
    void refreshBridge();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const visible = useMemo(() => fields.slice(0, 400), [fields]);

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden p-5">
      <p className="text-[10px] uppercase text-[#ffb7da]/75" style={{ letterSpacing: "0.3em" }}>
        Этап 1–2 · Unity Mono
      </p>
      <h2 className="mt-1 text-[20px] text-[#fbf5ff]">Cecil + Memory Bridge</h2>
      <p className="mt-2 max-w-2xl text-[13px] font-light leading-relaxed text-[#cfc4ff]/55">
        Метаданные через Mono.Cecil; live-значения — RPM/WPM к mono-2.0-bdwgc без инъекции DLL.
      </p>

      <div className="mt-4 flex flex-wrap gap-2">
        <Btn variant="primary" disabled={busy} onClick={() => void runInspect()}>
          Detect + Parse
        </Btn>
        <Btn
          variant="ghost"
          disabled={busy}
          onClick={() =>
            void (async () => {
              const dir = await pickDirectory();
              if (dir) {
                setPickedRoot(dir);
                await runInspect(dir, filter);
              }
            })()
          }
        >
          Папка игры…
        </Btn>
        <Btn variant="ghost" disabled={busy || !detect?.assemblyPath} onClick={() => void runSearch()}>
          Search
        </Btn>
        <Btn variant={attached ? "ghost" : "primary"} disabled={busy} onClick={() => void attach()}>
          {attached ? "Re-attach bridge" : "Attach Mono bridge"}
        </Btn>
        {attached && (
          <Btn variant="ghost" disabled={busy} onClick={() => void detach()}>
            Detach
          </Btn>
        )}
      </div>

      {detect && (
        <div className="mt-4 rounded-xl border border-white/[0.07] bg-white/[0.03] px-4 py-3 text-[13px] text-[#e4dcff]/85">
          <p>{detect.message}</p>
          <p className="mt-1 font-mono text-[11px] text-[#cfc4ff]/45">
            backend: {detect.backend}
            {detect.assemblyPath ? ` · ${detect.assemblyPath}` : ""}
            {attached ? " · bridge: on" : " · bridge: off"}
          </p>
          {detect.found && detect.backend === "mono" && (
            <p className="mt-1 text-[12px] text-[#cfc4ff]/60">
              классов: {classCount} · полей: {fieldCount}
            </p>
          )}
          {detect.il2CppPending && (
            <p className="mt-2 text-[12px] text-[#ffb7da]/80">IL2CPP — в разработке</p>
          )}
        </div>
      )}

      <div className="mt-4 flex flex-wrap items-center gap-2">
        <input
          className={`${field} min-w-[200px] flex-1`}
          placeholder="SearchFields: Player, Gold, Manager…"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void runSearch();
          }}
        />
        {resolved && (
          <>
            <span className="font-mono text-[11px] text-[#cfc4ff]/55">
              0x{Number(resolved.address).toString(16)} · {liveValue}
            </span>
            <input
              className={`${field} w-[140px]`}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void writeLive();
              }}
            />
            <Btn variant="primary" disabled={busy} onClick={() => void writeLive()}>
              Write
            </Btn>
            <Btn
              variant="ghost"
              disabled={busy || !selected}
              onClick={() => selected && void resolveAndRead(selected)}
            >
              Refresh
            </Btn>
          </>
        )}
      </div>

      <div className="scroll-thin mt-3 min-h-0 flex-1 overflow-y-auto overscroll-contain rounded-xl border border-white/[0.06] [scrollbar-gutter:stable]">
        <table className="w-full border-collapse text-left text-[12px]">
          <thead className="sticky top-0 z-[1] bg-[#1a1224]/95 text-[10px] uppercase tracking-wider text-[#cfc4ff]/50 backdrop-blur">
            <tr>
              <th className="px-3 py-2 font-medium">Class</th>
              <th className="px-3 py-2 font-medium">Field</th>
              <th className="px-3 py-2 font-medium">Type</th>
              <th className="px-3 py-2 font-medium">Static</th>
              <th className="px-3 py-2 font-medium">Cecil±</th>
            </tr>
          </thead>
          <tbody>
            {visible.map((f, i) => {
              const active =
                selected &&
                selected.className === f.className &&
                selected.fieldName === f.fieldName &&
                selected.namespace === f.namespace;
              return (
                <tr
                  key={`${f.namespace}.${f.className}.${f.fieldName}.${i}`}
                  className={`cursor-pointer border-t border-white/[0.04] text-[#e4dcff]/90 hover:bg-white/[0.04] ${
                    active ? "bg-[#ff5fae]/10" : ""
                  }`}
                  onClick={() => void resolveAndRead(f)}
                >
                  <td className="max-w-[220px] truncate px-3 py-1.5 font-mono text-[11px] text-[#ffd7ec]/75">
                    {f.namespace ? `${f.namespace}.` : ""}
                    {f.className}
                  </td>
                  <td className="px-3 py-1.5 font-mono">{f.fieldName}</td>
                  <td className="px-3 py-1.5 text-[#cfc4ff]/70">{f.fieldType}</td>
                  <td className="px-3 py-1.5">{f.isStatic ? "static" : "inst"}</td>
                  <td className="px-3 py-1.5 font-mono text-[#cfc4ff]/55">+{f.fieldOffset}</td>
                </tr>
              );
            })}
            {!visible.length && (
              <tr>
                <td colSpan={5} className="px-3 py-8 text-center text-[#cfc4ff]/40">
                  {busy ? "Читаем Assembly-CSharp.dll…" : "Нет полей — Detect + Parse"}
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
      {fields.length > visible.length && (
        <p className="mt-2 text-[11px] text-[#cfc4ff]/40">
          Показаны первые {visible.length} из {fields.length}
        </p>
      )}
    </div>
  );
}

function formatLive(v: unknown): string {
  if (typeof v === "string") return v;
  if (typeof v === "boolean" || typeof v === "number") return String(v);
  return JSON.stringify(v);
}

function parseDraft(fieldType: string, draft: string): unknown {
  const t = fieldType.toLowerCase();
  if (t === "boolean" || t === "bool") {
    return draft === "1" || draft.toLowerCase() === "true";
  }
  if (t === "string") return draft;
  if (t === "single" || t === "float" || t === "double") {
    const n = Number(draft.replace(",", "."));
    if (Number.isNaN(n)) throw new Error("Не число");
    return n;
  }
  const n = Number(draft);
  if (Number.isNaN(n)) throw new Error("Не число");
  return Math.trunc(n);
}
