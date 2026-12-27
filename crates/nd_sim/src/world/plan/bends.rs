//! [r46-bends] Roads around their corners in the plan. The curve itself is
//! `roads/bends.rs`; here is what a road meets: which of its points lie on another road
//! and stay there, which way the road runs that it goes on from at its end, and the
//! corners the Edit tool takes hold of. A road drawn and a road changed by hand are laid
//! by the one rule (`World::around_corners`), so neither has a turn it cannot make.

use super::*;
use super::joints::{leg_near, level_on_leg};
use crate::roads::{arcs, around_corners, corners_again, drivable, ends_too_near, turn, Curved, Drawn, TooSharp, WaySpec, END_SNAP_RADIUS, GRADE_SEPARATION, STREET_CORNER};

/// A point this near to a road's line is on it, m.
const ON: f32 = 1.0;

/// How a street of the plan is at a place.
#[derive(Clone, Copy, PartialEq)]
enum Meets {
    /// It runs through it, or around it (a roundabout).
    Through,
    /// It ends there, and comes to it this way.
    End(GestureId, Vec2),
}

fn meets(id: GestureId, g: &Gesture, p: Vec2, level: f32) -> Option<Meets> {
    let same = |l: f32| (l - level).abs() < GRADE_SEPARATION;
    let points = match g {
        Gesture::Roundabout { center, radius, level, .. } => return ((center.distance(p) - radius).abs() < ON && same(*level)).then_some(Meets::Through),
        Gesture::Road { points, kind: RoadKind::Street, .. } => points,
        _ => return None,
    };
    let (lo, hi) = crate::geom::bounds(points);
    if p.x < lo.x - 40.0 || p.y < lo.y - 40.0 || p.x > hi.x + 40.0 || p.y > hi.y + 40.0 {
        return None;
    }
    leg_near(g, p).filter(|(leg, off)| *off < ON && same(level_on_leg(g, *leg, p)))?;
    let line = g.road_polyline();
    let last = line.len() - 1;
    let ends = [(line[1], line[0]), (line[last - 1], line[last])].map(|(from, to)| (to.distance(p) < ON).then(|| (to - from).normalize_or_zero()));
    Some(match ends {
        [Some(comes), None] | [None, Some(comes)] => Meets::End(id, comes),
        _ => Meets::Through,
    })
}

impl World {
    /// The road along `points` (a curve through them, or straight from one to the next) as
    /// it is laid into `plan`, and whether it is still a curve: one that would turn too
    /// sharply is laid around its corners like a straight one. `joined`: the points put on
    /// a road. `moved`: the roads changed together with this one, `me`.
    pub(in crate::world) fn around_corners(&self, plan: &Plan, me: Option<GestureId>, road: Drawn, curved: bool, spec: WaySpec, moved: &[GestureId]) -> (Curved, bool) {
        let (points, n) = (road.points, road.points.len());
        let curved = curved && n >= 3;
        if spec.kind != RoadKind::Street || n < 2 {
            return (around_corners(&road, spec), curved);
        }
        let there = |i: usize| -> Vec<Meets> {
            let level = road.levels.get(i).copied().unwrap_or(0.0);
            plan.gestures.iter().filter(|(id, _)| Some(**id) != me).filter_map(|(id, g)| meets(*id, g, points[i], level)).collect()
        };
        let joined: Vec<bool> = (0..n).map(|i| road.joined.get(i).copied().unwrap_or(false) || !there(i).is_empty()).collect();
        // An end put down beside the road's own start is on it, as it would be on another
        // road: the road is a loop.
        let level = |i: usize| road.levels.get(i).copied().unwrap_or(0.0);
        let mut points = points.to_vec();
        if n > 3 && !joined[0] && !joined[n - 1] && points[0].distance(points[n - 1]) < END_SNAP_RADIUS && (level(0) - level(n - 1)).abs() < GRADE_SEPARATION {
            points[n - 1] = points[0];
        }
        let points = &points[..];
        // The one street that ends where this one does comes this way, unless the two meet
        // at a street corner there. Of two changed together, each turns half as far.
        let goes_on = |i: usize, mine: Vec2| -> Option<Vec2> {
            let [Meets::End(id, comes)] = there(i)[..] else { return None };
            if STREET_CORNER.contains(&turn(comes, mine).abs()) {
                return None;
            }
            let half = (comes + mine).try_normalize().unwrap_or(if me < Some(id) { mine.perp() } else { -mine.perp() });
            Some(if moved.contains(&id) { half } else { comes })
        };
        let leg = |a: usize, b: usize| (points[b] - points[a]).normalize_or_zero();
        let heading = [goes_on(0, leg(0, 1)), goes_on(n - 1, leg(n - 1, n - 2)).map(|v| -v)];
        if curved {
            let line = crate::plan::sample_curve(points);
            let last = line.len() - 1;
            let ends = [(heading[0], line[1] - line[0]), (heading[1].map(|v| -v), line[last - 1] - line[last])];
            let on = ends.iter().all(|(comes, mine)| comes.is_none_or(|c| turn(c, *mine).abs() <= *STREET_CORNER.end()));
            let clear = joined[0] || joined[n - 1] || ends_too_near(points, road.levels, spec).is_none();
            if on && clear && drivable(&line, &crate::plan::sample_curve_levels(points, road.levels), spec) {
                return (Curved { points: points.to_vec(), levels: road.levels.to_vec(), too_sharp: None }, true);
            }
        }
        (around_corners(&Drawn { points, joined: &joined, heading, ..road }, spec), false)
    }

    /// Is there a street of the plan at `p`, on the ground?
    pub(in crate::world) fn on_a_street(&self, p: Vec2) -> bool {
        self.effective_plan().gestures.iter().any(|(id, g)| meets(*id, g, p, 0.0).is_some())
    }

