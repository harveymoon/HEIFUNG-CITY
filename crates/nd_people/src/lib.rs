//! [r45-people] What the game's people are put together from: skin that
//! shows, clothes, hair, eyes and shoes, made by `tools/people/people.py`
//! out of MakeHuman's public-domain body data into `assets/people/` and
//! embedded in the exe here. This crate only reads the files;
//! `nd_procgen::person` mixes bodies, dresses and poses them.
//!
//! **Corner bodies.** Everyone is a mix of the source's own shapes
//! ([`corner`]): woman or man, baby, child, grown-up, old, thin or heavy,
//! slight or strong, three kinds of face. A [`Part`] knows its shape on each
//! of them, so clothes fit whoever is mixed.
//!
//! **Space.** Meters as the source has them: +Y up, the face toward +Z, the
//! left hand on the +X side, the ground wherever the body's soles are
//! ([`Body::points`], `SOLE`). `nd_procgen` turns it to the game's axes.
//!
//! **`<part>.ndp`** (little-endian): `NDP1`; u32 positions P, vertices V,
//! directions K, corners C; for the levels far, near, closest: u32 positions,
//! vertices and faces of that level (each level's are the first so many of
//! the next one's); f32 scale and i16 x 3 x P the mean shape; K times: u8 1
//! or 2 bytes, then i8 or i16 x 3 x P a direction (full scale is 1); f32 x K
//! x C how much of each direction every corner body has; u8 x 4 x P bones
//! and u8 x 4 x P weights (of 255); 4 x f32 the texture coordinates' origin
//! and step; u16 x V the position of each vertex; u16 x 2 x V texture
//! coordinates; u8 x V band (which cloth of the part, [`INSIDE`] for what is
//! turned in); then per level: u16 x 3 faces, u8 per position how open to
//! the sky it is, u8 its tone (a head: how much it is scalp; cloth: how far
//! from its border, all of 5 cm or more; hair: how much of it is there), i8 x
//! 3 (of 64) what its faces' own normal lacks; last u32 sliders, each two ends: u32
//! count, f32 scale, u16 positions, i8 x 3 (of 127) offsets.
//!
//! **`body.ndb`**: `NDB1`; u32 corners, bones, points, sliders; per corner
//! f32 x 3 the bones' joints and the points; the sliders' names (u8 length,
//! text).

use std::sync::OnceLock;

/// Bones, in the files' order. `L` is the person's left.
pub mod bone {
    pub const PELVIS: usize = 0;
    pub const SPINE: usize = 1;
    pub const CHEST: usize = 2;
    pub const NECK: usize = 3;
    pub const HEAD: usize = 4;
    /// The first bone of each side; the ones below count from it.
    pub const SIDE: [usize; 2] = [5, 17];
    pub const CLAVICLE: usize = 0;
    pub const UPPER_ARM: usize = 1;
    pub const FOREARM: usize = 2;
    /// The forearm's lower half, which turns with the hand.
    pub const TWIST: usize = 3;
    pub const HAND: usize = 4;
    pub const FINGERS: usize = 5;
    pub const TIPS: usize = 6;
    pub const THUMB: usize = 7;
    pub const THIGH: usize = 8;
    pub const SHIN: usize = 9;
    pub const FOOT: usize = 10;
    pub const TOES: usize = 11;
}
pub const BONES: usize = 29;
/// Each bone's parent (the pelvis its own).
pub const PARENT: [usize; BONES] = [0, 0, 1, 2, 3, 2, 5, 6, 7, 8, 9, 10, 9, 0, 13, 14, 15, 2, 17, 18, 19, 20, 21, 22, 21, 0, 25, 26, 27];

/// Points kept beside the joints, in the files' order.
pub mod point {
    pub const CROWN: usize = 0;
    /// The ground under the soles.
    pub const SOLE: usize = 1;
    pub const EYE: [usize; 2] = [2, 3];
    /// The first point of each side; the ones below count from it.
    pub const SIDE: [usize; 2] = [4, 9];
    pub const FINGERTIP: usize = 0;
    /// The middle of what a closed hand holds.
    pub const PALM: usize = 1;
    pub const KNUCKLE: usize = 2;
    pub const TOETIP: usize = 3;
    pub const HEEL: usize = 4;
}
pub const POINTS: usize = 14;

