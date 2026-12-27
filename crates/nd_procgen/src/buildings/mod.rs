//! Building grammar. Takes a parcel, land use, floors, tier, condition and a
//! seed and returns geometry bucketed by surface.
//!
//! Every (land use, tier) pair has its own family of styles, picked by weight
//! from the rules file, so an industrial slum reads as junkyards and rusted
//! sheds while a high-value industrial block gets datacentres and container
//! depots. Footprints follow the parcel polygon: a triangular corner lot gets
//! a triangular building.

pub mod adjacency;
pub mod air;
/// [megacorp] Brands on buildings and the university's hall.
pub mod brand;
// [tenants] a sign over each shop of a building let in parts
mod shopfronts;
mod ghost_signs;
// [malls] Strip malls, malls and mega-malls.
mod malls;
// [megablocks] mega-corps' arcologies
mod megablock;
mod footing;
/// [r25-dense] Split flats and rooftop storeys on every residential style.
mod denser;
mod downpipes;
mod flank;
mod rooftop;
#[cfg(test)]
mod footing_tests;
mod civic;
mod commercial;
mod construction;
/// [r14-builders] The builder's yard and the builders' merchant.
mod builders;
// [r17-goods] the new chains' looks
mod goods;
// [r18-detail] The goods works' working parts.
mod goods_detail;
mod dense;
/// [r4-style] The Hong Kong detail pass (docs/STYLE_REFERENCE.md).
pub mod hk;
/// [r46-estates] Housing estates: one design, four to twelve times.
pub mod housing;
/// [capsule] The Capsule district's white domes, saucers and pill towers.
mod capsule;
/// [r4-brick] Foundry Row's Brick & Steel: rows, lofts, pub, hall, estate.
mod brick;
/// [r4-brick] Brick & Steel's works: saw-tooth sheds, foundry, gas works.
mod brick_works;
/// [lantern] Lantern Alley: shophouses, alleys, stalls, halls, workshops.
mod lantern;
/// [garden] The Garden Suburb's houses, shops and garden manor.
mod garden;
/// [r4-harbour] Harbour Pastel: terraces, boathouses, cafés, sheds, villa.
mod harbour;
/// [r4-oldstone] Old Town Charter's Old Stone: houses, rows, arcades, halls, manor.
mod oldstone;
/// [r4-oldstone] Old Stone's works: the mill, the tannery, cobbled yards.
mod oldstone_works;
/// [r4-solarpunk] Solarpunk Green: terraces, towers, halls, farms, villa.
mod solarpunk;
/// [r4-glass] Glass Campus: flats, towers, labs, sheds, offices, quads, halls.
mod glasscampus;
/// [r4-patchwork] Patchwork: shacks, stilt houses, stalls, scrap, compound.
mod patchwork;
/// [r4-skyline] Skyline Luxe: towers, twin towers, pools, helipads, a mall, boutiques, the sky villa.
mod skyline;
// [r25-walled] The Walled Quarter's and Afterglow Mile's own buildings.
mod afterglow;
mod walled;
/// [districts] District looks: style menus and palettes, hotels.
pub mod district;
/// [r25-stories] The Empire District's look.
mod empire;
/// [r25-stories] The height-limited stories' landmarks.
mod story_landmarks;
/// [r25-stories] The story docs' facts block and its doc guard.
pub mod story_docs;
mod entertainment;
/// [land] Shacks, trailer parks, huts, suburbs, McMansions, mansions, mega
/// hotels and museums.
mod estates;
mod industrial;
pub mod kit;
mod park;
/// [r26-backlots] A house's back-yard playground (`back_grow`).
pub(crate) use park::playground as park_playground;
mod parking;
// [r34-wild] campgrounds
mod camping;
pub mod parts;
mod power;
pub mod rail;
pub mod waterworks;
pub mod transit;
mod residential;
/// [r42-density] The podium tower: shops to the sidewalk, 30-60 floors on them.
mod podium;
mod stacks;
#[cfg(test)]
mod stacks_tests;
/// [supertall] Skyscrapers, supertalls and megatalls.
mod supertall;
mod towers;
mod works;
/// [subway] Metro entrances and the Central Station.
pub mod subway;

