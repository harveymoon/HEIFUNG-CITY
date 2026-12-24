"""[r45-people] The game's skeleton out of MakeHuman's 163 bones: which bones
become one, where each turns, and a simple pose for watching a cut bend."""

import numpy as np

# Game bone: (parent, the source bones it takes in, the joint it turns about).
# `*` is the side. The same list, in the same order, is `nd_people::Bone`.
CORE = [
    ("pelvis", None, ["root", "pelvis.L", "pelvis.R", "spine05"], ["root____head", "root____tail"]),
    ("spine", "pelvis", ["spine04", "spine03"], ["spine04____head"]),
    ("chest", "spine", ["spine02", "spine01", "breast.L", "breast.R"], ["spine02____head"]),
    ("neck", "chest", ["neck01", "neck02", "neck03"], ["neck01____head"]),
    ("head", "neck", [], ["head____head"]),
]
SIDE = [
    ("clavicle", "chest", ["clavicle", "shoulder01"], ["clavicle____head"]),
    ("upperarm", "clavicle", ["upperarm01", "upperarm02"], ["upperarm01____head"]),
    ("forearm", "upperarm", ["lowerarm01"], ["lowerarm01____head"]),
    ("twist", "forearm", ["lowerarm02"], ["lowerarm02____head"]),
    ("hand", "twist", ["wrist", "metacarpal1", "metacarpal2", "metacarpal3", "metacarpal4", "finger1-1"], ["wrist____head"]),
    ("fingers", "hand", ["finger2-1", "finger3-1", "finger4-1", "finger5-1"], ["finger3-1____head", "finger4-1____head"]),
    ("tips", "fingers", [f"finger{f}-{j}" for f in (2, 3, 4, 5) for j in (2, 3)], ["finger3-2____head", "finger4-2____head"]),
    ("thumb", "hand", ["finger1-2", "finger1-3"], ["finger1-2____head"]),
    ("thigh", "pelvis", ["upperleg01", "upperleg02"], ["upperleg01____head"]),
    ("shin", "thigh", ["lowerleg01", "lowerleg02"], ["lowerleg01____head"]),
    ("foot", "shin", ["foot"], ["foot____head"]),
    ("toes", "foot", [f"toe{t}-{j}" for t in (1, 2, 3, 4, 5) for j in (1, 2, 3)], ["toe1-1____head", "toe2-1____head", "toe3-1____head"]),
]
BONES = [b[0] for b in CORE] + [f"{b[0]}.{s}" for s in "LR" for b in SIDE]
INDEX = {n: i for i, n in enumerate(BONES)}
PARENT = [-1 if b[1] is None else INDEX[b[1]] for b in CORE] + [INDEX.get(f"{b[1]}.{s}", INDEX.get(b[1])) for s in "LR" for b in SIDE]
# Points kept beside the joints: ends of the last bones, the grip of a hand,
# the eyes, the crown and the ground under the soles.
POINTS = ["crown", "sole", "eye.L", "eye.R"] + [f"{p}.{s}" for s in "LR" for p in ("fingertip", "palm", "knuckle", "toetip", "heel")]


def side(name, s):
    return name if name.endswith("____head") is False and name.endswith("____tail") is False else name.replace("____", f".{s}____")


