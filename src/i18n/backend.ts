import type { MessageKey } from "./messages";

type TFn = (key: MessageKey, vars?: Record<string, string | number>) => string;

interface Rule {
  re: RegExp;
  key: MessageKey;
  vars?: (m: RegExpMatchArray) => Record<string, string | number>;
}

const RULES: Rule[] = [
  {
    re: /^Найден (.+) · CDP :(\d+) жив — Connect$/,
    key: "backend.webFoundCdp",
    vars: (m) => ({ engine: m[1], port: m[2] }),
  },
  {
    re: /^Найден (.+) \((.*)\)\. LISTEN по PID: \[(.*)\]\. Connect найдёт CDP или выделит свободный порт\.$/,
    key: "backend.webFoundListen",
    vars: (m) => ({ engine: m[1], signals: m[2], ports: m[3] || "—" }),
  },
  {
    re: /^CDP уже слушает :(\d+) — жмите Connect\.$/,
    key: "backend.webCdpListen",
    vars: (m) => ({ port: m[1] }),
  },
  {
    re: /^Веб-движок не найден\./,
    key: "backend.webNotFound",
  },
  {
    re: /^CDP подключён к :(\d+)$/,
    key: "backend.cdpConnected",
    vars: (m) => ({ port: m[1] }),
  },
  {
    re: /^CDP без перезапуска · (.+)$/,
    key: "backend.cdpNoRestart",
    vars: (m) => ({ url: m[1] }),
  },
  {
    re: /^Мост :(\d+) жив — без перезапуска$/,
    key: "backend.hookAlive",
    vars: (m) => ({ port: m[1] }),
  },
  {
    re: /^В package\.json уже есть --remote-debugging-port, но :(\d+) не отвечает/,
    key: "backend.needsBridgeFlags",
    vars: (m) => ({ port: m[1] }),
  },
  {
    re: /^В package\.json добавлены --remote-debugging-port=(\d+)/,
    key: "backend.needsCdpRestart",
    vars: (m) => ({ port: m[1] }),
  },
  {
    re: /^После перезапуска :(\d+) молчит\./,
    key: "backend.cdpSilentAfterRestart",
    vars: (m) => ({ port: m[1] }),
  },
  {
    re: /^Мост установлен · :(\d+)$/,
    key: "backend.hookInstalled",
    vars: (m) => ({ port: m[1] }),
  },
  {
    re: /^OK · CDP :(\d+)$/,
    key: "backend.cdpOk",
    vars: (m) => ({ port: m[1] }),
  },
  {
    re: /^Hook снят\./,
    key: "backend.hookRemoved",
  },
  {
    re: /^Disconnect: UI сброшен, orb_hook сохранён$/,
    key: "backend.disconnectKeepHook",
  },
  {
    re: /^Сброс · хуки сняты: temp×(\d+), bak×(\d+)$/,
    key: "backend.hooksPurged",
    vars: (m) => ({ temps: m[1], baks: m[2] }),
  },
  {
    re: /^Bridge активен/,
    key: "backend.renpyAlive",
  },
  {
    re: /^Bridge установлен в game\/, но не отвечает/,
    key: "backend.renpyInstalled",
  },
  {
    re: /^Ren'Py найден\. Нажмите/,
    key: "backend.renpyFound",
  },
  {
    re: /^Ren'Py не найден среди запущенных процессов\./,
    key: "backend.renpyNotFound",
  },
  {
    re: /найдено игр: (\d+)/,
    key: "backend.renpyGames",
    vars: (m) => ({ n: m[1] }),
  },
  {
    re: /^Записан (.+) — полностью закройте игру/,
    key: "backend.renpyInjected",
    vars: (m) => ({ path: m[1] }),
  },
  {
    re: /^Разобрано классов: (\d+), полей: (\d+)$/,
    key: "backend.unityParsed",
    vars: (m) => ({ classes: m[1], fields: m[2] }),
  },
  {
    re: /^(.+) · инструмент: (.+) \((.+)\)$/,
    key: "backend.engineTool",
    vars: (m) => ({ label: m[1], tool: m[2], source: m[3] }),
  },
  {
    re: /^Системный\/оверлейный процесс отклонён: (.+)$/,
    key: "backend.rejected",
    vars: (m) => ({ path: m[1] }),
  },
  {
    re: /^После перезапуска мост :(\d+) не ответил$/,
    key: "backend.hookNoReply",
    vars: (m) => ({ port: m[1] }),
  },
  {
    re: /^CDP не найден/,
    key: "backend.cdpMissing",
  },
  {
    re: /^Нет связи с bridge \(порт (\d+)\)/,
    key: "backend.renpyNoBridge",
    vars: (m) => ({ port: m[1] }),
  },
  {
    re: /^Сначала найдите папку Ren'Py игры$/,
    key: "backend.renpyNeedFolder",
  },
];

/** Переводит известные статусы/ошибки бэкенда; технические имена и пути не трогает. */
export function localizeBackendMessage(t: TFn, raw: string | null | undefined): string {
  const text = (raw ?? "").trim();
  if (!text) return "";
  for (const rule of RULES) {
    const m = text.match(rule.re);
    if (!m) continue;
    if (rule.key === "backend.renpyNotFound") return t("backend.renpyNotFound");
    if (rule.key === "backend.renpyGames") {
      const base = text.replace(/\s*· найдено игр: \d+$/, "");
      return `${localizeBackendMessage(t, base)}${t("backend.renpyGames", { n: m[1] })}`;
    }
    return t(rule.key, rule.vars?.(m));
  }
  return text;
}

export function localizeBackendError(t: TFn, err: unknown, fallback: MessageKey): string {
  if (err instanceof Error && err.message) return localizeBackendMessage(t, err.message);
  if (typeof err === "string" && err) return localizeBackendMessage(t, err);
  return t(fallback);
}
