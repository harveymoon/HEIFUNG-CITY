//! The Build window: everything the player can put down, in one movable,
//! resizable window. On the left a tree of sections (Roads, Zoning, Parks,
//! Districts, Power, Services, Transit, Rail, Water, Attractions), some
//! with sub-sections; in the middle a grid of thumbnails of the section's
//! items (buildings rendered from the procgen generator, see
//! `render/thumbs.rs`; roads and zones as icons); on the right what the
//! hovered or picked item costs and does, then the active tool's options.
//!
//! Picking an item picks the tool that places it with the right preset:
//! the tools themselves (`crate::tools::Tool`) are unchanged, so their
//! hotkeys and the remote API's `tool` command work as before, and the
//! window follows them: switching to a building tool by key opens it at
//! that tool's section.

use bevy_egui::egui::{self, Color32, Rect};
use nd_sim::roads::RoadKind;
use nd_sim::{BuildCategory, LandUse, Placeable, PortKind, RailFacility, ServiceKind, Tier};

use super::{help, hint, icons, pane, section, UiCtx, GOLD, IVORY};
use crate::tools::{Tool, ToolState, TransitMode, ZoneTarget, ROAD_PRESETS};

/// The road types offered under Roads, in menu order (Rail track is under
/// Rail). [fix/roads-tools] A type, then its lanes and level, then how it
/// is drawn (in the options): a lane or an avenue is a street of 1 or 3
/// lanes each way, a highway ramp a one-way road of one lane, a tunnel any
/// road deep enough. The special roads stamp a layout of their own.
const ROADS: [&str; 9] = ["Path", "Street", "On-ramp", "Highway", "Gravel road", "Dirt track", "Interchange", "Roundabout", "Crosswalk"];

/// A section of the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cat {
    Roads,
    Zoning,
    Parks,
    Districts,
    Power,
    Services,
    Transit,
    Rail,
    Water,
    Attractions,
}

impl Cat {
    pub const ALL: [Cat; 10] = [Cat::Roads, Cat::Zoning, Cat::Parks, Cat::Districts, Cat::Power, Cat::Services, Cat::Transit, Cat::Rail, Cat::Water, Cat::Attractions];

    pub fn label(self) -> &'static str {
        match self {
            Cat::Roads => "Roads",
            Cat::Zoning => "Zoning",
            Cat::Parks => "Parks",
            Cat::Districts => "Districts",
            Cat::Power => "Power",
            Cat::Services => "Services",
            Cat::Transit => "Transit",
            Cat::Rail => "Rail",
            Cat::Water => "Water",
            Cat::Attractions => "Attractions",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Cat::Roads => "roads",
            Cat::Zoning => "zoning",
            Cat::Parks => "parks",
            Cat::Districts => "districts",
            Cat::Power => "power",
            Cat::Services => "services",
            Cat::Transit => "transit",
            Cat::Rail => "rail",
            Cat::Water => "water",
            Cat::Attractions => "attractions",
        }
    }

    pub fn parse(s: &str) -> Option<Cat> {
        Cat::ALL.into_iter().find(|c| c.key().eq_ignore_ascii_case(s.trim()) || c.label().eq_ignore_ascii_case(s.trim()))
    }
}

/// One thing in the grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    /// A Road tool preset by label (`ROADS`).
    Road(&'static str),
    /// Rail track: the Road tool's Rail preset.
    Track,
    Zone(LandUse),
    /// [waterfront] Paint public beaches on parcels that run down to the
    /// water (the Zone tool, a park sub-zone).
    Beach,
    /// [r19-nature] Paint nature parks: the ground left as it lies, trails,
    /// woodland and a viewpoint (the Zone tool, a park sub-zone).
    NaturePark,
    /// [r34-wild] Paint a National Park: protected nature with lookouts,
    /// cabins, a visitor centre and rangers (the Zone tool, a park sub-zone).
    NationalPark,
    /// Paint districts (the District tool).
    District,
    /// Anything the Buildings tool places (services at their middle tier;
    /// the tier is an option).
    Place(Placeable),
    /// A station, the Central Station or a freight yard (the Rail tool, which
    /// shows the track and street sides it would fuse to).
    RailPiece(RailFacility),
    /// Draw bus lines (the Transit tool).
    BusLines,
    /// Lay metro lines between stations (the Transit tool's Metro mode).
    MetroLines,
    /// [cable] Draw cable car lines (the Transit tool's Cable car mode).
    CableLines,
}

impl Item {
    pub fn label(self) -> String {
        match self {
            Item::Road(l) => l.to_string(),
            Item::Track => "Rail track".into(),
            Item::Zone(LandUse::Park) => "Park".into(),
            Item::Beach => "Public beach".into(),
            Item::NaturePark => "Nature park".into(),
            Item::NationalPark => "National Park".into(),
            Item::Zone(lu) => lu.label().to_string(),
            Item::District => "Paint districts".into(),
            // [plant-groups] Solar and wind are sized to the lot: no flat MW
            // (the tile's price line and the figures quote them per m²).
            Item::Place(Placeable::Plant(k)) => match k.reference_area() {
                // [plant-scale] Coal, nuclear, geothermal: sized to the site.
                Some(_) if k.sized_when_built() => {
                    let (lo, hi) = k.size_range();
                    format!("{} {:.0}–{:.0} MW", k.label(), k.capacity_at(lo), k.capacity_at(hi))
                }
                Some(_) => k.label().to_string(),
                None => format!("{} {:.0} MW", k.label(), k.capacity_mw()),
            },
            Item::Place(p) => p.menu_label().to_string(),
            Item::RailPiece(f) => Placeable::Rail(f).menu_label().to_string(),
            Item::BusLines => "Bus lines".into(),
            Item::MetroLines => "Metro lines".into(),
            Item::CableLines => "Cable car".into(),
        }
    }

    /// The building it puts down, for its thumbnail and figures.
    pub fn placeable(self) -> Option<Placeable> {
        match self {
            Item::Place(p) => Some(p),
            Item::RailPiece(f) => Some(Placeable::Rail(f)),
            _ => None,
        }
    }

    /// Same item, the tier aside.
    fn same(self, other: Item) -> bool {
        match (self, other) {
            (Item::Place(a), Item::Place(b)) => a.with_tier(Tier::Mid) == b.with_tier(Tier::Mid),
            (a, b) => a == b,
        }
    }
}

/// A sub-section: its heading and items.
pub struct Group {
    pub name: &'static str,
    pub items: Vec<Item>,
}

/// The services, by sub-section.
fn service_group(k: ServiceKind) -> &'static str {
    match k {
        ServiceKind::Police | ServiceKind::Fire | ServiceKind::Dispatch | ServiceKind::Jail | ServiceKind::ParkingEnforcement => "Safety",
        ServiceKind::Health | ServiceKind::School | ServiceKind::University => "Health and education",
        ServiceKind::TrashDepot => "Sanitation",
        // [r5-trash] where the trash goes
        k if k.is_waste() => "Sanitation",
        _ => "Other",
    }
}

/// The transit placeables, by sub-section.
fn transit_group(p: Placeable) -> &'static str {
    match p {
        Placeable::BusDepot => "Buses",
        Placeable::MetroStation => "Metro",
        Placeable::Service(ServiceKind::Vertiport, _) => "Air",
        Placeable::ParkingLot(_) => "Parking",
        Placeable::BikePark(_) => "Parking",
        Placeable::Toll(_) => "Tolls",
        Placeable::CargoHub => "Freight",
        // [airport]
        Placeable::Airport(_) => "Air",
        // [r34-offroad]
        Placeable::MilitaryBase => "Military",
        _ => "Other",
    }
}

/// Where a sim build category's items go. New placeables in the sim's
/// categories show up here without UI changes.
#[allow(unreachable_patterns)]
fn cat_of_build(c: BuildCategory) -> Cat {
    match c {
        BuildCategory::Power => Cat::Power,
        BuildCategory::Services => Cat::Services,
        BuildCategory::Transit => Cat::Transit,
        BuildCategory::Rail => Cat::Rail,
        BuildCategory::Water => Cat::Water,
        BuildCategory::Attractions => Cat::Attractions,
        _ => Cat::Services,
    }
}

/// Every placeable the sim offers, with the section it is shown in: the
/// cargo hub moves from the sim's Rail category to Transit (it serves
/// lorries as much as trains), rail pieces become Rail tool items.
fn placeables() -> Vec<(Cat, Item)> {
    let mut out = Vec::new();
    for bc in BuildCategory::ALL {
        for p in bc.items() {
            let item = match p {
                Placeable::Rail(f) => Item::RailPiece(f),
                other => Item::Place(other),
            };
            let cat = match p {
                Placeable::CargoHub => Cat::Transit,
                _ => cat_of_build(bc),
            };
            out.push((cat, item));
        }
    }
    out
}

/// Every placeable the Build window offers (for the thumbnails).
pub fn all_placeables() -> Vec<Placeable> {
    placeables().into_iter().filter_map(|(_, i)| i.placeable()).collect()
}

/// A section's sub-sections and items, in menu order. The catalogue is
/// fixed, so it is worked out once.
pub fn groups(cat: Cat) -> &'static [Group] {
    static ALL: std::sync::OnceLock<Vec<Vec<Group>>> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(|| Cat::ALL.into_iter().map(make_groups).collect());
    let i = Cat::ALL.iter().position(|c| *c == cat).expect("Cat::ALL lists every section");
    &all[i]
}

