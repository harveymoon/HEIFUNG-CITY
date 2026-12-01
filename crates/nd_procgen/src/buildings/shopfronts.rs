//! [tenants] Shopfronts on a building let in parts (`nd_sim::buildings::Unit`): one
//! sign over each shop along the street face of the ground floor, lit in
//! a neon of its own when the shop is let, a pale unlit board when it is
//! to let. Placed off the geometry already drawn (the ground floor's
//! extent), like the brands, so it works on any style without redrawing it.

use super::parts::*;
use super::{Ctx, Face};
use crate::surface::{Geometry, Surface::*};
use glam::{Vec2, Vec3};

const BOARD: [f32; 3] = [0.03, 0.03, 0.035];
/// Height of the signs' middle, m: over a shop door.
const SIGN_Y: f32 = 3.3;
/// [r19-feat2] How far a shop's sign stands out from its building's own
/// board over the main door, m.
const PROUD: f32 = 0.35;

/// Signs over the shopfronts in `units` (the others are upper floors).
/// [r17-logos] `marks` (by unit, may be empty): the business's mark and
/// trading name, drawn on its sign as its logo and wordmark.
pub fn draw(g: &mut Geometry, c: &Ctx, units: &[nd_sim::buildings::Unit], marks: &[Option<(crate::logo::Mark, String)>], seed: u64) {
    let shops: Vec<(usize, &nd_sim::buildings::Unit)> = units.iter().enumerate().filter(|(_, u)| u.shopfront).collect();
    if shops.is_empty() {
        return;
    }
    // The ground floor's mass, lot-local; the street is on its low-y side.
    let Some((lo, hi)) = super::brand::extent(g, c, 1.8, SIGN_Y + 0.6) else { return };
    let front = Face::from_edge(Vec2::new(lo.x, lo.y), Vec2::new(hi.x, lo.y));
    if front.len < 4.0 {
        return;
    }
    let n = shops.len() as f32;
    let seg = front.len / n;
    let w = (seg * 0.78).min(8.0);
    // [r19-feat2] A building whose own business has no shopfront (an
    // office, a hotel) hangs its own board over the middle of the front,
    // where a single shop's sign also falls: the shops' signs stand a
    // little proud of it, so the shop shows where its door is.
    let proud = if units.iter().any(|u| u.shopfront && u.occupant == nd_sim::buildings::Occupant::Main) { 0.0 } else { PROUD };
    let mut slots = Vec::new();
    for (i, (ui, _)) in shops.iter().enumerate() {
        let t = -front.len * 0.5 + seg * (i as f32 + 0.5);
        // On the facade; narrower by a corner that leaves the lot (a
        // slanted side line), none if even that does not fit.
        let fits = |w: f32| c.all_inside(&[front.at(t - w * 0.5, 0.0), front.at(t + w * 0.5, 0.0)]);
        let w = if fits(w) { w } else if fits(w * 0.5) { w * 0.5 } else { continue };
        slots.push((*ui, t, w));
    }
    draw_signs(g, c, &front, &slots, units, marks, seed, proud);
}

/// [r25-viewdeck] Signs over shopfronts at given places on `front`: each
/// slot is a unit (index into `units`), the middle of its front along the
/// face and the sign's width. A style that lays out its own shop bays (the
/// ferry terminal's) hangs its tenants' signs over them with this.
#[allow(clippy::too_many_arguments)]
pub fn draw_signs(g: &mut Geometry, c: &Ctx, front: &Face, slots: &[(usize, f32, f32)], units: &[nd_sim::buildings::Unit], marks: &[Option<(crate::logo::Mark, String)>], seed: u64, proud: f32) {
    let f = &c.frame;
    let front = *front;
    let signs = &c.palette.sign_colors;
    for (i, &(ui, t, w)) in slots.iter().enumerate() {
        let Some(u) = units.get(ui) else { continue };
        let ui = &ui;
        // [r19-feat2] Its door, for the renderer (lunch-goers stand there).
        let foot = front.at(t, 0.0);
        let out3 = f.dir3(front.out);
        g.shop_doors.push(crate::surface::ShopDoor { unit: *ui, at: f.to_world(foot.x, foot.y), out: Vec2::new(out3.x, out3.z) });
        if u.vacant() {
            // [r22-signs] Lettered: TO LET or FOR LEASE; none of its own
            // when the style's board over the front says it already.
            if c.signs.let_already_shown() {
                continue;
            }
            to_let_board(g, c, &front, t, SIGN_Y, -0.02, w, 0.4, nd_sim::hash::mix2(seed, *ui as u64 + 0x7E7));
            continue;
        }
        let k = (nd_sim::hash::mix2(seed, i as u64 + 1) % signs.len().max(1) as u64) as usize;
        let col = signs.get(k).copied().unwrap_or([1.0, 0.3, 0.8]);
        front.bx(g, f, Matte, t, SIGN_Y, proud, Vec3::new(w, 0.8, 0.16), BOARD);
        // [r17-logos] The business's own mark and name.
        if let Some((mark, name)) = marks.get(*ui).and_then(|m| m.as_ref()) {
            branded_sign(g, c, &front, t, w, proud, mark, name);
            continue;
        }
        // [r4-leisure-places] A place to eat or go out spells out its trade.
        match u.sign.and_then(nd_sim::leisure::sign_word) {
            Some(word) => {
                let h = ((w * 0.85) / ((4 * word.len()) as f32 - 1.0) * 5.0).min(0.5);
                super::eatout::neon_word(g, c, &front, t, SIGN_Y, proud + 0.1, h, word, mul(col, 1.6));
            }
            None => front.decal(g, f, Glow, t, SIGN_Y, proud + 0.1, w * 0.9, 0.42, mul(col, 2.2)),
        }
    }
}

