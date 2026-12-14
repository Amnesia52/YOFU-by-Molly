(() => {
  const MAX = 1000;
  const STR_MAX = 200;
  const list = [];
  const seen = typeof WeakSet !== "undefined" ? new WeakSet() : null;
  let engine = "generic";

  const skipName = (k) => {
    if (!k || typeof k !== "string") return true;
    if (k.startsWith("webkit") || k.startsWith("on") || k.startsWith("__")) return true;
    return false;
  };

  const skipRoot = new Set([
    "window", "self", "top", "parent", "frames", "globalThis", "document", "location",
    "navigator", "chrome", "nw", "require", "module", "exports", "performance", "crypto",
    "indexedDB", "localStorage", "sessionStorage", "webkitStorageInfo", "CSS", "HTMLElement",
    "Node", "Event", "Promise", "JSON", "Math", "Intl", "console", "alert", "confirm",
    "prompt", "setTimeout", "setInterval", "clearTimeout", "clearInterval", "fetch",
    "XMLHttpRequest", "WebSocket", "Worker", "SharedWorker", "Atomics", "SharedArrayBuffer",
    "Array", "Object", "Function", "String", "Number", "Boolean", "Symbol", "Map", "Set",
    "WeakMap", "WeakSet", "Proxy", "Reflect", "Error", "EvalError", "TypeError", "RegExp",
    "Date", "ArrayBuffer", "DataView", "Uint8Array", "Int32Array", "Float64Array",
    "Buffer", "process", "GLOBAL", "root", "constructor", "prototype", "__proto__",
  ]);

  const push = (name, value) => {
    if (list.length >= MAX) return false;
    const t = typeof value;
    if (t === "number") {
      if (!Number.isFinite(value)) return true;
      list.push({ name, value, kind: "number" });
      return true;
    }
    if (t === "boolean") {
      list.push({ name, value, kind: "boolean" });
      return true;
    }
    if (t === "string") {
      if (value.length >= STR_MAX) return true;
      list.push({ name, value, kind: "string" });
      return true;
    }
    return true;
  };

  const walk = (obj, prefix, depth) => {
    if (list.length >= MAX || !obj || depth > 3) return;
    const t = typeof obj;
    if (t !== "object") return;
    try {
      if (seen) {
        if (seen.has(obj)) return;
        seen.add(obj);
      }
    } catch (e) {
      return;
    }

    let keys;
    try {
      keys = Object.keys(obj);
    } catch (e) {
      return;
    }
    const n = Math.min(keys.length, depth === 0 ? 180 : 40);
    for (let i = 0; i < n; i++) {
      if (list.length >= MAX) return;
      const k = keys[i];
      if (skipName(k)) continue;
      let v;
      try {
        v = obj[k];
      } catch (e) {
        continue;
      }
      const path = prefix ? prefix + "." + k : k;
      const vt = typeof v;
      if (vt === "number" || vt === "boolean" || vt === "string") {
        push(path, v);
      } else if (v && vt === "object" && !Array.isArray(v) && depth < 2) {
        walk(v, path, depth + 1);
      } else if (Array.isArray(v) && v.length && depth < 2) {
        const lim = Math.min(v.length, 24);
        for (let j = 0; j < lim; j++) {
          if (list.length >= MAX) return;
          const x = v[j];
          const xt = typeof x;
          if (xt === "number" || xt === "boolean" || xt === "string") {
            push(path + "[" + j + "]", x);
          }
        }
      }
    }
  };

  // RPG Maker
  try {
    if (typeof $gameVariables !== "undefined" && $gameVariables && $gameVariables._data) {
      engine = "rpgmaker";
      const names = (typeof $dataSystem !== "undefined" && $dataSystem && $dataSystem.variables) || [];
      const data = $gameVariables._data || [];
      for (let i = 1; i < data.length && list.length < MAX && i < 5000; i++) {
        const v = data[i];
        if (v === undefined || v === null || v === "") continue;
        const label = names[i] ? String(names[i]) : "";
        push(label ? "var[" + i + "] " + label : "var[" + i + "]", v);
      }
      try {
        if ($gameParty && typeof $gameParty.gold === "function") push("party.gold", $gameParty.gold());
      } catch (e) {}
      try {
        if ($gameParty && $gameParty._actors) {
          $gameParty._actors.forEach((id, idx) => {
            if (list.length >= MAX) return;
            const a = $gameActors && $gameActors.actor ? $gameActors.actor(id) : null;
            if (!a) return;
            push("actor[" + idx + "].hp", a.hp);
            push("actor[" + idx + "].mp", a.mp);
            push("actor[" + idx + "].level", a.level);
          });
        }
      } catch (e) {}
      try {
        if ($gameSwitches && $gameSwitches._data) {
          const sn = (typeof $dataSystem !== "undefined" && $dataSystem && $dataSystem.switches) || [];
          for (let i = 1; i < $gameSwitches._data.length && list.length < MAX && i < 2000; i++) {
            if (!$gameSwitches._data[i]) continue;
            const label = sn[i] ? String(sn[i]) : "";
            push(label ? "switch[" + i + "] " + label : "switch[" + i + "]", true);
          }
        }
      } catch (e) {}
      return { engine, list: list.slice(0, MAX) };
    }
  } catch (e) {}

  // Twine / SugarCube
  try {
    const State = window.State || (typeof SugarCube !== "undefined" && SugarCube.State);
    if (State && State.variables && typeof State.variables === "object") {
      engine = "twine";
      walk(State.variables, "State.variables", 0);
      return { engine, list: list.slice(0, MAX) };
    }
  } catch (e) {}

  // Generic: только примитивы с window, без returnByValue огромных объектов
  engine = "generic";
  try {
    const keys = Object.getOwnPropertyNames(window);
    const lim = Math.min(keys.length, 220);
    for (let i = 0; i < lim && list.length < MAX; i++) {
      const key = keys[i];
      if (skipRoot.has(key) || skipName(key)) continue;
      let v;
      try {
        v = window[key];
      } catch (e) {
        continue;
      }
      const t = typeof v;
      if (t === "number" || t === "boolean" || t === "string") {
        push("window." + key, v);
      } else if (v && t === "object" && !Array.isArray(v)) {
        walk(v, "window." + key, 1);
      }
    }
  } catch (e) {}

  try {
    if (window.localStorage) {
      const n = Math.min(localStorage.length, 60);
      for (let i = 0; i < n && list.length < MAX; i++) {
        const k = localStorage.key(i);
        if (!k) continue;
        let raw;
        try {
          raw = localStorage.getItem(k);
        } catch (e) {
          continue;
        }
        if (raw == null || raw.length > 1200) continue;
        if (/^-?\d+(\.\d+)?$/.test(raw)) push("localStorage." + k, Number(raw));
        else if (raw === "true" || raw === "false") push("localStorage." + k, raw === "true");
        else if (raw.length < STR_MAX) push("localStorage." + k, raw);
        else {
          try {
            const j = JSON.parse(raw);
            if (j && typeof j === "object" && !Array.isArray(j)) walk(j, "localStorage." + k, 0);
          } catch (e) {}
        }
      }
    }
  } catch (e) {}

  return { engine, list: list.slice(0, MAX) };
})()
