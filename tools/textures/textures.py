"""[r36-tex] The texture pipeline: CC0 photo-scanned texture sets for the game.

One place for every texture set the game draws with (the surfaces, the ground
blend, and later the trees and the ground detail). It

  1. downloads a pinned list of CC0 sets from ambientCG.com and polyhaven.com
     (the only two sources Harvey approved, 2026-12-09) into
     Q:/BUILD_CACHE/Heifung_District/textures_src/<set>/ (one folder a set;
     from ambientCG's zips only the PNG maps are taken; nothing downloaded is
     ever run), checking each file against tools/textures/sources.lock.json;
  2. processes each set to the game's format under assets/textures/<set>/:
       albedo.dds  BC1 sRGB, the colour divided by its own mean (and partly by
                   its broad local mean, so big blotches do not repeat): the
                   vertex colour still sets the hue, the photo gives the grain;
       normal.dds  BC5, tangent-space x and y (OpenGL convention; z rebuilt);
       orm.dds     BC1 linear: R ambient occlusion, G roughness, B metalness
                   (metal sets) or height (the others, for height blending);
     every map with a full mip chain, flipped so the image's top is up the
     wall (the meshes' v runs up);
  3. writes assets/textures/CREDITS.md (every set, its source page and the
     CC0 licence) and crates/nd_textures/src/sets.rs (the table the game
     embeds with include_bytes!, with each set's tile size and mean colour).

Run with the standard library only, isolated:  python -I tools/textures/textures.py all
  fetch [names]    download what is missing (verifies the lock)
  process [names]  rebuild the game files from the downloads
  all [names]      both, then the credits and the table
  table            only the credits and the table
  sheet            a contact sheet of every set's albedo (in the source folder)
Add a set: a line in SETS, then `all <name>` (it records the files' hashes in
the lock; commit the lock with the set).
"""

import hashlib
import json
import os
import sys
import urllib.request
import zipfile
from concurrent.futures import ProcessPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)  # -I leaves the script's own folder off the path.
import imgcodec as ic  # noqa: E402

ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
OUT = os.path.join(ROOT, "assets", "textures")
TABLE = os.path.join(ROOT, "crates", "nd_textures", "src", "sets.rs")
LOCK = os.path.join(HERE, "sources.lock.json")
SRC = os.environ.get("ND_TEXTURES_SRC", "Q:/BUILD_CACHE/Heifung_District/textures_src")
UA = {"User-Agent": "texture-pipeline/1.0"}


class Set:
    """A texture set: `name` (the folder and the game's key), where it comes
    from (`site` "ph" Poly Haven or "acg" ambientCG, `asset` its id), the
    metres one repeat covers on the ground or a wall (`tile`), whether it is
    metal (orm.b holds metalness), its resolution, and (`size`) how many
    texels across and up it has in the game: the source's unless given."""

    def __init__(self, name, site, asset, tile, note, metal=False, res="1k", chroma=0.5, contrast=1.0, size=None):
        self.name, self.site, self.asset, self.tile, self.note, self.metal, self.res = name, site, asset, tile, note, metal, res
        self.size, self.square = size or int(res[:-1]) * 1024, size is not None
        # How much of the photo's own colour variation is kept (0: only
        # light and dark; 1: all of it, relative to its mean hue).
        self.chroma = chroma
        # How much its light and dark is strengthened: joints and seams that
        # must still read from a street away (slabs, pavers, shingles).
        self.contrast = contrast

    def page(self):
        return f"https://polyhaven.com/a/{self.asset}" if self.site == "ph" else f"https://ambientcg.com/a/{self.asset}"


