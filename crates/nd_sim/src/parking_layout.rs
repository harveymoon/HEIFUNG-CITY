//! [parking] The bays of a surface parking lot: laid out once from the
//! parcel's outline, so the spaces the sim counts (`Building::parking_capacity`)
//! are the bays the lot is drawn with, and a lot that says 13 of 30 shows
//! 13 cars in 30 painted bays (F35: "13 of 30 spaces but I only see 3 cars";
//! the old drawing fitted a fixed grid with a 3 m margin, and an irregular
//! 1,000 m² parcel got nine bays).
//!
//! Bays are 2.5 x 5 m in double rows back to back, an aisle of 6 m between
//! the rows that face each other, in the parcel's frame (`u` along the
//! frontage, `v` inward). Both row directions and a few offsets of the grid
//! are tried; the layout with the most bays inside the outline (less a
//! kerb margin) wins. Deterministic: the parcel's outline only.

use crate::zoning::Lot;
use glam::Vec2;

pub const BAY_W: f32 = 2.5;
pub const BAY_D: f32 = 5.0;
pub const AISLE: f32 = 6.0;
/// The lot's edge: the yard's inset plus a margin to its fence.
pub const EDGE: f32 = 1.4;

/// The parcel frame: centre of its bounding rectangle, the frontage
/// direction and the inward one (as `nd_procgen::buildings::Frame::from_lot`).
fn frame(lot: &Lot) -> (Vec2, Vec2, Vec2) {
    let along = (lot.corners[1] - lot.corners[0]).normalize_or_zero();
    let inward = Vec2::new(-along.y, along.x);
    let center = (lot.corners[0] + lot.corners[1] + lot.corners[2] + lot.corners[3]) * 0.25;
    (center, along, inward)
}

/// Bays in lot-local coordinates (`u`, `v`) with the heading a parked car
/// faces in each (local), for an outline `poly` (lot-local).
pub fn bays_local(poly: &[Vec2]) -> Vec<(Vec2, f32)> {
    bays_in(poly, EDGE)
}

/// [r25-flags] (PT30-5, Harvey: "this car park says its almost full but
/// looks pretty empty. in real life they pack in more rows of cars")
/// `bays_local` with the kerb margin given: the layout a multi-storey car
/// park's decks are drawn with too (they had a layout of their own that
/// started its rows at the outline's bounding box and kept whole modules
/// only: on a five-sided deck of 1,670 m2 it found 36 bays, one double row,
/// where this finds far more).
///
/// Rows are tried along the frame's two axes and along the outline's
/// longest side when that slants (a wedge packs along its long edge), each
/// at several offsets of the grid both ways; the most bays wins, the first
/// found on a tie.
pub fn bays_in(poly: &[Vec2], edge: f32) -> Vec<(Vec2, f32)> {
    if poly.len() < 3 {
        return Vec::new();
    }
    let mut best = bays_square(poly, edge);
    let n = poly.len();
    let long = (0..n).map(|i| poly[(i + 1) % n] - poly[i]).max_by(|a, b| a.length().total_cmp(&b.length())).unwrap_or(Vec2::X);
    let turn = long.y.atan2(long.x);
    if turn.sin().abs() > 0.05 && turn.cos().abs() > 0.05 {
        let (back, fore) = (Vec2::from_angle(-turn), Vec2::from_angle(turn));
        let turned: Vec<Vec2> = poly.iter().map(|p| back.rotate(*p)).collect();
        let along = bays_square(&turned, edge);
        // A turned layout has to earn its odd angle.
        if along.len() > best.len() + best.len() / 8 {
            best = along.into_iter().map(|(p, yaw)| (fore.rotate(p), yaw + turn)).collect();
        }
    }
    best
}

