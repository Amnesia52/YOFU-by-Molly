import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { isTauri } from "../native/bridge";
import { LANG_EVENT, LANG_KEY, detectLang, isLang, writeLang, type Lang } from "./lang";
import { translate, type MessageKey } from "./messages";

interface I18nValue {
  lang: Lang;
  setLang: (lang: Lang) => void;
  t: (key: MessageKey, vars?: Record<string, string | number>) => string;
}

const I18nContext = createContext<I18nValue | null>(null);

async function broadcastLang(lang: Lang) {
  if (!isTauri) return;
  try {
    const { emit } = await import("@tauri-apps/api/event");
    await emit(LANG_EVENT, lang);
  } catch {
    /* ignore */
  }
}

function initialLang(): Lang {
  try {
    const stored = window.localStorage.getItem(LANG_KEY);
    if (isLang(stored)) {
      writeLang(stored);
      return stored;
    }
  } catch {
    /* ignore */
  }
  const detected = detectLang();
  writeLang(detected);
  return detected;
}

export function I18nProvider({ children }: { children: ReactNode }) {
  const [lang, setLangState] = useState<Lang>(() => initialLang());

  const apply = useCallback((next: Lang, persist: boolean) => {
    if (persist) writeLang(next);
    else {
      try {
        document.documentElement.lang = next === "jp" ? "ja" : next;
      } catch {
        /* ignore */
      }
    }
    setLangState(next);
  }, []);

  const setLang = useCallback(
    (next: Lang) => {
      apply(next, true);
      void broadcastLang(next);
    },
    [apply],
  );

  useEffect(() => {
    writeLang(lang);
    const onStorage = (e: StorageEvent) => {
      if (e.key !== LANG_KEY) return;
      if (isLang(e.newValue)) apply(e.newValue, false);
    };
    window.addEventListener("storage", onStorage);

    let unlisten: (() => void) | undefined;
    if (isTauri) {
      void import("@tauri-apps/api/event").then(({ listen }) => {
        void listen<Lang>(LANG_EVENT, (ev) => {
          if (isLang(ev.payload)) apply(ev.payload, true);
        }).then((fn) => {
          unlisten = fn;
        });
      });
    }

    return () => {
      window.removeEventListener("storage", onStorage);
      unlisten?.();
    };
    // lang is applied on mount only for html lang; listeners stay for the window lifetime
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [apply]);

  const t = useCallback(
    (key: MessageKey, vars?: Record<string, string | number>) => translate(lang, key, vars),
    [lang],
  );

  const value = useMemo(() => ({ lang, setLang, t }), [lang, setLang, t]);
  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n() {
  const ctx = useContext(I18nContext);
  if (!ctx) throw new Error("I18nProvider missing");
  return ctx;
}