# The pinned list. Tile sizes: the source's stated real size where it gives
# one, else measured off the image (bricks, boards and shingle courses at
# their real size).
SETS = [
    # Walls
    Set("concrete", "ph", "concrete_wall_007", 2.16, "board-formed concrete walls"),
    Set("concrete_dirty", "ph", "dirty_concrete", 3.0, "weathered concrete"),
    Set("plaster", "ph", "white_rough_plaster", 1.0, "smooth render"),
    Set("plaster_damaged", "ph", "damaged_plaster", 1.85, "weathered render, brick showing"),
    Set("stucco", "ph", "white_stucco", 2.0, "stucco / rough render on houses"),
    Set("brick", "ph", "red_brick", 1.4, "running-bond brick", chroma=0.8),
    Set("brick_old", "ph", "castle_brick_02_red", 1.5, "weathered brick", chroma=0.8),
    Set("stone_blocks", "ph", "sandstone_blocks_08", 3.0, "ashlar"),
    Set("siding", "acg", "WoodSiding009", 2.0, "painted wood weatherboard", chroma=0.2, contrast=1.3),
    Set("painted_wood", "acg", "PaintedWood007C", 1.2, "painted timber trim", chroma=0.2),
    Set("planks", "ph", "weathered_planks", 2.0, "rough planks"),
    # [r42-look] Glazed facade tile: what most East Asian blocks wear.
    Set("facade_tile", "ph", "rounded_square_tiled_wall", 2.0, "small glazed facade tiles", chroma=0.2, contrast=1.3),
    Set("panel", "ph", "concrete_tile_facade", 2.09, "cladding panels", metal=True, chroma=0.15, contrast=1.3),
    Set("glazing", "ph", "blue_metal_plate", 2.5, "glazing: smooth, a seam now and then", metal=True, chroma=0.15),
    Set("panel_rusty", "ph", "rusty_metal_02", 1.0, "weathered cladding", metal=True, chroma=0.8),
    # Metal
    Set("metal_corrugated", "ph", "corrugated_iron_02", 2.7, "corrugated sheet", metal=True),
    Set("metal_rusty", "ph", "rusty_metal_sheet", 2.0, "weathered sheet metal", metal=True, chroma=0.8),
    Set("rust", "ph", "rust_coarse_01", 2.2, "corroded steel", metal=True),
    Set("container_sheet", "ph", "box_profile_metal_sheet", 2.0, "container / box-profile sheet", metal=True),
    Set("container_rusty", "ph", "factory_wall", 3.0, "weathered ribbed sheet", metal=True, chroma=0.7),
    Set("painted_metal", "acg", "PaintedMetal001", 1.0, "painted poles, frames, grilles", metal=True, chroma=0.2),
    Set("tarp", "acg", "Fabric026", 0.6, "woven tarpaulin"),
    # Roofs
    Set("shingles", "acg", "RoofingTiles003", 2.0, "asphalt shingles", contrast=1.3),
    Set("clay_tiles", "ph", "clay_roof_tiles_02", 2.5, "clay roof tiles"),
    Set("roof_felt", "ph", "asphalt_track", 2.0, "roof felt / bitumen membrane"),
    # Streets
    Set("asphalt", "ph", "asphalt_02", 3.0, "road surface"),
    Set("asphalt_cracked", "acg", "Asphalt026C", 2.5, "worn asphalt with cracks"),
    Set("paving_slabs", "ph", "concrete_pavement", 1.8, "pavement slabs (worn ones too: the weathering cracks and patches them)", contrast=2.1),
    Set("pavers", "ph", "floor_pavement", 2.0, "concrete pavers", contrast=1.4),
    Set("tactile", "acg", "TactilePaving006", 0.9, "tactile paving at crossings", contrast=1.2),
    # Ground
    Set("grass", "acg", "Ground037", 2.1, "wild grass and meadow", chroma=0.8),
    Set("lawn", "acg", "Grass004", 1.4, "mown lawn", chroma=0.7),
    Set("dirt", "ph", "rocky_trail_02", 2.0, "packed earth"),
    Set("soil", "acg", "Ground048", 1.4, "garden soil"),
    Set("mulch", "acg", "WoodChips002", 1.8, "bark mulch"),
    Set("gravel", "acg", "Gravel043", 1.6, "gravel"),
    Set("sand", "ph", "sand_01", 1.5, "sand and beaches"),
    Set("rock", "ph", "rock_face_03", 2.7, "rock faces and steep ground"),
    Set("leaves", "ph", "forest_leaves_02", 3.0, "foliage and leaf litter", chroma=0.8),
    # [r36-trees] Tree bark (trunks and limbs; the vertex colour gives each
    # species its tone: a birch white, a plane mottled).
    Set("bark", "acg", "Bark002", 0.9, "tree bark: trunks and limbs"),
    # [r45-people] What people wear (layers of one texture array, so all of one
    # size; `nd_app` render/people_rig.rs `CLOTHS`). The vertex color dyes them.
    Set("cloth_jersey", "ph", "cotton_jersey", 0.26, "T-shirts, dresses", chroma=0.1, size=512),
    Set("cloth_poplin", "ph", "stretch_poplin", 0.29, "shirts, linings, nylon", chroma=0.1, size=512),
    Set("cloth_sweat", "ph", "jogging_melange", 0.27, "hoodies, joggers", chroma=0.1, size=512),
    Set("cloth_knit", "ph", "knitted_fleece", 0.27, "sweaters, beanies, ribs", chroma=0.1, size=512),
    Set("cloth_denim", "ph", "denim_fabric_04", 0.27, "jeans, denim jackets", chroma=0.3, size=512),
    Set("cloth_wool", "ph", "caban", 0.27, "coats, suits", chroma=0.1, size=512),
    Set("cloth_twill", "ph", "terlenka", 0.27, "chinos, work jackets, caps", chroma=0.1, size=512),
    Set("cloth_leather", "ph", "leather_white", 0.30, "shoes, boots, belts, bags", chroma=0.1, size=512),
]

