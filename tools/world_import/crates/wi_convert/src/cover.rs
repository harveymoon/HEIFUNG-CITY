//! Land cover (WorldCover codes, already on the main grid from
//! [`crate::resample`]) made consistent with the water grid, and tree cover.
//!
//! - Water cells (sea, lake, river) get the water class.
//! - Land cells that WorldCover calls water or has no data for (a river
//!   line moved, a pond dropped, a gap) take the most common land class
//!   within 20 m, else grassland.
//! - Tree cover % = share of tree or mangrove cells in the 50 m window
//!   around each land cell (WorldCover is 10 m classes, so this is the
//!   canopy share the game's forest wants). 0 on water.

use wi_site::{land_cover, Site, WaterKind};

pub fn apply(site: &mut Site) -> anyhow::Result<()> {
    let spec = site.height.spec;
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let snap = site.land_cover.data.clone();
    let water = &site.water.data;
    let mut fixed = 0usize;
    for j in 0..ny {
        for i in 0..nx {
            let k = j * nx + i;
            if water[k] != WaterKind::Land as u8 {
                site.land_cover.data[k] = land_cover::WATER;
                continue;
            }
            let c = snap[k];
            if c != land_cover::WATER && c != land_cover::NO_DATA {
                continue;
            }
            let mut counts = [0u32; 12];
            for b in j.saturating_sub(2)..=(j + 2).min(ny - 1) {
                for a in i.saturating_sub(2)..=(i + 2).min(nx - 1) {
                    let v = snap[b * nx + a];
                    if v != land_cover::WATER && v != land_cover::NO_DATA {
                        if let Some(p) = land_cover::ALL.iter().position(|&x| x == v) {
                            counts[p] += 1;
                        }
                    }
                }
            }
            let best = (0..12).max_by_key(|&p| (counts[p], std::cmp::Reverse(p))).filter(|&p| counts[p] > 0);
            site.land_cover.data[k] = best.map(|p| land_cover::ALL[p]).unwrap_or(land_cover::GRASSLAND);
            fixed += 1;
        }
    }
    let lc = &site.land_cover.data;
    for j in 0..ny {
        for i in 0..nx {
            let k = j * nx + i;
            if water[k] != WaterKind::Land as u8 {
                site.tree_cover.data[k] = 0;
                continue;
            }
            let (mut t, mut all) = (0u32, 0u32);
            for b in j.saturating_sub(2)..=(j + 2).min(ny - 1) {
                for a in i.saturating_sub(2)..=(i + 2).min(nx - 1) {
                    let v = lc[b * nx + a];
                    all += 1;
                    if v == land_cover::TREES || v == land_cover::MANGROVES {
                        t += 1;
                    }
                }
            }
            site.tree_cover.data[k] = ((t * 100 + all / 2) / all) as u8;
        }
    }
    if fixed > 0 {
        site.notes.push(format!("land cover: {fixed} land cells had no land class (water moved, gaps) and took their neighbours'"));
    }
    Ok(())
}
