use crate::citizens::CitizenId;
use crate::citizens::HouseholdId;
use crate::market::{Business, Hours};
use crate::zoning::{LandUse, LotId};
use serde::{Deserialize, Serialize};
use slotmap::new_key_type;

new_key_type! {
    pub struct BuildingId;
}

/// Quality tier of a building, and the class of the people who can afford it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Tier {
    Low,
    Mid,
    High,
}

impl Tier {
    pub const ALL: [Tier; 3] = [Tier::Low, Tier::Mid, Tier::High];

    /// The tier's key in commands and saves of proposals: `low`, `mid`,
    /// `high`.
    pub fn key(self) -> &'static str {
        match self {
            Tier::Low => "low",
            Tier::Mid => "mid",
            Tier::High => "high",
        }
    }

    /// A tier from its key or a common synonym (`1`/`small`,
    /// `middle`/`2`/`medium`, `3`/`large`), any case.
    pub fn from_key(s: &str) -> Option<Tier> {
        match s.trim().to_ascii_lowercase().as_str() {
            "low" | "1" | "small" => Some(Tier::Low),
            "mid" | "middle" | "2" | "medium" => Some(Tier::Mid),
            "high" | "3" | "large" => Some(Tier::High),
            _ => None,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Tier::Low => "low",
            Tier::Mid => "middle",
            Tier::High => "high",
        }
    }

    pub fn up(self) -> Tier {
        match self {
            Tier::Low => Tier::Mid,
            _ => Tier::High,
        }
    }

    pub fn down(self) -> Tier {
        match self {
            Tier::High => Tier::Mid,
            _ => Tier::Low,
        }
    }

    /// Tier the land value at a lot supports.
    /// Land value from which a building is middle tier, and high tier.
    pub const MID_FROM: f32 = 0.38;
    pub const HIGH_FROM: f32 = 0.58;

    /// [pt-growth] On the compressed land value (`land_value::compress`):
    /// 0.38 and 0.58 are where the old thresholds, 0.38 and 0.66 on the
    /// plain sum, fall now.
    pub fn for_land_value(v: f32) -> Tier {
        if v < Self::MID_FROM {
            Tier::Low
        } else if v < Self::HIGH_FROM {
            Tier::Mid
        } else {
            Tier::High
        }
    }

    /// Daily rent per home before the land value multiplier.
    pub fn base_rent(self) -> f32 {
        match self {
            Tier::Low => 18.0,
            Tier::Mid => 42.0,
            Tier::High => 110.0,
        }
    }

    pub fn wage_multiplier(self) -> f32 {
        match self {
            Tier::Low => 0.85,
            Tier::Mid => 1.0,
            Tier::High => 1.8,
        }
    }

    /// Class of a citizen from their daily income.
    pub fn for_income(income: f32) -> Tier {
        if income < 75.0 {
            Tier::Low
        } else if income < 140.0 {
            Tier::Mid
        } else {
            Tier::High
        }
    }
}

/// A building site. Work advances every sim hour and needs a delivery of
/// parts at the start of each quarter; it waits at the quarter boundary
/// until the truck arrives.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Construction {
    /// Share of the work done, `0..1`.
    pub progress: f32,
    /// Total build time in days at full pace.
    pub days: f32,
    /// Deliveries of materials received so far (four are needed).
    pub deliveries: u8,
    /// A delivery has been ordered and is on its way.
    #[serde(default)]
    pub ordered: bool,
    /// [r2-traffic] No truck can get to the site (`SiteBlock`): the work
    /// waits, nothing is delivered by magic, and it looks again at
    /// `retry_at`.
    #[serde(default)]
    pub blocked: Option<SiteBlock>,
    #[serde(default)]
    pub retry_at: u64,
    /// [r8-parks] One lot's share of a park built as one project: no
    /// deliveries of its own, it keeps pace with the park's lead site (or,
    /// with none, with the park's other lots) and opens with it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follows_park: bool,
    /// [r46-estates] Nobody works here for now: a block of a housing estate
    /// whose phase has not come, or whose developer has run out of money
    /// (`World::hold_site`). No crew, no materials, no builder hired.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    /// [r14-materials] Materials ordered for the stage being supplied and
    /// still on the road, each with the lorry load it rides in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub due: Vec<SiteLoad>,
    /// [r14-materials] Materials delivered so far, by stage: the site's
    /// stockpile (a stage's pile is used up as its quarter's work is done,
    /// [`Construction::on_site`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub delivered: Vec<SiteLoad>,
    /// [r14-builders] Who was hired to build it (`world/builders.rs`):
    /// a building contractor in town, or a firm from out of town. `None`
    /// until the job is put out to tender (old saves: at the next order).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract: Option<SiteContract>,
    /// [r19-civic] One of the city's own structures going up (placed with
    /// the Build window: a service, plant, depot, station...): the staff
    /// and parking it opens with (`World::start_civic_site`). `None` for
    /// every site the market builds, and in older saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub civic: Option<CivicPlan>,
}

/// [r19-civic] What a city structure opens with once its site is done:
/// its staff and its car park (the site has only its crew meanwhile).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CivicPlan {
    pub jobs: u16,
    pub parking: u16,
}

/// [r14-materials] So much of a material for one stage of a site, and the
/// load it came (or comes) in: `via` is the good the lorry's cargo is
/// booked as (several imported lines of a stage share one lorry, booked as
/// the first of them).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SiteLoad {
    pub good: crate::market::Resource,
    pub qty: f32,
    pub stage: u8,
    pub via: crate::market::Resource,
}

/// [r14-builders] The builder hired for a site and the price agreed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SiteContract {
    pub builder: SiteBuilder,
    /// The whole job's price, paid by whoever is building in four
    /// instalments, one as each quarter's materials are ordered.
    pub price: f32,
    /// Paid so far.
    #[serde(default)]
    pub paid: f32,
    /// When it was let.
    #[serde(default)]
    pub since: u64,
    /// [r34-builders] Which of a local contractor's crews is on it (the
    /// crew keeps its job while it lasts; `World::assign_crews`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crew: Option<u8>,
}

/// [r14-builders] A local contractor's yard, or a firm from out of town
/// (its name, and its vans' colour, `crate::companies::FLEET_COLOURS`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SiteBuilder {
    Local(BuildingId),
    OutOfTown { name: String, livery: u8 },
}

impl SiteContract {
    /// The local contractor, if one is building it.
    pub fn local(&self) -> Option<BuildingId> {
        match self.builder {
            SiteBuilder::Local(b) => Some(b),
            SiteBuilder::OutOfTown { .. } => None,
        }
    }
}

/// [r2-traffic] Why a building site cannot go on (K6): the trucks that
/// bring its materials, or the crew's vans, find no road there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SiteBlock {
    /// No delivery truck could find a way to it.
    Deliveries,
    /// The plot is on no street the city's roads reach.
    Builders,
}

impl SiteBlock {
    pub fn text(self) -> &'static str {
        match self {
            SiteBlock::Deliveries => "delivery trucks can't get here",
            SiteBlock::Builders => "builders can't reach this plot",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            SiteBlock::Deliveries => "no_deliveries",
            SiteBlock::Builders => "no_builders",
        }
    }
}

impl Construction {
    /// Deliveries a site needs before it can start each quarter.
    pub const DELIVERIES: u8 = 4;
    /// [r19-civic] The pace of an out-of-town firm on a city site.
    /// [r34-builders] On every site: its crews drive in and stay over.
    pub const OUT_OF_TOWN_PACE: f32 = 0.75;
    /// [r19-civic] Shortest and longest build of a city structure, in days.
    pub const CIVIC_DAYS: (f32, f32) = (0.5, 40.0);

