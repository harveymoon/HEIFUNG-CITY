//! The car ferry: double-ended, the car deck open from end to end between two
//! narrow casings, a ramp raised at either end, and over the middle of it a
//! deck for those on foot. Hull, deck and lanes are the same wherever it
//! sails; what stands over them is built and painted as the district builds.

use super::decks::*;
use super::hull::*;
use super::kit::*;
use super::model::*;
use super::sheet::*;
use super::{plating, CAR_QUAY, PIER};
use crate::color::{mix, mul, rgba};
use crate::hash::hash2;
use crate::surface::{Lod, Surface};
use glam::Vec3;
use nd_sim::livery::{Livery, Paint};
use std::f32::consts::PI;

/// The deck the cars stand on, the floor of the one over it (a truck goes
/// under), its ceiling.
const DECK: f32 = 1.95;
const SALOON: f32 = 6.55;
const CEILING: f32 = 8.95;
/// Half the length of the deck over the cars, and of its roof.
const REACH: f32 = 16.0;
/// The casings, from the lanes out, and their pieces along the boat: the way
/// aboard is between two of them, with the stairs up.
const CASING: [f32; 2] = [5.62, 6.72];
const PIECES: [[f32; 2]; 3] = [[-14.4, -12.2], [-7.0, 7.0], [12.2, 14.4]];
/// Where people come aboard: by the gate toward the shore. The other end's is
/// past the end of the pier.
const GATE: f32 = -super::CAR_GATE;
/// The middles of the lanes from the boat's.
const LANES: [f32; 4] = [-4.15, -1.40, 1.40, 4.15];

fn hull() -> Hull {
    let end = End { full: 6.5, round: 0.62, square: 0.60, rake: 2.4, rise: 0.16 };
    Hull { len: 53.0, beam: 13.8, draft: 2.6, deck: DECK, waist: 0.88, bow: end, stern: end }
}

pub(super) fn car_ferry(l: Livery, p: &Paint) -> BoatModel {
    let mut b = BoatModel::default();
    let h = hull();
    let pale = mul(p.upper, 0.95);
    let dark = mix(p.body, [0.10, 0.10, 0.10], 0.35);
    let plates = plating(l);
    h.clad(b.geo.part(plates), 56, &bands(&h, mul(p.accent, 0.42), p.trim, p.body), Grain::Up, Wear { grime: 0.8, streak: RUST, seed: 0xCA4F });
    fitted(&mut b.geo, Surface::Trim, |m| h.strake(m, 56, -0.42, 0.36, 0.12, mul(RUBBER, 1.4)));

    // ── the car deck ──
    let plate_gray = [0.145, 0.150, 0.150];
    // (Flat from end to end, whatever the rail does.)
    let edge = |s: f32| -> Vec<Vec3> { (0..=44).map(|k| -26.3 + 52.6 * k as f32 / 44.0).map(|x| Vec3::new(x, DECK + 0.02, (h.half(x) - 0.06) * s)).collect() };
    // (Coated with grit, so nobody slips.)
    span(b.geo.part(Surface::RoofFelt), &edge(1.0), &edge(-1.0), 4, 0.03, Vec3::Y, plate_gray);
    b.geo.lod(Lod::Near, |g| {
        // Rubber where the wheels roll.
        for z in LANES.iter().flat_map(|z| [z - 0.78, z + 0.78]) {
            let rows: Vec<Vec<Vec3>> = [-24.6f32, -20.0, 20.0, 24.6].iter().map(|x| [-0.24f32, 0.0, 0.24].iter().map(|k| Vec3::new(*x, DECK + 0.058, z + k)).collect()).collect();
            sheet(g.part(Surface::RoofFelt), &rows, Grain::Along, |_| Vec3::Y, |_, r, c| mul(plate_gray, if c == 1 && (1..3).contains(&r) { 0.62 } else { 1.0 }));
        }
        let m = g.part(Surface::Matte);
        // The lanes' lines, dashed; a yellow edge before the ramps.
        for z in [-2.78f32, 0.0, 2.78] {
            for k in 0..17 {
                let x = -24.0 + 3.0 * k as f32;
                m.decal(Vec3::new(x, DECK + 0.058, z), Vec3::X, Vec3::Z, 1.7, 0.11, Vec3::Y, rgba([0.62, 0.62, 0.58]));
            }
        }
        for e in [-1.0f32, 1.0] {
            m.decal(Vec3::new(25.3 * e, DECK + 0.058, 0.0), Vec3::Z, Vec3::X, 8.4, 0.22, Vec3::Y, rgba([0.62, 0.44, 0.05]));
        }
    });
    for z in LANES {
        b.lanes.push([Vec3::new(24.9, DECK + 0.05, z), Vec3::new(-24.9, DECK + 0.05, z)]);
    }
    for s in [1.0f32, -1.0] {
        // The side, open where people come aboard.
        for (x0, x1) in [(-24.6f32, -GATE - 0.8), (-GATE + 0.8, GATE - 0.8), (GATE + 0.8, 24.6)] {
            let line = h.side(s, x0, x1, 0.03, 0.0, 1.1);
            plate(&mut b.geo, plates, &line, 1.05, 0.09, Grain::Up, [p.body, mix(p.body, [0.5; 3], 0.5)]);
            fitted(&mut b.geo, Surface::Trim, |m| bar(m, &moved(&line, -0.045, 0.0), 0.17, 1.05, 0.05, dark));
        }
        let gate = Vec3::new(GATE, DECK + 0.03, h.half(GATE) * s);
        gangway(&mut b, gate.with_x(-GATE), -0.9, CAR_QUAY, PIER, p.wood, p.trim);
        super::kit::gate(&mut b, gate, None);
        casing(&mut b, s, p, pale, plates);
    }
    scuppers(&mut b, &h, plates, [-23.0, 25.0], 3.3, 0.44, RUST, 0x5C0);
    for e in [-1.0f32, 1.0] {
        ramp(&mut b, &h, e, p, dark, plates);
        for s in [-1.0f32, 1.0] {
            bitts(&mut b, Vec3::new(e * 23.4, DECK + 0.05, s * 5.85), 0.0);
        }
    }

    // ── the deck over it ──
    let wide = |x: f32| 6.86 - 0.55 * ((x.abs() - 12.0) / 4.0).max(0.0).powi(2);
    let plan = Plan { x: [-REACH, REACH], ends: [(1.5, 0.0); 2], wide: &wide };
    let outline = plan.line(SALOON);
    let cover = if l == Livery::Glass { Surface::RoofFelt } else { Surface::Wood };
    plan.deck(&mut b, SALOON, 0.34, &[], (cover, mul(p.wood, 0.75)), p.body, mul(pale, 0.8));
    // Beams under it, from casing to casing.
    b.geo.lod(Lod::Near, |g| {
        for k in 0..7 {
            g.part(Surface::Matte).boxed(Vec3::new(-12.0 + 4.0 * k as f32, SALOON - 0.47, 0.0), Vec3::new(0.20, 0.26, 11.3), 0.0, rgba(mul(pale, 0.75)));
        }
    });
    for e in [1.0f32, -1.0] {
        for z in [-4.2f32, -2.5, -0.8, 0.9, 2.6, 4.3] {
            stand(&mut b, Vec3::new(e * (REACH - 0.62 - 0.020 * z * z), SALOON, z), Vec3::X * e);
        }
        for s in [-1.0f32, 1.0] {
            stand(&mut b, Vec3::new(e * 13.4, SALOON, s * (wide(13.4) - 0.45)), Vec3::Z * s);
        }
    }
    let over = Over { outline, wide: &wide, pale };
    let (half, mid) = match l {
        Livery::Kowloon => over.open(&mut b, p),
        Livery::Harbor => over.awning(&mut b, p),
        Livery::Steam => over.steam(&mut b, p),
        Livery::Empire => over.pilothouses(&mut b, p),
        Livery::Glass => over.glass(&mut b, p),
        Livery::Solar => over.cells(&mut b, p),
        Livery::Neon => over.signs(&mut b, p),
        Livery::Patchwork => over.boxes(&mut b, p),
        Livery::Plain => over.house(&mut b, p),
    };

    // ── lamps ──
    lamps(&mut b, &[-12.0, -4.0, 4.0, 12.0], &[-2.8, 2.8], SALOON - 0.35, DECK + 0.05, [-5.5, 5.5], [[0.16; 3], pale], p.lamp, 0.160, &[-9.0, 9.0]);
    lamps(&mut b, &[mid - 8.4, mid, mid + 8.4], &[-3.0, 3.0], CEILING - 0.02, SALOON + 0.02, [-half, half], [p.wood, pale], p.lamp, 0.056, &[mid - 6.3, mid + 6.3]);
    b
}