# [r36-trees] The foliage atlas (`atlas.py`): leaf-cluster cards composited
# from these CC0 leaf sets (each fetched into its own folder like a set, its
# files pinned in the lock; not a set of its own in the game).
LEAF_SOURCES = [
    Set("src_leaf_beech", "acg", "LeafSet024", 1.0, "beech-like leaves: the broadleaf cell"),
    Set("src_leaf_oak", "acg", "LeafSet016", 1.0, "oak leaves: the oak cell"),
    Set("src_leaf_maple", "acg", "LeafSet010", 1.0, "maple leaves: the plane cell"),
    Set("src_leaf_birch", "acg", "LeafSet014", 1.0, "small serrated leaves: the birch cell"),
    Set("src_leaf_glossy", "acg", "LeafSet022", 1.0, "glossy oval leaves: the tropical and palm-frond cells"),
    Set("src_leaf_conifer", "acg", "LeafSet019", 1.0, "conifer sprays: the conifer cell"),
    Set("src_leaf_small", "acg", "LeafSet009", 1.0, "small leaves: the shrub cell"),
]
ATLAS = "foliage"

# Maps wanted: our role -> Poly Haven key, ambientCG file suffix.
MAPS = {
    "albedo": ("Diffuse", "Color"),
    "normal": ("nor_gl", "NormalGL"),
    "rough": ("Rough", "Roughness"),
    "ao": ("AO", "AmbientOcclusion"),
    "height": ("Displacement", "Displacement"),
    "metal": ("Metal", "Metalness"),
    # [r36-trees] The leaf sets' cut-out.
    "opacity": ("Opacity", "Opacity"),
}
REQUIRED = ("albedo", "normal")
# How Poly Haven names the files of each map.
PH_FILE = {"albedo": "_diff", "normal": "_nor_gl_", "rough": "_rough_", "ao": "_ao_", "height": "_disp_", "metal": "_metal_", "opacity": "_opacity_"}


def load_lock():
    try:
        with open(LOCK, encoding="utf-8") as f:
            return json.load(f)
    except FileNotFoundError:
        return {}


def save_lock(lock):
    with open(LOCK, "w", encoding="utf-8", newline="\n") as f:
        json.dump(lock, f, indent=1, sort_keys=True)
        f.write("\n")