class Rig:
    def __init__(self, src):
        self.src = src
        self.joints, bones = src.skeleton()
        w = src.weights()
        n = len(src.base)
        self.w = np.zeros((n, len(BONES)))
        taken = set()

        def take(bone, names):
            for b in names:
                if b in w:
                    self.w[w[b][0], INDEX[bone]] += w[b][1]
                taken.add(b)

        self.pivot = {}
        for name, _, names, piv in CORE:
            take(name, names)
            self.pivot[name] = piv
        for s in "LR":
            for name, _, names, piv in SIDE:
                take(f"{name}.{s}", [f"{x}.{s}" for x in names])
                self.pivot[f"{name}.{s}"] = [p.replace("____", f".{s}____") for p in piv]
        # The rest is the head's: jaw, eyes, tongue, the muscles of the face.
        take("head", [b for b in bones if b not in taken])
        self.w /= np.maximum(self.w.sum(1, keepdims=True), 1e-9)
        # The crown: the top vertex of the average heads.
        body = np.unique(src.quads["body"])
        top = src.average("female", "young")[body, 1] + src.average("male", "young")[body, 1]
        self.crown = body[np.argmax(np.where(np.abs(src.base[body, 0]) < 0.05, top, -99))]

    def joint(self, v, name):
        return v[self.joints[name]].mean(0)

    def heads(self, v):
        """Where each bone turns, (29, 3)."""
        return np.array([np.mean([self.joint(v, p) for p in self.pivot[b]], 0) for b in BONES])

    def points(self, v, sole):
        """`POINTS`, with the ground at height `sole`."""
        out = [v[self.crown], [0.0, sole, 0.0], self.joint(v, "eye.L____head"), self.joint(v, "eye.R____head")]
        for s in "LR":
            j = lambda n: self.joint(v, n.replace("____", f".{s}____"))
            wrist, k = j("wrist____head"), (j("finger3-1____head") + j("finger4-1____head")) / 2
            # The middle of a closed hand: under the palm, on the side the
            # fingers bend to.
            tip = (j("finger3-3____tail") + j("finger4-3____tail")) / 2
            bend = tip - k - (k - wrist) * np.dot(tip - k, k - wrist) / np.dot(k - wrist, k - wrist)
            bend /= max(np.linalg.norm(bend), 1e-9)
            out += [tip, wrist + (k - wrist) * 0.85 + bend * 0.28, k, (j("toe2-3____tail") + j("toe1-2____tail")) / 2, j("foot____head") * [1, 0, 1] + [0, sole, -0.35]]
        return np.array(out)


# The source's hands are spread flat. At ease the fingers lie side by side
# (rad toward the thumb's side, in the palm's plane) and bend at their three
# joints, the little one most; the thumb comes in toward them (in the palm's
# plane, over the palm, and at its two joints).
EASE = {2: (-0.09, -0.06, 0.12, 0.06), 3: (-0.03, 0.02, 0.16, 0.08), 4: (0.03, 0.10, 0.20, 0.10), 5: (0.09, 0.17, 0.22, 0.12)}
THUMB = (0.16, 0.34, 0.10, 0.12)


def at_ease(src, v):
    """A body with its hands at ease (the marks of its joints have weights too,
    so they go along)."""
    joints, _ = src.skeleton()
    w = src.weights()
    out = v.copy()
    unit = lambda x: x / np.linalg.norm(x)
    for s in "LR":
        j = lambda n: v[joints[n.replace("____", f".{s}____")]].mean(0)
        wrist = j("wrist____head")
        base = {f: j(f"finger{f}-1____head") for f in range(2, 6)}
        ahead = unit(np.mean(list(base.values()), 0) - wrist)
        over = base[2] - base[5]
        over = unit(over - ahead * (over @ ahead))
        # Out of the palm, on the side the fingers bend to.
        palm = np.cross(ahead, over)
        tips = np.mean([j(f"finger{f}-3____tail") - base[f] for f in (3, 4)], 0)
        palm = palm * np.sign(palm @ (tips - ahead * (tips @ ahead)))
        close = np.cross(ahead, palm)  # a turn about it closes the hand
        moves = {}
        for f in range(1, 6):
            at = [j(f"finger{f}-{k}____head") for k in (1, 2, 3)]
            d = unit(at[1] - at[0])
            if f == 1:
                side = np.sign(np.cross(ahead, d) @ palm)
                r = rot(ahead, THUMB[1] * np.sign(np.cross(ahead, over) @ palm)) @ rot(palm, -THUMB[0] * side)
                axis = unit(np.cross(d, unit(np.mean([base[2], base[3]], 0) + palm * 0.4 - at[2])))
                bends = (0.0, THUMB[2], THUMB[3])
            else:
                lies, *bends = EASE[f]
                whole = j(f"finger{f}-3____tail") - at[0]
                r, axis = rot(np.cross(ahead, over), lies - np.arctan2(whole @ over, whole @ ahead)), close
            turn, place = r @ rot(axis, bends[0]), at[0]
            for k in range(3):
                if k:
                    place = place + turn @ (at[k] - at[k - 1])
                    turn = turn @ rot(axis, bends[k])
                moves[f"finger{f}-{k + 1}"] = (turn, at[k], place)
        for b, (turn, a, place) in moves.items():
            i, x = w[f"{b}.{s}"]
            out[i] += x[:, None] * ((v[i] - a) @ turn.T + place - v[i])
    return out


