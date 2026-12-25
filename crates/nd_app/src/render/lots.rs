//! Lot ground, the zoning wash, parks and vacant-lot dressing.
//!
//! [refactor/app] Split out of `render.rs`.

use super::*;

/// Park land is a park as soon as it is planned, built or not, and park
/// backland with no road is reached through the park itself.
pub(super) fn is_park_lot(lot: &nd_sim::Lot) -> bool {
    lot.building.is_none() && lot.park.is_some()
}

/// A lot with nothing on it and no park plan: it gets the vacant dressing.
pub(super) fn is_vacant_lot(lot: &nd_sim::Lot) -> bool {
    lot.building.is_none() && lot.park.is_none() && !lot.landlocked
}

/// [r15-lots] (F1) Unusable ground with nothing on it (backland, a scrap,
/// rough ground) and no park plan: dressed as a rough meadow
/// (`nd_procgen::generate_backland`), not floored as dead earth.
pub(super) fn is_backland_meadow(lot: &nd_sim::Lot) -> bool {
    lot.building.is_none() && lot.park.is_none() && lot.landlocked && lot.land_use != nd_sim::LandUse::Park && !lot.shore.beach
}

/// What floors a lot under whatever stands on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum LotFill {
    /// Unusable ground: [r15-lots] (F1) a rough meadow (it was dark bare
    /// earth: 51 ha of "dead ground" in Harvey's day-81 city), no outline.
    Earth,
    /// A built lot's gravel.
    Gravel,
    /// [r15-lots] (F8) A built lot's gravel as its building's apron: the
    /// lot cut to the depth the building uses from its street and to the
    /// width of its frontage, so a radial wedge or a long shard of a lot
    /// does not spread a beige fan into the grass round the block.
    Apron,
    /// [r42-density] A built lot inside a dense block, paved to its edges.
    Court,
    None,
}

/// The floor of a lot (not a park's): plain earth for unusable ground with
/// nothing on it, gravel under a building; nothing on a vacant lot (the
/// zoning layer shows what it is zoned for), under a strip mine (its own
/// yard round the pit) or what floors its own ground (`own_floor`): a
/// landmark (its big, often notched site: a gravel fill lifted onto the
/// ground vertex by vertex rose over its lawns and paths), a beach or a
/// built park. [r4-flags-look] (K19, flag day 27 at (470,314)) A beach on
/// backland was floored with the unusable ground's green earth, a few
/// centimetres under its sand on a raised pad and drawn over it: the
/// umbrellas and loungers stood in "a layer of grass".
pub(super) fn lot_fill(landlocked: bool, built: bool, holed: bool, own_floor: bool) -> LotFill {
    match (landlocked, built) {
        (true, false) => LotFill::Earth,
        (_, false) => LotFill::None,
        _ if holed || own_floor => LotFill::None,
        _ => LotFill::Gravel,
    }
}

