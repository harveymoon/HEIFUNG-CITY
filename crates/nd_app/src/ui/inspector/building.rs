//! The inspector on a building: its header, figures, people, money and
//! services, and the dirty-industry lines.

use super::*;

/// [r27-panes] A selected building in the side pane's one design
/// (`ui/card.rs`): the header (its name, what it is as coloured chips, what
/// it is doing now in one line, the alarms), the actions (`act`: Follow,
/// Zoom to, Flag; Bulldoze and Rush where they apply), the key facts as a
/// grid of words, then the sections the player opens, each remembered per
/// card: Construction (a site or a demolition), the shopping centre or
/// joined site, Business, Units, What it does (service, plant, transit,
/// park, parking), People, Money, Pollution, Place and land, History.
pub(super) fn building(ui: &mut egui::Ui, sim: &mut Sim, selection: &mut Selection, assets: &GameAssets, id: nd_sim::BuildingId, act: &mut dyn FnMut(&mut egui::Ui, &Sim)) {
    use crate::ui::card;
    // [free-placement] A bulldoze confirmed last frame: it goes, and its
    // ground back to the zoning plan.
    // [fix/review-app] Keyed by the city too: a loaded city reuses ids, and
    // its building must not come up already armed.
    let bulldoze = egui::Id::new(("inspector_bulldoze", sim.generation, id));
    if ui.ctx().data_mut(|d| d.remove_temp::<bool>(bulldoze.with("go"))).unwrap_or(false) {
        match sim.world.bulldoze_building(id) {
            Ok(_) => {
                *selection = Selection::None;
                return;
            }
            // Say why, beside the button (the armed state is already gone).
            Err(e) => {
                ui.ctx().data_mut(|d| d.insert_temp(bulldoze.with("err"), e.to_string()));
            }
        }
    }
    // [r19-civic] A rush clicked last frame: the site opens now.
    let rush_id = egui::Id::new(("inspector_rush", sim.generation, id));
    if ui.ctx().data_mut(|d| d.remove_temp::<bool>(rush_id)).unwrap_or(false) {
        let _ = sim.world.rush_civic_site(id);
    }
    // [r46-estates] What the player asked for on an estate's section.
    super::housing::answer(ui, sim, id);
    // [r46-boats] The look picked for a dock's boats.
    crate::ui::ferry::answer(ui, sim, id);
    // [r34-offroad] The military base's Upgrade, clicked last frame.
    let up = super::military::upgrade_key(sim.generation, id);
    if ui.ctx().data_mut(|d| d.remove_temp::<bool>(up)).unwrap_or(false) {
        let msg = match sim.world.upgrade_military_base() {
            Ok(m) => format!("{m}."),
            Err(e) => format!("Not upgraded: {e}."),
        };
        ui.ctx().data_mut(|d| d.insert_temp(up.with("msg"), msg));
    }
    let w = &sim.world;
    let b = &w.buildings[id];
    // ── Header ──
    // [plant-groups] A member of a Sunfield or Wind Park shows the park.
    let group = w.plant_group_of(id);
    match &group {
        Some(g) => {
            card::title(ui, &g.name);
            card::note(ui, &format!("{} lots run as one; this one is {}", g.members.len(), b.name));
        }
        None => card::title(ui, &b.name),
    }
    // [tenants] [r25-quickfix] PT31-18: a tenant says first which building
    // it is in (a click on the map picks the host, so this card is reached
    // from the host's Units list or a search).
    if let Some(host) = b.unit_of.filter(|h| w.buildings.contains_key(*h)) {
        let h = &w.buildings[host];
        let place = h.units.iter().filter(|u| u.occupant == nd_sim::Occupant::Tenant(id)).map(|u| u.place()).collect::<Vec<_>>().join(", ");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(egui::RichText::new(if place.is_empty() { "In".to_string() } else { format!("Rents {place} in") }).color(IVORY));
            if ui.link(egui::RichText::new(&h.name).color(GOLD).strong()).on_hover_text("Open the building it is in").clicked() {
                *selection = Selection::Building(host);
            }
        });
    }
    // [free-placement] A city building reads Civic (its ground is out of the zoning).
    let shown = w.shown_use(id);
    let zone_col = crate::ui::theme::rgb_f(crate::map_layers::zone_hue(shown));
    let style = nd_procgen::building_style(w, id, &assets.rules, Some(&sim.styles));
    card::chips(ui, |ui| {
        tag(ui, shown.label(), zone_col);
        if let Some(bz) = &b.business() {
            tag(ui, &capitalise(bz.kind.label()), GOLD);
            if let Some(ind) = bz.kind.industry() {
                tag(ui, ind.label(), egui::Color32::from_gray(150));
            }
        } else if let Some(s) = b.service {
            tag(ui, &capitalise(s.kind.label()), crate::ui::theme::SERVICE_BLUE);
        } else if let Some(k) = b.plant {
            tag(ui, &capitalise(k.label()), crate::ui::detail::plant_color(k));
        } else if b.military {
            // [r34-offroad] Its own kind, no tier (the forces built it).
            tag(ui, "Military base", egui::Color32::from_rgb(150, 160, 110));
        } else if b.depot {
            tag(ui, "Bus depot", GOLD);
        } else if b.homes > 0 {
            tag(ui, "Homes", egui::Color32::from_gray(170));
        }
        // [attractions] A landmark comes in one size: no tier to show.
        if !b.service.is_some_and(|s| s.kind.is_landmark()) && !b.military {
            tag(ui, &format!("{} tier", b.tier.label()), egui::Color32::from_gray(130));
        }
        if let Some(d) = w.district_of_lot(b.lot) {
            tag(ui, &d.name, egui::Color32::from_rgb(200, 140, 230));
        }
    });
    // What it is doing now, in one line.
    let (now, now_col) = building_status(w, id, b);
    card::status(ui, &now, now_col);
    // Alarms, before anything else.
    // [pt-walk] Cut off from the rest of the city on foot or by road.
    for line in w.lot_link_warnings(b.lot) {
        ui.horizontal_wrapped(|ui| {
            card::alert(ui, &line, egui::Color32::from_rgb(255, 130, 80));
            // [walk-networks] Which places it is joined to on foot.
            if line.contains("pedestrian") {
                crate::map_layers::walk_networks_button(ui);
            }
        });
    }
    if b.is_derelict() {
        // [r15-polish] Worn past use, not empty (F11): those living or
        // working here stay. [r45-homes] What keeps it so, from the sim.
        let why = w.upkeep_note(id).map(|n| format!(": {n}")).unwrap_or_default();
        let more = if b.homes > 0 {
            "Worn past use (condition under 30%). An owner repairs homes out of their rents: more homes let, or better land, and it is mended a little every day. People still move in, because it is cheap."
        } else {
            "Worn past use (condition under 30%). It takes no customers and no new business opens here until it is repaired or rebuilt."
        };
        card::alert(ui, &format!("Dilapidated{why}"), WARN).on_hover_text(more);
    }
    if b.plant.is_none() && b.powered < nd_sim::world::power_map::FULL_SHARE && b.construction.is_none() {
        card::alert(ui, &format!("Underpowered: {:.0}% of {:.1} MW, {} dark hours today", b.powered * 100.0, nd_sim::power::demand_mw(b), b.unpowered_hours_today), WARN);
    }
    // [r25-keep] (PT30-13) Standing on ground since zoned for another use.
    if let Some(note) = w.rezoned_note(id).filter(|_| b.demolition.is_none()) {
        card::alert(ui, &capitalise(&note), crate::ui::theme::AMBER).on_hover_text("The zoning changed under this building. It stays as it is; when it is sold to a developer, abandoned, burned down or bulldozed, the lot takes the new zone and what that zone wants is built.");
    }
    // [r25-tall] (Harvey flag 10) The land market pressing on it, or sold.
    // [r25-dense] Worked out once a game hour, not every frame (it looks
    // for the towers over the whole city).
    let note_key = egui::Id::new(("inspector_redev_note", sim.generation, id));
    let hour = w.clock.tick / 60;
    let redev = match ui.ctx().data(|d| d.get_temp::<(u64, Option<String>)>(note_key)) {
        Some((h, n)) if h == hour => n,
        _ => {
            let n = w.redev_note(id);
            ui.ctx().data_mut(|d| d.insert_temp(note_key, (hour, n.clone())));
            n
        }
    };
    if let Some(note) = redev {
        card::alert(ui, &capitalise(&note), crate::ui::theme::AMBER).on_hover_text("A building on land worth far more than it (a cheap block on dear land, a low-rise beside a tower, a use the zoning no longer allows) gets developers' offers: a few such buildings in a hundred are sold and rebuilt each year (a game year is 4 days). Tenants get notice first. The city's own buildings, parks, historic districts and towers are never sold this way.");
    }
    // [events] A rave on tonight (or the scene round an old warehouse).
    crate::ui::nights::rave_line(ui, w, id);
    // ── Actions ──
    card::actions(ui, |ui| {
        act(ui, sim);
        // [free-placement] The city's own: its ground is out of the zoning,
        // and the player may bulldoze it (a second click confirms).
        if w.is_city_building(id) && b.rail.is_none() && b.port.is_none() {
            let armed = ui.ctx().data(|d| d.get_temp::<bool>(bulldoze)).unwrap_or(false);
            if !armed {
                if ui.button("Bulldoze").on_hover_text("City ground, out of the zoning: pull it down; its ground goes back to whatever the zoning plan has there").clicked() {
                    ui.ctx().data_mut(|d| d.insert_temp(bulldoze, true));
                }
            } else {
                if ui.button(egui::RichText::new("Confirm bulldoze").color(WARN)).clicked() {
                    ui.ctx().data_mut(|d| {
                        d.remove::<bool>(bulldoze);
                        d.insert_temp(bulldoze.with("go"), true);
                    });
                }
                if ui.button("Cancel").clicked() {
                    ui.ctx().data_mut(|d| d.remove::<bool>(bulldoze));
                }
            }
        }
        // [r19-civic] One of the city's own: a rush opens it now for a
        // share of its price.
        if b.construction.as_ref().is_some_and(|c| c.civic.is_some()) && b.demolition.is_none() {
            if let Some(price) = w.rush_price(id) {
                let afford = w.economy.treasury >= price;
                if ui.add_enabled(afford, egui::Button::new(format!("Rush: open now for {price:.0}"))).on_hover_text("Double shifts and materials by courier: the site opens at once, paid from the treasury.").clicked() {
                    ui.ctx().data_mut(|d| d.insert_temp(rush_id, true));
                }
            }
        }
    });
    if let Some(err) = ui.ctx().data(|d| d.get_temp::<String>(bulldoze.with("err"))) {
        ui.label(egui::RichText::new(format!("Not bulldozed: {err}")).small().color(WARN));
    }
    // [feat/pt-ux] What it is and what it does for the city.
    if let Some((what, gives)) = super::about::about(w, id) {
        egui::Frame::new().fill(egui::Color32::from_rgba_unmultiplied(40, 34, 20, 140)).corner_radius(4.0).inner_margin(egui::Margin::symmetric(8, 5)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(egui::RichText::new(what).color(IVORY)).wrap());
            ui.add(egui::Label::new(egui::RichText::new(gives).small().color(card::SOFT)).wrap());
        });
    }
    // ── Key facts ──
    // [r34-offroad] The base is drawn by its own layout, not a style.
    let style = style.filter(|_| !b.military);
    card::facts(ui, "building", building_facts(b, w.upkeep_note(id), style.map(|s| s.label()), style.and_then(|s| nd_procgen::drawn_storeys(s, b.floors))));
    ui.separator();

    // ── Sections ──
    let mut pick: Option<Selection> = None;
    // [r46-estates] A block of a housing estate: the whole estate.
    if let Some(b) = super::housing::section(ui, w, sim.generation, id) {
        *selection = Selection::Building(b);
        return;
    }
    // [pt-growth] A demolition or a building site: how far, when, why.
    let next = w.site_plan(id).and_then(|p| p.next);
    if b.demolition.is_some() || b.construction.is_some() {
        let title = if b.demolition.is_some() { "Demolition" } else { "Construction" };
        let pct = b.demolition.as_ref().map(|d| d.progress).or(b.construction.as_ref().map(|c| c.progress)).unwrap_or(0.0);
        card::section(ui, "building", "construction", title, &format!("{:.0}%", pct * 100.0), true, |ui| {
            if let Some(y) = construction_lines(ui, w, id, b, next.as_ref()) {
                pick = Some(Selection::Building(y));
            }
        });
    }
    if let Some(s) = pick.take() {
        *selection = s;
        return;
    }
    // [p2-look] A mall's shops, anchors, food court, owner, car park and
    // reach; a site grown over the plots next door.
    // [megablocks] An arcology: its stage, or what is inside and its tallies.
    if let Some(t) = super::site::megablock_section(ui, w, id) {
        *selection = Selection::Building(t);
        return;
    }
    if let Some(t) = super::site::mall_section(ui, w, id) {
        *selection = Selection::Building(t);
        return;
    }
    super::site::joined_site_section(ui, w, id);

    // ── The business ──
    if let Some(bz) = &b.business() {
        // [r15-lots] (F10) A site's business is not open yet, and the
        // people on its payroll are the building crew, not its staff.
        let site = b.construction.is_some();
        let state = if site { "opens when built" } else if bz.closed { "closed" } else { "open" };
        card::section(ui, "building", "business", "Business", &format!("{}  ·  {state}", capitalise(bz.kind.label())), true, |ui| {
            // [economy] why it is here and how it is doing
            crate::ui::pressure::business_story(ui, w, id);
            cashflow(ui, &bz.books, (bz.revenue_today, bz.spend_today));
            // [relocate] A business that lost its old building to a buyout.
            if let Some(from) = &bz.moved_from {
                ui.label(egui::RichText::new(format!("moved from {from}")).small().color(GOLD));
            }
            // [r14-builders] A builder's jobs and yard; a merchant's counter.
            match bz.kind {
                nd_sim::BusinessKind::Contractor => {
                    if let Some(s) = builders::contractor(ui, w, id) {
                        pick = Some(Selection::Building(s));
                    }
                }
                nd_sim::BusinessKind::BuildersMerchant => builders::merchant(ui, w, id),
                _ => {}
            }
            let recipe = bz.kind.recipe();
            if !recipe.inputs.is_empty() || !recipe.outputs.is_empty() {
                card::sub(ui, &format!("STOCK  ·  {} deals so far", bz.deals));
                for (r, _) in recipe.inputs {
                    card::note(ui, &format!("needs {}: {:.0} in stock (target {:.0})", r.label(), bz.stock_of(*r), bz.target_input(*r, b.jobs)));
                }
                for (r, _) in recipe.outputs {
                    card::note(ui, &format!("sells {}: {:.0} in stock at {:.1}", nd_sim::catalogue::sold_as(bz.kind, *r), bz.stock_of(*r), bz.sell_price(*r, b.jobs)));
                }
            }
        });
        if let Some(s) = pick.take() {
            *selection = s;
            return;
        }
    }

    // ── [tenants] A building's units ──
    // [p2-look] A mall's units are in its own section above.
    if !b.units.is_empty() && !b.plot.form.is_some_and(|f| f.is_mall()) {
        let vacant = b.vacant_units();
        // A tower's dozens of floors fold away; a few units show.
        card::section(ui, "building", "units", "Units", &format!("{} let, {} to let", b.units.len() - vacant, vacant), b.units.len() <= 6, |ui| {
            egui::Grid::new(("inspector_units", id)).num_columns(4).spacing([8.0, 2.0]).show(ui, |ui| {
                for u in &b.units {
                    ui.label(egui::RichText::new(format!("{}{}", if u.shopfront { "shop · " } else { "" }, u.place())).small());
                    ui.label(egui::RichText::new(format!("{:.0} m²", u.area)).small().weak());
                    ui.label(egui::RichText::new(format!("{} job{}", u.jobs, crate::ui::fmt::s(u.jobs))).small().weak());
                    match u.occupant {
                        nd_sim::Occupant::Vacant => {
                            let days = w.clock.tick.saturating_sub(u.vacant_since) / 1440;
                            ui.label(egui::RichText::new(format!("to let, {days} day{}", crate::ui::fmt::s(days))).small().color(WARN));
                        }
                        nd_sim::Occupant::Main => {
                            ui.label(egui::RichText::new(b.business().map_or("its own", |z| z.kind.label())).small().color(GOLD));
                        }
                        nd_sim::Occupant::Tenant(t) => match w.buildings.get(t) {
                            Some(tb) => {
                                let shut = tb.business().is_some_and(|z| z.closed);
                                let text = format!("{} ({}){}", tb.name, tb.business().map_or("", |z| z.kind.label()), if shut { ", shut" } else { "" });
                                if ui.link(egui::RichText::new(text).small()).clicked() {
                                    pick = Some(Selection::Building(t));
                                }
                            }
                            None => {
                                ui.label(egui::RichText::new("?").small());
                            }
                        },
                    }
                    ui.end_row();
                }
            });
        });
        if let Some(s) = pick.take() {
            *selection = s;
            return;
        }
    }

    // ── What the place does, where it applies ──
    let park = w.lots.get(b.lot).and_then(|l| l.park.as_ref());
    let racks = w.bike_racks_of(id);
    // [r34-wild] A campground, or a park building of a National Park.
    let camp = w.campground_report(id);
    let national = w.national_park_report(id);
    let does = camp.is_some() || national.is_some() || b.service.is_some() || b.plant.is_some() || b.battery.is_some() || b.airport.is_some() || b.military || b.rail.is_some() || b.metro || b.depot || park.is_some() || b.parking_capacity > 0 || !racks.is_empty() || w.access_problem(id).is_some() || w.access_note(id).is_some() || w.fleet(id).is_some() || crate::ferry_select::is_route_dock(w, id) || w.cable.stations.values().any(|s| s.building == Some(id));
    if does {
        let what = b.service.map(|s| capitalise(s.kind.label())).or(b.plant.map(|k| capitalise(k.label()))).unwrap_or_default();
        card::section(ui, "building", "does", "What it does", &what, true, |ui| {
            service_and_transit(ui, w, sim.generation, id, b);
            // [r34-wild] Pitches, guests tonight, takings; the campfire ban.
            if let Some(r) = &camp {
                card::sub(ui, "CAMPGROUND");
                card::line(ui, &format!("Pitches {} taken, {} free of {} ({} camper pads)", r.taken, r.free, r.pitches, r.camper_pitches));
                card::line(ui, &format!("Guests tonight: {} locals, {} visitors  ·  last night {}", r.locals_tonight, r.tourists_tonight, r.guests_last_night));
                card::line(ui, &format!("Takings ${:.0} today, ${:.0} yesterday, ${:.0} in all  ·  ${:.0} a pitch a night", r.takings_today, r.takings_yesterday, r.takings_total, r.night_fee));
                card::note(ui, &if r.campfire_ban { format!("Campfires BANNED today: fire risk {:.0}% (hot, dry, windy)", r.fire_risk * 100.0) } else { format!("Campfires allowed  ·  fire risk {:.0}%  ·  {} burning now", r.fire_risk * 100.0, r.campfires_now) });
            }
            if let Some(r) = &national {
                card::sub(ui, "NATIONAL PARK");
                card::line(ui, &format!("{}: {:.1} ha, scenery {:.0}%, draws visitors like a {:.0}-point sight", r.name, r.area_ha, r.scenery * 100.0, r.pull));
                card::line(ui, &format!("Rangers {} of {}  ·  {} lookouts  ·  {} cabins ({} guests)  ·  {} campgrounds", r.rangers, r.rangers_wanted, r.lookouts, r.cabins, r.cabin_guests, r.campgrounds));
                card::line(ui, &format!("Visitors {} today ({} from out of town), {} yesterday  ·  fees ${:.0} today, ${:.0} in all", r.visitors_today, r.tourists_today, r.visitors_yesterday, r.fees_today, r.fees_total));
                card::note(ui, &format!("Protected land: only campgrounds go on it, only two-lane park roads and trails cross it  ·  ${:.0} entry, ${:.0} a cabin night (${:.2} a bed){}", r.entry_fee, r.cabin_fee, r.cabin_fee * 0.5, if r.fires_burning > 0 { "  ·  A BRUSH FIRE IS BURNING" } else if r.campfire_ban { "  ·  campfire ban today" } else { "" }));
            }
            if b.military {
                super::military::military_section(ui, w, id, sim.generation);
            }
            if let Some(park) = park {
                card::sub(ui, "PARK");
                // [r8-parks] The whole park's: what it holds over all its lots.
                let (features, bays) = w.park_contents(b.lot);
                let here: Vec<&str> = park.features.iter().map(|f| f.kind.label()).collect();
                card::line(ui, &format!("A {}-lot park of {:.0} m²{}{}", park.cluster_lots, park.cluster_area, if features.is_empty() { String::new() } else { format!(": {}", features.join(", ")) }, if bays > 0 { format!("; a car park of {bays} spaces") } else { String::new() }));
                card::note(ui, &format!("This lot: {} benches, {} paths, {} ways in{}", park.benches.len(), park.paths.len(), park.entrances.len(), if here.is_empty() { String::new() } else { format!(", {}", here.join(", ")) }));
                let lot_building = w.lots.get(b.lot).and_then(|l| l.building);
                let sitting = w.citizens.values().filter(|c| matches!(c.activity, nd_sim::Activity::Sitting { park: p, .. } if Some(p) == lot_building)).count();
                // [benches] Seats held (sitting or on the way) out of all of them.
                let (seats, held) = w.seats_in(b.lot);
                if sitting > 0 || held > 0 {
                    card::line(ui, &format!("{sitting} sitting on the benches  ·  {held} of {seats} seats taken{}", if seats > 0 && held >= seats { "  ·  FULL" } else { "" }));
                }
            }
            if b.parking_capacity > 0 {
                card::line(ui, &format!("Parking {}/{} spaces{}", b.parking_used, b.parking_capacity, if b.is_parking() { format!("  ·  {:.1} per visit", b.parking_price) } else { "  ·  for residents and workers".to_string() }));
            }
            // [bike-parking] Its racks (own, loops out front, station racks, a bike park).
            if !racks.is_empty() {
                let (used, cap) = racks.iter().fold((0u32, 0u32), |(u, c), r| (u + r.used as u32, c + r.capacity as u32));
                let kinds: Vec<&str> = racks.iter().map(|r| r.kind.label()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
                card::line(ui, &format!("Bikes {used}/{cap} at the {}{}", kinds.join(", "), if used >= cap { "  ·  FULL" } else { "" }));
            }
        });
    }

    // ── People ──
    let inside: Vec<nd_sim::CitizenId> = w.citizens.iter().filter(|(_, c)| c.inside == Some(id)).map(|(cid, _)| cid).collect();
    if !b.residents.is_empty() || !b.workers.is_empty() || !inside.is_empty() || b.jobs > 0 {
        let mut bits = Vec::new();
        if !b.residents.is_empty() {
            bits.push(format!("{} live here", b.residents.len()));
        }
        if !b.workers.is_empty() {
            bits.push(format!("{} work here", b.workers.len()));
        }
        if !inside.is_empty() {
            bits.push(format!("{} in now", inside.len()));
        }
        let mut sel = *selection;
        card::section(ui, "building", "people", "People", &bits.join(", "), false, |ui| {
            // [r19-staff] Staff by role, and loads waiting for a driver.
            super::staff::staff_section(ui, w, id, &mut sel);
            let groups: [(&str, &[nd_sim::CitizenId]); 3] = [("LIVE HERE", &b.residents), ("WORK HERE", &b.workers), ("IN THE BUILDING NOW", &inside)];
            for (title, ids) in groups {
                if ids.is_empty() {
                    continue;
                }
                card::sub(ui, &format!("{title}  ·  {}", ids.len()));
                crate::ui::portrait::grid(ui, w, ids, 18, &mut sel);
            }
            // [r12-yards] What the households put out front and in the
            // yard, each a link to whose it is.
            if b.homes > 0 && !b.households.is_empty() {
                let laundry = nd_sim::yards::laundry_out(&w.weather, w.clock.hour());
                let ctx = nd_sim::yards::home_ctx(w, id, &nd_sim::yards::beaches(w));
                let wishes = nd_sim::yards::home_wishes(w, id, laundry, ctx);
                if !wishes.is_empty() {
                    let block = nd_sim::yards::is_block(b.homes, b.floors);
                    card::sub(ui, if block { "AT THE WINDOWS AND THE DOOR" } else { "OUT FRONT AND IN THE YARD" });
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for wish in wishes.iter().take(24) {
                            if ui.link(egui::RichText::new(nd_sim::yards::line(w, wish)).small()).on_hover_text("Select them").clicked() {
                                sel = Selection::Citizen(wish.owner);
                            }
                        }
                    });
                    if wishes.len() > 24 {
                        hint(ui, &format!("and {} more", wishes.len() - 24));
                    }
                }
            }
        });
        if sel != *selection {
            *selection = sel;
            return;
        }
    }

    // [r42-density] How full it runs its floors.
    if let Some(z) = b.business().filter(|_| b.jobs > 0 && b.operating()) {
        let (area, room) = (w.business_area(id), w.posts_room(id));
        if nd_sim::posts::real_m2(z.kind).is_some() && area > 0.0 {
            let more = if room > 0 { format!("; room for {room} more as it does well and people want the work") } else { String::new() };
            ui.label(egui::RichText::new(format!("{:.0} m² of floor, a post every {:.0} m²{more}", area, area / b.jobs as f32)).small());
        }
    }

    // ── Money: its rent and its account ──
    if let Some(bz) = &b.business() {
        card::section(ui, "building", "money", "Money", &format!("{} cash", fmt::dollars(bz.money as f64)), false, |ui| {
            // [ledger] Its rent and its account.
            if bz.rent_day > 0.0 {
                card::line(ui, &format!("Rent {:.0} a day for {:.0} m² to {}", bz.rent_day, w.business_area(id), crate::remote::ledger::account_name(w, w.landlord_of(w.host_of(id)))));
            }
            crate::ui::ledger::account_section(ui, w, nd_sim::bank::Account::Business(id), "account");
        });
    }

    // [dirty-industry] Dirty itself, dirty neighbours, poisoned ground.
    let dirty = w.dirty.iter().any(|s| s.building == id) || !w.unhappy_neighbours(id).is_empty() || w.lots.get(b.lot).is_some_and(|l| w.contamination.over(l.center, &l.polygon) >= 0.02);
    if dirty {
        if let Some(Some(src)) = card::section(ui, "building", "pollution", "Pollution", "dirty industry, neighbours, ground", true, |ui| dirt_lines(ui, w, id)) {
            *selection = Selection::Building(src);
            return;
        }
    }

    // ── Place and land: what it is like, the owner, the lot's figures ──
    let mut sel = *selection;
    // [r33-fixes] (r32 review (f)) Whether it is for sale shows on the
    // folded header too.
    let place_note = if b.is_special() || b.land_use == nd_sim::LandUse::Park { crate::ui::estate::owner_text(w, id) } else { format!("{} · {}", crate::ui::estate::owner_text(w, id), crate::ui::estate::sale_text(w, id)) };
    card::section(ui, "building", "place", "Place and land", &place_note, false, |ui| {
        // [supertall] height, rank, and a league tower's record
        crate::ui::skyline::building_section(ui, w, id, &mut sel, &sim.building_tops, &assets.rules);
        crate::ui::places::building_place(ui, w, id);
        // [land] owner, price, plots and the owner's other properties
        crate::ui::estate::building_section(ui, w, id, &mut sel);
        // [r25-dense] (Harvey's answer 4) Split flats and rooftop storeys.
        if b.split > 0 && b.land_use == nd_sim::LandUse::Residential {
            let was = nd_sim::buildings::split_homes(b.tier, 0);
            ui.label(format!("Split flats: {} per floor (was {was})", b.homes_per_floor())).on_hover_text("Its landlord divided the flats smaller while cheap homes were short: more, smaller homes on the same floors, each cheaper (x0.8, x0.6), dearer a square metre. Joined again, slowly, when the shortage is over and the homes stand free.");
        }
        if b.rooftop > 0 {
            ui.label(format!("Rooftop storeys: {} added on the roof", b.rooftop)).on_hover_text("A full cheap block on a crowded block grows a storey or two on its roof where the height limit allows: the cheapest new homes after splitting flats.");
        }
        if let Some(d) = w.lot_block(b.lot).filter(|_| b.land_use == nd_sim::LandUse::Residential) {
            ui.label(format!("Block: {:.0} people a hectare, {:.0}% cheap homes{}", d.per_ha, d.low_share * 100.0, if d.dense_poor_full() { ", full: stays cheap" } else { "" })).on_hover_text("Who lives on this 64 m block, counted at midnight (the Density map layer). A dense block full of cheap homes stays cheap whatever the land is worth: its flats are split and storeys added before anything is rebuilt, and a rebuild keeps at least as many homes.");
        }
        card::sub(ui, "THE LOT");
        card::note(ui, &format!("land value {:.2}  ·  rent {:.0}/day  ·  wage {:.0}/day  ·  condition {:.0}%", b.land_value, b.rent, b.wage(), b.condition * 100.0));
        card::note(ui, &format!("visitors {}  ·  power {:.1} MW ({:.0}% served)", b.visitors, nd_sim::power::demand_mw(b), b.powered * 100.0));
        if let Some(lot) = w.lots.get(b.lot) {
            card::note(ui, &format!("foot traffic today {}  ·  this hour {}{}", lot.footfall_today, lot.footfall_hour, if lot.car_access() { "" } else { "  ·  on a footpath: cars stop at the street, residents park nearby" }));
        }
    });
    if sel != *selection {
        *selection = sel;
        return;
    }

    // ── History: what stood on the lot before ──
    // [r11-lot-memory] What stood on the lot before, and the trades that
    // changed in what stands.
    let history = w.lot_history(b.lot);
    if !history.is_empty() {
        card::section(ui, "building", "history", "History", &format!("{} before this", history.len()), false, |ui| {
            for t in history {
                card::note(ui, &t.line());
            }
        });
    }
}

