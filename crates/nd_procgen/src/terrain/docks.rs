//! [economy] Waterfront docks and boats: moorings, pontoon layouts and
//! the boat, trawler and ship meshes.

use super::*;

// ── [economy] waterfront docks and boats ────────────────────────────────────

/// Height of a marina's floating pontoon decks above the water.
pub const PONTOON_DECK: f32 = nd_sim::ports::PONTOON_DECK;

/// A boat tied up at a dock: where (world x, z), which way its bow points
/// (radians, `atan2` of the bow direction, the convention of `Ship` poses)
/// and what kind of boat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mooring {
    pub pos: Vec2,
    pub yaw: f32,
    pub kind: ShipKind,
    /// [pt-visual] How the boat there looks.
    pub look: BoatLook,
    /// [pt-visual] Taken: an owner keeps a boat there (`Port::moored`).
    pub present: bool,
}

/// The water side of a marina or fishing port beyond its main pier: extra
/// deck pieces (finger pontoons, a T-head quay), each `(from, to, width)`,
/// and the boats moored at them.
#[derive(Clone, Debug, Default)]
pub struct DockLayout {
    pub decks: Vec<(Vec2, Vec2, f32)>,
    pub boats: Vec<Mooring>,
}

/// Length and beam of a boat kind, metres (matches [`boat_mesh`]).
pub fn boat_size(kind: ShipKind) -> (f32, f32) {
    match kind {
        ShipKind::Freighter => (70.0, 12.0),
        ShipKind::Ferry => (28.0, 8.0),
        ShipKind::CarFerry => (54.0, 14.0),
        ShipKind::FishingBoat => (16.0, 5.0),
        ShipKind::Yacht => (22.0, 6.0),
        ShipKind::Sailboat => (9.0, 3.0),
    }
}

/// Where the boats of a marina or fishing port lie at their berths, up to
/// `PortKind::berths()` of them (fewer where the water is too narrow or
/// the pier too short): small boats on finger pontoons off a marina's
/// pontoon (yachts too, on longer fingers, at a large marina), trawlers
/// alongside a fishing port's quay and its T-head. Deterministic from the
/// port. Other kinds of dock have none.
pub fn moorings(port: &nd_sim::ports::Port, land: &nd_sim::landscape::Landscape) -> Vec<Mooring> {
    dock_layout(port, land).boats.into_iter().filter(|m| m.look != BoatLook::Superyacht).collect()
}

/// The decks and moorings of a waterfront dock (see [`moorings`]).
pub fn dock_layout(port: &nd_sim::ports::Port, land: &nd_sim::landscape::Landscape) -> DockLayout {
    let mut out = DockLayout::default();
    let kind = port.kind;
    if !(kind.is_marina() || kind.is_fishing()) {
        return out;
    }
    let berths = kind.berths() as usize;
    let (_, width) = kind.pier();
    let [root, tip] = port.pier;
    let len = root.distance(tip);
    if len < 2.0 {
        return out;
    }
    let along = (tip - root) / len;
    let across = Vec2::new(-along.y, along.x);
    // Where the pier leaves the bank.
    let mut s_water = 0.0;
    while s_water < len && !land.is_water(root + along * s_water) {
        s_water += 1.0;
    }
    if kind.is_marina() {
        // [r18-water] Finger pontoons and berths as the sim lays them out
        // (`nd_sim::boats::marina_layout`): the residents' boats lie there.
        let (decks, laid) = nd_sim::boats::marina_layout(port, land);
        out.decks = decks;
        out.boats = laid.iter().map(|m| Mooring { pos: m.pos, yaw: m.yaw, kind: if m.yacht { ShipKind::Yacht } else { ShipKind::Sailboat }, look: BoatLook::Sailboat, present: true }).collect();
        // [pt-visual] Who keeps a boat here and what it is: the berths let
        // at the last count, in berth order, each in its look; a large
        // marina's superyachts at its outer pontoon.
        let moored = port.moored.unwrap_or(nd_sim::ports::Moored { berths_let: berths as u16, superyachts: 0 });
        let fill = (moored.berths_let as f32 / berths.max(1) as f32).clamp(0.0, 1.0);
        for (i, m) in out.boats.iter_mut().enumerate() {
            m.look = berth_look(port, i, m.kind, fill);
            m.present = i < moored.berths_let as usize;
        }
        let (decks, mut supers) = superyacht_berths(port, land);
        out.decks.extend(decks);
        for (k, m) in supers.iter_mut().enumerate() {
            m.present = k < moored.superyachts as usize;
        }
        out.boats.extend(supers);
    } else {
        // A quay with a T-head; the trawlers' berths are the sim's
        // (`nd_sim::fishing::quay_moorings`), so a boat out at sea leaves
        // its own berth empty.
        let head = nd_sim::fishing::quay_head(kind);
        out.decks.push((tip - across * head * 0.5, tip + across * head * 0.5, width));
        out.boats = nd_sim::fishing::quay_moorings(port, land).into_iter().map(|(pos, yaw)| Mooring { pos, yaw, kind: ShipKind::FishingBoat, look: BoatLook::Yacht, present: true }).collect();
    }
    out
}

/// A hull from keel to gunwale with a pointed bow, bow along +x, and a
/// paler deck: `len` long, `beam` wide, from `y0` to `y1`.
fn hull(m: &mut MeshData, len: f32, beam: f32, bow: f32, y0: f32, y1: f32, color: [f32; 3], deck: [f32; 3]) {
    use glam::Vec3;
    let half = len * 0.5;
    let ring = |hb: f32, back: f32, y: f32| vec![Vec3::new(-half + back, y, -hb), Vec3::new(half - bow, y, -hb), Vec3::new(half, y, 0.0), Vec3::new(half - bow, y, hb), Vec3::new(-half + back, y, hb)];
    let bottom = ring(beam * 0.32, len * 0.06, y0);
    let top = ring(beam * 0.5, 0.0, y1);
    m.frustum(&bottom, &top, rgba(color));
    let d: Vec<Vec3> = ring(beam * 0.46, 0.25, y1 + 0.05);
    m.cap(&d, Vec3::Y, rgba(deck));
}

/// [fishing] A trawler, bow along +x, waterline at 0: wheelhouse forward,
/// a gantry over the stern. Steaming or in port its outrigger booms stand
/// up; with `nets_out` they are lowered out over the water either side and
/// the warps run from the gantry down into the sea astern.
pub fn trawler_mesh(nets_out: bool, palette: &Palette) -> MeshData {
    use glam::Vec3;
    let mut m = MeshData::default();
    let white = [0.92, 0.92, 0.9];
    let glass = palette.glass_dark;
    let (len, beam) = boat_size(ShipKind::FishingBoat);
    let red = [0.55, 0.13, 0.1];
    hull(&mut m, len, beam, 3.5, -1.2, 1.4, red, [0.45, 0.42, 0.38]);
    // White sheer strake along the top of the hull.
    m.boxed(Vec3::new(-1.5, 1.25, 0.0), Vec3::new(len - 5.0, 0.3, beam * 1.005), 0.0, rgba(white));
    // Wheelhouse forward, windows round it.
    m.boxed(Vec3::new(2.4, 2.75, 0.0), Vec3::new(3.6, 2.7, 3.4), 0.0, rgba(white));
    m.boxed(Vec3::new(2.4, 3.55, 0.0), Vec3::new(3.65, 0.65, 3.45), 0.0, rgba(glass));
    m.boxed(Vec3::new(2.4, 4.2, 0.0), Vec3::new(3.9, 0.15, 3.7), 0.0, rgba([0.3, 0.3, 0.32]));
    // Mast with a crosstree and the outrigger booms.
    let spar = rgba([0.8, 0.8, 0.78]);
    m.boxed(Vec3::new(3.2, 6.5, 0.0), Vec3::new(0.2, 4.6, 0.2), 0.0, spar);
    m.boxed(Vec3::new(3.2, 7.6, 0.0), Vec3::new(0.15, 0.15, 2.0), 0.0, spar);
    for s in [-1.0f32, 1.0] {
        if nets_out {
            // Lowered nearly flat, a line from each boom end to the water.
            let end = Vec3::new(0.0, 3.4, s * 9.5);
            m.beam(Vec3::new(3.0, 4.5, s * 0.3), end, 0.16, rgba([0.75, 0.75, 0.72]));
            m.beam(end, Vec3::new(-6.0, -0.2, s * 11.0), 0.06, rgba([0.25, 0.25, 0.25]));
        } else {
            m.beam(Vec3::new(3.0, 4.5, 0.0), Vec3::new(1.0, 6.5, s * 5.5), 0.14, rgba([0.75, 0.75, 0.72]));
        }
    }
    // Stern gantry (A-frame) and the net drum.
    let yellow = [0.9, 0.62, 0.1];
    for s in [-1.0f32, 1.0] {
        m.beam(Vec3::new(-6.6, 1.4, s * 2.0), Vec3::new(-6.0, 6.2, s * 1.6), 0.25, rgba(yellow));
    }
    m.boxed(Vec3::new(-6.0, 6.2, 0.0), Vec3::new(0.35, 0.35, 3.6), 0.0, rgba(yellow));
    if nets_out {
        // The drum paid out: warps from the gantry into the water astern,
        // and the net's floats strung out behind.
        for s in [-1.0f32, 1.0] {
            m.beam(Vec3::new(-6.0, 6.0, s * 1.5), Vec3::new(-26.0, -0.3, s * 4.0), 0.07, rgba([0.2, 0.2, 0.2]));
        }
        for k in 0..6 {
            let x = -27.0 - k as f32 * 2.2;
            let z = (k as f32 - 2.5) * 1.3;
            m.boxed(Vec3::new(x, 0.12, z), Vec3::new(0.7, 0.35, 0.7), 0.0, rgba([0.95, 0.45, 0.08]));
        }
        m.boxed(Vec3::new(-4.0, 1.85, 0.0), Vec3::new(1.6, 0.9, 3.0), 0.0, rgba([0.15, 0.35, 0.2]));
    } else {
        m.boxed(Vec3::new(-4.0, 2.1, 0.0), Vec3::new(1.6, 1.4, 3.0), 0.0, rgba([0.15, 0.35, 0.2]));
    }
    m.boxed(Vec3::new(-1.0, 1.75, 0.0), Vec3::new(1.4, 0.7, 1.4), 0.0, rgba([0.2, 0.4, 0.75]));
    m
}

