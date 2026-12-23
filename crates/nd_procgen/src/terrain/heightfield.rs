//! Height-field meshes: the flat map's ground, the far ground ring, and
//! the landscape's built ground (graded to the roads and lots).

use super::*;
use nd_sim::geom::smoothstep;

/// The ground beyond the drawn square, out to `outer` (past anything in
/// sight): a coarse height field from `height`, coloured like the hills,
/// mud under water. Cells wholly inside `inner` less a cell are left out;
/// the ring overlaps the main terrain by a cell and sits a little lower, so
/// there is never a gap at the seam and the main terrain wins over it.
pub fn build_far_ground(inner: f32, outer: f32, cell: f32, height: &dyn Fn(Vec2) -> f32, wet: &dyn Fn(Vec2) -> bool, palette: &Palette) -> MeshData {
    let n = ((outer * 2.0) / cell).ceil() as usize + 1;
    let at = |i: usize, j: usize| Vec2::new(-outer + i as f32 * cell, -outer + j as f32 * cell);
    // Grid points needed: everything but the middle, less a cell's margin
    // for the normals.
    let hole = inner - cell;
    let skip = |p: Vec2, margin: f32| p.x.abs() < hole - margin && p.y.abs() < hole - margin;
    let mut heights = vec![f32::NAN; n * n];
    for j in 0..n {
        for i in 0..n {
            let p = at(i, j);
            if !skip(p, cell * 1.5) {
                heights[j * n + i] = height(p) - 0.5;
            }
        }
    }
    let mut mesh = MeshData::default();
    let mut index = vec![u32::MAX; n * n];
    let detail = Fbm::<Perlin>::new(91).set_octaves(2);
    let mud = mul(mix(palette.ground, [0.25, 0.22, 0.16], 0.6), 0.7);
    let h = |i: usize, j: usize| {
        let v = heights[j.min(n - 1) * n + i.min(n - 1)];
        if v.is_nan() { 0.0 } else { v }
    };
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            if skip(at(i, j), 0.0) && skip(at(i + 1, j + 1), 0.0) {
                continue;
            }
            let mut corner = |ii: usize, jj: usize, mesh: &mut MeshData| -> u32 {
                let k = jj * n + ii;
                if index[k] != u32::MAX {
                    return index[k];
                }
                let p = at(ii, jj);
                let y = h(ii, jj);
                let v = detail.get([p.x as f64 * 0.004, p.y as f64 * 0.004]) as f32 * 0.5 + 0.5;
                let hill_t = ((y - 12.0) / 120.0).clamp(0.0, 1.0);
                let mut rgb = [0.0f32; 3];
                for c in 0..3 {
                    let f = palette.ground[c] + palette.ground_variation[c] * v;
                    rgb[c] = f * (1.0 - hill_t) + palette.hills[c] * hill_t;
                }
                if wet(p) {
                    rgb = mud;
                }
                let dx = h(ii + 1, jj) - h(ii.saturating_sub(1), jj);
                let dz = h(ii, jj + 1) - h(ii, jj.saturating_sub(1));
                mesh.positions.push([p.x, y, p.y]);
                mesh.normals.push(glam::Vec3::new(-dx, 2.0 * cell, -dz).normalize().to_array());
                mesh.colors.push([rgb[0], rgb[1], rgb[2], 1.0]);
                mesh.uvs.push([p.x, -p.y]);
                index[k] = (mesh.positions.len() - 1) as u32;
                index[k]
            };
            let a = corner(i, j, &mut mesh);
            let b = corner(i + 1, j, &mut mesh);
            let c = corner(i, j + 1, &mut mesh);
            let d = corner(i + 1, j + 1, &mut mesh);
            mesh.indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    mesh
}

/// Height-field mesh with colours from the palette.
pub fn build_terrain(cfg: &TerrainConfig, palette: &Palette) -> MeshData {
    let noise = height_noise(cfg);
    let detail = Fbm::<Perlin>::new(cfg.seed.wrapping_add(99)).set_octaves(3);
    let n = ((cfg.half_size * 2.0) / cfg.cell).ceil() as usize + 1;
    let mut mesh = MeshData::default();
    let mut heights = vec![0.0f32; n * n];

    for j in 0..n {
        for i in 0..n {
            let x = -cfg.half_size + i as f32 * cfg.cell;
            let z = -cfg.half_size + j as f32 * cfg.cell;
            let h = terrain_height(cfg, &noise, x, z);
            heights[j * n + i] = h;
            let v = detail.get([x as f64 * 0.02, z as f64 * 0.02]) as f32 * 0.5 + 0.5;
            let hill_t = (h / cfg.hill_height).clamp(0.0, 1.0);
            let mut c = [0.0f32; 4];
            for k in 0..3 {
                let flat = palette.ground[k] + palette.ground_variation[k] * v;
                c[k] = flat * (1.0 - hill_t) + palette.hills[k] * hill_t;
            }
            c[3] = 1.0;
            mesh.positions.push([x, h, z]);
            mesh.normals.push([0.0, 1.0, 0.0]);
            mesh.colors.push(c);
            mesh.uvs.push([x, -z]);
        }
    }

    // Normals from finite differences.
    for j in 0..n {
        for i in 0..n {
            mesh.normals[j * n + i] = grid_normal(&heights, n, cfg.cell, i, j);
        }
    }
    grid_indices(&mut mesh, 0, n, n);
    mesh
}