def get(url):
    if not (url.startswith("https://dl.polyhaven.org/") or url.startswith("https://api.polyhaven.com/") or url.startswith("https://ambientcg.com/")):
        raise ValueError("not an approved source: " + url)
    with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=120) as r:
        return r.read()


def safe_name(n):
    base = os.path.basename(n.replace("\\", "/"))
    if not base or base.startswith(".") or not base.lower().endswith(".png"):
        return None
    return base


def fetch(s, lock):
    """Download set `s` into its own folder; returns {role: path}."""
    folder = os.path.join(SRC, s.name)
    os.makedirs(folder, exist_ok=True)
    pins = lock.setdefault(s.name, {"site": s.site, "asset": s.asset, "res": s.res, "files": {}})
    if pins.get("asset") != s.asset or pins.get("res") != s.res:
        pins.update({"site": s.site, "asset": s.asset, "res": s.res, "files": {}})
    have = {}
    if s.site == "ph":
        files = json.loads(get(f"https://api.polyhaven.com/files/{s.asset}"))
        for role, (key, _) in MAPS.items():
            entry = files.get(key, {}).get(s.res, {}).get("png")
            if not entry:
                continue
            url = entry["url"]
            name = safe_name(url)
            path = os.path.join(folder, name)
            if not os.path.exists(path):
                data = get(url)
                if hashlib.md5(data).hexdigest() != entry.get("md5", hashlib.md5(data).hexdigest()):
                    raise ValueError("md5 mismatch: " + url)
                with open(path, "wb") as f:
                    f.write(data)
            have[role] = path
    else:
        res = s.res.upper()
        zname = f"{s.asset}_{res}-PNG.zip"
        zpath = os.path.join(folder, zname)
        if not os.path.exists(zpath):
            data = get(f"https://ambientcg.com/get?file={zname}")
            with open(zpath, "wb") as f:
                f.write(data)
        with zipfile.ZipFile(zpath) as z:
            for info in z.infolist():
                name = safe_name(info.filename)
                if not name or info.file_size > 200 * 1024 * 1024:
                    continue
                for role, (_, suffix) in MAPS.items():
                    if name.endswith(f"_{suffix}.png"):
                        path = os.path.join(folder, name)
                        if not os.path.exists(path):
                            with open(path, "wb") as f:
                                f.write(z.read(info))
                        have[role] = path
    for role in REQUIRED:
        if role not in have:
            raise ValueError(f"{s.name}: no {role} map")
    # Pin (or check) every file used.
    for role, path in have.items():
        with open(path, "rb") as f:
            digest = hashlib.sha256(f.read()).hexdigest()
        name = os.path.basename(path)
        was = pins["files"].get(name)
        if was and was != digest:
            raise ValueError(f"{s.name}: {name} differs from the lock")
        pins["files"][name] = digest
    return have


def maps_of(s):
    folder = os.path.join(SRC, s.name)
    have = {}
    for name in sorted(os.listdir(folder)):
        if not name.lower().endswith(".png") or name == "preview.png":
            continue
        for role, (key, suffix) in MAPS.items():
            if (s.site == "ph" and PH_FILE[role] in name.lower()) or (s.site == "acg" and name.endswith(f"_{suffix}.png")):
                have[role] = os.path.join(folder, name)
    return have