fn make_groups(cat: Cat) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut add = |name: &'static str, item: Item| match groups.iter_mut().find(|g| g.name == name) {
        Some(g) => g.items.push(item),
        None => groups.push(Group { name, items: vec![item] }),
    };
    match cat {
        Cat::Roads => {
            for r in ROADS {
                let group = match r {
                    "Interchange" | "Roundabout" | "Crosswalk" => "Special",
                    _ => "Road type",
                };
                add(group, Item::Road(r));
            }
        }
        Cat::Zoning => {
            // [r4-leisure] No Entertainment zone: leisure is Commercial's
            // sub-zone (the Zone tool's options).
            for lu in LandUse::ZONED.into_iter().filter(|l| *l != LandUse::Park) {
                add("Land use", Item::Zone(lu));
            }
        }
        Cat::Parks => {
            add("Parks", Item::Zone(LandUse::Park));
            add("Parks", Item::Beach);
            add("Parks", Item::NaturePark);
            add("Parks", Item::NationalPark);
        }
        Cat::Districts => add("Districts", Item::District),
        Cat::Transit => {
            add("Buses", Item::BusLines);
            add("Metro", Item::MetroLines);
            add("Cable car", Item::CableLines);
        }
        Cat::Rail => add("Track", Item::Track),
        _ => {}
    }
    for (c, item) in placeables() {
        if c != cat {
            continue;
        }
        let name = match (cat, item) {
            (Cat::Services, Item::Place(Placeable::Service(k, _))) => service_group(k),
            (Cat::Transit, Item::Place(p)) => transit_group(p),
            (Cat::Rail, _) => "Stations and yards",
            (Cat::Power, _) => "Power",
            // [economy] the waterfront's marinas and fishing ports
            (Cat::Water, Item::Place(Placeable::Dock(k))) if k.is_marina() => "Marinas",
            (Cat::Water, Item::Place(Placeable::Dock(k))) if k.is_fishing() => "Fishing",
            (Cat::Water, _) => "Ports and ferries",
            (Cat::Attractions, _) => "Attractions",
            _ => "Other",
        };
        add(name, item);
    }
    groups
}

/// What the active tool would put down now, as a grid item.
#[allow(unreachable_patterns)]
pub fn current_item(t: &ToolState) -> Option<Item> {
    match t.tool {
        Tool::Road => Some(if t.roundabout {
            Item::Road("Roundabout")
        } else if t.interchange {
            Item::Road("Interchange")
        } else if t.crosswalk {
            Item::Road("Crosswalk")
        } else {
            match t.road_type() {
                "Rail" => Item::Track,
                ty => Item::Road(ROADS.iter().copied().find(|r| *r == ty).unwrap_or("Street")),
            }
        }),
        // [r37-app] (audit 26) The one zone target.
        Tool::Zone => Some(match t.zone {
            ZoneTarget::Use(lu) => Item::Zone(lu),
            ZoneTarget::Beach => Item::Beach,
            ZoneTarget::NaturePark => Item::NaturePark,
            ZoneTarget::NationalPark => Item::NationalPark,
        }),
        Tool::District => Some(Item::District),
        Tool::Buildings => Some(match t.build {
            Placeable::Rail(f) => Item::RailPiece(f),
            p => Item::Place(p.with_tier(Tier::Mid)),
        }),
        Tool::Rail => Some(Item::RailPiece(t.rail_kind)),
        Tool::Transit => Some(match t.transit_mode {
            TransitMode::Route => Item::BusLines,
            TransitMode::Metro => Item::MetroLines,
            TransitMode::Cable => Item::CableLines,
            TransitMode::Depot => Item::Place(Placeable::BusDepot),
        }),
        _ => None,
    }
}

/// The section an item is listed in.
fn cat_of(item: Item) -> Cat {
    match item {
        Item::Road(_) => Cat::Roads,
        Item::Track | Item::RailPiece(_) => Cat::Rail,
        Item::Zone(LandUse::Park) => Cat::Parks,
        Item::Beach | Item::NaturePark | Item::NationalPark => Cat::Parks,
        Item::Zone(_) => Cat::Zoning,
        Item::District => Cat::Districts,
        Item::BusLines | Item::MetroLines | Item::CableLines => Cat::Transit,
        Item::Place(p) => placeables().into_iter().find(|(_, i)| i.same(Item::Place(p))).map_or(Cat::Services, |(c, _)| c),
    }
}

/// Pick the tool and preset that put `item` down.
pub fn activate(item: Item, t: &mut ToolState) {
    let tool = match item {
        Item::Road(_) | Item::Track => Tool::Road,
        Item::Zone(_) | Item::Beach | Item::NaturePark | Item::NationalPark => Tool::Zone,
        Item::District => Tool::District,
        Item::Place(_) => Tool::Buildings,
        Item::RailPiece(_) => Tool::Rail,
        Item::BusLines | Item::MetroLines | Item::CableLines => Tool::Transit,
    };
    if t.tool != tool {
        t.tool = tool;
        t.points.clear();
        t.drag = None;
        t.stroke = None;
        t.ring_pin = None;
    }
    match item {
        Item::Road("Roundabout") => {
            t.roundabout = true;
            t.interchange = false;
            t.crosswalk = false;
            t.tunnel = false;
            t.points.clear();
        }
        Item::Road(label) => {
            if !t.pick_type(label) {
                t.pick_preset(label);
            }
        }
        Item::Track => {
            t.pick_preset("Rail");
        }
        Item::Zone(lu) => t.set_zone(ZoneTarget::Use(lu)),
        Item::Beach => t.set_zone(ZoneTarget::Beach),
        Item::NaturePark => t.set_zone(ZoneTarget::NaturePark),
        Item::NationalPark => t.set_zone(ZoneTarget::NationalPark),
        Item::District => {}
        Item::Place(p) => {
            // Keep the tier the player chose; the grid shows middle tiers.
            t.build_cat = p.category();
            t.build = p;
        }
        Item::RailPiece(f) => {
            t.rail_kind = f;
            t.dock = None;
        }
        Item::BusLines | Item::MetroLines | Item::CableLines => {
            let mode = match item {
                Item::BusLines => TransitMode::Route,
                Item::CableLines => TransitMode::Cable,
                _ => TransitMode::Metro,
            };
            if t.transit_mode != mode {
                t.transit_mode = mode;
                t.route_sel = None;
                t.metro_draft.clear();
            }
        }
    }
}

/// Whether a tool is one the Build window picks (and shows options for).
/// Any other tool gets a quick button on the toolbar.
pub fn is_build_tool(tool: Tool) -> bool {
    matches!(tool, Tool::Road | Tool::Zone | Tool::Buildings | Tool::Transit | Tool::Rail | Tool::District)
}

// ── [build-highlight] what the map shows ────────────────────────────────────

/// The kind a building is matched by: a service at its middle tier (a
/// clinic and a hospital are both Health), anything else as it is.
pub fn norm(p: Placeable) -> Placeable {
    p.with_tier(Tier::Mid)
}

/// The kinds of building a section (or sub-section) lists, the ones already
/// on the map get highlighted: everything that stands on a lot or by the
/// track. Roads, zones, districts, lines and toll booths have none.
pub fn highlight_kinds(cat: Cat, sub: Option<&str>) -> Vec<Placeable> {
    groups(cat)
        .iter()
        .filter(|g| sub.is_none_or(|s| s == g.name))
        .flat_map(|g| g.items.iter().copied())
        .filter_map(|i| i.placeable())
        .filter(|p| !matches!(p, Placeable::Toll(_)))
        .map(norm)
        .collect()
}

/// What the Build window asks the map to highlight: the section's kinds,
/// the picked item (if it is one of them) strongly.
pub fn highlight_sel(cat: Option<Cat>, sub: Option<&'static str>, tools: &ToolState) -> Option<crate::build_highlight::HighlightSel> {
    let cat = cat?;
    // [2026-12-03] Drawing a bus, metro or cable line shows only that
    // line's own buildings (bus depots, metro stations), not the whole
    // Transit section: every car park and bike park lit up while Harvey
    // laid out a bus line.
    let sub = if tools.tool == Tool::Transit {
        match current_item(tools) {
            Some(Item::BusLines) => Some("Buses"),
            Some(Item::MetroLines) => Some("Metro"),
            Some(Item::CableLines) => Some("Cable car"),
            _ => sub,
        }
    } else {
        sub
    };
    let kinds = highlight_kinds(cat, sub);
    if kinds.is_empty() {
        return None;
    }
    let focus = if is_build_tool(tools.tool) { current_item(tools).and_then(|i| i.placeable()).map(norm).filter(|p| kinds.contains(p)) } else { None };
    Some(crate::build_highlight::HighlightSel { cat, sub, focus })
}

/// The remote API's `build_highlight {category}`: a section key ("power"),
/// a sub-section ("safety", "parking") or a kind ("health", "police",
/// "metro_station"), as the section, sub-section and item to show.
pub fn resolve_highlight(name: &str) -> Option<(Cat, Option<&'static str>, Option<Item>)> {
    let n = name.trim().to_ascii_lowercase().replace(['_', '-'], " ");
    if let Some(cat) = Cat::parse(&n) {
        return Some((cat, None, None));
    }
    let with_kinds = |f: &dyn Fn(&Group) -> bool| -> Option<(Cat, &'static str)> {
        Cat::ALL.into_iter().find_map(|c| groups(c).into_iter().find(|g| f(g) && !highlight_kinds(c, Some(g.name)).is_empty()).map(|g| (c, g.name)))
    };
    if let Some((cat, g)) = with_kinds(&|g: &Group| g.name.eq_ignore_ascii_case(&n)) {
        return Some((cat, Some(g), None));
    }
    if let Some(p) = Placeable::parse(&n.replace(' ', "_"), None).filter(|p| !matches!(p, Placeable::Toll(_))) {
        for cat in Cat::ALL {
            for g in groups(cat) {
                if let Some(item) = g.items.iter().copied().find(|i| i.placeable().map(norm) == Some(norm(p))) {
                    return Some((cat, Some(g.name), Some(item)));
                }
            }
        }
    }
    with_kinds(&|g: &Group| g.name.to_ascii_lowercase().split([' ', ',']).any(|w| w == n)).map(|(c, g)| (c, Some(g), None))
}

// ── window state ────────────────────────────────────────────────────────────

fn open_id() -> egui::Id {
    egui::Id::new("build_window_open")
}

pub fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(open_id()).unwrap_or(false))
}

