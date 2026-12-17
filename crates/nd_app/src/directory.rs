//! [directory] The city's directory: every business and every person as a
//! row, for City Data's Directory tab (`ui/directory.rs`) and the remote
//! API's `directory` query. No egui here: the rows are read from the world
//! in one pass (a snapshot the page keeps for a few seconds), and the sort
//! and the filter are pure functions over them, tested below.
//!
//! A row holds what its columns show, already worked out (names of the
//! workplace and home, the street, the district, the state), so sorting
//! ten thousand people is a sort of plain values, never a walk of the
//! world. `order` filters and sorts and returns indices into the rows;
//! missing values (no rating yet, no job) sit at the bottom whichever way
//! the column runs, and ties fall back to the name, then the row's place,
//! so the order is stable.

use std::cmp::Ordering;

use bevy::math::Vec2;
use nd_sim::citizens::{LifeStage, TripMode};
use nd_sim::estate::{Class, OwnerKind};
use nd_sim::{Activity, BuildingId, BusinessKind, CitizenId, IncidentKind, World};
use crate::ui::fmt::capitalise;

// ── what a column sorts by ─────────────────────────────────────────────────

/// One cell's sort key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key<'a> {
    Num(f64),
    Text(&'a str),
    /// No value: always sorted last.
    None,
}

/// Case-blind text order without allocating.
fn text_cmp(a: &str, b: &str) -> Ordering {
    a.bytes().map(|c| c.to_ascii_lowercase()).cmp(b.bytes().map(|c| c.to_ascii_lowercase()))
}

/// Order two keys in a direction; `None` last either way.
fn key_cmp(a: Key, b: Key, desc: bool) -> Ordering {
    let o = match (a, b) {
        (Key::None, Key::None) => return Ordering::Equal,
        (Key::None, _) => return Ordering::Greater,
        (_, Key::None) => return Ordering::Less,
        (Key::Num(x), Key::Num(y)) => x.total_cmp(&y),
        (Key::Text(x), Key::Text(y)) => text_cmp(x, y),
        // Mixed kinds should not happen in one column: numbers first.
        (Key::Num(_), Key::Text(_)) => Ordering::Less,
        (Key::Text(_), Key::Num(_)) => Ordering::Greater,
    };
    if desc {
        o.reverse()
    } else {
        o
    }
}

/// Text, or no value when empty.
fn text(s: &str) -> Key<'_> {
    if s.is_empty() {
        Key::None
    } else {
        Key::Text(s)
    }
}

/// A table of rows the directory can sort and filter.
pub trait Row {
    /// The columns, in the order they show.
    type Col: Copy + PartialEq + 'static;
    fn key(&self, c: Self::Col) -> Key<'_>;
    fn name(&self) -> &str;
    fn matches(&self, f: &Filter) -> bool;
}

/// What narrows the rows: a search over names, streets and kinds, and the
/// pickers. `None` is "all".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    /// Words to find, case-blind; every word must appear somewhere in the
    /// row's text (name, kind, owner, street, district, workplace, home).
    pub search: String,
    pub district: Option<String>,
    /// Businesses: one kind.
    pub kind: Option<BusinessKind>,
    /// Businesses: one state.
    pub state: Option<BizState>,
    /// People: one class.
    pub class: Option<Class>,
    /// People: one status.
    pub status: Option<Status>,
    /// [companies] Companies: one kind of owner (`CompanySummary::kind_key`).
    pub owner_kind: Option<&'static str>,
}

/// The text a row's search looks in: its parts, lower case, in one string.
fn hay_of(parts: &[&str]) -> String {
    let mut h = String::with_capacity(parts.iter().map(|p| p.len() + 1).sum());
    for p in parts {
        for ch in p.chars() {
            h.extend(ch.to_lowercase());
        }
        h.push(' ');
    }
    h
}

/// Every word of `search` in `hay` (both lower case already: `order`
/// lowers the search once).
fn found(hay: &str, search: &str) -> bool {
    search.split_whitespace().all(|w| hay.contains(w))
}

/// The rows that pass the filter, sorted by `col` (descending when
/// `desc`), as indices into `rows`.
pub fn order<R: Row>(rows: &[R], f: &Filter, col: R::Col, desc: bool) -> Vec<u32> {
    let lowered;
    let f = if f.search.chars().any(char::is_uppercase) {
        lowered = Filter { search: f.search.to_lowercase(), ..f.clone() };
        &lowered
    } else {
        f
    };
    let mut idx: Vec<u32> = (0..rows.len() as u32).filter(|&i| rows[i as usize].matches(f)).collect();
    idx.sort_by(|&a, &b| {
        let (ra, rb) = (&rows[a as usize], &rows[b as usize]);
        key_cmp(ra.key(col), rb.key(col), desc).then_with(|| text_cmp(ra.name(), rb.name())).then(a.cmp(&b))
    });
    idx
}

// ── businesses ─────────────────────────────────────────────────────────────

/// Where a business stands right now, most urgent first (the sort order).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BizState {
    /// The building is still going up.
    Building,
    /// Five days broke in a row: out of business.
    Shut,
    /// In debt (or a day broke) and still trading.
    Broke,
    /// Open hours, but nobody on the staff.
    NoStaff,
    Open,
    /// Outside its hours.
    AfterHours,
}

impl BizState {
    pub const ALL: [BizState; 6] = [BizState::Building, BizState::Shut, BizState::Broke, BizState::NoStaff, BizState::Open, BizState::AfterHours];

