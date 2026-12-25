//! [r36-tex] The game's texture sets: CC0 photo-scanned materials from
//! ambientCG and Poly Haven, processed by `tools/textures/textures.py` into
//! `assets/textures/<set>/` and embedded in the exe here, so the game stays
//! one self-contained file wherever it is run from.
//!
//! Each [`Set`] is three DDS files with full mip chains:
//! - `albedo`: BC1 sRGB, the photo's colour divided by its own mean (stored
//!   at a mean of 0.5 linear): the vertex colour sets the hue, the photo
//!   the grain;
//! - `normal`: BC5, tangent-space x and y (z rebuilt by the GPU);
//! - `orm`: BC1 linear, R ambient occlusion, G roughness, B metalness on
//!   metal sets, height on the others.
//!
//! Which set each surface wears is `nd_procgen::textures::texture_set`; the
//! materials are made in `nd_app`'s `render/materials.rs`. The CC0 credits
//! are `assets/textures/CREDITS.md`.

mod encode;
mod sets;
pub use encode::{encode_bc3, encode_bc5};
pub use sets::SETS;

/// One texture set as embedded.
#[derive(Debug)]
pub struct Set {
    /// The folder under `assets/textures/` and the key surfaces use.
    pub name: &'static str,
    /// Metres one repeat covers across (up is in the image's proportion).
    pub tile: f32,
    /// Whether `orm`'s blue holds metalness (else height).
    pub metal: bool,
    /// The photo's mean colour, linear (before it was divided out).
    pub mean: [f32; 3],
    pub albedo: &'static [u8],
    pub normal: &'static [u8],
    pub orm: &'static [u8],
}

/// The set named `name`.
pub fn get(name: &str) -> Option<&'static Set> {
    SETS.iter().find(|s| s.name == name)
}

/// The block-compressed formats the sets use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Bc1Srgb,
    Bc1,
    Bc5,
    /// [r36-trees] Colour with alpha (the foliage atlas's alpha-tested
    /// leaves): a BC4 alpha block and a BC1 colour block.
    Bc3Srgb,
}

impl Format {
    /// Bytes per 4x4 block.
    pub fn block_bytes(self) -> usize {
        match self {
            Format::Bc1Srgb | Format::Bc1 => 8,
            Format::Bc5 | Format::Bc3Srgb => 16,
        }
    }
}

/// A DDS file as written by the pipeline: its size, mip count, format and
/// the payload (every mip, largest first).
#[derive(Clone, Copy, Debug)]
pub struct Dds<'a> {
    pub width: u32,
    pub height: u32,
    pub mips: u32,
    pub format: Format,
    pub data: &'a [u8],
}

/// Bytes of one mip level of `w` x `h` texels.
pub fn level_bytes(format: Format, w: u32, h: u32) -> usize {
    (w.div_ceil(4) as usize) * (h.div_ceil(4) as usize) * format.block_bytes()
}

/// Read a DDS with the DX10 header (BC1, BC1 sRGB or BC5).
pub fn parse(bytes: &[u8]) -> Result<Dds<'_>, String> {
    let (dds, rest) = first(bytes)?;
    if !rest.is_empty() {
        return Err(format!("{} bytes of data, want {}", dds.data.len() + rest.len(), dds.data.len()));
    }
    Ok(dds)
}

/// [r45-fire] The first DDS of several, one after the other, and what follows
/// it.
pub fn first(bytes: &[u8]) -> Result<(Dds<'_>, &[u8]), String> {
    if bytes.len() < 148 || &bytes[..4] != b"DDS " || &bytes[84..88] != b"DX10" {
        return Err("not a DX10 DDS".into());
    }
    let u = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let (height, width, mips) = (u(12), u(16), u(28).max(1));
    let format = match u(128) {
        71 => Format::Bc1,
        72 => Format::Bc1Srgb,
        83 => Format::Bc5,
        78 => Format::Bc3Srgb,
        f => return Err(format!("DXGI format {f}")),
    };
    let data = &bytes[148..];
    let want: usize = (0..mips).map(|m| level_bytes(format, (width >> m).max(1), (height >> m).max(1))).sum();
    let Some((data, rest)) = data.split_at_checked(want) else {
        return Err(format!("{} bytes of data, want {want}", data.len()));
    };
    Ok((Dds { width, height, mips, format, data }, rest))
}

