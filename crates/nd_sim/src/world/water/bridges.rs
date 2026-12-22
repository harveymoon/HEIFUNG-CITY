//! Bridges: which one a way over the water gets, what road works cost, what
//! the water refuses (a way ending over it, a tunnel breaking out of it),
//! and what passes under the decks. The kinds, their spans and their prices
//! are in `crate::bridges`.

use super::*;
use crate::bridges::{self, BridgeKind, BridgeSpan, Crossing, WorksCost, BRIDGE_DECK_DEPTH};
use crate::roads::{NodeId, WaySpec, TUNNEL_LEVEL, VIADUCT_LEVEL};

/// Meters between the samples a way's cost is added up over.
const COST_STEP: f32 = 6.0;
/// A sample of a way this near a way it replaces, at about its level, is
/// built already.
const SAME_WAY: f32 = 2.0;
/// Room a road tunnel's tube takes over its road, meters.
const TUBE: f32 = 5.5;

/// A way to be built or built: its line, a level per point, what it is.
pub(in crate::world) type WayLine = (Vec<Vec2>, Vec<f32>, WaySpec);

impl World {
    /// The kind of bridge picked for way `way` of the plan.
    pub fn way_bridge(&self, way: GestureId) -> Option<BridgeKind> {
        self.bridges.chosen.get(&way.0).copied()
    }

    /// Pick the bridge way `way` of the project crosses the water on where
    /// none stands yet (`ProjectCheck::crossings`). A bridge that stands
    /// keeps its kind: that stretch is bulldozed and drawn again to change it.
    pub fn set_way_bridge(&mut self, way: GestureId, kind: BridgeKind) -> Result<(), String> {
        if !matches!(self.gesture(way), Some(Gesture::Road { .. })) {
            return Err(format!("{} is no road, railway or path", way.0));
        }
        if !self.project.as_ref().is_some_and(|p| p.steps.iter().any(|s| s.contains_key(&way))) {
            return Err(match self.bridges.spans.iter().find(|b| b.way == Some(way.0)) {
                Some(b) => format!("{} stands there already: bulldoze it and draw the way again for another kind", b.kind.noun()),
                None => format!("{} is built and crosses no water", way.0),
            });
        }
        self.bridges.chosen.insert(way.0, kind);
        self.plan_changed();
        Ok(())
    }

    /// `project` is built or thrown away: the bridges picked for its ways go
    /// with it, and the next water one of them crosses is asked for again.
    pub(in crate::world) fn let_picks_go(&mut self, project: &Project) {
        for way in project.steps.iter().chain(&project.redo).flat_map(|s| s.keys()) {
            self.bridges.chosen.remove(&way.0);
        }
    }

    /// The bridge that stands where `b` crosses the water, if one does: all
    /// of its water is crossed already by a way like it. What stands keeps
    /// its kind and is neither asked nor paid for, by whatever number the
    /// way goes now (a road with a piece taken out goes on as another).
    pub(in crate::world) fn bridge_standing(&self, b: &BridgeSpan) -> Option<&bridges::Standing> {
        let n = (b.len() / COST_STEP).ceil().max(4.0) as usize;
        let mut wet: Vec<Vec2> = (0..n).map(|k| b.point((k as f32 + 0.5) / n as f32 * b.len()).0).filter(|p| self.landscape.is_water(*p)).collect();
        if wet.is_empty() {
            wet.push(b.crossing.middle);
        }
        let (lo, hi) = crate::geom::bounds(&wet);
        let near = |s: &&bridges::Standing| {
            let (a, z) = crate::geom::bounds(&s.line);
            s.way == b.crossing.way && a.cmplt(hi + SAME_WAY).all() && z.cmpgt(lo - SAME_WAY).all()
        };
        let under = |s: &bridges::Standing, p: &Vec2| crate::geom::distance_to_polyline(*p, &s.line) < SAME_WAY;
        let stands: Vec<&bridges::Standing> = self.bridges.standing.iter().filter(near).collect();
        // (Where others join it or cross it, the one under most of it.)
        let most = stands.iter().max_by_key(|s| wet.iter().filter(|p| under(s, p)).count())?;
        wet.iter().all(|p| stands.iter().any(|s| under(s, p))).then_some(*most)
    }