/// How far the roofed part of the deck over the cars reaches.
const HOUSE: f32 = 12.4;
/// Where a roof's crown lies when it is one plate over the ceiling.
const CROWN: f32 = CEILING + 0.26;

/// The deck over the cars, to be built on: its outline and half its width.
/// Each of its kinds says how far to each side its lamps light it, and how
/// far from the boat's middle the middle one hangs.
struct Over<'a> {
    outline: Vec<Vec3>,
    wide: &'a dyn Fn(f32) -> f32,
    pale: Rgb,
}

impl Over<'_> {
    fn plan(&self, reach: f32, inset: f32) -> Vec<Vec3> {
        Plan { x: [-reach, reach], ends: [(1.5, 0.0); 2], wide: &|x| (self.wide)(x) - inset }.line(SALOON)
    }

    fn side(&self, s: f32) -> Vec<Vec3> {
        Plan { x: [-REACH, REACH], ends: [(1.5, 0.0); 2], wide: self.wide }.side(s, [-HOUSE, HOUSE], 0.12, SALOON)
    }

    fn rows(&self, b: &mut BoatModel, reach: f32, half: f32, p: &Paint) {
        let sit = Rows { x: [-reach, reach], pitch: 1.36, aisles: &[-1.9, 1.9], aisle: 1.1, clear: &[] };
        benches(b, &sit, &|_| SALOON + 0.02, &|x| ((self.wide)(x) - 0.06).min(half) - 0.25, p.wood, mix(p.body, [0.10; 3], 0.35));
    }

    /// A solid rail all around the deck.
    fn parapet(&self, b: &mut BoatModel, p: &Paint, wood: Rgb) {
        plate(&mut b.geo, Surface::Trim, &moved(&self.outline, -0.03, 0.0), 0.90, 0.06, Grain::Along, [p.upper, mul(p.upper, 0.95)]);
        fitted(&mut b.geo, Surface::Trim, |m| bar(m, &moved(&self.outline, -0.06, 0.0), 0.14, 0.90, 0.05, wood));
    }

    fn rails(&self, b: &mut BoatModel, p: &Paint) {
        rail(&mut b.geo, &moved(&self.outline, -0.08, 0.0), 1.05, 4, 1.9, p.trim, p.wood);
    }

    /// The closed saloon in the middle of it, its roof out over the rails.
    fn saloon(&self, b: &mut BoatModel, w: Wall, p: &Paint) -> f32 {
        house(b, &self.plan(HOUSE, 1.0), &w, mul(p.wood, 0.7));
        self.rows(b, HOUSE - 1.6, 5.2, p);
        roof(&mut b.geo, Surface::Matte, &moved(&self.plan(HOUSE + 0.9, 0.6), 0.0, CEILING - SALOON), 0.10, 0.14, 0.16, [0.56, 0.58, 0.56], p.body, mul(self.pale, 0.95));
        5.2
    }

    fn walls(&self, surface: Surface, p: &Paint) -> Wall {
        Wall { sill: 0.88, head: 1.95, top: CEILING - SALOON, pane: 1.35, surface, grain: Grain::Up, paint: p.upper, frame: p.trim, inside: mul(p.upper, 0.9), lamp: mul(p.lamp, 0.55) }
    }

    fn rafts(&self, b: &mut BoatModel, xs: &[f32]) {
        for x in xs {
            for s in [-1.0f32, 1.0] {
                raft(&mut b.geo, Vec3::new(*x, CROWN - 0.22, 4.6 * s), 0.0);
            }
        }
    }

    /// Kowloon: posts, canvas, a wheelhouse at each end, two funnels abreast.
    fn open(&self, b: &mut BoatModel, p: &Paint) -> (f32, f32) {
        self.parapet(b, p, p.wood);
        for s in [1.0f32, -1.0] {
            let line = self.side(s);
            let at = posts(&mut b.geo, &line, 1.77, [0.90, CEILING - SALOON - 0.01], 0.12, p.trim);
            for w in at.windows(2).skip(1).step_by(3) {
                life_ring(&mut b.geo, (w[0] + w[1]) * 0.5 + Vec3::new(0.0, 0.47, 0.095 * s), Vec3::Z * s);
            }
            blinds(b, &line, 1.77, CEILING - 0.03, 0.92, p.canvas, 41);
            fitted(&mut b.geo, Surface::Trim, |m| bar(m, &line, 0.14, CEILING - SALOON - 0.18, 0.18, p.upper));
        }
        self.rows(b, HOUSE - 1.6, 6.3, p);
        roof(&mut b.geo, Surface::Matte, &moved(&self.plan(HOUSE + 0.9, -0.02), 0.0, CEILING - SALOON), 0.10, 0.14, 0.16, [0.56, 0.58, 0.56], p.body, mul(self.pale, 0.95));
        for f in [1.0f32, -1.0] {
            wheelhouse_at(b, 9.6 * f, f, p);
        }
        for s in [-1.0f32, 1.0] {
            funnel(b, Vec3::new(0.0, CROWN - 0.16, 3.3 * s), [0.62 * 1.55, 0.62], 2.2, 0.0, [p.body, p.upper]);
        }
        self.rafts(b, &[-7.4, 2.6, 4.2]);
        masthead(b, 9.2, p);
        (6.3, 0.0)
    }

    /// The town with no look of its own: a steel house, one wheelhouse.
    fn house(&self, b: &mut BoatModel, p: &Paint) -> (f32, f32) {
        self.rails(b, p);
        let half = self.saloon(b, self.walls(Surface::Matte, p), p);
        wheelhouse_at(b, 9.6, 1.0, p);
        for s in [-1.0f32, 1.0] {
            funnel(b, Vec3::new(-5.2, CROWN - 0.16, 3.3 * s), [0.62, 0.45], 1.9, 0.0, [p.accent, p.accent]);
        }
        self.rafts(b, &[-9.0, -7.4, 2.6, 4.2]);
        masthead(b, 8.9, p);
        (half, 0.0)
    }

    /// Harbor: a striped awning over the whole deck, a varnished wheelhouse
    /// on its own legs, flags from end to end.
    fn awning(&self, b: &mut BoatModel, p: &Paint) -> (f32, f32) {
        self.parapet(b, p, p.wood);
        let eave = CEILING - 0.25;
        let edge = |s: f32| -> Vec<Vec3> { (0..=18).map(|k| -13.6 + 21.4 * k as f32 / 18.0).map(|x| Vec3::new(x, eave + 0.004 * (x + 3.0).powi(2), ((self.wide)(x) + 0.04) * s)).collect() };
        awning(&mut b.geo, &edge(1.0), &edge(-1.0), 0.80, 0.95, [p.canvas, p.upper], 0.30);
        for s in [1.0f32, -1.0] {
            let m = b.geo.part(Surface::Trim);
            for q in edge(s).into_iter().step_by(2) {
                let z = q.z - 0.14 * s;
                m.boxed_open(Vec3::new(q.x, (SALOON + 0.9 + q.y) * 0.5, z), Vec3::new(0.10, q.y - SALOON - 0.9, 0.10), 0.0, rgba(p.upper));
            }
            for k in 0..5 {
                life_ring(&mut b.geo, Vec3::new(-11.0 + 5.4 * k as f32, SALOON + 0.47, ((self.wide)(0.0) - 0.03) * s), Vec3::Z * s);
            }
        }
        benches(b, &Rows { x: [-12.0, 6.6], pitch: 1.36, aisles: &[-1.9, 1.9], aisle: 1.1, clear: &[] }, &|_| SALOON + 0.02, &|x| (self.wide)(x) - 0.45, p.wood, mix(p.body, [0.1; 3], 0.4));
        let wall = Wall { sill: 0.98, head: 2.00, top: 2.24, pane: 0.8, surface: Surface::Siding, grain: Grain::Up, paint: mul(p.wood, 1.2), frame: p.upper, inside: mul(p.wood, 1.1), lamp: mul(p.lamp, 0.4) };
        wheelhouse(b, &Cab { x: 10.4, face: 1.0, size: [3.2, 3.9, 0.55], foot: SALOON, floor: CEILING + 0.20, wall, over: 0.34, roof: [p.upper, p.accent], helm: true }, p.wood);
        let head = Vec3::new(6.4, 14.0, 0.0);
        pole(b.geo.part(Surface::Trim), (Vec3::new(6.6, SALOON, 0.0), 0.15), (head, 0.07), 7, mul(p.wood, 1.15));
        mast(&mut b.geo, head - Vec3::Y * 0.06, 0.10, 0.03, p.trim);
        // Flags aft over the awning, forward over the wheelhouse.
        let (aft, brow) = (Vec3::new(-14.3, 10.7, 0.0), Vec3::new(12.1, 12.4, 0.0));
        let on = stood(&b.geo, brow - Vec3::Y * 0.8, 0.4);
        let m = b.geo.part(Surface::Trim);
        rod(m, Vec3::new(-14.2, SALOON, 0.0), aft, 0.045, 6, p.wood);
        rod(m, on, brow, 0.030, 6, p.wood);
        for (a, z, sag) in [(head, aft, 0.6), (head, brow, 0.35), (brow, Vec3::new(15.6, SALOON + 1.0, 0.0), 0.30)] {
            super::harbor::bunting(b, a, z, sag, &super::harbor::flags(p));
        }
        side_lights(&mut b.geo, 10.6, CEILING + 2.72, 2.06);
        (6.3, -2.9)
    }

    /// Steam: paddle boxes at the sides, the beam of the engine over the
    /// roof, two tall thin funnels, a promenade about them.
    fn steam(&self, b: &mut BoatModel, p: &Paint) -> (f32, f32) {
        self.rails(b, p);
        let half = self.saloon(b, self.walls(Surface::Siding, p), p);
        for s in [-1.0f32, 1.0] {
            super::steam::paddle_box(b, s, &super::steam::Wheel { axle: Vec3::new(0.0, 1.75, 0.0), r: 4.0, out: [6.30, 6.93] }, p);
            funnel(b, Vec3::new(-5.6, CROWN - 0.16, 2.75 * s), [0.50, 0.50], 4.5, 0.10, [p.accent, [0.62, 0.36, 0.10]]);
            cowl(&mut b.geo, Vec3::new(-8.6, CROWN - 0.10, 2.9 * s), 1.4, 0.24, 0.0, p.upper, p.accent);
        }
        let top = moved(&self.plan(HOUSE + 0.4, 1.2), 0.0, CEILING - SALOON + 0.16);
        rail(&mut b.geo, &top, 1.0, 3, 1.9, p.upper, p.wood);
        // A raised roof with small lights down the middle of the saloon, the
        // engine's beam over it, people walking about it.
        let lantern = Wall { sill: 0.42, head: 0.82, top: 1.0, pane: 0.85, surface: Surface::Siding, grain: Grain::Along, paint: p.upper, frame: p.trim, inside: p.upper, lamp: mul(p.lamp, 0.5) };
        let line = round_rect([-11.6, 6.6], 3.3, 0.25, CROWN - 0.10);
        house(b, &line, &lantern, mul(self.pale, 0.9));
        roof(&mut b.geo, Surface::Matte, &moved(&line, 0.0, 1.0), 0.22, 0.08, 0.14, [0.42, 0.40, 0.35], p.trim, mul(self.pale, 0.9));
        super::steam::walking_beam(b, Vec3::new(0.9, CROWN + 1.05, 0.0), 2.6, 3.7, p);
        for s in [-1.0f32, 1.0] {
            for x in [-10.6f32, -2.6, 2.8, 10.9] {
                stand(b, Vec3::new(x, CEILING + 0.17, 5.05 * s), Vec3::Z * s);
            }
        }
        let wall = Wall { sill: 0.95, head: 1.95, top: 2.18, pane: 0.62, surface: Surface::Siding, grain: Grain::Up, paint: mul(p.wood, 1.35), frame: mul(p.wood, 1.7), inside: p.wood, lamp: mul(p.lamp, 0.4) };
        wheelhouse(b, &Cab { x: 8.6, face: 1.0, size: [3.0, 3.2, 0.7], foot: CROWN - 0.10, floor: CROWN + 0.30, wall, over: 0.26, roof: [[0.42, 0.40, 0.35], p.trim], helm: true }, p.wood);
        pole(b.geo.part(Surface::Trim), (Vec3::new(6.3, CROWN + 0.9, 0.0), 0.12), (Vec3::new(6.0, 13.9, 0.0), 0.06), 7, mul(p.wood, 1.2));
        mast(&mut b.geo, Vec3::new(6.0, 13.85, 0.0), 0.2, 0.03, p.trim);
        side_lights(&mut b.geo, 8.8, CROWN + 2.76, 1.64);
        (half, 0.0)
    }

    /// Empire: a round pilothouse high at each end, one fat stack between.
    fn pilothouses(&self, b: &mut BoatModel, p: &Paint) -> (f32, f32) {
        self.rails(b, p);
        let half = self.saloon(b, Wall { sill: 0.92, head: 2.05, pane: 0.95, ..self.walls(Surface::Siding, p) }, p);
        let edge = moved(&self.plan(HOUSE + 0.7, 0.8), 0.0, CEILING - SALOON + 0.16);
        rail(&mut b.geo, &edge, 1.0, 3, 2.0, p.trim, p.trim);
        for f in [1.0f32, -1.0] {
            let wall = Wall { sill: 1.0, head: 2.0, top: 2.26, pane: 0.6, surface: Surface::Siding, grain: Grain::Up, paint: p.upper, frame: p.trim, inside: mul(p.wood, 1.1), lamp: mul(p.lamp, 0.45) };
            wheelhouse(b, &Cab { x: 9.4 * f, face: f, size: [3.2, 3.2, 1.35], foot: CROWN - 0.10, floor: CROWN + 1.25, wall, over: 0.30, roof: [mul(p.accent, 0.75), p.trim], helm: f > 0.0 }, p.wood);
        }
        let (at, tall) = (Vec3::new(0.0, CROWN - 0.16, 0.0), 14.0 - CROWN + 0.16);
        let rings = [(0.0, 1.62, 1.62, SOOT), (0.3, 1.42, 1.42, p.body), (tall * 0.44, 1.40, 1.40, p.trim), (tall * 0.49, 1.40, 1.40, p.accent), (tall * 0.72, 1.38, 1.38, p.trim), (tall * 0.77, 1.38, 1.38, SOOT), (tall - 0.24, 1.36, 1.36, SOOT), (tall - 0.23, 1.46, 1.46, SOOT), (tall, 1.46, 1.46, SOOT)];
        stack(b.geo.part(Surface::Rust), at, 0.0, &rings, 0.12, 24);
        for (x, s) in [(3.6f32, 1.0f32), (-3.6, -1.0), (3.6, -1.0), (-3.6, 1.0)] {
            cowl(&mut b.geo, Vec3::new(x, CROWN - 0.10, 1.9 * s), 1.5, 0.27, if x > 0.0 { 0.0 } else { PI }, mix(p.upper, p.trim, 0.3), p.accent);
        }
        self.rafts(b, &[-5.6, 5.6]);
        mast(&mut b.geo, Vec3::new(6.4, CROWN - 0.1, 0.0), 14.0 - CROWN + 0.1, 0.07, p.trim);
        side_lights(&mut b.geo, 9.0, CROWN + 3.80, 1.68);
        (half, 0.0)
    }

    /// Glass: one long cabin with a swept nose, the bridge a pod on it.
    fn glass(&self, b: &mut BoatModel, p: &Paint) -> (f32, f32) {
        self.rails(b, p);
        let y = super::glass::Shell { x: [-11.6, 14.6], nose: 7.4, rake: 4.2, wide: 5.7, foot: SALOON, pane: [0.5, 2.55], wing: 3.4, bridge: 5.2 }.build(b, p);
        benches(b, &Rows { x: [-9.8, 8.6], pitch: 1.12, aisles: &[-1.9, 1.9], aisle: 1.1, clear: &[] }, &|_| SALOON + 0.03, &|_| 5.3, mix(p.accent, p.trim, 0.45), p.trim);
        let tip = super::glass::arch(b, Vec3::new(-7.6, y + 0.06, 5.0), 4.3, p);
        mast(&mut b.geo, Vec3::new(-7.6 - 2.3 * 4.3 / 2.66, tip, 0.0), (14.05 - tip).max(0.4), 0.05, p.trim);
        side_lights(&mut b.geo, 4.8, y + 0.36, 1.34);
        (5.4, 0.0)
    }

    /// Solar: one flat roof of cells the length of the deck on forked posts.
    fn cells(&self, b: &mut BoatModel, p: &Paint) -> (f32, f32) {
        self.parapet(b, p, p.wood);
        let (reach, eave, y) = ([-14.6f32, 13.4f32], 6.80f32, CEILING);
        for s in [1.0f32, -1.0] {
            let m = b.geo.part(Surface::Trim);
            for k in 0..8 {
                let x = reach[0] + 1.6 + (reach[1] - reach[0] - 3.2) * k as f32 / 7.0;
                let foot = Vec3::new(x, SALOON + 0.02, ((self.wide)(x) - 0.20) * s);
                let knee = Vec3::new(x, SALOON + 1.35, foot.z - 0.05 * s);
                m.beam(foot, knee, 0.20, rgba(p.wood));
                for e in [-1.0f32, 1.0] {
                    m.beam(knee, Vec3::new(x + 1.4 * e, y - 0.12, 6.35 * s), 0.15, rgba(p.wood));
                }
                m.beam(knee, Vec3::new(x, y - 0.12, 4.2 * s), 0.14, rgba(p.wood));
            }
            for z in [6.35f32, 4.2] {
                m.beam(Vec3::new(reach[0] + 0.2, y - 0.10, z * s), Vec3::new(reach[1] - 0.2, y - 0.10, z * s), 0.18, rgba(mul(p.wood, 0.95)));
            }
            for (k, x) in [-12.8f32, -8.2, -3.4, 1.4, 6.0, 11.2].into_iter().enumerate() {
                super::solar::hanging(b, [x - 1.5, x + 1.5], (eave - 0.26) * s, y + 0.18, mul(p.accent, 0.85 + 0.12 * (k % 3) as f32), k as u64);
            }
            for x in [-10.0f32, -5.0, 0.0, 5.0, 10.0] {
                super::solar::trough(b, Vec3::new(x, SALOON + 0.02, ((self.wide)(x) - 0.42) * s), mul(p.wood, 0.7), mul(p.accent, 1.1));
            }
            super::solar::windmill(b, Vec3::new(reach[0] + 1.4, y + 0.18, 4.4 * s), 4.8, 1.35, p.upper);
        }
        let plan = Plan { x: reach, ends: [(0.05, 1.0); 2], wide: &|_| eave };
        plan.deck(b, y + 0.18, 0.18, &[], (Surface::RoofFelt, mul(p.upper, 0.8)), p.trim, mul(p.wood, 1.05));
        super::solar::cells(b, reach, &[-5.45, -3.78, -2.11, 2.11, 3.78, 5.45], y + 0.18, 13);
        self.rows(b, HOUSE - 1.6, 6.0, p);
        let wall = Wall { sill: 1.0, head: 2.05, top: 2.28, pane: 0.8, surface: Surface::Siding, grain: Grain::Up, paint: p.wood, frame: p.trim, inside: mul(p.wood, 1.05), lamp: mul(p.lamp, 0.45) };
        wheelhouse(b, &Cab { x: 8.8, face: 1.0, size: [3.2, 3.7, 0.7], foot: y + 0.18, floor: y + 0.40, wall, over: 0.30, roof: [mul(p.accent, 0.8), p.wood], helm: true }, p.wood);
        super::solar::hanging(b, [7.6, 9.8], 1.5, y + 2.80, p.accent, 9);
        mast(&mut b.geo, Vec3::new(8.0, y + 2.7, 0.0), 1.6, 0.06, p.wood);
        side_lights(&mut b.geo, 9.0, y + 1.18, 1.88);
        (6.0, 0.0)
    }

    /// Neon: lanterns under the eaves, a sign the length of the roof, nets of
    /// bulbs down to both ends.
    fn signs(&self, b: &mut BoatModel, p: &Paint) -> (f32, f32) {
        self.rails(b, p);
        neon(&mut b.geo, &moved(&self.outline, 0.03, -0.20), 0.036, p.signs[1]);
        neon(&mut b.geo, &moved(&self.outline, -0.08, 1.10), 0.026, p.signs[3]);
        let half = self.saloon(b, Wall { sill: 0.62, head: 2.10, pane: 1.1, ..self.walls(Surface::Trim, p) }, p);
        let eave = moved(&self.plan(HOUSE + 0.9, 0.6), 0.04, CEILING - SALOON - 0.02);
        super::neon::lanterns(b, &eave, 1.7, 0x4E1);
        neon(&mut b.geo, &moved(&eave, 0.10, 0.10), 0.036, p.signs[0]);
        wheelhouse_at(b, 9.6, 1.0, p);
        neon(&mut b.geo, &moved(&round_house(9.6, 3.2, 3.7, 1.0, 0.55, CROWN + 2.43), 0.28, 0.0), 0.030, p.signs[2]);
        let (from, to, lo, hi) = (-9.4f32, 6.2f32, 11.5f32, 13.3f32);
        for x in [from + 0.8, -4.2, 1.0, to - 0.8] {
            for s in [-1.0f32, 1.0] {
                b.geo.part(Surface::Matte).beam(Vec3::new(x, CROWN - 0.1, 0.9 * s), Vec3::new(x, hi - 0.1, 0.24 * s), 0.12, rgba(mul(p.trim, 0.7)));
            }
        }
        super::neon::sign(b, [from, to], [lo, hi], p);
        let head = Vec3::new(7.1, 13.95, 0.0);
        pole(b.geo.part(Surface::Matte), (Vec3::new(7.1, CROWN - 0.1, 0.0), 0.10), (head, 0.05), 6, mul(p.trim, 0.7));
        mast(&mut b.geo, head - Vec3::Y * 0.05, 0.10, 0.03, p.trim);
        for s in [-1.0f32, 1.0] {
            for x in [15.4f32, 12.6] {
                bulbs(&mut b.geo, head, Vec3::new(x, SALOON + 1.05, if x > 15.0 { 1.6 } else { (self.wide)(x) - 0.2 } * s), 0.7, 0.52, [2.4, 1.6, 0.7]);
            }
            bulbs(&mut b.geo, Vec3::new(from, hi, 0.1 * s), Vec3::new(-15.4, SALOON + 1.05, 1.8 * s), 0.7, 0.52, [2.4, 1.6, 0.7]);
        }
        side_lights(&mut b.geo, 10.0, CROWN + 2.66, 1.88);
        (half, 0.0)
    }

    /// Patchwork: freight containers for saloons, a tarp between them, the
    /// wheel in one set across on top.
    fn boxes(&self, b: &mut BoatModel, p: &Paint) -> (f32, f32) {
        self.rails(b, p);
        let tall = 2.55f32;
        for (k, (x, s)) in [(-6.4f32, 1.0f32), (6.2, 1.0), (-6.4, -1.0), (6.2, -1.0)].into_iter().enumerate() {
            let c = super::patchwork::scrap(p, [0x1005u64, 0x1f00, 0x1101, 0x1f04][k]);
            container(b, Vec3::new(x, SALOON + 0.01, 4.15 * s), [12.0, 2.44, tall], c, true, p);
            for i in 0..9 {
                bench(b, Vec3::new(x - 4.9 + 1.22 * i as f32, SALOON + 0.05, 4.15 * s), 0.0, 1.9, 3, p.wood, STEEL);
            }
            lamps(b, &[x - 3.0, x + 3.0], &[4.15 * s], SALOON + tall - 0.08, SALOON + 0.05, [4.15 * s - 1.1, 4.15 * s + 1.1], [mul(p.wood, 0.5), c], p.lamp, 0.042, &[]);
        }
        // The tarp between them, held down at their edges.
        let y = SALOON + tall + 0.03;
        let row = |z: f32, up: f32| -> Vec<Vec3> { (0..=14).map(|k| -12.6 + 20.8 * k as f32 / 14.0).map(|x| Vec3::new(x, y + up * (1.0 - 0.18 * (x * 0.9).sin().powi(2)), z)).collect() };
        let cloth: Vec<Vec<Vec3>> = [(-3.5f32, 0.0f32), (-1.8, 0.42), (0.0, 0.62), (1.8, 0.42), (3.5, 0.0)].iter().map(|(z, up)| row(*z, *up)).collect();
        sheet(b.geo.part(Surface::Tarp), &cloth, Grain::Along, |_| Vec3::Y, |_, _, _| p.canvas);
        let under: Vec<Vec<Vec3>> = cloth.iter().map(|r| moved(r, 0.0, -0.02)).collect();
        sheet(b.geo.part(Surface::Tarp), &under, Grain::Along, |_| -Vec3::Y, |_, _, _| mul(p.canvas, 0.6));
        benches(b, &Rows { x: [-11.4, 10.8], pitch: 1.4, aisles: &[0.0], aisle: 1.3, clear: &[] }, &|_| SALOON + 0.02, &|_| 2.5, p.wood, STEEL);
        // The wheel's box, one cut short, set across over the bow end.
        let floor = SALOON + tall + 0.02;
        let c = super::patchwork::scrap(p, 0x1905);
        let wall = Wall { sill: 1.0, head: 1.95, top: 2.45, pane: 1.3, surface: Surface::Container, grain: Grain::Up, paint: c, frame: p.upper, inside: mul(c, 0.7), lamp: mul(p.lamp, 0.35) };
        wheelhouse(b, &Cab { x: 9.6, face: 1.0, size: [2.5, 6.4, 0.02], foot: floor, floor, wall, over: 0.06, roof: [mul(c, 0.8), mul(c, 0.7)], helm: true }, p.wood);
        container(b, Vec3::new(-7.4, floor, -4.1), [6.06, 2.44, tall], super::patchwork::scrap(p, 0x1206), false, p);
        for (x, z, h, r) in [(-3.6f32, 4.0f32, 4.4f32, 0.30f32), (-3.0, 4.7, 3.6, 0.22)] {
            let foot = Vec3::new(x, floor - 0.05, z);
            swept(b.geo.part(Surface::Rust), &[(foot, r), (foot + Vec3::Y * h * 0.6, r), (foot + Vec3::new(-0.25, h, 0.0), r)], 11, [0.12, 0.085, 0.065]);
        }
        mast(&mut b.geo, Vec3::new(8.8, floor + 2.5, -1.8), 14.0 - floor - 2.5, 0.05, STEEL);
        side_lights(&mut b.geo, 9.6, floor + 0.78, 3.24);
        (6.0, 0.0)
    }
}