pub fn set_open(ctx: &egui::Context, open: bool) {
    ctx.data_mut(|d| d.insert_temp(open_id(), open));
    // [r19-qa3] A search is for this visit: closed, the window forgets it,
    // so the next opening (R, Z, a section) shows that section, not the
    // last search's matches (or "NO MATCHES").
    if !open {
        clear_search(ctx);
    }
}

/// [r19-qa3] Empty the search box.
fn clear_search(ctx: &egui::Context) {
    let st: Option<State> = ctx.data(|d| d.get_temp(state_id()));
    if let Some(mut st) = st.filter(|s| !s.query.is_empty()) {
        st.query.clear();
        ctx.data_mut(|d| d.insert_temp(state_id(), st));
    }
}

/// Close the window; a building tool in hand goes back to Inspect, so
/// nothing is left half-picked with its options out of sight.
pub fn close(ctx: &egui::Context, tools: &mut ToolState) {
    set_open(ctx, false);
    if is_build_tool(tools.tool) {
        tools.tool = Tool::Inspect;
        tools.points.clear();
        tools.drag = None;
    }
}

/// What the window remembers between frames (egui memory).
#[derive(Clone, Default)]
struct State {
    cat: Option<Cat>,
    /// The sub-section the grid is narrowed to, if any.
    sub: Option<&'static str>,
    /// The item the active tool put down last frame, to notice a change made
    /// elsewhere (a hotkey, the API) and follow it.
    last: Option<Item>,
    /// The tool last frame, to open the window when a building tool is
    /// picked elsewhere.
    last_tool: Option<Tool>,
    /// The options column's width, set by dragging the divider left of it
    /// (`None`: `INFO_WIDTH`).
    info_w: Option<f32>,
    /// [r25-buildtext] A size the remote API holds the window at (layout
    /// checks and screenshots), until it is cleared.
    forced: Option<(f32, f32)>,
    /// [r19-buildsearch] What is typed in the search box: while it holds a
    /// word the grid shows the matches from every section.
    query: String,
    /// [r19-feat3] The highlighted match (an index into the matches), moved
    /// with the arrow keys, picked with Enter; and the query it is for (a
    /// new query highlights the best match again).
    sel: usize,
    sel_query: String,
}

fn state_id() -> egui::Id {
    egui::Id::new("build_window_state")
}

/// Open the window on a section (the remote API's `window {name: build, section}`).
pub fn show_section(ctx: &egui::Context, cat: Cat) {
    let mut st: State = ctx.data(|d| d.get_temp(state_id())).unwrap_or_default();
    // [r19-qa3] A section asked for shows that section.
    st.query.clear();
    st.cat = Some(cat);
    st.sub = None;
    ctx.data_mut(|d| d.insert_temp(state_id(), st));
    set_open(ctx, true);
}

/// [build-highlight] Open the window on a section and one of its
/// sub-sections (None for all of it).
pub fn show_sub(ctx: &egui::Context, cat: Cat, sub: Option<&'static str>) {
    let mut st: State = ctx.data(|d| d.get_temp(state_id())).unwrap_or_default();
    // [r19-qa3] A section asked for shows that section.
    st.query.clear();
    st.cat = Some(cat);
    st.sub = sub;
    ctx.data_mut(|d| d.insert_temp(state_id(), st));
    set_open(ctx, true);
}

/// [r25-buildtext] Set the info column's width (points), as dragging the
/// divider does; clamped to what the window allows when drawn.
pub fn set_info_width(ctx: &egui::Context, w: f32) {
    let mut st: State = ctx.data(|d| d.get_temp(state_id())).unwrap_or_default();
    st.info_w = Some(w.max(INFO_MIN_WIDTH));
    ctx.data_mut(|d| d.insert_temp(state_id(), st));
}

/// [r25-buildtext] Hold the window at a size (points), or let it go (None).
pub fn set_forced_size(ctx: &egui::Context, size: Option<(f32, f32)>) {
    let mut st: State = ctx.data(|d| d.get_temp(state_id())).unwrap_or_default();
    st.forced = size;
    ctx.data_mut(|d| d.insert_temp(state_id(), st));
}

/// [r19-buildsearch] Type into the search box (the remote API's `tool
/// {build_search}`); opens the window.
pub fn set_search(ctx: &egui::Context, q: &str) {
    let mut st: State = ctx.data(|d| d.get_temp(state_id())).unwrap_or_default();
    st.query = q.to_string();
    ctx.data_mut(|d| d.insert_temp(state_id(), st));
    set_open(ctx, true);
}

/// What the search box holds ("" when the window is closed).
pub fn search_text(ctx: &egui::Context) -> String {
    if !is_open(ctx) {
        return String::new();
    }
    ctx.data(|d| d.get_temp::<State>(state_id())).map(|s| s.query).unwrap_or_default()
}

fn search_id() -> egui::Id {
    egui::Id::new("build_search")
}

/// Esc, and Ctrl+F or / (the keys that focus the search box), this frame.
fn search_keys(ctx: &egui::Context) -> (bool, bool) {
    ctx.input(|i| (i.key_pressed(egui::Key::Escape), (i.modifiers.command_only() && i.key_pressed(egui::Key::F)) || (i.modifiers.is_none() && i.key_pressed(egui::Key::Slash))))
}

/// Keys the search box takes this frame, so the game's hotkeys stand down
/// (read with the other input flags, before the tools run): Ctrl+F or /
/// that focus it, and Esc while it holds a search (Esc clears it; the next
/// Esc does what it always does). Typing into it is covered already: a
/// focused text field holds `keyboard_captured`.
pub fn search_takes_keys(ctx: &egui::Context) -> bool {
    if !is_open(ctx) {
        return false;
    }
    let (_, focus_key) = search_keys(ctx);
    search_takes_esc(ctx) || (focus_key && !ctx.text_edit_focused())
}

/// [AR5] This frame's Esc is the search's: the window is open with a search
/// in the box, and the search field has focus or no other text field does
/// (an Esc meant for another field is that field's). Read before the
/// window is drawn (`read_input_flags`), so the focus is last frame's.
/// When it is, the Esc is consumed for the rest of the frame
/// (`consume_search_esc`).
pub fn search_takes_esc(ctx: &egui::Context) -> bool {
    if !is_open(ctx) || search_text(ctx).trim().is_empty() {
        return false;
    }
    let (esc, _) = search_keys(ctx);
    let mine = ctx.memory(|m| m.has_focus(search_id()));
    esc && (mine || !ctx.text_edit_focused())
}

/// The section the window shows (for `status`).
pub fn section_of(ctx: &egui::Context) -> Option<Cat> {
    ctx.data(|d| d.get_temp::<State>(state_id())).and_then(|s| s.cat)
}

/// Follow the tools: a building tool picked by key or by the API opens the
/// window at its section. Called every frame, open or not.
fn follow_tools(ctx: &egui::Context, tools: &ToolState) {
    let mut st: State = ctx.data(|d| d.get_temp(state_id())).unwrap_or_default();
    let now = current_item(tools);
    if st.last_tool != Some(tools.tool) && st.last_tool.is_some() {
        // A building tool picked elsewhere opens the window; any other tool
        // (Inspect, Edit, Bulldoze: a button, a key or the API) closes it.
        // [lines] Editing a line from the Lines window picks the Buses
        // tool without the Build window over the map.
        if tools.line_edit.is_none() {
            set_open(ctx, is_build_tool(tools.tool));
        }
    }
    if let Some(item) = now {
        if st.last.is_none_or(|l| !l.same(item)) || st.cat.is_none() {
            let cat = cat_of(item);
            if st.cat != Some(cat) {
                st.sub = None;
                // [r19-qa3] A tool of another section picked by key or the
                // API while a search is up (R for roads after "power") shows
                // its section; a pick from the matches keeps them.
                if !st.query.trim().is_empty() && !super::build_search::search(&st.query).iter().any(|h| h.item.same(item)) {
                    st.query.clear();
                }
            }
            st.cat = Some(cat);
        }
    }
    st.last = now;
    st.last_tool = Some(tools.tool);
    ctx.data_mut(|d| d.insert_temp(state_id(), st));
}

// ── the window ──────────────────────────────────────────────────────────────

/// Tile size in the grid.
const TILE: egui::Vec2 = egui::vec2(104.0, 140.0);
const THUMB: f32 = 96.0;
const TREE_WIDTH: f32 = 172.0;
const INFO_WIDTH: f32 = 380.0;
const INFO_MIN_WIDTH: f32 = 220.0;
/// [2026-12-03] The District tool's options column at least this wide.
const DISTRICT_MIN_WIDTH: f32 = 520.0;