/// Lot ground fills and (with the zoning overlay, toggled with O) the zone
/// outline glows and vacant-lot outlines, looked at again when a lot
/// appears, disappears, or changes between built, vacant and park: the
/// fills one mesh per chunk ([r11-adopt-frames]: only the chunks whose
/// fills changed are built again), the zoning layer's two for the whole
/// city. Land value does not reach them, so the periodic land-value
/// recompute no longer touches any ground mesh.
pub(super) fn sync_lots(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    overlays: Res<Overlays>,
    mut state: ResMut<RenderState>,
    tools: Res<crate::tools::ToolState>,
) {
    let _t = crate::frame_stats::span("sync_lots");
    let w = &sim.world;
    // Unzoned parcels are outlined grey with the zoning overlay, and always
    // while the Zone tool is out (they are what it paints).
    let show_parcels = overlays.zoning || tools.tool == crate::tools::Tool::Zone;
    let redo = assets.palette_changed || fresh(&sim, Turn::Lots);
    // [p2-look] A strip mine's plots are floored by the mine (its yard
    // round the pit dug into them), not with the lot gravel; a mine opening
    // or growing changes no lot, so they are in the gate.
    let holed = nd_procgen::holes::holed_lots(w);
    let holed_sig = {
        let mut h = DefaultHasher::new();
        holed.hash(&mut h);
        h.finish()
    };
    if state.lots_gate.same((sim.generation, w.lots.version(), w.parcels.version, w.zones.len(), w.roads.version, overlays.zoning, show_parcels, holed_sig)) && state.lots_signature.is_some() && !redo {
        return;
    }
    let mut h = DefaultHasher::new();
    holed_sig.hash(&mut h);
    for (id, lot) in w.lots.iter() {
        id.hash(&mut h);
        (lot.building.is_some(), lot.park.is_some(), lot.landlocked).hash(&mut h);
    }
    (w.parcels.version, show_parcels).hash(&mut h);
    let signature = (w.lots.len(), w.zones.len(), w.roads.version, overlays.zoning, h.finish());
    if state.lots_signature == Some(signature) && !redo {
        return;
    }
    state.lots_signature = Some(signature);
    for e in state.lot_overlays.drain(..) {
        commands.entity(e).despawn();
    }
    let pal = &assets.palette;
    let outlines = overlays.zoning;
    let mut glow = MeshData::default();
    // The zoning layer: every zoned lot washed in its zone's colour (bright,
    // translucent, above the ground and pavements), built or not, with a
    // crisp edge; built lots a little fainter so the city still reads.
    let mut wash = MeshData::default();
    if outlines {
        // The drawn zone polygons (painted lots carry zones of their own
        // outline, which the lot outlines below already show).
        for (_, polygon, lu) in w.master.zones() {
            if polygon.len() < 3 {
                continue;
            }
            let c = crate::map_layers::zone_hue(lu);
            let mut outline = polygon.to_vec();
            if let Some(&first) = polygon.first() { outline.push(first); }
            glow.ground_strip(&outline, 0.5, 0.04, scale(c, 1.0));
        }
    }
    if show_parcels {
        let grey = [0.5f32, 0.5, 0.56];
        // [island-lots] On a hillside the outline is lifted onto the ground
        // vertex by vertex: long edges get points every few metres so they
        // follow the slope rather than cut through it (dark dashes and
        // spikes on the island hills).
        let step = if w.landscape.is_flat() { f32::INFINITY } else { 4.0 };
        for p in w.parcels.parcels.iter().filter(|p| p.lot.is_none() && p.polygon.len() >= 3) {
            let mut closed = p.polygon.clone();
            if let Some(&first) = p.polygon.first() { closed.push(first); }
            let outline = densify(&closed, step);
            let k = if p.landlocked() { 0.18 } else { 0.32 };
            glow.ground_strip(&outline, 0.16, 0.03, scale(grey, k));
        }
    }
    if outlines {
        for lot in w.lots.values() {
            if lot.polygon.len() < 3 || lot.landlocked {
                continue;
            }
            // [sweep-sim] A dock or a station stands on its own unzoned
            // footprint: drawn as itself (a pale transport outline), not as
            // the civic/industrial use its lot carries for the economy.
            let transport = lot.building.and_then(|b| w.buildings.get(b)).is_some_and(|b| b.port.is_some() || b.rail.is_some() || b.airport.is_some() || b.military);
            let c = if lot.shore.beach { BEACH_TINT } else if transport { TRANSPORT_TINT } else { zone_layer_color(lot.land_use) };
            let alpha = if lot.building.is_some() { 0.5 } else { 0.72 };
            // A plant or battery field is a flat yard: the wash would flood
            // it in the zone's colour (a solar farm on a residential lot
            // read as a green block), so it keeps only the outline.
            let power = lot.building.and_then(|b| w.buildings.get(b)).is_some_and(|b| b.is_power());
            if !power && !transport {
                wash.ground_polygon(&lot.polygon, 0.35, [c[0], c[1], c[2], alpha]);
            }
            // A park's lots are one park: no zone edge down the seams
            // between them, only round the outside.
            // [r8-parks] Nor across a footpath through it.
            let shared: &[usize] = lot.park.as_ref().map_or(&[], |p| p.shared_edges.as_slice());
            if let Some(p) = lot.park.as_ref().filter(|p| !p.inner_edges.is_empty()) {
                for (a, b) in p.outer_stretches(&lot.polygon) {
                    glow.ground_strip(&[a, b], 0.35, 0.4, scale(c, 1.3));
                }
            } else if shared.is_empty() {
                let mut edge = lot.polygon.clone();
                if let Some(&first) = lot.polygon.first() { edge.push(first); }
                glow.ground_strip(&edge, 0.35, 0.4, scale(c, 1.3));
            } else {
                let n = lot.polygon.len();
                for i in (0..n).filter(|i| !shared.contains(i)) {
                    glow.ground_strip(&[lot.polygon[i], lot.polygon[(i + 1) % n]], 0.35, 0.4, scale(c, 1.3));
                }
            }
        }
    }
    // [r11-adopt-frames] The fills by chunk: only chunks whose lots' fills
    // changed are built again.
    let fills = lot_fills(w, &holed);
    let hashes = fill_hashes(w, &fills);
    if redo {
        state.lot_fills.retain(|_, (_, e)| {
            if let Some(e) = e {
                commands.entity(*e).despawn();
            }
            false
        });
    }
    let gone: Vec<ChunkKey> = state.lot_fills.keys().filter(|k| !hashes.contains_key(*k)).copied().collect();
    for k in gone {
        if let Some((_, Some(e))) = state.lot_fills.remove(&k) {
            commands.entity(e).despawn();
        }
    }
    for (k, h) in &hashes {
        if state.lot_fills.get(k).map(|d| d.0) == Some(*h) {
            continue;
        }
        if let Some((_, Some(e))) = state.lot_fills.remove(k) {
            commands.entity(e).despawn();
        }
        let fill = fill_mesh_in(w, &fills, *k, pal);
        let e = (!fill.is_empty()).then(|| {
            let mut e = commands.spawn((Mesh3d(meshes.add(to_mesh(&fill, true))), MeshMaterial3d(mats.surface(Surface::Dirt)), Transform::IDENTITY));
            // [r12-grime] Weeds and soil in from the lots' edges; [r36-tex]
            // and the ground's blend of texture sets.
            if weathering::wants_twin(Surface::Dirt, weathering::has_channel(&fill)) {
                e.insert(weathering::Weathered(Surface::Dirt));
            }
            e.id()
        });
        state.lot_fills.insert(*k, (*h, e));
    }
    if !glow.is_empty() {
        state.lot_overlays.push(commands.spawn((Mesh3d(meshes.add(to_mesh(&glow, false))), MeshMaterial3d(mats.glow()), Transform::IDENTITY, NotShadowCaster, NotShadowReceiver, LotsTag)).id());
    }
    if !wash.is_empty() {
        state.lot_overlays.push(commands.spawn((Mesh3d(meshes.add(to_mesh(&wash, false))), MeshMaterial3d(mats.overlay.clone()), Transform::IDENTITY, NotShadowCaster, NotShadowReceiver, LotsTag)).id());
    }
}

/// [r11-adopt-frames] Every lot's fill (not a park's) with its chunk, in
/// the order the world lists them: a landmark, a beach or a built park
/// floors its own ground; [airport] an airport's field is drawn by
/// `render/airport.rs`.
pub(super) fn lot_fills(w: &World, holed: &[LotId]) -> Vec<(ChunkKey, LotId, LotFill)> {
    let mut out = Vec::new();
    let dense = w.dense_ground();
    for (id, lot) in w.lots.iter() {
        if is_park_lot(lot) || lot.polygon.is_empty() {
            continue;
        }
        let fill = fill_of(w, &dense, id, lot, holed);
        if fill != LotFill::None {
            out.push((chunk_of(lot.center), id, fill));
        }
    }
    out
}

