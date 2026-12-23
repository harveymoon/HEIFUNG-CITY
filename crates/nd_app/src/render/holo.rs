//! Planned roads as holograms of the real thing, and the depth view.
//!
//! The Road tool's road under construction and every pending project's
//! roads are drawn with the city's own street generator
//! (`nd_procgen::preview::road_preview`), at their planned heights, with
//! viaduct decks, tunnel bores and junction pads, translucent and tinted;
//! legs too steep for the road are red, and so are the lots with buildings
//! the road would take. Regenerated only when what is drawn changes.
//!
//! The Underground view's streets: the tunnels (drawn apart from the
//! surface roads) and the surface streets as faint outlines over them.
//! Which things each depth view shows is `depth`'s rule.

use super::*;
use crate::tools::{Depth, Tool, ToolState};
use nd_procgen::preview::{road_preview_laid, road_preview_with};
use nd_sim::roads::RoadKind;

/// The tunnel layer of the streets (only shown underground).
#[derive(Component, Clone)]
#[require(depth::Shown = depth::below())]
pub struct TunnelTag;

/// The surface streets drawn see-through, shown only in the underground
/// view so the tunnels can be read against the streets above them.
#[derive(Component)]
#[require(depth::Shown = depth::below())]
pub struct GhostRoadTag;

/// The Road tool's road being drawn.
#[derive(Component, Clone)]
#[require(depth::Shown = depth::both())]
pub struct DrawHoloTag;

/// Pending projects' roads.
#[derive(Component, Clone)]
#[require(depth::Shown = depth::both())]
pub struct PlanHoloTag;

const WARN_TINT: [f32; 3] = [1.6, 0.25, 0.2];
/// [tools] What a pillar would buy out: orange, apart from the red of what
/// the road itself takes.
const PILLAR_TINT: [f32; 3] = [1.7, 0.75, 0.1];

/// The road the Road tool would build now: its points, then the pointer
/// (snapped, at the level the next click would place).
fn drawn_road(tools: &ToolState, sim: &Sim, cursor: Option<SVec2>) -> Option<(Vec<SVec2>, Vec<f32>)> {
    if tools.tool != Tool::Road || tools.roundabout {
        return None;
    }
    // [fix/roads-tools] The circle round the centre clicked, to the pointer.
    if tools.circle && !tools.interchange && tools.kind != RoadKind::Rail {
        let (&center, c) = (tools.points.first()?, tools.cursor_pin.or(cursor)?);
        let pts = crate::tools::circle_road(center, c);
        let levels = vec![tools.elevation; pts.len()];
        return Some((pts, levels));
    }
    // [r4-ramp] The pointer's point is the end: on a road it takes that
    // road's height, as clicking it there would.
    let (pts, levels) = tools.road_with_cursor(sim, tools.cursor_pin.or(cursor));
    (pts.len() >= 2).then_some((pts, levels))
}

/// A road's hologram and the red outlines of what it takes. A raised road
/// shows its columns where they would stand (`World::road_pillar_plan`):
/// the deck red over a stretch with no room for one, the buildings a
/// column would buy out outlined in orange with a marker where it stands.
#[allow(clippy::too_many_arguments)]
fn hologram(w: &World, pal: &nd_procgen::Palette, id: Option<nd_sim::GestureId>, pts: &[SVec2], levels: &[f32], f: u8, b: u8, kind: RoadKind, car_only: Option<bool>, alpha: f32, replaced: &[Vec<SVec2>], takes: bool) -> (MeshData, MeshData, nd_sim::pillars::PillarPlan) {
    let mut laid = w.lay_preview(id, pts, levels, nd_sim::roads::WaySpec::new(kind, f, b, car_only));
    // [r42-bridges] On the bridge picked for it.
    w.find_spans(&mut laid, id.unwrap_or(nd_sim::GestureId(u64::MAX)), id.and_then(|i| w.way_bridge(i)));
    hologram_laid(w, pal, &laid, pts, levels, f, b, kind, car_only, alpha, replaced, takes)
}

/// `hologram` of a road laid already (`World::lay_preview`, or the one
/// `World::plan_road_laid` judged): the one copy of the city's roads it is
/// drawn from.
#[allow(clippy::too_many_arguments)]
fn hologram_laid(w: &World, pal: &nd_procgen::Palette, laid: &nd_sim::LaidPreview, pts: &[SVec2], levels: &[f32], f: u8, b: u8, kind: RoadKind, car_only: Option<bool>, alpha: f32, replaced: &[Vec<SVec2>], takes: bool) -> (MeshData, MeshData, nd_sim::pillars::PillarPlan) {
    // [r30-roads] The road as the build lays it (`World::lay_preview`, the
    // build's own `lay_way`): cut and joined by the rings, run on at the
    // map edge, a ramp eased in beside the highway, broken at the water,
    // its ends where and at the height the network lays them (an end on a
    // road at that road's height), so the steep legs shown red are the ones
    // built, as the columns (`road_pillar_plan`) and the warnings see them.
    let pieces: Vec<&[nd_sim::SegmentId]> = laid.ways.iter().filter(|w| !w.pieces.is_empty()).map(|w| w.pieces.as_slice()).collect();
    let mut lines = laid.lines();
    if lines.is_empty() {
        lines.push((pts.to_vec(), levels.to_vec()));
    }
    let (mut mesh, mut red, mut plan) = (MeshData::default(), MeshData::default(), nd_sim::pillars::PillarPlan::default());
    for (i, (pts, levels)) in lines.iter().enumerate() {
        let made = pieces.get(i).copied().unwrap_or(&[]);
        let (m, r, p) = hologram_line(w, pal, laid, made, pts, levels, f, b, kind, car_only, alpha, replaced, takes);
        mesh.append(&m);
        red.append(&r);
        plan.pillars.extend(p.pillars);
        plan.buyouts.extend(p.buyouts);
        plan.lots.extend(p.lots);
        plan.gaps.extend(p.gaps);
    }
    if !laid.spans.is_empty() {
        mesh.append(&nd_procgen::preview::bridge_preview(w, &laid.roads, &laid.spans, pal, pal.preview, alpha));
    }
    (mesh, red, plan)
}