/// [economy] The mesh of a boat of any kind, bow along +x, waterline at 0:
/// a trawler with its wheelhouse forward and a gantry over the stern, a
/// white motor yacht with stepped decks, or a small sailing boat with a
/// mast and sails up. Freighters and ferries are [`ship_mesh`]'s.
pub fn boat_mesh(kind: ShipKind, palette: &Palette) -> MeshData {
    use glam::Vec3;
    let mut m = MeshData::default();
    let white = [0.92, 0.92, 0.9];
    let glass = palette.glass_dark;
    match kind {
        ShipKind::Freighter => return ship_mesh(true, palette),
        ShipKind::Ferry => return ship_mesh(false, palette),
        ShipKind::CarFerry => return car_ferry_mesh(palette),
        ShipKind::FishingBoat => return trawler_mesh(false, palette),
        ShipKind::Yacht => {
            let (len, beam) = boat_size(kind);
            hull(&mut m, len, beam, beam * 1.4, -1.2, 2.0, white, [0.72, 0.6, 0.45]);
            // A dark stripe along the topsides, a swim platform at the stern.
            m.boxed(Vec3::new(-1.5, 1.2, 0.0), Vec3::new(len - beam * 1.4 - 1.5, 0.35, beam * 1.005), 0.0, rgba([0.1, 0.14, 0.25]));
            m.boxed(Vec3::new(-len * 0.5 - 0.6, 0.35, 0.0), Vec3::new(1.4, 0.2, beam * 0.8), 0.0, rgba([0.72, 0.6, 0.45]));
            // Saloon deck and its window band.
            m.boxed(Vec3::new(-1.5, 3.0, 0.0), Vec3::new(len * 0.5, 2.0, beam * 0.78), 0.0, rgba(white));
            m.boxed(Vec3::new(-1.5, 3.2, 0.0), Vec3::new(len * 0.5 + 0.05, 0.8, beam * 0.785), 0.0, rgba(glass));
            // Upper deck, set back, then the flybridge and radar arch.
            m.boxed(Vec3::new(-2.0, 4.85, 0.0), Vec3::new(len * 0.32, 1.7, beam * 0.65), 0.0, rgba(white));
            m.boxed(Vec3::new(-0.9, 5.0, 0.0), Vec3::new(len * 0.1, 0.7, beam * 0.655), 0.0, rgba(glass));
            m.boxed(Vec3::new(-3.0, 5.85, 0.0), Vec3::new(len * 0.22, 0.3, beam * 0.7), 0.0, rgba([0.85, 0.85, 0.83]));
            for s in [-1.0f32, 1.0] {
                m.beam(Vec3::new(-3.5, 5.7, s * beam * 0.3), Vec3::new(-3.0, 7.4, s * beam * 0.15), 0.2, rgba(white));
            }
            m.boxed(Vec3::new(-3.0, 7.45, 0.0), Vec3::new(0.6, 0.25, beam * 0.35), 0.0, rgba(white));
        }
        ShipKind::Sailboat => {
            let (len, beam) = boat_size(kind);
            hull(&mut m, len, beam, 2.2, -0.8, 0.7, white, [0.7, 0.6, 0.45]);
            m.boxed(Vec3::new(-0.6, 1.05, 0.0), Vec3::new(3.2, 0.7, 1.8), 0.0, rgba(white));
            m.boxed(Vec3::new(-0.6, 1.1, 0.0), Vec3::new(3.25, 0.25, 1.85), 0.0, rgba(glass));
            // Mast, boom, mainsail and jib (both faces of each sail).
            let mast = 0.9;
            let top = 11.0;
            m.boxed(Vec3::new(mast, (0.7 + top) * 0.5, 0.0), Vec3::new(0.14, top - 0.7, 0.14), 0.0, rgba([0.8, 0.8, 0.8]));
            m.boxed(Vec3::new(mast - 1.9, 1.9, 0.0), Vec3::new(3.8, 0.12, 0.12), 0.0, rgba([0.8, 0.8, 0.8]));
            let sail = rgba([0.96, 0.95, 0.92]);
            let (a, b, c) = (Vec3::new(mast - 0.1, top - 0.3, 0.0), Vec3::new(mast - 0.1, 2.0, 0.0), Vec3::new(mast - 3.7, 2.0, 0.0));
            m.tri_facing(a, b, c, Vec3::Z, sail);
            m.tri_facing(a, b, c, -Vec3::Z, sail);
            let (a, b, c) = (Vec3::new(mast + 0.1, top - 1.5, 0.0), Vec3::new(len * 0.5 - 0.3, 0.8, 0.0), Vec3::new(mast + 0.2, 1.2, 0.0));
            m.tri_facing(a, b, c, Vec3::Z, sail);
            m.tri_facing(a, b, c, -Vec3::Z, sail);
        }
    }
    m
}

/// A ship's hull and deckhouse as one small mesh, bow along +x, waterline
/// at 0: a freighter with container stacks, or a ferry with a cabin.
pub fn ship_mesh(freighter: bool, palette: &Palette) -> MeshData {
    use glam::Vec3;
    let mut m = MeshData::default();
    let (len, beam) = if freighter { (70.0, 12.0) } else { (28.0, 8.0) };
    let hull = if freighter { [0.18, 0.2, 0.24] } else { [0.85, 0.86, 0.88] };
    let half = len * 0.5;
    // [sc-cross] Its keel 4.0 m under the waterline (it was 1.5 m): a
    // 1500 dwt, 76 m coaster draws 3.9 m (Namikata 1500 dwt general cargo
    // ship), the CC1700 river-sea design 3.4 m, bigger coasters about 5 m.
    // The drawn river bed is at most 4.7 m deep (`landscape::raster`), so
    // the hull stays above it. The deck stays 2.5 m up.
    // The small passenger ferry (not a freighter) keeps 1.5 m: small ferries
    // draw about 1.5-2.5 m.
    let d = if freighter { FREIGHTER_DRAUGHT } else { 1.5 };
    let bottom = [Vec3::new(-half, -d, -beam * 0.5), Vec3::new(half - beam, -d, -beam * 0.5), Vec3::new(half, -d, 0.0), Vec3::new(half - beam, -d, beam * 0.5), Vec3::new(-half, -d, beam * 0.5)];
    let top: Vec<Vec3> = bottom.iter().map(|p| Vec3::new(p.x, 2.5, p.z)).collect();
    m.frustum(&bottom, &top, rgba(hull));
    // The deck, paler than the hull. `frustum` already capped the top in
    // the hull colour; a second cap in the same plane z-fought with it, so
    // the deck stands a few centimetres proud of it (and hides it).
    let deck: Vec<Vec3> = top.iter().map(|p| *p + Vec3::Y * 0.06).collect();
    m.cap(&deck, Vec3::Y, rgba(mul(hull, 1.3)));
    if freighter {
        m.boxed(Vec3::new(-half + 6.0, 6.5, 0.0), Vec3::new(7.0, 7.0, beam * 0.8), 0.0, rgba([0.9, 0.9, 0.88]));
        // [r4] (K33) Its deck cargo in the town's one standard box, each
        // in its line's colours (baked into the hull's mesh).
        let cargo = crate::buildings::rail::freighter_cargo(0x5A11, len, beam, 2.56, palette);
        for (_, part) in cargo.iter() {
            m.append_transformed(part, Vec3::ZERO, 0.0);
        }
    } else {
        m.boxed(Vec3::new(-1.0, 4.0, 0.0), Vec3::new(len * 0.6, 3.0, beam * 0.8), 0.0, rgba([0.92, 0.92, 0.9]));
        m.boxed(Vec3::new(-2.0, 6.2, 0.0), Vec3::new(len * 0.35, 1.8, beam * 0.6), 0.0, rgba(palette.glass_dark));
        m.boxed(Vec3::new(-2.0, 4.0, 0.0), Vec3::new(len * 0.62, 0.6, beam * 0.82), 0.0, rgba([0.9, 0.25, 0.2]));
    }
    m
}

/// [sc-cross] How far a freighter's keel is under the waterline (m).
pub const FREIGHTER_DRAUGHT: f32 = 4.0;