    /// [r19-civic] A city structure's build time from its price: a clinic
    /// (9,000) about two and a half days, a coal plant (20,000) four and a
    /// half, a stadium or a nuclear plant (100,000-150,000) two to three
    /// weeks, the dearest landmarks the five-week cap; a small battery or a
    /// police post about two days.
    pub fn civic_days(cost: f32) -> f32 {
        (2.5 * (cost.max(0.0) / 9_000.0).powf(0.7)).clamp(Self::CIVIC_DAYS.0, Self::CIVIC_DAYS.1)
    }

    /// [r19-civic] A site for one of the city's own structures: `days` not
    /// held to a market building's twelve.
    pub fn civic(days: f32, plan: CivicPlan) -> Self {
        let mut c = Self::new(1.0);
        c.days = days.clamp(Self::CIVIC_DAYS.0, Self::CIVIC_DAYS.1);
        c.civic = Some(plan);
        c
    }

    pub fn new(days: f32) -> Self {
        Self { progress: 0.0, days: days.clamp(1.0, 12.0), deliveries: 0, ordered: false, blocked: None, retry_at: 0, follows_park: false, held: false, due: Vec::new(), delivered: Vec::new(), contract: None, civic: None }
    }

    /// Build time for a building of this size and quality.
    pub fn days_for(floors: u8, tier: Tier) -> f32 {
        let tier_factor = match tier {
            Tier::Low => 0.8,
            Tier::Mid => 1.0,
            Tier::High => 1.3,
        };
        ((1.0 + floors as f32 * 0.4) * tier_factor).clamp(1.0, 12.0)
    }

    /// Quarter of the work the site is in, `0..=3`.
    pub fn stage(&self) -> u8 {
        ((self.progress / 0.25).floor() as u8).min(3)
    }

    /// Materials for the current quarter have not arrived yet.
    pub fn waiting_for_materials(&self) -> bool {
        self.progress < 1.0 && self.deliveries <= self.stage()
    }

    /// [r14-materials] What is left in the site's stockpile: each stage's
    /// deliveries, less what its quarter's work has used so far (a stage
    /// not begun keeps its whole pile; a finished one is used up).
    pub fn on_site(&self) -> Vec<SiteLoad> {
        self.delivered
            .iter()
            .filter_map(|l| {
                let used = ((self.progress - l.stage as f32 * 0.25) / 0.25).clamp(0.0, 1.0);
                let left = l.qty * (1.0 - used);
                (left > 0.05).then_some(SiteLoad { qty: left, ..*l })
            })
            .collect()
    }

    /// Progress made in one sim hour at full pace.
    pub fn hourly_step(&self) -> f32 {
        1.0 / (self.days * 24.0)
    }

    /// [pt-growth] Progress made in one hour of the working day: sites work
    /// only those hours, so a day's work is done in them and `days` stays
    /// the calendar time.
    /// (At a full crew's pace: the site's own pace, hands, carrying and the
    /// firm, is `World::site_pace`.)
    pub fn work_hour_step(&self) -> f32 {
        1.0 / (self.days * crate::clock::WORK_HOURS_PER_DAY)
    }

    /// [r19-civic] [r34-builders] The firm's pace on this site
    /// (`builders::firm_pace`): a firm from out of town drives its crew in
    /// and works at [`Construction::OUT_OF_TOWN_PACE`] on one of the city's
    /// own sites, and on any site once the town has a trade of its own
    /// (`local_trade`).
    pub fn firm_pace(&self, local_trade: bool) -> f32 {
        let outside = self.contract.as_ref().is_some_and(|k| k.local().is_none());
        crate::builders::firm_pace(outside, self.civic.is_some(), local_trade)
    }

    /// Days of work left, counting stalls as if the truck came now.
    pub fn days_left(&self) -> f32 {
        ((1.0 - self.progress) * self.days).max(0.0)
    }

    /// [pt-growth] Hours of the working day still to go at a full crew's
    /// pace (stalls aside; `World::site_work_hours_left` counts the site's
    /// own pace).
    pub fn work_hours_left(&self) -> f32 {
        (1.0 - self.progress).max(0.0) / self.work_hour_step()
    }
}

/// [pt-growth] Why a building is coming down, for the inspector and the
/// API ("being demolished: new development planned").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DemolitionReason {
    /// Older saves and anything not told.
    #[default]
    Unknown,
    /// A developer bought it to build bigger (densification, a richer
    /// rebuild of a cheap building on dear land).
    Redevelopment,
    /// One of several small plots a developer bought together for one
    /// bigger building.
    Assembly,
    /// Shut down and empty: a new owner is taking it over.
    Abandoned,
    /// A road is being built through it.
    RoadWorks,
    /// The city bought it out for one of its own buildings.
    CityTakeover,
    /// The player bulldozed it (or its zone).
    Bulldozed,
    /// A neighbour bought the plot to expand.
    Expansion,
    /// What is left after a fire.
    Fire,
    /// Bought for a private house (a McMansion, a billionaire's estate).
    Estate,
    /// Cleared for a skyscraper, a corporate headquarters or a campus.
    Landmark,
    /// Rebuilt for richer tenants (priced out by a mansion nearby).
    PricedOut,
}

impl DemolitionReason {
    /// "new development planned", for "being demolished: ...".
    pub fn label(self) -> &'static str {
        match self {
            DemolitionReason::Unknown => "being pulled down",
            DemolitionReason::Redevelopment => "new development planned",
            DemolitionReason::Assembly => "plots bought together for a new development",
            DemolitionReason::Abandoned => "abandoned: a new owner is taking over",
            DemolitionReason::RoadWorks => "road works",
            DemolitionReason::CityTakeover => "bought out by the city",
            DemolitionReason::Bulldozed => "bulldozed: the zone was cleared",
            DemolitionReason::Expansion => "a neighbour is expanding onto the plot",
            DemolitionReason::Fire => "burned down: clearing the ruins",
            DemolitionReason::Estate => "bought for a private estate",
            DemolitionReason::Landmark => "cleared for a landmark building",
            DemolitionReason::PricedOut => "rebuilt for richer tenants",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            DemolitionReason::Unknown => "unknown",
            DemolitionReason::Redevelopment => "redevelopment",
            DemolitionReason::Assembly => "assembly",
            DemolitionReason::Abandoned => "abandoned",
            DemolitionReason::RoadWorks => "road_works",
            DemolitionReason::CityTakeover => "city_takeover",
            DemolitionReason::Bulldozed => "bulldozed",
            DemolitionReason::Expansion => "expansion",
            DemolitionReason::Fire => "fire",
            DemolitionReason::Estate => "estate",
            DemolitionReason::Landmark => "landmark",
            DemolitionReason::PricedOut => "priced_out",
        }
    }
}