    /// The lanes of ways that stand were changed in place (the main line
    /// doubled on load): their bridges' decks are as wide as they are now.
    pub(in crate::world) fn refresh_bridge_widths(&mut self) {
        for (b, s) in self.bridges.spans.iter_mut().zip(&mut self.bridges.standing) {
            b.crossing.hw = b.pieces.iter().map(|p| bridges::deck_half(self.roads.segment(p.0))).fold(0.0, f32::max);
            s.hw = b.crossing.hw;
        }
    }

    /// What `b` stands as, or is to: as it does already, else as it was
    /// picked for its way, else girders.
    pub(in crate::world) fn kind_of_span(&self, b: &BridgeSpan) -> BridgeKind {
        self.bridge_standing(b).map(|s| s.kind).or_else(|| b.way.and_then(|w| self.way_bridge(GestureId(w)))).unwrap_or_default()
    }

    /// Where `spans` cross water that has no bridge yet: what a bridge is
    /// picked for.
    pub(in crate::world) fn to_bridge(&self, spans: &[&BridgeSpan]) -> Vec<Crossing> {
        spans.iter().filter(|s| self.bridge_standing(s).is_none()).map(|s| s.crossing).collect()
    }

    /// Add a road laid out by `plan_road` to the project, with its bridge.
    pub fn add_planned_road(&mut self, road: PlannedRoad) -> GestureId {
        let id = self.add_gesture(road.gesture);
        if let Some(kind) = road.bridge.filter(|_| !road.crossings.is_empty()) {
            self.bridges.chosen.insert(id.0, kind);
        }
        id
    }

    /// Find the bridges of a way just laid for a preview
    /// (`LaidPreview::spans`), the new ones as `kind`.
    pub fn find_spans(&self, laid: &mut LaidPreview, way: GestureId, kind: Option<BridgeKind>) {
        laid.spans.clear();
        if self.landscape.is_flat() {
            return;
        }
        let pieces: Vec<SegmentId> = laid.ways.iter().flat_map(|w| w.pieces.iter().copied()).collect();
        for &p in &pieces {
            Self::mark_bridge(&self.landscape, &mut laid.roads, p);
        }
        let roads = &laid.roads;
        let kind = |b: &BridgeSpan| self.bridge_standing(b).map(|s| s.kind).or(kind).unwrap_or_default();
        if pieces.iter().any(|&p| roads.try_segment(p).is_some_and(|s| s.alive && s.bridge && !s.viaduct)) {
            laid.spans = bridges::spans_of(&self.landscape, roads, kind, |w| w == Some(way.0), |n| self.planned_deck(roads, n), &roads.grade_crossings_near(&pieces));
        }
    }

    /// Height of a planned deck at `n`: a bridge's on the bank, a raised
    /// way's over the ground or the water.
    pub(in crate::world) fn planned_deck(&self, roads: &RoadNetwork, n: NodeId) -> f32 {
        let n = roads.node(n);
        (self.landscape.height(n.pos).max(crate::landscape::BANK_HEIGHT) + n.level).max(bridges::bank_deck())
    }

    // ── what the water refuses ──────────────────────────────────────────────

    /// A place out over the water where nothing but a way could stand: not
    /// on a dock's or a pleasure pier's deck, and on the city's land (past
    /// its edge a way runs on to elsewhere).
    fn open_water(&self, p: Vec2) -> bool {
        let edge = self.landscape.land_half();
        self.landscape.is_water(p)
            && p.x.abs() < edge
            && p.y.abs() < edge
            && !self.ports.ports.values().any(|d| crate::geom::project_on_segment(p, d.pier[0], d.pier[1]).1.distance(p) < d.kind.pier().1 * 0.5 + 2.0)
            && !self.attractions.piers.values().any(|d| d.spans().iter().any(|(a, b, hw)| crate::geom::project_on_segment(p, *a, *b).1.distance(p) < hw + 2.0))
    }

    /// Why a way must not end where one of `nodes` of `roads` does: over
    /// the water, joined to nothing. One that ended there before stays.
    pub(in crate::world) fn water_end_refusal(&self, roads: &RoadNetwork, nodes: impl Iterator<Item = NodeId>) -> Option<(String, Vec2)> {
        if self.landscape.is_flat() {
            return None;
        }
        let ends = |r: &RoadNetwork, n: NodeId| r.node(n).segments.iter().filter(|&&s| r.try_segment(s).is_some_and(|s| s.alive)).count() == 1;
        for n in nodes {
            let at = roads.node(n).pos;
            if !ends(roads, n) || !self.open_water(at) || self.roads.node_near(at, 1.0).is_some_and(|o| ends(&self.roads, o)) {
                continue;
            }
            let what = roads.node(n).segments.iter().find_map(|&s| roads.try_segment(s).filter(|s| s.alive)).map_or("a road", |s| match s.kind {
                RoadKind::Rail => "a railway",
                RoadKind::Path => "a path",
                RoadKind::Street => "a road",
            });
            return Some((format!("{what} cannot end over the water: the end at ({:.0}, {:.0}) would hang there; bring it to land or join it to another way", at.x, at.y), at));
        }
        None
    }