/// One stretch of a road's hologram, its line as laid.
#[allow(clippy::too_many_arguments)]
fn hologram_line(w: &World, pal: &nd_procgen::Palette, laid: &nd_sim::LaidPreview, made: &[nd_sim::SegmentId], pts: &[SVec2], levels: &[f32], f: u8, b: u8, kind: RoadKind, car_only: Option<bool>, alpha: f32, replaced: &[Vec<SVec2>], takes: bool) -> (MeshData, MeshData, nd_sim::pillars::PillarPlan) {
    let net = &laid.roads;
    let steep = w.steep_legs(pts, levels, kind);
    // [r1-roads] (K13) A road changed in the Edit tool: the road as it was
    // is not in the way of its own new columns.
    let plan = w.road_pillar_plan_replacing(pts, levels, nd_sim::roads::WaySpec::new(kind, f, b, car_only), replaced);
    let raised = nd_sim::pillars::is_raised(levels);
    // (A road that could not be laid is drawn as it was drawn.)
    let pv = if made.is_empty() {
        road_preview_with(w, pts, levels, f, b, kind, car_only, pal, &steep, pal.preview, WARN_TINT, alpha, raised.then_some(&plan))
    } else {
        road_preview_laid(w, net, &laid.spans, made, pts, levels, f, b, kind, car_only, pal, &steep, pal.preview, WARN_TINT, alpha, raised.then_some(&plan))
    };
    let mut mesh = pv.mesh;
    fill_sides(&mut mesh, &|p| nd_procgen::drawn_ground::surface(w, p), pts, levels, &pv.heights, nd_sim::roads::WaySpec::new(kind, f, b, car_only).widths().deck * 0.5, alpha, pal.preview);
    let mut red = MeshData::default();
    // [r30-roads] (r25-keep follow-up) The corridor's estimate of what comes
    // down, only while no trial says (a project checked shows the trial's
    // list: a whole row painted red over a widening that takes one
    // building was this estimate drawn on top of the true outlines).
    let estimate = if takes { w.road_takes(pts, levels, nd_sim::roads::WaySpec::new(kind, f, b, car_only)) } else { Vec::new() };
    for lot in estimate {
        let Some(l) = w.lots.get(lot) else { continue };
        let y = w.lot_pad(lot) + 0.35;
        let mut outline = l.polygon.clone();
        if let Some(&first) = l.polygon.first() { outline.push(first); }
        red.ground_polygon(&l.polygon, y, [WARN_TINT[0] * 0.25, WARN_TINT[1] * 0.25, WARN_TINT[2] * 0.25, 1.0]);
        red.ground_strip(&outline, 0.7, y + 0.02, [WARN_TINT[0], WARN_TINT[1], WARN_TINT[2], 1.0]);
    }
    // The city's own structures in the way: implementing is refused until
    // the road is moved (`World::try_implement`), so they get a wide,
    // bright border that cannot be mistaken for an ordinary buy-out.
    for bid in w.structures_in_way(pts, levels, nd_sim::roads::WaySpec::new(kind, f, b, car_only)) {
        let Some(lot) = w.buildings.get(bid).map(|b| b.lot) else { continue };
        let Some(l) = w.lots.get(lot) else { continue };
        let y = w.lot_pad(lot) + 0.45;
        let mut outline = l.polygon.clone();
        if let Some(&first) = l.polygon.first() { outline.push(first); }
        red.ground_strip(&outline, 2.4, y, [WARN_TINT[0] * 2.0, WARN_TINT[1] * 1.5, WARN_TINT[2] * 1.5, 1.0]);
    }
    // [tools] Buildings a column would buy out, and where the column goes.
    for (lot, _) in &plan.buyouts {
        let Some(l) = w.lots.get(*lot) else { continue };
        let y = w.lot_pad(*lot) + 0.4;
        let mut outline = l.polygon.clone();
        if let Some(&first) = l.polygon.first() { outline.push(first); }
        red.ground_polygon(&l.polygon, y, [PILLAR_TINT[0] * 0.3, PILLAR_TINT[1] * 0.3, PILLAR_TINT[2] * 0.3, 1.0]);
        red.ground_strip(&outline, 1.6, y + 0.02, [PILLAR_TINT[0], PILLAR_TINT[1], PILLAR_TINT[2], 1.0]);
    }
    for p in &plan.pillars {
        let on_building = plan.buyouts.iter().any(|(lot, _)| w.lots.get(*lot).is_some_and(|l| l.contains(p.at) || nd_sim::geom::distance_to_outline(p.at, &l.polygon) < nd_sim::pillars::PILLAR_RADIUS));
        let c = if on_building { PILLAR_TINT } else { [0.35, 0.9, 1.3] };
        let ring: Vec<SVec2> = (0..=16).map(|k| p.at + SVec2::from_angle(k as f32 / 16.0 * std::f32::consts::TAU) * nd_sim::pillars::PILLAR_RADIUS).collect();
        red.ground_strip(&ring, if on_building { 0.6 } else { 0.3 }, nd_procgen::drawn_ground::height(w, p.at) + 0.5, [c[0], c[1], c[2], 1.0]);
    }
    // No room for a column: the stretch red, with a pin at the spot.
    // [r30-roads] As wide as the deck its columns hold up (the pieces as
    // laid, `World::deck_half`: an older city's deck as it was built).
    let deck_half = made.iter().filter_map(|&s| net.try_segment(s)).map(|s| w.deck_half(s)).reduce(f32::max);
    let deck_w = deck_half.unwrap_or_else(|| nd_sim::roads::WaySpec::new(kind, f, b, car_only).widths().deck) * 2.0;
    for g in &plan.gaps {
        gap_marks(w, g, deck_w, &mut red);
    }
    (mesh, red, plan)
}