/// The ground mesh for a world with a landscape: the built ground (roads
/// cut and filled in, lots levelled) inside the city, natural terrain
/// beyond, sand along the water, mud under it, sulphur at the hot spots.
/// For the flat map use [`build_terrain`]. The renderer draws the same
/// ground in tiles it rebuilds one by one ([`LandscapeTiles`]).
pub fn build_landscape_terrain(world: &World, palette: &Palette, cell: f32) -> MeshData {
    let half = world.landscape.land_half();
    let n = landscape_n(half, cell);
    let colours = LandColours::new(world, palette);
    let spots = ground_spots(world, cell, n);
    let (raw, kept) = landscape_heights(world, &coast::Coast::of(world), cell, n);
    let mut mesh = MeshData::default();
    for j in 0..n {
        for i in 0..n {
            let k = j * n + i;
            let (x, z) = grid_xz(half, cell, i, j);
            let rgb = colours.rgb_on(spots[k], raw[k], grid_normal(&raw, n, cell, i, j)[1]);
            mesh.positions.push([x, kept[k], z]);
            mesh.normals.push(grid_normal(&kept, n, cell, i, j));
            mesh.colors.push([rgb[0], rgb[1], rgb[2], 1.0]);
            mesh.uvs.push([x, -z]);
        }
    }
    grid_indices(&mut mesh, 0, n, n);
    // [p2-look] The strip mines' pits are dug below it.
    crate::holes::cut_holes(&mut mesh, &crate::holes::ground_holes(world));
    mesh
}

/// [r16-ground] The ground as [`build_landscape_terrain`] draws it at
/// `cell`, to set things on (`drawn_ground`).
pub fn drawn_ground(world: &World, cell: f32) -> crate::drawn_ground::DrawnGround {
    let half = world.landscape.land_half();
    let n = landscape_n(half, cell);
    let (raw, kept) = landscape_heights(world, &coast::Coast::of(world), cell, n);
    crate::drawn_ground::DrawnGround::from_grid(world, half, cell, n, raw, kept, crate::holes::HoleSet::new(crate::holes::ground_holes(world)))
}

/// Vertices along a side of the landscape's ground at `cell`.
fn landscape_n(half: f32, cell: f32) -> usize {
    ((half * 2.0) / cell).ceil() as usize + 1
}

/// World x, z of grid vertex (i, j).
fn grid_xz(half: f32, cell: f32, i: usize, j: usize) -> (f32, f32) {
    (-half + i as f32 * cell, -half + j as f32 * cell)
}

/// What a vertex's colour takes from the map alone (fixed for a landscape):
/// the detail noise, the distance to water and how far into a hot spot.
#[derive(Clone, Copy)]
pub(crate) struct GroundSpot {
    pub(crate) v: f32,
    pub(crate) d: f32,
    pub(crate) hot: Option<f32>,
    /// [r25-site] On a real site: what covers the ground here.
    pub(crate) cover: Option<SpotCover>,
    /// [r34-wild] How much of a cliff's bare rock face this is (0..1, by
    /// the natural ground's slope), and how much talus (scree fallen to
    /// the foot of a cliff just uphill).
    pub(crate) rock: f32,
    pub(crate) talus: f32,
}

/// [r34-wild] A cliff's rock and the talus at its foot at `p`, from the
/// natural ground's slope (`nd_sim::landscape::cliffs`): (rock, talus).
pub(crate) fn cliff_spot(land: &nd_sim::Landscape, p: Vec2) -> (f32, f32) {
    use nd_sim::landscape::cliffs::{CLIFF_SLOPE, ROCK_SLOPE};
    if land.is_flat() {
        return (0.0, 0.0);
    }
    let s = land.natural_slope(p);
    let rock = smoothstep(CLIFF_SLOPE * 0.8, ROCK_SLOPE, s);
    let talus = if rock < 0.5 {
        let up = land.uphill(p);
        let above = (1..=3).map(|k| land.natural_slope(p + up * 8.0 * k as f32)).fold(0.0f32, f32::max);
        smoothstep(CLIFF_SLOPE * 0.9, ROCK_SLOPE, above) * (1.0 - rock) * (1.0 - smoothstep(0.2, 0.6, s) * 0.5)
    } else {
        0.0
    };
    (rock, talus)
}

/// [r25-site] A real site's cover at a vertex.
#[derive(Clone, Copy)]
pub(crate) struct SpotCover {
    pub(crate) class: nd_sim::landscape::LandClass,
    /// The next most common cover round the vertex and its share, 0..0.5:
    /// the colours blend across a boundary (the data's 10 m cells would
    /// show as steps).
    pub(crate) other: nd_sim::landscape::LandClass,
    pub(crate) other_share: f32,
    /// Tree cover, 0..1.
    pub(crate) tree: f32,
    /// Which field of a patchwork this is, 0..1 (cropland).
    pub(crate) field: f32,
    /// How much of the tree cover the ground's colour must carry: 0 where
    /// the trees themselves are drawn (the city's land), 1 where they are
    /// not (the land beyond it).
    pub(crate) canopy: f32,
}

impl SpotCover {
    /// The cover at `p` on `land`, if it is a real site with data there.
    pub(crate) fn at(land: &nd_sim::Landscape, p: Vec2, canopy: f32) -> Option<SpotCover> {
        let c = land.site_cover(p)?;
        // The cover at the vertex and at four points round it.
        let mut seen = [c.class; 5];
        for (k, o) in [Vec2::new(7.0, 3.0), Vec2::new(-3.0, 7.0), Vec2::new(-7.0, -3.0), Vec2::new(3.0, -7.0)].into_iter().enumerate() {
            seen[k + 1] = land.site_cover(p + o).map_or(c.class, |s| s.class);
        }
        let count = |x: nd_sim::landscape::LandClass| seen.iter().filter(|s| **s == x).count();
        let class = *seen.iter().max_by_key(|s| (count(**s), (**s == c.class) as u8)).unwrap_or(&c.class);
        let other = seen.iter().copied().filter(|s| *s != class).max_by_key(|s| count(*s)).unwrap_or(class);
        let other_share = if other == class { 0.0 } else { count(other) as f32 / 5.0 };
        // Fields about 90 m across, each one crop.
        let (i, j) = ((p.x / 90.0).floor() as i32, (p.y / 90.0).floor() as i32);
        let field = (crate::hash::hash2_salted(((i as u32 as u64) << 32) | j as u32 as u64, 0xF1E1D, 0x51_7E) >> 40) as f32 / (1u64 << 24) as f32;
        Some(SpotCover { class, other, other_share, tree: c.tree, field, canopy })
    }
}

