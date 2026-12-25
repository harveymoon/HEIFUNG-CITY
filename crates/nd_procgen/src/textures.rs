//! [r36-tex] Which texture set every [`Surface`] wears: the one mapping from
//! the generators' material buckets to the CC0 photo texture sets of
//! `assets/textures/` (built by `tools/textures/textures.py`, embedded by the
//! `nd_textures` crate, made into materials by `nd_app`'s
//! `render/materials.rs`). The procedural tiling textures that were here
//! before round 36 are gone: every lit surface wears a real set now.
//!
//! The ground (terrain, lot ground) blends several sets in the weathering
//! shader ([`GROUND_SETS`]).

use crate::surface::Surface;

/// The texture set a surface wears (a folder under `assets/textures/`), or
/// `None` for light.
pub fn texture_set(s: Surface) -> Option<&'static str> {
    use Surface::*;
    Some(match s {
        Concrete => "concrete",
        Plaster => "plaster",
        Brick => "brick",
        Stone => "stone_blocks",
        Panel => "panel",
        Metal => "metal_corrugated",
        Rust => "rust",
        // Smooth, a seam now and then, glossy (photo facades painted floors
        // that fought the buildings' own).
        Glass => "glazing",
        Wood => "planks",
        Tarp | Net => "tarp",
        // [r45-crew] Paint has the grain of the road under it.
        Asphalt | Paint => "asphalt",
        Paving => "paving_slabs",
        Dirt => "dirt",
        Foliage => "leaves",
        Matte => "painted_metal",
        Glow => return None,
        WornConcrete => "concrete_dirty",
        WornPlaster => "plaster_damaged",
        WornBrick => "brick_old",
        WornPanel => "panel_rusty",
        WornMetal => "metal_rusty",
        // The slabs stay slabs; the weathering shader cracks and patches
        // them by the street's wear (a photo of broken concrete lost the
        // slab joints that make a pavement read).
        WornPaving => "paving_slabs",
        WornAsphalt => "asphalt_cracked",
        Container => "container_sheet",
        WornContainer => "container_rusty",
        Tactile => "tactile",
        Shingles => "shingles",
        ClayTile => "clay_tiles",
        Siding => "siding",
        Stucco => "stucco",
        Trim => "painted_wood",
        RoofFelt => "roof_felt",
        Pavers => "pavers",
        Lawn => "lawn",
        Soil => "soil",
        Mulch => "mulch",
        Gravel => "gravel",
        Sand => "sand",
        // [r36-trees] The leaf-cluster atlas and real bark.
        Leaves => "foliage",
        Bark => "bark",
        Tile => "facade_tile",
    })
}

/// [r36-tex] How a surface hides its texture's repeat: `(warp, macro)`.
/// `warp` (in tiles, 0..1) bends the UVs by a slow noise, for organic
/// textures only (grass, earth, asphalt, render: bricks, boards, shingles
/// and slabs would wobble); `macro` (0..1) lays broad light and dark
/// patches and a warm/cool drift over the colour (was the weathering
/// shader's `macro_strength`, r19): most on the ground, a little on walls,
/// none on glass. Drawn by the city's copy of Bevy's `pbr_fragment`.
pub fn anti_tiling(s: Surface) -> (f32, f32) {
    use Surface::*;
    match s {
        Dirt | Soil | Mulch | Gravel | Sand => (0.4, 0.4),
        Foliage => (0.4, 0.34),
        Lawn => (0.35, 0.4),
        Asphalt | Paint => (0.3, 0.22),
        WornAsphalt => (0.25, 0.22),
        Paving | WornPaving | Pavers => (0.0, 0.18),
        Concrete | WornConcrete => (0.2, 0.14),
        Stone => (0.0, 0.14),
        Rust => (0.3, 0.14),
        Plaster | Stucco => (0.3, 0.11),
        WornPlaster => (0.15, 0.11),
        Brick | WornBrick | Wood | Tile => (0.0, 0.11),
        Shingles | ClayTile => (0.0, 0.12),
        RoofFelt => (0.3, 0.15),
        Tarp | Net => (0.2, 0.08),
        Container | WornContainer => (0.0, 0.08),
        Metal | WornMetal | Panel | WornPanel => (0.0, 0.06),
        Siding => (0.0, 0.06),
        Tactile => (0.0, 0.1),
        Matte | Trim => (0.0, 0.04),
        Glass | Glow => (0.0, 0.0),
        // [r36-trees] Atlas UVs must not warp; bark a little macro.
        Leaves => (0.0, 0.0),
        Bark => (0.0, 0.08),
    }
}