    /// Why a tunnel of one of the ways `ours` takes cannot be built: a piece
    /// of it crosses water without being deep enough for a tunnel there (it
    /// came up as a bridge in the open water). One that does so already, in
    /// an old save, stays.
    pub(in crate::world) fn tunnel_refusal(&self, roads: &RoadNetwork, ours: impl Fn(Option<u64>) -> bool) -> Option<(String, Vec2)> {
        let breaks_out = |r: &RoadNetwork, s: &crate::roads::Segment| s.bridge && !s.viaduct && r.node(s.a).level.min(r.node(s.b).level) < -0.5;
        let reach = Vec2::splat(SAME_WAY);
        for (id, s) in roads.alive_segments().filter(|(_, s)| breaks_out(roads, s) && ours(s.way)) {
            let (a, b) = (roads.node(s.a), roads.node(s.b));
            let (p, q) = roads.segment_points(id);
            let at = p.lerp(q, 0.5);
            let stands = |o: SegmentId| {
                let (p, q) = self.roads.segment_points(o);
                breaks_out(&self.roads, self.roads.segment(o)) && self.roads.segment(o).kind == s.kind && crate::geom::project_on_segment(at, p, q).1.distance(at) < SAME_WAY
            };
            if self.roads.segments_in_box(at - reach, at + reach).any(stands) {
                continue;
            }
            let up = if a.level >= b.level { a } else { b };
            let depth = if up.level < -0.05 { format!("only {:.1} m down", -up.level) } else { "up at the ground".to_string() };
            let why = format!(
                "the tunnel is {depth} at ({:.0}, {:.0}), beside the water: it would break out of the water there. Keep it {:.0} m down or more until it is ashore ({:.0} m does), then climb on the land",
                up.pos.x, up.pos.y, -TUNNEL_LEVEL, -crate::roads::TUNNEL_DEPTH
            );
            return Some((why, up.pos));
        }
        None
    }

    /// Where a tunnel along `points` lies so shallow that its tube would
    /// stand clear of the bed, in the water ships sail in.
    pub(in crate::world) fn tube_warning(&self, points: &[Vec2], levels: &[f32]) -> Option<String> {
        let land = &self.landscape;
        if land.is_flat() || crate::plan::line_fault(points).is_some() {
            return None;
        }
        let mut worst: Option<(f32, Vec2)> = None;
        for_samples(points, levels, |p, level, _| {
            if level <= TUNNEL_LEVEL && land.is_water(p) {
                let over = crate::landscape::BANK_HEIGHT + level + TUBE - land.height(p);
                if over > 1.0 && worst.is_none_or(|w| over > w.0) {
                    worst = Some((over, p));
                }
            }
        });
        worst.map(|(over, p)| format!("the tunnel's tube would stand {over:.0} m clear of the bed at ({:.0}, {:.0}): lay it {over:.0} m lower there", p.x, p.y))
    }

    /// Why the bridges of a planned way cannot be built: none is picked, or
    /// the one picked cannot carry it. `crossings`: the way's (`to_bridge`).
    pub(in crate::world) fn bridge_refusal(crossings: &[Crossing], picked: Option<BridgeKind>) -> Option<(String, Vec2)> {
        let c = crossings.iter().max_by(|a, b| a.len.total_cmp(&b.len))?;
        let place = format!("{:.0} m of water at ({:.0}, {:.0})", c.len, c.middle.x, c.middle.y);
        let Some(kind) = picked else {
            let offers: Vec<String> = bridges::offers_over(crossings).iter().filter(|o| o.unfit.is_none()).map(|o| format!("{} {}", o.kind.label(), crate::fmt::dollars(o.price.into()))).collect();
            return Some((format!("it crosses {place}: pick its bridge first ({}), or go under in a tunnel", offers.join("; ")), c.middle));
        };
        let why = c.layout(kind).err()?;
        Some((format!("{} does not fit the {place}: {why}", kind.noun()), c.middle))
    }

