//! The tools and their modes: which tool, how the Zone tool zones, the
//! Buses tool's mode, the depth layer, the Road tool's levels.

use bevy::prelude::*;
use nd_sim::{GestureId, Vec2 as SVec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Inspect,
    Road,
    Zone,
    Edit,
    Bulldoze,
    /// Placed specials by sub-category: power, services, transit, rail,
    /// attractions (`nd_sim::services::BuildCategory`).
    Buildings,
    Transit,
    Rail,
    /// [districts] Paint named districts and set their policies
    /// (`crate::district_tool`).
    District,
}

impl Tool {
    /// Toolbar order, which is also the digit hotkey order (1 to 9).
    pub const ALL: [Tool; 9] = [Tool::Inspect, Tool::Road, Tool::Zone, Tool::Edit, Tool::Bulldoze, Tool::Buildings, Tool::Transit, Tool::Rail, Tool::District];

    /// [r37-app] (audit 81) Every fact about a tool in one row: the name
    /// on its button, its API key and aliases, and its letter hotkey (the
    /// digit is its place in `ALL`). Edit has no letter: Q and E turn the
    /// camera.
    pub fn row(self) -> ToolRow {
        let r = |label, key, aliases, letter| ToolRow { label, key, aliases, letter };
        match self {
            Tool::Inspect => r("Inspect", "inspect", &[], Some(('I', KeyCode::KeyI))),
            Tool::Road => r("Road", "road", &[], Some(('R', KeyCode::KeyR))),
            Tool::Zone => r("Zone", "zone", &[], Some(('Z', KeyCode::KeyZ))),
            Tool::Edit => r("Edit", "edit", &[], None),
            Tool::Bulldoze => r("Bulldoze", "bulldoze", &[], Some(('B', KeyCode::KeyB))),
            Tool::Buildings => r("Buildings", "buildings", &["building", "power", "services"], Some(('N', KeyCode::KeyN))),
            Tool::Transit => r("Buses", "transit", &["bus", "buses"], Some(('T', KeyCode::KeyT))),
            Tool::Rail => r("Rail", "rail", &[], Some(('Y', KeyCode::KeyY))),
            Tool::District => r("Districts", "district", &["districts"], None),
        }
    }

    /// The name on the toolbar button.
    pub fn label(self) -> &'static str {
        self.row().label
    }

    /// The API's key for it.
    pub fn key(self) -> &'static str {
        self.row().key
    }

    /// The tool named `s` (its key or an alias).
    pub fn parse(s: &str) -> Option<Tool> {
        let s = s.trim().to_ascii_lowercase();
        Tool::ALL.into_iter().find(|t| t.key() == s || t.row().aliases.contains(&s.as_str()))
    }

    /// Its digit key (1 to 9: its place on the toolbar).
    pub fn digit(self) -> usize {
        Tool::ALL.iter().position(|t| *t == self).unwrap_or(0) + 1
    }

    /// The keys that pick the tool (see `tool_hotkeys`), shown under the
    /// button.
    pub fn hotkey(self) -> String {
        match self.row().letter {
            Some((c, _)) => format!("{} / {c}", self.digit()),
            None => self.digit().to_string(),
        }
    }
}

/// [r37-app] (audit 81) One tool's facts (`Tool::row`).
pub struct ToolRow {
    pub label: &'static str,
    pub key: &'static str,
    pub aliases: &'static [&'static str],
    pub letter: Option<(char, KeyCode)>,
}

#[cfg(test)]
mod tool_row_tests {
    use super::*;

    /// Every tool parses back from its key, and the hotkeys read as they did.
    #[test]
    fn tool_rows_round_trip() {
        for t in Tool::ALL {
            assert_eq!(Tool::parse(t.key()), Some(t));
            for a in t.row().aliases {
                assert_eq!(Tool::parse(a), Some(t));
            }
        }
        assert_eq!(Tool::Inspect.hotkey(), "1 / I");
        assert_eq!(Tool::Edit.hotkey(), "4");
        assert_eq!(Tool::District.hotkey(), "9");
        assert_eq!(Tool::parse("power"), Some(Tool::Buildings));
    }
}