/// [r44-ground] The fill a road at grade will lie on where open country is
/// drawn lower than the ground the city builds on (a gully, up to 5 m): its
/// two sides, from the road's edges down to the ground as drawn, so the road
/// shown does not hang over it. `heights`: the road's, at its points
/// (`RoadPreview::heights`; it runs straight between them).
#[allow(clippy::too_many_arguments)]
fn fill_sides(m: &mut MeshData, ground: &dyn Fn(SVec2) -> f32, pts: &[SVec2], levels: &[f32], heights: &[f32], half: f32, alpha: f32, tint: [f32; 3]) {
    let color = [tint[0] * 0.55, tint[1] * 0.55, tint[2] * 0.55, alpha];
    for (i, leg) in pts.windows(2).enumerate() {
        let level = |k: usize| levels.get(k).copied().unwrap_or(0.0);
        let (la, lb) = (level(i), level(i + 1));
        let (Some(&za), Some(&zb)) = (heights.get(i), heights.get(i + 1)) else { return };
        if la.abs() > 0.05 || lb.abs() > 0.05 {
            continue;
        }
        let d = (leg[1] - leg[0]).normalize_or_zero();
        let across = SVec2::new(-d.y, d.x) * half;
        let n = (leg[0].distance(leg[1]) / 4.0).ceil().max(1.0) as usize;
        for side in [across, -across] {
            // (top, foot) at each step along the edge.
            let edge: Vec<(SVec2, f32, f32)> = (0..=n)
                .map(|k| {
                    let t = k as f32 / n as f32;
                    let (c, top) = (leg[0].lerp(leg[1], t), za + (zb - za) * t);
                    (c + side, top, ground(c + side).min(top))
                })
                .collect();
            for e in edge.windows(2).filter(|e| e.iter().any(|x| x.1 - x.2 > 0.3)) {
                let at = |p: SVec2, y: f32| Vec3::new(p.x, y, p.y);
                let out = Vec3::new(side.x, 0.0, side.y).normalize_or_zero();
                let base = m.positions.len() as u32;
                for p in [at(e[0].0, e[0].1), at(e[1].0, e[1].1), at(e[1].0, e[1].2), at(e[0].0, e[0].2)] {
                    crate::overlay::shapes::push_vertex(m, p, out, color);
                }
                m.indices.extend([0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2].map(|k| base + k));
            }
        }
    }
}

/// [tools] Where a stretch with no room for a column is: a red band on the
/// ground, the deck over it red, and a tall red pin at the spot (the end
/// left in the air, or the middle of the gap) so it can be found on the map.
fn gap_marks(w: &World, g: &nd_sim::pillars::Gap, deck_w: f32, red: &mut MeshData) {
    let (ga, gb) = (g.a, g.b);
    red.ground_strip(&[ga, gb], 3.0, nd_procgen::drawn_ground::height(w, ga.lerp(gb, 0.5)) + 0.6, [WARN_TINT[0] * 2.0, WARN_TINT[1], WARN_TINT[2], 1.0]);
    let n = ((ga.distance(gb) / 4.0).ceil() as usize).max(1);
    for k in 0..n {
        let (p, q) = (ga.lerp(gb, k as f32 / n as f32), ga.lerp(gb, (k + 1) as f32 / n as f32));
        let m = p.lerp(q, 0.5);
        red.ground_strip(&[p, q], deck_w, w.ground_height(m) + g.level + 0.25, [WARN_TINT[0] * 1.6, WARN_TINT[1] * 0.8, WARN_TINT[2] * 0.8, 1.0]);
    }
    let spot = gap_spot(g);
    let z = nd_procgen::drawn_ground::height(w, spot);
    let pin = [WARN_TINT[0] * 2.4, WARN_TINT[1] * 1.6, WARN_TINT[2] * 1.6, 1.0];
    red.boxed(glam::Vec3::new(spot.x, z + (g.level + 14.0) * 0.5, spot.y), glam::Vec3::new(0.6, g.level + 14.0, 0.6), 0.0, pin);
    red.boxed(glam::Vec3::new(spot.x, z + g.level + 15.0, spot.y), glam::Vec3::new(2.4, 2.4, 2.4), 0.785, pin);
    let ring: Vec<SVec2> = (0..=24).map(|k| spot + SVec2::from_angle(k as f32 / 24.0 * std::f32::consts::TAU) * 6.0).collect();
    red.ground_strip(&ring, 0.8, z + 0.7, pin);
}

/// [r42-bridges] Where the water refuses a way (an end over it, a tunnel
/// breaking out of it, a bridge that cannot be built): a red pin standing
/// on the water's surface, or on the bank beside it, with a ring around it.
fn water_mark(w: &World, at: SVec2, red: &mut MeshData) {
    let z = nd_procgen::drawn_ground::surface(w, at);
    let pin = [WARN_TINT[0] * 2.4, WARN_TINT[1] * 1.6, WARN_TINT[2] * 1.6, 1.0];
    red.boxed(glam::Vec3::new(at.x, z + 9.0, at.y), glam::Vec3::new(0.7, 18.0, 0.7), 0.0, pin);
    red.boxed(glam::Vec3::new(at.x, z + 19.0, at.y), glam::Vec3::new(2.8, 2.8, 2.8), 0.785, pin);
    let ring: Vec<SVec2> = (0..=24).map(|k| at + SVec2::from_angle(k as f32 / 24.0 * std::f32::consts::TAU) * 8.0).collect();
    red.ground_strip(&ring, 1.0, z + 0.6, pin);
}

/// The places the water refuses, for the road being drawn and the active
/// project, each with why in a few words.
fn water_troubles(w: &World, tools: &ToolState) -> Vec<(SVec2, String)> {
    let short = |why: &str| why.trim_start_matches("Not implemented: ").split([':', ';']).next().unwrap_or(why).to_string();
    let drawn = tools.offer.as_ref().filter(|o| !o.wants_bridge).and_then(|o| o.refusal.as_ref()).and_then(|(why, at)| at.map(|at| (at, short(why))));
    let planned = tools.plan.shown(w).and_then(|c| c.water_refusal.as_ref()).map(|(why, at)| (*at, short(why)));
    drawn.into_iter().chain(planned).collect()
}