/// [r27-panes] What a building is doing now, in one line: on fire, coming
/// down, going up, open or shut and how staffed, how full its homes are.
fn building_status(w: &nd_sim::World, id: nd_sim::BuildingId, b: &nd_sim::Building) -> (String, Option<egui::Color32>) {
    if w.services.is_burning(id) {
        return ("On fire".into(), Some(egui::Color32::from_rgb(255, 110, 60)));
    }
    if let Some(d) = &b.demolition {
        return (format!("Being demolished: {:.0}%", d.progress * 100.0), Some(egui::Color32::from_rgb(230, 140, 100)));
    }
    if let Some(c) = &b.construction {
        let why = if c.held {
            // [r46-estates] An estate's block before its phase, or out of money.
            return (match w.housing_holdup(id).0 {
                "phase" => "A building site that waits for its phase".into(),
                _ => format!("Work stopped at {:.0}%", c.progress * 100.0),
            }, Some(WARN));
        } else if c.blocked.is_some() { ", on hold" } else if c.waiting_for_materials() { ", waiting for materials" } else { "" };
        return (format!("Under construction: {:.0}%{why}", c.progress * 100.0), Some(GOLD));
    }
    if let Some(bz) = &b.business() {
        if bz.closed {
            return ("Closed".into(), Some(WARN));
        }
        // The staff and the takings are in the facts just under.
        return (if b.workers.len() * 2 < b.jobs as usize { "Open, short of staff".into() } else { "Open".into() }, None);
    }
    if b.homes > 0 {
        let empty = (b.homes as usize).saturating_sub(b.households.len());
        return (if empty == 0 { "Full: every home let".into() } else { format!("{empty} home{} empty", crate::ui::fmt::s(empty)) }, None);
    }
    if b.jobs > 0 {
        return (format!("{} of {} jobs filled", b.workers.len(), b.jobs), None);
    }
    (String::new(), None)
}