    pub fn label(self) -> &'static str {
        match self {
            BizState::Building => "being built",
            BizState::Shut => "out of business",
            BizState::Broke => "broke",
            BizState::NoStaff => "no staff",
            BizState::Open => "open",
            BizState::AfterHours => "closed",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            BizState::Building => "building",
            BizState::Shut => "shut",
            BizState::Broke => "broke",
            BizState::NoStaff => "no_staff",
            BizState::Open => "open",
            BizState::AfterHours => "closed",
        }
    }

    /// [r39-hunt] (BH-6) How business `z` in `b` stands at `hour`: the one
    /// answer for the directory and the market page (which called every
    /// business not shut for good "open now", at midnight too).
    pub fn of(b: &nd_sim::buildings::Building, z: &nd_sim::market::Business, hour: u8) -> BizState {
        match BizState::doors(b, z, hour) {
            s @ (BizState::Building | BizState::Shut) => s,
            _ if z.broke_days > 0 || z.money < -300.0 => BizState::Broke,
            s => s,
        }
    }

    /// Is it trading at `hour`? A shop in the red still is: what both pages
    /// count as "open now".
    pub fn trading(b: &nd_sim::buildings::Building, z: &nd_sim::market::Business, hour: u8) -> bool {
        BizState::doors(b, z, hour) == BizState::Open
    }

    /// Its doors at `hour`, whatever its money (never `Broke`).
    fn doors(b: &nd_sim::buildings::Building, z: &nd_sim::market::Business, hour: u8) -> BizState {
        if b.construction.is_some() {
            BizState::Building
        } else if z.closed {
            BizState::Shut
        } else if !z.kind.hours().contains(hour) {
            BizState::AfterHours
        } else if b.jobs > 0 && b.workers.is_empty() {
            BizState::NoStaff
        } else {
            BizState::Open
        }
    }

    pub fn parse(s: &str) -> Option<BizState> {
        let s = s.trim().to_ascii_lowercase().replace([' ', '-'], "_");
        let s = if s == "under_construction" { "building".to_string() } else { s };
        BizState::ALL.into_iter().find(|x| x.key() == s || x.label().replace(' ', "_") == s)
    }
}

/// One business, as its row shows it.
#[derive(Clone, Debug)]
pub struct BizRow {
    pub id: BuildingId,
    pub name: String,
    pub kind: BusinessKind,
    /// "Grocery", "Mill · farming".
    pub kind_label: String,
    /// Who owns it: a chain, a developer, a billionaire, a founder; empty
    /// for an independent.
    pub owner: String,
    /// "chain", "developer", "billionaire", "person", "household", ...
    pub owner_kind: &'static str,
    pub district: String,
    pub street: String,
    pub staff: u16,
    pub jobs: u16,
    pub revenue_today: f32,
    pub spend_today: f32,
    /// Yesterday's takings and net, from the closed books.
    pub revenue_yesterday: Option<f32>,
    pub profit_yesterday: Option<f32>,
    pub money: f32,
    /// Stars (1-5) and how many visits rated it; `None` before anyone has.
    pub rating: Option<f32>,
    pub rated: u32,
    /// People who walked past its door today.
    pub footfall: u32,
    pub state: BizState,
    /// Trading this hour ([`BizState::trading`]), in the red or not.
    pub trading: bool,
    pub pos: Option<Vec2>,
    /// Lower-case text the search looks in.
    hay: String,
}

/// The business table's columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BizCol {
    Name,
    Kind,
    Owner,
    District,
    Street,
    Staff,
    Today,
    Yesterday,
    Profit,
    Money,
    Rating,
    Footfall,
    State,
}

impl BizCol {
    pub const ALL: [BizCol; 13] = [
        BizCol::Name,
        BizCol::Kind,
        BizCol::Owner,
        BizCol::District,
        BizCol::Street,
        BizCol::Staff,
        BizCol::Today,
        BizCol::Yesterday,
        BizCol::Profit,
        BizCol::Money,
        BizCol::Rating,
        BizCol::Footfall,
        BizCol::State,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BizCol::Name => "name",
            BizCol::Kind => "kind",
            BizCol::Owner => "owner",
            BizCol::District => "district",
            BizCol::Street => "street",
            BizCol::Staff => "staff",
            BizCol::Today => "in today",
            BizCol::Yesterday => "in yday",
            BizCol::Profit => "net yday",
            BizCol::Money => "cash",
            BizCol::Rating => "rating",
            BizCol::Footfall => "footfall",
            BizCol::State => "state",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            BizCol::Name => "name",
            BizCol::Kind => "kind",
            BizCol::Owner => "owner",
            BizCol::District => "district",
            BizCol::Street => "street",
            BizCol::Staff => "staff",
            BizCol::Today => "revenue_today",
            BizCol::Yesterday => "revenue_yesterday",
            BizCol::Profit => "profit_yesterday",
            BizCol::Money => "money",
            BizCol::Rating => "rating",
            BizCol::Footfall => "footfall",
            BizCol::State => "state",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            BizCol::Name => "The business's name (its building's)",
            BizCol::Kind => "What it does, and its industry",
            BizCol::Owner => "Who owns the building: a chain, a developer, a billionaire or a founder; blank for an independent",
            BizCol::District => "The district it stands in",
            BizCol::Street => "The street it fronts",
            BizCol::Staff => "Staff on the books of the jobs it has",
            BizCol::Today => "Takings today so far",
            BizCol::Yesterday => "Takings yesterday",
            BizCol::Profit => "Yesterday's takings less what it paid out (wages, inputs, tax)",
            BizCol::Money => "Cash in hand",
            BizCol::Rating => "Stars from the people who visited",
            BizCol::Footfall => "People who walked past its door today",
            BizCol::State => "Open, closed for the night, short of staff, broke, out of business or still being built",
        }
    }

    /// Numbers sort biggest first on the first click.
    pub fn numeric(self) -> bool {
        matches!(self, BizCol::Staff | BizCol::Today | BizCol::Yesterday | BizCol::Profit | BizCol::Money | BizCol::Rating | BizCol::Footfall)
    }

    pub fn parse(s: &str) -> Option<BizCol> {
        let s = s.trim().to_ascii_lowercase().replace([' ', '-'], "_");
        let s = match s.as_str() {
            "revenue" | "today" | "takings" => "revenue_today",
            "yesterday" => "revenue_yesterday",
            "profit" | "net" => "profit_yesterday",
            "cash" => "money",
            "stars" => "rating",
            "jobs" | "workers" => "staff",
            "address" => "street",
            other => other,
        };
        BizCol::ALL.into_iter().find(|c| c.key() == s)
    }
}