pub fn window(ctx: &egui::Context, p: &mut UiCtx, content: Rect) {
    follow_tools(ctx, p.tools);
    if !is_open(ctx) {
        p.highlight.sel = None;
        return;
    }
    let mut st: State = ctx.data(|d| d.get_temp(state_id())).unwrap_or_default();
    let mut keep = true;
    let size = egui::vec2(940.0f32.min(content.width() - 24.0), 440.0f32.min(content.height() - 24.0));
    let mut win = egui::Window::new("Build")
        .id(egui::Id::new("build_window"))
        .title_bar(false)
        .resizable(true)
        .constrain_to(content)
        .default_pos(egui::pos2(content.left() + 12.0, content.bottom() - size.y - 12.0))
        .default_size(size)
        .min_size(egui::vec2(560.0, 260.0));
    // [r25-buildtext] Held at a size by the remote API.
    if let Some((w, h)) = st.forced {
        let f = egui::vec2(w.min(content.width() - 24.0), h.min(content.height() - 24.0));
        win = win.fixed_size(f).current_pos(egui::pos2(content.left() + 12.0, content.bottom() - f.y - 12.0));
    }
    win.show(ctx, |ui| {
            keep = pane::title_bar(ui, "Build", None);
            // [r19-buildsearch] The search box, over all three columns.
            let (esc, focus_key) = search_keys(ui.ctx());
            let focus_key = focus_key && !ui.ctx().text_edit_focused();
            let mut pick_top = false;
            // [r19-feat3] Up and Down move the highlight through the
            // matches while the box has focus (taken before the field
            // sees them, so the cursor stays put); Enter picks it.
            let focused = ui.ctx().memory(|m| m.has_focus(search_id()));
            let mut delta = 0;
            if focused && !st.query.trim().is_empty() {
                ui.ctx().input_mut(|i| {
                    if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                        delta += 1;
                    }
                    if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                        delta -= 1;
                    }
                });
            }
            ui.horizontal(|ui| {
                let field = egui::TextEdit::singleline(&mut st.query).id(search_id()).hint_text("Search everything: a name, a kind or a use (Ctrl+F or /; arrows and Enter pick)").desired_width((ui.available_width() - 40.0).clamp(160.0, 520.0));
                let r = ui.add(field);
                // Enter picks the highlighted match, as a click on it would.
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    pick_top = true;
                }
                // Focused after the field is drawn, so the / is not typed in.
                if focus_key {
                    r.request_focus();
                }
                if !st.query.is_empty() && ui.small_button("x").on_hover_text("Clear the search (Esc)").clicked() {
                    st.query.clear();
                }
            });
            // Esc clears a search (focused, or with no other field typed
            // in); with none, Esc is the game's. [AR5] Decided before the
            // frame (`search_takes_esc`), where the Esc was used up.
            let _ = esc;
            if p.flags.search_esc && !st.query.trim().is_empty() {
                st.query.clear();
            }
            let hits = super::build_search::search(&st.query);
            if st.sel_query != st.query {
                st.sel_query = st.query.clone();
                st.sel = super::build_search::first_free(&hits, |i| item_free(p, i));
            }
            if delta != 0 {
                st.sel = super::build_search::step_sel(&hits, st.sel, delta, |i| item_free(p, i));
            }
            let scroll_to_sel = delta != 0;
            if pick_top {
                if let Some(item) = super::build_search::pick(&hits, st.sel, |i| item_free(p, i)) {
                    activate(item, p.tools);
                }
            }
            ui.add_space(4.0);
            // Three columns in fixed rectangles, so a wide slider or a long
            // hint in the options never widens the window.
            let full = ui.available_rect_before_wrap();
            ui.allocate_rect(full, egui::Sense::hover());
            // The options column is as wide as the player drags it, leaving
            // the grid room for at least one tile.
            // [2026-12-03] The District tool's options (story, dials) need
            // more room than the others.
            let min_info = if p.tools.tool == Tool::District { DISTRICT_MIN_WIDTH } else { INFO_MIN_WIDTH };
            let max_info = (full.width() - TREE_WIDTH - TILE.x - 30.0).max(min_info);
            let info_w = st.info_w.unwrap_or(INFO_WIDTH).clamp(min_info, max_info);
            let tree_r = Rect::from_min_size(full.min, egui::vec2(TREE_WIDTH, full.height()));
            let info_r = Rect::from_min_max(egui::pos2(full.right() - info_w, full.top()), full.max);
            let grid_r = Rect::from_min_max(egui::pos2(tree_r.right() + 8.0, full.top()), egui::pos2(info_r.left() - 8.0, full.bottom()));
            let line = egui::Stroke::new(1.0, Color32::from_rgb(50, 50, 62));
            ui.painter().vline(tree_r.right() + 4.0, full.y_range(), line);
            // The divider: drag it to widen or narrow the options.
            let split = Rect::from_center_size(egui::pos2(info_r.left() - 4.0, full.center().y), egui::vec2(8.0, full.height()));
            let drag = ui.interact(split, egui::Id::new("build_split"), egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if drag.dragged() {
                st.info_w = Some((info_w - drag.drag_delta().x).clamp(INFO_MIN_WIDTH, max_info));
            }
            let split_line = if drag.hovered() || drag.dragged() { egui::Stroke::new(2.0, GOLD) } else { line };
            ui.painter().vline(info_r.left() - 4.0, full.y_range(), split_line);
            let mut hovered: Option<Item> = None;
            let column = |ui: &mut egui::Ui, r: Rect, salt: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
                // A child the window does not size itself by: whatever
                // overflows is clipped, never grows the window.
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)));
                child.set_clip_rect(r.intersect(ui.clip_rect()));
                egui::ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]).max_height(r.height()).show(&mut child, |ui| {
                    ui.set_max_width(r.width() - 10.0);
                    add(ui);
                });
            };
            column(ui, tree_r, "build_tree", &mut |ui| tree(ui, &mut st));
            column(ui, grid_r, "build_grid", &mut |ui| hovered = if st.query.trim().is_empty() { grid(ui, p, &st) } else { results(ui, p, &hits, st.sel, scroll_to_sel) });
            column(ui, info_r, "build_info", &mut |ui| {
                // Sliders fit the column (their label beside them).
                ui.spacing_mut().slider_width = (info_r.width() - 150.0).clamp(80.0, 260.0);
                // [build-highlight] What the section has on the map.
                on_the_map(ui, p);
                let shown = hovered.or(current_item(p.tools));
                if let Some(item) = shown {
                    info(ui, p, item, hovered.is_some());
                }
                if is_build_tool(p.tools.tool) {
                    ui.add_space(6.0);
                    section(ui, "OPTIONS");
                    super::tools::sub_pane(ui, p.sim, p.tools, p.plan);
                    if !p.tools.status.is_empty() {
                        ui.label(egui::RichText::new(&p.tools.status).small().color(IVORY));
                    }
                } else {
                    hint(ui, "Pick something in the grid to build it.");
                }
            });
        });
    // [build-highlight] The section's buildings on the map.
    p.highlight.sel = if keep { highlight_sel(st.cat, st.sub, p.tools) } else { None };
    // Follow a pick made in the grid this frame.
    st.last = current_item(p.tools);
    st.last_tool = Some(p.tools.tool);
    ctx.data_mut(|d| d.insert_temp(state_id(), st));
    if !keep {
        close(ctx, p.tools);
    }
}

/// [build-highlight] The highlighted buildings in a line or two ("12
/// hospitals · 84% of homes covered · 3 districts uncovered"), the colour
/// key, and the uncovered places as buttons that fly the camera there.
fn on_the_map(ui: &mut egui::Ui, p: &mut UiCtx) {
    let Some(view) = p.highlight.view.clone() else { return };
    if p.highlight.sel.is_none() {
        return;
    }
    let s = &view.summary;
    section(ui, "ON THE MAP");
    ui.label(egui::RichText::new(&s.headline).small().color(IVORY));
    for line in &s.detail {
        ui.label(egui::RichText::new(line).small().weak());
    }
    if !s.legend.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (col, text) in &s.legend {
                let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 2.0, *col);
                ui.label(egui::RichText::new(text).small().weak());
                ui.add_space(4.0);
            }
        });
    }
    if !s.spots.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
            ui.label(egui::RichText::new("uncovered:").small().weak());
            for spot in s.spots.iter().take(6) {
                let b = egui::Button::new(egui::RichText::new(format!("{} ({})", spot.name, spot.homes)).small().color(Color32::from_rgb(255, 140, 120))).frame(false);
                if ui.add(b).on_hover_text("Fly there").clicked() {
                    p.fly_to = Some(bevy::math::Vec2::new(spot.at.x, spot.at.y));
                }
            }
        });
    }
    ui.add_space(4.0);
}

/// How far a sub-section sits in under its section in the tree.
const SUB_INDENT: f32 = 16.0;

fn tree(ui: &mut egui::Ui, st: &mut State) {
    for cat in Cat::ALL {
        let on = st.cat == Some(cat);
        let text = egui::RichText::new(cat.label()).strong();
        // Left-aligned rows the width of the tree: a grow atom after the
        // label keeps it at the left edge (add_sized would centre it).
        let main = egui::Button::selectable(on && st.sub.is_none(), if on { text.color(GOLD) } else { text }).right_text("").min_size(egui::vec2(TREE_WIDTH - 14.0, 26.0));
        if ui.add(main).clicked() {
            st.cat = Some(cat);
            st.sub = None;
            st.query.clear();
        }
        if on {
            let groups = groups(cat);
            if groups.len() > 1 {
                for g in groups {
                    ui.horizontal(|ui| {
                        ui.add_space(SUB_INDENT);
                        let sub = egui::Button::selectable(st.sub == Some(g.name), egui::RichText::new(g.name).small()).right_text("").min_size(egui::vec2(TREE_WIDTH - 14.0 - SUB_INDENT, 22.0));
                        if ui.add(sub).clicked() {
                            st.sub = if st.sub == Some(g.name) { None } else { Some(g.name) };
                            st.query.clear();
                        }
                    });
                }
            }
        }
    }
}

/// The tiles of the section (or sub-section). Returns the hovered item.
fn grid(ui: &mut egui::Ui, p: &mut UiCtx, st: &State) -> Option<Item> {
    let Some(cat) = st.cat else {
        hint(ui, "Pick a section on the left.");
        return None;
    };
    let current = current_item(p.tools);
    let mut hovered = None;
    let mut picked = None;
    for g in groups(cat).into_iter().filter(|g| st.sub.is_none_or(|s| s == g.name)) {
        section(ui, &g.name.to_uppercase());
        // Rows of as many tiles as the column fits (laid out by hand:
        // `horizontal_wrapped` inside the scroll area did not wrap, and
        // the last tile of a row was cut off at the column's edge).
        let gap = 6.0;
        let per_row = (((ui.available_width() + gap) / (TILE.x + gap)).floor() as usize).max(1);
        for row in g.items.chunks(per_row) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                for item in row.iter().copied() {
                    let on = current.is_some_and(|c| c.same(item));
                    // [K16] A one-per-city attraction already built: greyed,
                    // not pickable, its name on hover.
                    let taken = taken_by(p, item);
                    let resp = ui.add_enabled_ui(taken.is_none(), |ui| tile(ui, p, item, on, None)).inner;
                    let resp = match &taken {
                        Some(name) => resp.on_disabled_hover_text(format!("One per city: {name} is already built.")),
                        None => resp,
                    };
                    if resp.hovered() {
                        hovered = Some(item);
                    }
                    if resp.clicked() && taken.is_none() {
                        picked = Some(item);
                    }
                }
            });
            ui.add_space(gap);
        }
    }
    if let Some(item) = picked {
        activate(item, p.tools);
    }
    hovered
}

