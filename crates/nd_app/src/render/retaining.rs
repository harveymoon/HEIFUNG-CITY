//! [review] Retaining walls where a corner lot, levelled to its front
//! street, stands over a lower side street (`nd_sim::landscape::Retaining`,
//! `nd_procgen::terrain::retaining_walls`). Built at their own heights (not
//! lifted) and rebuilt only when the walls change. [r15-hillside] With them
//! the floors and sides of the lots cut out of the ground mesh
//! (`nd_procgen::lot_ground`).

use bevy::prelude::*;
use nd_procgen::Surface;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use super::{despawn_all, to_mesh, Materials};
use crate::assets::GameAssets;
use crate::sim::Sim;

#[derive(Component)]
pub(super) struct RetainingTag;

/// The walls and the cut lots' floors and sides as meshes (concrete, dirt).
/// [r33-play] `halt` is asked between the two passes (a job on the pool
/// lets go of the world for a player's edit).
fn build_retaining(w: &nd_sim::World, palette: &nd_procgen::Palette, halt: &dyn Fn() -> bool) -> Option<(Option<Mesh>, Option<Mesh>)> {
    let (mut walls, mut caps) = nd_procgen::terrain::retaining_walls(w, palette);
    if halt() {
        return None;
    }
    // [r15-hillside] The lots cut out of the ground mesh: their floors and
    // banks with the ground, their tall sides with the walls.
    let (earth, sides) = nd_procgen::lot_ground::lot_ground(w, palette);
    caps.append(&earth);
    walls.append(&sides);
    Some(((!walls.is_empty()).then(|| to_mesh(&walls, true)), (!caps.is_empty()).then(|| to_mesh(&caps, true))))
}

/// [r33-play] The key the walls were drawn for (and the city change count
/// it was worked out at), and a redraw on the async pool with its key.
#[derive(Default)]
pub(super) struct RetainingState {
    last: Option<u64>,
    seen: Option<(u64, u64)>,
    key: u64,
    job: Option<(super::cell_jobs::CellJob<(Option<Mesh>, Option<Mesh>)>, u64)>,
}

fn spawn_retaining(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials, built: (Option<Mesh>, Option<Mesh>)) {
    if let Some(walls) = built.0 {
        commands.spawn((Mesh3d(meshes.add(walls)), MeshMaterial3d(mats.surface(Surface::Concrete)), Transform::IDENTITY, RetainingTag));
    }
    if let Some(caps) = built.1 {
        commands.spawn((Mesh3d(meshes.add(caps)), MeshMaterial3d(mats.surface(Surface::Dirt)), Transform::IDENTITY, RetainingTag));
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_retaining(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    existing: Query<Entity, With<RetainingTag>>,
    mut st: Local<RetainingState>,
) {
    let _t = crate::frame_stats::span("sync_retaining");
    let w = &sim.world;
    // [r33-play] The key looks through every building and pad: worked out
    // again only when the city on screen changed.
    let seen = (w.changes(), sim.generation);
    if st.seen != Some(seen) || assets.palette_changed || sim.full_rebuild {
        st.seen = Some(seen);
        let mut h = DefaultHasher::new();
        for r in &w.ground.retaining {
            (r.a.x.to_bits(), r.a.y.to_bits(), r.b.x.to_bits(), r.b.y.to_bits(), r.top.to_bits(), r.foot_a.to_bits(), r.foot_b.to_bits()).hash(&mut h);
        }
        // [r15-hillside] The cut lots' floors and sides follow every pad and
        // the ground drawn round them.
        w.ground.version().hash(&mut h);
        nd_procgen::holes::holes_key(w).hash(&mut h);
        w.relief.hash(&mut h);
        st.key = h.finish();
    }
    let key = st.key;
    let current = st.last == Some(key) && !assets.palette_changed && !sim.full_rebuild;
    // [r33-play] A redraw on the pool (DC2: the whole city's walls and cut
    // lots, 176 ms in one frame at 16x, each time a pad changed in play):
    // the old walls shown until it is done, then swapped in the same frame.
    if let Some((job, k)) = st.job.as_mut() {
        let k = *k;
        // A job for an older key is still drawn when done (at 16x the
        // pads change every batch: dropping it would never draw at all);
        // the next starts after it.
        if current || assets.palette_changed || sim.full_rebuild {
            st.job = None;
        } else if job.finished() {
            let built = job.take();
            st.job = None;
            if let Some(built) = built {
                despawn_all(&mut commands, &existing);
                spawn_retaining(&mut commands, &mut meshes, &mats, built);
                st.last = Some(k);
            }
            return;
        } else {
            return;
        }
    }
    if current {
        return;
    }
    if !w.relief {
        st.last = Some(key);
        despawn_all(&mut commands, &existing);
        return;
    }
    // In play (not a palette change): on the pool.
    // [r38-load] And a new city's, under the loading card.
    let repaint = st.last.is_some() && !assets.palette_changed;
    if (repaint || sim.full_rebuild) && super::cell_jobs::off_thread(&sim) {
        if sim.full_rebuild {
            st.last = None;
        }
        let palette = assets.palette.clone();
        let job = super::cell_jobs::CellJob::start(sim.world.lend(), move |w, halt| build_retaining(w, &palette, halt));
        st.job = Some((job, key));
        return;
    }
    st.last = Some(key);
    despawn_all(&mut commands, &existing);
    let built = build_retaining(w, &assets.palette, &|| false).expect("never halted");
    spawn_retaining(&mut commands, &mut meshes, &mats, built);
}
