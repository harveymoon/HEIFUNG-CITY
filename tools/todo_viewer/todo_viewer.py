"""HEIFUNG://CITY todo viewer.

A small local web page over todo.md: every open item ("- [ ]"), sorted into
priority buckets that Harvey sets (Now / Next / Soon / Later / Not now), with
his own note per item. todo.md itself is never written; the priorities live in
todo_priority.json next to it, which the coordinator reads when planning a round.

Run:  python tools/todo_viewer/todo_viewer.py      (or todo_viewer.bat)
Then: http://127.0.0.1:4830
Stdlib only.
"""
import hashlib
import json
import os
import re
import sys
import threading
import webbrowser
from datetime import datetime
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
TODO = os.path.join(REPO, "todo.md")
PRIO = os.path.join(REPO, "todo_priority.json")
PORT = int(os.environ.get("TODO_VIEWER_PORT", "4830"))
BUCKETS = ["running", "now", "next", "soon", "later", "skip"]
LOCK = threading.Lock()

ITEM_RE = re.compile(r"^(\s*)- \[( |x|X)\]\s?(.*)$")


def item_key(text):
    """Stable id: the start of the item's text (agents append to the end)."""
    norm = re.sub(r"\s+", " ", text).strip().lower()[:100]
    return hashlib.sha1(norm.encode("utf-8")).hexdigest()[:12]


def title_of(text):
    m = re.search(r"\*\*(.+?)\*\*", text[:400])
    if m:
        t = m.group(1)
    else:
        t = re.split(r"(?<=[.:;])\s", text, maxsplit=1)[0]
    t = re.sub(r"\s+", " ", t).strip()
    return t[:160] + ("…" if len(t) > 160 else "")


def parse_todo():
    with open(TODO, encoding="utf-8") as f:
        lines = f.read().splitlines()
    items, section, cur, parent = [], "", None, ""
    seen = {}

    def close():
        nonlocal cur
        if cur is not None:
            cur["text"] = "\n".join(cur["text"]).strip()
            if not cur["done"]:
                k = item_key(cur["text"])
                n = seen.get(k, 0)
                seen[k] = n + 1
                cur["key"] = k if n == 0 else f"{k}-{n}"
                cur["title"] = title_of(cur["text"])
                low = cur["text"].lower()
                cur["harvey"] = "harvey" in low[:300]
                cur["later"] = section.lower().startswith("later")
                items.append(cur)
        cur = None

    for i, line in enumerate(lines, 1):
        if line.startswith("#"):
            close()
            section = line.lstrip("#").strip()
            parent = ""
            continue
        m = ITEM_RE.match(line)
        if m:
            close()
            indent, mark, text = m.groups()
            cur = {"line": i, "section": section, "done": mark != " ",
                   "parent": parent if indent else "", "text": [text]}
            if not indent:
                parent = title_of(text)
            continue
        if cur is not None:
            if not line.strip():
                close()
            elif line.startswith((" ", "\t", ">")) or not line.startswith("- "):
                cur["text"].append(line.strip())
            else:
                close()
    close()
    return items


def load_prio():
    try:
        with open(PRIO, encoding="utf-8") as f:
            data = json.load(f)
    except (OSError, ValueError):
        data = {}
    data.setdefault("items", {})
    return data


def save_prio(data):
    data["updated"] = datetime.now().isoformat(timespec="seconds")
    tmp = PRIO + ".tmp"
    with open(tmp, "w", encoding="utf-8", newline="\n") as f:
        json.dump(data, f, indent=1, ensure_ascii=False, sort_keys=True)
        f.write("\n")
    os.replace(tmp, PRIO)


class Handler(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass

    def send(self, code, body, ctype):
        b = body.encode("utf-8") if isinstance(body, str) else body
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(b)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(b)

    def do_GET(self):
        if self.path in ("/", "/index.html"):
            with open(os.path.join(HERE, "index.html"), encoding="utf-8") as f:
                return self.send(200, f.read(), "text/html; charset=utf-8")
        if self.path == "/api/items":
            with LOCK:
                items = parse_todo()
                prio = load_prio()
            keys = {it["key"] for it in items}
            gone = [dict(key=k, **v) for k, v in prio["items"].items()
                    if k not in keys and v.get("bucket") in ("now", "next", "soon")]
            out = {"items": items, "prio": prio["items"], "gone": gone,
                   "updated": prio.get("updated", ""), "todo": TODO}
            return self.send(200, json.dumps(out, ensure_ascii=False), "application/json")
        self.send(404, "not found", "text/plain")

    def do_POST(self):
        if self.path != "/api/set":
            return self.send(404, "not found", "text/plain")
        n = int(self.headers.get("Content-Length", "0") or 0)
        try:
            req = json.loads(self.rfile.read(n).decode("utf-8"))
        except ValueError:
            return self.send(400, "bad json", "text/plain")
        with LOCK:
            data = load_prio()
            for ch in req.get("changes", []):
                k = str(ch.get("key", ""))[:40]
                if not k:
                    continue
                if ch.get("remove"):
                    data["items"].pop(k, None)
                    continue
                e = data["items"].setdefault(k, {})
                if "bucket" in ch:
                    b = ch["bucket"]
                    if b in BUCKETS:
                        e["bucket"] = b
                    else:
                        e.pop("bucket", None)
                if "rank" in ch:
                    e["rank"] = float(ch["rank"])
                if "note" in ch:
                    note = str(ch["note"])[:2000]
                    if note.strip():
                        e["note"] = note
                    else:
                        e.pop("note", None)
                if "title" in ch:
                    e["title"] = str(ch["title"])[:200]
                if not e.get("bucket") and not e.get("note"):
                    data["items"].pop(k, None)
            save_prio(data)
            out = {"ok": True, "updated": data["updated"]}
        self.send(200, json.dumps(out), "application/json")


def main():
    if os.name == "nt":
        try:
            import ctypes
            ctypes.windll.kernel32.SetConsoleTitleW(f"HEIFUNG todo viewer :{PORT}")
        except Exception:
            pass
    srv = ThreadingHTTPServer(("127.0.0.1", PORT), Handler)
    url = f"http://127.0.0.1:{PORT}"
    print(f"HEIFUNG todo viewer on {url}  (reads {TODO}, writes {PRIO}); Ctrl+C to stop")
    if "--no-browser" not in sys.argv:
        webbrowser.open(url)
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
