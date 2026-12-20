//! [r34-wild] A campground (`nd_sim::wild`): packed gravel over the plot,
//! a camp host's hut and a timber sign at the gate, a washroom block,
//! a couple of low lamps. The pitches, tents, vans and campfires are the
//! renderer's to draw (live, at the pitches the sim lets).

use super::kit::{dirt_band, spot01};
use super::parts::*;
use super::{Ctx, Face};
use crate::surface::{Geometry, Lod, Surface::*};
use glam::Vec3;
use rand::Rng;

pub fn campground(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let gravel = mix(pal.ground, [0.33, 0.30, 0.26], 0.55);
    let yard = yard(g, c, 0.6, Gravel, mul(gravel, 0.95 + 0.1 * c.wear));
    let front = c.front_face(&yard);
    // [r41-homes] (fourth pass) Each campground its own (by hashes of the
    // lot: the draws stay as they were): which side of the gate the host's
    // hut stands, how far in the washroom sits, the stain on the timber,
    // the roofs' metal and shape, the sign's board.
    let h = |salt: u64| spot01(c, salt, front.mid(), 0);
    // [r41-homes] (fifth pass) The side from the seed's own hash as well
    // as the spot's (three catalogue variants in a row kept one side).
    let side = if (crate::hash::hash2_salted(c.seed, 0xCA01, 0x5_1DE) >> 17) & 1 == 0 { 1.0 } else { -1.0 };
    let stains = [[0.36, 0.25, 0.16], [0.25, 0.27, 0.18], [0.45, 0.17, 0.12], [0.42, 0.4, 0.36]];
    let timber = mix(pal.bark, stains[(h(0xCA02) * 4.0) as usize % 4], 0.6);
    // [r41-homes] (sixth pass) Six metals, and the hut and the washroom
    // each their own (two seeds' campgrounds came out in the same green).
    let metals = [[0.17, 0.3, 0.2], [0.42, 0.14, 0.11], [0.55, 0.56, 0.56], [0.24, 0.2, 0.17], [0.13, 0.13, 0.14], [0.5, 0.42, 0.3]];
    let base = mul(pick(rng, &pal.concrete), 0.55);
    let roof = mix(base, metals[(h(0xCA03) * 6.0) as usize % 6], 0.75);
    let hut_roof = mix(base, metals[(h(0xCA0A) * 6.0) as usize % 6], 0.75);
    let half = front.len * 0.5;
    // A box `w` along the face and `d` deep, centred `t` along and `at`
    // out from it: all four corners well inside the lot.
    let fits = |t: f32, at: f32, w: f32, d: f32| {
        [(-0.5f32, -0.5f32), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].iter().all(|(u, v)| {
            let p = front.at(t + u * w, at + v * d);
            c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 0.6
        })
    };
    // The camp host's hut beside the gate, its roof overhanging: board
    // and batten under a gabled or a lean-to roof, a porch on posts.
    // [r41-homes] (sixth pass) And how far along it (the viewer's top-down
    // shots of two seeds read alike: the spot hash already mixes the seed,
    // but the layout was one shape).
    let hut_t = -side * half * (0.3 + 0.25 * h(0xCA09));
    if fits(hut_t, -6.0, 6.2, 5.4) {
        front.bx(g, f, Wood, hut_t, 1.3, -6.0, Vec3::new(4.2, 2.6, 3.4), timber);
        let gable = h(0xCA04) < 0.6;
        let rise = if gable { 1.1 } else { 0.7 };
        camp_roof(g, c, &front, hut_t, -6.0, 4.2, 3.4, 2.6, rise, 0.95, hut_roof, gable, (Wood, timber));
        // Under the roof's front slope at the porch's posts (2.45 m out
        // from the hut's middle, the wall at 1.7).
        let post_top = if gable { 2.6 - rise * (2.45 - 1.7) / 1.7 } else { 2.6 + rise + (2.45 - 1.7) * rise / 3.4 } - 0.04;
        // A lit window.
        decal(g, f, Glow, &front, hut_t, 1.5, -4.28, 1.2, 0.7, [1.0, 0.72, 0.38]);
        // [r41-homes] Its door, the window's frame and a step, firewood
        // stacked for sale, a notice board.
        let hut_face = Face::new(front.at(hut_t - 2.1, -4.3), front.at(hut_t + 2.1, -4.3), front.out);
        dirt_band(g, c, &hut_face, Wood, timber, 0.0, 0.0, 0.6);
        let door_t = hut_t + side * 1.15;
        g.lod(Lod::Mid, |g| {
            // The battens, every 40 cm round the openings, and the window
            // and door set in their casings.
            let mut t = -2.0;
            while t < 2.05 {
                let tt = hut_t + t;
                if (tt - hut_t).abs() > 0.78 && (tt - door_t).abs() > 0.6 {
                    front.decal(g, f, Wood, tt, 1.3, -4.287, 0.06, 2.56, mul(timber, 0.78));
                }
                t += 0.4;
            }
            hut_face.reveal(g, c, 0.0, 1.5, 1.2, 0.7, 0.08, 0.12, mul(timber, 1.25));
            front.decal(g, f, Wood, door_t, 1.0, -4.285, 0.9, 2.0, mul(timber, 0.6));
            front.decal(g, f, Wood, door_t, 2.06, -4.27, 1.1, 0.12, mul(timber, 1.25));
            // A porch: a deck under the roof's overhang on two posts.
            front.bx(g, f, Wood, hut_t, 0.12, -3.85, Vec3::new(4.2, 0.24, 0.9), mul(timber, 0.85));
            for s in [-1.0f32, 1.0] {
                front.bx(g, f, Wood, hut_t + s * 2.0, (post_top + 0.24) * 0.5, -3.55, Vec3::new(0.12, post_top - 0.24, 0.12), mul(timber, 0.9));
            }
        });
        g.lod(Lod::Near, |g| {
            front.decal(g, f, Matte, door_t, 1.0, -4.283, 0.08, 0.08, [0.6, 0.55, 0.3]);
            front.decal(g, f, Wood, hut_t, 1.5, -4.288, 1.36, 0.86, mul(timber, 1.3));
            front.bx(g, f, Wood, door_t, 0.08, -3.3, Vec3::new(1.2, 0.16, 0.5), mul(timber, 0.8));
            // Firewood bundles on a pallet.
            let fw = hut_t - side * 1.3;
            for k in 0..6 {
                let (x, y) = ((k % 3) as f32 * 0.42, (k / 3) as f32 * 0.29);
                front.bx(g, f, Wood, fw + x - 0.42, 0.285 + y + 0.24, -3.75, Vec3::new(0.38, 0.3, 0.55), mix(timber, [0.5, 0.4, 0.28], 0.4 + 0.1 * (k % 2) as f32));
            }
            front.bx(g, f, Wood, fw, 0.31, -3.75, Vec3::new(1.3, 0.14, 0.62), mul(timber, 0.7));
        });
        g.lod(Lod::Mid, |g| {
            let nb = hut_t + side * 2.9;
            if fits(nb, -3.0, 1.4, 0.5) {
                front.bx(g, f, Wood, nb - 0.6, 0.95, -3.0, Vec3::new(0.1, 1.9, 0.1), timber);
                front.bx(g, f, Wood, nb + 0.6, 0.95, -3.0, Vec3::new(0.1, 1.9, 0.1), timber);
                front.bx(g, f, Wood, nb, 1.45, -3.0, Vec3::new(1.4, 0.9, 0.06), mul(timber, 1.2));
                front.decal(g, f, Matte, nb, 1.45, -2.965, 1.2, 0.7, [0.75, 0.72, 0.62]);
            }
        });
    }
    // The sign at the gate: a board on two posts, its board painted.
    let sign_t = side * half * 0.1;
    let boards = [mul(timber, 1.25), [0.2, 0.3, 0.22], [0.42, 0.3, 0.16], [0.16, 0.2, 0.3]];
    let board = boards[(h(0xCA05) * 4.0) as usize % 4];
    let ink = if board[0] + board[1] + board[2] < 1.0 { [0.86, 0.82, 0.66] } else { mul(timber, 0.45) };
    if fits(sign_t, -1.6, 3.2, 0.6) {
        front.bx(g, f, Wood, sign_t - 1.3, 1.1, -1.6, Vec3::new(0.18, 2.2, 0.18), timber);
        front.bx(g, f, Wood, sign_t + 1.3, 1.1, -1.6, Vec3::new(0.18, 2.2, 0.18), timber);
        front.bx(g, f, Wood, sign_t, 1.8, -1.6, Vec3::new(2.9, 0.8, 0.12), board);
        // [r41-homes] A little roof over the board, its routed letters.
        g.lod(Lod::Mid, |g| front.bx(g, f, Wood, sign_t, 2.225, -1.6, Vec3::new(3.3, 0.06, 0.5), mul(timber, 0.7)));
        let n = 5 + (h(0xCA06) * 4.0) as usize;
        g.lod(Lod::Near, |g| {
            for k in 0..n {
                front.decal(g, f, Matte, sign_t + (k as f32 - (n - 1) as f32 * 0.5) * 0.32, 1.85, -1.535, 0.2, 0.32, ink);
            }
            front.decal(g, f, Matte, sign_t, 1.56, -1.535, 0.32 * n as f32 * 0.7, 0.08, ink);
        });
    }
    // The washroom block, set back off the gate: concrete block under a
    // lean-to or a gable, its vents under the eaves.
    let wash_t = side * half * 0.4;
    let wash_at = -11.0 - 5.0 * h(0xCA07);
    if fits(wash_t, wash_at, 9.0, 5.6) {
        let block = mul(pick(rng, &pal.concrete), 0.85);
        front.bx(g, f, Concrete, wash_t, 1.4, wash_at, Vec3::new(8.0, 2.8, 4.5), block);
        camp_roof(g, c, &front, wash_t, wash_at, 8.0, 4.5, 2.8, if h(0xCA08) < 0.5 { 1.0 } else { 0.6 }, 0.35, roof, h(0xCA08) < 0.5, (Concrete, block));
        decal(g, f, Glow, &front, wash_t - 2.0, 2.2, wash_at + 2.27, 0.9, 0.35, [0.85, 0.95, 1.0]);
        washroom_life(g, c, &front, wash_t, wash_at, timber, block);
    }
    // [r41-homes] The bins by the gate: a bear-proof pair and recycling.
    let bin_t = sign_t + side * 3.2;
    if fits(bin_t, -2.6, 2.8, 1.0) {
        let cols = [[0.14, 0.2, 0.14], [0.14, 0.2, 0.14], [0.12, 0.22, 0.45]];
        for (k, col) in cols.iter().enumerate() {
            let q = front.at(bin_t - 0.75 + 0.75 * k as f32, -2.6);
            crate::props::wheelie_bin(g, f.to_world(q.x, q.y), f.yaw() + front.yaw(), *col, c.wear);
        }
    }
    // Low lamps along the way in.
    for k in 0..2 {
        let p = front.at(sign_t + if k == 0 { -4.0 } else { 4.0 }, -8.0 - 10.0 * k as f32);
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.5 {
            lamp_post_in(g, c, p, 3.2, pal.street_lamp);
        }
    }
}

