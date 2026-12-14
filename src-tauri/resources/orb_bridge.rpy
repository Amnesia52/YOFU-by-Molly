# YOFU Orb Bridge — локальный TCP к renpy.store (только 127.0.0.1)
# Перезапустите игру после установки, либо Shift+R в developer mode.

init 999 python:
    import json
    import socket
    import threading
    import traceback

    _ORB_HOST = "127.0.0.1"
    _ORB_PORT = 27391

    def _orb_serialize(v):
        if v is None or isinstance(v, bool):
            return v
        if isinstance(v, (int, float)):
            return v
        if isinstance(v, str):
            return v
        try:
            # Ren'Py / py2 unicode
            if isinstance(v, unicode):  # type: ignore[name-defined]
                return unicode(v)  # type: ignore[name-defined]
        except NameError:
            pass
        return None

    def _orb_list_vars():
        out = {}
        store = renpy.store
        names = []
        try:
            names = dir(store)
        except Exception:
            return out
        for name in names:
            if not name or name.startswith("_"):
                continue
            if name in ("renpy", "config", "store", "persistent", "ui", "im", "anim"):
                continue
            try:
                v = getattr(store, name)
            except Exception:
                continue
            if callable(v):
                continue
            try:
                if isinstance(v, type):
                    continue
            except Exception:
                pass
            sv = _orb_serialize(v)
            if sv is None and v is not None:
                continue
            out[name] = sv
        return out

    def _orb_handle(line):
        try:
            req = json.loads(line)
        except Exception:
            return {"ok": False, "error": "bad json"}
        cmd = req.get("cmd")
        if cmd == "ping":
            return {"ok": True, "ver": 1, "engine": "renpy", "port": _ORB_PORT}
        if cmd == "list":
            return {"ok": True, "vars": _orb_list_vars()}
        if cmd == "get":
            name = str(req.get("name", ""))
            try:
                v = getattr(renpy.store, name)
                sv = _orb_serialize(v)
                if sv is None and v is not None:
                    return {"ok": False, "error": "unsupported type"}
                return {"ok": True, "name": name, "value": sv}
            except Exception as e:
                return {"ok": False, "error": str(e)}
        if cmd == "set":
            name = str(req.get("name", ""))
            if (not name) or name.startswith("_"):
                return {"ok": False, "error": "forbidden"}
            value = req.get("value")
            try:
                setattr(renpy.store, name, value)
                return {"ok": True, "name": name, "value": value}
            except Exception as e:
                return {"ok": False, "error": str(e)}
        return {"ok": False, "error": "unknown cmd"}

    def _orb_client(conn):
        try:
            buf = b""
            while True:
                chunk = conn.recv(8192)
                if not chunk:
                    break
                buf += chunk
                while b"\n" in buf:
                    line, buf = buf.split(b"\n", 1)
                    try:
                        text = line.decode("utf-8", "replace").strip()
                    except Exception:
                        continue
                    if not text:
                        continue
                    resp = _orb_handle(text)
                    try:
                        payload = (json.dumps(resp, ensure_ascii=False) + "\n").encode("utf-8")
                        conn.sendall(payload)
                    except Exception:
                        return
        except Exception:
            pass
        finally:
            try:
                conn.close()
            except Exception:
                pass

    def _orb_server():
        try:
            srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
            srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            srv.bind((_ORB_HOST, _ORB_PORT))
            srv.listen(8)
            while True:
                conn, _addr = srv.accept()
                th = threading.Thread(target=_orb_client, args=(conn,))
                th.daemon = True
                th.start()
        except Exception:
            traceback.print_exc()

    def _orb_boot():
        th = threading.Thread(target=_orb_server)
        th.daemon = True
        th.start()

    _orb_boot()