/// [K16] The one-per-city attraction of this kind already built, by name.
fn taken_by(p: &UiCtx, item: Item) -> Option<String> {
    item.placeable().and_then(|pl| p.sim.world.landmark_taken(pl)).and_then(|b| p.sim.world.buildings.get(b)).map(|b| b.name.clone())
}

fn item_free(p: &UiCtx, item: Item) -> bool {
    taken_by(p, item).is_none()
}

/// [r19-buildsearch] The search's matches from every section, best first,
/// as the same tiles with their section as a tag. Returns the hovered item.
/// [r19-feat3] `sel` is the highlighted match (arrow keys), outlined, what
/// Enter picks; `scroll` brings it into view.
fn results(ui: &mut egui::Ui, p: &mut UiCtx, hits: &[super::build_search::Hit], sel: usize, scroll: bool) -> Option<Item> {
    if hits.is_empty() {
        section(ui, "NO MATCHES");
        hint(ui, "Nothing to build goes by that name. Try a kind or a use: power, bus, school, park, ferry.");
        return None;
    }
    let top = super::build_search::pick(hits, sel, |i| item_free(p, i));
    let head = match top {
        Some(t) => format!("{} MATCH{} · ENTER PICKS {}", hits.len(), if hits.len() == 1 { "" } else { "ES" }, t.label().to_uppercase()) + " (UP/DOWN MOVES)",
        None => format!("{} MATCHES", hits.len()),
    };
    section(ui, &head);
    let current = current_item(p.tools);
    let mut hovered = None;
    let mut picked = None;
    let gap = 6.0;
    let per_row = (((ui.available_width() + gap) / (TILE.x + gap)).floor() as usize).max(1);
    let mut index = 0usize;
    for row in hits.chunks(per_row) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
            for h in row {
                let idx = index;
                index += 1;
                let on = current.is_some_and(|c| c.same(h.item));
                let taken = taken_by(p, h.item);
                let resp = ui.add_enabled_ui(taken.is_none(), |ui| tile(ui, p, h.item, on, Some(h.cat.label()))).inner;
                if idx == sel && taken.is_none() {
                    // The highlighted match: a bright ring Enter picks.
                    ui.painter().rect_stroke(resp.rect.expand(2.0), 5.0, egui::Stroke::new(2.5, Color32::from_rgb(90, 230, 255)), egui::StrokeKind::Outside);
                    if scroll {
                        resp.scroll_to_me(None);
                    }
                }
                let resp = match &taken {
                    Some(name) => resp.on_disabled_hover_text(format!("One per city: {name} is already built.")),
                    None => resp.on_hover_text(format!("{} > {}", h.cat.label(), h.group)),
                };
                if resp.hovered() {
                    hovered = Some(h.item);
                }
                if resp.clicked() && taken.is_none() {
                    picked = Some(h.item);
                }
            }
        });
        ui.add_space(gap);
    }
    if let Some(item) = picked {
        activate(item, p.tools);
    }
    hovered
}