/// How the Zone tool zones: by polygon (every parcel whose centre is inside
/// takes the use), by brush (parcels under a circle as it is dragged), or
/// by marquee (parcels whose centre is in a dragged rectangle).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ZoneMode {
    Polygon,
    #[default]
    Brush,
    Marquee,
}

impl ZoneMode {
    pub const ALL: [ZoneMode; 3] = [ZoneMode::Brush, ZoneMode::Marquee, ZoneMode::Polygon];

    pub fn label(self) -> &'static str {
        match self {
            ZoneMode::Polygon => "Polygon",
            ZoneMode::Brush => "Brush",
            ZoneMode::Marquee => "Marquee",
        }
    }

    pub fn parse(s: &str) -> Option<ZoneMode> {
        ZoneMode::ALL.into_iter().find(|m| m.label().eq_ignore_ascii_case(s.trim()))
    }
}

/// A brush stroke or marquee drag in progress: which button started it,
/// whether it erases, and the paint gesture it is growing.
#[derive(Clone, Debug)]
pub struct PaintStroke {
    pub button: MouseButton,
    pub erase: bool,
    pub gesture: Option<GestureId>,
    pub painted: usize,
    /// Parcels the brush passed over that refused the use, with a reason.
    pub refused: std::collections::BTreeMap<usize, &'static str>,
    /// Where a marquee drag started.
    pub from: Option<SVec2>,
}

/// Brush radius limits, metres.
pub const BRUSH_MIN: f32 = 4.0;
pub const BRUSH_MAX: f32 = 80.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TransitMode {
    #[default]
    Route,
    Depot,
    /// [subway] Place metro stations and join them into lines.
    Metro,
    /// [cable] Draw cable car lines station to station (`cable_ux`).
    Cable,
}

/// Which layer of the city the view and the tools work on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Depth {
    /// Tunnels: the surface hidden, ground roads as faint outlines.
    Underground,
    #[default]
    Ground,
    /// Routes in the air (a placeholder for now).
    Sky,
}

impl Depth {
    pub const ALL: [Depth; 3] = [Depth::Underground, Depth::Ground, Depth::Sky];

    pub fn label(self) -> &'static str {
        match self {
            Depth::Underground => "Underground",
            Depth::Ground => "Ground",
            Depth::Sky => "Sky",
        }
    }

    pub fn parse(s: &str) -> Option<Depth> {
        Depth::ALL.iter().copied().find(|d| d.label().eq_ignore_ascii_case(s.trim()))
    }

    /// The next layer for the cycle key. [r19-ui3] (top bar QA) Sky is a
    /// placeholder with nothing in it yet, so the key skips it.
    pub fn next(self) -> Depth {
        match self {
            Depth::Underground => Depth::Ground,
            Depth::Ground | Depth::Sky => Depth::Underground,
        }
    }
}

/// Elevation steps of the Road tool (Page Up / Page Down, or ] and [ while
/// drawing; Shift+[ ] for the whole road), metres.
pub const ELEVATION_STEP: f32 = 2.0;
pub const ELEVATION_MIN: f32 = -20.0;
pub const ELEVATION_MAX: f32 = 24.0;

/// [sc-street] The first level a way set over (or under) another clears
/// it at: `landscape::UNDERPASS_CLEARANCE` (5 m headroom and the deck,
/// 6.45 m) up to the half metre: 6.5 m.
pub fn clear_level() -> f32 {
    (nd_sim::landscape::UNDERPASS_CLEARANCE * 2.0).ceil() * 0.5
}