/// [r8] A freighter as the game draws it at sea and alongside: the hull,
/// the bridge, and through-cargo for other ports in its aft bay only; the
/// forward bays carry the real boxes it brings and takes, drawn on it from
/// their records at [`freighter_deck_slots`].
pub fn freighter_hull_mesh(palette: &Palette) -> MeshData {
    use glam::Vec3;
    let mut m = MeshData::default();
    let (len, beam) = (70.0f32, 12.0f32);
    let hull = [0.18, 0.2, 0.24];
    let half = len * 0.5;
    // [sc-cross] Its keel 4.0 m under the waterline (it was 1.5 m): a
    // 1500 dwt, 76 m coaster draws 3.9 m (Namikata 1500 dwt general cargo
    // ship), the CC1700 river-sea design 3.4 m, bigger coasters about 5 m.
    // The drawn river bed is at most 4.7 m deep (`landscape::raster`), so
    // the hull stays above it. The deck stays 2.5 m up.
    let bottom = [Vec3::new(-half, -FREIGHTER_DRAUGHT, -beam * 0.5), Vec3::new(half - beam, -FREIGHTER_DRAUGHT, -beam * 0.5), Vec3::new(half, -FREIGHTER_DRAUGHT, 0.0), Vec3::new(half - beam, -FREIGHTER_DRAUGHT, beam * 0.5), Vec3::new(-half, -FREIGHTER_DRAUGHT, beam * 0.5)];
    let top: Vec<Vec3> = bottom.iter().map(|p| Vec3::new(p.x, 2.5, p.z)).collect();
    m.frustum(&bottom, &top, rgba(hull));
    let deck: Vec<Vec3> = top.iter().map(|p| *p + Vec3::Y * 0.06).collect();
    m.cap(&deck, Vec3::Y, rgba(mul(hull, 1.3)));
    m.boxed(Vec3::new(-half + 6.0, 6.5, 0.0), Vec3::new(7.0, 7.0, beam * 0.8), 0.0, rgba([0.9, 0.9, 0.88]));
    // Hatch coamings and lashing bridges between the bays.
    for k in 0..4 {
        let x = -half + 16.0 + k as f32 * (crate::CONTAINER_40 + 0.5);
        m.boxed(Vec3::new(x, 2.9, 0.0), Vec3::new(0.4, 0.7, beam * 0.9), 0.0, rgba(mul(hull, 0.8)));
    }
    let cargo = crate::buildings::rail::freighter_cargo(0x5A11, 16.0 + crate::CONTAINER_40 + 10.5, beam, 2.56, palette);
    for (_, part) in cargo.iter() {
        // The through-cargo bay sits just forward of the bridge.
        m.append_transformed(part, Vec3::new(-half + (16.0 + crate::CONTAINER_40 + 10.5) * 0.5, 0.0, 0.0), 0.0);
    }
    m
}

/// [r19-port2] (Harvey F12: "nicer freighter hulls") What a freighter shows
/// close up, on top of [`freighter_hull_mesh`] (same frame: bow along +x,
/// waterline at 0), drawn only within the near band: the red antifouling
/// at the waterline and a white sheer line, a raised forecastle with its
/// bulwark, the bridge's window band and wings, a funnel in the line's
/// colour band, a mast with a radar, lifeboats either side, and deck rails.
pub fn freighter_detail_mesh(palette: &Palette) -> MeshData {
    use glam::Vec3;
    let _ = palette;
    let mut m = MeshData::default();
    let (len, beam) = (70.0f32, 12.0f32);
    let half = len * 0.5;
    let ring = |y: f32, grow: f32| {
        let b = beam * 0.5 + grow;
        vec![Vec3::new(-half - grow, y, -b), Vec3::new(half - beam, y, -b), Vec3::new(half + grow, y, 0.0), Vec3::new(half - beam, y, b), Vec3::new(-half - grow, y, b)]
    };
    // Antifouling red from just under the water to a little above it, and
    // a white line along the top of the hull.
    m.frustum_capped(&ring(-0.3, 0.04), &ring(0.7, 0.04), false, false, rgba([0.5, 0.1, 0.08]));
    m.frustum_capped(&ring(2.05, 0.04), &ring(2.35, 0.04), false, false, rgba([0.85, 0.85, 0.82]));
    let hull = [0.18, 0.2, 0.24];
    // Forecastle: a raised deck over the bow and a bulwark round it.
    let fo = half - beam - 4.0;
    m.boxed(Vec3::new(fo + 2.0, 3.0, 0.0), Vec3::new(4.0, 1.0, beam * 0.98), 0.0, rgba(mul(hull, 1.1)));
    for s in [-1.0f32, 1.0] {
        m.beam(Vec3::new(fo, 3.6, s * beam * 0.49), Vec3::new(half - 0.3, 3.6, s * 0.4), 0.35, rgba(mul(hull, 1.15)));
    }
    // The bridge (the white house of `freighter_hull_mesh`, 7 x 7 at
    // -half + 6): a band of windows near the top, wings out to the ship's
    // sides, a funnel aft with a coloured band, a mast with a radar.
    let bx = -half + 6.0;
    m.boxed(Vec3::new(bx + 0.02, 8.9, 0.0), Vec3::new(7.08, 0.9, beam * 0.8 + 0.08), 0.0, rgba(palette.glass_dark));
    m.boxed(Vec3::new(bx + 2.5, 9.6, 0.0), Vec3::new(2.2, 0.25, beam * 1.04), 0.0, rgba([0.9, 0.9, 0.88]));
    m.boxed(Vec3::new(bx, 10.12, 0.0), Vec3::new(7.4, 0.25, beam * 0.84), 0.0, rgba([0.8, 0.8, 0.78]));
    m.boxed(Vec3::new(bx - 2.2, 11.6, 0.0), Vec3::new(2.4, 3.0, 2.6), 0.0, rgba([0.2, 0.2, 0.22]));
    m.boxed(Vec3::new(bx - 2.2, 12.2, 0.0), Vec3::new(2.45, 0.8, 2.65), 0.0, rgba([0.75, 0.18, 0.12]));
    m.boxed(Vec3::new(bx + 1.5, 12.0, 0.0), Vec3::new(0.25, 3.6, 0.25), 0.0, rgba([0.85, 0.85, 0.82]));
    m.boxed(Vec3::new(bx + 1.5, 13.3, 0.0), Vec3::new(0.3, 0.2, 2.6), 0.0, rgba([0.85, 0.85, 0.82]));
    m.boxed(Vec3::new(bx + 1.5, 12.6, 0.0), Vec3::new(0.8, 0.25, 0.4), 0.0, rgba([0.2, 0.2, 0.22]));
    // Lifeboats either side of the house, in their orange.
    for s in [-1.0f32, 1.0] {
        m.boxed(Vec3::new(bx - 1.0, 5.4, s * (beam * 0.4 + 0.9)), Vec3::new(4.2, 1.3, 1.5), 0.0, rgba([0.95, 0.45, 0.08]));
        m.boxed(Vec3::new(bx - 1.0, 6.2, s * (beam * 0.4 + 0.9)), Vec3::new(4.4, 0.15, 1.6), 0.0, rgba([0.85, 0.85, 0.82]));
    }
    // Rails along the deck edges between the house and the forecastle.
    for s in [-1.0f32, 1.0] {
        let z = s * (beam * 0.5 - 0.1);
        m.boxed(Vec3::new((bx + 3.5 + fo) * 0.5, 3.6, z), Vec3::new(fo - bx - 3.5, 0.06, 0.06), 0.0, rgba([0.75, 0.75, 0.72]));
    }
    // A white name board on the stern.
    m.boxed(Vec3::new(-half - 0.06, 1.5, 0.0), Vec3::new(0.1, 0.7, beam * 0.45), 0.0, rgba([0.85, 0.85, 0.82]));
    m
}