/// [r41-homes] (fourth pass) A campground building's roof (the box `w`
/// along `front`, `d` deep, centred `t` along and `at` out, walls `wall_h`
/// high): a gable with its ridge along the front, or a lean-to falling to
/// the back, `rise` over the walls and `over` past them, in sheet metal;
/// the gable ends or the lean-to's raised side walls filled in the
/// wall's surface (`wall`). Base mesh (the shape is the silhouette); the
/// fascia and the ribs of the sheets `Lod::Mid`.
#[allow(clippy::too_many_arguments)]
fn camp_roof(g: &mut Geometry, c: &Ctx, front: &Face, t: f32, at: f32, w: f32, d: f32, wall_h: f32, rise: f32, over: f32, col: [f32; 3], gable: bool, wall: (crate::surface::Surface, [f32; 3])) {
    let f = &c.frame;
    let p = |u: f32, y: f32, v: f32| f.at2(front.at(t + u, at + v), y);
    let (hw, hd) = (w * 0.5, d * 0.5);
    let ww = w + 2.0 * over;
    let out = f.dir3(front.out);
    let along = f.dir3(front.tangent);
    if gable {
        let ridge = wall_h + rise;
        let drop = rise * over / hd;
        for s in [-1.0f32, 1.0] {
            g.part(Metal).slab(p(0.0, wall_h - drop, s * (hd + over)), p(0.0, ridge, 0.0), ww, 0.05, rgba(col));
        }
        for s in [-1.0f32, 1.0] {
            g.part(wall.0).tri_facing(p(s * hw, wall_h, -hd), p(s * hw, wall_h, hd), p(s * hw, ridge, 0.0), along * s, rgba(wall.1));
        }
    } else {
        let (hi, lo) = (wall_h + rise, wall_h - 0.05);
        let k = rise / d;
        g.part(Metal).slab(p(0.0, hi + over * k, hd + over), p(0.0, lo - over * k, -hd - over), ww, 0.05, rgba(col));
        for s in [-1.0f32, 1.0] {
            g.part(wall.0).quad_facing([p(s * hw, wall_h, -hd), p(s * hw, wall_h, hd), p(s * hw, hi, hd), p(s * hw, lo, -hd)], along * s, rgba(wall.1));
        }
        g.part(wall.0).quad_facing([p(-hw, wall_h, hd), p(hw, wall_h, hd), p(hw, hi, hd), p(-hw, hi, hd)], out, rgba(wall.1));
    }
    g.lod(Lod::Mid, |g| {
        // The sheets' ribs, every 0.6 m down the slopes.
        let rib = mul(col, 0.72);
        let n = (ww / 0.6).floor() as i32;
        let slopes: Vec<(f32, f32, f32, f32)> = if gable {
            let drop = rise * over / hd;
            vec![(wall_h - drop + 0.035, hd + over, wall_h + rise + 0.035, 0.0), (wall_h - drop + 0.035, -hd - over, wall_h + rise + 0.035, 0.0)]
        } else {
            let k = rise / d;
            vec![(wall_h + rise + over * k + 0.035, hd + over, wall_h - 0.05 - over * k + 0.035, -hd - over)]
        };
        for (y0, v0, y1, v1) in slopes {
            for i in 1..n {
                let u = -ww * 0.5 + ww * i as f32 / n as f32;
                g.part(Metal).beam(p(u, y0, v0), p(u, y1, v1), 0.035, rgba(rib));
            }
        }
        // The fascia board along the front eave.
        let ye = if gable { wall_h - rise * over / hd } else { wall_h + rise + over * rise / d };
        g.part(Wood).quad_facing([p(-ww * 0.5, ye - 0.2, hd + over + 0.01), p(ww * 0.5, ye - 0.2, hd + over + 0.01), p(ww * 0.5, ye, hd + over + 0.01), p(-ww * 0.5, ye, hd + over + 0.01)], out, rgba(mul(col, 0.8)));
    });
}

