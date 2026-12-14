/** Реальная цель: процесс Windows или файл на диске. */

export type TargetKind = "process" | "file";

export interface Game {
  id: string;
  name: string;
  exe: string;
  pid: number | null;
  mem: string;
  accent: string;
  kind: TargetKind;
  /** Полный путь exe / файла. */
  path?: string;
  /** Заголовок окна процесса. */
  title?: string;
  /** data:image/png;base64,... */
  icon?: string;
}

const PALETTE = ["#A78BFA", "#7DD3FC", "#86EFAC", "#F9A8D4", "#FCD34D", "#93C5FD", "#C4B5FD"];

function hashStr(s: string) {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

export function makeProcessTarget(p: {
  pid: number;
  name: string;
  memoryMb: number;
  path?: string | null;
  title?: string | null;
}): Game {
  const exe = p.name.toLowerCase().endsWith(".exe") ? p.name : `${p.name}.exe`;
  const h = hashStr(`${p.pid}:${p.path || exe}`);
  const baseName = exe.replace(/\.exe$/i, "") || exe;
  return {
    id: `proc-${p.pid}`,
    name: p.title?.trim() || baseName,
    exe,
    pid: p.pid,
    mem: `${p.memoryMb.toFixed(1)} MB`,
    accent: PALETTE[h % PALETTE.length],
    kind: "process",
    path: p.path ?? undefined,
    title: p.title ?? undefined,
  };
}

export function makeFileTarget(fileName: string, size: number, fullPath: string): Game {
  const h = hashStr(fullPath || fileName);
  const name = fileName.replace(/\.[^.]+$/, "") || fileName;
  return {
    id: `file-${h}`,
    name,
    exe: fileName,
    pid: null,
    mem: size > 0 ? `${(size / 1048576).toFixed(2)} MB` : "—",
    accent: PALETTE[h % PALETTE.length],
    kind: "file",
    path: fullPath,
  };
}