impl Row for BizRow {
    type Col = BizCol;

    fn key(&self, c: BizCol) -> Key<'_> {
        let opt = |v: Option<f32>| v.map_or(Key::None, |x| Key::Num(x as f64));
        match c {
            BizCol::Name => Key::Text(&self.name),
            BizCol::Kind => Key::Text(&self.kind_label),
            BizCol::Owner => text(&self.owner),
            BizCol::District => text(&self.district),
            BizCol::Street => text(&self.street),
            // Staff, then the jobs it has.
            BizCol::Staff => Key::Num(self.staff as f64 + self.jobs as f64 / 100_000.0),
            BizCol::Today => Key::Num(self.revenue_today as f64),
            BizCol::Yesterday => opt(self.revenue_yesterday),
            BizCol::Profit => opt(self.profit_yesterday),
            BizCol::Money => Key::Num(self.money as f64),
            BizCol::Rating => opt(self.rating),
            BizCol::Footfall => Key::Num(self.footfall as f64),
            BizCol::State => Key::Num(self.state as u8 as f64),
        }
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn matches(&self, f: &Filter) -> bool {
        f.kind.is_none_or(|k| k == self.kind) && f.state.is_none_or(|s| s == self.state) && f.district.as_ref().is_none_or(|d| *d == self.district) && found(&self.hay, &f.search)
    }
}

/// What kind of owner, in a word.
pub fn owner_kind_label(k: &OwnerKind) -> &'static str {
    match k {
        OwnerKind::Firm { .. } => "chain",
        OwnerKind::Developer => "developer",
        OwnerKind::Household { .. } => "household",
        OwnerKind::Elite { .. } => "billionaire",
        OwnerKind::Person { .. } => "person",
        OwnerKind::MegaCorp { .. } => "mega-corp",
        OwnerKind::University { .. } => "university",
        OwnerKind::Company { .. } => "property company",
        OwnerKind::Builder { .. } => "builder",
    }
}

/// The street a lot fronts, by name.
fn street_of(w: &World, lot: &nd_sim::zoning::Lot) -> String {
    w.streets.of(lot.front_segment).map_or(String::new(), |s| s.name.clone())
}

/// Every business in town, as rows, in the world's order.
pub fn businesses(w: &World) -> Vec<BizRow> {
    let hour = w.clock.hour() as u8;
    w.buildings
        .iter()
        .filter_map(|(id, b)| b.business().map(|z| (id, b, z)))
        .map(|(id, b, z)| {
            let lot = w.lots.get(b.lot);
            let (owner, owner_kind) = match (w.owner_of(id), z.owner.and_then(|c| w.citizens.get(c))) {
                (Some((_, o)), _) => (o.name.clone(), owner_kind_label(&o.kind)),
                (None, Some(c)) => (c.name.clone(), "person"),
                (None, None) => (String::new(), ""),
            };
            let state = BizState::of(b, z, hour);
            let kind_label = match z.kind.industry() {
                Some(i) => format!("{} · {}", capitalise(z.kind.label()), i.label()),
                None => capitalise(z.kind.label()),
            };
            let district = w.district_of_lot(b.lot).map_or(String::new(), |d| d.name.clone());
            let street = lot.map_or(String::new(), |l| street_of(w, l));
            let rep = w.reputation(id).filter(|r| r.rated > 0);
            // [tenants] A tenant is found by the building it rents in too.
            let host = b.unit_of.and_then(|h| w.buildings.get(h)).map_or(String::new(), |h| h.name.clone());
            let hay = hay_of(&[&b.name, &kind_label, &owner, owner_kind, &street, &district, state.label(), &host]);
            BizRow {
                id,
                name: b.name.clone(),
                kind: z.kind,
                kind_label,
                owner,
                owner_kind,
                district,
                street,
                staff: b.workers.len() as u16,
                jobs: b.jobs,
                revenue_today: z.revenue_today,
                spend_today: z.spend_today,
                revenue_yesterday: z.books.last().map(|d| d.revenue),
                profit_yesterday: z.books.last().map(|d| d.revenue - d.spend),
                money: z.money,
                rating: rep.map(|r| r.stars()),
                rated: rep.map_or(0, |r| r.rated),
                footfall: lot.map_or(0, |l| l.footfall_today),
                state,
                trading: BizState::trading(b, z, hour),
                pos: w.building_lot(id).map(|l| l.center),
                hay,
            }
        })
        .collect()
}

// ── [companies] companies ───────────────────────────────────────────────────

/// One owner (a firm, a founder, a builder, a corp, the university, a
/// billionaire, a family, an old save's developer), as its row shows it.
#[derive(Clone, Debug)]
pub struct CompanyRow {
    pub owner: nd_sim::estate::OwnerId,
    pub name: String,
    /// What it is, in words, and its short key ("builder", "corp", ...).
    pub what: String,
    pub kind_key: &'static str,
    pub founder: String,
    pub properties: u32,
    pub value: f64,
    pub rent: f32,
    pub takings: f32,
    pub staff: u32,
    pub vehicles: u32,
    pub since_day: u32,
    /// Its newest history line, "day 63: renamed from ...".
    pub latest: String,
    pub livery: Option<u8>,
    pub district: String,
    /// Its HQ or biggest building, to select and fly to.
    pub flagship: Option<BuildingId>,
    pub pos: Option<Vec2>,
    pub size: f64,
    hay: String,
}

/// The company table's columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CompanyCol {
    Name,
    What,
    Founder,
    Properties,
    Value,
    Rent,
    Takings,
    Staff,
    Vehicles,
    Since,
    History,
}

impl CompanyCol {
    pub const ALL: [CompanyCol; 11] = [CompanyCol::Name, CompanyCol::What, CompanyCol::Founder, CompanyCol::Properties, CompanyCol::Value, CompanyCol::Rent, CompanyCol::Takings, CompanyCol::Staff, CompanyCol::Vehicles, CompanyCol::Since, CompanyCol::History];

