//! [r17-goods] The new goods' lorries: a drinks lorry with roller-shutter
//! bays, a cement tanker, the nuclear flask carrier, and the logs on a
//! log lorry's deck. A child of `vehicles` so it shares its builder (`B`)
//! and the site lorries' cab and running gear.

use super::{body_length, site_cab, site_lorry, B, AMBER, TAIL, TRIM};
use crate::color::{mix, mul, rgba as c4};
use glam::Vec3;
use nd_sim::vehicle::Livery;

/// A drinks lorry: the cab and a box body whose sides are four roller
/// shutters, two of them up to show the kegs and crates stacked inside.
pub(super) fn drinks_truck(b: &mut B, col: [f32; 3]) {
    let m = *b.m;
    let hw = 1.22;
    let (rx, cr) = site_lorry(b, col, hw, 1.1);
    let (x0, x1, y0, top) = (rx, cr - 0.12, 1.08, 3.1);
    let body = if m.livery == Livery::None { [0.62, 0.08, 0.07] } else { col };
    let gold = [0.95, 0.72, 0.2];
    if b.near.is_some() {
        super::works::drinks_bays(b, (x0, x1), (y0, top), hw, body, 4);
        for s in [-1.0f32, 1.0] {
            super::marks::letters(&mut b.body, Vec3::new((x0 + x1) * 0.5, top - 0.004, s * (hw + 0.012)), Vec3::Z * s, x1 - x0 - 0.6, 0.105, "ICE COLD DRINKS", gold);
        }
        return;
    }
    // The frame: floor, roof, the posts between the bays, front and back walls.
    b.bx(((x0 + x1) * 0.5, y0, 0.0), (x1 - x0, 0.14, hw * 2.0), mul(body, 0.6));
    b.bx(((x0 + x1) * 0.5, top, 0.0), (x1 - x0, 0.16, hw * 2.04), body);
    b.bx((x1 - 0.06, (y0 + top) * 0.5, 0.0), (0.12, top - y0, hw * 2.0), body);
    b.bx((x0 + 0.06, (y0 + top) * 0.5, 0.0), (0.12, top - y0, hw * 2.0), mul(body, 0.85));
    let bays = 4;
    let bw = (x1 - x0) / bays as f32;
    for k in 0..bays {
        let x = x0 + (k as f32 + 0.5) * bw;
        b.bx((x0 + k as f32 * bw, (y0 + top) * 0.5, 0.0), (0.12, top - y0, hw * 2.02), mul(body, 0.8));
        // The stock inside: kegs (silver) low, crates (coloured) above.
        b.bx((x, y0 + 0.85, 0.0), (bw - 0.25, 1.55, hw * 1.7), [[0.7, 0.72, 0.74], [0.15, 0.35, 0.12], [0.75, 0.55, 0.12], [0.6, 0.12, 0.08]][k % 4]);
        // Shutters: bays 0 and 2 down on the left, 1 and 3 on the right.
        for s in [-1.0f32, 1.0] {
            let down = (k % 2 == 0) == (s < 0.0);
            if down {
                b.bx((x, (y0 + top) * 0.5, s * (hw - 0.03)), (bw - 0.14, top - y0 - 0.15, 0.06), mul(body, 0.95));
                if b.detail {
                    // The shutter's handle rail.
                    b.bx((x, y0 + 0.35, s * hw), (bw - 0.2, 0.06, 0.03), mul(body, 0.6));
                }
            } else {
                // Rolled up under the roof.
                b.bx((x, top - 0.3, s * (hw - 0.05)), (bw - 0.14, 0.35, 0.1), mul(body, 0.7));
            }
        }
    }
    // A gold band along the roof line.
    b.sides((x0 + x1) * 0.5, top - 0.08, hw + 0.01, x1 - x0, 0.1, gold);
    b.wear_marks(x0 + 0.3, x1 - 0.3, y0 + 0.2, top - 0.2, hw, body);
}