/// [r27-panes] A building's key facts in words: homes or the business,
/// staff, the day's takings, what it is (style, floors, when built), its
/// condition (and who keeps it so: `World::upkeep_note`) and its owner.
fn building_facts(b: &nd_sim::Building, upkeep: Option<String>, style: Option<&str>, drawn: Option<u8>) -> Vec<crate::ui::card::Fact> {
    use crate::ui::card::{condition_word, good_col, Fact};
    let mut rows = Vec::new();
    if let Some(bz) = &b.business() {
        // [r19-ui] Dollars, separators, and no "+0" / "-0" on a quiet day.
        let flow = |sign: &str, v: f32| if v.round() == 0.0 { "0".to_string() } else { format!("{sign}{}", fmt::dollars(v as f64)) };
        let site = b.construction.is_some();
        rows.push(Fact::new(if site { "Site crew" } else { "Staff" }, format!("{} of {}  ·  wage {:.0} a day", b.workers.len(), b.jobs, b.wage())));
        rows.push(Fact::col("Today", format!("took {}, spent {}", flow("+", bz.revenue_today), flow("-", bz.spend_today)), if bz.revenue_today >= bz.spend_today { GOOD } else { crate::ui::theme::AMBER }));
        rows.push(Fact::col("Cash", fmt::dollars(bz.money as f64), if bz.money < 0.0 { WARN } else { IVORY }));
    } else if b.homes > 0 {
        rows.push(Fact::new("Homes", format!("{} of {} let  ·  {} residents", b.households.len(), b.homes, b.residents.len())));
        rows.push(Fact::new("Rent", format!("{:.0} a day", b.rent)));
    } else if b.jobs > 0 && b.construction.is_none() {
        rows.push(Fact::new("Jobs", format!("{} of {} filled  ·  wage {:.0} a day", b.workers.len(), b.jobs, b.wage())));
    }
    // [r19-ui] The style only when it says more than the tag above (a
    // police station's style is "police station"); [r19-qa2] a beach or a
    // park has no floors to count.
    let kind = b.service.map(|s| s.kind.label()).or(b.plant.map(|k| k.label()));
    let style = style.filter(|s| !kind.is_some_and(|k| k.eq_ignore_ascii_case(s)));
    let mut built = Vec::new();
    if let Some(s) = style {
        built.push(capitalise(s));
    }
    // [r30-junctions] (PT31-32) The storeys that stand: a style may draw
    // fewer than the sim counts (a garden suburb's house on a plot counted
    // at five floors is two storeys and an attic). The sim's count, which
    // the homes, rent and height cap go by, is in the hover.
    let shown = if b.construction.is_none() && b.demolition.is_none() { drawn.unwrap_or(b.floors) } else { b.floors };
    if shown > 0 {
        built.push(format!("{} floor{}", shown, crate::ui::fmt::s(shown)));
    }
    if b.demolition.is_none() {
        built.push(format!("{} day {}", if b.construction.is_some() { "started" } else { "built" }, fmt::day(b.built_tick)));
    }
    let fact = Fact::new("Building", built.join("  ·  "));
    rows.push(if shown != b.floors { fact.hover(format!("Counted as {} floor{} (its homes, rent and height go by that); its style draws {}", b.floors, crate::ui::fmt::s(b.floors), shown)) } else { fact });
    if b.construction.is_none() && b.demolition.is_none() {
        rows.push(Fact::col("Condition", condition_word(b.condition), good_col(b.condition)).hover(format!("{:.0}%{}", b.condition * 100.0, upkeep.map(|n| format!(": {n}")).unwrap_or_default())));
    }
    rows
}

