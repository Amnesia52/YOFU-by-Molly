import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { ScanMode, ValueType } from "../engine/memory";
import { tNow } from "../i18n/messages";

export const isTauri =
  typeof window !== "undefined" &&
  // Tauri 2
  ("__TAURI_INTERNALS__" in window ||
    "__TAURI__" in window ||
    !!(window as unknown as { isTauri?: boolean }).isTauri);

export interface NativeProcess {
  pid: number;
  name: string;
  exe: string | null;
  path: string | null;
  title: string | null;
  memoryMb: number;
  hasWindow: boolean;
}

export interface FileMeta {
  path: string;
  name: string;
  size: number;
}

export interface NativeFavorite {
  id: string;
  label: string;
  addr: string;
  type: string;
  createdAt: number;
  filePath?: string | null;
}

export interface SessionInfo {
  kind: "process" | "file" | string;
  name: string;
  pid: number | null;
  path: string | null;
  memLabel: string;
  attached: boolean;
}

export interface ScanHitDto {
  addr: string;
  prev: number;
}

export interface ScanResultDto {
  count: number;
  hits: ScanHitDto[];
  truncated: boolean;
  bytesScanned: number;
  regions: number;
  note?: string | null;
}

export interface LiveValueDto {
  addr: string;
  value: number;
  ok: boolean;
  frozen: boolean;
}

export interface StatsInfo {
  regions: number;
  hitCount: number;
  frozenCount: number;
  bytesScanned: number;
  kind: string;
}

export async function listProcesses(): Promise<NativeProcess[]> {
  return invoke<NativeProcess[]>("list_processes");
}

const iconCache = new Map<string, string | null>();

export async function getFileIcon(path: string): Promise<string | null> {
  if (!path) return null;
  if (iconCache.has(path)) return iconCache.get(path) ?? null;
  try {
    const icon = await invoke<string | null>("get_file_icon", { path });
    iconCache.set(path, icon);
    return icon;
  } catch {
    iconCache.set(path, null);
    return null;
  }
}

export async function enterGameOverlay(pid: number) {
  return invoke<void>("enter_game_overlay", { pid });
}

export async function showOrbOnGame(pid: number, accent: string) {
  try {
    localStorage.setItem("yofu:orb-accent", accent);
  } catch {
    /* ignore */
  }
  // нативный Win32 Orb + hide main (через show_orb_on_game)
  return invoke<void>("show_orb_on_game", { pid, accent });
}

export async function hideOrbWindow() {
  if (!isTauri) return;
  await invoke("hide_native_orb");
}

export async function showPanelNearOrb() {
  if (!isTauri) return;
  await invoke("show_panel_near_orb");
}

export async function hidePanelWindow() {
  if (!isTauri) return;
  await invoke("hide_panel_window");
}

/** Свернуть панель → снова только нативный ORB. */
export async function collapsePanelToOrb() {
  if (!isTauri) return;
  await invoke("collapse_panel_to_orb");
}

