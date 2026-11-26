"""[r18-motion] Draw how bikes move through a spot, from `motion_probe`'s JSON.

    python tools/motion/draw_motion.py motion.json out.png [--title "..."] [--zoom 20]

One image, two panels:
- left, the spot from above: streets (grey, the darker the higher), crosswalks
  (white; yellow where signalled), each rider's drawn trace (a colour each,
  thin line through every rendered frame), its sim point each tick (dots),
  stops (red squares, bigger the longer), pop-in (green triangle) and pop-out
  (red X) inside the circle, jumps between frames (black lines), heading
  against motion where they differ by more than 25 degrees (blue arrow: where
  the figure faces; orange: where it actually moves), and riders drawn
  inside one another (magenta ring: one moving through one standing; purple
  ring: two standing on one spot).
- right, per tick: riders moving / standing / held behind a bike / at a stop,
  and the counts of each anomaly.

Prints a summary line (and writes it to out.txt) so runs can be compared.
"""
import json
import math
import sys
from collections import defaultdict

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.patches import Polygon, Circle

TICK_SECS = 4.0
MISMATCH_DEG = 25.0
MAX_RINGS = 400  # rings drawn at most of each kind (all are counted)
OVERLAP = 0.6  # metres between two riders' drawn points (a bike is ~0.6 m wide)


def angdiff(a, b):
    d = (a - b + math.pi) % (2 * math.pi) - math.pi
    return abs(d)


