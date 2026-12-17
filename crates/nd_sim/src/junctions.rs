//! [tools] What the Intersection editor sets, as saved: per junction the
//! signal (as the junction decides, forced on, or none), the green of each
//! phase, the protected left arrow, the approaches with left turns
//! forbidden and the lanes of each approach (`JunctionSettings`, kept by the
//! traffic model in one store, `Traffic::junctions`, and applied to the lane
//! network on every rebuild); per crosswalk an upgrade, a push-button
//! signal or a footbridge (`CrossingRule`, applied to the walk graph).
//!
//! Rules are anchored by position (and direction), not by node or segment
//! id: ids are renumbered by every rebuild of the roads. A rule whose
//! junction or crosswalk is gone does nothing; it comes back to life if
//! the same junction is drawn again.
//!
//! [r4-edge-bridges] A crossing rule at a junction also belongs to that
//! junction (`CrossingAnchor`): the roads of the plan meeting there and
//! the leg it crosses. Moving the junction, or editing its legs, carries
//! it along; deleting the leg takes it away (`World::fit_crossing_rules`).

use glam::Vec2;
use serde::{Deserialize, Serialize};

/// A junction's signals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignalMode {
    /// As the junction's shape decides (signals at busy crossroads).
    #[default]
    Auto,
    /// Signals, wherever there are two phases to run.
    Signals,
    /// No signals: drivers yield (left turns give way to oncoming traffic).
    Unsignalised,
}

impl SignalMode {
    pub fn label(self) -> &'static str {
        match self {
            SignalMode::Auto => "auto",
            SignalMode::Signals => "signals",
            SignalMode::Unsignalised => "none",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "auto" | "default" => Some(SignalMode::Auto),
            "signals" | "signal" | "on" | "signalised" | "signalized" => Some(SignalMode::Signals),
            "none" | "off" | "unsignalised" | "unsignalized" | "yield" => Some(SignalMode::Unsignalised),
            _ => None,
        }
    }
}

/// The protected left arrow at the start of a green.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LeftArrow {
    /// When left turners queue or starve (the signal decides).
    #[default]
    Auto,
    /// Every green of an opposed pair opens with the arrow.
    Always,
    /// Never: left turns always yield.
    Never,
}

impl LeftArrow {
    pub fn label(self) -> &'static str {
        match self {
            LeftArrow::Auto => "auto",
            LeftArrow::Always => "always",
            LeftArrow::Never => "never",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "auto" | "default" => Some(LeftArrow::Auto),
            "always" | "on" | "protected" | "yes" | "true" => Some(LeftArrow::Always),
            "never" | "off" | "no" | "false" => Some(LeftArrow::Never),
            _ => None,
        }
    }
}

/// Shortest and longest green the editor allows, seconds.
pub const GREEN_MIN: f32 = 5.0;
pub const GREEN_MAX: f32 = 90.0;
/// Range of the protected arrow, seconds.
pub const ARROW_MIN_SECONDS: f32 = 3.0;
pub const ARROW_MAX_SECONDS: f32 = 30.0;

/// [r23-roads] (GAP-6) Who goes first on one approach of a junction
/// without signals, as the player set it in the Intersection editor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApproachPriority {
    /// As the roads decide: the bigger road through the junction has
    /// priority, the smaller ones give way (equal roads: first come).
    #[default]
    Auto,
    /// The main road: its drivers do not give way to the side roads.
    Priority,
    /// Give way to the main road (a give-way line and triangle).
    GiveWay,
    /// Stop at the line, then give way (a stop sign).
    Stop,
}

impl ApproachPriority {
    pub fn label(self) -> &'static str {
        match self {
            ApproachPriority::Auto => "auto",
            ApproachPriority::Priority => "priority",
            ApproachPriority::GiveWay => "give_way",
            ApproachPriority::Stop => "stop",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().replace(['-', ' '], "_").as_str() {
            "auto" | "default" => Some(ApproachPriority::Auto),
            "priority" | "main" | "major" => Some(ApproachPriority::Priority),
            "give_way" | "giveway" | "yield" => Some(ApproachPriority::GiveWay),
            "stop" => Some(ApproachPriority::Stop),
            _ => None,
        }
    }

    /// The next setting, for the editor's button.
    pub fn next(self) -> Self {
        match self {
            ApproachPriority::Auto => ApproachPriority::Priority,
            ApproachPriority::Priority => ApproachPriority::GiveWay,
            ApproachPriority::GiveWay => ApproachPriority::Stop,
            ApproachPriority::Stop => ApproachPriority::Auto,
        }
    }
}