/// The sets the open ground blends (terrain and lot ground, in the
/// weathering shader's ground pass), in the order the shader indexes them:
/// wild grass, packed earth, gravel, rock (by slope), sand, mown lawn.
pub const GROUND_SETS: [&str; 6] = ["grass", "dirt", "gravel", "rock", "sand", "lawn"];

/// Box-filtered mip chain for a square RGBA8 image, concatenated from the
/// full-size level down to 1x1. Returns the data and the level count.
pub fn mip_chain(size: usize, rgba: &[u8]) -> (Vec<u8>, u32) {
    let mut out = rgba.to_vec();
    let mut prev = rgba.to_vec();
    let mut s = size;
    let mut levels = 1;
    while s > 1 {
        let ns = s / 2;
        let mut next = vec![0u8; ns * ns * 4];
        for y in 0..ns {
            for x in 0..ns {
                for c in 0..4 {
                    let mut sum = 0u32;
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        sum += prev[((2 * y + dy) * s + 2 * x + dx) * 4 + c] as u32;
                    }
                    next[(y * ns + x) * 4 + c] = (sum / 4) as u8;
                }
            }
        }
        out.extend_from_slice(&next);
        prev = next;
        s = ns;
        levels += 1;
    }
    (out, levels)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every lit surface wears a set, and every set it names is one the
    /// pipeline builds (a folder under assets/textures with its credit).
    #[test]
    fn every_surface_maps_to_a_texture_set() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/textures");
        for s in Surface::ALL {
            match texture_set(s) {
                None => assert!(s.is_glow(), "{s:?} has no texture set"),
                Some(name) => {
                    assert!(!s.is_glow(), "{s:?} is unlit");
                    for f in ["albedo.dds", "normal.dds", "orm.dds"] {
                        assert!(dir.join(name).join(f).exists(), "{s:?}: {name}/{f} missing");
                    }
                }
            }
        }
        for name in GROUND_SETS {
            assert!(dir.join(name).join("albedo.dds").exists(), "ground set {name} missing");
        }
    }

    /// [r45-crew] Nothing dry underfoot shines, however old it is: the sun lay
    /// white on worn asphalt while the new asphalt beside it stayed dark.
    #[test]
    fn a_dry_street_is_dull() {
        for s in [Surface::Asphalt, Surface::WornAsphalt, Surface::Paving, Surface::WornPaving, Surface::Pavers, Surface::Concrete, Surface::WornConcrete] {
            let set = nd_textures::get(texture_set(s).expect("a set")).expect("in the list");
            // The last mip is the whole picture's mean; green is the roughness.
            let texels = nd_textures::decode_rgba8(&nd_textures::parse(set.orm).expect("a picture"));
            let rough = texels[texels.len() - 3] as f32 / 255.0 * s.roughness_scale();
            assert!((0.7..1.0).contains(&rough), "{s:?}: {rough:.2}");
        }
    }

    #[test]
    fn mip_chain_halves_to_one_texel() {
        let (data, levels) = mip_chain(8, &[128u8; 8 * 8 * 4]);
        assert_eq!(levels, 4);
        assert_eq!(data.len(), (64 + 16 + 4 + 1) * 4);
        assert!(data.iter().all(|&b| b == 128));
    }
}