def main():
    args = sys.argv[1:]
    src, out = args[0], args[1]
    title = ""
    zoom = None
    if "--title" in args:
        title = args[args.index("--title") + 1]
    if "--zoom" in args:
        zoom = float(args[args.index("--zoom") + 1])
    d = json.load(open(src))
    sx, sy = d["spot"]
    R = d["r"]
    F = d["frames"]
    dt = TICK_SECS / F
    ticks = d["ticks"]

    # Per rider: frames in order (tick index, frame, x, y, h, z), sim points.
    seq = defaultdict(list)
    sim = defaultdict(list)
    for ti, t in enumerate(ticks):
        for r in t["riders"]:
            sim[r["id"]].append((ti, r))
            for k, fr in enumerate(r["frames"]):
                seq[r["id"]].append((ti, k, fr[0], fr[1], fr[2], fr[3]))

    fig = plt.figure(figsize=(17, 10))
    ax = fig.add_axes([0.02, 0.04, 0.6, 0.9])
    tx = fig.add_axes([0.67, 0.55, 0.31, 0.38])
    sx_ax = fig.add_axes([0.67, 0.08, 0.31, 0.38])
    ax.set_facecolor("#15161c")
    for s in d["segments"]:
        (ax_, ay), (bx, by) = s["a"], s["b"]
        L = math.hypot(bx - ax_, by - ay)
        if L < 1e-3:
            continue
        nx, ny = -(by - ay) / L * s["hw"], (bx - ax_) / L * s["hw"]
        shade = min(0.75, 0.32 + 0.08 * max(0, s["lvl"]))
        col = (shade, shade, shade + 0.03)
        if s["lvl"] < 0:
            col = (0.2, 0.22, 0.3)
        ax.add_patch(Polygon([(ax_ + nx, ay + ny), (bx + nx, by + ny), (bx - nx, by - ny), (ax_ - nx, ay - ny)], closed=True, fc=col, ec="none", zorder=1))
        ax.plot([ax_, bx], [ay, by], color=(0.55, 0.55, 0.5), lw=0.4, ls=(0, (4, 4)), zorder=2)
    for c in d["crossings"]:
        (a0, a1), (b0, b1) = c["a"], c["b"]
        ax.plot([a0, b0], [a1, b1], color="#ffd23a" if c["signal"] else "#e8e8e8", lw=1.6, alpha=0.8, zorder=3)
    ax.add_patch(Circle((sx, sy), R, fill=False, ec="#557", lw=0.8, ls="--", zorder=2))

    cmap = plt.get_cmap("tab20")
    stats = dict(rider_frames=0, moving_frames=0, mismatch=0, strafe_frames=0, jumps=0, pop_in=0, pop_out=0, pass_through=0, stacked=0, stand_ticks=0, rider_ticks=0)
    lateral = []
    mism_pts = []
    for n, (rid, fr) in enumerate(sorted(seq.items())):
        col = cmap(n % 20)
        xs = [f[2] for f in fr]
        ys = [f[3] for f in fr]
        ax.plot(xs, ys, color=col, lw=0.9, alpha=0.85, zorder=5)
        for i in range(len(fr)):
            stats["rider_frames"] += 1
            if i == 0 or i == len(fr) - 1:
                continue
            p0, p1, p2 = fr[i - 1], fr[i], fr[i + 1]
            # Consecutive frames only (no gap in ticks).
            if p2[0] * F + p2[1] - (p0[0] * F + p0[1]) != 2:
                continue
            mx, my = p2[2] - p0[2], p2[3] - p0[3]
            sp = math.hypot(mx, my) / (2 * dt)
            step = math.hypot(p1[2] - p0[2], p1[3] - p0[3])
            if step > 2.5:
                stats["jumps"] += 1
                ax.plot([p0[2], p1[2]], [p0[3], p1[3]], color="black", lw=2.2, zorder=6)
                ax.plot([p0[2], p1[2]], [p0[3], p1[3]], color="white", lw=0.6, zorder=6)
            if sp < 0.6:
                continue
            stats["moving_frames"] += 1
            mdir = math.atan2(my, mx)
            h = p1[4]
            lat = abs(math.sin(mdir - h)) * sp
            lateral.append(lat)
            if lat > 0.5:
                stats["strafe_frames"] += 1
            if angdiff(mdir, h) > math.radians(MISMATCH_DEG):
                stats["mismatch"] += 1
                mism_pts.append((p1[2], p1[3], h, mdir))
        # Sim points and stops.
        pts = sim[rid]
        stand_run = 0
        for j, (ti, r) in enumerate(pts):
            if not r["vis"]:
                continue
            stats["rider_ticks"] += 1
            moved = math.hypot(r["x"] - r["px"], r["y"] - r["py"])
            ax.plot([r["x"]], [r["y"]], "o", ms=2.2, color=col, zorder=7)
            if moved < 0.05:
                stats["stand_ticks"] += 1
                stand_run += 1
            else:
                if stand_run >= 2:
                    ax.plot([r["px"]], [r["py"]], "s", ms=min(14, 3 + stand_run * 0.6), mfc="none", mec="#ff4040", mew=1.2, zorder=8)
                stand_run = 0
        if stand_run >= 2:
            last = [r for _, r in pts if r["vis"]]
            if last:
                ax.plot([last[-1]["x"]], [last[-1]["y"]], "s", ms=min(14, 3 + stand_run * 0.6), mfc="none", mec="#ff4040", mew=1.2, zorder=8)
        # Pop-in / pop-out well inside the circle.
        vis_ticks = [(ti, r) for ti, r in pts if r["vis"]]
        if vis_ticks:
            ti0, r0 = vis_ticks[0]
            if ti0 > 0 and math.hypot(r0["px"] - sx, r0["py"] - sy) < R - 6:
                stats["pop_in"] += 1
                ax.plot([r0["px"]], [r0["py"]], "^", ms=9, mfc="none", mec="#40ff60", mew=1.6, zorder=9)
            ti1, r1 = vis_ticks[-1]
            gone = ti1 < len(ticks) - 1
            if gone and math.hypot(r1["x"] - sx, r1["y"] - sy) < R - 6:
                stats["pop_out"] += 1
                ax.plot([r1["x"]], [r1["y"]], "x", ms=9, mew=1.8, color="#ff5050", zorder=9)

    # Riders drawn inside one another, frame by frame.
    by_frame = defaultdict(list)
    for rid, fr in seq.items():
        for f in fr:
            by_frame[(f[0], f[1])].append((rid, f))
    moved_of = {}
    for ti, t in enumerate(ticks):
        for r in t["riders"]:
            moved_of[(ti, r["id"])] = math.hypot(r["x"] - r["px"], r["y"] - r["py"])
    seen_pairs = set()
    for (ti, k), lst in by_frame.items():
        # A grid of OVERLAP-sized cells: only neighbours are compared.
        grid = defaultdict(list)
        for i, (rid, f) in enumerate(lst):
            grid[(int(math.floor(f[2] / OVERLAP)), int(math.floor(f[3] / OVERLAP)))].append(i)
        for i, (ra, fa) in enumerate(lst):
            cx, cy = int(math.floor(fa[2] / OVERLAP)), int(math.floor(fa[3] / OVERLAP))
            for dx in (-1, 0, 1):
                for dy in (-1, 0, 1):
                    for j in grid.get((cx + dx, cy + dy), ()):
                        if j <= i:
                            continue
                        rb, fb = lst[j]
                        if abs(fa[5] - fb[5]) > 1.0:
                            continue
                        if math.hypot(fa[2] - fb[2], fa[3] - fb[3]) > OVERLAP:
                            continue
                        ma, mb = moved_of.get((ti, ra), 0), moved_of.get((ti, rb), 0)
                        pair = (min(ra, rb), max(ra, rb), ti)
                        if pair in seen_pairs:
                            continue
                        seen_pairs.add(pair)
                        if (ma < 0.05) != (mb < 0.05):
                            stats["pass_through"] += 1
                            if stats["pass_through"] <= MAX_RINGS:
                                ax.add_patch(Circle((fa[2], fa[3]), 0.9, fill=False, ec="#ff40ff", lw=1.4, zorder=10))
                        elif ma < 0.05 and mb < 0.05:
                            stats["stacked"] += 1
                            if stats["stacked"] <= MAX_RINGS:
                                ax.add_patch(Circle((fa[2], fa[3]), 0.7, fill=False, ec="#a050ff", lw=1.0, zorder=10))
    for (x, y, h, m) in mism_pts[:1500]:
        L = 2.2
        ax.annotate("", xy=(x + L * math.cos(h), y + L * math.sin(h)), xytext=(x, y), arrowprops=dict(arrowstyle="->", color="#4aa8ff", lw=1.0), zorder=11)
        ax.annotate("", xy=(x + L * math.cos(m), y + L * math.sin(m)), xytext=(x, y), arrowprops=dict(arrowstyle="->", color="#ffa040", lw=1.0), zorder=11)

    half = zoom if zoom else R + 5
    ax.set_xlim(sx - half, sx + half)
    ax.set_ylim(sy - half, sy + half)
    ax.set_aspect("equal")
    ax.tick_params(labelsize=7)
    stand_pct = 100.0 * stats["stand_ticks"] / max(1, stats["rider_ticks"])
    mm_pct = 100.0 * stats["mismatch"] / max(1, stats["moving_frames"])
    st_pct = 100.0 * stats["strafe_frames"] / max(1, stats["moving_frames"])
    mean_lat = sum(lateral) / max(1, len(lateral))
    summary = (
        f"riders {len(seq)} | rider-ticks {stats['rider_ticks']} standing {stand_pct:.1f}% | moving frames {stats['moving_frames']}: "
        f"heading off motion >25deg {mm_pct:.1f}%, sideways >0.5 m/s {st_pct:.1f}% (mean {mean_lat:.2f} m/s) | jumps {stats['jumps']} | "
        f"pop-in {stats['pop_in']} pop-out {stats['pop_out']} | through a standing rider {stats['pass_through']} | stacked {stats['stacked']}"
    )
    ax.set_title(f"{title}  day {d['day']} {d['time']} +{len(ticks)} ticks @ ({sx:.0f},{sy:.0f})\n{summary}", fontsize=8.5)

    # Timeline.
    mov, std, held, stop, queue = [], [], [], [], []
    for t in ticks:
        a = b = c_ = e = g = 0
        for r in t["riders"]:
            if not r["vis"]:
                continue
            if math.hypot(r["x"] - sx, r["y"] - sy) > R:
                continue
            moved = math.hypot(r["x"] - r["px"], r["y"] - r["py"])
            if moved < 0.05:
                b += 1
                if r["wait"] >= 0:
                    e += 1
                elif r["held"] > 0:
                    c_ += 1
                elif r["queue"] > 0:
                    g += 1
            else:
                a += 1
        mov.append(a)
        std.append(b)
        held.append(c_)
        stop.append(e)
        queue.append(g)
    xs = list(range(len(ticks)))
    tx.plot(xs, mov, label="moving", color="#2a9d8f")
    tx.plot(xs, std, label="standing", color="#e63946")
    tx.plot(xs, stop, label="standing at a stop (light/zebra)", color="#f4a261", ls="--")
    tx.plot(xs, held, label="standing, held by a bike ahead", color="#9b5de5", ls="--")
    tx.plot(xs, queue, label="standing, queued behind a stop", color="#577590", ls=":")
    tx.set_title("riders inside the circle per tick", fontsize=9)
    tx.legend(fontsize=7)
    tx.tick_params(labelsize=7)
    # Lateral speed histogram.
    if lateral:
        sx_ax.hist([min(x, 4.0) for x in lateral], bins=40, color="#4aa8ff")
    sx_ax.set_title("sideways speed of drawn riders, m/s (motion across the facing)", fontsize=9)
    sx_ax.tick_params(labelsize=7)
    fig.text(0.02, 0.005, "trace: drawn pose each frame | dot: sim point each tick | red square: stop (bigger = longer) | green triangle: pop-in | red X: pop-out | black: jump >2.5 m between frames | blue/orange arrows: facing / moving (>25 deg apart) | magenta ring: drawn through a standing rider | purple: two standing on one spot", fontsize=7.5)
    fig.savefig(out, dpi=110, facecolor="white")
    with open(out.rsplit(".", 1)[0] + ".txt", "w") as fh:
        fh.write(summary + "\n")
    print(summary)


if __name__ == "__main__":
    main()