/// The band of what only shows from close by: a hem's inside, a mouth's. The
/// wrong side of a trim is this and the trim's own band.
pub const INSIDE: u8 = 9;
/// The band of a head that lies well under any head of hair: only drawn where
/// there is none.
pub const SCALP: u8 = 1;

/// Levels of detail, as the files order them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Level {
    Far = 0,
    Near = 1,
    Closest = 2,
}

/// Which row of the corner tables a body is (row 0 is the reference the
/// parts were drawn on; nobody is mixed from it).
pub mod corner {
    pub const COUNT: usize = 53;
    /// The ages the source has shapes for, in years.
    pub const AGES: [f32; 4] = [1.0, 10.0, 25.0, 90.0];
    /// The three kinds of face, in the source's order.
    pub const KINDS: usize = 3;

    pub fn average(man: bool, age: usize) -> usize {
        1 + man as usize * 4 + age
    }
    pub fn kind(man: bool, age: usize, kind: usize) -> usize {
        9 + (man as usize * 4 + age) * KINDS + kind
    }
    /// Thin or heavy; a baby has none.
    pub fn weight(man: bool, age: usize, heavy: bool) -> Option<usize> {
        (age >= 1).then(|| 33 + (man as usize * 3 + age - 1) * 2 + heavy as usize)
    }
    /// Slight or strong; only the grown.
    pub fn muscle(man: bool, age: usize, strong: bool) -> Option<usize> {
        (age >= 2).then(|| 45 + (man as usize * 2 + age - 2) * 2 + strong as usize)
    }
}

/// One of a part's shape directions.
#[derive(Debug)]
pub enum Direction {
    Fine(Vec<[i16; 3]>),
    Coarse(Vec<[i8; 3]>),
}

/// One end of a face slider: the positions it moves, and how far.
#[derive(Debug, Default)]
pub struct End {
    pub at: Vec<u16>,
    pub by: Vec<[f32; 3]>,
}

/// A level of a part.
#[derive(Debug)]
pub struct Faces {
    /// Its positions and vertices are the part's first so many.
    pub positions: usize,
    pub vertices: usize,
    pub indices: Vec<u16>,
    /// How open to the sky each position is, of 255.
    pub sky: Vec<u8>,
    /// Of 255. A head: how much it is scalp; cloth: how far from its border
    /// (all of 5 cm or more); hair: how much of it is there.
    pub tone: Vec<u8>,
    /// What the faces' own normals lack.
    pub lift: Vec<[f32; 3]>,
}

/// A piece of a person.
#[derive(Debug)]
pub struct Part {
    pub name: &'static str,
    pub mean: Vec<[f32; 3]>,
    pub directions: Vec<Direction>,
    /// Corner by corner, an amount for each direction.
    pub amounts: Vec<Vec<f32>>,
    pub bones: Vec<[u8; 4]>,
    pub weights: Vec<[u8; 4]>,
    /// The position of each vertex.
    pub at: Vec<u16>,
    pub uv: Vec<[f32; 2]>,
    pub band: Vec<u8>,
    pub levels: [Faces; 3],
    pub sliders: Vec<[End; 2]>,
}

/// The corner bodies a mix has a share of (a dozen of them), and how much.
pub fn shares(mix: &[f32; corner::COUNT]) -> impl Iterator<Item = (usize, f32)> + '_ {
    mix.iter().copied().enumerate().filter(|(_, w)| *w != 0.0)
}

impl Part {
    /// The first `n` positions on a mix of the corner bodies with a face's
    /// sliders (-1 to 1, in [`Body::sliders`]' order).
    pub fn shape(&self, mix: &[f32; corner::COUNT], face: &[f32], n: usize) -> Vec<[f32; 3]> {
        let mut p = self.mean[..n].to_vec();
        let mut much = vec![0.0f32; self.directions.len()];
        for (c, w) in shares(mix) {
            for (a, by) in much.iter_mut().zip(&self.amounts[c]) {
                *a += w * by;
            }
        }
        for (d, a) in self.directions.iter().zip(much) {
            match d {
                Direction::Fine(d) => add(&mut p, d.iter().map(|v| v.map(f32::from)), a / 32767.0),
                Direction::Coarse(d) => add(&mut p, d.iter().map(|v| v.map(f32::from)), a / 127.0),
            }
        }
        for (ends, &v) in self.sliders.iter().zip(face) {
            let e = &ends[(v > 0.0) as usize];
            for (&i, d) in e.at.iter().zip(&e.by) {
                if let Some(q) = p.get_mut(i as usize) {
                    for c in 0..3 {
                        q[c] += d[c] * v.abs();
                    }
                }
            }
        }
        p
    }
}

