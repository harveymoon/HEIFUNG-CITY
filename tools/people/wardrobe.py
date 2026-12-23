"""[r45-people] The clothes there are: each a `cuts.Cut` with where it ends,
its room, its hang and its folds. A new cut is one more function here and one
more line in people.py's list of parts."""

import numpy as np

from cuts import ARM_L, ARM_R, LEG_L, LEG_R, TORSO, Cut, Hem, folds, smoothstep

# Heights count from the hip joints. Where a top's own cloth leaves the suit
# and hangs on by itself: over the hips, above where the legs part.
HIPS = 0.42


def neckline(kit, p, wide, front):
    """How far outside a round neck's line: `wide` about the root of the neck
    at the sides, `front` at the throat."""
    r = kit.ref
    a, b = r.h("neck"), r.h("head")
    d = (b - a) / np.linalg.norm(b - a)
    q = p - a
    h = q @ d
    q = q - np.outer(h, d)
    x, z = q[:, 0], q @ np.array([0, -d[2], d[1]])
    ang = np.arctan2(np.abs(x), z)
    # (Higher at the nape, where the line would else dip between the shoulders.)
    return np.hypot(np.hypot(x, z), 1.15 * np.minimum(h, 0)) - (wide + (front - wide) * smoothstep(1.5, 0.3, ang) - 0.12 * smoothstep(2.0, 3.0, ang))


def top(kit, name, sleeve, hem, wide=0.74, front=0.88, room=1.0, sleeve_room=0.13, cuffs=False, seed=1):
    """A top with sleeves to `sleeve` (1 the elbow, 2 the wrist) and its hem
    at height `hem`."""
    p, t, part, y = kit.ref.cc, kit.t, kit.part, kit.ref.cc[:, 1] - kit.hip
    arm = (part == ARM_L) | (part == ARM_R)
    f = np.minimum(y - HIPS, neckline(kit, p, wide, front))
    f = np.where(arm, (sleeve - t) * 2.2, f)
    e = 0.06 + 0.07 * smoothstep(4.6, 3.4, y) + 0.10 * smoothstep(3.2, 1.6, y) - 0.03 * smoothstep(0.9, 0.0, y)
    # A sleeve: room from under the arm on, less of it down the forearm, a
    # little gathered over a cuff.
    ea = 0.07 + sleeve_room * smoothstep(0.05, 0.45, t)
    if sleeve > 1.5:
        ea = ea - 0.35 * sleeve_room * smoothstep(1.05, 1.6, t) - (0.6 * sleeve_room if cuffs else 0.2 * sleeve_room) * smoothstep(1.68, 1.84, t)
    e = np.where(arm, ea, e) * room
    hang = {TORSO: 0.16}
    if sleeve < 1.2:
        hang |= {ARM_L: 0.10, ARM_R: 0.10}

    def hem_of(at, part):
        if part in (ARM_L, ARM_R):
            return Hem(0.035, 0.30)
        if at[1] > 3.5:
            return Hem(0.05, 0.12)
        return Hem(0.035, 0.22 if cuffs else 0.35, longer=HIPS - hem, rings=4, room=0.17 * room, close=0.25 if cuffs else 0.02)

    # (Broader than the cloth's own faces are long, or they come out as dents.)
    w = [
        # Around the waist over the hem, under the arms, across the back.
        (TORSO, 0.75, 0.0, 0.45, 2.8, 0.25, 1.2, 0.30, 0.065, 5),
        (TORSO, 1.9, 2.0, 0.6, 1.0, 0.55, 1.1, 0.30, 0.055, 3),
        (TORSO, 1.9, -2.0, 0.6, 1.0, -0.55, 1.1, 0.30, 0.055, 3),
        (TORSO, 3.5, 0.85, 0.35, 0.3, 0.8, 0.9, 0.26, 0.045, 2),
        (TORSO, 3.5, -0.85, 0.35, 0.3, -0.8, 0.9, 0.26, 0.045, 2),
        (TORSO, 2.9, 3.1, 0.7, 0.6, 0.1, 1.2, 0.32, 0.045, 3),
    ]
    for k, m in ((ARM_L, 1), (ARM_R, -1)):
        w.append((k, 0.22, 0.4 * m, 0.12, 0.6, 0.5 * m, 0.5, 0.20, 0.045, 2))
        if sleeve > 1.5:
            w += [(k, 0.98, 0.3 * m, 0.24, 0.7, 0.2 * m, 0.55, 0.20, 0.05, 3), (k, 1.5, 0.0, 0.2, 2.5, 0.25 * m, 0.5, 0.18, 0.04, 3)]
            if cuffs:
                w.append((k, 1.72, 0.0, 0.05, 3.0, 0.1, 0.7, 0.16, 0.05, 2))

    # 1 the neck band, 2 cuffs and (where the cloth runs on) the waistband.
    lines = [(1, 0.18 - neckline(kit, p, wide, front) - 9.0 * arm)]
    if cuffs:
        lines.append((2, np.where(arm, t - (sleeve - 0.24), -1.0)))

    def care(cut, base):
        # The neck's edge is what one sees first: it stays round.
        c = np.ones(len(base))
        by = np.abs(neckline(kit, base, wide, front)) < 0.10
        c[by & (base[:, 1] - kit.hip > 3.5)] = 5.0
        return c

    # Over the hips it must stay outside the pants whatever smooths it.
    least = np.where(arm, 0.05, 0.05 + 0.10 * smoothstep(2.0, 1.0, y))
    return Cut(kit, name, f, np.maximum(e, least), least=least, hang=hang, folds=folds(seed, w), hem_of=hem_of, lines=lines, rim=2 if cuffs else 0, care=care, over_legs=True)