    pub fn label(self) -> &'static str {
        match self {
            CompanyCol::Name => "name",
            CompanyCol::What => "what it is",
            CompanyCol::Founder => "founder",
            CompanyCol::Properties => "props",
            CompanyCol::Value => "value",
            CompanyCol::Rent => "rent yday",
            CompanyCol::Takings => "takings yday",
            CompanyCol::Staff => "staff",
            CompanyCol::Vehicles => "vehicles",
            CompanyCol::Since => "since",
            CompanyCol::History => "latest",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            CompanyCol::Name => "name",
            CompanyCol::What => "what",
            CompanyCol::Founder => "founder",
            CompanyCol::Properties => "properties",
            CompanyCol::Value => "value",
            CompanyCol::Rent => "rent",
            CompanyCol::Takings => "takings",
            CompanyCol::Staff => "staff",
            CompanyCol::Vehicles => "vehicles",
            CompanyCol::Since => "since",
            CompanyCol::History => "history",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            CompanyCol::Name => "The company's name (the swatch is its fleet livery)",
            CompanyCol::What => "What kind of owner it is: a builder and landlord, a firm, a founder, a mega-corp and its specialty, the university, a billionaire",
            CompanyCol::Founder => "The resident behind it",
            CompanyCol::Properties => "Buildings it owns",
            CompanyCol::Value => "What its buildings would sell for, summed",
            CompanyCol::Rent => "Rent its tenants paid it yesterday",
            CompanyCol::Takings => "What its own businesses took yesterday",
            CompanyCol::Staff => "People working in its buildings",
            CompanyCol::Vehicles => "Vehicles it runs now: cabs, tow and garbage trucks, lorries and vans on the road",
            CompanyCol::Since => "The day it was founded (or came to own something here)",
            CompanyCol::History => "The latest thing that happened to it (founded, grew, renamed, merged, sold up); the search looks through all of it",
        }
    }

    pub fn numeric(self) -> bool {
        matches!(self, CompanyCol::Properties | CompanyCol::Value | CompanyCol::Rent | CompanyCol::Takings | CompanyCol::Staff | CompanyCol::Vehicles | CompanyCol::Since)
    }

    pub fn parse(s: &str) -> Option<CompanyCol> {
        let s = s.trim().to_ascii_lowercase().replace([' ', '-'], "_");
        let s = match s.as_str() {
            "kind" | "type" => "what",
            "props" | "holdings" | "buildings" => "properties",
            "worth" | "size" => "value",
            "revenue" => "takings",
            "fleet" => "vehicles",
            "founded" | "day" => "since",
            "latest" => "history",
            other => other,
        };
        CompanyCol::ALL.into_iter().find(|c| c.key() == s)
    }
}

impl Row for CompanyRow {
    type Col = CompanyCol;

    fn key(&self, c: CompanyCol) -> Key<'_> {
        match c {
            CompanyCol::Name => Key::Text(&self.name),
            CompanyCol::What => Key::Text(&self.what),
            CompanyCol::Founder => text(&self.founder),
            // Properties, then their value.
            CompanyCol::Properties => Key::Num(self.properties as f64 + (self.value / 1e15).min(0.5)),
            CompanyCol::Value => Key::Num(self.value),
            CompanyCol::Rent => Key::Num(self.rent as f64),
            CompanyCol::Takings => Key::Num(self.takings as f64),
            CompanyCol::Staff => Key::Num(self.staff as f64),
            CompanyCol::Vehicles => Key::Num(self.vehicles as f64),
            CompanyCol::Since => Key::Num(self.since_day as f64),
            CompanyCol::History => text(&self.latest),
        }
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn matches(&self, f: &Filter) -> bool {
        f.owner_kind.is_none_or(|k| k == self.kind_key) && f.district.as_ref().is_none_or(|d| *d == self.district) && found(&self.hay, &f.search)
    }
}

/// The kinds of owner the Companies picker offers, with their words.
pub const OWNER_KINDS: [(&str, &str); 9] = [
    ("builder", "builders and landlords"),
    ("firm", "firms and chains"),
    ("founder", "founders"),
    ("property", "property companies"),
    ("corp", "mega-corps"),
    ("university", "universities"),
    ("billionaire", "billionaires"),
    ("family", "families"),
    ("developer", "old developers"),
];

/// An owner kind's key as `OWNER_KINDS` spells it (for the API).
pub fn owner_kind_parse(s: &str) -> Option<&'static str> {
    let s = s.trim().to_ascii_lowercase();
    OWNER_KINDS.iter().find(|(k, w)| *k == s || *w == s || s.trim_end_matches('s') == *k).map(|(k, _)| *k)
}

/// Every owner in town as a row, biggest first (`World::company_summaries`).
pub fn companies(w: &World) -> Vec<CompanyRow> {
    w.company_summaries()
        .into_iter()
        .map(|c| {
            let at = c.flagship.and_then(|b| w.buildings.get(b).map(|x| x.lot));
            let district = at.and_then(|l| w.district_of_lot(l)).map_or(String::new(), |d| d.name.clone());
            let founder = c.founder.clone().unwrap_or_default();
            let latest = c.history.last().map_or(String::new(), |n| format!("day {}: {}", n.day + 1, n.text));
            let flagship_name = c.flagship.and_then(|b| w.buildings.get(b)).map_or(String::new(), |b| b.name.clone());
            let all: Vec<&str> = c.history.iter().map(|n| n.text.as_str()).collect();
            let hay = hay_of(&[&c.name, &c.what, c.kind_key, &founder, &district, &flagship_name, &all.join(" ")]);
            CompanyRow {
                owner: c.owner,
                name: c.name,
                what: c.what,
                kind_key: c.kind_key,
                founder,
                properties: c.properties as u32,
                value: c.value,
                rent: c.rent,
                takings: c.takings,
                staff: c.staff as u32,
                vehicles: c.vehicles as u32,
                since_day: c.since_day,
                latest,
                livery: c.livery,
                district,
                flagship: c.flagship,
                pos: c.flagship.and_then(|b| w.building_lot(b)).map(|l| l.center),
                size: c.size,
                hay,
            }
        })
        .collect()
}