/// [r27-panes] The Construction (or Demolition) section: the bar, when it
/// is done, what holds it up, how the materials get there, what it will
/// be, the builder and the bill of materials. Returns the builder's yard
/// when clicked.
fn construction_lines(ui: &mut egui::Ui, w: &nd_sim::World, id: nd_sim::BuildingId, b: &nd_sim::Building, next: Option<&nd_sim::world::sites::PlannedBuilding>) -> Option<nd_sim::BuildingId> {
    use crate::ui::card;
    let style_next = |floors: u8, h: f32| size_after(", ", floors, h);
    // [pt-growth] (F25) While the old building comes down the fields
    // already describe its successor: say which is which.
    if let Some(d) = &b.demolition {
        card::note(ui, &format!("Coming down: {} floor{} {} {}", d.floors, crate::ui::fmt::s(d.floors), d.tier.label().to_lowercase(), d.land_use.label().to_lowercase()));
        let ready = w.clock.after_work_hours(d.work_hours_left());
        // [r19-qa3] The bar says only how far.
        ui.add(egui::ProgressBar::new(d.progress).desired_height(18.0).fill(egui::Color32::from_rgb(190, 90, 60)).text(format!("BEING DEMOLISHED {:.0}%", d.progress * 100.0)));
        let then = match next {
            _ if !d.clear_lot => format!("then the new building goes up{}", size_after(": ", b.floors, w.building_height(id))),
            Some(n) if n.joins => format!("then part of {}{}", n.name, size_after(": ", n.floors, n.height_m)),
            Some(n) => format!("then {}{}", n.name, size_after(": ", n.floors, n.height_m)),
            None => "then a vacant lot (nothing planned yet)".to_string(),
        };
        card::line(ui, &format!("Clear about day {} {}  ·  {}", fmt::day(ready), fmt::hhmm(ready), capitalise(d.reason.label())));
        card::line(ui, &capitalise(&then));
        card::note(ui, &format!("Wrecking crew {}/{}  ·  rubble {} of {} loads hauled  ·  crews work 08:00-17:00", b.workers.len(), b.jobs, d.loads, nd_sim::Demolition::loads_for(d.floors)));
        return None;
    }
    let c = b.construction.as_ref()?;
    let (homes, jobs) = b.planned_capacity();
    // [pt-growth] Sites work the working day only: when it should be done.
    let ready = w.clock.after_work_hours(w.site_work_hours_left(id));
    let left = format!("done about day {} {}", fmt::day(ready), fmt::hhmm(ready));
    let status = if c.blocked.is_some() { ", on hold" } else if c.waiting_for_materials() { if c.ordered { ", waiting for materials (truck on its way)" } else { ", waiting for materials" } } else { "" };
    // [r2-traffic] A site no truck can get to says so (K6).
    if let Some(k) = c.blocked {
        card::alert(ui, &format!("{}: the site waits until a road leads here", capitalise(k.text())), egui::Color32::from_rgb(255, 130, 80));
    }
    // [r19-qa2] The bar says only how far; when and why on the line under it.
    ui.add(egui::ProgressBar::new(c.progress).desired_height(18.0).fill(egui::Color32::from_rgb(200, 150, 60)).text(format!("UNDER CONSTRUCTION {:.0}%", c.progress * 100.0)));
    // (A site that stands still has no such day.)
    if !c.held {
        card::line(ui, &format!("{}{status}", capitalise(&left)));
    }
    // [r25-flags] (PT30-6) What it is doing or waiting for, in one line.
    let (holdup, barge_note) = site_lines_cached(w, id);
    if let Some((key, text)) = holdup {
        let col = match key {
            "building" => GOOD,
            "night" => egui::Color32::from_gray(170),
            "access" => egui::Color32::from_rgb(255, 130, 80),
            _ => GOLD,
        };
        ui.add(egui::Label::new(egui::RichText::new(text).strong().color(col)).wrap());
    }
    // [r22-islands] No road at all: by works barge.
    if let Some(n) = barge_note {
        ui.add(egui::Label::new(egui::RichText::new(n).small().color(egui::Color32::from_rgb(120, 220, 245))).wrap());
    }
    // [r19-flagsS] (Harvey FL15) No road to the door: carried up by hand.
    if let Some(k) = w.carried_site(id) {
        let up = if k.climb_m >= 1.0 { format!(", {:.0} m up", k.climb_m) } else { String::new() };
        ui.add(egui::Label::new(egui::RichText::new(format!("No road to the door: the lorries stop on {} and the crew carries everything up the path and steps by hand ({:.0} m{up}). Slower and dearer: the work takes a quarter longer and the labour costs a quarter more.", k.street, k.metres)).small().color(egui::Color32::from_rgb(120, 220, 245))).wrap());
    }
    // [w1] What it will be when it tops out.
    if let Some(n) = next {
        if n.floors > 0 {
            card::line(ui, &format!("Planned: {}{}", n.name, style_next(n.floors, n.height_m)));
        }
    }
    card::note(ui, &format!("{} of {} deliveries in  ·  {:.1} days of work in all  ·  site crew {}/{}  ·  will have {} home{} and {} job{}", c.deliveries, nd_sim::Construction::DELIVERIES, c.days, b.workers.len(), b.jobs, homes, crate::ui::fmt::s(homes), jobs, crate::ui::fmt::s(jobs)));
    // [r19-civic] One of the city's own: it works once it opens (the Rush
    // button is in the actions row).
    if c.civic.is_some() {
        card::note(ui, "The city's own building: no service, power, staff or transit until it opens. Paid for when placed; the builder is paid out of that.");
    }
    // [r14-builders] Who is building it, above the long materials table.
    if let Some(yard) = builders::site_builder(ui, w, id) {
        return Some(yard);
    }
    // [r14-materials] What it is built of, stage by stage, and the pile.
    materials_section(ui, w, id);
    None
}

