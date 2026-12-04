#!/usr/bin/env python3
"""Move finished items out of todo.md into the archive (docs/todo_done/).

Usage, from the repo root:

    python tools/todo_split.py               # move the finished items, append them to the archive
    python tools/todo_split.py --dry-run     # print what would move, write nothing

An item is a line at column 0 that starts with a checkbox ("- [x] ...", "[x] - ...",
"1. [x] ...") plus every indented line under it (sub-items, "-> DONE" lines).
It moves only when it is finished all through:
- its own box is checked ("[x]", "[X]", "[x ]"; "[~]", "[ ]" and "[->]" stay), and
- no line of it has an open box ("[ ]", "[~]") or an open marker ("Left", "LEFT", "Not done",
  "still open", "PARTLY", "PART DONE", "follow-up") that a later "-> DONE"/"-> FIXED" on the
  same line does not close.
Everything else stays as it is, word for word: open items, half-done items with their open
part and Harvey's words, notes, headings, the "Agents running" list. Items within a few lines
of the "## Follow-ups noted" heading stay too (the lanes running append there; untouched
lines there keep their merges clean).

Each moved item goes to docs/todo_done/todo_done_<date>.md under the heading it sat under
(appended when the file exists). The older archive is docs/archive/todo_done_2026-11-21.md.
Before writing, the script checks that every line of the old todo.md is in the new todo.md or
the archive, and stops without writing if one is not.
"""
import argparse
import datetime
import re
import sys
from pathlib import Path

TODO = Path("todo.md")
ARCHIVE_DIR = Path("docs/todo_done")
APPEND_HEADING = "## Follow-ups noted in agent reports"
APPEND_GUARD = 5  # items ending this close above APPEND_HEADING stay

ITEM = re.compile(r"^(?:[-*] |\d+\. )?\[(x|X|x |~|→| )\](?:\s|$)|^\[(x|X)\] -")
OPEN_BOX = re.compile(r"\[ \]|\[~\]")
MARKER = re.compile(r"\bLeft\b(?! (?:turn|lane|arrow|arm|side|half|of|to|at|hand|from the right))|\bLEFT\b|"
                    r"\b[Nn]ot done\b|\bstill open\b|\bPARTLY\b|\bPART DONE\b|\bfollow-up\b")
RESOLVED = re.compile(r"→\s*(?:DONE|FIXED)|\bDONE \[", re.I)


def open_marker(line):
    hits = list(MARKER.finditer(line))
    return bool(hits) and not RESOLVED.search(line[hits[-1].end():])


def items(lines):
    """-> [(start, end, heading index)] of the items at column 0 (end exclusive)."""
    out, heading, i = [], None, 0
    while i < len(lines):
        line = lines[i]
        if line.startswith("#"):
            heading = i
            i += 1
            continue
        if ITEM.match(line):
            j = i + 1
            while j < len(lines) and lines[j].strip() and lines[j][0] in " \t":
                j += 1
            out.append((i, j, heading))
            i = j
            continue
        i += 1
    return out


def finished(block):
    m = ITEM.match(block[0])
    box = (m.group(1) or m.group(2) or "").strip()
    if box not in ("x", "X"):
        return False
    return not any(OPEN_BOX.search(l) or open_marker(l) for l in block)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    text = TODO.read_bytes().decode("utf-8")
    nl = "\r\n" if "\r\n" in text else "\n"
    lines = text.split(nl)
    guard = next((k for k, l in enumerate(lines) if l.startswith(APPEND_HEADING)), len(lines))
    move = [(s, e, h) for s, e, h in items(lines) if finished(lines[s:e]) and not (guard - APPEND_GUARD <= e <= guard)]
    gone = set()
    for s, e, _ in move:
        gone.update(range(s, e))
    kept = []
    for k, l in enumerate(lines):
        if k in gone:
            continue
        # One blank line where an item went from between two blanks.
        if not l.strip() and kept and not kept[-1].strip() and k + 1 < len(lines):
            continue
        kept.append(l)
    archived, last_head = [], object()
    for s, e, h in move:
        if h != last_head:
            archived += ["", lines[h] if h is not None else "## (top of todo.md)", ""]
            last_head = h
        archived += lines[s:e]
    have = set(kept) | set(archived)
    lost = [l for l in lines if l.strip() and l not in have]
    if lost:
        for l in lost[:20]:
            print("LOST:", l[:160])
        sys.exit("todo_split: lines would be lost; nothing written")
    n_lines = sum(e - s for s, e, _ in move)
    print(f"{len(move)} finished items ({n_lines} lines) move; todo.md {len(lines)} -> {len(kept)} lines")
    if args.dry_run:
        for s, _, _ in move:
            print("  ", lines[s][:120])
        return
    ARCHIVE_DIR.mkdir(parents=True, exist_ok=True)
    day = datetime.date.today().isoformat()
    arch = ARCHIVE_DIR / f"todo_done_{day}.md"
    head = [] if arch.exists() else [f"# Finished todo.md items, archived {day}", "",
                                     "Moved word for word by `tools/todo_split.py`, under the heading each sat under. "
                                     "History, not instructions."]
    with arch.open("a", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(head + archived) + "\n")
    TODO.write_bytes(nl.join(kept).encode("utf-8"))
    print(f"archive: {arch}")


if __name__ == "__main__":
    main()
