//! Rail freight: orders, wagons and manifests.

use super::*;

/// [freight] Imports ordered by rail, waiting out of town for a freight
/// train: the load (`from` is the yard it comes off at) and the tick it was
/// ordered.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct RailOrder {
    pub cargo: Cargo,
    #[serde(default)]
    pub since: u64,
}

/// [freight] Load a freight train at the edge of the map: the orders for
/// `yards` (the ones it calls at), oldest first, as many as fit in
/// `capacity`. An order that does not fit is left for the next train and
/// smaller ones behind it may go instead; an empty train always takes the
/// first, so no order is too big to ever leave. Orders for other yards stay.
pub fn fill_wagons(orders: &mut Vec<RailOrder>, yards: &[BuildingId], capacity: f32) -> Vec<Cargo> {
    let mut aboard: Vec<Cargo> = Vec::new();
    let mut load = 0.0f32;
    orders.sort_by_key(|o| o.since);
    orders.retain(|o| {
        if !yards.contains(&o.cargo.from) {
            return true;
        }
        if load + o.cargo.amount <= capacity + 1e-3 || aboard.is_empty() {
            load += o.cargo.amount;
            aboard.push(o.cargo);
            false
        } else {
            true
        }
    });
    aboard
}

/// [freight] Wagons for a freight train with `units` to carry.
pub fn wagons_for(units: f32) -> u8 {
    ((units / WAGON_CAPACITY).ceil().max(0.0) as u32).clamp(MIN_WAGONS as u32, MAX_WAGONS as u32) as u8
}

/// [train-inspect] One load of goods a freight train brings in from out of
/// town: what and how much, the yard it comes off at, and who it is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FreightLoad {
    pub resource: crate::market::Resource,
    pub amount: f32,
    /// What the buyer pays for it.
    pub price: f32,
    /// The yard it is set down at.
    pub yard: BuildingId,
    /// The business that ordered it.
    pub buyer: BuildingId,
    /// The cargo hub it passes through on the way to the buyer, if any.
    pub hub: Option<BuildingId>,
}

/// [train-inspect] Everything on a freight train and still to be picked up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FreightManifest {
    /// [freight] Imports aboard (loaded at the edge of the map), to be set
    /// down at the yards ahead, in call order.
    pub loads: Vec<FreightLoad>,
    /// [freight] Wagons, the units they hold and the units aboard.
    pub wagons: u8,
    pub capacity: f32,
    pub aboard: f32,
    /// Units of the town's exports aboard, going out of town.
    pub exports_aboard: f32,
    /// Exports waiting at the yards ahead, picked up when it calls (as
    /// much as the wagons have room for then).
    pub exports_to_collect: Vec<(BuildingId, f32)>,
    /// Units of imports already set down at the yards it called at.
    pub unloaded: f32,
}

impl FreightManifest {
    pub fn import_units(&self) -> f32 {
        self.loads.iter().map(|l| l.amount).sum()
    }
}

/// [r4] (K33) Units of goods one twenty-foot container (one TEU) holds: a
/// wagon carries two, or one forty-footer.
pub const TEU_UNITS: f32 = WAGON_CAPACITY / 2.0;

/// [r4] (K33) What sort of box goods travel in, by what they are: a dry
/// box for most, a reefer (refrigerated, its machinery at the front end)
/// for food that keeps cold, an ISO tank in its frame for liquids, and an
/// open-top box under a tarp for loose bulk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BoxKind {
    Dry,
    Reefer,
    Tank,
    OpenTop,
    /// [r14-materials] A flat rack: a floor and two folding end walls,
    /// the load (steel, rebar, timber, pipe) strapped down in the open.
    FlatRack,
    /// [r14-materials] A dry-bulk box: a dry box with loading hatches in
    /// the roof and a discharge hatch low in the door end (cement).
    Bulk,
}

impl BoxKind {
    /// The box a good travels in: its catalogue row's (`crate::catalogue`);
    /// an empty box is a dry one.
    pub fn for_resource(r: Option<crate::market::Resource>) -> BoxKind {
        r.map_or(BoxKind::Dry, |r| r.row().ships)
    }