def pants(kit, name, waist=0.75, leg=1.80, room=1.0, close=0.10, longer=0.62, seed=7):
    """Pants from under the top's hem to `leg` (1 the knee, 2 the ankle) and on
    by `longer`; `close`: how fast the lower leg narrows."""
    t, part, y = kit.t, kit.part, kit.ref.cc[:, 1] - kit.hip
    legs = part >= LEG_L
    f = np.where(legs, (leg - t) * 3.7, waist - y)
    f[(part == ARM_L) | (part == ARM_R)] = -1
    e = (0.05 + 0.01 * smoothstep(0.9, -0.2, y)) / room
    el = 0.06 / room + 0.06 * smoothstep(0.1, 0.4, t) + 0.03 * smoothstep(0.7, 1.0, t) - 0.07 * smoothstep(1.0, 1.3, t) + 0.14 * smoothstep(1.4, 1.8, t)
    e = np.where(legs, el, e) * room

    def hem_of(at, part):
        return Hem(0.04, 0.35, longer=longer, rings=3, room=0.62 * room, close=close * 0.5) if part >= LEG_L else Hem(0.03, 0.12)

    def fall(t):
        # Close to the thigh, then down from the calf.
        return 0.20 + (close - 0.20) * smoothstep(0.7, 1.2, t)

    w = []
    for k, m in ((LEG_L, 1), (LEG_R, -1)):
        w += [
            (k, 0.10, 0.0, 0.07, 0.5, 0.45 * m, 0.7, 0.24, 0.055, 2),
            (k, 0.13, 3.1, 0.06, 0.5, 0.1, 0.8, 0.26, 0.045, 2),
            (k, 1.02, 3.1, 0.10, 0.5, 0.15 * m, 0.8, 0.22, 0.06, 3),
            (k, 0.93, 0.0, 0.10, 0.9, 0.3 * m, 0.7, 0.24, 0.035, 2),
        ]
        if leg > 1.5:
            w += [(k, 1.84, 0.0, 0.12, 2.6, 0.12, 0.8, 0.24, 0.07, 4), (k, 1.45, 1.0 * m, 0.2, 1.6, 0.7, 1.0, 0.28, 0.04, 3)]
    return Cut(kit, name, f, e, least=0.04, hang={LEG_L: fall, LEG_R: fall}, folds=folds(seed, w), hem_of=hem_of)