fn add(p: &mut [[f32; 3]], d: impl Iterator<Item = [f32; 3]>, a: f32) {
    for (q, d) in p.iter_mut().zip(d) {
        q[0] += d[0] * a;
        q[1] += d[1] * a;
        q[2] += d[2] * a;
    }
}

/// The corner bodies' joints and points, and the sliders of a face.
#[derive(Debug)]
pub struct Body {
    pub joints: Vec<[[f32; 3]; BONES]>,
    pub points: Vec<[[f32; 3]; POINTS]>,
    pub sliders: Vec<String>,
}

macro_rules! parts {
    ($($name:literal),* $(,)?) => {
        const FILES: &[(&str, &[u8])] = &[$(($name, include_bytes!(concat!("../../../assets/people/", $name, ".ndp")))),*];
    };
}
parts![
    "head", "eyes", "hands", "arms", "shins", "feet", // skin
    "tee", "swimtop", "sweater", "shirt", "hoodie", "workjacket", "puffer", "jacket", "coat", "shirtfront", "crewfront", "dress", // tops
    "pants", "jeans", "shorts", "skirt", // on the legs
    "sneakers", "shoes", "boots", "cap", "beanie", "hardhat", "firehelmet", "glasses", "sunglasses", "hood", // on feet and heads
    "hair_short", "hair_swept", "hair_curls", "hair_bob", "hair_long", "hair_tail", "hair_bun", "hair_knot", "hair_buzz", "hair_ring", "hair_afro", "hair_coils", "hair_mohawk", "hair_crew", "hair_hawk", "hair_flat", "hair_flatlong", "beard", // hair
];
const BODY: &[u8] = include_bytes!("../../../assets/people/body.ndb");

/// Pictures, two values a texel (DDS with all their mips, as
/// `nd_textures::parse` reads them), drawn by `tools/people/pictures.py`.
pub mod picture {
    /// Folds of worn cloth, which way it leans: half a meter that repeats.
    pub const FOLDS: &[u8] = include_bytes!("../../../assets/people/folds.dds");
    /// Pores, which way skin leans: six centimeters.
    pub const PORES: &[u8] = include_bytes!("../../../assets/people/pores.dds");
    /// Ten centimeters of hair, straight, wavy and coily: how its strands lean
    /// to the side, and how high each lies (every height as common).
    pub const HAIR: [&[u8]; 3] = [include_bytes!("../../../assets/people/hair_straight.dds"), include_bytes!("../../../assets/people/hair_wavy.dds"), include_bytes!("../../../assets/people/hair_coily.dds")];
    /// A face unrolled, as the texture coordinates of "head" have it: brows
    /// and lashes, beard; blood, lips; the lines of age (their lean); shade
    /// under the eyes, freckles.
    pub const FACE: [&[u8]; 4] = [include_bytes!("../../../assets/people/face_hair.dds"), include_bytes!("../../../assets/people/face_blood.dds"), include_bytes!("../../../assets/people/face_lines.dds"), include_bytes!("../../../assets/people/face_marks.dds")];

    pub fn all() -> impl Iterator<Item = &'static [u8]> {
        [FOLDS, PORES].into_iter().chain(HAIR).chain(FACE)
    }
}

/// Every part, read once.
pub fn parts() -> &'static [Part] {
    static PARTS: OnceLock<Vec<Part>> = OnceLock::new();
    PARTS.get_or_init(|| FILES.iter().map(|(n, b)| read_part(n, b).unwrap_or_else(|e| panic!("[nd_people] {n}.ndp: {e}"))).collect())
}

/// The part named `name`.
pub fn part(name: &str) -> &'static Part {
    parts().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("[nd_people] no part {name}"))
}

pub fn body() -> &'static Body {
    static B: OnceLock<Body> = OnceLock::new();
    B.get_or_init(|| read_body(BODY).unwrap_or_else(|e| panic!("[nd_people] body.ndb: {e}")))
}