    pub fn label(self) -> &'static str {
        match self {
            BoxKind::Dry => "dry box",
            BoxKind::Reefer => "reefer",
            BoxKind::Tank => "tank container",
            BoxKind::OpenTop => "open-top box",
            BoxKind::FlatRack => "flat rack",
            BoxKind::Bulk => "bulk box",
        }
    }
}

/// [r4] (K33) Where a container is in a yard call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lift {
    /// On its wagon.
    Aboard,
    /// Lifted off at the yard the train stands at: the `n`-th move of the
    /// crane's work there.
    Off(u8),
    /// Lifted on there (an export), the `n`-th move.
    On(u8),
}

/// [r4] (K33) One standard ISO container on a freight wagon: the wagon
/// (vehicle index, 1 is the first behind the locomotive), its place on it
/// (slot 0 the front half, 1 the back; a forty-footer takes the whole
/// wagon at slot 0), what is in it, the yard it comes off at (`None`: an
/// export, leaving town), the seed of its shipping line and paint, and
/// whether the crane is moving it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoxLoad {
    pub wagon: u8,
    pub slot: u8,
    pub forty: bool,
    pub kind: BoxKind,
    pub resource: Option<crate::market::Resource>,
    pub yard: Option<BuildingId>,
    pub seed: u32,
    pub lift: Lift,
    /// [K34] The box's record (`World::containers`), when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<crate::containers::BoxId>,
}

/// [r4] (K33) Box loads for `cargo` on a train of `wagons` wagons: each
/// load in as many TEU as its units need (at least one), forty-footers
/// while two or more are left (never tanks: those are twenty-foot frames),
/// in load order from the first wagon back. A load bigger than the wagons
/// left is boxed as far as they go (the train took an outsize order).
pub fn box_cargo(cargo: &[Cargo], wagons: u8, seed: u32) -> Vec<BoxLoad> {
    let mut boxes = Vec::new();
    let mut slots = free_slots(&boxes, wagons).into_iter();
    for (i, c) in cargo.iter().enumerate() {
        let kind = BoxKind::for_resource(Some(c.resource));
        let mut teu = ((c.amount / TEU_UNITS).ceil() as u32).max(1);
        while teu > 0 {
            let Some((wagon, slot)) = slots.next() else { return boxes };
            // A forty-footer needs the wagon to itself.
            let forty = teu >= 2 && kind != BoxKind::Tank && slot == 0;
            if forty {
                slots.next();
            }
            let n = boxes.len() as u32;
            boxes.push(BoxLoad { wagon, slot, forty, kind, resource: Some(c.resource), yard: Some(c.from), seed: crate::hash::mix(seed as u64, ((i as u64) << 20) ^ n as u64) as u32, lift: Lift::Aboard, id: None });
            teu -= if forty { 2 } else { 1 };
        }
    }
    boxes
}

/// [r4] (K33) The wagon slots no box takes, front of the train first.
pub fn free_slots(boxes: &[BoxLoad], wagons: u8) -> Vec<(u8, u8)> {
    let taken = |w: u8, s: u8| boxes.iter().any(|b| b.wagon == w && (b.slot == s || b.forty));
    (1..=wagons).flat_map(|w| [(w, 0u8), (w, 1u8)]).filter(|&(w, s)| !taken(w, s)).collect()
}

/// [r23-trains] Gantry cranes on a freight yard's runway, each working its
/// stretch of the train: two for a train that fits the runway.
pub const YARD_CRANES: usize = 2;
/// [r23-trains] (third pass) And a third for a train longer than the runway
/// (real intermodal terminals run 2-4 rail-mounted gantries a track).
pub const YARD_CRANES_MAX: usize = 3;
/// [r23-trains] One crane move (pick a box off a wagon, travel, set it down
/// in the stack, come back; or the other way) in traffic seconds: 7 s is
/// 1.75 game minutes, about 34 moves an hour, the top of a rail-mounted
/// gantry's 25-35.
pub const MOVE_SECONDS: f32 = 7.0;
/// [r23-trains] (third pass) A move in a dual cycle: the crane takes an
/// import off to the stack and brings an export back on the same trip, so
/// neither leg runs empty: each of the two moves takes this share of a
/// single move.
pub const DUAL_SHARE: f32 = 0.75;
/// [r23-trains] Standing before the cranes start (brakes on, the train
/// checked, the locomotive uncoupled) and after they finish (coupled, the
/// brake test): 5 game minutes each.
pub const CALL_SETUP: f32 = 20.0;
pub const CALL_FINISH: f32 = 20.0;

