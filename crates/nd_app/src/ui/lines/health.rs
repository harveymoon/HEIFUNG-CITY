//! [r18-transit] A bus line's health in the Lines window: a badge on its
//! row (a bus every so many minutes, coloured good / fair / poor) and,
//! when the line is open, its figures and what would make it better. While
//! the line is edited the same block follows each click: the line-building
//! help (`nd_sim::world::line_health`).

use bevy_egui::egui::{self, Color32};
use nd_sim::world::line_health::{Grade, LineHealth};
use nd_sim::{RouteId, World};
use std::collections::HashMap;
use std::sync::Arc;

use crate::ui::theme::{AMBER, GOOD, IVORY, WARN};
use crate::ui::{hint, section};

/// The colour of a grade.
pub fn grade_color(g: Grade) -> Color32 {
    match g {
        Grade::Good => GOOD,
        Grade::Fair => AMBER,
        Grade::Poor => WARN,
    }
}

/// The row's badge: "every 22′" in the grade's colour.
pub fn badge(h: &LineHealth) -> (String, Color32) {
    let text = if h.headway_min.is_finite() && h.headway_min > 0.0 { format!("{:.0}′", h.headway_min) } else { "—".to_string() };
    (text, grade_color(h.grade))
}

/// One line for the row's tooltip.
pub fn summary(h: &LineHealth) -> String {
    let mut s = format!("{}: a bus every {} at the busiest hour, {:.0} min round.", h.grade.key(), if h.headway_min.is_finite() { format!("{:.0} min", h.headway_min) } else { "— (no buses)".into() }, h.round_trip_min);
    if let Some(first) = h.suggestions.first() {
        s.push_str(&format!(" Tip: {first}."));
    }
    s
}

/// Every line's health, worked out once per edit of the lines and, while
/// the clock runs, at most every `REFRESH_SECS` of real time (the timed
/// legs move), cached in egui's memory. [r19-ui2] (RA7) It used to redo
/// every line each 15 game minutes, many times a second at high speed, and
/// cloned the whole map out of egui's memory every frame: now the map is
/// shared (`Arc`) and the refresh goes by real time.
pub fn cached(ctx: &egui::Context, w: &World, generation: u64) -> Arc<HashMap<RouteId, LineHealth>> {
    #[derive(Clone)]
    struct Cache {
        key: (u64, u64, usize),
        tick: u64,
        at: f64,
        lines: Arc<HashMap<RouteId, LineHealth>>,
    }
    let id = egui::Id::new("lines_health");
    let now = ctx.input(|i| i.time);
    let key = (generation, w.transit.version, w.transit.routes.len());
    // [r19-fix4] (NR2) Refreshed only once both a game quarter hour and
    // `REFRESH_SECS` of real time have passed (the rarer of the two): RA7's
    // "tick moved and 2 s passed" redid every line each 2 s at 1x to 16x.
    if let Some(c) = ctx.data(|d| d.get_temp::<Cache>(id)).filter(|c| c.key == key && !stale(c.tick, c.at, w.clock.tick, now)) {
        return c.lines;
    }
    let lines: Arc<HashMap<RouteId, LineHealth>> = Arc::new(w.transit.routes.keys().filter_map(|r| w.line_health(r).map(|h| (r, h))).collect());
    ctx.data_mut(|d| d.insert_temp(id, Cache { key, tick: w.clock.tick, at: now, lines: lines.clone() }));
    lines
}

/// Real seconds between refreshes of the lines' health while the clock runs.
pub const REFRESH_SECS: f64 = 2.0;
/// [r19-fix4] (NR2) Game minutes between refreshes, at the least.
pub const REFRESH_TICKS: u64 = 15;

/// [r19-fix4] (NR2) A cache of the Lines window worked out at game tick
/// `tick` and real time `at` is due again at `now_tick` / `now`: once both
/// a game quarter hour (its 15-minute slot changed) and `REFRESH_SECS` of
/// real time have passed.
pub fn stale(tick: u64, at: f64, now_tick: u64, now: f64) -> bool {
    tick / REFRESH_TICKS != now_tick / REFRESH_TICKS && now - at >= REFRESH_SECS
}

/// The open line's health block.
pub fn show(ui: &mut egui::Ui, h: &LineHealth, editing: bool) {
    section(ui, if editing { "HOW THE LINE WILL RUN" } else { "LINE HEALTH" });
    let col = grade_color(h.grade);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(h.grade.key().to_uppercase()).color(col).strong());
        let every = if h.headway_min.is_finite() { format!("a bus every {:.0} min", h.headway_min) } else { "no buses".to_string() };
        ui.label(egui::RichText::new(format!("{:.0} min round{} · {} bus{} · {every}", h.round_trip_min, if h.timed { "" } else { " (estimated)" }, h.buses, if h.buses == 1 { "" } else { "es" })).small().color(IVORY));
    });
    if let Some(e) = h.end_to_end {
        let ratio = if e.drive_min > 0.0 { e.ride_min / e.drive_min } else { 1.0 };
        let c = if ratio > 3.0 { WARN } else if ratio > 2.0 { AMBER } else { IVORY };
        ui.label(egui::RichText::new(format!("End to end (stop {} to {}): {:.0} min on the bus, about {:.0} by car ({ratio:.1}×); plus a wait of about {:.0} min", e.from + 1, e.to + 1, e.ride_min, e.drive_min, h.wait_min.min(999.0))).small().color(c));
    }
    hint(
        ui,
        &format!(
            "{:.1} km round ({:.2}× stop to stop) · stops {:.0} m apart on average ({:.0}–{:.0}) · within a walk: {} residents, {} jobs · {} riders yesterday",
            h.length_m / 1000.0,
            if h.direct_m > 0.0 { h.length_m / h.direct_m } else { 1.0 },
            h.spacing_mean_m,
            h.spacing_min_m,
            h.spacing_max_m,
            h.homes,
            h.jobs,
            h.riders_yesterday
        ),
    );
    if !h.overlaps.is_empty() {
        let list: Vec<String> = h.overlaps.iter().take(3).map(|o| format!("{} {:.0}%", o.name, o.share * 100.0)).collect();
        hint(ui, &format!("Shares streets with: {}", list.join(", ")));
    }
    if h.suggestions.is_empty() {
        ui.label(egui::RichText::new("✔ nothing to improve").small().color(GOOD));
        return;
    }
    for s in h.suggestions.iter().take(if editing { 8 } else { 5 }) {
        ui.label(egui::RichText::new(format!("→ {s}")).small().color(AMBER));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r19-fix4] (NR2) The Lines window's caches refresh only once both a
    /// game quarter hour and 2 real seconds have passed.
    #[test]
    fn line_caches_refresh_on_the_rarer_of_game_and_real_time() {
        assert!(!stale(30, 0.0, 44, 100.0), "same quarter hour: kept however long");
        assert!(!stale(30, 0.0, 45, 1.9), "a new quarter hour within 2 s (64x and up): kept");
        assert!(stale(30, 0.0, 45, 2.0), "both: refreshed");
        assert!(stale(30, 0.0, 1000, 5.0));
    }
}
