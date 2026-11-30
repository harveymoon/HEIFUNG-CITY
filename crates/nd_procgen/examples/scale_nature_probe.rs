//! [sc-nature] Scale probe for the nature lane: draws each tree kind,
//! forest species, bush and the other plants for a spread of seeds and
//! prints what the mesh really measures (metres): total height, crown
//! width, crown base (clear trunk). Used for docs/scale/nature.md.
//!
//! `cargo run -p nd_procgen --profile fast --example scale_nature_probe [old]`
//! (`old`: the street-tree section with the old street inputs).

use glam::Vec2;
use nd_procgen::climate::Flora;
use nd_procgen::props::{tree, TreeKind};
use nd_procgen::surface::{Geometry, Surface};
use nd_procgen::terrain::forest::{draw_tree, draw_tree_far, preserve_spots, Species, TreeSpot};
use nd_procgen::Palette;

/// (top over the ground at 0, width across x/z, lowest foliage y) of a geometry.
fn measure(g: &Geometry) -> (f32, f32, f32) {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    let mut leaf_lo = f32::MAX;
    for (s, m) in g.iter() {
        for p in &m.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
            if s == Surface::Foliage {
                leaf_lo = leaf_lo.min(p[1]);
            }
        }
    }
    if lo[0] == f32::MAX {
        return (0.0, 0.0, 0.0);
    }
    (hi[1].max(0.0), (hi[0] - lo[0]).max(hi[2] - lo[2]), if leaf_lo == f32::MAX { 0.0 } else { leaf_lo })
}