/// The fill of one lot (not a park's).
pub(super) fn fill_of(w: &World, dense: &nd_sim::world::DenseGround, id: LotId, lot: &nd_sim::Lot, holed: &[LotId]) -> LotFill {
    // [r15-lots] (F1) The meadow dressing lays its own ground.
    if is_backland_meadow(lot) {
        return LotFill::None;
    }
    // [r46-estates] A block of an estate lies in the garden of all of them.
    let own_floor = lot.land_use == nd_sim::LandUse::Park || lot.building.and_then(|b| w.buildings.get(b)).is_some_and(|b| b.service.is_some_and(|s| s.kind.is_landmark()) || b.airport.is_some() || b.military || b.plot.housing.is_some());
    let fill = lot_fill(lot.landlocked, lot.building.is_some(), holed.contains(&id), own_floor);
    // [r15-lots] (F8) A building alone on its own street lot has its
    // apron; a site over joined plots (a yard, a pit, a tower's podium)
    // keeps its whole ground.
    // [r42-density] Inside a dense block the whole lot is paved: no grass
    // behind the building.
    if fill == LotFill::Gravel && lot.land_use != nd_sim::LandUse::Industrial && lot.building.and_then(|b| w.buildings.get(b)).is_some_and(|b| b.is_grown() && !b.plot.form.is_some_and(|f| f.owner_occupied())) && dense.encloses(lot.center, lot.area()) {
        return LotFill::Court;
    }
    if fill == LotFill::Gravel && !lot.landlocked && lot.building.and_then(|b| w.buildings.get(b)).is_some_and(|b| b.lot == id && b.plot.extra_lots.is_empty() && !b.is_special()) {
        return LotFill::Apron;
    }
    fill
}

/// [r11-adopt-frames] Each chunk's fills hashed: the lots, their fill and
/// their outlines, and the ground they are set on (a regraded ground draws
/// every chunk again).
pub(super) fn fill_hashes(w: &World, fills: &[(ChunkKey, LotId, LotFill)]) -> HashMap<ChunkKey, u64> {
    let mut hs: HashMap<ChunkKey, DefaultHasher> = HashMap::new();
    let ground = (w.ground.version(), w.landscape.version(), w.relief);
    for (k, id, fill) in fills {
        let h = hs.entry(*k).or_insert_with(|| {
            let mut h = DefaultHasher::new();
            ground.hash(&mut h);
            h
        });
        (id, fill).hash(h);
        hash_f32s(h, w.lots[*id].polygon.iter().copied());
    }
    hs.into_iter().map(|(k, h)| (k, h.finish())).collect()
}

/// [r11-adopt-frames] One chunk's lot fill mesh.
pub(super) fn fill_mesh_in(w: &World, fills: &[(ChunkKey, LotId, LotFill)], chunk: ChunkKey, pal: &nd_procgen::Palette) -> MeshData {
    let mut fill = MeshData::default();
    for (k, id, f) in fills {
        if *k != chunk {
            continue;
        }
        let lot = &w.lots[*id];
        let from = fill.positions.len();
        let from_index = fill.indices.len();
        fill_lot(&mut fill, lot, *f, pal, lot_wear(w, lot, *f));
        // [r15-hillside] Earth too: a hillside lot is cut out of the
        // ground mesh to its pad (`nd_procgen::lot_ground`).
        if *f != LotFill::None {
            set_on_pad(w, *id, &mut fill, (from, from_index));
        }
    }
    fill
}

/// [r15-lots] (F8) How deep a building's apron runs from its street: the
/// use's usual lot depth and a third again, at least 16 m.
pub(super) fn apron_depth(lu: nd_sim::LandUse) -> f32 {
    (lu.lot_depth() * 1.3).max(16.0)
}

/// [r15-lots] (F8) A built lot's outline cut to its building's apron: no
/// deeper than [`apron_depth`] from the front edge, and no wider than the
/// outline is within 3 m of the street (plus 2 m a side), so the wedge of a
/// lot fanning out behind a curve, or a shard's tail, is left as grass.
/// The outline itself when the cut leaves too little (a lot that is all
/// apron anyway).
pub(super) fn apron(lot: &nd_sim::Lot) -> Vec<SVec2> {
    let poly = &lot.polygon;
    let [fa, fb] = lot.front_edge;
    let inward = -lot.front_dir;
    let along = SVec2::new(inward.y, -inward.x);
    if poly.len() < 3 || inward == SVec2::ZERO || !inward.is_finite() {
        return poly.clone();
    }
    let v_front = fa.dot(inward).min(fb.dot(inward));
    let near: Vec<f32> = poly.iter().filter(|p| p.dot(inward) - v_front < 3.0).map(|p| p.dot(along)).collect();
    if near.is_empty() {
        return poly.clone();
    }
    let (u0, u1) = near.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &u| (lo.min(u), hi.max(u)));
    let depth = apron_depth(lot.land_use);
    let mut cut = nd_sim::zoning::clip_halfplane(poly, inward * (v_front + depth), -inward);
    cut = nd_sim::zoning::clip_halfplane(&cut, along * (u0 - 2.0), along);
    cut = nd_sim::zoning::clip_halfplane(&cut, along * (u1 + 2.0), -along);
    if cut.len() < 3 || nd_sim::zoning::polygon_area(&cut).abs() < 0.4 * nd_sim::zoning::polygon_area(poly).abs().min(depth * depth) {
        return poly.clone();
    }
    cut
}

/// [r12-odd-lots] A built lot's gravel lies under its building's yard, on
/// the pad the building stands on (its primary lot's, for every plot of a
/// merged one), not on the ground vertex by vertex. Lifted that way, a
/// vertex on the street edge took the sidewalk's height and tilted a whole
/// triangle of the fill up through the yard: a pale wedge of gravel cutting
/// across the plot from its far corner to the street
/// (Harvey's "large triangular cut through it in a diagonal" on Null
/// Pointer Karaoke; 1,092 lots of his day-81 city rose over their yard,
/// 407 by over half a metre, up the hill tens of metres).
fn fill_pad(w: &World, lot: LotId) -> f32 {
    w.lots.get(lot).and_then(|l| l.building).and_then(|b| w.buildings.get(b)).map_or_else(|| w.lot_pad(lot), |b| w.lot_pad(b.lot))
}

