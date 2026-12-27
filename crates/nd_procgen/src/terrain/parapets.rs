//! [r45-crowd] Where the parapets of the raised ways stand: along the edges of
//! each deck, but not on another way's deck where that joins it, nor on a
//! footbridge or in its stairs, which stand on a raised street's sidewalk.
//! (They ran on across the mouth of every way that joined, and through the
//! lower steps of the stairs around a bend.)

use super::*;
use glam::Vec3;
use nd_sim::geom;
use nd_sim::walk::{StairKind, SPIRAL_OUTER, SWITCHBACK_FLIGHT};

/// A floor this much lower than the way's own, or this much higher (a parapet
/// is 1.05 m, and the floor has its thickness), is another story, meters.
const A_DROP: f32 = 0.9;
const A_STORY: f32 = 1.5;
/// How finely the end of a parapet is found, meters.
const PIECE: f32 = 0.3;
/// It ends this far from a footbridge and its stairs (half its own width, and
/// half a piece), meters.
const CLEAR: f32 = 0.35;

/// The stretches of a deck's edge between two points where its parapet
/// stands, as shares of the way.
pub(crate) type Stands<'a> = &'a dyn Fn(Vec3, Vec3) -> Vec<(f32, f32)>;

/// All the way.
pub(crate) fn unbroken(_: Vec3, _: Vec3) -> Vec<(f32, f32)> {
    vec![(0.0, 1.0)]
}

/// A run of raised footpath drawn as one deck.
pub(super) struct Run {
    pub(super) pts: Vec<Vec2>,
    /// The way's height at each point.
    pub(super) zs: Vec<f32>,
    pub(super) closed: bool,
    /// Half the deck's width.
    pub(super) hw: f32,
    /// A piece too short to break the run it lies in.
    pub(super) stub: bool,
    /// Its columns, where none were placed for it (`World::pillars`).
    pub(super) columns: Vec<Column>,
}

/// A piece of floor: its ground plan, and the line it goes up along.
#[derive(Clone, Debug)]
struct Floor {
    plan: Vec<Vec2>,
    from: (Vec2, f32),
    to: (Vec2, f32),
    /// Which run it belongs to, or [`BRIDGE`] or [`STREET`].
    run: usize,
}

/// A footbridge's floor, or its stairs'.
const BRIDGE: usize = usize::MAX;
/// A raised street's. (What stands on another street's deck is looked at where
/// they are drawn: `street::deck::open_spans`.)
pub(crate) const STREET: usize = usize::MAX - 1;

/// Every floor a parapet may not stand on.
pub struct Floors {
    floors: Vec<Floor>,
    grid: geom::Grid,
}

impl Floors {
    /// What stands on or beside the decks of `world`'s raised streets. None: no
    /// street of it is raised.
    pub fn around_streets(world: &World) -> Option<Self> {
        let raised = world.roads.alive_segments().any(|(_, s)| s.viaduct && s.kind != nd_sim::roads::RoadKind::Path);
        raised.then(|| Self::of(world, &super::works::path_runs(world)))
    }

