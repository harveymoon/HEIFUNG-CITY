//! [tools] Footbridges in the world. (The Intersection editor edits on the
//! map itself: `ui::junction::on_map`.)

use bevy::prelude::*;
use std::hash::{Hash, Hasher};

use super::*;

/// Footbridge meshes.
#[derive(Component, Clone)]
pub struct FootbridgeTag;

/// Footbridges, rebuilt when the walk graph or the roads change.
pub(super) fn sync_footbridges(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, sim: Res<Sim>, assets: Res<GameAssets>, mats: Res<Materials>, mut last: Local<Option<u64>>, existing: Query<Entity, With<FootbridgeTag>>) {
    let _t = crate::frame_stats::span("sync_footbridges");
    let w = &sim.world;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (w.walk.version, w.roads.version, w.walk.footbridges.len(), w.relief).hash(&mut h);
    let key = h.finish();
    if *last == Some(key) && !assets.palette_changed && !sim.full_rebuild {
        return;
    }
    *last = Some(key);
    despawn_all(&mut commands, &existing);
    if w.walk.footbridges.is_empty() {
        return;
    }
    let geo = nd_procgen::footbridge::footbridges(w, &assets.palette);
    spawn_geometry(&mut commands, &mut meshes, &mats, &geo, FootbridgeTag);
}