/// [r31-faraway] (r25-flags review) The site's hold-up line and barge
/// note, worked out once per sim tick and not every frame: a site off the
/// roads asks for a water route search (`barge_refusal`) and the city's
/// supply networks to write them.
fn site_lines_cached(w: &nd_sim::World, id: nd_sim::BuildingId) -> (Option<(&'static str, String)>, Option<String>) {
    type Key = (nd_sim::BuildingId, u64, u64, usize, u64);
    type Lines = (Option<(&'static str, String)>, Option<String>);
    thread_local! {
        static CACHE: std::cell::RefCell<Option<(Key, Lines)>> = const { std::cell::RefCell::new(None) };
    }
    let key: Key = (id, w.clock.tick, w.roads.version(), w.boats.boats.len(), w.buildings.version());
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        match c.as_ref() {
            Some((k, lines)) if *k == key => lines.clone(),
            _ => {
                let lines = (w.site_holdup(id), w.site_barge_note(id));
                *c = Some((key, lines.clone()));
                lines
            }
        }
    })
}

/// [r19-qa3] "<sep>N floors, about H m" for what goes up next; nothing for
/// a thing with no floors (a bike park, a beach, a park: "0 floors, about
/// 0 m" read as a broken number).
fn size_after(sep: &str, floors: u8, height_m: f32) -> String {
    if floors == 0 {
        return String::new();
    }
    format!("{sep}{floors} floor{}, about {height_m:.0} m", crate::ui::fmt::s(floors))
}

/// [attractions] A landmark's card: open now or when, who came, what the
/// door took, how it lifts the land round it and draws tourists, and
/// (the pier, the observatory) its site.
fn attraction_lines(ui: &mut egui::Ui, w: &nd_sim::World, id: nd_sim::BuildingId, b: &nd_sim::Building, k: nd_sim::ServiceKind) {
    section(ui, "ATTRACTION");
    let hour = w.clock.hour() as u8;
    let hours = k.hours();
    let open = b.operating() && hours.contains(hour) && b.workers.len() * 4 >= b.jobs as usize;
    let state = if b.construction.is_some() || b.demolition.is_some() {
        "being built".to_string()
    } else if open {
        format!("open now ({})", crate::ui::help::hours_label(hours))
    } else if !b.operating() {
        "shut".to_string()
    } else if b.workers.len() * 4 < b.jobs as usize {
        format!("shut: {} of {} staff", b.workers.len(), b.jobs)
    } else {
        format!("closed now; open {}", crate::ui::help::hours_label(hours))
    };
    ui.label(format!("{state}  ·  {} visitors in now, {} at once at most  ·  staff {}/{}", b.visitors, k.capacity(nd_sim::Tier::Mid), b.workers.len(), b.jobs));
    let book = w.attractions.book(id);
    let fee = if k.admission() > 0.0 { format!("admission {:.0}", k.admission()) } else { "free to enter".to_string() };
    ui.label(format!("today: {} townsfolk, {} tourists, {:.0} taken  ·  yesterday: {} townsfolk, {} tourists, {:.0} taken  ·  {fee}", book.visits_today, book.tourists_today, book.takings_today, book.visits_yesterday, book.tourists_yesterday, book.takings_yesterday));
    let (r, wt) = k.land_value(nd_sim::Tier::Mid);
    let lift = wt * (0.55 + 0.45 * b.staffing());
    let here = w.lots.get(b.lot).map_or(0.0, |l| w.land_value.at(l.center));
    hint(ui, &format!("Lifts land value up to +{lift:.2} (raw) within {r:.0} m at this staffing; land here reads {here:.2}. Draws {:.0} points of tourist pull ({:.0} now).", k.tourist_pull(), k.tourist_pull() * (0.5 + 0.5 * b.staffing())));
    if let Some(d) = w.attractions.piers.get(&id) {
        hint(ui, &format!("The deck runs {:.0} m out over the sea on piles, {:.0} m wide, with a {:.0} m head for the rides.", d.length(), d.width, d.head));
    }
    if k == nd_sim::ServiceKind::Observatory {
        if let Some(rise) = w.lots.get(b.lot).and_then(|l| w.rise_above_town(l.center)) {
            hint(ui, &format!("Stands {rise:+.0} m from the middle of town."));
        }
    }
}

pub(super) fn service_and_transit(ui: &mut egui::Ui, w: &nd_sim::World, generation: u64, id: nd_sim::BuildingId, b: &nd_sim::Building) {
    // [airport]
    if b.airport.is_some() {
        super::airport::airport_section(ui, w, id);
    }
    if let Some(s) = b.service {
        let units: Vec<&nd_sim::Unit> = w.services.units.values().filter(|u| u.station == id).collect();
        let mut line = format!("{}  ·  {:.0}/day", s.kind.tier_label(s.tier), s.kind.upkeep_per_day(s.tier));
        if s.kind.radius(s.tier) > 0.0 {
            line += &format!("  ·  covers {:.0} m {}", s.kind.radius(s.tier), if s.kind == nd_sim::ServiceKind::TrashDepot { "around" } else { "by road" });
        }
        if !units.is_empty() {
            line += &format!("  ·  {} {}s, {} crewed, {} on calls, {} on patrol", units.len(), units[0].kind.label(), w.crewed_units(id), units.iter().filter(|u| u.busy()).count(), units.iter().filter(|u| u.state == nd_sim::services::UnitState::Patrol).count());
        }
        if s.kind == nd_sim::ServiceKind::Health {
            line += &format!("  ·  beds {}/{}", w.services.admissions.iter().filter(|a| a.hospital == id).count(), s.kind.capacity(s.tier));
        }
        section(ui, "SERVICE");
        ui.label(egui::RichText::new(line).color(crate::ui::theme::SERVICE_BLUE));
        // [r18-eboats] Its boat, or why it has none (on the water only).
        let boat = w.boats.boats.iter().find(|(_, x)| x.mooring == nd_sim::boats::Mooring::Station && x.dock == id).map(|(bid, x)| (bid, x.name.clone()));
        match boat {
            Some((bid, name)) => hint(ui, &format!("{name}: {} (click it on the water for its pane).", crate::boat_select::doing(w, bid))),
            None => {
                if let Some(why) = w.station_boat_why(id).filter(|_| w.lots.get(b.lot).is_some_and(|l| l.shore.is_waterfront())) {
                    hint(ui, &format!("No boat: {why}."));
                }
            }
        }
        // [games] A stadium's game day.
        if s.kind == nd_sim::ServiceKind::Stadium {
            use nd_sim::world::games::{GATES_OPEN, KICKOFF};
            let hm = |m: u64| format!("{:02}:{:02}", m / 60, m % 60);
            let today = w.services.events_today.contains(&id);
            let text = match w.game_phase(id) {
                Some(p) => format!("Game day: {}  ·  {} away fans' cars parked", p.label(), w.game_cars_parked(id)),
                None if today && w.clock.minute_of_day() < GATES_OPEN => format!("Game day: gates open {}, kick-off {}", hm(GATES_OPEN), hm(KICKOFF)),
                None if today => "Game day: the game is over".to_string(),
                None => "No game today".to_string(),
            };
            ui.label(egui::RichText::new(text).color(if today { egui::Color32::from_rgb(255, 200, 60) } else { egui::Color32::GRAY }));
        }
        if s.kind.is_landmark() {
            attraction_lines(ui, w, id, b, s.kind);
        }
        // [r5-trash] where the trash goes
        if s.kind.is_waste() || s.kind == nd_sim::ServiceKind::TrashDepot {
            crate::ui::trash::inspector_lines(ui, w, id, s.kind);
        }
    }
    if let Some(kind) = b.plant {
        // [plant-groups] A Sunfield or Wind Park: the whole park's figures.
        if let Some(g) = w.plant_group_of(id) {
            let members: Vec<&nd_sim::Building> = g.members.iter().filter_map(|m| w.buildings.get(*m)).collect();
            let cap: f32 = members.iter().map(|m| w.plant_capacity_mw(m)).sum();
            let now: f32 = members.iter().map(|m| w.plant_dispatched_mw(m)).sum();
            let upkeep: f32 = members.iter().map(|m| w.plant_upkeep(m)).sum();
            section(ui, if kind == nd_sim::PowerPlantKind::Wind { "WIND PARK" } else { "SUNFIELD" });
            ui.label(format!("{now:.1} MW now of {cap:.0} MW nameplate, {upkeep:.0}/day upkeep"));
            hint(ui, &format!("{} lots, {:.0} m² together; +{:.0}% for the shared inverters and grid connection", g.members.len(), g.area, (nd_sim::world::plant_groups::group_bonus(g.members.len()) - 1.0) * 100.0));
            for m in &g.members {
                if let Some(mb) = w.buildings.get(*m) {
                    let area = w.lots.get(mb.lot).map_or(0.0, |l| l.area());
                    hint(ui, &format!("{}{}: {:.0} m², {:.1} MW", if *m == id { "> " } else { "  " }, mb.name, area, w.plant_capacity_mw(mb)));
                }
            }
        } else {
            section(ui, "POWER PLANT");
        }
        ui.label(format!("{}{:.1} MW nameplate, {:.0}% available now, {:.0}/day upkeep", if w.plant_group_of(id).is_some() { "this lot: " } else { "" }, w.plant_capacity_mw(b), w.plant_availability(b) * 100.0, w.plant_upkeep(b)));
        // [grid-weather] The site's wind or sun, and what the farm runs at.
        if let Some(l) = w.lots.get(b.lot).filter(|_| matches!(kind, nd_sim::PowerPlantKind::Wind | nd_sim::PowerPlantKind::Solar)) {
            hint(ui, &crate::ui::tools::site_note(w, kind, l.center).replace("Under the pointer: ", "Site: "));
            if kind == nd_sim::PowerPlantKind::Wind {
                let share = w.plant_dispatched_mw(b) / w.plant_capacity_mw(b).max(1e-3);
                let v = w.weather.wind_ms() * w.plant_resource(b).wind;
                let state = if v >= nd_sim::weather::CUT_OUT_MS { "braked: the wind is past cut-out".to_string() } else if v < nd_sim::weather::CUT_IN_MS { "becalmed".to_string() } else { format!("running at {:.0}%", share * 100.0) };
                hint(ui, &format!("wind here now {v:.1} m/s: {state}"));
            }
        }
        if kind.sized_when_built() {
            // [plant-scale] Fixed when it was built (1 on older saves').
            match b.plant_scale {
                Some(s) => hint(ui, &format!("built for its {:.0} m² site: {:.2}× a standard {}", w.lots.get(b.lot).map_or(0.0, |l| l.area()), s, kind.label())),
                None => hint(ui, &format!("a standard {} (built before plants were sized to their site)", kind.label())),
            }
        } else if kind.reference_area().is_some() {
            hint(ui, &format!("sized to its lot: {:.0} m², {:.2}× a standard {}", w.lots.get(b.lot).map_or(0.0, |l| l.area()), w.plant_scale(b), kind.label()));
        }
        // [dams] (H1) Its dam.
        if kind == nd_sim::PowerPlantKind::Hydro {
            match w.dams.wall_of(id) {
                Some(wall) => hint(ui, &format!("dam wall {:.0} m from bank to bank, a footpath along its crest (no roads on a dam)", wall.length())),
                None if w.dams.is_pending(id) => {
                    ui.label(egui::RichText::new("no dam wall yet: it makes no power until one is drawn").color(egui::Color32::from_rgb(255, 170, 80)));
                }
                None => hint(ui, "the old automatic dam across the river beside it (a wall can be drawn to replace it)"),
            }
        }
        if b.demolition.is_some() {
            ui.label(egui::RichText::new("clearing the lot: not on the grid yet").color(egui::Color32::from_rgb(255, 170, 80)));
        }
    } else if let Some(bat) = &b.battery {
        // [power] a grid battery: charge, what it is doing, its limits
        let k = bat.kind;
        section(ui, "BATTERY");
        let doing = if bat.flow_mw > 0.05 { format!("delivering {:.1} MW", bat.flow_mw) } else if bat.flow_mw < -0.05 { format!("charging {:.1} MW", -bat.flow_mw) } else { "holding".to_string() };
        ui.label(format!("{}: {:.0} of {:.0} MWh ({:.0}%), {doing}; up to {:.0} MW, {:.0}/day upkeep", k.label(), bat.charge_mwh, k.capacity_mwh(), bat.level() * 100.0, k.max_mw(), k.upkeep_per_day()));
        ui.add(egui::ProgressBar::new(bat.level()).desired_height(10.0).fill(crate::ui::detail::BATTERY.gamma_multiply(0.8)));
        // [batteries] The rule it runs by this hour, and what it saved.
        let pw = &w.economy.power;
        let bands = pw.price_bands;
        ui.label(egui::RichText::new(format!("{} (power {:.2}/MWh now; cheap at {:.2} or less, dear from {:.2})", pw.battery_mode.label(), pw.import_price, bands.cheap, bands.dear)).small());
        let sign = |v: f32| if v >= 0.0 { format!("saved {v:.0}") } else { format!("cost {:.0}", -v) };
        ui.label(egui::RichText::new(format!("{} today, {} yesterday", sign(bat.savings_today), sign(bat.savings_yesterday))).small().color(if bat.savings_yesterday >= 0.0 { GOOD } else { WARN }));
        if let Some(log) = w.economy.history.plant(id).filter(|l| !l.level.is_empty()) {
            let hours = crate::ui::pane::hours(&w.economy.history);
            let n = log.level.len().min(hours.len());
            if n >= 2 {
                let labels = crate::ui::pane::hour_labels(&hours[hours.len() - n..]);
                let price: Vec<f32> = hours[hours.len() - n..].iter().map(|r| r.import_price * 10.0).collect();
                let series = [
                    crate::ui::pane::Series::new("stored MWh", crate::ui::detail::BATTERY, log.level.iter().skip(log.level.len() - n).copied().collect()),
                    crate::ui::pane::Series::new("flow MW (+ out)", egui::Color32::from_rgb(255, 190, 80), log.hours.iter().skip(log.hours.len() - n).copied().collect()),
                    crate::ui::pane::Series::new("price x10", egui::Color32::from_rgb(200, 120, 230), price),
                ];
                crate::ui::pane::line_chart(ui, &labels, &series, 80.0, &|x| format!("{x:.1}"));
                crate::ui::pane::legend(ui, &series.iter().map(|s| (s.name.as_str(), s.color)).collect::<Vec<_>>());
                hint(ui, "State of charge over the last hours against the grid price: it fills in the cheap hours (and on any surplus) and empties in the dear evening ones.");
            }
        }
    }
    // [dock-access] A dock or station off the roads: say so, loud, and what to do.
    if let (Some(problem), Some(true)) = (w.access_problem(id), w.footpath_only(id)) {
        // (D7) A footpath only: people walk in, goods need a road.
        section(ui, "ROAD ACCESS");
        ui.label(egui::RichText::new("FOOTPATH ONLY: GOODS NEED A ROAD").color(egui::Color32::from_rgb(255, 170, 80)).strong());
        hint(ui, &crate::ui::fmt::capitalise(&problem));
    } else if let Some(problem) = w.access_problem(id) {
        section(ui, "ROAD ACCESS");
        ui.label(egui::RichText::new("NOT CONNECTED TO THE ROAD NETWORK").color(egui::Color32::from_rgb(255, 170, 80)).strong());
        let todo = if w.stub_ends_of(id).is_empty() { "Its street is joined to roads that reach neither the city nor a way out of town: carry them on to the network." } else { "Draw a road to the marked end of its street stub (the amber ring); it snaps on like any road end." };
        hint(ui, todo);
        hint(ui, problem.split("; ").nth(1).unwrap_or(""));
    } else if let Some(note) = w.access_note(id) {
        // [sweep-sim] Walk-only: it works for passengers; say what a road would add.
        section(ui, "ROAD ACCESS");
        ui.label(egui::RichText::new("ON FOOT ONLY").color(egui::Color32::from_rgb(150, 210, 255)).strong());
        hint(ui, &note);
    }
    // [fishing] The port's trawlers, what each is doing, and its grounds.
    // [sweep-visual] And a fishery's trawler off its own jetty.
    if let Some(f) = w.fleet(id).filter(|f| f.jetty || b.port.is_some_and(|k| k.is_fishing())) {
        section(ui, "FISHING FLEET");
        ui.label(format!("{} boats, {} at sea · {:.0} fish landed today, {:.0} yesterday · {} trips today", f.boats.len(), f.at_sea(), f.landed_today, f.landed_yesterday, f.trips_today));
        if let Some(why) = &f.kept_in {
            hint(ui, &format!("kept in today: {why}"));
        }
        if f.grounds.is_empty() {
            hint(ui, "no open water within reach for fishing grounds: the crews fish off the quay");
        }
        for r in w.fishing_boats(id) {
            let mut line = format!("{}: {}", r.name, r.phase.label());
            if let Some(g) = r.ground {
                line += &format!(" (ground {})", g + 1);
            }
            if r.phase.at_sea() {
                line += &format!(" · {:.0} fish aboard after {} min", r.hold, r.fished_min);
                if let Some(h) = r.home_by {
                    line += &format!(" · home by {:02}:{:02}", h / 60, h % 60);
                }
            }
            line += &format!(" · {:.0} landed today", r.catch_today);
            ui.label(egui::RichText::new(line).small());
        }
        if let Some(port) = w.ports.port_of(id) {
            let grounds: Vec<String> = f
                .grounds
                .iter()
                .enumerate()
                .map(|(i, g)| {
                    let foul = w.water_fouling(g.center);
                    let clean = if foul > 0.02 { format!(", water {:.0}% fouled", foul * 100.0) } else { String::new() };
                    format!("{}: {:.1} km out, {:.0}% rich{clean}", i + 1, g.center.distance(port.berth) / 1000.0, g.richness * 100.0)
                })
                .collect();
            if !grounds.is_empty() {
                hint(ui, &format!("grounds (shown on the Water survey layer): {}", grounds.join(" · ")));
            }
        }
    }
    // [ferries] [ferry-routes] Its routes: where to, the boats, the next one.
    crate::ui::ferry::dock_routes(ui, w, id);
    crate::ui::ferry::dock_boats(ui, w, generation, id);
    // [waterfront] its edge on the water, a beach, a private jetty
    crate::ui::shore::lines(ui, w, id);
    if let Some(link) = &b.rail {
        let joined = if link.walk_only() { " · on foot only (no road yet)" } else if link.works() { "" } else if !link.rail_connected { " · NOT CONNECTED TO THE RAILWAY" } else { " · NOT CONNECTED TO THE ROADS" };
        section(ui, "RAIL");
        match link.kind {
            nd_sim::RailFacility::Station => ui.label(format!("railway station: platform {:.0} m, {} trains today, {} riders today across the line{joined}", link.platform[0].distance(link.platform[1]), w.rail.stats.passenger_trains_today, w.rail.stats.riders_today)),
            nd_sim::RailFacility::Central => ui.label(format!("Central Station: intercity platform {:.0} m, {} trains today, {} rail riders today; metro below, bus terminal in front{joined}", link.platform[0].distance(link.platform[1]), w.rail.stats.passenger_trains_today, w.rail.stats.riders_today)),
            nd_sim::RailFacility::FreightYard => {
                // [freight] Orders wait out of town for a train; then they ride in on it.
                let (orders, units) = w.rail.orders_for(id);
                let aboard = w.rail.aboard_for(id);
                ui.label(format!("freight yard: {orders} orders ({units:.0} units) waiting out of town for the next train, {aboard:.0} units on their way by train, {:.0} units of exports on the apron{joined}", b.rail_outbound))
            }
        };
    }
    // [subway]
    if b.metro {
        let (today, yesterday) = w.subway.boardings_at(id);
        let lines: Vec<String> = w.subway.lines_at(id).map(|(_, l)| format!("{} (every {} min)", l.name, l.headway)).collect();
        let waiting = w.citizens.values().filter(|c| matches!(c.activity, nd_sim::Activity::Waiting { .. }) && matches!(c.transit.map(|t| t.leg), Some(nd_sim::transit::TransitLeg::Subway { board, .. }) if board == id)).count();
        section(ui, "METRO");
        ui.label(if lines.is_empty() { "no line calls here yet (Build window, Transit, Metro lines)".to_string() } else { format!("{} · {today} boarded today, {yesterday} yesterday · {waiting} on the platform", lines.join(", ")) });
    }
    // [cable] A cable car station on its lot or its roof.
    if w.cable.stations.values().any(|s| s.building == Some(id)) {
        section(ui, "CABLE CAR");
        crate::cable_ux::building_card(ui, w, id);
    }
    if b.depot {
        let out = w.traffic.cars.values().filter(|c| c.bus.as_ref().is_some_and(|x| x.depot == id)).count();
        section(ui, "BUS DEPOT");
        ui.label(format!("room for {} buses, {} out on the lines, {:.0}/day", nd_sim::transit::DEPOT_CAPACITY, out, nd_sim::transit::DEPOT_UPKEEP_PER_DAY));
        depot_lines(ui, w, id);
    }
}

/// The cash-flow sparkline: a pair of bars per day, takings up in green and
/// spending down in red, with the net as a gold line; today, still open, is
/// the last pair, drawn fainter. Hover a day for its figures.
pub(super) fn cashflow(ui: &mut egui::Ui, books: &[nd_sim::market::DayBook], today: (f32, f32)) {
    let days: Vec<(f32, f32)> = books.iter().map(|d| (d.revenue, d.spend)).chain(std::iter::once(today)).collect();
    if days.len() < 2 {
        hint(ui, "cash flow: the first day's books close at midnight");
        return;
    }
    let width = ui.available_width().min(320.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 54.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 6));
    let top = days.iter().map(|d| d.0.max(d.1)).fold(1.0f32, f32::max);
    let mid = rect.center().y;
    let half = rect.height() * 0.5 - 2.0;
    let n = days.len();
    let step = rect.width() / n as f32;
    let bar = (step * 0.7).clamp(1.0, 9.0);
    p.hline(rect.x_range(), mid, egui::Stroke::new(1.0, egui::Color32::from_gray(70)));
    let mut net: Vec<egui::Pos2> = Vec::with_capacity(n);
    for (i, (rev, spend)) in days.iter().enumerate() {
        let x = rect.left() + step * (i as f32 + 0.5);
        let fade = if i + 1 == n { 0.45 } else { 1.0 };
        let up = half * rev / top;
        let down = half * spend / top;
        p.rect_filled(egui::Rect::from_min_max(egui::pos2(x - bar / 2.0, mid - up), egui::pos2(x + bar / 2.0, mid)), 0.0, GOOD.gamma_multiply(fade));
        p.rect_filled(egui::Rect::from_min_max(egui::pos2(x - bar / 2.0, mid), egui::pos2(x + bar / 2.0, mid + down)), 0.0, WARN.gamma_multiply(fade));
        net.push(egui::pos2(x, mid - half * (rev - spend) / top));
    }
    p.add(egui::Shape::line(net, egui::Stroke::new(1.5, GOLD)));
    if let Some(pos) = resp.hover_pos() {
        let i = (((pos.x - rect.left()) / step) as usize).min(n - 1);
        let (rev, spend) = days[i];
        let when = if i + 1 == n { "today so far".to_string() } else if i + 2 == n { "yesterday".to_string() } else { format!("{} days ago", n - 1 - i) };
        resp.on_hover_text(format!("{when}: took {rev:.0}, spent {spend:.0}, net {:+.0}", rev - spend));
    }
    let closed = &days[..n - 1];
    let total: f32 = closed.iter().map(|d| d.0 - d.1).sum();
    hint(ui, &format!("cash flow, last {} day{}: net {total:+.0}  (green in, red out, gold net)", closed.len(), crate::ui::fmt::s(closed.len())));
}