/// [r19-flagsR] (Harvey's flag FL12: "this boat is blocky looking, make it
/// more realistic") What a passenger ferry shows close up, on top of its
/// [`ship_mesh`] (same frame: bow along +x, waterline at 0), drawn only
/// within the near band: antifouling red at the waterline, a black rubbing
/// strake and a blue sheer line round the hull, a bulwark sweeping up to a
/// raised bow, a stern platform, the saloon's windows as a row of panes
/// with mullions, a raked wheelhouse front and a roof overhang, rails round
/// the upper deck, a mast with radar and lights, twin exhausts aft,
/// life-raft canisters and lifebuoys.
pub fn ferry_detail_mesh(palette: &Palette) -> MeshData {
    use glam::{Vec2, Vec3};
    let mut m = MeshData::default();
    let (len, beam) = (28.0f32, 8.0f32);
    let half = len * 0.5;
    let white = [0.92, 0.92, 0.9];
    let rail = [0.78, 0.78, 0.76];
    let ring = |y: f32, grow: f32| {
        let b = beam * 0.5 + grow;
        vec![Vec3::new(-half - grow, y, -b), Vec3::new(half - beam, y, -b), Vec3::new(half + grow * 2.0, y, 0.0), Vec3::new(half - beam, y, b), Vec3::new(-half - grow, y, b)]
    };
    // Bands round the hull: antifouling, the rubbing strake, the sheer line.
    m.frustum_capped(&ring(-0.3, 0.03), &ring(0.45, 0.03), false, false, rgba([0.55, 0.1, 0.08]));
    m.frustum_capped(&ring(1.05, 0.14), &ring(1.4, 0.14), true, true, rgba([0.08, 0.08, 0.09]));
    m.frustum_capped(&ring(2.05, 0.03), &ring(2.35, 0.03), false, false, rgba([0.1, 0.25, 0.55]));
    // A bulwark along the foredeck, rising to the stem: the bow reads
    // sharp and raised instead of a flat-topped wedge.
    let fo = half - beam - 1.0;
    for sd in [-1.0f32, 1.0] {
        let a = Vec3::new(fo, 2.95, sd * (beam * 0.5 - 0.08));
        let b = Vec3::new(half - beam, 3.0, sd * (beam * 0.5 - 0.08));
        let c = Vec3::new(half - 0.25, 3.55, sd * 0.12);
        m.beam(a, b, 0.22, rgba(white));
        m.beam(b, c, 0.22, rgba(white));
    }
    // A raised foredeck plating to the stem, so the bow climbs.
    let fd = [Vec3::new(half - beam, 2.6, -beam * 0.45), Vec3::new(half - 0.4, 2.6, -0.1), Vec3::new(half - 0.4, 2.6, 0.1), Vec3::new(half - beam, 2.6, beam * 0.45)];
    let fdt = [Vec3::new(half - beam, 2.75, -beam * 0.45), Vec3::new(half - 0.4, 3.3, -0.1), Vec3::new(half - 0.4, 3.3, 0.1), Vec3::new(half - beam, 2.75, beam * 0.45)];
    m.frustum_capped(&fd, &fdt, false, true, rgba(mul(white, 0.85)));
    // A stern platform for the lines, a step above the water.
    m.boxed(Vec3::new(-half - 0.55, 0.75, 0.0), Vec3::new(1.1, 0.18, beam * 0.86), 0.0, rgba(mul(white, 0.8)));
    // The saloon (`ship_mesh`'s white house, 16.8 x 6.4 at x -1, y 2.5..5.5):
    // a row of windows down each side and across the front, mullions
    // between the panes.
    let (sx0, sx1) = (-1.0 - len * 0.3, -1.0 + len * 0.3);
    let sz = beam * 0.4 + 0.03;
    let n = 11;
    let pitch = (sx1 - sx0 - 0.8) / n as f32;
    for sd in [-1.0f32, 1.0] {
        for k in 0..n {
            let x = sx0 + 0.4 + pitch * (k as f32 + 0.5);
            m.boxed(Vec3::new(x, 4.85, sd * sz), Vec3::new(pitch - 0.22, 0.95, 0.06), 0.0, rgba(palette.glass_dark));
        }
    }
    for k in 0..4 {
        let z = -beam * 0.3 + k as f32 * beam * 0.2;
        m.boxed(Vec3::new(sx1 + 0.03, 4.85, z), Vec3::new(0.06, 0.95, beam * 0.17), 0.0, rgba(palette.glass_dark));
    }
    // Rails round the saloon roof (the upper deck): a top rail and posts.
    let ry = 5.5 + 0.95;
    let (rx0, rx1, rz) = (sx0 + 0.2, sx1 - 0.2, beam * 0.4 - 0.12);
    for sd in [-1.0f32, 1.0] {
        m.boxed(Vec3::new((rx0 + rx1) * 0.5, ry, sd * rz), Vec3::new(rx1 - rx0, 0.06, 0.06), 0.0, rgba(rail));
        m.boxed(Vec3::new((rx0 + rx1) * 0.5, ry - 0.45, sd * rz), Vec3::new(rx1 - rx0, 0.04, 0.04), 0.0, rgba(rail));
        let posts = 9;
        for k in 0..=posts {
            let x = rx0 + (rx1 - rx0) * k as f32 / posts as f32;
            m.boxed(Vec3::new(x, ry - 0.47, sd * rz), Vec3::new(0.05, 0.95, 0.05), 0.0, rgba(rail));
        }
    }
    m.boxed(Vec3::new(rx0, ry, 0.0), Vec3::new(0.06, 0.06, rz * 2.0), 0.0, rgba(rail));
    // The wheelhouse (the dark glass house, x -6.9..2.9, y 5.3..7.1): a
    // raked windscreen ahead of it, a white roof with an overhang, and
    // white posts between the side windows.
    let (wx, wz) = (2.9f32, beam * 0.3);
    let rake_b = [Vec3::new(wx, 5.5, -wz), Vec3::new(wx + 0.9, 5.5, -wz * 0.8), Vec3::new(wx + 0.9, 5.5, wz * 0.8), Vec3::new(wx, 5.5, wz)];
    let rake_t = [Vec3::new(wx - 0.05, 7.1, -wz), Vec3::new(wx + 0.05, 7.1, -wz * 0.8), Vec3::new(wx + 0.05, 7.1, wz * 0.8), Vec3::new(wx - 0.05, 7.1, wz)];
    m.frustum_capped(&rake_b, &rake_t, false, false, rgba(palette.glass_dark));
    m.boxed(Vec3::new(-2.0 + 0.3, 7.22, 0.0), Vec3::new(len * 0.35 + 1.6, 0.22, beam * 0.6 + 0.5), 0.0, rgba(white));
    for k in 0..5 {
        let x = -6.9 + 0.2 + k as f32 * 2.35;
        for sd in [-1.0f32, 1.0] {
            m.boxed(Vec3::new(x, 6.2, sd * (beam * 0.3 + 0.02)), Vec3::new(0.18, 1.8, 0.05), 0.0, rgba(white));
        }
    }
    // Mast with a radar bar and lights on the wheelhouse roof.
    m.boxed(Vec3::new(-1.0, 8.6, 0.0), Vec3::new(0.16, 2.6, 0.16), 0.0, rgba(white));
    m.boxed(Vec3::new(-1.0, 8.4, 0.0), Vec3::new(0.25, 0.12, 1.8), 0.0, rgba([0.2, 0.2, 0.22]));
    m.boxed(Vec3::new(-1.0, 9.95, 0.0), Vec3::new(0.2, 0.2, 0.2), 0.0, rgba([1.0, 0.95, 0.8]));
    // Twin exhausts aft of the wheelhouse, black-topped.
    for sd in [-1.0f32, 1.0] {
        let c = Vec2::new(-8.0, sd * 1.4);
        m.cylinder_capped(c, 0.32, 0.28, 5.5, 7.6, 8, false, true, rgba(white));
        m.cylinder_capped(c, 0.29, 0.29, 7.6, 7.95, 8, false, true, rgba([0.1, 0.1, 0.1]));
    }
    // Life-raft canisters on the upper deck and lifebuoys on the rails.
    for k in 0..3 {
        for sd in [-1.0f32, 1.0] {
            let x = -10.0 + k as f32 * 0.9;
            m.tube_capped(Vec3::new(x, 5.85, sd * 2.2), Vec3::new(x, 5.85, sd * 2.8), 0.3, 8, true, true, rgba(white));
        }
    }
    for sd in [-1.0f32, 1.0] {
        for x in [rx0 + 2.0, rx1 - 2.0] {
            m.boxed(Vec3::new(x, ry - 0.3, sd * (rz + 0.06)), Vec3::new(0.6, 0.6, 0.08), 0.0, rgba([0.95, 0.42, 0.08]));
        }
    }
    m
}

/// [r8] The deck places for real boxes on a freighter (ship frame: bow
/// along +x, deck at 2.56 m): the two forward bays, four rows across,
/// three high, forty-foot slots.
pub fn freighter_deck_slots() -> Vec<crate::BoxSlot> {
    let (len, beam) = (70.0f32, 12.0f32);
    let half = len * 0.5;
    let pitch = crate::CONTAINER_40 + 0.5;
    let rows = ((beam * 0.86) / (crate::CONTAINER_W + 0.06)).floor() as i32;
    let mut out = Vec::new();
    for t in 0..3u8 {
        for k in 1..3 {
            let x = -half + 16.0 + pitch * 0.5 + k as f32 * pitch;
            for r in 0..rows {
                let z = (r as f32 - (rows - 1) as f32 * 0.5) * (crate::CONTAINER_W + 0.06);
                out.push(crate::BoxSlot { at: glam::Vec3::new(x, 2.56 + t as f32 * crate::CONTAINER_H, z), yaw: 0.0, tier: t, forty: true });
            }
        }
    }
    out
}

/// [ferries] (D6) A car ferry: a blunt white hull with a bow visor, an
/// open car deck aft with rows of cars, two decks of cabins and a bridge
/// forward, a red stripe and a funnel.
pub fn car_ferry_mesh(palette: &Palette) -> MeshData {
    use glam::Vec3;
    let mut m = MeshData::default();
    let (len, beam) = boat_size(ShipKind::CarFerry);
    let half = len * 0.5;
    let white = [0.9, 0.91, 0.92];
    let bottom = [Vec3::new(-half, -1.8, -beam * 0.5), Vec3::new(half - 6.0, -1.8, -beam * 0.5), Vec3::new(half, -1.8, -beam * 0.25), Vec3::new(half, -1.8, beam * 0.25), Vec3::new(half - 6.0, -1.8, beam * 0.5), Vec3::new(-half, -1.8, beam * 0.5)];
    let top: Vec<Vec3> = bottom.iter().map(|p| *p + Vec3::Y * 4.4).collect();
    m.frustum(&bottom, &top, rgba(white));
    let deck: Vec<Vec3> = top.iter().map(|p| *p + Vec3::Y * 0.06).collect();
    m.cap(&deck, Vec3::Y, rgba([0.3, 0.32, 0.34]));
    // The red stripe along the hull.
    m.boxed(Vec3::new(0.0, 1.6, 0.0), Vec3::new(len - 1.0, 0.7, beam * 1.01), 0.0, rgba([0.85, 0.15, 0.15]));
    // Cars in rows on the open deck aft.
    let colours = [[0.8, 0.1, 0.1], [0.15, 0.25, 0.7], [0.85, 0.85, 0.82], [0.12, 0.12, 0.14], [0.6, 0.6, 0.62], [0.9, 0.7, 0.15]];
    let mut k = 0;
    for row in 0..4 {
        let z = -beam * 0.36 + row as f32 * beam * 0.24;
        for col in 0..5 {
            let x = -half + 3.5 + col as f32 * 4.8;
            m.boxed(Vec3::new(x, 3.25, z), Vec3::new(4.0, 1.3, 1.8), 0.0, rgba(colours[k % colours.len()]));
            k += 3;
        }
    }
    // Cabins forward: two decks, windows, a bridge on top, a funnel.
    let cx = half * 0.32;
    m.boxed(Vec3::new(cx, 4.4, 0.0), Vec3::new(len * 0.48, 3.4, beam * 0.92), 0.0, rgba(white));
    m.boxed(Vec3::new(cx, 4.6, 0.0), Vec3::new(len * 0.485, 1.0, beam * 0.93), 0.0, rgba(palette.glass_dark));
    m.boxed(Vec3::new(cx + 2.0, 7.6, 0.0), Vec3::new(len * 0.3, 3.0, beam * 0.8), 0.0, rgba(white));
    m.boxed(Vec3::new(cx + 2.0, 7.8, 0.0), Vec3::new(len * 0.305, 0.9, beam * 0.81), 0.0, rgba(palette.glass_dark));
    m.boxed(Vec3::new(cx + len * 0.12, 10.2, 0.0), Vec3::new(5.0, 2.0, beam * 0.9), 0.0, rgba(white));
    m.boxed(Vec3::new(cx + len * 0.12 + 2.0, 10.3, 0.0), Vec3::new(1.2, 1.0, beam * 0.92), 0.0, rgba(palette.glass_dark));
    m.boxed(Vec3::new(cx - len * 0.06, 11.4, 0.0), Vec3::new(3.0, 4.6, 2.6), 0.0, rgba([0.85, 0.15, 0.15]));
    m.boxed(Vec3::new(cx - len * 0.06, 13.9, 0.0), Vec3::new(3.1, 0.5, 2.7), 0.0, rgba([0.1, 0.1, 0.12]));
    // The stern ramp, raised.
    m.boxed(Vec3::new(-half + 0.3, 4.6, 0.0), Vec3::new(0.5, 3.6, beam * 0.6), 0.0, rgba([0.4, 0.42, 0.44]));
    m
}

