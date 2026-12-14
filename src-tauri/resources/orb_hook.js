/* YOFU Orb Hook — NW.js / RPG Maker → HTTP 127.0.0.1:19222 */
(function () {
  try {
    if (typeof global !== "undefined" && global.__yofu_orb_hook__) return;
    if (typeof window !== "undefined" && window.__yofu_orb_hook__) return;
  } catch (e) {}

  var HOST = "127.0.0.1";
  var PORT = 19222;
  var MAX = 1000;
  var STR_MAX = 200;
  var MAX_DEPTH = 4;

  var skipRoot = {
    window: 1, self: 1, top: 1, parent: 1, frames: 1, globalThis: 1, document: 1,
    location: 1, navigator: 1, chrome: 1, nw: 1, require: 1, module: 1, exports: 1,
    performance: 1, crypto: 1, indexedDB: 1, localStorage: 1, sessionStorage: 1,
    webkitStorageInfo: 1, CSS: 1, HTMLElement: 1, Node: 1, Event: 1, Promise: 1,
    JSON: 1, Math: 1, Intl: 1, console: 1, alert: 1, confirm: 1, prompt: 1,
    setTimeout: 1, setInterval: 1, clearTimeout: 1, clearInterval: 1, fetch: 1,
    XMLHttpRequest: 1, WebSocket: 1, Worker: 1, SharedWorker: 1, Atomics: 1,
    SharedArrayBuffer: 1, Array: 1, Object: 1, Function: 1, String: 1, Number: 1,
    Boolean: 1, Symbol: 1, Map: 1, Set: 1, WeakMap: 1, WeakSet: 1, Proxy: 1,
    Reflect: 1, Error: 1, EvalError: 1, TypeError: 1, RegExp: 1, Date: 1,
    ArrayBuffer: 1, DataView: 1, Uint8Array: 1, Int32Array: 1, Float64Array: 1,
    Buffer: 1, process: 1, GLOBAL: 1, root: 1, constructor: 1, prototype: 1,
    __proto__: 1, __yofu_orb_hook__: 1, $dataActors: 1, $dataClasses: 1,
    $dataSkills: 1, $dataItems: 1, $dataWeapons: 1, $dataArmors: 1, $dataEnemies: 1,
    $dataTroops: 1, $dataStates: 1, $dataAnimations: 1, $dataTilesets: 1,
    $dataCommonEvents: 1, $dataSystem: 1, $dataMapInfos: 1, $dataMap: 1
  };

  function skipName(k) {
    if (!k || typeof k !== "string") return true;
    if (k.startsWith("webkit") || k.startsWith("on") || k.startsWith("__")) return true;
    return false;
  }

  function pushPrim(list, path, value) {
    if (list.length >= MAX) return false;
    var t = typeof value;
    if (t === "number") {
      if (!isFinite(value)) return true;
      list.push({ path: path, type: "number", value: value });
      return true;
    }
    if (t === "boolean") {
      list.push({ path: path, type: "boolean", value: value });
      return true;
    }
    if (t === "string") {
      if (value.length > STR_MAX) return true;
      list.push({ path: path, type: "string", value: value });
      return true;
    }
    return true;
  }

  function walk(obj, prefix, depth, list, seen) {
    if (list.length >= MAX || !obj || depth > MAX_DEPTH) return;
    if (typeof obj !== "object") return;
    try {
      if (seen) {
        if (seen.has(obj)) return;
        seen.add(obj);
      }
    } catch (e) {
      return;
    }

    var keys;
    try {
      keys = Object.keys(obj);
    } catch (e) {
      return;
    }

    var lim = Math.min(keys.length, depth === 0 ? 200 : 48);
    for (var i = 0; i < lim; i++) {
      if (list.length >= MAX) return;
      var k = keys[i];
      if (skipName(k)) continue;
      var v;
      try {
        v = obj[k];
      } catch (e) {
        continue;
      }
      var path = prefix ? prefix + "." + k : k;
      var vt = typeof v;
      if (vt === "number" || vt === "boolean" || vt === "string") {
        pushPrim(list, path, v);
      } else if (v && vt === "object" && !Array.isArray(v) && depth < MAX_DEPTH) {
        walk(v, path, depth + 1, list, seen);
      } else if (Array.isArray(v) && v.length && depth < MAX_DEPTH) {
        var alim = Math.min(v.length, 32);
        for (var j = 0; j < alim; j++) {
          if (list.length >= MAX) return;
          var x = v[j];
          var xt = typeof x;
          if (xt === "number" || xt === "boolean" || xt === "string") {
            pushPrim(list, path + "[" + j + "]", x);
          } else if (x && xt === "object" && !Array.isArray(x)) {
            walk(x, path + "[" + j + "]", depth + 1, list, seen);
          }
        }
      }
    }
  }

  function collectRpgMaker(list) {
    try {
      if (typeof $gameParty === "undefined" || !$gameParty) return false;
      if (typeof $gameVariables === "undefined" || !$gameVariables) return false;

      try {
        if (typeof $gameParty._gold === "number") {
          pushPrim(list, "$gameParty._gold", $gameParty._gold);
        } else if (typeof $gameParty.gold === "function") {
          pushPrim(list, "$gameParty._gold", $gameParty.gold());
        }
      } catch (e) {}

      try {
        var data = $gameVariables._data || [];
        var names = (typeof $dataSystem !== "undefined" && $dataSystem && $dataSystem.variables) || [];
        for (var i = 1; i < data.length && list.length < MAX && i < 5000; i++) {
          var v = data[i];
          if (v === undefined || v === null || v === "") continue;
          var label = names[i] ? String(names[i]) : "";
          var path = "$gameVariables._data[" + i + "]";
          if (label) path += " /* " + label.slice(0, 40) + " */";
          pushPrim(list, "$gameVariables._data[" + i + "]", v);
        }
      } catch (e) {}

      try {
        if ($gameSwitches && $gameSwitches._data) {
          for (var i = 1; i < $gameSwitches._data.length && list.length < MAX && i < 2000; i++) {
            var sw = $gameSwitches._data[i];
            if (sw === undefined || sw === null || sw === false) continue;
            pushPrim(list, "$gameSwitches._data[" + i + "]", !!sw);
          }
        }
      } catch (e) {}

      try {
        if ($gameActors && $gameActors._data) {
          for (var i = 1; i < $gameActors._data.length && list.length < MAX; i++) {
            var a = $gameActors._data[i];
            if (!a) continue;
            var base = "$gameActors._data[" + i + "]";
            if (typeof a._hp === "number") pushPrim(list, base + "._hp", a._hp);
            if (typeof a._mp === "number") pushPrim(list, base + "._mp", a._mp);
            if (typeof a._level === "number") pushPrim(list, base + "._level", a._level);
            if (typeof a._exp === "number") pushPrim(list, base + "._exp", a._exp);
            if (typeof a._name === "string") pushPrim(list, base + "._name", a._name);
            if (a._paramPlus && Array.isArray(a._paramPlus)) {
              for (var p = 0; p < a._paramPlus.length && p < 8; p++) {
                if (typeof a._paramPlus[p] === "number") {
                  pushPrim(list, base + "._paramPlus[" + p + "]", a._paramPlus[p]);
                }
              }
            }
          }
        }
      } catch (e) {}

      return list.length > 0;
    } catch (e) {
      return false;
    }
  }

  function collectTwine(list, seen) {
    try {
      var State = window.State || (typeof SugarCube !== "undefined" && SugarCube.State);
      if (State && State.variables && typeof State.variables === "object") {
        walk(State.variables, "State.variables", 0, list, seen);
        return list.length > 0;
      }
    } catch (e) {}
    return false;
  }

  function collectGeneric(list, seen) {
    try {
      var keys = Object.getOwnPropertyNames(window);
      var lim = Math.min(keys.length, 260);
      for (var i = 0; i < lim && list.length < MAX; i++) {
        var key = keys[i];
        if (skipRoot[key] || skipName(key)) continue;
        if (key.charAt(0) === "$" && key.indexOf("$game") === 0) continue;
        var v;
        try {
          v = window[key];
        } catch (e) {
          continue;
        }
        var t = typeof v;
        if (t === "number" || t === "boolean" || t === "string") {
          pushPrim(list, key, v);
        } else if (v && t === "object" && !Array.isArray(v)) {
          walk(v, key, 1, list, seen);
        } else if (Array.isArray(v) && v.length) {
          var alim = Math.min(v.length, 32);
          for (var j = 0; j < alim && list.length < MAX; j++) {
            var x = v[j];
            var xt = typeof x;
            if (xt === "number" || xt === "boolean" || xt === "string") {
              pushPrim(list, key + "[" + j + "]", x);
            }
          }
        }
      }
    } catch (e) {}

    try {
      if (window.localStorage) {
        var n = Math.min(localStorage.length, 80);
        for (var i = 0; i < n && list.length < MAX; i++) {
          var k = localStorage.key(i);
          if (!k) continue;
          var raw;
          try {
            raw = localStorage.getItem(k);
          } catch (e) {
            continue;
          }
          if (raw == null) continue;
          var path = "localStorage." + k;
          if (/^-?\d+(\.\d+)?([eE][+-]?\d+)?$/.test(raw)) {
            pushPrim(list, path, Number(raw));
          } else if (raw === "true" || raw === "false") {
            pushPrim(list, path, raw === "true");
          } else if (raw.length <= STR_MAX) {
            pushPrim(list, path, raw);
          } else if (raw.length <= 4000) {
            try {
              var j = JSON.parse(raw);
              if (j && typeof j === "object") walk(j, path, 0, list, seen);
            } catch (e) {}
          }
        }
      }
    } catch (e) {}
  }

  function collectVars() {
    var list = [];
    var seen = typeof WeakSet !== "undefined" ? new WeakSet() : null;
    if (!collectRpgMaker(list)) {
      if (!collectTwine(list, seen)) {
        collectGeneric(list, seen);
      }
    } else {
      collectTwine(list, seen);
      if (list.length < MAX) collectGeneric(list, seen);
    }
    return list.slice(0, MAX);
  }

  function parsePath(path) {
    var clean = String(path || "").replace(/\s*\/\*.*?\*\/\s*/g, "");
    var parts = [];
    var re = /([^[.\]]+)|\[(\d+)\]/g;
    var m;
    while ((m = re.exec(clean))) {
      if (m[1] != null) parts.push({ kind: "key", key: m[1] });
      else parts.push({ kind: "index", index: parseInt(m[2], 10) });
    }
    return parts;
  }

  function coerceValue(newVal, oldVal) {
    var ot = typeof oldVal;
    if (ot === "number") {
      var n = typeof newVal === "number" ? newVal : Number(newVal);
      return isFinite(n) ? n : oldVal;
    }
    if (ot === "boolean") {
      if (typeof newVal === "boolean") return newVal;
      if (newVal === "true" || newVal === 1 || newVal === "1") return true;
      if (newVal === "false" || newVal === 0 || newVal === "0") return false;
      return !!newVal;
    }
    if (ot === "string") return String(newVal);
    if (oldVal === undefined || oldVal === null) {
      if (typeof newVal === "number" || typeof newVal === "boolean") return newVal;
      if (typeof newVal === "string" && /^-?\d+(\.\d+)?$/.test(newVal)) return Number(newVal);
      return newVal;
    }
    return newVal;
  }

  function setByPath(path, value) {
    var p = String(path || "");
    if (!p) throw new Error("empty path");

    // RPG Maker gold helpers
    if (p === "$gameParty._gold" || p === "party.gold") {
      var n = coerceValue(value, 0);
      if (typeof $gameParty !== "undefined" && $gameParty) {
        if (typeof $gameParty._gold === "number") $gameParty._gold = n;
        else if (typeof $gameParty.gainGold === "function" && typeof $gameParty.gold === "function") {
          $gameParty.gainGold(n - $gameParty.gold());
        } else {
          $gameParty._gold = n;
        }
        return { path: p, type: "number", value: n };
      }
    }

    if (p.indexOf("localStorage.") === 0) {
      var rest = p.slice("localStorage.".length);
      var dot = rest.indexOf(".");
      var bracket = rest.indexOf("[");
      if (dot < 0 && bracket < 0) {
        var cur = localStorage.getItem(rest);
        if (cur == null) throw new Error("missing localStorage key");
        var next;
        if (/^-?\d+(\.\d+)?([eE][+-]?\d+)?$/.test(cur)) next = String(coerceValue(value, Number(cur)));
        else if (cur === "true" || cur === "false") next = String(coerceValue(value, cur === "true"));
        else next = String(value);
        localStorage.setItem(rest, next);
        return { path: p, type: typeof value, value: value };
      }
      var lsKey = rest;
      var sub = "";
      if (bracket >= 0 && (dot < 0 || bracket < dot)) {
        lsKey = rest.slice(0, bracket);
        sub = rest.slice(bracket);
      } else if (dot >= 0) {
        lsKey = rest.slice(0, dot);
        sub = rest.slice(dot + 1);
      }
      var raw = localStorage.getItem(lsKey);
      if (raw == null) throw new Error("missing localStorage key");
      var root = JSON.parse(raw);
      var parts = parsePath(sub);
      var obj = root;
      for (var i = 0; i < parts.length - 1; i++) {
        var part = parts[i];
        obj = part.kind === "index" ? obj[part.index] : obj[part.key];
        if (obj == null) throw new Error("path not found");
      }
      var last = parts[parts.length - 1];
      var oldV = last.kind === "index" ? obj[last.index] : obj[last.key];
      var coerced = coerceValue(value, oldV);
      if (last.kind === "index") obj[last.index] = coerced;
      else obj[last.key] = coerced;
      localStorage.setItem(lsKey, JSON.stringify(root));
      return { path: p, type: typeof coerced, value: coerced };
    }

    var parts = parsePath(p);
    if (!parts.length) throw new Error("bad path");
    var obj = window;
    for (var i = 0; i < parts.length - 1; i++) {
      var part = parts[i];
      obj = part.kind === "index" ? obj[part.index] : obj[part.key];
      if (obj == null) throw new Error("path not found");
    }
    var last = parts[parts.length - 1];
    var oldV = last.kind === "index" ? obj[last.index] : obj[last.key];
    var coerced = coerceValue(value, oldV);
    if (last.kind === "index") obj[last.index] = coerced;
    else obj[last.key] = coerced;

    // keep RPG Maker derived caches roughly in sync
    try {
      if (p.indexOf("$gameVariables._data[") === 0 && typeof $gameVariables !== "undefined" && $gameVariables) {
        if (typeof $gameVariables.onChange === "function") $gameVariables.onChange();
      }
      if (p.indexOf("$gameSwitches._data[") === 0 && typeof $gameSwitches !== "undefined" && $gameSwitches) {
        if (typeof $gameSwitches.onChange === "function") $gameSwitches.onChange();
      }
    } catch (e) {}

    return { path: p, type: typeof coerced, value: coerced };
  }

  function readBody(req, cb) {
    var chunks = [];
    req.on("data", function (c) { chunks.push(c); });
    req.on("end", function () {
      try {
        var raw = Buffer.concat(chunks).toString("utf8");
        cb(null, raw ? JSON.parse(raw) : {});
      } catch (e) {
        cb(e);
      }
    });
    req.on("error", cb);
  }

  function sendJson(res, code, body) {
    var data = JSON.stringify(body);
    res.writeHead(code, {
      "Content-Type": "application/json; charset=utf-8",
      "Content-Length": Buffer.byteLength(data),
      "Access-Control-Allow-Origin": "*",
      "Access-Control-Allow-Methods": "GET,POST,OPTIONS",
      "Access-Control-Allow-Headers": "Content-Type"
    });
    res.end(data);
  }

  var http;
  try {
    http = require("http");
  } catch (e) {
    return;
  }

  var server;
  try {
    server = http.createServer(function (req, res) {
      if (req.method === "OPTIONS") {
        res.writeHead(204, {
          "Access-Control-Allow-Origin": "*",
          "Access-Control-Allow-Methods": "GET,POST,OPTIONS",
          "Access-Control-Allow-Headers": "Content-Type"
        });
        res.end();
        return;
      }

      var url = req.url || "/";
      var q = url.indexOf("?");
      if (q >= 0) url = url.slice(0, q);

      if (req.method === "GET" && url === "/vars") {
        try {
          sendJson(res, 200, collectVars());
        } catch (e) {
          sendJson(res, 500, { ok: false, error: String(e && e.message || e) });
        }
        return;
      }

      if (req.method === "POST" && url === "/set") {
        readBody(req, function (err, body) {
          if (err) {
            sendJson(res, 400, { ok: false, error: "bad json" });
            return;
          }
          try {
            var out = setByPath(body && body.path, body && body.value);
            sendJson(res, 200, { ok: true, path: out.path, type: out.type, value: out.value });
          } catch (e) {
            sendJson(res, 400, { ok: false, error: String(e && e.message || e) });
          }
        });
        return;
      }

      if (req.method === "GET" && url === "/ping") {
        sendJson(res, 200, { ok: true, ver: 1, port: PORT });
        return;
      }

      sendJson(res, 404, { ok: false, error: "not found" });
    });
  } catch (e) {
    return;
  }

  server.on("error", function () {});

  try {
    server.listen(PORT, HOST, function () {
      try {
        if (typeof global !== "undefined") global.__yofu_orb_hook__ = true;
        if (typeof window !== "undefined") window.__yofu_orb_hook__ = true;
      } catch (e) {}
    });
  } catch (e) {}
})();