    /// Roads changed by hand (a point moved, put in or taken out, a curve made straight)
    /// as they are laid, or where one of them would turn too sharply. One that was as
    /// sharp before is let be.
    pub fn reshaped(&self, changes: Vec<(GestureId, Gesture)>) -> Result<Vec<(GestureId, Gesture)>, TooSharp> {
        let now = self.effective_plan();
        let mut plan = now.clone();
        plan.gestures.extend(changes.iter().cloned());
        let moved: Vec<GestureId> = changes.iter().map(|c| c.0).collect();
        let laid = |plan: &Plan, id: GestureId, g: &Gesture| -> Result<Gesture, TooSharp> {
            let mut g = g.clone();
            if let Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, car_only } = &mut g {
                let spec = WaySpec::new(*kind, *lanes_fwd, *lanes_bwd, *car_only);
                let (road, curve) = self.around_corners(plan, Some(id), Drawn { points, levels: elevation, ..Default::default() }, *curved, spec, &moved);
                if let Some(why) = road.too_sharp {
                    return Err(why);
                }
                (*points, *elevation, *curved) = (road.points, road.levels, curve);
            }
            Ok(g)
        };
        let as_before = |id: GestureId| now.gestures.get(&id).is_some_and(|old| laid(now, id, old).is_err());
        changes.into_iter().map(|(id, g)| match laid(&plan, id, &g) {
            Ok(g) => Ok((id, g)),
            Err(_) if as_before(id) => Ok((id, g)),
            Err(why) => Err(why),
        }).collect()
    }

    /// Road `id` changed by hand to `g` (`reshaped`), one step to undo.
    pub fn change_road(&mut self, id: GestureId, g: Gesture) -> Result<(), TooSharp> {
        let changes = self.reshaped(vec![(id, g)])?;
        self.set_gestures(changes, true);
        Ok(())
    }

    /// What the Edit tool holds of the junction (or the lone point) `joint`.
    pub fn hold(&self, joint: &Joint) -> Held {
        let (roads, points) = joint.handles(self.effective_plan());
        let mut held = self.hold_points(roads, points, joint.is_junction());
        if let Some((id, i)) = held.points.first().filter(|_| !joint.is_junction()) {
            held.corner = held.roads[id].points()[*i] - joint.at;
        }
        held
    }

    /// `points` of `roads`, taken hold of. The curves there and beside them are the corners
    /// they go around again; but a point that is to `stay` where it is, at a junction or
    /// just put in, is none itself.
    pub fn hold_points(&self, mut roads: BTreeMap<GestureId, Gesture>, mut points: Vec<(GestureId, usize)>, stay: bool) -> Held {
        let plan = self.effective_plan();
        for (id, g) in &mut roads {
            let Gesture::Road { points: line, elevation, curved: false, kind: RoadKind::Street, .. } = g else { continue };
            let at: Vec<usize> = points.iter().filter(|p| p.0 == *id).map(|p| p.1).collect();
            let level = |i: usize| elevation.get(i).copied().unwrap_or(0.0);
            let there = |i: usize| plan.gestures.iter().any(|(o, g)| o != id && meets(*o, g, line[i], level(i)).is_some());
            let joined: Vec<bool> = (0..line.len()).map(|i| stay && at.contains(&i) || there(i)).collect();
            let (corners, levels, now) = corners_again(line, elevation, &joined, &at);
            points.iter_mut().filter(|p| p.0 == *id).for_each(|p| p.1 = now[p.1]);
            (*line, *elevation) = (corners, levels);
        }
        Held { roads, points, corner: Vec2::ZERO }
    }
}

impl Gesture {
    /// For each of its points the one a player takes hold of there: itself, or for a curve
    /// around a corner the one in its middle, which is as high as the corner.
    pub fn grips(&self) -> Vec<usize> {
        let mut grips: Vec<usize> = (0..self.points().len()).collect();
        if let Gesture::Road { points, curved: false, kind: RoadKind::Street, .. } = self {
            let last = points.len() - 1;
            for (a, b) in arcs(points, &[]) {
                (a..=b).filter(|i| *i != 0 && *i != last).for_each(|i| grips[i] = (a + b) / 2);
            }
        }
        grips
    }
}

/// What the Edit tool has taken hold of: the roads at a junction or a point, and the points
/// of theirs that are held (`World::hold`). What is done with them is laid by
/// `World::reshaped`.
#[derive(Clone, Debug, Default)]
pub struct Held {
    /// With a point put into each road that runs through the junction.
    pub roads: BTreeMap<GestureId, Gesture>,
    pub points: Vec<(GestureId, usize)>,
    /// From the place on a curve taken hold of to the corner the curve goes around.
    corner: Vec2,
}

impl Held {
    fn with(&self, change: impl Fn(&mut Gesture, usize)) -> Vec<(GestureId, Gesture)> {
        let mut roads = self.roads.clone();
        for (id, i) in &self.points {
            roads.get_mut(id).into_iter().for_each(|g| change(g, *i));
        }
        roads.into_iter().collect()
    }

    /// The roads with it moved to `to`: all of a junction's keep meeting there.
    pub fn moved(&self, to: Vec2) -> Vec<(GestureId, Gesture)> {
        self.with(|g, i| { g.move_point(i, to + self.corner); })
    }

    /// The roads with it at `level` above the ground. Each is graded between its own points,
    /// so only the legs beside it change.
    pub fn leveled(&self, level: f32) -> Vec<(GestureId, Gesture)> {
        self.with(|g, i| super::joints::set_point_level(g, i, level))
    }
}