/// A freight container on a deck at `at`, and its size; `fitted` out for
/// people it has windows along both its sides.
fn container(b: &mut BoatModel, at: Vec3, [len, wide, tall]: [f32; 3], paint: Rgb, fitted: bool, p: &Paint) {
    if !fitted {
        b.geo.part(Surface::Container).boxed(at + Vec3::Y * tall * 0.5, Vec3::new(len, tall, wide), 0.0, rgba(paint));
        return;
    }
    let (x, z) = (len * 0.5, wide * 0.5);
    let ring = [Vec3::new(x, 0.0, z), Vec3::new(x, 0.0, -z), Vec3::new(-x, 0.0, -z), Vec3::new(-x, 0.0, z)].map(|q| q + at);
    let out = [Vec3::X, -Vec3::Z, -Vec3::X, Vec3::Z];
    b.geo.part(Surface::Container).cap(&ring.map(|q| q + Vec3::Y * tall), Vec3::Y, rgba(mul(paint, 0.9)));
    b.geo.part(Surface::Trim).cap(&ring.map(|q| q + Vec3::Y * (tall - 0.05)), -Vec3::Y, rgba(mul(p.upper, 0.8)));
    b.geo.part(Surface::Wood).cap(&ring.map(|q| q + Vec3::Y * 0.04), Vec3::Y, rgba(mul(p.wood, 0.5)));
    for k in 0..4 {
        let (a, e) = (ring[k], ring[(k + 1) % 4]);
        // Its long sides are cut open.
        let bands: &[[f32; 2]] = if k % 2 == 1 { &[[0.0, 0.95], [1.95, 1.0]] } else { &[[0.0, 1.0]] };
        for (i, band) in bands.iter().enumerate() {
            let lo = band[0];
            let hi = if k % 2 == 1 && i == 0 { band[1] } else { tall };
            let m = b.geo.part(Surface::Container);
            m.quad_facing([a + Vec3::Y * lo, e + Vec3::Y * lo, e + Vec3::Y * hi, a + Vec3::Y * hi], out[k], rgba(paint));
            let o = -out[k] * 0.05;
            m.quad_facing([a + Vec3::Y * lo + o, e + Vec3::Y * lo + o, e + Vec3::Y * hi + o, a + Vec3::Y * hi + o], -out[k], rgba(mul(p.upper, 0.7)));
        }
        if k % 2 == 1 {
            // (Its frames end within the end walls' thickness.)
            let (n, d) = (8, (e - a).normalize() * 0.02);
            let line: Vec<Vec3> = (0..=n).map(|i| (a + d).lerp(e - d, i as f32 / n as f32)).collect();
            windows(b, &line, 0.95, 1.95, 1.5, p.upper, mul(p.lamp, 0.45));
        }
    }
}