def rot(axis, a):
    axis = np.asarray(axis, float) / np.linalg.norm(axis)
    x, y, z = axis
    c, s = np.cos(a), np.sin(a)
    K = np.array([[0, -z, y], [z, 0, -x], [-y, x, 0]])
    return np.eye(3) + s * K + (1 - c) * (K @ K)


def bend(v, w, heads, turns):
    """`v` with bones turned: `turns` maps a bone to a matrix about its own
    joint, in the axes of the rest pose; children follow."""
    R, P = [None] * len(BONES), [None] * len(BONES)
    for i, b in enumerate(BONES):
        r = turns.get(b, np.eye(3))
        p = PARENT[i]
        if p < 0:
            R[i], P[i] = r, heads[i]
        else:
            R[i] = R[p] @ r
            P[i] = P[p] + R[p] @ (heads[i] - heads[p])
    out = np.zeros_like(v)
    for i in range(len(BONES)):
        u = np.nonzero(w[:, i] > 0)[0]
        out[u] += w[u, i][:, None] * ((v[u] - heads[i]) @ R[i].T + P[i])
    return out


def stride(heads):
    """In the middle of a step, the arms half bent."""
    H = {b: heads[i] for i, b in enumerate(BONES)}
    t = {"thigh.L": rot([1, 0, 0], -0.45), "thigh.R": rot([1, 0, 0], 0.35), "shin.R": rot([1, 0, 0], 0.6)}
    for s in "LR":
        t[f"forearm.{s}"] = rot(np.cross(H[f"forearm.{s}"] - H[f"upperarm.{s}"], H[f"hand.{s}"] - H[f"forearm.{s}"]), 0.7)
    return t


def test_poses(heads):
    """A few hard bends for the decimation to watch."""
    H = {b: heads[i] for i, b in enumerate(BONES)}
    out = [{}]
    for arm, elbow, hip, knee in [(-0.75, 0.0, 0.0, 0.0), (-0.75, 1.5, 0.5, 1.0), (-0.6, 0.9, 1.5, 1.6)]:
        t = {}
        for s, m in (("L", 1.0), ("R", -1.0)):
            t[f"upperarm.{s}"] = rot([0, 0, 1], arm * m)
            u, f = H[f"forearm.{s}"] - H[f"upperarm.{s}"], H[f"hand.{s}"] - H[f"forearm.{s}"]
            t[f"forearm.{s}"] = rot(np.cross(u, f), elbow)
            t[f"thigh.{s}"] = rot([1, 0, 0], -hip)
            t[f"shin.{s}"] = rot([1, 0, 0], knee)
            across = H[f"thumb.{s}"] - H[f"fingers.{s}"]
            along = H[f"tips.{s}"] - H[f"fingers.{s}"]
            t[f"fingers.{s}"] = rot(across, 0.8 * elbow * m)
            t[f"tips.{s}"] = rot(across, 0.8 * elbow * m)
            t[f"toes.{s}"] = rot([1, 0, 0], -0.5 * hip)
            del along
        out.append(t)
    return out[1:]