/// [dirty-industry] What dirty industry means for this building: a dirty
/// plant says how far it fouls and how many neighbours suffer; a sufferer
/// lists its unhappy neighbours, worst first, with what they cost it
/// ("Ironmaw Smelter 120 m · food output −30%, land value −0.09"); and the
/// ground's contamination when there is any. Returns a neighbour clicked.
pub(super) fn dirt_lines(ui: &mut egui::Ui, w: &nd_sim::World, id: nd_sim::BuildingId) -> Option<nd_sim::BuildingId> {
    let b = &w.buildings[id];
    let mut clicked = None;
    if let Some(src) = w.dirty.iter().find(|s| s.building == id) {
        let hurt = w.buildings.iter().filter(|(o, x)| *o != id && x.construction.is_none() && w.building_exposure(*o) > 0.05 && w.building_lot(*o).is_some_and(|l| l.center.distance(src.pos) < src.reach)).count();
        let spill = b.business().and_then(|z| z.kind.spill()).map(|(r, _)| r).or_else(|| b.plant.and_then(|k| k.ground_spill()).map(|(r, _)| r)).unwrap_or(0.0);
        ui.label(egui::RichText::new(format!("DIRTY INDUSTRY: fouls the ground within {spill:.0} m; neighbours within {:.0} m suffer ({hurt} now)", src.reach)).small().color(egui::Color32::from_rgb(210, 170, 90)));
        hint(ui, "farms, fishing, homes, shops and clean tech hate it; manufacturing and logistics shrug");
    }
    let neighbours = w.unhappy_neighbours(id);
    if !neighbours.is_empty() {
        section(ui, "UNHAPPY NEIGHBOURS");
        for n in neighbours.iter().take(4) {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if ui.link(egui::RichText::new(&n.name).small().color(WARN)).on_hover_text(format!("Select the {}", n.what)).clicked() {
                    clicked = Some(n.source);
                }
                ui.label(egui::RichText::new(format!("{} · {:.0} m · hit {:.0}%", n.what, n.distance, n.hit * 100.0)).small());
            });
        }
        if neighbours.len() > 4 {
            hint(ui, &format!("and {} more", neighbours.len() - 4));
        }
        if let Some(cost) = w.adjacency_cost(id) {
            ui.label(egui::RichText::new(format!("Costs it: {cost}")).small().color(WARN));
        }
    }
    if let Some(l) = w.lots.get(b.lot) {
        let c = w.contamination.over(l.center, &l.polygon);
        if c >= 0.02 {
            let col = if c > 0.3 { WARN } else { egui::Color32::from_rgb(200, 200, 120) };
            // What the soil costs this farm (the catalogue's `soil_loss`).
            let share = b.business().map_or(0.0, |z| z.kind.row().soil_loss);
            let what = if share > 0.0 { format!(" · output −{:.0}%", c * share * 100.0) } else { String::new() };
            ui.label(egui::RichText::new(format!("Ground contamination {:.0}%{what}", c * 100.0)).small().color(col));
            // [dirty-industry] How to get rid of it.
            match w.cleanups.iter().find(|j| j.center.distance(l.center) <= j.radius) {
                Some(j) => hint(ui, &format!("a clean-up crew is digging here: {:.0}% done", j.progress() * 100.0)),
                None => hint(ui, "Bulldoze (B) → Clean up ground digs it out"),
            }
        }
    }
    clicked
}