    /// Why works that leave the bridges as `spans` spoil one that stands
    /// and that they do not change themselves (`ours`): a way now joins it
    /// over the water or passes over it, and it would lose its frame, or
    /// its deck would come down on the ships it was built high for.
    pub(in crate::world) fn spoiled_bridge(&self, spans: &[BridgeSpan], ours: impl Fn(Option<u64>) -> bool) -> Option<(String, Vec2)> {
        self.bridges.spans.iter().filter(|b| b.stands_high() && !ours(b.way)).find_map(|b| {
            let now = as_left(b, spans)?;
            if now.kind == b.kind && !comes_down(b, now) {
                return None;
            }
            let c = &now.crossing;
            let place = |at: Vec2| format!("{} over the water at ({:.0}, {:.0})", b.kind.noun(), at.x, at.y);
            let drop = format!("its deck stands {:.0} m over the water and would come down to {:.0} m", b.top() - WATER_LEVEL, now.top() - WATER_LEVEL);
            let (why, at) = match (c.joined, c.headroom) {
                (Some(at), _) if b.kind.simple() => (format!("nothing can join {}: {drop}; join it on the bank", place(at)), at),
                (Some(at), _) => (format!("nothing can join {}: its frame carries that deck alone; join it on the bank", place(at)), at),
                (None, Some((_, at))) if !c.on_deck => (format!("nothing can pass so low over {}: {}", place(at), if now.kind == b.kind { drop } else { "its frame stands in the way".into() }), at),
                _ => (format!("no other bridge can start where {} starts: {drop}; start it farther along the bank", place(b.crossing.middle)), b.crossing.middle),
            };
            Some((why, at))
        })
    }

    /// `spoiled_bridge` for a way just laid for a preview, as way `new`.
    pub(in crate::world) fn spoils_standing(&self, laid: &LaidPreview, new: GestureId) -> Option<(String, Vec2)> {
        let high: std::collections::BTreeSet<Option<u64>> = self.bridges.spans.iter().filter(|b| b.stands_high()).map(|b| b.way).collect();
        if high.is_empty() {
            return None;
        }
        let roads = &laid.roads;
        let pieces: Vec<SegmentId> = laid.ways.iter().flat_map(|w| w.pieces.iter().copied()).collect();
        // The city's own nodes keep their numbers and their heights.
        let z = |n: NodeId| self.road_z.get(n.0 as usize).copied().unwrap_or_else(|| self.planned_deck(roads, n));
        let spans = bridges::spans_of(&self.landscape, roads, |b| self.kind_of_span(b), |w| high.contains(&w), z, &roads.grade_crossings_near(&pieces));
        self.spoiled_bridge(&spans, |w| w == Some(new.0))
    }

    /// What works that leave the bridges as `spans` do to a deck's height,
    /// in words: one laid level because it meets another bridge, one that
    /// rises because it no longer does.
    pub(in crate::world) fn bridge_notes(&self, spans: &[BridgeSpan]) -> Vec<String> {
        let place = |b: &BridgeSpan| format!("The {} at ({:.0}, {:.0})", b.kind.noun().trim_start_matches("a "), b.crossing.middle.x, b.crossing.middle.y);
        let deck = |b: &BridgeSpan| b.top() - WATER_LEVEL;
        let level = spans.iter().filter(|now| {
            let alone = Crossing { joined: None, on_deck: false, ..now.crossing };
            now.crossing.meets() && alone.fitted(now.kind).1.crest > DECK_MOVES && !self.bridges.spans.iter().any(|b| b.kind == now.kind && b.crossing.meets() && runs_through(b, now.crossing.middle))
        });
        let rises = self.bridges.spans.iter().filter_map(|b| as_left(b, spans).filter(|now| comes_down(now, b)).map(|now| (b, now)));
        level
            .map(|b| format!("{} is laid level, {:.0} m over the water, as its deck meets another bridge's: only small boats have room under it", place(b), deck(b)))
            .chain(rises.map(|(b, now)| format!("{} rises from {:.0} to {:.0} m over the water, as nothing holds its deck down any more", place(b), deck(b), deck(now))))
            .collect()
    }

    // ── what it costs ───────────────────────────────────────────────────────