/// Decode block-compressed data to RGBA8 (for a GPU without BC support):
/// every mip, in the same order.
pub fn decode_rgba8(dds: &Dds) -> Vec<u8> {
    let mut out = Vec::new();
    let mut at = 0;
    for m in 0..dds.mips {
        let (w, h) = ((dds.width >> m).max(1), (dds.height >> m).max(1));
        let mut img = vec![0u8; (w * h * 4) as usize];
        let bw = w.div_ceil(4);
        for by in 0..h.div_ceil(4) {
            for bx in 0..bw {
                let b = &dds.data[at..at + dds.format.block_bytes()];
                at += dds.format.block_bytes();
                let texels = match dds.format {
                    Format::Bc1 | Format::Bc1Srgb => bc1_block(b, false),
                    Format::Bc3Srgb => {
                        let (a, mut c) = (bc4_block(&b[..8]), bc1_block(&b[8..], true));
                        for (t, a) in c.iter_mut().zip(a) {
                            t[3] = a;
                        }
                        c
                    }
                    Format::Bc5 => {
                        let (x, y) = (bc4_block(&b[..8]), bc4_block(&b[8..]));
                        std::array::from_fn(|i| [x[i], y[i], 0, 255])
                    }
                };
                for (i, t) in texels.iter().enumerate() {
                    let (px, py) = (bx * 4 + i as u32 % 4, by * 4 + i as u32 / 4);
                    if px < w && py < h {
                        let k = ((py * w + px) * 4) as usize;
                        img[k..k + 4].copy_from_slice(t);
                    }
                }
            }
        }
        out.extend_from_slice(&img);
    }
    out
}

/// A BC1 block's 16 texels; `four`: always the four-colour mode (a BC3
/// block's colour half).
fn bc1_block(b: &[u8], four: bool) -> [[u8; 4]; 16] {
    let p0 = u16::from_le_bytes([b[0], b[1]]);
    let p1 = u16::from_le_bytes([b[2], b[3]]);
    let rgb = |p: u16| [((p >> 11) & 31) as u32 * 255 / 31, ((p >> 5) & 63) as u32 * 255 / 63, (p & 31) as u32 * 255 / 31];
    let (c0, c1) = (rgb(p0), rgb(p1));
    let mix = |a: u32, b: u32, wa: u32, wb: u32, d: u32| ((a * wa + b * wb) / d) as u8;
    let pal: [[u8; 4]; 4] = if p0 > p1 || four {
        [
            [c0[0] as u8, c0[1] as u8, c0[2] as u8, 255],
            [c1[0] as u8, c1[1] as u8, c1[2] as u8, 255],
            std::array::from_fn(|k| if k == 3 { 255 } else { mix(c0[k], c1[k], 2, 1, 3) }),
            std::array::from_fn(|k| if k == 3 { 255 } else { mix(c0[k], c1[k], 1, 2, 3) }),
        ]
    } else {
        [
            [c0[0] as u8, c0[1] as u8, c0[2] as u8, 255],
            [c1[0] as u8, c1[1] as u8, c1[2] as u8, 255],
            std::array::from_fn(|k| if k == 3 { 255 } else { mix(c0[k], c1[k], 1, 1, 2) }),
            [0, 0, 0, 0],
        ]
    };
    let bits = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
    std::array::from_fn(|i| pal[((bits >> (2 * i)) & 3) as usize])
}