/// One tile: the thumbnail (or icon) and the name with its price; `tag`
/// (search results) its section, small, over the thumbnail's top corner.
fn tile(ui: &mut egui::Ui, p: &UiCtx, item: Item, on: bool, tag: Option<&str>) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(TILE, egui::Sense::click());
    // [K16] Greyed out when disabled (a landmark already built).
    let mut painter = ui.painter_at(rect);
    if !ui.is_enabled() {
        painter.set_opacity(0.35);
    }
    let fill = if on {
        Color32::from_rgb(110, 78, 32)
    } else if resp.hovered() {
        Color32::from_rgb(52, 44, 34)
    } else {
        Color32::from_rgb(22, 24, 36)
    };
    painter.rect_filled(rect, 4.0, fill);
    painter.rect_stroke(rect, 4.0, egui::Stroke::new(1.0, if on { GOLD } else { super::theme::EDGE_IDLE }), egui::StrokeKind::Inside);
    let img = Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 4.0 + THUMB * 0.5), egui::vec2(THUMB, THUMB));
    let thumb = item.placeable().and_then(|pl| p.thumbs.get(pl));
    match thumb {
        Some(id) => {
            painter.image(id, img, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            painter.rect_filled(img, 3.0, Color32::from_rgb(14, 16, 26));
            icon(&painter, img.shrink(18.0), item, if on { Color32::WHITE } else { GOLD });
        }
    }
    if let Some(tag) = tag {
        let ink = Color32::from_rgb(20, 20, 28);
        let galley = painter.layout_no_wrap(tag.to_string(), crate::ui::theme::small(), ink);
        let r = Rect::from_min_size(egui::pos2(rect.left() + 3.0, rect.top() + 3.0), galley.size() + egui::vec2(6.0, 2.0));
        painter.rect_filled(r, 3.0, GOLD);
        painter.galley(r.min + egui::vec2(3.0, 1.0), galley, ink);
    }
    let name = item.label();
    // [plant-groups] Solar and wind: price and output per m² of lot.
    let price = item.placeable().map(|pl| match pl {
        Placeable::Plant(k) if k.reference_area().is_some() => {
            let a = k.reference_area().unwrap_or(1.0);
            format!("{:.1}/m² · {:.0} kW/m²", pl.cost() / a, k.capacity_mw() * 1000.0 / a)
        }
        _ => format!("{:.0}", pl.cost()),
    });
    let font = crate::ui::theme::small();
    painter.text(egui::pos2(rect.center().x, img.bottom() + 3.0), egui::Align2::CENTER_TOP, super::fmt::elide(&name, 14), font, if on { Color32::WHITE } else { IVORY });
    if let Some(price) = price {
        painter.text(egui::pos2(rect.center().x, img.bottom() + 20.0), egui::Align2::CENTER_TOP, crate::ui::fmt::group_digits(&format!("${price}")), crate::ui::theme::small(), Color32::from_rgb(170, 160, 140));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// An icon for items with no building to show (and while thumbnails render).
fn icon(painter: &egui::Painter, r: Rect, item: Item, col: Color32) {
    match item {
        Item::Road("Roundabout") => icons::roundabout(painter, r, col),
        Item::Road("Interchange") => icons::interchange(painter, r, col),
        Item::Road("Crosswalk") => icons::crosswalk(painter, r, col),
        Item::Road("Tunnel") => {
            icons::road(painter, r, RoadKind::Street, 2, 2, col);
            painter.rect_stroke(r.shrink(r.width() * 0.08), r.width() * 0.3, egui::Stroke::new(1.5, Color32::from_rgb(170, 160, 150)), egui::StrokeKind::Inside);
        }
        Item::Road(label) if crate::tools::track_type(label).is_some() => {
            // [r34-offroad] A two-lane road in gravel's or dirt's colour.
            let dirt = if label.starts_with("Dirt") { Color32::from_rgb(150, 112, 70) } else { Color32::from_rgb(168, 160, 142) };
            icons::road(painter, r, RoadKind::Street, 1, 1, dirt);
        }
        Item::Road(label) => {
            if let Some((k, f, b, _)) = crate::tools::preset_values(label) {
                icons::road(painter, r, k, f, b, col);
            } else if let Some((_, f, b, k)) = ROAD_PRESETS.iter().find(|x| x.0 == label) {
                icons::road(painter, r, *k, *f, *b, col);
            }
        }
        Item::Track => icons::road(painter, r, RoadKind::Rail, 0, 0, col),
        Item::Zone(lu) => icons::land_use(painter, r, lu, super::theme::rgb_f(crate::map_layers::zone_hue(lu))),
        Item::Beach => {
            // Sand down to a blue sea, a red and white umbrella.
            let sand = Color32::from_rgb(222, 196, 140);
            let sea = Color32::from_rgb(40, 150, 210);
            let inner = r.shrink(r.width() * 0.12);
            painter.rect_filled(inner, 4.0, sand);
            let water = egui::Rect::from_min_max(egui::pos2(inner.min.x, inner.center().y + inner.height() * 0.15), inner.max);
            painter.rect_filled(water, 4.0, sea);
            let top = egui::pos2(inner.center().x - inner.width() * 0.1, inner.min.y + inner.height() * 0.2);
            painter.line_segment([top, egui::pos2(top.x, inner.center().y + inner.height() * 0.1)], egui::Stroke::new(1.5, Color32::from_gray(60)));
            painter.circle_filled(top, inner.width() * 0.2, Color32::from_rgb(230, 70, 60));
        }
        Item::NationalPark => {
            // A red cliff under a pale sky, a pine at its foot.
            let inner = r.shrink(r.width() * 0.12);
            let (l, rr, t, bt) = (inner.min.x, inner.max.x, inner.min.y, inner.max.y);
            let mesa = vec![egui::pos2(l, bt), egui::pos2(l + inner.width() * 0.12, t + inner.height() * 0.3), egui::pos2(l + inner.width() * 0.62, t + inner.height() * 0.3), egui::pos2(rr, bt)];
            painter.add(egui::Shape::convex_polygon(mesa, Color32::from_rgb(170, 84, 48), egui::Stroke::NONE));
            for k in 1..4 {
                let y = t + inner.height() * (0.3 + 0.17 * k as f32);
                painter.line_segment([egui::pos2(l + inner.width() * 0.08, y), egui::pos2(l + inner.width() * (0.66 + 0.1 * k as f32), y)], egui::Stroke::new(1.0, Color32::from_rgb(120, 58, 34)));
            }
            let pine = vec![egui::pos2(rr - inner.width() * 0.2, t + inner.height() * 0.35), egui::pos2(rr - inner.width() * 0.05, bt), egui::pos2(rr - inner.width() * 0.35, bt)];
            painter.add(egui::Shape::convex_polygon(pine, Color32::from_rgb(40, 82, 52), egui::Stroke::NONE));
        }
        Item::NaturePark => {
            // A green hill, a trail zig-zagging up it, two dark trees.
            let inner = r.shrink(r.width() * 0.12);
            let (l, rr, t, bt) = (inner.min.x, inner.max.x, inner.min.y, inner.max.y);
            let hill = vec![egui::pos2(l, bt), egui::pos2(l + inner.width() * 0.45, t + inner.height() * 0.2), egui::pos2(rr, bt - inner.height() * 0.35), egui::pos2(rr, bt)];
            painter.add(egui::Shape::convex_polygon(hill, Color32::from_rgb(92, 140, 70), egui::Stroke::NONE));
            let path = [(0.15, 0.95), (0.6, 0.8), (0.3, 0.62), (0.62, 0.47), (0.45, 0.3)].map(|(u, v)| egui::pos2(l + inner.width() * u, t + inner.height() * v));
            painter.add(egui::Shape::line(path.to_vec(), egui::Stroke::new(1.5, Color32::from_rgb(214, 190, 140))));
            for (u, v) in [(0.78, 0.62), (0.22, 0.72)] {
                let c = egui::pos2(l + inner.width() * u, t + inner.height() * v);
                painter.circle_filled(c, inner.width() * 0.11, Color32::from_rgb(40, 84, 44));
            }
        }
        Item::District => {
            let c = Color32::from_rgb(220, 90, 200);
            painter.rect_stroke(r.shrink(4.0), 6.0, egui::Stroke::new(2.0, c), egui::StrokeKind::Inside);
            painter.rect_filled(r.shrink(10.0), 4.0, c.gamma_multiply(0.35));
        }
        // [cable] A rope sagging between two pylons, a cabin on it.
        Item::CableLines => {
            let c = Color32::from_rgb(240, 180, 70);
            let (a, b) = (r.left_top() + egui::vec2(5.0, 10.0), r.right_top() + egui::vec2(-5.0, 6.0));
            let mid = egui::pos2((a.x + b.x) * 0.5, (a.y + b.y) * 0.5 + 8.0);
            painter.line(vec![a, mid, b], egui::Stroke::new(2.0, Color32::from_gray(190)));
            for q in [a, b] {
                painter.line_segment([q, egui::pos2(q.x, r.bottom() - 4.0)], egui::Stroke::new(2.5, Color32::from_gray(130)));
            }
            painter.line_segment([mid, mid + egui::vec2(0.0, 6.0)], egui::Stroke::new(1.5, Color32::from_gray(160)));
            painter.rect_filled(egui::Rect::from_center_size(mid + egui::vec2(0.0, 12.0), egui::vec2(12.0, 10.0)), 2.0, c);
        }
        Item::BusLines | Item::MetroLines => {
            let c = if item == Item::BusLines { super::theme::TEAL } else { Color32::from_rgb(190, 130, 230) };
            let pts = [r.left_bottom() + egui::vec2(4.0, -6.0), r.center() + egui::vec2(-6.0, 6.0), r.center() + egui::vec2(8.0, -8.0), r.right_top() + egui::vec2(-4.0, 6.0)];
            painter.line(pts.to_vec(), egui::Stroke::new(3.0, c));
            for q in pts {
                painter.circle_filled(q, 4.0, Color32::WHITE);
            }
        }
        Item::Place(Placeable::Toll(_)) => {
            let y = r.center().y;
            painter.line_segment([egui::pos2(r.left(), y), egui::pos2(r.right(), y)], egui::Stroke::new(r.height() * 0.45, Color32::from_rgb(60, 62, 72)));
            for i in 0..3 {
                let x = r.left() + r.width() * (0.25 + 0.25 * i as f32);
                painter.rect_filled(Rect::from_center_size(egui::pos2(x, y), egui::vec2(5.0, 12.0)), 1.0, col);
            }
            painter.line_segment([egui::pos2(r.left() + 4.0, y - 10.0), egui::pos2(r.right() - 4.0, y - 10.0)], egui::Stroke::new(2.0, Color32::from_rgb(240, 200, 80)));
        }
        // A building whose thumbnail is still rendering.
        Item::Place(_) | Item::RailPiece(_) => {
            painter.rect_stroke(r.shrink(6.0), 2.0, egui::Stroke::new(1.0, col.gamma_multiply(0.5)), egui::StrokeKind::Inside);
            painter.text(r.center(), egui::Align2::CENTER_CENTER, "…", crate::ui::theme::heading(), col);
        }
    }
}

/// What an item costs and does: the hovered one, else the one picked.
/// [r25-buildtext] Its name, the figures (one labelled grid, nothing said
/// twice), what it is and does for the city (`build_text`), then live
/// figures from the city.
fn info(ui: &mut egui::Ui, p: &mut UiCtx, item: Item, hovered: bool) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(item.label()).color(GOLD).strong().font(crate::ui::theme::lead()));
        if !hovered {
            ui.label(egui::RichText::new("· picked").small().weak());
        }
    });
    match item {
        Item::Place(pl) => {
            let picked = current_item(p.tools).is_some_and(|c| c.same(item)) && p.tools.tool == Tool::Buildings;
            let shown = if picked { pl.with_tier(p.tools.build_tier) } else { pl };
            figures(ui, shown);
        }
        Item::RailPiece(f) => figures(ui, Placeable::Rail(f)),
        Item::Zone(lu) => {
            // [r4-leisure] Commercial: the highest of its sub-zones'.
            let demand = if lu == LandUse::Commercial { p.sim.world.commercial_demand_overall() } else { p.sim.world.economy.demand_for(lu) };
            let col = super::theme::rgb_f(crate::map_layers::zone_hue(lu));
            ui.add(egui::ProgressBar::new(demand).text(format!("demand {:.0}%", demand * 100.0)).fill(col.gamma_multiply(0.7)).desired_height(18.0));
        }
        Item::MetroLines => {
            use nd_sim::subway as m;
            rows(
                ui,
                &[
                    ("tunnel", format!("{} a metre, {} a km a day", money(m::TUNNEL_COST_PER_M), money(m::TUNNEL_UPKEEP_PER_KM))),
                    ("trains", format!("every {} min each way, 05:00 to midnight", m::DEFAULT_HEADWAY)),
                    ("fare", format!("${:.2}", m::FARE)),
                ],
            );
        }
        Item::CableLines => {
            use nd_sim::cable::{GONDOLA, TRAMWAY};
            rows(
                ui,
                &[
                    ("station", format!("{}, {} a day", money(GONDOLA.station_cost), money(GONDOLA.station_upkeep))),
                    ("rope", format!("{} a metre, pylons from {}", money(GONDOLA.cost_per_m), money(GONDOLA.pylon_cost))),
                    ("gondola", format!("10-seat cabins, spans up to {:.0} m", GONDOLA.max_span)),
                    ("tramway", format!("two 100-seat cabins, spans up to {:.1} km", TRAMWAY.max_span / 1000.0)),
                ],
            );
        }
        Item::BusLines => rows(ui, &[("buses", format!("up to {} a depot", nd_sim::transit::DEPOT_CAPACITY))]),
        _ => {}
    }
    super::build_text::show(ui, &super::build_text::about(item));
    live(ui, p, item);
}

/// "$1,200".
fn money(x: f32) -> String {
    crate::ui::fmt::dollars(x as f64)
}

/// [r25-buildtext] What the city has of it now, under the text.
fn live(ui: &mut egui::Ui, p: &mut UiCtx, item: Item) {
    let w = &p.sim.world;
    let mut out: Vec<(&str, String)> = Vec::new();
    match item {
        Item::Beach => {
            let n = w.shore.beaches.len();
            let open = w.shore.beaches.values().filter(|b| b.usable()).count();
            out.push(("beaches", format!("{n} ({open} open and reachable) · {} on the sand now", w.shore.bathers())));
        }
        Item::NaturePark => out.push(("nature park plots", format!("{}", w.lots.values().filter(|l| l.shore.nature).count()))),
        Item::NationalPark => {
            out.push(("national parks", format!("{} ({} plots)", w.wild.parks.len(), w.lots.values().filter(|l| l.shore.national).count())));
            out.push(("fees", format!("${:.0} entry, ${:.0} a cabin night (two beds, ${:.2} each), to the city", nd_sim::wild::ENTRY_FEE, nd_sim::wild::CABIN_FEE, nd_sim::wild::CABIN_FEE * 0.5)));
            out.push(("protected", "no building but campgrounds; only park roads (a lane each way) and trails".to_string()));
        }
        Item::BusLines => {
            let t = &w.economy.transit;
            out.push(("network", format!("{} lines · {} depots for {} buses", w.transit.routes.len(), t.depots, t.depot_capacity)));
            out.push(("taxis", format!("{} cabs", w.taxis.counts().cabs)));
        }
        Item::CableLines => {
            let s = &w.cable.stats;
            out.push(("network", format!("{} lines · {} stations · {:.1} km of rope", s.lines, s.stations, s.rope_m / 1000.0)));
        }
        Item::MetroLines => {
            let s = &w.subway.stats;
            out.push(("network", format!("{} stations · {} lines · {:.1} km", s.stations, s.lines, s.tunnel_m / 1000.0)));
        }
        Item::Place(Placeable::Toll(_)) if !w.tolls.booths.is_empty() => {
            let t = &w.tolls;
            out.push(("tolls", format!("{} booths · {} cars paid today · {} taken", t.booths.len(), t.paid_today, money(t.revenue_today()))));
        }
        Item::Place(Placeable::Service(k, _)) if k.is_landmark() => {
            if let Some(b) = w.landmark(k).and_then(|b| w.buildings.get(b)) {
                out.push(("built", b.name.clone()));
            }
        }
        Item::Place(Placeable::Dock(_)) => {
            let s = &w.ports.stats;
            out.push(("docks", format!("{} port{} · {} terminal{} · {} ship{} out", s.ports, super::fmt::s(s.ports), s.terminals, super::fmt::s(s.terminals), s.ships_out, super::fmt::s(s.ships_out))));
            out.push(("today", format!("{} loads landed, {} waiting · {} ferry riders, {} cars · fares {}", s.freight_landed_today, s.waiting_cargo, s.ferry_riders_today, s.cars_ferried_today, money(s.ferry_fares_today))));
        }
        Item::RailPiece(_) => {
            let r = &w.rail.stats;
            out.push(("rail", format!("{} station{} · {} yard{} · {} train{} out · {} riders today", r.stations, super::fmt::s(r.stations), r.yards, super::fmt::s(r.yards), r.trains, super::fmt::s(r.trains), r.riders_today)));
        }
        Item::Zone(lu) => {
            // [civic-demand] What the city is short of, for civic and parks.
            if let Some(r) = w.economy.demand_reason(lu) {
                ui.add_space(6.0);
                section(ui, "IN THE CITY NOW");
                ui.label(egui::RichText::new(r).small().color(IVORY));
            }
        }
        _ => {}
    }
    if !out.is_empty() {
        ui.add_space(6.0);
        section(ui, "IN THE CITY NOW");
        rows(ui, &out);
    }
}

