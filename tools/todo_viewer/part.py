"""Changes one part of a round in rounds.json, which the plan page shows.

  python tools/todo_viewer/part.py r47-people lit=1 busy=1 state="Being built."
  python tools/todo_viewer/part.py                 lists every part

lit: 0 not started, 1 being built, 2 built and tested, 3 repaired after its review, 4 joined with
its round, 5 in the game. busy=1: somebody works on it now (busy=0 takes that away again)."""
import datetime
import json
import sys
from pathlib import Path

FILE = Path(__file__).resolve().parents[2] / "rounds.json"


def main(args):
    plan = json.loads(FILE.read_text(encoding="utf-8"))
    parts = {p["id"]: p for r in plan["rounds"] for p in r["parts"]}
    if not args:
        for r in plan["rounds"]:
            print(r["name"])
            for p in r["parts"]:
                print(f"  {p['id']}: lit {p.get('lit', 0)}{', busy' if p.get('busy') else ''}. {p.get('state', '')}")
        return
    part = parts.get(args[0]) or sys.exit(f"no part {args[0]}: {', '.join(parts)}")
    for pair in args[1:]:
        key, _, value = pair.partition("=")
        if key == "lit":
            part[key] = int(value)
        elif key == "busy" and value in ("0", ""):
            part.pop(key, None)
        elif key == "busy":
            part[key] = True
        else:
            part[key] = value
    plan["updated"] = datetime.datetime.now().astimezone().isoformat(timespec="minutes")
    FILE.write_text(json.dumps(plan, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")


main(sys.argv[1:])