fn bc4_block(b: &[u8]) -> [u8; 16] {
    let (a0, a1) = (b[0] as u32, b[1] as u32);
    let mut pal = [0u32; 8];
    pal[0] = a0;
    pal[1] = a1;
    if a0 > a1 {
        for i in 2..8 {
            pal[i] = ((8 - i as u32) * a0 + (i as u32 - 1) * a1) / 7;
        }
    } else {
        for i in 2..6 {
            pal[i] = ((6 - i as u32) * a0 + (i as u32 - 1) * a1) / 5;
        }
        pal[7] = 255;
    }
    let bits = u64::from_le_bytes([b[2], b[3], b[4], b[5], b[6], b[7], 0, 0]);
    std::array::from_fn(|i| pal[((bits >> (3 * i)) & 7) as usize] as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn textures_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/textures")
    }

    /// Every embedded file reads as a DDS with a full mip chain, the three
    /// maps of a set are the same size, and the sizes are powers of two.
    #[test]
    fn every_set_reads_with_full_mips() {
        assert!(!SETS.is_empty());
        for s in SETS {
            let maps = [parse(s.albedo), parse(s.normal), parse(s.orm)].map(|r| r.unwrap_or_else(|e| panic!("{}: {e}", s.name)));
            // [r36-trees] The foliage atlas carries alpha.
            assert!(maps[0].format == Format::Bc1Srgb || (maps[0].format == Format::Bc3Srgb && s.name == "foliage"), "{}", s.name);
            assert_eq!(maps[1].format, Format::Bc5, "{}", s.name);
            assert_eq!(maps[2].format, Format::Bc1, "{}", s.name);
            for m in &maps {
                assert_eq!((m.width, m.height), (maps[0].width, maps[0].height), "{}", s.name);
                assert!(m.width.is_power_of_two() && m.height.is_power_of_two(), "{}", s.name);
                assert_eq!(m.mips, 32 - m.width.max(m.height).leading_zeros(), "{}: mips", s.name);
            }
            assert!(s.tile > 0.2 && s.tile < 10.0, "{}: tile {} m", s.name, s.tile);
            assert!(s.mean.iter().all(|c| *c > 0.0 && *c < 1.0), "{}", s.name);
        }
    }

    /// The credits list every set, every set has its folder, and every
    /// folder is a set (nothing ships without its credit).
    #[test]
    fn the_credits_match_the_folders() {
        let dir = textures_dir();
        let credits = std::fs::read_to_string(dir.join("CREDITS.md")).expect("CREDITS.md");
        let mut folders: Vec<String> = std::fs::read_dir(&dir).expect("assets/textures").filter_map(|e| e.ok()).filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        folders.sort();
        let mut names: Vec<String> = SETS.iter().map(|s| s.name.to_string()).collect();
        names.sort();
        assert_eq!(folders, names, "folders under assets/textures and the table differ");
        for s in SETS {
            let row = credits.lines().find(|l| l.starts_with(&format!("| {} |", s.name))).unwrap_or_else(|| panic!("{} missing from CREDITS.md", s.name));
            assert!(row.contains("CC0") && (row.contains("https://polyhaven.com/a/") || row.contains("https://ambientcg.com/a/")), "{row}");
        }
    }

    /// The sets stay within the size budget (~150 MB in the repo and the
    /// exe) and none is oversized.
    #[test]
    fn the_sets_stay_within_the_size_budget() {
        let total: usize = SETS.iter().map(|s| s.albedo.len() + s.normal.len() + s.orm.len()).sum();
        assert!(total < 150 * 1024 * 1024, "{} MB of textures", total / (1024 * 1024));
        for s in SETS {
            let one = s.albedo.len() + s.normal.len() + s.orm.len();
            assert!(one <= 12 * 1024 * 1024, "{}: {} MB", s.name, one / (1024 * 1024));
        }
    }

    /// The software decoder (for a GPU without BC) gives a plausible image:
    /// the albedo averages near its stored mean of 0.5 linear (about 188 in
    /// sRGB), the normals point out of the surface on average.
    #[test]
    fn the_fallback_decoder_reads_the_sets() {
        let s = get("brick").expect("brick");
        let a = parse(s.albedo).unwrap();
        let rgba = decode_rgba8(&a);
        let top = (a.width * a.height * 4) as usize;
        let mean = rgba[..top].chunks(4).map(|p| p[1] as f64).sum::<f64>() / (top / 4) as f64;
        assert!((140.0..230.0).contains(&mean), "albedo green mean {mean}");
        let n = parse(s.normal).unwrap();
        let rgba = decode_rgba8(&n);
        let top = (n.width * n.height * 4) as usize;
        let mx = rgba[..top].chunks(4).map(|p| p[0] as f64).sum::<f64>() / (top / 4) as f64;
        assert!((110.0..146.0).contains(&mx), "normal x mean {mx}");
    }
}