/// One of the two long narrow houses that carry the deck over the cars.
fn casing(b: &mut BoatModel, s: f32, p: &Paint, pale: Rgb, plates: Surface) {
    let (y0, y1) = (DECK + 0.04, SALOON - 0.34);
    let mid = (CASING[0] + CASING[1]) * 0.5 * s;
    let w = CASING[1] - CASING[0];
    for x in PIECES {
        let line = round_rect(x, w, 0.22, y0);
        let line: Vec<Vec3> = line.iter().map(|q| Vec3::new(q.x, q.y, q.z + mid)).collect();
        let away = outward(&line);
        let up = |y: f32| moved(&line, 0.0, y - y0);
        // The paint's lower part takes the knocks.
        sheet(b.geo.part(plates), &[up(y0), up(y0 + 1.25)], Grain::Up, |c| away[c], |_, _, _| p.body);
        sheet(b.geo.part(Surface::Matte), &[up(y0 + 1.25), up(y1)], Grain::Up, |c| away[c], |_, _, _| pale);
    }
    b.geo.lod(Lod::Near, |g| {
        for (k, x) in [-13.3f32, -5.9, -2.6, 2.6, 5.9, 13.3].into_iter().enumerate() {
            for f in [-1.0f32, 1.0] {
                let z = mid + f * (w * 0.5 + 0.012);
                if k % 2 == 0 {
                    // A door with a round light.
                    g.part(Surface::Matte).boxed(Vec3::new(x, y0 + 1.05, z), Vec3::new(0.82, 1.95, 0.04), 0.0, rgba(mix(p.body, p.upper, 0.35)));
                    ring(g.part(Surface::Matte), Vec3::new(x, y0 + 1.62, z + f * 0.02), Vec3::Z, 0.14, 0.03, 0.7, [12, 5], |_| p.trim);
                } else {
                    g.part(Surface::Metal).boxed(Vec3::new(x, y0 + 2.6, z), Vec3::new(1.3, 0.9, 0.05), 0.0, rgba(mul(pale, 0.7)));
                }
            }
        }
        // What runs down from the vents, and from under the deck's edge.
        let dirt = mix(pale, RUST, if plates == Surface::Rust { 0.55 } else { 0.18 });
        let mut stain = |n: u64, x: f32, y: f32, f: f32, long: f32| {
            let r = |k: u32| (n >> k & 63) as f32 / 63.0;
            let wall = |aside: f32, k: f32| {
                let at = Vec3::new(x + 0.3 * r(0) + aside, y - k * long * (0.5 + 0.5 * r(6)), mid + f * w * 0.5);
                Some(Spot { at, normal: Vec3::Z * f, tangent: [1.0, 0.0, 0.0, f], uv: [at.x, at.y], color: pale })
            };
            run(g.part(Surface::Matte), wall, 0.06 + 0.12 * r(12), dirt);
        };
        for f in [-1.0f32, 1.0] {
            for k in 0..9u64 {
                let vent = [-5.9f32, 2.6, 13.3][k as usize / 3];
                stain(hash2(0xCA51, k * 2 + u64::from(f > 0.0)), vent - 0.6 + 0.4 * (k % 3) as f32, y0 + 2.15, f, 0.85);
            }
            for (k, x) in [-14.1f32, -13.0, -6.6, -4.4, -3.2, -1.0, 0.6, 1.9, 4.4, 6.2, 12.4, 13.6].into_iter().enumerate() {
                stain(hash2(0xCA52, k as u64 * 2 + u64::from(f > 0.0)), x, y1, f, 1.3);
            }
        }
        // Hoses, a red locker, pipes.
        g.part(Surface::Matte).boxed(Vec3::new(4.2, y0 + 0.9, mid - s * (w * 0.5 + 0.12)), Vec3::new(0.7, 0.8, 0.24), 0.0, rgba([0.55, 0.05, 0.03]));
        rod(g.part(Surface::Matte), Vec3::new(-6.8, y1 - 0.4, mid - s * (w * 0.5 + 0.07)), Vec3::new(6.8, y1 - 0.4, mid - s * (w * 0.5 + 0.07)), 0.05, 6, mul(pale, 0.8));
    });
    // Up to the deck over it, beside the way aboard.
    for e in [-1.0f32, 1.0] {
        stairs(&mut b.geo, Vec3::new(e * 9.55, DECK + 0.05, mid), Vec3::new(e * 7.1, SALOON - 0.3, mid), 0.8, mul(p.wood, 0.7), p.trim);
    }
}