// ── [pt-visual] marina looks: boats by owner, superyachts ───────────────────

/// How a moored boat looks. The berth's size class is its `Mooring::kind`
/// (a yacht's berth or a small boat's); the look varies within it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BoatLook {
    Sailboat,
    /// A low open motor boat with a windscreen and twin outboards.
    Speedboat,
    Yacht,
    /// Two hulls, a wide deck, a low saloon.
    Catamaran,
    /// A billionaire's: 60 m, four decks, a helipad, lit in neon at night.
    Superyacht,
}

/// Length and beam of a superyacht.
pub const SUPERYACHT: (f32, f32) = (60.0, 11.0);

use nd_sim::hash::mix2 as mix_look;

/// The look of berth `i` of a marina, by its place and how full the
/// marina is: the fuller (the richer the town round it), the more of the
/// small berths take a speedboat and the yacht berths a catamaran.
pub fn berth_look(port: &nd_sim::ports::Port, i: usize, kind: ShipKind, fill: f32) -> BoatLook {
    let h = mix_look((port.center.x.to_bits() as u64) << 32 | port.center.y.to_bits() as u64, i as u64);
    let roll = (h % 1000) as f32 / 1000.0;
    match kind {
        ShipKind::Yacht => {
            if roll < 0.2 + 0.25 * fill {
                BoatLook::Catamaran
            } else {
                BoatLook::Yacht
            }
        }
        _ => {
            if roll < 0.15 + 0.35 * fill {
                BoatLook::Speedboat
            } else {
                BoatLook::Sailboat
            }
        }
    }
}

/// The meshes of a boat look, bow along +x, waterline at 0: the lit body,
/// and its glow (navigation lights, the superyacht's neon).
pub fn boat_look_mesh(look: BoatLook, palette: &Palette) -> (MeshData, MeshData) {
    use glam::Vec3;
    let mut m = MeshData::default();
    let mut glow = MeshData::default();
    let white = [0.92, 0.92, 0.9];
    let glass = palette.glass_dark;
    match look {
        BoatLook::Sailboat => return (boat_mesh(ShipKind::Sailboat, palette), glow),
        BoatLook::Yacht => return (boat_mesh(ShipKind::Yacht, palette), glow),
        BoatLook::Speedboat => {
            let (len, beam) = (8.0f32, 2.8f32);
            hull(&mut m, len, beam, 2.6, -0.5, 0.6, [0.08, 0.12, 0.22], [0.85, 0.82, 0.76]);
            m.boxed(Vec3::new(0.6, 0.95, 0.0), Vec3::new(0.15, 0.6, beam * 0.8), 0.0, rgba(glass));
            m.boxed(Vec3::new(-0.8, 0.8, 0.0), Vec3::new(1.6, 0.4, beam * 0.6), 0.0, rgba([0.8, 0.3, 0.2]));
            for s in [-0.45f32, 0.45] {
                m.boxed(Vec3::new(-len * 0.5 - 0.3, 0.4, s), Vec3::new(0.6, 1.0, 0.4), 0.0, rgba([0.12, 0.12, 0.14]));
            }
            glow.boxed(Vec3::new(len * 0.5 - 1.0, 0.65, 0.0), Vec3::new(0.12, 0.12, 0.12), 0.0, rgba([2.0, 2.0, 1.8]));
        }
        BoatLook::Catamaran => {
            let (len, beam) = (18.0f32, 8.0f32);
            for s in [-1.0f32, 1.0] {
                let mut h = MeshData::default();
                hull(&mut h, len, 2.4, 3.0, -0.9, 1.3, white, [0.75, 0.65, 0.5]);
                m.append_transformed(&h, Vec3::new(0.0, 0.0, s * (beam * 0.5 - 1.2)), 0.0);
            }
            m.boxed(Vec3::new(-1.0, 1.55, 0.0), Vec3::new(len * 0.8, 0.5, beam * 0.9), 0.0, rgba(white));
            m.boxed(Vec3::new(-2.0, 2.6, 0.0), Vec3::new(len * 0.36, 1.6, beam * 0.75), 0.0, rgba(white));
            m.boxed(Vec3::new(-2.0, 2.75, 0.0), Vec3::new(len * 0.365, 0.8, beam * 0.755), 0.0, rgba(glass));
            m.boxed(Vec3::new(-3.0, 3.6, 0.0), Vec3::new(len * 0.2, 0.25, beam * 0.6), 0.0, rgba([0.85, 0.85, 0.83]));
            glow.boxed(Vec3::new(len * 0.45, 1.9, 0.0), Vec3::new(0.15, 0.15, 0.15), 0.0, rgba([2.0, 2.0, 1.8]));
        }
        BoatLook::Superyacht => {
            let (len, beam) = SUPERYACHT;
            let hull_c = [0.06, 0.07, 0.09];
            hull(&mut m, len, beam, beam * 1.8, -3.0, 3.2, hull_c, [0.62, 0.5, 0.36]);
            // White superstructure in four decks stepping back from the bow,
            // each with a band of dark glass, and a swim deck astern.
            let decks = [(0.0f32, 0.62f32, 0.86f32), (2.7, 0.5, 0.8), (5.2, 0.36, 0.7), (7.5, 0.2, 0.55)];
            for (k, (dy, l, b)) in decks.iter().enumerate() {
                let y = 3.2 + dy;
                let x = -len * 0.08 - k as f32 * 2.0;
                m.boxed(Vec3::new(x, y + 1.25, 0.0), Vec3::new(len * l, 2.5, beam * b), 0.0, rgba(white));
                m.boxed(Vec3::new(x, y + 1.35, 0.0), Vec3::new(len * l + 0.06, 1.1, beam * b + 0.06), 0.0, rgba(glass));
                // A neon line under each deck's overhang.
                glow.boxed(Vec3::new(x, y + 0.05, 0.0), Vec3::new(len * l * 0.98, 0.08, beam * b + 0.1), 0.0, rgba([0.2, 1.3, 2.2]));
            }
            m.boxed(Vec3::new(-len * 0.5 - 1.2, 0.5, 0.0), Vec3::new(2.4, 0.3, beam * 0.8), 0.0, rgba([0.62, 0.5, 0.36]));
            // A helipad on the foredeck, a mast and radar dome on top.
            let pad = Vec3::new(len * 0.28, 3.35, 0.0);
            m.cylinder(Vec2::new(pad.x, pad.z), beam * 0.36, beam * 0.36, 3.2, 3.4, 16, rgba([0.18, 0.2, 0.22]));
            glow.frustum(&MeshData::ngon(Vec2::new(pad.x, pad.z), beam * 0.33, 16, 0.0, 3.42), &MeshData::ngon(Vec2::new(pad.x, pad.z), beam * 0.33, 16, 0.0, 3.47), rgba([1.6, 1.4, 0.5]));
            m.boxed(Vec3::new(-len * 0.12, 14.5, 0.0), Vec3::new(0.3, 4.0, 0.3), 0.0, rgba(white));
            m.cylinder(Vec2::new(-len * 0.12 - 1.5, 0.0), 0.9, 0.9, 12.7, 13.6, 10, rgba(white));
            // Underwater lights round the stern, a neon stripe on the hull.
            glow.boxed(Vec3::new(-2.0, 1.6, 0.0), Vec3::new(len * 0.82, 0.12, beam * 1.006), 0.0, rgba([1.8, 0.2, 1.4]));
            glow.boxed(Vec3::new(-len * 0.45, -0.25, 0.0), Vec3::new(4.0, 0.05, beam * 0.9), 0.0, rgba([0.2, 1.1, 1.8]));
        }
    }
    (m, glow)
}