/// A building coming down. Residents and staff are gone the moment it
/// starts; a crew works the structure from the top down over 1–3 days,
/// dump trucks haul the rubble away, and the lot is left clear (or, when
/// the building is being replaced, its successor's construction starts).
/// The look of what is being pulled down is kept here, because during a
/// redevelopment the building's own fields already describe its successor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Demolition {
    /// Share of the work done, `0..1`.
    pub progress: f32,
    /// Total time in days.
    pub days: f32,
    /// Truckloads of rubble hauled away so far.
    #[serde(default)]
    pub loads: u8,
    /// What is coming down: floors, tier, land use, seed and condition of
    /// the old building, for the renderer.
    pub floors: u8,
    pub tier: Tier,
    pub land_use: LandUse,
    pub seed: u64,
    #[serde(default = "one")]
    pub condition: f32,
    /// Nothing follows: the building is removed and the lot left vacant
    /// when the work is done. False when a successor waits (redevelopment,
    /// or a civic structure that took the lot over).
    #[serde(default)]
    pub clear_lot: bool,
    /// The lot was made for the site because the parcel itself was erased
    /// (zone bulldozed); it goes with the rubble.
    #[serde(default)]
    pub own_lot: bool,
    /// [districts] The old building's district look, so it comes down
    /// looking as it stood.
    #[serde(default)]
    pub look: Option<crate::districts::Look>,
    /// [pt-growth] Why it is coming down.
    #[serde(default)]
    pub reason: DemolitionReason,
    /// [r11-lot-memory] The old building's name and trade, for the lot's
    /// history (`crate::lot_memory`) when the rubble is gone: during a
    /// redevelopment the building's own fields are its successor's.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub business: Option<crate::market::BusinessKind>,
    /// [r11-lot-memory] When the old building was built.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub built: u64,
    /// [r11-lot-memory] What comes down is a site that never opened: the
    /// lot remembers nothing of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub was_site: bool,
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

impl Demolition {
    /// Time to pull down a building of this height: one day for a house,
    /// three for a tower.
    pub fn days_for(floors: u8) -> f32 {
        (0.9 + floors as f32 * 0.1).clamp(1.0, 3.0)
    }

    /// Dump-truck loads of rubble a building of this height makes.
    pub fn loads_for(floors: u8) -> u8 {
        (2 + floors / 3).min(10)
    }

    /// Crew pulling a building of this height down.
    pub fn crew(floors: u8) -> u16 {
        2 + floors as u16 / 3
    }

    /// Start pulling down `b` as it stands now.
    pub fn of(b: &Building, clear_lot: bool) -> Self {
        Self {
            progress: 0.0,
            days: Self::days_for(b.floors),
            loads: 0,
            floors: b.floors.max(1),
            tier: b.tier,
            land_use: b.land_use,
            seed: b.seed,
            condition: b.condition,
            clear_lot,
            own_lot: false,
            look: b.look,
            reason: DemolitionReason::Unknown,
            name: b.name.clone(),
            business: b.business.as_ref().map(|z| z.kind),
            built: b.built_tick,
            was_site: b.construction.is_some() && b.demolition.is_none(),
        }
    }

    /// Progress made in one sim hour.
    pub fn hourly_step(&self) -> f32 {
        1.0 / (self.days.max(0.05) * 24.0)
    }

    /// [pt-growth] ... in one hour of the working day (the crews work only
    /// those, `days` stays the calendar time).
    pub fn work_hour_step(&self) -> f32 {
        1.0 / (self.days.max(0.05) * crate::clock::WORK_HOURS_PER_DAY)
    }

    pub fn days_left(&self) -> f32 {
        ((1.0 - self.progress) * self.days).max(0.0)
    }

    /// [pt-growth] Hours of the working day still to go.
    pub fn work_hours_left(&self) -> f32 {
        (1.0 - self.progress).max(0.0) / self.work_hour_step()
    }