/// [r25-buildtext] How strongly a building moves the land value near it.
fn land_value_row(radius: f32, weight: f32) -> Option<(&'static str, String)> {
    if radius <= 0.0 || weight == 0.0 {
        return None;
    }
    let how = match weight.abs() {
        x if x >= 0.25 => "strongly ",
        x if x >= 0.1 => "",
        _ => "slightly ",
    };
    let verb = if weight > 0.0 { "raises" } else { "lowers" };
    Some(("land value", format!("{how}{verb} it within {radius:.0} m")))
}

/// Cost, upkeep, jobs, size and every other figure of a placeable, as
/// labelled rows. [r25-buildtext] The one place figures are shown: the
/// text under them (`build_text`) never repeats them.
pub fn figure_rows(what: Placeable) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    // [plant-groups] Solar and wind: per 1,000 m² of lot; the card by
    // the pointer shows the figures for the lot under it.
    let per = match what {
        Placeable::Plant(k) => k.reference_area().map(|a| 1000.0 / a),
        _ => None,
    };
    match (what, per) {
        // [r37-app] (audit 11) A booth is priced by its road: a kiosk a lane.
        (Placeable::Toll(s), _) if s.cost_for(1) != s.cost_for(2) => {
            use nd_sim::tolls::{QUOTE_LANES as q, TOLL_BASE_COST, TOLL_BASE_UPKEEP, TOLL_LANE_COST, TOLL_LANE_UPKEEP};
            out.push(("cost", format!("{} on a {q}-lane road ({} + {} a lane)", money(s.cost_for(q)), money(TOLL_BASE_COST), money(TOLL_LANE_COST))));
            out.push(("upkeep", format!("{} a day on a {q}-lane road ({} + {} a lane)", money(s.upkeep_for(q)), money(TOLL_BASE_UPKEEP), money(TOLL_LANE_UPKEEP))));
        }
        (_, Some(f)) => {
            out.push(("cost", format!("{} per 1,000 m²", money(what.cost() * f))));
            out.push(("upkeep", format!("{} a day per 1,000 m²", money(what.upkeep() * f))));
        }
        (_, None) => {
            out.push(("cost", money(what.cost())));
            out.push(("upkeep", format!("{} a day", money(what.upkeep()))));
        }
    }
    if what.jobs() > 0 {
        out.push(("jobs", format!("{}", what.jobs())));
    }
    if what.min_area() > 0.0 {
        out.push(("lot", format!("{:.0} m² or more", what.min_area())));
    }
    match what {
        Placeable::Plant(k) => {
            match per {
                // [plant-scale] Thermal plants: sized to their site, capped.
                Some(f) if k.sized_when_built() => {
                    let (lo, hi) = k.size_range();
                    out.push(("output", format!("{:.0} MW per 1,000 m²: {:.0} MW on {:.0} m² up to {:.0} MW on {:.0} m² (more ground is yard)", k.capacity_mw() * f, k.capacity_at(lo), k.min_area(), k.capacity_at(hi), k.max_area())));
                }
                Some(f) => {
                    out.push(("output", format!("{:.0} MW per 1,000 m², up to {:.0} MW a lot", k.capacity_mw() * f, k.capacity_mw() * nd_sim::power::MAX_LOT_SCALE)));
                    out.push(("groups", format!("touching lots join one {} (+{:.0}% a lot, up to +{:.0}%)", if k == nd_sim::PowerPlantKind::Solar { "Sunfield" } else { "Wind Park" }, nd_sim::world::plant_groups::PLANT_GROUP_BONUS_PER_LOT * 100.0, nd_sim::world::plant_groups::PLANT_GROUP_BONUS_MAX * 100.0)));
                }
                None => out.push(("output", format!("{:.0} MW (fixed size)", k.capacity_mw()))),
            }
            let (r, w) = k.pollution();
            out.extend(land_value_row(r, w));
        }
        Placeable::Battery(k) => {
            out.push(("stores", format!("{:.0} MWh", k.capacity_mwh())));
            out.push(("power", format!("charges or delivers up to {:.0} MW", k.max_mw())));
            out.push(("round trip", format!("{:.0}% comes back out", nd_sim::power::BATTERY_CHARGE_EFF * nd_sim::power::BATTERY_DISCHARGE_EFF * 100.0)));
        }
        Placeable::Service(k, t) => {
            use nd_sim::waste as wa;
            if k.radius(t) > 0.0 {
                let how = if matches!(k, ServiceKind::TrashDepot | ServiceKind::ParkingEnforcement) { "around" } else { "by road" };
                out.push(("coverage", format!("{:.0} m {how}", k.radius(t))));
            }
            if k.units(t) > 0 {
                out.push(("units", format!("{} {}{}", k.units(t), k.unit_kind().map_or("", |u| u.label()), super::fmt::s(k.units(t)))));
            }
            let cap = k.capacity(t);
            if cap > 0 {
                let (label, unit) = match k {
                    ServiceKind::Health => ("beds", ""),
                    ServiceKind::Stadium => ("seats", ""),
                    ServiceKind::Jail => ("cells", ""),
                    ServiceKind::School => ("pupils", ""),
                    ServiceKind::University => ("students", ""),
                    k if k.is_landmark() => ("visitors", " at once"),
                    _ => ("capacity", ""),
                };
                out.push((label, format!("{cap}{unit}")));
            }
            let ti = t.index();
            match k {
                ServiceKind::Landfill => {
                    out.push(("holds", format!("{} t, then it is full", super::fmt::group_digits(&format!("{:.0}", wa::LANDFILL_T[ti])))));
                    out.push(("tipping", format!("{} a tonne", money(wa::COST_LANDFILL))));
                }
                ServiceKind::Incinerator => {
                    out.push(("burns", format!("{:.0} t a day", wa::BURN_T_DAY[ti])));
                    out.push(("power", format!("{:.1} MWh a tonne to the grid", wa::MWH_PER_T)));
                    out.push(("burning", format!("{} a tonne", money(wa::COST_BURN))));
                }
                ServiceKind::RecyclingPlant => {
                    out.push(("sorts", format!("{:.0} t a day", wa::SORT_T_DAY[ti])));
                    out.push(("sorting", format!("{} a tonne", money(wa::COST_SORT))));
                }
                ServiceKind::TransferStation => {
                    out.push(("takes", format!("{:.0} t a day", wa::TRANSFER_T_DAY[ti])));
                    out.push(("shipping", format!("{} a tonne by rail or ship, {} by road", money(wa::COST_SHIP), money(wa::COST_TRANSFER_ROAD))));
                }
                ServiceKind::TrashDepot => out.push(("trucks", format!("two crew each, {:02}:00 to {:02}:00", nd_sim::trash::SHIFT.0, nd_sim::trash::SHIFT.1))),
                _ => {}
            }
            if k.is_landmark() {
                out.push(("open", help::hours_label(k.hours())));
                out.push(("admission", if k.admission() > 0.0 { money(k.admission()) } else { "free".to_string() }));
                out.push(("tourist draw", format!("{:.0} points", k.tourist_pull())));
            }
            let (r, w) = k.land_value(t);
            out.extend(land_value_row(r, w));
        }
        Placeable::BusDepot => out.push(("buses", format!("up to {}", nd_sim::transit::DEPOT_CAPACITY))),
        Placeable::MetroStation => {
            out.push(("tunnel", format!("{} a metre to lay lines", money(nd_sim::subway::TUNNEL_COST_PER_M))));
            out.push(("fare", format!("${:.2}", nd_sim::subway::FARE)));
        }
        Placeable::ParkingLot(s) => {
            let m2 = if s.surface() { nd_sim::enforcement::SURFACE_M2_PER_SPACE } else { nd_sim::enforcement::DECK_M2_PER_SPACE };
            out.push(("spaces", format!("one per {m2:.0} m² of plot{}", if s.surface() { "" } else { " on every deck" })));
            out.push(("fee", format!("${:.2} a visit (you can change it)", s.default_price())));
        }
        Placeable::Campground => {
            out.push(("pitches", format!("one per {:.0} m² of plot, up to {}", nd_sim::wild::PITCH_AREA, nd_sim::wild::MAX_PITCHES)));
            out.push(("fee", format!("${:.0} a pitch a night, to the city", nd_sim::wild::NIGHT_FEE)));
            out.push(("needs", "a walking path or trail beside it".to_string()));
        }
        Placeable::BikePark(s) => {
            let a = s.min_area() * 3.0;
            out.push(("racks", format!("about {} bikes on {a:.0} m²", s.capacity_for(a))));
            out.push(("roof", if s.covered() { "yes" } else { "no, open racks" }.to_string()));
        }
        Placeable::Toll(s) => {
            out.push(("toll", format!("${:.2} a car (you can change it)", s.default_price())));
            out.push(("speed through", format!("{:.0} km/h", s.speed() * 3.6)));
            out.push(("needs", format!("a straight run of {:.0} m", s.clearance() * 2.0 + 2.0)));
        }
        Placeable::CargoHub => {
            use nd_sim::cargo_hub as h;
            out.push(("serves", format!("businesses within {}", super::fmt::group_digits(&format!("{:.0} m", h::HUB_REACH)))));
            out.push(("port or yard", format!("one within {:.0} m unloads straight in", h::SIDING_REACH)));
            out.push(("road imports", format!("{:.0}% cheaper", (1.0 - h::ROAD_IMPORT_FACTOR) * 100.0)));
            out.push(("exports", format!("{:.0}% more", (h::EXPORT_BONUS - 1.0) * 100.0)));
        }
        Placeable::MilitaryBase => {
            use nd_sim::military as m;
            out.push(("site", format!("{:.0} × {:.0} m behind a street, growing to {:.0} × {:.0} m", m::STEPS[0].1, m::STEPS[0].2, m::STEPS[3].1, m::STEPS[3].2)));
            out.push(("jobs", format!("{} to {} townspeople, paid by the forces", m::JOBS[0], m::JOBS[3])));
            out.push(("fee", format!("${:.0} to ${:.0} a day to the city", m::FEE_PER_DAY[0], m::FEE_PER_DAY[3])));
            out.push(("noise", format!("land value down within {:.0} to {:.0} m", m::NOISE_REACH + m::NOISE_REACH_STEP, m::NOISE_REACH + 4.0 * m::NOISE_REACH_STEP)));
        }
        Placeable::Airport(s) => {
            let (l, d) = s.size();
            out.push(("site", format!("about {l:.0} × {d:.0} m")));
            out.push(("levelling", format!("up to {:.0} m of cut or fill", nd_sim::airport::MAX_EARTHWORK)));
            out.push(("approaches", format!("clear, rising 1 in {:.0} off the runway ends", 1.0 / nd_sim::airport::APPROACH_SLOPE)));
        }
        Placeable::Rail(f) => {
            let (w, d) = nd_sim::Facility::size(f);
            out.push(("footprint", format!("{w:.0} × {d:.0} m, track on one side, a street on the other")));
            match f {
                RailFacility::Station => out.push(("trips", format!("people ride for trips over {:.0} m", nd_sim::rail::RAIL_TRIP_MIN))),
                RailFacility::Central => out.push(("reach", format!("people walk {:.0} m to it", nd_sim::rail::CENTRAL_REACH))),
                RailFacility::FreightYard => {
                    out.push(("imports", format!("{:.0}% cheaper by rail", (1.0 - nd_sim::rail::RAIL_IMPORT_FACTOR) * 100.0)));
                    out.push(("exports", format!("{:.0}% more", (nd_sim::rail::RAIL_EXPORT_BONUS - 1.0) * 100.0)));
                }
            }
        }
        Placeable::Dock(k) => {
            let (w, d) = k.size();
            out.push(("footprint", format!("{w:.0} × {d:.0} m")));
            match k {
                PortKind::ShippingPort => {
                    out.push(("water", format!("{:.0} m wide or the sea", k.min_width())));
                    out.push(("imports", format!("{:.0}% cheaper by ship", (1.0 - nd_sim::ports::SHIP_IMPORT_FACTOR) * 100.0)));
                    out.push(("exports", format!("{:.0}% more", (nd_sim::ports::SHIP_EXPORT_BONUS - 1.0) * 100.0)));
                }
                PortKind::FerryTerminal => out.push(("fare", money(nd_sim::ports::FERRY_FARE))),
                PortKind::FerryTerminalLarge => {
                    out.push(("water", format!("{:.0} m wide or more", k.min_width())));
                    out.push(("a sailing", format!("{} people and {} cars", k.ferry_capacity(), k.car_deck())));
                    out.push(("fares", format!("{} a head, {} a car", money(nd_sim::ports::FERRY_FARE), money(nd_sim::ports::CAR_FERRY_FARE))));
                }
                _ => {}
            }
            // [economy]
            if k.berths() > 0 {
                out.push(("berths", format!("{}", k.berths())));
                if k.is_marina() {
                    out.push(("water", format!("{:.0} m wide, a lake or the sea", k.min_width())));
                }
            }
        }
    }
    out
}