/// [pt-visual] The boats moored at every marina, drawn apart from the dock
/// works so a marina filling up (or a billionaire arriving) redraws only
/// its boats: the berths the town's owners have let (`Port::moored`), in
/// berth order, each in its look, and a large marina's superyachts on the
/// outer side of its T-head pontoon (`superyacht_berths`).
pub fn moored_boats(world: &nd_sim::World, palette: &Palette) -> Geometry {
    use glam::Vec3;
    let mut g = Geometry::default();
    let mut cache: Vec<(BoatLook, MeshData, MeshData)> = Vec::new();
    let land = &world.landscape;
    for port in world.ports.ports.values() {
        if !port.kind.is_marina() {
            continue;
        }
        let layout = dock_layout(port, land);
        // [r18-water] A berth with a resident's boat on it is drawn with
        // the boats (`nd_app::render::boats`), there or out on the water.
        let dock = port.building;
        for (k, m) in layout.boats.iter().enumerate().filter(|(_, m)| m.present) {
            if m.look != BoatLook::Superyacht && dock.is_some_and(|d| world.boats.at_berth(d, k as u16).is_some()) {
                continue;
            }
            let i = match cache.iter().position(|c| c.0 == m.look) {
                Some(i) => i,
                None => {
                    let (a, b) = boat_look_mesh(m.look, palette);
                    cache.push((m.look, a, b));
                    cache.len() - 1
                }
            };
            let at = Vec3::new(m.pos.x, WATER_LEVEL, m.pos.y);
            g.part(Surface::Panel).append_transformed(&cache[i].1, at, m.yaw);
            g.part(Surface::Glow).append_transformed(&cache[i].2, at, m.yaw);
        }
    }
    g
}

/// [pt-visual] Where a large marina's superyachts lie: side-to along an
/// outer pontoon beyond the pier's tip, in water deep and wide enough.
pub fn superyacht_berths(port: &nd_sim::ports::Port, land: &nd_sim::landscape::Landscape) -> (Vec<(Vec2, Vec2, f32)>, Vec<Mooring>) {
    let mut decks = Vec::new();
    let mut boats = Vec::new();
    if port.kind != nd_sim::ports::PortKind::MarinaLarge {
        return (decks, boats);
    }
    let [root, tip] = port.pier;
    let len = root.distance(tip);
    if len < 2.0 {
        return (decks, boats);
    }
    let along = (tip - root) / len;
    let across = Vec2::new(-along.y, along.x);
    let (l, b) = SUPERYACHT;
    let afloat = |p: Vec2| {
        [p, p + across * l * 0.5, p - across * l * 0.5, p + along * b * 0.5, p - along * b * 0.5, p + along * (b * 0.5 + 6.0)].iter().all(|q| land.is_water(*q))
    };
    // An outer pontoon off the tip, the yachts lying along its far side.
    let out = tip + along * 8.0;
    let head = l + 6.0;
    let n = nd_sim::ports::MAX_SUPERYACHTS as usize;
    let mut placed = 0;
    for k in 0..n {
        let off = (k as f32 - (n as f32 - 1.0) * 0.5) * (l + 4.0);
        let p = out + across * off + along * (b * 0.5 + 1.5);
        if !afloat(p) {
            continue;
        }
        let a = out + across * (off - head * 0.5);
        let e = out + across * (off + head * 0.5);
        if land.is_water(a) && land.is_water(e) {
            decks.push((a, e, 3.0));
        }
        boats.push(Mooring { pos: p, yaw: across.y.atan2(across.x), kind: ShipKind::Yacht, look: BoatLook::Superyacht, present: true });
        placed += 1;
    }
    if placed > 0 {
        decks.push((tip, out, 3.0));
    }
    (decks, boats)
}

// ── [r18-water] the residents' private boats ────────────────────────────────

/// The looks of a private boat (`nd_sim::boats::Boat`): its kind and a
/// variant (0..4) from its seed, so a marina's boats are not all alike.
pub fn private_boat_variants(kind: nd_sim::boats::BoatKind) -> u8 {
    match kind {
        nd_sim::boats::BoatKind::Yacht => 2,
        // [r18-eboats] The city's boats all look alike.
        k if k.is_emergency() => 1,
        _ => 3,
    }
}

/// [r23-islands] Deck height of the works barge (its cargo stands on it).
pub const WORKS_BARGE_DECK_Y: f32 = 1.2;