    /// Loads that should have left by now: spread evenly over the work,
    /// the last one before the lot is handed over.
    pub fn loads_due(&self) -> u8 {
        let n = Self::loads_for(self.floors);
        ((self.progress * (n as f32 + 1.0)).floor() as u8).min(n)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Building {
    pub lot: LotId,
    pub land_use: LandUse,
    pub floors: u8,
    pub tier: Tier,
    /// Seed for procedural geometry and naming. Saves stay small because the
    /// geometry is regenerated from this.
    pub seed: u64,
    pub name: String,
    pub homes: u16,
    pub jobs: u16,
    /// Everyone living here, of every household.
    pub residents: Vec<CitizenId>,
    /// The households living here, one per home.
    #[serde(default)]
    pub households: Vec<HouseholdId>,
    pub workers: Vec<CitizenId>,
    /// Citizens currently inside who neither live nor work here.
    /// [r37-people] (audit #90) Kept only by `enter_visit` and
    /// `leave_visit` (and `clear_visitors` when the place empties); read it
    /// freely.
    pub visitors: u16,
    pub built_tick: u64,
    /// Physical state in `0..1`; cheap buildings wear down, upgrades restore.
    pub condition: f32,
    /// Daily rent per home, derived from tier and land value.
    pub rent: f32,
    /// Land value at the lot when last evaluated.
    pub land_value: f32,
    /// Consecutive days a low-tier building has stood on high-value land.
    /// [r25-tall] From `REDEVELOP_DAYS` it counts as first in line for the
    /// land market's redevelopment pressure (`world/estate/redevelop.rs`);
    /// it is no longer rebuilt on the third day.
    #[serde(default)]
    pub high_land_days: u8,
    /// [r25-tall] A developer's offer for it has been accepted (the game
    /// day): it is sold and rebuilt once its tenants' notice is up
    /// (`World::close_offers`).
    #[serde(default)]
    pub redev_offer: Option<u64>,
    /// [r25-tall] Built on dear land (`SLUM_MAX_LAND_VALUE` and up when it
    /// went up): never drawn in a bottom-tier style (the Stacks, shacks,
    /// walled blocks), and no stack developer builds it of boxes. False
    /// for everything built before the rule: what stands keeps its look
    /// until the land market rebuilds it.
    #[serde(default)]
    pub prime_site: bool,
    /// [r25-dense] How far its flats have been split (Harvey's answer 4):
    /// 0 as built, 1 and 2 split smaller. A Low floor holds 3, 4 or 6
    /// homes (Mid 2, 3, 4); each is cheaper (x0.8, x0.6) and dearer a m².
    /// Landlords split full blocks where cheap homes are short and join
    /// them again, slowly, when they are not (`World::daily_split`).
    #[serde(default)]
    pub split: u8,
    /// [r25-dense] Storeys added on the roof of a full cheap block on a
    /// dense block (one or two, informal: drawn as a rooftop shack layer),
    /// counted in `floors`.
    #[serde(default)]
    pub rooftop: u8,
    /// [r21-homeless] The landlord has given its households notice: the day
    /// it runs out. No new tenants move in meanwhile.
    #[serde(default)]
    pub notice_until: Option<u64>,
    /// [pt-growth] Consecutive days a block of homes has stood mostly
    /// empty (`estate::FORECLOSE_OCCUPANCY`).
    #[serde(default)]
    pub empty_days: u8,
    /// [r23-market] (GAP-8) The housing market's markup on this home's rent
    /// (`world/liveability.rs`): falls while homes of its tier stand empty
    /// round it, rises while they are full; bounded (`RENT_ADJ_MIN..MAX`).
    #[serde(default)]
    pub rent_adj: f32,
    /// [r23-market] The tier `rent_adj` was earned in (1 + `Tier::index`;
    /// 0 none yet): a home that changes tier, or stops being a home, starts
    /// again from no markup at the next midnight.
    #[serde(default)]
    pub rent_adj_tier: u8,
    /// [r23-market] (GAP-8) The labour market's markup on this job's wage,
    /// the same for its whole sector (land use and tier): rises while jobs
    /// go unfilled, falls while people want work; bounded.
    #[serde(default)]
    pub wage_adj: f32,
    /// [r23-market] (GAP-5) What living here is like, refreshed at midnight
    /// (`world/liveability.rs`): health care, safety, parks, clean air,
    /// each 0..1. `None` until the first midnight (old saves).
    #[serde(default)]
    pub place: Option<[f32; 4]>,
    /// The business operating here, for non-residential buildings.
    /// [r32-econ] Private: read with `business()`, tend its books with
    /// `business_mut()`; a standing building changes trade only through
    /// `World::set_business` or `World::retool_business`.
    business: Option<Business>,
    /// Car spaces: integrated into towers, a few under middle-tier blocks,
    /// the whole point of a parking lot.
    #[serde(default)]
    pub parking_capacity: u16,
    #[serde(default)]
    pub parking_used: u16,
    /// [parking-market] The most spaces taken at once today (reset at
    /// midnight, when a parking business sets its fee by it).
    #[serde(default)]
    pub parking_peak: u16,
    /// Fee per visit for paying customers (parking businesses).
    #[serde(default)]
    pub parking_price: f32,
    /// A parking lot the player placed (Build, Transit): the city's own, so
    /// a road never buys it out; it has to be bulldozed first.
    #[serde(default)]
    pub city_parking: bool,
    /// [r34-wild] A National Park's rangers: jobs on its park building on
    /// top of the parkkeeper (`world/national_park.rs`), paid by the city.
    #[serde(default, skip_serializing_if = "crate::buildings::is_zero_u16")]
    pub rangers: u16,
    /// A power plant placed by the player.
    #[serde(default)]
    pub plant: Option<crate::power::PowerPlantKind>,
    /// [plant-scale] A coal, nuclear or geothermal plant's size, as a share
    /// of its kind's nameplate, fixed from its site when it was built.
    /// `None` on plants from older saves (built at the fixed size: 1) and
    /// on solar and wind, which follow their lot.
    #[serde(default)]
    pub plant_scale: Option<f32>,
    /// A grid battery pack placed by the player, with its charge.
    #[serde(default)]
    pub battery: Option<crate::power::Battery>,
    /// Share of its electricity demand met this hour.
    #[serde(default = "one")]
    pub powered: f32,
    #[serde(default)]
    pub unpowered_hours_today: u16,
    /// A bus depot placed by the player.
    #[serde(default)]
    pub depot: bool,
    /// A station or freight yard on the railway.
    #[serde(default)]
    pub rail: Option<crate::rail::RailLink>,
    /// Goods ordered by rail, waiting for the next freight train (yards).
    /// [freight] Legacy: only read from old saves, whose orders move to
    /// `Rail::orders` on load (`World::validate`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rail_inbound: Vec<crate::traffic::Cargo>,
    /// Export units waiting on the apron (yards).
    #[serde(default)]
    pub rail_outbound: f32,
    /// Still being built: no homes, no permanent jobs, a site crew instead.
    #[serde(default)]
    pub construction: Option<Construction>,
    /// A shipping port or ferry terminal.
    #[serde(default)]
    pub port: Option<crate::ports::PortKind>,
    /// [airport] An airport (its whole field is this building's lot).
    #[serde(default)]
    pub airport: Option<crate::airport::AirportSize>,
    /// [r34-offroad] The military base (`crate::military`; its whole
    /// footprint is this building's lot). Not the city's to run: the
    /// forces pay its staff and a fee.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub military: bool,
    /// A police, fire, health, school or dispatch building, or an
    /// attraction, placed by the player (`nd_sim::services`).
    #[serde(default)]
    pub service: Option<crate::services::ServiceSite>,
    /// Being pulled down (see [`Demolition`]). A building that is only
    /// coming down also carries a `construction` placeholder, so every
    /// system that skips building sites skips it too.
    #[serde(default)]
    pub demolition: Option<Demolition>,
    /// [districts] The district architecture it was built or refitted in
    /// (`crate::districts::Look`); `None` draws the land use's own menu.
    #[serde(default)]
    pub look: Option<crate::districts::Look>,
    /// [subway] A metro station: an entrance kiosk on its plaza here, the
    /// platform underground (`nd_sim::subway`). A Central Station has it
    /// too, beside its railway platforms and bus terminal.
    #[serde(default)]
    pub metro: bool,
    /// [cable] A cable car station's ground (`world/cable.rs`): drawn as
    /// its plaza; the station itself is the cable renderer's.
    #[serde(default)]
    pub cable: bool,
    /// [megacorp] A campus building beyond a university's main one (a dorm,
    /// offices, a theatre, a sports centre, a frat house, a plaza). Offices,
    /// theatres and sports centres are the campus's own (`is_special`).
    #[serde(default)]
    pub annex: Option<crate::corp::Annex>,
    /// [r23-backlots] Jobs in its wings over the landlocked plots behind it
    /// (`EstateMarket::backlots`), added to its own.
    #[serde(default)]
    pub back_jobs: u16,
    /// [r26-backlots] Homes in a granny flat or a second block on its back
    /// plots, hotel beds in a hotel's second block, and spaces in a store's
    /// car park behind it: added to its own.
    #[serde(default)]
    pub back_homes: u16,
    #[serde(default)]
    pub back_beds: u16,
    #[serde(default)]
    pub back_spaces: u16,
    /// [r38-traffic] (audit item 74) The spaces of a mall's car park and
    /// decks: its bays (`parking_layout::mall_site`), counted on its site
    /// when it opens.
    #[serde(default)]
    pub mall_bays: u16,
    /// [land] Extra plots it spans, the form it was built in and who owns
    /// it (`crate::estate`). Default: one plot, independently owned.
    #[serde(default)]
    pub plot: crate::estate::Plot,
    /// [tenants] The units it is let in: shopfronts on the ground floor and
    /// ranges of upper floors, each empty, the building's own business's
    /// (`business`) or another business's (`World::plan_units`). Empty for
    /// buildings that are one business or none (houses, sheds, the city's
    /// structures), and in saves from before tenants (planned on load).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<Unit>,
    /// [tenants] Set on a tenant: a business renting units in this other
    /// building. It is a record of its own (its own staff, books, account,
    /// hours, sign and rent) but no structure: it stands on its host's lot,
    /// is drawn as part of the host and goes when the host goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_of: Option<BuildingId>,
    /// [r18-jobs] A busy works or shop short of room growing in place (an
    /// extra floor, a bigger shed) while it keeps trading; kept after the
    /// works for the cooldown and the count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extension: Option<Extension>,
    /// [r42-density] The ground it stands on, m2, all its plots together
    /// (`World::measure_ground`); 0 until measured. Its floor area
    /// ([`Building::floor_area`]) and so its posts follow from it.
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub ground: f32,
    /// [r42-density] The floor area its own business runs a post on, m2
    /// (`crate::posts`); 0: as it opened. A let building's units have
    /// their own.
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub post_m2: f32,
}

/// [r18-jobs] An extension of a business's building, built while it trades
/// (`World::extend_busy_firms`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Extension {
    /// When the works began and when they finish (sim ticks).
    pub started_tick: u64,
    pub done_tick: u64,
    /// Floors the works add (when done they are on `floors`).
    pub floors: u8,
    /// Still building.
    pub active: bool,
    /// Extensions finished on this building.
    pub done_total: u8,
}

/// [tenants] Who has a unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Occupant {
    /// To let.
    Vacant,
    /// The building's own business (`Building::business`).
    Main,
    /// Another business renting it (a record with `unit_of` this building).
    Tenant(BuildingId),
}

/// [tenants] A unit of a building that can be let on its own.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unit {
    /// Floors it spans, ground floor 0, inclusive.
    pub lo: u8,
    pub hi: u8,
    /// Its share of each floor's footprint, `0..=1`.
    pub share: f32,
    /// Floor area, m².
    pub area: f32,
    /// A shop on the street, with its own door and sign.
    pub shopfront: bool,
    /// Jobs it holds (`Building::recompute_capacity`).
    pub jobs: u16,
    pub occupant: Occupant,
    /// Tick it last fell empty (or was planned empty).
    #[serde(default)]
    pub vacant_since: u64,
    /// [malls] What the unit is for in a mall: a shop (every unit
    /// elsewhere), an anchor store or a food-court counter.
    #[serde(default)]
    pub role: UnitRole,
    /// [r4-leisure-places] The trade over its door, for the sign: the
    /// business in it (kept by `World::sync_tenants`); `None` when empty.
    #[serde(default)]
    pub sign: Option<crate::market::BusinessKind>,
    /// [r42-density] The floor area whoever has it runs a post on, m2
    /// (`crate::posts`); 0: as it opened (every empty unit).
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub post_m2: f32,
}