/// [r23-trains] (third pass) The cranes that work a train `train_len`
/// metres long at a yard whose runway is `runway` metres: a third when the
/// train is longer than the runway.
pub fn cranes_for(train_len: f32, runway: f32) -> usize {
    if train_len > runway + 1.0 { YARD_CRANES_MAX } else { YARD_CRANES }
}

/// [r23-trains] One crane move of a yard call: the box (its index in the
/// train's `boxes`), the crane making it, and when it starts and ends in
/// traffic seconds from the train's arrival.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CraneMove {
    pub box_index: usize,
    pub crane: usize,
    pub start: f32,
    pub end: f32,
}

/// [r23-trains] The crane work of a yard call by `cranes` cranes, box by
/// box: the moving boxes in order along the train split between the cranes
/// (the front ones to crane 0, then crane 1, ..., as evenly as they go),
/// each crane working along its stretch one move after another from
/// [`CALL_SETUP`]. (third pass) Imports off and exports on go in dual
/// cycles: an import off, then an export on the same trip back, each at
/// [`DUAL_SHARE`] of a move; what is left over goes single.
pub fn yard_plan(boxes: &[BoxLoad], cranes: usize) -> Vec<CraneMove> {
    let cranes = cranes.max(1);
    let mut moving: Vec<usize> = (0..boxes.len()).filter(|&i| boxes[i].lift != Lift::Aboard).collect();
    moving.sort_by_key(|&i| (boxes[i].wagon, boxes[i].slot, i));
    let n = moving.len();
    let per = n.div_ceil(cranes).max(1);
    let mut out = Vec::with_capacity(n);
    for crane in 0..cranes {
        let mine: Vec<usize> = moving.iter().copied().skip(crane * per).take(per).collect();
        // Along the train: imports off, exports on, each in order.
        let key = |&i: &usize| (boxes[i].wagon, boxes[i].slot, i);
        let mut off: Vec<usize> = mine.iter().copied().filter(|&i| matches!(boxes[i].lift, Lift::Off(_))).collect();
        let mut on: Vec<usize> = mine.iter().copied().filter(|&i| matches!(boxes[i].lift, Lift::On(_))).collect();
        off.sort_by_key(key);
        on.sort_by_key(key);
        let pairs = off.len().min(on.len());
        let mut t = CALL_SETUP;
        let mut push = |i: usize, secs: f32, t: &mut f32| {
            out.push(CraneMove { box_index: i, crane, start: *t, end: *t + secs });
            *t += secs;
        };
        for k in 0..pairs {
            push(off[k], MOVE_SECONDS * DUAL_SHARE, &mut t);
            push(on[k], MOVE_SECONDS * DUAL_SHARE, &mut t);
        }
        for &i in off[pairs..].iter().chain(on[pairs..].iter()) {
            push(i, MOVE_SECONDS, &mut t);
        }
    }
    out
}

/// [r23-trains] How long a freight train stands at a yard for its crane
/// work by `cranes` cranes: the setup, the busier crane's moves, the finish
/// (at least the plain stand of [`DWELL_SECONDS`]). The same plan as
/// [`yard_plan`].
pub fn yard_call_seconds(boxes: &[BoxLoad], cranes: usize) -> f32 {
    let busy = yard_plan(boxes, cranes).iter().map(|m| m.end).fold(CALL_SETUP, f32::max);
    (busy + CALL_FINISH).max(DWELL_SECONDS)
}

/// [r23-trains] The same, estimated for `moves` imports off by two cranes
/// (a train's ETA, before its exports are known).
pub fn yard_call_seconds_for(moves: usize) -> f32 {
    (CALL_SETUP + moves.div_ceil(YARD_CRANES) as f32 * MOVE_SECONDS + CALL_FINISH).max(DWELL_SECONDS)
}