// ── people ─────────────────────────────────────────────────────────────────

/// What a person is up to, in a word (the sort order is this one).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    Working,
    AtHome,
    Asleep,
    Out,
    Travelling,
    /// Ill and waiting for help, or in a hospital bed.
    Ill,
    /// No home to go to.
    Homeless,
    /// On the way in from out of town.
    Arriving,
    /// Away for the day (a ferry trip).
    Away,
}

impl Status {
    pub const ALL: [Status; 9] = [Status::Working, Status::AtHome, Status::Asleep, Status::Out, Status::Travelling, Status::Ill, Status::Homeless, Status::Arriving, Status::Away];

    pub fn label(self) -> &'static str {
        match self {
            Status::Working => "working",
            Status::AtHome => "at home",
            Status::Asleep => "asleep",
            Status::Out => "out",
            Status::Travelling => "on the move",
            Status::Ill => "ill",
            Status::Homeless => "homeless",
            Status::Arriving => "arriving",
            Status::Away => "away",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Status::Working => "working",
            Status::AtHome => "at_home",
            Status::Asleep => "asleep",
            Status::Out => "out",
            Status::Travelling => "travelling",
            Status::Ill => "ill",
            Status::Homeless => "homeless",
            Status::Arriving => "arriving",
            Status::Away => "away",
        }
    }

    pub fn parse(s: &str) -> Option<Status> {
        let s = s.trim().to_ascii_lowercase().replace([' ', '-'], "_");
        let s = match s.as_str() {
            "home" => "at_home",
            "traveling" | "on_the_move" | "moving" => "travelling",
            "sick" | "patient" => "ill",
            other => other,
        };
        Status::ALL.into_iter().find(|x| x.key() == s)
    }

    /// From what they are doing (illness and homelessness weigh first).
    pub fn of(a: &Activity, asleep: bool, ill: bool, housed: bool) -> Status {
        if ill {
            return Status::Ill;
        }
        match a {
            Activity::Arriving => Status::Arriving,
            Activity::Abroad { .. } => Status::Away,
            Activity::AtHome if asleep => Status::Asleep,
            Activity::AtHome => Status::AtHome,
            Activity::Working => Status::Working,
            Activity::Visiting(_) | Activity::Sitting { .. } => Status::Out,
            Activity::Idle if !housed => Status::Homeless,
            Activity::Idle => Status::Out,
            _ if !housed && !a.is_traveling() => Status::Homeless,
            _ => Status::Travelling,
        }
    }
}

pub fn class_key(c: Class) -> &'static str {
    match c {
        Class::Low => "low",
        Class::Middle => "middle",
        Class::High => "high",
        Class::Elite => "elite",
    }
}

pub fn class_parse(s: &str) -> Option<Class> {
    match s.trim().to_ascii_lowercase().as_str() {
        "low" | "low income" | "poor" => Some(Class::Low),
        "middle" | "mid" | "middle class" => Some(Class::Middle),
        "high" | "high income" | "rich" => Some(Class::High),
        "elite" | "super-elite" | "billionaire" => Some(Class::Elite),
        _ => None,
    }
}

/// One person, as their row shows them.
#[derive(Clone, Debug)]
pub struct PersonRow {
    pub id: CitizenId,
    pub name: String,
    pub age: u8,
    pub stage: LifeStage,
    pub class: Class,
    pub income: f32,
    pub work: Option<BuildingId>,
    /// The workplace's name, or what they are instead ("unemployed",
    /// "child", "retired").
    pub work_label: String,
    pub home: Option<BuildingId>,
    pub home_label: String,
    /// The street and district of their home.
    pub street: String,
    pub district: String,
    pub household: u8,
    pub mood: f32,
    pub satiety: f32,
    pub hungry_days: u8,
    pub ill: bool,
    /// The way they have travelled most lately.
    pub commute: Option<TripMode>,
    pub favourite: String,
    pub friends: u16,
    pub status: Status,
    pub pos: Vec2,
    hay: String,
}

impl PersonRow {
    /// One figure for health: ill sorts below everyone, then how well fed.
    pub fn health(&self) -> f32 {
        if self.ill {
            -1.0
        } else {
            self.satiety
        }
    }
}

/// The people table's columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PersonCol {
    Name,
    Age,
    Class,
    Income,
    Job,
    Home,
    Household,
    Mood,
    Health,
    Commute,
    Favourite,
    Friends,
    Status,
}

impl PersonCol {
    pub const ALL: [PersonCol; 13] = [
        PersonCol::Name,
        PersonCol::Age,
        PersonCol::Class,
        PersonCol::Income,
        PersonCol::Job,
        PersonCol::Home,
        PersonCol::Household,
        PersonCol::Mood,
        PersonCol::Health,
        PersonCol::Commute,
        PersonCol::Favourite,
        PersonCol::Friends,
        PersonCol::Status,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PersonCol::Name => "name",
            PersonCol::Age => "age",
            PersonCol::Class => "class",
            PersonCol::Income => "income",
            PersonCol::Job => "works at",
            PersonCol::Home => "home",
            PersonCol::Household => "hh",
            PersonCol::Mood => "mood",
            PersonCol::Health => "health",
            PersonCol::Commute => "travels",
            PersonCol::Favourite => "favourite place",
            PersonCol::Friends => "friends",
            PersonCol::Status => "now",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            PersonCol::Name => "name",
            PersonCol::Age => "age",
            PersonCol::Class => "class",
            PersonCol::Income => "income",
            PersonCol::Job => "job",
            PersonCol::Home => "home",
            PersonCol::Household => "household",
            PersonCol::Mood => "mood",
            PersonCol::Health => "health",
            PersonCol::Commute => "commute",
            PersonCol::Favourite => "favourite",
            PersonCol::Friends => "friends",
            PersonCol::Status => "status",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            PersonCol::Name => "Their name",
            PersonCol::Age => "Age in years",
            PersonCol::Class => "Income class (the super-elite are the billionaires)",
            PersonCol::Income => "Daily income from work (or gig money)",
            PersonCol::Job => "Where they work",
            PersonCol::Home => "Where they live, and on which street",
            PersonCol::Household => "People in their household",
            PersonCol::Mood => "How happy they are",
            PersonCol::Health => "How well fed they are (days without a proper meal); ill means waiting for help or in hospital",
            PersonCol::Commute => "The way they have travelled most lately",
            PersonCol::Favourite => "The place they like best (a regular haunt first)",
            PersonCol::Friends => "Friends they keep (the Social page has more)",
            PersonCol::Status => "What they are doing now",
        }
    }

    pub fn numeric(self) -> bool {
        matches!(self, PersonCol::Age | PersonCol::Class | PersonCol::Income | PersonCol::Household | PersonCol::Mood | PersonCol::Health | PersonCol::Friends)
    }

    pub fn parse(s: &str) -> Option<PersonCol> {
        let s = s.trim().to_ascii_lowercase().replace([' ', '-'], "_");
        let s = match s.as_str() {
            "work" | "works_at" | "workplace" => "job",
            "hh" | "household_size" => "household",
            "hunger" | "satiety" => "health",
            "mode" | "travels" => "commute",
            "favorite" | "favourite_place" => "favourite",
            "social" => "friends",
            "now" | "activity" => "status",
            other => other,
        };
        PersonCol::ALL.into_iter().find(|c| c.key() == s)
    }
}