/// [malls] A mall unit's part: an ordinary shop, a big anchor store at an
/// end, or a counter in the food court.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitRole {
    #[default]
    Shop,
    Anchor,
    FoodCourt,
}

impl Unit {
    pub fn floors(&self) -> u8 {
        self.hi.saturating_sub(self.lo) + 1
    }

    pub fn vacant(&self) -> bool {
        self.occupant == Occupant::Vacant
    }

    /// "ground floor", "floor 3", "floors 4–9".
    pub fn place(&self) -> String {
        match (self.lo, self.hi) {
            (0, 0) => "ground floor".into(),
            (0, h) => format!("ground floor–{h}"),
            (l, h) if l == h => format!("floor {l}"),
            (l, h) => format!("floors {l}–{h}"),
        }
    }
}

fn one() -> f32 {
    1.0
}

/// For `skip_serializing_if` on a measure nobody has taken.
fn is_zero_f32(v: &f32) -> bool {
    *v == 0.0
}

/// [r25-dense] Homes a floor of `tier` holds at `split` (0, 1, 2): Low 3,
/// 4, 6; Mid 2, 3, 4; High 1 (never split).
pub fn split_homes(tier: Tier, split: u8) -> u16 {
    match (tier, split.min(2)) {
        (Tier::Low, 0) => 3,
        (Tier::Low, 1) => 4,
        (Tier::Low, _) => 6,
        (Tier::Mid, 0) => 2,
        (Tier::Mid, 1) => 3,
        (Tier::Mid, _) => 4,
        (Tier::High, _) => 1,
    }
}

/// [r25-tall] (Harvey flag 10) Land value from which nothing new is built in
/// a bottom-tier style (the Stacks and the other slum looks, shacks,
/// trailers, huts): half way up the middle band, well under the high tier
/// (`Tier::HIGH_FROM`). Cheap homes still go up on such land when the town
/// is short of them, as plain walk-ups.
pub const SLUM_MAX_LAND_VALUE: f32 = 0.5;

/// [r42-density] Most spaces a building's own garage has.
pub const PARKING_MAX: u16 = 400;

impl Building {
    /// The business operating here, if any.
    pub fn business(&self) -> Option<&Business> {
        self.business.as_ref()
    }

    /// The business operating here, to tend its books and stock (its trade
    /// changes through `World::set_business` or `World::retool_business`).
    pub fn business_mut(&mut self) -> Option<&mut Business> {
        self.business.as_mut()
    }

    /// Puts `z` in (or takes the business out with `None`). Only for a building not yet standing in a world (a new
    /// one being fitted out, a fixture) and for the world's own trade
    /// changes (`World::set_business`, `World::retool_business`): it skips
    /// the business's account and the lot's memory of the old trade.
    /// [r33-fixes] Crate-private; other crates' test fixtures use
    /// `nd_sim::testkit::fit_business`.
    pub(crate) fn put_business(&mut self, z: Option<Business>) {
        self.business = z;
    }

    /// Takes the business out, for the world's own trade changes
    /// (`World::retool_business`): see `put_business`.
    pub(crate) fn take_business(&mut self) -> Option<Business> {
        self.business.take()
    }

    /// Daily pay for a labourer on a building site.
    pub const SITE_WAGE: f32 = 70.0;

    pub fn new(lot: LotId, land_use: LandUse, floors: u8, tier: Tier, seed: u64, name: String, built_tick: u64, land_value: f32) -> Self {
        let mut b = Self {
            lot,
            land_use,
            floors,
            tier,
            seed,
            name,
            homes: 0,
            jobs: 0,
            residents: Vec::new(),
            households: Vec::new(),
            workers: Vec::new(),
            visitors: 0,
            built_tick,
            condition: 1.0,
            rent: 0.0,
            land_value,
            high_land_days: 0,
            redev_offer: None,
            prime_site: land_value >= SLUM_MAX_LAND_VALUE,
            split: 0,
            rooftop: 0,
            notice_until: None,
            empty_days: 0,
            rent_adj: 0.0,
            rent_adj_tier: 0,
            wage_adj: 0.0,
            place: None,
            business: None,
            parking_capacity: 0,
            parking_used: 0,
            parking_peak: 0,
            parking_price: 0.0,
            city_parking: false,
            rangers: 0,
            plant: None,
            plant_scale: None,
            battery: None,
            powered: 1.0,
            unpowered_hours_today: 0,
            depot: false,
            rail: None,
            rail_inbound: Vec::new(),
            rail_outbound: 0.0,
            port: None,
            airport: None,
            military: false,
            construction: None,
            service: None,
            demolition: None,
            look: None,
            metro: false,
            cable: false,
            annex: None,
            back_jobs: 0,
            back_homes: 0,
            back_beds: 0,
            back_spaces: 0,
            mall_bays: 0,
            extension: None,
            plot: Default::default(),
            units: Vec::new(),
            unit_of: None,
            ground: 0.0,
            post_m2: 0.0,
        };
        b.recompute_capacity();
        b.update_rent(land_value);
        b
    }

    pub fn is_parking(&self) -> bool {
        self.business.as_ref().map_or(false, |b| b.kind == Business::PARKING_KIND)
    }

    /// A power plant or a grid battery: part of the grid, not a place
    /// anyone lives, shops or visits.
    pub fn is_power(&self) -> bool {
        self.plant.is_some() || self.battery.is_some()
    }

    /// [review] One of the city's own structures, put down by the player
    /// with the Build window: a plant or battery, bus depot, rail yard or
    /// station, dock, service or attraction, metro station, city car park
    /// or cargo hub. Its ground is the city's; the market never buys it,
    /// and only the player removes it. The one source of truth behind
    /// `World::is_civic_structure` and `World::is_city_building`, which
    /// disagreed with each other and with [`Building::is_special`] (city
    /// car parks and cargo hubs were missing here, annexes there).
    pub fn is_city_structure(&self) -> bool {
        self.is_power() || self.depot || self.rail.is_some() || self.port.is_some() || self.airport.is_some() || self.military || self.service.is_some() || self.metro || self.cable || self.city_parking || self.business.as_ref().is_some_and(|z| z.kind == crate::market::BusinessKind::CargoHub)
    }

    /// Not an ordinary grown building: a city structure
    /// ([`Building::is_city_structure`]) or a campus's special annex. Never
    /// upgraded, redeveloped or counted towards density. (A dock was
    /// missing here once: the daily market update retiered shipping ports
    /// and recomputed their jobs as an ordinary industrial building; city
    /// car parks and cargo hubs were, until the review.)
    pub fn is_special(&self) -> bool {
        self.is_city_structure() || self.annex.is_some_and(|a| a.special()) || self.is_tenant()
    }

    /// [tenants] A business renting units in another building
    /// (`unit_of`), not a structure of its own: special (never upgraded,
    /// redeveloped, bought or counted as a building), drawn as its host.
    pub fn is_tenant(&self) -> bool {
        self.unit_of.is_some()
    }

    /// [tenants] Units to let.
    pub fn vacant_units(&self) -> usize {
        self.units.iter().filter(|u| u.vacant()).count()
    }