/// What `m` holds since `from` (vertices, indices) set on lot `lot`'s floor,
/// at its height in the world. ([r46-estates] It used to be lowered here by
/// the drawn ground under it and lifted again by `lift_spawned`. When a
/// ground was graded anew the new one was put on screen in between, and the
/// gravel of every plot drawn in that frame lay off its floor by what the
/// ground had moved: over an estate's lawns and paths.)
pub(super) fn set_on_pad(w: &World, lot: LotId, m: &mut MeshData, from: (usize, usize)) {
    use nd_procgen::lot_ground::{lot_floor, set_on_floor};
    if !w.relief {
        return;
    }
    // [r15-hillside] Behind a step, on the back pad, and [r19-flagsR]
    // (FL16/FL14) no triangle running from one pad to the other.
    let pad = fill_pad(w, lot);
    let floor = lot_floor(w, lot).filter(|f| f.pad == pad).unwrap_or(nd_sim::landscape::LotFloor::level(pad));
    set_on_floor(m, from, &floor, 0.0);
}

/// Draw something flat over lot `lot`, as if its ground were level at height
/// 0: it hangs `over` meters above the lot's floor.
pub(super) fn draw_over_lot(w: &World, lot: LotId, m: &mut MeshData, over: f32, draw: impl FnOnce(&mut MeshData, &nd_sim::Lot)) {
    let Some(l) = w.lots.get(lot) else { return };
    let from = (m.positions.len(), m.indices.len());
    draw(m, l);
    set_on_pad(w, lot, m, from);
    m.positions[from.0..].iter_mut().for_each(|p| p[1] += over);
}

/// [r12-grime] How worn a lot's floor looks: its building's grime (by
/// age, condition, tier and use), or well worn for unusable ground.
pub(super) fn lot_wear(w: &World, lot: &nd_sim::Lot, f: LotFill) -> f32 {
    match (f, lot.building.and_then(|b| w.buildings.get(b))) {
        (LotFill::Earth, _) => 0.45,
        (_, Some(b)) => {
            let age_days = w.clock.tick.saturating_sub(b.built_tick) as f32 / nd_sim::clock::MINUTES_PER_DAY as f32;
            nd_procgen::weathering::building_grime(b.tier, b.condition, age_days, b.land_use, None)
        }
        _ => 0.0,
    }
}

/// How far `p` is from the segment `a`-`b`.
pub(super) fn seg_dist(p: SVec2, a: SVec2, b: SVec2) -> f32 {
    p.distance(nd_sim::geom::project_on_segment(p, a, b).1)
}

/// One lot's floor. [r12-grime] A convex lot is laid as a fan from its
/// middle, the middle marked with how far in it is and the rim with
/// nothing, so the weathering's weeds and soil creep in from the lot's
/// edge (furthest into its corners); any other lot as one polygon.
pub(super) fn fill_lot(fill: &mut MeshData, lot: &nd_sim::Lot, f: LotFill, pal: &nd_procgen::Palette, wear: f32) {
    let color = match f {
        // [r15-lots] (F1) Rough grass, between the ground and the foliage.
        LotFill::Earth => scale([(pal.ground[0] + pal.foliage[0]) * 0.5, (pal.ground[1] + pal.foliage[1]) * 0.5, (pal.ground[2] + pal.foliage[2]) * 0.5], 1.2),
        LotFill::Gravel | LotFill::Apron => rgba(pal.gravel),
        LotFill::Court => scale(pal.paving, 0.8),
        LotFill::None => return,
    };
    let cut;
    let poly = if f == LotFill::Apron {
        cut = apron(lot);
        &cut
    } else {
        &lot.polygon
    };
    if wear > 0.0 && poly.len() >= 3 && nd_procgen::mesh::is_convex(poly) {
        let c = poly.iter().copied().fold(SVec2::ZERO, |a, p| a + p) / poly.len() as f32;
        let inr = (0..poly.len()).map(|i| seg_dist(c, poly[i], poly[(i + 1) % poly.len()])).fold(f32::MAX, f32::min);
        if inr > 0.5 {
            use nd_procgen::weathering::{edge_aux, pack_edge};
            let start = fill.positions.len();
            let ring: Vec<Vec3> = poly.iter().map(|p| Vec3::new(p.x, 0.02, p.y)).collect();
            fill.ground_fan(Vec3::new(c.x, 0.02, c.y), &ring, color);
            fill.set_aux(start, edge_aux(wear, pack_edge(0.0, 0.0)));
            fill.aux[start] = edge_aux(wear, pack_edge(inr, 0.0));
            return;
        }
    }
    fill.ground_polygon(poly, 0.02, color);
}

/// [waterfront] Public beaches on the zoning layer and in previews: sand.
pub(super) const BEACH_TINT: [f32; 3] = [1.15, 0.9, 0.45];
/// [sweep-sim] Docks and stations on the zoning layer: their own use, an
/// outline in pale steel, no zone wash.
pub(super) const TRANSPORT_TINT: [f32; 3] = [0.75, 0.8, 0.95];

/// The zoning layer's colours: fixed, saturated and far apart (as city
/// builders use them), not the palette's subdued tints, so zones read at a
/// glance over any ground. Values just above 1 glow a touch at night.
pub(super) fn zone_layer_color(lu: nd_sim::LandUse) -> [f32; 3] {
    // Values just above 1 glow a touch at night.
    crate::map_layers::zone_hue(lu).map(|c| c * 1.2)
}

/// What a park lot's drawing depends on: its tier and feature set, its
/// paths and benches, and the parcel outline itself.
pub(super) fn park_key(lot: &nd_sim::Lot, layout: &nd_sim::ParkLayout) -> u64 {
    let mut h = DefaultHasher::new();
    layout.tier.hash(&mut h);
    hash_f32s(&mut h, lot.polygon.iter().copied());
    for f in &layout.features {
        f.kind.hash(&mut h);
        hash_f32s(&mut h, [f.pos, SVec2::new(f.radius, f.heading)]);
    }
    for path in &layout.paths {
        hash_f32s(&mut h, path.iter().copied());
    }
    for &(p, facing) in &layout.benches {
        hash_f32s(&mut h, [p]);
        facing.to_bits().hash(&mut h);
    }
    layout.shared_edges.hash(&mut h);
    layout.anchor.hash(&mut h);
    // [r8-parks] The features reaching over it, its car park, its seams.
    for (p, r) in &layout.nearby {
        hash_f32s(&mut h, [*p, SVec2::new(*r, 0.0)]);
    }
    if let Some(c) = &layout.car_park {
        hash_f32s(&mut h, c.outline.iter().copied());
        c.spaces.len().hash(&mut h);
    }
    for (a, b) in &layout.inner_edges {
        hash_f32s(&mut h, [*a, *b]);
    }
    h.finish()
}