/// [r38-traffic] What the player set the lanes of one approach to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LaneMoves {
    /// Arrow bits per lane, leftmost first.
    Arrows(Vec<u8>),
    /// [r26-lanepaths] Path by path: per lane (leftmost first), the unit
    /// directions the exit streets it may drive into leave the junction in
    /// (its own street's for the U-turn). The arrows painted follow.
    Paths {
        paths: Vec<Vec<Vec2>>,
        /// The directions every exit of the approach left the junction in
        /// when the paths were set (the U-turn's too). A rebuild that adds
        /// or takes away an exit, or turns one past matching, drops the
        /// paths (back to automatic, the player told) rather than leave a
        /// new street banned from this approach unasked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exits: Option<Vec<Vec2>>,
    },
}

/// [r38-traffic] The lanes of one approach, as the player set them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ApproachLanes {
    /// The direction its street leaves the junction in.
    pub away: Vec2,
    pub moves: LaneMoves,
}

/// The player's settings for one junction, all of them: what a save keeps
/// and every rebuild applies.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct JunctionSettings {
    /// Where the junction is.
    pub at: Vec2,
    #[serde(default)]
    pub signal: SignalMode,
    /// Green seconds by approach: (unit direction the street leaves the
    /// junction in, seconds). A phase runs the longest of its approaches';
    /// approaches not listed keep the default.
    #[serde(default)]
    pub greens: Vec<(Vec2, f32)>,
    #[serde(default)]
    pub left_arrow: LeftArrow,
    /// Seconds of protected arrow (0: the default).
    #[serde(default)]
    pub arrow_seconds: f32,
    /// Approaches (by the direction their street leaves the junction in)
    /// from which no one may turn left while their lanes are automatic or
    /// set by arrows. Paths say it themselves: `LaneNetwork::lefts_closed`
    /// is what holds, and what the editor shows.
    #[serde(default)]
    pub no_left: Vec<Vec2>,
    /// [r23-roads] (GAP-6) Priority by approach (the direction its street
    /// leaves the junction in), for a junction without signals; approaches
    /// not listed are `Auto`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub priority: Vec<(Vec2, ApproachPriority)>,
    /// [r23-roads] (GAP-6) An all-way stop: every approach stops, then the
    /// first there goes first. Over `priority`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all_way_stop: bool,
    /// [r29-cycling] A "no right turn on red for cyclists" sign: riders wait
    /// for the green here even to turn right (by default they may, giving
    /// way: Harvey, "they usually always right turn on red"; a district can
    /// take Montreal's rule for all its junctions).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_bike_turn_on_red: bool,
    /// [r38-traffic] The lanes of the approaches the player has set (by
    /// arrows or paths); the others are automatic. Set through
    /// `Traffic::set_lane_use` and `set_lane_paths`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<ApproachLanes>,
    /// [r39-crash] The directions the junction's streets leave it in today
    /// (set by every rebuild): what tells a street turned a little from the
    /// one beside it ([`Self::names`]).
    #[serde(skip)]
    pub arms: Vec<Vec2>,
}

/// How nearly a setting's direction must point along a street to be that
/// street's: the cosine of about 11 degrees (a street may be turned a little
/// and keep its settings).
pub const ARM_REACH: f32 = 0.98;

impl JunctionSettings {
    /// [r39-crash] A setting kept at direction `kept` is for the approach
    /// leaving in `dir`: they point the same way, within [`ARM_REACH`], and no
    /// other street of the junction is nearer to it. (Streets closer together
    /// than that shared their settings: one's replaced the other's.)
    pub fn names(&self, kept: Vec2, dir: Vec2) -> bool {
        let near = kept.dot(dir);
        near > ARM_REACH && self.arms.iter().all(|a| kept.dot(*a) <= near + 1e-6)
    }

    pub fn new(at: Vec2) -> Self {
        Self { at, ..Default::default() }
    }

    /// Nothing set: the junction as the game would make it.
    pub fn is_default(&self) -> bool {
        self.signal == SignalMode::Auto && self.greens.is_empty() && self.left_arrow == LeftArrow::Auto && self.arrow_seconds <= 0.0 && self.no_left.is_empty() && self.priority.is_empty() && !self.all_way_stop && !self.no_bike_turn_on_red && self.lanes.is_empty()
    }

    /// [r23-roads] The priority set for the approach leaving in `dir`.
    pub fn priority_for(&self, dir: Vec2) -> ApproachPriority {
        self.priority.iter().find(|(d, _)| self.names(*d, dir)).map_or(ApproachPriority::Auto, |(_, p)| *p)
    }

    pub fn set_priority(&mut self, dir: Vec2, p: ApproachPriority) {
        let kept = std::mem::take(&mut self.priority);
        self.priority = kept.into_iter().filter(|(d, _)| !self.names(*d, dir)).collect();
        if p != ApproachPriority::Auto {
            self.priority.push((dir, p));
        }
    }