    pub(super) fn of(world: &World, runs: &[Run]) -> Self {
        let mut floors = Vec::new();
        for (s, seg) in world.roads.alive_segments().filter(|(_, s)| s.viaduct && !s.tunnel && s.kind != nd_sim::roads::RoadKind::Path) {
            let (a, b) = world.roads.segment_points(s);
            let inner = world.road_inner.get(s.0 as usize).into_iter().flatten().map(|i| i.0);
            let shares: Vec<f32> = std::iter::once(0.0).chain(inner).chain([1.0]).collect();
            let aside = (b - a).normalize_or_zero().perp() * seg.widths().deck;
            for t in shares.windows(2) {
                let [p, q] = [t[0], t[1]].map(|t| (a.lerp(b, t), world.road_height(s, t)));
                floors.push(Floor { plan: vec![p.0 - aside, q.0 - aside, q.0 + aside, p.0 + aside], from: p, to: q, run: STREET });
            }
        }
        for (run, r) in runs.iter().enumerate().filter(|(_, r)| !r.stub) {
            let (mut line, mut zs) = (r.pts.clone(), r.zs.clone());
            if r.closed {
                line.push(line[0]);
                zs.push(zs[0]);
            }
            let (left, right) = (geom::offset_polyline(&line, -r.hw), geom::offset_polyline(&line, r.hw));
            for i in 1..line.len() {
                floors.push(Floor { plan: vec![left[i - 1], left[i], right[i], right[i - 1]], from: (line[i - 1], zs[i - 1]), to: (line[i], zs[i]), run });
            }
        }
        let (walk, run) = (&world.walk, BRIDGE);
        for plan in walk.deck_plans() {
            let z = walk.floors.deck(plan.at);
            floors.extend(plan.legs().into_iter().map(|q| Floor { plan: q.to_vec(), from: (q[0], z), to: (q[1], z), run }));
        }
        for (k, fb) in walk.footbridges.iter().enumerate() {
            for i in (0..2).filter(|i| !fb.joined[*i]) {
                let (st, top, foot, gz) = (&fb.stairs[i], fb.top[i], fb.foot[i], walk.floors.foot(k, i));
                if st.kind == StairKind::Spiral {
                    // (Its cage is all the parapet there is room for.)
                    let around = (0..12).map(|n| st.center + Vec2::from_angle(n as f32 * std::f32::consts::TAU / 12.0) * SPIRAL_OUTER).collect();
                    floors.push(Floor { plan: around, from: (st.center, gz), to: (foot, gz), run });
                }
                let half = if st.kind == StairKind::Switchback { SWITCHBACK_FLIGHT } else { fb.width } * 0.5;
                for f in st.flights(top, foot, walk.floors.deck(top), gz) {
                    let aside = (f.b - f.a).normalize_or_zero().perp() * half;
                    floors.push(Floor { plan: vec![f.a - aside, f.b - aside, f.b + aside, f.a + aside], from: (f.a, f.za), to: (f.b, f.zb), run });
                }
            }
        }
        let grid = geom::Grid::new(16.0, floors.iter().map(|f| geom::bounds(&f.plan)));
        Self { floors, grid }
    }

    /// The floors with a corner between `lo` and `hi`, as numbers: while they
    /// are the same the parapets there are too.
    pub(crate) fn within(&self, lo: Vec2, hi: Vec2) -> impl Iterator<Item = f32> + '_ {
        let there = self.grid.in_box(lo, hi).into_iter().map(|k| &self.floors[k as usize]).filter(|f| f.run != STREET);
        there.flat_map(|f| f.plan.iter().flat_map(|p| [p.x, p.y]).chain([f.from.1, f.to.1]))
    }

    /// The stretches of run `run`'s (or a [`STREET`]'s) edge from `a` to `b`
    /// where its parapet stands (`Stands`).
    pub(crate) fn stands(&self, run: usize, a: Vec3, b: Vec3) -> Vec<(f32, f32)> {
        let flat = |v: Vec3| Vec2::new(v.x, v.z);
        let (p, q) = (flat(a), flat(b));
        let around = Vec2::splat(CLEAR);
        let there: Vec<&Floor> = self.grid.in_box(p.min(q) - around, p.max(q) + around).into_iter().map(|k| &self.floors[k as usize]).filter(|f| f.run != run).collect();
        if there.is_empty() {
            return unbroken(a, b);
        }
        let on_one = |v: Vec3| {
            there.iter().any(|f| {
                let t = geom::project_on_segment(flat(v), f.from.0, f.to.0).0;
                let near = || f.run == BRIDGE && geom::distance_to_outline(flat(v), &f.plan) < CLEAR;
                (-A_DROP..A_STORY).contains(&(f.from.1 + (f.to.1 - f.from.1) * t - v.y)) && (geom::point_in_polygon(flat(v), &f.plan) || near())
            })
        };
        let n = (a.distance(b) / PIECE).ceil().max(1.0) as usize;
        let share = |k: usize| k as f32 / n as f32;
        let (mut out, mut from) = (Vec::new(), None);
        for k in 0..=n {
            let stands = k < n && !on_one(a.lerp(b, (k as f32 + 0.5) / n as f32));
            match from {
                None if stands => from = Some(k),
                Some(s) if !stands => {
                    out.push((share(s), share(k)));
                    from = None;
                }
                _ => {}
            }
        }
        out
    }
}