    pub fn parking_free(&self) -> u16 {
        self.parking_capacity.saturating_sub(self.parking_used)
    }

    /// Share of spaces in use, for car parks whose look shows it: parking
    /// businesses and the malls' own.
    pub fn parking_visual(&self) -> Option<f32> {
        if (self.is_parking() || self.plot.form.is_some_and(|f| f.is_mall())) && self.parking_capacity > 0 {
            Some(self.parking_used as f32 / self.parking_capacity as f32)
        } else {
            None
        }
    }

    pub fn under_construction(&self) -> bool {
        self.construction.is_some()
    }

    /// [under-construction] Open as its finished self: not a building site
    /// and not coming down. A site has its crew and nothing else: no
    /// visitors or customers, no homes or permanent jobs, no service cover,
    /// no power, no parking, no transit, no pull on tourists or land value.
    /// Every system that picks a building as a destination or lets it act
    /// on the city asks this. (Derelict buildings still operate, badly;
    /// callers that shut them out too check `is_derelict` beside it.)
    pub fn operating(&self) -> bool {
        self.construction.is_none() && self.demolition.is_none()
    }

    /// Coming down, with nothing to follow on the lot.
    pub fn being_demolished(&self) -> bool {
        self.demolition.as_ref().is_some_and(|d| d.clear_lot)
    }

    pub fn recompute_capacity(&mut self) {
        if let Some(d) = self.demolition.as_ref().filter(|_| self.construction.is_some()) {
            // A demolition site: the only work is the wrecking crew's.
            self.homes = 0;
            self.jobs = Demolition::crew(d.floors);
            self.parking_capacity = 0;
            return;
        }
        if let Some(c) = &self.construction {
            // A building site: nobody lives here yet, and the only work is
            // for the crew putting it up. [r14-builders] A contractor in
            // town brings its own crew (its staff): no jobs on the site.
            // [r34-builders] One crew a site: no labourers hired on it.
            self.homes = 0;
            // [r37-econ] (audit item 22) A firm from out of town hires one
            // crew at the gate (`builders::CREW_SIZE`), whatever the height.
            // [r46-estates] Nobody at all while the site stands still.
            self.jobs = if c.held || c.contract.as_ref().is_some_and(|k| k.local().is_some()) { 0 } else { crate::builders::CREW_SIZE };
            self.parking_capacity = 0;
            return;
        }
        // [megacorp] A campus's offices, theatre or sports centre.
        if let Some(a) = self.annex.filter(|a| a.special()) {
            self.homes = 0;
            self.jobs = a.jobs();
            self.parking_capacity = 6;
            return;
        }
        if self.is_parking() || self.is_special() {
            return;
        }
        let f = self.floors as u16;
        // [r42-density] Homes go by the floor, posts by the floor area
        // (`crate::posts`): as the place opened, or what its business has
        // filled its floors to since (`World::open_posts`).
        let area = self.floor_area();
        let homes = if self.land_use == LandUse::Residential { f * self.homes_per_floor() } else { 0 };
        let jobs = match self.land_use {
            LandUse::Residential => 0,
            LandUse::Park => 1 + self.rangers,
            _ if self.post_m2 > 0.0 => crate::posts::posts_at(area, self.post_m2).max(1),
            LandUse::Commercial if self.plot.tower.is_some() => crate::posts::posts_at(area, crate::posts::OPENING_TOWER),
            lu => crate::posts::opening_posts(lu, area, self.floors, self.plots()),
        };
        // [land] A one-storey row of cheap homes (shacks, a trailer park,
        // huts) houses as many as the two-storey walk-up it replaces; a
        // building over merged plots holds as much per plot; a McMansion or
        // a mansion is one household's.
        let (homes, jobs) = match self.plot.form {
            Some(form) if form.owner_occupied() => (1, 0),
            // [supertall] A league tower: homes or offices by its floors,
            // with diminishing returns up the shaft and a hard cap, plus a
            // little for the podium on each extra plot; one tower should
            // not swamp a city's balance.
            Some(crate::estate::Form::Tower) if self.plot.tower.is_some() => {
                let eff = crate::towers::effective_floors(self.floors);
                let podium = self.plot.extra_lots.len() as f32;
                match self.land_use {
                    LandUse::Residential => ((eff * 2.0 + podium * 6.0).min(900.0) as u16, 0),
                    _ => (homes, jobs),
                }
            }
            // [r42-density] A podium tower: its shaft's floor area in apartments.
            Some(crate::estate::Form::PodiumTower) => (self.podium_homes(), jobs),
            // [r46-estates] An estate's block: whole apartments on its floors.
            Some(crate::estate::Form::EstateBlock) => (crate::housing::block_homes(self.storey_m2(1), self.floors, self.tier), jobs),
            // [megablocks] An arcology's homes are its towers' (its plan);
            // its jobs are all in its units (tenants), none its own.
            Some(crate::estate::Form::MegaBlock) if self.plot.megablock.is_some() => (self.plot.megablock.map_or(0, |m| m.homes), 0),
            _ => {
                let homes = if self.land_use == LandUse::Residential && self.tier == Tier::Low && self.floors == 1 { 6 } else { homes };
                (homes * self.plots(), jobs)
            }
        };
        // [r26-backlots] A granny flat or a second block on its back plot.
        let homes = if homes > 0 { homes.saturating_add(self.back_homes) } else { homes };
        self.homes = homes;
        self.jobs = jobs;
        // [tenants] Jobs split over the units by floor area; the building's
        // own business has those of its own units only.
        if !self.units.is_empty() {
            self.jobs = self.split_unit_jobs();
        }
        // [r23-backlots] The wings over its back plots: the firm that bought
        // them has their jobs, not the building's tenants.
        // A home block with its own shop business counts its wing's jobs too.
        let has_wing_firm = jobs > 0 || self.business.is_some();
        if has_wing_firm {
            self.jobs = self.jobs.saturating_add(self.back_jobs);
        }
        // [r34-builders] A contractor's posts are its crews' (taken on and
        // let go with its order book), not its yard's floors.
        if let Some(n) = self.business.as_ref().filter(|z| z.kind == crate::market::BusinessKind::Contractor).map(|z| z.crews).filter(|n| *n > 0) {
            self.jobs = n * crate::builders::CREW_SIZE;
        }
        // [r39-hunt] (BH-10) A cab company's are its drivers' shifts: its
        // yard has no floors, and a recount left it with none.
        if self.business.as_ref().is_some_and(|z| z.kind == crate::market::BusinessKind::TaxiCompany) {
            self.jobs = crate::taxi::COMPANY_JOBS;
        }
        // Towers bring their own parking; middle blocks squeeze in a few spaces.
        // [r42-density] Reckoned on the posts its floors open with (a space
        // for about 120 m2 of offices), not on how full they are since.
        let desks = crate::posts::opening_posts(self.land_use, area, self.floors, self.plots()).saturating_add(if has_wing_firm { self.back_jobs } else { 0 });
        self.parking_capacity = match self.tier {
            Tier::High => (homes + desks) / 2 + 2,
            Tier::Mid => (homes + desks) / 4,
            Tier::Low => 0,
        }
        .min(PARKING_MAX);
        match self.plot.form {
            // [malls] The bays of a mall's own car park, as drawn
            // (`World::count_mall_bays`).
            Some(f) if f.is_mall() => self.parking_capacity = self.mall_bays,
            // [megablocks] Car decks in the podium.
            Some(crate::estate::Form::MegaBlock) => self.parking_capacity = (homes as f32 * crate::megablock::PARKING_PER_HOME) as u16 + 40,
            _ => {}
        }
        // [r26-backlots] Its own car park on the plot behind.
        self.parking_capacity = self.parking_capacity.saturating_add(self.back_spaces);
        // [r7-citizen-story] A park has no garage: a car "in its spaces"
        // stood nowhere that is drawn (Harvey: "the car disappeared").
        // [r8-parks] A park's spaces are the bays of its car park, out in
        // the open, set by the world from its plan (`World::sync_park_bays`).
        if self.land_use == LandUse::Park {
            self.parking_capacity = 0;
        }
    }