/// [lines] F1: a depot's lines. Buses go out from the working depot with
/// room nearest a line's first stop, so these are the lines it sends buses
/// to now and the ones it is nearest to; each opens in the Lines window.
fn depot_lines(ui: &mut egui::Ui, w: &nd_sim::World, id: nd_sim::BuildingId) {
    let depots: Vec<(nd_sim::BuildingId, nd_sim::Vec2)> = w.buildings.iter().filter(|(_, b)| b.working_depot()).filter_map(|(d, b)| w.lots.get(b.lot).map(|l| (d, l.car_point))).collect();
    let mut rows: Vec<(nd_sim::RouteId, &nd_sim::transit::BusRoute, usize, bool)> = Vec::new();
    for (rid, r) in &w.transit.routes {
        let from_here = w.traffic.cars.values().filter(|c| c.bus.as_ref().is_some_and(|b| b.route == rid && b.depot == id)).count();
        let nearest = r.stops.first().and_then(|s| depots.iter().min_by(|a, b| a.1.distance(s.pos).total_cmp(&b.1.distance(s.pos)))).is_some_and(|(d, _)| *d == id);
        if from_here > 0 || nearest {
            rows.push((rid, r, from_here, nearest));
        }
    }
    if rows.is_empty() {
        hint(ui, if w.transit.routes.is_empty() { "No bus lines yet: the Lines window (top bar) or the Buses tool draws one." } else { "No line runs from here: buses leave from the depot nearest each line's first stop." });
        return;
    }
    ui.label(egui::RichText::new("LINES FROM HERE").small().weak());
    for (rid, r, from_here, nearest) in rows {
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            ui.painter().circle_filled(dot.center(), 4.5, crate::ui::lines::line_color(r.color));
            if ui.small_button(&r.name).on_hover_text("Open the line in the Lines window").clicked() {
                crate::ui::lines::request_pick(ui.ctx(), rid);
            }
            let what = match (from_here, nearest) {
                (0, _) => format!("its depot ({} buses wanted)", r.buses),
                (k, true) => format!("{k} of its {} buses out from here", r.buses),
                (k, false) => format!("{k} bus{} out from here (an overflow)", if k == 1 { "" } else { "es" }),
            };
            ui.label(egui::RichText::new(format!("{} stops · {what} · {} riders today", r.stops.len(), r.riders_today)).small());
        });
    }
}