/// A cement tanker: the cab and a long pale tank on its frame, two
/// discharge cones underneath, a walkway and manholes on top, the blower
/// behind the cab.
pub(super) fn cement_tanker(b: &mut B, col: [f32; 3]) {
    let m = *b.m;
    let hw = 1.22;
    let (rx, cr) = site_lorry(b, col, hw, 1.2);
    let tank = [0.84, 0.84, 0.82];
    b.bx(((rx + cr) * 0.5, 0.95, 0.0), (cr - rx - 0.3, 0.25, hw * 1.4), TRIM);
    // The blower and its pipe behind the cab.
    b.bx((cr - 0.35, 1.45, 0.0), (0.5, 0.7, hw * 1.2), [0.3, 0.3, 0.32]);
    let (a, z) = (Vec3::new(cr - 0.7, 2.05, 0.0), Vec3::new(rx + 0.3, 2.05, 0.0));
    if b.near.is_none() {
        b.body.tube_capped(a, z, 0.95, 10, true, true, c4(tank));
    }
    if b.detail && b.near.is_none() {
        // Discharge cones under the tank and the hatches on top.
        for t in [0.3f32, 0.7] {
            let p = a.lerp(z, t);
            b.body.tube_capped(p - Vec3::Y * 0.6, p - Vec3::Y * 1.0, 0.35, 8, false, true, c4(mul(tank, 0.8)));
            b.body.tube_capped(p + Vec3::Y * 0.9, p + Vec3::Y * 1.05, 0.28, 8, false, true, c4(mul(tank, 0.7)));
        }
        // The walkway rail and the company stripe.
        b.bx(((a.x + z.x) * 0.5, 3.05, 0.0), (a.x - z.x, 0.04, 0.6), [0.5, 0.5, 0.52]);
    }
    if b.near.is_some() {
        super::heavy::tank(b, a, z, 0.95, tank);
    }
    let stripe = if m.livery == Livery::None { [0.1, 0.3, 0.6] } else { col };
    b.sides((a.x + z.x) * 0.5, 2.05, 0.96, a.x - z.x - 0.4, 0.25, stripe);
    if b.near.is_none() {
        b.wear_marks(rx + 0.3, cr - 0.3, 1.2, 2.9, 0.96, tank);
    }
}

/// The nuclear flask carrier: a heavy tractor and a long low-loader with
/// a fat yellow-banded cask strapped down in a cradle, marker lights and
/// amber beacons; it never travels alone (`World::send_fuel_convoy`).
pub(super) fn flask_carrier(b: &mut B, col: [f32; 3]) {
    // Small wheels, to fit under the low deck.
    const BOGIE: f32 = 0.35;
    let m = *b.m;
    let len = body_length(m.body);
    let (fx, rx) = (len * 0.5, -len * 0.5);
    let hw = 1.25;
    let cab = if m.livery == Livery::None { mix(col, [0.85, 0.85, 0.88], 0.6) } else { [0.85, 0.86, 0.9] };
    let cr = site_cab(b, fx, hw, cab);
    // The low deck: drops between the cab's axle and the bogies at the back.
    let deck = 0.8;
    b.axle(fx - 0.95, hw + 0.02, 0.5, 0.3);
    for k in 0..3 {
        b.axle(rx + 0.8 + k as f32 * 0.9, hw + 0.02, BOGIE, 0.32);
    }
    let (c0, c1) = (rx + 0.6, cr - 1.0);
    let r = 0.95;
    if b.near.is_some() {
        super::heavy::chassis(b, super::heavy::Ahead::Axle(fx - 0.95), &[rx + 0.8, rx + 1.7, rx + 2.6], BOGIE, hw, Some((rx, 0.6)));
        super::loads::low_deck(b, rx, cr, deck, hw);
        super::loads::cask(b, c0, c1, deck, r, hw);
    } else {
        b.bx(((rx + cr) * 0.5 - 0.2, deck, 0.0), (cr - rx - 0.6, 0.25, hw * 2.0), [0.18, 0.18, 0.2]);
        // (Blocks open below, where the deck hides it, and under the cask.)
        let mut block = |x: f32, (y0, y1): (f32, f32), (l, w): (f32, f32), top: bool, c: [f32; 3]| {
            let ring = |y: f32| [(0.5f32, -0.5f32), (-0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)].map(|(u, v)| Vec3::new(x + u * l, y, v * w));
            b.body.frustum_capped(&ring(y0), &ring(y1), false, top, c4(c));
        };
        block(cr - 0.4, (0.85, 1.35), (0.5, hw * 1.6), true, [0.18, 0.18, 0.2]);
        // The cradle and the cask: gray steel between two white shock
        // absorbers, yellow bands.
        for x in [c0 + 0.72, c1 - 0.72] {
            block(x, (deck + 0.10, deck + 0.70), (0.35, hw * 1.7), false, [0.25, 0.25, 0.28]);
        }
        let mid = (c0 + c1) * 0.5;
        let at = |x: f32| Vec3::new(x, deck + 0.25 + r, 0.0);
        b.body.tube_capped(at(c1), at(c0), r - 0.10, 12, false, false, c4([0.55, 0.57, 0.6]));
        for (a, z) in [(c1, c1 - 0.62), (c0 + 0.62, c0)] {
            b.body.tube_capped(at(a), at(z), r, 12, true, true, c4([0.84, 0.84, 0.82]));
        }
        let yellow = [1.0, 0.78, 0.05];
        for (x, r) in [(c0 + 0.30, r + 0.01), (mid, r - 0.08), (c1 - 0.30, r + 0.01)] {
            b.body.tube_capped(at(x - 0.11), at(x + 0.11), r, 12, false, false, c4(yellow));
        }
        if b.detail {
            b.sides(mid, deck + 0.25 + r, r - 0.08, 0.42, 0.42, yellow);
        }
        b.wear_marks(rx + 0.3, cr - 0.3, deck, deck + 1.0, hw, cab);
    }
    // Amber light bar on the cab, beacons at the back corners of the deck.
    if let Some((x, y, _)) = b.roof {
        super::marks::light_bar(b, x + 0.2, y, 1.4, AMBER, AMBER, true);
    }
    for s in [-1.0f32, 1.0] {
        super::marks::beacon(b, Vec3::new(rx + 0.22, deck + 0.13, s * (hw - 0.16)));
    }
    b.lamps(rx, 0.62, hw - 0.30, 0.42, 0.13, -1.0, TAIL);
}