/// Park layouts, one set of entities per park lot. A park is regenerated
/// only when its own layout or outline changes; neighbouring parks and the
/// land-value recompute leave it alone.
pub(super) fn sync_parks(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut state: ResMut<RenderState>,
) {
    let _t = crate::frame_stats::span("sync_parks");
    let w = &sim.world;
    let rebuild_all = assets.palette_changed || assets.rules_changed || fresh(&sim, Turn::Parks);
    if state.parks_gate.same((sim.generation, w.lots.version(), w.ground.version())) && !rebuild_all {
        return;
    }
    // Drop parks that are gone, built on, or stale ([r46-parks] or whose
    // ground is another now).
    let mut wanted: HashMap<LotId, u64> = HashMap::new();
    for (id, lot) in w.lots.iter() {
        if let Some(layout) = lot.park.as_ref().filter(|_| is_park_lot(lot)) {
            let ground = w.ground.graded.get(&id).map_or(0, |g| g.key());
            wanted.insert(id, park_key(lot, layout) ^ ground);
        }
    }
    let stale: Vec<LotId> = state.parks.iter().filter(|(id, (key, _))| rebuild_all || wanted.get(id) != Some(key)).map(|(id, _)| *id).collect();
    for id in stale {
        if let Some((_, ents)) = state.parks.remove(&id) {
            for e in ents {
                commands.entity(e).despawn();
            }
        }
    }
    // [r38-load] Drawn on a few threads (a load draws every park).
    let todo: Vec<(LotId, u64)> = wanted.into_iter().filter(|(id, _)| !state.parks.contains_key(id)).collect();
    let drawn = super::mesh_util::par_map(&todo, 4, |&(id, _)| {
        let lot = &w.lots[id];
        let layout = lot.park.as_ref()?;
        let seed = (lot.center.x * 31.0 + lot.center.y * 17.0).abs() as u64;
        // [r5-layered] No trees under a raised deck over the park.
        let overhead = nd_procgen::undercroft::deck_quads(w, &lot.polygon);
        let extras = Extras { park: Some(layout), overhead: &overhead, live_trees: true, ..Extras::default() };
        let mut geo = generate_building(lot, nd_sim::LandUse::Park, 1, layout.tier, 1.0, seed, &assets.rules, &assets.palette, &extras);
        nd_procgen::climate::snow_cover(&mut geo, assets.palette.snow);
        // [r46-parks] On a hillside it lies on the one ground of all its lots.
        let own = nd_procgen::lot_ground::park_floor(w, id);
        if let Some(floor) = &own {
            nd_procgen::lot_ground::settle(&mut geo, floor, 0.0);
        }
        // [r36-ground] Its lawns' tufts, beds' flowers and the leaf litter
        // under its trees, near the camera; worn by the land's value.
        let mut sites = nd_procgen::ground_detail::Sites::default();
        let wear = nd_procgen::weathering::street_grime(w.land_value.at(lot.center));
        nd_procgen::ground_detail::collect(&geo, nd_procgen::ground_detail::Owner { land_use: Some(nd_sim::LandUse::Park), wear, seed }, &mut sites);
        if own.is_none() && w.relief {
            sites.lift(|p| super::lift::lie_height(w, p));
        }
        Some((super::cell_jobs::geometry_meshes(&geo), sites, geo.trees, own.is_some()))
    });
    for ((id, key), drawn) in todo.into_iter().zip(drawn) {
        let Some((ready, sites, trees, settled)) = drawn else { continue };
        let mut ents = super::mesh_util::spawn_meshes_varied(&mut commands, &mut meshes, &mats, ready, ParkTag);
        ents.extend(super::ground_detail::spawn_sites(&mut commands, sites, ParkTag));
        ents.extend(super::plants::plant(&mut commands, trees, if settled { super::plants::Of::Parks } else { super::plants::Of::Lots }));
        if settled {
            for e in &ents {
                commands.entity(*e).insert(super::lift::Settled);
            }
        }
        state.parks.insert(id, (key, ents));
    }
}

/// [r42-density] Ground with nothing built on it, as `sync_vacant` draws it:
/// a lot (in a dense block a paved court, else by its land's value), or an
/// unzoned parcel inside a dense block (an index into `World::parcels`).
#[derive(Clone, Copy)]
enum Bare {
    Lot(LotId, bool),
    Court(usize),
}

/// Which look a vacant lot gets for a land value: dormant, wild or parklet.
pub(super) fn vacant_bucket(land_value: f32) -> u8 {
    if land_value < nd_procgen::vacant::LOW {
        0
    } else if land_value < nd_procgen::vacant::HIGH {
        1
    } else {
        2
    }
}