fn ground_spots(world: &World, cell: f32, n: usize) -> Vec<GroundSpot> {
    let land = &world.landscape;
    let detail = Fbm::<Perlin>::new(land.params.seed as u32 ^ 99).set_octaves(3);
    by_rows(n, |i, j| {
        let (x, z) = grid_xz(land.land_half(), cell, i, j);
        let p = Vec2::new(x, z);
        let v = detail.get([x as f64 * 0.02, z as f64 * 0.02]) as f32 * 0.5 + 0.5;
        let d = land.water_distance(p);
        // [r22-photo] A lobed, patchy crust, not a soft yellow disc: the
        // straight radial fade to 0.7 of the pale sulphur read as a lamp's
        // pool glowing through the haze by day.
        let hot = land.hot_spots.iter().find(|s| s.pos.distance(p) < s.radius).and_then(|s| {
            let q = p - s.pos;
            let a = q.y.atan2(q.x);
            let lobe = 0.78 + 0.16 * (3.0 * a + s.pos.x * 0.37).sin() + 0.08 * (5.0 * a + s.pos.y * 0.21).sin();
            let t = smoothstep(0.0, 0.8, 1.0 - q.length() / (s.radius * lobe));
            (t > 0.0).then_some(t * (0.25 + 0.35 * v))
        });
        let (rock, talus) = if d > 6.0 { cliff_spot(land, p) } else { (0.0, 0.0) };
        GroundSpot { v, d, hot, cover: SpotCover::at(land, p, 0.0), rock, talus }
    })
}

/// `f` at every vertex of an `n` by `n` grid, row by row, the rows shared
/// out over a few threads (each vertex stands alone, so the result is the
/// same however they are shared).
pub(super) fn by_rows<T: Send + Clone>(n: usize, f: impl Fn(usize, usize) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(1, |t| t.get()).clamp(1, 8);
    let rows_per = n.div_ceil(threads);
    let mut parts: Vec<Vec<T>> = Vec::new();
    std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let f = &f;
                s.spawn(move || {
                    let rows = (t * rows_per)..((t + 1) * rows_per).min(n);
                    let mut out = Vec::with_capacity(rows.len() * n);
                    for j in rows {
                        for i in 0..n {
                            out.push(f(i, j));
                        }
                    }
                    out
                })
            })
            .collect();
        parts = handles.into_iter().map(|h| h.join().expect("landscape rows")).collect();
    });
    parts.concat()
}

/// The landscape's colours: ground and hills from the palette, the shore
/// and the hot ground from the climate's row.
pub(crate) struct LandColours {
    ground: [f32; 3],
    variation: [f32; 3],
    hills: [f32; 3],
    sand: [f32; 3],
    mud: [f32; 3],
    sulphur: [f32; 3],
    /// [r25-site] Leaves (a forest seen from afar) and bare earth.
    leaf: [f32; 3],
    dirt: [f32; 3],
    /// [r25-site] "High ground" is measured from here (a real site's low
    /// ground; the sea on a generated map).
    base: f32,
    /// [r34-wild] Arid canyon country: rock faces in banded strata.
    arid: bool,
    /// [r34-wild] Bare rock: the palette's stone towards the hills.
    rock: [f32; 3],
}

/// [r20-scene] (PD11) The open ground and verges where the palette's
/// ground is a grass green: a fifth of the way to grey and a little towards
/// straw, as round 19 toned the parks' lawns (tropical and leafy palettes
/// laid a saturated toy green between the lots: the new city's verges read
/// sRGB ~70, 150, 50). Other grounds (earth, sand, snow) are left alone; the
/// far ground uses the same colours.
fn open_grass(c: [f32; 3]) -> [f32; 3] {
    if !(c[1] > c[0] * 1.15 && c[1] > c[2] * 1.15) {
        return c;
    }
    let lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    mix(mix(c, [lum, lum, lum], 0.22), [lum * 1.22, lum * 1.08, lum * 0.62], 0.1)
}

/// [r27-junctionlook] The open ground's grass as the ground mesh draws it
/// on the flat (mid variation): for banks drawn beside the mesh.
pub(crate) fn open_ground_colour(palette: &Palette) -> [f32; 3] {
    let g = open_grass(palette.ground);
    [0, 1, 2].map(|k| g[k] + palette.ground_variation[k] * 0.5)
}

/// [r43-surf] What the coast is drawn in on this land: its sand, and its
/// water over the shallows and over the deep.
pub fn coast_colors(land: &nd_sim::Landscape, palette: &Palette) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let (shallow, deep) = super::water::water_colors(land, palette);
    (LandColours::for_land(land, palette).sand, shallow, deep)
}

impl LandColours {
    fn new(world: &World, palette: &Palette) -> Self {
        Self::for_land(&world.landscape, palette)
    }

    /// [r25-site] The colours for a landscape: its climate's, with a real
    /// site's base level.
    pub(crate) fn for_land(land: &nd_sim::Landscape, palette: &Palette) -> Self {
        Self { base: land.base_level(), arid: land.is_arid(), ..Self::for_climate(land.params.climate, palette) }
    }

    /// [horizon] The same colours for a climate (the far ground's).
    pub(crate) fn for_climate(climate: nd_sim::Climate, palette: &Palette) -> Self {
        let look = climate::look(climate);
        Self {
            ground: open_grass(palette.ground),
            variation: palette.ground_variation,
            hills: palette.hills,
            sand: look.shore.unwrap_or_else(|| mix(palette.ground, [0.62, 0.56, 0.42], 0.6)),
            mud: mul(mix(palette.ground, [0.25, 0.22, 0.16], 0.6), 0.7),
            sulphur: look.hot_ground,
            leaf: palette.foliage,
            dirt: look.dirt.unwrap_or_else(|| mix(palette.ground, [0.25, 0.22, 0.16], 0.5)),
            base: 0.0,
            arid: climate == nd_sim::Climate::Desert,
            rock: mix(palette.stone, palette.hills, 0.35),
        }
    }