/// A private boat's meshes, bow along +x, waterline at 0: the lit body,
/// its glow (navigation lights) and, for a jet ski, its rider apart (drawn
/// only out on the water). [r18-eboats] For an emergency boat the third is
/// its light bar (shown, flashing, on a call).
pub fn private_boat_mesh(kind: nd_sim::boats::BoatKind, variant: u8, palette: &Palette) -> (MeshData, MeshData, MeshData) {
    use glam::Vec3;
    use nd_sim::boats::BoatKind;
    let mut m = MeshData::default();
    let mut glow = MeshData::default();
    let mut rider = MeshData::default();
    let white = [0.92, 0.92, 0.9];
    let glass = palette.glass_dark;
    const HULLS: [[f32; 3]; 3] = [[0.92, 0.92, 0.9], [0.1, 0.16, 0.3], [0.55, 0.1, 0.12]];
    let tint = HULLS[variant as usize % HULLS.len()];
    let lights = |g: &mut MeshData, len: f32, beam: f32, y: f32| {
        // Port red, starboard green, a white stern light.
        g.boxed(Vec3::new(len * 0.3, y, -beam * 0.48), Vec3::new(0.14, 0.12, 0.08), 0.0, rgba([2.2, 0.15, 0.1]));
        g.boxed(Vec3::new(len * 0.3, y, beam * 0.48), Vec3::new(0.14, 0.12, 0.08), 0.0, rgba([0.1, 2.0, 0.4]));
        g.boxed(Vec3::new(-len * 0.5 + 0.1, y + 0.2, 0.0), Vec3::new(0.1, 0.12, 0.12), 0.0, rgba([2.0, 2.0, 1.8]));
    };
    match kind {
        BoatKind::Runabout => {
            let (len, beam) = kind.size();
            hull(&mut m, len, beam, 2.6, -0.5, 0.6, tint, [0.85, 0.82, 0.76]);
            m.boxed(Vec3::new(0.6, 0.95, 0.0), Vec3::new(0.15, 0.6, beam * 0.8), 0.0, rgba(glass));
            let seat = [[0.8, 0.3, 0.2], [0.85, 0.82, 0.76], [0.2, 0.25, 0.3]][variant as usize % 3];
            m.boxed(Vec3::new(-0.8, 0.8, 0.0), Vec3::new(1.6, 0.4, beam * 0.6), 0.0, rgba(seat));
            for s in [-0.45f32, 0.45] {
                m.boxed(Vec3::new(-len * 0.5 - 0.3, 0.4, s), Vec3::new(0.6, 1.0, 0.4), 0.0, rgba([0.12, 0.12, 0.14]));
            }
            lights(&mut glow, len, beam, 0.75);
        }
        BoatKind::Sailboat => {
            let mut b = boat_mesh(ShipKind::Sailboat, palette);
            if variant > 0 {
                // A coloured hull stripe.
                let (len, beam) = kind.size();
                b.boxed(Vec3::new(-0.3, 0.45, 0.0), Vec3::new(len - 2.6, 0.2, beam * 1.01), 0.0, rgba(tint));
            }
            m = b;
            glow.boxed(Vec3::new(0.9, 11.1, 0.0), Vec3::new(0.15, 0.15, 0.15), 0.0, rgba([2.0, 2.0, 1.8]));
            lights(&mut glow, 9.0, 3.0, 0.8);
        }
        BoatKind::Yacht => {
            let look = if variant == 1 { BoatLook::Catamaran } else { BoatLook::Yacht };
            let (b, g) = boat_look_mesh(look, palette);
            m = b;
            glow = g;
            lights(&mut glow, 18.0, 6.0, 2.2);
            glow.boxed(Vec3::new(-3.0, 7.7, 0.0), Vec3::new(0.2, 0.2, 0.2), 0.0, rgba([2.0, 2.0, 1.8]));
        }
        BoatKind::JetSki => {
            let (len, beam) = kind.size();
            let body = [[0.95, 0.95, 0.95], [0.1, 0.5, 0.95], [0.95, 0.75, 0.1]][variant as usize % 3];
            hull(&mut m, len, beam, 1.2, -0.25, 0.45, body, [0.15, 0.15, 0.17]);
            // The seat and the handlebar pod.
            m.boxed(Vec3::new(-0.4, 0.62, 0.0), Vec3::new(1.5, 0.3, 0.5), 0.0, rgba([0.12, 0.12, 0.14]));
            m.boxed(Vec3::new(0.55, 0.75, 0.0), Vec3::new(0.35, 0.35, 0.8), 0.0, rgba(body));
            m.boxed(Vec3::new(0.6, 0.95, 0.0), Vec3::new(0.08, 0.08, 0.9), 0.0, rgba([0.1, 0.1, 0.1]));
            // A rider in a life vest, leaning on the bars.
            let vest = [[1.0, 0.45, 0.05], [0.95, 0.85, 0.1], [0.9, 0.15, 0.15]][variant as usize % 3];
            rider.boxed(Vec3::new(-0.35, 0.95, 0.0), Vec3::new(0.35, 0.5, 0.4), 0.0, rgba([0.15, 0.2, 0.35]));
            rider.boxed(Vec3::new(-0.15, 1.45, 0.0), Vec3::new(0.32, 0.55, 0.45), -0.35, rgba(vest));
            rider.boxed(Vec3::new(0.05, 1.88, 0.0), Vec3::new(0.24, 0.26, 0.24), 0.0, rgba([0.75, 0.55, 0.42]));
            for s in [-0.28f32, 0.28] {
                rider.beam(Vec3::new(-0.05, 1.6, s), Vec3::new(0.55, 1.0, s * 1.3), 0.07, rgba(vest));
            }
            glow.boxed(Vec3::new(len * 0.45, 0.55, 0.0), Vec3::new(0.08, 0.08, 0.08), 0.0, rgba([2.0, 2.0, 1.8]));
        }
        BoatKind::FishingBoat => {
            let (len, beam) = kind.size();
            hull(&mut m, len, beam, 2.0, -0.55, 0.65, tint, [0.82, 0.8, 0.74]);
            // The centre console with its T-top and the rod holders aft.
            m.boxed(Vec3::new(0.2, 1.05, 0.0), Vec3::new(1.2, 0.8, 1.1), 0.0, rgba(white));
            m.boxed(Vec3::new(0.7, 1.4, 0.0), Vec3::new(0.12, 0.45, 1.0), 0.0, rgba(glass));
            for s in [-0.45f32, 0.45] {
                m.beam(Vec3::new(-0.3, 1.0, s), Vec3::new(-0.3, 2.4, s), 0.05, rgba([0.75, 0.75, 0.75]));
                m.beam(Vec3::new(0.7, 1.0, s), Vec3::new(0.7, 2.4, s), 0.05, rgba([0.75, 0.75, 0.75]));
            }
            m.boxed(Vec3::new(0.2, 2.45, 0.0), Vec3::new(1.6, 0.08, 1.4), 0.0, rgba([0.2, 0.3, 0.45]));
            for k in 0..4 {
                let z = (k as f32 - 1.5) * 0.45;
                m.beam(Vec3::new(-len * 0.5 + 0.8, 0.7, z), Vec3::new(-len * 0.5 - 0.4, 2.6, z * 1.6), 0.03, rgba([0.15, 0.15, 0.15]));
            }
            m.boxed(Vec3::new(-len * 0.5 - 0.3, 0.4, 0.0), Vec3::new(0.6, 1.0, 0.45), 0.0, rgba([0.12, 0.12, 0.14]));
            lights(&mut glow, len, beam, 0.8);
            glow.boxed(Vec3::new(0.2, 2.6, 0.0), Vec3::new(0.12, 0.12, 0.12), 0.0, rgba([2.0, 2.0, 1.8]));
        }
        // [r18-eboats] The city's emergency boats.
        BoatKind::PoliceBoat => {
            // A dark-blue launch: a white band with a chequered stripe
            // along the sheer, a cabin forward, twin outboards, a blue
            // light bar and a searchlight on the cabin roof.
            let (len, beam) = kind.size();
            let navy = [0.06, 0.1, 0.24];
            hull(&mut m, len, beam, 3.0, -0.7, 0.9, navy, [0.55, 0.56, 0.58]);
            m.boxed(Vec3::new(-0.3, 0.72, 0.0), Vec3::new(len - 3.4, 0.28, beam * 1.005), 0.0, rgba(white));
            for k in 0..8 {
                let x = -len * 0.5 + 1.6 + k as f32 * 0.9;
                m.boxed(Vec3::new(x, 0.72, 0.0), Vec3::new(0.45, 0.14, beam * 1.012), 0.0, rgba(if k % 2 == 0 { [0.1, 0.25, 0.75] } else { white }));
            }
            m.boxed(Vec3::new(0.9, 1.7, 0.0), Vec3::new(3.6, 1.6, beam * 0.78), 0.0, rgba(white));
            m.boxed(Vec3::new(1.0, 2.05, 0.0), Vec3::new(3.65, 0.7, beam * 0.8), 0.0, rgba(glass));
            m.boxed(Vec3::new(0.9, 2.58, 0.0), Vec3::new(3.9, 0.12, beam * 0.86), 0.0, rgba([0.2, 0.22, 0.26]));
            m.beam(Vec3::new(0.0, 2.6, 0.0), Vec3::new(0.0, 3.8, 0.0), 0.05, rgba([0.75, 0.75, 0.75]));
            m.boxed(Vec3::new(1.9, 2.8, 0.0), Vec3::new(0.35, 0.3, 0.35), 0.0, rgba([0.25, 0.25, 0.27]));
            // The fenders round the hull, black.
            m.boxed(Vec3::new(-0.3, 0.95, 0.0), Vec3::new(len - 2.6, 0.18, beam * 1.04), 0.0, rgba([0.08, 0.08, 0.09]));
            for s in [-0.6f32, 0.6] {
                m.boxed(Vec3::new(-len * 0.5 - 0.3, 0.45, s), Vec3::new(0.6, 1.1, 0.45), 0.0, rgba([0.12, 0.12, 0.14]));
            }
            lights(&mut glow, len, beam, 1.0);
            glow.boxed(Vec3::new(0.0, 3.85, 0.0), Vec3::new(0.12, 0.12, 0.12), 0.0, rgba([2.0, 2.0, 1.8]));
            glow.boxed(Vec3::new(2.1, 2.8, 0.0), Vec3::new(0.06, 0.2, 0.2), 0.0, rgba([2.4, 2.4, 2.2]));
            rider.boxed(Vec3::new(0.9, 2.75, -beam * 0.22), Vec3::new(0.35, 0.18, beam * 0.36), 0.0, rgba([0.2, 0.45, 3.2]));
            rider.boxed(Vec3::new(0.9, 2.75, beam * 0.22), Vec3::new(0.35, 0.18, beam * 0.36), 0.0, rgba([0.25, 0.5, 3.0]));
        }
        BoatKind::Fireboat => {
            // A red fireboat: a white deckhouse, a tower with a monitor at
            // its top and two more at the bow, hose reels, a red light bar.
            let (len, beam) = kind.size();
            let red = [0.62, 0.06, 0.05];
            hull(&mut m, len, beam, 4.0, -1.3, 1.5, red, [0.4, 0.4, 0.42]);
            m.boxed(Vec3::new(-0.5, 1.3, 0.0), Vec3::new(len - 4.5, 0.3, beam * 1.005), 0.0, rgba(white));
            m.boxed(Vec3::new(-1.2, 2.8, 0.0), Vec3::new(6.0, 2.6, beam * 0.74), 0.0, rgba(white));
            m.boxed(Vec3::new(0.6, 3.5, 0.0), Vec3::new(2.2, 0.8, beam * 0.76), 0.0, rgba(glass));
            m.boxed(Vec3::new(-1.0, 4.25, 0.0), Vec3::new(6.4, 0.16, beam * 0.8), 0.0, rgba([0.25, 0.25, 0.27]));
            // The tower and its monitor.
            let steel = rgba([0.8, 0.12, 0.08]);
            for (dz, dx) in [(-0.7f32, -0.7f32), (0.7, -0.7), (-0.7, 0.7), (0.7, 0.7)] {
                m.beam(Vec3::new(-2.2 + dx, 4.3, dz), Vec3::new(-2.2 + dx * 0.4, 8.6, dz * 0.4), 0.09, steel);
            }
            m.boxed(Vec3::new(-2.2, 8.7, 0.0), Vec3::new(1.4, 0.3, 1.4), 0.0, steel);
            m.boxed(Vec3::new(-1.8, 9.1, 0.0), Vec3::new(1.2, 0.35, 0.35), 0.0, rgba([0.82, 0.78, 0.7]));
            // Bow monitors.
            for z in [-1.2f32, 1.2] {
                m.beam(Vec3::new(len * 0.5 - 3.6, 1.5, z), Vec3::new(len * 0.5 - 3.6, 2.3, z), 0.12, steel);
                m.boxed(Vec3::new(len * 0.5 - 3.2, 2.4, z), Vec3::new(1.0, 0.25, 0.25), 0.0, rgba([0.82, 0.78, 0.7]));
            }
            // Hose reels aft.
            for z in [-1.4f32, 1.4] {
                m.boxed(Vec3::new(-len * 0.5 + 2.0, 1.9, z), Vec3::new(1.0, 0.8, 0.6), 0.0, rgba([0.9, 0.75, 0.1]));
            }
            lights(&mut glow, len, beam, 1.7);
            glow.boxed(Vec3::new(-2.2, 9.5, 0.0), Vec3::new(0.15, 0.15, 0.15), 0.0, rgba([2.0, 2.0, 1.8]));
            rider.boxed(Vec3::new(0.2, 4.45, -beam * 0.2), Vec3::new(0.4, 0.2, beam * 0.3), 0.0, rgba([3.2, 0.2, 0.15]));
            rider.boxed(Vec3::new(0.2, 4.45, beam * 0.2), Vec3::new(0.4, 0.2, beam * 0.3), 0.0, rgba([3.0, 0.35, 0.1]));
        }
        BoatKind::WaterAmbulance => {
            // A white rescue boat: a yellow and green chequered band, a
            // cabin with a stretcher bay aft, blue and red lights.
            let (len, beam) = kind.size();
            hull(&mut m, len, beam, 3.2, -0.75, 0.95, white, [0.6, 0.62, 0.64]);
            for k in 0..10 {
                let x = -len * 0.5 + 1.3 + k as f32 * 0.95;
                m.boxed(Vec3::new(x, 0.75, 0.0), Vec3::new(0.48, 0.3, beam * 1.012), 0.0, rgba(if k % 2 == 0 { [0.95, 0.85, 0.05] } else { [0.1, 0.55, 0.2] }));
            }
            m.boxed(Vec3::new(0.4, 1.8, 0.0), Vec3::new(4.6, 1.7, beam * 0.8), 0.0, rgba(white));
            m.boxed(Vec3::new(1.6, 2.15, 0.0), Vec3::new(2.0, 0.7, beam * 0.82), 0.0, rgba(glass));
            // A red cross each side of the cabin.
            for z in [-1.0f32, 1.0] {
                let zz = z * beam * 0.405;
                m.boxed(Vec3::new(-0.6, 1.9, zz), Vec3::new(1.0, 0.3, 0.04), 0.0, rgba([0.8, 0.05, 0.05]));
                m.boxed(Vec3::new(-0.6, 1.9, zz), Vec3::new(0.3, 1.0, 0.04), 0.0, rgba([0.8, 0.05, 0.05]));
            }
            m.boxed(Vec3::new(0.4, 2.72, 0.0), Vec3::new(4.9, 0.12, beam * 0.86), 0.0, rgba([0.3, 0.3, 0.32]));
            for s in [-0.6f32, 0.6] {
                m.boxed(Vec3::new(-len * 0.5 - 0.3, 0.45, s), Vec3::new(0.6, 1.1, 0.45), 0.0, rgba([0.12, 0.12, 0.14]));
            }
            lights(&mut glow, len, beam, 1.0);
            rider.boxed(Vec3::new(1.2, 2.9, -beam * 0.22), Vec3::new(0.35, 0.18, beam * 0.36), 0.0, rgba([0.2, 0.45, 3.2]));
            rider.boxed(Vec3::new(1.2, 2.9, beam * 0.22), Vec3::new(0.35, 0.18, beam * 0.36), 0.0, rgba([3.2, 0.2, 0.15]));
        }
        BoatKind::WorksBarge => {
            // [r22-islands] A self-propelled deck barge (a landing craft):
            // a flat steel box hull, low bulwarks, the wheelhouse aft and
            // the bow ramp raised forward. The third mesh is its deck
            // cargo (shown while laden): pallets of blocks, rebar bundles,
            // bagged cement and a gravel skip, and a small excavator.
            let (len, beam) = kind.size();
            let hullc = [[0.75, 0.42, 0.08], [0.18, 0.3, 0.42], [0.3, 0.32, 0.3]][variant as usize % 3];
            let steel = [0.36, 0.37, 0.38];
            let deck_y = WORKS_BARGE_DECK_Y;
            m.boxed(Vec3::new(0.0, 0.1, 0.0), Vec3::new(len, 2.2, beam), 0.0, rgba(hullc));
            m.boxed(Vec3::new(0.0, deck_y + 0.02, 0.0), Vec3::new(len - 0.6, 0.06, beam - 0.6), 0.0, rgba(steel));
            // Bulwarks either side, black rubbing strake.
            for z in [-1.0f32, 1.0] {
                m.boxed(Vec3::new(-0.5, deck_y + 0.45, z * (beam * 0.5 - 0.15)), Vec3::new(len - 3.0, 0.9, 0.3), 0.0, rgba(hullc));
                m.boxed(Vec3::new(0.0, 0.85, z * beam * 0.5), Vec3::new(len, 0.3, 0.2), 0.0, rgba([0.08, 0.08, 0.09]));
            }
            // The bow ramp, raised and tilted back a little, its hinges.
            let ramp_x = len * 0.5 - 0.2;
            m.boxed(Vec3::new(ramp_x, deck_y + 1.6, 0.0), Vec3::new(0.35, 3.2, beam - 0.8), -0.12, rgba(steel));
            for z in [-1.0f32, 1.0] {
                m.beam(Vec3::new(ramp_x - 2.5, deck_y + 0.2, z * (beam * 0.5 - 0.5)), Vec3::new(ramp_x, deck_y + 3.0, z * (beam * 0.5 - 0.5)), 0.06, rgba([0.2, 0.2, 0.2]));
            }
            // The wheelhouse aft on its deckhouse, a mast with the lights.
            let wx = -len * 0.5 + 2.6;
            m.boxed(Vec3::new(wx, deck_y + 1.1, 0.0), Vec3::new(4.2, 2.2, beam - 1.2), 0.0, rgba(white));
            m.boxed(Vec3::new(wx + 0.2, deck_y + 3.1, 0.0), Vec3::new(2.6, 1.8, 3.2), 0.0, rgba(white));
            m.boxed(Vec3::new(wx + 0.25, deck_y + 3.4, 0.0), Vec3::new(2.65, 0.7, 3.25), 0.0, rgba(glass));
            m.boxed(Vec3::new(wx + 0.2, deck_y + 4.05, 0.0), Vec3::new(3.0, 0.12, 3.6), 0.0, rgba([0.25, 0.25, 0.27]));
            m.beam(Vec3::new(wx, deck_y + 4.1, 0.0), Vec3::new(wx, deck_y + 6.3, 0.0), 0.06, rgba([0.8, 0.8, 0.78]));
            // Bollards along the deck.
            for k in 0..3 {
                for z in [-1.0f32, 1.0] {
                    m.boxed(Vec3::new(-len * 0.25 + k as f32 * len * 0.3, deck_y + 0.25, z * (beam * 0.5 - 0.6)), Vec3::new(0.35, 0.5, 0.35), 0.0, rgba([0.12, 0.12, 0.13]));
                }
            }
            lights(&mut glow, len, beam, deck_y + 1.0);
            glow.boxed(Vec3::new(wx, deck_y + 6.35, 0.0), Vec3::new(0.15, 0.15, 0.15), 0.0, rgba([2.0, 2.0, 1.8]));
            // Deck cargo.
            let wood = rgba([0.55, 0.42, 0.26]);
            for (i, x) in [-4.5f32, -1.8, 0.9].into_iter().enumerate() {
                for z in [-1.6f32, 1.6] {
                    rider.boxed(Vec3::new(x, deck_y + 0.12, z), Vec3::new(2.2, 0.24, 2.2), 0.0, wood);
                    let blocks = if i == 1 { [0.82, 0.8, 0.74] } else { [0.6, 0.6, 0.62] };
                    rider.boxed(Vec3::new(x, deck_y + 0.85, z), Vec3::new(2.0, 1.2, 2.0), 0.0, rgba(blocks));
                }
            }
            // Rebar bundles, rust red.
            for z in [-2.4f32, -1.6, 1.6, 2.4] {
                rider.boxed(Vec3::new(4.6, deck_y + 0.3, z), Vec3::new(6.0, 0.35, 0.5), 0.0, rgba([0.45, 0.2, 0.1]));
            }
            // A gravel skip.
            rider.boxed(Vec3::new(4.4, deck_y + 0.75, 0.0), Vec3::new(3.0, 1.5, 2.0), 0.0, rgba([0.85, 0.65, 0.1]));
            rider.boxed(Vec3::new(4.4, deck_y + 1.55, 0.0), Vec3::new(2.6, 0.3, 1.7), 0.0, rgba([0.55, 0.52, 0.48]));
            // A small excavator by the ramp.
            let yellow = rgba([0.95, 0.72, 0.08]);
            rider.boxed(Vec3::new(8.6, deck_y + 0.35, 0.0), Vec3::new(2.4, 0.7, 2.2), 0.0, rgba([0.12, 0.12, 0.12]));
            rider.boxed(Vec3::new(8.4, deck_y + 1.3, 0.0), Vec3::new(2.0, 1.2, 1.9), 0.0, yellow);
            rider.boxed(Vec3::new(8.0, deck_y + 2.3, -0.45), Vec3::new(1.0, 1.0, 0.9), 0.0, rgba(glass));
            rider.beam(Vec3::new(9.2, deck_y + 1.8, 0.4), Vec3::new(10.6, deck_y + 3.2, 0.4), 0.18, yellow);
            rider.beam(Vec3::new(10.6, deck_y + 3.2, 0.4), Vec3::new(11.4, deck_y + 0.9, 0.4), 0.14, yellow);
        }
    }
    (m, glow, rider)
}