pub use adjacency::{building_style, style_extras, Neighbour, StyleBook};
mod services;
/// [attractions] The landmark attractions' looks.
mod attractions;
pub use attractions::{dome_rig_parts, SLIT_ARC, VIEWER_GAP};
/// [r6-architects] The architects' league: landmarks fitted to their site.
pub mod architects;
pub use architects::{site_look, SiteLook};
#[cfg(test)]
mod architects_tests;
/// [pt-visual] Player-placed monuments: obelisks, statues, arches, memorials, halos.
mod monuments;
/// [society] The trash depot.
mod sanitation;
/// [economy] Shops, garages and places to go out opened by the economy.
mod trades;
// [r4-leisure-places] places to eat and go out
mod eatout;
/// [economy] Farms, slaughterhouse, strip mine, trash company, fish trades.
mod rural;
/// [economy] Land side of marinas and fishing ports.
mod docks;
/// [waterfront] Beach resorts, waterfront hotels, pier restaurants, beach bars,
/// boat rentals, public beaches and private jetties.
pub mod shore;
pub use shore::{BeachLook, ShoreLook};
// [r12-odd-lots] small buildings on big sites: at the street, in grounds
pub mod grounds;
#[cfg(test)]
mod grounds_tests;
// [dirty-industry] smelters, factory farms, chemical works, stained ground
pub mod dirty;
#[cfg(test)]
mod dirty_tests;
#[cfg(test)]
mod economy_tests;
#[cfg(test)]
mod pt_visual_tests;
pub use parts::{NEON_MARK, NIGHT_MARK, WINDOW_LIGHT_MARK};
pub use parts::{box_life, box_number, real_box, BoxLife, BoxSlot};
pub use construction::{crane_jib, crane_paint, crane_slew, CraneRig, CRANE_JIBS, CRANE_LIFT_MINUTES, CRANE_SLEW_RANGE, CRANE_SWEEP};
pub use services::GameRig;
pub use power::{battery_lights, coal_vents, CoalVent, solar_head, solar_trackers, wind_rotor, wind_turbines, PlantField, SolarTracker, Turbine, SOLAR_HUB, SOLAR_MAX_TILT, TURBINE_MAST, TURBINE_RADIUS, TURBINE_ROTOR_H};
pub use parking::surface_lot_bays_world;
pub use rural::strip_mine_hole;
pub use sanitation::incinerator_vents;

use crate::palette::Palette;
use crate::surface::{Geometry, Surface};
use glam::{Vec2, Vec3};
use nd_sim::rng_for;
use nd_sim::zoning::point_in_polygon;
#[cfg(test)]
use nd_sim::zoning::polygon_area;
use nd_sim::park::ParkLayout;
use nd_sim::rail::{RailFacility, RailLink};
use nd_sim::power::PowerPlantKind;
use nd_sim::{LandUse, Lot, Tier};
use rand::Rng;
use serde::{Deserialize, Serialize};

/// [r30-junctions] (PT31-32) The storeys each style draws for its floors.
mod storeys;
pub use storeys::drawn_storeys;
mod choose;
/// [r42-look] Each building's own wall color, glass, roof and dirt.
pub mod coat;
mod context;
mod frame;
mod crane;
mod room_light;
mod rules;
mod style;
/// [r41-shops] The downtown kit: curtain-wall frames, window-cleaning gear, tower lobbies.
mod tower_kit;
mod facade_kit;
pub use choose::*;
pub use context::*;
pub use frame::*;
pub use crane::{CraneLoad, TowerCrane};
pub use room_light::{RoomLight, NEON_STRIP_ACCENT};
pub use rules::*;
pub use style::*;

#[allow(clippy::too_many_arguments)]
pub fn generate_building(
    lot: &Lot,
    land_use: LandUse,
    floors: u8,
    tier: Tier,
    condition: f32,
    seed: u64,
    rules: &BuildingRules,
    palette: &Palette,
    extras: &Extras,
) -> Geometry {
    let style = choose_style(lot, land_use, floors, tier, seed, rules, extras);
    generate_styled_extras(lot, land_use, floors, tier, condition, seed, style, rules, palette, extras)
}

/// Generate a specific style; used by the tests and the style browser.
#[allow(clippy::too_many_arguments)]
pub fn generate_styled(
    lot: &Lot,
    land_use: LandUse,
    floors: u8,
    tier: Tier,
    condition: f32,
    seed: u64,
    style: Style,
    rules: &BuildingRules,
    palette: &Palette,
) -> Geometry {
    generate_styled_extras(lot, land_use, floors, tier, condition, seed, style, rules, palette, &Extras::default())
}