/// The figures as a small labelled table.
fn figures(ui: &mut egui::Ui, what: Placeable) {
    let r = figure_rows(what);
    egui::Grid::new(("build_figures", format!("{what:?}"))).num_columns(2).spacing(egui::vec2(10.0, 1.0)).show(ui, |ui| grid_rows(ui, &r));
}

/// Labelled rows outside a placeable (lines, the city now).
fn rows(ui: &mut egui::Ui, r: &[(&str, String)]) {
    egui::Grid::new(ui.next_auto_id()).num_columns(2).spacing(egui::vec2(10.0, 1.0)).show(ui, |ui| grid_rows(ui, r));
}

fn grid_rows(ui: &mut egui::Ui, r: &[(&str, String)]) {
    for (label, value) in r {
        ui.label(egui::RichText::new(*label).small().weak());
        ui.add(egui::Label::new(egui::RichText::new(value).small()).wrap());
        ui.end_row();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r19-qa3] A search left in the box hid the sections: after a load or
    /// a closed window, R or a section showed "NO MATCHES" for the old word.
    #[test]
    fn a_closed_window_or_another_section_forgets_the_search() {
        let ctx = egui::Context::default();
        set_search(&ctx, "zzqx");
        assert_eq!(search_text(&ctx), "zzqx");
        set_open(&ctx, false);
        set_open(&ctx, true);
        assert_eq!(search_text(&ctx), "", "closing forgets it");
        set_search(&ctx, "zzqx");
        show_section(&ctx, Cat::Roads);
        assert_eq!(search_text(&ctx), "", "a section asked for shows that section");
        // A tool of another section picked by key while a search is up.
        let mut t = ToolState::default();
        follow_tools(&ctx, &t);
        set_search(&ctx, "power");
        let top = crate::ui::build_search::search("power")[0];
        activate(top.item, &mut t);
        follow_tools(&ctx, &t);
        assert_eq!(search_text(&ctx), "power", "a pick from the matches keeps them");
        activate(Item::Road("Street"), &mut t);
        follow_tools(&ctx, &t);
        assert_eq!(search_text(&ctx), "", "R for roads shows the roads");
    }

    #[test]
    fn every_placeable_is_in_exactly_one_section() {
        for (_, item) in placeables() {
            let n = Cat::ALL.iter().filter(|c| groups(**c).iter().any(|g| g.items.iter().any(|i| i.same(item)))).count();
            assert_eq!(n, 1, "{item:?} listed {n} times");
        }
    }

    #[test]
    fn picking_an_item_selects_it() {
        for cat in Cat::ALL {
            for g in groups(cat) {
                for item in g.items.iter().copied() {
                    let mut t = ToolState::default();
                    activate(item, &mut t);
                    let now = current_item(&t).expect("a build tool");
                    assert!(now.same(item), "{item:?} came back as {now:?}");
                    assert_eq!(cat_of(now), cat, "{item:?}");
                }
            }
        }
    }

    #[test]
    fn highlight_names_resolve_to_a_section_a_sub_section_or_a_kind() {
        assert_eq!(resolve_highlight("power"), Some((Cat::Power, None, None)));
        assert_eq!(resolve_highlight("safety"), Some((Cat::Services, Some("Safety"), None)));
        assert_eq!(resolve_highlight("parking"), Some((Cat::Transit, Some("Parking"), None)));
        let (cat, sub, item) = resolve_highlight("health").unwrap();
        assert_eq!((cat, sub), (Cat::Services, Some("Health and education")));
        assert_eq!(item.and_then(|i| i.placeable()).map(norm), Some(Placeable::Service(ServiceKind::Health, Tier::Mid)));
        assert_eq!(resolve_highlight("police").map(|r| r.1), Some(Some("Safety")));
        assert_eq!(resolve_highlight("metro_station").map(|r| (r.0, r.1)), Some((Cat::Transit, Some("Metro"))));
        assert!(resolve_highlight("nonsense").is_none());
        // Roads, zones and tolls put down no buildings to show.
        assert!(highlight_kinds(Cat::Roads, None).is_empty());
        assert!(highlight_kinds(Cat::Zoning, None).is_empty());
        assert!(highlight_kinds(Cat::Transit, Some("Tolls")).is_empty());
        assert!(!highlight_kinds(Cat::Rail, None).is_empty(), "stations and yards");
    }

    #[test]
    fn a_picked_item_is_the_focus_only_inside_the_section_shown() {
        let mut t = ToolState::default();
        activate(Item::Place(Placeable::Service(ServiceKind::Health, Tier::High)), &mut t);
        let sel = highlight_sel(Some(Cat::Services), Some("Health and education"), &t).unwrap();
        assert_eq!(sel.focus, Some(Placeable::Service(ServiceKind::Health, Tier::Mid)));
        assert_eq!(highlight_sel(Some(Cat::Services), Some("Safety"), &t).unwrap().focus, None);
        assert!(highlight_sel(Some(Cat::Roads), None, &t).is_none());
    }

    #[test]
    fn drawing_a_bus_line_highlights_only_bus_depots() {
        let mut t = ToolState::default();
        activate(Item::BusLines, &mut t);
        assert_eq!(t.tool, Tool::Transit);
        let sel = highlight_sel(Some(Cat::Transit), None, &t).expect("the bus depots are shown");
        assert_eq!(sel.sub, Some("Buses"));
        let kinds = highlight_kinds(sel.cat, sel.sub);
        assert!(kinds.iter().all(|p| matches!(p, Placeable::BusDepot)), "{kinds:?}");
    }

    #[test]
    fn rail_track_is_only_under_rail() {
        assert!(!groups(Cat::Roads).iter().any(|g| g.items.contains(&Item::Track)));
        assert!(groups(Cat::Rail).iter().any(|g| g.items.contains(&Item::Track)));
    }
}