/// [r17-logos] A shop sign with the business's logo at its left end and
/// its name beside it in the brand's type, lit in the brand colour. Seen
/// from afar it is a strip of the brand colour along the board's foot (in
/// the base mesh); the logo and the letters are close detail (`Lod::Near`).
fn branded_sign(g: &mut Geometry, c: &Ctx, front: &Face, t: f32, w: f32, proud: f32, mark: &crate::logo::Mark, name: &str) {
    use crate::logo::{self, Ink, Paint, Place, Tess};
    let f = &c.frame;
    let paint = Paint::lit(mark, 2.0);
    front.decal(g, f, Glow, t, SIGN_Y - 0.33, proud + 0.09, w * 0.94, 0.06, paint.brand);
    let out = f.dir3(front.out).normalize_or_zero();
    let read = (-out).cross(Vec3::Y).normalize_or_zero();
    let side = 0.62;
    // [r19-feat2] The name reads along `read`, which is the face's
    // `-tangent`: the logo goes at the `+tangent` end and the name runs
    // from it across the board (it began at the other end and ran off the
    // board's end into the air: a tenant's name floated beside the
    // building, as if the shop were next door).
    let lx = t + w * 0.5 - 0.12 - side * 0.5;
    let room = w - side - 0.4;
    let ty = logo::type_of(mark);
    let name = name.to_uppercase();
    let nh = (room / logo::text_w(&name, 1.0, ty)).min(0.42);
    g.lod(crate::surface::Lod::Near, |g| {
        let t3 = logo::tessellate(mark);
        let place = Place { centre: f.at2(front.at(lx, proud + 0.1), SIGN_Y), right: read * (side * 0.5), up: Vec3::Y * (side * 0.5), normal: out, lift: 0.004 };
        logo::emit(g.part(Glow), &t3, &place, &paint, 1.0);
        if nh >= 0.12 {
            let x0 = lx - side * 0.5 - 0.14;
            let (p, _) = logo::text_prims(&name, 0.0, -nh * 0.5, nh, ty, Ink::Brand);
            let mut tt = Tess::default();
            tt.add(&p);
            let place = Place { centre: f.at2(front.at(x0, proud + 0.1), SIGN_Y), right: read, up: Vec3::Y, normal: out, lift: 0.004 };
            logo::emit(g.part(Glow), &tt, &place, &paint, 1.0);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::surface::Surface;
    use nd_sim::buildings::{Occupant, Unit};
    use nd_sim::world::{World, WorldConfig};

    /// [tenants] A block of flats with three shopfronts, two let and one
    /// to let, wears up to two lit signs (and boards) over its street front,
    /// low down, on almost every style; without units it is drawn as before.
    #[test]
    fn a_sign_over_each_shop_on_the_street_front() {
        let mut w = World::new(WorldConfig::default());
        w.add_road(&[glam::Vec2::new(-200.0, 0.0), glam::Vec2::new(200.0, 0.0)], 1, 1);
        w.add_zone(vec![glam::Vec2::new(-150.0, 8.0), glam::Vec2::new(150.0, 8.0), glam::Vec2::new(150.0, 80.0), glam::Vec2::new(-150.0, 80.0)], LandUse::Residential);
        let mut lots: Vec<Lot> = w.lots.values().filter(|l| l.usable()).cloned().collect();
        lots.sort_by(|a, b| b.area().total_cmp(&a.area()));
        let lot = &lots[0];
        let (rules, pal) = (BuildingRules::default(), Palette::default());
        let unit = |occupant| Unit { lo: 0, hi: 0, share: 1.0 / 3.0, area: 80.0, shopfront: true, jobs: 3, occupant, vacant_since: 0, role: Default::default(), sign: None };
        let units = [unit(Occupant::Main), unit(Occupant::Vacant), unit(Occupant::Main)];
        let mut drawn = 0;
        for seed in 0..12u64 {
            let plain = generate_building(lot, LandUse::Residential, 6, Tier::Mid, 1.0, seed, &rules, &pal, &Extras::default());
            let signed = generate_building(lot, LandUse::Residential, 6, Tier::Mid, 1.0, seed, &rules, &pal, &Extras { units: &units, ..Extras::default() });
            let glow = |g: &crate::surface::Geometry| g.parts.get(Surface::Glow.index()).map_or(0, |m| m.positions.len());
            let matte = |g: &crate::surface::Geometry| g.parts.get(Surface::Matte.index()).map_or(0, |m| m.positions.len());
            if glow(&signed) > glow(&plain) {
                drawn += 1;
                // Two lit signs (a quad each), boards for all three.
                assert!(glow(&signed) - glow(&plain) <= 2 * 4, "seed {seed}");
                assert!(matte(&signed) > matte(&plain));
                let new: Vec<_> = signed.parts[Surface::Glow.index()].positions[glow(&plain)..].to_vec();
                assert!(new.iter().all(|p| p[1] > 2.5 && p[1] < 4.0), "over the shop doors: {new:?}");
            }
        }
        assert!(drawn >= 10, "signs on most styles: {drawn} of 12");
    }

    /// [r22-signs] (Harvey's flags 2 of 11-29 and 24 of 11-28) The style's
    /// own boards name the businesses really there, each once; a home with
    /// no shop gets none (it read LOANS); spare boards on a shop building
    /// are a couple of framed ads, on a run-down one an old painted word,
    /// never a made-up live trade; boards drawn into a throwaway mesh are
    /// not used up; tenants upstairs get a board each.
    #[test]
    fn sign_boards_follow_the_tenants() {
        use crate::ads::Ad;
        use crate::logo::Mark;
        use nd_sim::BuildingId;
        let unit = |shopfront, occupant| Unit { lo: 0, hi: 0, share: 0.5, area: 80.0, shopfront, jobs: 3, occupant, vacant_since: 0, role: Default::default(), sign: None };
        let src = |_: u64| Vec::new();
        let live = || Some(crate::ads::AdSource(&src));
        fn take_all<'a>(p: &SignPlan<'a>) -> Vec<Board<'a>> {
            (0..6).map(|_| p.take()).collect()
        }
        // A block of flats with an empty shop (Habitat 19-E): the style's
        // first board says TO LET (the shopfront then hangs none of its
        // own), the rest nothing (it said LOANS).
        let units = [unit(true, Occupant::Vacant)];
        let flats = SignPlan::new(Style::Tenement, LandUse::Residential, 0.0, &Extras { units: &units, ads: live(), ..Extras::default() });
        let boards = take_all(&flats);
        assert_eq!(boards[0], Board::ToLet);
        assert!(boards[1..].iter().all(|b| *b == Board::Nothing));
        assert!(flats.let_already_shown() && !flats.let_already_shown());
        let walkup = SignPlan::new(Style::Tenement, LandUse::Residential, 0.0, &Extras::default());
        assert!(take_all(&walkup).iter().all(|b| *b == Board::Nothing));
        // An office tower (Helix Data): its name once, then two ads.
        let helix = Ad { mark: Mark::local("Helix Data"), name: "Helix Data".into(), slogan: String::new() };
        let units = [unit(true, Occupant::Vacant), unit(false, Occupant::Main), unit(false, Occupant::Main)];
        let ex = Extras { units: &units, own: Some(&helix), business: Some(nd_sim::BusinessKind::Office), ads: live(), ..Extras::default() };
        let tower = SignPlan::new(Style::SlabTower, LandUse::Commercial, 0.1, &ex);
        let boards = take_all(&tower);
        assert!(matches!(boards[0], Board::Name(_, "Helix Data")), "{boards:?}");
        assert_eq!(&boards[1..], &[Board::ToLet, Board::Ad, Board::Ad, Board::Nothing, Board::Nothing]);
        // Run down: one old painted word after the name, no ads.
        let worn = SignPlan::new(Style::SlabTower, LandUse::Commercial, 0.7, &ex);
        assert_eq!(&take_all(&worn)[1..4], &[Board::ToLet, Board::Ghost, Board::Nothing]);
        // A throwaway draw takes nothing.
        let dry = SignPlan::new(Style::SlabTower, LandUse::Commercial, 0.1, &ex);
        assert_eq!(dry.dry(|| dry.take()), Board::Nothing);
        assert!(matches!(dry.take(), Board::Name(_, "Helix Data")));
        // A shop whose own business has the shopfront: its sign is the
        // shopfront's, not the style's again; a tenant upstairs has a board.
        let tid = BuildingId::default();
        let units = [unit(true, Occupant::Main), unit(false, Occupant::Tenant(tid))];
        let marks = [Some((Mark::local("Helix Data"), "Helix Data".to_string())), Some((Mark::local("Opal Dental"), "Opal Dental".to_string()))];
        let ex = Extras { units: &units, shop_marks: &marks, own: Some(&helix), business: Some(nd_sim::BusinessKind::Office), ads: live(), ..Extras::default() };
        let shop = SignPlan::new(Style::SlabTower, LandUse::Commercial, 0.1, &ex);
        let boards = take_all(&shop);
        assert!(matches!(boards[0], Board::Name(_, "Opal Dental")), "{boards:?}");
        assert!(!boards.iter().any(|b| matches!(b, Board::Name(_, "Helix Data"))));
        // An empty shop building in a live city: TO LET, then ads.
        let empty = SignPlan::new(Style::SlabTower, LandUse::Commercial, 0.1, &Extras { ads: live(), ..Extras::default() });
        assert_eq!(&take_all(&empty)[..3], &[Board::ToLet, Board::Ad, Board::Ad]);
    }

    /// [r22-signs] Drawn: on a home with no shop, sign boards and hanging
    /// signs put nothing up (they spelled trade words in neon); on an
    /// office, the first board spells its business and the next is a
    /// framed ad (steel frame and lit screen).
    #[test]
    fn sign_boards_on_a_home_and_an_office() {
        use crate::surface::Geometry;
        let mut w = World::new(WorldConfig::default());
        w.add_road(&[glam::Vec2::new(-200.0, 0.0), glam::Vec2::new(200.0, 0.0)], 1, 1);
        w.add_zone(vec![glam::Vec2::new(-150.0, 8.0), glam::Vec2::new(150.0, 8.0), glam::Vec2::new(150.0, 80.0), glam::Vec2::new(-150.0, 80.0)], LandUse::Residential);
        let lot = w.lots.values().find(|l| l.usable()).cloned().expect("a lot");
        let (rules, pal) = (BuildingRules::default(), Palette::default());
        let finish = |lu| Finish { rules: rules.for_land_use(lu), style: rules.style(Tier::Mid), palette: &pal };
        let face = Face::from_edge(glam::Vec2::new(-4.0, -4.0), glam::Vec2::new(4.0, -4.0));
        let home = Ctx::new(&lot, Style::Tenement, LandUse::Residential, 4, Tier::Mid, 0.9, 3, finish(LandUse::Residential), &Extras::default());
        let mut g = Geometry::default();
        let mut rng = <rand_chacha::ChaCha8Rng as rand::SeedableRng>::seed_from_u64(1);
        for _ in 0..4 {
            super::super::parts::sign_board(&mut g, &home, &mut rng, &face, 0.0, 3.3, 4.0, 0.6);
            super::super::parts::vertical_sign(&mut g, &home, &mut rng, &face, 1.0, 4.0, 6.0);
        }
        assert_eq!(g.triangle_count(), 0, "a home put up a sign");
        let ad = crate::ads::Ad { mark: crate::logo::Mark::local("Helix Data"), name: "Helix Data".into(), slogan: String::new() };
        let ex = Extras { own: Some(&ad), business: Some(nd_sim::BusinessKind::Office), ..Extras::default() };
        let office = Ctx::new(&lot, Style::SlabTower, LandUse::Commercial, 8, Tier::Mid, 0.9, 3, finish(LandUse::Commercial), &ex);
        let glow = |g: &Geometry| g.parts.get(Surface::Glow.index()).map_or(0, |m| m.positions.len());
        let metal = |g: &Geometry| g.parts.get(Surface::Metal.index()).map_or(0, |m| m.positions.len());
        // A hanging sign too short for the name leaves it to the boards.
        let mut short = Geometry::default();
        super::super::parts::vertical_sign(&mut short, &office, &mut rng, &face, 1.0, 4.0, 1.0);
        assert_eq!(short.triangle_count(), 0);
        let mut name = Geometry::default();
        super::super::parts::sign_board(&mut name, &office, &mut rng, &face, 0.0, 3.3, 4.0, 0.6);
        assert!(glow(&name) > 40 && metal(&name) == 0, "the name in letters: {}", glow(&name));
        let mut framed = Geometry::default();
        super::super::parts::sign_board(&mut framed, &office, &mut rng, &face, 0.0, 3.3, 4.0, 0.6);
        assert!(glow(&framed) > 0 && metal(&framed) > 0, "an ad in a frame");
    }
}
