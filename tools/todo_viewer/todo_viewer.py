"""HEIFUNG://CITY: the plan by round, and the todo list.

A small local web page with two views:
  /       the rounds: which parts each one has, and how far each part is. It reads
          rounds.json, which the coordinator keeps up to date, and asks git every
          minute what the branch of each part has done last.
  /items  every open item of todo.md ("- [ ]"), sorted into priority buckets
          (Now / Next / Soon / Later / Not now), with a note per item.
Neither rounds.json nor todo.md is ever written here: Harvey's moves, priorities and
notes live in todo_priority.json, which the coordinator reads when planning a round.

Run:  python tools/todo_viewer/todo_viewer.py      (or todo_viewer.bat)
Then: http://127.0.0.1:4830, and from the other devices of the same Tailscale network
      http://<this computer's name there>:4830. It answers nobody else.
Stdlib only.
"""
import hashlib
import json
import os
import re
import subprocess
import sys
import threading
import time
import webbrowser
from datetime import datetime
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
TODO = os.path.join(REPO, "todo.md")
ROUNDS = os.path.join(REPO, "rounds.json")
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


def load_plan():
    with open(ROUNDS, encoding="utf-8") as f:
        return json.load(f)


def todo_file():
    """The newest todo.md: the plan names the checkout that new entries go into first."""
    try:
        newer = os.path.join(REPO, load_plan().get("todo") or "")
    except (OSError, ValueError):
        newer = ""
    return newer if newer and os.path.isfile(newer) else TODO


# What each part's branch has done last: branch -> [{"at": ISO time, "what": text}].
PROGRESS, READ_AT = {}, 0.0


def tidy(subject):
    """A commit's subject without the lane's own marks."""
    s = re.sub(r"\s*\[r\d+-[a-z0-9]+\]\s*", " ", subject)
    return re.sub(r"^\s*(r\d+-[a-z]+\s+)?WIP\s*\d*\s*[:.]?\s*", "", s).strip()


QUIET = subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0
# The names this page is asked for by; anything else is another page's doing.
HOMES = {f"127.0.0.1:{PORT}", f"localhost:{PORT}"}


def tailscale():
    """(address, names) of this computer in its Tailscale network, or None."""
    for tool in ("tailscale", r"C:\Program Files\Tailscale\tailscale.exe"):
        try:
            r = subprocess.run([tool, "status", "--json", "--peers=false"], capture_output=True, creationflags=QUIET, timeout=20)
            me = json.loads(r.stdout.decode("utf-8", "replace"))["Self"]
            at = next(a for a in me["TailscaleIPs"] if "." in a)
            full = me.get("DNSName", "").rstrip(".").lower()
            return at, {at, full, full.split(".")[0], me.get("HostName", "").lower()} - {""}
        except (OSError, ValueError, KeyError, StopIteration, TypeError, subprocess.TimeoutExpired):
            continue
    return None


def open_to_tailscale():
    """Listen on this computer's Tailscale address too, as soon as it has one."""
    while True:
        found = tailscale()
        if found:
            at, names = found
            try:
                srv = ThreadingHTTPServer((at, PORT), Handler)
            except OSError:
                srv = None
            if srv:
                HOMES.update(f"{n}:{PORT}" for n in names)
                print(f"and on Tailscale: http://{min(names, key=len)}:{PORT}", flush=True)
                srv.serve_forever()
        time.sleep(60)


def watch_git():
    global READ_AT
    while True:
        try:
            branches = [p["branch"] for r in load_plan()["rounds"] for p in r["parts"] if p.get("branch")]
        except (OSError, ValueError, KeyError):
            branches = []
        for b in branches:
            r = subprocess.run(["git", "-C", REPO, "log", "-5", "--no-merges", "--format=%cI%x09%s", b, "--"],
                               capture_output=True, creationflags=QUIET)
            if r.returncode == 0:
                lines = [l.split("\t", 1) for l in r.stdout.decode("utf-8", "replace").splitlines() if "\t" in l]
                PROGRESS[b] = [{"at": at, "what": tidy(what)} for at, what in lines]
            else:
                PROGRESS.pop(b, None)
        READ_AT = time.time()
        time.sleep(60)


def parse_todo():
    with open(todo_file(), encoding="utf-8") as f:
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
    data.setdefault("parts", {})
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

    def ours(self):
        """Only this page itself may ask: no other web page open in the browser."""
        origin = self.headers.get("Origin", "")
        return self.headers.get("Host", "").lower() in HOMES and (not origin or origin.split("//")[-1].lower() in HOMES)

    def do_GET(self):
        if not self.ours():
            return self.send(403, "not from here", "text/plain")
        page = {"/": "index.html", "/index.html": "index.html", "/items": "items.html"}.get(self.path)
        if page:
            with open(os.path.join(HERE, page), encoding="utf-8") as f:
                return self.send(200, f.read(), "text/html; charset=utf-8")
        if self.path == "/api/plan":
            try:
                plan = load_plan()
            except (OSError, ValueError) as e:
                return self.send(500, f"rounds.json can't be read: {e}", "text/plain; charset=utf-8")
            with LOCK:
                plan["choices"] = load_prio()["parts"]
            plan["progress"] = dict(PROGRESS)
            plan["read"] = datetime.fromtimestamp(READ_AT).astimezone().isoformat() if READ_AT else ""
            return self.send(200, json.dumps(plan, ensure_ascii=False), "application/json")
        if self.path == "/api/items":
            with LOCK:
                items = parse_todo()
                prio = load_prio()
            keys = {it["key"] for it in items}
            gone = [dict(key=k, **v) for k, v in prio["items"].items()
                    if k not in keys and v.get("bucket") in ("now", "next", "soon")]
            out = {"items": items, "prio": prio["items"], "gone": gone,
                   "updated": prio.get("updated", ""), "todo": todo_file()}
            return self.send(200, json.dumps(out, ensure_ascii=False), "application/json")
        self.send(404, "not found", "text/plain")

    def do_POST(self):
        if not self.ours():
            return self.send(403, "not from here", "text/plain")
        if self.path not in ("/api/set", "/api/part"):
            return self.send(404, "not found", "text/plain")
        n = int(self.headers.get("Content-Length", "0") or 0)
        try:
            req = json.loads(self.rfile.read(n).decode("utf-8"))
        except ValueError:
            return self.send(400, "bad json", "text/plain")
        if self.path == "/api/part":
            with LOCK:
                data = load_prio()
                e = data["parts"].setdefault(str(req.get("id", ""))[:40], {})
                for k, most in (("round", 20), ("note", 2000)):
                    if k in req:
                        e[k] = str(req[k])[:most].strip()
                        if not e[k]:
                            e.pop(k)
                data["parts"] = {k: v for k, v in data["parts"].items() if k and v}
                save_prio(data)
                return self.send(200, json.dumps(data["parts"], ensure_ascii=False), "application/json")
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
            ctypes.windll.kernel32.SetConsoleTitleW(f"HEIFUNG plan :{PORT}")
        except Exception:
            pass
    srv = ThreadingHTTPServer(("127.0.0.1", PORT), Handler)
    threading.Thread(target=watch_git, daemon=True).start()
    threading.Thread(target=open_to_tailscale, daemon=True).start()
    url = f"http://127.0.0.1:{PORT}"
    print(f"HEIFUNG plan and todo list on {url}  (reads {ROUNDS} and {todo_file()}, writes {PRIO}); Ctrl+C to stop")
    if "--no-browser" not in sys.argv:
        webbrowser.open(url)
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