    /// [r42-density] Plots it stands on.
    pub fn plots(&self) -> u16 {
        1 + self.plot.extra_lots.len() as u16
    }

    /// [r42-density] The ground it stands on, m2 (a middling plot each while
    /// nobody has measured it).
    pub fn ground_m2(&self) -> f32 {
        if self.ground > 0.0 { self.ground } else { crate::posts::PLOT_M2 * self.plots() as f32 }
    }

    /// [r42-density] Gross floor area of one floor, m2: `floor` counted
    /// from the street (a podium fills its plot, the tower over it does
    /// not).
    pub fn storey_m2(&self, floor: u8) -> f32 {
        let cover = match self.plot.form {
            Some(crate::estate::Form::PodiumTower) if floor < crate::podium::podium_floors(self.floors) => crate::podium::PODIUM_COVER,
            Some(crate::estate::Form::PodiumTower) => crate::podium::TOWER_COVER,
            // [r46-estates] An estate's block stands in its garden: its
            // ground is what it covers (`World::measure_ground`).
            Some(crate::estate::Form::EstateBlock) => 1.0,
            _ => crate::posts::BUILT_COVER,
        };
        self.ground_m2() * cover
    }

    /// [r42-density] Gross floor area of the whole building, m2. A league
    /// tower's upper floors thin out (`towers::effective_floors`).
    pub fn floor_area(&self) -> f32 {
        match self.plot.form {
            Some(crate::estate::Form::PodiumTower) => crate::podium::floor_area(self.ground_m2(), self.floors),
            Some(crate::estate::Form::Tower) => self.storey_m2(0) * crate::towers::effective_floors(self.floors),
            _ => self.storey_m2(0) * self.floors.max(1) as f32,
        }
    }

    /// [r42-density] Homes in a podium tower: its shaft's floor area in
    /// apartments of its tier (`posts::apartment_m2`), more in split ones.
    fn podium_homes(&self) -> u16 {
        if self.land_use != LandUse::Residential {
            return 0;
        }
        let up = self.floors.saturating_sub(crate::podium::podium_floors(self.floors)) as f32;
        let split = self.homes_per_floor() as f32 / split_homes(self.tier, 0) as f32;
        (self.storey_m2(self.floors) * up / crate::posts::apartment_m2(self.tier) * split).round().clamp(1.0, 1200.0) as u16
    }

    /// [r42-density] Posts `u` opens with here, whoever takes it.
    fn unit_opening(&self, u: &Unit) -> u16 {
        let n = if self.plot.form == Some(crate::estate::Form::MegaBlock) {
            // [megablocks] An arcology's halls open full of people.
            crate::megablock::unit_jobs(u.shopfront, u.area)
        } else if self.plot.form.is_some_and(|f| f.is_mall()) {
            crate::posts::posts_at(u.area, crate::posts::OPENING_MALL)
        } else {
            crate::posts::unit_opening_posts(u.shopfront, u.area, self.plot.tower.is_some())
        };
        n.max(if u.shopfront { 2 } else { 1 })
    }

    /// [r42-density] The posts its own business opened with: the measure of
    /// the building (what it is worth), however full its floors are since.
    pub fn posts_as_opened(&self) -> u16 {
        if !self.units.is_empty() {
            return self.units.iter().filter(|u| u.occupant == Occupant::Main).map(|u| self.unit_opening(u)).sum();
        }
        if self.post_m2 <= 0.0 {
            return self.jobs;
        }
        let area = self.floor_area();
        match self.land_use {
            LandUse::Commercial if self.plot.tower.is_some() => crate::posts::posts_at(area, crate::posts::OPENING_TOWER),
            lu => crate::posts::opening_posts(lu, area, self.floors, self.plots()),
        }
    }

    /// [tenants] [r42-density] Each unit's posts from its own floor area
    /// (`crate::posts`): as whoever has it runs it, or as it opens. Returns
    /// the posts of the units the building's own business has.
    fn split_unit_jobs(&mut self) -> u16 {
        let posts: Vec<u16> = self.units.iter().map(|u| if u.post_m2 > 0.0 { crate::posts::posts_at(u.area, u.post_m2).max(if u.shopfront { 2 } else { 1 }) } else { self.unit_opening(u) }).collect();
        let mut own = 0u16;
        for (u, n) in self.units.iter_mut().zip(posts) {
            u.jobs = n;
            if u.occupant == Occupant::Main {
                own += n;
            }
        }
        own
    }

    /// Homes and jobs the building will have once construction is over.
    pub fn planned_capacity(&self) -> (u16, u16) {
        if self.being_demolished() {
            return (0, 0);
        }
        if self.construction.is_none() {
            return (self.homes, self.jobs);
        }
        // [r19-civic] A city structure opens with the staff it was placed with.
        if let Some(plan) = self.construction.as_ref().and_then(|c| c.civic) {
            return (0, plan.jobs);
        }
        let mut done = self.clone();
        done.construction = None;
        done.demolition = None;
        done.recompute_capacity();
        (done.homes, done.jobs)
    }

    /// [r45-homes] The rent of a home here against its class's ordinary one,
    /// by the land and the market (its condition and the size of its flats
    /// come on top): about 0.6 on worthless land, 1.3 on the dearest.
    pub fn rent_level(&self) -> f32 {
        (0.6 + self.land_value) * (1.0 + self.rent_adj)
    }

    pub fn update_rent(&mut self, land_value: f32) {
        self.land_value = land_value;
        self.rent = self.tier.base_rent() * (0.6 + land_value) * (0.7 + 0.3 * self.condition) * (1.0 + self.rent_adj) * self.split_rent_factor();
        // [land] Bought outright: the household that owns it pays no rent.
        if self.plot.form.is_some_and(|f| f.owner_occupied()) {
            self.rent = 0.0;
        }
    }

    /// Daily wage for a job here. [r15-money] A civic job pays 100 (it was
    /// 125 while nobody paid it): the treasury pays its own staff now (the
    /// offices on civic ground are paid from away), and at 125 Harvey's
    /// day-80 city would spend far more on them than its old surplus.
    pub fn wage(&self) -> f32 {
        if self.construction.is_some() {
            return Self::SITE_WAGE;
        }
        Self::base_wage(self.land_use) * self.tier.wage_multiplier() * (1.0 + self.wage_adj)
    }

    /// The wage of a job of this land use before tier and market.
    pub fn base_wage(land_use: LandUse) -> f32 {
        match land_use {
            LandUse::Industrial => 65.0,
            LandUse::Commercial => 90.0,
            LandUse::Entertainment => 80.0,
            LandUse::Civic => 100.0,
            LandUse::Park => 50.0,
            LandUse::Residential => 0.0,
        }
    }

    /// [r25-dense] People a home here is meant for: 3 / 4 / 5 by tier
    /// (the room stress counts crowding against), less in split flats (the
    /// floor's room shared by more homes).
    pub fn room_per_home(&self) -> f32 {
        let room = match self.tier {
            Tier::Low => 3.0,
            Tier::Mid => 4.0,
            Tier::High => 5.0,
        };
        room * split_homes(self.tier, 0) as f32 / self.homes_per_floor() as f32
    }