/// [r41-homes] The washroom block's life (the block 8 by 4.5 m centred
/// `t` along the front and `-at` m in, its walls of `conc` block): its two doors with their signs, a
/// vent pipe, the drinking-water tap and a washing-up sink by it
/// (`Lod::Near`), dirt up its foot and a downpipe (`Lod::Mid`).
fn washroom_life(g: &mut Geometry, c: &Ctx, front: &Face, t: f32, at: f32, timber: [f32; 3], conc: [f32; 3]) {
    let f = &c.frame;
    let wall_d = at + 2.25;
    let face = Face::new(front.at(t - 4.0, wall_d), front.at(t + 4.0, wall_d), front.out);
    dirt_band(g, c, &face, Concrete, conc, 0.0, 0.0, 0.7);
    // [r41-homes] (fourth pass) The block wall from a few blocks: a
    // painted dado, the louvered vents under the eave, the doors set in
    // steel frames; up close the block courses.
    g.lod(Lod::Mid, |g| {
        face.decal(g, f, Concrete, 0.0, 0.6, 0.006, 7.98, 1.2, mix(conc, [0.3, 0.36, 0.3], 0.35));
        for k in 0..4 {
            let dt = -3.0 + k as f32 * 2.0;
            if (dt + 0.2).abs() < 0.8 || (dt - 1.9).abs() < 0.8 {
                continue;
            }
            face.decal(g, f, Metal, dt, 2.45, 0.02, 1.2, 0.3, [0.22, 0.22, 0.22]);
            for j in 0..3 {
                face.decal(g, f, Metal, dt, 2.36 + j as f32 * 0.09, 0.024, 1.16, 0.03, [0.5, 0.5, 0.49]);
            }
        }
        for (k, dt) in [-0.2f32, 1.9].iter().enumerate() {
            face.reveal(g, c, *dt, 1.05, 0.9, 2.1, 0.06, 0.11, [0.35, 0.36, 0.37]);
            face.decal(g, f, Wood, *dt, 1.05, 0.012, 0.9, 2.1, mul(timber, 0.75));
            face.decal(g, f, Matte, *dt, 2.25 + 0.15, 0.014, 0.3, 0.3, if k == 0 { [0.12, 0.25, 0.5] } else { [0.5, 0.12, 0.15] });
        }
    });
    g.lod(Lod::Near, |g| {
        for j in 1..14 {
            let y = j as f32 * 0.2;
            for (dt, w) in [(-2.355f32, 3.25), (0.85, 1.04), (3.205, 1.55)] {
                face.decal(g, f, Concrete, dt, y, 0.009, w, 0.018, mul(conc, 0.7));
            }
        }
        // The tap on its post and the sink trough.
        let tq = face.at(3.2, 0.9);
        f.bx(g, Wood, tq.x, 0.5, tq.y, Vec3::new(0.12, 1.0, 0.12), timber);
        f.bx(g, Metal, tq.x, 0.95, tq.y, Vec3::new(0.05, 0.05, 0.2), [0.55, 0.5, 0.3]);
        face.bx(g, f, Metal, -2.7, 0.85, 0.3, Vec3::new(1.4, 0.25, 0.55), [0.62, 0.63, 0.64]);
        for k in [-1.0f32, 1.0] {
            face.bx(g, f, Metal, -2.7 + k * 0.6, 0.37, 0.3, Vec3::new(0.05, 0.74, 0.05), [0.45, 0.45, 0.46]);
        }
    });
    g.lod(Lod::Mid, |g| {
        let side = if spot01(c, 0xCA4, face.mid(), 0) < 0.5 { -1.0 } else { 1.0 };
        face.bx(g, f, Metal, side * 3.85, 1.4, 0.08, Vec3::new(0.09, 2.8, 0.09), [0.4, 0.4, 0.4]);
        let v = face.at(1.0, -1.6);
        f.bx(g, Matte, v.x, 3.6, v.y, Vec3::new(0.12, 1.4, 0.12), [0.2, 0.2, 0.2]);
    });
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::{Extras, Palette};
    use nd_sim::{LandUse, Tier};

    /// [r41-homes] (sixth pass) Every one of the viewer's campgrounds is its
    /// own (two catalogue neighbors came out alike): the same lot, four of
    /// the viewer's seeds, four different drawings.
    #[test]
    fn campgrounds_differ_by_seed() {
        let lots = super::super::coplanar_tests::test_lots(LandUse::Civic);
        let (rules, pal) = (BuildingRules::default(), Palette::default());
        let key = |seed: u64| {
            let g = generate_styled_extras(&lots[0], LandUse::Civic, 2, Tier::Low, 0.9, seed, Style::Campground, &rules, &pal, &Extras::default());
            let mut sum = 0.0f64;
            let mut n = 0usize;
            for (_, m) in g.iter() {
                for p in &m.positions {
                    sum += (p[0] as f64) * 1.3 + (p[1] as f64) * 7.1 + (p[2] as f64) * 0.7;
                }
                for c in &m.colors {
                    sum += (c[0] as f64) * 11.0 + (c[1] as f64) * 13.0;
                }
                n += m.positions.len();
            }
            (n, (sum * 100.0).round() as i64)
        };
        let base = 0x5EED_0000_0000u64 ^ ((Style::Campground.index() as u64) << 20) ^ (2u64 << 8);
        let keys: Vec<_> = [base, base ^ 1, base ^ 2, base ^ (1 << 16)].iter().map(|&s| key(s)).collect();
        for i in 0..keys.len() {
            for j in i + 1..keys.len() {
                assert_ne!(keys[i], keys[j], "campground variants {i} and {j} draw the same");
            }
        }
    }
}