    /// What one way costs to build along its line, its bridges over water
    /// apart: by the meter on the ground, in a tunnel or on a deck, and by
    /// what it digs out and fills in. Where one of `old` already runs (the
    /// ways it replaces), only what it costs more than that. Past the
    /// city's land a way runs on at elsewhere's expense.
    fn way_cost(&self, (points, levels, spec): &WayLine, old: &[WayLine]) -> WorksCost {
        let land = &self.landscape;
        let mut out = WorksCost::default();
        // (A line off the map is refused, not measured.)
        if crate::plan::line_fault(points).is_some() {
            return out;
        }
        // Earthworks leg by leg: half the worst cut or fill of each.
        let lv = |i: usize| levels.get(i).copied().unwrap_or(0.0);
        let ground = |p: Vec2| land.height(p).max(crate::landscape::BANK_HEIGHT);
        let earth: Vec<f32> = points
            .windows(2)
            .enumerate()
            .map(|(i, w)| if land.is_flat() || lv(i) != 0.0 || lv(i + 1) != 0.0 { 0.0 } else { self.leg_earthwork(w[0], w[1], ground(w[0]), ground(w[1]), *spec).abs() * 0.5 })
            .collect();
        for_samples(points, levels, |p, level, (leg, len)| {
            let wet = land.is_water(p);
            if (wet && level > TUNNEL_LEVEL) || !land.owns(p) {
                return;
            }
            let was = old
                .iter()
                .filter(|(pts, lv, _)| near_line(pts, lv, p).is_some_and(|(d, l)| d < SAME_WAY && (l - level).abs() < SAME_WAY))
                .map(|(_, _, s)| rate(*s, level, wet, earth[leg]).1)
                .fold(0.0, f32::max);
            let (part, price) = rate(*spec, level, wet, earth[leg]);
            let price = (price - was).max(0.0) * len;
            match part {
                Part::Surface => out.surface += price,
                Part::Viaduct => out.viaducts += price,
                Part::Tunnel => out.tunnels += price,
            }
        });
        out
    }

    /// What a way's bridges cost: one that stands already, as wide, is paid
    /// for; any other costs what it was offered for.
    fn spans_cost(&self, spans: &[&BridgeSpan]) -> f32 {
        let new = |s: &&&BridgeSpan| !self.bridge_standing(s).is_some_and(|b| b.kind == s.kind && b.hw > s.crossing.hw - 0.1);
        spans.iter().filter(new).map(|s| s.crossing.price(s.kind, &s.layout)).sum()
    }

    /// What a way laid along `line` costs to build with its bridges
    /// (`spans`), beside the ways it takes the place of.
    pub(in crate::world) fn road_works_cost(&self, line: &WayLine, spans: &[&BridgeSpan], old: &[WayLine]) -> WorksCost {
        let mut out = self.way_cost(line, old);
        out.bridges = self.spans_cost(spans);
        out
    }

    /// Pay for road works out of the treasury, each part under its name.
    pub(in crate::world) fn pay_road_works(&mut self, cost: &WorksCost) {
        for (part, amount) in cost.parts() {
            self.economy.debit_item(Flow::Construction, amount, Item::Named(part.into()));
        }
    }

    // ── what passes under ───────────────────────────────────────────────────

    /// [sc-cross] The first road bridge over the water that `hull` cannot
    /// pass under on `path`: the bridge's segment and the room under its
    /// deck there, over the whole width of the hull. None when it clears
    /// them all (or there are none).
    pub fn low_bridge_on(&self, path: &[Vec2], hull: HullNeeds) -> Option<(SegmentId, f32)> {
        if path.len() < 2 {
            return None;
        }
        let (lo, hi) = path.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        for (id, s) in self.roads.alive_segments().filter(|(_, s)| s.bridge) {
            let (a, b) = self.roads.segment_points(id);
            if a.max(b).cmplt(lo - Vec2::splat(20.0)).any() || a.min(b).cmpgt(hi + Vec2::splat(20.0)).any() {
                continue;
            }
            // The deck is its width across: the path's crossing of either
            // edge or the centerline counts.
            let side = (b - a).perp().normalize_or_zero() * s.half_width();
            for w in path.windows(2) {
                for off in [Vec2::ZERO, side, -side] {
                    let Some((t, _)) = crate::geom::segment_intersection_closed(a + off, b + off, w[0], w[1], 0.0) else { continue };
                    if !self.landscape.is_water(w[0].lerp(w[1], 0.5)) && !self.landscape.is_water(a.lerp(b, t)) {
                        continue;
                    }
                    let room = self.room_under(id, t, hull.beam);
                    if room < hull.air {
                        return Some((id, room));
                    }
                }
            }
        }
        None
    }