impl Row for PersonRow {
    type Col = PersonCol;

    fn key(&self, c: PersonCol) -> Key<'_> {
        match c {
            PersonCol::Name => Key::Text(&self.name),
            PersonCol::Age => Key::Num(self.age as f64),
            // Class, then income within it.
            PersonCol::Class => Key::Num(self.class as u8 as f64 * 1e7 + self.income as f64),
            PersonCol::Income => Key::Num(self.income as f64),
            PersonCol::Job => match self.work {
                Some(_) => Key::Text(&self.work_label),
                None => Key::None,
            },
            PersonCol::Home => match self.home {
                Some(_) => Key::Text(&self.home_label),
                None => Key::None,
            },
            PersonCol::Household => Key::Num(self.household as f64),
            PersonCol::Mood => Key::Num(self.mood as f64),
            PersonCol::Health => Key::Num(self.health() as f64),
            PersonCol::Commute => self.commute.map_or(Key::None, |m| Key::Text(m.key())),
            PersonCol::Favourite => text(&self.favourite),
            PersonCol::Friends => Key::Num(self.friends as f64),
            PersonCol::Status => Key::Num(self.status as u8 as f64),
        }
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn matches(&self, f: &Filter) -> bool {
        f.class.is_none_or(|c| c == self.class) && f.status.is_none_or(|s| s == self.status) && f.district.as_ref().is_none_or(|d| *d == self.district) && found(&self.hay, &f.search)
    }
}

/// The way someone has travelled most lately (fading counts per mode).
fn usual_mode(c: &nd_sim::Citizen) -> Option<TripMode> {
    TripMode::ALL.into_iter().map(|m| (m, c.commute.trips.get(m.index()).copied().unwrap_or(0.0))).filter(|(_, n)| *n > 0.05).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(m, _)| m)
}

/// Everyone in town, as rows, in the world's order.
pub fn people(w: &World) -> Vec<PersonRow> {
    // The ill, once: waiting for an ambulance or in a hospital bed.
    let ill: std::collections::HashSet<CitizenId> = w.services.active().filter(|i| i.kind == IncidentKind::Medical).filter_map(|i| i.citizen).chain(w.services.admissions.iter().map(|a| a.citizen)).collect();
    let bname = |b: BuildingId| w.buildings.get(b).map_or("(gone)", |b| b.name.as_str());
    let mut homes: std::collections::HashMap<BuildingId, (String, String, String)> = std::collections::HashMap::new();
    w.citizens
        .iter()
        .map(|(id, c)| {
            let stage = c.stage();
            let work_label = match c.work {
                Some(b) => bname(b).to_string(),
                None => match stage {
                    LifeStage::Child => "child".into(),
                    LifeStage::Retiree => "retired".into(),
                    LifeStage::Adult => "unemployed".into(),
                },
            };
            // Households share a home: its street and district are read once.
            let (home_label, street, district) = match c.home {
                Some(h) => homes
                    .entry(h)
                    .or_insert_with(|| {
                        let lot = w.buildings.get(h).map(|b| b.lot);
                        let street = lot.and_then(|l| w.lots.get(l)).map_or(String::new(), |l| street_of(w, l));
                        let district = lot.and_then(|l| w.district_of_lot(l)).map_or(String::new(), |d| d.name.clone());
                        (bname(h).to_string(), street, district)
                    })
                    .clone(),
                None => ("no home".to_string(), String::new(), String::new()),
            };
            let favourite = c
                .places
                .places
                .iter()
                .filter(|p| !p.never && w.buildings.contains_key(p.place))
                .max_by(|a, b| (a.regular, a.score).partial_cmp(&(b.regular, b.score)).unwrap_or(Ordering::Equal))
                .map_or(String::new(), |p| bname(p.place).to_string());
            let friends = w.social.circles.get(&id).map_or(0, |k| k.friends().count()) as u16;
            let is_ill = ill.contains(&id);
            let status = Status::of(&c.activity, c.asleep, is_ill, c.home.is_some());
            let class = w.class_of(id);
            let hay = hay_of(&[&c.name, &work_label, &home_label, &street, &district, &favourite, status.label()]);
            PersonRow {
                id,
                name: c.name.clone(),
                age: c.age,
                stage,
                class,
                income: c.income,
                work: c.work,
                work_label,
                home: c.home,
                home_label,
                street,
                district,
                household: c.household.and_then(|h| w.households.get(h)).map_or(1, |h| h.size().min(255)) as u8,
                mood: c.mood,
                satiety: c.satiety,
                hungry_days: c.hungry_days,
                ill: is_ill,
                commute: usual_mode(c),
                favourite,
                friends,
                status,
                pos: c.pos,
                hay,
            }
        })
        .collect()
}