/// Vacant-lot dressing, merged into one mesh per surface per chunk. A chunk
/// is regenerated when the set of vacant lots in it changes, a lot's outline
/// changes, or a lot crosses a land-value bucket; the land-value recompute
/// itself (every 120 ticks) changes nothing until a lot crosses a threshold.
pub(super) fn sync_vacant(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut state: ResMut<RenderState>,
) {
    let _t = crate::frame_stats::span("sync_vacant");
    let w = &sim.world;
    let rebuild_all = assets.palette_changed || fresh(&sim, Turn::Vacant);
    // [r11-lot-memory] Old slabs follow the lot history and fade by the day.
    // [r26-backlots] (re-review) And the styles resolved: after a load the
    // lots are drawn before the buildings' styles are, so a granny flat or
    // second block drawn then is drawn again in its owner's style.
    if state.vacant_gate.same((sim.generation, w.lots.version(), w.land_value.version(), w.config.seed, w.lot_memory.version, w.clock.day(), w.estate.backlots.len(), sim.styles.len(), w.landscape.version(), w.parcels.version)) && !rebuild_all {
        return;
    }
    // Per chunk: the lots in it and a hash of what their dressing depends on.
    let mut per_chunk: HashMap<ChunkKey, (DefaultHasher, Vec<Bare>)> = HashMap::new();
    // [r42-density] Leftover ground inside dense blocks: courts.
    for i in w.court_parcels() {
        let p = &w.parcels.parcels[i];
        let (h, bare) = per_chunk.entry(chunk_of(p.center)).or_insert_with(|| (DefaultHasher::new(), Vec::new()));
        hash_f32s(h, p.polygon.iter().copied());
        bare.push(Bare::Court(i));
    }
    let dense = w.dense_ground();
    for (id, lot) in w.lots.iter() {
        let meadow = is_backland_meadow(lot);
        if !is_vacant_lot(lot) && !meadow {
            continue;
        }
        let (h, ids) = per_chunk.entry(chunk_of(lot.center)).or_insert_with(|| (DefaultHasher::new(), Vec::new()));
        id.hash(h);
        meadow.hash(h);
        let court = w.back_lot_use(id).is_none() && !lot.shore.beach && dense.encloses(lot.center, lot.area());
        court.hash(h);
        // [r34-trees] (fix pass) A lot that holds its wild trees is drawn
        // as the wood it is (`World::lot_holds_wild`): no dressing.
        let wild = w.lot_holds_wild(id);
        wild.hash(h);
        // [r23-backlots] A neighbour's yard, wing, terrace or garden.
        // [r26-backlots] A granny flat or a second block follows its first
        // block's look (style, storeys, tier).
        w.back_lot_use(id).map(|r| (r.use_, r.by, r.floors)).hash(h);
        if let Some(r) = w.back_lot_use(id).filter(|r| r.use_.builds()) {
            let b = &w.buildings[r.by];
            (sim.styles.style(r.by).map(|s| s as u32), b.floors, b.tier as u8, b.look.map(|l| l as u8)).hash(h);
        }
        vacant_bucket(w.land_value.at(lot.center)).hash(h);
        hash_f32s(h, lot.polygon.iter().copied());
        nd_procgen::lot_memory::slab_trace(w, lot).map(|(t, s)| (t.id, s)).hash(h);
        ids.push(Bare::Lot(id, court));
    }
    let wanted: HashMap<ChunkKey, (u64, Vec<Bare>)> = per_chunk.into_iter().map(|(k, (h, ids))| (k, (h.finish(), ids))).collect();
    let stale: Vec<ChunkKey> = state.vacant_chunks.iter().filter(|(k, (key, _))| rebuild_all || wanted.get(k).map(|(h, _)| h) != Some(key)).map(|(k, _)| *k).collect();
    for k in stale {
        if let Some((_, ents)) = state.vacant_chunks.remove(&k) {
            for e in ents {
                commands.entity(e).despawn();
            }
        }
    }
    // [r38-load] Drawn on a few threads (a load draws every chunk).
    let pal = &assets.palette;
    let (styles, rules): (&StyleBook, &GameAssets) = (&sim.styles, &assets);
    let todo: Vec<(ChunkKey, (u64, Vec<Bare>))> = wanted.into_iter().filter(|(k, _)| !state.vacant_chunks.contains_key(k)).collect();
    let drawn = super::mesh_util::par_map(&todo, 2, |(k, (_, ids))| {
        let mut geo = Geometry::with_live_trees(true);
        for &bare in ids {
            let seed_at = |p: nd_sim::Vec2| w.config.seed ^ ((p.x * 31.0 + p.y * 17.0).abs() as u64);
            let (id, court) = match bare {
                Bare::Court(i) => {
                    let p = &w.parcels.parcels[i];
                    nd_procgen::generate_court(&mut geo, &p.polygon, seed_at(p.center), pal);
                    continue;
                }
                Bare::Lot(id, court) => (id, court),
            };
            let lot = &w.lots[id];
            let seed = seed_at(lot.center);
            if w.lot_holds_wild(id) {
                continue;
            }
            if court {
                nd_procgen::generate_court(&mut geo, &lot.polygon, seed, pal);
                continue;
            }
            if is_backland_meadow(lot) {
                // [r23-backlots] Bought by the neighbour: drawn as its use.
                match w.back_lot_use(id) {
                    Some(r) => {
                        let owner = w.buildings.get(r.by);
                        let toward = owner.and_then(|b| w.lots.get(b.lot)).map_or(lot.center, |l| l.center);
                        let works = owner.is_some_and(|b| b.land_use == nd_sim::LandUse::Industrial);
                        draw_back_use(&mut geo, w, styles, rules, lot, r, toward, works, seed);
                    }
                    None => nd_procgen::generate_backland(&mut geo, lot, seed, pal),
                }
                continue;
            }
            // [r11-lot-memory] The slab of what stood here, under the weeds.
            // On dear land the owner has it turfed into a parklet after two
            // weeks; until then the lot is the bare cleared ground round it.
            let value = w.land_value.at(lot.center);
            let slab = nd_procgen::lot_memory::slab_trace(w, lot).filter(|(_, s)| vacant_bucket(value) < 2 || *s < 2);
            let value = if slab.is_some() && vacant_bucket(value) == 2 { (nd_procgen::vacant::LOW + nd_procgen::vacant::HIGH) * 0.5 } else { value };
            // Dormant, going wild or kept as a parklet, by what the land is worth.
            generate_vacant(&mut geo, lot, value, seed, pal);
            if let Some((t, s)) = slab {
                nd_procgen::lot_memory::slab(&mut geo, &lot.polygon, t, s, pal);
            }
        }
        nd_procgen::climate::snow_cover(&mut geo, pal.snow);
        // [r36-ground] Weeds and rough grass on the lots, near the camera
        // (left alone: well worn).
        let mut sites = nd_procgen::ground_detail::Sites::default();
        let seed = w.config.seed ^ ((k.0 as i64 as u64) << 20) ^ (k.1 as i64 as u64);
        nd_procgen::ground_detail::collect(&geo, nd_procgen::ground_detail::Owner { land_use: None, wear: 0.7, seed }, &mut sites);
        if w.relief {
            sites.lift(|p| super::lift::lie_height(w, p));
        }
        (super::cell_jobs::geometry_meshes(&geo), sites, geo.trees)
    });
    for ((k, (key, _)), (ready, sites, trees)) in todo.into_iter().zip(drawn) {
        let mut ents = super::cell_jobs::spawn_meshes(&mut commands, &mut meshes, &mats, ready, VacantTag);
        ents.extend(super::ground_detail::spawn_sites(&mut commands, sites, VacantTag));
        ents.extend(super::plants::plant(&mut commands, trees, super::plants::Of::Lots));
        state.vacant_chunks.insert(k, (key, ents));
    }
}