/// [tools] A city structure the active project would take: its lot
/// outlined in a wide red border (also for one the rebuild loses, which no
/// per-road hologram shows), the stretch of the road that takes it red on
/// the ground, and a tall red pin on the structure so it can be found.
fn blocker_marks(w: &World, k: &nd_sim::Blocker, red: &mut MeshData) {
    let bright = [WARN_TINT[0] * 2.0, WARN_TINT[1] * 1.5, WARN_TINT[2] * 1.5, 1.0];
    if let Some(lot) = w.buildings.get(k.building).map(|b| b.lot) {
        if let Some(l) = w.lots.get(lot) {
            let y = w.lot_pad(lot) + 0.45;
            let mut outline = l.polygon.clone();
            if let Some(&first) = l.polygon.first() { outline.push(first); }
            red.ground_polygon(&l.polygon, y - 0.05, [WARN_TINT[0] * 0.3, WARN_TINT[1] * 0.3, WARN_TINT[2] * 0.3, 1.0]);
            red.ground_strip(&outline, 2.4, y, bright);
        }
    }
    // The road's stretch over it (or its nearest point): a red band.
    let (a, b) = if k.a.distance(k.b) < 2.0 {
        let d = (k.at - k.a).normalize_or_zero().perp() * 4.0;
        (k.a - d, k.a + d)
    } else {
        (k.a, k.b)
    };
    red.ground_strip(&[a, b], 4.0, nd_procgen::drawn_ground::height(w, a.lerp(b, 0.5)) + 0.7, [WARN_TINT[0] * 2.4, WARN_TINT[1] * 1.2, WARN_TINT[2] * 1.2, 1.0]);
    let spot = k.at;
    let z = nd_procgen::drawn_ground::height(w, spot);
    let pin = [WARN_TINT[0] * 2.4, WARN_TINT[1] * 1.6, WARN_TINT[2] * 1.6, 1.0];
    red.boxed(glam::Vec3::new(spot.x, z + 12.0, spot.y), glam::Vec3::new(0.6, 24.0, 0.6), 0.0, pin);
    red.boxed(glam::Vec3::new(spot.x, z + 25.0, spot.y), glam::Vec3::new(2.4, 2.4, 2.4), 0.785, pin);
}

/// [tools] A label on the map over each red pin: what is wrong there, for
/// the road being drawn and for the active project's pending roads.
pub fn gap_labels(mut contexts: bevy_egui::EguiContexts, sim: Res<Sim>, tools: Res<ToolState>, cams: Query<(&Camera, &GlobalTransform), With<crate::camera::OrbitCamera>>) -> Result {
    use bevy_egui::egui;
    let mut gaps: Vec<nd_sim::pillars::Gap> = tools.pillars.gaps.clone();
    let texts: Vec<Option<String>> = vec![None; gaps.len()];
    // [interchange] Why the diamond under the pointer would be refused:
    // [r24-cursor] a refusal in the one cursor box (the red pin stays on
    // the map where it goes wrong).
    // Only while the Interchange preset is being drawn: the refusal is not
    // cleared when another tool is picked, and must not follow the pointer.
    if let Some((why, _)) = tools.interchange_refusal.as_ref().filter(|_| tools.tool == crate::tools::Tool::Road && tools.interchange) {
        use crate::ui::cursor_info::{submit, CursorInfo, Line, Priority};
        if let Ok(ctx) = contexts.ctx_mut() {
            submit(ctx, CursorInfo::new("interchange", Priority::Refusal, "No interchange here", vec![Line::bad(why.clone())]));
        }
    }
    let w = &sim.world;
    if let Some(c) = tools.plan.shown(w) {
        for g in &c.pillar_gaps {
            if !gaps.iter().any(|o| o.a.distance(g.a) < 3.0 && o.b.distance(g.b) < 3.0) {
                gaps.push(*g);
            }
        }
    }
    let blocks: Vec<nd_sim::Blocker> = tools.plan.shown(w).map(|c| c.blocks.clone()).unwrap_or_default();
    let wet = water_troubles(w, &tools);
    if gaps.is_empty() && blocks.is_empty() && wet.is_empty() {
        return Ok(());
    }
    let Some((camera, gt)) = cams.iter().next() else { return Ok(()) };
    let ctx = contexts.ctx_mut()?;
    // [city-data] The map is covered: nothing to label.
    if crate::ui::city_data::is_open(ctx) {
        return Ok(());
    }
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("pillar_gap_labels")));
    let labels = gaps
        .iter()
        .enumerate()
        .map(|(k, g)| {
            let spot = gap_spot(g);
            let text = if let Some(Some(t)) = texts.get(k) {
                t.clone()
            } else if g.end {
                format!("Ends in the air: no room for a column within {:.0} m", nd_sim::pillars::PILLAR_END_REACH)
            } else {
                format!("No room for a column for {:.0} m (a span may be {:.0})", g.a.distance(g.b), nd_sim::pillars::PILLAR_MAX_SPAN)
            };
            (spot, nd_procgen::drawn_ground::height(w, spot) + g.level + 17.0, text)
        })
        .chain(blocks.iter().map(|k| {
            let text = if k.runs_over { format!("The planned road would take {}", k.name) } else { format!("{} would lose its lot", k.name) };
            (k.at, nd_procgen::drawn_ground::height(w, k.at) + 27.0, text)
        }))
        .chain(wet.iter().map(|(at, why)| (*at, nd_procgen::drawn_ground::surface(w, *at) + 22.0, why.clone())));
    for (spot, top, text) in labels {
        let Ok(v) = camera.world_to_viewport(gt, Vec3::new(spot.x, top, spot.y)) else { continue };
        let v = crate::ui::theme::to_points(ctx, v);
        let galley = painter.layout_no_wrap(text, crate::ui::theme::small(), egui::Color32::WHITE);
        let at = egui::pos2(v.x - galley.size().x * 0.5, v.y - galley.size().y - 6.0);
        let r = egui::Rect::from_min_size(at, galley.size()).expand2(egui::vec2(6.0, 3.0));
        painter.rect_filled(r, 4.0, egui::Color32::from_rgba_unmultiplied(150, 20, 20, 220));
        painter.galley(at, galley, egui::Color32::WHITE);
    }
    Ok(())
}

