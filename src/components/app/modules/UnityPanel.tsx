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
import { localizeBackendError, localizeBackendMessage } from "../../../i18n/backend";
import { useI18n } from "../../../i18n/I18nProvider";
import { Btn, field } from "../ui";

/** Этап 1–2: Mono.Cecil parse + внешний Mono memory bridge. */
export default function UnityPanel({ notify }: { notify: (t: string) => void }) {
  const { t } = useI18n();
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
        notify(localizeBackendMessage(t, r.detect.message));
      } catch (e) {
        setDetect(null);
        setFields([]);
        notify(localizeBackendError(t, e, "unity.empty"));
      } finally {
        setBusy(false);
      }
    },
    [filter, notify, pickedRoot, t],
  );

  const runSearch = useCallback(async () => {
    if (!isTauri) return;
    setBusy(true);
    try {
      const list = await unityMonoSearch(detect?.assemblyPath, filter);
      setFields(list);
      notify(t("unity.fields", { n: list.length }));
    } catch (e) {
      notify(localizeBackendError(t, e, "unity.empty"));
    } finally {
      setBusy(false);
    }
  }, [detect?.assemblyPath, filter, notify, t]);

  const attach = useCallback(async () => {
    if (!isTauri) return;
    setBusy(true);
    try {
      const info = await getSessionInfo();
      const pid = info?.pid;
      if (!pid) {
        notify(t("unity.needAttach"));
        return;
      }
      const msg = await unityMonoAttach(pid);
      setAttached(true);
      notify(localizeBackendMessage(t, msg));
    } catch (e) {
      setAttached(false);
      notify(localizeBackendError(t, e, "unity.needAttach"));
    } finally {
      setBusy(false);
      void refreshBridge();
    }
  }, [notify, refreshBridge, t]);

  const detach = useCallback(async () => {
    try {
      await unityMonoDetach();
      setAttached(false);
      setResolved(null);
      notify(t("unity.detached"));
    } catch (e) {
      notify(localizeBackendError(t, e, "unity.needAttach"));
    }
  }, [notify, t]);

  const resolveAndRead = useCallback(
    async (f: UnityFieldDto) => {
      if (!attached) {
        notify(t("unity.needBridge"));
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
        notify(`${localizeBackendMessage(t, v.message)} @ 0x${Number(r.address).toString(16)}`);
      } catch (e) {
        setResolved(null);
        setLiveValue("");
        notify(localizeBackendError(t, e, "unity.needBridge"));
      } finally {
        setBusy(false);
      }
    },
    [attached, notify, t],
  );

  const writeLive = useCallback(async () => {
    if (!resolved) return;
    setBusy(true);
    try {
      const parsed = parseDraft(resolved.fieldType, draft, t("unity.notNumber"));
      const v = await unityMonoWriteField(resolved, parsed);
      const text = formatLive(v.value);
      setLiveValue(text);
      setDraft(text);
      notify(t("unity.written", { msg: localizeBackendMessage(t, v.message) }));
    } catch (e) {
      notify(localizeBackendError(t, e, "unity.notNumber"));
    } finally {
      setBusy(false);
    }
  }, [draft, notify, resolved, t]);

  useEffect(() => {
    void runInspect(null, "");
    void refreshBridge();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const visible = useMemo(() => fields.slice(0, 400), [fields]);

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden p-5">
      <p className="text-[10px] uppercase text-[#ffb7da]/75" style={{ letterSpacing: "0.3em" }}>
        {t("unity.stage")}
      </p>
      <h2 className="mt-1 text-[20px] text-[#fbf5ff]">{t("unity.title")}</h2>
      <p className="mt-2 max-w-2xl text-[13px] font-light leading-relaxed text-[#cfc4ff]/55">
        {t("unity.blurb")}
      </p>

      <div className="mt-4 flex flex-wrap gap-2">
        <Btn variant="primary" disabled={busy} onClick={() => void runInspect()}>
          {t("unity.detect")}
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
          {t("unity.folder")}
        </Btn>
        <Btn variant="ghost" disabled={busy || !detect?.assemblyPath} onClick={() => void runSearch()}>
          {t("unity.search")}
        </Btn>
        <Btn variant={attached ? "ghost" : "primary"} disabled={busy} onClick={() => void attach()}>
          {attached ? t("unity.reattach") : t("unity.attach")}
        </Btn>
        {attached && (
          <Btn variant="ghost" disabled={busy} onClick={() => void detach()}>
            {t("unity.detach")}
          </Btn>
        )}
      </div>

      {detect && (
        <div className="mt-4 rounded-xl border border-white/[0.07] bg-white/[0.03] px-4 py-3 text-[13px] text-[#e4dcff]/85">
          <p>{localizeBackendMessage(t, detect.message)}</p>
          <p className="mt-1 font-mono text-[11px] text-[#cfc4ff]/45">
            {t("unity.backendLine", { backend: detect.backend })}
            {detect.assemblyPath ? ` · ${detect.assemblyPath}` : ""}
            {attached ? ` · ${t("unity.bridgeOn")}` : ` · ${t("unity.bridgeOff")}`}
          </p>
          {detect.found && detect.backend === "mono" && (
            <p className="mt-1 text-[12px] text-[#cfc4ff]/60">
              {t("unity.counts", { classes: classCount, fields: fieldCount })}
            </p>
          )}
          {detect.il2CppPending && (
            <p className="mt-2 text-[12px] text-[#ffb7da]/80">{t("unity.il2cpp")}</p>
          )}
        </div>
      )}

      <div className="mt-4 flex flex-wrap items-center gap-2">
        <input
          className={`${field} min-w-[200px] flex-1`}
          placeholder={t("unity.filter")}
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
              {t("unity.write")}
            </Btn>
            <Btn
              variant="ghost"
              disabled={busy || !selected}
              onClick={() => selected && void resolveAndRead(selected)}
            >
              {t("unity.refresh")}
            </Btn>
          </>
        )}
      </div>

      <div className="scroll-thin mt-3 min-h-0 flex-1 overflow-y-auto overscroll-contain rounded-xl border border-white/[0.06] [scrollbar-gutter:stable]">
        <table className="w-full border-collapse text-left text-[12px]">
          <thead className="sticky top-0 z-[1] bg-[#1a1224]/95 text-[10px] uppercase tracking-wider text-[#cfc4ff]/50 backdrop-blur">
            <tr>
              <th className="px-3 py-2 font-medium">{t("unity.class")}</th>
              <th className="px-3 py-2 font-medium">{t("unity.field")}</th>
              <th className="px-3 py-2 font-medium">{t("unity.type")}</th>
              <th className="px-3 py-2 font-medium">{t("unity.static")}</th>
              <th className="px-3 py-2 font-medium">{t("unity.cecil")}</th>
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
                  <td className="px-3 py-1.5">{f.isStatic ? t("unity.static") : t("unity.inst")}</td>
                  <td className="px-3 py-1.5 font-mono text-[#cfc4ff]/55">+{f.fieldOffset}</td>
                </tr>
              );
            })}
            {!visible.length && (
              <tr>
                <td colSpan={5} className="px-3 py-8 text-center text-[#cfc4ff]/40">
                  {busy ? t("unity.reading") : t("unity.empty")}
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
      {fields.length > visible.length && (
        <p className="mt-2 text-[11px] text-[#cfc4ff]/40">
          {t("unity.shown", { shown: visible.length, total: fields.length })}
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

function parseDraft(fieldType: string, draft: string, notNumber: string): unknown {
  const kind = fieldType.toLowerCase();
  if (kind === "boolean" || kind === "bool") {
    return draft === "1" || draft.toLowerCase() === "true";
  }
  if (kind === "string") return draft;
  if (kind === "single" || kind === "float" || kind === "double") {
    const n = Number(draft.replace(",", "."));
    if (Number.isNaN(n)) throw new Error(notNumber);
    return n;
  }
  const n = Number(draft);
  if (Number.isNaN(n)) throw new Error(notNumber);
  return Math.trunc(n);
}