/// The ramp at one end, raised for the crossing.
fn ramp(b: &mut BoatModel, h: &Hull, e: f32, p: &Paint, dark: Rgb, plates: Surface) {
    let foot = Vec3::new(e * 26.15, DECK + 0.10, 0.0);
    let head = Vec3::new(e * 26.85, DECK + 3.3, 0.0);
    let w = h.half(26.2 * e).min(4.1) * 2.0;
    let out = Vec3::new(e, 0.21, 0.0).normalize();
    let up = head - foot;
    let mid = (foot + head) * 0.5;
    let m = b.geo.part(plates);
    for (f, c) in [(out, p.body), (-out, [0.17, 0.17, 0.17])] {
        let z = Vec3::Z * w * 0.5;
        let o = f * 0.05;
        m.quad_facing([foot - z + o, foot + z + o, head + z + o, head - z + o], f, rgba(c));
    }
    let m = b.geo.part(Surface::Trim);
    m.beam(foot - Vec3::Z * w * 0.5, head - Vec3::Z * w * 0.5, 0.18, rgba(dark));
    m.beam(foot + Vec3::Z * w * 0.5, head + Vec3::Z * w * 0.5, 0.18, rgba(dark));
    m.beam(head - Vec3::Z * w * 0.5, head + Vec3::Z * w * 0.5, 0.18, rgba(dark));
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Trim);
        for k in 1..5 {
            let z = Vec3::Z * w * (k as f32 / 5.0 - 0.5);
            m.beam(foot + z + out * 0.10, head + z + out * 0.10, 0.11, rgba(mul(p.body, 1.2)));
        }
        m.beam(mid - Vec3::Z * w * 0.5 + out * 0.10, mid + Vec3::Z * w * 0.5 + out * 0.10, 0.10, rgba(mul(p.body, 1.2)));
        // Hazard stripes along its lip.
        for k in 0..12 {
            let z = Vec3::Z * w * ((k as f32 + 0.5) / 12.0 - 0.5);
            m.decal(head - up * 0.06 + z + out * 0.056, Vec3::Z, up.normalize(), w / 12.0, 0.34, out, rgba(if k % 2 == 0 { [0.62, 0.44, 0.04] } else { SOOT }));
        }
        // The falls it hangs from, on posts beside it.
        for s in [-1.0f32, 1.0] {
            let post = Vec3::new(e * 24.9, DECK + 0.05, s * (w * 0.5 + 0.35));
            let m = g.part(Surface::Matte);
            rod(m, post, post + Vec3::Y * 3.9, 0.10, 8, p.trim);
            rod(m, post + Vec3::Y * 3.8, head + Vec3::Z * s * (w * 0.5 - 0.1), 0.018, 4, STEEL);
        }
    });
}

