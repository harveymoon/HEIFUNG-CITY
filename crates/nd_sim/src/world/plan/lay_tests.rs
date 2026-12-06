//! [r30-roads] Tests for laying a way (`lay.rs`): the preview of a road is
//! the road built, and roads drawn to nested rings (PT31-29).

use super::*;
use crate::roads::WaySpec;

fn flat() -> World {
    World::new(WorldConfig { landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() })
}

/// Every road of `w`'s plan previewed on the city without it, against
/// what the plan builds for it: the roads whose preview is not the road
/// built, in words.
fn mismatches(w: &World, tol: f32) -> Vec<String> {
    let ids: Vec<GestureId> = w.master.gestures.iter().filter(|(_, g)| g.is_road()).map(|(id, _)| *id).collect();
    ids.into_iter()
        .filter_map(|id| {
            let c = w.preview_vs_build(id)?;
            (!c.matches(tol)).then(|| format!("road {}: {c:?}", id.0))
        })
        .collect()
}

#[test]
fn the_preview_of_every_road_is_the_road_built() {
    let mut demo = World::new(WorldConfig::default());
    crate::scenarios::demo_district(&mut demo);
    let legacy = World::from_ron(&crate::world::legacy_save_text()).expect("legacy loads");
    for (name, w) in [("demo", &demo), ("legacy town", &legacy)] {
        let bad = mismatches(w, 1.5);
        assert!(bad.is_empty(), "{name}: {} of the roads preview otherwise than they are built:\n{}", bad.len(), bad.join("\n"));
    }
}