export interface ProcessWindowRect {
  pid: number;
  title: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export async function getProcessWindowRect(pid: number) {
  return invoke<ProcessWindowRect>("get_process_window_rect", { pid });
}

export async function getSessionInfo() {
  return invoke<SessionInfo | null>("get_session_info");
}

export async function expandGameOverlay(pid: number) {
  return invoke<void>("expand_game_overlay", { pid });
}

export async function patchFileBytes(
  filePath: string,
  offsetHex: string,
  value: number,
  valueType: ValueType,
) {
  return invoke<void>("patch_file_bytes", { filePath, offsetHex, value, valueType });
}

export async function pickFile(filters?: { name: string; extensions: string[] }[]): Promise<string | null> {
  if (!isTauri) return null;
  const selected = await open({
    multiple: false,
    directory: false,
    filters: filters ?? [
      { name: tNow("files.saves"), extensions: ["bin", "sav", "dat", "save", "json", "txt"] },
      { name: tNow("files.all"), extensions: ["*"] },
    ],
  });
  if (!selected || Array.isArray(selected)) return null;
  return selected;
}

export async function pickDirectory(): Promise<string | null> {
  if (!isTauri) return null;
  const selected = await open({
    multiple: false,
    directory: true,
  });
  if (!selected || Array.isArray(selected)) return null;
  return selected;
}

export async function fileMeta(path: string) {
  return invoke<FileMeta>("file_meta", { path });
}

export async function attachProcess(pid: number, name: string) {
  return invoke<SessionInfo>("attach_process", { pid, name });
}

export async function attachFile(path: string, name: string) {
  return invoke<SessionInfo>("attach_file", { path, name });
}

/** Мягкий detach памяти (без отката bak/temp). */
export async function detachSession() {
  if (!isTauri) return;
  await invoke("detach");
}

export interface CleanupSessionResult {
  ok: boolean;
  tempsRemoved: number;
  backupsRestored: number;
  message: string;
}

/** ResetToInitialState; preserveHook=true оставляет orb_hook на диске. */
export async function cleanupSession(preserveHook = true) {
  if (!isTauri) return null;
  return invoke<CleanupSessionResult>("cleanup_session_cmd", { preserveHook });
}

/** «Отключить»: полный UI-сброс; хуки на диске по умолчанию сохраняем. */
export async function disconnectAndCleanup(preserveHook = true) {
  if (!isTauri) return;
  await invoke("disconnect_and_cleanup", { preserveHook });
}

/** «Снять хуки»: ResetToInitialState + удаление orb_hook / восстановление .bak. */
export async function purgeHooks() {
  if (!isTauri) return null;
  return invoke<CleanupSessionResult>("purge_hooks_cmd");
}

export async function firstScan(type: ValueType, mode: ScanMode, value?: number, value2?: number) {
  return invoke<ScanResultDto>("first_scan", {
    request: { type, mode, value: value ?? null, value2: value2 ?? null },
  });
}

export async function nextScan(type: ValueType, mode: ScanMode, value?: number, value2?: number) {
  return invoke<ScanResultDto>("next_scan", {
    request: { type, mode, value: value ?? null, value2: value2 ?? null },
  });
}

export interface MemoryDumpDto {
  addr: string;
  length: number;
  hex: string;
  ascii: string;
}

export async function readMemory(addr: string, length = 256) {
  return invoke<MemoryDumpDto>("read_memory", { addr, length });
}

export async function readValues(items: { addr: string; type: ValueType }[]) {
  return invoke<LiveValueDto[]>("read_values", { items });
}

export async function writeValue(addr: string, value: number, valueType: ValueType) {
  return invoke<void>("write_value", { addr, value, valueType });
}

export async function setFrozen(addr: string, frozen: boolean, value?: number, valueType?: ValueType) {
  return invoke<void>("set_frozen", {
    addr,
    frozen,
    value: value ?? null,
    valueType: valueType ?? null,
  });
}

export async function memoryStats() {
  return invoke<StatsInfo>("memory_stats");
}

export async function loadFavorites(key: string) {
  if (!isTauri) return null;
  return invoke<NativeFavorite[]>("load_favorites", { key });
}

export async function saveFavorites(key: string, items: NativeFavorite[]) {
  if (!isTauri) return;
  await invoke("save_favorites", { key, items });
}

export async function loadJson<T>(key: string): Promise<T | null> {
  if (!isTauri) return null;
  const v = await invoke<T | null>("load_json", { key });
  return v ?? null;
}

export async function saveJson(key: string, value: unknown) {
  if (!isTauri) return;
  await invoke("save_json", { key, value });
}

export async function setAlwaysOnTop(enabled: boolean) {
  if (!isTauri) return;
  await invoke("set_always_on_top", { enabled });
}

export async function enterOverlayMode() {
  if (!isTauri) return;
  await invoke("enter_overlay_mode");
}

export async function enterStudioMode() {
  if (!isTauri) return;
  await invoke("enter_studio_mode");
}

export async function hideMain() {
  if (!isTauri) return;
  await invoke("hide_main");
}

export async function showMain() {
  if (!isTauri) return;
  await invoke("show_main");
}

export interface RenpyCandidateDto {
  root: string;
  pid: number | null;
  title: string | null;
  exe: string | null;
}

export interface RenpyDetectDto {
  found: boolean;
  root: string | null;
  gameDir: string | null;
  bridgeInstalled: boolean;
  bridgeAlive: boolean;
  message: string;
  candidates: RenpyCandidateDto[];
  checked: string[];
}

export interface RenpyVarDto {
  name: string;
  value: unknown;
  kind: string;
}

export async function renpyDetect(pid?: number | null, pathHint?: string | null) {
  return invoke<RenpyDetectDto>("renpy_detect", {
    pid: pid ?? null,
    pathHint: pathHint ?? null,
  });
}

export async function renpyInjectBridge(pid?: number | null, pathHint?: string | null) {
  return invoke<RenpyDetectDto>("renpy_inject_bridge", {
    pid: pid ?? null,
    pathHint: pathHint ?? null,
  });
}

export async function renpyListVars() {
  return invoke<RenpyVarDto[]>("renpy_list_vars");
}

export async function renpySetVar(name: string, value: unknown) {
  return invoke<RenpyVarDto>("renpy_set_var", { request: { name, value } });
}

export async function renpyPing() {
  return invoke<boolean>("renpy_ping");
}

/** Unity Mono (Mono.Cecil sidecar) — этап 1: detect / parse / search */
export interface UnityDetectDto {
  found: boolean;
  backend: string;
  exeDirectory: string | null;
  dataDirectory: string | null;
  assemblyPath: string | null;
  message: string;
  il2CppPending: boolean;
}

export interface UnityFieldDto {
  namespace: string;
  className: string;
  fieldName: string;
  fieldType: string;
  isStatic: boolean;
  fieldOffset: number;
  fullClassName?: string | null;
}

export interface UnityClassDto {
  namespace: string;
  className: string;
  fields: UnityFieldDto[];
  fullName?: string | null;
}

export interface UnityInspectDto {
  detect: UnityDetectDto;
  classCount: number;
  fieldCount: number;
  classes: UnityClassDto[];
  fields: UnityFieldDto[];
}

export async function unityMonoDetect(pid?: number | null, pathHint?: string | null) {
  return invoke<UnityDetectDto>("unity_mono_detect", {
    pid: pid ?? null,
    pathHint: pathHint ?? null,
  });
}

export async function unityMonoParse(assemblyPath: string) {
  return invoke<UnityInspectDto>("unity_mono_parse", { assemblyPath });
}

export async function unityMonoSearch(assemblyPath?: string | null, query?: string | null) {
  return invoke<UnityFieldDto[]>("unity_mono_search", {
    assemblyPath: assemblyPath ?? null,
    query: query ?? null,
  });
}

export async function unityMonoInspect(
  pid?: number | null,
  pathHint?: string | null,
  query?: string | null,
) {
  return invoke<UnityInspectDto>("unity_mono_inspect", {
    pid: pid ?? null,
    pathHint: pathHint ?? null,
    query: query ?? null,
  });
}

/** Этап 2: внешний RPM/WPM через mono-2.0-bdwgc (без инъекции). */
export interface UnityFieldSpec {
  namespace: string;
  className: string;
  fieldName: string;
  fieldType: string;
  isStatic: boolean;
}

export interface UnityResolvedField {
  namespace: string;
  className: string;
  fieldName: string;
  fieldType: string;
  isStatic: boolean;
  fieldOffset: number;
  klass: number;
  vtable: number;
  address: number;
  instanceBase: number | null;
}

export interface UnityFieldValueDto {
  ok: boolean;
  address: number;
  fieldType: string;
  value: unknown;
  message: string;
}

export async function unityMonoAttach(pid: number) {
  return invoke<string>("unity_mono_attach", { pid });
}

export async function unityMonoDetach() {
  return invoke<void>("unity_mono_detach");
}

export async function unityMonoResolveField(spec: UnityFieldSpec) {
  return invoke<UnityResolvedField>("unity_mono_resolve_field", { spec });
}

export async function unityMonoReadField(field: UnityResolvedField) {
  return invoke<UnityFieldValueDto>("unity_mono_read_field", { field });
}

export async function unityMonoWriteField(field: UnityResolvedField, value: unknown) {
  return invoke<UnityFieldValueDto>("unity_mono_write_field", { field, value });
}

export async function unityMonoBridgeStatus() {
  return invoke<Record<string, unknown>>("unity_mono_bridge_status");
}

export interface EngineDetectDto {
  engine: string;
  hubModule: string;
  label: string;
  tool: string;
  confidence: string;
  source: string;
  markers: string[];
  modules: string[];
  root: string | null;
  message: string;
}

export async function detectEngine(pid?: number | null, pathHint?: string | null) {
  return invoke<EngineDetectDto>("detect_engine", {
    pid: pid ?? null,
    pathHint: pathHint ?? null,
  });
}

export interface WebCandidateDto {
  root: string;
  kind: string;
  signals: string[];
  pid: number | null;
  exe: string | null;
  title: string | null;
}

export interface WebDetectDto {
  found: boolean;
  root: string | null;
  kind: string | null;
  message: string;
  cdpAlive: boolean;
  cdpPort: number | null;
  candidates: WebCandidateDto[];
}

export interface WebConnectDto {
  ok: boolean;
  port: number;
  title: string | null;
  url: string | null;
  message: string;
}

export interface WebVarDto {
  name: string;
  value: unknown;
  kind: string;
  engine: string;
}

export interface WebSaveHitDto {
  path: string;
  label: string;
  bytes: number;
}

export async function webDetect(pid?: number | null, pathHint?: string | null) {
  return invoke<WebDetectDto>("web_detect", {
    pid: pid ?? null,
    pathHint: pathHint ?? null,
  });
}

export async function webRelaunchWithCdp(opts: {
  exe?: string | null;
  root?: string | null;
  pid?: number | null;
  port?: number | null;
}) {
  return invoke<WebConnectDto>("web_relaunch_with_cdp", {
    request: {
      exe: opts.exe ?? null,
      root: opts.root ?? null,
      pid: opts.pid ?? null,
      port: opts.port ?? null,
    },
  });
}

export interface CdpWatchedApp {
  exe: string;
  workdir: string;
  name: string;
}

/** Сохранить NW.js/Electron в авто-трекер CDP (+ package.json chromium-args). */
export async function cdpRegisterApp(exe: string, workdir?: string | null, name?: string | null) {
  return invoke<void>("cdp_register_app", {
    exe,
    workdir: workdir ?? null,
    name: name ?? null,
  });
}

export async function cdpListWatched() {
  return invoke<CdpWatchedApp[]>("cdp_list_watched");
}

export async function webCdpConnect(port?: number | null) {
  return invoke<WebConnectDto>("web_cdp_connect", { port: port ?? null });
}

export async function webScout(port?: number | null) {
  return invoke<WebVarDto[]>("web_scout", { port: port ?? null });
}

export async function webSetVar(name: string, value: unknown, port?: number | null) {
  return invoke<WebVarDto>("web_set_var", {
    request: { name, value, port: port ?? null },
  });
}

export async function webFindSaves(root?: string | null, pid?: number | null) {
  return invoke<WebSaveHitDto[]>("web_find_saves", {
    root: root ?? null,
    pid: pid ?? null,
  });
}

export async function webReadSaveJson(path: string) {
  return invoke<unknown>("web_read_save_json", { path });
}

export async function webWriteSaveJson(path: string, value: unknown) {
  return invoke<void>("web_write_save_json", { path, value });
}

/** NW.js inject-js-end → HTTP :19222 (NwInjectBridge) */
export interface NwHookStatusDto {
  ok: boolean;
  appFolder: string;
  packageJson: string;
  hookInstalled: boolean;
  bakExists: boolean;
  alive: boolean;
  message: string;
}

export interface NwVarDto {
  path: string;
  type: string;
  value: unknown;
}

export async function nwInstallHook(appFolder: string) {
  return invoke<NwHookStatusDto>("nw_install_hook", { appFolder });
}

export async function nwUninstallHook(appFolder: string) {
  return invoke<NwHookStatusDto>("nw_uninstall_hook", { appFolder });
}

export async function nwGetVariables() {
  return invoke<NwVarDto[]>("nw_get_variables");
}

export async function nwSetVariable(path: string, value: unknown) {
  return invoke<NwVarDto>("nw_set_variable", { path, value });
}

export async function nwHookPing() {
  return invoke<boolean>("nw_hook_ping");
}

export interface NwConnectResultDto {
  ok: boolean;
  mode: "cdp" | "hook" | "needs_cdp_restart" | "needs_bridge" | "cdp_incomplete" | string;
  port: number;
  pid: number | null;
  exe: string | null;
  workdir: string | null;
  title: string | null;
  url: string | null;
  message: string;
  needsRestart: boolean;
}

/** Живой CDP → connect. needs_cdp_restart — один раз после записи 9222 в package.json. */
export async function nwConnect(
  pid?: number | null,
  exePath?: string | null,
  preferForeground = false,
  knownPort?: number | null,
) {
  return invoke<NwConnectResultDto>("nw_connect", {
    pid: pid ?? null,
    exePath: exePath ?? null,
    preferForeground,
    knownPort: knownPort && knownPort > 0 ? knownPort : null,
  });
}

/** Перезапуск с CDP (_isRestarting). При провале вернёт needs_bridge. */
export async function nwActivateCdp(
  pid?: number | null,
  exePath?: string | null,
  preferForeground = false,
) {
  return invoke<NwConnectResultDto>("nw_activate_cdp", {
    pid: pid ?? null,
    exePath: exePath ?? null,
    preferForeground,
  });
}

/** orb_hook + перезапуск — только после провала CDP. */
export async function nwActivateLive(
  pid?: number | null,
  exePath?: string | null,
  preferForeground = false,
) {
  return invoke<NwConnectResultDto>("nw_activate_live", {
    pid: pid ?? null,
    exePath: exePath ?? null,
    preferForeground,
  });
}

export interface ForegroundTargetDto {
  pid: number;
  path: string;
  title: string;
}

export async function getForegroundTarget() {
  return invoke<ForegroundTargetDto | null>("get_foreground_target");
}

/** Открыть URL во внешнем браузере по умолчанию. */
export async function openExternalUrl(url: string) {
  if (!isTauri) {
    window.open(url, "_blank", "noopener,noreferrer");
    return;
  }
  const { openUrl } = await import("@tauri-apps/plugin-opener");
  await openUrl(url);
}

/** Корректно закрыть приложение (cleanup на Exit / CloseRequested). */
export async function exitApp() {
  if (!isTauri) {
    window.close();
    return;
  }
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().close();
}