/// The spot a gap is shown at: the end left in the air, else its middle.
pub fn gap_spot(g: &nd_sim::pillars::Gap) -> SVec2 {
    if g.end { g.b } else { g.a.lerp(g.b, 0.5) }
}

/// The road the Road tool is drawing, as it will be built.
#[allow(clippy::too_many_arguments)]
pub fn sync_draw_hologram(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    mut tools: ResMut<ToolState>,
    cursor: Res<crate::camera::Cursor>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut last: Local<Option<u64>>,
    existing: Query<Entity, With<DrawHoloTag>>,
) {
    let _t = crate::frame_stats::span("sync_draw_hologram");
    let w = &sim.world;
    // [r19-hillx] The pointer gone onto the Road pane (to click the way
    // up) with one point down: keep the road drawn to where it was, and
    // its offer. It used to vanish, so the pane's button did too.
    // [r42-bridges] The bridges offered stay the same way.
    if tools.tool == Tool::Road && cursor.ground.is_none() && tools.cursor_pin.is_none() && tools.points.len() == 1 && (tools.hill_request.is_some() || tools.offer.as_ref().is_some_and(|o| !o.bridges.is_empty())) {
        return;
    }
    let drawn = drawn_road(&tools, &sim, cursor.ground);
    let key = drawn.as_ref().map(|(pts, levels)| {
        let mut h = DefaultHasher::new();
        // The pointer moves in quarter metres: no regeneration for jitter.
        for p in pts {
            ((p.x * 4.0).round() as i64, (p.y * 4.0).round() as i64).hash(&mut h);
        }
        for l in levels {
            l.to_bits().hash(&mut h);
        }
        // [AR3] Hard corners too: its toggle redraws (and the grade warnings follow).
        (tools.lanes_fwd, tools.lanes_bwd, tools.single_track, format!("{:?}", tools.kind), tools.curved, tools.circle, tools.hard_corners, w.plan_version, w.roads.version).hash(&mut h);
        // [r22-hills] Topology aware: the way up found (a moment after the
        // pointer rests) redraws the hologram as that road.
        tools.topology.hash(&mut h);
        tools.bridge.hash(&mut h);
        if let Some(r) = topology_way(&tools) {
            for p in &r.points {
                ((p.x * 4.0).round() as i64, (p.y * 4.0).round() as i64).hash(&mut h);
            }
        }
        h.finish()
    });
    if key == *last && !assets.palette_changed {
        return;
    }
    *last = key;
    despawn_all(&mut commands, &existing);
    tools.offer = None;
    let Some((ctrl, ctrl_levels)) = drawn else {
        tools.grade_warnings.clear();
        tools.switchback = None;
        tools.hill = None;
        tools.hill_tunnel = None;
        tools.hill_request = None;
        tools.pillars = Default::default();
        return;
    };
    let kind = tools.kind;
    let (f, b) = tools.way_lanes();
    // [interchange] The Interchange preset: the whole diamond as it would
    // be laid, or the line red with a pin where it would be refused.
    tools.interchange_refusal = None;
    if tools.interchange {
        tools.grade_warnings.clear();
        tools.pillars = Default::default();
        let (a, z) = (ctrl[0], ctrl[ctrl.len() - 1]);
        let mut mesh = MeshData::default();
        let mut red = MeshData::default();
        match w.plan_interchange(a, z, (f.max(1), b.max(1)), tools.interchange_layout) {
            Ok(plan) => {
                for g in &plan.gestures {
                    if let nd_sim::Gesture::Road { points, lanes_fwd, lanes_bwd, kind, car_only, .. } = g {
                        // [w1-roads] At their planned heights (a street-over layout climbs).
                        let (m, r, _) = hologram(w, &assets.palette, None, points, &(0..points.len()).map(|i| g.level(i)).collect::<Vec<f32>>(), *lanes_fwd, *lanes_bwd, *kind, *car_only, 0.55, &[], true);
                        mesh.append(&m);
                        red.append(&r);
                    }
                }
            }
            Err(r) => {
                let (m, _, _) = hologram(w, &assets.palette, None, &[a, z], &[0.0, 0.0], f.max(1), b.max(1), kind, Some(false), 0.35, &[], true);
                mesh.append(&m);
                let line = nd_sim::pillars::Gap { a: r.at, b: r.at, level: 0.0, end: true, over_road: false };
                gap_marks(w, &line, 6.0, &mut red);
                tools.interchange_refusal = Some((r.why, r.at));
            }
        }
        if !mesh.is_empty() {
            spawn_overlay(&mut commands, &mut meshes, &mats, &mesh, DrawHoloTag);
        }
        if !red.is_empty() {
            spawn_glow(&mut commands, &mut meshes, &mats, &red, DrawHoloTag);
        }
        return;
    }
    // [r4-hillside] [r19-hills] Legs on the ground too steep for the
    // kind: a way up the hill is offered (the pane's button), found once the pointer rests
    // (`sync_hill_offer`). For the points clicked, or the first and the
    // pointer while only one is down.
    // [r22-hills] Topology aware looks for the way up along the road to the
    // pointer too, as the hologram draws it (the pointer's leg is the one
    // being placed).
    let want = if !tools.curved && !tools.circle && kind != RoadKind::Rail && !tools.interchange {
        let (p, l) = if tools.points.len() >= 2 && !tools.topology { (tools.points.clone(), tools.levels()) } else { (ctrl.clone(), ctrl_levels.clone()) };
        Some(crate::tools::HillRequest { points: p, levels: l, kind, lanes_fwd: f, lanes_bwd: b, car_only: tools.car_only_flag() })
    } else {
        None
    };
    // [r19-hillx] A pointer drifting a few metres keeps the request (and
    // the offer found for it): it used to change every frame the mouse moved.
    let same = match (&want, &tools.hill_request) {
        (Some(a), Some(b)) => a.near(b),
        (None, None) => true,
        _ => false,
    };
    if !same {
        tools.hill_request = want;
        tools.switchback = None;
        tools.hill = None;
        tools.hill_tunnel = None;
    }
    // [r30-roads] The road as Enter lays it (`World::plan_road`): a path
    // over the highway or up at its portals, sharp bends rounded (flag 32),
    // a curve sampled, judged by the same rules. [r22-hills] Topology
    // aware: the way up found, winding up the hill with its hairpins (laid
    // as found, not rounded).
    let topology = topology_way(&tools).map(|r| (r.points.clone(), r.levels.clone()));
    let req = match &topology {
        Some((p, l)) => {
            let mut q = tools.draw_request(p, l);
            q.snapped.clear();
            q.as_found = true;
            q
        }
        None => tools.draw_request(&ctrl, &ctrl_levels),
    };
    // One copy of the city's roads per move: the rules judge the road laid
    // into it and the hologram draws it from it.
    let (road, laid) = w.plan_road_laid(&req);
    // [r42-bridges] What it costs, the bridges it may stand on, and what
    // the water refuses with a pin at the place (not the bridge still to be
    // picked: the pane asks for that).
    tools.offer = Some(crate::tools::RoadOffer::of(&road));
    let trouble = road.as_ref().err().filter(|no| !no.wants_bridge).and_then(|no| no.at);
    let road = road.unwrap_or_else(|no| no.road);
    tools.grade_warnings = road.warnings;
    if topology.is_some() {
        crate::tools::road::fold_steep(&mut tools.grade_warnings);
    }
    let (pts, levels) = (road.built, road.built_levels);
    let (mesh, mut red, plan) = hologram_laid(w, &assets.palette, &laid, &pts, &levels, f, b, kind, tools.car_only_flag(), 0.55, &[], true);
    if let Some(at) = trouble {
        water_mark(w, at, &mut red);
    }
    // [tools] The columns, for the sub-pane and the remote API.
    tools.pillars = crate::tools::PillarNote::of(w, &plan);
    if !mesh.is_empty() {
        spawn_overlay(&mut commands, &mut meshes, &mats, &mesh, DrawHoloTag);
    }
    if !red.is_empty() {
        spawn_glow(&mut commands, &mut meshes, &mats, &red, DrawHoloTag);
    }
}

