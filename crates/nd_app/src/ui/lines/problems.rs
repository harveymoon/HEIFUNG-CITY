//! [lines] What is wrong with a bus line, for the Lines window: shown on the
//! line's row (a red or amber mark) and spelled out while it is edited.
//!
//! The sim's own validation (`World::line_problems`, `transit::LineProblem`)
//! in the window's terms, cached per edit.

use nd_sim::{RouteId, World};

/// One problem.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub text: String,
    /// The leg it is about (stop `leg` to the next), if one.
    pub leg: Option<usize>,
    /// It keeps the line from running at all (else a warning).
    pub blocks: bool,
    /// [r42-transit] Nothing wrong, only how the line runs (its turn at the
    /// end, its hours): said plainly, no mark on the line.
    pub note: bool,
    /// [r25-buses] About the shape of the line's drive (a U-turn, a detour,
    /// the long way round): shown even when not editing, with a fly-to.
    pub route: bool,
    /// [r25-buses] Where to fly to: the U-turn, where the detour leaves the
    /// shortest way, or the stop the leg leaves.
    pub at: Option<nd_sim::Vec2>,
}

/// Everything keeping line `rid` from running as drawn, or worth a
/// warning: the sim's own `World::line_problems`.
pub fn bus_line(w: &World, rid: RouteId) -> Vec<Problem> {
    let stops = w.transit.routes.get(rid).map(|r| r.stops.as_slice()).unwrap_or(&[]);
    w.line_problems(rid)
        .into_iter()
        .map(|p| {
            let route = matches!(p, nd_sim::LineProblem::TurnsBack { .. } | nd_sim::LineProblem::Detour { .. } | nd_sim::LineProblem::LongWayRound { .. });
            let at = p.at().or_else(|| p.leg().and_then(|i| stops.get(i)).map(|s| s.pos));
            Problem { text: p.to_string(), leg: p.leg(), blocks: p.blocks(), note: p.is_note(), route, at }
        })
        .collect()
}

/// The problems of every line, worked out once per edit of the lines (the
/// depot checks route a bus), cached in egui's memory.
/// [r19-fix4] (NR2) Shared (`Arc`), not cloned out of egui's memory every
/// frame, and re-checked as the health is (`health::stale`: a game quarter
/// hour and 2 real seconds), not each quarter hour (17 times a second at
/// 1024x); the depots are counted at a refresh, not every frame (a depot
/// placed or bulldozed changes the building count, which refreshes at once).
pub fn cached(ctx: &bevy_egui::egui::Context, w: &World, generation: u64) -> std::sync::Arc<std::collections::HashMap<RouteId, Vec<Problem>>> {
    #[derive(Clone)]
    struct Cache {
        key: (u64, u64, usize, usize, bool),
        tick: u64,
        at: f64,
        problems: std::sync::Arc<std::collections::HashMap<RouteId, Vec<Problem>>>,
    }
    let id = bevy_egui::egui::Id::new("lines_problems");
    let now = ctx.input(|i| i.time);
    let service = nd_sim::transit::Transit::in_service(w.clock.minute_of_day() as u32);
    // Re-checked every game quarter hour too (buses out, depots full, a
    // timetable part changing: [r4-timetable]).
    let key = (generation, w.transit.version, w.transit.routes.len(), w.buildings.len(), service);
    if let Some(c) = ctx.data(|d| d.get_temp::<Cache>(id)).filter(|c| c.key == key && !super::health::stale(c.tick, c.at, w.clock.tick, now)) {
        return c.problems;
    }
    let problems: std::sync::Arc<std::collections::HashMap<RouteId, Vec<Problem>>> = std::sync::Arc::new(w.transit.routes.keys().map(|r| (r, bus_line(w, r))).collect());
    ctx.data_mut(|d| d.insert_temp(id, Cache { key, tick: w.clock.tick, at: now, problems: problems.clone() }));
    problems
}