/// [sc-street] The level one step `d` (a whole step, `ELEVATION_STEP`)
/// from `level`: the next whole step, except that the steps skip the band
/// where a way no longer meets one at grade (`roads::GRADE_SEPARATION`,
/// 4.5 m) but is too low to clear it ([`clear_level`]), where implementing
/// is refused. Up from +4 m is +6.5 m, then +8 m; down from +8 m is +6.5 m,
/// then +4 m. Below the ground the same.
pub fn step_level(level: f32, d: f32) -> f32 {
    let step = d.abs().max(1e-3);
    let next = if d > 0.0 { ((level + 1e-3) / step).floor() * step + step } else { ((level - 1e-3) / step).ceil() * step - step };
    out_of_band(level, next, step)
}

/// [sc-street] `level` moved by `d` as it is (a point of a whole road
/// shifted a step keeps its place in the road's slope), out of the band
/// [`step_level`] skips.
pub fn shift_level(level: f32, d: f32) -> f32 {
    out_of_band(level, level + d, d.abs().max(1e-3))
}

/// `next`, a step from `level`, moved out of the band between
/// `GRADE_SEPARATION` and [`clear_level`].
fn out_of_band(level: f32, next: f32, step: f32) -> f32 {
    let (sep, clear) = (nd_sim::roads::GRADE_SEPARATION, clear_level());
    if next.abs() < sep - 1e-3 || next.abs() >= clear - 1e-3 {
        return next;
    }
    if next.abs() > level.abs() || level.abs() > clear + 1e-3 {
        // Away from the ground into the band, or back into it from beyond.
        clear.copysign(next)
    } else {
        // Back towards the ground from the first clear level.
        (((sep - 1e-3) / step).floor() * step).copysign(next)
    }
}

/// A level as the sub-pane writes it: whole metres, or to the half metre.
fn metres(m: f32) -> String {
    if (m - m.round()).abs() < 0.05 {
        format!("{m:.0}")
    } else {
        format!("{m:.1}")
    }
}

/// How the sub-pane names a level.
pub fn elevation_label(level: f32) -> String {
    if level == 0.0 {
        "ground".into()
    } else if level >= nd_sim::roads::VIADUCT_LEVEL {
        format!("+{} m viaduct", metres(level))
    } else if level > 0.0 {
        format!("+{} m embankment", metres(level))
    } else if level <= nd_sim::roads::TUNNEL_LEVEL {
        format!("\u{2212}{} m tunnel", metres(-level))
    } else {
        format!("\u{2212}{} m cutting", metres(-level))
    }
}

#[cfg(test)]
mod step_level_tests {
    use super::*;

    /// [sc-street] The 2 m steps never land where a way passes over another
    /// but is too low to clear it ("raise it 0.45 m more").
    #[test]
    fn whole_steps_skip_the_levels_that_pass_but_do_not_clear() {
        let up = |mut l: f32| {
            let mut out = Vec::new();
            for _ in 0..6 {
                l = step_level(l, ELEVATION_STEP);
                out.push(l);
            }
            out
        };
        assert_eq!(up(0.0), vec![2.0, 4.0, 6.5, 8.0, 10.0, 12.0]);
        assert_eq!(step_level(8.0, -ELEVATION_STEP), 6.5);
        assert_eq!(step_level(6.5, -ELEVATION_STEP), 4.0);
        assert_eq!(step_level(-4.0, -ELEVATION_STEP), -6.5);
        assert_eq!(step_level(-6.5, ELEVATION_STEP), -4.0);
        assert_eq!(step_level(3.0, ELEVATION_STEP), 4.0);
        let clear = nd_sim::landscape::UNDERPASS_CLEARANCE;
        for l in [-24.0f32, -12.0, -8.0, -6.5, -4.0, -2.0, 0.0, 2.0, 4.0, 6.5, 8.0, 12.0] {
            for d in [ELEVATION_STEP, -ELEVATION_STEP] {
                let n = step_level(l, d);
                assert!(n.abs() < nd_sim::roads::GRADE_SEPARATION || n.abs() >= clear, "{l} {d} -> {n}");
            }
        }
        assert_eq!(elevation_label(6.5), "+6.5 m viaduct");
    }
}