/// Rows along `u` or along `v` of the outline as given.
fn bays_square(poly: &[Vec2], edge: f32) -> Vec<(Vec2, f32)> {
    let mut ring = poly.to_vec();
    if crate::geom::polygon_area(&ring) < 0.0 {
        ring.reverse();
    }
    let inner = crate::geom::inset_ring(&ring, edge);
    if inner.len() < 3 {
        return Vec::new();
    }
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for p in &inner {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let inside = |p: Vec2, along_v: bool| {
        // A bay's four corners inside the outline.
        let (hu, hv) = if along_v { (BAY_D * 0.5, BAY_W * 0.5) } else { (BAY_W * 0.5, BAY_D * 0.5) };
        [Vec2::new(-hu, -hv), Vec2::new(hu, -hv), Vec2::new(hu, hv), Vec2::new(-hu, hv)].iter().all(|o| crate::geom::point_in_polygon(p + *o, &inner))
    };
    let module = BAY_D * 2.0 + AISLE;
    let mut best: Vec<(Vec2, f32)> = Vec::new();
    // Rows along u (bays deep in v), or along v (bays deep in u).
    for along_v in [false, true] {
        let (a0, a1, b0, b1) = if along_v { (lo.y, hi.y, lo.x, hi.x) } else { (lo.x, hi.x, lo.y, hi.y) };
        for shift_a in [0.0, 0.25, 0.5, 0.75] {
            // [r25-flags] The grid slides a whole module across the rows
            // (from one module before the edge, so a back row, or an
            // aisle and its far row, can start the lot), in 2 m steps: it
            // slid 3 m at most and always began with a row on the edge.
            for step in 0..8 {
                let shift_b = step as f32 * 2.0 - module;
                let mut out = Vec::new();
                let mut m = 0;
                loop {
                    let r0 = b0 + shift_b + m as f32 * module;
                    if r0 > b1 {
                        break;
                    }
                    for side in 0..2 {
                        let r = r0 + if side == 0 { BAY_D * 0.5 } else { BAY_D * 1.5 + AISLE };
                        if r - BAY_D * 0.5 < b0 - 0.01 || r + BAY_D * 0.5 > b1 + 0.01 {
                            continue;
                        }
                        // A car faces the aisle beside its row.
                        let face = if side == 0 { 1.0 } else { -1.0 };
                        let mut k = 0;
                        loop {
                            let a = a0 + (k as f32 + 0.5 + shift_a) * BAY_W;
                            if a + BAY_W * 0.5 > a1 + 0.01 {
                                break;
                            }
                            let p = if along_v { Vec2::new(r, a) } else { Vec2::new(a, r) };
                            if inside(p, along_v) {
                                let yaw = if along_v { if face > 0.0 { 0.0 } else { std::f32::consts::PI } } else if face > 0.0 { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 };
                                out.push((p, yaw));
                            }
                            k += 1;
                        }
                    }
                    m += 1;
                }
                if out.len() > best.len() {
                    best = out;
                }
            }
        }
    }
    best
}

/// The lot's outline in its own frame (`u` along the frontage, `v` inward),
/// exactly as the styles see it (`nd_procgen`'s `Ctx::lot_poly`): cleaned at
/// 0.3 m, the bounding rectangle when too little of it survives,
/// counter-clockwise.
pub fn outline(lot: &Lot) -> Vec<Vec2> {
    let (center, along, inward) = frame(lot);
    let local = |p: &Vec2| Vec2::new((*p - center).dot(along), (*p - center).dot(inward));
    let mut poly = crate::geom::clean_poly(&lot.polygon.iter().map(local).collect::<Vec<_>>(), 0.3);
    if poly.len() < 3 {
        let half = Vec2::new(lot.width(), lot.depth()) * 0.5;
        poly = crate::geom::box_poly((-half, half));
    }
    if crate::geom::polygon_area(&poly) < 0.0 {
        poly.reverse();
    }
    poly
}

/// The bays of a surface lot on `lot`, in world coordinates with the
/// heading of a car parked in each, in a fixed order.
pub fn surface_bays(lot: &Lot) -> Vec<(Vec2, f32)> {
    let (center, along, inward) = frame(lot);
    let yaw0 = along.y.atan2(along.x);
    bays_local(&outline(lot)).into_iter().map(|(p, yaw)| (center + along * p.x + inward * p.y, yaw0 + yaw)).collect()
}

/// Spaces a surface lot on `lot` has: its bays.
pub fn surface_capacity(lot: &Lot) -> u16 {
    bays_local(&outline(lot)).len().min(u16::MAX as usize) as u16
}

// ── [r38-traffic] (refactor Step 8.5, audit item 74) the malls' car parks:
// the spaces counted are the bays drawn ─────────────────────────────────────

/// Decks of a mega-mall's parking structure over its ground floor.
pub const MALL_DECKS: i32 = 3;

/// Where a strip mall, mall or mega-mall stands on its site and where its
/// customers park (lot-local).
#[derive(Clone, Debug, Default)]
pub struct MallSite {
    /// The shops' block, as a box.
    pub block: (Vec2, Vec2),
    /// The car park out front, as a box (it may reach past a slanted edge).
    pub park: (Vec2, Vec2),
    /// Its bays.
    pub bays: Vec<(Vec2, f32)>,
    /// A mega-mall's parking structure, as a box, and one deck's bays.
    pub deck: Option<(Vec2, Vec2)>,
    pub deck_bays: Vec<(Vec2, f32)>,
}

impl MallSite {
    /// Customers' spaces.
    pub fn spaces(&self) -> u16 {
        (self.bays.len() + self.deck_bays.len() * (MALL_DECKS as usize + 1)).min(u16::MAX as usize) as u16
    }
}

/// The plan of a mall of `form` on the outline `poly` (lot-local): the shops
/// at the back, the car park in front taking the rest, a mega-mall's parking
/// structure beside it on a wide site, behind it on a deep one. `None` for
/// other forms, or where no block fits.
pub fn mall_site(form: crate::estate::Form, poly: &[Vec2]) -> Option<MallSite> {
    use crate::estate::Form;
    use crate::geom::{bounds, box_poly, clip_half_plane, fit_inside, fit_rect, inset_ring, poly_inside};
    // The yard: the lot less its setback.
    let (lo, hi) = bounds(poly);
    let (lo, hi) = (lo + 1.5, hi - 1.5);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    if w < 4.0 || d < 4.0 {
        return None;
    }
    // Planted islands at the ends of a big mall's rows.
    let mut ends = 3.0;
    let mut deck = None;
    let (block, park) = match form {
        Form::StripMall => {
            // [p2-look] A shallow block (8 to 14 m) at the back, the covered
            // walk in front of it.
            let block_d = (d * 0.42).clamp(8.0, 14.0);
            let park_d = (d - block_d - 1.5).max(BAY_D + 6.5);
            let b = fit_inside(poly, &box_poly((Vec2::new(lo.x + 1.0, lo.y + park_d), Vec2::new(hi.x - 1.0, lo.y + park_d + block_d))));
            let b = bounds(&b);
            ends = 0.0;
            (b, (lo + Vec2::new(1.2, 1.0), Vec2::new(hi.x - 1.2, b.0.y - 2.7)))
        }
        Form::Mall => {
            let park_d = (d * 0.38).clamp(12.0, 30.0);
            let side = (w * 0.06).clamp(1.5, 6.0);
            let b = fit_rect(poly, (Vec2::new(lo.x + side, lo.y + park_d), Vec2::new(hi.x - side, hi.y - 3.0)), 8.0)?;
            (b, (lo + 1.0, Vec2::new(hi.x - 1.0, b.0.y - 4.5)))
        }
        Form::MegaMall => {
            let wide = w >= d * 1.1 && w >= 60.0;
            let deck_w = if wide { (w * 0.26).clamp(16.0, 36.0) } else { 0.0 };
            let park_d = (d * if wide { 0.32 } else { 0.24 }).clamp(14.0, 34.0);
            let deck_d = if wide { 0.0 } else { (d * 0.26).clamp(14.0, 30.0) };
            let back = if wide { hi.y - 3.0 } else { hi.y - deck_d - 6.0 };
            let want = (Vec2::new(lo.x + 2.0, lo.y + park_d), Vec2::new(hi.x - if wide { deck_w + 5.0 } else { 2.0 }, back.max(lo.y + park_d + 14.0)));
            let b = fit_rect(poly, want, 10.0)?;
            let r = if wide { (Vec2::new(hi.x - deck_w - 1.5, lo.y + park_d * 0.6), Vec2::new(hi.x - 1.5, hi.y - 2.0)) } else { (Vec2::new(lo.x + 3.0, hi.y - deck_d - 1.5), Vec2::new(hi.x - 8.0, hi.y - 1.5)) };
            deck = fit_rect(poly, r, 12.0).filter(|r| poly_inside(poly, &box_poly(*r)));
            (b, (lo + 1.0, Vec2::new(hi.x - if wide { deck_w + 3.0 } else { 1.0 }, b.0.y - 5.5)))
        }
        _ => return None,
    };
    // The bays out front: on the lot, between the islands.
    let mut ground = inset_ring(poly, 0.5);
    for (at, out) in [(Vec2::new(park.0.x + ends, 0.0), -Vec2::X), (Vec2::new(park.1.x - ends, 0.0), Vec2::X), (Vec2::new(0.0, park.0.y), -Vec2::Y), (Vec2::new(0.0, park.1.y), Vec2::Y)] {
        ground = clip_half_plane(&ground, at, out);
    }
    let bays = if park.1.y > park.0.y { bays_in(&crate::geom::clean_poly(&ground, 0.05), 0.0) } else { Vec::new() };
    // A deck's: clear of the stair cores at two of its corners.
    let deck_bays = deck.map_or(Vec::new(), |(a, b)| {
        let near = |p: Vec2, core: Vec2| ((p - core).abs() - (1.6 + BAY_D * 0.5)).max_element() <= 0.0;
        bays_in(&box_poly((a, b)), 1.0).into_iter().filter(|(p, _)| !near(*p, a + 1.6) && !near(*p, b - 1.6)).collect()
    });
    Some(MallSite { block, park, bays, deck, deck_bays })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(w: f32, d: f32) -> Vec<Vec2> {
        vec![Vec2::new(-w * 0.5, -d * 0.5), Vec2::new(w * 0.5, -d * 0.5), Vec2::new(w * 0.5, d * 0.5), Vec2::new(-w * 0.5, d * 0.5)]
    }

    #[test]
    fn a_rectangle_packs_close_to_its_area() {
        // 30 x 20 m: two double rows across the 20 m would need 32 m; one
        // double row (16 m) with 11 bays each side.
        let n = bays_local(&rect(30.0, 20.0)).len();
        assert!(n >= 20, "{n} bays in 600 m2");
        let big = bays_local(&rect(40.0, 34.0)).len();
        assert!(big >= 50, "{big} bays in 1,360 m2");
        assert!(bays_local(&rect(4.0, 4.0)).is_empty());
    }

    #[test]
    fn bays_do_not_overlap_and_stay_inside() {
        let poly = vec![Vec2::new(0.0, 0.0), Vec2::new(36.0, 0.0), Vec2::new(30.0, 28.0), Vec2::new(4.0, 22.0)];
        let b = bays_local(&poly);
        assert!(b.len() >= 15, "{}", b.len());
        for (i, (p, _)) in b.iter().enumerate() {
            assert!(crate::geom::point_in_polygon(*p, &poly));
            for (q, _) in &b[i + 1..] {
                assert!(p.distance(*q) > BAY_W * 0.99, "{p} {q}");
            }
        }
    }

    /// [r25-flags] (PT30-5) Harvey's City Car Park 17 (Blas Islands): a
    /// five-sided deck of 1,670 m2. The decks' old layout drew 36 bays on
    /// it (one double row); real rows on both sides of each aisle fit far
    /// more, in every shape.
    #[test]
    fn odd_shapes_pack_rows_on_both_sides_of_each_aisle() {
        let deck = vec![Vec2::new(37.58, 865.0), Vec2::new(53.42, 844.82), Vec2::new(84.98, 844.82), Vec2::new(100.85, 857.63), Vec2::new(100.46, 858.75), Vec2::new(100.06, 861.07), Vec2::new(57.71, 888.8)];
        let n = bays_in(&deck, 1.8).len();
        assert!(n >= 52, "{n} bays on the flagged deck (36 before)");
        // Each shape fills at least 60% of what its area could hold at
        // 20 m2 a bay with its aisle share (2.5 x 5 m and half a 6 m aisle).
        let slanting = {
            let (d, n) = (Vec2::from_angle(0.6), Vec2::from_angle(0.6).perp());
            vec![Vec2::ZERO, d * 80.0 + n * 4.0, d * 80.0 + n * 24.0, n * 22.0]
        };
        let shapes: Vec<(&str, Vec<Vec2>)> = vec![
            ("rectangle", rect(60.0, 38.0)),
            ("deck", deck),
            ("wedge", vec![Vec2::ZERO, Vec2::new(70.0, 0.0), Vec2::new(70.0, 14.0), Vec2::new(0.0, 40.0)]),
            ("slanting", slanting),
            ("L", vec![Vec2::ZERO, Vec2::new(50.0, 0.0), Vec2::new(50.0, 20.0), Vec2::new(22.0, 20.0), Vec2::new(22.0, 48.0), Vec2::new(0.0, 48.0)]),
            ("narrow", rect(44.0, 13.0)),
        ];
        for (name, poly) in shapes {
            let area = crate::geom::polygon_area(&poly).abs();
            let b = bays_in(&poly, EDGE);
            let fill = b.len() as f32 * 20.0 / area;
            println!("{name}: {} bays in {area:.0} m2 ({fill:.2})", b.len());
            assert!(fill >= if name == "narrow" { 0.45 } else { 0.6 }, "{name}: {} bays in {area:.0} m2 ({fill:.2})", b.len());
            for (i, (p, _)) in b.iter().enumerate() {
                assert!(crate::geom::point_in_polygon(*p, &poly), "{name}");
                for (q, _) in &b[i + 1..] {
                    assert!(p.distance(*q) > BAY_W * 0.99, "{name}: {p} {q}");
                }
            }
        }
        // Deterministic.
        assert_eq!(bays_in(&rect(60.0, 38.0), EDGE), bays_in(&rect(60.0, 38.0), EDGE));
    }

    /// [r38-traffic] (audit item 74) Every mall's bays stand on its lot,
    /// clear of the shops and of each other, on straight and slanted sites.
    #[test]
    fn mall_bays_stand_clear_of_the_shops_on_the_lot() {
        use crate::estate::Form;
        let slant = vec![Vec2::new(-34.0, -28.0), Vec2::new(30.0, -20.0), Vec2::new(36.0, 30.0), Vec2::new(-30.0, 26.0)];
        for (form, polys) in [(Form::StripMall, vec![rect(34.0, 32.0), slant.clone()]), (Form::Mall, vec![rect(60.0, 56.0), slant.clone()]), (Form::MegaMall, vec![rect(110.0, 80.0), rect(70.0, 100.0)])] {
            for poly in polys {
                let m = mall_site(form, &poly).expect("a site");
                println!("{form:?}: {} bays out front, {} a deck, {} spaces", m.bays.len(), m.deck_bays.len(), m.spaces());
                assert!(m.bays.len() >= 8, "{form:?}: {}", m.bays.len());
                assert_eq!(m.deck.is_some(), form == Form::MegaMall);
                for (i, (p, _)) in m.bays.iter().enumerate() {
                    assert!(crate::geom::point_in_polygon(*p, &poly));
                    assert!(p.y + 2.0 < m.block.0.y, "{form:?}: a bay at {p} in the shops {:?}", m.block);
                    assert!(m.bays[i + 1..].iter().all(|(q, _)| p.distance(*q) > BAY_W * 0.99));
                }
            }
        }
        assert!(mall_site(Form::Tower, &rect(60.0, 56.0)).is_none());
    }
}