/// Bytes of all the files together.
pub fn size() -> usize {
    BODY.len() + FILES.iter().map(|f| f.1.len()).sum::<usize>() + picture::all().map(|p| p.len()).sum::<usize>()
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if n > self.0.len() {
            return Err(format!("cut short: {n} bytes wanted, {} left", self.0.len()));
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn magic(&mut self, m: &[u8; 4]) -> Result<(), String> {
        (self.take(4)? == m).then_some(()).ok_or_else(|| "not a people file, or another version".to_string())
    }
    fn count(&mut self) -> Result<usize, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize)
    }
    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn f32s(&mut self, n: usize) -> Result<Vec<f32>, String> {
        Ok(self.take(n * 4)?.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect())
    }
    fn u16s(&mut self, n: usize) -> Result<Vec<u16>, String> {
        Ok(self.take(n * 2)?.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect())
    }
    fn i16x3(&mut self, n: usize) -> Result<Vec<[i16; 3]>, String> {
        let v = |b: &[u8], i: usize| i16::from_le_bytes([b[i], b[i + 1]]);
        Ok(self.take(n * 6)?.chunks_exact(6).map(|b| [v(b, 0), v(b, 2), v(b, 4)]).collect())
    }
    fn i8x3(&mut self, n: usize) -> Result<Vec<[i8; 3]>, String> {
        Ok(self.take(n * 3)?.chunks_exact(3).map(|b| [b[0] as i8, b[1] as i8, b[2] as i8]).collect())
    }
    fn u8x4(&mut self, n: usize) -> Result<Vec<[u8; 4]>, String> {
        Ok(self.take(n * 4)?.chunks_exact(4).map(|b| [b[0], b[1], b[2], b[3]]).collect())
    }
    fn done(&self) -> Result<(), String> {
        self.0.is_empty().then_some(()).ok_or_else(|| format!("{} bytes too many", self.0.len()))
    }
}

fn read_part(name: &'static str, bytes: &[u8]) -> Result<Part, String> {
    let mut r = Reader(bytes);
    r.magic(b"NDP1")?;
    let (p, v, k, c) = (r.count()?, r.count()?, r.count()?, r.count()?);
    let mut counts = [[0usize; 3]; 3];
    for l in &mut counts {
        *l = [r.count()?, r.count()?, r.count()?];
    }
    let s = r.f32()?;
    let mean = r.i16x3(p)?.into_iter().map(|q| q.map(|x| x as f32 * s)).collect();
    let mut directions = Vec::with_capacity(k);
    for _ in 0..k {
        directions.push(match r.take(1)?[0] {
            2 => Direction::Fine(r.i16x3(p)?),
            _ => Direction::Coarse(r.i8x3(p)?),
        });
    }
    let amounts: Vec<Vec<f32>> = r.f32s(c * k)?.chunks_exact(k.max(1)).map(|a| a.to_vec()).collect();
    if amounts.len() != corner::COUNT {
        return Err(format!("{} corner bodies, {} wanted", amounts.len(), corner::COUNT));
    }
    let (bones, weights) = (r.u8x4(p)?, r.u8x4(p)?);
    let grid = r.f32s(4)?;
    let at = r.u16s(v)?;
    let uv = r.u16s(v * 2)?.chunks_exact(2).map(|q| [grid[0] + q[0] as f32 * grid[2], grid[1] + q[1] as f32 * grid[3]]).collect();
    let band = r.take(v)?.to_vec();
    let mut levels = Vec::with_capacity(3);
    for [positions, vertices, faces] in counts {
        let indices = r.u16s(faces * 3)?;
        if indices.iter().any(|&i| i as usize >= vertices) || at[..vertices].iter().any(|&i| i as usize >= positions) {
            return Err("a face beyond its level's vertices".into());
        }
        let (sky, tone) = (r.take(positions)?.to_vec(), r.take(positions)?.to_vec());
        let lift = r.i8x3(positions)?.into_iter().map(|n| n.map(|x| x as f32 / 64.0)).collect();
        levels.push(Faces { positions, vertices, indices, sky, tone, lift });
    }
    let mut sliders = Vec::new();
    for _ in 0..r.count()? {
        let mut end = || -> Result<End, String> {
            let (n, s) = (r.count()?, r.f32()?);
            Ok(End { at: r.u16s(n)?, by: r.i8x3(n)?.into_iter().map(|d| d.map(|x| x as f32 * s)).collect() })
        };
        sliders.push([end()?, end()?]);
    }
    r.done()?;
    let levels = levels.try_into().map_err(|_| "levels")?;
    Ok(Part { name, mean, directions, amounts, bones, weights, at, uv, band, levels, sliders })
}