/// [r19-hills] Each control point's height above the ground, on the map:
/// the Edit tool's picked road and the roads at its picked point (the
/// picked point gold), and the Road tool's points while drawing once any
/// is off the ground.
pub fn point_level_labels(mut contexts: bevy_egui::EguiContexts, sim: Res<Sim>, tools: Res<ToolState>, cams: Query<(&Camera, &GlobalTransform), With<crate::camera::OrbitCamera>>) -> Result {
    use bevy_egui::egui;
    let w = &sim.world;
    let mut marks: Vec<(SVec2, f32, bool)> = Vec::new();
    match tools.tool {
        Tool::Edit => {
            let plan = w.effective_plan();
            let mut ids: Vec<nd_sim::GestureId> = tools.selected_gesture.into_iter().collect();
            let picked = tools.edit_point.and_then(|at| crate::tools::picked_joint(w, at));
            if let Some(j) = &picked {
                ids.extend(j.gestures());
            }
            ids.sort();
            ids.dedup();
            for id in ids {
                let Some(g) = plan.gestures.get(&id).filter(|g| g.is_road()) else { continue };
                for (i, &p) in g.points().iter().enumerate() {
                    let hot = picked.as_ref().is_some_and(|j| j.at.distance(p) < 1.0);
                    if !marks.iter().any(|m| m.0.distance(p) < 0.5) {
                        marks.push((p, g.level(i), hot));
                    }
                }
            }
        }
        Tool::Road if !tools.roundabout => {
            let levels = tools.levels();
            if levels.iter().any(|l| *l != 0.0) {
                marks.extend(tools.points.iter().zip(&levels).map(|(&p, &l)| (p, l, false)));
            }
        }
        _ => {}
    }
    if marks.is_empty() {
        return Ok(());
    }
    let Some((camera, gt)) = cams.iter().next() else { return Ok(()) };
    let ctx = contexts.ctx_mut()?;
    if crate::ui::city_data::is_open(ctx) {
        return Ok(());
    }
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("point_level_labels")));
    for (p, level, hot) in marks {
        let top = w.ground_height(p) + level.max(0.0) + 5.0;
        let Ok(v) = camera.world_to_viewport(gt, Vec3::new(p.x, top, p.y)) else { continue };
        let v = crate::ui::theme::to_points(ctx, v);
        let text = if level == 0.0 { "0 m".to_string() } else { format!("{:+.1} m", level) };
        let galley = painter.layout_no_wrap(text, crate::ui::theme::small(), if hot { egui::Color32::BLACK } else { egui::Color32::WHITE });
        let at = egui::pos2(v.x - galley.size().x * 0.5, v.y - galley.size().y - 4.0);
        let r = egui::Rect::from_min_size(at, galley.size()).expand2(egui::vec2(4.0, 2.0));
        let fill = if hot { egui::Color32::from_rgb(255, 200, 60) } else { egui::Color32::from_rgba_unmultiplied(10, 40, 60, 210) };
        painter.rect_filled(r, 3.0, fill);
        painter.galley(at, galley, if hot { egui::Color32::BLACK } else { egui::Color32::WHITE });
    }
    Ok(())
}

/// [r22-hills] With Topology aware, the way up found for the road being
/// drawn (to the pointer): the road Enter lays, which the hologram shows.
pub(crate) fn topology_way(tools: &ToolState) -> Option<&nd_sim::HillRoute> {
    if !tools.topology || tools.curved || tools.circle || tools.interchange || tools.hill_request.is_none() {
        return None;
    }
    tools.hill.as_ref()?.as_ref().ok()
}

/// [r19-hills] The way up the hill offered for the road being drawn.
#[derive(Component, Clone)]
#[require(depth::Shown = depth::both())]
pub struct HillHoloTag;

