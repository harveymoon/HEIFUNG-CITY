//! [r39-people] (PT31-14) Where hulls go: around swimmers, piers and shoals.

use super::fairway::SWIM_OUT;
use super::*;
use crate::world::attractions_tests::pier_on_the_coast;

/// Harvey: "boats are driving over swimming people ... boats are forbidden
/// around beaches. also boats should avoid piers". A ferry's way along the
/// shore, straight through a pier and the shallows beside it, goes around
/// the end of the pier in deep water, and starts and ends where it did.
#[test]
fn a_ferry_goes_around_the_pier_and_the_shallows() {
    let (w, id, along) = pier_on_the_coast();
    let deck = w.attractions.piers[&id].clone();
    let half = deck.root.lerp(deck.tip, 0.5);
    let (a, b) = (half - along * 260.0 + deck.seaward * 60.0, half + along * 260.0 + deck.seaward * 60.0);
    let straight = vec![a, half, b];
    let hull = ShipKind::Ferry.hull();
    let fairways = w.fairways();
    let ends = [a, b];
    let fouls = |way: &[Vec2]| (0..=400).map(|k| crate::geom::point_along(way, crate::geom::path_length(way) * k as f32 / 400.0).0).filter(|p| fairways.foul(*p, hull, &ends)).count();
    assert!(fouls(&straight) > 0, "the straight way runs through the pier");
    let way = fairways.keep(&straight, hull);
    assert_eq!((way[0], *way.last().unwrap()), (a, b));
    assert_eq!(fouls(&way), 0, "clear of it all: {way:?}");
    assert!(way.iter().all(|p| w.landscape.is_water(*p)), "on the water: {way:?}");
    // A way in clear water is left as it is.
    let out = deck.seaward * 200.0;
    let far = vec![deck.tip + out - along * 100.0, deck.tip + out + along * 100.0];
    assert_eq!(fairways.keep(&far, hull), far);
}

/// The swimming area off a beach is closed to every hull, and a way past
/// it keeps well off the buoys.
#[test]
fn no_hull_goes_through_a_swimming_area() {
    let (mut w, id, along) = pier_on_the_coast();
    // The pier's own lot as a beach, its pier taken away.
    let sea = w.attractions.piers[&id].seaward;
    let lot = w.buildings[id].lot;
    w.attractions.piers.clear();
    w.lots[lot].shore.seaward = sea;
    w.shore.beaches.insert(id, Default::default());
    let edge = crate::geom::extents(&w.lots[lot].polygon, sea).1;
    let off = w.lots[lot].center + sea * (edge - w.lots[lot].center.dot(sea));
    let buoys = off + sea * (SWIM_OUT - 10.0);
    let fairways = w.fairways();
    assert!(fairways.swimmers(buoys, 0.0) && !fairways.swimmers(off + sea * (SWIM_OUT + 10.0), 0.0));
    for hull in [ShipKind::Ferry.hull(), crate::boats::BoatKind::JetSki.hull()] {
        let way = fairways.keep(&[buoys - along * 250.0 + sea * 60.0, buoys, buoys + along * 250.0 + sea * 60.0], hull);
        let len = crate::geom::path_length(&way);
        let closest = (0..=400).map(|k| crate::geom::point_along(&way, len * k as f32 / 400.0).0).filter(|p| fairways.swimmers(*p, hull.beam * 0.5)).count();
        assert_eq!(closest, 0, "{way:?}");
    }
}