/// A wheelhouse on the roof about `x`, facing `f`.
fn wheelhouse_at(b: &mut BoatModel, x: f32, f: f32, p: &Paint) {
    let wall = Wall { sill: 0.98, head: 2.12, top: 2.32, pane: 0.9, surface: Surface::Trim, grain: Grain::Along, paint: p.upper, frame: p.trim, inside: mul(p.wood, 0.9), lamp: mul(p.lamp, 0.4) };
    wheelhouse(b, &Cab { x, face: f, size: [3.2, 3.7, 0.55], foot: CROWN - 0.10, floor: CROWN + 0.06, wall, over: 0.24, roof: [[0.56, 0.58, 0.56], p.body], helm: f > 0.0 }, p.wood);
}

/// The mast, the radar and the side lights on the roof of a wheelhouse about
/// `x`.
fn masthead(b: &mut BoatModel, x: f32, p: &Paint) {
    mast(&mut b.geo, Vec3::new(x, 11.80, 0.0), 14.05 - 11.80, 0.07, p.trim);
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Matte);
        rod(m, Vec3::new(x, 13.1, -1.1), Vec3::new(x, 13.1, 1.1), 0.03, 5, p.trim);
        // The radar's bar on its post.
        rod(m, Vec3::new(x + 0.9, 11.68, 0.0), Vec3::new(x + 0.9, 12.5, 0.0), 0.06, 6, p.trim);
        m.boxed(Vec3::new(x + 0.9, 12.58, 0.0), Vec3::new(0.16, 0.14, 1.9), 0.0, rgba(WHITISH));
    });
    side_lights(&mut b.geo, x + 0.8, CROWN + 2.66, 1.88);
}

/// A funnel: half its length and width, how tall, how it leans, its foot's
/// paint and its own; black above.
fn funnel(b: &mut BoatModel, at: Vec3, [long, r]: [f32; 2], tall: f32, rake: f32, [foot, paint]: [Rgb; 2]) {
    let rings = [
        (0.0, long, r, foot),
        (tall * 0.30, long, r, paint),
        (tall * 0.68, long, r, SOOT),
        (tall * 0.94, long, r, SOOT),
        (tall * 0.94 + 0.01, long * 1.07, r * 1.07, SOOT),
        (tall, long * 1.07, r * 1.07, SOOT),
    ];
    stack(b.geo.part(Surface::Matte), at, rake, &rings, r * 0.12, 18);
    b.geo.lod(Lod::Near, |g| {
        // Stays to the roof.
        for k in 0..4 {
            let (s, c) = ((k as f32 + 0.5) * PI * 0.5).sin_cos();
            let m = g.part(Surface::Matte);
            rod(m, at + Vec3::new(c * long, tall * 0.8, s * r), at + Vec3::new(c * (long + tall * 0.55), 0.02, s * (r + tall * 0.55).min(2.6)), 0.014, 4, STEEL);
        }
    });
}
