export type ValueType = "byte" | "int16" | "int" | "int64" | "float" | "double";

export type ScanMode =
  | "exact"
  | "bigger"
  | "smaller"
  | "between"
  | "unknown"
  | "increased"
  | "decreased"
  | "changed"
  | "unchanged";

export interface ScanHit {
  addr: string;
  prev: number;
}

export interface ScanState {
  value: string;
  value2: string;
  type: ValueType;
  mode: ScanMode;
  hits: ScanHit[];
  count: number;
  scanned: boolean;
  bytesScanned: number;
  regions: number;
  busy: boolean;
  error: string | null;
}

export const emptyScan: ScanState = {
  value: "",
  value2: "",
  type: "int",
  mode: "exact",
  hits: [],
  count: 0,
  scanned: false,
  bytesScanned: 0,
  regions: 0,
  busy: false,
  error: null,
};

export const VALUE_TYPES: { id: ValueType; label: string }[] = [
  { id: "byte", label: "1 байт" },
  { id: "int16", label: "2 байта" },
  { id: "int", label: "4 байта" },
  { id: "int64", label: "8 байт" },
  { id: "float", label: "Float" },
  { id: "double", label: "Double" },
];

export const fmtAddr = (addr: string | number) => {
  if (typeof addr === "string") {
    return addr.startsWith("0x") || addr.startsWith("0X") ? addr : `0x${addr}`;
  }
  return `0x${addr.toString(16).toUpperCase()}`;
};

export function fmtValue(v: number, type: ValueType) {
  if (type === "float" || type === "double") {
    const r = Math.round(v * 1000) / 1000;
    return Number.isInteger(r) ? r.toFixed(1) : String(r);
  }
  return String(Math.round(v));
}

export function typeLabel(type: ValueType) {
  return VALUE_TYPES.find((t) => t.id === type)?.label ?? type;
}