    /// [r25-site] Open ground `flat` under a real site's cover: fields in a
    /// patchwork of crop, straw and ploughed earth, bare ground as earth
    /// and sand, wetland dark and soaked, snow white, a real town's ground
    /// worn and empty; under trees the darker forest floor (and, where the
    /// trees are not drawn, the canopy's own green).
    fn covered(&self, flat: [f32; 3], c: SpotCover, v: f32) -> [f32; 3] {
        use nd_sim::landscape::LandClass as L;
        let lum = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let l = lum(flat).max(0.004);
        let straw = [l * 2.3, l * 1.9, l * 0.75];
        // Dry earth: the climate's bare earth, a little of its sand in it.
        let earth = mix(self.dirt, self.sand, 0.18 + 0.12 * v);
        let of = |class: L| match class {
            L::Grass | L::Unknown => flat,
            L::Trees => mul(flat, 0.86),
            L::Shrub => mix(flat, mix(straw, self.dirt, 0.5), 0.45),
            L::Crops => {
                if c.field < 0.4 {
                    mix(flat, [l * 0.9, l * 1.55, l * 0.55], 0.6)
                } else if c.field < 0.75 {
                    mix(flat, straw, 0.7)
                } else {
                    mix(flat, self.dirt, 0.75)
                }
            }
            // A real town's ground: empty, a little worn.
            L::BuiltUp => mix(flat, earth, 0.3),
            L::Bare => mix(earth, flat, 0.2),
            L::Snow => crate::climate::SNOW,
            L::Wetland => mix(mul(flat, 0.8), self.mud, 0.45),
            L::Mangrove => mix(mul(flat, 0.6), self.mud, 0.3),
            L::Moss => mix(flat, [l * 1.1, l * 1.25, l * 0.6], 0.5),
            // The dry bed of water the game does not keep: damp earth.
            L::Water => mix(mix(flat, self.mud, 0.5), earth, 0.3),
        };
        let rgb = mix(of(c.class), of(c.other), c.other_share);
        // Under trees the floor is darker; from afar the canopy shows.
        let shade = mul(rgb, 1.0 - 0.22 * c.tree);
        mix(shade, mul(self.leaf, 0.55 + 0.25 * v), (c.canopy * c.tree * 0.9).clamp(0.0, 1.0))
    }

    /// [r34-wild] A cliff's face and the talus below it over `flat`: in
    /// arid country the rock is banded by height (strata of red, buff and
    /// pale sandstone over darker shale, [`STRATA_BAND`] each), elsewhere a
    /// mottled grey granite; the talus is the same rock broken pale and
    /// mixed with the ground. Gritty, not bright: the night still carries
    /// the glow.
    ///
    /// [`STRATA_BAND`]: nd_sim::landscape::cliffs::STRATA_BAND
    fn cliff_rgb(&self, flat: [f32; 3], s: GroundSpot, h: f32) -> [f32; 3] {
        let face = if self.arid {
            const STRATA: [[f32; 3]; 5] = [[0.42, 0.22, 0.13], [0.55, 0.38, 0.24], [0.62, 0.52, 0.38], [0.36, 0.27, 0.22], [0.50, 0.30, 0.18]];
            let band = nd_sim::landscape::cliffs::STRATA_BAND * 0.5;
            let u = (h - self.base) / band + s.v * 0.35;
            let k = u.floor() as i64;
            let pick = |k: i64| STRATA[(crate::hash::hash2(k as u64, 0x57A7A) % STRATA.len() as u64) as usize];
            let f = u - u.floor();
            // A hard line between beds, a little softened.
            let c = mix(pick(k), pick(k + 1), smoothstep(0.88, 1.0, f));
            mul(mix(c, self.rock, 0.25), 0.85 + 0.3 * s.v)
        } else {
            // Granite: exfoliation sheets a few metres apart, faintly
            // banded, mottled by the noise; darker than the bare ground.
            let sheet = 0.93 + 0.07 * ((h - self.base) / 7.0 + s.v * 2.0).sin();
            mul(self.rock, (0.58 + 0.34 * s.v) * sheet)
        };
        let scree = mix(mul(face, 1.12), flat, 0.35 + 0.2 * s.v);
        let out = mix(flat, scree, s.talus.clamp(0.0, 1.0) * 0.85);
        mix(out, face, s.rock.clamp(0.0, 1.0))
    }

    /// A vertex's colour at height `h` (the graded ground's, before it is
    /// held under the streets): hills up high, sand along the water, mud
    /// under it, sulphur at the hot spots.
    pub(crate) fn rgb(&self, s: GroundSpot, h: f32) -> [f32; 3] {
        self.rgb_on(s, h, 1.0)
    }