/// [fix/roads-tools] The Road tool's circle: radius limits, meters.
pub const CIRCLE_MIN_RADIUS: f32 = 15.0;
pub const CIRCLE_MAX_RADIUS: f32 = 400.0;

/// [fix/roads-tools] The closed curve the Road tool's circle lays with its
/// center at `center` and its edge through `edge` (radius kept in limits,
/// and no tighter than a road of `spec` turns: the curve through its points
/// is a little tighter in places).
pub fn circle_road(center: SVec2, edge: SVec2, spec: nd_sim::roads::WaySpec) -> Vec<SVec2> {
    let least = CIRCLE_MIN_RADIUS.max(nd_sim::roads::turning_radius(spec));
    let r = center.distance(edge).clamp(least, CIRCLE_MAX_RADIUS);
    nd_sim::plan::circle_points(center, r)
}

/// [fix/roads-tools] How the Road tool draws: point by point with straight
/// legs, a smooth curve through the points, or a circle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawMethod {
    Straight,
    Curved,
    Circle,
    /// [r19-hillx] Straight legs, but a leg too steep for its kind is laid
    /// along the way up the hill (`World::hill_route_along`) by itself.
    Topology,
}

impl DrawMethod {
    pub const ALL: [DrawMethod; 4] = [DrawMethod::Straight, DrawMethod::Curved, DrawMethod::Circle, DrawMethod::Topology];

    pub fn label(self) -> &'static str {
        match self {
            DrawMethod::Straight => "Straight",
            DrawMethod::Curved => "Curved",
            DrawMethod::Circle => "Circle",
            DrawMethod::Topology => "Topology aware",
        }
    }

    pub fn parse(s: &str) -> Option<DrawMethod> {
        let s = s.trim();
        if s.eq_ignore_ascii_case("topology") || s.eq_ignore_ascii_case("topology_aware") {
            return Some(DrawMethod::Topology);
        }
        DrawMethod::ALL.into_iter().find(|m| m.label().eq_ignore_ascii_case(s))
    }
}

/// [fix/roads-tools] The road types of the Road tool, in menu order: each
/// has its own lanes (`ToolState::pick_type`). The old presets (Lane,
/// Avenue, Ramp, Tunnel...) are a type with lanes or a level set, still
/// taken by the remote API's `preset`.
pub const ROAD_TYPES: [&str; 4] = ["Path", "Street", "On-ramp", "Highway"];

#[cfg(test)]
mod circle_tests {
    use super::*;
    use nd_sim::roads::{drivable, RoadKind, WaySpec};

    /// [r46-bends] The smallest circle of a road is one it can drive around.
    #[test]
    fn no_circle_is_tighter_than_its_road_turns() {
        let w = nd_sim::testkit::TestCity::flat().quiet().treasury(1e9).build();
        for (f, b) in [(1, 0), (1, 1), (2, 2), (3, 0), (4, 4)] {
            for edge in [2.0, 17.0, 21.5, 26.0, 33.0, 47.0, 90.0, 300.0] {
                let points = circle_road(SVec2::ZERO, SVec2::from_angle(edge) * edge, WaySpec::new(RoadKind::Street, f, b, None));
                let levels = vec![0.0; points.len()];
                let mut req = nd_sim::DrawRequest::new(points, levels, RoadKind::Street, f, b, None);
                req.curved = true;
                let road = w.plan_road(&req).unwrap_or_else(|no| panic!("{f}+{b}, {edge} m: {}", no.why));
                assert!(matches!(road.gesture, nd_sim::plan::Gesture::Road { curved: true, .. }), "{f}+{b}, {edge} m: a smooth curve still");
                assert!(drivable(&road.built, &road.built_levels, req.spec()), "{f}+{b}, {edge} m: {:?}", road.built);
            }
        }
    }
}