/// A specific style with its extras; [viewer] the building viewer's
/// catalogue draws every style this way.
#[allow(clippy::too_many_arguments)]
pub fn generate_styled_extras(
    lot: &Lot,
    land_use: LandUse,
    floors: u8,
    tier: Tier,
    condition: f32,
    seed: u64,
    style: Style,
    rules: &BuildingRules,
    palette: &Palette,
    extras: &Extras,
) -> Geometry {
    let mut rng = rng_for(seed, 13);
    // [r46-estates] A block of an estate is what the estate's design says.
    let (floors, tier) = extras.housing.map_or((floors, tier), |b| (b.floors, b.estate.design.tier));
    let r = rules.for_land_use(land_use);
    // [districts] A look re-tints the walls, windows and signs.
    let tinted = extras.look.filter(|_| extras.service.is_none() && extras.plant.is_none()).map(|l| district::apply(l, rules.style(tier), r, palette));
    // [r25-walled] Afterglow Mile's signs and windows are warm (amber, red,
    // magenta), whatever look the building was built in: set apart from
    // Neo Tokyo Heights' cold blues and cyans. [r25-stories] Any story
    // whose night palette in the story table re-tints.
    let night = extras.story.map(|s| &s.def().night).filter(|n| n.tints());
    let tinted = match night.filter(|_| extras.service.is_none() && extras.plant.is_none()) {
        Some(n) => {
            let (ts, lr, p) = tinted.unwrap_or_else(|| (rules.style(tier).clone(), r.clone(), palette.clone()));
            Some(district::night_tint(n, ts, lr, p))
        }
        None => tinted,
    };
    let finish = match &tinted {
        Some((ts, lr, p)) => Finish { rules: lr, style: ts, palette: p },
        None => Finish { rules: r, style: rules.style(tier), palette },
    };
    // [r25-dense] Rooftop storeys are drawn as a layer of rooms on the
    // roof (`denser::dress`): the mass stands that many floors lower.
    let drawn = if land_use == LandUse::Residential && extras.rooftop > 0 && extras.construction.is_none() && extras.demolition.is_none() { floors.saturating_sub(extras.rooftop).max(1) } else { floors };
    let ctx = Ctx::new(lot, style, land_use, drawn, tier, condition, seed, finish, extras);
    if let Some(progress) = extras.demolition {
        // What stood there, cut down to what is left, in its site.
        // (An estate's block and its site are set on their ground together.)
        let level = Extras { live_parked: false, housing: extras.housing.map(|b| housing::BlockLook { ground: None, ..b }), ..*extras };
        let mut g = match extras.construction.filter(|_| !own_shape(style, extras)) {
            // [r46-estates] It never opened: the frame, as far as it got.
            Some(built) => {
                let rng = &mut rng_for(seed, 13);
                level.housing.and_then(|b| housing::draw(&ctx, lot, finish, rng, &level, &b)).unwrap_or_else(|| building_site(&ctx, style, rng, &level, built))
            }
            None => generate_styled_extras(lot, land_use, floors, tier, condition, seed, style, rules, palette, &Extras { demolition: None, construction: None, ..level }),
        };
        // (Its scaffold goes up around its own walls, not the lot's.)
        let ctx = extras.housing.and_then(|b| housing::site(&ctx, lot, finish, extras, &b)).unwrap_or(ctx);
        // [r4-style] Cut down as one: no AC unit left hanging in the air.
        // [r20-arch] The close layer's fine trim (reveals up a tower) goes
        // with the glazing; the rest folds into the base.
        g.detail[2] = Vec::new();
        g.flatten_detail();
        // [fix/buildings-ui] Stripped out first: the power is off.
        construction::lights_out(&mut g);
        construction::demolition_site(&mut g, &ctx, &mut rng, progress);
        if let Some(b) = &extras.housing {
            housing::settle(&mut g, b);
        }
        return g;
    }
    if let Some(g) = extras.housing.and_then(|b| housing::draw(&ctx, lot, finish, &mut rng, extras, &b)) {
        return g;
    }
    if let Some(progress) = extras.construction {
        return building_site(&ctx, style, &mut rng, extras, progress);
    }
    let g = finished(&ctx, style, &mut rng, extras);
    // [r12-odd-lots] A small shop or bar that left most of a big site bare
    // (a yard of paving round it) stands at the street on a plot of its
    // use's size; the rest of the site is laid out as grounds.
    if grounds::roomy(lot, land_use) && grounds::candidate(style, extras) && grounds::cover(&g, lot) < grounds::MAX_COVER {
        if let Some(front) = grounds::front_plot(lot, land_use) {
            let mut out = generate_styled_extras(&front, land_use, floors, tier, condition, seed, style, rules, palette, &Extras { shore: None, park: None, ..*extras });
            grounds::draw(&mut out, lot, &front, tier, ctx.wear, seed, ctx.palette, extras.shore.map_or(Vec2::ZERO, |s| s.seaward));
            return out;
        }
    }
    g
}