fn read_body(bytes: &[u8]) -> Result<Body, String> {
    let mut r = Reader(bytes);
    r.magic(b"NDB1")?;
    let (c, b, n, f) = (r.count()?, r.count()?, r.count()?, r.count()?);
    if (c, b, n) != (corner::COUNT, BONES, POINTS) {
        return Err(format!("{c} corners, {b} bones, {n} points"));
    }
    let (mut joints, mut points) = (Vec::with_capacity(c), Vec::with_capacity(c));
    for _ in 0..c {
        let mut j = [[0.0; 3]; BONES];
        for (q, v) in j.iter_mut().zip(r.f32s(b * 3)?.chunks_exact(3)) {
            q.copy_from_slice(v);
        }
        joints.push(j);
        let mut p = [[0.0; 3]; POINTS];
        for (q, v) in p.iter_mut().zip(r.f32s(n * 3)?.chunks_exact(3)) {
            q.copy_from_slice(v);
        }
        points.push(p);
    }
    let mut sliders = Vec::with_capacity(f);
    for _ in 0..f {
        let n = r.take(1)?[0] as usize;
        sliders.push(String::from_utf8_lossy(r.take(n)?).into_owned());
    }
    r.done()?;
    Ok(Body { joints, points, sliders })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The skin parts, and how far each may reach: a T-shirt's and shorts'
    /// openings are the most anyone shows.
    const SKIN: [&str; 5] = ["head", "hands", "arms", "shins", "feet"];

    /// Whole outfits, the lightest and the heaviest ones.
    const OUTFITS: [&[&str]; 7] = [
        &["head", "eyes", "hair_short", "arms", "tee", "jeans", "sneakers"],
        &["head", "eyes", "hair_ring", "arms", "shins", "tee", "shorts", "sneakers"],
        &["head", "eyes", "hair_bun", "hands", "jacket", "shirtfront", "pants", "shoes"],
        &["head", "eyes", "hair_long", "hands", "coat", "crewfront", "pants", "boots"],
        &["head", "eyes", "hair_flat", "cap", "hands", "workjacket", "jeans", "boots"],
        &["head", "eyes", "hair_tail", "arms", "shins", "dress", "shoes"],
        &["head", "eyes", "hair_short", "arms", "shins", "swimtop", "shorts", "feet"],
    ];

    fn mix(c: usize) -> [f32; corner::COUNT] {
        let mut m = [0.0; corner::COUNT];
        m[c] = 1.0;
        m
    }

    #[test]
    fn the_files_read_and_stay_small() {
        assert!(size() < 10_000_000, "{} bytes", size());
        assert_eq!(parts().len(), FILES.len());
        for p in parts() {
            for l in &p.levels {
                assert_eq!(l.indices.len() % 3, 0);
                assert_eq!((l.sky.len(), l.tone.len(), l.lift.len()), (l.positions, l.positions, l.positions), "{}", p.name);
            }
            assert!(p.levels[0].positions <= p.levels[1].positions && p.levels[1].positions <= p.levels[2].positions, "{}: a level is not the start of the next", p.name);
            assert!(p.sliders.is_empty() || p.sliders.len() == body().sliders.len(), "{}", p.name);
            for w in &p.weights {
                assert_eq!(w.iter().map(|&x| x as u32).sum::<u32>(), 255, "{}: weights", p.name);
            }
            assert!(p.bones.iter().flatten().all(|&b| (b as usize) < BONES), "{}: bones", p.name);
        }
    }

    #[test]
    fn every_corner_body_is_whole() {
        for c in 0..corner::COUNT {
            let j = &body().joints[c];
            let p = &body().points[c];
            let tall = p[point::CROWN][1] - p[point::SOLE][1];
            assert!((0.4..2.2).contains(&tall), "corner {c}: {tall} m");
            assert!(j[bone::HEAD][1] > j[bone::CHEST][1] && j[bone::CHEST][1] > j[bone::PELVIS][1]);
            for part in parts() {
                for q in part.shape(&mix(c), &[], part.mean.len()) {
                    assert!(q.iter().all(|x| x.is_finite()) && q[1] > p[point::SOLE][1] - 0.02 && q[1] < p[point::CROWN][1] + 0.16, "corner {c} {}: {q:?}", part.name);
                }
            }
        }
    }

    /// The firm rule: the game's files hold no unclothed body. Skin is a head
    /// down to the collar, arms from under a short sleeve, legs from under a
    /// pair of shorts, on every body there is, children's first of all.
    #[test]
    fn skin_is_only_where_clothes_leave_it_open() {
        for c in 0..corner::COUNT {
            let j = &body().joints[c];
            let size = j[bone::HEAD][1] - j[bone::PELVIS][1];
            for name in SKIN {
                let part = part(name);
                for q in part.shape(&mix(c), &[], part.mean.len()) {
                    let side = bone::SIDE[(q[0] < 0.0) as usize];
                    let ok = match name {
                        "head" => q[1] > j[side + bone::CLAVICLE][1] - 0.13 * size,
                        "shins" | "feet" => q[1] < (j[side + bone::THIGH][1] + j[side + bone::SHIN][1]) * 0.5,
                        _ => {
                            let (a, b) = (j[side + bone::UPPER_ARM], j[side + bone::FOREARM]);
                            let (d, e): (Vec<f32>, Vec<f32>) = (0..3).map(|i| (b[i] - a[i], q[i] - a[i])).unzip();
                            let along = d.iter().zip(&e).map(|(x, y)| x * y).sum::<f32>() / d.iter().map(|x| x * x).sum::<f32>();
                            along > 0.2 && q[0].abs() > a[0].abs()
                        }
                    };
                    assert!(ok, "corner {c}: {name} skin at {q:?}");
                }
            }
        }
    }

    /// A scalp is shaded as a bald one: hair hides it on everyone else. Shaded
    /// as under hair, bald heads were black wherever the sun was not.
    #[test]
    fn a_scalp_sees_the_sky() {
        let p = part("head");
        let top = p.mean.iter().map(|q| q[1]).fold(f32::MIN, f32::max);
        for l in &p.levels {
            for (q, &sky) in p.mean.iter().zip(&l.sky).filter(|(q, _)| q[1] > top - 0.05) {
                assert!(sky > 200, "{q:?}, {} m below the crown, sees {sky} of 255", top - q[1]);
            }
        }
    }

    #[test]
    fn the_triangle_budgets_hold() {
        for outfit in OUTFITS {
            let sum = |l: Level| outfit.iter().map(|n| part(n).levels[l as usize].indices.len() / 3).sum::<usize>();
            let (far, near, closest) = (sum(Level::Far), sum(Level::Near), sum(Level::Closest));
            println!("{far} {near} {closest} {outfit:?}");
            assert!((6000..=9500).contains(&closest) && (1500..=2500).contains(&near) && far <= 200, "closest {closest}, near {near}, far {far}: {outfit:?}");
        }
    }

    /// Skin and clothes are open only where another part begins (a neck, a
    /// cuff, a hem). A hole anywhere else shows right through someone: the
    /// back of every bald head was one once. (Collars and lapels lie on the
    /// cloth as strips of their own, hair in loose locks.)
    #[test]
    fn no_part_has_a_hole() {
        // The edges only one face has, joined up into loops.
        let openings = |p: &Part, l: &Faces| {
            let mut edges = std::collections::BTreeMap::new();
            for f in l.indices.chunks_exact(3) {
                let f = [0, 1, 2].map(|i| p.at[f[i] as usize]);
                for (a, b) in [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])] {
                    *edges.entry((a.min(b), a.max(b))).or_insert(0u32) += 1;
                }
            }
            let mut of: std::collections::BTreeMap<u16, u16> = Default::default();
            fn root(of: &std::collections::BTreeMap<u16, u16>, mut a: u16) -> u16 {
                while of[&a] != a {
                    a = of[&a];
                }
                a
            }
            for (a, b) in edges.iter().filter(|(_, n)| **n == 1).map(|(e, _)| *e) {
                of.entry(a).or_insert(a);
                of.entry(b).or_insert(b);
                let (x, y) = (root(&of, a), root(&of, b));
                of.insert(x, y);
            }
            of.iter().filter(|(a, b)| a == b).count()
        };
        for (name, want) in [("head", 1), ("hands", 2), ("arms", 2), ("shins", 4), ("feet", 2), ("tee", 4), ("swimtop", 4), ("sweater", 4), ("dress", 4), ("skirt", 2), ("pants", 3), ("jeans", 3), ("shorts", 3), ("beanie", 1)] {
            let p = part(name);
            for level in [Level::Far, Level::Near, Level::Closest] {
                // (The near head's eye sockets are open too, behind the eyes.)
                if (name, level) != ("head", Level::Near) {
                    assert_eq!(openings(p, &p.levels[level as usize]), want, "{name} {level:?}");
                }
            }
        }
    }
}