    /// [`rgb`](Self::rgb) on ground whose normal points `up` (its y).
    pub(crate) fn rgb_on(&self, s: GroundSpot, h: f32, up: f32) -> [f32; 3] {
        // [r25-site] Where the cover is known the hills' tint is halved
        // (the data says what grows on a slope).
        let hill_t = ((h - self.base - 12.0) / 120.0).clamp(0.0, 1.0) * if s.cover.is_some() { 0.5 } else { 1.0 };
        let mut flat = [0.0f32; 3];
        for k in 0..3 {
            let f = self.ground[k] + self.variation[k] * s.v;
            flat[k] = f * (1.0 - hill_t) + self.hills[k] * hill_t;
        }
        if let Some(c) = s.cover {
            flat = self.covered(flat, c, s.v);
        }
        if s.rock > 0.0 || s.talus > 0.0 {
            // The rock face only where the drawn ground is itself steep: a
            // pad or a street graded level across a natural cliff keeps
            // its ground colour (the natural slope under it said rock).
            let face = s.rock * (1.0 - smoothstep(0.82, 0.94, up));
            flat = self.cliff_rgb(flat, GroundSpot { rock: face, ..s }, h);
        }
        let rgb = if s.d < 0.0 {
            self.mud
        } else if s.d < 14.0 {
            // [r15-water] The wet band: low ground right by the water is
            // darker, soaked by the lap of the water.
            let wet = (1.0 - smoothstep(0.25, 1.1, h)) * (1.0 - smoothstep(3.0, 11.0, s.d));
            // [r19-flagsR] (FL9) Sand only low by the water: a bank cut
            // steep by a road or a lot (metres up, within 14 m of the
            // water) was drawn as a mound of sand beside a marina.
            // Nor on a steep bank (a cut down to a lower lot or the water).
            let steep = 1.0 - smoothstep(0.75, 0.92, up);
            let high = smoothstep(2.5, 5.0, h - nd_sim::landscape::WATER_LEVEL).max(steep);
            mul(mix(self.sand, flat, (s.d / 14.0).max(high)), 1.0 - 0.42 * wet)
        } else {
            flat
        };
        match s.hot {
            Some(t) => mix(rgb, self.sulphur, t),
            None => rgb,
        }
    }
}

/// The graded ground's height at every vertex (a hair under it, so road
/// and lot meshes win), and the same held under the streets.
///
/// [r43-surf] Outside the shoreline the drawn beach and sea floor
/// (`coast`): the ground there is raised to them, never lowered.
fn landscape_heights(world: &World, coast: &coast::Coast, cell: f32, n: usize) -> (Vec<f32>, Vec<f32>) {
    let raw = by_rows(n, |i, j| {
        let (x, z) = grid_xz(world.landscape.land_half(), cell, i, j);
        let p = Vec2::new(x, z);
        let h = world.ground_height(p);
        coast.floor(p).map_or(h, |f| h.max(f)) - 0.08
    });
    let mut kept = raw.clone();
    keep_under_streets(world, cell, n, &mut kept);
    (raw, kept)
}

/// The normal at grid vertex (i, j) of an `n` by `n` height field, from
/// central differences (one-sided at the edges).
fn grid_normal(heights: &[f32], n: usize, cell: f32, i: usize, j: usize) -> [f32; 3] {
    let h = |ii: isize, jj: isize| heights[(jj.clamp(0, n as isize - 1) as usize) * n + ii.clamp(0, n as isize - 1) as usize];
    let dx = h(i as isize + 1, j as isize) - h(i as isize - 1, j as isize);
    let dz = h(i as isize, j as isize + 1) - h(i as isize, j as isize - 1);
    glam::Vec3::new(-dx, 2.0 * cell, -dz).normalize().to_array()
}