    /// [r25-dense] Homes a floor: Low 3, Mid 2, High 1, more in split
    /// flats (`split_homes`).
    pub fn homes_per_floor(&self) -> u16 {
        split_homes(self.tier, self.split)
    }

    /// [r25-dense] Rent per home in split flats: x0.8 at split 1, x0.6 at
    /// split 2. Per floor the landlord earns more (Low: 3 x 1 -> 4 x 0.8 =
    /// 3.2 -> 6 x 0.6 = 3.6), so rent per m² rises as in Hong Kong's
    /// subdivided flats.
    pub fn split_rent_factor(&self) -> f32 {
        // (High flats are never split.)
        if self.tier == Tier::High {
            return 1.0;
        }
        match self.split.min(2) {
            0 => 1.0,
            1 => 0.8,
            _ => 0.6,
        }
    }

    /// [r25-dense] (Harvey's answer 3) The split this block of homes would
    /// be refitted to `to` at and keep at least the homes it has: the least
    /// that does, or `None` (a Mid floor of 2 would hold one High flat).
    /// [r39-hunt] (BH-7) Counted on the building itself: by homes a floor
    /// alone a one-story Low block (6 homes, not 3) was refitted to 3 with
    /// its 6 households still in it.
    pub fn refit_split(&self, to: Tier) -> Option<u8> {
        (0..=2u8).find(|&s| {
            let mut n = self.clone();
            n.tier = to;
            n.split = s;
            n.recompute_capacity();
            n.homes >= self.homes
        })
    }

    /// Homes not taken by a household.
    pub fn free_homes(&self) -> u16 {
        // [r21-homeless] Nobody moves into a building under notice.
        if self.notice_until.is_some() {
            return 0;
        }
        self.homes.saturating_sub(self.households.len() as u16)
    }

    /// When the doors are open: the business's hours, round the clock for
    /// everything else (parks, plants, homes).
    pub fn opening_hours(&self) -> Hours {
        if let Some(s) = self.service {
            return s.kind.hours();
        }
        // [megacorp] A campus's offices, theatre or sports centre.
        if let Some(a) = self.annex.filter(|a| a.special()) {
            return a.hours();
        }
        // [stories] A late licence keeps it open longer.
        self.business.as_ref().map_or(Hours::ALWAYS, |z| z.kind.hours().later(z.late_hours))
    }

    /// Hours a worker with `seed` works here. Building sites work days.
    /// [r19-staff] The shift of a worker holding `role` here: a driver of
    /// a place that keeps day hours works the freight day (lorries leave
    /// from five until eight, `world/delivery_hours.rs`), the early half
    /// (05-13) or the late (12-20) by the person; everyone else (and
    /// drivers of a place open round the clock) `shift_for`.
    pub fn shift_of(&self, seed: u64, role: Option<crate::roles::Role>) -> Hours {
        let base = self.shift_for(seed);
        let open = match (&self.service, &self.business) {
            (Some(s), _) => s.kind.hours(),
            (None, Some(z)) => z.kind.hours(),
            _ => Hours::new(8, 17),
        };
        if !role.is_some_and(|r| r.drives_trucks()) || open.always() || self.construction.is_some() {
            return base;
        }
        if crate::hash::mix(seed, 0xD12_7E55) % 2 == 0 { Hours::new(5, 13) } else { Hours::new(12, 20) }
    }

    /// The shift a place gives a worker with `seed`, before their role:
    /// for staffing (`world/services/staffing.rs`) and `shift_of`. People
    /// code asks `World::work_shift` (audit #8).
    pub(crate) fn shift_for(&self, seed: u64) -> Hours {
        // [r34-builders] A contractor's crews keep the sites' hours (they
        // work on them; a site goes only with its crew there): its business
        // hours' shifts had most of a crew at home while the site worked.
        if self.construction.is_some() || self.business.as_ref().is_some_and(|z| z.kind == crate::market::BusinessKind::Contractor) {
            return Hours::new(7, 17);
        }
        // Stations, hospitals and dispatch run 24 h in three shifts.
        if let Some(s) = self.service {
            return s.kind.hours().shift(seed);
        }
        match &self.business {
            Some(z) => z.kind.hours().shift(seed),
            None => Hours::new(8, 17),
        }
    }

    /// [r37-people] (audit #90) Someone who neither lives nor works here
    /// came in (a visit, a seat, lunch, a night out, a hospital visit).
    pub fn enter_visit(&mut self) {
        self.visitors = self.visitors.saturating_add(1);
    }

    /// [r37-people] (audit #90) A visitor left.
    pub fn leave_visit(&mut self) {
        self.visitors = self.visitors.saturating_sub(1);
    }

    /// [r37-people] (audit #90) Everyone is out (a building pulled down, a
    /// unit given up).
    pub fn clear_visitors(&mut self) {
        self.visitors = 0;
    }

    /// Customers it can serve at once; unlimited for places without a door
    /// count (parks, offices).
    pub fn customer_capacity(&self) -> u16 {
        match self.business.as_ref().and_then(|z| z.kind.customers_per_job()) {
            Some(per) => (self.jobs * per).max(8),
            None => u16::MAX,
        }
    }

    /// Built, not derelict or shut down, and with room inside.
    pub fn takes_customers(&self) -> bool {
        self.operating() && !self.is_derelict() && self.business.as_ref().is_none_or(|z| !z.closed) && self.visitors < self.customer_capacity()
    }

    /// Open to a customer at `hour`: `takes_customers` and inside its
    /// opening hours.
    pub fn serves_at(&self, hour: u8) -> bool {
        self.takes_customers() && self.opening_hours().contains(hour)
    }

    pub fn free_jobs(&self) -> u16 {
        // [r15-money] A shut business has no jobs going.
        if self.business.as_ref().is_some_and(|z| z.closed) {
            return 0;
        }
        self.jobs.saturating_sub(self.workers.len() as u16)
    }

    pub fn occupancy(&self) -> usize {
        self.residents.len() + self.workers.len() + self.visitors as usize
    }

    /// Run down past use. Never a park: how a park is kept is its own
    /// measure (`ParkState::kept`), not the building's wear.
    /// [r15-polish] A condition, not emptiness: shown to the player and the
    /// API as "dilapidated". No business opens in its free units and nobody
    /// shops here, but households stay and move in (F11: 5,916 people lived
    /// in Harvey's "derelict" towers): it is the cheapest home there is.
    /// [r45-homes] Its rents then mend it (`World::kept_at`), so a derelict
    /// block is one that is mostly empty, or that a fire has gutted.
    pub fn is_derelict(&self) -> bool {
        self.land_use != LandUse::Park && self.condition < 0.3
    }

    /// Fraction of jobs filled.
    /// [r37-econ] (audit item 63) Staffed at least `share` (a building with
    /// no posts counts as staffed).
    pub fn staffed_at(&self, share: f32) -> bool {
        self.jobs == 0 || self.staffing() >= share
    }

    pub fn staffing(&self) -> f32 {
        if self.jobs == 0 {
            0.0
        } else {
            (self.workers.len() as f32 / self.jobs as f32).clamp(0.0, 1.0)
        }
    }
}

/// [r34-wild] For `skip_serializing_if` on a count.
pub(crate) fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

/// [r37-people] (audit #8) The hours `c` works: their workplace's shift
/// for them, by person and role (`Building::shift_of`), or None without a
/// job. The one reading of a person's shift: `World::work_shift` and
/// `World::on_shift` for code holding the world.
pub fn work_shift(buildings: &slotmap::SlotMap<BuildingId, Building>, c: &crate::citizens::Citizen) -> Option<Hours> {
    c.work.and_then(|w| buildings.get(w)).map(|b| b.shift_of(c.seed, c.role))
}
