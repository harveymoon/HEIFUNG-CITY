"""[r45-people] The clothes there are: each a `cuts.Cut` with where it ends,
its room, its hang and its folds. A new cut is one more function here and one
more line in people.py's list of parts."""

import numpy as np

from cuts import ARM_L, ARM_R, LEG_L, LEG_R, TORSO, Cut, Hem, along, folds, smoothstep

# Heights count from the hip joints. Where a top's own cloth leaves the suit
# and hangs on by itself: over the hips, above where the legs part.
HIPS = 0.42


def neckline(kit, p, wide, front):
    """How far outside a round neck's line: `wide` about the root of the neck
    at the sides and the back, `front` at the throat."""
    r = kit.ref
    a, b = r.h("neck"), r.h("head")
    d = (b - a) / np.linalg.norm(b - a)
    q = p - a
    h = q @ d
    q = q - np.outer(h, d)
    x, z = q[:, 0], q @ np.array([0, -d[2], d[1]])
    ang = np.arctan2(np.abs(x), z)
    return np.hypot(np.hypot(x, z), 1.15 * np.minimum(h, 0)) - (wide + (front - wide) * smoothstep(1.5, 0.3, ang))


def top(kit, name, sleeve, hem, wide=0.74, front=0.88, room=1.0, sleeve_room=0.13, cuffs=False, seed=1):
    """A top with sleeves to `sleeve` (1 the elbow, 2 the wrist) and its hem
    at height `hem`."""
    p, t, part, y = kit.ref.cc, kit.t, kit.part, kit.ref.cc[:, 1] - kit.hip
    arm = (part == ARM_L) | (part == ARM_R)
    f = np.minimum(y - HIPS, neckline(kit, p, wide, front))
    f = np.where(arm, (sleeve - t) * 2.2, f)
    e = 0.06 + 0.07 * smoothstep(4.6, 3.4, y) + 0.10 * smoothstep(3.2, 1.6, y) - 0.03 * smoothstep(0.9, 0.0, y)
    ea = 0.07 + sleeve_room * smoothstep(0.05, 0.45, t)
    if sleeve > 1.5:
        ea = ea + 0.05 * smoothstep(0.9, 1.0, t) - (0.19 if cuffs else 0.06) * smoothstep(1.70, 1.86, t)
    e = np.where(arm, ea, e) * room
    hang = {TORSO: 0.16}
    if sleeve < 1.2:
        hang |= {ARM_L: 0.10, ARM_R: 0.10}

    def hem_of(at, part):
        if part in (ARM_L, ARM_R):
            return Hem(0.035, 0.30)
        if at[1] > 3.5:
            return Hem(0.05, 0.12)
        return Hem(0.035, 0.35, longer=HIPS - hem, rings=4, room=0.17 * room, close=0.25 if cuffs else 0.02)

    w = [
        # Around the waist over the hem, under the arms, across the back.
        (TORSO, 0.7, 0.0, 0.45, 2.8, 0.25, 0.9, 0.16, 0.06, 7),
        (TORSO, 1.9, 2.0, 0.6, 1.0, 0.55, 0.8, 0.15, 0.05, 5),
        (TORSO, 1.9, -2.0, 0.6, 1.0, -0.55, 0.8, 0.15, 0.05, 5),
        (TORSO, 3.5, 0.85, 0.35, 0.3, 0.8, 0.7, 0.13, 0.04, 3),
        (TORSO, 3.5, -0.85, 0.35, 0.3, -0.8, 0.7, 0.13, 0.04, 3),
        (TORSO, 3.0, 3.1, 0.7, 0.6, 0.1, 0.9, 0.18, 0.04, 4),
    ]
    for k, m in ((ARM_L, 1), (ARM_R, -1)):
        w.append((k, 0.22, 0.4 * m, 0.12, 0.6, 0.5 * m, 0.4, 0.10, 0.04, 3))
        if sleeve > 1.5:
            w += [(k, 1.0, 0.3 * m, 0.20, 0.7, 0.2 * m, 0.45, 0.10, 0.07, 5), (k, 1.55, 0.0, 0.22, 2.5, 0.25 * m, 0.4, 0.09, 0.04, 4)]
            if cuffs:
                w.append((k, 1.80, 0.0, 0.06, 3.0, 0.1, 0.5, 0.09, 0.06, 3))

    def band(cut, base):
        # 1 the neck band, 2 cuffs and waistband.
        c = base[cut.tris].mean(1)
        b = np.zeros(len(cut.tris), int)
        b[neckline(kit, c, wide, front) < 0.18] = 1
        if cuffs:
            b[(c[:, 1] - kit.hip < hem + 0.55) & (np.abs(c[:, 0]) < 2.2)] = 2
            for s, m in (("L", c[:, 0] > 1.8), ("R", c[:, 0] < -1.8)):
                b[m & (along(c, kit.ref.limb("arm", s))[0] > sleeve - 0.24)] = 2
        return b

    # Over the hips it must stay outside the pants whatever smooths it.
    least = np.where(arm, 0.05, 0.05 + 0.10 * smoothstep(2.0, 1.0, y))
    return Cut(kit, name, f, np.maximum(e, least), least=least, hang=hang, folds=folds(seed, w), hem_of=hem_of, band=band, over_legs=True)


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
            (k, 0.10, 0.0, 0.07, 0.5, 0.45 * m, 0.55, 0.12, 0.05, 4),
            (k, 0.12, 3.1, 0.06, 0.5, 0.1, 0.6, 0.13, 0.04, 3),
            (k, 1.02, 3.1, 0.10, 0.5, 0.15 * m, 0.6, 0.11, 0.06, 5),
            (k, 0.93, 0.0, 0.10, 0.9, 0.3 * m, 0.5, 0.11, 0.035, 3),
        ]
        if leg > 1.5:
            w += [(k, 1.86, 0.0, 0.12, 2.6, 0.12, 0.6, 0.13, 0.07, 6), (k, 1.45, 1.0 * m, 0.2, 1.6, 0.7, 0.8, 0.14, 0.035, 4)]
    return Cut(kit, name, f, e, least=0.04, hang={LEG_L: fall, LEG_R: fall}, folds=folds(seed, w), hem_of=hem_of)