    /// The green set for an approach leaving in `dir`, if any.
    pub fn green_for(&self, dir: Vec2) -> Option<f32> {
        self.greens.iter().find(|(d, _)| self.names(*d, dir)).map(|(_, s)| *s)
    }

    pub fn set_green(&mut self, dir: Vec2, seconds: Option<f32>) {
        let kept = std::mem::take(&mut self.greens);
        self.greens = kept.into_iter().filter(|(d, _)| !self.names(*d, dir)).collect();
        if let Some(s) = seconds {
            self.greens.push((dir, s.clamp(GREEN_MIN, GREEN_MAX)));
        }
    }

    pub fn left_forbidden(&self, dir: Vec2) -> bool {
        self.no_left.iter().any(|d| self.names(*d, dir))
    }

    pub fn set_left_forbidden(&mut self, dir: Vec2, forbidden: bool) {
        let kept = std::mem::take(&mut self.no_left);
        self.no_left = kept.into_iter().filter(|d| !self.names(*d, dir)).collect();
        if forbidden {
            self.no_left.push(dir);
        }
    }

    /// The lanes set for the approach leaving in `dir` (with `None`,
    /// automatic again).
    pub fn set_lanes(&mut self, dir: Vec2, moves: Option<LaneMoves>) {
        let kept = std::mem::take(&mut self.lanes);
        self.lanes = kept.into_iter().filter(|l| !self.names(l.away, dir)).collect();
        if let Some(moves) = moves {
            self.lanes.push(ApproachLanes { away: dir, moves });
        }
    }
}

/// What a crosswalk has been upgraded to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrossingUpgrade {
    /// A plain crosswalk (or the junction's walk lights).
    #[default]
    None,
    /// A push-button pedestrian signal: traffic is stopped by a red only
    /// after someone presses the button, for long enough to cross.
    Button,
    /// A footbridge: a raised walkway over the street with stairs at both
    /// ends. Nobody on the bridge holds up traffic. [footbridge] It
    /// replaces the crosswalk under it (paint, walk lights and the walk
    /// graph's at-grade edge go) unless the player keeps that crosswalk
    /// (`CrossingRule::keep_crosswalk`), when walkers merely prefer the
    /// bridge.
    Footbridge,
    /// [walk-crossings] No crossing here at all (the player shapes where
    /// people cross): nothing painted, no walk light, and walkers route
    /// round by another crossing. Jaywalkers keep away from it too.
    Removed,
}

impl CrossingUpgrade {
    pub fn label(self) -> &'static str {
        match self {
            CrossingUpgrade::None => "none",
            CrossingUpgrade::Button => "button",
            CrossingUpgrade::Footbridge => "footbridge",
            CrossingUpgrade::Removed => "removed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "none" | "plain" | "zebra" | "off" => Some(CrossingUpgrade::None),
            "button" | "push_button" | "push-button" | "pelican" | "signal" => Some(CrossingUpgrade::Button),
            "footbridge" | "bridge" | "overpass" | "skywalk" => Some(CrossingUpgrade::Footbridge),
            "removed" | "remove" | "no_crossing" | "no-crossing" | "deny" | "closed" => Some(CrossingUpgrade::Removed),
            _ => None,
        }
    }

    /// One-off cost of building it.
    pub fn cost(self) -> f32 {
        match self {
            CrossingUpgrade::None => 0.0,
            CrossingUpgrade::Button => 1_500.0,
            CrossingUpgrade::Footbridge => 18_000.0,
            CrossingUpgrade::Removed => 0.0,
        }
    }
}

/// [r4-edge-bridges] The junction a crossing rule belongs to, as last
/// fitted: where it was, the plan's roads meeting there, the road of the
/// leg crossed and the direction that leg leaves the junction in. The
/// rule follows the junction these roads make wherever it is moved.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CrossingAnchor {
    /// The junction's middle when last fitted.
    pub junction: Vec2,
    /// The plan's roads (gestures) meeting at the junction.
    #[serde(default)]
    pub roads: Vec<crate::plan::GestureId>,
    /// The road the crossed leg is part of.
    #[serde(default)]
    pub leg: Option<crate::plan::GestureId>,
    /// Unit direction the crossed leg leaves the junction in.
    #[serde(default)]
    pub leg_dir: Vec2,
    /// The crossed street's name (for the message when it goes).
    #[serde(default)]
    pub street: String,
}

/// An upgrade on one crosswalk.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CrossingRule {
    /// The crossing's middle, on the street's centre line.
    pub at: Vec2,
    /// Unit direction of the street crossed (either way along it).
    pub dir: Vec2,
    pub upgrade: CrossingUpgrade,
    /// [footbridge] A footbridge's crosswalk kept at grade under it (the
    /// player's choice). Off by default, and in saves from before it, so a
    /// footbridge replaces its crosswalk.
    #[serde(default)]
    pub keep_crosswalk: bool,
    /// [r4-edge-bridges] The junction it belongs to (None: a lone zebra's,
    /// or one not fitted yet; a save from before fits it on load).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<CrossingAnchor>,
}

