//! [r40-junction] (PT31-5) Junction edits leave nothing placed beside a
//! street on the asphalt they lay (`World::placed_on_asphalt`).

use super::*;
use crate::food_trucks::{TruckKind, TruckPlace};
use crate::junctions::CrossingUpgrade;
use crate::roads::RoadKind;

fn street(points: Vec<Vec2>) -> Gesture {
    Gesture::Road { points, lanes_fwd: 2, lanes_bwd: 2, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None }
}

/// The demo district, built and moved into (food trucks need households).
fn demo() -> World {
    let mut w = World::new(WorldConfig::default());
    w.drain_events();
    crate::scenarios::demo_district(&mut w);
    crate::world::test_util::run(&mut w, 200);
    crate::world::test_util::finish_all(&mut w);
    crate::world::test_util::run(&mut w, 10 * 60);
    assert!(w.households.len() >= 3, "people moved in: {}", w.households.len());
    // [r42-hkbugs] Enough to buy out what the works take.
    w.economy.treasury = 10_000_000.0;
    w
}

/// Harvey rebuilt a junction on the island and its footbridges' stairs, a
/// food truck with its queue and the bike racks on the corner were left
/// in the new lanes. On the demo district: footbridges round three
/// junctions, a truck trading at the curb by each, the shops' racks; then
/// a roundabout laid over one junction, a wide street brought into
/// another at a sharp angle, and the third moved 9 m. After each, nothing
/// stands on the asphalt, the trucks are at a clear pitch or home, and the
/// footbridges stand (or, where no pavement is left for them, are not
/// built and their crosswalks stay open).
#[test]
fn junction_edits_leave_nothing_on_the_asphalt() {
    let mut w = demo();
    let junctions = [Vec2::new(0.0, -140.0), Vec2::new(0.0, 0.0), Vec2::new(-140.0, 0.0)];
    let mut refused = Vec::new();
    for &j in &junctions {
        let mids: Vec<Vec2> = w.walk.crossings.iter().filter(|c| c.kind != crate::walk::CrossingKind::Jay && c.mid.distance(j) < 25.0).map(|c| c.mid).collect();
        for mid in mids {
            if let Some(k) = w.crosswalk_at(mid, 2.5) {
                if let Err(e) = w.set_crossing_upgrade(k, CrossingUpgrade::Footbridge) {
                    refused.push(e);
                }
            }
        }
    }
    let bridges = w.walk.footbridges.len();
    assert!(bridges >= 3, "footbridges round the junctions: {bridges}, refused {refused:?}");
    let households: Vec<HouseholdId> = w.households.keys().take(3).collect();
    for (&j, &hh) in junctions.iter().zip(&households) {
        let id = w.found_food_truck(TruckKind::Taco, Some(hh)).expect("a truck");
        let pitch = w.find_pitch(j + Vec2::new(12.0, 12.0), false).expect("a pitch by the junction");
        w.food_trucks.trucks[id].place = TruckPlace::Pitch { pitch, open: true };
    }
    assert_eq!(w.food_trucks.trucks.len(), 3, "a truck by each junction");
    w.refresh_bike_racks();
    let racks = w.vehicles.bikes.racks.len();
    assert_eq!(w.placed_on_asphalt(), Vec::new(), "before the edits");

    // A roundabout over the first, a wide street into the second at a
    // sharp angle, the third junction moved 9 m.
    let sharp = Vec2::from_angle(20f32.to_radians());
    let edits: [(&str, Box<dyn Fn(&mut World)>); 3] = [
        ("a roundabout", Box::new(|w: &mut World| {
            w.add_roundabout(Vec2::new(0.0, -140.0), 20.0, 2).expect("a roundabout");
        })),
        ("a sharp arm", Box::new(move |w: &mut World| {
            w.add_gesture(street(vec![sharp * 120.0, Vec2::ZERO]));
        })),
        ("a junction moved", Box::new(|w: &mut World| {
            let id = *w.master.gestures.iter().find(|(_, g)| matches!(g, Gesture::Road { kind: RoadKind::Street, points, .. } if points.iter().all(|p| (p.x + 140.0).abs() < 0.5))).expect("the street through the third").0;
            let mut g = w.master.gestures[&id].clone();
            if let Gesture::Road { points, .. } = &mut g {
                *points = vec![Vec2::new(-140.0, -280.0), Vec2::new(-131.0, 0.0), Vec2::new(-140.0, 280.0)];
            }
            w.set_gesture(id, g, true);
        })),
    ];
    for (what, edit) in edits.iter() {
        edit(&mut w);
        w.try_implement().unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(w.placed_on_asphalt(), Vec::new(), "after {what}");
        for t in w.food_trucks.trucks.values() {
            if let TruckPlace::Pitch { pitch, .. } = t.place {
                assert!(w.pitch_clear(&pitch, t.kind.cart()), "{what}: a truck at a pitch the works took");
            }
        }
        // A crosswalk is closed only under a footbridge that stands.
        for (k, c) in w.walk.crossings.iter().enumerate() {
            let bridge_rule = w.crosswalks.rules.iter().any(|r| r.upgrade == CrossingUpgrade::Footbridge && r.at.distance(c.mid) < 2.0);
            if c.closed && bridge_rule {
                assert!(w.walk.footbridges.iter().any(|f| f.crossing as usize == k), "{what}: crosswalk {k} closed under no footbridge");
            }
        }
        crate::world::test_util::run(&mut w, 30);
    }
    assert!(w.vehicles.bikes.racks.len() + 4 >= racks, "the racks moved to the curb, not taken away: {} of {racks}", w.vehicles.bikes.racks.len());
}

/// A street laid across the curb where a food truck trades paves its
/// pitch: the truck moves to a clear pitch (or goes home), and neither it
/// nor its queue is left on the new street's asphalt
/// (`resettle_food_trucks`).
#[test]
fn a_truck_whose_pitch_is_paved_moves() {
    let mut w = demo();
    let hh = w.households.keys().next().expect("a household");
    let id = w.found_food_truck(TruckKind::Taco, Some(hh)).expect("a truck");
    let pitch = w.find_pitch(Vec2::new(0.0, -70.0), false).expect("a pitch mid-block");
    w.food_trucks.trucks[id].place = TruckPlace::Pitch { pitch, open: true };
    assert!(w.pitch_clear(&pitch, false), "a clear pitch to begin with");
    let out = pitch.out();
    w.add_gesture(street(vec![pitch.pos - out * 60.0, pitch.pos + out * 60.0]));
    w.try_implement().expect("the street across the pitch");
    let trucks: Vec<_> = w.placed_on_asphalt().into_iter().filter(|(what, ..)| what.starts_with("food truck")).collect();
    assert_eq!(trucks, Vec::new(), "the truck and its queue off the new street");
    match w.food_trucks.trucks[id].place {
        TruckPlace::Pitch { pitch: now, .. } => {
            assert!(w.pitch_clear(&now, false), "at a clear pitch");
            assert!(now.pos.distance(pitch.pos) > 1.0, "moved from the paved one");
        }
        _ => {}
    }
}