/// Two triangles per cell of a `w` by `h` grid of vertices starting at
/// `base`, row by row.
fn grid_indices(mesh: &mut MeshData, base: u32, w: usize, h: usize) {
    for j in 0..h - 1 {
        for i in 0..w - 1 {
            let a = base + (j * w + i) as u32;
            let b = a + 1;
            let c = a + w as u32;
            let d = c + 1;
            mesh.indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
}

/// The landscape's ground in square tiles of [`LandscapeTiles::TILE`]
/// cells, for the renderer: what depends on the map alone (each vertex's
/// noise, distance to water and hot ground) is worked out once, and after
/// a road or lot edit [`LandscapeTiles::update`] re-reads only the graded
/// heights and rebuilds the tiles whose vertices (or their neighbours, for
/// the normals) moved. Together the tiles hold exactly the triangles of
/// [`build_landscape_terrain`] at the same cell.
pub struct LandscapeTiles {
    /// [r4-tiles] Half the side of the ground drawn: the land's.
    half: f32,
    cell: f32,
    n: usize,
    per_side: usize,
    colours: LandColours,
    spots: Vec<GroundSpot>,
    raw: Vec<f32>,
    kept: Vec<f32>,
    /// [p2-look] The holes cut through the ground (`holes::ground_holes`).
    holes: crate::holes::HoleSet,
    meshes: Vec<MeshData>,
    /// [r43-surf] The beaches the ground was drawn with.
    coast: coast::Coast,
}

impl LandscapeTiles {
    /// Cells along a tile's side: 128 m at the renderer's 8 m cell.
    pub const TILE: usize = 16;

    pub fn new(world: &World, palette: &Palette, cell: f32) -> Self {
        let half = world.landscape.land_half();
        let n = landscape_n(half, cell);
        let per_side = (n - 1).div_ceil(Self::TILE);
        let coast = coast::Coast::of(world);
        let (raw, kept) = landscape_heights(world, &coast, cell, n);
        let holes = crate::holes::HoleSet::new(crate::holes::ground_holes(world));
        let mut t = Self { coast, half, cell, n, per_side, colours: LandColours::new(world, palette), spots: ground_spots(world, cell, n), raw, kept, holes, meshes: Vec::new() };
        let all: Vec<usize> = (0..per_side * per_side).collect();
        t.meshes = t.build_tiles(&all);
        t
    }

    /// [r16-speed] `build_tile` for each of `tiles`, on up to 8 threads
    /// (the same meshes, in the same order): a load drew 841 tiles one by
    /// one on the frame.
    fn build_tiles(&self, tiles: &[usize]) -> Vec<MeshData> {
        let threads = std::thread::available_parallelism().map_or(1, |t| t.get()).clamp(1, 8);
        if tiles.len() < 16 || threads == 1 {
            return tiles.iter().map(|&k| self.build_tile(k)).collect();
        }
        let per = tiles.len().div_ceil(threads);
        std::thread::scope(|s| {
            let parts: Vec<_> = tiles.chunks(per).map(|c| s.spawn(move || c.iter().map(|&k| self.build_tile(k)).collect::<Vec<_>>())).collect();
            parts.into_iter().flat_map(|h| h.join().expect("landscape tiles")).collect()
        })
    }

    /// Re-read the graded ground and rebuild the tiles it changed; returns
    /// their indices (ascending).
    pub fn update(&mut self, world: &World) -> Vec<usize> {
        self.coast.update(world);
        let (raw, kept) = landscape_heights(world, &self.coast, self.cell, self.n);
        let mut dirty = vec![false; self.meshes.len()];
        let n = self.n;
        for k in 0..n * n {
            if raw[k].to_bits() == self.raw[k].to_bits() && kept[k].to_bits() == self.kept[k].to_bits() {
                continue;
            }
            // The tiles holding the vertex or one of its four neighbours
            // (whose normals read it): vertex u is in tiles
            // (u - 1) / TILE ..= u / TILE.
            let (i, j) = (k % n, k / n);
            let tiles = |v: usize| (v.saturating_sub(2) / Self::TILE).min(self.per_side - 1)..=((v + 1).min(n - 1) / Self::TILE).min(self.per_side - 1);
            for tj in tiles(j) {
                for ti in tiles(i) {
                    dirty[tj * self.per_side + ti] = true;
                }
            }
        }
        // [p2-look] A pit dug, grown or filled in: the tiles under it.
        // [r15-hillside] Only the holes that changed (every hillside lot is
        // one or more).
        let holes = crate::holes::ground_holes(world);
        if holes != self.holes.holes {
            let tile_of = |v: f32| (((v + self.half) / self.cell).floor().max(0.0) as usize / Self::TILE).min(self.per_side - 1);
            let key = |h: &Vec<Vec2>| h.iter().flat_map(|p| [p.x.to_bits(), p.y.to_bits()]).collect::<Vec<u32>>();
            let old: std::collections::HashSet<Vec<u32>> = self.holes.holes.iter().map(key).collect();
            let new: std::collections::HashSet<Vec<u32>> = holes.iter().map(key).collect();
            for hole in self.holes.holes.iter().filter(|h| !new.contains(&key(h))).chain(holes.iter().filter(|h| !old.contains(&key(h)))) {
                let (lo, hi) = hole.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
                for tj in tile_of(lo.y)..=tile_of(hi.y) {
                    for ti in tile_of(lo.x)..=tile_of(hi.x) {
                        dirty[tj * self.per_side + ti] = true;
                    }
                }
            }
            self.holes = crate::holes::HoleSet::new(holes);
        }
        self.raw = raw;
        self.kept = kept;
        let changed: Vec<usize> = (0..dirty.len()).filter(|&t| dirty[t]).collect();
        for (&t, m) in changed.iter().zip(self.build_tiles(&changed)) {
            self.meshes[t] = m;
        }
        changed
    }

    /// [r16-ground] The ground as these tiles draw it, to set things on.
    pub fn drawn(&self, world: &World) -> crate::drawn_ground::DrawnGround {
        crate::drawn_ground::DrawnGround::from_grid(world, self.half, self.cell, self.n, self.raw.clone(), self.kept.clone(), self.holes.clone())
    }

    /// [r43-surf] Is the ground cut out at `p`, for a quay, a bank, a lot?
    pub fn is_cut(&self, p: Vec2) -> bool {
        self.holes.contains(p)
    }

    /// [r43-surf] The coast these tiles are drawn with.
    pub fn coast(&self) -> &coast::Coast {
        &self.coast
    }

    /// How many tiles there are (some may be empty).
    pub fn len(&self) -> usize {
        self.meshes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.meshes.is_empty()
    }

    pub fn mesh(&self, tile: usize) -> &MeshData {
        &self.meshes[tile]
    }

    /// The vertex range of a tile, inclusive: its cells and the shared edge.
    fn range(&self, tile: usize) -> ((usize, usize), (usize, usize)) {
        let (ti, tj) = (tile % self.per_side, tile / self.per_side);
        let i0 = ti * Self::TILE;
        let j0 = tj * Self::TILE;
        ((i0, (i0 + Self::TILE).min(self.n - 1)), (j0, (j0 + Self::TILE).min(self.n - 1)))
    }

    fn build_tile(&self, tile: usize) -> MeshData {
        let ((i0, i1), (j0, j1)) = self.range(tile);
        let (n, cell) = (self.n, self.cell);
        let mut mesh = MeshData::default();
        for j in j0..=j1 {
            for i in i0..=i1 {
                let k = j * n + i;
                let (x, z) = grid_xz(self.half, cell, i, j);
                let rgb = self.colours.rgb_on(self.spots[k], self.raw[k], grid_normal(&self.raw, n, cell, i, j)[1]);
                mesh.positions.push([x, self.kept[k], z]);
                mesh.normals.push(grid_normal(&self.kept, n, cell, i, j));
                mesh.colors.push([rgb[0], rgb[1], rgb[2], 1.0]);
                mesh.uvs.push([x, -z]);
            }
        }
        grid_indices(&mut mesh, 0, i1 - i0 + 1, j1 - j0 + 1);
        crate::holes::cut_hole_set(&mut mesh, &self.holes);
        mesh
    }
}

/// Lower the terrain mesh's vertices round every street on the ground so no
/// triangle rises over its carriageway. The mesh is coarser than the built
/// ground (`cell` against `GROUND_CELL`) and runs straight from vertex to
/// vertex, so a vertex on a cutting's side slope, a lot's pad or the far
/// side of a junction a few metres off the kerb drew a sheet of earth over
/// the lanes beside it on any slope. Each vertex near enough for one of its
/// triangles to reach the carriageway is held to the height of the way
/// beside it (as if the road ran on sideways at its own height), a hair
/// under: a triangle whose corners are all under that surface is under it
/// everywhere between. Sunken roads between retaining walls, tunnels and
/// decks are left alone: their walls and portals meet the ground as built.
fn keep_under_streets(world: &World, cell: f32, n: usize, heights: &mut [f32]) {
    let half = world.landscape.land_half();
    let roads = &world.roads;
    let index = |v: f32| (((v + half) / cell).floor().max(0.0) as usize).min(n - 1);
    for (sid, s) in roads.alive_segments() {
        let Some(r) = street_hold_reach(world, sid, s, cell) else { continue };
        let (a, b) = roads.segment_points(sid);
        let (lo, hi) = (a.min(b) - Vec2::splat(r), a.max(b) + Vec2::splat(r));
        for j in index(lo.y)..=(index(hi.y) + 1).min(n - 1) {
            for i in index(lo.x)..=(index(hi.x) + 1).min(n - 1) {
                let p = Vec2::new(-half + i as f32 * cell, -half + j as f32 * cell);
                let (t, q) = nd_sim::roads::project_on_segment(p, a, b);
                if q.distance(p) > r {
                    continue;
                }
                let k = j * n + i;
                heights[k] = heights[k].min(street_hold_height(world, sid, a.distance(b), t, cell));
            }
        }
    }
}

/// [r27-junctionlook] The height a ground vertex projecting onto street
/// `sid` (`len` long) at `t` is held under: the street's lowest within a
/// cell's diagonal along it, 8 cm down. Held at the street's height at `t`
/// alone, a vertex up the slope of a steep street stood over the asphalt
/// lower down the cell, and the grass came through the road between.
pub(crate) fn street_hold_height(world: &World, sid: nd_sim::roads::SegmentId, len: f32, t: f32, cell: f32) -> f32 {
    let mode = PROBE_STREET_HOLD_MODE.load(std::sync::atomic::Ordering::Relaxed);
    if mode == 1 {
        return world.road_height(sid, t) - 0.08;
    }
    let d = cell * std::f32::consts::SQRT_2 / len.max(1e-3);
    if mode == 2 {
        return [t, (t - d).max(0.0), (t + d).min(1.0), (t - d * 0.5).max(0.0), (t + d * 0.5).min(1.0)].iter().map(|&u| world.road_height(sid, u)).fold(f32::MAX, f32::min) - 0.08;
    }
    let r = world.road_height(sid, t);
    let (lo, hi) = ((t - d).max(0.0), (t + d).min(1.0));
    let grade = if hi > lo { (world.road_height(sid, hi) - world.road_height(sid, lo)) / (hi - lo) } else { 0.0 };
    let sag = [lo, (t - d * 0.5).max(0.0), (t + d * 0.5).min(1.0), hi].iter().map(|&u| world.road_height(sid, u) - (r + grade * (u - t))).fold(0.0f32, f32::min);
    r + sag - 0.08
}

/// [r27-junctionlook] For probes comparing with the ground before r27
/// (`junction_look_probe`): hold the ground at the street's height abreast
/// only, as before. Never set by the game.
#[doc(hidden)]
pub static PROBE_STREET_HOLD_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// How far from its centre line the street `sid` holds the ground mesh's
/// vertices down to its own height (`keep_under_streets`), or `None` when
/// it does not (decks, tunnels, sunken ways, rail, paths, benches).
pub(crate) fn street_hold_reach(world: &World, sid: nd_sim::roads::SegmentId, s: &nd_sim::Segment, cell: f32) -> Option<f32> {
    let roads = &world.roads;
    if s.bridge || s.viaduct || s.tunnel || roads.node(s.a).level < 0.0 || roads.node(s.b).level < 0.0 || s.is_rail() {
        return None;
    }
    // [r4-hillside] A way in a bench on a hillside is cut out of the
    // ground mesh instead (`holes::bench_holes`): its 8 m cells held
    // down to the way dug a trench into the hill beside it, and the odd
    // vertex caught at its edge fanned the slope into zig-zags.
    let hold = nd_sim::landscape::earthwork_hold(&world.landscape, roads, &world.road_z, &world.road_inner, sid);
    if hold == Some(nd_sim::landscape::Hold::Bench) || !s.is_street() {
        return None;
    }
    // A vertex reaches a point at most a cell's diagonal from it.
    // [r19-fix3] (Harvey's flag 20) Out to the back of the pavements, not
    // only the carriageway: a street in a shallow cutting (Lotus Way on his
    // new city, a metre or two under the slope beside it) had the grass of
    // the bank drawn over both pavements up to the kerb, and looked sunk
    // into the ground.
    Some(match hold {
        Some(h) => nd_sim::landscape::held_band(s, h).1,
        None => s.corridor_half_width() + cell * std::f32::consts::SQRT_2,
    })
}

#[cfg(test)]
mod tile_tests {
    use super::*;
    use nd_sim::roads::RoadKind;
    use nd_sim::{Gesture, WorldConfig};

    fn world() -> World {
        let mut w = World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams { relief: 0.8, ..nd_sim::landscape::LandscapeParams::default() }, ..WorldConfig::default() });
        w.economy.treasury = 1.0e9;
        w.add_gesture(Gesture::Road { points: vec![Vec2::new(-300.0, -200.0), Vec2::new(250.0, -150.0)], lanes_fwd: 2, lanes_bwd: 2, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
        w.implement();
        w
    }

    /// [r19-fix3] (flag 20) The drawn ground never rises over a street's
    /// pavements (it was held down over the carriageway only, and the bank
    /// of a shallow cutting covered the pavements up to the kerb).
    #[test]
    fn the_ground_mesh_stays_under_the_pavements() {
        let mut w = World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams { relief: 1.0, ..nd_sim::landscape::LandscapeParams::default() }, ..WorldConfig::default() });
        w.economy.treasury = 1.0e9;
        // Across the hills, so somewhere it runs in a cutting.
        w.add_gesture(Gesture::Road { points: vec![Vec2::new(-600.0, 300.0), Vec2::new(600.0, 420.0)], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
        w.implement();
        let probe = crate::lot_ground::TerrainProbe::new(&w);
        let mut worst = (f32::MIN, Vec2::ZERO);
        for (sid, s) in w.roads.alive_segments() {
            if street_hold_reach(&w, sid, s, crate::lot_ground::LAND_CELL).is_none() {
                continue;
            }
            let (a, b) = w.roads.segment_points(sid);
            let d = (b - a).normalize_or_zero();
            let side = Vec2::new(-d.y, d.x);
            for k in 1..20 {
                let t = k as f32 / 20.0;
                for sgn in [-1.0f32, 1.0] {
                    let p = a.lerp(b, t) + side * sgn * (s.half_width() + nd_sim::zoning::SIDEWALK * 0.8);
                    // On the drawn landscape, not a road out of town.
                    if p.abs().max_element() > 700.0 {
                        continue;
                    }
                    let over = probe.height(p) - w.road_height(sid, t);
                    if over > worst.0 {
                        worst = (over, p);
                    }
                }
            }
        }
        assert!(worst.0 < 0.12, "the ground over a pavement by {:.2} m at {}", worst.0, worst.1);
    }

    /// The tiles hold the whole mesh's triangles, and after an edit the
    /// tiles `update` rebuilt (and only those) differ, matching tiles built
    /// afresh.
    #[test]
    fn tiles_match_the_whole_mesh_and_follow_an_edit() {
        let pal = Palette::default();
        let mut w = world();
        let mut tiles = LandscapeTiles::new(&w, &pal, 8.0);
        let whole = build_landscape_terrain(&w, &pal, 8.0);
        let tris = |m: &MeshData| {
            let mut v: Vec<[u32; 36]> = m
                .indices
                .chunks_exact(3)
                .map(|t| {
                    let mut out = [0u32; 36];
                    for (c, &i) in t.iter().enumerate() {
                        let i = i as usize;
                        let a = [m.positions[i].as_slice(), m.normals[i].as_slice(), m.colors[i].as_slice(), m.uvs[i].as_slice()].concat();
                        for (k, x) in a.iter().enumerate() {
                            out[c * 12 + k] = x.to_bits();
                        }
                    }
                    out
                })
                .collect();
            v.sort();
            v
        };
        let mut union = MeshData::default();
        for t in 0..tiles.len() {
            union.append(tiles.mesh(t));
        }
        assert_eq!(tris(&union), tris(&whole));
        assert!(tiles.update(&w).is_empty(), "nothing changed");
        let before: Vec<MeshData> = (0..tiles.len()).map(|t| tiles.mesh(t).clone()).collect();
        w.add_gesture(Gesture::Road { points: vec![Vec2::new(100.0, 200.0), Vec2::new(180.0, 330.0)], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
        w.implement();
        let changed = tiles.update(&w);
        let fresh = LandscapeTiles::new(&w, &pal, 8.0);
        assert!(!changed.is_empty() && changed.len() < tiles.len() / 4, "{} of {} tiles rebuilt", changed.len(), tiles.len());
        for t in 0..tiles.len() {
            assert!(*tiles.mesh(t) == *fresh.mesh(t), "tile {t} is stale");
            if !changed.contains(&t) {
                assert!(*tiles.mesh(t) == before[t]);
            }
        }
    }

    /// Timings for the review (§4.1, #19): the whole landscape and water
    /// sheet, against the tiles' update, after one road is added to a
    /// generated city.
    /// `cargo test --profile fast -p nd_procgen landscape_rebuild_timing -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn landscape_rebuild_timing() {
        use std::time::Instant;
        let pal = Palette::default();
        let (mut w, _, _) = crate::citygen::generate_world(crate::citygen::CityPreset::CoastalRiver, 1);
        let mut tiles = LandscapeTiles::new(&w, &pal, 8.0);
        let c = w.lots.values().map(|l| l.center).fold(Vec2::ZERO, |a, p| a + p) / w.lots.len().max(1) as f32;
        w.economy.treasury = 1.0e9;
        w.add_gesture(Gesture::Road { points: vec![c + Vec2::new(-60.0, 40.0), c + Vec2::new(70.0, 90.0)], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
        w.implement();
        let t0 = Instant::now();
        let whole = build_landscape_terrain(&w, &pal, 8.0);
        let t1 = Instant::now();
        let water = crate::terrain::build_water(&w, &pal);
        let t2 = Instant::now();
        let changed = tiles.update(&w);
        let t3 = Instant::now();
        let fresh = LandscapeTiles::new(&w, &pal, 8.0);
        let t4 = Instant::now();
        let rebuilt: usize = changed.iter().map(|&t| tiles.mesh(t).indices.len() / 3).sum();
        eprintln!(
            "whole landscape {:.1} ms ({} tris), water sheet {:.1} ms ({} tris); tiles update {:.1} ms ({} of {} tiles, {} tris rebuilt); tiles from scratch {:.1} ms",
            (t1 - t0).as_secs_f64() * 1e3,
            whole.indices.len() / 3,
            (t2 - t1).as_secs_f64() * 1e3,
            water.indices.len() / 3,
            (t3 - t2).as_secs_f64() * 1e3,
            changed.len(),
            tiles.len(),
            rebuilt,
            (t4 - t3).as_secs_f64() * 1e3
        );
        let t5 = Instant::now();
        let n = landscape_n(LAND_HALF, 8.0);
        let mut raw = Vec::with_capacity(n * n);
        for j in 0..n {
            for i in 0..n {
                let (x, z) = grid_xz(LAND_HALF, 8.0, i, j);
                raw.push(w.ground_height(Vec2::new(x, z)) - 0.08);
            }
        }
        let t6 = Instant::now();
        keep_under_streets(&w, 8.0, n, &mut raw);
        let t7 = Instant::now();
        eprintln!("of which ground heights {:.1} ms, held under the streets {:.1} ms", (t6 - t5).as_secs_f64() * 1e3, (t7 - t6).as_secs_f64() * 1e3);
        for t in 0..tiles.len() {
            assert!(*tiles.mesh(t) == *fresh.mesh(t));
        }
    }
}
