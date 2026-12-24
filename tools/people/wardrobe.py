"""[r45-people] The clothes there are: each a `cuts.Cut` with where it ends,
its room, its hang and its folds. A new cut is one more function here and one
more line in people.py's list of parts."""

import numpy as np

import trims as tr
from cuts import ARM_L, ARM_R, LEG_L, LEG_R, TORSO, Cut, Hem, folds, from_edge, smoothstep

# Heights count from the hip joints. Where a top's own cloth leaves the suit
# and hangs on by itself: over the hips, above where the legs part.
HIPS = 0.42
# How wide a hoodie's neck is at the sides and at the throat: its hood hangs
# from there, up or down.
HOODIE_NECK = (0.76, 0.84)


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
    return np.hypot(np.hypot(x, z), 1.15 * np.minimum(h, 0)) - (wide + (front - wide) * smoothstep(1.5, 0.3, ang) - 0.25 * smoothstep(1.9, 3.0, ang))


def top(kit, name, sleeve, hem, wide=0.74, front=0.88, room=1.0, sleeve_room=0.085, cuffs=False, waistband=None, vee=None, bulk=0.0, pad=0.0, hang=0.16, rings=4, hem_room=0.17, flare=0.0, stripes=(), trims=(), folded=1.0, seed=1):
    """A top with sleeves to `sleeve` (1 the elbow, 2 the wrist) and its hem
    at height `hem`.

    `cuffs`: gathered at the wrist, and at the hem too if `waistband` (like
    the cuffs unless said). `vee`: open in front down to (half its width at
    the neck, the height it closes at). `bulk`: thicker all over, as a filled
    jacket is; `pad`: at the shoulders; `flare`: how fast it widens below the
    hips. `stripes`: heights (from, to) of bands
    of another cloth around the chest (band 3); they go around the upper arms
    too. `folded`: how much of the folds."""
    p, t, part, y = kit.ref.cc, kit.t, kit.part, kit.ref.cc[:, 1] - kit.hip
    waistband = cuffs if waistband is None else waistband
    arm = (part == ARM_L) | (part == ARM_R)

    def opening(p):
        f = neckline(kit, p, wide, front)
        if vee:
            w, low = vee
            high = kit.ref.h("neck")[1] - kit.hip
            f = np.minimum(f, np.where(p[:, 2] > 0.0, np.abs(p[:, 0]) - w * (p[:, 1] - kit.hip - low) / (high - low), 9.0))
        return f

    f = np.minimum(y - HIPS, opening(p))
    f = np.where(arm, (sleeve - t) * 2.2, f)
    e = 0.06 + 0.07 * smoothstep(4.6, 3.4, y) + 0.10 * smoothstep(3.2, 1.6, y) - 0.03 * smoothstep(0.9, 0.0, y)
    # A sleeve: room from under the arm on, less of it down the forearm, a
    # little gathered over a cuff. (A coat's is hardly wider than a shirt's:
    # with the room a chest needs, shoulders are a player's pads.)
    ea = 0.055 + sleeve_room * smoothstep(0.05, 0.45, t)
    if sleeve > 1.5:
        ea = ea - 0.35 * sleeve_room * smoothstep(1.05, 1.6, t) - (0.6 * sleeve_room if cuffs else 0.2 * sleeve_room) * smoothstep(1.68, 1.84, t)
    e = np.where(arm, ea * (0.6 + 0.4 * room), e * room)
    # Shoulder seams stand on their pads, a filled jacket stands off everywhere
    # but at the neck and the wrists.
    e = e + pad * smoothstep(0.55, 1.1, np.abs(p[:, 0])) * smoothstep(3.9, 4.6, y) * np.where(arm, smoothstep(0.35, 0.05, t), 1.0)
    e = e + bulk * np.where(arm, smoothstep(1.92, 1.6, t), smoothstep(0.0, 0.5, opening(p)))
    slope = {TORSO: hang}
    if sleeve < 1.2:
        slope |= {ARM_L: 0.10, ARM_R: 0.10}

    def hem_of(at, part):
        if part in (ARM_L, ARM_R):
            return Hem(0.035)
        if at[1] > 3.5 or vee and at[1] > 1.5:
            return Hem(0.05)
        return Hem(0.035, longer=HIPS - hem, rings=rings, room=hem_room * room + bulk, close=0.25 if waistband else 0.02 - flare)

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
    if vee:
        # A jacket pulls from its button to the sides.
        low = vee[1]
        w = w[:1] + w[5:] + [(TORSO, low - 0.1, 0.55, 0.25, 0.2, 0.35, 0.9, 0.24, 0.05, 2), (TORSO, low - 0.1, -0.55, 0.25, 0.2, -0.35, 0.9, 0.24, 0.05, 2)]
    for k, m in ((ARM_L, 1), (ARM_R, -1)):
        w.append((k, 0.22, 0.4 * m, 0.12, 0.6, 0.5 * m, 0.5, 0.20, 0.045, 2))
        if sleeve > 1.5:
            w += [(k, 0.98, 0.3 * m, 0.24, 0.7, 0.2 * m, 0.55, 0.20, 0.05, 3), (k, 1.5, 0.0, 0.2, 2.5, 0.25 * m, 0.5, 0.18, 0.04, 3)]
            if cuffs:
                w.append((k, 1.72, 0.0, 0.05, 3.0, 0.1, 0.7, 0.16, 0.05, 2))
    w = [x[:8] + (x[8] * folded,) + x[9:] for x in w]

    # 1 the neck band, 2 cuffs and (where the cloth runs on) the waistband.
    lines = [] if vee else [(1, 0.20 - from_edge(kit, neckline(kit, p, wide, front)) - 9.0 * arm)]
    if cuffs:
        lines.append((2, np.where(arm, t - (sleeve - 0.24), -1.0)))
    for lo, hi in stripes:
        lines.append((3, np.where(arm, 0.07 - np.abs(t - 0.62 + 0.14 * (lo < 3.0)), np.minimum(y - lo, hi - y))))

    def care(cut, base):
        # The neck's edge is what one sees first: it stays round.
        c = np.ones(len(base))
        by = np.abs(opening(base)) < 0.10
        c[by & (base[:, 1] - kit.hip > (1.6 if vee else 3.5))] = 5.0
        return c

    # Over the hips it must stay outside the pants whatever smooths it.
    least = np.where(arm, 0.05, 0.05 + 0.10 * smoothstep(2.0, 1.0, y)) + 0.6 * bulk * (~arm)
    return Cut(kit, name, f, np.maximum(e, least), least=least, hang=slope, folds=folds(seed, w), hem_of=hem_of, lines=lines, rim=2 if waistband else 0, care=care, over_legs=True, trims=trims)


