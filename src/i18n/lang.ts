export const LANG_KEY = "yofu_lang";
export const LANG_EVENT = "yofu://lang";

export type Lang = "en" | "ru" | "jp";

export const LANGS: { id: Lang; label: string }[] = [
  { id: "en", label: "EN" },
  { id: "ru", label: "RU" },
  { id: "jp", label: "JP" },
];

export function isLang(v: unknown): v is Lang {
  return v === "en" || v === "ru" || v === "jp";
}

export function detectLang(): Lang {
  const raw = (typeof navigator !== "undefined" ? navigator.language : "en").toLowerCase();
  if (raw.startsWith("ru")) return "ru";
  if (raw.startsWith("ja")) return "jp";
  return "en";
}

export function htmlLang(lang: Lang): string {
  return lang === "jp" ? "ja" : lang;
}

export function readLang(): Lang {
  try {
    const stored = window.localStorage.getItem(LANG_KEY);
    if (isLang(stored)) {
      try {
        document.documentElement.lang = htmlLang(stored);
      } catch {
        /* ignore */
      }
      return stored;
    }
  } catch {
    /* ignore */
  }
  const detected = detectLang();
  writeLang(detected);
  return detected;
}

export function writeLang(lang: Lang) {
  try {
    window.localStorage.setItem(LANG_KEY, lang);
  } catch {
    /* ignore */
  }
  try {
    document.documentElement.lang = htmlLang(lang);
  } catch {
    /* ignore */
  }
}

export function interpolate(template: string, vars?: Record<string, string | number>): string {
  if (!vars) return template;
  return template.replace(/\{(\w+)\}/g, (_, key: string) =>
    vars[key] != null ? String(vars[key]) : `{${key}}`,
  );
}