/// [r14-materials] A building site's bill of materials by stage (what each
/// stage needs and where it stands: to order, on the way, on site, being
/// built, done) and its stockpile.
fn materials_section(ui: &mut egui::Ui, w: &nd_sim::World, id: nd_sim::BuildingId) {
    let Some(build) = w.build_type(id) else { return };
    let stages = w.site_materials(id);
    let value = nd_sim::catalogue::bill_value(&w.site_bill(id));
    section(ui, &format!("MATERIALS  ·  {}  ·  worth {:.0}", build.label(), value));
    for s in &stages {
        let what = match s.state {
            nd_sim::world::SiteStageState::OnTheWay if !s.due.is_empty() => nd_sim::catalogue::describe_load(&s.due),
            nd_sim::world::SiteStageState::OnSite | nd_sim::world::SiteStageState::Building => nd_sim::catalogue::describe_load(&s.on_site),
            _ => nd_sim::catalogue::describe_load(&s.bill),
        };
        let col = match s.state {
            nd_sim::world::SiteStageState::Used => egui::Color32::from_gray(150),
            nd_sim::world::SiteStageState::Building | nd_sim::world::SiteStageState::OnSite => GOOD,
            nd_sim::world::SiteStageState::OnTheWay => GOLD,
            nd_sim::world::SiteStageState::ToOrder => IVORY,
        };
        ui.label(egui::RichText::new(format!("{} ({}): {what}", capitalise(s.stage.label()), s.state.label())).small().color(col));
    }
}

#[cfg(test)]
mod size_tests {
    use super::size_after;

    #[test]
    fn a_thing_without_floors_says_no_size() {
        // [r19-qa3] A bike park going up over a demolished block read "then
        // Bike Station 32, 0 floors, about 0 m".
        assert_eq!(size_after(", ", 0, 0.0), "");
        assert_eq!(size_after(": ", 1, 3.6), ": 1 floor, about 4 m");
        assert_eq!(size_after(", ", 7, 24.4), ", 7 floors, about 24 m");
    }
}