/// The residents' own small docks off their waterfront homes: a timber
/// jetty from the bank on piles, a cleat or two, one per home with a boat
/// (`nd_sim::boats::Boat::jetty`).
pub fn home_jetties(world: &nd_sim::World, palette: &Palette) -> Geometry {
    use glam::Vec3;
    let mut g = Geometry::default();
    let mut seen: Vec<nd_sim::BuildingId> = Vec::new();
    let wood = mul(palette.wood, 0.85);
    for b in world.boats.boats.values() {
        let Some([root, tip]) = b.jetty else { continue };
        if seen.contains(&b.dock) {
            continue;
        }
        seen.push(b.dock);
        let deck = WATER_LEVEL + 0.55;
        let d = (tip - root).normalize_or_zero();
        let side = Vec2::new(-d.y, d.x);
        g.part(Surface::Wood).slab(Vec3::new(root.x, deck, root.y), Vec3::new(tip.x, deck, tip.y), 1.6, 0.25, rgba(wood));
        let n = (root.distance(tip) / 3.0).ceil().max(1.0) as i32;
        for k in 0..=n {
            let q = root.lerp(tip, k as f32 / n as f32);
            for s in [-0.7f32, 0.7] {
                let p = q + side * s;
                g.part(Surface::Wood).cylinder(p, 0.12, 0.12, WATER_LEVEL - 1.5, deck + if k == n { 0.6 } else { 0.0 }, 5, rgba(mul(palette.wood, 0.55)));
            }
        }
    }
    g
}