/// [r26-backlots] A neighbour's back plot as drawn: a house's yard (a
/// playground or a pool), a store's car park, a granny flat or a second
/// block in the owner's own style (`nd_procgen::back_grow`); r23's wing,
/// yard, terrace and garden as before (`generate_back_use`).
#[allow(clippy::too_many_arguments)]
fn draw_back_use(geo: &mut Geometry, w: &World, styles: &nd_procgen::StyleBook, assets: &GameAssets, lot: &nd_sim::Lot, r: &nd_sim::estate::BackLot, toward: nd_sim::Vec2, works: bool, seed: u64) {
    use nd_sim::estate::BackUse as U;
    let pal = &assets.palette;
    let Some(b) = w.buildings.get(r.by) else { return };
    match r.use_ {
        U::Playground | U::Pool => nd_procgen::back_grow::back_yard(geo, lot, toward, r.use_ == U::Pool, b.tier, seed, pal),
        // Cars in about half the bays by day: the store's customers.
        U::CarPark => nd_procgen::back_grow::back_car_park(geo, lot, 0.55, seed, pal),
        U::Adu | U::Annex => {
            let foot = w.footprint(r.by);
            let poly: Vec<nd_sim::Vec2> = foot.as_ref().map_or_else(|| w.lots.get(b.lot).map_or(Vec::new(), |l| l.polygon.clone()), |l| l.polygon.clone());
            let owner = nd_procgen::back_grow::Owner { footprint: &poly, top: w.building_height(r.by), style: styles.style(r.by), land_use: b.land_use, floors: b.floors, tier: b.tier, condition: b.condition, seed: b.seed };
            // The owner's look and story, none of its signs, units or pads.
            let full = nd_procgen::style_extras(w, r.by, &[]);
            let extras = nd_procgen::Extras { look: full.look, story: full.story, night_story: full.night_story, business: full.business, prime_site: full.prime_site, split: full.split, ..nd_procgen::Extras::default() };
            let low = nd_procgen::back_grow::LOW_VARIANTS.load(std::sync::atomic::Ordering::Relaxed);
            nd_procgen::back_grow::back_building(geo, lot, r.use_ == U::Adu, r.floors.max(1), toward, &owner, &assets.rules, pal, &extras);
            // [r26-backlots] (re-review) Counted in the log: a granny flat
            // drawn as the low version of its owner's style.
            if nd_procgen::back_grow::LOW_VARIANTS.load(std::sync::atomic::Ordering::Relaxed) != low {
                bevy::log::info!("[r26-backlots] granny flat behind {:?} drawn as a low {:?} (low versions so far: {})", r.by, owner.style, low + 1);
            }
        }
        u => nd_procgen::vacant::generate_back_use(geo, lot, u, toward, works, seed, pal),
    }
}

#[cfg(test)]
mod lot_fill_tests {
    use super::*;

    /// [r4-flags-look] (K19) A built lot on backland is floored like any
    /// built lot, not with the unusable ground's earth.
    #[test]
    fn built_backland_is_not_floored_as_unusable_ground() {
        assert_eq!(lot_fill(true, false, false, false), LotFill::Earth, "empty backland");
        assert_eq!(lot_fill(true, true, false, false), LotFill::Gravel, "a company's building on backland");
        assert_eq!(lot_fill(true, true, false, true), LotFill::None, "a beach on backland floors its own sand");
        assert_eq!(lot_fill(false, true, false, false), LotFill::Gravel);
        assert_eq!(lot_fill(false, false, false, false), LotFill::None, "vacant");
        assert_eq!(lot_fill(false, true, true, false), LotFill::None, "a strip mine");
        assert_eq!(lot_fill(false, true, false, true), LotFill::None, "a landmark or a park");
    }

    /// Every vertex of a mesh, as bits, sorted.
    fn vertices(m: &MeshData) -> Vec<[u32; 3]> {
        let mut v: Vec<[u32; 3]> = m.positions.iter().map(|p| p.map(f32::to_bits)).collect();
        v.sort_unstable();
        v
    }

