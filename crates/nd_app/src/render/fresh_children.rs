//! [r45-cars] A part hung on something that stands still.
//!
//! Bevy hands a parent's place down to its children only where something in
//! the tree has changed. Looking for those trees (`mark_dirty_trees`,
//! 0.19.1) it tells entities apart by their index alone: a child spawned in
//! the frame in which another gave that index back is taken for the old one,
//! and its parents are not marked. Under a parent that moves this heals in
//! the next frame. Under one that stands still the child stays at the
//! world's origin for good: after a jump of the camera, which gives back and
//! hands out thousands of parts at once, every few parked cars were gone.
//!
//! So whatever gets a child is marked at that moment, up to its root.
//!
//! [r45-polish] And a part hung on somebody who is taken down in the same
//! frame would be left at the origin without a parent ([`spawn_on`]).

use bevy::prelude::*;
use bevy::transform::components::TransformTreeChanged;

pub(super) fn mark_parents(on: On<Add, ChildOf>, parents: Query<&ChildOf>, mut trees: Query<&mut TransformTreeChanged>) {
    let mut at = on.entity;
    while let Ok(p) = parents.get(at) {
        at = p.parent();
        if let Ok(mut t) = trees.get_mut(at) {
            t.set_changed();
        }
    }
}

/// Spawn `part` as a child of `on`, or nothing if that is gone by the time
/// the commands run. (Wheels and parked bikes of the old city lay at the
/// middle of the map after another was loaded.)
pub(super) fn spawn_on(commands: &mut Commands, on: Entity, part: impl Bundle) -> Entity {
    let e = commands.spawn_empty().id();
    commands.queue(move |w: &mut World| {
        if w.get_entity(on).is_ok() {
            w.entity_mut(e).insert((part, ChildOf(on)));
        } else {
            w.despawn(e);
        }
    });
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wheel is hung on its car, and none is left of a car that went in the
    /// same frame.
    #[test]
    fn a_part_goes_with_whoever_is_gone() {
        let mut w = World::new();
        let (stays, goes) = (w.spawn_empty().id(), w.spawn_empty().id());
        let mut c = w.commands();
        c.entity(goes).despawn();
        let [on, off] = [stays, goes].map(|car| spawn_on(&mut c, car, Name::new("wheel")));
        w.flush();
        assert_eq!(w.get::<ChildOf>(on).map(|p| p.parent()), Some(stays));
        assert!(w.get::<Name>(on).is_some() && w.get_entity(off).is_err());
    }

    /// Parts hung on something that stands still get its place, also when
    /// thousands of others were taken down in the same frame.
    #[test]
    fn a_part_on_a_standing_parent_gets_its_place() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin)).add_observer(mark_parents);
        let w = app.world_mut();
        let parked = w.spawn(Transform::from_xyz(100.0, 0.0, 0.0)).id();
        let door = w.spawn((Transform::from_xyz(1.0, 0.0, 0.0), ChildOf(parked))).id();
        let old = w.spawn(Transform::IDENTITY).id();
        let parts: Vec<Entity> = (0..4000).map(|_| w.spawn((Transform::IDENTITY, ChildOf(old))).id()).collect();
        app.update();
        app.update();
        let w = app.world_mut();
        for e in &parts {
            w.despawn(*e);
        }
        // Others take up indices until the ones given back first come around.
        let early: Vec<_> = parts[..600].iter().map(|p| p.index()).collect();
        let mut fresh = Vec::new();
        for _ in 0..4000 {
            let e = w.spawn(Transform::from_xyz(2.0, 0.0, 0.0)).id();
            if fresh.len() < 8 && early.contains(&e.index()) {
                w.entity_mut(e).insert(ChildOf([parked, door][fresh.len() % 2]));
                fresh.push(e);
            }
        }
        assert_eq!(fresh.len(), 8, "no index was used again: the test shows nothing");
        app.update();
        for (k, e) in fresh.iter().enumerate() {
            let x = app.world().get::<GlobalTransform>(*e).expect("a place").translation().x;
            assert_eq!(x, if k % 2 == 0 { 102.0 } else { 103.0 }, "part {k}");
        }
    }
}