/// [r43-color] What the weather has left of the paint on a finished mesh
/// (`old_paint`): a district known for its colors keeps more of them.
fn age_paint(g: &mut Geometry, ctx: &Ctx, look: Option<nd_sim::districts::Look>) {
    use nd_sim::districts::Look as L;
    let keep = match look {
        Some(L::HarbourPastel | L::Lantern | L::NightMarket | L::Capsule | L::SolarpunkGreen) => crate::old_paint::CARED_FOR,
        _ => crate::old_paint::OLD,
    };
    crate::old_paint::fade(g, keep, ctx.seed);
}

/// Whether a building goes up (and a site given up comes down) in a shape of
/// its own instead of as a plain concrete frame.
fn own_shape(style: Style, extras: &Extras) -> bool {
    matches!(style, Style::MegaBlock | Style::PodiumTower) || Style::CAPSULE.contains(&style) || style == Style::Supertall && extras.tower.is_some()
}

/// A building still going up: its site at `progress`.
fn building_site(ctx: &Ctx, style: Style, rng: &mut nd_sim::SimRng, extras: &Extras, progress: f32) -> Geometry {
    let mut g = Geometry::with_live_trees(extras.live_trees);
    // [supertall] A league tower's site: the core leading, a jump crane.
    if let Some(t) = extras.tower.filter(|_| style == Style::Supertall) {
        supertall::site(&mut g, ctx, &t, progress);
        // [r42-look] (B22) The glazing going up behind the frame is its own.
        if let Some(coat) = &extras.coat {
            coat::glaze(&mut g, coat, 0.0);
        }
        return g;
    }
    // [megablocks] An arcology's four stages, a crane per tower.
    if style == Style::MegaBlock {
        megablock::site(&mut g, ctx, extras, progress);
        return g;
    }
    if Style::CAPSULE.contains(&style) {
        // [K39] The domes, pills and saucers go up in their own shape: the
        // finished building (from the same stream, so the same building)
        // cut at the height the work has reached.
        let shell = finished(ctx, style, &mut rng.clone(), extras);
        construction::shaped_site(&mut g, ctx, rng, progress, shell, &[]);
        return g;
    }
    // [r42-density] A podium tower likewise: the podium, then its slender
    // towers, not a slab over the whole plot at full height.
    if style == Style::PodiumTower {
        let shell = finished(ctx, style, &mut rng.clone(), extras);
        construction::shaped_site(&mut g, ctx, rng, progress, shell, &podium::shafts(ctx));
        return g;
    }
    construction::construction_site_by(&mut g, ctx, rng, progress, extras);
    age_paint(&mut g, ctx, None);
    if weathered(style, ctx.tier, ctx.wear) {
        g.weather();
    }
    g
}