/// [r27-crossings] A mid-block crosswalk the player placed (the Crosswalk
/// tool): where on a street, by position, so it stays put however the
/// street is re-laid. Its upgrade (a push button, a footbridge) is a
/// `CrossingRule` at the same spot.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlacedCrossing {
    /// The crossing's middle, on the street's centre line.
    pub at: Vec2,
    /// Unit direction of the street crossed (either way along it).
    pub dir: Vec2,
}

/// Every crosswalk upgrade in the city.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Crosswalks {
    #[serde(default)]
    pub rules: Vec<CrossingRule>,
    /// [r27-crossings] Mid-block crosswalks the player placed. There are no
    /// automatic ones any more (Harvey: "crosswalks every N length of road
    /// is a part of the problem"): junctions keep theirs, and the player
    /// paints one where it is wanted.
    #[serde(default)]
    pub placed: Vec<PlacedCrossing>,
    /// [r27-crossings] The automatic mid-block crosswalks of an older save
    /// have been taken away (those the player had set up kept as placed
    /// ones). False only in a save from before; a new city starts true.
    #[serde(default)]
    pub auto_midblock_removed: bool,
    /// [r26-lanepaths] The last "Footbridge all lanes" step, to take back
    /// whole (`World::undo_all_crossings`); never saved.
    #[serde(skip)]
    pub undo: Option<CrossingsUndo>,
    /// [r27-crossings] The Crosswalk tool's last step, to take back whole
    /// (`World::undo_crosswalk`); never saved.
    #[serde(skip)]
    pub tool_undo: Option<CrosswalkToolUndo>,
    /// [r27-crossings] This load took the automatic mid-block crosswalks
    /// away: (removed, kept), for the game's one-time note; never saved.
    #[serde(skip)]
    pub removed_on_load: Option<(u32, u32)>,
}

/// [r27-crossings] What the Crosswalk tool's last step changed, and only
/// that: the placed crosswalk it took away or moved (with its kind), the
/// one it laid or moved it to, and the money (negative: refunded). A
/// snapshot of every rule took back other edits made since (a junction's
/// footbridge built in the Intersection editor vanished, unpaid).
#[derive(Clone, Debug, Default)]
pub struct CrosswalkToolUndo {
    pub was: Option<(PlacedCrossing, CrossingUpgrade)>,
    pub now: Option<PlacedCrossing>,
    pub paid: f32,
    pub label: String,
}

/// [r26-lanepaths] What "Footbridge all lanes" changed, to take it back as
/// one step: the junction, each crossing (its middle, its direction, its
/// upgrade before) and the bill.
#[derive(Clone, Debug, Default)]
pub struct CrossingsUndo {
    pub at: Vec2,
    pub was: Vec<(Vec2, Vec2, CrossingUpgrade)>,
    pub paid: f32,
    pub label: String,
}

impl Crosswalks {
    /// [r27-crossings] The placed crosswalk at `at` (within `reach` metres).
    pub fn placed_near(&self, at: Vec2, reach: f32) -> Option<usize> {
        self.placed.iter().enumerate().filter(|(_, p)| p.at.distance(at) <= reach).min_by(|a, b| a.1.at.distance(at).total_cmp(&b.1.at.distance(at))).map(|(i, _)| i)
    }

    /// The rule for a crossing at `at` across a street running along `dir`.
    pub fn find(&self, at: Vec2, dir: Vec2) -> Option<&CrossingRule> {
        self.rules.iter().find(|r| r.at.distance(at) < 2.0 && r.dir.dot(dir).abs() > 0.9)
    }

    pub fn set(&mut self, at: Vec2, dir: Vec2, upgrade: CrossingUpgrade) {
        self.rules.retain(|r| !(r.at.distance(at) < 2.0 && r.dir.dot(dir).abs() > 0.9));
        if upgrade != CrossingUpgrade::None {
            self.rules.push(CrossingRule { at, dir, upgrade, keep_crosswalk: false, anchor: None });
        }
    }
}

/// Height of a footbridge's walkway above the street (headroom for a
/// truck, plus its deck), metres.
pub const FOOTBRIDGE_LEVEL: f32 = 6.0;
/// Horizontal run of each flight of stairs (a 1:1.7 stair).
pub const FOOTBRIDGE_RUN: f32 = 10.0;
/// Width of the walkway and the stairs.
pub const FOOTBRIDGE_WIDTH: f32 = 2.2;
