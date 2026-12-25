//! The small painted boat of a pastel harbor or a resort: planked, high in
//! the bow and pointed at the stern too, low in the water, everyone on one
//! open deck under a striped awning, bunting from stem to stern.

use super::decks::*;
use super::hull::*;
use super::kit::*;
use super::model::*;
use super::sheet::*;
use super::QUAY;
use crate::color::{mix, mul, rgba};
use crate::surface::{Lod, Surface};
use glam::Vec3;
use nd_sim::livery::{Livery, Paint};

fn hull() -> Hull {
    Hull {
        len: 26.6,
        beam: 7.2,
        draft: 1.5,
        deck: 1.02,
        waist: 0.78,
        bow: End { full: 2.1, round: 0.88, square: 0.0, rake: 1.7, rise: 1.75 },
        stern: End { full: 2.3, round: 0.76, square: 0.0, rake: 1.0, rise: 1.05 },
    }
}

/// The colors of its flags, in turn.
pub(super) fn flags(p: &Paint) -> [Rgb; 5] {
    [p.accent, p.upper, [0.86, 0.56, 0.08], p.body, [0.08, 0.22, 0.46]]
}

pub(super) fn ferry(p: &Paint) -> BoatModel {
    let mut b = BoatModel::default();
    let h = hull();
    let cream = p.upper;
    // Planked, its sheer strake cream over a red line.
    let mut paint = bands(&h, mul(p.accent, 0.5), cream, p.body);
    paint.truncate(paint.len() - 2);
    paint.extend([(At::Deck(-0.46), p.body), (At::Deck(-0.46), p.accent), (At::Deck(-0.38), p.accent), (At::Deck(-0.38), cream), (At::Deck(0.0), cream)]);
    h.clad(b.geo.part(Surface::Siding), 40, &paint, Grain::Up, Wear { grime: 0.5, streak: DAMP, seed: 0x4A2B });
    fitted(&mut b.geo, Surface::Trim, |m| h.strake(m, 40, -0.10, 0.12, 0.10, p.wood));
    // Stem and stern posts, standing over the rail.
    let wood = b.geo.part(Surface::Trim);
    for (e, up) in [(1.0f32, 0.95f32), (-1.0, 0.75)] {
        let line: Vec<Vec3> = [-0.4f32, 0.2, 0.6, 1.0].iter().map(|k| { let y = h.sheer(13.3 * e) * k; h.skin(e, y, 1.0).with_z(0.0) }).collect();
        for w in line.windows(2) {
            wood.beam(w[0], w[1], 0.20, rgba(p.wood));
        }
        let head = line[line.len() - 1];
        wood.beam(head, head + Vec3::new(0.10 * e, up, 0.0), 0.20, rgba(mul(p.wood, 1.05)));
    }
    h.floor(b.geo.part(Surface::Wood), 40, 0.0, 0.05, mul(p.wood, 0.85));
    let rail_paint = Bulwark { high: 0.70, surface: Surface::Siding, grain: Grain::Up, paint: [cream, mix(p.body, cream, 0.4)], cap: p.wood, gates: super::gates(Livery::Harbor), gate: 0.75, quay: QUAY, wood: p.wood, iron: p.trim };
    bulwark(&mut b, &h, &rail_paint);
    for s in [-1.0f32, 1.0] {
        // Fat white fenders on their ropes.
        b.geo.lod(Lod::Near, |g| {
            for x in [-9.4f32, -4.6, -1.0, 2.6, 6.2] {
                let q = h.side(s, x - 0.01, x + 0.01, 0.0, 0.0, 1.0)[0] + Vec3::new(0.0, -0.18, 0.16 * s);
                let m = g.part(Surface::Matte);
                swept(m, &[(q, 0.02), (q - Vec3::Y * 0.05, 0.09), (q - Vec3::Y * 0.14, 0.13), (q - Vec3::Y * 0.62, 0.13), (q - Vec3::Y * 0.70, 0.09), (q - Vec3::Y * 0.74, 0.02)], 8, [0.74, 0.74, 0.70]);
                rod(m, q, q + Vec3::new(0.0, 0.86, -0.18 * s), 0.013, 4, ROPE);
            }
        });
        bitts(&mut b, Vec3::new(10.4, h.sheer(10.4) + 0.05, 0.75 * s), 0.0);
        bitts(&mut b, Vec3::new(-11.2, h.sheer(11.2) - 0.6, 0.6 * s), 0.0);
    }

    // ── the awning over the benches ──
    let eave = 3.36f32;
    let ways = [-10.2f32, 3.9];
    let edge = |s: f32| -> Vec<Vec3> { (0..=14).map(|k| ways[0] + (ways[1] - ways[0]) * k as f32 / 14.0).map(|x| Vec3::new(x, eave + 0.010 * (x + 3.0).powi(2) * 0.6, (h.half(x) + 0.02) * s)).collect() };
    awning(&mut b.geo, &edge(1.0), &edge(-1.0), 0.52, 0.72, [p.canvas, cream], 0.24);
    for s in [1.0f32, -1.0] {
        let line = h.side(s, ways[0] + 0.15, ways[1] - 0.15, 0.10, 0.0, 0.7);
        let m = b.geo.part(Surface::Trim);
        let mut tops = Vec::new();
        for (q, _) in paces(&line, 2.75) {
            let head = Vec3::new(q.x, eave + 0.006 * (q.x + 3.0).powi(2), q.z);
            m.boxed_open(Vec3::new(q.x, (q.y + 0.7 + head.y) * 0.5, q.z), Vec3::new(0.075, head.y - q.y - 0.7, 0.075), 0.0, rgba(cream));
            tops.push(head);
        }
        tops.windows(2).for_each(|w| m.beam(w[0], w[1], 0.07, rgba(cream)));
    }
    for x in [-9.9f32, -5.2, -0.5, 3.7] {
        let (y, z) = (eave + 0.006 * (x + 3.0).powi(2), h.half(x) - 0.12);
        // The hoops that hold it up.
        b.geo.lod(Lod::Near, |g| {
            let hoop: Vec<(Vec3, f32)> = (0..=8).map(|k| { let t = k as f32 / 4.0 - 1.0; (Vec3::new(x, y - 0.03 + 0.50 * (1.0 - t.abs().powf(2.2)), z * t), 0.028) }).collect();
            swept(g.part(Surface::Matte), &hoop, 5, cream);
        });
    }
    for x in [[-9.6f32, -8.4], [-5.3, 3.1]] {
        let sit = Rows { x, pitch: 1.2, aisles: &[0.0], aisle: 1.1, clear: &[] };
        benches(&mut b, &sit, &|x| h.sheer(x) + 0.04, &|x| h.half(x) - 0.35, p.wood, mix(p.body, [0.1; 3], 0.4));
    }

    // ── the varnished wheelhouse forward ──
    let foot = h.sheer(6.2) + 0.02;
    let cab = Wall { sill: 0.95, head: 1.72, top: 2.06, pane: 0.62, surface: Surface::Siding, grain: Grain::Up, paint: mul(p.wood, 1.25), frame: cream, inside: mul(p.wood, 1.1), lamp: mul(p.lamp, 0.45) };
    wheelhouse(&mut b, &Cab { x: 6.1, face: 1.0, size: [2.5, 2.7, 0.35], foot, floor: foot + 0.30, wall: cab, over: 0.34, roof: [cream, p.accent], helm: true }, p.wood);
    let crown = foot + 0.30 + 2.06 + 0.10;
    for s in [-1.0f32, 1.0] {
        life_ring(&mut b.geo, Vec3::new(5.4, foot + 0.75, 1.36 * s), Vec3::Z * s);
    }

    // ── mast, bunting, flag ──
    let (foot_of_mast, head) = (Vec3::new(4.55, h.sheer(4.5), 0.0), Vec3::new(4.35, 6.98, 0.0));
    pole(b.geo.part(Surface::Trim), (foot_of_mast, 0.10), (head, 0.055), 7, mul(p.wood, 1.15));
    mast(&mut b.geo, head - Vec3::Y * 0.05, 0.10, 0.03, p.trim);
    let bow = h.skin(1.0, h.sheer(13.3), 1.0).with_z(0.0) + Vec3::Y * 0.9;
    let stern = h.skin(-1.0, h.sheer(-13.3), 1.0).with_z(0.0) + Vec3::Y * 0.5;
    let staff = stern + Vec3::new(0.15, 2.1, 0.0);
    rod(b.geo.part(Surface::Trim), stern - Vec3::Y * 0.3, staff, 0.035, 6, p.wood);
    bunting(&mut b, head, bow, 0.35, &flags(p));
    bunting(&mut b, head, staff, 0.30, &flags(p));
    ensign(&mut b.geo, stern + Vec3::Y * 0.2, 1.3, p.accent, p.wood);
    side_lights(&mut b.geo, 6.3, crown - 0.45, 1.36);

    // People at the bow and right aft.
    for (x, z) in [(9.2f32, 1.35f32), (9.2, -1.35), (-11.4, 0.0), (8.0, 1.9), (8.0, -1.9)] {
        stand(&mut b, Vec3::new(x, h.sheer(x) + 0.05, z), if z == 0.0 { -Vec3::X } else { Vec3::new(0.5, 0.0, z.signum()) });
    }
    // Lamps strung under the awning.
    lamps(&mut b, &[-8.4, -5.4, -2.4, 0.6], &[-1.5, 1.5], eave + 0.32, h.deck + 0.08, [-3.1, 3.1], [p.wood, cream], p.lamp, 0.042, &[-6.5, -0.5]);
    b
}

/// A line of little flags from `a` down to `z`.
pub(super) fn bunting(b: &mut BoatModel, a: Vec3, z: Vec3, sag: f32, colors: &[Rgb]) {
    let n = (a.distance(z) / 0.52) as usize;
    let at = |t: f32| a.lerp(z, t) - Vec3::Y * sag * 4.0 * t * (1.0 - t);
    b.geo.lod(Lod::Mid, |g| {
        g.part(Surface::Matte).wire(a, z, sag, 0.012, rgba(ROPE));
        let m = g.part(Surface::Tarp);
        for k in 1..n {
            let q = at(k as f32 / n as f32);
            let c = colors[k % colors.len()];
            let sway = Vec3::Z * 0.05 * (k as f32 * 2.3).sin();
            for face in [Vec3::Z, Vec3::NEG_Z] {
                m.tri_facing(q - Vec3::X * 0.13, q + Vec3::X * 0.13, q - Vec3::Y * 0.34 + sway, face, rgba(c));
            }
        }
    });
}
