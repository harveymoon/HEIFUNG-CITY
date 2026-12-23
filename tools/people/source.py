"""[r45-people] MakeHuman's public-domain body data, read only (see people.py)."""

import hashlib
import json
import os

import numpy as np

import rig

AGES = ("baby", "child", "young", "old")
SEXES = ("female", "male")
KINDS = ("african", "asian", "caucasian")
# Never read, whatever asks for them.
BARRED = ("targets/genitals", "targets/breast")


class Source:
    """The source folder. Every file read is noted (`used`), so the lock file
    pins exactly what the game's people were made from."""

    def __init__(self, folder):
        self.folder = folder
        self.used = {}
        self._targets, self._rig = {}, {}
        self._read_base()

    def read(self, rel):
        if any(rel.startswith(b) for b in BARRED):
            raise ValueError("not for this game: " + rel)
        with open(os.path.join(self.folder, "makehuman", "data", rel), "rb") as f:
            raw = f.read()
        self.used[rel] = hashlib.sha256(raw).hexdigest()
        return raw

    def _read_base(self):
        verts, uvs, groups, cur = [], [], {}, None
        for line in self.read("3dobjs/base.obj").decode("utf-8").splitlines():
            if line.startswith("v "):
                verts.append([float(x) for x in line.split()[1:4]])
            elif line.startswith("vt "):
                uvs.append([float(x) for x in line.split()[1:3]])
            elif line.startswith("g "):
                cur = line.split()[1]
            elif line.startswith("f ") and cur != "helper-genital":
                groups.setdefault(cur, []).append([[int(y) - 1 for y in x.split("/")] for x in line.split()[1:]])
        self.base = np.array(verts)
        self.uv = np.array(uvs)
        # Quads (faces x 4) of vertex and of texture indices, by group.
        self.quads = {g: np.array([[c[0] for c in f] for f in fs]) for g, fs in groups.items() if g != "helper-genital"}
        self.quad_uvs = {g: np.array([[c[1] for c in f] for f in fs]) for g, fs in groups.items() if len(fs[0][0]) > 1}

    def target(self, name):
        """A shape target as offsets for every vertex (zero where it has none)."""
        if name not in self._targets:
            d = np.zeros_like(self.base)
            for line in self.read("targets/" + name + ".target").decode("utf-8").splitlines():
                if line and line[0] != "#":
                    a = line.split()
                    if len(a) == 4:
                        d[int(a[0])] = [float(a[1]), float(a[2]), float(a[3])]
            self._targets[name] = d
        return self._targets[name]

    def skeleton(self):
        """Joint name -> the vertices whose mean it is; bone -> (parent, head, tail)."""
        if "bones" not in self._rig:
            s = json.loads(self.read("rigs/default.mhskel").decode("utf-8"))
            self._rig["bones"] = s["joints"], {n: (b["parent"], b["head"], b["tail"]) for n, b in s["bones"].items()}
        return self._rig["bones"]

    def weights(self):
        """Bone -> (vertex indices, weights)."""
        if "weights" not in self._rig:
            w = json.loads(self.read("rigs/default_weights.mhw").decode("utf-8"))["weights"]
            self._rig["weights"] = {b: (np.array([x[0] for x in l], int), np.array([x[1] for x in l])) for b, l in w.items() if l}
        return self._rig["weights"]

    # ── the average people the game mixes ────────────────────────────────

    def average(self, sex, age):
        """The middle build of a sex and age, the three kinds of face in equal
        parts, the hands at ease."""
        d = self.base + self.target(f"macrodetails/universal-{sex}-{age}-averagemuscle-averageweight")
        for k in KINDS:
            d = d + self.target(f"macrodetails/{k}-{sex}-{age}") / 3.0
        return rig.at_ease(self, d)

    def build(self, sex, age, muscle, weight):
        """What a build adds to the average of its sex and age."""
        return self.target(f"macrodetails/universal-{sex}-{age}-{muscle}muscle-{weight}weight") - self.target(f"macrodetails/universal-{sex}-{age}-averagemuscle-averageweight")

    def kind(self, sex, age, kind):
        """What a kind of face (and body) adds to the average."""
        return self.target(f"macrodetails/{kind}-{sex}-{age}") - sum(self.target(f"macrodetails/{k}-{sex}-{age}") for k in KINDS) / 3.0