/// [r19-hills] When the road being drawn has legs too steep for its kind,
/// look for a way up the hill (`World::hill_route_along`) and a tunnel
/// through it (`World::hill_tunnel`) once the pointer has rested a moment
/// (the search takes a few milliseconds to a few tens), and draw the way
/// found as a faint hologram beside the road drawn.
#[allow(clippy::too_many_arguments)]
pub fn sync_hill_offer(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    mut tools: ResMut<ToolState>,
    mut clock: Local<Option<std::time::Instant>>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut seen: Local<Option<(Option<crate::tools::HillRequest>, u64, f32)>>,
    mut done: Local<Option<(Option<crate::tools::HillRequest>, u64)>>,
    existing: Query<Entity, With<HillHoloTag>>,
) {
    let _t = crate::frame_stats::span("sync_hill_offer");
    let w = &sim.world;
    let now = clock.get_or_insert_with(std::time::Instant::now).elapsed().as_secs_f32();
    let key = (tools.hill_request.clone(), w.roads.version);
    if seen.as_ref().is_none_or(|s| (s.0.as_ref(), s.1) != (key.0.as_ref(), key.1)) {
        *seen = Some((key.0.clone(), key.1, now));
    }
    let rested = seen.as_ref().is_some_and(|s| now - s.2 >= 0.18);
    let fresh = done.as_ref().is_none_or(|d| (d.0.as_ref(), d.1) != (key.0.as_ref(), key.1));
    if !fresh && !assets.palette_changed {
        return;
    }
    if fresh && key.0.is_some() && !rested {
        return;
    }
    despawn_all(&mut commands, &existing);
    *done = Some(key.clone());
    let Some(req) = key.0 else {
        return;
    };
    if fresh {
        tools.hill = w.hill_route_along(&req.points, &req.levels, req.spec());
        tools.switchback = tools.hill.as_ref().and_then(|h| h.as_ref().ok()).map(|r| r.points.clone());
        tools.hill_tunnel = if req.points.len() == 2 && req.levels.iter().all(|l| *l == 0.0) { w.hill_tunnel(req.points[0], req.points[1], req.spec()) } else { None };
    }
    // [r22-hills] Topology aware draws the way up as the road itself
    // (`sync_draw_hologram`), not faint beside it.
    if tools.topology {
        return;
    }
    if let Some(Ok(r)) = &tools.hill {
        let (mesh, _, _) = hologram(w, &assets.palette, None, &r.points, &r.levels, req.lanes_fwd, req.lanes_bwd, req.kind, tools.car_only_flag(), 0.3, &[], true);
        if !mesh.is_empty() {
            spawn_overlay(&mut commands, &mut meshes, &mats, &mesh, HillHoloTag);
        }
    }
}

/// Every pending project's roads as holograms: the active one bright, the
/// parked ones dim.
#[allow(clippy::too_many_arguments)]
pub fn sync_plan_holograms(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    overlays: Res<Overlays>,
    mut last: Local<Option<(u64, u64, bool, u64)>>,
    existing: Query<Entity, With<PlanHoloTag>>,
    tools: Res<ToolState>,
) {
    let _t = crate::frame_stats::span("sync_plan_holograms");
    let w = &sim.world;
    let key = Some((w.plan_version, w.roads.version, overlays.projects, tools.plan.generation));
    if key == *last && !assets.palette_changed && !sim.full_rebuild {
        return;
    }
    *last = key;
    despawn_all(&mut commands, &existing);
    // [tools] The active project checked as implementing will check it
    // (the trial rebuild included), so what would be refused shows before
    // the player implements: red on the map, the reason in the toolbar.
    // [r28-plancheck] The check runs off the frame (`plan_check`): the
    // last one shows until the new one is in.
    let none = nd_sim::ProjectCheck::default();
    let check = tools.plan.shown(w).unwrap_or(&none);
    let mut all = MeshData::default();
    let mut red = MeshData::default();
    let takes = tools.plan.shown(w).is_none();
    let mut add = |pv: &nd_sim::PlanPreview, alpha: f32, red_too: bool| {
        let replaced: Vec<Vec<SVec2>> = pv.removed_roads.iter().map(|(_, pts, ..)| pts.clone()).collect();
        for (i, (gid, pts, f, b, kind)) in pv.planned_roads.iter().enumerate() {
            let levels = pv.planned_levels.get(i).cloned().unwrap_or_else(|| vec![0.0; pts.len()]);
            let (m, r, _) = hologram(w, &assets.palette, Some(*gid), pts, &levels, *f, *b, *kind, w.effective_plan().car_only(*gid), alpha, &replaced, takes);
            all.append(&m);
            if red_too {
                red.append(&r);
            }
        }
    };
    add(&w.preview(), 0.5, true);
    if overlays.projects {
        for other in w.inactive_previews() {
            add(&other.preview, 0.22, false);
        }
    }
    // Gaps the per-road previews did not show (found on the trial rebuild).
    for g in &check.pillar_gaps {
        gap_marks(w, g, 12.0, &mut red);
    }
    if let Some((_, at)) = &check.water_refusal {
        water_mark(w, *at, &mut red);
    }
    // [tools] Every structure implementing would refuse on, as the check
    // found it: the one the refusal names is always marked.
    for k in &check.blocks {
        blocker_marks(w, k, &mut red);
    }
    // [fix/roads-tools] Every building implementing would take, as the
    // trial rebuild found it (the per-road outlines show those under the
    // road; this catches any other the recut would reshape away).
    for &bid in &check.lost {
        let Some(lot) = w.buildings.get(bid).map(|b| b.lot) else { continue };
        let Some(l) = w.lots.get(lot) else { continue };
        let y = w.lot_pad(lot) + 0.36;
        let mut outline = l.polygon.clone();
        if let Some(&first) = l.polygon.first() { outline.push(first); }
        red.ground_polygon(&l.polygon, y, [WARN_TINT[0] * 0.25, WARN_TINT[1] * 0.25, WARN_TINT[2] * 0.25, 1.0]);
        red.ground_strip(&outline, 0.7, y + 0.02, [WARN_TINT[0], WARN_TINT[1], WARN_TINT[2], 1.0]);
    }
    if !all.is_empty() {
        spawn_overlay(&mut commands, &mut meshes, &mats, &all, PlanHoloTag);
    }
    if !red.is_empty() {
        spawn_glow(&mut commands, &mut meshes, &mats, &red, PlanHoloTag);
    }
}