def shirt(kit):
    return top(kit, "shirt", 1.93, -0.40, wide=0.66, front=0.72, room=1.1, sleeve_room=0.085, cuffs=True, waistband=False, seed=11, trims=[tr.shirt_collar])


def hoodie(kit):
    return top(kit, "hoodie", 1.93, -0.10, *HOODIE_NECK, room=1.45, sleeve_room=0.12, cuffs=True, seed=5, trims=[tr.hood_down])


def workjacket(kit):
    """A working person's jacket, a bomber or one of denim: they differ in
    cloth, color and what is drawn on them."""
    return top(kit, "workjacket", 1.94, -0.55, wide=0.72, front=0.80, room=1.45, sleeve_room=0.13, cuffs=True, waistband=False, hem_room=0.22, seed=8, stripes=[(1.95, 2.50)], trims=[lambda c, b: tr.shirt_collar(c, b, stand=0.25, fall=0.24, tip=0.68, gap=0.14, hug=(0.12, 0.21, 0.12), spread=0.5, over=0.10)])


def puffer(kit):
    return top(kit, "puffer", 1.92, -0.15, wide=0.76, front=0.84, room=1.0, bulk=0.18, sleeve_room=0.08, cuffs=True, folded=0.4, seed=9, trims=[lambda c, b: tr.stand_collar(c, b, high=0.50, thick=0.07, lean=-0.10)])


NOTCH = 4.62  # where a jacket's collar and lapels meet, over the hips


def jacket(kit):
    return top(kit, "jacket", 1.90, -0.95, wide=0.86, front=0.98, vee=(0.66, 1.75), room=1.5, sleeve_room=0.075, pad=0.05, hang=0.08, rings=4, hem_room=0.24, folded=0.75, seed=13, trims=[lambda c, b: tr.coat_collar(c, b, NOTCH), *lapel_pair(1.75, NOTCH, 0.80)])


def coat(kit):
    return top(kit, "coat", 1.96, -3.75, wide=0.90, front=1.02, vee=(0.62, 2.55), room=2.0, sleeve_room=0.11, pad=0.05, hang=0.05, rings=9, hem_room=0.20, folded=0.8, seed=15, trims=[lambda c, b: tr.coat_collar(c, b, NOTCH, stand=0.38, fall=0.80, front=0.86), *lapel_pair(2.55, NOTCH, 0.95)])


def lapel_pair(low, notch, wide):
    """Both lapels, each a trim of its own."""
    made = {}

    def one(i):
        def f(cut, base):
            if not made:
                made.update(enumerate(tr.lapels(cut, base, low, notch, wide)))
            return made[i]

        return f

    return [one(0), one(1)]