fn stats(v: &[f32]) -> String {
    if v.is_empty() {
        return "-".into();
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    format!("{:5.1}..{:5.1} (med {:4.1})", s[0], s[s.len() - 1], s[s.len() / 2])
}

fn main() {
    let pal = Palette::default();
    println!("== props::tree, one call each (h, canopy) -> drawn height / crown width / crown base");
    for kind in [TreeKind::Round, TreeKind::Conifer, TreeKind::Palm, TreeKind::Dead, TreeKind::Ball] {
        for (h, c) in [(3.0, 2.0), (4.0, 3.0), (6.0, 3.0), (8.0, 3.0), (10.0, 4.0), (14.0, 6.0)] {
            let mut hs = Vec::new();
            let mut ws = Vec::new();
            let mut bs = Vec::new();
            for k in 0..24 {
                let mut g = Geometry::default();
                let w = Vec2::new(13.7 * k as f32 + 0.31, 7.9 * k as f32 - 3.3);
                tree(&mut g, w, 0.0, kind, h, c, pal.bark, pal.foliage);
                let (hh, ww, bb) = measure(&g);
                hs.push(hh);
                ws.push(ww);
                bs.push(bb);
            }
            println!("{:?} h {:4.1} c {:3.1}: height {}  crown {}  base {}", kind, h, c, stats(&hs), stats(&ws), stats(&bs));
        }
    }
    println!("\n== forest species per flora (preserve planting, 600 x 600 m), near mesh / far mesh");
    let poly = vec![Vec2::new(-300.0, -300.0), Vec2::new(300.0, -300.0), Vec2::new(300.0, 300.0), Vec2::new(-300.0, 300.0)];
    for flora in [Flora::Leafy, Flora::Palms, Flora::Conifers, Flora::Dry, Flora::Moss] {
        let spots = preserve_spots(&poly, 7, flora, &|_| true);
        for sp in [Species::Broadleaf, Species::Conifer, Species::Palm, Species::Birch, Species::Acacia, Species::Dead, Species::Cactus, Species::Bush] {
            let these: Vec<&TreeSpot> = spots.iter().filter(|s| s.species == sp).collect();
            if these.is_empty() {
                continue;
            }
            let (mut hs, mut ws, mut fh, mut fw) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for s in these.iter().take(400) {
                let mut g = Geometry::default();
                draw_tree(&mut g, &pal, s);
                let (h, w, _) = measure(&g);
                hs.push(h);
                ws.push(w);
                let mut f = Geometry::default();
                draw_tree_far(&mut f, &pal, s);
                let (h2, w2, _) = measure(&f);
                fh.push(h2);
                fw.push(w2);
            }
            println!("{:?} {:?} n={}: near height {} crown {} | far height {} crown {}", flora, sp, these.len(), stats(&hs), stats(&ws), stats(&fh), stats(&fw));
        }
    }
    let (h0, dh, c0, dc) = if std::env::args().any(|a| a == "old") { (3.0, 1.5, 2.8, 1.2) } else { (7.0, 5.0, 2.5, 1.5) };
    println!("\n== climate_tree (street tree) per flora, inputs h {h0}..{}, c {c0}..{}", h0 + dh, c0 + dc);
    for flora in [Flora::Leafy, Flora::Palms, Flora::Conifers, Flora::Dry, Flora::Moss] {
        let mut p = pal.clone();
        p.flora = flora;
        let (mut hs, mut ws) = (Vec::new(), Vec::new());
        for k in 0..60 {
            let mut g = Geometry::default();
            let h = h0 + dh * (k as f32 / 59.0);
            let c = c0 + dc * ((k * 7 % 60) as f32 / 59.0);
            nd_procgen::climate::climate_tree(&mut g, &p, Vec2::new(11.3 * k as f32, 5.1 * k as f32 + 0.7), h, c, p.foliage);
            let (hh, ww, _) = measure(&g);
            hs.push(hh);
            ws.push(ww);
        }
        println!("{:?}: height {} crown {}", flora, stats(&hs), stats(&ws));
    }
    println!("
== street_tree (kerb zone: trunk 1.1 m from the kerb, nearest facade 2.4 m), per flora, h 9..12, c 2.0..2.5");
    for flora in [Flora::Leafy, Flora::Palms, Flora::Conifers, Flora::Dry, Flora::Moss] {
        let mut p = pal.clone();
        p.flora = flora;
        let (mut hs, mut ws, mut fr, mut rb, mut fb) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for k in 0..60 {
            let mut g = Geometry::default();
            let h = 9.0 + 3.0 * (k as f32 / 59.0);
            let c = 2.0 + 0.5 * ((k * 7 % 60) as f32 / 59.0);
            let w = Vec2::new(0.0, 5.1 * k as f32 + 0.7);
            nd_procgen::climate::street_tree(&mut g, &p, w, Vec2::X, h, c, 1.1, 2.4, p.foliage);
            let (hh, ww, _) = measure(&g);
            hs.push(hh);
            ws.push(ww);
            let m = g.get(Surface::Foliage);
            let pts = || m.positions.iter();
            fr.push(pts().map(|q| q[0]).fold(f32::MIN, f32::max));
            rb.push(pts().filter(|q| q[0] < -1.1).map(|q| q[1]).fold(99.0, f32::min));
            fb.push(pts().filter(|q| q[0] >= -1.1).map(|q| q[1]).fold(99.0, f32::min));
        }
        println!("{:?}: height {} crown {} facade-side reach {} base over road {} base over footway {}", flora, stats(&hs), stats(&ws), stats(&fr), stats(&rb), stats(&fb));
    }
    println!("
== lot trees (tree_in / tree / tree_world) for the styles' asks (h, canopy) -> (height, crown radius)");
    for (h, c) in [(1.8, 0.7), (2.6, 1.1), (3.5, 1.4), (3.5, 3.0), (4.0, 3.5), (4.5, 4.0), (5.0, 2.0), (6.0, 2.4), (7.0, 1.4), (8.0, 2.6), (10.0, 4.5)] {
        let (hh, rr) = nd_procgen::buildings::parts::lot_tree_size(h, c);
        println!("ask h {h:4.1} c {c:3.1}: {hh:4.1} m tall, crown {:3.1} m across", rr * 2.0);
    }
}