/// A convoy escort's marks on its car: a dark blue body, a white band, a
/// blue-and-amber light bar on the roof.
pub(super) fn escort_marks(b: &mut B, hw: f32) {
    b.sides(0.0, 0.82, hw + 0.01, 1.8, 0.20, [0.85, 0.85, 0.88]);
    if let Some((x, y, _)) = b.roof {
        super::marks::light_bar(b, x, y - 0.012, 1.24, [0.2, 0.5, 3.0], AMBER, true);
    }
}

/// [r17-goods] Logs between the stanchions of a log lorry's deck, pale ends
/// showing: drawn by `flatbed` for `Load::Logs`.
pub(super) fn logs_on_deck(b: &mut B, d0: f32, d1: f32, deck: f32, hw: f32) {
    let bark = [0.32, 0.22, 0.14];
    let end = [0.78, 0.62, 0.42];
    let rows: [(f32, f32, usize); 3] = [(0.32, 0.0, 3), (0.86, 0.25, 2), (1.38, 0.5, 1)];
    for (y, off, n) in rows {
        for k in 0..n {
            let z = if n == 1 { 0.0 } else { -hw * 0.66 + off + k as f32 * (hw * 1.32 - 2.0 * off) / (n - 1) as f32 };
            let r = 0.36 + 0.03 * ((k + n) % 3) as f32;
            // Bark along the log, the pale sawn end at the back.
            b.body.tube_capped(Vec3::new(d1 - 0.1, deck + y, z), Vec3::new(d0 + 0.15, deck + y, z), r, 6, false, false, c4(bark));
            b.body.tube_capped(Vec3::new(d0 + 0.15, deck + y, z), Vec3::new(d0 + 0.1, deck + y, z), r * 0.95, 6, false, true, c4(end));
        }
    }
    // Stanchions up both sides.
    let n = 3;
    for i in 0..n {
        let x = d0 + 0.3 + (d1 - d0 - 0.6) * i as f32 / (n - 1) as f32;
        for s in [-1.0f32, 1.0] {
            b.bx((x, deck + 0.95, s * (hw - 0.05)), (0.12, 1.9, 0.1), [0.15, 0.15, 0.16]);
        }
    }
}