/// A finished building: its style, a rooftop deck, the owner's brand, and
/// the weathered materials if it is cheap or decaying.
fn finished(ctx: &Ctx, style: Style, rng: &mut nd_sim::SimRng, extras: &Extras) -> Geometry {
    let mut g = Geometry::with_live_trees(extras.live_trees);
    g.live_parked = extras.live_parked;
    (style.def().draw)(&mut g, ctx, rng, extras);
    // [w1-render] A landmark's neon follows the day like the signs.
    if style.is_attraction() {
        parts::mark_glow(&mut g, 0, NEON_MARK);
    }
    if extras.rooftop_pad && style.pad_capable() && g.pads.is_empty() {
        air::rooftop_deck(&mut g, ctx);
    }
    // [megacorp] The owner's brand: rooftop signs, banners, the HQ crown.
    // [K19] Not on a public beach: a campus that annexed one as its
    // "plaza" laid a lawn quad over the sand, the towels under it.
    // [megablocks] An arcology wears its corp's logo on its own crown.
    if let Some(m) = extras.brand.as_ref().filter(|_| style != Style::Beach && style != Style::MegaBlock) {
        brand::decorate(&mut g, ctx, m);
    }
    // [tenants] A sign over each shop on the ground floor ([malls] a mall
    // style hangs its own).
    if !extras.units.is_empty() && style == Style::FerryTerminal {
        // [r25-viewdeck] A ferry terminal's let units are the cafe and the
        // kiosk bays of its hall's shop row.
        if let Some((front, bays)) = waterworks::ferry_hall(ctx).and_then(|h| waterworks::ferry_shop_bays(&h)) {
            let slots: Vec<(usize, f32, f32)> = extras.units.iter().enumerate().filter(|(_, u)| u.shopfront).zip(bays[1..].iter()).map(|((i, _), &(t, w))| (i, t, (w * 0.85).min(7.0))).collect();
            shopfronts::draw_signs(&mut g, ctx, &front, &slots, extras.units, extras.shop_marks, ctx.seed, 0.35);
        }
    } else if !extras.units.is_empty() && !style.is_mall() && style != Style::MegaBlock {
        shopfronts::draw(&mut g, ctx, extras.units, extras.shop_marks, ctx.seed);
    }
    // [r11-lot-memory] Old signs painted over, a door bricked up.
    if !extras.ghost_signs.is_empty() && !style.is_mall() && style != Style::MegaBlock {
        ghost_signs::draw(&mut g, ctx, extras.ghost_signs, extras.units);
    }
    // [r20-arch] Base courses where walls meet the ground, corner beads and
    // quoins (found from the finished mesh, so every style has them).
    footing::dress(&mut g, ctx, style);
    // [r25-dense] Split flats and rooftop storeys (from the same walls).
    denser::dress(&mut g, ctx, style);
    // [r43-color] Doors, crates, awnings and shutters as weathered as they are.
    age_paint(&mut g, ctx, extras.look);
    // [r42-look] Its own coat, over everything the style and the passes drew.
    if let Some(coat) = &extras.coat {
        let grime = crate::weathering::building_grime(ctx.tier, 1.0 - ctx.wear, extras.age_days, ctx.land_use, Some(style));
        coat::apply(&mut g, coat, grime);
    }
    if weathered(style, ctx.tier, ctx.wear) {
        g.weather();
    }
    g
}

/// Whether a building of `style` is drawn with the weathered materials:
/// everything cheap (low land value builds low tier), and anything left to
/// decay. [r46-estates] An estate is cheap and new: the plaster comes off its
/// walls when nobody looks after it, not on the day it is finished.
/// [capsule] The dome district is spotless whatever its tier or age.
pub fn weathered(style: Style, tier: Tier, wear: f32) -> bool {
    match tier {
        _ if Style::CAPSULE.contains(&style) => false,
        Tier::Low => wear > 0.45 || !Style::ESTATES.contains(&style),
        Tier::Mid => wear > 0.45,
        Tier::High => wear > 0.7,
    }
}

/// A stand-in track along the back of a lot, for previews and tests of the
/// station and yard styles when no railway is near.
fn back_edge_link(lot: &Lot, kind: RailFacility) -> RailLink {
    let a = lot.corners[3];
    let b = lot.corners[2];
    let d = (b - a).normalize_or_zero();
    let back = (a + b) * 0.5 + lot.front_dir * -4.0;
    let half = (a.distance(b) * 0.45).min(40.0);
    // `perp(along) * side` is the direction from the track to the building:
    // here, from behind the lot towards the road.
    let side = if Vec2::new(-d.y, d.x).dot(lot.front_dir) >= 0.0 { 1.0 } else { -1.0 };
    RailLink { kind, segment: nd_sim::SegmentId(0), platform: [back - d * half, back + d * half], side, rail_connected: true, road_connected: true, walk_connected: true, double: false, far_platform: false, loading: None, island_ease: [0.0; 2] }
}

#[cfg(test)]
mod capsule_tests;
#[cfg(test)]
mod garden_tests;
#[cfg(test)]
mod house_kit_tests;

#[cfg(test)]
mod brick_tests;
#[cfg(test)]
mod empire_tests;
#[cfg(test)]
mod island_site_tests;

#[cfg(test)]
mod lantern_tests;

#[cfg(test)]
mod harbour_tests;

#[cfg(test)]
mod oldstone_tests;

#[cfg(test)]
mod solarpunk_tests;

#[cfg(test)]
mod glasscampus_tests;

#[cfg(test)]
mod patchwork_tests;

#[cfg(test)]
mod skyline_tests;

#[cfg(test)]
mod hk_tests;

#[cfg(test)]
pub(crate) mod coplanar_tests;

#[cfg(test)]
pub(crate) mod sweep_tests;

#[cfg(test)]
mod storeys_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod industry_tests;

#[cfg(test)]
mod civic_tests;
mod civic_kit;
