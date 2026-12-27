//! [districts] The district layer: each district's cells washed in its
//! colour with a bright border, rebuilt only when the districts change
//! (`Districts::version`) or the layer is turned on. The names are drawn by
//! the UI over the map (`ui::districts::labels`).
//!
//! [tourism] Visitors on foot (`stand_ins` draws them): their look with a
//! daypack and a camera.

use super::stand_ins::{self, Someone};
use super::*;
use nd_procgen::people::tourist_key;
use nd_sim::districts::{DistrictGrid, COLORS};
use nd_sim::tourism::TouristId;

#[derive(Component, Clone)]
#[require(super::depth::Shown = super::depth::both())]
pub(super) struct DistrictLayerTag;

#[derive(Component)]
pub(super) struct TouristTag;

#[derive(Resource, Default)]
pub(super) struct DistrictRender {
    /// Districts version and colour signature the layer was built for.
    shown: Option<(u64, u64)>,
    tourists: HashMap<TouristId, Entity>,
}

/// The fills (one quad per run of cells in a row) and borders of every
/// district, flat at the datum; `lift` sets it on the ground.
pub(super) fn district_mesh(grid: &DistrictGrid, colour_of: impl Fn(u16) -> Option<[f32; 3]>) -> MeshData {
    let mut m = MeshData::default();
    for r in 0..grid.rows {
        let mut c = 0;
        while c < grid.cols {
            let id = grid.get(c, r);
            let start = c;
            while c < grid.cols && grid.get(c, r) == id {
                c += 1;
            }
            let Some(col) = (id != 0).then(|| colour_of(id)).flatten() else { continue };
            // [r24-tiles] The grid may have grown over land bought.
            let (lo, hi) = (grid.corner(start, r), grid.corner(c, r + 1));
            let (x0, x1, y0, y1) = (lo.x, hi.x, lo.y, hi.y);
            let poly = [SVec2::new(x0, y0), SVec2::new(x1, y0), SVec2::new(x1, y1), SVec2::new(x0, y1)];
            m.ground_polygon(&poly, 0.55, [col[0] * 0.5, col[1] * 0.5, col[2] * 0.5, 0.16]);
        }
    }
    for (a, b, id) in grid.borders() {
        let Some(col) = colour_of(id) else { continue };
        // Inset the border a little into its own district so two
        // neighbours' borders sit side by side rather than on top.
        m.ground_strip(&[a, b], 1.6, 0.6, [col[0], col[1], col[2], 0.9]);
    }
    m
}

pub(super) fn sync_district_layer(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, sim: Res<Sim>, mats: Res<Materials>, overlays: Res<Overlays>, mut state: ResMut<DistrictRender>, q: Query<Entity, With<DistrictLayerTag>>) {
    let _t = crate::frame_stats::span("sync_district_layer");
    let w = &sim.world;
    if !overlays.districts {
        if state.shown.is_some() {
            despawn_all(&mut commands, &q);
            state.shown = None;
        }
        return;
    }
    let mut h = DefaultHasher::new();
    for d in &w.districts.list {
        (d.id, d.color).hash(&mut h);
    }
    let key = (w.districts.version, h.finish());
    if state.shown == Some(key) && !sim.full_rebuild {
        return;
    }
    despawn_all(&mut commands, &q);
    state.shown = Some(key);
    let colour_of = |id: u16| w.districts.get(id).map(|d| COLORS[d.color as usize % COLORS.len()]);
    let mut m = district_mesh(&w.districts.grid, colour_of);
    if m.is_empty() {
        return;
    }
    if !w.landscape.is_flat() {
        for p in &mut m.positions {
            p[1] += nd_procgen::drawn_ground::surface(w, SVec2::new(p[0], p[2]));
        }
    }
    commands.spawn((Mesh3d(meshes.add(to_mesh(&m, false))), MeshMaterial3d(mats.overlay.clone()), Transform::IDENTITY, NotShadowCaster, NotShadowReceiver, DistrictLayerTag));
}

pub(super) fn sync_tourists(mut commands: Commands, sim: Res<Sim>, people: Res<super::people::PeopleRender>, mut state: ResMut<DistrictRender>, mut q: Query<(&mut Someone, &mut Transform, &mut WayHeight), With<TouristTag>>) {
    let _t = crate::frame_stats::span("sync_tourists");
    let w = &sim.world;
    if sim.full_rebuild {
        // Ids are reused by a loaded world.
        for (_, e) in state.tourists.drain() {
            commands.entity(e).despawn();
        }
    }
    let gone: Vec<TouristId> = state.tourists.keys().copied().filter(|id| !w.tourism.tourists.contains_key(*id)).collect();
    for id in gone {
        if let Some(e) = state.tourists.remove(&id) {
            commands.entity(e).despawn();
        }
    }
    let f = sim.frac();
    for (id, t) in w.tourism.tourists.iter() {
        let known = state.tourists.get(&id).copied();
        // [r45-crowd] As the residents: around the corners, and on a deck, a
        // step or whatever is laid on the ground.
        let drawn = t.drawn_among(&people.crowd.cars, f);
        let foot = w.visitor_footing(t, &drawn);
        let at = Vec3::new(drawn.pos.x, foot.top + if w.relief { 0.0 } else { foot.way.unwrap_or(0.0) }, drawn.pos.y);
        if let Some((mut who, mut tf, mut way)) = known.and_then(|e| q.get_mut(e).ok()) {
            who.set_if_neq(Someone { hidden: !t.is_visible(), walking: t.prev_pos.distance_squared(t.pos) > 1e-4, ..*who });
            if t.is_visible() {
                *tf = who.stand(at, drawn.heading);
                if way.0 != foot.way {
                    way.0 = foot.way;
                }
            }
        } else if known.is_none() {
            let look = nd_sim::looks::Appearance::of_seed(t.seed, t.age, t.class);
            let who = Someone { hidden: !t.is_visible(), reach: super::vehicles::MOVERS_FAR.end, ..Someone::new(tourist_key(&look, t.age, t.class), look.stature(t.age), t.seed) };
            state.tourists.insert(id, commands.spawn((stand_ins::bundle(who, who.stand(at, drawn.heading)), Grounded, WayHeight(foot.way), TouristTag)).id());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_sim::districts::Districts;

    #[test]
    fn a_painted_square_is_one_quad_a_row_and_its_border() {
        let mut d = Districts::default();
        let id = d.create(None, 1, 0).unwrap();
        d.paint_polygon(&[SVec2::new(0.0, 0.0), SVec2::new(160.0, 0.0), SVec2::new(160.0, 160.0), SVec2::new(0.0, 160.0)], id);
        let m = district_mesh(&d.grid, |_| Some([1.0, 0.5, 0.2]));
        // Ten rows of fill and forty border edges, each a two-triangle quad.
        assert_eq!(m.indices.len() / 3, 2 * (10 + 40));
        assert!(m.positions.iter().all(|p| p.iter().all(|v| v.is_finite())));
    }
}