def load(path, size, square=False):
    """A map scaled to `size` texels across (a source may be twice as wide as
    it is tall: its real shape is kept, unless it must be `square`), flipped so
    the image's top is at the top of the tile (the meshes' v runs up)."""
    with open(path, "rb") as f:
        img = ic.decode_png(f.read())
    if img.w < size or img.w % size:
        raise ValueError(f"{path}: {img.w}x{img.h} px, want {size} across")
    if square and img.h != img.w:
        # As many rows as columns, each between the two around its place.
        def rows_of(c):
            out = []
            for y in range(img.w):
                at = y * img.h / img.w
                i, f = int(at), at - int(at)
                a, b = c[i * img.w:(i + 1) * img.w], c[(i + 1) % img.h * img.w:((i + 1) % img.h + 1) * img.w]
                out += [p + (q - p) * f for p, q in zip(a, b)]
            return out
        img = ic.Img(img.w, img.w, [rows_of(c) for c in img.ch])
    if img.w > size:
        nw, nh = size, img.h * size // img.w
        img = ic.Img(nw, nh, [ic.resize_box(c, img.w, img.h, nw, nh) for c in img.ch])
    w, h = img.w, img.h
    flipped = []
    for c in img.ch:
        rows = [c[y * w:(y + 1) * w] for y in range(h)]
        flipped.append([v for row in reversed(rows) for v in row])
    img.ch = flipped
    return img