    /// Room over the water under the bridge piece `id`, `t` along it, for a
    /// hull `beam` meters wide.
    fn room_under(&self, id: SegmentId, t: f32, beam: f32) -> f32 {
        let (a, b) = self.roads.segment_points(id);
        let Some(span) = self.bridges.spans.iter().find(|b| b.pieces.iter().any(|q| q.0 == id)) else {
            return self.road_height(id, t) - BRIDGE_DECK_DEPTH - WATER_LEVEL;
        };
        bridges::across(crate::plan::arc_of(&span.line, a.lerp(b, t)), beam, span.len()).map(|s| self.span_room(span, s)).fold(f32::INFINITY, f32::min)
    }

    /// Room over the water under a bridge, `s` meters along it.
    pub(in crate::world) fn span_room(&self, b: &BridgeSpan, s: f32) -> f32 {
        b.deck(s, &self.roads, &self.road_z, &self.road_inner) - b.depth_at(s) - WATER_LEVEL
    }
}

/// A deck that ends up this much higher or lower has moved, meters.
const DECK_MOVES: f32 = 0.5;

/// Does `b` run through `p`?
fn runs_through(b: &BridgeSpan, p: Vec2) -> bool {
    crate::geom::distance_to_polyline(p, &b.line) < SAME_WAY
}

/// What works leave of the bridge `b`: of `spans`, the one where it stands
/// (its way may go by another number since).
fn as_left<'a>(b: &BridgeSpan, spans: &'a [BridgeSpan]) -> Option<&'a BridgeSpan> {
    let at = b.crossing.middle;
    spans.iter().filter(|s| s.crossing.way == b.crossing.way && runs_through(s, at)).min_by(|x, y| x.crossing.middle.distance(at).total_cmp(&y.crossing.middle.distance(at)))
}

/// Does the deck of `b` lose its climb, and come down, where it ends up as
/// `now`? (A bank graded a little higher takes from the climb alone.)
fn comes_down(b: &BridgeSpan, now: &BridgeSpan) -> bool {
    now.layout.crest < b.layout.crest - DECK_MOVES && now.top() < b.top() - DECK_MOVES
}

/// Where on a way a sample's price goes.
enum Part {
    Surface,
    Viaduct,
    Tunnel,
}

/// The price of a meter of way of `spec` at `level` (not on a bridge over
/// water), `earth` meters of ground dug or filled under it at grade.
fn rate(spec: WaySpec, level: f32, wet: bool, earth: f32) -> (Part, f32) {
    let w = spec.widths();
    if level <= TUNNEL_LEVEL {
        (Part::Tunnel, bridges::tunnel_price(spec, -level, wet))
    } else if level >= VIADUCT_LEVEL {
        (Part::Viaduct, w.deck * 2.0 * bridges::VIADUCT_COST * (1.0 + level / 20.0))
    } else {
        let deep = earth.max(level.abs());
        (Part::Surface, bridges::surface_price(spec) + deep * (w.carriageway * 2.0 + deep * 1.5) * bridges::EARTH_COST)
    }
}

/// `f` at the middle of every `COST_STEP` or so of a line: the place, the
/// level there, and the leg it is on with the meters it stands for.
fn for_samples(points: &[Vec2], levels: &[f32], mut f: impl FnMut(Vec2, f32, (usize, f32))) {
    let lv = |i: usize| levels.get(i).copied().unwrap_or(0.0);
    for (i, w) in points.windows(2).enumerate() {
        let len = w[0].distance(w[1]);
        let n = (len / COST_STEP).ceil().max(1.0) as usize;
        for k in 0..n {
            let t = (k as f32 + 0.5) / n as f32;
            f(w[0].lerp(w[1], t), lv(i) + (lv(i + 1) - lv(i)) * t, (i, len / n as f32));
        }
    }
}

/// The point of a line nearest `p`: how far it is, and the line's level there.
fn near_line(points: &[Vec2], levels: &[f32], p: Vec2) -> Option<(f32, f32)> {
    let lv = |i: usize| levels.get(i).copied().unwrap_or(0.0);
    points
        .windows(2)
        .enumerate()
        .map(|(i, w)| {
            let (t, q) = crate::geom::project_on_segment(p, w[0], w[1]);
            (q.distance(p), lv(i) + (lv(i + 1) - lv(i)) * t)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}