    /// [r11-adopt-frames] A lot built on redraws the fill of its chunk, not
    /// the city's; the chunks' fills together are the one fill drawn before.
    #[test]
    fn a_lot_built_on_redraws_only_its_chunks_fill() {
        let mut w = World::new(nd_sim::WorldConfig::default());
        nd_sim::scenarios::demo_district(&mut w);
        let pal = nd_procgen::Palette::default();
        let holed = nd_procgen::holes::holed_lots(&w);
        let before = fill_hashes(&w, &lot_fills(&w, &holed));
        assert!(before.len() > 2, "fills in several chunks: {}", before.len());
        let lot = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none()).map(|(id, _)| id).min().expect("an empty lot");
        w.build_on(lot);
        assert!(w.lots[lot].building.is_some());
        let fills = lot_fills(&w, &holed);
        let after = fill_hashes(&w, &fills);
        let moved: Vec<ChunkKey> = after.iter().filter(|(k, h)| before.get(*k) != Some(*h)).map(|(k, _)| *k).collect();
        assert_eq!(moved, vec![chunk_of(w.lots[lot].center)], "its chunk only");
        // The whole fill as one mesh, as it was drawn before.
        let mut whole = MeshData::default();
        for (id, lot) in w.lots.iter() {
            if is_park_lot(lot) || lot.polygon.is_empty() {
                continue;
            }
            let f = fill_of(&w, &w.dense_ground(), id, lot, &holed);
            let from = whole.positions.len();
            let from_index = whole.indices.len();
            fill_lot(&mut whole, lot, f, &pal, lot_wear(&w, lot, f));
            if f != LotFill::None {
                set_on_pad(&w, id, &mut whole, (from, from_index));
            }
        }
        let mut parts = MeshData::default();
        for k in after.keys() {
            parts.append(&fill_mesh_in(&w, &fills, *k, &pal));
        }
        assert!(!whole.positions.is_empty());
        assert_eq!(parts.indices.len(), whole.indices.len());
        assert_eq!(vertices(&parts), vertices(&whole));
    }

    /// [r12-odd-lots] A built lot's gravel lies on its building's pad at
    /// every vertex (Harvey's "large triangular cut through it in a
    /// diagonal": lifted vertex by vertex, a street-side vertex took the
    /// sidewalk's height and tilted a triangle of gravel up through the
    /// yard), whatever ground was on screen when it was drawn. On hilly
    /// ground, so some vertices really do sit off the pad.
    #[test]
    fn a_built_lots_floor_lies_on_its_pad_not_up_the_kerb() {
        let mut w = World::new(nd_sim::WorldConfig::default());
        nd_sim::scenarios::demo_district(&mut w);
        assert!(w.relief, "a map with relief");
        let empty: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none() && l.park.is_none()).map(|(id, _)| id).collect();
        for l in empty {
            w.build_on(l);
        }
        let mut off_pad = 0;
        let pal = nd_procgen::Palette::default();
        let fills = lot_fills(&w, &[]);
        let mut checked = 0;
        for (k, id, f) in &fills {
            if !matches!(*f, LotFill::Gravel | LotFill::Apron) {
                continue;
            }
            let lot = &w.lots[*id];
            let pad = lot.building.and_then(|b| w.buildings.get(b)).map_or_else(|| w.lot_pad(*id), |b| w.lot_pad(b.lot));
            off_pad += lot.polygon.iter().filter(|v| (super::super::lift::lie_height(&w, **v) - pad).abs() > 0.05).count();
            let mesh = fill_mesh_in(&w, &[(*k, *id, *f)], *k, &pal);
            for p in &mesh.positions {
                assert!((p[1] - (pad + 0.02)).abs() < 0.01, "lot {id:?}: floor at {:.2} m, pad {pad:.2} m", p[1]);
            }
            checked += 1;
        }
        assert!(checked >= 4, "built lots checked: {checked}");
        assert!(off_pad > 0, "some lot vertices sit off the pad (else this proves nothing)");
    }

    /// [r46-estates] A block of a housing estate lies in the garden its own
    /// drawing lays over the whole plot: no gravel under the lawns.
    #[test]
    fn a_plot_of_an_estate_takes_no_gravel() {
        let mut w = World::new(nd_sim::WorldConfig::default());
        nd_sim::scenarios::demo_district(&mut w);
        let lot = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none() && l.park.is_none()).map(|(id, _)| id).min().expect("an empty lot");
        w.build_on(lot);
        let fill = |w: &World| fill_of(w, &w.dense_ground(), lot, &w.lots[lot], &[]);
        assert!(matches!(fill(&w), LotFill::Gravel | LotFill::Apron), "{:?}", fill(&w));
        let b = w.lots[lot].building.unwrap();
        w.buildings[b].plot.housing = Some(nd_sim::housing::HousingPlot { estate: Default::default(), no: 1, shops: 0 });
        assert_eq!(fill(&w), LotFill::None);
    }

    /// [r15-lots] (F8) A wedge of a lot fanning out behind a curve, built
    /// on: its gravel is the apron by the street, not the whole fan.
    #[test]
    fn a_wedge_lots_gravel_is_its_aprons_not_the_fan() {
        // Front 20 m along y = 0 (the street below), fanning to 90 m wide
        // 70 m back.
        let poly = vec![SVec2::new(-10.0, 0.0), SVec2::new(10.0, 0.0), SVec2::new(45.0, 70.0), SVec2::new(-45.0, 70.0)];
        let lot = nd_sim::Lot {
            zone: Default::default(),
            land_use: nd_sim::LandUse::Residential,
            corners: [SVec2::new(-45.0, 0.0), SVec2::new(45.0, 0.0), SVec2::new(45.0, 70.0), SVec2::new(-45.0, 70.0)],
            front_edge: [poly[0], poly[1]],
            center: SVec2::new(0.0, 40.0),
            front_dir: SVec2::new(0.0, -1.0),
            front_segment: nd_sim::roads::SegmentId(0),
            front_t: 0.5,
            access_node: nd_sim::roads::NodeId(0),
            building: None,
            landlocked: false,
            footfall_today: 0,
            footfall_hour: 0,
            car_segment: None,
            car_point: SVec2::ZERO,
            park: None,
            shore: Default::default(),
            polygon: poly.clone(),
        };
        let a = apron(&lot);
        let depth = apron_depth(nd_sim::LandUse::Residential);
        assert!(a.iter().all(|p| p.y <= depth + 0.01 && p.x.abs() <= 12.01), "apron {a:?}");
        let area = nd_sim::zoning::polygon_area(&a).abs();
        assert!(area > 20.0 * depth * 0.9 && area < nd_sim::zoning::polygon_area(&poly).abs() * 0.5, "apron area {area}");
        // A plain rectangle of a lot is all apron (to the use's depth).
        let rect = vec![SVec2::new(-10.0, 0.0), SVec2::new(10.0, 0.0), SVec2::new(10.0, 25.0), SVec2::new(-10.0, 25.0)];
        let lot2 = nd_sim::Lot { polygon: rect.clone(), front_edge: [rect[0], rect[1]], ..lot };
        let a2 = apron(&lot2);
        assert!((nd_sim::zoning::polygon_area(&a2).abs() - 500.0).abs() < 1.0 || depth < 25.0, "{a2:?}");
    }

}