/// The districts that appear in some rows, sorted, for the picker.
pub fn districts_in<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut v: Vec<String> = names.filter(|s| !s.is_empty()).map(str::to_string).collect();
    v.sort();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn biz(name: &str, kind: BusinessKind, money: f32, rating: Option<f32>, state: BizState, district: &str, street: &str) -> BizRow {
        let kind_label = capitalise(kind.label());
        BizRow {
            id: BuildingId::default(),
            name: name.into(),
            kind,
            hay: format!("{name} {kind_label} {street} {district}").to_lowercase(),
            kind_label,
            owner: String::new(),
            owner_kind: "",
            district: district.into(),
            street: street.into(),
            staff: 3,
            jobs: 5,
            revenue_today: money / 10.0,
            spend_today: 0.0,
            revenue_yesterday: None,
            profit_yesterday: None,
            money,
            rating,
            rated: rating.map_or(0, |_| 4),
            footfall: 0,
            state,
            trading: state == BizState::Open,
            pos: None,
        }
    }

    fn rows() -> Vec<BizRow> {
        vec![
            biz("Lucky Bodega", BusinessKind::Grocery, 500.0, Some(4.2), BizState::Open, "Old Town", "Kessler Street"),
            biz("bright Bakes", BusinessKind::Bakery, 120.0, None, BizState::AfterHours, "Docks", "Harbour Road"),
            biz("Apex Office", BusinessKind::Office, -400.0, Some(2.0), BizState::Broke, "Old Town", "Main Avenue"),
            biz("Corner Grocer", BusinessKind::Grocery, 900.0, Some(3.1), BizState::Open, "", "Kessler Street"),
        ]
    }

    fn names(rows: &[BizRow], idx: &[u32]) -> Vec<String> {
        idx.iter().map(|&i| rows[i as usize].name.clone()).collect()
    }

    /// Text sorts case-blind; descending reverses it.
    #[test]
    fn sorts_by_name_either_way() {
        let r = rows();
        let f = Filter::default();
        assert_eq!(names(&r, &order(&r, &f, BizCol::Name, false)), ["Apex Office", "bright Bakes", "Corner Grocer", "Lucky Bodega"]);
        assert_eq!(names(&r, &order(&r, &f, BizCol::Name, true)), ["Lucky Bodega", "Corner Grocer", "bright Bakes", "Apex Office"]);
    }

    /// Numbers sort as numbers, negatives included.
    #[test]
    fn sorts_numbers() {
        let r = rows();
        let f = Filter::default();
        assert_eq!(names(&r, &order(&r, &f, BizCol::Money, true)), ["Corner Grocer", "Lucky Bodega", "bright Bakes", "Apex Office"]);
        assert_eq!(names(&r, &order(&r, &f, BizCol::Money, false))[0], "Apex Office");
    }

    /// Missing values (no rating yet, no district) sit at the bottom both ways.
    #[test]
    fn missing_values_last_both_ways() {
        let r = rows();
        let f = Filter::default();
        assert_eq!(names(&r, &order(&r, &f, BizCol::Rating, true)), ["Lucky Bodega", "Corner Grocer", "Apex Office", "bright Bakes"]);
        assert_eq!(names(&r, &order(&r, &f, BizCol::Rating, false)), ["Apex Office", "Corner Grocer", "Lucky Bodega", "bright Bakes"]);
        assert_eq!(names(&r, &order(&r, &f, BizCol::District, false)).last().unwrap(), "Corner Grocer");
        assert_eq!(names(&r, &order(&r, &f, BizCol::District, true)).last().unwrap(), "Corner Grocer");
    }

    /// Ties fall back to the name, so the order is stable.
    #[test]
    fn ties_break_by_name() {
        let r = rows();
        let f = Filter::default();
        // Two on Kessler Street.
        let by_street = names(&r, &order(&r, &f, BizCol::Street, false));
        assert_eq!(by_street, ["bright Bakes", "Corner Grocer", "Lucky Bodega", "Apex Office"]);
        // State: broke first (more urgent), then the two open ones by name, then closed.
        assert_eq!(names(&r, &order(&r, &f, BizCol::State, false)), ["Apex Office", "Corner Grocer", "Lucky Bodega", "bright Bakes"]);
    }

    /// The search finds any word in name, kind, street or district,
    /// case-blind; every word must match.
    #[test]
    fn search_filters() {
        let r = rows();
        let mut f = Filter { search: "kessler".into(), ..Default::default() };
        assert_eq!(names(&r, &order(&r, &f, BizCol::Name, false)), ["Corner Grocer", "Lucky Bodega"]);
        f.search = "GROCERY old".into();
        assert_eq!(names(&r, &order(&r, &f, BizCol::Name, false)), ["Lucky Bodega"]);
        f.search = "bakery".into();
        assert_eq!(names(&r, &order(&r, &f, BizCol::Name, false)), ["bright Bakes"]);
        f.search = "  ".into();
        assert_eq!(order(&r, &f, BizCol::Name, false).len(), 4);
        f.search = "nowhere".into();
        assert!(order(&r, &f, BizCol::Name, false).is_empty());
    }

    /// The pickers: kind, state and district, together with the search.
    #[test]
    fn pickers_filter() {
        let r = rows();
        let f = Filter { kind: Some(BusinessKind::Grocery), ..Default::default() };
        assert_eq!(names(&r, &order(&r, &f, BizCol::Money, true)), ["Corner Grocer", "Lucky Bodega"]);
        let f = Filter { district: Some("Old Town".into()), ..Default::default() };
        assert_eq!(names(&r, &order(&r, &f, BizCol::Name, false)), ["Apex Office", "Lucky Bodega"]);
        let f = Filter { state: Some(BizState::Open), district: Some("Old Town".into()), ..Default::default() };
        assert_eq!(names(&r, &order(&r, &f, BizCol::Name, false)), ["Lucky Bodega"]);
        let f = Filter { kind: Some(BusinessKind::Grocery), search: "corner".into(), ..Default::default() };
        assert_eq!(names(&r, &order(&r, &f, BizCol::Name, false)), ["Corner Grocer"]);
    }

    fn person(name: &str, age: u8, class: Class, income: f32, work: Option<&str>, status: Status, ill: bool) -> PersonRow {
        let work_label = work.unwrap_or("unemployed").to_string();
        PersonRow {
            id: CitizenId::default(),
            name: name.into(),
            age,
            stage: LifeStage::of_age(age),
            class,
            income,
            work: work.map(|_| BuildingId::default()),
            hay: format!("{name} {work_label}").to_lowercase(),
            work_label,
            home: None,
            home_label: "no home".into(),
            street: String::new(),
            district: String::new(),
            household: 1,
            mood: 0.5,
            satiety: 0.8,
            hungry_days: 0,
            ill,
            commute: None,
            favourite: String::new(),
            friends: 0,
            status,
            pos: Vec2::ZERO,
        }
    }

    /// People: class sorts by class then income; jobless sit last on the
    /// job column; the ill sort below everyone on health; the class and
    /// status pickers filter.
    #[test]
    fn people_sort_and_filter() {
        let r = vec![
            person("Ada Moss", 34, Class::Middle, 120.0, Some("Lucky Bodega"), Status::Working, false),
            person("Bo Lin", 70, Class::Low, 10.0, None, Status::AtHome, false),
            person("Cy Vance", 51, Class::Elite, 9000.0, Some("Apex Office"), Status::Out, false),
            person("Di Park", 29, Class::Middle, 80.0, Some("Apex Office"), Status::Ill, true),
        ];
        let f = Filter::default();
        let n = |idx: Vec<u32>| idx.iter().map(|&i| r[i as usize].name.clone()).collect::<Vec<_>>();
        assert_eq!(n(order(&r, &f, PersonCol::Class, true)), ["Cy Vance", "Ada Moss", "Di Park", "Bo Lin"]);
        assert_eq!(n(order(&r, &f, PersonCol::Age, false)), ["Di Park", "Ada Moss", "Cy Vance", "Bo Lin"]);
        assert_eq!(n(order(&r, &f, PersonCol::Job, false)), ["Cy Vance", "Di Park", "Ada Moss", "Bo Lin"]);
        assert_eq!(n(order(&r, &f, PersonCol::Job, true)), ["Ada Moss", "Cy Vance", "Di Park", "Bo Lin"]);
        assert_eq!(n(order(&r, &f, PersonCol::Health, false))[0], "Di Park");
        let f = Filter { class: Some(Class::Middle), ..Default::default() };
        assert_eq!(n(order(&r, &f, PersonCol::Name, false)), ["Ada Moss", "Di Park"]);
        let f = Filter { status: Some(Status::Ill), ..Default::default() };
        assert_eq!(n(order(&r, &f, PersonCol::Name, false)), ["Di Park"]);
        let f = Filter { search: "apex".into(), ..Default::default() };
        assert_eq!(n(order(&r, &f, PersonCol::Name, false)), ["Cy Vance", "Di Park"]);
    }

    /// A status from an activity: illness and homelessness weigh first.
    #[test]
    fn status_of_activity() {
        assert_eq!(Status::of(&Activity::AtHome, true, false, true), Status::Asleep);
        assert_eq!(Status::of(&Activity::AtHome, false, false, true), Status::AtHome);
        assert_eq!(Status::of(&Activity::Working, false, true, true), Status::Ill);
        assert_eq!(Status::of(&Activity::Idle, false, false, false), Status::Homeless);
        assert_eq!(Status::of(&Activity::Idle, false, false, true), Status::Out);
        assert_eq!(Status::of(&Activity::Arriving, false, false, false), Status::Arriving);
    }

    /// [r39-hunt] (BH-6) "Open now" goes by the doors, not the money: a shop
    /// in the red trades on in its hours, and nobody trades after them,
    /// without staff or out of business.
    #[test]
    fn a_broke_shop_still_trades_in_its_hours() {
        let mut b = nd_sim::buildings::Building::new(Default::default(), nd_sim::zoning::LandUse::Commercial, 1, nd_sim::Tier::Low, 1, "Corner".into(), 0, 1.0);
        b.construction = None;
        b.jobs = 2;
        b.workers = vec![Default::default()];
        let mut z = nd_sim::market::Business::new(BusinessKind::Grocery, 2);
        let hours = z.kind.hours();
        let (open, shut) = ((0..24).find(|h| hours.contains(*h)).unwrap(), (0..24).find(|h| !hours.contains(*h)).unwrap());
        assert!(BizState::of(&b, &z, open) == BizState::Open && BizState::trading(&b, &z, open));
        z.money = -5000.0;
        z.broke_days = 2;
        assert!(BizState::of(&b, &z, open) == BizState::Broke && BizState::trading(&b, &z, open), "broke, and open");
        assert!(BizState::of(&b, &z, shut) == BizState::Broke && !BizState::trading(&b, &z, shut));
        b.workers.clear();
        assert!(!BizState::trading(&b, &z, open), "nobody to open it");
        b.workers = vec![Default::default()];
        z.closed = true;
        assert!(!BizState::trading(&b, &z, open), "out of business");
    }

    /// Column and state names parse from the API's words.
    #[test]
    fn names_parse() {
        for c in BizCol::ALL {
            assert_eq!(BizCol::parse(c.key()), Some(c));
        }
        for c in PersonCol::ALL {
            assert_eq!(PersonCol::parse(c.key()), Some(c));
        }
        for s in BizState::ALL {
            assert_eq!(BizState::parse(s.key()), Some(s));
        }
        for s in Status::ALL {
            assert_eq!(Status::parse(s.key()), Some(s));
        }
        assert_eq!(BizCol::parse("profit"), Some(BizCol::Profit));
        assert_eq!(PersonCol::parse("works at"), Some(PersonCol::Job));
        assert_eq!(class_parse("rich"), Some(Class::High));
        assert_eq!(BizState::parse("under construction"), Some(BizState::Building));
    }
}