/// The center lines over the see-through streets (`GhostRoadTag`) in the
/// Underground view. What that view shows at all is `depth`'s rule.
pub fn ghost_centre_lines(tools: Res<ToolState>, sim: Res<Sim>, mut gizmos: Gizmos) {
    if tools.depth != Depth::Underground {
        return;
    }
    let w = &sim.world;
    let faint = Color::linear_rgba(0.55, 0.7, 0.95, 0.35);
    let z = |n: nd_sim::NodeId| w.road_z.get(n.0 as usize).copied().unwrap_or(0.0);
    for (sid, s) in w.roads.alive_segments() {
        if s.tunnel || s.is_rail() {
            continue;
        }
        let (a, b) = w.roads.segment_points(sid);
        gizmos.line(Vec3::new(a.x, z(s.a) + 0.3, a.y), Vec3::new(b.x, z(s.b) + 0.3, b.y), faint);
    }
}

/// [pt-ux] The tunnels as see-through ribbons on the ground, shown while
/// the Road tool is used at street level, so a tunnel a new road could
/// join (with a portal ramp) is seen without switching views.
#[derive(Component)]
pub struct TunnelHintTag;

/// The ribbons' colour (linear, see-through) and their dashed centre line.
const TUNNEL_HINT: [f32; 4] = [0.35, 0.75, 1.4, 0.32];
const TUNNEL_HINT_LINE: [f32; 4] = [0.6, 1.1, 1.8, 0.75];

/// Whether the tunnel hints show: the Road tool, above ground.
pub(crate) fn tunnel_hints_wanted(tools: &ToolState) -> bool {
    tools.tool == Tool::Road && tools.depth == Depth::Ground
}

/// [pt-ux] Keep the tunnel hints' mesh in step with the roads and show it
/// only while [`tunnel_hints_wanted`].
pub fn sync_tunnel_hints(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    tools: Res<ToolState>,
    mats: Res<Materials>,
    mut built: Local<Option<(u64, u64)>>,
    mut q: Query<(Entity, &mut Visibility), With<TunnelHintTag>>,
) {
    let _t = crate::frame_stats::span("sync_tunnel_hints");
    let show = tunnel_hints_wanted(&tools);
    let w = &sim.world;
    let key = (w.roads.version, sim.generation);
    if show && (*built != Some(key) || sim.full_rebuild) {
        *built = Some(key);
        for (e, _) in &q {
            commands.entity(e).despawn();
        }
        let mut m = MeshData::default();
        let lie = |p: SVec2| if w.relief { nd_procgen::drawn_ground::surface(w, p) } else { 0.0 };
        for (sid, s) in w.roads.alive_segments() {
            if !s.tunnel {
                continue;
            }
            let (a, b) = w.roads.segment_points(sid);
            let pts = densify(&[a, b], 6.0);
            let from = m.positions.len();
            m.ground_strip(&pts, s.half_width() * 2.0, 0.35, TUNNEL_HINT);
            super::preview::dashes(&mut m, a, b, 0.5, 0.4, 3.0, 3.0, TUNNEL_HINT_LINE);
            for p in &mut m.positions[from..] {
                p[1] += lie(SVec2::new(p[0], p[2]));
            }
        }
        if !m.is_empty() {
            commands.spawn((Mesh3d(meshes.add(to_mesh(&m, false))), MeshMaterial3d(mats.overlay.clone()), Transform::IDENTITY, NotShadowCaster, NotShadowReceiver, TunnelHintTag, super::focus::FocusKeep));
        }
        return;
    }
    let want = if show { Visibility::Inherited } else { Visibility::Hidden };
    for (_, mut v) in &mut q {
        if *v != want {
            *v = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r44-ground] A road's hologram over a gully has sides down to the
    /// ground as drawn, none over it, and hangs from the road's own height.
    #[test]
    fn a_road_over_a_gully_is_shown_with_its_fill() {
        let w = World::new(nd_sim::WorldConfig { landscape: nd_sim::LandscapeParams { relief: 1.0, ..nd_sim::LandscapeParams::preset(nd_sim::LandscapePreset::RiverValley, 11) }, ..nd_sim::WorldConfig::default() });
        let drawn = nd_procgen::drawn_ground::DrawnGround::new(&w);
        let drawn = |p: SVec2| drawn.surface(&w, p);
        let gap = |p: SVec2| w.ground_height(p) - drawn(p);
        let deep = (0..40_000).map(|k| SVec2::new((k % 200) as f32 * 15.0 - 1500.0, (k / 200) as f32 * 15.0 - 1500.0)).filter(|p| !w.landscape.is_water(*p)).max_by(|a, b| gap(*a).total_cmp(&gap(*b))).unwrap();
        assert!(gap(deep) > 1.0, "no gully: {}", gap(deep));
        let pts = [deep - SVec2::X * 20.0, deep + SVec2::X * 20.0];
        let z = pts.map(|p| w.ground_height(p).max(w.ground_height(deep)));
        let mut m = MeshData::default();
        fill_sides(&mut m, &drawn, &pts, &[0.0; 2], &z, 5.0, 0.5, [1.0; 3]);
        assert!(m.positions.len() >= 8, "nothing under the road");
        for q in m.positions.chunks_exact(4) {
            for (top, foot) in [(q[0], q[3]), (q[1], q[2])] {
                let road = z[0] + (z[1] - z[0]) * (top[0] - pts[0].x) / 40.0;
                assert!((top[1] - road).abs() < 0.01, "the side starts at {} on a road at {road}", top[1]);
                let ground = drawn(SVec2::new(foot[0], foot[2]));
                assert!((foot[1] - ground.min(road)).abs() < 0.05, "its foot at {}, the ground at {ground}", foot[1]);
            }
        }
        // Raised, it stands on columns, not on fill.
        let mut up = MeshData::default();
        fill_sides(&mut up, &drawn, &pts, &[6.0; 2], &z.map(|z| z + 6.0), 5.0, 0.5, [1.0; 3]);
        assert!(up.positions.is_empty());
    }
}