def front(kit, name, vee, collar):
    """What shows of a shirt in the opening of a jacket or a coat: its front
    under the lapels and a ring around the neck; with a collar and a tie, or
    just a round neck."""
    p, part, y = kit.ref.cc, kit.part, kit.ref.cc[:, 1] - kit.hip
    wide, throat = (0.66, 0.72) if collar else (0.74, 0.84)
    ring = neckline(kit, p, wide, throat)
    high = kit.ref.h("neck")[1] - kit.hip
    w = vee[0] * (y - vee[1]) / (high - vee[1])
    in_v = np.where(p[:, 2] > 0.2, w + 0.42 - np.abs(p[:, 0]), -9.0)
    f = np.minimum(ring, np.maximum(in_v, 0.46 - ring))
    f[(part != TORSO)] = -1
    trims = [tr.shirt_collar, lambda c, b: tr.tie(c, b, vee[1] - 0.25)] if collar else []
    lines = [] if collar else [(1, 0.19 - from_edge(kit, ring))]
    return Cut(kit, name, f, np.full(len(p), 0.045), least=0.035, hem_of=lambda at, part: Hem(0.02, 0.06), lines=lines, trims=trims)


def dress(kit):
    return top(kit, "dress", 0.46, -3.45, wide=0.84, front=1.00, room=0.75, sleeve_room=0.08, hang=0.28, rings=9, hem_room=0.30, flare=0.07, folded=0.7, seed=21)


def skirt(kit):
    """From the waist, over the hips, to above the knees."""
    p, part, y = kit.ref.cc, kit.part, kit.ref.cc[:, 1] - kit.hip
    f = np.minimum(y - HIPS, 0.66 - y)
    f[(part == ARM_L) | (part == ARM_R)] = -1

    def hem_of(at, part):
        # (Close as far down as any top hangs over it.)
        return Hem(0.03) if at[1] > 0.54 else Hem(0.035, longer=HIPS + 3.05, rings=8, room=lambda down: 0.05 + 0.17 * smoothstep(0.8, 2.2, down), close=-0.06)

    return Cut(kit, "skirt", f, np.full(len(p), 0.03), least=0.03, hang={TORSO: 0.05}, folds=folds(23, [(TORSO, 0.4, 0.0, 0.3, 3.0, 1.35, 1.4, 0.30, 0.05, 6)]), hem_of=hem_of, over_legs=True)


def pants(kit, name, waist=0.75, leg=1.80, room=1.0, close=0.10, longer=0.62, end=0.62, bell=0.10, stack=1.0, seed=7):
    """Pants from under the top's hem to `leg` (1 the knee, 2 the ankle) and on
    by `longer`; `close`: how fast the lower leg narrows, to `end` at the hem,
    `bell`: how far it stands off the ankle, `stack`: how much of its folds
    pile up on the shoe."""
    t, part, y = kit.t, kit.part, kit.ref.cc[:, 1] - kit.hip
    legs = part >= LEG_L
    f = np.where(legs, (leg - t) * 3.7, waist - y)
    f[(part == ARM_L) | (part == ARM_R)] = -1
    # (Under a top the waist lies close, so no belly pushes it through.)
    e = (0.02 + 0.04 * smoothstep(0.5, -0.2, y)) / room
    el = 0.06 / room + 0.06 * smoothstep(0.1, 0.4, t) + 0.03 * smoothstep(0.7, 1.0, t) - 0.07 * smoothstep(1.0, 1.3, t) + bell * smoothstep(1.4, 1.8, t)
    e = np.where(legs, el, e) * room

    def hem_of(at, part):
        return Hem(0.04, longer=longer, rings=3, room=end * room, close=close * 0.5) if part >= LEG_L else Hem(0.03)

    def fall(t):
        # Close to the thigh, then down from the calf.
        return 0.20 + (close - 0.20) * smoothstep(0.7, 1.2, t)

    w = []
    for k, m in ((LEG_L, 1), (LEG_R, -1)):
        w += [
            (k, 0.10, 0.0, 0.07, 0.5, 0.45 * m, 0.7, 0.24, 0.035, 2),
            (k, 0.13, 3.1, 0.06, 0.5, 0.1, 0.8, 0.26, 0.045, 2),
            (k, 1.02, 3.1, 0.10, 0.5, 0.15 * m, 0.8, 0.22, 0.06, 3),
            (k, 0.93, 0.0, 0.10, 0.9, 0.3 * m, 0.7, 0.24, 0.035, 2),
        ]
        if leg > 1.5:
            w += [(k, 1.86, 0.0, 0.10, 2.6, 0.12, 0.8, 0.24, 0.07 * stack, 3), (k, 1.45, 1.0 * m, 0.2, 1.6, 0.7, 1.0, 0.28, 0.04, 3)]
    return Cut(kit, name, f, e, least=0.04, hang={LEG_L: fall, LEG_R: fall}, folds=folds(seed, w), hem_of=hem_of, halves=True)