def local_mean(chan, w, h, cells=16):
    """The channel's broad mean (box over 1/cells of the width, bilinear,
    wrapping)."""
    cx, cy = cells, max(1, cells * h // w)
    small = ic.resize_box(chan, w, h, cx, cy)
    out = [0.0] * (w * h)
    kx, ky = cx / w, cy / h
    for y in range(h):
        fy = (y + 0.5) * ky - 0.5
        y0 = int(fy // 1)
        ty = fy - y0
        r0 = (y0 % cy) * cx
        r1 = ((y0 + 1) % cy) * cx
        for x in range(w):
            fx = (x + 0.5) * kx - 0.5
            x0 = int(fx // 1)
            tx = fx - x0
            c0, c1 = x0 % cx, (x0 + 1) % cx
            a = small[r0 + c0] + (small[r0 + c1] - small[r0 + c0]) * tx
            b = small[r1 + c0] + (small[r1 + c1] - small[r1 + c0]) * tx
            out[y * w + x] = a + (b - a) * ty
    return out


# How much of the photo's broad light and dark is taken out (0 none, 1 all):
# enough that a 2 m tile's blotches do not stamp a grid, not so much that
# the grain goes flat.
DELIGHT = 0.6


def encode_levels(levels, fmt):
    data = bytearray()
    for (w, h, ch) in levels:
        if fmt == "bc5":
            data += ic.bc5(ch[0], ch[1], w, h)
        else:
            data += ic.bc1(ch[0], ch[1], ch[2], w, h)
    return bytes(data)


def process(s):
    """Build assets/textures/<set>/ from the downloads; returns the set's
    mean linear colour."""
    size = s.size
    have = maps_of(s)
    for role in REQUIRED:
        if role not in have:
            raise ValueError(f"{s.name}: no {role} map (fetch first)")
    out = os.path.join(OUT, s.name)
    os.makedirs(out, exist_ok=True)
    # Albedo: linear, divided by its mean (partly by its local mean).
    alb = load(have["albedo"], size, s.square)
    w, h = alb.w, alb.h
    n = w * h
    lin = [[ic.srgb_to_linear(v) for v in alb.channel(c)] for c in range(3)]
    mean = [sum(c) / n for c in lin]
    lum = [0.2126 * r + 0.7152 * g + 0.0722 * b for r, g, b in zip(*lin)]
    gl = sum(lum) / n
    loc = local_mean(lum, w, h)
    norm = [[0.0] * n for _ in range(3)]
    ml = 0.2126 * mean[0] + 0.7152 * mean[1] + 0.0722 * mean[2]
    for i in range(n):
        k = 1.0 + DELIGHT * (loc[i] / max(gl, 1e-4) - 1.0)
        light = lum[i] / max(ml * k, 1e-4) * 0.5
        light = 0.5 + (light - 0.5) * s.contrast
        for c in range(3):
            hue = lin[c][i] / max(mean[c] * k, 1e-4) * 0.5
            hue = 0.5 + (hue - 0.5) * s.contrast
            norm[c][i] = max(0.0, min(1.0, light + s.chroma * (hue - light)))
    levels = ic.mip_chain(norm, w, h)
    levels = [(w, h, [[ic.linear_to_srgb(v) for v in c] for c in ch]) for (w, h, ch) in levels]
    alb_dds = ic.dds(w, h, len(levels), ic.DXGI_BC1_UNORM_SRGB, encode_levels(levels, "bc1"))
    # A small preview of the albedo as the game sees it.
    pv = levels[2]
    with open(os.path.join(SRC, s.name, "preview.png"), "wb") as f:
        f.write(ic.encode_png(ic.Img(pv[0], pv[1], pv[2])))
    # Normal: x, y in -1..1 (OpenGL y; negated by the flip).
    nm = load(have["normal"], size, s.square)
    nx = [v * 2 - 1 for v in nm.channel(0)]
    ny = [-(v * 2 - 1) for v in nm.channel(1)]
    levels = ic.mip_chain([nx, ny], w, h, renorm_normal=True)
    levels = [(w, h, [[v * 0.5 + 0.5 for v in c] for c in ch]) for (w, h, ch) in levels]
    nor_dds = ic.dds(w, h, len(levels), ic.DXGI_BC5_UNORM, encode_levels(levels, "bc5"))
    # ORM: occlusion, roughness, metalness or height.
    ao = load(have["ao"], size, s.square).channel(0) if "ao" in have else [1.0] * n
    rough = load(have["rough"], size, s.square).channel(0) if "rough" in have else [0.8] * n
    if s.metal:
        third = load(have["metal"], size, s.square).channel(0) if "metal" in have else [1.0] * n
    elif "height" in have:
        hgt = load(have["height"], size, s.square).channel(0)
        lo, hi = min(hgt), max(hgt)
        third = [(v - lo) / max(hi - lo, 1e-6) for v in hgt]
    else:
        third = [0.5] * n
    levels = ic.mip_chain([list(ao), list(rough), third], w, h)
    orm_dds = ic.dds(w, h, len(levels), ic.DXGI_BC1_UNORM, encode_levels(levels, "bc1"))
    for name, data in (("albedo.dds", alb_dds), ("normal.dds", nor_dds), ("orm.dds", orm_dds)):
        with open(os.path.join(out, name), "wb") as f:
            f.write(data)
    with open(os.path.join(out, "mean.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump({"mean_linear": [round(m, 4) for m in mean]}, f)
        f.write("\n")
    return mean


def write_table():
    """CREDITS.md and the game's table (sets.rs)."""
    lines = [
        "# Texture sets: credits",
        "",
        "Every texture set under `assets/textures/` is a CC0 (public domain) photo-scanned",
        "or procedural material from ambientCG or Poly Haven, processed for the game by",
        "`tools/textures/textures.py` (albedo normalised to its mean, BC1/BC5 with mip maps).",
        "No attribution is required by CC0; it is given here anyway.",
        "",
        "- ambientCG: https://ambientcg.com, licence CC0 1.0 (https://docs.ambientcg.com/license/)",
        "- Poly Haven: https://polyhaven.com, licence CC0 1.0 (https://polyhaven.com/license)",
        "",
        "| set | source | licence | metres a repeat | used for |",
        "|---|---|---|---|---|",
    ]
    for s in SETS:
        site = "Poly Haven" if s.site == "ph" else "ambientCG"
        lines.append(f"| {s.name} | {site} `{s.asset}` {s.page()} | CC0 1.0 | {s.tile} | {s.note} |")
    # [r36-trees] The foliage atlas, made from the leaf sets.
    srcs = ", ".join(f"ambientCG `{s.asset}` {s.page()}" for s in LEAF_SOURCES)
    lines.append(f"| {ATLAS} | composited by tools/textures/atlas.py from {srcs} | CC0 1.0 | atlas | leaf-cluster cards: trees, bushes, hedges |")
    with open(os.path.join(OUT, "CREDITS.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    rs = [
        "// Generated by tools/textures/textures.py (`table`): do not edit by hand.",
        "// One entry per texture set under assets/textures/, embedded in the exe.",
        "",
        "use crate::Set;",
        "",
        "pub const SETS: &[Set] = &[",
    ]
    for s in SETS:
        with open(os.path.join(OUT, s.name, "mean.json"), encoding="utf-8") as f:
            mean = json.load(f)["mean_linear"]
        p = f"../../../assets/textures/{s.name}"
        rs.append(
            f'    Set {{ name: "{s.name}", tile: {float(s.tile)!r}, metal: {"true" if s.metal else "false"}, mean: [{mean[0]!r}, {mean[1]!r}, {mean[2]!r}], '
            f'albedo: include_bytes!("{p}/albedo.dds"), normal: include_bytes!("{p}/normal.dds"), orm: include_bytes!("{p}/orm.dds") }},'
        )
    # [r36-trees] The foliage atlas (its albedo BC3 with alpha).
    with open(os.path.join(OUT, ATLAS, "mean.json"), encoding="utf-8") as f:
        mean = json.load(f)["mean_linear"]
    p = f"../../../assets/textures/{ATLAS}"
    rs.append(
        f'    Set {{ name: "{ATLAS}", tile: 1.0, metal: false, mean: [{mean[0]!r}, {mean[1]!r}, {mean[2]!r}], '
        f'albedo: include_bytes!("{p}/albedo.dds"), normal: include_bytes!("{p}/normal.dds"), orm: include_bytes!("{p}/orm.dds") }},'
    )
    rs.append("];")
    with open(TABLE, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(rs) + "\n")


def sheet():
    cell, cols = 132, 8
    rows = (len(SETS) + cols - 1) // cols
    W, H = cols * cell, rows * cell
    ch = [[0.08] * (W * H) for _ in range(3)]
    for n, s in enumerate(SETS):
        p = os.path.join(SRC, s.name, "preview.png")
        if not os.path.exists(p):
            continue
        with open(p, "rb") as f:
            im = ic.decode_png(f.read())
        ox, oy = (n % cols) * cell, (n // cols) * cell
        for y in range(cell - 4):
            for x in range(cell - 4):
                sx, sy = x * im.w // (cell - 4), y * im.h // (cell - 4)
                for c in range(3):
                    ch[c][(oy + y) * W + ox + x] = im.channel(c)[sy * im.w + sx]
    path = os.path.join(SRC, "sheet.png")
    with open(path, "wb") as f:
        f.write(ic.encode_png(ic.Img(W, H, ch)))
    print(path, " ".join(f"{i}:{s.name}" for i, s in enumerate(SETS)))


def main(argv):
    cmd = argv[0] if argv else "all"
    names = set(argv[1:])
    chosen = [s for s in SETS if not names or s.name in names]
    # [r36-trees] The foliage atlas: by name, or with everything.
    atlas = not names or ATLAS in names
    if cmd in ("fetch", "all"):
        lock = load_lock()
        for s in chosen + (LEAF_SOURCES if atlas else []):
            fetch(s, lock)
            print("fetched", s.name, flush=True)
        save_lock(lock)
    if cmd in ("process", "all"):
        jobs = int(os.environ.get("ND_TEXTURE_JOBS", "3"))
        with ProcessPoolExecutor(max_workers=jobs) as ex:
            for s, _ in zip(chosen, ex.map(process, chosen)):
                print("processed", s.name, flush=True)
        if atlas:
            import atlas as at
            mean = at.build(SRC, os.path.join(OUT, ATLAS))
            with open(os.path.join(OUT, ATLAS, "mean.json"), "w", encoding="utf-8", newline="\n") as f:
                json.dump({"mean_linear": [round(m, 4) for m in mean]}, f)
                f.write("\n")
            print("processed", ATLAS, flush=True)
    if cmd in ("all", "table", "process"):
        write_table()
    if cmd == "sheet":
        sheet()


if __name__ == "__main__":
    main(sys.argv[1:])
